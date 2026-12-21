//! Shared live server state, outbound RPC action queue, and pure protocol helpers.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Instant;

use karma_mp_proto::{CoopStatePacket, PlatformTag};

use crate::config::{SERVER_VERSION, ServerConfig};
use crate::db::{PlayerRecord, ServerDb, unix_now_secs};

/// Metadata for a loaded Lua 5.4 resource package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceMeta {
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub entry: String,
}

/// Live connected player session tracked by the authoritative server.
#[derive(Clone, Debug)]
pub struct LivePlayer {
    pub id: u32,
    pub uid: String,
    pub name: String,
    pub addr: SocketAddr,
    pub platform: PlatformTag,
    pub role: String,
    pub cash: i64,
    pub bank: i64,
    pub xp: i64,
    pub level: i64,
    pub pos: [f32; 3],
    pub heading: f32,
    pub model_hash: u64,
    pub in_vehicle: bool,
    pub veh_model: u64,
    pub dead: bool,
    pub outfit_json: String,
    pub kv_json: String,
    pub first_seen: i64,
    pub last_seen_unix: i64,
    pub last_pkt: Instant,
    pub last_move_emit_pos: [f32; 3],
    pub last_move_emit_at: Instant,
    pub last_state: Option<CoopStatePacket>,
    /// `v4.2.8` Server-cached encoded `PKT_STATE_BAG` frames unicast directly to late joiners
    /// (eliminating the O(N^2) client-side join storm on 64-slot dedicated servers!).
    /// `v4.2.9`: Account authentication status (`true` immediately when `require_account_auth = false`).
    pub authenticated: bool,
    pub cached_ped_bag: Option<Vec<u8>>,
    pub cached_veh_bag: Option<Vec<u8>>,
    pub cached_meta_bag: Option<Vec<u8>>,
    /// `v4.3.2`: Last weather index & clock observed from this player's `PKT_STATE` (used to detect
    /// deliberate live weather/clock changes made by authenticated Admins in-game).
    pub last_observed_weather: Option<i32>,
    pub last_observed_clock: Option<(u8, u8)>,
}

impl LivePlayer {
    pub fn from_db_record(
        id: u32,
        addr: SocketAddr,
        platform: PlatformTag,
        rec: PlayerRecord,
        now: Instant,
    ) -> Self {
        let pos = [rec.last_x as f32, rec.last_y as f32, rec.last_z as f32];
        Self {
            id,
            uid: rec.player_uid,
            name: rec.display_name,
            addr,
            platform,
            role: rec.role,
            cash: rec.cash,
            bank: rec.bank,
            xp: rec.xp,
            level: rec.level,
            pos,
            heading: rec.last_heading as f32,
            model_hash: rec.model_hash,
            in_vehicle: false,
            veh_model: 0,
            dead: false,
            outfit_json: rec.outfit_json,
            kv_json: rec.kv_json,
            first_seen: rec.first_seen,
            last_seen_unix: unix_now_secs(),
            last_pkt: now,
            last_move_emit_pos: pos,
            last_move_emit_at: now,
            last_state: None,
            authenticated: true,
            cached_ped_bag: None,
            cached_veh_bag: None,
            cached_meta_bag: None,
            last_observed_weather: None,
            last_observed_clock: None,
        }
    }

    pub fn to_db_record(&self) -> PlayerRecord {
        PlayerRecord {
            player_uid: self.uid.clone(),
            display_name: self.name.clone(),
            first_seen: self.first_seen,
            last_seen: unix_now_secs(),
            banned: false,
            ban_reason: String::new(),
            role: self.role.clone(),
            cash: self.cash,
            bank: self.bank,
            xp: self.xp,
            level: self.level,
            last_x: f64::from(self.pos[0]),
            last_y: f64::from(self.pos[1]),
            last_z: f64::from(self.pos[2]),
            last_heading: f64::from(self.heading),
            model_hash: self.model_hash,
            outfit_json: self.outfit_json.clone(),
            kv_json: self.kv_json.clone(),
        }
    }
    /// Returns `true` when this player currently holds the `"admin"` role.
    #[inline]
    pub fn is_admin(&self) -> bool {
        self.role.eq_ignore_ascii_case("admin")
    }
}

/// Authoritative server-wide weather, clock & environment override (`-1` = leave client unchanged).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ServerWorldState {
    pub weather_idx: i16,
    pub hour: i8,
    pub minute: i8,
    pub snow_active: bool,
    pub clock_paused: bool,
    pub rain_level: f32,
}

impl Default for ServerWorldState {
    fn default() -> Self {
        Self {
            weather_idx: -1,
            hour: -1,
            minute: -1,
            snow_active: false,
            clock_paused: false,
            rain_level: 0.0,
        }
    }
}

impl ServerWorldState {
    /// Initializes authoritative world state from `ServerConfig` (`default_weather`, `default_hour`,
    /// `default_minute`, `clock_paused`).
    pub fn from_config(cfg: &ServerConfig) -> Self {
        let weather_idx = if cfg.default_weather.trim().is_empty() {
            -1
        } else {
            weather_name_to_idx(&cfg.default_weather).unwrap_or(-1)
        };
        let hour = cfg.default_hour.clamp(-1, 23);
        let minute = if hour >= 0 {
            if cfg.default_minute >= 0 {
                cfg.default_minute.clamp(0, 59)
            } else {
                0
            }
        } else {
            cfg.default_minute.clamp(-1, 59)
        };
        Self {
            weather_idx,
            hour,
            minute,
            snow_active: matches!(weather_idx, 10..=13),
            clock_paused: cfg.clock_paused,
            rain_level: match weather_idx {
                6 => 0.65,
                7 => 0.95,
                _ => 0.0,
            },
        }
    }

    /// Returns `true` if any authoritative weather, clock, snow, pause, or rain override is active.
    #[inline]
    pub fn is_configured(&self) -> bool {
        self.weather_idx >= 0
            || self.hour >= 0
            || self.minute >= 0
            || self.snow_active
            || self.clock_paused
            || self.rain_level > 0.0
    }

    /// Returns `true` when extended environment flags (`snow_active`, `clock_paused`, `rain_level`)
    /// require a companion `StorySyncMsg::WorldEnvSync` frame alongside `ServerWorldState`.
    #[inline]
    pub fn has_extended_env(&self) -> bool {
        self.snow_active || self.clock_paused || self.rain_level > 0.0
    }

    /// Advances `(hour, minute)` by `delta_minutes` modulo 24h when a clock is active and unpaused.
    pub fn advance_minutes(&mut self, delta_minutes: u32) {
        if delta_minutes == 0 || self.hour < 0 || self.clock_paused {
            return;
        }
        let cur_h = u32::from(self.hour.clamp(0, 23) as u8);
        let cur_m = u32::from(self.minute.max(0).min(59) as u8);
        let total = (cur_h * 60 + cur_m + delta_minutes) % (24 * 60);
        self.hour = (total / 60) as i8;
        self.minute = (total % 60) as i8;
    }
}

/// Outbound server-to-client RPC or moderation action queued by Lua APIs or admin console.
#[derive(Clone, Debug, PartialEq)]
pub enum ServerAction {
    /// `target_id == 0` broadcasts to all connected players.
    Notify {
        target_id: u32,
        title: String,
        body: String,
    },
    /// `target_id == 0` broadcasts to all connected players.
    Chat {
        target_id: u32,
        sender: String,
        text: String,
        system: bool,
    },
    Teleport {
        target_id: u32,
        pos: [f32; 3],
    },
    SpawnVehicle {
        target_id: u32,
        model_hash: u32,
        pos: [f32; 3],
        heading_deg: f32,
    },
    SetCash {
        target_id: u32,
        cash: i64,
        bank: i64,
    },
    SyncWorld {
        weather_idx: i16,
        hour: i8,
        minute: i8,
    },
    Kick {
        target_id: u32,
        reason: String,
    },
    Ban {
        target_id: u32,
        reason: String,
    },
}

/// Shared mutex-guarded server state accessed by both the UDP loop and Lua host callbacks.
pub struct ServerShared {
    pub server_name: String,
    pub description: String,
    pub tags: String,
    pub max_players: u16,
    pub password_protected: bool,
    pub version: String,
    pub players: HashMap<u32, LivePlayer>,
    pub world: ServerWorldState,
    pub db: ServerDb,
    pub actions: Vec<ServerAction>,
    pub logs: Vec<String>,
    pub loaded_resources: Vec<ResourceMeta>,
    /// Currently elected lowest-ID player acting as World-Sync authority (`0` when server is empty).
    pub world_sync_authority_id: u32,
}

impl ServerShared {
    pub fn new(cfg: &ServerConfig, db: ServerDb) -> Self {
        Self {
            server_name: cfg.name.clone(),
            description: cfg.description.clone(),
            tags: cfg.tags.clone(),
            max_players: cfg.max_players,
            password_protected: !cfg.password.trim().is_empty(),
            version: SERVER_VERSION.to_owned(),
            players: HashMap::new(),
            world: ServerWorldState::from_config(cfg),
            db,
            actions: Vec::new(),
            logs: Vec::new(),
            loaded_resources: Vec::new(),
            world_sync_authority_id: 0,
        }
    }

    pub fn push_log(&mut self, msg: impl Into<String>) {
        let line = msg.into();
        if self.logs.len() >= 256 {
            self.logs.remove(0);
        }
        self.logs.push(line);
    }

    pub fn find_player_id_by_uid(&self, uid: &str) -> Option<u32> {
        self.players
            .values()
            .find(|p| p.uid == uid)
            .map(|p| p.id)
    }

    /// Resolves a connected player by numeric `id`, `player_uid`, or case-insensitive display name.
    pub fn find_player_id_by_uid_or_name(&self, query: &str) -> Option<u32> {
        let q = query.trim();
        if q.is_empty() {
            return None;
        }
        if let Ok(id) = q.parse::<u32>()
            && self.players.contains_key(&id)
        {
            return Some(id);
        }
        self.players
            .values()
            .find(|p| p.uid.eq_ignore_ascii_case(q) || p.name.eq_ignore_ascii_case(q))
            .map(|p| p.id)
    }
}

/// Standard Jenkins one-at-a-time (JOAAT) 32-bit lowercase hash for model / weather names.
pub fn joaat_hash(input: &str) -> u32 {
    let mut hash: u32 = 0;
    for b in input.trim().bytes() {
        let lower = b.to_ascii_lowercase();
        hash = hash.wrapping_add(u32::from(lower));
        hash = hash.wrapping_add(hash.wrapping_shl(10));
        hash ^= hash.wrapping_shr(6);
    }
    hash = hash.wrapping_add(hash.wrapping_shl(3));
    hash ^= hash.wrapping_shr(11);
    hash = hash.wrapping_add(hash.wrapping_shl(15));
    hash
}

/// Parses a numeric hash (`"0x..."` or decimal) OR hashes an alphanumeric model identifier via JOAAT.
pub fn parse_or_hash_model(raw: &str) -> Option<u32> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
        && let Ok(v) = u32::from_str_radix(hex, 16)
        && v != 0
    {
        return Some(v);
    }
    if let Ok(v) = s.parse::<u32>()
        && v != 0
    {
        return Some(v);
    }
    let h = joaat_hash(s);
    if h != 0 { Some(h) } else { None }
}

/// Maps a friendly weather slug (case-insensitive) to a canonical weather index (`0..=14`).
pub fn weather_name_to_idx(name: &str) -> Option<i16> {
    let norm = name.trim().to_ascii_lowercase();
    if let Ok(idx) = norm.parse::<i16>()
        && (0..=32).contains(&idx)
    {
        return Some(idx);
    }
    match norm.as_str() {
        "extrasunny" | "sunny" | "sun" => Some(0),
        "clear" => Some(1),
        "clouds" | "cloudy" => Some(2),
        "smog" => Some(3),
        "foggy" | "fog" => Some(4),
        "overcast" => Some(5),
        "rain" | "rainy" => Some(6),
        "thunder" | "storm" | "thunderstorm" => Some(7),
        "clearing" => Some(8),
        "neutral" => Some(9),
        "snow" | "snowing" => Some(10),
        "blizzard" => Some(11),
        "snowlight" => Some(12),
        "xmas" => Some(13),
        "halloween" => Some(14),
        _ => None,
    }
}

/// Maps a canonical weather index (`0..=14`) back to a human-readable label.
pub fn weather_idx_to_name(idx: i16) -> &'static str {
    match idx {
        0 => "extrasunny",
        1 => "clear",
        2 => "clouds",
        3 => "smog",
        4 => "foggy",
        5 => "overcast",
        6 => "rain",
        7 => "thunder",
        8 => "clearing",
        9 => "neutral",
        10 => "snow",
        11 => "blizzard",
        12 => "snowlight",
        13 => "xmas",
        14 => "halloween",
        _ if idx < 0 => "auto",
        _ => "custom",
    }
}

/// Derives a clean persistent fallback `player_uid` when a client joins without an explicit UID.
pub fn fallback_player_uid(display_name: &str, peer_id: u32) -> String {
    let clean: String = display_name
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(32)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if clean.is_empty() {
        format!("peer_{peer_id:08x}")
    } else {
        format!("name_{clean}")
    }
}
