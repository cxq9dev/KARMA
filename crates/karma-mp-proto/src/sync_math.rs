//! Reusable pure-math synchronization engine (`#![no_std]` + `alloc`):
//! - `SnapshotJitterBuffer<const N: usize>`: 100 ms jitter buffer with cubic Hermite / linear
//!   position interpolation, shortest-arc Euler + Quaternion `Slerp`, bounded dead-reckoning
//!   (up to `450 ms`), and 3-tier velocity-blended soft correction (`< 2.5 m`, `2.5..6.0 m`, `> 6.0 m`).
//! - `OffscreenCompassProjector`: projects world coordinates behind or outside the camera frustum
//!   onto clamped screen-edge compass markers with arrow orientation and distance labels.
//! - `RaceStandingsCalculator`: deterministic finished-first, elapsed-time, and distance ranking.
//! - `StateBagTracker`: change-driven sequence & bounded retransmission helper for `PKT_STATE_BAG`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::math_core::{
    DEG_TO_RAD, Quat, atan2f, lerp_angle_deg, roundf, shortest_angle_delta_deg, tanf, vec3_add,
    vec3_dist, vec3_dot, vec3_len, vec3_scale, vec3_sub, wrap_angle_deg,
};
use crate::mycp::WorldSyncEntity;

/// Default snapshot jitter buffer playout delay (`100 ms`).
pub const DEFAULT_PLAYOUT_DELAY_MS: u32 = 100;

/// Adaptive interpolation buffer floor (`60 ms`) for low-latency LAN/fiber links.
pub const MIN_ADAPTIVE_INTERP_DELAY_MS: f32 = 60.0;

/// Adaptive interpolation buffer ceiling (`180 ms`): `SenderClockMapper` already removes constant
/// one-way RTT so playout delay tracks `1.5 * tx_interval_ms + 2.5 * jitter_ms` without double-counting RTT!
pub const MAX_ADAPTIVE_INTERP_DELAY_MS: f32 = 180.0;

/// Baseline 30 Hz state transmit interval (`33.3 ms`) used in `AdaptiveJitterEstimator`.
pub const DEFAULT_TX_INTERVAL_MS: f32 = 33.3;

/// Bounded damped velocity extrapolation horizon (`180 ms`) for high-latency free-roam smoothing.
pub const DEFAULT_HIGH_LATENCY_MAX_EXTRAP_MS: u32 = 180;

/// Maximum bounded dead-reckoning horizon (`450 ms`) before clamping motion during packet loss.
pub const DEFAULT_MAX_EXTRAPOLATION_MS: u32 = 450;

/// Drift threshold below which velocity-blended soft physics correction is emitted (`2.5 m`).
pub const VELOCITY_BLEND_MAX_DRIFT_M: f32 = 2.5;

/// Drift threshold above which immediate hard teleport snapping is emitted (`6.0 m`).
pub const SMOOTH_LERP_MAX_DRIFT_M: f32 = 6.0;

/// Spring-damper soft convergence ceiling (`12.0 m`): avoids hard rubber-band snaps up to 12 m.
pub const SPRING_CONVERGE_MAX_DRIFT_M: f32 = 12.0;

/// Timestamped 6-DOF pose sample inserted into `SnapshotJitterBuffer`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PoseSnapshot {
    pub stamp_ms: u32,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub yaw_rate_deg_s: f32,
}

/// Three-tier entity physics reconciliation strategy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CorrectionMode {
    /// Drift `< 2.5 m`: apply blended velocity vector so wheel suspension & collisions remain natural.
    VelocityBlend([f32; 3]),
    /// Drift `2.5..=6.0 m`: smoothly step entity coordinates toward target without harsh snapping.
    SmoothLerp([f32; 3]),
    /// Drift `> 6.0 m`: immediate hard snap (e.g. teleport, spawn, or severe desync recovery).
    HardSnap([f32; 3]),
}

/// Output pose returned by `SnapshotJitterBuffer::sample`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvaluatedPose {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub rot_quat: Quat,
    /// `0` when interpolated between two received snapshots; `> 0` up to `max_extrapolation_ms`
    /// when extrapolating ahead of the latest sample.
    pub extrapolated_ms: u32,
}

/// Compares wrapping 32-bit millisecond timestamps (`a` strictly newer than `b`).
#[inline]
fn stamp_after(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) > 0
}

/// Signed millisecond difference `a - b` supporting `u32` wraparound.
#[inline]
fn stamp_diff_ms(a: u32, b: u32) -> i32 {
    a.wrapping_sub(b) as i32
}

/// Converts a unit quaternion into an orthonormal Z-up `[right, forward, up]` basis matching
/// `Quat::from_euler_zxy_deg(yaw, pitch, roll)` (`R = Rz(yaw) * Rx(pitch) * Ry(roll)`).
#[inline]
pub fn quat_to_basis_axes(q: Quat) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let q = q.normalize();
    let xx = q.x * q.x;
    let yy = q.y * q.y;
    let zz = q.z * q.z;
    let xy = q.x * q.y;
    let xz = q.x * q.z;
    let yz = q.y * q.z;
    let wx = q.w * q.x;
    let wy = q.w * q.y;
    let wz = q.w * q.z;
    let right = [
        1.0 - 2.0 * (yy + zz),
        2.0 * (xy + wz),
        2.0 * (xz - wy),
    ];
    let fwd = [
        2.0 * (xy - wz),
        1.0 - 2.0 * (xx + zz),
        2.0 * (yz + wx),
    ];
    let up = [
        2.0 * (xz + wy),
        2.0 * (yz - wx),
        1.0 - 2.0 * (xx + yy),
    ];
    (right, fwd, up)
}

/// EWMA RTT & RFC 3550-style jitter estimator driving dynamic interpolation buffer depth
/// (`interp_delay_ms = clamp(1.5 * tx_interval_ms + 2.5 * jitter_ms, 60.0, 180.0)`).
/// Because `SenderClockMapper` already absorbs steady one-way RTT, we never double-count `0.5 * rtt`!
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdaptiveJitterEstimator {
    initialized: bool,
    rtt_ms: f32,
    jitter_ms: f32,
    tx_interval_ms: f32,
    interp_delay_ms: f32,
    sample_count: u32,
}

impl Default for AdaptiveJitterEstimator {
    fn default() -> Self {
        Self::new()
    }
}

impl AdaptiveJitterEstimator {
    #[inline]
    pub const fn new() -> Self {
        Self {
            initialized: false,
            rtt_ms: 0.0,
            jitter_ms: 0.0,
            tx_interval_ms: DEFAULT_TX_INTERVAL_MS,
            interp_delay_ms: 75.0,
            sample_count: 0,
        }
    }

    #[inline]
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    #[inline]
    pub fn set_tx_interval_ms(&mut self, tx_ms: f32) {
        if tx_ms.is_finite() {
            self.tx_interval_ms = tx_ms.clamp(16.0, 100.0);
            self.recompute_delay();
        }
    }

    #[inline]
    pub const fn tx_interval_ms(&self) -> f32 {
        self.tx_interval_ms
    }

    #[inline]
    fn recompute_delay(&mut self) {
        self.interp_delay_ms = (self.tx_interval_ms * 1.5 + self.jitter_ms * 2.5)
            .clamp(MIN_ADAPTIVE_INTERP_DELAY_MS, MAX_ADAPTIVE_INTERP_DELAY_MS);
    }

    /// Incorporates a fresh round-trip time measurement (`sample_rtt_ms`) and returns the updated
    /// recommended interpolation buffer delay in milliseconds (`55.0..=260.0`).
    pub fn record_rtt(&mut self, sample_rtt_ms: f32) -> f32 {
        if !sample_rtt_ms.is_finite() || sample_rtt_ms < 0.0 {
            return self.interp_delay_ms;
        }
        let s = sample_rtt_ms.clamp(0.0, 5_000.0);
        if !self.initialized {
            self.initialized = true;
            self.rtt_ms = s;
            self.jitter_ms = 0.0;
            self.sample_count = 1;
        } else {
            let diff = (s - self.rtt_ms).abs();
            // RFC 3550 inter-arrival jitter EWMA (1/16 gain).
            self.jitter_ms += (diff - self.jitter_ms) * 0.0625;
            // Faster upward tracking on latency spikes so playout buffer expands before rubber-banding.
            let alpha = if s > self.rtt_ms + 30.0 { 0.25 } else { 0.125 };
            self.rtt_ms += (s - self.rtt_ms) * alpha;
            self.sample_count = self.sample_count.saturating_add(1);
        }
        self.recompute_delay();
        self.interp_delay_ms
    }

    /// Incorporates an observed one-way inter-arrival transit deviation (ms) between state packets
    /// so bursty relay jitter expands the playout delay even between RTT ping cycles.
    pub fn record_arrival_delta(&mut self, transit_delta_ms: f32) -> f32 {
        if !transit_delta_ms.is_finite() {
            return self.interp_delay_ms;
        }
        let d = transit_delta_ms.abs().clamp(0.0, 500.0);
        // Always apply RFC 3550 1/16 EWMA smoothing (even before the first RTT ping initializes
        // `rtt_ms`) so a single 1-frame hitch on Direct LAN/P2P never slams playout delay to 180 ms.
        self.jitter_ms += (d - self.jitter_ms) * 0.0625;
        self.recompute_delay();
        self.interp_delay_ms
    }

    #[inline]
    pub const fn is_initialized(&self) -> bool {
        self.initialized
    }

    #[inline]
    pub const fn rtt_ms(&self) -> f32 {
        self.rtt_ms
    }

    #[inline]
    pub const fn jitter_ms(&self) -> f32 {
        self.jitter_ms
    }

    #[inline]
    pub const fn interp_delay_ms(&self) -> f32 {
        self.interp_delay_ms
    }

    #[inline]
    pub fn interp_delay_u32(&self) -> u32 {
        roundf(self.interp_delay_ms).clamp(MIN_ADAPTIVE_INTERP_DELAY_MS, MAX_ADAPTIVE_INTERP_DELAY_MS)
            as u32
    }

    #[inline]
    pub const fn sample_count(&self) -> u32 {
        self.sample_count
    }
}

/// Tracks the clock offset `local_rx_ms - sender_tx_ms` for one remote peer so bursty UDP/relay
/// arrivals preserve exact sender inter-packet spacing (`dt_s`) in `SnapshotJitterBuffer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SenderClockMapper {
    initialized: bool,
    offset_ms: i32,
    last_sender_ms: u32,
}

impl SenderClockMapper {
    #[inline]
    pub const fn new() -> Self {
        Self {
            initialized: false,
            offset_ms: 0,
            last_sender_ms: 0,
        }
    }

    /// Resets tracked offset (e.g. on reconnect or major teleport).
    #[inline]
    pub fn reset(&mut self) {
        self.initialized = false;
        self.offset_ms = 0;
        self.last_sender_ms = 0;
    }

    /// Maps a packet's `sender_tx_ms` (from the remote monotonic clock) into local millisecond
    /// timeline anchored near the minimum one-way latency envelope.
    ///
    /// Falls back cleanly to `local_rx_ms` when `sender_tx_ms == 0`.
    pub fn map_timestamp(&mut self, sender_tx_ms: u32, local_rx_ms: u32) -> u32 {
        self.map_timestamp_with_delta(sender_tx_ms, local_rx_ms).0
    }

    /// Maps `sender_tx_ms` into local milliseconds AND returns the observed one-way arrival
    /// transit deviation (`>= 0.0` ms) for [`AdaptiveJitterEstimator::record_arrival_delta`].
    pub fn map_timestamp_with_delta(&mut self, sender_tx_ms: u32, local_rx_ms: u32) -> (u32, f32) {
        if sender_tx_ms == 0 {
            return (local_rx_ms, 0.0);
        }
        let raw_offset = stamp_diff_ms(local_rx_ms, sender_tx_ms);
        if !self.initialized {
            self.offset_ms = raw_offset;
            self.last_sender_ms = sender_tx_ms;
            self.initialized = true;
            return (local_rx_ms, 0.0);
        }
        let delta = raw_offset.wrapping_sub(self.offset_ms);
        if delta.unsigned_abs() > 1500 {
            // Major clock jump, pause, or reconnect -> re-anchor cleanly.
            self.offset_ms = raw_offset;
            self.last_sender_ms = sender_tx_ms;
            return (local_rx_ms, 0.0);
        }
        let sender_dt = stamp_diff_ms(sender_tx_ms, self.last_sender_ms);
        if sender_dt <= 0 {
            // Out-of-order or duplicate sender timestamp -> map without perturbing offset.
            return (sender_tx_ms.wrapping_add(self.offset_ms as u32), 0.0);
        }
        let transit_delta_ms = (delta as f32).abs().min(500.0);
        if delta < 0 {
            // Lower one-way latency observed -> pull offset down smoothly while staying strictly monotonic.
            let max_pull = (sender_dt - 1).max(0);
            let step = (delta / 2).min(-1).max(-max_pull);
            self.offset_ms = self.offset_ms.wrapping_add(step);
        } else if delta >= 16 {
            // Gentle upward drift tracking for clock skew or persistent latency increases.
            self.offset_ms = self.offset_ms.wrapping_add(delta / 32);
        }
        let mapped = sender_tx_ms.wrapping_add(self.offset_ms as u32);
        self.last_sender_ms = sender_tx_ms;
        (mapped, transit_delta_ms)
    }
}

/// Fixed-capacity heap-free snapshot jitter buffer for smooth remote entity replication.
#[derive(Clone, Debug)]
pub struct SnapshotJitterBuffer<const N: usize> {
    slots: [PoseSnapshot; N],
    len: usize,
    playout_delay_ms: u32,
    max_extrapolation_ms: u32,
    last_sample_target_ms: Option<u32>,
    last_render_time_ms: Option<u32>,
    was_extrapolating: bool,
    last_output_pos: [f32; 3],
    extrap_recovery_offset: [f32; 3],
}

impl<const N: usize> Default for SnapshotJitterBuffer<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> SnapshotJitterBuffer<N> {
    /// Creates an empty jitter buffer with default `100 ms` playout delay and `450 ms` dead-reckoning cap.
    pub const fn new() -> Self {
        Self::with_tuning(DEFAULT_PLAYOUT_DELAY_MS, DEFAULT_MAX_EXTRAPOLATION_MS)
    }

    /// Creates an empty jitter buffer with custom playout delay and extrapolation ceiling.
    pub const fn with_tuning(playout_delay_ms: u32, max_extrapolation_ms: u32) -> Self {
        Self {
            slots: [PoseSnapshot {
                stamp_ms: 0,
                pos: [0.0; 3],
                vel: [0.0; 3],
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
                yaw_rate_deg_s: 0.0,
            }; N],
            len: 0,
            playout_delay_ms,
            max_extrapolation_ms,
            last_sample_target_ms: None,
            last_render_time_ms: None,
            was_extrapolating: false,
            last_output_pos: [0.0; 3],
            extrap_recovery_offset: [0.0; 3],
        }
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub const fn playout_delay_ms(&self) -> u32 {
        self.playout_delay_ms
    }

    /// Dynamically updates playout delay (e.g. from [`AdaptiveJitterEstimator`]) clamped to `55..=260 ms`.
    #[inline]
    pub fn set_playout_delay_ms(&mut self, delay_ms: u32) {
        self.playout_delay_ms = delay_ms.clamp(
            MIN_ADAPTIVE_INTERP_DELAY_MS as u32,
            MAX_ADAPTIVE_INTERP_DELAY_MS as u32,
        );
    }

    #[inline]
    pub const fn max_extrapolation_ms(&self) -> u32 {
        self.max_extrapolation_ms
    }

    /// Updates the bounded velocity extrapolation ceiling (`0..=600 ms`).
    #[inline]
    pub fn set_max_extrapolation_ms(&mut self, max_ms: u32) {
        self.max_extrapolation_ms = max_ms.min(600);
    }

    /// Clears all buffered snapshots and resets the monotonic playout cursor & recovery state.
    pub fn clear(&mut self) {
        self.len = 0;
        self.last_sample_target_ms = None;
        self.last_render_time_ms = None;
        self.was_extrapolating = false;
        self.last_output_pos = [0.0; 3];
        self.extrap_recovery_offset = [0.0; 3];
    }

    /// Returns `true` while decaying an extrapolation-exit positional offset (`120–200 ms` blend window)
    /// so callers avoid 1-frame lockstep snapbacks after high-ping packet arrival.
    #[inline]
    pub fn is_extrap_recovering(&self) -> bool {
        vec3_len(self.extrap_recovery_offset) > 0.002
    }

    /// Inserts a snapshot in chronological order; ignores duplicates or stale samples older than
    /// the current buffer window.
    pub fn push(&mut self, snap: PoseSnapshot) {
        if N == 0 {
            return;
        }
        if self.len == 0 {
            self.slots[0] = snap;
            self.len = 1;
            return;
        }

        // Ignore duplicate timestamp.
        for i in 0..self.len {
            if self.slots[i].stamp_ms == snap.stamp_ms {
                self.slots[i] = snap;
                return;
            }
        }

        // Fast path: newer than latest snapshot.
        let latest = self.slots[self.len - 1].stamp_ms;
        if stamp_after(snap.stamp_ms, latest) {
            if self.len < N {
                self.slots[self.len] = snap;
                self.len += 1;
            } else {
                // Shift left by 1, drop oldest.
                for i in 1..N {
                    self.slots[i - 1] = self.slots[i];
                }
                self.slots[N - 1] = snap;
            }
            return;
        }

        // Out-of-order insertion: drop if older than oldest when buffer is full.
        if self.len == N && !stamp_after(snap.stamp_ms, self.slots[0].stamp_ms) {
            return;
        }

        // Find sorted insertion index.
        let mut idx = 0;
        while idx < self.len && !stamp_after(self.slots[idx].stamp_ms, snap.stamp_ms) {
            idx += 1;
        }

        if self.len < N {
            for i in (idx..self.len).rev() {
                self.slots[i + 1] = self.slots[i];
            }
            self.slots[idx] = snap;
            self.len += 1;
        } else {
            // Buffer full and idx >= 1: shift [1..idx] left by 1 (dropping slot 0), place at idx - 1.
            let insert_at = idx.saturating_sub(1);
            for i in 0..insert_at {
                self.slots[i] = self.slots[i + 1];
            }
            self.slots[insert_at] = snap;
        }
    }

    /// Samples interpolated or bounded dead-reckoned pose at `render_time_ms - playout_delay_ms`.
    pub fn sample(&self, render_time_ms: u32) -> Option<EvaluatedPose> {
        self.sample_with_delay(render_time_ms, self.playout_delay_ms)
    }

    /// Returns the millisecond span between oldest and newest buffered snapshots (`0` when `< 2`).
    #[inline]
    pub fn buffer_span_ms(&self) -> u32 {
        if self.len < 2 {
            return 0;
        }
        stamp_diff_ms(self.slots[self.len - 1].stamp_ms, self.slots[0].stamp_ms).max(0) as u32
    }

    /// Returns the timestamp of the oldest buffered snapshot (`None` when empty).
    #[inline]
    pub fn oldest_stamp_ms(&self) -> Option<u32> {
        (self.len > 0).then(|| self.slots[0].stamp_ms)
    }

    /// Returns the timestamp of the newest buffered snapshot (`None` when empty).
    #[inline]
    pub fn latest_stamp_ms(&self) -> Option<u32> {
        (self.len > 0).then(|| self.slots[self.len - 1].stamp_ms)
    }

    /// Returns `true` when `render_time_ms - delay_ms` falls strictly older than `slots[0]`,
    /// indicating the ring buffer does not hold enough history for the requested playout delay.
    #[inline]
    pub fn is_target_underflow(&self, render_time_ms: u32, delay_ms: u32) -> bool {
        if self.len < 2 {
            return false;
        }
        let target_ms = render_time_ms.wrapping_sub(delay_ms);
        stamp_diff_ms(target_ms, self.slots[0].stamp_ms) < 0
    }

    /// Samples interpolated or bounded damped dead-reckoned pose using a strictly non-regressing
    /// monotonic playhead (`target_ms` never steps backward when adaptive jitter delay expands,
    /// eliminating remote-vehicle backward micro-snaps and TAA double-image ghosting!).
    pub fn sample_monotonic(
        &mut self,
        render_time_ms: u32,
        desired_delay_ms: u32,
    ) -> Option<EvaluatedPose> {
        if self.len == 0 {
            return None;
        }
        let raw_target = render_time_ms.wrapping_sub(desired_delay_ms);
        let prev_render_opt = self.last_render_time_ms;
        let wall_dt_ms = prev_render_opt
            .map(|pr| stamp_diff_ms(render_time_ms, pr).clamp(1, 250) as f32)
            .unwrap_or(16.0);
        let mut eff_target = if let (Some(prev_target), Some(prev_render)) =
            (self.last_sample_target_ms, prev_render_opt)
        {
            let wall_dt = stamp_diff_ms(render_time_ms, prev_render);
            let target_delta = stamp_diff_ms(raw_target, prev_target);
            if wall_dt < 0 || wall_dt > 1000 {
                // Clock jump or long pause: re-anchor cleanly.
                self.was_extrapolating = false;
                self.extrap_recovery_offset = [0.0; 3];
                raw_target
            } else if target_delta < 0 && target_delta > -400 {
                // Adaptive playout buffer expanded faster than wall-clock time:
                // hold steady instead of jumping backward in time!
                prev_target
            } else if target_delta > wall_dt + 24 && target_delta < wall_dt + 400 {
                // Adaptive playout buffer contracted: always advance at full wall-clock `wall_dt`
                // plus bounded catch-up slew so low-FPS frames never slow down and contractions never lurch.
                prev_target.wrapping_add((wall_dt + 24) as u32)
            } else {
                raw_target
            }
        } else {
            raw_target
        };
        // Never allow playhead to stall behind evicted oldest snapshot (strictly forward clamp).
        if self.len >= 2 && stamp_diff_ms(eff_target, self.slots[0].stamp_ms) < 0 {
            eff_target = self.slots[0].stamp_ms;
        }
        self.last_sample_target_ms = Some(eff_target);
        self.last_render_time_ms = Some(render_time_ms);
        let eff_delay = render_time_ms.wrapping_sub(eff_target);
        let mut pose = self.sample_with_delay(render_time_ms, eff_delay)?;
        let is_extrapolating = pose.extrapolated_ms > 0;
        if self.was_extrapolating && !is_extrapolating {
            // `v4.2.8`: Smoothly decay any extrapolation overshoot over ~160 ms (tau = 55 ms)
            // instead of snapping backward in a single frame when the delayed snapshot arrives!
            let delta = vec3_sub(self.last_output_pos, pose.pos);
            let dlen = vec3_len(delta);
            if dlen.is_finite() && dlen <= 12.0 {
                self.extrap_recovery_offset = delta;
            } else {
                self.extrap_recovery_offset = [0.0; 3];
            }
        }
        if vec3_len(self.extrap_recovery_offset) > 0.002 {
            // Pure `#![no_std]` rational `exp(-dt / tau)` with `tau = 55 ms` (~165 ms to <5%).
            let x = (wall_dt_ms / 55.0).clamp(0.0, 6.0);
            let decay = 1.0 / (1.0 + x + 0.5 * x * x + (1.0 / 6.0) * x * x * x);
            self.extrap_recovery_offset = vec3_scale(self.extrap_recovery_offset, decay);
            if vec3_len(self.extrap_recovery_offset) <= 0.002 {
                self.extrap_recovery_offset = [0.0; 3];
            } else {
                pose.pos = vec3_add(pose.pos, self.extrap_recovery_offset);
            }
        }
        self.was_extrapolating = is_extrapolating;
        self.last_output_pos = pose.pos;
        Some(pose)
    }

    /// Samples interpolated or bounded damped dead-reckoned pose using an explicit `playout_delay_ms`.
    pub fn sample_with_delay(&self, render_time_ms: u32, playout_delay_ms: u32) -> Option<EvaluatedPose> {
        if self.len == 0 {
            return None;
        }
        let target_ms = render_time_ms.wrapping_sub(playout_delay_ms);

        // Before or equal to oldest buffered snapshot.
        if self.len == 1 || stamp_diff_ms(target_ms, self.slots[0].stamp_ms) <= 0 {
            let s = self.slots[0];
            return Some(EvaluatedPose {
                pos: s.pos,
                vel: s.vel,
                yaw_deg: wrap_angle_deg(s.yaw_deg),
                pitch_deg: wrap_angle_deg(s.pitch_deg),
                roll_deg: wrap_angle_deg(s.roll_deg),
                rot_quat: Quat::from_euler_zxy_deg(s.yaw_deg, s.pitch_deg, s.roll_deg),
                extrapolated_ms: 0,
            });
        }

        // Search for bracketing pair [a, b] such that a.stamp <= target <= b.stamp.
        for i in 0..(self.len - 1) {
            let a = self.slots[i];
            let b = self.slots[i + 1];
            let da = stamp_diff_ms(target_ms, a.stamp_ms);
            let db = stamp_diff_ms(b.stamp_ms, target_ms);
            if da >= 0 && db >= 0 {
                let span_ms = stamp_diff_ms(b.stamp_ms, a.stamp_ms).max(1);
                let t = (da as f32 / span_ms as f32).clamp(0.0, 1.0);
                let dt_s = (span_ms as f32) * 0.001;
                let pos = hermite_or_lerp_pos(a.pos, a.vel, b.pos, b.vel, dt_s, t);
                let vel = [
                    a.vel[0] + (b.vel[0] - a.vel[0]) * t,
                    a.vel[1] + (b.vel[1] - a.vel[1]) * t,
                    a.vel[2] + (b.vel[2] - a.vel[2]) * t,
                ];
                let qa = Quat::from_euler_zxy_deg(a.yaw_deg, a.pitch_deg, a.roll_deg);
                let qb = Quat::from_euler_zxy_deg(b.yaw_deg, b.pitch_deg, b.roll_deg);
                let rot_quat = qa.slerp(qb, t);
                let yaw_deg = lerp_angle_deg(a.yaw_deg, b.yaw_deg, t);
                let pitch_deg = lerp_angle_deg(a.pitch_deg, b.pitch_deg, t);
                let roll_deg = lerp_angle_deg(a.roll_deg, b.roll_deg, t);
                return Some(EvaluatedPose {
                    pos,
                    vel,
                    yaw_deg,
                    pitch_deg,
                    roll_deg,
                    rot_quat,
                    extrapolated_ms: 0,
                });
            }
        }

        // Target is ahead of latest snapshot: bounded damped velocity extrapolation up to `max_extrapolation_ms`.
        let latest = self.slots[self.len - 1];
        let raw_ahead = stamp_diff_ms(target_ms, latest.stamp_ms).max(0) as u32;
        let clamped_ms = raw_ahead.min(self.max_extrapolation_ms);
        let dt_s = (clamped_ms as f32) * 0.001;
        // Smooth quadratic velocity damping across extrapolation window to prevent corner overshoot & rubber-banding.
        // For fast straight-line travel (e.g. highway driving / motorcycles >= 8 m/s with low yaw rate),
        // keep velocity factor >= 0.85 across the first 120 ms before ramping down so brief UDP gaps
        // do not trigger harsh artificial braking or passenger camera rubber-banding.
        let latest_spd = vec3_len(latest.vel);
        let fast_straight = latest_spd >= 8.0 && latest.yaw_rate_deg_s.abs() <= 20.0;
        let damp = if self.max_extrapolation_ms == 0 {
            0.0
        } else if self.max_extrapolation_ms <= DEFAULT_HIGH_LATENCY_MAX_EXTRAP_MS {
            if fast_straight {
                let knee_ms = 120u32.min(self.max_extrapolation_ms);
                if clamped_ms <= knee_ms {
                    let f = (clamped_ms as f32 / knee_ms.max(1) as f32).clamp(0.0, 1.0);
                    (1.0 - 0.15 * f * f).clamp(0.85, 1.0)
                } else {
                    let tail = (clamped_ms - knee_ms) as f32
                        / self.max_extrapolation_ms.saturating_sub(knee_ms).max(1) as f32;
                    (0.85 - 0.40 * tail * tail).clamp(0.45, 0.85)
                }
            } else {
                let frac = (clamped_ms as f32 / self.max_extrapolation_ms as f32).clamp(0.0, 1.0);
                (1.0 - 0.55 * frac * frac).clamp(0.45, 1.0)
            }
        } else if clamped_ms <= 250 {
            1.0
        } else {
            let extra = (clamped_ms - 250) as f32 / self.max_extrapolation_ms.max(251) as f32;
            (1.0 - 0.35 * extra).clamp(0.5, 1.0)
        };
        let eff_vel = vec3_scale(latest.vel, damp);
        let pos = vec3_add(latest.pos, vec3_scale(eff_vel, dt_s));
        let yaw_deg = wrap_angle_deg(latest.yaw_deg + latest.yaw_rate_deg_s * dt_s * damp);
        let pitch_deg = wrap_angle_deg(latest.pitch_deg);
        let roll_deg = wrap_angle_deg(latest.roll_deg);
        let rot_quat = Quat::from_euler_zxy_deg(yaw_deg, pitch_deg, roll_deg);

        Some(EvaluatedPose {
            pos,
            vel: eff_vel,
            yaw_deg,
            pitch_deg,
            roll_deg,
            rot_quat,
            extrapolated_ms: clamped_ms,
        })
    }

    /// Evaluates the 3-tier reconciliation strategy between a live proxy entity's `current_pos`
    /// and the sampled target pose:
    /// - `< 2.5 m` -> `CorrectionMode::VelocityBlend`
    /// - `2.5..=6.0 m` -> `CorrectionMode::SmoothLerp`
    /// - `> 6.0 m` -> `CorrectionMode::HardSnap`
    pub fn compute_correction(
        current_pos: [f32; 3],
        target: &EvaluatedPose,
        dt_s: f32,
    ) -> CorrectionMode {
        let delta = vec3_sub(target.pos, current_pos);
        let err_m = vec3_len(delta);
        if !err_m.is_finite() || err_m > SMOOTH_LERP_MAX_DRIFT_M {
            return CorrectionMode::HardSnap(target.pos);
        }
        if err_m < VELOCITY_BLEND_MAX_DRIFT_M {
            let target_spd = vec3_len(target.vel);
            if err_m < 0.03 && target_spd < 0.05 {
                return CorrectionMode::VelocityBlend([0.0; 3]);
            }
            // Proportional velocity nudge blended on top of target velocity (stable at 30..240 Hz).
            let kp = 4.5f32;
            let corr = vec3_scale(delta, kp);
            let mut blended = vec3_add(target.vel, corr);
            // Cap correction speed addition so near-zero drift never jitters parked vehicles.
            let max_speed = target_spd + 12.0;
            let spd = vec3_len(blended);
            if spd > max_speed && spd > 1e-4 {
                blended = vec3_scale(blended, max_speed / spd);
            }
            CorrectionMode::VelocityBlend(blended)
        } else {
            let alpha = (dt_s.clamp(0.001, 0.1) * 10.0).clamp(0.05, 0.65);
            let lerped = vec3_add(current_pos, vec3_scale(delta, alpha));
            CorrectionMode::SmoothLerp(lerped)
        }
    }

    /// High-latency critically-damped spring-damper reconciliation (eliminates rubber-banding):
    /// - `< 2.5 m`: velocity-blended spring-damper convergence
    /// - `2.5..=12.0 m`: smooth exponential spring convergence (NO harsh warp/snap!)
    /// - `> 12.0 m`: immediate hard snap (teleport / severe desync recovery)
    pub fn compute_spring_correction(
        current_pos: [f32; 3],
        current_vel: [f32; 3],
        target: &EvaluatedPose,
        dt_s: f32,
    ) -> CorrectionMode {
        Self::compute_spring_correction_ex(
            current_pos,
            current_vel,
            target,
            dt_s,
            SPRING_CONVERGE_MAX_DRIFT_M,
            0.0,
        )
    }

    /// Extended spring-damper reconciliation honoring a caller-supplied `max_snap_m` (e.g. `28.0 m`
    /// passenger grace) and speed-scaled velocity-blend radius `(2.5 + speed_mps * 0.08).clamp(2.5, 9.0)`
    /// so high-speed vehicles/motorcycles stay in smooth velocity-blend mode without thrashing into snaps.
    pub fn compute_spring_correction_ex(
        current_pos: [f32; 3],
        current_vel: [f32; 3],
        target: &EvaluatedPose,
        dt_s: f32,
        max_snap_m: f32,
        speed_mps: f32,
    ) -> CorrectionMode {
        let eff_snap_m = if max_snap_m.is_finite() && max_snap_m > VELOCITY_BLEND_MAX_DRIFT_M {
            max_snap_m
        } else {
            SPRING_CONVERGE_MAX_DRIFT_M
        };
        let eff_speed = if speed_mps.is_finite() && speed_mps > 0.0 {
            speed_mps
        } else {
            0.0
        };
        let vel_blend_max = (VELOCITY_BLEND_MAX_DRIFT_M + eff_speed * 0.08)
            .clamp(VELOCITY_BLEND_MAX_DRIFT_M, 9.0)
            .min(eff_snap_m);

        let delta = vec3_sub(target.pos, current_pos);
        let err_m = vec3_len(delta);
        if !err_m.is_finite() || err_m > eff_snap_m {
            return CorrectionMode::HardSnap(target.pos);
        }
        let dt = dt_s.clamp(0.001, 0.1);
        if err_m < vel_blend_max {
            let target_spd = vec3_len(target.vel);
            // Parked/stationary dead-zone (`< 0.12 m`, `< 0.20 m/s`) eliminates forward/backward
            // micro-velocity ping-pong and TAA ghosting on parked remote vehicles!
            if err_m < PARKED_VEH_ENTER_DRIFT_M && target_spd < PARKED_VEH_ENTER_SPEED_MPS {
                return CorrectionMode::VelocityBlend([0.0; 3]);
            }
            // Overdamped monotonic settle when target is stationary (`< 0.20 m/s`) with moderate
            // brake-stop offset (`0.12..0.65 m`): avoids resonant spring overshoot / ping-pong!
            if target_spd < PARKED_VEH_ENTER_SPEED_MPS && err_m < 0.65 {
                let mut pull = vec3_scale(delta, 1.4);
                let max_pull = (err_m / (3.0 * dt)).min(1.8);
                let pull_spd = vec3_len(pull);
                if pull_spd > max_pull && pull_spd > 1e-4 {
                    pull = vec3_scale(pull, max_pull / pull_spd);
                }
                return CorrectionMode::VelocityBlend(pull);
            }
            // Gently critically-damped spring-damper velocity convergence (omega = 3.6 rad/s, zeta = 1.0)
            // prevents 30-60 Hz velocity ringing when remote vehicle physics substeps lag by 1 frame.
            let omega = 3.6f32;
            let vel_err = vec3_sub(target.vel, current_vel);
            let spring_acc =
                vec3_add(vec3_scale(delta, omega * omega), vec3_scale(vel_err, 2.0 * omega));
            let mut blended = vec3_add(current_vel, vec3_scale(spring_acc, dt));
            // Anchor cleanly to target velocity + mild proportional pull (2.5 s^-1) so cruise speeds stay silky smooth.
            blended = vec3_add(
                vec3_scale(blended, 0.50),
                vec3_scale(vec3_add(target.vel, vec3_scale(delta, 2.5)), 0.50),
            );
            let max_speed = target_spd + 10.0;
            let spd = vec3_len(blended);
            if spd > max_speed && spd > 1e-4 {
                blended = vec3_scale(blended, max_speed / spd);
            }
            CorrectionMode::VelocityBlend(blended)
        } else {
            let next_pos = spring_converge_pos(
                current_pos,
                target.pos,
                target.vel,
                dt,
                eff_snap_m,
            );
            CorrectionMode::SmoothLerp(next_pos)
        }
    }
}

/// Compact 4-slot Hermite/damped-extrapolation buffer for Host-synced world traffic/NPC entities
/// (`v4.1.5`: eliminates 10 Hz `PKT_WORLD_SYNC` step jitter on moving NPC cars & pedestrians).
#[derive(Clone, Debug)]
pub struct WorldSyncJitterSlot {
    pub buffer: SnapshotJitterBuffer<4>,
}

impl Default for WorldSyncJitterSlot {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldSyncJitterSlot {
    #[inline]
    pub const fn new() -> Self {
        Self {
            buffer: SnapshotJitterBuffer::with_tuning(110, 220),
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.buffer.clear();
    }

    #[inline]
    pub fn push(&mut self, stamp_ms: u32, pos: [f32; 3], vel: [f32; 3], yaw_deg: f32) {
        self.buffer.push(PoseSnapshot {
            stamp_ms,
            pos,
            vel,
            yaw_deg,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            yaw_rate_deg_s: 0.0,
        });
    }

    #[inline]
    pub fn sample_monotonic(&mut self, now_ms: u32, delay_ms: u32) -> Option<EvaluatedPose> {
        self.buffer.sample_monotonic(now_ms, delay_ms.clamp(60, 200))
    }
}

/// Stationary remote-vehicle settle hysteresis thresholds (`Wave 8` anti-micro-jitter):
/// - Enter settled hold when `speed < 0.20 m/s && drift < 0.12 m && yaw_delta < 0.5 deg`.
/// - Wake cleanly ONLY when `speed > 0.30 m/s || drift > 0.15 m || yaw_delta > 1.0 deg`.
pub const PARKED_VEH_ENTER_SPEED_MPS: f32 = 0.20;
pub const PARKED_VEH_ENTER_DRIFT_M: f32 = 0.12;
pub const PARKED_VEH_ENTER_YAW_DEG: f32 = 0.5;
pub const PARKED_VEH_WAKE_SPEED_MPS: f32 = 0.30;
pub const PARKED_VEH_WAKE_DRIFT_M: f32 = 0.15;
pub const PARKED_VEH_WAKE_YAW_DEG: f32 = 1.0;

/// Evaluates whether a remote vehicle should remain in its zero-velocity stationary settle hold
/// using hysteresis (prevents parked vehicles from jittering forwards & backwards in place).
#[inline]
pub fn update_stationary_vehicle_settle(
    was_settled: bool,
    drift_m: f32,
    speed_mps: f32,
    yaw_delta_deg: f32,
) -> bool {
    if !drift_m.is_finite() || !speed_mps.is_finite() || !yaw_delta_deg.is_finite() {
        return false;
    }
    let abs_yaw = if yaw_delta_deg < 0.0 {
        -yaw_delta_deg
    } else {
        yaw_delta_deg
    };
    if was_settled {
        !(drift_m > PARKED_VEH_WAKE_DRIFT_M
            || speed_mps > PARKED_VEH_WAKE_SPEED_MPS
            || abs_yaw > PARKED_VEH_WAKE_YAW_DEG)
    } else {
        drift_m < PARKED_VEH_ENTER_DRIFT_M
            && speed_mps < PARKED_VEH_ENTER_SPEED_MPS
            && abs_yaw < PARKED_VEH_ENTER_YAW_DEG
    }
}

/// On-foot remote ped stationary deadzone enter/wake hysteresis thresholds (eliminates idle shuffling/micro-drift).
pub const IDLE_PED_ENTER_DRIFT_M: f32 = 0.05;
pub const IDLE_PED_ENTER_SPEED_MPS: f32 = 0.10;
pub const IDLE_PED_ENTER_YAW_DEG: f32 = 1.2;
pub const IDLE_PED_WAKE_DRIFT_M: f32 = 0.08;
pub const IDLE_PED_WAKE_SPEED_MPS: f32 = 0.18;
pub const IDLE_PED_WAKE_YAW_DEG: f32 = 2.5;

/// Hysteresis state machine for on-foot remote ped stationary settle (zero standing micro-jitter).
#[inline]
pub fn update_stationary_ped_settle(
    was_settled: bool,
    drift_m: f32,
    speed_mps: f32,
    abs_yaw_delta_deg: f32,
) -> bool {
    if !drift_m.is_finite() || !speed_mps.is_finite() || !abs_yaw_delta_deg.is_finite() {
        return false;
    }
    let abs_yaw = abs_yaw_delta_deg.abs();
    if was_settled {
        !(drift_m > IDLE_PED_WAKE_DRIFT_M
            || speed_mps > IDLE_PED_WAKE_SPEED_MPS
            || abs_yaw > IDLE_PED_WAKE_YAW_DEG)
    } else {
        drift_m < IDLE_PED_ENTER_DRIFT_M
            && speed_mps < IDLE_PED_ENTER_SPEED_MPS
            && abs_yaw < IDLE_PED_ENTER_YAW_DEG
    }
}

/// Wave 10 distance-tiered `PKT_STATE` transmit pacing interval (ms) per remote peer:
/// - `< 35 m`: `25 ms` (`40 Hz`) for razor-sharp close-quarters combat & tandem driving
/// - `35..=150 m`: `33 ms` (`30 Hz`) for mid-range visibility
/// - `150..=260 m`: `66 ms` (`15 Hz`) near bubble edge
/// - `> 260 m`: `250 ms` (`4 Hz`) out-of-bubble compass/map tracking (-87% bandwidth!)
#[inline]
pub fn distance_tiered_tx_interval_ms(dist_m: f32) -> u64 {
    if !dist_m.is_finite() || dist_m < 0.0 {
        33
    } else if dist_m < 35.0 {
        25
    } else if dist_m <= 150.0 {
        33
    } else if dist_m <= 260.0 {
        66
    } else {
        250
    }
}

/// Critically-damped smooth position convergence toward `target_pos` (hard snaps ONLY when error `> max_snap_m`).
pub fn spring_converge_pos(
    cur_pos: [f32; 3],
    target_pos: [f32; 3],
    target_vel: [f32; 3],
    dt_s: f32,
    max_snap_m: f32,
) -> [f32; 3] {
    let delta = vec3_sub(target_pos, cur_pos);
    let err_m = vec3_len(delta);
    let snap_cap = if max_snap_m.is_finite() && max_snap_m > 0.5 {
        max_snap_m
    } else {
        SPRING_CONVERGE_MAX_DRIFT_M
    };
    if !err_m.is_finite() || err_m > snap_cap {
        return target_pos;
    }
    if err_m < 0.005 {
        return target_pos;
    }
    let dt = dt_s.clamp(0.001, 0.1);
    // Smooth exponential convergence factor `1 - exp(-k * dt)` approximated cleanly in `#![no_std]`
    // via Padé / rational decay `x / (1 + x)` where `x = k * dt` (monotone, strictly in `(0, 1)`).
    let k = if err_m > 4.0 { 12.0 } else { 9.5 };
    let x = k * dt;
    let alpha = (x / (1.0 + x)).clamp(0.04, 0.55);
    // Zero-steady-state-lag velocity feedforward: because `target_pos` advances by `target_vel * dt`
    // each frame, feeding `target_vel * dt * (1 - alpha)` when trailing (`dot(delta, vel) > 0`)
    // cancels highway velocity lag exactly (`e_n = (1 - alpha) * e_{n-1}`) without ever overshooting!
    let ff = if vec3_dot(delta, target_vel) > 0.0 {
        vec3_scale(target_vel, dt * (1.0 - alpha))
    } else {
        [0.0; 3]
    };
    let stepped = vec3_add(cur_pos, vec3_add(vec3_scale(delta, alpha), ff));
    // Clamp so feedforward never overshoots past `target_pos` along the error axis.
    if vec3_dist(stepped, target_pos) > err_m {
        vec3_add(cur_pos, vec3_scale(delta, alpha))
    } else {
        stepped
    }
}

/// Cubic Hermite spline interpolation with automatic linear fallback on sharp velocity spikes,
/// braking/impact velocity discontinuities, or teleports (zero wall/stop overshoot!).
fn hermite_or_lerp_pos(
    p0: [f32; 3],
    v0: [f32; 3],
    p1: [f32; 3],
    v1: [f32; 3],
    dt_s: f32,
    t: f32,
) -> [f32; 3] {
    let chord = vec3_dist(p0, p1);
    let max_vel = vec3_len(v0).max(vec3_len(v1));
    // Fall back to linear if span is degenerate, teleported, or tangent lengths exceed chord overshoot guard.
    if dt_s <= 1e-4 || dt_s > 0.5 || chord > 25.0 || (max_vel * dt_s > chord * 2.0 + 0.15) {
        return [
            p0[0] + (p1[0] - p0[0]) * t,
            p0[1] + (p1[1] - p0[1]) * t,
            p0[2] + (p1[2] - p0[2]) * t,
        ];
    }
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;

    let pad = chord * 0.25;
    let mut out = [0.0f32; 3];
    for i in 0..3 {
        let lo = p0[i].min(p1[i]) - pad;
        let hi = p0[i].max(p1[i]) + pad;
        let v = h00 * p0[i] + h10 * dt_s * v0[i] + h01 * p1[i] + h11 * dt_s * v1[i];
        out[i] = v.clamp(lo, hi);
    }
    out
}

/// Orthonormal world-space camera basis for off-screen friend compass projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraBasis {
    pub pos: [f32; 3],
    pub right: [f32; 3],
    pub fwd: [f32; 3],
    pub up: [f32; 3],
    pub vfov_deg: f32,
}

impl Default for CameraBasis {
    fn default() -> Self {
        Self {
            pos: [0.0; 3],
            right: [1.0, 0.0, 0.0],
            fwd: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            vfov_deg: 60.0,
        }
    }
}

/// Projected 2D HUD / screen-edge compass marker coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompassProjection {
    pub on_screen: bool,
    pub screen_x: f32,
    pub screen_y: f32,
    /// Angle in radians in screen space (`+X` right, `+Y` down) pointing toward the off-screen friend.
    pub arrow_angle_rad: f32,
    pub distance_m: f32,
}

impl CompassProjection {
    /// Formats a compact HUD compass label such as `"Alex • 185m"` or `"Alex • 1.4km"`.
    pub fn format_label(&self, name: &str) -> String {
        let clean = name.trim();
        let display = if clean.is_empty() { "Peer" } else { clean };
        let dist = if self.distance_m.is_finite() && self.distance_m >= 0.0 {
            self.distance_m
        } else {
            0.0
        };
        if dist >= 1000.0 {
            let tenths = roundf((dist / 1000.0) * 10.0) as u32;
            let whole = tenths / 10;
            let frac = tenths % 10;
            format!("{display} \u{2022} {whole}.{frac}km")
        } else {
            let meters = roundf(dist) as u32;
            format!("{display} \u{2022} {meters}m")
        }
    }
}

/// Projects any 3D friend coordinate into either on-screen HUD space or clamped viewport-edge compass arrows.
#[derive(Clone, Copy, Debug)]
pub struct OffscreenCompassProjector {
    pub width: f32,
    pub height: f32,
    pub edge_margin_px: f32,
}

impl OffscreenCompassProjector {
    #[inline]
    pub const fn new(width: f32, height: f32, edge_margin_px: f32) -> Self {
        Self {
            width,
            height,
            edge_margin_px,
        }
    }

    /// Projects `target_world_pos` relative to `cam` into viewport coordinates (`(0,0)` top-left).
    pub fn project(&self, cam: &CameraBasis, target_world_pos: [f32; 3]) -> CompassProjection {
        let w = self.width.max(2.0);
        let h = self.height.max(2.0);
        let cx_scr = w * 0.5;
        let cy_scr = h * 0.5;
        let margin = self
            .edge_margin_px
            .clamp(0.0, (w.min(h) * 0.5 - 1.0).max(0.0));
        let half_w = (cx_scr - margin).max(1.0);
        let half_h = (cy_scr - margin).max(1.0);

        let delta = vec3_sub(target_world_pos, cam.pos);
        let distance_m = vec3_len(delta);

        let rx = vec3_dot(delta, cam.right);
        let uy = vec3_dot(delta, cam.up);
        let fz = vec3_dot(delta, cam.fwd);

        let vfov_rad = cam.vfov_deg.clamp(10.0, 150.0) * DEG_TO_RAD;
        let tan_half_v = tanf(vfov_rad * 0.5).max(1e-4);
        let aspect = w / h;
        let tan_half_h = (tan_half_v * aspect).max(1e-4);

        if fz > 0.05 {
            let ndc_x = rx / (fz * tan_half_h);
            let ndc_y = uy / (fz * tan_half_v);
            let sx = cx_scr + ndc_x * cx_scr;
            let sy = cy_scr - ndc_y * cy_scr;
            if sx >= margin && sx <= w - margin && sy >= margin && sy <= h - margin {
                let angle = atan2f(sy - cy_scr, sx - cx_scr);
                return CompassProjection {
                    on_screen: true,
                    screen_x: sx,
                    screen_y: sy,
                    arrow_angle_rad: angle,
                    distance_m,
                };
            }
        }

        // Off-screen or behind camera: compute screen-space direction vector from center.
        // Screen +X is camera +right; screen +Y is camera -up.
        let mut dir_x = rx / tan_half_h;
        let mut dir_y = -(uy / tan_half_v);
        if dir_x.abs() < 1e-5 && dir_y.abs() < 1e-5 {
            // Directly behind camera center -> anchor cleanly to bottom center edge.
            dir_x = 0.0;
            dir_y = 1.0;
        }

        let scale_x = if dir_x.abs() > 1e-6 {
            half_w / dir_x.abs()
        } else {
            f32::INFINITY
        };
        let scale_y = if dir_y.abs() > 1e-6 {
            half_h / dir_y.abs()
        } else {
            f32::INFINITY
        };
        let s = scale_x.min(scale_y);
        let screen_x = (cx_scr + dir_x * s).clamp(margin, w - margin);
        let screen_y = (cy_scr + dir_y * s).clamp(margin, h - margin);
        let arrow_angle_rad = atan2f(dir_y, dir_x);

        CompassProjection {
            on_screen: false,
            screen_x,
            screen_y,
            arrow_angle_rad,
            distance_m,
        }
    }
}

/// Input racer telemetry for `RaceStandingsCalculator`.
#[derive(Clone, Debug, PartialEq)]
pub struct RacePeerProgress {
    pub peer_id: u32,
    pub name: String,
    pub finished: bool,
    pub elapsed_ms: u32,
    pub dist_to_finish_m: f32,
}

/// Ranked racer standing output.
#[derive(Clone, Debug, PartialEq)]
pub struct RaceStanding {
    pub rank: u8,
    pub peer_id: u32,
    pub name: String,
    pub finished: bool,
    pub elapsed_ms: u32,
    pub dist_to_finish_m: f32,
}

/// Deterministic standings ranker: finished peers first (lowest `elapsed_ms`), then remaining peers
/// by shortest `dist_to_finish_m` (tie-broken by `peer_id`).
pub struct RaceStandingsCalculator;

impl RaceStandingsCalculator {
    pub fn rank(entries: &[RacePeerProgress]) -> Vec<RaceStanding> {
        let mut sorted: Vec<&RacePeerProgress> = entries.iter().collect();
        sorted.sort_by(|a, b| match (a.finished, b.finished) {
            (true, false) => core::cmp::Ordering::Less,
            (false, true) => core::cmp::Ordering::Greater,
            (true, true) => a
                .elapsed_ms
                .cmp(&b.elapsed_ms)
                .then_with(|| a.peer_id.cmp(&b.peer_id)),
            (false, false) => {
                let da = if a.dist_to_finish_m.is_finite() {
                    a.dist_to_finish_m
                } else {
                    f32::INFINITY
                };
                let db = if b.dist_to_finish_m.is_finite() {
                    b.dist_to_finish_m
                } else {
                    f32::INFINITY
                };
                da.total_cmp(&db).then_with(|| a.peer_id.cmp(&b.peer_id))
            }
        });

        sorted
            .into_iter()
            .enumerate()
            .map(|(idx, e)| RaceStanding {
                rank: (idx + 1).min(255) as u8,
                peer_id: e.peer_id,
                name: e.name.clone(),
                finished: e.finished,
                elapsed_ms: e.elapsed_ms,
                dist_to_finish_m: e.dist_to_finish_m,
            })
            .collect()
    }
}

/// Change-driven sequence, bounded retransmission & optional low-rate late-join heartbeat helper
/// for `PKT_STATE_BAG` (zero idle spam while ensuring late-joiners & packet-loss victims converge!).
#[derive(Clone, Debug, Default)]
pub struct StateBagTracker {
    last_digest: u64,
    bag_seq: u16,
    retransmits_left: u8,
    last_tx_ms: u32,
    retransmit_interval_ms: u32,
    force_resync: bool,
}

impl StateBagTracker {
    #[inline]
    pub const fn new(retransmit_interval_ms: u32) -> Self {
        Self {
            last_digest: 0,
            bag_seq: 0,
            retransmits_left: 0,
            last_tx_ms: 0,
            retransmit_interval_ms,
            force_resync: false,
        }
    }

    /// FNV-1a 64-bit hash of encoded bag bytes to detect changes without retaining full payloads.
    pub fn digest_bytes(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// Schedules an immediate monotonic resync (bumping `bag_seq` without resetting it back to `0`)
    /// so newly joined peers immediately receive the full appearance/outfit/vehicle snapshot while
    /// already-synced peers stay monotonically ordered.
    #[inline]
    pub fn trigger_resync(&mut self, retransmit_count: u8) {
        self.force_resync = true;
        if retransmit_count > self.retransmits_left {
            self.retransmits_left = retransmit_count;
        }
    }

    /// Marks the bag dirty when `payload_digest` changes; returns `Some((bag_seq, is_retransmit))`
    /// whenever a transmission is due at `now_ms`.
    pub fn poll_transmit(
        &mut self,
        payload_digest: u64,
        now_ms: u32,
        retransmit_count: u8,
    ) -> Option<(u16, bool)> {
        self.poll_transmit_with_heartbeat(payload_digest, now_ms, retransmit_count, 0)
    }

    /// Like [`Self::poll_transmit`], plus an optional low-rate periodic full-snapshot heartbeat
    /// (`heartbeat_interval_ms > 0`) that re-sends the current `bag_seq` so late-joining peers or
    /// peers returning from out-of-range self-heal remote skins/outfits/mods automatically while
    /// already-synced peers deduplicate it at zero CPU cost.
    pub fn poll_transmit_with_heartbeat(
        &mut self,
        payload_digest: u64,
        now_ms: u32,
        retransmit_count: u8,
        heartbeat_interval_ms: u32,
    ) -> Option<(u16, bool)> {
        if payload_digest != self.last_digest || self.force_resync || self.bag_seq == 0 {
            self.last_digest = payload_digest;
            self.force_resync = false;
            self.bag_seq = self.bag_seq.wrapping_add(1).max(1);
            self.retransmits_left = retransmit_count;
            self.last_tx_ms = now_ms;
            return Some((self.bag_seq, false));
        }
        if self.retransmits_left > 0
            && now_ms.wrapping_sub(self.last_tx_ms) >= self.retransmit_interval_ms
        {
            self.retransmits_left -= 1;
            self.last_tx_ms = now_ms;
            return Some((self.bag_seq, true));
        }
        if heartbeat_interval_ms > 0
            && now_ms.wrapping_sub(self.last_tx_ms) >= heartbeat_interval_ms
        {
            self.last_tx_ms = now_ms;
            return Some((self.bag_seq, true));
        }
        None
    }

    #[inline]
    pub const fn current_seq(&self) -> u16 {
        self.bag_seq
    }

    #[inline]
    pub const fn last_digest(&self) -> u64 {
        self.last_digest
    }
}

/// Position delta threshold (meters) below which a parked vehicle is treated as unchanged.
pub const WORLD_SYNC_DELTA_POS_M: f32 = 0.12;

/// Tighter position delta threshold (meters) for pedestrians (`!is_veh`) so walking ambient NPCs
/// (~1.1 m/s -> ~0.11 m per 10 Hz tick) do not skip alternating ticks and fall into slide-walking.
pub const WORLD_SYNC_PED_DELTA_POS_M: f32 = 0.06;

/// Heading delta threshold (degrees) below which a stationary entity's rotation is treated as unchanged.
pub const WORLD_SYNC_DELTA_HDG_DEG: f32 = 2.5;

/// Velocity delta threshold (m/s) below which a stationary entity's velocity is treated as unchanged.
pub const WORLD_SYNC_DELTA_VEL_MPS: f32 = 0.25;

/// Default stationary entity keepalive refresh interval (`600 ms`, ~1.67 Hz — stays safely inside
/// `120`-tick client retention windows even at 180 FPS while cutting parked/idle bandwidth by >80%).
pub const WORLD_SYNC_DEFAULT_KEEPALIVE_MS: u32 = 600;

#[derive(Clone, Copy, Debug)]
struct WorldSyncDeltaEntry {
    net_id: u32,
    is_veh: bool,
    model_hash: u64,
    pos: [f32; 3],
    heading_deg: f32,
    vel: [f32; 3],
    flags: u8,
    last_tx_ms: u32,
}

/// Host-side delta/change-gating filter for `PKT_WORLD_SYNC` traffic & NPCs.
///
/// Transmits moving/new/changed entities immediately at full cadence while throttling stationary
/// parked vehicles and idle NPCs down to a lightweight keepalive heartbeat (`600 ms`), slashing
/// idle/mixed proximity bandwidth and client main-thread entity churn with zero wire changes.
#[derive(Clone, Debug)]
pub struct WorldSyncDeltaFilter {
    entries: Vec<WorldSyncDeltaEntry>,
    last_veh_cap: usize,
    last_npc_cap: usize,
    has_sent_any: bool,
    had_non_empty: bool,
    keepalive_ms: u32,
    packets_sent: u64,
    packets_skipped: u64,
    entities_sent: u64,
    entities_skipped: u64,
}

impl Default for WorldSyncDeltaFilter {
    fn default() -> Self {
        Self::new(WORLD_SYNC_DEFAULT_KEEPALIVE_MS)
    }
}

impl WorldSyncDeltaFilter {
    pub const fn new(keepalive_ms: u32) -> Self {
        Self {
            entries: Vec::new(),
            last_veh_cap: 0,
            last_npc_cap: 0,
            has_sent_any: false,
            had_non_empty: false,
            keepalive_ms,
            packets_sent: 0,
            packets_skipped: 0,
            entities_sent: 0,
            entities_skipped: 0,
        }
    }

    /// Clears tracked state so the next `filter_delta` emits a complete keyframe (e.g. when a new
    /// peer enters proximity or a session restarts).
    pub fn reset(&mut self) {
        self.entries.clear();
        self.has_sent_any = false;
        self.had_non_empty = false;
    }

    #[inline]
    pub const fn packets_sent(&self) -> u64 {
        self.packets_sent
    }

    #[inline]
    pub const fn packets_skipped(&self) -> u64 {
        self.packets_skipped
    }

    #[inline]
    pub const fn entities_sent(&self) -> u64 {
        self.entities_sent
    }

    #[inline]
    pub const fn entities_skipped(&self) -> u64 {
        self.entities_skipped
    }

    /// Filters `(vehs, peds)` (default `12` vehs + up to `npc_cap` peds) down to only newly seen,
    /// changed, or keepalive-due entities at `now_ms`.
    ///
    /// Returns `None` when nothing needs transmission (0 bytes on the wire!).
    pub fn filter_delta(
        &mut self,
        vehs: &[WorldSyncEntity],
        peds: &[WorldSyncEntity],
        npc_cap: usize,
        now_ms: u32,
    ) -> Option<(Vec<WorldSyncEntity>, Vec<WorldSyncEntity>)> {
        self.filter_delta_with_caps(vehs, peds, 12, npc_cap, now_ms)
    }

    /// `v4.1.0` (`#1376`): Filters `(vehs, peds)` using explicit configurable `(veh_cap, npc_cap)`
    /// up to `64` vehicles + `64` NPCs (`<= 128` total, chunked across `1..=4` MTU-safe packets).
    pub fn filter_delta_with_caps(
        &mut self,
        vehs: &[WorldSyncEntity],
        peds: &[WorldSyncEntity],
        veh_cap: usize,
        npc_cap: usize,
        now_ms: u32,
    ) -> Option<(Vec<WorldSyncEntity>, Vec<WorldSyncEntity>)> {
        // Deduplicate & strictly prioritize `WORLD_ENT_FLAG_MISSION` vehicles/peds ahead of ambient!
        let max_vehs = veh_cap.min(crate::mycp::WORLD_SYNC_MAX_VEHS);
        let mut all_vehs: Vec<WorldSyncEntity> = Vec::with_capacity(vehs.len());
        for &v in vehs {
            if let Some(slot) = all_vehs.iter_mut().find(|x| x.net_id == v.net_id) {
                let merged_flags = slot.flags | v.flags;
                *slot = v;
                slot.flags = merged_flags;
            } else {
                all_vehs.push(v);
            }
        }
        all_vehs.sort_by_key(|v| !v.is_mission());
        all_vehs.truncate(max_vehs);
        let dedup_vehs = all_vehs;

        let max_peds = npc_cap
            .min(crate::mycp::WORLD_SYNC_MAX_PEDS)
            .min(crate::mycp::WORLD_SYNC_MAX_TOTAL.saturating_sub(dedup_vehs.len()));
        let mut all_peds: Vec<WorldSyncEntity> = Vec::with_capacity(peds.len());
        for &p in peds {
            if let Some(slot) = all_peds.iter_mut().find(|x| x.net_id == p.net_id) {
                let merged_flags = slot.flags | p.flags;
                *slot = p;
                slot.flags = merged_flags;
            } else {
                all_peds.push(p);
            }
        }
        all_peds.sort_by_key(|p| !p.is_mission());
        all_peds.truncate(max_peds);
        let dedup_peds = all_peds;
        let cap_changed = !self.has_sent_any
            || self.last_veh_cap != max_vehs
            || self.last_npc_cap != npc_cap;

        // Drop tracked entries that left the Host's proximity bubble so they aren't remembered forever.
        self.entries.retain(|prev| {
            if prev.is_veh {
                dedup_vehs.iter().any(|v| v.net_id == prev.net_id)
            } else {
                dedup_peds.iter().any(|p| p.net_id == prev.net_id)
            }
        });

        let mut out_vehs = Vec::new();
        let mut out_peds = Vec::new();

        for e in dedup_vehs.iter().chain(dedup_peds.iter()) {
            let dirty = if let Some(prev) = self
                .entries
                .iter_mut()
                .find(|x| x.is_veh == e.is_veh && x.net_id == e.net_id)
            {
                let pos_thresh = if e.is_veh {
                    WORLD_SYNC_DELTA_POS_M
                } else {
                    WORLD_SYNC_PED_DELTA_POS_M
                };
                let moved = prev.model_hash != e.model_hash
                    || prev.flags != e.flags
                    || vec3_dist(prev.pos, e.pos) >= pos_thresh
                    || shortest_angle_delta_deg(prev.heading_deg, e.heading_deg).abs()
                        >= WORLD_SYNC_DELTA_HDG_DEG
                    || vec3_dist(prev.vel, e.vel) >= WORLD_SYNC_DELTA_VEL_MPS
                    || (self.keepalive_ms > 0
                        && now_ms.wrapping_sub(prev.last_tx_ms) >= self.keepalive_ms);
                if moved {
                    prev.model_hash = e.model_hash;
                    prev.pos = e.pos;
                    prev.heading_deg = e.heading_deg;
                    prev.vel = e.vel;
                    prev.flags = e.flags;
                    prev.last_tx_ms = now_ms;
                }
                moved
            } else {
                self.entries.push(WorldSyncDeltaEntry {
                    net_id: e.net_id,
                    is_veh: e.is_veh,
                    model_hash: e.model_hash,
                    pos: e.pos,
                    heading_deg: e.heading_deg,
                    vel: e.vel,
                    flags: e.flags,
                    last_tx_ms: now_ms,
                });
                true
            };
            if dirty {
                if e.is_veh {
                    out_vehs.push(*e);
                } else {
                    out_peds.push(*e);
                }
            } else {
                self.entities_skipped = self.entities_skipped.saturating_add(1);
            }
        }

        let current_non_empty = !dedup_vehs.is_empty() || !dedup_peds.is_empty();
        let need_empty_sync = !self.has_sent_any
            || (cap_changed && !current_non_empty)
            || (self.had_non_empty && !current_non_empty);
        if !out_vehs.is_empty() || !out_peds.is_empty() || need_empty_sync {
            self.has_sent_any = true;
            self.last_veh_cap = max_vehs;
            self.last_npc_cap = npc_cap;
            self.had_non_empty = current_non_empty;
            self.packets_sent = self.packets_sent.saturating_add(1);
            self.entities_sent = self
                .entities_sent
                .saturating_add((out_vehs.len() + out_peds.len()) as u64);
            Some((out_vehs, out_peds))
        } else {
            self.last_veh_cap = max_vehs;
            self.last_npc_cap = npc_cap;
            self.packets_skipped = self.packets_skipped.saturating_add(1);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sender_clock_mapper_preserves_spacing_across_relay_bursts() {
        let mut mapper = SenderClockMapper::new();
        // Establish baseline: sender t=1000 arrives at local t=5050 (offset +4050).
        let s0 = mapper.map_timestamp(1000, 5050);
        assert_eq!(s0, 5050);

        // Three 33 ms packets arrive together in ONE relay burst at local t=5160!
        let s1 = mapper.map_timestamp(1033, 5160);
        let s2 = mapper.map_timestamp(1066, 5160);
        let s3 = mapper.map_timestamp(1099, 5160);

        // Must preserve ~33 ms monotonic spacing instead of collapsing onto 5160!
        let dt12 = stamp_diff_ms(s2, s1);
        let dt23 = stamp_diff_ms(s3, s2);
        assert!((30..=36).contains(&dt12), "burst dt12={dt12} ({s1}->{s2})");
        assert!((30..=36).contains(&dt23), "burst dt23={dt23} ({s2}->{s3})");

        // Out-of-order late packet maps into its historical slot without perturbing offset.
        let late = mapper.map_timestamp(1050, 5170);
        assert!(stamp_after(late, s1) && stamp_after(s2, late));

        // Legacy sender with tx_stamp_ms == 0 falls back cleanly to local_rx_ms.
        assert_eq!(mapper.map_timestamp(0, 7777), 7777);

        // Major clock jump (>1500 ms) re-anchors cleanly.
        let jumped = mapper.map_timestamp(90_000, 5200);
        assert_eq!(jumped, 5200);

        // u32 wraparound across u32::MAX -> 0 preserves spacing seamlessly.
        let mut wrap_m = SenderClockMapper::new();
        let w0 = wrap_m.map_timestamp(u32::MAX - 20, 1000);
        let w1 = wrap_m.map_timestamp(12, 1033);
        assert_eq!(stamp_diff_ms(w1, w0), 33);
    }

    #[test]
    fn v426_ped_delta_threshold_and_high_speed_spring_extrapolation() {
        // 1. WorldSyncDeltaFilter uses 0.06 m for peds (!is_veh) vs 0.12 m for vehicles (is_veh).
        let mut f = WorldSyncDeltaFilter::new(600);
        let v0 = WorldSyncEntity {
            net_id: 1,
            is_veh: true,
            model_hash: 0x1111,
            pos: [10.0, 20.0, 5.0],
            heading_deg: 0.0,
            vel: [0.0; 3],
            flags: 0,
        };
        let p0 = WorldSyncEntity {
            net_id: 2,
            is_veh: false,
            model_hash: 0x2222,
            pos: [10.0, 20.0, 5.0],
            heading_deg: 0.0,
            vel: [0.8, 0.0, 0.0],
            flags: 0,
        };
        let init = f.filter_delta(&[v0], &[p0], 16, 1_000).expect("initial keyframe");
        assert_eq!(init.0.len(), 1);
        assert_eq!(init.1.len(), 1);

        // Move BOTH by 0.08 m (between 0.06 m and 0.12 m): ped MUST transmit, vehicle MUST skip!
        let mut v1 = v0;
        v1.pos[0] += 0.08;
        let mut p1 = p0;
        p1.pos[0] += 0.08;
        let step = f.filter_delta(&[v1], &[p1], 16, 1_100).expect("ped must emit");
        assert!(step.0.is_empty(), "vehicle moved 0.08 m < 0.12 m must be skipped");
        assert_eq!(step.1.len(), 1, "ped moved 0.08 m >= 0.06 m must emit");

        // 2. compute_spring_correction_ex honors custom max_snap_m (28 m) & speed-scaled vel_blend_max!
        let target = EvaluatedPose {
            pos: [50.0, 0.0, 10.0],
            vel: [50.0, 0.0, 0.0], // 180 km/h
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            rot_quat: Quat::IDENTITY,
            extrapolated_ms: 0,
        };
        // At 50 m/s: vel_blend_max = (2.5 + 4.0) = 6.5 m -> 5.0 m drift MUST stay VelocityBlend!
        let mode_5m = SnapshotJitterBuffer::<8>::compute_spring_correction_ex(
            [45.0, 0.0, 10.0],
            [48.0, 0.0, 0.0],
            &target,
            1.0 / 60.0,
            28.0,
            50.0,
        );
        assert!(
            matches!(mode_5m, CorrectionMode::VelocityBlend(_)),
            "5 m drift at 50 m/s must stay VelocityBlend (got {mode_5m:?})"
        );
        // 20 m drift inside 28 m passenger grace -> SmoothLerp (NOT HardSnap!)
        let mode_20m = SnapshotJitterBuffer::<8>::compute_spring_correction_ex(
            [30.0, 0.0, 10.0],
            [48.0, 0.0, 0.0],
            &target,
            1.0 / 60.0,
            28.0,
            50.0,
        );
        assert!(
            matches!(mode_20m, CorrectionMode::SmoothLerp(_)),
            "20 m drift inside 28 m grace must stay SmoothLerp (got {mode_20m:?})"
        );
        // 30 m drift exceeds 28 m grace -> HardSnap!
        let mode_30m = SnapshotJitterBuffer::<8>::compute_spring_correction_ex(
            [20.0, 0.0, 10.0],
            [48.0, 0.0, 0.0],
            &target,
            1.0 / 60.0,
            28.0,
            50.0,
        );
        assert!(matches!(mode_30m, CorrectionMode::HardSnap(_)));
        // Legacy compute_spring_correction keeps 2.5 m / 12.0 m contract unchanged.
        let legacy_5m = SnapshotJitterBuffer::<8>::compute_spring_correction(
            [45.0, 0.0, 10.0],
            [48.0, 0.0, 0.0],
            &target,
            1.0 / 60.0,
        );
        assert!(matches!(legacy_5m, CorrectionMode::SmoothLerp(_)));

        // 3. Fast straight-line extrapolation preserves >= 0.85 velocity factor for first 120 ms!
        let mut jb = SnapshotJitterBuffer::<8>::with_tuning(60, DEFAULT_HIGH_LATENCY_MAX_EXTRAP_MS);
        jb.push(PoseSnapshot {
            stamp_ms: 967,
            pos: [-1.32, 0.0, 10.0],
            vel: [40.0, 0.0, 0.0],
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            yaw_rate_deg_s: 2.0,
        });
        jb.push(PoseSnapshot {
            stamp_ms: 1_000,
            pos: [0.0, 0.0, 10.0],
            vel: [40.0, 0.0, 0.0],
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            yaw_rate_deg_s: 2.0,
        });
        let ex_100 = jb.sample_with_delay(1_160, 60).expect("100 ms extrap");
        assert_eq!(ex_100.extrapolated_ms, 100);
        assert!(
            ex_100.vel[0] >= 40.0 * 0.85,
            "100 ms high-speed extrap must stay >= 85% vel (got {})",
            ex_100.vel[0]
        );
        let ex_180 = jb.sample_with_delay(1_240, 60).expect("180 ms extrap");
        assert_eq!(ex_180.extrapolated_ms, 180);
        assert!(
            ex_180.vel[0] <= 40.0 * 0.50,
            "180 ms tail extrap must damp cleanly (got {})",
            ex_180.vel[0]
        );
    }

    #[test]
    fn quat_to_basis_axes_matches_euler_zxy_and_is_orthonormal() {
        let (r0, f0, u0) = quat_to_basis_axes(Quat::IDENTITY);
        assert!((r0[0] - 1.0).abs() < 1e-5 && (f0[1] - 1.0).abs() < 1e-5 && (u0[2] - 1.0).abs() < 1e-5);

        let q = Quat::from_euler_zxy_deg(125.0, 14.0, -9.0);
        let (r, f, u) = quat_to_basis_axes(q);
        // Unit length & mutually orthogonal.
        assert!((vec3_len(r) - 1.0).abs() < 1e-4);
        assert!((vec3_len(f) - 1.0).abs() < 1e-4);
        assert!((vec3_len(u) - 1.0).abs() < 1e-4);
        assert!(vec3_dot(r, f).abs() < 1e-4);
        assert!(vec3_dot(r, u).abs() < 1e-4);
        assert!(vec3_dot(f, u).abs() < 1e-4);

        // Verify Euler extraction signs match RAGE basis convention (`extract_yaw_pitch_roll_from_basis`).
        let yaw = atan2f(-f[0], f[1]) * crate::math_core::RAD_TO_DEG;
        let pitch = crate::math_core::asinf(f[2]) * crate::math_core::RAD_TO_DEG;
        let roll = atan2f(-r[2], u[2]) * crate::math_core::RAD_TO_DEG;
        assert!((yaw - 125.0).abs() < 0.2, "yaw={yaw}");
        assert!((pitch - 14.0).abs() < 0.2, "pitch={pitch}");
        assert!((roll - (-9.0)).abs() < 0.2, "roll={roll}");
    }

    #[test]
    fn world_sync_delta_filter_deduplicates_duplicate_net_ids() {
        let mut filter = WorldSyncDeltaFilter::new(600);
        let vehs = [
            WorldSyncEntity {
                net_id: 42,
                is_veh: true,
                model_hash: 0x1111,
                pos: [10.0, 20.0, 5.0],
                heading_deg: 0.0,
                vel: [0.0; 3],
                flags: 0,
            },
            WorldSyncEntity {
                net_id: 42,
                is_veh: true,
                model_hash: 0x1111,
                pos: [12.0, 20.0, 5.0], // latest pose for same net_id
                heading_deg: 15.0,
                vel: [2.0, 0.0, 0.0],
                flags: 0,
            },
            WorldSyncEntity {
                net_id: 77,
                is_veh: true,
                model_hash: 0x2222,
                pos: [30.0, 40.0, 5.0],
                heading_deg: 90.0,
                vel: [0.0; 3],
                flags: 0,
            },
        ];
        let peds = [
            WorldSyncEntity {
                net_id: 9,
                is_veh: false,
                model_hash: 0x3333,
                pos: [1.0, 2.0, 3.0],
                heading_deg: 45.0,
                vel: [0.0; 3],
                flags: 0,
            },
            WorldSyncEntity {
                net_id: 9,
                is_veh: false,
                model_hash: 0x3333,
                pos: [1.5, 2.5, 3.0],
                heading_deg: 50.0,
                vel: [0.0; 3],
                flags: 0,
            },
        ];
        let (out_v, out_p) = filter
            .filter_delta(&vehs, &peds, 12, 1000)
            .expect("initial keyframe");
        assert_eq!(out_v.len(), 2, "duplicate vehicle net_id must be collapsed");
        assert_eq!(out_v[0].net_id, 42);
        assert!((out_v[0].pos[0] - 12.0).abs() < 1e-4, "must retain latest duplicate pose");
        assert_eq!(out_p.len(), 1, "duplicate ped net_id must be collapsed");
        assert!((out_p[0].pos[0] - 1.5).abs() < 1e-4);

        // Next tick with identical duplicate inputs within keepalive must emit None (0 wire traffic!).
        assert!(filter.filter_delta(&vehs, &peds, 12, 1100).is_none());
    }

    #[test]
    fn v428_extrapolation_exit_decays_smoothly_without_1frame_snapback() {
        let mut jb = SnapshotJitterBuffer::<8>::with_tuning(80, 180);
        // Peer moving along +X at 20 m/s, then abruptly brakes to a stop during a packet gap.
        jb.push(PoseSnapshot {
            stamp_ms: 1000,
            pos: [0.0, 0.0, 0.0],
            vel: [20.0, 0.0, 0.0],
            ..PoseSnapshot::default()
        });
        jb.push(PoseSnapshot {
            stamp_ms: 1050,
            pos: [1.0, 0.0, 0.0],
            vel: [20.0, 0.0, 0.0],
            ..PoseSnapshot::default()
        });
        // Render at 1230 ms -> target = 1150 ms -> extrapolates 100 ms past 1050 ms (~2.9 m).
        let extrap_pose = jb.sample_monotonic(1230, 80).expect("extrap pose");
        assert!(extrap_pose.extrapolated_ms > 0);
        assert!(extrap_pose.pos[0] > 2.2, "expected extrapolated x > 2.2, got {}", extrap_pose.pos[0]);

        // Delayed packet arrives showing peer stopped at x = 1.2 at t = 1200 ms.
        jb.push(PoseSnapshot {
            stamp_ms: 1200,
            pos: [1.2, 0.0, 0.0],
            vel: [0.0, 0.0, 0.0],
            ..PoseSnapshot::default()
        });
        // First recovery frame (dt = 16 ms): must NOT snap all the way back to ~1.2 in 1 frame!
        let rec1 = jb.sample_monotonic(1246, 80).expect("recovery frame 1");
        assert_eq!(rec1.extrapolated_ms, 0);
        assert!(jb.is_extrap_recovering(), "recovery blend must be active after exiting extrapolation");
        let step1 = (extrap_pose.pos[0] - rec1.pos[0]).abs();
        assert!(
            step1 < 0.75,
            "1-frame snapback too large: extrap={} -> rec1={} (step={})",
            extrap_pose.pos[0],
            rec1.pos[0],
            step1
        );

        // After ~180 ms of 16 ms frames, offset must have decayed cleanly to near true interpolated pos.
        let mut cur_t = 1246u32;
        let mut last_pos = rec1.pos;
        for _ in 0..12 {
            cur_t += 16;
            jb.push(PoseSnapshot {
                stamp_ms: cur_t,
                pos: [1.2, 0.0, 0.0],
                vel: [0.0, 0.0, 0.0],
                ..PoseSnapshot::default()
            });
            last_pos = jb.sample_monotonic(cur_t, 80).expect("converge").pos;
        }
        assert!(
            (last_pos[0] - 1.2).abs() < 0.15,
            "recovery must converge within ~190 ms, got x={}",
            last_pos[0]
        );
    }
}
