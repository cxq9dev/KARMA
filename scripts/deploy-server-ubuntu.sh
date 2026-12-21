#!/usr/bin/env bash
# ==============================================================================
# KARMA Online — 1-Command Ubuntu 24.04 Dedicated Server Deployer
# ==============================================================================
# Hardened, idempotent installer for `karma-server` (authoritative multiplayer
# server with embedded SQLite persistence, sandboxed Lua 5.4 scripting, and
# automatic Master List registration).
#
# Quick start (run as root or with sudo):
#   sudo bash deploy-server-ubuntu.sh --name "My Community Server"
#   sudo bash deploy-server-ubuntu.sh --name "RP City" --port 27025 --max-players 32
#   sudo bash deploy-server-ubuntu.sh --binary ./karma-server --name "Private Squad" --password "secret"
#   sudo bash deploy-server-ubuntu.sh --uninstall
#
# Security guarantees:
#   - Runs as unprivileged system user `karma-server` (nologin shell)
#   - Strict systemd sandboxing (ProtectSystem=strict, ReadWritePaths restricted
#     to /opt/karma-server/data, empty capability bounding set, AF_INET/AF_INET6)
#   - Safe UFW setup: preserves active SSH port BEFORE enabling firewall
#   - Never overwrites an existing /opt/karma-server/server.toml unless --force-config is passed
# ==============================================================================

set -euo pipefail
IFS=$'\n\t'

# ---- Defaults ----------------------------------------------------------------
SERVER_NAME="KARMA Online Server"
SERVER_DESC="Dedicated KARMA Online server with SQLite persistence and Lua 5.4 resources."
SERVER_TAGS="freeroam,community"
PORT="27025"
BIND_V4="0.0.0.0"
PUBLIC_ADDR=""
MAX_PLAYERS="32"
PASSWORD=""
MASTER_RELAYS="147.224.15.4:27019,130.61.47.123:27019,152.67.61.235:27019"
AUTOSAVE_SECS="60"
INSTALL_ROOT="/opt/karma-server"
REPO_URL="https://github.com/cxq9dev/KARMA.git"
REPO_REF="main"
RELEASE_BASE_URL="https://github.com/cxq9dev/KARMA/releases/latest/download"
PREBUILT_BINARY=""
SOURCE_BUILD="0"
FORCE_CONFIG="0"
SSH_PORT=""
SKIP_UFW="0"
UNINSTALL="0"

SERVICE_NAME="karma-server"
SERVICE_USER="karma-server"
SERVICE_GROUP="karma-server"
INSTALL_BIN="/usr/local/bin/karma-server"
UNIT_FILE="/etc/systemd/system/${SERVICE_NAME}.service"
SYSCTL_FILE="/etc/sysctl.d/99-karma-server.conf"
BUILD_ROOT="/var/lib/karma-server-build"
RUST_MIN_MAJOR=1
RUST_MIN_MINOR=88

# ---- Logging helpers ---------------------------------------------------------
log_info()  { printf '[karma-server] %s\n' "$*"; }
log_ok()    { printf '[karma-server] [OK] %s\n' "$*"; }
log_warn()  { printf '[karma-server] [WARN] %s\n' "$*" >&2; }
log_err()   { printf '[karma-server] [ERROR] %s\n' "$*" >&2; }
die()       { log_err "$*"; exit 1; }

usage() {
    cat <<'EOF'
Usage: sudo bash deploy-server-ubuntu.sh [OPTIONS]

Options:
  --name <title>              Server display name shown in the Server Browser
                              (default: "KARMA Online Server")
  --description <text>        Server description shown in the detail panel
  --tags <csv>                Comma-separated tags (default: "freeroam,community")
  --port <1024-65535>         UDP listen port (default: 27025)
  --bind <ip>                 IPv4 bind address (default: 0.0.0.0)
  --public-addr <ip:port>     Optional advertised public IP:Port (auto-detected if omitted)
  --max-players <2-64>        Player cap (default: 32, max: 64)
  --password <secret>         Optional lobby password (default: none / open)
  --master-relays <csv>       Comma-separated master relay host:port list (empty to unlist)
                              (default: 147.224.15.4:27019,130.61.47.123:27019,152.67.61.235:27019)
  --autosave-secs <S>         SQLite player autosave interval in seconds (default: 60)
  --install-dir <path>        Server data/config root (default: /opt/karma-server)
  --binary <path>             Install a local precompiled Linux ELF binary directly
  --source-build              Force compiling from source with Cargo instead of downloading
  --repo <url>                Git repository URL for source build fallback
  --ref <branch|tag|sha>      Git ref for source build fallback (default: main)
  --force-config              Overwrite existing server.toml with CLI flags
  --ssh-port <port>           Override SSH TCP port kept open in UFW (default: auto-detect)
  --skip-ufw                  Do not modify UFW firewall rules
  --uninstall                 Stop service and remove binary, unit, sysctl, and UFW rule
                              (preserves /opt/karma-server/data/ SQLite database by default!)
  -h, --help                  Show this help message

Examples:
  sudo bash deploy-server-ubuntu.sh --name "US Freeroam" --port 27025 --max-players 32
  sudo bash deploy-server-ubuntu.sh --name "Private Friends" --password "my-pass"
  sudo bash deploy-server-ubuntu.sh --binary ./karma-server-linux-aarch64 --name "ARM64 RP"
  sudo bash deploy-server-ubuntu.sh --uninstall
EOF
}

require_uint() {
    local name="$1" val="$2"
    [[ "$val" =~ ^[0-9]+$ ]] || die "${name} must be a non-negative integer (got '${val}')"
}

toml_escape() {
    local s="$1"
    s="${s//\\/\\\\}"
    s="${s//\"/\\\"}"
    printf '%s' "$s"
}

parse_args() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --name)           [[ $# -ge 2 ]] || die "--name requires a value"; SERVER_NAME="$2"; shift 2 ;;
            --description)    [[ $# -ge 2 ]] || die "--description requires a value"; SERVER_DESC="$2"; shift 2 ;;
            --tags)           [[ $# -ge 2 ]] || die "--tags requires a value"; SERVER_TAGS="$2"; shift 2 ;;
            --port)           [[ $# -ge 2 ]] || die "--port requires a value"; PORT="$2"; shift 2 ;;
            --bind)           [[ $# -ge 2 ]] || die "--bind requires a value"; BIND_V4="$2"; shift 2 ;;
            --public-addr)    [[ $# -ge 2 ]] || die "--public-addr requires a value"; PUBLIC_ADDR="$2"; shift 2 ;;
            --max-players)    [[ $# -ge 2 ]] || die "--max-players requires a value"; MAX_PLAYERS="$2"; shift 2 ;;
            --password)       [[ $# -ge 2 ]] || die "--password requires a value"; PASSWORD="$2"; shift 2 ;;
            --master-relays)  [[ $# -ge 2 ]] || die "--master-relays requires a value"; MASTER_RELAYS="$2"; shift 2 ;;
            --autosave-secs)  [[ $# -ge 2 ]] || die "--autosave-secs requires a value"; AUTOSAVE_SECS="$2"; shift 2 ;;
            --install-dir)    [[ $# -ge 2 ]] || die "--install-dir requires a value"; INSTALL_ROOT="$2"; shift 2 ;;
            --binary)         [[ $# -ge 2 ]] || die "--binary requires a value"; PREBUILT_BINARY="$2"; shift 2 ;;
            --source-build)   SOURCE_BUILD="1"; shift ;;
            --repo)           [[ $# -ge 2 ]] || die "--repo requires a value"; REPO_URL="$2"; shift 2 ;;
            --ref)            [[ $# -ge 2 ]] || die "--ref requires a value"; REPO_REF="$2"; shift 2 ;;
            --force-config)   FORCE_CONFIG="1"; shift ;;
            --ssh-port)       [[ $# -ge 2 ]] || die "--ssh-port requires a value"; SSH_PORT="$2"; shift 2 ;;
            --skip-ufw)       SKIP_UFW="1"; shift ;;
            --uninstall)      UNINSTALL="1"; shift ;;
            -h|--help)        usage; exit 0 ;;
            *)                die "Unknown option: $1 (use --help)" ;;
        esac
    done

    require_uint "--port" "$PORT"
    if (( PORT < 1024 || PORT > 65535 )); then
        die "--port must be between 1024 and 65535 (got ${PORT})"
    fi
    require_uint "--max-players" "$MAX_PLAYERS"
    if (( MAX_PLAYERS < 2 || MAX_PLAYERS > 64 )); then
        die "--max-players must be between 2 and 64 (got ${MAX_PLAYERS})"
    fi
    require_uint "--autosave-secs" "$AUTOSAVE_SECS"
    if [[ -n "$SSH_PORT" ]]; then
        require_uint "--ssh-port" "$SSH_PORT"
        if (( SSH_PORT < 1 || SSH_PORT > 65535 )); then
            die "--ssh-port must be between 1 and 65535 (got ${SSH_PORT})"
        fi
    fi
}

require_root() {
    if [[ "$(id -u)" -ne 0 ]]; then
        die "Please run as root (e.g. sudo bash $0 --name \"My Server\")."
    fi
}

check_os() {
    if [[ -r /etc/os-release ]]; then
        # shellcheck disable=SC1091
        source /etc/os-release
        log_info "Detected OS: ${PRETTY_NAME:-unknown}"
        if [[ "${ID:-}" != "ubuntu" && "${ID:-}" != "debian" ]]; then
            log_warn "Designed for Ubuntu 24.04 LTS; continuing on ${ID:-unknown} (apt/systemd required)."
        fi
    fi
    command -v systemctl >/dev/null 2>&1 || die "systemd (systemctl) is required."
}

detect_ssh_port() {
    if [[ -n "$SSH_PORT" ]]; then
        printf '%s' "$SSH_PORT"
        return
    fi
    local detected=""
    if command -v sshd >/dev/null 2>&1; then
        detected="$(sshd -T 2>/dev/null | awk '/^port /{print $2; exit}' || true)"
    fi
    if [[ -z "$detected" && -r /etc/ssh/sshd_config ]]; then
        detected="$(awk '/^[[:space:]]*Port[[:space:]]+[0-9]+/{print $2; exit}' /etc/ssh/sshd_config || true)"
    fi
    if [[ -z "$detected" || ! "$detected" =~ ^[0-9]+$ ]]; then
        detected="22"
    fi
    printf '%s' "$detected"
}

detect_public_ipv4() {
    local ip=""
    if command -v curl >/dev/null 2>&1; then
        ip="$(curl -4 -fsS --max-time 5 https://api.ipify.org 2>/dev/null || true)"
    fi
    if [[ "$ip" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        printf '%s' "$ip"
    else
        printf ''
    fi
}

do_uninstall() {
    log_info "Uninstalling ${SERVICE_NAME}..."
    if systemctl list-unit-files "${SERVICE_NAME}.service" >/dev/null 2>&1; then
        systemctl stop "${SERVICE_NAME}" 2>/dev/null || true
        systemctl disable "${SERVICE_NAME}" 2>/dev/null || true
    fi
    rm -f "$UNIT_FILE" "$INSTALL_BIN" "$SYSCTL_FILE"
    rm -rf "$BUILD_ROOT"
    systemctl daemon-reload
    sysctl --system >/dev/null 2>&1 || true

    if [[ "$SKIP_UFW" != "1" ]] && command -v ufw >/dev/null 2>&1; then
        ufw delete allow "${PORT}/udp" >/dev/null 2>&1 || true
    fi
    if id -u "$SERVICE_USER" >/dev/null 2>&1; then
        userdel "$SERVICE_USER" 2>/dev/null || true
    fi
    log_ok "Removed ${SERVICE_NAME} service and binary."
    log_info "Database and resources in ${INSTALL_ROOT} were preserved (delete manually if no longer needed)."
    exit 0
}

install_base_packages() {
    export DEBIAN_FRONTEND=noninteractive
    log_info "Installing base Ubuntu packages (ca-certificates, curl, ufw, iproute2)..."
    apt-get update -qq
    apt-get install -y -qq --no-install-recommends ca-certificates curl ufw iproute2
}

install_build_packages() {
    export DEBIAN_FRONTEND=noninteractive
    log_info "Installing source-build packages (git, build-essential, pkg-config)..."
    apt-get update -qq
    apt-get install -y -qq --no-install-recommends git build-essential pkg-config
}

ensure_rust_toolchain() {
    export RUSTUP_HOME="${BUILD_ROOT}/rustup"
    export CARGO_HOME="${BUILD_ROOT}/cargo"
    mkdir -p "$RUSTUP_HOME" "$CARGO_HOME"
    export PATH="${CARGO_HOME}/bin:${PATH}"

    local need_install="1"
    if command -v rustc >/dev/null 2>&1; then
        local ver major minor
        ver="$(rustc --version | awk '{print $2}')"
        major="${ver%%.*}"
        minor="${ver#*.}"; minor="${minor%%.*}"
        if [[ "$major" =~ ^[0-9]+$ && "$minor" =~ ^[0-9]+$ ]]; then
            if (( major > RUST_MIN_MAJOR || (major == RUST_MIN_MAJOR && minor >= RUST_MIN_MINOR) )); then
                need_install="0"
                log_info "Using existing rustc ${ver}"
            fi
        fi
    fi

    if [[ "$need_install" == "1" ]]; then
        log_info "Installing stable Rust toolchain (>= ${RUST_MIN_MAJOR}.${RUST_MIN_MINOR})..."
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
            | sh -s -- -y --profile minimal --default-toolchain stable --no-modify-path
        # shellcheck disable=SC1091
        source "${CARGO_HOME}/env"
    fi
    log_ok "Toolchain ready: $(rustc --version)"
}

build_or_install_binary() {
    local staged_bin=""
    local host_arch asset_name=""
    host_arch="$(uname -m 2>/dev/null || echo unknown)"

    case "$host_arch" in
        x86_64)  asset_name="karma-server-linux-x86_64" ;;
        aarch64|arm64) asset_name="karma-server-linux-aarch64" ;;
    esac

    if [[ -n "$PREBUILT_BINARY" ]]; then
        [[ -f "$PREBUILT_BINARY" ]] || die "Prebuilt binary not found: ${PREBUILT_BINARY}"
        staged_bin="$PREBUILT_BINARY"
        log_info "Installing prebuilt binary from ${PREBUILT_BINARY}"
    elif [[ "$SOURCE_BUILD" != "1" && -n "$asset_name" ]]; then
        mkdir -p "$BUILD_ROOT"
        local dl_url="${RELEASE_BASE_URL}/${asset_name}"
        local dl_bin="${BUILD_ROOT}/${asset_name}"
        log_info "Downloading prebuilt ${asset_name} from official GitHub Releases..."
        if curl --proto '=https' --tlsv1.2 -fsSL --retry 3 --connect-timeout 15 -o "${dl_bin}.tmp" "$dl_url"; then
            chmod 0755 "${dl_bin}.tmp"
            if head -c 4 "${dl_bin}.tmp" 2>/dev/null | grep -q $'\x7fELF' && "${dl_bin}.tmp" --help >/dev/null 2>&1; then
                mv -f "${dl_bin}.tmp" "$dl_bin"
                staged_bin="$dl_bin"
                log_ok "Verified native Linux ELF (${asset_name})."
            else
                rm -f "${dl_bin}.tmp"
                log_warn "Downloaded release file failed ELF/--help verification; falling back to source build."
            fi
        else
            rm -f "${dl_bin}.tmp"
            log_warn "Prebuilt binary unavailable at ${dl_url}; falling back to source build."
        fi
    fi

    local script_dir local_repo=""
    script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    if [[ -f "${script_dir}/../crates/karma-server/Cargo.toml" ]]; then
        local_repo="$(cd "${script_dir}/.." && pwd)"
    elif [[ -f "${script_dir}/crates/karma-server/Cargo.toml" ]]; then
        local_repo="$script_dir"
    fi

    if [[ -z "$staged_bin" ]]; then
        install_build_packages
        ensure_rust_toolchain

        local src_dir=""
        if [[ -n "$local_repo" ]]; then
            src_dir="$local_repo"
            log_info "Building from local checkout: ${src_dir}"
        else
            src_dir="${BUILD_ROOT}/src"
            mkdir -p "$BUILD_ROOT"
            if [[ -d "${src_dir}/.git" ]]; then
                log_info "Updating repository in ${src_dir} (ref: ${REPO_REF})..."
                git -C "$src_dir" fetch --depth 1 origin "$REPO_REF"
                git -C "$src_dir" checkout --force FETCH_HEAD
            else
                rm -rf "$src_dir"
                log_info "Cloning ${REPO_URL} (ref: ${REPO_REF})..."
                git clone --depth 1 --branch "$REPO_REF" "$REPO_URL" "$src_dir" \
                    || { git clone --depth 1 "$REPO_URL" "$src_dir" && git -C "$src_dir" fetch --depth 1 origin "$REPO_REF" && git -C "$src_dir" checkout --force FETCH_HEAD; }
            fi
        fi

        local jobs
        jobs="$(nproc 2>/dev/null || echo 2)"
        (( jobs > 4 )) && jobs=4
        log_info "Building karma-server (release, -j ${jobs})..."
        (
            cd "$src_dir"
            if [[ -f Cargo.lock ]]; then
                cargo build --release --locked -j "$jobs" -p karma-server --bin karma-server \
                    || cargo build --release -j "$jobs" -p karma-server --bin karma-server
            else
                cargo build --release -j "$jobs" -p karma-server --bin karma-server
            fi
        )
        staged_bin="${src_dir}/target/release/karma-server"
        [[ -x "$staged_bin" ]] || die "Expected built binary missing at ${staged_bin}"
    fi

    install -d -m 0755 /usr/local/bin
    install -m 0755 -o root -g root "$staged_bin" "${INSTALL_BIN}.new"
    mv -f "${INSTALL_BIN}.new" "$INSTALL_BIN"
    "${INSTALL_BIN}" --help >/dev/null 2>&1 || die "${INSTALL_BIN} failed --help self-test"
    log_ok "Installed binary: ${INSTALL_BIN}"
}

ensure_service_user() {
    if ! getent group "$SERVICE_GROUP" >/dev/null 2>&1; then
        groupadd --system "$SERVICE_GROUP"
    fi
    if ! id -u "$SERVICE_USER" >/dev/null 2>&1; then
        useradd \
            --system \
            --gid "$SERVICE_GROUP" \
            --no-create-home \
            --home-dir "$INSTALL_ROOT" \
            --shell /usr/sbin/nologin \
            --comment "KARMA Online Dedicated Server" \
            "$SERVICE_USER"
        log_ok "Created non-root system user: ${SERVICE_USER}"
    fi
}

apply_sysctl_tuning() {
    log_info "Applying UDP socket buffer tuning (${SYSCTL_FILE})..."
    cat >"$SYSCTL_FILE" <<'EOF'
# KARMA Online Dedicated Server — Low-jitter UDP socket tuning
net.core.rmem_max = 16777216
net.core.wmem_max = 16777216
net.core.rmem_default = 4194304
net.core.wmem_default = 4194304
net.core.netdev_max_backlog = 16384
EOF
    chmod 0644 "$SYSCTL_FILE"
    sysctl --load="$SYSCTL_FILE" >/dev/null 2>&1 || log_warn "Some sysctl keys were skipped (container/kernel restriction)."
}

stage_server_dirs_and_config() {
    install -d -m 0755 -o "$SERVICE_USER" -g "$SERVICE_GROUP" \
        "$INSTALL_ROOT" \
        "${INSTALL_ROOT}/data" \
        "${INSTALL_ROOT}/resources"

    # Seed official example Lua resources if present locally and not yet copied.
    local script_dir res_src=""
    script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    for cand in "${script_dir}/../examples/server-resources" "${script_dir}/../resources" "${BUILD_ROOT}/src/examples/server-resources"; do
        if [[ -d "$cand" ]]; then
            res_src="$cand"
            break
        fi
    done
    if [[ -n "$res_src" ]]; then
        for rname in freeroam-core rp-starter; do
            if [[ -d "${res_src}/${rname}" && ! -d "${INSTALL_ROOT}/resources/${rname}" ]]; then
                cp -a "${res_src}/${rname}" "${INSTALL_ROOT}/resources/${rname}"
                chown -R "${SERVICE_USER}:${SERVICE_GROUP}" "${INSTALL_ROOT}/resources/${rname}"
                log_ok "Installed example Lua resource: ${INSTALL_ROOT}/resources/${rname}"
            fi
        done
    fi

    local cfg_file="${INSTALL_ROOT}/server.toml"
    if [[ ! -f "$cfg_file" || "$FORCE_CONFIG" == "1" ]]; then
        local relays_toml=""
        if [[ -n "$MASTER_RELAYS" ]]; then
            local IFS=','
            local r
            for r in $MASTER_RELAYS; do
                r="${r//[[:space:]]/}"
                [[ -n "$r" ]] || continue
                if [[ -n "$relays_toml" ]]; then
                    relays_toml="${relays_toml}, \"$(toml_escape "$r")\""
                else
                    relays_toml="\"$(toml_escape "$r")\""
                fi
            done
        fi

        local pub_line=""
        if [[ -n "$PUBLIC_ADDR" ]]; then
            pub_line="public_addr = \"$(toml_escape "$PUBLIC_ADDR")\""
        else
            pub_line="# public_addr = \"your.public.ip:${PORT}\""
        fi

        local pass_line=""
        if [[ -n "$PASSWORD" ]]; then
            pass_line="password = \"$(toml_escape "$PASSWORD")\""
        else
            pass_line="password = \"\""
        fi

        cat >"$cfg_file" <<EOF
# KARMA Online Dedicated Server Configuration
name = "$(toml_escape "$SERVER_NAME")"
description = "$(toml_escape "$SERVER_DESC")"
tags = "$(toml_escape "$SERVER_TAGS")"
bind_addr = "$(toml_escape "${BIND_V4}:${PORT}")"
${pub_line}
max_players = ${MAX_PLAYERS}
${pass_line}
master_relays = [${relays_toml}]
db_path = "data/karma_server.db"
resources_dir = "resources"
autosave_secs = ${AUTOSAVE_SECS}
EOF
        chown "${SERVICE_USER}:${SERVICE_GROUP}" "$cfg_file"
        chmod 0640 "$cfg_file"
        log_ok "Wrote configuration: ${cfg_file}"
    else
        log_info "Preserved existing ${cfg_file} (pass --force-config to overwrite)."
    fi
}

write_systemd_unit() {
    cat >"$UNIT_FILE" <<EOF
[Unit]
Description=KARMA Online Dedicated Server (SQLite + Lua 5.4)
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=${SERVICE_USER}
Group=${SERVICE_GROUP}
WorkingDirectory=${INSTALL_ROOT}
ExecStart=${INSTALL_BIN} --config ${INSTALL_ROOT}/server.toml
Restart=on-failure
RestartSec=3
LimitNOFILE=65535

# Hardened sandboxing
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=${INSTALL_ROOT}/data ${INSTALL_ROOT}/resources
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictNamespaces=true
RestrictRealtime=true
RestrictSUIDSGID=true
LockPersonality=true
CapabilityBoundingSet=
AmbientCapabilities=
RestrictAddressFamilies=AF_INET AF_INET6

StandardOutput=journal
StandardError=journal
SyslogIdentifier=${SERVICE_NAME}

[Install]
WantedBy=multi-user.target
EOF
    chmod 0644 "$UNIT_FILE"
    systemctl daemon-reload
    systemctl enable "${SERVICE_NAME}" >/dev/null
    systemctl restart "${SERVICE_NAME}"
    sleep 1
    systemctl is-active --quiet "${SERVICE_NAME}" || {
        journalctl -u "${SERVICE_NAME}" -n 30 --no-pager >&2 || true
        die "${SERVICE_NAME} failed to start; inspect logs above."
    }
    log_ok "Started hardened systemd unit: ${SERVICE_NAME}.service"
}

configure_ufw() {
    if [[ "$SKIP_UFW" == "1" ]]; then
        log_info "Skipping UFW firewall changes (--skip-ufw)."
        return
    fi
    if ! command -v ufw >/dev/null 2>&1; then
        log_warn "ufw not installed; open UDP ${PORT} manually in your host/cloud firewall."
        return
    fi
    local ssh_p
    ssh_p="$(detect_ssh_port)"
    log_info "Configuring UFW (preserving SSH TCP ${ssh_p}, allowing UDP ${PORT})..."
    ufw allow "${ssh_p}/tcp" comment "SSH" >/dev/null
    ufw allow "${PORT}/udp" comment "KARMA Online Dedicated Server" >/dev/null
    if ufw status | grep -qi "Status: inactive"; then
        ufw --force enable >/dev/null
    fi
    log_ok "UFW active: UDP ${PORT} open (SSH TCP ${ssh_p} preserved)."
}

print_summary() {
    local pub_ip="${PUBLIC_ADDR%%:*}"
    if [[ -z "$pub_ip" ]]; then
        pub_ip="$(detect_public_ipv4)"
    fi
    local join_addr="${pub_ip:-<YOUR-VPS-IP>}:${PORT}"

    printf '\n'
    printf '==============================================================================\n'
    printf '  KARMA Online Dedicated Server is LIVE!\n'
    printf '==============================================================================\n'
    printf '  Service     : %s.service (active)\n' "$SERVICE_NAME"
    printf '  Config      : %s/server.toml\n' "$INSTALL_ROOT"
    printf '  SQLite DB   : %s/data/karma_server.db\n' "$INSTALL_ROOT"
    printf '  Resources   : %s/resources/\n' "$INSTALL_ROOT"
    printf '  UDP Listen  : %s:%s\n' "$BIND_V4" "$PORT"
    printf '  Direct Join : %s\n' "$join_addr"
    printf '  Master List : %s\n' "${MASTER_RELAYS:-unlisted (private)}"
    printf '\n'
    printf '  Useful commands:\n'
    printf '    sudo systemctl status %s\n' "$SERVICE_NAME"
    printf '    sudo journalctl -u %s -f\n' "$SERVICE_NAME"
    printf '    sudo systemctl restart %s\n' "$SERVICE_NAME"
    printf '\n'
    printf '  Cloud Firewall Note (Oracle / AWS / Hetzner / DigitalOcean):\n'
    printf '    Also allow inbound UDP %s in your cloud provider Security List / Firewall.\n' "$PORT"
    printf '==============================================================================\n'
}

main() {
    parse_args "$@"
    require_root
    check_os
    if [[ "$UNINSTALL" == "1" ]]; then
        do_uninstall
    fi
    install_base_packages
    build_or_install_binary
    ensure_service_user
    apply_sysctl_tuning
    stage_server_dirs_and_config
    write_systemd_unit
    configure_ufw
    print_summary
}

main "$@"
