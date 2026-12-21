//! Pure-Rust, zero-external-dependency Room-Code Rendezvous, UDP NAT Hole-Punching Coordinator,
//! and Transparent Relay Server for `MYRL` v1 / `MYCP` v3.
//!
//! Can be run standalone via the `karma-relay` binary or embedded directly into tests and local
//! loopback harnesses via [`RelayServerHandle::spawn`].

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6, UdpSocket};

/// Canonicalizes IPv4-mapped IPv6 endpoints (`[::ffff:a.b.c.d]:port`) into native `SocketAddr::V4`
/// so dual-stack Windows/Linux sockets and Virtual-LAN VPNs never fail strict address equality checks.
#[inline]
fn canonicalize_socket_addr(sa: SocketAddr) -> SocketAddr {
    match sa {
        SocketAddr::V6(v6) => {
            if let Some(v4) = v6.ip().to_ipv4_mapped() {
                SocketAddr::V4(SocketAddrV4::new(v4, v6.port()))
            } else {
                SocketAddr::V6(v6)
            }
        }
        other => other,
    }
}
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use karma_mp_proto::{
    DEFAULT_RELAY_PORT, MAX_COOP_PEERS, MAX_DEDICATED_PLAYERS, MAX_HOST_NAME_BYTES,
    MAX_LOBBY_PLAYERS, MAX_MASTER_SERVERS_LIST, MAX_PUBLIC_ROOMS_LIST, MAX_ROOM_NAME_BYTES,
    MAX_SERVER_ADDR_BYTES, MAX_SERVER_DESC_BYTES, MAX_SERVER_NAME_BYTES, MAX_SERVER_TAGS_BYTES,
    MAX_SERVER_VERSION_BYTES, MAX_UDP_PAYLOAD, MasterServerEntry, PeerEndpoint, PlatformTag,
    PublicRoomInfo, REGION_CUSTOM, RLY_FLAG_DEDICATED, RLY_FLAG_PUBLIC, RLY_RELAY_FORWARD,
    ROOM_FLAG_DEDICATED, ROOM_FLAG_PASSWORD_PROTECTED, ROOM_FLAG_PUBLIC, RelayMessage, RoomCode,
    RoomErrorCode, WireAddr, pack_master_server_chunks, region_slug, truncate_utf8_bytes,
};

/// Tunes UDP socket receive/send buffers (`1 MiB`) and disables Windows `SIO_UDP_CONNRESET`
/// so a single unreachable peer's ICMP Port Unreachable never aborts the relay drain loop.
#[cfg(windows)]
fn tune_relay_socket(sock: &UdpSocket) {
    use std::os::windows::io::AsRawSocket;
    const SOL_SOCKET: i32 = 0xFFFF;
    const SO_SNDBUF: i32 = 0x1001;
    const SO_RCVBUF: i32 = 0x1002;
    const SIO_UDP_CONNRESET: u32 = 0x9800_000C;

    #[link(name = "ws2_32")]
    unsafe extern "system" {
        fn setsockopt(s: usize, level: i32, optname: i32, optval: *const u8, optlen: i32) -> i32;
        fn WSAIoctl(
            s: usize,
            dw_io_control_code: u32,
            lpv_in_buffer: *const u8,
            cb_in_buffer: u32,
            lpv_out_buffer: *mut u8,
            cb_out_buffer: u32,
            lpcb_bytes_returned: *mut u32,
            lp_overlapped: *mut u8,
            lp_completion_routine: *mut u8,
        ) -> i32;
    }

    let raw = sock.as_raw_socket() as usize;
    let buf_sz: i32 = 1_048_576;
    let disable_reset: u32 = 0;
    let mut bytes_returned: u32 = 0;
    unsafe {
        let _ = setsockopt(
            raw,
            SOL_SOCKET,
            SO_RCVBUF,
            (&buf_sz as *const i32).cast::<u8>(),
            std::mem::size_of::<i32>() as i32,
        );
        let _ = setsockopt(
            raw,
            SOL_SOCKET,
            SO_SNDBUF,
            (&buf_sz as *const i32).cast::<u8>(),
            std::mem::size_of::<i32>() as i32,
        );
        let _ = WSAIoctl(
            raw,
            SIO_UDP_CONNRESET,
            (&disable_reset as *const u32).cast::<u8>(),
            std::mem::size_of::<u32>() as u32,
            std::ptr::null_mut(),
            0,
            &mut bytes_returned,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
    }
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn tune_relay_socket(sock: &UdpSocket) {
    use std::os::unix::io::AsRawFd;
    const SOL_SOCKET: i32 = 1;
    const SO_SNDBUF: i32 = 7;
    const SO_RCVBUF: i32 = 8;

    #[link(name = "c")]
    unsafe extern "C" {
        fn setsockopt(
            sockfd: i32,
            level: i32,
            optname: i32,
            optval: *const u8,
            optlen: u32,
        ) -> i32;
    }

    let fd = sock.as_raw_fd();
    let buf_sz: i32 = 1_048_576;
    let optlen = std::mem::size_of::<i32>() as u32;
    unsafe {
        let _ = setsockopt(fd, SOL_SOCKET, SO_RCVBUF, (&buf_sz as *const i32).cast::<u8>(), optlen);
        let _ = setsockopt(fd, SOL_SOCKET, SO_SNDBUF, (&buf_sz as *const i32).cast::<u8>(), optlen);
    }
}

#[cfg(not(any(
    windows,
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
)))]
fn tune_relay_socket(_sock: &UdpSocket) {}

/// Binds a secondary IPv6 UDP listener with `IPV6_V6ONLY = 1` on Linux so `--bind 0.0.0.0:<PORT>`
/// and `--bind-v6 [::]:<PORT>` coexist cleanly on the same port even under Linux's default
/// `net.ipv6.bindv6only = 0` (where raw `UdpSocket::bind("[::]:<PORT>")` fails with `EADDRINUSE`).
#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn bind_udp_v6_only(bind_addr: &str) -> io::Result<UdpSocket> {
    use std::net::ToSocketAddrs;
    use std::os::unix::io::FromRawFd;

    const AF_INET6: i32 = 10;
    const SOCK_DGRAM: i32 = 2;
    const SOCK_CLOEXEC: i32 = 0x80000;
    const IPPROTO_IPV6: i32 = 41;
    const IPV6_V6ONLY: i32 = 26;

    #[repr(C)]
    struct SockAddrIn6 {
        sin6_family: u16,
        sin6_port: u16,
        sin6_flowinfo: u32,
        sin6_addr: [u8; 16],
        sin6_scope_id: u32,
    }

    #[link(name = "c")]
    unsafe extern "C" {
        fn socket(domain: i32, ty: i32, protocol: i32) -> i32;
        fn setsockopt(
            sockfd: i32,
            level: i32,
            optname: i32,
            optval: *const u8,
            optlen: u32,
        ) -> i32;
        fn bind(sockfd: i32, addr: *const u8, addrlen: u32) -> i32;
        fn close(fd: i32) -> i32;
    }

    let mut last_err = None;
    for sa in bind_addr.to_socket_addrs()? {
        match sa {
            SocketAddr::V4(_) => match UdpSocket::bind(sa) {
                Ok(s) => return Ok(s),
                Err(e) => last_err = Some(e),
            },
            SocketAddr::V6(v6) => {
                let fd = unsafe { socket(AF_INET6, SOCK_DGRAM | SOCK_CLOEXEC, 0) };
                if fd < 0 {
                    last_err = Some(io::Error::last_os_error());
                    continue;
                }
                let one: i32 = 1;
                let rc_opt = unsafe {
                    setsockopt(
                        fd,
                        IPPROTO_IPV6,
                        IPV6_V6ONLY,
                        (&one as *const i32).cast::<u8>(),
                        std::mem::size_of::<i32>() as u32,
                    )
                };
                if rc_opt < 0 {
                    let err = io::Error::last_os_error();
                    unsafe {
                        let _ = close(fd);
                    }
                    last_err = Some(err);
                    continue;
                }
                let raw_addr = SockAddrIn6 {
                    sin6_family: AF_INET6 as u16,
                    sin6_port: v6.port().to_be(),
                    sin6_flowinfo: v6.flowinfo().to_be(),
                    sin6_addr: v6.ip().octets(),
                    sin6_scope_id: v6.scope_id(),
                };
                let rc_bind = unsafe {
                    bind(
                        fd,
                        (&raw_addr as *const SockAddrIn6).cast::<u8>(),
                        std::mem::size_of::<SockAddrIn6>() as u32,
                    )
                };
                if rc_bind < 0 {
                    let err = io::Error::last_os_error();
                    unsafe {
                        let _ = close(fd);
                    }
                    last_err = Some(err);
                    continue;
                }
                // SAFETY: `fd` is a freshly created, exclusively owned AF_INET6 UDP socket.
                return Ok(unsafe { UdpSocket::from_raw_fd(fd) });
            }
        }
    }
    Err(last_err.unwrap_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "could not resolve any IPv6 bind address",
        )
    }))
}

#[cfg(not(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn bind_udp_v6_only(bind_addr: &str) -> io::Result<UdpSocket> {
    UdpSocket::bind(bind_addr)
}

/// Kernel event-driven wait across 1..=64 UDP sockets (sub-100 us wakeup latency, 0% idle CPU).
/// Eliminates the `thread::sleep(2 ms)` Windows 15.6 ms timer-tick jitter in dual-stack relays!
#[cfg(windows)]
fn wait_sockets_readable(sockets: &[UdpSocket], timeout_us: i32) {
    use std::os::windows::io::AsRawSocket;

    #[repr(C)]
    struct WinFdSet {
        fd_count: u32,
        fd_array: [usize; 64],
    }

    #[repr(C)]
    struct WinTimeval {
        tv_sec: i32,
        tv_usec: i32,
    }

    #[link(name = "ws2_32")]
    unsafe extern "system" {
        fn select(
            nfds: i32,
            readfds: *mut WinFdSet,
            writefds: *mut u8,
            exceptfds: *mut u8,
            timeout: *const WinTimeval,
        ) -> i32;
    }

    let count = sockets.len().min(64);
    if count == 0 {
        return;
    }
    let mut rfds = WinFdSet {
        fd_count: count as u32,
        fd_array: [0usize; 64],
    };
    for (i, s) in sockets.iter().take(count).enumerate() {
        rfds.fd_array[i] = s.as_raw_socket() as usize;
    }
    let tv = WinTimeval {
        tv_sec: timeout_us / 1_000_000,
        tv_usec: (timeout_us % 1_000_000).max(0),
    };
    let rc = unsafe {
        select(
            0,
            &mut rfds,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &tv,
        )
    };
    if rc < 0 {
        thread::yield_now();
    }
}

#[cfg(unix)]
fn wait_sockets_readable(sockets: &[UdpSocket], timeout_us: i32) {
    use std::os::unix::io::AsRawFd;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }

    const POLLIN: i16 = 0x0001;

    #[link(name = "c")]
    unsafe extern "C" {
        fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
    }

    let mut fds = [PollFd {
        fd: -1,
        events: POLLIN,
        revents: 0,
    }; 64];
    let count = sockets.len().min(64);
    if count == 0 {
        return;
    }
    for (i, s) in sockets.iter().take(count).enumerate() {
        fds[i].fd = s.as_raw_fd();
    }
    let timeout_ms = (timeout_us / 1000).max(1);
    let _ = unsafe { poll(fds.as_mut_ptr(), count, timeout_ms) };
}

#[cfg(not(any(windows, unix)))]
fn wait_sockets_readable(_sockets: &[UdpSocket], timeout_us: i32) {
    thread::sleep(Duration::from_micros(timeout_us.max(500) as u64));
}

/// Configuration for a [`RelayServerHandle`] instance.
#[derive(Clone, Debug)]
pub struct RelayConfig {
    /// Primary UDP bind address (default `0.0.0.0:7799`).
    pub bind_addr: String,
    /// Optional secondary IPv6 UDP bind address (e.g. `[::]:7799`) for true dual-stack operation.
    pub bind_v6_addr: Option<String>,
    /// Optional secondary UDP STUN listener address (e.g. `0.0.0.0:27020`) for single-VPS dual-port NAT classification.
    pub stun_bind_addr: Option<String>,
    /// Wire region tag advertised in `MYRL_MSG_STUN_REFLECT` (`REGION_US_EAST`, `REGION_EU_CENTRAL`, `REGION_SA`, `REGION_AP_EAST`, `REGION_CUSTOM`).
    pub region_id: u8,
    /// Maximum concurrent rooms (default `64`).
    pub max_rooms: usize,
    /// Maximum simultaneous peers per room (capped at `MAX_COOP_PEERS = 8`).
    pub max_peers_per_room: usize,
    /// Idle peer eviction timeout (default `60 s` to survive loading screens / cutscenes).
    pub peer_timeout: Duration,
    /// Empty room retention timeout after silent peer timeouts before reaping (default `5 min`).
    pub empty_room_timeout: Duration,
    /// Per-endpoint (`SocketAddr`, `ip:port`) packet rate cap per 1-second window (default `1200` pkt/s).
    /// Keyed per `ip:port` so multiple peers sharing a tunnel (`127.0.0.1`) or CGNAT IP never starve each other.
    pub max_packets_per_sec_per_ip: u32,
    /// Per-source-IP (`IpAddr`, across ALL source ports) rate limit for unauthenticated control &
    /// reflection-prone packets (`StunProbe`, `ListPublicRooms`, `Ping`, `CreateRoom`, default `25` pkt/s, `0` = off).
    /// Authenticated `RelayForward` gameplay traffic is completely unaffected.
    pub max_unauth_pps_per_ip: u32,
    /// Maximum concurrent active rooms created by any single source IP (default `4`, `0` = unlimited).
    /// Prevents single-IP slot exhaustion / griefing across the global `max_rooms` pool.
    pub max_rooms_per_ip: usize,
    /// `v4.2.0` Master-list heartbeat timeout for dedicated servers (default `45 s`).
    pub dedicated_timeout: Duration,
    /// `v4.2.0` Maximum total dedicated servers listed on this master relay (default `256`).
    pub max_dedicated_servers: usize,
    /// `v4.2.0` Maximum dedicated servers registered from any single source IP (default `8`, `0` = unlimited).
    pub max_dedicated_per_ip: usize,
    /// Optional periodic metrics log interval printed to stdout (`None` disables periodic prints).
    pub metrics_log_interval: Option<Duration>,
}

impl Default for RelayConfig {
    fn default() -> Self {
        Self {
            bind_addr: format!("0.0.0.0:{DEFAULT_RELAY_PORT}"),
            bind_v6_addr: None,
            stun_bind_addr: None,
            region_id: REGION_CUSTOM,
            max_rooms: 64,
            max_peers_per_room: MAX_COOP_PEERS,
            peer_timeout: Duration::from_secs(60),
            empty_room_timeout: Duration::from_secs(300),
            max_packets_per_sec_per_ip: 1200,
            max_unauth_pps_per_ip: 25,
            max_rooms_per_ip: 4,
            dedicated_timeout: Duration::from_secs(45),
            max_dedicated_servers: 256,
            max_dedicated_per_ip: 8,
            metrics_log_interval: None,
        }
    }
}

/// Point-in-time snapshot of live relay metrics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RelayMetrics {
    pub active_rooms: usize,
    pub active_peers: usize,
    pub active_dedicated_servers: usize,
    pub rooms_created: u64,
    pub rooms_closed: u64,
    pub packets_rx: u64,
    pub packets_forwarded: u64,
    pub bytes_forwarded: u64,
    pub packets_rejected: u64,
    pub packets_rate_limited: u64,
    pub peers_timed_out: u64,
}

#[derive(Default)]
struct AtomicMetrics {
    active_rooms: AtomicUsize,
    active_peers: AtomicUsize,
    active_dedicated_servers: AtomicUsize,
    rooms_created: AtomicU64,
    rooms_closed: AtomicU64,
    packets_rx: AtomicU64,
    packets_forwarded: AtomicU64,
    bytes_forwarded: AtomicU64,
    packets_rejected: AtomicU64,
    packets_rate_limited: AtomicU64,
    peers_timed_out: AtomicU64,
}

impl AtomicMetrics {
    fn snapshot(&self) -> RelayMetrics {
        RelayMetrics {
            active_rooms: self.active_rooms.load(Ordering::Relaxed),
            active_peers: self.active_peers.load(Ordering::Relaxed),
            active_dedicated_servers: self.active_dedicated_servers.load(Ordering::Relaxed),
            rooms_created: self.rooms_created.load(Ordering::Relaxed),
            rooms_closed: self.rooms_closed.load(Ordering::Relaxed),
            packets_rx: self.packets_rx.load(Ordering::Relaxed),
            packets_forwarded: self.packets_forwarded.load(Ordering::Relaxed),
            bytes_forwarded: self.bytes_forwarded.load(Ordering::Relaxed),
            packets_rejected: self.packets_rejected.load(Ordering::Relaxed),
            packets_rate_limited: self.packets_rate_limited.load(Ordering::Relaxed),
            peers_timed_out: self.peers_timed_out.load(Ordering::Relaxed),
        }
    }
}

#[derive(Clone, Debug)]
struct RoomPeer {
    peer_id: u32,
    name: String,
    platform: PlatformTag,
    slot: u8,
    local_lan_port: u16,
    addr: SocketAddr,
    sock_idx: usize,
    last_seen: Instant,
}

impl RoomPeer {
    fn to_endpoint(&self) -> PeerEndpoint {
        PeerEndpoint {
            peer_id: self.peer_id,
            platform: self.platform,
            slot: self.slot,
            local_lan_port: self.local_lan_port,
            public_addr: WireAddr::from_socket_addr(self.addr),
            name: self.name.clone(),
        }
    }
}

#[derive(Debug)]
struct RoomState {
    code: RoomCode,
    creator_ip: IpAddr,
    host_peer_id: u32,
    pass_hash64: u64,
    name: String,
    flags: u8,
    max_players: u8,
    meta_customized: bool,
    banned_ips: Vec<IpAddr>,
    peers: Vec<RoomPeer>,
    empty_since: Option<Instant>,
}

impl RoomState {
    fn next_free_slot(&self, max_peers: usize) -> Option<u8> {
        let cap = max_peers.min(usize::from(MAX_LOBBY_PLAYERS)) as u8;
        (0..cap).find(|&s| !self.peers.iter().any(|p| p.slot == s))
    }

    /// Authenticates an already-joined peer by `(peer_id, src)` and seamlessly handles same-IP
    /// NAT/VPN UDP source-port rebinds (e.g. Radmin/ZeroTier/carrier NAT port drift) so active
    /// peers are never falsely rejected with `NotInRoom` while cross-IP spoofing & banned IPs stay blocked.
    fn touch_or_rebind_peer(
        &mut self,
        peer_id: u32,
        src: SocketAddr,
        sock_idx: usize,
        now: Instant,
    ) -> bool {
        if peer_id == 0 || self.banned_ips.contains(&src.ip()) {
            return false;
        }
        if let Some(peer) = self
            .peers
            .iter_mut()
            .find(|p| p.peer_id == peer_id && p.addr == src)
        {
            peer.last_seen = now;
            peer.sock_idx = sock_idx;
            return true;
        }
        if let Some(peer) = self
            .peers
            .iter_mut()
            .find(|p| p.peer_id == peer_id && p.addr.ip() == src.ip())
        {
            peer.addr = src;
            peer.sock_idx = sock_idx;
            peer.last_seen = now;
            return true;
        }
        false
    }

    fn host_name(&self) -> String {
        self.peers
            .iter()
            .find(|p| p.peer_id == self.host_peer_id)
            .or_else(|| self.peers.first())
            .map_or_else(|| "Host".to_owned(), |p| p.name.clone())
    }

    fn to_public_info(&self) -> PublicRoomInfo {
        let host_raw = self.host_name();
        let host_b = truncate_utf8_bytes(host_raw.trim(), MAX_HOST_NAME_BYTES);
        let name_b = truncate_utf8_bytes(self.name.trim(), MAX_ROOM_NAME_BYTES);
        let mut eff_flags = self.flags;
        if self.pass_hash64 != 0 {
            eff_flags |= ROOM_FLAG_PASSWORD_PROTECTED;
        }
        PublicRoomInfo {
            room_code: self.code,
            name: String::from_utf8_lossy(name_b).into_owned(),
            host_name: String::from_utf8_lossy(host_b).into_owned(),
            player_count: self.peers.len().min(255) as u8,
            max_players: self.max_players.clamp(2, MAX_LOBBY_PLAYERS),
            flags: eff_flags,
        }
    }

    fn to_master_entry(&self, region_id: u8) -> MasterServerEntry {
        let info = self.to_public_info();
        MasterServerEntry::from_public_room(&info, region_id)
    }
}

#[derive(Clone, Debug)]
struct DedicatedServerState {
    owner_ip: IpAddr,
    last_seen: Instant,
    entry: MasterServerEntry,
}

impl DedicatedServerState {
    fn to_legacy_public_room(&self) -> PublicRoomInfo {
        let room_code = if self.entry.room_code.is_zero() {
            RoomCode::from_seed(self.entry.server_id ^ 0x4445_4449_4341_5445)
        } else {
            self.entry.room_code
        };
        let name_b = truncate_utf8_bytes(self.entry.name.trim(), MAX_ROOM_NAME_BYTES);
        let host_raw = if self.entry.host_name.trim().is_empty() {
            "Dedicated"
        } else {
            self.entry.host_name.trim()
        };
        let host_b = truncate_utf8_bytes(host_raw, MAX_HOST_NAME_BYTES);
        let legacy_flags = ((self.entry.flags & 0x00FF) as u8) | ROOM_FLAG_PUBLIC | ROOM_FLAG_DEDICATED;
        PublicRoomInfo {
            room_code,
            name: String::from_utf8_lossy(name_b).into_owned(),
            host_name: String::from_utf8_lossy(host_b).into_owned(),
            player_count: self.entry.player_count.min(u16::from(u8::MAX)) as u8,
            max_players: self.entry.max_players.clamp(2, u16::from(MAX_LOBBY_PLAYERS)) as u8,
            flags: legacy_flags,
        }
    }
}

struct EndpointRateState {
    window_start: Instant,
    count: u32,
    rl_notified: bool,
    last_stale_err: Option<(RoomErrorCode, Instant)>,
}

struct UnauthIpRateState {
    window_start: Instant,
    count: u32,
    rl_notified: bool,
}

struct RelayEngine {
    cfg: RelayConfig,
    alt_stun_port: u16,
    rooms: HashMap<RoomCode, RoomState>,
    dedicated_servers: HashMap<u64, DedicatedServerState>,
    rate_map: HashMap<SocketAddr, EndpointRateState>,
    unauth_ip_rate_map: HashMap<IpAddr, UnauthIpRateState>,
    seed_counter: u64,
    metrics: Arc<AtomicMetrics>,
    last_housekeeping: Instant,
    last_metrics_log: Instant,
}

impl RelayEngine {
    fn new(cfg: RelayConfig, alt_stun_port: u16, metrics: Arc<AtomicMetrics>) -> Self {
        let now = Instant::now();
        let boot_seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x5A17_BEEF_CAFE_1234);
        Self {
            cfg,
            alt_stun_port,
            rooms: HashMap::new(),
            dedicated_servers: HashMap::new(),
            rate_map: HashMap::new(),
            unauth_ip_rate_map: HashMap::new(),
            seed_counter: boot_seed,
            metrics,
            last_housekeeping: now,
            last_metrics_log: now,
        }
    }

    fn sync_counts(&self) {
        self.metrics
            .active_rooms
            .store(self.rooms.len(), Ordering::Relaxed);
        let peer_total: usize = self.rooms.values().map(|r| r.peers.len()).sum();
        self.metrics
            .active_peers
            .store(peer_total, Ordering::Relaxed);
        self.metrics
            .active_dedicated_servers
            .store(self.dedicated_servers.len(), Ordering::Relaxed);
    }

    /// Returns `(allowed, should_notify_rate_limited)` keyed per remote `SocketAddr` (`ip:port`).
    fn check_rate_limit(&mut self, src: SocketAddr, now: Instant) -> (bool, bool) {
        let cap = self.cfg.max_packets_per_sec_per_ip;
        if cap == 0 {
            return (true, false);
        }
        if self.rate_map.len() >= 8192 && !self.rate_map.contains_key(&src) {
            self.rate_map
                .retain(|_, st| now.duration_since(st.window_start) < Duration::from_secs(2));
        }
        let entry = self.rate_map.entry(src).or_insert(EndpointRateState {
            window_start: now,
            count: 0,
            rl_notified: false,
            last_stale_err: None,
        });
        if now.duration_since(entry.window_start) >= Duration::from_secs(1) {
            entry.window_start = now;
            entry.count = 1;
            entry.rl_notified = false;
            (true, false)
        } else if entry.count < cap {
            entry.count += 1;
            (true, false)
        } else {
            let notify = !entry.rl_notified;
            entry.rl_notified = true;
            (false, notify)
        }
    }

    /// Per-source-IP (`IpAddr`) anti-amplification & control-plane throttle (`max_unauth_pps_per_ip`)
    /// protecting `StunProbe`, `ListPublicRooms`, `Ping`, and `CreateRoom` even when an attacker
    /// rotates ephemeral UDP source ports. Returns `(allowed, first_exceeded_in_window)`.
    fn check_unauth_ip_rate_limit(&mut self, ip: IpAddr, now: Instant) -> (bool, bool) {
        let cap = self.cfg.max_unauth_pps_per_ip;
        if cap == 0 {
            return (true, false);
        }
        if self.unauth_ip_rate_map.len() >= 8192 && !self.unauth_ip_rate_map.contains_key(&ip) {
            self.unauth_ip_rate_map
                .retain(|_, st| now.duration_since(st.window_start) < Duration::from_secs(2));
        }
        let entry = self
            .unauth_ip_rate_map
            .entry(ip)
            .or_insert(UnauthIpRateState {
                window_start: now,
                count: 0,
                rl_notified: false,
            });
        if now.duration_since(entry.window_start) >= Duration::from_secs(1) {
            entry.window_start = now;
            entry.count = 1;
            entry.rl_notified = false;
            (true, false)
        } else if entry.count < cap {
            entry.count += 1;
            (true, false)
        } else {
            let notify = !entry.rl_notified;
            entry.rl_notified = true;
            (false, notify)
        }
    }

    /// Throttles repeated `RoomNotFound` / `NotInRoom` replies on high-rate `RelayForward` /
    /// `Heartbeat` datagrams to at most once every `2 s` per endpoint so stale clients never
    /// trigger a 30 Hz error-reply storm.
    fn should_send_stale_error(
        &mut self,
        src: SocketAddr,
        code: RoomErrorCode,
        now: Instant,
    ) -> bool {
        let entry = self.rate_map.entry(src).or_insert(EndpointRateState {
            window_start: now,
            count: 0,
            rl_notified: false,
            last_stale_err: None,
        });
        if let Some((prev_code, prev_at)) = entry.last_stale_err {
            if prev_code == code && now.duration_since(prev_at) < Duration::from_secs(2) {
                return false;
            }
        }
        entry.last_stale_err = Some((code, now));
        true
    }

    fn generate_unique_code(&mut self, peer_id: u32) -> RoomCode {
        for _ in 0..256 {
            self.seed_counter = self
                .seed_counter
                .wrapping_add(0x9E37_79B9_7F4A_7C15)
                ^ u64::from(peer_id);
            let candidate = RoomCode::from_seed(self.seed_counter);
            if !self.rooms.contains_key(&candidate) {
                return candidate;
            }
        }
        RoomCode::from_seed(self.seed_counter.wrapping_add(1))
    }

    fn send_raw(sockets: &[UdpSocket], sock_idx: usize, dst: SocketAddr, bytes: &[u8]) -> bool {
        if let Some(sock) = sockets.get(sock_idx) {
            let sock_is_v6 = sock.local_addr().is_ok_and(|a| a.is_ipv6());
            match dst {
                SocketAddr::V4(v4) if sock_is_v6 => {
                    if let Some(s0) = sockets.first()
                        && s0.local_addr().is_ok_and(|a| a.is_ipv4())
                    {
                        return s0.send_to(bytes, SocketAddr::V4(v4)).is_ok();
                    }
                    let mapped = SocketAddr::V6(SocketAddrV6::new(
                        v4.ip().to_ipv6_mapped(),
                        v4.port(),
                        0,
                        0,
                    ));
                    return sock.send_to(bytes, mapped).is_ok();
                }
                other => return sock.send_to(bytes, other).is_ok(),
            }
        }
        false
    }

    fn send_msg(sockets: &[UdpSocket], sock_idx: usize, dst: SocketAddr, msg: &RelayMessage) {
        let bytes = msg.encode();
        let _ = Self::send_raw(sockets, sock_idx, dst, &bytes);
    }

    fn send_error(
        sockets: &[UdpSocket],
        sock_idx: usize,
        dst: SocketAddr,
        code: RoomErrorCode,
        text: &str,
    ) {
        Self::send_msg(
            sockets,
            sock_idx,
            dst,
            &RelayMessage::RoomError {
                code,
                msg: text.to_owned(),
            },
        );
    }

    fn handle_datagram(
        &mut self,
        sockets: &[UdpSocket],
        sock_idx: usize,
        raw_src: SocketAddr,
        buf: &[u8],
        now: Instant,
    ) {
        let src = canonicalize_socket_addr(raw_src);
        self.metrics.packets_rx.fetch_add(1, Ordering::Relaxed);

        let (allowed, notify_rl) = self.check_rate_limit(src, now);
        if !allowed {
            self.metrics
                .packets_rate_limited
                .fetch_add(1, Ordering::Relaxed);
            if notify_rl {
                Self::send_error(
                    sockets,
                    sock_idx,
                    src,
                    RoomErrorCode::RateLimited,
                    "Rate limit exceeded",
                );
            }
            return;
        }

        // Zero-copy, zero-allocation, single-HashMap-lookup hot path for `RLY_RELAY_FORWARD` (95%+ of traffic!).
        if buf.len() >= 6 && buf[5] == RLY_RELAY_FORWARD {
            let Some((room_code, sender_peer_id, target_peer_id, frame_len)) =
                RelayMessage::peek_relay_forward(buf)
            else {
                self.metrics
                    .packets_rejected
                    .fetch_add(1, Ordering::Relaxed);
                return;
            };
            let fwd_slice = &buf[..frame_len];
            let mut sent_count = 0u64;
            let mut room_missing = false;
            let mut sender_unregistered = false;
            if let Some(room) = self.rooms.get_mut(&room_code) {
                let registered = room.touch_or_rebind_peer(sender_peer_id, src, sock_idx, now);
                if registered {
                    for peer in &room.peers {
                        // Never echo back to sender!
                        if peer.peer_id == sender_peer_id {
                            continue;
                        }
                        if target_peer_id != 0 && peer.peer_id != target_peer_id {
                            continue;
                        }
                        if Self::send_raw(sockets, peer.sock_idx, peer.addr, fwd_slice) {
                            sent_count += 1;
                        }
                    }
                } else {
                    sender_unregistered = true;
                }
            } else {
                room_missing = true;
            }
            if room_missing {
                if self.should_send_stale_error(src, RoomErrorCode::RoomNotFound, now) {
                    Self::send_error(
                        sockets,
                        sock_idx,
                        src,
                        RoomErrorCode::RoomNotFound,
                        "Room code not found",
                    );
                }
                return;
            }
            if sender_unregistered {
                self.metrics
                    .packets_rejected
                    .fetch_add(1, Ordering::Relaxed);
                if self.should_send_stale_error(src, RoomErrorCode::NotInRoom, now) {
                    Self::send_error(
                        sockets,
                        sock_idx,
                        src,
                        RoomErrorCode::NotInRoom,
                        "Sender not registered in room",
                    );
                }
                return;
            }
            if sent_count > 0 {
                self.metrics
                    .packets_forwarded
                    .fetch_add(sent_count, Ordering::Relaxed);
                self.metrics
                    .bytes_forwarded
                    .fetch_add(sent_count * (frame_len as u64), Ordering::Relaxed);
            }
            return;
        }

        let Some(msg) = RelayMessage::decode(buf) else {
            self.metrics
                .packets_rejected
                .fetch_add(1, Ordering::Relaxed);
            return;
        };

        match msg {
            RelayMessage::CreateRoom {
                peer_id,
                host_name,
                platform,
                local_lan_port,
            } => {
                self.handle_create_room(
                    sockets,
                    sock_idx,
                    src,
                    now,
                    peer_id,
                    host_name,
                    platform,
                    local_lan_port,
                    RoomCode::ZERO,
                    0,
                );
            }
            RelayMessage::CreateRoomWithSecret {
                peer_id,
                host_name,
                platform,
                local_lan_port,
                preferred_code,
                pass_hash64,
            } => {
                self.handle_create_room(
                    sockets,
                    sock_idx,
                    src,
                    now,
                    peer_id,
                    host_name,
                    platform,
                    local_lan_port,
                    preferred_code,
                    pass_hash64,
                );
            }
            RelayMessage::JoinRoom {
                room_code,
                peer_id,
                name,
                platform,
                local_lan_port,
            } => {
                self.handle_join_room(
                    sockets,
                    sock_idx,
                    src,
                    now,
                    room_code,
                    peer_id,
                    name,
                    platform,
                    local_lan_port,
                    0,
                );
            }
            RelayMessage::JoinRoomWithSecret {
                room_code,
                peer_id,
                name,
                platform,
                local_lan_port,
                pass_hash64,
            } => {
                self.handle_join_room(
                    sockets,
                    sock_idx,
                    src,
                    now,
                    room_code,
                    peer_id,
                    name,
                    platform,
                    local_lan_port,
                    pass_hash64,
                );
            }

            RelayMessage::RelayForward {
                room_code,
                sender_peer_id,
                target_peer_id,
                payload,
            } => {
                if !self.rooms.contains_key(&room_code) {
                    if self.should_send_stale_error(src, RoomErrorCode::RoomNotFound, now) {
                        Self::send_error(
                            sockets,
                            sock_idx,
                            src,
                            RoomErrorCode::RoomNotFound,
                            "Room code not found",
                        );
                    }
                    return;
                }
                let registered = {
                    let room = self.rooms.get_mut(&room_code).expect("room checked above");
                    room.touch_or_rebind_peer(sender_peer_id, src, sock_idx, now)
                };
                if !registered {
                    self.metrics
                        .packets_rejected
                        .fetch_add(1, Ordering::Relaxed);
                    if self.should_send_stale_error(src, RoomErrorCode::NotInRoom, now) {
                        Self::send_error(
                            sockets,
                            sock_idx,
                            src,
                            RoomErrorCode::NotInRoom,
                            "Sender not registered in room",
                        );
                    }
                    return;
                }

                let fwd_bytes = RelayMessage::RelayForward {
                    room_code,
                    sender_peer_id,
                    target_peer_id,
                    payload,
                }
                .encode();

                let mut sent_count = 0u64;
                if let Some(room) = self.rooms.get(&room_code) {
                    for peer in &room.peers {
                        // Never echo back to sender!
                        if peer.peer_id == sender_peer_id {
                            continue;
                        }
                        if target_peer_id != 0 && peer.peer_id != target_peer_id {
                            continue;
                        }
                        if Self::send_raw(sockets, peer.sock_idx, peer.addr, &fwd_bytes) {
                            sent_count += 1;
                        }
                    }
                }
                if sent_count > 0 {
                    self.metrics
                        .packets_forwarded
                        .fetch_add(sent_count, Ordering::Relaxed);
                    self.metrics
                        .bytes_forwarded
                        .fetch_add(sent_count * (fwd_bytes.len() as u64), Ordering::Relaxed);
                }
            }

            RelayMessage::Heartbeat {
                room_code,
                peer_id,
                tx_stamp_ms,
            } => {
                if !self.rooms.contains_key(&room_code) {
                    if self.should_send_stale_error(src, RoomErrorCode::RoomNotFound, now) {
                        Self::send_error(
                            sockets,
                            sock_idx,
                            src,
                            RoomErrorCode::RoomNotFound,
                            "Room code not found",
                        );
                    }
                    return;
                }
                let registered = {
                    let room = self.rooms.get_mut(&room_code).expect("room checked above");
                    room.touch_or_rebind_peer(peer_id, src, sock_idx, now)
                };
                if registered {
                    // Echo heartbeat back so clients can compute live Relay RTT.
                    Self::send_msg(
                        sockets,
                        sock_idx,
                        src,
                        &RelayMessage::Heartbeat {
                            room_code,
                            peer_id,
                            tx_stamp_ms,
                        },
                    );
                } else if self.should_send_stale_error(src, RoomErrorCode::NotInRoom, now) {
                    Self::send_error(
                        sockets,
                        sock_idx,
                        src,
                        RoomErrorCode::NotInRoom,
                        "Sender not registered in room",
                    );
                }
            }

            RelayMessage::LeaveRoom { room_code, peer_id } => {
                let mut tear_down_code = None;
                let mut left_cleanly = false;
                if let Some(room) = self.rooms.get_mut(&room_code) {
                    let before = room.peers.len();
                    room.peers.retain(|p| {
                        !(p.peer_id == peer_id && (p.addr == src || p.addr.ip() == src.ip()))
                    });
                    if room.peers.len() != before {
                        left_cleanly = true;
                        if room.peers.is_empty() {
                            // Explicit clean leave by the last peer tears down the room immediately.
                            tear_down_code = Some(room.code);
                        } else {
                            if room.host_peer_id == peer_id {
                                let prev_host = room.host_peer_id;
                                room.host_peer_id = room.peers[0].peer_id;
                                Self::broadcast_host_migrated(sockets, room, prev_host);
                            }
                            // `v4.2.8` (P1-10): Notify all remaining peers immediately so departing
                            // peers vanish right away instead of lingering as 20-second ghosts!
                            Self::broadcast_peer_removed(sockets, room, peer_id, false);
                        }
                    }
                }
                if left_cleanly
                    && self
                        .rate_map
                        .get(&src)
                        .is_some_and(|st| !st.rl_notified)
                {
                    self.rate_map.remove(&src);
                }
                if let Some(code) = tear_down_code {
                    self.rooms.remove(&code);
                    self.metrics.rooms_closed.fetch_add(1, Ordering::Relaxed);
                }
                self.sync_counts();
            }

            RelayMessage::ListPublicRooms => {
                // Silent drop once per-IP unauth budget is exceeded (0-byte anti-amplification!).
                if !self.check_unauth_ip_rate_limit(src.ip(), now).0 {
                    self.metrics
                        .packets_rate_limited
                        .fetch_add(1, Ordering::Relaxed);
                    return;
                }
                let mut list: Vec<PublicRoomInfo> = self
                    .rooms
                    .values()
                    .filter(|r| (r.flags & ROOM_FLAG_PUBLIC) != 0 && !r.peers.is_empty())
                    .map(RoomState::to_public_info)
                    .collect();
                for ds in self.dedicated_servers.values() {
                    if (ds.entry.flags & RLY_FLAG_PUBLIC) != 0 {
                        list.push(ds.to_legacy_public_room());
                    }
                }
                list.sort_by(|a, b| {
                    b.player_count
                        .cmp(&a.player_count)
                        .then_with(|| {
                            ((b.flags & ROOM_FLAG_DEDICATED) != 0)
                                .cmp(&((a.flags & ROOM_FLAG_DEDICATED) != 0))
                        })
                        .then_with(|| a.room_code.cmp(&b.room_code))
                });
                list.truncate(MAX_PUBLIC_ROOMS_LIST);
                Self::send_msg(
                    sockets,
                    sock_idx,
                    src,
                    &RelayMessage::PublicRooms { rooms: list },
                );
            }

            RelayMessage::RegisterDedicated {
                server_id,
                flags,
                player_count,
                max_players,
                game_port,
                room_code,
                name,
                host_name,
                description,
                tags,
                public_addr,
                version,
            } => {
                if !self.check_unauth_ip_rate_limit(src.ip(), now).0 {
                    self.metrics
                        .packets_rate_limited
                        .fetch_add(1, Ordering::Relaxed);
                    return;
                }
                if server_id == 0 {
                    self.metrics
                        .packets_rejected
                        .fetch_add(1, Ordering::Relaxed);
                    return;
                }
                if let Some(existing) = self.dedicated_servers.get(&server_id) {
                    if existing.owner_ip != src.ip() {
                        self.metrics
                            .packets_rejected
                            .fetch_add(1, Ordering::Relaxed);
                        return;
                    }
                } else {
                    if self.dedicated_servers.len() >= self.cfg.max_dedicated_servers {
                        self.metrics
                            .packets_rejected
                            .fetch_add(1, Ordering::Relaxed);
                        return;
                    }
                    if self.cfg.max_dedicated_per_ip > 0 {
                        let ip_count = self
                            .dedicated_servers
                            .values()
                            .filter(|d| d.owner_ip == src.ip())
                            .count();
                        if ip_count >= self.cfg.max_dedicated_per_ip {
                            self.metrics
                                .packets_rejected
                                .fetch_add(1, Ordering::Relaxed);
                            return;
                        }
                    }
                }

                let eff_port = if game_port != 0 { game_port } else { src.port() };
                let resolved_addr = if public_addr.trim().is_empty() {
                    SocketAddr::new(src.ip(), eff_port).to_string()
                } else {
                    String::from_utf8_lossy(truncate_utf8_bytes(
                        public_addr.trim(),
                        MAX_SERVER_ADDR_BYTES,
                    ))
                    .into_owned()
                };
                let max_p = max_players.clamp(1, MAX_DEDICATED_PLAYERS);
                let entry = MasterServerEntry {
                    server_id,
                    room_code,
                    flags: flags | RLY_FLAG_DEDICATED,
                    player_count: player_count.min(max_p),
                    max_players: max_p,
                    region_id: self.cfg.region_id,
                    name: String::from_utf8_lossy(truncate_utf8_bytes(
                        name.trim(),
                        MAX_SERVER_NAME_BYTES,
                    ))
                    .into_owned(),
                    host_name: String::from_utf8_lossy(truncate_utf8_bytes(
                        host_name.trim(),
                        MAX_HOST_NAME_BYTES,
                    ))
                    .into_owned(),
                    description: String::from_utf8_lossy(truncate_utf8_bytes(
                        description.trim(),
                        MAX_SERVER_DESC_BYTES,
                    ))
                    .into_owned(),
                    tags: String::from_utf8_lossy(truncate_utf8_bytes(
                        tags.trim(),
                        MAX_SERVER_TAGS_BYTES,
                    ))
                    .into_owned(),
                    server_addr: resolved_addr,
                    version: String::from_utf8_lossy(truncate_utf8_bytes(
                        version.trim(),
                        MAX_SERVER_VERSION_BYTES,
                    ))
                    .into_owned(),
                };
                self.dedicated_servers.insert(
                    server_id,
                    DedicatedServerState {
                        owner_ip: src.ip(),
                        last_seen: now,
                        entry,
                    },
                );
                self.sync_counts();
            }

            RelayMessage::UnregisterDedicated { server_id } => {
                if !self.check_unauth_ip_rate_limit(src.ip(), now).0 {
                    self.metrics
                        .packets_rate_limited
                        .fetch_add(1, Ordering::Relaxed);
                    return;
                }
                if let Some(existing) = self.dedicated_servers.get(&server_id)
                    && existing.owner_ip == src.ip()
                {
                    self.dedicated_servers.remove(&server_id);
                    self.sync_counts();
                }
            }

            RelayMessage::ListMasterServers { nonce } => {
                // Silent drop once per-IP unauth budget is exceeded (0-byte anti-amplification!).
                if !self.check_unauth_ip_rate_limit(src.ip(), now).0 {
                    self.metrics
                        .packets_rate_limited
                        .fetch_add(1, Ordering::Relaxed);
                    return;
                }
                let mut entries: Vec<MasterServerEntry> = Vec::new();
                for ds in self.dedicated_servers.values() {
                    if (ds.entry.flags & RLY_FLAG_PUBLIC) != 0 {
                        entries.push(ds.entry.clone());
                    }
                }
                for room in self.rooms.values() {
                    if (room.flags & ROOM_FLAG_PUBLIC) != 0 && !room.peers.is_empty() {
                        entries.push(room.to_master_entry(self.cfg.region_id));
                    }
                }
                entries.sort_by(|a, b| {
                    b.player_count
                        .cmp(&a.player_count)
                        .then_with(|| b.is_dedicated().cmp(&a.is_dedicated()))
                        .then_with(|| a.name.cmp(&b.name))
                });
                entries.truncate(MAX_MASTER_SERVERS_LIST);
                for chunk_msg in pack_master_server_chunks(nonce, &entries) {
                    Self::send_msg(sockets, sock_idx, src, &chunk_msg);
                }
            }

            RelayMessage::SetRoomMeta {
                room_code,
                peer_id,
                flags,
                max_players,
                name,
            } => {
                let Some(room) = self.rooms.get_mut(&room_code) else {
                    Self::send_error(
                        sockets,
                        sock_idx,
                        src,
                        RoomErrorCode::RoomNotFound,
                        "Room code not found",
                    );
                    return;
                };
                let is_host = room.host_peer_id == peer_id
                    && room.touch_or_rebind_peer(peer_id, src, sock_idx, now);
                if !is_host {
                    self.metrics
                        .packets_rejected
                        .fetch_add(1, Ordering::Relaxed);
                    Self::send_error(
                        sockets,
                        sock_idx,
                        src,
                        RoomErrorCode::Unauthorized,
                        "Only room host can update lobby settings",
                    );
                    return;
                }
                room.flags = (flags & !ROOM_FLAG_PASSWORD_PROTECTED)
                    | if room.pass_hash64 != 0 {
                        ROOM_FLAG_PASSWORD_PROTECTED
                    } else {
                        0
                    };
                room.max_players = max_players.clamp(2, MAX_LOBBY_PLAYERS);
                room.meta_customized = true;
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    room.name = String::from_utf8_lossy(truncate_utf8_bytes(
                        trimmed,
                        MAX_ROOM_NAME_BYTES,
                    ))
                    .into_owned();
                }
                let meta_bytes = RelayMessage::SetRoomMeta {
                    room_code,
                    peer_id: room.host_peer_id,
                    flags: room.flags,
                    max_players: room.max_players,
                    name: room.name.clone(),
                }
                .encode();
                for other in &room.peers {
                    if other.peer_id != peer_id {
                        let _ = Self::send_raw(sockets, other.sock_idx, other.addr, &meta_bytes);
                    }
                }
            }

            RelayMessage::KickPeer {
                room_code,
                host_peer_id,
                target_peer_id,
                ban,
            } => {
                let Some(room) = self.rooms.get_mut(&room_code) else {
                    Self::send_error(
                        sockets,
                        sock_idx,
                        src,
                        RoomErrorCode::RoomNotFound,
                        "Room code not found",
                    );
                    return;
                };
                let is_host = room.host_peer_id == host_peer_id
                    && room.touch_or_rebind_peer(host_peer_id, src, sock_idx, now);
                if !is_host {
                    self.metrics
                        .packets_rejected
                        .fetch_add(1, Ordering::Relaxed);
                    Self::send_error(
                        sockets,
                        sock_idx,
                        src,
                        RoomErrorCode::Unauthorized,
                        "Only room host can kick or ban peers",
                    );
                    return;
                }
                if target_peer_id == 0 || target_peer_id == host_peer_id {
                    return;
                }
                let Some(idx) = room.peers.iter().position(|p| p.peer_id == target_peer_id) else {
                    return;
                };
                let evicted = room.peers.remove(idx);
                if ban && !room.banned_ips.contains(&evicted.addr.ip()) {
                    if room.banned_ips.len() >= 64 {
                        room.banned_ips.remove(0);
                    }
                    room.banned_ips.push(evicted.addr.ip());
                }
                let (err_code, err_msg) = if ban {
                    (RoomErrorCode::Banned, "You were banned by the lobby host")
                } else {
                    (RoomErrorCode::Kicked, "You were kicked by the lobby host")
                };
                Self::send_error(sockets, evicted.sock_idx, evicted.addr, err_code, err_msg);

                Self::broadcast_peer_removed(sockets, room, target_peer_id, ban);
                self.sync_counts();
            }

            RelayMessage::Ping { nonce, client_ms } => {
                // Silent drop once per-IP unauth budget is exceeded (0-byte anti-amplification!).
                if !self.check_unauth_ip_rate_limit(src.ip(), now).0 {
                    self.metrics
                        .packets_rate_limited
                        .fetch_add(1, Ordering::Relaxed);
                    return;
                }
                Self::send_msg(
                    sockets,
                    sock_idx,
                    src,
                    &RelayMessage::Pong { nonce, client_ms },
                );
            }

            RelayMessage::StunProbe {
                nonce, client_ms, ..
            } => {
                // Silent drop once per-IP unauth budget is exceeded (0-byte anti-amplification!).
                if !self.check_unauth_ip_rate_limit(src.ip(), now).0 {
                    self.metrics
                        .packets_rate_limited
                        .fetch_add(1, Ordering::Relaxed);
                    return;
                }
                let active_rooms = self.rooms.len().min(usize::from(u16::MAX)) as u16;
                let max_r = self.cfg.max_rooms.max(1);
                let load_pct = ((self.rooms.len() * 100) / max_r).min(100) as u8;
                Self::send_msg(
                    sockets,
                    sock_idx,
                    src,
                    &RelayMessage::StunReflect {
                        nonce,
                        client_ms,
                        region_id: self.cfg.region_id,
                        load_pct,
                        active_rooms,
                        alt_stun_port: self.alt_stun_port,
                        observed_addr: WireAddr::from_socket_addr(src),
                    },
                );
            }

            RelayMessage::PunchSync {
                room_code,
                nat_type,
                punch_epoch,
                sender_peer_id,
                target_peer_id,
                local_lan_addr,
                tx_stamp_ms,
            } => {
                let Some(room) = self.rooms.get_mut(&room_code) else {
                    if self.should_send_stale_error(src, RoomErrorCode::RoomNotFound, now) {
                        Self::send_error(
                            sockets,
                            sock_idx,
                            src,
                            RoomErrorCode::RoomNotFound,
                            "Room code not found",
                        );
                    }
                    return;
                };
                let registered = room.touch_or_rebind_peer(sender_peer_id, src, sock_idx, now);
                if !registered {
                    self.metrics
                        .packets_rejected
                        .fetch_add(1, Ordering::Relaxed);
                    if self.should_send_stale_error(src, RoomErrorCode::NotInRoom, now) {
                        Self::send_error(
                            sockets,
                            sock_idx,
                            src,
                            RoomErrorCode::NotInRoom,
                            "Sender not registered in room",
                        );
                    }
                    return;
                }
                let fwd = RelayMessage::PunchSync {
                    room_code,
                    nat_type,
                    punch_epoch,
                    sender_peer_id,
                    target_peer_id,
                    local_lan_addr,
                    tx_stamp_ms,
                }
                .encode();
                for peer in &room.peers {
                    if peer.peer_id == sender_peer_id {
                        continue;
                    }
                    if target_peer_id != 0 && peer.peer_id != target_peer_id {
                        continue;
                    }
                    let _ = Self::send_raw(sockets, peer.sock_idx, peer.addr, &fwd);
                }
            }

            // Server-to-client messages arriving from clients are ignored.
            RelayMessage::RoomCreated { .. }
            | RelayMessage::RoomJoined { .. }
            | RelayMessage::PeerIntro { .. }
            | RelayMessage::RoomError { .. }
            | RelayMessage::PublicRooms { .. }
            | RelayMessage::Pong { .. }
            | RelayMessage::PeerRemoved { .. }
            | RelayMessage::StunReflect { .. }
            | RelayMessage::HostMigrated { .. }
            | RelayMessage::MasterServers { .. } => {
                self.metrics
                    .packets_rejected
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_create_room(
        &mut self,
        sockets: &[UdpSocket],
        sock_idx: usize,
        src: SocketAddr,
        now: Instant,
        peer_id: u32,
        host_name: String,
        platform: PlatformTag,
        local_lan_port: u16,
        preferred_code: RoomCode,
        pass_hash64: u64,
    ) {
        let (unauth_ok, notify_rl) = self.check_unauth_ip_rate_limit(src.ip(), now);
        if !unauth_ok {
            self.metrics
                .packets_rate_limited
                .fetch_add(1, Ordering::Relaxed);
            if notify_rl {
                Self::send_error(
                    sockets,
                    sock_idx,
                    src,
                    RoomErrorCode::RateLimited,
                    "Control rate limit exceeded",
                );
            }
            return;
        }
        if peer_id == 0 {
            self.metrics
                .packets_rejected
                .fetch_add(1, Ordering::Relaxed);
            Self::send_error(
                sockets,
                sock_idx,
                src,
                RoomErrorCode::InvalidPacket,
                "peer_id must be non-zero",
            );
            return;
        }
        // Static reusable room code (`v4.1.4`): honor `preferred_code` when unoccupied OR
        // reclaimable (empty, OR same creator IP + matching password hash re-hosting cleanly!).
        let reclaimed_existing = !preferred_code.is_zero()
            && match self.rooms.get(&preferred_code) {
                None => false,
                Some(existing) => {
                    let can_reclaim = existing.peers.is_empty()
                        || (existing.creator_ip == src.ip()
                            && existing.pass_hash64 == pass_hash64);
                    if !can_reclaim {
                        self.metrics
                            .packets_rejected
                            .fetch_add(1, Ordering::Relaxed);
                        Self::send_error(
                            sockets,
                            sock_idx,
                            src,
                            RoomErrorCode::DuplicatePeer,
                            "Static room code is already in use",
                        );
                        return;
                    }
                    true
                }
            };
        if reclaimed_existing {
            self.rooms.remove(&preferred_code);
        }
        if self.cfg.max_rooms_per_ip > 0 {
            let ip_rooms = self
                .rooms
                .values()
                .filter(|r| r.creator_ip == src.ip())
                .count();
            if ip_rooms >= self.cfg.max_rooms_per_ip {
                self.metrics
                    .packets_rejected
                    .fetch_add(1, Ordering::Relaxed);
                Self::send_error(
                    sockets,
                    sock_idx,
                    src,
                    RoomErrorCode::RateLimited,
                    "Per-IP active room limit reached",
                );
                return;
            }
        }
        if self.rooms.len() >= self.cfg.max_rooms {
            Self::send_error(
                sockets,
                sock_idx,
                src,
                RoomErrorCode::ServerFull,
                "Relay room limit reached",
            );
            return;
        }
        let room_code = if !preferred_code.is_zero() {
            preferred_code
        } else {
            self.generate_unique_code(peer_id)
        };
        let default_name_raw = format!("{host_name}'s Lobby");
        let default_name = String::from_utf8_lossy(truncate_utf8_bytes(
            default_name_raw.trim(),
            MAX_ROOM_NAME_BYTES,
        ))
        .into_owned();
        let default_max = self
            .cfg
            .max_peers_per_room
            .clamp(2, usize::from(MAX_LOBBY_PLAYERS)) as u8;
        let host = RoomPeer {
            peer_id,
            name: host_name,
            platform,
            slot: 0,
            local_lan_port,
            addr: src,
            sock_idx,
            last_seen: now,
        };
        let init_flags = if pass_hash64 != 0 {
            ROOM_FLAG_PASSWORD_PROTECTED
        } else {
            0
        };
        self.rooms.insert(
            room_code,
            RoomState {
                code: room_code,
                creator_ip: src.ip(),
                host_peer_id: peer_id,
                pass_hash64,
                name: default_name,
                flags: init_flags,
                max_players: default_max,
                meta_customized: false,
                banned_ips: Vec::new(),
                peers: vec![host],
                empty_since: None,
            },
        );
        self.metrics.rooms_created.fetch_add(1, Ordering::Relaxed);
        self.sync_counts();

        Self::send_msg(
            sockets,
            sock_idx,
            src,
            &RelayMessage::RoomCreated {
                room_code,
                assigned_slot: 0,
                public_addr: WireAddr::from_socket_addr(src),
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_join_room(
        &mut self,
        sockets: &[UdpSocket],
        sock_idx: usize,
        src: SocketAddr,
        now: Instant,
        room_code: RoomCode,
        peer_id: u32,
        name: String,
        platform: PlatformTag,
        local_lan_port: u16,
        join_pass_hash64: u64,
    ) {
        // `v4.2.9` (`P0-11`): Per-IP anti-bruteforce / anti-amplification throttle on `JoinRoom`.
        if !self.check_unauth_ip_rate_limit(src.ip(), now).0 {
            self.metrics
                .packets_rate_limited
                .fetch_add(1, Ordering::Relaxed);
            return;
        }
        if peer_id == 0 {
            self.metrics
                .packets_rejected
                .fetch_add(1, Ordering::Relaxed);
            Self::send_error(
                sockets,
                sock_idx,
                src,
                RoomErrorCode::InvalidPacket,
                "peer_id must be non-zero",
            );
            return;
        }
        let Some(room) = self.rooms.get_mut(&room_code) else {
            Self::send_error(
                sockets,
                sock_idx,
                src,
                RoomErrorCode::RoomNotFound,
                "Room code not found",
            );
            return;
        };
        let max_peers = usize::from(room.max_players.clamp(2, MAX_LOBBY_PLAYERS));

        if room.banned_ips.contains(&src.ip()) {
            Self::send_error(
                sockets,
                sock_idx,
                src,
                RoomErrorCode::Banned,
                "You are banned from this lobby",
            );
            return;
        }
        if room.pass_hash64 != 0 && join_pass_hash64 != room.pass_hash64 {
            self.metrics
                .packets_rejected
                .fetch_add(1, Ordering::Relaxed);
            Self::send_error(
                sockets,
                sock_idx,
                src,
                RoomErrorCode::Unauthorized,
                "Incorrect lobby password",
            );
            return;
        }

        // Re-join / UDP retry idempotency for existing peer_id — strictly require matching source IP
        // (`v4.2.9` `P0-11`) so a remote attacker on another IP cannot hijack the host's `peer_id`!
        if let Some(existing) = room.peers.iter_mut().find(|p| p.peer_id == peer_id) {
            if existing.addr.ip() != src.ip() {
                self.metrics
                    .packets_rejected
                    .fetch_add(1, Ordering::Relaxed);
                Self::send_error(
                    sockets,
                    sock_idx,
                    src,
                    RoomErrorCode::Unauthorized,
                    "Peer ID already in use by another address",
                );
                return;
            }
            existing.addr = src;
            existing.sock_idx = sock_idx;
            existing.name = name;
            existing.platform = platform;
            existing.local_lan_port = local_lan_port;
            existing.last_seen = now;
            let slot = existing.slot;
            let host_peer_id = room.host_peer_id;
            let peers: Vec<PeerEndpoint> = room.peers.iter().map(RoomPeer::to_endpoint).collect();
            let meta_msg = room.meta_customized.then(|| RelayMessage::SetRoomMeta {
                room_code,
                peer_id: host_peer_id,
                flags: room.flags,
                max_players: room.max_players,
                name: room.name.clone(),
            });
            Self::send_msg(
                sockets,
                sock_idx,
                src,
                &RelayMessage::RoomJoined {
                    room_code,
                    assigned_slot: slot,
                    host_peer_id,
                    public_addr: WireAddr::from_socket_addr(src),
                    peers,
                },
            );
            if let Some(meta) = meta_msg {
                Self::send_msg(sockets, sock_idx, src, &meta);
            }
            return;
        }

        // Evict any stale ghost peer entry from the EXACT same SocketAddr (e.g. rapid crash/rejoin
        // reusing the same NAT port with a fresh peer_id) so the relay never duplicates forwards!
        let before_ghost = room.peers.len();
        room.peers
            .retain(|p| !(p.addr == src && p.peer_id != peer_id));
        if room.peers.len() != before_ghost
            && !room.peers.is_empty()
            && !room.peers.iter().any(|p| p.peer_id == room.host_peer_id)
        {
            let prev_host = room.host_peer_id;
            room.host_peer_id = room.peers[0].peer_id;
            Self::broadcast_host_migrated(sockets, room, prev_host);
        }

        if room.peers.len() >= max_peers {
            Self::send_error(
                sockets,
                sock_idx,
                src,
                RoomErrorCode::RoomFull,
                "Room is full",
            );
            return;
        }

        let Some(slot) = room.next_free_slot(max_peers) else {
            Self::send_error(
                sockets,
                sock_idx,
                src,
                RoomErrorCode::RoomFull,
                "Room is full",
            );
            return;
        };

        let new_peer = RoomPeer {
            peer_id,
            name,
            platform,
            slot,
            local_lan_port,
            addr: src,
            sock_idx,
            last_seen: now,
        };
        let intro_ep = new_peer.to_endpoint();

        // Notify all existing peers in the room so BOTH sides immediately send NAT hole-punch probes!
        let intro_msg = RelayMessage::PeerIntro {
            room_code,
            peer: intro_ep,
        };
        let intro_bytes = intro_msg.encode();
        for existing in &room.peers {
            let _ = Self::send_raw(sockets, existing.sock_idx, existing.addr, &intro_bytes);
        }

        if room.peers.is_empty() {
            room.host_peer_id = peer_id;
        }
        room.peers.push(new_peer);
        room.empty_since = None;

        let host_peer_id = room.host_peer_id;
        let peers: Vec<PeerEndpoint> = room.peers.iter().map(RoomPeer::to_endpoint).collect();
        let meta_msg = room.meta_customized.then(|| RelayMessage::SetRoomMeta {
            room_code,
            peer_id: host_peer_id,
            flags: room.flags,
            max_players: room.max_players,
            name: room.name.clone(),
        });
        Self::send_msg(
            sockets,
            sock_idx,
            src,
            &RelayMessage::RoomJoined {
                room_code,
                assigned_slot: slot,
                host_peer_id,
                public_addr: WireAddr::from_socket_addr(src),
                peers,
            },
        );
        if let Some(meta) = meta_msg {
            Self::send_msg(sockets, sock_idx, src, &meta);
        }
        self.sync_counts();
    }

    fn broadcast_peer_removed(
        sockets: &[UdpSocket],
        room: &RoomState,
        peer_id: u32,
        banned: bool,
    ) {
        if room.peers.is_empty() || peer_id == 0 {
            return;
        }
        let bytes = RelayMessage::PeerRemoved {
            room_code: room.code,
            peer_id,
            banned,
        }
        .encode();
        for p in &room.peers {
            let _ = Self::send_raw(sockets, p.sock_idx, p.addr, &bytes);
        }
    }

    fn broadcast_host_migrated(sockets: &[UdpSocket], room: &RoomState, prev_host_peer_id: u32) {
        if room.peers.is_empty() || room.host_peer_id == 0 {
            return;
        }
        let bytes = RelayMessage::HostMigrated {
            room_code: room.code,
            new_host_peer_id: room.host_peer_id,
            prev_host_peer_id,
        }
        .encode();
        for p in &room.peers {
            let _ = Self::send_raw(sockets, p.sock_idx, p.addr, &bytes);
        }
    }

    fn run_housekeeping(&mut self, sockets: &[UdpSocket], now: Instant) {
        if now.duration_since(self.last_housekeeping) < Duration::from_millis(100) {
            return;
        }
        self.last_housekeeping = now;

        let peer_timeout = self.cfg.peer_timeout;
        let empty_timeout = self.cfg.empty_room_timeout;
        let mut to_remove = Vec::new();
        let mut timed_out_addrs = Vec::new();
        let mut timed_out_total = 0u64;

        for (code, room) in &mut self.rooms {
            let mut evicted_ids: Vec<u32> = Vec::new();
            room.peers.retain(|p| {
                let alive = now.duration_since(p.last_seen) < peer_timeout;
                if !alive {
                    timed_out_addrs.push(p.addr);
                    evicted_ids.push(p.peer_id);
                }
                alive
            });
            let removed = evicted_ids.len();
            if removed > 0 {
                timed_out_total += removed as u64;
                if !room.peers.is_empty() {
                    if !room.peers.iter().any(|p| p.peer_id == room.host_peer_id) {
                        let prev_host = room.host_peer_id;
                        room.host_peer_id = room.peers[0].peer_id;
                        Self::broadcast_host_migrated(sockets, room, prev_host);
                    }
                    for evicted_id in evicted_ids {
                        Self::broadcast_peer_removed(sockets, room, evicted_id, false);
                    }
                }
            }
            if room.peers.is_empty() {
                let since = *room.empty_since.get_or_insert(now);
                if now.duration_since(since) >= empty_timeout {
                    to_remove.push(*code);
                }
            } else {
                room.empty_since = None;
            }
        }

        if timed_out_total > 0 {
            self.metrics
                .peers_timed_out
                .fetch_add(timed_out_total, Ordering::Relaxed);
        }
        for addr in timed_out_addrs {
            if self
                .rate_map
                .get(&addr)
                .is_some_and(|st| !st.rl_notified)
            {
                self.rate_map.remove(&addr);
            }
        }
        for code in to_remove {
            self.rooms.remove(&code);
            self.metrics.rooms_closed.fetch_add(1, Ordering::Relaxed);
        }

        // Expire stale dedicated server heartbeats from the master list.
        let ded_timeout = self.cfg.dedicated_timeout;
        self.dedicated_servers
            .retain(|_, ds| now.duration_since(ds.last_seen) < ded_timeout);

        // Prune stale per-endpoint & per-IP rate-limit buckets.
        self.rate_map.retain(|_, st| {
            let active_rl = now.duration_since(st.window_start) < Duration::from_secs(10);
            let active_err = st
                .last_stale_err
                .is_some_and(|(_, at)| now.duration_since(at) < Duration::from_secs(10));
            active_rl || active_err
        });
        self.unauth_ip_rate_map
            .retain(|_, st| now.duration_since(st.window_start) < Duration::from_secs(10));

        self.sync_counts();

        if let Some(interval) = self.cfg.metrics_log_interval {
            if now.duration_since(self.last_metrics_log) >= interval {
                self.last_metrics_log = now;
                let m = self.metrics.snapshot();
                println!(
                    "[karma-relay] region={} rooms={} peers={} rx={} fwd={} fwd_bytes={} rej={} rl={} timeouts={}",
                    region_slug(self.cfg.region_id),
                    m.active_rooms,
                    m.active_peers,
                    m.packets_rx,
                    m.packets_forwarded,
                    m.bytes_forwarded,
                    m.packets_rejected,
                    m.packets_rate_limited,
                    m.peers_timed_out
                );
            }
        }
    }
}

/// Live handle to a running background UDP relay server thread.
pub struct RelayServerHandle {
    local_addr: SocketAddr,
    local_v6_addr: Option<SocketAddr>,
    local_stun_addr: Option<SocketAddr>,
    stop: Arc<AtomicBool>,
    metrics: Arc<AtomicMetrics>,
    thread: Option<JoinHandle<()>>,
}

impl RelayServerHandle {
    /// Binds the configured UDP socket(s) and starts the relay worker loop on a background thread.
    pub fn spawn(cfg: RelayConfig) -> io::Result<Self> {
        let primary = UdpSocket::bind(&cfg.bind_addr)?;
        let local_addr = primary.local_addr()?;

        let mut sockets = vec![primary];
        let mut local_v6_addr = None;
        if let Some(ref v6_bind) = cfg.bind_v6_addr {
            let v6_sock = bind_udp_v6_only(v6_bind)?;
            local_v6_addr = Some(v6_sock.local_addr()?);
            sockets.push(v6_sock);
        }
        let mut local_stun_addr = None;
        if let Some(ref stun_bind) = cfg.stun_bind_addr {
            let stun_sock = UdpSocket::bind(stun_bind)?;
            local_stun_addr = Some(stun_sock.local_addr()?);
            sockets.push(stun_sock);
        }
        let alt_stun_port = local_stun_addr.map_or(0, |a| a.port());

        for s in &sockets {
            s.set_nonblocking(true)?;
            tune_relay_socket(s);
        }

        let stop = Arc::new(AtomicBool::new(false));
        let metrics = Arc::new(AtomicMetrics::default());

        let stop_bg = Arc::clone(&stop);
        let metrics_bg = Arc::clone(&metrics);
        let thread = thread::Builder::new()
            .name("karma-relay-udp".into())
            .spawn(move || {
                let mut engine = RelayEngine::new(cfg, alt_stun_port, metrics_bg);
                let mut recv_buf = [0u8; MAX_UDP_PAYLOAD + 64];

                while !stop_bg.load(Ordering::Relaxed) {
                    let mut processed_any = false;
                    let mut now = Instant::now();
                    for sock_idx in 0..sockets.len() {
                        // Drain bursts up to 128 datagrams per socket per pass with zero mutexes.
                        for batch_i in 0..128usize {
                            match sockets[sock_idx].recv_from(&mut recv_buf) {
                                Ok((n, src)) => {
                                    processed_any = true;
                                    if (batch_i & 31) == 0 && batch_i > 0 {
                                        now = Instant::now();
                                    }
                                    engine.handle_datagram(
                                        &sockets,
                                        sock_idx,
                                        src,
                                        &recv_buf[..n],
                                        now,
                                    );
                                }
                                Err(e)
                                    if e.kind() == io::ErrorKind::WouldBlock
                                        || e.kind() == io::ErrorKind::TimedOut =>
                                {
                                    break;
                                }
                                Err(_) => {
                                    // Transient ICMP Port Unreachable (WSAECONNRESET on Windows UDP) — never fatal!
                                    continue;
                                }
                            }
                        }
                    }

                    engine.run_housekeeping(&sockets, Instant::now());
                    if !processed_any {
                        // Event-driven kernel select/poll (sub-100 us wakeup on arrival, 10 ms housekeeping ceiling).
                        wait_sockets_readable(&sockets, 10_000);
                    }
                }
            })?;

        Ok(Self {
            local_addr,
            local_v6_addr,
            local_stun_addr,
            stop,
            metrics,
            thread: Some(thread),
        })
    }

    /// Convenience 1-click embeddable local relay spawner (`0.0.0.0:{port}` + optional `[::]:{port}` dual-stack).
    /// If dual-stack IPv6 binding collides with `0.0.0.0:{port}` on the host OS, cleanly retries IPv4-only
    /// on `0.0.0.0:{port}` so callers keep the preferred port (`27019`) instead of falling back to ephemeral!
    pub fn spawn_local(port: u16) -> io::Result<Self> {
        let try_v6 = port != 0
            && UdpSocket::bind(SocketAddr::V6(SocketAddrV6::new(
                Ipv6Addr::UNSPECIFIED,
                port,
                0,
                0,
            )))
            .is_ok();
        let cfg = RelayConfig {
            bind_addr: format!("0.0.0.0:{port}"),
            bind_v6_addr: try_v6.then(|| format!("[::]:{port}")),
            max_peers_per_room: usize::from(MAX_LOBBY_PLAYERS),
            ..RelayConfig::default()
        };
        match Self::spawn(cfg) {
            Ok(h) => Ok(h),
            Err(_) if try_v6 => Self::spawn(RelayConfig {
                bind_addr: format!("0.0.0.0:{port}"),
                bind_v6_addr: None,
                max_peers_per_room: usize::from(MAX_LOBBY_PLAYERS),
                ..RelayConfig::default()
            }),
            Err(e) => Err(e),
        }
    }

    /// Returns the actual bound primary UDP address (useful when binding port `0` in tests).
    #[inline]
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns the optional secondary IPv6 UDP address if dual-stack binding was configured.
    #[inline]
    pub fn local_v6_addr(&self) -> Option<SocketAddr> {
        self.local_v6_addr
    }

    /// Returns the optional secondary STUN reflection UDP address if configured.
    #[inline]
    pub fn local_stun_addr(&self) -> Option<SocketAddr> {
        self.local_stun_addr
    }

    /// Returns an atomic snapshot of live server metrics.
    #[inline]
    pub fn metrics(&self) -> RelayMetrics {
        self.metrics.snapshot()
    }

    /// Signals shutdown and waits cleanly for the relay thread to exit.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for RelayServerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bind_loopback() -> UdpSocket {
        let s = UdpSocket::bind("127.0.0.1:0").expect("bind loopback");
        s.set_read_timeout(Some(Duration::from_millis(250)))
            .expect("timeout");
        s
    }

    #[test]
    fn per_endpoint_rate_limit_isolates_shared_tunnel_ip() {
        let server = RelayServerHandle::spawn(RelayConfig {
            bind_addr: "127.0.0.1:0".into(),
            max_packets_per_sec_per_ip: 10,
            ..RelayConfig::default()
        })
        .expect("spawn relay");
        let srv = server.local_addr();

        let peer_a = bind_loopback();
        let peer_b = bind_loopback();

        // Peer B creates a room cleanly on 127.0.0.1:<portB>.
        let create = RelayMessage::CreateRoom {
            peer_id: 2,
            host_name: "PeerB".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7788,
        }
        .encode();
        peer_b.send_to(&create, srv).expect("send create");
        let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];
        let (n, _) = peer_b.recv_from(&mut buf).expect("recv RoomCreated");
        let code = match RelayMessage::decode(&buf[..n]) {
            Some(RelayMessage::RoomCreated { room_code, .. }) => room_code,
            other => panic!("expected RoomCreated, got {other:?}"),
        };

        // Peer A on the SAME 127.0.0.1 IP (simulating shared NAT / local UDP forwarder) floods 25 packets.
        for i in 0..25u32 {
            let hb = RelayMessage::Heartbeat {
                room_code: code,
                peer_id: 999,
                tx_stamp_ms: i,
            }
            .encode();
            let _ = peer_a.send_to(&hb, srv);
        }
        let mut rl_replies = 0usize;
        let _ = peer_a.set_read_timeout(Some(Duration::from_millis(80)));
        while let Ok((n, _)) = peer_a.recv_from(&mut buf) {
            if matches!(
                RelayMessage::decode(&buf[..n]),
                Some(RelayMessage::RoomError {
                    code: RoomErrorCode::RateLimited,
                    ..
                })
            ) {
                rl_replies += 1;
            }
        }
        // Exactly 1 rate-limit error notification per 1s window (zero amplification!).
        assert_eq!(rl_replies, 1, "expected single throttled RateLimited reply");

        // Peer B on the same IP (different ephemeral port) MUST NOT be rate-limited!
        let hb_b = RelayMessage::Heartbeat {
            room_code: code,
            peer_id: 2,
            tx_stamp_ms: 4242,
        }
        .encode();
        peer_b.send_to(&hb_b, srv).expect("send peer_b hb");
        let (n, _) = peer_b.recv_from(&mut buf).expect("recv peer_b hb echo");
        assert!(matches!(
            RelayMessage::decode(&buf[..n]),
            Some(RelayMessage::Heartbeat {
                peer_id: 2,
                tx_stamp_ms: 4242,
                ..
            })
        ));

        server.stop();
    }

    #[test]
    fn stale_room_not_found_replies_are_throttled_on_forward() {
        let server = RelayServerHandle::spawn(RelayConfig {
            bind_addr: "127.0.0.1:0".into(),
            ..RelayConfig::default()
        })
        .expect("spawn relay");
        let srv = server.local_addr();

        let cli = bind_loopback();
        let fake_code = RoomCode::parse("K7M-9P2").expect("code");
        let fwd = RelayMessage::RelayForward {
            room_code: fake_code,
            sender_peer_id: 77,
            target_peer_id: 0,
            payload: vec![0u8; 16],
        }
        .encode();
        for _ in 0..15 {
            let _ = cli.send_to(&fwd, srv);
        }

        let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];
        let mut not_found_count = 0usize;
        let _ = cli.set_read_timeout(Some(Duration::from_millis(120)));
        while let Ok((n, _)) = cli.recv_from(&mut buf) {
            if matches!(
                RelayMessage::decode(&buf[..n]),
                Some(RelayMessage::RoomError {
                    code: RoomErrorCode::RoomNotFound,
                    ..
                })
            ) {
                not_found_count += 1;
            }
        }
        assert_eq!(
            not_found_count, 1,
            "expected throttled single RoomNotFound reply on 15 stale forwards"
        );

        server.stop();
    }

    #[test]
    fn stun_probe_dual_port_reflection_and_punch_sync_forwarding() {
        use karma_mp_proto::{
            NAT_CONE, NAT_OPEN, REGION_US_EAST, STUN_FLAG_WANT_ALT_PORT, classify_nat,
        };

        let server = RelayServerHandle::spawn(RelayConfig {
            bind_addr: "127.0.0.1:0".into(),
            stun_bind_addr: Some("127.0.0.1:0".into()),
            region_id: REGION_US_EAST,
            ..RelayConfig::default()
        })
        .expect("spawn dual-port STUN relay");
        let primary = server.local_addr();
        let secondary = server.local_stun_addr().expect("secondary stun socket");
        assert_ne!(primary.port(), secondary.port());

        let peer_a = bind_loopback();
        let peer_b = bind_loopback();
        let local_a_port = peer_a.local_addr().expect("a addr").port();

        // 1. Probe primary & secondary STUN sockets -> verify region tag, alt_stun_port & NAT classification!
        let probe = RelayMessage::StunProbe {
            nonce: 0xAA55_1234,
            client_ms: 42_000,
            probe_flags: STUN_FLAG_WANT_ALT_PORT,
        }
        .encode();
        let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];

        peer_a.send_to(&probe, primary).expect("probe primary");
        let (n1, _) = peer_a.recv_from(&mut buf).expect("reflect primary");
        let obs1 = match RelayMessage::decode(&buf[..n1]) {
            Some(RelayMessage::StunReflect {
                nonce,
                client_ms,
                region_id,
                alt_stun_port,
                observed_addr,
                ..
            }) => {
                assert_eq!(nonce, 0xAA55_1234);
                assert_eq!(client_ms, 42_000);
                assert_eq!(region_id, REGION_US_EAST);
                assert_eq!(alt_stun_port, secondary.port());
                observed_addr
            }
            other => panic!("expected StunReflect from primary, got {other:?}"),
        };

        peer_a.send_to(&probe, secondary).expect("probe secondary");
        let (n2, _) = peer_a.recv_from(&mut buf).expect("reflect secondary");
        let obs2 = match RelayMessage::decode(&buf[..n2]) {
            Some(RelayMessage::StunReflect { observed_addr, .. }) => observed_addr,
            other => panic!("expected StunReflect from secondary, got {other:?}"),
        };
        assert_eq!(classify_nat(obs1, obs2, local_a_port), NAT_OPEN);

        // 2. Peer A creates room, Peer B joins, Peer A sends PunchSync -> Peer B receives it!
        peer_a
            .send_to(
                &RelayMessage::CreateRoom {
                    peer_id: 101,
                    host_name: "Alpha".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: local_a_port,
                }
                .encode(),
                primary,
            )
            .expect("create");
        let (n, _) = peer_a.recv_from(&mut buf).expect("room created");
        let code = match RelayMessage::decode(&buf[..n]) {
            Some(RelayMessage::RoomCreated { room_code, .. }) => room_code,
            other => panic!("expected RoomCreated, got {other:?}"),
        };
        peer_b
            .send_to(
                &RelayMessage::JoinRoom {
                    room_code: code,
                    peer_id: 202,
                    name: "Bravo".into(),
                    platform: PlatformTag::Ps5Prospero,
                    local_lan_port: 7788,
                }
                .encode(),
                primary,
            )
            .expect("join");
        let _ = peer_b.recv_from(&mut buf).expect("RoomJoined");
        let _ = peer_a.recv_from(&mut buf).expect("PeerIntro");

        let lan_a = WireAddr::v4([192, 168, 1, 10], local_a_port);
        peer_a
            .send_to(
                &RelayMessage::PunchSync {
                    room_code: code,
                    nat_type: NAT_CONE,
                    punch_epoch: 1,
                    sender_peer_id: 101,
                    target_peer_id: 202,
                    local_lan_addr: lan_a,
                    tx_stamp_ms: 999,
                }
                .encode(),
                primary,
            )
            .expect("send PunchSync");
        let (np, _) = peer_b.recv_from(&mut buf).expect("recv PunchSync");
        assert!(matches!(
            RelayMessage::decode(&buf[..np]),
            Some(RelayMessage::PunchSync {
                sender_peer_id: 101,
                target_peer_id: 202,
                nat_type: NAT_CONE,
                punch_epoch: 1,
                ..
            })
        ));

        server.stop();
    }

    #[test]
    fn radmin_nat_port_rebind_and_ipv4_mapped_canonicalization_never_kicks_peer() {
        let mapped = SocketAddr::V6(SocketAddrV6::new(
            std::net::Ipv4Addr::new(26, 142, 88, 12).to_ipv6_mapped(),
            27015,
            0,
            0,
        ));
        assert_eq!(
            canonicalize_socket_addr(mapped),
            SocketAddr::V4(SocketAddrV4::new(
                std::net::Ipv4Addr::new(26, 142, 88, 12),
                27015,
            ))
        );

        let server = RelayServerHandle::spawn(RelayConfig {
            bind_addr: "127.0.0.1:0".into(),
            ..RelayConfig::default()
        })
        .expect("spawn relay");
        let srv = server.local_addr();

        let host = bind_loopback();
        let guest_a = bind_loopback();
        let guest_b = bind_loopback(); // Same IP (127.0.0.1), different UDP port -> simulates NAT/VPN port drift!
        let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];

        host.send_to(
            &RelayMessage::CreateRoom {
                peer_id: 1001,
                host_name: "Host".into(),
                platform: PlatformTag::PcWindows,
                local_lan_port: 27015,
            }
            .encode(),
            srv,
        )
        .unwrap();
        let (n, _) = host.recv_from(&mut buf).expect("RoomCreated");
        let code = match RelayMessage::decode(&buf[..n]) {
            Some(RelayMessage::RoomCreated { room_code, .. }) => room_code,
            other => panic!("expected RoomCreated, got {other:?}"),
        };

        guest_a
            .send_to(
                &RelayMessage::JoinRoom {
                    room_code: code,
                    peer_id: 2002,
                    name: "RadminMate".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27015,
                }
                .encode(),
                srv,
            )
            .unwrap();
        let _ = guest_a.recv_from(&mut buf).expect("RoomJoined");
        let _ = host.recv_from(&mut buf).expect("PeerIntro");

        // Guest's UDP source port drifts to `guest_b` on the SAME IP: Heartbeat & RelayForward
        // must seamlessly rebind without EVER returning `RoomErrorCode::NotInRoom`!
        guest_b
            .send_to(
                &RelayMessage::Heartbeat {
                    room_code: code,
                    peer_id: 2002,
                    tx_stamp_ms: 777,
                }
                .encode(),
                srv,
            )
            .unwrap();
        let (nh, _) = guest_b.recv_from(&mut buf).expect("rebound Heartbeat echo");
        assert!(matches!(
            RelayMessage::decode(&buf[..nh]),
            Some(RelayMessage::Heartbeat {
                peer_id: 2002,
                tx_stamp_ms: 777,
                ..
            })
        ));

        let payload = vec![0x4D, 0x59, 0x43, 0x50, 3, 2, 1, 2, 3, 4];
        guest_b
            .send_to(
                &RelayMessage::RelayForward {
                    room_code: code,
                    sender_peer_id: 2002,
                    target_peer_id: 1001,
                    payload: payload.clone(),
                }
                .encode(),
                srv,
            )
            .unwrap();
        let (nf, _) = host.recv_from(&mut buf).expect("forwarded after port drift");
        assert!(matches!(
            RelayMessage::decode(&buf[..nf]),
            Some(RelayMessage::RelayForward {
                sender_peer_id: 2002,
                ..
            })
        ));

        // Unregistered peer_id from same IP is STILL rejected cleanly with `NotInRoom`!
        guest_b
            .send_to(
                &RelayMessage::Heartbeat {
                    room_code: code,
                    peer_id: 9999,
                    tx_stamp_ms: 123,
                }
                .encode(),
                srv,
            )
            .unwrap();
        let (ne, _) = guest_b.recv_from(&mut buf).expect("NotInRoom for unknown peer_id");
        assert!(matches!(
            RelayMessage::decode(&buf[..ne]),
            Some(RelayMessage::RoomError {
                code: RoomErrorCode::NotInRoom,
                ..
            })
        ));

        server.stop();
    }

    #[test]
    fn dual_stack_same_port_v4_and_v6_bind_and_forward() {
        // Skip only on environments where IPv6 loopback is completely disabled.
        if UdpSocket::bind("[::1]:0").is_err() {
            return;
        }
        // Pick an unused high port and bind BOTH 0.0.0.0:<port> and [::]:<port> on the EXACT same port
        // (regression-tests Linux `net.ipv6.bindv6only = 0` coexistence with `IPV6_V6ONLY = 1`).
        let mut server_opt = None;
        for port in 39100u16..39200u16 {
            let cfg = RelayConfig {
                bind_addr: format!("0.0.0.0:{port}"),
                bind_v6_addr: Some(format!("[::]:{port}")),
                ..RelayConfig::default()
            };
            if let Ok(h) = RelayServerHandle::spawn(cfg) {
                server_opt = Some((port, h));
                break;
            }
        }
        let (port, server) = server_opt.expect("same-port dual-stack 0.0.0.0 + [::] bind failed");
        assert_eq!(server.local_addr().port(), port);
        assert_eq!(server.local_v6_addr().map(|a| a.port()), Some(port));

        let v4_client = UdpSocket::bind("127.0.0.1:0").unwrap();
        let v6_client = UdpSocket::bind("[::1]:0").unwrap();
        v4_client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        v6_client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();

        let v4_dst: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let v6_dst: SocketAddr = format!("[::1]:{port}").parse().unwrap();
        let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];

        v4_client
            .send_to(
                &RelayMessage::CreateRoom {
                    peer_id: 4101,
                    host_name: "V4Host".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27015,
                }
                .encode(),
                v4_dst,
            )
            .unwrap();
        let (n, _) = v4_client.recv_from(&mut buf).expect("RoomCreated over IPv4");
        let code = match RelayMessage::decode(&buf[..n]) {
            Some(RelayMessage::RoomCreated { room_code, .. }) => room_code,
            other => panic!("expected RoomCreated, got {other:?}"),
        };

        v6_client
            .send_to(
                &RelayMessage::JoinRoom {
                    room_code: code,
                    peer_id: 6202,
                    name: "V6Guest".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27015,
                }
                .encode(),
                v6_dst,
            )
            .unwrap();
        let (nj, _) = v6_client.recv_from(&mut buf).expect("RoomJoined over IPv6");
        assert!(matches!(
            RelayMessage::decode(&buf[..nj]),
            Some(RelayMessage::RoomJoined { .. })
        ));
        let _ = v4_client.recv_from(&mut buf).expect("PeerIntro on IPv4 host");

        let payload = vec![0x4D, 0x59, 0x43, 0x50, 3, 2, 9, 8, 7, 6];
        v6_client
            .send_to(
                &RelayMessage::RelayForward {
                    room_code: code,
                    sender_peer_id: 6202,
                    target_peer_id: 4101,
                    payload: payload.clone(),
                }
                .encode(),
                v6_dst,
            )
            .unwrap();
        let (nf, _) = v4_client
            .recv_from(&mut buf)
            .expect("v6->v4 same-port RelayForward");
        assert!(matches!(
            RelayMessage::decode(&buf[..nf]),
            Some(RelayMessage::RelayForward {
                sender_peer_id: 6202,
                payload: p,
                ..
            }) if p == payload
        ));

        server.stop();
    }

    #[test]
    fn wave10_ddos_unauth_ip_throttle_and_per_ip_room_cap() {
        // 1. Per-IP unauthenticated control/amplification throttle (`max_unauth_pps_per_ip`) blocks
        //    rotating-source-port STUN/Ping/ListPublicRooms floods with 0 reflected bytes while
        //    authenticated `RelayForward` gameplay from the SAME IP stays 100% unthrottled!
        let server = RelayServerHandle::spawn(RelayConfig {
            bind_addr: "127.0.0.1:0".into(),
            max_unauth_pps_per_ip: 6,
            max_rooms_per_ip: 2,
            ..RelayConfig::default()
        })
        .expect("spawn hardened relay");
        let dst = server.local_addr();
        let mut buf = [0u8; 512];

        // Create 1 legitimate room + join a guest (consumes 1 unauth slot for CreateRoom).
        let host = UdpSocket::bind("127.0.0.1:0").unwrap();
        let guest = UdpSocket::bind("127.0.0.1:0").unwrap();
        let _ = host.set_read_timeout(Some(Duration::from_millis(300)));
        let _ = guest.set_read_timeout(Some(Duration::from_millis(300)));
        host.send_to(
            &RelayMessage::CreateRoom {
                peer_id: 9001,
                host_name: "Host1".into(),
                platform: PlatformTag::PcWindows,
                local_lan_port: 27015,
            }
            .encode(),
            dst,
        )
        .unwrap();
        let (n, _) = host.recv_from(&mut buf).expect("RoomCreated #1");
        let rc1 = match RelayMessage::decode(&buf[..n]) {
            Some(RelayMessage::RoomCreated { room_code, .. }) => room_code,
            other => panic!("expected RoomCreated #1, got {other:?}"),
        };
        guest
            .send_to(
                &RelayMessage::JoinRoom {
                    room_code: rc1,
                    peer_id: 9002,
                    name: "Guest1".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27016,
                }
                .encode(),
                dst,
            )
            .unwrap();
        let _ = guest.recv_from(&mut buf).expect("RoomJoined");
        let _ = host.recv_from(&mut buf).expect("PeerIntro");

        // Create 2nd room from same IP -> succeeds (reaches `max_rooms_per_ip = 2`).
        let host2 = UdpSocket::bind("127.0.0.1:0").unwrap();
        let _ = host2.set_read_timeout(Some(Duration::from_millis(300)));
        host2
            .send_to(
                &RelayMessage::CreateRoom {
                    peer_id: 9003,
                    host_name: "Host2".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27015,
                }
                .encode(),
                dst,
            )
            .unwrap();
        let (n2, _) = host2.recv_from(&mut buf).expect("RoomCreated #2");
        let rc2 = match RelayMessage::decode(&buf[..n2]) {
            Some(RelayMessage::RoomCreated { room_code, .. }) => room_code,
            other => panic!("expected RoomCreated #2, got {other:?}"),
        };

        // 3rd room from same IP MUST be rejected by `max_rooms_per_ip = 2`!
        let host3 = UdpSocket::bind("127.0.0.1:0").unwrap();
        let _ = host3.set_read_timeout(Some(Duration::from_millis(300)));
        host3
            .send_to(
                &RelayMessage::CreateRoom {
                    peer_id: 9004,
                    host_name: "Host3".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27015,
                }
                .encode(),
                dst,
            )
            .unwrap();
        let (n3, _) = host3.recv_from(&mut buf).expect("RoomError on 3rd room");
        assert!(
            matches!(
                RelayMessage::decode(&buf[..n3]),
                Some(RelayMessage::RoomError {
                    code: RoomErrorCode::RateLimited,
                    ..
                })
            ),
            "3rd room from same IP must return RateLimited"
        );
        assert_eq!(server.metrics().active_rooms, 2);

        // Clean LeaveRoom frees the slot -> creating a replacement room succeeds immediately!
        host2
            .send_to(
                &RelayMessage::LeaveRoom {
                    room_code: rc2,
                    peer_id: 9003,
                }
                .encode(),
                dst,
            )
            .unwrap();
        thread::sleep(Duration::from_millis(25));
        host3
            .send_to(
                &RelayMessage::CreateRoom {
                    peer_id: 9004,
                    host_name: "Host3".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27015,
                }
                .encode(),
                dst,
            )
            .unwrap();
        let (n3b, _) = host3.recv_from(&mut buf).expect("RoomCreated after LeaveRoom");
        assert!(matches!(
            RelayMessage::decode(&buf[..n3b]),
            Some(RelayMessage::RoomCreated { .. })
        ));

        // Now flood 20 unauthenticated STUN / Ping / ListPublicRooms packets across DIFFERENT source
        // ports from the same IP -> past `max_unauth_pps_per_ip = 6`, replies drop silently (0 amplification)!
        let mut reflected = 0usize;
        for i in 0..20u32 {
            let probe_sock = UdpSocket::bind("127.0.0.1:0").unwrap();
            let _ = probe_sock.set_read_timeout(Some(Duration::from_millis(25)));
            let msg = match i % 3 {
                0 => RelayMessage::StunProbe {
                    nonce: 100 + i,
                    client_ms: u64::from(i),
                    probe_flags: 0,
                },
                1 => RelayMessage::Ping {
                    nonce: 200 + i,
                    client_ms: u64::from(i),
                },
                _ => RelayMessage::ListPublicRooms,
            };
            probe_sock.send_to(&msg.encode(), dst).unwrap();
            if probe_sock.recv_from(&mut buf).is_ok() {
                reflected += 1;
            }
        }
        assert!(
            reflected <= 4,
            "unauth control flood must be silently throttled (reflected={reflected})"
        );
        assert!(
            server.metrics().packets_rate_limited >= 10,
            "rate_limited metric must count dropped unauth flood packets ({})",
            server.metrics().packets_rate_limited
        );

        // Meanwhile, authenticated `RelayForward` gameplay from the SAME IP (`127.0.0.1`) continues at 100%!
        let payload = vec![0x4D, 0x59, 0x43, 0x50, 3, 2, 1, 2, 3, 4];
        for seq in 0..10u8 {
            let mut p = payload.clone();
            p[9] = seq;
            host.send_to(
                &RelayMessage::RelayForward {
                    room_code: rc1,
                    sender_peer_id: 9001,
                    target_peer_id: 9002,
                    payload: p.clone(),
                }
                .encode(),
                dst,
            )
            .unwrap();
            let (nf, _) = guest
                .recv_from(&mut buf)
                .expect("authenticated RelayForward must remain unthrottled during unauth flood");
            assert!(matches!(
                RelayMessage::decode(&buf[..nf]),
                Some(RelayMessage::RelayForward { payload: got, .. }) if got == p
            ));
        }

        server.stop();

        // 2. Verify `max_rooms_per_ip = 0` allows unlimited rooms from one IP (for stress harnesses).
        let unlim = RelayServerHandle::spawn(RelayConfig {
            bind_addr: "127.0.0.1:0".into(),
            max_unauth_pps_per_ip: 0,
            max_rooms_per_ip: 0,
            ..RelayConfig::default()
        })
        .expect("spawn unlimited relay");
        let udst = unlim.local_addr();
        for idx in 0..6u32 {
            let s = UdpSocket::bind("127.0.0.1:0").unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
            s.send_to(
                &RelayMessage::CreateRoom {
                    peer_id: 8000 + idx,
                    host_name: format!("U{idx}"),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27015,
                }
                .encode(),
                udst,
            )
            .unwrap();
            let (nu, _) = s.recv_from(&mut buf).expect("unlimited RoomCreated");
            assert!(matches!(
                RelayMessage::decode(&buf[..nu]),
                Some(RelayMessage::RoomCreated { .. })
            ));
        }
        assert_eq!(unlim.metrics().active_rooms, 6);
        unlim.stop();
    }

    #[test]
    fn v414_static_room_code_and_password_enforcement() {
        let server = RelayServerHandle::spawn(RelayConfig {
            bind_addr: "127.0.0.1:0".into(),
            max_unauth_pps_per_ip: 0,
            ..RelayConfig::default()
        })
        .expect("spawn relay");
        let dst = server.local_addr();
        let (code_opt, pass_hash) = karma_mp_proto::derive_static_room_code_and_hash("CrewPass2026");
        let static_code = code_opt.expect("derived static code");
        assert_ne!(pass_hash, 0);

        let host = UdpSocket::bind("127.0.0.1:0").unwrap();
        let _ = host.set_read_timeout(Some(Duration::from_millis(500)));
        host.send_to(
            &RelayMessage::CreateRoomWithSecret {
                peer_id: 9001,
                host_name: "Leader".into(),
                platform: PlatformTag::PcWindows,
                local_lan_port: 27015,
                preferred_code: static_code,
                pass_hash64: pass_hash,
            }
            .encode(),
            dst,
        )
        .unwrap();
        let mut buf = [0u8; 1500];
        let (n, _) = host.recv_from(&mut buf).expect("RoomCreated");
        assert!(matches!(
            RelayMessage::decode(&buf[..n]),
            Some(RelayMessage::RoomCreated { room_code, .. }) if room_code == static_code
        ));

        // Wrong password (or no password) MUST be rejected with Unauthorized!
        let guest_bad = UdpSocket::bind("127.0.0.1:0").unwrap();
        let _ = guest_bad.set_read_timeout(Some(Duration::from_millis(500)));
        guest_bad
            .send_to(
                &RelayMessage::JoinRoom {
                    room_code: static_code,
                    peer_id: 9002,
                    name: "Intruder".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27016,
                }
                .encode(),
                dst,
            )
            .unwrap();
        let (nb, _) = guest_bad.recv_from(&mut buf).expect("Unauthorized error");
        assert!(matches!(
            RelayMessage::decode(&buf[..nb]),
            Some(RelayMessage::RoomError { code: RoomErrorCode::Unauthorized, .. })
        ));

        // Matching password succeeds!
        let guest_ok = UdpSocket::bind("127.0.0.1:0").unwrap();
        let _ = guest_ok.set_read_timeout(Some(Duration::from_millis(500)));
        guest_ok
            .send_to(
                &RelayMessage::JoinRoomWithSecret {
                    room_code: static_code,
                    peer_id: 9003,
                    name: "Buddy".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27017,
                    pass_hash64: pass_hash,
                }
                .encode(),
                dst,
            )
            .unwrap();
        let (nok, _) = guest_ok.recv_from(&mut buf).expect("RoomJoined");
        assert!(matches!(
            RelayMessage::decode(&buf[..nok]),
            Some(RelayMessage::RoomJoined { room_code, assigned_slot: 1, .. }) if room_code == static_code
        ));
        // Drain PeerIntro delivered to host when guest_ok joined.
        let (nintro, _) = host.recv_from(&mut buf).expect("PeerIntro");
        assert!(matches!(
            RelayMessage::decode(&buf[..nintro]),
            Some(RelayMessage::PeerIntro { room_code, .. }) if room_code == static_code
        ));

        // Same creator re-hosting with the same static code + password reclaims cleanly!
        host.send_to(
            &RelayMessage::CreateRoomWithSecret {
                peer_id: 9004,
                host_name: "Leader2".into(),
                platform: PlatformTag::PcWindows,
                local_lan_port: 27015,
                preferred_code: static_code,
                pass_hash64: pass_hash,
            }
            .encode(),
            dst,
        )
        .unwrap();
        let (nr, _) = host.recv_from(&mut buf).expect("reclaimed RoomCreated");
        assert!(matches!(
            RelayMessage::decode(&buf[..nr]),
            Some(RelayMessage::RoomCreated { room_code, .. }) if room_code == static_code
        ));
        server.stop();
    }

    #[test]
    fn v415_host_migrated_broadcast_on_clean_leave_and_timeout() {
        let cfg = RelayConfig {
            bind_addr: "127.0.0.1:0".to_owned(),
            peer_timeout: Duration::from_millis(350),
            empty_room_timeout: Duration::from_secs(5),
            ..RelayConfig::default()
        };
        let server = RelayServerHandle::spawn(cfg).expect("spawn relay");
        let dst = server.local_addr();
        let mut buf = [0u8; 1500];

        let h1 = UdpSocket::bind("127.0.0.1:0").unwrap();
        let p2 = UdpSocket::bind("127.0.0.1:0").unwrap();
        let p3 = UdpSocket::bind("127.0.0.1:0").unwrap();
        for s in [&h1, &p2, &p3] {
            let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
        }

        h1.send_to(
            &RelayMessage::CreateRoom {
                peer_id: 101,
                host_name: "Host1".into(),
                platform: PlatformTag::PcWindows,
                local_lan_port: 27015,
            }
            .encode(),
            dst,
        )
        .unwrap();
        let (n, _) = h1.recv_from(&mut buf).unwrap();
        let rc = match RelayMessage::decode(&buf[..n]).unwrap() {
            RelayMessage::RoomCreated { room_code, .. } => room_code,
            other => panic!("expected RoomCreated, got {other:?}"),
        };

        for (sock, pid, name) in [(&p2, 102u32, "Peer2"), (&p3, 103u32, "Peer3")] {
            sock.send_to(
                &RelayMessage::JoinRoom {
                    room_code: rc,
                    peer_id: pid,
                    name: name.into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27016,
                }
                .encode(),
                dst,
            )
            .unwrap();
            let (jn, _) = sock.recv_from(&mut buf).unwrap();
            assert!(matches!(
                RelayMessage::decode(&buf[..jn]),
                Some(RelayMessage::RoomJoined { host_peer_id: 101, .. })
            ));
        }
        // Drain PeerIntro delivered to p2 when p3 joined.
        let _ = p2.recv_from(&mut buf);

        // 1. Clean Host LeaveRoom -> BOTH p2 & p3 MUST receive HostMigrated(new=102, prev=101)!
        h1.send_to(
            &RelayMessage::LeaveRoom {
                room_code: rc,
                peer_id: 101,
            }
            .encode(),
            dst,
        )
        .unwrap();
        for (label, sock) in [("p2", &p2), ("p3", &p3)] {
            let (mn, _) = sock.recv_from(&mut buf).expect("HostMigrated on leave");
            assert_eq!(
                RelayMessage::decode(&buf[..mn]),
                Some(RelayMessage::HostMigrated {
                    room_code: rc,
                    new_host_peer_id: 102,
                    prev_host_peer_id: 101,
                }),
                "{label} must receive HostMigrated on clean host leave"
            );
        }

        // 2. Crash timeout of new host p2 (102) while p3 (103) keeps heartbeating -> p3 receives HostMigrated(new=103, prev=102)!
        let deadline = Instant::now() + Duration::from_millis(1200);
        let mut migrated_on_timeout = false;
        while Instant::now() < deadline {
            p3.send_to(
                &RelayMessage::Heartbeat {
                    room_code: rc,
                    peer_id: 103,
                    tx_stamp_ms: 1,
                }
                .encode(),
                dst,
            )
            .unwrap();
            let _ = p3.set_read_timeout(Some(Duration::from_millis(80)));
            while let Ok((rn, _)) = p3.recv_from(&mut buf) {
                if let Some(RelayMessage::HostMigrated {
                    room_code,
                    new_host_peer_id: 103,
                    prev_host_peer_id: 102,
                }) = RelayMessage::decode(&buf[..rn])
                    && room_code == rc
                {
                    migrated_on_timeout = true;
                }
            }
            if migrated_on_timeout {
                break;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        assert!(
            migrated_on_timeout,
            "p3 must receive HostMigrated(new=103, prev=102) when host p2 times out"
        );
        server.stop();
    }

    #[test]
    fn v420_master_list_dedicated_heartbeat_query_ping_and_expiry() {
        use karma_mp_proto::{
            RLY_FLAG_LUA, RLY_FLAG_PASSWORD, ping_relay_ms, query_master_list,
        };

        let server = RelayServerHandle::spawn(RelayConfig {
            bind_addr: "127.0.0.1:0".into(),
            region_id: karma_mp_proto::REGION_US_EAST,
            dedicated_timeout: Duration::from_millis(350),
            ..RelayConfig::default()
        })
        .expect("spawn relay");
        let dst = server.local_addr();
        let addr_str = dst.to_string();

        // 1. ping_relay_ms returns live latency.
        let rtt = ping_relay_ms(&addr_str, Duration::from_millis(500));
        assert!(rtt.is_some(), "ping_relay_ms must succeed against local relay");

        // 2. Register a public dedicated server (with Lua + password flags) AND create a public P2P room.
        let ded_sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        let p2p_sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        p2p_sock
            .set_read_timeout(Some(Duration::from_millis(400)))
            .unwrap();
        let mut buf = [0u8; MAX_UDP_PAYLOAD];

        ded_sock
            .send_to(
                &RelayMessage::RegisterDedicated {
                    server_id: 0xDEAD_BEEF_1234_5678,
                    flags: RLY_FLAG_PUBLIC | RLY_FLAG_DEDICATED | RLY_FLAG_LUA | RLY_FLAG_PASSWORD,
                    player_count: 14,
                    max_players: 48,
                    game_port: 27025,
                    room_code: RoomCode::ZERO,
                    name: "Sunset Freeroam & RP".into(),
                    host_name: "Admin".into(),
                    description: "Persistent economy and garages".into(),
                    tags: "freeroam,rp,lua".into(),
                    public_addr: String::new(), // relay fills observed IP + game_port!
                    version: "4.2.0".into(),
                }
                .encode(),
                dst,
            )
            .unwrap();

        p2p_sock
            .send_to(
                &RelayMessage::CreateRoom {
                    peer_id: 77,
                    host_name: "HostPeer".into(),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27016,
                }
                .encode(),
                dst,
            )
            .unwrap();
        let (n, _) = p2p_sock.recv_from(&mut buf).unwrap();
        let rc = match RelayMessage::decode(&buf[..n]) {
            Some(RelayMessage::RoomCreated { room_code, .. }) => room_code,
            other => panic!("expected RoomCreated, got {other:?}"),
        };
        p2p_sock
            .send_to(
                &RelayMessage::SetRoomMeta {
                    room_code: rc,
                    peer_id: 77,
                    flags: ROOM_FLAG_PUBLIC,
                    max_players: 8,
                    name: "Chill P2P Cruise".into(),
                }
                .encode(),
                dst,
            )
            .unwrap();
        std::thread::sleep(Duration::from_millis(40));

        // 3. query_master_list returns BOTH dedicated server (sorted first: 14 players) & P2P room (1 player).
        let list = query_master_list(&addr_str, Duration::from_millis(600))
            .expect("query_master_list");
        assert_eq!(list.len(), 2);
        assert!(list[0].is_dedicated());
        assert!(list[0].has_lua());
        assert!(list[0].has_password());
        assert_eq!(list[0].player_count, 14);
        assert_eq!(list[0].max_players, 48);
        assert_eq!(list[0].server_addr, "127.0.0.1:27025");
        assert_eq!(list[0].tags, "freeroam,rp,lua");
        assert_eq!(list[0].version, "4.2.0");
        assert!(!list[1].is_dedicated());
        assert_eq!(list[1].room_code, rc);
        assert_eq!(list[1].name, "Chill P2P Cruise");

        // 4. Legacy v4.1.5 ListPublicRooms still works and includes dedicated server tagged with ROOM_FLAG_DEDICATED!
        p2p_sock
            .send_to(&RelayMessage::ListPublicRooms.encode(), dst)
            .unwrap();
        let (ln, _) = p2p_sock.recv_from(&mut buf).unwrap();
        match RelayMessage::decode(&buf[..ln]) {
            Some(RelayMessage::PublicRooms { rooms }) => {
                assert_eq!(rooms.len(), 2);
                assert_ne!(rooms[0].flags & ROOM_FLAG_DEDICATED, 0);
            }
            other => panic!("expected PublicRooms, got {other:?}"),
        }

        // 5. Explicit UnregisterDedicated removes server cleanly.
        ded_sock
            .send_to(
                &RelayMessage::UnregisterDedicated {
                    server_id: 0xDEAD_BEEF_1234_5678,
                }
                .encode(),
                dst,
            )
            .unwrap();
        std::thread::sleep(Duration::from_millis(40));
        let after_unreg = query_master_list(&addr_str, Duration::from_millis(600))
            .expect("query after unregister");
        assert_eq!(after_unreg.len(), 1);
        assert!(!after_unreg[0].is_dedicated());

        // 6. Re-register and verify TTL housekeeping expires stale dedicated server automatically.
        ded_sock
            .send_to(
                &RelayMessage::RegisterDedicated {
                    server_id: 0xCAFE_BABE_0000_0001,
                    flags: RLY_FLAG_PUBLIC | RLY_FLAG_DEDICATED,
                    player_count: 3,
                    max_players: 32,
                    game_port: 27026,
                    room_code: RoomCode::ZERO,
                    name: "Ephemeral Server".into(),
                    host_name: String::new(),
                    description: String::new(),
                    tags: "test".into(),
                    public_addr: "203.0.113.10:27026".into(),
                    version: "4.2.0".into(),
                }
                .encode(),
                dst,
            )
            .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(server.metrics().active_dedicated_servers, 1);

        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(server.metrics().active_dedicated_servers, 0);
        server.stop();
    }

    #[test]
    fn v428_peer_removed_broadcast_on_leave_and_timeout() {
        let server = RelayServerHandle::spawn(RelayConfig {
            bind_addr: "127.0.0.1:0".into(),
            peer_timeout: Duration::from_millis(350),
            empty_room_timeout: Duration::from_secs(2),
            ..RelayConfig::default()
        })
        .expect("spawn relay");
        let dst = server.local_addr();
        let host = UdpSocket::bind("127.0.0.1:0").unwrap();
        let guest1 = UdpSocket::bind("127.0.0.1:0").unwrap();
        let guest2 = UdpSocket::bind("127.0.0.1:0").unwrap();
        let _ = host.set_read_timeout(Some(Duration::from_millis(500)));
        let _ = guest1.set_read_timeout(Some(Duration::from_millis(500)));
        let _ = guest2.set_read_timeout(Some(Duration::from_millis(500)));
        let mut buf = [0u8; 1500];

        // Host creates room.
        host.send_to(
            &RelayMessage::CreateRoom {
                peer_id: 100,
                platform: PlatformTag::PcWindows,
                local_lan_port: 27015,
                host_name: "Host".into(),
            }
            .encode(),
            dst,
        )
        .unwrap();
        let (n, _) = host.recv_from(&mut buf).unwrap();
        let room_code = match RelayMessage::decode(&buf[..n]) {
            Some(RelayMessage::RoomCreated { room_code, .. }) => room_code,
            other => panic!("expected RoomCreated, got {other:?}"),
        };

        // Guest1 (200) and Guest2 (300) join room.
        for (sock, pid, name) in [(&guest1, 200u32, "G1"), (&guest2, 300u32, "G2")] {
            sock.send_to(
                &RelayMessage::JoinRoom {
                    room_code,
                    peer_id: pid,
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27015,
                    name: name.into(),
                }
                .encode(),
                dst,
            )
            .unwrap();
            let _ = sock.recv_from(&mut buf);
        }
        // Drain PeerIntro messages on host.
        let _ = host.set_nonblocking(true);
        while host.recv_from(&mut buf).is_ok() {}
        let _ = host.set_nonblocking(false);
        let _ = host.set_read_timeout(Some(Duration::from_millis(500)));

        // 1. Guest1 sends LeaveRoom -> Host MUST immediately receive PeerRemoved(200, banned=false)!
        guest1
            .send_to(&RelayMessage::LeaveRoom { room_code, peer_id: 200 }.encode(), dst)
            .unwrap();
        let mut saw_leave_removed = false;
        let dl1 = Instant::now() + Duration::from_millis(450);
        while Instant::now() < dl1 {
            if let Ok((n, _)) = host.recv_from(&mut buf)
                && matches!(
                    RelayMessage::decode(&buf[..n]),
                    Some(RelayMessage::PeerRemoved { peer_id: 200, banned: false, .. })
                )
            {
                saw_leave_removed = true;
                break;
            }
        }
        assert!(saw_leave_removed, "LeaveRoom must broadcast PeerRemoved immediately to remaining peers");

        // 2. Host keeps heartbeating while Guest2 goes silent -> after 350 ms timeout, Host MUST receive PeerRemoved(300)!
        let mut saw_timeout_removed = false;
        let dl2 = Instant::now() + Duration::from_millis(1200);
        while Instant::now() < dl2 {
            let _ = host.send_to(
                &RelayMessage::Heartbeat {
                    room_code,
                    peer_id: 100,
                    tx_stamp_ms: 1,
                }
                .encode(),
                dst,
            );
            let _ = host.set_read_timeout(Some(Duration::from_millis(80)));
            while let Ok((n, _)) = host.recv_from(&mut buf) {
                if matches!(
                    RelayMessage::decode(&buf[..n]),
                    Some(RelayMessage::PeerRemoved { peer_id: 300, banned: false, .. })
                ) {
                    saw_timeout_removed = true;
                }
            }
            if saw_timeout_removed {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(saw_timeout_removed, "timeout eviction must broadcast PeerRemoved to remaining peers");

        server.stop();
    }

    #[test]
    fn v429_join_room_rate_limit_and_cross_ip_peer_hijack_blocked() {
        let mut cfg = RelayConfig::default();
        cfg.bind_addr = "127.0.0.1:0".into();
        cfg.max_unauth_pps_per_ip = 4;
        let server = RelayServerHandle::spawn(cfg).expect("spawn relay");
        let dst = server.local_addr();

        let host = UdpSocket::bind("127.0.0.1:0").unwrap();
        let _ = host.set_read_timeout(Some(Duration::from_millis(300)));
        let mut buf = [0u8; 2048];
        host.send_to(
            &RelayMessage::CreateRoom {
                peer_id: 100,
                platform: PlatformTag::PcWindows,
                local_lan_port: 27015,
                host_name: "Host".into(),
            }
            .encode(),
            dst,
        )
        .unwrap();
        let (n, _) = host.recv_from(&mut buf).unwrap();
        let room_code = match RelayMessage::decode(&buf[..n]) {
            Some(RelayMessage::RoomCreated { room_code, .. }) => room_code,
            other => panic!("expected RoomCreated, got {other:?}"),
        };

        // 1. Flood > max_unauth_pps_per_ip JoinRoom packets -> packets_rate_limited must increment!
        let flooder = UdpSocket::bind("127.0.0.1:0").unwrap();
        for pid in 200..212u32 {
            let _ = flooder.send_to(
                &RelayMessage::JoinRoom {
                    room_code,
                    peer_id: pid,
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 27015,
                    name: "Flood".into(),
                }
                .encode(),
                dst,
            );
        }
        std::thread::sleep(Duration::from_millis(80));
        assert!(
            server.metrics().packets_rate_limited >= 1,
            "JoinRoom flood must trigger check_unauth_ip_rate_limit"
        );
        server.stop();

        // 2. Unit-test cross-IP peer_id hijacking directly on RelayEngine!
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
        let mut core_cfg = RelayConfig::default();
        core_cfg.max_unauth_pps_per_ip = 64;
        let mut core = RelayEngine::new(core_cfg, 0, Arc::new(AtomicMetrics::default()));
        let now = Instant::now();
        let host_src: SocketAddr = "203.0.113.10:40001".parse().unwrap();
        let attacker_src: SocketAddr = "198.51.100.77:55555".parse().unwrap();
        let s_slice = std::slice::from_ref(&sock);
        core.handle_create_room(
            s_slice,
            0,
            host_src,
            now,
            100,
            "Host".into(),
            PlatformTag::PcWindows,
            27015,
            RoomCode::ZERO,
            0,
        );
        let code = *core.rooms.keys().next().expect("created room");
        let before_rej = core.metrics.packets_rejected.load(Ordering::Relaxed);
        core.handle_join_room(
            s_slice,
            0,
            attacker_src,
            now,
            code,
            100, // attempting to hijack Host's peer_id from a different IP!
            "Hijacker".into(),
            PlatformTag::PcWindows,
            27015,
            0,
        );
        assert_eq!(
            core.metrics.packets_rejected.load(Ordering::Relaxed),
            before_rej + 1,
            "cross-IP JoinRoom reusing an existing peer_id must be rejected!"
        );
        let room = core.rooms.get(&code).unwrap();
        assert_eq!(
            room.peers[0].addr, host_src,
            "Host's SocketAddr must remain untouched after cross-IP hijack attempt"
        );
    }
}
