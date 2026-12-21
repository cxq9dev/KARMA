//! Zero-cost Online Co-Op stub module compiled when `--no-default-features` (Trainer-Only build)
//! is selected. Contains zero `karma-mp-proto`, `karma-relay`, UDP socket, or background-thread
//! dependencies — every runtime entry point compiles down to an inline no-op.
#![allow(dead_code, unused_variables, clippy::too_many_arguments)]

use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Core Protocol & State Constants (zero external dependencies)
// ---------------------------------------------------------------------------

pub const COOP_MODE_OFF: u8 = 0;
pub const COOP_MODE_HOST: u8 = 1;
pub const COOP_MODE_CLIENT: u8 = 2;

pub const COOP_QUICK_CHAT_PRESETS: &[&str] = &[
    "Hop in! Let's roll!",
    "Follow me!",
    "Wait up!",
    "TP to me!",
    "Nice car!",
    "Watch out!",
];

pub const WORLD_SYNC_MAX_PER_PACKET: usize = 34;
pub const WORLD_SYNC_MAX_PEDS: usize = 64;
pub const WORLD_SYNC_MAX_VEHS: usize = 64;
pub const WORLD_SYNC_MAX_TOTAL: usize = 128;
pub const WORLD_SYNC_RADIUS_M: f32 = 100.0;
pub const MAX_PED_OUTFIT_ITEMS: usize = 64;
pub const MAX_VEH_MOD_ITEMS: usize = 24;
pub const PED_APPEARANCE_EXT_V2_TAG: u8 = 0xB2;
pub const PED_APPEARANCE_FLAG_STRIPPED: u8 = 1 << 0;
pub const SERVER_FLAG_DISALLOW_TRAINER: u8 = 1 << 0;
pub const SERVER_FLAG_ADMIN_TRAINER: u8 = 1 << 1;
pub const SERVER_FLAG_REQUIRE_ACCOUNT_AUTH: u8 = 1 << 2;
pub const VEH_CUSTOM_PAINT_PRIMARY: u8 = 1 << 0;
pub const VEH_CUSTOM_PAINT_SECONDARY: u8 = 1 << 1;
pub const VEH_CUSTOM_PAINT_PEARL: u8 = 1 << 2;
pub const VEH_CUSTOM_PAINT_WHEEL: u8 = 1 << 3;
pub const VEH_CUSTOM_PAINT_NEON: u8 = 1 << 4;
pub const HEADER_SESSION_FLAGS_MASK: u16 = 0x1FFF;
pub const EXT_ACT_CLIMB: u8 = 1 << 0;
pub const EXT_ACT_SWIM: u8 = 1 << 1;
pub const EXT_ACT_SITTING: u8 = 1 << 2;
pub const EXT_ACT_MASK: u8 = EXT_ACT_CLIMB | EXT_ACT_SWIM | EXT_ACT_SITTING;
pub const MAX_RECENT_CUSTOM_RELAYS: usize = 5;
pub const OFFICIAL_PUBLIC_RELAY_ADDR: &str = "147.224.15.4:27019";
pub const OFFICIAL_EU_PUBLIC_RELAY_ADDR: &str = "130.61.47.123:27019";
pub const OFFICIAL_SA_PUBLIC_RELAY_ADDR: &str = "152.67.61.235:27019";
pub const OFFICIAL_ALT_STUN_PORT: u16 = 27020;
pub const PEER_VISIBLE_COACH_RADIUS_M: f32 = 150.0;
pub const EVT_WORLD_NPC_DAMAGE: u8 = 8;
pub const EVT_WORLD_NPC_COMBAT_STATE: u8 = 9;
pub const EVT_CUTSCENE_START: u8 = 10;
pub const EVT_CUTSCENE_SYNC: u8 = 11;
pub const EVT_CUTSCENE_END: u8 = 12;
pub const EVT_VEH_RADIO: u8 = 13;
pub const EVT_GUNSHOT: u8 = 14;
pub const EVT_EXPLOSION_EX: u8 = 15;
pub const EVT_MISSION_OBJECTIVE: u8 = 16;
pub const EVT_VEH_DAMAGE: u8 = 17;
pub const EVT_VEH_OWNERSHIP: u8 = 18;
pub const EVT_SERVER_NOTIFY: u8 = 21;
pub const EVT_SERVER_TELEPORT: u8 = 22;
pub const EVT_SERVER_WORLD_STATE: u8 = 23;
pub const EVT_SERVER_SPAWN_VEH: u8 = 24;
pub const EVT_SERVER_SET_CASH: u8 = 25;
pub const EVT_WORLD_SYNC_AUTHORITY: u8 = 26;
pub const EVT_MISSION_VEH_CLAIM: u8 = 27;
pub const MISSION_VEH_CLAIM_RELEASE: i8 = -2;
pub const EVT_WORLD_VEH_DAMAGE: u8 = 28;
pub const EVT_PEER_KICKED: u8 = 29;
pub const CHAOS_EVENT_STOP_ID: u8 = u8::MAX;
pub const DEFAULT_DEDICATED_SERVER_PORT: u16 = 27025;
pub const VEH_OWN_FLAG_RELEASE: u8 = 1 << 0;
pub const RLY_FLAG_PUBLIC: u16 = 1 << 0;
pub const RLY_FLAG_FAIR_PLAY_NO_GODMODE: u16 = 1 << 1;
pub const RLY_FLAG_FRIENDLY_FIRE: u16 = 1 << 2;
pub const RLY_FLAG_SYNC_WORLD: u16 = 1 << 3;
pub const RLY_FLAG_EMPTY_WORLD: u16 = 1 << 4;
pub const RLY_FLAG_WORLD_POLICY_AUTH: u16 = 1 << 5;
pub const RLY_FLAG_PASSWORD: u16 = 1 << 6;
pub const RLY_FLAG_DEDICATED: u16 = 1 << 7;
pub const RLY_FLAG_LUA: u16 = 1 << 8;
pub const ROOM_FLAG_DEDICATED: u8 = 1 << 7;
pub const FLAG_PASSIVE_MODE: u16 = 1 << 9;
pub const FLAG_TYPING_CHAT: u16 = 1 << 10;
pub const FLAG_SHARED_WANTED: u16 = 1 << 11;
pub const FLAG_STORY_WANTED_SYNC: u16 = 1 << 12;
pub const RLY_HOST_MIGRATED: u8 = 20;
pub const KILL_FLAG_PVP: u8 = 1 << 0;
pub const KILL_FLAG_HEADSHOT: u8 = 1 << 1;
pub const KILL_FLAG_SUICIDE: u8 = 1 << 2;
pub const KILL_FLAG_POLICE: u8 = 1 << 3;
pub const KILL_FLAG_EXPLOSION: u8 = 1 << 4;
pub const KILL_FLAG_NPC: u8 = 1 << 5;
pub const KILL_FLAG_SYSTEM_FEED: u8 = 1 << 6;
pub const VEH_DMG_FLAG_ON_FIRE: u8 = 1 << 0;
pub const VEH_DMG_FLAG_WRECKED: u8 = 1 << 1;
pub const VEH_DMG_FLAG_ENGINE_SMOKING: u8 = 1 << 2;
pub const VEH_DMG_FLAG_REPAIRED: u8 = 1 << 3;
pub const VEH_DMG_FLAG_ENGINE_OFF: u8 = 1 << 4;
pub const VEH_DMG_FLAG_DOORS_OPEN_VALID: u8 = 1 << 5;
pub const VEH_LIGHT_BROKEN_HL_L: u8 = 1 << 0;
pub const VEH_LIGHT_BROKEN_HL_R: u8 = 1 << 1;
pub const VEH_LIGHT_BROKEN_TL_L: u8 = 1 << 2;
pub const VEH_LIGHT_BROKEN_TL_R: u8 = 1 << 3;
pub const VEH_LIGHT_BROKEN_MASK: u8 = 0x0F;
pub const VEH_LIGHT_ON_HEADLIGHTS: u8 = 1 << 4;
pub const VEH_LIGHT_ON_HIGHBEAMS: u8 = 1 << 5;
pub const VEH_LIGHT_ON_BRAKES: u8 = 1 << 6;
pub const VEH_LIGHT_WORKING_VALID: u8 = 1 << 7;
pub const WS_PED_FLAG_MISSION: u8 = 1 << 0;
pub const WS_PED_FLAG_HOSTILE: u8 = 1 << 1;
pub const WS_PED_FLAG_IN_COMBAT: u8 = 1 << 2;
pub const WS_PED_FLAG_ARMED: u8 = 1 << 3;
pub const WS_PED_FLAG_DEAD: u8 = 1 << 4;
pub const WS_PED_FLAG_RECENT_DEATH: u8 = 1 << 5;
pub const WS_PED_FLAG_FIRING: u8 = 1 << 6;
pub const WS_PED_FLAG_ALLY: u8 = 1 << 7;
pub const VEH_TYPE_ICON_CAR: u8 = 0;
pub const VEH_TYPE_ICON_BIKE: u8 = 1;
pub const VEH_TYPE_ICON_HELI: u8 = 2;
pub const VEH_TYPE_ICON_PLANE: u8 = 3;
pub const VEH_TYPE_ICON_BOAT: u8 = 4;
pub const VEH_TYPE_ICON_TANK: u8 = 5;
pub const VEH_TYPE_ICON_SUB: u8 = 6;
pub const STORY_MODE_CONFIG: u8 = 6;
pub const STORY_MISSION_LIFECYCLE: u8 = 7;
pub const STORY_PARTNER_CONTROL: u8 = 8;
pub const STORY_MISSION_FEED: u8 = 9;
pub const STORY_MISSION_BLIPS: u8 = 10;
pub const STORY_DOOR_SYNC: u8 = 11;
pub const STORY_INTERIOR_PIN: u8 = 12;
pub const STORY_MISSION_OBJECTS: u8 = 13;
pub const STORY_SCREEN_FADE: u8 = 14;
pub const STORY_SCRIPT_CAM_FALLBACK: u8 = 15;
pub const STORY_WORLD_ENV_SYNC: u8 = 16;
pub const STORY_SEATED_OCCUPANTS: u8 = 17;
pub const STORY_MISSION_MIN_PED_CAP: usize = 40;
pub const STORY_MISSION_MIN_VEH_CAP: usize = 24;
pub const STORY_MISSION_MAX_OBJECTS: usize = 32;
pub const STORY_MISSION_MAX_BLIPS: usize = 32;
pub const STORY_MISSION_MAX_DOORS: usize = 32;
pub const STORY_MISSION_MAX_SEATED_OCCUPANTS: usize = 32;
pub const STORY_BLIPS_MAX_PER_CHUNK: usize = 8;
pub const STORY_BLIP_MAX_MODS: usize = 8;
pub const STORY_BLIP_MAX_NAME_BYTES: usize = 32;
pub const STORY_OBJECTS_MAX_PER_CHUNK: usize = 24;
pub const STORY_FEED_MAX_LINE1_BYTES: usize = 64;
pub const STORY_FEED_MAX_BODY_BYTES: usize = 240;
pub const PARTNER_CTRL_AUTHORITATIVE_POSE: u8 = 0;
pub const PARTNER_CTRL_SCRIPT_WARP: u8 = 1;
pub const PARTNER_CTRL_ROLE_SWAP: u8 = 2;
pub const MISSION_FEED_CH_OBJECTIVE: u8 = 4;
pub const MISSION_FEED_CH_SUBTITLE: u8 = 12;
pub const MISSION_OBJ_FLAG_DYNAMIC: u8 = 1 << 0;
pub const MISSION_OBJ_FLAG_BROKEN: u8 = 1 << 1;
pub const MISSION_OBJ_FLAG_FROZEN: u8 = 1 << 2;
pub const MISSION_OBJ_FLAG_INVISIBLE: u8 = 1 << 3;
pub const SEATED_OCC_FLAG_MISSION: u8 = 1 << 0;
pub const SEATED_OCC_FLAG_HOSTILE: u8 = 1 << 1;
pub const SEATED_OCC_FLAG_ALLY: u8 = 1 << 2;
pub const SEATED_OCC_FLAG_DEAD: u8 = 1 << 3;
pub const SEATED_OCC_FLAG_FIRING: u8 = 1 << 4;
pub const WORLD_ENT_FLAG_MISSION: u8 = 1 << 7;
pub const WORLD_ENT_FLAG_VEH_WRECKED: u8 = 1 << 6;
pub const WORLD_ENT_FLAG_VEH_ON_FIRE: u8 = 1 << 5;
pub const WORLD_ENT_FLAG_VEH_TIRES_BURST: u8 = 1 << 4;
pub const WORLD_ENT_FLAG_HAS_DRIVER: u8 = 1 << 0;
pub const WORLD_ENT_FLAG_COP_DRIVER: u8 = 1 << 1;

pub const ACT_WALK: u16 = 1 << 0;
pub const ACT_RUN: u16 = 1 << 1;
pub const ACT_SPRINT: u16 = 1 << 2;
pub const ACT_CROUCH: u16 = 1 << 3;
pub const ACT_AIM: u16 = 1 << 4;
pub const ACT_FIRE: u16 = 1 << 5;
pub const ACT_JUMP: u16 = 1 << 6;
pub const ACT_RAGDOLL: u16 = 1 << 7;
pub const ACT_IN_VEH: u16 = 1 << 8;
pub const ACT_PASSENGER: u16 = 1 << 9;
pub const ACT_PRONE: u16 = 1 << 10;
pub const ACT_DEAD: u16 = 1 << 11;
pub const ACT_IN_CUTSCENE: u16 = 1 << 12;
pub const ACT_RELOAD: u16 = 1 << 13;
pub const ACT_MELEE: u16 = 1 << 14;
pub const ACT_IN_INTERIOR: u16 = 1 << 15;

pub const STANCE_STAND: u8 = 0;
pub const STANCE_CROUCH: u8 = 1;
pub const STANCE_PRONE: u8 = 2;

pub const VEH_FLAG_HEADLIGHTS: u16 = 1 << 0;
pub const VEH_FLAG_HIGH_BEAMS: u16 = 1 << 1;
pub const VEH_FLAG_SIREN: u16 = 1 << 2;
pub const VEH_FLAG_HORN: u16 = 1 << 3;
pub const VEH_FLAG_HANDBRAKE: u16 = 1 << 4;
pub const VEH_FLAG_BRAKE_LIGHTS: u16 = 1 << 5;
pub const VEH_FLAG_ENGINE_ON: u16 = 1 << 6;
pub const VEH_FLAG_REVERSE_GEAR: u16 = 1 << 7;
pub const VEH_FLAG_DOOR_FL: u16 = 1 << 8;
pub const VEH_FLAG_DOOR_FR: u16 = 1 << 9;
pub const VEH_FLAG_DOOR_RL: u16 = 1 << 10;
pub const VEH_FLAG_DOOR_RR: u16 = 1 << 11;
pub const VEH_FLAG_DOOR_HOOD: u16 = 1 << 12;
pub const VEH_FLAG_DOOR_TRUNK: u16 = 1 << 13;
pub const VEH_FLAG_DOORS_OPEN_MASK: u16 = 0x3F00;
pub const VEH_FLAG_ROOF_DOWN: u16 = 1 << 14;
pub const VEH_FLAG_SIREN_MUTED: u16 = 1 << 15;
pub const TIRE_BIT_FL: u8 = 1 << 0;
pub const TIRE_BIT_FR: u8 = 1 << 1;
pub const TIRE_BIT_ML: u8 = 1 << 2;
pub const TIRE_BIT_MR: u8 = 1 << 3;
pub const TIRE_BIT_RL: u8 = 1 << 4;
pub const TIRE_BIT_RR: u8 = 1 << 5;
pub const TIRE_BIT_EXT6: u8 = 1 << 6;
pub const TIRE_BIT_EXT7: u8 = 1 << 7;
pub const TIRE_MASK_ALL: u8 = 0xFF;
pub const VEH_ORIENT_SNAP_DEADBAND_RAD: f32 = 0.08;
pub const VEH_ORIENT_SNAP_DEADBAND_DEG: f32 = 4.6;

pub const DOOR_BIT_FL: u8 = 1 << 0;
pub const DOOR_BIT_FR: u8 = 1 << 1;
pub const DOOR_BIT_RL: u8 = 1 << 2;
pub const DOOR_BIT_RR: u8 = 1 << 3;
pub const DOOR_BIT_HOOD: u8 = 1 << 4;
pub const DOOR_BIT_TRUNK: u8 = 1 << 5;
pub const DOOR_MASK_ALL: u8 = 0x3F;

pub const PEER_SPAWN_BUBBLE_RADIUS_M: f32 = 245.0;
pub const PEER_DESPAWN_BUBBLE_RADIUS_M: f32 = 260.0;

pub const RACE_PHASE_IDLE: u8 = 0;
pub const RACE_PHASE_COUNTDOWN: u8 = 1;
pub const RACE_PHASE_LIVE: u8 = 2;
pub const RACE_PHASE_FINISHED: u8 = 3;

pub const ROOM_FLAG_PUBLIC: u8 = 1 << 0;
pub const ROOM_FLAG_FRIENDLY_FIRE: u8 = 1 << 1;
pub const ROOM_FLAG_FAIR_PLAY_NO_GODMODE: u8 = 1 << 2;
pub const ROOM_FLAG_PASSWORD_PROTECTED: u8 = 1 << 6;

pub const NAT_UNKNOWN: u8 = 0;
pub const SPRING_CONVERGE_MAX_DRIFT_M: f32 = 12.0;

#[inline]
pub fn pack_veh_throttle_brake(throttle: f32, brake: f32, veh_flags: u16) -> (i8, u16) {
    let t = if throttle.is_finite() { throttle.clamp(-1.0, 1.0) } else { 0.0 };
    let b = if brake.is_finite() { brake.clamp(0.0, 1.0) } else { 0.0 };
    let mut flags = veh_flags & !VEH_FLAG_REVERSE_GEAR;
    if t < -0.05 && b <= 0.25 {
        flags |= VEH_FLAG_REVERSE_GEAR;
        let q = (t * 127.0).clamp(-127.0, -1.0) as i8;
        (q, flags)
    } else if b > 0.05 {
        flags |= VEH_FLAG_BRAKE_LIGHTS;
        let q = (-b * 127.0).clamp(-127.0, -1.0) as i8;
        (q, flags)
    } else if t > 0.05 {
        let q = (t * 127.0).clamp(1.0, 127.0) as i8;
        (q, flags)
    } else {
        (0, flags)
    }
}

#[inline]
pub fn unpack_veh_throttle_brake(packed: i8, veh_flags: u16) -> (f32, f32) {
    if packed > 0 {
        ((f32::from(packed) / 127.0).clamp(0.0, 1.0), 0.0)
    } else if packed < 0 {
        let mag = (-(f32::from(packed)) / 127.0).clamp(0.0, 1.0);
        if (veh_flags & VEH_FLAG_REVERSE_GEAR) != 0 {
            (-mag, 0.0)
        } else {
            (0.0, mag)
        }
    } else if (veh_flags & VEH_FLAG_BRAKE_LIGHTS) != 0 {
        (0.0, 0.35)
    } else {
        (0.0, 0.0)
    }
}

#[inline]
pub fn distance_tiered_tx_interval_ms(dist_m: f32) -> u64 {
    if !dist_m.is_finite() || dist_m < 35.0 {
        25
    } else if dist_m < 150.0 {
        33
    } else if dist_m < 260.0 {
        66
    } else {
        250
    }
}

// ---------------------------------------------------------------------------
// Mirror Types (match `src/coop.rs` public API 1:1)
// ---------------------------------------------------------------------------

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlatformTag {
    #[default]
    Unknown = 0,
    PcWindows = 1,
    Ps5Prospero = 2,
    LinuxProton = 3,
}

impl PlatformTag {
    #[inline(always)]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::PcWindows => "[PC]",
            Self::Ps5Prospero => "[PS5]",
            Self::LinuxProton => "[LNX]",
            Self::Unknown => "[?]",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RoomCode(pub [u8; 6]);

impl RoomCode {
    pub const ZERO: Self = Self([0u8; 6]);

    #[inline(always)]
    pub fn format_dashed(&self) -> [u8; 7] {
        [
            self.0[0], self.0[1], self.0[2], b'-', self.0[3], self.0[4], self.0[5],
        ]
    }

    #[inline(always)]
    pub fn format_string(&self) -> String {
        String::new()
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RelayRegion {
    #[default]
    Auto = 0,
    UsEast = 1,
    EuCentral = 2,
    Sa = 3,
    ApEast = 4,
    Custom = 5,
    LocalLan = 6,
}

impl RelayRegion {
    #[inline(always)]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::UsEast => "us-east",
            Self::EuCentral => "eu-central",
            Self::Sa => "sa",
            Self::ApEast => "ap-east",
            Self::Custom => "custom",
            Self::LocalLan => "local-lan",
        }
    }

    #[inline(always)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Best Ping)",
            Self::UsEast => "US-East",
            Self::EuCentral => "EU-Central",
            Self::Sa => "SA",
            Self::ApEast => "AP-East",
            Self::Custom => "Custom",
            Self::LocalLan => "Local LAN",
        }
    }

    #[inline(always)]
    pub const fn default_endpoint(self) -> &'static str {
        match self {
            Self::UsEast => OFFICIAL_PUBLIC_RELAY_ADDR,
            Self::EuCentral => OFFICIAL_EU_PUBLIC_RELAY_ADDR,
            Self::Sa => OFFICIAL_SA_PUBLIC_RELAY_ADDR,
            Self::ApEast => "ap-east.relay.karma.invalid:27019",
            _ => "",
        }
    }

    #[inline(always)]
    pub const fn default_alt_stun_port(self) -> u16 {
        match self {
            Self::UsEast | Self::EuCentral | Self::Sa => OFFICIAL_ALT_STUN_PORT,
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoopTransportSummary {
    pub selected_region: RelayRegion,
    pub active_region: RelayRegion,
    pub nat_type: u8,
    pub nat_label: &'static str,
    pub direct_peers: usize,
    pub relayed_peers: usize,
    pub rtt_ms: Option<u32>,
    pub link_badge: String,
}

impl Default for CoopTransportSummary {
    fn default() -> Self {
        Self {
            selected_region: RelayRegion::Auto,
            active_region: RelayRegion::Auto,
            nat_type: NAT_UNKNOWN,
            nat_label: "Disabled",
            direct_peers: 0,
            relayed_peers: 0,
            rtt_ms: None,
            link_badge: "Offline".to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            w: 1.0,
        }
    }
}

#[inline(always)]
pub fn quat_to_basis_axes(_q: Quat) -> ([f32; 3], [f32; 3], [f32; 3]) {
    ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0])
}

#[inline]
pub fn spring_converge_pos(
    current: [f32; 3],
    target: [f32; 3],
    target_vel: [f32; 3],
    dt_s: f32,
    max_snap_m: f32,
) -> [f32; 3] {
    let dx = target[0] - current[0];
    let dy = target[1] - current[1];
    let dz = target[2] - current[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if !dist.is_finite() || dist > max_snap_m {
        return target;
    }
    let dt = dt_s.clamp(0.001, 0.1);
    let alpha = (1.0 - (-8.0 * dt).exp()).clamp(0.0, 1.0);
    [
        current[0] + dx * alpha + target_vel[0] * dt * (1.0 - alpha),
        current[1] + dy * alpha + target_vel[1] * dt * (1.0 - alpha),
        current[2] + dz * alpha + target_vel[2] * dt * (1.0 - alpha),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseSnapshot {
    pub stamp_ms: u32,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub yaw_rate_deg_s: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CorrectionMode {
    VelocityBlend([f32; 3]),
    SmoothLerp([f32; 3]),
    HardSnap([f32; 3]),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EvaluatedPose {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub rot_quat: Quat,
    pub extrapolated_ms: u32,
}

#[derive(Clone, Debug)]
pub struct SnapshotJitterBuffer<const N: usize> {
    last: Option<PoseSnapshot>,
}

impl<const N: usize> Default for SnapshotJitterBuffer<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SnapshotJitterBuffer<N> {
    #[inline(always)]
    pub const fn new() -> Self {
        Self { last: None }
    }

    #[inline(always)]
    pub fn push(&mut self, snap: PoseSnapshot) {
        self.last = Some(snap);
    }

    #[inline]
    pub fn sample(&self, _now_ms: u32) -> Option<EvaluatedPose> {
        let s = self.last?;
        Some(EvaluatedPose {
            pos: s.pos,
            vel: s.vel,
            yaw_deg: s.yaw_deg,
            pitch_deg: s.pitch_deg,
            roll_deg: s.roll_deg,
            rot_quat: Quat::default(),
            extrapolated_ms: 0,
        })
    }

    #[inline]
    pub fn compute_correction(
        current_pos: [f32; 3],
        target: &EvaluatedPose,
        dt_s: f32,
    ) -> CorrectionMode {
        let dx = target.pos[0] - current_pos[0];
        let dy = target.pos[1] - current_pos[1];
        let dz = target.pos[2] - current_pos[2];
        let err_m = (dx * dx + dy * dy + dz * dz).sqrt();
        if !err_m.is_finite() || err_m > 6.0 {
            CorrectionMode::HardSnap(target.pos)
        } else if err_m < 2.5 {
            CorrectionMode::VelocityBlend([
                target.vel[0] + dx * 4.5,
                target.vel[1] + dy * 4.5,
                target.vel[2] + dz * 4.5,
            ])
        } else {
            let alpha = (dt_s.clamp(0.001, 0.1) * 10.0).clamp(0.05, 0.65);
            CorrectionMode::SmoothLerp([
                current_pos[0] + dx * alpha,
                current_pos[1] + dy * alpha,
                current_pos[2] + dz * alpha,
            ])
        }
    }

    #[inline]
    pub fn compute_spring_correction(
        current_pos: [f32; 3],
        _current_vel: [f32; 3],
        target: &EvaluatedPose,
        dt_s: f32,
    ) -> CorrectionMode {
        Self::compute_correction(current_pos, target, dt_s)
    }

    #[inline]
    pub fn compute_spring_correction_ex(
        current_pos: [f32; 3],
        _current_vel: [f32; 3],
        target: &EvaluatedPose,
        dt_s: f32,
        _max_snap_m: f32,
        _speed_mps: f32,
    ) -> CorrectionMode {
        Self::compute_correction(current_pos, target, dt_s)
    }
}

#[derive(Clone, Debug, Default)]
pub struct WorldSyncJitterSlot {
    pub buffer: SnapshotJitterBuffer<4>,
}

impl WorldSyncJitterSlot {
    #[inline(always)]
    pub const fn new() -> Self {
        Self {
            buffer: SnapshotJitterBuffer::new(),
        }
    }
    #[inline(always)]
    pub fn clear(&mut self) {}
    #[inline(always)]
    pub fn push(&mut self, _stamp_ms: u32, _pos: [f32; 3], _vel: [f32; 3], _yaw_deg: f32) {}
    #[inline(always)]
    pub fn sample_monotonic(&mut self, _now_ms: u32, _delay_ms: u32) -> Option<EvaluatedPose> {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CoopEventKind {
    WeaponShot {
        start: [f32; 3],
        end: [f32; 3],
        weapon_hash: u32,
    },
    Explosion {
        pos: [f32; 3],
        tag: u32,
    },
    QuickChat {
        sender: String,
        text: String,
    },
    TeleportInvite {
        pos: [f32; 3],
    },
    DamageHit {
        target_peer_id: u32,
        damage: f32,
        weapon_hash: u32,
        bone_tag: u16,
        lethal: bool,
    },
    EmoteTrigger {
        anim_id: u16,
    },
    SummonAll {
        pos: [f32; 3],
    },
    WorldNpcDamage {
        net_ent_id: u32,
        damage: f32,
        weapon_hash: u32,
        lethal: bool,
    },
    WorldNpcCombatState {
        net_ent_id: u32,
        weapon_hash: u32,
        health_pct: u8,
        flags: u8,
        outfit_hash: u32,
    },
    CutsceneStart {
        scene_hash: u32,
        playback_list_hash: u32,
        time_ms: u32,
        origin: [f32; 3],
        yaw_deg: f32,
    },
    CutsceneSync {
        scene_hash: u32,
        time_ms: u32,
    },
    CutsceneEnd {
        scene_hash: u32,
    },
    VehRadio {
        station_hash: u32,
        veh_net_id: u32,
    },
    Gunshot {
        origin: [f32; 3],
        target: [f32; 3],
        weapon_hash: u32,
        damage: f32,
    },
    ExplosionEx {
        pos: [f32; 3],
        explosion_tag: i32,
        dmg_scale: f32,
    },
    MissionObjective {
        mission_active: bool,
        mission_hash: u32,
        objective_pos: [f32; 3],
        blip_sprite: u32,
        blip_color: u32,
    },
    VehDamage {
        net_ent_id: u32,
        doors_broken_mask: u8,
        doors_open_mask: u8,
        windows_broken_mask: u8,
        lights_state_mask: u8,
        tire_burst_mask: u8,
        damage_flags: u8,
    },
    VehOwnership {
        veh_net_id: u64,
        owner_peer_id: u32,
        epoch: u32,
        seat_mask: u16,
        flags: u8,
    },
    ServerNotify {
        title: String,
        body: String,
    },
    ServerTeleport {
        pos: [f32; 3],
    },
    ServerWorldState {
        weather_idx: i16,
        hour: i8,
        minute: i8,
    },
    ServerSpawnVeh {
        model_hash: u32,
        pos: [f32; 3],
        heading_deg: f32,
    },
    ServerSetCash {
        cash: i64,
        bank: i64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoopEvent {
    pub peer_id: u32,
    pub kind: CoopEventKind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldSyncEntity {
    pub net_id: u32,
    pub is_veh: bool,
    pub model_hash: u64,
    pub pos: [f32; 3],
    pub heading_deg: f32,
    pub vel: [f32; 3],
    pub flags: u8,
}

impl WorldSyncEntity {
    #[inline(always)]
    pub const fn is_mission(self) -> bool {
        (self.flags & WORLD_ENT_FLAG_MISSION) != 0
    }
    #[inline(always)]
    pub const fn has_driver(self) -> bool {
        (self.flags & WORLD_ENT_FLAG_HAS_DRIVER) != 0
    }
    #[inline(always)]
    pub const fn has_cop_driver(self) -> bool {
        (self.flags & WORLD_ENT_FLAG_COP_DRIVER) != 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldSyncPedCandidate {
    pub entity: WorldSyncEntity,
    pub dist_m: f32,
    pub flags: u8,
    pub weapon_hash: u32,
    pub health_pct: u8,
    pub outfit_hash: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldNpcDamageCmd {
    pub attacker_peer_id: u32,
    pub net_ent_id: u32,
    pub damage: f32,
    pub weapon_hash: u32,
    pub lethal: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldNpcCombatStateCmd {
    pub net_ent_id: u32,
    pub weapon_hash: u32,
    pub health_pct: u8,
    pub flags: u8,
    pub outfit_hash: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutfitSlotItem {
    pub slot_hash: u32,
    pub item_hash: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VehModItem {
    pub slot_hash: u32,
    pub mod_hash: u32,
}

/// `v4.1.4`: Sentinel indicating no named Body & Stats preset is active.
pub const PED_BODY_PRESET_NONE: u8 = 0xFF;

/// `v4.1.4`: Compact live `Body & Stats` appearance payload (stub mirror for `--no-default-features`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PedBodyParams {
    pub preset_idx: u8,
    pub scale_q1000: u16,
    pub fat_q1000: i16,
    pub muscle_q1000: i16,
    pub muscle_def_q1000: u16,
}

impl PedBodyParams {
    pub const DEFAULT: Self = Self {
        preset_idx: PED_BODY_PRESET_NONE,
        scale_q1000: 1000,
        fat_q1000: 0,
        muscle_q1000: 0,
        muscle_def_q1000: 0,
    };

    #[inline]
    pub fn from_floats(
        scale: f32,
        fat: f32,
        muscle: f32,
        muscle_def: f32,
        preset_idx: Option<u8>,
    ) -> Self {
        let sc = if scale.is_finite() { scale.clamp(0.35, 3.0) } else { 1.0 };
        let fa = if fat.is_finite() { fat.clamp(-1.5, 2.0) } else { 0.0 };
        let mu = if muscle.is_finite() { muscle.clamp(-1.0, 2.0) } else { 0.0 };
        let md = if muscle_def.is_finite() { muscle_def.clamp(0.0, 1.5) } else { 0.0 };
        let scale_q = ((sc * 1000.0).round() as i32).clamp(350, 3000) as u16;
        let fat_q = ((fa * 1000.0).round() as i32).clamp(-1500, 2000) as i16;
        let mus_q = ((mu * 1000.0).round() as i32).clamp(-1000, 2000) as i16;
        let def_q = ((md * 1000.0).round() as i32).clamp(0, 1500) as u16;
        let p_idx = match preset_idx {
            Some(i) if i != PED_BODY_PRESET_NONE => i,
            _ => PED_BODY_PRESET_NONE,
        };
        Self {
            preset_idx: p_idx,
            scale_q1000: if scale_q.abs_diff(1000) <= 10 { 1000 } else { scale_q },
            fat_q1000: if fat_q.abs() <= 5 { 0 } else { fat_q },
            muscle_q1000: if mus_q.abs() <= 5 { 0 } else { mus_q },
            muscle_def_q1000: if def_q <= 5 { 0 } else { def_q },
        }
    }

    #[inline]
    pub const fn is_default(self) -> bool {
        self.preset_idx == PED_BODY_PRESET_NONE
            && self.scale_q1000 == 1000
            && self.fat_q1000 == 0
            && self.muscle_q1000 == 0
            && self.muscle_def_q1000 == 0
    }

    #[inline]
    pub fn scale_f32(self) -> f32 { f32::from(self.scale_q1000.clamp(350, 3000)) / 1000.0 }
    #[inline]
    pub fn fat_f32(self) -> f32 { f32::from(self.fat_q1000.clamp(-1500, 2000)) / 1000.0 }
    #[inline]
    pub fn muscle_f32(self) -> f32 { f32::from(self.muscle_q1000.clamp(-1000, 2000)) / 1000.0 }
    #[inline]
    pub fn muscle_def_f32(self) -> f32 { f32::from(self.muscle_def_q1000.min(1500)) / 1000.0 }
}

impl Default for PedBodyParams {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum BagKind {
    PedAppearance {
        ped_model_hash: u64,
        outfit_hash: u32,
        walk_arch_hash: u32,
        items: Vec<OutfitSlotItem>,
        body: PedBodyParams,
        donor_model_hash: u64,
        donor_outfit_handle: u32,
        hair_color_primary: u32,
        appearance_flags: u8,
    },
    VehicleAppearance {
        veh_model_hash: u64,
        primary_rgb: [u8; 3],
        secondary_rgb: [u8; 3],
        pearl_rgb: [u8; 3],
        wheel_rgb: [u8; 3],
        neon_rgb: [u8; 3],
        neon_flags: u8,
        plate: [u8; 8],
        mod_kit: u32,
        mods: Vec<VehModItem>,
        custom_paint_flags: u8,
    },
    PlayerMeta {
        display_name: String,
        platform: PlatformTag,
        protag_slot: u8,
        friendly_fire: bool,
        party_role: u8,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpoonerPropEntry {
    pub model_hash: u64,
    pub pos: [f32; 3],
    pub rot_deg: [f32; 3],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicRoomInfo {
    pub room_code: RoomCode,
    pub name: String,
    pub host_name: String,
    pub player_count: u8,
    pub max_players: u8,
    pub flags: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicLobbyEntry {
    pub room_code: RoomCode,
    pub name: String,
    pub host_name: String,
    pub player_count: u16,
    pub max_players: u16,
    pub flags: u8,
    pub is_dedicated: bool,
    pub has_lua: bool,
    pub tags: String,
    pub description: String,
    pub direct_addr: String,
    pub version: String,
    pub server_id: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoJoinRequest {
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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaceStanding {
    pub rank: u8,
    pub peer_id: u32,
    pub name: String,
    pub finished: bool,
    pub elapsed_ms: u32,
    pub dist_to_finish_m: f32,
}

#[derive(Clone, Debug)]
pub struct LocalCoopFrame {
    pub ped_model: u64,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub heading_deg: f32,
    pub in_vehicle: bool,
    pub veh_model: u64,
    pub veh_pos: [f32; 3],
    pub veh_heading_deg: f32,
    pub veh_pitch_deg: f32,
    pub veh_roll_deg: f32,
    pub veh_rgb: [u8; 3],
    pub has_veh_rgb: bool,
    pub seat_idx: i8,
    pub ride_host_peer_id: u32,
    pub action_flags: u16,
    pub health_pct: u8,
    pub aim_pos: [f32; 3],
    pub weapon_hash: u32,
    pub weather_id: i32,
    pub hour: u8,
    pub minute: u8,
    pub stance: u8,
    pub veh_steer_rad: f32,
    pub veh_throttle_brake: i8,
    pub veh_flags: u16,
    pub veh_yaw_rate_deg_s: f32,
    pub protag_slot: u8,
    pub armor_pct: u8,
    pub wanted_level: u8,
    pub walk_arch_hash: u32,
    pub ragdoll_vel: [f32; 3],
    pub cutscene_active: bool,
    pub veh_ext_flags: u16,
    pub tire_burst_mask: u8,
    pub is_aiming: bool,
    pub is_shooting: bool,
    pub is_reloading: bool,
    pub is_melee: bool,
    pub aim_target: [f32; 3],
}

pub type LocalPlayerSnapshot = LocalCoopFrame;

impl Default for LocalCoopFrame {
    fn default() -> Self {
        Self {
            ped_model: 0,
            pos: [0.0; 3],
            vel: [0.0; 3],
            heading_deg: 0.0,
            in_vehicle: false,
            veh_model: 0,
            veh_pos: [0.0; 3],
            veh_heading_deg: 0.0,
            veh_pitch_deg: 0.0,
            veh_roll_deg: 0.0,
            veh_rgb: [0; 3],
            has_veh_rgb: false,
            seat_idx: -1,
            ride_host_peer_id: 0,
            action_flags: 0,
            health_pct: 100,
            aim_pos: [0.0; 3],
            weapon_hash: 0,
            weather_id: -1,
            hour: 12,
            minute: 0,
            stance: STANCE_STAND,
            veh_steer_rad: 0.0,
            veh_throttle_brake: 0,
            veh_flags: 0,
            veh_yaw_rate_deg_s: 0.0,
            protag_slot: 0,
            armor_pct: 0,
            wanted_level: 0,
            walk_arch_hash: 0,
            ragdoll_vel: [0.0; 3],
            cutscene_active: false,
            veh_ext_flags: 0,
            tire_burst_mask: 0,
            is_aiming: false,
            is_shooting: false,
            is_reloading: false,
            is_melee: false,
            aim_target: [0.0; 3],
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RemotePeerRenderState {
    pub peer_id: u32,
    pub name: String,
    pub platform: PlatformTag,
    pub ped_model: u64,
    pub interp_pos: [f32; 3],
    pub interp_heading_deg: f32,
    pub vel: [f32; 3],
    pub in_vehicle: bool,
    pub veh_model: u64,
    pub interp_veh_pos: [f32; 3],
    pub interp_veh_heading_deg: f32,
    pub interp_veh_pitch_deg: f32,
    pub interp_veh_roll_deg: f32,
    pub veh_rgb: [u8; 3],
    pub has_veh_rgb: bool,
    pub seat_idx: i8,
    pub ride_host_peer_id: u32,
    pub action_flags: u16,
    pub health_pct: u8,
    pub aim_pos: [f32; 3],
    pub weapon_hash: u32,
    pub applied_weapon_hash: u32,
    pub spawned_ped_ptr: u64,
    pub spawned_veh_ptr: u64,
    pub spawned_veh_model: u64,
    pub parked_veh_ptr: u64,
    pub parked_veh_pos: [f32; 3],
    pub stance: u8,
    pub veh_steer_rad: f32,
    pub veh_throttle_brake: i8,
    pub veh_flags: u16,
    pub door_mask: u8,
    pub veh_yaw_rate_deg_s: f32,
    pub protag_slot: u8,
    pub armor_pct: u8,
    pub wanted_level: u8,
    pub walk_arch_hash: u32,
    pub ragdoll_vel: [f32; 3],
    pub evaluated_veh_pose: Option<EvaluatedPose>,
    pub evaluated_ped_pose: Option<EvaluatedPose>,
    pub pending_ped_bag: Option<BagKind>,
    pub pending_veh_bag: Option<BagKind>,
    pub has_valid_pose: bool,
    pub is_dead: bool,
    pub veh_settled: bool,
    pub bind_to_story_partner: bool,
    pub preferred_seat: i8,
    pub veh_ext_flags: u16,
    pub tire_burst_mask: u8,
    pub is_aiming: bool,
    pub is_shooting: bool,
    pub is_reloading: bool,
    pub is_melee: bool,
    pub aim_target: [f32; 3],
    pub allow_natural_veh_boarding: bool,
    pub veh_radio_hash: Option<u32>,
    pub is_passive: bool,
    pub is_typing: bool,
    pub is_host: bool,
    pub veh_net_id: u64,
    pub ext_action_flags: u8,
    pub veh_type_icon: u8,
    pub is_designated_story_partner: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IncomingGunshotCmd {
    pub peer_id: u32,
    pub origin: [f32; 3],
    pub target: [f32; 3],
    pub weapon_hash: u32,
    pub damage: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IncomingExplosionCmd {
    pub peer_id: u32,
    pub pos: [f32; 3],
    pub explosion_tag: i32,
    pub dmg_scale: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CoopMissionObjective {
    pub mission_active: bool,
    pub mission_hash: u32,
    pub objective_pos: [f32; 3],
    pub blip_sprite: u32,
    pub blip_color: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VehDamageSnapshot {
    pub doors_broken_mask: u8,
    pub doors_open_mask: u8,
    pub windows_broken_mask: u8,
    pub lights_state_mask: u8,
    pub tire_burst_mask: u8,
    pub damage_flags: u8,
}

impl VehDamageSnapshot {
    #[inline]
    pub const fn has_any_damage(self) -> bool {
        (self.doors_broken_mask & DOOR_MASK_ALL) != 0
            || self.windows_broken_mask != 0
            || (self.lights_state_mask & VEH_LIGHT_BROKEN_MASK) != 0
            || self.tire_burst_mask != 0
            || (self.damage_flags
                & (VEH_DMG_FLAG_ON_FIRE | VEH_DMG_FLAG_WRECKED | VEH_DMG_FLAG_ENGINE_SMOKING))
                != 0
    }

    #[inline]
    pub const fn steady_state(self) -> Self {
        Self {
            doors_broken_mask: self.doors_broken_mask & DOOR_MASK_ALL,
            doors_open_mask: self.doors_open_mask & DOOR_MASK_ALL & !(self.doors_broken_mask & DOOR_MASK_ALL),
            windows_broken_mask: self.windows_broken_mask,
            lights_state_mask: self.lights_state_mask,
            tire_burst_mask: self.tire_burst_mask,
            damage_flags: self.damage_flags & !VEH_DMG_FLAG_REPAIRED,
        }
    }
}

#[inline]
pub const fn newly_set_damage_bits(already_applied: u8, incoming: u8, valid_mask: u8) -> u8 {
    (incoming & valid_mask) & !already_applied
}

#[inline]
pub const fn is_veh_repair_rising_edge(
    prev_applied: VehDamageSnapshot,
    prev_repair_latched: bool,
    incoming: VehDamageSnapshot,
) -> bool {
    let explicit_repair = (incoming.damage_flags & VEH_DMG_FLAG_REPAIRED) != 0;
    let had_damage = prev_applied.has_any_damage();
    let now_pristine = !incoming.has_any_damage();
    if explicit_repair {
        !prev_repair_latched && (had_damage || now_pristine)
    } else {
        had_damage && now_pristine
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IncomingVehDamageCmd {
    pub peer_id: u32,
    pub net_ent_id: u32,
    pub snap: VehDamageSnapshot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IncomingVehOwnershipCmd {
    pub veh_net_id: u64,
    pub owner_peer_id: u32,
    pub epoch: u32,
    pub seat_mask: u16,
    pub released: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StoryEnemyHitCmd {
    pub model_hash: u64,
    pub pos: [f32; 3],
    pub damage: f32,
    pub lethal: bool,
    pub weapon_hash: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StoryMissionVehCmd {
    pub model_hash: u64,
    pub pos: [f32; 3],
    pub heading: f32,
    pub net_tag: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PartyChaosCmd {
    pub event_id: u8,
    pub seed: u32,
    pub duration_ms: u32,
    pub interval_ms: u32,
}

#[derive(Clone, Debug, Default)]
pub struct PartySpoonerBatchCmd {
    pub clear_existing: bool,
    pub props: Vec<SpoonerPropEntry>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CoopCutsceneState {
    pub active: bool,
    pub scene_hash: u32,
    pub playback_list_hash: u32,
    pub time_ms: u32,
    pub origin: [f32; 3],
    pub yaw_deg: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CoopCutsceneCmd {
    Start {
        scene_hash: u32,
        playback_list_hash: u32,
        time_ms: u32,
        origin: [f32; 3],
        yaw_deg: f32,
    },
    SyncTime {
        scene_hash: u32,
        time_ms: u32,
    },
    Stop {
        scene_hash: u32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyncedMissionBlip {
    pub host_handle: i32,
    pub style_hash: u32,
    pub sprite_hash: u32,
    pub is_radius: bool,
    pub pos: [f32; 3],
    pub radius: f32,
    pub mods: Vec<u32>,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncedDoorEntry {
    pub door_key: u64,
    pub pos: [f32; 3],
    pub model_hash: u32,
    pub is_locked: bool,
    pub open_ratio_q8: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncedMissionObject {
    pub net_id: u16,
    pub model_hash64: u64,
    pub pos: [f32; 3],
    pub quat: [f32; 4],
    pub flags: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldSyncSeatedOccupant {
    pub ped_net_id: u32,
    pub veh_net_id: u16,
    pub seat_idx: i8,
    pub model_hash: u64,
    pub weapon_hash: u32,
    pub outfit_hash: u32,
    pub flags: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MissionLifecycleCmd {
    pub active: bool,
    pub script_hash: u32,
    pub stage: u32,
    pub mission_retry_seq: u32,
    pub host_pos: [f32; 3],
    pub partner_pos: [f32; 3],
    pub partner_veh_nid: u16,
    pub partner_seat: i8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PartnerControlCmd {
    pub kind: u8,
    pub target_peer_id: u32,
    pub pos: [f32; 3],
    pub heading: f32,
    pub veh_nid: u16,
    pub seat: i8,
    pub model_hash: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissionFeedCmd {
    pub channel: u8,
    pub seq: u32,
    pub duration_ms: u32,
    pub style_or_speaker: u32,
    pub line1: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissionFeedSnapshot {
    pub channel: u8,
    pub seq: u32,
    pub duration_ms: u32,
    pub style_or_speaker: u32,
    pub line1: String,
    pub body: String,
    pub expires_at_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InteriorPinCmd {
    pub interior_pos: [f32; 3],
    pub interior_hash: u32,
    pub pin: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenFadeCmd {
    pub fade_in: bool,
    pub duration_ms: u32,
    pub hold_faded: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScriptCamFallbackCmd {
    pub active: bool,
    pub mat_cols: [[f32; 4]; 4],
    pub fov_deg: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldEnvSyncCmd {
    pub weather_id: i32,
    pub hour: u8,
    pub minute: u8,
    pub snow_active: bool,
    pub clock_paused: bool,
    pub rain_level: f32,
}

#[derive(Clone, Debug)]
pub struct CoopTickActions {
    pub peers: Vec<RemotePeerRenderState>,
    pub despawn_entities: Vec<u64>,
    pub sync_clock: Option<(i32, i32)>,
    pub sync_weather: Option<i32>,
    pub events: Vec<CoopEvent>,
    pub world_sync_entities: Option<Vec<WorldSyncEntity>>,
    pub world_sync_clear: bool,
    pub auto_teleport_pos: Option<(String, [f32; 3])>,
    pub summon_pos: Option<(String, [f32; 3])>,
    pub story_enemy_hits: Vec<StoryEnemyHitCmd>,
    pub story_mission_vehicles: Vec<StoryMissionVehCmd>,
    pub party_chaos_events: Vec<PartyChaosCmd>,
    pub party_spooner_batches: Vec<PartySpoonerBatchCmd>,
    pub sync_wanted_level: Option<u8>,
    pub cutscene_paused: bool,
    pub toasts: Vec<(String, String)>,
    pub world_npc_damage: Vec<WorldNpcDamageCmd>,
    pub world_npc_combat_states: Vec<WorldNpcCombatStateCmd>,
    pub tick_dt_s: f32,
    pub cutscene_cmd: Option<CoopCutsceneCmd>,
    pub synced_radio_station: Option<u32>,
    pub incoming_gunshots: Vec<IncomingGunshotCmd>,
    pub incoming_explosions: Vec<IncomingExplosionCmd>,
    pub host_mission_objective: Option<CoopMissionObjective>,
    pub incoming_veh_damage: Vec<IncomingVehDamageCmd>,
    pub incoming_veh_ownership: Vec<IncomingVehOwnershipCmd>,
    pub host_migrated_to: Option<(u32, String)>,
    pub mission_veh_claims: Vec<(u32, u32, i8)>,
    pub world_veh_damage_from_guest: Vec<(u32, f32, u8)>,
    pub cutscene_skip_triggered: bool,
    pub chaos_stop: bool,
    pub mission_retry_flush: bool,
    pub mission_lifecycle: Option<MissionLifecycleCmd>,
    pub partner_control: Vec<PartnerControlCmd>,
    pub mission_feeds: Vec<MissionFeedCmd>,
    pub mission_blips: Option<Vec<SyncedMissionBlip>>,
    pub door_sync: Option<Vec<SyncedDoorEntry>>,
    pub interior_pins: Vec<InteriorPinCmd>,
    pub mission_objects: Option<Vec<SyncedMissionObject>>,
    pub screen_fades: Vec<ScreenFadeCmd>,
    pub script_cam_fallback: Option<ScriptCamFallbackCmd>,
    pub world_env_sync: Option<WorldEnvSyncCmd>,
    pub seated_mission_occupants: Option<Vec<WorldSyncSeatedOccupant>>,
}

pub type CoopFrameActions = CoopTickActions;

impl Default for CoopTickActions {
    fn default() -> Self {
        Self {
            peers: Vec::new(),
            despawn_entities: Vec::new(),
            sync_clock: None,
            sync_weather: None,
            events: Vec::new(),
            world_sync_entities: None,
            world_sync_clear: false,
            auto_teleport_pos: None,
            summon_pos: None,
            story_enemy_hits: Vec::new(),
            story_mission_vehicles: Vec::new(),
            party_chaos_events: Vec::new(),
            party_spooner_batches: Vec::new(),
            sync_wanted_level: None,
            cutscene_paused: false,
            toasts: Vec::new(),
            world_npc_damage: Vec::new(),
            world_npc_combat_states: Vec::new(),
            tick_dt_s: 1.0 / 60.0,
            cutscene_cmd: None,
            synced_radio_station: None,
            incoming_gunshots: Vec::new(),
            incoming_explosions: Vec::new(),
            host_mission_objective: None,
            incoming_veh_damage: Vec::new(),
            incoming_veh_ownership: Vec::new(),
            host_migrated_to: None,
            mission_veh_claims: Vec::new(),
            world_veh_damage_from_guest: Vec::new(),
            cutscene_skip_triggered: false,
            chaos_stop: false,
            mission_retry_flush: false,
            mission_lifecycle: None,
            partner_control: Vec::new(),
            mission_feeds: Vec::new(),
            mission_blips: None,
            door_sync: None,
            interior_pins: Vec::new(),
            mission_objects: None,
            screen_fades: Vec::new(),
            script_cam_fallback: None,
            world_env_sync: None,
            seated_mission_occupants: None,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CoopFeedKind {
    #[default]
    PvpKill = 0,
    NonPvpDeath = 1,
    PoliceKill = 2,
    Suicide = 3,
    ExplosionDeath = 4,
    PeerJoined = 5,
    PeerLeft = 6,
    PeerKicked = 7,
    HostMigrated = 8,
}

#[derive(Clone, Debug, Default)]
pub struct CoopNametag {
    pub label: String,
    pub screen_x: f32,
    pub screen_y: f32,
    pub distance_m: f32,
    pub in_vehicle: bool,
    pub seat_idx: i8,
    pub health_pct: u8,
    pub peer_id: u32,
    pub is_host: bool,
    pub wanted_level: u8,
    pub is_typing: bool,
    pub is_passive: bool,
    pub is_dead: bool,
    pub armor_pct: u8,
    pub veh_type_icon: u8,
    pub is_story_partner: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompassMarkerKind {
    Peer,
    PeerItCrown,
    StoryObjective,
    RaceFinish,
}

#[derive(Clone, Debug)]
pub struct CoopCompassMarker {
    pub kind: CompassMarkerKind,
    pub label: String,
    pub on_screen: bool,
    pub screen_x: f32,
    pub screen_y: f32,
    pub arrow_angle_rad: f32,
    pub distance_m: f32,
}

#[derive(Clone, Debug, Default)]
pub struct CoopChatMessage {
    pub sender: String,
    pub text: String,
    pub alpha: f32,
}

#[derive(Clone, Debug, Default)]
pub struct CoopSessionBarSnapshot {
    pub mode: u8,
    pub room_code: String,
    pub lobby_name: String,
    pub player_count: usize,
    pub max_players: u8,
    pub rtt_ms: Option<u32>,
    pub jitter_ms: Option<u32>,
    pub friendly_fire: bool,
    pub fair_play_no_godmode: bool,
    pub is_public: bool,
    pub embedded_relay_port: Option<u16>,
    pub passive_mode: bool,
    pub shared_wanted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CoopKillfeedEntry {
    pub killer_name: String,
    pub victim_name: String,
    pub weapon: String,
    pub weapon_hash: u32,
    pub headshot: bool,
    pub pvp: bool,
    pub alpha: f32,
    pub killer_peer_id: u32,
    pub victim_peer_id: u32,
    pub feed_kind: CoopFeedKind,
    pub message: String,
}

#[derive(Clone, Debug, Default)]
pub struct CoopMinimapBlip {
    pub peer_id: u32,
    pub name: String,
    pub rel_x: f32,
    pub rel_y: f32,
    pub distance_m: f32,
    pub in_vehicle: bool,
    pub is_host: bool,
    pub is_it: bool,
    pub is_dead: bool,
    pub rel_z: f32,
    pub heading_rel_deg: f32,
    pub wanted_level: u8,
    pub is_shooting: bool,
    pub is_passive: bool,
    pub veh_type_icon: u8,
    pub is_story_partner: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CoopScoreboardRow {
    pub peer_id: u32,
    pub name: String,
    pub platform: PlatformTag,
    pub is_local: bool,
    pub is_host: bool,
    pub rtt_ms: u16,
    pub kills: u32,
    pub deaths: u32,
    pub health_pct: u8,
    pub in_vehicle: bool,
    pub seat_idx: i8,
    pub wanted_level: u8,
    pub is_typing: bool,
    pub is_passive: bool,
    pub is_dead: bool,
}

#[derive(Clone, Debug, Default)]
pub struct StoryCoopSnapshot {
    pub enabled: bool,
    pub mission_hash: u32,
    pub active: bool,
    pub stage: u16,
    pub cutscene_active: bool,
    pub local_cutscene_active: bool,
    pub wanted_level: u8,
    pub anchor_pos: [f32; 3],
    pub objective_pos: [f32; 3],
    pub has_objective: bool,
    pub partner_protag_slot: u8,
    pub skip_votes_yes: u8,
    pub skip_votes_needed: u8,
    pub auto_match_partner: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CoopPartyHudSnapshot {
    pub room_code: String,
    pub race_phase: u8,
    pub race_banner: Option<String>,
    pub race_standings: Vec<RaceStanding>,
    pub tag_active: bool,
    pub tag_it_name: String,
    pub tag_local_is_it: bool,
    pub tag_rem_secs: u32,
    pub story_active: bool,
    pub story_mission_hash: u32,
    pub story_cutscene_active: bool,
    pub story_has_objective: bool,
    pub chaos_together_active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanHostInfo {
    pub peer_id: u32,
    pub host_name: String,
    pub addr: String,
    pub ipv6_addr: String,
    pub port: u16,
    pub peer_count: u8,
}

#[derive(Clone, Debug, Default)]
pub struct ConnectedPeerInfo {
    pub peer_id: u32,
    pub name: String,
    pub platform: PlatformTag,
    pub in_vehicle: bool,
    pub seat_idx: i8,
    pub pos: [f32; 3],
    pub spawned_veh_ptr: u64,
    pub health_pct: u8,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CoopSessionMode {
    #[default]
    SharedWorld = 0,
    EmptyWorld = 1,
    StoryCoop = 2,
}

impl CoopSessionMode {
    #[inline(always)]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    #[inline(always)]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::EmptyWorld,
            2 => Self::StoryCoop,
            _ => Self::SharedWorld,
        }
    }

    #[inline(always)]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SharedWorld => "1:1 Shared World",
            Self::EmptyWorld => "Empty World",
            Self::StoryCoop => "Story Co-Op",
        }
    }

    #[inline(always)]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::SharedWorld => "shared",
            Self::EmptyWorld => "empty",
            Self::StoryCoop => "story",
        }
    }

    #[inline(always)]
    pub const fn next(self) -> Self {
        match self {
            Self::SharedWorld => Self::EmptyWorld,
            Self::EmptyWorld => Self::StoryCoop,
            Self::StoryCoop => Self::SharedWorld,
        }
    }

    #[inline(always)]
    pub const fn prev(self) -> Self {
        match self {
            Self::SharedWorld => Self::StoryCoop,
            Self::EmptyWorld => Self::SharedWorld,
            Self::StoryCoop => Self::EmptyWorld,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CoopHudSnapshot {
    pub active: bool,
    pub mode: u8,
    pub room_code: String,
    pub lobby_name: String,
    pub player_count: usize,
    pub max_players: u8,
    pub rtt_ms: Option<u32>,
    pub jitter_ms: Option<u32>,
    pub transport_tier_badge: String,
    pub session_pill_line: String,
    pub friendly_fire: bool,
    pub fair_play_no_godmode: bool,
    pub is_public: bool,
    pub embedded_relay_port: Option<u16>,
    pub nametags: Vec<CoopNametag>,
    pub minimap_blips: Vec<CoopMinimapBlip>,
    pub compass_markers: Vec<CoopCompassMarker>,
    pub chat_messages: Vec<CoopChatMessage>,
    pub killfeed: Vec<CoopKillfeedEntry>,
    pub party_hud: CoopPartyHudSnapshot,
    pub passive_mode: bool,
    pub shared_wanted: bool,
    pub local_typing: bool,
    pub scoreboard: Vec<CoopScoreboardRow>,
    pub recent_chat_history: Vec<CoopChatMessage>,
    pub banner_text: Option<String>,
    pub story_coop_mode: bool,
    pub story_coop_max_players: u8,
    pub designated_partner_peer_id: u32,
    pub mission_objective_feed: Option<MissionFeedSnapshot>,
    pub mission_subtitle_feed: Option<MissionFeedSnapshot>,
}

#[derive(Clone, Debug, Default)]
pub struct CoopStatus {
    pub mode: u8,
    pub local_peer_id: u32,
    pub bind_display: String,
    pub lan_ipv4_display: String,
    pub ipv6_display: String,
    pub remote_addr: String,
    pub remote_port: u16,
    pub room_code: String,
    pub relay_addr: String,
    pub embedded_relay_active: bool,
    pub peer_count: usize,
    pub rtt_ms: Option<u32>,
    pub jitter_ms: Option<u32>,
    pub packet_loss_pct: f32,
    pub tx_packets: u64,
    pub rx_packets: u64,
    pub loopback_active: bool,
    pub show_nametags: bool,
    pub show_compass: bool,
    pub show_chat: bool,
    pub sync_world: bool,
    pub empty_world: bool,
    pub proximity_traffic_sync: bool,
    pub world_sync_active: bool,
    pub riding_peer_id: u32,
    pub friendly_fire: bool,
    pub auto_tp_host: bool,
    pub story_sync: bool,
    pub race_phase: u8,
    pub tag_active: bool,
    pub chaos_together_active: bool,
    pub lobby_public: bool,
    pub lobby_name: String,
    pub lobby_max_players: u8,
    pub fair_play_no_godmode: bool,
    pub show_session_bar: bool,
    pub show_minimap_blips: bool,
    pub show_killfeed: bool,
    pub embedded_relay_port: Option<u16>,
    pub adaptive_interp_delay_ms: u32,
    pub last_error: Option<String>,
    pub peers_out_of_bubble: usize,
    pub nearest_peer_dist_m: Option<f32>,
    pub transport_tier_badge: String,
    pub upnp_mapped_addr: Option<String>,
    pub global_ipv6_addr: Option<String>,
    pub public_stun_addr: Option<String>,
    pub session_mode: CoopSessionMode,
    pub passive_mode: bool,
    pub shared_wanted: bool,
    pub local_typing: bool,
}

// ---------------------------------------------------------------------------
// Zero-Cost Inline No-Op Runtime API
// ---------------------------------------------------------------------------

const DISABLED_ERR: &str = "Online Co-Op is disabled in KARMA DX12 Trainer-Only build.";

#[inline(always)]
pub fn apply_config(_cfg: &super::config::KARMAConfig) {}
#[inline(always)]
pub fn effective_npc_sync_cap() -> usize { 0 }
#[inline(always)]
pub fn effective_veh_sync_cap() -> usize { 0 }
#[inline(always)]
pub fn last_connection_error() -> Option<String> { None }
#[inline(always)]
pub fn public_rooms_status() -> String { String::new() }
#[inline(always)]
pub fn is_fetching_public_rooms() -> bool { false }
#[inline(always)]
pub fn is_active() -> bool { false }
#[inline(always)]
pub fn should_draw_nametags() -> bool { false }
#[inline(always)]
pub fn should_draw_compass() -> bool { false }
#[inline(always)]
pub fn should_draw_party_hud() -> bool { false }
#[inline(always)]
pub fn has_active_chat() -> bool { false }
#[inline(always)]
pub fn should_draw_session_bar() -> bool { false }
#[inline(always)]
pub fn should_draw_minimap_blips() -> bool { false }
#[inline(always)]
pub fn should_draw_killfeed() -> bool { false }
#[inline(always)]
pub fn should_draw_any_hud() -> bool { false }
#[inline(always)]
pub fn active_chat_messages() -> Vec<CoopChatMessage> { Vec::new() }
#[inline(always)]
pub fn nametags_need_redraw() -> bool { false }
#[inline(always)]
pub fn set_show_nametags(_on: bool) {}
#[inline(always)]
pub fn set_show_compass(_on: bool) {}
#[inline(always)]
pub fn set_show_chat(_on: bool) {}
#[inline(always)]
pub fn set_show_session_bar(_on: bool) {}
#[inline(always)]
pub fn set_show_minimap_blips(_on: bool) {}
#[inline(always)]
pub fn set_show_killfeed(_on: bool) {}
#[inline(always)]
pub fn set_sync_world(_on: bool) {}
#[inline(always)]
pub fn coop_world_policy_status() -> (bool, bool, bool) { (false, false, false) }
#[inline(always)]
pub fn effective_sync_world() -> bool { false }
#[inline(always)]
pub fn effective_empty_world() -> bool { false }
#[inline(always)]
pub fn sync_world_enabled() -> bool { false }
#[inline(always)]
pub fn story_wanted_sync_enabled() -> bool { false }
#[inline(always)]
pub fn set_story_wanted_sync(_on: bool) {}
#[inline(always)]
pub fn set_empty_world(_on: bool) {}
#[inline(always)]
pub fn set_proximity_traffic_sync(_on: bool) {}
#[inline(always)]
pub fn proximity_traffic_sync_enabled() -> bool { false }
#[inline(always)]
pub fn current_mode() -> u8 { COOP_MODE_OFF }
#[inline(always)]
pub fn is_world_sync_active() -> bool { false }
#[inline(always)]
pub const fn should_suppress_coop_ambient_world(
    _active: bool,
    _mode: u8,
    _empty_world: bool,
    _prox_sync: bool,
    _world_sync_active: bool,
) -> bool {
    false
}
#[inline(always)]
pub fn has_pending_despawns() -> bool { false }
#[inline(always)]
pub fn drain_pending_despawns() -> Vec<u64> { Vec::new() }
#[inline(always)]
pub fn drain_async_toasts() -> Vec<(String, String)> { Vec::new() }
#[inline(always)]
pub fn set_friendly_fire(_on: bool) {}
#[inline(always)]
pub fn friendly_fire_enabled() -> bool { false }
#[inline(always)]
pub fn effective_friendly_fire() -> bool { false }
#[inline(always)]
pub fn set_fair_play_no_godmode(_on: bool) {}
#[inline(always)]
pub fn local_fair_play_no_godmode() -> bool { false }
#[inline(always)]
pub fn is_fair_play_no_godmode() -> bool { false }
#[inline(always)]
pub fn set_lobby_public(_on: bool) {}
#[inline(always)]
pub fn is_lobby_public() -> bool { false }
#[inline(always)]
pub fn set_lobby_name(_name: &str) {}
#[inline(always)]
pub fn lobby_name() -> String { String::new() }
#[inline(always)]
pub fn set_room_password(_secret: &str) {}
#[inline(always)]
pub fn has_room_password() -> bool { false }
#[inline(always)]
pub fn room_password_is_set() -> bool { false }
#[inline(always)]
pub fn room_password_static_code() -> Option<RoomCode> { None }
#[inline(always)]
pub fn room_password_masked_tag() -> String { "Off".to_owned() }
#[inline(always)]
pub fn accept_summons_enabled() -> bool { true }
#[inline(always)]
pub fn set_accept_summons(_on: bool) {}
#[inline(always)]
pub fn take_unauthorized_join_code() -> Option<String> { None }
#[inline(always)]
pub fn record_remote_explosion_guard(_pos: [f32; 3], _tag: i32) {}
#[inline(always)]
pub fn extract_strict_clipboard_join_hint(_raw: &str) -> Option<String> { None }
#[inline(always)]
pub fn set_lobby_max_players(_max: u8) {}
#[inline(always)]
pub fn lobby_max_players() -> u8 { 8 }
#[inline(always)]
pub fn set_relay_addr(_addr: &str) {}
#[inline(always)]
pub fn cycle_relay_region(_delta: i32) -> RelayRegion { RelayRegion::Auto }
#[inline(always)]
pub fn relay_region_display() -> String { "Disabled".to_owned() }
#[inline(always)]
pub fn transport_summary() -> CoopTransportSummary { CoopTransportSummary::default() }
#[inline(always)]
pub fn probe_regions_async() -> bool { false }
#[inline(always)]
pub fn start_embedded_relay(_port: u16) -> Result<u16, String> { Err(DISABLED_ERR.to_owned()) }
#[inline(always)]
pub fn stop_embedded_relay() {}
#[inline(always)]
pub fn embedded_relay_port() -> Option<u16> { None }
#[inline(always)]
pub fn request_public_rooms_async(_relay_addr: Option<String>) -> bool { false }
#[inline(always)]
pub fn public_rooms_snapshot() -> Vec<PublicLobbyEntry> { Vec::new() }
#[inline(always)]
pub fn join_dedicated_server(
    _server_addr: &str,
    _player_name: &str,
    _password: &str,
    _player_uid: &str,
) -> Result<String, String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn start_join_dedicated_async(
    _server_addr: String,
    _player_name: String,
    _password: String,
    _player_uid: String,
) -> bool {
    false
}
#[inline(always)]
pub fn parse_auto_join_json(_raw: &str) -> Result<AutoJoinRequest, String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn consume_auto_join_file(_path: &Path) -> Result<Option<AutoJoinRequest>, String> {
    Ok(None)
}
#[inline(always)]
pub fn probe_pending_auto_join(_stuff_dir: &Path) {}
#[inline(always)]
pub fn poll_live_auto_join_file() -> bool { false }
#[inline(always)]
pub fn has_pending_auto_join() -> bool { false }
#[inline(always)]
pub fn consume_pending_auto_join_once() -> bool { false }
#[inline(always)]
pub fn try_consume_auto_join_default_async() -> bool { false }
#[inline(always)]
pub fn active_auto_join_character_model_hash() -> u64 { 0 }
#[inline(always)]
pub fn active_auto_join_player_uid() -> String { String::new() }
#[inline(always)]
pub fn server_rpc_rx_count() -> u64 { 0 }
#[inline(always)]
pub fn kick_or_ban_peer(_target_peer_id: u32, _ban: bool) -> bool { false }
#[inline(always)]
pub fn broadcast_kill_notice(
    _killer_peer_id: u32,
    _victim_peer_id: u32,
    _weapon_hash: u32,
    _weapon_label: &str,
    _headshot: bool,
    _pvp: bool,
    _killer_name: &str,
    _victim_name: &str,
) -> bool {
    false
}
#[inline(always)]
pub fn session_bar_snapshot() -> Option<CoopSessionBarSnapshot> { None }
#[inline(always)]
pub fn active_killfeed() -> Vec<CoopKillfeedEntry> { Vec::new() }
#[inline(always)]
pub fn update_local_minimap_basis(_pos: [f32; 3], _heading_deg: f32) {}
#[inline(always)]
pub fn minimap_blips_snapshot() -> Vec<CoopMinimapBlip> { Vec::new() }
#[inline(always)]
pub fn scoreboard_snapshot() -> Vec<CoopScoreboardRow> { Vec::new() }
#[inline(always)]
pub fn report_local_cutscene(_state: Option<CoopCutsceneState>) {}
#[inline(always)]
pub fn set_auto_tp_host(_on: bool) {}
#[inline(always)]
pub fn set_story_sync(_on: bool) {}
#[inline(always)]
pub fn story_sync_enabled() -> bool { false }
#[inline(always)]
pub fn set_auto_match_partner(_on: bool) {}
#[inline(always)]
pub fn auto_match_partner_enabled() -> bool { false }
#[inline(always)]
pub fn is_cutscene_paused() -> bool { false }
#[inline(always)]
pub fn local_peer_id() -> u32 { 0 }
#[inline(always)]
pub fn ride_along_peer_id() -> u32 { 0 }
#[inline(always)]
pub fn set_ride_along_peer(_peer_id: u32) {}
pub const PASSENGER_JITTER_GRACE_MS: u64 = 400;
pub const PED_MODEL_STREAM_GRACE_TICKS: u64 = 45;
#[inline(always)]
pub fn sync_natural_passenger_state(
    _local_veh_ptr: u64,
    _local_seat_idx: i32,
    _peer_veh_ptrs: &[(u32, u64)],
) -> Option<(u32, i32)> {
    None
}
#[inline(always)]
pub fn sync_natural_passenger_state_with_grace(
    _local_veh_ptr: u64,
    _local_seat_idx: i32,
    _peer_veh_ptrs: &[(u32, u64)],
    _now_ms: u64,
    _exit_requested: bool,
) -> Option<(u32, i32)> {
    None
}
#[inline(always)]
pub fn notify_local_wardrobe_changed() {}
#[inline(always)]
pub fn report_local_veh_occupied_seats(_seat_mask: u16) {}
#[inline(always)]
pub fn resolve_conflict_free_passenger_seat(
    requested_seat: i8,
    occupied_mask: u16,
    max_seats: u8,
) -> i8 {
    let cap = max_seats.clamp(2, 16) as i8;
    if requested_seat >= 1 && requested_seat < cap {
        let bit = 1u16 << (requested_seat as u32);
        if (occupied_mask & bit) == 0 {
            return requested_seat;
        }
    }
    for s in 1..cap {
        let bit = 1u16 << (s as u32);
        if (occupied_mask & bit) == 0 {
            return s;
        }
    }
    requested_seat.clamp(1, cap - 1)
}
#[inline(always)]
pub fn report_local_veh_radio(_station_hash: u32) {}
#[inline(always)]
pub fn find_nearest_boardable_peer_vehicle(
    _local_pos: [f32; 3],
    _max_dist_m: f32,
) -> Option<(u32, u64, i32)> {
    None
}
#[inline(always)]
pub fn find_nearest_boardable_peer_vehicle_avoiding(
    _local_pos: [f32; 3],
    _max_dist_m: f32,
    _extra_occupied_mask: u16,
) -> Option<(u32, u64, i32)> {
    None
}
#[inline(always)]
pub fn story_state() -> StoryCoopSnapshot { StoryCoopSnapshot::default() }
#[inline(always)]
pub fn party_hud_snapshot() -> CoopPartyHudSnapshot { CoopPartyHudSnapshot::default() }
#[inline(always)]
pub fn connected_peers() -> Vec<ConnectedPeerInfo> { Vec::new() }
#[inline(always)]
pub fn status() -> CoopStatus { CoopStatus::default() }
#[inline(always)]
pub fn send_chat(_text: &str) -> bool { false }
#[inline(always)]
pub fn send_quick_chat(_text: &str) -> bool { false }
#[inline(always)]
pub fn send_weapon_shot(_start: [f32; 3], _end: [f32; 3], _weapon_hash: u32) -> bool { false }
#[inline(always)]
pub fn send_teleport_invite(_pos: [f32; 3]) -> bool { false }
#[inline(always)]
pub fn send_summon_all(_pos: [f32; 3]) -> bool { false }
#[inline(always)]
pub fn send_damage_hit(
    _target_peer_id: u32,
    _damage: f32,
    _weapon_hash: u32,
    _bone_tag: u16,
    _lethal: bool,
) -> bool {
    false
}
#[inline(always)]
pub fn submit_local_ped_bag(
    _ped_model_hash: u64,
    _outfit_hash: u32,
    _walk_arch_hash: u32,
    _items: Vec<OutfitSlotItem>,
) -> bool {
    false
}
#[inline(always)]
pub fn submit_local_ped_bag_with_body(
    _ped_model_hash: u64,
    _outfit_hash: u32,
    _walk_arch_hash: u32,
    _items: Vec<OutfitSlotItem>,
    _body: PedBodyParams,
) -> bool {
    false
}
#[inline(always)]
pub fn submit_local_ped_bag_full(
    _ped_model_hash: u64,
    _outfit_hash: u32,
    _walk_arch_hash: u32,
    _items: Vec<OutfitSlotItem>,
    _body: PedBodyParams,
    _donor_model_hash: u64,
    _donor_outfit_handle: u32,
    _hair_color_primary: u32,
) -> bool {
    false
}
#[inline(always)]
pub fn submit_local_veh_bag(
    _veh_model_hash: u64,
    _primary_rgb: [u8; 3],
    _secondary_rgb: [u8; 3],
    _pearl_rgb: [u8; 3],
    _wheel_rgb: [u8; 3],
    _neon_rgb: [u8; 3],
    _neon_flags: u8,
    _plate: [u8; 8],
    _mod_kit: u32,
    _mods: Vec<VehModItem>,
) -> bool {
    false
}
#[inline(always)]
pub fn submit_local_veh_bag_with_paint_flags(
    _veh_model_hash: u64,
    _primary_rgb: [u8; 3],
    _secondary_rgb: [u8; 3],
    _pearl_rgb: [u8; 3],
    _wheel_rgb: [u8; 3],
    _neon_rgb: [u8; 3],
    _neon_flags: u8,
    _plate: [u8; 8],
    _mod_kit: u32,
    _mods: Vec<VehModItem>,
    _custom_paint_flags: u8,
) -> bool {
    false
}
#[inline(always)]
pub fn submit_local_meta_bag(_protag_slot: u8) -> bool { false }
#[inline(always)]
pub fn submit_host_story_state(
    _mission_hash: u32,
    _active: bool,
    _stage: u16,
    _cutscene_active: bool,
    _wanted_level: u8,
    _anchor_pos: [f32; 3],
    _objective_pos: [f32; 3],
    _has_objective: bool,
    _partner_protag_slot: u8,
) -> bool {
    false
}
#[inline(always)]
pub fn send_cutscene_skip_vote() -> bool { false }
#[inline(always)]
pub fn send_story_enemy_hit(
    _model_hash: u64,
    _pos: [f32; 3],
    _damage: f32,
    _lethal: bool,
    _weapon_hash: u32,
) -> bool {
    false
}
#[inline(always)]
pub fn send_story_mission_vehicle(
    _model_hash: u64,
    _pos: [f32; 3],
    _heading: f32,
    _net_tag: u32,
) -> bool {
    false
}
#[inline(always)]
pub fn broadcast_chaos_event(
    _event_id: u8,
    _seed: u32,
    _duration_ms: u32,
    _interval_ms: u32,
) -> bool {
    false
}
#[inline(always)]
pub fn set_chaos_together_active(_on: bool) {}
#[inline(always)]
pub fn start_street_race(_start_pos: [f32; 3], _finish_pos: [f32; 3]) -> bool { false }
#[inline(always)]
pub fn stop_street_race() -> bool { false }
#[inline(always)]
pub fn start_infected_tag(_duration_secs: u32, _mode_flags: u32) -> bool { false }
#[inline(always)]
pub fn stop_infected_tag() -> bool { false }
#[inline(always)]
pub fn broadcast_spooner_props(_clear_existing: bool, _props: &[SpoonerPropEntry]) -> usize { 0 }
#[inline(always)]
pub fn last_teleport_invite() -> Option<(String, [f32; 3])> { None }
#[inline(always)]
pub fn proximity_world_sync_midpoint(_local_pos: [f32; 3]) -> Option<[f32; 3]> { None }
#[inline(always)]
pub fn submit_host_world_sync(
    _local_pos: [f32; 3],
    _vehs: &[WorldSyncEntity],
    _peds: &[WorldSyncEntity],
) -> bool {
    false
}
#[inline(always)]
pub fn submit_host_world_sync_prioritized(
    _local_pos: [f32; 3],
    _vehs: &[WorldSyncEntity],
    _ped_candidates: &[WorldSyncPedCandidate],
) -> bool {
    false
}
#[inline(always)]
pub fn submit_local_veh_damage(_veh_ptr: u64, _snap: VehDamageSnapshot) -> bool {
    false
}
#[inline(always)]
pub fn submit_host_world_veh_damage(
    _local_pos: [f32; 3],
    _entries: &[(u32, VehDamageSnapshot)],
) -> usize {
    0
}
#[inline(always)]
pub fn send_world_npc_damage(
    _net_ent_id: u32,
    _damage: f32,
    _weapon_hash: u32,
    _lethal: bool,
) -> bool {
    false
}
#[inline(always)]
pub fn score_world_sync_ped_priority(
    _dist_m: f32,
    _flags: u8,
    _weapon_hash: u32,
    _health_pct: u8,
) -> i32 {
    0
}
#[inline(always)]
pub fn select_prioritized_world_sync_peds(
    _candidates: &[WorldSyncPedCandidate],
    _cap: usize,
) -> Vec<WorldSyncPedCandidate> {
    Vec::new()
}
#[inline(always)]
pub fn recent_custom_relays() -> Vec<String> { Vec::new() }
#[inline(always)]
pub fn push_recent_custom_relay(_addr: &str) {}
#[inline(always)]
pub fn set_recent_custom_relays(_relays: &[String]) {}
#[inline(always)]
pub fn clear_recent_custom_relays() {}
#[inline(always)]
pub fn select_recent_custom_relay(_idx: usize) -> Option<String> { None }
#[inline(always)]
pub fn format_peer_distance(dist_m: f32) -> String {
    if !dist_m.is_finite() || dist_m < 0.0 {
        "0 m".to_owned()
    } else if dist_m >= 1000.0 {
        format!("{:.1} km", dist_m / 1000.0)
    } else {
        format!("{} m", dist_m.round() as u32)
    }
}
#[inline(always)]
pub fn peers_out_of_bubble_summary() -> Option<String> { None }
#[inline(always)]
pub fn parse_coop_clipboard(_raw: &str) -> (Option<String>, Option<String>) { (None, None) }
#[inline(always)]
pub fn poll_lan_hosts() -> Vec<LanHostInfo> { Vec::new() }
#[inline(always)]
pub fn stop_lan_discovery() {}
#[inline(always)]
pub fn copy_text_to_clipboard(_text: &str) -> bool { false }
#[inline(always)]
pub fn read_clipboard_text() -> Option<String> { None }
#[inline(always)]
pub fn write_invite_file(_stuff_dir: &Path, _lan_v4: &str, _ipv6: &str) -> Option<PathBuf> { None }
#[inline(always)]
pub fn create_room(_relay_addr: &str, _player_name: &str) -> Result<String, String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn start_local_relay_and_create_room(_player_name: &str) -> Result<(String, String), String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn join_room_by_code(
    _relay_addr: &str,
    _code_input: &str,
    _player_name: &str,
) -> Result<String, String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn join_room_by_password(
    _relay_addr: &str,
    _password: &str,
    _explicit_code: Option<&str>,
    _player_name: &str,
) -> Result<String, String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn parse_coop_join_input(_raw: &str) -> (Option<String>, Option<String>, Option<String>) {
    (None, None, None)
}
#[inline(always)]
pub fn host_lobby(_port: u16, _player_name: &str) -> Result<String, String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn join_lobby(_peer_addr: &str, _player_name: &str) -> Result<String, String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn leave_lobby() -> Vec<u64> { Vec::new() }
#[inline(always)]
pub fn shutdown() {}
#[inline(always)]
pub fn start_loopback_test_peer(
    _anchor_pos: [f32; 3],
    _default_ped_hash: u64,
) -> Result<String, String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn start_loopback_test_peer_ex(
    _anchor_pos: [f32; 3],
    _default_ped_hash: u64,
    _default_veh_hash: u64,
) -> Result<String, String> {
    Err(DISABLED_ERR.to_owned())
}
#[cfg(any(test, feature = "live-verify"))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopbackNetImpairment {
    pub base_latency_ms: u32,
    pub jitter_ms: u32,
    pub loss_pct: f32,
    pub seed: u64,
}

#[cfg(any(test, feature = "live-verify"))]
impl LoopbackNetImpairment {
    pub const REALISTIC_WAN: Self = Self {
        base_latency_ms: 90,
        jitter_ms: 20,
        loss_pct: 2.0,
        seed: 0x0401_5EED_C0DE_1234,
    };
    pub const NONE: Self = Self {
        base_latency_ms: 0,
        jitter_ms: 0,
        loss_pct: 0.0,
        seed: 0,
    };

    #[inline(always)]
    pub fn is_active(self) -> bool {
        false
    }
}

#[cfg(any(test, feature = "live-verify"))]
#[inline(always)]
pub fn set_loopback_net_impairment(_cfg: Option<LoopbackNetImpairment>) {}
#[cfg(any(test, feature = "live-verify"))]
#[inline(always)]
pub fn loopback_net_impairment() -> Option<LoopbackNetImpairment> {
    None
}
#[cfg(any(test, feature = "live-verify"))]
#[inline(always)]
pub fn start_loopback_test_peer_impaired(
    _anchor_pos: [f32; 3],
    _default_ped_hash: u64,
    _default_veh_hash: u64,
    _impairment: LoopbackNetImpairment,
) -> Result<String, String> {
    Err(DISABLED_ERR.to_owned())
}
#[inline(always)]
pub fn stop_loopback_test_peer() {}
#[inline(always)]
pub fn first_peer_pos() -> Option<(String, [f32; 3])> { None }
#[inline(always)]
pub fn clear_peer_entity_ptrs_for_streaming(_peer_id: u32) {}
#[inline(always)]
pub fn clear_peer_parked_veh_ptr(_peer_id: u32) {}
#[inline(always)]
pub const fn door_mask_from_veh_flags(veh_flags: u16) -> u8 {
    (((veh_flags & VEH_FLAG_DOORS_OPEN_MASK) >> 8) as u8) & DOOR_MASK_ALL
}
#[inline(always)]
pub const fn apply_door_mask_to_veh_flags(veh_flags: u16, door_mask: u8) -> u16 {
    (veh_flags & !VEH_FLAG_DOORS_OPEN_MASK) | (((door_mask & DOOR_MASK_ALL) as u16) << 8)
}
#[inline(always)]
pub const fn pack_veh_flags_with_door_mask(veh_flags: u16, door_mask: u8) -> u16 {
    apply_door_mask_to_veh_flags(veh_flags, door_mask)
}
#[inline(always)]
pub const fn extract_veh_door_mask(veh_flags: u16) -> u8 {
    door_mask_from_veh_flags(veh_flags)
}
#[inline(always)]
pub fn set_local_veh_door_mask(_door_mask: Option<u8>) {}
#[inline(always)]
pub fn local_veh_door_mask_override() -> Option<u8> { None }
#[inline(always)]
pub fn should_spawn_peer_in_bubble(peer_dist_m: f32, currently_spawned: bool) -> bool {
    if !peer_dist_m.is_finite() || peer_dist_m < 0.0 {
        return false;
    }
    if currently_spawned {
        peer_dist_m <= PEER_DESPAWN_BUBBLE_RADIUS_M
    } else {
        peer_dist_m <= PEER_SPAWN_BUBBLE_RADIUS_M
    }
}
#[inline(always)]
pub fn resolve_guaranteed_ped_model(
    requested_model: u64,
    requested_loaded: bool,
    fallback_candidates: &[u64],
) -> Option<(u64, bool)> {
    if requested_model != 0 && requested_loaded {
        return Some((requested_model, false));
    }
    let fb = fallback_candidates.iter().copied().find(|&h| h != 0)?;
    Some((fb, requested_model != 0 && fb != requested_model))
}
#[inline(always)]
pub fn resolve_guaranteed_ped_model_with_grace(
    requested_model: u64,
    requested_loaded: bool,
    wait_ticks: u64,
    fallback_candidates: &[u64],
) -> Option<(u64, bool)> {
    if requested_model != 0 && requested_loaded {
        return Some((requested_model, false));
    }
    if requested_model != 0 && wait_ticks < PED_MODEL_STREAM_GRACE_TICKS {
        return None;
    }
    if requested_model == 0 && wait_ticks < 20 {
        return None;
    }
    let fb = fallback_candidates.iter().copied().find(|&h| h != 0)?;
    Some((fb, requested_model != 0 && fb != requested_model))
}
#[inline(always)]
pub fn resolve_guaranteed_veh_model(
    requested_model: u64,
    requested_loaded: bool,
    fallback_candidates: &[u64],
) -> Option<(u64, bool)> {
    if requested_model != 0 && requested_loaded {
        return Some((requested_model, false));
    }
    let fb = fallback_candidates.iter().copied().find(|&h| h != 0)?;
    Some((fb, requested_model != 0 && fb != requested_model))
}
#[inline(always)]
pub const fn should_hot_upgrade_proxy_model(
    spawned_model: u64,
    target_model: u64,
    target_loaded: bool,
) -> bool {
    target_model != 0 && target_loaded && spawned_model != target_model
}
#[inline(always)]
pub fn reconcile_stale_peer_entity_ptrs(
    _peer_id: u32,
    _ped_live: bool,
    _veh_live: bool,
    _parked_live: bool,
) -> bool {
    false
}
#[inline(always)]
pub fn request_immediate_state_sync() {}
#[inline(always)]
pub fn active_peer_vehicle_exclusions() -> Vec<(u64, [f32; 3])> { Vec::new() }
#[inline(always)]
pub fn local_recently_exited_veh_pos() -> Option<[f32; 3]> { None }
#[inline(always)]
pub fn should_exclude_world_sync_vehicle(
    _veh_pos: [f32; 3],
    _protected_positions: &[[f32; 3]],
    _min_clearance_m: f32,
) -> bool {
    false
}
#[inline(always)]
pub fn update_peer_live_world_positions(_entries: &[(u32, [f32; 3])]) {}
#[inline(always)]
pub fn set_peer_synced_state(
    _peer_id: u32,
    _ped_ptr: u64,
    _veh_ptr: u64,
    _veh_model: u64,
    _applied_weapon_hash: u32,
) {
}
#[inline(always)]
pub fn first_peer_in_vehicle() -> Option<(u32, String, u64, [f32; 3])> { None }
#[inline(always)]
pub fn update_camera_cache(
    _pos: [f32; 3],
    _right: [f32; 3],
    _fwd: [f32; 3],
    _up: [f32; 3],
    _vfov_deg: f32,
) {
}
#[inline(always)]
pub fn project_peer_nametags(_screen_w: f32, _screen_h: f32) -> Vec<CoopNametag> { Vec::new() }
#[inline(always)]
pub fn project_compass_markers(_screen_w: f32, _screen_h: f32) -> Vec<CoopCompassMarker> {
    Vec::new()
}
#[inline(always)]
pub fn session_mode() -> CoopSessionMode { CoopSessionMode::SharedWorld }
#[inline(always)]
pub fn set_session_mode(_mode: CoopSessionMode) {}
#[inline(always)]
pub fn cycle_session_mode(_delta: i32) -> CoopSessionMode { CoopSessionMode::SharedWorld }
#[inline(always)]
pub fn hud_snapshot() -> std::sync::Arc<CoopHudSnapshot> {
    std::sync::Arc::new(CoopHudSnapshot::default())
}
#[inline(always)]
pub fn transport_tier_badge() -> String { String::new() }
#[inline(always)]
pub fn peek_clipboard_join_hint() -> Option<String> { None }
#[inline(always)]
pub fn start_host_session_smart_async(_player_name: String) -> bool { false }
#[inline(always)]
pub fn start_join_smart_async(_input: String, _player_name: String) -> bool { false }
#[inline(always)]
pub fn start_join_by_password_async(
    _password: String,
    _explicit_code: Option<String>,
    _player_name: String,
) -> bool {
    false
}
#[inline(always)]
pub fn compute_subnet_broadcast_ipv4(
    _ip: std::net::Ipv4Addr,
    _prefix_len: u8,
) -> Option<std::net::Ipv4Addr> {
    None
}
#[inline(always)]
pub fn build_birthday_spray_addrs(
    _base: std::net::SocketAddr,
    _local_nat: u8,
    _remote_nat: u8,
    _burst_idx: u8,
    _count: usize,
) -> Vec<std::net::SocketAddr> {
    Vec::new()
}
#[inline(always)]
pub fn report_local_gunshot(
    _origin: [f32; 3],
    _target: [f32; 3],
    _weapon_hash: u32,
    _damage: f32,
) -> bool {
    false
}
#[inline(always)]
pub fn report_local_explosion(_pos: [f32; 3], _explosion_tag: i32, _dmg_scale: f32) -> bool {
    false
}
#[inline(always)]
pub fn report_local_mission_objective(_obj: Option<CoopMissionObjective>) -> bool {
    false
}
#[inline(always)]
pub fn host_mission_objective() -> Option<CoopMissionObjective> {
    None
}
#[inline(always)]
pub fn actual_host_udp_port() -> Option<u16> {
    None
}
#[inline(always)]
pub fn should_block_local_slowmo() -> bool {
    false
}
#[inline(always)]
pub fn set_block_local_slowmo(_on: bool) {}
#[inline(always)]
pub fn block_local_slowmo_enabled() -> bool {
    false
}
#[inline(always)]
pub fn set_local_typing(_typing: bool) {}
#[inline(always)]
pub fn is_local_typing() -> bool {
    false
}
#[inline(always)]
pub fn passive_mode_enabled() -> bool {
    false
}
#[inline(always)]
pub fn set_passive_mode(_on: bool) {}
#[inline(always)]
pub fn toggle_passive_mode() -> bool {
    false
}
#[inline(always)]
pub fn shared_wanted_enabled() -> bool {
    false
}
#[inline(always)]
pub fn effective_shared_wanted() -> bool {
    false
}
#[inline(always)]
pub fn set_shared_wanted(_on: bool) {}
#[inline(always)]
pub fn toggle_shared_wanted() -> bool {
    false
}
#[inline(always)]
pub fn broadcast_non_pvp_death(
    _victim_peer_id: u32,
    _cause: CoopFeedKind,
    _cause_label: &str,
    _victim_name: &str,
) -> bool {
    false
}
#[inline(always)]
pub fn push_session_feed_event(
    _kind: CoopFeedKind,
    _peer_id: u32,
    _name: &str,
    _message: &str,
) {
}
#[inline(always)]
pub fn has_active_banner() -> bool {
    false
}
#[inline(always)]
pub fn active_banner() -> Option<String> {
    None
}
#[inline(always)]
pub fn recent_chat_history() -> Vec<CoopChatMessage> {
    Vec::new()
}
#[inline(always)]
pub fn requeue_peer_ped_bag_on_respawn(_peer_id: u32) {}
#[inline(always)]
pub fn claim_local_vehicle_ownership(_veh_ptr: u64, _seat_mask: u16) -> u64 {
    0
}
#[inline(always)]
pub fn release_local_vehicle_ownership(_veh_ptr: u64) {}
#[inline(always)]
pub fn bind_local_veh_net_id(_veh_net_id: u64, _veh_ptr: u64) {}
#[inline(always)]
pub fn resolve_veh_ptr_by_net_id(_veh_net_id: u64) -> u64 {
    0
}
#[inline(always)]
pub fn is_veh_ptr_claimed_by_any_peer(_veh_ptr: u64) -> bool {
    false
}
#[inline(always)]
pub fn peer_veh_net_id(_peer_id: u32) -> u64 {
    0
}
#[inline(always)]
pub const fn resolve_veh_ownership_claim(
    cur_epoch: u32,
    cur_owner: u32,
    new_epoch: u32,
    new_owner: u32,
) -> bool {
    if new_epoch != cur_epoch {
        new_epoch > cur_epoch
    } else {
        new_owner >= cur_owner
    }
}
#[inline(always)]
pub fn tick_network_and_peers(_local: &LocalCoopFrame) -> CoopTickActions {
    CoopTickActions::default()
}
#[inline(always)]
pub fn is_world_sync_authority() -> bool {
    false
}
#[inline(always)]
pub fn is_dedicated_server() -> bool {
    false
}
#[inline(always)]
pub fn report_local_cutscene_ex(_cutscene_active: bool, _state: Option<CoopCutsceneState>) {}
#[inline(always)]
pub fn send_mission_retry_sync(_mission_hash: u32, _reason: u8) -> bool {
    false
}
#[inline(always)]
pub fn send_mission_veh_claim(_ws_net_id: u32, _seat_idx: i8) -> bool {
    false
}
#[inline(always)]
pub fn send_world_veh_damage(_ws_net_id: u32, _hp_delta: f32, _flags: u8) -> bool {
    false
}
#[inline(always)]
pub fn stop_chaos_together() -> bool {
    false
}
#[inline(always)]
pub fn peer_pos_by_id(_peer_id: u32) -> Option<[f32; 3]> {
    None
}
#[inline(always)]
pub fn set_local_player_uid(_uid: &str) {}
#[inline(always)]
pub fn consume_auto_join_character_model_hash() -> Option<u64> {
    None
}
#[inline(always)]
pub fn current_session_gen() -> u64 {
    0
}
#[inline(always)]
pub fn leave_lobby_if_gen(_expected_gen: u64) -> Vec<u64> {
    Vec::new()
}
#[inline(always)]
pub fn queue_pending_despawns(_ptrs: Vec<u64>) {}
#[inline(always)]
pub fn leave_lobby_and_queue_despawns() -> usize {
    0
}
#[inline(always)]
pub fn set_local_ext_action_flags(_flags: u8) {}
#[inline(always)]
pub fn mark_peer_veh_bag_applied(_peer_id: u32, _veh_ptr: u64) {}
#[inline(always)]
pub fn latest_peer_veh_bag(_peer_id: u32, _veh_model: u64) -> Option<BagKind> {
    None
}
#[inline(always)]
pub fn collect_live_proxy_entity_ptrs() -> Vec<u64> {
    Vec::new()
}
#[inline(always)]
pub fn can_control_party_modes() -> bool {
    false
}
#[inline(always)]
pub fn set_local_ped_appearance_flags(_flags: u8) {}
#[inline(always)]
pub fn local_ped_appearance_flags() -> u8 {
    0
}
#[inline(always)]
pub fn server_allows_trainer() -> bool {
    true
}
#[inline(always)]
pub fn submit_local_veh_bag_full(
    _veh_model_hash: u64,
    _primary_rgb: [u8; 3],
    _secondary_rgb: [u8; 3],
    _pearl_rgb: [u8; 3],
    _wheel_rgb: [u8; 3],
    _neon_rgb: [u8; 3],
    _neon_flags: u8,
    _plate: [u8; 8],
    _mod_kit: u32,
    _mods: Vec<VehModItem>,
    _custom_paint_flags: u8,
    _veh_type_icon: u8,
) -> bool {
    false
}
#[inline(always)]
pub fn peer_veh_type_icon(_peer_id: u32) -> u8 {
    VEH_TYPE_ICON_CAR
}
#[inline(always)]
pub fn is_story_coop_mode() -> bool {
    false
}
#[inline(always)]
pub fn story_coop_max_players() -> u8 {
    2
}
#[inline(always)]
pub fn is_story_mission_active() -> bool {
    false
}
#[inline(always)]
pub fn designated_story_partner_peer_id() -> u32 {
    0
}
#[inline(always)]
pub fn is_designated_story_partner(_peer_id: u32) -> bool {
    false
}
#[inline(always)]
pub fn is_local_designated_story_partner() -> bool {
    false
}
#[inline(always)]
pub fn set_designated_story_partner(_peer_id: u32) -> bool {
    false
}
#[inline(always)]
pub fn apply_story_coop_preset(_max_players: u8) {}
#[inline(always)]
pub fn start_host_story_coop(_player_name: String, _max_players: u8) -> bool {
    false
}
#[inline(always)]
pub fn start_host_free_roam(_player_name: String, _empty_world: bool) -> bool {
    false
}
#[inline(always)]
pub fn send_story_mode_config(
    _story_coop: bool,
    _max_players: u8,
    _designated_partner_peer_id: u32,
) -> bool {
    false
}
#[inline(always)]
pub fn send_story_mission_lifecycle(_cmd: MissionLifecycleCmd) -> bool {
    false
}
#[inline(always)]
pub fn send_story_partner_control(_cmd: PartnerControlCmd) -> bool {
    false
}
#[inline(always)]
pub fn send_story_mission_feed(
    _channel: u8,
    _seq: u32,
    _duration_ms: u32,
    _style_or_speaker: u32,
    _line1: &str,
    _body: &str,
) -> bool {
    false
}
#[inline(always)]
pub fn latest_mission_objective_feed() -> Option<MissionFeedSnapshot> {
    None
}
#[inline(always)]
pub fn latest_mission_subtitle_feed() -> Option<MissionFeedSnapshot> {
    None
}
#[inline(always)]
pub fn send_story_mission_blips(_seq: u32, _blips: &[SyncedMissionBlip]) -> bool {
    false
}
#[inline(always)]
pub fn send_story_door_sync(_entries: &[SyncedDoorEntry]) -> bool {
    false
}
#[inline(always)]
pub fn send_story_interior_pin(_interior_pos: [f32; 3], _interior_hash: u32, _pin: bool) -> bool {
    false
}
#[inline(always)]
pub fn send_story_mission_objects(_seq: u32, _objects: &[SyncedMissionObject]) -> bool {
    false
}
#[inline(always)]
pub fn send_story_screen_fade(_fade_in: bool, _duration_ms: u32, _hold_faded: bool) -> bool {
    false
}
#[inline(always)]
pub fn send_story_script_cam_fallback(
    _active: bool,
    _mat_cols: [[f32; 4]; 4],
    _fov_deg: f32,
) -> bool {
    false
}
#[inline(always)]
pub fn send_story_seated_occupants(_seq: u32, _occupants: &[WorldSyncSeatedOccupant]) -> bool {
    false
}
#[inline(always)]
pub fn submit_host_world_env_sync(
    _weather_id: i32,
    _hour: u8,
    _minute: u8,
    _snow_active: bool,
    _clock_paused: bool,
    _rain_level: f32,
) -> bool {
    false
}
