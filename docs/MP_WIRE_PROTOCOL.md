# Multiplayer Wire Protocol & Cross-Play C99 Header (`MYCP` v3 + `MYRL` v1)

KARMA Online's wire protocol (`crates/karma-mp-proto`) and standalone C99 header (`crates/karma-mp-proto/include/karma_mp_proto.h`) are **MIT open-source** and designed for byte-for-byte cross-play compatibility across:

- **Windows PC (`x86-64`)** — `MYCP_PLATFORM_PC_WINDOWS (1)`
- **PlayStation 5 (`x86-64` FreeBSD/Prospero)** — `MYCP_PLATFORM_PS5_PROSPERO (2)`
- **Linux / SteamOS / Proton (`x86-64` / `ARM64`)** — `MYCP_PLATFORM_LINUX_PROTON (3)`

All fields use **explicit little-endian encoding**, **zero dynamic memory allocation**, and **strict-aliasing-safe** serialization (`memcpy` + byte shifts). The C99 header depends only on `<stdbool.h>`, `<stddef.h>`, `<stdint.h>`, and `<string.h>` (zero `<math.h>` / `libm` dependency).

---

## 1. Protocol Overview & Constants

| Constant | Value | Meaning |
| :--- | :--- | :--- |
| `MYCP_MAGIC` / `MYCP_PROTO_VER` | `"MYCP"` / `3` | Peer-to-peer gameplay state, world sync, events, state bags, chat |
| `MYRL_MAGIC` / `MYRL_PROTO_VER` | `"MYRL"` / `1` | Room-code rendezvous, public lobbies, STUN/NAT hole-punching, transparent UDP relay |
| `MYCP_MAX_UDP_PAYLOAD` | `1200` bytes | Strict IPv4/IPv6 MTU-safe UDP datagram ceiling |
| `MYRL_MAX_INNER_PAYLOAD` | `1160` bytes | Max encapsulated `MYCP` payload inside `MYRL_MSG_RELAY_FORWARD` |
| `MYCP_DEFAULT_PORT` | `7788` (UDP) | Direct peer-to-peer gameplay port |
| `MYRL_VPS_DEFAULT_PORT` | `27019` (UDP) | Default regional/VPS relay & STUN port |
| `MYCP_STATE_PACKET_SIZE` | `160` bytes | Fixed size of `PKT_HELLO`, `PKT_STATE`, `PKT_BYE` (`mycp_state_wire_t`) |

---

## 2. `MYCP` v3 Gameplay Packet Kinds (`1..=10`)

Every `MYCP` packet begins with the 4-byte ASCII magic `"MYCP"`, version `3`, and 1-byte `kind`:

| `kind` | Constant | Size / Cap | Purpose |
| :---: | :--- | :--- | :--- |
| `1` | `MYCP_PKT_HELLO` | `160 B` fixed | Session handshake carrying `peer_id`, `platform`, UTF-8 name, and initial state |
| `2` | `MYCP_PKT_STATE` | `160 B` fixed | 30–60 Hz player & vehicle kinematics, stance, aim, headlights/siren, backward-compatible `door_mask` (byte `158`, bits `0..5` = FL/FR/RL/RR/Hood/Trunk mirrored with `veh_flags` bits `8..13` so `v3.6.0 <-> v3.6.1` stay 100% wire-compatible), host time & weather, `state_bag_rev` |
| `3` | `MYCP_PKT_BYE` | `160 B` fixed | Graceful leave notification |
| `4` | `MYCP_PKT_EVENT` | Variable | Reliable/transient gameplay events (`WEAPON_SHOT`, `EXPLOSION`, `QUICK_CHAT`, `TELEPORT_INVITE`, `DAMAGE_HIT`, `EMOTE_TRIGGER`, `SUMMON_ALL`) |
| `5` | `MYCP_PKT_WORLD_SYNC` | `12 + 32*N` (`<= 1164 B`) | 1:1 Shared World proximity sync: up to `12` traffic vehicles + `32` NPCs (`<= 36` total) per datagram |
| `6` | `MYCP_PKT_STATE_BAG` | Variable | Appearance & metadata snapshots (`PED_APPEARANCE` up to `24` items, `VEH_APPEARANCE` paint/neon + `24` mods, `PLAYER_META`) |
| `7` | `MYCP_PKT_STORY_SYNC` | Variable | Optional Story Co-Op sync (`MISSION_STATE`, `CUTSCENE_SKIP_VOTE`, `MISSION_ENEMY_HIT`, `MISSION_RETRY_SYNC`, `MISSION_VEHICLE_SYNC`) |
| `8` | `MYCP_PKT_PARTY_SYNC` | Variable | Party modes (`CHAOS_EVENT`, `RACE_CONTROL`, `RACE_PROGRESS`, `TAG_STATE`, `SPOONER_PROP_BATCH` up to `16` props) |
| `9` | `MYCP_PKT_CHAT` | Variable | Live text chat (`24 B` sender + `120 B` UTF-8 message, emote/system flags) |
| `10` | `MYCP_PKT_KILL_NOTICE` | Variable | Killfeed notification (`24 B` killer/victim/weapon names, PvP & headshot flags) |

### Validation Guards (Enforced in Both Rust and C99)

- **IEEE-754 Finite Check (`mycp_f32_is_finite`):** Rejects `NaN` and `±Inf` via raw `uint32_t` exponent bitmask without `<math.h>`.
- **Coordinate Bounds:** Positions must satisfy `|coord| < 100000.0f` (`MYCP_MAX_WORLD_COORD`); velocities must satisfy `|vel| < 1000.0f` (`MYCP_MAX_WORLD_VEL`).
- **Personal Autonomy:** `MYCP_PKT_STATE.wanted_level` is read-only HUD telemetry in Free-Roam; clients never mutate local wanted level, cash, or loadout from peer state packets.

---

## 3. `MYRL` v1 Rendezvous, STUN/NAT & Relay Messages (`1..=19`)

Every `MYRL` packet starts with an exact 8-byte header (`myrl_header_t`: `"MYRL"`, `version = 1`, `msg_kind`, `payload_len: u16 LE`):

### Core Room & Relay Messages (`1..=16`)

| `msg_kind` | Constant | Purpose |
| :---: | :--- | :--- |
| `1` / `2` | `MYRL_MSG_CREATE_ROOM` / `ROOM_CREATED` | Host creates a 6-character room code (e.g. `K7M9P2`) |
| `3` / `4` | `MYRL_MSG_JOIN_ROOM` / `ROOM_JOINED` | Client joins a room and receives `myrl_peer_endpoint_t` (`52 B`) entries for active peers |
| `5` / `16` | `MYRL_MSG_PEER_INTRO` / `PEER_REMOVED` | Broadcasts peer join/leave and public endpoints for NAT hole-punching |
| `6` | `MYRL_MSG_RELAY_FORWARD` | Zero-copy encapsulated `MYCP` datagram (`myrl_peek_relay_forward` inspects target without copying) |
| `7` / `8` / `9` | `HEARTBEAT` / `LEAVE_ROOM` / `ROOM_ERROR` | Keepalive, clean leave, structured error codes (`1..=10`) |
| `10` / `11` / `12` / `13` | `LIST_PUBLIC_ROOMS` / `PUBLIC_ROOMS` / `SET_ROOM_META` / `KICK_PEER` | Public lobby browser (`<= 16` listings), Fair Play / Friendly Fire flags, host moderation |
| `14` / `15` | `MYRL_MSG_PING` / `MYRL_MSG_PONG` | Lightweight RTT probing |

### Wave 4 Additive STUN, Multi-Region & Hole-Punch Messages (`17..=19`)

| `msg_kind` | Constant | Total Bytes | Wire Payload (Little-Endian after 8-byte Header) |
| :---: | :--- | :---: | :--- |
| `17` | `MYRL_MSG_STUN_PROBE` | `24 B` | `nonce: u32`, `client_ms: u64`, `probe_flags: u8` (`bit0 = want_alt_port`), `reserved[3]` |
| `18` | `MYRL_MSG_STUN_REFLECT` | `48 B` | `nonce: u32`, `client_ms: u64`, `region_id: u8`, `load_pct: u8`, `active_rooms: u16`, `alt_stun_port: u16`, `reserved: u16`, `observed_addr: myrl_wire_addr_t (20 B)` |
| `19` | `MYRL_MSG_PUNCH_SYNC` | `48 B` | `room_code[6]`, `nat_type: u8`, `punch_epoch: u8`, `sender_peer_id: u32`, `target_peer_id: u32`, `local_lan_addr: myrl_wire_addr_t (20 B)`, `tx_stamp_ms: u32` |

- **Region IDs (`MYRL_REGION_*`):** `0 = Auto`, `1 = US-East`, `2 = EU-Central`, `3 = SA`, `4 = AP-East`, `254 = Custom`, `255 = Local LAN`.
- **NAT Types (`MYRL_NAT_*`):** `0 = Unknown`, `1 = Open`, `2 = Cone`, `3 = Sequential`, `4 = Symmetric` — computed via `myrl_classify_nat(&ref_a, &ref_b, local_port)` from two distinct regional relays (or one relay with `--stun-port`).

---

## 4. C99 / PlayStation 5 Client Quick-Start

Include the single header directly in any C99, C11, or C++ project (compiles cleanly with `-Wall -Wextra -Werror` on Clang/LLVM FreeBSD/Prospero, GCC, and MSVC `/W4 /WX`):

```c
#include "karma_mp_proto.h"

void build_probe_and_state(uint8_t *udp_buf, size_t cap, uint32_t peer_id) {
    /* 1. Probe regional relay for RTT + external public address */
    myrl_stun_probe_wire_t probe = { 0 };
    probe.nonce = 0x12345678u;
    probe.client_ms = 1000u;
    size_t probe_len = myrl_encode_stun_probe(&probe, udp_buf, cap);
    /* sendto(sock, udp_buf, probe_len, ...) */
    (void)probe_len;

    /* 2. Encode a 160-byte MYCP v3 player state packet */
    mycp_state_wire_t st = { 0 };
    st.kind = MYCP_PKT_STATE;
    st.peer_id = peer_id;
    st.platform = MYCP_PLATFORM_PS5_PROSPERO;
    st.health_pct = 100u;
    size_t st_len = mycp_encode_state(&st, udp_buf, cap);
    (void)st_len;
}
```

Compile-time `KARMA_STATIC_ASSERT` guards inside `karma_mp_proto.h` automatically verify all packed struct sizes (`160`, `32`, `32`, `20`, `52`, `8`, `16`, `40`, `40`) against the Rust `crates/karma-mp-proto` test suite.
