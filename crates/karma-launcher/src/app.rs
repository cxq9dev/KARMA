//! Main `eframe::App` UI for the standalone KARMA Online Desktop Server Browser & Host Launcher.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{
    Align, Color32, CornerRadius, FontId, Layout, RichText, ScrollArea, Stroke, TextEdit, Ui, Vec2,
    ViewportCommand,
};

use crate::config_gen::{
    DetectedRunnerCandidate, UidSyncOutcome, auto_detect_runner_candidates, generate_server_toml,
    is_console_pe_binary, is_desktop_launcher_root, launch_join_server, parse_direct_connect,
    resolve_best_runner_exe_from_path, resolve_server_toml_path, server_entry_from_direct,
    stage_join_running_game, sync_unified_player_uid,
};
use crate::host_proc::HostProcessManager;
use crate::master_client::MasterQueryClient;
use crate::model::{
    CharacterPreset, DllInstallMode, FriendEntry, LAUNCHER_VERSION, LauncherProfile,
    OFFICIAL_EU_CENTRAL_RELAY, OFFICIAL_SA_EAST_RELAY, OFFICIAL_US_WEST_RELAY, RelayStatus,
    ServerEntry, ServerFilter, compute_filter_counts, demo_servers, display_player_uid,
    filter_servers, generate_player_uid, load_profile, normalize_trainer_menu_policy,
    resolve_profile_path, sanitize_display_name, save_profile,
};
use crate::png_encode::write_rgba_png;
use crate::theme::{
    self, ACCENT, ACCENT_HOVER, ACCENT_SOFT_BG, BADGE_DED_BG, BADGE_LUA_BG, BADGE_LUA_FG,
    BADGE_PUBLIC_BG, BADGE_PW_BG, BG_APP, BG_CARD, BG_CARD_ALT, BG_HEADER, BG_INPUT, BG_SELECTED,
    BORDER, BORDER_STRONG, STATUS_AMBER, STATUS_GREEN, STATUS_RED, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::updater::{UpdateCheckClient, UpdateCheckStatus};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LauncherTab {
    #[default]
    Servers,
    Friends,
    Profile,
    Characters,
    Host,
    Settings,
}

impl LauncherTab {
    const ALL: [Self; 6] = [
        Self::Servers,
        Self::Friends,
        Self::Profile,
        Self::Characters,
        Self::Host,
        Self::Settings,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Servers => "Servers",
            Self::Friends => "Friends",
            Self::Profile => "Profile",
            Self::Characters => "Characters",
            Self::Host => "Host",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToastLevel {
    Info,
    Success,
    Error,
}

struct ToastNotice {
    text: String,
    level: ToastLevel,
    expires_at: Instant,
}

/// Top-level standalone `KARMA Online` launcher application state.
pub struct KARMALauncherApp {
    tab: LauncherTab,
    profile_path: PathBuf,
    profile: LauncherProfile,
    last_saved_profile: LauncherProfile,
    profile_dirty_since: Option<Instant>,

    // Server browser state
    servers: Vec<ServerEntry>,
    relays: Vec<RelayStatus>,
    master_client: MasterQueryClient,
    filter: ServerFilter,
    search_query: String,
    selected_server_id: Option<String>,
    join_password_input: String,
    show_join_password: bool,
    direct_connect_input: String,
    direct_connect_password: String,

    // Friends / Characters / Settings form scratch state
    favorite_join_passwords: std::collections::HashMap<String, String>,
    new_friend_name: String,
    new_friend_uid: String,
    new_friend_notes: String,
    new_char_name: String,
    new_char_hash: String,
    new_char_notes: String,
    new_custom_relay: String,
    detected_runners: Vec<DetectedRunnerCandidate>,
    uid_sync_status: String,

    // Dedicated server host manager state
    host_proc: HostProcessManager,
    show_host_password: bool,
    show_player_uid: bool,
    host_console_input: String,

    // In-app launcher update checker & confirmation modal
    update_client: UpdateCheckClient,
    update_status: UpdateCheckStatus,
    show_update_modal: bool,

    // Toast feedback
    toast: Option<ToastNotice>,

    // Optional `--capture-demo <png_path>` visual QA hook
    capture_demo_path: Option<PathBuf>,
    capture_frame_count: u32,
    capture_requested: bool,
    capture_done: bool,
}

impl KARMALauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>, capture_demo_path: Option<PathBuf>) -> Self {
        theme::apply_karma_theme(&cc.egui_ctx);
        let profile_path = resolve_profile_path();
        let mut profile = load_profile(&profile_path);
        let mut master_client = MasterQueryClient::new();

        let (servers, relays, selected_server_id) = if capture_demo_path.is_some() {
            profile.display_name = "AlexRunner".to_owned();
            let demo = demo_servers();
            let first_id = demo.first().map(|s| s.id.clone());
            let demo_relays = vec![
                RelayStatus {
                    label: "US-West".to_owned(),
                    endpoint: OFFICIAL_US_WEST_RELAY.to_owned(),
                    ping_ms: Some(26),
                    server_count: 3,
                    online: true,
                    last_error: None,
                },
                RelayStatus {
                    label: "EU-Central".to_owned(),
                    endpoint: OFFICIAL_EU_CENTRAL_RELAY.to_owned(),
                    ping_ms: Some(84),
                    server_count: 2,
                    online: true,
                    last_error: None,
                },
                RelayStatus {
                    label: "SA-East".to_owned(),
                    endpoint: OFFICIAL_SA_EAST_RELAY.to_owned(),
                    ping_ms: Some(112),
                    server_count: 1,
                    online: true,
                    last_error: None,
                },
            ];
            (demo, demo_relays, first_id)
        } else {
            master_client.trigger_refresh(&profile.custom_relays);
            let init_relays = vec![
                RelayStatus {
                    label: "US-West".to_owned(),
                    endpoint: OFFICIAL_US_WEST_RELAY.to_owned(),
                    ping_ms: None,
                    server_count: 0,
                    online: false,
                    last_error: None,
                },
                RelayStatus {
                    label: "EU-Central".to_owned(),
                    endpoint: OFFICIAL_EU_CENTRAL_RELAY.to_owned(),
                    ping_ms: None,
                    server_count: 0,
                    online: false,
                    last_error: None,
                },
                RelayStatus {
                    label: "SA-East".to_owned(),
                    endpoint: OFFICIAL_SA_EAST_RELAY.to_owned(),
                    ping_ms: None,
                    server_count: 0,
                    online: false,
                    last_error: None,
                },
            ];
            (Vec::new(), init_relays, None)
        };

        let mut update_client = UpdateCheckClient::new();
        let update_status = if capture_demo_path.is_none() && profile.auto_check_updates {
            update_client.trigger_check();
            UpdateCheckStatus::Checking
        } else {
            UpdateCheckStatus::Idle
        };

        let mut uid_sync_status = String::new();
        if capture_demo_path.is_none() && !profile.runner_exe_path.trim().is_empty() {
            match sync_unified_player_uid(&mut profile, true) {
                Ok(Some((UidSyncOutcome::ImportedFromTrainer, ini_path))) => {
                    let _ = save_profile(&profile_path, &profile);
                    uid_sync_status = format!("Adopted Trainer UID from {}", ini_path.display());
                }
                Ok(Some((UidSyncOutcome::ExportedToTrainer, ini_path))) => {
                    uid_sync_status = format!("Synced Launcher UID to {}", ini_path.display());
                }
                Ok(Some((UidSyncOutcome::AlreadySynced, ini_path))) => {
                    uid_sync_status = format!("Synced with {}", ini_path.display());
                }
                Ok(None) | Err(_) => {}
            }
        }

        let last_saved_profile = profile.clone();
        Self {
            tab: LauncherTab::Servers,
            profile_path,
            profile,
            last_saved_profile,
            profile_dirty_since: None,
            servers,
            relays,
            master_client,
            filter: ServerFilter::All,
            search_query: String::new(),
            selected_server_id,
            join_password_input: String::new(),
            show_join_password: false,
            direct_connect_input: String::new(),
            direct_connect_password: String::new(),
            favorite_join_passwords: std::collections::HashMap::new(),
            new_friend_name: String::new(),
            new_friend_uid: String::new(),
            new_friend_notes: String::new(),
            new_char_name: String::new(),
            new_char_hash: String::new(),
            new_char_notes: String::new(),
            new_custom_relay: String::new(),
            detected_runners: Vec::new(),
            uid_sync_status,
            host_proc: HostProcessManager::new(),
            show_host_password: false,
            show_player_uid: false,
            host_console_input: String::new(),
            update_client,
            update_status,
            show_update_modal: false,
            toast: None,
            capture_demo_path,
            capture_frame_count: 0,
            capture_requested: false,
            capture_done: false,
        }
    }

    fn set_toast(&mut self, level: ToastLevel, text: impl Into<String>) {
        self.toast = Some(ToastNotice {
            text: text.into(),
            level,
            expires_at: Instant::now() + Duration::from_secs(5),
        });
    }

    fn sync_uid_with_trainer(&mut self, prefer_trainer_ini: bool, notify: bool) {
        match sync_unified_player_uid(&mut self.profile, prefer_trainer_ini) {
            Ok(Some((UidSyncOutcome::ImportedFromTrainer, ini_path))) => {
                self.uid_sync_status = format!("Adopted Trainer UID from {}", ini_path.display());
                self.persist_profile(true);
                if notify {
                    self.set_toast(
                        ToastLevel::Success,
                        "Adopted your existing Trainer Player UID so admin & account data stay unified.",
                    );
                }
            }
            Ok(Some((UidSyncOutcome::ExportedToTrainer, ini_path))) => {
                self.uid_sync_status = format!("Synced Launcher UID to {}", ini_path.display());
                if notify {
                    self.set_toast(
                        ToastLevel::Success,
                        "Saved your Player UID into karmaStuff/karmaConfig.ini.",
                    );
                }
            }
            Ok(Some((UidSyncOutcome::AlreadySynced, ini_path))) => {
                self.uid_sync_status = format!("Synced with {}", ini_path.display());
                if notify {
                    self.set_toast(
                        ToastLevel::Info,
                        "Launcher and Trainer already share the exact same Player UID.",
                    );
                }
            }
            Ok(None) => {
                if notify {
                    self.set_toast(
                        ToastLevel::Info,
                        "Set your DirectX 12 runner executable in Settings first to sync with karmaConfig.ini.",
                    );
                }
            }
            Err(e) => {
                if notify {
                    self.set_toast(ToastLevel::Error, format!("UID sync failed: {e}"));
                }
            }
        }
    }

    fn apply_runner_exe_selection(&mut self, raw_path: PathBuf) {
        let mut chosen = raw_path.clone();
        let mut drilled_down = false;
        if let Some(resolved) = resolve_best_runner_exe_from_path(&raw_path)
            && resolved.exe_path != raw_path
        {
            chosen = resolved.exe_path;
            drilled_down = true;
        }
        self.profile.runner_exe_path = chosen.display().to_string();
        self.sync_uid_with_trainer(true, false);
        self.persist_profile(true);
        if drilled_down {
            self.set_toast(
                ToastLevel::Success,
                format!(
                    "Detected desktop launcher root — switched directly to engine executable: {}",
                    chosen.display()
                ),
            );
        } else {
            self.set_toast(
                ToastLevel::Success,
                format!("Runner executable set to {}", chosen.display()),
            );
        }
    }

    fn persist_profile(&mut self, silent: bool) {
        self.profile.display_name = sanitize_display_name(&self.profile.display_name);
        match save_profile(&self.profile_path, &self.profile) {
            Ok(()) => {
                self.last_saved_profile = self.profile.clone();
                self.profile_dirty_since = None;
                if !silent {
                    self.set_toast(ToastLevel::Success, "Saved profile & settings.");
                }
            }
            Err(e) => self.set_toast(ToastLevel::Error, format!("Failed to save profile: {e}")),
        }
    }

    fn flush_auto_save_profile(&mut self) {
        if self.capture_demo_path.is_some() {
            return;
        }
        if self.profile == self.last_saved_profile {
            self.profile_dirty_since = None;
            return;
        }
        let now = Instant::now();
        let dirty_at = *self.profile_dirty_since.get_or_insert(now);
        if now.duration_since(dirty_at) >= Duration::from_millis(600) {
            let mut to_save = self.profile.clone();
            to_save.display_name = sanitize_display_name(&to_save.display_name);
            if save_profile(&self.profile_path, &to_save).is_ok() {
                self.last_saved_profile = self.profile.clone();
                self.profile_dirty_since = None;
            }
        }
    }

    fn try_join_running_game(&mut self, server: &ServerEntry, password: &str) {
        if server.password_required && password.trim().is_empty() {
            self.selected_server_id = Some(server.id.clone());
            self.set_toast(
                ToastLevel::Error,
                format!("{} requires a password — enter it in the detail panel.", server.name),
            );
            return;
        }
        if self.profile.runner_exe_path.trim().is_empty() {
            self.tab = LauncherTab::Settings;
            self.set_toast(
                ToastLevel::Error,
                "Configure your DirectX 12 runner executable path in Settings first.",
            );
            return;
        }
        match stage_join_running_game(server, password.trim(), &self.profile) {
            Ok(summary) => {
                if summary.staged_dll_path.is_none() {
                    self.set_toast(ToastLevel::Info, summary.dll_note);
                } else {
                    self.set_toast(
                        ToastLevel::Success,
                        format!(
                            "Sent join request for {} to your running game (connects within ~1s).",
                            server.name
                        ),
                    );
                }
            }
            Err(err) => {
                self.set_toast(ToastLevel::Error, format!("{err}"));
            }
        }
    }

    fn open_update_panel(&mut self) {
        self.show_update_modal = true;
        if matches!(
            self.update_status,
            UpdateCheckStatus::Idle | UpdateCheckStatus::Error(_)
        ) && !self.update_client.is_checking()
        {
            self.update_status = UpdateCheckStatus::Checking;
            self.update_client.trigger_check();
        }
    }

    fn request_update_check(&mut self) {
        self.update_status = UpdateCheckStatus::Checking;
        self.update_client.trigger_check();
    }

    fn trigger_updater(&mut self) {
        let launcher_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let updater = launcher_dir.join("Update-KARMA-Online.cmd");
        if updater.is_file() {
            #[cfg(windows)]
            {
                let res = std::process::Command::new("cmd.exe")
                    .args(["/C", "start", "", updater.to_string_lossy().as_ref()])
                    .current_dir(&launcher_dir)
                    .spawn();
                match res {
                    Ok(_) => self.set_toast(
                        ToastLevel::Info,
                        "Started Update-KARMA-Online.cmd — close the launcher if prompted.",
                    ),
                    Err(e) => self.set_toast(ToastLevel::Error, format!("Failed to start updater: {e}")),
                }
            }
        } else {
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("cmd.exe")
                    .args(["/C", "start", "", "https://github.com/cxq9dev/KARMA/releases/latest"])
                    .spawn();
            }
            self.set_toast(
                ToastLevel::Info,
                "Opened latest Releases page (Update-KARMA-Online.cmd not found next to launcher).",
            );
        }
    }

    fn try_join_server(&mut self, server: &ServerEntry, password: &str) {
        if server.password_required && password.trim().is_empty() {
            self.selected_server_id = Some(server.id.clone());
            self.set_toast(
                ToastLevel::Error,
                format!("{} requires a password — enter it in the detail panel.", server.name),
            );
            return;
        }
        if self.profile.runner_exe_path.trim().is_empty() {
            self.tab = LauncherTab::Settings;
            self.set_toast(
                ToastLevel::Error,
                "Configure your DirectX 12 runner executable path in Settings before joining.",
            );
            return;
        }
        match launch_join_server(server, password.trim(), &self.profile) {
            Ok(summary) => {
                self.set_toast(
                    ToastLevel::Success,
                    format!("Launching into {} ({}).", server.name, summary.dll_note),
                );
            }
            Err(err) => {
                self.set_toast(ToastLevel::Error, format!("{err}"));
            }
        }
    }

    fn handle_capture_demo(&mut self, ctx: &egui::Context) {
        let Some(ref out_path) = self.capture_demo_path.clone() else {
            return;
        };
        if self.capture_done {
            return;
        }
        self.capture_frame_count = self.capture_frame_count.saturating_add(1);

        // Inspect incoming screenshot events first.
        let captured = ctx.input(|i| {
            i.events.iter().find_map(|ev| match ev {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = captured {
            let w = img.size[0] as u32;
            let h = img.size[1] as u32;
            let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
            for px in &img.pixels {
                rgba.extend_from_slice(&px.to_array());
            }
            match write_rgba_png(out_path, w, h, &rgba) {
                Ok(()) => println!("CAPTURE_DEMO_SAVED={} {}x{}", out_path.display(), w, h),
                Err(e) => eprintln!("CAPTURE_DEMO_ERROR={e}"),
            }
            self.capture_done = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        if !self.capture_requested && self.capture_frame_count >= 4 {
            self.capture_requested = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
        } else if self.capture_frame_count >= 60 {
            eprintln!("CAPTURE_DEMO_TIMEOUT");
            self.capture_done = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        ctx.request_repaint();
    }

    fn render_top_header(&mut self, ctx: &egui::Context) {
        let server_live = self.host_proc.is_running();

        egui::TopBottomPanel::top("karma_header")
            .frame(
                egui::Frame::new()
                    .fill(BG_HEADER)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(18, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Brand emblem + title + version pill
                    theme::draw_brand_emblem(ui, 30.0);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("KARMA ONLINE")
                            .color(TEXT_PRIMARY)
                            .strong()
                            .size(16.0),
                    );
                    theme::badge_pill(
                        ui,
                        &format!("v{LAUNCHER_VERSION}"),
                        ACCENT,
                        ACCENT_SOFT_BG,
                        ACCENT_HOVER,
                    );
                    ui.add_space(18.0);

                    // Navigation tabs
                    for tab in LauncherTab::ALL {
                        let active = self.tab == tab;
                        let (fg, bg, border) = if active {
                            (ACCENT, ACCENT_SOFT_BG, ACCENT)
                        } else {
                            (TEXT_SECONDARY, Color32::TRANSPARENT, Color32::TRANSPARENT)
                        };
                        let btn = egui::Button::new(
                            RichText::new(tab.label()).color(fg).size(13.0).strong(),
                        )
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(72.0, 28.0));
                        if ui.add(btn).clicked() {
                            self.tab = tab;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let has_update = matches!(
                            self.update_status,
                            UpdateCheckStatus::UpdateAvailable { .. }
                        );
                        let upd_clicked = if has_update {
                            theme::accent_button(ui, "Update Ready", Vec2::new(104.0, 28.0))
                                .clicked()
                        } else {
                            theme::secondary_button(ui, "Update", Vec2::new(72.0, 28.0)).clicked()
                        };
                        if upd_clicked {
                            self.open_update_panel();
                        }
                        if server_live {
                            theme::badge_pill(
                                ui,
                                "SERVER LIVE",
                                STATUS_GREEN,
                                BADGE_PUBLIC_BG,
                                STATUS_GREEN,
                            );
                        } else if self.tab != LauncherTab::Host
                            && theme::secondary_button(ui, "+ Host Server", Vec2::new(108.0, 28.0))
                                .clicked()
                        {
                            self.tab = LauncherTab::Host;
                        }
                    });
                });
            });

        // Live status strip directly under nav
        egui::TopBottomPanel::top("karma_status_strip")
            .frame(
                egui::Frame::new()
                    .fill(BG_APP)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(18, 6)),
            )
            .show(ctx, |ui| {
                let total_servers = self.servers.len();
                let total_players: u32 = self.servers.iter().map(|s| u32::from(s.players)).sum();
                ui.horizontal(|ui| {
                    theme::status_dot_label(
                        ui,
                        ACCENT,
                        &format!("Signed in as @{}", self.profile.display_name),
                    );
                    ui.label(RichText::new("·").color(BORDER_STRONG));
                    theme::status_dot_label(
                        ui,
                        if total_servers > 0 {
                            STATUS_GREEN
                        } else {
                            TEXT_MUTED
                        },
                        &format!("{total_servers} servers up"),
                    );
                    ui.label(RichText::new("·").color(BORDER_STRONG));
                    theme::status_dot_label(
                        ui,
                        ACCENT,
                        &format!("{total_players} players online"),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for relay in self.relays.iter().rev() {
                            let pill_text = match relay.ping_ms {
                                Some(ms) => format!("{}  {}ms", relay.label, ms),
                                None if relay.online => format!("{}  online", relay.label),
                                None => format!("{}  --", relay.label),
                            };
                            let fg = theme::ping_color(relay.ping_ms);
                            theme::badge_pill(ui, &pill_text, fg, BG_CARD, BORDER);
                        }
                    });
                });
            });
    }

    fn render_servers_tab(&mut self, ui: &mut Ui) {
        let counts = compute_filter_counts(&self.servers);

        // Filter pills + search row
        ui.horizontal(|ui| {
            if theme::filter_pill_button(
                ui,
                &format!("All ({})", counts.all),
                self.filter == ServerFilter::All,
            )
            .clicked()
            {
                self.filter = ServerFilter::All;
            }
            if theme::filter_pill_button(
                ui,
                &format!("Has space ({})", counts.has_space),
                self.filter == ServerFilter::HasSpace,
            )
            .clicked()
            {
                self.filter = ServerFilter::HasSpace;
            }
            if theme::filter_pill_button(
                ui,
                &format!("No password ({})", counts.no_password),
                self.filter == ServerFilter::NoPassword,
            )
            .clicked()
            {
                self.filter = ServerFilter::NoPassword;
            }
            if theme::filter_pill_button(
                ui,
                &format!("Dedicated ({})", counts.dedicated),
                self.filter == ServerFilter::Dedicated,
            )
            .clicked()
            {
                self.filter = ServerFilter::Dedicated;
            }

            ui.add_space(8.0);
            let search_w = (ui.available_width() - 126.0).clamp(220.0, 420.0);
            ui.add(
                TextEdit::singleline(&mut self.search_query)
                    .hint_text("Search servers and tags...")
                    .desired_width(search_w),
            );
            if !self.search_query.is_empty() && ui.small_button("Clear").clicked() {
                self.search_query.clear();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let refresh_lbl = if self.master_client.is_refreshing() {
                    "Syncing..."
                } else {
                    "Refresh"
                };
                if theme::secondary_button(ui, refresh_lbl, Vec2::new(92.0, 26.0)).clicked() {
                    self.master_client
                        .trigger_refresh(&self.profile.custom_relays);
                }
            });
        });

        ui.add_space(6.0);

        // Full-width Direct Connect bar
        let dc_full_w = ui.available_width();
        egui::Frame::new()
            .fill(BG_CARD)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width((dc_full_w - 26.0).max(400.0));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Direct Connect")
                            .color(ACCENT)
                            .strong()
                            .size(12.5),
                    );
                    let addr_w = (ui.available_width() - 390.0).max(200.0);
                    ui.add(
                        TextEdit::singleline(&mut self.direct_connect_input)
                            .hint_text("IP:Port or Room Code (e.g. 147.224.15.4:27025 or ABC-7K9)")
                            .desired_width(addr_w),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.direct_connect_password)
                            .password(true)
                            .hint_text("Optional password")
                            .desired_width(150.0),
                    );
                    if theme::accent_button(ui, "Connect", Vec2::new(82.0, 26.0)).clicked() {
                        match parse_direct_connect(
                            &self.direct_connect_input,
                            &self.direct_connect_password,
                        ) {
                            Ok(target) => {
                                let (entry, pw) = server_entry_from_direct(target);
                                self.try_join_server(&entry, &pw);
                            }
                            Err(msg) => self.set_toast(ToastLevel::Error, msg),
                        }
                    }
                    if theme::secondary_button(ui, "Send to Game", Vec2::new(104.0, 26.0))
                        .on_hover_text("Joins inside an already-running game without launching a second window.")
                        .clicked()
                    {
                        match parse_direct_connect(
                            &self.direct_connect_input,
                            &self.direct_connect_password,
                        ) {
                            Ok(target) => {
                                let (entry, pw) = server_entry_from_direct(target);
                                self.try_join_running_game(&entry, &pw);
                            }
                            Err(msg) => self.set_toast(ToastLevel::Error, msg),
                        }
                    }
                });
            });

        ui.add_space(10.0);

        // Filtered server snapshot (cloned IDs/entries so UI actions can mutate `self` cleanly)
        let filtered: Vec<ServerEntry> =
            filter_servers(&self.servers, self.filter, &self.search_query)
                .into_iter()
                .cloned()
                .collect();

        // Keep selection valid
        if self
            .selected_server_id
            .as_ref()
            .is_none_or(|id| !filtered.iter().any(|s| &s.id == id))
        {
            self.selected_server_id = filtered.first().map(|s| s.id.clone());
        }
        let selected_server = self
            .selected_server_id
            .as_ref()
            .and_then(|id| filtered.iter().find(|s| &s.id == id))
            .cloned();

        let total_w = ui.available_width();
        let left_w = (total_w * 0.62).max(520.0);
        let right_w = (total_w - left_w - 14.0).max(300.0);
        let body_h = ui.available_height().max(320.0);

        let mut pending_join: Option<(ServerEntry, String)> = None;
        let mut pending_join_running: Option<(ServerEntry, String)> = None;
        let mut pending_select: Option<String> = None;

        ui.horizontal_top(|ui| {
            // LEFT: Server Table
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, body_h),
                Layout::top_down(Align::Min),
                |ui| {
                    let outer_inner_w = (left_w - 22.0).max(480.0);
                    let row_inner_w = (outer_inner_w - 28.0).max(450.0);
                    let col_gap = 10.0;
                    let col_players = 96.0;
                    let col_region = 104.0;
                    let col_ver = 58.0;
                    let col_join = 68.0;
                    let col_server = (row_inner_w
                        - col_players
                        - col_region
                        - col_ver
                        - col_join
                        - col_gap * 4.0)
                        .max(180.0);

                    egui::Frame::new()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new(outer_inner_w, (body_h - 22.0).max(260.0)));
                            ui.set_max_width(outer_inner_w);

                            // Column header row (pixel-aligned with server row cards)
                            ui.horizontal(|ui| {
                                ui.add_space(10.0);
                                ui.spacing_mut().item_spacing.x = col_gap;
                                for (title, width) in [
                                    ("SERVER", col_server),
                                    ("PLAYERS", col_players),
                                    ("REGION / PING", col_region),
                                    ("VER", col_ver),
                                    ("", col_join),
                                ] {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(width, 18.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            ui.set_min_width(width);
                                            ui.set_max_width(width);
                                            if !title.is_empty() {
                                                ui.label(
                                                    RichText::new(title)
                                                        .color(TEXT_MUTED)
                                                        .size(11.0)
                                                        .strong(),
                                                );
                                            }
                                        },
                                    );
                                }
                            });
                            ui.separator();

                            if filtered.is_empty() {
                                let sub = if self.master_client.is_refreshing() {
                                    "Querying US-West, EU-Central & SA-East relays..."
                                } else {
                                    "Click Refresh, adjust filters, or start your own server in the Host tab."
                                };
                                theme::draw_empty_state(ui, "No servers match your filter", sub);
                            } else {
                                ScrollArea::vertical()
                                    .id_salt("server_table_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        for srv in &filtered {
                                            let is_sel = self.selected_server_id.as_deref()
                                                == Some(srv.id.as_str());
                                            let row_bg = if is_sel { BG_SELECTED } else { BG_CARD_ALT };
                                            let row_border = if is_sel { ACCENT } else { BORDER };

                                            let resp = egui::Frame::new()
                                                .fill(row_bg)
                                                .stroke(Stroke::new(1.0_f32, row_border))
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(egui::Margin::symmetric(10, 9))
                                                .show(ui, |ui| {
                                                    ui.set_min_width(row_inner_w);
                                                    ui.set_max_width(row_inner_w);
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = col_gap;

                                                        // Server name + badges
                                                        ui.allocate_ui_with_layout(
                                                            Vec2::new(col_server, 44.0),
                                                            Layout::top_down(Align::Min),
                                                            |ui| {
                                                                ui.set_min_width(col_server);
                                                                ui.set_max_width(col_server);
                                                                ui.spacing_mut().item_spacing.y = 4.0;
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(&srv.name)
                                                                            .color(TEXT_PRIMARY)
                                                                            .strong()
                                                                            .size(13.5),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                                ui.horizontal_wrapped(|ui| {
                                                                    ui.spacing_mut().item_spacing =
                                                                        Vec2::new(4.0, 3.0);
                                                                    if srv.is_dedicated {
                                                                        theme::badge_pill(
                                                                            ui,
                                                                            "dedicated",
                                                                            ACCENT,
                                                                            BADGE_DED_BG,
                                                                            ACCENT_HOVER,
                                                                        );
                                                                    }
                                                                    if srv.has_lua {
                                                                        theme::badge_pill(
                                                                            ui,
                                                                            "Lua",
                                                                            BADGE_LUA_FG,
                                                                            BADGE_LUA_BG,
                                                                            BADGE_LUA_FG,
                                                                        );
                                                                    }
                                                                    if srv.password_required {
                                                                        theme::badge_pill(
                                                                            ui,
                                                                            "password",
                                                                            STATUS_AMBER,
                                                                            BADGE_PW_BG,
                                                                            STATUS_AMBER,
                                                                        );
                                                                    } else if srv.is_public {
                                                                        theme::badge_pill(
                                                                            ui,
                                                                            "public",
                                                                            STATUS_GREEN,
                                                                            BADGE_PUBLIC_BG,
                                                                            STATUS_GREEN,
                                                                        );
                                                                    }
                                                                });
                                                            },
                                                        );

                                                        // Players + turquoise bar
                                                        ui.allocate_ui_with_layout(
                                                            Vec2::new(col_players, 44.0),
                                                            Layout::left_to_right(Align::Center),
                                                            |ui| {
                                                                ui.set_min_width(col_players);
                                                                ui.set_max_width(col_players);
                                                                theme::draw_player_bar(
                                                                    ui,
                                                                    srv.players,
                                                                    srv.max_players,
                                                                    82.0,
                                                                );
                                                            },
                                                        );

                                                        // Region + Ping
                                                        ui.allocate_ui_with_layout(
                                                            Vec2::new(col_region, 44.0),
                                                            Layout::top_down(Align::Min),
                                                            |ui| {
                                                                ui.set_min_width(col_region);
                                                                ui.set_max_width(col_region);
                                                                ui.add_space(4.0);
                                                                ui.spacing_mut().item_spacing.y = 2.0;
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(&srv.region)
                                                                            .color(TEXT_SECONDARY)
                                                                            .size(12.0),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                                let ping_str = srv
                                                                    .ping_ms
                                                                    .map_or_else(
                                                                        || "--".to_owned(),
                                                                        |ms| format!("{ms} ms"),
                                                                    );
                                                                ui.label(
                                                                    RichText::new(ping_str)
                                                                        .color(theme::ping_color(
                                                                            srv.ping_ms,
                                                                        ))
                                                                        .size(11.5)
                                                                        .strong(),
                                                                );
                                                            },
                                                        );

                                                        // Version
                                                        ui.allocate_ui_with_layout(
                                                            Vec2::new(col_ver, 44.0),
                                                            Layout::left_to_right(Align::Center),
                                                            |ui| {
                                                                ui.set_min_width(col_ver);
                                                                ui.set_max_width(col_ver);
                                                                ui.label(
                                                                    RichText::new(&srv.version)
                                                                        .color(TEXT_MUTED)
                                                                        .size(11.5),
                                                                );
                                                            },
                                                        );

                                                        // Join CTA
                                                        ui.allocate_ui_with_layout(
                                                            Vec2::new(col_join, 44.0),
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                ui.set_min_width(col_join);
                                                                ui.set_max_width(col_join);
                                                                if theme::accent_button(
                                                                    ui,
                                                                    "Join",
                                                                    Vec2::new(62.0, 28.0),
                                                                )
                                                                .clicked()
                                                                {
                                                                    pending_select =
                                                                        Some(srv.id.clone());
                                                                    let pw = if is_sel {
                                                                        self.join_password_input
                                                                            .clone()
                                                                    } else {
                                                                        String::new()
                                                                    };
                                                                    pending_join =
                                                                        Some((srv.clone(), pw));
                                                                }
                                                            },
                                                        );
                                                    });
                                                })
                                                .response;

                                            if resp.interact(egui::Sense::click()).clicked() {
                                                pending_select = Some(srv.id.clone());
                                            }
                                            ui.add_space(5.0);
                                        }
                                    });
                            }
                        });
                },
            );

            ui.add_space(10.0);

            // RIGHT: Detail Panel
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, body_h),
                Layout::top_down(Align::Min),
                |ui| {
                    theme::card_frame().show(ui, |ui| {
                        ui.set_min_size(Vec2::new(right_w - 30.0, body_h - 30.0));
                        if let Some(ref srv) = selected_server {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&srv.name)
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(18.0),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let fav = self.profile.is_favorite(srv);
                                    let fav_lbl = if fav { "Saved" } else { "+ Save" };
                                    if theme::secondary_button(ui, fav_lbl, Vec2::new(66.0, 24.0))
                                        .clicked()
                                    {
                                        let added = self.profile.toggle_favorite(srv);
                                        self.persist_profile(true);
                                        self.set_toast(
                                            ToastLevel::Info,
                                            if added {
                                                format!("Added {} to Favorites.", srv.name)
                                            } else {
                                                format!("Removed {} from Favorites.", srv.name)
                                            },
                                        );
                                    }
                                });
                            });

                            let tag_line = if srv.tags.is_empty() {
                                "community".to_owned()
                            } else {
                                srv.tags.join(", ")
                            };
                            ui.label(
                                RichText::new(format!(
                                    "{} of {} playing  ·  {}  ·  {}",
                                    srv.players, srv.max_players, srv.version, tag_line
                                ))
                                .color(ACCENT)
                                .size(12.0),
                            );

                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(&srv.description)
                                    .color(TEXT_SECONDARY)
                                    .size(13.0),
                            );
                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(8.0);

                            // Metadata grid
                            egui::Grid::new("detail_meta_grid")
                                .num_columns(2)
                                .spacing([12.0, 8.0])
                                .show(ui, |ui| {
                                    let (addr_lbl, addr_val) = if !srv.address.is_empty() {
                                        ("Address", srv.address.as_str())
                                    } else {
                                        ("Room Code", srv.room_code.as_str())
                                    };
                                    ui.label(RichText::new(addr_lbl).color(TEXT_MUTED).size(12.5));
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(addr_val)
                                                .color(TEXT_PRIMARY)
                                                .monospace()
                                                .size(12.5),
                                        );
                                        if ui.small_button("Copy").clicked() {
                                            ui.ctx().copy_text(addr_val.to_owned());
                                            self.set_toast(
                                                ToastLevel::Info,
                                                format!("Copied {addr_val}"),
                                            );
                                        }
                                    });
                                    ui.end_row();

                                    if !srv.room_code.is_empty() && !srv.address.is_empty() {
                                        ui.label(
                                            RichText::new("Room Code").color(TEXT_MUTED).size(12.5),
                                        );
                                        ui.label(
                                            RichText::new(&srv.room_code)
                                                .color(TEXT_PRIMARY)
                                                .monospace()
                                                .size(12.5),
                                        );
                                        ui.end_row();
                                    }

                                    ui.label(RichText::new("Region").color(TEXT_MUTED).size(12.5));
                                    let ping_txt = srv
                                        .ping_ms
                                        .map_or_else(|| "n/a".to_owned(), |ms| format!("{ms} ms"));
                                    ui.label(
                                        RichText::new(format!("{}  ·  {}", srv.region, ping_txt))
                                            .color(TEXT_PRIMARY)
                                            .size(12.5),
                                    );
                                    ui.end_row();

                                    ui.label(
                                        RichText::new("Password").color(TEXT_MUTED).size(12.5),
                                    );
                                    if srv.password_required {
                                        ui.label(
                                            RichText::new("Required")
                                                .color(STATUS_AMBER)
                                                .strong()
                                                .size(12.5),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("None")
                                                .color(STATUS_GREEN)
                                                .size(12.5),
                                        );
                                    }
                                    ui.end_row();

                                    ui.label(RichText::new("Runtime").color(TEXT_MUTED).size(12.5));
                                    ui.horizontal(|ui| {
                                        if srv.is_dedicated {
                                            theme::badge_pill(
                                                ui,
                                                "Dedicated",
                                                ACCENT,
                                                BADGE_DED_BG,
                                                ACCENT_HOVER,
                                            );
                                        } else {
                                            theme::badge_pill(
                                                ui,
                                                "Peer Hosted",
                                                TEXT_SECONDARY,
                                                BG_CARD_ALT,
                                                BORDER_STRONG,
                                            );
                                        }
                                        if srv.has_lua {
                                            theme::badge_pill(
                                                ui,
                                                "Lua 5.4",
                                                BADGE_LUA_FG,
                                                BADGE_LUA_BG,
                                                BADGE_LUA_FG,
                                            );
                                        }
                                    });
                                    ui.end_row();
                                });

                            ui.add_space(10.0);
                            if !srv.tags.is_empty() {
                                ui.label(RichText::new("Tags").color(TEXT_MUTED).size(12.0));
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    for tag in &srv.tags {
                                        theme::badge_pill(
                                            ui,
                                            tag,
                                            TEXT_SECONDARY,
                                            BG_CARD_ALT,
                                            BORDER_STRONG,
                                        );
                                    }
                                });
                                ui.add_space(10.0);
                            }

                            if srv.password_required {
                                ui.label(
                                    RichText::new("Server Password")
                                        .color(STATUS_AMBER)
                                        .size(12.0)
                                        .strong(),
                                );
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut self.join_password_input)
                                            .password(!self.show_join_password)
                                            .hint_text("Enter server password...")
                                            .desired_width((right_w - 110.0).max(160.0)),
                                    );
                                    let vis_lbl = if self.show_join_password { "Hide" } else { "Show" };
                                    if ui.small_button(vis_lbl).clicked() {
                                        self.show_join_password = !self.show_join_password;
                                    }
                                });
                                ui.add_space(10.0);
                            }

                            ui.add_space(6.0);
                            let join_cta = format!("Join {}", srv.name);
                            if theme::accent_button(
                                ui,
                                &join_cta,
                                Vec2::new(ui.available_width(), 40.0),
                            )
                            .clicked()
                            {
                                pending_join = Some((srv.clone(), self.join_password_input.clone()));
                            }
                            ui.add_space(6.0);
                            if theme::secondary_button(
                                ui,
                                "Join Running Game (No New Window)",
                                Vec2::new(ui.available_width(), 32.0),
                            )
                            .on_hover_text("Writes auto_join.json so your already-running game connects within ~1 second.")
                            .clicked()
                            {
                                pending_join_running =
                                    Some((srv.clone(), self.join_password_input.clone()));
                            }

                            if self.profile.runner_exe_path.trim().is_empty() {
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new("Runner .exe not set yet.")
                                            .color(TEXT_MUTED)
                                            .size(11.5),
                                    );
                                    if ui.link("Configure in Settings ->").clicked() {
                                        self.tab = LauncherTab::Settings;
                                    }
                                });
                            }
                        } else {
                            theme::draw_empty_state(
                                ui,
                                "Select a server",
                                "Pick any server from the list to inspect details and join.",
                            );
                        }
                    });
                },
            );
        });

        if let Some(sel) = pending_select {
            if self.selected_server_id.as_deref() != Some(sel.as_str()) {
                self.join_password_input.clear();
            }
            self.selected_server_id = Some(sel);
        }
        if let Some((srv, pw)) = pending_join {
            self.try_join_server(&srv, &pw);
        }
        if let Some((srv, pw)) = pending_join_running {
            self.try_join_running_game(&srv, &pw);
        }
    }

    fn render_friends_tab(&mut self, ui: &mut Ui) {
        let mut join_fav: Option<(ServerEntry, String)> = None;
        let mut remove_fav_idx: Option<usize> = None;
        let mut remove_friend_idx: Option<usize> = None;
        let mut copied_friend = false;

        ScrollArea::vertical().show(ui, |ui| {
            theme::card_frame().show(ui, |ui| {
                ui.label(
                    RichText::new("Favorite Servers")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(16.0),
                );
                ui.add_space(6.0);
                if self.profile.favorite_servers.is_empty() {
                    ui.label(
                        RichText::new(
                            "No favorite servers saved yet. Click '+ Save' in the Servers tab to pin one.",
                        )
                        .color(TEXT_MUTED)
                        .size(12.5),
                    );
                } else {
                    for (idx, fav) in self.profile.favorite_servers.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&fav.name).strong().color(TEXT_PRIMARY));
                            if fav.password_required {
                                theme::badge_pill(ui, "password", STATUS_AMBER, BG_CARD, STATUS_AMBER);
                            }
                            let target = if !fav.address.is_empty() {
                                &fav.address
                            } else {
                                &fav.room_code
                            };
                            ui.label(RichText::new(target).monospace().color(ACCENT).size(12.0));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Remove").clicked() {
                                    remove_fav_idx = Some(idx);
                                }
                                let pw_key = if !fav.address.is_empty() {
                                    fav.address.clone()
                                } else {
                                    format!("fav:{}:{}", idx, fav.room_code)
                                };
                                let clicked_join =
                                    theme::accent_button(ui, "Join", Vec2::new(62.0, 24.0))
                                        .clicked();
                                let mut submitted_pw = false;
                                let pw_val = if fav.password_required {
                                    let entry = self
                                        .favorite_join_passwords
                                        .entry(pw_key)
                                        .or_default();
                                    let resp = ui.add(
                                        TextEdit::singleline(entry)
                                            .password(true)
                                            .hint_text("Password")
                                            .desired_width(110.0),
                                    );
                                    if resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                    {
                                        submitted_pw = true;
                                    }
                                    entry.clone()
                                } else {
                                    String::new()
                                };
                                if clicked_join || submitted_pw {
                                    join_fav = Some((
                                        ServerEntry {
                                            id: format!("fav-{idx}"),
                                            name: fav.name.clone(),
                                            description: fav.notes.clone(),
                                            address: fav.address.clone(),
                                            room_code: fav.room_code.clone(),
                                            relay_addr: fav.relay_addr.clone(),
                                            region: "Favorite".to_owned(),
                                            players: 0,
                                            max_players: if fav.is_dedicated { 32 } else { 8 },
                                            ping_ms: None,
                                            version: format!("v{LAUNCHER_VERSION}"),
                                            tags: Vec::new(),
                                            is_public: true,
                                            password_required: fav.password_required,
                                            is_dedicated: fav.is_dedicated,
                                            has_lua: false,
                                            source_relay: fav.relay_addr.clone(),
                                        },
                                        pw_val,
                                    ));
                                }
                            });
                        });
                        ui.separator();
                    }
                }
            });

            ui.add_space(12.0);

            theme::card_frame().show(ui, |ui| {
                ui.label(
                    RichText::new("Friends")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(16.0),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.new_friend_name)
                            .hint_text("Display Name")
                            .desired_width(160.0),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.new_friend_uid)
                            .hint_text("Player UID or Server IP:Port")
                            .desired_width(230.0),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.new_friend_notes)
                            .hint_text("Notes")
                            .desired_width(170.0),
                    );
                    if theme::accent_button(ui, "Add Friend", Vec2::new(94.0, 26.0)).clicked() {
                        let name = sanitize_display_name(&self.new_friend_name);
                        if !self.new_friend_name.trim().is_empty() {
                            self.profile.friends.push(FriendEntry {
                                display_name: name,
                                player_uid: self.new_friend_uid.trim().to_owned(),
                                last_server: String::new(),
                                last_address: String::new(),
                                notes: self.new_friend_notes.trim().to_owned(),
                            });
                            self.new_friend_name.clear();
                            self.new_friend_uid.clear();
                            self.new_friend_notes.clear();
                            self.persist_profile(false);
                        }
                    }
                });
                ui.add_space(8.0);
                if self.profile.friends.is_empty() {
                    ui.label(
                        RichText::new("No friends added yet.").color(TEXT_MUTED).size(12.5),
                    );
                } else {
                    for (idx, friend) in self.profile.friends.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("@{}", friend.display_name))
                                    .color(ACCENT)
                                    .strong(),
                            );
                            if !friend.player_uid.is_empty() {
                                ui.label(
                                    RichText::new(&friend.player_uid)
                                        .monospace()
                                        .color(TEXT_MUTED)
                                        .size(11.5),
                                );
                            }
                            if !friend.notes.is_empty() {
                                ui.label(
                                    RichText::new(&friend.notes)
                                        .color(TEXT_SECONDARY)
                                        .size(12.0),
                                );
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Remove").clicked() {
                                    remove_friend_idx = Some(idx);
                                }
                                if !friend.player_uid.is_empty() && ui.small_button("Copy").clicked()
                                {
                                    ui.ctx().copy_text(friend.player_uid.clone());
                                    copied_friend = true;
                                }
                            });
                        });
                        ui.separator();
                    }
                }
            });
        });

        if let Some(i) = remove_fav_idx {
            self.profile.favorite_servers.remove(i);
            self.persist_profile(false);
        }
        if let Some(i) = remove_friend_idx {
            self.profile.friends.remove(i);
            self.persist_profile(false);
        }
        if copied_friend {
            self.set_toast(ToastLevel::Info, "Copied friend identifier.");
        }
        if let Some((srv, pw)) = join_fav {
            if srv.password_required && pw.trim().is_empty() {
                self.set_toast(
                    ToastLevel::Error,
                    format!("{} requires a password — enter it next to Join.", srv.name),
                );
            } else {
                self.try_join_server(&srv, &pw);
            }
        }
    }

    fn render_profile_tab(&mut self, ui: &mut Ui) {
        theme::card_frame().show(ui, |ui| {
            ui.label(
                RichText::new("Online Profile")
                    .color(TEXT_PRIMARY)
                    .strong()
                    .size(18.0),
            );
            ui.label(
                RichText::new(
                    "Your persistent Player UID links your SQLite money, inventory, and garage across dedicated servers.",
                )
                .color(TEXT_MUTED)
                .size(12.5),
            );
            ui.add_space(12.0);

            egui::Grid::new("profile_grid")
                .num_columns(2)
                .spacing([16.0, 10.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Display Name").color(TEXT_SECONDARY));
                    ui.add(
                        TextEdit::singleline(&mut self.profile.display_name).desired_width(260.0),
                    );
                    ui.end_row();

                    ui.label(RichText::new("Persistent Player UID").color(TEXT_SECONDARY));
                    ui.horizontal(|ui| {
                        let shown_uid =
                            display_player_uid(&self.profile.player_uid, self.show_player_uid);
                        ui.label(
                            RichText::new(shown_uid)
                                .monospace()
                                .color(ACCENT)
                                .size(13.0),
                        );
                        let toggle_lbl = if self.show_player_uid { "Hide" } else { "Reveal" };
                        if ui.small_button(toggle_lbl).clicked() {
                            self.show_player_uid = !self.show_player_uid;
                        }
                        if ui.small_button("Copy UID").clicked() {
                            ui.ctx().copy_text(self.profile.player_uid.clone());
                            self.set_toast(ToastLevel::Info, "Copied Player UID.");
                        }
                        if ui.small_button("Regenerate").clicked() {
                            self.profile.player_uid = generate_player_uid();
                            self.sync_uid_with_trainer(false, false);
                            self.persist_profile(false);
                        }
                        if ui
                            .small_button("Sync with Trainer")
                            .on_hover_text("Unify your Player UID with karmaStuff/karmaConfig.ini so Dedicated Server admin permissions & SQLite accounts match in both the Launcher and Trainer.")
                            .clicked()
                        {
                            self.sync_uid_with_trainer(true, true);
                        }
                    });
                    ui.end_row();

                    if !self.uid_sync_status.is_empty() {
                        ui.label(RichText::new("Trainer UID Sync").color(TEXT_SECONDARY));
                        ui.label(
                            RichText::new(&self.uid_sync_status)
                                .color(STATUS_GREEN)
                                .size(11.5),
                        );
                        ui.end_row();
                    }

                    ui.label(RichText::new("Profile File").color(TEXT_SECONDARY));
                    ui.label(
                        RichText::new(self.profile_path.display().to_string())
                            .monospace()
                            .color(TEXT_MUTED)
                            .size(11.5),
                    );
                    ui.end_row();
                });

            ui.add_space(14.0);
            if theme::accent_button(ui, "Save Profile", Vec2::new(130.0, 32.0)).clicked() {
                self.sync_uid_with_trainer(false, false);
                self.persist_profile(false);
            }
        });
    }

    fn render_characters_tab(&mut self, ui: &mut Ui) {
        let mut select_id: Option<String> = None;
        let mut delete_idx: Option<usize> = None;

        ui.columns(2, |cols| {
            theme::card_frame().show(&mut cols[0], |ui| {
                ui.label(
                    RichText::new("Saved Characters")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(16.0),
                );
                ui.label(
                    RichText::new("Selected character model hash is passed into auto_join.json on launch.")
                        .color(TEXT_MUTED)
                        .size(12.0),
                );
                ui.add_space(8.0);
                for (idx, ch) in self.profile.characters.iter().enumerate() {
                    let active = self.profile.selected_character_id.as_deref() == Some(&ch.id);
                    egui::Frame::new()
                        .fill(if active { BG_SELECTED } else { BG_CARD_ALT })
                        .stroke(Stroke::new(1.0_f32, if active { ACCENT } else { BORDER }))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&ch.name).strong().color(TEXT_PRIMARY));
                                if active {
                                    theme::badge_pill(
                                        ui,
                                        "ACTIVE",
                                        ACCENT,
                                        ACCENT_SOFT_BG,
                                        ACCENT,
                                    );
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if self.profile.characters.len() > 1
                                        && ui.small_button("Delete").clicked()
                                    {
                                        delete_idx = Some(idx);
                                    }
                                    if !active && ui.small_button("Select").clicked() {
                                        select_id = Some(ch.id.clone());
                                    }
                                });
                            });
                            if !ch.model_hash.is_empty() {
                                ui.label(
                                    RichText::new(format!("Model: {}", ch.model_hash))
                                        .monospace()
                                        .color(ACCENT)
                                        .size(11.5),
                                );
                            }
                            if !ch.notes.is_empty() {
                                ui.label(
                                    RichText::new(&ch.notes).color(TEXT_MUTED).size(11.5),
                                );
                            }
                        });
                    ui.add_space(6.0);
                }
            });

            theme::card_frame().show(&mut cols[1], |ui| {
                ui.label(
                    RichText::new("Add Character Preset")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(16.0),
                );
                ui.add_space(8.0);
                ui.label(RichText::new("Character Name").color(TEXT_SECONDARY));
                ui.add(
                    TextEdit::singleline(&mut self.new_char_name)
                        .hint_text("e.g. Street Racer")
                        .desired_width(260.0),
                );
                ui.add_space(6.0);
                ui.label(RichText::new("Model Hash (hex or empty for default)").color(TEXT_SECONDARY));
                ui.add(
                    TextEdit::singleline(&mut self.new_char_hash)
                        .hint_text("e.g. 0x6b13b6b43f959856")
                        .desired_width(260.0),
                );
                ui.add_space(6.0);
                ui.label(RichText::new("Notes").color(TEXT_SECONDARY));
                ui.add(
                    TextEdit::singleline(&mut self.new_char_notes)
                        .hint_text("Roleplay / Free-Roam loadout notes")
                        .desired_width(260.0),
                );
                ui.add_space(12.0);
                if theme::accent_button(ui, "Create & Select", Vec2::new(140.0, 32.0)).clicked() {
                    let cname = self.new_char_name.trim();
                    if cname.is_empty() {
                        self.set_toast(ToastLevel::Error, "Enter a character name.");
                    } else {
                        let id = format!("char-{}", generate_player_uid().chars().take(8).collect::<String>());
                        self.profile.characters.push(CharacterPreset {
                            id: id.clone(),
                            name: cname.to_owned(),
                            model_hash: self.new_char_hash.trim().to_owned(),
                            notes: self.new_char_notes.trim().to_owned(),
                        });
                        self.profile.selected_character_id = Some(id);
                        self.new_char_name.clear();
                        self.new_char_hash.clear();
                        self.new_char_notes.clear();
                        self.persist_profile(false);
                    }
                }
            });
        });

        if let Some(id) = select_id {
            self.profile.selected_character_id = Some(id);
            self.persist_profile(false);
        }
        if let Some(idx) = delete_idx {
            let removed = self.profile.characters.remove(idx);
            if self.profile.selected_character_id.as_deref() == Some(removed.id.as_str()) {
                self.profile.selected_character_id =
                    self.profile.characters.first().map(|c| c.id.clone());
            }
            self.persist_profile(false);
        }
    }

    fn render_host_tab(&mut self, ui: &mut Ui) {
        let running = self.host_proc.is_running();
        let total_w = ui.available_width();
        let left_w = (total_w * 0.48).max(400.0);
        let right_w = (total_w - left_w - 14.0).max(360.0);
        let avail_h = ui.available_height().max(360.0);

        ui.horizontal_top(|ui| {
            // LEFT: server.toml configuration form
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, avail_h),
                Layout::top_down(Align::Min),
                |ui| {
                    theme::card_frame().show(ui, |ui| {
                        ui.label(
                            RichText::new("Dedicated Server Configuration (server.toml)")
                                .color(TEXT_PRIMARY)
                                .strong()
                                .size(15.5),
                        );
                        ui.add_space(6.0);
                        ScrollArea::vertical()
                            .id_salt("host_cfg_scroll")
                            .max_height(avail_h - 100.0)
                            .show(ui, |ui| {
                                egui::Grid::new("host_form_grid")
                                    .num_columns(2)
                                    .spacing([12.0, 8.0])
                                    .show(ui, |ui| {
                                        let hc = &mut self.profile.host_config;
                                        ui.label("Server Name");
                                        ui.add(TextEdit::singleline(&mut hc.name).desired_width(240.0));
                                        ui.end_row();

                                        ui.label("Description");
                                        ui.add(
                                            TextEdit::multiline(&mut hc.description)
                                                .desired_rows(2)
                                                .desired_width(240.0),
                                        );
                                        ui.end_row();

                                        ui.label("Tags");
                                        ui.add(
                                            TextEdit::singleline(&mut hc.tags)
                                                .hint_text("freeroam, economy, lua")
                                                .desired_width(240.0),
                                        );
                                        ui.end_row();

                                        ui.label("Max Players");
                                        ui.add(egui::Slider::new(&mut hc.max_players, 2..=64));
                                        ui.end_row();

                                        ui.label("UDP Bind Addr");
                                        ui.add(
                                            TextEdit::singleline(&mut hc.bind_addr)
                                                .desired_width(240.0),
                                        );
                                        ui.end_row();

                                        ui.label("Public Addr (opt)");
                                        ui.add(
                                            TextEdit::singleline(&mut hc.public_addr)
                                                .hint_text("Auto-detect via relay if blank")
                                                .desired_width(240.0),
                                        );
                                        ui.end_row();

                                        ui.label("Password (opt)");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                TextEdit::singleline(&mut hc.password)
                                                    .password(!self.show_host_password)
                                                    .desired_width(185.0),
                                            );
                                            if ui
                                                .small_button(if self.show_host_password {
                                                    "Hide"
                                                } else {
                                                    "Show"
                                                })
                                                .clicked()
                                            {
                                                self.show_host_password = !self.show_host_password;
                                            }
                                        });
                                        ui.end_row();

                                        ui.label("Master List");
                                        ui.checkbox(
                                            &mut hc.register_master_list,
                                            "Register on Public Master Relays",
                                        );
                                        ui.end_row();

                                        ui.label("Friendly Fire");
                                        ui.checkbox(
                                            &mut hc.friendly_fire,
                                            "Enable PvP (Friendly Fire)",
                                        );
                                        ui.end_row();

                                        ui.label("Fair Play");
                                        ui.checkbox(
                                            &mut hc.fair_play_no_godmode,
                                            "Disable God Mode (Fair Play)",
                                        );
                                        ui.end_row();

                                        ui.label("Trainer Menu");
                                        ui.horizontal(|ui| {
                                            let cur = normalize_trainer_menu_policy(
                                                &hc.allow_trainer_menu,
                                            );
                                            for (val, lbl) in [
                                                ("everyone", "Everyone"),
                                                ("admins", "Admins Only"),
                                                ("off", "Disabled"),
                                            ] {
                                                if ui.selectable_label(cur == val, lbl).clicked() {
                                                    hc.allow_trainer_menu = val.to_owned();
                                                }
                                            }
                                        });
                                        ui.end_row();

                                        ui.label("Admins (opt)");
                                        ui.add(
                                            TextEdit::singleline(&mut hc.admins)
                                                .hint_text("Comma-separated player UIDs or names")
                                                .desired_width(240.0),
                                        );
                                        ui.end_row();

                                        ui.label("SQLite DB Path");
                                        ui.add(
                                            TextEdit::singleline(&mut hc.db_path)
                                                .desired_width(240.0),
                                        );
                                        ui.end_row();

                                        ui.label("Lua Resources Dir");
                                        ui.add(
                                            TextEdit::singleline(&mut hc.resources_dir)
                                                .desired_width(240.0),
                                        );
                                        ui.end_row();

                                        ui.label("Server Binary");
                                        ui.add(
                                            TextEdit::singleline(&mut hc.server_exe_path)
                                                .desired_width(240.0),
                                        );
                                        ui.end_row();
                                    });
                            });

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if !running {
                                if theme::accent_button(
                                    ui,
                                    "Start Server",
                                    Vec2::new(130.0, 32.0),
                                )
                                .clicked()
                                {
                                    self.persist_profile(true);
                                    let cfg = self.profile.host_config.clone();
                                    match self.host_proc.start(&cfg) {
                                        Ok(()) => self.set_toast(
                                            ToastLevel::Success,
                                            "Dedicated server started.",
                                        ),
                                        Err(e) => self.set_toast(ToastLevel::Error, format!("{e}")),
                                    }
                                }
                            } else {
                                let stop_btn = egui::Button::new(
                                    RichText::new("Stop Server")
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(13.0),
                                )
                                .fill(STATUS_RED)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(130.0, 32.0));
                                if ui.add(stop_btn).clicked() {
                                    self.host_proc.stop();
                                    self.set_toast(ToastLevel::Info, "Dedicated server stopped.");
                                }
                            }
                            if theme::secondary_button(
                                ui,
                                "Write server.toml",
                                Vec2::new(136.0, 32.0),
                            )
                            .clicked()
                            {
                                let path = resolve_server_toml_path(&self.profile.host_config);
                                if let Some(parent) = path.parent()
                                    && !parent.as_os_str().is_empty()
                                {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                                let content = generate_server_toml(&self.profile.host_config);
                                match std::fs::write(&path, content) {
                                    Ok(()) => {
                                        self.persist_profile(true);
                                        self.set_toast(
                                            ToastLevel::Success,
                                            format!("Wrote {}", path.display()),
                                        );
                                    }
                                    Err(e) => self.set_toast(
                                        ToastLevel::Error,
                                        format!("Failed to write server.toml: {e}"),
                                    ),
                                }
                            }
                        });
                    });
                },
            );

            ui.add_space(10.0);

            // RIGHT: Live Console & Commands
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, avail_h),
                Layout::top_down(Align::Min),
                |ui| {
                    theme::card_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Server Console")
                                    .color(TEXT_PRIMARY)
                                    .strong()
                                    .size(15.5),
                            );
                            if running {
                                let up = self.host_proc.uptime_secs().unwrap_or(0);
                                theme::badge_pill(
                                    ui,
                                    &format!("RUNNING  {up}s"),
                                    STATUS_GREEN,
                                    BADGE_PUBLIC_BG,
                                    STATUS_GREEN,
                                );
                            } else {
                                theme::badge_pill(
                                    ui,
                                    "STOPPED",
                                    TEXT_MUTED,
                                    BG_CARD_ALT,
                                    BORDER_STRONG,
                                );
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Clear").clicked() {
                                    self.host_proc.clear_logs();
                                }
                                if running {
                                    for quick in ["reload", "players", "status"] {
                                        if ui.small_button(quick).clicked() {
                                            let _ = self.host_proc.send_command(quick);
                                        }
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0);

                        egui::Frame::new()
                            .fill(BG_INPUT)
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                let logs = self.host_proc.snapshot_logs();
                                ScrollArea::vertical()
                                    .id_salt("host_console_scroll")
                                    .stick_to_bottom(true)
                                    .min_scrolled_height((avail_h - 140.0).max(200.0))
                                    .max_height((avail_h - 140.0).max(200.0))
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        if logs.is_empty() {
                                            ui.label(
                                                RichText::new(
                                                    "Server output will stream here once started. Commands: status, players, say <msg>, reload, kick <id>, stop.",
                                                )
                                                .monospace()
                                                .color(TEXT_MUTED)
                                                .size(11.5),
                                            );
                                        } else {
                                            for line in &logs {
                                                let col = if line.starts_with('>') {
                                                    ACCENT
                                                } else if line.contains("[stderr]") {
                                                    STATUS_RED
                                                } else {
                                                    TEXT_SECONDARY
                                                };
                                                ui.label(
                                                    RichText::new(line)
                                                        .font(FontId::monospace(11.5))
                                                        .color(col),
                                                );
                                            }
                                        }
                                    });
                            });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let resp = ui.add(
                                TextEdit::singleline(&mut self.host_console_input)
                                    .hint_text("Enter console command (e.g. say Welcome!, status, reload)")
                                    .desired_width((right_w - 120.0).max(180.0)),
                            );
                            let send_clicked =
                                theme::accent_button(ui, "Send", Vec2::new(72.0, 26.0)).clicked();
                            let enter_pressed =
                                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if send_clicked || enter_pressed {
                                let cmd = std::mem::take(&mut self.host_console_input);
                                if let Err(e) = self.host_proc.send_command(&cmd) {
                                    self.set_toast(ToastLevel::Error, format!("{e}"));
                                }
                            }
                        });
                    });
                },
            );
        });
    }

    fn render_settings_tab(&mut self, ui: &mut Ui) {
        let mut remove_relay_idx: Option<usize> = None;
        ScrollArea::vertical().show(ui, |ui| {
            theme::card_frame().show(ui, |ui| {
                ui.label(
                    RichText::new("Universal DirectX 12 Runner Setup")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(16.0),
                );
                ui.label(
                    RichText::new(
                        "Clicking Join stages the pure Online-Only DLL (zero trainer cheats), writes karmaStuff/auto_join.json, and starts your configured DirectX 12 runner.",
                    )
                    .color(TEXT_MUTED)
                    .size(12.5),
                );
                ui.add_space(10.0);

                let mut pending_pick: Option<PathBuf> = None;
                let mut run_auto_detect = false;

                egui::Grid::new("settings_runner_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        ui.label("Runner Executable (.exe)");
                        ui.horizontal(|ui| {
                            ui.add(
                                TextEdit::singleline(&mut self.profile.runner_exe_path)
                                    .hint_text("Select your PC DirectX 12 runner or engine .exe")
                                    .desired_width(300.0),
                            );
                            if ui.button("Browse...").clicked()
                                && let Some(picked) = browse_for_runner_exe()
                            {
                                pending_pick = Some(PathBuf::from(picked));
                            }
                            if theme::secondary_button(ui, "Auto-Detect", Vec2::new(92.0, 24.0))
                                .on_hover_text("Automatically scan for PC DirectX 12 runner & engine folders (drills through desktop launcher roots into engines\\*\\bin).")
                                .clicked()
                            {
                                run_auto_detect = true;
                            }
                            let trimmed = self.profile.runner_exe_path.trim();
                            if trimmed.is_empty() {
                                theme::badge_pill(
                                    ui,
                                    "NOT SET",
                                    STATUS_AMBER,
                                    BADGE_PW_BG,
                                    STATUS_AMBER,
                                );
                            } else {
                                let p = PathBuf::from(trimmed);
                                let is_bare_launcher_root = p.is_file()
                                    && p.parent().is_some_and(|dir| {
                                        is_desktop_launcher_root(dir, &p)
                                            && !dir.join("mods").is_dir()
                                    });
                                if !p.is_file() {
                                    theme::badge_pill(
                                        ui,
                                        "MISSING",
                                        STATUS_RED,
                                        BG_CARD_ALT,
                                        STATUS_RED,
                                    );
                                } else if is_console_pe_binary(&p) {
                                    theme::badge_pill(
                                        ui,
                                        "CONSOLE BIN",
                                        STATUS_AMBER,
                                        BADGE_PW_BG,
                                        STATUS_AMBER,
                                    );
                                } else if is_bare_launcher_root {
                                    theme::badge_pill(
                                        ui,
                                        "LAUNCHER ROOT",
                                        STATUS_AMBER,
                                        BADGE_PW_BG,
                                        STATUS_AMBER,
                                    );
                                } else {
                                    theme::badge_pill(
                                        ui,
                                        "FOUND",
                                        STATUS_GREEN,
                                        BADGE_PUBLIC_BG,
                                        STATUS_GREEN,
                                    );
                                }
                            }
                        });
                        ui.end_row();

                        let cur_trimmed = self.profile.runner_exe_path.trim();
                        if !cur_trimmed.is_empty() {
                            let cur_p = PathBuf::from(cur_trimmed);
                            if cur_p.is_file()
                                && cur_p.parent().is_some_and(|dir| {
                                    is_desktop_launcher_root(dir, &cur_p)
                                        && !dir.join("mods").is_dir()
                                })
                                && let Some(resolved) = resolve_best_runner_exe_from_path(&cur_p)
                                && resolved.exe_path != cur_p
                            {
                                ui.label("");
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "Inner engine detected: {}",
                                            resolved.exe_path.display()
                                        ))
                                        .color(STATUS_AMBER)
                                        .size(11.5),
                                    );
                                    if ui.small_button("Use Engine .exe").clicked() {
                                        pending_pick = Some(resolved.exe_path);
                                    }
                                });
                                ui.end_row();
                            }
                        }

                        if !self.detected_runners.is_empty() {
                            ui.label("Detected Engines");
                            ui.vertical(|ui| {
                                for cand in &self.detected_runners {
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Use").clicked() {
                                            pending_pick = Some(cand.exe_path.clone());
                                        }
                                        ui.label(
                                            RichText::new(&cand.label)
                                                .color(TEXT_PRIMARY)
                                                .size(12.0),
                                        );
                                        if cand.has_agility_sdk {
                                            theme::badge_pill(
                                                ui,
                                                "DX12",
                                                STATUS_GREEN,
                                                BADGE_PUBLIC_BG,
                                                STATUS_GREEN,
                                            );
                                        }
                                        if cand.has_karma_installed {
                                            theme::badge_pill(
                                                ui,
                                                "KARMA",
                                                ACCENT,
                                                ACCENT_SOFT_BG,
                                                ACCENT,
                                            );
                                        }
                                        if cand.has_trainer_uid {
                                            theme::badge_pill(
                                                ui,
                                                "UID",
                                                BADGE_LUA_FG,
                                                BADGE_LUA_BG,
                                                BADGE_LUA_FG,
                                            );
                                        }
                                        if cand.is_mods_coex {
                                            theme::badge_pill(
                                                ui,
                                                "MODS COEX",
                                                STATUS_AMBER,
                                                BADGE_PW_BG,
                                                STATUS_AMBER,
                                            );
                                        }
                                    });
                                    ui.label(
                                        RichText::new(cand.exe_path.display().to_string())
                                            .monospace()
                                            .color(TEXT_MUTED)
                                            .size(11.0),
                                    );
                                }
                            });
                            ui.end_row();
                        }

                        ui.label("");
                        ui.label(
                            RichText::new(
                                "Tip: click Auto-Detect to scan for your PC DirectX 12 engine folder automatically (it skips desktop launcher roots and console binaries). Picking a runner also unifies your Player UID with karmaStuff/karmaConfig.ini.",
                            )
                            .color(TEXT_MUTED)
                            .size(11.5),
                        );
                        ui.end_row();

                        ui.label("Launch Arguments (opt)");
                        ui.add(
                            TextEdit::singleline(&mut self.profile.runner_launch_args)
                                .hint_text("Optional command-line flags passed to the runner")
                                .desired_width(380.0),
                        );
                        ui.end_row();

                        ui.label("Proxy DLL Install Mode");
                        ui.horizontal(|ui| {
                            ui.radio_value(
                                &mut self.profile.install_mode,
                                DllInstallMode::DxgiDll,
                                DllInstallMode::DxgiDll.label(),
                            );
                            ui.radio_value(
                                &mut self.profile.install_mode,
                                DllInstallMode::VersionDll,
                                DllInstallMode::VersionDll.label(),
                            );
                        });
                        ui.end_row();
                    });

                if run_auto_detect {
                    let found = auto_detect_runner_candidates(&self.profile.runner_exe_path);
                    let count = found.len();
                    self.detected_runners = found;
                    if count == 0 {
                        self.set_toast(
                            ToastLevel::Info,
                            "No PC DirectX 12 engine folder found automatically — use Browse... to pick your engine .exe.",
                        );
                    } else if count == 1 {
                        pending_pick = Some(self.detected_runners[0].exe_path.clone());
                    } else {
                        self.set_toast(
                            ToastLevel::Success,
                            format!(
                                "Found {count} PC DirectX 12 engine candidates — click Use on the one you want."
                            ),
                        );
                    }
                }
                if let Some(pick) = pending_pick {
                    self.apply_runner_exe_selection(pick);
                }
            });

            ui.add_space(12.0);

            theme::card_frame().show(ui, |ui| {
                ui.label(
                    RichText::new("Master Relay Endpoints")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(16.0),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "Built-in relays: US-West ({OFFICIAL_US_WEST_RELAY}) · EU-Central ({OFFICIAL_EU_CENTRAL_RELAY}) · SA-East ({OFFICIAL_SA_EAST_RELAY})"
                    ))
                    .monospace()
                    .color(TEXT_SECONDARY)
                    .size(12.0),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.new_custom_relay)
                            .hint_text("Add custom relay (host:27019)")
                            .desired_width(260.0),
                    );
                    if theme::accent_button(ui, "Add Relay", Vec2::new(88.0, 26.0)).clicked() {
                        let ep = self.new_custom_relay.trim();
                        if !ep.is_empty() {
                            self.profile.custom_relays.push(ep.to_owned());
                            self.new_custom_relay.clear();
                            self.persist_profile(false);
                            self.master_client
                                .trigger_refresh(&self.profile.custom_relays);
                        }
                    }
                });
                ui.add_space(6.0);
                for (idx, ep) in self.profile.custom_relays.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(ep).monospace().color(ACCENT));
                        if ui.small_button("Remove").clicked() {
                            remove_relay_idx = Some(idx);
                        }
                    });
                }
            });

            ui.add_space(12.0);

            theme::card_frame().show(ui, |ui| {
                ui.label(
                    RichText::new("Launcher Updates")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(16.0),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("Current version: v{LAUNCHER_VERSION}"))
                        .monospace()
                        .color(TEXT_SECONDARY)
                        .size(12.5),
                );
                ui.add_space(4.0);
                match &self.update_status {
                    UpdateCheckStatus::Idle => {
                        ui.label(
                            RichText::new("Status: Not checked yet.")
                                .color(TEXT_MUTED)
                                .size(12.5),
                        );
                    }
                    UpdateCheckStatus::Checking => {
                        ui.label(
                            RichText::new("Status: Checking latest GitHub release...")
                                .color(ACCENT)
                                .size(12.5),
                        );
                    }
                    UpdateCheckStatus::UpToDate { latest_tag } => {
                        ui.label(
                            RichText::new(format!("Status: Up to date (latest {latest_tag})."))
                                .color(STATUS_GREEN)
                                .size(12.5),
                        );
                    }
                    UpdateCheckStatus::UpdateAvailable { latest_tag, .. } => {
                        ui.label(
                            RichText::new(format!(
                                "Status: New release available — {latest_tag}!"
                            ))
                            .color(STATUS_AMBER)
                            .strong()
                            .size(12.5),
                        );
                    }
                    UpdateCheckStatus::Error(err) => {
                        ui.label(
                            RichText::new(format!("Status: {err}"))
                                .color(STATUS_RED)
                                .size(12.0),
                        );
                    }
                }
                ui.add_space(8.0);
                if ui
                    .checkbox(
                        &mut self.profile.auto_check_updates,
                        "Auto-Check on Startup",
                    )
                    .changed()
                {
                    self.persist_profile(true);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if theme::secondary_button(
                        ui,
                        if self.update_client.is_checking() {
                            "Checking..."
                        } else {
                            "Check for Updates"
                        },
                        Vec2::new(140.0, 28.0),
                    )
                    .clicked()
                    {
                        self.request_update_check();
                    }
                    if theme::accent_button(ui, "Update Now...", Vec2::new(124.0, 28.0)).clicked() {
                        self.open_update_panel();
                    }
                });
            });

            ui.add_space(12.0);
            if theme::accent_button(ui, "Save Settings", Vec2::new(140.0, 32.0)).clicked() {
                self.sync_uid_with_trainer(true, false);
                self.persist_profile(false);
            }
        });

        if let Some(idx) = remove_relay_idx {
            self.profile.custom_relays.remove(idx);
            self.persist_profile(false);
        }
    }

    fn render_update_modal(&mut self, ctx: &egui::Context) {
        if !self.show_update_modal {
            return;
        }
        let mut close_modal = false;
        let mut run_updater = false;
        let mut recheck = false;
        egui::Window::new("Launcher Updates")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(430.0, 210.0))
            .frame(
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.5_f32, ACCENT))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("Installed Version: v{LAUNCHER_VERSION}"))
                        .monospace()
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(13.5),
                );
                ui.add_space(6.0);
                match &self.update_status {
                    UpdateCheckStatus::Idle => {
                        ui.label(
                            RichText::new("Click Check Again to fetch the latest GitHub release.")
                                .color(TEXT_SECONDARY)
                                .size(12.5),
                        );
                    }
                    UpdateCheckStatus::Checking => {
                        ui.label(
                            RichText::new("Checking GitHub for the latest release...")
                                .color(ACCENT)
                                .size(12.5),
                        );
                    }
                    UpdateCheckStatus::UpToDate { latest_tag } => {
                        ui.label(
                            RichText::new(format!(
                                "You are already on the latest release ({latest_tag})."
                            ))
                            .color(STATUS_GREEN)
                            .strong()
                            .size(12.5),
                        );
                    }
                    UpdateCheckStatus::UpdateAvailable { latest_tag, .. } => {
                        ui.label(
                            RichText::new(format!(
                                "Update available: {latest_tag} (current: v{LAUNCHER_VERSION})"
                            ))
                            .color(STATUS_AMBER)
                            .strong()
                            .size(13.0),
                        );
                    }
                    UpdateCheckStatus::Error(err) => {
                        ui.label(
                            RichText::new(format!("Could not check GitHub: {err}"))
                                .color(STATUS_RED)
                                .size(12.0),
                        );
                    }
                }
                ui.add_space(10.0);
                ui.label(
                    RichText::new(
                        "Running the updater launches Update-KARMA-Online.cmd to update the launcher, dedicated server, and Online DLL in place while keeping your profile, server.toml, database, and Lua resources.",
                    )
                    .color(TEXT_MUTED)
                    .size(11.5),
                );
                ui.add_space(10.0);
                if ui
                    .checkbox(
                        &mut self.profile.auto_check_updates,
                        "Auto-Check on Startup",
                    )
                    .changed()
                {
                    self.persist_profile(true);
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if theme::accent_button(ui, "Update Now", Vec2::new(118.0, 30.0)).clicked() {
                        run_updater = true;
                        close_modal = true;
                    }
                    if theme::secondary_button(
                        ui,
                        if self.update_client.is_checking() {
                            "Checking..."
                        } else {
                            "Check Again"
                        },
                        Vec2::new(104.0, 30.0),
                    )
                    .clicked()
                    {
                        recheck = true;
                    }
                    if theme::secondary_button(ui, "Cancel", Vec2::new(82.0, 30.0)).clicked() {
                        close_modal = true;
                    }
                });
            });
        if recheck {
            self.request_update_check();
        }
        if run_updater {
            self.trigger_updater();
        }
        if close_modal {
            self.show_update_modal = false;
        }
    }

    fn render_toast(&mut self, ctx: &egui::Context) {
        let Some(ref toast) = self.toast else {
            return;
        };
        if Instant::now() >= toast.expires_at {
            self.toast = None;
            return;
        }
        let border = match toast.level {
            ToastLevel::Info => ACCENT,
            ToastLevel::Success => STATUS_GREEN,
            ToastLevel::Error => STATUS_RED,
        };
        egui::Area::new(egui::Id::new("launcher_toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -18.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.5_f32, border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&toast.text).color(TEXT_PRIMARY).size(12.5));
                    });
            });
    }
}

impl eframe::App for KARMALauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Poll non-blocking master-list & GitHub release update workers (zero UI stalls).
        if let Some(res) = self.master_client.poll() {
            if self.capture_demo_path.is_none() {
                self.servers = res.servers;
                self.relays = res.relays;
            }
        }
        if let Some(st) = self.update_client.poll() {
            self.update_status = st;
        }
        if self.master_client.is_refreshing()
            || self.update_client.is_checking()
            || self.host_proc.is_running()
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        self.render_top_header(ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_APP)
                    .inner_margin(egui::Margin::symmetric(18, 12)),
            )
            .show(ctx, |ui| match self.tab {
                LauncherTab::Servers => self.render_servers_tab(ui),
                LauncherTab::Friends => self.render_friends_tab(ui),
                LauncherTab::Profile => self.render_profile_tab(ui),
                LauncherTab::Characters => self.render_characters_tab(ui),
                LauncherTab::Host => self.render_host_tab(ui),
                LauncherTab::Settings => self.render_settings_tab(ui),
            });

        self.flush_auto_save_profile();
        if self.profile_dirty_since.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        self.render_update_modal(ctx);
        self.render_toast(ctx);
        self.handle_capture_demo(ctx);
    }
}

#[cfg(windows)]
fn browse_for_runner_exe() -> Option<String> {
    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut std::ffi::c_void,
        h_instance: *mut std::ffi::c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *mut std::ffi::c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut std::ffi::c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }
    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    let filter: Vec<u16> = "Executables (*.exe)\0*.exe\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Select PC DirectX 12 Runner Executable\0"
        .encode_utf16()
        .collect();
    let mut file_buf = vec![0u16; 4096];
    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: std::ptr::null_mut(),
        h_instance: std::ptr::null_mut(),
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title.as_ptr(),
        flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: std::ptr::null_mut(),
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok != 0 {
        let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
        let path = String::from_utf16_lossy(&file_buf[..len]);
        if !path.is_empty() {
            return Some(path);
        }
    }
    None
}

#[cfg(not(windows))]
fn browse_for_runner_exe() -> Option<String> {
    None
}
