# Cross-Platform PC & Jailbroken PS5 Co-Op Architecture (`MYCP` v3 + `MYRL` v1)

This document describes the cleanroom cross-platform multiplayer wire architecture connecting Windows/Linux PC clients (`karma-dx12`) with jailbroken PlayStation 5 (`Prospero` / `etaHEN` / `kstuff` / `libhijacker`) homebrew plugins in the **exact same 6-character room code** without port forwarding.

---

## 1. Why PC and Jailbroken PS5 Are Wire-Compatible

Both platforms share identical binary data representation and standard UDP transport semantics:

| Dimension | Windows / Linux PC (`karma-dx12`) | Jailbroken PS5 (`Prospero` Homebrew) | Compatibility Guarantee |
| :--- | :--- | :--- | :--- |
| **CPU Architecture** | `x86-64` little-endian | AMD Zen 2 `x86-64` little-endian | Identical IEEE-754 `f32` and integer byte order |
| **Wire Specification** | Rust crate `crates/karma-mp-proto` (`#![no_std]` + `alloc`) | C99 header `crates/karma-mp-proto/include/karma_mp_proto.h` | Compile-time `KARMA_STATIC_ASSERT` + Rust ABI parity tests |
| **Socket API** | `std::net::UdpSocket` (IPv4 + IPv6 dual-stack) | FreeBSD-derived `libSceNet` (`sceNetSocket` UDP IPv4/IPv6) | Standard connectionless UDP datagrams |
| **MTU Ceiling** | `<= 1200` bytes per datagram | `<= 1200` bytes per datagram | Zero IP fragmentation across residential NAT / CGNAT / Wi-Fi |
| **Platform Identity** | `PlatformTag::PcWindows (1)` / `LinuxProton (3)` | `PlatformTag::Ps5Prospero (2)` (`[PS5]` HUD badge) | Carried in `MYCP` v3 `PKT_STATE`, `PKT_STATE_BAG`, `PKT_CHAT`, and `MYRL` v1 |

---

## 2. End-to-End Topology: Room Codes, NAT Hole-Punching & Relay Fallback

Players never need to expose public IP addresses or configure router port forwarding. A host creates a 6-character room code (using the 32-character unambiguous alphabet `ABCDEFGHJKLMNPQRSTUVWXYZ23456789`, formatted as `K7M-9P2`) via `karma-relay`:

```mermaid
flowchart LR
    PC["PC Host (Windows/Linux)\nRust karma-mp-proto\nPlatformTag = 1"]
    RLY["karma-relay (UDP :7799)\nMYRL v1 Room Rendezvous\n+ Transparent Relay"]
    PS5["Jailbroken PS5 Client\netaHEN / sceNetSocket (C99)\nPlatformTag = 2"]

    PC -->|"1. CreateRoom -> K7M-9P2"| RLY
    PS5 -->|"2. JoinRoom (K7M-9P2)"| RLY
    RLY -->|"3a. PeerIntro (PS5 public addr)"| PC
    RLY -->|"3b. RoomJoined (PC public addr)"| PS5
    PC <-->|"4. Direct UDP Hole-Punch (MYCP v3)"| PS5
    PC <-->|"5. CGNAT Fallback: RelayForward(MYCP v3)"| RLY
    RLY <-->|"5. Transparent Forward (Zero Echo)"| PS5
```

### Connection Lifecycle
1. **Room Creation:** The host sends `MYRL_MSG_CREATE_ROOM` to `karma-relay` and receives `MYRL_MSG_ROOM_CREATED` with a unique room code (e.g., `K7M-9P2`) and its observed public `WireAddr`.
2. **Room Join:** Any PC, Linux/Proton, or PS5 peer enters `K7M-9P2` (case-insensitive; dashes and spaces stripped) and sends `MYRL_MSG_JOIN_ROOM`.
3. **Simultaneous Hole-Punch Coordination:** `karma-relay` immediately sends:
   - `MYRL_MSG_ROOM_JOINED` (containing the full `PeerEndpoint` list) to the joining peer.
   - `MYRL_MSG_PEER_INTRO` (containing the new peer's public `WireAddr` and `PlatformTag`) to the host and all existing room members.
   - Both endpoints immediately transmit direct UDP `MYCP` v3 `PKT_HELLO` probes to punch open cone-NAT pinholes.
4. **Automatic Zero-Config Relay Fallback:** Until direct UDP packets arrive from a peer (or permanently behind strict symmetric NAT / carrier-grade NAT), either side wraps any `MYCP` v3 datagram inside `MYRL_MSG_RELAY_FORWARD`. The relay server forwards the exact bytes to the room (`target_peer_id = 0`) or a single peer (`target_peer_id != 0`) and **never echoes back to the sender**.
5. **Keepalive & Teardown:** Clients emit `MYRL_MSG_HEARTBEAT` every `5–10 s` (measuring live relay RTT via the server echo) and send `MYRL_MSG_LEAVE_ROOM` on exit. Silent peers are evicted after `30 s`, and abandoned empty rooms are reaped after `5 min`.

---

## 3. Protocol Summary (`MYCP` v3 + `MYRL` v1)

### `MYCP` v3 Packet Family (`version = 3`, `<= 1200` bytes)
| Kind | Constant | Size | Frequency | Purpose |
| :--- | :--- | :--- | :--- | :--- |
| `1` | `PKT_HELLO` | `160 B` fixed | On join / probe | Initial peer handshake & NAT hole-punch probe |
| `2` | `PKT_STATE` | `160 B` fixed | `30 Hz` active / `10 Hz` idle | Full ped/vehicle 6-DOF pose, velocity, steering angle, throttle/brake, lights/siren/horn/doors bitmask, stance, armor, walk archetype hash, room code, state-bag revision, and ragdoll impulse |
| `3` | `PKT_BYE` | `160 B` fixed | On leave | Clean peer departure notification |
| `4` | `PKT_EVENT` | `<= 80 B` | On action | Weapon shots, explosions, quick chat, teleport invite, PvP `DamageHit`, emotes, and summon-all |
| `5` | `PKT_WORLD_SYNC` | `<= 780 B` | `10 Hz` (proximity) | Host-authoritative nearby traffic (`<= 12`) and NPCs (`<= 12`), `32 B` each |
| `6` | `PKT_STATE_BAG` | `<= 256 B` | On-change (+ bounded retransmit) | Zero-bloat delta state bags: `PedAppearance` (up to `24` slot/item hashes + walk archetype), `VehicleAppearance` (paint RGBs, neon, plate, up to `24` custom mod hashes), `PlayerMeta` |
| `7` | `PKT_STORY_SYNC` | `<= 52 B` | On change / event | Story co-op mission state, cutscene skip vote, mission enemy damage sync, retry sync, mission vehicle sync |
| `8` | `PKT_PARTY_SYNC` | `<= 536 B` | On event / `5 Hz` race | Chaos broadcast, race control & progress, tag/sumo state, and `16`-prop Spooner map chunks |
| `9` | `PKT_CHAT` | `<= 160 B` | On user send | Live chat & emotes (`<= 24 B` name + `<= 120 B` UTF-8 text + platform badge) |

### Cross-Platform Simulation Invariants (`sync_math.rs`)
To maintain consistent driving physics and smooth animation across heterogeneous PC and PS5 frame rates:
- **100 ms Snapshot Jitter Buffer:** Chronologically buffers incoming `PKT_STATE` poses, interpolating position with a cubic Hermite spline (with linear fallback on sharp discontinuities) and orientation via shortest-arc Euler / quaternion `Slerp`.
- **Bounded Dead-Reckoning (`<= 450 ms`):** Extrapolates `pos + vel * dt` and `yaw + yaw_rate * dt` with gentle velocity damping above `250 ms` during transient Wi-Fi loss, preventing vehicles from flying through geometry.
- **Three-Tier Soft Reconciliation:**
  - `< 2.5 m` drift: `CorrectionMode::VelocityBlend` (blends proportional correction into target velocity so suspension and collisions stay intact).
  - `2.5..=6.0 m` drift: `CorrectionMode::SmoothLerp` (gradual positional step).
  - `> 6.0 m` drift: `CorrectionMode::HardSnap` (instant recovery after teleport or major desync).
- **Ragdoll Handoff:** Rather than streaming bone matrices over UDP, `ACT_RAGDOLL` plus quantized `ragdoll_vel_q[3]` (`bytes 152..158`) hands off local physics ragdoll simulation cleanly on both PC and PS5.

---

## 4. PS5 Jailbreak Plugin Integration (`etaHEN` / `kstuff` / `libhijacker`)

### Runtime Execution Model
On a jailbroken PS5 running `etaHEN` (with `kstuff` active for unsigned `fSELF` / plugin execution):
1. **Deployment Path:** Native plugins built with the open-source PS5 Payload SDK (`ps5-payload-dev`) or etaHEN Plugin SDK compile to a `.plugin` / `.sprx` (or standalone `.elf` helper) loaded from `/data/etaHEN/plugins/` or per-title `/data/etaHEN/game_plugins/<TITLEID>/`.
2. **Thread & Hook Discipline:**
   - Run UDP socket I/O (`sceNetRecvfrom` / `sceNetSendto`) on a lightweight dedicated `pthread` or non-blocking tick drain (`SCE_NET_SO_NBIO`) so network stalls never block the render/game loop.
   - Marshal decoded remote poses and state bags into a lock-free double buffer consumed on the target game's main simulation thread (hooked via `libhijacker` or an in-process PRX trampoline).
3. **Decoupled Platform RVA Tables & Canonical Hashes:**
   - **Never embed game-specific virtual offsets inside `karma_mp_proto.h` or `karma-relay`.**
   - The PS5 plugin loads its own Prospero title-build offset table (external JSON/config in `/data/karma/`), while exchanging **canonical asset hashes** (`ped_model`, `veh_model`, `weapon_hash`, wardrobe `(slot_hash, item_hash)`, vehicle `(slot_hash, mod_hash)`, and `mission_hash`) over `MYCP` v3.
   - Because asset hashes are platform-neutral identifiers, a PC player's outfit, paint RGB, vehicle mods, and mission stage resolve natively on the PS5 side using the console's own loaded asset pools.

---

## 5. Working C99 `sceNet` Cross-Play Client Skeleton

The skeleton below compiles directly against `crates/karma-mp-proto/include/karma_mp_proto.h`. Define `KARMA_PS5_PROSPERO` when building with the OpenOrbis / PS5 Payload SDK (`<orbis/Net.h>`), or leave it undefined to compile and test the exact same C99 state machine on POSIX/FreeBSD/Linux against a live `karma-relay` and PC host.

```c
/*
 * ps5_crossplay_client.c — Minimal C99 MYCP v3 + MYRL v1 Client for Jailbroken PS5 (sceNet)
 *
 * Build (PS5 Payload SDK / OpenOrbis):
 *   clang -std=c99 -O2 -DKARMA_PS5_PROSPERO -I../crates/karma-mp-proto/include \
 *         ps5_crossplay_client.c -lSceNet -o karma_ps5_coop.elf
 *
 * Build (Desktop POSIX dry-run against live karma-relay):
 *   cc -std=c99 -O2 -I../crates/karma-mp-proto/include ps5_crossplay_client.c -o ps5_sim
 */

#include "karma_mp_proto.h"

#include <stdio.h>
#include <stdlib.h>

#ifdef KARMA_PS5_PROSPERO
#include <orbis/Net.h>
#include <orbis/libkernel.h>

typedef SceNetSockaddrIn net_addr_in_t;
typedef SceNetSockaddr   net_addr_t;
typedef SceNetSocklen_t  net_socklen_t;

static int net_open_udp_nonblocking(void) {
    sceNetInit();
    int s = sceNetSocket("karma_mp_v3", SCE_NET_AF_INET, SCE_NET_SOCK_DGRAM, 0);
    if (s < 0) return s;
    int nbio = 1;
    sceNetSetsockopt(s, SCE_NET_SOL_SOCKET, SCE_NET_SO_NBIO, &nbio, sizeof(nbio));
    SceNetSockaddrIn local;
    memset(&local, 0, sizeof(local));
    local.sin_len = sizeof(local);
    local.sin_family = SCE_NET_AF_INET;
    local.sin_port = sceNetHtons(0); /* ephemeral UDP port */
    local.sin_addr.s_addr = 0;       /* INADDR_ANY */
    sceNetBind(s, (const SceNetSockaddr *)&local, sizeof(local));
    return s;
}

static void net_make_v4(net_addr_in_t *out, uint8_t a, uint8_t b, uint8_t c, uint8_t d, uint16_t port) {
    memset(out, 0, sizeof(*out));
    out->sin_len = sizeof(*out);
    out->sin_family = SCE_NET_AF_INET;
    out->sin_port = sceNetHtons(port);
    uint8_t oct[4] = {a, b, c, d};
    memcpy(&out->sin_addr.s_addr, oct, 4u);
}

static ssize_t net_send(int s, const void *buf, size_t len, const net_addr_in_t *dst) {
    return sceNetSendto(s, buf, len, 0, (const net_addr_t *)dst, sizeof(*dst));
}

static ssize_t net_recv(int s, void *buf, size_t cap, net_addr_in_t *src) {
    net_socklen_t slen = sizeof(*src);
    return sceNetRecvfrom(s, buf, cap, 0, (net_addr_t *)src, &slen);
}

static void net_close(int s) { sceNetSocketClose(s); }
static void sleep_ms(uint32_t ms) { sceKernelUsleep(ms * 1000u); }

#else /* Standard POSIX / FreeBSD socket backend for desktop verification */

#include <arpa/inet.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>

typedef struct sockaddr_in net_addr_in_t;
typedef struct sockaddr    net_addr_t;
typedef socklen_t          net_socklen_t;

static int net_open_udp_nonblocking(void) {
    int s = socket(AF_INET, SOCK_DGRAM, 0);
    if (s < 0) return s;
    int flags = fcntl(s, F_GETFL, 0);
    fcntl(s, F_SETFL, flags | O_NONBLOCK);
    return s;
}

static void net_make_v4(net_addr_in_t *out, uint8_t a, uint8_t b, uint8_t c, uint8_t d, uint16_t port) {
    memset(out, 0, sizeof(*out));
    out->sin_family = AF_INET;
    out->sin_port = htons(port);
    uint8_t oct[4] = {a, b, c, d};
    memcpy(&out->sin_addr.s_addr, oct, 4u);
}

static ssize_t net_send(int s, const void *buf, size_t len, const net_addr_in_t *dst) {
    return sendto(s, buf, len, 0, (const net_addr_t *)dst, sizeof(*dst));
}

static ssize_t net_recv(int s, void *buf, size_t cap, net_addr_in_t *src) {
    net_socklen_t slen = sizeof(*src);
    return recvfrom(s, buf, cap, 0, (net_addr_t *)src, &slen);
}

static void net_close(int s) { close(s); }
static void sleep_ms(uint32_t ms) { usleep(ms * 1000u); }

#endif

/* Example game-hook callbacks (populated by the PS5 plugin's per-title RVA table). */
static void ps5_read_local_player(mycp_state_wire_t *st, uint16_t seq, uint32_t now_ms) {
    st->seq = seq;
    st->tx_stamp_ms = now_ms;
    st->pos[0] = 100.0f;
    st->pos[1] = 200.0f;
    st->pos[2] = 15.0f;
    st->health_pct = 100u;
    st->stance = MYCP_STANCE_STAND;
}

static void ps5_apply_remote_peer(const mycp_state_wire_t *remote) {
    /* Marshal remote->peer_id, remote->pos, remote->vel, remote->veh_flags, etc.
     * into the main-thread simulation buffer for smooth velocity-blended playback. */
    (void)remote;
}

int karma_ps5_coop_run(const char *room_code_str, uint8_t rly_ip[4], uint16_t rly_port, uint32_t local_peer_id) {
    uint8_t room_code[6];
    if (!myrl_room_code_parse(room_code_str, room_code)) {
        return -1;
    }

    int sock = net_open_udp_nonblocking();
    if (sock < 0) {
        return -2;
    }

    net_addr_in_t relay_addr;
    net_make_v4(&relay_addr, rly_ip[0], rly_ip[1], rly_ip[2], rly_ip[3], rly_port);

    uint8_t tx_buf[MYCP_MAX_UDP_PAYLOAD];
    uint8_t rx_buf[MYCP_MAX_UDP_PAYLOAD];

    /* 1. Join room on karma-relay with PlatformTag = Ps5Prospero (2). */
    size_t join_len = myrl_encode_join_room(
        room_code, local_peer_id, MYCP_PLATFORM_PS5_PROSPERO,
        MYCP_DEFAULT_PORT, "PS5Player", tx_buf, sizeof(tx_buf)
    );
    net_send(sock, tx_buf, join_len, &relay_addr);

    /* 2. Prepare reusable 160-byte MYCP v3 state packet. */
    mycp_state_wire_t local_state;
    mycp_state_init(&local_state, MYCP_PKT_STATE, local_peer_id, MYCP_PLATFORM_PS5_PROSPERO);
    memcpy(local_state.name, "PS5Player", 9u);
    memcpy(local_state.room_code, room_code, 6u);

    /* 3. Main 30 Hz network loop (send state + drain incoming MYRL/MYCP datagrams). */
    for (uint32_t tick = 0; tick < 300u; ++tick) {
        uint32_t now_ms = tick * 33u;
        ps5_read_local_player(&local_state, (uint16_t)tick, now_ms);

        uint8_t state_raw[MYCP_STATE_PACKET_SIZE];
        mycp_state_encode(&local_state, state_raw);

        /* Wrap in MYRL RelayForward so CGNAT/symmetric NAT works immediately. */
        size_t fwd_len = myrl_encode_relay_forward(
            room_code, local_peer_id, 0u, state_raw, sizeof(state_raw), tx_buf, sizeof(tx_buf)
        );
        if (fwd_len > 0u) {
            net_send(sock, tx_buf, fwd_len, &relay_addr);
        }

        /* Periodic 5-second relay heartbeat keepalive. */
        if ((tick % 150u) == 0u) {
            size_t hb_len = myrl_encode_heartbeat(room_code, local_peer_id, now_ms, tx_buf, sizeof(tx_buf));
            net_send(sock, tx_buf, hb_len, &relay_addr);
        }

        /* Non-blocking receive drain (handles both relayed MYRL and direct punched MYCP). */
        for (int i = 0; i < 16; ++i) {
            net_addr_in_t from;
            ssize_t n = net_recv(sock, rx_buf, sizeof(rx_buf), &from);
            if (n <= 0) break;

            myrl_header_t rhdr;
            if (myrl_decode_header(rx_buf, (size_t)n, &rhdr)) {
                if (rhdr.msg_kind == MYRL_MSG_RELAY_FORWARD && rhdr.payload_len > 16u) {
                    const uint8_t *inner = rx_buf + 24u;
                    size_t inner_len = (size_t)rhdr.payload_len - 16u;
                    mycp_state_wire_t remote;
                    if (mycp_state_decode(inner, inner_len, &remote)) {
                        ps5_apply_remote_peer(&remote);
                    }
                } else if (rhdr.msg_kind == MYRL_MSG_PEER_INTRO && rhdr.payload_len >= 60u) {
                    /* Extract peer public IPv4 from PeerEndpoint (offset 8 + 8 + 8 = 24) and send direct punch probe. */
                    myrl_peer_endpoint_t ep;
                    memcpy(&ep, rx_buf + 16u, sizeof(ep));
                    if (ep.public_addr.family == MYRL_ADDR_FAMILY_V4 && ep.public_addr.port != 0u) {
                        net_addr_in_t peer_addr;
                        net_make_v4(
                            &peer_addr,
                            ep.public_addr.octets[0], ep.public_addr.octets[1],
                            ep.public_addr.octets[2], ep.public_addr.octets[3],
                            ep.public_addr.port
                        );
                        net_send(sock, state_raw, sizeof(state_raw), &peer_addr);
                    }
                }
            } else {
                /* Direct NAT-punched MYCP v3 datagram! */
                mycp_state_wire_t remote;
                if (mycp_state_decode(rx_buf, (size_t)n, &remote)) {
                    ps5_apply_remote_peer(&remote);
                }
            }
        }
        sleep_ms(33u);
    }

    /* 4. Clean departure from room. */
    size_t leave_len = myrl_encode_leave_room(room_code, local_peer_id, tx_buf, sizeof(tx_buf));
    net_send(sock, tx_buf, leave_len, &relay_addr);
    net_close(sock);
    return 0;
}
```

---

## 6. Honest Verification Status

To keep engineering claims transparent and reproducible:

### Verified Live in Automated CI / Local PC Suite
- **Rust `#![no_std]` + `alloc` Wire Crate (`crates/karma-mp-proto`):** Compiles cleanly with `--no-default-features --release` and passes full round-trip, MTU (`<= 1200 B`), corrupt/NaN fuzz rejection, `no_std` math accuracy, jitter-buffer Hermite/Slerp/dead-reckoning, 3-tier velocity-blended correction, compass projection, race standings, and C99 packed struct/offset ABI parity tests.
- **Standalone Room-Code Relay (`crates/karma-relay`):** Compiled to a zero-dependency native binary (`karma-relay`) and live-tested over real UDP sockets with simulated `[PC]`, `[PS5]`, and `[LNX]` peers sharing a formatted `XXX-XXX` room code, verifying `PeerIntro` delivery, zero-echo `RelayForward` across all `MYCP` v3 packet families, 60 Hz x 4-client stress + fuzz rejection, idle peer/room eviction, per-IP rate limiting, and IPv4 <-> IPv6 dual-stack room interop.

### Requires Physical Jailbroken PS5 Hardware to Validate
- Compiling the C99 skeleton against a concrete `ps5-payload-dev` / `etaHEN` SDK toolchain and loading the resulting `.sprx`/`.elf` on physical Prospero firmware (`kstuff` + `libhijacker`).
- Measuring real console Wi-Fi/Ethernet `sceNetSocket` jitter and NAT pinhole timers against home routers.
- Populating and validating PS5 retail-build game RVA tables for reading local player state and spawning/updating remote proxy entities on console memory.
