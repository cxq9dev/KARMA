//! Optional user-configurable macro-pad & keyboard keybind engine (`karmaStuff/keybinds.ini`).
//!
//! - **0.00 ms idle overhead** when `karmaStuff/keybinds.ini` is absent or empty (single relaxed
//!   `AtomicBool` load in the closed-menu input poll — zero locks and zero Win32 syscalls).
//! - Supports modifier combinations (`CTRL+`, `ALT+`, `SHIFT+`), extended function keys `F1..F24`
//!   (macro pads & Stream Deck), `NUMPAD0..9`, `A..Z`, `0..9`, common navigation/OEM keys, and
//!   explicit hex virtual-key codes (`VK_0xNN` / `0xNN`).
//! - Dispatches clean built-in trainer actions (`god_mode`, `never_wanted`, `heal`,
//!   `repair_vehicle`, `clean_vehicle`, `flip_vehicle`, `tp_waypoint`, `noclip`, `clean_player`,
//!   `clear_wanted`, `toggle_siren`, `spawn_last_vehicle`) or embedded `.ms` macro scripts
//!   (`script:<filename.ms>`).
//! - Hot-reloaded live on `Ctrl + OpenKey` (`Ctrl+F7` by default).
//! - Permanently disabled at compile time in `coop-standalone` (`online/dxgi.dll`) so standalone
//!   online builds remain 100% zero-cheats.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};
#[cfg(not(feature = "coop-standalone"))]
use std::time::Duration;

#[cfg(not(feature = "coop-standalone"))]
use crate::menu::{Action, KARMAState};

/// Optional INI filename inside `karmaStuff/`.
pub const KEYBINDS_FILENAME: &str = "keybinds.ini";
/// Maximum active bindings (matches the lock-free 64-bit rising-edge bitmask).
pub const MAX_KEYBINDS: usize = 64;
/// Hard file size cap (`64 KiB`) to guard against accidental non-INI files.
#[cfg(not(feature = "coop-standalone"))]
const MAX_KEYBINDS_FILE_BYTES: u64 = 64 * 1024;
/// Hard length cap for `script:<name>` / `action:<name>` / `label:<text>` targets.
const MAX_SCRIPT_TARGET_LEN: usize = 128;

/// Built-in documented sample `keybinds.ini` template written by "Create Sample keybinds.ini".
#[cfg(not(feature = "coop-standalone"))]
const SAMPLE_KEYBINDS_TEMPLATE: &str = include_str!("../config/keybinds.example.ini");

pub const MOD_CTRL: u8 = 1 << 0;
pub const MOD_ALT: u8 = 1 << 1;
pub const MOD_SHIFT: u8 = 1 << 2;

const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;

/// Canonical list of all built-in `keybinds.ini` action identifiers.
pub const BUILTIN_ACTION_NAMES: &[&str] = &[
    "god_mode",
    "never_wanted",
    "heal",
    "repair_vehicle",
    "clean_vehicle",
    "flip_vehicle",
    "tp_waypoint",
    "noclip",
    "clean_player",
    "clear_wanted",
    "toggle_siren",
    "spawn_last_vehicle",
];

/// Parsed Windows virtual-key + exact modifier bitmask combination.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    pub vk: u32,
    pub mods: u8,
}

/// Built-in quick actions reachable from `karmaStuff/keybinds.ini`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltInAction {
    GodMode,
    NeverWanted,
    Heal,
    RepairVehicle,
    CleanVehicle,
    FlipVehicle,
    TpWaypoint,
    Noclip,
    CleanPlayer,
    ClearWanted,
    ToggleSiren,
    SpawnLastVehicle,
}

impl BuiltInAction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GodMode => "god_mode",
            Self::NeverWanted => "never_wanted",
            Self::Heal => "heal",
            Self::RepairVehicle => "repair_vehicle",
            Self::CleanVehicle => "clean_vehicle",
            Self::FlipVehicle => "flip_vehicle",
            Self::TpWaypoint => "tp_waypoint",
            Self::Noclip => "noclip",
            Self::CleanPlayer => "clean_player",
            Self::ClearWanted => "clear_wanted",
            Self::ToggleSiren => "toggle_siren",
            Self::SpawnLastVehicle => "spawn_last_vehicle",
        }
    }

    #[cfg(not(feature = "coop-standalone"))]
    pub const fn to_menu_action(self) -> Action {
        match self {
            Self::GodMode => Action::TogglePlayerInvincible,
            Self::NeverWanted => Action::ToggleNeverWanted,
            Self::Heal => Action::ReplenishPlayer,
            Self::RepairVehicle => Action::VehicleRepair,
            Self::CleanVehicle => Action::WashVehicleNative,
            Self::FlipVehicle => Action::FlipVehicleUpright,
            Self::TpWaypoint => Action::TeleportWaypoint,
            Self::Noclip => Action::ToggleFreeCam,
            Self::CleanPlayer => Action::CleanPedDamage,
            Self::ClearWanted => Action::WipeAllCrimeHeat,
            Self::ToggleSiren => Action::ToggleVehSiren,
            Self::SpawnLastVehicle => Action::SpawnLastVehicle,
        }
    }
}

/// Extended shorthand action names (resolved directly through `KeybindAction::MenuAction`
/// without needing an `action:` prefix; `GH #121`).
pub const EXTENDED_ACTION_NAMES: &[&str] = &[
    "invisibility",
    "ignored_by_everyone",
    "no_ragdoll",
    "no_hit_reactions",
    "super_run",
    "super_jump",
    "super_swim",
    "infinite_stamina",
    "seatbelt",
    "auto_clean",
    "unstick_player",
    "force_ragdoll",
    "max_all_stats",
    "skyfall",
    "telekinesis",
    "super_punch",
    "hulk_slam",
    "veh_god_mode",
    "auto_repair",
    "infinite_nitro",
    "max_upgrade_vehicle",
    "toggle_engine",
    "unlock_vehicle",
    "drift_mode",
    "rainbow_car",
    "vehicle_fly",
    "auto_drive",
    "tp_forward",
    "tp_nearest_vehicle",
    "give_all_weapons",
    "refill_ammo",
    "inf_ammo",
    "no_reload",
    "no_recoil",
    "strip_clothes",
    "randomize_wardrobe",
    "become_nearest_npc",
    "restore_original_skin",
    "spawn_bodyguard",
    "clear_bodyguards",
    "pause_clock",
    "big_minimap",
    "disable_vignette",
    "save_screenshot",
];

/// Target executed when a `keybinds.ini` hotkey fires.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeybindAction {
    BuiltIn(BuiltInAction),
    /// Named safe zero-arg menu action (`action:<name>`, `menu:<name>`, or extended shorthand).
    MenuAction(String),
    /// Canonical English menu item label (`label:<Menu Item Label>`, language-independent!).
    MenuLabel(String),
    Script(String),
}

/// One parsed `KEY = action` row from `karmaStuff/keybinds.ini`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeybindEntry {
    pub combo: KeyCombo,
    pub action: KeybindAction,
    pub key_label: String,
}

static HAS_KEYBINDS: AtomicBool = AtomicBool::new(false);
static PREV_HELD_BITS: AtomicU64 = AtomicU64::new(0);
static BINDINGS: OnceLock<RwLock<Vec<KeybindEntry>>> = OnceLock::new();

fn bindings_store() -> &'static RwLock<Vec<KeybindEntry>> {
    BINDINGS.get_or_init(|| RwLock::new(Vec::new()))
}

/// Returns `true` when this Cargo profile allows `keybinds.ini` trainer bindings
/// (always `false` for zero-cheats `coop-standalone` online builds).
#[inline]
pub const fn is_enabled_in_build() -> bool {
    !cfg!(feature = "coop-standalone")
}

/// Lock-free `0.00 ms` fast-path gate checked in the 125 Hz closed-menu input poll.
#[inline]
pub fn has_bindings() -> bool {
    #[cfg(feature = "coop-standalone")]
    {
        false
    }
    #[cfg(not(feature = "coop-standalone"))]
    {
        HAS_KEYBINDS.load(Ordering::Relaxed)
    }
}

/// Returns the number of currently active `keybinds.ini` entries (`0` when absent or in `coop-standalone`).
pub fn binding_count() -> usize {
    if !has_bindings() {
        return 0;
    }
    bindings_store()
        .read()
        .map(|g| g.len())
        .unwrap_or(0)
}

/// Lock-free rising-edge reset safe to call from `WndProc` focus-loss handlers (`Alt+Tab`).
#[inline]
pub fn reset_held_edges() {
    PREV_HELD_BITS.store(0, Ordering::Relaxed);
}

/// Loads optional `karmaStuff/keybinds.ini` at startup. Returns active binding count.
pub fn init_keybinds(stuff_dir: &Path) -> usize {
    reload_keybinds(stuff_dir)
}

/// Reloads optional `karmaStuff/keybinds.ini` (called on startup and `Ctrl+OpenKey` hot-reload).
/// Missing or empty files silently clear all bindings and set `HAS_KEYBINDS = false`.
pub fn reload_keybinds(stuff_dir: &Path) -> usize {
    #[cfg(feature = "coop-standalone")]
    {
        let _ = stuff_dir;
        clear_bindings();
        0
    }
    #[cfg(not(feature = "coop-standalone"))]
    {
        let path = stuff_dir.join(KEYBINDS_FILENAME);
        let Ok(meta) = std::fs::metadata(&path) else {
            clear_bindings();
            return 0;
        };
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_KEYBINDS_FILE_BYTES {
            clear_bindings();
            return 0;
        }
        let Ok(src) = std::fs::read_to_string(&path) else {
            clear_bindings();
            return 0;
        };
        let parsed = parse_keybinds_ini(&src);
        let count = parsed.len();
        if let Ok(mut guard) = bindings_store().write() {
            *guard = parsed;
        }
        PREV_HELD_BITS.store(0, Ordering::Relaxed);
        HAS_KEYBINDS.store(count > 0, Ordering::Release);
        count
    }
}

/// Creates a commented starter `karmaStuff/keybinds.ini` ONLY if one does not exist yet.
/// Returns `Ok(true)` if newly created, `Ok(false)` if an existing user file was preserved.
pub fn create_sample_keybinds_ini(stuff_dir: &Path) -> std::io::Result<bool> {
    #[cfg(feature = "coop-standalone")]
    {
        let _ = stuff_dir;
        Ok(false)
    }
    #[cfg(not(feature = "coop-standalone"))]
    {
        std::fs::create_dir_all(stuff_dir)?;
        let path = stuff_dir.join(KEYBINDS_FILENAME);
        if path.exists() {
            return Ok(false);
        }
        std::fs::write(path, SAMPLE_KEYBINDS_TEMPLATE)?;
        Ok(true)
    }
}

/// Clears all loaded keybinds and resets the fast-path gate to idle (`0.00 ms`).
pub fn clear_bindings() {
    HAS_KEYBINDS.store(false, Ordering::Release);
    PREV_HELD_BITS.store(0, Ordering::Relaxed);
    if let Ok(mut guard) = bindings_store().write() {
        guard.clear();
    }
}

/// Polls active `keybinds.ini` entries on rising primary-key edge with exact modifier matching.
/// Returns `None` immediately (zero locks, zero `key_down` calls) when no keybinds are loaded.
pub fn poll_triggered_action<F>(open_vk: u32, key_down: F) -> Option<KeybindAction>
where
    F: FnMut(i32) -> bool,
{
    if !has_bindings() {
        return None;
    }
    let Ok(guard) = bindings_store().try_read() else {
        return None;
    };
    if guard.is_empty() {
        HAS_KEYBINDS.store(false, Ordering::Relaxed);
        PREV_HELD_BITS.store(0, Ordering::Relaxed);
        return None;
    }
    let mut prev_bits = PREV_HELD_BITS.load(Ordering::Relaxed);
    let fired = step_keybinds_poll(&guard, open_vk, &mut prev_bits, key_down);
    PREV_HELD_BITS.store(prev_bits, Ordering::Relaxed);
    fired
}

/// Pure, deterministic rising-edge poller for `keybinds.ini`.
///
/// - Calls `key_down` zero times when `entries` is empty.
/// - Queries modifier keys (`VK_CONTROL`, `VK_MENU`, `VK_SHIFT`) lazily at most once per tick,
///   and ONLY when at least one bound primary key is physically pressed.
/// - Tracks physical primary-key hold per slot so releasing a modifier (`CTRL`) slightly before
///   releasing the trigger key (`F1`) never spuriously fires an unmodified `F1` binding!
/// - Protects `open_vk` (unmodified or with `CTRL` for hot-reload) from accidental hijacking.
pub fn step_keybinds_poll<F>(
    entries: &[KeybindEntry],
    open_vk: u32,
    prev_held_bits: &mut u64,
    mut key_down: F,
) -> Option<KeybindAction>
where
    F: FnMut(i32) -> bool,
{
    if entries.is_empty() {
        *prev_held_bits = 0;
        return None;
    }

    let mut cur_mods: Option<u8> = None;
    let mut triggered: Option<KeybindAction> = None;

    for (idx, entry) in entries.iter().enumerate().take(MAX_KEYBINDS) {
        let vk = entry.combo.vk;
        if vk == 0 {
            continue;
        }
        // Protect KARMA's OpenKey (`F7` by default) and `Ctrl+OpenKey` hot-reload chord.
        if open_vk != 0
            && vk == open_vk
            && (entry.combo.mods == 0 || entry.combo.mods == MOD_CTRL)
        {
            *prev_held_bits &= !(1u64 << idx);
            continue;
        }

        let bit = 1u64 << idx;
        let primary_down = key_down(vk as i32);
        let was_held = (*prev_held_bits & bit) != 0;

        if primary_down {
            *prev_held_bits |= bit;
            if !was_held && triggered.is_none() {
                let mods = *cur_mods.get_or_insert_with(|| {
                    let mut m = 0u8;
                    if key_down(VK_CONTROL) {
                        m |= MOD_CTRL;
                    }
                    if key_down(VK_MENU) {
                        m |= MOD_ALT;
                    }
                    if key_down(VK_SHIFT) {
                        m |= MOD_SHIFT;
                    }
                    m
                });
                if mods == entry.combo.mods {
                    triggered = Some(entry.action.clone());
                }
            }
        } else {
            *prev_held_bits &= !bit;
        }
    }

    triggered
}

/// Executes a triggered `keybinds.ini` action against live `KARMAState` (trainer builds only).
#[cfg(not(feature = "coop-standalone"))]
pub fn execute_keybind_action(state: &mut KARMAState, action: &KeybindAction) {
    if crate::is_proxy_mode() && !crate::hook::is_installed() {
        return;
    }
    match action {
        KeybindAction::BuiltIn(builtin) => {
            state.execute(builtin.to_menu_action(), 0);
            crate::sound::play(crate::sound::MenuSound::Select);
            state.dirty = true;
        }
        KeybindAction::MenuAction(action_name) => {
            if let Some(menu_act) = state.resolve_keybind_menu_action(action_name) {
                state.execute(menu_act, 0);
                crate::sound::play(crate::sound::MenuSound::Select);
                state.dirty = true;
            } else {
                state.push_toast(
                    "Keybinds",
                    "Unknown Action",
                    &format!("Unrecognized bindable menu action: {action_name}"),
                    Duration::from_secs(3),
                    false,
                );
                crate::sound::play(crate::sound::MenuSound::Error);
                state.dirty = true;
            }
        }
        KeybindAction::MenuLabel(label) => {
            if let Some(menu_act) = state.resolve_keybind_menu_label(label) {
                state.execute(menu_act, 0);
                crate::sound::play(crate::sound::MenuSound::Select);
                state.dirty = true;
            } else {
                state.push_toast(
                    "Keybinds",
                    "Unknown Label",
                    &format!("No safe bindable menu item matches \"{label}\""),
                    Duration::from_secs(3),
                    false,
                );
                crate::sound::play(crate::sound::MenuSound::Error);
                state.dirty = true;
            }
        }
        KeybindAction::Script(script_name) => match crate::scripts::run_script_by_name(script_name) {
            Ok(msg) => {
                state.push_toast(
                    "Keybinds",
                    "Macro Script",
                    &msg,
                    Duration::from_secs(3),
                    false,
                );
                crate::sound::play(crate::sound::MenuSound::Select);
                state.dirty = true;
            }
            Err(err) => {
                state.push_toast(
                    "Keybinds",
                    "Script Error",
                    &err,
                    Duration::from_secs(3),
                    false,
                );
                crate::sound::play(crate::sound::MenuSound::Error);
                state.dirty = true;
            }
        },
    }
}

/// Strips an inline `;` or `#` comment when preceded by whitespace (keeping values clean).
fn strip_inline_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if (b == b';' || b == b'#') && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            return line[..i].trim_end();
        }
    }
    line.trim_end()
}

/// Parses an entire `keybinds.ini` string into deduplicated `KeybindEntry` rows (capped at 64).
///
/// - Ignores blank lines, `;`/`#` comment lines, and `[section]` headers.
/// - Strips UTF-8 BOM (`\u{FEFF}`).
/// - When the same `KeyCombo` appears more than once, the later line wins cleanly.
pub fn parse_keybinds_ini(src: &str) -> Vec<KeybindEntry> {
    let text = src.strip_prefix('\u{FEFF}').unwrap_or(src);
    let mut out: Vec<KeybindEntry> = Vec::new();

    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            continue;
        }
        let cleaned = strip_inline_comment(trimmed);
        let Some((lhs, rhs)) = cleaned.split_once('=') else {
            continue;
        };
        let lhs = lhs.trim();
        let rhs = rhs.trim();
        let Some(combo) = parse_key_combo(lhs) else {
            continue;
        };
        let Some(action) = parse_keybind_action(rhs) else {
            continue;
        };
        if let Some(existing) = out.iter_mut().find(|e| e.combo == combo) {
            existing.action = action;
            existing.key_label = lhs.to_ascii_uppercase();
        } else if out.len() < MAX_KEYBINDS {
            out.push(KeybindEntry {
                combo,
                action,
                key_label: lhs.to_ascii_uppercase(),
            });
        }
    }

    out
}

/// Parses a key combination such as `F13`, `CTRL+SHIFT+F1`, `ALT+NUMPAD5`, or `CTRL+0x7C`.
pub fn parse_key_combo(spec: &str) -> Option<KeyCombo> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }

    let mut mods = 0u8;
    let mut main_vk: Option<u32> = None;

    for raw_part in spec.split('+') {
        let part = raw_part.trim();
        if part.is_empty() {
            return None;
        }
        let upper = part.to_ascii_uppercase();
        match upper.as_str() {
            "CTRL" | "CONTROL" => {
                if main_vk.is_some() {
                    return None;
                }
                mods |= MOD_CTRL;
            }
            "ALT" | "MENU" => {
                if main_vk.is_some() {
                    return None;
                }
                mods |= MOD_ALT;
            }
            "SHIFT" => {
                if main_vk.is_some() {
                    return None;
                }
                mods |= MOD_SHIFT;
            }
            _ => {
                if main_vk.is_some() {
                    return None;
                }
                main_vk = Some(parse_single_vk(&upper)?);
            }
        }
    }

    Some(KeyCombo {
        vk: main_vk?,
        mods,
    })
}

/// Parses an uppercase single key name into a Windows virtual-key code.
fn parse_single_vk(token: &str) -> Option<u32> {
    // Function keys F1..F24 (`0x70..=0x87`, including macro-pad / Stream Deck F13..F24!).
    if let Some(rest) = token.strip_prefix('F')
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        let n: u32 = rest.parse().ok()?;
        if (1..=24).contains(&n) {
            return Some(0x6F + n);
        }
        return None;
    }

    // Numpad digits NUMPAD0..9 / NUM0..9 (`0x60..=0x69`).
    if let Some(rest) = token
        .strip_prefix("NUMPAD")
        .or_else(|| token.strip_prefix("NUM"))
    {
        let rest = rest.strip_prefix('_').unwrap_or(rest);
        if rest.len() == 1 {
            let b = rest.as_bytes()[0];
            if b.is_ascii_digit() {
                return Some(0x60 + u32::from(b - b'0'));
            }
        }
        return match rest {
            "ADD" => Some(0x6B),
            "SUB" | "SUBTRACT" | "MINUS" => Some(0x6D),
            "MUL" | "MULT" | "MULTIPLY" => Some(0x6A),
            "DIV" | "DIVIDE" => Some(0x6F),
            "DEC" | "DECIMAL" | "DOT" => Some(0x6E),
            _ => None,
        };
    }

    // Single ASCII letter A..Z (`0x41..=0x5A`) or top-row digit 0..9 (`0x30..=0x39`).
    if token.len() == 1 {
        let b = token.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(u32::from(b));
        }
        return None;
    }

    // Explicit hex VK code (`0xNN` or `VK_0xNN`), excluding mouse & bare modifier VKs.
    if let Some(hex) = token
        .strip_prefix("VK_0X")
        .or_else(|| token.strip_prefix("0X"))
    {
        if hex.is_empty() || hex.len() > 2 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let vk = u32::from_str_radix(hex, 16).ok()?;
        if (0x08..=0xFE).contains(&vk)
            && !(0x10..=0x12).contains(&vk)
            && !(0xA0..=0xA5).contains(&vk)
        {
            return Some(vk);
        }
        return None;
    }

    match token {
        "INSERT" | "INS" => Some(0x2D),
        "DELETE" | "DEL" => Some(0x2E),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAGEUP" | "PGUP" => Some(0x21),
        "PAGEDOWN" | "PGDN" => Some(0x22),
        "PAUSE" => Some(0x13),
        "SCROLL" | "SCROLLLOCK" => Some(0x91),
        "SPACE" => Some(0x20),
        "TAB" => Some(0x09),
        "ADD" => Some(0x6B),
        "SUBTRACT" => Some(0x6D),
        "MULTIPLY" => Some(0x6A),
        "DIVIDE" => Some(0x6F),
        "DECIMAL" => Some(0x6E),
        "MINUS" => Some(0xBD),
        "EQUALS" | "PLUS" => Some(0xBB),
        "LBRACKET" => Some(0xDB),
        "RBRACKET" => Some(0xDD),
        "BACKSLASH" => Some(0xDC),
        "SEMICOLON" => Some(0xBA),
        "QUOTE" | "APOSTROPHE" => Some(0xDE),
        "COMMA" => Some(0xBC),
        "PERIOD" => Some(0xBE),
        "SLASH" => Some(0xBF),
        "TILDE" | "GRAVE" => Some(0xC0),
        _ => None,
    }
}

/// Parses the right-hand side of a `KEY = action` line into a built-in action, arbitrary safe
/// menu action/label (`action:`/`menu:`/`label:`), or `.ms` script target (`GH #121`).
pub fn parse_keybind_action(rhs: &str) -> Option<KeybindAction> {
    let raw = rhs.trim();
    if raw.is_empty() {
        return None;
    }

    // Script target: `script:my_macro.ms` or `script:my_macro` (case-insensitive prefix).
    if raw.len() > 7 && raw[..7].eq_ignore_ascii_case("script:") {
        let mut name = raw[7..].trim();
        if name.len() >= 2 && name.starts_with('"') && name.ends_with('"') {
            name = name[1..name.len() - 1].trim();
        }
        if name.is_empty()
            || name.len() > MAX_SCRIPT_TARGET_LEN
            || name.contains("..")
            || name.contains('/')
            || name.contains('\\')
            || name.contains(':')
            || name.contains('\0')
        {
            return None;
        }
        return Some(KeybindAction::Script(name.to_owned()));
    }

    // Explicit arbitrary menu action target: `action:<name>` or `menu:<name>` (`GH #121`).
    let action_rest = if raw.len() > 7 && raw[..7].eq_ignore_ascii_case("action:") {
        Some(&raw[7..])
    } else if raw.len() > 5 && raw[..5].eq_ignore_ascii_case("menu:") {
        Some(&raw[5..])
    } else {
        None
    };
    if let Some(rest) = action_rest {
        let mut name = rest.trim();
        if name.len() >= 2 && name.starts_with('"') && name.ends_with('"') {
            name = name[1..name.len() - 1].trim();
        }
        if name.is_empty()
            || name.len() > MAX_SCRIPT_TARGET_LEN
            || name.contains('\0')
            || name.chars().any(|c| c.is_control())
        {
            return None;
        }
        return Some(KeybindAction::MenuAction(name.to_owned()));
    }

    // Explicit canonical English menu label target: `label:<Menu Item Label>` (`GH #121`).
    if raw.len() > 6 && raw[..6].eq_ignore_ascii_case("label:") {
        let mut label = raw[6..].trim();
        if label.len() >= 2 && label.starts_with('"') && label.ends_with('"') {
            label = label[1..label.len() - 1].trim();
        }
        if label.is_empty()
            || label.len() > MAX_SCRIPT_TARGET_LEN
            || label.contains('\0')
            || label.chars().any(|c| c.is_control())
        {
            return None;
        }
        return Some(KeybindAction::MenuLabel(label.to_owned()));
    }

    let norm: String = raw
        .chars()
        .map(|c| {
            if c == '-' || c == ' ' {
                '_'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();

    let builtin = match norm.as_str() {
        "god_mode" | "godmode" => Some(BuiltInAction::GodMode),
        "never_wanted" => Some(BuiltInAction::NeverWanted),
        "heal" | "heal_and_refill" | "replenish_player" => Some(BuiltInAction::Heal),
        "repair_vehicle" | "fix_and_clean" | "fix_clean" | "fix_vehicle" | "repair_veh" => {
            Some(BuiltInAction::RepairVehicle)
        }
        "clean_vehicle" | "wash_vehicle" => Some(BuiltInAction::CleanVehicle),
        "flip_vehicle" | "flip_car" => Some(BuiltInAction::FlipVehicle),
        "tp_waypoint" | "tp_to_waypoint" | "teleport_waypoint" | "teleport_to_waypoint" => {
            Some(BuiltInAction::TpWaypoint)
        }
        "noclip" | "no_clip" | "freecam" | "free_cam" => Some(BuiltInAction::Noclip),
        "clean_player" => Some(BuiltInAction::CleanPlayer),
        "clear_wanted" | "wipe_heat" | "wipe_crime_heat" | "wipe_all_crime_heat" => {
            Some(BuiltInAction::ClearWanted)
        }
        "toggle_siren" | "siren" => Some(BuiltInAction::ToggleSiren),
        "spawn_last_vehicle" | "spawn_last_veh" => Some(BuiltInAction::SpawnLastVehicle),
        _ => None,
    };
    if let Some(b) = builtin {
        return Some(KeybindAction::BuiltIn(b));
    }

    if EXTENDED_ACTION_NAMES.contains(&norm.as_str()) {
        return Some(KeybindAction::MenuAction(norm));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Mutex;

    static KEYBINDS_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn make_temp_stuff_dir(tag: &str) -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("tmp_keybinds_tests")
            .join(format!("{tag}_{}_{}", std::process::id(), unique));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn parse_f1_to_f24_numpad_alnum_and_modifiers() {
        // Stream Deck / macro-pad F1..F24 range (`0x70..=0x87`).
        for n in 1u32..=24 {
            let combo = parse_key_combo(&format!("F{n}")).expect("F1..F24 must parse");
            assert_eq!(combo, KeyCombo { vk: 0x6F + n, mods: 0 });
        }
        assert_eq!(parse_key_combo("F0"), None);
        assert_eq!(parse_key_combo("F25"), None);

        // Numpad 0..9 + short aliases.
        for d in 0u32..=9 {
            assert_eq!(
                parse_key_combo(&format!("NUMPAD{d}")),
                Some(KeyCombo { vk: 0x60 + d, mods: 0 })
            );
            assert_eq!(
                parse_key_combo(&format!("num{d}")),
                Some(KeyCombo { vk: 0x60 + d, mods: 0 })
            );
        }

        // Letters A..Z and top-row digits 0..9.
        assert_eq!(parse_key_combo("a"), Some(KeyCombo { vk: 0x41, mods: 0 }));
        assert_eq!(parse_key_combo("Z"), Some(KeyCombo { vk: 0x5A, mods: 0 }));
        assert_eq!(parse_key_combo("0"), Some(KeyCombo { vk: 0x30, mods: 0 }));
        assert_eq!(parse_key_combo("9"), Some(KeyCombo { vk: 0x39, mods: 0 }));

        // Multi-modifier combinations in any order, case-insensitive, whitespace-tolerant.
        assert_eq!(
            parse_key_combo("ctrl + shift + F13"),
            Some(KeyCombo { vk: 0x7C, mods: MOD_CTRL | MOD_SHIFT })
        );
        assert_eq!(
            parse_key_combo("ALT+CTRL+SHIFT+NUMPAD5"),
            Some(KeyCombo { vk: 0x65, mods: MOD_CTRL | MOD_ALT | MOD_SHIFT })
        );
        assert_eq!(
            parse_key_combo("CONTROL+0x87"),
            Some(KeyCombo { vk: 0x87, mods: MOD_CTRL })
        );

        // Malformed or bare-modifier specs must be rejected cleanly.
        for bad in [
            "",
            "CTRL",
            "ALT+SHIFT",
            "CTRL+",
            "+F13",
            "F13+CTRL",
            "CTRL+F1+F2",
            "VK_0x11",
            "0x01",
            "NOT_A_KEY",
        ] {
            assert_eq!(parse_key_combo(bad), None, "expected reject for {bad:?}");
        }
    }

    #[test]
    fn parse_all_builtin_actions_and_safe_script_targets() {
        for &name in BUILTIN_ACTION_NAMES {
            let parsed = parse_keybind_action(name).expect("canonical action must parse");
            match parsed {
                KeybindAction::BuiltIn(b) => assert_eq!(b.as_str(), name),
                KeybindAction::MenuAction(_) | KeybindAction::MenuLabel(_) | KeybindAction::Script(_) => {
                    panic!("expected BuiltIn for {name}")
                }
            }
            // Case-insensitive + hyphen-tolerant.
            let hyphen = name.to_ascii_uppercase().replace('_', "-");
            assert_eq!(parse_keybind_action(&hyphen), Some(parsed));
        }
        assert_eq!(BUILTIN_ACTION_NAMES.len(), 12);

        // Script targets (`script:my_macro.ms`, quoted or unquoted, case-insensitive prefix).
        assert_eq!(
            parse_keybind_action("script:my_macro.ms"),
            Some(KeybindAction::Script("my_macro.ms".into()))
        );
        assert_eq!(
            parse_keybind_action("SCRIPT: \"garage_setup.ms\""),
            Some(KeybindAction::Script("garage_setup.ms".into()))
        );

        // Reject path traversal & unknown actions cleanly.
        for bad in [
            "",
            "unknown_action",
            "script:",
            "script:   ",
            "script:../evil.ms",
            "script:sub/macro.ms",
            "script:sub\\macro.ms",
            "script:C:evil.ms",
        ] {
            assert_eq!(parse_keybind_action(bad), None, "expected reject for {bad:?}");
        }
    }

    #[test]
    fn parse_ini_handles_bom_comments_sections_dedup_and_cap() {
        let ini = "\u{FEFF}; Macro-pad bindings\r\n\
            # Full-line hash comment\r\n\
            [keybinds]\r\n\
            F13 = heal ; Stream Deck key 1\r\n\
            F14 = toggle_siren # emergency lights\r\n\
            CTRL+NUMPAD1 = repair_vehicle\r\n\
            ALT+SHIFT+G = god_mode\r\n\
            F15 = script:my_macro.ms\r\n\
            ; Override F13 with clean_vehicle — later line wins!\r\n\
            F13 = clean_vehicle\r\n\
            INVALID_KEY = heal\r\n\
            F16 = nonexistent_action\r\n\
            missing_equals_line\r\n";

        let entries = parse_keybinds_ini(ini);
        assert_eq!(entries.len(), 5);
        assert_eq!(
            entries[0].combo,
            KeyCombo { vk: 0x7C, mods: 0 }
        );
        assert_eq!(
            entries[0].action,
            KeybindAction::BuiltIn(BuiltInAction::CleanVehicle)
        );
        assert_eq!(
            entries[1].action,
            KeybindAction::BuiltIn(BuiltInAction::ToggleSiren)
        );
        assert_eq!(
            entries[2].combo,
            KeyCombo { vk: 0x61, mods: MOD_CTRL }
        );
        assert_eq!(
            entries[2].action,
            KeybindAction::BuiltIn(BuiltInAction::RepairVehicle)
        );
        assert_eq!(
            entries[3].combo,
            KeyCombo { vk: 0x47, mods: MOD_ALT | MOD_SHIFT }
        );
        assert_eq!(
            entries[3].action,
            KeybindAction::BuiltIn(BuiltInAction::GodMode)
        );
        assert_eq!(
            entries[4].action,
            KeybindAction::Script("my_macro.ms".into())
        );

        // Verify 64-entry hard cap cleanly prevents bitmask overflow.
        let mut huge = String::new();
        for i in 0..80u32 {
            let vk = 0x30 + (i % 10);
            let m = match i / 10 {
                0 => "",
                1 => "CTRL+",
                2 => "ALT+",
                3 => "SHIFT+",
                4 => "CTRL+ALT+",
                5 => "CTRL+SHIFT+",
                6 => "ALT+SHIFT+",
                _ => "CTRL+ALT+SHIFT+",
            };
            huge.push_str(&format!("{m}0x{vk:02X} = heal\n"));
        }
        assert_eq!(parse_keybinds_ini(&huge).len(), MAX_KEYBINDS);
    }

    #[test]
    fn rising_edge_exact_modifiers_open_key_guard_and_zero_idle_syscalls() {
        // 1. Empty slice -> ZERO `key_down` calls (`0.00 ms` idle cost)!
        let mut prev = 0xDEADu64;
        let mut calls = 0usize;
        let res = step_keybinds_poll(&[], 0x76, &mut prev, |_| {
            calls += 1;
            true
        });
        assert_eq!(res, None);
        assert_eq!(calls, 0);
        assert_eq!(prev, 0);

        // 2. Exact modifier isolation: `F1` vs `CTRL+F1`, plus OpenKey (`F7` / `CTRL+F7`) guard!
        let entries = parse_keybinds_ini(
            "F1 = heal\n\
             CTRL+F1 = god_mode\n\
             F7 = noclip\n\
             CTRL+F7 = clear_wanted\n\
             ALT+F7 = toggle_siren\n\
             F13 = repair_vehicle\n",
        );
        let mut prev = 0u64;

        // Frame 1: no keys held -> modifiers are NOT even queried (only 4 non-open keys checked!).
        let mut queries = Vec::new();
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |vk| {
            queries.push(vk);
            false
        });
        assert_eq!(r, None);
        assert!(!queries.contains(&VK_CONTROL) && !queries.contains(&VK_MENU) && !queries.contains(&VK_SHIFT));

        // Frame 2: Hold CTRL + press F1 -> ONLY `CTRL+F1` (`god_mode`) fires, NOT bare `F1`!
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |vk| vk == VK_CONTROL || vk == 0x70);
        assert_eq!(r, Some(KeybindAction::BuiltIn(BuiltInAction::GodMode)));

        // Frame 3: Still holding CTRL+F1 -> no repeat fire!
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |vk| vk == VK_CONTROL || vk == 0x70);
        assert_eq!(r, None);

        // Frame 4: Release CTRL while still holding F1 -> MUST NOT spuriously fire bare `F1`!
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |vk| vk == 0x70);
        assert_eq!(r, None);

        // Frame 5: Release F1 -> edge bits reset.
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |_| false);
        assert_eq!(r, None);

        // Frame 6: Press bare F1 -> fires `heal`!
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |vk| vk == 0x70);
        assert_eq!(r, Some(KeybindAction::BuiltIn(BuiltInAction::Heal)));

        // Frame 7: `F7` and `CTRL+F7` are protected by `open_vk = 0x76`, while `ALT+F7` still works!
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |vk| vk == 0x76);
        assert_eq!(r, None);
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |_| false);
        assert_eq!(r, None);
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |vk| vk == VK_CONTROL || vk == 0x76);
        assert_eq!(r, None);
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |_| false);
        assert_eq!(r, None);
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |vk| vk == VK_MENU || vk == 0x76);
        assert_eq!(r, Some(KeybindAction::BuiltIn(BuiltInAction::ToggleSiren)));

        // Frame 8: Stream Deck `F13` (`0x7C`) fires `repair_vehicle` cleanly!
        let r = step_keybinds_poll(&entries, 0x76, &mut prev, |vk| vk == 0x7C);
        assert_eq!(r, Some(KeybindAction::BuiltIn(BuiltInAction::RepairVehicle)));
    }

    #[test]
    fn file_reload_zero_idle_and_coop_standalone_zero_cheats_gate() {
        let _lock = KEYBINDS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = make_temp_stuff_dir("reload");

        // 1. Missing `keybinds.ini` -> idle fast path (`has_bindings() == false`), 0 syscalls!
        assert_eq!(init_keybinds(&dir), 0);
        assert!(!has_bindings());
        let mut calls = 0usize;
        assert_eq!(
            poll_triggered_action(0x76, |_| {
                calls += 1;
                true
            }),
            None
        );
        assert_eq!(calls, 0);

        // 2. Write `keybinds.ini` + hot-reload (`Ctrl+F7` path).
        std::fs::write(
            dir.join(KEYBINDS_FILENAME),
            "F13 = toggle_siren\nCTRL+F14 = script:demo.ms\n",
        )
        .expect("write keybinds.ini");

        let loaded = reload_keybinds(&dir);
        #[cfg(feature = "coop-standalone")]
        {
            assert!(!is_enabled_in_build());
            assert_eq!(loaded, 0);
            assert!(!has_bindings());
            assert_eq!(poll_triggered_action(0x76, |vk| vk == 0x7C), None);
        }
        #[cfg(not(feature = "coop-standalone"))]
        {
            assert!(is_enabled_in_build());
            assert_eq!(loaded, 2);
            assert!(has_bindings());
            assert_eq!(binding_count(), 2);

            // Trigger F13 -> ToggleSiren; reset_held_edges() clears edge cleanly for Alt+Tab!
            assert_eq!(
                poll_triggered_action(0x76, |vk| vk == 0x7C),
                Some(KeybindAction::BuiltIn(BuiltInAction::ToggleSiren))
            );
            assert_eq!(poll_triggered_action(0x76, |vk| vk == 0x7C), None);
            reset_held_edges();
            assert_eq!(
                poll_triggered_action(0x76, |vk| vk == 0x7C),
                Some(KeybindAction::BuiltIn(BuiltInAction::ToggleSiren))
            );

            // Execute built-in `toggle_siren` against `KARMAState` -> flips `veh_siren` cleanly!
            let mut state = KARMAState::new();
            assert!(!state.veh_siren);
            execute_keybind_action(&mut state, &KeybindAction::BuiltIn(BuiltInAction::ToggleSiren));
            assert!(state.veh_siren);
            execute_keybind_action(&mut state, &KeybindAction::BuiltIn(BuiltInAction::ToggleSiren));
            assert!(!state.veh_siren);

            // Execute `script:demo.ms` against an actual temporary `.ms` script!
            let scripts_dir = dir.join("scripts");
            let _ = std::fs::create_dir_all(&scripts_dir);
            std::fs::write(scripts_dir.join("demo.ms"), "notify \"Macro\" \"Fired\"\n")
                .expect("write demo.ms");
            crate::scripts::init_scripts(&dir);
            state.toasts.clear();
            execute_keybind_action(&mut state, &KeybindAction::Script("demo.ms".into()));
            assert_eq!(state.toasts.len(), 1);
            assert!(
                state.toasts[0].body.contains("demo"),
                "script keybind toast should confirm started script: {:?}",
                state.toasts[0].body
            );
            crate::scripts::stop_all_scripts();
            // Clean up `demo.ms` and flush global `SCRIPT_CATALOG` BEFORE deleting `dir` so
            // subsequent `--test-threads=1` menu tests never see stale test scripts!
            let _ = std::fs::remove_file(scripts_dir.join("demo.ms"));
            assert_eq!(crate::scripts::reload_scripts(), 0);

            // Verify all 12 built-in actions resolve cleanly to non-None menu actions!
            for &name in BUILTIN_ACTION_NAMES {
                if let Some(KeybindAction::BuiltIn(b)) = parse_keybind_action(name) {
                    assert_ne!(b.to_menu_action(), Action::None);
                } else {
                    panic!("expected built-in action for {name}");
                }
            }

            // Delete `keybinds.ini` + reload -> returns to `0.00 ms` idle fast path!
            let _ = std::fs::remove_file(dir.join(KEYBINDS_FILENAME));
            assert_eq!(reload_keybinds(&dir), 0);
            assert!(!has_bindings());
        }

        clear_bindings();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn module_limit_stress_keybinds_f1_to_f24_fuzz_and_hot_reload() {
        let _lock = KEYBINDS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = make_temp_stuff_dir("limit_stress");

        // 1. Exhaustive `F1..=F24` matrix across bare + CTRL + ALT + SHIFT + CTRL+ALT+SHIFT
        //    interleaved with 60+ invalid tokens, path-traversal attempts, and duplicate overrides.
        let mut stress_ini = String::from("\u{FEFF}; Limit-stress keybinds.ini\r\n[keybinds]\r\n");
        let invalid_lines = [
            "",
            "   ",
            "F0 = heal",
            "F25 = heal",
            "F999 = heal",
            "CTRL = heal",
            "ALT+SHIFT = heal",
            "CTRL+ = heal",
            "+F13 = heal",
            "F13+CTRL = heal",
            "CTRL+F1+F2 = heal",
            "0x00 = heal",
            "0x01 = heal",
            "0xFF = heal",
            "0x100 = heal",
            "NOT_A_KEY = heal",
            "F13 = ",
            "F13 = unknown_action",
            "F13 = script:",
            "F13 = script:../escape.ms",
            "F13 = script:sub/nested.ms",
            "F13 = script:sub\\nested.ms",
            "F13 = script:C:drive.ms",
            "no_equals_sign_at_all",
            "===",
            "CTRL+SHIFT+ALT+ = god_mode",
        ];
        for (i, bad) in invalid_lines.iter().enumerate() {
            stress_ini.push_str(bad);
            stress_ini.push('\n');
            if i % 3 == 0 {
                stress_ini.push_str(&format!("; junk comment #{i} {}\n", "X".repeat(160)));
            }
        }
        // All 24 function keys (`F1..=F24`), each overridden twice -> final action must win!
        for n in 1u32..=24u32 {
            stress_ini.push_str(&format!("F{n} = heal\n"));
            let act = BUILTIN_ACTION_NAMES[(n as usize) % BUILTIN_ACTION_NAMES.len()];
            stress_ini.push_str(&format!("f{n} = {act} ; override\r\n"));
        }
        // Add 24 `CTRL+F1..F24` + 24 `ALT+F1..F24` + 24 `SHIFT+F1..F24` + 24 `CTRL+ALT+SHIFT+F1..F24`
        // (total 120 unique valid binds -> MUST clamp cleanly to `MAX_KEYBINDS == 64`!).
        for prefix in ["CTRL+", "ALT+", "SHIFT+", "CTRL+ALT+SHIFT+"] {
            for n in 1u32..=24u32 {
                let act = BUILTIN_ACTION_NAMES[((n as usize) + prefix.len()) % BUILTIN_ACTION_NAMES.len()];
                stress_ini.push_str(&format!("{prefix}F{n} = {act}\n"));
            }
        }
        assert!(stress_ini.lines().count() > 160);
        let parsed = parse_keybinds_ini(&stress_ini);
        assert_eq!(parsed.len(), MAX_KEYBINDS, "parser must strictly cap at MAX_KEYBINDS (64)");
        for n in 1u32..=24u32 {
            let idx = (n - 1) as usize;
            let expected_vk = 0x70 + (n - 1);
            let expected_act = parse_keybind_action(
                BUILTIN_ACTION_NAMES[(n as usize) % BUILTIN_ACTION_NAMES.len()],
            )
            .unwrap();
            assert_eq!(parsed[idx].combo, KeyCombo { vk: expected_vk, mods: 0 });
            assert_eq!(parsed[idx].action, expected_act, "later duplicate override must win for F{n}");
        }

        // 2. Verify rising-edge dispatch across ALL 24 bare `F1..=F24` keys (with `F7 = 0x76`
        //    strictly protected by `open_vk = 0x76`!).
        let f1_to_f24_only: String = (1u32..=24u32)
            .map(|n| format!("F{n} = {}\n", BUILTIN_ACTION_NAMES[(n as usize) % BUILTIN_ACTION_NAMES.len()]))
            .collect();
        let entries_24 = parse_keybinds_ini(&f1_to_f24_only);
        assert_eq!(entries_24.len(), 24);
        let mut prev = 0u64;
        for n in 1u32..=24u32 {
            let vk = (0x70 + (n - 1)) as i32;
            let fired = step_keybinds_poll(&entries_24, 0x76, &mut prev, |q| q == vk);
            if vk == 0x76 {
                assert_eq!(fired, None, "bare open_vk (F7) must never trigger a keybind");
            } else {
                let expected = parse_keybind_action(
                    BUILTIN_ACTION_NAMES[(n as usize) % BUILTIN_ACTION_NAMES.len()],
                );
                assert_eq!(fired, expected, "F{n} rising edge must fire exact mapped action");
                // Holding key must NOT repeat.
                assert_eq!(step_keybinds_poll(&entries_24, 0x76, &mut prev, |q| q == vk), None);
            }
            // Release resets bit cleanly.
            assert_eq!(step_keybinds_poll(&entries_24, 0x76, &mut prev, |_| false), None);
        }

        // 3. Rapid 200-iteration hot-reload churn (`64 binds -> 24 binds -> corrupt -> deleted`),
        //    plus oversized `> MAX_KEYBINDS_FILE_BYTES` safety rejection!
        let ini_path = dir.join(KEYBINDS_FILENAME);
        for iter in 0..200u32 {
            match iter % 4 {
                0 => {
                    std::fs::write(&ini_path, &stress_ini).expect("write 64-cap stress ini");
                    let n = reload_keybinds(&dir);
                    #[cfg(feature = "coop-standalone")]
                    assert_eq!(n, 0);
                    #[cfg(not(feature = "coop-standalone"))]
                    assert_eq!(n, MAX_KEYBINDS);
                }
                1 => {
                    std::fs::write(&ini_path, &f1_to_f24_only).expect("write F1..F24 ini");
                    let n = reload_keybinds(&dir);
                    #[cfg(feature = "coop-standalone")]
                    assert_eq!(n, 0);
                    #[cfg(not(feature = "coop-standalone"))]
                    assert_eq!(n, 24);
                }
                2 => {
                    std::fs::write(&ini_path, "INVALID_ONLY\nCTRL+ = heal\n").expect("write junk ini");
                    assert_eq!(reload_keybinds(&dir), 0);
                    assert!(!has_bindings());
                }
                _ => {
                    let _ = std::fs::remove_file(&ini_path);
                    assert_eq!(reload_keybinds(&dir), 0);
                    assert!(!has_bindings());
                }
            }
        }
        // Oversized (> 64 KiB) file must be cleanly ignored with 0 bindings & 0 panics.
        let oversized = "F13 = heal\n".repeat(7000);
        assert!(oversized.len() > 64 * 1024);
        std::fs::write(&ini_path, &oversized).expect("write oversized keybinds.ini");
        assert_eq!(reload_keybinds(&dir), 0);
        assert!(!has_bindings());

        clear_bindings();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v414_extended_keybind_actions_labels_and_sample_ini() {
        let _guard = KEYBINDS_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = make_temp_stuff_dir("v414_ext");

        // 1. Natural aliases map to BuiltIn; extended shorthands + action:/menu:/label: parse cleanly.
        assert_eq!(parse_keybind_action("fix_and_clean"), Some(KeybindAction::BuiltIn(BuiltInAction::RepairVehicle)));
        assert_eq!(parse_keybind_action("wipe_heat"), Some(KeybindAction::BuiltIn(BuiltInAction::ClearWanted)));
        assert_eq!(parse_keybind_action("heal_and_refill"), Some(KeybindAction::BuiltIn(BuiltInAction::Heal)));
        assert_eq!(parse_keybind_action("teleport_to_waypoint"), Some(KeybindAction::BuiltIn(BuiltInAction::TpWaypoint)));
        assert_eq!(parse_keybind_action("strip_clothes"), Some(KeybindAction::MenuAction("strip_clothes".into())));
        assert_eq!(parse_keybind_action("action:unlock_nearest_veh"), Some(KeybindAction::MenuAction("unlock_nearest_veh".into())));
        assert_eq!(parse_keybind_action("menu:\"super_jump\""), Some(KeybindAction::MenuAction("super_jump".into())));
        assert_eq!(parse_keybind_action("label:Fix & Clean"), Some(KeybindAction::MenuLabel("Fix & Clean".into())));
        assert_eq!(parse_keybind_action("LABEL:\"Wipe All Crime & Heat\""), Some(KeybindAction::MenuLabel("Wipe All Crime & Heat".into())));
        assert_eq!(parse_keybind_action("action:"), None);
        assert_eq!(parse_keybind_action("label:   "), None);

        // 2. Sample keybinds.ini creation creates cleanly when absent and never overwrites existing!
        let ini_path = dir.join(KEYBINDS_FILENAME);
        let first = create_sample_keybinds_ini(&dir).expect("create_sample_keybinds_ini");
        #[cfg(feature = "coop-standalone")]
        {
            assert!(!first);
            assert!(!ini_path.exists());
        }
        #[cfg(not(feature = "coop-standalone"))]
        {
            assert!(first);
            assert!(ini_path.exists());
            std::fs::write(&ini_path, "F13 = heal\n").expect("write custom ini");
            assert!(!create_sample_keybinds_ini(&dir).expect("create_sample_keybinds_ini existing"));
            assert_eq!(std::fs::read_to_string(&ini_path).unwrap(), "F13 = heal\n");
        }

        // 3. Menu resolver: canonical English label + extended shorthand resolve safely while
        //    destructive/internal actions are strictly blocked (and disabled in coop-standalone).
        let st = crate::menu::KARMAState::new();
        #[cfg(feature = "coop-standalone")]
        {
            assert!(st.resolve_keybind_menu_action("super_jump").is_none());
            assert!(st.resolve_keybind_menu_label("Fix & Clean").is_none());
        }
        #[cfg(not(feature = "coop-standalone"))]
        {
            assert!(st.resolve_keybind_menu_action("super_jump").is_some());
            assert!(st.resolve_keybind_menu_action("strip_clothes").is_some());
            assert!(st.resolve_keybind_menu_action("delete_vehicle").is_none());
            assert!(st.resolve_keybind_menu_label("Fix & Clean").is_some());
            assert!(st.resolve_keybind_menu_label("Wipe Heat").is_some());
            // Destructive menu items must never be silently bindable by label.
            assert!(st.resolve_keybind_menu_label("Delete Saved Outfit").is_none());
        }

        clear_bindings();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
