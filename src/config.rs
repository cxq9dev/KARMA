//! KARMA PC themes, typography presets, RGBA colors, and `karmaStuff/karmaConfig.ini`
//! persistence (matching MAFINS's original MenyooSP `Settings.cpp` & `MenuConfig.cpp`).
//!
//! Includes all 12 official MAFINS themes plus 4 GTA / DirectX 12 revamp themes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Lock-free atomic flag read by `lib.rs` / `proxy/src/lib.rs` input hooks to block ALL game
/// keyboard, mouse & controller input while KARMA is open (`default = false`, persisted in `karmaConfig.ini`).
/// OFF by default so you can keep walking/driving/aiming while using the menu; toggle ON in
/// Settings -> Input & Navigation for full input isolation.
pub static BLOCK_ALL_GAME_INPUT_WHILE_OPEN: AtomicBool = AtomicBool::new(false);

/// `#60`: Lock-free master toggle for ALL controller hooks & polling (`default = true`).
/// When `false` (Keyboard-Only Mode), `proxy/src/lib.rs` skips installing XInput / HID / CreateFileW
/// controller hooks and skips WinMM/XInput/HID polling completely!
pub static CONTROLLER_SUPPORT: AtomicBool = AtomicBool::new(true);

/// Lock-free toggle letting controller triggers & thumbsticks pass through to the game while the
/// KARMA menu is open (`default = false`, persisted under `[controls]`).
pub static CONTROLLER_PASSTHROUGH_WHILE_OPEN: AtomicBool = AtomicBool::new(false);

/// Lock-free master switch disabling all closed-menu controller shortcut chords (`default = false`,
/// persisted under `[controls]`) while keeping controller menu navigation and open combo working.
pub static DISABLE_PAD_SHORTCUTS: AtomicBool = AtomicBool::new(false);

/// `#63`: Auto-claim newly spawned vehicles as Personal Vehicle (`default = false`).
pub static AUTO_CLAIM_SPAWNED_VEHICLE: AtomicBool = AtomicBool::new(false);

/// Maximum allowed file size for a user-supplied custom `.ttf` / `.otf` / `.ttc` font (`32 MiB`).
const MAX_CUSTOM_FONT_BYTES: u64 = 32 * 1024 * 1024;

/// Maximum allowed file size for a user-supplied custom `.png` / `.jpg` / `.jpeg` header banner (`16 MiB`).
const MAX_CUSTOM_HEADER_BYTES: u64 = 16 * 1024 * 1024;

/// `v4.1.5`: Sanitizes `custom_font_path` from `karmaConfig.ini` or the in-game text prompt:
/// trims outer whitespace, strips matching surrounding quotes, strips NUL/control chars,
/// and caps length safely to `<= 512` UTF-8 bytes.
pub fn sanitize_custom_font_path(raw: &str) -> String {
    let mut s = raw.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s = s[1..s.len() - 1].trim();
    }
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_control() {
            continue;
        }
        if out.len() + ch.len_utf8() > 512 {
            break;
        }
        out.push(ch);
    }
    out.trim().to_owned()
}

/// Returns `true` when `path` has a supported Win32 GDI outline font extension (`.ttf`, `.otf`, `.ttc`).
pub fn is_supported_custom_font_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            e.eq_ignore_ascii_case("ttf")
                || e.eq_ignore_ascii_case("otf")
                || e.eq_ignore_ascii_case("ttc")
        })
}

/// Resolves an optional `custom_font_path` (relative to `karmaStuff/Fonts/` or `karmaStuff/`,
/// or an absolute Windows path) to an existing, size-bounded `.ttf` / `.otf` / `.ttc` file.
/// Blocks `..` path traversal on relative paths.
pub fn resolve_custom_font_path(stuff_dir: &Path, raw: &str) -> Option<PathBuf> {
    let clean = sanitize_custom_font_path(raw);
    if clean.is_empty() {
        return None;
    }
    let candidate = Path::new(&clean);
    if !is_supported_custom_font_ext(candidate) {
        return None;
    }
    let valid_file = |p: &Path| -> bool {
        let Ok(meta) = std::fs::metadata(p) else {
            return false;
        };
        meta.is_file() && meta.len() > 0 && meta.len() <= MAX_CUSTOM_FONT_BYTES
    };
    if candidate.is_absolute() {
        return valid_file(candidate).then(|| candidate.to_path_buf());
    }
    // Reject parent-dir traversal (`..`), root, or drive-prefix escapes on relative paths.
    for comp in candidate.components() {
        if matches!(
            comp,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        ) {
            return None;
        }
    }
    let in_fonts = stuff_dir.join("Fonts").join(candidate);
    if valid_file(&in_fonts) {
        return Some(in_fonts);
    }
    let in_stuff = stuff_dir.join(candidate);
    if valid_file(&in_stuff) {
        return Some(in_stuff);
    }
    None
}

/// Lists all `.ttf` / `.otf` / `.ttc` font filenames present inside `karmaStuff/Fonts/`,
/// sorted case-insensitively.
pub fn list_custom_fonts(stuff_dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(stuff_dir.join("Fonts")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_supported_custom_font_ext(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_CUSTOM_FONT_BYTES {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            out.push(name.to_owned());
        }
    }
    out.sort_by_key(|a| a.to_ascii_lowercase());
    out
}

/// Short human-readable label for a configured `custom_font_path` (filename or `"Built-In Default"`).
pub fn custom_font_display_name(raw: &str) -> String {
    let clean = sanitize_custom_font_path(raw);
    if clean.is_empty() {
        return "Built-In Default".to_owned();
    }
    if let Some(name) = Path::new(&clean)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
    {
        return name.to_owned();
    }
    clean
}

/// `v4.2.0`: Sanitizes `custom_header_path` from `karmaConfig.ini` or the in-game text prompt:
/// trims outer whitespace, strips matching surrounding quotes, strips NUL/control chars,
/// and caps length safely to `<= 512` UTF-8 bytes.
pub fn sanitize_custom_header_path(raw: &str) -> String {
    sanitize_custom_font_path(raw)
}

/// Returns `true` when `path` has a supported custom header banner extension (`.png`, `.jpg`, `.jpeg`).
pub fn is_supported_custom_header_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            e.eq_ignore_ascii_case("png")
                || e.eq_ignore_ascii_case("jpg")
                || e.eq_ignore_ascii_case("jpeg")
        })
}

/// Resolves an optional `custom_header_path` (relative to `karmaStuff/Headers/` or `karmaStuff/`,
/// or an absolute path) to an existing, size-bounded `.png` / `.jpg` / `.jpeg` image file.
/// Blocks `..` path traversal on relative paths.
pub fn resolve_custom_header_path(stuff_dir: &Path, raw: &str) -> Option<PathBuf> {
    let clean = sanitize_custom_header_path(raw);
    if clean.is_empty() {
        return None;
    }
    let candidate = Path::new(&clean);
    if !is_supported_custom_header_ext(candidate) {
        return None;
    }
    let valid_file = |p: &Path| -> bool {
        let Ok(meta) = std::fs::metadata(p) else {
            return false;
        };
        meta.is_file() && meta.len() > 0 && meta.len() <= MAX_CUSTOM_HEADER_BYTES
    };
    if candidate.is_absolute() {
        return valid_file(candidate).then(|| candidate.to_path_buf());
    }
    for comp in candidate.components() {
        if matches!(
            comp,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        ) {
            return None;
        }
    }
    let in_headers = stuff_dir.join("Headers").join(candidate);
    if valid_file(&in_headers) {
        return Some(in_headers);
    }
    let in_stuff = stuff_dir.join(candidate);
    if valid_file(&in_stuff) {
        return Some(in_stuff);
    }
    None
}

/// Lists all `.png` / `.jpg` / `.jpeg` banner filenames present inside `karmaStuff/Headers/`,
/// sorted case-insensitively.
pub fn list_custom_headers(stuff_dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(stuff_dir.join("Headers")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_supported_custom_header_ext(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_CUSTOM_HEADER_BYTES {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            out.push(name.to_owned());
        }
    }
    out.sort_by_key(|a| a.to_ascii_lowercase());
    out
}

/// Short human-readable label for a configured `custom_header_path` (filename or `"Default Header"`).
pub fn custom_header_display_name(raw: &str) -> String {
    let clean = sanitize_custom_header_path(raw);
    if clean.is_empty() {
        return "Default Header".to_owned();
    }
    if let Some(name) = Path::new(&clean)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
    {
        return name.to_owned();
    }
    clean
}

/// `v4.1.4`: Sanitizes an optional reusable Co-Op room password / static lobby secret
/// (strips control chars, trims outer whitespace, caps safely to `<= 24` UTF-8 bytes).
pub fn sanitize_coop_room_password(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_control() {
            continue;
        }
        if out.len() + ch.len_utf8() > 24 {
            break;
        }
        out.push(ch);
    }
    out
}

/// `#54` / `v4.1.0` (`#1376`): Maximum configurable Co-Op synced NPC / Vehicle cap (`0..=64`).
pub const COOP_SYNC_CAP_MAX: u8 = 64;

/// `#54` / `v4.1.0`: Configurable Co-Op synced NPC cap (`0..=64`, default `12`).
pub static COOP_NPC_SYNC_CAP: AtomicU32 = AtomicU32::new(12);

/// `v4.1.0` (`#1376`): Configurable Co-Op synced world vehicle cap (`0..=64`, default `16`).
pub static COOP_VEH_SYNC_CAP: AtomicU32 = AtomicU32::new(16);

/// Wave 2 (`v3.4.4`, Discord `@debug3365`): Pin Karma / Temperament to a specific chosen score
/// continuously without forcing the game's native Irredeemable lock (`default = false`).
pub static KARMA_PIN_ENABLED: AtomicBool = AtomicBool::new(false);
pub static KARMA_PIN_SCORE_BITS: AtomicU32 = AtomicU32::new(0);

/// Stage 2 (`GH #86`): Auto-pause Custom 3rd-Person Camera on Aim, Scope, ATM & Phone (`default = true`)
/// and persisted Third-Person vertical FOV override (`0.0 = Default`, `20.0..=115.0 deg`).
pub static TP_CAM_AUTO_PAUSE_AIM_SCOPE: AtomicBool = AtomicBool::new(true);
pub static THIRD_PERSON_FOV_BITS: AtomicU32 = AtomicU32::new(0);

/// v4.1.0 (`GH #90 #2`): Continuously clears Gym / Workout & scripted interaction cooldowns (`default = false`).
pub static NO_GYM_COOLDOWN: AtomicBool = AtomicBool::new(false);

/// v4.1.0 (`GH #32`): Suppresses shocking/agitation events so shops & safehouses never auto-lock (`default = false`).
pub static PREVENT_SHOP_LOCKDOWN: AtomicBool = AtomicBool::new(false);

/// v4.1.1 (`GH #98`): Opt-out gates for DX12 vtable probe & late-attach hooks in `proxy/src/lib.rs` (`default = true`).
pub static DX12_VTABLE_PROBE: AtomicBool = AtomicBool::new(true);
pub static LATE_ATTACH_HOOKS: AtomicBool = AtomicBool::new(true);

/// v4.1.1 (`GH #95`): Invincibility for the AI partner protagonist (`default = false`).
pub static PARTNER_GOD_MODE: AtomicBool = AtomicBool::new(false);

/// v4.1.1 (`GH #91`): Apply donor Head + Hair only in Wear Appearance Mode so protagonist clothes stay usable (`default = false`).
pub static APPEARANCE_HEAD_HAIR_ONLY: AtomicBool = AtomicBool::new(false);

/// v4.1.1 UX: Lock-free mirror of `developer_mode` so name/diagnostic formatters hide hex IDs by default.
pub static DEVELOPER_MODE: AtomicBool = AtomicBool::new(false);

/// v4.1.1 UX (`#1435`): Lock Wanted Level at chosen star count (`0..=6`) & Lock Cash (freeze balance).
pub static LOCK_WANTED_LEVEL: AtomicBool = AtomicBool::new(false);
pub static LOCK_WANTED_STARS: AtomicU32 = AtomicU32::new(0);
pub static LOCK_CASH: AtomicBool = AtomicBool::new(false);
/// v4.2.1: Independent Pocket Wallet lock (pay-from-$0 recovery) & BuckMe Checking floor lock (keep earnings).
pub static LOCK_WALLET: AtomicBool = AtomicBool::new(false);
pub static LOCK_BUCKME: AtomicBool = AtomicBool::new(false);
/// v4.2.1: Configurable Teleport-to-Waypoint hotkey (`0x75` = `F6` default, `0` = disabled).
pub static WAYPOINT_KEY_VK: AtomicU32 = AtomicU32::new(0x75);
/// v4.2.3: Keep protagonist identity when loading saved custom NPC outfits (`#ticket-0019`),
/// Free Purchases catalog price zeroing (`GH #102`), and Disable AFK Camera (`GH #134`).
pub static KEEP_PROTAG_ON_SAVED_NPC_OUTFIT: AtomicBool = AtomicBool::new(true);
pub static FREE_PURCHASES: AtomicBool = AtomicBool::new(false);
pub static DISABLE_AFK_CAM: AtomicBool = AtomicBool::new(false);

/// Valid digital gamepad bitmask (`Start..=R3`, 14 standard buttons in `BRIDGE.pad_buttons`).
pub const PAD_OPEN_COMBO_VALID_BITS: u32 = 0x3FFF;

/// Default controller menu open/close combo: **`RB / R1 (0x0800) + D-Pad Down (0x0080)`**
/// (avoids in-car radio `D-Pad Left` conflict reported in `#37`!).
pub const PAD_OPEN_COMBO_DEFAULT: u32 = 0x0800 | 0x0080;

/// Curated 2-button controller open combo presets selectable from `Settings -> Controller Open Combo`.
pub const PAD_OPEN_COMBO_PRESETS: [u32; 8] = [
    0x0800 | 0x0080, // RB/R1 + D-Pad Down (Default — zero radio/phone conflict)
    0x0800 | 0x0100, // RB/R1 + D-Pad Left (Classic KARMA)
    0x0800 | 0x0200, // RB/R1 + D-Pad Right
    0x0800 | 0x0040, // RB/R1 + D-Pad Up
    0x0400 | 0x0080, // LB/L1 + D-Pad Down
    0x0400 | 0x0800, // LB/L1 + RB/R1
    0x1000 | 0x2000, // L3 + R3
    0x0002 | 0x0080, // Back/Create + D-Pad Down
];

/// Lock-free controller open combo toggle (`default = true`, persisted under `[controls]`).
pub static PAD_OPEN_COMBO_ENABLED: AtomicBool = AtomicBool::new(true);
/// Lock-free controller open combo bitmask (`BRIDGE.pad_buttons` format, default `RB + D-Pad Down`).
pub static PAD_OPEN_COMBO_MASK: AtomicU32 = AtomicU32::new(PAD_OPEN_COMBO_DEFAULT);
/// Lock-free ordered trigger button bit for asymmetric controller open combos (`#48`).
/// `0` means use the canonical rightmost displayed button of `PAD_OPEN_COMBO_MASK` (or symmetric
/// order-agnostic matching for `LB + RB` / `L3 + R3`).
pub static PAD_OPEN_COMBO_TRIGGER: AtomicU32 = AtomicU32::new(0);

/// Safe custom cash cap bounds per leaf slot (`$1,000 ..= $25,000,000`; across all 21 finite
/// story cash leaves `$525M < i32::MAX / 4` -> up to `$200M` Checking / `$125M` Savings with zero
/// signed-`i32` BuckMe `Limit $0K` overflow!).
pub const CUSTOM_CASH_CAP_MIN: i64 = 1_000;
pub const CUSTOM_CASH_CAP_MAX: i64 = 25_000_000;
pub const CUSTOM_CASH_CAP_DEFAULT: i64 = 25_000_000;

/// Curated Cash Cap Limit presets per leaf slot (covering Chapter 1 through late-game & Max Safe).
pub const CUSTOM_CASH_CAP_PRESETS: [i64; 9] = [
    25_000_000,
    10_000_000,
    5_000_000,
    2_500_000,
    1_000_000,
    500_000,
    250_000,
    100_000,
    20_000,
];

/// Curated Phone Savings Cap presets (`0` = Follow Cash Cap Limit, or exact `$5K..=$25M`/leaf override, `#39`).
pub const CUSTOM_SAVINGS_CAP_PRESETS: [i64; 9] = [
    0,
    5_000,
    50_000,
    100_000,
    500_000,
    1_000_000,
    5_000_000,
    10_000_000,
    25_000_000,
];

/// Returns `true` strictly for the symmetric 2-button combos that players naturally press together
/// in either order (`LB + RB` / `L1 + R1` and `L3 + R3`, `#48`).
#[inline]
pub const fn pad_combo_is_symmetric(mask: u32) -> bool {
    let clean = mask & PAD_OPEN_COMBO_VALID_BITS;
    clean == (0x0400 | 0x0800) || clean == (0x1000 | 0x2000)
}

#[inline]
pub fn sanitize_pad_open_combo_mask(raw: u32) -> u32 {
    let clean = raw & PAD_OPEN_COMBO_VALID_BITS;
    if clean.count_ones() >= 2 {
        clean
    } else {
        PAD_OPEN_COMBO_DEFAULT
    }
}

/// Sanitizes an explicit last-pressed trigger bit for `mask` (`#48`).
/// Returns `0` for symmetric combos (`LB+RB`, `L3+R3`) or when `raw_trigger` is not a single bit in `mask`.
#[inline]
pub fn sanitize_pad_open_combo_trigger(mask: u32, raw_trigger: u32) -> u32 {
    let m = sanitize_pad_open_combo_mask(mask);
    if pad_combo_is_symmetric(m) {
        return 0;
    }
    let clean = raw_trigger & m;
    if clean.count_ones() == 1 { clean } else { 0 }
}

#[inline]
pub fn pad_open_combo_enabled() -> bool {
    PAD_OPEN_COMBO_ENABLED.load(Ordering::Relaxed)
}

#[inline]
pub fn pad_open_combo_mask() -> u32 {
    sanitize_pad_open_combo_mask(PAD_OPEN_COMBO_MASK.load(Ordering::Relaxed))
}

/// Returns the stored explicit ordered trigger bit (`0` = canonical rightmost button or symmetric).
#[inline]
pub fn pad_open_combo_trigger() -> u32 {
    sanitize_pad_open_combo_trigger(
        pad_open_combo_mask(),
        PAD_OPEN_COMBO_TRIGGER.load(Ordering::Relaxed),
    )
}

/// Returns the resolved single-button trigger bit for the currently active controller open combo.
#[inline]
pub fn pad_open_combo_active_trigger_bit() -> u32 {
    pad_combo_trigger_bridge_bit_ordered(pad_open_combo_mask(), pad_open_combo_trigger())
}

#[inline]
pub fn set_pad_open_combo_config_ordered(enabled: bool, mask: u32, trigger: u32) {
    let clean_mask = sanitize_pad_open_combo_mask(mask);
    let clean_trigger = sanitize_pad_open_combo_trigger(clean_mask, trigger);
    PAD_OPEN_COMBO_ENABLED.store(enabled, Ordering::Relaxed);
    PAD_OPEN_COMBO_MASK.store(clean_mask, Ordering::Relaxed);
    PAD_OPEN_COMBO_TRIGGER.store(clean_trigger, Ordering::Relaxed);
}

#[inline]
pub fn set_pad_open_combo_config(enabled: bool, mask: u32) {
    set_pad_open_combo_config_ordered(enabled, mask, 0);
}

/// Converts a `BRIDGE.pad_buttons` bitmask into the corresponding `XINPUT_GAMEPAD_*` `u16` bitmask.
#[inline]
pub fn bridge_pad_mask_to_xinput(mask: u32) -> u16 {
    let mut xb = 0u16;
    if (mask & 0x0001) != 0 { xb |= 0x0010; } // Start
    if (mask & 0x0002) != 0 { xb |= 0x0020; } // Back
    if (mask & 0x0004) != 0 { xb |= 0x1000; } // A
    if (mask & 0x0008) != 0 { xb |= 0x2000; } // B
    if (mask & 0x0010) != 0 { xb |= 0x4000; } // X
    if (mask & 0x0020) != 0 { xb |= 0x8000; } // Y
    if (mask & 0x0040) != 0 { xb |= 0x0001; } // D-Pad Up
    if (mask & 0x0080) != 0 { xb |= 0x0002; } // D-Pad Down
    if (mask & 0x0100) != 0 { xb |= 0x0004; } // D-Pad Left
    if (mask & 0x0200) != 0 { xb |= 0x0008; } // D-Pad Right
    if (mask & 0x0400) != 0 { xb |= 0x0100; } // LB
    if (mask & 0x0800) != 0 { xb |= 0x0200; } // RB
    if (mask & 0x1000) != 0 { xb |= 0x0040; } // L3
    if (mask & 0x2000) != 0 { xb |= 0x0080; } // R3
    xb
}

/// Converts a `BRIDGE.pad_buttons` bitmask into `SDL_GamepadButton` raw bitmask (`1 << btn_idx`).
#[inline]
pub fn bridge_pad_mask_to_sdl_raw(mask: u32) -> u32 {
    let mut raw = 0u32;
    if (mask & 0x0004) != 0 { raw |= 1 << 0; }  // SOUTH (A)
    if (mask & 0x0008) != 0 { raw |= 1 << 1; }  // EAST (B)
    if (mask & 0x0010) != 0 { raw |= 1 << 2; }  // WEST (X)
    if (mask & 0x0020) != 0 { raw |= 1 << 3; }  // NORTH (Y)
    if (mask & 0x0002) != 0 { raw |= 1 << 4; }  // BACK
    if (mask & 0x0001) != 0 { raw |= 1 << 6; }  // START
    if (mask & 0x1000) != 0 { raw |= 1 << 7; }  // L3
    if (mask & 0x2000) != 0 { raw |= 1 << 8; }  // R3
    if (mask & 0x0400) != 0 { raw |= 1 << 9; }  // LB
    if (mask & 0x0800) != 0 { raw |= 1 << 10; } // RB
    if (mask & 0x0040) != 0 { raw |= 1 << 11; } // DPAD_UP
    if (mask & 0x0080) != 0 { raw |= 1 << 12; } // DPAD_DOWN
    if (mask & 0x0100) != 0 { raw |= 1 << 13; } // DPAD_LEFT
    if (mask & 0x0200) != 0 { raw |= 1 << 14; } // DPAD_RIGHT
    raw
}

/// Canonical modifier-first button order shared by combo display formatting and canonical trigger resolution.
const PAD_COMBO_DISPLAY_ORDER: [(u32, &str, &str, &str, &str); 14] = [
    (0x0400, "LB", "L1", "LB", "L1"),
    (0x0800, "RB", "R1", "RB", "R1"),
    (0x0002, "Back", "Create", "BACK", "SHARE"),
    (0x0001, "Start", "Options", "START", "OPT"),
    (0x1000, "L3", "L3", "L3", "L3"),
    (0x2000, "R3", "R3", "R3", "R3"),
    (0x0040, "D-Pad Up", "D-Pad Up", "▲", "▲"),
    (0x0080, "D-Pad Down", "D-Pad Down", "▼", "▼"),
    (0x0100, "D-Pad Left", "D-Pad Left", "◀", "◀"),
    (0x0200, "D-Pad Right", "D-Pad Right", "▶", "▶"),
    (0x0004, "A", "Cross", "A", "✕"),
    (0x0008, "B", "Circle", "B", "○"),
    (0x0010, "X", "Square", "X", "□"),
    (0x0020, "Y", "Triangle", "Y", "△"),
];

/// Resolves the last-pressed trigger button inside `combo_mask` (`#48`), honoring an explicit
/// `trigger_bit` for custom-ordered asymmetric combos and otherwise picking the canonical rightmost
/// button in `PAD_COMBO_DISPLAY_ORDER` (guaranteed to match `format_pad_combo_name_ordered`).
#[inline]
pub fn pad_combo_trigger_bridge_bit_ordered(combo_mask: u32, trigger_bit: u32) -> u32 {
    let m = sanitize_pad_open_combo_mask(combo_mask);
    let explicit = sanitize_pad_open_combo_trigger(m, trigger_bit);
    if explicit != 0 {
        return explicit;
    }
    for &(bit, _, _, _, _) in PAD_COMBO_DISPLAY_ORDER.iter().rev() {
        if (m & bit) != 0 {
            return bit;
        }
    }
    0x0080
}

/// Canonical trigger button inside `combo_mask` (rightmost button in display order).
#[inline]
pub fn pad_combo_trigger_bridge_bit(combo_mask: u32) -> u32 {
    pad_combo_trigger_bridge_bit_ordered(combo_mask, 0)
}

/// Human-readable controller open combo label honoring custom `First + Last` order (`#48`),
/// e.g. `"RB + D-Pad Down"`, `"R1 + D-Pad Down"`, or custom `"B + LB"`.
pub fn format_pad_combo_name_ordered(mask: u32, trigger: u32, use_ps: bool) -> String {
    let m = sanitize_pad_open_combo_mask(mask);
    let last_bit = pad_combo_trigger_bridge_bit_ordered(m, trigger);
    let mods = m & !last_bit;
    let mut parts: Vec<&str> = Vec::with_capacity(4);
    for &(bit, xb, ps, _, _) in &PAD_COMBO_DISPLAY_ORDER {
        if (mods & bit) != 0 {
            parts.push(if use_ps { ps } else { xb });
        }
    }
    for &(bit, xb, ps, _, _) in &PAD_COMBO_DISPLAY_ORDER {
        if (last_bit & bit) != 0 {
            parts.push(if use_ps { ps } else { xb });
        }
    }
    parts.join(" + ")
}

/// Human-readable controller open combo label using canonical modifier-first order.
pub fn format_pad_combo_name(mask: u32, use_ps: bool) -> String {
    format_pad_combo_name_ordered(mask, 0, use_ps)
}

/// Compact pill text for the footer / instructional prompt bar honoring `First + Last` order (`#48`).
pub fn format_pad_combo_pill_ordered(mask: u32, trigger: u32, use_ps: bool) -> String {
    let m = sanitize_pad_open_combo_mask(mask);
    let last_bit = pad_combo_trigger_bridge_bit_ordered(m, trigger);
    let mods = m & !last_bit;
    let mut parts: Vec<&str> = Vec::with_capacity(4);
    for &(bit, _, _, xb, ps) in &PAD_COMBO_DISPLAY_ORDER {
        if (mods & bit) != 0 {
            parts.push(if use_ps { ps } else { xb });
        }
    }
    for &(bit, _, _, xb, ps) in &PAD_COMBO_DISPLAY_ORDER {
        if (last_bit & bit) != 0 {
            parts.push(if use_ps { ps } else { xb });
        }
    }
    parts.join(" + ")
}

/// Compact pill text for the footer / instructional prompt bar using canonical modifier-first order.
pub fn format_pad_combo_pill(mask: u32, use_ps: bool) -> String {
    format_pad_combo_pill_ordered(mask, 0, use_ps)
}

#[inline]
pub fn block_all_game_input_while_open() -> bool {
    BLOCK_ALL_GAME_INPUT_WHILE_OPEN.load(Ordering::Relaxed)
}

#[inline]
pub fn set_block_all_game_input_while_open(on: bool) {
    BLOCK_ALL_GAME_INPUT_WHILE_OPEN.store(on, Ordering::Relaxed);
}

#[inline]
pub fn controller_support_enabled() -> bool {
    CONTROLLER_SUPPORT.load(Ordering::Relaxed)
}

#[inline]
pub fn set_controller_support_enabled(on: bool) {
    CONTROLLER_SUPPORT.store(on, Ordering::Relaxed);
}

#[inline]
pub fn controller_passthrough_while_open() -> bool {
    CONTROLLER_PASSTHROUGH_WHILE_OPEN.load(Ordering::Relaxed)
}

#[inline]
pub fn set_controller_passthrough_while_open(on: bool) {
    CONTROLLER_PASSTHROUGH_WHILE_OPEN.store(on, Ordering::Relaxed);
}

#[inline]
pub fn disable_pad_shortcuts() -> bool {
    DISABLE_PAD_SHORTCUTS.load(Ordering::Relaxed)
}

#[inline]
pub fn set_disable_pad_shortcuts(on: bool) {
    DISABLE_PAD_SHORTCUTS.store(on, Ordering::Relaxed);
}

#[inline]
pub fn auto_claim_spawned_vehicle() -> bool {
    AUTO_CLAIM_SPAWNED_VEHICLE.load(Ordering::Relaxed)
}

#[inline]
pub fn set_auto_claim_spawned_vehicle(on: bool) {
    AUTO_CLAIM_SPAWNED_VEHICLE.store(on, Ordering::Relaxed);
}

#[inline]
pub fn coop_npc_sync_cap() -> u8 {
    COOP_NPC_SYNC_CAP
        .load(Ordering::Relaxed)
        .min(u32::from(COOP_SYNC_CAP_MAX)) as u8
}

#[inline]
pub fn coop_veh_sync_cap() -> u8 {
    COOP_VEH_SYNC_CAP
        .load(Ordering::Relaxed)
        .min(u32::from(COOP_SYNC_CAP_MAX)) as u8
}

#[inline]
pub fn tp_cam_auto_pause_aim_scope() -> bool {
    TP_CAM_AUTO_PAUSE_AIM_SCOPE.load(Ordering::Relaxed)
}

#[inline]
pub fn set_tp_cam_auto_pause_aim_scope(on: bool) {
    TP_CAM_AUTO_PAUSE_AIM_SCOPE.store(on, Ordering::Relaxed);
}

#[inline]
pub fn third_person_fov() -> f32 {
    let v = f32::from_bits(THIRD_PERSON_FOV_BITS.load(Ordering::Relaxed));
    if !v.is_finite() || v <= 1.0 {
        0.0
    } else {
        v.clamp(20.0, 115.0)
    }
}

#[inline]
pub fn set_third_person_fov(deg: f32) {
    let clean = if !deg.is_finite() || deg <= 1.0 {
        0.0f32
    } else {
        deg.clamp(20.0, 115.0)
    };
    THIRD_PERSON_FOV_BITS.store(clean.to_bits(), Ordering::Relaxed);
}

#[inline]
pub fn no_gym_cooldown() -> bool {
    NO_GYM_COOLDOWN.load(Ordering::Relaxed)
}

#[inline]
pub fn set_no_gym_cooldown(on: bool) {
    NO_GYM_COOLDOWN.store(on, Ordering::Relaxed);
}

#[inline]
pub fn prevent_shop_lockdown() -> bool {
    PREVENT_SHOP_LOCKDOWN.load(Ordering::Relaxed)
}

#[inline]
pub fn set_prevent_shop_lockdown(on: bool) {
    PREVENT_SHOP_LOCKDOWN.store(on, Ordering::Relaxed);
}

#[inline]
pub fn dx12_vtable_probe() -> bool {
    DX12_VTABLE_PROBE.load(Ordering::Relaxed)
}

#[inline]
pub fn set_dx12_vtable_probe(on: bool) {
    DX12_VTABLE_PROBE.store(on, Ordering::Relaxed);
}

#[inline]
pub fn late_attach_hooks() -> bool {
    LATE_ATTACH_HOOKS.load(Ordering::Relaxed)
}

#[inline]
pub fn set_late_attach_hooks(on: bool) {
    LATE_ATTACH_HOOKS.store(on, Ordering::Relaxed);
}

#[inline]
pub fn partner_god_mode() -> bool {
    PARTNER_GOD_MODE.load(Ordering::Relaxed)
}

#[inline]
pub fn set_partner_god_mode(on: bool) {
    PARTNER_GOD_MODE.store(on, Ordering::Relaxed);
}

#[inline]
pub fn appearance_head_hair_only() -> bool {
    APPEARANCE_HEAD_HAIR_ONLY.load(Ordering::Relaxed)
}

#[inline]
pub fn set_appearance_head_hair_only(on: bool) {
    APPEARANCE_HEAD_HAIR_ONLY.store(on, Ordering::Relaxed);
}

#[inline]
pub fn developer_mode() -> bool {
    DEVELOPER_MODE.load(Ordering::Relaxed)
}

#[inline]
pub fn set_developer_mode(on: bool) {
    DEVELOPER_MODE.store(on, Ordering::Relaxed);
}

#[inline]
pub fn lock_wanted_level() -> bool {
    LOCK_WANTED_LEVEL.load(Ordering::Relaxed)
}

#[inline]
pub fn lock_wanted_stars() -> u8 {
    (LOCK_WANTED_STARS.load(Ordering::Relaxed) as u8).min(6)
}

#[inline]
pub fn set_lock_wanted_level(on: bool, stars: u8) {
    LOCK_WANTED_STARS.store(u32::from(stars.min(6)), Ordering::Relaxed);
    LOCK_WANTED_LEVEL.store(on, Ordering::Relaxed);
}

#[inline]
pub fn lock_cash() -> bool {
    LOCK_CASH.load(Ordering::Relaxed)
}

#[inline]
pub fn set_lock_cash(on: bool) {
    LOCK_CASH.store(on, Ordering::Relaxed);
}

#[inline]
pub fn lock_wallet() -> bool {
    LOCK_WALLET.load(Ordering::Relaxed)
}

#[inline]
pub fn set_lock_wallet(on: bool) {
    LOCK_WALLET.store(on, Ordering::Relaxed);
}

#[inline]
pub fn lock_buckme() -> bool {
    LOCK_BUCKME.load(Ordering::Relaxed)
}

#[inline]
pub fn set_lock_buckme(on: bool) {
    LOCK_BUCKME.store(on, Ordering::Relaxed);
}

#[inline]
pub fn waypoint_key_vk() -> u8 {
    WAYPOINT_KEY_VK.load(Ordering::Relaxed) as u8
}

#[inline]
pub fn set_waypoint_key_vk(vk: u8) {
    WAYPOINT_KEY_VK.store(u32::from(vk), Ordering::Relaxed);
}

#[inline]
pub fn keep_protag_on_saved_npc_outfit() -> bool {
    KEEP_PROTAG_ON_SAVED_NPC_OUTFIT.load(Ordering::Relaxed)
}

#[inline]
pub fn set_keep_protag_on_saved_npc_outfit(on: bool) {
    KEEP_PROTAG_ON_SAVED_NPC_OUTFIT.store(on, Ordering::Relaxed);
}

#[inline]
pub fn free_purchases() -> bool {
    FREE_PURCHASES.load(Ordering::Relaxed)
}

#[inline]
pub fn set_free_purchases(on: bool) {
    FREE_PURCHASES.store(on, Ordering::Relaxed);
}

#[inline]
pub fn disable_afk_cam() -> bool {
    DISABLE_AFK_CAM.load(Ordering::Relaxed)
}

#[inline]
pub fn set_disable_afk_cam(on: bool) {
    DISABLE_AFK_CAM.store(on, Ordering::Relaxed);
}

#[inline]
pub fn set_coop_npc_sync_cap(cap: u8) {
    COOP_NPC_SYNC_CAP.store(u32::from(cap.min(COOP_SYNC_CAP_MAX)), Ordering::Relaxed);
}

#[inline]
pub fn set_coop_veh_sync_cap(cap: u8) {
    COOP_VEH_SYNC_CAP.store(u32::from(cap.min(COOP_SYNC_CAP_MAX)), Ordering::Relaxed);
}

#[inline]
pub fn karma_pin_enabled() -> bool {
    KARMA_PIN_ENABLED.load(Ordering::Relaxed)
}

#[inline]
pub fn karma_pin_score() -> f32 {
    let v = f32::from_bits(KARMA_PIN_SCORE_BITS.load(Ordering::Relaxed));
    if v.is_finite() { v.clamp(-10_000.0, 10_000.0) } else { 0.0 }
}

#[inline]
pub fn set_karma_pin(enabled: bool, score: f32) {
    let clamped = if score.is_finite() {
        score.clamp(-10_000.0, 10_000.0)
    } else {
        0.0
    };
    KARMA_PIN_SCORE_BITS.store(clamped.to_bits(), Ordering::Relaxed);
    KARMA_PIN_ENABLED.store(enabled, Ordering::Relaxed);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// GTA V / KARMA font identifiers (`GTAfont` in `MenyooSP/Scripting/enums.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MenuFont {
    /// GTA Font 0 (`ChaletLondon` / "Normalish")
    Arial = 0,
    /// GTA Font 1 (`HouseScript` / "Italic")
    Italic = 1,
    /// GTA Font 2 (`Monospace` / "Caps")
    Caps = 2,
    /// GTA Font 4 (`ChaletComprimeCologne` / "Impactish")
    Impact = 4,
    /// GTA Font 7 (`Pricedown` — classic GTA heavy display font)
    Pricedown = 7,
}

impl MenuFont {
    pub const ALL: [MenuFont; 5] = [
        MenuFont::Arial,
        MenuFont::Impact,
        MenuFont::Italic,
        MenuFont::Pricedown,
        MenuFont::Caps,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Arial => "Normalish (Chalet)",
            Self::Impact => "Impactish (Comprime)",
            Self::Italic => "Italic (HouseScript)",
            Self::Pricedown => "Pricedown (GTA)",
            Self::Caps => "Caps (Display)",
        }
    }

    pub fn from_id(id: u8) -> Self {
        match id {
            0 => Self::Arial,
            1 => Self::Italic,
            2 => Self::Caps,
            7 => Self::Pricedown,
            _ => Self::Impact,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KARMATheme {
    pub name: &'static str,
    pub gradients: bool,
    pub rainbow: bool,
    pub thin_line_over_footer: bool,
    pub titlebox: Rgba,
    pub bg: Rgba,
    pub titletext: Rgba,
    pub optiontext: Rgba,
    pub selectedtext: Rgba,
    pub optionbreaks: Rgba,
    pub optioncount: Rgba,
    pub selectionhi: Rgba,
    pub accent: Rgba,
    pub font_title: MenuFont,
    pub font_options: MenuFont,
    pub font_selection: MenuFont,
    pub font_breaks: MenuFont,
}

/// Full catalog: 1:1 Classic KARMA Cyan default + GTA Neon themes + all 12 exact `Settings.cpp` MAFINS themes!
pub const THEMES: &[KARMATheme] = &[
    // 0: Exact MAFINS Menu.cpp lines 150-158 1:1 original KARMA PC default!
    KARMATheme {
        name: "KARMA Classic Cyan",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(0, 255, 255, 247),
        bg: Rgba::new(10, 10, 10, 200),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 255, 240),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 255, 255, 211),
        accent: Rgba::new(93, 182, 229, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    // 1: GTA Neon Revamp (Cyan + Neon magenta accent)
    KARMATheme {
        name: "GTA Neon Revamp",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(0, 224, 245, 245),
        bg: Rgba::new(10, 10, 14, 212),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 130, 210, 245),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 255, 255, 222),
        accent: Rgba::new(255, 68, 168, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    // 2: Coastal City Sunset
    KARMATheme {
        name: "Coastal City Sunset",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(235, 48, 140, 245),
        bg: Rgba::new(14, 8, 20, 212),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 245, 252, 255),
        selectedtext: Rgba::new(12, 6, 18, 255),
        optionbreaks: Rgba::new(255, 198, 92, 245),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 232, 244, 224),
        accent: Rgba::new(255, 178, 72, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    // 3: Midnight Neon
    KARMATheme {
        name: "Midnight Neon",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(42, 18, 96, 250),
        bg: Rgba::new(8, 10, 18, 218),
        titletext: Rgba::new(92, 242, 255, 255),
        optiontext: Rgba::new(238, 246, 255, 255),
        selectedtext: Rgba::new(10, 12, 22, 255),
        optionbreaks: Rgba::new(255, 96, 188, 245),
        optioncount: Rgba::new(92, 242, 255, 255),
        selectionhi: Rgba::new(88, 236, 255, 220),
        accent: Rgba::new(255, 86, 180, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    // --- Official MAFINS MenyooSP Settings.cpp lines 442-455 themes ---
    KARMATheme {
        name: "Black & Green",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 130),
        titletext: Rgba::new(0, 255, 100, 255),
        optiontext: Rgba::new(0, 255, 100, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(0, 255, 100, 255),
        optioncount: Rgba::new(0, 255, 100, 255),
        selectionhi: Rgba::new(0, 255, 100, 210),
        accent: Rgba::new(0, 255, 100, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "Black & Teal",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 165),
        titletext: Rgba::new(0, 255, 255, 255),
        optiontext: Rgba::new(0, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(0, 255, 255, 255),
        optioncount: Rgba::new(0, 255, 255, 255),
        selectionhi: Rgba::new(0, 255, 255, 185),
        accent: Rgba::new(0, 255, 255, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "Black & Red",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 180),
        titletext: Rgba::new(255, 32, 32, 255),
        optiontext: Rgba::new(255, 64, 64, 255),
        selectedtext: Rgba::new(255, 255, 255, 255),
        optionbreaks: Rgba::new(255, 48, 48, 255),
        optioncount: Rgba::new(255, 48, 48, 255),
        selectionhi: Rgba::new(220, 20, 20, 165),
        accent: Rgba::new(255, 50, 50, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "Black & White",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 140),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 255, 255),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 255, 255, 190),
        accent: Rgba::new(220, 220, 220, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "Black & Yellow",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 140),
        titletext: Rgba::new(255, 255, 100, 255),
        optiontext: Rgba::new(255, 255, 100, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 100, 255),
        optioncount: Rgba::new(255, 255, 100, 255),
        selectionhi: Rgba::new(255, 255, 100, 190),
        accent: Rgba::new(255, 240, 80, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "White & Green",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 145),
        titletext: Rgba::new(0, 210, 85, 255),
        optiontext: Rgba::new(0, 255, 100, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(0, 255, 100, 255),
        optioncount: Rgba::new(0, 180, 75, 255),
        selectionhi: Rgba::new(0, 255, 125, 185),
        accent: Rgba::new(0, 255, 100, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "White & Teal",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 145),
        titletext: Rgba::new(0, 195, 215, 255),
        optiontext: Rgba::new(0, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(0, 255, 255, 255),
        optioncount: Rgba::new(0, 185, 200, 255),
        selectionhi: Rgba::new(0, 255, 255, 185),
        accent: Rgba::new(0, 235, 255, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "White & Red",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 180),
        titletext: Rgba::new(225, 16, 16, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(255, 255, 255, 255),
        optionbreaks: Rgba::new(255, 48, 48, 255),
        optioncount: Rgba::new(210, 16, 16, 255),
        selectionhi: Rgba::new(225, 20, 20, 185),
        accent: Rgba::new(255, 40, 40, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "White & Black",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 165),
        titletext: Rgba::new(0, 0, 0, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(225, 225, 225, 255),
        optioncount: Rgba::new(0, 0, 0, 255),
        selectionhi: Rgba::new(255, 255, 255, 200),
        accent: Rgba::new(160, 160, 160, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "White & Yellow",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 145),
        titletext: Rgba::new(210, 175, 0, 255),
        optiontext: Rgba::new(255, 255, 100, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 100, 255),
        optioncount: Rgba::new(180, 150, 0, 255),
        selectionhi: Rgba::new(255, 255, 100, 185),
        accent: Rgba::new(255, 235, 80, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "Halloween",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(22, 161, 18, 255),
        bg: Rgba::new(96, 62, 148, 185),
        titletext: Rgba::new(255, 51, 0, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 255, 255),
        optioncount: Rgba::new(255, 51, 0, 255),
        selectionhi: Rgba::new(255, 92, 24, 195),
        accent: Rgba::new(255, 90, 0, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    KARMATheme {
        name: "Elegant Purple",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(102, 0, 204, 255),
        bg: Rgba::new(10, 10, 10, 235),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 255, 240),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 255, 255, 211),
        accent: Rgba::new(178, 92, 255, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
];

/// Classic KARMA neon/color presets (`_vNeonColours` in `ModelNames.h`).
pub const PRESET_COLOURS: &[(&str, [u8; 3])] = &[
    ("Electric Cyan", [0, 255, 255]),
    ("Vice Hot Pink", [255, 42, 148]),
    ("Sunset Neon", [255, 138, 66]),
    ("Engine Blue", [62, 148, 255]),
    ("Mint Green", [0, 255, 128]),
    ("Neon Lime", [150, 255, 0]),
    ("Golden Yellow", [255, 220, 32]),
    ("Crimson Red", [235, 28, 36]),
    ("Royal Purple", [128, 32, 235]),
    ("Pure White", [255, 255, 255]),
    ("Obsidian Black", [12, 12, 16]),
    ("Cool Sky", [214, 230, 255]),
    ("Warm Daylight", [255, 248, 235]),
];

/// Available open/close hotkeys (default: F7 = 0x76, keeping F8 free for Host shader capture).
pub const OPEN_KEYS: &[(&str, u8)] = &[
    ("F7 (Default)", 0x76),
    ("F8 (Classic KARMA)", 0x77),
    ("F4", 0x73),
    ("F5", 0x74),
    ("F6", 0x75),
    ("F9", 0x78),
    ("F10", 0x79),
    ("F11", 0x7A),
    ("F12", 0x7B),
    ("Insert", 0x2D),
    ("Numpad *", 0x6A),
];

/// Available Teleport-to-Waypoint hotkeys (`0x75` = F6 default, `0x00` = Disabled).
pub const WAYPOINT_KEYS: &[(&str, u8)] = &[
    ("F6 (Default)", 0x75),
    ("None (Disabled)", 0x00),
    ("F4", 0x73),
    ("F5", 0x74),
    ("F8", 0x77),
    ("F9", 0x78),
    ("F10", 0x79),
    ("F11", 0x7A),
    ("F12", 0x7B),
    ("Insert", 0x2D),
    ("Home", 0x24),
    ("End", 0x23),
];

/// Per-scenario First-Person camera offset (meters) and vertical FOV (`0.0` = Native default).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FpScenarioProfile {
    pub off_x: f32,
    pub off_y: f32,
    pub off_z: f32,
    pub fov: f32,
}

impl FpScenarioProfile {
    pub const NATIVE_DEFAULT: Self = Self {
        off_x: 0.0,
        off_y: 0.0,
        off_z: 0.0,
        fov: 0.0,
    };

    pub const CUSTOM_DEFAULT: Self = Self {
        off_x: 0.0,
        off_y: 0.14,
        off_z: 0.66,
        fov: 82.0,
    };

    #[inline]
    pub fn clamped(self) -> Self {
        let clamp_f = |v: f32, lo: f32, hi: f32, def: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { def }
        };
        let fov = if !self.fov.is_finite() || self.fov <= 1.0 {
            0.0
        } else {
            self.fov.clamp(20.0, 120.0)
        };
        Self {
            off_x: clamp_f(self.off_x, -0.60, 0.60, 0.0),
            off_y: clamp_f(self.off_y, -0.60, 0.85, 0.0),
            off_z: clamp_f(self.off_z, -0.50, 1.35, 0.0),
            fov,
        }
    }
}

pub const FP_SCENARIO_COUNT: usize = 4;
pub const FP_SCENARIO_NAMES: [&str; FP_SCENARIO_COUNT] = [
    "Walking",
    "Holding Weapon",
    "Aiming",
    "Driving",
];
pub const FP_SCENARIO_INI_SLUGS: [&str; FP_SCENARIO_COUNT] = [
    "walk",
    "armed",
    "aim",
    "drive",
];

/// Sanitizes a persisted body height override (`0` = untouched vanilla default, else `120..=240 cm`).
#[inline]
pub fn sanitize_body_height_cm(cm: u32) -> u32 {
    if cm == 0 { 0 } else { cm.clamp(120, 240) }
}

/// Auto-migrates legacy configs that wrote `height_cm = 180` alongside untouched `scale = 1.00`
/// back to `0` (vanilla default) so neither protagonist gets silently resized on load (`GH #115`).
#[inline]
pub fn migrate_legacy_default_height_cm(height_cm: u32, scale: f32) -> u32 {
    if height_cm == 180 && (!scale.is_finite() || (scale - 1.0).abs() < 0.01) {
        0
    } else {
        sanitize_body_height_cm(height_cm)
    }
}

/// Independent persisted per-protagonist body physique profile (`0=Protag A, 1=Protag B, 2=Custom`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyProfileConfig {
    /// Custom height override in centimetres (`0` = untouched vanilla default, else `120..=240 cm`).
    pub height_cm: u32,
    pub fat: f32,
    pub muscle: f32,
    pub muscle_def: f32,
    pub scale: f32,
}

impl BodyProfileConfig {
    pub const DEFAULT: Self = Self {
        height_cm: 0,
        fat: 0.0,
        muscle: 0.0,
        muscle_def: 0.0,
        scale: 1.0,
    };

    #[inline]
    pub fn clamped(self) -> Self {
        let cf = |v: f32, lo: f32, hi: f32, def: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { def }
        };
        Self {
            height_cm: sanitize_body_height_cm(self.height_cm),
            fat: cf(self.fat, -1.0, 1.0, 0.0),
            muscle: cf(self.muscle, -0.5, 1.0, 0.0),
            muscle_def: cf(self.muscle_def, 0.0, 1.5, 0.0),
            scale: cf(self.scale, 0.50, 2.00, 1.0),
        }
    }
}

pub const BODY_PROFILE_COUNT: usize = 3;
pub const BODY_PROFILE_SLUGS: [&str; BODY_PROFILE_COUNT] = ["protag_a", "protag_b", "custom"];
pub const BODY_PROFILE_LABELS: [&str; BODY_PROFILE_COUNT] = [
    "Protagonist A",
    "Protagonist B",
    "Custom Ped",
];

/// Persistent KARMA configuration saved to `karmaStuff/karmaConfig.ini`.
#[derive(Clone, Debug)]
pub struct KARMAConfig {
    pub sync_with_config: bool,
    pub open_key_vk: u8,
    pub menu_pos_x: f32,
    pub menu_pos_y: f32,
    pub titlebox_globe: bool,
    pub centre_title: bool,
    pub centre_options: bool,
    pub centre_breaks: bool,
    pub gradients: bool,
    pub rainbow_mode: bool,
    pub thin_line_over_footer: bool,

    pub titlebox: Rgba,
    pub bg: Rgba,
    pub titletext: Rgba,
    pub optiontext: Rgba,
    pub selectedtext: Rgba,
    pub optionbreaks: Rgba,
    pub optioncount: Rgba,
    pub selectionhi: Rgba,
    pub accent: Rgba,

    pub font_title: MenuFont,
    pub font_options: MenuFont,
    pub font_selection: MenuFont,
    pub font_breaks: MenuFont,
    /// Optional custom `.ttf` / `.otf` / `.ttc` filename inside `karmaStuff/Fonts/` or full path
    /// (`v4.1.5`, blank = built-in font chain; safe automatic fallback if missing/invalid).
    pub custom_font_path: String,
    /// Optional custom `.png` / `.jpg` / `.jpeg` header banner inside `karmaStuff/Headers/` or full path
    /// (`v4.2.0`, blank = default header; safe automatic fallback if missing/invalid).
    pub custom_header_path: String,

    pub sound_enabled: bool,
    pub classic_cues: bool,
    pub sound_volume: u32,

    pub display_fps: bool,
    pub display_telemetry: bool,
    pub display_clock: bool,
    pub display_analogue_clock: bool,
    pub display_speedo: bool,
    pub speedo_kph: bool,
    pub display_compass: bool,
    pub display_xyzh: bool,
    pub keep_spawned_vehicles: bool,
    pub spawn_inside_vehicle: bool,
    pub clock_24h: bool,
    pub cinematic_bars: bool,
    pub crosshair_style: usize,
    pub show_notifications: bool,
    pub startup_toast: bool,
    pub show_instructional: bool,
    pub show_description_bar: bool,
    pub uptime_badge: bool,
    pub quick_hotkeys: bool,

    pub vision_preset: usize,
    pub vision_strength: f32,
    pub vision_exposure: f32,
    pub vision_contrast: f32,
    pub vision_saturation: f32,
    pub mouse_support: bool,
    pub category_banners: bool,
    pub show_previews: bool,
    pub fps_cap_idx: usize,

    // Customizable FreeCam / No-Clip keybinds (Win32 VK codes; 0 = unbound).
    pub freecam_fwd_vk: u8,
    pub freecam_back_vk: u8,
    pub freecam_left_vk: u8,
    pub freecam_right_vk: u8,
    pub freecam_up_vk: u8,
    pub freecam_down_vk: u8,
    pub freecam_turbo_vk: u8,
    pub freecam_toggle_vk: u8,
    /// `v4.2.7` Classic KARMA `F9` Cinematic Free Cam slow-speed key (`0x11` = Ctrl), hotkey (`0x78` = F9),
    /// auto-hide HUD & menu toggle (`true`), and `Q/E` Up/Down classic layout (`true`).
    pub freecam_slow_vk: u8,
    pub detached_cam_hotkey_vk: u8,
    pub freecam_auto_hide_hud: bool,
    pub detached_cam_qe_ud: bool,
    /// `v4.2.9` (`@dsr1234`, `@blade707lavish`): Configurable controller combo preset for Cinematic Free Cam:
    /// `0 = Off`, `1 = RB + D-Pad Left` (default), `2 = RB + D-Pad Right`, `3 = LB + D-Pad Right`.
    pub detached_cam_pad_combo: u8,
    /// `v4.3.2` (`GH #203`): Optional controller combo preset for Teleport to Waypoint:
    /// `0 = Off` (default), `1 = RB + D-Pad Up`, `2 = LB + D-Pad Down`, `3 = RB + D-Pad Down`.
    pub waypoint_pad_combo: u8,
    /// `v4.2.9` (`@scortyshow`): F9 primary mode (`0 = Object Spooner [Classic F9]`, `1 = Cinematic Free Cam`).
    pub f9_mode: u8,

    // Persisted world population & proxy diagnostic settings.
    pub disable_all_npcs: bool,
    pub disable_all_traffic: bool,
    pub ped_density: f32,
    pub veh_density: f32,
    pub proxy_log_enabled: bool,
    /// Modern rounded-glass Revamp UI (true, default) vs Classic sharp-rect MenyooSP UI (false).
    pub modern_ui: bool,

    // Persisted Gravity Gun & Vehicle Launch Gun tuning (clamped on load/save).
    pub gravity_gun_dist: f32,
    pub gravity_gun_force: f32,
    pub gravity_gun_include_props: bool,
    pub car_launch_speed: f32,
    pub car_launch_random: bool,

    // Persisted Permanent Protagonist Skin Override (Gameplay & Cutscenes).
    pub permanent_skin_enabled: bool,
    pub permanent_skin_hash64: u64,

    // Persisted Vehicle Clone Key / Immobilizer bypass (Wave 6).
    pub disable_clone_key: bool,

    // Persisted Native Rust Plugin Loader toggle (`[plugins] enabled`, Wave 7).
    pub plugins_enabled: bool,

    /// Controller prompt glyph style (`0` = Auto, `1` = Xbox, `2` = PlayStation PS5).
    pub controller_glyphs: u8,

    /// Auto-apply `karmaStuff/startup_preset.ini` once live player ped loads on boot.
    pub startup_preset_auto_apply: bool,

    /// Active menu language code (`[ui] language = en`, Wave 10C external JSON language packs).
    pub language: String,

    /// Snapshot and restore held weapons & ammo automatically across player model swaps (`[gameplay]`).
    pub keep_weapons_on_model_change: bool,

    /// Persists full-map reveal (`set_minimap_fow_enabled(0, 0)`), NPC/Animal attack hotkey,
    /// animal jump & Tap R3 for Random Voice (NPC/Animal).
    pub reveal_full_map: bool,
    pub npc_animal_attack_hotkey: bool,
    pub animal_jump: bool,
    pub r3_random_voice: bool,
    /// Unflinchable / No Hit Reactions toggle under `[gameplay]`.
    pub no_hit_reactions: bool,
    /// Block ALL game keyboard, mouse & controller input while KARMA is open (`[settings]`, default `false`).
    pub block_all_game_input_while_open: bool,
    /// Enable/disable the gamepad open/close button chord (`[controls]`, default `true`, `#37`).
    pub pad_open_combo_enabled: bool,
    /// Remappable gamepad open/close button chord bitmask (`BRIDGE.pad_buttons`, default `RB + D-Pad Down`, `#37`).
    pub pad_open_combo_mask: u32,
    /// Explicit last-pressed trigger button bit for custom-ordered asymmetric open combos (`0` = canonical rightmost, `#48`).
    pub pad_open_combo_trigger: u32,
    /// Custom Story Mode cash cap target (`$1,000 ..= $250,000,000`, default `$250,000,000`, `#39`).
    pub custom_cash_cap: i64,
    /// Optional dedicated Phone Savings cap override (`0` = follow `custom_cash_cap`, or `$1,000..=$250M`, `#39`).
    pub custom_savings_cap: i64,
    /// Re-apply configured custom Cash / Phone Savings caps automatically on startup (`default = false`, `#39`).
    pub keep_custom_cash_caps: bool,
    /// Keep world time scale at `1.0x` during unwanted death/arrest/crash/killcam slow-motion (`[gameplay]`).
    pub disable_cinematic_slowmo: bool,
    /// FreeCam Mouse-Look toggle & sensitivity (`0.2..=3.0`, default `1.0`) under `[camera]`.
    pub freecam_mouse_look: bool,
    pub freecam_mouse_sens: f32,
    /// Native Disable Vehicle Camera Auto-Center toggle under `[camera]` (default `false`).
    pub disable_veh_cam_autocenter: bool,
    /// God Mode: keep dirt, blood & battle wounds instead of calling `ped_replenish_silent` (`[gameplay]`).
    pub god_keep_dirt_blood: bool,
    /// Hold Crouch (`LCtrl` / `C` / `L3` >= 300ms) enters native Prone / Commando crawl instead of Rest (`[gameplay]`).
    pub hold_crouch_prone: bool,
    /// Allow Telekinesis to activate on unarmed controller `LT` lock-on (`[gameplay]`, default `false` so `LT` greetings never ragdoll NPCs).
    pub telekinesis_unarmed_lt: bool,
    /// Nearby NPC health / toughness multiplier (`1.0..=10.0`, default `1.0`) under `[gameplay]`.
    pub npc_health_mult: f32,
    /// Custom per-feature keyboard shortcut VKs (`0` = unbound) persisted under `[keybinds]`:
    /// `[0]=ragdoll, [1]=noclip, [2]=godmode, [3]=tp_waypoint, [4]=repair_veh, [5]=clean_player, [6]=clear_wanted, [7]=super_jump, [8]=telekinesis, [9]=spawn_last_veh`.
    pub custom_binds: [u8; 10],
    /// Online Co-Op display name, persistent 32-hex UID, last joined `[IPv6]:port` peer, port, & session settings.
    pub coop_player_name: String,
    /// `v4.2.6`: Persistent 32-char lowercase hex player UID for dedicated server persistence & admin auth.
    pub coop_player_uid: String,
    pub coop_last_peer: String,
    pub coop_port: u16,
    pub coop_relay_addr: String,
    pub coop_auto_tp_host: bool,
    pub coop_accept_summons: bool,
    pub coop_friendly_fire: bool,
    pub coop_story_sync: bool,
    pub coop_show_compass: bool,
    pub coop_show_chat: bool,
    /// v3.4.0 Multiplayer Free-Roam HUD & Public Lobby settings (`[coop]`).
    pub coop_show_session_bar: bool,
    pub coop_show_minimap_blips: bool,
    pub coop_show_killfeed: bool,
    pub coop_lobby_public: bool,
    pub coop_lobby_name: String,
    /// `v4.1.4`: Optional reusable lobby password / static room-code secret (`<= 24` UTF-8 bytes).
    /// Empty string = random ephemeral room code with no password. Never logged or printed in HUD!
    pub coop_room_password: String,
    pub coop_lobby_max_players: u8,
    /// `v4.3.0`: Preferred 1-click Story Mode Co-Op party size (`2` = 2P Classic Duo, `4` = 4P Squad).
    pub coop_story_party_size: u8,
    pub coop_fair_play: bool,
    /// Per-scenario First-Person camera X/Y/Z & FOV tables (`0=Walking, 1=Armed, 2=Aiming, 3=Driving`)
    /// for BOTH Native First-Person and Custom First-Person Mode (`[camera]`).
    pub native_fp_profiles: [FpScenarioProfile; FP_SCENARIO_COUNT],
    pub custom_fp_profiles: [FpScenarioProfile; FP_SCENARIO_COUNT],
    /// Exponential transition blend rate between FP scenarios (`2.0..=25.0`, default `10.0`).
    pub fp_blend_speed: f32,
    /// Dynamic Vehicle Braking & Acceleration longitudinal camera inertia shift (`[camera]`).
    pub veh_cam_shift_enabled: bool,
    pub veh_cam_brake_shift: f32,
    pub veh_cam_accel_shift: f32,
    pub veh_cam_shift_damping: f32,
    pub veh_cam_shift_3p: bool,
    /// True 4K / 1440p Monitor Support (`[display]`): Menu UI scale, Native-DPI canvas mode
    /// (`0=Native DPI Auto`, `1=1080p`, `2=1440p`, `3=4K`), RCAS crisp scaling, aspect-safe 16:9
    /// projection, and HDR paper-white nits (`100..=400`).
    pub menu_scale: f32,
    pub ui_render_res_mode: u8,
    pub crisp_4k_mode: u8,
    pub aspect_safe_ui: bool,
    pub hdr_ui_nits: u16,
    /// v3.3.6 persisted gameplay options: No Recoil & Perfect Accuracy, Multi-Dismemberment filter
    /// mode (`0 = All Weapons`, `1 = Heavy & Shotguns Only`, `2 = Limbs Only (No Head Pop)`),
    /// native Infinite Fuel, and Carry Dismembered Corpses.
    pub no_recoil_perfect_acc: bool,
    pub dismember_filter_mode: u8,
    pub infinite_fuel: bool,
    pub carry_dismembered_corpses: bool,
    /// v3.3.9: Auto-enable Native First-Person strictly while inside a vehicle (`[camera]`).
    pub first_person_in_vehicle_only: bool,
    /// v3.3.9: Keep independent body physique profiles per protagonist slot (`[player]`, default ON).
    pub separate_protag_body_profiles: bool,
    /// v3.3.9: Persisted per-protagonist body profiles (`[0]=Protag A, [1]=Protag B, [2]=Custom`).
    pub body_profiles: [BodyProfileConfig; BODY_PROFILE_COUNT],
    /// v3.3.9 Phase 2B: Native PostFX overrides (`#49`), Snow coverage, Big Minimap / Radar Zoom & Infinite Nitro.
    pub disable_vignette: bool,
    pub disable_dof: bool,
    /// v3.6.2 (`#49`/`#73`) + v4.0.0 (`GH #86`): Lens flare, Custom 3rd-Person Camera X/Y/Z offsets,
    /// Third-Person FOV (`0.0 = Default`, `20.0..=115.0 deg`), Aim/Scope/ATM Auto-Pause, and `[Persistent]` pins.
    pub disable_lens_flare: bool,
    pub tp_cam_enabled: bool,
    pub tp_cam_offset_x: f32,
    pub tp_cam_offset_y: f32,
    pub tp_cam_offset_z: f32,
    pub tp_cam_auto_pause_aim_scope: bool,
    pub third_person_fov: f32,
    pub persistent: PersistentOptions,
    pub snow_coverage: f32,
    pub big_minimap: bool,
    pub radar_zoom_scale: f32,
    pub veh_infinite_nitro: bool,
    /// v3.4.3 (`#60`, `#62`, `#59`, `#63`, `#54`, Discord QoL):
    /// Keyboard-Only Mode (`controller_support = false` disables all controller/HID hooks & polling).
    pub controller_support: bool,
    /// Allow controller triggers & thumbsticks to pass through to the game while KARMA is open.
    pub controller_passthrough_while_open: bool,
    /// Disable all closed-menu controller shortcut chords while keeping menu navigation & open combo active.
    pub disable_pad_shortcuts: bool,
    /// `#62`: Reopen KARMA on the exact last visited submenu & highlighted row.
    pub remember_last_menu: bool,
    /// Show the HUD speedometer strictly while inside a vehicle.
    pub speedo_in_vehicle_only: bool,
    /// `v4.2.8` (`@nicolau_we`): Auto-show digital speedometer while driving in First-Person (`default = true`).
    pub speedo_in_fp: bool,
    /// `v4.2.8` (`@nicolau_we`): First-Person player body visibility mode (`0 = Head Only [Real Body]`, `1 = Hide Whole Body`, `2 = Show Full Body`).
    pub fp_body_mode: u8,
    /// `#59`: Automatically cycle world weather on a configurable interval (`30..=3600` seconds).
    pub auto_weather_cycle: bool,
    pub auto_weather_interval_secs: u32,
    /// `#63`: Automatically claim newly spawned vehicles as Personal Vehicle.
    pub auto_claim_spawned_vehicle: bool,
    /// `#54` / `v4.1.0`: Configurable Co-Op synced ambient NPC cap (`0..=64`, default `12`).
    pub coop_npc_sync_cap: u8,
    /// `v4.1.0` (`#1376`): Configurable Co-Op synced world vehicle cap (`0..=64`, default `16`).
    pub coop_veh_sync_cap: u8,
    /// `v3.5.0`: Persisted Co-Op relay region slug (`"auto"`, `"us-east"`, `"eu-central"`, `"sa"`, `"ap-east"`, `"custom"`, `"local-lan"`).
    pub coop_relay_region: String,
    /// `v3.5.0`: Opt-in Story Mode Co-Op wanted-level synchronization (`false` = independent police wanted level).
    pub coop_story_sync_wanted: bool,
    /// `v3.7.2` Wave 9: Up to 5 recently used Custom Relay endpoints (`[coop] recent_relays`).
    pub coop_recent_relays: Vec<String>,
    /// Wave 2 (`v3.4.4`): Pin Karma to a specific score (`-10000..=10000`) without forcing Irredeemable.
    pub karma_pin_enabled: bool,
    pub karma_pin_score: f32,
    /// `v3.5.0`: Opt-in Developer & Diagnostics menu visibility (hidden by default for clean UX).
    pub developer_mode: bool,
    /// `v3.7.1` Wave 8 (`GH #77`): Hold `LB+RB` 1s controller toggle for Manual Transmission (`[vehicle]`),
    /// dedicated Native First-Person vertical FOV (`0.0 = Default` or `45.0..=115.0`, `[camera]`),
    /// and clean Gamepad First-Person toggle (`D-Pad Down + RS`, `[camera]`).
    pub manual_trans_pad_toggle: bool,
    pub native_fp_fov_deg: f32,
    pub fp_pad_toggle: bool,
    /// `v3.7.2` Wave 9 (`#ticket-0016`, `#suggestions`, `GH #81`): Closet-Safe Custom Hair &
    /// Grooming Lock, Front-Facing Wardrobe/Skin Preview Camera, Strip NPCs Gender Filter
    /// (`0=All`, `1=Female Only`, `2=Male Only`), Disable Hunger & Tiredness, Hide Long Arms
    /// on Back, and All-Weapons Drive-By.
    pub lock_custom_grooming: bool,
    pub wardrobe_preview_cam: bool,
    pub strip_npc_gender_filter: u8,
    pub disable_hunger_tiredness: bool,
    pub hide_back_weapons: bool,
    pub all_weapons_driveby: bool,
    /// `v4.1.0` (`GH #90 #2`, `GH #32`): Bypass gym workout cooldowns & prevent shop/safehouse disturbance lockdowns.
    pub no_gym_cooldown: bool,
    pub prevent_shop_lockdown: bool,
    /// `v4.1.1` (`GH #98`, `GH #95`, `GH #91`): Proxy DX12 probe/late-attach opt-outs, Partner Protagonist God Mode,
    /// and Wear Appearance Head + Hair Only filter.
    pub dx12_vtable_probe: bool,
    pub late_attach_hooks: bool,
    pub partner_god_mode: bool,
    pub appearance_head_hair_only: bool,
    /// `v4.1.1` UX (`#1435`): Hold wanted level at selected star rating & freeze player cash.
    pub lock_wanted_level: bool,
    pub lock_cash: bool,
    /// `v4.2.1`: Separate Pocket Wallet pin & BuckMe Checking floor lock + rebindable/disableable Waypoint hotkey.
    pub lock_wallet: bool,
    pub lock_buckme: bool,
    pub waypoint_key_vk: u8,
    /// `v4.2.3`: Keep Protagonist on Saved NPC Outfits (`#ticket-0019`), Free Purchases (`GH #102`), Disable AFK Camera (`GH #134`).
    pub keep_protag_on_saved_npc_outfit: bool,
    pub free_purchases: bool,
    pub disable_afk_cam: bool,
}

pub const CUSTOM_KEYBIND_COUNT: usize = 10;

pub const CUSTOM_KEYBIND_INI_KEYS: [&str; CUSTOM_KEYBIND_COUNT] = [
    "ragdoll",
    "noclip",
    "godmode",
    "tp_waypoint",
    "repair_veh",
    "clean_player",
    "clear_wanted",
    "super_jump",
    "telekinesis",
    "spawn_last_veh",
];

/// Ordered list of common Win32 VK codes for Left/Right cycling FreeCam keybinds.
pub const FREECAM_CYCLE_KEYS: &[u8] = &[
    0x57, // W
    0x53, // S
    0x41, // A
    0x44, // D
    0x5A, // Z (AZERTY)
    0x51, // Q (AZERTY / Descend)
    0x45, // E (Ascend)
    0x43, // C (Descend)
    0x52, // R
    0x46, // F
    0x49, // I
    0x4B, // K
    0x4A, // J
    0x4C, // L
    0x55, // U
    0x4F, // O
    0x4E, // N
    0x50, // P
    0x56, // V
    0x20, // Space
    0x11, // Ctrl
    0x10, // Shift
    0x12, // Alt
    0x09, // Tab
    0x26, // Up
    0x28, // Down
    0x25, // Left
    0x27, // Right
    0x21, // PgUp
    0x22, // PgDn
    0x24, // Home
    0x23, // End
    0x2D, // Insert
    0x68, // Num8
    0x62, // Num2
    0x64, // Num4
    0x66, // Num6
    0x69, // Num9
    0x63, // Num3
    0x6B, // Num+
    0x6D, // Num-
    0x6A, // Num*
    0x72, // F3
    0x73, // F4
    0x74, // F5
    0x75, // F6
    0x77, // F8
    0x78, // F9
    0x79, // F10
    0x7A, // F11
    0x7B, // F12
    0x00, // None (unbound)
];

/// Human-readable label for any Win32 virtual-key code (used in FreeCam UI & INI).
pub fn vk_name(vk: u8) -> String {
    match vk {
        0 => "None".into(),
        0x41..=0x5A => (vk as char).to_string(),
        0x30..=0x39 => (vk as char).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x6A => "Num*".into(),
        0x6B => "Num+".into(),
        0x6D => "Num-".into(),
        0x6F => "Num/".into(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x20 => "Space".into(),
        0x11 | 0xA2 | 0xA3 => "Ctrl".into(),
        0x10 | 0xA0 | 0xA1 => "Shift".into(),
        0x12 | 0xA4 | 0xA5 => "Alt".into(),
        0x09 => "Tab".into(),
        0x14 => "CapsLock".into(),
        0x26 => "Up".into(),
        0x28 => "Down".into(),
        0x25 => "Left".into(),
        0x27 => "Right".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        other => format!("0x{other:02X}"),
    }
}

/// Parses a key name (`W`, `Z`, `SPACE`, `CTRL`, `PGUP`, `F9`, `NONE`), hex (`0x57`), or decimal VK.
pub fn parse_vk_any(v: &str) -> Option<u8> {
    let s = v.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return u8::from_str_radix(hex, 16).ok();
    }
    if let Ok(n) = s.parse::<u8>() {
        return Some(n);
    }
    let up = s.to_ascii_uppercase();
    if up.len() == 1 {
        let b = up.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(b);
        }
    }
    match up.as_str() {
        "NONE" | "UNBOUND" | "OFF" | "DISABLED" | "FALSE" => Some(0),
        "SPACE" | "SPACEBAR" => Some(0x20),
        "CTRL" | "CONTROL" | "LCTRL" | "RCTRL" => Some(0x11),
        "SHIFT" | "LSHIFT" | "RSHIFT" => Some(0x10),
        "ALT" | "MENU" | "LALT" | "RALT" => Some(0x12),
        "TAB" => Some(0x09),
        "CAPSLOCK" | "CAPS" => Some(0x14),
        "UP" | "UPARROW" => Some(0x26),
        "DOWN" | "DOWNARROW" => Some(0x28),
        "LEFT" | "LEFTARROW" => Some(0x25),
        "RIGHT" | "RIGHTARROW" => Some(0x27),
        "PGUP" | "PAGEUP" => Some(0x21),
        "PGDN" | "PAGEDOWN" => Some(0x22),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "INS" | "INSERT" => Some(0x2D),
        "DEL" | "DELETE" => Some(0x2E),
        "NUM0" | "NUMPAD0" => Some(0x60),
        "NUM1" | "NUMPAD1" => Some(0x61),
        "NUM2" | "NUMPAD2" => Some(0x62),
        "NUM3" | "NUMPAD3" => Some(0x63),
        "NUM4" | "NUMPAD4" => Some(0x64),
        "NUM5" | "NUMPAD5" => Some(0x65),
        "NUM6" | "NUMPAD6" => Some(0x66),
        "NUM7" | "NUMPAD7" => Some(0x67),
        "NUM8" | "NUMPAD8" => Some(0x68),
        "NUM9" | "NUMPAD9" => Some(0x69),
        "NUM*" | "NUMPAD*" | "MULTIPLY" => Some(0x6A),
        "NUM+" | "NUMPAD+" | "ADD" => Some(0x6B),
        "NUM-" | "NUMPAD-" | "SUB" | "SUBTRACT" => Some(0x6D),
        "NUM/" | "NUMPAD/" | "DIV" | "DIVIDE" => Some(0x6F),
        "F1" => Some(0x70),
        "F2" => Some(0x71),
        "F3" => Some(0x72),
        "F4" => Some(0x73),
        "F5" => Some(0x74),
        "F6" => Some(0x75),
        "F7" => Some(0x76),
        "F8" => Some(0x77),
        "F9" => Some(0x78),
        "F10" => Some(0x79),
        "F11" => Some(0x7A),
        "F12" => Some(0x7B),
        _ => None,
    }
}

impl Default for KARMAConfig {
    fn default() -> Self {
        let t = &THEMES[0];
        Self {
            sync_with_config: true,
            open_key_vk: 0x76, // VK_F7
            menu_pos_x: 0.0,
            menu_pos_y: 0.0,
            titlebox_globe: true,
            centre_title: true,
            centre_options: false,
            centre_breaks: true,
            gradients: t.gradients,
            rainbow_mode: t.rainbow,
            thin_line_over_footer: t.thin_line_over_footer,
            titlebox: t.titlebox,
            bg: t.bg,
            titletext: t.titletext,
            optiontext: t.optiontext,
            selectedtext: t.selectedtext,
            optionbreaks: t.optionbreaks,
            optioncount: t.optioncount,
            selectionhi: t.selectionhi,
            accent: t.accent,
            font_title: t.font_title,
            font_options: t.font_options,
            font_selection: t.font_selection,
            font_breaks: t.font_breaks,
            custom_font_path: String::new(),
            custom_header_path: String::new(),
            sound_enabled: true,
            classic_cues: false,
            sound_volume: 75,
            display_fps: false,
            display_telemetry: false,
            display_clock: false,
            display_analogue_clock: false,
            display_speedo: false,
            speedo_kph: false,
            display_compass: false,
            display_xyzh: false,
            keep_spawned_vehicles: true,
            spawn_inside_vehicle: false,
            clock_24h: true,
            cinematic_bars: false,
            crosshair_style: 0,
            show_notifications: true,
            startup_toast: true,
            show_instructional: true,
            show_description_bar: true,
            uptime_badge: false,
            quick_hotkeys: true,
            vision_preset: 0,
            vision_strength: 0.75,
            vision_exposure: 0.0,
            vision_contrast: 1.0,
            vision_saturation: 1.0,
            mouse_support: true,
            category_banners: true,
            show_previews: true,
            fps_cap_idx: 0,
            freecam_fwd_vk: 0x57,    // W
            freecam_back_vk: 0x53,   // S
            freecam_left_vk: 0x41,   // A
            freecam_right_vk: 0x44,  // D
            freecam_up_vk: 0x20,     // Space
            freecam_down_vk: 0x11,   // Ctrl
            freecam_turbo_vk: 0x10,  // Shift
            freecam_toggle_vk: 0x00, // None
            freecam_slow_vk: 0x11,   // Ctrl
            detached_cam_hotkey_vk: 0x78, // F9
            freecam_auto_hide_hud: true,
            detached_cam_qe_ud: true,
            detached_cam_pad_combo: 0, // Off (opt-in; enable RB+Left / RB+Right / LB+Right in Controls)
            waypoint_pad_combo: 0,     // Off (opt-in; enable RB+Up / LB+Down / RB+Down in Controls)
            f9_mode: 0, // 0 = Object Spooner (Classic F9), 1 = Cinematic Free Cam
            disable_all_npcs: false,
            disable_all_traffic: false,
            ped_density: 1.0,
            veh_density: 1.0,
            proxy_log_enabled: true,
            modern_ui: true,
            gravity_gun_dist: 8.5,
            gravity_gun_force: 65.0,
            gravity_gun_include_props: true,
            car_launch_speed: 85.0,
            car_launch_random: true,
            permanent_skin_enabled: false,
            permanent_skin_hash64: 0,
            disable_clone_key: false,
            plugins_enabled: true,
            controller_glyphs: 0,
            startup_preset_auto_apply: true,
            language: "en".to_owned(),
            keep_weapons_on_model_change: true,
            reveal_full_map: false,
            npc_animal_attack_hotkey: true,
            animal_jump: true,
            r3_random_voice: false,
            no_hit_reactions: false,
            block_all_game_input_while_open: false,
            pad_open_combo_enabled: true,
            pad_open_combo_mask: PAD_OPEN_COMBO_DEFAULT,
            pad_open_combo_trigger: 0,
            custom_cash_cap: CUSTOM_CASH_CAP_DEFAULT,
            custom_savings_cap: 0,
            keep_custom_cash_caps: false,
            disable_cinematic_slowmo: false,
            freecam_mouse_look: true,
            freecam_mouse_sens: 1.0,
            disable_veh_cam_autocenter: false,
            god_keep_dirt_blood: false,
            hold_crouch_prone: false,
            telekinesis_unarmed_lt: false,
            npc_health_mult: 1.0,
            custom_binds: [0u8; CUSTOM_KEYBIND_COUNT],
            coop_player_name: "Player".to_owned(),
            coop_player_uid: String::new(),
            coop_last_peer: "[::1]:7788".to_owned(),
            coop_port: 7788,
            coop_relay_addr: "127.0.0.1:27019".to_owned(),
            coop_auto_tp_host: true,
            coop_accept_summons: true,
            coop_friendly_fire: false,
            coop_story_sync: true,
            coop_show_compass: true,
            coop_show_chat: true,
            coop_show_session_bar: true,
            coop_show_minimap_blips: true,
            coop_show_killfeed: true,
            coop_lobby_public: false,
            coop_lobby_name: "Metro Free-Roam".to_owned(),
            coop_room_password: String::new(),
            coop_lobby_max_players: 8,
            coop_story_party_size: 2,
            coop_fair_play: false,
            native_fp_profiles: [FpScenarioProfile::NATIVE_DEFAULT; FP_SCENARIO_COUNT],
            custom_fp_profiles: [FpScenarioProfile::CUSTOM_DEFAULT; FP_SCENARIO_COUNT],
            fp_blend_speed: 10.0,
            veh_cam_shift_enabled: false,
            veh_cam_brake_shift: 0.22,
            veh_cam_accel_shift: 0.14,
            veh_cam_shift_damping: 1.0,
            veh_cam_shift_3p: true,
            menu_scale: 1.0,
            ui_render_res_mode: 0,
            crisp_4k_mode: 0,
            aspect_safe_ui: true,
            hdr_ui_nits: 200,
            no_recoil_perfect_acc: false,
            dismember_filter_mode: 0,
            infinite_fuel: false,
            carry_dismembered_corpses: false,
            first_person_in_vehicle_only: false,
            separate_protag_body_profiles: true,
            body_profiles: [BodyProfileConfig::DEFAULT; BODY_PROFILE_COUNT],
            disable_vignette: false,
            disable_dof: false,
            disable_lens_flare: false,
            tp_cam_enabled: false,
            tp_cam_offset_x: 0.0,
            tp_cam_offset_y: 0.0,
            tp_cam_offset_z: 0.0,
            tp_cam_auto_pause_aim_scope: true,
            third_person_fov: 0.0,
            persistent: PersistentOptions::default(),
            snow_coverage: 0.0,
            big_minimap: false,
            radar_zoom_scale: 1.0,
            veh_infinite_nitro: false,
            controller_support: true,
            controller_passthrough_while_open: false,
            disable_pad_shortcuts: false,
            remember_last_menu: false,
            speedo_in_vehicle_only: false,
            speedo_in_fp: true,
            fp_body_mode: 0,
            auto_weather_cycle: false,
            auto_weather_interval_secs: 300,
            auto_claim_spawned_vehicle: false,
            coop_npc_sync_cap: 12,
            coop_veh_sync_cap: 16,
            coop_relay_region: "auto".to_owned(),
            coop_story_sync_wanted: false,
            coop_recent_relays: Vec::new(),
            karma_pin_enabled: false,
            karma_pin_score: 0.0,
            developer_mode: false,
            manual_trans_pad_toggle: false,
            native_fp_fov_deg: 0.0,
            fp_pad_toggle: false,
            lock_custom_grooming: false,
            wardrobe_preview_cam: false,
            strip_npc_gender_filter: 0,
            disable_hunger_tiredness: false,
            hide_back_weapons: false,
            all_weapons_driveby: false,
            no_gym_cooldown: false,
            prevent_shop_lockdown: false,
            dx12_vtable_probe: true,
            late_attach_hooks: true,
            partner_god_mode: false,
            appearance_head_hair_only: false,
            lock_wanted_level: false,
            lock_cash: false,
            lock_wallet: false,
            lock_buckme: false,
            waypoint_key_vk: 0x75, // VK_F6
            keep_protag_on_saved_npc_outfit: true,
            free_purchases: false,
            disable_afk_cam: false,
        }
    }
}

impl KARMAConfig {
    pub fn apply_theme(&mut self, theme: &KARMATheme) {
        self.gradients = theme.gradients;
        self.rainbow_mode = theme.rainbow;
        self.thin_line_over_footer = theme.thin_line_over_footer;
        self.titlebox = theme.titlebox;
        self.bg = theme.bg;
        self.titletext = theme.titletext;
        self.optiontext = theme.optiontext;
        self.selectedtext = theme.selectedtext;
        self.optionbreaks = theme.optionbreaks;
        self.optioncount = theme.optioncount;
        self.selectionhi = theme.selectionhi;
        self.accent = theme.accent;
        self.font_title = theme.font_title;
        self.font_options = theme.font_options;
        self.font_selection = theme.font_selection;
        self.font_breaks = theme.font_breaks;
    }

    pub fn matches_theme(&self, theme: &KARMATheme) -> bool {
        self.gradients == theme.gradients
            && self.rainbow_mode == theme.rainbow
            && self.thin_line_over_footer == theme.thin_line_over_footer
            && self.titlebox == theme.titlebox
            && self.bg == theme.bg
            && self.titletext == theme.titletext
            && self.optiontext == theme.optiontext
            && self.selectedtext == theme.selectedtext
            && self.optionbreaks == theme.optionbreaks
            && self.optioncount == theme.optioncount
            && self.selectionhi == theme.selectionhi
            && self.font_title == theme.font_title
            && self.font_options == theme.font_options
    }

    pub fn open_key_label(&self) -> &'static str {
        OPEN_KEYS
            .iter()
            .find(|&&(_, vk)| vk == self.open_key_vk)
            .map_or("F7", |&(label, _)| label)
    }

    pub fn waypoint_key_label(&self) -> &'static str {
        WAYPOINT_KEYS
            .iter()
            .find(|&&(_, vk)| vk == self.waypoint_key_vk)
            .map_or("F6 (Default)", |&(label, _)| label)
    }

    pub fn open_key_short(&self) -> &'static str {
        match self.open_key_vk {
            0x70 => "F1",
            0x71 => "F2",
            0x72 => "F3",
            0x73 => "F4",
            0x74 => "F5",
            0x75 => "F6",
            0x76 => "F7",
            0x77 => "F8",
            0x78 => "F9",
            0x79 => "F10",
            0x7A => "F11",
            0x7B => "F12",
            0x2D => "INS",
            0x24 => "HOME",
            0x23 => "END",
            0x6A => "NUM*",
            _ => "KEY",
        }
    }

    pub fn controller_glyphs_label(&self) -> &'static str {
        match self.controller_glyphs {
            1 => "Xbox",
            2 => "PlayStation (PS5)",
            _ => "Auto",
        }
    }

    pub fn controller_glyphs_ini(&self) -> &'static str {
        match self.controller_glyphs {
            1 => "xbox",
            2 => "playstation",
            _ => "auto",
        }
    }

    pub const fn ui_render_res_label(&self) -> &'static str {
        match self.ui_render_res_mode {
            1 => "1080p",
            2 => "1440p (1.33x)",
            3 => "4K (2.0x)",
            _ => "Native (Auto)",
        }
    }

    pub const fn ui_render_res_ini(&self) -> &'static str {
        match self.ui_render_res_mode {
            1 => "1080p",
            2 => "1440p",
            3 => "4k",
            _ => "auto",
        }
    }

    /// Resolves the physical 16:9 UI canvas dimensions `(phys_w, phys_h)` for the active display
    /// resolution `(sc_w, sc_h)` and user `ui_render_res_mode` (`#40` Native DPI 1440p/4K!).
    /// - `0 = Native DPI (Auto)`: `>= 2160p -> 3840x2160`, `>= 1400p -> 2560x1440`, else `1920x1080`.
    /// - `1 = 1080p Classic`: `1920x1080`
    /// - `2 = 1440p Crisp`: `2560x1440`
    /// - `3 = 4K Ultra`: `3840x2160`
    #[inline]
    pub const fn resolve_target_canvas_dims(sc_w: u32, sc_h: u32, mode: u8) -> (usize, usize) {
        let _ = sc_w;
        match mode {
            1 => (1920, 1080),
            2 => (2560, 1440),
            3 => (3840, 2160),
            _ => {
                if sc_h >= 2160 {
                    (3840, 2160)
                } else if sc_h >= 1400 {
                    (2560, 1440)
                } else {
                    (1920, 1080)
                }
            }
        }
    }

    pub const fn crisp_4k_label(&self) -> &'static str {
        match self.crisp_4k_mode {
            1 => "Always ON",
            2 => "OFF",
            _ => "Auto (>1080p)",
        }
    }

    pub const fn crisp_4k_ini(&self) -> &'static str {
        match self.crisp_4k_mode {
            1 => "on",
            2 => "off",
            _ => "auto",
        }
    }

    fn parse_vk(v: &str) -> Option<u8> {
        let s = v.trim();
        if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
            return u8::from_str_radix(hex, 16).ok().filter(|&k| k != 0);
        }
        if let Ok(n) = s.parse::<u8>() {
            return (n != 0).then_some(n);
        }
        match s.to_ascii_uppercase().as_str() {
            "F1" => Some(0x70),
            "F2" => Some(0x71),
            "F3" => Some(0x72),
            "F4" => Some(0x73),
            "F5" => Some(0x74),
            "F6" => Some(0x75),
            "F7" => Some(0x76),
            "F8" => Some(0x77),
            "F9" => Some(0x78),
            "F10" => Some(0x79),
            "F11" => Some(0x7A),
            "F12" => Some(0x7B),
            "INS" | "INSERT" => Some(0x2D),
            "HOME" => Some(0x24),
            "END" => Some(0x23),
            "NUM*" | "MULTIPLY" | "NUMPAD*" => Some(0x6A),
            _ => None,
        }
    }

    pub fn load(dir: &Path) -> Self {
        let path = dir.join("karmaConfig.ini");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse_ini(&text)
    }

    pub fn parse_ini(text: &str) -> Self {
        let mut cfg = Self::default();
        let mut section = String::new();
        // Strip UTF-8 BOM (`\u{FEFF}`) written by Windows Notepad / PowerShell 5.1 `Set-Content -Encoding UTF8`
        // so `[settings]` on line 1 is never silently ignored!
        for raw in text.trim_start_matches('\u{FEFF}').lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = s.trim().to_ascii_lowercase();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            let b = || matches!(v, "1" | "true" | "True" | "TRUE");
            match (section.as_str(), k) {
                ("settings", "sync_with_config_at_intervals") => cfg.sync_with_config = b(),
                ("settings", "open_key") | ("settings", "startup_key") | ("", "open_key") | ("", "startup_key") => {
                    if let Some(vk) = Self::parse_vk(v) {
                        cfg.open_key_vk = vk;
                    }
                }
                ("settings", "waypoint_key") | ("settings", "teleport_waypoint_key") | ("controls", "waypoint_key") | ("", "waypoint_key") => {
                    let up = v.trim().to_ascii_uppercase();
                    if matches!(up.as_str(), "0" | "0X0" | "0X00" | "NONE" | "OFF" | "DISABLED" | "FALSE") {
                        cfg.waypoint_key_vk = 0;
                    } else if let Some(vk) = Self::parse_vk(v) {
                        cfg.waypoint_key_vk = vk;
                    }
                }
                ("settings", "menuPosX") => {
                    if let Ok(x) = v.parse::<f32>()
                        && x.is_finite()
                    {
                        cfg.menu_pos_x = x.clamp(-0.055, 0.72);
                    }
                }
                ("settings", "menuPosY") => {
                    if let Ok(y) = v.parse::<f32>()
                        && y.is_finite()
                    {
                        cfg.menu_pos_y = y.clamp(-0.065, 0.55);
                    }
                }
                ("settings", "Titlebox_Globe") => cfg.titlebox_globe = b(),
                ("settings", "centre_title") | ("settings", "center_title") => cfg.centre_title = b(),
                ("settings", "centre_options") | ("settings", "center_options") => cfg.centre_options = b(),
                ("settings", "centre_breaks") | ("settings", "center_breaks") => cfg.centre_breaks = b(),
                ("settings", "sounds") => cfg.sound_enabled = b(),
                ("settings", "button_instructions") => cfg.show_instructional = b(),
                ("settings", "rainbow_theme") => cfg.rainbow_mode = b(),
                ("settings", "display_fps") => cfg.display_fps = b(),
                ("settings", "display_telemetry") => cfg.display_telemetry = b(),
                ("settings", "display_clock") => cfg.display_clock = b(),
                ("settings", "display_xyzh") => cfg.display_xyzh = b(),
                // Never restore `cinematic_bars = true` across restarts so users never get stuck with black bars.
                ("settings", "cinematic_bars") => cfg.cinematic_bars = false,
                ("settings", "mouse_support") => cfg.mouse_support = b(),
                ("settings", "category_banners") => cfg.category_banners = b(),
                ("settings", "show_previews") => cfg.show_previews = b(),
                ("colours", "gradients") => cfg.gradients = b(),
                ("colours", "rainbow_mode") => cfg.rainbow_mode = b(),
                ("colours", "thin_line_over_footer") => cfg.thin_line_over_footer = b(),
                ("colours", "titlebox_R") => parse_u8(v, &mut cfg.titlebox.r),
                ("colours", "titlebox_G") => parse_u8(v, &mut cfg.titlebox.g),
                ("colours", "titlebox_B") => parse_u8(v, &mut cfg.titlebox.b),
                ("colours", "titlebox_A") => parse_u8(v, &mut cfg.titlebox.a),
                ("colours", "BG_R") => parse_u8(v, &mut cfg.bg.r),
                ("colours", "BG_G") => parse_u8(v, &mut cfg.bg.g),
                ("colours", "BG_B") => parse_u8(v, &mut cfg.bg.b),
                ("colours", "BG_A") => parse_u8(v, &mut cfg.bg.a),
                ("colours", "titletext_R") => parse_u8(v, &mut cfg.titletext.r),
                ("colours", "titletext_G") => parse_u8(v, &mut cfg.titletext.g),
                ("colours", "titletext_B") => parse_u8(v, &mut cfg.titletext.b),
                ("colours", "titletext_A") => parse_u8(v, &mut cfg.titletext.a),
                ("colours", "optiontext_R") => parse_u8(v, &mut cfg.optiontext.r),
                ("colours", "optiontext_G") => parse_u8(v, &mut cfg.optiontext.g),
                ("colours", "optiontext_B") => parse_u8(v, &mut cfg.optiontext.b),
                ("colours", "optiontext_A") => parse_u8(v, &mut cfg.optiontext.a),
                ("colours", "selectedtext_R") => parse_u8(v, &mut cfg.selectedtext.r),
                ("colours", "selectedtext_G") => parse_u8(v, &mut cfg.selectedtext.g),
                ("colours", "selectedtext_B") => parse_u8(v, &mut cfg.selectedtext.b),
                ("colours", "selectedtext_A") => parse_u8(v, &mut cfg.selectedtext.a),
                ("colours", "optionbreaks_R") => parse_u8(v, &mut cfg.optionbreaks.r),
                ("colours", "optionbreaks_G") => parse_u8(v, &mut cfg.optionbreaks.g),
                ("colours", "optionbreaks_B") => parse_u8(v, &mut cfg.optionbreaks.b),
                ("colours", "optionbreaks_A") => parse_u8(v, &mut cfg.optionbreaks.a),
                ("colours", "optioncount_R") => parse_u8(v, &mut cfg.optioncount.r),
                ("colours", "optioncount_G") => parse_u8(v, &mut cfg.optioncount.g),
                ("colours", "optioncount_B") => parse_u8(v, &mut cfg.optioncount.b),
                ("colours", "optioncount_A") => parse_u8(v, &mut cfg.optioncount.a),
                ("colours", "selectionhi_R") => parse_u8(v, &mut cfg.selectionhi.r),
                ("colours", "selectionhi_G") => parse_u8(v, &mut cfg.selectionhi.g),
                ("colours", "selectionhi_B") => parse_u8(v, &mut cfg.selectionhi.b),
                ("colours", "selectionhi_A") => parse_u8(v, &mut cfg.selectionhi.a),
                ("colours", "accent_R") => parse_u8(v, &mut cfg.accent.r),
                ("colours", "accent_G") => parse_u8(v, &mut cfg.accent.g),
                ("colours", "accent_B") => parse_u8(v, &mut cfg.accent.b),
                ("fonts", "title") => {
                    if let Ok(id) = v.parse::<u8>() {
                        cfg.font_title = MenuFont::from_id(id);
                    }
                }
                ("fonts", "options") => {
                    if let Ok(id) = v.parse::<u8>() {
                        cfg.font_options = MenuFont::from_id(id);
                    }
                }
                ("fonts", "selection") => {
                    if let Ok(id) = v.parse::<u8>() {
                        cfg.font_selection = MenuFont::from_id(id);
                    }
                }
                ("fonts", "breaks") => {
                    if let Ok(id) = v.parse::<u8>() {
                        cfg.font_breaks = MenuFont::from_id(id);
                    }
                }
                ("fonts", "custom_font_path")
                | ("display", "custom_font_path")
                | ("settings", "custom_font_path")
                | ("", "custom_font_path") => {
                    cfg.custom_font_path = sanitize_custom_font_path(v);
                }
                ("audio", "enabled") => cfg.sound_enabled = b(),
                ("audio", "classic_cues") => cfg.classic_cues = b(),
                ("audio", "volume") => {
                    if let Ok(vol) = v.parse::<u32>() {
                        cfg.sound_volume = vol.min(100);
                    }
                }
                ("hud", "display_fps") => cfg.display_fps = b(),
                ("hud", "display_telemetry") => cfg.display_telemetry = b(),
                ("hud", "display_clock") => cfg.display_clock = b(),
                ("hud", "display_analogue_clock") => cfg.display_analogue_clock = b(),
                ("hud", "display_speedo") => cfg.display_speedo = b(),
                ("hud", "speedo_kph") => cfg.speedo_kph = b(),
                ("hud", "display_compass") => cfg.display_compass = b(),
                ("hud", "display_xyzh") => cfg.display_xyzh = b(),
                ("settings", "keep_spawned_vehicles") => cfg.keep_spawned_vehicles = b(),
                ("settings", "spawn_inside_vehicle") => cfg.spawn_inside_vehicle = b(),
                ("hud", "clock_24h") => cfg.clock_24h = b(),
                // Never restore `cinematic_bars = true` across restarts so users never get stuck with black bars.
                ("hud", "cinematic_bars") => cfg.cinematic_bars = false,
                ("hud", "crosshair_style") => {
                    if let Ok(idx) = v.parse::<usize>() {
                        cfg.crosshair_style = idx.min(4);
                    }
                }
                ("hud", "show_notifications") => cfg.show_notifications = b(),
                ("hud", "startup_toast")
                | ("settings", "startup_toast")
                | ("", "startup_toast") => cfg.startup_toast = b(),
                ("hud", "show_instructional") => cfg.show_instructional = b(),
                ("hud", "show_description_bar") => cfg.show_description_bar = b(),
                ("hud", "uptime_badge") => cfg.uptime_badge = b(),
                ("hud", "big_minimap") | ("settings", "big_minimap") => cfg.big_minimap = b(),
                ("hud", "radar_zoom_scale") | ("settings", "radar_zoom_scale") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.radar_zoom_scale = val.clamp(0.25, 4.0);
                    }
                }
                ("settings", "quick_hotkeys") => cfg.quick_hotkeys = b(),
                ("freecam", "forward") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_fwd_vk = vk; },
                ("freecam", "backward") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_back_vk = vk; },
                ("freecam", "left") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_left_vk = vk; },
                ("freecam", "right") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_right_vk = vk; },
                ("freecam", "up") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_up_vk = vk; },
                ("freecam", "down") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_down_vk = vk; },
                ("freecam", "turbo") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_turbo_vk = vk; },
                ("freecam", "toggle") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_toggle_vk = vk; },
                ("freecam", "slow") | ("camera", "freecam_slow_vk") => {
                    if let Some(vk) = parse_vk_any(v) {
                        cfg.freecam_slow_vk = vk;
                    }
                }
                ("freecam", "detached_cam_hotkey")
                | ("freecam", "detached_cam_hotkey_vk")
                | ("freecam", "spooner_hotkey")
                | ("freecam", "f9_hotkey")
                | ("camera", "detached_cam_hotkey")
                | ("camera", "detached_cam_hotkey_vk")
                | ("camera", "spooner_hotkey")
                | ("camera", "f9_hotkey")
                | ("settings", "detached_cam_hotkey")
                | ("settings", "detached_cam_hotkey_vk")
                | ("settings", "spooner_hotkey")
                | ("settings", "f9_hotkey")
                | ("controls", "detached_cam_hotkey")
                | ("controls", "detached_cam_hotkey_vk")
                | ("controls", "spooner_hotkey")
                | ("controls", "f9_hotkey")
                | ("spooner", "detached_cam_hotkey")
                | ("spooner", "detached_cam_hotkey_vk")
                | ("spooner", "spooner_hotkey")
                | ("spooner", "f9_hotkey")
                | ("keybinds", "detached_cam_hotkey")
                | ("keybinds", "detached_cam_hotkey_vk")
                | ("keybinds", "spooner_hotkey")
                | ("keybinds", "f9_hotkey")
                | ("", "detached_cam_hotkey")
                | ("", "detached_cam_hotkey_vk")
                | ("", "spooner_hotkey")
                | ("", "f9_hotkey") => {
                    let t = v.trim().to_ascii_uppercase();
                    if matches!(
                        t.as_str(),
                        "NONE" | "OFF" | "0" | "0X0" | "0X00" | "DISABLED" | "UNBOUND" | "FALSE"
                    ) {
                        cfg.detached_cam_hotkey_vk = 0;
                    } else if let Some(vk) = parse_vk_any(v) {
                        cfg.detached_cam_hotkey_vk = vk;
                    }
                }
                ("freecam", "auto_hide_hud") | ("camera", "freecam_auto_hide_hud") => {
                    cfg.freecam_auto_hide_hud = b();
                }
                ("freecam", "qe_ud")
                | ("freecam", "detached_cam_qe_ud")
                | ("camera", "detached_cam_qe_ud") => {
                    cfg.detached_cam_qe_ud = b();
                }
                ("freecam", "pad_combo")
                | ("freecam", "detached_cam_pad_combo")
                | ("camera", "detached_cam_pad_combo")
                | ("controls", "detached_cam_pad_combo") => {
                    let lv = v.trim().to_ascii_lowercase().replace([' ', '-'], "");
                    cfg.detached_cam_pad_combo = match lv.as_str() {
                        "0" | "off" | "none" | "disabled" => 0,
                        "1" | "rb_left" | "rb+left" | "rb+dpadleft" | "r1_left" | "r1+left" => 1,
                        "2" | "rb_right" | "rb+right" | "rb+dpadright" | "r1_right" | "r1+right" => 2,
                        "3" | "lb_right" | "lb+right" | "lb+dpadright" | "l1_right" | "l1+right" => 3,
                        _ => lv
                            .parse::<u8>()
                            .map(|n| n.min(3))
                            .unwrap_or(cfg.detached_cam_pad_combo),
                    };
                }
                ("freecam", "f9_mode")
                | ("camera", "f9_mode")
                | ("spooner", "f9_mode")
                | ("settings", "f9_mode") => {
                    let lv = v.trim().to_ascii_lowercase().replace([' ', '-'], "_");
                    cfg.f9_mode = match lv.as_str() {
                        "0" | "spooner" | "object_spooner" | "classic" => 0,
                        "1" | "freecam" | "cinematic" | "cinematic_freecam" | "photo" => 1,
                        _ => lv.parse::<u8>().map(|n| n.min(1)).unwrap_or(cfg.f9_mode),
                    };
                }
                ("settings", "proxy_log_enabled")
                | ("settings", "proxy_log")
                | ("debug", "proxy_log_enabled")
                | ("", "proxy_log_enabled") => cfg.proxy_log_enabled = b(),
                ("settings", "modern_ui")
                | ("colours", "modern_ui")
                | ("", "modern_ui") => cfg.modern_ui = b(),
                ("world", "disable_all_npcs")
                | ("population", "disable_all_npcs")
                | ("settings", "disable_all_npcs")
                | ("", "disable_all_npcs") => cfg.disable_all_npcs = b(),
                ("world", "disable_all_traffic")
                | ("population", "disable_all_traffic")
                | ("settings", "disable_all_traffic")
                | ("", "disable_all_traffic") => cfg.disable_all_traffic = b(),
                ("world", "ped_density")
                | ("population", "ped_density")
                | ("settings", "ped_density")
                | ("", "ped_density") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.ped_density = val.clamp(0.0, 3.0);
                    }
                }
                ("world", "veh_density")
                | ("population", "veh_density")
                | ("settings", "veh_density")
                | ("", "veh_density") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.veh_density = val.clamp(0.0, 3.0);
                    }
                }
                ("world", "snow_coverage") | ("settings", "snow_coverage") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.snow_coverage = val.clamp(0.0, 1.0);
                    }
                }
                ("weapons", "gravity_gun_dist") | ("settings", "gravity_gun_dist") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.gravity_gun_dist = val.clamp(4.0, 25.0);
                    }
                }
                ("weapons", "gravity_gun_force") | ("settings", "gravity_gun_force") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.gravity_gun_force = val.clamp(25.0, 150.0);
                    }
                }
                ("weapons", "gravity_gun_include_props")
                | ("settings", "gravity_gun_include_props") => {
                    cfg.gravity_gun_include_props = b();
                }
                ("weapons", "car_launch_speed") | ("settings", "car_launch_speed") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.car_launch_speed = val.clamp(40.0, 150.0);
                    }
                }
                ("weapons", "car_launch_random") | ("settings", "car_launch_random") => {
                    cfg.car_launch_random = b();
                }
                ("weapons", "no_recoil_perfect_acc")
                | ("gameplay", "no_recoil_perfect_acc")
                | ("settings", "no_recoil_perfect_acc") => {
                    cfg.no_recoil_perfect_acc = b();
                }
                ("weapons", "dismember_filter_mode")
                | ("gameplay", "dismember_filter_mode")
                | ("settings", "dismember_filter_mode") => {
                    match v.trim().to_ascii_lowercase().as_str() {
                        "0" | "all" => cfg.dismember_filter_mode = 0,
                        "1" | "heavy" | "heavy_shotguns" => cfg.dismember_filter_mode = 1,
                        "2" | "limbs" | "no_head" => cfg.dismember_filter_mode = 2,
                        other => {
                            if let Ok(m) = other.parse::<u8>() {
                                cfg.dismember_filter_mode = m.min(2);
                            }
                        }
                    }
                }
                ("player", "permanent_skin_enabled")
                | ("settings", "permanent_skin_enabled") => {
                    cfg.permanent_skin_enabled = b();
                }
                ("player", "permanent_skin_hash64") | ("settings", "permanent_skin_hash64") => {
                    let s = v.trim();
                    let parsed = if let Some(hex) =
                        s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
                    {
                        u64::from_str_radix(hex, 16).ok()
                    } else {
                        s.parse::<u64>().ok()
                    };
                    if let Some(h) = parsed {
                        cfg.permanent_skin_hash64 = h;
                    }
                }
                ("player", "separate_protag_body_profiles")
                | ("settings", "separate_protag_body_profiles") => {
                    cfg.separate_protag_body_profiles = b();
                }
                ("player", "lock_custom_grooming")
                | ("gameplay", "lock_custom_grooming")
                | ("settings", "lock_custom_grooming") => {
                    cfg.lock_custom_grooming = b();
                }
                ("player", "disable_hunger_tiredness")
                | ("gameplay", "disable_hunger_tiredness")
                | ("settings", "disable_hunger_tiredness") => {
                    cfg.disable_hunger_tiredness = b();
                }
                ("player", "strip_npc_gender_filter")
                | ("world", "strip_npc_gender_filter")
                | ("gameplay", "strip_npc_gender_filter")
                | ("settings", "strip_npc_gender_filter") => {
                    cfg.strip_npc_gender_filter = match v.trim().to_ascii_lowercase().as_str() {
                        "1" | "f" | "female" | "female_only" => 1,
                        "2" | "m" | "male" | "male_only" => 2,
                        raw => raw.parse::<u8>().map(|n| n.min(2)).unwrap_or(0),
                    };
                }
                ("weapons", "hide_back_weapons")
                | ("gameplay", "hide_back_weapons")
                | ("settings", "hide_back_weapons") => {
                    cfg.hide_back_weapons = b();
                }
                ("weapons", "all_weapons_driveby")
                | ("gameplay", "all_weapons_driveby")
                | ("settings", "all_weapons_driveby") => {
                    cfg.all_weapons_driveby = b();
                }
                ("player", pk) if pk.starts_with("body_profile_") => {
                    if let Some(rest) = pk.strip_prefix("body_profile_") {
                        for (idx, &slug) in BODY_PROFILE_SLUGS.iter().enumerate() {
                            if let Some(field) = rest.strip_prefix(slug).and_then(|r| r.strip_prefix('_')) {
                                let slot = &mut cfg.body_profiles[idx];
                                match field {
                                    "height_cm" => {
                                        if let Ok(cm) = v.trim().parse::<u32>() {
                                            slot.height_cm = sanitize_body_height_cm(cm);
                                        }
                                    }
                                    "fat" => {
                                        if let Ok(val) = v.trim().parse::<f32>() && val.is_finite() {
                                            slot.fat = val.clamp(-1.0, 1.0);
                                        }
                                    }
                                    "muscle" => {
                                        if let Ok(val) = v.trim().parse::<f32>() && val.is_finite() {
                                            slot.muscle = val.clamp(-0.5, 1.0);
                                        }
                                    }
                                    "muscle_def" => {
                                        if let Ok(val) = v.trim().parse::<f32>() && val.is_finite() {
                                            slot.muscle_def = val.clamp(0.0, 1.5);
                                        }
                                    }
                                    "scale" => {
                                        if let Ok(val) = v.trim().parse::<f32>() && val.is_finite() {
                                            slot.scale = val.clamp(0.50, 2.00);
                                        }
                                    }
                                    _ => {}
                                }
                                break;
                            }
                        }
                    }
                }
                ("vehicle", "disable_clone_key") | ("settings", "disable_clone_key") => {
                    cfg.disable_clone_key = b();
                }
                ("vehicle", "infinite_fuel")
                | ("gameplay", "infinite_fuel")
                | ("settings", "infinite_fuel") => {
                    cfg.infinite_fuel = b();
                }
                ("vehicle", "infinite_nitro")
                | ("vehicle", "veh_infinite_nitro")
                | ("gameplay", "infinite_nitro")
                | ("settings", "infinite_nitro") => {
                    cfg.veh_infinite_nitro = b();
                }
                ("vehicle", "manual_trans_pad_toggle")
                | ("gameplay", "manual_trans_pad_toggle")
                | ("controls", "manual_trans_pad_toggle")
                | ("settings", "manual_trans_pad_toggle") => {
                    cfg.manual_trans_pad_toggle = b();
                }
                ("plugins", "enabled")
                | ("plugins", "plugins_enabled")
                | ("settings", "plugins_enabled")
                | ("", "plugins_enabled") => {
                    cfg.plugins_enabled = b();
                }
                ("controls", "controller_glyphs")
                | ("settings", "controller_glyphs")
                | ("", "controller_glyphs") => {
                    cfg.controller_glyphs = match v.trim().to_ascii_lowercase().as_str() {
                        "1" | "xbox" | "xinput" => 1,
                        "2" | "playstation" | "ps" | "ps4" | "ps5" | "dualsense" => 2,
                        _ => 0,
                    };
                }
                ("startup_preset", "auto_apply")
                | ("settings", "startup_preset_auto_apply")
                | ("", "startup_preset_auto_apply") => {
                    cfg.startup_preset_auto_apply = b();
                }
                ("ui", "language") | ("settings", "language") | ("", "language") => {
                    let lang: String = v
                        .trim()
                        .chars()
                        .filter(|c| !c.is_control())
                        .collect();
                    if !lang.is_empty() && lang.len() <= 24 {
                        cfg.language = lang;
                    }
                }
                ("gameplay", "keep_weapons_on_model_change")
                | ("settings", "keep_weapons_on_model_change")
                | ("", "keep_weapons_on_model_change") => {
                    cfg.keep_weapons_on_model_change = b();
                }
                ("world", "reveal_full_map")
                | ("settings", "reveal_full_map")
                | ("", "reveal_full_map") => {
                    cfg.reveal_full_map = b();
                }
                ("gameplay", "npc_animal_attack_hotkey")
                | ("settings", "npc_animal_attack_hotkey") => {
                    cfg.npc_animal_attack_hotkey = b();
                }
                ("gameplay", "animal_jump") | ("settings", "animal_jump") => {
                    cfg.animal_jump = b();
                }
                ("gameplay", "r3_random_voice") | ("settings", "r3_random_voice") => {
                    cfg.r3_random_voice = b();
                }
                ("gameplay", "no_hit_reactions")
                | ("player", "no_hit_reactions")
                | ("settings", "no_hit_reactions") => {
                    cfg.no_hit_reactions = b();
                }
                ("settings", "block_all_game_input_while_open")
                | ("gameplay", "block_all_game_input_while_open")
                | ("controls", "block_all_game_input_while_open")
                | ("", "block_all_game_input_while_open")
                | ("settings", "block_all_game_input")
                | ("gameplay", "block_all_game_input")
                | ("controls", "block_all_game_input")
                | ("", "block_all_game_input") => {
                    cfg.block_all_game_input_while_open = b();
                }
                ("controls", "pad_open_combo_enabled")
                | ("settings", "pad_open_combo_enabled")
                | ("", "pad_open_combo_enabled") => {
                    cfg.pad_open_combo_enabled = b();
                }
                ("controls", "pad_open_combo_mask")
                | ("settings", "pad_open_combo_mask")
                | ("", "pad_open_combo_mask") => {
                    let s = v.trim();
                    let parsed = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        s.parse::<u32>().ok()
                    };
                    if let Some(m) = parsed {
                        cfg.pad_open_combo_mask = sanitize_pad_open_combo_mask(m);
                    }
                }
                ("controls", "pad_open_combo_trigger")
                | ("settings", "pad_open_combo_trigger")
                | ("", "pad_open_combo_trigger") => {
                    let s = v.trim();
                    let parsed = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        s.parse::<u32>().ok()
                    };
                    if let Some(t) = parsed {
                        cfg.pad_open_combo_trigger = t & PAD_OPEN_COMBO_VALID_BITS;
                    }
                }
                ("gameplay", "custom_cash_cap")
                | ("player", "custom_cash_cap")
                | ("cheats", "custom_cash_cap")
                | ("", "custom_cash_cap") => {
                    if let Ok(val) = v.trim().replace(',', "").parse::<i64>() {
                        cfg.custom_cash_cap = val.clamp(CUSTOM_CASH_CAP_MIN, CUSTOM_CASH_CAP_MAX);
                    }
                }
                ("gameplay", "custom_savings_cap")
                | ("player", "custom_savings_cap")
                | ("", "custom_savings_cap") => {
                    let clean = v.trim().replace(',', "");
                    if clean == "0" || clean.eq_ignore_ascii_case("auto") || clean.eq_ignore_ascii_case("follow") {
                        cfg.custom_savings_cap = 0;
                    } else if let Ok(val) = clean.parse::<i64>() {
                        cfg.custom_savings_cap = if val <= 0 {
                            0
                        } else {
                            val.clamp(CUSTOM_CASH_CAP_MIN, CUSTOM_CASH_CAP_MAX)
                        };
                    }
                }
                ("gameplay", "keep_custom_cash_caps")
                | ("player", "keep_custom_cash_caps")
                | ("", "keep_custom_cash_caps") => {
                    cfg.keep_custom_cash_caps = b();
                }
                ("gameplay", "disable_cinematic_slowmo")
                | ("settings", "disable_cinematic_slowmo")
                | ("", "disable_cinematic_slowmo") => {
                    cfg.disable_cinematic_slowmo = b();
                }
                ("camera", "freecam_mouse_look")
                | ("freecam", "mouse_look")
                | ("settings", "freecam_mouse_look") => {
                    cfg.freecam_mouse_look = b();
                }
                ("camera", "freecam_mouse_sens")
                | ("freecam", "mouse_sens")
                | ("settings", "freecam_mouse_sens") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.freecam_mouse_sens = val.clamp(0.2, 3.0);
                    }
                }
                ("camera", "disable_veh_cam_autocenter")
                | ("vehicle", "disable_veh_cam_autocenter")
                | ("settings", "disable_veh_cam_autocenter")
                | ("", "disable_veh_cam_autocenter") => {
                    cfg.disable_veh_cam_autocenter = b();
                }
                ("gameplay", "god_keep_dirt_blood") | ("player", "god_keep_dirt_blood") => {
                    cfg.god_keep_dirt_blood = b();
                }
                ("gameplay", "hold_crouch_prone") | ("player", "hold_crouch_prone") => {
                    cfg.hold_crouch_prone = b();
                }
                ("gameplay", "telekinesis_unarmed_lt") | ("player", "telekinesis_unarmed_lt") => {
                    cfg.telekinesis_unarmed_lt = b();
                }
                ("gameplay", "carry_dismembered_corpses")
                | ("player", "carry_dismembered_corpses")
                | ("settings", "carry_dismembered_corpses") => {
                    cfg.carry_dismembered_corpses = b();
                }
                ("gameplay", "npc_health_mult") | ("world", "npc_health_mult") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.npc_health_mult = val.clamp(1.0, 10.0);
                    }
                }
                ("keybinds", kb) => {
                    if let Some(idx) = CUSTOM_KEYBIND_INI_KEYS.iter().position(|&k| k == kb)
                        && let Some(vk) = parse_vk_any(v)
                    {
                        cfg.custom_binds[idx] = vk;
                    }
                }
                ("coop", "player_name") => {
                    let n: String = v
                        .trim()
                        .chars()
                        .filter(|c| !c.is_control())
                        .collect();
                    if !n.is_empty() && n.len() <= 24 {
                        cfg.coop_player_name = n;
                    }
                }
                ("coop", "player_uid") | ("settings", "coop_player_uid") => {
                    let uid = sanitize_coop_player_uid(v);
                    if !uid.is_empty() {
                        cfg.coop_player_uid = uid;
                    }
                }
                ("coop", "last_peer") => {
                    let p: String = v
                        .trim()
                        .chars()
                        .filter(|c| !c.is_control())
                        .collect();
                    if !p.is_empty() && p.len() <= 96 {
                        cfg.coop_last_peer = p;
                    }
                }
                ("coop", "port") => {
                    if let Ok(port) = v.trim().parse::<u16>()
                        && port >= 1024
                    {
                        cfg.coop_port = port;
                    }
                }
                ("coop", "relay_addr") => {
                    let r: String = v
                        .trim()
                        .chars()
                        .filter(|c| !c.is_control())
                        .collect();
                    if !r.is_empty() && r.len() <= 96 {
                        cfg.coop_relay_addr = r;
                    }
                }
                ("coop", "auto_tp_host") => {
                    cfg.coop_auto_tp_host = b();
                }
                ("coop", "accept_summons") | ("settings", "coop_accept_summons") => {
                    cfg.coop_accept_summons = b();
                }
                ("coop", "friendly_fire") => {
                    cfg.coop_friendly_fire = b();
                }
                ("coop", "story_sync") => {
                    cfg.coop_story_sync = b();
                }
                ("coop", "show_compass") => {
                    cfg.coop_show_compass = b();
                }
                ("coop", "show_chat") => {
                    cfg.coop_show_chat = b();
                }
                ("coop", "show_session_bar") | ("settings", "coop_show_session_bar") => {
                    cfg.coop_show_session_bar = b();
                }
                ("coop", "show_minimap_blips") | ("settings", "coop_show_minimap_blips") => {
                    cfg.coop_show_minimap_blips = b();
                }
                ("coop", "show_killfeed") | ("settings", "coop_show_killfeed") => {
                    cfg.coop_show_killfeed = b();
                }
                ("coop", "lobby_public") | ("settings", "coop_lobby_public") => {
                    cfg.coop_lobby_public = b();
                }
                ("coop", "lobby_name") | ("settings", "coop_lobby_name") => {
                    let clean: String = v
                        .trim()
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(24)
                        .collect();
                    if !clean.is_empty() {
                        cfg.coop_lobby_name = clean;
                    }
                }
                ("coop", "room_password") | ("settings", "coop_room_password") => {
                    cfg.coop_room_password = sanitize_coop_room_password(v);
                }
                ("coop", "lobby_max_players") | ("settings", "coop_lobby_max_players") => {
                    if let Ok(m) = v.trim().parse::<u8>() {
                        cfg.coop_lobby_max_players = m.clamp(2, 16);
                    }
                }
                ("coop", "story_party_size") | ("settings", "coop_story_party_size") => {
                    let clean = v.trim().to_ascii_lowercase();
                    if clean.starts_with("4") || clean.contains("squad") {
                        cfg.coop_story_party_size = 4;
                    } else if clean.starts_with("2") || clean.contains("duo") {
                        cfg.coop_story_party_size = 2;
                    } else if let Ok(m) = clean.parse::<u8>() {
                        cfg.coop_story_party_size = if m >= 4 { 4 } else { 2 };
                    }
                }
                ("coop", "fair_play")
                | ("coop", "fair_play_no_godmode")
                | ("settings", "coop_fair_play") => {
                    cfg.coop_fair_play = b();
                }
                ("coop", "coop_relay_region")
                | ("coop", "relay_region")
                | ("settings", "coop_relay_region") => {
                    let clean = v.trim().to_ascii_lowercase();
                    if matches!(
                        clean.as_str(),
                        "auto"
                            | "us-east"
                            | "eu-central"
                            | "sa"
                            | "ap-east"
                            | "custom"
                            | "local-lan"
                            | "lan"
                    ) {
                        cfg.coop_relay_region = if clean == "lan" {
                            "local-lan".to_owned()
                        } else {
                            clean
                        };
                    }
                }
                ("coop", "coop_story_sync_wanted")
                | ("coop", "story_sync_wanted")
                | ("settings", "coop_story_sync_wanted") => {
                    cfg.coop_story_sync_wanted = b();
                }
                ("coop", "recent_relays")
                | ("coop", "coop_recent_relays")
                | ("settings", "coop_recent_relays") => {
                    let mut list: Vec<String> = Vec::new();
                    for raw_ep in v.split(',') {
                        let clean: String = raw_ep
                            .trim()
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(96)
                            .collect();
                        if !clean.is_empty()
                            && !list.iter().any(|x| x.eq_ignore_ascii_case(&clean))
                        {
                            list.push(clean);
                            if list.len() >= 5 {
                                break;
                            }
                        }
                    }
                    cfg.coop_recent_relays = list;
                }
                ("camera", "fp_blend_speed") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.fp_blend_speed = val.clamp(2.0, 25.0);
                    }
                }
                ("camera", "veh_cam_shift_enabled") => {
                    cfg.veh_cam_shift_enabled = b();
                }
                ("camera", "veh_cam_brake_shift") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.veh_cam_brake_shift = val.clamp(0.0, 0.45);
                    }
                }
                ("camera", "veh_cam_accel_shift") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.veh_cam_accel_shift = val.clamp(-0.45, 0.45);
                    }
                }
                ("camera", "veh_cam_shift_damping") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.veh_cam_shift_damping = val.clamp(0.25, 2.50);
                    }
                }
                ("camera", "veh_cam_shift_3p") => {
                    cfg.veh_cam_shift_3p = b();
                }
                ("camera", "first_person_in_vehicle_only")
                | ("settings", "first_person_in_vehicle_only") => {
                    cfg.first_person_in_vehicle_only = b();
                }
                ("camera", "native_fp_fov_deg")
                | ("camera", "native_fp_fov")
                | ("settings", "native_fp_fov_deg") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.native_fp_fov_deg = if val <= 1.0 {
                            0.0
                        } else {
                            val.clamp(45.0, 115.0)
                        };
                    }
                }
                ("camera", "fp_pad_toggle")
                | ("controls", "fp_pad_toggle")
                | ("settings", "fp_pad_toggle") => {
                    cfg.fp_pad_toggle = b();
                }
                ("camera", "fp_body_mode") | ("settings", "fp_body_mode") => {
                    let lv = v.trim().to_ascii_lowercase();
                    cfg.fp_body_mode = match lv.as_str() {
                        "0" | "head" | "head_only" | "real_body" => 0,
                        "1" | "whole" | "hide" | "hide_whole" => 1,
                        "2" | "full" | "show" | "none" => 2,
                        _ => lv.parse::<u8>().map(|n| n.min(2)).unwrap_or(cfg.fp_body_mode),
                    };
                }
                ("camera", "fp_hide_ped") | ("settings", "fp_hide_ped") => {
                    // Backward-compatible legacy bool: `true` -> Head Only (0), `false` -> Show Full Body (2).
                    cfg.fp_body_mode = if b() { 0 } else { 2 };
                }
                ("camera", "speedo_in_fp") => {
                    cfg.speedo_in_fp = b();
                }
                ("camera", "wardrobe_preview_cam")
                | ("player", "wardrobe_preview_cam")
                | ("settings", "wardrobe_preview_cam") => {
                    cfg.wardrobe_preview_cam = b();
                }
                ("camera", "disable_vignette")
                | ("visuals", "disable_vignette")
                | ("settings", "disable_vignette") => {
                    cfg.disable_vignette = b();
                }
                ("camera", "disable_dof")
                | ("visuals", "disable_dof")
                | ("settings", "disable_dof") => {
                    cfg.disable_dof = b();
                }
                ("camera", "disable_lens_flare")
                | ("visuals", "disable_lens_flare")
                | ("vision", "disable_lens_flare")
                | ("settings", "disable_lens_flare") => {
                    cfg.disable_lens_flare = b();
                }
                ("camera", "tp_cam_enabled") => {
                    cfg.tp_cam_enabled = b();
                }
                ("camera", "tp_cam_offset_x") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.tp_cam_offset_x = val.clamp(-2.5, 2.5);
                    }
                }
                ("camera", "tp_cam_offset_y") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.tp_cam_offset_y = val.clamp(-3.0, 5.0);
                    }
                }
                ("camera", "tp_cam_offset_z") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.tp_cam_offset_z = val.clamp(-1.5, 2.5);
                    }
                }
                ("camera", "tp_cam_auto_pause_aim_scope") => {
                    cfg.tp_cam_auto_pause_aim_scope = b();
                }
                ("camera", "third_person_fov") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.third_person_fov = if val <= 1.0 { 0.0 } else { val.clamp(20.0, 115.0) };
                    }
                }
                ("persistent", "god_mode") => {
                    cfg.persistent.god_mode = b();
                }
                ("persistent", "never_wanted") => {
                    cfg.persistent.never_wanted = b();
                }
                ("persistent", "infinite_ammo") => {
                    cfg.persistent.infinite_ammo = b();
                }
                ("persistent", "no_reload") => {
                    cfg.persistent.no_reload = b();
                }
                ("persistent", "auto_fix_vehicle") => {
                    cfg.persistent.auto_fix_vehicle = b();
                }
                ("persistent", "vehicle_invincible") => {
                    cfg.persistent.vehicle_invincible = b();
                }
                ("persistent", "super_jump") => {
                    cfg.persistent.super_jump = b();
                }
                ("persistent", "super_run") => {
                    cfg.persistent.super_run = b();
                }
                ("persistent", "infinite_stamina") => {
                    cfg.persistent.infinite_stamina = b();
                }
                ("persistent", "hurt_protected_npcs") => {
                    cfg.persistent.hurt_protected_npcs = b();
                }
                ("persistent", "weapons_anywhere") => {
                    cfg.persistent.weapons_anywhere = b();
                }
                ("persistent", "multi_dismember") => {
                    cfg.persistent.multi_dismember = b();
                }
                ("persistent", "custom_tp_cam") => {
                    cfg.persistent.custom_tp_cam = b();
                }
                ("persistent", "third_person_fov") => {
                    cfg.persistent.third_person_fov = b();
                }
                ("persistent", "no_gym_cooldown") => {
                    cfg.persistent.no_gym_cooldown = b();
                }
                ("persistent", "prevent_shop_lockdown") => {
                    cfg.persistent.prevent_shop_lockdown = b();
                }
                ("persistent", "partner_god_mode") => {
                    cfg.persistent.partner_god_mode = b();
                }
                ("camera", "disable_afk_cam") => {
                    cfg.disable_afk_cam = b();
                }
                ("camera", ck) => {
                    let parsed_f = v.parse::<f32>().ok().filter(|x| x.is_finite());
                    if let Some(val) = parsed_f {
                        let (is_custom, rest) = if let Some(r) = ck.strip_prefix("native_fp_") {
                            (false, Some(r))
                        } else if let Some(r) = ck.strip_prefix("custom_fp_") {
                            (true, Some(r))
                        } else {
                            (false, None)
                        };
                        if let Some(rest) = rest
                            && let Some((slug, field)) = rest.rsplit_once('_')
                            && let Some(idx) = FP_SCENARIO_INI_SLUGS.iter().position(|&s| s == slug)
                        {
                            let slot = if is_custom {
                                &mut cfg.custom_fp_profiles[idx]
                            } else {
                                &mut cfg.native_fp_profiles[idx]
                            };
                            match field {
                                "x" => slot.off_x = val.clamp(-0.60, 0.60),
                                "y" => slot.off_y = val.clamp(-0.60, 0.85),
                                "z" => slot.off_z = val.clamp(-0.50, 1.35),
                                "fov" => {
                                    slot.fov = if val <= 1.0 { 0.0 } else { val.clamp(20.0, 120.0) };
                                }
                                _ => {}
                            }
                        }
                    }
                }
                ("display", "menu_scale") | ("settings", "menu_scale") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.menu_scale = val.clamp(0.75, 1.40);
                    }
                }
                ("display", "ui_render_res_mode") | ("settings", "ui_render_res_mode") => {
                    cfg.ui_render_res_mode = match v.trim().to_ascii_lowercase().as_str() {
                        "1" | "1080" | "1080p" | "classic" => 1,
                        "2" | "1440" | "1440p" | "qhd" => 2,
                        "3" | "2160" | "2160p" | "4k" | "uhd" => 3,
                        _ => 0,
                    };
                }
                ("display", "crisp_4k_mode") | ("settings", "crisp_4k_mode") => {
                    cfg.crisp_4k_mode = match v.trim().to_ascii_lowercase().as_str() {
                        "1" | "on" | "always" | "true" => 1,
                        "2" | "off" | "false" => 2,
                        _ => 0,
                    };
                }
                ("display", "aspect_safe_ui") | ("settings", "aspect_safe_ui") => {
                    cfg.aspect_safe_ui = b();
                }
                ("display", "hdr_ui_nits") | ("settings", "hdr_ui_nits") => {
                    if let Ok(val) = v.trim().parse::<u16>() {
                        cfg.hdr_ui_nits = val.clamp(100, 400);
                    }
                }
                ("display", "custom_header_path")
                | ("headers", "custom_header_path")
                | ("settings", "custom_header_path")
                | ("", "custom_header_path") => {
                    cfg.custom_header_path = sanitize_custom_header_path(v);
                }
                ("controls", "controller_support") | ("settings", "controller_support") => {
                    cfg.controller_support = b();
                }
                ("controls", "controller_passthrough_while_open")
                | ("settings", "controller_passthrough_while_open") => {
                    cfg.controller_passthrough_while_open = b();
                }
                ("controls", "disable_pad_shortcuts")
                | ("settings", "disable_pad_shortcuts")
                | ("", "disable_pad_shortcuts") => {
                    cfg.disable_pad_shortcuts = b();
                }
                ("controls", "waypoint_pad_combo")
                | ("settings", "waypoint_pad_combo")
                | ("teleport", "waypoint_pad_combo")
                | ("", "waypoint_pad_combo") => {
                    let lv = v.trim().to_ascii_lowercase().replace([' ', '-'], "");
                    cfg.waypoint_pad_combo = match lv.as_str() {
                        "0" | "off" | "none" | "disabled" => 0,
                        "1" | "rb_up" | "rb+up" | "rb+dpadup" | "r1_up" | "r1+up" => 1,
                        "2" | "lb_down" | "lb+down" | "lb+dpaddown" | "l1_down" | "l1+down" => 2,
                        "3" | "rb_down" | "rb+down" | "rb+dpaddown" | "r1_down" | "r1+down" => 3,
                        _ => lv
                            .parse::<u8>()
                            .map(|n| n.min(3))
                            .unwrap_or(cfg.waypoint_pad_combo),
                    };
                }
                ("settings", "remember_last_menu")
                | ("ui", "remember_last_menu")
                | ("settings", "remember_menu_page")
                | ("ui", "remember_menu_page") => {
                    cfg.remember_last_menu = b();
                }
                ("hud", "speedo_in_vehicle_only") | ("settings", "speedo_in_vehicle_only") => {
                    cfg.speedo_in_vehicle_only = b();
                }
                ("hud", "speedo_in_fp") | ("settings", "speedo_in_fp") => {
                    cfg.speedo_in_fp = b();
                }
                ("world", "auto_weather_cycle") | ("settings", "auto_weather_cycle") => {
                    cfg.auto_weather_cycle = b();
                }
                ("world", "auto_weather_interval_secs")
                | ("settings", "auto_weather_interval_secs") => {
                    if let Ok(secs) = v.trim().parse::<u32>() {
                        cfg.auto_weather_interval_secs = secs.clamp(30, 3600);
                    }
                }
                ("settings", "auto_claim_spawned_vehicle")
                | ("vehicle", "auto_claim_spawned_vehicle") => {
                    cfg.auto_claim_spawned_vehicle = b();
                }
                ("coop", "npc_sync_cap") | ("settings", "coop_npc_sync_cap") => {
                    if let Ok(cap) = v.trim().parse::<u8>() {
                        cfg.coop_npc_sync_cap = cap.min(COOP_SYNC_CAP_MAX);
                    }
                }
                ("coop", "veh_sync_cap") | ("settings", "coop_veh_sync_cap") => {
                    if let Ok(cap) = v.trim().parse::<u8>() {
                        cfg.coop_veh_sync_cap = cap.min(COOP_SYNC_CAP_MAX);
                    }
                }
                ("player", "karma_pin_enabled") | ("gameplay", "karma_pin_enabled") => {
                    cfg.karma_pin_enabled = b();
                }
                ("player", "karma_pin_score") | ("gameplay", "karma_pin_score") => {
                    if let Ok(val) = v.trim().parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.karma_pin_score = val.clamp(-10_000.0, 10_000.0);
                    }
                }
                ("player", "no_gym_cooldown") | ("gameplay", "no_gym_cooldown") => {
                    cfg.no_gym_cooldown = b();
                }
                ("player", "prevent_shop_lockdown")
                | ("gameplay", "prevent_shop_lockdown")
                | ("weapons", "prevent_shop_lockdown") => {
                    cfg.prevent_shop_lockdown = b();
                }
                ("player", "partner_god_mode") | ("gameplay", "partner_god_mode") => {
                    cfg.partner_god_mode = b();
                }
                ("player", "appearance_head_hair_only")
                | ("gameplay", "appearance_head_hair_only") => {
                    cfg.appearance_head_hair_only = b();
                }
                ("player", "lock_wanted_level") | ("gameplay", "lock_wanted_level") => {
                    cfg.lock_wanted_level = b();
                }
                ("player", "lock_cash") | ("gameplay", "lock_cash") => {
                    cfg.lock_cash = b();
                }
                ("player", "lock_wallet") | ("gameplay", "lock_wallet") => {
                    cfg.lock_wallet = b();
                }
                ("player", "lock_buckme") | ("gameplay", "lock_buckme") => {
                    cfg.lock_buckme = b();
                }
                ("player", "keep_protag_on_saved_npc_outfit")
                | ("gameplay", "keep_protag_on_saved_npc_outfit") => {
                    cfg.keep_protag_on_saved_npc_outfit = b();
                }
                ("player", "free_purchases") | ("gameplay", "free_purchases") => {
                    cfg.free_purchases = b();
                }
                ("player", "disable_afk_cam")
                | ("gameplay", "disable_afk_cam") => {
                    cfg.disable_afk_cam = b();
                }
                ("general", "developer_mode") | ("settings", "developer_mode") => {
                    cfg.developer_mode = b();
                }
                ("general", "dx12_vtable_probe")
                | ("settings", "dx12_vtable_probe")
                | ("", "dx12_vtable_probe") => {
                    cfg.dx12_vtable_probe = b();
                }
                ("general", "late_attach_hooks")
                | ("settings", "late_attach_hooks")
                | ("", "late_attach_hooks") => {
                    cfg.late_attach_hooks = b();
                }
                _ => {}
            }
        }
        cfg.pad_open_combo_trigger =
            sanitize_pad_open_combo_trigger(cfg.pad_open_combo_mask, cfg.pad_open_combo_trigger);
        for bp in &mut cfg.body_profiles {
            bp.height_cm = migrate_legacy_default_height_cm(bp.height_cm, bp.scale);
        }
        cfg
    }

    pub fn format_ini(&self) -> String {
        let b = |v: bool| if v { "true" } else { "false" };
        format!(
            "; KARMA DX12 — Native DirectX 12 Overlay Configuration\n\
             [settings]\n\
             sync_with_config_at_intervals = {}\n\
             open_key = {}\n\
             waypoint_key = {}\n\
             menuPosX = {:.4}\n\
             menuPosY = {:.4}\n\
             Titlebox_Globe = {}\n\
             centre_title = {}\n\
             centre_options = {}\n\
             centre_breaks = {}\n\
             mouse_support = {}\n\
             category_banners = {}\n\
             show_previews = {}\n\
             quick_hotkeys = {}\n\
             keep_spawned_vehicles = {}\n\
             spawn_inside_vehicle = {}\n\
             auto_claim_spawned_vehicle = {}\n\
             remember_last_menu = {}\n\
             proxy_log_enabled = {}\n\
             modern_ui = {}\n\n\
             [colours]\n\
             gradients = {}\n\
             rainbow_mode = {}\n\
             thin_line_over_footer = {}\n\
             titlebox_R = {}\n\
             titlebox_G = {}\n\
             titlebox_B = {}\n\
             titlebox_A = {}\n\
             BG_R = {}\n\
             BG_G = {}\n\
             BG_B = {}\n\
             BG_A = {}\n\
             titletext_R = {}\n\
             titletext_G = {}\n\
             titletext_B = {}\n\
             titletext_A = {}\n\
             optiontext_R = {}\n\
             optiontext_G = {}\n\
             optiontext_B = {}\n\
             optiontext_A = {}\n\
             selectedtext_R = {}\n\
             selectedtext_G = {}\n\
             selectedtext_B = {}\n\
             selectedtext_A = {}\n\
             optionbreaks_R = {}\n\
             optionbreaks_G = {}\n\
             optionbreaks_B = {}\n\
             optionbreaks_A = {}\n\
             optioncount_R = {}\n\
             optioncount_G = {}\n\
             optioncount_B = {}\n\
             optioncount_A = {}\n\
             selectionhi_R = {}\n\
             selectionhi_G = {}\n\
             selectionhi_B = {}\n\
             selectionhi_A = {}\n\
             accent_R = {}\n\
             accent_G = {}\n\
             accent_B = {}\n\n\
             [fonts]\n\
             title = {}\n\
             options = {}\n\
             selection = {}\n\
             breaks = {}\n\
             custom_font_path = {}\n\n\
             [audio]\n\
             classic_cues = {}\n\
             enabled = {}\n\
             volume = {}\n\n\
             [hud]\n\
             display_fps = {}\n\
             display_telemetry = {}\n\
             display_clock = {}\n\
             display_analogue_clock = {}\n\
             display_speedo = {}\n\
             speedo_kph = {}\n\
             speedo_in_vehicle_only = {}\n\
             speedo_in_fp = {}\n\
             display_compass = {}\n\
             display_xyzh = {}\n\
             clock_24h = {}\n\
             cinematic_bars = {}\n\
             crosshair_style = {}\n\
             show_notifications = {}\n\
             startup_toast = {}\n\
             show_instructional = {}\n\
             show_description_bar = {}\n\
             uptime_badge = {}\n\
             big_minimap = {}\n\
             radar_zoom_scale = {:.2}\n\n\
             [freecam]\n\
             forward = {}\n\
             backward = {}\n\
             left = {}\n\
             right = {}\n\
             up = {}\n\
             down = {}\n\
             turbo = {}\n\
             toggle = {}\n\
             slow = {}\n\
             detached_cam_hotkey = {}\n\
             auto_hide_hud = {}\n\
             qe_ud = {}\n\
             pad_combo = {}\n\
             f9_mode = {}\n\n\
             [world]\n\
             disable_all_npcs = {}\n\
             disable_all_traffic = {}\n\
             ped_density = {:.2}\n\
             veh_density = {:.2}\n\
             reveal_full_map = {}\n\
             snow_coverage = {:.2}\n\
             auto_weather_cycle = {}\n\
             auto_weather_interval_secs = {}\n\n\
             [weapons]\n\
             gravity_gun_dist = {:.1}\n\
             gravity_gun_force = {:.1}\n\
             gravity_gun_include_props = {}\n\
             car_launch_speed = {:.1}\n\
             car_launch_random = {}\n\
             no_recoil_perfect_acc = {}\n\
             dismember_filter_mode = {}\n\
             hide_back_weapons = {}\n\
             all_weapons_driveby = {}\n\n\
             [player]\n\
             permanent_skin_enabled = {}\n\
             permanent_skin_hash64 = 0x{:016X}\n\
             separate_protag_body_profiles = {}\n\
             lock_custom_grooming = {}\n\
             disable_hunger_tiredness = {}\n\
             strip_npc_gender_filter = {}\n\
             body_profile_protag_a_height_cm = {}\n\
             body_profile_protag_a_fat = {:.2}\n\
             body_profile_protag_a_muscle = {:.2}\n\
             body_profile_protag_a_muscle_def = {:.2}\n\
             body_profile_protag_a_scale = {:.2}\n\
             body_profile_protag_b_height_cm = {}\n\
             body_profile_protag_b_fat = {:.2}\n\
             body_profile_protag_b_muscle = {:.2}\n\
             body_profile_protag_b_muscle_def = {:.2}\n\
             body_profile_protag_b_scale = {:.2}\n\
             body_profile_custom_height_cm = {}\n\
             body_profile_custom_fat = {:.2}\n\
             body_profile_custom_muscle = {:.2}\n\
             body_profile_custom_muscle_def = {:.2}\n\
             body_profile_custom_scale = {:.2}\n\
             karma_pin_enabled = {}\n\
             karma_pin_score = {:.1}\n\
             no_gym_cooldown = {}\n\
             prevent_shop_lockdown = {}\n\
             partner_god_mode = {}\n\
             appearance_head_hair_only = {}\n\
             lock_wanted_level = {}\n\
             lock_cash = {}\n\
             lock_wallet = {}\n\
             lock_buckme = {}\n\
             keep_protag_on_saved_npc_outfit = {}\n\
             free_purchases = {}\n\
             disable_afk_cam = {}\n\n\
             [vehicle]\n\
             disable_clone_key = {}\n\
             infinite_fuel = {}\n\
             infinite_nitro = {}\n\
             manual_trans_pad_toggle = {}\n\n\
             [plugins]\n\
             enabled = {}\n\n\
             [controls]\n\
             controller_support = {}\n\
             controller_passthrough_while_open = {}\n\
             controller_glyphs = {}\n\
             pad_open_combo_enabled = {}\n\
             pad_open_combo_mask = 0x{:04X}\n\
             pad_open_combo_trigger = 0x{:04X}\n\
             disable_pad_shortcuts = {}\n\
             waypoint_pad_combo = {}\n\n\
             [startup_preset]\n\
             auto_apply = {}\n\n\
             [ui]\n\
             language = {}\n\n\
             [gameplay]\n\
             keep_weapons_on_model_change = {}\n\
             npc_animal_attack_hotkey = {}\n\
             animal_jump = {}\n\
             r3_random_voice = {}\n\
             no_hit_reactions = {}\n\
             disable_cinematic_slowmo = {}\n\
             block_all_game_input_while_open = {}\n\
             god_keep_dirt_blood = {}\n\
             hold_crouch_prone = {}\n\
             telekinesis_unarmed_lt = {}\n\
             carry_dismembered_corpses = {}\n\
             npc_health_mult = {:.2}\n\
             custom_cash_cap = {}\n\
             custom_savings_cap = {}\n\
             keep_custom_cash_caps = {}\n\n\
             [keybinds]\n\
             ragdoll = {}\n\
             noclip = {}\n\
             godmode = {}\n\
             tp_waypoint = {}\n\
             repair_veh = {}\n\
             clean_player = {}\n\
             clear_wanted = {}\n\
             super_jump = {}\n\
             telekinesis = {}\n\
             spawn_last_veh = {}\n\n\
             [camera]\n\
             freecam_mouse_look = {}\n\
             freecam_mouse_sens = {:.1}\n\
             disable_veh_cam_autocenter = {}\n\
             first_person_in_vehicle_only = {}\n\
             native_fp_fov_deg = {:.1}\n\
             fp_pad_toggle = {}\n\
             fp_body_mode = {}\n\
             wardrobe_preview_cam = {}\n\
             disable_vignette = {}\n\
             disable_dof = {}\n\
             disable_lens_flare = {}\n\
             tp_cam_enabled = {}\n\
             tp_cam_offset_x = {:.2}\n\
             tp_cam_offset_y = {:.2}\n\
             tp_cam_offset_z = {:.2}\n\
             tp_cam_auto_pause_aim_scope = {}\n\
             third_person_fov = {:.1}\n\
             fp_blend_speed = {:.2}\n\
             veh_cam_shift_enabled = {}\n\
             veh_cam_brake_shift = {:.3}\n\
             veh_cam_accel_shift = {:.3}\n\
             veh_cam_shift_damping = {:.2}\n\
             veh_cam_shift_3p = {}\n\
             native_fp_walk_x = {:.3}\n\
             native_fp_walk_y = {:.3}\n\
             native_fp_walk_z = {:.3}\n\
             native_fp_walk_fov = {:.1}\n\
             native_fp_armed_x = {:.3}\n\
             native_fp_armed_y = {:.3}\n\
             native_fp_armed_z = {:.3}\n\
             native_fp_armed_fov = {:.1}\n\
             native_fp_aim_x = {:.3}\n\
             native_fp_aim_y = {:.3}\n\
             native_fp_aim_z = {:.3}\n\
             native_fp_aim_fov = {:.1}\n\
             native_fp_drive_x = {:.3}\n\
             native_fp_drive_y = {:.3}\n\
             native_fp_drive_z = {:.3}\n\
             native_fp_drive_fov = {:.1}\n\
             custom_fp_walk_x = {:.3}\n\
             custom_fp_walk_y = {:.3}\n\
             custom_fp_walk_z = {:.3}\n\
             custom_fp_walk_fov = {:.1}\n\
             custom_fp_armed_x = {:.3}\n\
             custom_fp_armed_y = {:.3}\n\
             custom_fp_armed_z = {:.3}\n\
             custom_fp_armed_fov = {:.1}\n\
             custom_fp_aim_x = {:.3}\n\
             custom_fp_aim_y = {:.3}\n\
             custom_fp_aim_z = {:.3}\n\
             custom_fp_aim_fov = {:.1}\n\
             custom_fp_drive_x = {:.3}\n\
             custom_fp_drive_y = {:.3}\n\
             custom_fp_drive_z = {:.3}\n\
             custom_fp_drive_fov = {:.1}\n\n\
             [display]\n\
             menu_scale = {:.2}\n\
             ui_render_res_mode = {}\n\
             crisp_4k_mode = {}\n\
             aspect_safe_ui = {}\n\
             hdr_ui_nits = {}\n\
             custom_header_path = {}\n\n\
             [coop]\n\
             player_name = {}\n\
             player_uid = {}\n\
             last_peer = {}\n\
             port = {}\n\
             relay_addr = {}\n\
             auto_tp_host = {}\n\
             accept_summons = {}\n\
             friendly_fire = {}\n\
             story_sync = {}\n\
             show_compass = {}\n\
             show_chat = {}\n\
             show_session_bar = {}\n\
             show_minimap_blips = {}\n\
             show_killfeed = {}\n\
             lobby_public = {}\n\
             lobby_name = {}\n\
             room_password = {}\n\
             lobby_max_players = {}\n\
             story_party_size = {}\n\
             fair_play = {}\n\
             npc_sync_cap = {}\n\
             veh_sync_cap = {}\n\
             coop_relay_region = {}\n\
             coop_story_sync_wanted = {}\n\
             recent_relays = {}\n\n\
             [general]\n\
             developer_mode = {}\n\
             dx12_vtable_probe = {}\n\
             late_attach_hooks = {}\n\n\
             [Persistent]\n\
             god_mode = {}\n\
             never_wanted = {}\n\
             infinite_ammo = {}\n\
             no_reload = {}\n\
             auto_fix_vehicle = {}\n\
             vehicle_invincible = {}\n\
             super_jump = {}\n\
             super_run = {}\n\
             infinite_stamina = {}\n\
             hurt_protected_npcs = {}\n\
             weapons_anywhere = {}\n\
             multi_dismember = {}\n\
             custom_tp_cam = {}\n\
             third_person_fov = {}\n\
             no_gym_cooldown = {}\n\
             prevent_shop_lockdown = {}\n\
             partner_god_mode = {}\n",
            b(self.sync_with_config),
            self.open_key_vk,
            self.waypoint_key_vk,
            self.menu_pos_x,
            self.menu_pos_y,
            b(self.titlebox_globe),
            b(self.centre_title),
            b(self.centre_options),
            b(self.centre_breaks),
            b(self.mouse_support),
            b(self.category_banners),
            b(self.show_previews),
            b(self.quick_hotkeys),
            b(self.keep_spawned_vehicles),
            b(self.spawn_inside_vehicle),
            b(self.auto_claim_spawned_vehicle),
            b(self.remember_last_menu),
            b(self.proxy_log_enabled),
            b(self.modern_ui),
            b(self.gradients),
            b(self.rainbow_mode),
            b(self.thin_line_over_footer),
            self.titlebox.r,
            self.titlebox.g,
            self.titlebox.b,
            self.titlebox.a,
            self.bg.r,
            self.bg.g,
            self.bg.b,
            self.bg.a,
            self.titletext.r,
            self.titletext.g,
            self.titletext.b,
            self.titletext.a,
            self.optiontext.r,
            self.optiontext.g,
            self.optiontext.b,
            self.optiontext.a,
            self.selectedtext.r,
            self.selectedtext.g,
            self.selectedtext.b,
            self.selectedtext.a,
            self.optionbreaks.r,
            self.optionbreaks.g,
            self.optionbreaks.b,
            self.optionbreaks.a,
            self.optioncount.r,
            self.optioncount.g,
            self.optioncount.b,
            self.optioncount.a,
            self.selectionhi.r,
            self.selectionhi.g,
            self.selectionhi.b,
            self.selectionhi.a,
            self.accent.r,
            self.accent.g,
            self.accent.b,
            self.font_title as u8,
            self.font_options as u8,
            self.font_selection as u8,
            self.font_breaks as u8,
            sanitize_custom_font_path(&self.custom_font_path),
            b(self.classic_cues),
            b(self.sound_enabled),
            self.sound_volume,
            b(self.display_fps),
            b(self.display_telemetry),
            b(self.display_clock),
            b(self.display_analogue_clock),
            b(self.display_speedo),
            b(self.speedo_kph),
            b(self.speedo_in_vehicle_only),
            b(self.speedo_in_fp),
            b(self.display_compass),
            b(self.display_xyzh),
            b(self.clock_24h),
            b(false), // Never persist cinematic letterbox bars across restarts!
            self.crosshair_style,
            b(self.show_notifications),
            b(self.startup_toast),
            b(self.show_instructional),
            b(self.show_description_bar),
            b(self.uptime_badge),
            b(self.big_minimap),
            self.radar_zoom_scale.clamp(0.25, 4.0),
            vk_name(self.freecam_fwd_vk),
            vk_name(self.freecam_back_vk),
            vk_name(self.freecam_left_vk),
            vk_name(self.freecam_right_vk),
            vk_name(self.freecam_up_vk),
            vk_name(self.freecam_down_vk),
            vk_name(self.freecam_turbo_vk),
            vk_name(self.freecam_toggle_vk),
            vk_name(self.freecam_slow_vk),
            vk_name(self.detached_cam_hotkey_vk),
            b(self.freecam_auto_hide_hud),
            b(self.detached_cam_qe_ud),
            match self.detached_cam_pad_combo.min(3) {
                0 => "off",
                2 => "rb_right",
                3 => "lb_right",
                _ => "rb_left",
            },
            if self.f9_mode == 1 { "freecam" } else { "spooner" },
            b(self.disable_all_npcs),
            b(self.disable_all_traffic),
            self.ped_density.clamp(0.0, 3.0),
            self.veh_density.clamp(0.0, 3.0),
            b(self.reveal_full_map),
            self.snow_coverage.clamp(0.0, 1.0),
            b(self.auto_weather_cycle),
            self.auto_weather_interval_secs.clamp(30, 3600),
            self.gravity_gun_dist.clamp(4.0, 25.0),
            self.gravity_gun_force.clamp(25.0, 150.0),
            b(self.gravity_gun_include_props),
            self.car_launch_speed.clamp(40.0, 150.0),
            b(self.car_launch_random),
            b(self.no_recoil_perfect_acc),
            self.dismember_filter_mode.min(2),
            b(self.hide_back_weapons),
            b(self.all_weapons_driveby),
            b(self.permanent_skin_enabled),
            self.permanent_skin_hash64,
            b(self.separate_protag_body_profiles),
            b(self.lock_custom_grooming),
            b(self.disable_hunger_tiredness),
            self.strip_npc_gender_filter.min(2),
            self.body_profiles[0].clamped().height_cm,
            self.body_profiles[0].clamped().fat,
            self.body_profiles[0].clamped().muscle,
            self.body_profiles[0].clamped().muscle_def,
            self.body_profiles[0].clamped().scale,
            self.body_profiles[1].clamped().height_cm,
            self.body_profiles[1].clamped().fat,
            self.body_profiles[1].clamped().muscle,
            self.body_profiles[1].clamped().muscle_def,
            self.body_profiles[1].clamped().scale,
            self.body_profiles[2].clamped().height_cm,
            self.body_profiles[2].clamped().fat,
            self.body_profiles[2].clamped().muscle,
            self.body_profiles[2].clamped().muscle_def,
            self.body_profiles[2].clamped().scale,
            b(self.karma_pin_enabled),
            if self.karma_pin_score.is_finite() {
                self.karma_pin_score.clamp(-10_000.0, 10_000.0)
            } else {
                0.0
            },
            b(self.no_gym_cooldown),
            b(self.prevent_shop_lockdown),
            b(self.partner_god_mode),
            b(self.appearance_head_hair_only),
            b(self.lock_wanted_level),
            b(self.lock_cash),
            b(self.lock_wallet),
            b(self.lock_buckme),
            b(self.keep_protag_on_saved_npc_outfit),
            b(self.free_purchases),
            b(self.disable_afk_cam),
            b(self.disable_clone_key),
            b(self.infinite_fuel),
            b(self.veh_infinite_nitro),
            b(self.manual_trans_pad_toggle),
            b(self.plugins_enabled),
            b(self.controller_support),
            b(self.controller_passthrough_while_open),
            self.controller_glyphs_ini(),
            b(self.pad_open_combo_enabled),
            sanitize_pad_open_combo_mask(self.pad_open_combo_mask),
            sanitize_pad_open_combo_trigger(self.pad_open_combo_mask, self.pad_open_combo_trigger),
            b(self.disable_pad_shortcuts),
            match self.waypoint_pad_combo.min(3) {
                1 => "rb_up",
                2 => "lb_down",
                3 => "rb_down",
                _ => "off",
            },
            b(self.startup_preset_auto_apply),
            if self.language.trim().is_empty() { "en" } else { self.language.trim() },
            b(self.keep_weapons_on_model_change),
            b(self.npc_animal_attack_hotkey),
            b(self.animal_jump),
            b(self.r3_random_voice),
            b(self.no_hit_reactions),
            b(self.disable_cinematic_slowmo),
            b(self.block_all_game_input_while_open),
            b(self.god_keep_dirt_blood),
            b(self.hold_crouch_prone),
            b(self.telekinesis_unarmed_lt),
            b(self.carry_dismembered_corpses),
            self.npc_health_mult.clamp(1.0, 10.0),
            self.custom_cash_cap.clamp(CUSTOM_CASH_CAP_MIN, CUSTOM_CASH_CAP_MAX),
            if self.custom_savings_cap <= 0 {
                0
            } else {
                self.custom_savings_cap.clamp(CUSTOM_CASH_CAP_MIN, CUSTOM_CASH_CAP_MAX)
            },
            b(self.keep_custom_cash_caps),
            vk_name(self.custom_binds[0]),
            vk_name(self.custom_binds[1]),
            vk_name(self.custom_binds[2]),
            vk_name(self.custom_binds[3]),
            vk_name(self.custom_binds[4]),
            vk_name(self.custom_binds[5]),
            vk_name(self.custom_binds[6]),
            vk_name(self.custom_binds[7]),
            vk_name(self.custom_binds[8]),
            vk_name(self.custom_binds[9]),
            b(self.freecam_mouse_look),
            self.freecam_mouse_sens.clamp(0.2, 3.0),
            b(self.disable_veh_cam_autocenter),
            b(self.first_person_in_vehicle_only),
            if !self.native_fp_fov_deg.is_finite() || self.native_fp_fov_deg <= 1.0 {
                0.0
            } else {
                self.native_fp_fov_deg.clamp(45.0, 115.0)
            },
            b(self.fp_pad_toggle),
            self.fp_body_mode.min(2),
            b(self.wardrobe_preview_cam),
            b(self.disable_vignette),
            b(self.disable_dof),
            b(self.disable_lens_flare),
            b(self.tp_cam_enabled),
            self.tp_cam_offset_x.clamp(-2.5, 2.5),
            self.tp_cam_offset_y.clamp(-3.0, 5.0),
            self.tp_cam_offset_z.clamp(-1.5, 2.5),
            b(self.tp_cam_auto_pause_aim_scope),
            if !self.third_person_fov.is_finite() || self.third_person_fov <= 1.0 {
                0.0
            } else {
                self.third_person_fov.clamp(20.0, 115.0)
            },
            self.fp_blend_speed.clamp(2.0, 25.0),
            b(self.veh_cam_shift_enabled),
            self.veh_cam_brake_shift.clamp(0.0, 0.45),
            self.veh_cam_accel_shift.clamp(-0.45, 0.45),
            self.veh_cam_shift_damping.clamp(0.25, 2.50),
            b(self.veh_cam_shift_3p),
            self.native_fp_profiles[0].off_x,
            self.native_fp_profiles[0].off_y,
            self.native_fp_profiles[0].off_z,
            self.native_fp_profiles[0].fov,
            self.native_fp_profiles[1].off_x,
            self.native_fp_profiles[1].off_y,
            self.native_fp_profiles[1].off_z,
            self.native_fp_profiles[1].fov,
            self.native_fp_profiles[2].off_x,
            self.native_fp_profiles[2].off_y,
            self.native_fp_profiles[2].off_z,
            self.native_fp_profiles[2].fov,
            self.native_fp_profiles[3].off_x,
            self.native_fp_profiles[3].off_y,
            self.native_fp_profiles[3].off_z,
            self.native_fp_profiles[3].fov,
            self.custom_fp_profiles[0].off_x,
            self.custom_fp_profiles[0].off_y,
            self.custom_fp_profiles[0].off_z,
            self.custom_fp_profiles[0].fov,
            self.custom_fp_profiles[1].off_x,
            self.custom_fp_profiles[1].off_y,
            self.custom_fp_profiles[1].off_z,
            self.custom_fp_profiles[1].fov,
            self.custom_fp_profiles[2].off_x,
            self.custom_fp_profiles[2].off_y,
            self.custom_fp_profiles[2].off_z,
            self.custom_fp_profiles[2].fov,
            self.custom_fp_profiles[3].off_x,
            self.custom_fp_profiles[3].off_y,
            self.custom_fp_profiles[3].off_z,
            self.custom_fp_profiles[3].fov,
            self.menu_scale.clamp(0.75, 1.40),
            self.ui_render_res_ini(),
            self.crisp_4k_ini(),
            b(self.aspect_safe_ui),
            self.hdr_ui_nits.clamp(100, 400),
            sanitize_custom_header_path(&self.custom_header_path),
            if self.coop_player_name.trim().is_empty() { "Player" } else { self.coop_player_name.trim() },
            sanitize_coop_player_uid(&self.coop_player_uid),
            if self.coop_last_peer.trim().is_empty() { "[::1]:7788" } else { self.coop_last_peer.trim() },
            if self.coop_port < 1024 { 7788 } else { self.coop_port },
            if self.coop_relay_addr.trim().is_empty() { "127.0.0.1:27019" } else { self.coop_relay_addr.trim() },
            b(self.coop_auto_tp_host),
            b(self.coop_accept_summons),
            b(self.coop_friendly_fire),
            b(self.coop_story_sync),
            b(self.coop_show_compass),
            b(self.coop_show_chat),
            b(self.coop_show_session_bar),
            b(self.coop_show_minimap_blips),
            b(self.coop_show_killfeed),
            b(self.coop_lobby_public),
            if self.coop_lobby_name.trim().is_empty() {
                "Metro Free-Roam"
            } else {
                self.coop_lobby_name.trim()
            },
            sanitize_coop_room_password(&self.coop_room_password),
            self.coop_lobby_max_players.clamp(2, 16),
            if self.coop_story_party_size >= 4 { 4 } else { 2 },
            b(self.coop_fair_play),
            self.coop_npc_sync_cap.min(COOP_SYNC_CAP_MAX),
            self.coop_veh_sync_cap.min(COOP_SYNC_CAP_MAX),
            if self.coop_relay_region.trim().is_empty() {
                "auto"
            } else {
                self.coop_relay_region.trim()
            },
            b(self.coop_story_sync_wanted),
            self.coop_recent_relays
                .iter()
                .filter_map(|s| {
                    let clean: String = s
                        .trim()
                        .chars()
                        .filter(|c| !c.is_control() && *c != ',')
                        .take(96)
                        .collect();
                    (!clean.is_empty()).then_some(clean)
                })
                .take(5)
                .collect::<Vec<_>>()
                .join(","),
            b(self.developer_mode),
            b(self.dx12_vtable_probe),
            b(self.late_attach_hooks),
            b(self.persistent.god_mode),
            b(self.persistent.never_wanted),
            b(self.persistent.infinite_ammo),
            b(self.persistent.no_reload),
            b(self.persistent.auto_fix_vehicle),
            b(self.persistent.vehicle_invincible),
            b(self.persistent.super_jump),
            b(self.persistent.super_run),
            b(self.persistent.infinite_stamina),
            b(self.persistent.hurt_protected_npcs),
            b(self.persistent.weapons_anywhere),
            b(self.persistent.multi_dismember),
            b(self.persistent.custom_tp_cam),
            b(self.persistent.third_person_fov),
            b(self.persistent.no_gym_cooldown),
            b(self.persistent.prevent_shop_lockdown),
            b(self.persistent.partner_god_mode),
        )
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let _ = std::fs::create_dir_all(dir.join("Sounds"));
        let path = dir.join("karmaConfig.ini");
        std::fs::write(&path, self.format_ini())?;
        Ok(path)
    }
}

/// Per-feature startup pin flags saved under `[Persistent]` in `karmaConfig.ini` (`GH #86`).
/// Every pin defaults `false` so unpinned launches stay 100% vanilla until opted in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistentOptions {
    pub god_mode: bool,
    pub never_wanted: bool,
    pub infinite_ammo: bool,
    pub no_reload: bool,
    pub auto_fix_vehicle: bool,
    pub vehicle_invincible: bool,
    pub super_jump: bool,
    pub super_run: bool,
    pub infinite_stamina: bool,
    pub hurt_protected_npcs: bool,
    pub weapons_anywhere: bool,
    pub multi_dismember: bool,
    pub custom_tp_cam: bool,
    pub third_person_fov: bool,
    pub no_gym_cooldown: bool,
    pub prevent_shop_lockdown: bool,
    pub partner_god_mode: bool,
}

impl PersistentOptions {
    pub fn any_enabled(&self) -> bool {
        self.enabled_count() > 0
    }

    pub fn enabled_count(&self) -> usize {
        [
            self.god_mode,
            self.never_wanted,
            self.infinite_ammo,
            self.no_reload,
            self.auto_fix_vehicle,
            self.vehicle_invincible,
            self.super_jump,
            self.super_run,
            self.infinite_stamina,
            self.hurt_protected_npcs,
            self.weapons_anywhere,
            self.multi_dismember,
            self.custom_tp_cam,
            self.third_person_fov,
            self.no_gym_cooldown,
            self.prevent_shop_lockdown,
            self.partner_god_mode,
        ]
        .into_iter()
        .filter(|&v| v)
        .count()
    }
}

/// Persisted startup preset (`karmaStuff/startup_preset.ini`) for one-click & automatic boot
/// restoration of RAM/performance settings (LOD scale, population densities, weather/time locks,
/// FOV/vision) and safe trainer cheats. Strictly excludes Chaos Randomizer, Zombie Mode, and FreeCam.
#[derive(Clone, Debug, PartialEq)]
pub struct StartupPreset {
    // RAM / Performance / World
    pub lod_scale: f32,
    pub ped_density: f32,
    pub veh_density: f32,
    pub disable_all_traffic: bool,
    pub disable_all_npcs: bool,
    pub weather_locked: bool,
    pub weather_id: i32,
    pub time_paused: bool,
    pub time_sync_system: bool,
    pub time_hour: i32,
    pub time_minute: i32,
    /// `GH #145`: Persisted Day Cycle Speed index (`0=Normal`, `1=Slow 3x`, `2=Real-Time 1:1`, `3=Fast 5x`, `4=Hyper`).
    pub clock_speed_idx: usize,
    pub cam_fov_deg: f32,
    pub vision_preset: usize,
    pub ssao_strength: f32,
    // Safe Cheats — Player
    pub player_invincible: bool,
    pub player_never_wanted: bool,
    pub player_inf_stamina: bool,
    pub player_no_ragdoll: bool,
    pub player_no_hit_reactions: bool,
    pub player_super_run: bool,
    pub player_super_jump: bool,
    pub player_super_swim: bool,
    pub player_seatbelt: bool,
    pub player_never_drown: bool,
    pub player_inf_cores_special: bool,
    pub player_auto_clean: bool,
    pub player_ignored: bool,
    pub player_no_witnesses: bool,
    pub player_bulletproof_in_veh: bool,
    pub player_cctv_stealth: bool,
    pub player_leave_engine_on: bool,
    pub player_no_auto_holster: bool,
    pub player_no_melee_ko: bool,
    pub player_keep_props: bool,
    pub player_stealth_stance: bool,
    pub player_zero_g_ragdoll: bool,
    pub player_no_open_carry_panic: bool,
    pub player_one_shot_npcs: bool,
    pub player_parachute_glide: bool,
    pub player_scuba_dive: bool,
    pub player_eagle_eye: bool,
    pub player_scale: f32,
    pub body_height_cm: u32,
    pub body_fat: f32,
    pub body_muscle: f32,
    pub body_muscle_def: f32,
    pub body_physique_scale: f32,
    pub lock_body_physique: bool,
    // Safe Cheats — Vehicle
    pub disable_clone_key: bool,
    pub disable_veh_tracker: bool,
    pub veh_invincible: bool,
    pub veh_auto_repair: bool,
    pub veh_inf_fuel: bool,
    pub veh_auto_flip: bool,
    pub veh_bulletproof_tires: bool,
    pub veh_drift_mode: bool,
    pub veh_rainbow: bool,
    pub veh_neon_enabled: bool,
    pub veh_rainbow_neon: bool,
    pub veh_horn_boost: bool,
    pub veh_car_jump: bool,
    pub veh_super_brake: bool,
    pub veh_sticky_tires: bool,
    pub veh_drive_on_water: bool,
    pub veh_super_downforce: bool,
    pub veh_ramp_plow: bool,
    pub veh_slipstream: bool,
    pub veh_radio_muted: bool,
    pub veh_weapons: bool,
    pub veh_fly: bool,
    pub veh_power_mult: f32,
    pub veh_grip_mult: f32,
    pub veh_fuel_rate: f32,
    pub veh_max_speed: f32,
    pub veh_slam_z: f32,
    // Safe Cheats — Weapons
    pub wep_inf_ammo: bool,
    pub wep_no_reload: bool,
    pub wep_one_hit: bool,
    pub wep_damage_mult: f32,
    pub wep_explosive: bool,
    pub wep_fire: bool,
    pub wep_explosive_melee: bool,
    pub wep_no_degradation: bool,
    pub wep_fast_reload: bool,
    pub wep_aimbot: bool,
    pub wep_triggerbot: bool,
    pub wep_tranq_rounds: bool,
    pub wep_flashlight: bool,
    pub wep_engine_rapid_fire: bool,
    pub wep_engine_rapid_fire_mult: f32,
    pub wep_no_recoil_perfect_acc: bool,
    pub wep_anywhere: bool,
    pub hurt_protected_npcs: bool,
    pub multi_dismember: bool,
    pub dismember_filter_mode: u8,
    pub carry_dismembered_corpses: bool,
    pub lock_custom_grooming: bool,
    pub disable_hunger_tiredness: bool,
    pub hide_back_weapons: bool,
    pub all_weapons_driveby: bool,
    // Safe Cheats — World / Story
    pub rel_locked: bool,
    pub temp_locked: bool,
    pub temp_target_idx: u8,
    pub temp_raw_score: f32,
    pub reveal_full_map: bool,
    pub disable_cinematic_slowmo: bool,
    pub disable_veh_cam_autocenter: bool,
    pub first_person_in_vehicle_only: bool,
    pub disable_vignette: bool,
    pub disable_dof: bool,
    pub disable_lens_flare: bool,
    pub big_minimap: bool,
    pub radar_zoom_scale: f32,
    pub veh_infinite_nitro: bool,
    pub unlock_cash_caps: bool,
    pub auto_tp_waypoint: bool,
    pub world_gravity: f32,
    pub moon_gravity: bool,
    pub world_time_scale: f32,
    pub sea_level_offset: f32,
}

impl Default for StartupPreset {
    fn default() -> Self {
        Self {
            lod_scale: 1.0,
            ped_density: 1.0,
            veh_density: 1.0,
            disable_all_traffic: false,
            disable_all_npcs: false,
            weather_locked: false,
            weather_id: -1,
            time_paused: false,
            time_sync_system: false,
            time_hour: -1,
            time_minute: 0,
            clock_speed_idx: 0,
            cam_fov_deg: 0.0,
            vision_preset: 0,
            ssao_strength: 1.10,
            player_invincible: false,
            player_never_wanted: false,
            player_inf_stamina: false,
            player_no_ragdoll: false,
            player_no_hit_reactions: false,
            player_super_run: false,
            player_super_jump: false,
            player_super_swim: false,
            player_seatbelt: false,
            player_never_drown: false,
            player_inf_cores_special: false,
            player_auto_clean: false,
            player_ignored: false,
            player_no_witnesses: false,
            player_bulletproof_in_veh: false,
            player_cctv_stealth: false,
            player_leave_engine_on: false,
            player_no_auto_holster: false,
            player_no_melee_ko: false,
            player_keep_props: false,
            player_stealth_stance: false,
            player_zero_g_ragdoll: false,
            player_no_open_carry_panic: false,
            player_one_shot_npcs: false,
            player_parachute_glide: false,
            player_scuba_dive: false,
            player_eagle_eye: false,
            player_scale: 1.0,
            body_height_cm: 0,
            body_fat: 0.0,
            body_muscle: 0.0,
            body_muscle_def: 0.0,
            body_physique_scale: 1.0,
            lock_body_physique: false,
            disable_clone_key: false,
            disable_veh_tracker: false,
            veh_invincible: false,
            veh_auto_repair: false,
            veh_inf_fuel: false,
            veh_auto_flip: false,
            veh_bulletproof_tires: false,
            veh_drift_mode: false,
            veh_rainbow: false,
            veh_neon_enabled: false,
            veh_rainbow_neon: false,
            veh_horn_boost: false,
            veh_car_jump: false,
            veh_super_brake: false,
            veh_sticky_tires: false,
            veh_drive_on_water: false,
            veh_super_downforce: false,
            veh_ramp_plow: false,
            veh_slipstream: false,
            veh_radio_muted: false,
            veh_weapons: false,
            veh_fly: false,
            veh_power_mult: 1.0,
            veh_grip_mult: 1.0,
            veh_fuel_rate: 1.0,
            veh_max_speed: 0.0,
            veh_slam_z: 0.0,
            wep_inf_ammo: false,
            wep_no_reload: false,
            wep_one_hit: false,
            wep_damage_mult: 1.0,
            wep_explosive: false,
            wep_fire: false,
            wep_explosive_melee: false,
            wep_no_degradation: false,
            wep_fast_reload: false,
            wep_aimbot: false,
            wep_triggerbot: false,
            wep_tranq_rounds: false,
            wep_flashlight: false,
            wep_engine_rapid_fire: false,
            wep_engine_rapid_fire_mult: 4.0,
            wep_no_recoil_perfect_acc: false,
            wep_anywhere: false,
            hurt_protected_npcs: false,
            multi_dismember: false,
            dismember_filter_mode: 0,
            carry_dismembered_corpses: false,
            lock_custom_grooming: false,
            disable_hunger_tiredness: false,
            hide_back_weapons: false,
            all_weapons_driveby: false,
            rel_locked: false,
            temp_locked: false,
            temp_target_idx: 0,
            temp_raw_score: 0.0,
            reveal_full_map: false,
            disable_cinematic_slowmo: false,
            disable_veh_cam_autocenter: false,
            first_person_in_vehicle_only: false,
            disable_vignette: false,
            disable_dof: false,
            disable_lens_flare: false,
            big_minimap: false,
            radar_zoom_scale: 1.0,
            veh_infinite_nitro: false,
            unlock_cash_caps: false,
            auto_tp_waypoint: false,
            world_gravity: 1.0,
            moon_gravity: false,
            world_time_scale: 1.0,
            sea_level_offset: 0.0,
        }
    }
}

impl StartupPreset {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("startup_preset.ini")
    }

    pub fn exists(dir: &Path) -> bool {
        Self::path(dir).is_file()
    }

    pub fn load(dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(Self::path(dir)).ok()?;
        Some(Self::parse_ini(&text))
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<PathBuf> {
        let _ = std::fs::create_dir_all(dir);
        let path = Self::path(dir);
        std::fs::write(&path, self.format_ini())?;
        Ok(path)
    }

    pub fn clear(dir: &Path) -> bool {
        let p = Self::path(dir);
        if p.is_file() {
            std::fs::remove_file(p).is_ok()
        } else {
            false
        }
    }

    pub fn parse_ini(text: &str) -> Self {
        let mut p = Self::default();
        let mut section = String::new();
        // Strip UTF-8 BOM (`\u{FEFF}`) written by Windows Notepad / PowerShell 5.1 so `[performance]` on line 1 parses cleanly!
        for raw in text.trim_start_matches('\u{FEFF}').lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = s.trim().to_ascii_lowercase();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim();
            let b = || matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on");
            let f = |lo: f32, hi: f32| {
                v.parse::<f32>()
                    .ok()
                    .filter(|val| val.is_finite())
                    .map(|val| val.clamp(lo, hi))
            };
            match (section.as_str(), k.as_str()) {
                ("performance", "lod_scale") | ("", "lod_scale") => {
                    if let Some(val) = f(0.10, 3.00) {
                        p.lod_scale = val;
                    }
                }
                ("performance", "ped_density") | ("", "ped_density") => {
                    if let Some(val) = f(0.0, 3.0) {
                        p.ped_density = val;
                    }
                }
                ("performance", "veh_density") | ("", "veh_density") => {
                    if let Some(val) = f(0.0, 3.0) {
                        p.veh_density = val;
                    }
                }
                ("performance", "disable_all_traffic") => p.disable_all_traffic = b(),
                ("performance", "disable_all_npcs") => p.disable_all_npcs = b(),
                ("performance", "weather_locked") => p.weather_locked = b(),
                ("performance", "weather_id") => {
                    if let Ok(val) = v.parse::<i32>() {
                        p.weather_id = val.clamp(-1, 95);
                    }
                }
                ("performance", "time_paused") => p.time_paused = b(),
                ("performance", "time_sync_system") => p.time_sync_system = b(),
                ("performance", "time_hour") => {
                    if let Ok(val) = v.parse::<i32>() {
                        p.time_hour = val.clamp(-1, 23);
                    }
                }
                ("performance", "time_minute") => {
                    if let Ok(val) = v.parse::<i32>() {
                        p.time_minute = val.clamp(0, 59);
                    }
                }
                ("performance", "clock_speed_idx")
                | ("performance", "day_cycle_speed")
                | ("world", "clock_speed_idx")
                | ("world", "day_cycle_speed") => {
                    if let Ok(val) = v.parse::<usize>() {
                        p.clock_speed_idx = val.min(4);
                    } else {
                        let low = v.trim().to_ascii_lowercase();
                        p.clock_speed_idx = match low.as_str() {
                            "slow" | "3x" => 1,
                            "1:1" | "realtime" | "real-time" | "real_time" => 2,
                            "fast" | "5x" => 3,
                            "hyper" => 4,
                            _ => 0,
                        };
                    }
                }
                ("performance", "cam_fov_deg") => {
                    if let Some(val) = f(0.0, 115.0) {
                        p.cam_fov_deg = if val < 10.0 { 0.0 } else { val.clamp(20.0, 115.0) };
                    }
                }
                ("performance", "vision_preset") => {
                    if let Ok(val) = v.parse::<usize>() {
                        p.vision_preset = val.min(15);
                    }
                }
                ("performance", "ssao_strength") => {
                    if let Some(val) = f(0.0, 2.5) {
                        p.ssao_strength = val;
                    }
                }
                ("cheats", "player_invincible") => p.player_invincible = b(),
                ("cheats", "player_never_wanted") => p.player_never_wanted = b(),
                ("cheats", "player_inf_stamina") => p.player_inf_stamina = b(),
                ("cheats", "player_no_ragdoll") => p.player_no_ragdoll = b(),
                ("cheats", "player_no_hit_reactions") => p.player_no_hit_reactions = b(),
                ("cheats", "player_super_swim") => p.player_super_swim = b(),
                ("cheats", "player_seatbelt") => p.player_seatbelt = b(),
                ("cheats", "player_never_drown") => p.player_never_drown = b(),
                ("cheats", "player_inf_cores_special") => p.player_inf_cores_special = b(),
                ("cheats", "player_auto_clean") => p.player_auto_clean = b(),
                ("cheats", "player_ignored") => p.player_ignored = b(),
                ("cheats", "player_no_witnesses") => p.player_no_witnesses = b(),
                ("cheats", "player_bulletproof_in_veh") => p.player_bulletproof_in_veh = b(),
                ("cheats", "player_cctv_stealth") => p.player_cctv_stealth = b(),
                ("cheats", "disable_clone_key") => p.disable_clone_key = b(),
                ("cheats", "disable_veh_tracker") => p.disable_veh_tracker = b(),
                ("cheats", "wep_inf_ammo") => p.wep_inf_ammo = b(),
                ("cheats", "wep_no_reload") => p.wep_no_reload = b(),
                ("cheats", "wep_one_hit") => p.wep_one_hit = b(),
                ("cheats", "wep_explosive") => p.wep_explosive = b(),
                ("cheats", "wep_fire") => p.wep_fire = b(),
                ("cheats", "wep_no_degradation") => p.wep_no_degradation = b(),
                ("cheats", "wep_engine_rapid_fire") => p.wep_engine_rapid_fire = b(),
                ("cheats", "wep_engine_rapid_fire_mult") => {
                    if let Some(val) = f(1.0, 10.0) {
                        p.wep_engine_rapid_fire_mult = val;
                    }
                }
                ("cheats", "veh_invincible") => p.veh_invincible = b(),
                ("cheats", "veh_auto_repair") => p.veh_auto_repair = b(),
                ("cheats", "veh_inf_fuel") => p.veh_inf_fuel = b(),
                ("cheats", "veh_auto_flip") => p.veh_auto_flip = b(),
                ("cheats", "veh_bulletproof_tires") => p.veh_bulletproof_tires = b(),
                ("cheats", "veh_drift_mode") => p.veh_drift_mode = b(),
                ("cheats", "veh_rainbow") => p.veh_rainbow = b(),
                ("cheats", "veh_neon_enabled") => p.veh_neon_enabled = b(),
                ("cheats", "veh_rainbow_neon") => p.veh_rainbow_neon = b(),
                ("cheats", "veh_power_mult") => {
                    if let Some(val) = f(0.5, 10.0) {
                        p.veh_power_mult = val;
                    }
                }
                ("cheats", "veh_grip_mult") => {
                    if let Some(val) = f(0.25, 2.50) {
                        p.veh_grip_mult = val;
                    }
                }
                ("cheats", "veh_fuel_rate") => {
                    if let Some(val) = f(0.0, 5.0) {
                        p.veh_fuel_rate = val;
                    }
                }
                ("cheats", "player_super_run") => p.player_super_run = b(),
                ("cheats", "player_super_jump") => p.player_super_jump = b(),
                ("cheats", "player_scale") => {
                    if let Some(val) = f(0.45, 2.00) {
                        p.player_scale = val;
                    }
                }
                ("cheats", "body_height_cm") => {
                    if let Ok(val) = v.parse::<u32>() {
                        p.body_height_cm = sanitize_body_height_cm(val);
                    }
                }
                ("cheats", "rel_locked") => p.rel_locked = b(),
                ("cheats", "temp_locked") => p.temp_locked = b(),
                ("cheats", "temp_target_idx") => {
                    if let Ok(val) = v.parse::<u8>() {
                        p.temp_target_idx = val.min(2);
                    }
                }
                ("cheats", "temp_raw_score") => {
                    if let Some(val) = f(-1000.0, 1000.0) {
                        p.temp_raw_score = val;
                    }
                }
                ("performance", "reveal_full_map") | ("cheats", "reveal_full_map") => {
                    p.reveal_full_map = b();
                }
                ("performance", "disable_cinematic_slowmo")
                | ("cheats", "disable_cinematic_slowmo") => {
                    p.disable_cinematic_slowmo = b();
                }
                ("performance", "disable_veh_cam_autocenter")
                | ("cheats", "disable_veh_cam_autocenter")
                | ("camera", "disable_veh_cam_autocenter") => {
                    p.disable_veh_cam_autocenter = b();
                }
                ("cheats", "player_leave_engine_on") => p.player_leave_engine_on = b(),
                ("cheats", "player_no_auto_holster") => p.player_no_auto_holster = b(),
                ("cheats", "player_no_melee_ko") => p.player_no_melee_ko = b(),
                ("cheats", "player_keep_props") => p.player_keep_props = b(),
                ("cheats", "player_stealth_stance") => p.player_stealth_stance = b(),
                ("cheats", "player_zero_g_ragdoll") => p.player_zero_g_ragdoll = b(),
                ("cheats", "player_no_open_carry_panic") => p.player_no_open_carry_panic = b(),
                ("cheats", "player_one_shot_npcs") => p.player_one_shot_npcs = b(),
                ("cheats", "player_parachute_glide") => p.player_parachute_glide = b(),
                ("cheats", "player_scuba_dive") => p.player_scuba_dive = b(),
                ("cheats", "player_eagle_eye") => p.player_eagle_eye = b(),
                ("cheats", "body_fat") => {
                    if let Some(val) = f(-1.0, 1.0) {
                        p.body_fat = val;
                    }
                }
                ("cheats", "body_muscle") => {
                    if let Some(val) = f(-0.5, 1.0) {
                        p.body_muscle = val;
                    }
                }
                ("cheats", "body_muscle_def") => {
                    if let Some(val) = f(0.0, 1.5) {
                        p.body_muscle_def = val;
                    }
                }
                ("cheats", "body_physique_scale") => {
                    if let Some(val) = f(0.75, 1.35) {
                        p.body_physique_scale = val;
                    }
                }
                ("cheats", "lock_body_physique") => p.lock_body_physique = b(),
                ("cheats", "veh_horn_boost") => p.veh_horn_boost = b(),
                ("cheats", "veh_car_jump") => p.veh_car_jump = b(),
                ("cheats", "veh_super_brake") => p.veh_super_brake = b(),
                ("cheats", "veh_sticky_tires") => p.veh_sticky_tires = b(),
                ("cheats", "veh_drive_on_water") => p.veh_drive_on_water = b(),
                ("cheats", "veh_super_downforce") => p.veh_super_downforce = b(),
                ("cheats", "veh_ramp_plow") => p.veh_ramp_plow = b(),
                ("cheats", "veh_slipstream") => p.veh_slipstream = b(),
                ("cheats", "veh_radio_muted") => p.veh_radio_muted = b(),
                ("cheats", "veh_weapons") => p.veh_weapons = b(),
                ("cheats", "veh_fly") => p.veh_fly = b(),
                ("cheats", "veh_max_speed") => {
                    if let Some(val) = f(0.0, 220.0) {
                        p.veh_max_speed = val;
                    }
                }
                ("cheats", "veh_slam_z") => {
                    if let Some(val) = f(-0.35, 0.35) {
                        p.veh_slam_z = val;
                    }
                }
                ("cheats", "wep_damage_mult") => {
                    if let Some(val) = f(0.25, 1000.0) {
                        p.wep_damage_mult = val;
                    }
                }
                ("cheats", "wep_explosive_melee") => p.wep_explosive_melee = b(),
                ("cheats", "wep_fast_reload") => p.wep_fast_reload = b(),
                ("cheats", "wep_aimbot") => p.wep_aimbot = b(),
                ("cheats", "wep_triggerbot") => p.wep_triggerbot = b(),
                ("cheats", "wep_tranq_rounds") => p.wep_tranq_rounds = b(),
                ("cheats", "wep_flashlight") => p.wep_flashlight = b(),
                ("cheats", "auto_tp_waypoint") | ("performance", "auto_tp_waypoint") => {
                    p.auto_tp_waypoint = b();
                }
                ("cheats", "world_gravity") | ("performance", "world_gravity") => {
                    if let Some(val) = f(0.05, 2.50) {
                        p.world_gravity = val;
                    }
                }
                ("cheats", "moon_gravity") | ("performance", "moon_gravity") => {
                    p.moon_gravity = b();
                }
                ("cheats", "world_time_scale") | ("performance", "world_time_scale") => {
                    if let Some(val) = f(0.10, 2.00) {
                        p.world_time_scale = val;
                    }
                }
                ("cheats", "sea_level_offset") | ("performance", "sea_level_offset") => {
                    if let Some(val) = f(-50.0, 120.0) {
                        p.sea_level_offset = val;
                    }
                }
                ("cheats", "unlock_cash_caps") => p.unlock_cash_caps = b(),
                ("cheats", "first_person_in_vehicle_only")
                | ("performance", "first_person_in_vehicle_only") => {
                    p.first_person_in_vehicle_only = b();
                }
                ("cheats", "disable_vignette") | ("performance", "disable_vignette") => {
                    p.disable_vignette = b();
                }
                ("cheats", "disable_dof") | ("performance", "disable_dof") => {
                    p.disable_dof = b();
                }
                ("cheats", "disable_lens_flare")
                | ("performance", "disable_lens_flare")
                | ("visuals", "disable_lens_flare") => {
                    p.disable_lens_flare = b();
                }
                ("cheats", "big_minimap") | ("performance", "big_minimap") => {
                    p.big_minimap = b();
                }
                ("cheats", "radar_zoom_scale") | ("performance", "radar_zoom_scale") => {
                    if let Some(val) = f(0.25, 4.0) {
                        p.radar_zoom_scale = val;
                    }
                }
                ("cheats", "veh_infinite_nitro")
                | ("cheats", "infinite_nitro")
                | ("performance", "veh_infinite_nitro") => {
                    p.veh_infinite_nitro = b();
                }
                ("cheats", "wep_no_recoil_perfect_acc")
                | ("cheats", "no_recoil_perfect_acc") => {
                    p.wep_no_recoil_perfect_acc = b();
                }
                ("cheats", "wep_anywhere") | ("cheats", "weapons_anywhere") => {
                    p.wep_anywhere = b();
                }
                ("cheats", "hurt_protected_npcs") => {
                    p.hurt_protected_npcs = b();
                }
                ("cheats", "multi_dismember")
                | ("cheats", "multi_dismemberment")
                | ("weapons", "multi_dismember") => {
                    p.multi_dismember = b();
                }
                ("cheats", "dismember_filter_mode")
                | ("weapons", "dismember_filter_mode") => {
                    if let Ok(m) = v.trim().parse::<u8>() {
                        p.dismember_filter_mode = m.min(2);
                    }
                }
                ("cheats", "carry_dismembered_corpses")
                | ("gameplay", "carry_dismembered_corpses") => {
                    p.carry_dismembered_corpses = b();
                }
                ("cheats", "lock_custom_grooming")
                | ("player", "lock_custom_grooming") => {
                    p.lock_custom_grooming = b();
                }
                ("cheats", "disable_hunger_tiredness")
                | ("player", "disable_hunger_tiredness") => {
                    p.disable_hunger_tiredness = b();
                }
                ("cheats", "hide_back_weapons")
                | ("weapons", "hide_back_weapons") => {
                    p.hide_back_weapons = b();
                }
                ("cheats", "all_weapons_driveby")
                | ("weapons", "all_weapons_driveby") => {
                    p.all_weapons_driveby = b();
                }
                _ => {}
            }
        }
        if p.body_height_cm == 180
            && (p.body_physique_scale - 1.0).abs() < 0.01
            && (p.player_scale - 1.0).abs() < 0.01
        {
            p.body_height_cm = 0;
        }
        p
    }

    pub fn format_ini(&self) -> String {
        let b = |v: bool| if v { "true" } else { "false" };
        format!(
            "# KARMA DX12 Startup Preset (auto-applied on boot when [startup_preset] auto_apply = true)\n\
             # Chaos Randomizer, Zombie Mode, and FreeCam are intentionally excluded for boot safety.\n\n\
             [performance]\n\
             lod_scale = {:.2}\n\
             ped_density = {:.2}\n\
             veh_density = {:.2}\n\
             disable_all_traffic = {}\n\
             disable_all_npcs = {}\n\
             weather_locked = {}\n\
             weather_id = {}\n\
             time_paused = {}\n\
             time_sync_system = {}\n\
             time_hour = {}\n\
             time_minute = {}\n\
             clock_speed_idx = {}\n\
             cam_fov_deg = {:.1}\n\
             vision_preset = {}\n\
             ssao_strength = {:.2}\n\n\
             [cheats]\n\
             player_invincible = {}\n\
             player_never_wanted = {}\n\
             player_inf_stamina = {}\n\
             player_no_ragdoll = {}\n\
             player_no_hit_reactions = {}\n\
             player_super_swim = {}\n\
             player_seatbelt = {}\n\
             player_never_drown = {}\n\
             player_inf_cores_special = {}\n\
             player_auto_clean = {}\n\
             player_ignored = {}\n\
             player_no_witnesses = {}\n\
             player_bulletproof_in_veh = {}\n\
             player_cctv_stealth = {}\n\
             disable_clone_key = {}\n\
             disable_veh_tracker = {}\n\
             wep_inf_ammo = {}\n\
             wep_no_reload = {}\n\
             wep_one_hit = {}\n\
             wep_explosive = {}\n\
             wep_fire = {}\n\
             wep_no_degradation = {}\n\
             wep_engine_rapid_fire = {}\n\
             wep_engine_rapid_fire_mult = {:.2}\n\
             veh_invincible = {}\n\
             veh_auto_repair = {}\n\
             veh_inf_fuel = {}\n\
             veh_auto_flip = {}\n\
             veh_bulletproof_tires = {}\n\
             veh_drift_mode = {}\n\
             veh_rainbow = {}\n\
             veh_neon_enabled = {}\n\
             veh_rainbow_neon = {}\n\
             veh_power_mult = {:.2}\n\
             veh_grip_mult = {:.2}\n\
             veh_fuel_rate = {:.2}\n\
             player_super_run = {}\n\
             player_super_jump = {}\n\
             player_scale = {:.2}\n\
             body_height_cm = {}\n\
             rel_locked = {}\n\
             temp_locked = {}\n\
             temp_target_idx = {}\n\
             temp_raw_score = {:.2}\n\
             reveal_full_map = {}\n\
             disable_cinematic_slowmo = {}\n\
             disable_veh_cam_autocenter = {}\n\
             player_leave_engine_on = {}\n\
             player_no_auto_holster = {}\n\
             player_no_melee_ko = {}\n\
             player_keep_props = {}\n\
             player_stealth_stance = {}\n\
             player_zero_g_ragdoll = {}\n\
             player_no_open_carry_panic = {}\n\
             player_one_shot_npcs = {}\n\
             player_parachute_glide = {}\n\
             player_scuba_dive = {}\n\
             player_eagle_eye = {}\n\
             body_fat = {:.2}\n\
             body_muscle = {:.2}\n\
             body_muscle_def = {:.2}\n\
             body_physique_scale = {:.2}\n\
             lock_body_physique = {}\n\
             veh_horn_boost = {}\n\
             veh_car_jump = {}\n\
             veh_super_brake = {}\n\
             veh_sticky_tires = {}\n\
             veh_drive_on_water = {}\n\
             veh_super_downforce = {}\n\
             veh_ramp_plow = {}\n\
             veh_slipstream = {}\n\
             veh_radio_muted = {}\n\
             veh_weapons = {}\n\
             veh_fly = {}\n\
             veh_max_speed = {:.1}\n\
             veh_slam_z = {:.2}\n\
             wep_damage_mult = {:.2}\n\
             wep_explosive_melee = {}\n\
             wep_fast_reload = {}\n\
             wep_aimbot = {}\n\
             wep_triggerbot = {}\n\
             wep_tranq_rounds = {}\n\
             wep_flashlight = {}\n\
             auto_tp_waypoint = {}\n\
             world_gravity = {:.2}\n\
             moon_gravity = {}\n\
             world_time_scale = {:.2}\n\
             sea_level_offset = {:.2}\n\
             unlock_cash_caps = {}\n\
             first_person_in_vehicle_only = {}\n\
             disable_vignette = {}\n\
             disable_dof = {}\n\
             disable_lens_flare = {}\n\
             big_minimap = {}\n\
             radar_zoom_scale = {:.2}\n\
             veh_infinite_nitro = {}\n\
             wep_no_recoil_perfect_acc = {}\n\
             wep_anywhere = {}\n\
             hurt_protected_npcs = {}\n\
             multi_dismember = {}\n\
             dismember_filter_mode = {}\n\
             carry_dismembered_corpses = {}\n\
             lock_custom_grooming = {}\n\
             disable_hunger_tiredness = {}\n\
             hide_back_weapons = {}\n\
             all_weapons_driveby = {}\n",
            self.lod_scale.clamp(0.10, 3.00),
            self.ped_density.clamp(0.0, 3.0),
            self.veh_density.clamp(0.0, 3.0),
            b(self.disable_all_traffic),
            b(self.disable_all_npcs),
            b(self.weather_locked),
            self.weather_id.clamp(-1, 95),
            b(self.time_paused),
            b(self.time_sync_system),
            self.time_hour.clamp(-1, 23),
            self.time_minute.clamp(0, 59),
            self.clock_speed_idx.min(4),
            self.cam_fov_deg.clamp(0.0, 115.0),
            self.vision_preset.min(15),
            self.ssao_strength.clamp(0.0, 2.5),
            b(self.player_invincible),
            b(self.player_never_wanted),
            b(self.player_inf_stamina),
            b(self.player_no_ragdoll),
            b(self.player_no_hit_reactions),
            b(self.player_super_swim),
            b(self.player_seatbelt),
            b(self.player_never_drown),
            b(self.player_inf_cores_special),
            b(self.player_auto_clean),
            b(self.player_ignored),
            b(self.player_no_witnesses),
            b(self.player_bulletproof_in_veh),
            b(self.player_cctv_stealth),
            b(self.disable_clone_key),
            b(self.disable_veh_tracker),
            b(self.wep_inf_ammo),
            b(self.wep_no_reload),
            b(self.wep_one_hit),
            b(self.wep_explosive),
            b(self.wep_fire),
            b(self.wep_no_degradation),
            b(self.wep_engine_rapid_fire),
            self.wep_engine_rapid_fire_mult.clamp(1.0, 10.0),
            b(self.veh_invincible),
            b(self.veh_auto_repair),
            b(self.veh_inf_fuel),
            b(self.veh_auto_flip),
            b(self.veh_bulletproof_tires),
            b(self.veh_drift_mode),
            b(self.veh_rainbow),
            b(self.veh_neon_enabled),
            b(self.veh_rainbow_neon),
            self.veh_power_mult.clamp(0.5, 10.0),
            self.veh_grip_mult.clamp(0.25, 2.50),
            self.veh_fuel_rate.clamp(0.0, 5.0),
            b(self.player_super_run),
            b(self.player_super_jump),
            self.player_scale.clamp(0.45, 2.00),
            sanitize_body_height_cm(self.body_height_cm),
            b(self.rel_locked),
            b(self.temp_locked),
            self.temp_target_idx.min(2),
            self.temp_raw_score.clamp(-1000.0, 1000.0),
            b(self.reveal_full_map),
            b(self.disable_cinematic_slowmo),
            b(self.disable_veh_cam_autocenter),
            b(self.player_leave_engine_on),
            b(self.player_no_auto_holster),
            b(self.player_no_melee_ko),
            b(self.player_keep_props),
            b(self.player_stealth_stance),
            b(self.player_zero_g_ragdoll),
            b(self.player_no_open_carry_panic),
            b(self.player_one_shot_npcs),
            b(self.player_parachute_glide),
            b(self.player_scuba_dive),
            b(self.player_eagle_eye),
            self.body_fat.clamp(-1.0, 1.0),
            self.body_muscle.clamp(-0.5, 1.0),
            self.body_muscle_def.clamp(0.0, 1.5),
            self.body_physique_scale.clamp(0.75, 1.35),
            b(self.lock_body_physique),
            b(self.veh_horn_boost),
            b(self.veh_car_jump),
            b(self.veh_super_brake),
            b(self.veh_sticky_tires),
            b(self.veh_drive_on_water),
            b(self.veh_super_downforce),
            b(self.veh_ramp_plow),
            b(self.veh_slipstream),
            b(self.veh_radio_muted),
            b(self.veh_weapons),
            b(self.veh_fly),
            self.veh_max_speed.clamp(0.0, 220.0),
            self.veh_slam_z.clamp(-0.35, 0.35),
            self.wep_damage_mult.clamp(0.25, 1000.0),
            b(self.wep_explosive_melee),
            b(self.wep_fast_reload),
            b(self.wep_aimbot),
            b(self.wep_triggerbot),
            b(self.wep_tranq_rounds),
            b(self.wep_flashlight),
            b(self.auto_tp_waypoint),
            self.world_gravity.clamp(0.05, 2.50),
            b(self.moon_gravity),
            self.world_time_scale.clamp(0.10, 2.00),
            self.sea_level_offset.clamp(-50.0, 120.0),
            b(self.unlock_cash_caps),
            b(self.first_person_in_vehicle_only),
            b(self.disable_vignette),
            b(self.disable_dof),
            b(self.disable_lens_flare),
            b(self.big_minimap),
            self.radar_zoom_scale.clamp(0.25, 4.0),
            b(self.veh_infinite_nitro),
            b(self.wep_no_recoil_perfect_acc),
            b(self.wep_anywhere),
            b(self.hurt_protected_npcs),
            b(self.multi_dismember),
            self.dismember_filter_mode.min(2),
            b(self.carry_dismembered_corpses),
            b(self.lock_custom_grooming),
            b(self.disable_hunger_tiredness),
            b(self.hide_back_weapons),
            b(self.all_weapons_driveby),
        )
    }
}

fn parse_u8(v: &str, out: &mut u8) {
    if let Ok(n) = v.parse::<u8>() {
        *out = n;
    }
}

use std::sync::OnceLock;

static DEFAULT_STUFF_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Sets a fallback `karmaStuff` directory (e.g. beside a loaded proxy DLL) used when
/// `KARMA_DX12_DIR` / `KARMA_DX12_DATA_DIR` are unset.
pub fn set_default_stuff_dir(dir: PathBuf) {
    crate::coop::probe_pending_auto_join(&dir);
    let _ = DEFAULT_STUFF_DIR.set(dir);
}

/// Resolves the `karmaStuff` directory beside the configured data dir, proxy DLL, or exe.
pub fn resolve_stuff_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("KARMA_DX12_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(data) = std::env::var_os("KARMA_DX12_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(data).join("karmaStuff");
    }
    if let Some(dir) = DEFAULT_STUFF_DIR.get() {
        return dir.clone();
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("karmaStuff")))
        .unwrap_or_else(|| PathBuf::from("karmaStuff"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn population_and_proxy_log_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.disable_all_npcs);
        assert!(!cfg.disable_all_traffic);
        assert!((cfg.ped_density - 1.0).abs() < 1e-6);
        assert!((cfg.veh_density - 1.0).abs() < 1e-6);
        assert!(cfg.proxy_log_enabled);

        cfg.disable_all_npcs = true;
        cfg.disable_all_traffic = true;
        cfg.ped_density = 2.75;
        cfg.veh_density = 0.25;
        cfg.proxy_log_enabled = false;

        let ini = cfg.format_ini();
        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.disable_all_npcs);
        assert!(parsed.disable_all_traffic);
        assert!((parsed.ped_density - 2.75).abs() < 1e-3);
        assert!((parsed.veh_density - 0.25).abs() < 1e-3);
        assert!(!parsed.proxy_log_enabled);
    }

    #[test]
    fn population_density_clamps_safely() {
        let ini = "[world]\nped_density = 99.5\nveh_density = -4.2\n";
        let parsed = KARMAConfig::parse_ini(ini);
        assert!((parsed.ped_density - 3.0).abs() < 1e-6);
        assert!((parsed.veh_density - 0.0).abs() < 1e-6);
    }

    #[test]
    fn wave2_weapon_settings_round_trip_and_clamp() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.modern_ui);
        cfg.modern_ui = false;
        cfg.gravity_gun_dist = 14.0;
        cfg.gravity_gun_force = 110.0;
        cfg.gravity_gun_include_props = false;
        cfg.car_launch_speed = 125.0;
        cfg.car_launch_random = false;

        let parsed = KARMAConfig::parse_ini(&cfg.format_ini());
        assert!(!parsed.modern_ui);
        assert!((parsed.gravity_gun_dist - 14.0).abs() < 1e-3);
        assert!((parsed.gravity_gun_force - 110.0).abs() < 1e-3);
        assert!(!parsed.gravity_gun_include_props);
        assert!((parsed.car_launch_speed - 125.0).abs() < 1e-3);
        assert!(!parsed.car_launch_random);

        let clamped = KARMAConfig::parse_ini(
            "[weapons]\ngravity_gun_dist = 999.0\ngravity_gun_force = 1.0\ncar_launch_speed = -50.0\n",
        );
        assert!((clamped.gravity_gun_dist - 25.0).abs() < 1e-6);
        assert!((clamped.gravity_gun_force - 25.0).abs() < 1e-6);
        assert!((clamped.car_launch_speed - 40.0).abs() < 1e-6);
    }

    #[test]
    fn permanent_skin_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.permanent_skin_enabled);
        assert_eq!(cfg.permanent_skin_hash64, 0);

        cfg.permanent_skin_enabled = true;
        cfg.permanent_skin_hash64 = 0x1234_5678_9ABC_DEF0;
        cfg.disable_clone_key = true;
        assert!(cfg.startup_toast);
        assert!(cfg.plugins_enabled);
        cfg.startup_toast = false;
        cfg.plugins_enabled = false;
        let parsed = KARMAConfig::parse_ini(&cfg.format_ini());
        assert!(parsed.permanent_skin_enabled);
        assert_eq!(parsed.permanent_skin_hash64, 0x1234_5678_9ABC_DEF0);
        assert!(parsed.disable_clone_key);
        assert!(!parsed.startup_toast);
        assert!(!parsed.plugins_enabled);
    }

    #[test]
    fn startup_preset_and_controller_glyphs_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert_eq!(cfg.controller_glyphs, 0);
        assert!(cfg.startup_preset_auto_apply);
        assert_eq!(cfg.language, "en");
        assert!(cfg.keep_weapons_on_model_change);
        assert_eq!(cfg.coop_port, 7788);
        cfg.controller_glyphs = 2;
        cfg.startup_preset_auto_apply = false;
        cfg.language = "pt-BR".to_owned();
        cfg.keep_weapons_on_model_change = false;
        cfg.coop_player_name = "Buddy".to_owned();
        cfg.coop_last_peer = "[2001:db8::1]:7788".to_owned();
        cfg.coop_port = 8899;
        let parsed = KARMAConfig::parse_ini(&cfg.format_ini());
        assert_eq!(parsed.controller_glyphs, 2);
        assert!(!parsed.startup_preset_auto_apply);
        assert_eq!(parsed.language, "pt-BR");
        assert!(!parsed.keep_weapons_on_model_change);
        assert_eq!(parsed.coop_player_name, "Buddy");
        assert_eq!(parsed.coop_last_peer, "[2001:db8::1]:7788");
        assert_eq!(parsed.coop_port, 8899);

        let dir = std::env::temp_dir().join(format!(
            "karma_startup_preset_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let preset = StartupPreset {
            lod_scale: 0.50,
            ped_density: 0.25,
            veh_density: 0.30,
            disable_all_traffic: true,
            disable_all_npcs: false,
            weather_locked: true,
            weather_id: 3,
            time_paused: true,
            time_hour: 18,
            time_minute: 45,
            cam_fov_deg: 85.0,
            vision_preset: 4,
            ssao_strength: 0.85,
            player_invincible: true,
            player_never_wanted: true,
            player_inf_stamina: true,
            player_no_ragdoll: true,
            disable_clone_key: true,
            disable_veh_tracker: true,
            wep_inf_ammo: true,
            wep_no_reload: true,
            veh_invincible: true,
            player_super_run: true,
            player_super_jump: false,
            player_scale: 1.15,
            body_height_cm: 195,
            rel_locked: true,
            temp_locked: true,
            temp_target_idx: 1,
            temp_raw_score: 42.5,
            reveal_full_map: true,
            player_no_hit_reactions: true,
            player_super_swim: true,
            player_seatbelt: true,
            body_muscle_def: 1.0,
            unlock_cash_caps: true,
            veh_auto_repair: true,
            veh_rainbow: true,
            wep_one_hit: true,
            wep_no_degradation: true,
            wep_engine_rapid_fire: true,
            wep_engine_rapid_fire_mult: 6.0,
            ..StartupPreset::default()
        };
        assert!(!StartupPreset::exists(&dir));
        preset.save(&dir).expect("save preset");
        assert!(StartupPreset::exists(&dir));
        let loaded = StartupPreset::load(&dir).expect("load preset");
        assert_eq!(loaded, preset);
        assert!(StartupPreset::clear(&dir));
        assert!(!StartupPreset::exists(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cinematic_bars_never_persists_across_restarts() {
        let dir = std::env::temp_dir().join(format!(
            "karma_cfg_bars_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        // Even if a user saved or manually wrote `cinematic_bars = true`, restart always starts clean!
        let mut cfg = KARMAConfig::default();
        cfg.cinematic_bars = true;
        cfg.save(&dir).expect("save config");
        let loaded_saved = KARMAConfig::load(&dir);
        assert!(!loaded_saved.cinematic_bars);

        std::fs::write(
            dir.join("karmaConfig.ini"),
            "[settings]\ncinematic_bars = true\n[hud]\ncinematic_bars = true\n",
        )
        .expect("write legacy ini");
        let loaded_legacy = KARMAConfig::load(&dir);
        assert!(!loaded_legacy.cinematic_bars);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v310_animal_jump_and_freecam_mouse_look_round_trip_and_clamp() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.animal_jump);
        assert!(!cfg.r3_random_voice);
        assert!(!cfg.no_hit_reactions);
        assert!(cfg.freecam_mouse_look);
        assert!((cfg.freecam_mouse_sens - 1.0).abs() < 1e-6);

        cfg.animal_jump = false;
        cfg.r3_random_voice = true;
        cfg.no_hit_reactions = true;
        cfg.freecam_mouse_look = false;
        cfg.freecam_mouse_sens = 2.3;
        let ini = cfg.format_ini();
        assert!(ini.contains("[gameplay]"));
        assert!(ini.contains("animal_jump = false"));
        assert!(ini.contains("r3_random_voice = true"));
        assert!(ini.contains("no_hit_reactions = true"));
        assert!(ini.contains("[camera]"));
        assert!(ini.contains("freecam_mouse_look = false"));
        assert!(ini.contains("freecam_mouse_sens = 2.3"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(!parsed.animal_jump);
        assert!(parsed.r3_random_voice);
        assert!(parsed.no_hit_reactions);
        assert!(!parsed.freecam_mouse_look);
        assert!((parsed.freecam_mouse_sens - 2.3).abs() < 1e-5);

        let hi = KARMAConfig::parse_ini("[camera]\nfreecam_mouse_sens = 99.0\n");
        assert!((hi.freecam_mouse_sens - 3.0).abs() < 1e-6);
        let lo = KARMAConfig::parse_ini("[camera]\nfreecam_mouse_sens = 0.01\n");
        assert!((lo.freecam_mouse_sens - 0.2).abs() < 1e-6);
        let nan = KARMAConfig::parse_ini("[camera]\nfreecam_mouse_sens = NaN\n");
        assert!((nan.freecam_mouse_sens - 1.0).abs() < 1e-6);
    }

    #[test]
    fn v312_block_all_input_and_disable_cinematic_slowmo_round_trip() {
        let _guard = crate::TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.block_all_game_input_while_open);
        assert!(!cfg.disable_cinematic_slowmo);

        cfg.block_all_game_input_while_open = false;
        cfg.disable_cinematic_slowmo = true;
        let ini = cfg.format_ini();
        assert!(ini.contains("block_all_game_input_while_open = false"));
        assert!(ini.contains("disable_cinematic_slowmo = true"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(!parsed.block_all_game_input_while_open);
        assert!(parsed.disable_cinematic_slowmo);

        set_block_all_game_input_while_open(false);
        assert!(!block_all_game_input_while_open());
        set_block_all_game_input_while_open(true);
        assert!(block_all_game_input_while_open());

        let mut p = StartupPreset::default();
        assert!(!p.disable_cinematic_slowmo);
        p.disable_cinematic_slowmo = true;
        let p_ini = p.format_ini();
        assert!(p_ini.contains("disable_cinematic_slowmo = true"));
        let p_parsed = StartupPreset::parse_ini(&p_ini);
        assert!(p_parsed.disable_cinematic_slowmo);
    }

    #[test]
    fn v314_disable_veh_cam_autocenter_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.disable_veh_cam_autocenter);
        cfg.disable_veh_cam_autocenter = true;
        let ini = cfg.format_ini();
        assert!(ini.contains("[camera]"));
        assert!(ini.contains("disable_veh_cam_autocenter = true"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.disable_veh_cam_autocenter);

        let mut p = StartupPreset::default();
        assert!(!p.disable_veh_cam_autocenter);
        p.disable_veh_cam_autocenter = true;
        let p_ini = p.format_ini();
        assert!(p_ini.contains("disable_veh_cam_autocenter = true"));
        let p_parsed = StartupPreset::parse_ini(&p_ini);
        assert!(p_parsed.disable_veh_cam_autocenter);
    }

    #[test]
    fn v319_config_god_keep_dirt_npc_health_and_custom_binds_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.god_keep_dirt_blood);
        assert!(!cfg.telekinesis_unarmed_lt);
        assert!((cfg.npc_health_mult - 1.0).abs() < 1e-4);
        assert_eq!(cfg.custom_binds, [0u8; CUSTOM_KEYBIND_COUNT]);

        cfg.god_keep_dirt_blood = true;
        cfg.telekinesis_unarmed_lt = true;
        cfg.npc_health_mult = 4.5;
        cfg.speedo_kph = true;
        cfg.custom_binds[0] = 0x52; // R (Ragdoll)
        cfg.custom_binds[1] = 0x73; // F4 (No-Clip)
        cfg.custom_binds[9] = 0x58; // X (Spawn Last Vehicle)
        let ini = cfg.format_ini();
        assert!(ini.contains("god_keep_dirt_blood = true"));
        assert!(ini.contains("telekinesis_unarmed_lt = true"));
        assert!(ini.contains("npc_health_mult = 4.50"));
        assert!(ini.contains("[keybinds]"));
        assert!(ini.contains("ragdoll = R"));
        assert!(ini.contains("spawn_last_veh = X"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.god_keep_dirt_blood);
        assert!(parsed.telekinesis_unarmed_lt);
        assert!((parsed.npc_health_mult - 4.5).abs() < 1e-3);
        assert!(parsed.speedo_kph);
        assert_eq!(parsed.custom_binds[0], 0x52);
        assert_eq!(parsed.custom_binds[1], 0x73);
        assert_eq!(parsed.custom_binds[9], 0x58);
        assert_eq!(parsed.custom_binds[2], 0);

        let clamped = KARMAConfig::parse_ini("[gameplay]\nnpc_health_mult = 999.0\n");
        assert!((clamped.npc_health_mult - 10.0).abs() < 1e-3);
    }

    #[test]
    fn v322_config_hold_crouch_prone_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.hold_crouch_prone);
        cfg.hold_crouch_prone = true;
        let ini = cfg.format_ini();
        assert!(ini.contains("hold_crouch_prone = true"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.hold_crouch_prone);
    }

    #[test]
    fn v323_config_fp_profiles_veh_cam_shift_and_display_4k_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!((cfg.fp_blend_speed - 10.0).abs() < 1e-4);
        assert!(!cfg.veh_cam_shift_enabled);
        assert!((cfg.veh_cam_brake_shift - 0.22).abs() < 1e-4);
        assert!((cfg.veh_cam_accel_shift - 0.14).abs() < 1e-4);
        assert!((cfg.veh_cam_shift_damping - 1.0).abs() < 1e-4);
        assert!(cfg.veh_cam_shift_3p);
        assert!((cfg.menu_scale - 1.0).abs() < 1e-4);
        assert_eq!(cfg.crisp_4k_mode, 0);
        assert!(cfg.aspect_safe_ui);
        assert_eq!(cfg.hdr_ui_nits, 200);

        // Mutate all 8 FP profiles (Native + Custom across 4 scenarios), vehicle inertia shift, and Display & 4K!
        for i in 0..4 {
            cfg.native_fp_profiles[i] = FpScenarioProfile {
                off_x: -0.10 + (i as f32) * 0.05,
                off_y: 0.05 - (i as f32) * 0.03,
                off_z: 0.02 * (i as f32),
                fov: if i == 0 { 0.0 } else { 70.0 + (i as f32) * 8.0 },
            };
            cfg.custom_fp_profiles[i] = FpScenarioProfile {
                off_x: 0.04 * (i as f32),
                off_y: -0.05 * (i as f32),
                off_z: 0.03 + (i as f32) * 0.02,
                fov: 75.0 + (i as f32) * 6.0,
            };
        }
        cfg.fp_blend_speed = 14.5;
        cfg.veh_cam_shift_enabled = true;
        cfg.veh_cam_brake_shift = 0.34;
        cfg.veh_cam_accel_shift = -0.16;
        cfg.veh_cam_shift_damping = 1.35;
        cfg.veh_cam_shift_3p = false;
        cfg.menu_scale = 1.25;
        cfg.crisp_4k_mode = 1;
        cfg.aspect_safe_ui = false;
        cfg.hdr_ui_nits = 310;

        let ini = cfg.format_ini();
        assert!(ini.contains("[camera]"));
        assert!(ini.contains("[display]"));
        assert!(ini.contains("native_fp_drive_fov = 94.0"));
        assert!(ini.contains("custom_fp_aim_fov = 87.0"));
        assert!(ini.contains("veh_cam_shift_enabled = true"));
        assert!(ini.contains("veh_cam_accel_shift = -0.160"));
        assert!(ini.contains("menu_scale = 1.25"));
        assert!(ini.contains("crisp_4k_mode = on"));
        assert!(ini.contains("aspect_safe_ui = false"));
        assert!(ini.contains("hdr_ui_nits = 310"));

        let parsed = KARMAConfig::parse_ini(&ini);
        for i in 0..4 {
            assert!((parsed.native_fp_profiles[i].off_x - cfg.native_fp_profiles[i].off_x).abs() < 1e-3);
            assert!((parsed.native_fp_profiles[i].off_y - cfg.native_fp_profiles[i].off_y).abs() < 1e-3);
            assert!((parsed.native_fp_profiles[i].off_z - cfg.native_fp_profiles[i].off_z).abs() < 1e-3);
            assert!((parsed.native_fp_profiles[i].fov - cfg.native_fp_profiles[i].fov).abs() < 0.2);
            assert!((parsed.custom_fp_profiles[i].off_x - cfg.custom_fp_profiles[i].off_x).abs() < 1e-3);
            assert!((parsed.custom_fp_profiles[i].off_y - cfg.custom_fp_profiles[i].off_y).abs() < 1e-3);
            assert!((parsed.custom_fp_profiles[i].off_z - cfg.custom_fp_profiles[i].off_z).abs() < 1e-3);
            assert!((parsed.custom_fp_profiles[i].fov - cfg.custom_fp_profiles[i].fov).abs() < 0.2);
        }
        assert!((parsed.fp_blend_speed - 14.5).abs() < 0.1);
        assert!(parsed.veh_cam_shift_enabled);
        assert!((parsed.veh_cam_brake_shift - 0.34).abs() < 1e-3);
        assert!((parsed.veh_cam_accel_shift + 0.16).abs() < 1e-3);
        assert!((parsed.veh_cam_shift_damping - 1.35).abs() < 1e-2);
        assert!(!parsed.veh_cam_shift_3p);
        assert!((parsed.menu_scale - 1.25).abs() < 1e-2);
        assert_eq!(parsed.crisp_4k_mode, 1);
        assert!(!parsed.aspect_safe_ui);
        assert_eq!(parsed.hdr_ui_nits, 310);

        // Out-of-range clamping safety!
        let clamped = KARMAConfig::parse_ini(
            "[camera]\nfp_blend_speed = 999.0\nveh_cam_brake_shift = 9.0\nveh_cam_accel_shift = -9.0\n[display]\nmenu_scale = 5.0\nhdr_ui_nits = 9000\ncrisp_4k_mode = off\n",
        );
        assert!((clamped.fp_blend_speed - 25.0).abs() < 1e-2);
        assert!((clamped.veh_cam_brake_shift - 0.45).abs() < 1e-3);
        assert!((clamped.veh_cam_accel_shift + 0.45).abs() < 1e-3);
        assert!((clamped.menu_scale - 1.40).abs() < 1e-3);
        assert_eq!(clamped.hdr_ui_nits, 400);
        assert_eq!(clamped.crisp_4k_mode, 2);
    }

    #[test]
    fn v330_config_coop_v4_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert_eq!(cfg.coop_relay_addr, "127.0.0.1:27019");
        assert!(cfg.coop_auto_tp_host);
        assert!(!cfg.coop_friendly_fire);
        assert!(cfg.coop_story_sync);
        assert!(cfg.coop_show_compass);
        assert!(cfg.coop_show_chat);

        cfg.coop_relay_addr = "relay.example.net:27019".to_owned();
        cfg.coop_auto_tp_host = false;
        cfg.coop_friendly_fire = true;
        cfg.coop_story_sync = false;
        cfg.coop_show_compass = false;
        cfg.coop_show_chat = false;

        let ini = cfg.format_ini();
        let parsed = KARMAConfig::parse_ini(&ini);
        assert_eq!(parsed.coop_relay_addr, "relay.example.net:27019");
        assert!(!parsed.coop_auto_tp_host);
        assert!(parsed.coop_friendly_fire);
        assert!(!parsed.coop_story_sync);
        assert!(!parsed.coop_show_compass);
        assert!(!parsed.coop_show_chat);
    }

    #[test]
    fn v350_config_coop_region_story_wanted_and_description_bar_defaults() {
        // Fresh-install defaults (`v3.5.0`): Description Bar ON, Relay Region auto, Story Wanted Sync OFF.
        let mut cfg = KARMAConfig::default();
        assert!(cfg.show_description_bar);
        assert_eq!(cfg.coop_relay_region, "auto");
        assert!(!cfg.coop_story_sync_wanted);

        // Explicit user overrides must survive round-trip and never be clobbered.
        cfg.show_description_bar = false;
        cfg.coop_relay_region = "eu-central".to_owned();
        cfg.coop_story_sync_wanted = true;
        let ini = cfg.format_ini();
        assert!(ini.contains("show_description_bar = false"));
        assert!(ini.contains("coop_relay_region = eu-central"));
        assert!(ini.contains("coop_story_sync_wanted = true"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(!parsed.show_description_bar);
        assert_eq!(parsed.coop_relay_region, "eu-central");
        assert!(parsed.coop_story_sync_wanted);

        // Concise `[coop]` aliases (`relay_region`, `story_sync_wanted`) also parse cleanly.
        let alias = KARMAConfig::parse_ini(
            "[hud]\nshow_description_bar = false\n[coop]\nrelay_region = sa\nstory_sync_wanted = true\n",
        );
        assert!(!alias.show_description_bar);
        assert_eq!(alias.coop_relay_region, "sa");
        assert!(alias.coop_story_sync_wanted);
    }

    #[test]
    fn v332_pad_open_combo_and_custom_cash_cap_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.pad_open_combo_enabled);
        assert_eq!(cfg.pad_open_combo_mask, PAD_OPEN_COMBO_DEFAULT);
        assert_eq!(cfg.pad_open_combo_mask, 0x0800 | 0x0080); // RB + D-Pad Down
        assert_eq!(cfg.custom_cash_cap, CUSTOM_CASH_CAP_DEFAULT);
        assert_eq!(format_pad_combo_name(PAD_OPEN_COMBO_DEFAULT, false), "RB + D-Pad Down");
        assert_eq!(format_pad_combo_name(PAD_OPEN_COMBO_DEFAULT, true), "R1 + D-Pad Down");
        assert_eq!(format_pad_combo_pill(PAD_OPEN_COMBO_DEFAULT, false), "RB + ▼");
        assert_eq!(format_pad_combo_pill(PAD_OPEN_COMBO_DEFAULT, true), "R1 + ▼");
        // Single-bit / zero mask must sanitize back to safe 2-button default.
        assert_eq!(sanitize_pad_open_combo_mask(0), PAD_OPEN_COMBO_DEFAULT);
        assert_eq!(sanitize_pad_open_combo_mask(0x0800), PAD_OPEN_COMBO_DEFAULT);
        assert_eq!(sanitize_pad_open_combo_mask(0x0400 | 0x0800), 0x0400 | 0x0800);

        cfg.pad_open_combo_enabled = false;
        cfg.pad_open_combo_mask = 0x1000 | 0x2000; // L3 + R3
        cfg.custom_cash_cap = 500_000;
        let ini = cfg.format_ini();
        assert!(ini.contains("pad_open_combo_enabled = false"));
        assert!(ini.contains("pad_open_combo_mask = 0x3000"));
        assert!(ini.contains("custom_cash_cap = 500000"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(!parsed.pad_open_combo_enabled);
        assert_eq!(parsed.pad_open_combo_mask, 0x1000 | 0x2000);
        assert_eq!(parsed.custom_cash_cap, 500_000);

        // Out-of-range cash cap clamps safely inside `$1,000..=$250M`.
        let clamped = KARMAConfig::parse_ini("[gameplay]\ncustom_cash_cap = 999999999999\n");
        assert_eq!(clamped.custom_cash_cap, CUSTOM_CASH_CAP_MAX);
        let low = KARMAConfig::parse_ini("[gameplay]\ncustom_cash_cap = 5\n");
        assert_eq!(low.custom_cash_cap, CUSTOM_CASH_CAP_MIN);
    }

    #[test]
    fn v333_parse_ini_strips_utf8_bom_and_round_trips_ui_render_res() {
        assert!(
            KARMAConfig::default().show_previews,
            "v4.1.3: show_previews defaults ON for real vehicle & weapon Cards (zero AI art)"
        );
        let bom_ini = "\u{FEFF}[settings]\nshow_previews = true\nopen_key = 118\n[display]\nui_render_res_mode = 1440p\n";
        let parsed = KARMAConfig::parse_ini(bom_ini);
        assert!(parsed.show_previews, "UTF-8 BOM before [settings] must not drop show_previews!");
        assert_eq!(parsed.open_key_vk, 118);
        assert_eq!(parsed.ui_render_res_mode, 2);
        assert_eq!(parsed.ui_render_res_label(), "1440p (1.33x)");
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(3840, 2160, 0), (3840, 2160));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(2560, 1440, 0), (2560, 1440));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(1920, 1080, 0), (1920, 1080));
        assert_eq!(KARMAConfig::resolve_target_canvas_dims(3840, 2160, 2), (2560, 1440));
    }

    #[test]
    fn v334_custom_savings_cap_and_keep_custom_cash_caps_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert_eq!(cfg.custom_savings_cap, 0);
        assert!(!cfg.keep_custom_cash_caps);
        cfg.custom_cash_cap = 500_000;
        cfg.custom_savings_cap = 100_000;
        cfg.keep_custom_cash_caps = true;
        let ini = cfg.format_ini();
        assert!(ini.contains("custom_savings_cap = 100000"));
        assert!(ini.contains("keep_custom_cash_caps = true"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert_eq!(parsed.custom_cash_cap, 500_000);
        assert_eq!(parsed.custom_savings_cap, 100_000);
        assert!(parsed.keep_custom_cash_caps);

        let follow = KARMAConfig::parse_ini("[gameplay]\ncustom_savings_cap = 0\nkeep_custom_cash_caps = false\n");
        assert_eq!(follow.custom_savings_cap, 0);
        assert!(!follow.keep_custom_cash_caps);
    }

    #[test]
    fn v336_weapon_fuel_corpse_config_round_trip_and_clamp() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.no_recoil_perfect_acc);
        assert_eq!(cfg.dismember_filter_mode, 0);
        assert!(!cfg.infinite_fuel);
        assert!(!cfg.carry_dismembered_corpses);

        cfg.no_recoil_perfect_acc = true;
        cfg.dismember_filter_mode = 2;
        cfg.infinite_fuel = true;
        cfg.carry_dismembered_corpses = true;

        let ini = cfg.format_ini();
        assert!(ini.contains("no_recoil_perfect_acc = true"));
        assert!(ini.contains("dismember_filter_mode = 2"));
        assert!(ini.contains("infinite_fuel = true"));
        assert!(ini.contains("carry_dismembered_corpses = true"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.no_recoil_perfect_acc);
        assert_eq!(parsed.dismember_filter_mode, 2);
        assert!(parsed.infinite_fuel);
        assert!(parsed.carry_dismembered_corpses);

        // Out-of-range dismember_filter_mode clamps strictly to 0..=2!
        let clamped = KARMAConfig::parse_ini("[weapons]\ndismember_filter_mode = 99\n");
        assert_eq!(clamped.dismember_filter_mode, 2);
        let heavy = KARMAConfig::parse_ini("[weapons]\ndismember_filter_mode = heavy\n");
        assert_eq!(heavy.dismember_filter_mode, 1);
    }

    #[test]
    fn v338_ordered_pad_open_combo_symmetry_and_ini_round_trip() {
        // Strictly LB+RB and L3+R3 are symmetric; all other presets are ordered First -> Last!
        assert!(pad_combo_is_symmetric(0x0400 | 0x0800));
        assert!(pad_combo_is_symmetric(0x1000 | 0x2000));
        assert!(!pad_combo_is_symmetric(PAD_OPEN_COMBO_DEFAULT));
        assert!(!pad_combo_is_symmetric(0x0800 | 0x0100));
        assert!(!pad_combo_is_symmetric(0x0400 | 0x0008));

        // Canonical trigger always aligns with rightmost button of `format_pad_combo_name`.
        assert_eq!(pad_combo_trigger_bridge_bit(0x0800 | 0x0080), 0x0080);
        assert_eq!(pad_combo_trigger_bridge_bit(0x0004 | 0x0020), 0x0020);
        assert_eq!(format_pad_combo_name(0x0004 | 0x0020, false), "A + Y");

        // Custom reversed order: hold B (0x0008), then press LB (0x0400) -> trigger = LB!
        let mask = 0x0400 | 0x0008;
        assert_eq!(sanitize_pad_open_combo_trigger(mask, 0x0400), 0x0400);
        assert_eq!(pad_combo_trigger_bridge_bit_ordered(mask, 0x0400), 0x0400);
        assert_eq!(format_pad_combo_name_ordered(mask, 0x0400, false), "B + LB");
        assert_eq!(format_pad_combo_name_ordered(mask, 0x0400, true), "Circle + L1");
        assert_eq!(format_pad_combo_pill_ordered(mask, 0x0400, false), "B + LB");
        assert_eq!(format_pad_combo_pill_ordered(mask, 0x0400, true), "○ + L1");

        // Symmetric combo normalizes any explicit trigger back to 0 (either order).
        assert_eq!(sanitize_pad_open_combo_trigger(0x0400 | 0x0800, 0x0400), 0);
        assert_eq!(sanitize_pad_open_combo_trigger(0x1000 | 0x2000, 0x1000), 0);

        // INI round-trip preserves custom ordered trigger even when trigger key precedes mask!
        let mut cfg = KARMAConfig::default();
        cfg.pad_open_combo_mask = mask;
        cfg.pad_open_combo_trigger = 0x0400;
        let ini = cfg.format_ini();
        assert!(ini.contains("pad_open_combo_mask = 0x0408"));
        assert!(ini.contains("pad_open_combo_trigger = 0x0400"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert_eq!(parsed.pad_open_combo_mask, mask);
        assert_eq!(parsed.pad_open_combo_trigger, 0x0400);

        let rev_order = KARMAConfig::parse_ini(
            "[controls]\npad_open_combo_trigger = 0x0400\npad_open_combo_mask = 0x0408\n",
        );
        assert_eq!(rev_order.pad_open_combo_mask, mask);
        assert_eq!(rev_order.pad_open_combo_trigger, 0x0400);

        // Legacy INI without `pad_open_combo_trigger` defaults cleanly to 0 (canonical order).
        let legacy = KARMAConfig::parse_ini("[controls]\npad_open_combo_mask = 0x0880\n");
        assert_eq!(legacy.pad_open_combo_mask, 0x0880);
        assert_eq!(legacy.pad_open_combo_trigger, 0);
    }

    #[test]
    fn v339_phase2a_fp_in_vehicle_and_protag_body_profiles_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.first_person_in_vehicle_only);
        assert!(cfg.separate_protag_body_profiles);
        assert_eq!(cfg.body_profiles, [BodyProfileConfig::DEFAULT; BODY_PROFILE_COUNT]);

        cfg.first_person_in_vehicle_only = true;
        cfg.separate_protag_body_profiles = false;
        cfg.body_profiles[0] = BodyProfileConfig {
            height_cm: 192,
            fat: 0.25,
            muscle: 0.80,
            muscle_def: 1.15,
            scale: 1.07,
        };
        cfg.body_profiles[1] = BodyProfileConfig {
            height_cm: 168,
            fat: -0.30,
            muscle: 0.45,
            muscle_def: 0.65,
            scale: 0.93,
        };

        let ini = cfg.format_ini();
        assert!(ini.contains("first_person_in_vehicle_only = true"));
        assert!(ini.contains("separate_protag_body_profiles = false"));
        assert!(ini.contains("body_profile_protag_a_height_cm = 192"));
        assert!(ini.contains("body_profile_protag_b_fat = -0.30"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.first_person_in_vehicle_only);
        assert!(!parsed.separate_protag_body_profiles);
        assert_eq!(parsed.body_profiles[0].height_cm, 192);
        assert!((parsed.body_profiles[0].muscle - 0.80).abs() < 0.01);
        assert_eq!(parsed.body_profiles[1].height_cm, 168);
        assert!((parsed.body_profiles[1].fat + 0.30).abs() < 0.01);
        assert_eq!(parsed.body_profiles[2], BodyProfileConfig::DEFAULT);

        let mut sp = StartupPreset::default();
        sp.first_person_in_vehicle_only = true;
        let sp_parsed = StartupPreset::parse_ini(&sp.format_ini());
        assert!(sp_parsed.first_person_in_vehicle_only);
    }

    #[test]
    fn v339_phase2b_postfx_snow_minimap_and_nitro_config_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.disable_vignette);
        assert!(!cfg.disable_dof);
        assert!((cfg.snow_coverage - 0.0).abs() < 0.001);
        assert!(!cfg.big_minimap);
        assert!((cfg.radar_zoom_scale - 1.0).abs() < 0.001);
        assert!(!cfg.veh_infinite_nitro);

        cfg.disable_vignette = true;
        cfg.disable_dof = true;
        cfg.snow_coverage = 0.70;
        cfg.big_minimap = true;
        cfg.radar_zoom_scale = 2.25;
        cfg.veh_infinite_nitro = true;

        let ini = cfg.format_ini();
        assert!(ini.contains("disable_vignette = true"));
        assert!(ini.contains("disable_dof = true"));
        assert!(ini.contains("snow_coverage = 0.70"));
        assert!(ini.contains("big_minimap = true"));
        assert!(ini.contains("radar_zoom_scale = 2.25"));
        assert!(ini.contains("infinite_nitro = true"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.disable_vignette);
        assert!(parsed.disable_dof);
        assert!((parsed.snow_coverage - 0.70).abs() < 0.01);
        assert!(parsed.big_minimap);
        assert!((parsed.radar_zoom_scale - 2.25).abs() < 0.01);
        assert!(parsed.veh_infinite_nitro);

        let clamped = KARMAConfig::parse_ini("[hud]\nradar_zoom_scale = 99.0\n[world]\nsnow_coverage = -5.0\n");
        assert!((clamped.radar_zoom_scale - 4.0).abs() < 0.01);
        assert!((clamped.snow_coverage - 0.0).abs() < 0.01);

        let mut sp = StartupPreset::default();
        sp.disable_vignette = true;
        sp.disable_dof = true;
        sp.big_minimap = true;
        sp.radar_zoom_scale = 1.75;
        sp.veh_infinite_nitro = true;
        let sp_parsed = StartupPreset::parse_ini(&sp.format_ini());
        assert!(sp_parsed.disable_vignette);
        assert!(sp_parsed.disable_dof);
        assert!(sp_parsed.big_minimap);
        assert!((sp_parsed.radar_zoom_scale - 1.75).abs() < 0.01);
        assert!(sp_parsed.veh_infinite_nitro);
    }

    #[test]
    fn v340_config_coop_lobbies_and_hud_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.coop_show_session_bar);
        assert!(cfg.coop_show_minimap_blips);
        assert!(cfg.coop_show_killfeed);
        assert!(!cfg.coop_lobby_public);
        assert_eq!(cfg.coop_lobby_name, "Metro Free-Roam");
        assert_eq!(cfg.coop_lobby_max_players, 8);
        assert!(!cfg.coop_fair_play);

        cfg.coop_show_session_bar = false;
        cfg.coop_show_minimap_blips = false;
        cfg.coop_show_killfeed = false;
        cfg.coop_lobby_public = true;
        cfg.coop_lobby_name = "Night Cruise Club".to_owned();
        cfg.coop_lobby_max_players = 12;
        cfg.coop_fair_play = true;

        let ini = cfg.format_ini();
        assert!(ini.contains("show_session_bar = false"));
        assert!(ini.contains("show_minimap_blips = false"));
        assert!(ini.contains("show_killfeed = false"));
        assert!(ini.contains("lobby_public = true"));
        assert!(ini.contains("lobby_name = Night Cruise Club"));
        assert!(ini.contains("lobby_max_players = 12"));
        assert!(ini.contains("fair_play = true"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(!parsed.coop_show_session_bar);
        assert!(!parsed.coop_show_minimap_blips);
        assert!(!parsed.coop_show_killfeed);
        assert!(parsed.coop_lobby_public);
        assert_eq!(parsed.coop_lobby_name, "Night Cruise Club");
        assert_eq!(parsed.coop_lobby_max_players, 12);
        assert!(parsed.coop_fair_play);

        let clamped = KARMAConfig::parse_ini("[coop]\nlobby_max_players = 99\n");
        assert_eq!(clamped.coop_lobby_max_players, 16);
        let clamped_lo = KARMAConfig::parse_ini("[coop]\nlobby_max_players = 1\n");
        assert_eq!(clamped_lo.coop_lobby_max_players, 2);

        // `v4.1.4`: Reusable room password / static lobby secret round-trip + sanitization.
        assert!(cfg.coop_room_password.is_empty());
        cfg.coop_room_password = "  Squad\x07Night2026!  ".to_owned();
        let ini_pw = cfg.format_ini();
        assert!(ini_pw.contains("room_password = SquadNight2026!"));
        let parsed_pw = KARMAConfig::parse_ini(&ini_pw);
        assert_eq!(parsed_pw.coop_room_password, "SquadNight2026!");
        let long_pw = KARMAConfig::parse_ini(
            "[coop]\nroom_password = 123456789012345678901234567890\n",
        );
        assert_eq!(long_pw.coop_room_password.len(), 24);
        let cleared_pw = KARMAConfig::parse_ini("[coop]\nroom_password = \n");
        assert!(cleared_pw.coop_room_password.is_empty());
    }

    #[test]
    fn v350_developer_mode_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.developer_mode, "developer_mode must default false");
        let ini_off = cfg.format_ini();
        assert!(ini_off.contains("[general]\ndeveloper_mode = false"));
        assert!(!KARMAConfig::parse_ini(&ini_off).developer_mode);

        cfg.developer_mode = true;
        let ini_on = cfg.format_ini();
        assert!(ini_on.contains("[general]\ndeveloper_mode = true"));
        assert!(KARMAConfig::parse_ini(&ini_on).developer_mode);
        assert!(KARMAConfig::parse_ini("[settings]\ndeveloper_mode = true\n").developer_mode);
    }

    #[test]
    fn v362_tp_cam_and_lens_flare_config_roundtrip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.tp_cam_enabled);
        assert_eq!(cfg.tp_cam_offset_x, 0.0);
        assert_eq!(cfg.tp_cam_offset_y, 0.0);
        assert_eq!(cfg.tp_cam_offset_z, 0.0);
        assert!(!cfg.disable_lens_flare);

        cfg.tp_cam_enabled = true;
        cfg.tp_cam_offset_x = -0.80;
        cfg.tp_cam_offset_y = 1.40;
        cfg.tp_cam_offset_z = 0.50;
        cfg.disable_lens_flare = true;
        let ini = cfg.format_ini();
        assert!(ini.contains("tp_cam_enabled = true"));
        assert!(ini.contains("tp_cam_offset_x = -0.80"));
        assert!(ini.contains("tp_cam_offset_y = 1.40"));
        assert!(ini.contains("tp_cam_offset_z = 0.50"));
        assert!(ini.contains("disable_lens_flare = true"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.tp_cam_enabled);
        assert!((parsed.tp_cam_offset_x - (-0.80)).abs() < 1e-3);
        assert!((parsed.tp_cam_offset_y - 1.40).abs() < 1e-3);
        assert!((parsed.tp_cam_offset_z - 0.50).abs() < 1e-3);
        assert!(parsed.disable_lens_flare);

        // Out-of-range clamp guards + [visuals]/[vision] section aliases
        let clamped = KARMAConfig::parse_ini(
            "[camera]\ntp_cam_offset_x = 99.0\ntp_cam_offset_y = -99.0\ntp_cam_offset_z = 99.0\n[visuals]\ndisable_lens_flare = true\n",
        );
        assert_eq!(clamped.tp_cam_offset_x, 2.5);
        assert_eq!(clamped.tp_cam_offset_y, -3.0);
        assert_eq!(clamped.tp_cam_offset_z, 2.5);
        assert!(clamped.disable_lens_flare);
        assert!(KARMAConfig::parse_ini("[vision]\ndisable_lens_flare = true\n").disable_lens_flare);

        // StartupPreset roundtrip for disable_lens_flare
        let mut sp = StartupPreset::default();
        assert!(!sp.disable_lens_flare);
        sp.disable_lens_flare = true;
        let sp_parsed = StartupPreset::parse_ini(&sp.format_ini());
        assert!(sp_parsed.disable_lens_flare);

        // Verified safe BuckMe anti-overflow cash cap ceiling ($25M/leaf; legacy $250M INI auto-clamps!)
        assert_eq!(CUSTOM_CASH_CAP_MAX, 25_000_000);
        assert_eq!(CUSTOM_CASH_CAP_DEFAULT, 25_000_000);
        assert!(CUSTOM_CASH_CAP_PRESETS.iter().all(|&p| p <= CUSTOM_CASH_CAP_MAX));
        assert!(CUSTOM_SAVINGS_CAP_PRESETS.iter().all(|&p| p <= CUSTOM_CASH_CAP_MAX));
        let legacy_250m = KARMAConfig::parse_ini(
            "[gameplay]\ncustom_cash_cap = 250000000\ncustom_savings_cap = 250000000\n",
        );
        assert_eq!(legacy_250m.custom_cash_cap, 25_000_000);
        assert_eq!(legacy_250m.custom_savings_cap, 25_000_000);
    }

    #[test]
    fn module_limit_stress_config_fuzz_and_extreme_values() {
        let assert_cfg_sane = |c: &KARMAConfig, ctx: &str| {
            assert!(c.menu_pos_x.is_finite() && (-0.055..=0.72).contains(&c.menu_pos_x), "{ctx}: menu_pos_x={}", c.menu_pos_x);
            assert!(c.menu_pos_y.is_finite() && (-0.065..=0.55).contains(&c.menu_pos_y), "{ctx}: menu_pos_y={}", c.menu_pos_y);
            assert!(c.sound_volume <= 100, "{ctx}: sound_volume={}", c.sound_volume);
            assert!(c.crosshair_style <= 4, "{ctx}: crosshair_style={}", c.crosshair_style);
            assert!(c.radar_zoom_scale.is_finite() && (0.25..=4.0).contains(&c.radar_zoom_scale), "{ctx}: radar_zoom_scale={}", c.radar_zoom_scale);
            assert!(c.ped_density.is_finite() && (0.0..=3.0).contains(&c.ped_density), "{ctx}: ped_density={}", c.ped_density);
            assert!(c.veh_density.is_finite() && (0.0..=3.0).contains(&c.veh_density), "{ctx}: veh_density={}", c.veh_density);
            assert!(c.snow_coverage.is_finite() && (0.0..=1.0).contains(&c.snow_coverage), "{ctx}: snow_coverage={}", c.snow_coverage);
            assert!(c.gravity_gun_dist.is_finite() && (4.0..=25.0).contains(&c.gravity_gun_dist), "{ctx}: gravity_gun_dist");
            assert!(c.gravity_gun_force.is_finite() && (25.0..=150.0).contains(&c.gravity_gun_force), "{ctx}: gravity_gun_force");
            assert!(c.car_launch_speed.is_finite() && (40.0..=150.0).contains(&c.car_launch_speed), "{ctx}: car_launch_speed");
            assert!(c.dismember_filter_mode <= 2, "{ctx}: dismember_filter_mode");
            assert!(c.controller_glyphs <= 2, "{ctx}: controller_glyphs");
            assert!(c.freecam_mouse_sens.is_finite() && (0.2..=3.0).contains(&c.freecam_mouse_sens), "{ctx}: freecam_mouse_sens");
            assert!(c.npc_health_mult.is_finite() && (1.0..=10.0).contains(&c.npc_health_mult), "{ctx}: npc_health_mult");
            assert!((CUSTOM_CASH_CAP_MIN..=CUSTOM_CASH_CAP_MAX).contains(&c.custom_cash_cap), "{ctx}: custom_cash_cap={}", c.custom_cash_cap);
            assert!(
                c.custom_savings_cap == 0
                    || (CUSTOM_CASH_CAP_MIN..=CUSTOM_CASH_CAP_MAX).contains(&c.custom_savings_cap),
                "{ctx}: custom_savings_cap={}",
                c.custom_savings_cap
            );
            assert!(c.fp_blend_speed.is_finite() && (2.0..=25.0).contains(&c.fp_blend_speed), "{ctx}: fp_blend_speed");
            assert!(c.veh_cam_brake_shift.is_finite() && (0.0..=0.45).contains(&c.veh_cam_brake_shift), "{ctx}: veh_cam_brake_shift");
            assert!(c.veh_cam_accel_shift.is_finite() && (-0.45..=0.45).contains(&c.veh_cam_accel_shift), "{ctx}: veh_cam_accel_shift");
            assert!(c.veh_cam_shift_damping.is_finite() && (0.25..=2.50).contains(&c.veh_cam_shift_damping), "{ctx}: veh_cam_shift_damping");
            assert!(c.tp_cam_offset_x.is_finite() && (-2.5..=2.5).contains(&c.tp_cam_offset_x), "{ctx}: tp_cam_offset_x");
            assert!(c.tp_cam_offset_y.is_finite() && (-3.0..=5.0).contains(&c.tp_cam_offset_y), "{ctx}: tp_cam_offset_y");
            assert!(c.tp_cam_offset_z.is_finite() && (-1.5..=2.5).contains(&c.tp_cam_offset_z), "{ctx}: tp_cam_offset_z");
            assert!(c.menu_scale.is_finite() && (0.75..=1.40).contains(&c.menu_scale), "{ctx}: menu_scale");
            assert!(c.ui_render_res_mode <= 3 && c.crisp_4k_mode <= 2, "{ctx}: display modes");
            assert!((100..=400).contains(&c.hdr_ui_nits), "{ctx}: hdr_ui_nits");
            assert!((30..=3600).contains(&c.auto_weather_interval_secs), "{ctx}: auto_weather_interval_secs");
            assert!(c.coop_npc_sync_cap <= COOP_SYNC_CAP_MAX, "{ctx}: coop_npc_sync_cap");
            assert!(c.coop_veh_sync_cap <= COOP_SYNC_CAP_MAX, "{ctx}: coop_veh_sync_cap");
            assert!((2..=16).contains(&c.coop_lobby_max_players), "{ctx}: coop_lobby_max_players");
            assert!(c.coop_port >= 1024, "{ctx}: coop_port");
            assert!(c.karma_pin_score.is_finite() && (-10_000.0..=10_000.0).contains(&c.karma_pin_score), "{ctx}: karma_pin_score");
            for bp in &c.body_profiles {
                assert!(bp.height_cm == 0 || (120..=240).contains(&bp.height_cm));
                assert!(bp.fat.is_finite() && (-1.0..=1.0).contains(&bp.fat));
                assert!(bp.muscle.is_finite() && (-0.5..=1.0).contains(&bp.muscle));
                assert!(bp.muscle_def.is_finite() && (0.0..=1.5).contains(&bp.muscle_def));
                assert!(bp.scale.is_finite() && (0.50..=2.00).contains(&bp.scale));
            }
            for p in c.native_fp_profiles.iter().chain(c.custom_fp_profiles.iter()) {
                assert!(p.off_x.is_finite() && (-0.60..=0.60).contains(&p.off_x));
                assert!(p.off_y.is_finite() && (-0.60..=0.85).contains(&p.off_y));
                assert!(p.off_z.is_finite() && (-0.50..=1.35).contains(&p.off_z));
                assert!(p.fov.is_finite() && (p.fov == 0.0 || (20.0..=120.0).contains(&p.fov)));
            }
            assert!(!c.language.chars().any(|ch| ch.is_control()));
            assert!(!c.coop_player_name.chars().any(|ch| ch.is_control()));
            assert!(!c.coop_lobby_name.chars().any(|ch| ch.is_control()));
            assert!(
                !c.coop_room_password.chars().any(|ch| ch.is_control())
                    && c.coop_room_password.len() <= 24
            );
            assert!(!c.coop_last_peer.chars().any(|ch| ch.is_control()));
            assert!(!c.coop_relay_addr.chars().any(|ch| ch.is_control()));
        };

        // 1. Adversarial NaN / Inf / -Inf / overflow / BOM / CRLF / control-char / malformed INI corpus!
        let huge_val = "A".repeat(4096);
        let nan_ini = format!(
            "\u{FEFF}[settings]\r\n\
             open_key = 0\r\n\
             menuPosX = NaN\r\n\
             menuPosY = -inf\r\n\
             cinematic_bars = true\r\n\
             [unclosed_section\r\n\
             ===\r\n\
             no_equals_at_all\r\n\
             = orphan_value\r\n\
             [colours]\r\n\
             titlebox_R = 999\r\n\
             BG_A = -50\r\n\
             [fonts]\r\n\
             title = 255\r\n\
             options = 9999\r\n\
             [audio]\r\n\
             volume = 999999\r\n\
             [hud]\r\n\
             crosshair_style = 99999\r\n\
             radar_zoom_scale = NaN\r\n\
             [world]\r\n\
             ped_density = inf\r\n\
             veh_density = -inf\r\n\
             snow_coverage = NaN\r\n\
             auto_weather_interval_secs = 0\r\n\
             [weapons]\r\n\
             gravity_gun_dist = NaN\r\n\
             gravity_gun_force = inf\r\n\
             car_launch_speed = -1e38\r\n\
             dismember_filter_mode = 255\r\n\
             [player]\r\n\
             body_profile_protag_a_height_cm = 0\r\n\
             body_profile_protag_a_fat = NaN\r\n\
             body_profile_protag_a_muscle = inf\r\n\
             body_profile_protag_a_muscle_def = -inf\r\n\
             body_profile_protag_a_scale = 1e38\r\n\
             karma_pin_score = NaN\r\n\
             [gameplay]\r\n\
             custom_cash_cap = 999999999999\r\n\
             custom_savings_cap = -500000\r\n\
             npc_health_mult = NaN\r\n\
             [camera]\r\n\
             freecam_mouse_sens = NaN\r\n\
             tp_cam_offset_x = NaN\r\n\
             tp_cam_offset_y = inf\r\n\
             tp_cam_offset_z = -inf\r\n\
             fp_blend_speed = NaN\r\n\
             veh_cam_brake_shift = inf\r\n\
             veh_cam_accel_shift = NaN\r\n\
             veh_cam_shift_damping = -inf\r\n\
             native_fp_walk_x = NaN\r\n\
             native_fp_walk_fov = inf\r\n\
             custom_fp_drive_z = -1e38\r\n\
             custom_fp_drive_fov = 1e38\r\n\
             [display]\r\n\
             menu_scale = NaN\r\n\
             ui_render_res_mode = 999\r\n\
             crisp_4k_mode = bogus\r\n\
             hdr_ui_nits = 0\r\n\
             [controls]\r\n\
             pad_open_combo_mask = 0xFFFFFFFF\r\n\
             pad_open_combo_trigger = 0xFFFF\r\n\
             [ui]\r\n\
             language = ru\x00\x1B-RU\r\n\
             [coop]\r\n\
             player_name = Hero\x07\x1BName\r\n\
             lobby_name = \x00\x01\x02\r\n\
             last_peer = {huge_val}\r\n\
             relay_addr = 127.0.0.1\x00:27019\r\n\
             port = 80\r\n\
             lobby_max_players = 255\r\n\
             npc_sync_cap = 255\r\n\
             veh_sync_cap = 255\r\n\
             coop_relay_region = bogus-mars\r\n"
        );
        let parsed = KARMAConfig::parse_ini(&nan_ini);
        assert_cfg_sane(&parsed, "nan_ini");
        assert_eq!(parsed.menu_pos_x, 0.0, "NaN menuPosX must keep safe default 0.0");
        assert_eq!(parsed.menu_pos_y, 0.0, "-inf menuPosY must keep safe default 0.0");
        assert_eq!(parsed.custom_cash_cap, CUSTOM_CASH_CAP_MAX);
        assert_eq!(parsed.custom_savings_cap, 0);
        assert_eq!(parsed.tp_cam_offset_x, 0.0);
        assert_eq!(parsed.tp_cam_offset_y, 0.0);
        assert_eq!(parsed.tp_cam_offset_z, 0.0);
        assert_eq!(parsed.language, "ru-RU");
        assert_eq!(parsed.coop_player_name, "HeroName");
        assert_eq!(parsed.coop_lobby_name, "Metro Free-Roam");
        assert_eq!(parsed.coop_port, 7788);
        assert_eq!(parsed.coop_lobby_max_players, 16);
        assert_eq!(parsed.coop_npc_sync_cap, COOP_SYNC_CAP_MAX);
        assert_eq!(parsed.coop_veh_sync_cap, COOP_SYNC_CAP_MAX);
        assert_eq!(parsed.hdr_ui_nits, 100);
        assert_eq!(parsed.auto_weather_interval_secs, 30);
        assert!(!parsed.cinematic_bars);

        // 2. Extreme finite positive/negative boundaries clamp cleanly and round-trip idempotently!
        let extremes_ini = "\
            [settings]\nmenuPosX = 1e30\nmenuPosY = -1e30\n\
            [world]\nped_density = 1e30\nveh_density = -1e30\nsnow_coverage = 1e30\nauto_weather_interval_secs = 999999\n\
            [weapons]\ngravity_gun_dist = -1e30\ngravity_gun_force = 1e30\ncar_launch_speed = 1e30\n\
            [gameplay]\ncustom_cash_cap = -500000\ncustom_savings_cap = 999999999999\nnpc_health_mult = -50.0\n\
            [camera]\ntp_cam_offset_x = -1e30\ntp_cam_offset_y = 1e30\ntp_cam_offset_z = 1e30\n\
            fp_blend_speed = -999.0\nveh_cam_brake_shift = 999.0\nveh_cam_accel_shift = -999.0\nveh_cam_shift_damping = 999.0\n\
            native_fp_aim_x = 1e20\nnative_fp_aim_y = -1e20\nnative_fp_aim_z = 1e20\nnative_fp_aim_fov = 999.0\n\
            custom_fp_walk_fov = 0.5\n\
            [display]\nmenu_scale = -50.0\nhdr_ui_nits = 65535\n\
            [player]\nkarma_pin_score = -9999999.0\nbody_profile_custom_height_cm = 99999\n\
            [coop]\nport = 65535\nlobby_max_players = 0\ncoop_relay_region = lan\n";
        let ext = KARMAConfig::parse_ini(extremes_ini);
        assert_cfg_sane(&ext, "extremes_ini");
        assert_eq!(ext.custom_cash_cap, CUSTOM_CASH_CAP_MIN);
        assert_eq!(ext.custom_savings_cap, CUSTOM_CASH_CAP_MAX);
        assert_eq!(ext.tp_cam_offset_x, -2.5);
        assert_eq!(ext.tp_cam_offset_y, 5.0);
        assert_eq!(ext.tp_cam_offset_z, 2.5);
        assert_eq!(ext.menu_scale, 0.75);
        assert_eq!(ext.hdr_ui_nits, 400);
        assert_eq!(ext.coop_lobby_max_players, 2);
        assert_eq!(ext.coop_relay_region, "local-lan");
        assert_eq!(ext.custom_fp_profiles[0].fov, 0.0);
        assert_eq!(ext.native_fp_profiles[2].fov, 120.0);

        let rt1 = ext.format_ini();
        assert!(
            !rt1.lines().any(|l| l
                .split_once('=')
                .is_some_and(|(_, v)| matches!(v.trim(), "NaN" | "inf" | "-inf" | "Inf" | "-Inf"))),
            "format_ini emitted non-finite value:\n{rt1}"
        );
        let ext_rt = KARMAConfig::parse_ini(&rt1);
        assert_cfg_sane(&ext_rt, "roundtrip_1");
        let rt2 = ext_rt.format_ini();
        assert_eq!(rt1, rt2, "format_ini -> parse_ini -> format_ini must be 100% idempotent");

        // 3. StartupPreset fuzz with UTF-8 BOM + CRLF + NaN/Inf/extremes + lossless round-trip!
        let sp_fuzz = "\u{FEFF}[performance]\r\n\
            lod_scale = 0.001\r\n\
            ped_density = NaN\r\n\
            veh_density = 1e30\r\n\
            weather_id = 9999\r\n\
            time_hour = -99\r\n\
            time_minute = 999\r\n\
            cam_fov_deg = 5.0\r\n\
            vision_preset = 999\r\n\
            ssao_strength = -inf\r\n\
            [cheats]\r\n\
            wep_engine_rapid_fire_mult = 1e30\r\n\
            veh_power_mult = NaN\r\n\
            veh_grip_mult = -10.0\r\n\
            veh_fuel_rate = 999.0\r\n\
            player_scale = inf\r\n\
            body_height_cm = 50\r\n\
            temp_target_idx = 99\r\n\
            temp_raw_score = -999999.0\r\n\
            body_fat = 99.0\r\n\
            body_muscle = -99.0\r\n\
            body_muscle_def = NaN\r\n\
            body_physique_scale = 99.0\r\n\
            veh_max_speed = 99999.0\r\n\
            veh_slam_z = -99.0\r\n\
            wep_damage_mult = 999999.0\r\n\
            world_gravity = -5.0\r\n\
            world_time_scale = 99.0\r\n\
            sea_level_offset = 9999.0\r\n\
            radar_zoom_scale = NaN\r\n";
        let sp = StartupPreset::parse_ini(sp_fuzz);
        assert!((sp.lod_scale - 0.10).abs() < 1e-6, "BOM before [performance] must preserve lod_scale");
        assert!((sp.ped_density - 1.0).abs() < 1e-6);
        assert!((sp.veh_density - 3.0).abs() < 1e-6);
        assert_eq!(sp.weather_id, 95);
        assert_eq!(sp.time_hour, -1);
        assert_eq!(sp.time_minute, 59);
        assert_eq!(sp.cam_fov_deg, 0.0);
        assert_eq!(sp.vision_preset, 15);
        assert!((sp.ssao_strength - 1.10).abs() < 1e-6);
        assert_eq!(sp.body_height_cm, 120);
        assert_eq!(sp.temp_target_idx, 2);
        assert!((sp.temp_raw_score - (-1000.0)).abs() < 1e-6);
        assert!((sp.radar_zoom_scale - 1.0).abs() < 1e-6);
        let sp_rt = StartupPreset::parse_ini(&sp.format_ini());
        assert_eq!(sp_rt, sp, "StartupPreset format_ini -> parse_ini must round-trip losslessly");
    }

    #[test]
    fn v371_wave8_manual_pad_and_native_fp_fov_ini_round_trip() {
        let def = KARMAConfig::default();
        assert!(!def.manual_trans_pad_toggle);
        assert_eq!(def.native_fp_fov_deg, 0.0);
        assert!(!def.fp_pad_toggle);

        let mut cfg = KARMAConfig::default();
        cfg.manual_trans_pad_toggle = true;
        cfg.native_fp_fov_deg = 92.0;
        cfg.fp_pad_toggle = true;
        let ini = cfg.format_ini();
        assert!(ini.contains("manual_trans_pad_toggle = true"));
        assert!(ini.contains("native_fp_fov_deg = 92.0"));
        assert!(ini.contains("fp_pad_toggle = true"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.manual_trans_pad_toggle);
        assert!((parsed.native_fp_fov_deg - 92.0).abs() < 1e-4);
        assert!(parsed.fp_pad_toggle);

        // Edge & fuzz clamping: NaN/Inf ignored, <= 1.0 => 0.0 Default, < 45 => 45, > 115 => 115.
        let low = KARMAConfig::parse_ini("[camera]\nnative_fp_fov_deg = 12.0\n");
        assert_eq!(low.native_fp_fov_deg, 45.0);
        let high = KARMAConfig::parse_ini("[camera]\nnative_fp_fov_deg = 999.0\n");
        assert_eq!(high.native_fp_fov_deg, 115.0);
        let zero = KARMAConfig::parse_ini("[camera]\nnative_fp_fov_deg = 0.5\n");
        assert_eq!(zero.native_fp_fov_deg, 0.0);
        let nan_inf = KARMAConfig::parse_ini("[camera]\nnative_fp_fov_deg = NaN\n");
        assert_eq!(nan_inf.native_fp_fov_deg, 0.0);
        let inf = KARMAConfig::parse_ini("[camera]\nnative_fp_fov_deg = inf\n");
        assert_eq!(inf.native_fp_fov_deg, 0.0);

        // StartupPreset round-trip for Multi-Dismemberment & sibling weapon/corpse LOOP_EX toggles.
        let mut sp = StartupPreset::default();
        assert!(!sp.multi_dismember);
        assert_eq!(sp.dismember_filter_mode, 0);
        assert!(!sp.carry_dismembered_corpses);
        assert!(!sp.wep_no_recoil_perfect_acc);
        assert!(!sp.wep_anywhere);
        assert!(!sp.hurt_protected_npcs);
        sp.multi_dismember = true;
        sp.dismember_filter_mode = 2;
        sp.carry_dismembered_corpses = true;
        sp.wep_no_recoil_perfect_acc = true;
        sp.wep_anywhere = true;
        sp.hurt_protected_npcs = true;
        let sp_ini = sp.format_ini();
        assert!(sp_ini.contains("multi_dismember = true"));
        assert!(sp_ini.contains("dismember_filter_mode = 2"));
        assert!(sp_ini.contains("carry_dismembered_corpses = true"));
        assert!(sp_ini.contains("wep_no_recoil_perfect_acc = true"));
        assert!(sp_ini.contains("wep_anywhere = true"));
        assert!(sp_ini.contains("hurt_protected_npcs = true"));
        let sp_rt = StartupPreset::parse_ini(&sp_ini);
        assert_eq!(sp_rt, sp);
        // Alias & clamp safety (`multi_dismemberment` + out-of-range filter mode clamped to 2).
        let sp_alias = StartupPreset::parse_ini(
            "[cheats]\nmulti_dismemberment = true\ndismember_filter_mode = 99\nweapons_anywhere = true\n",
        );
        assert!(sp_alias.multi_dismember);
        assert_eq!(sp_alias.dismember_filter_mode, 2);
        assert!(sp_alias.wep_anywhere);
    }

    #[test]
    fn v372_wave9_config_and_startup_preset_round_trip() {
        let def = KARMAConfig::default();
        assert!(!def.lock_custom_grooming);
        assert!(!def.wardrobe_preview_cam);
        assert_eq!(def.strip_npc_gender_filter, 0);
        assert!(!def.disable_hunger_tiredness);
        assert!(!def.hide_back_weapons);
        assert!(!def.all_weapons_driveby);

        let mut cfg = KARMAConfig::default();
        cfg.lock_custom_grooming = true;
        cfg.wardrobe_preview_cam = true;
        cfg.strip_npc_gender_filter = 1;
        cfg.disable_hunger_tiredness = true;
        cfg.hide_back_weapons = true;
        cfg.all_weapons_driveby = true;
        cfg.coop_recent_relays = vec![
            "warfrost.com:27019".to_owned(),
            "relay.example.org:28019".to_owned(),
        ];
        let ini = cfg.format_ini();
        assert!(ini.contains("lock_custom_grooming = true"));
        assert!(ini.contains("wardrobe_preview_cam = true"));
        assert!(ini.contains("strip_npc_gender_filter = 1"));
        assert!(ini.contains("disable_hunger_tiredness = true"));
        assert!(ini.contains("hide_back_weapons = true"));
        assert!(ini.contains("all_weapons_driveby = true"));
        assert!(ini.contains("recent_relays = warfrost.com:27019,relay.example.org:28019"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.lock_custom_grooming);
        assert!(parsed.wardrobe_preview_cam);
        assert_eq!(parsed.strip_npc_gender_filter, 1);
        assert!(parsed.disable_hunger_tiredness);
        assert!(parsed.hide_back_weapons);
        assert!(parsed.all_weapons_driveby);
        assert_eq!(parsed.coop_recent_relays, cfg.coop_recent_relays);

        // Recent relays dedup & cap at 5.
        let capped = KARMAConfig::parse_ini(
            "[coop]\nrecent_relays = a:1, A:1, b:2, c:3, d:4, e:5, f:6\n",
        );
        assert_eq!(capped.coop_recent_relays, vec!["a:1", "b:2", "c:3", "d:4", "e:5"]);

        // Clamp & text aliases on strip_npc_gender_filter.
        assert_eq!(
            KARMAConfig::parse_ini("[player]\nstrip_npc_gender_filter = 99\n").strip_npc_gender_filter,
            2
        );
        assert_eq!(
            KARMAConfig::parse_ini("[player]\nstrip_npc_gender_filter = female\n").strip_npc_gender_filter,
            1
        );
        assert_eq!(
            KARMAConfig::parse_ini("[player]\nstrip_npc_gender_filter = male\n").strip_npc_gender_filter,
            2
        );

        let mut sp = StartupPreset::default();
        sp.lock_custom_grooming = true;
        sp.disable_hunger_tiredness = true;
        sp.hide_back_weapons = true;
        sp.all_weapons_driveby = true;
        let sp_rt = StartupPreset::parse_ini(&sp.format_ini());
        assert_eq!(sp_rt, sp);
    }

    #[test]
    fn v380_gh86_tp_cam_fov_auto_pause_and_persistent_ini_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.tp_cam_auto_pause_aim_scope);
        assert_eq!(cfg.third_person_fov, 0.0);
        assert!(!cfg.persistent.any_enabled());

        cfg.tp_cam_auto_pause_aim_scope = false;
        cfg.third_person_fov = 75.0;
        cfg.persistent.god_mode = true;
        cfg.persistent.never_wanted = true;
        cfg.persistent.infinite_ammo = true;
        cfg.persistent.auto_fix_vehicle = true;
        cfg.persistent.super_jump = true;
        cfg.persistent.hurt_protected_npcs = true;
        cfg.persistent.custom_tp_cam = true;
        cfg.persistent.third_person_fov = true;

        let ini = cfg.format_ini();
        assert!(ini.contains("tp_cam_auto_pause_aim_scope = false"));
        assert!(ini.contains("third_person_fov = 75.0"));
        assert!(ini.contains("[Persistent]"));
        assert!(ini.contains("god_mode = true"));
        assert!(ini.contains("hurt_protected_npcs = true"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(!parsed.tp_cam_auto_pause_aim_scope);
        assert!((parsed.third_person_fov - 75.0).abs() < 1e-3);
        assert_eq!(parsed.persistent, cfg.persistent);
        assert_eq!(parsed.persistent.enabled_count(), 8);

        // Clamp & NaN safety on third_person_fov
        let clamped_hi = KARMAConfig::parse_ini("[camera]\nthird_person_fov = 999.0\n");
        assert_eq!(clamped_hi.third_person_fov, 115.0);
        let clamped_lo = KARMAConfig::parse_ini("[camera]\nthird_person_fov = 5.0\n");
        assert_eq!(clamped_lo.third_person_fov, 20.0);
        let clamped_zero = KARMAConfig::parse_ini("[camera]\nthird_person_fov = 0.0\n");
        assert_eq!(clamped_zero.third_person_fov, 0.0);
        let clamped_nan = KARMAConfig::parse_ini("[camera]\nthird_person_fov = NaN\n");
        assert_eq!(clamped_nan.third_person_fov, 0.0);

        // Atomic lock-free getters/setters
        set_tp_cam_auto_pause_aim_scope(false);
        assert!(!tp_cam_auto_pause_aim_scope());
        set_tp_cam_auto_pause_aim_scope(true);
        assert!(tp_cam_auto_pause_aim_scope());
        set_third_person_fov(85.0);
        assert!((third_person_fov() - 85.0).abs() < 1e-3);
        set_third_person_fov(f32::NAN);
        assert_eq!(third_person_fov(), 0.0);
    }

    #[test]
    fn v410_gym_cooldown_shop_lockdown_atomics_and_persistent_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(!cfg.no_gym_cooldown);
        assert!(!cfg.prevent_shop_lockdown);
        assert!(!cfg.persistent.no_gym_cooldown);
        assert!(!cfg.persistent.prevent_shop_lockdown);

        cfg.no_gym_cooldown = true;
        cfg.prevent_shop_lockdown = true;
        cfg.persistent.no_gym_cooldown = true;
        cfg.persistent.prevent_shop_lockdown = true;

        let ini = cfg.format_ini();
        assert!(ini.contains("no_gym_cooldown = true"));
        assert!(ini.contains("prevent_shop_lockdown = true"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.no_gym_cooldown);
        assert!(parsed.prevent_shop_lockdown);
        assert!(parsed.persistent.no_gym_cooldown);
        assert!(parsed.persistent.prevent_shop_lockdown);
        assert_eq!(parsed.persistent.enabled_count(), 2);

        // Lock-free atomics toggle cleanly and restore default false
        set_no_gym_cooldown(true);
        assert!(no_gym_cooldown());
        set_no_gym_cooldown(false);
        assert!(!no_gym_cooldown());

        set_prevent_shop_lockdown(true);
        assert!(prevent_shop_lockdown());
        set_prevent_shop_lockdown(false);
        assert!(!prevent_shop_lockdown());

        // v4.1.0 (#1376): Co-Op NPC & Vehicle sync caps clamp 0..=64 and round-trip cleanly
        cfg.coop_npc_sync_cap = 48;
        cfg.coop_veh_sync_cap = 64;
        let ini2 = cfg.format_ini();
        assert!(ini2.contains("npc_sync_cap = 48"));
        assert!(ini2.contains("veh_sync_cap = 64"));
        let parsed2 = KARMAConfig::parse_ini(&ini2);
        assert_eq!(parsed2.coop_npc_sync_cap, 48);
        assert_eq!(parsed2.coop_veh_sync_cap, 64);

        let prev_npc = coop_npc_sync_cap();
        let prev_veh = coop_veh_sync_cap();
        set_coop_npc_sync_cap(99);
        assert_eq!(coop_npc_sync_cap(), 64);
        set_coop_veh_sync_cap(99);
        assert_eq!(coop_veh_sync_cap(), 64);
        set_coop_npc_sync_cap(prev_npc);
        set_coop_veh_sync_cap(prev_veh);
    }

    #[test]
    fn v411_proxy_probe_partner_god_and_head_hair_config_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.dx12_vtable_probe);
        assert!(cfg.late_attach_hooks);
        assert!(!cfg.partner_god_mode);
        assert!(!cfg.appearance_head_hair_only);
        assert!(!cfg.persistent.partner_god_mode);

        cfg.dx12_vtable_probe = false;
        cfg.late_attach_hooks = false;
        cfg.partner_god_mode = true;
        cfg.appearance_head_hair_only = true;
        cfg.persistent.partner_god_mode = true;

        let ini = cfg.format_ini();
        assert!(ini.contains("dx12_vtable_probe = false"));
        assert!(ini.contains("late_attach_hooks = false"));
        assert!(ini.contains("partner_god_mode = true"));
        assert!(ini.contains("appearance_head_hair_only = true"));

        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(!parsed.dx12_vtable_probe);
        assert!(!parsed.late_attach_hooks);
        assert!(parsed.partner_god_mode);
        assert!(parsed.appearance_head_hair_only);
        assert!(parsed.persistent.partner_god_mode);
        assert_eq!(parsed.persistent.enabled_count(), 1);

        // Root / [settings] fallback aliases accepted identically to proxy parser (`#1399`)
        let root_parsed = KARMAConfig::parse_ini("dx12_vtable_probe = false\nlate_attach_hooks = false\n");
        assert!(!root_parsed.dx12_vtable_probe);
        assert!(!root_parsed.late_attach_hooks);
        let settings_parsed = KARMAConfig::parse_ini("[settings]\ndx12_vtable_probe = false\nlate_attach_hooks = false\n");
        assert!(!settings_parsed.dx12_vtable_probe);
        assert!(!settings_parsed.late_attach_hooks);

        // Lock-free atomics round-trip cleanly & restore defaults
        set_dx12_vtable_probe(false);
        assert!(!dx12_vtable_probe());
        set_dx12_vtable_probe(true);
        assert!(dx12_vtable_probe());

        set_late_attach_hooks(false);
        assert!(!late_attach_hooks());
        set_late_attach_hooks(true);
        assert!(late_attach_hooks());

        set_partner_god_mode(true);
        assert!(partner_god_mode());
        set_partner_god_mode(false);
        assert!(!partner_god_mode());

        set_appearance_head_hair_only(true);
        assert!(appearance_head_hair_only());
        set_appearance_head_hair_only(false);
        assert!(!appearance_head_hair_only());
    }

    #[test]
    fn v411_ux_defaults_and_lock_wanted_cash_round_trip() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.show_previews);
        assert!(!cfg.lock_wanted_level);
        assert!(!cfg.lock_cash);
        cfg.lock_wanted_level = true;
        cfg.lock_cash = true;
        let ini = cfg.format_ini();
        assert!(ini.contains("show_previews = true"));
        assert!(ini.contains("lock_wanted_level = true"));
        assert!(ini.contains("lock_cash = true"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert!(parsed.lock_wanted_level);
        assert!(parsed.lock_cash);

        set_developer_mode(true);
        assert!(developer_mode());
        set_developer_mode(false);
        assert!(!developer_mode());

        set_lock_wanted_level(true, 5);
        assert!(lock_wanted_level());
        assert_eq!(lock_wanted_stars(), 5);
        set_lock_wanted_level(false, 0);
        assert!(!lock_wanted_level());

        set_lock_cash(true);
        assert!(lock_cash());
        set_lock_cash(false);
        assert!(!lock_cash());

        // v4.2.1: Lock Wallet, Lock BuckMe & Waypoint Hotkey (`None` disables F6!)
        assert!(!cfg.lock_wallet);
        assert!(!cfg.lock_buckme);
        assert_eq!(cfg.waypoint_key_vk, 0x75);
        cfg.lock_wallet = true;
        cfg.lock_buckme = true;
        cfg.waypoint_key_vk = 0;
        let ini2 = cfg.format_ini();
        assert!(ini2.contains("lock_wallet = true"));
        assert!(ini2.contains("lock_buckme = true"));
        assert!(ini2.contains("waypoint_key = 0"));
        let p2 = KARMAConfig::parse_ini(&ini2);
        assert!(p2.lock_wallet && p2.lock_buckme && p2.waypoint_key_vk == 0);
        let p_none = KARMAConfig::parse_ini("[settings]\nwaypoint_key = None\n");
        assert_eq!(p_none.waypoint_key_vk, 0);
        let p_f9 = KARMAConfig::parse_ini("[settings]\nwaypoint_key = F9\n");
        assert_eq!(p_f9.waypoint_key_vk, 0x78);
        set_lock_wallet(true);
        assert!(lock_wallet());
        set_lock_wallet(false);
        set_lock_buckme(true);
        assert!(lock_buckme());
        set_lock_buckme(false);
        set_waypoint_key_vk(0);
        assert_eq!(waypoint_key_vk(), 0);
        set_waypoint_key_vk(0x75);
        assert_eq!(waypoint_key_vk(), 0x75);

        // v4.2.3: Keep Protagonist on Saved NPC Outfits, Free Purchases & Disable AFK Camera
        assert!(cfg.keep_protag_on_saved_npc_outfit);
        assert!(!cfg.free_purchases);
        assert!(!cfg.disable_afk_cam);
        cfg.keep_protag_on_saved_npc_outfit = false;
        cfg.free_purchases = true;
        cfg.disable_afk_cam = true;
        let ini3 = cfg.format_ini();
        assert!(ini3.contains("keep_protag_on_saved_npc_outfit = false"));
        assert!(ini3.contains("free_purchases = true"));
        assert!(ini3.contains("disable_afk_cam = true"));
        let p3 = KARMAConfig::parse_ini(&ini3);
        assert!(!p3.keep_protag_on_saved_npc_outfit && p3.free_purchases && p3.disable_afk_cam);
        set_keep_protag_on_saved_npc_outfit(false);
        assert!(!keep_protag_on_saved_npc_outfit());
        set_keep_protag_on_saved_npc_outfit(true);
        assert!(keep_protag_on_saved_npc_outfit());
        set_free_purchases(true);
        assert!(free_purchases());
        set_free_purchases(false);
        set_disable_afk_cam(true);
        assert!(disable_afk_cam());
        set_disable_afk_cam(false);
    }

    #[test]
    fn v415_custom_font_path_ini_roundtrip_aliases_and_sanitization() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.custom_font_path.is_empty());

        cfg.custom_font_path = "JetBrainsMono-Regular.ttf".into();
        let ini = cfg.format_ini();
        assert!(ini.contains("custom_font_path = JetBrainsMono-Regular.ttf"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert_eq!(parsed.custom_font_path, "JetBrainsMono-Regular.ttf");

        // Accepts [display], [settings], [fonts], and quoted paths cleanly.
        assert_eq!(
            KARMAConfig::parse_ini("[display]\ncustom_font_path = \"C:\\Fonts\\MyFont.otf\"\n")
                .custom_font_path,
            r"C:\Fonts\MyFont.otf"
        );
        assert_eq!(
            KARMAConfig::parse_ini("[settings]\ncustom_font_path = 'Cool.ttf'\n").custom_font_path,
            "Cool.ttf"
        );
        assert_eq!(
            sanitize_custom_font_path("  \"Bad\0Name\n.ttf\"  "),
            "BadName.ttf"
        );

        // Resolution & traversal guard
        let dir = std::env::temp_dir().join(format!("karma_cfg_font_{}", std::process::id()));
        let fonts_dir = dir.join("Fonts");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&fonts_dir).unwrap();
        let sample = fonts_dir.join("Sample.ttf");
        std::fs::write(&sample, b"0123456789").unwrap();
        let outside = dir.join("Outside.ttf");
        std::fs::write(&outside, b"0123456789").unwrap();
        let bad_ext = fonts_dir.join("NotAFont.txt");
        std::fs::write(&bad_ext, b"hello").unwrap();

        assert_eq!(resolve_custom_font_path(&dir, "Sample.ttf"), Some(sample.clone()));
        assert_eq!(resolve_custom_font_path(&dir, "Fonts/Sample.ttf"), Some(sample.clone()));
        assert_eq!(
            resolve_custom_font_path(&dir, outside.to_str().unwrap()),
            Some(outside.clone())
        );
        // Rejects `..` traversal, unsupported extensions, missing files, and empty strings
        assert_eq!(resolve_custom_font_path(&dir, "../Outside.ttf"), None);
        assert_eq!(resolve_custom_font_path(&dir, "NotAFont.txt"), None);
        assert_eq!(resolve_custom_font_path(&dir, "Missing.ttf"), None);
        assert_eq!(resolve_custom_font_path(&dir, ""), None);
        assert_eq!(list_custom_fonts(&dir), vec!["Sample.ttf"]);
        assert_eq!(custom_font_display_name(""), "Built-In Default");
        assert_eq!(custom_font_display_name(r"C:\Fonts\MyFont.otf"), "MyFont.otf");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v415_gh115_default_height_zero_and_legacy_180_migration() {
        assert_eq!(BodyProfileConfig::DEFAULT.height_cm, 0);
        assert_eq!(StartupPreset::default().body_height_cm, 0);
        // Untouched legacy `180 cm` + `1.00` auto-migrates to `0` (Default); custom values stay intact!
        let legacy_ini = "\
            [player]\n\
            body_profile_protag_a_height_cm = 180\n\
            body_profile_protag_a_scale = 1.00\n\
            body_profile_protag_b_height_cm = 166\n\
            body_profile_protag_b_scale = 0.98\n\
            body_profile_custom_height_cm = 180\n\
            body_profile_custom_scale = 1.10\n";
        let cfg = KARMAConfig::parse_ini(legacy_ini);
        assert_eq!(cfg.body_profiles[0].height_cm, 0);
        assert_eq!(cfg.body_profiles[1].height_cm, 166);
        assert_eq!(cfg.body_profiles[2].height_cm, 180);

        let legacy_sp = StartupPreset::parse_ini(
            "[cheats]\nbody_height_cm = 180\nbody_physique_scale = 1.00\nplayer_scale = 1.00\n",
        );
        assert_eq!(legacy_sp.body_height_cm, 0);
        let custom_sp = StartupPreset::parse_ini(
            "[cheats]\nbody_height_cm = 192\nbody_physique_scale = 1.00\nplayer_scale = 1.00\n",
        );
        assert_eq!(custom_sp.body_height_cm, 192);
    }

    #[test]
    fn v420_custom_header_path_ini_roundtrip_aliases_and_sanitization() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.custom_header_path.is_empty());

        cfg.custom_header_path = "community_banner.png".into();
        let ini = cfg.format_ini();
        assert!(ini.contains("[display]"));
        assert!(ini.contains("custom_header_path = community_banner.png"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert_eq!(parsed.custom_header_path, "community_banner.png");

        // Accepts [display], [headers], [settings], and quoted paths cleanly.
        assert_eq!(
            KARMAConfig::parse_ini("[display]\ncustom_header_path = \"C:\\Banners\\Hero.JPG\"\n")
                .custom_header_path,
            r"C:\Banners\Hero.JPG"
        );
        assert_eq!(
            KARMAConfig::parse_ini("[headers]\ncustom_header_path = 'Cool.jpeg'\n")
                .custom_header_path,
            "Cool.jpeg"
        );
        assert_eq!(
            sanitize_custom_header_path("  \"Bad\0Name\n.png\"  "),
            "BadName.png"
        );

        // Resolution, supported image extensions, and traversal guard.
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();
        let headers_dir = dir.join("Headers");
        std::fs::create_dir_all(&headers_dir).unwrap();
        let png = headers_dir.join("AlphaBanner.png");
        let jpg = headers_dir.join("BetaBanner.jpg");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\n1234").unwrap();
        std::fs::write(&jpg, b"\xFF\xD8\xFF\xE01234").unwrap();
        let outside = dir.join("Outside.png");
        std::fs::write(&outside, b"\x89PNG\r\n\x1a\n1234").unwrap();
        let bad_ext = headers_dir.join("Readme.txt");
        std::fs::write(&bad_ext, b"notes").unwrap();

        assert_eq!(resolve_custom_header_path(dir, "AlphaBanner.png"), Some(png.clone()));
        assert_eq!(resolve_custom_header_path(dir, "Headers/BetaBanner.jpg"), Some(jpg.clone()));
        assert_eq!(
            resolve_custom_header_path(dir, outside.to_str().unwrap()),
            Some(outside.clone())
        );
        assert_eq!(resolve_custom_header_path(dir, "../Outside.png"), None);
        assert_eq!(resolve_custom_header_path(dir, "Readme.txt"), None);
        assert_eq!(resolve_custom_header_path(dir, "Missing.png"), None);
        assert_eq!(resolve_custom_header_path(dir, ""), None);
        assert_eq!(list_custom_headers(dir), vec!["AlphaBanner.png", "BetaBanner.jpg"]);
        assert_eq!(custom_header_display_name(""), "Default Header");
        assert_eq!(custom_header_display_name(r"C:\Banners\Hero.png"), "Hero.png");
    }

    #[test]
    fn v424_example_ini_enables_vehicle_and_weapon_previews_by_default() {
        let parsed = KARMAConfig::parse_ini(include_str!("../config/karmaConfig.example.ini"));
        assert!(
            parsed.show_previews,
            "shipped karmaConfig.example.ini must have show_previews = true so vehicle/weapon info cards appear out of the box"
        );
    }

    #[test]
    fn v426_coop_accept_summons_default_roundtrip_and_aliases() {
        let mut cfg = KARMAConfig::default();
        assert!(cfg.coop_accept_summons);
        let ini_default = cfg.format_ini();
        assert!(ini_default.contains("accept_summons = true"));

        cfg.coop_accept_summons = false;
        let ini_off = cfg.format_ini();
        assert!(ini_off.contains("accept_summons = false"));
        let parsed = KARMAConfig::parse_ini(&ini_off);
        assert!(!parsed.coop_accept_summons);

        let alias_off = KARMAConfig::parse_ini("[settings]\ncoop_accept_summons = false\n");
        assert!(!alias_off.coop_accept_summons);
        let example = KARMAConfig::parse_ini(include_str!("../config/karmaConfig.example.ini"));
        assert!(example.coop_accept_summons);
    }

    #[test]
    fn v426_coop_player_uid_generation_sanitization_and_roundtrip() {
        let uid1 = generate_coop_player_uid();
        let uid2 = generate_coop_player_uid();
        assert_eq!(uid1.len(), 32);
        assert!(uid1.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_ne!(uid1, uid2, "successive UIDs must be distinct");

        assert_eq!(
            sanitize_coop_player_uid("  ABCDEF0123456789abcdef0123456789  "),
            "abcdef0123456789abcdef0123456789"
        );
        assert!(sanitize_coop_player_uid("too_short").is_empty());
        assert!(sanitize_coop_player_uid("").is_empty());

        let mut cfg = KARMAConfig::default();
        cfg.coop_player_uid = uid1.clone();
        let ini = cfg.format_ini();
        assert!(ini.contains(&format!("player_uid = {uid1}")));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert_eq!(parsed.coop_player_uid, uid1);

        let alias = KARMAConfig::parse_ini(&format!("[settings]\ncoop_player_uid = {uid2}\n"));
        assert_eq!(alias.coop_player_uid, uid2);
    }

    #[test]
    fn v427_freecam_config_and_startup_preset_day_cycle_speed_roundtrip() {
        let mut cfg = KARMAConfig::default();
        assert_eq!(cfg.detached_cam_hotkey_vk, 0x78); // F9
        assert_eq!(cfg.freecam_slow_vk, 0x11); // Ctrl
        assert!(cfg.freecam_auto_hide_hud);
        assert!(cfg.detached_cam_qe_ud);

        cfg.detached_cam_hotkey_vk = 0x79; // F10
        cfg.freecam_slow_vk = 0x12; // Alt
        cfg.freecam_auto_hide_hud = false;
        cfg.detached_cam_qe_ud = false;
        let ini = cfg.format_ini();
        let parsed = KARMAConfig::parse_ini(&ini);
        assert_eq!(parsed.detached_cam_hotkey_vk, 0x79);
        assert_eq!(parsed.freecam_slow_vk, 0x12);
        assert!(!parsed.freecam_auto_hide_hud);
        assert!(!parsed.detached_cam_qe_ud);

        // `NONE` disables detached cam hotkey cleanly.
        let disabled = KARMAConfig::parse_ini("[camera]\ndetached_cam_hotkey = NONE\n");
        assert_eq!(disabled.detached_cam_hotkey_vk, 0);

        // GH #145: StartupPreset persists `clock_speed_idx` (e.g. 2 = Real-Time 1:1).
        let mut sp = StartupPreset::default();
        assert_eq!(sp.clock_speed_idx, 0);
        sp.clock_speed_idx = 2;
        let sp_ini = sp.format_ini();
        assert!(sp_ini.contains("clock_speed_idx = 2"));
        let sp_parsed = StartupPreset::parse_ini(&sp_ini);
        assert_eq!(sp_parsed.clock_speed_idx, 2);
        let sp_alias = StartupPreset::parse_ini("[performance]\nday_cycle_speed = 1:1\n");
        assert_eq!(sp_alias.clock_speed_idx, 2);
    }

    #[test]
    fn v428_fp_body_mode_and_speedo_in_fp_config_roundtrip() {
        let mut cfg = KARMAConfig::default();
        assert_eq!(cfg.fp_body_mode, 0, "default fp_body_mode must be 0 (Head Only / Real Body)");
        assert!(cfg.speedo_in_fp, "default speedo_in_fp must be true");

        cfg.fp_body_mode = 1;
        cfg.speedo_in_fp = false;
        let ini = cfg.format_ini();
        assert!(ini.contains("fp_body_mode = 1"));
        assert!(ini.contains("speedo_in_fp = false"));
        let parsed = KARMAConfig::parse_ini(&ini);
        assert_eq!(parsed.fp_body_mode, 1);
        assert!(!parsed.speedo_in_fp);

        // Backward-compatible legacy `fp_hide_ped` & string aliases + clamping:
        assert_eq!(KARMAConfig::parse_ini("[camera]\nfp_hide_ped = true\n").fp_body_mode, 0);
        assert_eq!(KARMAConfig::parse_ini("[camera]\nfp_hide_ped = false\n").fp_body_mode, 2);
        assert_eq!(KARMAConfig::parse_ini("[camera]\nfp_body_mode = 99\n").fp_body_mode, 2);
        assert_eq!(KARMAConfig::parse_ini("[camera]\nfp_body_mode = whole\n").fp_body_mode, 1);
        assert_eq!(KARMAConfig::parse_ini("[camera]\nfp_body_mode = full\n").fp_body_mode, 2);
        assert!(!KARMAConfig::parse_ini("[camera]\nspeedo_in_fp = false\n").speedo_in_fp);
    }

    #[test]
    fn v429_detached_cam_pad_combo_config_roundtrip() {
        let mut cfg = KARMAConfig::default();
        assert_eq!(cfg.detached_cam_pad_combo, 0, "default pad_combo must be 0 (Off, opt-in)");

        for (preset, expected_token) in [(0u8, "off"), (1, "rb_left"), (2, "rb_right"), (3, "lb_right")] {
            cfg.detached_cam_pad_combo = preset;
            let ini = cfg.format_ini();
            assert!(ini.contains(&format!("pad_combo = {expected_token}")));
            let parsed = KARMAConfig::parse_ini(&ini);
            assert_eq!(parsed.detached_cam_pad_combo, preset);
        }

        // Numeric & alias parsing + clamping:
        assert_eq!(KARMAConfig::parse_ini("[freecam]\npad_combo = 0\n").detached_cam_pad_combo, 0);
        assert_eq!(KARMAConfig::parse_ini("[freecam]\npad_combo = RB + D-Pad Right\n").detached_cam_pad_combo, 2);
        assert_eq!(KARMAConfig::parse_ini("[camera]\ndetached_cam_pad_combo = lb_right\n").detached_cam_pad_combo, 3);
        assert_eq!(KARMAConfig::parse_ini("[freecam]\npad_combo = 99\n").detached_cam_pad_combo, 3);
        assert_eq!(cfg.f9_mode, 0, "default f9_mode must be 0 (Object Spooner Classic F9)");
        cfg.f9_mode = 1;
        let ini_f9 = cfg.format_ini();
        assert!(ini_f9.contains("f9_mode = freecam"));
        assert_eq!(KARMAConfig::parse_ini(&ini_f9).f9_mode, 1);
        assert_eq!(KARMAConfig::parse_ini("[freecam]\nf9_mode = spooner\n").f9_mode, 0);
        assert_eq!(KARMAConfig::parse_ini("[camera]\nf9_mode = 9\n").f9_mode, 1);
    }

    #[test]
    fn v430_story_party_size_config_roundtrip() {
        let mut cfg = KARMAConfig::default();
        assert_eq!(cfg.coop_story_party_size, 2, "default Story Co-Op party size must be 2P Classic Duo");
        cfg.coop_story_party_size = 4;
        let ini = cfg.format_ini();
        assert!(ini.contains("story_party_size = 4"));
        assert_eq!(KARMAConfig::parse_ini(&ini).coop_story_party_size, 4);
        assert_eq!(KARMAConfig::parse_ini("[coop]\nstory_party_size = 2p\n").coop_story_party_size, 2);
        assert_eq!(KARMAConfig::parse_ini("[coop]\nstory_party_size = 4p squad\n").coop_story_party_size, 4);
        assert_eq!(KARMAConfig::parse_ini("[coop]\nstory_party_size = 9\n").coop_story_party_size, 4);
        assert_eq!(KARMAConfig::parse_ini("[settings]\ncoop_story_party_size = 1\n").coop_story_party_size, 2);
    }

    #[test]
    fn v432_f9_disable_waypoint_pad_and_disable_pad_shortcuts_config_roundtrip() {
        // 1. Disabling F9 (detached_cam_hotkey_vk = 0) persists across format_ini -> parse_ini
        //    and accepts all section + value aliases without falling back to VK_F9 (0x78).
        let mut cfg = KARMAConfig::default();
        assert_eq!(cfg.detached_cam_hotkey_vk, 0x78);
        assert_eq!(cfg.waypoint_pad_combo, 0);
        assert!(!cfg.disable_pad_shortcuts);

        cfg.detached_cam_hotkey_vk = 0;
        let ini = cfg.format_ini();
        assert!(ini.contains("detached_cam_hotkey = None"));
        let reparsed = KARMAConfig::parse_ini(&ini);
        assert_eq!(reparsed.detached_cam_hotkey_vk, 0);

        for snippet in [
            "[freecam]\ndetached_cam_hotkey = None\n",
            "[freecam]\ndetached_cam_hotkey = Off\n",
            "[freecam]\ndetached_cam_hotkey = Disabled\n",
            "[freecam]\ndetached_cam_hotkey = Unbound\n",
            "[freecam]\ndetached_cam_hotkey = False\n",
            "[freecam]\ndetached_cam_hotkey = 0\n",
            "[freecam]\ndetached_cam_hotkey = 0x00\n",
            "[controls]\nspooner_hotkey = off\n",
            "[settings]\nf9_hotkey = disabled\n",
            "[spooner]\ndetached_cam_hotkey_vk = 0\n",
            "[keybinds]\ndetached_cam_hotkey = none\n",
            "f9_hotkey = off\n",
        ] {
            assert_eq!(
                KARMAConfig::parse_ini(snippet).detached_cam_hotkey_vk,
                0,
                "failed to disable F9 for snippet: {snippet:?}"
            );
        }
        assert_eq!(parse_vk_any("Disabled"), Some(0));
        assert_eq!(parse_vk_any("False"), Some(0));
        assert_eq!(parse_vk_any("0x00"), Some(0));

        // 2. Waypoint controller combo round-trips across all 4 presets & aliases.
        for (preset, token) in [(0u8, "off"), (1, "rb_up"), (2, "lb_down"), (3, "rb_down")] {
            cfg.waypoint_pad_combo = preset;
            let s = cfg.format_ini();
            assert!(s.contains(&format!("waypoint_pad_combo = {token}")));
            assert_eq!(KARMAConfig::parse_ini(&s).waypoint_pad_combo, preset);
        }
        assert_eq!(KARMAConfig::parse_ini("[controls]\nwaypoint_pad_combo = RB + D-Pad Up\n").waypoint_pad_combo, 1);
        assert_eq!(KARMAConfig::parse_ini("[teleport]\nwaypoint_pad_combo = LB+Down\n").waypoint_pad_combo, 2);
        assert_eq!(KARMAConfig::parse_ini("[settings]\nwaypoint_pad_combo = R1 + Down\n").waypoint_pad_combo, 3);
        assert_eq!(KARMAConfig::parse_ini("[controls]\nwaypoint_pad_combo = 99\n").waypoint_pad_combo, 3);

        // 3. disable_pad_shortcuts + block_all_game_input_while_open round-trip cleanly.
        cfg.disable_pad_shortcuts = true;
        cfg.block_all_game_input_while_open = false;
        let s2 = cfg.format_ini();
        assert!(s2.contains("disable_pad_shortcuts = true"));
        assert!(s2.contains("block_all_game_input_while_open = false"));
        let p2 = KARMAConfig::parse_ini(&s2);
        assert!(p2.disable_pad_shortcuts);
        assert!(!p2.block_all_game_input_while_open);
        assert!(!KARMAConfig::parse_ini("[settings]\nblock_all_game_input = false\n").block_all_game_input_while_open);
    }
}

/// Validates and normalizes a persistent 32-character lowercase hex Co-Op player UID.
/// Returns an empty string if the input does not contain 32 hexadecimal digits.
pub fn sanitize_coop_player_uid(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(32)
        .collect::<String>()
        .to_ascii_lowercase();
    if clean.len() == 32 {
        clean
    } else {
        String::new()
    }
}

/// Generates a fresh persistent 128-bit lowercase hexadecimal Co-Op player UID (`32` hex chars).
pub fn generate_coop_player_uid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[inline]
    fn splitmix64(mut z: u64) -> u64 {
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    static UID_SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = UID_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = u64::from(std::process::id());
    let stack_ent = (&seq as *const u64 as usize) as u64;
    let hi = splitmix64(
        (nanos as u64)
            ^ pid.rotate_left(17)
            ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ 0xA5A5_5A5A_1234_5678,
    );
    let lo = splitmix64(
        ((nanos >> 64) as u64)
            ^ stack_ent.rotate_left(29)
            ^ hi.wrapping_mul(0xD1B5_4A32_D192_ED03)
            ^ seq.rotate_left(33),
    );
    format!("{hi:016x}{lo:016x}")
}
