# KARMA Online Dedicated Servers (`karma-server`)

`karma-server` is a standalone, authoritative multiplayer server for **KARMA Online** with embedded **SQLite** persistence, sandboxed **Lua 5.4** resource scripting, and automatic registration on the **KARMA Online Master List** so players can find and join your server from the Desktop Server Browser (`karma-online-launcher.exe`) or in-game under **`Online -> Public & LAN Lobbies`**.

- Works with any DirectX 12 runner supported by KARMA Online (`bins\online\dxgi.dll`, zero trainer cheats).
- Supports up to **64 players** per server (default **32**).
- Runs natively on **Windows (x64)** and **Linux (x86_64 & ARM64)** with zero external database or runtime dependencies.

---

## 1. Quick Start on Windows

### Option A: 1-Click GUI via KARMA Online Launcher (Easiest)
1. Download and extract **`KARMA-Online-v4.3.2-Windows-x64.zip`** from [Releases](https://github.com/cxq9dev/KARMA/releases/latest).
2. Open **`karma-online-launcher.exe`** and click the **`Host`** tab.
3. Fill in your Server Name, Description, Tags, Max Players (`2–64`), UDP Port (`27025`), optional Password, and toggle **Register on Public Master List**.
4. Click **`Start Server`** — the launcher writes `server.toml`, spawns `karma-server.exe`, and shows a live console where you can type `status`, `players`, `say <msg>`, `reload`, `kick <id>`, or `ban <uid> <reason>`.

### Option B: Command Line (`karma-server.exe`)
1. Run `.\karma-server.exe` once — if `server.toml` does not exist, it generates a default `server.toml` in the current folder.
2. Edit `server.toml` in Notepad and run `.\karma-server.exe` again (or pass `--config path\to\server.toml`).
3. Allow **inbound UDP `27025`** in Windows Defender Firewall and port-forward **UDP `27025`** on your router if hosting from home.

---

## 2. Quick Start on Ubuntu Linux (1 Command)

Use the bundled deployer [`scripts/deploy-server-ubuntu.sh`](../scripts/deploy-server-ubuntu.sh) on any Ubuntu 24.04 VPS (x86_64 or ARM64):

```bash
sudo bash scripts/deploy-server-ubuntu.sh \
  --name "My Community Freeroam" \
  --description "Persistent SQLite economy + Lua scripts" \
  --tags "freeroam,economy,lua" \
  --port 27025 \
  --max-players 32
```

What the script sets up automatically:
- Installs `/usr/local/bin/karma-server` (downloads the matching prebuilt Linux ELF or compiles from source).
- Creates an unprivileged `karma-server` system user and `/opt/karma-server/{server.toml,data/,resources/}`.
- Copies starter Lua resources (`freeroam-core`, `rp-starter`) into `/opt/karma-server/resources/`.
- Enables a hardened `systemd` service (`karma-server.service`) with UDP socket buffer tuning.
- Opens **UDP `27025`** in UFW while keeping your active SSH port open.

> **Cloud Firewall Reminder:** On Oracle Cloud, AWS, Hetzner, or DigitalOcean, also add an inbound **UDP `27025`** rule in your cloud provider's Security List / Firewall panel.

Manage the service anytime:

```bash
sudo systemctl status karma-server
sudo journalctl -u karma-server -f
sudo systemctl restart karma-server
```

---

## 3. Configuration (`server.toml`)

```toml
name = "My Community Server"
description = "Dedicated KARMA Online server with SQLite persistence and Lua 5.4 resources."
tags = "freeroam,community"
bind_addr = "0.0.0.0:27025"
# Optional: advertise an explicit public IP:Port (auto-detected via relay if omitted)
# public_addr = "203.0.113.10:27025"
max_players = 32
# Leave empty for an open public server, or set a password for private/whitelisted access
password = ""
# Master relays for Server Browser & in-game Public Lobbies (leave empty [] to unlist)
master_relays = ["147.224.15.4:27019", "130.61.47.123:27019", "152.67.61.235:27019"]
# Optional: server admins (matches persistent player_uid or case-insensitive display name; also editable via `op` / `deop`)
admins = []
db_path = "data/karma_server.db"
resources_dir = "resources"
autosave_secs = 60
```

| Field | Default | Description |
| :--- | :--- | :--- |
| `name` | `"KARMA Online Server"` | Server title shown in the Server Browser and in-game lobby list. |
| `description` | *(default summary)* | Longer description displayed in the Desktop Launcher detail panel. |
| `tags` | `"freeroam,community"` | Comma-separated tags indexed by the Server Browser search bar. |
| `bind_addr` | `"0.0.0.0:27025"` | Local UDP socket bind address and port. |
| `public_addr` | *(unset)* | Explicit `IP:Port` advertised to master relays when behind NAT/reverse proxy. |
| `max_players` | `32` | Maximum concurrent players (`2..=64`). |
| `password` | `""` | Optional lobby password; password-protected servers show a `[PW]` badge and prompt before joining. |
| `master_relays` | US-West + EU-Central + SA-East | Official relays (**US-West San Jose `147.224.15.4:27019`**, **EU-Central Frankfurt `130.61.47.123:27019`**, **South America São Paulo `152.67.61.235:27019`**) pinged every ~12 seconds. Set `[]` for an unlisted direct-IP server. |
| `admins` | `[]` | List of server admin `player_uid`s or case-insensitive display names granted operator permissions on join (also toggleable live via `op` / `deop`). |
| `db_path` | `"data/karma_server.db"` | Path to the embedded SQLite database file (WAL mode enabled automatically). |
| `resources_dir` | `"resources"` | Directory containing Lua 5.4 resource folders (`<name>/resource.toml` + `server.lua`). |
| `autosave_secs` | `60` | Periodic SQLite autosave interval for online player positions and stats. |

---

## 4. SQLite Persistence Schema (`data/karma_server.db`)

`karma-server` embeds SQLite in WAL mode (no external MySQL/MariaDB server required). All player accounts, inventories, vehicles, and custom Lua key-value data persist automatically across restarts:

| Table | Primary Key | Columns |
| :--- | :--- | :--- |
| `players` | `player_uid` | `display_name`, `first_seen`, `last_seen`, `banned`, `ban_reason`, `role`, `cash`, `bank`, `xp`, `level`, `last_x`, `last_y`, `last_z`, `last_heading`, `model_hash`, `outfit_json`, `kv_json` |
| `inventory` | `(player_uid, item_id)` | `label`, `qty`, `metadata_json`, `updated_at` |
| `vehicles` | `veh_uid` | `owner_uid`, `model_hash`, `plate`, `primary_rgb`, `secondary_rgb`, `mods_json`, `stored`, `garage_name`, `pos_x`, `pos_y`, `pos_z` |
| `server_kv` | `(namespace, key)` | `value_json`, `updated_at` |

Back up your server by copying `data/karma_server.db` (or using `sqlite3 data/karma_server.db ".backup backup.db"` while live).

---

## 5. Interactive Server Console Commands

When running `karma-server` in a terminal or inside the Desktop Launcher **`Host`** tab:

| Command | Effect |
| :--- | :--- |
| `status` | Prints server uptime, player count, loaded Lua resources, and master-relay status. |
| `players` | Lists connected players (`peer_id`, `player_uid`, display name, cash/bank, ping). |
| `say <message>` | Broadcasts a server announcement to every connected player's chat feed. |
| `kick <peer_id> [reason]` | Disconnects a connected player immediately. |
| `ban <player_uid> [reason]` | Marks a player banned in SQLite and kicks them if currently online. |
| `op <player_uid\|peer_id>` | Grants server operator permissions to a player by persistent UID or connected `peer_id`. |
| `deop <player_uid\|peer_id>` | Revokes server operator permissions from a player by persistent UID or connected `peer_id`. |
| `reload` | Reloads all Lua 5.4 resources from `resources_dir` live without restarting the server. |
| `stop` | Flushes all online profiles to SQLite and shuts down cleanly. |

---

## 6. How Players Connect

### Desktop Server Browser (`karma-online-launcher.exe`)
1. Open **`Settings`** once and point the launcher to your DirectX 12 runner `.exe` (choose `dxgi.dll`, or `version.dll` if you already run OptiScaler / ReShade / another `dxgi.dll` mod).
2. Open **`Servers`**, search or filter (`All`, `Has space`, `No password`, `Dedicated`), select a server, enter a password if required, and click **`Join`**.
3. The launcher stages the zero-cheats Online-Only DLL (`bins\online\dxgi.dll`), writes `karmaStuff\auto_join.json`, and launches your runner straight into the server.

### In-Game (`Online -> Public & LAN Lobbies`)
- Public dedicated servers also appear directly inside **`Online -> Public & LAN Lobbies`** tagged with **`[DEDICATED]`**, **`[LUA]`**, and **`[PW]`** (if password-locked), or players can connect directly via **`Online -> Join by Code`** using `IP:Port` (e.g. `203.0.113.10:27025`).

Next step: Write custom game modes, shops, jobs, and chat commands in [**Lua 5.4 Scripting Guide**](LUA_SCRIPTING.md).
