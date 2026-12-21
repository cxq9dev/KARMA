# Multiplayer Guide (KARMA Online, 1:1 Shared World & Multi-Region Relay)

Open **`Main Menu -> Online (Co-Op)`** in-game. When you are offline (or installed in **Trainer Only** mode), networking stays completely off with zero open sockets and zero CPU/GPU overhead.

The networking protocol (`crates/karma-mp-proto`, including the C99 cross-play header [`docs/MP_WIRE_PROTOCOL.md`](MP_WIRE_PROTOCOL.md)) and relay server (`crates/karma-relay`, bundled as `relay\karma-relay.exe` + `scripts\deploy-relay-ubuntu.sh`) are MIT open-source.

## Ways to Connect

### 1. Ultra-Clean 5-Row Menu & 1-Click Zero-Config Hosting (Easiest — Zero Port Forwarding)
- **5 Clean Root Rows (`Main Menu -> Online`):** **`Host Session`** (non-blocking 4-tier waterfall auto-copying your invite code, switching to `Session Status` / `Copy Invite Code` / `Leave Session` when live), **`Join by Code`** (smart clipboard peek + unified 6-char code / `host:port CODE` / direct `IP:Port` prompt), **`Public & LAN Lobbies`** (live unified browser showing nearby `[LAN]` and `[PUBLIC]` rooms together), **`Players & Teleport (N)`** (1 compact row per player opening a clean action drawer), and **`Session Options`** (`Display Name`, `Public Lobby`, `Lobby Name`, `Max Players`, `Friendly Fire`, `World Traffic & NPCs`, `HUD & Chat`, `Party Modes`, `Advanced Network`). Everything (traffic, NPCs, missions, cutscenes, radio, weather, time) syncs 1:1 automatically — zero confusing mode switches!
- **Three Built-In Official Public Relays (`US-West San Jose 147.224.15.4:27019`, `EU-Central Frankfurt 130.61.47.123:27019`, and `South America São Paulo 152.67.61.235:27019`, all with Alt STUN `:27020`):** Clicking **`Host Session`** on **`Auto`** probes all three DDoS-hardened US, EU, and South America relays in parallel and automatically picks the lowest-ping region (with transparent cross-region Room Code joining between US, EU, and South America players!), layered with zero-Tokio pure-`std` **UPnP IGD**, **NAT-PMP (RFC 6886)**, **RFC 5389 STUN**, **Global IPv6 Direct**, and **per-NIC `MYCB` v2 LAN/VPN/IPv6 multicast beacons** (advertising each adapter's own local IP so virtual VPN adapters never hide home Wi-Fi lobbies!).
- **Custom & Community Relays:** Enter bare hostnames (e.g. `play.example.com`, auto-defaulting to `:27019`) or `host:port`, with dual-stack IPv4/IPv6 DNS matching and a 1-click **Recent Custom Relays** list (up to 5 saved endpoints under `Session Options -> Advanced Network`).
- **Self-Hosted VPS or Windows Relay:** Deploy on Ubuntu 24.04 in 1 command with `sudo bash scripts/deploy-relay-ubuntu.sh --region us-east` (auto-downloads the zero-dependency static `karma-relay-linux-x86_64` ELF with built-in DDoS/griefing guards `--max-unauth-pps-per-ip` & `--max-rooms-per-ip`), or run `relay\karma-relay.exe --bind 0.0.0.0:27019 --region custom` on Windows. See [Relay Hosting Guide](RELAY_HOSTING.md).

### 2. Direct LAN / VPN Host (No Room Code)
- **Automatic Per-NIC LAN & VPN Discovery:** Every hosted session emits `MYCB` v2 beacons across every active IPv4 subnet (Wi-Fi, Ethernet, Radmin, ZeroTier) plus IPv6 multicast `ff02::1:27016`. Friends simply open **`Public & LAN Lobbies`** and click your `[LAN]` lobby in 1 click — zero IP typing needed!
- **Radmin VPN, ZeroTier, Hamachi, or Tailscale:** Connect everyone to the same virtual LAN and join directly from **`Public & LAN Lobbies`** or **`Join by Code`** (`<ip>:7788` for direct join, or `<ip>:27019` as a Custom relay). Automatic per-NIC IPv4 advertising, dual-stack socket draining, NAT port-drift rebinding, and a 30-second join streaming grace prevent mid-join disconnects.

### 3. Direct Internet / Port Forwarding & Firewall
- Forward **UDP `7788`** (gameplay), **UDP `27016–27018`** (LAN/P2P discovery), and **UDP `27019–27020`** (self-hosted relay / Alt STUN), or connect directly over Global IPv6 `[addr]:7788` (or let built-in UPnP IGD / NAT-PMP map it automatically!).
- **Windows Defender Firewall:** `Install-KARMA.cmd` automatically configures the **`KARMA DX12 Co-Op UDP`** inbound rule (`UDP 7788,27016-27020`, `Private` & `Domain` profiles) in `Online` / `Both` modes when elevated (or run **`Install-KARMA.cmd`** -> **`[5]`** anytime; removed automatically on uninstall).

## Relay Server CLI

```powershell
# Windows (default UDP port 27019)
.\relay\karma-relay.exe --bind 0.0.0.0:27019 --region custom

# Dual-stack IPv4 + IPv6 with secondary STUN port and DDoS/abuse caps
.\relay\karma-relay.exe --bind 0.0.0.0:27019 --bind-v6 [::]:27019 --stun-port 27020 --max-unauth-pps-per-ip 25 --max-rooms-per-ip 4 --region custom
```

For Ubuntu 24.04 systemd + UFW VPS deployment, see [Relay Hosting Guide](RELAY_HOSTING.md).

## Free-Roam Lobbies, Fair Play, HUD & Party Modes

- **Public Lobbies Browser (`Browse Public Lobbies`):** Mark lobbies **Public** or **Private**, set a custom lobby name, configure **`2–16` max players** (default `8`), and refresh or join open rooms in 1 click.
- **Fair Play & Host Moderation:** Toggle **`Fair Play (Disable God Mode in Lobby)`** to enforce fair PvP automatically (your local toggles restore cleanly when leaving the lobby), track per-player **`K/D`** and **`RTT ms`** on the live scoreboard, and moderate lobbies with **`Kick`** and **`Ban IP`**.
- **Free-Roam Multiplayer HUD (Lock-Free Atomic Snapshot + Multi-Rect 4K GPU Accelerated, Toggleable in `[coop]`):**
  - **Single-Line Top-Center Session Pill:** Renders `HOST · K7M-9P2 · 3/8 · Direct 18ms` (with live transport tier badge: `LAN`, `IPv6`, `Direct`, or `Relay`) from a lock-free atomic HUD snapshot (`0` 1-frame nametag/minimap/pill blinks, `0.00 ms` offline).
  - **Minimap Player Blips:** Renders colored player circles, vehicle diamonds, and host rings accurately inside the bottom-left minimap.
  - **Live Killfeed:** Top-right killfeed pills displaying weapon and headshot kills cleanly.
- **Automatic 1:1 Combat, Story Missions, Vehicle Equipment & Boarding:** Syncs real 1:1 gunfire (`EVT_GUNSHOT` with live weapon damage and aiming/shooting/reloading/melee animations) and anti-echo explosions (`EVT_EXPLOSION_EX`), full vehicle equipment (emergency lightbar strobing, horn, headlights/highbeams, convertible roof, burst tires `0..7`, per-vehicle radio emitter) with natural enter/exit vehicle boarding animations, live Story Mission objectives (`EVT_MISSION_OBJECTIVE` — accurate mid-mission detection, automatic Guest minimap objective blip, and a dynamic **`Teleport to Host's Objective`** shortcut in `Players & Teleport`), Priority-0 Story companion NPC sync (zero duplicate-protagonist conga-lines), and native lockstep cutscenes — all enabled automatically with zero extra menu toggles!
- **PvP & Quick Actions:** Toggle **`Friendly Fire`** for live weapon damage and ragdolls between players; use **`Auto-Teleport to Host on Join`**, **`Summon All Friends Here`**, and **`Teleport to Friend`**. Walk up to any friend's car and press your normal enter-vehicle button (**`F`** / **`Y`** / **`Triangle`**) to ride passenger and press it again to step out — zero menu toggles needed!
- **Party Modes (`Online -> Party Modes`):** **`Chaos Together (Synced)`**, **`Waypoint Street Race`**, **`Car Sumo / Infected Tag`**, and **`Sync Spooner Stunt Map to Friends`**.
- **Chat & Compass:** Press **`T`** anytime while connected for live text chat. Screen-edge arrows point toward friends, mission objectives, and race finishes.
- **Solo Test:** Toggle **`Loopback Test Peer ([::1] IPv6)`** to test locally on one PC.

## Stability, High-Latency Desync & Performance

- **Zero-Flicker 60 Hz LAN/Direct Lockstep, Clone Lockdown & Adaptive Bandwidth:** Real wall-clock `dt_s` drives smooth world-space PD angular-velocity tracking (`0.08 rad` deadband) and reverse-vs-brake decoding for remote vehicles (with automatic boat & guest-vehicle deduplication), 60 Hz LAN/Direct on-foot movement lockstep with smooth turn/walk reconciliation, smooth dead-reckoning world-sync with `2.5 s` wall-clock TTL and an `O(N)` vehicle cache, 34 config flags + per-tick reset flags keeping local AI from fighting remote players, distance-tiered TX pacing (`40 / 30 / 15 / 4 Hz`), and a lock-free atomic HUD snapshot (`0` blinks).
- **Crash-Hardened 60 Hz Sync:** Live-pool guards protect every remote vehicle, player, seat, damage, and ragdoll update, paired with a 250 m streaming bubble and safe player-detach before removing ride-along vehicles.
- **Smooth Remote Players & Visible Peer Vehicles:** Remote characters and vehicles use immediate join state bursts, guaranteed-resident streaming fallback models with seamless hot-upgrade once custom models finish loading, stale-entity auto-recovery, unlocked doors with non-jackable friend drivers, backward-compatible door/hood/trunk open-state sync (preserved even after a friend parks and exits), and seamless natural **`F`** / **`Y`** / **`Triangle`** passenger entry and exit.
- **Reliable PvP & Unkillable God Mode:** Host **`Friendly Fire`** state syncs cleanly to clients with reliable deduplicated hit packets and death/respawn state sync, while enabling **God Mode** blocks incoming PvP hits and lethal bypasses cleanly (unless **Fair Play** disables God Mode in that lobby).
- **1:1 Automatic Shared World (ON by Default, Up to 64 Vehicles + 64 NPCs) & Personal Autonomy:** Creating or joining a lobby automatically enables shared traffic, nearby pedestrians (configurable **`Synced Vehicles Cap`** `0..=64` and **`Synced NPCs Cap`** `0..=64` — up to `128` total synced entities via MTU-safe `<= 1200 B` chunking in `Session Options`), time of day, and weather — while strictly keeping every player's **Wanted Level / Stars, Cash, Loadout, Health/Armor, and Personal Vehicles** completely independent in Free-Roam! Scattered Co-Op HUD widgets (session bar, minimap blips, killfeed, nametags, compass, chat, party pills) upload via multi-rect DX12 dirty regions instead of copying a full 4K frame.
- **Zero-Drop Transport & Clean Disconnects:** `karma-relay` rate-limits per endpoint (`ip:port`, `1200 pps`, `60s` peer timeout), upgrades sessions seamlessly from relay to direct UDP (`0 ms` hop) with `< 2.5s` automatic fallback, and handles expired/closed rooms cleanly with zero error spam.
- **Firewall & Connection Troubleshooting:** See [Troubleshooting Guide](TROUBLESHOOTING.md#4-co-op-quick-join-clipboard-paste--firewall), [Relay Hosting Guide](RELAY_HOSTING.md), and [Wire Protocol Reference](MP_WIRE_PROTOCOL.md).

## What Syncs Today vs. Kept Independent / Not Synced

| Synced Live (1:1 Shared World) | Independent Per Player / Not Synced Yet |
| :--- | :--- |
| Player position, stance (stand/crouch/prone), aiming/shooting/reloading/melee, real gunfire & explosions, ragdoll, skins & outfits | **Independent:** Wanted Level / Stars, Cash / Bank, Weapons / Ammo Loadout & Personal Vehicles (in Free-Roam) |
| Live vehicles (HD LOD0 models, steering, sirens/lightbars, horn, headlights/highbeams, roof, burst tires `0..7`, doors, paint, mods, radio, natural boarding & conflict-free seats) | Breakable props, interior doors & local weather particles |
| Shared traffic & NPCs (up to `64` vehicles + `64` NPCs), Story companions, live mission objectives & minimap blips, native lockstep cutscenes, time & weather | Local client-only ambient particle effects |
| PvP weapon fire & damage (`Friendly Fire`), `T` chat, compass, street races, Chaos Together, Infected Tag & shared Spooner maps | Built-in voice chat (use Discord alongside `T` chat) |
