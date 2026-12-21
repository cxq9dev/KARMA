//! Core data models, server filtering, profile persistence, and `auto_join.json` v1 schema.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const LAUNCHER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MASKED_PLAYER_UID: &str = "••••••••••••";

/// Returns `MASKED_PLAYER_UID` by default so streamers never accidentally expose their UID,
/// or the raw `uid` when the user toggles Reveal.
#[inline]
pub fn display_player_uid(uid: &str, revealed: bool) -> &str {
    if revealed { uid } else { MASKED_PLAYER_UID }
}
pub const AUTO_JOIN_SCHEMA_VERSION: u32 = 1;
pub const OFFICIAL_US_WEST_RELAY: &str = "147.224.15.4:27019";
pub const OFFICIAL_EU_CENTRAL_RELAY: &str = "130.61.47.123:27019";
pub const OFFICIAL_SA_EAST_RELAY: &str = "152.67.61.235:27019";
pub const DEFAULT_DEDICATED_PORT: u16 = 27025;

/// Unified server row displayed in the Desktop Server Browser (populated from master relays,
/// dedicated server heartbeats, or peer-hosted public rooms).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub address: String,
    pub room_code: String,
    pub relay_addr: String,
    pub region: String,
    pub players: u16,
    pub max_players: u16,
    pub ping_ms: Option<u32>,
    pub version: String,
    pub tags: Vec<String>,
    pub is_public: bool,
    pub password_required: bool,
    pub is_dedicated: bool,
    pub has_lua: bool,
    pub source_relay: String,
}

impl ServerEntry {
    #[inline]
    pub fn has_space(&self) -> bool {
        self.players < self.max_players.max(1)
    }

    #[inline]
    pub fn fill_fraction(&self) -> f32 {
        if self.max_players == 0 {
            0.0
        } else {
            (f32::from(self.players) / f32::from(self.max_players)).clamp(0.0, 1.0)
        }
    }

    #[inline]
    pub fn join_mode(&self) -> &'static str {
        if self.is_dedicated && !self.address.trim().is_empty() {
            "dedicated"
        } else if !self.room_code.trim().is_empty() {
            "room_code"
        } else {
            "direct"
        }
    }
}

/// Top filter pill selection in the `Servers` browser.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ServerFilter {
    #[default]
    All,
    HasSpace,
    NoPassword,
    Dedicated,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilterCounts {
    pub all: usize,
    pub has_space: usize,
    pub no_password: usize,
    pub dedicated: usize,
}

/// Computes counts for all 4 filter pills over the current server list.
pub fn compute_filter_counts(servers: &[ServerEntry]) -> FilterCounts {
    let mut counts = FilterCounts {
        all: servers.len(),
        ..FilterCounts::default()
    };
    for s in servers {
        if s.has_space() {
            counts.has_space += 1;
        }
        if !s.password_required {
            counts.no_password += 1;
        }
        if s.is_dedicated {
            counts.dedicated += 1;
        }
    }
    counts
}

/// Filters `servers` by active filter pill and case-insensitive substring match across
/// server name, description, tags, region, address, and room code.
pub fn filter_servers<'a>(
    servers: &'a [ServerEntry],
    filter: ServerFilter,
    query: &str,
) -> Vec<&'a ServerEntry> {
    let q = query.trim().to_ascii_lowercase();
    servers
        .iter()
        .filter(|s| match filter {
            ServerFilter::All => true,
            ServerFilter::HasSpace => s.has_space(),
            ServerFilter::NoPassword => !s.password_required,
            ServerFilter::Dedicated => s.is_dedicated,
        })
        .filter(|s| {
            if q.is_empty() {
                return true;
            }
            s.name.to_ascii_lowercase().contains(&q)
                || s.description.to_ascii_lowercase().contains(&q)
                || s.region.to_ascii_lowercase().contains(&q)
                || s.address.to_ascii_lowercase().contains(&q)
                || s.room_code.to_ascii_lowercase().contains(&q)
                || s.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
        })
        .collect()
}

/// Live relay endpoint latency & health status shown in the top status strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayStatus {
    pub label: String,
    pub endpoint: String,
    pub ping_ms: Option<u32>,
    pub server_count: usize,
    pub online: bool,
    pub last_error: Option<String>,
}

/// Proxy DLL staging mode for universal DirectX 12 runners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DllInstallMode {
    /// Standard drop-in `dxgi.dll` next to the runner executable.
    #[default]
    DxgiDll,
    /// Coexistence mode (`version.dll`) when another graphics proxy already occupies `dxgi.dll`.
    VersionDll,
}

impl DllInstallMode {
    pub const fn filename(self) -> &'static str {
        match self {
            Self::DxgiDll => "dxgi.dll",
            Self::VersionDll => "version.dll",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::DxgiDll => "dxgi.dll (Standard)",
            Self::VersionDll => "version.dll (Coexistence)",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteServer {
    pub name: String,
    pub address: String,
    pub room_code: String,
    pub relay_addr: String,
    pub is_dedicated: bool,
    #[serde(default)]
    pub password_required: bool,
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendEntry {
    pub display_name: String,
    pub player_uid: String,
    pub last_server: String,
    pub last_address: String,
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterPreset {
    pub id: String,
    pub name: String,
    pub model_hash: String,
    pub notes: String,
}

fn default_allow_trainer_menu() -> String {
    "everyone".to_owned()
}

/// Normalizes a trainer menu access policy string to `"everyone"`, `"admins"`, or `"off"`.
pub fn normalize_trainer_menu_policy(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "admins" | "admin" | "admins_only" | "admin_only" => "admins",
        "off" | "none" | "false" | "disabled" => "off",
        _ => "everyone",
    }
}

/// Persisted Dedicated Server `server.toml` form configuration in the `Host` tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostServerConfig {
    pub name: String,
    pub description: String,
    pub tags: String,
    pub bind_addr: String,
    pub public_addr: String,
    pub max_players: u16,
    pub password: String,
    pub register_master_list: bool,
    pub friendly_fire: bool,
    pub fair_play_no_godmode: bool,
    #[serde(default = "default_allow_trainer_menu")]
    pub allow_trainer_menu: String,
    pub admins: String,
    pub master_relays: Vec<String>,
    pub db_path: String,
    pub resources_dir: String,
    pub autosave_secs: u64,
    pub server_exe_path: String,
    pub server_toml_path: String,
}

impl Default for HostServerConfig {
    fn default() -> Self {
        Self {
            name: "My Dedicated Free-Roam".to_owned(),
            description: "Community dedicated server with SQLite persistence and Lua 5.4 scripting."
                .to_owned(),
            tags: "freeroam, economy, lua".to_owned(),
            bind_addr: format!("0.0.0.0:{DEFAULT_DEDICATED_PORT}"),
            public_addr: String::new(),
            max_players: 32,
            password: String::new(),
            register_master_list: true,
            friendly_fire: false,
            fair_play_no_godmode: false,
            allow_trainer_menu: default_allow_trainer_menu(),
            admins: String::new(),
            master_relays: vec![
                OFFICIAL_US_WEST_RELAY.to_owned(),
                OFFICIAL_EU_CENTRAL_RELAY.to_owned(),
                OFFICIAL_SA_EAST_RELAY.to_owned(),
            ],
            db_path: "data/karma_server.db".to_owned(),
            resources_dir: "resources".to_owned(),
            autosave_secs: 60,
            server_exe_path: "karma-server.exe".to_owned(),
            server_toml_path: "server.toml".to_owned(),
        }
    }
}

/// Persistent desktop launcher profile stored in `karma_online_profile.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherProfile {
    pub display_name: String,
    pub player_uid: String,
    pub favorite_servers: Vec<FavoriteServer>,
    pub friends: Vec<FriendEntry>,
    pub characters: Vec<CharacterPreset>,
    pub selected_character_id: Option<String>,
    pub runner_exe_path: String,
    pub runner_launch_args: String,
    pub install_mode: DllInstallMode,
    pub custom_relays: Vec<String>,
    pub host_config: HostServerConfig,
    pub auto_check_updates: bool,
}

impl Default for LauncherProfile {
    fn default() -> Self {
        let default_char_id = "char-default".to_owned();
        Self {
            display_name: "Player".to_owned(),
            player_uid: generate_player_uid(),
            favorite_servers: Vec::new(),
            friends: Vec::new(),
            characters: vec![CharacterPreset {
                id: default_char_id.clone(),
                name: "Default Free-Roam".to_owned(),
                model_hash: String::new(),
                notes: "Uses your current active character model on join.".to_owned(),
            }],
            selected_character_id: Some(default_char_id),
            runner_exe_path: String::new(),
            runner_launch_args: String::new(),
            install_mode: DllInstallMode::DxgiDll,
            custom_relays: Vec::new(),
            host_config: HostServerConfig::default(),
            auto_check_updates: true,
        }
    }
}

impl LauncherProfile {
    pub fn active_character_model_hash(&self) -> String {
        let Some(ref sel) = self.selected_character_id else {
            return String::new();
        };
        self.characters
            .iter()
            .find(|c| &c.id == sel)
            .map(|c| c.model_hash.trim().to_owned())
            .unwrap_or_default()
    }

    pub fn is_favorite(&self, server: &ServerEntry) -> bool {
        self.favorite_servers.iter().any(|f| {
            (!server.address.is_empty() && f.address.eq_ignore_ascii_case(&server.address))
                || (!server.room_code.is_empty()
                    && f.room_code.eq_ignore_ascii_case(&server.room_code))
        })
    }

    pub fn toggle_favorite(&mut self, server: &ServerEntry) -> bool {
        if let Some(pos) = self.favorite_servers.iter().position(|f| {
            (!server.address.is_empty() && f.address.eq_ignore_ascii_case(&server.address))
                || (!server.room_code.is_empty()
                    && f.room_code.eq_ignore_ascii_case(&server.room_code))
        }) {
            self.favorite_servers.remove(pos);
            false
        } else {
            self.favorite_servers.push(FavoriteServer {
                name: server.name.clone(),
                address: server.address.clone(),
                room_code: server.room_code.clone(),
                relay_addr: server.relay_addr.clone(),
                is_dedicated: server.is_dedicated,
                password_required: server.password_required,
                notes: server.tags.join(", "),
            });
            true
        }
    }
}

/// Exact `karmaStuff/auto_join.json` schema v1 consumed once on attach by `src/coop.rs`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoJoinPayload {
    pub schema: u32,
    pub mode: String,
    pub server_name: String,
    pub address: String,
    pub room_code: String,
    pub password: String,
    pub display_name: String,
    pub player_uid: String,
    pub character_model_hash: String,
    pub relay_addr: String,
    pub created_unix: u64,
}

impl AutoJoinPayload {
    pub fn from_server(server: &ServerEntry, password: &str, profile: &LauncherProfile) -> Self {
        Self {
            schema: AUTO_JOIN_SCHEMA_VERSION,
            mode: server.join_mode().to_owned(),
            server_name: server.name.clone(),
            address: server.address.clone(),
            room_code: server.room_code.clone(),
            password: password.to_owned(),
            display_name: sanitize_display_name(&profile.display_name),
            player_uid: ensure_valid_uid(&profile.player_uid),
            character_model_hash: profile.active_character_model_hash(),
            relay_addr: server.relay_addr.clone(),
            created_unix: unix_now_secs(),
        }
    }
}

/// Generates a persistent 128-bit lowercase hexadecimal player UID (`32` hex chars).
pub fn generate_player_uid() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = u128::from(std::process::id());
    let stack_ent = (&nanos as *const u128 as usize) as u128;
    let hi = splitmix64((nanos as u64) ^ (pid as u64).rotate_left(17) ^ 0xA5A5_5A5A_1234_5678);
    let lo = splitmix64(
        ((nanos >> 64) as u64)
            ^ (stack_ent as u64).rotate_left(29)
            ^ hi.wrapping_mul(0x9E37_79B9_7F4A_7C15),
    );
    format!("{hi:016x}{lo:016x}")
}

#[inline]
fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn sanitize_display_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Player".to_owned();
    }
    trimmed
        .chars()
        .filter(|c| !c.is_control())
        .take(24)
        .collect()
}

/// Validates a persistent 32-character hexadecimal Player UID (rejecting empty, short,
/// non-hex, or all-zero values) and returns its canonical lowercase 32-char hex form.
pub fn sanitize_hex_uid(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    if trimmed.len() != 32 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.bytes().all(|b| b == b'0') {
        return None;
    }
    Some(lower)
}

pub fn ensure_valid_uid(raw: &str) -> String {
    if let Some(valid) = sanitize_hex_uid(raw) {
        return valid;
    }
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(32)
        .collect::<String>()
        .to_ascii_lowercase();
    if clean.len() == 32 && !clean.bytes().all(|b| b == b'0') {
        clean
    } else {
        generate_player_uid()
    }
}

/// Resolves the default profile path: prefers portable `karma_online_profile.json` next to the
/// launcher executable if already present or writable, else `%APPDATA%\KARMAOnline\` / `$XDG_CONFIG_HOME/karma-online/`.
pub fn resolve_profile_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let portable = dir.join("karma_online_profile.json");
        if portable.exists() {
            return portable;
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA")
        && !appdata.trim().is_empty()
    {
        return PathBuf::from(appdata)
            .join("KARMAOnline")
            .join("karma_online_profile.json");
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg)
            .join("karma-online")
            .join("karma_online_profile.json");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home)
            .join(".config")
            .join("karma-online")
            .join("karma_online_profile.json");
    }
    PathBuf::from("karma_online_profile.json")
}

/// Loads `LauncherProfile` from `path`, creating a sensible default if missing or malformed.
pub fn load_profile(path: &Path) -> LauncherProfile {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return LauncherProfile::default();
    };
    let mut profile: LauncherProfile = serde_json::from_str(&raw).unwrap_or_default();
    profile.display_name = sanitize_display_name(&profile.display_name);
    profile.player_uid = ensure_valid_uid(&profile.player_uid);
    if profile.characters.is_empty() {
        profile.characters.push(CharacterPreset {
            id: "char-default".to_owned(),
            name: "Default Free-Roam".to_owned(),
            model_hash: String::new(),
            notes: "Uses your current active character model on join.".to_owned(),
        });
        profile.selected_character_id = Some("char-default".to_owned());
    }
    profile
}

/// Saves `LauncherProfile` to `path` cleanly, creating parent directories if needed.
pub fn save_profile(path: &Path, profile: &LauncherProfile) -> anyhow::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(profile)?;
    std::fs::write(path, json)?;
    Ok(())
}

/// Parses a `vX.Y.Z` / `X.Y.Z` semantic version string into `(major, minor, patch)`.
pub fn parse_semver_triple(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.');
    let maj = parts.next()?.parse::<u32>().ok()?;
    let min = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let pat = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    Some((maj, min, pat))
}

/// Returns `true` when `latest` represents a strictly newer semantic version than `current`.
pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    match (parse_semver_triple(current), parse_semver_triple(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Extracts `(tag_name, html_url)` from a GitHub Releases `/releases/latest` JSON payload.
pub fn parse_github_latest_release_json(raw: &str) -> Option<(String, String)> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let tag = val.get("tag_name")?.as_str()?.trim();
    if tag.is_empty() {
        return None;
    }
    let url = val
        .get("html_url")
        .and_then(|u| u.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    Some((tag.to_owned(), url))
}

/// Realistic sample server list used exclusively for `--capture-demo <png_path>` visual QA.
pub fn demo_servers() -> Vec<ServerEntry> {
    vec![
        ServerEntry {
            id: "demo-1".to_owned(),
            name: "Coastal Metro Roleplay #1".to_owned(),
            description: "24/7 dedicated roleplay server running SQLite economy, player garages, custom jobs, and Lua 5.4 scripted events. Starter $5,000 cash on first join.".to_owned(),
            address: "147.224.15.4:27025".to_owned(),
            room_code: String::new(),
            relay_addr: OFFICIAL_US_WEST_RELAY.to_owned(),
            region: "US-West".to_owned(),
            players: 24,
            max_players: 32,
            ping_ms: Some(26),
            version: "v4.2.0".to_owned(),
            tags: vec!["roleplay".into(), "economy".into(), "lua".into(), "garages".into()],
            is_public: true,
            password_required: false,
            is_dedicated: true,
            has_lua: true,
            source_relay: OFFICIAL_US_WEST_RELAY.to_owned(),
        },
        ServerEntry {
            id: "demo-2".to_owned(),
            name: "Midnight Drift & Stunt Park".to_owned(),
            description: "High-speed drift tandems, street races, vehicle meets, and automated leaderboard payouts powered by Lua 5.4 resources.".to_owned(),
            address: "130.61.47.123:27026".to_owned(),
            room_code: String::new(),
            relay_addr: OFFICIAL_EU_CENTRAL_RELAY.to_owned(),
            region: "EU-Central".to_owned(),
            players: 18,
            max_players: 32,
            ping_ms: Some(84),
            version: "v4.2.0".to_owned(),
            tags: vec!["drift".into(), "racing".into(), "car-meet".into()],
            is_public: true,
            password_required: false,
            is_dedicated: true,
            has_lua: true,
            source_relay: OFFICIAL_EU_CENTRAL_RELAY.to_owned(),
        },
        ServerEntry {
            id: "demo-3".to_owned(),
            name: "Crew Night Private Sandbox".to_owned(),
            description: "Password-protected dedicated sandbox for crew events, custom map props, and persistent inventory testing.".to_owned(),
            address: "147.224.15.4:27027".to_owned(),
            room_code: "CRW-420".to_owned(),
            relay_addr: OFFICIAL_US_WEST_RELAY.to_owned(),
            region: "US-West".to_owned(),
            players: 6,
            max_players: 16,
            ping_ms: Some(31),
            version: "v4.2.0".to_owned(),
            tags: vec!["sandbox".into(), "crew".into(), "private".into()],
            is_public: true,
            password_required: true,
            is_dedicated: true,
            has_lua: true,
            source_relay: OFFICIAL_US_WEST_RELAY.to_owned(),
        },
        ServerEntry {
            id: "demo-4".to_owned(),
            name: "Open Highway Cruise (Peer Host)".to_owned(),
            description: "Casual peer-hosted free-roam lobby with synced traffic, weather, and friendly cruising across the map.".to_owned(),
            address: String::new(),
            room_code: "HWY-7K9".to_owned(),
            relay_addr: OFFICIAL_US_WEST_RELAY.to_owned(),
            region: "US-West".to_owned(),
            players: 5,
            max_players: 8,
            ping_ms: Some(38),
            version: "v4.2.0".to_owned(),
            tags: vec!["freeroam".into(), "cruise".into()],
            is_public: true,
            password_required: false,
            is_dedicated: false,
            has_lua: false,
            source_relay: OFFICIAL_US_WEST_RELAY.to_owned(),
        },
        ServerEntry {
            id: "demo-5".to_owned(),
            name: "Full Capacity Chaos Arena".to_owned(),
            description: "32/32 full chaos event server with timed mini-games and PvP bounties.".to_owned(),
            address: "130.61.47.123:27028".to_owned(),
            room_code: String::new(),
            relay_addr: OFFICIAL_EU_CENTRAL_RELAY.to_owned(),
            region: "EU-Central".to_owned(),
            players: 32,
            max_players: 32,
            ping_ms: Some(91),
            version: "v4.2.0".to_owned(),
            tags: vec!["pvp".into(), "chaos".into(), "events".into()],
            is_public: true,
            password_required: false,
            is_dedicated: true,
            has_lua: false,
            source_relay: OFFICIAL_EU_CENTRAL_RELAY.to_owned(),
        },
    ]
}

#[cfg(test)]
mod v426_favorite_password_tests {
    use super::*;

    #[test]
    fn favorite_server_persists_password_required_and_defaults_false_on_legacy_json() {
        let mut prof = LauncherProfile::default();
        let locked = demo_servers()
            .into_iter()
            .find(|s| s.password_required)
            .expect("demo passworded server");
        assert!(prof.toggle_favorite(&locked));
        assert_eq!(prof.favorite_servers.len(), 1);
        assert!(prof.favorite_servers[0].password_required);

        let json = serde_json::to_string(&prof).expect("serialize");
        let rt: LauncherProfile = serde_json::from_str(&json).expect("deserialize");
        assert!(rt.favorite_servers[0].password_required);

        // Legacy profile JSON without `password_required` must deserialize cleanly as `false`.
        let legacy = r#"{"name":"Legacy","address":"1.2.3.4:27025","room_code":"","relay_addr":"","is_dedicated":true,"notes":""}"#;
        let fav: FavoriteServer = serde_json::from_str(legacy).expect("legacy favorite");
        assert!(!fav.password_required);
    }
}
