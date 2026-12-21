//! `settings` menu builders (modular `src/menu/settings.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_settings_items(&self, sub: SubmenuId, proxy: bool, has_trainer: bool) -> Option<Vec<MenuItem>> {
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::Settings => {
                let ui_style_lbl = if self.cfg.modern_ui { "Modern Revamp" } else { "Classic" };
                items.push(MenuItem::submenu("Display & 4K", SubmenuId::SettingsDisplay4K, "4K Menu Scale (75%-140%), Ultrawide Edge Scaling & HDR nits!", true));
                items.push(MenuItem::submenu("Controls", SubmenuId::SettingsInput, "Open keybind, controller combo, glyphs, mouse & navigation settings!", true));
                items.push(MenuItem::submenu("Themes", SubmenuId::SettingsThemes, "16 instant themes: KARMA Classic Cyan, Neon & classic presets!", true));
                items.push(MenuItem::submenu("Appearance", SubmenuId::SettingsAppearance, "Colours, fonts, position, gradients, banners, previews & tooltips!", true));
                items.push(MenuItem::submenu("Sound", SubmenuId::SettingsSound, "Volume, mute, audio cue tester & custom WAV folder!", true));
                #[cfg(not(feature = "coop-standalone"))]
                items.push(MenuItem::submenu("Persistent & Startup", SubmenuId::SettingsStartupPreset, "Pin persistent cheats under [Persistent] & auto-restore startup presets!", true));
                items.push(MenuItem::submenu("About", SubmenuId::SettingsAbout, "KARMA version badge, build edition, Discord & Fluxer community!", true));
                #[cfg(not(feature = "coop-standalone"))]
                if self.cfg.developer_mode {
                    items.push(MenuItem::submenu("Developer Tools", SubmenuId::EngineTools, "Frame cap, screenshots, Session Info, Memory Scanner & Diagnostics!", true));
                }
                items.push(MenuItem::sep("---Preferences---"));
                items.push(MenuItem::slider(
                    "Language",
                    crate::i18n::active_language_name(),
                    Action::CycleMenuLanguage,
                    "Switch UI language live via karmaStuff/languages/*.json!",
                    true,
                ));
                items.push(MenuItem::slider("UI Style", ui_style_lbl.into(), Action::ToggleModernUi, "Switch between Modern Revamp glass cards and Classic KARMA style!", true));
                items.push(MenuItem::toggle(
                    "Remember Last Page",
                    self.cfg.remember_last_menu,
                    Action::ToggleRememberLastMenu,
                    "Reopens KARMA at your exact last page & cursor row when closed with F7 / combo!",
                    true,
                ));
                items.push(MenuItem::option("Save Config", Action::SaveConfigNow, "Write karmaStuff/karmaConfig.ini immediately!", true));
                #[cfg(not(feature = "coop-standalone"))]
                if has_trainer {
                    items.push(MenuItem::toggle(
                        "Pause All Cheats",
                        self.cheats_paused_snapshot.is_some(),
                        Action::TogglePauseAllCheats,
                        "Temporarily disables all active cheats (toggle OFF to restore them)!",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Reset All (Vanilla)",
                        Action::ResetAllToVanilla,
                        "Master reset: stops ALL cheats & restores untouched vanilla game state!",
                        true,
                    ));
                }
                items.push(MenuItem::option(
                    "Reset Config",
                    Action::ResetMenuSettings,
                    "Resets menu theme, colours & layout in karmaConfig.ini to defaults!",
                    true,
                ));
                #[cfg(not(feature = "coop-standalone"))]
                items.push(MenuItem::option(
                    "Clear Favourites",
                    Action::ClearAllFavourites,
                    "Removes all pinned items from MenuFavourites.tsv (2-step confirm)!",
                    true,
                ));
            }

            SubmenuId::SettingsAppearance => {
                let ui_style_lbl = if self.cfg.modern_ui { "Modern Revamp" } else { "Classic" };
                items.push(MenuItem::sep("---Theme, Colours & Fonts---"));
                items.push(MenuItem::submenu("Themes", SubmenuId::SettingsThemes, "16 instant themes: KARMA Classic Cyan, Neon & classic presets!", true));
                items.push(MenuItem::submenu("Menu Colours", SubmenuId::SettingsColours, "Customize every RGBA element + live swatch preview & Rainbow Mode!", true));
                items.push(MenuItem::submenu("Menu Fonts", SubmenuId::SettingsFonts, "Switch Pricedown, Comprime, Chalet, HouseScript & Caps fonts!", true));
                items.push(MenuItem::submenu("Menu Header Banner", SubmenuId::SettingsHeaderBanner, "Drop-in .png / .jpg custom menu header banners from karmaStuff/Headers/!", true));
                items.push(MenuItem::submenu("Menu Position", SubmenuId::SettingsMenuPos, "Reposition the menu freely anywhere on screen!", true));
                items.push(MenuItem::slider("UI Style", ui_style_lbl.into(), Action::ToggleModernUi, "Switch between Modern Revamp glass cards and Classic KARMA style!", true));
                items.push(MenuItem::sep("---Layout & Visual Toggles---"));
                items.push(MenuItem::toggle(
                    "Remember Last Page",
                    self.cfg.remember_last_menu,
                    Action::ToggleRememberLastMenu,
                    "Reopens KARMA at your exact last page & cursor row when closed with F7 / combo!",
                    true,
                ));
                items.push(MenuItem::toggle("Gradients", self.cfg.gradients, Action::ToggleGradients, "Classic header & background gradient shading!", true));
                items.push(MenuItem::toggle("Titlebox Globe", self.cfg.titlebox_globe, Action::ToggleTitleboxGlobe, "Animated halftone globe inside the menu header!", true));
                items.push(MenuItem::toggle("Thin Line Over Footer", self.cfg.thin_line_over_footer, Action::ToggleThinLine, "Crisp 1px pure white separator rule above option count bar!", true));
                items.push(MenuItem::toggle("Centre Title", self.cfg.centre_title, Action::ToggleCentreTitle, "Center-align header title text!", true));
                items.push(MenuItem::toggle("Centre Options", self.cfg.centre_options, Action::ToggleCentreOptions, "Center-align option row labels!", true));
                items.push(MenuItem::toggle("Centre Breaks", self.cfg.centre_breaks, Action::ToggleCentreBreaks, "Center-align italic section dividers!", true));
                items.push(MenuItem::toggle("Shop Header Banners", self.cfg.category_banners, Action::ToggleCategoryBanners, "Classic Armory & Apex Customs shop banners on shop submenus!", true));
                items.push(MenuItem::toggle("Show Item Preview PNGs", self.cfg.show_previews, Action::ToggleShowPreviews, "Floating visual preview cards for Vehicles, Weapons, Peds & Props!", true));
                items.push(MenuItem::toggle("Show Description Bar", self.cfg.show_description_bar, Action::ToggleShowDescriptionBar, "Optional tooltip box beneath footer (OFF = pure classic look)!", true));
                items.push(MenuItem::toggle("Sync KARMA With Config File", self.cfg.sync_with_config, Action::ToggleSyncConfig, "Auto-save settings to karmaStuff/karmaConfig.ini every 30s!", true));
            }

            SubmenuId::SettingsInput => {
                let use_ps_settings = self.cfg.controller_glyphs == 2
                    || (self.cfg.controller_glyphs == 0
                        && BRIDGE.pad_kind.load(Ordering::Relaxed) == crate::PAD_KIND_PLAYSTATION);
                let pad_combo_label = crate::config::format_pad_combo_name_ordered(
                    self.cfg.pad_open_combo_mask,
                    self.cfg.pad_open_combo_trigger,
                    use_ps_settings,
                );
                let open_desc = if self.cfg.pad_open_combo_enabled {
                    format!("Keyboard toggle hotkey (Gamepad: {pad_combo_label})")
                } else {
                    "Keyboard toggle hotkey (Controller open combo disabled)".to_owned()
                };
                items.push(MenuItem::sep("---Open Hotkey & Controller---"));
                items.push(MenuItem::slider("Open Keybind", self.cfg.open_key_label().into(), Action::CycleOpenKey, &open_desc, true));
                items.push(MenuItem::slider(
                    "Waypoint Hotkey",
                    self.cfg.waypoint_key_label().into(),
                    Action::CycleWaypointKey,
                    "Keyboard shortcut for Teleport to Waypoint (default F6; set to None to disable!).",
                    true,
                ));
                #[cfg(not(feature = "coop-standalone"))]
                {
                    let wp_pad_lbl = match self.cfg.waypoint_pad_combo.min(3) {
                        1 => "RB + D-Pad Up",
                        2 => "LB + D-Pad Down",
                        3 => "RB + D-Pad Down",
                        _ => "Off",
                    };
                    items.push(MenuItem::slider(
                        "Waypoint Controller Combo",
                        wp_pad_lbl.into(),
                        Action::CycleWaypointPadCombo,
                        "Controller shortcut for Teleport to Waypoint while closed (default Off).",
                        true,
                    ));
                    let det_key_val = if self.pending_rebind == Some(9) {
                        "<Press Key...>".to_owned()
                    } else {
                        vk_name(self.cfg.detached_cam_hotkey_vk)
                    };
                    items.push(MenuItem::slider(
                        "Free Cam / Spooner Hotkey",
                        det_key_val,
                        Action::RebindFreeCam(9),
                        "Global key for Classic Spooner / Free Cam (default F9; Bksp or None disables).",
                        true,
                    ));
                    items.push(
                        MenuItem::option(
                            "Disable Free Cam / Spooner Hotkey",
                            Action::DisableDetachedCamHotkey,
                            "1-click unbind & save so F9 passes straight to the game or other tools.",
                            true,
                        )
                        .with_tag(if self.cfg.detached_cam_hotkey_vk == 0 {
                            "Disabled".to_owned()
                        } else {
                            vk_name(self.cfg.detached_cam_hotkey_vk)
                        }),
                    );
                    let det_pad_lbl = match self.cfg.detached_cam_pad_combo.min(3) {
                        0 => "Off",
                        2 => "RB + D-Pad Right",
                        3 => "LB + D-Pad Right",
                        _ => "RB + D-Pad Left",
                    };
                    items.push(MenuItem::slider(
                        "Free Cam Controller Combo",
                        det_pad_lbl.into(),
                        Action::CycleDetachedCamPadCombo,
                        "Controller shortcut for Free Cam when menu is closed (default RB + D-Pad Left).",
                        true,
                    ));
                }
                items.push(MenuItem::toggle(
                    "Controller Open Combo",
                    self.cfg.pad_open_combo_enabled,
                    Action::TogglePadOpenCombo,
                    "Enable/disable opening KARMA via controller combo!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Controller Open Preset",
                    if self.cfg.pad_open_combo_enabled {
                        pad_combo_label.clone()
                    } else {
                        "Disabled".into()
                    },
                    Action::CyclePadOpenComboPreset,
                    "Pick controller toggle combo (default RB/R1 + D-Pad Down)!",
                    true,
                ));
                let rebind_pad_val = if self.pending_rebind == Some(REBIND_SLOT_PAD_OPEN_COMBO) {
                    "<Hold 1st, Press 2nd...>".to_owned()
                } else {
                    pad_combo_label
                };
                items.push(MenuItem::option(
                    "Rebind Controller Open Combo...",
                    Action::RebindPadOpenCombo,
                    "Press Enter/A, hold 1st then press 2nd button (Esc=Cancel, Bksp=Default)!",
                    true,
                ).with_tag(rebind_pad_val));
                items.push(MenuItem::slider("Controller Prompts", self.cfg.controller_glyphs_label().into(), Action::CycleControllerGlyphs, "Auto-detect or force Xbox vs PlayStation (PS5 DualSense) glyphs!", true));
                items.push(MenuItem::sep("---Input & Navigation---"));
                items.push(MenuItem::toggle(
                    "Block ALL Game Input While Menu Open",
                    self.cfg.block_all_game_input_while_open,
                    Action::ToggleBlockAllGameInput,
                    "OFF (default): you can walk/drive/aim while the menu is open. ON: blocks game input!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Controller Support (Restart)",
                    self.cfg.controller_support,
                    Action::ToggleControllerSupport,
                    "OFF disables all controller/HID hooks for keyboard-only play!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Controller Passthrough While Open",
                    self.cfg.controller_passthrough_while_open,
                    Action::ToggleControllerPassthrough,
                    "ON lets you walk/drive with controller while menu is open!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Disable All Controller Shortcuts",
                    self.cfg.disable_pad_shortcuts,
                    Action::ToggleDisablePadShortcuts,
                    "Mutes closed-menu pad combos while keeping menu navigation & open combo.",
                    true,
                ));
                items.push(MenuItem::toggle("Mouse Support", self.cfg.mouse_support, Action::ToggleMouseSupport, "Hover, Left-Click select/slide, Right-Click back & Wheel scroll!", true));
                #[cfg(not(feature = "coop-standalone"))]
                {
                    items.push(MenuItem::toggle("Quick Hotkeys (Alt+H/B/V/T)", self.cfg.quick_hotkeys, Action::ToggleQuickHotkeys, "Alt+H Heal, Alt+B Bullet Time, Alt+V Vision Hax, Alt+T Warp Forward!", true));
                    items.push(MenuItem::toggle(
                        "Reorder Favourites Mode",
                        self.fav_reorder_mode,
                        Action::ToggleFavReorderMode,
                        "ON: press Left/Right inside Favourites to move pins Up/Down & save order!",
                        true,
                    ));
                    if has_trainer {
                        items.push(MenuItem::sep("---Custom Bindings---"));
                        items.push(MenuItem::submenu("FreeCam Keybinds", SubmenuId::SettingsFreeCamBinds, "Rebind FreeCam movement, Up/Down, Turbo & Quick Toggle!", true));
                        items.push(MenuItem::submenu("Custom Keybinds", SubmenuId::SettingsCustomBinds, "Bind custom hotkeys for Ragdoll, No-Clip, God Mode, TP & Repair!", true));
                    }
                }
            }

            SubmenuId::SettingsStartupPreset => {
                let preset_state = if StartupPreset::exists(&self.stuff_dir) {
                    "Saved"
                } else {
                    "None"
                };
                items.push(MenuItem::sep("---Startup Preset (Auto-Restore)---"));
                items.push(MenuItem::option("Save Current Preset for Next Start", Action::SaveStartupPreset, "Saves LOD, density, weather/time, FOV & safe cheats to startup_preset.ini!", true));
                items.push(MenuItem::option(&format!("Load Saved Preset Now ({preset_state})"), Action::LoadStartupPreset, "Immediately loads & applies karmaStuff/startup_preset.ini!", true));
                items.push(MenuItem::toggle("Auto-Apply Preset on Game Start", self.cfg.startup_preset_auto_apply, Action::ToggleStartupPresetAutoApply, "Auto-applies startup_preset.ini once your live character spawns!", true));
                items.push(MenuItem::option("Clear Saved Preset", Action::ClearStartupPreset, "Deletes karmaStuff/startup_preset.ini to launch with defaults.", true));
                if has_trainer {
                    items.push(MenuItem::toggle(
                        "Auto-Claim Spawned Vehicles",
                        self.cfg.auto_claim_spawned_vehicle,
                        Action::ToggleAutoClaimSpawnedVehicle,
                        "Automatically claims spawned vehicles as personal so they won't despawn!",
                        true,
                    ));
                    let p = &self.cfg.persistent;
                    items.push(MenuItem::sep(&format!(
                        "---Persistent Options ({})---",
                        p.enabled_count()
                    )));
                    let pin_rows: [(u8, &str, bool, &str); 17] = [
                        (0, "Pin: God Mode", p.god_mode, "Auto-enables God Mode on every game launch (saved under [Persistent])."),
                        (1, "Pin: Never Wanted", p.never_wanted, "Auto-enables Never Wanted on every game launch (saved under [Persistent])."),
                        (2, "Pin: Infinite Ammo", p.infinite_ammo, "Auto-enables Infinite Ammo on every game launch (saved under [Persistent])."),
                        (3, "Pin: No Reload", p.no_reload, "Auto-enables No Reload on every game launch (saved under [Persistent])."),
                        (4, "Pin: Auto-Fix Vehicle", p.auto_fix_vehicle, "Auto-enables Auto-Fix Vehicle on every launch (saved under [Persistent])."),
                        (5, "Pin: Vehicle Invincibility", p.vehicle_invincible, "Auto-enables Vehicle Invincibility on launch (saved under [Persistent])."),
                        (6, "Pin: Super Jump", p.super_jump, "Auto-enables Super Jump on every game launch (saved under [Persistent])."),
                        (7, "Pin: Super Run", p.super_run, "Auto-enables Super Run on every game launch (saved under [Persistent])."),
                        (8, "Pin: Infinite Stamina", p.infinite_stamina, "Auto-enables Infinite Stamina on every launch (saved under [Persistent])."),
                        (9, "Pin: Hurt Protected NPCs", p.hurt_protected_npcs, "Auto-enables Hurt Protected NPCs on launch (saved under [Persistent])."),
                        (10, "Pin: Weapons Everywhere", p.weapons_anywhere, "Auto-enables Weapons Everywhere on launch (saved under [Persistent])."),
                        (11, "Pin: Multi-Dismemberment", p.multi_dismember, "Auto-enables Multi-Dismemberment on launch (saved under [Persistent])."),
                        (12, "Pin: Custom 3rd-Person Camera", p.custom_tp_cam, "Auto-enables Custom 3rd-Person Camera on launch (saved under [Persistent])."),
                        (13, "Pin: Third-Person FOV", p.third_person_fov, "Auto-restores your saved Third-Person FOV on launch (under [Persistent])."),
                        (14, "Pin: No Gym Workout Cooldown", p.no_gym_cooldown, "Auto-enables No Gym Workout Cooldown on launch (saved under [Persistent])."),
                        (15, "Pin: Prevent Shop Lockdown", p.prevent_shop_lockdown, "Auto-enables Prevent Shop & Safehouse Lockdown on launch ([Persistent])."),
                        (16, "Pin: Partner God Mode", p.partner_god_mode, "Auto-enables Partner Protagonist God Mode on launch ([Persistent])."),
                    ];
                    for (slot, label, on, desc) in pin_rows {
                        items.push(MenuItem::toggle(
                            label,
                            on,
                            Action::TogglePersistentOption(slot),
                            desc,
                            true,
                        ));
                    }
                    items.push(MenuItem::option(
                        "Clear All Persistent Pins",
                        Action::ClearPersistentOptions,
                        "Unpins all [Persistent] toggles in karmaConfig.ini without touching presets.",
                        true,
                    ));
                }
            }

            SubmenuId::SettingsAbout => {
                #[cfg(feature = "coop-standalone")]
                let (about_sep, about_edition, about_desc) = (
                    "---KARMA Online---",
                    "KARMA Online (Co-Op Only)",
                    "Installed KARMA Online version — 1:1 Shared World Co-Op without trainer cheats!",
                );
                #[cfg(not(feature = "coop"))]
                let (about_sep, about_edition, about_desc) = (
                    "---KARMA DX12 Trainer---",
                    "KARMA DX12 Trainer (Offline)",
                    "Installed KARMA DX12 Trainer version — solo DirectX 12 trainer with zero networking!",
                );
                #[cfg(all(feature = "coop", not(feature = "coop-standalone")))]
                let (about_sep, about_edition, about_desc) = (
                    "---KARMA DX12---",
                    "KARMA DX12 (Trainer + Online)",
                    "Installed KARMA DX12 version — check Discord for the latest updates!",
                );
                items.push(MenuItem::sep(about_sep));
                items.push(MenuItem::tag(
                    "KARMA Version",
                    format!("v{}", env!("CARGO_PKG_VERSION")),
                    about_desc,
                    true,
                ));
                items.push(MenuItem::tag(
                    "Build Edition",
                    about_edition.to_owned(),
                    about_desc,
                    true,
                ));
                items.push(MenuItem::option(
                    "Join Discord",
                    Action::OpenDiscordInvite,
                    "Opens the official KARMA DX12 Discord server in your default browser!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Join Fluxer",
                    Action::OpenFluxerInvite,
                    "Opens the official backup KARMA DX12 Fluxer server in your default browser!",
                    true,
                ));
                items.push(MenuItem::option("Reload Language Packs", Action::ReloadLanguages, "Rescans karmaStuff/languages/*.json live without restarting!", true));
                items.push(MenuItem::option("Save Config", Action::SaveConfigNow, "Write karmaStuff/karmaConfig.ini immediately!", true));
            }

            SubmenuId::SettingsDisplay4K => {
                let (dw, dh, dfmt) = crate::gpu::detected_display_info();
                let disp_lbl = crate::gpu::format_detected_display_label(dw, dh, dfmt);
                let dpi_lbl = crate::render::format_active_canvas_label(
                    dw,
                    dh,
                    self.cfg.ui_render_res_mode,
                    self.cfg.aspect_safe_ui,
                );
                let scale_pct = (self.cfg.menu_scale * 100.0).round() as u32;
                items.push(MenuItem::sep("---4K, Ultrawide & HDR Display---"));
                items.push(MenuItem::tag(
                    "Detected Display",
                    disp_lbl,
                    "Live swapchain backbuffer resolution & SDR / HDR10 / scRGB format!",
                    true,
                ));
                items.push(MenuItem::tag(
                    "Active UI Canvas",
                    dpi_lbl,
                    "Live native-DPI pixel canvas rasterizing fonts, borders, icons & cards!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "UI Render Resolution",
                    self.cfg.ui_render_res_label().to_owned(),
                    Action::CycleUiRenderRes,
                    "Native DPI renders 1:1 crisp pixels at 1440p & 4K (zero stretch blur)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Menu UI Scale",
                    format!("{scale_pct}%"),
                    Action::AdjustMenuScale,
                    "Scales menu width, rows, fonts & search button cleanly (75% - 140%, 5% steps)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Preset: Compact 4K Desktop (85%)",
                    Action::ApplyMenuScalePreset(85),
                    "Crisp compact desktop scale (85%) for high-DPI 4K monitors!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Preset: Standard (100%)",
                    Action::ApplyMenuScalePreset(100),
                    "Classic 1:1 standard menu size (100%)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Preset: Large 4K TV (120%)",
                    Action::ApplyMenuScalePreset(120),
                    "Larger comfortable scale (120%) for 4K TVs & living-room play!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Preset: Couch 4K TV (135%)",
                    Action::ApplyMenuScalePreset(135),
                    "Extra-large sofa-friendly 4K TV scale (135%) with full canvas clamping!",
                    true,
                ));
                items.push(MenuItem::sep("---GPU Crispness, Aspect & HDR---"));
                items.push(MenuItem::slider(
                    "4K Crisp Edge Scaling",
                    self.cfg.crisp_4k_label().to_owned(),
                    Action::CycleCrisp4kMode,
                    "Premultiplied-safe 5-tap RCAS sharpening eliminating 1440p/4K bilinear softness!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Ultrawide Edge",
                    if self.cfg.aspect_safe_ui {
                        "16:9 Safe Edge"
                    } else {
                        "Full Screen Edge"
                    }
                    .into(),
                    Action::ToggleAspectSafeUi,
                    "Aligns UI to 16:9 Safe Edge (no stretch) or Full Screen Edge on 21:9 & 32:9 monitors!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "HDR UI Brightness",
                    format!("{} nits", self.cfg.hdr_ui_nits),
                    Action::AdjustHdrUiNits,
                    "Paper-white UI brightness on scRGB & HDR10 OLED monitors (100 - 400 nits)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset Display & 4K Defaults",
                    Action::ResetDisplay4kDefaults,
                    "Restores 100% scale, Auto 4K Crisp Scaling, 16:9 Safe Edge & 200 nits HDR!",
                    true,
                ));
            }

            SubmenuId::SettingsThemes => {
                let ui_style_lbl = if self.cfg.modern_ui { "Modern Revamp" } else { "Classic" };
                items.push(MenuItem::slider("UI Style", ui_style_lbl.into(), Action::ToggleModernUi, "Switch between Modern Revamp (rounded glass cards & pill highlights) and Classic MenyooSP", true));
                items.push(MenuItem::option("Save Current Theme As... (.ini)", Action::OpenTextPrompt(TextPromptKind::SaveCustomTheme), "Export your custom colours & fonts to karmaStuff/Themes/", true));
                if !self.custom_themes.is_empty() {
                    items.push(MenuItem::sep("---Saved Custom Themes---"));
                    for (idx, name) in self.custom_themes.iter().enumerate() {
                        items.push(MenuItem::option(
                            name,
                            Action::ApplyCustomTheme(idx),
                            "Load custom theme from karmaStuff/Themes/",
                            true,
                        ));
                    }
                }
                items.push(MenuItem::sep("---16 Built-In Themes---"));
                for (idx, theme) in THEMES.iter().enumerate() {
                    items.push(MenuItem::tick(
                        theme.name,
                        self.cfg.matches_theme(theme),
                        Action::ApplyTheme(idx),
                        "Apply complete colour, gradient & font theme preset",
                        true,
                    ).with_preview(theme.titlebox));
                }
            }

            SubmenuId::SettingsColours => {
                let list = [
                    (ColourTarget::TitleBox, self.cfg.titlebox),
                    (ColourTarget::Background, self.cfg.bg),
                    (ColourTarget::TitleText, self.cfg.titletext),
                    (ColourTarget::OptionText, self.cfg.optiontext),
                    (ColourTarget::SelectedText, self.cfg.selectedtext),
                    (ColourTarget::OptionBreaks, self.cfg.optionbreaks),
                    (ColourTarget::OptionCount, self.cfg.optioncount),
                    (ColourTarget::SelectionBox, self.cfg.selectionhi),
                    (ColourTarget::Accent, self.cfg.accent),
                ];
                for (target, col) in list {
                    items.push(MenuItem::submenu(
                        target.title(),
                        SubmenuId::SettingsColourEdit(target),
                        &format!("RGBA({}, {}, {}, {})", col.r, col.g, col.b, col.a),
                        true,
                    ).with_preview(col));
                }
                items.push(MenuItem::toggle("Rainbow Mode", self.cfg.rainbow_mode, Action::ToggleRainbow, "Classic KARMA smooth 20ms HSV rainbow titlebox cycle", true));
            }

            SubmenuId::SettingsColourEdit(target) => {
                let col = self.colour_ref(target);
                items.push(MenuItem::slider("Red", format!("{}", col.r), Action::AdjustColourR(target), "Adjust Red channel (0 - 255)", true).with_preview(col));
                items.push(MenuItem::slider("Green", format!("{}", col.g), Action::AdjustColourG(target), "Adjust Green channel (0 - 255)", true).with_preview(col));
                items.push(MenuItem::slider("Blue", format!("{}", col.b), Action::AdjustColourB(target), "Adjust Blue channel (0 - 255)", true).with_preview(col));
                items.push(MenuItem::slider("Opacity", format!("{}", col.a), Action::AdjustColourA(target), "Adjust Alpha transparency (0 - 255)", true).with_preview(col));
                items.push(MenuItem::sep("---Presets---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let matched = col.r == rgb[0] && col.g == rgb[1] && col.b == rgb[2];
                    items.push(MenuItem::tick(
                        name,
                        matched,
                        Action::ApplyPresetColour(target, idx),
                        "Apply preset RGB colour",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
            }

            SubmenuId::SettingsFonts => {
                let status_lbl = crate::render::custom_font_status_tag(
                    &self.cfg.custom_font_path,
                    &self.stuff_dir,
                );
                let raw_name = crate::config::custom_font_display_name(&self.cfg.custom_font_path);
                let file_lbl = if self.cfg.custom_font_path.is_empty() {
                    if self.custom_fonts.is_empty() {
                        "Built-In Default".to_owned()
                    } else {
                        format!("Built-In ({} in Fonts)", self.custom_fonts.len())
                    }
                } else if self
                    .custom_fonts
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&self.cfg.custom_font_path))
                {
                    truncate_menu_label(&raw_name, 22)
                } else {
                    format!("{} (Path)", truncate_menu_label(&raw_name, 16))
                };
                items.push(MenuItem::sep("---Custom Font (.ttf / .otf)---"));
                items.push(MenuItem::tag(
                    "Custom Font Status",
                    status_lbl,
                    "Active custom font face or built-in fallback status.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Custom Font File",
                    file_lbl,
                    Action::CycleCustomFont,
                    "Cycle .ttf / .otf files in karmaStuff/Fonts/ (Left/Right applies live).",
                    true,
                ));
                items.push(MenuItem::option(
                    "Enter Custom Font Path...",
                    Action::OpenTextPrompt(TextPromptKind::CustomFontPath),
                    "Type or paste a filename in karmaStuff/Fonts/ or full .ttf/.otf path.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Rescan Fonts Folder",
                    Action::RescanCustomFonts,
                    "Scan karmaStuff/Fonts/ for newly added .ttf / .otf font files.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset to Built-In Font",
                    Action::ResetCustomFont,
                    "Clear custom_font_path and restore the built-in font chain.",
                    true,
                ));
                items.push(MenuItem::sep("---Built-In Slot Styles---"));
                items.push(MenuItem::submenu("Title", SubmenuId::SettingsFontEdit(FontTarget::Title), self.cfg.font_title.name(), true));
                items.push(MenuItem::submenu("Options", SubmenuId::SettingsFontEdit(FontTarget::Options), self.cfg.font_options.name(), true));
                items.push(MenuItem::submenu("Selected Option", SubmenuId::SettingsFontEdit(FontTarget::Selection), self.cfg.font_selection.name(), true));
                items.push(MenuItem::submenu("Option Breaks", SubmenuId::SettingsFontEdit(FontTarget::Breaks), self.cfg.font_breaks.name(), true));
            }

            SubmenuId::SettingsHeaderBanner => {
                let status_lbl = crate::render::custom_header_status_tag(
                    &self.cfg.custom_header_path,
                    &self.stuff_dir,
                );
                let raw_name = crate::config::custom_header_display_name(&self.cfg.custom_header_path);
                let file_lbl = if self.cfg.custom_header_path.is_empty() {
                    if self.custom_headers.is_empty() {
                        "Default Header".to_owned()
                    } else {
                        format!("Default ({} in Headers)", self.custom_headers.len())
                    }
                } else if self
                    .custom_headers
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&self.cfg.custom_header_path))
                {
                    truncate_menu_label(&raw_name, 22)
                } else {
                    format!("{} (Path)", truncate_menu_label(&raw_name, 16))
                };
                items.push(MenuItem::sep("---Custom Header Banner (.png / .jpg)---"));
                items.push(MenuItem::tag(
                    "Header Banner Status",
                    status_lbl,
                    "Active custom header banner image or default KARMA header status.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Header Banner File",
                    file_lbl,
                    Action::CycleCustomHeader,
                    "Cycle .png / .jpg banners in karmaStuff/Headers/ (Left/Right applies live).",
                    true,
                ));
                items.push(MenuItem::option(
                    "Enter Custom Header Path...",
                    Action::OpenTextPrompt(TextPromptKind::CustomHeaderPath),
                    "Type or paste a filename in karmaStuff/Headers/ or full .png/.jpg path.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Rescan Headers Folder",
                    Action::RescanCustomHeaders,
                    "Scan karmaStuff/Headers/ for newly added .png / .jpg banner images.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset to Default Header",
                    Action::ResetCustomHeader,
                    "Clear custom_header_path and restore the default KARMA menu header.",
                    true,
                ));
            }

            SubmenuId::SettingsFontEdit(target) => {
                let cur = self.font_ref(target);
                for f in MenuFont::ALL {
                    items.push(MenuItem::tick(
                        f.name(),
                        cur == f,
                        Action::SetFont(target, f),
                        "Switch typography style immediately",
                        true,
                    ));
                }
            }

            SubmenuId::SettingsMenuPos => {
                items.push(MenuItem::slider("Offset X", format!("{:.1}%", (self.cfg.menu_pos_x + 0.06) * 100.0), Action::AdjustMenuPosX, "Move menu horizontally (Left / Right)", true));
                items.push(MenuItem::slider("Offset Y", format!("{:.1}%", (self.cfg.menu_pos_y + 0.076) * 100.0), Action::AdjustMenuPosY, "Move menu vertically (Left / Right)", true));
                items.push(MenuItem::option("Reset Default Position", Action::ResetMenuPos, "Snap menu back to classic top-left anchor", true));
            }

            SubmenuId::SettingsSound => {
                items.push(MenuItem::toggle("Menu Sounds", self.cfg.sound_enabled, Action::ToggleSoundEnabled, "Enable authentic Sandbox frontend audio cues", true));
                items.push(MenuItem::toggle(
                    "Classic Cues",
                    self.cfg.classic_cues,
                    Action::ToggleClassicCues,
                    "Short synthesized clicks and chimes. Custom WAVs still take priority.",
                    true,
                ));
                items.push(MenuItem::slider("Sound Volume", format!("{}%", self.cfg.sound_volume), Action::AdjustSoundVolume, "Master menu audio volume (0% - 100%)", true));
                items.push(MenuItem::option("Reload Custom WAVs", Action::ReloadCustomSounds, "Scan karmaStuff/Sounds/*.wav for custom Classic Sandbox rips", true));
                items.push(MenuItem::sep("---Test Frontend Cues---"));
                for cue in [
                    MenuSound::FocusIn,
                    MenuSound::NavUpDown,
                    MenuSound::NavLeftRight,
                    MenuSound::Select,
                    MenuSound::Back,
                    MenuSound::TextArrive,
                    MenuSound::Error,
                ] {
                    items.push(MenuItem::option(
                        cue.display_name(),
                        Action::TestSound(cue),
                        "Press Select to audition sound cue",
                        true,
                    ));
                }
            }

            SubmenuId::SettingsFreeCamBinds => {
                let row_lbl = |slot: u8, vk: u8| -> String {
                    if self.pending_rebind == Some(slot) {
                        "<Press Key...>".into()
                    } else {
                        vk_name(vk)
                    }
                };
                items.push(MenuItem::sep("---Enter=Capture Key | Left/Right=Cycle---"));
                items.push(MenuItem::slider("Move Forward", row_lbl(0, self.cfg.freecam_fwd_vk), Action::RebindFreeCam(0), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Move Backward", row_lbl(1, self.cfg.freecam_back_vk), Action::RebindFreeCam(1), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Strafe Left", row_lbl(2, self.cfg.freecam_left_vk), Action::RebindFreeCam(2), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Strafe Right", row_lbl(3, self.cfg.freecam_right_vk), Action::RebindFreeCam(3), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Move Up (Ascend)", row_lbl(4, self.cfg.freecam_up_vk), Action::RebindFreeCam(4), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Move Down (Descend)", row_lbl(5, self.cfg.freecam_down_vk), Action::RebindFreeCam(5), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Turbo Boost (4x)", row_lbl(6, self.cfg.freecam_turbo_vk), Action::RebindFreeCam(6), "Hold during FreeCam for 4x speed (Gamepad A always works too)", true));
                items.push(MenuItem::slider("Slow Precision Key (0.22x)", row_lbl(8, self.cfg.freecam_slow_vk), Action::RebindFreeCam(8), "Hold during Cinematic Free Cam for slow 0.22x dolly movement (default Ctrl).", true));
                items.push(MenuItem::slider("Free Cam Hotkey", row_lbl(9, self.cfg.detached_cam_hotkey_vk), Action::RebindFreeCam(9), "Global toggle hotkey for Cinematic Free Cam (default F9; Backspace = None).", true));
                items.push(
                    MenuItem::option(
                        "Disable Free Cam / Spooner Hotkey",
                        Action::DisableDetachedCamHotkey,
                        "1-click unbind & save so F9 passes straight to the game or other tools.",
                        true,
                    )
                    .with_tag(if self.cfg.detached_cam_hotkey_vk == 0 {
                        "Disabled".to_owned()
                    } else {
                        vk_name(self.cfg.detached_cam_hotkey_vk)
                    }),
                );
                items.push(MenuItem::slider("No-Clip Quick Toggle", row_lbl(7, self.cfg.freecam_toggle_vk), Action::RebindFreeCam(7), "Optional 1-key No-Clip FreeCam toggle while menu is closed (Backspace=None)", true));
                items.push(MenuItem::sep("---Instant Keyboard Presets---"));
                items.push(MenuItem::option("Preset: WASD (QWERTY)", Action::ApplyFreeCamPreset(0), "W/S/A/D + Space/Ctrl + Shift", true));
                items.push(MenuItem::option("Preset: ZQSD (AZERTY)", Action::ApplyFreeCamPreset(1), "Z/S/Q/D + Space/Ctrl + Shift (French/Belgian AZERTY)", true));
                items.push(MenuItem::option("Preset: WASD + E / Q Vertical", Action::ApplyFreeCamPreset(2), "W/S/A/D + E (Up) / Q (Down) + Shift", true));
                items.push(MenuItem::option("Preset: Arrows + PgUp / PgDn", Action::ApplyFreeCamPreset(3), "Arrow keys + PgUp/PgDn + Shift", true));
                items.push(MenuItem::option("Preset: Numpad Flight", Action::ApplyFreeCamPreset(4), "Num8/Num2/Num4/Num6 + Num9/Num3 + Num+", true));
                items.push(MenuItem::option("Reset FreeCam Keybinds", Action::ResetFreeCamBinds, "Restore default WASD + Space/Ctrl + Shift (Toggle: None)", true));
            }

            SubmenuId::SettingsCustomBinds => {
                items.push(MenuItem::sep("---Enter=Press Any Key | Esc=Clear---"));
                for (i, &lbl) in CUSTOM_KEYBIND_LABELS.iter().enumerate() {
                    let slot = 10u8 + (i as u8);
                    let val = if self.pending_rebind == Some(slot) {
                        "<Press Key...>".into()
                    } else {
                        vk_name(self.cfg.custom_binds[i])
                    };
                    items.push(MenuItem::slider(
                        lbl,
                        val,
                        Action::RebindCustomKey(i as u8),
                        "Press Enter then any key to bind (Esc clears; works while menu is closed)!",
                        true,
                    ));
                }
                #[cfg(not(feature = "coop-standalone"))]
                {
                    let ini_cnt = crate::keybinds::binding_count();
                    let ini_lbl = if ini_cnt > 0 {
                        format!("{ini_cnt} Active")
                    } else {
                        "None Loaded".into()
                    };
                    items.push(MenuItem::sep("---keybinds.ini (Any Menu Action)---"));
                    items.push(MenuItem::tag(
                        "keybinds.ini Status",
                        ini_lbl,
                        "Bind ANY menu button/toggle or .ms macro in karmaStuff/keybinds.ini (Ctrl+F7 reloads).",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Reload keybinds.ini",
                        Action::ReloadKeybindsIni,
                        "Hot-reloads karmaStuff/keybinds.ini immediately without restarting.",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Create Sample keybinds.ini",
                        Action::CreateSampleKeybindsIni,
                        "Writes a commented starter karmaStuff/keybinds.ini if one does not already exist.",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Reset---"));
                items.push(MenuItem::option(
                    "Clear All Custom Keybinds",
                    Action::ResetCustomKeybinds,
                    "Unbinds all 10 custom feature hotkeys and saves karmaConfig.ini!",
                    true,
                ));
            }

            SubmenuId::EngineTools => {
                let snap = crate::host_bridge::latest_perf();
                let cap_label = FPS_CAPS
                    .get(self.cfg.fps_cap_idx)
                    .map_or("Uncapped", |&(_, l)| l);
                if has_trainer {
                    items.push(MenuItem::submenu("Session Diagnostics", SubmenuId::Players, "Live player coordinates, vehicle status & entity pool counts!", true));
                    items.push(MenuItem::submenu("Live Memory Scanner", SubmenuId::MemoryScanner, "Scan & edit Float32/Int32 values in live game RAM!", true));
                    items.push(MenuItem::submenu("Trainer Diagnostics", SubmenuId::RvaInspector, "Inspect hot-loaded memory bindings, pointers & main-thread hook!", true));
                }
                items.push(MenuItem::option("Hot-Reload Config (Ctrl+F7)", Action::HotReloadAll, "Reloads karmaConfig.ini, bindings, Favourites & WAV audio live!", true));
                items.push(MenuItem::toggle("Proxy Diagnostic Log", self.cfg.proxy_log_enabled, Action::ToggleProxyLog, "Write startup & hook diagnostics to karmaStuff/karma_proxy.log!", true));
                if proxy {
                    items.push(MenuItem::option("Save Screenshot (PNG)", Action::SaveOverlayScreenshot, "Captures full-res DX12 backbuffer PNG to karmaStuff/Screenshots/ (SDR & HDR)", true));
                } else {
                    items.push(MenuItem::option("Capture Frame + Targets (F8)", Action::TriggerShaderCapture, "Triggers Host shader_capture report + PNG dump", true));
                }
                items.push(MenuItem::slider("Frame Rate Cap", cap_label.into(), Action::CycleFpsCap, "Universal swapchain frame-pacer cap (Uncapped / 30 / 45 / 60 / 90 / 120)", true));
                items.push(MenuItem::sep("---Live DX12 Stats---"));
                items.push(MenuItem::tag("Frame Rate", format!("{:.1} FPS ({:.1} ms)", snap.fps, snap.frame_ms), "Real-time smoothed frame rate & frametime", true));
                if !proxy || snap.draws > 0 {
                    items.push(MenuItem::tag("Draws / Frame", format!("{:.0} ({:.0}%)", snap.draws, snap.card_busy_pct), "Submitted draw calls & GPU utilization", true));
                }
                items.push(MenuItem::tag("VRAM Usage", format!("{:.1}/{:.1} GB", snap.vram_used_mb as f64 / 1024.0, snap.vram_budget_mb as f64 / 1024.0), "Dedicated GPU memory vs DXGI budget", true));
                items.push(MenuItem::tag("System RAM", format!("{:.1} GB", snap.ram_ws_mb as f64 / 1024.0), "Process working set", true));
                if !proxy || snap.tex_uploaded_mb > 0 {
                    items.push(MenuItem::tag("Textures", format!("{} MB", snap.tex_uploaded_mb), "Bindless texture heap residency", true));
                }
            }

            SubmenuId::Players => {
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                let pad = BRIDGE.pad_connected.load(Ordering::Relaxed);
                let mode_str = if !proxy {
                    "Integrated Host"
                } else if has_trainer {
                    "DX12 Proxy + Live Trainer"
                } else {
                    "Universal DX12 Overlay"
                };
                items.push(MenuItem::tag("Overlay Mode", mode_str.into(), "Active KARMA DX12 attachment mode", true));
                items.push(MenuItem::tag("Input Mode", if pad { "Gamepad Pad + KB/M" } else { "PC Keyboard & Mouse" }.into(), "Detected active input controller", true));
                items.push(MenuItem::tag("Process Image Base", if base != 0 { format!("0x{base:X}") } else { "Preview Mode".into() }, "Mapped virtual base address for scanner / hooks", true));
                items.push(MenuItem::tag("Presented Frames", format!("{}", BRIDGE.frame_count.load(Ordering::Relaxed)), "Live frames presented through DX12 swapchain", true));
                if has_trainer {
                    items.push(MenuItem::sep("---Live World (rvas.json)---"));
                    let xyz_str = self.world.player_xyz.map_or_else(
                        || if base == 0 { "Preview Mode".into() } else { "Waiting for ped".into() },
                        |[x, y, z]| format!("{x:.1}, {y:.1}, {z:.1}"),
                    );
                    items.push(MenuItem::tag("Player XYZ", xyz_str, "Live CPed position read via hot-reloadable rvas.json", true));
                    let clk_str = self.world.clock_hms.map_or_else(
                        || format!("{:02}:{:02} (Preview)", self.time_hour, self.time_minute),
                        |(h, m, s)| format!("{h:02}:{m:02}:{s:02}{}", if self.world.clock_paused { " [PAUSED]" } else { "" }),
                    );
                    items.push(MenuItem::tag("World Clock", clk_str, "Live g_Clock world time read from RAM", true));
                    items.push(MenuItem::tag("World Pools", format!("Peds {}/{}  Vehs {}/{}", self.world.peds_active, self.world.peds_max, self.world.vehs_active, self.world.vehs_max), "Active ped & vehicle pool occupancy", true));
                }
                let has_emb = trainer::has_embedded_rvas();
                let mut attach_status = crate::title_attach_status();
                if !has_trainer
                    && !has_emb
                    && self.rvas.loaded
                    && self.rvas.main_tick_callsite != 0
                    && attach_status == "Universal Mode (No RVA Map)"
                {
                    attach_status = "Scanning for Target PE...".to_owned();
                }
                let (rva_tag, rva_desc) = format_rva_trainer_map_tag(
                    has_trainer,
                    self.rvas.loaded,
                    has_emb,
                    &self.rvas.source_label,
                    trainer::RVA_SCHEMA_VERSION,
                    &attach_status,
                );
                items.push(MenuItem::tag("RVA Trainer Map", rva_tag, &rva_desc, true));
                let attach_desc = if attach_status.starts_with("PE Found") {
                    truncate_menu_label(&attach_status, 90)
                } else {
                    "Live target PE discovery and main-thread trainer hook attachment state"
                        .to_owned()
                };
                items.push(MenuItem::tag(
                    "Trainer Attach",
                    truncate_menu_label(&attach_status, 28),
                    &attach_desc,
                    true,
                ));
                items.push(MenuItem::tag("KARMA Version", concat!("v", env!("CARGO_PKG_VERSION"), " Universal DX12").into(), "Pure-Rust DirectX 12 Overlay, Vision Hax & Trainer", true));
                items.push(MenuItem::option(
                    "Join Discord",
                    Action::OpenDiscordInvite,
                    "Opens the KARMA DX12 Discord invite (discord.gg/P5yrCNCDFT) in your browser!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Join Fluxer",
                    Action::OpenFluxerInvite,
                    "Opens the KARMA DX12 Fluxer invite (fluxer.gg/1hX3IGh3) in your browser!",
                    true,
                ));
            }

            SubmenuId::MemoryScanner => {
                let ty_lbl = match self.scanner.scan_type {
                    ScanType::Float32 => "Float32",
                    ScanType::Int32 => "Int32",
                };
                let val_lbl = match self.scanner.scan_type {
                    ScanType::Float32 => format!("{:.1}", self.scanner.target_float),
                    ScanType::Int32 => format!("{}", self.scanner.target_int),
                };
                items.push(MenuItem::slider("Value Type", ty_lbl.into(), Action::ScanCycleType, "Toggle between 32-bit Float and 32-bit Integer scan", true));
                items.push(MenuItem::slider("Target Value", val_lbl, Action::ScanAdjustTarget, "Adjust target value (Left/Right) for scan or write", true));
                items.push(MenuItem::option("First Scan (Writable Title RAM)", Action::ScanFirst, &self.scanner.last_status, true));
                items.push(MenuItem::option("Next Scan: Equal to Target", Action::ScanRefine(ScanFilter::Equal), "Filter hits matching current Target Value", true));
                items.push(MenuItem::option("Next Scan: Changed", Action::ScanRefine(ScanFilter::Changed), "Keep only addresses whose value changed", true));
                items.push(MenuItem::option("Next Scan: Unchanged", Action::ScanRefine(ScanFilter::Unchanged), "Keep only addresses whose value stayed identical", true));
                items.push(MenuItem::option("Next Scan: Increased", Action::ScanRefine(ScanFilter::Increased), "Keep only addresses whose value increased", true));
                items.push(MenuItem::option("Next Scan: Decreased", Action::ScanRefine(ScanFilter::Decreased), "Keep only addresses whose value decreased", true));
                items.push(MenuItem::option("Clear Scan Results", Action::ScanClear, "Reset live memory scanner hits", true));
                if !self.scanner.hits.is_empty() {
                    items.push(MenuItem::sep(&format!("---Hits ({}) | Select=Write---", self.scanner.hits.len())));
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed) as usize;
                    for (idx, &hit) in self.scanner.hits.iter().take(12).enumerate() {
                        let rva_lbl = if base != 0 && hit.addr >= base {
                            format!("+0x{:X}", hit.addr - base)
                        } else {
                            format!("0x{:X}", hit.addr)
                        };
                        let cur_v = self.scanner.format_hit_value(hit);
                        items.push(MenuItem::option(
                            &format!("{rva_lbl}  =  {cur_v}"),
                            Action::ScanWriteHit(idx),
                            "Press Select to safely write Target Value to this address",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::RvaInspector => {
                let status = if self.rvas.loaded {
                    if trainer::has_embedded_rvas() {
                        format!("Built-In ({} RVAs)", self.rvas.populated_count())
                    } else {
                        format!("Loaded ({} RVAs)", self.rvas.populated_count())
                    }
                } else {
                    "Missing rvas.json".into()
                };
                items.push(MenuItem::tag("RVA Config", status, "Uses built-in embedded map + optional karmaStuff/rvas.json overrides", true));
                items.push(MenuItem::toggle("Main-Thread Cheat Hook", hook::is_installed(), Action::ToggleMainHook, "Installs/uninstalls self-validating 5-byte CALL rel32 main-thread dispatcher", true));
                items.push(MenuItem::tag("Main-Thread Ticks", format!("{} / {}", hook::tick_count(), hook::executed_count()), "Frames & executed cheat calls on game simulation thread", true));
                items.push(MenuItem::option("Hot-Reload rvas.json (Ctrl+F7)", Action::HotReloadAll, "Reload RVAs, Favourites, Themes, INI & Sounds live", true));
                items.push(MenuItem::option("Detach Last Spawned Car", Action::UnlockBuiltinCheats, "Detaches g_LastSpawnedCheatVehicleHandle so next spawn won't despawn it", true));
                items.push(MenuItem::sep("---Resolved Pointers---"));
                items.push(MenuItem::tag("LocalPlayerPed*", format!("0x{:X}", self.world.ped_ptr), "Dereferenced CPed pointer", true));
                items.push(MenuItem::tag("In Vehicle", if self.world.in_vehicle { "YES" } else { "NO" }.into(), "g_CurrentPlayerVehicle check", true));
                items.push(MenuItem::tag("Ped Pool", format!("{} / {}", self.world.peds_active, self.world.peds_max), "Active / Max entries in g_PedPool", true));
                items.push(MenuItem::tag("Vehicle Pool", format!("{} / {}", self.world.vehs_active, self.world.vehs_max), "Active / Max entries in g_VehiclePool", true));
                items.push(MenuItem::tag("Object Pool", format!("{} / {}", self.world.objs_active, self.world.objs_max), "Active / Max entries in g_ObjectPool", true));
                let wp_tag = self.world.waypoint_xyz.map_or_else(|| "None".into(), |[x, y, z]| format!("{x:.0}, {y:.0}, {z:.0}"));
                items.push(MenuItem::tag("Active Waypoint", wp_tag, "Live player map / GPS waypoint coordinates", true));
                items.push(MenuItem::tag("Built-In Vehicle Hashes", format!("{} loaded", self.rvas.builtin_vehicles.len()), "64-bit cheat vehicle hashes loaded from rvas.json", true));
                items.push(MenuItem::tag("Live Catalogs (V/P/W)", format!("{} / {} / {}", self.live_vehicles.len(), self.live_props.len(), self.live_weapons.len()), "Discovered Vehicles / Props / Weapons in live RAM", true));
                items.push(MenuItem::tag("Active Loop Mask", format!("0x{:07X} (V:{} P:{} W:{} M:{})", hook::active_loop_mask(), hook::spawn_success_count(), hook::prop_spawn_success_count(), hook::weapons_given_count(), hook::meteors_dropped_count()), "Active main-thread cheat bitmask & live execution counters", true));
            }

            // Exact MAFINS `Settings.cpp` layout + Sound Settings, Keybind & Info Bar toggle!
            _ => return None,
        }
        Some(items)
    }
}
