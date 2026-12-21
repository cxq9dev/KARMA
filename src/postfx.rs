//! Real Vision Hax & Color Grading Post-FX shared between D3D12 HLSL (`over.rs`)
//! and the offline CPU previewer (`karma-preview` + visual PNG tests).
//!
//! Includes a zero-dependency PNG backdrop loader (using `zlib-rs`) so offline
//! previews and shaders can be verified directly against captured DirectX 12 3D frames.

use std::path::Path;

/// 32-byte root-constant block passed to `over::record_postfx` (8 × 32-bit values).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostFxParams {
    /// 0=None, 1=NVG, 2=FLIR Thermal, 3=Retro 80s Neon, 4=Metro Golden Hour,
    /// 5=Miami Noir B&W, 6=Cyberpunk Magenta, 7=EMP Darken, 8=Drunk Warp.
    pub mode: u32,
    /// Filter blend strength `0.0..=1.0`.
    pub strength: f32,
    /// Exposure stops `-1.0..=1.5` (0.0 = neutral).
    pub exposure: f32,
    /// Contrast multiplier `0.5..=2.0` (1.0 = neutral).
    pub contrast: f32,
    /// Saturation multiplier `0.0..=2.0` (1.0 = neutral).
    pub saturation: f32,
    /// Elapsed seconds for animated NVG grain / Drunk warp.
    pub time_sec: f32,
    pub _pad0: f32,
    pub _pad1: f32,
}

impl Default for PostFxParams {
    fn default() -> Self {
        Self {
            mode: 0,
            strength: 0.75,
            exposure: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            time_sec: 0.0,
            _pad0: 0.0,
            _pad1: 0.0,
        }
    }
}

impl PostFxParams {
    #[inline]
    pub fn is_active(self) -> bool {
        self.mode != 0
            || self.exposure.abs() > 0.005
            || (self.contrast - 1.0).abs() > 0.005
            || (self.saturation - 1.0).abs() > 0.005
    }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash12(x: f32, y: f32, t: f32) -> f32 {
    let n = (x * 12.9898 + y * 78.233 + t * 37.719).sin() * 43_758.547;
    n - n.floor()
}

/// Real FLIR Ironbow thermal color ramp (matching `over.rs::POSTFX_SOURCE`).
#[inline]
fn flir_ironbow(l: f32) -> [f32; 3] {
    let l = l.clamp(0.0, 1.0);
    if l < 0.25 {
        lerp3([0.04, 0.03, 0.22], [0.36, 0.04, 0.56], l / 0.25)
    } else if l < 0.55 {
        lerp3([0.36, 0.04, 0.56], [0.88, 0.14, 0.20], (l - 0.25) / 0.30)
    } else if l < 0.82 {
        lerp3([0.88, 0.14, 0.20], [1.00, 0.72, 0.08], (l - 0.55) / 0.27)
    } else {
        lerp3([1.00, 0.72, 0.08], [1.00, 0.99, 0.90], (l - 0.82) / 0.18)
    }
}

/// Applies the exact same Vision Hax & Color Grading math as `over.rs::POSTFX_SOURCE`
/// on a `0xFFRRGGBB` CPU framebuffer (for offline `karma-preview` & visual tests).
pub fn apply_cpu_postfx(pixels: &mut [u32], w: usize, h: usize, p: PostFxParams) {
    if !p.is_active() || pixels.len() < w * h {
        return;
    }
    let src = if p.mode == 8 { Some(pixels.to_vec()) } else { None };
    let exp_mul = 2.0f32.powf(p.exposure);
    let str_clamped = p.strength.clamp(0.0, 1.0);
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;

    let sample_src = |buf: &[u32], u: f32, v: f32| -> [f32; 3] {
        let sx = (u.clamp(0.0, 0.9999) * wf) as usize;
        let sy = (v.clamp(0.0, 0.9999) * hf) as usize;
        let px = buf[sy * w + sx];
        [
            ((px >> 16) & 0xFF) as f32 / 255.0,
            ((px >> 8) & 0xFF) as f32 / 255.0,
            (px & 0xFF) as f32 / 255.0,
        ]
    };

    for y in 0..h {
        let v = (y as f32 + 0.5) / hf;
        let row = y * w;
        for x in 0..w {
            let u = (x as f32 + 0.5) / wf;
            let mut c = if let Some(ref buf) = src {
                // Mode 8: Drunk Warp + RGB chromatic split
                let amp = 0.014 * str_clamped;
                let du = (v * 11.0 + p.time_sec * 2.4).sin() * amp
                    + (u * 5.0 - p.time_sec * 1.6).cos() * (amp * 0.45);
                let dv = (u * 9.0 + p.time_sec * 2.1).cos() * amp;
                let ca = 0.005 * str_clamped;
                let cr = sample_src(buf, u + du + ca, v + dv)[0];
                let cg = sample_src(buf, u + du, v + dv)[1];
                let cb = sample_src(buf, u + du - ca, v + dv)[2];
                [cr, cg, cb]
            } else {
                let px = pixels[row + x];
                [
                    ((px >> 16) & 0xFF) as f32 / 255.0,
                    ((px >> 8) & 0xFF) as f32 / 255.0,
                    (px & 0xFF) as f32 / 255.0,
                ]
            };

            // Base Exposure / Contrast / Saturation grading
            c = [
                ((c[0] * exp_mul - 0.5) * p.contrast + 0.5).clamp(0.0, 1.0),
                ((c[1] * exp_mul - 0.5) * p.contrast + 0.5).clamp(0.0, 1.0),
                ((c[2] * exp_mul - 0.5) * p.contrast + 0.5).clamp(0.0, 1.0),
            ];
            let luma = (c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722).clamp(0.0, 1.0);
            c = [
                lerp(luma, c[0], p.saturation).clamp(0.0, 1.0),
                lerp(luma, c[1], p.saturation).clamp(0.0, 1.0),
                lerp(luma, c[2], p.saturation).clamp(0.0, 1.0),
            ];

            let dx = (u - 0.5) * 2.0;
            let dy = (v - 0.5) * 2.0;
            let r2 = dx * dx + dy * dy;

            let graded = match p.mode {
                1 => {
                    // Night Vision (NVG): phosphor green amplification + scanlines + grain + vignette
                    let boosted = (luma.powf(0.62) * 1.48).clamp(0.0, 1.0);
                    let scan = if (y & 3) == 0 { 0.86 } else { 1.0 };
                    let grain = (hash12(x as f32, y as f32, p.time_sec) - 0.5) * 0.11;
                    let vig = (1.0 - smoothstep(0.65, 1.65, r2) * 0.72).clamp(0.22, 1.0);
                    let g = ((boosted + grain) * scan * vig).clamp(0.0, 1.0);
                    [g * 0.12, (g * 1.05).min(1.0), g * 0.26]
                }
                2 => {
                    // FLIR Thermal / Heat Vision: ironbow heat map + contrast pop + subtle scan grid
                    let heat = smoothstep(0.04, 0.92, luma * 1.12);
                    let mut col = flir_ironbow(heat);
                    if (y % 6) == 0 {
                        col = [col[0] * 0.93, col[1] * 0.93, col[2] * 0.93];
                    }
                    col
                }
                3 => {
                    // Retro 80s Neon: split-tone cyan shadows -> hot neon pink/magenta highlights
                    let hi = smoothstep(0.32, 0.86, luma);
                    let shadow_tint = [c[0] * 0.72 + 0.04, c[1] * 1.12 + 0.08, c[2] * 1.28 + 0.14];
                    let high_tint = [c[0] * 1.26 + 0.14, c[1] * 0.76 + 0.02, c[2] * 1.16 + 0.10];
                    let vig = 1.0 - smoothstep(0.75, 1.85, r2) * 0.28;
                    let m = lerp3(shadow_tint, high_tint, hi);
                    [m[0] * vig, m[1] * vig, m[2] * vig]
                }
                4 => {
                    // Metro Golden Hour: warm amber-coral highlights + coastal teal shadows
                    let hi = smoothstep(0.25, 0.85, luma);
                    let sh = [c[0] * 0.88, c[1] * 1.02 + 0.03, c[2] * 1.10 + 0.04];
                    let hl = [c[0] * 1.24 + 0.10, c[1] * 1.05 + 0.04, c[2] * 0.74];
                    lerp3(sh, hl, hi)
                }
                5 => {
                    // Miami Noir: crisp silver-halide high-contrast B&W + deep vignette
                    let bw = smoothstep(0.08, 0.90, luma);
                    let vig = 1.0 - smoothstep(0.50, 1.65, r2) * 0.58;
                    let v0 = bw * vig;
                    [v0 * 0.94, v0 * 0.98, (v0 * 1.06).min(1.0)]
                }
                6 => {
                    // Cyberpunk Magenta: electric violet-magenta mids + cyan speculars
                    let hi = smoothstep(0.58, 0.96, luma);
                    let base = [c[0] * 1.18 + 0.10, c[1] * 0.62, c[2] * 1.32 + 0.14];
                    let spec = [c[0] * 0.65, c[1] * 1.22 + 0.12, c[2] * 1.30 + 0.14];
                    lerp3(base, spec, hi)
                }
                7 => {
                    // EMP Darken: heavy nocturnal blackout grade
                    let vig = 1.0 - smoothstep(0.35, 1.50, r2) * 0.55;
                    [c[0] * 0.22 * vig, c[1] * 0.26 * vig, c[2] * 0.36 * vig]
                }
                8 => {
                    // Drunk Warp already displaced UV; add warm woozy vignette
                    let vig = 1.0 - smoothstep(0.65, 1.75, r2) * 0.35;
                    [c[0] * 1.08 * vig, c[1] * 1.01 * vig, c[2] * 0.92 * vig]
                }
                _ => c,
            };

            let out = if p.mode == 0 || p.mode == 8 {
                graded
            } else {
                lerp3(c, graded, str_clamped)
            };
            let r = (out[0].clamp(0.0, 1.0) * 255.0) as u32;
            let g = (out[1].clamp(0.0, 1.0) * 255.0) as u32;
            let b = (out[2].clamp(0.0, 1.0) * 255.0) as u32;
            pixels[row + x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
        }
    }
}

/// Decodes a standard 8-bit RGB or RGBA PNG at its native pixel resolution `(w, h, 0xFFRRGGBB)`
/// without rescaling, bounded to `max_dim x max_dim` to reject malformed huge headers.
pub fn load_png_native(path: &Path, max_dim: usize) -> Option<(usize, usize, Vec<u32>)> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 33 || &data[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut pos = 8usize;
    let mut src_w = 0usize;
    let mut src_h = 0usize;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut idat = Vec::new();

    while pos + 12 <= data.len() {
        let len = u32::from_be_bytes(data[pos..pos + 4].try_into().ok()?) as usize;
        let kind = &data[pos + 4..pos + 8];
        let payload_start = pos + 8;
        let payload_end = payload_start.checked_add(len)?;
        if payload_end + 4 > data.len() {
            break;
        }
        let payload = &data[payload_start..payload_end];
        match kind {
            b"IHDR" if payload.len() >= 13 => {
                src_w = u32::from_be_bytes(payload[0..4].try_into().ok()?) as usize;
                src_h = u32::from_be_bytes(payload[4..8].try_into().ok()?) as usize;
                bit_depth = payload[8];
                color_type = payload[9];
            }
            b"IDAT" => idat.extend_from_slice(payload),
            b"IEND" => break,
            _ => {}
        }
        pos = payload_end + 4;
    }

    if src_w == 0
        || src_h == 0
        || src_w > max_dim
        || src_h > max_dim
        || bit_depth != 8
        || (color_type != 2 && color_type != 6)
    {
        return None;
    }
    let bpp = if color_type == 6 { 4 } else { 3 };
    let stride = src_w.checked_mul(bpp)?;
    let expected = (stride + 1).checked_mul(src_h)?;
    let mut raw = vec![0u8; expected];

    let mut inflate = zlib_rs::Inflate::new(true, 15);
    let mut in_pos = 0usize;
    let mut out_pos = 0usize;
    loop {
        match inflate.decompress(
            &idat[in_pos..],
            &mut raw[out_pos..],
            zlib_rs::InflateFlush::NoFlush,
        ) {
            Ok(zlib_rs::Status::StreamEnd) => {
                out_pos = inflate.total_out() as usize;
                break;
            }
            Ok(zlib_rs::Status::Ok) => {
                let ni = inflate.total_in() as usize;
                let no = inflate.total_out() as usize;
                if ni == in_pos && no == out_pos {
                    return None;
                }
                in_pos = ni;
                out_pos = no;
            }
            _ => return None,
        }
    }
    if out_pos < expected {
        return None;
    }

    let mut rgb = vec![0u8; src_h * stride];
    for y in 0..src_h {
        let f = raw[y * (stride + 1)];
        let src_row = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        let row_off = y * stride;
        for i in 0..stride {
            let x = src_row[i];
            let a = if i >= bpp { rgb[row_off + i - bpp] } else { 0 };
            let b = if y > 0 { rgb[row_off - stride + i] } else { 0 };
            let c = if y > 0 && i >= bpp {
                rgb[row_off - stride + i - bpp]
            } else {
                0
            };
            let recon = match f {
                0 => x,
                1 => x.wrapping_add(a),
                2 => x.wrapping_add(b),
                3 => x.wrapping_add(((u16::from(a) + u16::from(b)) / 2) as u8),
                4 => x.wrapping_add(paeth(a, b, c)),
                _ => return None,
            };
            rgb[row_off + i] = recon;
        }
    }

    let mut out = vec![0u32; src_w * src_h];
    for y in 0..src_h {
        let r0 = y * stride;
        let out_row = y * src_w;
        for x in 0..src_w {
            let i = r0 + x * bpp;
            let r = u32::from(rgb[i]);
            let g = u32::from(rgb[i + 1]);
            let b = u32::from(rgb[i + 2]);
            out[out_row + x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
        }
    }
    Some((src_w, src_h, out))
}

/// Decodes a standard 8-bit RGB or RGBA PNG into a `dst_w x dst_h` `0xFFRRGGBB` backdrop
/// using the workspace's existing `zlib-rs` dependency (zero `Cargo.lock` changes).
pub fn load_png_backdrop(path: &Path, dst_w: usize, dst_h: usize) -> Option<Vec<u32>> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 33 || &data[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut pos = 8usize;
    let mut src_w = 0usize;
    let mut src_h = 0usize;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut idat = Vec::new();

    while pos + 12 <= data.len() {
        let len = u32::from_be_bytes(data[pos..pos + 4].try_into().ok()?) as usize;
        let kind = &data[pos + 4..pos + 8];
        let payload_start = pos + 8;
        let payload_end = payload_start.checked_add(len)?;
        if payload_end + 4 > data.len() {
            break;
        }
        let payload = &data[payload_start..payload_end];
        match kind {
            b"IHDR" if payload.len() >= 13 => {
                src_w = u32::from_be_bytes(payload[0..4].try_into().ok()?) as usize;
                src_h = u32::from_be_bytes(payload[4..8].try_into().ok()?) as usize;
                bit_depth = payload[8];
                color_type = payload[9];
            }
            b"IDAT" => idat.extend_from_slice(payload),
            b"IEND" => break,
            _ => {}
        }
        pos = payload_end + 4;
    }

    if src_w == 0 || src_h == 0 || bit_depth != 8 || (color_type != 2 && color_type != 6) {
        return None;
    }
    let bpp = if color_type == 6 { 4 } else { 3 };
    let stride = src_w * bpp;
    let expected = (stride + 1).checked_mul(src_h)?;
    let mut raw = vec![0u8; expected];

    let mut inflate = zlib_rs::Inflate::new(true, 15);
    let mut in_pos = 0usize;
    let mut out_pos = 0usize;
    loop {
        match inflate.decompress(
            &idat[in_pos..],
            &mut raw[out_pos..],
            zlib_rs::InflateFlush::NoFlush,
        ) {
            Ok(zlib_rs::Status::StreamEnd) => {
                out_pos = inflate.total_out() as usize;
                break;
            }
            Ok(zlib_rs::Status::Ok) => {
                let ni = inflate.total_in() as usize;
                let no = inflate.total_out() as usize;
                if ni == in_pos && no == out_pos {
                    return None;
                }
                in_pos = ni;
                out_pos = no;
            }
            _ => return None,
        }
    }
    if out_pos < expected {
        return None;
    }

    // Unfilter PNG scanlines (None, Sub, Up, Average, Paeth)
    let mut rgb = vec![0u8; src_h * stride];
    for y in 0..src_h {
        let f = raw[y * (stride + 1)];
        let src_row = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        let row_off = y * stride;
        for i in 0..stride {
            let x = src_row[i];
            let a = if i >= bpp { rgb[row_off + i - bpp] } else { 0 };
            let b = if y > 0 { rgb[row_off - stride + i] } else { 0 };
            let c = if y > 0 && i >= bpp {
                rgb[row_off - stride + i - bpp]
            } else {
                0
            };
            let recon = match f {
                0 => x,
                1 => x.wrapping_add(a),
                2 => x.wrapping_add(b),
                3 => x.wrapping_add(((u16::from(a) + u16::from(b)) / 2) as u8),
                4 => x.wrapping_add(paeth(a, b, c)),
                _ => return None,
            };
            rgb[row_off + i] = recon;
        }
    }

    // Bilinear scale into `dst_w x dst_h` packed `0xFFRRGGBB`
    let mut out = vec![0u32; dst_w * dst_h];
    let sx_scale = src_w as f32 / dst_w as f32;
    let sy_scale = src_h as f32 / dst_h as f32;
    for y in 0..dst_h {
        let fy = (y as f32 + 0.5) * sy_scale - 0.5;
        let y0 = (fy.floor() as isize).clamp(0, src_h as isize - 1) as usize;
        let y1 = (y0 + 1).min(src_h - 1);
        let wy = (fy - fy.floor()).clamp(0.0, 1.0);
        let r0 = y0 * stride;
        let r1 = y1 * stride;
        let out_row = y * dst_w;
        for x in 0..dst_w {
            let fx = (x as f32 + 0.5) * sx_scale - 0.5;
            let x0 = (fx.floor() as isize).clamp(0, src_w as isize - 1) as usize;
            let x1 = (x0 + 1).min(src_w - 1);
            let wx = (fx - fx.floor()).clamp(0.0, 1.0);

            let i00 = r0 + x0 * bpp;
            let i10 = r0 + x1 * bpp;
            let i01 = r1 + x0 * bpp;
            let i11 = r1 + x1 * bpp;

            let ch = |o: usize| -> u32 {
                let top = lerp(f32::from(rgb[i00 + o]), f32::from(rgb[i10 + o]), wx);
                let bot = lerp(f32::from(rgb[i01 + o]), f32::from(rgb[i11 + o]), wx);
                lerp(top, bot, wy).clamp(0.0, 255.0) as u32
            };
            out[out_row + x] = 0xFF00_0000 | (ch(0) << 16) | (ch(1) << 8) | ch(2);
        }
    }
    Some(out)
}

#[inline]
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let a = i32::from(a);
    let b = i32::from(b);
    let c = i32::from(c);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

/// Locates an optional offline DirectX 12 gameplay backdrop PNG for `karma-preview`.
pub fn find_default_backdrop(stuff_dir: &Path) -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("KARMA_DX12_BACKDROP").filter(|v| !v.is_empty()) {
        let pb = std::path::PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let candidates = [
        stuff_dir.join("backdrop.png"),
        stuff_dir.parent().map(|p| p.join("snapshots").join("frame-3655.png")).unwrap_or_default(),
        std::path::PathBuf::from(r"backdrop.png"),
    ];
    candidates.into_iter().find(|p| !p.as_os_str().is_empty() && p.is_file())
}
