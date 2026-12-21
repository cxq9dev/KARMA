#!/usr/bin/env bash
# ==============================================================================
# KARMA DX12 / KARMA Online — 1-Command Ubuntu 24.04 Relay Server Deployer
# ==============================================================================
# Hardened, idempotent installer for `karma-relay` (MYRL v1 UDP rendezvous,
# automatic NAT hole-punching / STUN coordinator, and transparent UDP relay).
# Tuned for OVHcloud VPS-1 (1-4 vCPU, 2-4 GB RAM) and any Ubuntu 24.04 LTS host.
#
# Quick start (run as root or with sudo):
#   sudo bash deploy-relay-ubuntu.sh --region us-east
#   sudo bash deploy-relay-ubuntu.sh --region eu-central --port 27019
#   sudo bash deploy-relay-ubuntu.sh --region custom --stun-port 27020
#   sudo bash deploy-relay-ubuntu.sh --region sa --binary ./karma-relay
#   sudo bash deploy-relay-ubuntu.sh --uninstall
#
# Security guarantees:
#   - Zero secrets required or stored on disk
#   - Runs as unprivileged system user `karma` (nologin shell, no home dir)
#   - Strict systemd sandboxing (ProtectSystem=strict, MemoryDenyWriteExecute,
#     empty capability bounding set, AF_INET/AF_INET6 only)
#   - Safe UFW setup: preserves active SSH port BEFORE enabling firewall
# ==============================================================================

set -euo pipefail
IFS=$'\n\t'

# ---- Defaults (OVHcloud VPS-1 tuned) -----------------------------------------
REGION="us-east"
PORT="27019"
STUN_PORT="0"
BIND_V4="0.0.0.0"
BIND_V6="auto"
MAX_ROOMS="256"
PEER_TIMEOUT_SECS="60"
EMPTY_ROOM_TIMEOUT_SECS="300"
MAX_PPS_PER_IP="1200"
METRICS_INTERVAL_SECS="60"
REPO_URL="https://github.com/cxq9dev/KARMA.git"
REPO_REF="main"
RELEASE_BIN_URL="https://github.com/cxq9dev/KARMA/releases/latest/download/karma-relay-linux-x86_64"
PREBUILT_BINARY=""
SOURCE_BUILD="0"
SSH_PORT=""
SKIP_UFW="0"
UNINSTALL="0"

SERVICE_NAME="karma-relay"
SERVICE_USER="karma"
SERVICE_GROUP="karma"
INSTALL_BIN="/usr/local/bin/karma-relay"
CONFIG_DIR="/etc/karma-relay"
CONFIG_ENV="${CONFIG_DIR}/relay.env"
UNIT_FILE="/etc/systemd/system/${SERVICE_NAME}.service"
SYSCTL_FILE="/etc/sysctl.d/99-karma-relay.conf"
BUILD_ROOT="/var/lib/karma-relay-build"
RUST_MIN_MAJOR=1
RUST_MIN_MINOR=88

# ---- Logging helpers ---------------------------------------------------------
log_info()  { printf '[karma-relay] %s\n' "$*"; }
log_ok()    { printf '[karma-relay] [OK] %s\n' "$*"; }
log_warn()  { printf '[karma-relay] [WARN] %s\n' "$*" >&2; }
log_err()   { printf '[karma-relay] [ERROR] %s\n' "$*" >&2; }
die()       { log_err "$*"; exit 1; }

usage() {
    cat <<'EOF'
Usage: sudo bash deploy-relay-ubuntu.sh [OPTIONS]

Options:
  --region <slug>                  Region tag: us-east | eu-central | sa | ap-east | custom
                                   (default: us-east)
  --port <1024-65535>              Primary UDP relay listen port (default: 27019)
  --stun-port <0|1024-65535>       Optional secondary UDP STUN port for single-VPS dual-port
                                   NAT classification, 0=disabled (default: 0)
  --bind-v4 <ip>                   IPv4 bind address (default: 0.0.0.0)
  --bind-v6 <auto|off|ip>          IPv6 bind mode: auto (bind :: if global IPv6 exists),
                                   off, or explicit address like :: (default: auto)
  --max-rooms <N>                  Maximum concurrent rooms (default: 256)
  --peer-timeout-secs <S>          Idle peer eviction timeout in seconds (default: 60)
  --empty-room-timeout-secs <S>    Empty room retention timeout in seconds (default: 300)
  --max-pps-per-ip <N>             Per-endpoint UDP packets/sec limit, 0=off (default: 1200)
  --metrics-interval-secs <S>      Journald metrics interval in seconds, 0=off (default: 60)
  --repo <url>                     Git repository URL for source build fallback
                                   (default: https://github.com/cxq9dev/KARMA.git)
  --ref <branch|tag|sha>           Git ref for source build fallback (default: main)
  --release-url <url>              Override prebuilt static Linux x86_64 ELF download URL
  --source-build                   Force compiling from source instead of downloading prebuilt ELF
  --binary <path>                  Install an already-compiled Linux x86_64/arm64 binary
                                   directly (zero download, zero Rust toolchain)
  --ssh-port <port>                Override SSH TCP port kept open in UFW (default: auto-detect)
  --skip-ufw                       Do not modify UFW firewall rules
  --uninstall                      Stop service and cleanly remove binary, unit, sysctl, and UFW rule
  -h, --help                       Show this help message

Examples:
  sudo bash deploy-relay-ubuntu.sh --region us-east
  sudo bash deploy-relay-ubuntu.sh --region eu-central --max-rooms 512
  sudo bash deploy-relay-ubuntu.sh --region custom --stun-port 27020
  sudo bash deploy-relay-ubuntu.sh --region sa --binary /tmp/karma-relay
EOF
}

# ---- Validation helpers ------------------------------------------------------
require_uint() {
    local name="$1" val="$2"
    [[ "$val" =~ ^[0-9]+$ ]] || die "${name} must be a non-negative integer (got '${val}')"
}

validate_region() {
    case "$1" in
        us-east|eu-central|sa|ap-east|custom) ;;
        *)
            if [[ ! "$1" =~ ^[a-z0-9][a-z0-9-]{1,30}$ ]]; then
                die "Invalid --region '${1}'. Use us-east, eu-central, sa, ap-east, custom, or a lowercase slug [a-z0-9-]."
            fi
            ;;
    esac
}

parse_args() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --region)
                [[ $# -ge 2 ]] || die "--region requires a value"
                REGION="$2"; shift 2 ;;
            --port)
                [[ $# -ge 2 ]] || die "--port requires a value"
                PORT="$2"; shift 2 ;;
            --stun-port)
                [[ $# -ge 2 ]] || die "--stun-port requires a value"
                STUN_PORT="$2"; shift 2 ;;
            --bind-v4)
                [[ $# -ge 2 ]] || die "--bind-v4 requires a value"
                BIND_V4="$2"; shift 2 ;;
            --bind-v6)
                [[ $# -ge 2 ]] || die "--bind-v6 requires a value"
                BIND_V6="$2"; shift 2 ;;
            --max-rooms)
                [[ $# -ge 2 ]] || die "--max-rooms requires a value"
                MAX_ROOMS="$2"; shift 2 ;;
            --peer-timeout-secs)
                [[ $# -ge 2 ]] || die "--peer-timeout-secs requires a value"
                PEER_TIMEOUT_SECS="$2"; shift 2 ;;
            --empty-room-timeout-secs)
                [[ $# -ge 2 ]] || die "--empty-room-timeout-secs requires a value"
                EMPTY_ROOM_TIMEOUT_SECS="$2"; shift 2 ;;
            --max-pps-per-ip)
                [[ $# -ge 2 ]] || die "--max-pps-per-ip requires a value"
                MAX_PPS_PER_IP="$2"; shift 2 ;;
            --metrics-interval-secs)
                [[ $# -ge 2 ]] || die "--metrics-interval-secs requires a value"
                METRICS_INTERVAL_SECS="$2"; shift 2 ;;
            --repo)
                [[ $# -ge 2 ]] || die "--repo requires a value"
                REPO_URL="$2"; shift 2 ;;
            --ref)
                [[ $# -ge 2 ]] || die "--ref requires a value"
                REPO_REF="$2"; shift 2 ;;
            --release-url)
                [[ $# -ge 2 ]] || die "--release-url requires a value"
                RELEASE_BIN_URL="$2"; shift 2 ;;
            --source-build)
                SOURCE_BUILD="1"; shift ;;
            --binary)
                [[ $# -ge 2 ]] || die "--binary requires a value"
                PREBUILT_BINARY="$2"; shift 2 ;;
            --ssh-port)
                [[ $# -ge 2 ]] || die "--ssh-port requires a value"
                SSH_PORT="$2"; shift 2 ;;
            --skip-ufw)
                SKIP_UFW="1"; shift ;;
            --uninstall)
                UNINSTALL="1"; shift ;;
            -h|--help)
                usage; exit 0 ;;
            *)
                die "Unknown option: $1 (use --help)" ;;
        esac
    done

    validate_region "$REGION"
    require_uint "--port" "$PORT"
    if (( PORT < 1024 || PORT > 65535 )); then
        die "--port must be between 1024 and 65535 so the non-root service user needs no CAP_NET_BIND_SERVICE (got ${PORT})"
    fi
    require_uint "--stun-port" "$STUN_PORT"
    if (( STUN_PORT != 0 )); then
        if (( STUN_PORT < 1024 || STUN_PORT > 65535 )); then
            die "--stun-port must be 0 or between 1024 and 65535 (got ${STUN_PORT})"
        fi
        if (( STUN_PORT == PORT )); then
            die "--stun-port (${STUN_PORT}) must differ from primary --port (${PORT})"
        fi
    fi
    require_uint "--max-rooms" "$MAX_ROOMS"
    require_uint "--peer-timeout-secs" "$PEER_TIMEOUT_SECS"
    require_uint "--empty-room-timeout-secs" "$EMPTY_ROOM_TIMEOUT_SECS"
    require_uint "--max-pps-per-ip" "$MAX_PPS_PER_IP"
    require_uint "--metrics-interval-secs" "$METRICS_INTERVAL_SECS"
    if [[ -n "$SSH_PORT" ]]; then
        require_uint "--ssh-port" "$SSH_PORT"
        if (( SSH_PORT < 1 || SSH_PORT > 65535 )); then
            die "--ssh-port must be between 1 and 65535 (got ${SSH_PORT})"
        fi
    fi
}

require_root() {
    if [[ "$(id -u)" -ne 0 ]]; then
        die "Please run as root (e.g. sudo bash $0 --region ${REGION})."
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

has_global_ipv6() {
    if command -v ip >/dev/null 2>&1; then
        ip -6 addr show scope global 2>/dev/null | grep -q 'inet6 ' && return 0
    fi
    return 1
}

resolve_bind_v6() {
    case "$BIND_V6" in
        off|none|false|0)
            printf '' ;;
        auto)
            if has_global_ipv6; then
                printf '[::]:%s' "$PORT"
            else
                printf ''
            fi
            ;;
        \[*\]:*)
            printf '%s' "$BIND_V6" ;;
        *)
            printf '[%s]:%s' "${BIND_V6//[\[\]]/}" "$PORT" ;;
    esac
}

# ---- Uninstall path ----------------------------------------------------------
do_uninstall() {
    local prev_stun_port="$STUN_PORT"
    if [[ -r "$CONFIG_ENV" ]]; then
        local saved_stun=""
        saved_stun="$(awk -F= '/^KARMA_RELAY_STUN_PORT=/{print $2; exit}' "$CONFIG_ENV" || true)"
        if [[ "$saved_stun" =~ ^[0-9]+$ && "$saved_stun" != "0" ]]; then
            prev_stun_port="$saved_stun"
        fi
    fi

    log_info "Uninstalling ${SERVICE_NAME}..."
    if systemctl list-unit-files "${SERVICE_NAME}.service" >/dev/null 2>&1; then
        systemctl stop "${SERVICE_NAME}" 2>/dev/null || true
        systemctl disable "${SERVICE_NAME}" 2>/dev/null || true
    fi
    rm -f "$UNIT_FILE" "$INSTALL_BIN" "$SYSCTL_FILE"
    rm -rf "$CONFIG_DIR" "$BUILD_ROOT"
    systemctl daemon-reload
    sysctl --system >/dev/null 2>&1 || true

    if [[ "$SKIP_UFW" != "1" ]] && command -v ufw >/dev/null 2>&1; then
        ufw delete allow "${PORT}/udp" >/dev/null 2>&1 || true
        if [[ "$prev_stun_port" =~ ^[0-9]+$ ]] && (( prev_stun_port >= 1024 )); then
            ufw delete allow "${prev_stun_port}/udp" >/dev/null 2>&1 || true
        fi
    fi
    if id -u "$SERVICE_USER" >/dev/null 2>&1; then
        userdel "$SERVICE_USER" 2>/dev/null || true
    fi
    log_ok "Cleanly removed ${SERVICE_NAME}."
    exit 0
}

# ---- Package & Rust build helpers --------------------------------------------
install_base_packages() {
    export DEBIAN_FRONTEND=noninteractive
    log_info "Installing required Ubuntu packages..."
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
        log_info "Installing stable Rust toolchain (>= ${RUST_MIN_MAJOR}.${RUST_MIN_MINOR} for Edition 2024)..."
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
            | sh -s -- -y --profile minimal --default-toolchain stable --no-modify-path
        # shellcheck disable=SC1091
        source "${CARGO_HOME}/env"
    fi
    log_ok "Toolchain ready: $(rustc --version)"
}

build_or_install_binary() {
    local staged_bin=""
    local host_arch
    host_arch="$(uname -m 2>/dev/null || echo unknown)"

    if [[ -n "$PREBUILT_BINARY" ]]; then
        [[ -f "$PREBUILT_BINARY" ]] || die "Prebuilt binary not found: ${PREBUILT_BINARY}"
        staged_bin="$PREBUILT_BINARY"
        log_info "Installing prebuilt binary from ${PREBUILT_BINARY}"
    elif [[ "$SOURCE_BUILD" != "1" && "$host_arch" == "x86_64" ]]; then
        mkdir -p "$BUILD_ROOT"
        local dl_bin="${BUILD_ROOT}/karma-relay-linux-x86_64"
        log_info "Downloading zero-dependency static Linux x86_64 binary from official GitHub Releases..."
        if curl --proto '=https' --tlsv1.2 -fsSL --retry 3 --connect-timeout 15 -o "${dl_bin}.tmp" "$RELEASE_BIN_URL"; then
            chmod 0755 "${dl_bin}.tmp"
            if head -c 4 "${dl_bin}.tmp" 2>/dev/null | grep -q $'\x7fELF' && "${dl_bin}.tmp" --help >/dev/null 2>&1; then
                mv -f "${dl_bin}.tmp" "$dl_bin"
                staged_bin="$dl_bin"
                log_ok "Verified native static-PIE Linux x86_64 ELF (zero Rust, zero Wine required)."
            else
                rm -f "${dl_bin}.tmp"
                log_warn "Downloaded release file failed ELF/--help verification; falling back to source build."
            fi
        else
            rm -f "${dl_bin}.tmp"
            log_warn "Could not download prebuilt binary (${RELEASE_BIN_URL}); falling back to source build."
        fi
    elif [[ "$SOURCE_BUILD" != "1" ]]; then
        log_info "Host architecture is '${host_arch}' (prebuilt ELF targets x86_64); using Rust source build (or pass --binary <path>)."
    fi

    if [[ -z "$staged_bin" ]]; then
        local script_dir local_repo=""
        script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
        if [[ -f "${script_dir}/../crates/karma-relay/Cargo.toml" ]]; then
            local_repo="$(cd "${script_dir}/.." && pwd)"
        elif [[ -f "${script_dir}/crates/karma-relay/Cargo.toml" ]]; then
            local_repo="$script_dir"
        fi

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
        log_info "Building karma-relay (release, -j ${jobs})..."
        (
            cd "$src_dir"
            if [[ -f Cargo.lock ]]; then
                cargo build --release --locked -j "$jobs" -p karma-relay --bin karma-relay \
                    || cargo build --release -j "$jobs" -p karma-relay --bin karma-relay
            else
                cargo build --release -j "$jobs" -p karma-relay --bin karma-relay
            fi
        )
        staged_bin="${src_dir}/target/release/karma-relay"
        [[ -x "$staged_bin" ]] || die "Expected built binary missing at ${staged_bin}"
    fi

    # Atomic replace into /usr/local/bin/karma-relay (safe while old service is running).
    install -d -m 0755 /usr/local/bin
    install -m 0755 -o root -g root "$staged_bin" "${INSTALL_BIN}.new"
    mv -f "${INSTALL_BIN}.new" "$INSTALL_BIN"

    # Quick sanity check that binary executes cleanly on this host architecture.
    "${INSTALL_BIN}" --help >/dev/null 2>&1 || die "${INSTALL_BIN} failed --help self-test (wrong architecture?)"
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
            --home-dir /nonexistent \
            --shell /usr/sbin/nologin \
            --comment "KARMA Online UDP Relay Service" \
            "$SERVICE_USER"
        log_ok "Created non-root system user: ${SERVICE_USER}"
    else
        log_info "System user '${SERVICE_USER}' already exists."
    fi
}

apply_sysctl_tuning() {
    log_info "Applying UDP socket buffer tuning (${SYSCTL_FILE})..."
    cat >"$SYSCTL_FILE" <<'EOF'
# KARMA Online UDP Relay — High-throughput low-jitter UDP tuning (OVHcloud VPS-1)
net.core.rmem_max = 16777216
net.core.wmem_max = 16777216
net.core.rmem_default = 4194304
net.core.wmem_default = 4194304
net.core.netdev_max_backlog = 16384
EOF
    chmod 0644 "$SYSCTL_FILE"
    sysctl --load="$SYSCTL_FILE" >/dev/null 2>&1 || log_warn "Some sysctl keys were skipped (container/kernel restriction)."
}

write_config_and_unit() {
    local bind_v4_addr="${BIND_V4}:${PORT}"
    local bind_v6_addr
    bind_v6_addr="$(resolve_bind_v6)"

    local extra_args=""
    if [[ -n "$bind_v6_addr" ]]; then
        extra_args="--bind-v6 ${bind_v6_addr}"
    fi

    # Forward-compatible with Wave 4 multi-region & alt-STUN CLI flags.
    local help_out=""
    help_out="$("${INSTALL_BIN}" --help 2>&1 || true)"
    if grep -q -- '--region' <<<"$help_out"; then
        extra_args="${extra_args:+${extra_args} }--region ${REGION}"
    fi
    if (( STUN_PORT != 0 )) && grep -q -- '--stun-port' <<<"$help_out"; then
        extra_args="${extra_args:+${extra_args} }--stun-port ${STUN_PORT}"
    fi

    install -d -m 0750 -o root -g "$SERVICE_GROUP" "$CONFIG_DIR"
    cat >"$CONFIG_ENV" <<EOF
# KARMA Relay runtime configuration (zero secrets; safe to inspect)
KARMA_RELAY_REGION=${REGION}
KARMA_RELAY_BIND=${bind_v4_addr}
KARMA_RELAY_STUN_PORT=${STUN_PORT}
KARMA_RELAY_MAX_ROOMS=${MAX_ROOMS}
KARMA_RELAY_PEER_TIMEOUT_SECS=${PEER_TIMEOUT_SECS}
KARMA_RELAY_EMPTY_ROOM_TIMEOUT_SECS=${EMPTY_ROOM_TIMEOUT_SECS}
KARMA_RELAY_MAX_PPS_PER_IP=${MAX_PPS_PER_IP}
KARMA_RELAY_METRICS_INTERVAL_SECS=${METRICS_INTERVAL_SECS}
KARMA_RELAY_EXTRA_ARGS=${extra_args}
EOF
    chown root:"$SERVICE_GROUP" "$CONFIG_ENV"
    chmod 0640 "$CONFIG_ENV"

    log_info "Writing hardened systemd unit (${UNIT_FILE})..."
    cat >"$UNIT_FILE" <<EOF
[Unit]
Description=KARMA Online UDP Rendezvous, NAT Hole-Punch & Relay Server (${REGION})
Documentation=https://github.com/cxq9dev/KARMA
After=network-online.target
Wants=network-online.target
StartLimitIntervalSec=60
StartLimitBurst=10

[Service]
Type=simple
User=${SERVICE_USER}
Group=${SERVICE_GROUP}
EnvironmentFile=${CONFIG_ENV}
ExecStart=${INSTALL_BIN} \\
    --bind \${KARMA_RELAY_BIND} \\
    --max-rooms \${KARMA_RELAY_MAX_ROOMS} \\
    --peer-timeout-secs \${KARMA_RELAY_PEER_TIMEOUT_SECS} \\
    --empty-room-timeout-secs \${KARMA_RELAY_EMPTY_ROOM_TIMEOUT_SECS} \\
    --max-pps-per-ip \${KARMA_RELAY_MAX_PPS_PER_IP} \\
    --metrics-interval-secs \${KARMA_RELAY_METRICS_INTERVAL_SECS} \\
    \$KARMA_RELAY_EXTRA_ARGS
Restart=always
RestartSec=2s
TimeoutStopSec=10s

# Resource caps (OVHcloud VPS-1 friendly — protects SSH from runaway load)
LimitNOFILE=65536
MemoryMax=512M
TasksMax=64
CPUQuota=90%

# Defense-in-depth systemd sandboxing
NoNewPrivileges=true
CapabilityBoundingSet=
AmbientCapabilities=
PrivateTmp=true
PrivateDevices=true
ProtectSystem=strict
ProtectHome=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
ProtectClock=true
ProtectHostname=true
ProtectProc=invisible
ProcSubset=pid
RestrictAddressFamilies=AF_INET AF_INET6
RestrictNamespaces=true
RestrictRealtime=true
RestrictSUIDSGID=true
LockPersonality=true
MemoryDenyWriteExecute=true
SystemCallArchitectures=native
SystemCallFilter=@system-service
SystemCallErrorNumber=EPERM
UMask=0077

StandardOutput=journal
StandardError=journal
SyslogIdentifier=${SERVICE_NAME}

[Install]
WantedBy=multi-user.target
EOF
    chmod 0644 "$UNIT_FILE"
    systemctl daemon-reload
}

configure_ufw() {
    if [[ "$SKIP_UFW" == "1" ]]; then
        log_info "Skipping UFW configuration (--skip-ufw)."
        return
    fi
    if ! command -v ufw >/dev/null 2>&1; then
        log_warn "ufw not installed; open UDP port ${PORT} manually in your cloud firewall."
        return
    fi

    local ssh_port
    ssh_port="$(detect_ssh_port)"
    log_info "Configuring UFW (preserving SSH TCP/${ssh_port}, allowing UDP/${PORT})..."
    ufw default deny incoming >/dev/null
    ufw default allow outgoing >/dev/null
    ufw limit "${ssh_port}/tcp" comment "SSH" >/dev/null
    ufw allow "${PORT}/udp" comment "KARMA Relay UDP (${REGION})" >/dev/null
    if (( STUN_PORT != 0 )); then
        ufw allow "${STUN_PORT}/udp" comment "KARMA Relay Alt-STUN UDP (${REGION})" >/dev/null
    fi
    ufw --force enable >/dev/null
    log_ok "UFW enabled: SSH TCP/${ssh_port} (rate-limited) + Relay UDP/${PORT} open."
}

start_and_verify() {
    log_info "Enabling and starting ${SERVICE_NAME}.service..."
    systemctl enable "${SERVICE_NAME}.service" >/dev/null
    systemctl restart "${SERVICE_NAME}.service"

    local tries=10
    while (( tries > 0 )); do
        if systemctl is-active --quiet "${SERVICE_NAME}.service"; then
            break
        fi
        sleep 0.5
        tries=$((tries - 1))
    done

    if ! systemctl is-active --quiet "${SERVICE_NAME}.service"; then
        log_err "${SERVICE_NAME}.service failed to start! Recent journal logs:"
        journalctl -u "${SERVICE_NAME}.service" -n 30 --no-pager >&2 || true
        exit 1
    fi

    if command -v ss >/dev/null 2>&1; then
        if ! ss -lunp 2>/dev/null | grep -q ":${PORT}\b"; then
            log_warn "Service is active but UDP port ${PORT} was not yet visible in 'ss -lunp'."
        else
            log_ok "Verified UDP listener bound on port ${PORT}."
        fi
    fi

    local pub_v4="" pub_v6=""
    if command -v ip >/dev/null 2>&1; then
        pub_v4="$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<=NF;i++) if($i=="src"){print $(i+1); exit}}' || true)"
        pub_v6="$(ip -6 addr show scope global 2>/dev/null | awk '/inet6/{sub(/\/.*/, "", $2); print $2; exit}' || true)"
    fi

    echo ""
    echo "========================================================================"
    echo "  KARMA Online Relay Server Deployed Successfully!"
    echo "========================================================================"
    echo "  Region         : ${REGION}"
    echo "  Service        : ${SERVICE_NAME}.service (user: ${SERVICE_USER})"
    echo "  Binary         : ${INSTALL_BIN}"
    echo "  Config         : ${CONFIG_ENV}"
    echo "  UDP Port       : ${PORT} (max rooms: ${MAX_ROOMS}, rate limit: ${MAX_PPS_PER_IP} pps/endpoint)"
    if (( STUN_PORT != 0 )); then
        echo "  Alt STUN Port  : ${STUN_PORT}/udp"
    fi
    if [[ -n "$pub_v4" ]]; then
        echo "  IPv4 Endpoint  : ${pub_v4}:${PORT}"
    fi
    if [[ -n "$pub_v6" ]]; then
        echo "  IPv6 Endpoint  : [${pub_v6}]:${PORT}"
    fi
    echo ""
    echo "  Useful commands:"
    echo "    systemctl status ${SERVICE_NAME}"
    echo "    journalctl -u ${SERVICE_NAME} -f"
    echo "    sudo bash $0 --region ${REGION}   # re-run anytime to upgrade"
    echo "    sudo bash $0 --uninstall           # cleanly remove"
    echo "========================================================================"
}

main() {
    parse_args "$@"
    require_root
    if [[ "$UNINSTALL" == "1" ]]; then
        do_uninstall
    fi
    check_os
    install_base_packages
    build_or_install_binary
    ensure_service_user
    apply_sysctl_tuning
    write_config_and_unit
    configure_ufw
    start_and_verify
}

main "$@"
