//! Core wire constants, little-endian framing cursors, `PlatformTag`, and 6-char `RoomCode`.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::math_core::roundf;

/// `MYCP` magic header for live co-op gameplay packets.
pub const COOP_MAGIC: [u8; 4] = *b"MYCP";
/// `MYCP` protocol version 3.
pub const COOP_PROTO_VER: u8 = 3;

/// `MYRL` magic header for Room-Code Rendezvous / NAT Hole-Punch / Transparent Relay packets.
pub const RELAY_MAGIC: [u8; 4] = *b"MYRL";
/// `MYRL` protocol version 1.
pub const RELAY_PROTO_VER: u8 = 1;

/// Strict MTU-safe UDP datagram ceiling (`<= 1200` bytes across IPv4/IPv6/VPN/CGNAT paths).
pub const MAX_UDP_PAYLOAD: usize = 1200;

/// Maximum simultaneous remote peers per lobby.
pub const MAX_COOP_PEERS: usize = 8;

/// Default P2P co-op UDP port.
pub const DEFAULT_COOP_PORT: u16 = 7788;

/// Default room-code rendezvous / relay UDP port.
pub const DEFAULT_RELAY_PORT: u16 = 7799;

/// Unambiguous 32-character room-code alphabet (omits `0/O` and `1/I` to prevent visual typos).
pub const ROOM_CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Maximum coordinate magnitude accepted from untrusted network packets.
pub const MAX_WORLD_COORD: f32 = 100_000.0;

/// Maximum velocity magnitude accepted from untrusted network packets (`m/s`).
pub const MAX_WORLD_VEL: f32 = 1_000.0;

/// Peer platform identifier carried in `MYCP` v3 and `MYRL` v1 packets.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlatformTag {
    #[default]
    Unknown = 0,
    PcWindows = 1,
    Ps5Prospero = 2,
    LinuxProton = 3,
}

impl PlatformTag {
    /// Decodes a wire byte into `PlatformTag`, mapping unknown values to `PlatformTag::Unknown`.
    #[inline]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::PcWindows,
            2 => Self::Ps5Prospero,
            3 => Self::LinuxProton,
            _ => Self::Unknown,
        }
    }

    /// Encodes `PlatformTag` to its wire `u8` representation.
    #[inline]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Compact UI badge tag for HUD nametags, lobby lists, and chat messages.
    #[inline]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::PcWindows => "[PC]",
            Self::Ps5Prospero => "[PS5]",
            Self::LinuxProton => "[LNX]",
            Self::Unknown => "[?]",
        }
    }
}

/// 6-character unambiguous lobby room code (e.g. `K7M9P2`, displayed as `K7M-9P2`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomCode(pub [u8; 6]);

impl RoomCode {
    /// Zeroed sentinel representing "no room code / direct LAN".
    pub const ZERO: Self = Self([0u8; 6]);

    /// Returns true if all bytes are zero (direct P2P / no relay room).
    #[inline]
    pub const fn is_zero(self) -> bool {
        self.0[0] == 0
            && self.0[1] == 0
            && self.0[2] == 0
            && self.0[3] == 0
            && self.0[4] == 0
            && self.0[5] == 0
    }

    /// Validates an ASCII byte belongs to `ROOM_CODE_ALPHABET` (`ABCDEFGHJKLMNPQRSTUVWXYZ23456789`, omits `0/1/I/O`).
    #[inline]
    pub const fn is_valid_char(b: u8) -> bool {
        matches!(b, b'A'..=b'H' | b'J'..=b'N' | b'P'..=b'Z' | b'2'..=b'9')
    }

    /// Validates raw 6-byte wire representation.
    pub const fn from_raw(raw: [u8; 6]) -> Option<Self> {
        let mut i = 0;
        while i < 6 {
            if !Self::is_valid_char(raw[i]) {
                return None;
            }
            i += 1;
        }
        Some(Self(raw))
    }

    /// Parses a human-typed room code (case-insensitive, strips dashes/spaces, rejects invalid chars).
    pub fn parse(input: &str) -> Option<Self> {
        let mut out = [0u8; 6];
        let mut len = 0usize;
        for b in input.bytes() {
            if b == b'-' || b == b' ' || b == b'\t' || b == b'\r' || b == b'\n' {
                continue;
            }
            let up = b.to_ascii_uppercase();
            if !Self::is_valid_char(up) || len >= 6 {
                return None;
            }
            out[len] = up;
            len += 1;
        }
        if len == 6 { Some(Self(out)) } else { None }
    }

    /// Deterministically generates a valid 6-character room code from a 64-bit entropy seed.
    pub const fn from_seed(seed: u64) -> Self {
        // SplitMix64 finalizer for uniform bit distribution across all 30 bits.
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;

        let mut out = [0u8; 6];
        let mut i = 0;
        while i < 6 {
            let idx = ((z >> (i * 5)) & 0x1F) as usize;
            out[i] = ROOM_CODE_ALPHABET[idx];
            i += 1;
        }
        Self(out)
    }

    /// Returns the raw 6 ASCII bytes without dash separator.
    #[inline]
    pub const fn as_bytes(&self) -> &[u8; 6] {
        &self.0
    }

    /// Formats as dashed 7-byte ASCII (`XXX-XXX`), e.g. `K7M-9P2`.
    #[inline]
    pub const fn format_dashed(&self) -> [u8; 7] {
        [
            self.0[0], self.0[1], self.0[2], b'-', self.0[3], self.0[4], self.0[5],
        ]
    }

    /// Formats as an owned `String` (`"K7M-9P2"`).
    pub fn format_string(&self) -> String {
        let bytes = self.format_dashed();
        // Every byte in a valid RoomCode is ASCII.
        let mut s = String::with_capacity(7);
        for b in bytes {
            s.push(if b.is_ascii_graphic() { b as char } else { '?' });
        }
        s
    }
}

impl fmt::Display for RoomCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_zero() {
            return f.write_str("------");
        }
        let d = self.format_dashed();
        for b in d {
            let ch = if b.is_ascii_graphic() { b as char } else { '?' };
            write!(f, "{ch}")?;
        }
        Ok(())
    }
}

/// Truncates a UTF-8 string slice cleanly on a character boundary to at most `max_bytes`.
pub fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> &[u8] {
    let bytes = s.as_bytes();
    if bytes.len() <= max_bytes {
        return bytes;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &bytes[..end]
}

/// Validates a 3D world position vector is finite and within `[-MAX_WORLD_COORD, +MAX_WORLD_COORD]`.
#[inline]
pub fn is_valid_pos3(v: [f32; 3]) -> bool {
    v[0].is_finite()
        && v[1].is_finite()
        && v[2].is_finite()
        && v[0].abs() < MAX_WORLD_COORD
        && v[1].abs() < MAX_WORLD_COORD
        && v[2].abs() < MAX_WORLD_COORD
}

/// Validates a 3D velocity vector is finite and within `[-MAX_WORLD_VEL, +MAX_WORLD_VEL]`.
#[inline]
pub fn is_valid_vel3(v: [f32; 3]) -> bool {
    v[0].is_finite()
        && v[1].is_finite()
        && v[2].is_finite()
        && v[0].abs() < MAX_WORLD_VEL
        && v[1].abs() < MAX_WORLD_VEL
        && v[2].abs() < MAX_WORLD_VEL
}

/// Quantizes an angle in degrees (wrapped into `[-180, 180]`) to `i16` (`0.01` degree resolution).
#[inline]
pub fn quantize_angle_i16(deg: f32) -> i16 {
    if !deg.is_finite() {
        return 0;
    }
    let wrapped = if (-180.0..=180.0).contains(&deg) {
        deg
    } else {
        crate::math_core::wrap_angle_deg(deg)
    };
    roundf(wrapped.clamp(-180.0, 180.0) * 100.0) as i16
}

/// Dequantizes an `i16` angle back to degrees.
#[inline]
pub fn dequantize_angle_i16(q: i16) -> f32 {
    f32::from(q) * 0.01
}

/// Quantizes a steering wheel angle in radians (`[-3.2767, +3.2767]`) to `i16` (`0.0001` rad resolution).
#[inline]
pub fn quantize_rad_i16(rad: f32) -> i16 {
    if !rad.is_finite() {
        return 0;
    }
    roundf(rad.clamp(-3.2767, 3.2767) * 10_000.0) as i16
}

/// Dequantizes an `i16` steering angle back to radians.
#[inline]
pub fn dequantize_rad_i16(q: i16) -> f32 {
    f32::from(q) * 0.0001
}

/// Quantizes a velocity component in `m/s` (`[-320, 320]`) to `i16` (`0.01 m/s` resolution).
#[inline]
pub fn quantize_vel_i16(v: f32) -> i16 {
    if !v.is_finite() {
        return 0;
    }
    roundf(v.clamp(-320.0, 320.0) * 100.0) as i16
}

/// Dequantizes an `i16` velocity component back to `m/s`.
#[inline]
pub fn dequantize_vel_i16(q: i16) -> f32 {
    f32::from(q) * 0.01
}

/// Quantizes an angular rate in `deg/s` (`[-3276, 3276]`) to `i16` (`0.1 deg/s` resolution).
#[inline]
pub fn quantize_rate_i16(deg_per_s: f32) -> i16 {
    if !deg_per_s.is_finite() {
        return 0;
    }
    roundf(deg_per_s.clamp(-3276.0, 3276.0) * 10.0) as i16
}

/// Dequantizes an `i16` angular rate back to `deg/s`.
#[inline]
pub fn dequantize_rate_i16(q: i16) -> f32 {
    f32::from(q) * 0.1
}

/// Little-endian cursor for bounds-checked decoding without panics.
pub struct WireReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> WireReader<'a> {
    #[inline]
    pub const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    #[inline]
    pub const fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    #[inline]
    pub const fn position(&self) -> usize {
        self.pos
    }

    #[inline]
    pub fn read_bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.remaining() < n {
            return None;
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Some(s)
    }

    #[inline]
    pub fn read_u8(&mut self) -> Option<u8> {
        self.read_bytes(1).map(|b| b[0])
    }

    #[inline]
    pub fn read_i8(&mut self) -> Option<i8> {
        self.read_u8().map(|v| v as i8)
    }

    #[inline]
    pub fn read_u16(&mut self) -> Option<u16> {
        let b = self.read_bytes(2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    #[inline]
    pub fn read_i16(&mut self) -> Option<i16> {
        let b = self.read_bytes(2)?;
        Some(i16::from_le_bytes([b[0], b[1]]))
    }

    #[inline]
    pub fn read_u32(&mut self) -> Option<u32> {
        let b = self.read_bytes(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    #[inline]
    pub fn read_i32(&mut self) -> Option<i32> {
        let b = self.read_bytes(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    #[inline]
    pub fn read_u64(&mut self) -> Option<u64> {
        let b = self.read_bytes(8)?;
        Some(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    #[inline]
    pub fn read_i64(&mut self) -> Option<i64> {
        let b = self.read_bytes(8)?;
        Some(i64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    #[inline]
    pub fn read_f32(&mut self) -> Option<f32> {
        let b = self.read_bytes(4)?;
        Some(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    #[inline]
    pub fn read_f32x3(&mut self) -> Option<[f32; 3]> {
        Some([self.read_f32()?, self.read_f32()?, self.read_f32()?])
    }

    #[inline]
    pub fn read_fixed<const N: usize>(&mut self) -> Option<[u8; N]> {
        let b = self.read_bytes(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(b);
        Some(out)
    }

    pub fn read_utf8_trimmed(&mut self, len: usize) -> Option<String> {
        let raw = self.read_bytes(len)?;
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        Some(String::from_utf8_lossy(&raw[..end]).trim().into())
    }
}

/// Little-endian writer backed by `alloc::vec::Vec<u8>`.
pub struct WireWriter {
    out: Vec<u8>,
}

impl WireWriter {
    #[inline]
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            out: Vec::with_capacity(cap),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.out.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    #[inline]
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    #[inline]
    pub fn write_u8(&mut self, v: u8) {
        self.out.push(v);
    }

    #[inline]
    pub fn write_i8(&mut self, v: i8) {
        self.out.push(v as u8);
    }

    #[inline]
    pub fn write_u16(&mut self, v: u16) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_i16(&mut self, v: i16) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_u32(&mut self, v: u32) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_i32(&mut self, v: i32) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_u64(&mut self, v: u64) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_i64(&mut self, v: i64) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_f32(&mut self, v: f32) {
        self.out.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    pub fn write_f32x3(&mut self, v: [f32; 3]) {
        self.write_f32(v[0]);
        self.write_f32(v[1]);
        self.write_f32(v[2]);
    }

    #[inline]
    pub fn patch_u8(&mut self, idx: usize, v: u8) {
        if let Some(slot) = self.out.get_mut(idx) {
            *slot = v;
        }
    }

    #[inline]
    pub fn patch_u16(&mut self, idx: usize, v: u16) {
        if idx + 2 <= self.out.len() {
            self.out[idx..idx + 2].copy_from_slice(&v.to_le_bytes());
        }
    }

    #[inline]
    pub fn into_vec(self) -> Vec<u8> {
        self.out
    }
}
