# Self-Hosting a `karma-relay` Server (Ubuntu 24.04 VPS & Windows)

`karma-relay` is the MIT-licensed, zero-external-dependency UDP rendezvous, STUN / NAT hole-punch coordinator, and transparent fallback relay server for **KARMA Online** (`MYRL` v1 + `MYCP` v3).

Because ~85–90% of sessions upgrade automatically to direct peer-to-peer UDP via STUN hole-punching, a single entry-level VPS (such as an OVHcloud `VPS-1`, 1–4 vCPU / 2–4 GB RAM) easily serves hundreds of concurrent lobbies with minimal CPU and memory usage.

---

## 1. 1-Command Ubuntu 24.04 LTS Deployment (Recommended)

Run directly on any fresh Ubuntu 24.04 server as `root` (or with `sudo`):

```bash
# US-East regional node (default UDP port 27019)
sudo bash scripts/deploy-relay-ubuntu.sh --region us-east

# EU-Central node with higher room cap
sudo bash scripts/deploy-relay-ubuntu.sh --region eu-central --max-rooms 512

# Private/custom single-VPS node with secondary UDP STUN port for dual-port NAT detection
sudo bash scripts/deploy-relay-ubuntu.sh --region custom --stun-port 27020

# Install a precompiled Linux binary without compiling Rust on the VPS
sudo bash scripts/deploy-relay-ubuntu.sh --region sa --binary ./karma-relay
```

### What `deploy-relay-ubuntu.sh` Configures Automatically

- **Zero Rust / Zero Wine on `x86_64`:** Automatically downloads the prebuilt static-PIE `karma-relay-linux-x86_64` ELF directly from official GitHub Releases (verified `\x7fELF` + `--help` self-test), falling back to a Rust source build only on `aarch64`, offline hosts, or when `--source-build` is passed.
- **Built-In Application-Level DDoS & Griefing Guards:** Throttles unauthenticated control/STUN/listing traffic per source IP (`--max-unauth-pps-per-ip`, default `25` pps/IP — never affects authenticated gameplay packets) and caps concurrent rooms per IP (`--max-rooms-per-ip`, default `4`) to block lobby-slot exhaustion.
- **Zero Secrets:** No API keys, accounts, or private credentials are required or written to disk.
- **Unprivileged Service Account:** Creates a locked-down system user `karma` (`/usr/sbin/nologin`, no home directory).
- **Hardened `systemd` Unit (`/etc/systemd/system/karma-relay.service`):**
  - Automatic restart (`Restart=always`, `RestartSec=2s`), resource caps (`MemoryMax=512M`, `CPUQuota=90%`, `TasksMax=64`, `LimitNOFILE=65536`), and strict sandboxing (`ProtectSystem=strict`, `ProtectHome=true`, `MemoryDenyWriteExecute=true`, empty `CapabilityBoundingSet`, `RestrictAddressFamilies=AF_INET AF_INET6`).
- **UDP Kernel Buffer Tuning (`/etc/sysctl.d/99-karma-relay.conf`):** Raises `rmem_max` / `wmem_max` to `16 MB` and `netdev_max_backlog` to `16384` to prevent burst packet drops during 8–16 player sessions.
- **Safe `UFW` Firewall Rules:** Auto-detects your active SSH TCP port and applies `ufw limit <ssh>/tcp` **before** enabling UFW, opens `<port>/udp` (IPv4 + IPv6, plus optional `--stun-port`), and sets default deny incoming.
- **Dual-Stack IPv6:** Automatically binds `[::]:<port>` alongside `0.0.0.0:<port>` whenever the host has global IPv6 connectivity (override with `--bind-v6 off`).

---

## 2. Day-2 Operations, Upgrades & Removal

```bash
# Check service status and bound UDP socket
systemctl status karma-relay
ss -lunp | grep 27019

# Stream live journald metrics (active rooms, peers, PPS)
journalctl -u karma-relay -f

# Edit runtime flags without touching the systemd unit
sudo nano /etc/karma-relay/relay.env
sudo systemctl restart karma-relay

# Upgrade to the latest commit (idempotent atomic binary swap)
sudo bash scripts/deploy-relay-ubuntu.sh --region us-east

# Cleanly uninstall service, binary, sysctl, config, UFW rule, and service user
sudo bash scripts/deploy-relay-ubuntu.sh --uninstall
```

---

## 3. Connecting Clients to Your Custom Relay

- **In-Game (Quick):** Open **Online (Co-Op)**, set **Region** to **`Custom`**, enter `<your-vps-ip>:27019` (or `relay.yourdomain.com:27019`), and create or join rooms using 6-character codes.
- **Custom Multi-Region Directory (`karmaStuff\relays.json`):** Community hosts can override or extend the built-in regional directory without recompiling by dropping a `relays.json` alongside `karmaConfig.ini`.

---

## 4. Windows Self-Hosted Relay

Every Release `.zip` also bundles `relay\karma-relay.exe`:

```powershell
# IPv4 default (UDP 27019)
.\relay\karma-relay.exe --bind 0.0.0.0:27019 --region custom

# Dual-stack IPv4 + IPv6 with secondary STUN port and DDoS/abuse caps
.\relay\karma-relay.exe --bind 0.0.0.0:27019 --bind-v6 [::]:27019 --stun-port 27020 --max-unauth-pps-per-ip 25 --max-rooms-per-ip 4 --region custom
```

Forward **UDP `27019`** (and optional `--stun-port`) in your router/firewall when hosting from a home PC.
