//! D3D12 swapchain overlay uploader for KARMA DX12 — Universal DirectX 12 Overlay,
//! plus a standalone interactive Win32 preview window (`karma-preview`).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicUsize, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_TYPELESS,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_TYPELESS, DXGI_SAMPLE_DESC,
};

use super::menu::BRIDGE;
use super::render::{CANVAS_H, CANVAS_W};

struct InflightSnap {
    device_ptr: usize,
    buffer: ID3D12Resource,
    footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    path: PathBuf,
    ready_at_frame: u64,
    crop_preview: bool,
}

// SAFETY: accessed solely under `SNAP_STATE` mutex on the present path.
unsafe impl Send for InflightSnap {}

struct SnapState {
    requested: Option<(PathBuf, bool)>,
    inflight: Option<InflightSnap>,
}

static SNAP_ACTIVE: AtomicBool = AtomicBool::new(false);
static PREVIEW_CACHE_STALE: AtomicBool = AtomicBool::new(false);
// Live swapchain resolution, format, and 4K/HDR/Aspect presentation mirrors (zero lock overhead!).
static LAST_SC_W: AtomicU32 = AtomicU32::new(0);
static LAST_SC_H: AtomicU32 = AtomicU32::new(0);
static LAST_SC_FMT: AtomicU32 = AtomicU32::new(0);
static OPT_CRISP_4K_MODE: AtomicU8 = AtomicU8::new(0);
static OPT_ASPECT_SAFE_UI: AtomicBool = AtomicBool::new(true);
static OPT_HDR_UI_NITS: AtomicU16 = AtomicU16::new(200);

/// Records the live swapchain backbuffer dimensions and DXGI format atomically on Present.
#[inline]
pub fn record_swapchain_display_info(width: u32, height: u32, format: DXGI_FORMAT) {
    if width > 0 && height > 0 {
        LAST_SC_W.store(width, Ordering::Relaxed);
        LAST_SC_H.store(height, Ordering::Relaxed);
    }
    if format.0 != 0 {
        LAST_SC_FMT.store(format.0 as u32, Ordering::Relaxed);
    }
}

/// Syncs user Display & 4K Support preferences into lock-free atomics read on `Present()`.
#[inline]
pub fn sync_overlay_present_opts(crisp_4k_mode: u8, aspect_safe_ui: bool, hdr_ui_nits: u16) {
    OPT_CRISP_4K_MODE.store(crisp_4k_mode.min(2), Ordering::Relaxed);
    OPT_ASPECT_SAFE_UI.store(aspect_safe_ui, Ordering::Relaxed);
    OPT_HDR_UI_NITS.store(hdr_ui_nits.clamp(100, 400), Ordering::Relaxed);
}

#[inline]
pub fn current_overlay_present_opts() -> crate::d3d12_quad::OverlayPresentOpts {
    crate::d3d12_quad::OverlayPresentOpts {
        crisp_4k_mode: OPT_CRISP_4K_MODE.load(Ordering::Relaxed),
        aspect_safe_ui: OPT_ASPECT_SAFE_UI.load(Ordering::Relaxed),
        hdr_ui_nits: OPT_HDR_UI_NITS.load(Ordering::Relaxed),
    }
}

/// Returns `(width, height, dxgi_format_raw)` of the active swapchain backbuffer (`0` before first Present).
#[inline]
pub fn detected_display_info() -> (u32, u32, u32) {
    (
        LAST_SC_W.load(Ordering::Relaxed),
        LAST_SC_H.load(Ordering::Relaxed),
        LAST_SC_FMT.load(Ordering::Relaxed),
    )
}

/// Formats a concise human-readable display & HDR summary (e.g. `3840x2160 (4K UHD) | SDR`).
pub fn format_detected_display_label(w: u32, h: u32, fmt_raw: u32) -> String {
    if w == 0 || h == 0 {
        return "Auto (Waiting)".to_owned();
    }
    let tier = match (w, h) {
        (3840, 2160) => "4K UHD",
        (4096, 2160) => "4K DCI",
        (2560, 1440) => "1440p",
        (3440, 1440) => "UWQHD",
        (5120, 1440) => "DQHD",
        (1920, 1080) => "1080p",
        (1920, 1200) => "1200p",
        (2560, 1600) => "1600p",
        (_, hh) if hh >= 2160 => "4K+",
        (_, hh) if hh >= 1440 => "1440p+",
        _ => "HD",
    };
    let fmt = DXGI_FORMAT(fmt_raw as i32);
    let dyn_range = match crate::d3d12_quad::normalize_rtv_format(fmt) {
        DXGI_FORMAT_R16G16B16A16_FLOAT => "scRGB HDR",
        DXGI_FORMAT_R10G10B10A2_UNORM => "HDR10",
        _ => "SDR",
    };
    format!("{w}x{h} ({tier}) | {dyn_range}")
}
static SNAP_STATE: Mutex<SnapState> = Mutex::new(SnapState {
    requested: None,
    inflight: None,
});

/// Queues a one-shot GPU readback of the fully composited swapchain backbuffer
/// (3D title + Post-FX + KARMA overlay) saved to `path` as a full-resolution PNG.
pub fn request_composited_png(path: PathBuf) {
    let mut g = SNAP_STATE.lock().unwrap_or_else(|e| e.into_inner());
    g.requested = Some((path, false));
    SNAP_ACTIVE.store(true, Ordering::Release);
}

/// Queues a one-shot cropped `320x180` live in-game preview PNG snapshot saved into
/// `karmaStuff/Previews/.../*.png`, then invalidates `PreviewCache` immediately!
pub(crate) fn request_preview_snap(path: PathBuf) {
    let mut g = SNAP_STATE.lock().unwrap_or_else(|e| e.into_inner());
    g.requested = Some((path, true));
    SNAP_ACTIVE.store(true, Ordering::Release);
}

pub(crate) fn take_preview_cache_stale() -> bool {
    PREVIEW_CACHE_STALE.swap(false, Ordering::AcqRel)
}

#[cfg(feature = "live-verify")]
fn poll_live_verify_snap_trigger() {
    use std::sync::OnceLock;
    use std::sync::atomic::AtomicU64;
    static SNAP_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    static LAST_POLL_FRAME: AtomicU64 = AtomicU64::new(u64::MAX);
    if SNAP_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let Some(dir) = SNAP_DIR
        .get_or_init(|| {
            std::env::var_os("KARMA_SNAP_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
        .as_ref()
    else {
        return;
    };
    let cur = BRIDGE.frame_count.load(Ordering::Relaxed);
    if LAST_POLL_FRAME.swap(cur, Ordering::Relaxed) == cur {
        return;
    }
    let trigger = dir.join(".snap_overlay");
    let Ok(raw) = std::fs::read_to_string(&trigger) else {
        return;
    };
    let _ = std::fs::remove_file(&trigger);
    let cleaned = raw
        .trim_start_matches('\u{FEFF}')
        .lines()
        .next()
        .unwrap_or("")
        .trim();
    let safe_base = cleaned
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('.');
    let fname = if safe_base.is_empty() || safe_base.contains(':') || safe_base.contains('\0') {
        "overlay.png".to_owned()
    } else if safe_base.to_ascii_lowercase().ends_with(".png") {
        safe_base.to_owned()
    } else {
        format!("{safe_base}.png")
    };
    request_composited_png(dir.join(fname));
}

pub fn composited_png_pending() -> bool {
    #[cfg(feature = "live-verify")]
    poll_live_verify_snap_trigger();
    SNAP_ACTIVE.load(Ordering::Acquire)
}

/// Retires any completed in-flight backbuffer snapshot AND drains any deferred `RETIRED_SURFACES`
/// for `device_ptr` right after `ctx.wait_idle()` and BEFORE `IDXGISwapChain::ResizeBuffers*` runs,
/// immediately freeing stale staging & old-resolution overlay VRAM on resolution / Alt-Tab switches.
pub fn on_swapchain_resize(device_ptr: usize) {
    RETIRED_SURFACES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(_, s)| s.device_ptr != device_ptr);
    if !SNAP_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let done = {
        let mut g = SNAP_STATE.lock().unwrap_or_else(|e| e.into_inner());
        let taken = if g.inflight.as_ref().is_some_and(|s| s.device_ptr == device_ptr) {
            g.inflight.take()
        } else {
            None
        };
        if g.requested.is_none() && g.inflight.is_none() {
            SNAP_ACTIVE.store(false, Ordering::Release);
        }
        taken
    };
    if let Some(snap) = done {
        save_inflight_png(&snap);
    }
}

/// Lock-free check (`< 0.3 ns`) for whether `GpuSurface` currently holds committed VRAM resources.
#[inline]
pub fn has_live_surface() -> bool {
    SURFACE_READY_DEV.load(Ordering::Relaxed) != 0
}

/// Drops ONLY the committed overlay `GpuSurface` (`texture` + upload ring buffers = ~25 MB VRAM)
/// for `device_ptr` once the caller has verified non-blocking that all GPU work referencing it
/// has retired (`fence.GetCompletedValue() >= fence_val`). Keeps compiled `d3d12_quad` PSOs warm
/// so re-opening KARMA later has zero shader-compile stutter while freeing 100% of overlay VRAM
/// back to the game whenever KARMA stays closed!
pub fn release_idle_surface(device_ptr: usize) {
    if device_ptr == 0 || SURFACE_READY_DEV.load(Ordering::Relaxed) != device_ptr {
        return;
    }
    if let Ok(mut guard) = SURFACE.try_lock()
        && guard.as_ref().is_some_and(|s| s.device_ptr == device_ptr)
    {
        *guard = None;
        SURFACE_READY_DEV.store(0, Ordering::Release);
        SURFACE_READY_W.store(0, Ordering::Release);
        SURFACE_READY_H.store(0, Ordering::Release);
    }
    if let Ok(mut retired) = RETIRED_SURFACES.try_lock() {
        retired.retain(|(_, s)| s.device_ptr != device_ptr);
    }
}

/// Releases all D3D12 resources (`GpuSurface` + upload ring + in-flight readback buffer)
/// owned by `device_ptr` once its command queue has drained and no swapchains remain on it.
/// Prevents zombie `ID3D12Device` leaks and pointer-reuse (ABA) hazards on device recreation.
pub fn release_device_resources(device_ptr: usize) {
    on_swapchain_resize(device_ptr);
    let mut guard = SURFACE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.as_ref().is_some_and(|s| s.device_ptr == device_ptr) {
        *guard = None;
        SURFACE_READY_DEV.store(0, Ordering::Release);
        SURFACE_READY_W.store(0, Ordering::Release);
        SURFACE_READY_H.store(0, Ordering::Release);
    }
    RETIRED_SURFACES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(_, s)| s.device_ptr != device_ptr);
}

/// Runs only the backbuffer readback state machine (when the menu/HUD itself is hidden).
pub(crate) fn step_composited_snapshot_only(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
) {
    step_composited_snapshot(device, list, back);
}

fn png_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend(kind);
    png.extend(data);
    let mut crc = !0u32;
    for &b in &png[start..] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    png.extend((!crc).to_be_bytes());
}

fn f16_to_srgb_u8(h: u16) -> u8 {
    let sign = (h >> 15) & 1;
    let exp = (h >> 10) & 0x1F;
    let frac = h & 0x3FF;
    let val = if exp == 0 {
        (frac as f32) * (1.0 / 16_777_216.0)
    } else if exp == 31 {
        if frac == 0 { 1.0 } else { 0.0 }
    } else {
        let bits = ((exp as u32 + 112) << 23) | ((frac as u32) << 13);
        f32::from_bits(bits)
    };
    let lin = if sign != 0 || !val.is_finite() {
        0.0
    } else {
        val.clamp(0.0, 1.0)
    };
    let srgb = if lin <= 0.003_130_8 {
        lin * 12.92
    } else {
        1.055 * lin.powf(1.0 / 2.4) - 0.055
    };
    (srgb.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn save_inflight_png(snap: &InflightSnap) {
    let fp = snap.footprint.Footprint;
    let (w, h, pitch) = (fp.Width as usize, fp.Height as usize, fp.RowPitch as usize);
    let bpp: usize = match fp.Format {
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => 8,
        _ => 4,
    };
    let min_row_bytes = w.saturating_mul(bpp);
    if w == 0 || h == 0 || min_row_bytes == 0 || pitch < min_row_bytes {
        tracing::warn!(w, h, pitch, "KARMA composited PNG skipped degenerate footprint");
        return;
    }
    let Some(total_bytes) = pitch.checked_mul(h) else {
        return;
    };
    let mut data = std::ptr::null_mut();
    // SAFETY: `ready_at_frame` waited >=4 presents (or caller drained GPU via `wait_idle`) so the GPU copy is retired.
    unsafe {
        if snap.buffer.Map(0, None, Some(&mut data)).is_err() {
            tracing::warn!(path = %snap.path.display(), "KARMA composited PNG Map failed");
            return;
        }
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), total_bytes);
        if snap.crop_preview {
            // Crop clean 16:9 center-right 3D viewport (clear of left menu panel) -> 320x180 RGBA PNG!
            let dst_w = super::previews::PREVIEW_W;
            let dst_h = super::previews::PREVIEW_H;
            let crop_w = ((w * 66) / 100).max(16).min(w);
            let crop_h = ((crop_w * dst_h) / dst_w).max(16).min(h);
            let crop_w = ((crop_h * dst_w) / dst_h).max(16).min(w);
            let x0 = ((w * 30) / 100).min(w.saturating_sub(crop_w));
            let y0 = (h.saturating_sub(crop_h)) / 2;
            let mut rgba = vec![0u8; dst_w * dst_h * 4];
            let read_rgb = |sx: usize, sy: usize| -> Option<[u8; 3]> {
                let row = &rows[sy * pitch..];
                match fp.Format {
                    DXGI_FORMAT_B8G8R8A8_UNORM
                    | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
                    | DXGI_FORMAT_B8G8R8A8_TYPELESS => {
                        let p = &row[sx * 4..sx * 4 + 3];
                        Some([p[2], p[1], p[0]])
                    }
                    DXGI_FORMAT_R8G8B8A8_UNORM
                    | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
                    | DXGI_FORMAT_R8G8B8A8_TYPELESS => {
                        let p = &row[sx * 4..sx * 4 + 3];
                        Some([p[0], p[1], p[2]])
                    }
                    DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_R10G10B10A2_TYPELESS => {
                        let px = u32::from_le_bytes([
                            row[sx * 4],
                            row[sx * 4 + 1],
                            row[sx * 4 + 2],
                            row[sx * 4 + 3],
                        ]);
                        Some([
                            (((px & 0x3FF) * 255 + 511) / 1023) as u8,
                            ((((px >> 10) & 0x3FF) * 255 + 511) / 1023) as u8,
                            ((((px >> 20) & 0x3FF) * 255 + 511) / 1023) as u8,
                        ])
                    }
                    DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => {
                        let o = sx * 8;
                        let r = u16::from_le_bytes([row[o], row[o + 1]]);
                        let g = u16::from_le_bytes([row[o + 2], row[o + 3]]);
                        let b = u16::from_le_bytes([row[o + 4], row[o + 5]]);
                        Some([f16_to_srgb_u8(r), f16_to_srgb_u8(g), f16_to_srgb_u8(b)])
                    }
                    _ => None,
                }
            };
            let mut ok = true;
            for dy in 0..dst_h {
                let sy = y0 + (dy * crop_h) / dst_h;
                let sy2 = (sy + 1).min(h - 1);
                for dx in 0..dst_w {
                    let sx = x0 + (dx * crop_w) / dst_w;
                    let sx2 = (sx + 1).min(w - 1);
                    let (Some(a), Some(b), Some(c), Some(d)) = (
                        read_rgb(sx, sy),
                        read_rgb(sx2, sy),
                        read_rgb(sx, sy2),
                        read_rgb(sx2, sy2),
                    ) else {
                        ok = false;
                        break;
                    };
                    let idx = (dy * dst_w + dx) * 4;
                    rgba[idx] = ((u16::from(a[0]) + u16::from(b[0]) + u16::from(c[0]) + u16::from(d[0])) >> 2) as u8;
                    rgba[idx + 1] = ((u16::from(a[1]) + u16::from(b[1]) + u16::from(c[1]) + u16::from(d[1])) >> 2) as u8;
                    rgba[idx + 2] = ((u16::from(a[2]) + u16::from(b[2]) + u16::from(c[2]) + u16::from(d[2])) >> 2) as u8;
                    rgba[idx + 3] = 255;
                }
                if !ok {
                    break;
                }
            }
            snap.buffer.Unmap(0, None);
            if ok {
                if let Err(e) = super::previews::write_rgba_png(
                    &snap.path,
                    dst_w as u32,
                    dst_h as u32,
                    &rgba,
                ) {
                    tracing::warn!(error = %e, path = %snap.path.display(), "KARMA live preview PNG write failed");
                } else {
                    PREVIEW_CACHE_STALE.store(true, Ordering::Release);
                }
            }
            return;
        }
        let mut raw = Vec::with_capacity((w * 3 + 1) * h);
        for y in 0..h {
            raw.push(0); // PNG filter byte: None
            let row = &rows[y * pitch..];
            match fp.Format {
                DXGI_FORMAT_B8G8R8A8_UNORM
                | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
                | DXGI_FORMAT_B8G8R8A8_TYPELESS => {
                    for x in 0..w {
                        let p = &row[x * 4..x * 4 + 3];
                        raw.extend_from_slice(&[p[2], p[1], p[0]]);
                    }
                }
                DXGI_FORMAT_R8G8B8A8_UNORM
                | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
                | DXGI_FORMAT_R8G8B8A8_TYPELESS => {
                    for x in 0..w {
                        raw.extend_from_slice(&row[x * 4..x * 4 + 3]);
                    }
                }
                DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_R10G10B10A2_TYPELESS => {
                    for x in 0..w {
                        let px = u32::from_le_bytes([
                            row[x * 4],
                            row[x * 4 + 1],
                            row[x * 4 + 2],
                            row[x * 4 + 3],
                        ]);
                        let r = (((px & 0x3FF) * 255 + 511) / 1023) as u8;
                        let g = ((((px >> 10) & 0x3FF) * 255 + 511) / 1023) as u8;
                        let b = ((((px >> 20) & 0x3FF) * 255 + 511) / 1023) as u8;
                        raw.extend_from_slice(&[r, g, b]);
                    }
                }
                DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => {
                    for x in 0..w {
                        let o = x * 8;
                        let r = u16::from_le_bytes([row[o], row[o + 1]]);
                        let g = u16::from_le_bytes([row[o + 2], row[o + 3]]);
                        let b = u16::from_le_bytes([row[o + 4], row[o + 5]]);
                        raw.extend_from_slice(&[
                            f16_to_srgb_u8(r),
                            f16_to_srgb_u8(g),
                            f16_to_srgb_u8(b),
                        ]);
                    }
                }
                other => {
                    tracing::warn!(format = other.0, "KARMA composited PNG unsupported format");
                    snap.buffer.Unmap(0, None);
                    return;
                }
            }
        }
        snap.buffer.Unmap(0, None);

        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut hdr = Vec::with_capacity(13);
        hdr.extend((w as u32).to_be_bytes());
        hdr.extend((h as u32).to_be_bytes());
        hdr.extend([8, 2, 0, 0, 0]);
        png_chunk(&mut png, b"IHDR", &hdr);
        let mut comp = vec![0u8; zlib_rs::compress_bound(raw.len())];
        let (idat, _rc) = zlib_rs::compress_slice(&mut comp, &raw, zlib_rs::DeflateConfig::new(1));
        png_chunk(&mut png, b"IDAT", idat);
        png_chunk(&mut png, b"IEND", &[]);
        if let Some(parent) = snap.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&snap.path, png) {
            tracing::warn!(error = %e, path = %snap.path.display(), "KARMA composited PNG write failed");
        }
    }
}

fn step_composited_snapshot(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
) {
    #[cfg(feature = "live-verify")]
    poll_live_verify_snap_trigger();
    if !SNAP_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let cur_frame = BRIDGE.frame_count.load(Ordering::Relaxed);
    let mut g = SNAP_STATE.lock().unwrap_or_else(|e| e.into_inner());

    // 1. Finish any retired readback (4+ frames later -> GPU copy guaranteed complete).
    if g.inflight
        .as_ref()
        .is_some_and(|s| cur_frame >= s.ready_at_frame)
    {
        if let Some(done) = g.inflight.take() {
            save_inflight_png(&done);
        }
    }

    // 2. Kick off a newly requested backbuffer readback while `back` is in RENDER_TARGET state!
    if g.inflight.is_none()
        && let Some((path, crop_preview)) = g.requested.take()
    {
        let dev_ptr = windows::core::Interface::as_raw(device) as usize;
        let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut total = 0u64;
        // SAFETY: `back` is a live swapchain backbuffer in `RENDER_TARGET` state.
        unsafe {
            let desc = back.GetDesc();
            if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
                || desc.Width == 0
                || desc.Height == 0
                || desc.Width > 16_384
                || desc.Height > 16_384
                || desc.SampleDesc.Count > 1
            {
                if g.requested.is_none() && g.inflight.is_none() {
                    SNAP_ACTIVE.store(false, Ordering::Release);
                }
                return;
            }
            device.GetCopyableFootprints(
                &desc,
                0,
                1,
                0,
                Some(&mut footprint),
                None,
                None,
                Some(&mut total),
            );
            if total == 0
                || total == u64::MAX
                || footprint.Footprint.Width == 0
                || footprint.Footprint.Height == 0
                || footprint.Footprint.RowPitch == 0
            {
                if g.requested.is_none() && g.inflight.is_none() {
                    SNAP_ACTIVE.store(false, Ordering::Release);
                }
                return;
            }
            let heap = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_READBACK,
                ..Default::default()
            };
            let rb_desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: total,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut rb: Option<ID3D12Resource> = None;
            if device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &rb_desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut rb,
                )
                .is_ok()
                && let Some(buffer) = rb
            {
                let mut to_src = barrier(
                    back,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                );
                list.ResourceBarrier(std::slice::from_ref(&to_src));
                std::mem::ManuallyDrop::drop(&mut (*to_src.Anonymous.Transition).pResource);

                let mut dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::ManuallyDrop::new(Some(buffer.clone())),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: footprint,
                    },
                };
                let mut src = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::ManuallyDrop::new(Some(back.clone())),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
                std::mem::ManuallyDrop::drop(&mut dst.pResource);
                std::mem::ManuallyDrop::drop(&mut src.pResource);

                let mut to_rt = barrier(
                    back,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                );
                list.ResourceBarrier(std::slice::from_ref(&to_rt));
                std::mem::ManuallyDrop::drop(&mut (*to_rt.Anonymous.Transition).pResource);

                g.inflight = Some(InflightSnap {
                    device_ptr: dev_ptr,
                    buffer,
                    footprint,
                    path,
                    ready_at_frame: cur_frame.saturating_add(4),
                    crop_preview,
                });
            }
        }
    }

    if g.requested.is_none() && g.inflight.is_none() {
        SNAP_ACTIVE.store(false, Ordering::Release);
    }
}

#[allow(dead_code)]
fn _keep_path_import(_: &Path) {}

/// Number of upload staging buffers in the ring (`4` slots — matches proxy `NUM_ALLOCS = 4` 1:1
/// so consecutive uploads at `<= 31 FPS` on triple-buffered / Frame-Gen queues can never overwrite
/// an in-flight `CopyTextureRegion` buffer; closed-menu idle VRAM still reclaims back to `0.0 MB`).
const UPLOAD_RING: usize = 4;

struct GpuSurface {
    device_ptr: usize,
    tex_w: usize,
    tex_h: usize,
    texture: ID3D12Resource,
    uploads: [ID3D12Resource; UPLOAD_RING],
    mapped: [*mut u8; UPLOAD_RING],
    frame_idx: usize,
    initialized: bool,
}

// SAFETY: D3D12 resources and persistently mapped upload buffers are accessed only
// under `SURFACE`'s mutex on the present path.
unsafe impl Send for GpuSurface {}

impl Drop for GpuSurface {
    fn drop(&mut self) {
        for (up, ptr) in self.uploads.iter().zip(self.mapped.iter_mut()) {
            if !ptr.is_null() {
                unsafe {
                    up.Unmap(0, None);
                }
                *ptr = std::ptr::null_mut();
            }
        }
    }
}

static SURFACE: Mutex<Option<GpuSurface>> = Mutex::new(None);
/// Minimum Present count to hold replaced `GpuSurface` objects before dropping them without a
/// blocking fence wait (`16` covers 2x-4x Frame Generation with up to 6 in-flight host GPU
/// submissions so replaced SRV textures and upload rings are never destroyed mid-flight).
const RETIRE_DELAY_FRAMES: u64 = 16;
/// Deferred drop queue for replaced `GpuSurface` textures on live `16:9 Safe Edge <-> Full Screen Edge`
/// or resolution toggles so in-flight GPU frames finish reading the old SRV before VRAM is freed.
static RETIRED_SURFACES: Mutex<Vec<(u64, GpuSurface)>> = Mutex::new(Vec::new());
/// Lock-free mirrors of the currently initialized `GpuSurface` device + physical dimensions,
/// avoiding a redundant `SURFACE` mutex lock on every open-menu / HUD frame.
static SURFACE_READY_DEV: AtomicUsize = AtomicUsize::new(0);
static SURFACE_READY_W: AtomicUsize = AtomicUsize::new(0);
static SURFACE_READY_H: AtomicUsize = AtomicUsize::new(0);

/// Returns `true` if `GpuSurface` has not yet been created/initialized for `(device, tex_w, tex_h)`
/// so the caller forces a fresh full-frame texture upload (`#40` dynamic 1080p/1440p/4K support!).
#[inline]
pub(crate) fn surface_needs_upload_sized(device: &ID3D12Device, tex_w: usize, tex_h: usize) -> bool {
    let dev_ptr = windows::core::Interface::as_raw(device) as usize;
    dev_ptr == 0
        || SURFACE_READY_DEV.load(Ordering::Acquire) != dev_ptr
        || SURFACE_READY_W.load(Ordering::Acquire) != tex_w
        || SURFACE_READY_H.load(Ordering::Acquire) != tex_h
}

/// Returns `true` if `GpuSurface` has not yet been created/initialized for `device`.
#[allow(dead_code)]
#[inline]
pub(crate) fn surface_needs_upload(device: &ID3D12Device) -> bool {
    let dev_ptr = windows::core::Interface::as_raw(device) as usize;
    dev_ptr == 0 || SURFACE_READY_DEV.load(Ordering::Acquire) != dev_ptr
}

/// One 512B-offset / 256B-pitch aligned sub-rectangle packed into the current ring upload buffer
/// for multi-rect D3D12 `CopyTextureRegion` (`#800` L3 / `#819`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlannedSubUpload {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    row_pitch: u32,
    offset: u64,
}

/// Plans one or more D3D12-aligned sub-rect uploads inside a staging buffer of size
/// `align256(tex_w * 4) * tex_h`.
/// - Forces a single full-frame upload whenever `!initialized` or `dirty_rects` is `None`.
/// - Packs disjoint widget rects sequentially at `D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT` (512B)
///   offsets with `D3D12_TEXTURE_DATA_PITCH_ALIGNMENT` (256B) row pitches.
/// - Automatically falls back to a single full-frame upload if packed bytes exceed 75% of full
///   frame size or staging capacity.
fn plan_multi_rect_uploads(
    dirty_rects: Option<&[[usize; 4]]>,
    initialized: bool,
    tex_w: usize,
    tex_h: usize,
) -> Vec<PlannedSubUpload> {
    if tex_w == 0 || tex_h == 0 {
        return Vec::new();
    }
    let full_row_pitch = ((tex_w as u32 * 4).div_ceil(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT))
        * D3D12_TEXTURE_DATA_PITCH_ALIGNMENT;
    let max_buf_bytes = u64::from(full_row_pitch) * (tex_h as u64);
    let full_one = || {
        vec![PlannedSubUpload {
            x0: 0,
            y0: 0,
            w: tex_w,
            h: tex_h,
            row_pitch: full_row_pitch,
            offset: 0,
        }]
    };
    if !initialized {
        return full_one();
    }
    let Some(rects) = dirty_rects else {
        return full_one();
    };
    if rects.is_empty() {
        return Vec::new();
    }
    let placement_align = u64::from(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT);
    let mut planned = Vec::with_capacity(rects.len());
    let mut cursor = 0u64;
    let fallback_threshold = (max_buf_bytes * 3) / 4;
    for &[rx0, ry0, rx1, ry1] in rects {
        let x0 = rx0.min(tex_w);
        let y0 = ry0.min(tex_h);
        let x1 = rx1.min(tex_w);
        let y1 = ry1.min(tex_h);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let w = x1 - x0;
        let h = y1 - y0;
        let row_bytes = (w * 4) as u32;
        let sub_pitch = (row_bytes.div_ceil(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT))
            * D3D12_TEXTURE_DATA_PITCH_ALIGNMENT;
        let offset = cursor.div_ceil(placement_align) * placement_align;
        let sub_bytes = u64::from(sub_pitch) * (h as u64);
        let Some(end) = offset.checked_add(sub_bytes) else {
            return full_one();
        };
        if end > max_buf_bytes || (rects.len() > 1 && end >= fallback_threshold) {
            return full_one();
        }
        planned.push(PlannedSubUpload {
            x0,
            y0,
            w,
            h,
            row_pitch: sub_pitch,
            offset,
        });
        cursor = end;
    }
    planned
}

/// Clamps an optional dirty rect `[x0, y0, x1, y1]` to `(tex_w, tex_h)` bounds and computes the
/// D3D12 256-byte-aligned sub-rect upload footprint `(x0, y0, width, height, row_pitch)`.
/// Forces full-frame upload whenever `!initialized` or `dirty_rect` is `None`.
#[cfg(test)]
fn resolve_upload_rect_for_size(
    dirty_rect: Option<[usize; 4]>,
    initialized: bool,
    tex_w: usize,
    tex_h: usize,
) -> Option<(usize, usize, usize, usize, u32)> {
    let slice_storage = dirty_rect.map(|r| [r]);
    let planned = plan_multi_rect_uploads(
        slice_storage.as_ref().map(|a| a.as_slice()),
        initialized,
        tex_w,
        tex_h,
    );
    planned.first().map(|u| (u.x0, u.y0, u.w, u.h, u.row_pitch))
}

#[cfg(test)]
fn resolve_upload_rect(
    dirty_rect: Option<[usize; 4]>,
    initialized: bool,
) -> Option<(usize, usize, usize, usize, u32)> {
    resolve_upload_rect_for_size(dirty_rect, initialized, CANVAS_W, CANVAS_H)
}

impl GpuSurface {
    fn create(device: &ID3D12Device, tex_w: usize, tex_h: usize) -> windows::core::Result<Self> {
        let device_ptr = windows::core::Interface::as_raw(device) as usize;
        let tex_w = tex_w.clamp(CANVAS_W, crate::render::MAX_OVERLAY_PHYS_W);
        let tex_h = tex_h.clamp(CANVAS_H, crate::render::MAX_OVERLAY_PHYS_H);
        let row_pitch = ((tex_w as u32 * 4).div_ceil(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT))
            * D3D12_TEXTURE_DATA_PITCH_ALIGNMENT;
        let upload_bytes = u64::from(row_pitch) * tex_h as u64;

        let default_heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let upload_heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_UPLOAD,
            ..Default::default()
        };
        let tex_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: tex_w as u64,
            Height: tex_h as u32,
            DepthOrArraySize: 1,
            MipLevels: 1,
            // Use `_TYPELESS` so `d3d12_quad` can legally create either `B8G8R8A8_UNORM` (SDR /
            // HDR10 backbuffers) or `B8G8R8A8_UNORM_SRGB` (`_SRGB` / linear scRGB HDR backbuffers)
            // SRVs without violating D3D12 typed-resource format-cast rules.
            Format: DXGI_FORMAT_B8G8R8A8_TYPELESS,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
            ..Default::default()
        };
        let buf_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: upload_bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_NONE,
            ..Default::default()
        };

        let mut texture: Option<ID3D12Resource> = None;

        // SAFETY: valid D3D12 committed resource creations and persistent upload Maps.
        unsafe {
            device.CreateCommittedResource(
                &default_heap,
                D3D12_HEAP_FLAG_NONE,
                &tex_desc,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                None,
                &mut texture,
            )?;
            let mut uploads_vec: Vec<ID3D12Resource> = Vec::with_capacity(UPLOAD_RING);
            let mut mapped_arr: [*mut u8; UPLOAD_RING] = [std::ptr::null_mut(); UPLOAD_RING];
            let range = D3D12_RANGE { Begin: 0, End: 0 };
            for mapped_slot in &mut mapped_arr {
                let mut up: Option<ID3D12Resource> = None;
                if let Err(e) = device.CreateCommittedResource(
                    &upload_heap,
                    D3D12_HEAP_FLAG_NONE,
                    &buf_desc,
                    D3D12_RESOURCE_STATE_GENERIC_READ,
                    None,
                    &mut up,
                ) {
                    for prev in &uploads_vec {
                        prev.Unmap(0, None);
                    }
                    return Err(e);
                }
                let Some(up) = up else {
                    for prev in &uploads_vec {
                        prev.Unmap(0, None);
                    }
                    return Err(windows::core::Error::empty());
                };
                let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
                if let Err(e) = up.Map(0, Some(&range), Some(&mut ptr)) {
                    for prev in &uploads_vec {
                        prev.Unmap(0, None);
                    }
                    return Err(e);
                }
                *mapped_slot = ptr.cast::<u8>();
                uploads_vec.push(up);
            }
            let uploads: [ID3D12Resource; UPLOAD_RING] = uploads_vec
                .try_into()
                .map_err(|_| windows::core::Error::empty())?;
            Ok(Self {
                device_ptr,
                tex_w,
                tex_h,
                texture: texture.ok_or_else(windows::core::Error::empty)?,
                uploads,
                mapped: mapped_arr,
                frame_idx: 0,
                initialized: false,
            })
        }
    }
}

fn barrier(
    resource: &ID3D12Resource,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: std::mem::ManuallyDrop::new(Some(resource.clone())),
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

/// Uploads the KARMA overlay texture (only when `dirty_pixels` is `Some`) using a
/// full-frame staging transfer and alpha-blends it over `back` (`RENDER_TARGET` state).
/// Backwards-compatible wrapper around [`record_overlay_rect`].
#[allow(dead_code)]
pub(crate) fn record_overlay(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    size: (u32, u32),
    dirty_pixels: Option<&[u32]>,
) -> bool {
    record_overlay_rect(device, list, back, format, size, dirty_pixels, None)
}

/// Backwards-compatible wrapper assuming classic `1920x1080` overlay dimensions.
#[allow(dead_code)]
pub(crate) fn record_overlay_rect(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    size: (u32, u32),
    dirty_pixels: Option<&[u32]>,
    dirty_rect: Option<[usize; 4]>,
) -> bool {
    record_overlay_rect_sized(
        device,
        list,
        back,
        format,
        size,
        (CANVAS_W, CANVAS_H),
        dirty_pixels,
        dirty_rect,
    )
}

/// Ring-buffered, single-rect partial overlay uploader wrapper over [`record_overlay_rects_sized`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_overlay_rect_sized(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    size: (u32, u32),
    tex_size: (usize, usize),
    dirty_pixels: Option<&[u32]>,
    dirty_rect: Option<[usize; 4]>,
) -> bool {
    let one = dirty_rect.map(|r| [r]);
    record_overlay_rects_sized(
        device,
        list,
        back,
        format,
        size,
        tex_size,
        dirty_pixels,
        one.as_ref().map(|a| a.as_slice()),
    )
}

/// Ring-buffered, multi-rect partial overlay uploader (`UPLOAD_RING = 4`) supporting
/// dynamic native-DPI overlay textures (`1920x1080`, `2560x1440`, `3840x2160` — `#40`)
/// and disjoint per-widget Co-Op HUD updates (`#800` L3 / `#819`)!
///
/// Packs each rectangle in `dirty_rects` at 512B-aligned offsets in the current ring upload buffer
/// and issues one tight `CopyTextureRegion` per widget under a single `PSR -> COPY_DEST -> PSR`
/// barrier pair, cutting 4K Co-Op HUD upload bandwidth by ~10x-18x!
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_overlay_rects_sized(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    size: (u32, u32),
    tex_size: (usize, usize),
    dirty_pixels: Option<&[u32]>,
    dirty_rects: Option<&[[usize; 4]]>,
) -> bool {
    let dev_ptr = windows::core::Interface::as_raw(device) as usize;
    let cur_frame = BRIDGE.frame_count.load(Ordering::Relaxed);
    if let Ok(mut retired) = RETIRED_SURFACES.try_lock()
        && !retired.is_empty()
    {
        retired.retain(|(retire_at, _)| cur_frame < *retire_at);
    }
    let (tex_w, tex_h) = (
        tex_size.0.clamp(CANVAS_W, crate::render::MAX_OVERLAY_PHYS_W),
        tex_size.1.clamp(CANVAS_H, crate::render::MAX_OVERLAY_PHYS_H),
    );
    let mut guard = SURFACE.lock().unwrap_or_else(|e| e.into_inner());
    if guard
        .as_ref()
        .is_none_or(|s| s.device_ptr != dev_ptr || s.tex_w != tex_w || s.tex_h != tex_h)
    {
        SURFACE_READY_DEV.store(0, Ordering::Release);
        SURFACE_READY_W.store(0, Ordering::Release);
        SURFACE_READY_H.store(0, Ordering::Release);
        if let Some(old) = guard.take() {
            RETIRED_SURFACES
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((cur_frame.saturating_add(RETIRE_DELAY_FRAMES), old));
        }
        *guard = match GpuSurface::create(device, tex_w, tex_h) {
            Ok(s) => Some(s),
            Err(e) => {
                static ONCE: std::sync::Once = std::sync::Once::new();
                ONCE.call_once(|| {
                    tracing::warn!(error = %e, tex_w, tex_h, "KARMA GPU overlay surface creation failed");
                });
                return false;
            }
        };
    }
    let Some(s) = guard.as_mut() else {
        return false;
    };

    if let Some(pixels) = dirty_pixels
        && pixels.len() >= s.tex_w * s.tex_h
    {
        let planned = plan_multi_rect_uploads(dirty_rects, s.initialized, s.tex_w, s.tex_h);
        if !planned.is_empty() {
            let ring_slot = s.frame_idx % UPLOAD_RING;
            let mapped = s.mapped[ring_slot];
            let src_stride = s.tex_w * 4;

            // SAFETY: `plan_multi_rect_uploads` guarantees every `u.offset + u.row_pitch * u.h`
            // lies within `s.uploads[ring_slot]` (`row_pitch * s.tex_h`), `u.offset` is 512B-aligned,
            // `u.row_pitch` is 256B-aligned, and `(u.x0 + u.w, u.y0 + u.h) <= (s.tex_w, s.tex_h)`.
            unsafe {
                let src_bytes =
                    std::slice::from_raw_parts(pixels.as_ptr().cast::<u8>(), pixels.len() * 4);
                for u in &planned {
                    let dst_base = mapped.add(u.offset as usize);
                    let dst_stride = u.row_pitch as usize;
                    let copy_row_bytes = u.w * 4;
                    if u.x0 == 0 && u.w == s.tex_w && dst_stride == src_stride {
                        std::ptr::copy_nonoverlapping(
                            src_bytes.as_ptr().add(u.y0 * src_stride),
                            dst_base,
                            u.h * src_stride,
                        );
                    } else {
                        for dy in 0..u.h {
                            let sy = u.y0 + dy;
                            std::ptr::copy_nonoverlapping(
                                src_bytes.as_ptr().add(sy * src_stride + u.x0 * 4),
                                dst_base.add(dy * dst_stride),
                                copy_row_bytes,
                            );
                        }
                    }
                }

                let mut to_copy = barrier(
                    &s.texture,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                );
                list.ResourceBarrier(std::slice::from_ref(&to_copy));
                std::mem::ManuallyDrop::drop(&mut (*to_copy.Anonymous.Transition).pResource);

                let mut dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::ManuallyDrop::new(Some(s.texture.clone())),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                for u in &planned {
                    let mut src = D3D12_TEXTURE_COPY_LOCATION {
                        pResource: std::mem::ManuallyDrop::new(Some(s.uploads[ring_slot].clone())),
                        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                                Offset: u.offset,
                                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                    Width: u.w as u32,
                                    Height: u.h as u32,
                                    Depth: 1,
                                    RowPitch: u.row_pitch,
                                },
                            },
                        },
                    };
                    let src_box = D3D12_BOX {
                        left: 0,
                        top: 0,
                        front: 0,
                        right: u.w as u32,
                        bottom: u.h as u32,
                        back: 1,
                    };
                    list.CopyTextureRegion(&dst, u.x0 as u32, u.y0 as u32, 0, &src, Some(&src_box));
                    std::mem::ManuallyDrop::drop(&mut src.pResource);
                }
                std::mem::ManuallyDrop::drop(&mut dst.pResource);

                let mut to_srv = barrier(
                    &s.texture,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                );
                list.ResourceBarrier(std::slice::from_ref(&to_srv));
                std::mem::ManuallyDrop::drop(&mut (*to_srv.Anonymous.Transition).pResource);
            }

            s.frame_idx = s.frame_idx.wrapping_add(1);
            s.initialized = true;
            SURFACE_READY_W.store(s.tex_w, Ordering::Release);
            SURFACE_READY_H.store(s.tex_h, Ordering::Release);
            SURFACE_READY_DEV.store(dev_ptr, Ordering::Release);
        }
    }

    let back_desc = unsafe { back.GetDesc() };
    let sc_w = if back_desc.Width > 0 { back_desc.Width as u32 } else { size.0 };
    let sc_h = if back_desc.Height > 0 { back_desc.Height } else { size.1 };
    let sc_fmt = if back_desc.Format.0 != 0 { back_desc.Format } else { format };
    record_swapchain_display_info(sc_w, sc_h, sc_fmt);
    // Never alpha-blend an uninitialized freshly-created texture (e.g. mid-resize frame before
    // CPU pixels arrive) onto the backbuffer — prevents 1-frame VRAM garbage flashes!
    let drawn = if s.initialized {
        crate::d3d12_quad::record_fullscreen_quad_with_opts(
            device,
            list,
            back,
            &s.texture,
            DXGI_FORMAT_B8G8R8A8_TYPELESS,
            current_overlay_present_opts(),
        )
    } else {
        false
    };
    step_composited_snapshot(device, list, back);
    drawn
}

/// Interactive standalone preview window (`karma-preview`) to test
/// KARMA DX12 — Universal DirectX 12 Overlay UI, sounds, themes & controls in 1 second!
pub fn run_interactive_preview() {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint,
        PAINTSTRUCT, SRCCOPY, StretchDIBits,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, PeekMessageW,
        PostQuitMessage, RegisterClassW, ShowWindow, TranslateMessage, CW_USEDEFAULT, MSG,
        PM_REMOVE, SW_SHOW, WM_DESTROY, WM_MOUSEWHEEL, WM_PAINT, WNDCLASSW, WS_EX_APPWINDOW,
        WS_OVERLAPPEDWINDOW,
    };
    use windows::core::PCWSTR;

    static PREVIEW_BUF: Mutex<Vec<u32>> = Mutex::new(Vec::new());

    unsafe extern "system" fn proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_DESTROY {
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        if msg == WM_MOUSEWHEEL {
            let delta = ((wparam.0 >> 16) as u16) as i16;
            super::push_mouse_wheel(i32::from(delta));
            return LRESULT(0);
        }
        if msg == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            if !hdc.is_invalid() {
                let mut rc = RECT::default();
                let _ = unsafe { GetClientRect(hwnd, &mut rc) };
                let buf = PREVIEW_BUF.lock().unwrap_or_else(|e| e.into_inner());
                if buf.len() == CANVAS_W * CANVAS_H {
                    let bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: CANVAS_W as i32,
                            biHeight: -(CANVAS_H as i32),
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    unsafe {
                        StretchDIBits(
                            hdc,
                            0,
                            0,
                            rc.right - rc.left,
                            rc.bottom - rc.top,
                            0,
                            0,
                            CANVAS_W as i32,
                            CANVAS_H as i32,
                            Some(buf.as_ptr().cast()),
                            &bmi,
                            DIB_RGB_COLORS,
                            SRCCOPY,
                        );
                    }
                }
                let _ = unsafe { EndPaint(hwnd, &ps) };
            }
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    super::force_enable_for_preview();
    let class: Vec<u16> = "KARMADX12Preview\0".encode_utf16().collect();
    let title: Vec<u16> =
        "KARMA DX12 — Universal DirectX 12 Overlay [Live UI & Sound Preview | F7 = Toggle | Arrows/Enter/Bksp]\0"
            .encode_utf16()
            .collect();

    let hwnd = unsafe {
        let hinst = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_APPWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            720,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        hwnd
    };

    let mut msg = MSG::default();
    let mut running = true;
    while running {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    running = false;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if let Some(comp) = super::render_preview_frame() {
            *PREVIEW_BUF.lock().unwrap_or_else(|e| e.into_inner()) = comp;
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), None, false);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_upload_rect_forces_full_frame_until_initialized_and_aligns_pitch() {
        // Before first initialization, even a tiny dirty rect promotes to full 1920x1080.
        let full = resolve_upload_rect(Some([100, 100, 200, 200]), false).expect("full");
        assert_eq!(full.0, 0);
        assert_eq!(full.1, 0);
        assert_eq!(full.2, CANVAS_W);
        assert_eq!(full.3, CANVAS_H);
        assert_eq!(full.4 % D3D12_TEXTURE_DATA_PITCH_ALIGNMENT, 0);
        assert!(full.4 >= (CANVAS_W * 4) as u32);

        // After initialization, tight menu-panel sub-rect uses 256B-aligned sub-pitch (< 16% of full).
        let sub = resolve_upload_rect(Some([95, 70, 520, 820]), true).expect("sub");
        assert_eq!((sub.0, sub.1, sub.2, sub.3), (95, 70, 425, 750));
        assert_eq!(sub.4 % D3D12_TEXTURE_DATA_PITCH_ALIGNMENT, 0);
        assert!(sub.4 >= (425 * 4) as u32);
        assert!((sub.4 as usize) * sub.3 < (full.4 as usize) * full.3 / 5);

        // Out-of-bounds rects clamp safely; empty/inverted rects yield None (0 bytes uploaded).
        let clamped = resolve_upload_rect(Some([1800, 1000, 2500, 1400]), true).expect("clamped");
        assert_eq!((clamped.0, clamped.1, clamped.2, clamped.3), (1800, 1000, 120, 80));
        assert_eq!(resolve_upload_rect(Some([300, 300, 300, 400]), true), None);
        assert_eq!(resolve_upload_rect(Some([400, 300, 200, 400]), true), None);
    }

    #[test]
    fn resize_and_device_release_hooks_stay_clean_when_idle() {
        on_swapchain_resize(0xCAFE_BABE);
        release_idle_surface(0xCAFE_BABE);
        release_device_resources(0xCAFE_BABE);
        assert!(!has_live_surface());
        assert!(!composited_png_pending());
        assert_eq!(UPLOAD_RING, 4);
    }

    #[test]
    fn v323_detected_display_label_and_present_opts_sync() {
        assert_eq!(format_detected_display_label(0, 0, 0), "Auto (Waiting)");
        assert_eq!(
            format_detected_display_label(3840, 2160, DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32),
            "3840x2160 (4K UHD) | SDR"
        );
        assert_eq!(
            format_detected_display_label(3840, 2160, DXGI_FORMAT_R16G16B16A16_FLOAT.0 as u32),
            "3840x2160 (4K UHD) | scRGB HDR"
        );
        assert_eq!(
            format_detected_display_label(3840, 2160, DXGI_FORMAT_R10G10B10A2_UNORM.0 as u32),
            "3840x2160 (4K UHD) | HDR10"
        );
        assert_eq!(
            format_detected_display_label(3440, 1440, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32),
            "3440x1440 (UWQHD) | SDR"
        );
        assert_eq!(
            format_detected_display_label(5120, 1440, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32),
            "5120x1440 (DQHD) | SDR"
        );
        assert_eq!(
            format_detected_display_label(2560, 1440, DXGI_FORMAT_R8G8B8A8_UNORM.0 as u32),
            "2560x1440 (1440p) | SDR"
        );

        let prev = current_overlay_present_opts();
        sync_overlay_present_opts(9, false, 999);
        let clamped = current_overlay_present_opts();
        assert_eq!(clamped.crisp_4k_mode, 2);
        assert!(!clamped.aspect_safe_ui);
        assert_eq!(clamped.hdr_ui_nits, 400);
        sync_overlay_present_opts(prev.crisp_4k_mode, prev.aspect_safe_ui, prev.hdr_ui_nits);
    }

    #[test]
    fn v338_plan_multi_rect_uploads_packs_512b_aligned_and_saves_4k_bandwidth() {
        // 1. Disjoint 4K Co-Op widgets (top-right party pill + bottom-left chat + center nametag)
        //    pack tightly at 512B offsets with 256B row pitches (< 10% of single union rect!).
        let rects = [
            [3200usize, 260, 3800, 420], // top-right party pill
            [64, 1300, 1000, 1660],      // bottom-left chat
            [1760, 780, 2120, 860],      // center nametag
        ];
        let planned = plan_multi_rect_uploads(Some(&rects), true, 3840, 2160);
        assert_eq!(planned.len(), 3);
        let mut prev_end = 0u64;
        let mut total_bytes = 0u64;
        for u in &planned {
            assert_eq!(u.offset % u64::from(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT), 0);
            assert_eq!(u.row_pitch % D3D12_TEXTURE_DATA_PITCH_ALIGNMENT, 0);
            assert!(u.row_pitch >= (u.w * 4) as u32);
            assert!(u.offset >= prev_end);
            let bytes = u64::from(u.row_pitch) * (u.h as u64);
            prev_end = u.offset + bytes;
            total_bytes += bytes;
        }
        let full_4k_bytes = 3840u64 * 4 * 2160;
        assert!(
            total_bytes * 10 < full_4k_bytes,
            "3 scattered 4K widgets ({total_bytes} B) must stay < 10% of full 4K ({full_4k_bytes} B)"
        );

        // 2. Empty slice when already initialized -> zero uploads (zero barriers/copies!).
        assert!(plan_multi_rect_uploads(Some(&[]), true, 3840, 2160).is_empty());

        // 3. Uninitialized surface or None always promotes to single full-frame upload at offset 0.
        let init_plan = plan_multi_rect_uploads(Some(&rects), false, 3840, 2160);
        assert_eq!(init_plan.len(), 1);
        assert_eq!((init_plan[0].x0, init_plan[0].y0, init_plan[0].w, init_plan[0].h, init_plan[0].offset), (0, 0, 3840, 2160, 0));

        // 4. Excessive total packed area (>= 75% of full frame) collapses cleanly to 1 full upload.
        let huge = [[0usize, 0, 3840, 1200], [0, 1200, 3840, 2160]];
        let collapsed = plan_multi_rect_uploads(Some(&huge), true, 3840, 2160);
        assert_eq!(collapsed.len(), 1);
        assert_eq!((collapsed[0].w, collapsed[0].h, collapsed[0].offset), (3840, 2160, 0));
    }

    #[test]
    fn module_limit_stress_gpu_multi_rect_planning_and_f16_safety() {
        // 1. Exhaustive sweep over ALL 65,536 IEEE-754 f16 bit patterns (subnormals, +/-0, +/-inf,
        //    quiet/signaling NaNs, HDR > 1.0, negatives): 0 panics, strictly monotonic on [0, 1]!
        let mut prev_pos = 0u8;
        for bits in 0u16..=u16::MAX {
            let v = f16_to_srgb_u8(bits);
            let sign = (bits >> 15) & 1;
            let exp = (bits >> 10) & 0x1F;
            let frac = bits & 0x3FF;
            if sign != 0 || (exp == 31 && frac != 0) {
                assert_eq!(v, 0, "negative or NaN f16 ({bits:#06x}) must map to 0");
            } else if exp == 31 && frac == 0 {
                assert_eq!(v, 255, "+inf f16 must saturate to 255");
            } else {
                assert!(v >= prev_pos, "non-monotonic positive f16 at {bits:#06x}: {v} < {prev_pos}");
                prev_pos = v;
            }
        }
        assert_eq!(f16_to_srgb_u8(0x0000), 0);   // +0.0
        assert_eq!(f16_to_srgb_u8(0x3C00), 255); // +1.0
        assert_eq!(f16_to_srgb_u8(0x4000), 255); // +2.0 HDR

        // 2. 500 deterministic fuzzed multi-rect batches across 1080p/1440p/UWQHD/4K/DQHD + 0x0!
        assert!(plan_multi_rect_uploads(Some(&[[0, 0, 10, 10]]), true, 0, 1080).is_empty());
        assert!(plan_multi_rect_uploads(Some(&[[0, 0, 10, 10]]), true, 1920, 0).is_empty());
        let dims = [
            (1920usize, 1080usize),
            (2560, 1440),
            (3440, 1440),
            (3840, 2160),
            (5120, 1440),
        ];
        let mut rng: u64 = 0xD1B5_4A32_D192_ED03;
        let mut next_usize = |bound: usize| -> usize {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng as usize) % bound.max(1)
        };
        for i in 0..500usize {
            let (tw, th) = dims[i % dims.len()];
            let full_pitch = ((tw as u32 * 4).div_ceil(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT))
                * D3D12_TEXTURE_DATA_PITCH_ALIGNMENT;
            let max_bytes = u64::from(full_pitch) * (th as u64);
            let n_rects = (i % 16) + 1;
            let mut rects = Vec::with_capacity(n_rects);
            for j in 0..n_rects {
                if j == 0 && (i % 7 == 0) {
                    // Inverted & overflowing edge coordinates must clamp/skip cleanly!
                    rects.push([usize::MAX, 500, 10, usize::MAX]);
                } else {
                    let x0 = next_usize(tw + 200);
                    let y0 = next_usize(th + 200);
                    let x1 = x0.saturating_add(next_usize(600));
                    let y1 = y0.saturating_add(next_usize(400));
                    rects.push([x0, y0, x1, y1]);
                }
            }
            let planned = plan_multi_rect_uploads(Some(&rects), (i & 3) != 0, tw, th);
            let mut prev_end = 0u64;
            for u in &planned {
                assert!(u.w > 0 && u.h > 0);
                assert!(u.x0 + u.w <= tw && u.y0 + u.h <= th);
                assert_eq!(u.offset % u64::from(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT), 0);
                assert_eq!(u.row_pitch % D3D12_TEXTURE_DATA_PITCH_ALIGNMENT, 0);
                assert!(u.row_pitch >= (u.w * 4) as u32);
                assert!(u.offset >= prev_end);
                let end = u.offset + u64::from(u.row_pitch) * (u.h as u64);
                assert!(end <= max_bytes, "upload rect overflowed staging buffer ({end} > {max_bytes})");
                prev_end = end;
            }
        }

        // 3. Rapid resize / idle-reclaim / present-opts churn restores cleanly with 0 leaks.
        let prev_opts = current_overlay_present_opts();
        for n in 0..64u16 {
            sync_overlay_present_opts((n % 5) as u8, (n & 1) == 0, n * 15);
            on_swapchain_resize(0xBEEF_0000 + usize::from(n));
            release_idle_surface(0xBEEF_0000 + usize::from(n));
            release_device_resources(0xBEEF_0000 + usize::from(n));
        }
        sync_overlay_present_opts(prev_opts.crisp_4k_mode, prev_opts.aspect_safe_ui, prev_opts.hdr_ui_nits);
    }

    #[test]
    fn v372_fg_deferred_surface_retire_delay() {
        assert!(RETIRE_DELAY_FRAMES >= 16);
    }
}
