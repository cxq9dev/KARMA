//! `MYRL` v1 Room-Code Rendezvous, UDP NAT Hole-Punching, and Transparent Relay protocol.

use alloc::string::String;
use alloc::vec::Vec;

use crate::wire::{
    MAX_UDP_PAYLOAD, PlatformTag, RELAY_MAGIC, RELAY_PROTO_VER, RoomCode, WireReader, WireWriter,
    truncate_utf8_bytes,
};

// `MYRL` message kinds (byte 5 of every MYRL datagram).
pub const RLY_CREATE_ROOM: u8 = 1;
pub const RLY_ROOM_CREATED: u8 = 2;
pub const RLY_JOIN_ROOM: u8 = 3;
pub const RLY_ROOM_JOINED: u8 = 4;
pub const RLY_PEER_INTRO: u8 = 5;
pub const RLY_RELAY_FORWARD: u8 = 6;
pub const RLY_HEARTBEAT: u8 = 7;
pub const RLY_LEAVE_ROOM: u8 = 8;
pub const RLY_ROOM_ERROR: u8 = 9;
pub const RLY_LIST_PUBLIC_ROOMS: u8 = 10;
pub const RLY_PUBLIC_ROOMS: u8 = 11;
pub const RLY_SET_ROOM_META: u8 = 12;
pub const RLY_KICK_PEER: u8 = 13;
pub const RLY_PING: u8 = 14;
pub const RLY_PONG: u8 = 15;
pub const RLY_PEER_REMOVED: u8 = 16;
/// Wave 4 additive STUN/RTT region discovery probe (`24` bytes total).
pub const RLY_STUN_PROBE: u8 = 17;
/// Wave 4 additive STUN reflection + server region/load reply (`48` bytes total).
pub const RLY_STUN_REFLECT: u8 = 18;
/// Wave 4 additive simultaneous UDP NAT hole-punch coordination frame (`48` bytes total).
pub const RLY_PUNCH_SYNC: u8 = 19;
/// `v4.1.5` additive Host Migration notification broadcast to all remaining peers (`24` bytes total).
pub const RLY_HOST_MIGRATED: u8 = 20;
/// `v4.2.0` additive Dedicated Server registration / periodic heartbeat into a master relay.
pub const RLY_REGISTER_DEDICATED: u8 = 21;
/// `v4.2.0` additive Dedicated Server graceful deregistration from a master relay.
pub const RLY_UNREGISTER_DEDICATED: u8 = 22;
/// `v4.2.0` additive unified Master List query returning both dedicated servers and public P2P lobbies.
pub const RLY_LIST_MASTER_SERVERS: u8 = 23;
/// `v4.2.0` additive unified Master List reply carrying chunked `MasterServerEntry` records.
pub const RLY_MASTER_SERVERS: u8 = 24;

pub const STUN_PROBE_PAYLOAD_SIZE: usize = 16;
pub const STUN_REFLECT_PAYLOAD_SIZE: usize = 40;
pub const PUNCH_SYNC_PAYLOAD_SIZE: usize = 40;

pub const STUN_FLAG_WANT_ALT_PORT: u8 = 1 << 0;

/// Built-in regional relay wire tags (`MYRL_REGION_*`).
pub const REGION_AUTO: u8 = 0;
pub const REGION_US_EAST: u8 = 1;
pub const REGION_EU_CENTRAL: u8 = 2;
pub const REGION_SA: u8 = 3;
pub const REGION_AP_EAST: u8 = 4;
pub const REGION_CUSTOM: u8 = 254;
pub const REGION_LOCAL_LAN: u8 = 255;

/// NAT classification tags (`MYRL_NAT_*`).
pub const NAT_UNKNOWN: u8 = 0;
pub const NAT_OPEN: u8 = 1;
pub const NAT_CONE: u8 = 2;
pub const NAT_SEQUENTIAL: u8 = 3;
pub const NAT_SYMMETRIC: u8 = 4;

/// Maps a region CLI/config slug (`"us-east"`, `"eu-central"`, `"sa"`, `"ap-east"`, `"custom"`, `"lan"`) to wire `REGION_*`.
pub fn region_id_from_slug(slug: &str) -> u8 {
    match slug.trim().to_ascii_lowercase().as_str() {
        "auto" => REGION_AUTO,
        "us-east" | "us" | "na" | "na-east" => REGION_US_EAST,
        "eu-central" | "eu" | "europe" => REGION_EU_CENTRAL,
        "sa" | "sa-east" | "south-america" | "br" => REGION_SA,
        "ap-east" | "ap" | "asia" => REGION_AP_EAST,
        "lan" | "local" | "local-lan" | "direct" => REGION_LOCAL_LAN,
        _ => REGION_CUSTOM,
    }
}

/// Maps a wire `REGION_*` tag back to its canonical lowercase slug.
#[inline]
pub const fn region_slug(region_id: u8) -> &'static str {
    match region_id {
        REGION_AUTO => "auto",
        REGION_US_EAST => "us-east",
        REGION_EU_CENTRAL => "eu-central",
        REGION_SA => "sa",
        REGION_AP_EAST => "ap-east",
        REGION_LOCAL_LAN => "lan",
        _ => "custom",
    }
}

/// Human-friendly display label for a wire `NAT_*` classification.
#[inline]
pub const fn nat_type_label(nat_type: u8) -> &'static str {
    match nat_type {
        NAT_OPEN => "Open NAT",
        NAT_CONE => "Cone NAT (P2P OK)",
        NAT_SEQUENTIAL => "Sequential NAT",
        NAT_SYMMETRIC => "Symmetric NAT (Relay)",
        _ => "Detecting...",
    }
}

/// Classifies local NAT type from two distinct STUN reflections (two regional servers or primary + alt STUN port).
/// Exact parity with `myrl_classify_nat` in `include/karma_mp_proto.h`.
#[inline]
pub const fn classify_nat(ref_a: WireAddr, ref_b: WireAddr, local_port: u16) -> u8 {
    if ref_a.family == ADDR_FAMILY_NONE || ref_b.family == ADDR_FAMILY_NONE {
        return NAT_UNKNOWN;
    }
    if ref_a.family != ref_b.family {
        return NAT_SYMMETRIC;
    }
    let mut i = 0;
    while i < 16 {
        if ref_a.octets[i] != ref_b.octets[i] {
            return NAT_SYMMETRIC;
        }
        i += 1;
    }
    if ref_a.port == ref_b.port {
        return if local_port != 0 && ref_a.port == local_port {
            NAT_OPEN
        } else {
            NAT_CONE
        };
    }
    let delta = if ref_a.port > ref_b.port {
        ref_a.port - ref_b.port
    } else {
        ref_b.port - ref_a.port
    };
    if delta <= 4 {
        NAT_SEQUENTIAL
    } else {
        NAT_SYMMETRIC
    }
}

// Room metadata bitflags (`PublicRoomInfo::flags` & `SetRoomMeta::flags`).
pub const ROOM_FLAG_PUBLIC: u8 = 1 << 0;
pub const ROOM_FLAG_FAIR_PLAY_NO_GODMODE: u8 = 1 << 1;
pub const ROOM_FLAG_FRIENDLY_FIRE: u8 = 1 << 2;
/// Wave 8: Host-authoritative `Sync World` setting in `SetRoomMeta::flags`.
pub const ROOM_FLAG_SYNC_WORLD: u8 = 1 << 3;
/// Wave 8: Host-authoritative `Empty World` setting in `SetRoomMeta::flags`.
pub const ROOM_FLAG_EMPTY_WORLD: u8 = 1 << 4;
/// Wave 8: Marks `ROOM_FLAG_SYNC_WORLD` / `ROOM_FLAG_EMPTY_WORLD` as authoritative Host room policy
/// (keeps 100% backward compatibility with pre-Wave-8 hosts that leave bits 3..5 zero).
pub const ROOM_FLAG_WORLD_POLICY_AUTH: u8 = 1 << 5;

/// Maximum public rooms returned in one `RLY_PUBLIC_ROOMS` datagram (`<= 1200` bytes MTU-safe).
pub const MAX_PUBLIC_ROOMS_LIST: usize = 16;

/// Maximum UTF-8 byte length of a public room title (`24` bytes).
pub const MAX_ROOM_NAME_BYTES: usize = 24;

/// Maximum UTF-8 byte length of a public room host display name (`20` bytes).
pub const MAX_HOST_NAME_BYTES: usize = 20;

/// Maximum players allowed per lobby via `RLY_SET_ROOM_META` (`2..=16`).
pub const MAX_LOBBY_PLAYERS: u8 = 16;

/// Exact wire size of `WireAddr` (`20` bytes: `family(1) + res(1) + port(2) + octets(16)`).
pub const WIRE_ADDR_SIZE: usize = 20;

/// Exact wire size of `PeerEndpoint` (`52` bytes).
pub const PEER_ENDPOINT_SIZE: usize = 52;

/// Maximum peer name length in `MYRL` packets (`23` UTF-8 bytes).
pub const MAX_RELAY_NAME_BYTES: usize = 23;

/// Maximum inner payload carried inside `RelayForward` (`1160` bytes -> `1184 <= 1200` total).
pub const MAX_RELAY_INNER_PAYLOAD: usize = 1160;

/// Maximum error message UTF-8 byte length in `RoomError`.
pub const MAX_RELAY_ERROR_MSG_BYTES: usize = 96;

/// `WireAddr` address family values.
pub const ADDR_FAMILY_NONE: u8 = 0;
pub const ADDR_FAMILY_V4: u8 = 4;
pub const ADDR_FAMILY_V6: u8 = 6;

/// Compact `#![no_std]` IPv4 / IPv6 socket endpoint (`20` bytes on wire).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WireAddr {
    pub family: u8,
    pub port: u16,
    pub octets: [u8; 16],
}

impl WireAddr {
    pub const NONE: Self = Self {
        family: ADDR_FAMILY_NONE,
        port: 0,
        octets: [0u8; 16],
    };

    #[inline]
    pub const fn v4(ip: [u8; 4], port: u16) -> Self {
        let mut octets = [0u8; 16];
        octets[0] = ip[0];
        octets[1] = ip[1];
        octets[2] = ip[2];
        octets[3] = ip[3];
        Self {
            family: ADDR_FAMILY_V4,
            port,
            octets,
        }
    }

    #[inline]
    pub const fn v6(ip: [u8; 16], port: u16) -> Self {
        Self {
            family: ADDR_FAMILY_V6,
            port,
            octets: ip,
        }
    }

    #[inline]
    pub const fn ipv4_octets(&self) -> Option<[u8; 4]> {
        if self.family == ADDR_FAMILY_V4 {
            Some([
                self.octets[0],
                self.octets[1],
                self.octets[2],
                self.octets[3],
            ])
        } else {
            None
        }
    }

    pub fn write_to(&self, w: &mut WireWriter) {
        w.write_u8(self.family);
        w.write_u8(0);
        w.write_u16(self.port);
        w.write_bytes(&self.octets);
    }

    pub fn read_from(r: &mut WireReader<'_>) -> Option<Self> {
        let family = r.read_u8()?;
        let _res = r.read_u8()?;
        let port = r.read_u16()?;
        let octets = r.read_fixed::<16>()?;
        if family != ADDR_FAMILY_NONE && family != ADDR_FAMILY_V4 && family != ADDR_FAMILY_V6 {
            return None;
        }
        Some(Self {
            family,
            port,
            octets,
        })
    }

    #[cfg(feature = "std")]
    pub fn from_socket_addr(addr: std::net::SocketAddr) -> Self {
        match addr {
            std::net::SocketAddr::V4(v4) => Self::v4(v4.ip().octets(), v4.port()),
            std::net::SocketAddr::V6(v6) => Self::v6(v6.ip().octets(), v6.port()),
        }
    }

    #[cfg(feature = "std")]
    pub fn to_socket_addr(self) -> Option<std::net::SocketAddr> {
        match self.family {
            ADDR_FAMILY_V4 => Some(std::net::SocketAddr::V4(std::net::SocketAddrV4::new(
                std::net::Ipv4Addr::new(
                    self.octets[0],
                    self.octets[1],
                    self.octets[2],
                    self.octets[3],
                ),
                self.port,
            ))),
            ADDR_FAMILY_V6 => Some(std::net::SocketAddr::V6(std::net::SocketAddrV6::new(
                std::net::Ipv6Addr::from(self.octets),
                self.port,
                0,
                0,
            ))),
            _ => None,
        }
    }
}

/// Public endpoint metadata exchanged during room join & UDP NAT hole-punching (`52` bytes on wire).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerEndpoint {
    pub peer_id: u32,
    pub platform: PlatformTag,
    pub slot: u8,
    pub local_lan_port: u16,
    pub public_addr: WireAddr,
    pub name: String,
}

impl PeerEndpoint {
    pub fn write_to(&self, w: &mut WireWriter) {
        w.write_u32(self.peer_id);
        w.write_u8(self.platform.as_u8());
        w.write_u8(self.slot);
        w.write_u16(self.local_lan_port);
        self.public_addr.write_to(w);
        let nb = truncate_utf8_bytes(self.name.trim(), MAX_RELAY_NAME_BYTES);
        w.write_u8(nb.len() as u8);
        let mut padded = [0u8; MAX_RELAY_NAME_BYTES];
        padded[..nb.len()].copy_from_slice(nb);
        w.write_bytes(&padded);
    }

    pub fn read_from(r: &mut WireReader<'_>) -> Option<Self> {
        let peer_id = r.read_u32()?;
        let platform = PlatformTag::from_u8(r.read_u8()?);
        let slot = r.read_u8()?;
        let local_lan_port = r.read_u16()?;
        let public_addr = WireAddr::read_from(r)?;
        let nlen = usize::from(r.read_u8()?).min(MAX_RELAY_NAME_BYTES);
        let raw = r.read_bytes(MAX_RELAY_NAME_BYTES)?;
        let name_str: String = String::from_utf8_lossy(&raw[..nlen]).trim().into();
        Some(Self {
            peer_id,
            platform,
            slot,
            local_lan_port,
            public_addr,
            name: if name_str.is_empty() {
                String::from("Peer")
            } else {
                name_str
            },
        })
    }
}

/// Active public room listing entry returned by `RelayMessage::PublicRooms` (`RLY_PUBLIC_ROOMS = 11`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicRoomInfo {
    pub room_code: RoomCode,
    pub name: String,
    pub host_name: String,
    pub player_count: u8,
    pub max_players: u8,
    /// Bit 0 = `public`, bit 1 = `fair_play_no_godmode`, bit 2 = `friendly_fire`.
    pub flags: u8,
}

impl PublicRoomInfo {
    pub fn write_to(&self, w: &mut WireWriter) {
        let nb = truncate_utf8_bytes(self.name.trim(), MAX_ROOM_NAME_BYTES);
        let hb = truncate_utf8_bytes(self.host_name.trim(), MAX_HOST_NAME_BYTES);
        w.write_bytes(self.room_code.as_bytes());
        w.write_u8(self.player_count);
        w.write_u8(self.max_players.clamp(2, MAX_LOBBY_PLAYERS));
        w.write_u8(self.flags);
        w.write_u8(nb.len() as u8);
        w.write_u8(hb.len() as u8);
        w.write_bytes(nb);
        w.write_bytes(hb);
    }

    pub fn read_from(r: &mut WireReader<'_>) -> Option<Self> {
        let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
        let player_count = r.read_u8()?;
        let max_players = r.read_u8()?.clamp(2, MAX_LOBBY_PLAYERS);
        let flags = r.read_u8()?;
        let nlen = usize::from(r.read_u8()?);
        let hlen = usize::from(r.read_u8()?);
        if nlen > MAX_ROOM_NAME_BYTES || hlen > MAX_HOST_NAME_BYTES {
            return None;
        }
        let name = r.read_utf8_trimmed(nlen)?;
        let host_name = r.read_utf8_trimmed(hlen)?;
        Some(Self {
            room_code,
            name: if name.is_empty() {
                String::from("Public Lobby")
            } else {
                name
            },
            host_name: if host_name.is_empty() {
                String::from("Host")
            } else {
                host_name
            },
            player_count,
            max_players,
            flags,
        })
    }
}

/// Maximum UTF-8 byte length of an optional room password / static code secret (`24` bytes).
pub const MAX_ROOM_PASSWORD_BYTES: usize = 24;
/// Optional `MYRL v1` trailing TLV tag on `RLY_CREATE_ROOM` (`15` bytes: `tag(1) + code(6) + pass_hash64(8)`).
pub const RLY_TLV_CREATE_SECRET: u8 = 0xA1;
/// Optional `MYRL v1` trailing TLV tag on `RLY_JOIN_ROOM` (`9` bytes: `tag(1) + pass_hash64(8)`).
pub const RLY_TLV_JOIN_SECRET: u8 = 0xA2;
/// Room metadata flag advertising that a lobby requires a password (`PublicRoomInfo::flags`).
pub const ROOM_FLAG_PASSWORD_PROTECTED: u8 = 1 << 6;
/// `v4.2.0` legacy `PublicRoomInfo::flags` MSB tagging a dedicated server entry for backward-compatible clients.
pub const ROOM_FLAG_DEDICATED: u8 = 1 << 7;

// Unified `v4.2.0` Master List 16-bit flags (`MasterServerEntry::flags` & `RegisterDedicated::flags`).
// Low 8 bits align 1:1 with `ROOM_FLAG_*` for effortless conversion.
pub const RLY_FLAG_PUBLIC: u16 = 1 << 0;
pub const RLY_FLAG_FAIR_PLAY_NO_GODMODE: u16 = 1 << 1;
pub const RLY_FLAG_FRIENDLY_FIRE: u16 = 1 << 2;
pub const RLY_FLAG_SYNC_WORLD: u16 = 1 << 3;
pub const RLY_FLAG_EMPTY_WORLD: u16 = 1 << 4;
pub const RLY_FLAG_WORLD_POLICY_AUTH: u16 = 1 << 5;
pub const RLY_FLAG_PASSWORD: u16 = 1 << 6;
pub const RLY_FLAG_DEDICATED: u16 = 1 << 7;
pub const RLY_FLAG_LUA: u16 = 1 << 8;

/// Maximum players supported by a `karma-server` dedicated instance (`1..=64`).
pub const MAX_DEDICATED_PLAYERS: u16 = 64;
/// Maximum total entries returned per master-list query across MTU-safe chunks.
pub const MAX_MASTER_SERVERS_LIST: usize = 64;
/// Maximum UTF-8 byte lengths for `MasterServerEntry` / `RegisterDedicated` strings.
pub const MAX_SERVER_NAME_BYTES: usize = 40;
pub const MAX_SERVER_DESC_BYTES: usize = 96;
pub const MAX_SERVER_TAGS_BYTES: usize = 48;
pub const MAX_SERVER_ADDR_BYTES: usize = 48;
pub const MAX_SERVER_VERSION_BYTES: usize = 16;

/// Unified server browser record returned by `RelayMessage::MasterServers` (`RLY_MASTER_SERVERS = 24`)
/// and [`query_master_list`], covering BOTH dedicated `karma-server` instances and public P2P lobbies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MasterServerEntry {
    /// Stable dedicated server ID (`!= 0` for dedicated servers; `0` for P2P relay rooms).
    pub server_id: u64,
    /// Optional 6-char room code (`RoomCode::ZERO` for direct-UDP dedicated servers without a code).
    pub room_code: RoomCode,
    /// Bitmask of `RLY_FLAG_*` (`PUBLIC`, `PASSWORD`, `DEDICATED`, `LUA`, `FAIR_PLAY_NO_GODMODE`, `FRIENDLY_FIRE`, ...).
    pub flags: u16,
    pub player_count: u16,
    pub max_players: u16,
    /// Region tag reported by the master relay (`REGION_*`).
    pub region_id: u8,
    /// Display title (`<= 40` UTF-8 bytes).
    pub name: String,
    /// Host display name or server operator (`<= 20` UTF-8 bytes).
    pub host_name: String,
    /// Short description (`<= 96` UTF-8 bytes).
    pub description: String,
    /// Comma-separated tags, e.g. `"freeroam,lua,rp"` (`<= 48` UTF-8 bytes).
    pub tags: String,
    /// Direct UDP endpoint (`"ip:port"` or `"host:port"`) for dedicated servers; empty for relay-only P2P rooms.
    pub server_addr: String,
    /// Server / protocol version string, e.g. `"4.2.0"` (`<= 16` UTF-8 bytes).
    pub version: String,
}

impl MasterServerEntry {
    #[inline]
    pub const fn is_dedicated(&self) -> bool {
        (self.flags & RLY_FLAG_DEDICATED) != 0
    }

    #[inline]
    pub const fn has_lua(&self) -> bool {
        (self.flags & RLY_FLAG_LUA) != 0
    }

    #[inline]
    pub const fn has_password(&self) -> bool {
        (self.flags & RLY_FLAG_PASSWORD) != 0
    }

    #[inline]
    pub const fn is_public(&self) -> bool {
        (self.flags & RLY_FLAG_PUBLIC) != 0
    }

    #[inline]
    pub const fn is_friendly_fire(&self) -> bool {
        (self.flags & RLY_FLAG_FRIENDLY_FIRE) != 0
    }

    #[inline]
    pub const fn is_fair_play(&self) -> bool {
        (self.flags & RLY_FLAG_FAIR_PLAY_NO_GODMODE) != 0
    }

    /// Exact serialized byte length of this entry inside `RLY_MASTER_SERVERS`.
    pub fn encoded_len(&self) -> usize {
        let nb = truncate_utf8_bytes(self.name.trim(), MAX_SERVER_NAME_BYTES).len();
        let hb = truncate_utf8_bytes(self.host_name.trim(), MAX_HOST_NAME_BYTES).len();
        let db = truncate_utf8_bytes(self.description.trim(), MAX_SERVER_DESC_BYTES).len();
        let tb = truncate_utf8_bytes(self.tags.trim(), MAX_SERVER_TAGS_BYTES).len();
        let ab = truncate_utf8_bytes(self.server_addr.trim(), MAX_SERVER_ADDR_BYTES).len();
        let vb = truncate_utf8_bytes(self.version.trim(), MAX_SERVER_VERSION_BYTES).len();
        27 + nb + hb + db + tb + ab + vb
    }

    /// Converts a legacy `PublicRoomInfo` reply (from pre-`v4.2.0` relays) into a `MasterServerEntry`.
    pub fn from_public_room(info: &PublicRoomInfo, region_id: u8) -> Self {
        Self {
            server_id: 0,
            room_code: info.room_code,
            flags: u16::from(info.flags) | RLY_FLAG_PUBLIC,
            player_count: u16::from(info.player_count),
            max_players: u16::from(info.max_players),
            region_id,
            name: info.name.clone(),
            host_name: info.host_name.clone(),
            description: String::new(),
            tags: String::new(),
            server_addr: String::new(),
            version: String::new(),
        }
    }

    pub fn write_to(&self, w: &mut WireWriter) {
        let nb = truncate_utf8_bytes(self.name.trim(), MAX_SERVER_NAME_BYTES);
        let hb = truncate_utf8_bytes(self.host_name.trim(), MAX_HOST_NAME_BYTES);
        let db = truncate_utf8_bytes(self.description.trim(), MAX_SERVER_DESC_BYTES);
        let tb = truncate_utf8_bytes(self.tags.trim(), MAX_SERVER_TAGS_BYTES);
        let ab = truncate_utf8_bytes(self.server_addr.trim(), MAX_SERVER_ADDR_BYTES);
        let vb = truncate_utf8_bytes(self.version.trim(), MAX_SERVER_VERSION_BYTES);
        w.write_u64(self.server_id);
        w.write_bytes(self.room_code.as_bytes());
        w.write_u16(self.flags);
        w.write_u16(self.player_count);
        w.write_u16(self.max_players.clamp(1, MAX_DEDICATED_PLAYERS));
        w.write_u8(self.region_id);
        w.write_u8(nb.len() as u8);
        w.write_u8(hb.len() as u8);
        w.write_u8(db.len() as u8);
        w.write_u8(tb.len() as u8);
        w.write_u8(ab.len() as u8);
        w.write_u8(vb.len() as u8);
        w.write_bytes(nb);
        w.write_bytes(hb);
        w.write_bytes(db);
        w.write_bytes(tb);
        w.write_bytes(ab);
        w.write_bytes(vb);
    }

    pub fn read_from(r: &mut WireReader<'_>) -> Option<Self> {
        let server_id = r.read_u64()?;
        let raw_code = r.read_fixed::<6>()?;
        let room_code = if raw_code == [0u8; 6] {
            RoomCode::ZERO
        } else {
            RoomCode::from_raw(raw_code)?
        };
        let flags = r.read_u16()?;
        let player_count = r.read_u16()?;
        let max_players = r.read_u16()?.clamp(1, MAX_DEDICATED_PLAYERS);
        let region_id = r.read_u8()?;
        let nlen = usize::from(r.read_u8()?);
        let hlen = usize::from(r.read_u8()?);
        let dlen = usize::from(r.read_u8()?);
        let tlen = usize::from(r.read_u8()?);
        let alen = usize::from(r.read_u8()?);
        let vlen = usize::from(r.read_u8()?);
        if nlen > MAX_SERVER_NAME_BYTES
            || hlen > MAX_HOST_NAME_BYTES
            || dlen > MAX_SERVER_DESC_BYTES
            || tlen > MAX_SERVER_TAGS_BYTES
            || alen > MAX_SERVER_ADDR_BYTES
            || vlen > MAX_SERVER_VERSION_BYTES
        {
            return None;
        }
        let name = r.read_utf8_trimmed(nlen)?;
        let host_name = r.read_utf8_trimmed(hlen)?;
        let description = r.read_utf8_trimmed(dlen)?;
        let tags = r.read_utf8_trimmed(tlen)?;
        let server_addr = r.read_utf8_trimmed(alen)?;
        let version = r.read_utf8_trimmed(vlen)?;
        Some(Self {
            server_id,
            room_code,
            flags,
            player_count,
            max_players,
            region_id,
            name: if name.is_empty() {
                String::from("Server")
            } else {
                name
            },
            host_name,
            description,
            tags,
            server_addr,
            version,
        })
    }
}

#[inline]
const fn splitmix64_mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Deterministically derives `(Option<RoomCode>, pass_hash64)` from an optional user room password /
/// static lobby code (`1..=24` UTF-8 bytes; empty/whitespace -> `(None, 0)`).
/// - If `secret` is already a valid 6-char `RoomCode` (e.g. `VICE-69`), uses that exact code directly
///   and derives a case-insensitive 64-bit password token.
/// - Otherwise derives a reproducible 6-char `RoomCode` from the passphrase (case-insensitive) plus
///   a separate domain-separated 64-bit `pass_hash64` (`!= 0`) so friend groups reconnect with one saved secret!
pub fn derive_static_room_code_and_hash(secret: &str) -> (Option<RoomCode>, u64) {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return (None, 0);
    }
    let clipped = truncate_utf8_bytes(trimmed, MAX_ROOM_PASSWORD_BYTES);
    let exact_code = core::str::from_utf8(clipped)
        .ok()
        .and_then(RoomCode::parse);
    let room_code = match exact_code {
        Some(code) => code,
        None => {
            let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ 0x524F_4F4D_434F_4445;
            for &b in clipped {
                h ^= u64::from(b.to_ascii_lowercase());
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
            let mut state = splitmix64_mix(h);
            let mut raw = [0u8; 6];
            let mut i = 0;
            while i < 6 {
                let idx = (state & 31) as usize;
                raw[i] = crate::wire::ROOM_CODE_ALPHABET[idx];
                state = splitmix64_mix(state.wrapping_add(0x9e37_79b9_7f4a_7c15));
                i += 1;
            }
            RoomCode(raw)
        }
    };
    let mut ph: u64 = 0x8422_2325_cbf2_9ce4 ^ 0x5041_5353_4841_5348;
    if let Some(code) = exact_code {
        for &b in code.as_bytes() {
            ph ^= u64::from(b);
            ph = ph.wrapping_mul(0x0000_0100_0000_01b3);
        }
    } else {
        for &b in clipped {
            ph ^= u64::from(b);
            ph = ph.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let mut pass_hash = splitmix64_mix(ph ^ 0xA5A5_5A5A_1357_2468);
    if pass_hash == 0 {
        pass_hash = 1;
    }
    (Some(room_code), pass_hash)
}

/// Error codes returned in `RelayMessage::RoomError`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoomErrorCode {
    RoomNotFound = 1,
    RoomFull = 2,
    ServerFull = 3,
    InvalidPacket = 4,
    RateLimited = 5,
    NotInRoom = 6,
    Kicked = 7,
    Banned = 8,
    DuplicatePeer = 9,
    Unauthorized = 10,
}

impl RoomErrorCode {
    #[inline]
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::RoomNotFound),
            2 => Some(Self::RoomFull),
            3 => Some(Self::ServerFull),
            4 => Some(Self::InvalidPacket),
            5 => Some(Self::RateLimited),
            6 => Some(Self::NotInRoom),
            7 => Some(Self::Kicked),
            8 => Some(Self::Banned),
            9 => Some(Self::DuplicatePeer),
            10 => Some(Self::Unauthorized),
            _ => None,
        }
    }
}

/// All `MYRL` v1 control & transparent relay messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelayMessage {
    CreateRoom {
        peer_id: u32,
        host_name: String,
        platform: PlatformTag,
        local_lan_port: u16,
    },
    /// `v4.1.4` additive `RLY_CREATE_ROOM` carrying optional static `preferred_code` & `pass_hash64`
    /// in a 100% `MYRL v1` backward-compatible trailing TLV (`0xA1`, ignored cleanly by older relays).
    CreateRoomWithSecret {
        peer_id: u32,
        host_name: String,
        platform: PlatformTag,
        local_lan_port: u16,
        preferred_code: RoomCode,
        pass_hash64: u64,
    },
    RoomCreated {
        room_code: RoomCode,
        assigned_slot: u8,
        public_addr: WireAddr,
    },
    JoinRoom {
        room_code: RoomCode,
        peer_id: u32,
        name: String,
        platform: PlatformTag,
        local_lan_port: u16,
    },
    /// `v4.1.4` additive `RLY_JOIN_ROOM` carrying optional `pass_hash64` in a 100% `MYRL v1`
    /// backward-compatible trailing TLV (`0xA2`, ignored cleanly by older relays).
    JoinRoomWithSecret {
        room_code: RoomCode,
        peer_id: u32,
        name: String,
        platform: PlatformTag,
        local_lan_port: u16,
        pass_hash64: u64,
    },
    RoomJoined {
        room_code: RoomCode,
        assigned_slot: u8,
        host_peer_id: u32,
        public_addr: WireAddr,
        peers: Vec<PeerEndpoint>,
    },
    PeerIntro {
        room_code: RoomCode,
        peer: PeerEndpoint,
    },
    RelayForward {
        room_code: RoomCode,
        sender_peer_id: u32,
        /// `0` broadcasts to every other peer in the room; non-zero unicasts to `target_peer_id`.
        target_peer_id: u32,
        payload: Vec<u8>,
    },
    Heartbeat {
        room_code: RoomCode,
        peer_id: u32,
        tx_stamp_ms: u32,
    },
    LeaveRoom {
        room_code: RoomCode,
        peer_id: u32,
    },
    RoomError {
        code: RoomErrorCode,
        msg: String,
    },
    ListPublicRooms,
    PublicRooms {
        rooms: Vec<PublicRoomInfo>,
    },
    SetRoomMeta {
        room_code: RoomCode,
        peer_id: u32,
        flags: u8,
        max_players: u8,
        name: String,
    },
    KickPeer {
        room_code: RoomCode,
        host_peer_id: u32,
        target_peer_id: u32,
        ban: bool,
    },
    Ping {
        nonce: u32,
        client_ms: u64,
    },
    Pong {
        nonce: u32,
        client_ms: u64,
    },
    PeerRemoved {
        room_code: RoomCode,
        peer_id: u32,
        banned: bool,
    },
    StunProbe {
        nonce: u32,
        client_ms: u64,
        probe_flags: u8,
    },
    StunReflect {
        nonce: u32,
        client_ms: u64,
        region_id: u8,
        load_pct: u8,
        active_rooms: u16,
        alt_stun_port: u16,
        observed_addr: WireAddr,
    },
    PunchSync {
        room_code: RoomCode,
        nat_type: u8,
        punch_epoch: u8,
        sender_peer_id: u32,
        target_peer_id: u32,
        local_lan_addr: WireAddr,
        tx_stamp_ms: u32,
    },
    /// `v4.1.5` additive relay broadcast emitted whenever room host authority migrates to a new peer.
    HostMigrated {
        room_code: RoomCode,
        new_host_peer_id: u32,
        prev_host_peer_id: u32,
    },
    /// `v4.2.0` additive dedicated server heartbeat / master-list registration.
    RegisterDedicated {
        server_id: u64,
        flags: u16,
        player_count: u16,
        max_players: u16,
        game_port: u16,
        room_code: RoomCode,
        name: String,
        host_name: String,
        description: String,
        tags: String,
        public_addr: String,
        version: String,
    },
    /// `v4.2.0` additive dedicated server graceful shutdown removal.
    UnregisterDedicated {
        server_id: u64,
    },
    /// `v4.2.0` additive unified master-list query (dedicated servers + public P2P lobbies).
    ListMasterServers {
        nonce: u32,
    },
    /// `v4.2.0` additive unified master-list reply chunk (`chunk_idx < chunk_total`).
    MasterServers {
        nonce: u32,
        chunk_idx: u8,
        chunk_total: u8,
        entries: Vec<MasterServerEntry>,
    },
}

impl RelayMessage {
    /// Zero-copy, zero-allocation header validator for `RLY_RELAY_FORWARD` (`kind == 6`) datagrams.
    ///
    /// Returns `Some((room_code, sender_peer_id, target_peer_id, total_frame_len))` when `buf`
    /// contains a valid `MYRL` v1 `RelayForward` frame so `karma-relay` can validate the sender
    /// and forward `&buf[..total_frame_len]` directly with zero heap allocations and zero copies.
    pub fn peek_relay_forward(buf: &[u8]) -> Option<(RoomCode, u32, u32, usize)> {
        if buf.len() < 25
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != RELAY_MAGIC
            || buf[4] != RELAY_PROTO_VER
            || buf[5] != RLY_RELAY_FORWARD
        {
            return None;
        }
        let plen = usize::from(u16::from_le_bytes([buf[6], buf[7]]));
        let total_len = 8 + plen;
        if plen < 17 || total_len > buf.len() || total_len > MAX_UDP_PAYLOAD {
            return None;
        }
        let inner_len = plen - 16;
        if inner_len == 0 || inner_len > MAX_RELAY_INNER_PAYLOAD {
            return None;
        }
        let raw_code = [buf[8], buf[9], buf[10], buf[11], buf[12], buf[13]];
        let room_code = RoomCode::from_raw(raw_code)?;
        let sender_peer_id = u32::from_le_bytes([buf[16], buf[17], buf[18], buf[19]]);
        let target_peer_id = u32::from_le_bytes([buf[20], buf[21], buf[22], buf[23]]);
        Some((room_code, sender_peer_id, target_peer_id, total_len))
    }

    /// Encodes a `MYRL` v1 packet into an MTU-safe (`<= 1200` byte) little-endian buffer.
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(96);
        w.write_bytes(&RELAY_MAGIC);
        w.write_u8(RELAY_PROTO_VER);
        w.write_u8(0); // [5] msg_kind
        w.write_u16(0); // [6..8] payload_len

        match self {
            Self::CreateRoom {
                peer_id,
                host_name,
                platform,
                local_lan_port,
            } => {
                w.patch_u8(5, RLY_CREATE_ROOM);
                let nb = truncate_utf8_bytes(host_name.trim(), MAX_RELAY_NAME_BYTES);
                w.write_u32(*peer_id);
                w.write_u8(platform.as_u8());
                w.write_u8(nb.len() as u8);
                w.write_u16(*local_lan_port);
                w.write_bytes(nb);
            }
            Self::CreateRoomWithSecret {
                peer_id,
                host_name,
                platform,
                local_lan_port,
                preferred_code,
                pass_hash64,
            } => {
                w.patch_u8(5, RLY_CREATE_ROOM);
                let nb = truncate_utf8_bytes(host_name.trim(), MAX_RELAY_NAME_BYTES);
                w.write_u32(*peer_id);
                w.write_u8(platform.as_u8());
                w.write_u8(nb.len() as u8);
                w.write_u16(*local_lan_port);
                w.write_bytes(nb);
                if !preferred_code.is_zero() || *pass_hash64 != 0 {
                    w.write_u8(RLY_TLV_CREATE_SECRET);
                    w.write_bytes(preferred_code.as_bytes());
                    w.write_u64(*pass_hash64);
                }
            }
            Self::RoomCreated {
                room_code,
                assigned_slot,
                public_addr,
            } => {
                w.patch_u8(5, RLY_ROOM_CREATED);
                w.write_bytes(room_code.as_bytes());
                w.write_u8(*assigned_slot);
                w.write_u8(0);
                public_addr.write_to(&mut w);
            }
            Self::JoinRoom {
                room_code,
                peer_id,
                name,
                platform,
                local_lan_port,
            } => {
                w.patch_u8(5, RLY_JOIN_ROOM);
                let nb = truncate_utf8_bytes(name.trim(), MAX_RELAY_NAME_BYTES);
                w.write_bytes(room_code.as_bytes());
                w.write_u8(platform.as_u8());
                w.write_u8(nb.len() as u8);
                w.write_u32(*peer_id);
                w.write_u16(*local_lan_port);
                w.write_u16(0);
                w.write_bytes(nb);
            }
            Self::JoinRoomWithSecret {
                room_code,
                peer_id,
                name,
                platform,
                local_lan_port,
                pass_hash64,
            } => {
                w.patch_u8(5, RLY_JOIN_ROOM);
                let nb = truncate_utf8_bytes(name.trim(), MAX_RELAY_NAME_BYTES);
                w.write_bytes(room_code.as_bytes());
                w.write_u8(platform.as_u8());
                w.write_u8(nb.len() as u8);
                w.write_u32(*peer_id);
                w.write_u16(*local_lan_port);
                w.write_u16(0);
                w.write_bytes(nb);
                if *pass_hash64 != 0 {
                    w.write_u8(RLY_TLV_JOIN_SECRET);
                    w.write_u64(*pass_hash64);
                }
            }
            Self::RoomJoined {
                room_code,
                assigned_slot,
                host_peer_id,
                public_addr,
                peers,
            } => {
                w.patch_u8(5, RLY_ROOM_JOINED);
                let count = peers.len().min(usize::from(MAX_LOBBY_PLAYERS));
                w.write_bytes(room_code.as_bytes());
                w.write_u8(*assigned_slot);
                w.write_u8(count as u8);
                w.write_u32(*host_peer_id);
                public_addr.write_to(&mut w);
                for peer in &peers[..count] {
                    peer.write_to(&mut w);
                }
            }
            Self::PeerIntro { room_code, peer } => {
                w.patch_u8(5, RLY_PEER_INTRO);
                w.write_bytes(room_code.as_bytes());
                w.write_u16(0);
                peer.write_to(&mut w);
            }
            Self::RelayForward {
                room_code,
                sender_peer_id,
                target_peer_id,
                payload,
            } => {
                w.patch_u8(5, RLY_RELAY_FORWARD);
                let take = payload.len().min(MAX_RELAY_INNER_PAYLOAD);
                w.write_bytes(room_code.as_bytes());
                w.write_u16(0);
                w.write_u32(*sender_peer_id);
                w.write_u32(*target_peer_id);
                w.write_bytes(&payload[..take]);
            }
            Self::Heartbeat {
                room_code,
                peer_id,
                tx_stamp_ms,
            } => {
                w.patch_u8(5, RLY_HEARTBEAT);
                w.write_bytes(room_code.as_bytes());
                w.write_u16(0);
                w.write_u32(*peer_id);
                w.write_u32(*tx_stamp_ms);
            }
            Self::LeaveRoom { room_code, peer_id } => {
                w.patch_u8(5, RLY_LEAVE_ROOM);
                w.write_bytes(room_code.as_bytes());
                w.write_u16(0);
                w.write_u32(*peer_id);
            }
            Self::RoomError { code, msg } => {
                w.patch_u8(5, RLY_ROOM_ERROR);
                let mb = truncate_utf8_bytes(msg.trim(), MAX_RELAY_ERROR_MSG_BYTES);
                w.write_u8(*code as u8);
                w.write_u8(mb.len() as u8);
                w.write_bytes(mb);
            }
            Self::ListPublicRooms => {
                w.patch_u8(5, RLY_LIST_PUBLIC_ROOMS);
            }
            Self::PublicRooms { rooms } => {
                w.patch_u8(5, RLY_PUBLIC_ROOMS);
                let count_idx = w.len();
                w.write_u8(0);
                let mut written = 0u8;
                for room in rooms.iter().take(MAX_PUBLIC_ROOMS_LIST) {
                    let nb_len = truncate_utf8_bytes(room.name.trim(), MAX_ROOM_NAME_BYTES).len();
                    let hb_len =
                        truncate_utf8_bytes(room.host_name.trim(), MAX_HOST_NAME_BYTES).len();
                    let entry_len = 11 + nb_len + hb_len;
                    if w.len() + entry_len > MAX_UDP_PAYLOAD {
                        break;
                    }
                    room.write_to(&mut w);
                    written += 1;
                }
                w.patch_u8(count_idx, written);
            }
            Self::SetRoomMeta {
                room_code,
                peer_id,
                flags,
                max_players,
                name,
            } => {
                w.patch_u8(5, RLY_SET_ROOM_META);
                let nb = truncate_utf8_bytes(name.trim(), MAX_ROOM_NAME_BYTES);
                w.write_bytes(room_code.as_bytes());
                w.write_u8(*flags);
                w.write_u8((*max_players).clamp(2, MAX_LOBBY_PLAYERS));
                w.write_u32(*peer_id);
                w.write_u8(nb.len() as u8);
                w.write_bytes(nb);
            }
            Self::KickPeer {
                room_code,
                host_peer_id,
                target_peer_id,
                ban,
            } => {
                w.patch_u8(5, RLY_KICK_PEER);
                w.write_bytes(room_code.as_bytes());
                w.write_u8(u8::from(*ban));
                w.write_u8(0);
                w.write_u32(*host_peer_id);
                w.write_u32(*target_peer_id);
            }
            Self::Ping { nonce, client_ms } => {
                w.patch_u8(5, RLY_PING);
                w.write_u32(*nonce);
                w.write_u64(*client_ms);
            }
            Self::Pong { nonce, client_ms } => {
                w.patch_u8(5, RLY_PONG);
                w.write_u32(*nonce);
                w.write_u64(*client_ms);
            }
            Self::PeerRemoved {
                room_code,
                peer_id,
                banned,
            } => {
                w.patch_u8(5, RLY_PEER_REMOVED);
                w.write_bytes(room_code.as_bytes());
                w.write_u8(u8::from(*banned));
                w.write_u8(0);
                w.write_u32(*peer_id);
            }
            Self::StunProbe {
                nonce,
                client_ms,
                probe_flags,
            } => {
                w.patch_u8(5, RLY_STUN_PROBE);
                w.write_u32(*nonce);
                w.write_u64(*client_ms);
                w.write_u8(*probe_flags);
                w.write_bytes(&[0u8; 3]);
            }
            Self::StunReflect {
                nonce,
                client_ms,
                region_id,
                load_pct,
                active_rooms,
                alt_stun_port,
                observed_addr,
            } => {
                w.patch_u8(5, RLY_STUN_REFLECT);
                w.write_u32(*nonce);
                w.write_u64(*client_ms);
                w.write_u8(*region_id);
                w.write_u8((*load_pct).min(100));
                w.write_u16(*active_rooms);
                w.write_u16(*alt_stun_port);
                w.write_u16(0);
                observed_addr.write_to(&mut w);
            }
            Self::PunchSync {
                room_code,
                nat_type,
                punch_epoch,
                sender_peer_id,
                target_peer_id,
                local_lan_addr,
                tx_stamp_ms,
            } => {
                w.patch_u8(5, RLY_PUNCH_SYNC);
                w.write_bytes(room_code.as_bytes());
                w.write_u8(*nat_type);
                w.write_u8(*punch_epoch);
                w.write_u32(*sender_peer_id);
                w.write_u32(*target_peer_id);
                local_lan_addr.write_to(&mut w);
                w.write_u32(*tx_stamp_ms);
            }
            Self::HostMigrated {
                room_code,
                new_host_peer_id,
                prev_host_peer_id,
            } => {
                w.patch_u8(5, RLY_HOST_MIGRATED);
                w.write_bytes(room_code.as_bytes());
                w.write_u16(0);
                w.write_u32(*new_host_peer_id);
                w.write_u32(*prev_host_peer_id);
            }
            Self::RegisterDedicated {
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
                w.patch_u8(5, RLY_REGISTER_DEDICATED);
                let nb = truncate_utf8_bytes(name.trim(), MAX_SERVER_NAME_BYTES);
                let hb = truncate_utf8_bytes(host_name.trim(), MAX_HOST_NAME_BYTES);
                let db = truncate_utf8_bytes(description.trim(), MAX_SERVER_DESC_BYTES);
                let tb = truncate_utf8_bytes(tags.trim(), MAX_SERVER_TAGS_BYTES);
                let ab = truncate_utf8_bytes(public_addr.trim(), MAX_SERVER_ADDR_BYTES);
                let vb = truncate_utf8_bytes(version.trim(), MAX_SERVER_VERSION_BYTES);
                w.write_u64(*server_id);
                w.write_u16(*flags | RLY_FLAG_DEDICATED);
                w.write_u16(*player_count);
                w.write_u16((*max_players).clamp(1, MAX_DEDICATED_PLAYERS));
                w.write_u16(*game_port);
                w.write_bytes(room_code.as_bytes());
                w.write_u8(nb.len() as u8);
                w.write_u8(hb.len() as u8);
                w.write_u8(db.len() as u8);
                w.write_u8(tb.len() as u8);
                w.write_u8(ab.len() as u8);
                w.write_u8(vb.len() as u8);
                w.write_bytes(nb);
                w.write_bytes(hb);
                w.write_bytes(db);
                w.write_bytes(tb);
                w.write_bytes(ab);
                w.write_bytes(vb);
            }
            Self::UnregisterDedicated { server_id } => {
                w.patch_u8(5, RLY_UNREGISTER_DEDICATED);
                w.write_u64(*server_id);
            }
            Self::ListMasterServers { nonce } => {
                w.patch_u8(5, RLY_LIST_MASTER_SERVERS);
                w.write_u32(*nonce);
            }
            Self::MasterServers {
                nonce,
                chunk_idx,
                chunk_total,
                entries,
            } => {
                w.patch_u8(5, RLY_MASTER_SERVERS);
                w.write_u32(*nonce);
                w.write_u8(*chunk_idx);
                w.write_u8((*chunk_total).max(1));
                let count_idx = w.len();
                w.write_u8(0);
                let mut written = 0u8;
                for entry in entries.iter().take(MAX_MASTER_SERVERS_LIST) {
                    if w.len() + entry.encoded_len() > MAX_UDP_PAYLOAD {
                        break;
                    }
                    entry.write_to(&mut w);
                    written += 1;
                }
                w.patch_u8(count_idx, written);
            }
        }
        let plen = (w.len().saturating_sub(8)) as u16;
        w.patch_u16(6, plen);
        w.into_vec()
    }

    /// Decodes a `MYRL` v1 packet, rejecting malformed headers, invalid room codes, or oversized frames.
    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 8
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != RELAY_MAGIC
            || buf[4] != RELAY_PROTO_VER
        {
            return None;
        }
        let kind = buf[5];
        let plen = usize::from(u16::from_le_bytes([buf[6], buf[7]]));
        if buf.len() < 8 + plen {
            return None;
        }
        let mut r = WireReader::new(&buf[8..8 + plen]);
        match kind {
            RLY_CREATE_ROOM => {
                let peer_id = r.read_u32()?;
                let platform = PlatformTag::from_u8(r.read_u8()?);
                let nlen = usize::from(r.read_u8()?);
                let local_lan_port = r.read_u16()?;
                if nlen > MAX_RELAY_NAME_BYTES {
                    return None;
                }
                let raw_name = r.read_utf8_trimmed(nlen)?;
                let host_name = if raw_name.is_empty() {
                    String::from("Host")
                } else {
                    raw_name
                };
                if r.remaining() >= 15 && r.read_u8()? == RLY_TLV_CREATE_SECRET {
                    let raw_code = r.read_fixed::<6>()?;
                    let preferred_code = if raw_code == [0u8; 6] {
                        RoomCode::ZERO
                    } else {
                        RoomCode::from_raw(raw_code)?
                    };
                    let pass_hash64 = r.read_u64()?;
                    if !preferred_code.is_zero() || pass_hash64 != 0 {
                        return Some(Self::CreateRoomWithSecret {
                            peer_id,
                            host_name,
                            platform,
                            local_lan_port,
                            preferred_code,
                            pass_hash64,
                        });
                    }
                }
                Some(Self::CreateRoom {
                    peer_id,
                    host_name,
                    platform,
                    local_lan_port,
                })
            }
            RLY_ROOM_CREATED => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let assigned_slot = r.read_u8()?;
                let _res = r.read_u8()?;
                let public_addr = WireAddr::read_from(&mut r)?;
                Some(Self::RoomCreated {
                    room_code,
                    assigned_slot,
                    public_addr,
                })
            }
            RLY_JOIN_ROOM => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let platform = PlatformTag::from_u8(r.read_u8()?);
                let nlen = usize::from(r.read_u8()?);
                let peer_id = r.read_u32()?;
                let local_lan_port = r.read_u16()?;
                let _res = r.read_u16()?;
                if nlen > MAX_RELAY_NAME_BYTES {
                    return None;
                }
                let raw_name = r.read_utf8_trimmed(nlen)?;
                let name = if raw_name.is_empty() {
                    String::from("Peer")
                } else {
                    raw_name
                };
                if r.remaining() >= 9 && r.read_u8()? == RLY_TLV_JOIN_SECRET {
                    let pass_hash64 = r.read_u64()?;
                    if pass_hash64 != 0 {
                        return Some(Self::JoinRoomWithSecret {
                            room_code,
                            peer_id,
                            name,
                            platform,
                            local_lan_port,
                            pass_hash64,
                        });
                    }
                }
                Some(Self::JoinRoom {
                    room_code,
                    peer_id,
                    name,
                    platform,
                    local_lan_port,
                })
            }
            RLY_ROOM_JOINED => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let assigned_slot = r.read_u8()?;
                let peer_count = usize::from(r.read_u8()?);
                if peer_count > usize::from(MAX_LOBBY_PLAYERS) {
                    return None;
                }
                let host_peer_id = r.read_u32()?;
                let public_addr = WireAddr::read_from(&mut r)?;
                let mut peers = Vec::with_capacity(peer_count);
                for _ in 0..peer_count {
                    peers.push(PeerEndpoint::read_from(&mut r)?);
                }
                Some(Self::RoomJoined {
                    room_code,
                    assigned_slot,
                    host_peer_id,
                    public_addr,
                    peers,
                })
            }
            RLY_PEER_INTRO => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let _res = r.read_u16()?;
                let peer = PeerEndpoint::read_from(&mut r)?;
                Some(Self::PeerIntro { room_code, peer })
            }
            RLY_RELAY_FORWARD => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let _res = r.read_u16()?;
                let sender_peer_id = r.read_u32()?;
                let target_peer_id = r.read_u32()?;
                let rem = r.remaining();
                if rem == 0 || rem > MAX_RELAY_INNER_PAYLOAD {
                    return None;
                }
                let payload = r.read_bytes(rem)?.to_vec();
                Some(Self::RelayForward {
                    room_code,
                    sender_peer_id,
                    target_peer_id,
                    payload,
                })
            }
            RLY_HEARTBEAT => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let _res = r.read_u16()?;
                let peer_id = r.read_u32()?;
                let tx_stamp_ms = r.read_u32()?;
                Some(Self::Heartbeat {
                    room_code,
                    peer_id,
                    tx_stamp_ms,
                })
            }
            RLY_LEAVE_ROOM => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let _res = r.read_u16()?;
                let peer_id = r.read_u32()?;
                Some(Self::LeaveRoom { room_code, peer_id })
            }
            RLY_ROOM_ERROR => {
                let code = RoomErrorCode::from_u8(r.read_u8()?)?;
                let mlen = usize::from(r.read_u8()?);
                if mlen > MAX_RELAY_ERROR_MSG_BYTES {
                    return None;
                }
                let msg = r.read_utf8_trimmed(mlen)?;
                Some(Self::RoomError { code, msg })
            }
            RLY_LIST_PUBLIC_ROOMS => Some(Self::ListPublicRooms),
            RLY_PUBLIC_ROOMS => {
                let count = usize::from(r.read_u8()?);
                if count > MAX_PUBLIC_ROOMS_LIST {
                    return None;
                }
                let mut rooms = Vec::with_capacity(count);
                for _ in 0..count {
                    rooms.push(PublicRoomInfo::read_from(&mut r)?);
                }
                Some(Self::PublicRooms { rooms })
            }
            RLY_SET_ROOM_META => {
                // Allow `RoomCode::ZERO` (`[0; 6]`) so Direct P2P / LAN / VPN hosts can broadcast
                // authoritative custom lobby names & flags via `RLY_SET_ROOM_META` without a relay room code!
                let raw_code = r.read_fixed::<6>()?;
                let room_code = if raw_code == [0u8; 6] {
                    RoomCode::ZERO
                } else {
                    RoomCode::from_raw(raw_code)?
                };
                let flags = r.read_u8()?;
                let max_players = r.read_u8()?.clamp(2, MAX_LOBBY_PLAYERS);
                let peer_id = r.read_u32()?;
                let nlen = usize::from(r.read_u8()?);
                if nlen > MAX_ROOM_NAME_BYTES {
                    return None;
                }
                let name = r.read_utf8_trimmed(nlen)?;
                Some(Self::SetRoomMeta {
                    room_code,
                    peer_id,
                    flags,
                    max_players,
                    name,
                })
            }
            RLY_KICK_PEER => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let ban = r.read_u8()? != 0;
                let _pad = r.read_u8()?;
                let host_peer_id = r.read_u32()?;
                let target_peer_id = r.read_u32()?;
                Some(Self::KickPeer {
                    room_code,
                    host_peer_id,
                    target_peer_id,
                    ban,
                })
            }
            RLY_PING => {
                let nonce = r.read_u32()?;
                let client_ms = r.read_u64()?;
                Some(Self::Ping { nonce, client_ms })
            }
            RLY_PONG => {
                let nonce = r.read_u32()?;
                let client_ms = r.read_u64()?;
                Some(Self::Pong { nonce, client_ms })
            }
            RLY_PEER_REMOVED => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let banned = r.read_u8()? != 0;
                let _pad = r.read_u8()?;
                let peer_id = r.read_u32()?;
                Some(Self::PeerRemoved {
                    room_code,
                    peer_id,
                    banned,
                })
            }
            RLY_STUN_PROBE => {
                let nonce = r.read_u32()?;
                let client_ms = r.read_u64()?;
                let probe_flags = r.read_u8()?;
                let _res = r.read_fixed::<3>()?;
                Some(Self::StunProbe {
                    nonce,
                    client_ms,
                    probe_flags,
                })
            }
            RLY_STUN_REFLECT => {
                let nonce = r.read_u32()?;
                let client_ms = r.read_u64()?;
                let region_id = r.read_u8()?;
                let load_pct = r.read_u8()?.min(100);
                let active_rooms = r.read_u16()?;
                let alt_stun_port = r.read_u16()?;
                let _res = r.read_u16()?;
                let observed_addr = WireAddr::read_from(&mut r)?;
                Some(Self::StunReflect {
                    nonce,
                    client_ms,
                    region_id,
                    load_pct,
                    active_rooms,
                    alt_stun_port,
                    observed_addr,
                })
            }
            RLY_PUNCH_SYNC => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let raw_nat = r.read_u8()?;
                let nat_type = if raw_nat <= NAT_SYMMETRIC {
                    raw_nat
                } else {
                    NAT_UNKNOWN
                };
                let punch_epoch = r.read_u8()?;
                let sender_peer_id = r.read_u32()?;
                let target_peer_id = r.read_u32()?;
                let local_lan_addr = WireAddr::read_from(&mut r)?;
                let tx_stamp_ms = r.read_u32()?;
                Some(Self::PunchSync {
                    room_code,
                    nat_type,
                    punch_epoch,
                    sender_peer_id,
                    target_peer_id,
                    local_lan_addr,
                    tx_stamp_ms,
                })
            }
            RLY_HOST_MIGRATED => {
                let room_code = RoomCode::from_raw(r.read_fixed::<6>()?)?;
                let _pad = r.read_u16()?;
                let new_host_peer_id = r.read_u32()?;
                let prev_host_peer_id = r.read_u32()?;
                if new_host_peer_id == 0 {
                    return None;
                }
                Some(Self::HostMigrated {
                    room_code,
                    new_host_peer_id,
                    prev_host_peer_id,
                })
            }
            RLY_REGISTER_DEDICATED => {
                let server_id = r.read_u64()?;
                if server_id == 0 {
                    return None;
                }
                let flags = r.read_u16()? | RLY_FLAG_DEDICATED;
                let player_count = r.read_u16()?;
                let max_players = r.read_u16()?.clamp(1, MAX_DEDICATED_PLAYERS);
                let game_port = r.read_u16()?;
                let raw_code = r.read_fixed::<6>()?;
                let room_code = if raw_code == [0u8; 6] {
                    RoomCode::ZERO
                } else {
                    RoomCode::from_raw(raw_code)?
                };
                let nlen = usize::from(r.read_u8()?);
                let hlen = usize::from(r.read_u8()?);
                let dlen = usize::from(r.read_u8()?);
                let tlen = usize::from(r.read_u8()?);
                let alen = usize::from(r.read_u8()?);
                let vlen = usize::from(r.read_u8()?);
                if nlen > MAX_SERVER_NAME_BYTES
                    || hlen > MAX_HOST_NAME_BYTES
                    || dlen > MAX_SERVER_DESC_BYTES
                    || tlen > MAX_SERVER_TAGS_BYTES
                    || alen > MAX_SERVER_ADDR_BYTES
                    || vlen > MAX_SERVER_VERSION_BYTES
                {
                    return None;
                }
                let name = r.read_utf8_trimmed(nlen)?;
                let host_name = r.read_utf8_trimmed(hlen)?;
                let description = r.read_utf8_trimmed(dlen)?;
                let tags = r.read_utf8_trimmed(tlen)?;
                let public_addr = r.read_utf8_trimmed(alen)?;
                let version = r.read_utf8_trimmed(vlen)?;
                Some(Self::RegisterDedicated {
                    server_id,
                    flags,
                    player_count: player_count.min(max_players),
                    max_players,
                    game_port,
                    room_code,
                    name: if name.is_empty() {
                        String::from("Dedicated Server")
                    } else {
                        name
                    },
                    host_name,
                    description,
                    tags,
                    public_addr,
                    version,
                })
            }
            RLY_UNREGISTER_DEDICATED => {
                let server_id = r.read_u64()?;
                if server_id == 0 {
                    return None;
                }
                Some(Self::UnregisterDedicated { server_id })
            }
            RLY_LIST_MASTER_SERVERS => {
                let nonce = r.read_u32()?;
                Some(Self::ListMasterServers { nonce })
            }
            RLY_MASTER_SERVERS => {
                let nonce = r.read_u32()?;
                let chunk_idx = r.read_u8()?;
                let chunk_total = r.read_u8()?;
                let count = usize::from(r.read_u8()?);
                if chunk_total == 0
                    || chunk_idx >= chunk_total
                    || count > MAX_MASTER_SERVERS_LIST
                {
                    return None;
                }
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    entries.push(MasterServerEntry::read_from(&mut r)?);
                }
                Some(Self::MasterServers {
                    nonce,
                    chunk_idx,
                    chunk_total,
                    entries,
                })
            }
            _ => None,
        }
    }
}

/// `v4.2.0` Dedicated-server auth magic (`MYSA` v1) exchanged directly with `karma-server`
/// to supply persistent `player_uid` and optional `pass_hash64` without altering `MYCP` or `MYRL` enums.
pub const DEDICATED_AUTH_MAGIC: [u8; 4] = *b"MYSA";
pub const DEDICATED_AUTH_VER: u8 = 1;
pub const DEDICATED_AUTH_REQ: u8 = 1;
pub const DEDICATED_AUTH_REPLY: u8 = 2;
pub const MAX_PLAYER_UID_BYTES: usize = 64;

/// Client -> `karma-server` authentication & identity handshake (`<= 128` B).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DedicatedAuthRequest {
    pub peer_id: u32,
    pub pass_hash64: u64,
    pub platform: PlatformTag,
    pub player_uid: String,
    pub display_name: String,
}

impl DedicatedAuthRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(96);
        let ub = truncate_utf8_bytes(self.player_uid.trim(), MAX_PLAYER_UID_BYTES);
        let nb = truncate_utf8_bytes(self.display_name.trim(), MAX_RELAY_NAME_BYTES);
        w.write_bytes(&DEDICATED_AUTH_MAGIC);
        w.write_u8(DEDICATED_AUTH_VER);
        w.write_u8(DEDICATED_AUTH_REQ);
        w.write_u8(self.platform.as_u8());
        w.write_u8(0);
        w.write_u32(self.peer_id);
        w.write_u64(self.pass_hash64);
        w.write_u8(ub.len() as u8);
        w.write_u8(nb.len() as u8);
        w.write_bytes(ub);
        w.write_bytes(nb);
        w.into_vec()
    }

    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 22
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != DEDICATED_AUTH_MAGIC
            || buf[4] != DEDICATED_AUTH_VER
            || buf[5] != DEDICATED_AUTH_REQ
        {
            return None;
        }
        let mut r = WireReader::new(&buf[6..]);
        let platform = PlatformTag::from_u8(r.read_u8()?);
        let _pad = r.read_u8()?;
        let peer_id = r.read_u32()?;
        let pass_hash64 = r.read_u64()?;
        let ulen = usize::from(r.read_u8()?);
        let nlen = usize::from(r.read_u8()?);
        if ulen > MAX_PLAYER_UID_BYTES || nlen > MAX_RELAY_NAME_BYTES {
            return None;
        }
        let player_uid = r.read_utf8_trimmed(ulen)?;
        let display_name = r.read_utf8_trimmed(nlen)?;
        Some(Self {
            peer_id,
            pass_hash64,
            platform,
            player_uid,
            display_name,
        })
    }
}

/// `v4.2.9` Optional trailing policy flags byte on `DedicatedAuthReply` (100% back-compat with
/// `v4.2.8` decoders that stop after `message`; defaults to `0` = trainer allowed, no account login).
pub const SERVER_FLAG_DISALLOW_TRAINER: u8 = 1 << 0;
pub const SERVER_FLAG_ADMIN_TRAINER: u8 = 1 << 1;
pub const SERVER_FLAG_REQUIRE_ACCOUNT_AUTH: u8 = 1 << 2;

/// `karma-server` -> Client authentication result (`<= 120` B).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DedicatedAuthReply {
    pub accepted: bool,
    pub assigned_peer_id: u32,
    pub max_players: u16,
    pub message: String,
}

impl DedicatedAuthReply {
    pub fn encode(&self) -> Vec<u8> {
        self.encode_with_flags(0)
    }

    /// `v4.2.9`: Encodes `DedicatedAuthReply` with an optional trailing `server_flags` byte
    /// (`SERVER_FLAG_*`) when non-zero; emits identical `v4.2.8` bytes when `server_flags == 0`.
    pub fn encode_with_flags(&self, server_flags: u8) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(64);
        let mb = truncate_utf8_bytes(self.message.trim(), MAX_RELAY_ERROR_MSG_BYTES);
        w.write_bytes(&DEDICATED_AUTH_MAGIC);
        w.write_u8(DEDICATED_AUTH_VER);
        w.write_u8(DEDICATED_AUTH_REPLY);
        w.write_u8(u8::from(self.accepted));
        w.write_u8(mb.len() as u8);
        w.write_u32(self.assigned_peer_id);
        w.write_u16(self.max_players);
        w.write_bytes(mb);
        if server_flags != 0 {
            w.write_u8(server_flags);
        }
        w.into_vec()
    }

    /// `v4.2.9`: Extracts optional trailing `server_flags` (`SERVER_FLAG_*`) from a raw
    /// `DedicatedAuthReply` datagram (`0` on legacy `v4.2.8` packets).
    #[inline]
    pub fn peek_server_flags(buf: &[u8]) -> u8 {
        if buf.len() >= 15
            && buf[0..4] == DEDICATED_AUTH_MAGIC
            && buf[4] == DEDICATED_AUTH_VER
            && buf[5] == DEDICATED_AUTH_REPLY
        {
            let mlen = usize::from(buf[7]);
            if mlen <= MAX_RELAY_ERROR_MSG_BYTES && buf.len() > 14 + mlen {
                return buf[14 + mlen];
            }
        }
        0
    }

    pub fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 14
            || buf.len() > MAX_UDP_PAYLOAD
            || buf[0..4] != DEDICATED_AUTH_MAGIC
            || buf[4] != DEDICATED_AUTH_VER
            || buf[5] != DEDICATED_AUTH_REPLY
        {
            return None;
        }
        let mut r = WireReader::new(&buf[6..]);
        let accepted = r.read_u8()? != 0;
        let mlen = usize::from(r.read_u8()?);
        if mlen > MAX_RELAY_ERROR_MSG_BYTES {
            return None;
        }
        let assigned_peer_id = r.read_u32()?;
        let max_players = r.read_u16()?;
        let message = r.read_utf8_trimmed(mlen)?;
        Some(Self {
            accepted,
            assigned_peer_id,
            max_players,
            message,
        })
    }
}

/// Splits a slice of [`MasterServerEntry`] records into MTU-safe (`<= 1200` byte) `MYRL v1`
/// `MasterServers` datagrams (always emitting at least 1 chunk, even for an empty list).
pub fn pack_master_server_chunks(
    nonce: u32,
    entries: &[MasterServerEntry],
) -> Vec<RelayMessage> {
    const HEADER_OVERHEAD: usize = 8 + 7; // MYRL hdr (8) + nonce(4) + chunk_idx(1) + chunk_total(1) + count(1)
    let capped = &entries[..entries.len().min(MAX_MASTER_SERVERS_LIST)];
    if capped.is_empty() {
        return alloc::vec![RelayMessage::MasterServers {
            nonce,
            chunk_idx: 0,
            chunk_total: 1,
            entries: Vec::new(),
        }];
    }
    let mut chunks: Vec<Vec<MasterServerEntry>> = Vec::new();
    let mut cur: Vec<MasterServerEntry> = Vec::new();
    let mut cur_len = HEADER_OVERHEAD;
    for entry in capped {
        let elen = entry.encoded_len();
        if !cur.is_empty() && cur_len + elen > MAX_UDP_PAYLOAD {
            chunks.push(cur);
            cur = Vec::new();
            cur_len = HEADER_OVERHEAD;
        }
        cur_len += elen;
        cur.push(entry.clone());
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    let total = chunks.len().min(usize::from(u8::MAX)) as u8;
    chunks
        .into_iter()
        .take(usize::from(total))
        .enumerate()
        .map(|(idx, batch)| RelayMessage::MasterServers {
            nonce,
            chunk_idx: idx as u8,
            chunk_total: total,
            entries: batch,
        })
        .collect()
}

/// Queries a `karma-relay` master list over UDP, returning BOTH registered dedicated servers and
/// active public P2P lobbies. Automatically falls back to legacy `RLY_LIST_PUBLIC_ROOMS` when
/// talking to pre-`v4.2.0` relay deployments.
#[cfg(feature = "std")]
pub fn query_master_list(
    relay_addr: &str,
    timeout: std::time::Duration,
) -> std::io::Result<Vec<MasterServerEntry>> {
    use std::io::{self, ErrorKind};
    use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    let target: SocketAddr = relay_addr
        .trim()
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "could not resolve relay address"))?;

    let bind_addr = if target.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    };
    let sock = UdpSocket::bind(bind_addr)?;
    let eff_timeout = timeout.max(Duration::from_millis(50));
    let deadline = Instant::now() + eff_timeout;
    let nonce_seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_nanos() as u64) ^ u64::from(target.port()))
        .unwrap_or(0x4D59_524C);
    let nonce = ((splitmix64_mix(nonce_seed) & 0xFFFF_FFFF) as u32).max(1);

    let req_master = RelayMessage::ListMasterServers { nonce }.encode();
    let req_legacy = RelayMessage::ListPublicRooms.encode();
    sock.send_to(&req_master, target)?;

    let fallback_at = Instant::now() + (eff_timeout / 2).min(Duration::from_millis(500));
    let mut sent_fallback = false;
    let mut received_chunks: Vec<Option<Vec<MasterServerEntry>>> = Vec::new();
    let mut expected_total: Option<usize> = None;
    let mut legacy_fallback: Option<Vec<MasterServerEntry>> = None;
    let mut legacy_grace_until: Option<Instant> = None;
    let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];

    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        if !sent_fallback && expected_total.is_none() && now >= fallback_at {
            let _ = sock.send_to(&req_master, target);
            let _ = sock.send_to(&req_legacy, target);
            sent_fallback = true;
        }
        if let Some(grace) = legacy_grace_until {
            if now >= grace && expected_total.is_none() {
                if let Some(entries) = legacy_fallback.take() {
                    return Ok(entries);
                }
            }
        }
        let mut slice_wait = deadline.saturating_duration_since(now);
        if !sent_fallback && expected_total.is_none() {
            slice_wait = slice_wait.min(fallback_at.saturating_duration_since(now));
        }
        if let Some(grace) = legacy_grace_until {
            slice_wait = slice_wait.min(grace.saturating_duration_since(now));
        }
        let _ = sock.set_read_timeout(Some(slice_wait.clamp(
            Duration::from_millis(10),
            Duration::from_millis(120),
        )));

        match sock.recv_from(&mut buf) {
            Ok((n, _src)) => {
                let Some(msg) = RelayMessage::decode(&buf[..n]) else {
                    continue;
                };
                match msg {
                    RelayMessage::MasterServers {
                        nonce: rx_nonce,
                        chunk_idx,
                        chunk_total,
                        entries,
                    } if rx_nonce == nonce => {
                        let total = usize::from(chunk_total).max(1);
                        if expected_total.is_none() {
                            expected_total = Some(total);
                            received_chunks.resize(total, None);
                        }
                        if let Some(slot) = received_chunks.get_mut(usize::from(chunk_idx)) {
                            *slot = Some(entries);
                        }
                        if received_chunks.iter().all(Option::is_some) {
                            let mut out = Vec::new();
                            for chunk in received_chunks.into_iter().flatten() {
                                out.extend(chunk);
                            }
                            return Ok(out);
                        }
                    }
                    RelayMessage::PublicRooms { rooms } if expected_total.is_none() => {
                        let converted: Vec<MasterServerEntry> = rooms
                            .iter()
                            .map(|r| MasterServerEntry::from_public_room(r, REGION_CUSTOM))
                            .collect();
                        legacy_fallback = Some(converted);
                        if legacy_grace_until.is_none() {
                            legacy_grace_until = Some(Instant::now() + Duration::from_millis(80));
                        }
                    }
                    _ => {}
                }
            }
            Err(ref e)
                if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut => {}
            Err(e) => return Err(e),
        }
    }

    if expected_total.is_some() {
        let mut out = Vec::new();
        for chunk in received_chunks.into_iter().flatten() {
            out.extend(chunk);
        }
        return Ok(out);
    }
    if let Some(entries) = legacy_fallback {
        return Ok(entries);
    }
    Err(io::Error::new(
        ErrorKind::TimedOut,
        "master server list query timed out",
    ))
}

/// Measures UDP round-trip latency in milliseconds to a `karma-relay` endpoint using `MYRL` `Ping`/`Pong`.
/// Returns `None` if address resolution fails or no matching `Pong` arrives before `timeout`.
#[cfg(feature = "std")]
pub fn ping_relay_ms(relay_addr: &str, timeout: std::time::Duration) -> Option<u32> {
    use std::io::ErrorKind;
    use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    let target: SocketAddr = relay_addr.trim().to_socket_addrs().ok()?.next()?;
    let bind_addr = if target.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    };
    let sock = UdpSocket::bind(bind_addr).ok()?;
    let eff_timeout = timeout.max(Duration::from_millis(25));
    let start = Instant::now();
    let deadline = start + eff_timeout;
    let client_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1);
    let nonce = ((splitmix64_mix(client_ms ^ u64::from(target.port())) & 0xFFFF_FFFF) as u32).max(1);

    let pkt = RelayMessage::Ping { nonce, client_ms }.encode();
    sock.send_to(&pkt, target).ok()?;

    let mut buf = [0u8; 256];
    loop {
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        let rem = deadline.saturating_duration_since(now);
        let _ = sock.set_read_timeout(Some(rem));
        match sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                if let Some(RelayMessage::Pong {
                    nonce: rx_nonce,
                    client_ms: rx_ms,
                }) = RelayMessage::decode(&buf[..n])
                {
                    if rx_nonce == nonce && rx_ms == client_ms {
                        return Some(start.elapsed().as_millis().min(u128::from(u32::MAX)) as u32);
                    }
                }
            }
            Err(ref e)
                if e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::TimedOut =>
            {
                return None;
            }
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod v429_server_flags_tests {
    use super::*;

    #[test]
    fn dedicated_auth_reply_server_policy_flags_back_compat_and_roundtrip() {
        let rep = DedicatedAuthReply {
            accepted: true,
            assigned_peer_id: 7,
            max_players: 32,
            message: "Connected to RP".into(),
        };
        let legacy = rep.encode();
        let zero_flags = rep.encode_with_flags(0);
        assert_eq!(legacy, zero_flags, "zero flags must emit byte-identical v4.2.8 frame");
        assert_eq!(DedicatedAuthReply::peek_server_flags(&legacy), 0);

        let flags = SERVER_FLAG_DISALLOW_TRAINER
            | SERVER_FLAG_ADMIN_TRAINER
            | SERVER_FLAG_REQUIRE_ACCOUNT_AUTH;
        let with_flags = rep.encode_with_flags(flags);
        assert_eq!(with_flags.len(), legacy.len() + 1);
        assert_eq!(DedicatedAuthReply::decode(&with_flags), Some(rep));
        assert_eq!(DedicatedAuthReply::peek_server_flags(&with_flags), flags);
    }
}
