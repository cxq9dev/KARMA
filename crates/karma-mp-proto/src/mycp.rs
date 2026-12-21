//! `MYCP` v3 cross-platform co-op wire protocol (9 packet types, all `<= 1200` bytes MTU-safe).

use alloc::string::String;
use alloc::vec::Vec;

use crate::wire::{
    COOP_MAGIC, COOP_PROTO_VER, MAX_UDP_PAYLOAD, PlatformTag, RoomCode, WireReader, WireWriter,
    dequantize_angle_i16, dequantize_rad_i16, dequantize_rate_i16, dequantize_vel_i16,
    is_valid_pos3, is_valid_vel3, quantize_angle_i16, quantize_rad_i16, quantize_rate_i16,
    quantize_vel_i16, truncate_utf8_bytes,
};

/// Exact wire size of `PKT_HELLO` / `PKT_STATE` / `PKT_BYE` in `MYCP` v3 (`160` bytes fixed).
pub const COOP_STATE_PACKET_SIZE: usize = 160;

// Packet type discriminants (byte 5 of every MYCP datagram).
pub const PKT_HELLO: u8 = 1;
pub const PKT_STATE: u8 = 2;
pub const PKT_BYE: u8 = 3;
pub const PKT_EVENT: u8 = 4;
pub const PKT_WORLD_SYNC: u8 = 5;
pub const PKT_STATE_BAG: u8 = 6;
pub const PKT_STORY_SYNC: u8 = 7;
pub const PKT_PARTY_SYNC: u8 = 8;
pub const PKT_CHAT: u8 = 9;
pub const PKT_KILL_NOTICE: u8 = 10;

// Session & state header flags (`CoopStatePacket::flags`).
pub const FLAG_IN_VEHICLE: u16 = 1 << 0;
pub const FLAG_IS_HOST: u16 = 1 << 1;
pub const FLAG_SYNC_WORLD: u16 = 1 << 2;
pub const FLAG_PASSENGER: u16 = 1 << 3;
pub const FLAG_FRIENDLY_FIRE: u16 = 1 << 4;
pub const FLAG_STORY_COOP: u16 = 1 << 5;
pub const FLAG_FAIR_PLAY_NO_GODMODE: u16 = 1 << 6;
/// Wave 8: Host has `Empty World` (no ambient traffic/NPCs) enabled for the session.
pub const FLAG_EMPTY_WORLD: u16 = 1 << 7;
/// Wave 8: Host authoritatively advertises session world policy (`FLAG_SYNC_WORLD` & `FLAG_EMPTY_WORLD`)
/// so connected clients adopt Host settings automatically and restore local preferences on disconnect.
pub const FLAG_WORLD_POLICY_AUTH: u16 = 1 << 8;
/// `v4.1.5`: Sender has Passive Mode enabled (immune to PvP and blocked from dealing PvP damage).
pub const FLAG_PASSIVE_MODE: u16 = 1 << 9;
/// `v4.1.5`: Sender currently has the live in-game chat input bar focused (`...` indicator).
pub const FLAG_TYPING_CHAT: u16 = 1 << 10;
/// `v4.1.5`: Host authoritatively enables Free-Roam Shared Wanted Level across the lobby.
pub const FLAG_SHARED_WANTED: u16 = 1 << 11;
/// `v4.2.6`: Host authoritatively advertises Story Mission Wanted Level sync (`COOP_STORY_SYNC_WANTED`)
/// so connected Guests inherit Story Wanted Sync automatically.
pub const FLAG_STORY_WANTED_SYNC: u16 = 1 << 12;
/// `v4.2.8` mask for core session/policy header bits (`0..=12`); bits `13..=15` mirror `ext_action_flags`.
pub const HEADER_SESSION_FLAGS_MASK: u16 = 0x1FFF;

// `v4.2.8` Extended ped action bits (`CoopStatePacket::ext_action_flags`, mirrored into
// spare `flags` wire bits `13..=15` — 100% 160-byte wire-compatible with `v4.2.7` peers!).
pub const EXT_ACT_CLIMB: u8 = 1 << 0;
pub const EXT_ACT_SWIM: u8 = 1 << 1;
pub const EXT_ACT_SITTING: u8 = 1 << 2;
pub const EXT_ACT_MASK: u8 = EXT_ACT_CLIMB | EXT_ACT_SWIM | EXT_ACT_SITTING;

/// Extracts the 3-bit `ext_action_flags` (`CLIMB`/`SWIM`/`SITTING`) from wire header `flags` bits `13..=15`.
#[inline]
pub const fn ext_action_flags_from_header_flags(flags: u16) -> u8 {
    ((flags >> 13) as u8) & EXT_ACT_MASK
}

/// Packs `ext_action_flags` (`bits 0..=2`) into wire header `flags` bits `13..=15` without altering bits `0..=12`.
#[inline]
pub const fn apply_ext_action_flags_to_header_flags(flags: u16, ext_action_flags: u8) -> u16 {
    (flags & HEADER_SESSION_FLAGS_MASK) | (((ext_action_flags & EXT_ACT_MASK) as u16) << 13)
}

// Locomotion & combat action bits (`CoopStatePacket::action_flags`).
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
/// `v4.1.0` (`#1355`): Ped actively reloading weapon (`IS_PED_RELOADING`).
pub const ACT_RELOAD: u16 = 1 << 13;
/// `v4.1.0` (`#1355`): Ped actively engaged in melee combat (`IS_PED_IN_MELEE_COMBAT`).
pub const ACT_MELEE: u16 = 1 << 14;
/// `v4.2.6`: Ped is currently inside an interior (`query_entity_interior_id != 0`) so remote
/// proxy positioning forces world/interior portal warp across interior boundaries.
pub const ACT_IN_INTERIOR: u16 = 1 << 15;

// Ped stance enum values (`CoopStatePacket::stance`).
pub const STANCE_STAND: u8 = 0;
pub const STANCE_CROUCH: u8 = 1;
pub const STANCE_PRONE: u8 = 2;

// Vehicle telemetry flags (`CoopStatePacket::veh_flags`).
pub const VEH_FLAG_HEADLIGHTS: u16 = 1 << 0;
pub const VEH_FLAG_HIGH_BEAMS: u16 = 1 << 1;
pub const VEH_FLAG_SIREN: u16 = 1 << 2;
pub const VEH_FLAG_HORN: u16 = 1 << 3;
pub const VEH_FLAG_HANDBRAKE: u16 = 1 << 4;
pub const VEH_FLAG_BRAKE_LIGHTS: u16 = 1 << 5;
pub const VEH_FLAG_ENGINE_ON: u16 = 1 << 6;
/// Wave 10: distinguishes active reverse throttle (`packed < 0` + `VEH_FLAG_REVERSE_GEAR`) from braking
/// (`packed < 0` without `VEH_FLAG_REVERSE_GEAR`), 100% backward-compatible with pre-Wave-10 senders!
pub const VEH_FLAG_REVERSE_GEAR: u16 = 1 << 7;
pub const VEH_FLAG_DOOR_FL: u16 = 1 << 8;
pub const VEH_FLAG_DOOR_FR: u16 = 1 << 9;
pub const VEH_FLAG_DOOR_RL: u16 = 1 << 10;
pub const VEH_FLAG_DOOR_RR: u16 = 1 << 11;
pub const VEH_FLAG_DOOR_HOOD: u16 = 1 << 12;
pub const VEH_FLAG_DOOR_TRUNK: u16 = 1 << 13;
pub const VEH_FLAG_DOORS_OPEN_MASK: u16 = 0x3F00;
/// `v4.1.0` (`#1355`): Convertible roof lowered / down (`GET_CONVERTIBLE_ROOF_STATE`).
pub const VEH_FLAG_ROOF_DOWN: u16 = 1 << 14;
/// `v4.1.0` (`#1355`): Emergency vehicle siren audio muted while lightbar stays active.
pub const VEH_FLAG_SIREN_MUTED: u16 = 1 << 15;

// Compact 8-bit burst-tire bitmask (`CoopStatePacket::tire_burst_mask`, wire byte 159 —
// 100% backward-compatible with pre-v4.1.0 packets where byte 159 was reserved 0).
pub const TIRE_BIT_FL: u8 = 1 << 0;
pub const TIRE_BIT_FR: u8 = 1 << 1;
pub const TIRE_BIT_ML: u8 = 1 << 2;
pub const TIRE_BIT_MR: u8 = 1 << 3;
pub const TIRE_BIT_RL: u8 = 1 << 4;
pub const TIRE_BIT_RR: u8 = 1 << 5;
pub const TIRE_BIT_EXT6: u8 = 1 << 6;
pub const TIRE_BIT_EXT7: u8 = 1 << 7;
pub const TIRE_MASK_ALL: u8 = 0xFF;

// Compact 6-bit vehicle door/hood/trunk open bitmask (`CoopStatePacket::door_mask`, wire byte 158,
// mirrored 1:1 with `VEH_FLAG_DOORS_OPEN_MASK` bits 8..13 for 100% `v3.6.0 <-> v3.6.1` compatibility).
pub const DOOR_BIT_FL: u8 = 1 << 0;
pub const DOOR_BIT_FR: u8 = 1 << 1;
pub const DOOR_BIT_RL: u8 = 1 << 2;
pub const DOOR_BIT_RR: u8 = 1 << 3;
pub const DOOR_BIT_HOOD: u8 = 1 << 4;
pub const DOOR_BIT_TRUNK: u8 = 1 << 5;
pub const DOOR_MASK_ALL: u8 = 0x3F;

/// Extracts the 6-bit door/hood/trunk open bitmask (`bits 0..5`) from `veh_flags` (`bits 8..13`).
#[inline]
pub const fn door_mask_from_veh_flags(veh_flags: u16) -> u8 {
    (((veh_flags & VEH_FLAG_DOORS_OPEN_MASK) >> 8) as u8) & DOOR_MASK_ALL
}

/// Writes the 6-bit door/hood/trunk open bitmask (`bits 0..5`) into `veh_flags` (`bits 8..13`),
/// preserving all other vehicle telemetry flags (headlights, high-beams, siren, horn, handbrake, etc.).
#[inline]
pub const fn apply_door_mask_to_veh_flags(veh_flags: u16, door_mask: u8) -> u16 {
    (veh_flags & !VEH_FLAG_DOORS_OPEN_MASK) | (((door_mask & DOOR_MASK_ALL) as u16) << 8)
}

/// Wave 10 vehicle orientation snap deadband (`0.08 rad` = `~4.58°`, matching proven 20–30 Hz sync tuning)
/// so minor solver/suspension pitch/roll/yaw differences never trigger jarring `SetMatrix` snaps.
pub const VEH_ORIENT_SNAP_DEADBAND_RAD: f32 = 0.08;
pub const VEH_ORIENT_SNAP_DEADBAND_DEG: f32 = 4.6;

/// Packs signed vehicle `throttle` (`-1.0..=1.0`, negative = reverse) and `brake` (`0.0..=1.0`)
/// into the compact `(veh_throttle_brake: i8, veh_flags: u16)` wire pair using `VEH_FLAG_REVERSE_GEAR`
/// so reversing remote vehicles NEVER slam 100% brakes!
#[inline]
pub fn pack_veh_throttle_brake(throttle: f32, brake: f32, veh_flags: u16) -> (i8, u16) {
    let t = if throttle.is_finite() {
        throttle.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let b = if brake.is_finite() {
        brake.clamp(0.0, 1.0)
    } else {
        0.0
    };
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

/// Unpacks `(veh_throttle_brake: i8, veh_flags: u16)` into `(signed_throttle: -1.0..=1.0, brake: 0.0..=1.0)`.
/// Reversing peers (`packed < 0` with `VEH_FLAG_REVERSE_GEAR`) decode as pure reverse throttle (`brake == 0.0`),
/// while pre-Wave-10 peers (`packed < 0` without `VEH_FLAG_REVERSE_GEAR`) still decode cleanly as braking!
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

// `PKT_EVENT` sub-kinds.
pub const EVT_WEAPON_SHOT: u8 = 1;
pub const EVT_EXPLOSION: u8 = 2;
pub const EVT_QUICK_CHAT: u8 = 3;
pub const EVT_TELEPORT_INVITE: u8 = 4;
pub const EVT_DAMAGE_HIT: u8 = 5;
pub const EVT_EMOTE_TRIGGER: u8 = 6;
pub const EVT_SUMMON_ALL: u8 = 7;
/// Wave 9 additive Client -> Host synced-NPC damage event (`13` B payload, zero wire breaks).
pub const EVT_WORLD_NPC_DAMAGE: u8 = 8;
/// Wave 9 additive Host -> Client synced mission/combat NPC weapon/HP/dead state (`10` B payload).
pub const EVT_WORLD_NPC_COMBAT_STATE: u8 = 9;
/// Stage 2 (`v4.0.0`) Native Lockstep Cutscene Start (`28` B payload: scene/list hashes, time_ms, origin, yaw).
pub const EVT_CUTSCENE_START: u8 = 10;
/// Stage 2 (`v4.0.0`) Native Lockstep Cutscene 2 Hz time-sync (`8` B payload: scene_hash, time_ms).
pub const EVT_CUTSCENE_SYNC: u8 = 11;
/// Stage 2 (`v4.0.0`) Native Lockstep Cutscene End (`4` B payload: scene_hash).
pub const EVT_CUTSCENE_END: u8 = 12;
/// `v4.0.1` Vehicle Radio Station Sync (`8` B payload: station_hash, veh_net_id).
pub const EVT_VEH_RADIO: u8 = 13;
/// `v4.1.0` Real 1:1 Gunshot Sync with damage (`32` B payload: origin, target, weapon_hash, damage).
pub const EVT_GUNSHOT: u8 = 14;
/// `v4.1.0` Real 1:1 Explosion Sync with signed tag & damage scale (`20` B payload; preserves legacy `EVT_EXPLOSION = 2`).
pub const EVT_EXPLOSION_EX: u8 = 15;
/// `v4.1.0` Host Story Mission & Live Minimap Objective Blip Sync (`28` B payload).
pub const EVT_MISSION_OBJECTIVE: u8 = 16;
/// `v4.1.5` Delta-gated Vehicle Destruction, Lights & Repair Sync (`10` B payload;
/// `net_ent_id == 0` = sender's active/parked player vehicle, `!= 0` = Host world/NPC vehicle).
/// Safely ignored by `v4.1.4` peers (`_ => return None` in `CoopEvent::decode`).
pub const EVT_VEH_DAMAGE: u8 = 17;
/// `v4.1.5` Driver-Is-Always-Owner vehicle network-ID claim / release event (`19` B payload).
/// Safely ignored by `v4.1.4` peers (`_ => return None` in `CoopEvent::decode`).
pub const EVT_VEH_OWNERSHIP: u8 = 18;
/// `v4.2.0` Dedicated Server -> Client notification toast (`title` + `body`, max `210` B payload).
pub const EVT_SERVER_NOTIFY: u8 = 21;
/// `v4.2.0` Dedicated Server -> Client authoritative teleport (`pos: [f32; 3]`, `12` B payload).
pub const EVT_SERVER_TELEPORT: u8 = 22;
/// `v4.2.0` Dedicated Server -> Client world weather & time override (`weather_idx: i16, hour: i8, minute: i8`, `4` B payload).
pub const EVT_SERVER_WORLD_STATE: u8 = 23;
/// `v4.2.0` Dedicated Server -> Client vehicle spawn RPC (`model_hash: u32, pos: [f32; 3], heading_deg: f32`, `20` B payload).
pub const EVT_SERVER_SPAWN_VEH: u8 = 24;
/// `v4.2.0` Dedicated Server -> Client cash & bank economy sync (`cash: i64, bank: i64`, `16` B payload).
pub const EVT_SERVER_SET_CASH: u8 = 25;
/// `v4.2.6` Dedicated Server -> Client World-Sync authority & admin privilege grant (`5` B payload).
pub const EVT_WORLD_SYNC_AUTHORITY: u8 = 26;
/// `v4.2.6` Guest -> Authority mission vehicle seat claim (`5` B payload: `ws_net_id: u32, seat_idx: i8`).
/// `seat_idx == MISSION_VEH_CLAIM_RELEASE (-2)` releases the claim immediately on exit.
pub const EVT_MISSION_VEH_CLAIM: u8 = 27;
/// `v4.3.0` Explicit release sentinel for `EVT_MISSION_VEH_CLAIM::seat_idx` (`-2`).
pub const MISSION_VEH_CLAIM_RELEASE: i8 = -2;
/// `v4.2.6` Guest -> Authority synced world/mission vehicle HP damage (`9` B payload: `ws_net_id: u32, hp_delta: f32, flags: u8`).
pub const EVT_WORLD_VEH_DAMAGE: u8 = 28;
/// `v4.2.6` Direct LAN Host -> Peer kick/ban notification (`5` B payload: `target_peer_id: u32, banned: u8`).
pub const EVT_PEER_KICKED: u8 = 29;

/// Maximum UTF-8 byte lengths for `EVT_SERVER_NOTIFY` toast fields (`1 + 48 + 1 + 160 = 210 <= 255` B).
pub const MAX_SERVER_NOTIFY_TITLE_BYTES: usize = 48;
pub const MAX_SERVER_NOTIFY_BODY_BYTES: usize = 160;

/// Bit flags for `CoopEventKind::VehOwnership::flags` (`EVT_VEH_OWNERSHIP = 18`).
pub const VEH_OWN_FLAG_RELEASE: u8 = 1 << 0;

/// Bit flags for `CoopEventKind::VehDamage::damage_flags` (`EVT_VEH_DAMAGE = 17`).
pub const VEH_DMG_FLAG_ON_FIRE: u8 = 1 << 0;
pub const VEH_DMG_FLAG_WRECKED: u8 = 1 << 1;
pub const VEH_DMG_FLAG_ENGINE_SMOKING: u8 = 1 << 2;
pub const VEH_DMG_FLAG_REPAIRED: u8 = 1 << 3;
pub const VEH_DMG_FLAG_ENGINE_OFF: u8 = 1 << 4;
pub const VEH_DMG_FLAG_DOORS_OPEN_VALID: u8 = 1 << 5;

/// Bit flags for `CoopEventKind::VehDamage::lights_state_mask` (`EVT_VEH_DAMAGE = 17`).
pub const VEH_LIGHT_BROKEN_HL_L: u8 = 1 << 0;
pub const VEH_LIGHT_BROKEN_HL_R: u8 = 1 << 1;
pub const VEH_LIGHT_BROKEN_TL_L: u8 = 1 << 2;
pub const VEH_LIGHT_BROKEN_TL_R: u8 = 1 << 3;
pub const VEH_LIGHT_BROKEN_MASK: u8 = 0x0F;
pub const VEH_LIGHT_ON_HEADLIGHTS: u8 = 1 << 4;
pub const VEH_LIGHT_ON_HIGHBEAMS: u8 = 1 << 5;
pub const VEH_LIGHT_ON_BRAKES: u8 = 1 << 6;
pub const VEH_LIGHT_WORKING_VALID: u8 = 1 << 7;

// `PKT_WORLD_SYNC` priority & combat flags (`WorldSyncPedCandidate::flags` / `EVT_WORLD_NPC_COMBAT_STATE`).
pub const WS_PED_FLAG_MISSION: u8 = 1 << 0;
pub const WS_PED_FLAG_HOSTILE: u8 = 1 << 1;
pub const WS_PED_FLAG_IN_COMBAT: u8 = 1 << 2;
pub const WS_PED_FLAG_ARMED: u8 = 1 << 3;
pub const WS_PED_FLAG_DEAD: u8 = 1 << 4;
/// `v4.1.5` Host-side death-transition grace bit (prevents freshly-killed ambient NPCs from
/// being evicted out of `npc_sync_cap` before Guests receive `WS_PED_FLAG_DEAD`!).
pub const WS_PED_FLAG_RECENT_DEATH: u8 = 1 << 5;
/// `v4.3.0` NPC is actively firing a weapon (triggers Guest combat shooting cue).
pub const WS_PED_FLAG_FIRING: u8 = 1 << 6;
/// `v4.3.0` Friendly / mission ally NPC (prioritized ahead of ambient pedestrians).
pub const WS_PED_FLAG_ALLY: u8 = 1 << 7;
/// Stage 2 (`v4.0.0`) per-entity mission ownership flag (`CGameScriptHandler` / `POPTYPE_MISSION == 6`)
/// carried on `WorldSyncEntity::flags` so mission enemies & vehicles ALWAYS sync ahead of ambient traffic!
pub const WORLD_ENT_FLAG_MISSION: u8 = 1 << 7;
/// `v4.1.3` synced NPC vehicle destruction / hazard bits carried on `WorldSyncEntity::flags` (100% wire-compatible!).
pub const WORLD_ENT_FLAG_VEH_WRECKED: u8 = 1 << 6;
pub const WORLD_ENT_FLAG_VEH_ON_FIRE: u8 = 1 << 5;
pub const WORLD_ENT_FLAG_VEH_TIRES_BURST: u8 = 1 << 4;
/// `v4.1.5` synced traffic vehicle driver presence bits carried on `WorldSyncEntity::flags` (bits `0..=1`).
pub const WORLD_ENT_FLAG_HAS_DRIVER: u8 = 1 << 0;
pub const WORLD_ENT_FLAG_COP_DRIVER: u8 = 1 << 1;

// `PKT_WORLD_SYNC` caps & sizes (`v4.2.6`: up to 64 vehs + 64 peds = 128 total via
// multi-packet chunking, with every individual UDP datagram strictly `<= 34` entries = `<= 1134 B`
// so even full Mission Chunk 0 with `flags` trailer stays strictly inside `MAX_RELAY_INNER_PAYLOAD` 1160 B!).
pub const WORLD_SYNC_MAX_PER_PACKET: usize = 34;
pub const WORLD_SYNC_MAX_VEHS: usize = 64;
pub const WORLD_SYNC_MAX_PEDS: usize = 64;
pub const WORLD_SYNC_MAX_TOTAL: usize = 128;
pub const WORLD_SYNC_ENTRY_SIZE: usize = 32;
pub const WORLD_SYNC_MAX_DIST_M: f32 = 100.0;
const _: () = assert!(12 + WORLD_SYNC_MAX_PER_PACKET * (WORLD_SYNC_ENTRY_SIZE + 1) <= 1160);

// `PKT_STATE_BAG` sub-kinds, flags, and caps.
pub const BAG_PED_APPEARANCE: u8 = 1;
pub const BAG_VEHICLE_APPEARANCE: u8 = 2;
pub const BAG_PLAYER_META: u8 = 3;
pub const BAG_FLAG_RETRANSMIT: u8 = 1 << 0;
pub const BAG_FLAG_FULL_SNAPSHOT: u8 = 1 << 1;
pub const MAX_PED_OUTFIT_ITEMS: usize = 64;
pub const MAX_VEH_MOD_ITEMS: usize = 24;
/// `v4.2.8` explicit custom-paint validity bitmask on `BagKind::VehicleAppearance::custom_paint_flags`
/// so pitch-black `[0, 0, 0]` custom RGB paint syncs cleanly without colliding with unset defaults!
pub const VEH_CUSTOM_PAINT_PRIMARY: u8 = 1 << 0;
pub const VEH_CUSTOM_PAINT_SECONDARY: u8 = 1 << 1;
pub const VEH_CUSTOM_PAINT_PEARL: u8 = 1 << 2;
pub const VEH_CUSTOM_PAINT_WHEEL: u8 = 1 << 3;
pub const VEH_CUSTOM_PAINT_NEON: u8 = 1 << 4;
pub const MAX_PLAYER_META_NAME_BYTES: usize = 24;

// `VehicleAppearance` neon & paint presence flags (`neon_flags`).
pub const VEH_NEON_LEFT: u8 = 1 << 0;
pub const VEH_NEON_RIGHT: u8 = 1 << 1;
pub const VEH_NEON_FRONT: u8 = 1 << 2;
pub const VEH_NEON_BACK: u8 = 1 << 3;
pub const VEH_PAINT_HAS_PRIMARY: u8 = 1 << 4;
pub const VEH_PAINT_HAS_SECONDARY: u8 = 1 << 5;
pub const VEH_PAINT_HAS_PEARL: u8 = 1 << 6;
pub const VEH_PAINT_HAS_WHEEL: u8 = 1 << 7;

// `v4.3.0` Vehicle-type HUD/radar icon kind carried in `BagKind::VehicleAppearance` reserved byte `[53]`
// (`payload[37]`, zero extra wire bytes, 100% backward-compatible with pre-v4.3.0 peers).
pub const VEH_TYPE_ICON_CAR: u8 = 0;
pub const VEH_TYPE_ICON_BIKE: u8 = 1;
pub const VEH_TYPE_ICON_HELI: u8 = 2;
pub const VEH_TYPE_ICON_PLANE: u8 = 3;
pub const VEH_TYPE_ICON_BOAT: u8 = 4;
pub const VEH_TYPE_ICON_TANK: u8 = 5;
pub const VEH_TYPE_ICON_SUB: u8 = 6;

// `PlayerMeta` party roles.
pub const PARTY_ROLE_MEMBER: u8 = 0;
pub const PARTY_ROLE_HOST_CROWN: u8 = 1;
pub const PARTY_ROLE_STORY_LEADER: u8 = 2;
pub const PARTY_ROLE_RACE_LEADER: u8 = 3;

// `PKT_STORY_SYNC` sub-kinds.
pub const STORY_MISSION_STATE: u8 = 1;
pub const STORY_CUTSCENE_SKIP_VOTE: u8 = 2;
pub const STORY_MISSION_ENEMY_HIT: u8 = 3;
pub const STORY_MISSION_RETRY_SYNC: u8 = 4;
pub const STORY_MISSION_VEHICLE_SYNC: u8 = 5;
/// `v4.3.0` Host Story Co-Op session config & designated partner peer assignment.
pub const STORY_MODE_CONFIG: u8 = 6;
/// `v4.3.0` Authoritative Host Story Mission start/stage/retry/end lifecycle + partner anchor.
pub const STORY_MISSION_LIFECYCLE: u8 = 7;
/// `v4.3.0` Host -> Designated Partner pose/warp/role-swap command.
pub const STORY_PARTNER_CONTROL: u8 = 8;
/// `v4.3.0` Host -> Guest native objective/subtitle feed replication (`CUIFeedManager` ch 4 / 12).
pub const STORY_MISSION_FEED: u8 = 9;
/// `v4.3.0` Host -> Guest chunked mission blip snapshot (up to 32 blips, MTU-safe).
pub const STORY_MISSION_BLIPS: u8 = 10;
/// `v4.3.0` Host -> Guest mission/world door lock & open-ratio sync (up to 32 doors).
pub const STORY_DOOR_SYNC: u8 = 11;
/// `v4.3.0` Host -> Guest interior pin/unpin request (`CInteriorProxy` stability).
pub const STORY_INTERIOR_PIN: u8 = 12;
/// `v4.3.0` Host -> Guest chunked script-owned mission `CObject` prop sync (up to 32 objects).
pub const STORY_MISSION_OBJECTS: u8 = 13;
/// `v4.3.0` Host -> Guest lockstep screen fade transition.
pub const STORY_SCREEN_FADE: u8 = 14;
/// `v4.3.0` Host -> Guest active script camera fallback pose (`4x4` matrix + FOV).
pub const STORY_SCRIPT_CAM_FALLBACK: u8 = 15;
/// `v4.3.0` Host -> Guest full world environment sync (weather, clock, snow, pause, rain).
pub const STORY_WORLD_ENV_SYNC: u8 = 16;
/// `v4.3.0` Host -> Guest seated mission NPC occupant mapping (ped <-> vehicle seat).
pub const STORY_SEATED_OCCUPANTS: u8 = 17;

// `v4.3.0` Reserved Story Mission WorldSync & replication caps (every packet strictly `<= 1160 B`).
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

// `StorySyncMsg::PartnerControl::kind`
pub const PARTNER_CTRL_AUTHORITATIVE_POSE: u8 = 0;
pub const PARTNER_CTRL_SCRIPT_WARP: u8 = 1;
pub const PARTNER_CTRL_ROLE_SWAP: u8 = 2;

// `StorySyncMsg::MissionFeed::channel` (matches native `CUIFeedManager` channels)
pub const MISSION_FEED_CH_OBJECTIVE: u8 = 4;
pub const MISSION_FEED_CH_SUBTITLE: u8 = 12;

// `SyncedMissionObject::flags`
pub const MISSION_OBJ_FLAG_DYNAMIC: u8 = 1 << 0;
pub const MISSION_OBJ_FLAG_BROKEN: u8 = 1 << 1;
pub const MISSION_OBJ_FLAG_FROZEN: u8 = 1 << 2;
pub const MISSION_OBJ_FLAG_INVISIBLE: u8 = 1 << 3;

// `WorldSyncSeatedOccupant::flags`
pub const SEATED_OCC_FLAG_MISSION: u8 = 1 << 0;
pub const SEATED_OCC_FLAG_HOSTILE: u8 = 1 << 1;
pub const SEATED_OCC_FLAG_ALLY: u8 = 1 << 2;
pub const SEATED_OCC_FLAG_DEAD: u8 = 1 << 3;
pub const SEATED_OCC_FLAG_FIRING: u8 = 1 << 4;

// `MissionRetrySync` retry modes.
pub const RETRY_CHECKPOINT: u8 = 0;
pub const RETRY_RESTART_MISSION: u8 = 1;
pub const RETRY_ABORT_MISSION: u8 = 2;

// `PKT_PARTY_SYNC` sub-kinds & race phases.
pub const PARTY_CHAOS_EVENT: u8 = 1;
pub const PARTY_RACE_CONTROL: u8 = 2;
pub const PARTY_RACE_PROGRESS: u8 = 3;
pub const PARTY_TAG_STATE: u8 = 4;
pub const PARTY_SPOONER_PROP_BATCH: u8 = 5;
pub const MAX_SPOONER_PROPS_PER_BATCH: usize = 16;
/// `v4.2.6` Stop sentinel `event_id` for `PartySyncMsg::ChaosEventBroadcast` (`u8::MAX`).
pub const CHAOS_EVENT_STOP_ID: u8 = u8::MAX;

pub const RACE_PHASE_IDLE: u8 = 0;
pub const RACE_PHASE_COUNTDOWN: u8 = 1;
pub const RACE_PHASE_LIVE: u8 = 2;
pub const RACE_PHASE_FINISHED: u8 = 3;

// `PKT_CHAT` flags & caps.
pub const CHAT_FLAG_EMOTE: u8 = 1 << 0;
pub const CHAT_FLAG_SYSTEM: u8 = 1 << 1;
pub const MAX_CHAT_NAME_BYTES: usize = 24;
pub const MAX_CHAT_TEXT_BYTES: usize = 120;

// `PKT_KILL_NOTICE` flags & caps.
pub const KILL_FLAG_PVP: u8 = 1 << 0;
pub const KILL_FLAG_HEADSHOT: u8 = 1 << 1;
/// `v4.1.5` Unified Online Feed cause flags (bits `2..=6`, 100% backward-compatible with `v4.1.4`).
pub const KILL_FLAG_SUICIDE: u8 = 1 << 2;
pub const KILL_FLAG_POLICE: u8 = 1 << 3;
pub const KILL_FLAG_EXPLOSION: u8 = 1 << 4;
pub const KILL_FLAG_NPC: u8 = 1 << 5;
pub const KILL_FLAG_SYSTEM_FEED: u8 = 1 << 6;
pub const MAX_KILL_NAME_BYTES: usize = 24;
pub const MAX_KILL_WEAPON_BYTES: usize = 24;

/// Fixed 160-byte little-endian `MYCP` v3 player state packet (`PKT_HELLO` / `PKT_STATE` / `PKT_BYE`).
///
/// Bytes `0..128` preserve exact `MYCP` v2 offsets; bytes `128..160` add v3 cross-platform
/// telemetry, vehicle controls, stance, armor, walk style, room code, and ragdoll impulse.
#[derive(Clone, Debug, PartialEq)]
pub struct CoopStatePacket {
    pub kind: u8,
    pub flags: u16,
    pub peer_id: u32,
    pub name: String,
    pub ped_model: u64,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub heading_deg: f32,
    pub veh_model: u64,
    pub veh_pos: [f32; 3],
    pub veh_heading_deg: f32,
    pub weapon_hash: u32,
    pub weather_id: i32,
    pub hour: u8,
    pub minute: u8,
    pub seq: u16,
    pub veh_pitch_deg: f32,
    pub veh_roll_deg: f32,
    pub veh_rgb: [u8; 3],
    pub has_veh_rgb: bool,
    pub seat_idx: i8,
    pub ride_host_peer_id: u32,
    pub action_flags: u16,
    pub health_pct: u8,
    pub aim_pos: [f32; 3],
    pub tx_stamp_ms: u32,
    // v3 extension block (bytes 128..160)
    pub platform: PlatformTag,
    pub stance: u8,
    pub veh_steer_rad: f32,
    pub veh_throttle_brake: i8,
    pub protag_slot: u8,
    pub veh_flags: u16,
    pub armor_pct: u8,
    pub wanted_level: u8,
    pub state_bag_rev: u16,
    pub walk_arch_hash: u32,
    pub room_code: RoomCode,
    pub veh_yaw_rate_deg_s: f32,
    pub ragdoll_vel: [f32; 3],
    /// Backward-compatible 6-bit vehicle door/hood/trunk open mask (`DOOR_BIT_FL..DOOR_BIT_TRUNK`,
    /// wire byte `158` mirrored with `veh_flags` bits `8..13`).
    pub door_mask: u8,
    /// `v4.1.0` Backward-compatible 8-bit burst-tire mask (`TIRE_BIT_FL..TIRE_BIT_EXT7`,
    /// wire byte `159`, previously reserved `0`).
    pub tire_burst_mask: u8,
    /// `v4.2.8` Backward-compatible extended ped action flags (`EXT_ACT_CLIMB`, `EXT_ACT_SWIM`,
    /// `EXT_ACT_SITTING`), packed into spare header `flags` bits `13..=15` (exact 160-byte wire size!).
    pub ext_action_flags: u8,
}

impl Default for CoopStatePacket {
    fn default() -> Self {
        Self {
            kind: PKT_STATE,
            flags: 0,
            peer_id: 0,
            name: String::from("Player"),
            ped_model: 0,
            pos: [0.0; 3],
            vel: [0.0; 3],
            heading_deg: 0.0,
            veh_model: 0,
            veh_pos: [0.0; 3],
            veh_heading_deg: 0.0,
            weapon_hash: 0,
            weather_id: -1,
            hour: 12,
            minute: 0,
            seq: 0,
            veh_pitch_deg: 0.0,
            veh_roll_deg: 0.0,
            veh_rgb: [0; 3],
            has_veh_rgb: false,
            seat_idx: -1,
            ride_host_peer_id: 0,
            action_flags: 0,
            health_pct: 100,
            aim_pos: [0.0; 3],
            tx_stamp_ms: 0,
            platform: PlatformTag::PcWindows,
            stance: STANCE_STAND,
            veh_steer_rad: 0.0,
            veh_throttle_brake: 0,
            protag_slot: 0,
            veh_flags: 0,
            armor_pct: 0,
            wanted_level: 0,
            state_bag_rev: 0,
            walk_arch_hash: 0,
            room_code: RoomCode::ZERO,
            veh_yaw_rate_deg_s: 0.0,
            ragdoll_vel: [0.0; 3],
            door_mask: 0,
            tire_burst_mask: 0,
            ext_action_flags: 0,
        }
    }
}

impl CoopStatePacket {
    /// Encodes into an exact 160-byte little-endian `MYCP` v3 wire buffer.
    pub fn encode(&self) -> [u8; COOP_STATE_PACKET_SIZE] {
        let mut buf = [0u8; COOP_STATE_PACKET_SIZE];
        buf[0..4].copy_from_slice(&COOP_MAGIC);
        buf[4] = COOP_PROTO_VER;
        buf[5] = self.kind;
        let eff_ext_act =
            (self.ext_action_flags & EXT_ACT_MASK) | ext_action_flags_from_header_flags(self.flags);
        let wire_flags = apply_ext_action_flags_to_header_flags(self.flags, eff_ext_act);
        buf[6..8].copy_from_slice(&wire_flags.to_le_bytes());
        buf[8..12].copy_from_slice(&self.peer_id.to_le_bytes());

        let name_b = truncate_utf8_bytes(self.name.trim(), 12);
        buf[12..12 + name_b.len()].copy_from_slice(name_b);

        buf[24..32].copy_from_slice(&self.ped_model.to_le_bytes());
        for i in 0..3 {
            buf[32 + i * 4..36 + i * 4].copy_from_slice(&self.pos[i].to_le_bytes());
            buf[44 + i * 4..48 + i * 4].copy_from_slice(&self.vel[i].to_le_bytes());
            buf[68 + i * 4..72 + i * 4].copy_from_slice(&self.veh_pos[i].to_le_bytes());
        }
        buf[56..60].copy_from_slice(&self.heading_deg.to_le_bytes());
        buf[60..68].copy_from_slice(&self.veh_model.to_le_bytes());
        buf[80..84].copy_from_slice(&self.veh_heading_deg.to_le_bytes());
        buf[84..88].copy_from_slice(&self.weapon_hash.to_le_bytes());
        buf[88..92].copy_from_slice(&self.weather_id.to_le_bytes());
        buf[92] = self.hour.min(23);
        buf[93] = self.minute.min(59);
        buf[94..96].copy_from_slice(&self.seq.to_le_bytes());

        buf[96..98].copy_from_slice(&quantize_angle_i16(self.veh_pitch_deg).to_le_bytes());
        buf[98..100].copy_from_slice(&quantize_angle_i16(self.veh_roll_deg).to_le_bytes());
        buf[100..103].copy_from_slice(&self.veh_rgb);
        buf[103] = self.seat_idx.clamp(-1, 7) as u8;
        buf[104..108].copy_from_slice(&self.ride_host_peer_id.to_le_bytes());
        buf[108..110].copy_from_slice(&self.action_flags.to_le_bytes());
        buf[110] = self.health_pct.min(100);
        buf[111] = u8::from(self.has_veh_rgb);
        for i in 0..3 {
            buf[112 + i * 4..116 + i * 4].copy_from_slice(&self.aim_pos[i].to_le_bytes());
        }
        buf[124..128].copy_from_slice(&self.tx_stamp_ms.to_le_bytes());

        // v3 extension block (bytes 128..160)
        buf[128] = self.platform.as_u8();
        buf[129] = self.stance.min(STANCE_PRONE);
        buf[130..132].copy_from_slice(&quantize_rad_i16(self.veh_steer_rad).to_le_bytes());
        buf[132] = self.veh_throttle_brake as u8;
        buf[133] = self.protag_slot.min(2);
        let eff_door_mask =
            (self.door_mask & DOOR_MASK_ALL) | door_mask_from_veh_flags(self.veh_flags);
        let eff_veh_flags = apply_door_mask_to_veh_flags(self.veh_flags, eff_door_mask);
        buf[134..136].copy_from_slice(&eff_veh_flags.to_le_bytes());
        buf[136] = self.armor_pct.min(100);
        buf[137] = self.wanted_level.min(6);
        buf[138..140].copy_from_slice(&self.state_bag_rev.to_le_bytes());
        buf[140..144].copy_from_slice(&self.walk_arch_hash.to_le_bytes());
        buf[144..150].copy_from_slice(self.room_code.as_bytes());
        buf[150..152].copy_from_slice(&quantize_rate_i16(self.veh_yaw_rate_deg_s).to_le_bytes());
        for i in 0..3 {
            buf[152 + i * 2..154 + i * 2]
                .copy_from_slice(&quantize_vel_i16(self.ragdoll_vel[i]).to_le_bytes());
        }
        buf[158] = eff_door_mask;
        buf[159] = self.tire_burst_mask;
        buf
    }

    /// Decodes a 160-byte `MYCP` v3 state packet, rejecting invalid magic/version/NaN coordinates.
    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < COOP_STATE_PACKET_SIZE || buf.len() > MAX_UDP_PAYLOAD {
            return None;
        }
        if buf[0..4] != COOP_MAGIC || buf[4] != COOP_PROTO_VER {
            return None;
        }
        let kind = buf[5];
        if kind != PKT_HELLO && kind != PKT_STATE && kind != PKT_BYE {
            return None;
        }
        let mut r = WireReader::new(&buf[6..COOP_STATE_PACKET_SIZE]);
        let wire_flags = r.read_u16()?;
        let ext_action_flags = ext_action_flags_from_header_flags(wire_flags);
        let flags = wire_flags & HEADER_SESSION_FLAGS_MASK;
        let peer_id = r.read_u32()?;
        let raw_name = r.read_utf8_trimmed(12)?;
        let ped_model = r.read_u64()?;
        let pos = r.read_f32x3()?;
        let vel = r.read_f32x3()?;
        let heading_deg = r.read_f32()?;
        let veh_model = r.read_u64()?;
        let veh_pos = r.read_f32x3()?;
        let veh_heading_deg = r.read_f32()?;
        let weapon_hash = r.read_u32()?;
        let weather_id = r.read_i32()?;
        let hour = r.read_u8()?.min(23);
        let minute = r.read_u8()?.min(59);
        let seq = r.read_u16()?;

        let veh_pitch_deg = dequantize_angle_i16(r.read_i16()?);
        let veh_roll_deg = dequantize_angle_i16(r.read_i16()?);
        let veh_rgb = r.read_fixed::<3>()?;
        let seat_idx = r.read_i8()?.clamp(-1, 7);
        let ride_host_peer_id = r.read_u32()?;
        let action_flags = r.read_u16()?;
        let health_pct = r.read_u8()?.min(100);
        let has_veh_rgb = r.read_u8()? != 0;
        let aim_pos = r.read_f32x3()?;
        let tx_stamp_ms = r.read_u32()?;

        // v3 extension block
        let platform = PlatformTag::from_u8(r.read_u8()?);
        let stance = r.read_u8()?.min(STANCE_PRONE);
        let veh_steer_rad = dequantize_rad_i16(r.read_i16()?);
        let veh_throttle_brake = r.read_i8()?;
        let protag_slot = r.read_u8()?.min(2);
        let veh_flags = r.read_u16()?;
        let armor_pct = r.read_u8()?.min(100);
        let wanted_level = r.read_u8()?.min(6);
        let state_bag_rev = r.read_u16()?;
        let walk_arch_hash = r.read_u32()?;
        let raw_code = r.read_fixed::<6>()?;
        let room_code = if raw_code == [0u8; 6] {
            RoomCode::ZERO
        } else {
            RoomCode::from_raw(raw_code)?
        };
        let veh_yaw_rate_deg_s = dequantize_rate_i16(r.read_i16()?);
        let ragdoll_vel = [
            dequantize_vel_i16(r.read_i16()?),
            dequantize_vel_i16(r.read_i16()?),
            dequantize_vel_i16(r.read_i16()?),
        ];
        let raw_door_mask = r.read_u8()? & DOOR_MASK_ALL;
        let tire_burst_mask = r.read_u8()?;
        let door_mask = raw_door_mask | door_mask_from_veh_flags(veh_flags);
        let veh_flags = apply_door_mask_to_veh_flags(veh_flags, door_mask);

        if !is_valid_pos3(pos)
            || !is_valid_vel3(vel)
            || !heading_deg.is_finite()
            || !is_valid_pos3(veh_pos)
            || !veh_heading_deg.is_finite()
            || !is_valid_pos3(aim_pos)
        {
            return None;
        }

        Some(Self {
            kind,
            flags,
            peer_id,
            name: if raw_name.is_empty() {
                String::from("Peer")
            } else {
                raw_name
            },
            ped_model,
            pos,
            vel,
            heading_deg,
            veh_model,
            veh_pos,
            veh_heading_deg,
            weapon_hash,
            weather_id,
            hour,
            minute,
            seq,
            veh_pitch_deg,
            veh_roll_deg,
            veh_rgb,
            has_veh_rgb,
            seat_idx,
            ride_host_peer_id,
            action_flags,
            health_pct,
            aim_pos,
            tx_stamp_ms,
            platform,
            stance,
            veh_steer_rad,
            veh_throttle_brake,
            protag_slot,
            veh_flags,
            armor_pct,
            wanted_level,
            state_bag_rev,
            walk_arch_hash,
            room_code,
            veh_yaw_rate_deg_s,
            ragdoll_vel,
            door_mask,
            tire_burst_mask,
            ext_action_flags,
        })
    }
}

/// Discrete event payload carried by `PKT_EVENT` (4).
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
    /// `v4.1.5` Delta-gated vehicle destruction, lights, fire/wrecked & repair sync (`10` B payload).
    VehDamage {
        net_ent_id: u32,
        doors_broken_mask: u8,
        doors_open_mask: u8,
        windows_broken_mask: u8,
        lights_state_mask: u8,
        tire_burst_mask: u8,
        damage_flags: u8,
    },
    /// `v4.1.5` Driver-Is-Always-Owner vehicle network-ID claim / release (`19` B payload).
    VehOwnership {
        veh_net_id: u64,
        owner_peer_id: u32,
        epoch: u32,
        seat_mask: u16,
        flags: u8,
    },
    /// `v4.2.0` Dedicated Server -> Client notification toast (`EVT_SERVER_NOTIFY = 21`).
    ServerNotify {
        title: String,
        body: String,
    },
    /// `v4.2.0` Dedicated Server -> Client authoritative teleport (`EVT_SERVER_TELEPORT = 22`).
    ServerTeleport {
        pos: [f32; 3],
    },
    /// `v4.2.0` Dedicated Server -> Client world weather & time override (`EVT_SERVER_WORLD_STATE = 23`).
    /// Negative fields (`< 0`) mean "leave unchanged".
    ServerWorldState {
        weather_idx: i16,
        hour: i8,
        minute: i8,
    },
    /// `v4.2.0` Dedicated Server -> Client vehicle spawn command (`EVT_SERVER_SPAWN_VEH = 24`).
    ServerSpawnVeh {
        model_hash: u32,
        pos: [f32; 3],
        heading_deg: f32,
    },
    /// `v4.2.0` Dedicated Server -> Client cash & bank balance sync (`EVT_SERVER_SET_CASH = 25`).
    ServerSetCash {
        cash: i64,
        bank: i64,
    },
    /// `v4.2.6` Dedicated Server -> Client World-Sync authority & admin privilege grant (`EVT_WORLD_SYNC_AUTHORITY = 26`).
    WorldSyncAuthority {
        authority_peer_id: u32,
        is_admin: bool,
    },
    /// `v4.2.6` Guest -> Authority mission vehicle seat claim (`EVT_MISSION_VEH_CLAIM = 27`).
    MissionVehClaim {
        ws_net_id: u32,
        seat_idx: i8,
    },
    /// `v4.2.6` Guest -> Authority synced world/mission vehicle damage report (`EVT_WORLD_VEH_DAMAGE = 28`).
    WorldVehDamage {
        ws_net_id: u32,
        hp_delta: f32,
        flags: u8,
    },
    /// `v4.2.6` Direct LAN Host -> Peer kick/ban notice (`EVT_PEER_KICKED = 29`).
    PeerKicked {
        target_peer_id: u32,
        banned: bool,
    },
}

/// Compact, copyable `v4.1.5` vehicle destruction/lights/fire/repair state matching `EVT_VEH_DAMAGE = 17`.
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
    /// Returns `true` when any physical destruction / hazard bit is set (broken door/window/light,
    /// burst tire, on fire, wrecked, or smoking engine).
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

    /// Returns a normalized comparison key ignoring the transient `VEH_DMG_FLAG_REPAIRED` pulse bit.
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

/// Returns newly-set bits (`incoming & !already_applied`) masked by `valid_mask`, ensuring
/// one-shot destructive actions (`veh_door_break`, `veh_wheel_burst`, wreck explosion) never
/// fire twice on repeated or reordered UDP packets.
#[inline]
pub const fn newly_set_damage_bits(already_applied: u8, incoming: u8, valid_mask: u8) -> u8 {
    (incoming & valid_mask) & !already_applied
}

/// Returns `true` only on a genuine rising-edge repair transition (prevents reordered UDP
/// packets from re-triggering `repair_vehicle_preserving_paint` on already-pristine cars).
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

/// Decoded `PKT_EVENT` (4) datagram.
#[derive(Clone, Debug, PartialEq)]
pub struct CoopEvent {
    pub peer_id: u32,
    pub kind: CoopEventKind,
}

impl CoopEvent {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(80);
        w.write_bytes(&COOP_MAGIC);
        w.write_u8(COOP_PROTO_VER);
        w.write_u8(PKT_EVENT);
        w.write_u8(0); // [6] evt_kind
        w.write_u8(0); // [7] payload_len
        w.write_u32(self.peer_id);
        match &self.kind {
            CoopEventKind::WeaponShot {
                start,
                end,
                weapon_hash,
            } => {
                w.patch_u8(6, EVT_WEAPON_SHOT);
                w.write_f32x3(*start);
                w.write_f32x3(*end);
                w.write_u32(*weapon_hash);
            }
            CoopEventKind::Explosion { pos, tag } => {
                w.patch_u8(6, EVT_EXPLOSION);
                w.write_f32x3(*pos);
                w.write_u32(*tag);
            }
            CoopEventKind::QuickChat { sender, text } => {
                w.patch_u8(6, EVT_QUICK_CHAT);
                let s_b = truncate_utf8_bytes(sender.trim(), 12);
                let t_b = truncate_utf8_bytes(text.trim(), 48);
                w.write_u8(s_b.len() as u8);
                w.write_bytes(s_b);
                w.write_bytes(t_b);
            }
            CoopEventKind::TeleportInvite { pos } => {
                w.patch_u8(6, EVT_TELEPORT_INVITE);
                w.write_f32x3(*pos);
            }
            CoopEventKind::DamageHit {
                target_peer_id,
                damage,
                weapon_hash,
                bone_tag,
                lethal,
            } => {
                w.patch_u8(6, EVT_DAMAGE_HIT);
                w.write_u32(*target_peer_id);
                w.write_f32(*damage);
                w.write_u32(*weapon_hash);
                w.write_u16(*bone_tag);
                w.write_u8(u8::from(*lethal));
            }
            CoopEventKind::EmoteTrigger { anim_id } => {
                w.patch_u8(6, EVT_EMOTE_TRIGGER);
                w.write_u16(*anim_id);
            }
            CoopEventKind::SummonAll { pos } => {
                w.patch_u8(6, EVT_SUMMON_ALL);
                w.write_f32x3(*pos);
            }
            CoopEventKind::WorldNpcDamage {
                net_ent_id,
                damage,
                weapon_hash,
                lethal,
            } => {
                w.patch_u8(6, EVT_WORLD_NPC_DAMAGE);
                w.write_u32(*net_ent_id);
                w.write_f32(damage.clamp(0.0, 10_000.0));
                w.write_u32(*weapon_hash);
                w.write_u8(u8::from(*lethal));
            }
            CoopEventKind::WorldNpcCombatState {
                net_ent_id,
                weapon_hash,
                health_pct,
                flags,
                outfit_hash,
            } => {
                w.patch_u8(6, EVT_WORLD_NPC_COMBAT_STATE);
                w.write_u32(*net_ent_id);
                w.write_u32(*weapon_hash);
                w.write_u8((*health_pct).min(100));
                w.write_u8(*flags);
                if *outfit_hash != 0 {
                    w.write_u32(*outfit_hash);
                }
            }
            CoopEventKind::CutsceneStart {
                scene_hash,
                playback_list_hash,
                time_ms,
                origin,
                yaw_deg,
            } => {
                w.patch_u8(6, EVT_CUTSCENE_START);
                w.write_u32(*scene_hash);
                w.write_u32(*playback_list_hash);
                w.write_u32(*time_ms);
                w.write_f32x3(*origin);
                w.write_f32(if yaw_deg.is_finite() { *yaw_deg } else { 0.0 });
            }
            CoopEventKind::CutsceneSync {
                scene_hash,
                time_ms,
            } => {
                w.patch_u8(6, EVT_CUTSCENE_SYNC);
                w.write_u32(*scene_hash);
                w.write_u32(*time_ms);
            }
            CoopEventKind::CutsceneEnd { scene_hash } => {
                w.patch_u8(6, EVT_CUTSCENE_END);
                w.write_u32(*scene_hash);
            }
            CoopEventKind::VehRadio {
                station_hash,
                veh_net_id,
            } => {
                w.patch_u8(6, EVT_VEH_RADIO);
                w.write_u32(*station_hash);
                w.write_u32(*veh_net_id);
            }
            CoopEventKind::Gunshot {
                origin,
                target,
                weapon_hash,
                damage,
            } => {
                w.patch_u8(6, EVT_GUNSHOT);
                w.write_f32x3(*origin);
                w.write_f32x3(*target);
                w.write_u32(*weapon_hash);
                let dmg = if damage.is_finite() {
                    damage.clamp(0.0, 10_000.0)
                } else {
                    0.0
                };
                w.write_f32(dmg);
            }
            CoopEventKind::ExplosionEx {
                pos,
                explosion_tag,
                dmg_scale,
            } => {
                w.patch_u8(6, EVT_EXPLOSION_EX);
                w.write_f32x3(*pos);
                w.write_i32((*explosion_tag).clamp(-1, 255));
                let scale = if dmg_scale.is_finite() {
                    dmg_scale.clamp(0.0, 10.0)
                } else {
                    1.0
                };
                w.write_f32(scale);
            }
            CoopEventKind::MissionObjective {
                mission_active,
                mission_hash,
                objective_pos,
                blip_sprite,
                blip_color,
            } => {
                w.patch_u8(6, EVT_MISSION_OBJECTIVE);
                w.write_u8(u8::from(*mission_active));
                w.write_bytes(&[0u8; 3]);
                w.write_u32(*mission_hash);
                w.write_f32x3(*objective_pos);
                w.write_u32(*blip_sprite);
                w.write_u32(*blip_color);
            }
            CoopEventKind::VehDamage {
                net_ent_id,
                doors_broken_mask,
                doors_open_mask,
                windows_broken_mask,
                lights_state_mask,
                tire_burst_mask,
                damage_flags,
            } => {
                w.patch_u8(6, EVT_VEH_DAMAGE);
                w.write_u32(*net_ent_id);
                w.write_u8(*doors_broken_mask & DOOR_MASK_ALL);
                w.write_u8(*doors_open_mask & DOOR_MASK_ALL);
                w.write_u8(*windows_broken_mask);
                w.write_u8(*lights_state_mask);
                w.write_u8(*tire_burst_mask);
                w.write_u8(*damage_flags);
            }
            CoopEventKind::VehOwnership {
                veh_net_id,
                owner_peer_id,
                epoch,
                seat_mask,
                flags,
            } => {
                w.patch_u8(6, EVT_VEH_OWNERSHIP);
                w.write_u64(*veh_net_id);
                w.write_u32(*owner_peer_id);
                w.write_u32(*epoch);
                w.write_u16(*seat_mask);
                w.write_u8(*flags);
            }
            CoopEventKind::ServerNotify { title, body } => {
                w.patch_u8(6, EVT_SERVER_NOTIFY);
                let tb = truncate_utf8_bytes(title.trim(), MAX_SERVER_NOTIFY_TITLE_BYTES);
                let bb = truncate_utf8_bytes(body.trim(), MAX_SERVER_NOTIFY_BODY_BYTES);
                w.write_u8(tb.len() as u8);
                w.write_u8(bb.len() as u8);
                w.write_bytes(tb);
                w.write_bytes(bb);
            }
            CoopEventKind::ServerTeleport { pos } => {
                w.patch_u8(6, EVT_SERVER_TELEPORT);
                w.write_f32x3(*pos);
            }
            CoopEventKind::ServerWorldState {
                weather_idx,
                hour,
                minute,
            } => {
                w.patch_u8(6, EVT_SERVER_WORLD_STATE);
                w.write_i16((*weather_idx).clamp(-1, 32));
                w.write_i8((*hour).clamp(-1, 23));
                w.write_i8((*minute).clamp(-1, 59));
            }
            CoopEventKind::ServerSpawnVeh {
                model_hash,
                pos,
                heading_deg,
            } => {
                w.patch_u8(6, EVT_SERVER_SPAWN_VEH);
                w.write_u32(*model_hash);
                w.write_f32x3(*pos);
                w.write_f32(if heading_deg.is_finite() {
                    *heading_deg
                } else {
                    0.0
                });
            }
            CoopEventKind::ServerSetCash { cash, bank } => {
                w.patch_u8(6, EVT_SERVER_SET_CASH);
                w.write_i64(*cash);
                w.write_i64(*bank);
            }
            CoopEventKind::WorldSyncAuthority {
                authority_peer_id,
                is_admin,
            } => {
                w.patch_u8(6, EVT_WORLD_SYNC_AUTHORITY);
                w.write_u32(*authority_peer_id);
                w.write_u8(u8::from(*is_admin));
            }
            CoopEventKind::MissionVehClaim {
                ws_net_id,
                seat_idx,
            } => {
                w.patch_u8(6, EVT_MISSION_VEH_CLAIM);
                w.write_u32(*ws_net_id);
                w.write_u8((*seat_idx).clamp(MISSION_VEH_CLAIM_RELEASE, 7) as u8);
            }
            CoopEventKind::WorldVehDamage {
                ws_net_id,
                hp_delta,
                flags,
            } => {
                w.patch_u8(6, EVT_WORLD_VEH_DAMAGE);
                w.write_u32(*ws_net_id);
                let delta = if hp_delta.is_finite() {
                    hp_delta.clamp(0.0, 100_000.0)
                } else {
                    0.0
                };
                w.write_f32(delta);
                w.write_u8(*flags);
            }
            CoopEventKind::PeerKicked {
                target_peer_id,
                banned,
            } => {
                w.patch_u8(6, EVT_PEER_KICKED);
                w.write_u32(*target_peer_id);
                w.write_u8(u8::from(*banned));
            }
        }
        let plen = w.len().saturating_sub(12).min(255) as u8;
        w.patch_u8(7, plen);
        w.into_vec()
    }

    /// `v4.2.8` Encodes `EVT_DAMAGE_HIT` with a backward-compatible trailing 2-byte `hit_seq` so
    /// high-ROF full-auto rifles/SMGs (>5 RPS) with identical `(damage, weapon_hash, bone_tag)`
    /// deduplicate UDP retransmits by `hit_seq` without dropping distinct bullets!
    pub fn encode_damage_hit_with_seq(
        peer_id: u32,
        target_peer_id: u32,
        damage: f32,
        weapon_hash: u32,
        bone_tag: u16,
        lethal: bool,
        hit_seq: u16,
    ) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(32);
        w.write_bytes(&COOP_MAGIC);
        w.write_u8(COOP_PROTO_VER);
        w.write_u8(PKT_EVENT);
        w.write_u8(EVT_DAMAGE_HIT);
        w.write_u8(if hit_seq != 0 { 17 } else { 15 });
        w.write_u32(peer_id);
        w.write_u32(target_peer_id);
        w.write_f32(damage);
        w.write_u32(weapon_hash);
        w.write_u16(bone_tag);
        w.write_u8(u8::from(lethal));
        if hit_seq != 0 {
            w.write_u16(hit_seq);
        }
        w.into_vec()
    }

    /// `v4.2.8` Extracts the optional trailing `hit_seq` from a raw `EVT_DAMAGE_HIT` datagram
    /// (`None` for legacy `v4.2.7` 15-byte payloads or non-`DamageHit` packets).
    #[inline]
    pub fn peek_damage_hit_seq(buf: &[u8]) -> Option<u16> {
        if buf.len() >= 29
            && buf[0..4] == COOP_MAGIC
            && buf[4] == COOP_PROTO_VER
            && buf[5] == PKT_EVENT
            && buf[6] == EVT_DAMAGE_HIT
            && buf[7] >= 17
        {
            let seq = u16::from_le_bytes([buf[27], buf[28]]);
            (seq != 0).then_some(seq)
        } else {
            None
        }
    }

    /// `v4.3.0` Encodes `EVT_WORLD_NPC_DAMAGE` with a backward-compatible trailing 2-byte `hit_seq`
    /// so full-auto rifle/SMG hits with identical `(net_ent_id, damage, weapon_hash)` deduplicate
    /// UDP retransmits by `(peer_id, hit_seq)` without dropping distinct bullets!
    pub fn encode_world_npc_damage_with_seq(
        peer_id: u32,
        net_ent_id: u32,
        damage: f32,
        weapon_hash: u32,
        lethal: bool,
        hit_seq: u16,
    ) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(28);
        w.write_bytes(&COOP_MAGIC);
        w.write_u8(COOP_PROTO_VER);
        w.write_u8(PKT_EVENT);
        w.write_u8(EVT_WORLD_NPC_DAMAGE);
        w.write_u8(if hit_seq != 0 { 15 } else { 13 });
        w.write_u32(peer_id);
        w.write_u32(net_ent_id);
        let dmg = if damage.is_finite() {
            damage.clamp(0.0, 10_000.0)
        } else {
            0.0
        };
        w.write_f32(dmg);
        w.write_u32(weapon_hash);
        w.write_u8(u8::from(lethal));
        if hit_seq != 0 {
            w.write_u16(hit_seq);
        }
        w.into_vec()
    }

    /// `v4.3.0` Extracts the optional trailing `hit_seq` from a raw `EVT_WORLD_NPC_DAMAGE` datagram
    /// (`None` for pre-v4.3.0 13-byte payloads or non-`WorldNpcDamage` packets).
    #[inline]
    pub fn peek_world_npc_damage_seq(buf: &[u8]) -> Option<u16> {
        if buf.len() >= 27
            && buf[0..4] == COOP_MAGIC
            && buf[4] == COOP_PROTO_VER
            && buf[5] == PKT_EVENT
            && buf[6] == EVT_WORLD_NPC_DAMAGE
            && buf[7] >= 15
        {
            let seq = u16::from_le_bytes([buf[25], buf[26]]);
            (seq != 0).then_some(seq)
        } else {
            None
        }
    }

    /// `v4.3.0` Encodes `EVT_CUTSCENE_SYNC` with backward-compatible trailing self-healing
    /// `(playback_list_hash, origin, yaw_deg)` (`28` B payload vs legacy `8` B) so a Guest that
    /// missed `EVT_CUTSCENE_START` recovers with exact origin/yaw/playback list instead of zeros!
    pub fn encode_cutscene_sync_full(
        peer_id: u32,
        scene_hash: u32,
        time_ms: u32,
        playback_list_hash: u32,
        origin: [f32; 3],
        yaw_deg: f32,
    ) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(40);
        w.write_bytes(&COOP_MAGIC);
        w.write_u8(COOP_PROTO_VER);
        w.write_u8(PKT_EVENT);
        w.write_u8(EVT_CUTSCENE_SYNC);
        w.write_u8(28);
        w.write_u32(peer_id);
        w.write_u32(scene_hash);
        w.write_u32(time_ms);
        w.write_u32(playback_list_hash);
        let safe_origin = if is_valid_pos3(origin) { origin } else { [0.0; 3] };
        w.write_f32x3(safe_origin);
        w.write_f32(if yaw_deg.is_finite() { yaw_deg } else { 0.0 });
        w.into_vec()
    }

    /// `v4.3.0` Extracts the optional trailing `(playback_list_hash, origin, yaw_deg)` self-heal
    /// payload from a raw `EVT_CUTSCENE_SYNC` datagram (`None` for legacy 8-byte payloads).
    #[inline]
    pub fn peek_cutscene_sync_ext(buf: &[u8]) -> Option<(u32, [f32; 3], f32)> {
        if buf.len() >= 40
            && buf[0..4] == COOP_MAGIC
            && buf[4] == COOP_PROTO_VER
            && buf[5] == PKT_EVENT
            && buf[6] == EVT_CUTSCENE_SYNC
            && buf[7] >= 28
        {
            let playback_list_hash = u32::from_le_bytes([buf[20], buf[21], buf[22], buf[23]]);
            let ox = f32::from_le_bytes([buf[24], buf[25], buf[26], buf[27]]);
            let oy = f32::from_le_bytes([buf[28], buf[29], buf[30], buf[31]]);
            let oz = f32::from_le_bytes([buf[32], buf[33], buf[34], buf[35]]);
            let yaw_deg = f32::from_le_bytes([buf[36], buf[37], buf[38], buf[39]]);
            let origin = [ox, oy, oz];
            if is_valid_pos3(origin) && yaw_deg.is_finite() {
                return Some((playback_list_hash, origin, yaw_deg));
            }
        }
        None
    }

    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 12
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != COOP_MAGIC
            || buf[4] != COOP_PROTO_VER
            || buf[5] != PKT_EVENT
        {
            return None;
        }
        let evt_kind = buf[6];
        let payload_len = usize::from(buf[7]);
        if buf.len() < 12 + payload_len {
            return None;
        }
        let peer_id = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
        let mut r = WireReader::new(&buf[12..12 + payload_len]);
        let kind = match evt_kind {
            EVT_WEAPON_SHOT => {
                let start = r.read_f32x3()?;
                let end = r.read_f32x3()?;
                let weapon_hash = r.read_u32()?;
                if !is_valid_pos3(start) || !is_valid_pos3(end) {
                    return None;
                }
                CoopEventKind::WeaponShot {
                    start,
                    end,
                    weapon_hash,
                }
            }
            EVT_EXPLOSION => {
                let pos = r.read_f32x3()?;
                let tag = r.read_u32()?;
                if !is_valid_pos3(pos) {
                    return None;
                }
                CoopEventKind::Explosion { pos, tag }
            }
            EVT_QUICK_CHAT => {
                let slen = usize::from(r.read_u8()?).min(12);
                let sender = r.read_utf8_trimmed(slen)?;
                let rem = r.remaining();
                let text = r.read_utf8_trimmed(rem)?;
                if text.is_empty() {
                    return None;
                }
                CoopEventKind::QuickChat {
                    sender: if sender.is_empty() {
                        String::from("Peer")
                    } else {
                        sender
                    },
                    text,
                }
            }
            EVT_TELEPORT_INVITE => {
                let pos = r.read_f32x3()?;
                if !is_valid_pos3(pos) {
                    return None;
                }
                CoopEventKind::TeleportInvite { pos }
            }
            EVT_DAMAGE_HIT => {
                let target_peer_id = r.read_u32()?;
                let damage = r.read_f32()?;
                let weapon_hash = r.read_u32()?;
                let bone_tag = r.read_u16()?;
                let lethal = r.read_u8()? != 0;
                if !damage.is_finite() || !(0.0..=10_000.0).contains(&damage) {
                    return None;
                }
                CoopEventKind::DamageHit {
                    target_peer_id,
                    damage,
                    weapon_hash,
                    bone_tag,
                    lethal,
                }
            }
            EVT_EMOTE_TRIGGER => {
                let anim_id = r.read_u16()?;
                CoopEventKind::EmoteTrigger { anim_id }
            }
            EVT_SUMMON_ALL => {
                let pos = r.read_f32x3()?;
                if !is_valid_pos3(pos) {
                    return None;
                }
                CoopEventKind::SummonAll { pos }
            }
            EVT_WORLD_NPC_DAMAGE => {
                let net_ent_id = r.read_u32()?;
                let damage = r.read_f32()?;
                let weapon_hash = r.read_u32()?;
                let lethal = r.read_u8()? != 0;
                if net_ent_id == 0 || !damage.is_finite() || !(0.0..=10_000.0).contains(&damage) {
                    return None;
                }
                CoopEventKind::WorldNpcDamage {
                    net_ent_id,
                    damage,
                    weapon_hash,
                    lethal,
                }
            }
            EVT_WORLD_NPC_COMBAT_STATE => {
                let net_ent_id = r.read_u32()?;
                let weapon_hash = r.read_u32()?;
                let health_pct = r.read_u8()?.min(100);
                let flags = r.read_u8()?;
                let outfit_hash = r.read_u32().unwrap_or(0);
                if net_ent_id == 0 {
                    return None;
                }
                CoopEventKind::WorldNpcCombatState {
                    net_ent_id,
                    weapon_hash,
                    health_pct,
                    flags,
                    outfit_hash,
                }
            }
            EVT_CUTSCENE_START => {
                let scene_hash = r.read_u32()?;
                let playback_list_hash = r.read_u32()?;
                let time_ms = r.read_u32()?;
                let origin = r.read_f32x3()?;
                let yaw_deg = r.read_f32()?;
                if scene_hash == 0 || !is_valid_pos3(origin) || !yaw_deg.is_finite() {
                    return None;
                }
                CoopEventKind::CutsceneStart {
                    scene_hash,
                    playback_list_hash,
                    time_ms,
                    origin,
                    yaw_deg,
                }
            }
            EVT_CUTSCENE_SYNC => {
                let scene_hash = r.read_u32()?;
                let time_ms = r.read_u32()?;
                if scene_hash == 0 {
                    return None;
                }
                CoopEventKind::CutsceneSync {
                    scene_hash,
                    time_ms,
                }
            }
            EVT_CUTSCENE_END => {
                let scene_hash = r.read_u32()?;
                if scene_hash == 0 {
                    return None;
                }
                CoopEventKind::CutsceneEnd { scene_hash }
            }
            EVT_VEH_RADIO => {
                let station_hash = r.read_u32()?;
                let veh_net_id = r.read_u32()?;
                CoopEventKind::VehRadio {
                    station_hash,
                    veh_net_id,
                }
            }
            EVT_GUNSHOT => {
                let origin = r.read_f32x3()?;
                let target = r.read_f32x3()?;
                let weapon_hash = r.read_u32()?;
                let damage = r.read_f32()?;
                if !is_valid_pos3(origin)
                    || !is_valid_pos3(target)
                    || !damage.is_finite()
                    || !(0.0..=10_000.0).contains(&damage)
                {
                    return None;
                }
                CoopEventKind::Gunshot {
                    origin,
                    target,
                    weapon_hash,
                    damage,
                }
            }
            EVT_EXPLOSION_EX => {
                let pos = r.read_f32x3()?;
                let explosion_tag = r.read_i32()?;
                let dmg_scale = r.read_f32()?;
                if !is_valid_pos3(pos)
                    || !(-1..=255).contains(&explosion_tag)
                    || !dmg_scale.is_finite()
                    || !(0.0..=10.0).contains(&dmg_scale)
                {
                    return None;
                }
                CoopEventKind::ExplosionEx {
                    pos,
                    explosion_tag,
                    dmg_scale,
                }
            }
            EVT_MISSION_OBJECTIVE => {
                let mission_active = r.read_u8()? != 0;
                let _pad = r.read_fixed::<3>()?;
                let mission_hash = r.read_u32()?;
                let objective_pos = r.read_f32x3()?;
                let blip_sprite = r.read_u32()?;
                let blip_color = r.read_u32()?;
                if !is_valid_pos3(objective_pos) {
                    return None;
                }
                CoopEventKind::MissionObjective {
                    mission_active,
                    mission_hash,
                    objective_pos,
                    blip_sprite,
                    blip_color,
                }
            }
            EVT_VEH_DAMAGE => {
                let net_ent_id = r.read_u32()?;
                let doors_broken_mask = r.read_u8()? & DOOR_MASK_ALL;
                let doors_open_mask = r.read_u8()? & DOOR_MASK_ALL;
                let windows_broken_mask = r.read_u8()?;
                let lights_state_mask = r.read_u8()?;
                let tire_burst_mask = r.read_u8()?;
                let damage_flags = r.read_u8()?;
                CoopEventKind::VehDamage {
                    net_ent_id,
                    doors_broken_mask,
                    doors_open_mask,
                    windows_broken_mask,
                    lights_state_mask,
                    tire_burst_mask,
                    damage_flags,
                }
            }
            EVT_VEH_OWNERSHIP => {
                let veh_net_id = r.read_u64()?;
                let owner_peer_id = r.read_u32()?;
                let epoch = r.read_u32()?;
                let seat_mask = r.read_u16()?;
                let flags = r.read_u8()?;
                if veh_net_id == 0 {
                    return None;
                }
                CoopEventKind::VehOwnership {
                    veh_net_id,
                    owner_peer_id,
                    epoch,
                    seat_mask,
                    flags,
                }
            }
            EVT_SERVER_NOTIFY => {
                let tlen = usize::from(r.read_u8()?);
                let blen = usize::from(r.read_u8()?);
                if tlen > MAX_SERVER_NOTIFY_TITLE_BYTES || blen > MAX_SERVER_NOTIFY_BODY_BYTES {
                    return None;
                }
                let title = r.read_utf8_trimmed(tlen)?;
                let body = r.read_utf8_trimmed(blen)?;
                if title.is_empty() && body.is_empty() {
                    return None;
                }
                CoopEventKind::ServerNotify { title, body }
            }
            EVT_SERVER_TELEPORT => {
                let pos = r.read_f32x3()?;
                if !is_valid_pos3(pos) {
                    return None;
                }
                CoopEventKind::ServerTeleport { pos }
            }
            EVT_SERVER_WORLD_STATE => {
                let weather_idx = r.read_i16()?;
                let hour = r.read_i8()?;
                let minute = r.read_i8()?;
                if !(-1..=32).contains(&weather_idx)
                    || !(-1..=23).contains(&hour)
                    || !(-1..=59).contains(&minute)
                {
                    return None;
                }
                CoopEventKind::ServerWorldState {
                    weather_idx,
                    hour,
                    minute,
                }
            }
            EVT_SERVER_SPAWN_VEH => {
                let model_hash = r.read_u32()?;
                let pos = r.read_f32x3()?;
                let heading_deg = r.read_f32()?;
                if model_hash == 0 || !is_valid_pos3(pos) || !heading_deg.is_finite() {
                    return None;
                }
                CoopEventKind::ServerSpawnVeh {
                    model_hash,
                    pos,
                    heading_deg,
                }
            }
            EVT_SERVER_SET_CASH => {
                let cash = r.read_i64()?;
                let bank = r.read_i64()?;
                CoopEventKind::ServerSetCash { cash, bank }
            }
            EVT_WORLD_SYNC_AUTHORITY => {
                let authority_peer_id = r.read_u32()?;
                let is_admin = r.read_u8()? != 0;
                CoopEventKind::WorldSyncAuthority {
                    authority_peer_id,
                    is_admin,
                }
            }
            EVT_MISSION_VEH_CLAIM => {
                let ws_net_id = r.read_u32()?;
                let seat_idx = r.read_i8()?.clamp(MISSION_VEH_CLAIM_RELEASE, 7);
                if ws_net_id == 0 {
                    return None;
                }
                CoopEventKind::MissionVehClaim {
                    ws_net_id,
                    seat_idx,
                }
            }
            EVT_WORLD_VEH_DAMAGE => {
                let ws_net_id = r.read_u32()?;
                let hp_delta = r.read_f32()?;
                let flags = r.read_u8()?;
                if ws_net_id == 0
                    || !hp_delta.is_finite()
                    || !(0.0..=100_000.0).contains(&hp_delta)
                {
                    return None;
                }
                CoopEventKind::WorldVehDamage {
                    ws_net_id,
                    hp_delta,
                    flags,
                }
            }
            EVT_PEER_KICKED => {
                let target_peer_id = r.read_u32()?;
                let banned = r.read_u8()? != 0;
                if target_peer_id == 0 {
                    return None;
                }
                CoopEventKind::PeerKicked {
                    target_peer_id,
                    banned,
                }
            }
            _ => return None,
        };
        Some(Self { peer_id, kind })
    }
}

/// Compact Host-authoritative proximity traffic / NPC snapshot entry (`32` bytes base + optional
/// backward-compatible `1`-byte `flags` trailer when any entry carries `WORLD_ENT_FLAG_MISSION`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldSyncEntity {
    pub net_id: u32,
    pub is_veh: bool,
    pub model_hash: u64,
    pub pos: [f32; 3],
    pub heading_deg: f32,
    pub vel: [f32; 3],
    /// Stage 2 (`v4.0.0`) entity flags (`WORLD_ENT_FLAG_MISSION = 1 << 7` for `CGameScriptHandler` mission actors/cars).
    pub flags: u8,
}

impl WorldSyncEntity {
    /// Returns `true` when this entity carries `WORLD_ENT_FLAG_MISSION`.
    #[inline]
    pub const fn is_mission(self) -> bool {
        (self.flags & WORLD_ENT_FLAG_MISSION) != 0
    }

    /// Returns `true` when this synced traffic vehicle has an active driver NPC.
    #[inline]
    pub const fn has_driver(self) -> bool {
        (self.flags & WORLD_ENT_FLAG_HAS_DRIVER) != 0
    }

    /// Returns `true` when this synced traffic vehicle is driven by a law-enforcement NPC.
    #[inline]
    pub const fn has_cop_driver(self) -> bool {
        (self.flags & WORLD_ENT_FLAG_COP_DRIVER) != 0
    }
}

/// Host-side NPC candidate with mission/combat/weapon/health metadata for priority selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldSyncPedCandidate {
    pub entity: WorldSyncEntity,
    pub dist_m: f32,
    pub flags: u8,
    pub weapon_hash: u32,
    pub health_pct: u8,
    pub outfit_hash: u32,
}

/// Priority score for Host `PKT_WORLD_SYNC` NPC selection (`<= 100 m`).
/// Strictly ranks alive **mission / hostile / in-combat / armed** NPCs ahead of random unarmed
/// sidewalk pedestrians so Co-Op partners always see and fight the Host's mission enemies!
/// Exact parity with `mycp_score_world_sync_ped_priority` in `include/karma_mp_proto.h`.
#[inline]
pub fn score_world_sync_ped_priority(
    dist_m: f32,
    flags: u8,
    weapon_hash: u32,
    health_pct: u8,
) -> i32 {
    if !dist_m.is_finite() || dist_m < 0.0 || dist_m > WORLD_SYNC_MAX_DIST_M {
        return -1_000_000;
    }
    let dist_bonus = ((WORLD_SYNC_MAX_DIST_M - dist_m) * 10.0) as i32;
    let is_dead = (flags & WS_PED_FLAG_DEAD) != 0 || health_pct == 0;
    let mut score = dist_bonus;
    if !is_dead {
        if (flags & WS_PED_FLAG_MISSION) != 0 {
            score += 10_000;
        }
        if (flags & WS_PED_FLAG_HOSTILE) != 0 {
            score += 6_000;
        }
        if (flags & WS_PED_FLAG_IN_COMBAT) != 0 {
            score += 5_000;
        }
        if (flags & WS_PED_FLAG_ARMED) != 0 || weapon_hash != 0 {
            score += 3_000;
        }
        if (flags & WS_PED_FLAG_ALLY) != 0 {
            score += 4_000;
        }
        if (flags & WS_PED_FLAG_FIRING) != 0 {
            score += 1_500;
        }
    } else if (flags & WS_PED_FLAG_RECENT_DEATH) != 0 {
        // `v4.1.5`: Recently-killed NPC grace window — keeps freshly-dead peds above distant
        // ambient pedestrians (while staying strictly below alive mission/hostile/combat/armed
        // NPCs at `+3,000..+24,000`) so Guests reliably receive `WS_PED_FLAG_DEAD` instead of
        // watching the NPC freeze and poof out of existence!
        score += 2_000;
    } else if (flags & WS_PED_FLAG_MISSION) != 0 {
        score += 1_500;
    } else if (flags & (WS_PED_FLAG_HOSTILE | WS_PED_FLAG_IN_COMBAT)) != 0 {
        score += 400;
    } else {
        score -= 2_000;
    }
    score
}

/// Filters (`<= 100 m`, valid `model_hash` & `net_id`) and selects up to `cap` highest-priority
/// NPCs for Host `PKT_WORLD_SYNC` transmission, strictly favoring mission/hostile/combat/armed NPCs.
pub fn select_prioritized_world_sync_peds(
    candidates: &[WorldSyncPedCandidate],
    cap: usize,
) -> Vec<WorldSyncPedCandidate> {
    let limit = cap.min(WORLD_SYNC_MAX_PEDS);
    if limit == 0 || candidates.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(i32, WorldSyncPedCandidate)> = candidates
        .iter()
        .copied()
        .filter_map(|mut c| {
            if c.entity.is_veh || c.entity.model_hash == 0 || !is_valid_pos3(c.entity.pos) {
                return None;
            }
            if (c.flags & WS_PED_FLAG_MISSION) != 0 || c.entity.is_mission() {
                c.flags |= WS_PED_FLAG_MISSION;
                c.entity.flags |= WORLD_ENT_FLAG_MISSION;
            }
            let s = score_world_sync_ped_priority(c.dist_m, c.flags, c.weapon_hash, c.health_pct);
            if s <= -500_000 {
                return None;
            }
            Some((s, c))
        })
        .collect();
    scored.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then_with(|| a.dist_m.total_cmp(&b.dist_m))
            .then_with(|| a.entity.net_id.cmp(&b.entity.net_id))
    });
    scored.truncate(limit);
    scored.into_iter().map(|(_, c)| c).collect()
}

/// `PKT_WORLD_SYNC` (5) datagram carrying up to 12 vehicles + 32 peds (`<= 36` total, `<= 1164` bytes MTU-safe).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldSyncPacket {
    pub host_peer_id: u32,
    pub entities: Vec<WorldSyncEntity>,
}

impl WorldSyncPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut vehs = Vec::new();
        let mut peds = Vec::new();
        for &e in &self.entities {
            if e.is_veh {
                if vehs.len() < WORLD_SYNC_MAX_VEHS {
                    vehs.push(e);
                }
            } else if peds.len() < WORLD_SYNC_MAX_PEDS {
                peds.push(e);
            }
        }
        encode_world_sync(self.host_peer_id, &vehs, &peds)
    }

    pub fn decode(buf: &[u8]) -> Option<Self> {
        let (host_peer_id, entities) = decode_world_sync(buf)?;
        Some(Self {
            host_peer_id,
            entities,
        })
    }
}

/// Encodes an already-ordered single MTU-safe `PKT_WORLD_SYNC` chunk (`vc + pc <= 36`, `<= 1200 B`).
fn encode_world_sync_single_chunk(
    host_peer_id: u32,
    ord_vehs: &[WorldSyncEntity],
    ord_peds: &[WorldSyncEntity],
) -> Vec<u8> {
    let vc = ord_vehs.len().min(WORLD_SYNC_MAX_PER_PACKET);
    let pc = ord_peds
        .len()
        .min(WORLD_SYNC_MAX_PER_PACKET.saturating_sub(vc));
    let total = vc + pc;
    let has_any_flags = ord_vehs[..vc]
        .iter()
        .chain(ord_peds[..pc].iter())
        .any(|e| e.flags != 0);
    let cap = 12 + total * WORLD_SYNC_ENTRY_SIZE + if has_any_flags { total } else { 0 };
    let mut w = WireWriter::with_capacity(cap);
    w.write_bytes(&COOP_MAGIC);
    w.write_u8(COOP_PROTO_VER);
    w.write_u8(PKT_WORLD_SYNC);
    w.write_u8(vc as u8);
    w.write_u8(pc as u8);
    w.write_u32(host_peer_id);
    for e in ord_vehs[..vc].iter().chain(ord_peds[..pc].iter()) {
        w.write_u32(e.net_id);
        w.write_u64(e.model_hash);
        w.write_f32x3(e.pos);
        w.write_i16(quantize_angle_i16(e.heading_deg));
        w.write_i16(quantize_vel_i16(e.vel[0]));
        w.write_i16(quantize_vel_i16(e.vel[1]));
        w.write_i16(quantize_vel_i16(e.vel[2]));
    }
    if has_any_flags {
        for e in ord_vehs[..vc].iter().chain(ord_peds[..pc].iter()) {
            w.write_u8(e.flags);
        }
    }
    w.into_vec()
}

/// Encodes up to `WORLD_SYNC_MAX_PER_PACKET` (`36`) entities into ONE `PKT_WORLD_SYNC` (5) datagram
/// (`<= 1164` B legacy, `<= 1200` B with optional `total`-byte `flags` trailer when any entity has
/// `flags != 0` — 100% MTU-safe and backward-compatible with pre-v4.0.0 decoders!).
/// Strictly prioritizes `WORLD_ENT_FLAG_MISSION` vehicles & peds ahead of ambient traffic.
pub fn encode_world_sync(
    host_peer_id: u32,
    vehs: &[WorldSyncEntity],
    peds: &[WorldSyncEntity],
) -> Vec<u8> {
    let veh_limit = if peds.is_empty() {
        WORLD_SYNC_MAX_PER_PACKET
    } else {
        12
    };
    let mut ord_vehs: Vec<WorldSyncEntity> = Vec::with_capacity(vehs.len().min(veh_limit));
    for &v in vehs.iter().filter(|e| e.is_mission()) {
        if ord_vehs.len() >= veh_limit {
            break;
        }
        ord_vehs.push(v);
    }
    for &v in vehs.iter().filter(|e| !e.is_mission()) {
        if ord_vehs.len() >= veh_limit {
            break;
        }
        ord_vehs.push(v);
    }
    let max_pc = WORLD_SYNC_MAX_PER_PACKET.saturating_sub(ord_vehs.len());
    let mut ord_peds: Vec<WorldSyncEntity> = Vec::with_capacity(peds.len().min(max_pc));
    for &p in peds.iter().filter(|e| e.is_mission()) {
        if ord_peds.len() >= max_pc {
            break;
        }
        ord_peds.push(p);
    }
    for &p in peds.iter().filter(|e| !e.is_mission()) {
        if ord_peds.len() >= max_pc {
            break;
        }
        ord_peds.push(p);
    }
    encode_world_sync_single_chunk(host_peer_id, &ord_vehs, &ord_peds)
}

/// `v4.1.0` (`#1376`): Encodes up to `64` vehicles + `64` peds (`<= 128` total) into `1..=4`
/// MTU-safe `PKT_WORLD_SYNC` datagrams (`<= 36` entities / `<= 1200` B per chunk), emitting
/// exactly `1` packet whenever `vehs.len() + peds.len() <= 36` (zero overhead at default caps!).
/// Strictly orders `WORLD_ENT_FLAG_MISSION` vehicles & peds first so mission entities arrive in Chunk 0.
pub fn encode_world_sync_chunks(
    host_peer_id: u32,
    vehs: &[WorldSyncEntity],
    peds: &[WorldSyncEntity],
) -> Vec<Vec<u8>> {
    let mut ord_vehs: Vec<WorldSyncEntity> =
        Vec::with_capacity(vehs.len().min(WORLD_SYNC_MAX_VEHS));
    for &v in vehs
        .iter()
        .filter(|e| e.is_mission())
        .chain(vehs.iter().filter(|e| !e.is_mission()))
    {
        if ord_vehs.len() >= WORLD_SYNC_MAX_VEHS {
            break;
        }
        ord_vehs.push(v);
    }
    let mut ord_peds: Vec<WorldSyncEntity> =
        Vec::with_capacity(peds.len().min(WORLD_SYNC_MAX_PEDS));
    for &p in peds
        .iter()
        .filter(|e| e.is_mission())
        .chain(peds.iter().filter(|e| !e.is_mission()))
    {
        if ord_peds.len() >= WORLD_SYNC_MAX_PEDS {
            break;
        }
        ord_peds.push(p);
    }
    if ord_vehs.is_empty() && ord_peds.is_empty() {
        return alloc::vec![encode_world_sync_single_chunk(host_peer_id, &[], &[])];
    }
    let mut chunks = Vec::new();
    let mut vi = 0usize;
    let mut pi = 0usize;
    while vi < ord_vehs.len() || pi < ord_peds.len() {
        let take_v = (ord_vehs.len() - vi).min(WORLD_SYNC_MAX_PER_PACKET);
        let rem = WORLD_SYNC_MAX_PER_PACKET.saturating_sub(take_v);
        let take_p = (ord_peds.len() - pi).min(rem);
        chunks.push(encode_world_sync_single_chunk(
            host_peer_id,
            &ord_vehs[vi..vi + take_v],
            &ord_peds[pi..pi + take_p],
        ));
        vi += take_v;
        pi += take_p;
    }
    chunks
}

/// Decodes a `PKT_WORLD_SYNC` (5) datagram, validating count caps, finite coordinates, and optional
/// Stage 2 per-entity `flags` trailer (`WORLD_ENT_FLAG_MISSION`).
pub fn decode_world_sync(buf: &[u8]) -> Option<(u32, Vec<WorldSyncEntity>)> {
    if buf.len() < 12
        || buf.len() > MAX_UDP_PAYLOAD
        || buf[0..4] != COOP_MAGIC
        || buf[4] != COOP_PROTO_VER
        || buf[5] != PKT_WORLD_SYNC
    {
        return None;
    }
    let vc = usize::from(buf[6]).min(WORLD_SYNC_MAX_PER_PACKET);
    let pc = usize::from(buf[7]).min(WORLD_SYNC_MAX_PER_PACKET.saturating_sub(vc));
    let total = vc + pc;
    let base_len = 12 + total * WORLD_SYNC_ENTRY_SIZE;
    if buf.len() < base_len {
        return None;
    }
    let has_flags_trailer = total > 0 && buf.len() >= base_len + total;
    let host_peer_id = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
    let mut r = WireReader::new(&buf[12..base_len]);
    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        let net_id = r.read_u32()?;
        let model_hash = r.read_u64()?;
        let pos = r.read_f32x3()?;
        let heading_deg = dequantize_angle_i16(r.read_i16()?);
        let vel = [
            dequantize_vel_i16(r.read_i16()?),
            dequantize_vel_i16(r.read_i16()?),
            dequantize_vel_i16(r.read_i16()?),
        ];
        let flags = if has_flags_trailer {
            buf[base_len + i]
        } else {
            0
        };
        if !is_valid_pos3(pos) || model_hash == 0 {
            continue;
        }
        out.push(WorldSyncEntity {
            net_id,
            is_veh: i < vc,
            model_hash,
            pos,
            heading_deg,
            vel,
            flags,
        });
    }
    Some((host_peer_id, out))
}

/// Single equipped MetaPed wardrobe item/variation pair (`8` bytes on wire).
/// `slot_hash` carries the MetaPed variation hash (`var_hash`; backward-compatible `0` = default variation),
/// and `item_hash` carries the equipped wardrobe component/drawable hash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct OutfitSlotItem {
    pub slot_hash: u32,
    pub item_hash: u32,
}

/// Single installed custom vehicle modification slot/hash pair (`8` bytes on wire).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct VehModItem {
    pub slot_hash: u32,
    pub mod_hash: u32,
}

/// Sentinel `preset_idx` indicating no named body preset (custom/default sliders).
pub const PED_BODY_PRESET_NONE: u8 = 0xFF;
/// Version-1 optional trailing tag for `PedBodyParams` inside `BAG_PED_APPEARANCE` (`10` bytes).
pub const PED_BODY_TRAILER_V1_TAG: u8 = 0xB1;
/// `v4.2.8` Version-2 optional trailing tag inside `BAG_PED_APPEARANCE` (`17` bytes:
/// `donor_model_hash: u64`, `donor_outfit_handle: u32`, `hair_color_primary: u32`).
pub const PED_APPEARANCE_EXT_V2_TAG: u8 = 0xB2;
/// `v4.2.9` (`@usernameuserusernameuser` Sweep #200): `BagKind::PedAppearance::appearance_flags`
/// bit 0 (carried on previously-reserved byte `[17]` of `BAG_PED_APPEARANCE`, 0 extra wire bytes,
/// 100% back-compat with `v4.2.8`!) indicating the player explicitly stripped / removed clothing
/// (`Strip Me`) so remote peers strip their proxy ped even when `items` is empty or unchanged!
pub const PED_APPEARANCE_FLAG_STRIPPED: u8 = 1 << 0;

/// Compact quantized `Body & Stats` physique payload carried optionally inside `BagKind::PedAppearance`
/// (`0` extra bytes when neutral default, `10` bytes when customized; 100% `MYCP v3` backward-compatible!).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PedBodyParams {
    /// Body preset index (`0..=254`) or `PED_BODY_PRESET_NONE` (`0xFF`).
    pub preset_idx: u8,
    /// Height / uniform scale quantized `scale * 1000` (`350..=3000`, `1000` = `1.00x`).
    pub scale_q1000: u16,
    /// Body fat quantized `fat * 1000` (`-1500..=2000`, `0` = neutral).
    pub fat_q1000: i16,
    /// Body muscle quantized `muscle * 1000` (`-1000..=2000`, `0` = neutral).
    pub muscle_q1000: i16,
    /// Muscle definition quantized `muscle_def * 1000` (`0..=1500`, `0` = neutral).
    pub muscle_def_q1000: u16,
}

impl Default for PedBodyParams {
    #[inline]
    fn default() -> Self {
        Self::DEFAULT
    }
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
        let sc = if scale.is_finite() {
            scale.clamp(0.35, 3.0)
        } else {
            1.0
        };
        let fa = if fat.is_finite() {
            fat.clamp(-1.5, 2.0)
        } else {
            0.0
        };
        let mu = if muscle.is_finite() {
            muscle.clamp(-1.0, 2.0)
        } else {
            0.0
        };
        let md = if muscle_def.is_finite() {
            muscle_def.clamp(0.0, 1.5)
        } else {
            0.0
        };
        let scale_q = (crate::math_core::roundf(sc * 1000.0) as i32).clamp(350, 3000) as u16;
        let fat_q = (crate::math_core::roundf(fa * 1000.0) as i32).clamp(-1500, 2000) as i16;
        let mus_q = (crate::math_core::roundf(mu * 1000.0) as i32).clamp(-1000, 2000) as i16;
        let def_q = (crate::math_core::roundf(md * 1000.0) as i32).clamp(0, 1500) as u16;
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
    pub fn scale_f32(self) -> f32 {
        (f32::from(self.scale_q1000.clamp(350, 3000))) / 1000.0
    }

    #[inline]
    pub fn fat_f32(self) -> f32 {
        (f32::from(self.fat_q1000.clamp(-1500, 2000))) / 1000.0
    }

    #[inline]
    pub fn muscle_f32(self) -> f32 {
        (f32::from(self.muscle_q1000.clamp(-1000, 2000))) / 1000.0
    }

    #[inline]
    pub fn muscle_def_f32(self) -> f32 {
        (f32::from(self.muscle_def_q1000.clamp(0, 1500))) / 1000.0
    }
}

/// On-change delta state bag payloads carried by `PKT_STATE_BAG` (6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BagKind {
    PedAppearance {
        ped_model_hash: u64,
        outfit_hash: u32,
        walk_arch_hash: u32,
        items: Vec<OutfitSlotItem>,
        body: PedBodyParams,
        /// `v4.2.8` Optional MetaPed donor model hash (0 = none / v4.2.7 default).
        donor_model_hash: u64,
        /// `v4.2.8` Optional MetaPed donor outfit preset handle (0 = none / v4.2.7 default).
        donor_outfit_handle: u32,
        /// `v4.2.8` Optional primary hair color tint/index (0 = default / v4.2.7 default).
        hair_color_primary: u32,
        /// `v4.2.9` Appearance flags (`PED_APPEARANCE_FLAG_STRIPPED = 1 << 0`) carried in wire
        /// byte `[17]` (previously reserved `0`; 100% backward-compatible with `v4.2.8`).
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
        /// `v4.2.8` Explicit custom paint validity mask (`VEH_CUSTOM_PAINT_*` bits `0..=4`)
        /// so pitch-black `[0, 0, 0]` paint syncs cleanly without colliding with unset defaults.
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

/// Reliable-with-seq delta state bag datagram (`PKT_STATE_BAG` = 6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateBagPacket {
    pub peer_id: u32,
    pub bag_seq: u16,
    pub flags: u8,
    pub bag: BagKind,
}

impl StateBagPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(256);
        w.write_bytes(&COOP_MAGIC);
        w.write_u8(COOP_PROTO_VER);
        w.write_u8(PKT_STATE_BAG);
        w.write_u8(0); // [6] bag_kind
        w.write_u8(self.flags);
        w.write_u32(self.peer_id);
        w.write_u16(self.bag_seq);
        w.write_u16(0); // [14..16] payload_len

        match &self.bag {
            BagKind::PedAppearance {
                ped_model_hash,
                outfit_hash,
                walk_arch_hash,
                items,
                body,
                donor_model_hash,
                donor_outfit_handle,
                hair_color_primary,
                appearance_flags,
            } => {
                w.patch_u8(6, BAG_PED_APPEARANCE);
                let count = items.len().min(MAX_PED_OUTFIT_ITEMS);
                w.write_u64(*ped_model_hash);
                w.write_u32(*outfit_hash);
                w.write_u32(*walk_arch_hash);
                w.write_u8(count as u8);
                w.write_u8(*appearance_flags);
                for it in &items[..count] {
                    w.write_u32(it.slot_hash);
                    w.write_u32(it.item_hash);
                }
                if !body.is_default() {
                    w.write_u8(PED_BODY_TRAILER_V1_TAG);
                    w.write_u8(body.preset_idx);
                    w.write_u16(body.scale_q1000.clamp(350, 3000));
                    w.write_i16(body.fat_q1000.clamp(-1500, 2000));
                    w.write_i16(body.muscle_q1000.clamp(-1000, 2000));
                    w.write_u16(body.muscle_def_q1000.clamp(0, 1500));
                }
                if *donor_model_hash != 0 || *donor_outfit_handle != 0 || *hair_color_primary != 0 {
                    w.write_u8(PED_APPEARANCE_EXT_V2_TAG);
                    w.write_u64(*donor_model_hash);
                    w.write_u32(*donor_outfit_handle);
                    w.write_u32(*hair_color_primary);
                }
            }
            BagKind::VehicleAppearance {
                veh_model_hash,
                primary_rgb,
                secondary_rgb,
                pearl_rgb,
                wheel_rgb,
                neon_rgb,
                neon_flags,
                plate,
                mod_kit,
                mods,
                custom_paint_flags,
            } => {
                w.patch_u8(6, BAG_VEHICLE_APPEARANCE);
                let count = mods.len().min(MAX_VEH_MOD_ITEMS);
                w.write_u64(*veh_model_hash);
                w.write_bytes(primary_rgb);
                w.write_bytes(secondary_rgb);
                w.write_bytes(pearl_rgb);
                w.write_bytes(wheel_rgb);
                w.write_bytes(neon_rgb);
                w.write_u8(*neon_flags);
                w.write_bytes(plate);
                w.write_u32(*mod_kit);
                w.write_u8(count as u8);
                w.write_u8(0);
                for m in &mods[..count] {
                    w.write_u32(m.slot_hash);
                    w.write_u32(m.mod_hash);
                }
                if *custom_paint_flags != 0 {
                    w.write_u8(*custom_paint_flags);
                }
            }
            BagKind::PlayerMeta {
                display_name,
                platform,
                protag_slot,
                friendly_fire,
                party_role,
            } => {
                w.patch_u8(6, BAG_PLAYER_META);
                let nb = truncate_utf8_bytes(display_name.trim(), MAX_PLAYER_META_NAME_BYTES);
                w.write_u8(platform.as_u8());
                w.write_u8((*protag_slot).min(2));
                w.write_u8(u8::from(*friendly_fire));
                w.write_u8(*party_role);
                w.write_u8(nb.len() as u8);
                w.write_bytes(nb);
            }
        }

        let plen = (w.len().saturating_sub(16)) as u16;
        w.patch_u16(14, plen);
        w.into_vec()
    }

    /// `v4.3.0` Encodes a `StateBagPacket` while writing `veh_type_icon` (`VEH_TYPE_ICON_*`) into
    /// the previously reserved byte `[53]` (`payload[37]`) of `BagKind::VehicleAppearance`
    /// (zero extra wire bytes, 100% backward-compatible with pre-v4.3.0 peers!).
    pub fn encode_with_veh_type_icon(&self, veh_type_icon: u8) -> Vec<u8> {
        let mut raw = self.encode();
        if matches!(self.bag, BagKind::VehicleAppearance { .. }) && raw.len() >= 54 {
            raw[53] = veh_type_icon;
        }
        raw
    }

    /// `v4.3.0` Extracts the vehicle-type icon kind (`VEH_TYPE_ICON_*`) from reserved byte `[53]`
    /// of a raw `BAG_VEHICLE_APPEARANCE` packet (`0` = default car / legacy peer).
    #[inline]
    pub fn peek_veh_type_icon(buf: &[u8]) -> u8 {
        if buf.len() >= 54
            && buf[0..4] == COOP_MAGIC
            && buf[4] == COOP_PROTO_VER
            && buf[5] == PKT_STATE_BAG
            && buf[6] == BAG_VEHICLE_APPEARANCE
        {
            buf[53]
        } else {
            VEH_TYPE_ICON_CAR
        }
    }

    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 16
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != COOP_MAGIC
            || buf[4] != COOP_PROTO_VER
            || buf[5] != PKT_STATE_BAG
        {
            return None;
        }
        let bag_kind = buf[6];
        let flags = buf[7];
        let peer_id = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
        let bag_seq = u16::from_le_bytes([buf[12], buf[13]]);
        let payload_len = usize::from(u16::from_le_bytes([buf[14], buf[15]]));
        if buf.len() < 16 + payload_len {
            return None;
        }
        let mut r = WireReader::new(&buf[16..16 + payload_len]);
        let bag = match bag_kind {
            BAG_PED_APPEARANCE => {
                let ped_model_hash = r.read_u64()?;
                let outfit_hash = r.read_u32()?;
                let walk_arch_hash = r.read_u32()?;
                let count = usize::from(r.read_u8()?);
                let appearance_flags = r.read_u8()?;
                if count > MAX_PED_OUTFIT_ITEMS {
                    return None;
                }
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push(OutfitSlotItem {
                        slot_hash: r.read_u32()?,
                        item_hash: r.read_u32()?,
                    });
                }
                let mut body = PedBodyParams::DEFAULT;
                let mut donor_model_hash = 0u64;
                let mut donor_outfit_handle = 0u32;
                let mut hair_color_primary = 0u32;
                while r.remaining() > 0 {
                    let tag = r.read_u8()?;
                    match tag {
                        PED_BODY_TRAILER_V1_TAG if r.remaining() >= 9 => {
                            let preset_idx = r.read_u8()?;
                            let scale_q1000 = r.read_u16()?.clamp(350, 3000);
                            let fat_q1000 = r.read_i16()?.clamp(-1500, 2000);
                            let muscle_q1000 = r.read_i16()?.clamp(-1000, 2000);
                            let muscle_def_q1000 = r.read_u16()?.clamp(0, 1500);
                            body = PedBodyParams {
                                preset_idx,
                                scale_q1000,
                                fat_q1000,
                                muscle_q1000,
                                muscle_def_q1000,
                            };
                        }
                        PED_APPEARANCE_EXT_V2_TAG if r.remaining() >= 16 => {
                            donor_model_hash = r.read_u64()?;
                            donor_outfit_handle = r.read_u32()?;
                            hair_color_primary = r.read_u32()?;
                        }
                        _ => break,
                    }
                }
                BagKind::PedAppearance {
                    ped_model_hash,
                    outfit_hash,
                    walk_arch_hash,
                    items,
                    body,
                    donor_model_hash,
                    donor_outfit_handle,
                    hair_color_primary,
                    appearance_flags,
                }
            }
            BAG_VEHICLE_APPEARANCE => {
                let veh_model_hash = r.read_u64()?;
                let primary_rgb = r.read_fixed::<3>()?;
                let secondary_rgb = r.read_fixed::<3>()?;
                let pearl_rgb = r.read_fixed::<3>()?;
                let wheel_rgb = r.read_fixed::<3>()?;
                let neon_rgb = r.read_fixed::<3>()?;
                let neon_flags = r.read_u8()?;
                let plate = r.read_fixed::<8>()?;
                let mod_kit = r.read_u32()?;
                let count = usize::from(r.read_u8()?);
                let _res = r.read_u8()?;
                if count > MAX_VEH_MOD_ITEMS {
                    return None;
                }
                let mut mods = Vec::with_capacity(count);
                for _ in 0..count {
                    mods.push(VehModItem {
                        slot_hash: r.read_u32()?,
                        mod_hash: r.read_u32()?,
                    });
                }
                let custom_paint_flags = if r.remaining() >= 1 { r.read_u8()? } else { 0 };
                BagKind::VehicleAppearance {
                    veh_model_hash,
                    primary_rgb,
                    secondary_rgb,
                    pearl_rgb,
                    wheel_rgb,
                    neon_rgb,
                    neon_flags,
                    plate,
                    mod_kit,
                    mods,
                    custom_paint_flags,
                }
            }
            BAG_PLAYER_META => {
                let platform = PlatformTag::from_u8(r.read_u8()?);
                let protag_slot = r.read_u8()?.min(2);
                let friendly_fire = r.read_u8()? != 0;
                let party_role = r.read_u8()?;
                let nlen = usize::from(r.read_u8()?);
                if nlen > MAX_PLAYER_META_NAME_BYTES {
                    return None;
                }
                let raw_name = r.read_utf8_trimmed(nlen)?;
                BagKind::PlayerMeta {
                    display_name: if raw_name.is_empty() {
                        String::from("Peer")
                    } else {
                        raw_name
                    },
                    platform,
                    protag_slot,
                    friendly_fire,
                    party_role,
                }
            }
            _ => return None,
        };
        Some(Self {
            peer_id,
            bag_seq,
            flags,
            bag,
        })
    }
}

/// `v4.3.0` Replicated native mission blip (`STORY_MISSION_BLIPS = 10`).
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

/// `v4.3.0` Replicated mission/world door lock & open-ratio entry (`STORY_DOOR_SYNC = 11`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncedDoorEntry {
    pub door_key: u64,
    pub pos: [f32; 3],
    pub model_hash: u32,
    pub is_locked: bool,
    pub open_ratio_q8: u8,
}

/// `v4.3.0` Replicated script-owned `CObject` mission prop (`STORY_MISSION_OBJECTS = 13`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncedMissionObject {
    pub net_id: u16,
    pub model_hash64: u64,
    pub pos: [f32; 3],
    pub quat: [f32; 4],
    pub flags: u8,
}

/// `v4.3.0` Replicated seated mission NPC occupant (`STORY_SEATED_OCCUPANTS = 17`).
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

/// Story Mode Co-Op synchronization message payloads (`PKT_STORY_SYNC` = 7).
#[derive(Clone, Debug, PartialEq)]
pub enum StorySyncMsg {
    MissionState {
        mission_hash: u32,
        active: bool,
        stage: u16,
        cutscene_active: bool,
        wanted_level: u8,
        anchor_pos: [f32; 3],
        objective_pos: [f32; 3],
        has_objective: bool,
        partner_protag_slot: u8,
    },
    CutsceneSkipVote {
        mission_hash: u32,
        vote_skip: bool,
        votes_yes: u8,
        votes_needed: u8,
    },
    MissionEnemyHit {
        model_hash: u64,
        pos: [f32; 3],
        damage: f32,
        lethal: bool,
        weapon_hash: u32,
    },
    MissionRetrySync {
        mission_hash: u32,
        retry_kind: u8,
        stage: u16,
    },
    MissionVehicleSync {
        model_hash: u64,
        pos: [f32; 3],
        heading: f32,
        net_tag: u32,
    },
    /// `v4.3.0` (`STORY_MODE_CONFIG = 6`): Host session mode & Designated Story Partner assignment.
    StoryModeConfig {
        story_coop: bool,
        max_players: u8,
        designated_partner_peer_id: u32,
    },
    /// `v4.3.0` (`STORY_MISSION_LIFECYCLE = 7`): Authoritative mission start/stage/retry/end + partner anchor.
    MissionLifecycle {
        active: bool,
        script_hash: u32,
        stage: u32,
        mission_retry_seq: u32,
        host_pos: [f32; 3],
        partner_pos: [f32; 3],
        partner_veh_nid: u16,
        partner_seat: i8,
    },
    /// `v4.3.0` (`STORY_PARTNER_CONTROL = 8`): Authoritative partner pose/warp/role-swap command.
    PartnerControl {
        kind: u8,
        target_peer_id: u32,
        pos: [f32; 3],
        heading: f32,
        veh_nid: u16,
        seat: i8,
        model_hash: u32,
    },
    /// `v4.3.0` (`STORY_MISSION_FEED = 9`): Native `CUIFeedManager` objective (ch 4) / subtitle (ch 12) feed.
    MissionFeed {
        channel: u8,
        seq: u32,
        duration_ms: u32,
        style_or_speaker: u32,
        line1: String,
        body: String,
    },
    /// `v4.3.0` (`STORY_MISSION_BLIPS = 10`): MTU-safe chunked mission blip snapshot (up to 32 blips).
    MissionBlips {
        seq: u32,
        chunk_index: u8,
        total_chunks: u8,
        blips: Vec<SyncedMissionBlip>,
    },
    /// `v4.3.0` (`STORY_DOOR_SYNC = 11`): Mission/world door lock & open-ratio snapshot (up to 32 doors).
    DoorSync {
        entries: Vec<SyncedDoorEntry>,
    },
    /// `v4.3.0` (`STORY_INTERIOR_PIN = 12`): Interior proxy pin/unpin command.
    InteriorPin {
        interior_pos: [f32; 3],
        interior_hash: u32,
        pin: bool,
    },
    /// `v4.3.0` (`STORY_MISSION_OBJECTS = 13`): MTU-safe chunked mission `CObject` prop snapshot (up to 32 objects).
    MissionObjects {
        seq: u32,
        chunk_index: u8,
        total_chunks: u8,
        objects: Vec<SyncedMissionObject>,
    },
    /// `v4.3.0` (`STORY_SCREEN_FADE = 14`): Lockstep screen fade transition.
    ScreenFade {
        fade_in: bool,
        duration_ms: u32,
        hold_faded: bool,
    },
    /// `v4.3.0` (`STORY_SCRIPT_CAM_FALLBACK = 15`): Scripted camera fallback (`4x4` matrix + FOV).
    ScriptCamFallback {
        active: bool,
        mat_cols: [[f32; 4]; 4],
        fov_deg: f32,
    },
    /// `v4.3.0` (`STORY_WORLD_ENV_SYNC = 16`): Full weather/clock/snow/pause/rain sync.
    WorldEnvSync {
        weather_id: i32,
        hour: u8,
        minute: u8,
        snow_active: bool,
        clock_paused: bool,
        rain_level: f32,
    },
    /// `v4.3.0` (`STORY_SEATED_OCCUPANTS = 17`): Seated mission NPC occupant mapping (up to 32 entries).
    SeatedMissionOccupants {
        seq: u32,
        occupants: Vec<WorldSyncSeatedOccupant>,
    },
}

/// Story Mode Co-Op packet (`PKT_STORY_SYNC` = 7).
#[derive(Clone, Debug, PartialEq)]
pub struct StorySyncPacket {
    pub peer_id: u32,
    pub seq: u16,
    pub flags: u8,
    pub msg: StorySyncMsg,
}

impl StorySyncPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(64);
        w.write_bytes(&COOP_MAGIC);
        w.write_u8(COOP_PROTO_VER);
        w.write_u8(PKT_STORY_SYNC);
        w.write_u8(0); // [6] msg_kind
        w.write_u8(self.flags);
        w.write_u32(self.peer_id);
        w.write_u16(self.seq);
        w.write_u16(0); // [14..16] payload_len

        match &self.msg {
            StorySyncMsg::MissionState {
                mission_hash,
                active,
                stage,
                cutscene_active,
                wanted_level,
                anchor_pos,
                objective_pos,
                has_objective,
                partner_protag_slot,
            } => {
                w.patch_u8(6, STORY_MISSION_STATE);
                w.write_u32(*mission_hash);
                w.write_u16(*stage);
                w.write_u8(u8::from(*active));
                w.write_u8(u8::from(*cutscene_active));
                w.write_u8((*wanted_level).min(6));
                w.write_u8(u8::from(*has_objective));
                w.write_u8((*partner_protag_slot).min(2));
                w.write_u8(0);
                w.write_f32x3(*anchor_pos);
                w.write_f32x3(*objective_pos);
            }
            StorySyncMsg::CutsceneSkipVote {
                mission_hash,
                vote_skip,
                votes_yes,
                votes_needed,
            } => {
                w.patch_u8(6, STORY_CUTSCENE_SKIP_VOTE);
                w.write_u32(*mission_hash);
                w.write_u8(u8::from(*vote_skip));
                w.write_u8(*votes_yes);
                w.write_u8(*votes_needed);
                w.write_u8(0);
            }
            StorySyncMsg::MissionEnemyHit {
                model_hash,
                pos,
                damage,
                lethal,
                weapon_hash,
            } => {
                w.patch_u8(6, STORY_MISSION_ENEMY_HIT);
                w.write_u64(*model_hash);
                w.write_f32x3(*pos);
                w.write_f32(*damage);
                w.write_u32(*weapon_hash);
                w.write_u8(u8::from(*lethal));
                w.write_bytes(&[0u8; 3]);
            }
            StorySyncMsg::MissionRetrySync {
                mission_hash,
                retry_kind,
                stage,
            } => {
                w.patch_u8(6, STORY_MISSION_RETRY_SYNC);
                w.write_u32(*mission_hash);
                w.write_u8(*retry_kind);
                w.write_u16(*stage);
                w.write_u8(0);
            }
            StorySyncMsg::MissionVehicleSync {
                model_hash,
                pos,
                heading,
                net_tag,
            } => {
                w.patch_u8(6, STORY_MISSION_VEHICLE_SYNC);
                w.write_u64(*model_hash);
                w.write_f32x3(*pos);
                w.write_f32(*heading);
                w.write_u32(*net_tag);
            }
            StorySyncMsg::StoryModeConfig {
                story_coop,
                max_players,
                designated_partner_peer_id,
            } => {
                w.patch_u8(6, STORY_MODE_CONFIG);
                w.write_u8(u8::from(*story_coop));
                w.write_u8((*max_players).clamp(2, 8));
                w.write_u32(*designated_partner_peer_id);
            }
            StorySyncMsg::MissionLifecycle {
                active,
                script_hash,
                stage,
                mission_retry_seq,
                host_pos,
                partner_pos,
                partner_veh_nid,
                partner_seat,
            } => {
                w.patch_u8(6, STORY_MISSION_LIFECYCLE);
                w.write_u8(u8::from(*active));
                w.write_u8((*partner_seat).clamp(MISSION_VEH_CLAIM_RELEASE, 7) as u8);
                w.write_u16(*partner_veh_nid);
                w.write_u32(*script_hash);
                w.write_u32(*stage);
                w.write_u32(*mission_retry_seq);
                w.write_f32x3(if is_valid_pos3(*host_pos) { *host_pos } else { [0.0; 3] });
                w.write_f32x3(if is_valid_pos3(*partner_pos) {
                    *partner_pos
                } else {
                    [0.0; 3]
                });
            }
            StorySyncMsg::PartnerControl {
                kind,
                target_peer_id,
                pos,
                heading,
                veh_nid,
                seat,
                model_hash,
            } => {
                w.patch_u8(6, STORY_PARTNER_CONTROL);
                w.write_u8(*kind);
                w.write_u8((*seat).clamp(MISSION_VEH_CLAIM_RELEASE, 7) as u8);
                w.write_u16(*veh_nid);
                w.write_u32(*target_peer_id);
                w.write_f32x3(if is_valid_pos3(*pos) { *pos } else { [0.0; 3] });
                w.write_f32(if heading.is_finite() { *heading } else { 0.0 });
                w.write_u32(*model_hash);
            }
            StorySyncMsg::MissionFeed {
                channel,
                seq,
                duration_ms,
                style_or_speaker,
                line1,
                body,
            } => {
                w.patch_u8(6, STORY_MISSION_FEED);
                let l1 = truncate_utf8_bytes(line1.trim(), STORY_FEED_MAX_LINE1_BYTES);
                let bd = truncate_utf8_bytes(body.trim(), STORY_FEED_MAX_BODY_BYTES);
                w.write_u8(*channel);
                w.write_u8(l1.len() as u8);
                w.write_u16(bd.len() as u16);
                w.write_u32(*seq);
                w.write_u32(*duration_ms);
                w.write_u32(*style_or_speaker);
                w.write_bytes(l1);
                w.write_bytes(bd);
            }
            StorySyncMsg::MissionBlips {
                seq,
                chunk_index,
                total_chunks,
                blips,
            } => {
                w.patch_u8(6, STORY_MISSION_BLIPS);
                let count = blips.len().min(STORY_BLIPS_MAX_PER_CHUNK);
                w.write_u32(*seq);
                w.write_u8(*chunk_index);
                w.write_u8((*total_chunks).max(1));
                w.write_u8(count as u8);
                w.write_u8(0);
                for b in &blips[..count] {
                    let mod_cnt = b.mods.len().min(STORY_BLIP_MAX_MODS);
                    let nb = truncate_utf8_bytes(b.name.trim(), STORY_BLIP_MAX_NAME_BYTES);
                    w.write_i32(b.host_handle);
                    w.write_u32(b.style_hash);
                    w.write_u32(b.sprite_hash);
                    w.write_u8(u8::from(b.is_radius));
                    w.write_u8(mod_cnt as u8);
                    w.write_u8(nb.len() as u8);
                    w.write_u8(0);
                    w.write_f32x3(if is_valid_pos3(b.pos) { b.pos } else { [0.0; 3] });
                    let rad = if b.radius.is_finite() {
                        b.radius.clamp(0.0, 50_000.0)
                    } else {
                        0.0
                    };
                    w.write_f32(rad);
                    for &m in &b.mods[..mod_cnt] {
                        w.write_u32(m);
                    }
                    w.write_bytes(nb);
                }
            }
            StorySyncMsg::DoorSync { entries } => {
                w.patch_u8(6, STORY_DOOR_SYNC);
                let count = entries.len().min(STORY_MISSION_MAX_DOORS);
                w.write_u8(count as u8);
                w.write_u8(0);
                for d in &entries[..count] {
                    w.write_u64(d.door_key);
                    w.write_f32x3(if is_valid_pos3(d.pos) { d.pos } else { [0.0; 3] });
                    w.write_u32(d.model_hash);
                    w.write_u8(u8::from(d.is_locked));
                    w.write_u8(d.open_ratio_q8);
                }
            }
            StorySyncMsg::InteriorPin {
                interior_pos,
                interior_hash,
                pin,
            } => {
                w.patch_u8(6, STORY_INTERIOR_PIN);
                w.write_f32x3(if is_valid_pos3(*interior_pos) {
                    *interior_pos
                } else {
                    [0.0; 3]
                });
                w.write_u32(*interior_hash);
                w.write_u8(u8::from(*pin));
            }
            StorySyncMsg::MissionObjects {
                seq,
                chunk_index,
                total_chunks,
                objects,
            } => {
                w.patch_u8(6, STORY_MISSION_OBJECTS);
                let count = objects.len().min(STORY_OBJECTS_MAX_PER_CHUNK);
                w.write_u32(*seq);
                w.write_u8(*chunk_index);
                w.write_u8((*total_chunks).max(1));
                w.write_u8(count as u8);
                w.write_u8(0);
                for obj in &objects[..count] {
                    w.write_u16(obj.net_id);
                    w.write_u8(obj.flags);
                    w.write_u8(0);
                    w.write_u64(obj.model_hash64);
                    w.write_f32x3(if is_valid_pos3(obj.pos) { obj.pos } else { [0.0; 3] });
                    let q = if obj.quat.iter().all(|v| v.is_finite()) {
                        obj.quat
                    } else {
                        [0.0, 0.0, 0.0, 1.0]
                    };
                    for v in q {
                        w.write_f32(v);
                    }
                }
            }
            StorySyncMsg::ScreenFade {
                fade_in,
                duration_ms,
                hold_faded,
            } => {
                w.patch_u8(6, STORY_SCREEN_FADE);
                w.write_u8(u8::from(*fade_in));
                w.write_u8(u8::from(*hold_faded));
                w.write_u32(*duration_ms);
            }
            StorySyncMsg::ScriptCamFallback {
                active,
                mat_cols,
                fov_deg,
            } => {
                w.patch_u8(6, STORY_SCRIPT_CAM_FALLBACK);
                w.write_u8(u8::from(*active));
                for col in mat_cols {
                    for v in col {
                        w.write_f32(if v.is_finite() { *v } else { 0.0 });
                    }
                }
                let fov = if fov_deg.is_finite() {
                    fov_deg.clamp(5.0, 150.0)
                } else {
                    50.0
                };
                w.write_f32(fov);
            }
            StorySyncMsg::WorldEnvSync {
                weather_id,
                hour,
                minute,
                snow_active,
                clock_paused,
                rain_level,
            } => {
                w.patch_u8(6, STORY_WORLD_ENV_SYNC);
                w.write_i32(*weather_id);
                w.write_u8((*hour).min(23));
                w.write_u8((*minute).min(59));
                w.write_u8(u8::from(*snow_active));
                w.write_u8(u8::from(*clock_paused));
                let rain = if rain_level.is_finite() {
                    rain_level.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                w.write_f32(rain);
            }
            StorySyncMsg::SeatedMissionOccupants { seq, occupants } => {
                w.patch_u8(6, STORY_SEATED_OCCUPANTS);
                let count = occupants.len().min(STORY_MISSION_MAX_SEATED_OCCUPANTS);
                w.write_u32(*seq);
                w.write_u8(count as u8);
                w.write_u8(0);
                for occ in &occupants[..count] {
                    w.write_u32(occ.ped_net_id);
                    w.write_u16(occ.veh_net_id);
                    w.write_u8(occ.seat_idx.clamp(-1, 7) as u8);
                    w.write_u8(occ.flags);
                    w.write_u64(occ.model_hash);
                    w.write_u32(occ.weapon_hash);
                    w.write_u32(occ.outfit_hash);
                }
            }
        }
        let plen = (w.len().saturating_sub(16)) as u16;
        w.patch_u16(14, plen);
        w.into_vec()
    }

    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 16
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != COOP_MAGIC
            || buf[4] != COOP_PROTO_VER
            || buf[5] != PKT_STORY_SYNC
        {
            return None;
        }
        let msg_kind = buf[6];
        let flags = buf[7];
        let peer_id = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
        let seq = u16::from_le_bytes([buf[12], buf[13]]);
        let payload_len = usize::from(u16::from_le_bytes([buf[14], buf[15]]));
        if buf.len() < 16 + payload_len {
            return None;
        }
        let mut r = WireReader::new(&buf[16..16 + payload_len]);
        let msg = match msg_kind {
            STORY_MISSION_STATE => {
                let mission_hash = r.read_u32()?;
                let stage = r.read_u16()?;
                let active = r.read_u8()? != 0;
                let cutscene_active = r.read_u8()? != 0;
                let wanted_level = r.read_u8()?.min(6);
                let has_objective = r.read_u8()? != 0;
                let partner_protag_slot = r.read_u8()?.min(2);
                let _res = r.read_u8()?;
                let anchor_pos = r.read_f32x3()?;
                let objective_pos = r.read_f32x3()?;
                if !is_valid_pos3(anchor_pos) || !is_valid_pos3(objective_pos) {
                    return None;
                }
                StorySyncMsg::MissionState {
                    mission_hash,
                    active,
                    stage,
                    cutscene_active,
                    wanted_level,
                    anchor_pos,
                    objective_pos,
                    has_objective,
                    partner_protag_slot,
                }
            }
            STORY_CUTSCENE_SKIP_VOTE => {
                let mission_hash = r.read_u32()?;
                let vote_skip = r.read_u8()? != 0;
                let votes_yes = r.read_u8()?;
                let votes_needed = r.read_u8()?;
                let _res = r.read_u8()?;
                StorySyncMsg::CutsceneSkipVote {
                    mission_hash,
                    vote_skip,
                    votes_yes,
                    votes_needed,
                }
            }
            STORY_MISSION_ENEMY_HIT => {
                let model_hash = r.read_u64()?;
                let pos = r.read_f32x3()?;
                let damage = r.read_f32()?;
                let weapon_hash = r.read_u32()?;
                let lethal = r.read_u8()? != 0;
                let _res = r.read_fixed::<3>()?;
                if !is_valid_pos3(pos)
                    || !damage.is_finite()
                    || !(0.0..=10_000.0).contains(&damage)
                {
                    return None;
                }
                StorySyncMsg::MissionEnemyHit {
                    model_hash,
                    pos,
                    damage,
                    lethal,
                    weapon_hash,
                }
            }
            STORY_MISSION_RETRY_SYNC => {
                let mission_hash = r.read_u32()?;
                let retry_kind = r.read_u8()?;
                let stage = r.read_u16()?;
                let _res = r.read_u8()?;
                StorySyncMsg::MissionRetrySync {
                    mission_hash,
                    retry_kind,
                    stage,
                }
            }
            STORY_MISSION_VEHICLE_SYNC => {
                let model_hash = r.read_u64()?;
                let pos = r.read_f32x3()?;
                let heading = r.read_f32()?;
                let net_tag = r.read_u32()?;
                if !is_valid_pos3(pos) || !heading.is_finite() {
                    return None;
                }
                StorySyncMsg::MissionVehicleSync {
                    model_hash,
                    pos,
                    heading,
                    net_tag,
                }
            }
            STORY_MODE_CONFIG => {
                let story_coop = r.read_u8()? != 0;
                let max_players = r.read_u8()?.clamp(2, 8);
                let designated_partner_peer_id = r.read_u32()?;
                StorySyncMsg::StoryModeConfig {
                    story_coop,
                    max_players,
                    designated_partner_peer_id,
                }
            }
            STORY_MISSION_LIFECYCLE => {
                let active = r.read_u8()? != 0;
                let partner_seat = r.read_i8()?.clamp(MISSION_VEH_CLAIM_RELEASE, 7);
                let partner_veh_nid = r.read_u16()?;
                let script_hash = r.read_u32()?;
                let stage = r.read_u32()?;
                let mission_retry_seq = r.read_u32()?;
                let host_pos = r.read_f32x3()?;
                let partner_pos = r.read_f32x3()?;
                if !is_valid_pos3(host_pos) || !is_valid_pos3(partner_pos) {
                    return None;
                }
                StorySyncMsg::MissionLifecycle {
                    active,
                    script_hash,
                    stage,
                    mission_retry_seq,
                    host_pos,
                    partner_pos,
                    partner_veh_nid,
                    partner_seat,
                }
            }
            STORY_PARTNER_CONTROL => {
                let kind = r.read_u8()?;
                let seat = r.read_i8()?.clamp(MISSION_VEH_CLAIM_RELEASE, 7);
                let veh_nid = r.read_u16()?;
                let target_peer_id = r.read_u32()?;
                let pos = r.read_f32x3()?;
                let heading = r.read_f32()?;
                let model_hash = r.read_u32()?;
                if !is_valid_pos3(pos) || !heading.is_finite() {
                    return None;
                }
                StorySyncMsg::PartnerControl {
                    kind,
                    target_peer_id,
                    pos,
                    heading,
                    veh_nid,
                    seat,
                    model_hash,
                }
            }
            STORY_MISSION_FEED => {
                let channel = r.read_u8()?;
                let l1_len = usize::from(r.read_u8()?);
                let bd_len = usize::from(r.read_u16()?);
                if l1_len > STORY_FEED_MAX_LINE1_BYTES || bd_len > STORY_FEED_MAX_BODY_BYTES {
                    return None;
                }
                let seq = r.read_u32()?;
                let duration_ms = r.read_u32()?;
                let style_or_speaker = r.read_u32()?;
                let line1 = r.read_utf8_trimmed(l1_len)?;
                let body = r.read_utf8_trimmed(bd_len)?;
                StorySyncMsg::MissionFeed {
                    channel,
                    seq,
                    duration_ms,
                    style_or_speaker,
                    line1,
                    body,
                }
            }
            STORY_MISSION_BLIPS => {
                let seq = r.read_u32()?;
                let chunk_index = r.read_u8()?;
                let total_chunks = r.read_u8()?;
                let count = usize::from(r.read_u8()?);
                let _res = r.read_u8()?;
                if total_chunks == 0
                    || chunk_index >= total_chunks
                    || count > STORY_BLIPS_MAX_PER_CHUNK
                {
                    return None;
                }
                let mut blips = Vec::with_capacity(count);
                for _ in 0..count {
                    let host_handle = r.read_i32()?;
                    let style_hash = r.read_u32()?;
                    let sprite_hash = r.read_u32()?;
                    let is_radius = r.read_u8()? != 0;
                    let mod_cnt = usize::from(r.read_u8()?);
                    let name_len = usize::from(r.read_u8()?);
                    let _pad = r.read_u8()?;
                    if mod_cnt > STORY_BLIP_MAX_MODS || name_len > STORY_BLIP_MAX_NAME_BYTES {
                        return None;
                    }
                    let pos = r.read_f32x3()?;
                    let radius = r.read_f32()?;
                    if !is_valid_pos3(pos) || !radius.is_finite() || !(0.0..=50_000.0).contains(&radius) {
                        return None;
                    }
                    let mut mods = Vec::with_capacity(mod_cnt);
                    for _ in 0..mod_cnt {
                        mods.push(r.read_u32()?);
                    }
                    let name = r.read_utf8_trimmed(name_len)?;
                    blips.push(SyncedMissionBlip {
                        host_handle,
                        style_hash,
                        sprite_hash,
                        is_radius,
                        pos,
                        radius,
                        mods,
                        name,
                    });
                }
                StorySyncMsg::MissionBlips {
                    seq,
                    chunk_index,
                    total_chunks,
                    blips,
                }
            }
            STORY_DOOR_SYNC => {
                let count = usize::from(r.read_u8()?);
                let _res = r.read_u8()?;
                if count > STORY_MISSION_MAX_DOORS {
                    return None;
                }
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    let door_key = r.read_u64()?;
                    let pos = r.read_f32x3()?;
                    let model_hash = r.read_u32()?;
                    let is_locked = r.read_u8()? != 0;
                    let open_ratio_q8 = r.read_u8()?;
                    if !is_valid_pos3(pos) {
                        return None;
                    }
                    entries.push(SyncedDoorEntry {
                        door_key,
                        pos,
                        model_hash,
                        is_locked,
                        open_ratio_q8,
                    });
                }
                StorySyncMsg::DoorSync { entries }
            }
            STORY_INTERIOR_PIN => {
                let interior_pos = r.read_f32x3()?;
                let interior_hash = r.read_u32()?;
                let pin = r.read_u8()? != 0;
                if !is_valid_pos3(interior_pos) {
                    return None;
                }
                StorySyncMsg::InteriorPin {
                    interior_pos,
                    interior_hash,
                    pin,
                }
            }
            STORY_MISSION_OBJECTS => {
                let seq = r.read_u32()?;
                let chunk_index = r.read_u8()?;
                let total_chunks = r.read_u8()?;
                let count = usize::from(r.read_u8()?);
                let _res = r.read_u8()?;
                if total_chunks == 0
                    || chunk_index >= total_chunks
                    || count > STORY_OBJECTS_MAX_PER_CHUNK
                {
                    return None;
                }
                let mut objects = Vec::with_capacity(count);
                for _ in 0..count {
                    let net_id = r.read_u16()?;
                    let flags = r.read_u8()?;
                    let _pad = r.read_u8()?;
                    let model_hash64 = r.read_u64()?;
                    let pos = r.read_f32x3()?;
                    let quat = [r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?];
                    if !is_valid_pos3(pos) || !quat.iter().all(|v| v.is_finite()) {
                        return None;
                    }
                    objects.push(SyncedMissionObject {
                        net_id,
                        model_hash64,
                        pos,
                        quat,
                        flags,
                    });
                }
                StorySyncMsg::MissionObjects {
                    seq,
                    chunk_index,
                    total_chunks,
                    objects,
                }
            }
            STORY_SCREEN_FADE => {
                let fade_in = r.read_u8()? != 0;
                let hold_faded = r.read_u8()? != 0;
                let duration_ms = r.read_u32()?;
                StorySyncMsg::ScreenFade {
                    fade_in,
                    duration_ms,
                    hold_faded,
                }
            }
            STORY_SCRIPT_CAM_FALLBACK => {
                let active = r.read_u8()? != 0;
                let mut mat_cols = [[0.0f32; 4]; 4];
                for col in &mut mat_cols {
                    for v in col.iter_mut() {
                        let f = r.read_f32()?;
                        if !f.is_finite() {
                            return None;
                        }
                        *v = f;
                    }
                }
                let fov_deg = r.read_f32()?;
                if !fov_deg.is_finite() || !(5.0..=150.0).contains(&fov_deg) {
                    return None;
                }
                StorySyncMsg::ScriptCamFallback {
                    active,
                    mat_cols,
                    fov_deg,
                }
            }
            STORY_WORLD_ENV_SYNC => {
                let weather_id = r.read_i32()?;
                let hour = r.read_u8()?;
                let minute = r.read_u8()?;
                let snow_active = r.read_u8()? != 0;
                let clock_paused = r.read_u8()? != 0;
                let rain_level = r.read_f32()?;
                if hour > 23 || minute > 59 || !rain_level.is_finite() || !(0.0..=1.0).contains(&rain_level) {
                    return None;
                }
                StorySyncMsg::WorldEnvSync {
                    weather_id,
                    hour,
                    minute,
                    snow_active,
                    clock_paused,
                    rain_level,
                }
            }
            STORY_SEATED_OCCUPANTS => {
                let seq = r.read_u32()?;
                let count = usize::from(r.read_u8()?);
                let _res = r.read_u8()?;
                if count > STORY_MISSION_MAX_SEATED_OCCUPANTS {
                    return None;
                }
                let mut occupants = Vec::with_capacity(count);
                for _ in 0..count {
                    let ped_net_id = r.read_u32()?;
                    let veh_net_id = r.read_u16()?;
                    let seat_idx = r.read_i8()?.clamp(-1, 7);
                    let flags = r.read_u8()?;
                    let model_hash = r.read_u64()?;
                    let weapon_hash = r.read_u32()?;
                    let outfit_hash = r.read_u32()?;
                    if ped_net_id == 0 {
                        return None;
                    }
                    occupants.push(WorldSyncSeatedOccupant {
                        ped_net_id,
                        veh_net_id,
                        seat_idx,
                        model_hash,
                        weapon_hash,
                        outfit_hash,
                        flags,
                    });
                }
                StorySyncMsg::SeatedMissionOccupants { seq, occupants }
            }
            _ => return None,
        };
        Some(Self {
            peer_id,
            seq,
            flags,
            msg,
        })
    }
}

/// Compact synchronized stunt/map prop entry (`32` bytes on wire).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpoonerPropEntry {
    pub model_hash: u64,
    pub pos: [f32; 3],
    pub rot_deg: [f32; 3],
}

/// Fun party-mode messages carried by `PKT_PARTY_SYNC` (8).
#[derive(Clone, Debug, PartialEq)]
pub enum PartySyncMsg {
    ChaosEventBroadcast {
        event_id: u8,
        seed: u32,
        duration_ms: u32,
        interval_ms: u32,
    },
    RaceControl {
        phase: u8,
        start_pos: [f32; 3],
        finish_pos: [f32; 3],
        countdown_ms: u16,
        race_id: u32,
    },
    RaceProgress {
        race_id: u32,
        dist_to_finish_m: f32,
        finished: bool,
        elapsed_ms: u32,
    },
    TagState {
        active: bool,
        it_peer_id: u32,
        round_rem_ms: u32,
        transfers: u16,
        mode_flags: u32,
    },
    SpoonerPropBatch {
        batch_id: u32,
        chunk_index: u16,
        clear_existing: bool,
        props: Vec<SpoonerPropEntry>,
    },
}

/// Fun party-mode packet (`PKT_PARTY_SYNC` = 8).
#[derive(Clone, Debug, PartialEq)]
pub struct PartySyncPacket {
    pub peer_id: u32,
    pub seq: u16,
    pub flags: u8,
    pub msg: PartySyncMsg,
}

impl PartySyncPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(128);
        w.write_bytes(&COOP_MAGIC);
        w.write_u8(COOP_PROTO_VER);
        w.write_u8(PKT_PARTY_SYNC);
        w.write_u8(0); // [6] msg_kind
        w.write_u8(self.flags);
        w.write_u32(self.peer_id);
        w.write_u16(self.seq);
        w.write_u16(0); // [14..16] payload_len

        match &self.msg {
            PartySyncMsg::ChaosEventBroadcast {
                event_id,
                seed,
                duration_ms,
                interval_ms,
            } => {
                w.patch_u8(6, PARTY_CHAOS_EVENT);
                w.write_u8(*event_id);
                w.write_bytes(&[0u8; 3]);
                w.write_u32(*seed);
                w.write_u32(*duration_ms);
                w.write_u32(*interval_ms);
            }
            PartySyncMsg::RaceControl {
                phase,
                start_pos,
                finish_pos,
                countdown_ms,
                race_id,
            } => {
                w.patch_u8(6, PARTY_RACE_CONTROL);
                w.write_u8((*phase).min(RACE_PHASE_FINISHED));
                w.write_u8(0);
                w.write_u16(*countdown_ms);
                w.write_u32(*race_id);
                w.write_f32x3(*start_pos);
                w.write_f32x3(*finish_pos);
            }
            PartySyncMsg::RaceProgress {
                race_id,
                dist_to_finish_m,
                finished,
                elapsed_ms,
            } => {
                w.patch_u8(6, PARTY_RACE_PROGRESS);
                w.write_u32(*race_id);
                w.write_f32(*dist_to_finish_m);
                w.write_u32(*elapsed_ms);
                w.write_u8(u8::from(*finished));
                w.write_bytes(&[0u8; 3]);
            }
            PartySyncMsg::TagState {
                active,
                it_peer_id,
                round_rem_ms,
                transfers,
                mode_flags,
            } => {
                w.patch_u8(6, PARTY_TAG_STATE);
                w.write_u8(u8::from(*active));
                w.write_u8(0);
                w.write_u16(*transfers);
                w.write_u32(*it_peer_id);
                w.write_u32(*round_rem_ms);
                w.write_u32(*mode_flags);
            }
            PartySyncMsg::SpoonerPropBatch {
                batch_id,
                chunk_index,
                clear_existing,
                props,
            } => {
                w.patch_u8(6, PARTY_SPOONER_PROP_BATCH);
                let count = props.len().min(MAX_SPOONER_PROPS_PER_BATCH);
                w.write_u32(*batch_id);
                w.write_u16(*chunk_index);
                w.write_u8(count as u8);
                w.write_u8(u8::from(*clear_existing));
                for p in &props[..count] {
                    w.write_u64(p.model_hash);
                    w.write_f32x3(p.pos);
                    w.write_f32x3(p.rot_deg);
                }
            }
        }
        let plen = (w.len().saturating_sub(16)) as u16;
        w.patch_u16(14, plen);
        w.into_vec()
    }

    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 16
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != COOP_MAGIC
            || buf[4] != COOP_PROTO_VER
            || buf[5] != PKT_PARTY_SYNC
        {
            return None;
        }
        let msg_kind = buf[6];
        let flags = buf[7];
        let peer_id = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
        let seq = u16::from_le_bytes([buf[12], buf[13]]);
        let payload_len = usize::from(u16::from_le_bytes([buf[14], buf[15]]));
        if buf.len() < 16 + payload_len {
            return None;
        }
        let mut r = WireReader::new(&buf[16..16 + payload_len]);
        let msg = match msg_kind {
            PARTY_CHAOS_EVENT => {
                let event_id = r.read_u8()?;
                let _res = r.read_fixed::<3>()?;
                let seed = r.read_u32()?;
                let duration_ms = r.read_u32()?;
                let interval_ms = r.read_u32()?;
                PartySyncMsg::ChaosEventBroadcast {
                    event_id,
                    seed,
                    duration_ms,
                    interval_ms,
                }
            }
            PARTY_RACE_CONTROL => {
                let phase = r.read_u8()?.min(RACE_PHASE_FINISHED);
                let _res = r.read_u8()?;
                let countdown_ms = r.read_u16()?;
                let race_id = r.read_u32()?;
                let start_pos = r.read_f32x3()?;
                let finish_pos = r.read_f32x3()?;
                if !is_valid_pos3(start_pos) || !is_valid_pos3(finish_pos) {
                    return None;
                }
                PartySyncMsg::RaceControl {
                    phase,
                    start_pos,
                    finish_pos,
                    countdown_ms,
                    race_id,
                }
            }
            PARTY_RACE_PROGRESS => {
                let race_id = r.read_u32()?;
                let dist_to_finish_m = r.read_f32()?;
                let elapsed_ms = r.read_u32()?;
                let finished = r.read_u8()? != 0;
                let _res = r.read_fixed::<3>()?;
                if !dist_to_finish_m.is_finite() || dist_to_finish_m < 0.0 {
                    return None;
                }
                PartySyncMsg::RaceProgress {
                    race_id,
                    dist_to_finish_m,
                    finished,
                    elapsed_ms,
                }
            }
            PARTY_TAG_STATE => {
                let active = r.read_u8()? != 0;
                let _res = r.read_u8()?;
                let transfers = r.read_u16()?;
                let it_peer_id = r.read_u32()?;
                let round_rem_ms = r.read_u32()?;
                let mode_flags = r.read_u32()?;
                PartySyncMsg::TagState {
                    active,
                    it_peer_id,
                    round_rem_ms,
                    transfers,
                    mode_flags,
                }
            }
            PARTY_SPOONER_PROP_BATCH => {
                let batch_id = r.read_u32()?;
                let chunk_index = r.read_u16()?;
                let count = usize::from(r.read_u8()?);
                let clear_existing = r.read_u8()? != 0;
                if count > MAX_SPOONER_PROPS_PER_BATCH {
                    return None;
                }
                let mut props = Vec::with_capacity(count);
                for _ in 0..count {
                    let model_hash = r.read_u64()?;
                    let pos = r.read_f32x3()?;
                    let rot_deg = r.read_f32x3()?;
                    if !is_valid_pos3(pos)
                        || !rot_deg.iter().all(|v| v.is_finite() && v.abs() <= 720.0)
                    {
                        return None;
                    }
                    props.push(SpoonerPropEntry {
                        model_hash,
                        pos,
                        rot_deg,
                    });
                }
                PartySyncMsg::SpoonerPropBatch {
                    batch_id,
                    chunk_index,
                    clear_existing,
                    props,
                }
            }
            _ => return None,
        };
        Some(Self {
            peer_id,
            seq,
            flags,
            msg,
        })
    }
}

/// Live chat + quick-emote datagram (`PKT_CHAT` = 9, up to 120 UTF-8 bytes of text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatPacket {
    pub sender_peer_id: u32,
    pub platform: PlatformTag,
    pub flags: u8,
    pub seq: u16,
    pub name: String,
    pub text: String,
}

impl ChatPacket {
    pub fn encode(&self) -> Vec<u8> {
        let nb = truncate_utf8_bytes(self.name.trim(), MAX_CHAT_NAME_BYTES);
        let tb = truncate_utf8_bytes(self.text.trim(), MAX_CHAT_TEXT_BYTES);
        let mut w = WireWriter::with_capacity(16 + nb.len() + tb.len());
        w.write_bytes(&COOP_MAGIC);
        w.write_u8(COOP_PROTO_VER);
        w.write_u8(PKT_CHAT);
        w.write_u8(self.platform.as_u8());
        w.write_u8(self.flags);
        w.write_u32(self.sender_peer_id);
        w.write_u16(self.seq);
        w.write_u8(nb.len() as u8);
        w.write_u8(tb.len() as u8);
        w.write_bytes(nb);
        w.write_bytes(tb);
        w.into_vec()
    }

    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 16
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != COOP_MAGIC
            || buf[4] != COOP_PROTO_VER
            || buf[5] != PKT_CHAT
        {
            return None;
        }
        let platform = PlatformTag::from_u8(buf[6]);
        let flags = buf[7];
        let sender_peer_id = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
        let seq = u16::from_le_bytes([buf[12], buf[13]]);
        let nlen = usize::from(buf[14]);
        let tlen = usize::from(buf[15]);
        if nlen > MAX_CHAT_NAME_BYTES
            || tlen == 0
            || tlen > MAX_CHAT_TEXT_BYTES
            || buf.len() < 16 + nlen + tlen
        {
            return None;
        }
        let mut r = WireReader::new(&buf[16..16 + nlen + tlen]);
        let raw_name = r.read_utf8_trimmed(nlen)?;
        let text = r.read_utf8_trimmed(tlen)?;
        if text.is_empty() {
            return None;
        }
        Some(Self {
            sender_peer_id,
            platform,
            flags,
            seq,
            name: if raw_name.is_empty() {
                String::from("Peer")
            } else {
                raw_name
            },
            text,
        })
    }
}

/// Structured killfeed broadcast (`PKT_KILL_NOTICE` = 10) for PvP & NPC eliminations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KillNoticePacket {
    pub killer_peer_id: u32,
    pub victim_peer_id: u32,
    pub weapon_hash: u32,
    /// Bit 0 = `KILL_FLAG_PVP`, bit 1 = `KILL_FLAG_HEADSHOT`.
    pub flags: u8,
    pub killer: String,
    pub victim: String,
    pub weapon: String,
}

impl KillNoticePacket {
    pub fn encode(&self) -> Vec<u8> {
        let kb = truncate_utf8_bytes(self.killer.trim(), MAX_KILL_NAME_BYTES);
        let vb = truncate_utf8_bytes(self.victim.trim(), MAX_KILL_NAME_BYTES);
        let wb = truncate_utf8_bytes(self.weapon.trim(), MAX_KILL_WEAPON_BYTES);
        let mut w = WireWriter::with_capacity(24 + kb.len() + vb.len() + wb.len());
        w.write_bytes(&COOP_MAGIC);
        w.write_u8(COOP_PROTO_VER);
        w.write_u8(PKT_KILL_NOTICE);
        w.write_u8(self.flags);
        w.write_u8(0);
        w.write_u32(self.killer_peer_id);
        w.write_u32(self.victim_peer_id);
        w.write_u32(self.weapon_hash);
        w.write_u8(kb.len() as u8);
        w.write_u8(vb.len() as u8);
        w.write_u8(wb.len() as u8);
        w.write_u8(0);
        w.write_bytes(kb);
        w.write_bytes(vb);
        w.write_bytes(wb);
        w.into_vec()
    }

    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 24
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != COOP_MAGIC
            || buf[4] != COOP_PROTO_VER
            || buf[5] != PKT_KILL_NOTICE
        {
            return None;
        }
        let flags = buf[6];
        let mut r = WireReader::new(&buf[8..]);
        let killer_peer_id = r.read_u32()?;
        let victim_peer_id = r.read_u32()?;
        let weapon_hash = r.read_u32()?;
        let klen = usize::from(r.read_u8()?);
        let vlen = usize::from(r.read_u8()?);
        let wlen = usize::from(r.read_u8()?);
        let _pad = r.read_u8()?;
        if klen > MAX_KILL_NAME_BYTES
            || vlen > MAX_KILL_NAME_BYTES
            || wlen > MAX_KILL_WEAPON_BYTES
            || r.remaining() < klen + vlen + wlen
        {
            return None;
        }
        let killer = r.read_utf8_trimmed(klen)?;
        let victim = r.read_utf8_trimmed(vlen)?;
        let weapon = r.read_utf8_trimmed(wlen)?;
        Some(Self {
            killer_peer_id,
            victim_peer_id,
            weapon_hash,
            flags,
            killer: if killer.is_empty() {
                String::from("Player")
            } else {
                killer
            },
            victim: if victim.is_empty() {
                String::from("Target")
            } else {
                victim
            },
            weapon: if weapon.is_empty() {
                String::from("Weapon")
            } else {
                weapon
            },
        })
    }
}

/// Unified typed envelope across all `MYCP` v3 packet kinds (`1..=10`).
#[derive(Clone, Debug, PartialEq)]
pub enum MycpPacket {
    State(CoopStatePacket),
    Event(CoopEvent),
    WorldSync(WorldSyncPacket),
    StateBag(StateBagPacket),
    StorySync(StorySyncPacket),
    PartySync(PartySyncPacket),
    Chat(ChatPacket),
    KillNotice(KillNoticePacket),
}

impl MycpPacket {
    /// Encodes any `MYCP` v3 packet to an MTU-safe (`<= 1200` byte) little-endian buffer.
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Self::State(p) => p.encode().to_vec(),
            Self::Event(p) => p.encode(),
            Self::WorldSync(p) => p.encode(),
            Self::StateBag(p) => p.encode(),
            Self::StorySync(p) => p.encode(),
            Self::PartySync(p) => p.encode(),
            Self::Chat(p) => p.encode(),
            Self::KillNotice(p) => p.encode(),
        }
    }

    /// Dispatches and validates any incoming `MYCP` v3 UDP payload.
    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 6
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != COOP_MAGIC
            || buf[4] != COOP_PROTO_VER
        {
            return None;
        }
        match buf[5] {
            PKT_HELLO | PKT_STATE | PKT_BYE => CoopStatePacket::decode(buf).map(Self::State),
            PKT_EVENT => CoopEvent::decode(buf).map(Self::Event),
            PKT_WORLD_SYNC => WorldSyncPacket::decode(buf).map(Self::WorldSync),
            PKT_STATE_BAG => StateBagPacket::decode(buf).map(Self::StateBag),
            PKT_STORY_SYNC => StorySyncPacket::decode(buf).map(Self::StorySync),
            PKT_PARTY_SYNC => PartySyncPacket::decode(buf).map(Self::PartySync),
            PKT_CHAT => ChatPacket::decode(buf).map(Self::Chat),
            PKT_KILL_NOTICE => KillNoticePacket::decode(buf).map(Self::KillNotice),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v426_relay_chunk_limit_6star_wanted_interior_bit_and_new_events() {
        assert_eq!(WORLD_SYNC_MAX_PER_PACKET, 34);
        assert_eq!(ACT_IN_INTERIOR, 1u16 << 15);
        assert_eq!(FLAG_STORY_WANTED_SYNC, 1u16 << 12);

        // Full 34-entity chunk WITH flags trailer MUST fit inside MAX_RELAY_INNER_PAYLOAD (1160 B)!
        let vehs: Vec<WorldSyncEntity> = (0..34u32)
            .map(|i| WorldSyncEntity {
                net_id: 100 + i,
                is_veh: true,
                model_hash: 0x1111 + u64::from(i),
                pos: [10.0 + i as f32, 20.0, 5.0],
                heading_deg: 90.0,
                vel: [1.0, 0.0, 0.0],
                flags: WORLD_ENT_FLAG_MISSION,
            })
            .collect();
        let chunks = encode_world_sync_chunks(0xAA01, &vehs, &[]);
        assert_eq!(chunks.len(), 1);
        assert!(
            chunks[0].len() <= 1160,
            "full mission chunk 0 len {} exceeded MAX_RELAY_INNER_PAYLOAD 1160",
            chunks[0].len()
        );
        let (_, dec) = decode_world_sync(&chunks[0]).expect("decode 34-entry mission chunk");
        assert_eq!(dec.len(), 34);

        // 6-star wanted level & ACT_IN_INTERIOR roundtrip on CoopStatePacket and StorySyncMsg!
        let st = CoopStatePacket {
            flags: FLAG_IS_HOST | FLAG_STORY_COOP | FLAG_STORY_WANTED_SYNC,
            action_flags: ACT_IN_INTERIOR | ACT_WALK,
            wanted_level: 6,
            ..CoopStatePacket::default()
        };
        let dec_st = CoopStatePacket::decode(&st.encode()).expect("decode state");
        assert_eq!(dec_st.wanted_level, 6);
        assert_ne!(dec_st.action_flags & ACT_IN_INTERIOR, 0);
        assert_ne!(dec_st.flags & FLAG_STORY_WANTED_SYNC, 0);

        let sp = StorySyncPacket {
            peer_id: 7,
            seq: 1,
            flags: 0,
            msg: StorySyncMsg::MissionState {
                mission_hash: 0xBEEF,
                active: true,
                stage: 2,
                cutscene_active: false,
                wanted_level: 6,
                anchor_pos: [1.0, 2.0, 3.0],
                objective_pos: [4.0, 5.0, 6.0],
                has_objective: true,
                partner_protag_slot: 1,
            },
        };
        let dec_sp = StorySyncPacket::decode(&sp.encode()).expect("decode story");
        match dec_sp.msg {
            StorySyncMsg::MissionState { wanted_level, .. } => assert_eq!(wanted_level, 6),
            other => panic!("unexpected story msg: {other:?}"),
        }

        // All 4 additive v4.2.6 CoopEventKind variants roundtrip cleanly!
        for kind in [
            CoopEventKind::WorldSyncAuthority {
                authority_peer_id: 101,
                is_admin: true,
            },
            CoopEventKind::MissionVehClaim {
                ws_net_id: 55,
                seat_idx: 0,
            },
            CoopEventKind::WorldVehDamage {
                ws_net_id: 55,
                hp_delta: 250.5,
                flags: 0x03,
            },
            CoopEventKind::PeerKicked {
                target_peer_id: 202,
                banned: true,
            },
        ] {
            let ev = CoopEvent { peer_id: 42, kind };
            assert_eq!(CoopEvent::decode(&ev.encode()), Some(ev));
        }
    }

    #[test]
    fn v428_outfit64_donor_paint_flags_ext_actions_and_damage_hit_seq() {
        assert_eq!(MAX_PED_OUTFIT_ITEMS, 64);

        // 1. 64-item PedAppearance + donor/hair trailing extension fits comfortably inside 1160 B relay MTU!
        let items: Vec<OutfitSlotItem> = (0..64u32)
            .map(|i| OutfitSlotItem {
                slot_hash: 0x1000 + i,
                item_hash: 0x8000 + i,
            })
            .collect();
        let body = PedBodyParams::from_floats(1.15, 0.25, 0.70, 0.50, Some(2));
        let ped_pkt = StateBagPacket {
            peer_id: 77,
            bag_seq: 9,
            flags: BAG_FLAG_FULL_SNAPSHOT,
            bag: BagKind::PedAppearance {
                ped_model_hash: 0xDEAD_BEEF_1234_5678,
                outfit_hash: 0xCAFE_BABE,
                walk_arch_hash: 0x1122_3344,
                items: items.clone(),
                body,
                donor_model_hash: 0x0102_0304_0506_0708,
                donor_outfit_handle: 0x0000_0042,
                hair_color_primary: 17,
                appearance_flags: PED_APPEARANCE_FLAG_STRIPPED,
            },
        };
        let raw_ped = ped_pkt.encode();
        assert!(raw_ped.len() <= 1160, "64-item ped bag must fit relay MTU, got {}", raw_ped.len());
        assert_eq!(StateBagPacket::decode(&raw_ped), Some(ped_pkt));

        // 2. Pitch-black [0,0,0] VehicleAppearance with explicit custom_paint_flags roundtrips & stays back-compat!
        let veh_black = StateBagPacket {
            peer_id: 77,
            bag_seq: 10,
            flags: BAG_FLAG_FULL_SNAPSHOT,
            bag: BagKind::VehicleAppearance {
                veh_model_hash: 0x5555_6666,
                primary_rgb: [0, 0, 0],
                secondary_rgb: [0, 0, 0],
                pearl_rgb: [0, 0, 0],
                wheel_rgb: [0, 0, 0],
                neon_rgb: [0, 0, 0],
                neon_flags: 0,
                plate: *b"BLACKOUT",
                mod_kit: 1,
                mods: Vec::new(),
                custom_paint_flags: VEH_CUSTOM_PAINT_PRIMARY | VEH_CUSTOM_PAINT_SECONDARY,
            },
        };
        let raw_veh = veh_black.encode();
        assert_eq!(StateBagPacket::decode(&raw_veh), Some(veh_black));

        // 3. ext_action_flags (CLIMB | SWIM | SITTING) roundtrip inside exact 160-byte CoopStatePacket!
        let st = CoopStatePacket {
            flags: FLAG_IS_HOST | FLAG_SYNC_WORLD | FLAG_STORY_WANTED_SYNC,
            ext_action_flags: EXT_ACT_CLIMB | EXT_ACT_SWIM | EXT_ACT_SITTING,
            ..CoopStatePacket::default()
        };
        let raw_st = st.encode();
        assert_eq!(raw_st.len(), COOP_STATE_PACKET_SIZE);
        let dec_st = CoopStatePacket::decode(&raw_st).expect("decode state");
        assert_eq!(dec_st.flags, FLAG_IS_HOST | FLAG_SYNC_WORLD | FLAG_STORY_WANTED_SYNC);
        assert_eq!(dec_st.ext_action_flags, EXT_ACT_CLIMB | EXT_ACT_SWIM | EXT_ACT_SITTING);

        // 4. DamageHit trailing hit_seq roundtrips AND remains decodable via CoopEvent::decode!
        let raw_hit = CoopEvent::encode_damage_hit_with_seq(11, 22, 34.5, 0xABCD, 31086, false, 4099);
        assert_eq!(CoopEvent::peek_damage_hit_seq(&raw_hit), Some(4099));
        let dec_ev = CoopEvent::decode(&raw_hit).expect("decode DamageHit with seq");
        assert_eq!(
            dec_ev,
            CoopEvent {
                peer_id: 11,
                kind: CoopEventKind::DamageHit {
                    target_peer_id: 22,
                    damage: 34.5,
                    weapon_hash: 0xABCD,
                    bone_tag: 31086,
                    lethal: false,
                },
            }
        );
    }

    #[test]
    fn v430_story_coop_protocol_roundtrip_mtu_and_extensions() {
        // 1. All 12 new StorySyncMsg variants roundtrip cleanly and stay strictly inside 1160 B relay MTU!
        let max_blips: Vec<SyncedMissionBlip> = (0..STORY_BLIPS_MAX_PER_CHUNK as i32)
            .map(|i| SyncedMissionBlip {
                host_handle: 100 + i,
                style_hash: 0xA100 + i as u32,
                sprite_hash: 0xB200 + i as u32,
                is_radius: (i & 1) != 0,
                pos: [10.0 * i as f32, -20.0, 30.0],
                radius: 45.0,
                mods: alloc::vec![1, 2, 3, 4, 5, 6, 7, 8],
                name: alloc::string::String::from("Target Objective Marker Name 32B"),
            })
            .collect();
        let max_doors: Vec<SyncedDoorEntry> = (0..STORY_MISSION_MAX_DOORS as u64)
            .map(|i| SyncedDoorEntry {
                door_key: 0x9000_0000 + i,
                pos: [i as f32, 2.0, 3.0],
                model_hash: 0xD000 + i as u32,
                is_locked: (i & 1) == 0,
                open_ratio_q8: 128,
            })
            .collect();
        let max_objects: Vec<SyncedMissionObject> = (0..STORY_OBJECTS_MAX_PER_CHUNK as u16)
            .map(|i| SyncedMissionObject {
                net_id: 1 + i,
                model_hash64: 0x0B00_0000 + u64::from(i),
                pos: [1.0, 2.0, 3.0 + f32::from(i)],
                quat: [0.0, 0.0, 0.0, 1.0],
                flags: MISSION_OBJ_FLAG_DYNAMIC | MISSION_OBJ_FLAG_FROZEN,
            })
            .collect();
        let max_seated: Vec<WorldSyncSeatedOccupant> = (0..STORY_MISSION_MAX_SEATED_OCCUPANTS as u32)
            .map(|i| WorldSyncSeatedOccupant {
                ped_net_id: 1000 + i,
                veh_net_id: 10 + (i as u16 % 4),
                seat_idx: if i % 4 == 0 { -1 } else { (i % 4) as i8 - 1 },
                model_hash: 0x7000 + u64::from(i),
                weapon_hash: 0x9999,
                outfit_hash: 0x5555,
                flags: SEATED_OCC_FLAG_MISSION | SEATED_OCC_FLAG_HOSTILE,
            })
            .collect();

        let msgs = alloc::vec![
            StorySyncMsg::StoryModeConfig {
                story_coop: true,
                max_players: 4,
                designated_partner_peer_id: 77,
            },
            StorySyncMsg::MissionLifecycle {
                active: true,
                script_hash: 0x1234_5678,
                stage: 9,
                mission_retry_seq: 3,
                host_pos: [100.0, 200.0, 30.0],
                partner_pos: [102.0, 201.0, 30.0],
                partner_veh_nid: 14,
                partner_seat: 0,
            },
            StorySyncMsg::PartnerControl {
                kind: PARTNER_CTRL_SCRIPT_WARP,
                target_peer_id: 77,
                pos: [15.0, -25.0, 40.0],
                heading: 180.5,
                veh_nid: 14,
                seat: -1,
                model_hash: 0xCAFE_BABE,
            },
            StorySyncMsg::MissionFeed {
                channel: MISSION_FEED_CH_OBJECTIVE,
                seq: 42,
                duration_ms: 8500,
                style_or_speaker: 0x0001_0002,
                line1: alloc::string::String::from("MISSION OBJECTIVE"),
                body: alloc::string::String::from("Drive to the warehouse and secure the package."),
            },
            StorySyncMsg::MissionBlips {
                seq: 5,
                chunk_index: 0,
                total_chunks: 4,
                blips: max_blips,
            },
            StorySyncMsg::DoorSync { entries: max_doors },
            StorySyncMsg::InteriorPin {
                interior_pos: [350.0, -450.0, 12.0],
                interior_hash: 0xFACE_B00C,
                pin: true,
            },
            StorySyncMsg::MissionObjects {
                seq: 9,
                chunk_index: 0,
                total_chunks: 2,
                objects: max_objects,
            },
            StorySyncMsg::ScreenFade {
                fade_in: false,
                duration_ms: 500,
                hold_faded: true,
            },
            StorySyncMsg::ScriptCamFallback {
                active: true,
                mat_cols: [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [12.0, 34.0, 56.0, 1.0],
                ],
                fov_deg: 47.5,
            },
            StorySyncMsg::WorldEnvSync {
                weather_id: 7,
                hour: 21,
                minute: 45,
                snow_active: true,
                clock_paused: true,
                rain_level: 0.75,
            },
            StorySyncMsg::SeatedMissionOccupants {
                seq: 11,
                occupants: max_seated,
            },
        ];
        for (idx, msg) in msgs.into_iter().enumerate() {
            let pkt = StorySyncPacket {
                peer_id: 1,
                seq: idx as u16 + 1,
                flags: 0,
                msg,
            };
            let raw = pkt.encode();
            assert!(
                raw.len() <= 1160,
                "StorySyncMsg idx={idx} exceeded 1160 B relay MTU: {} B",
                raw.len()
            );
            assert_eq!(StorySyncPacket::decode(&raw), Some(pkt), "roundtrip failed for idx={idx}");
        }

        // 2. EVT_WORLD_NPC_DAMAGE trailing hit_seq roundtrip + backward-compatible decode.
        let npc_dmg = CoopEvent::encode_world_npc_damage_with_seq(9, 444, 28.5, 0x1111, false, 777);
        assert_eq!(CoopEvent::peek_world_npc_damage_seq(&npc_dmg), Some(777));
        assert_eq!(
            CoopEvent::decode(&npc_dmg),
            Some(CoopEvent {
                peer_id: 9,
                kind: CoopEventKind::WorldNpcDamage {
                    net_ent_id: 444,
                    damage: 28.5,
                    weapon_hash: 0x1111,
                    lethal: false,
                },
            })
        );
        let npc_dmg_legacy = CoopEvent {
            peer_id: 9,
            kind: CoopEventKind::WorldNpcDamage {
                net_ent_id: 444,
                damage: 28.5,
                weapon_hash: 0x1111,
                lethal: false,
            },
        }
        .encode();
        assert_eq!(CoopEvent::peek_world_npc_damage_seq(&npc_dmg_legacy), None);

        // 3. EVT_CUTSCENE_SYNC trailing self-heal ext roundtrip + backward-compatible decode.
        let cs_full = CoopEvent::encode_cutscene_sync_full(
            1,
            0xABCD_1234,
            12_500,
            0x5555_6666,
            [11.0, 22.0, 33.0],
            145.0,
        );
        assert_eq!(
            CoopEvent::peek_cutscene_sync_ext(&cs_full),
            Some((0x5555_6666, [11.0, 22.0, 33.0], 145.0))
        );
        assert_eq!(
            CoopEvent::decode(&cs_full),
            Some(CoopEvent {
                peer_id: 1,
                kind: CoopEventKind::CutsceneSync {
                    scene_hash: 0xABCD_1234,
                    time_ms: 12_500,
                },
            })
        );

        // 4. EVT_MISSION_VEH_CLAIM allows explicit release sentinel (-2).
        let rel = CoopEvent {
            peer_id: 3,
            kind: CoopEventKind::MissionVehClaim {
                ws_net_id: 88,
                seat_idx: MISSION_VEH_CLAIM_RELEASE,
            },
        };
        assert_eq!(CoopEvent::decode(&rel.encode()), Some(rel));

        // 5. BagKind::VehicleAppearance reserved byte [53] carries veh_type_icon with zero extra wire bytes.
        let bag = StateBagPacket {
            peer_id: 5,
            bag_seq: 1,
            flags: BAG_FLAG_FULL_SNAPSHOT,
            bag: BagKind::VehicleAppearance {
                veh_model_hash: 0x1234,
                primary_rgb: [10, 20, 30],
                secondary_rgb: [40, 50, 60],
                pearl_rgb: [0, 0, 0],
                wheel_rgb: [0, 0, 0],
                neon_rgb: [0, 0, 0],
                neon_flags: 0,
                plate: *b"HELI0001",
                mod_kit: 0,
                mods: Vec::new(),
                custom_paint_flags: 0,
            },
        };
        let raw_heli = bag.encode_with_veh_type_icon(VEH_TYPE_ICON_HELI);
        assert_eq!(raw_heli.len(), bag.encode().len());
        assert_eq!(StateBagPacket::peek_veh_type_icon(&raw_heli), VEH_TYPE_ICON_HELI);
        assert_eq!(StateBagPacket::decode(&raw_heli), Some(bag));

        // 6. WS_PED_FLAG_ALLY (+4000) and WS_PED_FLAG_FIRING (+1500) boost WorldSync NPC priority.
        let base_s = score_world_sync_ped_priority(25.0, WS_PED_FLAG_MISSION, 0, 100);
        let ally_s = score_world_sync_ped_priority(25.0, WS_PED_FLAG_MISSION | WS_PED_FLAG_ALLY, 0, 100);
        let fire_s = score_world_sync_ped_priority(25.0, WS_PED_FLAG_MISSION | WS_PED_FLAG_FIRING, 0, 100);
        assert_eq!(ally_s - base_s, 4_000);
        assert_eq!(fire_s - base_s, 1_500);
    }
}
