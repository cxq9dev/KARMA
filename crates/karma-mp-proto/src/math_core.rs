//! Pure `#![no_std]` floating-point and 3D rotation math primitives with zero external dependencies.

use core::f32::consts::{FRAC_PI_2, PI, TAU};

/// Degrees to radians scale factor.
pub const DEG_TO_RAD: f32 = PI / 180.0;
/// Radians to degrees scale factor.
pub const RAD_TO_DEG: f32 = 180.0 / PI;

/// Rounds `x` to the nearest integer value (ties away from zero), usable in `#![no_std]`.
#[inline]
pub fn roundf(x: f32) -> f32 {
    if !x.is_finite() {
        return x;
    }
    if x >= 0.0 {
        ((x + 0.5) as i64) as f32
    } else {
        ((x - 0.5) as i64) as f32
    }
}

/// Computes `sqrt(x)` using bit-level initial guess + 4 Newton-Raphson iterations (`< 1e-7` rel err).
#[inline]
pub fn sqrtf(x: f32) -> f32 {
    if x <= 0.0 {
        return if x == 0.0 { 0.0 } else { f32::NAN };
    }
    if !x.is_finite() {
        return x;
    }
    // Initial guess via IEEE-754 half-exponent scaling.
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1fc0_0000);
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    y
}

/// Computes `sin(x)` in radians using range reduction to `[-PI/2, PI/2]` and degree-9 polynomial.
#[inline]
pub fn sinf(x: f32) -> f32 {
    if !x.is_finite() {
        return f32::NAN;
    }
    // Reduce to [-PI, PI]
    let k = roundf(x / TAU);
    let mut r = x - k * TAU;
    // Reflect into [-PI/2, PI/2]
    if r > FRAC_PI_2 {
        r = PI - r;
    } else if r < -FRAC_PI_2 {
        r = -PI - r;
    }
    let r2 = r * r;
    // Taylor/minimax polynomial on [-PI/2, PI/2]
    let poly = 1.0
        + r2 * (-1.0 / 6.0
            + r2 * (1.0 / 120.0
                + r2 * (-1.0 / 5040.0 + r2 * (1.0 / 362_880.0 - r2 / 39_916_800.0))));
    r * poly
}

/// Computes `cos(x)` in radians.
#[inline]
pub fn cosf(x: f32) -> f32 {
    sinf(x + FRAC_PI_2)
}

/// Computes `tan(x)` in radians.
#[inline]
pub fn tanf(x: f32) -> f32 {
    let c = cosf(x);
    if c.abs() < 1e-7 {
        if sinf(x) >= 0.0 {
            1e7
        } else {
            -1e7
        }
    } else {
        sinf(x) / c
    }
}

/// Computes `atan(z)` for `|z| <= 1` using an accurate minimax polynomial (`< 1e-5` rad error).
#[inline]
fn atan_unit(z: f32) -> f32 {
    let z2 = z * z;
    z * (0.999_977_26
        + z2 * (-0.332_623_47
            + z2 * (0.193_543_46
                + z2 * (-0.116_432_87 + z2 * (0.052_653_32 - 0.011_721_20 * z2)))))
}

/// Computes `atan2(y, x)` in radians across all four quadrants.
#[inline]
pub fn atan2f(y: f32, x: f32) -> f32 {
    if !x.is_finite() || !y.is_finite() {
        return f32::NAN;
    }
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let ax = x.abs();
    let ay = y.abs();
    let base = if ax >= ay {
        atan_unit(ay / ax)
    } else {
        FRAC_PI_2 - atan_unit(ax / ay)
    };
    match (x < 0.0, y < 0.0) {
        (false, false) => base,
        (true, false) => PI - base,
        (true, true) => -(PI - base),
        (false, true) => -base,
    }
}

/// Computes `acos(x)` in radians for `x` clamped to `[-1, 1]`.
#[inline]
pub fn acosf(x: f32) -> f32 {
    let c = x.clamp(-1.0, 1.0);
    let s = sqrtf((1.0 - c * c).max(0.0));
    atan2f(s, c)
}

/// Computes `asin(x)` in radians for `x` clamped to `[-1, 1]`.
#[inline]
pub fn asinf(x: f32) -> f32 {
    let c = x.clamp(-1.0, 1.0);
    let d = sqrtf((1.0 - c * c).max(0.0));
    atan2f(c, d)
}

/// Wraps an angle in degrees into `[-180.0, 180.0)`.
#[inline]
pub fn wrap_angle_deg(deg: f32) -> f32 {
    if !deg.is_finite() {
        return 0.0;
    }
    let k = roundf(deg / 360.0);
    let mut r = deg - k * 360.0;
    if r >= 180.0 {
        r -= 360.0;
    } else if r < -180.0 {
        r += 360.0;
    }
    r
}

/// Shortest signed angular delta `b - a` in degrees within `[-180.0, 180.0)`.
#[inline]
pub fn shortest_angle_delta_deg(from_deg: f32, to_deg: f32) -> f32 {
    wrap_angle_deg(to_deg - from_deg)
}

/// Shortest-arc linear interpolation between two angles in degrees.
#[inline]
pub fn lerp_angle_deg(from_deg: f32, to_deg: f32, t: f32) -> f32 {
    let tc = t.clamp(0.0, 1.0);
    wrap_angle_deg(from_deg + shortest_angle_delta_deg(from_deg, to_deg) * tc)
}

/// 3D vector dot product.
#[inline]
pub fn vec3_dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// 3D vector subtraction `a - b`.
#[inline]
pub fn vec3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// 3D vector addition `a + b`.
#[inline]
pub fn vec3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// 3D vector scalar multiplication.
#[inline]
pub fn vec3_scale(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// 3D vector Euclidean length.
#[inline]
pub fn vec3_len(v: [f32; 3]) -> f32 {
    sqrtf(vec3_dot(v, v))
}

/// 3D Euclidean distance between `a` and `b`.
#[inline]
pub fn vec3_dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    vec3_len(vec3_sub(a, b))
}

/// Unit quaternion `(x, y, z, w)` for gimbal-free 3D vehicle and entity orientation slerp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    #[inline]
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    /// Constructs a normalized quaternion from Z-up intrinsic Euler angles `(yaw_z, pitch_x, roll_y)` in degrees.
    pub fn from_euler_zxy_deg(yaw_deg: f32, pitch_deg: f32, roll_deg: f32) -> Self {
        let hz = yaw_deg * DEG_TO_RAD * 0.5;
        let hx = pitch_deg * DEG_TO_RAD * 0.5;
        let hy = roll_deg * DEG_TO_RAD * 0.5;

        let (sz, cz) = (sinf(hz), cosf(hz));
        let (sx, cx) = (sinf(hx), cosf(hx));
        let (sy, cy) = (sinf(hy), cosf(hy));

        // q = qz * qx * qy
        let q = Self {
            x: cz * sx * cy - sz * cx * sy,
            y: cz * cx * sy + sz * sx * cy,
            z: sz * cx * cy + cz * sx * sy,
            w: cz * cx * cy - sz * sx * sy,
        };
        q.normalize()
    }

    /// Extracts Z-up `(yaw_deg, pitch_deg, roll_deg)` from a unit quaternion.
    pub fn to_euler_zxy_deg(self) -> (f32, f32, f32) {
        let q = self.normalize();
        // Rotation matrix entries for R = Rz(yaw) * Rx(pitch) * Ry(roll):
        // R[2][1] = sin(pitch)
        // R[0][1] = -sin(yaw)*cos(pitch), R[1][1] = cos(yaw)*cos(pitch)
        // R[2][0] = -cos(pitch)*sin(roll), R[2][2] = cos(pitch)*cos(roll)
        let sin_p = (2.0 * (q.y * q.z + q.w * q.x)).clamp(-1.0, 1.0);
        let pitch = asinf(sin_p);

        let yaw = atan2f(
            -2.0 * (q.x * q.y - q.w * q.z),
            1.0 - 2.0 * (q.x * q.x + q.z * q.z),
        );
        let roll = atan2f(
            -2.0 * (q.x * q.z - q.w * q.y),
            1.0 - 2.0 * (q.x * q.x + q.y * q.y),
        );
        (
            wrap_angle_deg(yaw * RAD_TO_DEG),
            wrap_angle_deg(pitch * RAD_TO_DEG),
            wrap_angle_deg(roll * RAD_TO_DEG),
        )
    }

    /// Dot product between two quaternions.
    #[inline]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w
    }

    /// Returns a unit-length quaternion, falling back to `IDENTITY` on degenerate inputs.
    #[inline]
    pub fn normalize(self) -> Self {
        let len_sq = self.dot(self);
        if !len_sq.is_finite() || len_sq <= 1e-12 {
            return Self::IDENTITY;
        }
        let inv = 1.0 / sqrtf(len_sq);
        Self {
            x: self.x * inv,
            y: self.y * inv,
            z: self.z * inv,
            w: self.w * inv,
        }
    }

    /// Shortest-arc spherical linear interpolation (`Slerp`) between `self` and `other`.
    pub fn slerp(self, mut other: Self, t: f32) -> Self {
        let tc = t.clamp(0.0, 1.0);
        let a = self.normalize();
        other = other.normalize();

        let mut d = a.dot(other);
        if d < 0.0 {
            d = -d;
            other = Self {
                x: -other.x,
                y: -other.y,
                z: -other.z,
                w: -other.w,
            };
        }
        if d > 0.9995 {
            // Nearly parallel: nlerp avoids sin(theta) division instability.
            return Self {
                x: a.x + (other.x - a.x) * tc,
                y: a.y + (other.y - a.y) * tc,
                z: a.z + (other.z - a.z) * tc,
                w: a.w + (other.w - a.w) * tc,
            }
            .normalize();
        }
        let theta = acosf(d.clamp(-1.0, 1.0));
        let sin_theta = sinf(theta);
        if sin_theta.abs() < 1e-6 {
            return a;
        }
        let w0 = sinf((1.0 - tc) * theta) / sin_theta;
        let w1 = sinf(tc * theta) / sin_theta;
        Self {
            x: a.x * w0 + other.x * w1,
            y: a.y * w0 + other.y * w1,
            z: a.z * w0 + other.z * w1,
            w: a.w * w0 + other.w * w1,
        }
        .normalize()
    }
}
