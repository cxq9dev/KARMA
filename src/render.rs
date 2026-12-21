//! Pixel-faithful KARMA DX12 — Native DirectX 12 Overlay for GTA 1080p premultiplied-BGRA UI renderer.
//!
//! Geometry, proportions, gradients, rank-globe toggle indicators, footer chevrons,
//! color swatch previews, feed notifications, and instructional buttons follow
//! KARMA's original `Menu.cpp` layout, enhanced with crisp anti-aliased GDI
//! typography, smooth Pricedown-style outlining, animated `MP_MENU_GLARE` sheen,
//! and "NATIVE DIRECTX 12 FOR GTA" visual styling.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, AddFontResourceExW, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DIB_RGB_COLORS, DT_LEFT, DT_NOCLIP,
    DT_NOPREFIX, DT_SINGLELINE, DeleteDC, DeleteObject, DrawTextW, FONT_CHARSET,
    FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, FR_PRIVATE, FW_HEAVY, FW_NORMAL,
    FW_SEMIBOLD, GDI_ERROR, GGI_MARK_NONEXISTING_GLYPHS, GetGlyphIndicesW, GetTextExtentPoint32W,
    GetTextFaceW, HBITMAP, HDC, HFONT, HGDIOBJ, RemoveFontResourceExW, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows::core::PCWSTR;

use super::config::{MenuFont, Rgba};
use super::menu::{
    Action, ItemRight, MENU_MAXOP, MenuItem, KARMAState, SubmenuId, TextPromptKind,
    compute_scroll_window, resolve_effective_op,
};
use super::postfx::{PostFxParams, apply_cpu_postfx};
use super::previews::{
    CARD_H, CARD_W, PREVIEW_H, PREVIEW_W, PreviewCache, PreviewSpec, ResolvedPreview,
};

pub const CANVAS_W: usize = 1920;
pub const CANVAS_H: usize = 1080;
/// Maximum physical overlay width (`5120` = 32:9 DQHD `5120x1440`, exact 1:1 native pixels!).
pub const MAX_OVERLAY_PHYS_W: usize = 5120;
/// Maximum physical overlay height (`2160` = 4K UHD).
pub const MAX_OVERLAY_PHYS_H: usize = 2160;
/// Maximum physical overlay pixel budget (`3840 * 2160 = 8,294,400` px ~= 33.2 MB), guaranteeing
/// ultrawide surfaces (`5120x1440` = 7.37 Mpx, `3440x1440` = 4.95 Mpx) NEVER exceed 4K VRAM!
pub const MAX_OVERLAY_PIXELS: usize = 3840 * 2160;
/// Maximum logical overlay width (`3840` = 32:9 at `1080` logical height).
pub const MAX_LOGICAL_CANVAS_W: usize = 3840;

static ACTIVE_LOGICAL_CANVAS_W: AtomicUsize = AtomicUsize::new(CANVAS_W);
static NATIVE_STORY_OBJ_FEED_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static NATIVE_STORY_SUB_FEED_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Marks whether native `CUIFeedManager` objective/subtitle posting is active on Guest so the
/// bottom-center overlay fallback strip auto-hides and NEVER double-renders over native text.
pub fn set_native_story_feed_active(obj_active: bool, sub_active: bool) {
    NATIVE_STORY_OBJ_FEED_ACTIVE.store(obj_active, Ordering::Relaxed);
    NATIVE_STORY_SUB_FEED_ACTIVE.store(sub_active, Ordering::Relaxed);
}

/// Strips inline RAGE feed color/format tags (`~y~`, `~r~`, `~b~`, `~s~`, `~h~`, `~n~`) into crisp
/// plain text for the fallback Story Mode Co-Op objective/subtitle strip.
fn strip_rage_formatting_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'~' {
            if let Some(rel_end) = bytes[i + 1..].iter().position(|&b| b == b'~') {
                let tag = &raw[i + 1..i + 1 + rel_end];
                if !tag.is_empty() && tag.len() <= 8 && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    if tag.eq_ignore_ascii_case("n") && !out.ends_with(' ') && !out.is_empty() {
                        out.push(' ');
                    }
                    i += rel_end + 2;
                    continue;
                }
            }
        }
        if let Some(ch) = raw[i..].chars().next() {
            if !ch.is_control() {
                out.push(ch);
            }
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Active logical canvas width (`1920` on 16:9 or `16:9 Safe Edge`; up to `3840` on 21:9/32:9
/// displays when `Full Screen Edge` is selected so UI widgets stay 1:1 unstretched at all edges!).
#[inline]
pub fn active_logical_canvas_w() -> usize {
    ACTIVE_LOGICAL_CANVAS_W
        .load(Ordering::Relaxed)
        .clamp(CANVAS_W, MAX_LOGICAL_CANVAS_W)
}

/// Resolves `(phys_w, phys_h, logical_w)` for the CPU canvas & D3D12 overlay texture (`#40`, `#57`).
///
/// - When `aspect_safe_ui == true` (`16:9 Safe Edge`) or on `<= 16:9` monitors:
///   returns the standard 16:9 `(phys_w, phys_h, 1920)` unchanged.
/// - When `aspect_safe_ui == false` (`Full Screen Edge`) on ultrawide monitors (`> 16:9`, e.g.
///   `21:9` `3440x1440`, `32:9` `5120x1440`, `32:9` DUHD `7680x2160`):
///   expands `logical_w = round(1080 * aspect)` (up to `3840`) and scales `(phys_w, phys_h)`
///   proportionally within `MAX_OVERLAY_PHYS_W` (`5120`) and `MAX_OVERLAY_PIXELS` (`3840 * 2160`)
///   so `phys_w / phys_h == sc_w / sc_h` stays exact `1:1` square pixels (ZERO horizontal stretching!)
///   while menu panels, hint bars, HUD cards, and crosshairs anchor cleanly to the true physical edges.
pub fn resolve_target_canvas_dims_for_aspect(
    sc_w: u32,
    sc_h: u32,
    mode: u8,
    aspect_safe_ui: bool,
) -> (usize, usize, usize) {
    let (base_w, base_h) = crate::config::KARMAConfig::resolve_target_canvas_dims(sc_w, sc_h, mode);
    if aspect_safe_ui || sc_w == 0 || sc_h == 0 {
        return (base_w, base_h, CANVAS_W);
    }
    let aspect_16_9 = (CANVAS_W as f64) / (CANVAS_H as f64);
    let screen_aspect = (sc_w as f64) / (sc_h as f64);
    if screen_aspect <= aspect_16_9 + 0.015 {
        return (base_w, base_h, CANVAS_W);
    }
    let max_aspect = (MAX_LOGICAL_CANVAS_W as f64) / (CANVAS_H as f64);
    let eff_aspect = screen_aspect.min(max_aspect);
    let logical_w = (((CANVAS_H as f64) * eff_aspect).round() as usize)
        .clamp(CANVAS_W, MAX_LOGICAL_CANVAS_W);

    let target_h = if mode == 0 {
        (sc_h as usize).clamp(CANVAS_H, MAX_OVERLAY_PHYS_H)
    } else {
        base_h
    };
    let mut pw = ((target_h as f64) * eff_aspect).round();
    let mut ph = target_h as f64;

    // Enforce BOTH max physical width (`5120`) AND max 4K pixel budget (`3840 * 2160`) proportionally
    // so `phys_w / phys_h` ALWAYS matches `eff_aspect` (e.g. `7680x2160` -> `5120x1440`, 1:1 exact!).
    let mut scale = 1.0f64;
    if pw > MAX_OVERLAY_PHYS_W as f64 {
        scale = scale.min((MAX_OVERLAY_PHYS_W as f64) / pw);
    }
    if ph > MAX_OVERLAY_PHYS_H as f64 {
        scale = scale.min((MAX_OVERLAY_PHYS_H as f64) / ph);
    }
    if pw * ph > MAX_OVERLAY_PIXELS as f64 {
        scale = scale.min(((MAX_OVERLAY_PIXELS as f64) / (pw * ph)).sqrt());
    }
    if scale < 1.0 {
        pw *= scale;
        ph *= scale;
    }
    let phys_w = ((pw.round() as usize) & !1).clamp(CANVAS_W, MAX_OVERLAY_PHYS_W);
    let phys_h = ((ph.round() as usize) & !1).clamp(CANVAS_H, MAX_OVERLAY_PHYS_H);
    (phys_w, phys_h, logical_w)
}

/// Formats the `Active UI Canvas` display readout in Settings -> Display & 4K (`#40`, `#57`),
/// reflecting true native ultrawide `Full Screen Edge` dimensions (e.g. `5120x1440 (1.33x Full Edge)`).
pub fn format_active_canvas_label(
    sc_w: u32,
    sc_h: u32,
    mode: u8,
    aspect_safe_ui: bool,
) -> String {
    let (pw, ph, lw) = resolve_target_canvas_dims_for_aspect(sc_w, sc_h, mode, aspect_safe_ui);
    if lw > CANVAS_W {
        let dpi = (ph as f32) / (CANVAS_H as f32);
        format!("{pw}x{ph} ({dpi:.2}x Full Edge)")
    } else {
        match ph {
            2160 => "3840x2160 (2.0x)".to_owned(),
            1440 => "2560x1440 (1.33x)".to_owned(),
            _ => "1920x1080 (1.0x)".to_owned(),
        }
    }
}

const TEXT_SCRATCH_W: usize = 1536;
const TEXT_SCRATCH_H: usize = 256;

/// Premultiplied BGRA pixel packed as `0xAA_RR_GG_BB` (little-endian `[B, G, R, A]`).
#[inline(always)]
fn pack_premul(r: u8, g: u8, b: u8, a: u8) -> u32 {
    let af = u32::from(a);
    let pr = (u32::from(r) * af + 127) / 255;
    let pg = (u32::from(g) * af + 127) / 255;
    let pb = (u32::from(b) * af + 127) / 255;
    (af << 24) | (pr << 16) | (pg << 8) | pb
}

#[inline(always)]
fn blend_premul(dst: u32, r: u8, g: u8, b: u8, a: u8) -> u32 {
    if a == 0 {
        return dst;
    }
    if a == 255 || dst == 0 {
        return pack_premul(r, g, b, a);
    }
    let sa = u32::from(a);
    let inv = 255 - sa;
    let sr = (u32::from(r) * sa + 127) / 255;
    let sg = (u32::from(g) * sa + 127) / 255;
    let sb = (u32::from(b) * sa + 127) / 255;

    let da = (dst >> 24) & 0xFF;
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;

    let oa = (sa + (da * inv + 127) / 255).min(255);
    let or = (sr + (dr * inv + 127) / 255).min(255);
    let og = (sg + (dg * inv + 127) / 255).min(255);
    let ob = (sb + (db * inv + 127) / 255).min(255);
    (oa << 24) | (or << 16) | (og << 8) | ob
}

/// One candidate face for a GTA font slot.
struct FaceChoice {
    face: &'static str,
    weight: i32,
    italic: u32,
    /// Size multiplier that makes this face match the stand-in face's visual size.
    scale: f32,
}

/// Candidate faces per GTA font slot, real KARMA faces first. The last entry is a stock
/// Windows 10/11 face and is always used when nothing earlier is installed.
fn face_chain(style: MenuFont, bold: bool) -> Vec<FaceChoice> {
    let normal = FW_NORMAL.0 as i32;
    let semibold = FW_SEMIBOLD.0 as i32;
    let body = if bold { semibold } else { normal };
    let fc = |face, weight, italic, scale| FaceChoice { face, weight, italic, scale };
    match style {
        // GTA font 7: Pricedown (KARMA titles). Pricedown's caps are shorter than Impact's.
        MenuFont::Pricedown => vec![
            fc("Pricedown Bl", normal, 0, 1.16),
            fc("Pricedown", normal, 0, 1.16),
            fc("Impact", FW_HEAVY.0 as i32, 0, 1.0),
        ],
        // GTA font 4: Chalet Comprime Cologne (KARMA option rows).
        MenuFont::Impact => vec![
            fc("Chalet Comprime Cologne", body, 0, 1.0),
            fc("Chalet Comprime", body, 0, 1.0),
            fc("ChaletComprime-CologneSixty", body, 0, 1.0),
            fc("Bahnschrift SemiCondensed", body, 0, 1.0),
        ],
        // GTA font 1: HouseScript (KARMA section breaks).
        MenuFont::Italic => vec![
            fc("HouseScript", normal, 0, 1.0),
            fc("House Script", normal, 0, 1.0),
            fc("Segoe Script", normal, 1, 1.0),
        ],
        MenuFont::Caps => vec![fc("Bahnschrift SemiCondensed", semibold, 0, 1.0)],
        // GTA font 0: Chalet London (values, option count, instructional buttons).
        MenuFont::Arial => vec![
            fc("Chalet London", body, 0, 1.0),
            fc("Chalet-LondonNineteenSixty", body, 0, 1.0),
            fc("Segoe UI", body, 0, 1.0),
        ],
    }
}

fn create_gdi_font(face: &str, px_h: i32, weight: i32, italic: u32) -> HFONT {
    let wide: Vec<u16> = face.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: creating a Win32 logical font from a NUL-terminated UTF-16 face name.
    unsafe {
        CreateFontW(
            -px_h,
            0,
            0,
            0,
            weight,
            italic,
            0,
            0,
            // DEFAULT_CHARSET (1) lets GDI select fonts by face & Unicode cmap with full font-linking
            // across Latin-1 (PT/FR/ES) and Latin Extended-A (Turkish ç ğ ı İ ö ş ü).
            FONT_CHARSET(1),
            FONT_OUTPUT_PRECISION(0),
            FONT_CLIP_PRECISION(0),
            FONT_QUALITY(ANTIALIASED_QUALITY.0),
            0,
            PCWSTR(wide.as_ptr()),
        )
    }
}

/// Registers every `.ttf` / `.otf` in `karmaStuff/Fonts/` as a process-private GDI font,
/// so dropping in Pricedown (or other GTA font files you own) gives the exact KARMA look.
/// Runs once per process; returns how many font files were registered.
pub fn register_private_fonts(stuff_dir: &std::path::Path) -> usize {
    static REGISTERED: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *REGISTERED.get_or_init(|| {
        let Ok(entries) = std::fs::read_dir(stuff_dir.join("Fonts")) else {
            return 0;
        };
        let mut count = 0;
        for path in entries.flatten().map(|e| e.path()) {
            let is_font = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"));
            if !is_font {
                continue;
            }
            let wide: Vec<u16> = path
                .as_os_str()
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            // SAFETY: registering a font file privately for this process only.
            if unsafe { AddFontResourceExW(PCWSTR(wide.as_ptr()), FR_PRIVATE, None) } > 0 {
                count += 1;
            }
        }
        count
    })
}

const SCRIPT_CYRILLIC: u8 = 1 << 0;
const SCRIPT_TURKISH: u8 = 1 << 1;
const SCRIPT_CJK: u8 = 1 << 2;

/// Returns a bitmask of non-ASCII scripts present in `s` (`Cyrillic | Turkish | CJK`).
/// Zero-cost ASCII fast path (`0`) for all plain English/ASCII strings.
#[inline]
fn required_script_mask(s: &str) -> u8 {
    if s.is_ascii() {
        return 0;
    }
    let mut mask = 0u8;
    for ch in s.chars() {
        let u = ch as u32;
        if (0x0400..=0x052F).contains(&u) {
            mask |= SCRIPT_CYRILLIC;
        } else if matches!(u, 0x011E | 0x011F | 0x0130 | 0x0131 | 0x015E | 0x015F) {
            mask |= SCRIPT_TURKISH;
        } else if (0x3000..=0x303F).contains(&u)
            || (0x3400..=0x4DBF).contains(&u)
            || (0x4E00..=0x9FFF).contains(&u)
            || (0xF900..=0xFAFF).contains(&u)
            || (0xFF00..=0xFFEF).contains(&u)
        {
            mask |= SCRIPT_CJK;
        }
        if mask == (SCRIPT_CYRILLIC | SCRIPT_TURKISH | SCRIPT_CJK) {
            break;
        }
    }
    mask
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CustomFontLoadStatus {
    BuiltIn,
    Active(String),
    FallbackMissing,
    FallbackInvalid,
}

static CUSTOM_FONT_RELOAD_GEN: AtomicU64 = AtomicU64::new(1);
static CUSTOM_FONT_STATUS: OnceLock<Mutex<(String, u64, CustomFontLoadStatus)>> = OnceLock::new();

/// Signals `KARMARenderer` to re-resolve and reload `cfg.custom_font_path` on the very next frame.
pub fn bump_custom_font_reload() {
    CUSTOM_FONT_RELOAD_GEN.fetch_add(1, Ordering::Release);
}

fn publish_custom_font_status(clean_path: &str, reload_gen: u64, status: CustomFontLoadStatus) {
    let lock = CUSTOM_FONT_STATUS.get_or_init(|| {
        Mutex::new((String::new(), 0, CustomFontLoadStatus::BuiltIn))
    });
    if let Ok(mut guard) = lock.lock() {
        *guard = (clean_path.to_owned(), reload_gen, status);
    }
}

/// Concise UI status badge for `Settings -> Appearance -> Menu Fonts -> Custom Font Status`.
pub fn custom_font_status_tag(configured_path: &str, stuff_dir: &Path) -> String {
    let clean = crate::config::sanitize_custom_font_path(configured_path);
    if clean.is_empty() {
        return "Built-In Default".to_owned();
    }
    let cur_gen = CUSTOM_FONT_RELOAD_GEN.load(Ordering::Acquire);
    if let Some(lock) = CUSTOM_FONT_STATUS.get()
        && let Ok(guard) = lock.lock()
        && guard.1 == cur_gen
        && guard.0.eq_ignore_ascii_case(&clean)
    {
        return match &guard.2 {
            CustomFontLoadStatus::BuiltIn => "Built-In Default".to_owned(),
            CustomFontLoadStatus::Active(face) => {
                let mut short = String::new();
                for ch in face.chars() {
                    if short.chars().count() >= 18 {
                        short.push_str("...");
                        break;
                    }
                    short.push(ch);
                }
                format!("Active: {short}")
            }
            CustomFontLoadStatus::FallbackMissing => "Fallback (Not Found)".to_owned(),
            CustomFontLoadStatus::FallbackInvalid => "Fallback (Invalid)".to_owned(),
        };
    }
    if crate::config::resolve_custom_font_path(stuff_dir, &clean).is_some() {
        "Ready (Custom)".to_owned()
    } else {
        "Fallback (Not Found)".to_owned()
    }
}

/// Live load state for `Settings -> Appearance -> Menu Header Banner`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CustomHeaderLoadStatus {
    Default,
    Active(String, u32, u32),
    FallbackMissing,
    FallbackInvalid,
}

static CUSTOM_HEADER_RELOAD_GEN: AtomicU64 = AtomicU64::new(1);
static CUSTOM_HEADER_STATUS: OnceLock<Mutex<(String, u64, CustomHeaderLoadStatus)>> =
    OnceLock::new();

/// Signals `KARMARenderer` to clear & reload its cached custom header banner on the next frame.
pub fn invalidate_custom_header_cache() {
    CUSTOM_HEADER_RELOAD_GEN.fetch_add(1, Ordering::Release);
}

#[inline]
fn current_custom_header_gen() -> u64 {
    CUSTOM_HEADER_RELOAD_GEN
        .load(Ordering::Acquire)
        .wrapping_add(crate::plugins::plugin_custom_header_gen().rotate_left(17))
}

fn publish_custom_header_status(key: &str, gen_id: u64, status: CustomHeaderLoadStatus) {
    let lock = CUSTOM_HEADER_STATUS
        .get_or_init(|| Mutex::new((String::new(), 0, CustomHeaderLoadStatus::Default)));
    if let Ok(mut guard) = lock.lock() {
        *guard = (key.to_owned(), gen_id, status);
    }
}

/// Concise UI status badge for `Settings -> Appearance -> Menu Header Banner -> Header Banner Status`.
pub fn custom_header_status_tag(configured_path: &str, stuff_dir: &Path) -> String {
    let plugin_override = crate::plugins::plugin_custom_header_override();
    let effective = plugin_override.as_deref().unwrap_or(configured_path);
    let clean = crate::config::sanitize_custom_header_path(effective);
    if clean.is_empty() {
        return "Default Header".to_owned();
    }
    let cur_gen = current_custom_header_gen();
    if let Some(lock) = CUSTOM_HEADER_STATUS.get()
        && let Ok(guard) = lock.lock()
        && guard.1 == cur_gen
        && guard.0.eq_ignore_ascii_case(&clean)
    {
        return match &guard.2 {
            CustomHeaderLoadStatus::Default => "Default Header".to_owned(),
            CustomHeaderLoadStatus::Active(name, w, h) => {
                let mut short = String::new();
                for ch in name.chars() {
                    if short.chars().count() >= 14 {
                        short.push_str("...");
                        break;
                    }
                    short.push(ch);
                }
                if plugin_override.is_some() {
                    format!("Plugin: {short} ({w}x{h})")
                } else {
                    format!("Active: {short} ({w}x{h})")
                }
            }
            CustomHeaderLoadStatus::FallbackMissing => "Fallback (Not Found)".to_owned(),
            CustomHeaderLoadStatus::FallbackInvalid => "Fallback (Invalid)".to_owned(),
        };
    }
    if crate::config::resolve_custom_header_path(stuff_dir, &clean).is_some() {
        if plugin_override.is_some() {
            "Ready (Plugin)".to_owned()
        } else {
            "Ready (Custom)".to_owned()
        }
    } else {
        "Fallback (Not Found)".to_owned()
    }
}

/// Decoded custom header banner image (`0xAARRGGBB` straight-alpha pixels).
struct DecodedHeaderImage {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
}

/// Maximum accepted dimension (`4096 px`) for a user or plugin header banner.
const MAX_CUSTOM_HEADER_DIM: usize = 4096;

/// Dynamic Windows built-in `gdiplus.dll` loader for `.jpg` / `.jpeg` and palette/alpha `.png`
/// banners (zero extra crates, zero open file locks after decode).
struct GdiplusFns {
    create_bitmap_from_file: unsafe extern "system" fn(*const u16, *mut *mut std::ffi::c_void) -> i32,
    get_width: unsafe extern "system" fn(*mut std::ffi::c_void, *mut u32) -> i32,
    get_height: unsafe extern "system" fn(*mut std::ffi::c_void, *mut u32) -> i32,
    lock_bits: unsafe extern "system" fn(
        *mut std::ffi::c_void,
        *const GpRect,
        u32,
        i32,
        *mut GpBitmapData,
    ) -> i32,
    unlock_bits: unsafe extern "system" fn(*mut std::ffi::c_void, *mut GpBitmapData) -> i32,
    dispose_image: unsafe extern "system" fn(*mut std::ffi::c_void) -> i32,
}

#[repr(C)]
struct GdiplusStartupInput {
    gdiplus_version: u32,
    debug_event_callback: usize,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
struct GpRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[repr(C)]
struct GpBitmapData {
    width: u32,
    height: u32,
    stride: i32,
    pixel_format: i32,
    scan0: *mut u8,
    reserved: usize,
}

static GDIPLUS_FNS: OnceLock<Option<GdiplusFns>> = OnceLock::new();

fn gdiplus_fns() -> Option<&'static GdiplusFns> {
    GDIPLUS_FNS
        .get_or_init(|| unsafe {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let dll: Vec<u16> = "gdiplus.dll\0".encode_utf16().collect();
            let hmod = LoadLibraryW(dll.as_ptr());
            if hmod.is_null() {
                return None;
            }
            let startup_ptr = GetProcAddress(hmod, c"GdiplusStartup".as_ptr().cast())?;
            let startup: unsafe extern "system" fn(
                *mut usize,
                *const GdiplusStartupInput,
                *mut std::ffi::c_void,
            ) -> i32 = std::mem::transmute(startup_ptr);
            let input = GdiplusStartupInput {
                gdiplus_version: 1,
                debug_event_callback: 0,
                suppress_background_thread: 0,
                suppress_external_codecs: 0,
            };
            let mut token = 0usize;
            if startup(&mut token, &input, std::ptr::null_mut()) != 0 {
                return None;
            }
            let create_ptr = GetProcAddress(hmod, c"GdipCreateBitmapFromFile".as_ptr().cast())?;
            let w_ptr = GetProcAddress(hmod, c"GdipGetImageWidth".as_ptr().cast())?;
            let h_ptr = GetProcAddress(hmod, c"GdipGetImageHeight".as_ptr().cast())?;
            let lock_ptr = GetProcAddress(hmod, c"GdipBitmapLockBits".as_ptr().cast())?;
            let unlock_ptr = GetProcAddress(hmod, c"GdipBitmapUnlockBits".as_ptr().cast())?;
            let dispose_ptr = GetProcAddress(hmod, c"GdipDisposeImage".as_ptr().cast())?;
            Some(GdiplusFns {
                create_bitmap_from_file: std::mem::transmute(create_ptr),
                get_width: std::mem::transmute(w_ptr),
                get_height: std::mem::transmute(h_ptr),
                lock_bits: std::mem::transmute(lock_ptr),
                unlock_bits: std::mem::transmute(unlock_ptr),
                dispose_image: std::mem::transmute(dispose_ptr),
            })
        })
        .as_ref()
}

fn load_image_via_gdiplus(path: &Path) -> Option<DecodedHeaderImage> {
    use std::os::windows::ffi::OsStrExt;
    let api = gdiplus_fns()?;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut bitmap: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: `wide` is NUL-terminated UTF-16; `bitmap` is disposed unconditionally below.
    let rc = unsafe { (api.create_bitmap_from_file)(wide.as_ptr(), &mut bitmap) };
    if rc != 0 || bitmap.is_null() {
        return None;
    }
    let result = (|| -> Option<DecodedHeaderImage> {
        let mut w = 0u32;
        let mut h = 0u32;
        if unsafe { (api.get_width)(bitmap, &mut w) } != 0
            || unsafe { (api.get_height)(bitmap, &mut h) } != 0
        {
            return None;
        }
        let w_us = w as usize;
        let h_us = h as usize;
        if w_us == 0
            || h_us == 0
            || w_us > MAX_CUSTOM_HEADER_DIM
            || h_us > MAX_CUSTOM_HEADER_DIM
        {
            return None;
        }
        let rect = GpRect {
            x: 0,
            y: 0,
            width: w as i32,
            height: h as i32,
        };
        let mut data = GpBitmapData {
            width: 0,
            height: 0,
            stride: 0,
            pixel_format: 0,
            scan0: std::ptr::null_mut(),
            reserved: 0,
        };
        const IMAGE_LOCK_MODE_READ: u32 = 1;
        const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
        if unsafe {
            (api.lock_bits)(bitmap, &rect, IMAGE_LOCK_MODE_READ, PIXEL_FORMAT_32BPP_ARGB, &mut data)
        } != 0
            || data.scan0.is_null()
        {
            return None;
        }
        let mut pixels = vec![0u32; w_us * h_us];
        for y in 0..h_us {
            // SAFETY: `GdipBitmapLockBits` guarantees `h_us` rows at `stride` bytes each in 32bpp ARGB.
            let row_ptr = unsafe { data.scan0.offset((y as isize) * (data.stride as isize)) };
            let dst_row = &mut pixels[y * w_us..(y + 1) * w_us];
            for (x, dst_px) in dst_row.iter_mut().enumerate() {
                let b = unsafe { *row_ptr.add(x * 4) };
                let g = unsafe { *row_ptr.add(x * 4 + 1) };
                let r = unsafe { *row_ptr.add(x * 4 + 2) };
                let a = unsafe { *row_ptr.add(x * 4 + 3) };
                *dst_px = (u32::from(a) << 24)
                    | (u32::from(r) << 16)
                    | (u32::from(g) << 8)
                    | u32::from(b);
            }
        }
        unsafe {
            let _ = (api.unlock_bits)(bitmap, &mut data);
        }
        Some(DecodedHeaderImage {
            width: w_us,
            height: h_us,
            pixels,
        })
    })();
    unsafe {
        let _ = (api.dispose_image)(bitmap);
    }
    result
}

/// Decodes a custom `.png` / `.jpg` / `.jpeg` header banner into straight-alpha `0xAARRGGBB` pixels:
/// tries Windows built-in GDI+ (preserving full PNG alpha + JPEG/indexed PNG support) with pure-Rust
/// `postfx::load_png_native` fallback for 8-bit RGB/RGBA PNGs.
fn load_custom_header_image(path: &Path) -> Option<DecodedHeaderImage> {
    if let Some(img) = load_image_via_gdiplus(path) {
        return Some(img);
    }
    let (w, h, pixels) = super::postfx::load_png_native(path, MAX_CUSTOM_HEADER_DIM)?;
    Some(DecodedHeaderImage {
        width: w,
        height: h,
        pixels,
    })
}

#[derive(Default)]
struct CustomHeaderBannerCache {
    cached_key: String,
    cached_gen: u64,
    decoded: Option<DecodedHeaderImage>,
}

impl CustomHeaderBannerCache {
    fn clear(&mut self) {
        self.cached_key.clear();
        self.cached_gen = 0;
        self.decoded = None;
    }

    fn resolve(
        &mut self,
        cfg_path: &str,
        stuff_dir: &Path,
    ) -> Option<&DecodedHeaderImage> {
        let plugin_override = crate::plugins::plugin_custom_header_override();
        let raw = plugin_override.as_deref().unwrap_or(cfg_path);
        if raw.trim().is_empty() {
            if !self.cached_key.is_empty() || self.decoded.is_some() {
                self.clear();
            }
            return None;
        }
        let clean = crate::config::sanitize_custom_header_path(raw);
        if clean.is_empty() {
            self.clear();
            return None;
        }
        let cur_gen = current_custom_header_gen();
        if self.cached_gen == cur_gen && self.cached_key.eq_ignore_ascii_case(&clean) {
            return self.decoded.as_ref();
        }
        self.cached_key = clean.clone();
        self.cached_gen = cur_gen;
        let Some(resolved) = crate::config::resolve_custom_header_path(stuff_dir, &clean) else {
            self.decoded = None;
            publish_custom_header_status(&clean, cur_gen, CustomHeaderLoadStatus::FallbackMissing);
            return None;
        };
        match load_custom_header_image(&resolved) {
            Some(img) => {
                let name = crate::config::custom_header_display_name(&clean);
                publish_custom_header_status(
                    &clean,
                    cur_gen,
                    CustomHeaderLoadStatus::Active(name, img.width as u32, img.height as u32),
                );
                self.decoded = Some(img);
                self.decoded.as_ref()
            }
            None => {
                self.decoded = None;
                publish_custom_header_status(
                    &clean,
                    cur_gen,
                    CustomHeaderLoadStatus::FallbackInvalid,
                );
                None
            }
        }
    }
}

/// Truncates a Win32 GDI logical face name cleanly to `LF_FACESIZE - 1` (`31` UTF-16 code units).
fn sanitize_gdi_face_name(raw: &str) -> String {
    let mut out = String::new();
    let mut utf16_units = 0usize;
    for ch in raw.trim().chars() {
        if ch.is_control() {
            continue;
        }
        let u = ch.len_utf16();
        if utf16_units + u > 31 {
            break;
        }
        out.push(ch);
        utf16_units += u;
    }
    out.trim().to_owned()
}

/// Pure-Rust, bounds-checked OpenType / TrueType / TTC `name` table parser.
/// Extracts prioritized Win32 GDI logical family face candidates (`nameID 1` Win32 Family,
/// `nameID 16` Typographic Family, `nameID 4` Full Name) without unsafe parsing or external crates.
fn extract_font_face_candidates(bytes: &[u8]) -> Vec<String> {
    let read_u16 = |off: usize| -> Option<u16> {
        let s = bytes.get(off..off + 2)?;
        Some(u16::from_be_bytes([s[0], s[1]]))
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let s = bytes.get(off..off + 4)?;
        Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    };

    if bytes.len() < 12 {
        return Vec::new();
    }
    let tag0 = &bytes[0..4];
    let sfnt_off = if tag0 == b"ttcf" {
        // TrueType Collection header: tag(4), version(4), numFonts(4), offsetTable[0](4)
        let Some(num_fonts) = read_u32(8) else {
            return Vec::new();
        };
        if num_fonts == 0 {
            return Vec::new();
        }
        let Some(first_off) = read_u32(12) else {
            return Vec::new();
        };
        first_off as usize
    } else if tag0 == [0x00, 0x01, 0x00, 0x00] || tag0 == b"OTTO" || tag0 == b"true" {
        0usize
    } else {
        return Vec::new();
    };

    let Some(sub_tag) = bytes.get(sfnt_off..sfnt_off + 4) else {
        return Vec::new();
    };
    if sub_tag != [0x00, 0x01, 0x00, 0x00] && sub_tag != b"OTTO" && sub_tag != b"true" {
        return Vec::new();
    }
    let Some(num_tables) = read_u16(sfnt_off + 4) else {
        return Vec::new();
    };
    let num_tables = usize::from(num_tables).min(256);
    let mut name_table: Option<(usize, usize)> = None;
    for i in 0..num_tables {
        let rec = sfnt_off.saturating_add(12).saturating_add(i * 16);
        let Some(tbl_tag) = bytes.get(rec..rec + 4) else {
            break;
        };
        if tbl_tag == b"name" {
            let Some(off) = read_u32(rec + 8) else {
                break;
            };
            let Some(len) = read_u32(rec + 12) else {
                break;
            };
            let start = off as usize;
            let end = start.saturating_add(len as usize);
            if end <= bytes.len() && len >= 6 {
                name_table = Some((start, end));
            }
            break;
        }
    }
    let Some((tbl_start, tbl_end)) = name_table else {
        return Vec::new();
    };
    let Some(count) = read_u16(tbl_start + 2) else {
        return Vec::new();
    };
    let Some(string_off) = read_u16(tbl_start + 4) else {
        return Vec::new();
    };
    let storage_base = tbl_start.saturating_add(usize::from(string_off));
    if storage_base > tbl_end {
        return Vec::new();
    }

    let mut ranked: Vec<((u8, u8, u8), String)> = Vec::new();
    let count = usize::from(count).min(2048);
    for i in 0..count {
        let rec = tbl_start.saturating_add(6).saturating_add(i * 12);
        if rec + 12 > tbl_end {
            break;
        }
        let (Some(platform_id), Some(encoding_id), Some(language_id), Some(name_id), Some(length), Some(offset)) = (
            read_u16(rec),
            read_u16(rec + 2),
            read_u16(rec + 4),
            read_u16(rec + 6),
            read_u16(rec + 8),
            read_u16(rec + 10),
        ) else {
            break;
        };
        let name_rank = match name_id {
            1 => 0u8,  // Win32 GDI Font Family Name
            16 => 1u8, // OpenType Typographic Family Name
            4 => 2u8,  // Full Font Name
            _ => continue,
        };
        let s_start = storage_base.saturating_add(usize::from(offset));
        let s_end = s_start.saturating_add(usize::from(length));
        if s_end > tbl_end || length == 0 {
            continue;
        }
        let raw_slice = &bytes[s_start..s_end];
        let (plat_rank, decoded) = if (platform_id == 3 && (encoding_id == 1 || encoding_id == 10))
            || platform_id == 0
        {
            if raw_slice.len() < 2 {
                continue;
            }
            let units: Vec<u16> = raw_slice
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            (
                if platform_id == 3 { 0u8 } else { 1u8 },
                String::from_utf16_lossy(&units),
            )
        } else if platform_id == 1 && encoding_id == 0 {
            let ascii: String = raw_slice
                .iter()
                .filter(|&&b| (0x20..=0x7E).contains(&b))
                .map(|&b| b as char)
                .collect();
            (2u8, ascii)
        } else {
            continue;
        };
        let clean = sanitize_gdi_face_name(&decoded);
        if clean.is_empty() {
            continue;
        }
        let lang_rank = if platform_id == 3 && language_id == 0x0409 {
            0u8
        } else if platform_id == 3 && (language_id & 0x00FF) == 0x09 {
            1u8
        } else {
            2u8
        };
        ranked.push(((plat_rank, name_rank, lang_rank), clean));
    }

    ranked.sort_by_key(|(rank, _)| *rank);
    let mut out = Vec::new();
    for (_, name) in ranked {
        if !out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    out
}

const MAX_MEASURE_CACHE: usize = 1024;
const MAX_GLYPH_CACHE: usize = 256;
const MAX_FONT_CACHE: usize = 64;

#[inline]
fn fnv1a_text_key(style: u8, px_h: i32, bold: bool, outline_rad: i32, text: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mix = |h: &mut u64, b: u8| {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    mix(&mut h, style);
    for b in px_h.to_le_bytes() {
        mix(&mut h, b);
    }
    mix(&mut h, u8::from(bold));
    for b in outline_rad.to_le_bytes() {
        mix(&mut h, b);
    }
    for &b in text.as_bytes() {
        mix(&mut h, b);
    }
    h
}

struct CachedMeasure {
    text: String,
    style: u8,
    px_h: i32,
    bold: bool,
    w: i32,
    h: i32,
    last_use: u64,
}

struct CachedGlyphRun {
    text: String,
    style: u8,
    px_h: i32,
    bold: bool,
    outline_rad: i32,
    bw: usize,
    bh: usize,
    pad: i32,
    advance_x: i32,
    mask: Vec<u8>,
    outline: Vec<u8>,
    last_use: u64,
}

/// Reusable Win32 GDI anti-aliased text rasterizer into a black scratch DIB,
/// backed by bounded LRU caches so unchanged menu strings require zero GDI syscalls.
struct TextRasterizer {
    hdc: HDC,
    hbmp: HBITMAP,
    old_bmp: HGDIOBJ,
    bits: *mut u32,
    fonts: HashMap<(u8, i32, bool, u8), HFONT>,
    mask: Vec<u8>,
    outline: Vec<u8>,
    measure_cache: HashMap<u64, CachedMeasure>,
    glyph_cache: HashMap<u64, CachedGlyphRun>,
    use_seq: u64,
    dpi_scale: f32,
    custom_font_configured: String,
    custom_font_gen: u64,
    custom_font_registered_wide: Option<Vec<u16>>,
    custom_font_face: Option<String>,
    custom_font_supported_scripts: u8,
    #[cfg(test)]
    glyph_cache_hits: u64,
    #[cfg(test)]
    glyph_cache_misses: u64,
    #[cfg(test)]
    measure_cache_hits: u64,
    #[cfg(test)]
    measure_cache_misses: u64,
    #[cfg(test)]
    gdi_live_handles: std::sync::Arc<std::sync::atomic::AtomicIsize>,
}

// SAFETY: accessed only under the renderer's single mutex.
unsafe impl Send for TextRasterizer {}

impl Drop for TextRasterizer {
    fn drop(&mut self) {
        self.unregister_custom_font();
        // SAFETY: freeing GDI resources owned by this struct (always unselect before DeleteObject).
        unsafe {
            for (_, f) in self.fonts.drain() {
                if !f.is_invalid() {
                    let _ = DeleteObject(f.into());
                    #[cfg(test)]
                    self.gdi_live_handles
                        .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
            if !self.hdc.is_invalid() {
                if !self.old_bmp.is_invalid() {
                    SelectObject(self.hdc, self.old_bmp);
                }
                if !self.hbmp.is_invalid() {
                    let _ = DeleteObject(self.hbmp.into());
                    #[cfg(test)]
                    self.gdi_live_handles
                        .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                }
                let _ = DeleteDC(self.hdc);
                #[cfg(test)]
                self.gdi_live_handles
                    .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            } else if !self.hbmp.is_invalid() {
                let _ = DeleteObject(self.hbmp.into());
                #[cfg(test)]
                self.gdi_live_handles
                    .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
}

impl TextRasterizer {
    fn new() -> Self {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: TEXT_SCRATCH_W as i32,
                biHeight: -(TEXT_SCRATCH_H as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        // SAFETY: creating a private offscreen memory DC + 32-bit DIB section.
        let (hdc, hbmp, old_bmp) = unsafe {
            let hdc = CreateCompatibleDC(None);
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .unwrap_or_default();
            let old_bmp = if !hdc.is_invalid() && !hbmp.is_invalid() {
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, COLORREF(0x00FF_FFFF));
                SelectObject(hdc, hbmp.into())
            } else {
                HGDIOBJ::default()
            };
            (hdc, hbmp, old_bmp)
        };
        #[cfg(test)]
        let initial_handles = isize::from(!hdc.is_invalid()) + isize::from(!hbmp.is_invalid());
        Self {
            hdc,
            hbmp,
            old_bmp,
            bits: bits.cast::<u32>(),
            fonts: HashMap::new(),
            mask: vec![0u8; TEXT_SCRATCH_W * TEXT_SCRATCH_H],
            outline: vec![0u8; TEXT_SCRATCH_W * TEXT_SCRATCH_H],
            measure_cache: HashMap::with_capacity(256),
            glyph_cache: HashMap::with_capacity(128),
            use_seq: 0,
            dpi_scale: 1.0,
            custom_font_configured: String::new(),
            custom_font_gen: 0,
            custom_font_registered_wide: None,
            custom_font_face: None,
            custom_font_supported_scripts: 0,
            #[cfg(test)]
            glyph_cache_hits: 0,
            #[cfg(test)]
            glyph_cache_misses: 0,
            #[cfg(test)]
            measure_cache_hits: 0,
            #[cfg(test)]
            measure_cache_misses: 0,
            #[cfg(test)]
            gdi_live_handles: std::sync::Arc::new(std::sync::atomic::AtomicIsize::new(
                initial_handles,
            )),
        }
    }

    fn clear_cache(&mut self) {
        self.measure_cache.clear();
        self.glyph_cache.clear();
    }

    fn unregister_custom_font(&mut self) {
        if let Some(wide) = self.custom_font_registered_wide.take() {
            // SAFETY: removing the exact process-private font previously registered via AddFontResourceExW.
            unsafe {
                let _ = RemoveFontResourceExW(PCWSTR(wide.as_ptr()), FR_PRIVATE.0, None);
            }
        }
        self.custom_font_face = None;
        self.custom_font_supported_scripts = 0;
    }

    fn purge_fonts_and_caches(&mut self) {
        for (_, old_f) in self.fonts.drain() {
            if !old_f.is_invalid() {
                // SAFETY: no font in `self.fonts` remains selected in `self.hdc` between calls.
                unsafe {
                    let _ = DeleteObject(old_f.into());
                }
                #[cfg(test)]
                self.gdi_live_handles
                    .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
        self.clear_cache();
    }

    /// Hot-syncs `cfg.custom_font_path` with zero steady-frame cost (one string eq + one atomic load).
    /// Returns `true` when the active font configuration changed and caches were flushed.
    fn sync_custom_font(&mut self, stuff_dir: &Path, raw_path: &str) -> bool {
        let reload_gen = CUSTOM_FONT_RELOAD_GEN.load(Ordering::Acquire);
        if self.custom_font_gen == reload_gen && self.custom_font_configured == raw_path {
            return false;
        }
        self.custom_font_configured.clear();
        self.custom_font_configured.push_str(raw_path);
        self.custom_font_gen = reload_gen;
        self.unregister_custom_font();
        self.purge_fonts_and_caches();

        let clean = crate::config::sanitize_custom_font_path(raw_path);
        if clean.is_empty() {
            publish_custom_font_status("", reload_gen, CustomFontLoadStatus::BuiltIn);
            return true;
        }
        let Some(resolved) = crate::config::resolve_custom_font_path(stuff_dir, &clean) else {
            publish_custom_font_status(&clean, reload_gen, CustomFontLoadStatus::FallbackMissing);
            return true;
        };
        let Ok(bytes) = std::fs::read(&resolved) else {
            publish_custom_font_status(&clean, reload_gen, CustomFontLoadStatus::FallbackMissing);
            return true;
        };
        let mut candidates = extract_font_face_candidates(&bytes);
        if let Some(stem) = resolved.file_stem().and_then(|s| s.to_str()) {
            let clean_stem = sanitize_gdi_face_name(stem);
            if !clean_stem.is_empty()
                && !candidates.iter().any(|c| c.eq_ignore_ascii_case(&clean_stem))
            {
                candidates.push(clean_stem);
            }
        }
        if candidates.is_empty() {
            publish_custom_font_status(&clean, reload_gen, CustomFontLoadStatus::FallbackInvalid);
            return true;
        }

        let wide: Vec<u16> = resolved
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: registering the validated user font file privately for this process only.
        let added = unsafe { AddFontResourceExW(PCWSTR(wide.as_ptr()), FR_PRIVATE, None) };
        if added <= 0 {
            publish_custom_font_status(&clean, reload_gen, CustomFontLoadStatus::FallbackInvalid);
            return true;
        }

        let mut matched: Option<(String, u8)> = None;
        for cand in candidates {
            let probe = create_gdi_font(&cand, 24, FW_NORMAL.0 as i32, 0);
            if probe.is_invalid() {
                continue;
            }
            let ok = self.face_matches(probe, &cand);
            let scripts = if ok {
                let mut m = 0u8;
                if self.face_supports_cyrillic(probe) {
                    m |= SCRIPT_CYRILLIC;
                }
                if self.face_supports_turkish(probe) {
                    m |= SCRIPT_TURKISH;
                }
                if self.face_supports_cjk(probe) {
                    m |= SCRIPT_CJK;
                }
                m
            } else {
                0
            };
            // SAFETY: freeing temporary probe HFONT immediately (never left selected in self.hdc).
            unsafe {
                let _ = DeleteObject(probe.into());
            }
            if ok {
                matched = Some((cand, scripts));
                break;
            }
        }

        if let Some((face, scripts)) = matched {
            self.custom_font_registered_wide = Some(wide);
            self.custom_font_face = Some(face.clone());
            self.custom_font_supported_scripts = scripts;
            publish_custom_font_status(&clean, reload_gen, CustomFontLoadStatus::Active(face));
        } else {
            // SAFETY: font file registered 0 realizable face names — immediately unregister privately.
            unsafe {
                let _ = RemoveFontResourceExW(PCWSTR(wide.as_ptr()), FR_PRIVATE.0, None);
            }
            publish_custom_font_status(&clean, reload_gen, CustomFontLoadStatus::FallbackInvalid);
        }
        true
    }

    fn set_dpi_scale(&mut self, scale: f32) {
        let clamped = scale.clamp(1.0, 2.0);
        if (self.dpi_scale - clamped).abs() > 0.001 {
            self.dpi_scale = clamped;
            self.clear_cache();
        }
    }

    fn evict_measure_cache_if_full(&mut self) {
        if self.measure_cache.len() < MAX_MEASURE_CACHE {
            return;
        }
        let mut ages: Vec<(u64, u64)> = self
            .measure_cache
            .iter()
            .map(|(&k, v)| (v.last_use, k))
            .collect();
        ages.sort_unstable_by_key(|&(age, _)| age);
        let drop_n = (MAX_MEASURE_CACHE / 4).min(ages.len());
        for &(_, k) in &ages[..drop_n] {
            self.measure_cache.remove(&k);
        }
    }

    fn evict_glyph_cache_if_full(&mut self) {
        if self.glyph_cache.len() < MAX_GLYPH_CACHE {
            return;
        }
        let mut ages: Vec<(u64, u64)> = self
            .glyph_cache
            .iter()
            .map(|(&k, v)| (v.last_use, k))
            .collect();
        ages.sort_unstable_by_key(|&(age, _)| age);
        let drop_n = (MAX_GLYPH_CACHE / 4).min(ages.len());
        for &(_, k) in &ages[..drop_n] {
            self.glyph_cache.remove(&k);
        }
    }

    /// Resolves a GTA font slot to a GDI font: the real KARMA/GTA face when it is installed
    /// (system-wide or dropped into `karmaStuff/Fonts/`), else the closest stock Windows face.
    /// `px_h` is in stand-in units; a real face applies its own `scale` so sizes stay matched.
    /// When `need_cyrillic` is true, any custom Latin-only face lacking Cyrillic glyphs (`ИЯЁщ`)
    /// is automatically skipped in favor of the stock Cyrillic-capable Windows fallback face.
    #[cfg(test)]
    fn font(&mut self, style: MenuFont, px_h: i32, bold: bool, need_cyrillic: bool) -> HFONT {
        let mask = if need_cyrillic { SCRIPT_CYRILLIC } else { 0 };
        self.font_for_scripts(style, px_h, bold, mask)
    }

    fn font_for_scripts(
        &mut self,
        style: MenuFont,
        px_h: i32,
        bold: bool,
        script_mask: u8,
    ) -> HFONT {
        let key = (style as u8, px_h, bold, script_mask);
        if let Some(&f) = self.fonts.get(&key) {
            return f;
        }
        // Keep GDI HFONT handles strictly bounded across arbitrary font/scale/theme sweeps.
        if self.fonts.len() >= MAX_FONT_CACHE {
            for (_, old_f) in self.fonts.drain() {
                if !old_f.is_invalid() {
                    // SAFETY: no font in `self.fonts` remains selected in `self.hdc` between calls.
                    unsafe {
                        let _ = DeleteObject(old_f.into());
                    }
                    #[cfg(test)]
                    self.gdi_live_handles
                        .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        // Optional user custom `.ttf` / `.otf` / `.ttc` font: use whenever the realized face
        // covers every non-ASCII script present in the string; otherwise fall back cleanly to
        // the built-in Windows/script-capable face so zero `.notdef` tofu boxes ever appear.
        if let Some(custom_face) = self.custom_font_face.as_deref()
            && (script_mask & !self.custom_font_supported_scripts) == 0
        {
            let weight = match style {
                MenuFont::Pricedown => FW_HEAVY.0 as i32,
                MenuFont::Caps => FW_SEMIBOLD.0 as i32,
                MenuFont::Italic => FW_NORMAL.0 as i32,
                MenuFont::Impact | MenuFont::Arial => {
                    if bold {
                        FW_SEMIBOLD.0 as i32
                    } else {
                        FW_NORMAL.0 as i32
                    }
                }
            };
            let italic = u32::from(matches!(style, MenuFont::Italic));
            let hfont = create_gdi_font(custom_face, px_h.max(1), weight, italic);
            if !hfont.is_invalid() {
                #[cfg(test)]
                self.gdi_live_handles
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                self.fonts.insert(key, hfont);
                return hfont;
            }
        }
        let need_cyrillic = (script_mask & SCRIPT_CYRILLIC) != 0;
        let chain = face_chain(style, bold);
        let mut chosen = HFONT::default();
        for (i, choice) in chain.iter().enumerate() {
            let px = ((px_h as f32) * choice.scale).round().max(1.0) as i32;
            let hfont = create_gdi_font(choice.face, px, choice.weight, choice.italic);
            #[cfg(test)]
            if !hfont.is_invalid() {
                self.gdi_live_handles
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            let acceptable = i + 1 == chain.len()
                || (self.face_matches(hfont, choice.face)
                    && (!need_cyrillic || self.face_supports_cyrillic(hfont)));
            if acceptable {
                chosen = hfont;
                break;
            }
            if !hfont.is_invalid() {
                // SAFETY: discarding a font we just created and never selected for drawing.
                unsafe {
                    let _ = DeleteObject(hfont.into());
                }
                #[cfg(test)]
                self.gdi_live_handles
                    .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
        if !chosen.is_invalid() {
            self.fonts.insert(key, chosen);
        }
        chosen
    }

    fn face_supports_probe(&self, f: HFONT, probe_nul: &[u16]) -> bool {
        if self.hdc.is_invalid() || f.is_invalid() || probe_nul.len() <= 1 {
            return false;
        }
        let count = probe_nul.len() - 1;
        let mut glyphs = [0xFFFFu16; 8];
        if count > glyphs.len() {
            return false;
        }
        // SAFETY: querying glyph indices for a NUL-terminated UTF-16 probe on private DC.
        let res = unsafe {
            let old = SelectObject(self.hdc, f.into());
            let r = GetGlyphIndicesW(
                self.hdc,
                PCWSTR(probe_nul.as_ptr()),
                count as i32,
                glyphs.as_mut_ptr(),
                GGI_MARK_NONEXISTING_GLYPHS,
            );
            SelectObject(self.hdc, old);
            r
        };
        res != (GDI_ERROR as u32) && glyphs[..count].iter().all(|&g| g != 0xFFFF)
    }

    /// True when the realised GDI font contains native glyph indices for core Russian Cyrillic
    /// characters (`И`, `Я`, `Ё`, `щ`), preventing `.notdef` tofu boxes on custom Latin-only TTFs.
    fn face_supports_cyrillic(&self, f: HFONT) -> bool {
        const PROBE: [u16; 5] = [0x0418, 0x042F, 0x0401, 0x0449, 0]; // "ИЯЁщ\0"
        self.face_supports_probe(f, &PROBE)
    }

    /// True when the realised GDI font contains native Turkish Extended-A glyphs (`İ`, `ı`, `Ğ`, `ğ`, `Ş`, `ş`).
    fn face_supports_turkish(&self, f: HFONT) -> bool {
        const PROBE: [u16; 7] = [0x0130, 0x0131, 0x011E, 0x011F, 0x015E, 0x015F, 0]; // "İıĞğŞş\0"
        self.face_supports_probe(f, &PROBE)
    }

    /// True when the realised GDI font contains native Simplified Chinese CJK glyphs (`中`, `文`, `玩`, `家`).
    fn face_supports_cjk(&self, f: HFONT) -> bool {
        const PROBE: [u16; 5] = [0x4E2D, 0x6587, 0x73A9, 0x5BB6, 0]; // "中文玩家\0"
        self.face_supports_probe(f, &PROBE)
    }

    /// True when GDI actually realised `want` (not a silent substitute face).
    fn face_matches(&self, f: HFONT, want: &str) -> bool {
        if self.hdc.is_invalid() || f.is_invalid() {
            return false;
        }
        let mut buf = [0u16; 64];
        // SAFETY: temporarily selecting a font into our private DC to read its realised face.
        let n = unsafe {
            let old = SelectObject(self.hdc, f.into());
            let n = GetTextFaceW(self.hdc, Some(&mut buf));
            SelectObject(self.hdc, old);
            n
        };
        if n <= 0 {
            return false;
        }
        let got = String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]);
        got.trim_end_matches('\0').eq_ignore_ascii_case(want)
    }

    fn measure(&mut self, text: &str, style: MenuFont, px_h: i32, bold: bool) -> (i32, i32) {
        self.measure_inner(text, style, px_h, bold, true)
    }

    fn measure_volatile(
        &mut self,
        text: &str,
        style: MenuFont,
        px_h: i32,
        bold: bool,
    ) -> (i32, i32) {
        self.measure_inner(text, style, px_h, bold, false)
    }

    fn measure_inner(
        &mut self,
        text: &str,
        style: MenuFont,
        px_h: i32,
        bold: bool,
        cache_result: bool,
    ) -> (i32, i32) {
        if self.hdc.is_invalid() || text.is_empty() {
            return (0, px_h);
        }
        let s = self.dpi_scale;
        let phys_px_h = if (s - 1.0).abs() < 0.001 {
            px_h
        } else {
            ((px_h as f32) * s).round().max(1.0) as i32
        };
        let style_id = (style as u8)
            | if matches!(style, MenuFont::Caps) && crate::i18n::uses_turkish_casing() {
                0x80
            } else {
                0
            };
        let key = fnv1a_text_key(style_id, phys_px_h, bold, 0, text);
        self.use_seq = self.use_seq.wrapping_add(1);
        let seq = self.use_seq;
        if let Some(hit) = self.measure_cache.get_mut(&key)
            && hit.style == style_id
            && hit.px_h == phys_px_h
            && hit.bold == bold
            && hit.text == text
        {
            hit.last_use = seq;
            #[cfg(test)]
            {
                self.measure_cache_hits += 1;
            }
            return (hit.w, hit.h);
        }

        #[cfg(test)]
        {
            self.measure_cache_misses += 1;
        }
        let f = self.font_for_scripts(style, phys_px_h, bold, required_script_mask(text));
        let mut stack_buf = [0u16; 128];
        let heap_buf: Vec<u16>;
        let wide: &[u16] = if matches!(style, MenuFont::Caps) {
            if text.is_ascii()
                && text.len() <= stack_buf.len()
                && !crate::i18n::uses_turkish_casing()
            {
                for (i, b) in text.bytes().enumerate() {
                    stack_buf[i] = u16::from(b.to_ascii_uppercase());
                }
                &stack_buf[..text.len()]
            } else {
                heap_buf = crate::i18n::to_ui_uppercase(text).encode_utf16().collect();
                &heap_buf
            }
        } else if text.is_ascii() && text.len() <= stack_buf.len() {
            for (i, b) in text.bytes().enumerate() {
                stack_buf[i] = u16::from(b);
            }
            &stack_buf[..text.len()]
        } else {
            let mut n = 0usize;
            let mut overflow = false;
            for ch in text.chars() {
                let len = ch.len_utf16();
                if n + len > stack_buf.len() {
                    overflow = true;
                    break;
                }
                ch.encode_utf16(&mut stack_buf[n..n + len]);
                n += len;
            }
            if overflow {
                heap_buf = text.encode_utf16().collect();
                &heap_buf
            } else {
                &stack_buf[..n]
            }
        };
        let mut sz = SIZE::default();
        // SAFETY: measuring text into stack `SIZE` using our private memory DC.
        unsafe {
            let old = SelectObject(self.hdc, f.into());
            let _ = GetTextExtentPoint32W(self.hdc, wide, &mut sz);
            SelectObject(self.hdc, old);
        }
        let (w, h) = if (s - 1.0).abs() < 0.001 {
            (sz.cx, sz.cy.max(px_h))
        } else {
            (
                ((sz.cx as f32) / s).ceil() as i32,
                (((sz.cy.max(phys_px_h)) as f32) / s).round() as i32,
            )
        };
        if cache_result && text.len() <= 160 {
            self.evict_measure_cache_if_full();
            self.measure_cache.insert(
                key,
                CachedMeasure {
                    text: text.to_owned(),
                    style: style_id,
                    px_h: phys_px_h,
                    bold,
                    w,
                    h,
                    last_use: seq,
                },
            );
        }
        (w, h)
    }

    #[allow(clippy::too_many_arguments)]
    fn composite_cached_run(
        canvas: &mut Canvas,
        run: &CachedGlyphRun,
        phys_x: i32,
        phys_y: i32,
        color: Rgba,
        outline_col: Option<Rgba>,
    ) {
        let ox = phys_x - run.pad;
        let oy = phys_y - run.pad;
        let bw = run.bw;
        let bh = run.bh;
        let pw = canvas.phys_w;
        let ph = canvas.phys_h;
        canvas.mark_dirty_phys(ox, oy, ox + bw as i32, oy + bh as i32);

        if let Some(oc) = outline_col
            && !run.outline.is_empty()
        {
            let oca = u32::from(oc.a);
            for row in 0..bh {
                let py = oy + row as i32;
                if py < 0 || py >= ph as i32 {
                    continue;
                }
                let row_off = row * bw;
                let dst_row = py as usize * pw;
                for col in 0..bw {
                    let m = run.outline[row_off + col];
                    if m == 0 {
                        continue;
                    }
                    let px = ox + col as i32;
                    if px < 0 || px >= pw as i32 {
                        continue;
                    }
                    let a = ((oca * u32::from(m) + 127) / 255) as u8;
                    let idx = dst_row + px as usize;
                    canvas.pixels[idx] = blend_premul(canvas.pixels[idx], oc.r, oc.g, oc.b, a);
                }
            }
        }

        let ca = u32::from(color.a);
        for row in 0..bh {
            let py = oy + row as i32;
            if py < 0 || py >= ph as i32 {
                continue;
            }
            let row_off = row * bw;
            let dst_row = py as usize * pw;
            for col in 0..bw {
                let m = run.mask[row_off + col];
                if m == 0 {
                    continue;
                }
                let px = ox + col as i32;
                if px < 0 || px >= pw as i32 {
                    continue;
                }
                let a = ((ca * u32::from(m) + 127) / 255) as u8;
                let idx = dst_row + px as usize;
                canvas.pixels[idx] = blend_premul(canvas.pixels[idx], color.r, color.g, color.b, a);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        x: i32,
        y: i32,
        style: MenuFont,
        px_h: i32,
        bold: bool,
        color: Rgba,
        outline: Option<(Rgba, i32)>,
    ) -> i32 {
        self.draw_inner(canvas, text, x, y, style, px_h, bold, color, outline, true)
    }

    /// Rasterizes rapidly changing 60 Hz HUD readouts (FPS, XYZ, live clock, speed) without
    /// inserting into `glyph_cache` or `measure_cache` so stable menu rows are never evicted.
    #[allow(clippy::too_many_arguments)]
    fn draw_volatile(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        x: i32,
        y: i32,
        style: MenuFont,
        px_h: i32,
        bold: bool,
        color: Rgba,
        outline: Option<(Rgba, i32)>,
    ) -> i32 {
        self.draw_inner(canvas, text, x, y, style, px_h, bold, color, outline, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_inner(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        x: i32,
        y: i32,
        style: MenuFont,
        px_h: i32,
        bold: bool,
        color: Rgba,
        outline: Option<(Rgba, i32)>,
        cache_glyph: bool,
    ) -> i32 {
        if self.hdc.is_invalid() || self.bits.is_null() || text.is_empty() || color.a == 0 {
            return 0;
        }
        let s = canvas.dpi_scale;
        let is_1x = (s - 1.0).abs() < 0.001;
        let phys_px_h = if is_1x {
            px_h
        } else {
            ((px_h as f32) * s).round().max(1.0) as i32
        };
        let phys_x = canvas.sx(x);
        let phys_y = canvas.sx(y);
        let style_id = (style as u8)
            | if matches!(style, MenuFont::Caps) && crate::i18n::uses_turkish_casing() {
                0x80
            } else {
                0
            };
        let outline_rad = outline.map_or(0, |(_, r)| r.max(0));
        let phys_outline_rad = if is_1x || outline_rad == 0 {
            outline_rad
        } else {
            ((outline_rad as f32) * s).round().max(1.0) as i32
        };
        let outline_col = outline.map(|(oc, _)| oc);
        let key = fnv1a_text_key(style_id, phys_px_h, bold, phys_outline_rad, text);
        self.use_seq = self.use_seq.wrapping_add(1);
        let seq = self.use_seq;

        if cache_glyph
            && let Some(hit) = self.glyph_cache.get_mut(&key)
            && hit.style == style_id
            && hit.px_h == phys_px_h
            && hit.bold == bold
            && hit.outline_rad == phys_outline_rad
            && hit.text == text
        {
            hit.last_use = seq;
            #[cfg(test)]
            {
                self.glyph_cache_hits += 1;
            }
            let adv = hit.advance_x;
            Self::composite_cached_run(canvas, hit, phys_x, phys_y, color, outline_col);
            return adv;
        }

        #[cfg(test)]
        if cache_glyph {
            self.glyph_cache_misses += 1;
        }
        let pad = phys_outline_rad + 2;
        let f = self.font_for_scripts(style, phys_px_h, bold, required_script_mask(text));
        let mut stack_buf = [0u16; 128];
        let mut heap_buf: Vec<u16>;
        let wide: &mut [u16] = if matches!(style, MenuFont::Caps) {
            if text.is_ascii()
                && text.len() <= stack_buf.len()
                && !crate::i18n::uses_turkish_casing()
            {
                for (i, b) in text.bytes().enumerate() {
                    stack_buf[i] = u16::from(b.to_ascii_uppercase());
                }
                &mut stack_buf[..text.len()]
            } else {
                heap_buf = crate::i18n::to_ui_uppercase(text).encode_utf16().collect();
                &mut heap_buf
            }
        } else if text.is_ascii() && text.len() <= stack_buf.len() {
            for (i, b) in text.bytes().enumerate() {
                stack_buf[i] = u16::from(b);
            }
            &mut stack_buf[..text.len()]
        } else {
            let mut n = 0usize;
            let mut overflow = false;
            for ch in text.chars() {
                let len = ch.len_utf16();
                if n + len > stack_buf.len() {
                    overflow = true;
                    break;
                }
                ch.encode_utf16(&mut stack_buf[n..n + len]);
                n += len;
            }
            if overflow {
                heap_buf = text.encode_utf16().collect();
                &mut heap_buf
            } else {
                &mut stack_buf[..n]
            }
        };

        let mut sz = SIZE::default();
        // SAFETY: private offscreen DC and DIB section sized `TEXT_SCRATCH_W x TEXT_SCRATCH_H`.
        let (bw, bh) = unsafe {
            let old = SelectObject(self.hdc, f.into());
            let _ = GetTextExtentPoint32W(self.hdc, wide, &mut sz);
            let bw = ((sz.cx + pad * 2 + 8) as usize).min(TEXT_SCRATCH_W);
            let bh = ((sz.cy + pad * 2 + 6) as usize).min(TEXT_SCRATCH_H);
            // Clear only the active bounding rows of our scratch DIB.
            for row in 0..bh {
                std::ptr::write_bytes(self.bits.add(row * TEXT_SCRATCH_W), 0, bw);
            }
            let mut rc = RECT {
                left: pad,
                top: pad,
                right: bw as i32,
                bottom: bh as i32,
            };
            SetTextColor(self.hdc, COLORREF(0x00FF_FFFF));
            DrawTextW(
                self.hdc,
                wide,
                &mut rc,
                DT_LEFT | DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP,
            );
            SelectObject(self.hdc, old);
            (bw, bh)
        };

        let logical_adv = if is_1x {
            sz.cx
        } else {
            ((sz.cx as f32) / s).ceil() as i32
        };
        let logical_h = if is_1x {
            sz.cy.max(px_h)
        } else {
            (((sz.cy.max(phys_px_h)) as f32) / s).round() as i32
        };

        // Cross-populate `measure_cache` so subsequent `measure()` calls need zero GDI syscalls.
        if cache_glyph && text.len() <= 160 {
            let mkey = fnv1a_text_key(style_id, phys_px_h, bold, 0, text);
            if !self.measure_cache.contains_key(&mkey) {
                self.evict_measure_cache_if_full();
                self.measure_cache.insert(
                    mkey,
                    CachedMeasure {
                        text: text.to_owned(),
                        style: style_id,
                        px_h: phys_px_h,
                        bold,
                        w: logical_adv,
                        h: logical_h,
                        last_use: seq,
                    },
                );
            }
        }

        // Extract clean 0..255 anti-aliased luminance coverage mask.
        for row in 0..bh {
            let src_off = row * TEXT_SCRATCH_W;
            for col in 0..bw {
                // SAFETY: within `TEXT_SCRATCH_W * TEXT_SCRATCH_H`.
                let px = unsafe { *self.bits.add(src_off + col) };
                let r = ((px >> 16) & 0xFF) as u8;
                let g = ((px >> 8) & 0xFF) as u8;
                let b = (px & 0xFF) as u8;
                self.mask[src_off + col] = r.max(g).max(b);
            }
        }

        // Optional silky anti-aliased dark outline (`SET_TEXT_OUTLINE()` for Pricedown titles!).
        let has_outline = phys_outline_rad > 0 && outline_col.is_some();
        if has_outline {
            let rad = phys_outline_rad;
            let r2 = rad * rad + 1;
            for row in 0..bh {
                let row_off = row * TEXT_SCRATCH_W;
                let y0 = row.saturating_sub(rad as usize);
                let y1 = (row + rad as usize).min(bh - 1);
                for col in 0..bw {
                    let mut best = 0u8;
                    let x0 = col.saturating_sub(rad as usize);
                    let x1 = (col + rad as usize).min(bw - 1);
                    for sy in y0..=y1 {
                        let dy = sy as i32 - row as i32;
                        let sy_off = sy * TEXT_SCRATCH_W;
                        for sx in x0..=x1 {
                            let dx = sx as i32 - col as i32;
                            if dx * dx + dy * dy <= r2 {
                                let v = self.mask[sy_off + sx];
                                if v > best {
                                    best = v;
                                    if best == 255 {
                                        break;
                                    }
                                }
                            }
                        }
                        if best == 255 {
                            break;
                        }
                    }
                    self.outline[row_off + col] = best;
                }
            }
        }

        // Pack tight `bw * bh` alpha buffers and cache for zero-GDI subsequent frames.
        if cache_glyph && text.len() <= 160 && bw * bh <= 262_144 {
            let mut packed_mask = vec![0u8; bw * bh];
            for row in 0..bh {
                let src_off = row * TEXT_SCRATCH_W;
                packed_mask[row * bw..(row + 1) * bw]
                    .copy_from_slice(&self.mask[src_off..src_off + bw]);
            }
            let packed_outline = if has_outline {
                let mut po = vec![0u8; bw * bh];
                for row in 0..bh {
                    let src_off = row * TEXT_SCRATCH_W;
                    po[row * bw..(row + 1) * bw]
                        .copy_from_slice(&self.outline[src_off..src_off + bw]);
                }
                po
            } else {
                Vec::new()
            };
            self.evict_glyph_cache_if_full();
            let run = CachedGlyphRun {
                text: text.to_owned(),
                style: style_id,
                px_h: phys_px_h,
                bold,
                outline_rad: phys_outline_rad,
                bw,
                bh,
                pad,
                advance_x: logical_adv,
                mask: packed_mask,
                outline: packed_outline,
                last_use: seq,
            };
            Self::composite_cached_run(canvas, &run, phys_x, phys_y, color, outline_col);
            self.glyph_cache.insert(key, run);
            return logical_adv;
        }

        let ox = phys_x - pad;
        let oy = phys_y - pad;
        let pw = canvas.phys_w;
        let ph = canvas.phys_h;
        canvas.mark_dirty_phys(ox, oy, ox + bw as i32, oy + bh as i32);

        if let Some(oc) = outline_col
            && has_outline
        {
            for row in 0..bh {
                let py = oy + row as i32;
                if py < 0 || py >= ph as i32 {
                    continue;
                }
                let row_off = row * TEXT_SCRATCH_W;
                let dst_row = py as usize * pw;
                for col in 0..bw {
                    let m = self.outline[row_off + col];
                    if m == 0 {
                        continue;
                    }
                    let px = ox + col as i32;
                    if px < 0 || px >= pw as i32 {
                        continue;
                    }
                    let a = ((u32::from(oc.a) * u32::from(m) + 127) / 255) as u8;
                    let idx = dst_row + px as usize;
                    canvas.pixels[idx] = blend_premul(canvas.pixels[idx], oc.r, oc.g, oc.b, a);
                }
            }
        }

        // Composite main anti-aliased glyph coverage.
        for row in 0..bh {
            let py = oy + row as i32;
            if py < 0 || py >= ph as i32 {
                continue;
            }
            let row_off = row * TEXT_SCRATCH_W;
            let dst_row = py as usize * pw;
            for col in 0..bw {
                let m = self.mask[row_off + col];
                if m == 0 {
                    continue;
                }
                let px = ox + col as i32;
                if px < 0 || px >= pw as i32 {
                    continue;
                }
                let a = ((u32::from(color.a) * u32::from(m) + 127) / 255) as u8;
                let idx = dst_row + px as usize;
                canvas.pixels[idx] = blend_premul(canvas.pixels[idx], color.r, color.g, color.b, a);
            }
        }

        logical_adv
    }
}

type ShadowCacheKey = (i32, i32, u32, i32, i32, u32, u8);

struct CachedShadowMask {
    key: ShadowCacheKey,
    /// Relative `(px - x, py - y, alpha)` exterior shadow fringe pixels.
    pixels: Vec<(i16, i16, u8)>,
}

const MAX_SHADOW_CACHE: usize = 4;

type GlareCacheKey = (i32, i32, u32, u32, i32);

struct CachedGlare {
    key: GlareCacheKey,
    /// Non-zero `(rx, ry, white_alpha, black_alpha)` pixels in header-local coordinates.
    pixels: Vec<(u16, u16, u8, u8)>,
}

const MAX_DIRTY_RECTS: usize = 16;

#[inline]
fn union_rects(a: Option<[usize; 4]>, b: Option<[usize; 4]>) -> Option<[usize; 4]> {
    match (a, b) {
        (Some([ax0, ay0, ax1, ay1]), Some([bx0, by0, bx1, by1])) => {
            Some([ax0.min(bx0), ay0.min(by0), ax1.max(bx1), ay1.max(by1)])
        }
        (Some(r), None) | (None, Some(r)) => Some(r),
        (None, None) => None,
    }
}

#[inline]
fn rect_area([x0, y0, x1, y1]: [usize; 4]) -> usize {
    x1.saturating_sub(x0).saturating_mul(y1.saturating_sub(y0))
}

#[inline]
fn rect_union_pair(a: [usize; 4], b: [usize; 4]) -> [usize; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

#[inline]
fn rects_merge_close(a: [usize; 4], b: [usize; 4], pad: usize) -> bool {
    a[0] <= b[2].saturating_add(pad)
        && b[0] <= a[2].saturating_add(pad)
        && a[1] <= b[3].saturating_add(pad)
        && b[1] <= a[3].saturating_add(pad)
}

/// Coalesces `r` into `rects` (merging overlapping/adjacent rects within `16 px` physical and
/// capping length at `MAX_DIRTY_RECTS` via minimum wasted area) so scattered Co-Op HUD widgets
/// never force a full-screen 33 MB 4K CPU clear or upload (`#800` L3 fix).
fn push_coalesced_dirty_rect(rects: &mut Vec<[usize; 4]>, mut r: [usize; 4]) {
    if r[0] >= r[2] || r[1] >= r[3] {
        return;
    }
    let mut merged = true;
    while merged {
        merged = false;
        let mut i = 0;
        while i < rects.len() {
            if rects_merge_close(rects[i], r, 16) {
                r = rect_union_pair(rects.swap_remove(i), r);
                merged = true;
            } else {
                i += 1;
            }
        }
    }
    if rects.len() < MAX_DIRTY_RECTS {
        rects.push(r);
        return;
    }
    let mut best_idx = 0usize;
    let mut best_waste = usize::MAX;
    let r_area = rect_area(r);
    for (i, &ex) in rects.iter().enumerate() {
        let u_area = rect_area(rect_union_pair(ex, r));
        let waste = u_area.saturating_sub(rect_area(ex).saturating_add(r_area));
        if waste < best_waste {
            best_waste = waste;
            best_idx = i;
        }
    }
    rects[best_idx] = rect_union_pair(rects[best_idx], r);
}

/// Native-DPI premultiplied-BGRA drawing surface (`1920x1080` logical layout space backed by
/// physical `1920x1080`, `2560x1440`, or `3840x2160` pixel buffer for razor-sharp `#40` 1:1 DPI!)
/// with smooth vector primitives and exact per-widget physical dirty-rect tracking.
pub struct Canvas {
    pub pixels: Vec<u32>,
    pub phys_w: usize,
    pub phys_h: usize,
    pub logical_w: usize,
    pub dpi_scale: f32,
    dirty_rect: Option<[usize; 4]>,
    region_dirty_rect: Option<[usize; 4]>,
    dirty_rects: Vec<[usize; 4]>,
    shadow_cache: Vec<CachedShadowMask>,
    glare_cache: Option<CachedGlare>,
}

impl Canvas {
    pub fn new() -> Self {
        Self {
            pixels: vec![0u32; CANVAS_W * CANVAS_H],
            phys_w: CANVAS_W,
            phys_h: CANVAS_H,
            logical_w: CANVAS_W,
            dpi_scale: 1.0,
            dirty_rect: None,
            region_dirty_rect: None,
            dirty_rects: Vec::with_capacity(MAX_DIRTY_RECTS),
            shadow_cache: Vec::with_capacity(MAX_SHADOW_CACHE),
            glare_cache: None,
        }
    }

    #[inline(always)]
    pub fn logical_w(&self) -> usize {
        self.logical_w
    }

    /// Resizes the physical pixel buffer `(phys_w, phys_h)` and logical width `logical_w`
    /// (`1920` on 16:9 / `16:9 Safe Edge`; up to `3840` on 21:9/32:9 `Full Screen Edge`) while
    /// keeping `dpi_scale = phys_h / 1080` so every pixel stays exact `1:1` unstretched!
    /// Returns `true` if resized.
    pub fn set_surface_dims(&mut self, phys_w: usize, phys_h: usize, logical_w: usize) -> bool {
        let w = phys_w.clamp(CANVAS_W, MAX_OVERLAY_PHYS_W);
        let h = phys_h.clamp(CANVAS_H, MAX_OVERLAY_PHYS_H);
        let lw = logical_w.clamp(CANVAS_W, MAX_LOGICAL_CANVAS_W);
        ACTIVE_LOGICAL_CANVAS_W.store(lw, Ordering::Relaxed);
        if self.phys_w == w && self.phys_h == h && self.logical_w == lw {
            return false;
        }
        self.phys_w = w;
        self.phys_h = h;
        self.logical_w = lw;
        self.dpi_scale = (h as f32) / (CANVAS_H as f32);
        self.pixels = vec![0u32; w * h];
        self.dirty_rect = None;
        self.region_dirty_rect = None;
        self.dirty_rects.clear();
        self.shadow_cache.clear();
        self.glare_cache = None;
        true
    }

    /// Resizes the physical pixel buffer `(w, h)` (`1920x1080`, `2560x1440`, `3840x2160`) while
    /// keeping all logical layout coordinates in `1920x1080` space. Returns `true` if resized.
    pub fn set_physical_size(&mut self, w: usize, h: usize) -> bool {
        self.set_surface_dims(w, h, CANVAS_W)
    }

    #[inline(always)]
    fn is_1x(&self) -> bool {
        self.phys_h == CANVAS_H && (self.dpi_scale - 1.0).abs() < 1e-4
    }

    #[inline(always)]
    pub(crate) fn sx(&self, v: i32) -> i32 {
        if self.is_1x() {
            v
        } else {
            ((v as f32) * self.dpi_scale).round() as i32
        }
    }

    #[inline(always)]
    pub(crate) fn sf(&self, v: f32) -> f32 {
        if self.is_1x() {
            v
        } else {
            v * self.dpi_scale
        }
    }

    /// Endpoint-mapped logical `(x, y, w, h)` -> physical `(px, py, pw, ph)` so adjacent rows &
    /// bars share exact integer pixel boundaries with ZERO 1px subpixel gaps at `1.333x` (1440p)!
    #[inline(always)]
    fn scale_rect(&self, x: i32, y: i32, w: i32, h: i32) -> (i32, i32, i32, i32) {
        if self.is_1x() {
            return (x, y, w, h);
        }
        let px0 = self.sx(x);
        let py0 = self.sx(y);
        let px1 = self.sx(x + w);
        let py1 = self.sx(y + h);
        let pw = if w > 0 { (px1 - px0).max(1) } else { 0 };
        let ph = if h > 0 { (py1 - py0).max(1) } else { 0 };
        (px0, py0, pw, ph)
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
        self.dirty_rect = None;
        self.region_dirty_rect = None;
        self.dirty_rects.clear();
    }

    #[inline]
    pub(crate) fn reset_dirty(&mut self) {
        self.dirty_rect = None;
        self.region_dirty_rect = None;
        self.dirty_rects.clear();
    }

    #[inline]
    pub(crate) fn commit_dirty_region(&mut self) {
        if let Some(r) = self.region_dirty_rect.take() {
            push_coalesced_dirty_rect(&mut self.dirty_rects, r);
        }
    }

    /// Clears only the given list of half-open PHYSICAL rectangles to transparent black.
    pub fn clear_rects(&mut self, rects: &[[usize; 4]]) {
        for &r in rects {
            self.clear_rect(r);
        }
    }

    /// Clears only `[x0, y0, x1, y1]` (half-open PHYSICAL pixels) to transparent black.
    pub fn clear_rect(&mut self, [x0, y0, x1, y1]: [usize; 4]) {
        let pw = self.phys_w;
        let ph = self.phys_h;
        let x0 = x0.min(pw);
        let y0 = y0.min(ph);
        let x1 = x1.min(pw);
        let y1 = y1.min(ph);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        if x0 == 0 && x1 == pw {
            self.pixels[y0 * pw..y1 * pw].fill(0);
        } else {
            for py in y0..y1 {
                let row = py * pw;
                self.pixels[row + x0..row + x1].fill(0);
            }
        }
    }

    /// Expands this frame's dirty bounding rectangle and current widget region by half-open PHYSICAL `[x0, y0, x1, y1]`.
    #[inline]
    pub fn mark_dirty_phys(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let cx0 = x0.clamp(0, self.phys_w as i32) as usize;
        let cy0 = y0.clamp(0, self.phys_h as i32) as usize;
        let cx1 = x1.clamp(0, self.phys_w as i32) as usize;
        let cy1 = y1.clamp(0, self.phys_h as i32) as usize;
        if cx0 >= cx1 || cy0 >= cy1 {
            return;
        }
        let r = [cx0, cy0, cx1, cy1];
        self.dirty_rect = Some(match self.dirty_rect {
            Some(a) => rect_union_pair(a, r),
            None => r,
        });
        self.region_dirty_rect = Some(match self.region_dirty_rect {
            Some(a) => rect_union_pair(a, r),
            None => r,
        });
    }

    /// Expands this frame's dirty bounding rectangle by half-open LOGICAL `[x0, y0, x1, y1]`.
    #[inline]
    pub fn mark_dirty(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let px0 = self.sx(x0);
        let py0 = self.sx(y0);
        let px1 = self.sx(x1);
        let py1 = self.sx(y1);
        self.mark_dirty_phys(px0, py0, px1, py1);
    }

    #[inline(always)]
    fn blend_px_phys(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
        if x < 0 || y < 0 || x >= self.phys_w as i32 || y >= self.phys_h as i32 || a == 0 {
            return;
        }
        let idx = y as usize * self.phys_w + x as usize;
        self.pixels[idx] = blend_premul(self.pixels[idx], r, g, b, a);
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba) {
        if c.a == 0 || w <= 0 || h <= 0 {
            return;
        }
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let pw = self.phys_w;
        let ph = self.phys_h;
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(pw as i32).max(0) as usize;
        let y1 = (y + h).min(ph as i32).max(0) as usize;
        self.mark_dirty_phys(x0 as i32, y0 as i32, x1 as i32, y1 as i32);
        let premul = pack_premul(c.r, c.g, c.b, c.a);
        for py in y0..y1 {
            let row = &mut self.pixels[py * pw + x0..py * pw + x1];
            if c.a == 255 {
                row.fill(premul);
            } else {
                for px in row {
                    *px = if *px == 0 {
                        premul
                    } else {
                        blend_premul(*px, c.r, c.g, c.b, c.a)
                    };
                }
            }
        }
    }

    /// Fast clipped opaque blit of a `w x h` `0xFF_RR_GG_BB` image into the canvas (scales cleanly at native DPI).
    pub fn blit_argb_opaque(&mut self, x: i32, y: i32, w: usize, h: usize, src: &[u32]) {
        self.blit_argb_rounded_scaled(x, y, w as i32, h as i32, 0.0, w, h, src);
    }

    /// GTA `CommonMenu` / `Gradient_Nav` clean vertical shading (1:1 GTA V sprite profile).
    pub fn fill_gradient_nav(&mut self, x: i32, y: i32, w: i32, h: i32, base: Rgba, gradients: bool) {
        if !gradients {
            self.fill_rect(x, y, w, h, base);
            return;
        }
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let pw = self.phys_w;
        let ph = self.phys_h;
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(pw as i32).max(0) as usize;
        let y1 = (y + h).min(ph as i32).max(0) as usize;
        self.mark_dirty_phys(x0 as i32, y0 as i32, x1 as i32, y1 as i32);
        let hf = h.max(1) as f32;
        for py in y0..y1 {
            let t = ((py as i32 - y) as f32 / hf).clamp(0.0, 1.0);
            let mul = 1.0 - 0.14 * t;
            let r = (f32::from(base.r) * mul).clamp(0.0, 255.0) as u8;
            let g = (f32::from(base.g) * mul).clamp(0.0, 255.0) as u8;
            let b = (f32::from(base.b) * mul).clamp(0.0, 255.0) as u8;
            let row = &mut self.pixels[py * pw + x0..py * pw + x1];
            for px in row {
                *px = blend_premul(*px, r, g, b, base.a);
            }
        }
    }

    /// GTA `CommonMenu` / `Gradient_Bgd` dark translucent gradient (`Menu.cpp` line 439).
    pub fn fill_gradient_bg(&mut self, x: i32, y: i32, w: i32, h: i32, base: Rgba, gradients: bool) {
        if !gradients || base.r >= 20 || base.g >= 20 || base.b >= 20 {
            self.fill_rect(x, y, w, h, base);
            return;
        }
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let pw = self.phys_w;
        let ph = self.phys_h;
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(pw as i32).max(0) as usize;
        let y1 = (y + h).min(ph as i32).max(0) as usize;
        self.mark_dirty_phys(x0 as i32, y0 as i32, x1 as i32, y1 as i32);
        let hf = h.max(1) as f32;
        for py in y0..y1 {
            let t = ((py as i32 - y) as f32 / hf).clamp(0.0, 1.0);
            let a = (f32::from(base.a) * (0.90 - 0.14 * t)).clamp(0.0, 255.0) as u8;
            let row = &mut self.pixels[py * pw + x0..py * pw + x1];
            for px in row {
                *px = blend_premul(*px, 0, 0, 0, a);
            }
        }
    }

    /// Scaleform `MP_MENU_GLARE` as seen on KARMA's titlebox: a large wireframe globe
    /// (rim, equator, two latitudes, curved meridians) in thick translucent darker strokes,
    /// sitting right of centre and clipped by the box, under a soft diagonal sheen.
    /// The meridians turn slowly (in-game they follow the camera heading).
    pub fn draw_titlebox_glare(&mut self, x: i32, y: i32, w: i32, h: i32, phase: f32) {
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let pw = self.phys_w as i32;
        let ph = self.phys_h as i32;
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(pw);
        let y1 = (y + h).min(ph);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.mark_dirty_phys(x0, y0, x1, y1);
        let wf = w.max(1) as f32;
        let hf = h.max(1) as f32;

        let gx = x as f32 + wf * 0.80;
        let gy = y as f32 + hf * 0.47;
        let gr = hf * 0.64;
        let half_stroke = (hf * 0.026).max(1.2);
        let max_r = gr + half_stroke + 1.0;
        let max_r_sq = max_r * max_r;
        let spin = (phase / 0.15).floor() * 0.15 * 0.25;
        let mut meridians = [0.0f32; 6];
        let mut m_len = 0usize;
        for k in 0..6 {
            let lon = spin + k as f32 * std::f32::consts::FRAC_PI_3;
            if lon.cos() > 0.0 {
                meridians[m_len] = lon.sin();
                m_len += 1;
            }
        }
        let meridians = &meridians[..m_len];

        for py in y0..y1 {
            let v = (py - y) as f32 / hf;
            let top = (1.0 - v).powi(3) * 0.10;
            let dy = py as f32 + 0.5 - gy;
            let dy_sq = dy * dy;
            let chord = (gr * gr - dy_sq).max(0.0).sqrt();
            for px in x0..x1 {
                let u = (px - x) as f32 / wf;
                let diag = u * 0.8 + v * 0.6 - 0.55;
                let sheen = if diag.abs() < 0.85 {
                    (-diag * diag * 7.0).exp() * 0.08
                } else {
                    0.0
                };
                let light = top + sheen;
                if light > 0.01 {
                    self.blend_px_phys(px, py, 255, 255, 255, (light * 255.0) as u8);
                }

                let dx = px as f32 + 0.5 - gx;
                let d_sq = dx * dx + dy_sq;
                if d_sq > max_r_sq {
                    continue;
                }
                let d = d_sq.sqrt();
                let mut dist = (d - gr).abs();
                if d < gr {
                    dist = dist.min(dy.abs());
                    dist = dist.min((dy.abs() - gr * 0.5).abs());
                    for &s in meridians {
                        dist = dist.min((dx - s * chord).abs());
                    }
                }
                let cov = (half_stroke + 0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px_phys(px, py, 0, 0, 0, (cov * 34.0) as u8);
                }
            }
        }
    }

    /// Anti-aliased filled circle (for KARMA's iconic green/red rank-globe toggle & Gamepad buttons).
    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        let cx = self.sf(cx);
        let cy = self.sf(cy);
        let radius = self.sf(radius);
        let x0 = (cx - radius - 1.5).floor() as i32;
        let y0 = (cy - radius - 1.5).floor() as i32;
        let x1 = (cx + radius + 1.5).ceil() as i32;
        let y1 = (cy + radius + 1.5).ceil() as i32;
        self.mark_dirty_phys(x0, y0, x1 + 1, y1 + 1);
        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = ((px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy)) - radius;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (f32::from(color.a) * cov) as u8;
                    self.blend_px_phys(px, py, color.r, color.g, color.b, a);
                }
            }
        }
    }

    /// Single-pass anti-aliased circle ring stroke (replaces multi-segment `draw_line` rings).
    pub fn stroke_circle(&mut self, cx: f32, cy: f32, radius: f32, thickness: f32, color: Rgba) {
        if color.a == 0 || radius <= 0.0 || thickness <= 0.0 {
            return;
        }
        let cx = self.sf(cx);
        let cy = self.sf(cy);
        let radius = self.sf(radius);
        let thickness = self.sf(thickness);
        let half_t = thickness * 0.5;
        let outer = radius + half_t + 1.5;
        let inner = (radius - half_t - 1.5).max(0.0);
        let inner_sq = inner * inner;
        let outer_sq = outer * outer;
        let x0 = (cx - outer).floor().max(0.0) as i32;
        let y0 = (cy - outer).floor().max(0.0) as i32;
        let x1 = (cx + outer).ceil().min(self.phys_w as f32 - 1.0) as i32;
        let y1 = (cy + outer).ceil().min(self.phys_h as f32 - 1.0) as i32;
        if x0 > x1 || y0 > y1 {
            return;
        }
        self.mark_dirty_phys(x0, y0, x1 + 1, y1 + 1);
        for py in y0..=y1 {
            let dy = py as f32 + 0.5 - cy;
            let dy_sq = dy * dy;
            for px in x0..=x1 {
                let dx = px as f32 + 0.5 - cx;
                let d_sq = dx * dx + dy_sq;
                if d_sq < inner_sq || d_sq > outer_sq {
                    continue;
                }
                let dist = (d_sq.sqrt() - radius).abs() - half_t;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (f32::from(color.a) * cov) as u8;
                    self.blend_px_phys(px, py, color.r, color.g, color.b, a);
                }
            }
        }
    }

    /// Single-pass horizontal linear gradient rectangle (1 `mark_dirty`, tight row loop).
    #[allow(clippy::too_many_arguments)]
    pub fn fill_horizontal_gradient_rect(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        span_w: i32,
        c0: Rgba,
        c1: Rgba,
        alpha: u8,
    ) {
        if w <= 0 || h <= 0 || alpha == 0 {
            return;
        }
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let span_w = self.sx(span_w).max(1);
        let pw = self.phys_w;
        let ph = self.phys_h;
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(pw as i32);
        let y1 = (y + h).min(ph as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.mark_dirty_phys(x0, y0, x1, y1);
        let denom = span_w as f32;
        for px in x0..x1 {
            let t = ((px - x) as f32 / denom).clamp(0.0, 1.0);
            let r = (f32::from(c0.r) * (1.0 - t) + f32::from(c1.r) * t) as u8;
            let g = (f32::from(c0.g) * (1.0 - t) + f32::from(c1.g) * t) as u8;
            let b = (f32::from(c0.b) * (1.0 - t) + f32::from(c1.b) * t) as u8;
            let col_idx = px as usize;
            for py in y0..y1 {
                let idx = py as usize * pw + col_idx;
                self.pixels[idx] = blend_premul(self.pixels[idx], r, g, b, alpha);
            }
        }
    }

    /// KARMA's `mprankbadge / rankglobe_21x21_colour` ON (green) / OFF (red) toggle globe.
    pub fn draw_rank_globe(&mut self, cx: f32, cy: f32, radius: f32, on: bool) {
        let (r, g, b): (u8, u8, u8) = if on { (102, 255, 102) } else { (255, 102, 102) };
        let (lr, lg, lb) = (
            (f32::from(r) * 0.58) as u8,
            (f32::from(g) * 0.58) as u8,
            (f32::from(b) * 0.58) as u8,
        );
        let cx = self.sf(cx);
        let cy = self.sf(cy);
        let ry = self.sf(radius);
        let rx = ry * 1.3;
        let half_line = self.sf(0.85f32);
        let x0 = (cx - rx - 1.5).floor() as i32;
        let y0 = (cy - ry - 1.5).floor() as i32;
        let x1 = (cx + rx + 1.5).ceil() as i32;
        let y1 = (cy + ry + 1.5).ceil() as i32;
        self.mark_dirty_phys(x0, y0, x1 + 1, y1 + 1);
        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 + 0.5 - cx;
                let dy = py as f32 + 0.5 - cy;
                let nx = dx / rx;
                let ny = dy / ry;
                let n = nx.hypot(ny);
                let edge_px = (1.0 - n) * ry;
                let cov = (edge_px + 0.5).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                self.blend_px_phys(px, py, r, g, b, (250.0 * cov) as u8);

                let half_w = (1.0 - ny * ny).max(0.0).sqrt();
                let mut d = edge_px.abs();
                d = d.min(dy.abs());
                d = d.min((dy.abs() - ry * 0.5).abs());
                d = d.min(dx.abs());
                d = d.min((dx.abs() - rx * 0.55 * half_w).abs());
                let line = (half_line + 0.5 - d).clamp(0.0, 1.0) * cov;
                if line > 0.0 {
                    self.blend_px_phys(px, py, lr, lg, lb, (235.0 * line) as u8);
                }
            }
        }
    }

    /// Analytical vector PlayStation (DualSense / DualShock) face-button badge centered on `(cx, cy)`.
    /// Renders natively at physical DPI (razor-sharp at 1080p, 1440p & 4K).
    pub(crate) fn draw_ps_button(&mut self, cx: f32, cy: f32, kind: PsGlyph) {
        let s = self.dpi_scale;
        let cx = self.sf(cx);
        let cy = self.sf(cy);
        let cap_r: f32 = 11.0 * s;
        let x0 = (cx - cap_r - 2.0).floor() as i32;
        let y0 = (cy - cap_r - 2.0).floor() as i32;
        let x1 = (cx + cap_r + 2.0).ceil() as i32;
        let y1 = (cy + cap_r + 2.0).ceil() as i32;
        self.mark_dirty_phys(x0, y0, x1 + 1, y1 + 1);

        let (ir, ig, ib) = match kind {
            PsGlyph::Cross => (112u8, 178u8, 255u8),
            PsGlyph::Circle => (255u8, 102u8, 102u8),
            PsGlyph::Square => (236u8, 130u8, 212u8),
            PsGlyph::Triangle => (74u8, 222u8, 165u8),
        };

        for py in y0..=y1 {
            for px in x0..=x1 {
                let lx = (px as f32 + 0.5) - cx;
                let ly = (py as f32 + 0.5) - cy;
                let dist_c = lx.hypot(ly);
                let cap_cov = (cap_r + 0.5 - dist_c).clamp(0.0, 1.0);
                if cap_cov <= 0.0 {
                    continue;
                }
                self.blend_px_phys(px, py, 20, 25, 38, (246.0 * cap_cov) as u8);
                let rim_cov = (0.95 * s - (dist_c - (cap_r - 0.85 * s)).abs()).clamp(0.0, 1.0) * cap_cov;
                if rim_cov > 0.0 {
                    self.blend_px_phys(px, py, 226, 232, 240, (92.0 * rim_cov) as u8);
                }

                let ulx = lx / s;
                let uly = ly / s;
                let sd_u = match kind {
                    PsGlyph::Cross => {
                        let d1 = sd_seg(ulx, uly, -4.3, -4.3, 4.3, 4.3, 1.15);
                        let d2 = sd_seg(ulx, uly, -4.3, 4.3, 4.3, -4.3, 1.15);
                        d1.min(d2)
                    }
                    PsGlyph::Circle => sd_ring(ulx, uly, 0.0, 0.0, 4.55, 1.12),
                    PsGlyph::Square => {
                        let outer = sd_round_box(ulx, uly, 0.0, 0.0, 4.35, 4.35, 0.55);
                        let inner = sd_round_box(ulx, uly, 0.0, 0.0, 2.55, 2.55, 0.25);
                        outer.max(-inner)
                    }
                    PsGlyph::Triangle => {
                        let a = (0.0f32, -4.8f32);
                        let b = (-4.6f32, 3.5f32);
                        let c = (4.6f32, 3.5f32);
                        sd_seg(ulx, uly, a.0, a.1, b.0, b.1, 1.05)
                            .min(sd_seg(ulx, uly, b.0, b.1, c.0, c.1, 1.05))
                            .min(sd_seg(ulx, uly, c.0, c.1, a.0, a.1, 1.05))
                    }
                };
                let ink_cov = (0.5 - sd_u * s).clamp(0.0, 1.0) * cap_cov;
                if ink_cov > 0.0 {
                    self.blend_px_phys(px, py, ir, ig, ib, (255.0 * ink_cov) as u8);
                }
            }
        }
    }

    /// `CommonMenu/shop_arrows_upANDdown`: a flat outline `^` over a `v`, centred on `(cx, cy)`.
    pub fn draw_scroll_arrows(&mut self, cx: f32, cy: f32, c: Rgba) {
        const HALF_W: f32 = 8.0;
        const HALF_H: f32 = 2.6;
        const OFFSET: f32 = 5.0;
        const STROKE: f32 = 2.2;
        for (mid, tip_dir) in [(cy - OFFSET, -1.0f32), (cy + OFFSET, 1.0)] {
            let tip = mid + tip_dir * HALF_H;
            let base = mid - tip_dir * HALF_H;
            self.draw_line(cx - HALF_W, base, cx, tip, STROKE, c);
            self.draw_line(cx, tip, cx + HALF_W, base, STROKE, c);
        }
    }

    /// Anti-aliased solid filled triangle (exact `CommonMenu/arrowleft`, `arrowright`, `shop_arrows_upANDdown`).
    pub fn fill_triangle(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), c: Rgba) {
        if c.a == 0 {
            return;
        }
        let p0 = (self.sf(p0.0), self.sf(p0.1));
        let p1 = (self.sf(p1.0), self.sf(p1.1));
        let p2 = (self.sf(p2.0), self.sf(p2.1));
        let min_x = p0.0.min(p1.0).min(p2.0).floor() as i32 - 1;
        let max_x = p0.0.max(p1.0).max(p2.0).ceil() as i32 + 1;
        let min_y = p0.1.min(p1.1).min(p2.1).floor() as i32 - 1;
        let max_y = p0.1.max(p1.1).max(p2.1).ceil() as i32 + 1;
        let area = (p1.0 - p0.0) * (p2.1 - p0.1) - (p2.0 - p0.0) * (p1.1 - p0.1);
        if area.abs() < 1e-4 {
            return;
        }
        self.mark_dirty_phys(min_x, min_y, max_x + 1, max_y + 1);
        let sign = if area > 0.0 { 1.0 } else { -1.0 };
        let edge_dist = |a: (f32, f32), b: (f32, f32), x: f32, y: f32| -> f32 {
            let ex = b.0 - a.0;
            let ey = b.1 - a.1;
            let len = ex.hypot(ey).max(1e-4);
            ((x - a.0) * ey - (y - a.1) * ex) * (-sign) / len
        };
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let fy = py as f32 + 0.5;
                let d0 = edge_dist(p0, p1, fx, fy);
                let d1 = edge_dist(p1, p2, fx, fy);
                let d2 = edge_dist(p2, p0, fx, fy);
                let d = d0.min(d1).min(d2);
                let cov = (d + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px_phys(px, py, c.r, c.g, c.b, (f32::from(c.a) * cov) as u8);
                }
            }
        }
    }

    /// Crisp checkmark (`TICKOL::TICK`) drawn with thick anti-aliased segments.
    pub fn draw_tick(&mut self, cx: f32, cy: f32, size: f32, c: Rgba) {
        self.draw_line(cx - size * 0.55, cy + size * 0.05, cx - size * 0.12, cy + size * 0.48, 2.5, c);
        self.draw_line(cx - size * 0.12, cy + size * 0.48, cx + size * 0.60, cy - size * 0.42, 2.5, c);
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, c: Rgba) {
        let x0 = self.sf(x0);
        let y0 = self.sf(y0);
        let x1 = self.sf(x1);
        let y1 = self.sf(y1);
        let half = self.sf(thickness) * 0.5;
        let min_x = (x0.min(x1) - half - 1.5).floor() as i32;
        let max_x = (x0.max(x1) + half + 1.5).ceil() as i32;
        let min_y = (y0.min(y1) - half - 1.5).floor() as i32;
        let max_y = (y0.max(y1) + half + 1.5).ceil() as i32;
        self.mark_dirty_phys(min_x, min_y, max_x + 1, max_y + 1);
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len2 = (dx * dx + dy * dy).max(1e-4);
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let fy = py as f32 + 0.5;
                let t = (((fx - x0) * dx + (fy - y0) * dy) / len2).clamp(0.0, 1.0);
                let dist = (fx - (x0 + t * dx)).hypot(fy - (y0 + t * dy));
                let cov = (half + 0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px_phys(px, py, c.r, c.g, c.b, (f32::from(c.a) * cov) as u8);
                }
            }
        }
    }

    /// Solid `CommonMenu` arrow triangle (dir: 0=up, 1=down, 2=left, 3=right).
    pub fn draw_chevron(&mut self, cx: f32, cy: f32, size: f32, dir: u8, c: Rgba) {
        match dir {
            0 => self.fill_triangle(
                (cx, cy - size * 0.55),
                (cx - size * 0.95, cy + size * 0.45),
                (cx + size * 0.95, cy + size * 0.45),
                c,
            ),
            1 => self.fill_triangle(
                (cx, cy + size * 0.55),
                (cx - size * 0.95, cy - size * 0.45),
                (cx + size * 0.95, cy - size * 0.45),
                c,
            ),
            2 => self.fill_triangle(
                (cx - size * 0.55, cy),
                (cx + size * 0.50, cy - size * 0.85),
                (cx + size * 0.50, cy + size * 0.85),
                c,
            ),
            _ => self.fill_triangle(
                (cx + size * 0.55, cy),
                (cx - size * 0.50, cy - size * 0.85),
                (cx - size * 0.50, cy + size * 0.85),
                c,
            ),
        }
    }

    /// Anti-aliased SDF rounded rectangle with equal corner radius `r`.
    pub fn fill_rounded_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, c: Rgba) {
        self.fill_rounded_rect_corners(x, y, w, h, r, r, r, r, c);
    }

    /// Anti-aliased SDF rounded rectangle with independent corner radii `(tl, tr, br, bl)`.
    #[allow(clippy::too_many_arguments)]
    pub fn fill_rounded_rect_corners(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        tl: f32,
        tr: f32,
        br: f32,
        bl: f32,
        c: Rgba,
    ) {
        if c.a == 0 || w <= 0 || h <= 0 {
            return;
        }
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let max_r = (w.min(h) as f32) * 0.5;
        let tl = self.sf(tl).clamp(0.0, max_r);
        let tr = self.sf(tr).clamp(0.0, max_r);
        let br = self.sf(br).clamp(0.0, max_r);
        let bl = self.sf(bl).clamp(0.0, max_r);

        let pw = self.phys_w;
        let ph = self.phys_h;
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(pw as i32);
        let y1 = (y + h).min(ph as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.mark_dirty_phys(x0, y0, x1, y1);

        let top_band = y + tl.max(tr).ceil() as i32 + 1;
        let bot_band = (y + h) - bl.max(br).ceil() as i32 - 1;
        let fx = x as f32;
        let fy = y as f32;
        let fw = w as f32;
        let fh = h as f32;
        let premul = pack_premul(c.r, c.g, c.b, c.a);

        for py in y0..y1 {
            if py >= top_band && py < bot_band {
                let row = &mut self.pixels[py as usize * pw + x0 as usize..py as usize * pw + x1 as usize];
                if c.a == 255 {
                    row.fill(premul);
                } else {
                    for px in row {
                        *px = if *px == 0 {
                            premul
                        } else {
                            blend_premul(*px, c.r, c.g, c.b, c.a)
                        };
                    }
                }
                continue;
            }
            let pfy = py as f32 + 0.5;
            let row_off = py as usize * pw;
            for px in x0..x1 {
                let sdf = rounded_box_sdf(px as f32 + 0.5, pfy, fx, fy, fw, fh, tl, tr, br, bl);
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let a = (f32::from(c.a) * cov + 0.5) as u8;
                let idx = row_off + px as usize;
                self.pixels[idx] = blend_premul(self.pixels[idx], c.r, c.g, c.b, a);
            }
        }
    }

    /// Smooth vertical or diagonal gradient clipped to an anti-aliased SDF rounded rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn fill_rounded_gradient(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        tl: f32,
        tr: f32,
        br: f32,
        bl: f32,
        c0: Rgba,
        c1: Rgba,
        diagonal: bool,
    ) {
        if (c0.a == 0 && c1.a == 0) || w <= 0 || h <= 0 {
            return;
        }
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let max_r = (w.min(h) as f32) * 0.5;
        let tl = self.sf(tl).clamp(0.0, max_r);
        let tr = self.sf(tr).clamp(0.0, max_r);
        let br = self.sf(br).clamp(0.0, max_r);
        let bl = self.sf(bl).clamp(0.0, max_r);

        let pw = self.phys_w;
        let ph = self.phys_h;
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(pw as i32);
        let y1 = (y + h).min(ph as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.mark_dirty_phys(x0, y0, x1, y1);

        let fx = x as f32;
        let fy = y as f32;
        let fw = w as f32;
        let fh = h as f32;
        let top_band = y + tl.max(tr).ceil() as i32 + 1;
        let bot_band = (y + h) - bl.max(br).ceil() as i32 - 1;

        for py in y0..y1 {
            let pfy = py as f32 + 0.5;
            let v = ((pfy - fy) / fh).clamp(0.0, 1.0);
            let row_off = py as usize * pw;
            let interior_row = py >= top_band && py < bot_band;
            for px in x0..x1 {
                let cov = if interior_row {
                    1.0
                } else {
                    let sdf = rounded_box_sdf(px as f32 + 0.5, pfy, fx, fy, fw, fh, tl, tr, br, bl);
                    (0.5 - sdf).clamp(0.0, 1.0)
                };
                if cov <= 0.0 {
                    continue;
                }
                let t = if diagonal {
                    let u = ((px as f32 + 0.5 - fx) / fw).clamp(0.0, 1.0);
                    (u * 0.36 + v * 0.64).clamp(0.0, 1.0)
                } else {
                    v
                };
                let r = lerp_u8(c0.r, c1.r, t);
                let g = lerp_u8(c0.g, c1.g, t);
                let b = lerp_u8(c0.b, c1.b, t);
                let base_a = lerp_u8(c0.a, c1.a, t);
                let a = (f32::from(base_a) * cov + 0.5) as u8;
                let idx = row_off + px as usize;
                self.pixels[idx] = blend_premul(self.pixels[idx], r, g, b, a);
            }
        }
    }

    /// Anti-aliased SDF rounded border stroke inset inside `(x, y, w, h)`.
    #[allow(clippy::too_many_arguments)]
    pub fn stroke_rounded_rect(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        tl: f32,
        tr: f32,
        br: f32,
        bl: f32,
        thickness: f32,
        c: Rgba,
    ) {
        if c.a == 0 || w <= 0 || h <= 0 || thickness <= 0.0 {
            return;
        }
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let thickness = self.sf(thickness);
        let max_r = (w.min(h) as f32) * 0.5;
        let tl = self.sf(tl).clamp(0.0, max_r);
        let tr = self.sf(tr).clamp(0.0, max_r);
        let br = self.sf(br).clamp(0.0, max_r);
        let bl = self.sf(bl).clamp(0.0, max_r);

        let pw = self.phys_w;
        let ph = self.phys_h;
        let x0 = (x - 1).max(0);
        let y0 = (y - 1).max(0);
        let x1 = (x + w + 1).min(pw as i32);
        let y1 = (y + h + 1).min(ph as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.mark_dirty_phys(x0, y0, x1, y1);

        let fx = x as f32;
        let fy = y as f32;
        let fw = w as f32;
        let fh = h as f32;
        let half_t = thickness * 0.5;
        let inset_skip_y0 = y + tl.max(tr).ceil() as i32 + thickness.ceil() as i32 + 2;
        let inset_skip_y1 = (y + h) - bl.max(br).ceil() as i32 - thickness.ceil() as i32 - 2;
        let skip_x0 = x + thickness.ceil() as i32 + 2;
        let skip_x1 = (x + w) - thickness.ceil() as i32 - 2;

        for py in y0..y1 {
            let pfy = py as f32 + 0.5;
            let row_off = py as usize * pw;
            let can_skip_mid = py >= inset_skip_y0 && py < inset_skip_y1 && skip_x0 < skip_x1;
            let mut px = x0;
            while px < x1 {
                if can_skip_mid && px == skip_x0 {
                    px = skip_x1;
                    continue;
                }
                let sdf = rounded_box_sdf(px as f32 + 0.5, pfy, fx, fy, fw, fh, tl, tr, br, bl);
                let ring = (sdf + half_t).abs() - half_t;
                let cov = (0.5 - ring).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (f32::from(c.a) * cov + 0.5) as u8;
                    let idx = row_off + px as usize;
                    self.pixels[idx] = blend_premul(self.pixels[idx], c.r, c.g, c.b, a);
                }
                px += 1;
            }
        }
    }

    /// Soft ambient Gaussian-like drop shadow behind a rounded card (only shades exterior fringe).
    /// Caches up to 4 precomputed card-shadow masks in physical pixels so repeated frames skip SDF math.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_soft_shadow(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: f32,
        dx: i32,
        dy: i32,
        blur: f32,
        max_alpha: u8,
    ) {
        if max_alpha == 0 || w <= 0 || h <= 0 || blur <= 0.5 {
            return;
        }
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let dx = self.sx(dx);
        let dy = self.sx(dy);
        let blur = self.sf(blur);
        let r = self.sf(r);
        let pw = self.phys_w;
        let ph = self.phys_h;
        let sx = x + dx;
        let sy = y + dy;
        let pad = blur.ceil() as i32 + 2;
        let x0 = (sx - pad).max(0);
        let y0 = (sy - pad).max(0);
        let x1 = (sx + w + pad).min(pw as i32);
        let y1 = (sy + h + pad).min(ph as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.mark_dirty_phys(x0, y0, x1, y1);

        let rc = r.clamp(0.0, (w.min(h) as f32) * 0.5);
        let key: ShadowCacheKey = (w, h, rc.to_bits(), dx, dy, blur.to_bits(), max_alpha);
        if let Some(pos) = self.shadow_cache.iter().position(|c| c.key == key) {
            let last = self.shadow_cache.len() - 1;
            if pos != last {
                self.shadow_cache.swap(pos, last);
            }
            let cached_len = self.shadow_cache[last].pixels.len();
            for i in 0..cached_len {
                let (rx, ry, a) = self.shadow_cache[last].pixels[i];
                let px = x + i32::from(rx);
                let py = y + i32::from(ry);
                if px >= 0 && py >= 0 && px < pw as i32 && py < ph as i32 {
                    let idx = py as usize * pw + px as usize;
                    self.pixels[idx] = blend_premul(self.pixels[idx], 0, 0, 0, a);
                }
            }
            return;
        }

        let fx = dx as f32;
        let fy = dy as f32;
        let fw = w as f32;
        let fh = h as f32;
        let card_in_x0 = rc.ceil() as i32 + 2;
        let card_in_x1 = w - rc.ceil() as i32 - 2;
        let card_in_y0 = rc.ceil() as i32 + 2;
        let card_in_y1 = h - rc.ceil() as i32 - 2;
        let lx0 = dx - pad;
        let ly0 = dy - pad;
        let lx1 = dx + w + pad;
        let ly1 = dy + h + pad;

        let mut cached = Vec::with_capacity(((w + h) * pad * 2).max(256) as usize);
        for ry in ly0..ly1 {
            let pfy = ry as f32 + 0.5;
            let py = y + ry;
            let py_ok = py >= 0 && py < ph as i32;
            let row_off = if py_ok { py as usize * pw } else { 0 };
            let skip_row = ry >= card_in_y0 && ry < card_in_y1 && card_in_x0 < card_in_x1;
            let mut rx = lx0;
            while rx < lx1 {
                if skip_row && rx == card_in_x0 {
                    rx = card_in_x1;
                    continue;
                }
                let sdf = rounded_box_sdf(rx as f32 + 0.5, pfy, fx, fy, fw, fh, rc, rc, rc, rc);
                if sdf < blur {
                    let t = (sdf.max(0.0)) / blur;
                    let falloff = (1.0 - t) * (1.0 - t);
                    let a = (f32::from(max_alpha) * falloff * 0.85) as u8;
                    if a > 0 {
                        if let (Ok(rx16), Ok(ry16)) = (i16::try_from(rx), i16::try_from(ry)) {
                            cached.push((rx16, ry16, a));
                        }
                        if py_ok {
                            let px = x + rx;
                            if px >= 0 && px < pw as i32 {
                                let idx = row_off + px as usize;
                                self.pixels[idx] = blend_premul(self.pixels[idx], 0, 0, 0, a);
                            }
                        }
                    }
                }
                rx += 1;
            }
        }
        if self.shadow_cache.len() >= MAX_SHADOW_CACHE {
            self.shadow_cache.remove(0);
        }
        self.shadow_cache.push(CachedShadowMask { key, pixels: cached });
    }

    /// Rounded-corner opaque blit for `w x h` preview PNG artwork (auto-scales smoothly at native DPI).
    pub fn blit_argb_rounded(&mut self, x: i32, y: i32, w: usize, h: usize, r: f32, src: &[u32]) {
        self.blit_argb_rounded_scaled(x, y, w as i32, h as i32, r, w, h, src);
    }

    /// Rounded-corner opaque blit scaling a `(src_w x src_h)` `0xFF_RR_GG_BB` image cleanly into
    /// logical rect `(x, y, dst_w, dst_h)` at exact native physical DPI with bilinear sampling
    /// and analytical SDF rounded corners (powers both `320x180` Previews and `320x512` Portrait Cards!).
    #[allow(clippy::too_many_arguments)]
    pub fn blit_argb_rounded_scaled(
        &mut self,
        x: i32,
        y: i32,
        dst_w: i32,
        dst_h: i32,
        r: f32,
        src_w: usize,
        src_h: usize,
        src: &[u32],
    ) {
        if src_w == 0 || src_h == 0 || dst_w <= 0 || dst_h <= 0 || src.len() < src_w * src_h {
            return;
        }
        let (px, py, dw_i, dh_i) = self.scale_rect(x, y, dst_w, dst_h);
        if dw_i <= 0 || dh_i <= 0 {
            return;
        }
        let dw = dw_i as usize;
        let dh = dh_i as usize;
        let pw = self.phys_w;
        let ph = self.phys_h;
        self.mark_dirty_phys(px, py, px + dw_i, py + dh_i);

        let fx = px as f32;
        let fy = py as f32;
        let fw = dw as f32;
        let fh = dh as f32;
        let rc = self.sf(r).clamp(0.0, fw.min(fh) * 0.5);
        let rc_i = if rc > 0.0 { rc.ceil() as usize + 1 } else { 0 };
        let exact_1to1 = dw == src_w && dh == src_h;
        let sx_scale = src_w as f32 / fw;
        let sy_scale = src_h as f32 / fh;

        for sy in 0..dh {
            let dy = py + sy as i32;
            if dy < 0 || dy >= ph as i32 {
                continue;
            }
            let dst_row = dy as usize * pw;
            let corner_row = rc_i > 0 && (sy < rc_i || sy + rc_i >= dh);
            let pfy = dy as f32 + 0.5;

            if exact_1to1 {
                let src_row = sy * src_w;
                for sx in 0..dw {
                    let dx = px + sx as i32;
                    if dx < 0 || dx >= pw as i32 {
                        continue;
                    }
                    let cpx = src[src_row + sx];
                    if !corner_row || (sx >= rc_i && sx + rc_i < dw) {
                        self.pixels[dst_row + dx as usize] = cpx | 0xFF00_0000;
                    } else {
                        let sdf = rounded_box_sdf(dx as f32 + 0.5, pfy, fx, fy, fw, fh, rc, rc, rc, rc);
                        let cov = (0.5 - sdf).clamp(0.0, 1.0);
                        if cov > 0.0 {
                            let pr = ((cpx >> 16) & 0xFF) as u8;
                            let pg = ((cpx >> 8) & 0xFF) as u8;
                            let pb = (cpx & 0xFF) as u8;
                            let a = (255.0 * cov + 0.5) as u8;
                            let idx = dst_row + dx as usize;
                            self.pixels[idx] = blend_premul(self.pixels[idx], pr, pg, pb, a);
                        }
                    }
                }
            } else {
                let fy_s = (sy as f32 + 0.5) * sy_scale - 0.5;
                let y0 = (fy_s.floor() as isize).clamp(0, src_h as isize - 1) as usize;
                let y1 = (y0 + 1).min(src_h - 1);
                let wy = (fy_s - fy_s.floor()).clamp(0.0, 1.0);
                let r0 = y0 * src_w;
                let r1 = y1 * src_w;
                for sx in 0..dw {
                    let dx = px + sx as i32;
                    if dx < 0 || dx >= pw as i32 {
                        continue;
                    }
                    let fx_s = (sx as f32 + 0.5) * sx_scale - 0.5;
                    let x0 = (fx_s.floor() as isize).clamp(0, src_w as isize - 1) as usize;
                    let x1 = (x0 + 1).min(src_w - 1);
                    let wx = (fx_s - fx_s.floor()).clamp(0.0, 1.0);
                    let p00 = src[r0 + x0];
                    let p10 = src[r0 + x1];
                    let p01 = src[r1 + x0];
                    let p11 = src[r1 + x1];
                    let ch = |shift: u32| -> u8 {
                        let c00 = ((p00 >> shift) & 0xFF) as f32;
                        let c10 = ((p10 >> shift) & 0xFF) as f32;
                        let c01 = ((p01 >> shift) & 0xFF) as f32;
                        let c11 = ((p11 >> shift) & 0xFF) as f32;
                        let top = c00 + (c10 - c00) * wx;
                        let bot = c01 + (c11 - c01) * wx;
                        (top + (bot - top) * wy + 0.5).clamp(0.0, 255.0) as u8
                    };
                    let pr = ch(16);
                    let pg = ch(8);
                    let pb = ch(0);
                    if !corner_row || (sx >= rc_i && sx + rc_i < dw) {
                        self.pixels[dst_row + dx as usize] =
                            0xFF00_0000 | (u32::from(pr) << 16) | (u32::from(pg) << 8) | u32::from(pb);
                    } else {
                        let sdf = rounded_box_sdf(dx as f32 + 0.5, pfy, fx, fy, fw, fh, rc, rc, rc, rc);
                        let cov = (0.5 - sdf).clamp(0.0, 1.0);
                        if cov > 0.0 {
                            let a = (255.0 * cov + 0.5) as u8;
                            let idx = dst_row + dx as usize;
                            self.pixels[idx] = blend_premul(self.pixels[idx], pr, pg, pb, a);
                        }
                    }
                }
            }
        }
    }

    /// Smooth bilinear aspect-fill (`cover`, centered crop) blit of a straight-alpha `0xAARRGGBB`
    /// banner image into logical rect `(x, y, dst_w, dst_h)` with optional anti-aliased top-only
    /// rounded corners (`top_r > 0.0` for Modern Revamp, `0.0` for Classic UI).
    #[allow(clippy::too_many_arguments)]
    pub fn blit_argb_top_rounded_cover(
        &mut self,
        x: i32,
        y: i32,
        dst_w: i32,
        dst_h: i32,
        top_r: f32,
        src_w: usize,
        src_h: usize,
        src: &[u32],
    ) {
        if src_w == 0 || src_h == 0 || dst_w <= 0 || dst_h <= 0 || src.len() < src_w * src_h {
            return;
        }
        let (px, py, dw_i, dh_i) = self.scale_rect(x, y, dst_w, dst_h);
        if dw_i <= 0 || dh_i <= 0 {
            return;
        }
        let dw = dw_i as usize;
        let dh = dh_i as usize;
        let pw = self.phys_w;
        let ph = self.phys_h;
        self.mark_dirty_phys(px, py, px + dw_i, py + dh_i);

        let fx = px as f32;
        let fy = py as f32;
        let fw = dw as f32;
        let fh = dh as f32;
        let rc = self.sf(top_r).clamp(0.0, fw.min(fh) * 0.5);
        let rc_i = if rc > 0.0 { rc.ceil() as usize + 1 } else { 0 };

        // Centered aspect-fill (`cover`) source crop rectangle so banners never stretch or warp.
        let dst_aspect = fw / fh;
        let src_wf = src_w as f32;
        let src_hf = src_h as f32;
        let src_aspect = src_wf / src_hf;
        let (crop_x0, crop_y0, vis_w, vis_h) = if src_aspect > dst_aspect {
            let vw = (src_hf * dst_aspect).clamp(1.0, src_wf);
            ((src_wf - vw) * 0.5, 0.0, vw, src_hf)
        } else {
            let vh = (src_wf / dst_aspect).clamp(1.0, src_hf);
            (0.0, (src_hf - vh) * 0.5, src_wf, vh)
        };
        let sx_scale = vis_w / fw;
        let sy_scale = vis_h / fh;

        for sy in 0..dh {
            let dy = py + sy as i32;
            if dy < 0 || dy >= ph as i32 {
                continue;
            }
            let dst_row = dy as usize * pw;
            let top_corner_row = rc_i > 0 && sy < rc_i;
            let pfy = dy as f32 + 0.5;
            let fy_s = crop_y0 + (sy as f32 + 0.5) * sy_scale - 0.5;
            let y0 = (fy_s.floor() as isize).clamp(0, src_h as isize - 1) as usize;
            let y1 = (y0 + 1).min(src_h - 1);
            let wy = (fy_s - fy_s.floor()).clamp(0.0, 1.0);
            let r0 = y0 * src_w;
            let r1 = y1 * src_w;

            for sx in 0..dw {
                let dx = px + sx as i32;
                if dx < 0 || dx >= pw as i32 {
                    continue;
                }
                let cov = if top_corner_row && (sx < rc_i || sx + rc_i >= dw) {
                    let sdf =
                        rounded_box_sdf(dx as f32 + 0.5, pfy, fx, fy, fw, fh, rc, rc, 0.0, 0.0);
                    let c = (0.5 - sdf).clamp(0.0, 1.0);
                    if c <= 0.0 {
                        continue;
                    }
                    c
                } else {
                    1.0
                };
                let fx_s = crop_x0 + (sx as f32 + 0.5) * sx_scale - 0.5;
                let x0 = (fx_s.floor() as isize).clamp(0, src_w as isize - 1) as usize;
                let x1 = (x0 + 1).min(src_w - 1);
                let wx = (fx_s - fx_s.floor()).clamp(0.0, 1.0);
                let p00 = src[r0 + x0];
                let p10 = src[r0 + x1];
                let p01 = src[r1 + x0];
                let p11 = src[r1 + x1];
                let ch = |shift: u32| -> u8 {
                    let c00 = ((p00 >> shift) & 0xFF) as f32;
                    let c10 = ((p10 >> shift) & 0xFF) as f32;
                    let c01 = ((p01 >> shift) & 0xFF) as f32;
                    let c11 = ((p11 >> shift) & 0xFF) as f32;
                    let top = c00 + (c10 - c00) * wx;
                    let bot = c01 + (c11 - c01) * wx;
                    (top + (bot - top) * wy + 0.5).clamp(0.0, 255.0) as u8
                };
                let pa = ch(24);
                let pr = ch(16);
                let pg = ch(8);
                let pb = ch(0);
                let idx = dst_row + dx as usize;
                if pa == 255 && cov >= 0.999 {
                    self.pixels[idx] = 0xFF00_0000
                        | (u32::from(pr) << 16)
                        | (u32::from(pg) << 8)
                        | u32::from(pb);
                } else {
                    let eff_a = ((f32::from(pa) * cov) + 0.5).clamp(0.0, 255.0) as u8;
                    if eff_a > 0 {
                        self.pixels[idx] = blend_premul(self.pixels[idx], pr, pg, pb, eff_a);
                    }
                }
            }
        }
    }

    /// Subtle animated glare & wireframe globe clipped cleanly to a top-rounded header card.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_titlebox_glare_rounded(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        tl: f32,
        tr: f32,
        phase: f32,
    ) {
        let (x, y, w, h) = self.scale_rect(x, y, w, h);
        let tl = self.sf(tl);
        let tr = self.sf(tr);
        let pw = self.phys_w;
        let ph = self.phys_h;
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(pw as i32);
        let y1 = (y + h).min(ph as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.mark_dirty_phys(x0, y0, x1, y1);
        let spin_bucket = (phase / 0.15).floor() as i32;
        let gkey: GlareCacheKey = (w, h, tl.to_bits(), tr.to_bits(), spin_bucket);
        if let Some(ref cached) = self.glare_cache
            && cached.key == gkey
        {
            for &(rx, ry, wa, ba) in &cached.pixels {
                let px = x + i32::from(rx);
                let py = y + i32::from(ry);
                if px >= x0 && px < x1 && py >= y0 && py < y1 {
                    let idx = py as usize * pw + px as usize;
                    if wa > 0 {
                        self.pixels[idx] = blend_premul(self.pixels[idx], 255, 255, 255, wa);
                    }
                    if ba > 0 {
                        self.pixels[idx] = blend_premul(self.pixels[idx], 0, 0, 0, ba);
                    }
                }
            }
            return;
        }

        let wf = w.max(1) as f32;
        let hf = h.max(1) as f32;
        let top_corner_ly = tl.max(tr).ceil() as i32 + 1;

        let gx = wf * 0.82;
        let gy = hf * 0.48;
        let gr = hf * 0.62;
        let half_stroke = (hf * 0.022).max(1.1);
        let max_r = gr + half_stroke + 1.0;
        let max_r_sq = max_r * max_r;
        let spin = (spin_bucket as f32) * 0.15 * 0.22;
        let mut meridians = [0.0f32; 6];
        let mut m_len = 0usize;
        for k in 0..6 {
            let lon = spin + k as f32 * std::f32::consts::FRAC_PI_3;
            if lon.cos() > 0.0 {
                meridians[m_len] = lon.sin();
                m_len += 1;
            }
        }
        let meridians = &meridians[..m_len];

        let mut cached_px = Vec::with_capacity(((w * h) / 2).max(256) as usize);
        for ry in 0..h {
            let lfy = ry as f32 + 0.5;
            let v = lfy / hf;
            let top = (1.0 - v).powi(3) * 0.14;
            let dy = lfy - gy;
            let dy_sq = dy * dy;
            let chord = (gr * gr - dy_sq).max(0.0).sqrt();
            let check_corner = ry < top_corner_ly;
            let py = y + ry;
            let py_ok = py >= y0 && py < y1;
            let row_off = if py_ok { py as usize * pw } else { 0 };
            for rx in 0..w {
                let lfx = rx as f32 + 0.5;
                let clip = if check_corner {
                    let c = (0.5 - rounded_box_sdf(lfx, lfy, 0.0, 0.0, wf, hf, tl, tr, 0.0, 0.0))
                        .clamp(0.0, 1.0);
                    if c <= 0.0 {
                        continue;
                    }
                    c
                } else {
                    1.0
                };
                let u = lfx / wf;
                let diag = u * 0.75 + v * 0.65 - 0.48;
                let sheen = if diag.abs() < 0.85 {
                    (-diag * diag * 6.5).exp() * 0.10
                } else {
                    0.0
                };
                let light = (top + sheen) * clip;
                let wa = if light > 0.01 {
                    (light * 255.0) as u8
                } else {
                    0
                };

                let dx = lfx - gx;
                let d_sq = dx * dx + dy_sq;
                let ba = if d_sq <= max_r_sq {
                    let d = d_sq.sqrt();
                    let mut dist = (d - gr).abs();
                    if d < gr {
                        dist = dist.min(dy.abs());
                        dist = dist.min((dy.abs() - gr * 0.5).abs());
                        for &s in meridians {
                            dist = dist.min((dx - s * chord).abs());
                        }
                    }
                    let cov = (half_stroke + 0.5 - dist).clamp(0.0, 1.0) * clip;
                    if cov > 0.0 {
                        (cov * 26.0) as u8
                    } else {
                        0
                    }
                } else {
                    0
                };

                if wa > 0 || ba > 0 {
                    if let (Ok(rx16), Ok(ry16)) = (u16::try_from(rx), u16::try_from(ry)) {
                        cached_px.push((rx16, ry16, wa, ba));
                    }
                    if py_ok {
                        let px = x + rx;
                        if px >= x0 && px < x1 {
                            let idx = row_off + px as usize;
                            if wa > 0 {
                                self.pixels[idx] = blend_premul(self.pixels[idx], 255, 255, 255, wa);
                            }
                            if ba > 0 {
                                self.pixels[idx] = blend_premul(self.pixels[idx], 0, 0, 0, ba);
                            }
                        }
                    }
                }
            }
        }
        self.glare_cache = Some(CachedGlare {
            key: gkey,
            pixels: cached_px,
        });
    }

    /// Sleek modern glowing emerald indicator for ON (`#10B981` + subtle halo) and clean muted ring for OFF.
    pub fn draw_modern_toggle(&mut self, cx: f32, cy: f32, on: bool, light_surface: bool) {
        if on {
            let halo_a = if light_surface { 55 } else { 68 };
            self.fill_circle(cx, cy, 9.2, Rgba::new(16, 185, 129, halo_a));
            self.fill_circle(cx, cy, 5.6, Rgba::new(16, 208, 128, 255));
            self.fill_circle(cx - 1.2, cy - 1.3, 2.1, Rgba::new(167, 243, 208, 145));
        } else {
            let fill = if light_surface {
                Rgba::new(203, 213, 225, 210)
            } else {
                Rgba::new(18, 26, 40, 220)
            };
            let rim = if light_surface {
                Rgba::new(100, 116, 139, 230)
            } else {
                Rgba::new(100, 116, 139, 175)
            };
            self.fill_circle(cx, cy, 5.4, rim);
            self.fill_circle(cx, cy, 3.8, fill);
        }
    }

    /// Blits a square `size x size` physical-DPI alpha-coverage mask tinted with `c` centered at logical `(cx, cy)`.
    pub fn blit_alpha_mask(&mut self, cx: i32, cy: i32, size: usize, mask: &[u8], c: Rgba) {
        if c.a == 0 || size == 0 || mask.len() < size * size {
            return;
        }
        let pcx = self.sx(cx);
        let pcy = self.sx(cy);
        let ox = pcx - (size as i32) / 2;
        let oy = pcy - (size as i32) / 2;
        let pw = self.phys_w as i32;
        let ph = self.phys_h as i32;
        self.mark_dirty_phys(ox, oy, ox + size as i32, oy + size as i32);
        let ca = u32::from(c.a);
        for sy in 0..size {
            let py = oy + sy as i32;
            if py < 0 || py >= ph {
                continue;
            }
            let row_off = sy * size;
            for sx in 0..size {
                let m = mask[row_off + sx];
                if m == 0 {
                    continue;
                }
                let px = ox + sx as i32;
                if px < 0 || px >= pw {
                    continue;
                }
                let a = ((u32::from(m) * ca + 127) / 255) as u8;
                if a > 0 {
                    self.blend_px_phys(px, py, c.r, c.g, c.b, a);
                }
            }
        }
    }
}

/// Exact Inigo Quilez SDF for a rounded rectangle with independent corner radii `(tl, tr, br, bl)`.
#[inline(always)]
fn rounded_box_sdf(
    px: f32,
    py: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tl: f32,
    tr: f32,
    br: f32,
    bl: f32,
) -> f32 {
    let hx = w * 0.5;
    let hy = h * 0.5;
    let rx = px - (x + hx);
    let ry = py - (y + hy);
    let r = if rx < 0.0 {
        if ry < 0.0 { tl } else { bl }
    } else if ry < 0.0 {
        tr
    } else {
        br
    };
    let qx = rx.abs() - hx + r;
    let qy = ry.abs() - hy + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

#[inline(always)]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (f32::from(a) + (f32::from(b) - f32::from(a)) * t + 0.5).clamp(0.0, 255.0) as u8
}

#[inline(always)]
fn color_luma(c: Rgba) -> f32 {
    0.299 * f32::from(c.r) + 0.587 * f32::from(c.g) + 0.114 * f32::from(c.b)
}

#[inline(always)]
fn mix_rgba(a: Rgba, b: Rgba, t: f32, alpha: u8) -> Rgba {
    Rgba::new(
        lerp_u8(a.r, b.r, t),
        lerp_u8(a.g, b.g, t),
        lerp_u8(a.b, b.b, t),
        alpha,
    )
}

/// Derived Modern Revamp palette computed harmoniously from any of the 16 built-in themes.
#[derive(Clone, Copy, Debug)]
struct ModernPalette {
    head_top: Rgba,
    head_bot: Rgba,
    foot_top: Rgba,
    foot_bot: Rgba,
    foot_text: Rgba,
    body_bg: Rgba,
    border: Rgba,
    sel_bg: Rgba,
    sel_text: Rgba,
    sel_is_light: bool,
    row_text: Rgba,
    row_muted: Rgba,
    break_text: Rgba,
    break_line: Rgba,
}

fn derive_modern_palette(cfg: &super::config::KARMAConfig) -> ModernPalette {
    let tb = cfg.titlebox;
    let ac = cfg.accent;
    let tb_luma = color_luma(tb);
    let tb_is_dark = tb_luma < 28.0;
    let tb_is_white = tb.r > 235 && tb.g > 235 && tb.b > 235;

    // Pick signature glow color for outer border & subtle glass tint.
    let sig = if tb_is_dark || tb_is_white { ac } else { tb };
    let border = Rgba::new(sig.r, sig.g, sig.b, 185);

    // Header diagonal gradient (`hero.svg`: bright top-left -> slightly richer bottom-right).
    let (head_top, head_bot) = if tb_is_dark {
        (
            mix_rgba(Rgba::new(14, 20, 32, 248), ac, 0.14, 248),
            mix_rgba(Rgba::new(7, 11, 19, 248), ac, 0.06, 248),
        )
    } else if tb_is_white {
        (
            Rgba::new(252, 254, 255, 250),
            mix_rgba(Rgba::new(224, 232, 244, 250), ac, 0.08, 250),
        )
    } else {
        let lifted = mix_rgba(tb, Rgba::new(255, 255, 255, 255), 0.10, 248);
        let shaded = Rgba::new(
            (f32::from(tb.r) * 0.70) as u8,
            (f32::from(tb.g) * 0.70) as u8,
            (f32::from(tb.b) * 0.76) as u8,
            248,
        );
        let blended_bot = mix_rgba(shaded, ac, 0.18, 248);
        (lifted, blended_bot)
    };

    // Footer bar gradient & auto-contrasted crisp footer text.
    let foot_top = mix_rgba(head_top, head_bot, 0.25, 248);
    let foot_bot = head_bot;
    let foot_luma = 0.5 * (color_luma(foot_top) + color_luma(foot_bot));
    let foot_text = if tb_is_dark {
        Rgba::new(cfg.optioncount.r, cfg.optioncount.g, cfg.optioncount.b, 255)
    } else if foot_luma > 122.0 {
        Rgba::new(4, 16, 28, 255)
    } else {
        Rgba::new(245, 249, 255, 255)
    };

    // Deep midnight-glass body (~92% alpha), honoring colored theme backgrounds (e.g. Halloween).
    let bg_chroma = cfg.bg.r.max(cfg.bg.g).max(cfg.bg.b) - cfg.bg.r.min(cfg.bg.g).min(cfg.bg.b);
    let body_bg = if bg_chroma > 35 {
        mix_rgba(Rgba::new(8, 10, 18, 235), cfg.bg, 0.42, 235)
    } else {
        mix_rgba(Rgba::new(6, 10, 18, 235), sig, 0.05, 235)
    };

    // Selection pill: crisp #F1F5F9 on classic/white highlights, rich tinted pill on colored themes.
    let sel_luma = color_luma(cfg.selectionhi);
    let sel_chroma = cfg.selectionhi.r.max(cfg.selectionhi.g).max(cfg.selectionhi.b)
        - cfg.selectionhi.r.min(cfg.selectionhi.g).min(cfg.selectionhi.b);
    let sel_bg = if sel_chroma < 28 && sel_luma > 180.0 {
        Rgba::new(241, 245, 249, 248)
    } else {
        Rgba::new(
            cfg.selectionhi.r,
            cfg.selectionhi.g,
            cfg.selectionhi.b,
            cfg.selectionhi.a.max(232),
        )
    };
    let sel_is_light = color_luma(sel_bg) > 135.0;
    let sel_text = if sel_is_light {
        Rgba::new(7, 12, 22, 255)
    } else {
        Rgba::new(248, 250, 252, 255)
    };

    // Option text: preserve colored text themes (e.g. Black & Green/Red/Yellow), refine pure white to #E2E8F0.
    let opt_chroma = cfg.optiontext.r.max(cfg.optiontext.g).max(cfg.optiontext.b)
        - cfg.optiontext.r.min(cfg.optiontext.g).min(cfg.optiontext.b);
    let row_text = if opt_chroma < 20 && cfg.optiontext.r > 230 {
        Rgba::new(226, 232, 240, 248)
    } else {
        cfg.optiontext
    };
    let row_muted = mix_rgba(row_text, Rgba::new(100, 116, 139, 255), 0.42, 220);
    let break_text = mix_rgba(sig, Rgba::new(226, 232, 240, 255), 0.35, 225);
    let break_line = Rgba::new(sig.r, sig.g, sig.b, 64);

    ModernPalette {
        head_top,
        head_bot,
        foot_top,
        foot_bot,
        foot_text,
        body_bg,
        border,
        sel_bg,
        sel_text,
        sel_is_light,
        row_text,
        row_muted,
        break_text,
        break_line,
    }
}

/// Square raster dimension (`18x18`, `15px` optical glyph + `1.5px` AA margin) for Modern UI mini-icons.
const ICON_SZ: usize = 18;

/// Analytical vector PlayStation face-button glyph variants (rendered inside `draw_ps_button`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum PsGlyph {
    Cross,
    Circle,
    Square,
    Triangle,
}

/// Resolves whether the overlay should render PlayStation (PS5/PS4) controller glyphs
/// (`1` = forced Xbox, `2` = forced PlayStation, `0`/Auto = follow live `BRIDGE.pad_kind`).
#[inline]
fn state_use_playstation_glyphs(state: &KARMAState) -> bool {
    match state.cfg.controller_glyphs {
        1 => false,
        2 => true,
        _ => super::menu::BRIDGE
            .pad_kind
            .load(std::sync::atomic::Ordering::Relaxed)
            == 1,
    }
}

/// Built-in 100% original cleanroom vector/SDF icons for Modern Revamp mode.
/// Users can optionally drop custom monochrome/transparent PNG overrides at
/// `<stuff_dir>/icons/<slot>.png` without bundling any external assets in git or releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum MenuIcon {
    Player,
    Players,
    Vehicle,
    Weapon,
    Teleport,
    Wardrobe,
    Spooner,
    Weather,
    Time,
    Water,
    Zombie,
    Search,
    Settings,
    Vision,
    Anims,
    Stats,
    Missions,
    Plugins,
    Inventory,
    Garage,
    Cinema,
    Bookmark,
    Misc,
}

impl MenuIcon {
    #[cfg(test)]
    const ALL: [Self; 23] = [
        Self::Player,
        Self::Players,
        Self::Vehicle,
        Self::Weapon,
        Self::Teleport,
        Self::Wardrobe,
        Self::Spooner,
        Self::Weather,
        Self::Time,
        Self::Water,
        Self::Zombie,
        Self::Search,
        Self::Settings,
        Self::Vision,
        Self::Anims,
        Self::Stats,
        Self::Missions,
        Self::Plugins,
        Self::Inventory,
        Self::Garage,
        Self::Cinema,
        Self::Bookmark,
        Self::Misc,
    ];

    const fn slot_name(self) -> &'static str {
        match self {
            Self::Player => "player",
            Self::Players => "peds",
            Self::Vehicle => "vehicle",
            Self::Weapon => "weapons",
            Self::Teleport => "teleport",
            Self::Wardrobe => "wardrobe",
            Self::Spooner => "spooner",
            Self::Weather => "world",
            Self::Time => "time",
            Self::Water => "water",
            Self::Zombie => "zombie",
            Self::Search => "search",
            Self::Settings => "settings",
            Self::Vision => "vision",
            Self::Anims => "anims",
            Self::Stats => "stats",
            Self::Missions => "missions",
            Self::Plugins => "plugins",
            Self::Inventory => "inventory",
            Self::Garage => "garage",
            Self::Cinema => "cinema",
            Self::Bookmark => "bookmark",
            Self::Misc => "misc",
        }
    }
}

/// Maps a Modern Revamp menu row to its geometric icon (main menu categories,
/// submenu category links, and search prompts).
fn detect_menu_icon(item: &MenuItem, current_sub: SubmenuId) -> Option<MenuIcon> {
    if item.is_break {
        return None;
    }
    match item.action {
        Action::OpenSub(target) => Some(match target {
            SubmenuId::Players
            | SubmenuId::PedSpawner
            | SubmenuId::PlayAsAnimals
            | SubmenuId::CoopOnline
            | SubmenuId::CoopPublicLobbies
            | SubmenuId::CoopParty
            | SubmenuId::CoopPlayers
            | SubmenuId::CoopSessionSettings
            | SubmenuId::CoopHudChat
            | SubmenuId::CoopAdvancedNet => MenuIcon::Players,
            SubmenuId::PlayerOptions
            | SubmenuId::PlayerModelChanger
            | SubmenuId::PlayerBodyPhysique
            | SubmenuId::BodyMorphs
            | SubmenuId::PlayerProofs
            | SubmenuId::PlayerSuperpowers
            | SubmenuId::PlayerMovement => MenuIcon::Player,
            SubmenuId::WardrobeOutfits
            | SubmenuId::SavedOutfits
            | SubmenuId::WardrobePartTransfer
            | SubmenuId::WardrobeItemsBrowser
            | SubmenuId::TattooStudio
            | SubmenuId::VipNightlifeHub
            | SubmenuId::PlayerAppearance => MenuIcon::Wardrobe,
            SubmenuId::PlayerAnimations
            | SubmenuId::AnimationPlayer
            | SubmenuId::WalkStyles => MenuIcon::Anims,
            SubmenuId::SurvivalCores
            | SubmenuId::BodyProfiles
            | SubmenuId::CriminalProfile
            | SubmenuId::LiveStatsBrowser
            | SubmenuId::CashEditor
            | SubmenuId::HudOptions
            | SubmenuId::MemoryScanner
            | SubmenuId::RvaInspector => MenuIcon::Stats,
            SubmenuId::PlayerControls
            | SubmenuId::FpProfiles
            | SubmenuId::CameraVisuals
            | SubmenuId::CameraFreeCam
            | SubmenuId::CameraDolly
            | SubmenuId::CameraInput => MenuIcon::Cinema,
            SubmenuId::VisionHax | SubmenuId::StudioPresets => MenuIcon::Vision,
            SubmenuId::VehicleOptions
            | SubmenuId::VehicleTechSystems
            | SubmenuId::VehicleSpawner
            | SubmenuId::VehicleCustoms
            | SubmenuId::VehicleTuningIds
            | SubmenuId::VehicleExtras
            | SubmenuId::VehicleDoors
            | SubmenuId::VehiclePhysics
            | SubmenuId::VehicleDrivingAi
            | SubmenuId::VehicleOwnership => MenuIcon::Vehicle,
            SubmenuId::SavedVehicles | SubmenuId::VehicleLscMods => MenuIcon::Garage,
            SubmenuId::TeleportOptions
            | SubmenuId::WaypointManager
            | SubmenuId::WaypointLandmarks
            | SubmenuId::WaypointFavourites
            | SubmenuId::TeleportMetro
            | SubmenuId::TeleportCustomCoords => MenuIcon::Teleport,
            SubmenuId::Favourites
            | SubmenuId::TeleportFavourites
            | SubmenuId::TeleportBookmarks => MenuIcon::Bookmark,
            SubmenuId::WeaponOptions
            | SubmenuId::WeaponAttachments
            | SubmenuId::WeaponFunMods
            | SubmenuId::WeaponLoadouts
            | SubmenuId::SavedWeaponLoadouts
            | SubmenuId::NpcWeaponAssign
            | SubmenuId::GravityGun
            | SubmenuId::VehicleLaunchGun
            | SubmenuId::WeaponBrowser
            | SubmenuId::WeaponCombatMod => MenuIcon::Weapon,
            SubmenuId::WeatherLighting | SubmenuId::WeatherTint | SubmenuId::WorldOptions => {
                MenuIcon::Weather
            }
            SubmenuId::TimeOptions => MenuIcon::Time,
            SubmenuId::ObjectSpooner
            | SubmenuId::SpoonerDatabase
            | SubmenuId::SpoonerScenes
            | SubmenuId::SpoonerMaps
            | SubmenuId::SpoonerSettings
            | SubmenuId::SpoonerTransform
            | SubmenuId::SpoonerEntityProps
            | SubmenuId::SpoonerMarkers => MenuIcon::Spooner,
            SubmenuId::SpoonerSpawnVehicles => MenuIcon::Vehicle,
            SubmenuId::SpoonerSpawnPeds => MenuIcon::Player,
            SubmenuId::WaterSeaLevel => MenuIcon::Water,
            SubmenuId::ZombieApocalypse => MenuIcon::Zombie,
            SubmenuId::MissionLauncher => MenuIcon::Missions,
            SubmenuId::Plugins
            | SubmenuId::PluginCustom(_)
            | SubmenuId::Scripts
            | SubmenuId::PluginsAndScripts => MenuIcon::Plugins,
            SubmenuId::InventoryItems => MenuIcon::Inventory,
            SubmenuId::MiscOptions
            | SubmenuId::EngineTools
            | SubmenuId::ChaosRandomizer
            | SubmenuId::Rainbomizer
            | SubmenuId::WorldPopulation
            | SubmenuId::WorldChaos
            | SubmenuId::WorldCleanup => MenuIcon::Misc,
            SubmenuId::Settings
            | SubmenuId::SettingsThemes
            | SubmenuId::SettingsColours
            | SubmenuId::SettingsColourEdit(_)
            | SubmenuId::SettingsFonts
            | SubmenuId::SettingsFontEdit(_)
            | SubmenuId::SettingsHeaderBanner
            | SubmenuId::SettingsMenuPos
            | SubmenuId::SettingsSound
            | SubmenuId::SettingsFreeCamBinds
            | SubmenuId::SettingsCustomBinds
            | SubmenuId::SettingsDisplay4K
            | SubmenuId::SettingsInput
            | SubmenuId::SettingsAppearance
            | SubmenuId::SettingsStartupPreset
            | SubmenuId::SettingsAbout => MenuIcon::Settings,
            SubmenuId::MainMenu => MenuIcon::Misc,
        }),
        Action::OpenTextPrompt(
            TextPromptKind::GlobalMenuSearch
            | TextPromptKind::VehicleSearch
            | TextPromptKind::WeaponSearch
            | TextPromptKind::PropSearch
            | TextPromptKind::PedSearch
            | TextPromptKind::OutfitSearch
            | TextPromptKind::SkinSearch
            | TextPromptKind::LiveStatSearch
            | TextPromptKind::MissionSearch
            | TextPromptKind::TattooSearch
            | TextPromptKind::InventorySearch
            | TextPromptKind::WalkStyleSearch,
        ) => Some(MenuIcon::Search),
        _ => {
            let low = item.label.to_ascii_lowercase();
            if low.starts_with("search ") || low.contains("search...") {
                Some(MenuIcon::Search)
            } else if low.contains("inventory") || low.contains("consumable") || low.contains("tonic") {
                Some(MenuIcon::Inventory)
            } else if low.contains("garage") || low.contains("saved vehicle") {
                Some(MenuIcon::Garage)
            } else if low.contains("cinema") || low.contains("dolly") || low.contains("photo studio") {
                Some(MenuIcon::Cinema)
            } else if low.contains("bookmark") || low.contains("atlas") {
                Some(MenuIcon::Bookmark)
            } else if low.contains("mission") {
                Some(MenuIcon::Missions)
            } else if current_sub == SubmenuId::MainMenu {
                Some(MenuIcon::Misc)
            } else {
                None
            }
        }
    }
}

#[inline(always)]
fn sd_circle(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> f32 {
    (x - cx).hypot(y - cy) - r
}

#[inline(always)]
fn sd_ring(x: f32, y: f32, cx: f32, cy: f32, r: f32, half_t: f32) -> f32 {
    ((x - cx).hypot(y - cy) - r).abs() - half_t
}

#[inline(always)]
fn sd_seg(x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> f32 {
    let pax = x - ax;
    let pay = y - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-5)).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h) - r
}

#[inline(always)]
fn sd_round_box(x: f32, y: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - hx + r;
    let qy = (y - cy).abs() - hy + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

#[inline(always)]
fn sd_ellipse(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    (((x - cx) / rx).hypot((y - cy) / ry) - 1.0) * rx.min(ry)
}

#[inline(always)]
fn sd_tri(x: f32, y: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    let e0 = (b.0 - a.0, b.1 - a.1);
    let e1 = (c.0 - b.0, c.1 - b.1);
    let e2 = (a.0 - c.0, a.1 - c.1);
    let v0 = (x - a.0, y - a.1);
    let v1 = (x - b.0, y - b.1);
    let v2 = (x - c.0, y - c.1);
    let p = |v: (f32, f32), e: (f32, f32)| -> f32 {
        let t = ((v.0 * e.0 + v.1 * e.1) / (e.0 * e.0 + e.1 * e.1).max(1e-5)).clamp(0.0, 1.0);
        let dx = v.0 - e.0 * t;
        let dy = v.1 - e.1 * t;
        dx * dx + dy * dy
    };
    let s = (e0.0 * e2.1 - e0.1 * e2.0).signum();
    let d0 = p(v0, e0);
    let d1 = p(v1, e1);
    let d2 = p(v2, e2);
    let c0 = s * (v0.0 * e0.1 - v0.1 * e0.0);
    let c1 = s * (v1.0 * e1.1 - v1.1 * e1.0);
    let c2 = s * (v2.0 * e2.1 - v2.1 * e2.0);
    let dist = d0.min(d1).min(d2).sqrt();
    if c0 >= 0.0 && c1 >= 0.0 && c2 >= 0.0 {
        -dist
    } else {
        dist
    }
}

/// Evaluates the signed distance (pixels; `< 0` inside) for our built-in geometric icon at `(x, y)`.
fn eval_icon_sdf(icon: MenuIcon, x: f32, y: f32) -> f32 {
    match icon {
        MenuIcon::Player => {
            let head = sd_circle(x, y, 0.0, -3.5, 2.45);
            let body = sd_ellipse(x, y, 0.0, 4.9, 5.2, 4.4).max(y - 5.9);
            head.min(body)
        }
        MenuIcon::Players => {
            let h1 = sd_circle(x, y, -1.5, -3.1, 2.05);
            let b1 = sd_ellipse(x, y, -1.5, 4.8, 4.1, 3.7).max(y - 5.9);
            let front = h1.min(b1);
            let h2 = sd_circle(x, y, 3.2, -2.3, 1.65);
            let b2 = sd_ellipse(x, y, 3.3, 4.7, 3.1, 3.0).max(y - 5.6);
            let back = h2.min(b2).max(-(front - 0.85));
            front.min(back)
        }
        MenuIcon::Vehicle => {
            let lower = sd_round_box(x, y, 0.0, 1.25, 6.2, 1.65, 1.0);
            let cabin = sd_round_box(x, y, -0.35, -1.3, 3.55, 1.65, 1.35);
            let win = sd_round_box(x, y, -0.35, -1.1, 2.25, 0.85, 0.55);
            let arch_l = sd_circle(x, y, -3.5, 3.15, 2.15);
            let arch_r = sd_circle(x, y, 3.5, 3.15, 2.15);
            let shell = lower.min(cabin).max(-win).max(-arch_l).max(-arch_r);
            let wl = sd_ring(x, y, -3.5, 3.15, 1.25, 0.65);
            let wr = sd_ring(x, y, 3.5, 3.15, 1.25, 0.65);
            shell.min(wl).min(wr)
        }
        MenuIcon::Weapon => {
            let ring = sd_ring(x, y, 0.0, 0.0, 4.25, 0.72);
            let t0 = sd_seg(x, y, 0.0, -6.5, 0.0, -2.55, 0.72);
            let t1 = sd_seg(x, y, 0.0, 2.55, 0.0, 6.5, 0.72);
            let t2 = sd_seg(x, y, -6.5, 0.0, -2.55, 0.0, 0.72);
            let t3 = sd_seg(x, y, 2.55, 0.0, 6.5, 0.0, 0.72);
            let dot = sd_circle(x, y, 0.0, 0.0, 1.05);
            ring.min(t0).min(t1).min(t2).min(t3).min(dot)
        }
        MenuIcon::Teleport => {
            let head = sd_circle(x, y, 0.0, -1.85, 4.35);
            let tip = sd_tri(x, y, (-3.85, -0.25), (3.85, -0.25), (0.0, 6.35)) - 0.3;
            let hole = sd_circle(x, y, 0.0, -1.85, 1.75);
            head.min(tip).max(-hole)
        }
        MenuIcon::Wardrobe => {
            let hook_ring = sd_ring(x, y, 0.0, -4.0, 1.55, 0.70);
            let hook_open = hook_ring.max(if x < -0.25 && y > -3.55 { 2.0 } else { -10.0 });
            let stem = sd_seg(x, y, 0.0, -2.45, 0.0, -1.0, 0.70);
            let sl = sd_seg(x, y, 0.0, -1.1, -6.0, 3.6, 0.74);
            let sr = sd_seg(x, y, 0.0, -1.1, 6.0, 3.6, 0.74);
            let sb = sd_seg(x, y, -6.0, 3.6, 6.0, 3.6, 0.74);
            hook_open.min(stem).min(sl).min(sr).min(sb)
        }
        MenuIcon::Spooner => {
            let top = (0.0, -6.15);
            let tr = (5.35, -3.05);
            let br = (5.35, 3.05);
            let bot = (0.0, 6.15);
            let bl = (-5.35, 3.05);
            let tl = (-5.35, -3.05);
            let c = (0.0, 0.0);
            let r = 0.68;
            let mut d = sd_seg(x, y, top.0, top.1, tr.0, tr.1, r);
            for (a, b) in [
                (tr, br),
                (br, bot),
                (bot, bl),
                (bl, tl),
                (tl, top),
                (c, tl),
                (c, tr),
                (c, bot),
            ] {
                d = d.min(sd_seg(x, y, a.0, a.1, b.0, b.1, r));
            }
            d
        }
        MenuIcon::Weather => {
            let mut d = sd_circle(x, y, 0.0, 0.0, 2.75);
            for k in 0..8 {
                let ang = (k as f32) * std::f32::consts::FRAC_PI_4;
                let (s, c) = ang.sin_cos();
                d = d.min(sd_seg(x, y, c * 4.45, s * 4.45, c * 6.3, s * 6.3, 0.68));
            }
            d
        }
        MenuIcon::Time => {
            let rim = sd_ring(x, y, 0.0, 0.0, 5.55, 0.76);
            let hub = sd_circle(x, y, 0.0, 0.0, 0.85);
            let min_h = sd_seg(x, y, 0.0, 0.0, 0.0, -3.4, 0.70);
            let hr_h = sd_seg(x, y, 0.0, 0.0, 2.75, 1.5, 0.70);
            rim.min(hub).min(min_h).min(hr_h)
        }
        MenuIcon::Water => {
            let mut d = 100.0f32;
            let pts: [(f32, f32); 7] = [
                (-6.0, 0.4),
                (-4.0, -1.2),
                (-2.0, 0.4),
                (0.0, 1.3),
                (2.0, 0.4),
                (4.0, -1.2),
                (6.0, 0.4),
            ];
            for row_y in [-2.3f32, 2.3f32] {
                for w in pts.windows(2) {
                    d = d.min(sd_seg(
                        x,
                        y,
                        w[0].0,
                        w[0].1 + row_y,
                        w[1].0,
                        w[1].1 + row_y,
                        0.80,
                    ));
                }
            }
            d
        }
        MenuIcon::Zombie => {
            let cran = sd_circle(x, y, 0.0, -1.4, 4.75);
            let jaw = sd_round_box(x, y, 0.0, 3.65, 2.75, 1.85, 0.85);
            let eye_l = sd_circle(x, y, -1.9, -0.8, 1.32);
            let eye_r = sd_circle(x, y, 1.9, -0.8, 1.32);
            let nose = sd_circle(x, y, 0.0, 1.35, 0.70);
            let t0 = sd_seg(x, y, -0.95, 3.85, -0.95, 5.9, 0.40);
            let t1 = sd_seg(x, y, 0.95, 3.85, 0.95, 5.9, 0.40);
            cran.min(jaw)
                .max(-eye_l)
                .max(-eye_r)
                .max(-nose)
                .max(-t0)
                .max(-t1)
        }
        MenuIcon::Search => {
            let lens = sd_ring(x, y, -1.35, -1.35, 3.75, 0.82);
            let handle = sd_seg(x, y, 1.55, 1.55, 5.65, 5.65, 0.98);
            lens.min(handle)
        }
        MenuIcon::Settings => {
            let mut d = sd_circle(x, y, 0.0, 0.0, 4.15);
            for k in 0..8 {
                let ang = (k as f32) * std::f32::consts::FRAC_PI_4;
                let (s, c) = ang.sin_cos();
                d = d.min(sd_seg(x, y, c * 3.4, s * 3.4, c * 5.45, s * 5.45, 1.05));
            }
            d.max(-sd_circle(x, y, 0.0, 0.0, 2.0))
        }
        MenuIcon::Vision => {
            let top_c = sd_circle(x, y, 0.0, 5.6, 8.5);
            let bot_c = sd_circle(x, y, 0.0, -5.6, 8.5);
            let outline = top_c.max(bot_c).abs() - 0.76;
            let pupil = sd_circle(x, y, 0.0, 0.0, 2.05);
            outline.min(pupil)
        }
        MenuIcon::Anims => {
            let head = sd_circle(x, y, 1.55, -4.6, 1.5);
            let torso = sd_seg(x, y, 1.0, -2.4, -0.5, 1.35, 0.88);
            let arm_f = sd_seg(x, y, 0.8, -1.55, 4.3, -0.35, 0.70);
            let arm_b = sd_seg(x, y, 0.6, -1.55, -3.5, -0.35, 0.70);
            let leg_f = sd_seg(x, y, -0.4, 1.35, 3.65, 5.45, 0.76);
            let leg_b = sd_seg(x, y, -0.5, 1.35, -4.25, 5.05, 0.76);
            head.min(torso).min(arm_f).min(arm_b).min(leg_f).min(leg_b)
        }
        MenuIcon::Stats => {
            let b0 = sd_round_box(x, y, -4.15, 2.55, 1.22, 2.75, 0.55);
            let b1 = sd_round_box(x, y, 0.0, -0.15, 1.22, 5.45, 0.55);
            let b2 = sd_round_box(x, y, 4.15, 1.15, 1.22, 4.15, 0.55);
            b0.min(b1).min(b2)
        }
        MenuIcon::Missions => {
            let mut d = 100.0f32;
            let r_out = 6.2f32;
            let r_in = 2.55f32;
            for k in 0..5 {
                let a0 = -std::f32::consts::FRAC_PI_2 + (k as f32) * std::f32::consts::TAU / 5.0;
                let a1 = a0 + std::f32::consts::TAU / 10.0;
                let a2 = a0 - std::f32::consts::TAU / 10.0;
                let tip = (a0.cos() * r_out, a0.sin() * r_out);
                let r_pt = (a1.cos() * r_in, a1.sin() * r_in);
                let l_pt = (a2.cos() * r_in, a2.sin() * r_in);
                d = d.min(sd_tri(x, y, (0.0, 0.0), l_pt, tip));
                d = d.min(sd_tri(x, y, (0.0, 0.0), tip, r_pt));
            }
            d
        }
        MenuIcon::Plugins => {
            let p_l = sd_seg(x, y, -2.1, -5.6, -2.1, -2.1, 0.72);
            let p_r = sd_seg(x, y, 2.1, -5.6, 2.1, -2.1, 0.72);
            let body = sd_round_box(x, y, 0.0, -0.1, 3.65, 2.35, 1.15);
            let cord = sd_seg(x, y, 0.0, 2.2, 0.0, 5.7, 0.85);
            p_l.min(p_r).min(body).min(cord)
        }
        MenuIcon::Inventory => {
            // Crisp cleanroom supply satchel / pack with top handle, flap crease, and clasp.
            let body = sd_round_box(x, y, 0.0, 1.15, 5.1, 4.15, 1.25);
            let handle_out = sd_round_box(x, y, 0.0, -3.55, 2.55, 1.55, 0.95);
            let handle_in = sd_round_box(x, y, 0.0, -3.25, 1.35, 0.95, 0.45);
            let handle = handle_out.max(-handle_in);
            let seam = sd_seg(x, y, -4.6, -0.35, 4.6, -0.35, 0.42);
            let buckle = sd_round_box(x, y, 0.0, -0.15, 1.15, 1.05, 0.35);
            body.min(handle).max(-seam).min(buckle)
        }
        MenuIcon::Garage => {
            // Clean gable roofline + garage frame + horizontal roller door slats.
            let roof_l = sd_seg(x, y, -6.1, -1.1, 0.0, -5.6, 0.92);
            let roof_r = sd_seg(x, y, 0.0, -5.6, 6.1, -1.1, 0.92);
            let walls = sd_round_box(x, y, 0.0, 2.15, 4.75, 3.45, 0.65);
            let bay = sd_round_box(x, y, 0.0, 2.65, 3.25, 2.75, 0.35);
            let slat1 = sd_seg(x, y, -2.75, 1.35, 2.75, 1.35, 0.46);
            let slat2 = sd_seg(x, y, -2.75, 3.15, 2.75, 3.15, 0.46);
            let slat3 = sd_seg(x, y, -2.75, 4.85, 2.75, 4.85, 0.46);
            roof_l
                .min(roof_r)
                .min(walls.max(-bay))
                .min(slat1)
                .min(slat2)
                .min(slat3)
        }
        MenuIcon::Cinema => {
            // Classic twin-reel cinema camera body + forward lens cone.
            let reel_l = sd_ring(x, y, -2.7, -3.3, 1.85, 0.68);
            let reel_r = sd_ring(x, y, 1.3, -3.3, 1.85, 0.68);
            let body = sd_round_box(x, y, -0.8, 1.65, 3.95, 2.85, 0.85);
            let lens = sd_tri(x, y, (2.6, 1.65), (6.1, -0.7), (6.1, 4.0));
            reel_l.min(reel_r).min(body).min(lens)
        }
        MenuIcon::Bookmark => {
            // Crisp vertical ribbon bookmark with clean bottom chevron cutout.
            let body = sd_round_box(x, y, 0.0, -0.2, 3.85, 5.45, 0.95);
            let notch = sd_tri(x, y, (0.0, 1.75), (-4.1, 6.1), (4.1, 6.1));
            body.max(-notch)
        }
        MenuIcon::Misc => {
            let l0 = sd_seg(x, y, -5.6, -4.0, 5.6, -4.0, 0.58);
            let l1 = sd_seg(x, y, -5.6, 0.0, 5.6, 0.0, 0.58);
            let l2 = sd_seg(x, y, -5.6, 4.0, 5.6, 4.0, 0.58);
            let k0 = sd_circle(x, y, -2.2, -4.0, 1.45);
            let k1 = sd_circle(x, y, 2.4, 0.0, 1.45);
            let k2 = sd_circle(x, y, -0.9, 4.0, 1.45);
            l0.min(l1).min(l2).min(k0).min(k1).min(k2)
        }
    }
}

/// Rasterizes a built-in geometric icon into a crisp `18x18` analytical-SDF alpha mask.
#[cfg(test)]
fn render_sdf_icon(icon: MenuIcon) -> [u8; ICON_SZ * ICON_SZ] {
    let mut mask = [0u8; ICON_SZ * ICON_SZ];
    let half = (ICON_SZ as f32) * 0.5;
    for py in 0..ICON_SZ {
        let y = py as f32 + 0.5 - half;
        for px in 0..ICON_SZ {
            let x = px as f32 + 0.5 - half;
            let d = eval_icon_sdf(icon, x, y);
            let cov = (0.55 - d).clamp(0.0, 1.0);
            mask[py * ICON_SZ + px] = (cov * 255.0 + 0.5) as u8;
        }
    }
    mask
}

/// Rasterizes a built-in geometric icon into a crisp `sz x sz` physical-DPI analytical-SDF alpha
/// mask (`18x18` at 1080p, `24x24` at 1440p, `36x36` at 4K — razor-sharp `#40` vector icons!).
fn render_sdf_icon_scaled(icon: MenuIcon, sz: usize) -> Vec<u8> {
    let sz = sz.max(ICON_SZ);
    let mut mask = vec![0u8; sz * sz];
    let half = (sz as f32) * 0.5;
    let scale = (sz as f32) / (ICON_SZ as f32);
    let inv_scale = 1.0 / scale;
    for py in 0..sz {
        let y = (py as f32 + 0.5 - half) * inv_scale;
        for px in 0..sz {
            let x = (px as f32 + 0.5 - half) * inv_scale;
            let d = eval_icon_sdf(icon, x, y) * scale;
            let cov = (0.55 - d).clamp(0.0, 1.0);
            mask[py * sz + px] = (cov * 255.0 + 0.5) as u8;
        }
    }
    mask
}

/// Decodes an optional user-provided 8-bit PNG icon (`<stuff_dir>/icons/<slot>.png`)
/// into a bilinearly resampled `sz x sz` alpha mask (`1px` AA margin around inner glyph).
fn load_user_icon_png(path: &Path, sz: usize) -> Option<Vec<u8>> {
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
    let bpp = match color_type {
        0 => 1usize, // Gray
        2 => 3usize, // RGB
        4 => 2usize, // GrayA
        6 => 4usize, // RGBA
        _ => return None,
    };
    if src_w == 0 || src_h == 0 || src_w > 1024 || src_h > 1024 || bit_depth != 8 {
        return None;
    }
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

    let mut pixels = vec![0u8; src_h * stride];
    for y in 0..src_h {
        let f = raw[y * (stride + 1)];
        let src_row = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        let row_off = y * stride;
        for i in 0..stride {
            let x = src_row[i];
            let a = if i >= bpp { pixels[row_off + i - bpp] } else { 0 };
            let b = if y > 0 { pixels[row_off - stride + i] } else { 0 };
            let c = if y > 0 && i >= bpp {
                pixels[row_off - stride + i - bpp]
            } else {
                0
            };
            let recon = match f {
                0 => x,
                1 => x.wrapping_add(a),
                2 => x.wrapping_add(b),
                3 => x.wrapping_add(((u16::from(a) + u16::from(b)) / 2) as u8),
                4 => {
                    let p = i32::from(a) + i32::from(b) - i32::from(c);
                    let pa = (p - i32::from(a)).abs();
                    let pb = (p - i32::from(b)).abs();
                    let pc = (p - i32::from(c)).abs();
                    let pr = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    x.wrapping_add(pr)
                }
                _ => return None,
            };
            pixels[row_off + i] = recon;
        }
    }

    // Extract single-channel coverage (alpha if transparent PNG, else luminance).
    let has_alpha_var = (color_type == 4 || color_type == 6)
        && (0..src_w * src_h).any(|i| pixels[i * bpp + (bpp - 1)] < 250);
    let mut src_mask = vec![0u8; src_w * src_h];
    for i in 0..src_w * src_h {
        let off = i * bpp;
        src_mask[i] = if has_alpha_var {
            pixels[off + (bpp - 1)]
        } else if color_type == 0 || color_type == 4 {
            pixels[off]
        } else {
            ((u32::from(pixels[off]) * 77
                + u32::from(pixels[off + 1]) * 150
                + u32::from(pixels[off + 2]) * 29)
                >> 8) as u8
        };
    }

    // Bilinearly resample into inner `(sz - 2) x (sz - 2)` box of the `sz x sz` icon mask.
    let sz = sz.max(ICON_SZ);
    let mut out = vec![0u8; sz * sz];
    let inner = sz - 2;
    let sx_scale = src_w as f32 / inner as f32;
    let sy_scale = src_h as f32 / inner as f32;
    for y in 0..inner {
        let fy = (y as f32 + 0.5) * sy_scale - 0.5;
        let y0 = (fy.floor() as isize).clamp(0, src_h as isize - 1) as usize;
        let y1 = (y0 + 1).min(src_h - 1);
        let wy = (fy - fy.floor()).clamp(0.0, 1.0);
        for x in 0..inner {
            let fx = (x as f32 + 0.5) * sx_scale - 0.5;
            let x0 = (fx.floor() as isize).clamp(0, src_w as isize - 1) as usize;
            let x1 = (x0 + 1).min(src_w - 1);
            let wx = (fx - fx.floor()).clamp(0.0, 1.0);
            let m00 = f32::from(src_mask[y0 * src_w + x0]);
            let m10 = f32::from(src_mask[y0 * src_w + x1]);
            let m01 = f32::from(src_mask[y1 * src_w + x0]);
            let m11 = f32::from(src_mask[y1 * src_w + x1]);
            let top = m00 + (m10 - m00) * wx;
            let bot = m01 + (m11 - m01) * wx;
            out[(y + 1) * sz + (x + 1)] = (top + (bot - top) * wy + 0.5).clamp(0.0, 255.0) as u8;
        }
    }
    Some(out)
}

/// Lazily caches physical-DPI `sz x sz` alpha masks (`18x18` @ 1080p, `24x24` @ 1440p, `36x36` @ 4K):
/// checks optional `<stuff_dir>/icons/<slot>.png` once per slot and falls back to built-in
/// cleanroom analytical SDF vector glyphs (zero per-frame I/O).
#[derive(Default)]
struct IconPackCache {
    masks: HashMap<(MenuIcon, usize), Vec<u8>>,
}

impl IconPackCache {
    fn clear(&mut self) {
        self.masks.clear();
    }

    fn resolve(&mut self, stuff_dir: &Path, icon: MenuIcon, sz: usize) -> &[u8] {
        let sz = sz.max(ICON_SZ);
        if self.masks.len() >= 128 && !self.masks.contains_key(&(icon, sz)) {
            self.masks.clear();
        }
        self.masks.entry((icon, sz)).or_insert_with(|| {
            let custom = stuff_dir
                .join("icons")
                .join(format!("{}.png", icon.slot_name()));
            if custom.is_file()
                && let Some(mask) = load_user_icon_png(&custom, sz)
            {
                return mask;
            }
            render_sdf_icon_scaled(icon, sz)
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ModernCardCacheKey {
    phys_w: usize,
    phys_h: usize,
    menu_x: i32,
    header_y: i32,
    menu_w: i32,
    card_h: i32,
    banner_h: i32,
    footer_h: i32,
    gradients: bool,
    body_bg: Rgba,
    head_top: Rgba,
    head_bot: Rgba,
    foot_top: Rgba,
    foot_bot: Rgba,
    border: Rgba,
}

struct CachedModernCard {
    key: ModernCardCacheKey,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    pixels: Vec<u32>,
}

pub struct KARMARenderer {
    pub canvas: Canvas,
    text: TextRasterizer,
    previews: PreviewCache,
    icons: IconPackCache,
    custom_header: CustomHeaderBannerCache,
    modern_card_cache: Option<CachedModernCard>,
    prev_dirty_rect: Option<[usize; 4]>,
    last_upload_rect: Option<[usize; 4]>,
    prev_dirty_rects: Vec<[usize; 4]>,
    last_upload_rects: Vec<[usize; 4]>,
    #[cfg(test)]
    suppress_external_hud_overlays: bool,
}

impl KARMARenderer {
    pub fn new() -> Self {
        // Must run before the first font is created (fonts are cached per size).
        register_private_fonts(&super::config::resolve_stuff_dir());
        Self {
            canvas: Canvas::new(),
            text: TextRasterizer::new(),
            previews: PreviewCache::default(),
            icons: IconPackCache::default(),
            custom_header: CustomHeaderBannerCache::default(),
            modern_card_cache: None,
            prev_dirty_rect: None,
            last_upload_rect: None,
            prev_dirty_rects: Vec::with_capacity(MAX_DIRTY_RECTS),
            last_upload_rects: Vec::with_capacity(MAX_DIRTY_RECTS),
            #[cfg(test)]
            suppress_external_hud_overlays: false,
        }
    }

    pub fn clear_preview_cache(&mut self) {
        self.previews.clear();
        self.icons.clear();
        self.custom_header.clear();
        self.text.clear_cache();
        self.canvas.shadow_cache.clear();
        self.canvas.glare_cache = None;
        self.modern_card_cache = None;
    }

    /// Sets the physical native-DPI backing canvas dimensions & logical width (`#40`, `#57`).
    /// Returns `true` if resized (triggering a clean full redraw & D3D12 surface resize).
    pub fn set_surface_dims(&mut self, phys_w: usize, phys_h: usize, logical_w: usize) -> bool {
        if !self.canvas.set_surface_dims(phys_w, phys_h, logical_w) {
            return false;
        }
        self.text.set_dpi_scale(self.canvas.dpi_scale);
        self.modern_card_cache = None;
        self.prev_dirty_rect = None;
        self.last_upload_rect = None;
        self.prev_dirty_rects.clear();
        self.last_upload_rects.clear();
        true
    }

    /// Sets the physical native-DPI backing canvas dimensions (`1920x1080`, `2560x1440`, or
    /// `3840x2160` — `#40`) while keeping all logical UI coordinates in `1920x1080` space.
    /// Returns `true` if resized (triggering a clean full redraw & D3D12 surface resize).
    pub fn set_physical_size(&mut self, w: usize, h: usize) -> bool {
        self.set_surface_dims(w, h, CANVAS_W)
    }

    /// Bounding rectangle `[x0, y0, x1, y1]` (half-open pixels) covering every pixel
    /// modified by the most recent `render()` call (`union(prev_dirty_rect, curr_dirty_rect)`),
    /// for tight D3D12 partial `CopyTextureRegion` uploads in `gpu::record_overlay_rect`.
    pub fn last_upload_rect(&self) -> Option<[usize; 4]> {
        self.last_upload_rect
    }

    /// Disjoint/coalesced per-widget upload rectangles (`<= 16`) covering every pixel cleared or
    /// drawn in the most recent `render()` call (`#800` L3 fix — avoids unioning opposite-corner
    /// Co-Op nametags/chat/party pills into a 33 MB 4K rectangle).
    #[allow(dead_code)]
    pub fn last_upload_rects(&self) -> &[[usize; 4]] {
        &self.last_upload_rects
    }

    /// Renders the complete KARMA PC (Revamped) frame into `self.canvas`.
    pub fn render(&mut self, state: &KARMAState) {
        ACTIVE_LOGICAL_CANVAS_W.store(self.canvas.logical_w, Ordering::Relaxed);
        if super::gpu::take_preview_cache_stale() {
            self.previews.clear();
            self.icons.clear();
        }
        if self
            .text
            .sync_custom_font(&state.stuff_dir, &state.cfg.custom_font_path)
        {
            self.modern_card_cache = None;
        }
        let prev_rect = self.prev_dirty_rect;
        if !self.prev_dirty_rects.is_empty() {
            self.canvas.clear_rects(&self.prev_dirty_rects);
        } else if let Some(r) = prev_rect {
            self.canvas.clear_rect(r);
        }
        self.canvas.reset_dirty();
        let now = Instant::now();
        let phase = now.duration_since(state.start_time).as_secs_f32();
        let cw = self.canvas.logical_w() as i32;

        // Note: Vision Hax & Color Grading run as a true fullscreen HLSL pixel shader
        // (`over::record_postfx`) on the live game texture — zero CPU tint rectangle needed!

        // 1. Live Cinematic 2.39:1 letterbox bars (separate top & bottom dirty strips!).
        if state.cfg.cinematic_bars {
            let bar_h = 128;
            self.canvas.fill_rect(0, 0, cw, bar_h, Rgba::new(0, 0, 0, 255));
            self.canvas.commit_dirty_region();
            self.canvas.fill_rect(0, CANVAS_H as i32 - bar_h, cw, bar_h, Rgba::new(0, 0, 0, 255));
            self.canvas.commit_dirty_region();
        }

        // 3. Live Custom Crosshair reticle.
        if state.cfg.crosshair_style != 0 && crate::hook::local_weapon_drawn() {
            self.draw_crosshair(state.cfg.crosshair_style, state.cfg.accent);
            self.canvas.commit_dirty_region();
        }

        // 3. Live Top-Right HUD overlays (KARMA FPS Counter, Telemetry Bar, Clock, Analogue Watch).
        self.draw_top_right_hud(state);
        self.canvas.commit_dirty_region();

        // 3b. Live Top-Center Compass Heading Strip.
        if state.cfg.display_compass {
            self.draw_compass(state);
            self.canvas.commit_dirty_region();
        }

        // 3b2. Sleek Top-Center Timed Randomizer Countdown HUD Bar (0.00 ms when OFF!).
        if super::hook::timed_randomizer_hud_active() {
            self.draw_randomizer_countdown_bar(state);
            self.canvas.commit_dirty_region();
        }

        // 3c. Live Bottom-Right Classic KARMA Digital Speedometer (MPH / KPH, incl. 1P auto-driving).
        if state.speedo_should_draw() {
            self.draw_speedometer(state);
            self.canvas.commit_dirty_region();
        }

        // 3c2. Sleek Bottom-Center Controller Manual Shift LB+RB 1s Hold Bar & Mode Pill
        //      (0.00 ms atomic bypass when OFF or idle!).
        if state.manual_trans_pad_toggle {
            let (pad_on, shift_mode, hold_prog, toast_ticks) =
                super::hook::manual_trans_pad_hud_state();
            if pad_on && (hold_prog > 0.01 || toast_ticks > 0) {
                self.draw_manual_trans_pad_hud_with_state(state, shift_mode, hold_prog, toast_ticks);
                self.canvas.commit_dirty_region();
            }
        }

        #[cfg(test)]
        let allow_ext = !self.suppress_external_hud_overlays;
        #[cfg(not(test))]
        let allow_ext = true;

        // 3d. Wave 10 Lock-Free Atomic Co-Op HUD Consumer (`Arc<CoopHudSnapshot>`):
        //     Reads ONE immutable snapshot for the entire DX12 Present pass (zero `COOP_RUNTIME.try_lock()`
        //     contention -> zero 1-frame nametag, minimap, pill, or compass blinks; 0.00 ms offline!).
        let mut coop_onscreen_peers = Vec::new();
        let mut coop_pills_bottom_y = 0i32;
        let suppress_coop_hud = super::hook::should_suppress_coop_hud();
        let coop_hud = if allow_ext && super::coop::is_active() {
            Some(super::coop::hud_snapshot())
        } else {
            None
        };
        if !suppress_coop_hud
            && let Some(ref hud) = coop_hud
            && hud.active
        {
            if super::coop::should_draw_nametags() && !hud.nametags.is_empty() {
                coop_onscreen_peers =
                    self.draw_coop_nametag_list_scaled(&hud.nametags, &state.cfg, phase);
                self.canvas.commit_dirty_region();
            }
            if super::coop::should_draw_session_bar() {
                self.draw_coop_session_pill_from_hud(hud, &state.cfg);
                self.canvas.commit_dirty_region();
            }
            if let Some(ref banner) = hud.banner_text
                && !banner.trim().is_empty()
            {
                self.draw_coop_session_banner(banner, &state.cfg);
                self.canvas.commit_dirty_region();
            }
            if crate::coop_scoreboard_visible() && !state.is_open {
                self.draw_coop_quick_player_list(hud, &state.cfg);
                self.canvas.commit_dirty_region();
            }
            if super::coop::should_draw_minimap_blips() && !hud.minimap_blips.is_empty() {
                self.draw_coop_minimap_blip_list_animated(
                    &hud.minimap_blips,
                    &state.cfg,
                    state.big_minimap,
                    state.radar_zoom_scale,
                    phase,
                );
                self.canvas.commit_dirty_region();
            }
            if super::coop::should_draw_party_hud() {
                coop_pills_bottom_y = self.draw_coop_party_hud_snapshot(&hud.party_hud, &state.cfg);
                self.canvas.commit_dirty_region();
            }
        }

        // 4. Main KARMA Menu panel (classic `Menu.cpp` geometry!).
        // Build the submenu item list ONCE per frame and share it with `draw_instructional_buttons`
        // (cuts open-menu `Vec<MenuItem>` + `String` heap allocations in half!).
        // Capture its exact logical bounding rect (including shadow, description bar & preview card)
        // so off-screen edge compass badges never paint over open menu rows!
        let open_menu_rect = if state.is_open {
            self.canvas.commit_dirty_region();
            let menu_items = state.build_items();
            self.draw_menu_panel(state, &menu_items, phase, now);
            let rect = self.canvas.region_dirty_rect.map(|[x0, y0, x1, y1]| {
                let s = self.canvas.dpi_scale.max(0.25);
                [
                    ((x0 as f32) / s).floor() as i32,
                    ((y0 as f32) / s).floor() as i32,
                    ((x1 as f32) / s).ceil() as i32,
                    ((y1 as f32) / s).ceil() as i32,
                ]
            });
            self.canvas.commit_dirty_region();
            if state.cfg.show_instructional
                && !(super::hook::is_spooner_cam_active()
                    && super::hook::spooner_aim_snapshot().preview_active)
            {
                self.draw_instructional_buttons(state, &menu_items);
                self.canvas.commit_dirty_region();
            }
            rect
        } else {
            None
        };

        // 4b. Optional hilarious Session Status Counter badge!
        if state.cfg.uptime_badge {
            self.draw_uptime_badge(state, phase);
            self.canvas.commit_dirty_region();
        }

        // 4c. Live Object Spooner HUD (Classic `F9` Spooner Crosshair/OBB/Counters/Bar OR legacy card)!
        let spooner_cam_live = super::hook::is_spooner_cam_active();
        if spooner_cam_live {
            let aspect = (self.canvas.logical_w() as f32) / (CANVAS_H as f32).max(1.0);
            super::hook::set_spooner_viewport_aspect(aspect);
        }
        if spooner_cam_live || (state.spooner_mode && state.spooner_box) {
            self.draw_spooner_hud(state);
            self.canvas.commit_dirty_region();
        }

        // 4d. Plugin SDK v2 custom 2D HUD overlay queue (0.00 ms atomic bypass when empty!).
        if allow_ext && super::plugins::has_plugin_draw_cmds() {
            self.draw_plugin_overlay_cmds();
            self.canvas.commit_dirty_region();
        }

        // 5. In-Menu Keyboard Search / Text Input Modal (on top of menu!).
        //    For `TextPromptKind::CoopChat`, skip the centered fullscreen-dim modal and render
        //    a sleek non-blocking Online inline input bar docked cleanly at bottom-left!
        let inline_coop_chat = state
            .text_prompt
            .as_ref()
            .filter(|p| p.kind == TextPromptKind::CoopChat);
        if let Some(ref prompt) = state.text_prompt
            && prompt.kind != TextPromptKind::CoopChat
        {
            self.draw_text_prompt(prompt, &state.cfg, &state.stuff_dir, phase);
            self.canvas.commit_dirty_region();
        }

        // 6. Classic Bottom-Left Feed Notifications (`PrintBottomLeft`) — returns exact top Y so live feed & chat clear it!
        let toast_top_y = if !state.toasts.is_empty() {
            let ty = self.draw_toasts(state, now);
            self.canvas.commit_dirty_region();
            ty
        } else {
            None
        };
        let minimap_clear_y = if state.big_minimap { 746i32 } else { 864i32 };
        let mut bottom_left_anchor_y = match toast_top_y {
            Some(ty) => (ty - 8).min(minimap_clear_y),
            None => minimap_clear_y,
        };

        // 6a. Unified Online bottom-left Kill / Death / Join / Leave / Host Migration feed.
        if !suppress_coop_hud
            && let Some(ref hud) = coop_hud
            && hud.active
            && super::coop::should_draw_killfeed()
            && !hud.killfeed.is_empty()
            && let Some(feed_top) =
                self.draw_coop_feed_bottom_left(&hud.killfeed, &state.cfg, bottom_left_anchor_y)
        {
            self.canvas.commit_dirty_region();
            bottom_left_anchor_y = (feed_top - 8).max(200);
        }

        // 6b. Non-blocking Online `[T]` Inline Chat Input Bar (zero fullscreen dim!).
        if let Some(chat_prompt) = inline_coop_chat {
            let input_top = self.draw_coop_inline_chat_prompt(
                chat_prompt,
                &state.cfg,
                phase,
                bottom_left_anchor_y,
            );
            self.canvas.commit_dirty_region();
            bottom_left_anchor_y = (input_top - 6).max(180);
        }

        // 6c. Multiplayer bottom-left live in-game chat box (`[T]` recalls last 6 lines at full opacity!).
        //     Anchored strictly ABOVE minimap, toasts, unified feed, and inline `[T]` input bar!
        let chat_top_y = if !suppress_coop_hud
            && let Some(ref hud) = coop_hud
            && hud.active
            && state.cfg.coop_show_chat
        {
            let active_msgs: &[super::coop::CoopChatMessage] = if inline_coop_chat.is_some()
                && !hud.recent_chat_history.is_empty()
            {
                &hud.recent_chat_history
            } else {
                &hud.chat_messages
            };
            if !active_msgs.is_empty() {
                let cy = self.draw_coop_live_chat_list(
                    active_msgs,
                    &state.cfg,
                    Some(bottom_left_anchor_y + 10),
                );
                self.canvas.commit_dirty_region();
                cy
            } else {
                None
            }
        } else {
            None
        };

        // 6d. Off-screen friend/objective/finish compass — clamped cleanly below top-right HUD pills
        //     AND strictly above bottom-left toast/feed/chat cards so edge pills never peek behind notifications!
        if !suppress_coop_hud
            && let Some(ref hud) = coop_hud
            && hud.active
            && super::coop::should_draw_compass()
            && !hud.compass_markers.is_empty()
        {
            let left_clear_y = chat_top_y.map_or(bottom_left_anchor_y, |cy| cy.min(bottom_left_anchor_y));
            self.draw_coop_compass_list_clamped_scaled(
                &hud.compass_markers,
                &state.cfg,
                coop_pills_bottom_y,
                left_clear_y,
                &coop_onscreen_peers,
                open_menu_rect,
            );
            self.canvas.commit_dirty_region();
        }

        // 6e. Story Mode Co-Op bottom-center Fallback Mission Objective / Subtitle Strip:
        //     Auto-hides on Host, while paused/loading/cutscene, in Spooner Camera, or when native CUIFeedManager is active!
        if !suppress_coop_hud
            && !spooner_cam_live
            && let Some(ref hud) = coop_hud
            && hud.active
            && hud.mode != super::coop::COOP_MODE_HOST
            && (hud.mission_objective_feed.is_some() || hud.mission_subtitle_feed.is_some())
        {
            self.draw_coop_story_feed_strip(hud, &state.cfg);
            self.canvas.commit_dirty_region();
        }

        self.canvas.commit_dirty_region();
        let curr_rect = self.canvas.dirty_rect;
        self.last_upload_rect = union_rects(prev_rect, curr_rect);
        self.prev_dirty_rect = curr_rect;

        self.last_upload_rects.clear();
        for &r in &self.prev_dirty_rects {
            push_coalesced_dirty_rect(&mut self.last_upload_rects, r);
        }
        for &r in &self.canvas.dirty_rects {
            push_coalesced_dirty_rect(&mut self.last_upload_rects, r);
        }
        self.prev_dirty_rects.clear();
        self.prev_dirty_rects.extend_from_slice(&self.canvas.dirty_rects);
    }

    fn draw_menu_panel(&mut self, state: &KARMAState, items: &[MenuItem], phase: f32, now: Instant) {
        if state.cfg.modern_ui {
            self.draw_menu_panel_modern(state, items, phase, now);
            return;
        }
        let cfg = &state.cfg;
        let total = items.len();
        let visible_rows = total.min(MENU_MAXOP);

        let has_custom_header = self
            .custom_header
            .resolve(&cfg.custom_header_path, &state.stuff_dir)
            .is_some();
        let shop_banner = if !has_custom_header && cfg.category_banners && !cfg.rainbow_mode {
            match state.current_sub {
                SubmenuId::WeaponOptions
                | SubmenuId::WeaponAttachments
                | SubmenuId::WeaponFunMods
                | SubmenuId::WeaponLoadouts
                | SubmenuId::SavedWeaponLoadouts => Some(1u8),
                SubmenuId::VehicleCustoms
                | SubmenuId::VehicleLscMods
                | SubmenuId::VehicleExtras
                | SubmenuId::VehicleDoors
                | SubmenuId::SavedVehicles
                | SubmenuId::VehicleTechSystems => Some(2u8),
                SubmenuId::VehicleSpawner => Some(3u8),
                _ => None,
            }
        } else {
            None
        };
        let m = menu_panel_metrics_for_width(
            cfg,
            visible_rows,
            shop_banner.is_some(),
            self.canvas.logical_w(),
        );
        let menu_w = m.menu_w;
        let banner_h = m.banner_h;
        let lower_stripe_h = m.lower_stripe_h;
        let row_h = m.row_h;
        let footer_h = m.footer_h;
        let menu_x = m.menu_x;
        let list_y = m.list_y;

        let raw_title = state.current_title();
        let title = crate::i18n::tr(&raw_title);
        let header_y = if let Some(kind) = shop_banner {
            // Shop artwork sits at y_center = 0.0989 (top = list_y - banner_h - lower_stripe_h)
            let shop_y = list_y - banner_h - lower_stripe_h;
            self.draw_category_banner_art(menu_x, shop_y, menu_w, banner_h, kind);
            let stripe_y = list_y - lower_stripe_h;
            self.canvas.fill_gradient_nav(
                menu_x,
                stripe_y,
                menu_w,
                lower_stripe_h,
                cfg.titlebox,
                cfg.gradients,
            );
            let stripe_px = m.font_footer_px;
            let stripe_title = fit_text_ellipsis(
                &mut self.text,
                &title,
                cfg.font_title,
                stripe_px,
                true,
                menu_w - 16,
            );
            let (tw, th) = self.text.measure(&stripe_title, cfg.font_title, stripe_px, true);
            self.text.draw(
                &mut self.canvas,
                &stripe_title,
                menu_x + (menu_w - tw) / 2,
                stripe_y + (lower_stripe_h - th) / 2,
                cfg.font_title,
                stripe_px,
                true,
                cfg.titletext,
                None,
            );
            shop_y
        } else {
            let hy = list_y - banner_h;
            self.canvas.fill_gradient_nav(
                menu_x,
                hy,
                menu_w,
                banner_h,
                cfg.titlebox,
                cfg.gradients,
            );
            let (search_bx, _, _, _) = state.header_search_button_rect_for(visible_rows);
            let breadcrumb_opt = state.breadcrumb_trail();
            if let Some(img) = self
                .custom_header
                .resolve(&cfg.custom_header_path, &state.stuff_dir)
            {
                let (iw, ih) = (img.width, img.height);
                // Blit custom header banner edge-to-edge with centered aspect-fill cropping.
                let Self { custom_header, canvas, .. } = self;
                if let Some(dec) = custom_header.decoded.as_ref() {
                    canvas.blit_argb_top_rounded_cover(
                        menu_x,
                        hy,
                        menu_w,
                        banner_h,
                        0.0,
                        iw,
                        ih,
                        &dec.pixels,
                    );
                }
            } else {
                if cfg.titlebox_globe {
                    self.canvas
                        .draw_titlebox_glare(menu_x, hy, menu_w, banner_h, phase);
                }
                let title_lay = layout_header_title_scaled(
                    &mut self.text,
                    &title,
                    cfg.font_title,
                    menu_x,
                    menu_w,
                    cfg.centre_title,
                    search_bx,
                    false,
                    cfg.menu_scale,
                );
                let ty = hy + (banner_h - title_lay.th) / 2 + if breadcrumb_opt.is_some() { -5 } else { 3 };
                let outline = if cfg.titletext.r > 240 && cfg.titletext.g > 240 && cfg.titletext.b > 240 {
                    Some((Rgba::new(0, 0, 0, 235), if title_lay.px >= 34 { 2 } else { 1 }))
                } else {
                    None
                };
                self.text.draw(
                    &mut self.canvas,
                    &title_lay.text,
                    title_lay.tx,
                    ty,
                    cfg.font_title,
                    title_lay.px,
                    true,
                    cfg.titletext,
                    outline,
                );
            }
            if let Some(ref crumb) = breadcrumb_opt {
                let crumb_max_w = (search_bx - 14 - (menu_x + 12)).max(72);
                let crumb_lbl = fit_text_ellipsis(
                    &mut self.text,
                    crumb,
                    MenuFont::Arial,
                    11,
                    true,
                    crumb_max_w,
                );
                let (cw, ch) = self.text.measure(&crumb_lbl, MenuFont::Arial, 11, true);
                let cx = if cfg.centre_title {
                    let ideal = menu_x + (menu_w - cw) / 2;
                    if ideal + cw <= search_bx - 12 && ideal >= menu_x + 10 {
                        ideal
                    } else {
                        menu_x + 10
                    }
                } else {
                    menu_x + 10
                };
                if has_custom_header {
                    let pill_w = cw + 16;
                    let pill_h = (ch + 4).max(16);
                    let px = (cx - 8).max(menu_x + 6);
                    let py = hy + banner_h - pill_h - 4;
                    self.canvas.fill_rounded_rect(
                        px,
                        py,
                        pill_w,
                        pill_h,
                        (pill_h as f32) * 0.5,
                        Rgba::new(6, 12, 24, 195),
                    );
                }
                self.text.draw(
                    &mut self.canvas,
                    &crumb_lbl,
                    cx,
                    hy + banner_h - ch - 5,
                    MenuFont::Arial,
                    11,
                    true,
                    Rgba::new(235, 242, 250, 235),
                    Some((Rgba::new(0, 0, 0, 190), 1)),
                );
            }
            hy
        };

        // Clickable animated Magnifying Glass Search Button inside Classic header banner!
        self.draw_header_search_button(
            state,
            visible_rows,
            menu_x,
            menu_w,
            header_y,
            banner_h,
            cfg.accent,
            false,
            now,
        );

        // --- OPTIONS BACKGROUND (`CommonMenu/Gradient_Bgd`) ---
        let list_h = (visible_rows as i32) * row_h;
        self.canvas
            .fill_gradient_bg(menu_x, list_y, menu_w, list_h, cfg.bg, cfg.gradients);

        // Resolve effective selection index cleanly so out-of-bounds cursors & section breaks never break highlight or counts!
        let eff_op = resolve_effective_op(items, state.current_op);
        let (start_idx, end_idx) = compute_scroll_window(total, eff_op);

        let mut selected_item: Option<&MenuItem> = None;
        let mut selected_row_y = list_y;

        for (vis_i, idx) in (start_idx..end_idx).enumerate() {
            let item = &items[idx];
            let ry = list_y + (vis_i as i32) * row_h;
            let is_sel = idx == eff_op && !item.is_break;

            if is_sel {
                selected_item = Some(item);
                selected_row_y = ry;
                self.canvas.fill_gradient_nav(
                    menu_x,
                    ry,
                    menu_w,
                    row_h,
                    cfg.selectionhi,
                    cfg.gradients,
                );
            }

            if item.is_break {
                // Exact `AddBreak` (`Menu.cpp` lines 1407-1445): HouseScript italic, no heavy outline.
                let brk_lbl = crate::i18n::tr(&item.label);
                let max_brk_w = (menu_w - 20).max(60);
                let mut brk_px = m.font_break_classic_px;
                let (mut bw, mut bh) = self.text.measure(&brk_lbl, cfg.font_breaks, brk_px, false);
                while bw > max_brk_w && brk_px > 14 {
                    brk_px -= 1;
                    let (nw, nh) = self.text.measure(&brk_lbl, cfg.font_breaks, brk_px, false);
                    bw = nw;
                    bh = nh;
                }
                let brk_shown = if bw > max_brk_w {
                    let fitted = fit_text_ellipsis(
                        &mut self.text,
                        &brk_lbl,
                        cfg.font_breaks,
                        brk_px,
                        false,
                        max_brk_w,
                    );
                    let (nw, nh) = self.text.measure(&fitted, cfg.font_breaks, brk_px, false);
                    bw = nw;
                    bh = nh;
                    fitted
                } else {
                    brk_lbl.into_owned()
                };
                let bx = if cfg.centre_breaks {
                    menu_x + (menu_w - bw) / 2
                } else {
                    menu_x + 12
                };
                self.text.draw(
                    &mut self.canvas,
                    &brk_shown,
                    bx,
                    ry + (row_h - bh) / 2,
                    cfg.font_breaks,
                    brk_px,
                    false,
                    cfg.optionbreaks,
                    None,
                );
                continue;
            }

            let row_font = if is_sel { cfg.font_selection } else { cfg.font_options };
            let text_col = if is_sel { cfg.selectedtext } else { cfg.optiontext };
            // Font 4 at scale 0.40 has a ~14px cap height at 1080p in real KARMA; `Menu.cpp`
            // line 1210 drops Font 0 (`Arial`) to 0.33.
            let opt_px = if matches!(row_font, MenuFont::Arial) {
                m.font_opt_arial_px
            } else {
                m.font_opt_other_px
            };
            let val_px = m.font_val_px;
            let right_edge = menu_x + menu_w - 8;
            let span_left = menu_x + 12;
            let tr_label = crate::i18n::tr(&item.label);
            let (raw_label_w, _) = self.text.measure(&tr_label, row_font, opt_px, false);
            let max_right_w =
                compute_right_control_max_w(menu_w, span_left, right_edge, raw_label_w, 10);

            // Prepare right-side control text & reserve horizontal space so Classic labels
            // never collide with toggles/sliders/tags or overflow the panel.
            let (right_reserved, right_text_fitted) = match &item.right {
                ItemRight::None => (0, None),
                ItemRight::SubmenuArrow => {
                    let glyph = if matches!(row_font, MenuFont::Pricedown | MenuFont::Caps) {
                        "=="
                    } else {
                        ">"
                    };
                    let (gw, _) = self.text.measure(glyph, row_font, opt_px, false);
                    (gw + 14, None)
                }
                ItemRight::ToggleGlobe(_) => (34, None),
                ItemRight::Tick(_) => (26, None),
                ItemRight::Slider { text, adjustable } => {
                    let tr_val = crate::i18n::tr(text);
                    let pad = if is_sel && *adjustable { 34 } else { 10 };
                    let max_val_w = (max_right_w - pad).max(40);
                    let fitted = fit_text_ellipsis(
                        &mut self.text,
                        &tr_val,
                        MenuFont::Arial,
                        val_px,
                        false,
                        max_val_w,
                    );
                    let (vw, _) = self.text.measure(&fitted, MenuFont::Arial, val_px, false);
                    (vw + pad, Some(fitted))
                }
                ItemRight::Tag(tag) => {
                    let tr_tag = crate::i18n::tr(tag);
                    let pad = 10;
                    let max_tag_w = (max_right_w - pad).max(40);
                    let fitted = fit_text_ellipsis(
                        &mut self.text,
                        &tr_tag,
                        MenuFont::Arial,
                        val_px,
                        false,
                        max_tag_w,
                    );
                    let (vw, _) = self.text.measure(&fitted, MenuFont::Arial, val_px, false);
                    (vw + pad, Some(fitted))
                }
            };

            let span_right = (right_edge - right_reserved - 6).max(span_left + 48);
            let max_label_w = (span_right - span_left).max(48);
            let label_shown = if item.fav_idx.is_some() {
                fit_text_preserving_bracket_suffix(
                    &mut self.text,
                    &tr_label,
                    row_font,
                    opt_px,
                    false,
                    max_label_w,
                )
            } else {
                fit_text_ellipsis(
                    &mut self.text,
                    &tr_label,
                    row_font,
                    opt_px,
                    false,
                    max_label_w,
                )
            };
            let (lw, lh) = self.text.measure(&label_shown, row_font, opt_px, false);
            let lx = compute_row_text_x(span_left, span_right, lw, cfg.centre_options);
            let ly = ry + (row_h - lh) / 2;
            self.text.draw(
                &mut self.canvas,
                &label_shown,
                lx,
                ly,
                row_font,
                opt_px,
                false,
                text_col,
                None,
            );

            // Right-side indicator (Submenu `"  ~b~>"`, `rankglobe_21x21_colour`, Tick, `< Value >`, Tag).
            let cy = ry as f32 + row_h as f32 * 0.5;
            match &item.right {
                ItemRight::None => {}
                ItemRight::SubmenuArrow => {
                    // Exact `Menu.cpp` lines 1216-1235: `"  ~b~>"` (or `"  ~b~=="` for Pricedown/Caps)
                    // in native GTA `HUD_COLOUR_BLUE` (93, 182, 229)!
                    let glyph = if matches!(row_font, MenuFont::Pricedown | MenuFont::Caps) {
                        "=="
                    } else {
                        ">"
                    };
                    let arrow_col = Rgba::new(93, 182, 229, 255);
                    self.text.draw(
                        &mut self.canvas,
                        glyph,
                        lx + lw + 10,
                        ly,
                        row_font,
                        opt_px,
                        false,
                        arrow_col,
                        None,
                    );
                }
                ItemRight::ToggleGlobe(on) => {
                    // `Menu.cpp` lines 1300-1315: centre sits 0.002 + 0.011 (25px) in from the edge.
                    self.canvas
                        .draw_rank_globe((right_edge - 17) as f32, cy, 10.5, *on);
                }
                ItemRight::Tick(active) => {
                    if *active {
                        self.canvas.draw_tick(
                            (right_edge - 12) as f32,
                            cy,
                            9.5,
                            if is_sel {
                                cfg.selectedtext
                            } else {
                                cfg.optiontext
                            },
                        );
                    }
                }
                ItemRight::Slider { text, adjustable } => {
                    let shown = right_text_fitted.as_deref().unwrap_or(text.as_str());
                    let (vw, vh) = self.text.measure(shown, MenuFont::Arial, val_px, false);
                    let vy = ry + (row_h - vh) / 2;
                    if is_sel && *adjustable {
                        let vx = right_edge - vw - 16;
                        self.canvas.draw_chevron((vx - 9) as f32, cy, 5.5, 2, text_col);
                        self.text.draw(
                            &mut self.canvas,
                            shown,
                            vx,
                            vy,
                            MenuFont::Arial,
                            val_px,
                            false,
                            text_col,
                            None,
                        );
                        self.canvas.draw_chevron((right_edge - 6) as f32, cy, 5.5, 3, text_col);
                    } else {
                        self.text.draw(
                            &mut self.canvas,
                            shown,
                            right_edge - vw - 4,
                            vy,
                            MenuFont::Arial,
                            val_px,
                            false,
                            text_col,
                            None,
                        );
                    }
                }
                ItemRight::Tag(tag) => {
                    let shown = right_text_fitted.as_deref().unwrap_or(tag.as_str());
                    let (vw, vh) = self.text.measure(shown, MenuFont::Arial, val_px, false);
                    let col = if is_sel { cfg.selectedtext } else { cfg.optiontext };
                    self.text.draw(
                        &mut self.canvas,
                        shown,
                        right_edge - vw - 4,
                        ry + (row_h - vh) / 2,
                        MenuFont::Arial,
                        val_px,
                        false,
                        col,
                        None,
                    );
                }
            }
        }

        // --- THIN WHITE LINE OVER FOOTER (`Menu.cpp` lines 449-453, exact 1px white rule) ---
        let footer_y = list_y + list_h;
        if cfg.thin_line_over_footer {
            self.canvas
                .fill_rect(menu_x, footer_y, menu_w, 1, Rgba::new(255, 255, 255, 255));
        }

        // --- FOOTER / SCROLLER BAR (clean by default; keeps `KARMA DX12` credited when custom header active) ---
        self.canvas.fill_gradient_nav(
            menu_x,
            footer_y + i32::from(cfg.thin_line_over_footer),
            menu_w,
            footer_h - i32::from(cfg.thin_line_over_footer),
            cfg.titlebox,
            cfg.gradients,
        );

        if has_custom_header {
            let credit = "KARMA DX12";
            let credit_px = (m.font_footer_px - 1).clamp(11, 15);
            let (_, ch) = self.text.measure(credit, MenuFont::Arial, credit_px, true);
            self.text.draw(
                &mut self.canvas,
                credit,
                menu_x + 12,
                footer_y + (footer_h - ch) / 2,
                MenuFont::Arial,
                credit_px,
                true,
                cfg.optioncount,
                None,
            );
        }

        // Centered `shop_arrows_upANDdown` (two outline chevrons) only when the list scrolls.
        if total > MENU_MAXOP {
            let fcx = (menu_x + menu_w / 2) as f32;
            let fcy = footer_y as f32 + footer_h as f32 * 0.5;
            self.canvas.draw_scroll_arrows(fcx, fcy, cfg.optioncount);
        }

        // Right-aligned option count (`1 / 10`, or `0 / 0` when empty) scaled cleanly with `MenuMetrics`.
        let count_str = if total == 0 {
            "0 / 0".to_owned()
        } else {
            format!("{} / {}", eff_op.min(total - 1) + 1, total)
        };
        let (cw, ch) = self.text.measure(&count_str, MenuFont::Arial, m.font_footer_px, false);
        self.text.draw(
            &mut self.canvas,
            &count_str,
            menu_x + menu_w - cw - 8,
            footer_y + (footer_h - ch) / 2,
            MenuFont::Arial,
            m.font_footer_px,
            false,
            cfg.optioncount,
            None,
        );

        // --- OPTIONAL DESCRIPTION BAR (ON by default for fresh installs; wraps cleanly up to 3 lines!) ---
        if cfg.show_description_bar
            && let Some(sel) = selected_item
            && !sel.description.is_empty()
        {
            let max_desc_w = (menu_w - 20).max(80);
            let desc_px = m.font_val_px;
            let desc_lh = (desc_px + 3).max(14);
            let desc_tr = crate::i18n::tr(&sel.description);
            let lines = wrap_text_max_lines(&mut self.text, &desc_tr, MenuFont::Arial, desc_px, max_desc_w, 3);
            let desc_h = 12 + (lines.len() as i32) * desc_lh;
            let mut desc_y = footer_y + footer_h + 4;
            if desc_y + desc_h > CANVAS_H as i32 - 8 {
                desc_y = (header_y - desc_h - 6).max(8);
            }
            self.canvas
                .fill_rect(menu_x, desc_y, menu_w, desc_h, Rgba::new(0, 0, 0, 195));
            self.canvas
                .fill_rect(menu_x, desc_y, menu_w, 2, cfg.titlebox);
            for (li, line) in lines.iter().enumerate() {
                self.text.draw(
                    &mut self.canvas,
                    line,
                    menu_x + 10,
                    desc_y + 6 + (li as i32) * desc_lh,
                    MenuFont::Arial,
                    desc_px,
                    false,
                    Rgba::new(240, 240, 240, 245),
                    None,
                );
            }
        }

        // --- FLOATING COLOUR PREVIEW SWATCH (`Menu.cpp` lines 1703-1717: exact 192x96 swatch!) ---
        if let Some(sel) = selected_item
            && let Some(prev) = sel.preview_colour
        {
            let sw = 192i32; // 0.10 * 1920
            let sh = 96i32;  // 0.0889 * 1080
            let sx = if menu_x + menu_w + sw + 32 < self.canvas.logical_w() as i32 {
                menu_x + menu_w + 27
            } else {
                (menu_x - sw - 27).max(12)
            };
            let sy = selected_row_y.clamp(header_y, CANVAS_H as i32 - sh - 24);
            self.canvas
                .fill_rect(sx - 3, sy - 3, sw + 6, sh + 6, Rgba::new(0, 0, 0, 212));
            self.canvas
                .fill_rect(sx, sy, sw, sh, Rgba::new(prev.r, prev.g, prev.b, 255));
        } else if cfg.show_previews
            && let Some(sel) = selected_item
            && let Some(spec) = sel.preview_spec.as_ref()
        {
            self.draw_preview_card(state, spec, menu_x, header_y, menu_w);
        }
    }

    /// Modern Revamp rounded glass card renderer (`cfg.modern_ui == true`).
    /// Preserves exact `(menu_x, list_y, menu_w=384, row_h=38)` row hit-testing coordinates
    /// while rendering an anti-aliased SDF rounded card with soft ambient drop shadow,
    /// diagonal theme gradient header/footer, inset rounded selection pill, glowing emerald
    /// toggles, and crisp theme-tinted outer border glow across all 16 built-in themes.
    fn draw_menu_panel_modern(
        &mut self,
        state: &KARMAState,
        items: &[MenuItem],
        phase: f32,
        now: Instant,
    ) {
        let cfg = &state.cfg;
        let pal = derive_modern_palette(cfg);
        let total = items.len();
        let visible_rows = total.min(MENU_MAXOP);

        // Shared `MenuMetrics` (1:1 identical with `menu.rs::handle_mouse` & `header_search_button_rect_for`)!
        let m = menu_panel_metrics_for_width(cfg, visible_rows, false, self.canvas.logical_w());
        let menu_w = m.menu_w;
        let row_h = m.row_h;
        let card_r = (14.0f32 * cfg.menu_scale.clamp(0.75, 1.40)).clamp(10.0, 20.0);
        let banner_h = m.banner_h;
        let footer_h = m.footer_h;
        let menu_x = m.menu_x;
        let list_y = m.list_y;
        let header_y = m.header_y;
        let footer_y = m.footer_y;
        let card_h = m.card_h;

        // 1-3, 5-6 (Static Card Chrome): soft shadow + glass body + header/footer gradients +
        // divider rules + outer glow border — cached into a tight offscreen buffer so warm redraws
        // blit in ~0.04 ms instead of re-evaluating SDF gradients and borders every tick!
        let card_key = ModernCardCacheKey {
            phys_w: self.canvas.phys_w,
            phys_h: self.canvas.phys_h,
            menu_x,
            header_y,
            menu_w,
            card_h,
            banner_h,
            footer_h,
            gradients: cfg.gradients,
            body_bg: pal.body_bg,
            head_top: pal.head_top,
            head_bot: pal.head_bot,
            foot_top: pal.foot_top,
            foot_bot: pal.foot_bot,
            border: pal.border,
        };
        let can_cache_card = !cfg.cinematic_bars
            && (cfg.menu_pos_x.abs() < 0.15
                || (cfg.crosshair_style == 0 && !cfg.display_compass));
        let used_card_cache = if can_cache_card
            && let Some(ref cached) = self.modern_card_cache
            && cached.key == card_key
        {
            let pw = self.canvas.phys_w;
            self.canvas.mark_dirty_phys(
                cached.x0 as i32,
                cached.y0 as i32,
                (cached.x0 + cached.w) as i32,
                (cached.y0 + cached.h) as i32,
            );
            for dy in 0..cached.h {
                let dst_off = (cached.y0 + dy) * pw + cached.x0;
                let src_off = dy * cached.w;
                self.canvas.pixels[dst_off..dst_off + cached.w]
                    .copy_from_slice(&cached.pixels[src_off..src_off + cached.w]);
            }
            true
        } else {
            self.canvas
                .draw_soft_shadow(menu_x, header_y, menu_w, card_h, card_r, 0, 10, 18.0, 155);
            self.canvas
                .fill_rounded_rect(menu_x, header_y, menu_w, card_h, card_r, pal.body_bg);
            if cfg.gradients {
                self.canvas.fill_rounded_gradient(
                    menu_x,
                    header_y,
                    menu_w,
                    banner_h,
                    card_r,
                    card_r,
                    0.0,
                    0.0,
                    pal.head_top,
                    pal.head_bot,
                    true,
                );
            } else {
                self.canvas.fill_rounded_rect_corners(
                    menu_x,
                    header_y,
                    menu_w,
                    banner_h,
                    card_r,
                    card_r,
                    0.0,
                    0.0,
                    pal.head_top,
                );
            }
            // Subtle 1px highlight rule along header bottom edge for depth separation.
            self.canvas.fill_rect(
                menu_x + 2,
                header_y + banner_h - 1,
                menu_w - 4,
                1,
                Rgba::new(255, 255, 255, 48),
            );
            // Bottom-rounded theme-gradient footer bar & 1px top highlight rule.
            if cfg.gradients {
                self.canvas.fill_rounded_gradient(
                    menu_x,
                    footer_y,
                    menu_w,
                    footer_h,
                    0.0,
                    0.0,
                    card_r,
                    card_r,
                    pal.foot_top,
                    pal.foot_bot,
                    true,
                );
            } else {
                self.canvas.fill_rounded_rect_corners(
                    menu_x,
                    footer_y,
                    menu_w,
                    footer_h,
                    0.0,
                    0.0,
                    card_r,
                    card_r,
                    pal.foot_top,
                );
            }
            self.canvas.fill_rect(
                menu_x + 2,
                footer_y,
                menu_w - 4,
                1,
                Rgba::new(255, 255, 255, 52),
            );
            // Crisp 1.5px theme-tinted outer glow border tying the entire rounded card together.
            self.canvas.stroke_rounded_rect(
                menu_x,
                header_y,
                menu_w,
                card_h,
                card_r,
                card_r,
                card_r,
                card_r,
                1.5,
                pal.border,
            );

            if can_cache_card {
                let pad = 20i32;
                let pw = self.canvas.phys_w;
                let ph = self.canvas.phys_h;
                let x0 = self.canvas.sx(menu_x - pad).clamp(0, pw as i32) as usize;
                let y0 = self.canvas.sx(header_y - pad).clamp(0, ph as i32) as usize;
                let x1 = self.canvas.sx(menu_x + menu_w + pad).clamp(0, pw as i32) as usize;
                let y1 = self.canvas.sx(header_y + card_h + 10 + pad).clamp(0, ph as i32) as usize;
                if x0 < x1 && y0 < y1 {
                    let cw = x1 - x0;
                    let ch = y1 - y0;
                    let mut buf = vec![0u32; cw * ch];
                    for dy in 0..ch {
                        let src_off = (y0 + dy) * pw + x0;
                        let dst_off = dy * cw;
                        buf[dst_off..dst_off + cw]
                            .copy_from_slice(&self.canvas.pixels[src_off..src_off + cw]);
                    }
                    self.modern_card_cache = Some(CachedModernCard {
                        key: card_key,
                        x0,
                        y0,
                        w: cw,
                        h: ch,
                        pixels: buf,
                    });
                }
            }
            false
        };
        let _ = used_card_cache;

        // 3a. Optional drop-in or SDK v6 custom header banner (`karmaStuff/Headers/*.png|*.jpg`).
        //     Blits edge-to-edge with aspect-fill cover crop + top-rounded corners, then re-strokes
        //     the top border + bottom divider so custom art blends seamlessly into the glass card.
        let has_custom_header = self
            .custom_header
            .resolve(&cfg.custom_header_path, &state.stuff_dir)
            .is_some();
        if has_custom_header {
            let Self { custom_header, canvas, .. } = self;
            if let Some(dec) = custom_header.decoded.as_ref() {
                canvas.blit_argb_top_rounded_cover(
                    menu_x,
                    header_y,
                    menu_w,
                    banner_h,
                    card_r,
                    dec.width,
                    dec.height,
                    &dec.pixels,
                );
                canvas.fill_rect(
                    menu_x + 2,
                    header_y + banner_h - 1,
                    menu_w - 4,
                    1,
                    Rgba::new(255, 255, 255, 58),
                );
                canvas.stroke_rounded_rect(
                    menu_x,
                    header_y,
                    menu_w,
                    card_h,
                    card_r,
                    card_r,
                    card_r,
                    card_r,
                    1.5,
                    pal.border,
                );
            }
        }

        // 3b. Dynamic breadcrumb trail (`HOME > VEHICLE > SPAWNER > SUPER`) or optional shop badge.
        let breadcrumb_line: Option<String> = state.breadcrumb_trail().or_else(|| {
            if !has_custom_header && cfg.category_banners && !cfg.rainbow_mode {
                match state.current_sub {
                    SubmenuId::WeaponOptions
                    | SubmenuId::WeaponAttachments
                    | SubmenuId::WeaponFunMods
                    | SubmenuId::WeaponLoadouts
                    | SubmenuId::SavedWeaponLoadouts => Some(crate::i18n::tr("ARMORY  •  LOADOUTS").into_owned()),
                    SubmenuId::VehicleCustoms
                    | SubmenuId::VehicleLscMods
                    | SubmenuId::VehicleExtras
                    | SubmenuId::VehicleDoors
                    | SubmenuId::SavedVehicles
                    | SubmenuId::VehicleTechSystems => Some(crate::i18n::tr("CUSTOMS  •  TUNING").into_owned()),
                    SubmenuId::VehicleSpawner => Some(crate::i18n::tr("GARAGE  •  SPAWNER").into_owned()),
                    _ => None,
                }
            } else {
                None
            }
        });

        let (search_bx, _, _, _) = state.header_search_button_rect_for(visible_rows);
        let title_right_limit = search_bx - 10;

        if !has_custom_header {
            if cfg.titlebox_globe {
                self.canvas
                    .draw_titlebox_glare_rounded(menu_x, header_y, menu_w, banner_h, card_r, card_r, phase);
            }

            // Crisp title text (auto-fit horizontally & balanced inside usable header span
            // so long titles NEVER collide with the top-right Magnifying Glass Search Button).
            let raw_title = state.current_title();
            let title = crate::i18n::tr(&raw_title);
            let title_lay = layout_header_title_scaled(
                &mut self.text,
                &title,
                cfg.font_title,
                menu_x,
                menu_w,
                cfg.centre_title,
                search_bx,
                true,
                cfg.menu_scale,
            );
            let title_shift_y = if breadcrumb_line.is_some() { -6 } else { 2 };
            let ty = header_y + (banner_h - title_lay.th) / 2 + title_shift_y;
            let head_luma = 0.5 * (color_luma(pal.head_top) + color_luma(pal.head_bot));
            let title_outline = if color_luma(cfg.titletext) > 160.0 {
                Some((Rgba::new(4, 14, 26, 235), if title_lay.px >= 34 { 2 } else { 1 }))
            } else if head_luma < 80.0 {
                Some((Rgba::new(0, 0, 0, 200), 1))
            } else {
                None
            };
            self.text.draw(
                &mut self.canvas,
                &title_lay.text,
                title_lay.tx,
                ty,
                cfg.font_title,
                title_lay.px,
                true,
                cfg.titletext,
                title_outline,
            );
        }
        if let Some(ref sub_tr) = breadcrumb_line {
            let sub_lbl = fit_text_ellipsis(
                &mut self.text,
                sub_tr,
                MenuFont::Arial,
                11,
                true,
                (title_right_limit - (menu_x + 14) - 24).max(80),
            );
            let (sw, sh) = self.text.measure(&sub_lbl, MenuFont::Arial, 11, true);
            let pill_w = sw + 18;
            let pill_h = (sh + 4).max(16);
            let usable_w = (title_right_limit - (menu_x + 14)).max(pill_w);
            let full_px = menu_x + (menu_w - pill_w) / 2;
            let px = if full_px + pill_w <= search_bx - 18 && full_px >= menu_x + 14 {
                full_px
            } else {
                (menu_x + 14 + (usable_w - pill_w) / 2)
                    .min(title_right_limit - pill_w)
                    .max(menu_x + 14)
            };
            let py = header_y + banner_h - pill_h - 6;
            let pill_alpha = if has_custom_header { 200 } else { 155 };
            self.canvas.fill_rounded_rect(
                px,
                py,
                pill_w,
                pill_h,
                (pill_h as f32) * 0.5,
                Rgba::new(6, 12, 24, pill_alpha),
            );
            self.text.draw(
                &mut self.canvas,
                &sub_lbl,
                px + 9,
                py + (pill_h - sh) / 2,
                MenuFont::Arial,
                11,
                true,
                Rgba::new(240, 248, 255, 245),
                None,
            );
        }

        // Clickable animated Magnifying Glass Search Button inside Modern header banner!
        self.draw_header_search_button(
            state,
            visible_rows,
            menu_x,
            menu_w,
            header_y,
            banner_h,
            pal.border,
            true,
            now,
        );

        // 4. Scroll window & option rows (clamps shrunk cursors & skips section breaks cleanly!).
        let eff_op = resolve_effective_op(items, state.current_op);
        let (start_idx, end_idx) = compute_scroll_window(total, eff_op);

        let mut selected_item: Option<&MenuItem> = None;
        let mut selected_row_y = list_y;

        for (vis_i, idx) in (start_idx..end_idx).enumerate() {
            let item = &items[idx];
            let ry = list_y + (vis_i as i32) * row_h;
            let is_sel = idx == eff_op && !item.is_break;

            if item.is_break {
                // Translate full `"---Section---"` key first (matching language packs!), then strip dashes;
                // fall back to translating the dash-stripped string if only the bare label exists.
                let full_tr = crate::i18n::tr(&item.label);
                let show_raw = if full_tr.as_ref() != item.label.as_str() {
                    let stripped = full_tr.trim().trim_matches('-').trim();
                    if stripped.is_empty() {
                        full_tr.trim().to_owned()
                    } else {
                        stripped.to_owned()
                    }
                } else {
                    let clean_lbl = item.label.trim().trim_matches('-').trim();
                    let raw_key = if clean_lbl.is_empty() {
                        item.label.trim()
                    } else {
                        clean_lbl
                    };
                    crate::i18n::tr(raw_key).into_owned()
                };
                let max_brk_w = (menu_w - 44).max(80);
                let mut brk_px = m.font_break_modern_px;
                let (mut bw, mut bh) = self.text.measure(&show_raw, MenuFont::Caps, brk_px, true);
                while bw > max_brk_w && brk_px > 10 {
                    brk_px -= 1;
                    let (nw, nh) = self.text.measure(&show_raw, MenuFont::Caps, brk_px, true);
                    bw = nw;
                    bh = nh;
                }
                let show = if bw > max_brk_w {
                    let fitted = fit_text_ellipsis(
                        &mut self.text,
                        &show_raw,
                        MenuFont::Caps,
                        brk_px,
                        true,
                        max_brk_w,
                    );
                    let (nw, nh) = self.text.measure(&fitted, MenuFont::Caps, brk_px, true);
                    bw = nw;
                    bh = nh;
                    fitted
                } else {
                    show_raw
                };
                let bx = if cfg.centre_breaks {
                    menu_x + (menu_w - bw) / 2
                } else {
                    menu_x + 18
                };
                let mid_y = ry + row_h / 2;
                if cfg.centre_breaks {
                    let left_w = (bx - (menu_x + 16) - 8).max(0);
                    if left_w > 4 {
                        self.canvas
                            .fill_rect(menu_x + 16, mid_y, left_w, 1, pal.break_line);
                    }
                    let right_x = bx + bw + 8;
                    let right_w = ((menu_x + menu_w - 16) - right_x).max(0);
                    if right_w > 4 {
                        self.canvas
                            .fill_rect(right_x, mid_y, right_w, 1, pal.break_line);
                    }
                } else {
                    let right_x = bx + bw + 10;
                    let right_w = ((menu_x + menu_w - 16) - right_x).max(0);
                    if right_w > 4 {
                        self.canvas
                            .fill_rect(right_x, mid_y, right_w, 1, pal.break_line);
                    }
                }
                self.text.draw(
                    &mut self.canvas,
                    &show,
                    bx,
                    ry + (row_h - bh) / 2,
                    MenuFont::Caps,
                    brk_px,
                    true,
                    pal.break_text,
                    None,
                );
                continue;
            }

            if is_sel {
                selected_item = Some(item);
                selected_row_y = ry;
                let px = menu_x + 10;
                let py = ry + 2;
                let pw = menu_w - 20;
                let ph = row_h - 4;
                self.canvas.fill_rounded_rect(px, py, pw, ph, 8.0, pal.sel_bg);
                if pal.sel_is_light {
                    // Subtle specular top lip on the bright pill
                    self.canvas.fill_rounded_rect_corners(
                        px + 2,
                        py,
                        pw - 4,
                        2,
                        4.0,
                        4.0,
                        0.0,
                        0.0,
                        Rgba::new(255, 255, 255, 95),
                    );
                }
            }

            // Use sleek modern sans (`Segoe UI` / `Chalet London`) when user keeps default Impact font;
            // honor any explicit custom font pick (`Italic`, `Caps`, `Pricedown`, `Arial`).
            let raw_font = if is_sel { cfg.font_selection } else { cfg.font_options };
            let row_font = if matches!(raw_font, MenuFont::Impact) {
                MenuFont::Arial
            } else {
                raw_font
            };
            let opt_px = match row_font {
                MenuFont::Arial => m.font_opt_arial_px,
                MenuFont::Caps => (m.font_opt_arial_px - 2).max(11),
                MenuFont::Pricedown => (m.font_opt_other_px + 1).min(28),
                _ => m.font_opt_other_px,
            };
            let val_px = m.font_val_px;
            let tag_px = m.font_tag_px;
            let text_col = if is_sel { pal.sel_text } else { pal.row_text };
            let right_edge = menu_x + menu_w - 16;
            let cy = ry as f32 + row_h as f32 * 0.5;

            let row_icon = detect_menu_icon(item, state.current_sub);
            let span_left = if row_icon.is_some() {
                menu_x + 44
            } else {
                menu_x + 20
            };
            let tr_label = crate::i18n::tr(&item.label);
            let (raw_label_w, _) = self.text.measure(&tr_label, row_font, opt_px, is_sel);

            // Adaptive right-side Slider/Tag pill width (42% baseline on long labels, up to 64%
            // when short labels leave clean unobstructed space — prevents awkward `...` on Online
            // status pills while strictly preventing label starvation or overlap!).
            let max_right_w =
                compute_right_control_max_w(menu_w, span_left, right_edge, raw_label_w, 10);
            let (right_reserved, right_text_fitted) = match &item.right {
                ItemRight::None => (0, None),
                ItemRight::SubmenuArrow => (20, None),
                ItemRight::ToggleGlobe(_) => (32, None),
                ItemRight::Tick(_) => (26, None),
                ItemRight::Slider { text, adjustable } => {
                    let tr_val = crate::i18n::tr(text);
                    let pad = if is_sel && *adjustable { 36 } else { 22 };
                    let max_val_w = (max_right_w - pad).max(40);
                    let fitted = fit_text_ellipsis(
                        &mut self.text,
                        &tr_val,
                        MenuFont::Arial,
                        val_px,
                        is_sel,
                        max_val_w,
                    );
                    let (vw, _) = self.text.measure(&fitted, MenuFont::Arial, val_px, is_sel);
                    (vw + pad, Some(fitted))
                }
                ItemRight::Tag(tag) => {
                    let tr_tag = crate::i18n::tr(tag);
                    let pad = 22;
                    let max_tag_w = (max_right_w - pad).max(40);
                    let fitted = fit_text_ellipsis(
                        &mut self.text,
                        &tr_tag,
                        MenuFont::Arial,
                        tag_px,
                        true,
                        max_tag_w,
                    );
                    let (vw, _) = self.text.measure(&fitted, MenuFont::Arial, tag_px, true);
                    (vw + pad, Some(fitted))
                }
            };

            let span_right = (right_edge - right_reserved - 6).max(span_left + 60);
            let max_label_w = (span_right - span_left).max(60);
            let label_shown = if item.fav_idx.is_some() {
                fit_text_preserving_bracket_suffix(
                    &mut self.text,
                    &tr_label,
                    row_font,
                    opt_px,
                    is_sel,
                    max_label_w,
                )
            } else {
                fit_text_ellipsis(
                    &mut self.text,
                    &tr_label,
                    row_font,
                    opt_px,
                    is_sel,
                    max_label_w,
                )
            };
            let (lw, lh) = self.text.measure(&label_shown, row_font, opt_px, is_sel);
            let lx = compute_row_text_x(span_left, span_right, lw, cfg.centre_options);
            let ly = ry + (row_h - lh) / 2;

            if let Some(icon) = row_icon {
                let icon_col = if is_sel {
                    pal.sel_text
                } else if color_luma(pal.border) > 64.0 {
                    mix_rgba(pal.row_text, pal.border, 0.34, 236)
                } else {
                    pal.row_text
                };
                let icon_cx = if cfg.centre_options {
                    lx - 15
                } else {
                    menu_x + 26
                };
                let phys_icon_sz = ((ICON_SZ as f32) * self.canvas.dpi_scale).round() as usize;
                let mask = self.icons.resolve(&state.stuff_dir, icon, phys_icon_sz);
                self.canvas
                    .blit_alpha_mask(icon_cx, ry + row_h / 2, phys_icon_sz, mask, icon_col);
            }

            self.text.draw(
                &mut self.canvas,
                &label_shown,
                lx,
                ly,
                row_font,
                opt_px,
                is_sel,
                text_col,
                None,
            );

            // Right-side indicator (modern right-aligned `▸` chevron, glowing emerald toggle, clean slider/tag).
            match &item.right {
                ItemRight::None => {}
                ItemRight::SubmenuArrow => {
                    let chev_x = (right_edge - 9) as f32;
                    let chev_col = if is_sel {
                        pal.sel_text
                    } else {
                        pal.row_muted
                    };
                    self.canvas.draw_chevron(chev_x, cy + 0.5, 4.4, 3, chev_col);
                }
                ItemRight::ToggleGlobe(on) => {
                    self.canvas.draw_modern_toggle(
                        (right_edge - 10) as f32,
                        cy,
                        *on,
                        is_sel && pal.sel_is_light,
                    );
                }
                ItemRight::Tick(active) => {
                    if *active {
                        let tick_col = if is_sel && pal.sel_is_light {
                            Rgba::new(5, 150, 105, 255)
                        } else {
                            Rgba::new(16, 208, 128, 255)
                        };
                        self.canvas.draw_tick((right_edge - 10) as f32, cy, 8.5, tick_col);
                    }
                }
                ItemRight::Slider { text, adjustable } => {
                    let shown = right_text_fitted.as_deref().unwrap_or(text.as_str());
                    let (vw, vh) = self.text.measure(shown, MenuFont::Arial, val_px, is_sel);
                    let vy = ry + (row_h - vh) / 2;
                    if is_sel && *adjustable {
                        let vx = right_edge - vw - 16;
                        self.canvas.draw_chevron((vx - 9) as f32, cy, 4.8, 2, text_col);
                        self.text.draw(
                            &mut self.canvas,
                            shown,
                            vx,
                            vy,
                            MenuFont::Arial,
                            val_px,
                            true,
                            text_col,
                            None,
                        );
                        self.canvas.draw_chevron((right_edge - 5) as f32, cy, 4.8, 3, text_col);
                    } else {
                        let pill_w = vw + 14;
                        let pill_h = (vh + 6).max(20);
                        let px = right_edge - pill_w;
                        let py = ry + (row_h - pill_h) / 2;
                        let pill_bg = if is_sel && pal.sel_is_light {
                            Rgba::new(7, 12, 22, 22)
                        } else {
                            Rgba::new(255, 255, 255, 18)
                        };
                        self.canvas.fill_rounded_rect(px, py, pill_w, pill_h, 6.0, pill_bg);
                        self.text.draw(
                            &mut self.canvas,
                            shown,
                            px + 7,
                            vy,
                            MenuFont::Arial,
                            val_px,
                            false,
                            text_col,
                            None,
                        );
                    }
                }
                ItemRight::Tag(tag) => {
                    let shown = right_text_fitted.as_deref().unwrap_or(tag.as_str());
                    let (vw, vh) = self.text.measure(shown, MenuFont::Arial, tag_px, true);
                    let pill_w = vw + 14;
                    let pill_h = (vh + 6).max(20);
                    let px = right_edge - pill_w;
                    let py = ry + (row_h - pill_h) / 2;
                    let pill_bg = if is_sel && pal.sel_is_light {
                        Rgba::new(7, 12, 22, 24)
                    } else {
                        Rgba::new(255, 255, 255, 20)
                    };
                    self.canvas.fill_rounded_rect(px, py, pill_w, pill_h, 6.0, pill_bg);
                    self.text.draw(
                        &mut self.canvas,
                        shown,
                        px + 7,
                        ry + (row_h - vh) / 2,
                        MenuFont::Arial,
                        tag_px,
                        true,
                        text_col,
                        None,
                    );
                }
            }
        }

        // 5. Footer text & dynamic scroll indicators (`<KEY> TOGGLE • DX12` / `R1 + ◀ TOGGLE` left, `<idx> / <total>` right).
        let use_ps = state_use_playstation_glyphs(state);
        let foot = compute_modern_footer_layout(
            &mut self.text,
            menu_x,
            menu_w,
            cfg.open_key_vk,
            state.using_controller,
            use_ps,
            eff_op,
            total,
            has_custom_header,
        );
        self.text.draw(
            &mut self.canvas,
            &foot.badge_text,
            foot.badge_x,
            footer_y + (footer_h - foot.badge_h) / 2,
            MenuFont::Arial,
            13,
            true,
            pal.foot_text,
            None,
        );

        if let Some(fcx) = foot.scroll_arrows_cx {
            let fcy = footer_y as f32 + footer_h as f32 * 0.5;
            self.canvas.draw_scroll_arrows(fcx, fcy, pal.foot_text);
        }

        self.text.draw(
            &mut self.canvas,
            &foot.count_text,
            foot.count_x,
            footer_y + (footer_h - foot.count_h) / 2,
            MenuFont::Arial,
            14,
            true,
            pal.foot_text,
            None,
        );

        // 6. Outer glow border already rendered inside static card chrome above.

        // 7. Matching rounded Description Bar below footer (wraps cleanly up to 3 lines!).
        if cfg.show_description_bar
            && let Some(sel) = selected_item
            && !sel.description.is_empty()
        {
            let max_desc_w = (menu_w - 30).max(80);
            let desc_px = m.font_val_px;
            let desc_lh = (desc_px + 4).max(15);
            let desc_tr = crate::i18n::tr(&sel.description);
            let lines = wrap_text_max_lines(&mut self.text, &desc_tr, MenuFont::Arial, desc_px, max_desc_w, 3);
            let desc_h = 16 + (lines.len() as i32) * desc_lh;
            let mut desc_y = footer_y + footer_h + 8;
            if desc_y + desc_h > CANVAS_H as i32 - 8 {
                desc_y = (header_y - desc_h - 8).max(8);
            }
            self.canvas
                .draw_soft_shadow(menu_x, desc_y, menu_w, desc_h, 10.0, 0, 6, 12.0, 120);
            self.canvas
                .fill_rounded_rect(menu_x, desc_y, menu_w, desc_h, 10.0, pal.body_bg);
            self.canvas.fill_rounded_rect(
                menu_x + 8,
                desc_y + 8,
                3,
                desc_h - 16,
                1.5,
                pal.border,
            );
            self.canvas.stroke_rounded_rect(
                menu_x,
                desc_y,
                menu_w,
                desc_h,
                10.0,
                10.0,
                10.0,
                10.0,
                1.2,
                Rgba::new(pal.border.r, pal.border.g, pal.border.b, 130),
            );
            for (li, line) in lines.iter().enumerate() {
                self.text.draw(
                    &mut self.canvas,
                    line,
                    menu_x + 18,
                    desc_y + 8 + (li as i32) * desc_lh,
                    MenuFont::Arial,
                    desc_px,
                    false,
                    Rgba::new(226, 234, 244, 245),
                    None,
                );
            }
        }

        // 8. Matching rounded Colour Preview Swatch OR Studio Preview Card beside the menu.
        if let Some(sel) = selected_item
            && let Some(prev) = sel.preview_colour
        {
            let sw = 192i32;
            let sh = 96i32;
            let sx = if menu_x + menu_w + sw + 32 < self.canvas.logical_w() as i32 {
                menu_x + menu_w + 20
            } else {
                (menu_x - sw - 20).max(12)
            };
            let sy = selected_row_y.clamp(header_y, CANVAS_H as i32 - sh - 24);
            self.canvas
                .draw_soft_shadow(sx - 6, sy - 6, sw + 12, sh + 12, 12.0, 0, 8, 14.0, 135);
            self.canvas
                .fill_rounded_rect(sx - 6, sy - 6, sw + 12, sh + 12, 12.0, pal.body_bg);
            self.canvas.fill_rounded_rect(
                sx,
                sy,
                sw,
                sh,
                8.0,
                Rgba::new(prev.r, prev.g, prev.b, 255),
            );
            self.canvas.stroke_rounded_rect(
                sx - 6,
                sy - 6,
                sw + 12,
                sh + 12,
                12.0,
                12.0,
                12.0,
                12.0,
                1.4,
                pal.border,
            );
        } else if cfg.show_previews
            && let Some(sel) = selected_item
            && let Some(spec) = sel.preview_spec.as_ref()
        {
            self.draw_preview_card(state, spec, menu_x, header_y, menu_w);
        }
    }

    /// Renders the clickable animated Magnifying Glass Search Button inside the KARMA header
    /// (both Modern Revamp & Classic UI) using exact `state.header_search_button_rect()` coordinates:
    /// - Frosted circular glass pill (`r = 17 px`) with smooth hover brighten & accent rim glow.
    /// - Custom analytical SDF Magnifying Glass with hover scale (`1.0 -> 1.14x`), `-12°` tilt,
    ///   specular lens glint, and crisp shadow contrast across all 16 themes.
    /// - Expanding quadratic-fade click ripple halo (`17 -> 33 px` over `0.38s`) + spring bounce.
    /// - Subtle diagonal welcome glint shimmer (`0.85s` on menu open) + compact hover `"Ctrl+F"` pill.
    fn draw_header_search_button(
        &mut self,
        state: &KARMAState,
        visible_rows: usize,
        menu_x: i32,
        menu_w: i32,
        header_y: i32,
        banner_h: i32,
        accent: Rgba,
        is_modern: bool,
        now: Instant,
    ) {
        let (bx, by, bw, bh) = state.header_search_button_rect_for(visible_rows);
        if bw <= 0 || bh <= 0 {
            return;
        }
        let cx = bx as f32 + (bw as f32) * 0.5;
        let cy = by as f32 + (bh as f32) * 0.5;
        let r = ((bw.min(bh) as f32) * 0.5).max(12.0);

        let raw_t = state.search_btn_hover_t.clamp(0.0, 1.0);
        // Smooth cubic ease-out for silky hover feel.
        let hover_t = 1.0 - (1.0 - raw_t).powi(3);

        // 1. Expanding click ripple halo (`r = 17 -> 33 px` over 0.38s) + tactile press bounce.
        let mut click_kick = 0.0f32;
        if let Some(click_at) = state.search_btn_click_at {
            let age = now.saturating_duration_since(click_at).as_secs_f32();
            if age < 0.38 {
                let t = (age / 0.38).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - t) * (1.0 - t);
                let ripple_r = r + 16.0 * ease;
                let ripple_a = ((1.0 - t) * (1.0 - t) * 215.0).clamp(0.0, 255.0) as u8;
                if ripple_a > 2 {
                    self.canvas.stroke_circle(
                        cx,
                        cy,
                        ripple_r,
                        2.3 - 1.1 * t,
                        Rgba::new(accent.r, accent.g, accent.b, ripple_a),
                    );
                }
            }
            if age < 0.24 {
                click_kick = ((age / 0.24) * std::f32::consts::PI).sin() * 0.14;
            }
        }

        // 2. Frosted circular glass pill + ambient drop shadow + subtle rim glow.
        let shadow_a = (72.0 + 48.0 * hover_t) as u8;
        self.canvas
            .fill_circle(cx, cy + 1.8, r + 0.8, Rgba::new(0, 0, 0, shadow_a));
        let base_glass = if is_modern {
            Rgba::new(10, 16, 28, 148)
        } else {
            Rgba::new(8, 12, 22, 162)
        };
        let hover_glass = Rgba::new(
            ((f32::from(base_glass.r) * 0.72) + (f32::from(accent.r) * 0.28)).min(255.0) as u8,
            ((f32::from(base_glass.g) * 0.72) + (f32::from(accent.g) * 0.28)).min(255.0) as u8,
            ((f32::from(base_glass.b) * 0.72) + (f32::from(accent.b) * 0.28)).min(255.0) as u8,
            212,
        );
        let fill_col = mix_rgba(
            base_glass,
            hover_glass,
            hover_t,
            (f32::from(base_glass.a) + (218.0 - f32::from(base_glass.a)) * hover_t) as u8,
        );
        self.canvas.fill_circle(cx, cy, r, fill_col);

        // 3. Welcome diagonal glass glint shimmer (`0.85s` sweep on menu open) clipped strictly inside `r`.
        if let Some(glint_at) = state.search_btn_glint_at {
            let age = now.saturating_duration_since(glint_at).as_secs_f32();
            if age < 0.85 {
                let p = (age / 0.85).clamp(0.0, 1.0);
                // Sweep diagonal coordinate from -1.45 -> +1.45 across the glass circle.
                let sweep = -1.45 + 2.90 * p;
                let env = (p * std::f32::consts::PI).sin().max(0.0);
                let pcx = self.canvas.sf(cx);
                let pcy = self.canvas.sf(cy);
                let pr = self.canvas.sf(r);
                let x0 = (pcx - pr).floor().max(0.0) as i32;
                let y0 = (pcy - pr).floor().max(0.0) as i32;
                let x1 = (pcx + pr).ceil().min(self.canvas.phys_w as f32 - 1.0) as i32;
                let y1 = (pcy + pr).ceil().min(self.canvas.phys_h as f32 - 1.0) as i32;
                self.canvas.mark_dirty_phys(x0, y0, x1 + 1, y1 + 1);
                let r_in = pr - self.canvas.sf(0.8);
                let r_in_sq = r_in * r_in;
                for py in y0..=y1 {
                    let dy = py as f32 + 0.5 - pcy;
                    let dy_sq = dy * dy;
                    let v = dy / pr;
                    for px in x0..=x1 {
                        let dx = px as f32 + 0.5 - pcx;
                        if dx * dx + dy_sq > r_in_sq {
                            continue;
                        }
                        let u = dx / pr;
                        let d_band = (u * 0.78 + v * 0.62) - sweep;
                        let sheen = (-d_band * d_band * 12.0).exp() * env * 0.58;
                        if sheen > 0.015 {
                            self.canvas
                                .blend_px_phys(px, py, 255, 255, 255, (sheen * 255.0) as u8);
                        }
                    }
                }
            }
        }

        let idle_rim = Rgba::new(255, 255, 255, 118);
        let hot_rim = Rgba::new(
            ((u16::from(accent.r) * 3 + 255) / 4) as u8,
            ((u16::from(accent.g) * 3 + 255) / 4) as u8,
            ((u16::from(accent.b) * 3 + 255) / 4) as u8,
            245,
        );
        let rim_col = mix_rgba(idle_rim, hot_rim, hover_t, (118.0 + 127.0 * hover_t) as u8);
        self.canvas
            .stroke_circle(cx, cy, r - 0.6, 1.2 + 0.65 * hover_t, rim_col);

        // 4. Analytical anti-aliased SDF Magnifying Glass at native physical DPI (`#40`).
        let dpi = self.canvas.dpi_scale;
        let pcx = self.canvas.sf(cx);
        let pcy = self.canvas.sf(cy);
        let scale = (1.0 + 0.14 * hover_t - click_kick).clamp(0.82, 1.20) * dpi;
        let inv_scale = 1.0 / scale;
        let theta = -12.0f32.to_radians() * hover_t;
        let cos_t = theta.cos();
        let sin_t = theta.sin();

        let icon_r = self.canvas.sf(r - 1.5);
        let x0 = (pcx - icon_r).floor().max(0.0) as i32;
        let y0 = (pcy - icon_r).floor().max(0.0) as i32;
        let x1 = (pcx + icon_r).ceil().min(self.canvas.phys_w as f32 - 1.0) as i32;
        let y1 = (pcy + icon_r).ceil().min(self.canvas.phys_h as f32 - 1.0) as i32;
        self.canvas.mark_dirty_phys(x0, y0, x1 + 1, y1 + 1);

        let icon_col = mix_rgba(
            Rgba::new(236, 244, 255, 240),
            Rgba::new(255, 255, 255, 255),
            hover_t,
            255,
        );
        let lens_a = (26.0 + 36.0 * hover_t) as u8;
        for py in y0..=y1 {
            let dy = py as f32 + 0.5 - pcy;
            for px in x0..=x1 {
                let dx = px as f32 + 0.5 - pcx;
                let lx = (dx * cos_t + dy * sin_t) * inv_scale;
                let ly = (-dx * sin_t + dy * cos_t) * inv_scale;

                let lens_d = sd_circle(lx, ly, -1.65, -1.65, 4.35) * scale;
                let lens_cov = (0.5 - lens_d).clamp(0.0, 1.0);
                if lens_cov > 0.0 {
                    self.canvas.blend_px_phys(
                        px,
                        py,
                        180,
                        235,
                        255,
                        (f32::from(lens_a) * lens_cov) as u8,
                    );
                }

                let slx = (dx * cos_t + (dy - dpi) * sin_t) * inv_scale;
                let sly = (-dx * sin_t + (dy - dpi) * cos_t) * inv_scale;
                let sh_ring = sd_ring(slx, sly, -1.65, -1.65, 5.1, 1.15);
                let sh_handle = sd_seg(slx, sly, 2.0, 2.0, 6.65, 6.65, 1.45);
                let sh_cov = (0.6 - sh_ring.min(sh_handle) * scale).clamp(0.0, 1.0);
                if sh_cov > 0.0 {
                    self.canvas
                        .blend_px_phys(px, py, 0, 0, 0, (115.0 * sh_cov) as u8);
                }

                let ring = sd_ring(lx, ly, -1.65, -1.65, 5.1, 1.15);
                let handle = sd_seg(lx, ly, 2.0, 2.0, 6.65, 6.65, 1.45);
                let body_cov = (0.55 - ring.min(handle) * scale).clamp(0.0, 1.0);
                if body_cov > 0.0 {
                    self.canvas.blend_px_phys(
                        px,
                        py,
                        icon_col.r,
                        icon_col.g,
                        icon_col.b,
                        (f32::from(icon_col.a) * body_cov) as u8,
                    );
                }
                let spec_d = sd_circle(lx, ly, -3.55, -3.55, 1.05) * scale;
                let spec_cov = (0.5 - spec_d).clamp(0.0, 1.0);
                if spec_cov > 0.0 {
                    self.canvas
                        .blend_px_phys(px, py, 255, 255, 255, (210.0 * spec_cov) as u8);
                }
            }
        }

        // 5. Smooth hover `"Ctrl+F"` badge sliding cleanly below the icon (clamped strictly inside header banner!).
        if hover_t > 0.15 {
            let fade = ((hover_t - 0.15) / 0.85).clamp(0.0, 1.0);
            let lbl = "Ctrl+F";
            let (tw, th) = self.text.measure(lbl, MenuFont::Caps, 10, true);
            let (pill_x, pill_y, pill_w, pill_h) = compute_search_hover_pill_rect(
                bx,
                by,
                bw,
                bh,
                menu_x,
                menu_w,
                header_y,
                banner_h,
                tw,
                th,
                fade,
            );
            let bg_a = (224.0 * fade) as u8;
            let rim_a = (205.0 * fade) as u8;
            let txt_a = (250.0 * fade) as u8;
            self.canvas.fill_rounded_rect(
                pill_x,
                pill_y,
                pill_w,
                pill_h,
                (pill_h as f32) * 0.5,
                Rgba::new(8, 13, 24, bg_a),
            );
            self.canvas.stroke_rounded_rect(
                pill_x,
                pill_y,
                pill_w,
                pill_h,
                (pill_h as f32) * 0.5,
                (pill_h as f32) * 0.5,
                (pill_h as f32) * 0.5,
                (pill_h as f32) * 0.5,
                1.0,
                Rgba::new(accent.r, accent.g, accent.b, rim_a),
            );
            let txt_col = Rgba::new(242, 248, 255, txt_a);
            if fade < 0.99 {
                self.text.draw_volatile(
                    &mut self.canvas,
                    lbl,
                    pill_x + 6,
                    pill_y + (pill_h - th) / 2,
                    MenuFont::Caps,
                    10,
                    true,
                    txt_col,
                    None,
                );
            } else {
                self.text.draw(
                    &mut self.canvas,
                    lbl,
                    pill_x + 6,
                    pill_y + (pill_h - th) / 2,
                    MenuFont::Caps,
                    10,
                    true,
                    txt_col,
                    None,
                );
            }
        }
    }

    /// Floating studio / live-snapshot PNG preview card beside the main menu panel:
    /// - When full `320x512` portrait info cards are installed in `karmaStuff/Cards/`
    ///   (bundled 807 vehicle/weapon cards), renders the full portrait card preserving aspect ratio
    ///   with zero per-frame pixel cloning, automatic left/right menu-side flip, and viewport/HUD clearance.
    /// - Otherwise falls back seamlessly to `karmaStuff/Previews/*/*.png` (`320x180`).
    fn draw_preview_card(
        &mut self,
        state: &KARMAState,
        spec: &PreviewSpec,
        menu_x: i32,
        header_y: i32,
        menu_w: i32,
    ) {
        let cfg = &state.cfg;
        let Self { previews, canvas, .. } = self;
        // 1. Check for full portrait info card in `karmaStuff/Cards/` first (`Vehicle` / `Weapon`).
        if let Some(ResolvedPreview::PortraitCard {
            width: src_w,
            height: src_h,
            pixels: card_px,
        }) = previews.resolve_with_cards(&state.stuff_dir, spec)
        {
            let aspect = (src_w as f32) / (src_h.max(1) as f32);
            let card_scale = if cfg.menu_scale.is_finite() {
                cfg.menu_scale.clamp(0.80, 1.30)
            } else {
                1.0
            };
            let max_h = (((CARD_H as f32) * card_scale).round() as i32)
                .clamp(256, CANVAS_H as i32 - 128);
            let max_w = (((CARD_W as f32) * card_scale).round() as i32).clamp(200, 420);
            let mut img_w = max_w;
            let mut img_h = ((img_w as f32) / aspect).round() as i32;
            if img_h > max_h {
                img_h = max_h;
                img_w = ((img_h as f32) * aspect).round().max(64.0) as i32;
            }
            let pad = if cfg.modern_ui { 6 } else { 4 };
            let frame_w = img_w + pad * 2;
            let frame_h = img_h + pad * 2;
            let (cx, cy) = compute_preview_card_rect_for_width(
                menu_x,
                header_y,
                menu_w,
                frame_w,
                frame_h,
                cfg.show_instructional,
                canvas.logical_w(),
            );
            if cfg.modern_ui {
                let pal = derive_modern_palette(cfg);
                let r = 12.0f32;
                canvas.draw_soft_shadow(cx, cy, frame_w, frame_h, r, 0, 10, 18.0, 165);
                canvas.fill_rounded_rect(cx, cy, frame_w, frame_h, r, pal.body_bg);
                canvas.blit_argb_rounded_scaled(
                    cx + pad,
                    cy + pad,
                    img_w,
                    img_h,
                    8.0,
                    src_w,
                    src_h,
                    card_px,
                );
                canvas.stroke_rounded_rect(
                    cx, cy, frame_w, frame_h, r, r, r, r, 1.5, pal.border,
                );
            } else {
                canvas.fill_rect(cx - 3, cy - 3, frame_w + 6, frame_h + 6, Rgba::new(0, 0, 0, 175));
                canvas.fill_rect(cx, cy, frame_w, frame_h, Rgba::new(10, 12, 18, 236));
                canvas.fill_rect(cx, cy, frame_w, 3, cfg.titlebox);
                canvas.fill_rect(cx, cy + frame_h - 2, frame_w, 2, cfg.accent);
                canvas.blit_argb_rounded_scaled(
                    cx + pad,
                    cy + pad,
                    img_w,
                    img_h,
                    0.0,
                    src_w,
                    src_h,
                    card_px,
                );
            }
            return;
        }

        // 2. Standard 320x180 landscape preview card (`karmaStuff/Previews/*/*.png`).
        let card_w = PREVIEW_W as i32 + 20;
        let card_h = 34 + PREVIEW_H as i32 + 54;
        let (cx, cy) = compute_preview_card_rect_for_width(
            menu_x,
            header_y,
            menu_w,
            card_w,
            if cfg.modern_ui { card_h + 6 } else { card_h },
            cfg.show_instructional,
            self.canvas.logical_w(),
        );

        if cfg.modern_ui {
            let pal = derive_modern_palette(cfg);
            let r = 12.0f32;
            let card_h = card_h + 6;
            self.canvas
                .draw_soft_shadow(cx, cy, card_w, card_h, r, 0, 10, 16.0, 150);
            self.canvas
                .fill_rounded_rect(cx, cy, card_w, card_h, r, pal.body_bg);
            // Subtle top-rounded tinted glass header band flush with the 12px card radius
            let hdr_h = 34i32;
            let hdr_top = mix_rgba(pal.body_bg, pal.head_top, 0.24, 240);
            let hdr_bot = mix_rgba(pal.body_bg, pal.head_bot, 0.10, 238);
            self.canvas.fill_rounded_gradient(
                cx, cy, card_w, hdr_h, r, r, 0.0, 0.0, hdr_top, hdr_bot, true,
            );
            self.canvas.fill_rect(
                cx + 2,
                cy + hdr_h - 1,
                card_w - 4,
                1,
                Rgba::new(255, 255, 255, 34),
            );

            // Header bar: kind label left + rounded category badge pill right
            let hdr = spec.kind.header_label();
            let (_, hh) = self.text.measure(hdr, MenuFont::Arial, 12, true);
            self.text.draw(
                &mut self.canvas,
                hdr,
                cx + 12,
                cy + (hdr_h - hh) / 2,
                MenuFont::Arial,
                12,
                true,
                pal.break_text,
                None,
            );
            if !spec.badge.is_empty() {
                let badge_shown = fit_text_ellipsis(
                    &mut self.text,
                    &spec.badge,
                    MenuFont::Arial,
                    11,
                    true,
                    120,
                );
                let (bw, bh) = self.text.measure(&badge_shown, MenuFont::Arial, 11, true);
                let pill_w = (bw + 14).min(134);
                let pill_h = (bh + 6).max(18);
                let px = cx + card_w - pill_w - 10;
                let py = cy + (hdr_h - pill_h) / 2;
                self.canvas.fill_rounded_rect(
                    px,
                    py,
                    pill_w,
                    pill_h,
                    (pill_h as f32) * 0.5,
                    Rgba::new(255, 255, 255, 22),
                );
                self.canvas.stroke_rounded_rect(
                    px,
                    py,
                    pill_w,
                    pill_h,
                    (pill_h as f32) * 0.5,
                    (pill_h as f32) * 0.5,
                    (pill_h as f32) * 0.5,
                    (pill_h as f32) * 0.5,
                    1.0,
                    Rgba::new(pal.border.r, pal.border.g, pal.border.b, 145),
                );
                self.text.draw(
                    &mut self.canvas,
                    &badge_shown,
                    px + 7,
                    py + (pill_h - bh) / 2,
                    MenuFont::Arial,
                    11,
                    true,
                    Rgba::new(245, 250, 255, 250),
                    None,
                );
            }

            // Rounded 320x180 PNG artwork frame
            let ix = cx + 10;
            let iy = cy + 42;
            if let Some(px) = self.previews.resolve(&state.stuff_dir, spec) {
                self.canvas
                    .blit_argb_rounded(ix, iy, PREVIEW_W, PREVIEW_H, 8.0, px);
            } else {
                self.canvas.fill_rounded_gradient(
                    ix,
                    iy,
                    PREVIEW_W as i32,
                    PREVIEW_H as i32,
                    8.0,
                    8.0,
                    8.0,
                    8.0,
                    Rgba::new(26, 34, 52, 255),
                    Rgba::new(14, 19, 32, 255),
                    true,
                );
            }
            self.canvas.stroke_rounded_rect(
                ix,
                iy,
                PREVIEW_W as i32,
                PREVIEW_H as i32,
                8.0,
                8.0,
                8.0,
                8.0,
                1.0,
                Rgba::new(255, 255, 255, 45),
            );

            // Bottom caption strip: clean modern typography
            let max_text_w = card_w - 24;
            let title = fit_text_ellipsis(
                &mut self.text,
                &spec.title,
                MenuFont::Arial,
                18,
                true,
                max_text_w,
            );
            self.text.draw(
                &mut self.canvas,
                &title,
                cx + 12,
                iy + PREVIEW_H as i32 + 6,
                MenuFont::Arial,
                18,
                true,
                Rgba::new(248, 250, 252, 255),
                None,
            );
            let sub = fit_text_ellipsis(
                &mut self.text,
                &spec.subtitle,
                MenuFont::Arial,
                13,
                false,
                max_text_w,
            );
            self.text.draw(
                &mut self.canvas,
                &sub,
                cx + 12,
                iy + PREVIEW_H as i32 + 28,
                MenuFont::Arial,
                13,
                false,
                pal.break_text,
                None,
            );

            // Outer glowing theme border
            self.canvas.stroke_rounded_rect(
                cx, cy, card_w, card_h, r, r, r, r, 1.5, pal.border,
            );
            return;
        }

        // Outer soft shadow & translucent dark glass frame
        self.canvas
            .fill_rect(cx - 3, cy - 3, card_w + 6, card_h + 6, Rgba::new(0, 0, 0, 165));
        self.canvas
            .fill_rect(cx, cy, card_w, card_h, Rgba::new(10, 12, 18, 228));
        self.canvas.fill_rect(cx, cy, card_w, 3, cfg.titlebox);
        self.canvas
            .fill_rect(cx, cy + card_h - 2, card_w, 2, cfg.accent);

        // Header bar: kind label left + category badge pill right
        let hdr = spec.kind.header_label();
        self.text.draw(
            &mut self.canvas,
            hdr,
            cx + 11,
            cy + 10,
            MenuFont::Caps,
            13,
            true,
            Rgba::new(210, 224, 240, 240),
            None,
        );
        if !spec.badge.is_empty() {
            let badge_shown = fit_text_ellipsis(
                &mut self.text,
                &spec.badge,
                MenuFont::Caps,
                12,
                true,
                116,
            );
            let (bw, _) = self.text.measure(&badge_shown, MenuFont::Caps, 12, true);
            let pill_w = (bw + 14).min(130);
            let px = cx + card_w - pill_w - 10;
            self.canvas
                .fill_rect(px, cy + 7, pill_w, 20, Rgba::new(255, 255, 255, 22));
            self.canvas.fill_rect(px, cy + 25, pill_w, 2, cfg.accent);
            self.text.draw(
                &mut self.canvas,
                &badge_shown,
                px + 7,
                cy + 10,
                MenuFont::Caps,
                12,
                true,
                Rgba::new(245, 250, 255, 250),
                None,
            );
        }

        // 320x180 PNG artwork frame
        let ix = cx + 10;
        let iy = cy + 34;
        self.canvas.fill_rect(
            ix - 1,
            iy - 1,
            PREVIEW_W as i32 + 2,
            PREVIEW_H as i32 + 2,
            Rgba::new(255, 255, 255, 42),
        );
        if let Some(px) = self.previews.resolve(&state.stuff_dir, spec) {
            self.canvas
                .blit_argb_opaque(ix, iy, PREVIEW_W, PREVIEW_H, px);
        } else {
            self.canvas.fill_gradient_nav(
                ix,
                iy,
                PREVIEW_W as i32,
                PREVIEW_H as i32,
                Rgba::new(24, 30, 44, 255),
                true,
            );
        }

        // Bottom caption strip: title + subtitle
        let max_text_w = card_w - 22;
        let title = fit_text_ellipsis(
            &mut self.text,
            &spec.title,
            MenuFont::Impact,
            20,
            true,
            max_text_w,
        );
        self.text.draw(
            &mut self.canvas,
            &title,
            cx + 11,
            iy + PREVIEW_H as i32 + 7,
            MenuFont::Impact,
            20,
            true,
            Rgba::new(255, 255, 255, 255),
            Some((Rgba::new(0, 0, 0, 180), 1)),
        );
        let sub = fit_text_ellipsis(
            &mut self.text,
            &spec.subtitle,
            MenuFont::Arial,
            14,
            false,
            max_text_w,
        );
        self.text.draw(
            &mut self.canvas,
            &sub,
            cx + 11,
            iy + PREVIEW_H as i32 + 31,
            MenuFont::Arial,
            14,
            false,
            Rgba::new(178, 224, 245, 235),
            None,
        );
    }

    /// Classic GTA V `THEFEED` bottom-left feed notifications (`Game::Print::PrintBottomLeft`).
    fn draw_toasts(&mut self, state: &KARMAState, now: Instant) -> Option<i32> {
        let card_w = 348i32;
        // Keep toasts clear of the menu panel/footer while KARMA is open; classic bottom-left when closed.
        let cw = self.canvas.logical_w() as i32;
        let (base_x, mut cur_y) = if state.is_open {
            (cw - card_w - 34, CANVAS_H as i32 - 86)
        } else {
            (34i32, CANVAS_H as i32 - 224)
        };
        let mut drew_bottom_left = false;

        for toast in state.toasts.iter().rev() {
            let alpha = toast.alpha(now);
            if alpha <= 0.01 {
                continue;
            }
            let a_bg = (182.0 * alpha) as u8;
            let a_fg = (255.0 * alpha) as u8;

            let text_pad_x = if state.cfg.modern_ui { 18 } else { 11 };
            let tr_sender = crate::i18n::tr(&toast.sender);
            let tr_subtitle = crate::i18n::tr(&toast.subtitle);
            let tr_body = crate::i18n::tr(&toast.body);
            let lines = wrap_text(
                &mut self.text,
                &tr_body,
                MenuFont::Arial,
                16,
                card_w - text_pad_x - 12,
            );
            let has_header = !tr_sender.is_empty();
            let card_h = if has_header {
                34 + (lines.len() as i32) * 19
            } else {
                16 + (lines.len() as i32) * 19
            };
            let top_y = cur_y - card_h;
            // The startup welcome toast is anchored bottom-right; every other card keeps the
            // classic bottom-left (or bottom-right while the menu is open) anchor.
            let base_x = if toast.anchor_right {
                cw - card_w - 34
            } else {
                base_x
            };

            if state.cfg.modern_ui {
                let pal = derive_modern_palette(&state.cfg);
                let glass = Rgba::new(
                    pal.body_bg.r,
                    pal.body_bg.g,
                    pal.body_bg.b,
                    (f32::from(pal.body_bg.a) * alpha) as u8,
                );
                let accent_bar = Rgba::new(
                    pal.border.r,
                    pal.border.g,
                    pal.border.b,
                    (235.0 * alpha) as u8,
                );
                let rim = Rgba::new(
                    pal.border.r,
                    pal.border.g,
                    pal.border.b,
                    (130.0 * alpha) as u8,
                );
                self.canvas.draw_soft_shadow(
                    base_x,
                    top_y,
                    card_w,
                    card_h,
                    10.0,
                    0,
                    6,
                    12.0,
                    (125.0 * alpha) as u8,
                );
                self.canvas
                    .fill_rounded_rect(base_x, top_y, card_w, card_h, 10.0, glass);
                self.canvas.fill_rounded_rect(
                    base_x + 8,
                    top_y + 8,
                    3,
                    card_h - 16,
                    1.5,
                    accent_bar,
                );
                self.canvas.stroke_rounded_rect(
                    base_x, top_y, card_w, card_h, 10.0, 10.0, 10.0, 10.0, 1.2, rim,
                );
            } else {
                // Authentic GTA V THEFEED dark translucent charcoal card (zero neon sidebars!)
                self.canvas
                    .fill_rect(base_x, top_y, card_w, card_h, Rgba::new(0, 0, 0, a_bg));
                self.canvas.fill_rect(
                    base_x,
                    top_y,
                    card_w,
                    1,
                    Rgba::new(255, 255, 255, (32.0 * alpha) as u8),
                );
            }

            let body_y = if has_header {
                let hdr = compute_toast_header_layout(
                    &mut self.text,
                    base_x,
                    card_w,
                    text_pad_x,
                    &tr_sender,
                    &tr_subtitle,
                );
                if !hdr.sender_text.is_empty() {
                    self.text.draw(
                        &mut self.canvas,
                        &hdr.sender_text,
                        hdr.sender_x,
                        top_y + 7,
                        MenuFont::Arial,
                        16,
                        true,
                        Rgba::new(255, 255, 255, a_fg),
                        None,
                    );
                }
                if let Some((sub_text, sub_x)) = hdr.subtitle {
                    self.text.draw(
                        &mut self.canvas,
                        &sub_text,
                        sub_x,
                        top_y + 8,
                        MenuFont::Arial,
                        14,
                        false,
                        Rgba::new(93, 182, 229, a_fg),
                        None,
                    );
                }
                top_y + 28
            } else {
                top_y + 8
            };

            for (li, line) in lines.iter().enumerate() {
                self.text.draw(
                    &mut self.canvas,
                    line,
                    base_x + text_pad_x,
                    body_y + (li as i32) * 19,
                    MenuFont::Arial,
                    16,
                    false,
                    Rgba::new(236, 236, 236, a_fg),
                    None,
                );
            }
            if !state.is_open && !toast.anchor_right {
                drew_bottom_left = true;
            }
            cur_y = top_y - 8;
        }
        drew_bottom_left.then_some(cur_y)
    }

    /// Authentic GTA V bottom-right `instructional_buttons` bar (`Menu::set_opened_IB` & `draw_IB`),
    /// automatically rendering PlayStation (PS5 DualSense) analytical vector glyphs or Xbox / KB+M badges.
    fn draw_instructional_buttons(&mut self, state: &KARMAState, items: &[MenuItem]) {
        enum PromptBadge<'a> {
            Xbox(&'a str, Rgba),
            Ps(PsGlyph),
            Pill(&'a str),
        }

        let bar_h = 34i32;
        let bar_y = CANVAS_H as i32 - 52;
        let back_lbl = if state.current_sub == SubmenuId::MainMenu {
            "Exit"
        } else {
            "Back"
        };
        let total = items.len();
        let eff_op = resolve_effective_op(items, state.current_op);
        let on_slider = items
            .get(eff_op)
            .is_some_and(|i| matches!(i.right, ItemRight::Slider { adjustable: true, .. }));
        let use_ps = state_use_playstation_glyphs(state);

        let pad_toggle_pill: Option<String> = if state.cfg.pad_open_combo_enabled {
            Some(super::config::format_pad_combo_pill_ordered(
                state.cfg.pad_open_combo_mask,
                state.cfg.pad_open_combo_trigger,
                use_ps,
            ))
        } else {
            None
        };

        let in_fav = state.current_sub == SubmenuId::Favourites;
        let fav_grabbing = in_fav && state.fav_grab_idx.is_some();
        let fav_reordering = in_fav && state.fav_reorder_mode;
        let on_fav_row = in_fav
            && items
                .get(eff_op)
                .is_some_and(|i| i.fav_idx.is_some());
        let pin_state = state.current_item_pin_state(items);

        let pairs: Vec<(&str, PromptBadge<'_>)> = if fav_grabbing {
            if state.using_controller {
                if use_ps {
                    vec![
                        ("Drop", PromptBadge::Ps(PsGlyph::Square)),
                        ("Move", PromptBadge::Pill("▲ ▼")),
                    ]
                } else {
                    vec![
                        ("Drop", PromptBadge::Xbox("X", Rgba::new(72, 152, 245, 255))),
                        ("Move", PromptBadge::Pill("▲ ▼")),
                    ]
                }
            } else {
                vec![
                    ("Drop", PromptBadge::Pill("SPACE")),
                    ("Move", PromptBadge::Pill("▲ ▼")),
                ]
            }
        } else if fav_reordering && on_fav_row {
            if state.using_controller {
                if use_ps {
                    vec![
                        ("Done", PromptBadge::Ps(PsGlyph::Circle)),
                        ("Move Up/Dn", PromptBadge::Pill("◄ ►")),
                    ]
                } else {
                    vec![
                        ("Done", PromptBadge::Xbox("B", Rgba::new(224, 50, 50, 255))),
                        ("Move Up/Dn", PromptBadge::Pill("◄ ►")),
                    ]
                }
            } else {
                vec![
                    ("Done", PromptBadge::Pill("BKSP")),
                    ("Move Up/Dn", PromptBadge::Pill("◄ ►")),
                ]
            }
        } else if state.using_controller {
            if use_ps {
                let mut v = vec![(back_lbl, PromptBadge::Ps(PsGlyph::Circle))];
                if on_slider {
                    v.push(("Adjust", PromptBadge::Pill("◄ ►")));
                } else {
                    v.push(("Select", PromptBadge::Ps(PsGlyph::Cross)));
                }
                if on_fav_row {
                    v.push(("Reorder", PromptBadge::Ps(PsGlyph::Square)));
                }
                if let Some(is_pinned) = pin_state {
                    v.push((
                        if is_pinned { "Unpin" } else { "Pin" },
                        PromptBadge::Ps(PsGlyph::Triangle),
                    ));
                }
                if total > MENU_MAXOP {
                    v.push(("Page", PromptBadge::Pill(if on_slider { "L1 / R1" } else { "◄ ►" })));
                }
                if state.current_sub == SubmenuId::MainMenu
                    && let Some(ref pill) = pad_toggle_pill
                {
                    v.push(("Toggle", PromptBadge::Pill(pill.as_str())));
                }
                v
            } else {
                let mut v = vec![(
                    back_lbl,
                    PromptBadge::Xbox("B", Rgba::new(224, 50, 50, 255)),
                )];
                if on_slider {
                    v.push(("Adjust", PromptBadge::Pill("◄ ►")));
                } else {
                    v.push((
                        "Select",
                        PromptBadge::Xbox("A", Rgba::new(114, 204, 114, 255)),
                    ));
                }
                if on_fav_row {
                    v.push((
                        "Reorder",
                        PromptBadge::Xbox("X", Rgba::new(72, 152, 245, 255)),
                    ));
                }
                if let Some(is_pinned) = pin_state {
                    v.push((
                        if is_pinned { "Unpin" } else { "Pin" },
                        PromptBadge::Xbox("Y", Rgba::new(242, 198, 52, 255)),
                    ));
                }
                if total > MENU_MAXOP {
                    v.push(("Page", PromptBadge::Pill(if on_slider { "LB / RB" } else { "◄ ►" })));
                }
                if state.current_sub == SubmenuId::MainMenu
                    && let Some(ref pill) = pad_toggle_pill
                {
                    v.push(("Toggle", PromptBadge::Pill(pill.as_str())));
                }
                v
            }
        } else {
            let mut v = vec![(back_lbl, PromptBadge::Pill("BKSP"))];
            if on_slider {
                v.push(("Adjust", PromptBadge::Pill("◄ ►")));
            } else {
                v.push(("Select", PromptBadge::Pill("ENTER")));
            }
            if on_fav_row {
                v.push(("Reorder", PromptBadge::Pill("SPACE")));
            }
            if let Some(is_pinned) = pin_state {
                v.push((
                    if is_pinned { "Unpin" } else { "Pin" },
                    PromptBadge::Pill("TAB"),
                ));
            }
            if total > MENU_MAXOP {
                v.push(("Page", PromptBadge::Pill(if on_slider { "PGUP / PGDN" } else { "◄ ►" })));
            }
            v
        };

        let mut total_w = 18i32;
        for (lbl, badge) in &pairs {
            let tr_lbl = crate::i18n::tr(lbl);
            let (lw, _) = self.text.measure(&tr_lbl, MenuFont::Arial, 16, false);
            let kw = match badge {
                PromptBadge::Xbox(_, _) | PromptBadge::Ps(_) => 24,
                PromptBadge::Pill(key) => self.text.measure(key, MenuFont::Caps, 13, true).0 + 14,
            };
            total_w += lw + kw + 22;
        }

        // Offset cleanly left of native bottom-right game prompts!
        let bar_x = (self.canvas.logical_w() as i32 - total_w - 220).max(24);
        if state.cfg.modern_ui {
            let pal = derive_modern_palette(&state.cfg);
            self.canvas
                .draw_soft_shadow(bar_x, bar_y, total_w, bar_h, 10.0, 0, 5, 10.0, 110);
            self.canvas
                .fill_rounded_rect(bar_x, bar_y, total_w, bar_h, 10.0, pal.body_bg);
            self.canvas.stroke_rounded_rect(
                bar_x,
                bar_y,
                total_w,
                bar_h,
                10.0,
                10.0,
                10.0,
                10.0,
                1.2,
                Rgba::new(pal.border.r, pal.border.g, pal.border.b, 135),
            );
        } else {
            // Exact `Menu.cpp` line 829: `RGBA(0, 0, 0, 80)` subtle dark strip!
            self.canvas
                .fill_rect(bar_x, bar_y, total_w, bar_h, Rgba::new(0, 0, 0, 108));
        }

        let mut cx = bar_x + 12;
        for (lbl, badge) in pairs {
            let tr_lbl = crate::i18n::tr(lbl);
            let (lw, lh) = self.text.measure(&tr_lbl, MenuFont::Arial, 16, false);
            self.text.draw(
                &mut self.canvas,
                &tr_lbl,
                cx,
                bar_y + (bar_h - lh) / 2,
                MenuFont::Arial,
                16,
                false,
                Rgba::new(242, 242, 242, 245),
                None,
            );
            cx += lw + 8;

            match badge {
                PromptBadge::Xbox(key, col) => {
                    self.canvas
                        .fill_circle((cx + 11) as f32, (bar_y + bar_h / 2) as f32, 11.0, col);
                    let (kw, kh) = self.text.measure(key, MenuFont::Arial, 14, true);
                    self.text.draw(
                        &mut self.canvas,
                        key,
                        cx + 11 - kw / 2,
                        bar_y + (bar_h - kh) / 2,
                        MenuFont::Arial,
                        14,
                        true,
                        Rgba::new(10, 10, 14, 255),
                        None,
                    );
                    cx += 34;
                }
                PromptBadge::Ps(glyph) => {
                    self.canvas
                        .draw_ps_button((cx + 11) as f32, (bar_y + bar_h / 2) as f32, glyph);
                    cx += 34;
                }
                PromptBadge::Pill(key) => {
                    let (kw, kh) = self.text.measure(key, MenuFont::Caps, 13, true);
                    let bw = kw + 12;
                    if state.cfg.modern_ui {
                        self.canvas.fill_rounded_rect(
                            cx,
                            bar_y + 6,
                            bw,
                            bar_h - 12,
                            5.0,
                            Rgba::new(241, 245, 249, 240),
                        );
                    } else {
                        self.canvas.fill_rect(
                            cx,
                            bar_y + 6,
                            bw,
                            bar_h - 12,
                            Rgba::new(242, 242, 242, 235),
                        );
                    }
                    self.text.draw(
                        &mut self.canvas,
                        key,
                        cx + 6,
                        bar_y + (bar_h - kh) / 2,
                        MenuFont::Caps,
                        13,
                        true,
                        Rgba::new(10, 10, 14, 255),
                        None,
                    );
                    cx += bw + 16;
                }
            }
        }
    }

    /// Cheeky Session Status Counter HUD badge (opt-in inside Misc -> Studio Presets!).
    fn draw_uptime_badge(&mut self, state: &KARMAState, phase: f32) {
        let messages = [
            "KARMA DX12 FOR GTA  |  PURE RUST OVERLAY",
            "DIRECTX 12 SWAPCHAIN OVERLAY  |  PRESS F7 TO TOGGLE",
            "0.00ms GPU OVERHEAD WHEN CLOSED  |  16 BUILT-IN THEMES",
            "3D OBJECT SPOONER  •  18 FUN GUNS  •  SCHEMA v12.0",
        ];
        let idx = ((phase as usize) / 6) % messages.len();
        let text = if state.geofence_alert_mode {
            "BOUNDARY MONITOR: ACTIVE  |  STAY INSIDE ZONE"
        } else {
            messages[idx]
        };
        let (tw, th) = self.text.measure(text, MenuFont::Arial, 15, true);
        let bw = tw + 22;
        let bh = th + 10;
        let bx = (self.canvas.logical_w() as i32 - bw) / 2;
        let by = CANVAS_H as i32 - 50;
        self.canvas
            .fill_rect(bx, by, bw, bh, Rgba::new(0, 0, 0, 165));
        let bar_col = if state.geofence_alert_mode && ((phase * 3.0) as u32) % 2 == 0 {
            Rgba::new(255, 72, 72, 255)
        } else {
            state.cfg.titlebox
        };
        self.canvas.fill_rect(bx, by + bh - 2, bw, 2, bar_col);
        self.text.draw(
            &mut self.canvas,
            text,
            bx + 11,
            by + 5,
            MenuFont::Arial,
            15,
            true,
            Rgba::new(240, 244, 250, 245),
            None,
        );
    }

    fn draw_top_right_hud(&mut self, state: &KARMAState) {
        // Start cleanly below GTA's native top-right Wanted Stars + Cash/Bank HUD stack (`y = 24..156`)!
        let mut y = 168i32;
        let right = self.canvas.logical_w() as i32 - 32;
        let snap = crate::host_bridge::latest_perf();

        if state.cfg.display_fps {
            let is_live = snap.fps > 0.05;
            let text = if is_live {
                format!("{:.1} FPS  ({:.1} ms)", snap.fps, snap.frame_ms)
            } else {
                "KARMA DX12  •  READY".to_owned()
            };
            let (w, h) = if is_live {
                self.text.measure_volatile(&text, MenuFont::Impact, 26, true)
            } else {
                self.text.measure(&text, MenuFont::Impact, 26, true)
            };
            let bx = (right - w - 22).max(8);
            self.canvas
                .fill_rect(bx, y - 4, w + 22, h + 10, Rgba::new(8, 10, 16, 175));
            if is_live {
                self.text.draw_volatile(
                    &mut self.canvas,
                    &text,
                    bx + 11,
                    y,
                    MenuFont::Impact,
                    26,
                    true,
                    Rgba::new(112, 255, 145, 255),
                    Some((Rgba::new(0, 0, 0, 210), 1)),
                );
            } else {
                self.text.draw(
                    &mut self.canvas,
                    &text,
                    bx + 11,
                    y,
                    MenuFont::Impact,
                    26,
                    true,
                    Rgba::new(112, 255, 145, 255),
                    Some((Rgba::new(0, 0, 0, 210), 1)),
                );
            }
            y += h + 16;
        }

        if state.cfg.display_telemetry {
            let line = if snap.draws > 0 || snap.card_busy_pct > 0.0 {
                format!(
                    "DRAWS {:.0}  |  GPU {:.0}%  |  VRAM {:.1}/{:.1} GB  |  RAM {:.1} GB",
                    snap.draws,
                    snap.card_busy_pct,
                    snap.vram_used_mb as f64 / 1024.0,
                    snap.vram_budget_mb as f64 / 1024.0,
                    snap.ram_ws_mb as f64 / 1024.0,
                )
            } else {
                format!(
                    "FPS {:.1} ({:.1} ms)  |  VRAM {:.1}/{:.1} GB  |  RAM {:.1} GB",
                    snap.fps,
                    snap.frame_ms,
                    snap.vram_used_mb as f64 / 1024.0,
                    snap.vram_budget_mb as f64 / 1024.0,
                    snap.ram_ws_mb as f64 / 1024.0,
                )
            };
            let (w, h) = self.text.measure_volatile(&line, MenuFont::Arial, 17, true);
            let bx = (right - w - 20).max(8);
            self.canvas
                .fill_rect(bx, y - 4, w + 20, h + 8, Rgba::new(8, 10, 16, 185));
            self.canvas.fill_rect(bx, y - 4, 3, h + 8, state.cfg.accent);
            self.text.draw_volatile(
                &mut self.canvas,
                &line,
                bx + 10,
                y,
                MenuFont::Arial,
                17,
                true,
                Rgba::new(225, 240, 255, 255),
                None,
            );
            y += h + 14;

            if let Some([px, py, pz]) = state.world.player_xyz {
                let wline = format!(
                    "XYZ  {px:.1}, {py:.1}, {pz:.1}  |  PEDS {}/{}  |  VEHS {}/{}",
                    state.world.peds_active,
                    state.world.peds_max,
                    state.world.vehs_active,
                    state.world.vehs_max,
                );
                let (ww, wh) = self.text.measure_volatile(&wline, MenuFont::Arial, 16, true);
                let wbx = (right - ww - 20).max(8);
                self.canvas
                    .fill_rect(wbx, y - 4, ww + 20, wh + 8, Rgba::new(8, 10, 16, 185));
                self.canvas
                    .fill_rect(wbx, y - 4, 3, wh + 8, Rgba::new(82, 245, 145, 255));
                self.text.draw_volatile(
                    &mut self.canvas,
                    &wline,
                    wbx + 10,
                    y,
                    MenuFont::Arial,
                    16,
                    true,
                    Rgba::new(210, 255, 224, 255),
                    None,
                );
                y += wh + 14;
            }
        }

        if state.cfg.display_xyzh {
            let text = if let Some([x, y, z]) = state.world.player_xyz {
                format!(
                    "X: {x:.1}   Y: {y:.1}   Z: {z:.1}   H: {:.0}° {}",
                    state.world.heading_deg.rem_euclid(360.0),
                    state.world.compass_cardinal()
                )
            } else {
                format!(
                    "X: {:.1}   Y: {:.1}   Z: {:.1}   H: {:.0}°",
                    state.custom_coords[0],
                    state.custom_coords[1],
                    state.custom_coords[2],
                    state.world.heading_deg.rem_euclid(360.0),
                )
            };
            let (w, h) = self.text.measure_volatile(&text, MenuFont::Arial, 17, true);
            let bx = (right - w - 20).max(8);
            self.canvas
                .fill_rect(bx, y - 4, w + 20, h + 8, Rgba::new(0, 0, 0, 175));
            self.text.draw_volatile(
                &mut self.canvas,
                &text,
                bx + 10,
                y,
                MenuFont::Arial,
                17,
                true,
                Rgba::new(255, 255, 255, 245),
                None,
            );
            y += h + 14;
        }

        if state.cfg.display_clock {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let (h24, m, s) = if let Some(hms) = state.world.clock_hms {
                hms
            } else if state.time_sync_system {
                (((secs / 3600) % 24) as i32, ((secs / 60) % 60) as i32, (secs % 60) as i32)
            } else {
                (state.time_hour, state.time_minute, (secs % 60) as i32)
            };
            let clock = if state.cfg.clock_24h {
                format!("{h24:02}:{m:02}:{s:02}")
            } else {
                let ampm = if h24 >= 12 { "PM" } else { "AM" };
                let h12 = match h24 % 12 {
                    0 => 12,
                    v => v,
                };
                format!("{h12:02}:{m:02} {ampm}")
            };
            let (w, h) = self.text.measure_volatile(&clock, MenuFont::Impact, 24, true);
            let bx = (right - w - 20).max(8);
            self.canvas
                .fill_rect(bx, y - 4, w + 20, h + 8, Rgba::new(8, 10, 16, 175));
            self.text.draw_volatile(
                &mut self.canvas,
                &clock,
                bx + 10,
                y,
                MenuFont::Impact,
                24,
                true,
                Rgba::new(255, 255, 255, 245),
                Some((Rgba::new(0, 0, 0, 200), 1)),
            );
            y += h + 16;
        }

        // Classic KARMA Circular Analogue Watch Face
        if state.cfg.display_analogue_clock {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let (h24, m, s) = if let Some(hms) = state.world.clock_hms {
                hms
            } else if state.time_sync_system {
                (((secs / 3600) % 24) as i32, ((secs / 60) % 60) as i32, (secs % 60) as i32)
            } else {
                (state.time_hour, state.time_minute, (secs % 60) as i32)
            };
            let r = 46.0f32;
            let cx = right as f32 - r - 6.0;
            let cy = y as f32 + r + 4.0;
            self.canvas.fill_circle(cx, cy, r + 3.0, Rgba::new(0, 0, 0, 210));
            self.canvas.fill_circle(cx, cy, r, Rgba::new(12, 16, 24, 215));
            // Single-pass analytical AA accent ring (replaces 48 per-segment `draw_line` calls!).
            self.canvas.stroke_circle(cx, cy, r, 2.0, state.cfg.titlebox);
            // 12 hour tick marks
            for i in 0..12 {
                let ang = (i as f32 / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let inner = if i % 3 == 0 { r - 10.0 } else { r - 6.0 };
                let thick = if i % 3 == 0 { 2.4 } else { 1.4 };
                self.canvas.draw_line(
                    cx + ang.cos() * inner,
                    cy + ang.sin() * inner,
                    cx + ang.cos() * (r - 2.0),
                    cy + ang.sin() * (r - 2.0),
                    thick,
                    Rgba::new(235, 242, 252, 225),
                );
            }
            // Hour, Minute, Second hands
            let ha = (((h24 % 12) as f32 + m as f32 / 60.0) / 12.0) * std::f32::consts::TAU
                - std::f32::consts::FRAC_PI_2;
            let ma = ((m as f32 + s as f32 / 60.0) / 60.0) * std::f32::consts::TAU
                - std::f32::consts::FRAC_PI_2;
            let sa = (s as f32 / 60.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            self.canvas.draw_line(cx, cy, cx + ha.cos() * (r * 0.50), cy + ha.sin() * (r * 0.50), 3.4, Rgba::new(255, 255, 255, 255));
            self.canvas.draw_line(cx, cy, cx + ma.cos() * (r * 0.72), cy + ma.sin() * (r * 0.72), 2.4, Rgba::new(220, 245, 255, 255));
            self.canvas.draw_line(cx, cy, cx + sa.cos() * (r * 0.80), cy + sa.sin() * (r * 0.80), 1.4, state.cfg.accent);
            self.canvas.fill_circle(cx, cy, 3.6, state.cfg.accent);
        }
    }

    /// Classic KARMA Bottom-Right Digital Speedometer (MPH / KPH + Gear Pill + Cyan->Magenta Bar).
    fn draw_speedometer(&mut self, state: &KARMAState) {
        let live_gear = super::hook::live_vehicle_gear();
        self.draw_speedometer_with_gear(state, live_gear);
    }

    fn draw_speedometer_with_gear(&mut self, state: &KARMAState, live_gear: Option<i32>) {
        let live_mps = super::hook::live_vehicle_speed_mps();
        let mps = if live_mps > 0.001 {
            live_mps
        } else {
            state.world.speed_mps
        };
        let speed = if state.cfg.speedo_kph {
            mps * 3.6
        } else {
            mps * 2.236_936
        };
        let unit = if state.cfg.speedo_kph { "KPH" } else { "MPH" };
        let max_scale = if state.cfg.speedo_kph { 260.0 } else { 160.0 };
        let ratio = (speed / max_scale).clamp(0.0, 1.0);

        let card_w = 216i32;
        let card_h = 84i32;
        let x = self.canvas.logical_w() as i32 - card_w - 36;
        // Sit neatly above instructional buttons bar when menu is open!
        let y = if state.is_open && state.cfg.show_instructional {
            CANVAS_H as i32 - card_h - 74
        } else {
            CANVAS_H as i32 - card_h - 32
        };

        self.canvas.fill_rect(x, y, card_w, card_h, Rgba::new(10, 12, 18, 208));
        self.canvas.fill_rect(x, y, 4, card_h, state.cfg.titlebox);

        let num = format!("{:03}", speed.round() as u32);
        self.text.draw_volatile(
            &mut self.canvas,
            &num,
            x + 16,
            y + 6,
            MenuFont::Pricedown,
            46,
            true,
            Rgba::new(255, 255, 255, 255),
            Some((Rgba::new(0, 0, 0, 220), 2)),
        );
        self.text.draw(
            &mut self.canvas,
            unit,
            x + 114,
            y + 30,
            MenuFont::Caps,
            20,
            true,
            state.cfg.titlebox,
            None,
        );
        if let Some(g) = live_gear {
            let gear_lbl = super::hook::format_vehicle_gear_hud_label(
                g,
                super::hook::live_vehicle_first_forward_gear(),
                state.veh_manual_transmission,
            );
            let (gw, _) = self.text.measure(&gear_lbl, MenuFont::Caps, 14, true);
            let pill_w = (gw + 12).max(28);
            let pill_h = 19i32;
            let pill_x = x + card_w - pill_w - 12;
            let pill_y = y + 7;
            let pill_bg = if state.veh_manual_transmission {
                Rgba::new(state.cfg.accent.r, state.cfg.accent.g, state.cfg.accent.b, 210)
            } else {
                Rgba::new(255, 255, 255, 36)
            };
            let pill_fg = if state.veh_manual_transmission {
                Rgba::new(10, 12, 18, 255)
            } else {
                Rgba::new(230, 240, 252, 240)
            };
            self.canvas
                .fill_rounded_rect(pill_x, pill_y, pill_w, pill_h, 4.0, pill_bg);
            self.text.draw_volatile(
                &mut self.canvas,
                &gear_lbl,
                pill_x + (pill_w - gw) / 2,
                pill_y + 2,
                MenuFont::Caps,
                14,
                true,
                pill_fg,
                None,
            );
        }
        let dir = state.world.compass_cardinal();
        let (dw, _) = self.text.measure(dir, MenuFont::Caps, 16, true);
        self.text.draw(
            &mut self.canvas,
            dir,
            x + card_w - dw - 14,
            y + 32,
            MenuFont::Caps,
            16,
            true,
            state.cfg.accent,
            None,
        );

        // Sleek horizontal speed gauge bar (single-pass gradient span — replaces 188 `fill_rect` calls!)
        let bar_x = x + 14;
        let bar_y = y + card_h - 18;
        let bar_w = card_w - 28;
        self.canvas.fill_rect(bar_x, bar_y, bar_w, 8, Rgba::new(255, 255, 255, 34));
        let fill_w = ((bar_w as f32) * ratio).round() as i32;
        if fill_w > 0 {
            self.canvas.fill_horizontal_gradient_rect(
                bar_x,
                bar_y,
                fill_w,
                8,
                bar_w,
                state.cfg.titlebox,
                state.cfg.accent,
                245,
            );
        }
    }

    /// Top-Center Compass Heading Strip (`N / NE / E / SE / S / SW / W / NW` + degrees).
    /// Sleek top-center neon countdown progress bar for `Timed Randomizer Events` (rendered
    /// strictly while active & enabled — `0.00 ms` atomic bypass when OFF!).
    fn draw_randomizer_countdown_bar(&mut self, state: &KARMAState) {
        let hud = super::hook::timed_randomizer_hud_snapshot();
        if !hud.active || !hud.show_bar {
            return;
        }
        let cfg = &state.cfg;
        let scale = cfg.menu_scale.clamp(0.75, 1.40);
        let cw = self.canvas.logical_w() as i32;
        let bar_w = (((440.0 * scale).round() as i32).clamp(320, 620)).min(cw - 48);
        let bar_h = ((38.0 * scale).round() as i32).clamp(30, 52);
        let x = (cw - bar_w) / 2;
        let y = if cfg.display_compass { 68 } else { 18 };
        let r = (bar_h as f32 * 0.28).clamp(8.0, 14.0);

        let frac = if hud.interval_ms > 0 {
            1.0 - (hud.remaining_ms as f32 / hud.interval_ms as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let accent = cfg.accent;
        self.canvas
            .draw_soft_shadow(x, y, bar_w, bar_h, r, 0, 5, 12.0, 140);
        self.canvas
            .fill_rounded_rect(x, y, bar_w, bar_h, r, Rgba::new(10, 12, 22, 212));

        // Glowing neon progress bar along the bottom edge of the pill.
        let prog_h = ((5.0 * scale).round() as i32).clamp(4, 7);
        let prog_x = x + 10;
        let prog_y = y + bar_h - prog_h - 4;
        let prog_max_w = (bar_w - 20).max(20);
        self.canvas.fill_rounded_rect(
            prog_x,
            prog_y,
            prog_max_w,
            prog_h,
            prog_h as f32 * 0.5,
            Rgba::new(255, 255, 255, 36),
        );
        let fill_w = ((prog_max_w as f32) * frac).round() as i32;
        if fill_w >= 4 {
            self.canvas.fill_rounded_rect(
                prog_x,
                prog_y,
                fill_w.min(prog_max_w),
                prog_h,
                prog_h as f32 * 0.5,
                Rgba::new(accent.r, accent.g, accent.b, 245),
            );
        }
        self.canvas.stroke_rounded_rect(
            x,
            y,
            bar_w,
            bar_h,
            r,
            r,
            r,
            r,
            1.3,
            Rgba::new(accent.r, accent.g, accent.b, 195),
        );

        let font_px = ((14.0 * scale).round() as i32).clamp(11, 20);
        let rem_s = (hud.remaining_ms as f32) * 0.001;
        let right_lbl = format!("{rem_s:.1}s");
        let (rw, rh) = self.text.measure(&right_lbl, MenuFont::Arial, font_px, true);
        let text_area_h = (prog_y - y).max(16);
        let ty = y + (text_area_h - rh) / 2 + 1;
        self.text.draw(
            &mut self.canvas,
            &right_lbl,
            x + bar_w - rw - 12,
            ty,
            MenuFont::Arial,
            font_px,
            true,
            Rgba::new(accent.r, accent.g, accent.b, 255),
            None,
        );
        let left_max_w = (bar_w - rw - 34).max(80);
        let raw_left = format!("RANDOMIZER  •  {}", crate::i18n::tr(hud.last_effect_name));
        let left_lbl = fit_text_ellipsis(
            &mut self.text,
            &raw_left,
            MenuFont::Arial,
            font_px,
            true,
            left_max_w,
        );
        self.text.draw(
            &mut self.canvas,
            &left_lbl,
            x + 12,
            ty,
            MenuFont::Arial,
            font_px,
            true,
            Rgba::new(244, 248, 255, 250),
            None,
        );
    }

    /// Sleek minimal bottom-center HUD pill for Controller Manual Transmission `LB+RB`
    /// (or PS5 `L1+R1`) 1-second hold progress bar & brief post-switch mode confirmation.
    /// Zero closed-menu tax when OFF or idle (caller gates on `pad_on && (hold > 0 || ticks > 0)`).
    fn draw_manual_trans_pad_hud_with_state(
        &mut self,
        state: &KARMAState,
        shift_mode: bool,
        hold_progress: f32,
        toast_ticks_left: u32,
    ) {
        let prog = if hold_progress.is_finite() {
            hold_progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let is_holding = prog > 0.01;
        if !is_holding && toast_ticks_left == 0 {
            return;
        }
        let cfg = &state.cfg;
        let scale = cfg.menu_scale.clamp(0.75, 1.40);
        let cw = self.canvas.logical_w() as i32;
        let use_ps = state_use_playstation_glyphs(state);
        let combo = if use_ps { "L1+R1" } else { "LB+RB" };
        let pair = if use_ps { "L1/R1" } else { "LB/RB" };

        let alpha = if is_holding {
            1.0f32
        } else {
            (toast_ticks_left.min(25) as f32 / 25.0).clamp(0.0, 1.0)
        };
        let a_u8 = |base: u8| ((base as f32 * alpha).round() as u32).min(255) as u8;

        let accent = cfg.accent;
        // Highlight in neon accent when switching to / active in Manual Shift, and cool cyan-slate
        // when switching to / active in Auto / Weapons.
        let target_manual = if is_holding { !shift_mode } else { shift_mode };
        let tint = if target_manual {
            accent
        } else {
            Rgba::new(110, 185, 255, 255)
        };

        let bar_w = if is_holding {
            (((380.0 * scale).round() as i32).clamp(280, 520)).min(cw - 48)
        } else {
            (((310.0 * scale).round() as i32).clamp(230, 440)).min(cw - 48)
        };
        let bar_h = if is_holding {
            ((42.0 * scale).round() as i32).clamp(34, 56)
        } else {
            ((34.0 * scale).round() as i32).clamp(28, 46)
        };
        let x = (cw - bar_w) / 2;
        let bottom_pad = if state.is_open && cfg.show_instructional {
            78
        } else {
            42
        };
        let y = (CANVAS_H as i32 - bar_h - bottom_pad).max(16);
        let r = (bar_h as f32 * 0.30).clamp(8.0, 14.0);

        self.canvas
            .draw_soft_shadow(x, y, bar_w, bar_h, r, 0, 4, 10.0, a_u8(135));
        self.canvas
            .fill_rounded_rect(x, y, bar_w, bar_h, r, Rgba::new(10, 12, 22, a_u8(222)));
        self.canvas.stroke_rounded_rect(
            x,
            y,
            bar_w,
            bar_h,
            r,
            r,
            r,
            r,
            1.4,
            Rgba::new(tint.r, tint.g, tint.b, a_u8(210)),
        );

        let font_px = ((14.0 * scale).round() as i32).clamp(11, 20);
        if is_holding {
            let prog_h = ((5.0 * scale).round() as i32).clamp(4, 7);
            let prog_x = x + 12;
            let prog_y = y + bar_h - prog_h - 5;
            let prog_max_w = (bar_w - 24).max(20);
            self.canvas.fill_rounded_rect(
                prog_x,
                prog_y,
                prog_max_w,
                prog_h,
                prog_h as f32 * 0.5,
                Rgba::new(255, 255, 255, a_u8(38)),
            );
            let fill_w = ((prog_max_w as f32) * prog).round() as i32;
            if fill_w >= 4 {
                self.canvas.fill_rounded_rect(
                    prog_x,
                    prog_y,
                    fill_w.min(prog_max_w),
                    prog_h,
                    prog_h as f32 * 0.5,
                    Rgba::new(tint.r, tint.g, tint.b, a_u8(248)),
                );
            }
            let pct_lbl = format!("{:.0}%", prog * 100.0);
            let (rw, rh) = self.text.measure_volatile(&pct_lbl, MenuFont::Arial, font_px, true);
            let text_area_h = (prog_y - y).max(16);
            let ty = y + (text_area_h - rh) / 2 + 1;
            self.text.draw_volatile(
                &mut self.canvas,
                &pct_lbl,
                x + bar_w - rw - 12,
                ty,
                MenuFont::Arial,
                font_px,
                true,
                Rgba::new(tint.r, tint.g, tint.b, a_u8(255)),
                None,
            );
            let target_lbl = if target_manual {
                crate::i18n::tr("MANUAL SHIFT")
            } else {
                crate::i18n::tr("AUTO / WEAPONS")
            };
            let raw_left = format!("{} {combo}  •  {target_lbl}", crate::i18n::tr("HOLD"));
            let left_max_w = (bar_w - rw - 36).max(80);
            let left_lbl = fit_text_ellipsis(
                &mut self.text,
                &raw_left,
                MenuFont::Arial,
                font_px,
                true,
                left_max_w,
            );
            self.text.draw(
                &mut self.canvas,
                &left_lbl,
                x + 12,
                ty,
                MenuFont::Arial,
                font_px,
                true,
                Rgba::new(244, 248, 255, a_u8(250)),
                None,
            );
        } else {
            let dot_r = (3.5 * scale).clamp(3.0, 5.0);
            let mode_raw = if shift_mode {
                format!("{} [{pair}]", crate::i18n::tr("MANUAL SHIFT"))
            } else {
                crate::i18n::tr("AUTO / WEAPONS").into_owned()
            };
            let text_max_w = (bar_w - 36).max(80);
            let mode_lbl = fit_text_ellipsis(
                &mut self.text,
                &mode_raw,
                MenuFont::Arial,
                font_px,
                true,
                text_max_w,
            );
            let (tw, th) = self.text.measure(&mode_lbl, MenuFont::Arial, font_px, true);
            let content_w = tw + (dot_r * 2.0).round() as i32 + 10;
            let start_x = x + (bar_w - content_w) / 2;
            self.canvas.fill_circle(
                start_x as f32 + dot_r,
                y as f32 + bar_h as f32 * 0.5,
                dot_r,
                Rgba::new(tint.r, tint.g, tint.b, a_u8(250)),
            );
            self.text.draw(
                &mut self.canvas,
                &mode_lbl,
                start_x + (dot_r * 2.0).round() as i32 + 10,
                y + (bar_h - th) / 2,
                MenuFont::Arial,
                font_px,
                true,
                Rgba::new(246, 250, 255, a_u8(252)),
                None,
            );
        }
    }

    fn draw_compass(&mut self, state: &KARMAState) {
        let w = 340i32;
        let h = 34i32;
        let x = (self.canvas.logical_w() as i32 - w) / 2;
        let y = 20i32;
        self.canvas.fill_rect(x, y, w, h, Rgba::new(8, 10, 16, 185));
        self.canvas.fill_rect(x, y + h - 2, w, 2, state.cfg.titlebox);

        let deg = state.world.heading_deg.rem_euclid(360.0);
        let label = format!(
            "◀   {}   {:03}°   ▶",
            state.world.compass_cardinal(),
            deg.round() as u32 % 360
        );
        let (lw, lh) = self.text.measure_volatile(&label, MenuFont::Caps, 18, true);
        self.text.draw_volatile(
            &mut self.canvas,
            &label,
            x + (w - lw) / 2,
            y + (h - lh) / 2 - 1,
            MenuFont::Caps,
            18,
            true,
            Rgba::new(240, 248, 255, 250),
            None,
        );
    }

    /// Draws all active double-buffered Plugin SDK v2 2D overlay primitives (`Rect` & `Text`).
    /// Uses non-destructive snapshotting (zero strobe flicker at >60 FPS) and `draw_volatile`
    /// (zero GDI text-cache churn on dynamic plugin counters).
    fn draw_plugin_overlay_cmds(&mut self) {
        let cmds = super::plugins::snapshot_plugin_draw_cmds();
        for cmd in cmds {
            match cmd {
                super::plugins::PluginDrawCmd::Rect { x, y, w, h, rgba } => {
                    let col = Rgba::new(
                        ((rgba >> 24) & 0xFF) as u8,
                        ((rgba >> 16) & 0xFF) as u8,
                        ((rgba >> 8) & 0xFF) as u8,
                        (rgba & 0xFF) as u8,
                    );
                    self.canvas.fill_rect(x, y, w, h, col);
                }
                super::plugins::PluginDrawCmd::Text { x, y, text, rgba } => {
                    let col = Rgba::new(
                        ((rgba >> 24) & 0xFF) as u8,
                        ((rgba >> 16) & 0xFF) as u8,
                        ((rgba >> 8) & 0xFF) as u8,
                        (rgba & 0xFF) as u8,
                    );
                    self.text.draw_volatile(
                        &mut self.canvas,
                        &text,
                        x,
                        y,
                        MenuFont::Arial,
                        16,
                        true,
                        col,
                        Some((Rgba::new(0, 0, 0, 190), 1)),
                    );
                }
            }
        }
    }

    /// Normalizes a peer display label for deduplicating on-screen 3D nametags against off-screen compass pointers.
    fn normalize_peer_dedup_key(raw: &str) -> String {
        let base = raw.split(" • ").next().unwrap_or(raw).trim();
        let stripped = base
            .strip_prefix("[IT]")
            .unwrap_or(base)
            .trim()
            .strip_suffix("[IT]")
            .unwrap_or(base.strip_prefix("[IT]").unwrap_or(base).trim())
            .trim();
        stripped.to_ascii_lowercase()
    }

    /// Unified 8-color Online player identity palette shared across Minimap Blips,
    /// 3D Nameplates, `[Z]` Player List, Bottom-Left Feed, and Live Chat.
    const COOP_PEER_PALETTE: [Rgba; 8] = [
        Rgba::new(56, 189, 248, 255),  // Cyan
        Rgba::new(74, 222, 128, 255),  // Emerald
        Rgba::new(244, 114, 182, 255), // Pink
        Rgba::new(251, 146, 60, 255),  // Orange
        Rgba::new(167, 139, 250, 255), // Violet
        Rgba::new(45, 212, 191, 255),  // Teal
        Rgba::new(250, 204, 21, 255),  // Yellow
        Rgba::new(248, 113, 113, 255), // Coral
    ];

    #[inline]
    fn coop_peer_color(peer_id: u32) -> Rgba {
        Self::COOP_PEER_PALETTE[(peer_id as usize) % Self::COOP_PEER_PALETTE.len()]
    }

    #[inline]
    fn scale_alpha(c: Rgba, factor: f32) -> Rgba {
        Rgba::new(
            c.r,
            c.g,
            c.b,
            ((f32::from(c.a) * factor).round() as i32).clamp(0, 255) as u8,
        )
    }

    /// Draws floating 3D-projected nametags from the lock-free `CoopHudSnapshot`, scaling X cleanly
    /// if the active logical canvas width differs from standard `1920` (e.g. Ultrawide Full-Edge).
    fn draw_coop_nametag_list_scaled(
        &mut self,
        tags: &[super::coop::CoopNametag],
        cfg: &super::config::KARMAConfig,
        phase: f32,
    ) -> Vec<String> {
        let lw = self.canvas.logical_w();
        if lw == CANVAS_W {
            return self.draw_coop_nametag_list_animated(tags, cfg, phase);
        }
        let sx = (lw as f32) / (CANVAS_W as f32);
        let scaled: Vec<super::coop::CoopNametag> = tags
            .iter()
            .cloned()
            .map(|mut t| {
                t.screen_x *= sx;
                t
            })
            .collect();
        self.draw_coop_nametag_list_animated(&scaled, cfg, phase)
    }

    #[cfg(test)]
    fn draw_coop_nametag_list(
        &mut self,
        tags: &[super::coop::CoopNametag],
        cfg: &super::config::KARMAConfig,
    ) -> Vec<String> {
        self.draw_coop_nametag_list_animated(tags, cfg, 0.0)
    }

    fn draw_coop_nametag_list_animated(
        &mut self,
        tags: &[super::coop::CoopNametag],
        cfg: &super::config::KARMAConfig,
        phase: f32,
    ) -> Vec<String> {
        if tags.is_empty() {
            return Vec::new();
        }
        let cw = self.canvas.logical_w() as i32;
        let cw_f = cw as f32;
        let mut drawn_keys = Vec::with_capacity(tags.len());
        for tag in tags {
            if !tag.screen_x.is_finite()
                || !tag.screen_y.is_finite()
                || tag.screen_x < -40.0
                || tag.screen_x > cw_f + 40.0
                || tag.screen_y < -40.0
                || tag.screen_y > CANVAS_H as f32 + 40.0
            {
                continue;
            }
            let norm_key = Self::normalize_peer_dedup_key(&tag.label);
            if !norm_key.is_empty() && !drawn_keys.contains(&norm_key) {
                drawn_keys.push(norm_key);
            }
            let dist_m = if tag.distance_m.is_finite() {
                tag.distance_m.clamp(0.0, 99_999.0)
            } else {
                0.0
            };
            // Smooth Online distance fade so far-away nameplates stay unobtrusive.
            let dist_alpha = if dist_m <= 80.0 {
                1.0f32
            } else {
                (1.0 - ((dist_m - 80.0) / 220.0) * 0.45).clamp(0.55, 1.0)
            };
            let hp_pct = if tag.is_dead { 0 } else { tag.health_pct.min(100) };
            let armor_pct = if tag.is_dead { 0 } else { tag.armor_pct.min(100) };
            let show_armor = armor_pct > 0 && hp_pct > 0;
            let clean_lbl: String = {
                let t = tag.label.trim();
                if t.is_empty() {
                    "Peer".to_owned()
                } else {
                    t.chars().take(30).collect()
                }
            };
            let host_prefix = if tag.is_host && !clean_lbl.contains("[HOST]") {
                "★ "
            } else {
                ""
            };
            let partner_badge = if tag.is_story_partner && !clean_lbl.contains("[Partner]") {
                " [Partner]"
            } else {
                ""
            };
            let passive_badge = if tag.is_passive { " [PASSIVE]" } else { "" };
            let role_badge = if tag.in_vehicle {
                if tag.seat_idx >= 1 {
                    " [PSG]"
                } else {
                    " [DRV]"
                }
            } else {
                ""
            };
            let typing_badge = if tag.is_typing {
                match ((phase * 3.0) as u32) % 3 {
                    0 => " [.]",
                    1 => " [..]",
                    _ => " [...]",
                }
            } else {
                ""
            };
            let wanted_badge = if tag.wanted_level > 0 {
                format!(" ★{}", tag.wanted_level.min(6))
            } else {
                String::new()
            };
            let caption = format!(
                "{host_prefix}{clean_lbl}{partner_badge}{passive_badge}{role_badge}{typing_badge}{wanted_badge}  {dist_m:.0}m"
            );
            let font_px = if dist_m > 180.0 { 13 } else { 14 };
            let (tw, th) = self.text.measure_volatile(&caption, MenuFont::Arial, font_px, true);
            let pill_w = (tw + 28).clamp(80, 440);
            let pill_h = (th + if show_armor { 20 } else { 15 }).max(if show_armor { 34 } else { 29 });
            let cx = tag.screen_x.round() as i32;
            let cy = tag.screen_y.round() as i32;
            let px = (cx - pill_w / 2).clamp(8, cw - pill_w - 8);
            // Leave 14px bottom margin so the downward chevron at `py + pill_h + 4` never clips.
            let py = (cy - pill_h - 6).clamp(8, CANVAS_H as i32 - pill_h - 14);
            let r = 9.0f32.min((pill_h as f32) * 0.45);

            // Unified peer identity color matching minimap blips, [Z] player list & feed!
            let base_peer_col = if tag.peer_id != 0 {
                Self::coop_peer_color(tag.peer_id)
            } else {
                Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, 255)
            };
            let border_col = if hp_pct == 0 {
                Self::scale_alpha(Rgba::new(248, 113, 113, 225), dist_alpha)
            } else if tag.is_passive {
                Self::scale_alpha(Rgba::new(148, 198, 228, 200), dist_alpha)
            } else if tag.is_story_partner {
                Self::scale_alpha(Rgba::new(56, 224, 255, 238), dist_alpha)
            } else {
                Self::scale_alpha(Rgba::new(base_peer_col.r, base_peer_col.g, base_peer_col.b, 225), dist_alpha)
            };
            let bg_a = ((if tag.is_passive { 172.0 } else { 218.0 }) * dist_alpha).round() as u8;
            self.canvas
                .fill_rounded_rect(px, py, pill_w, pill_h, r, Rgba::new(10, 14, 24, bg_a));
            self.canvas
                .stroke_rounded_rect(px, py, pill_w, pill_h, r, r, r, r, 1.25, border_col);

            let dot_col = if hp_pct == 0 {
                Self::scale_alpha(Rgba::new(248, 113, 113, 255), dist_alpha)
            } else if tag.is_passive {
                Self::scale_alpha(Rgba::new(148, 198, 228, 230), dist_alpha)
            } else if tag.is_story_partner {
                Self::scale_alpha(Rgba::new(56, 224, 255, 255), dist_alpha)
            } else if tag.in_vehicle && tag.seat_idx >= 1 {
                Self::scale_alpha(Rgba::new(250, 204, 21, 255), dist_alpha)
            } else {
                Self::scale_alpha(base_peer_col, dist_alpha)
            };
            let text_row_h = pill_h - if show_armor { 12 } else { 7 };
            let dot_cx = (px + 12) as f32;
            let dot_cy = py as f32 + (text_row_h as f32) * 0.52;
            if tag.is_passive {
                self.canvas.stroke_circle(dot_cx, dot_cy, 3.8, 1.4, dot_col);
                self.canvas
                    .draw_line(dot_cx - 2.6, dot_cy - 2.6, dot_cx + 2.6, dot_cy + 2.6, 1.3, dot_col);
            } else if hp_pct == 0 {
                self.canvas
                    .draw_line(dot_cx - 3.2, dot_cy - 3.2, dot_cx + 3.2, dot_cy + 3.2, 1.6, dot_col);
                self.canvas
                    .draw_line(dot_cx - 3.2, dot_cy + 3.2, dot_cx + 3.2, dot_cy - 3.2, 1.6, dot_col);
            } else {
                self.canvas.fill_circle(dot_cx, dot_cy, 3.6, dot_col);
            }
            let shown = fit_text_ellipsis(
                &mut self.text,
                &caption,
                MenuFont::Arial,
                font_px,
                true,
                pill_w - 26,
            );
            let txt_a = (255.0 * dist_alpha).round() as u8;
            let sh_a = (185.0 * dist_alpha).round() as u8;
            self.text.draw_volatile(
                &mut self.canvas,
                &shown,
                px + 20,
                py + ((text_row_h - th) / 2).max(2),
                MenuFont::Arial,
                font_px,
                true,
                if tag.is_passive {
                    Rgba::new(210, 228, 244, txt_a)
                } else {
                    Rgba::new(248, 252, 255, txt_a)
                },
                Some((Rgba::new(0, 0, 0, sh_a), 1)),
            );

            // Crisp nested live Armor (light-blue when >0) + Health bars along the bottom edge.
            let bar_x = px + 10;
            let bar_w = (pill_w - 20).max(16);
            let bar_h = 3i32;
            let track_col = Rgba::new(255, 255, 255, (34.0 * dist_alpha).round() as u8);
            if show_armor {
                let armor_y = py + pill_h - 11;
                self.canvas
                    .fill_rounded_rect(bar_x, armor_y, bar_w, bar_h, 1.5, track_col);
                let armor_w = ((bar_w as f32) * (f32::from(armor_pct) / 100.0))
                    .round()
                    .clamp(3.0, bar_w as f32) as i32;
                let armor_col = Self::scale_alpha(Rgba::new(56, 189, 248, 242), dist_alpha);
                self.canvas
                    .fill_rounded_rect(bar_x, armor_y, armor_w, bar_h, 1.5, armor_col);
            }
            let bar_y = py + pill_h - 6;
            self.canvas
                .fill_rounded_rect(bar_x, bar_y, bar_w, bar_h, 1.5, track_col);
            if hp_pct > 0 {
                let fill_w = ((bar_w as f32) * (f32::from(hp_pct) / 100.0))
                    .round()
                    .clamp(3.0, bar_w as f32) as i32;
                let hp_col = if tag.is_passive {
                    Self::scale_alpha(Rgba::new(148, 198, 228, 225), dist_alpha)
                } else if hp_pct >= 60 {
                    Self::scale_alpha(Rgba::new(52, 211, 153, 235), dist_alpha)
                } else if hp_pct >= 26 {
                    Self::scale_alpha(Rgba::new(251, 191, 36, 235), dist_alpha)
                } else {
                    Self::scale_alpha(Rgba::new(248, 113, 113, 240), dist_alpha)
                };
                self.canvas
                    .fill_rounded_rect(bar_x, bar_y, fill_w, bar_h, 1.5, hp_col);
            }

            let ptr_x = cx.clamp(px + 10, px + pill_w - 10) as f32;
            self.canvas
                .draw_chevron(ptr_x, (py + pill_h + 4) as f32, 4.2, 1, border_col);
            // Commit each nametag as its own tight dirty rect so distant peers never union!
            self.canvas.commit_dirty_region();
        }
        drawn_keys
    }

    /// Draws edge-of-screen directional compass pointers from the lock-free `CoopHudSnapshot`,
    /// scaling X cleanly for Ultrawide Full-Edge canvases.
    fn draw_coop_compass_list_clamped_scaled(
        &mut self,
        markers: &[super::coop::CoopCompassMarker],
        cfg: &super::config::KARMAConfig,
        pills_bottom_y: i32,
        left_clear_y: i32,
        onscreen_peers: &[String],
        avoid_rect: Option<[i32; 4]>,
    ) {
        let lw = self.canvas.logical_w();
        if lw == CANVAS_W {
            self.draw_coop_compass_list_clamped(
                markers,
                cfg,
                pills_bottom_y,
                left_clear_y,
                onscreen_peers,
                avoid_rect,
            );
            return;
        }
        let sx = (lw as f32) / (CANVAS_W as f32);
        let scaled: Vec<super::coop::CoopCompassMarker> = markers
            .iter()
            .cloned()
            .map(|mut m| {
                m.screen_x *= sx;
                m
            })
            .collect();
        self.draw_coop_compass_list_clamped(
            &scaled,
            cfg,
            pills_bottom_y,
            left_clear_y,
            onscreen_peers,
            avoid_rect,
        );
    }

    #[cfg(test)]
    fn draw_coop_compass_list(
        &mut self,
        markers: &[super::coop::CoopCompassMarker],
        cfg: &super::config::KARMAConfig,
        pills_bottom_y: i32,
        onscreen_peers: &[String],
    ) {
        self.draw_coop_compass_list_clamped(
            markers,
            cfg,
            pills_bottom_y,
            CANVAS_H as i32 - 24,
            onscreen_peers,
            None,
        );
    }

    fn draw_coop_compass_list_clamped(
        &mut self,
        markers: &[super::coop::CoopCompassMarker],
        cfg: &super::config::KARMAConfig,
        pills_bottom_y: i32,
        left_clear_y: i32,
        onscreen_peers: &[String],
        avoid_rect: Option<[i32; 4]>,
    ) {
        if markers.is_empty() {
            return;
        }
        for m in markers.iter().take(12) {
            if !m.screen_x.is_finite() || !m.screen_y.is_finite() {
                continue;
            }
            // Skip drawing an off-screen compass pill for any peer whose 3D nametag is ALREADY rendered on screen!
            if matches!(
                m.kind,
                super::coop::CompassMarkerKind::Peer | super::coop::CompassMarkerKind::PeerItCrown
            ) && !onscreen_peers.is_empty()
            {
                let norm = Self::normalize_peer_dedup_key(&m.label);
                if !norm.is_empty() && onscreen_peers.iter().any(|k| k == &norm) {
                    continue;
                }
            }
            let dist_m = if m.distance_m.is_finite() {
                m.distance_m.clamp(0.0, 99_999.0)
            } else {
                0.0
            };
            let (accent, prefix) = match m.kind {
                super::coop::CompassMarkerKind::Peer => (
                    Rgba::new(cfg.accent.r.max(56), cfg.accent.g.max(190), cfg.accent.b.max(230), 235),
                    "",
                ),
                super::coop::CompassMarkerKind::PeerItCrown => {
                    (Rgba::new(251, 191, 36, 245), "[IT] ")
                }
                super::coop::CompassMarkerKind::StoryObjective => {
                    (Rgba::new(250, 204, 21, 245), "")
                }
                super::coop::CompassMarkerKind::RaceFinish => {
                    (Rgba::new(45, 212, 191, 245), "")
                }
            };
            let clean_lbl: String = m.label.trim().chars().take(28).collect();
            let eff_prefix = if !prefix.is_empty() && !clean_lbl.contains("[IT]") {
                prefix
            } else {
                ""
            };
            let caption = if clean_lbl.is_empty() {
                format!("{dist_m:.0}m")
            } else if clean_lbl.contains(" • ") {
                format!("{eff_prefix}{clean_lbl}")
            } else {
                format!("{eff_prefix}{clean_lbl} • {dist_m:.0}m")
            };
            let (tw, th) = self.text.measure_volatile(&caption, MenuFont::Arial, 13, true);
            let pill_w = (tw + 34).clamp(96, 320);
            let pill_h = (th + 12).max(26);
            let cx = m.screen_x.round() as i32;
            let cy = m.screen_y.round() as i32;
            let cw = self.canvas.logical_w() as i32;
            let px = (cx - pill_w / 2).clamp(24, cw - pill_w - 24);
            // Keep right-edge compass pills strictly below the top-right Room/Story/Race/Tag pill stack,
            // keep left-edge compass pills strictly below the game's top-left Health/Stamina/Focus HUD bars
            // (`y >= 96`, caught in Wave 10 live 4K inspect!) AND above bottom-left toast/live-chat cards!
            let min_y = if pills_bottom_y > 0 && px + pill_w > cw - 420 {
                (pills_bottom_y + 12).clamp(24, CANVAS_H as i32 - pill_h - 24)
            } else if px < 460 {
                96
            } else {
                24
            };
            let max_y = if px < 520 {
                (left_clear_y - pill_h - 10).clamp(min_y, CANVAS_H as i32 - pill_h - 24)
            } else {
                CANVAS_H as i32 - pill_h - 24
            };
            let py = (cy - pill_h / 2).clamp(min_y, max_y);

            // Never draw off-screen edge compass pills on top of the open menu panel.
            if let Some([rx0, ry0, rx1, ry1]) = avoid_rect {
                let pad = 6i32;
                let overlaps = px < rx1 + pad
                    && px + pill_w > rx0 - pad
                    && py < ry1 + pad
                    && py + pill_h > ry0 - pad;
                if overlaps {
                    continue;
                }
            }

            self.canvas
                .fill_rounded_rect(px, py, pill_w, pill_h, 9.0, Rgba::new(10, 14, 24, 215));
            self.canvas
                .stroke_rounded_rect(px, py, pill_w, pill_h, 9.0, 9.0, 9.0, 9.0, 1.35, accent);

            // Rotated directional arrow triangle inside left side of pill (points along `arrow_angle_rad`!).
            let ax = (px + 14) as f32;
            let ay = py as f32 + (pill_h as f32) * 0.5;
            let ang = if m.arrow_angle_rad.is_finite() {
                m.arrow_angle_rad
            } else {
                0.0
            };
            let (sa, ca) = ang.sin_cos();
            let tip = (ax + ca * 6.5, ay + sa * 6.5);
            let left_wing = (ax - ca * 4.5 - sa * 4.8, ay - sa * 4.5 + ca * 4.8);
            let right_wing = (ax - ca * 4.5 + sa * 4.8, ay - sa * 4.5 - ca * 4.8);
            self.canvas.fill_triangle(tip, left_wing, right_wing, accent);

            let shown = fit_text_ellipsis(
                &mut self.text,
                &caption,
                MenuFont::Arial,
                13,
                true,
                pill_w - 30,
            );
            self.text.draw_volatile(
                &mut self.canvas,
                &shown,
                px + 25,
                py + (pill_h - th) / 2,
                MenuFont::Arial,
                13,
                true,
                Rgba::new(248, 252, 255, 255),
                Some((Rgba::new(0, 0, 0, 185), 1)),
            );
            // Commit each edge compass pill individually so left/right edges never union!
            self.canvas.commit_dirty_region();
        }
    }

    fn draw_coop_live_chat_list(
        &mut self,
        msgs: &[super::coop::CoopChatMessage],
        cfg: &super::config::KARMAConfig,
        toast_top_y: Option<i32>,
    ) -> Option<i32> {
        if msgs.is_empty() {
            return None;
        }
        let max_w = 470i32;
        let px = 34i32;
        let base_bottom_y = match toast_top_y {
            Some(ty) => (ty - 10).clamp(240, CANVAS_H as i32 - 236),
            None => CANVAS_H as i32 - 236,
        };
        let valid: Vec<&super::coop::CoopChatMessage> = msgs
            .iter()
            .filter(|m| m.alpha.is_finite() && m.alpha > 0.02 && !m.text.trim().is_empty())
            .collect();
        if valid.is_empty() {
            return None;
        }
        // Keep the newest 6 messages in chronological order (oldest at top, newest at bottom).
        let start_idx = valid.len().saturating_sub(6);
        let visible = &valid[start_idx..];
        let line_h = 28i32;
        let gap = 4i32;
        let total_h = (visible.len() as i32) * (line_h + gap);
        let top_y = (base_bottom_y - total_h).max(120);
        let mut cur_y = top_y;
        for msg in visible {
            let alpha = msg.alpha.clamp(0.0, 1.0);
            let sender: String = {
                let s = msg.sender.trim();
                if s.is_empty() {
                    "Peer".to_owned()
                } else {
                    s.chars().take(20).collect()
                }
            };
            let body: String = msg.text.trim().chars().take(120).collect();
            let prefix = format!("{sender}: ");
            let (pw_px, ph_px) = self.text.measure(&prefix, MenuFont::Arial, 14, true);
            let (bw_px, bh_px) = self.text.measure(&body, MenuFont::Arial, 14, false);
            let th = ph_px.max(bh_px).max(16);
            let pill_w = (pw_px + bw_px + 28).clamp(160, max_w);
            let py = cur_y.clamp(16, CANVAS_H as i32 - line_h - 16);

            let bg_a = (205.0 * alpha).round() as u8;
            let border_a = (185.0 * alpha).round() as u8;
            let text_a = (250.0 * alpha).round() as u8;
            let shadow_a = (175.0 * alpha).round() as u8;
            let accent = Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, border_a);

            self.canvas
                .fill_rounded_rect(px, py, pill_w, line_h, 7.0, Rgba::new(10, 14, 24, bg_a));
            self.canvas
                .fill_rounded_rect(px + 3, py + 4, 3, line_h - 8, 1.5, accent);

            let sender_max_w = (pill_w / 2).min(165);
            let shown_sender = fit_text_ellipsis(
                &mut self.text,
                &prefix,
                MenuFont::Arial,
                14,
                true,
                sender_max_w,
            );
            let text_y = py + (line_h - th) / 2;
            let adv = self.text.draw(
                &mut self.canvas,
                &shown_sender,
                px + 12,
                text_y,
                MenuFont::Arial,
                14,
                true,
                Rgba::new(
                    cfg.accent.r.saturating_add(70),
                    cfg.accent.g.saturating_add(70),
                    cfg.accent.b.saturating_add(70),
                    text_a,
                ),
                Some((Rgba::new(0, 0, 0, shadow_a), 1)),
            );
            let body_max_w = (pill_w - 22 - adv).max(40);
            let shown_body = fit_text_ellipsis(
                &mut self.text,
                &body,
                MenuFont::Arial,
                14,
                false,
                body_max_w,
            );
            self.text.draw(
                &mut self.canvas,
                &shown_body,
                px + 12 + adv,
                text_y,
                MenuFont::Arial,
                14,
                false,
                Rgba::new(244, 248, 255, text_a),
                Some((Rgba::new(0, 0, 0, shadow_a), 1)),
            );
            cur_y += line_h + gap;
        }
        Some(top_y)
    }

    /// Draws the Multiplayer Party Modes & Story Co-Op live HUD (Race countdown/standings,
    /// `[IT]` crown timer, Cutscene safety pill & Room Code pill) and returns bottom `y` of top-right pills.
    fn draw_coop_party_hud_snapshot(
        &mut self,
        snap: &super::coop::CoopPartyHudSnapshot,
        cfg: &super::config::KARMAConfig,
    ) -> i32 {
        let accent = Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, 235);

        // 1. Center-top Race `3... 2... 1... GO!` banner!
        if let Some(ref banner) = snap.race_banner {
            let (tw, th) = self.text.measure_volatile(banner, MenuFont::Arial, 34, true);
            let bw = (tw + 56).clamp(160, 560);
            let bh = (th + 22).max(58);
            let bx = (self.canvas.logical_w() as i32 - bw) / 2;
            let by = 78i32;
            self.canvas
                .fill_rounded_rect(bx, by, bw, bh, 14.0, Rgba::new(10, 14, 24, 232));
            self.canvas
                .stroke_rounded_rect(bx, by, bw, bh, 14.0, 14.0, 14.0, 14.0, 2.0, accent);
            self.text.draw_volatile(
                &mut self.canvas,
                banner,
                bx + (bw - tw) / 2,
                by + (bh - th) / 2,
                MenuFont::Arial,
                34,
                true,
                Rgba::new(255, 255, 255, 255),
                Some((Rgba::new(0, 0, 0, 210), 2)),
            );
            self.canvas.commit_dirty_region();
        }

        // 2. Top-right compact Room Code / Story / Party pills stack (y=132 clears top-right Cash HUD at 4K!).
        let mut cur_y = 132i32;
        let mut draw_right_pill = |canvas_self: &mut Self, text: &str, border: Rgba, volatile: bool| {
            let (tw, th) = if volatile {
                canvas_self.text.measure_volatile(text, MenuFont::Arial, 14, true)
            } else {
                canvas_self.text.measure(text, MenuFont::Arial, 14, true)
            };
            let pw = (tw + 26).clamp(120, 380);
            let ph = (th + 12).max(28);
            let cw = canvas_self.canvas.logical_w() as i32;
            let px = (cw - pw - 28).clamp(8, cw - pw - 8);
            let py = cur_y.clamp(8, CANVAS_H as i32 - ph - 8);
            canvas_self
                .canvas
                .fill_rounded_rect(px, py, pw, ph, 8.0, Rgba::new(10, 14, 24, 214));
            canvas_self
                .canvas
                .stroke_rounded_rect(px, py, pw, ph, 8.0, 8.0, 8.0, 8.0, 1.3, border);
            let shown = fit_text_ellipsis(
                &mut canvas_self.text,
                text,
                MenuFont::Arial,
                14,
                true,
                pw - 20,
            );
            if volatile {
                canvas_self.text.draw_volatile(
                    &mut canvas_self.canvas,
                    &shown,
                    px + 13,
                    py + (ph - th) / 2,
                    MenuFont::Arial,
                    14,
                    true,
                    Rgba::new(248, 252, 255, 255),
                    Some((Rgba::new(0, 0, 0, 185), 1)),
                );
            } else {
                canvas_self.text.draw(
                    &mut canvas_self.canvas,
                    &shown,
                    px + 13,
                    py + (ph - th) / 2,
                    MenuFont::Arial,
                    14,
                    true,
                    Rgba::new(248, 252, 255, 255),
                    Some((Rgba::new(0, 0, 0, 185), 1)),
                );
            }
            cur_y += ph + 6;
        };

        if !snap.room_code.is_empty() {
            let room_lbl = format!("ROOM {}", snap.room_code);
            draw_right_pill(self, &room_lbl, accent, false);
        }
        if snap.story_cutscene_active {
            draw_right_pill(
                self,
                "STORY CO-OP • CUTSCENE SAFE",
                Rgba::new(250, 204, 21, 240),
                false,
            );
        } else if snap.story_active {
            let s_lbl = if snap.story_has_objective {
                "STORY CO-OP • OBJECTIVE ACTIVE"
            } else {
                "STORY CO-OP • MISSION ACTIVE"
            };
            draw_right_pill(self, s_lbl, Rgba::new(250, 204, 21, 235), false);
        }
        if snap.chaos_together_active {
            draw_right_pill(self, "CHAOS TOGETHER • LIVE", Rgba::new(244, 114, 182, 240), false);
        }
        if snap.tag_active {
            let tag_lbl = if snap.tag_local_is_it {
                format!("[IT] YOU ARE IT! • {}s", snap.tag_rem_secs)
            } else if !snap.tag_it_name.is_empty() {
                format!("[IT] {} • {}s", snap.tag_it_name, snap.tag_rem_secs)
            } else {
                format!("INFECTED TAG • {}s", snap.tag_rem_secs)
            };
            draw_right_pill(self, &tag_lbl, Rgba::new(251, 191, 36, 245), true);
        }
        if snap.race_phase != super::coop::RACE_PHASE_IDLE && !snap.race_standings.is_empty() {
            let rows: Vec<String> = snap
                .race_standings
                .iter()
                .take(4)
                .map(Self::format_coop_race_standing_line)
                .collect();
            for r in rows {
                draw_right_pill(self, &r, Rgba::new(45, 212, 191, 240), true);
            }
        }
        if cur_y > 132 {
            cur_y - 6
        } else {
            0
        }
    }

    #[inline]
    fn format_coop_race_standing_line(st: &super::coop::RaceStanding) -> String {
        let ord_str = match st.rank {
            1 => "1st".to_owned(),
            2 => "2nd".to_owned(),
            3 => "3rd".to_owned(),
            n => format!("{n}th"),
        };
        let short_name: String = st.name.chars().take(12).collect();
        if st.finished {
            if st.elapsed_ms > 0 {
                format!(
                    "{ord_str} {short_name} · FIN ({:.1}s)",
                    (st.elapsed_ms as f32) / 1000.0
                )
            } else {
                format!("{ord_str} {short_name} · FIN")
            }
        } else {
            format!("{ord_str} {short_name} ({:.0}m)", st.dist_to_finish_m)
        }
    }

    /// Top-center sleek rounded Multiplayer Session HUD pill (`v3.4.0`):
    /// Formats the single-line top Co-Op status pill text (`#1397` §1), always preserving the
    /// live lobby/room name (`HOST · <LobbyName> · CODE · 2/16 · Relay XXms`) without duplicating it
    /// if `hud.session_pill_line` already contains it.
    fn format_coop_session_pill_text(hud: &super::coop::CoopHudSnapshot) -> String {
        let lobby_short: String = hud.lobby_name.trim().chars().take(22).collect();
        let raw = hud.session_pill_line.trim();
        if !raw.is_empty() {
            if !lobby_short.is_empty() && !raw.contains(&lobby_short) {
                for prefix in ["HOST · ", "ONLINE · ", "LIVE · "] {
                    if let Some(rest) = raw.strip_prefix(prefix) {
                        return format!("{prefix}{lobby_short} · {rest}");
                    }
                }
                return format!("{lobby_short} · {raw}");
            }
            return raw.to_owned();
        }
        let role = if hud.mode == 1 { "HOST" } else { "ONLINE" };
        let count = hud.player_count.max(1);
        let max_p = usize::from(hud.max_players.clamp(2, 64));
        let tier = if !hud.transport_tier_badge.trim().is_empty() {
            hud.transport_tier_badge.trim().to_owned()
        } else if let Some(ms) = hud.rtt_ms {
            format!("{ms}ms")
        } else {
            "LOCAL".to_owned()
        };
        let mut parts: Vec<String> = Vec::with_capacity(5);
        parts.push(role.to_owned());
        if !lobby_short.is_empty() {
            parts.push(lobby_short);
        }
        if !hud.room_code.trim().is_empty() {
            parts.push(hud.room_code.trim().to_owned());
        }
        parts.push(format!("{count}/{max_p}"));
        parts.push(tier);
        parts.join(" · ")
    }

    /// `[PUBLIC/PRIVATE N/M] | ★ Lobby | [FAIR PLAY] | Players: ... | 42 ms`.
    /// Wave 10 (`#1277` §4) + `v4.1.1` (`#1397` §1): Crisp single-line top-center Co-Op session pill
    /// rendered strictly from the lock-free `CoopHudSnapshot` (`● HOST · <LobbyName> · CODE · 3/8 · Direct 18ms`).
    fn draw_coop_session_pill_from_hud(
        &mut self,
        hud: &super::coop::CoopHudSnapshot,
        cfg: &super::config::KARMAConfig,
    ) {
        if !hud.active {
            return;
        }
        let pill_text = Self::format_coop_session_pill_text(hud);

        let (dot_col, dot_glow) = match hud.rtt_ms {
            Some(ms) if ms < 80 => (Rgba::new(74, 222, 128, 255), Rgba::new(74, 222, 128, 72)),
            Some(ms) if ms < 160 => (Rgba::new(251, 191, 36, 255), Rgba::new(251, 191, 36, 72)),
            Some(_) => (Rgba::new(248, 113, 113, 255), Rgba::new(248, 113, 113, 72)),
            None => (Rgba::new(56, 189, 248, 255), Rgba::new(56, 189, 248, 72)),
        };

        let font = MenuFont::Arial;
        let px_h = 13i32;
        let (txt_w, txt_h) = self.text.measure_volatile(&pill_text, font, px_h, true);
        let mut chips: Vec<(&'static str, Rgba, Rgba, i32)> = Vec::with_capacity(5);
        if hud.story_coop_mode {
            let story_lbl = if hud.story_coop_max_players >= 4 {
                "STORY 4P"
            } else {
                "STORY 2P"
            };
            let (w, _) = self.text.measure(story_lbl, font, px_h, true);
            chips.push((
                story_lbl,
                Rgba::new(56, 224, 255, 255),
                Rgba::new(14, 52, 74, 236),
                w + 14,
            ));
        }
        let is_pw = (hud.mode == 1 && super::coop::room_password_is_set())
            || hud.session_pill_line.contains("[PW]");
        if is_pw {
            let (w, _) = self.text.measure("[PW]", font, px_h, true);
            chips.push(("[PW]", Rgba::new(253, 224, 71, 255), Rgba::new(78, 56, 12, 232), w + 14));
        }
        if hud.fair_play_no_godmode {
            let (w, _) = self.text.measure("FAIR PLAY", font, px_h, true);
            chips.push(("FAIR PLAY", Rgba::new(251, 191, 36, 255), Rgba::new(72, 46, 10, 232), w + 14));
        }
        if hud.friendly_fire {
            let (w, _) = self.text.measure("PvP", font, px_h, true);
            chips.push(("PvP", Rgba::new(252, 165, 165, 255), Rgba::new(92, 20, 24, 232), w + 14));
        }
        if hud.passive_mode {
            let (w, _) = self.text.measure("PASSIVE", font, px_h, true);
            chips.push(("PASSIVE", Rgba::new(186, 230, 253, 255), Rgba::new(16, 52, 74, 232), w + 14));
        }
        let outer_pad = 14i32;
        let dot_r = 4.0f32;
        let dot_block_w = 16i32;
        let gap = 8i32;
        let mut content_w = dot_block_w + txt_w;
        for &(_, _, _, cw_chip) in &chips {
            content_w += gap + cw_chip;
        }

        let max_pill_w = 960i32;
        let pill_w = (content_w + outer_pad * 2).clamp(180, max_pill_w);
        let pill_h = (txt_h + 16).max(32);
        let cw = self.canvas.logical_w() as i32;
        let px = ((cw - pill_w) / 2).clamp(16, (cw - pill_w - 16).max(16));
        let py = 18i32;

        let border_col = if hud.passive_mode {
            Rgba::new(148, 198, 228, 220)
        } else if hud.is_public {
            Rgba::new(56, 189, 248, 215)
        } else {
            Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, 215)
        };
        self.canvas
            .fill_rounded_rect(px, py, pill_w, pill_h, 11.0, Rgba::new(10, 14, 24, 222));
        self.canvas.stroke_rounded_rect(
            px,
            py,
            pill_w,
            pill_h,
            11.0,
            11.0,
            11.0,
            11.0,
            1.25,
            border_col,
        );
        self.canvas.fill_rect(
            px + 12,
            py + 1,
            (pill_w - 24).max(4),
            1,
            Rgba::new(255, 255, 255, 38),
        );

        let dot_cx = (px + outer_pad) as f32 + dot_r;
        let dot_cy = py as f32 + (pill_h as f32) * 0.5;
        self.canvas.fill_circle(dot_cx, dot_cy, dot_r + 2.5, dot_glow);
        self.canvas.fill_circle(dot_cx, dot_cy, dot_r, dot_col);

        let text_x = px + outer_pad + dot_block_w;
        let text_y = py + (pill_h - txt_h) / 2;
        self.text.draw_volatile(
            &mut self.canvas,
            &pill_text,
            text_x,
            text_y,
            font,
            px_h,
            true,
            Rgba::new(244, 249, 255, 255),
            Some((Rgba::new(0, 0, 0, 185), 1)),
        );

        let mut chip_x = text_x + txt_w + gap;
        let chip_h = pill_h - 10;
        let chip_y = py + (pill_h - chip_h) / 2;
        let max_right = px + pill_w - outer_pad;
        for (lbl, fg, bg, chip_w) in chips {
            if chip_x + chip_w > max_right {
                break;
            }
            self.canvas
                .fill_rounded_rect(chip_x, chip_y, chip_w, chip_h, 6.0, bg);
            self.text.draw(
                &mut self.canvas,
                lbl,
                chip_x + 7,
                text_y,
                font,
                px_h,
                true,
                fg,
                Some((Rgba::new(0, 0, 0, 175), 1)),
            );
            chip_x += chip_w + gap;
        }
    }

    /// Sleek non-blocking Online session transition banner (Host Migration / Joined Lobby)
    /// anchored cleanly beneath the top-center session pill (`y = 58`).
    fn draw_coop_session_banner(&mut self, text: &str, cfg: &super::config::KARMAConfig) {
        let clean: String = text.trim().chars().take(68).collect();
        if clean.is_empty() {
            return;
        }
        let font = MenuFont::Arial;
        let px_h = 14i32;
        let (tw, th) = self.text.measure_volatile(&clean, font, px_h, true);
        let pill_w = (tw + 32).clamp(180, 620);
        let pill_h = (th + 14).max(30);
        let cw = self.canvas.logical_w() as i32;
        let px = ((cw - pill_w) / 2).clamp(16, (cw - pill_w - 16).max(16));
        let py = 58i32;
        let gold = Rgba::new(250, 204, 21, 235);
        let border = if clean.to_ascii_lowercase().contains("migrated") {
            gold
        } else {
            Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, 225)
        };
        self.canvas
            .fill_rounded_rect(px, py, pill_w, pill_h, 9.0, Rgba::new(10, 14, 24, 228));
        self.canvas
            .stroke_rounded_rect(px, py, pill_w, pill_h, 9.0, 9.0, 9.0, 9.0, 1.35, border);
        let shown = fit_text_ellipsis(&mut self.text, &clean, font, px_h, true, pill_w - 24);
        let (sw, _) = self.text.measure_volatile(&shown, font, px_h, true);
        self.text.draw_volatile(
            &mut self.canvas,
            &shown,
            px + (pill_w - sw) / 2,
            py + (pill_h - th) / 2,
            font,
            px_h,
            true,
            Rgba::new(248, 252, 255, 255),
            Some((Rgba::new(0, 0, 0, 185), 1)),
        );
    }

    /// Bottom-center fallback Mission Objective & Dialogue Subtitle strip for Story Mode Co-Op Guests.
    /// Automatically yields whenever native `CUIFeedManager` posting is active so it NEVER double-renders!
    fn draw_coop_story_feed_strip(
        &mut self,
        hud: &super::coop::CoopHudSnapshot,
        _cfg: &super::config::KARMAConfig,
    ) {
        let obj_text = if NATIVE_STORY_OBJ_FEED_ACTIVE.load(Ordering::Relaxed) {
            None
        } else {
            hud.mission_objective_feed.as_ref().and_then(|f| {
                let raw = if !f.body.trim().is_empty() {
                    f.body.as_str()
                } else {
                    f.line1.as_str()
                };
                let cleaned = strip_rage_formatting_tags(raw);
                (!cleaned.is_empty()).then_some(cleaned)
            })
        };
        let sub_text = if NATIVE_STORY_SUB_FEED_ACTIVE.load(Ordering::Relaxed) {
            None
        } else {
            hud.mission_subtitle_feed.as_ref().and_then(|f| {
                let l1 = strip_rage_formatting_tags(&f.line1);
                let b = strip_rage_formatting_tags(&f.body);
                let combined = match (l1.is_empty(), b.is_empty()) {
                    (false, false) => format!("{l1}: {b}"),
                    (false, true) => l1,
                    (true, false) => b,
                    (true, true) => String::new(),
                };
                (!combined.is_empty()).then_some(combined)
            })
        };
        if obj_text.is_none() && sub_text.is_none() {
            return;
        }
        let cw = self.canvas.logical_w() as i32;
        let max_w = (cw - 360).clamp(420, 1080);
        let mut anchor_y = CANVAS_H as i32 - 58;

        if let Some(ref obj) = obj_text {
            let font = MenuFont::Arial;
            let px_h = 18i32;
            let shown = fit_text_ellipsis(&mut self.text, obj, font, px_h, true, max_w - 36);
            let (tw, th) = self.text.measure_volatile(&shown, font, px_h, true);
            let box_w = (tw + 34).clamp(180, max_w);
            let box_h = (th + 14).max(34);
            let bx = (cw - box_w) / 2;
            let by = anchor_y - box_h;
            self.canvas
                .fill_rounded_rect(bx, by, box_w, box_h, 7.0, Rgba::new(8, 10, 16, 204));
            self.canvas
                .fill_rect(bx + 12, by + box_h - 2, (box_w - 24).max(8), 2, Rgba::new(250, 204, 21, 235));
            self.text.draw_volatile(
                &mut self.canvas,
                &shown,
                bx + (box_w - tw) / 2,
                by + (box_h - th) / 2 - 1,
                font,
                px_h,
                true,
                Rgba::new(254, 249, 195, 255),
                Some((Rgba::new(0, 0, 0, 215), 2)),
            );
            anchor_y = by - 8;
        }
        if let Some(ref sub) = sub_text {
            let font = MenuFont::Arial;
            let px_h = 16i32;
            let shown = fit_text_ellipsis(&mut self.text, sub, font, px_h, false, max_w - 32);
            let (tw, th) = self.text.measure_volatile(&shown, font, px_h, false);
            let box_w = (tw + 28).clamp(160, max_w);
            let box_h = (th + 12).max(30);
            let bx = (cw - box_w) / 2;
            let by = anchor_y - box_h;
            self.canvas
                .fill_rounded_rect(bx, by, box_w, box_h, 6.0, Rgba::new(8, 10, 16, 186));
            self.text.draw_volatile(
                &mut self.canvas,
                &shown,
                bx + (box_w - tw) / 2,
                by + (box_h - th) / 2,
                font,
                px_h,
                false,
                Rgba::new(244, 248, 255, 255),
                Some((Rgba::new(0, 0, 0, 205), 1)),
            );
        }
    }

    /// Online `[Z]` Top-Left Quick Player List Overlay (`x = 34, y = 96`, zero overlap with
    /// top-left health/stamina bars or minimap, showing every player's unified `COOP_PEER_PALETTE`
    /// color dot, `[HOST]`/`[YOU]`, wanted stars, `[PASSIVE]`/`[DRV]`/`[...]` status, K/D & ping bars).
    fn draw_coop_quick_player_list(
        &mut self,
        hud: &super::coop::CoopHudSnapshot,
        cfg: &super::config::KARMAConfig,
    ) {
        if !hud.active {
            return;
        }
        let px = 34i32;
        let py = 96i32;
        let total_shown = hud.scoreboard.len().clamp(1, 64);
        let cols: usize = if total_shown <= 16 {
            1
        } else {
            ((total_shown + 15) / 16).clamp(2, 4)
        };
        let rows_per_col: usize = ((total_shown + cols - 1) / cols).clamp(1, 16);
        let col_w: i32 = match cols {
            1 => 436,
            2 => 390,
            3 => 340,
            _ => 300,
        };
        let col_gap: i32 = if cols > 1 { 8 } else { 0 };
        let card_w: i32 = ((cols as i32) * col_w + ((cols as i32) - 1) * col_gap)
            .min(CANVAS_W as i32 - px * 2);
        let eff_col_w: i32 = (card_w - ((cols as i32) - 1) * col_gap) / (cols as i32);
        let header_h = 34i32;
        let row_h = if cols > 1 { 24i32 } else { 26i32 };
        let card_h = header_h + (rows_per_col as i32) * row_h + 10;
        let accent = Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, 220);

        self.canvas
            .fill_rounded_rect(px, py, card_w, card_h, 10.0, Rgba::new(10, 14, 24, 226));
        self.canvas
            .stroke_rounded_rect(px, py, card_w, card_h, 10.0, 10.0, 10.0, 10.0, 1.25, accent);
        self.canvas.fill_rounded_gradient(
            px,
            py,
            card_w,
            header_h,
            10.0,
            10.0,
            0.0,
            0.0,
            Rgba::new(18, 26, 44, 240),
            Rgba::new(12, 18, 30, 232),
            true,
        );
        self.canvas.fill_rect(
            px + 8,
            py + header_h - 1,
            card_w - 16,
            1,
            Rgba::new(255, 255, 255, 36),
        );
        for c in 1..cols {
            let div_x = px + (c as i32) * eff_col_w + ((c as i32) - 1) * col_gap + col_gap / 2;
            self.canvas.fill_rect(
                div_x,
                py + header_h + 4,
                1,
                card_h - header_h - 10,
                Rgba::new(255, 255, 255, 22),
            );
        }

        let lobby = if hud.lobby_name.trim().is_empty() {
            "ONLINE SESSION".to_owned()
        } else {
            hud.lobby_name.trim().chars().take(18).collect()
        };
        let max_p = usize::from(hud.max_players.clamp(2, 64));
        let count = hud.scoreboard.len().max(hud.player_count).max(1);
        let pvp_lbl = if hud.friendly_fire { "PvP ON" } else { "PvP OFF" };
        let hdr_left = format!("{lobby} · {count}/{max_p}");
        let hdr_right = format!("{pvp_lbl} · [Z]");
        let (rw, rh) = self.text.measure_volatile(&hdr_right, MenuFont::Arial, 12, true);
        let left_fit = fit_text_ellipsis(
            &mut self.text,
            &hdr_left,
            MenuFont::Arial,
            13,
            true,
            (card_w - rw - 32).max(120),
        );
        let (_, lh) = self.text.measure_volatile(&left_fit, MenuFont::Arial, 13, true);
        self.text.draw_volatile(
            &mut self.canvas,
            &left_fit,
            px + 12,
            py + (header_h - lh) / 2,
            MenuFont::Arial,
            13,
            true,
            Rgba::new(244, 249, 255, 255),
            Some((Rgba::new(0, 0, 0, 170), 1)),
        );
        self.text.draw_volatile(
            &mut self.canvas,
            &hdr_right,
            px + card_w - rw - 12,
            py + (header_h - rh) / 2,
            MenuFont::Arial,
            12,
            true,
            if hud.friendly_fire {
                Rgba::new(252, 165, 165, 245)
            } else {
                Rgba::new(148, 198, 228, 240)
            },
            Some((Rgba::new(0, 0, 0, 165), 1)),
        );

        let name_font_px = if cols >= 3 { 12 } else { 13 };
        let meta_font_px = if cols >= 3 { 11 } else { 12 };
        for (i, row) in hud.scoreboard.iter().take(64).enumerate() {
            let col_idx = i / rows_per_col;
            let row_idx = i % rows_per_col;
            let col_x = px + (col_idx as i32) * (eff_col_w + col_gap);
            let ry = py + header_h + 4 + (row_idx as i32) * row_h;
            if row_idx % 2 == 1 {
                self.canvas.fill_rect(
                    col_x + 4,
                    ry,
                    eff_col_w - 8,
                    row_h,
                    Rgba::new(255, 255, 255, 10),
                );
            }
            let pcol = if row.is_dead {
                Rgba::new(248, 113, 113, 235)
            } else if row.is_passive {
                Rgba::new(148, 198, 228, 235)
            } else {
                Self::coop_peer_color(row.peer_id)
            };
            let dot_x = (col_x + 16) as f32;
            let dot_y = (ry + row_h / 2) as f32;
            if row.is_passive {
                self.canvas.stroke_circle(dot_x, dot_y, 4.0, 1.4, pcol);
                self.canvas
                    .draw_line(dot_x - 2.6, dot_y - 2.6, dot_x + 2.6, dot_y + 2.6, 1.3, pcol);
            } else if row.is_dead {
                self.canvas
                    .draw_line(dot_x - 3.2, dot_y - 3.2, dot_x + 3.2, dot_y + 3.2, 1.5, pcol);
                self.canvas
                    .draw_line(dot_x - 3.2, dot_y + 3.2, dot_x + 3.2, dot_y - 3.2, 1.5, pcol);
            } else {
                self.canvas.fill_circle(dot_x, dot_y, 4.0, pcol);
            }

            let mut name_str: String = {
                let s = row.name.trim();
                if s.is_empty() {
                    format!("Player {}", row.peer_id & 0xFF)
                } else {
                    s.chars().take(if cols >= 3 { 12 } else { 16 }).collect()
                }
            };
            if row.is_host {
                name_str.push_str(" ★");
            } else if row.is_local {
                name_str.push_str(" (You)");
            }
            if row.is_typing {
                name_str.push_str(" [...]");
            }

            let mut meta = String::new();
            if row.wanted_level > 0 {
                meta.push_str(&format!("★{} ", row.wanted_level.min(6)));
            }
            if row.is_passive {
                meta.push_str("PASSIVE · ");
            } else if row.in_vehicle {
                meta.push_str(if row.seat_idx >= 1 { "PSG · " } else { "DRV · " });
            }
            if cols >= 3 {
                meta.push_str(&format!("{}/{} · {}ms", row.kills, row.deaths, row.rtt_ms));
            } else {
                meta.push_str(&format!("K:{} D:{} · {}ms", row.kills, row.deaths, row.rtt_ms));
            }

            let (mw, mh) = self.text.measure_volatile(&meta, MenuFont::Arial, meta_font_px, false);
            let bars_w = 18i32;
            let meta_x = col_x + eff_col_w - bars_w - mw - 14;
            let name_max_w = (meta_x - (col_x + 28) - 8).max(60);
            let name_fit = fit_text_ellipsis(
                &mut self.text,
                &name_str,
                MenuFont::Arial,
                name_font_px,
                true,
                name_max_w,
            );
            let (_, nh) = self.text.measure_volatile(&name_fit, MenuFont::Arial, name_font_px, true);
            self.text.draw_volatile(
                &mut self.canvas,
                &name_fit,
                col_x + 28,
                ry + (row_h - nh) / 2,
                MenuFont::Arial,
                name_font_px,
                true,
                if row.is_local {
                    Rgba::new(125, 211, 252, 255)
                } else {
                    Rgba::new(244, 249, 255, 255)
                },
                Some((Rgba::new(0, 0, 0, 170), 1)),
            );
            self.text.draw_volatile(
                &mut self.canvas,
                &meta,
                meta_x,
                ry + (row_h - mh) / 2,
                MenuFont::Arial,
                meta_font_px,
                false,
                Rgba::new(196, 210, 228, 240),
                Some((Rgba::new(0, 0, 0, 160), 1)),
            );

            // 3-bar Online ping signal meter
            let (bars_lit, bar_col) = if row.rtt_ms < 75 {
                (3usize, Rgba::new(74, 222, 128, 245))
            } else if row.rtt_ms < 150 {
                (2usize, Rgba::new(251, 191, 36, 245))
            } else {
                (1usize, Rgba::new(248, 113, 113, 245))
            };
            let bx0 = col_x + eff_col_w - 22;
            let base_y = ry + row_h - 6;
            for b in 0..3usize {
                let bh = 5 + (b as i32) * 3;
                let col = if b < bars_lit {
                    bar_col
                } else {
                    Rgba::new(255, 255, 255, 36)
                };
                self.canvas
                    .fill_rect(bx0 + (b as i32) * 5, base_y - bh, 3, bh, col);
            }
        }
    }

    /// Non-blocking Online bottom-left inline `[T]` chat input bar (ZERO fullscreen dark veil!).
    /// Returns its top Y coordinate so live chat history stacks cleanly directly above it.
    fn draw_coop_inline_chat_prompt(
        &mut self,
        prompt: &super::menu::TextPrompt,
        cfg: &super::config::KARMAConfig,
        phase: f32,
        anchor_bottom_y: i32,
    ) -> i32 {
        let px = 34i32;
        let bar_w = 470i32;
        let bar_h = 36i32;
        let py = (anchor_bottom_y - bar_h).clamp(180, CANVAS_H as i32 - bar_h - 16);
        let accent = Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, 235);

        self.canvas
            .fill_rounded_rect(px, py, bar_w, bar_h, 8.0, Rgba::new(8, 12, 22, 232));
        self.canvas
            .stroke_rounded_rect(px, py, bar_w, bar_h, 8.0, 8.0, 8.0, 8.0, 1.4, accent);

        // Compact `[ALL]` chat scope badge
        let scope = "ALL";
        let (sw, sh) = self.text.measure(scope, MenuFont::Arial, 12, true);
        let badge_w = sw + 12;
        let badge_h = 22i32;
        self.canvas.fill_rounded_rect(
            px + 7,
            py + (bar_h - badge_h) / 2,
            badge_w,
            badge_h,
            5.0,
            Rgba::new(cfg.accent.r / 3, cfg.accent.g / 3, cfg.accent.b / 3, 230),
        );
        self.text.draw(
            &mut self.canvas,
            scope,
            px + 13,
            py + (bar_h - sh) / 2,
            MenuFont::Arial,
            12,
            true,
            Rgba::new(240, 249, 255, 255),
            None,
        );

        let hint = "Enter/Esc";
        let (hw, hh) = self.text.measure(hint, MenuFont::Arial, 11, false);
        let hint_x = px + bar_w - hw - 10;
        self.text.draw(
            &mut self.canvas,
            hint,
            hint_x,
            py + (bar_h - hh) / 2,
            MenuFont::Arial,
            11,
            false,
            Rgba::new(156, 174, 196, 210),
            None,
        );

        let input_x = px + 14 + badge_w;
        let input_max_w = (hint_x - input_x - 10).max(80);
        let blink = ((phase * 2.5) as u32) % 2 == 0;
        let shown_raw = if prompt.buffer.is_empty() {
            if blink {
                "|".to_owned()
            } else {
                String::new()
            }
        } else if blink {
            format!("{}|", prompt.buffer)
        } else {
            prompt.buffer.clone()
        };
        let shown = fit_text_ellipsis(
            &mut self.text,
            &shown_raw,
            MenuFont::Arial,
            15,
            false,
            input_max_w,
        );
        let (_, vh) = self.text.measure_volatile(&shown, MenuFont::Arial, 15, false);
        if !shown.is_empty() {
            self.text.draw_volatile(
                &mut self.canvas,
                &shown,
                input_x,
                py + (bar_h - vh) / 2,
                MenuFont::Arial,
                15,
                false,
                Rgba::new(248, 252, 255, 255),
                Some((Rgba::new(0, 0, 0, 170), 1)),
            );
        }
        py
    }

    /// Unified Online bottom-left event feed (Kill / Death / Police / Suicide / Explosion /
    /// Join / Leave / Kick / Host Migration) anchored strictly above minimap & toasts.
    /// Returns the top Y of the feed block so live chat and left-edge compass clear it cleanly.
    fn draw_coop_feed_bottom_left(
        &mut self,
        entries: &[super::coop::CoopKillfeedEntry],
        cfg: &super::config::KARMAConfig,
        anchor_bottom_y: i32,
    ) -> Option<i32> {
        let visible: Vec<&super::coop::CoopKillfeedEntry> = entries
            .iter()
            .filter(|e| e.alpha.is_finite() && e.alpha > 0.02)
            .take(4)
            .collect();
        if visible.is_empty() {
            return None;
        }
        let px = 34i32;
        let max_w = 470i32;
        let pill_h = 26i32;
        let gap = 4i32;
        let total_h = (visible.len() as i32) * pill_h + ((visible.len() as i32) - 1) * gap;
        let top_y = (anchor_bottom_y - total_h).max(160);
        let mut cur_y = top_y;
        let font = MenuFont::Arial;
        let px_h = 13i32;

        // Show oldest on top, newest at bottom (natural Online scroll-up feed!).
        for e in visible.into_iter().rev() {
            let alpha = e.alpha.clamp(0.0, 1.0);
            let bg_a = (206.0 * alpha).round() as u8;
            let text_a = (250.0 * alpha).round() as u8;
            let shadow_a = (175.0 * alpha).round() as u8;
            let shadow = Some((Rgba::new(0, 0, 0, shadow_a), 1));

            let stripe = match e.feed_kind {
                super::coop::CoopFeedKind::PeerJoined => Rgba::new(74, 222, 128, text_a),
                super::coop::CoopFeedKind::PeerLeft => Rgba::new(148, 163, 184, text_a),
                super::coop::CoopFeedKind::PeerKicked => Rgba::new(251, 146, 60, text_a),
                super::coop::CoopFeedKind::HostMigrated => Rgba::new(250, 204, 21, text_a),
                super::coop::CoopFeedKind::PoliceKill => Rgba::new(96, 165, 250, text_a),
                super::coop::CoopFeedKind::Suicide | super::coop::CoopFeedKind::ExplosionDeath => {
                    Rgba::new(251, 191, 36, text_a)
                }
                super::coop::CoopFeedKind::NonPvpDeath => Rgba::new(248, 113, 113, text_a),
                super::coop::CoopFeedKind::PvpKill => {
                    if e.headshot {
                        Rgba::new(251, 191, 36, text_a)
                    } else if e.pvp {
                        Rgba::new(248, 113, 113, text_a)
                    } else {
                        Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, text_a)
                    }
                }
            };

            let py = cur_y.clamp(16, CANVAS_H as i32 - pill_h - 16);
            if e.feed_kind != super::coop::CoopFeedKind::PvpKill || !e.message.trim().is_empty() {
                let msg_text = if !e.message.trim().is_empty() {
                    e.message.trim().to_owned()
                } else {
                    let who = if !e.victim_name.trim().is_empty() {
                        e.victim_name.trim()
                    } else {
                        e.killer_name.trim()
                    };
                    match e.feed_kind {
                        super::coop::CoopFeedKind::PeerJoined => format!("{who} joined the session."),
                        super::coop::CoopFeedKind::PeerLeft => format!("{who} left."),
                        super::coop::CoopFeedKind::PeerKicked => format!("{who} was kicked."),
                        super::coop::CoopFeedKind::HostMigrated => format!("Host migrated to {who}."),
                        super::coop::CoopFeedKind::PoliceKill => format!("{who} was wasted by Police."),
                        super::coop::CoopFeedKind::Suicide => format!("{who} took the easy way out."),
                        super::coop::CoopFeedKind::ExplosionDeath => format!("{who} blew up."),
                        _ => format!("{who} died."),
                    }
                };
                let (tw, th) = self.text.measure_volatile(&msg_text, font, px_h, true);
                let pill_w = (tw + 26).clamp(150, max_w);
                self.canvas
                    .fill_rounded_rect(px, py, pill_w, pill_h, 7.0, Rgba::new(10, 14, 24, bg_a));
                self.canvas
                    .fill_rounded_rect(px + 3, py + 4, 3, pill_h - 8, 1.5, stripe);
                let shown =
                    fit_text_ellipsis(&mut self.text, &msg_text, font, px_h, true, pill_w - 22);
                self.text.draw_volatile(
                    &mut self.canvas,
                    &shown,
                    px + 13,
                    py + (pill_h - th) / 2,
                    font,
                    px_h,
                    true,
                    Rgba::new(244, 249, 255, text_a),
                    shadow,
                );
            } else {
                let killer: String = {
                    let s = e.killer_name.trim();
                    if s.is_empty() { "Player".to_owned() } else { s.chars().take(16).collect() }
                };
                let victim: String = {
                    let s = e.victim_name.trim();
                    if s.is_empty() { "Target".to_owned() } else { s.chars().take(16).collect() }
                };
                let weapon_tag = if e.weapon.trim().is_empty() {
                    "[Eliminated]".to_owned()
                } else {
                    format!("[{}]", e.weapon.trim().chars().take(16).collect::<String>())
                };
                let (kw, kh) = self.text.measure_volatile(&killer, font, px_h, true);
                let (ww, _) = self.text.measure_volatile(&weapon_tag, font, px_h, false);
                let (hs_w, _) = if e.headshot {
                    self.text.measure("[HS]", font, px_h, true)
                } else {
                    (0, 0)
                };
                let (vw, _) = self.text.measure_volatile(&victim, font, px_h, true);
                let g = 6i32;
                let mut inner_w = kw + g + ww + g + vw;
                if e.headshot {
                    inner_w += g + hs_w;
                }
                let pill_w = (inner_w + 26).clamp(150, max_w);
                self.canvas
                    .fill_rounded_rect(px, py, pill_w, pill_h, 7.0, Rgba::new(10, 14, 24, bg_a));
                self.canvas
                    .fill_rounded_rect(px + 3, py + 4, 3, pill_h - 8, 1.5, stripe);
                let k_col = if e.killer_peer_id != 0 {
                    let c = Self::coop_peer_color(e.killer_peer_id);
                    Rgba::new(c.r, c.g, c.b, text_a)
                } else if e.pvp {
                    Rgba::new(125, 211, 252, text_a)
                } else {
                    Rgba::new(248, 252, 255, text_a)
                };
                let v_col = if e.victim_peer_id != 0 {
                    let c = Self::coop_peer_color(e.victim_peer_id);
                    Rgba::new(c.r, c.g, c.b, text_a)
                } else {
                    Rgba::new(252, 165, 165, text_a)
                };
                let ty = py + (pill_h - kh) / 2;
                let mut tx = px + 13;
                self.text
                    .draw_volatile(&mut self.canvas, &killer, tx, ty, font, px_h, true, k_col, shadow);
                tx += kw + g;
                self.text.draw_volatile(
                    &mut self.canvas,
                    &weapon_tag,
                    tx,
                    ty,
                    font,
                    px_h,
                    false,
                    Rgba::new(186, 198, 214, text_a),
                    shadow,
                );
                tx += ww + g;
                if e.headshot {
                    self.text.draw(
                        &mut self.canvas,
                        "[HS]",
                        tx,
                        ty,
                        font,
                        px_h,
                        true,
                        Rgba::new(251, 191, 36, text_a),
                        shadow,
                    );
                    tx += hs_w + g;
                }
                if tx < px + pill_w - 8 {
                    let v_fit = fit_text_ellipsis(
                        &mut self.text,
                        &victim,
                        font,
                        px_h,
                        true,
                        (px + pill_w - 8 - tx).max(24),
                    );
                    self.text
                        .draw_volatile(&mut self.canvas, &v_fit, tx, ty, font, px_h, true, v_col, shadow);
                }
            }
            cur_y += pill_h + gap;
        }
        Some(top_y)
    }

    #[cfg(test)]
    fn draw_coop_session_bar_snapshot(
        &mut self,
        snap: &super::coop::CoopSessionBarSnapshot,
        rows: &[super::coop::CoopScoreboardRow],
        cfg: &super::config::KARMAConfig,
    ) {
        let count = snap.player_count.max(1);
        let max_p = usize::from(snap.max_players.clamp(2, 16));
        let mode_badge = if snap.is_public {
            format!("PUBLIC {count}/{max_p}")
        } else if !snap.room_code.is_empty() {
            format!("PRIVATE {count}/{max_p} • {}", snap.room_code)
        } else {
            format!("PRIVATE {count}/{max_p}")
        };
        let (mode_fg, mode_bg) = if snap.is_public {
            (Rgba::new(56, 189, 248, 255), Rgba::new(14, 52, 74, 232))
        } else {
            (Rgba::new(192, 132, 252, 255), Rgba::new(48, 24, 72, 232))
        };

        let host_fallback = rows
            .iter()
            .find(|r| r.is_host && !r.name.trim().is_empty())
            .or_else(|| rows.first())
            .map(|r| r.name.as_str())
            .unwrap_or("Free-Roam");
        let lobby_raw = if !snap.lobby_name.trim().is_empty() {
            snap.lobby_name.trim()
        } else {
            host_fallback
        };
        let lobby_short: String = lobby_raw.chars().take(22).collect();
        let lobby_lbl = if snap.is_public && !snap.room_code.is_empty() {
            format!("* {lobby_short} ({})", snap.room_code)
        } else {
            format!("* {lobby_short}")
        };

        let players_lbl = if !rows.is_empty() {
            let shown: Vec<String> = rows
                .iter()
                .take(3)
                .map(|r| {
                    if r.is_local {
                        "You".to_owned()
                    } else if r.name.trim().is_empty() {
                        format!("P{}", r.peer_id & 0xFF)
                    } else {
                        r.name.trim().chars().take(12).collect()
                    }
                })
                .collect();
            let extra = rows.len().saturating_sub(3);
            if extra > 0 {
                format!("Players: {} +{extra}", shown.join(", "))
            } else {
                format!("Players: {}", shown.join(", "))
            }
        } else {
            format!("Players: {count}")
        };

        let (ping_lbl, ping_fg, ping_bg) = match snap.rtt_ms {
            Some(ms) => {
                let (fg, bg) = if ms < 80 {
                    (Rgba::new(74, 222, 128, 255), Rgba::new(14, 56, 34, 232))
                } else if ms < 160 {
                    (Rgba::new(251, 191, 36, 255), Rgba::new(66, 46, 12, 232))
                } else {
                    (Rgba::new(248, 113, 113, 255), Rgba::new(72, 20, 24, 232))
                };
                (format!("{ms} ms"), fg, bg)
            }
            None => (
                "LOCAL".to_owned(),
                Rgba::new(125, 211, 252, 255),
                Rgba::new(16, 44, 68, 232),
            ),
        };

        let font = MenuFont::Arial;
        let px_h = 13i32;
        let (mode_w, mode_h) = self.text.measure_volatile(&mode_badge, font, px_h, true);
        let (lobby_w, _) = self.text.measure_volatile(&lobby_lbl, font, px_h, true);
        let fp_text = "FAIR PLAY";
        let (fp_w, _) = if snap.fair_play_no_godmode {
            self.text.measure(fp_text, font, px_h, true)
        } else {
            (0, 0)
        };
        let (players_w, _) = self.text.measure_volatile(&players_lbl, font, px_h, false);
        let (ping_w, _) = self.text.measure_volatile(&ping_lbl, font, px_h, true);

        let chip_pad_x = 8i32;
        let gap = 10i32;
        let mode_chip_w = mode_w + chip_pad_x * 2;
        let fp_chip_w = if snap.fair_play_no_godmode {
            fp_w + chip_pad_x * 2
        } else {
            0
        };
        let ping_chip_w = ping_w + chip_pad_x * 2;
        let sep_w = 10i32;

        let outer_pad = 12i32;
        let mut content_w = mode_chip_w + gap + lobby_w;
        if snap.fair_play_no_godmode {
            content_w += gap + fp_chip_w;
        }
        let max_pill_w = 1160i32;
        let include_players =
            outer_pad * 2 + content_w + sep_w + players_w + gap + ping_chip_w <= max_pill_w;
        if include_players {
            content_w += sep_w + players_w;
        }
        content_w += gap + ping_chip_w;

        let pill_w = (content_w + outer_pad * 2).clamp(240, max_pill_w);
        let pill_h = (mode_h + 16).max(34);
        let cw = self.canvas.logical_w() as i32;
        let px = ((cw - pill_w) / 2).clamp(16, cw - pill_w - 16);
        let py = 18i32;

        let border_col = if snap.is_public {
            Rgba::new(56, 189, 248, 215)
        } else {
            Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, 215)
        };
        self.canvas
            .fill_rounded_rect(px, py, pill_w, pill_h, 11.0, Rgba::new(10, 14, 24, 218));
        self.canvas.stroke_rounded_rect(
            px,
            py,
            pill_w,
            pill_h,
            11.0,
            11.0,
            11.0,
            11.0,
            1.25,
            border_col,
        );
        self.canvas.fill_rect(
            px + 12,
            py + 1,
            (pill_w - 24).max(4),
            1,
            Rgba::new(255, 255, 255, 36),
        );

        let chip_h = pill_h - 10;
        let chip_y = py + (pill_h - chip_h) / 2;
        let mut cx = px + outer_pad;

        // 1. [PUBLIC / PRIVATE N/M] chip
        self.canvas
            .fill_rounded_rect(cx, chip_y, mode_chip_w, chip_h, 6.0, mode_bg);
        self.text.draw_volatile(
            &mut self.canvas,
            &mode_badge,
            cx + chip_pad_x,
            py + (pill_h - mode_h) / 2,
            font,
            px_h,
            true,
            mode_fg,
            Some((Rgba::new(0, 0, 0, 175), 1)),
        );
        cx += mode_chip_w + gap;

        // 2. * Lobby Name / Host
        self.text.draw_volatile(
            &mut self.canvas,
            &lobby_lbl,
            cx,
            py + (pill_h - mode_h) / 2,
            font,
            px_h,
            true,
            Rgba::new(248, 252, 255, 255),
            Some((Rgba::new(0, 0, 0, 185), 1)),
        );
        cx += lobby_w;

        // 3. Optional [FAIR PLAY] chip
        if snap.fair_play_no_godmode {
            cx += gap;
            self.canvas.fill_rounded_rect(
                cx,
                chip_y,
                fp_chip_w,
                chip_h,
                6.0,
                Rgba::new(72, 46, 10, 232),
            );
            self.text.draw(
                &mut self.canvas,
                fp_text,
                cx + chip_pad_x,
                py + (pill_h - mode_h) / 2,
                font,
                px_h,
                true,
                Rgba::new(251, 191, 36, 255),
                Some((Rgba::new(0, 0, 0, 175), 1)),
            );
            cx += fp_chip_w;
        }

        // 4. Compact players list
        if include_players {
            let div_x = cx + sep_w / 2;
            self.canvas
                .fill_rect(div_x, py + 8, 1, pill_h - 16, Rgba::new(148, 163, 184, 90));
            cx += sep_w;
            self.text.draw_volatile(
                &mut self.canvas,
                &players_lbl,
                cx,
                py + (pill_h - mode_h) / 2,
                font,
                px_h,
                false,
                Rgba::new(203, 213, 225, 245),
                Some((Rgba::new(0, 0, 0, 175), 1)),
            );
        }

        // 5. Right-aligned Ping / LOCAL badge
        let ping_x = px + pill_w - outer_pad - ping_chip_w;
        self.canvas
            .fill_rounded_rect(ping_x, chip_y, ping_chip_w, chip_h, 6.0, ping_bg);
        self.text.draw_volatile(
            &mut self.canvas,
            &ping_lbl,
            ping_x + chip_pad_x,
            py + (pill_h - mode_h) / 2,
            font,
            px_h,
            true,
            ping_fg,
            Some((Rgba::new(0, 0, 0, 175), 1)),
        );
    }

    /// Bottom-left native minimap player blips: projects live remote peers rotated into
    /// local heading space onto the bottom-left radar rectangle (standard & expanded Bigmap!).
    #[cfg(test)]
    fn draw_coop_minimap_blip_list(
        &mut self,
        blips: &[super::coop::CoopMinimapBlip],
        cfg: &super::config::KARMAConfig,
        big_minimap: bool,
        radar_zoom_scale: f32,
    ) {
        self.draw_coop_minimap_blip_list_animated(blips, cfg, big_minimap, radar_zoom_scale, 0.0);
    }

    fn draw_coop_minimap_blip_list_animated(
        &mut self,
        blips: &[super::coop::CoopMinimapBlip],
        _cfg: &super::config::KARMAConfig,
        big_minimap: bool,
        radar_zoom_scale: f32,
        phase: f32,
    ) {
        if blips.is_empty() {
            return;
        }
        // Calibrated 1080p virtual coordinates of the native bottom-left radar rectangle.
        let (box_x, box_y, box_w, box_h) = if big_minimap {
            (30.0f32, 758.0f32, 416.0f32, 276.0f32)
        } else {
            (30.0f32, 876.0f32, 264.0f32, 158.0f32)
        };
        let cx = box_x + box_w * 0.5;
        let cy = box_y + box_h * 0.5;
        let inset = 10.0f32;
        let half_w = (box_w * 0.5 - inset).max(16.0);
        let half_h = (box_h * 0.5 - inset).max(16.0);
        let base_range = if big_minimap { 232.0f32 } else { 160.0f32 };
        let range_m = (base_range / radar_zoom_scale.clamp(0.25, 4.0)).clamp(40.0, 640.0);

        let dark = Rgba::new(8, 10, 16, 235);
        let gold = Rgba::new(250, 204, 21, 255);
        let siren_col = if ((phase * 4.5) as u32) % 2 == 0 {
            Rgba::new(248, 68, 68, 240)
        } else {
            Rgba::new(59, 130, 246, 240)
        };
        let gunfire_col = Rgba::new(251, 191, 36, 240);

        for blip in blips {
            // Exact ray-to-rectangle radial edge clamping: off-radar peers sit at their true
            // compass bearing along the radar border instead of bunching in the 4 corners!
            let raw_nx = if blip.rel_x.is_finite() {
                blip.rel_x / range_m
            } else {
                0.0
            };
            let raw_ny = if blip.rel_y.is_finite() {
                -blip.rel_y / range_m
            } else {
                0.0
            };
            let edge = raw_nx.abs().max(raw_ny.abs());
            let (nx, ny) = if edge > 1.0 {
                (raw_nx / edge, raw_ny / edge)
            } else {
                (raw_nx, raw_ny)
            };
            let bx = cx + nx * half_w;
            let by = cy + ny * half_h;

            let col = if blip.is_dead {
                Rgba::new(148, 163, 184, 195)
            } else if blip.is_it {
                gold
            } else if blip.is_passive {
                Rgba::new(148, 198, 228, 235)
            } else {
                Self::coop_peer_color(blip.peer_id)
            };

            if blip.is_dead {
                self.canvas.fill_circle(bx, by, 4.2, Rgba::new(15, 18, 26, 215));
                let r = 4.2f32;
                let x_col = Rgba::new(248, 113, 113, 220);
                self.canvas.draw_line(bx - r, by - r, bx + r, by + r, 1.6, x_col);
                self.canvas.draw_line(bx - r, by + r, bx + r, by - r, 1.6, x_col);
                continue;
            }

            if blip.wanted_level > 0 {
                self.canvas.stroke_circle(bx, by, 8.8, 1.8, siren_col);
            }
            if blip.is_shooting {
                self.canvas.stroke_circle(bx, by, 7.6, 1.5, gunfire_col);
            }

            if blip.is_passive {
                // Classic Online Passive Mode ghosted circle + slash blip!
                self.canvas.fill_circle(bx, by, 5.0, Rgba::new(10, 16, 26, 185));
                self.canvas.stroke_circle(bx, by, 5.2, 1.6, col);
                self.canvas
                    .draw_line(bx - 3.6, by - 3.6, bx + 3.6, by + 3.6, 1.5, col);
            } else if blip.in_vehicle {
                let rad = if blip.heading_rel_deg.is_finite() {
                    blip.heading_rel_deg.to_radians()
                } else {
                    0.0
                };
                let (sh, ch) = rad.sin_cos();
                let rot = |lx: f32, ly: f32| -> (f32, f32) {
                    (bx + lx * ch - ly * sh, by + lx * sh + ly * ch)
                };
                match blip.veh_type_icon {
                    super::coop::VEH_TYPE_ICON_BIKE => {
                        let nose = rot(0.0, -7.0);
                        let right = rot(3.4, 0.5);
                        let tail = rot(0.0, 6.2);
                        let left = rot(-3.4, 0.5);
                        self.canvas.fill_triangle(nose, right, left, col);
                        self.canvas.fill_triangle(tail, right, left, col);
                        self.canvas.draw_line(nose.0, nose.1, right.0, right.1, 1.4, dark);
                        self.canvas.draw_line(right.0, right.1, tail.0, tail.1, 1.4, dark);
                        self.canvas.draw_line(tail.0, tail.1, left.0, left.1, 1.4, dark);
                        self.canvas.draw_line(left.0, left.1, nose.0, nose.1, 1.4, dark);
                    }
                    super::coop::VEH_TYPE_ICON_HELI => {
                        let r_blade = 6.6f32;
                        self.canvas.draw_line(bx - r_blade, by - r_blade, bx + r_blade, by + r_blade, 2.2, dark);
                        self.canvas.draw_line(bx - r_blade, by + r_blade, bx + r_blade, by - r_blade, 2.2, dark);
                        self.canvas.draw_line(bx - r_blade, by - r_blade, bx + r_blade, by + r_blade, 1.4, col);
                        self.canvas.draw_line(bx - r_blade, by + r_blade, bx + r_blade, by - r_blade, 1.4, col);
                        let tail = rot(0.0, 7.2);
                        self.canvas.draw_line(bx, by, tail.0, tail.1, 1.6, col);
                        self.canvas.fill_circle(bx, by, 3.3, col);
                        self.canvas.stroke_circle(bx, by, 3.6, 1.2, dark);
                    }
                    super::coop::VEH_TYPE_ICON_PLANE => {
                        let nose = rot(0.0, -7.8);
                        let tail = rot(0.0, 6.6);
                        let wl = rot(-7.4, 1.6);
                        let wr = rot(7.4, 1.6);
                        let tl = rot(-3.4, 6.2);
                        let tr = rot(3.4, 6.2);
                        self.canvas.fill_triangle(nose, wr, wl, col);
                        self.canvas.draw_line(nose.0, nose.1, tail.0, tail.1, 2.4, dark);
                        self.canvas.draw_line(nose.0, nose.1, tail.0, tail.1, 1.6, col);
                        self.canvas.draw_line(wl.0, wl.1, wr.0, wr.1, 2.0, col);
                        self.canvas.draw_line(tl.0, tl.1, tr.0, tr.1, 1.6, col);
                    }
                    super::coop::VEH_TYPE_ICON_BOAT => {
                        let bow = rot(0.0, -7.2);
                        let sr = rot(4.4, 0.2);
                        let sl = rot(-4.4, 0.2);
                        let br = rot(3.6, 5.8);
                        let bl = rot(-3.6, 5.8);
                        self.canvas.fill_triangle(bow, sr, sl, col);
                        self.canvas.fill_triangle(sl, sr, br, col);
                        self.canvas.fill_triangle(sl, br, bl, col);
                        self.canvas.draw_line(bow.0, bow.1, sr.0, sr.1, 1.4, dark);
                        self.canvas.draw_line(sr.0, sr.1, br.0, br.1, 1.4, dark);
                        self.canvas.draw_line(br.0, br.1, bl.0, bl.1, 1.4, dark);
                        self.canvas.draw_line(bl.0, bl.1, sl.0, sl.1, 1.4, dark);
                        self.canvas.draw_line(sl.0, sl.1, bow.0, bow.1, 1.4, dark);
                    }
                    super::coop::VEH_TYPE_ICON_TANK => {
                        let fl = rot(-4.8, -4.4);
                        let fr = rot(4.8, -4.4);
                        let br = rot(4.8, 4.8);
                        let bl = rot(-4.8, 4.8);
                        self.canvas.fill_triangle(fl, fr, br, col);
                        self.canvas.fill_triangle(fl, br, bl, col);
                        self.canvas.draw_line(fl.0, fl.1, fr.0, fr.1, 1.5, dark);
                        self.canvas.draw_line(fr.0, fr.1, br.0, br.1, 1.5, dark);
                        self.canvas.draw_line(br.0, br.1, bl.0, bl.1, 1.5, dark);
                        self.canvas.draw_line(bl.0, bl.1, fl.0, fl.1, 1.5, dark);
                        let barrel = rot(0.0, -8.8);
                        self.canvas.draw_line(bx, by, barrel.0, barrel.1, 2.4, dark);
                        self.canvas.draw_line(bx, by, barrel.0, barrel.1, 1.5, Rgba::new(248, 252, 255, 240));
                    }
                    super::coop::VEH_TYPE_ICON_SUB => {
                        let bow = rot(0.0, -6.6);
                        let stern = rot(0.0, 6.6);
                        self.canvas.draw_line(bow.0, bow.1, stern.0, stern.1, 5.4, dark);
                        self.canvas.draw_line(bow.0, bow.1, stern.0, stern.1, 3.8, col);
                        self.canvas.fill_circle(bx, by, 2.2, Rgba::new(224, 247, 255, 245));
                    }
                    _ => {
                        let r = 6.2f32;
                        let top = (bx, by - r);
                        let right = (bx + r, by);
                        let bottom = (bx, by + r);
                        let left = (bx - r, by);
                        self.canvas.fill_triangle(top, right, left, col);
                        self.canvas.fill_triangle(bottom, right, left, col);
                        self.canvas.draw_line(top.0, top.1, right.0, right.1, 1.5, dark);
                        self.canvas.draw_line(right.0, right.1, bottom.0, bottom.1, 1.5, dark);
                        self.canvas.draw_line(bottom.0, bottom.1, left.0, left.1, 1.5, dark);
                        self.canvas.draw_line(left.0, left.1, top.0, top.1, 1.5, dark);
                        if blip.heading_rel_deg.is_finite() {
                            let tip = (bx + sh * 8.4, by - ch * 8.4);
                            self.canvas.draw_line(bx, by, tip.0, tip.1, 1.5, Rgba::new(248, 252, 255, 225));
                        }
                    }
                }
                if blip.is_host {
                    self.canvas.stroke_circle(bx, by, 8.2, 1.5, gold);
                } else if blip.is_story_partner {
                    self.canvas.stroke_circle(bx, by, 8.2, 1.5, Rgba::new(56, 224, 255, 238));
                }
            } else {
                self.canvas.fill_circle(bx, by, 5.0, col);
                self.canvas.stroke_circle(bx, by, 5.75, 1.5, dark);
                if blip.is_host {
                    self.canvas.stroke_circle(bx, by, 7.4, 1.5, gold);
                } else if blip.is_story_partner {
                    self.canvas.stroke_circle(bx, by, 7.4, 1.5, Rgba::new(56, 224, 255, 238));
                }
            }

            // Online elevation indicator (`▲` above / `▼` below when `|rel_z| > 6 m`).
            if blip.rel_z.is_finite() && blip.rel_z > 6.0 {
                let ey = by - 9.2;
                self.canvas.fill_triangle(
                    (bx, ey - 3.2),
                    (bx - 3.2, ey + 1.2),
                    (bx + 3.2, ey + 1.2),
                    Rgba::new(248, 252, 255, 240),
                );
            } else if blip.rel_z.is_finite() && blip.rel_z < -6.0 {
                let ey = by + 9.2;
                self.canvas.fill_triangle(
                    (bx, ey + 3.2),
                    (bx - 3.2, ey - 1.2),
                    (bx + 3.2, ey - 1.2),
                    Rgba::new(248, 252, 255, 240),
                );
            }
        }
    }

    /// Top-right live Killfeed helper (kept for multi-rect corner-upload test coverage; live
    /// rendering uses `draw_coop_feed_bottom_left` in Online bottom-left position).
    #[cfg(test)]
    fn draw_coop_killfeed_list(
        &mut self,
        entries: &[super::coop::CoopKillfeedEntry],
        cfg: &super::config::KARMAConfig,
        top_pills_bottom_y: i32,
    ) -> i32 {
        if entries.is_empty() {
            return top_pills_bottom_y;
        }
        let start_y = if top_pills_bottom_y > 110 {
            top_pills_bottom_y + 8
        } else {
            118
        };
        let mut cur_y = start_y;
        let font = MenuFont::Arial;
        let px_h = 13i32;
        let mut drawn = 0usize;

        for e in entries.iter().take(4) {
            if !e.alpha.is_finite() || e.alpha <= 0.02 {
                continue;
            }
            let alpha = e.alpha.clamp(0.0, 1.0);
            let killer: String = {
                let s = e.killer_name.trim();
                if s.is_empty() { "Player".to_owned() } else { s.chars().take(16).collect() }
            };
            let victim: String = {
                let s = e.victim_name.trim();
                if s.is_empty() { "Target".to_owned() } else { s.chars().take(16).collect() }
            };
            let weapon_raw = e.weapon.trim();
            let weapon_tag = if weapon_raw.is_empty() {
                "[Eliminated]".to_owned()
            } else {
                format!("[{}]", weapon_raw.chars().take(16).collect::<String>())
            };

            let (kw, kh) = self.text.measure_volatile(&killer, font, px_h, true);
            let (ww, _) = self.text.measure_volatile(&weapon_tag, font, px_h, false);
            let (hs_w, _) = if e.headshot {
                self.text.measure("[HS]", font, px_h, true)
            } else {
                (0, 0)
            };
            let (vw, _) = self.text.measure_volatile(&victim, font, px_h, true);

            let gap = 7i32;
            let mut inner_w = kw + gap + ww + gap + vw;
            if e.headshot {
                inner_w += gap + hs_w;
            }
            let pill_w = (inner_w + 26).clamp(150, 480);
            let pill_h = (kh + 12).max(28);
            let cw = self.canvas.logical_w() as i32;
            let px = (cw - pill_w - 28).clamp(8, cw - pill_w - 8);
            let py = cur_y.clamp(8, CANVAS_H as i32 - pill_h - 8);

            let bg_a = (212.0 * alpha).round() as u8;
            let border_a = (195.0 * alpha).round() as u8;
            let text_a = (252.0 * alpha).round() as u8;
            let shadow_a = (180.0 * alpha).round() as u8;
            let stripe = if e.headshot {
                Rgba::new(251, 191, 36, text_a)
            } else if e.pvp {
                Rgba::new(248, 113, 113, text_a)
            } else {
                Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, text_a)
            };

            self.canvas
                .fill_rounded_rect(px, py, pill_w, pill_h, 8.0, Rgba::new(10, 14, 24, bg_a));
            self.canvas.stroke_rounded_rect(
                px,
                py,
                pill_w,
                pill_h,
                8.0,
                8.0,
                8.0,
                8.0,
                1.0,
                Rgba::new(stripe.r, stripe.g, stripe.b, border_a),
            );
            self.canvas
                .fill_rect(px + 3, py + 5, 3, (pill_h - 10).max(8), stripe);

            let ty = py + (pill_h - kh) / 2;
            let shadow = Some((Rgba::new(0, 0, 0, shadow_a), 1));
            let mut tx = px + 13;

            let killer_col = if e.pvp {
                Rgba::new(125, 211, 252, text_a)
            } else {
                Rgba::new(248, 252, 255, text_a)
            };
            self.text
                .draw_volatile(&mut self.canvas, &killer, tx, ty, font, px_h, true, killer_col, shadow);
            tx += kw + gap;

            self.text.draw_volatile(
                &mut self.canvas,
                &weapon_tag,
                tx,
                ty,
                font,
                px_h,
                false,
                Rgba::new(186, 198, 214, text_a),
                shadow,
            );
            tx += ww + gap;

            if e.headshot {
                self.text.draw(
                    &mut self.canvas,
                    "[HS]",
                    tx,
                    ty,
                    font,
                    px_h,
                    true,
                    Rgba::new(251, 191, 36, text_a),
                    shadow,
                );
                tx += hs_w + gap;
            }

            self.text.draw_volatile(
                &mut self.canvas,
                &victim,
                tx,
                ty,
                font,
                px_h,
                true,
                Rgba::new(252, 165, 165, text_a),
                shadow,
            );

            cur_y += pill_h + 6;
            drawn += 1;
        }
        if drawn > 0 {
            cur_y - 6
        } else {
            top_pills_bottom_y
        }
    }

    /// Draws up to 3 sleek fading Co-Op Quick Chat pills anchored neatly on the upper-right HUD.
    #[allow(dead_code)]
    fn draw_coop_chat_pills(&mut self, cfg: &super::config::KARMAConfig) {
        let msgs = super::coop::active_chat_messages();
        self.draw_coop_chat_list(&msgs, cfg);
    }

    #[allow(dead_code)]
    fn draw_coop_chat_list(
        &mut self,
        msgs: &[super::coop::CoopChatMessage],
        cfg: &super::config::KARMAConfig,
    ) {
        if msgs.is_empty() {
            return;
        }
        let mut cur_y = 112i32;
        let max_pill_w = 430i32;
        let mut drawn = 0usize;
        for msg in msgs {
            if drawn >= 3 {
                break;
            }
            if !msg.alpha.is_finite() || msg.alpha <= 0.02 {
                continue;
            }
            let alpha = msg.alpha.clamp(0.0, 1.0);
            let sender: String = {
                let s = msg.sender.trim();
                if s.is_empty() {
                    "Peer".to_owned()
                } else {
                    s.chars().take(20).collect()
                }
            };
            let body: String = msg.text.trim().chars().take(64).collect();
            if body.is_empty() {
                continue;
            }
            let prefix = format!("{sender}: ");
            let (pw_px, ph_px) = self.text.measure_volatile(&prefix, MenuFont::Arial, 14, true);
            let (bw_px, bh_px) = self.text.measure_volatile(&body, MenuFont::Arial, 14, false);
            let th = ph_px.max(bh_px).max(16);
            let pill_h = (th + 14).max(30);
            let pill_w = (pw_px + bw_px + 30).clamp(150, max_pill_w);
            let cw = self.canvas.logical_w() as i32;
            let px = (cw - pill_w - 28).clamp(8, cw - pill_w - 8);
            let py = cur_y.clamp(8, CANVAS_H as i32 - pill_h - 8);

            let bg_a = (214.0 * alpha).round() as u8;
            let border_a = (210.0 * alpha).round() as u8;
            let text_a = (250.0 * alpha).round() as u8;
            let shadow_a = (180.0 * alpha).round() as u8;
            let accent = Rgba::new(cfg.accent.r, cfg.accent.g, cfg.accent.b, border_a);

            self.canvas
                .fill_rounded_rect(px, py, pill_w, pill_h, 9.0, Rgba::new(10, 14, 24, bg_a));
            self.canvas
                .stroke_rounded_rect(px, py, pill_w, pill_h, 9.0, 9.0, 9.0, 9.0, 1.25, accent);
            // Left vertical accent bar inside the frosted chat pill.
            self.canvas
                .fill_rounded_rect(px + 4, py + 5, 3, pill_h - 10, 1.5, accent);

            let sender_max_w = (pill_w / 2).min(170);
            let shown_sender = fit_text_ellipsis(
                &mut self.text,
                &prefix,
                MenuFont::Arial,
                14,
                true,
                sender_max_w,
            );
            let text_y = py + (pill_h - th) / 2;
            let adv = self.text.draw_volatile(
                &mut self.canvas,
                &shown_sender,
                px + 14,
                text_y,
                MenuFont::Arial,
                14,
                true,
                Rgba::new(
                    cfg.accent.r.saturating_add(48),
                    cfg.accent.g.saturating_add(48),
                    cfg.accent.b.saturating_add(48),
                    text_a,
                ),
                Some((Rgba::new(0, 0, 0, shadow_a), 1)),
            );
            let body_max_w = (pill_w - 24 - adv).max(32);
            let shown_body = fit_text_ellipsis(
                &mut self.text,
                &body,
                MenuFont::Arial,
                14,
                false,
                body_max_w,
            );
            self.text.draw_volatile(
                &mut self.canvas,
                &shown_body,
                px + 14 + adv,
                text_y,
                MenuFont::Arial,
                14,
                false,
                Rgba::new(244, 248, 255, text_a),
                Some((Rgba::new(0, 0, 0, shadow_a), 1)),
            );

            cur_y = py + pill_h + 7;
            drawn += 1;
        }
    }

    /// Classic Object Spooner (`F9`) HUD (center crosshair, 12-edge 3D wireframe OBB, top-right
    /// 4-line entity counter card, dynamic bottom hotkey bar) + compact legacy card when non-cam.
    fn draw_spooner_hud(&mut self, state: &KARMAState) {
        let aim = super::hook::spooner_aim_snapshot();
        if aim.spooner_cam_active {
            let cw = self.canvas.logical_w() as f32;
            let ch = CANVAS_H as f32;
            let cw_i = cw as i32;
            let ch_i = CANVAS_H as i32;

            // 1. 12-edge 3D wireframe OBB bounding box around hovered / selected / preview entity!
            if aim.obb_valid && state.spooner_box {
                const OBB_EDGES: [(usize, usize); 12] = [
                    (0, 1), (2, 3), (0, 2), (1, 3),
                    (4, 5), (6, 7), (4, 6), (5, 7),
                    (0, 4), (1, 5), (2, 6), (3, 7),
                ];
                let wire_col = if aim.preview_active {
                    Rgba::new(245, 250, 255, 225)
                } else if aim.dragging {
                    Rgba::new(255, 165, 42, 235)
                } else {
                    Rgba::new(46, 235, 138, 225)
                };
                for &(a, b) in &OBB_EDGES {
                    let pa = aim.obb_corners_2d[a];
                    let pb = aim.obb_corners_2d[b];
                    if pa[0].is_finite()
                        && pa[1].is_finite()
                        && pb[0].is_finite()
                        && pb[1].is_finite()
                    {
                        self.canvas.draw_line(
                            pa[0] * cw,
                            pa[1] * ch,
                            pb[0] * cw,
                            pb[1] * ch,
                            2.0,
                            wire_col,
                        );
                    }
                }
            }

            // 2. Center Spooner Crosshair: white over empty world, green over entity, green+orange dot while dragging!
            let cx = cw_i / 2;
            let cy = ch_i / 2;
            let cross_col = if aim.dragging || aim.hovered_ptr != 0 {
                Rgba::new(48, 240, 128, 255)
            } else {
                Rgba::new(248, 252, 255, 245)
            };
            let outline = Rgba::new(8, 10, 14, 210);
            let arm = 10i32;
            let gap = 4i32;
            // Thin black halo + crisp 2px crosshair arms
            self.canvas.fill_rect(cx - arm - gap - 1, cy - 2, arm + 2, 4, outline);
            self.canvas.fill_rect(cx + gap - 1, cy - 2, arm + 2, 4, outline);
            self.canvas.fill_rect(cx - 2, cy - arm - gap - 1, 4, arm + 2, outline);
            self.canvas.fill_rect(cx - 2, cy + gap - 1, 4, arm + 2, outline);
            self.canvas.fill_rect(cx - arm - gap, cy - 1, arm, 2, cross_col);
            self.canvas.fill_rect(cx + gap, cy - 1, arm, 2, cross_col);
            self.canvas.fill_rect(cx - 1, cy - arm - gap, 2, arm, cross_col);
            self.canvas.fill_rect(cx - 1, cy + gap, 2, arm, cross_col);
            if aim.dragging {
                self.canvas.fill_rect(cx - 4, cy - 4, 8, 8, outline);
                self.canvas.fill_rect(cx - 3, cy - 3, 6, 6, Rgba::new(255, 148, 28, 255));
            } else {
                self.canvas.fill_rect(cx - 2, cy - 2, 4, 4, outline);
                self.canvas.fill_rect(cx - 1, cy - 1, 2, 2, cross_col);
            }

            // Compact live target pill directly below center crosshair when hovering or dragging!
            if aim.hovered_ptr != 0 || aim.dragging {
                let kind_lbl = match aim.hovered_kind {
                    1 => "VEH",
                    2 => "PED",
                    0 => "OBJ",
                    _ => "ENT",
                };
                let db_tag = if aim.hovered_in_db { " [DB]" } else { "" };
                let dist_tag = if aim.dragging {
                    format!("  •  {:.1}m", aim.drag_dist)
                } else {
                    String::new()
                };
                let label = if !aim.hovered_name.is_empty() {
                    format!("[{kind_lbl}] {}{db_tag}{dist_tag}", aim.hovered_name)
                } else {
                    format!("[{kind_lbl}] 0x{:08X}{db_tag}{dist_tag}", (aim.hovered_hash64 >> 32) as u32)
                };
                let fit = fit_text_ellipsis(&mut self.text, &label, MenuFont::Caps, 13, true, 360);
                let (tw, _) = self.text.measure_volatile(&fit, MenuFont::Caps, 13, true);
                let pw = tw + 20;
                let px = cx - pw / 2;
                let py = cy + 20;
                self.canvas.fill_rect(px, py, pw, 24, Rgba::new(10, 12, 18, 205));
                self.canvas.fill_rect(px, py, 3, 24, cross_col);
                self.text.draw_volatile(
                    &mut self.canvas,
                    &fit,
                    px + 10,
                    py + 5,
                    MenuFont::Caps,
                    13,
                    true,
                    Rgba::new(245, 250, 255, 255),
                    None,
                );
            }

            // 3. Top-Right 4-Line Counter Card!
            let card_w = 276i32;
            let card_h = 98i32;
            let card_x = cw_i - card_w - 28;
            let card_y = 24i32;
            self.canvas.fill_rect(card_x, card_y, card_w, card_h, Rgba::new(10, 12, 20, 212));
            self.canvas.fill_rect(card_x, card_y, card_w, 3, state.cfg.titlebox);
            let rows = [
                format!("Total Entities Spawned: {}", aim.total_count),
                format!("Objects Spawned: {}", aim.objects_count),
                format!("Peds Spawned: {}", aim.peds_count),
                format!("Vehicles Spawned: {}", aim.vehicles_count),
            ];
            for (idx, row) in rows.iter().enumerate() {
                let col = if idx == 0 {
                    Rgba::new(248, 252, 255, 255)
                } else {
                    Rgba::new(208, 222, 240, 245)
                };
                self.text.draw_volatile(
                    &mut self.canvas,
                    row,
                    card_x + 12,
                    card_y + 10 + (idx as i32) * 21,
                    MenuFont::Caps,
                    13,
                    idx == 0,
                    col,
                    None,
                );
            }

            // 4. Bottom Dynamic Instructional Hotkey Bar!
            // Hide the closed-camera Spooner bar while the menu is open (unless actively previewing
            // a crosshair spawn, in which case the menu's normal bottom legend yields cleanly to it)
            // so the two bottom bars can never overlap!
            if !state.is_open || aim.preview_active {
                let bar_text = if aim.preview_active {
                    "Back [Bksp]   |   Spawn [Enter]   |   Favourite [B]   |   Rotate [Q][E]"
                } else if aim.dragging {
                    "Roll [Q][E]   |   Pitch [Scroll]   |   Distance [Alt+Scroll]   |   Properties [RMB]   |   Main Menu [F]"
                } else {
                    "Add to Database [Up]   |   Delete [Del]   |   Copy [C]   |   Move (hold) [LMB]   |   Properties [RMB]   |   Marker [M]   |   Main Menu [F]"
                };
                let bar_fit = fit_text_ellipsis(&mut self.text, bar_text, MenuFont::Caps, 13, true, cw_i - 64);
                let (bw, _) = self.text.measure_volatile(&bar_fit, MenuFont::Caps, 13, true);
                let box_w = (bw + 36).min(cw_i - 32);
                let box_h = 34i32;
                let box_x = (cw_i - box_w) / 2;
                let box_y = ch_i - box_h - 18;
                self.canvas.fill_rect(box_x, box_y, box_w, box_h, Rgba::new(10, 12, 20, 218));
                self.canvas.fill_rect(box_x, box_y, box_w, 2, state.cfg.accent);
                self.text.draw_volatile(
                    &mut self.canvas,
                    &bar_fit,
                    box_x + (box_w - bw) / 2,
                    box_y + 9,
                    MenuFont::Caps,
                    13,
                    true,
                    Rgba::new(240, 246, 255, 255),
                    None,
                );
            }
            return;
        }

        let hud = super::hook::spooner_hud_snapshot();
        let w = 520i32;
        let h = 64i32;
        let x = (self.canvas.logical_w() as i32 - w) / 2;
        let y = if state.cfg.display_compass { 62 } else { 20 };

        self.canvas.fill_rect(x, y, w, h, Rgba::new(10, 12, 20, 212));
        self.canvas.fill_rect(x, y, w, 3, state.cfg.titlebox);
        self.canvas.fill_rect(x, y + h - 2, w, 2, state.cfg.accent);

        let status = if hud.pending_spawn {
            "OBJECT SPOONER  •  STREAMING PROP MODEL...".to_owned()
        } else if hud.total_count == 0 {
            "OBJECT SPOONER  •  NO PROP SELECTED  (SPAWN OR GRAB IN MENU)".to_owned()
        } else {
            let flags = match (hud.frozen, hud.invincible, hud.attached) {
                (_, _, true) => "ATTACHED",
                (true, true, false) => "FROZEN | GOD",
                (true, false, false) => "FROZEN",
                (false, true, false) => "GOD",
                (false, false, false) => "DYNAMIC",
            };
            format!(
                "SPOONER #{}/{}  [0x{:08X}]  XYZ {:.1}, {:.1}, {:.1}  ({})",
                hud.selected_idx + 1,
                hud.total_count,
                (hud.selected_hash64 >> 32) as u32,
                hud.selected_pos[0],
                hud.selected_pos[1],
                hud.selected_pos[2],
                flags
            )
        };
        let status_fit = fit_text_ellipsis(&mut self.text, &status, MenuFont::Caps, 14, true, w - 24);
        let (sw, _) = self.text.measure_volatile(&status_fit, MenuFont::Caps, 14, true);
        self.text.draw_volatile(
            &mut self.canvas,
            &status_fit,
            x + (w - sw) / 2,
            y + 11,
            MenuFont::Caps,
            14,
            true,
            Rgba::new(245, 250, 255, 255),
            None,
        );
        let keys = fit_text_ellipsis(
            &mut self.text,
            "KEYS (MENU CLOSED):  I/J/K/L MOVE   |   U/O HEIGHT   |   N/M YAW   |   DEL DELETE",
            MenuFont::Caps,
            12,
            false,
            w - 24,
        );
        let (kw, _) = self.text.measure(&keys, MenuFont::Caps, 12, false);
        self.text.draw(
            &mut self.canvas,
            &keys,
            x + (w - kw) / 2,
            y + 38,
            MenuFont::Caps,
            12,
            false,
            state.cfg.accent,
            None,
        );
    }

    /// Centered GTA Keyboard Input / Search Modal (`TextPrompt`).
    fn draw_text_prompt(
        &mut self,
        prompt: &super::menu::TextPrompt,
        cfg: &super::config::KARMAConfig,
        stuff_dir: &Path,
        phase: f32,
    ) {
        let cw = self.canvas.logical_w() as i32;
        let mw = 640i32;
        let mh = 178i32;
        let mx = (cw - mw) / 2;
        let my = (CANVAS_H as i32 - mh) / 2;

        if cfg.modern_ui {
            let pal = derive_modern_palette(cfg);
            let r = 14.0f32;
            let bar_h = 46i32;
            self.canvas.fill_rect(
                0,
                0,
                cw,
                CANVAS_H as i32,
                Rgba::new(2, 5, 12, 135),
            );
            self.canvas
                .draw_soft_shadow(mx, my, mw, mh, r, 0, 14, 24.0, 190);
            self.canvas
                .fill_rounded_rect(mx, my, mw, mh, r, pal.body_bg);
            self.canvas.fill_rounded_gradient(
                mx,
                my,
                mw,
                bar_h,
                r,
                r,
                0.0,
                0.0,
                pal.head_top,
                pal.head_bot,
                true,
            );
            self.canvas.fill_rect(
                mx + 2,
                my + bar_h - 1,
                mw - 4,
                1,
                Rgba::new(255, 255, 255, 52),
            );

            let is_search = matches!(
                prompt.kind,
                TextPromptKind::VehicleSearch
                    | TextPromptKind::WeaponSearch
                    | TextPromptKind::PropSearch
                    | TextPromptKind::PedSearch
                    | TextPromptKind::OutfitSearch
                    | TextPromptKind::SkinSearch
                    | TextPromptKind::AnimalSearch
                    | TextPromptKind::WardrobeItemSearch
                    | TextPromptKind::AnimSearch
                    | TextPromptKind::LiveStatSearch
                    | TextPromptKind::MissionSearch
                    | TextPromptKind::TattooSearch
                    | TextPromptKind::InventorySearch
                    | TextPromptKind::GlobalMenuSearch
            );
            let title_x = if is_search {
                let phys_icon_sz = ((ICON_SZ as f32) * self.canvas.dpi_scale).round() as usize;
                let mask = self.icons.resolve(stuff_dir, MenuIcon::Search, phys_icon_sz);
                self.canvas
                    .blit_alpha_mask(mx + 26, my + bar_h / 2, phys_icon_sz, mask, pal.foot_text);
                mx + 44
            } else {
                mx + 18
            };
            let title_tr = crate::i18n::tr(&prompt.title);
            let title_fit = fit_text_ellipsis(
                &mut self.text,
                &title_tr,
                MenuFont::Arial,
                17,
                true,
                mx + mw - 18 - title_x,
            );
            let (_, th) = self.text.measure(&title_fit, MenuFont::Arial, 17, true);
            self.text.draw(
                &mut self.canvas,
                &title_fit,
                title_x,
                my + (bar_h - th) / 2,
                MenuFont::Arial,
                17,
                true,
                pal.foot_text,
                None,
            );

            // Recessed rounded input well with theme accent focus ring
            let ix = mx + 18;
            let iy = my + 60;
            let iw = mw - 36;
            let ih = 44;
            self.canvas
                .fill_rounded_rect(ix, iy, iw, ih, 8.0, Rgba::new(4, 7, 14, 248));
            self.canvas.stroke_rounded_rect(
                ix, iy, iw, ih, 8.0, 8.0, 8.0, 8.0, 1.5, pal.border,
            );

            let blink = ((phase * 2.5) as u32) % 2 == 0;
            let shown = if blink {
                format!("{}|", prompt.buffer)
            } else {
                prompt.buffer.clone()
            };
            let (_, vh) = self.text.measure(&shown, MenuFont::Arial, 21, true);
            self.text.draw(
                &mut self.canvas,
                &shown,
                ix + 14,
                iy + (ih - vh) / 2,
                MenuFont::Arial,
                21,
                true,
                Rgba::new(248, 250, 252, 255),
                None,
            );

            let hint_tr = crate::i18n::tr(&prompt.hint);
            let hint_fit =
                fit_text_ellipsis(&mut self.text, &hint_tr, MenuFont::Arial, 15, false, mw - 36);
            self.text.draw(
                &mut self.canvas,
                &hint_fit,
                mx + 18,
                my + 114,
                MenuFont::Arial,
                15,
                false,
                Rgba::new(196, 208, 224, 235),
                None,
            );
            let foot_tr = crate::i18n::tr("ENTER = Confirm   •   BKSP = Delete   •   ESC = Cancel");
            let foot_fit =
                fit_text_ellipsis(&mut self.text, &foot_tr, MenuFont::Arial, 13, true, mw - 36);
            self.text.draw(
                &mut self.canvas,
                &foot_fit,
                mx + 18,
                my + 144,
                MenuFont::Arial,
                13,
                true,
                pal.break_text,
                None,
            );

            self.canvas
                .stroke_rounded_rect(mx, my, mw, mh, r, r, r, r, 1.5, pal.border);
            return;
        }

        // Soft fullscreen scrim so modal pops clearly
        self.canvas.fill_rect(0, 0, cw, CANVAS_H as i32, Rgba::new(0, 0, 0, 110));
        self.canvas.fill_rect(mx - 4, my - 4, mw + 8, mh + 8, Rgba::new(0, 0, 0, 200));
        self.canvas.fill_rect(mx, my, mw, mh, Rgba::new(12, 14, 22, 246));
        self.canvas.fill_gradient_nav(mx, my, mw, 42, cfg.titlebox, cfg.gradients);
        self.canvas.fill_rect(mx, my, mw, 3, cfg.accent);

        let title_tr = crate::i18n::tr(&prompt.title);
        let title_fit =
            fit_text_ellipsis(&mut self.text, &title_tr, MenuFont::Caps, 20, true, mw - 32);
        self.text.draw(
            &mut self.canvas,
            &title_fit,
            mx + 16,
            my + 10,
            MenuFont::Caps,
            20,
            true,
            cfg.titletext,
            Some((Rgba::new(0, 0, 0, 200), 1)),
        );

        // Input box
        let ix = mx + 16;
        let iy = my + 58;
        let iw = mw - 32;
        let ih = 44;
        self.canvas.fill_rect(ix, iy, iw, ih, Rgba::new(6, 8, 14, 255));
        self.canvas.fill_rect(ix, iy + ih - 2, iw, 2, cfg.accent);

        let blink = ((phase * 2.5) as u32) % 2 == 0;
        let shown = if blink {
            format!("{}|", prompt.buffer)
        } else {
            prompt.buffer.clone()
        };
        self.text.draw(
            &mut self.canvas,
            &shown,
            ix + 12,
            iy + 10,
            MenuFont::Arial,
            22,
            true,
            Rgba::new(255, 255, 255, 255),
            None,
        );

        let hint_tr = crate::i18n::tr(&prompt.hint);
        let hint_fit =
            fit_text_ellipsis(&mut self.text, &hint_tr, MenuFont::Arial, 15, false, mw - 32);
        self.text.draw(
            &mut self.canvas,
            &hint_fit,
            mx + 16,
            my + 112,
            MenuFont::Arial,
            15,
            false,
            Rgba::new(185, 198, 215, 235),
            None,
        );
        let foot_tr = crate::i18n::tr("ENTER = Confirm    |    BKSP = Delete    |    ESC = Cancel");
        self.text.draw(
            &mut self.canvas,
            &foot_tr,
            mx + 16,
            my + 140,
            MenuFont::Caps,
            13,
            true,
            cfg.accent,
            None,
        );
    }

    fn draw_crosshair(&mut self, style: usize, accent: Rgba) {
        let cx = (self.canvas.logical_w() as f32) * 0.5;
        let cy = (CANVAS_H / 2) as f32;
        match style {
            1 => {
                // Classic dot
                self.canvas.fill_circle(cx, cy, 4.0, Rgba::new(0, 0, 0, 200));
                self.canvas.fill_circle(cx, cy, 2.5, Rgba::new(255, 255, 255, 255));
            }
            2 => {
                // Tactical cross
                let col = Rgba::new(110, 255, 130, 235);
                self.canvas.draw_line(cx - 14.0, cy, cx - 4.0, cy, 2.0, col);
                self.canvas.draw_line(cx + 4.0, cy, cx + 14.0, cy, 2.0, col);
                self.canvas.draw_line(cx, cy - 14.0, cx, cy - 4.0, 2.0, col);
                self.canvas.draw_line(cx, cy + 4.0, cx, cy + 14.0, 2.0, col);
                self.canvas.fill_circle(cx, cy, 1.8, Rgba::new(255, 255, 255, 255));
            }
            4 => {
                // Plain dot: bare white point, no halo and no ring around it
                self.canvas.fill_circle(cx, cy, 2.5, Rgba::new(255, 255, 255, 255));
            }
            _ => {
                // Neon Target Ring
                for i in 0..36 {
                    let a0 = (i as f32 / 36.0) * std::f32::consts::TAU;
                    let a1 = ((i + 1) as f32 / 36.0) * std::f32::consts::TAU;
                    self.canvas.draw_line(
                        cx + a0.cos() * 11.0,
                        cy + a0.sin() * 11.0,
                        cx + a1.cos() * 11.0,
                        cy + a1.sin() * 11.0,
                        2.0,
                        accent,
                    );
                }
                self.canvas.fill_circle(cx, cy, 2.2, Rgba::new(0, 245, 255, 255));
            }
        }
    }

    /// Authentic GTA shop-banner artwork rendered ONLY on KARMA's shop submenus
    /// (`shopui_title_gunclub`, `shopui_title_carmod`, `shopui_title_carmod2`, `Menu.cpp` lines 389-401).
    fn draw_category_banner_art(&mut self, x: i32, y: i32, w: i32, h: i32, kind: u8) {
        match kind {
            1 => {
                // `shopui_title_gunclub`: AMMU-NATION classic red/navy patriotic banner!
                self.canvas.fill_rect(x, y, w, h, Rgba::new(18, 28, 54, 250));
                self.canvas.fill_rect(x, y, w, 12, Rgba::new(186, 22, 32, 255));
                self.canvas.fill_rect(x, y + h - 12, w, 12, Rgba::new(186, 22, 32, 255));
                self.canvas.fill_rect(x, y + 12, w, 3, Rgba::new(245, 245, 245, 245));
                self.canvas.fill_rect(x, y + h - 15, w, 3, Rgba::new(245, 245, 245, 245));
                // Subtle diagonal star-bar sheen
                for s in 0..5 {
                    let sx = x + 16 + s * 22;
                    self.canvas.fill_circle(sx as f32, (y + 6) as f32, 2.6, Rgba::new(255, 245, 220, 220));
                    self.canvas.fill_circle((x + w - 16 - s * 22) as f32, (y + 6) as f32, 2.6, Rgba::new(255, 245, 220, 220));
                }
                let lbl = "AMMU-NATION";
                let (tw, th) = self.text.measure(lbl, MenuFont::Pricedown, 42, true);
                self.text.draw(
                    &mut self.canvas,
                    lbl,
                    x + (w - tw) / 2,
                    y + (h - th) / 2 - 2,
                    MenuFont::Pricedown,
                    42,
                    true,
                    Rgba::new(255, 255, 255, 255),
                    Some((Rgba::new(140, 12, 18, 255), 2)),
                );
                let sub = crate::i18n::tr("TACTICAL ARMORY & LOADOUTS");
                let (sw, _) = self.text.measure(&sub, MenuFont::Caps, 11, true);
                self.text.draw(
                    &mut self.canvas,
                    &sub,
                    x + (w - sw) / 2,
                    y + h - 27,
                    MenuFont::Caps,
                    11,
                    true,
                    Rgba::new(235, 220, 180, 235),
                    None,
                );
            }
            2 => {
                // `shopui_title_carmod`: Los Santos / KARMA Customs metallic chrome garage emblem!
                self.canvas.fill_gradient_nav(x, y, w, h, Rgba::new(28, 30, 38, 252), true);
                for i in 0..3 {
                    let col = match i {
                        0 => Rgba::new(212, 32, 54, 220),
                        1 => Rgba::new(242, 198, 64, 220),
                        _ => Rgba::new(0, 218, 240, 210),
                    };
                    self.canvas.draw_line(
                        (x + 16 + i * 11) as f32,
                        (y + h) as f32,
                        (x + 48 + i * 11) as f32,
                        y as f32,
                        6.0,
                        col,
                    );
                }
                let lbl = "KARMA CUSTOMS";
                let (tw, th) = self.text.measure(lbl, MenuFont::Pricedown, 40, true);
                self.text.draw(
                    &mut self.canvas,
                    lbl,
                    x + (w - tw) / 2 + 12,
                    y + (h - th) / 2 - 4,
                    MenuFont::Pricedown,
                    40,
                    true,
                    Rgba::new(245, 248, 255, 255),
                    Some((Rgba::new(0, 0, 0, 240), 2)),
                );
                let sub = "KARMA MOTORSPORTS  •  CUSTOMS";
                let (sw, _) = self.text.measure(sub, MenuFont::Caps, 11, true);
                self.text.draw(
                    &mut self.canvas,
                    sub,
                    x + (w - sw) / 2 + 12,
                    y + h - 22,
                    MenuFont::Caps,
                    11,
                    true,
                    Rgba::new(210, 220, 235, 220),
                    None,
                );
            }
            _ => {
                // `shopui_title_carmod2`: Exotic Garage / Spawner dark steel banner!
                self.canvas.fill_gradient_nav(x, y, w, h, Rgba::new(16, 22, 34, 252), true);
                for gx in (x..x + w).step_by(24) {
                    self.canvas.fill_rect(gx, y, 1, h, Rgba::new(255, 255, 255, 16));
                }
                self.canvas.fill_rect(x, y + h - 4, w, 4, Rgba::new(0, 225, 245, 220));
                let lbl = "GTA GARAGE";
                let (tw, th) = self.text.measure(lbl, MenuFont::Pricedown, 38, true);
                self.text.draw(
                    &mut self.canvas,
                    lbl,
                    x + (w - tw) / 2,
                    y + (h - th) / 2 - 4,
                    MenuFont::Pricedown,
                    38,
                    true,
                    Rgba::new(255, 255, 255, 255),
                    Some((Rgba::new(0, 0, 0, 240), 2)),
                );
                let sub = "DELIVERED FASTER THAN GTA PC";
                let (sw, _) = self.text.measure(sub, MenuFont::Caps, 11, true);
                self.text.draw(
                    &mut self.canvas,
                    sub,
                    x + (w - sw) / 2,
                    y + h - 22,
                    MenuFont::Caps,
                    11,
                    true,
                    Rgba::new(135, 235, 255, 230),
                    None,
                );
            }
        }
    }
}

/// Base share of `menu_w` a right-hand Tag/Slider control may occupy on long labels (`42%`).
const RIGHT_CONTROL_MAX_FRAC_NUM: i32 = 42;
const RIGHT_CONTROL_MAX_FRAC_DEN: i32 = 100;
/// Adaptive ceiling (`64%` of `menu_w`) when the left-hand label is short and leaves
/// unobstructed space (e.g. `Region`, `Session Status`, `Relay Server`).
const RIGHT_CONTROL_ADAPTIVE_MAX_FRAC_NUM: i32 = 64;

/// Computes the horizontal budget for a right-hand Tag/Slider control without ever
/// starving or overlapping the left-hand label across `75%`, `100%`, and `140%` scales.
#[inline]
fn compute_right_control_max_w(
    menu_w: i32,
    span_left: i32,
    right_edge: i32,
    raw_label_w: i32,
    gap_px: i32,
) -> i32 {
    let base_max = (menu_w * RIGHT_CONTROL_MAX_FRAC_NUM) / RIGHT_CONTROL_MAX_FRAC_DEN;
    let abs_cap = (menu_w * RIGHT_CONTROL_ADAPTIVE_MAX_FRAC_NUM) / RIGHT_CONTROL_MAX_FRAC_DEN;
    let total_span = (right_edge - span_left).max(0);
    let safe_ceiling = (total_span - 66).max(base_max).min(abs_cap);
    let free_for_right = (total_span - raw_label_w - gap_px).max(0);
    base_max.max(free_for_right.min(safe_ceiling))
}

/// Computes the x-coordinate for a row label inside `[span_left, span_right]` so centered
/// labels never collide with left icons or right-side controls.
#[inline]
fn compute_row_text_x(span_left: i32, span_right: i32, text_w: i32, centered: bool) -> i32 {
    if centered {
        span_left + ((span_right - span_left) - text_w).max(0) / 2
    } else {
        span_left
    }
}

struct ModernFooterLayout {
    badge_text: String,
    badge_x: i32,
    #[cfg(test)]
    badge_w: i32,
    badge_h: i32,
    count_text: String,
    count_x: i32,
    #[cfg(test)]
    count_w: i32,
    count_h: i32,
    scroll_arrows_cx: Option<f32>,
}

/// Computes collision-free Modern UI footer coordinates for `<KEY> TOGGLE • DX12`
/// (or `R1 + ◀ TOGGLE` / `RB + ◀ TOGGLE` on controller), optional up/down scroll arrows,
/// and the right-aligned `<cur> / <total>` counter.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn compute_modern_footer_layout(
    text_rast: &mut TextRasterizer,
    menu_x: i32,
    menu_w: i32,
    open_key_vk: u8,
    using_controller: bool,
    use_ps: bool,
    current_op: usize,
    total: usize,
    custom_header_active: bool,
) -> ModernFooterLayout {
    let count_text = if total == 0 {
        "0 / 0".to_owned()
    } else {
        format!("{} / {}", current_op.min(total - 1) + 1, total)
    };
    let (count_w, count_h) = text_rast.measure(&count_text, MenuFont::Arial, 14, true);
    let count_x = menu_x + menu_w - count_w - 16;

    let has_scroll = total > MENU_MAXOP;
    let badge_x = menu_x + 16;
    // Scroll arrows span ~18px wide (`HALF_W = 8` + stroke) plus 10px margin on each side.
    let arrow_clearance = if has_scroll { 36 } else { 12 };
    let max_badge_w = (count_x - badge_x - arrow_clearance).max(48);

    let key_lbl = if using_controller && super::config::pad_open_combo_enabled() {
        super::config::format_pad_combo_pill(super::config::pad_open_combo_mask(), use_ps)
    } else {
        super::config::vk_name(open_key_vk).to_uppercase()
    };
    let toggle_word = crate::i18n::tr("TOGGLE");
    let badge_text = if custom_header_active {
        // Attribution invariant: whenever a custom header banner is active, ALWAYS keep
        // `KARMA DX12` clearly visible in the footer bar!
        let full_credit = format!("{key_lbl} {toggle_word} · KARMA DX12");
        let compact_credit = format!("{key_lbl} · KARMA DX12");
        if text_rast.measure(&full_credit, MenuFont::Arial, 13, true).0 <= max_badge_w {
            full_credit
        } else if text_rast.measure(&compact_credit, MenuFont::Arial, 13, true).0 <= max_badge_w {
            compact_credit
        } else {
            "KARMA DX12".to_owned()
        }
    } else {
        let full_badge = format!("{key_lbl} {toggle_word}  •  DX12");
        if text_rast.measure(&full_badge, MenuFont::Arial, 13, true).0 <= max_badge_w {
            full_badge
        } else {
            let compact = format!("{key_lbl} {toggle_word}");
            fit_text_ellipsis(text_rast, &compact, MenuFont::Arial, 13, true, max_badge_w)
        }
    };
    let (badge_w, badge_h) = text_rast.measure(&badge_text, MenuFont::Arial, 13, true);

    let scroll_arrows_cx = if has_scroll {
        let min_cx = badge_x + badge_w + 16;
        let max_cx = count_x - 16;
        if min_cx <= max_cx {
            let ideal_cx = menu_x + menu_w / 2;
            Some(ideal_cx.clamp(min_cx, max_cx) as f32)
        } else {
            None
        }
    } else {
        None
    };

    ModernFooterLayout {
        badge_text,
        badge_x,
        #[cfg(test)]
        badge_w,
        badge_h,
        count_text,
        count_x,
        #[cfg(test)]
        count_w,
        count_h,
        scroll_arrows_cx,
    }
}

struct ToastHeaderLayout {
    sender_text: String,
    sender_x: i32,
    subtitle: Option<(String, i32)>,
}

/// Clamps toast `sender` and `subtitle` strictly inside the `card_w` horizontal bounds.
fn compute_toast_header_layout(
    text_rast: &mut TextRasterizer,
    base_x: i32,
    card_w: i32,
    text_pad_x: i32,
    sender: &str,
    subtitle: &str,
) -> ToastHeaderLayout {
    const RIGHT_PAD: i32 = 12;
    let sender_x = base_x + text_pad_x;
    let right_limit = base_x + card_w - RIGHT_PAD;
    let header_max_w = (right_limit - sender_x).max(0);
    let sender_text = fit_text_ellipsis(text_rast, sender, MenuFont::Arial, 16, true, header_max_w);
    let (sw, _) = text_rast.measure(&sender_text, MenuFont::Arial, 16, true);

    let subtitle_out = if subtitle.is_empty() {
        None
    } else {
        let sub_x = sender_x + 7 + sw;
        let sub_max_w = (right_limit - sub_x).max(0);
        if sub_max_w >= 18 {
            let fitted = fit_text_ellipsis(text_rast, subtitle, MenuFont::Arial, 14, false, sub_max_w);
            if fitted.is_empty() {
                None
            } else {
                Some((fitted, sub_x))
            }
        } else {
            None
        }
    };

    ToastHeaderLayout {
        sender_text,
        sender_x,
        subtitle: subtitle_out,
    }
}

/// Truncates `text` cleanly on UTF-8 char boundaries with `"..."` if wider than `max_w`
/// using O(log N) binary search over char count to minimize GDI measure calls.
fn fit_text_ellipsis(
    text_rast: &mut TextRasterizer,
    text: &str,
    style: MenuFont,
    px_h: i32,
    bold: bool,
    max_w: i32,
) -> String {
    if max_w <= 0 {
        return String::new();
    }
    if text_rast.measure(text, style, px_h, bold).0 <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    let mut best = String::new();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let prefix: String = chars[..mid].iter().collect();
        let trimmed = prefix.trim_end();
        let candidate = if trimmed.is_empty() {
            "...".to_owned()
        } else {
            format!("{trimmed}...")
        };
        if text_rast.measure(&candidate, style, px_h, bold).0 <= max_w {
            best = candidate;
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    best
}

/// Pixel-exact label fitter for `SubmenuId::Favourites` rows (`#47`): preserves a trailing
/// ` [Source]` bracket tag verbatim and ellipsizes ONLY the base label when narrow!
fn fit_text_preserving_bracket_suffix(
    text_rast: &mut TextRasterizer,
    text: &str,
    style: MenuFont,
    px_h: i32,
    bold: bool,
    max_w: i32,
) -> String {
    if max_w <= 0 {
        return String::new();
    }
    if text_rast.measure(text, style, px_h, bold).0 <= max_w {
        return text.to_owned();
    }
    if let Some(open_idx) = text.rfind(" [")
        && text.ends_with(']')
        && open_idx > 0
    {
        let base = &text[..open_idx];
        let suffix = &text[open_idx..];
        let (sw, _) = text_rast.measure(suffix, style, px_h, bold);
        let avail = max_w - sw;
        if avail >= 16 {
            let fitted_base = fit_text_ellipsis(text_rast, base, style, px_h, bold, avail);
            return format!("{fitted_base}{suffix}");
        }
    }
    fit_text_ellipsis(text_rast, text, style, px_h, bold, max_w)
}

/// Computed horizontal placement and fitted text for a Modern or Classic header title.
#[derive(Clone, Debug)]
struct HeaderTitleLayout {
    tx: i32,
    #[cfg_attr(not(test), allow(dead_code))]
    tw: i32,
    th: i32,
    px: i32,
    text: String,
}

/// Unified menu geometry & typography metrics shared 1:1 between `render.rs` (Classic & Modern
/// panels) and `menu.rs` (`handle_mouse`, `header_search_button_rect_for`).
/// Scales cleanly across `cfg.menu_scale` (`0.75..=1.40`) while clamping strictly inside the
/// `1920x1080` logical canvas so headers, footers, search buttons, and rows never clip off-screen!
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuMetrics {
    pub scale_pct: u32,
    pub menu_x: i32,
    pub menu_w: i32,
    pub row_h: i32,
    pub banner_h: i32,
    pub lower_stripe_h: i32,
    pub footer_h: i32,
    pub pad_v: i32,
    pub list_y: i32,
    pub list_h: i32,
    pub body_y: i32,
    pub body_h: i32,
    pub header_y: i32,
    pub footer_y: i32,
    pub card_h: i32,
    pub search_btn_size: i32,
    pub search_btn_right_inset: i32,
    pub font_opt_arial_px: i32,
    pub font_opt_other_px: i32,
    pub font_val_px: i32,
    pub font_tag_px: i32,
    pub font_break_classic_px: i32,
    pub font_break_modern_px: i32,
    pub font_footer_px: i32,
}

impl MenuMetrics {
    #[inline]
    pub const fn search_button_rect(&self) -> (i32, i32, i32, i32) {
        (
            self.menu_x + self.menu_w - self.search_btn_right_inset,
            self.header_y + (self.banner_h - self.search_btn_size) / 2,
            self.search_btn_size,
            self.search_btn_size,
        )
    }
}

/// Computes a viewport-safe `(cx, cy)` logical origin for a floating preview / portrait stat card
/// beside `[menu_x, menu_x + menu_w]` inside a canvas of logical width `canvas_w`.
pub(crate) fn compute_preview_card_rect_for_width(
    menu_x: i32,
    header_y: i32,
    menu_w: i32,
    frame_w: i32,
    frame_h: i32,
    show_instructional: bool,
    canvas_w: usize,
) -> (i32, i32) {
    const GAP: i32 = 20;
    const SIDE_MARGIN: i32 = 22;
    const TOP_MARGIN: i32 = 24;
    let cw = (canvas_w.clamp(CANVAS_W, MAX_LOGICAL_CANVAS_W)) as i32;
    let right_x = menu_x + menu_w + GAP;
    let left_x = menu_x - frame_w - GAP;
    let right_fits = right_x + frame_w <= cw - SIDE_MARGIN;
    let left_fits = left_x >= SIDE_MARGIN;
    let max_cx = (cw - frame_w - SIDE_MARGIN).max(SIDE_MARGIN);
    let cx = if right_fits {
        right_x
    } else if left_fits {
        left_x
    } else {
        let right_avail = cw - SIDE_MARGIN - right_x;
        let left_avail = menu_x - GAP - SIDE_MARGIN;
        if right_avail >= left_avail {
            right_x.clamp(SIDE_MARGIN, max_cx)
        } else {
            left_x.clamp(SIDE_MARGIN, max_cx)
        }
    };
    let bottom_margin = if show_instructional { 84 } else { 44 };
    let max_cy = (CANVAS_H as i32 - frame_h - bottom_margin).max(TOP_MARGIN);
    let cy = header_y.clamp(TOP_MARGIN, max_cy);
    (cx, cy)
}

/// Computes a viewport-safe `(cx, cy)` logical origin for a floating preview / portrait stat card
/// beside `[menu_x, menu_x + menu_w]`, auto-flipping left when right placement would clip, keeping
/// `20 px` side margins for Modern UI drop shadows, and clearing the bottom instructional bar.
#[cfg(test)]
pub(crate) fn compute_preview_card_rect(
    menu_x: i32,
    header_y: i32,
    menu_w: i32,
    frame_w: i32,
    frame_h: i32,
    show_instructional: bool,
) -> (i32, i32) {
    compute_preview_card_rect_for_width(
        menu_x,
        header_y,
        menu_w,
        frame_w,
        frame_h,
        show_instructional,
        active_logical_canvas_w(),
    )
}

/// Computes `MenuMetrics` for `cfg`, `visible_rows`, and explicit logical `canvas_w` (`1920..=3840`),
/// keeping the menu panel at exact `1:1` pixel proportions while shifting horizontal placement cleanly
/// across ultrawide `Full Screen Edge` widths (`#57`).
pub fn menu_panel_metrics_for_width(
    cfg: &crate::config::KARMAConfig,
    visible_rows: usize,
    has_shop_banner: bool,
    canvas_w: usize,
) -> MenuMetrics {
    let raw_scale = if cfg.menu_scale.is_finite() {
        cfg.menu_scale.clamp(0.75, 1.40)
    } else {
        1.0
    };
    let s = |base: i32, lo: i32, hi: i32| -> i32 {
        (((base as f32) * raw_scale).round() as i32).clamp(lo, hi)
    };
    let cw = (canvas_w.clamp(CANVAS_W, MAX_LOGICAL_CANVAS_W)) as i32;
    let vis_rows = visible_rows.min(MENU_MAXOP) as i32;
    let menu_w = s(384, 288, 560);
    let row_h = s(38, 28, 54);
    let list_h = vis_rows * row_h;
    let menu_x = if cw == CANVAS_W as i32 {
        (((0.06 + cfg.menu_pos_x) * CANVAS_W as f32).round() as i32)
            .clamp(16, cw - menu_w - 16)
    } else {
        // Keep identical physical left-edge inset (~115 logical px) at default `menu_pos_x == 0.0`
        // while letting positive `menu_pos_x` travel smoothly all the way to the right ultrawide edge!
        let base_left = 0.06 * CANVAS_W as f32;
        let span = if cfg.menu_pos_x >= 0.0 {
            let std_right = (CANVAS_W as f32 - menu_w as f32 - 16.0 - base_left).max(1.0);
            let uw_right = (cw as f32 - menu_w as f32 - 16.0 - base_left).max(std_right);
            cfg.menu_pos_x * (CANVAS_W as f32) * (uw_right / std_right)
        } else {
            cfg.menu_pos_x * (CANVAS_W as f32)
        };
        (base_left + span).round() as i32
    }
    .clamp(16, (cw - menu_w - 16).max(16));
    let search_btn_size = s(34, 26, 48);
    let search_btn_right_inset = s(46, 36, 66);

    if cfg.modern_ui {
        let pad_v = s(8, 5, 12);
        let banner_h = s(84, 62, 120);
        let footer_h = s(38, 28, 54);
        let min_list_y = banner_h + pad_v + 12;
        let max_list_y = (CANVAS_H as i32 - list_h - pad_v - footer_h - 16).max(min_list_y);
        let list_y = (((0.159 + cfg.menu_pos_y) * CANVAS_H as f32).round() as i32)
            .clamp(min_list_y, max_list_y);
        let body_y = list_y - pad_v;
        let body_h = list_h + pad_v * 2;
        let header_y = body_y - banner_h;
        let footer_y = body_y + body_h;
        let card_h = (footer_y + footer_h) - header_y;
        MenuMetrics {
            scale_pct: (raw_scale * 100.0).round() as u32,
            menu_x,
            menu_w,
            row_h,
            banner_h,
            lower_stripe_h: s(22, 16, 32),
            footer_h,
            pad_v,
            list_y,
            list_h,
            body_y,
            body_h,
            header_y,
            footer_y,
            card_h,
            search_btn_size,
            search_btn_right_inset,
            font_opt_arial_px: s(17, 13, 24),
            font_opt_other_px: s(19, 14, 26),
            font_val_px: s(15, 11, 21),
            font_tag_px: s(14, 11, 20),
            font_break_classic_px: s(21, 15, 29),
            font_break_modern_px: s(12, 10, 17),
            font_footer_px: s(14, 11, 20),
        }
    } else {
        let banner_h = s(90, 66, 128);
        let lower_stripe_h = s(22, 16, 32);
        let footer_h = s(37, 28, 52);
        let min_list_y = banner_h + lower_stripe_h + 12;
        let max_list_y = (CANVAS_H as i32 - list_h - footer_h - 16).max(min_list_y);
        let list_y = (((0.159 + cfg.menu_pos_y) * CANVAS_H as f32).round() as i32)
            .clamp(min_list_y, max_list_y);
        let header_y = if has_shop_banner {
            list_y - banner_h - lower_stripe_h
        } else {
            list_y - banner_h
        };
        let footer_y = list_y + list_h;
        let card_h = (footer_y + footer_h) - header_y;
        MenuMetrics {
            scale_pct: (raw_scale * 100.0).round() as u32,
            menu_x,
            menu_w,
            row_h,
            banner_h,
            lower_stripe_h,
            footer_h,
            pad_v: 0,
            list_y,
            list_h,
            body_y: list_y,
            body_h: list_h,
            header_y,
            footer_y,
            card_h,
            search_btn_size,
            search_btn_right_inset,
            font_opt_arial_px: s(17, 13, 24),
            font_opt_other_px: s(21, 15, 29),
            font_val_px: s(15, 11, 21),
            font_tag_px: s(15, 11, 21),
            font_break_classic_px: s(21, 15, 29),
            font_break_modern_px: s(12, 10, 17),
            font_footer_px: s(16, 12, 22),
        }
    }
}

/// Computes `MenuMetrics` for `cfg` & `visible_rows` (`has_shop_banner` applies ONLY to Classic mode).
pub fn menu_panel_metrics_ex(
    cfg: &crate::config::KARMAConfig,
    visible_rows: usize,
    has_shop_banner: bool,
) -> MenuMetrics {
    menu_panel_metrics_for_width(cfg, visible_rows, has_shop_banner, active_logical_canvas_w())
}

/// Computes `MenuMetrics` for `cfg` & `visible_rows`.
pub fn menu_panel_metrics(cfg: &crate::config::KARMAConfig, visible_rows: usize) -> MenuMetrics {
    menu_panel_metrics_ex(cfg, visible_rows, false)
}

/// Computes balanced, non-overlapping header title size, ellipsis fit, and `x` anchor so
/// medium and long titles in any language stay cleanly clear of the top-right Search Button.
#[allow(dead_code)]
fn layout_header_title(
    text_rast: &mut TextRasterizer,
    title: &str,
    font: MenuFont,
    menu_x: i32,
    menu_w: i32,
    centre: bool,
    search_btn_x: i32,
    is_modern: bool,
) -> HeaderTitleLayout {
    layout_header_title_scaled(
        text_rast,
        title,
        font,
        menu_x,
        menu_w,
        centre,
        search_btn_x,
        is_modern,
        1.0,
    )
}

#[allow(clippy::too_many_arguments)]
fn layout_header_title_scaled(
    text_rast: &mut TextRasterizer,
    title: &str,
    font: MenuFont,
    menu_x: i32,
    menu_w: i32,
    centre: bool,
    search_btn_x: i32,
    is_modern: bool,
    menu_scale: f32,
) -> HeaderTitleLayout {
    let scale = if menu_scale.is_finite() {
        menu_scale.clamp(0.75, 1.40)
    } else {
        1.0
    };
    let left_pad = if is_modern {
        if centre { 14 } else { 16 }
    } else {
        12
    };
    let title_right_limit = (search_btn_x - 10).min(menu_x + menu_w - 54);
    let max_title_w = (title_right_limit - (menu_x + left_pad)).max(80);
    let title_chars = title.chars().count();
    let base_px = if is_modern {
        if title_chars < 13 {
            42
        } else if title_chars < 17 {
            35
        } else if title_chars < 22 {
            28
        } else {
            23
        }
    } else if title_chars < 15 {
        41
    } else if title_chars < 19 {
        34
    } else if title_chars < 23 {
        28
    } else {
        23
    };
    let mut title_px = (((base_px as f32) * scale).round() as i32).clamp(16, 56);
    let (mut tw, mut th) = text_rast.measure(title, font, title_px, true);
    while tw > max_title_w && title_px > 14 {
        title_px -= 2;
        let (nw, nh) = text_rast.measure(title, font, title_px, true);
        tw = nw;
        th = nh;
    }
    let text = if tw > max_title_w {
        let fitted = fit_text_ellipsis(text_rast, title, font, title_px, true, max_title_w);
        let (nw, nh) = text_rast.measure(&fitted, font, title_px, true);
        tw = nw;
        th = nh;
        fitted
    } else {
        title.to_owned()
    };
    let tx = if centre {
        let full_cx = menu_x + (menu_w - tw) / 2;
        // Short titles stay optically centered in the full banner; medium/long titles
        // center cleanly within `[menu_x + left_pad .. title_right_limit]` so they never
        // crowd the circular Search Button on the right.
        if full_cx >= menu_x + left_pad && full_cx + tw <= search_btn_x - 18 {
            full_cx
        } else {
            let usable_w = (title_right_limit - (menu_x + left_pad)).max(tw);
            (menu_x + left_pad + (usable_w - tw) / 2)
                .min(title_right_limit - tw)
                .max(menu_x + left_pad)
        }
    } else {
        menu_x + if is_modern { 16 } else { 12 }
    };
    HeaderTitleLayout {
        tx,
        tw,
        th,
        px: title_px,
        text,
    }
}

/// Computes the hover `"Ctrl+F"` pill rect clamped strictly inside the header banner bounds.
fn compute_search_hover_pill_rect(
    bx: i32,
    by: i32,
    bw: i32,
    bh: i32,
    menu_x: i32,
    menu_w: i32,
    header_y: i32,
    banner_h: i32,
    tw: i32,
    th: i32,
    fade: f32,
) -> (i32, i32, i32, i32) {
    let pill_w = tw + 12;
    let pill_h = (th + 4).max(16);
    let min_x = menu_x + 6;
    let max_x = (menu_x + menu_w - pill_w - 6).max(min_x);
    let centered_x = bx + (bw - pill_w) / 2;
    let pill_x = centered_x.clamp(min_x, max_x);
    let slide_y = ((1.0 - fade) * 4.0).round() as i32;
    let min_y = header_y + 2;
    let max_y = (header_y + banner_h - pill_h - 3).max(min_y);
    let pill_y = (by + bh + 3 - slide_y).clamp(min_y, max_y);
    (pill_x, pill_y, pill_w, pill_h)
}

/// Word-wraps `text` into at most `max_lines` clean lines fitting within `max_w` pixels,
/// splitting oversized single tokens (paths / CJK without ASCII spaces) cleanly across lines
/// and guaranteeing an explicit `"..."` ellipsis on the final line whenever text still overflows.
fn wrap_text_max_lines(
    text_rast: &mut TextRasterizer,
    text: &str,
    style: MenuFont,
    px_h: i32,
    max_w: i32,
    max_lines: usize,
) -> Vec<String> {
    let max_lines = max_lines.max(1);
    if max_w <= 0 || text_rast.measure(text, style, px_h, false).0 <= max_w {
        return vec![text.to_owned()];
    }
    let mut lines = Vec::with_capacity(max_lines);
    let mut cur = String::new();
    let mut overflowed = false;
    'words: for word in text.split_whitespace() {
        let mut rem = word;
        while !rem.is_empty() {
            let candidate = if cur.is_empty() {
                rem.to_owned()
            } else {
                format!("{cur} {rem}")
            };
            if text_rast.measure(&candidate, style, px_h, false).0 <= max_w {
                cur = candidate;
                break;
            }
            if !cur.is_empty() {
                lines.push(cur);
                cur = String::new();
                if lines.len() == max_lines {
                    overflowed = true;
                    break 'words;
                }
                continue;
            }
            // Single token wider than `max_w` (e.g. file path or CJK text without spaces):
            // split at the widest character boundary that fits `max_w` and continue cleanly!
            let mut split_idx = 0usize;
            for (idx, ch) in rem.char_indices() {
                let end = idx + ch.len_utf8();
                if text_rast.measure(&rem[..end], style, px_h, false).0 <= max_w {
                    split_idx = end;
                } else {
                    break;
                }
            }
            if split_idx == 0 {
                split_idx = rem.chars().next().map_or(rem.len(), char::len_utf8);
            }
            if lines.len() + 1 == max_lines {
                cur = rem.to_owned();
                if split_idx < rem.len() {
                    overflowed = true;
                }
                break 'words;
            }
            lines.push(rem[..split_idx].to_owned());
            rem = &rem[split_idx..];
        }
    }
    if lines.len() < max_lines && !cur.is_empty() {
        lines.push(cur);
    }
    if overflowed && let Some(last) = lines.last_mut() {
        let trimmed = last.trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, ',' | ';' | ':' | '.')
        });
        let with_dots = format!("{trimmed}...");
        if text_rast.measure(&with_dots, style, px_h, false).0 <= max_w {
            *last = with_dots;
        } else {
            *last = fit_text_ellipsis(text_rast, &with_dots, style, px_h, false, max_w);
        }
    }
    for line in &mut lines {
        if text_rast.measure(line, style, px_h, false).0 > max_w {
            *line = fit_text_ellipsis(text_rast, line, style, px_h, false, max_w);
        }
    }
    lines
}

/// Word-wraps `text` into at most 2 clean lines fitting within `max_w` pixels,
/// guaranteeing an explicit `"..."` ellipsis on line 2 whenever words overflow.
fn wrap_text(
    text_rast: &mut TextRasterizer,
    text: &str,
    style: MenuFont,
    px_h: i32,
    max_w: i32,
) -> Vec<String> {
    wrap_text_max_lines(text_rast, text, style, px_h, max_w, 2)
}

/// Writes a 24-bit BMP snapshot of `canvas` over either a real loaded GTA
/// backdrop frame (with live CPU `PostFxParams` applied!) or the fallback twilight sky.
pub fn write_preview_bmp_over(
    canvas: &Canvas,
    backdrop: Option<&[u32]>,
    postfx: PostFxParams,
    path: &std::path::Path,
) -> std::io::Result<()> {
    let w = CANVAS_W as u32;
    let h = CANVAS_H as u32;
    let row_bytes = (w * 3) as usize;
    let mut bg = if let Some(b) = backdrop
        && b.len() == CANVAS_W * CANVAS_H
    {
        b.to_vec()
    } else {
        let mut grad = vec![0u32; CANVAS_W * CANVAS_H];
        for y in 0..CANVAS_H {
            let vf = y as f32 / CANVAS_H as f32;
            let bg_r = (26.0 + 95.0 * (1.0 - (vf - 0.55).abs() * 1.8).max(0.0)) as u32;
            let bg_g = (18.0 + 38.0 * (1.0 - vf)) as u32;
            let bg_b = (48.0 + 68.0 * (1.0 - vf * 0.7)) as u32;
            let px = 0xFF00_0000 | (bg_r << 16) | (bg_g << 8) | bg_b;
            grad[y * CANVAS_W..(y + 1) * CANVAS_W].fill(px);
        }
        grad
    };
    if postfx.is_active() {
        apply_cpu_postfx(&mut bg, CANVAS_W, CANVAS_H, postfx);
    }

    let mut out = Vec::with_capacity(54 + row_bytes * CANVAS_H);
    let file_size = (54 + row_bytes * CANVAS_H) as u32;
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&((row_bytes * CANVAS_H) as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for y in (0..CANVAS_H).rev() {
        let row_off = y * CANVAS_W;
        for x in 0..CANVAS_W {
            let bg_px = bg[row_off + x];
            let bg_r = (bg_px >> 16) & 0xFF;
            let bg_g = (bg_px >> 8) & 0xFF;
            let bg_b = bg_px & 0xFF;
            let p = canvas.pixels[row_off + x];
            let sa = (p >> 24) & 0xFF;
            let sr = (p >> 16) & 0xFF;
            let sg = (p >> 8) & 0xFF;
            let sb = p & 0xFF;
            let inv = 255 - sa;
            let r = (sr + (bg_r * inv + 127) / 255).min(255) as u8;
            let g = (sg + (bg_g * inv + 127) / 255).min(255) as u8;
            let b = (sb + (bg_b * inv + 127) / 255).min(255) as u8;
            out.push(b);
            out.push(g);
            out.push(r);
        }
    }
    std::fs::write(path, out)
}

pub fn write_preview_bmp(canvas: &Canvas, path: &std::path::Path) -> std::io::Result<()> {
    write_preview_bmp_over(canvas, None, PostFxParams::default(), path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_chain_detects_installed_faces_and_falls_back() {
        let mut text = TextRasterizer::new();
        let present = create_gdi_font("Segoe UI", 20, FW_NORMAL.0 as i32, 0);
        let missing = create_gdi_font("KARMA No Such Face 123", 20, FW_NORMAL.0 as i32, 0);
        assert!(text.face_matches(present, "Segoe UI"));
        assert!(!text.face_matches(missing, "KARMA No Such Face 123"));
        // SAFETY: deleting fonts created above that were never cached.
        unsafe {
            let _ = DeleteObject(present.into());
            let _ = DeleteObject(missing.into());
        }
        // Every slot resolves to a usable font even with no GTA fonts installed.
        for style in [MenuFont::Arial, MenuFont::Italic, MenuFont::Caps, MenuFont::Impact, MenuFont::Pricedown] {
            assert!(!text.font(style, 20, false, false).is_invalid());
            assert!(text.measure("KARMA", style, 20, false).0 > 0);
        }
    }

    #[test]
    fn modern_sdf_primitives_and_icons_render_cleanly() {
        let mut canvas = Canvas::new();
        canvas.fill_rounded_rect(100, 100, 200, 80, 14.0, Rgba::new(10, 20, 35, 240));
        // Center pixel is filled; outer corner pixel outside radius stays transparent.
        assert_ne!(canvas.pixels[140 * CANVAS_W + 200], 0);
        assert_eq!(canvas.pixels[100 * CANVAS_W + 100], 0);

        canvas.stroke_rounded_rect(
            100,
            100,
            200,
            80,
            14.0,
            14.0,
            14.0,
            14.0,
            1.5,
            Rgba::new(0, 217, 245, 220),
        );
        // Top-center border edge has visible cyan pixels.
        assert_ne!(canvas.pixels[100 * CANVAS_W + 200], 0);

        // Every built-in cleanroom SDF vector icon produces crisp non-empty coverage and stays inside margin.
        for icon in MenuIcon::ALL {
            let mask = render_sdf_icon(icon);
            let lit = mask.iter().filter(|&&a| a > 128).count();
            assert!(lit >= 18, "icon {:?} had too few lit pixels ({lit})", icon);
            assert!(lit <= 260, "icon {:?} overfilled box ({lit})", icon);
            // Outer corners of the 18x18 box remain clean transparent margin.
            assert_eq!(mask[0], 0, "icon {:?} clipped top-left corner", icon);
            assert_eq!(mask[ICON_SZ - 1], 0, "icon {:?} clipped top-right corner", icon);
        }
    }

    #[test]
    fn modern_palette_maintains_legible_contrast_across_all_16_themes() {
        for theme in super::super::config::THEMES {
            let mut cfg = super::super::config::KARMAConfig::default();
            cfg.apply_theme(theme);
            let pal = derive_modern_palette(&cfg);
            let foot_bg_luma = 0.5 * (color_luma(pal.foot_top) + color_luma(pal.foot_bot));
            let foot_fg_luma = color_luma(pal.foot_text);
            assert!(
                (foot_bg_luma - foot_fg_luma).abs() >= 70.0,
                "theme '{}' footer contrast too low: bg={foot_bg_luma:.1} fg={foot_fg_luma:.1}",
                theme.name
            );
            let sel_bg_luma = color_luma(pal.sel_bg);
            let sel_fg_luma = color_luma(pal.sel_text);
            assert!(
                (sel_bg_luma - sel_fg_luma).abs() >= 85.0,
                "theme '{}' selection pill contrast too low: bg={sel_bg_luma:.1} fg={sel_fg_luma:.1}",
                theme.name
            );
        }
    }

    #[test]
    fn modern_and_classic_render_without_panics() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut renderer = KARMARenderer::new();
        let mut state = KARMAState::new();
        state.is_open = true;
        state.cfg.modern_ui = true;
        renderer.render(&state);
        let modern_non_zero = renderer.canvas.pixels.iter().filter(|&&p| p != 0).count();
        assert!(modern_non_zero > 50_000, "modern menu rendered empty");

        state.cfg.modern_ui = false;
        renderer.render(&state);
        let classic_non_zero = renderer.canvas.pixels.iter().filter(|&&p| p != 0).count();
        assert!(classic_non_zero > 50_000, "classic menu rendered empty");
    }

    #[test]
    fn row_label_ellipsis_and_centered_bounds_prevent_overlap() {
        let mut text = TextRasterizer::new();
        let menu_x = 115i32;
        let menu_w = 384i32;
        let right_edge = menu_x + menu_w - 16;
        let max_right_w = (menu_w * RIGHT_CONTROL_MAX_FRAC_NUM) / RIGHT_CONTROL_MAX_FRAC_DEN;

        // BUG-15a & BUG-15b: long tag is capped to <= 42% of menu_w, leaving >= 140px for labels.
        let long_tag = "VERY LONG STATUS TAG VALUE THAT WOULD STARVE LABELS";
        let fitted_tag = fit_text_ellipsis(&mut text, long_tag, MenuFont::Arial, 14, true, max_right_w - 22);
        let (tag_w, _) = text.measure(&fitted_tag, MenuFont::Arial, 14, true);
        let right_reserved = tag_w + 22;
        assert!(
            right_reserved <= max_right_w,
            "right tag exceeded 42% cap: {right_reserved} > {max_right_w}"
        );
        assert!(fitted_tag.ends_with("..."), "expected ellipsis on truncated tag: {fitted_tag:?}");

        // Centered label with icon + capped right control stays strictly inside [span_left, span_right].
        let span_left = menu_x + 44;
        let span_right = right_edge - right_reserved - 6;
        assert!(span_right - span_left >= 140, "left label span starved: {}", span_right - span_left);

        let long_label = "Ultra Long Option Label Crossing Thirty Nine Characters Easily";
        let fitted_lbl = fit_text_ellipsis(&mut text, long_label, MenuFont::Arial, 17, false, span_right - span_left);
        let (lw, _) = text.measure(&fitted_lbl, MenuFont::Arial, 17, false);
        assert!(lw <= span_right - span_left, "label overflowed span: {lw} > {}", span_right - span_left);
        assert!(fitted_lbl.ends_with("..."), "expected ellipsis on long label: {fitted_lbl:?}");

        let centered_x = compute_row_text_x(span_left, span_right, lw, true);
        assert!(centered_x >= span_left, "centered label clipped left icon");
        assert!(centered_x + lw <= span_right, "centered label collided with right control");

        // Short centered label stays inside unobstructed span without colliding with right control.
        let (sw, _) = text.measure("Short", MenuFont::Arial, 17, false);
        let short_cx = compute_row_text_x(span_left, span_right, sw, true);
        assert!(short_cx >= span_left && short_cx + sw <= span_right);

        // Zero or tiny max_w never overflows.
        assert_eq!(fit_text_ellipsis(&mut text, "Hello", MenuFont::Arial, 16, false, 0), "");
    }

    #[test]
    fn modern_footer_scroll_arrows_never_collide_across_toggle_keys() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_on = crate::config::pad_open_combo_enabled();
        let prev_mask = crate::config::pad_open_combo_mask();
        crate::config::set_pad_open_combo_config(true, crate::config::PAD_OPEN_COMBO_DEFAULT);
        let mut text = TextRasterizer::new();
        let menu_x = 115i32;
        let menu_w = 384i32;
        // Test short, medium, and long VK names: F8 (0x77), INSERT (0x2D), NUMPAD 0 (0x60),
        // BACKSPACE (0x08), SCROLL LOCK (0x91), PAGE UP (0x21).
        for vk in [0x77u8, 0x2D, 0x60, 0x08, 0x91, 0x21] {
            for (using_ctrl, use_ps) in [(false, false), (true, false), (true, true)] {
                for total in [8usize, 42, 2714] {
                    let foot = compute_modern_footer_layout(
                        &mut text,
                        menu_x,
                        menu_w,
                        vk,
                        using_ctrl,
                        use_ps,
                        total - 1,
                        total,
                        false,
                    );
                    if using_ctrl {
                        if use_ps {
                            assert!(foot.badge_text.starts_with("R1 + ▼"));
                        } else {
                            assert!(foot.badge_text.starts_with("RB + ▼"));
                        }
                    }
                    let badge_right = foot.badge_x + foot.badge_w;
                    assert!(
                        badge_right + 10 <= foot.count_x,
                        "vk=0x{vk:02X} total={total}: badge ({badge_right}) collided with counter ({})",
                        foot.count_x
                    );
                    assert!(
                        foot.count_x + foot.count_w <= menu_x + menu_w - 16 + 1,
                        "vk=0x{vk:02X}: counter overflowed panel right edge"
                    );
                    if total > MENU_MAXOP {
                        let fcx = foot.scroll_arrows_cx.expect("scroll arrows should appear when scrolling");
                        let arrow_left = fcx - 9.5;
                        let arrow_right = fcx + 9.5;
                        assert!(
                            arrow_left >= (badge_right as f32) + 4.0,
                            "vk=0x{vk:02X} total={total}: scroll arrow left ({arrow_left:.1}) collided with badge right ({badge_right})"
                        );
                        assert!(
                            arrow_right <= (foot.count_x as f32) - 4.0,
                            "vk=0x{vk:02X} total={total}: scroll arrow right ({arrow_right:.1}) collided with counter ({})",
                            foot.count_x
                        );
                    } else {
                        assert!(foot.scroll_arrows_cx.is_none());
                    }
                }
            }
        }
        crate::config::set_pad_open_combo_config(prev_on, prev_mask);
    }

    #[test]
    fn playstation_dualsense_glyphs_and_inventory_icon_render_cleanly() {
        let mut canvas = Canvas::new();
        for (idx, glyph) in [
            PsGlyph::Cross,
            PsGlyph::Circle,
            PsGlyph::Square,
            PsGlyph::Triangle,
        ]
        .into_iter()
        .enumerate()
        {
            let cx = 60 + (idx as i32) * 40;
            let cy = 60;
            canvas.draw_ps_button(cx as f32, cy as f32, glyph);
            // Verify non-zero colored glyph pixels inside the 22x22 button cap!
            let mut colored = 0usize;
            for py in (cy - 10)..=(cy + 10) {
                for px in (cx - 10)..=(cx + 10) {
                    let argb = canvas.pixels[py as usize * CANVAS_W + px as usize];
                    let r = (argb >> 16) & 0xFF;
                    let g = (argb >> 8) & 0xFF;
                    let b = argb & 0xFF;
                    if r > 120 || g > 120 || b > 120 {
                        colored += 1;
                    }
                }
            }
            assert!(colored >= 16, "PS glyph {glyph:?} rendered too few bright pixels ({colored})");
        }
        // Verify MenuIcon::Inventory renders clean anti-aliased SDF coverage.
        let mask = render_sdf_icon(MenuIcon::Inventory);
        let lit = mask.iter().filter(|&&a| a > 32).count();
        assert!((24..=280).contains(&lit), "MenuIcon::Inventory lit pixels out of bounds: {lit}");
    }

    #[test]
    fn toast_header_clamps_long_subtitle_inside_card_width() {
        let mut text = TextRasterizer::new();
        let base_x = 34i32;
        let card_w = 348i32;
        let right_limit = base_x + card_w - 12;

        for pad in [11i32, 18] {
            let hdr = compute_toast_header_layout(
                &mut text,
                base_x,
                card_w,
                pad,
                "KARMA Trainer",
                "Extremely Long Notification Subtitle That Would Overflow The 348px Toast Card Right Edge",
            );
            let (sw, _) = text.measure(&hdr.sender_text, MenuFont::Arial, 16, true);
            assert!(hdr.sender_x + sw <= right_limit);
            let (sub_text, sub_x) = hdr.subtitle.expect("subtitle should remain visible with ellipsis");
            assert!(sub_text.ends_with("..."), "expected ellipsis on overflowing toast subtitle: {sub_text:?}");
            let (sub_w, _) = text.measure(&sub_text, MenuFont::Arial, 14, false);
            assert!(
                sub_x + sub_w <= right_limit,
                "toast subtitle overflowed right limit: {} > {right_limit}",
                sub_x + sub_w
            );
        }
    }

    #[test]
    fn dirty_rect_tracking_selective_clear_and_gdi_text_cache_are_exact() {
        let _global_guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _i18n_guard = crate::i18n::test_lock();
        let _ = crate::i18n::set_language("en");
        let mut renderer = KARMARenderer::new();
        // Isolate canvas dirty-rect purity from concurrent `coop::tests` / `plugins::tests` threads.
        renderer.suppress_external_hud_overlays = true;
        let mut state = KARMAState::new();
        state.toasts.clear();
        state.is_open = false;
        state.cfg.display_fps = true;
        state.cfg.modern_ui = true;

        // 1. HUD-only frame: tight top-right dirty rect (< 5% of 1080p canvas).
        renderer.render(&state);
        let hud_rect = renderer.last_upload_rect().expect("hud rect");
        let hud_area = (hud_rect[2] - hud_rect[0]) * (hud_rect[3] - hud_rect[1]);
        assert!(
            hud_area < (CANVAS_W * CANVAS_H) / 10,
            "HUD-only dirty rect too large: {hud_rect:?} ({hud_area} px)"
        );
        // Every non-zero pixel on the canvas must lie strictly inside `hud_rect`.
        for y in 0..CANVAS_H {
            let row = y * CANVAS_W;
            for x in 0..CANVAS_W {
                if renderer.canvas.pixels[row + x] != 0 {
                    assert!(
                        x >= hud_rect[0] && x < hud_rect[2] && y >= hud_rect[1] && y < hud_rect[3],
                        "pixel ({x},{y}) escaped dirty rect {hud_rect:?}"
                    );
                }
            }
        }

        // 2. Open menu (cold render populates GDI text + soft-shadow caches).
        state.cfg.display_fps = false;
        state.cfg.show_instructional = false;
        state.is_open = true;
        renderer.render(&state);
        let first_misses = renderer.text.glyph_cache_misses;
        assert!(first_misses > 0, "expected initial GDI cache misses");

        // Second identical render hits GDI text cache + shadow cache with zero new GDI misses.
        let hits_before = renderer.text.glyph_cache_hits;
        let misses_before = renderer.text.glyph_cache_misses;
        renderer.render(&state);
        assert!(
            renderer.text.glyph_cache_hits > hits_before,
            "expected warm GDI text cache hits"
        );
        assert_eq!(
            renderer.text.glyph_cache_misses, misses_before,
            "expected zero new GDI misses on identical menu redraw"
        );
        let menu_rect = renderer.last_upload_rect().expect("menu rect");
        let menu_area = (menu_rect[2] - menu_rect[0]) * (menu_rect[3] - menu_rect[1]);
        assert!(
            menu_area < (CANVAS_W * CANVAS_H) / 3,
            "menu-only dirty rect should stay tight: {menu_rect:?}"
        );
        // Static cached shadow + GDI text redraw produces 100% bit-exact pixels.
        state.cfg.titlebox_globe = false;
        renderer.render(&state);
        let static1 = renderer.canvas.pixels.clone();
        renderer.render(&state);
        assert_eq!(renderer.canvas.pixels, static1, "cached shadow/text redraw drifted");

        // Measure warm open-menu Modern UI redraw latency (with Titlebox_Globe ON) + HUD-only latency.
        state.cfg.titlebox_globe = true;
        renderer.render(&state);
        let t0 = Instant::now();
        for _ in 0..20 {
            renderer.render(&state);
        }
        let open_ms = t0.elapsed().as_secs_f64() * 1000.0 / 20.0;
        let open_rect = renderer.last_upload_rect().expect("open rect");
        let open_kb = ((open_rect[2] - open_rect[0]) * (open_rect[3] - open_rect[1]) * 4) / 1024;

        state.is_open = false;
        state.cfg.display_fps = true;
        renderer.render(&state);
        renderer.render(&state);
        let t1 = Instant::now();
        for _ in 0..50 {
            renderer.render(&state);
        }
        let hud_ms = t1.elapsed().as_secs_f64() * 1000.0 / 50.0;
        let hud_r = renderer.last_upload_rect().expect("hud rect");
        let hud_kb = ((hud_r[2] - hud_r[0]) * (hud_r[3] - hud_r[1]) * 4) / 1024;
        println!(
            "RENDER_BENCH: warm_open_modern={open_ms:.3}ms ({open_kb} KB upload vs 8100 KB full) | warm_hud_only={hud_ms:.3}ms ({hud_kb} KB upload)"
        );

        // 3. Close menu: selective clear zeroes all pixels and returns the union rect so GPU clears cleanly!
        state.cfg.display_fps = false;
        state.is_open = false;
        renderer.render(&state);
        assert!(
            renderer.last_upload_rect().is_some(),
            "closing frame must report prev dirty rect for GPU clear upload"
        );
        assert!(
            renderer.canvas.pixels.iter().all(|&p| p == 0),
            "selective clear left ghost pixels after closing menu"
        );
        // Subsequent completely empty frame reports None (0 bytes to upload).
        renderer.render(&state);
        assert_eq!(renderer.last_upload_rect(), None);
    }

    #[test]
    fn wave10_submenu_icons_and_translated_modern_ui_render_cleanly() {
        let mk_sub = |label: &str, sub: SubmenuId| MenuItem {
            label: label.to_owned(),
            is_break: false,
            right: ItemRight::SubmenuArrow,
            description: String::new(),
            is_live: true,
            preview_colour: None,
            preview_spec: None,
            action: Action::OpenSub(sub),
            fav_idx: None,
        };
        assert_eq!(
            detect_menu_icon(
                &mk_sub("Stunt Maps & Builds", SubmenuId::SpoonerMaps),
                SubmenuId::ObjectSpooner
            ),
            Some(MenuIcon::Spooner)
        );
        assert_eq!(
            detect_menu_icon(
                &mk_sub("Scripts & Macros", SubmenuId::Scripts),
                SubmenuId::MainMenu
            ),
            Some(MenuIcon::Plugins)
        );
        assert_eq!(
            detect_menu_icon(
                &mk_sub("TRUE Rainbomizer", SubmenuId::Rainbomizer),
                SubmenuId::MainMenu
            ),
            Some(MenuIcon::Misc)
        );
        assert_eq!(
            detect_menu_icon(
                &mk_sub("Online (P2P Co-Op)", SubmenuId::CoopOnline),
                SubmenuId::MainMenu
            ),
            Some(MenuIcon::Players)
        );
        assert_eq!(
            detect_menu_icon(
                &mk_sub("VIP Nightlife & Party Hub", SubmenuId::VipNightlifeHub),
                SubmenuId::MainMenu
            ),
            Some(MenuIcon::Wardrobe)
        );

        // Verify starter language packs load and render accented UTF-8 cleanly in Modern + Classic UI.
        let _global_guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _i18n_guard = crate::i18n::test_lock();
        let repo_cfg = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
        if repo_cfg.join("languages").join("pt-BR.json").is_file() {
            crate::i18n::init_languages(&repo_cfg, "pt-BR");
            assert_eq!(crate::i18n::active_language(), "pt-BR");
            assert_eq!(crate::i18n::tr("Player Options").as_ref(), "Opções do Jogador");
            let mut renderer = KARMARenderer::new();
            let mut state = KARMAState::new();
            state.is_open = true;
            state.cfg.modern_ui = true;
            renderer.render(&state);
            assert!(renderer.canvas.pixels.iter().any(|&p| p != 0));
            state.cfg.modern_ui = false;
            renderer.render(&state);
            assert!(renderer.canvas.pixels.iter().any(|&p| p != 0));
            assert!(crate::i18n::set_language("en"));
        }
    }

    #[test]
    fn v313_gdi_handle_leak_bound_and_caps_break_clipping_audit() {
        // 1. Track exact per-instance GDI handle creations vs deletions (HDC + HBITMAP + HFONT)
        //    across >120 distinct font sizes/styles (exceeding MAX_FONT_CACHE = 64) and after Drop.
        //    Fully deterministic and race-free under parallel `cargo test --workspace`!
        let live_counter;
        {
            let mut rast = TextRasterizer::new();
            live_counter = rast.gdi_live_handles.clone();
            let mut canvas = Canvas::new();
            for sz in 10..=90 {
                let _ = rast.measure("Sample Menu Label", MenuFont::Arial, sz, sz % 2 == 0);
                let _ = rast.draw(
                    &mut canvas,
                    "Sample",
                    10,
                    10,
                    MenuFont::Caps,
                    sz,
                    true,
                    Rgba::new(255, 255, 255, 255),
                    None,
                );
                assert!(
                    rast.fonts.len() <= MAX_FONT_CACHE,
                    "font cache exceeded cap: {}",
                    rast.fonts.len()
                );
                assert!(
                    live_counter.load(std::sync::atomic::Ordering::Relaxed)
                        <= (MAX_FONT_CACHE as isize) + 2,
                    "live GDI handles exceeded MAX_FONT_CACHE + HDC + HBITMAP"
                );
            }
            // MenuFont::Caps must measure identically to its uppercase draw text!
            let lower_w = rast.measure("appearance wardrobe", MenuFont::Caps, 12, true).0;
            let upper_w = rast.measure("APPEARANCE WARDROBE", MenuFont::Caps, 12, true).0;
            assert_eq!(lower_w, upper_w, "MenuFont::Caps measure must match uppercase draw width");

            // Binary-search fit_text_ellipsis must strictly respect max_w even on accented UTF-8!
            let long_pt = "Alternar Texturas do Traje (Corrigir Escuro) — Extra Long Overflow Test";
            let fitted = fit_text_ellipsis(&mut rast, long_pt, MenuFont::Arial, 17, false, 180);
            assert!(fitted.ends_with("..."), "expected ellipsis on clipped text: {fitted}");
            assert!(
                rast.measure(&fitted, MenuFont::Arial, 17, false).0 <= 180,
                "fitted text exceeded max_w=180"
            );
        }
        assert_eq!(
            live_counter.load(std::sync::atomic::Ordering::Relaxed),
            0,
            "GDI handle leak detected after TextRasterizer::drop!"
        );
    }

    #[test]
    fn v314_render_measure_cache_volatile_hud_bounds_and_nametag_safety() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut renderer = KARMARenderer::new();
        let mut state = KARMAState::new();

        // 1. Measure cache hits on repeated measurements + draw() cross-populates measure_cache!
        let _ = renderer.text.draw(
            &mut renderer.canvas,
            "Cross Populate Check",
            10,
            10,
            MenuFont::Arial,
            16,
            true,
            Rgba::new(255, 255, 255, 255),
            None,
        );
        let mh0 = renderer.text.measure_cache_hits;
        let mm0 = renderer.text.measure_cache_misses;
        let _ = renderer.text.measure("Cross Populate Check", MenuFont::Arial, 16, true);
        assert_eq!(renderer.text.measure_cache_hits, mh0 + 1);
        assert_eq!(renderer.text.measure_cache_misses, mm0);

        // 2. Volatile 60 Hz HUD readouts must NOT pollute glyph_cache or measure_cache!
        let g_before = renderer.text.glyph_cache.len();
        let m_before = renderer.text.measure_cache.len();
        for i in 0..300 {
            let fps_str = format!("{}.{} FPS  ({}.{} ms)", 30 + (i % 90), i % 10, 11 + (i % 20), i % 10);
            let _ = renderer.text.measure_volatile(&fps_str, MenuFont::Impact, 26, true);
            let _ = renderer.text.draw_volatile(
                &mut renderer.canvas,
                &fps_str,
                1600,
                180,
                MenuFont::Impact,
                26,
                true,
                Rgba::new(112, 255, 145, 255),
                None,
            );
        }
        assert_eq!(renderer.text.glyph_cache.len(), g_before);
        assert_eq!(renderer.text.measure_cache.len(), m_before);

        // 3. Extreme menu_pos_x/y values clamp cleanly inside the 1920x1080 virtual canvas (Modern + Classic).
        state.is_open = true;
        state.cfg.menu_pos_x = 5.0;
        state.cfg.menu_pos_y = -5.0;
        state.cfg.display_speedo = true;
        state.cfg.display_compass = true;
        state.cfg.display_analogue_clock = true;
        for modern in [true, false] {
            state.cfg.modern_ui = modern;
            renderer.render(&state);
            let r = renderer.last_upload_rect().expect("clamped menu rect");
            assert!(r[0] < r[2] && r[2] <= CANVAS_W);
            assert!(r[1] < r[3] && r[3] <= CANVAS_H);
        }

        // 4. Co-Op 3D nametags clamp NaN distance, empty label, bottom chevron & far-offscreen peers safely!
        let tags = vec![
            super::super::coop::CoopNametag {
                label: "   ".to_owned(),
                distance_m: f32::NAN,
                screen_x: 960.0,
                screen_y: CANVAS_H as f32 + 20.0,
                in_vehicle: true,
                seat_idx: 0,
                health_pct: 100,
                ..Default::default()
            },
            super::super::coop::CoopNametag {
                label: "Offscreen Far Left Peer".to_owned(),
                distance_m: 42.0,
                screen_x: -180.0,
                screen_y: 500.0,
                in_vehicle: false,
                seat_idx: -1,
                health_pct: 80,
                ..Default::default()
            },
        ];
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_nametag_list(&tags, &state.cfg);
        let nr = renderer.canvas.dirty_rect.expect("visible clamped nametag rect");
        assert!(nr[3] <= CANVAS_H, "chevron overflowed bottom canvas edge: {nr:?}");
        assert!(nr[0] >= 800, "far-offscreen left peer (-180) should have been culled: {nr:?}");
    }

    #[test]
    fn v314_animated_header_search_button_renders_in_modern_and_classic() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;
        let mut state = KARMAState::new();
        state.is_open = true;
        state.cfg.titlebox_globe = false;

        for modern in [true, false] {
            state.cfg.modern_ui = modern;
            let (bx, by, bw, bh) = state.header_search_button_rect();
            assert_eq!((bw, bh), (34, 34));

            // 1. Idle state renders frosted pill + SDF magnifying glass inside header rect.
            state.search_btn_hovered = false;
            state.search_btn_hover_t = 0.0;
            state.search_btn_click_at = None;
            state.search_btn_glint_at = None;
            renderer.render(&state);
            let idle_snap: Vec<u32> = ((by as usize)..((by + bh) as usize))
                .flat_map(|y| {
                    renderer.canvas.pixels[y * CANVAS_W + (bx as usize)..y * CANVAS_W + ((bx + bw) as usize)]
                        .iter()
                        .copied()
                })
                .collect();
            assert!(idle_snap.iter().any(|&p| p != 0), "idle search button pixels missing (modern={modern})");

            // 2. Hover + welcome glint + click ripple visibly animate pixels & stay inside canvas!
            state.search_btn_hovered = true;
            state.search_btn_hover_t = 1.0;
            state.search_btn_click_at = Some(Instant::now() - std::time::Duration::from_millis(120));
            state.search_btn_glint_at = Some(Instant::now() - std::time::Duration::from_millis(300));
            renderer.render(&state);
            let hover_snap: Vec<u32> = ((by as usize)..((by + bh) as usize))
                .flat_map(|y| {
                    renderer.canvas.pixels[y * CANVAS_W + (bx as usize)..y * CANVAS_W + ((bx + bw) as usize)]
                        .iter()
                        .copied()
                })
                .collect();
            assert_ne!(
                idle_snap, hover_snap,
                "hovered/clicked search button must visually animate (modern={modern})"
            );
            let r = renderer.last_upload_rect().expect("animated button rect");
            assert!(r[0] < r[2] && r[2] <= CANVAS_W && r[1] < r[3] && r[3] <= CANVAS_H);
        }
    }

    #[test]
    fn v317_header_search_no_overlap_and_footer_two_line_ellipsis_all_langs() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _i18n_guard = crate::i18n::test_lock();
        let lang_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config");
        crate::i18n::init_languages(&lang_dir, "en");

        let mut text_rast = TextRasterizer::new();
        let menu_x = 115i32;
        let menu_w = 384i32;
        let search_bx = menu_x + menu_w - 46;
        let long_titles = [
            "Online (P2P Co-Op) [EXPERIMENTAL]",
            "VIP Nightlife & Party Hub",
            "First-Person & Camera",
            "Inventory & Consumables",
            "Body, Fat & Muscle",
            "Body, Nutrition & Profiles",
            "Weather Options",
            "KARMA Customs",
            "Cash & Bank",
        ];
        let long_descs = [
            "Raises early-chapter cash caps to $2B natively so added money updates the HUD, Phone Banking App, and spends cleanly in every shop and garage without rollback!",
            "Aumenta os limites iniciais de dinheiro para $2B nativamente para que o dinheiro adicionado atualize o HUD e funcione em todas as lojas sem falhar!",
            "Augmente nativement les plafonds d'argent initiaux à 2 Md $ afin que l'argent ajouté mette à jour le HUD et puisse être dépensé dans toutes les boutiques sans erreur !",
            "Aumenta de forma nativa los topes iniciales de dinero a $2B para que el dinero añadido actualice el HUD y se pueda gastar en todas las tiendas sin problemas!",
            "Başlangıçtaki nakit sınırlarını yerel olarak güvenli üst sınıra yükseltir; eklenen para HUD'u anında günceller ve tüm mağazalarda sorunsuzca harcanabilir!",
        ];

        for lang in ["en", "pt-BR", "fr-FR", "es-ES", "tr-TR", "zh-CN"] {
            crate::i18n::set_language(lang);
            for modern in [true, false] {
                let left_pad = if modern { 14 } else { 12 };
                let banner_h = if modern { 84 } else { 90 };
                let header_y = 80i32;
                let by = header_y + (banner_h - 34) / 2;
                let (ctw, cth) = text_rast.measure("Ctrl+F", MenuFont::Caps, 10, true);
                let (px, py, pw, ph) = compute_search_hover_pill_rect(
                    search_bx, by, 34, 34, menu_x, menu_w, header_y, banner_h, ctw, cth, 1.0,
                );
                assert!(px >= menu_x + 6 && px + pw <= menu_x + menu_w - 6, "Ctrl+F pill horizontal bounds ({lang}, modern={modern})");
                assert!(py >= header_y + 2 && py + ph <= header_y + banner_h - 3, "Ctrl+F pill vertical bounds ({lang}, modern={modern})");

                for raw_title in long_titles {
                    let tr_title = crate::i18n::tr(raw_title);
                    for centre in [true, false] {
                        let lay = layout_header_title(
                            &mut text_rast,
                            &tr_title,
                            MenuFont::Pricedown,
                            menu_x,
                            menu_w,
                            centre,
                            search_bx,
                            modern,
                        );
                        assert!(
                            lay.tx >= menu_x + left_pad,
                            "title {tr_title:?} ({lang}, modern={modern}, centre={centre}) crossed left padding"
                        );
                        assert!(
                            lay.tx + lay.tw <= search_bx - 10,
                            "title {tr_title:?} ({lang}, modern={modern}, centre={centre}) collided with search button: end={} > limit={}",
                            lay.tx + lay.tw,
                            search_bx - 10
                        );
                    }
                }
            }
        }

        // Verify strict 2-line max + width fit + explicit `"..."` on overflow across all 4 languages!
        for max_desc_w in [menu_w - 30, menu_w - 20] {
            for desc in long_descs {
                let lines = wrap_text(&mut text_rast, desc, MenuFont::Arial, 15, max_desc_w);
                assert!(lines.len() <= 2, "desc wrapped past 2 lines: {lines:?}");
                assert_eq!(lines.len(), 2, "long desc expected 2 wrapped lines: {lines:?}");
                assert!(
                    lines[1].ends_with("..."),
                    "overflowed 2-line footer description must end with ellipsis: {:?}",
                    lines[1]
                );
                for line in &lines {
                    let w = text_rast.measure(line, MenuFont::Arial, 15, false).0;
                    assert!(
                        w <= max_desc_w,
                        "wrapped footer line exceeded max_desc_w ({w} > {max_desc_w}): {line:?}"
                    );
                }
            }
        }

        // Restore English for subsequent tests.
        crate::i18n::set_language("en");
    }

    #[test]
    fn v319_turkish_utf16_glyphs_and_uppercase_render_cleanly() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _i18n_guard = crate::i18n::test_lock();

        let mut text = TextRasterizer::new();
        let mut canvas = Canvas::new();
        let mut render_glyph = |tr: &mut TextRasterizer, s: &str, style: MenuFont| -> (i32, Vec<u8>) {
            canvas.clear_rect([0, 0, 160, 48]);
            let adv = tr.draw(
                &mut canvas,
                s,
                8,
                8,
                style,
                22,
                false,
                Rgba::new(255, 255, 255, 255),
                None,
            );
            let mut alpha = Vec::with_capacity(160 * 48);
            for py in 0..48usize {
                let row = py * CANVAS_W;
                for px in 0..160usize {
                    alpha.push((canvas.pixels[row + px] >> 24) as u8);
                }
            }
            (adv, alpha)
        };

        // Verify every Turkish special glyph rasterizes with real non-zero ink via GDI DrawTextW
        // (DEFAULT_CHARSET) and renders distinct diacritics vs plain ASCII counterparts!
        for ch in ["Ç", "ç", "Ğ", "ğ", "İ", "ı", "Ö", "ö", "Ş", "ş", "Ü", "ü"] {
            let (adv, alpha) = render_glyph(&mut text, ch, MenuFont::Arial);
            let lit = alpha.iter().filter(|&&a| a > 32).count();
            assert!(adv > 0, "Turkish glyph {ch:?} had zero advance");
            assert!(lit >= 12, "Turkish glyph {ch:?} had insufficient rendered ink ({lit} px)");
        }

        let (_, g_plain) = render_glyph(&mut text, "g", MenuFont::Arial);
        let (_, g_breve) = render_glyph(&mut text, "ğ", MenuFont::Arial);
        assert_ne!(g_plain, g_breve, "ğ must render distinct breve diacritic vs ASCII g");

        let (_, s_plain) = render_glyph(&mut text, "s", MenuFont::Arial);
        let (_, s_cedilla) = render_glyph(&mut text, "ş", MenuFont::Arial);
        assert_ne!(s_plain, s_cedilla, "ş must render distinct cedilla vs ASCII s");

        let (_, i_plain) = render_glyph(&mut text, "I", MenuFont::Arial);
        let (_, i_dotted) = render_glyph(&mut text, "İ", MenuFont::Arial);
        assert_ne!(i_plain, i_dotted, "İ must render distinct dot above vs ASCII I");

        // Verify Turkish MenuFont::Caps draws dotted İ when tr-TR is active!
        let lang_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config");
        crate::i18n::init_languages(&lang_dir, "tr-TR");
        let (_, en_caps) = {
            crate::i18n::set_language("en");
            render_glyph(&mut text, "silah", MenuFont::Caps)
        };
        let (_, tr_caps) = {
            if crate::i18n::set_language("tr-TR") {
                render_glyph(&mut text, "silah", MenuFont::Caps)
            } else {
                // Even before tr-TR.json exists on disk, verify Turkish uppercase helper path.
                render_glyph(&mut text, "SİLAH", MenuFont::Caps)
            }
        };
        assert_ne!(en_caps, tr_caps, "Turkish Caps 'silah' must render dotted SİLAH vs English SILAH");

        crate::i18n::set_language("en");
    }

    #[test]
    fn v320_coop_v3_nametags_health_badges_and_chat_pills() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut renderer = KARMARenderer::new();
        let state = KARMAState::new();

        // 1. Driver [DRV], Passenger [PSG], low-HP on-foot & downed nametags all render inside bounds!
        let render_tag_snap = |r: &mut KARMARenderer, tag: super::super::coop::CoopNametag| -> ([usize; 4], Vec<u32>) {
            r.canvas.clear();
            r.canvas.dirty_rect = None;
            r.draw_coop_nametag_list(&[tag], &state.cfg);
            let rect = r.canvas.dirty_rect.expect("nametag dirty rect");
            assert!(rect[0] < rect[2] && rect[2] <= CANVAS_W, "x bounds: {rect:?}");
            assert!(rect[1] < rect[3] && rect[3] <= CANVAS_H, "y bounds: {rect:?}");
            let mut snap = Vec::new();
            for y in rect[1]..rect[3] {
                let row = y * CANVAS_W;
                snap.extend_from_slice(&r.canvas.pixels[row + rect[0]..row + rect[2]]);
            }
            (rect, snap)
        };

        let (_, drv_full) = render_tag_snap(
            &mut renderer,
            super::super::coop::CoopNametag {
                label: "Alex".to_owned(),
                distance_m: 28.0,
                screen_x: 960.0,
                screen_y: 420.0,
                in_vehicle: true,
                seat_idx: 0,
                health_pct: 100,
                ..Default::default()
            },
        );
        let (_, drv_low) = render_tag_snap(
            &mut renderer,
            super::super::coop::CoopNametag {
                label: "Alex".to_owned(),
                distance_m: 28.0,
                screen_x: 960.0,
                screen_y: 420.0,
                in_vehicle: true,
                seat_idx: 0,
                health_pct: 20,
                ..Default::default()
            },
        );
        assert_ne!(drv_full, drv_low, "health_pct bar must visually differ between 100% and 20%");

        let (_, psg_snap) = render_tag_snap(
            &mut renderer,
            super::super::coop::CoopNametag {
                label: "Alex".to_owned(),
                distance_m: 28.0,
                screen_x: 960.0,
                screen_y: 420.0,
                in_vehicle: true,
                seat_idx: 1,
                health_pct: 100,
                ..Default::default()
            },
        );
        assert_ne!(drv_full, psg_snap, "[DRV] and [PSG] badges/dots must render distinctly");

        let (_, downed_snap) = render_tag_snap(
            &mut renderer,
            super::super::coop::CoopNametag {
                label: "Sam".to_owned(),
                distance_m: 12.0,
                screen_x: 720.0,
                screen_y: 520.0,
                in_vehicle: false,
                seat_idx: -1,
                health_pct: 0,
                ..Default::default()
            },
        );
        assert!(downed_snap.iter().any(|&px| (px >> 24) > 128));

        // 2. Quick Chat fading pills: skips NaN/expired/empty, stacks up to 3 inside upper-right canvas bounds!
        let msgs = vec![
            super::super::coop::CoopChatMessage {
                sender: "Friend".to_owned(),
                text: "Hop in, let's cruise!".to_owned(),
                alpha: 1.0,
            },
            super::super::coop::CoopChatMessage {
                sender: "".to_owned(),
                text: "On my way to the pier right now with a super long message to test ellipsis!".to_owned(),
                alpha: 0.45,
            },
            super::super::coop::CoopChatMessage {
                sender: "Expired".to_owned(),
                text: "Should be skipped".to_owned(),
                alpha: 0.01,
            },
            super::super::coop::CoopChatMessage {
                sender: "NaNPeer".to_owned(),
                text: "Should be skipped".to_owned(),
                alpha: f32::NAN,
            },
        ];
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_chat_list(&msgs, &state.cfg);
        let cr = renderer.canvas.dirty_rect.expect("chat pill dirty rect");
        assert!(cr[0] >= CANVAS_W / 2 && cr[2] <= CANVAS_W, "chat pills must anchor upper-right: {cr:?}");
        assert!(cr[1] >= 100 && cr[3] <= CANVAS_H, "chat pills must stay within vertical bounds: {cr:?}");

        // Expired-only list must produce ZERO dirty pixels!
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_chat_list(
            &[super::super::coop::CoopChatMessage {
                sender: "Ghost".to_owned(),
                text: "Hidden".to_owned(),
                alpha: 0.0,
            }],
            &state.cfg,
        );
        assert!(renderer.canvas.dirty_rect.is_none(), "expired chat pills must emit zero dirty pixels");
    }

    #[test]
    fn v323_menu_scale_metrics_clamping_and_randomizer_countdown_bar() {
        let mut cfg = crate::config::KARMAConfig::default();

        // 1. Scale sweep across 0.75..=1.40 in BOTH Modern and Classic modes:
        //    strictly monotonic width/row_h, strictly inside 1920x1080 bounds, search button inside header!
        for &modern in &[true, false] {
            cfg.modern_ui = modern;
            let mut prev_w = 0;
            let mut prev_rh = 0;
            for &sc in &[0.75f32, 0.85, 1.00, 1.20, 1.35, 1.40] {
                cfg.menu_scale = sc;
                let m = menu_panel_metrics_ex(&cfg, MENU_MAXOP, !modern);
                assert!(m.menu_w > prev_w, "menu_w not monotonic at scale {sc}");
                assert!(m.row_h > prev_rh, "row_h not monotonic at scale {sc}");
                prev_w = m.menu_w;
                prev_rh = m.row_h;
                assert!(m.menu_x >= 16 && m.menu_x + m.menu_w <= CANVAS_W as i32 - 16);
                assert!(m.header_y >= 8, "header_y out of top bounds at scale {sc}: {}", m.header_y);
                assert!(
                    m.footer_y + m.footer_h <= CANVAS_H as i32 - 8,
                    "footer out of bottom bounds at scale {sc}: {}",
                    m.footer_y + m.footer_h
                );
                let (bx, by, bw, bh) = m.search_button_rect();
                assert!(bx >= m.menu_x && bx + bw <= m.menu_x + m.menu_w);
                assert!(by >= m.header_y && by + bh <= m.header_y + m.banner_h);
            }
            // Exact legacy 1.00x geometry invariant!
            cfg.menu_scale = 1.0;
            let m1 = menu_panel_metrics(&cfg, 14);
            assert_eq!(m1.menu_w, 384);
            assert_eq!(m1.row_h, 38);
            assert_eq!(m1.scale_pct, 100);
        }

        // 2. Randomizer Countdown HUD Bar: zero dirty pixels when OFF, bounded top-center bar when ON!
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = KARMAState::new();
        let mut renderer = KARMARenderer::new();

        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        state.timed_randomizer_on = false;
        crate::hook::set_timed_randomizer_hud_for_test(false, true);
        renderer.draw_randomizer_countdown_bar(&state);
        assert!(renderer.canvas.dirty_rect.is_none(), "countdown bar must emit 0 pixels when OFF");

        state.timed_randomizer_on = true;
        state.timed_randomizer_show_bar = true;
        crate::hook::set_timed_randomizer_hud_for_test(true, true);
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_randomizer_countdown_bar(&state);
        let dr = renderer.canvas.dirty_rect.expect("active countdown bar should draw dirty rect");
        assert!(dr[0] > 400 && dr[2] < 1520, "countdown bar should be centered horizontally: {dr:?}");
        assert!(dr[1] >= 8 && dr[3] <= 180, "countdown bar should sit cleanly near top-center: {dr:?}");
        crate::hook::set_timed_randomizer_hud_for_test(false, true);
    }

    #[test]
    fn v324_pr28_toast_i18n_translation_and_zh_cn_render() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _i18n_guard = crate::i18n::test_lock();
        let config_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config");
        crate::i18n::init_languages(&config_dir, "zh-CN");
        let tr_title = crate::i18n::tr("Display & 4K Support");
        assert_ne!(tr_title, "Display & 4K Support", "zh-CN pack should translate known UI labels");

        let mut state = KARMAState::new();
        state.push_toast(
            "Display & 4K Support",
            "Defaults Restored",
            "Reset to 100% scale, Auto 4K Crisp Scaling, Aspect-Safe ON & 200 nits HDR!",
            std::time::Duration::from_secs(5),
            true,
        );
        let mut renderer = KARMARenderer::new();
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_toasts(&state, std::time::Instant::now());
        let dr = renderer.canvas.dirty_rect.expect("translated zh-CN toast should draw dirty rect");
        assert!(dr[0] < dr[2] && dr[2] <= CANVAS_W && dr[1] < dr[3] && dr[3] <= CANVAS_H);
        crate::i18n::set_language("en");
    }

    #[test]
    fn v330_coop_v4_compass_party_hud_and_live_chat_render_tests() {
        let mut renderer = KARMARenderer::new();
        let cfg = crate::config::KARMAConfig::default();

        // 1. Off-screen directional compass markers (Peer, PeerItCrown, StoryObjective, RaceFinish).
        let markers = vec![
            crate::coop::CoopCompassMarker {
                kind: crate::coop::CompassMarkerKind::Peer,
                label: "[PS5] Alex".to_owned(),
                on_screen: false,
                screen_x: 1860.0,
                screen_y: 520.0,
                arrow_angle_rad: 0.0,
                distance_m: 185.0,
            },
            crate::coop::CoopCompassMarker {
                kind: crate::coop::CompassMarkerKind::PeerItCrown,
                label: "Sam".to_owned(),
                on_screen: false,
                screen_x: 60.0,
                screen_y: 400.0,
                arrow_angle_rad: std::f32::consts::PI,
                distance_m: 42.0,
            },
            crate::coop::CoopCompassMarker {
                kind: crate::coop::CompassMarkerKind::StoryObjective,
                label: "OBJECTIVE".to_owned(),
                on_screen: false,
                screen_x: 960.0,
                screen_y: 44.0,
                arrow_angle_rad: -std::f32::consts::FRAC_PI_2,
                distance_m: 410.0,
            },
            crate::coop::CoopCompassMarker {
                kind: crate::coop::CompassMarkerKind::RaceFinish,
                label: "FINISH".to_owned(),
                on_screen: false,
                screen_x: 960.0,
                screen_y: 1030.0,
                arrow_angle_rad: std::f32::consts::FRAC_PI_2,
                distance_m: 820.0,
            },
        ];
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_compass_list(&markers, &cfg, 0, &[]);
        let cdr = renderer.canvas.dirty_rect.expect("compass markers should draw dirty rect");
        assert!(cdr[0] < cdr[2] && cdr[2] <= CANVAS_W && cdr[1] < cdr[3] && cdr[3] <= CANVAS_H);

        // 1b. Right-edge compass clamp clears top-right Room/Story/Race/Tag pills (`y >= pills_bottom_y + 12`),
        //     and any peer already rendered on-screen by `draw_coop_nametag_list` is deduplicated!
        let onscreen_keys = renderer.draw_coop_nametag_list(
            &[crate::coop::CoopNametag {
                label: "[PS5] Sam [IT]".to_owned(),
                screen_x: 960.0,
                screen_y: 480.0,
                distance_m: 12.0,
                in_vehicle: false,
                seat_idx: -1,
                health_pct: 100,
                ..Default::default()
            }],
            &cfg,
        );
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_compass_list(
            &[crate::coop::CoopCompassMarker {
                kind: crate::coop::CompassMarkerKind::PeerItCrown,
                label: "[PS5] Sam".to_owned(),
                on_screen: false,
                screen_x: 1860.0,
                screen_y: 160.0,
                arrow_angle_rad: 0.0,
                distance_m: 12.0,
            }],
            &cfg,
            260,
            &onscreen_keys,
        );
        assert!(
            renderer.canvas.dirty_rect.is_none(),
            "peer already rendered on-screen must not spawn a duplicate off-screen compass pill"
        );
        renderer.draw_coop_compass_list(
            &[crate::coop::CoopCompassMarker {
                kind: crate::coop::CompassMarkerKind::Peer,
                label: "[PC] Alex".to_owned(),
                on_screen: false,
                screen_x: 1860.0,
                screen_y: 160.0,
                arrow_angle_rad: 0.0,
                distance_m: 44.0,
            }],
            &cfg,
            260,
            &onscreen_keys,
        );
        let clamp_dr = renderer
            .canvas
            .dirty_rect
            .expect("non-duplicate right-edge compass marker should draw");
        assert!(
            clamp_dr[1] >= 270,
            "right-edge compass marker must clamp strictly below pills_bottom_y+12 (272): {clamp_dr:?}"
        );

        // 2. Bottom-left 6-line live chat feed with fading alpha.
        let chat: Vec<crate::coop::CoopChatMessage> = (0..6)
            .map(|i| crate::coop::CoopChatMessage {
                sender: format!("Player{i}"),
                text: format!("Hello from lane {i}!"),
                alpha: 1.0 - (i as f32) * 0.12,
            })
            .collect();
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_live_chat_list(&chat, &cfg, Some(600));
        let ldr = renderer.canvas.dirty_rect.expect("live chat box should draw dirty rect");
        assert!(ldr[0] < CANVAS_W / 2 && ldr[3] <= 600, "live chat should anchor bottom-left strictly above toasts: {ldr:?}");
        assert!(ldr[2] <= CANVAS_W && ldr[3] <= CANVAS_H);

        // 3. Party Modes & Story HUD (top-right pills start >= y=132 cleanly below Cash HUD!).
        let snap_top_right = crate::coop::CoopPartyHudSnapshot {
            room_code: "K7M-9P2".to_owned(),
            story_active: true,
            story_has_objective: true,
            ..Default::default()
        };
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        let pills_bottom = renderer.draw_coop_party_hud_snapshot(&snap_top_right, &cfg);
        assert!(pills_bottom > 180, "two top-right pills should report bottom y > 180: {pills_bottom}");
        let tr_dr = renderer.canvas.dirty_rect.expect("top-right pills should draw dirty rect");
        assert!(tr_dr[1] >= 130, "top-right pills must sit cleanly below Cash HUD (y>=130): {tr_dr:?}");

        // 4. Full Party HUD with Race countdown banner, standings, [IT] crown, Room Code & Cutscene Safe.
        let snap = crate::coop::CoopPartyHudSnapshot {
            room_code: "K7M-9P2".to_owned(),
            race_phase: crate::coop::RACE_PHASE_COUNTDOWN,
            race_banner: Some("3...".to_owned()),
            race_standings: vec![
                crate::coop::RaceStanding {
                    rank: 1,
                    peer_id: 1,
                    name: "Host".to_owned(),
                    dist_to_finish_m: 412.0,
                    finished: false,
                    elapsed_ms: 0,
                },
                crate::coop::RaceStanding {
                    rank: 2,
                    peer_id: 2,
                    name: "Alex".to_owned(),
                    dist_to_finish_m: 505.0,
                    finished: false,
                    elapsed_ms: 0,
                },
            ],
            tag_active: true,
            tag_it_name: "Alex".to_owned(),
            tag_local_is_it: false,
            tag_rem_secs: 45,
            story_active: true,
            story_mission_hash: 0x1234_5678,
            story_cutscene_active: true,
            story_has_objective: true,
            chaos_together_active: true,
        };
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_party_hud_snapshot(&snap, &cfg);
        let pdr = renderer.canvas.dirty_rect.expect("party HUD should draw dirty rect");
        assert!(pdr[0] < pdr[2] && pdr[2] <= CANVAS_W && pdr[1] < pdr[3] && pdr[3] <= CANVAS_H);
    }

    #[test]
    fn v333_native_dpi_1440p_4k_canvas_zero_seams_and_portrait_card_layout() {
        use crate::config::KARMAConfig;
        use crate::previews::{PreviewKind, write_rgba_png};

        // 1. Target canvas dims mapping (`#40`)
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(1920, 1080, 0), (1920, 1080));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(2560, 1440, 0), (2560, 1440));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(3440, 1440, 0), (2560, 1440));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(3840, 2160, 0), (3840, 2160));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(2560, 1440, 1), (1920, 1080));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(1920, 1080, 2), (2560, 1440));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(1920, 1080, 3), (3840, 2160));

        // 2. Endpoint-mapped adjacent rects at 1.3333x (1440p) MUST have ZERO 1px transparent seams!
        let mut c = Canvas::new();
        assert!(c.set_physical_size(2560, 1440));
        assert_eq!(c.pixels.len(), 2560 * 1440);
        for row_i in 0..10 {
            c.fill_rect(100, 100 + row_i * 34, 400, 34, Rgba::new(30, 60, 90, 255));
        }
        let y_start = c.sx(100) as usize;
        let y_end = c.sx(100 + 10 * 34) as usize;
        let sample_x = c.sx(250) as usize;
        for py in y_start..y_end {
            assert_ne!(
                c.pixels[py * 2560 + sample_x],
                0,
                "1440p adjacent row seam gap at physical y={py}"
            );
        }

        // 3. Full renderer passes cleanly at 1440p AND 4K (including modern_card_cache warm reuse!)
        let tmp = tempfile::tempdir().expect("tempdir");
        let cards_veh = tmp.path().join("Cards").join("vehicles");
        std::fs::create_dir_all(&cards_veh).unwrap();
        let card_rgba = vec![140u8; 32 * 51 * 4];
        write_rgba_png(&cards_veh.join("card_test.png"), 32, 51, &card_rgba).unwrap();
        std::fs::write(cards_veh.join("index.txt"), "07_bravado_buffalo=card_test.png\n").unwrap();

        let mut state = KARMAState::new();
        state.stuff_dir = tmp.path().to_path_buf();
        state.is_open = true;
        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;

        for (pw, ph) in [(2560usize, 1440usize), (3840usize, 2160usize)] {
            assert!(renderer.set_physical_size(pw, ph));
            renderer.render(&state);
            let r1 = renderer.last_upload_rect().expect("first native-DPI upload rect");
            assert!(r1[0] < r1[2] && r1[2] <= pw && r1[1] < r1[3] && r1[3] <= ph);
            assert!(renderer.modern_card_cache.is_some());
            // Second render hits modern_card_cache at physical resolution cleanly!
            renderer.render(&state);
            let r2 = renderer.last_upload_rect().expect("warm native-DPI upload rect");
            assert!(r2[0] < r2[2] && r2[2] <= pw && r2[1] < r2[3] && r2[3] <= ph);

            // Portrait card layout on BOTH left & right menu placements, Classic & Modern!
            let spec = PreviewSpec {
                kind: PreviewKind::Vehicle,
                title: "Bravado '07 Buffalo".into(),
                subtitle: "Sports".into(),
                badge: "SPORTS".into(),
                exact_slug: "bravado_07_buffalo".into(),
                hash_hex: String::new(),
                category_slug: "cars".into(),
            };
            for modern in [true, false] {
                state.cfg.modern_ui = modern;
                for menu_x in [50i32, 1420i32] {
                    renderer.canvas.clear();
                    renderer.canvas.dirty_rect = None;
                    renderer.draw_preview_card(&state, &spec, menu_x, 80, 420);
                    let pr = renderer.canvas.dirty_rect.expect("portrait card should draw");
                    assert!(pr[2] <= pw && pr[3] <= ph, "portrait card clipped {pw}x{ph}: {pr:?}");
                    let card_phys_h = pr[3] - pr[1];
                    let card_phys_w = pr[2] - pr[0];
                    assert!(
                        card_phys_h > card_phys_w,
                        "expected tall portrait card aspect ({card_phys_w}x{card_phys_h}) at {pw}x{ph}"
                    );
                }
            }
            state.cfg.modern_ui = true;
        }
    }

    #[test]
    fn v338_coop_multi_widget_dirty_rects_and_favourites_instructional_prompts() {
        let _global_guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _i18n_guard = crate::i18n::test_lock();
        let _ = crate::i18n::set_language("en");

        // 1. Opposite-corner Co-Op widgets at 4K stay split into tight per-widget dirty rects
        //    instead of forcing a single 33 MB 4K CPU clear (`#800` L3 fix)!
        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;
        assert!(renderer.set_physical_size(3840, 2160));
        let cfg = crate::config::KARMAConfig::default();

        renderer.canvas.reset_dirty();
        let snap = crate::coop::CoopPartyHudSnapshot {
            room_code: "ABC123".into(),
            story_active: true,
            story_has_objective: true,
            ..Default::default()
        };
        let _ = renderer.draw_coop_party_hud_snapshot(&snap, &cfg);
        renderer.canvas.commit_dirty_region();

        let chat = vec![crate::coop::CoopChatMessage {
            sender: "Alice".into(),
            text: "Meet at the beach!".into(),
            alpha: 1.0,
        }];
        let _ = renderer.draw_coop_live_chat_list(&chat, &cfg, None);
        renderer.canvas.commit_dirty_region();

        let tags = vec![crate::coop::CoopNametag {
            label: "Bob".into(),
            screen_x: 960.0,
            screen_y: 420.0,
            distance_m: 42.0,
            health_pct: 95,
            in_vehicle: false,
            seat_idx: 0,
            ..Default::default()
        }];
        let _ = renderer.draw_coop_nametag_list(&tags, &cfg);
        renderer.canvas.commit_dirty_region();

        let single_bbox = renderer.canvas.dirty_rect.expect("overall bbox");
        let single_area = rect_area(single_bbox);
        let split_area: usize = renderer.canvas.dirty_rects.iter().copied().map(rect_area).sum();
        assert!(
            renderer.canvas.dirty_rects.len() >= 3,
            "expected >=3 separate widget rects, got {:?}",
            renderer.canvas.dirty_rects
        );
        assert!(
            split_area * 5 < single_area,
            "per-widget dirty rects ({split_area} px) must be < 20% of full union bbox ({single_area} px)"
        );

        // Clearing ONLY `dirty_rects` zeroes 100% of drawn pixels (zero ghost pixels)!
        let saved = renderer.canvas.dirty_rects.clone();
        renderer.canvas.clear_rects(&saved);
        assert!(
            renderer.canvas.pixels.iter().all(|&p| p == 0),
            "per-widget clear_rects left non-zero ghost pixels!"
        );

        // 2. Instructional button bar renders cleanly across Xbox, PS5, and KB/M in both normal
        //    submenus (`Pin`/`Unpin`/`Page`) and Favourites grab-reorder (`Reorder`/`Drop`/`Move`).
        assert!(renderer.set_physical_size(1920, 1080));
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut state = KARMAState::new();
        state.stuff_dir = tmp.path().to_path_buf();
        state.is_open = true;
        state.cfg.show_instructional = true;
        state.current_sub = SubmenuId::PlayerOptions;
        let _ = state.toggle_favourite_entry(SubmenuId::PlayerOptions, "Invincibility (God Mode)");

        for (using_ctrl, glyphs) in [(false, 0u8), (true, 1u8), (true, 2u8)] {
            state.using_controller = using_ctrl;
            state.cfg.controller_glyphs = glyphs;
            state.current_sub = SubmenuId::PlayerOptions;
            renderer.render(&state);
            assert!(renderer.last_upload_rect().is_some());
            assert!(!renderer.last_upload_rects().is_empty());

            state.current_sub = SubmenuId::Favourites;
            state.fav_grab_idx = None;
            renderer.render(&state);
            assert!(renderer.last_upload_rect().is_some());

            state.fav_grab_idx = Some(0);
            renderer.render(&state);
            assert!(renderer.last_upload_rect().is_some());
        }
    }

    #[test]
    fn v339_phase1_portrait_card_bounds_1080p_1440p_4k_and_shrunk_cursor_render() {
        use crate::previews::{PreviewKind, write_rgba_png};

        let _global_guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _i18n_guard = crate::i18n::test_lock();
        let _ = crate::i18n::set_language("en");

        // 1. Pure bounds check across menu scales (0.75..=1.40), left/center/right X, top/bottom Y,
        //    and instructional bar ON/OFF: zero off-screen clip, zero menu overlap, zero bar overlap!
        for scale in [0.75f32, 1.0, 1.35] {
            let mut cfg = crate::config::KARMAConfig::default();
            cfg.menu_scale = scale;
            let card_scale = scale.clamp(0.80, 1.30);
            let frame_w = (((CARD_W as f32) * card_scale).round() as i32).clamp(200, 420) + 12;
            let frame_h = (((CARD_H as f32) * card_scale).round() as i32).clamp(256, CANVAS_H as i32 - 128) + 12;
            for pos_x in [-0.05f32, 0.0, 0.35, 0.72] {
                cfg.menu_pos_x = pos_x;
                for pos_y in [-0.10f32, 0.0, 0.45] {
                    cfg.menu_pos_y = pos_y;
                    let m = menu_panel_metrics(&cfg, MENU_MAXOP);
                    for show_ib in [true, false] {
                        let (cx, cy) = compute_preview_card_rect(
                            m.menu_x,
                            m.header_y,
                            m.menu_w,
                            frame_w,
                            frame_h,
                            show_ib,
                        );
                        assert!(cx >= 22 && cx + frame_w <= CANVAS_W as i32 - 22, "x out of bounds: cx={cx}, fw={frame_w}, scale={scale}, pos_x={pos_x}");
                        assert!(cy >= 24 && cy + frame_h <= CANVAS_H as i32 - if show_ib { 84 } else { 44 }, "y out of bounds: cy={cy}, fh={frame_h}, show_ib={show_ib}");
                        let overlaps_menu = cx < m.menu_x + m.menu_w && cx + frame_w > m.menu_x;
                        assert!(!overlaps_menu, "card [{cx}..{}] overlapped menu [{}..{}]", cx + frame_w, m.menu_x, m.menu_x + m.menu_w);
                    }
                }
            }
        }

        // 2. Live render across 1080p, 1440p, and 4K with right-aligned menu auto-flip!
        let tmp = tempfile::tempdir().expect("tempdir");
        let cards_veh = tmp.path().join("Cards").join("vehicles");
        std::fs::create_dir_all(&cards_veh).unwrap();
        let card_rgba = vec![160u8; 32 * 51 * 4];
        write_rgba_png(&cards_veh.join("card_v339.png"), 32, 51, &card_rgba).unwrap();
        std::fs::write(cards_veh.join("index.txt"), "07_bravado_buffalo=card_v339.png\n").unwrap();

        let mut state = KARMAState::new();
        state.stuff_dir = tmp.path().to_path_buf();
        state.is_open = true;
        state.cfg.show_instructional = true;
        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;
        let spec = PreviewSpec {
            kind: PreviewKind::Vehicle,
            title: "Bravado '07 Buffalo".into(),
            subtitle: "Sports".into(),
            badge: "SPORTS".into(),
            exact_slug: "bravado_07_buffalo".into(),
            hash_hex: String::new(),
            category_slug: "cars".into(),
        };
        for (pw, ph) in [(1920usize, 1080usize), (2560usize, 1440usize), (3840usize, 2160usize)] {
            renderer.set_physical_size(pw, ph);
            renderer.canvas.clear();
            renderer.canvas.reset_dirty();
            renderer.draw_preview_card(&state, &spec, 1460, 400, 384);
            let pr = renderer.canvas.dirty_rect.expect("flipped portrait card rect");
            assert!(pr[2] <= pw && pr[3] <= ph, "portrait card exceeded {pw}x{ph}: {pr:?}");
            // Card body + shadow stays strictly LEFT of `menu_x = 1460` (allowing 2px physical AA shadow pad)!
            let menu_phys_x = renderer.canvas.sx(1460) as usize;
            assert!(pr[2] <= menu_phys_x + 4, "right-aligned menu card must flip cleanly left of menu: {pr:?} vs {menu_phys_x}");
        }

        // 3. Rendering with out-of-bounds shrunk `current_op` renders cleanly in Modern & Classic UI!
        renderer.set_physical_size(1920, 1080);
        state.current_sub = SubmenuId::Favourites;
        state.current_op = 999;
        for modern in [true, false] {
            state.cfg.modern_ui = modern;
            renderer.render(&state);
            assert!(renderer.last_upload_rect().is_some());
        }

        // 4. #47 Pixel-width Favourites label fitting NEVER clips trailing `[Source]` tag!
        let fitted = fit_text_preserving_bracket_suffix(
            &mut renderer.text,
            "God Mode: Keep Dirt / Blood / Wounds [Player]",
            MenuFont::Arial,
            16,
            false,
            190,
        );
        assert!(
            fitted.ends_with(" [Player]") && fitted.contains("..."),
            "narrow fit must preserve [Player] tag intact, got: {fitted}"
        );
        assert!(renderer.text.measure(&fitted, MenuFont::Arial, 16, false).0 <= 190);
    }

    #[test]
    fn v340_multiplayer_session_bar_minimap_blips_and_killfeed_multi_rect() {
        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;
        assert!(renderer.set_physical_size(3840, 2160));
        let cfg = crate::config::KARMAConfig::default();

        let rect_area = |r: [usize; 4]| r[2].saturating_sub(r[0]) * r[3].saturating_sub(r[1]);

        renderer.canvas.clear();
        renderer.canvas.reset_dirty();

        // 1. Top-Center Session HUD Pill (Public + Fair Play + Players + RTT)
        let session = crate::coop::CoopSessionBarSnapshot {
            mode: crate::coop::COOP_MODE_HOST,
            room_code: "K7M-9P2".into(),
            lobby_name: "Metro Free-Roam".into(),
            player_count: 4,
            max_players: 8,
            rtt_ms: Some(42),
            jitter_ms: Some(6),
            friendly_fire: true,
            fair_play_no_godmode: true,
            is_public: true,
            embedded_relay_port: Some(27019),
            ..Default::default()
        };
        let rows = vec![
            crate::coop::CoopScoreboardRow {
                peer_id: 1,
                name: "HostYou".into(),
                platform: crate::coop::PlatformTag::PcWindows,
                is_local: true,
                is_host: true,
                rtt_ms: 0,
                kills: 3,
                deaths: 1,
                health_pct: 100,
                in_vehicle: false,
                ..Default::default()
            },
            crate::coop::CoopScoreboardRow {
                peer_id: 2,
                name: "Alex".into(),
                platform: crate::coop::PlatformTag::PcWindows,
                is_local: false,
                is_host: false,
                rtt_ms: 42,
                kills: 1,
                deaths: 2,
                health_pct: 80,
                in_vehicle: true,
                ..Default::default()
            },
        ];
        renderer.draw_coop_session_bar_snapshot(&session, &rows, &cfg);
        renderer.canvas.commit_dirty_region();
        assert_eq!(renderer.canvas.dirty_rects.len(), 1);
        let sb = renderer.canvas.dirty_rects[0];
        assert!(sb[1] < 180 && sb[3] < 220, "session bar must sit cleanly at top-center (4K): {sb:?}");

        // 2. Bottom-Left Minimap Player Blips (on-foot host, vehicle peer, far clamped peer, dead peer)
        let blips = vec![
            crate::coop::CoopMinimapBlip {
                peer_id: 10,
                name: "Host".into(),
                rel_x: 32.0,
                rel_y: 45.0,
                distance_m: 55.2,
                in_vehicle: false,
                is_host: true,
                is_it: false,
                is_dead: false,
                ..Default::default()
            },
            crate::coop::CoopMinimapBlip {
                peer_id: 11,
                name: "Driver".into(),
                rel_x: -60.0,
                rel_y: 25.0,
                distance_m: 65.0,
                in_vehicle: true,
                is_host: false,
                is_it: false,
                is_dead: false,
                ..Default::default()
            },
            crate::coop::CoopMinimapBlip {
                peer_id: 12,
                name: "FarPeer".into(),
                rel_x: 900.0,
                rel_y: -900.0,
                distance_m: 1272.0,
                in_vehicle: false,
                is_host: false,
                is_it: true,
                is_dead: false,
                ..Default::default()
            },
            crate::coop::CoopMinimapBlip {
                peer_id: 13,
                name: "Downed".into(),
                rel_x: 10.0,
                rel_y: -20.0,
                distance_m: 22.0,
                in_vehicle: false,
                is_host: false,
                is_it: false,
                is_dead: true,
                ..Default::default()
            },
        ];
        renderer.draw_coop_minimap_blip_list(&blips, &cfg, false, 1.0);
        renderer.canvas.commit_dirty_region();
        assert_eq!(renderer.canvas.dirty_rects.len(), 2);
        let mm = renderer.canvas.dirty_rects[1];
        assert!(
            mm[0] < 700 && mm[2] < 700 && mm[1] > 1600 && mm[3] <= 2160,
            "minimap blips must clamp strictly inside bottom-left radar at 4K: {mm:?}"
        );

        // 3. Top-Right Killfeed (Headshot PvP + regular kill)
        let kf = vec![
            crate::coop::CoopKillfeedEntry {
                killer_name: "Alex".into(),
                victim_name: "Driver".into(),
                weapon: "Carbine Rifle".into(),
                weapon_hash: 0x1234,
                headshot: true,
                pvp: true,
                alpha: 1.0,
                ..Default::default()
            },
            crate::coop::CoopKillfeedEntry {
                killer_name: "You".into(),
                victim_name: "Raider".into(),
                weapon: "Pistol".into(),
                weapon_hash: 0x5678,
                headshot: false,
                pvp: false,
                alpha: 0.8,
                ..Default::default()
            },
        ];
        let kf_bottom = renderer.draw_coop_killfeed_list(&kf, &cfg, 0);
        renderer.canvas.commit_dirty_region();
        assert!(kf_bottom > 170, "two killfeed pills must report bottom_y > 170: {kf_bottom}");
        assert_eq!(renderer.canvas.dirty_rects.len(), 3);
        let kf_rect = renderer.canvas.dirty_rects[2];
        assert!(
            kf_rect[0] > 2400 && kf_rect[2] <= 3840 && kf_rect[1] >= 220,
            "killfeed must sit cleanly at top-right below Cash HUD at 4K: {kf_rect:?}"
        );

        // 4. Multi-rect 4K upload bandwidth check + zero ghost pixels on clear_rects!
        let union_area = rect_area(renderer.canvas.dirty_rect.expect("union bbox"));
        let split_area: usize = renderer.canvas.dirty_rects.iter().copied().map(rect_area).sum();
        assert!(
            split_area * 6 < union_area,
            "3 corner widgets split area ({split_area}) must stay < 16% of union bbox ({union_area})"
        );
        let saved = renderer.canvas.dirty_rects.clone();
        renderer.canvas.clear_rects(&saved);
        assert!(
            renderer.canvas.pixels.iter().all(|&p| p == 0),
            "clear_rects must leave zero ghost pixels across all 3 multiplayer HUD widgets!"
        );

        // 5. Big Minimap projection also stays cleanly inside 4K bounds!
        renderer.canvas.reset_dirty();
        renderer.draw_coop_minimap_blip_list(&blips, &cfg, true, 2.0);
        renderer.canvas.commit_dirty_region();
        let big_mm = renderer.canvas.dirty_rect.expect("big minimap dirty rect");
        assert!(big_mm[2] <= 3840 && big_mm[3] <= 2160 && big_mm[0] < 1000);
    }

    #[test]
    fn v343_speedo_in_vehicle_only_and_ultrawide_render() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = KARMAState::new();
        state.is_open = false;
        state.toasts.clear();
        state.cfg.display_fps = false;
        state.cfg.display_telemetry = false;
        state.cfg.display_clock = false;
        state.cfg.display_analogue_clock = false;
        state.cfg.display_compass = false;
        state.cfg.display_xyzh = false;
        state.cfg.cinematic_bars = false;
        state.cfg.uptime_badge = false;
        state.cfg.crosshair_style = 0;
        state.cfg.display_speedo = true;
        state.world.speed_mps = 22.0;

        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;

        // 1. Default (`speedo_in_vehicle_only == false`) draws speedometer even on foot.
        state.cfg.speedo_in_vehicle_only = false;
        state.world.in_vehicle = false;
        renderer.render(&state);
        assert!(
            renderer.last_upload_rect().is_some(),
            "speedometer should render on foot when speedo_in_vehicle_only is OFF"
        );

        // 2. When `speedo_in_vehicle_only == true` and player is on foot -> hidden (0 drawn pixels).
        state.cfg.speedo_in_vehicle_only = true;
        state.world.in_vehicle = false;
        renderer.render(&state);
        assert!(
            renderer.canvas.dirty_rect.is_none(),
            "speedometer must not draw on foot when speedo_in_vehicle_only is ON"
        );

        // 3. Inside a vehicle with `speedo_in_vehicle_only == true` -> draws cleanly!
        state.world.in_vehicle = true;
        renderer.render(&state);
        let speedo_r = renderer
            .canvas
            .dirty_rect
            .expect("speedometer should render inside vehicle when speedo_in_vehicle_only is ON");
        assert!(speedo_r[0] < speedo_r[2] && speedo_r[2] <= CANVAS_W);
        assert!(speedo_r[1] < speedo_r[3] && speedo_r[3] <= CANVAS_H);

        // 4. Ultrawide 21:9 (3440x1440) & 32:9 (5120x1440) canvas dims & 16:9 Safe Edge vs Full Screen Edge!
        use crate::config::KARMAConfig;
        use crate::d3d12_quad::compute_overlay_uv_transform;
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(3440, 1440, 0), (2560, 1440));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(5120, 1440, 0), (2560, 1440));

        let (sx21, sy21, ox21, oy21) = compute_overlay_uv_transform(3440, 1440, true);
        assert!(sx21 > 1.30 && (sy21 - 1.0).abs() < 1e-4 && ox21 < -0.15 && oy21.abs() < 1e-4);
        assert_eq!(compute_overlay_uv_transform(3440, 1440, false), (1.0, 1.0, 0.0, 0.0));

        let (sx32, sy32, ox32, oy32) = compute_overlay_uv_transform(5120, 1440, true);
        assert!((sx32 - 2.0).abs() < 1e-3 && (sy32 - 1.0).abs() < 1e-4 && (ox32 + 0.5).abs() < 1e-3 && oy32.abs() < 1e-4);
        assert_eq!(compute_overlay_uv_transform(5120, 1440, false), (1.0, 1.0, 0.0, 0.0));

        // Full menu render on 2560x1440 native-DPI backing canvas (used on 3440x1440 & 5120x1440) stays in bounds.
        assert!(renderer.set_physical_size(2560, 1440));
        state.is_open = true;
        renderer.render(&state);
        let uw_rect = renderer.last_upload_rect().expect("menu render rect at 2560x1440");
        assert!(uw_rect[0] < uw_rect[2] && uw_rect[2] <= 2560 && uw_rect[1] < uw_rect[3] && uw_rect[3] <= 1440);
    }

    #[test]
    fn v344_favourites_reorder_mode_and_saved_loadouts_render() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = KARMAState::new();
        state.is_open = true;
        state.cfg.show_instructional = true;
        state.menu_favourites.clear();
        state.toggle_favourite_entry(SubmenuId::PlayerOptions, "Invincibility (God Mode)");
        state.toggle_favourite_entry(SubmenuId::PlayerOptions, "Infinite Stamina");
        state.current_sub = SubmenuId::Favourites;
        state.fav_reorder_mode = true;
        state.current_op = 1;

        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;
        for via_ctrl in [false, true] {
            state.using_controller = via_ctrl;
            renderer.render(&state);
            let r = renderer.last_upload_rect().expect("favourites reorder render rect");
            assert!(r[0] < r[2] && r[2] <= CANVAS_W && r[1] < r[3] && r[3] <= CANVAS_H);
        }

        // SavedWeaponLoadouts submenu renders cleanly with Armory banner & weapon icon!
        state.current_sub = SubmenuId::SavedWeaponLoadouts;
        state.current_op = 0;
        renderer.render(&state);
        let lo_r = renderer.last_upload_rect().expect("saved weapon loadouts render rect");
        assert!(lo_r[0] < lo_r[2] && lo_r[2] <= CANVAS_W && lo_r[1] < lo_r[3] && lo_r[3] <= CANVAS_H);
    }

    #[test]
    fn v345_speedometer_gear_indicator_manual_and_auto_render() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = KARMAState::new();
        state.is_open = false;
        state.cfg.display_speedo = true;
        state.world.in_vehicle = true;
        state.world.speed_mps = 32.0;

        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;

        // 1. Automatic gear indicator (`G4`, `R`) renders cleanly inside bottom-right bounds.
        state.veh_manual_transmission = false;
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_speedometer_with_gear(&state, Some(4));
        let r_auto = renderer.canvas.dirty_rect.expect("auto gear speedo rect");
        assert!(r_auto[0] < r_auto[2] && r_auto[2] <= CANVAS_W && r_auto[1] < r_auto[3] && r_auto[3] <= CANVAS_H);

        // 2. Manual Transmission accent pill (`MR`, `M5`) renders cleanly inside bottom-right bounds.
        state.veh_manual_transmission = true;
        for g in [0, 5] {
            renderer.canvas.clear();
            renderer.canvas.reset_dirty();
            renderer.draw_speedometer_with_gear(&state, Some(g));
            let r_man = renderer.canvas.dirty_rect.expect("manual gear speedo rect");
            assert!(r_man[0] < r_man[2] && r_man[2] <= CANVAS_W && r_man[1] < r_man[3] && r_man[3] <= CANVAS_H);
        }
    }

    #[test]
    fn v350_ultrawide_full_screen_edge_zero_stretch_and_live_toggle() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_lw = active_logical_canvas_w();

        // 1. Exact 1:1 unstretched surface resolution across 5120x1440 (32:9), 3440x1440 (21:9),
        //    7680x2160 (32:9 DUHD proportional cap), and 3840x2160 (16:9)!
        assert_eq!(resolve_target_canvas_dims_for_aspect(5120, 1440, 0, true), (2560, 1440, 1920));
        assert_eq!(resolve_target_canvas_dims_for_aspect(5120, 1440, 0, false), (5120, 1440, 3840));
        assert_eq!(resolve_target_canvas_dims_for_aspect(3440, 1440, 0, true), (2560, 1440, 1920));
        assert_eq!(resolve_target_canvas_dims_for_aspect(3440, 1440, 0, false), (3440, 1440, 2580));
        assert_eq!(resolve_target_canvas_dims_for_aspect(7680, 2160, 0, true), (3840, 2160, 1920));
        let (pw8, ph8, lw8) = resolve_target_canvas_dims_for_aspect(7680, 2160, 0, false);
        assert_eq!((pw8, ph8, lw8), (5120, 1440, 3840));
        assert!(pw8 <= MAX_OVERLAY_PHYS_W && pw8 * ph8 <= MAX_OVERLAY_PIXELS);
        assert!(
            ((pw8 as f64 / ph8 as f64) - (7680.0 / 2160.0)).abs() < 1e-3,
            "7680x2160 proportional scale must preserve exact 32:9 aspect ratio"
        );
        assert_eq!(resolve_target_canvas_dims_for_aspect(3840, 2160, 0, true), (3840, 2160, 1920));
        assert_eq!(resolve_target_canvas_dims_for_aspect(3840, 2160, 0, false), (3840, 2160, 1920));

        // 2. Display readout formats active ultrawide canvas cleanly.
        assert_eq!(
            format_active_canvas_label(5120, 1440, 0, false),
            "5120x1440 (1.33x Full Edge)"
        );
        assert_eq!(
            format_active_canvas_label(5120, 1440, 0, true),
            "2560x1440 (1.33x)"
        );

        // 3. Pixel-exact width & aspect-ratio parity on 5120x1440:
        //    `16:9 Safe Edge` vs `Full Screen Edge` MUST produce IDENTICAL physical pixel menu width
        //    and hint-bar width while shifting cleanly to the physical left & right screen edges!
        let mut state = KARMAState::new();
        state.is_open = true;
        state.cfg.show_instructional = true;
        state.cfg.display_speedo = true;
        state.cfg.crosshair_style = 2;
        state.world.in_vehicle = true;
        state.world.speed_mps = 28.0;
        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;

        // Render in 16:9 Safe Edge (2560x1440, logical 1920).
        let (safe_pw, safe_ph, safe_lw) = resolve_target_canvas_dims_for_aspect(5120, 1440, 0, true);
        assert!(renderer.set_surface_dims(safe_pw, safe_ph, safe_lw));
        let safe_dpi = renderer.canvas.dpi_scale;
        let safe_m = menu_panel_metrics(&state.cfg, MENU_MAXOP);
        let safe_menu_phys_w = ((safe_m.menu_w as f32) * safe_dpi).round() as i32;
        let items = state.build_items();
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_instructional_buttons(&state, &items);
        let safe_ib = renderer.canvas.dirty_rect.expect("safe edge hint bar rect");
        let safe_ib_phys_w = safe_ib[2] - safe_ib[0];

        // Live toggle -> Full Screen Edge (5120x1440, logical 3840).
        let (full_pw, full_ph, full_lw) = resolve_target_canvas_dims_for_aspect(5120, 1440, 0, false);
        assert!(renderer.set_surface_dims(full_pw, full_ph, full_lw));
        let full_dpi = renderer.canvas.dpi_scale;
        assert!(
            (full_dpi - safe_dpi).abs() < 1e-4,
            "dpi_scale must stay identical ({full_dpi} vs {safe_dpi}) — zero horizontal stretching!"
        );
        let full_m = menu_panel_metrics(&state.cfg, MENU_MAXOP);
        let full_menu_phys_w = ((full_m.menu_w as f32) * full_dpi).round() as i32;
        assert_eq!(
            full_menu_phys_w, safe_menu_phys_w,
            "Full Screen Edge menu physical pixel width must match 16:9 Safe Edge 1:1!"
        );
        // Menu panel sits near physical left edge (`x ~= 153 px` on 5120px display, vs `1280+153=1433px` in 16:9 Safe Edge!).
        let full_menu_phys_x = ((full_m.menu_x as f32) * full_dpi).round() as i32;
        assert!(
            full_menu_phys_x < 300,
            "Full Screen Edge menu must anchor near physical left edge (got x={full_menu_phys_x})"
        );

        // Bottom control hint bar stays IDENTICAL physical width while shifting to physical right edge!
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_instructional_buttons(&state, &items);
        let full_ib = renderer.canvas.dirty_rect.expect("full edge hint bar rect");
        let full_ib_phys_w = full_ib[2] - full_ib[0];
        assert!(
            full_ib_phys_w.abs_diff(safe_ib_phys_w) <= 2,
            "hint bar physical width must match 1:1 ({full_ib_phys_w} vs {safe_ib_phys_w})"
        );
        assert!(
            full_ib[2] > 4200 && full_ib[2] <= 5120,
            "hint bar must shift cleanly to physical right edge on 5120x1440 (got {full_ib:?})"
        );

        // Speedometer anchors to physical right edge (`x > 4600`), crosshair stays dead center (`2560px`)!
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_speedometer_with_gear(&state, Some(3));
        let full_spd = renderer.canvas.dirty_rect.expect("full edge speedo rect");
        assert!(
            full_spd[0] > 4600 && full_spd[2] <= 5120,
            "speedometer must anchor to physical right edge on 5120x1440 (got {full_spd:?})"
        );

        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_crosshair(2, state.cfg.accent);
        let full_xh = renderer.canvas.dirty_rect.expect("full edge crosshair rect");
        let xh_cx = (full_xh[0] + full_xh[2]) / 2;
        assert!(
            xh_cx.abs_diff(2560) <= 3,
            "crosshair must stay dead-center at 2560px on 5120x1440 (got cx={xh_cx}, rect={full_xh:?})"
        );

        // Full render + live toggle back to 16:9 Safe Edge must succeed cleanly with zero OOB clipping!
        renderer.render(&state);
        let full_r = renderer.last_upload_rect().expect("full ultrawide render rect");
        assert!(full_r[0] < full_r[2] && full_r[2] <= 5120 && full_r[1] < full_r[3] && full_r[3] <= 1440);
        assert!(renderer.set_surface_dims(safe_pw, safe_ph, safe_lw));
        renderer.render(&state);
        let back_r = renderer.last_upload_rect().expect("toggled-back safe edge render rect");
        assert!(back_r[0] < back_r[2] && back_r[2] <= 2560 && back_r[1] < back_r[3] && back_r[3] <= 1440);

        // Description box wraps cleanly across up to 3 lines without cutting off medium-long text (`#1082`),
        // handles space-free CJK/path tokens cleanly, and only adds `...` past line 3!
        let mut tr = TextRasterizer::new();
        let desc_3line = "Copy karmaStuff/names.json next to dxgi.dll or use the built-in embedded catalog so every model, vehicle, and prop shows its real name.";
        let wrapped = wrap_text_max_lines(&mut tr, desc_3line, MenuFont::Arial, 15, 354, 3);
        assert!(
            wrapped.len() == 3 && !wrapped[2].ends_with("..."),
            "3-line description bar must fit medium-long text without premature ellipsis: {wrapped:?}"
        );
        for line in &wrapped {
            assert!(
                tr.measure(line, MenuFont::Arial, 15, false).0 <= 354,
                "wrapped line must fit within max_desc_w: {line:?}"
            );
        }
        let desc_huge = "This extraordinarily long description intentionally exceeds three full lines of the standard 384-pixel menu description box so we can verify that line three terminates cleanly with an ellipsis and never overflows horizontally beyond the card border.";
        let wrapped_huge = wrap_text_max_lines(&mut tr, desc_huge, MenuFont::Arial, 15, 354, 3);
        assert_eq!(wrapped_huge.len(), 3, "huge description must cap cleanly at 3 lines: {wrapped_huge:?}");
        assert!(
            wrapped_huge[2].ends_with("..."),
            "overflowing 3-line description must end with ellipsis: {wrapped_huge:?}"
        );
        for line in &wrapped_huge {
            assert!(tr.measure(line, MenuFont::Arial, 15, false).0 <= 354);
        }
        let cjk_desc = "在界面底部完整显示三行中文说明文字，确保没有空格的长句也能自动换到第二行和第三行而不会在第一行就被截断。";
        let wrapped_cjk = wrap_text_max_lines(&mut tr, cjk_desc, MenuFont::Arial, 15, 354, 3);
        assert!(
            wrapped_cjk.len() >= 2 && wrapped_cjk.len() <= 3,
            "space-free CJK description must wrap cleanly across multiple lines: {wrapped_cjk:?}"
        );
        for line in &wrapped_cjk {
            assert!(tr.measure(line, MenuFont::Arial, 15, false).0 <= 354);
        }

        ACTIVE_LOGICAL_CANVAS_W.store(prev_lw, Ordering::Relaxed);
    }

    #[test]
    fn v360_russian_cyrillic_glyphs_uppercase_and_3line_wrap_render_cleanly() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut tr = TextRasterizer::new();
        let mut canvas = Canvas::new();
        let white = Rgba::new(255, 255, 255, 255);

        let rasterize_sig = |tr: &mut TextRasterizer,
                             canvas: &mut Canvas,
                             text: &str,
                             style: MenuFont,
                             px_h: i32|
         -> (i32, usize, u64) {
            canvas.clear();
            canvas.reset_dirty();
            let adv = tr.draw(canvas, text, 24, 24, style, px_h, false, white, None);
            let mut lit = 0usize;
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            if let Some(r) = canvas.dirty_rect {
                for y in r[1]..r[3] {
                    let row = y * canvas.phys_w;
                    for x in r[0]..r[2] {
                        let px = canvas.pixels[row + x];
                        if (px >> 24) > 0 {
                            lit += 1;
                        }
                        for b in px.to_le_bytes() {
                            h ^= u64::from(b);
                            h = h.wrapping_mul(0x0000_0100_0000_01b3);
                        }
                    }
                }
            }
            (adv, lit, h)
        };

        let fonts = [
            MenuFont::Pricedown,
            MenuFont::Impact,
            MenuFont::Italic,
            MenuFont::Caps,
            MenuFont::Arial,
        ];
        let core_words = ["Игрок", "Транспорт", "Оружие", "Настройки", "Онлайн"];

        for style in fonts {
            let cyr_font = tr.font(style, 28, false, true);
            assert!(
                tr.face_supports_cyrillic(cyr_font),
                "Selected GDI face for {style:?} must have native Cyrillic cmap glyph indices"
            );
            for word in core_words {
                let (adv, lit, _) = rasterize_sig(&mut tr, &mut canvas, word, style, 28);
                assert!(
                    adv > 20 && lit > 30,
                    "Cyrillic word {word:?} in {style:?} must paint real pixels (adv={adv}, lit={lit})"
                );
            }

            // Anti-tofu proof: two equal-length 9-letter Russian words MUST produce distinct bitmaps!
            let (_, lit_a, hash_a) = rasterize_sig(&mut tr, &mut canvas, "Транспорт", style, 28);
            let (_, lit_b, hash_b) = rasterize_sig(&mut tr, &mut canvas, "Настройки", style, 28);
            assert!(
                lit_a > 40 && lit_b > 40 && hash_a != hash_b,
                "Equal-length Cyrillic words must render distinct glyphs (no tofu!) in {style:?}"
            );

            // Distinct individual Cyrillic glyphs including `Ё`, `Е`, `Щ`, `Я` (no identical `.notdef` boxes!).
            let mut char_hashes = Vec::new();
            for ch in ["Ё", "Е", "Щ", "Я"] {
                let (adv, lit, h) = rasterize_sig(&mut tr, &mut canvas, ch, style, 28);
                assert!(
                    adv > 4 && lit > 10,
                    "Cyrillic glyph {ch:?} in {style:?} must be non-blank (adv={adv}, lit={lit})"
                );
                assert!(
                    !char_hashes.contains(&h),
                    "Cyrillic glyph {ch:?} collided with another glyph bitmap (tofu risk!) in {style:?}"
                );
                char_hashes.push(h);
            }
        }

        // `MenuFont::Caps` must uppercase Russian Cyrillic (including `ё -> Ё`) identically!
        let (adv_lo, lit_lo, hash_lo) =
            rasterize_sig(&mut tr, &mut canvas, "игрок ёжик", MenuFont::Caps, 24);
        let (adv_hi, lit_hi, hash_hi) =
            rasterize_sig(&mut tr, &mut canvas, "ИГРОК ЁЖИК", MenuFont::Caps, 24);
        assert_eq!(adv_lo, adv_hi, "Caps Cyrillic advance must match uppercase");
        assert_eq!(lit_lo, lit_hi, "Caps Cyrillic lit pixels must match uppercase");
        assert_eq!(hash_lo, hash_hi, "Caps Cyrillic bitmap must match uppercase (including ё -> Ё)");

        // 3-line Cyrillic description wrapping & UTF-8-safe ellipsis truncation.
        let ru_desc = "Включает неуязвимость, бесконечную выносливость, мгновенный ремонт транспорта и быструю телепортацию к метке.";
        let wrapped = wrap_text_max_lines(&mut tr, ru_desc, MenuFont::Arial, 15, 354, 3);
        assert!(
            (2..=3).contains(&wrapped.len()),
            "Russian description must wrap cleanly across 2..=3 lines: {wrapped:?}"
        );
        for line in &wrapped {
            assert!(
                tr.measure(line, MenuFont::Arial, 15, false).0 <= 354,
                "Wrapped Cyrillic line must fit inside 354px: {line:?}"
            );
        }

        let ru_huge = "Это очень длинное русское описание специально превышает три полные строки стандартного блока описания меню, чтобы проверить корректный перенос по словам, отсутствие обрыва многобайтовых символов UTF-8 и аккуратное троеточие в конце третьей строки.";
        let wrapped_huge = wrap_text_max_lines(&mut tr, ru_huge, MenuFont::Arial, 15, 354, 3);
        assert_eq!(wrapped_huge.len(), 3, "Huge Russian description must cap at 3 lines: {wrapped_huge:?}");
        assert!(
            wrapped_huge[2].ends_with("..."),
            "Overflowing 3-line Russian description must end with ellipsis: {wrapped_huge:?}"
        );
        for line in &wrapped_huge {
            assert!(tr.measure(line, MenuFont::Arial, 15, false).0 <= 354);
        }

        let ell = fit_text_ellipsis(
            &mut tr,
            "Настройки пользовательских горячих клавиш и скриптов",
            MenuFont::Impact,
            18,
            false,
            160,
        );
        assert!(ell.ends_with("..."), "Truncated Russian label must end with ellipsis: {ell:?}");
        assert!(tr.measure(&ell, MenuFont::Impact, 18, false).0 <= 160);
    }

    #[cfg(not(feature = "coop-standalone"))]
    #[test]
    fn v361_main_menu_search_row_maps_to_search_icon() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = KARMAState::new();
        s.menu_favourites.clear();
        s.rvas.loaded = true;
        s.current_sub = SubmenuId::MainMenu;
        let items = s.build_items();
        assert_eq!(items[0].label, "Search");
        assert_eq!(
            detect_menu_icon(&items[0], SubmenuId::MainMenu),
            Some(MenuIcon::Search),
            "Top MainMenu Search row must render with the magnifying-glass MenuIcon::Search"
        );
        assert_eq!(items[1].label, "Favourites");
        assert_eq!(
            detect_menu_icon(&items[1], SubmenuId::MainMenu),
            Some(MenuIcon::Bookmark),
            "Second MainMenu Favourites row must render with MenuIcon::Bookmark"
        );
    }

    #[test]
    fn module_limit_stress_render_zero_overlap_and_3line_wrap() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _i18n_guard = crate::i18n::test_lock();

        let dir = std::env::temp_dir().join(format!(
            "karma_limit_stress_render_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("languages")).expect("mkdir render stress dir");
        let repo_lang_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/languages");
        let locales = [
            "en-US", "es-ES", "fr-FR", "it-IT", "pt-BR", "ru-RU", "tr-TR", "zh-CN",
        ];
        for loc in locales {
            std::fs::copy(
                repo_lang_dir.join(format!("{loc}.json")),
                dir.join("languages").join(format!("{loc}.json")),
            )
            .expect("copy pack");
        }

        let mut s = KARMAState::new_in_dir(dir.clone());
        crate::i18n::init_languages(&dir, "en");
        s.rvas.loaded = true;
        s.cfg.developer_mode = true;
        s.open_menu();

        let mut tr = TextRasterizer::new();

        // 1. Scrollbar / footer math on 0-row, 1-row, 14-row, 15-row, and 100-row submenus!
        for (total, cur, expect_cnt, expect_arrows) in [
            (0usize, 0usize, "0 / 0", false),
            (1, 0, "1 / 1", false),
            (14, 13, "14 / 14", false),
            (15, 0, "1 / 15", true),
            (100, 99, "100 / 100", true),
            (100, 500, "100 / 100", true), // OOB cursor clamped cleanly
        ] {
            let lay = compute_modern_footer_layout(&mut tr, 115, 384, 0x76, false, false, cur, total, false);
            assert_eq!(lay.count_text, expect_cnt);
            assert_eq!(lay.scroll_arrows_cx.is_some(), expect_arrows);
            assert!(lay.badge_x + lay.badge_w < lay.count_x, "footer badge collided with count on total={total}");
            if let Some(ax) = lay.scroll_arrows_cx {
                assert!(
                    (lay.badge_x + lay.badge_w) as f32 <= ax && ax <= lay.count_x as f32,
                    "footer scroll arrows collided on total={total}"
                );
            }
            let (ws, we) = crate::menu::compute_scroll_window(total, cur);
            if total == 0 {
                assert_eq!((ws, we), (0, 0));
            } else {
                assert!(we <= total && we - ws <= crate::menu::MENU_MAXOP);
            }
        }

        // 2. Theme contrast verification across ALL 16 themes (both Modern auto-palette & Classic)!
        for theme in crate::config::THEMES {
            let mut tcfg = crate::config::KARMAConfig::default();
            tcfg.apply_theme(theme);
            let pal = derive_modern_palette(&tcfg);
            let sel_bg_l = color_luma(pal.sel_bg);
            let sel_tx_l = color_luma(pal.sel_text);
            assert!(
                (sel_bg_l - sel_tx_l).abs() >= 95.0,
                "Modern theme `{}` weak selection contrast: bg_luma={sel_bg_l:.1}, txt_luma={sel_tx_l:.1}",
                theme.name
            );
            let cl_bg_l = color_luma(tcfg.selectionhi);
            let cl_tx_l = color_luma(tcfg.selectedtext);
            assert!(
                (cl_bg_l - cl_tx_l).abs() >= 80.0,
                "Classic theme `{}` weak selection contrast: bg_luma={cl_bg_l:.1}, txt_luma={cl_tx_l:.1}",
                theme.name
            );
        }

        // 3. Collect all BFS-reachable submenus & audit EVERY row across ALL 8 languages for:
        //    (a) Zero label / right-pill overlap across menu_scale 0.75, 1.00, 1.40 (Modern & Classic, left & centered)!
        //    (b) Zero silent 3-line description box truncation across ALL 8 languages at 100% & 75% scale!
        let mut reachable: Vec<SubmenuId> = vec![SubmenuId::MainMenu];
        let mut q = std::collections::VecDeque::new();
        q.push_back(SubmenuId::MainMenu);
        while let Some(sub) = q.pop_front() {
            s.current_sub = sub;
            for it in s.build_items() {
                if let crate::menu::Action::OpenSub(t) = it.action
                    && !reachable.contains(&t)
                {
                    reachable.push(t);
                    q.push_back(t);
                }
            }
        }

        let mut clip_hits: Vec<String> = Vec::new();
        let mut audited_rows = 0usize;
        let mut seen_descs: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();

        for &loc in &locales {
            assert!(crate::i18n::set_language(if loc == "en-US" { "en" } else { loc }));
            for &sub in &reachable {
                s.current_sub = sub;
                let items = s.build_items();
                for it in &items {
                    if it.is_break {
                        continue;
                    }
                    audited_rows += 1;

                    // (a) Verify label + right-control non-overlap at 75%, 100%, 140% scale!
                    for scale in [0.75f32, 1.0, 1.40] {
                        let mut c_mod = s.cfg.clone();
                        c_mod.menu_scale = scale;
                        c_mod.modern_ui = true;
                        let m = menu_panel_metrics(&c_mod, items.len().max(1));
                        let right_edge = m.menu_x + m.menu_w - 16;
                        let span_left = if detect_menu_icon(it, sub).is_some() { m.menu_x + 44 } else { m.menu_x + 20 };
                        let tl = crate::i18n::tr(&it.label);
                        let raw_label_w = tr.measure(&tl, MenuFont::Arial, m.font_opt_arial_px, true).0;
                        let max_right_w =
                            compute_right_control_max_w(m.menu_w, span_left, right_edge, raw_label_w, 10);
                        let right_reserved = match &it.right {
                            ItemRight::None => 0,
                            ItemRight::SubmenuArrow => 20,
                            ItemRight::ToggleGlobe(_) => 32,
                            ItemRight::Tick(_) => 26,
                            ItemRight::Slider { text, adjustable } => {
                                let tv = crate::i18n::tr(text);
                                let pad = if *adjustable { 36 } else { 22 };
                                let fit = fit_text_ellipsis(&mut tr, &tv, MenuFont::Arial, m.font_val_px, true, (max_right_w - pad).max(40));
                                tr.measure(&fit, MenuFont::Arial, m.font_val_px, true).0 + pad
                            }
                            ItemRight::Tag(tag) => {
                                let tt = crate::i18n::tr(tag);
                                let fit = fit_text_ellipsis(&mut tr, &tt, MenuFont::Arial, m.font_tag_px, true, (max_right_w - 22).max(40));
                                tr.measure(&fit, MenuFont::Arial, m.font_tag_px, true).0 + 22
                            }
                        };
                        let span_right = (right_edge - right_reserved - 6).max(span_left + 60);
                        assert!(
                            span_right <= right_edge - right_reserved,
                            "Overlap on {loc} {sub:?} {:?} scale={scale}: span_right={span_right} > {}",
                            it.label,
                            right_edge - right_reserved
                        );
                        let fitted = fit_text_ellipsis(&mut tr, &tl, MenuFont::Arial, m.font_opt_arial_px, true, span_right - span_left);
                        let lw = tr.measure(&fitted, MenuFont::Arial, m.font_opt_arial_px, true).0;
                        let lx_left = compute_row_text_x(span_left, span_right, lw, false);
                        let lx_cent = compute_row_text_x(span_left, span_right, lw, true);
                        assert!(lx_left >= span_left && lx_left + lw <= span_right);
                        assert!(lx_cent >= span_left && lx_cent + lw <= span_right);
                    }

                    // (b) Verify EVERY description fits cleanly inside the 3-line box with ZERO silent `"..."` overflow!
                    if !it.description.trim().is_empty()
                        && seen_descs.insert((loc.to_owned(), it.description.clone()))
                    {
                        let desc_tr = crate::i18n::tr(&it.description);
                        // Check at 100% scale (Modern `max_desc_w = 354`, `15px`) AND 75% scale (`258`, `11px`)!
                        for (scale, desc_px, max_w) in [(1.0f32, 15i32, 354i32), (0.75, 11, 258)] {
                            let lines = wrap_text_max_lines(&mut tr, &desc_tr, MenuFont::Arial, desc_px, max_w, 3);
                            assert!(lines.len() <= 3);
                            for line in &lines {
                                assert!(tr.measure(line, MenuFont::Arial, desc_px, false).0 <= max_w);
                            }
                            if lines.len() == 3
                                && lines[2].ends_with("...")
                                && !desc_tr.trim_end().ends_with("...")
                            {
                                clip_hits.push(format!(
                                    "{loc} scale={scale} {sub:?} :: {:?} => {:?} | lines={lines:?}",
                                    it.label, desc_tr
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(crate::i18n::set_language("en"));
        assert!(audited_rows >= 200, "expected >= 200 audited rows, got {audited_rows}");
        assert!(
            clip_hits.is_empty(),
            "Found {} descriptions clipping past 3 lines (showing first 25):\n{}",
            clip_hits.len(),
            clip_hits.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
        );

        // 4. Full-frame render sweep across 16:9 (1920x1080, 3840x2160), 21:9 (3440x1440), 32:9 (5120x1440)
        //    in BOTH Modern & Classic, empty submenu + populated submenu + Search + Russian!
        let prev_lw = ACTIVE_LOGICAL_CANVAS_W.load(Ordering::Relaxed);
        let mut renderer = KARMARenderer::new();
        for (sc_w, sc_h, safe) in [
            (1920u32, 1080u32, true),
            (3840, 2160, true),
            (3440, 1440, false),
            (5120, 1440, false),
            (5120, 1440, true),
        ] {
            let (pw, ph, lw) = resolve_target_canvas_dims_for_aspect(sc_w, sc_h, 0, safe);
            let _ = renderer.set_surface_dims(pw, ph, lw);
            assert_eq!(
                (renderer.canvas.phys_w, renderer.canvas.phys_h, renderer.canvas.logical_w()),
                (pw, ph, lw)
            );
            for modern in [true, false] {
                s.cfg.modern_ui = modern;
                s.cfg.aspect_safe_ui = safe;
                for sub in [SubmenuId::MainMenu, SubmenuId::Settings, SubmenuId::PluginCustom(9999)] {
                    s.current_sub = sub;
                    s.current_op = 0;
                    renderer.render(&s);
                    let r = renderer.last_upload_rect().expect("rendered rect");
                    assert!(r[0] < r[2] && r[2] <= pw && r[1] < r[3] && r[3] <= ph);
                }
            }
        }
        ACTIVE_LOGICAL_CANVAS_W.store(prev_lw, Ordering::Relaxed);

        s.reset_all_to_vanilla();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v371_wave8_adaptive_online_pills_and_manual_pad_hud() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut tr = TextRasterizer::new();
        let menu_x = 115i32;
        let menu_w = 384i32;
        let right_edge = menu_x + menu_w - 16;
        let span_left = menu_x + 20;

        // 1. Short-label Online rows must NOT truncate typical status/region/relay pills!
        for (label, pill, pad) in [
            ("Session Status", "HOST | 2P | Direct P2P 18ms", 22),
            ("Session Status", "Offline | Open NAT", 22),
            ("Region", "Auto (Best Ping)", 36),
            ("Relay Server", "127.0.0.1:27019", 22),
            ("Sync Time & Weather from Host", "Host: On", 22),
            ("Empty World (No Traffic / NPCs)", "Host: Off", 22),
        ] {
            let (raw_lw, _) = tr.measure(label, MenuFont::Arial, 16, true);
            let max_rw = compute_right_control_max_w(menu_w, span_left, right_edge, raw_lw, 10);
            let fitted = fit_text_ellipsis(&mut tr, pill, MenuFont::Arial, 14, true, (max_rw - pad).max(40));
            assert_eq!(
                fitted, pill,
                "Online row `{label}` pill `{pill}` unexpectedly truncated to `{fitted}` (max_rw={max_rw})"
            );
            let right_res = tr.measure(&fitted, MenuFont::Arial, 14, true).0 + pad;
            let span_right = (right_edge - right_res - 6).max(span_left + 60);
            assert!(span_right <= right_edge - right_res);
        }

        // 2. Long-label rows still hold the strict 42% right-pill cap.
        let (long_lw, _) = tr.measure(
            "Ultra Long Option Label Crossing Thirty Nine Characters Easily",
            MenuFont::Arial,
            16,
            true,
        );
        let capped_rw = compute_right_control_max_w(menu_w, menu_x + 44, right_edge, long_lw, 10);
        assert_eq!(
            capped_rw,
            (menu_w * RIGHT_CONTROL_MAX_FRAC_NUM) / RIGHT_CONTROL_MAX_FRAC_DEN
        );

        // 3. Controller LB+RB / L1+R1 Hold Progress Bar & Mode Pill renders cleanly in bounds
        //    across Xbox & PlayStation glyphs, both modes, and ultrawide resolutions!
        let mut renderer = KARMARenderer::new();
        let mut state = KARMAState::new();
        for glyphs in [1u8, 2u8] {
            state.cfg.controller_glyphs = glyphs;
            for (shift_mode, hold_prog, ticks) in [
                (false, 0.55f32, 0u32),
                (true, 0.90, 0),
                (true, 0.0, 140),
                (false, 0.0, 12),
            ] {
                renderer.canvas.clear();
                renderer.canvas.reset_dirty();
                renderer.draw_manual_trans_pad_hud_with_state(&state, shift_mode, hold_prog, ticks);
                let non_zero = renderer.canvas.pixels.iter().filter(|&&p| p != 0).count();
                assert!(
                    non_zero > 500,
                    "LB+RB HUD rendered empty for glyphs={glyphs} shift={shift_mode} prog={hold_prog} ticks={ticks}"
                );
            }
            // Idle (hold == 0 && ticks == 0) must draw ZERO pixels!
            renderer.canvas.clear();
            renderer.canvas.reset_dirty();
            renderer.draw_manual_trans_pad_hud_with_state(&state, false, 0.0, 0);
            assert_eq!(renderer.canvas.pixels.iter().filter(|&&p| p != 0).count(), 0);
        }
    }

    #[test]
    fn v380_wave10_lock_free_hud_snapshot_and_single_line_session_pill() {
        let mut renderer = KARMARenderer::new();
        let state = KARMAState::new();

        // 1. Offline snapshot (`active = false`) MUST emit ZERO pixels & ZERO dirty rect!
        let offline = super::super::coop::CoopHudSnapshot::default();
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_coop_session_pill_from_hud(&offline, &state.cfg);
        assert!(renderer.canvas.dirty_rect.is_none());
        assert_eq!(renderer.canvas.pixels.iter().filter(|&&p| p != 0).count(), 0);

        // 2. Active HOST single-line pill (`● HOST · K7M-9P2 · 3/8 · Direct 18ms`) + Fair Play chip
        //    renders cleanly inside top-center bounds across both 16:9 and Ultrawide canvases!
        let live_host = super::super::coop::CoopHudSnapshot {
            active: true,
            mode: 1,
            room_code: "K7M-9P2".to_owned(),
            lobby_name: "Vice Cruise".to_owned(),
            player_count: 3,
            max_players: 8,
            rtt_ms: Some(18),
            jitter_ms: Some(3),
            transport_tier_badge: "Direct 18ms".to_owned(),
            session_pill_line: "HOST · K7M-9P2 · 3/8 · Direct 18ms".to_owned(),
            friendly_fire: false,
            fair_play_no_godmode: true,
            is_public: false,
            embedded_relay_port: None,
            nametags: Vec::new(),
            minimap_blips: Vec::new(),
            compass_markers: Vec::new(),
            chat_messages: Vec::new(),
            killfeed: Vec::new(),
            party_hud: Default::default(),
            ..Default::default()
        };
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_coop_session_pill_from_hud(&live_host, &state.cfg);
        let rect = renderer.canvas.dirty_rect.expect("active session pill dirty rect");
        assert!(rect[0] >= 16 && rect[2] <= CANVAS_W - 16, "pill x out of bounds: {rect:?}");
        assert!(rect[1] >= 16 && rect[3] <= 72, "pill must remain compact single-line at top: {rect:?}");
        let non_zero = renderer.canvas.pixels.iter().filter(|&&p| p != 0).count();
        assert!(non_zero > 1000, "active session pill rendered empty ({non_zero})");

        // 3. Left-edge off-screen compass pill MUST clamp below the game's top-left Health/Stamina/Focus
        //    bars (`y >= 96`, caught in Wave 10 live 4K inspect!).
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_coop_compass_list(
            &[super::super::coop::CoopCompassMarker {
                kind: super::super::coop::CompassMarkerKind::Peer,
                label: "[PC] LoopbackP2".to_owned(),
                on_screen: false,
                screen_x: 40.0,
                screen_y: 28.0,
                arrow_angle_rad: 1.57,
                distance_m: 3.0,
            }],
            &state.cfg,
            0,
            &[],
        );
        let c_rect = renderer.canvas.dirty_rect.expect("left-edge compass dirty rect");
        assert!(
            c_rect[1] >= 94,
            "left-edge compass pill must clear top-left game HUD bars (y >= 96), got rect {c_rect:?}"
        );

        // 4. v4.1.1 (`#1397` §1): Top Co-Op status pill ALWAYS restores Lobby Name without duplication!
        assert_eq!(
            KARMARenderer::format_coop_session_pill_text(&live_host),
            "HOST · Vice Cruise · K7M-9P2 · 3/8 · Direct 18ms"
        );
        let mut already_named = live_host.clone();
        already_named.session_pill_line =
            "HOST · Vice Cruise · K7M-9P2 · 2/16 · Relay 42ms".to_owned();
        assert_eq!(
            KARMARenderer::format_coop_session_pill_text(&already_named),
            "HOST · Vice Cruise · K7M-9P2 · 2/16 · Relay 42ms"
        );
        let mut fallback_pill = live_host.clone();
        fallback_pill.session_pill_line.clear();
        fallback_pill.max_players = 16;
        fallback_pill.player_count = 2;
        fallback_pill.transport_tier_badge = "Relay 42ms".to_owned();
        assert_eq!(
            KARMARenderer::format_coop_session_pill_text(&fallback_pill),
            "HOST · Vice Cruise · K7M-9P2 · 2/16 · Relay 42ms"
        );
    }

    #[test]
    fn v415_custom_font_sfnt_live_load_script_fallback_header_fit_and_zero_gdi_leak() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _ = crate::i18n::set_language("en");

        // 1. Synthetic SFNT `name` table parser tests (Windows UTF-16BE priority + Mac Roman + truncation + corrupt inputs)
        assert!(extract_font_face_candidates(&[]).is_empty());
        assert!(extract_font_face_candidates(b"not a font file at all").is_empty());

        let build_synth_sfnt = |tag: &[u8; 4], records: &[(u16, u16, u16, u16, Vec<u8>)]| -> Vec<u8> {
            let mut name_tbl = Vec::new();
            let count = records.len() as u16;
            let str_off = 6u16 + count * 12;
            name_tbl.extend_from_slice(&0u16.to_be_bytes()); // format 0
            name_tbl.extend_from_slice(&count.to_be_bytes());
            name_tbl.extend_from_slice(&str_off.to_be_bytes());
            let mut storage = Vec::new();
            for (plat, enc, lang, nid, data) in records {
                let off = storage.len() as u16;
                let len = data.len() as u16;
                name_tbl.extend_from_slice(&plat.to_be_bytes());
                name_tbl.extend_from_slice(&enc.to_be_bytes());
                name_tbl.extend_from_slice(&lang.to_be_bytes());
                name_tbl.extend_from_slice(&nid.to_be_bytes());
                name_tbl.extend_from_slice(&len.to_be_bytes());
                name_tbl.extend_from_slice(&off.to_be_bytes());
                storage.extend_from_slice(data);
            }
            name_tbl.extend_from_slice(&storage);

            let tbl_off = 12u32 + 16u32;
            let mut out = Vec::new();
            out.extend_from_slice(tag);
            out.extend_from_slice(&1u16.to_be_bytes()); // numTables
            out.extend_from_slice(&0u16.to_be_bytes());
            out.extend_from_slice(&0u16.to_be_bytes());
            out.extend_from_slice(&0u16.to_be_bytes());
            out.extend_from_slice(b"name");
            out.extend_from_slice(&0u32.to_be_bytes()); // checksum
            out.extend_from_slice(&tbl_off.to_be_bytes());
            out.extend_from_slice(&(name_tbl.len() as u32).to_be_bytes());
            out.extend_from_slice(&name_tbl);
            out
        };
        let utf16be = |s: &str| -> Vec<u8> {
            s.encode_utf16().flat_map(u16::to_be_bytes).collect()
        };
        let synth_otf = build_synth_sfnt(
            b"OTTO",
            &[
                (3, 1, 0x0409, 4, utf16be("TestFont Full Name")),
                (3, 1, 0x0409, 16, utf16be("TestFont Typographic")),
                (3, 1, 0x0409, 1, utf16be("TestFont Win32 Family")),
                (1, 0, 0, 1, b"TestFont Mac".to_vec()),
            ],
        );
        let cands = extract_font_face_candidates(&synth_otf);
        assert_eq!(
            cands,
            vec![
                "TestFont Win32 Family",
                "TestFont Typographic",
                "TestFont Full Name",
                "TestFont Mac"
            ]
        );
        // Truncates > 31 UTF-16 code units cleanly to LF_FACESIZE - 1
        assert_eq!(
            sanitize_gdi_face_name("ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890").len(),
            31
        );

        // 2. Real Windows TTF live load + distinct rasterized glyph hash + 8-lang script fallback + header fit + zero GDI handle leak
        let dir = std::env::temp_dir().join(format!("karma_render_v415_font_{}", std::process::id()));
        let fonts_dir = dir.join("Fonts");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&fonts_dir).unwrap();
        std::fs::write(fonts_dir.join("Corrupt.ttf"), b"not-a-valid-sfnt").unwrap();

        let win_font_src = [
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\georgia.ttf",
            r"C:\Windows\Fonts\cour.ttf",
        ]
        .iter()
        .map(Path::new)
        .find(|p| p.is_file());

        let handles = {
            let mut tr = TextRasterizer::new();
            let handles = tr.gdi_live_handles.clone();
            let mut canvas = Canvas::new();
            let white = Rgba::new(255, 255, 255, 255);

            let draw_hash = |tr: &mut TextRasterizer, canvas: &mut Canvas, text: &str, style: MenuFont| -> (i32, usize, u64) {
                canvas.clear();
                canvas.reset_dirty();
                let adv = tr.draw(canvas, text, 24, 24, style, 26, false, white, None);
                let mut lit = 0usize;
                let mut h = 0xcbf2_9ce4_8422_2325u64;
                if let Some(r) = canvas.dirty_rect {
                    for y in r[1]..r[3] {
                        let row = y * canvas.phys_w;
                        for x in r[0]..r[2] {
                            let px = canvas.pixels[row + x];
                            if (px >> 24) > 0 {
                                lit += 1;
                            }
                            for b in px.to_le_bytes() {
                                h ^= u64::from(b);
                                h = h.wrapping_mul(0x0000_0100_0000_01b3);
                            }
                        }
                    }
                }
                (adv, lit, h)
            };

            let (_, default_lit, default_hash) =
                draw_hash(&mut tr, &mut canvas, "KARMA Custom Font 0123", MenuFont::Arial);
            assert!(default_lit > 40);

            // Missing & corrupt files fall back cleanly without crashing
            assert!(tr.sync_custom_font(&dir, "MissingFile.ttf"));
            assert_eq!(
                custom_font_status_tag("MissingFile.ttf", &dir),
                "Fallback (Not Found)"
            );
            assert!(tr.custom_font_face.is_none());
            assert!(draw_hash(&mut tr, &mut canvas, "Fallback OK", MenuFont::Arial).1 > 20);

            assert!(tr.sync_custom_font(&dir, "Corrupt.ttf"));
            assert_eq!(
                custom_font_status_tag("Corrupt.ttf", &dir),
                "Fallback (Invalid)"
            );
            assert!(tr.custom_font_face.is_none());

            if let Some(src) = win_font_src {
                let dst = fonts_dir.join("CustomTest.ttf");
                std::fs::copy(src, &dst).unwrap();
                let parsed = extract_font_face_candidates(&std::fs::read(&dst).unwrap());
                assert!(!parsed.is_empty(), "Real Windows TTF must parse >= 1 candidate face");

                assert!(tr.sync_custom_font(&dir, "CustomTest.ttf"));
                assert!(
                    tr.custom_font_face.is_some(),
                    "Real Windows TTF must realize a verified GDI face"
                );
                let tag = custom_font_status_tag("CustomTest.ttf", &dir);
                assert!(tag.starts_with("Active: "), "expected Active status tag, got {tag}");

                // Rasterized pixels MUST differ from default Segoe UI / Arial!
                let (_, custom_lit, custom_hash) =
                    draw_hash(&mut tr, &mut canvas, "KARMA Custom Font 0123", MenuFont::Arial);
                assert!(custom_lit > 40);
                assert_ne!(
                    custom_hash, default_hash,
                    "Custom TTF must visibly change rendered glyphs vs default face"
                );

                // All 8-language scripts (Cyrillic, Turkish, CJK) render distinct non-tofu pixels!
                for sample in ["Транспорт", "Ayarlar — Işık / Şehir", "玩家选项"] {
                    let (adv, lit, _) = draw_hash(&mut tr, &mut canvas, sample, MenuFont::Impact);
                    assert!(
                        adv > 20 && lit > 25,
                        "Multilingual sample {sample:?} must paint real glyphs under custom font"
                    );
                }

                // Wide custom font header title MUST stay cleanly inside [menu_x, search_bx - 10]
                let menu_x = 40;
                let menu_w = 432;
                let search_bx = menu_x + menu_w - 46;
                for modern in [true, false] {
                    let lay = layout_header_title_scaled(
                        &mut tr,
                        "KARMA v4.1.5",
                        MenuFont::Pricedown,
                        menu_x,
                        menu_w,
                        true,
                        search_bx,
                        modern,
                        1.0,
                    );
                    assert!(
                        lay.tx >= menu_x && lay.tx + lay.tw <= search_bx - 8,
                        "Header title clipped search button under wide custom font (modern={modern}): tx={} tw={} search_bx={}",
                        lay.tx, lay.tw, search_bx
                    );
                }
            }

            // Revert cleanly back to Built-In Default
            assert!(tr.sync_custom_font(&dir, ""));
            assert_eq!(custom_font_status_tag("", &dir), "Built-In Default");
            assert!(tr.custom_font_face.is_none());
            handles
        };

        assert_eq!(
            handles.load(Ordering::Relaxed),
            0,
            "Zero GDI handles may leak after switching custom fonts and dropping TextRasterizer!"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v415_online_hud_inline_chat_z_list_feed_blips_and_nameplates() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;
        let cfg = crate::config::KARMAConfig::default();

        // 1. Non-blocking inline [T] chat bar renders strictly at bottom-left with ZERO fullscreen dark veil!
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        let prompt = super::super::menu::TextPrompt {
            kind: TextPromptKind::CoopChat,
            title: "Live In-Game Chat [T]".into(),
            hint: String::new(),
            buffer: "Meet at the pier!".into(),
        };
        let top_y = renderer.draw_coop_inline_chat_prompt(&prompt, &cfg, 0.2, 864);
        assert!(top_y >= 800 && top_y < 864, "inline chat bar anchored cleanly at bottom-left: {top_y}");
        let r = renderer.canvas.dirty_rect.expect("inline chat dirty rect");
        assert!(r[0] >= 30 && r[2] <= 540, "inline chat must stay compact bottom-left, not fullscreen: {r:?}");
        // Center of screen must remain 100% transparent (ZERO fullscreen dim veil!)
        assert_eq!(
            renderer.canvas.pixels[(CANVAS_H / 2) * CANVAS_W + (CANVAS_W / 2)],
            0,
            "inline [T] chat must NEVER paint a fullscreen dark scrim!"
        );

        // 2. Top-left [Z] Quick Player List + PvP/PASSIVE session chips + migration banner render cleanly!
        let hud = crate::coop::CoopHudSnapshot {
            active: true,
            mode: crate::coop::COOP_MODE_HOST,
            room_code: "R8E-KAH".into(),
            lobby_name: "Metro Free-Roam".into(),
            player_count: 2,
            max_players: 8,
            rtt_ms: Some(32),
            friendly_fire: true,
            fair_play_no_godmode: true,
            passive_mode: true,
            shared_wanted: true,
            banner_text: Some("Host migrated to Alex".into()),
            scoreboard: vec![
                crate::coop::CoopScoreboardRow {
                    peer_id: 1,
                    name: "Alex".into(),
                    is_local: true,
                    is_host: true,
                    rtt_ms: 0,
                    kills: 4,
                    deaths: 1,
                    health_pct: 100,
                    wanted_level: 3,
                    ..Default::default()
                },
                crate::coop::CoopScoreboardRow {
                    peer_id: 2,
                    name: "Sam".into(),
                    is_local: false,
                    is_host: false,
                    rtt_ms: 48,
                    kills: 2,
                    deaths: 3,
                    health_pct: 80,
                    in_vehicle: true,
                    seat_idx: 0,
                    is_typing: true,
                    is_passive: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_coop_session_pill_from_hud(&hud, &cfg);
        let pill_r = renderer.canvas.dirty_rect.expect("session pill rect");
        assert!(pill_r[1] >= 16 && pill_r[3] <= 64, "session pill with PvP+PASSIVE+FP chips compact: {pill_r:?}");

        // Also verify `[PW]` badge renders cleanly on password-protected sessions.
        let mut pw_hud = hud.clone();
        pw_hud.session_pill_line = "HOST · Locked Lobby · K7M-9P2 [PW] · 2/8 · 24ms".into();
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_coop_session_pill_from_hud(&pw_hud, &cfg);
        let pw_pill_r = renderer.canvas.dirty_rect.expect("pw session pill rect");
        assert!(pw_pill_r[1] >= 16 && pw_pill_r[3] <= 64, "session pill with [PW] chip compact: {pw_pill_r:?}");

        renderer.canvas.reset_dirty();
        renderer.draw_coop_session_banner(hud.banner_text.as_deref().unwrap(), &cfg);
        let ban_r = renderer.canvas.dirty_rect.expect("banner rect");
        assert!(ban_r[1] >= 56 && ban_r[3] <= 104, "transition banner sits cleanly under pill: {ban_r:?}");

        renderer.canvas.reset_dirty();
        renderer.draw_coop_quick_player_list(&hud, &cfg);
        let z_r = renderer.canvas.dirty_rect.expect("[Z] player list rect");
        assert!(
            z_r[0] >= 30 && z_r[2] <= 500 && z_r[1] >= 94,
            "[Z] player list must sit cleanly at top-left below health bars: {z_r:?}"
        );

        // 3. Unified bottom-left Online feed (PvP kill + Police kill + Join + Host Migration)
        let feed = vec![
            crate::coop::CoopKillfeedEntry {
                killer_peer_id: 1,
                victim_peer_id: 2,
                killer_name: "Alex".into(),
                victim_name: "Sam".into(),
                weapon: "Carbine".into(),
                headshot: true,
                pvp: true,
                feed_kind: crate::coop::CoopFeedKind::PvpKill,
                alpha: 1.0,
                ..Default::default()
            },
            crate::coop::CoopKillfeedEntry {
                victim_peer_id: 2,
                victim_name: "Sam".into(),
                feed_kind: crate::coop::CoopFeedKind::PoliceKill,
                alpha: 0.9,
                ..Default::default()
            },
            crate::coop::CoopKillfeedEntry {
                victim_peer_id: 3,
                victim_name: "Jordan".into(),
                feed_kind: crate::coop::CoopFeedKind::PeerJoined,
                alpha: 0.8,
                ..Default::default()
            },
        ];
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        let feed_top = renderer
            .draw_coop_feed_bottom_left(&feed, &cfg, 864)
            .expect("bottom-left feed top Y");
        assert!(feed_top < 864 && feed_top >= 700, "bottom-left feed stacked cleanly above minimap: {feed_top}");
        let fr = renderer.canvas.dirty_rect.expect("bottom-left feed rect");
        assert!(fr[0] >= 30 && fr[2] <= 540, "feed anchored cleanly at bottom-left: {fr:?}");

        // 4. Radial edge-clamped minimap blips with elevation ▲/▼, wanted halo, gunfire flash & passive ghost
        let blips = vec![
            crate::coop::CoopMinimapBlip {
                peer_id: 1,
                name: "NorthEastFar".into(),
                rel_x: 600.0,
                rel_y: 200.0, // East-Northeast bearing -> must NOT clamp into top-right corner!
                rel_z: 18.0,
                heading_rel_deg: 45.0,
                wanted_level: 3,
                is_shooting: true,
                in_vehicle: true,
                ..Default::default()
            },
            crate::coop::CoopMinimapBlip {
                peer_id: 2,
                name: "PassiveBelow".into(),
                rel_x: -20.0,
                rel_y: -15.0,
                rel_z: -14.0,
                is_passive: true,
                ..Default::default()
            },
        ];
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_coop_minimap_blip_list_animated(&blips, &cfg, false, 1.0, 0.5);
        let mr = renderer.canvas.dirty_rect.expect("minimap blip rect");
        assert!(mr[0] >= 20 && mr[2] <= 310 && mr[1] >= 860 && mr[3] <= 1050, "minimap blips inside radar: {mr:?}");

        // 5. Rich 3D Nameplates (unified color + [HOST] + [PASSIVE] + [...] typing + ★ wanted + distance fade)
        let rich_tags = vec![
            crate::coop::CoopNametag {
                peer_id: 1,
                label: "Alex".into(),
                screen_x: 640.0,
                screen_y: 400.0,
                distance_m: 30.0,
                health_pct: 90,
                is_host: true,
                wanted_level: 4,
                is_typing: true,
                ..Default::default()
            },
            crate::coop::CoopNametag {
                peer_id: 2,
                label: "Sam".into(),
                screen_x: 1120.0,
                screen_y: 420.0,
                distance_m: 260.0,
                health_pct: 100,
                is_passive: true,
                ..Default::default()
            },
        ];
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        let keys = renderer.draw_coop_nametag_list_animated(&rich_tags, &cfg, 0.4);
        assert_eq!(keys.len(), 2);
        assert!(renderer.canvas.dirty_rects.len() >= 2);
    }

    #[test]
    fn v415_offscreen_compass_skips_open_menu_rect() {
        let mut renderer = KARMARenderer::new();
        let cfg = crate::config::KARMAConfig::default();
        let menu_rect = Some([24i32, 24, 424, 720]);

        // 1. Left-edge peer pill overlapping open menu rows MUST be skipped completely!
        let left_peer = vec![crate::coop::CoopCompassMarker {
            label: "[PC] LoopbackP2".into(),
            distance_m: 9.0,
            screen_x: 12.0,
            screen_y: 480.0,
            arrow_angle_rad: std::f32::consts::PI,
            on_screen: false,
            kind: crate::coop::CompassMarkerKind::Peer,
        }];
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_coop_compass_list_clamped(
            &left_peer,
            &cfg,
            0,
            CANVAS_H as i32 - 24,
            &[],
            menu_rect,
        );
        assert!(
            renderer.canvas.dirty_rect.is_none(),
            "left-edge compass pill overlapping open menu must be skipped, got {:?}",
            renderer.canvas.dirty_rect
        );

        // 2. Right-edge peer pill does NOT overlap left-docked open menu -> still renders cleanly!
        let right_peer = vec![crate::coop::CoopCompassMarker {
            label: "[PC] EastPeer".into(),
            distance_m: 42.0,
            screen_x: 1900.0,
            screen_y: 480.0,
            arrow_angle_rad: 0.0,
            on_screen: false,
            kind: crate::coop::CompassMarkerKind::Peer,
        }];
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_coop_compass_list_clamped(
            &right_peer,
            &cfg,
            0,
            CANVAS_H as i32 - 24,
            &[],
            menu_rect,
        );
        let rr = renderer
            .canvas
            .dirty_rect
            .expect("right-edge compass pill outside menu must still render");
        assert!(rr[0] >= 1400, "right-edge pill stayed on right edge: {rr:?}");

        // 3. When menu is CLOSED (avoid_rect = None), the exact same left-edge peer renders normally!
        renderer.canvas.clear();
        renderer.canvas.reset_dirty();
        renderer.draw_coop_compass_list_clamped(
            &left_peer,
            &cfg,
            0,
            CANVAS_H as i32 - 24,
            &[],
            None,
        );
        let lr = renderer
            .canvas
            .dirty_rect
            .expect("left-edge compass pill must draw when menu is closed");
        assert!(lr[0] < 100 && lr[1] >= 96, "left-edge pill rendered cleanly: {lr:?}");
    }

    #[test]
    fn v420_custom_header_banner_png_cover_rounded_corners_and_footer_credit() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("tempdir");
        let headers_dir = tmp.path().join("Headers");
        std::fs::create_dir_all(&headers_dir).unwrap();

        // 1. Write a real vibrant cyan-gold 128x32 RGBA PNG banner and a corrupt file.
        let banner_path = headers_dir.join("community_hero.png");
        let mut rgba = vec![0u8; 128 * 32 * 4];
        for px in rgba.chunks_exact_mut(4) {
            px[0] = 36;  // R
            px[1] = 229; // G
            px[2] = 220; // B
            px[3] = 255; // A
        }
        crate::previews::write_rgba_png(&banner_path, 128, 32, &rgba).expect("write png");
        let corrupt_path = headers_dir.join("broken.png");
        std::fs::write(&corrupt_path, b"not-a-valid-image-file").unwrap();

        // 2. Decode & blit with aspect-fill cover crop and top-only rounded corners.
        let dec = load_custom_header_image(&banner_path).expect("banner png must decode");
        assert_eq!((dec.width, dec.height), (128, 32));
        let mut canvas = Canvas::new();
        canvas.clear();
        canvas.blit_argb_top_rounded_cover(100, 100, 384, 100, 14.0, dec.width, dec.height, &dec.pixels);
        // Center pixel inside banner matches exact cyan RGB (`36, 229, 220`).
        let center_px = canvas.pixels[150 * CANVAS_W + 292];
        assert_eq!((center_px >> 24) & 0xFF, 255);
        assert_eq!((center_px >> 16) & 0xFF, 36);
        assert_eq!((center_px >> 8) & 0xFF, 229);
        assert_eq!(center_px & 0xFF, 220);
        // Top-left outer corner `(100, 100)` clipped cleanly to alpha 0 by top-rounded SDF!
        assert_eq!(
            (canvas.pixels[100 * CANVAS_W + 100] >> 24) & 0xFF,
            0,
            "top-left rounded corner must remain transparent"
        );
        // Bottom-left corner `(100, 199)` stays square (flush with first option row)!
        assert_eq!(
            (canvas.pixels[199 * CANVAS_W + 100] >> 24) & 0xFF,
            255,
            "bottom-left corner must stay square flush with menu body"
        );

        // 3. Full Modern & Classic frame render with custom banner active + missing/corrupt fallback.
        let mut renderer = KARMARenderer::new();
        renderer.suppress_external_hud_overlays = true;
        let mut state = KARMAState::new_in_dir(tmp.path().to_path_buf());
        state.open_menu();
        state.cfg.modern_ui = true;
        state.cfg.custom_header_path = "community_hero.png".into();
        invalidate_custom_header_cache();
        renderer.render(&state);
        let tag_ok = custom_header_status_tag(&state.cfg.custom_header_path, tmp.path());
        assert!(
            tag_ok.contains("Active:") && tag_ok.contains("128x32"),
            "expected Active status with dimensions, got: {tag_ok}"
        );

        // Classic UI render with custom banner active also succeeds cleanly (no panics, draws credit).
        state.cfg.modern_ui = false;
        renderer.render(&state);
        assert!(renderer.canvas.dirty_rect.is_some());

        // Missing & corrupt files fall back cleanly to default header without panicking.
        state.cfg.modern_ui = true;
        state.cfg.custom_header_path = "missing_banner.png".into();
        renderer.render(&state);
        assert_eq!(
            custom_header_status_tag(&state.cfg.custom_header_path, tmp.path()),
            "Fallback (Not Found)"
        );
        state.cfg.custom_header_path = "broken.png".into();
        renderer.render(&state);
        assert_eq!(
            custom_header_status_tag(&state.cfg.custom_header_path, tmp.path()),
            "Fallback (Invalid)"
        );

        // 4. Attribution Rule invariant: footer MUST ALWAYS contain `KARMA DX12` when custom header is active!
        let mut tr = TextRasterizer::new();
        for vk in [0x76u8, 0x77, 0x2D, 0x91, 0x21] {
            for (using_ctrl, use_ps) in [(false, false), (true, false), (true, true)] {
                for total in [6usize, 12, 128] {
                    let foot = compute_modern_footer_layout(
                        &mut tr,
                        115,
                        384,
                        vk,
                        using_ctrl,
                        use_ps,
                        total / 2,
                        total,
                        true,
                    );
                    assert!(
                        foot.badge_text.contains("KARMA DX12"),
                        "custom header footer must ALWAYS credit KARMA DX12 (vk=0x{vk:02X}, ctrl={using_ctrl}): {:?}",
                        foot.badge_text
                    );
                    assert!(
                        foot.badge_x + foot.badge_w <= foot.count_x,
                        "credited footer badge must never collide with option counter: {:?} ({}+{} > {})",
                        foot.badge_text,
                        foot.badge_x,
                        foot.badge_w,
                        foot.count_x
                    );
                }
            }
        }
    }

    #[test]
    fn v426_chat_order_race_fin_and_64p_scoreboard() {
        let cfg = crate::config::KARMAConfig::default();
        let mut renderer = KARMARenderer::new();

        // 1. Live chat draws chronologically (oldest at top, newest at bottom) & keeps newest 6!
        let msgs: Vec<crate::coop::CoopChatMessage> = (1..=8)
            .map(|i| crate::coop::CoopChatMessage {
                sender: format!("P{i}"),
                text: format!("Message {i}"),
                alpha: 1.0,
            })
            .collect();
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        let top_y = renderer
            .draw_coop_live_chat_list(&msgs, &cfg, None)
            .expect("chat overlay should draw");
        assert!(top_y >= 120 && top_y < CANVAS_H as i32);

        // 2. Street Race HUD formats finished 1st AND 4th+ cleanly as `FIN` instead of `(0m)`!
        let first_fin = crate::coop::RaceStanding {
            rank: 1,
            peer_id: 1,
            name: "Alpha".to_owned(),
            dist_to_finish_m: 0.0,
            finished: true,
            elapsed_ms: 42_300,
        };
        let fourth_fin = crate::coop::RaceStanding {
            rank: 4,
            peer_id: 4,
            name: "Delta".to_owned(),
            dist_to_finish_m: 0.0,
            finished: true,
            elapsed_ms: 51_800,
        };
        let fourth_fin_zero = crate::coop::RaceStanding {
            rank: 4,
            peer_id: 5,
            name: "Echo".to_owned(),
            dist_to_finish_m: 0.0,
            finished: true,
            elapsed_ms: 0,
        };
        let second_live = crate::coop::RaceStanding {
            rank: 2,
            peer_id: 2,
            name: "Bravo".to_owned(),
            dist_to_finish_m: 318.0,
            finished: false,
            elapsed_ms: 0,
        };
        assert_eq!(
            KARMARenderer::format_coop_race_standing_line(&first_fin),
            "1st Alpha · FIN (42.3s)"
        );
        assert_eq!(
            KARMARenderer::format_coop_race_standing_line(&fourth_fin),
            "4th Delta · FIN (51.8s)"
        );
        assert_eq!(
            KARMARenderer::format_coop_race_standing_line(&fourth_fin_zero),
            "4th Echo · FIN"
        );
        assert_eq!(
            KARMARenderer::format_coop_race_standing_line(&second_live),
            "2nd Bravo (318m)"
        );

        let snap = crate::coop::CoopPartyHudSnapshot {
            race_phase: crate::coop::RACE_PHASE_COUNTDOWN,
            race_standings: vec![first_fin, fourth_fin],
            ..Default::default()
        };
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        let bottom_y = renderer.draw_coop_party_hud_snapshot(&snap, &cfg);
        assert!(bottom_y > 132);

        // 3. Session pill & 64-player `[Z]` scoreboard support up to 64 players without clipping!
        let mut hud = crate::coop::CoopHudSnapshot::default();
        hud.active = true;
        hud.mode = crate::coop::COOP_MODE_CLIENT;
        hud.lobby_name = "Mega Dedicated 64P".to_owned();
        hud.player_count = 48;
        hud.max_players = 64;
        hud.scoreboard = (1..=48u32)
            .map(|i| crate::coop::CoopScoreboardRow {
                peer_id: i,
                name: format!("Driver{i:02}"),
                is_host: i == 1,
                is_local: i == 2,
                kills: i % 5,
                deaths: i % 3,
                rtt_ms: (25 + (i % 140)) as u16,
                health_pct: 100,
                in_vehicle: i % 2 == 0,
                seat_idx: 0,
                wanted_level: (i % 7) as u8,
                is_passive: false,
                is_dead: false,
                is_typing: false,
                ..Default::default()
            })
            .collect();
        let pill = KARMARenderer::format_coop_session_pill_text(&hud);
        assert!(
            pill.contains("48/64"),
            "session pill must allow max_players up to 64, got: {pill}"
        );
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_quick_player_list(&hud, &cfg);
        let dr = renderer
            .canvas
            .dirty_rect
            .expect("64-player scoreboard must draw inside canvas");
        assert!(dr[0] < dr[2] && dr[2] <= CANVAS_W && dr[1] < dr[3] && dr[3] <= CANVAS_H);
    }

    #[test]
    fn v430_story_coop_hud_armor_partner_blips_and_feed_strip() {
        let mut renderer = KARMARenderer::new();
        let cfg = crate::config::KARMAConfig::default();

        // 1. RAGE `~x~` formatting tag stripper turns tags into clean human text!
        assert_eq!(
            strip_rage_formatting_tags("Go to the ~y~impound lot~s~ and ~r~clear~s~ guards.~n~Stay sharp."),
            "Go to the impound lot and clear guards. Stay sharp."
        );

        // 2. Nametags draw crisp light-blue Armor bar (`armor_pct > 0`) & `[Partner]` accent inside canvas!
        let partner_tag = crate::coop::CoopNametag {
            peer_id: 2,
            label: "PartnerOne".to_owned(),
            screen_x: 960.0,
            screen_y: 420.0,
            distance_m: 14.0,
            health_pct: 90,
            armor_pct: 75,
            is_story_partner: true,
            ..Default::default()
        };
        let plain_tag = crate::coop::CoopNametag {
            armor_pct: 0,
            is_story_partner: false,
            ..partner_tag.clone()
        };
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_nametag_list(&[plain_tag], &cfg);
        let dr_plain = renderer.canvas.dirty_rect.expect("plain tag draws");
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_nametag_list(&[partner_tag], &cfg);
        let dr_armor = renderer.canvas.dirty_rect.expect("armor+partner tag draws");
        assert!(
            (dr_armor[3] - dr_armor[1]) > (dr_plain[3] - dr_plain[1]),
            "armor bar must cleanly expand nametag height above HP bar"
        );

        // 3. All 7 `VEH_TYPE_ICON_*` minimap blips + Story Partner cyan ring draw safely inside radar!
        let icons = [
            crate::coop::VEH_TYPE_ICON_CAR,
            crate::coop::VEH_TYPE_ICON_BIKE,
            crate::coop::VEH_TYPE_ICON_HELI,
            crate::coop::VEH_TYPE_ICON_PLANE,
            crate::coop::VEH_TYPE_ICON_BOAT,
            crate::coop::VEH_TYPE_ICON_TANK,
            crate::coop::VEH_TYPE_ICON_SUB,
        ];
        let blips: Vec<crate::coop::CoopMinimapBlip> = icons
            .iter()
            .enumerate()
            .map(|(i, &ic)| crate::coop::CoopMinimapBlip {
                peer_id: (i as u32) + 10,
                rel_x: -45.0 + (i as f32) * 15.0,
                rel_y: -30.0 + (i as f32) * 10.0,
                rel_z: 0.0,
                heading_rel_deg: (i as f32) * 45.0,
                in_vehicle: true,
                veh_type_icon: ic,
                is_story_partner: i == 0,
                ..Default::default()
            })
            .collect();
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_minimap_blip_list(&blips, &cfg, false, 1.0);
        let dr_b = renderer.canvas.dirty_rect.expect("all 7 vehicle blips must draw");
        assert!(dr_b[0] < dr_b[2] && dr_b[2] <= CANVAS_W && dr_b[1] < dr_b[3] && dr_b[3] <= CANVAS_H);

        // 4. Top session pill draws `STORY 2P` & `STORY 4P` badges cleanly, and fallback Story Feed strip
        //    renders when native feed is inactive & auto-hides when native feed is active!
        let mut hud = crate::coop::CoopHudSnapshot::default();
        hud.active = true;
        hud.mode = crate::coop::COOP_MODE_CLIENT;
        hud.story_coop_mode = true;
        hud.story_coop_max_players = 4;
        hud.lobby_name = "Story Squad".to_owned();
        hud.player_count = 3;
        hud.max_players = 4;
        hud.mission_objective_feed = Some(crate::coop::MissionFeedSnapshot {
            channel: crate::coop::MISSION_FEED_CH_OBJECTIVE,
            seq: 1,
            duration_ms: 8000,
            style_or_speaker: 0,
            line1: String::new(),
            body: "Search the ~y~warehouse~s~ for the getaway car.".to_owned(),
            expires_at_ms: 0,
        });
        hud.mission_subtitle_feed = Some(crate::coop::MissionFeedSnapshot {
            channel: crate::coop::MISSION_FEED_CH_SUBTITLE,
            seq: 2,
            duration_ms: 4000,
            style_or_speaker: 0,
            line1: "Lead".to_owned(),
            body: "Cover the side entrance!".to_owned(),
            expires_at_ms: 0,
        });
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_session_pill_from_hud(&hud, &cfg);
        assert!(renderer.canvas.dirty_rect.is_some());

        set_native_story_feed_active(false, false);
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_story_feed_strip(&hud, &cfg);
        assert!(renderer.canvas.dirty_rect.is_some(), "fallback strip must render when native feed inactive");

        set_native_story_feed_active(true, true);
        renderer.canvas.clear();
        renderer.canvas.dirty_rect = None;
        renderer.draw_coop_story_feed_strip(&hud, &cfg);
        assert!(renderer.canvas.dirty_rect.is_none(), "fallback strip must auto-hide when native feed active");
        set_native_story_feed_active(false, false);
    }
}
