//! Cleanroom native DLL plugin host (`karmaStuff/plugins/*.dll`) for `karma-dx12` v2.7.0+.
//!
//! - Stable C-ABI v1 matching `crates/karma-plugin-sdk` (`KARMA_PLUGIN_API_VERSION = 1`).
//! - **0.00 ms idle overhead** when 0 plugins are loaded (single relaxed `AtomicUsize` check).
//! - Safe live hot-reload (`Reload Plugins`) & clean unload (`Unload All Plugins` -> `shutdown` ->
//!   unregister menus -> `FreeLibrary`) with structured logging to `karmaStuff/plugins.log`.
//! - Every memory read/write from plugins goes through Win32 `VirtualQuery` page validation so a
//!   bad plugin pointer can never crash the host process.

use std::collections::VecDeque;
use std::ffi::{OsStr, c_char, c_void};
use std::fs::OpenOptions;
use std::io::Write;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

use super::hook::{self, MainThreadCmd};
use super::menu::BRIDGE;
use super::trainer::{self, RvaTable};

/// Stable C-ABI version shared with `karma-plugin-sdk` v6 (100% backwards-compatible with v1–v5 DLLs).
pub const KARMA_PLUGIN_API_VERSION: u32 = 6;

/// Alias for [`KARMA_PLUGIN_API_VERSION`] (`6`).
pub const SDK_ABI_VERSION: u32 = KARMA_PLUGIN_API_VERSION;

/// Byte size of the v1 `KARMAPluginApi` prefix (header + 14 v1 callbacks).
pub const KARMA_PLUGIN_API_V1_SIZE: usize = size_of::<u32>() * 2 + size_of::<usize>() * 14;

/// Byte size of the v2 `KARMAPluginApi` prefix (header + 14 v1 + 10 v2 callbacks = 24 callbacks).
pub const KARMA_PLUGIN_API_V2_SIZE: usize = size_of::<u32>() * 2 + size_of::<usize>() * 24;

/// Byte size of the v3 `KARMAPluginApi` prefix (header + 14 v1 + 10 v2 + 4 v3 callbacks = 28 callbacks).
pub const KARMA_PLUGIN_API_V3_SIZE: usize = size_of::<u32>() * 2 + size_of::<usize>() * 28;

/// Byte size of the v4 `KARMAPluginApi` prefix (header + 14 v1 + 10 v2 + 4 v3 + 2 v4 callbacks = 30 callbacks).
pub const KARMA_PLUGIN_API_V4_SIZE: usize = size_of::<u32>() * 2 + size_of::<usize>() * 30;

/// Byte size of the v5 `KARMAPluginApi` prefix (header + 30 v1–v4 + 3 v5 callbacks = 33 callbacks).
pub const KARMA_PLUGIN_API_V5_SIZE: usize = size_of::<u32>() * 2 + size_of::<usize>() * 33;

/// Byte size of the v6 `KARMAPluginApi` table (header + 33 v1–v5 + 2 v6 callbacks = 35 callbacks).
pub const KARMA_PLUGIN_API_V6_SIZE: usize = size_of::<u32>() * 2 + size_of::<usize>() * 35;

/// SDK v5 status code: feature read succeeded or action applied immediately.
pub const STATUS_APPLIED: i32 = 0;
/// SDK v5 status code: action queued cleanly onto the main simulation thread.
pub const STATUS_QUEUED: i32 = 1;
/// SDK v5 status code: unknown feature/action key or host API version < 5.
pub const STATUS_UNSUPPORTED: i32 = -1;
/// SDK v5 status code: runtime prerequisite unavailable (e.g. hook not active or no last vehicle).
pub const STATUS_UNAVAILABLE: i32 = -2;
/// SDK v5 status code: blocked in `Online Only` (`coop-standalone`) zero-cheats build.
pub const STATUS_DISABLED_IN_ONLINE_MODE: i32 = -3;
/// SDK v5 status code: invalid argument (null/empty key, zero required hash, or non-finite value).
pub const STATUS_INVALID_ARG: i32 = -4;

const MAX_LOADED_PLUGINS: usize = 32;
const MAX_PLUGIN_SUBMENUS: usize = 128;
const MAX_PLUGIN_ITEMS: usize = 2048;
const MAX_PLUGIN_CSTR_LEN: usize = 512;
const MAX_PLUGIN_LOG_BYTES: u64 = 512 * 1024;

/// Custom 2D overlay draw primitive emitted by SDK v2 plugins and consumed once per frame by `render.rs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginDrawCmd {
    Rect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        rgba: u32,
    },
    Text {
        x: i32,
        y: i32,
        text: String,
        rgba: u32,
    },
}

pub type ActionCallback = extern "C" fn(user_data: usize);
pub type ToggleCallback = extern "C" fn(enabled: bool, user_data: usize);
pub type SliderCallback = extern "C" fn(value: f32, user_data: usize);

type PluginInitFn =
    unsafe extern "C" fn(api: *const KARMAPluginApi, out_info: *mut KARMAPluginInfo) -> i32;
type PluginTickFn = extern "C" fn();
type PluginShutdownFn = extern "C" fn();

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct KARMAPluginInfo {
    pub api_version: u32,
    pub name: *const c_char,
    pub version: *const c_char,
    pub author: *const c_char,
    pub description: *const c_char,
}

impl Default for KARMAPluginInfo {
    fn default() -> Self {
        Self {
            api_version: KARMA_PLUGIN_API_VERSION,
            name: std::ptr::null(),
            version: std::ptr::null(),
            author: std::ptr::null(),
            description: std::ptr::null(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct KARMAPluginApi {
    pub api_version: u32,
    pub struct_size: u32,
    pub log: extern "C" fn(level: u32, msg: *const c_char),
    pub notify: extern "C" fn(title: *const c_char, subtitle: *const c_char, body: *const c_char),
    pub game_base: extern "C" fn() -> u64,
    pub lookup_rva: extern "C" fn(key: *const c_char) -> u64,
    pub safe_read: extern "C" fn(addr: u64, dst: *mut u8, len: usize) -> bool,
    pub safe_write: extern "C" fn(addr: u64, src: *const u8, len: usize) -> bool,
    pub local_ped: extern "C" fn() -> u64,
    pub current_vehicle: extern "C" fn() -> u64,
    pub get_player_pos: extern "C" fn(out_xyz: *mut f32) -> bool,
    pub teleport_player: extern "C" fn(x: f32, y: f32, z: f32) -> bool,
    pub register_submenu: extern "C" fn(title: *const c_char, description: *const c_char) -> u32,
    pub add_action: extern "C" fn(
        submenu_id: u32,
        label: *const c_char,
        description: *const c_char,
        cb: ActionCallback,
        user_data: usize,
    ) -> u32,
    pub add_toggle: extern "C" fn(
        submenu_id: u32,
        label: *const c_char,
        description: *const c_char,
        initial: bool,
        cb: ToggleCallback,
        user_data: usize,
    ) -> u32,
    pub add_slider: extern "C" fn(
        submenu_id: u32,
        label: *const c_char,
        description: *const c_char,
        initial: f32,
        min: f32,
        max: f32,
        step: f32,
        cb: SliderCallback,
        user_data: usize,
    ) -> u32,
    // --- SDK v2 extensions (appended strictly after all 14 v1 callbacks for 100% v1 ABI compatibility) ---
    pub register_child_submenu: extern "C" fn(
        parent_submenu_id: u32,
        title: *const c_char,
        description: *const c_char,
    ) -> u32,
    pub spawn_vehicle: extern "C" fn(hash64: u64, warp_inside: bool) -> bool,
    pub spawn_ped: extern "C" fn(hash64: u64, role: u8) -> bool,
    pub give_item: extern "C" fn(item_hash32: u32, quantity: u32) -> bool,
    pub equip_wardrobe_item: extern "C" fn(item_hash32: u32, var_hash32: u32) -> bool,
    pub set_weather: extern "C" fn(weather_id: i32, lock: bool) -> bool,
    pub set_time: extern "C" fn(hour: i32, minute: i32, second: i32) -> bool,
    pub set_time_scale: extern "C" fn(scale: f32) -> bool,
    pub draw_overlay_rect: extern "C" fn(x: i32, y: i32, w: i32, h: i32, rgba: u32),
    pub draw_overlay_text: extern "C" fn(x: i32, y: i32, text: *const c_char, rgba: u32),
    // --- SDK v3 extensions (appended strictly after all v1+v2 callbacks for 100% v1/v2 ABI compatibility) ---
    pub launch_script_by_hash: extern "C" fn(script_hash32: u32) -> bool,
    pub set_rainbomizer_traffic: extern "C" fn(enabled: bool) -> bool,
    pub set_rainbomizer_peds: extern "C" fn(enabled: bool) -> bool,
    pub randomize_player_outfit: extern "C" fn() -> bool,
    // --- SDK v4 extensions (appended strictly after all v1+v2+v3 callbacks for 100% v1-v3 ABI compatibility) ---
    pub set_trainer_feature: extern "C" fn(feature_key: *const c_char, enabled: bool) -> bool,
    pub invoke_trainer_action: extern "C" fn(action_key: *const c_char, arg_f32: f32) -> bool,
    // --- SDK v5 extensions (appended strictly after all v1-v4 callbacks for 100% v1-v4 ABI compatibility) ---
    pub get_trainer_feature: extern "C" fn(feature_key: *const c_char, out_value: *mut f32) -> i32,
    pub invoke_trainer_action_u64: extern "C" fn(action_key: *const c_char, arg_u64: u64) -> i32,
    pub list_trainer_capabilities: extern "C" fn(out_buf: *mut u8, out_cap: usize) -> usize,
    // --- SDK v6 extensions (appended strictly after all v1-v5 callbacks for 100% v1-v5 ABI compatibility) ---
    pub set_custom_header_png: extern "C" fn(path_utf8: *const c_char) -> bool,
    pub clear_custom_header_png: extern "C" fn(),
}

const fn make_host_plugin_api(api_version: u32, struct_size: usize) -> KARMAPluginApi {
    KARMAPluginApi {
        api_version,
        struct_size: struct_size as u32,
        log: host_log,
        notify: host_notify,
        game_base: host_game_base,
        lookup_rva: host_lookup_rva,
        safe_read: host_safe_read,
        safe_write: host_safe_write,
        local_ped: host_local_ped,
        current_vehicle: host_current_vehicle,
        get_player_pos: host_get_player_pos,
        teleport_player: host_teleport_player,
        register_submenu: host_register_submenu,
        add_action: host_add_action,
        add_toggle: host_add_toggle,
        add_slider: host_add_slider,
        register_child_submenu: host_register_child_submenu,
        spawn_vehicle: host_spawn_vehicle,
        spawn_ped: host_spawn_ped,
        give_item: host_give_item,
        equip_wardrobe_item: host_equip_wardrobe_item,
        set_weather: host_set_weather,
        set_time: host_set_time,
        set_time_scale: host_set_time_scale,
        draw_overlay_rect: host_draw_overlay_rect,
        draw_overlay_text: host_draw_overlay_text,
        launch_script_by_hash: host_launch_script_by_hash,
        set_rainbomizer_traffic: host_set_rainbomizer_traffic,
        set_rainbomizer_peds: host_set_rainbomizer_peds,
        randomize_player_outfit: host_randomize_player_outfit,
        set_trainer_feature: host_set_trainer_feature,
        invoke_trainer_action: host_invoke_trainer_action,
        get_trainer_feature: host_get_trainer_feature,
        invoke_trainer_action_u64: host_invoke_trainer_action_u64,
        list_trainer_capabilities: host_list_trainer_capabilities,
        set_custom_header_png: host_set_custom_header_png,
        clear_custom_header_png: host_clear_custom_header_png,
    }
}

static HOST_PLUGIN_API: KARMAPluginApi =
    make_host_plugin_api(KARMA_PLUGIN_API_VERSION, size_of::<KARMAPluginApi>());
static HOST_PLUGIN_API_V5: KARMAPluginApi = make_host_plugin_api(5, KARMA_PLUGIN_API_V5_SIZE);
static HOST_PLUGIN_API_V4: KARMAPluginApi = make_host_plugin_api(4, KARMA_PLUGIN_API_V4_SIZE);
static HOST_PLUGIN_API_V3: KARMAPluginApi = make_host_plugin_api(3, KARMA_PLUGIN_API_V3_SIZE);
static HOST_PLUGIN_API_V2: KARMAPluginApi = make_host_plugin_api(2, KARMA_PLUGIN_API_V2_SIZE);
static HOST_PLUGIN_API_V1: KARMAPluginApi = make_host_plugin_api(1, KARMA_PLUGIN_API_V1_SIZE);

/// UI snapshot of one loaded native plugin.
#[derive(Clone, Debug)]
pub struct LoadedPluginSummary {
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub filename: String,
    pub submenu_count: usize,
}

/// UI snapshot of one registered plugin submenu.
#[derive(Clone, Debug)]
pub struct PluginSubmenuSnapshot {
    pub id: u32,
    pub parent_id: u32,
    pub plugin_name: String,
    pub title: String,
    pub description: String,
    pub item_count: usize,
}

/// UI snapshot of a single plugin menu item's kind & live state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PluginItemKindSnapshot {
    Action,
    Toggle { enabled: bool },
    Slider { value: f32, min: f32, max: f32, step: f32 },
}

/// UI snapshot of one registered plugin menu item.
#[derive(Clone, Debug)]
pub struct PluginMenuItemSnapshot {
    pub id: u32,
    pub label: String,
    pub description: String,
    pub kind: PluginItemKindSnapshot,
}

struct LoadedPlugin {
    plugin_token: u32,
    hmodule: usize,
    filename: String,
    name: String,
    version: String,
    author: String,
    description: String,
    tick_fn: Option<PluginTickFn>,
    shutdown_fn: Option<PluginShutdownFn>,
}

struct RegisteredSubmenu {
    id: u32,
    parent_id: u32,
    plugin_token: u32,
    plugin_name: String,
    title: String,
    description: String,
}

enum RegisteredItemKind {
    Action {
        cb: ActionCallback,
        user_data: usize,
    },
    Toggle {
        enabled: bool,
        cb: ToggleCallback,
        user_data: usize,
    },
    Slider {
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        cb: SliderCallback,
        user_data: usize,
    },
}

struct RegisteredItem {
    id: u32,
    submenu_id: u32,
    label: String,
    description: String,
    kind: RegisteredItemKind,
}

enum CallbackDispatch {
    Action(ActionCallback, usize),
    Toggle(ToggleCallback, bool, usize),
    Slider(SliderCallback, f32, usize),
}

struct PluginRegistry {
    plugins: Vec<LoadedPlugin>,
    submenus: Vec<RegisteredSubmenu>,
    items: Vec<RegisteredItem>,
    errors: Vec<String>,
    next_submenu_id: u32,
    next_item_id: u32,
    next_plugin_token: u32,
    active_init_token: u32,
    active_init_name: String,
}

impl PluginRegistry {
    const fn new() -> Self {
        Self {
            plugins: Vec::new(),
            submenus: Vec::new(),
            items: Vec::new(),
            errors: Vec::new(),
            next_submenu_id: 1,
            next_item_id: 1,
            next_plugin_token: 1,
            active_init_token: 0,
            active_init_name: String::new(),
        }
    }
}

static PLUGIN_COUNT: AtomicUsize = AtomicUsize::new(0);
static HAS_PLUGIN_TOASTS: AtomicBool = AtomicBool::new(false);
static HAS_PLUGIN_DRAW_CMDS: AtomicBool = AtomicBool::new(false);
static IN_PLUGIN_TICK: AtomicBool = AtomicBool::new(false);
static PLUGINS_ENABLED: AtomicBool = AtomicBool::new(true);

static CACHED_PED: AtomicU64 = AtomicU64::new(0);
static CACHED_VEH: AtomicU64 = AtomicU64::new(0);
static CACHED_POS_X: AtomicU32 = AtomicU32::new(0);
static CACHED_POS_Y: AtomicU32 = AtomicU32::new(0);
static CACHED_POS_Z: AtomicU32 = AtomicU32::new(0);
static CACHED_POS_VALID: AtomicBool = AtomicBool::new(false);
static PLUGIN_LOOP_MASK: AtomicU64 = AtomicU64::new(0);
static PLUGIN_LOOP_MASK_EX: AtomicU64 = AtomicU64::new(0);
static PLUGIN_LOOP_MASK_EX2: AtomicU64 = AtomicU64::new(0);
static PLUGIN_GRAVITY_OVERRIDE: AtomicBool = AtomicBool::new(false);
static PLUGIN_WORLD_GRAVITY_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());

/// Normalizes a plugin gravity input into a validated engine scale factor (`0.02..=3.0`).
/// Legacy `m/s^2` values (`> 3.0 && <= 30.0`, e.g. `9.8`) auto-convert via `/ 9.8`.
#[cfg_attr(feature = "coop-standalone", allow(dead_code))]
#[inline]
pub(crate) fn normalize_plugin_gravity_scale(raw: f32) -> Option<f32> {
    if !raw.is_finite() || raw < 0.0 || raw > 30.0 {
        return None;
    }
    let scale = if raw > 3.0 { raw / 9.8 } else { raw };
    Some(scale.clamp(0.02, 3.0))
}
static PLUGIN_TIME_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static PLUGIN_FUN_GUN_MODE: AtomicU32 = AtomicU32::new(0);
static PLUGIN_RAINBO_TRAFFIC_ALL: AtomicBool = AtomicBool::new(false);
static PLUGIN_RAINBO_PEDS_ANIMALS: AtomicBool = AtomicBool::new(false);
static PLUGIN_RAINBO_TRAFFIC_COLORS: AtomicBool = AtomicBool::new(false);
static PLUGIN_RAINBO_NPC_OUTFITS: AtomicBool = AtomicBool::new(false);
static PLUGIN_RAINBO_SKY: AtomicBool = AtomicBool::new(false);
static PLUGIN_RAINBO_IN_PLACE: AtomicBool = AtomicBool::new(false);
static LAST_SPAWNED_VEH_HASH64: AtomicU64 = AtomicU64::new(0);
static PLUGIN_CUSTOM_HEADER_GEN: AtomicU64 = AtomicU64::new(0);
static PLUGIN_CUSTOM_HEADER_PATH: Mutex<Option<String>> = Mutex::new(None);

/// Returns the active SDK v6 plugin custom header banner path override, if any.
pub fn plugin_custom_header_override() -> Option<String> {
    if PLUGIN_CUSTOM_HEADER_GEN.load(Ordering::Relaxed) == 0 {
        return None;
    }
    PLUGIN_CUSTOM_HEADER_PATH
        .lock()
        .ok()
        .and_then(|g| g.clone())
}

/// Lock-free generation counter bumped whenever an SDK v6 plugin updates or clears its header banner.
#[inline]
pub fn plugin_custom_header_gen() -> u64 {
    PLUGIN_CUSTOM_HEADER_GEN.load(Ordering::Relaxed)
}

fn clear_plugin_custom_header_internal() {
    let had = {
        let mut g = PLUGIN_CUSTOM_HEADER_PATH
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        g.take().is_some()
    };
    if had {
        PLUGIN_CUSTOM_HEADER_GEN.fetch_add(1, Ordering::AcqRel);
        crate::render::invalidate_custom_header_cache();
    }
}

/// Syncs the most recently spawned vehicle hash (from KARMA UI or SDK) for `spawn_last_vehicle`.
#[inline]
pub fn sync_last_spawned_veh_hash(hash64: u64) {
    if hash64 != 0 && LAST_SPAWNED_VEH_HASH64.load(Ordering::Relaxed) != hash64 {
        LAST_SPAWNED_VEH_HASH64.store(hash64, Ordering::Relaxed);
    }
}

/// Returns `(loop_mask, loop_mask_ex)` currently asserted by loaded SDK v4+ plugins (`0.00 ms` lock-free).
#[inline]
pub fn active_plugin_loop_masks() -> (u64, u64) {
    (
        PLUGIN_LOOP_MASK.load(Ordering::Relaxed),
        PLUGIN_LOOP_MASK_EX.load(Ordering::Relaxed),
    )
}

/// Returns `loop_mask_ex2` currently asserted by loaded SDK v5+ plugins (`0.00 ms` lock-free).
#[inline]
pub fn active_plugin_loop_mask_ex2() -> u64 {
    PLUGIN_LOOP_MASK_EX2.load(Ordering::Relaxed)
}

fn clear_all_plugin_feature_loops() {
    let prev_m = PLUGIN_LOOP_MASK.swap(0, Ordering::AcqRel);
    let prev_ex = PLUGIN_LOOP_MASK_EX.swap(0, Ordering::AcqRel);
    let prev_ex2 = PLUGIN_LOOP_MASK_EX2.swap(0, Ordering::AcqRel);
    if prev_m != 0 {
        hook::set_loop_mask(hook::active_loop_mask() & !prev_m);
    }
    if prev_ex != 0 {
        hook::set_loop_mask_ex(hook::active_loop_mask_ex() & !prev_ex);
    }
    if prev_ex2 != 0 {
        hook::set_loop_mask_ex2(hook::active_loop_mask_ex2() & !prev_ex2);
    }
    if PLUGIN_GRAVITY_OVERRIDE.swap(false, Ordering::AcqRel) {
        PLUGIN_WORLD_GRAVITY_BITS.store(1.0f32.to_bits(), Ordering::Relaxed);
        let _ = hook::enqueue(MainThreadCmd::SetWorldGravity(1.0));
    }
    if (prev_m & hook::LOOP_VEH_INVISIBLE) != 0 {
        let _ = hook::enqueue(MainThreadCmd::SetVehicleInvisible(false));
    }
    if (prev_ex & hook::LOOP_EX_ANIMAL_RIDE) != 0 {
        let _ = hook::enqueue(MainThreadCmd::ClearRidePed);
    }
    PLUGIN_RAINBO_TRAFFIC_ALL.store(false, Ordering::Relaxed);
    PLUGIN_RAINBO_PEDS_ANIMALS.store(false, Ordering::Relaxed);
    PLUGIN_RAINBO_TRAFFIC_COLORS.store(false, Ordering::Relaxed);
    PLUGIN_RAINBO_NPC_OUTFITS.store(false, Ordering::Relaxed);
    PLUGIN_RAINBO_SKY.store(false, Ordering::Relaxed);
    PLUGIN_RAINBO_IN_PLACE.store(false, Ordering::Relaxed);
    PLUGIN_FUN_GUN_MODE.store(0, Ordering::Relaxed);
}

/// P1-16: Syncs all registered plugin toggle UI items back to `false` when `disable_all_chaos` runs.
#[cfg_attr(feature = "coop-standalone", allow(dead_code))]
fn reset_all_plugin_ui_toggles() {
    if let Ok(mut reg) = PLUGIN_REGISTRY.lock() {
        for item in &mut reg.items {
            if let RegisteredItemKind::Toggle { enabled, .. } = &mut item.kind {
                *enabled = false;
            }
        }
    }
}

#[inline]
fn reinforce_plugin_loop_masks() {
    let pm = PLUGIN_LOOP_MASK.load(Ordering::Relaxed);
    if pm != 0 {
        let cur = hook::active_loop_mask();
        if (cur & pm) != pm {
            hook::set_loop_mask(cur | pm);
        }
    }
    let pex = PLUGIN_LOOP_MASK_EX.load(Ordering::Relaxed);
    if pex != 0 {
        let cur_ex = hook::active_loop_mask_ex();
        if (cur_ex & pex) != pex {
            hook::set_loop_mask_ex(cur_ex | pex);
        }
    }
    let pex2 = PLUGIN_LOOP_MASK_EX2.load(Ordering::Relaxed);
    if pex2 != 0 {
        let cur_ex2 = hook::active_loop_mask_ex2();
        if (cur_ex2 & pex2) != pex2 {
            hook::set_loop_mask_ex2(cur_ex2 | pex2);
        }
    }
}

static PLUGIN_LIFECYCLE_LOCK: Mutex<()> = Mutex::new(());
/// P0-2 active-call drain barrier: `tick_plugins()` & `invoke_item()` hold a read lock across
/// foreign plugin DLL calls; `unload_all_plugins_locked()` takes the write lock before `shutdown()`
/// and `FreeLibrary()` so no thread can ever be executing inside an unmapped DLL!
static PLUGIN_EXEC_LOCK: RwLock<()> = RwLock::new(());
static PLUGIN_REGISTRY: Mutex<PluginRegistry> = Mutex::new(PluginRegistry::new());
static PLUGIN_STUFF_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static PLUGIN_RVAS: Mutex<Option<Arc<RvaTable>>> = Mutex::new(None);
static PLUGIN_TOASTS: Mutex<VecDeque<(String, String, String)>> = Mutex::new(VecDeque::new());
static PLUGIN_DRAW_STAGE: Mutex<Vec<PluginDrawCmd>> = Mutex::new(Vec::new());
static PLUGIN_DRAW_FRONT: Mutex<Vec<PluginDrawCmd>> = Mutex::new(Vec::new());

/// Fast lock-free check (`0.00 ms`) for whether SDK v2 plugins have active 2D overlay draw commands.
#[inline]
pub fn has_plugin_draw_cmds() -> bool {
    HAS_PLUGIN_DRAW_CMDS.load(Ordering::Acquire)
}

/// Non-destructively snapshots the latest double-buffered SDK v2 2D overlay draw primitives.
///
/// Safe for render rates higher than the simulation tick rate (e.g. 120–240 FPS rendering vs
/// 60 Hz `tick_plugins()`): never clears the front buffer mid-tick, eliminating 30–60 Hz HUD
/// strobe flicker. `tick_plugins()` swaps in the next frame's commands atomically.
pub fn snapshot_plugin_draw_cmds() -> Vec<PluginDrawCmd> {
    if !HAS_PLUGIN_DRAW_CMDS.load(Ordering::Acquire) {
        return Vec::new();
    }
    if let Ok(q) = PLUGIN_DRAW_FRONT.try_lock() {
        q.clone()
    } else {
        Vec::new()
    }
}

/// Destructively drains all queued SDK v2 2D overlay draw primitives (retained for tests / callers).
pub fn take_plugin_draw_cmds() -> Vec<PluginDrawCmd> {
    if !HAS_PLUGIN_DRAW_CMDS.load(Ordering::Acquire) {
        return Vec::new();
    }
    if let Ok(mut q) = PLUGIN_DRAW_FRONT.try_lock() {
        HAS_PLUGIN_DRAW_CMDS.store(false, Ordering::Release);
        std::mem::take(&mut *q)
    } else {
        Vec::new()
    }
}

/// Fast lock-free check (`0.00 ms`) for whether any native plugins are currently loaded.
#[inline]
pub fn has_loaded_plugins() -> bool {
    PLUGIN_COUNT.load(Ordering::Relaxed) != 0
}

/// Returns the number of currently loaded native plugins.
#[inline]
pub fn loaded_count() -> usize {
    PLUGIN_COUNT.load(Ordering::Relaxed)
}

/// Returns whether the native plugin loader is enabled in config (`[plugins] enabled`).
#[inline]
pub fn is_enabled() -> bool {
    PLUGINS_ENABLED.load(Ordering::Relaxed)
}

/// Updates the cached `RvaTable` used by plugin `lookup_rva` & live player helpers.
pub fn sync_rvas(rvas: &RvaTable) {
    let mut g = PLUGIN_RVAS.lock().unwrap_or_else(|e| e.into_inner());
    *g = Some(Arc::new(rvas.clone()));
}

/// Updates lock-free cached player pointers & world coordinates for plugin callbacks.
pub fn update_world_snapshot(ped: u64, veh: u64, xyz: Option<[f32; 3]>) {
    CACHED_PED.store(ped, Ordering::Relaxed);
    CACHED_VEH.store(veh, Ordering::Relaxed);
    if let Some(pos) = xyz
        && pos.iter().all(|v| v.is_finite())
    {
        CACHED_POS_X.store(pos[0].to_bits(), Ordering::Relaxed);
        CACHED_POS_Y.store(pos[1].to_bits(), Ordering::Relaxed);
        CACHED_POS_Z.store(pos[2].to_bits(), Ordering::Relaxed);
        CACHED_POS_VALID.store(true, Ordering::Release);
    } else if ped == 0 {
        CACHED_POS_VALID.store(false, Ordering::Release);
    }
}

/// Ensures `karmaStuff/plugins/` exists and loads all `*.dll` plugins if `enabled == true`.
pub fn init_plugins(stuff_dir: &Path, enabled: bool) {
    PLUGINS_ENABLED.store(enabled, Ordering::Release);
    {
        let mut g = PLUGIN_STUFF_DIR.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(stuff_dir.to_path_buf());
    }
    let plugins_dir = stuff_dir.join("plugins");
    let _ = std::fs::create_dir_all(&plugins_dir);
    if !enabled {
        write_plugin_log("INFO", "Plugin loader disabled via [plugins] enabled = false.");
        return;
    }
    let _ = reload_plugins();
}

/// Unloads any active plugins and scans `karmaStuff/plugins/*.dll` fresh.
/// Returns `(loaded_count, error_count)`.
pub fn reload_plugins() -> (usize, usize) {
    let _life = PLUGIN_LIFECYCLE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    unload_all_plugins_locked();

    let stuff_dir = PLUGIN_STUFF_DIR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let Some(stuff_dir) = stuff_dir else {
        return (0, 0);
    };
    let plugins_dir = stuff_dir.join("plugins");
    if let Err(err) = std::fs::create_dir_all(&plugins_dir) {
        let msg = format!("Could not create plugins dir {}: {err}", plugins_dir.display());
        write_plugin_log("ERROR", &msg);
        PLUGIN_REGISTRY
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .errors
            .push(msg);
        return (0, 1);
    }

    let mut dlls: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&plugins_dir) {
        for ent in entries.flatten() {
            let p = ent.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
            {
                dlls.push(p);
            }
        }
    }
    dlls.sort();

    if dlls.is_empty() {
        write_plugin_log(
            "INFO",
            &format!("Scanned {} — 0 plugins found.", plugins_dir.display()),
        );
        return (0, 0);
    }

    let mut loaded = 0usize;
    let mut errors = 0usize;
    for dll in dlls {
        if loaded >= MAX_LOADED_PLUGINS {
            let msg = format!(
                "Skipped {} — reached max {} loaded native plugins",
                dll.display(),
                MAX_LOADED_PLUGINS
            );
            write_plugin_log("WARN", &msg);
            errors += 1;
            break;
        }
        match load_single_plugin_locked(&dll) {
            Ok(label) => {
                loaded += 1;
                write_plugin_log("INFO", &format!("Loaded plugin: {label}"));
            }
            Err(err) => {
                errors += 1;
                write_plugin_log("ERROR", &err);
                PLUGIN_REGISTRY
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .errors
                    .push(err);
            }
        }
    }
    PLUGIN_COUNT.store(loaded, Ordering::Release);
    (loaded, errors)
}

/// Cleanly shuts down all loaded plugins, clears registered menus/items, and calls `FreeLibrary`.
pub fn unload_all_plugins() {
    let _life = PLUGIN_LIFECYCLE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    unload_all_plugins_locked();
}

fn unload_all_plugins_locked() {
    PLUGIN_COUNT.store(0, Ordering::Release);
    IN_PLUGIN_TICK.store(false, Ordering::Release);
    HAS_PLUGIN_DRAW_CMDS.store(false, Ordering::Release);
    clear_all_plugin_feature_loops();
    clear_plugin_custom_header_internal();
    if let Ok(mut dq) = PLUGIN_DRAW_STAGE.lock() {
        dq.clear();
    }
    if let Ok(mut dq) = PLUGIN_DRAW_FRONT.lock() {
        dq.clear();
    }
    let drained: Vec<LoadedPlugin> = {
        let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        reg.submenus.clear();
        reg.items.clear();
        reg.errors.clear();
        reg.active_init_token = 0;
        reg.active_init_name.clear();
        std::mem::take(&mut reg.plugins)
    };
    if drained.is_empty() {
        return;
    }
    // P0-2: Wait for every in-flight `tick_plugins()` and `invoke_item()` callback to exit
    // foreign plugin DLL code BEFORE invoking `shutdown()` and `FreeLibrary()`!
    let _exec_drain = PLUGIN_EXEC_LOCK.write().unwrap_or_else(|e| e.into_inner());
    let n = drained.len();
    for p in drained {
        if let Some(shutdown) = p.shutdown_fn {
            let _ = catch_unwind(AssertUnwindSafe(|| shutdown()));
        }
        if p.hmodule != 0 {
            // SAFETY: Valid `HMODULE` returned by `LoadLibraryW` for this plugin; all callbacks
            // and menu registrations were already cleared before freeing.
            unsafe {
                let _ = FreeLibrary(p.hmodule as *mut c_void);
            }
        }
    }
    write_plugin_log("INFO", &format!("Unloaded {n} native plugin(s) cleanly."));
}

fn load_single_plugin_locked(path: &Path) -> Result<String, String> {
    let filename = path
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or("plugin.dll")
        .to_owned();
    let fallback_name = path
        .file_stem()
        .and_then(|f| f.to_str())
        .unwrap_or("Plugin")
        .to_owned();

    let wide: Vec<u16> = OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: NUL-terminated UTF-16 path passed to Win32 `LoadLibraryW`.
    let hmod = unsafe { LoadLibraryW(wide.as_ptr()) };
    if hmod.is_null() {
        return Err(format!("{filename}: LoadLibraryW failed"));
    }

    // SAFETY: Valid `HMODULE` + NUL-terminated ASCII symbol names.
    let init_sym = unsafe { GetProcAddress(hmod, b"karma_plugin_init\0".as_ptr()) };
    let Some(init_raw) = init_sym else {
        unsafe {
            let _ = FreeLibrary(hmod);
        }
        return Err(format!("{filename}: missing required export `karma_plugin_init`"));
    };
    let tick_fn: Option<PluginTickFn> =
        unsafe { GetProcAddress(hmod, b"karma_plugin_tick\0".as_ptr()) }.map(|f| unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, PluginTickFn>(f)
        });
    let shutdown_fn: Option<PluginShutdownFn> =
        unsafe { GetProcAddress(hmod, b"karma_plugin_shutdown\0".as_ptr()) }.map(|f| unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, PluginShutdownFn>(f)
        });
    let init_fn: PluginInitFn = unsafe {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, PluginInitFn>(init_raw)
    };

    let token = {
        let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        let tok = reg.next_plugin_token;
        reg.next_plugin_token = reg.next_plugin_token.wrapping_add(1).max(1);
        reg.active_init_token = tok;
        reg.active_init_name = fallback_name.clone();
        tok
    };

    let mut info = KARMAPluginInfo::default();
    let init_res = invoke_plugin_init_with_compat(init_fn, &mut info);

    let rc = match init_res {
        Ok(code) => code,
        Err(_) => {
            rollback_plugin_registrations(token);
            unsafe {
                let _ = FreeLibrary(hmod);
            }
            return Err(format!("{filename}: karma_plugin_init panicked"));
        }
    };

    if rc != 0 {
        rollback_plugin_registrations(token);
        unsafe {
            let _ = FreeLibrary(hmod);
        }
        return Err(format!("{filename}: karma_plugin_init returned error code {rc}"));
    }

    if info.api_version == 0 || info.api_version > KARMA_PLUGIN_API_VERSION {
        if let Some(shutdown) = shutdown_fn {
            let _ = catch_unwind(AssertUnwindSafe(|| shutdown()));
        }
        rollback_plugin_registrations(token);
        unsafe {
            let _ = FreeLibrary(hmod);
        }
        return Err(format!(
            "{filename}: unsupported plugin API version {} (supported 1..={})",
            info.api_version, KARMA_PLUGIN_API_VERSION
        ));
    }

    let name = read_cstr_opt(info.name).unwrap_or(fallback_name);
    let version = read_cstr_opt(info.version).unwrap_or_else(|| "1.0.0".to_owned());
    let author = read_cstr_opt(info.author).unwrap_or_else(|| "Unknown".to_owned());
    let description =
        read_cstr_opt(info.description).unwrap_or_else(|| "Native KARMA DX12 plugin".to_owned());

    let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    reg.active_init_token = 0;
    reg.active_init_name.clear();
    for sub in &mut reg.submenus {
        if sub.plugin_token == token {
            sub.plugin_name = name.clone();
        }
    }
    reg.plugins.push(LoadedPlugin {
        plugin_token: token,
        hmodule: hmod as usize,
        filename: filename.clone(),
        name: name.clone(),
        version: version.clone(),
        author: author.clone(),
        description,
        tick_fn,
        shutdown_fn,
    });
    Ok(format!("{name} v{version} by {author} ({filename})"))
}

/// Invokes `karma_plugin_init` with automatic ABI negotiation for pre-compiled v1–v5 DLLs:
/// if a legacy DLL's `PluginContext::from_raw` rejects `api_version = 6` with `-1`, cleanly
/// steps down through `v5 -> v4 -> v3 -> v2 -> v1` headers without requiring plugin recompilation!
fn invoke_plugin_init_with_compat(
    init_fn: PluginInitFn,
    out_info: &mut KARMAPluginInfo,
) -> std::thread::Result<i32> {
    const API_TABLES: [&KARMAPluginApi; 6] = [
        &HOST_PLUGIN_API,
        &HOST_PLUGIN_API_V5,
        &HOST_PLUGIN_API_V4,
        &HOST_PLUGIN_API_V3,
        &HOST_PLUGIN_API_V2,
        &HOST_PLUGIN_API_V1,
    ];
    let mut last_rc = -1i32;
    for table in API_TABLES {
        *out_info = KARMAPluginInfo::default();
        let res = catch_unwind(AssertUnwindSafe(|| unsafe { init_fn(table, out_info) }));
        match res {
            Ok(-1) => {
                last_rc = -1;
                continue;
            }
            other => return other,
        }
    }
    Ok(last_rc)
}

fn rollback_plugin_registrations(token: u32) {
    let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    reg.active_init_token = 0;
    reg.active_init_name.clear();
    let removed_subs: Vec<u32> = reg
        .submenus
        .iter()
        .filter(|s| s.plugin_token == token)
        .map(|s| s.id)
        .collect();
    reg.submenus.retain(|s| s.plugin_token != token);
    if !removed_subs.is_empty() {
        reg.items.retain(|it| !removed_subs.contains(&it.submenu_id));
    }
}

/// Runs every loaded plugin's optional `karma_plugin_tick()` on the main simulation thread.
/// **0.00 ms** when 0 plugins are loaded (single relaxed atomic check).
pub fn tick_plugins() {
    if PLUGIN_COUNT.load(Ordering::Relaxed) == 0 {
        return;
    }
    let Ok(_exec_guard) = PLUGIN_EXEC_LOCK.try_read() else {
        return;
    };
    if PLUGIN_COUNT.load(Ordering::Acquire) == 0 {
        return;
    }
    reinforce_plugin_loop_masks();
    let ticks: Vec<PluginTickFn> = match PLUGIN_REGISTRY.try_lock() {
        Ok(reg) => reg.plugins.iter().filter_map(|p| p.tick_fn).collect(),
        Err(_) => return,
    };
    if let Ok(mut stage) = PLUGIN_DRAW_STAGE.lock() {
        stage.clear();
    }
    IN_PLUGIN_TICK.store(true, Ordering::Release);
    for tick in ticks {
        let _ = catch_unwind(AssertUnwindSafe(|| tick()));
    }
    IN_PLUGIN_TICK.store(false, Ordering::Release);

    // Atomically swap staged 2D HUD commands into the render front buffer so renderers
    // faster than the simulation tick rate read a consistent frame with zero strobe flicker.
    let staged = if let Ok(mut stage) = PLUGIN_DRAW_STAGE.lock() {
        std::mem::take(&mut *stage)
    } else {
        Vec::new()
    };
    let has_any = !staged.is_empty();
    if let Ok(mut front) = PLUGIN_DRAW_FRONT.lock() {
        *front = staged;
        HAS_PLUGIN_DRAW_CMDS.store(has_any, Ordering::Release);
    }
}

/// Drains pending `(title, subtitle, body)` toast notifications emitted by plugins.
/// Zero mutex locks when no plugin notifications are queued!
pub fn drain_notifications() -> Vec<(String, String, String)> {
    if !HAS_PLUGIN_TOASTS.load(Ordering::Acquire) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Ok(mut q) = PLUGIN_TOASTS.try_lock() {
        while let Some(item) = q.pop_front() {
            out.push(item);
        }
        HAS_PLUGIN_TOASTS.store(!q.is_empty(), Ordering::Release);
    }
    out
}

/// Returns UI snapshots of all loaded plugins.
pub fn loaded_plugins_summary() -> Vec<LoadedPluginSummary> {
    let reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    reg.plugins
        .iter()
        .map(|p| {
            let submenu_count = reg
                .submenus
                .iter()
                .filter(|s| s.plugin_token == p.plugin_token)
                .count();
            LoadedPluginSummary {
                name: p.name.clone(),
                version: p.version.clone(),
                author: p.author.clone(),
                description: p.description.clone(),
                filename: p.filename.clone(),
                submenu_count,
            }
        })
        .collect()
}

/// Returns any plugin load errors from the most recent scan/reload.
pub fn last_load_errors() -> Vec<String> {
    PLUGIN_REGISTRY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .errors
        .clone()
}

/// Returns UI snapshots of all top-level registered plugin submenus (`parent_id == 0`).
pub fn registered_submenus() -> Vec<PluginSubmenuSnapshot> {
    let reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    reg.submenus
        .iter()
        .filter(|s| s.parent_id == 0)
        .map(|s| {
            let item_count = reg.items.iter().filter(|it| it.submenu_id == s.id).count()
                + reg.submenus.iter().filter(|c| c.parent_id == s.id).count();
            PluginSubmenuSnapshot {
                id: s.id,
                parent_id: s.parent_id,
                plugin_name: s.plugin_name.clone(),
                title: s.title.clone(),
                description: s.description.clone(),
                item_count,
            }
        })
        .collect()
}

/// SDK v2: Returns UI snapshots of nested child submenus registered inside `parent_submenu_id`.
pub fn child_submenus(parent_submenu_id: u32) -> Vec<PluginSubmenuSnapshot> {
    let reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    reg.submenus
        .iter()
        .filter(|s| s.parent_id == parent_submenu_id)
        .map(|s| {
            let item_count = reg.items.iter().filter(|it| it.submenu_id == s.id).count()
                + reg.submenus.iter().filter(|c| c.parent_id == s.id).count();
            PluginSubmenuSnapshot {
                id: s.id,
                parent_id: s.parent_id,
                plugin_name: s.plugin_name.clone(),
                title: s.title.clone(),
                description: s.description.clone(),
                item_count,
            }
        })
        .collect()
}

/// Returns the title of a registered plugin submenu by ID.
pub fn submenu_title(submenu_id: u32) -> Option<String> {
    let reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    reg.submenus
        .iter()
        .find(|s| s.id == submenu_id)
        .map(|s| s.title.clone())
}

/// Returns UI snapshots of every registered item in `submenu_id`.
pub fn submenu_items(submenu_id: u32) -> Vec<PluginMenuItemSnapshot> {
    let reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    reg.items
        .iter()
        .filter(|it| it.submenu_id == submenu_id)
        .map(|it| {
            let kind = match it.kind {
                RegisteredItemKind::Action { .. } => PluginItemKindSnapshot::Action,
                RegisteredItemKind::Toggle { enabled, .. } => {
                    PluginItemKindSnapshot::Toggle { enabled }
                }
                RegisteredItemKind::Slider {
                    value,
                    min,
                    max,
                    step,
                    ..
                } => PluginItemKindSnapshot::Slider {
                    value,
                    min,
                    max,
                    step,
                },
            };
            PluginMenuItemSnapshot {
                id: it.id,
                label: it.label.clone(),
                description: it.description.clone(),
                kind,
            }
        })
        .collect()
}

/// Dispatches an Action press, Toggle flip, or Slider step (`step_dir: -1 / 0 / +1`) cleanly,
/// releasing the registry mutex BEFORE entering foreign plugin code so callbacks never deadlock.
pub fn invoke_item(item_id: u32, step_dir: i32) -> bool {
    let _exec_guard = PLUGIN_EXEC_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let dispatch = {
        let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        let Some(item) = reg.items.iter_mut().find(|it| it.id == item_id) else {
            return false;
        };
        match &mut item.kind {
            RegisteredItemKind::Action { cb, user_data } => {
                CallbackDispatch::Action(*cb, *user_data)
            }
            RegisteredItemKind::Toggle {
                enabled,
                cb,
                user_data,
            } => {
                *enabled = !*enabled;
                CallbackDispatch::Toggle(*cb, *enabled, *user_data)
            }
            RegisteredItemKind::Slider {
                value,
                min,
                max,
                step,
                cb,
                user_data,
            } => {
                let s = if step.is_finite() && *step > 0.0 {
                    *step
                } else {
                    0.1
                };
                let next = if step_dir == 0 {
                    let cand = *value + s;
                    if cand > *max + 1e-4 { *min } else { cand }
                } else {
                    (*value + s * (step_dir as f32)).clamp(*min, *max)
                };
                // Snap cleanly to step precision so floats stay free of `1.5000001` drift.
                *value = (next * 1000.0).round() / 1000.0;
                CallbackDispatch::Slider(*cb, *value, *user_data)
            }
        }
    };

    let _ = catch_unwind(AssertUnwindSafe(move || match dispatch {
        CallbackDispatch::Action(cb, ud) => cb(ud),
        CallbackDispatch::Toggle(cb, on, ud) => cb(on, ud),
        CallbackDispatch::Slider(cb, val, ud) => cb(val, ud),
    }));
    true
}

// ---------------------------------------------------------------------------
// Host C-ABI Callback Implementations
// ---------------------------------------------------------------------------

fn read_cstr_opt(ptr: *const c_char) -> Option<String> {
    let addr = ptr as usize;
    if addr < 0x10000 {
        return None;
    }
    // Validate pages before reading so a bogus/unterminated plugin pointer can never SEGV.
    let mut raw = Vec::<u8>::with_capacity(64);
    let mut off = 0usize;
    let mut chunk = [0u8; 64];
    while off < MAX_PLUGIN_CSTR_LEN {
        let Some(cur) = addr.checked_add(off) else {
            break;
        };
        let to_read = chunk.len().min(MAX_PLUGIN_CSTR_LEN - off);
        if trainer::safe_read_bytes(cur, &mut chunk[..to_read]) {
            if let Some(nul) = chunk[..to_read].iter().position(|&b| b == 0) {
                raw.extend_from_slice(&chunk[..nul]);
                break;
            }
            raw.extend_from_slice(&chunk[..to_read]);
            off += to_read;
        } else {
            // Near a page boundary, probe byte-by-byte until NUL or unmapped page.
            let mut b = [0u8; 1];
            while off < MAX_PLUGIN_CSTR_LEN {
                let Some(byte_addr) = addr.checked_add(off) else {
                    break;
                };
                if !trainer::safe_read_bytes(byte_addr, &mut b) || b[0] == 0 {
                    break;
                }
                raw.push(b[0]);
                off += 1;
            }
            break;
        }
    }
    if raw.is_empty() {
        return None;
    }
    let s = String::from_utf8_lossy(&raw).trim().to_owned();
    (!s.is_empty()).then_some(s)
}

fn write_plugin_log(level: &str, msg: &str) {
    let dir_opt = PLUGIN_STUFF_DIR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let Some(dir) = dir_opt else {
        return;
    };
    let log_path = dir.join("plugins.log");
    let truncate = std::fs::metadata(&log_path)
        .map(|m| m.len() >= MAX_PLUGIN_LOG_BYTES)
        .unwrap_or(false);
    let mut opts = OpenOptions::new();
    opts.create(true).write(true);
    if truncate {
        opts.truncate(true);
    } else {
        opts.append(true);
    }
    if let Ok(mut f) = opts.open(log_path) {
        if truncate {
            let _ = writeln!(f, "[INFO] Rotated plugins.log (> {} KiB)", MAX_PLUGIN_LOG_BYTES / 1024);
        }
        let _ = writeln!(f, "[{level}] {msg}");
    }
}

extern "C" fn host_log(level: u32, msg: *const c_char) {
    let Some(text) = read_cstr_opt(msg) else {
        return;
    };
    let tag = match level {
        1 => "WARN",
        2 => "ERROR",
        _ => "INFO",
    };
    write_plugin_log(tag, &text);
}

extern "C" fn host_notify(title: *const c_char, subtitle: *const c_char, body: *const c_char) {
    let t = read_cstr_opt(title).unwrap_or_else(|| "Plugin".to_owned());
    let s = read_cstr_opt(subtitle).unwrap_or_default();
    let b = read_cstr_opt(body).unwrap_or_default();
    if t.is_empty() && s.is_empty() && b.is_empty() {
        return;
    }
    let mut q = PLUGIN_TOASTS.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() >= 16 {
        q.pop_front();
    }
    q.push_back((t, s, b));
    HAS_PLUGIN_TOASTS.store(true, Ordering::Release);
}

extern "C" fn host_game_base() -> u64 {
    BRIDGE.title_image_base.load(Ordering::Relaxed)
}

extern "C" fn host_lookup_rva(key: *const c_char) -> u64 {
    let Some(name) = read_cstr_opt(key) else {
        return 0;
    };
    let rvas = PLUGIN_RVAS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    rvas.and_then(|r| r.lookup_by_name(&name)).unwrap_or(0)
}

extern "C" fn host_safe_read(addr: u64, dst: *mut u8, len: usize) -> bool {
    let dst_addr = dst as usize;
    if addr < 0x10000
        || dst_addr < 0x10000
        || len == 0
        || len > 16 * 1024 * 1024
        || !trainer::is_writable_range(dst_addr, len)
    {
        return false;
    }
    // SAFETY: `dst_addr..dst_addr+len` was verified writable via Win32 `VirtualQuery`.
    let buf = unsafe { std::slice::from_raw_parts_mut(dst, len) };
    trainer::safe_read_bytes(addr as usize, buf)
}

extern "C" fn host_safe_write(addr: u64, src: *const u8, len: usize) -> bool {
    let src_addr = src as usize;
    if addr < 0x10000 || src_addr < 0x10000 || len == 0 || len > 16 * 1024 * 1024 {
        return false;
    }
    // Validate and copy `src` through `safe_read_bytes` first so a bogus/unmapped plugin source
    // buffer can never SEGV (and overlapping src/dst regions are copied safely).
    let mut tmp = vec![0u8; len];
    if !trainer::safe_read_bytes(src_addr, &mut tmp) {
        return false;
    }
    trainer::safe_write_bytes(addr as usize, &tmp)
}

extern "C" fn host_local_ped() -> u64 {
    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
    if base != 0
        && let Some(rvas) = PLUGIN_RVAS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        && rvas.local_player_ped != 0
        && let Some(ped) = trainer::safe_read::<u64>((base + rvas.local_player_ped) as usize)
        && ped > 0x10000
    {
        CACHED_PED.store(ped, Ordering::Relaxed);
        return ped;
    }
    CACHED_PED.load(Ordering::Relaxed)
}

extern "C" fn host_current_vehicle() -> u64 {
    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
    if base != 0
        && let Some(rvas) = PLUGIN_RVAS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        && rvas.current_vehicle != 0
        && let Some(veh) = trainer::safe_read::<u64>((base + rvas.current_vehicle) as usize)
    {
        let v = if veh > 0x10000 { veh } else { 0 };
        CACHED_VEH.store(v, Ordering::Relaxed);
        return v;
    }
    CACHED_VEH.load(Ordering::Relaxed)
}

extern "C" fn host_get_player_pos(out_xyz: *mut f32) -> bool {
    let out_addr = out_xyz as usize;
    if out_addr < 0x10000 || !trainer::is_writable_range(out_addr, size_of::<[f32; 3]>()) {
        return false;
    }
    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
    if base != 0
        && let Some(rvas) = PLUGIN_RVAS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        && rvas.local_player_ped != 0
        && rvas.ped_pos_packed != 0
        && let Some(ped) = trainer::safe_read::<u64>((base + rvas.local_player_ped) as usize)
        && ped > 0x10000
        && let Some(raw_pos) = trainer::safe_read::<[u32; 4]>((ped + rvas.ped_pos_packed) as usize)
    {
        let pos = trainer::unpack_sector_pos(raw_pos);
        if pos.iter().all(|v| v.is_finite() && v.abs() < 100_000.0) {
            CACHED_POS_X.store(pos[0].to_bits(), Ordering::Relaxed);
            CACHED_POS_Y.store(pos[1].to_bits(), Ordering::Relaxed);
            CACHED_POS_Z.store(pos[2].to_bits(), Ordering::Relaxed);
            CACHED_POS_VALID.store(true, Ordering::Release);
            // SAFETY: Caller guarantees `out_xyz` points to at least 3 `f32` elements.
            unsafe {
                *out_xyz.add(0) = pos[0];
                *out_xyz.add(1) = pos[1];
                *out_xyz.add(2) = pos[2];
            }
            return true;
        }
    }
    if !CACHED_POS_VALID.load(Ordering::Acquire) {
        return false;
    }
    let x = f32::from_bits(CACHED_POS_X.load(Ordering::Relaxed));
    let y = f32::from_bits(CACHED_POS_Y.load(Ordering::Relaxed));
    let z = f32::from_bits(CACHED_POS_Z.load(Ordering::Relaxed));
    // SAFETY: Caller guarantees `out_xyz` points to at least 3 `f32` elements.
    unsafe {
        *out_xyz.add(0) = x;
        *out_xyz.add(1) = y;
        *out_xyz.add(2) = z;
    }
    true
}

extern "C" fn host_teleport_player(x: f32, y: f32, z: f32) -> bool {
    if !x.is_finite() || !y.is_finite() || !z.is_finite() {
        return false;
    }
    if hook::enqueue(MainThreadCmd::Teleport([x, y, z])) {
        return true;
    }
    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
    if base != 0
        && let Some(rvas) = PLUGIN_RVAS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    {
        return trainer::direct_teleport(base, &rvas, [x, y, z]).is_ok();
    }
    false
}

extern "C" fn host_register_submenu(title: *const c_char, description: *const c_char) -> u32 {
    let title = read_cstr_opt(title).unwrap_or_else(|| "Plugin Menu".to_owned());
    let description = read_cstr_opt(description).unwrap_or_default();
    let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    if reg.submenus.len() >= MAX_PLUGIN_SUBMENUS {
        return 0;
    }
    let id = reg.next_submenu_id;
    reg.next_submenu_id = reg.next_submenu_id.wrapping_add(1).max(1);
    let token = reg.active_init_token;
    let plugin_name = if reg.active_init_name.is_empty() {
        "Plugin".to_owned()
    } else {
        reg.active_init_name.clone()
    };
    reg.submenus.push(RegisteredSubmenu {
        id,
        parent_id: 0,
        plugin_token: token,
        plugin_name,
        title,
        description,
    });
    id
}

extern "C" fn host_register_child_submenu(
    parent_submenu_id: u32,
    title: *const c_char,
    description: *const c_char,
) -> u32 {
    if parent_submenu_id == 0 {
        return 0;
    }
    let title = read_cstr_opt(title).unwrap_or_else(|| "Submenu".to_owned());
    let description = read_cstr_opt(description).unwrap_or_default();
    let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    if reg.submenus.len() >= MAX_PLUGIN_SUBMENUS {
        return 0;
    }
    let Some(parent) = reg.submenus.iter().find(|s| s.id == parent_submenu_id) else {
        return 0;
    };
    let token = if reg.active_init_token != 0 {
        reg.active_init_token
    } else {
        parent.plugin_token
    };
    let plugin_name = if !reg.active_init_name.is_empty() {
        reg.active_init_name.clone()
    } else {
        parent.plugin_name.clone()
    };
    let id = reg.next_submenu_id;
    reg.next_submenu_id = reg.next_submenu_id.wrapping_add(1).max(1);
    reg.submenus.push(RegisteredSubmenu {
        id,
        parent_id: parent_submenu_id,
        plugin_token: token,
        plugin_name,
        title,
        description,
    });
    id
}

extern "C" fn host_spawn_vehicle(hash64: u64, warp_inside: bool) -> bool {
    if hash64 == 0 {
        return false;
    }
    LAST_SPAWNED_VEH_HASH64.store(hash64, Ordering::Relaxed);
    hook::enqueue(MainThreadCmd::SpawnVehicleHash64 {
        hash64,
        keep_prev: true,
        warp_inside,
    })
}

extern "C" fn host_spawn_ped(hash64: u64, role: u8) -> bool {
    if hash64 == 0 {
        return false;
    }
    hook::enqueue(MainThreadCmd::SpawnPedEx {
        hash64,
        role: role.min(2),
        weapon_hash32: 0,
        invincible: role == 1,
        add_to_spooner: false,
    })
}

extern "C" fn host_give_item(item_hash32: u32, quantity: u32) -> bool {
    if item_hash32 == 0 {
        return false;
    }
    hook::enqueue(MainThreadCmd::GiveInventoryItem {
        item_hash32,
        quantity: quantity.clamp(1, 99),
    })
}

extern "C" fn host_equip_wardrobe_item(item_hash32: u32, var_hash32: u32) -> bool {
    if item_hash32 == 0 {
        return false;
    }
    hook::enqueue(MainThreadCmd::EquipMetaPedItem {
        item_hash: item_hash32,
        var_hash: var_hash32,
        nearest_npc: false,
    })
}

extern "C" fn host_set_weather(weather_id: i32, lock: bool) -> bool {
    let clamped = weather_id.clamp(-1, 64);
    hook::enqueue(MainThreadCmd::ForceWeather {
        prev: clamped,
        next: clamped,
        interp: 1.0,
        lock,
    })
}

extern "C" fn host_set_time(hour: i32, minute: i32, second: i32) -> bool {
    hook::enqueue(MainThreadCmd::SetClockTime {
        hour: hour.clamp(0, 23),
        minute: minute.clamp(0, 59),
        second: second.clamp(0, 59),
    })
}

extern "C" fn host_set_time_scale(scale: f32) -> bool {
    if !scale.is_finite() {
        return false;
    }
    let clamped = scale.clamp(0.10, 2.00);
    PLUGIN_TIME_SCALE_BITS.store(clamped.to_bits(), Ordering::Relaxed);
    hook::enqueue(MainThreadCmd::SetTimeScale(clamped))
}

fn push_plugin_draw_cmd(cmd: PluginDrawCmd) {
    if IN_PLUGIN_TICK.load(Ordering::Acquire) {
        if let Ok(mut stage) = PLUGIN_DRAW_STAGE.try_lock()
            && stage.len() < 256
        {
            stage.push(cmd);
        }
    } else if let Ok(mut front) = PLUGIN_DRAW_FRONT.try_lock()
        && front.len() < 256
    {
        front.push(cmd);
        HAS_PLUGIN_DRAW_CMDS.store(true, Ordering::Release);
    }
}

extern "C" fn host_draw_overlay_rect(x: i32, y: i32, w: i32, h: i32, rgba: u32) {
    if w <= 0 || h <= 0 {
        return;
    }
    push_plugin_draw_cmd(PluginDrawCmd::Rect { x, y, w, h, rgba });
}

extern "C" fn host_draw_overlay_text(x: i32, y: i32, text: *const c_char, rgba: u32) {
    let Some(s) = read_cstr_opt(text) else {
        return;
    };
    push_plugin_draw_cmd(PluginDrawCmd::Text {
        x,
        y,
        text: s,
        rgba,
    });
}

extern "C" fn host_launch_script_by_hash(script_hash32: u32) -> bool {
    if script_hash32 == 0 {
        return false;
    }
    hook::enqueue(MainThreadCmd::LaunchScriptByHash(script_hash32))
}

extern "C" fn host_set_rainbomizer_traffic(enabled: bool) -> bool {
    hook::enqueue(MainThreadCmd::SetRainbomizerTraffic {
        enabled,
        include_all: false,
    })
}

extern "C" fn host_set_rainbomizer_peds(enabled: bool) -> bool {
    hook::enqueue(MainThreadCmd::SetRainbomizerPeds {
        enabled,
        include_animals: false,
    })
}

extern "C" fn host_randomize_player_outfit() -> bool {
    hook::enqueue(MainThreadCmd::RandomizePlayerWardrobe)
}

#[cfg(not(feature = "coop-standalone"))]
fn set_plugin_loop_bit(bit: u64, enabled: bool) -> bool {
    if enabled {
        PLUGIN_LOOP_MASK.fetch_or(bit, Ordering::AcqRel);
    } else {
        PLUGIN_LOOP_MASK.fetch_and(!bit, Ordering::AcqRel);
    }
    hook::set_loop_bit(bit, enabled);
    true
}

#[cfg(not(feature = "coop-standalone"))]
fn set_plugin_loop_ex_bit(bit: u64, enabled: bool) -> bool {
    if enabled {
        PLUGIN_LOOP_MASK_EX.fetch_or(bit, Ordering::AcqRel);
        hook::set_loop_mask_ex(hook::active_loop_mask_ex() | bit);
    } else {
        PLUGIN_LOOP_MASK_EX.fetch_and(!bit, Ordering::AcqRel);
        hook::set_loop_mask_ex(hook::active_loop_mask_ex() & !bit);
    }
    true
}

#[cfg(not(feature = "coop-standalone"))]
fn set_plugin_loop_ex2_bit(bit: u64, enabled: bool) -> bool {
    if enabled {
        PLUGIN_LOOP_MASK_EX2.fetch_or(bit, Ordering::AcqRel);
        hook::set_loop_mask_ex2(hook::active_loop_mask_ex2() | bit);
    } else {
        PLUGIN_LOOP_MASK_EX2.fetch_and(!bit, Ordering::AcqRel);
        hook::set_loop_mask_ex2(hook::active_loop_mask_ex2() & !bit);
    }
    true
}

#[cfg(not(feature = "coop-standalone"))]
fn normalize_sdk_key(raw: &str) -> String {
    raw.trim()
        .chars()
        .map(|c| if c == '-' { '_' } else { c.to_ascii_lowercase() })
        .collect()
}

extern "C" fn host_set_trainer_feature(feature_key: *const c_char, enabled: bool) -> bool {
    #[cfg(feature = "coop-standalone")]
    {
        let _ = (feature_key, enabled);
        return false;
    }
    #[cfg(not(feature = "coop-standalone"))]
    {
        let Some(raw) = read_cstr_opt(feature_key) else {
            return false;
        };
        let key = normalize_sdk_key(&raw);
        match key.as_str() {
            // Core Trainer Player, Vehicle, Weapons, Camera & World toggles (SDK v5)
            "god_mode" => {
                let _ = hook::enqueue(MainThreadCmd::SetPlayerGodMode(enabled));
                set_plugin_loop_bit(hook::LOOP_PLAYER_GOD, enabled)
            }
            "never_wanted" => set_plugin_loop_bit(hook::LOOP_NEVER_WANTED, enabled),
            "noclip" | "freecam" => set_plugin_loop_bit(hook::LOOP_FREECAM_NOCLIP, enabled),
            "super_run" => set_plugin_loop_bit(hook::LOOP_SUPER_RUN, enabled),
            "super_swim" => set_plugin_loop_bit(hook::LOOP_SUPER_SWIM, enabled),
            "no_ragdoll" => {
                let _ = hook::enqueue(MainThreadCmd::SetPedNoRagdoll(enabled));
                set_plugin_loop_bit(hook::LOOP_NO_RAGDOLL, enabled)
            }
            "invisible" => {
                let _ = hook::enqueue(MainThreadCmd::SetPlayerInvisible(enabled));
                set_plugin_loop_bit(hook::LOOP_INVISIBLE, enabled)
            }
            "seatbelt" => {
                let _ = hook::enqueue(MainThreadCmd::SetSeatbelt(enabled));
                set_plugin_loop_bit(hook::LOOP_SEATBELT, enabled)
            }
            "ignored_by_all" => {
                let _ = hook::enqueue(MainThreadCmd::SetIgnoredByAll(enabled));
                set_plugin_loop_bit(hook::LOOP_IGNORED_BY_ALL, enabled)
            }
            "auto_clean" => set_plugin_loop_bit(hook::LOOP_AUTO_CLEAN, enabled),
            "inf_stamina" => set_plugin_loop_bit(hook::LOOP_INF_STAMINA, enabled),
            "inf_cores" => set_plugin_loop_bit(hook::LOOP_INF_CORES_SPECIAL, enabled),
            "never_drown" => set_plugin_loop_bit(hook::LOOP_NEVER_DROWN, enabled),
            "no_witnesses" => set_plugin_loop_bit(hook::LOOP_NO_WITNESSES, enabled),
            "bulletproof_in_veh" => set_plugin_loop_bit(hook::LOOP_BULLETPROOF_IN_VEH, enabled),
            "veh_god" => {
                let _ = hook::enqueue(MainThreadCmd::SetVehicleGodMode(enabled));
                set_plugin_loop_bit(hook::LOOP_VEH_GOD, enabled)
            }
            "veh_auto_repair" => set_plugin_loop_bit(hook::LOOP_VEH_AUTO_REPAIR, enabled),
            "veh_inf_fuel" => {
                set_plugin_loop_bit(hook::LOOP_VEH_INF_FUEL, enabled);
                set_plugin_loop_ex_bit(hook::LOOP_EX_INFINITE_FUEL, enabled)
            }
            "veh_auto_flip" => set_plugin_loop_bit(hook::LOOP_VEH_AUTO_FLIP, enabled),
            "veh_invisible" => {
                let _ = hook::enqueue(MainThreadCmd::SetVehicleInvisible(enabled));
                set_plugin_loop_bit(hook::LOOP_VEH_INVISIBLE, enabled)
            }
            "veh_super_brake" => set_plugin_loop_bit(hook::LOOP_VEH_SUPER_BRAKE, enabled),
            "veh_sticky_tires" => set_plugin_loop_bit(hook::LOOP_VEH_STICKY_TIRES, enabled),
            "veh_super_downforce" => {
                set_plugin_loop_bit(hook::LOOP_VEH_SUPER_DOWNFORCE, enabled)
            }
            "veh_siren" => {
                let _ = hook::enqueue(MainThreadCmd::SetVehicleSiren(enabled));
                set_plugin_loop_ex2_bit(hook::LOOP_EX2_VEH_SIREN, enabled)
            }
            "infinite_nitro" => set_plugin_loop_ex2_bit(hook::LOOP_EX2_INFINITE_NITRO, enabled),
            "manual_transmission" => {
                set_plugin_loop_ex2_bit(hook::LOOP_EX2_MANUAL_TRANSMISSION, enabled)
            }
            "inf_ammo" => {
                let _ = hook::enqueue(MainThreadCmd::SetWeaponInfAmmo(enabled));
                set_plugin_loop_bit(hook::LOOP_INF_AMMO, enabled)
            }
            "no_reload" => {
                let _ = hook::enqueue(MainThreadCmd::SetWeaponNoReload(enabled));
                set_plugin_loop_bit(hook::LOOP_NO_RELOAD, enabled)
            }
            "one_hit_kill" => {
                let _ = hook::enqueue(MainThreadCmd::SetOneHitKill(enabled));
                set_plugin_loop_bit(hook::LOOP_ONE_HIT_KILL, enabled)
            }
            "explosive_ammo" => set_plugin_loop_bit(hook::LOOP_EXPLOSIVE_AMMO, enabled),
            "aimbot" => set_plugin_loop_bit(hook::LOOP_AIMBOT, enabled),
            "no_recoil" => set_plugin_loop_ex_bit(hook::LOOP_EX_NO_RECOIL_PERFECT_ACC, enabled),
            "weapons_anywhere" => {
                set_plugin_loop_ex_bit(hook::LOOP_EX_WEAPONS_ANYWHERE, enabled)
            }
            "hurt_protected_npcs" => {
                set_plugin_loop_ex_bit(hook::LOOP_EX_HURT_PROTECTED_NPCS, enabled)
            }
            "no_hit_reactions" => {
                let _ = hook::enqueue(MainThreadCmd::SetNoHitReactions(enabled));
                set_plugin_loop_ex_bit(hook::LOOP_EX_NO_HIT_REACTIONS, enabled)
            }
            "disable_vignette" => {
                set_plugin_loop_ex2_bit(hook::LOOP_EX2_DISABLE_VIGNETTE, enabled)
            }
            "disable_dof" => set_plugin_loop_ex2_bit(hook::LOOP_EX2_DISABLE_DOF, enabled),
            "big_minimap" => set_plugin_loop_ex2_bit(hook::LOOP_EX2_BIG_MINIMAP, enabled),
            "first_person_in_vehicle" => {
                set_plugin_loop_ex2_bit(hook::LOOP_EX2_FIRST_PERSON_IN_VEHICLE, enabled)
            }
            "freeze_world" => set_plugin_loop_ex_bit(hook::LOOP_EX_FREEZE_WORLD, enabled),
            "disable_npcs" => set_plugin_loop_ex_bit(hook::LOOP_EX_DISABLE_NPCS, enabled),
            "disable_traffic" => set_plugin_loop_ex_bit(hook::LOOP_EX_DISABLE_TRAFFIC, enabled),
            "auto_tp_waypoint" => {
                set_plugin_loop_ex_bit(hook::LOOP_EX_AUTO_TP_WAYPOINT, enabled)
            }
            // Superpowers & Player Fun (SDK v4)
            "super_jump" => set_plugin_loop_bit(hook::LOOP_SUPER_JUMP, enabled),
            "fire_breath" | "breathe_fire" => {
                set_plugin_loop_ex_bit(hook::LOOP_EX_BREATHE_FIRE, enabled)
            }
            "ghost_rider" => set_plugin_loop_ex_bit(hook::LOOP_EX_GHOST_RIDER, enabled),
            "forcefield" => set_plugin_loop_ex_bit(hook::LOOP_EX_FORCEFIELD, enabled),
            "super_punch" => set_plugin_loop_ex_bit(hook::LOOP_EX_SUPER_PUNCH, enabled),
            "explosive_melee" => set_plugin_loop_bit(hook::LOOP_EXPLOSIVE_MELEE, enabled),
            "telekinesis" => set_plugin_loop_ex_bit(hook::LOOP_EX_TELEKINESIS, enabled),
            "hulk_slam" => set_plugin_loop_ex_bit(hook::LOOP_EX_HULK_SLAM, enabled),
            "grapple_pull" => set_plugin_loop_ex_bit(hook::LOOP_EX_GRAPPLE_PULL, enabled),
            "animal_ride" => {
                let ok = set_plugin_loop_ex_bit(hook::LOOP_EX_ANIMAL_RIDE, enabled);
                if enabled {
                    let _ = hook::enqueue(MainThreadCmd::ToggleRideNearestPed);
                } else {
                    let _ = hook::enqueue(MainThreadCmd::ClearRidePed);
                }
                ok
            }
            "hand_flame" => set_plugin_loop_ex_bit(hook::LOOP_EX_PTFX_HAND_FLAME, enabled),
            "drunk_mode" => set_plugin_loop_bit(hook::LOOP_DRUNK_MODE, enabled),
            "bird_flight_boost" => {
                set_plugin_loop_ex_bit(hook::LOOP_EX_BIRD_FLIGHT_BOOST, enabled)
            }
            // Chaos Weapons
            "gravity_gun" => set_plugin_loop_ex_bit(hook::LOOP_EX_GRAVITY_GUN, enabled),
            "veh_launch_gun" | "car_launch_gun" => {
                set_plugin_loop_ex_bit(hook::LOOP_EX_CAR_LAUNCH_GUN, enabled)
            }
            "portal_gun" | "portal_teleport" => {
                set_plugin_loop_ex_bit(hook::LOOP_EX_PORTAL_TELEPORT, enabled)
            }
            "rope_tether" => set_plugin_loop_ex_bit(hook::LOOP_EX_ROPE_TETHER, enabled),
            "triggerbot" => set_plugin_loop_ex_bit(hook::LOOP_EX_TRIGGERBOT, enabled),
            "tranq_rounds" => set_plugin_loop_ex_bit(hook::LOOP_EX_TRANQ_ROUNDS, enabled),
            "fire_ammo" => set_plugin_loop_bit(hook::LOOP_FIRE_AMMO, enabled),
            "random_weapon_on_shot" => {
                set_plugin_loop_ex_bit(hook::LOOP_EX_RANDOM_WEP_ON_SHOT, enabled)
            }
            "fun_gun" => set_plugin_loop_bit(hook::LOOP_FUN_GUN, enabled),
            // Vehicle Chaos
            "horn_boost" => set_plugin_loop_bit(hook::LOOP_VEH_HORN_BOOST, enabled),
            "car_fly" | "veh_fly" => set_plugin_loop_bit(hook::LOOP_VEH_FLY, enabled),
            "car_jump" | "veh_car_jump" => set_plugin_loop_bit(hook::LOOP_VEH_CAR_JUMP, enabled),
            "drive_on_water" => set_plugin_loop_bit(hook::LOOP_VEH_DRIVE_ON_WATER, enabled),
            "ramp_plow" => set_plugin_loop_bit(hook::LOOP_VEH_RAMP_PLOW, enabled),
            "veh_weapons" => set_plugin_loop_bit(hook::LOOP_VEH_WEAPONS, enabled),
            "veh_rainbow" => set_plugin_loop_bit(hook::LOOP_VEH_RAINBOW, enabled),
            "veh_rainbow_neon" => set_plugin_loop_bit(hook::LOOP_VEH_RAINBOW_NEON, enabled),
            "wheel_fire" => set_plugin_loop_ex_bit(hook::LOOP_EX_PTFX_WHEEL_FIRE, enabled),
            "tow_magnet" => set_plugin_loop_ex_bit(hook::LOOP_EX_VEH_TOW_MAGNET, enabled),
            "veh_slipstream" => set_plugin_loop_ex_bit(hook::LOOP_EX_VEH_SLIPSTREAM, enabled),
            // World Chaos & Rainbomizer
            "world_chaos" | "mayhem_traffic" => {
                set_plugin_loop_ex_bit(hook::LOOP_EX_MAYHEM_TRAFFIC, enabled)
            }
            "riot_mode" | "ped_riot" => set_plugin_loop_bit(hook::LOOP_PED_RIOT, enabled),
            "meteor_shower" => set_plugin_loop_bit(hook::LOOP_METEOR_SHOWER, enabled),
            "black_hole" => set_plugin_loop_bit(hook::LOOP_BLACK_HOLE, enabled),
            "jump_around" => set_plugin_loop_bit(hook::LOOP_JUMP_AROUND, enabled),
            "anti_grav_traffic" => set_plugin_loop_bit(hook::LOOP_ANTI_GRAV_TRAFFIC, enabled),
            "rainbow_traffic" => set_plugin_loop_bit(hook::LOOP_RAINBOW_TRAFFIC, enabled),
            "zombie_mode" => set_plugin_loop_ex_bit(hook::LOOP_EX_ZOMBIE_MODE, enabled),
            "timed_randomizer" => set_plugin_loop_ex_bit(hook::LOOP_EX_TIMED_RANDOMIZER, enabled),
            "chaos_street_vehs" => set_plugin_loop_ex_bit(hook::LOOP_EX_CHAOS_STREET_VEHS, enabled),
            "chaos_npc_weapons" => set_plugin_loop_ex_bit(hook::LOOP_EX_CHAOS_NPC_WEAPONS, enabled),
            "chaos_police_vehs" => set_plugin_loop_ex_bit(hook::LOOP_EX_CHAOS_POLICE_VEHS, enabled),
            "strip_world_npcs" => set_plugin_loop_ex_bit(hook::LOOP_EX_STRIP_WORLD_NPCS, enabled),
            "low_gravity" | "moon_gravity" => {
                let g: f32 = if enabled { 0.18 } else { 1.0 };
                PLUGIN_GRAVITY_OVERRIDE.store(enabled, Ordering::Release);
                PLUGIN_WORLD_GRAVITY_BITS.store(g.to_bits(), Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetWorldGravity(g));
                true
            }
            "rainbo_traffic_all" => {
                PLUGIN_RAINBO_TRAFFIC_ALL.store(enabled, Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerTraffic {
                    enabled,
                    include_all: true,
                });
                true
            }
            "rainbo_peds_animals" => {
                PLUGIN_RAINBO_PEDS_ANIMALS.store(enabled, Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerPeds {
                    enabled,
                    include_animals: true,
                });
                true
            }
            "rainbo_traffic_colors" => {
                PLUGIN_RAINBO_TRAFFIC_COLORS.store(enabled, Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerTrafficColors(enabled));
                true
            }
            "rainbo_npc_outfits" => {
                PLUGIN_RAINBO_NPC_OUTFITS.store(enabled, Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerNpcOutfits(enabled));
                true
            }
            "rainbo_sky" => {
                PLUGIN_RAINBO_SKY.store(enabled, Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerSky(enabled));
                true
            }
            "rainbo_in_place" => {
                PLUGIN_RAINBO_IN_PLACE.store(enabled, Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerInPlace(enabled));
                true
            }
            _ => false,
        }
    }
}

extern "C" fn host_get_trainer_feature(feature_key: *const c_char, out_value: *mut f32) -> i32 {
    let out_addr = out_value as usize;
    if out_addr < 0x10000 || !trainer::is_writable_range(out_addr, size_of::<f32>()) {
        return STATUS_INVALID_ARG;
    }
    let Some(raw) = read_cstr_opt(feature_key) else {
        return STATUS_INVALID_ARG;
    };
    #[cfg(feature = "coop-standalone")]
    {
        let _ = raw;
        return STATUS_DISABLED_IN_ONLINE_MODE;
    }
    #[cfg(not(feature = "coop-standalone"))]
    {
        let key = normalize_sdk_key(&raw);
        let m = hook::active_loop_mask();
        let ex = hook::active_loop_mask_ex();
        let ex2 = hook::active_loop_mask_ex2();
        let b2f = |on: bool| if on { 1.0f32 } else { 0.0f32 };
        let val = match key.as_str() {
            // Core Trainer toggles
            "god_mode" => b2f((m & hook::LOOP_PLAYER_GOD) != 0),
            "never_wanted" => b2f((m & hook::LOOP_NEVER_WANTED) != 0),
            "noclip" | "freecam" => b2f((m & hook::LOOP_FREECAM_NOCLIP) != 0),
            "super_run" => b2f((m & hook::LOOP_SUPER_RUN) != 0),
            "super_swim" => b2f((m & hook::LOOP_SUPER_SWIM) != 0),
            "no_ragdoll" => b2f((m & hook::LOOP_NO_RAGDOLL) != 0),
            "invisible" => b2f((m & hook::LOOP_INVISIBLE) != 0),
            "seatbelt" => b2f((m & hook::LOOP_SEATBELT) != 0),
            "ignored_by_all" => b2f((m & hook::LOOP_IGNORED_BY_ALL) != 0),
            "auto_clean" => b2f((m & hook::LOOP_AUTO_CLEAN) != 0),
            "inf_stamina" => b2f((m & hook::LOOP_INF_STAMINA) != 0),
            "inf_cores" => b2f((m & hook::LOOP_INF_CORES_SPECIAL) != 0),
            "never_drown" => b2f((m & hook::LOOP_NEVER_DROWN) != 0),
            "no_witnesses" => b2f((m & hook::LOOP_NO_WITNESSES) != 0),
            "bulletproof_in_veh" => b2f((m & hook::LOOP_BULLETPROOF_IN_VEH) != 0),
            "veh_god" => b2f((m & hook::LOOP_VEH_GOD) != 0),
            "veh_auto_repair" => b2f((m & hook::LOOP_VEH_AUTO_REPAIR) != 0),
            "veh_inf_fuel" => {
                b2f((m & hook::LOOP_VEH_INF_FUEL) != 0 || (ex & hook::LOOP_EX_INFINITE_FUEL) != 0)
            }
            "veh_auto_flip" => b2f((m & hook::LOOP_VEH_AUTO_FLIP) != 0),
            "veh_invisible" => b2f((m & hook::LOOP_VEH_INVISIBLE) != 0),
            "veh_super_brake" => b2f((m & hook::LOOP_VEH_SUPER_BRAKE) != 0),
            "veh_sticky_tires" => b2f((m & hook::LOOP_VEH_STICKY_TIRES) != 0),
            "veh_super_downforce" => b2f((m & hook::LOOP_VEH_SUPER_DOWNFORCE) != 0),
            "veh_siren" => b2f((ex2 & hook::LOOP_EX2_VEH_SIREN) != 0),
            "infinite_nitro" => b2f((ex2 & hook::LOOP_EX2_INFINITE_NITRO) != 0),
            "manual_transmission" => b2f((ex2 & hook::LOOP_EX2_MANUAL_TRANSMISSION) != 0),
            "inf_ammo" => b2f((m & hook::LOOP_INF_AMMO) != 0),
            "no_reload" => b2f((m & hook::LOOP_NO_RELOAD) != 0),
            "one_hit_kill" => b2f((m & hook::LOOP_ONE_HIT_KILL) != 0),
            "explosive_ammo" => b2f((m & hook::LOOP_EXPLOSIVE_AMMO) != 0),
            "aimbot" => b2f((m & hook::LOOP_AIMBOT) != 0),
            "no_recoil" => b2f((ex & hook::LOOP_EX_NO_RECOIL_PERFECT_ACC) != 0),
            "weapons_anywhere" => b2f((ex & hook::LOOP_EX_WEAPONS_ANYWHERE) != 0),
            "hurt_protected_npcs" => b2f((ex & hook::LOOP_EX_HURT_PROTECTED_NPCS) != 0),
            "no_hit_reactions" => b2f((ex & hook::LOOP_EX_NO_HIT_REACTIONS) != 0),
            "disable_vignette" => b2f((ex2 & hook::LOOP_EX2_DISABLE_VIGNETTE) != 0),
            "disable_dof" => b2f((ex2 & hook::LOOP_EX2_DISABLE_DOF) != 0),
            "big_minimap" => b2f((ex2 & hook::LOOP_EX2_BIG_MINIMAP) != 0),
            "first_person_in_vehicle" => b2f((ex2 & hook::LOOP_EX2_FIRST_PERSON_IN_VEHICLE) != 0),
            "freeze_world" => b2f((ex & hook::LOOP_EX_FREEZE_WORLD) != 0),
            "disable_npcs" => b2f((ex & hook::LOOP_EX_DISABLE_NPCS) != 0),
            "disable_traffic" => b2f((ex & hook::LOOP_EX_DISABLE_TRAFFIC) != 0),
            "auto_tp_waypoint" => b2f((ex & hook::LOOP_EX_AUTO_TP_WAYPOINT) != 0),
            // Chaos / Fun Pack toggles
            "super_jump" => b2f((m & hook::LOOP_SUPER_JUMP) != 0),
            "fire_breath" | "breathe_fire" => b2f((ex & hook::LOOP_EX_BREATHE_FIRE) != 0),
            "ghost_rider" => b2f((ex & hook::LOOP_EX_GHOST_RIDER) != 0),
            "forcefield" => b2f((ex & hook::LOOP_EX_FORCEFIELD) != 0),
            "super_punch" => b2f((ex & hook::LOOP_EX_SUPER_PUNCH) != 0),
            "explosive_melee" => b2f((m & hook::LOOP_EXPLOSIVE_MELEE) != 0),
            "telekinesis" => b2f((ex & hook::LOOP_EX_TELEKINESIS) != 0),
            "hulk_slam" => b2f((ex & hook::LOOP_EX_HULK_SLAM) != 0),
            "grapple_pull" => b2f((ex & hook::LOOP_EX_GRAPPLE_PULL) != 0),
            "animal_ride" => b2f((ex & hook::LOOP_EX_ANIMAL_RIDE) != 0),
            "hand_flame" => b2f((ex & hook::LOOP_EX_PTFX_HAND_FLAME) != 0),
            "drunk_mode" => b2f((m & hook::LOOP_DRUNK_MODE) != 0),
            "bird_flight_boost" => b2f((ex & hook::LOOP_EX_BIRD_FLIGHT_BOOST) != 0),
            "gravity_gun" => b2f((ex & hook::LOOP_EX_GRAVITY_GUN) != 0),
            "veh_launch_gun" | "car_launch_gun" => b2f((ex & hook::LOOP_EX_CAR_LAUNCH_GUN) != 0),
            "portal_gun" | "portal_teleport" => b2f((ex & hook::LOOP_EX_PORTAL_TELEPORT) != 0),
            "rope_tether" => b2f((ex & hook::LOOP_EX_ROPE_TETHER) != 0),
            "triggerbot" => b2f((ex & hook::LOOP_EX_TRIGGERBOT) != 0),
            "tranq_rounds" => b2f((ex & hook::LOOP_EX_TRANQ_ROUNDS) != 0),
            "fire_ammo" => b2f((m & hook::LOOP_FIRE_AMMO) != 0),
            "random_weapon_on_shot" => b2f((ex & hook::LOOP_EX_RANDOM_WEP_ON_SHOT) != 0),
            "fun_gun" => b2f((m & hook::LOOP_FUN_GUN) != 0),
            "horn_boost" => b2f((m & hook::LOOP_VEH_HORN_BOOST) != 0),
            "car_fly" | "veh_fly" => b2f((m & hook::LOOP_VEH_FLY) != 0),
            "car_jump" | "veh_car_jump" => b2f((m & hook::LOOP_VEH_CAR_JUMP) != 0),
            "drive_on_water" => b2f((m & hook::LOOP_VEH_DRIVE_ON_WATER) != 0),
            "ramp_plow" => b2f((m & hook::LOOP_VEH_RAMP_PLOW) != 0),
            "veh_weapons" => b2f((m & hook::LOOP_VEH_WEAPONS) != 0),
            "veh_rainbow" => b2f((m & hook::LOOP_VEH_RAINBOW) != 0),
            "veh_rainbow_neon" => b2f((m & hook::LOOP_VEH_RAINBOW_NEON) != 0),
            "wheel_fire" => b2f((ex & hook::LOOP_EX_PTFX_WHEEL_FIRE) != 0),
            "tow_magnet" => b2f((ex & hook::LOOP_EX_VEH_TOW_MAGNET) != 0),
            "veh_slipstream" => b2f((ex & hook::LOOP_EX_VEH_SLIPSTREAM) != 0),
            "world_chaos" | "mayhem_traffic" => b2f((ex & hook::LOOP_EX_MAYHEM_TRAFFIC) != 0),
            "riot_mode" | "ped_riot" => b2f((m & hook::LOOP_PED_RIOT) != 0),
            "meteor_shower" => b2f((m & hook::LOOP_METEOR_SHOWER) != 0),
            "black_hole" => b2f((m & hook::LOOP_BLACK_HOLE) != 0),
            "jump_around" => b2f((m & hook::LOOP_JUMP_AROUND) != 0),
            "anti_grav_traffic" => b2f((m & hook::LOOP_ANTI_GRAV_TRAFFIC) != 0),
            "rainbow_traffic" => b2f((m & hook::LOOP_RAINBOW_TRAFFIC) != 0),
            "zombie_mode" => b2f((ex & hook::LOOP_EX_ZOMBIE_MODE) != 0),
            "timed_randomizer" => b2f((ex & hook::LOOP_EX_TIMED_RANDOMIZER) != 0),
            "chaos_street_vehs" => b2f((ex & hook::LOOP_EX_CHAOS_STREET_VEHS) != 0),
            "chaos_npc_weapons" => b2f((ex & hook::LOOP_EX_CHAOS_NPC_WEAPONS) != 0),
            "chaos_police_vehs" => b2f((ex & hook::LOOP_EX_CHAOS_POLICE_VEHS) != 0),
            "strip_world_npcs" => b2f((ex & hook::LOOP_EX_STRIP_WORLD_NPCS) != 0),
            "low_gravity" | "moon_gravity" => b2f(PLUGIN_GRAVITY_OVERRIDE.load(Ordering::Relaxed)),
            "rainbo_traffic_all" => b2f(PLUGIN_RAINBO_TRAFFIC_ALL.load(Ordering::Relaxed)),
            "rainbo_peds_animals" => b2f(PLUGIN_RAINBO_PEDS_ANIMALS.load(Ordering::Relaxed)),
            "rainbo_traffic_colors" => b2f(PLUGIN_RAINBO_TRAFFIC_COLORS.load(Ordering::Relaxed)),
            "rainbo_npc_outfits" => b2f(PLUGIN_RAINBO_NPC_OUTFITS.load(Ordering::Relaxed)),
            "rainbo_sky" => b2f(PLUGIN_RAINBO_SKY.load(Ordering::Relaxed)),
            "rainbo_in_place" => b2f(PLUGIN_RAINBO_IN_PLACE.load(Ordering::Relaxed)),
            // Live numeric & read-only state queries
            "lod_scale" => hook::active_lod_scale(),
            "npc_health_mult" => hook::npc_health_mult(),
            "radar_zoom_scale" => hook::radar_zoom_scale(),
            "autopilot_status" => hook::autopilot_status() as f32,
            "world_gravity" => f32::from_bits(PLUGIN_WORLD_GRAVITY_BITS.load(Ordering::Relaxed)),
            "time_scale" => f32::from_bits(PLUGIN_TIME_SCALE_BITS.load(Ordering::Relaxed)),
            "fun_gun_mode" => PLUGIN_FUN_GUN_MODE.load(Ordering::Relaxed) as f32,
            "portals_active_count" => hook::portals_active_count() as f32,
            "auto_weather_cycle" => b2f(hook::auto_weather_cycle_enabled()),
            "auto_weather_cycle_interval" => hook::auto_weather_cycle_interval_secs() as f32,
            "freecam_mouse_look" => b2f(hook::freecam_mouse_look_enabled()),
            "god_keep_dirt_blood" => b2f(hook::god_keep_dirt_blood()),
            "player_scale_active" => b2f(hook::player_scale_is_active()),
            _ => return STATUS_UNSUPPORTED,
        };
        // SAFETY: `out_value` was validated writable via `VirtualQuery` above.
        unsafe { *out_value = val };
        STATUS_APPLIED
    }
}

extern "C" fn host_invoke_trainer_action(action_key: *const c_char, arg_f32: f32) -> bool {
    #[cfg(feature = "coop-standalone")]
    {
        let _ = (action_key, arg_f32);
        return false;
    }
    #[cfg(not(feature = "coop-standalone"))]
    {
        if !arg_f32.is_finite() {
            return false;
        }
        let Some(raw) = read_cstr_opt(action_key) else {
            return false;
        };
        let key = normalize_sdk_key(&raw);
        match key.as_str() {
            "ragdoll_launch" | "force_ragdoll" => {
                let _ = hook::enqueue(MainThreadCmd::ForcePlayerRagdoll);
                true
            }
            "skyfall" => {
                let _ = hook::enqueue(MainThreadCmd::ForcePlayerSkyfall);
                true
            }
            "sky_launch_parachute" => {
                let _ = hook::enqueue(MainThreadCmd::SkyLaunchParachute);
                true
            }
            "hulk_ground_slam" => {
                let _ = hook::enqueue(MainThreadCmd::HulkGroundSlam);
                true
            }
            "grapple_pull_now" => {
                let _ = hook::enqueue(MainThreadCmd::GrapplePullNow);
                true
            }
            "orbital_strike" => {
                let _ = hook::enqueue(MainThreadCmd::OrbitalStrikeAtCrosshair);
                true
            }
            "force_push_shockwave" => {
                let strength = if arg_f32 > 0.0 {
                    arg_f32.clamp(5.0, 120.0)
                } else {
                    45.0
                };
                let _ = hook::enqueue(MainThreadCmd::ForcePushShockwave {
                    radius: 25.0,
                    strength,
                });
                true
            }
            "launch_nearby_peds" => {
                let radius = if arg_f32 > 0.0 {
                    arg_f32.clamp(10.0, 100.0)
                } else {
                    35.0
                };
                let _ = hook::enqueue(MainThreadCmd::LaunchNearbyPeds { radius });
                true
            }
            "launch_nearby_vehicles" => {
                let upward = if arg_f32 > 0.0 {
                    arg_f32.clamp(5.0, 80.0)
                } else {
                    28.0
                };
                let _ = hook::enqueue(MainThreadCmd::LaunchNearbyVehicles {
                    radius: 35.0,
                    upward,
                });
                true
            }
            "explode_nearby_vehicles" => {
                let radius = if arg_f32 > 0.0 {
                    arg_f32.clamp(10.0, 100.0)
                } else {
                    35.0
                };
                let _ = hook::enqueue(MainThreadCmd::ExplodeNearbyVehicles { radius });
                true
            }
            "veh_stunt" => {
                let kind = (arg_f32.round() as i32).clamp(0, 3) as u8;
                let _ = hook::enqueue(MainThreadCmd::VehicleStunt { kind });
                true
            }
            "veh_hop" => {
                let _ = hook::enqueue(MainThreadCmd::VehicleHopNow);
                true
            }
            "set_world_gravity" => {
                let g = normalize_plugin_gravity_scale(arg_f32).unwrap_or(1.0);
                PLUGIN_GRAVITY_OVERRIDE.store((g - 1.0).abs() > 0.02, Ordering::Release);
                PLUGIN_WORLD_GRAVITY_BITS.store(g.to_bits(), Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetWorldGravity(g));
                true
            }
            "firework_show" => {
                let _ = hook::enqueue(MainThreadCmd::LaunchFireworkShow);
                true
            }
            "spawn_zombie_horde" => {
                let count = if arg_f32 >= 1.0 {
                    (arg_f32.round() as i32).clamp(1, 20) as u8
                } else {
                    8
                };
                let _ = hook::enqueue(MainThreadCmd::SpawnZombieHorde(count));
                true
            }
            "clear_zombie_horde" => {
                let _ = hook::enqueue(MainThreadCmd::ClearZombieHorde);
                true
            }
            "clear_launched_vehicles" => {
                let _ = hook::enqueue(MainThreadCmd::ClearLaunchedVehicles);
                true
            }
            "drop_portal" => {
                let slot = (arg_f32.round() as i32).clamp(0, 1) as u8;
                let _ = hook::enqueue(MainThreadCmd::SpoonerDropPortal(slot));
                true
            }
            "trigger_timed_randomizer" => {
                let _ = hook::enqueue(MainThreadCmd::TriggerTimedRandomizerNow);
                true
            }
            "rainbo_swap_street_now" => {
                let _ = hook::enqueue(MainThreadCmd::RainbomizerSwapStreetNow);
                true
            }
            "rainbo_randomize_player" => {
                let _ = hook::enqueue(MainThreadCmd::RainboRandomizePlayerAndOutfit);
                true
            }
            "randomize_current_vehicle" => {
                let _ = hook::enqueue(MainThreadCmd::RandomizeCurrentVehicle);
                true
            }
            "spawn_random_prop_crosshair" => {
                let _ = hook::enqueue(MainThreadCmd::SpawnRandomPropAtCrosshair);
                true
            }
            "toggle_ride_nearest_ped" => {
                let _ = hook::enqueue(MainThreadCmd::ToggleRideNearestPed);
                true
            }
            "set_fun_gun_mode" => {
                let mode = (arg_f32.round() as i32).clamp(0, 21) as u32;
                PLUGIN_FUN_GUN_MODE.store(mode, Ordering::Relaxed);
                hook::set_fun_gun_mode(mode);
                true
            }
            "disable_all_chaos" => {
                clear_all_plugin_feature_loops();
                reset_all_plugin_ui_toggles();
                PLUGIN_WORLD_GRAVITY_BITS.store(1.0f32.to_bits(), Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerTraffic {
                    enabled: false,
                    include_all: false,
                });
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerPeds {
                    enabled: false,
                    include_animals: false,
                });
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerTrafficColors(false));
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerNpcOutfits(false));
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerSky(false));
                let _ = hook::enqueue(MainThreadCmd::SetVehicleInvisible(false));
                let _ = hook::enqueue(MainThreadCmd::ClearRidePed);
                let _ = hook::enqueue(MainThreadCmd::SetWorldGravity(1.0));
                true
            }
            "restore_original_character" => {
                let _ = hook::enqueue(MainThreadCmd::RestoreOriginalPlayerSkin);
                true
            }
            "repair_vehicle" => {
                let _ = hook::enqueue(MainThreadCmd::VehicleRepairSilent);
                true
            }
            "clean_vehicle" => {
                let _ = hook::enqueue(MainThreadCmd::WashVehicleNative);
                true
            }
            "flip_vehicle" => {
                let _ = hook::enqueue(MainThreadCmd::FlipVehicleUpright);
                true
            }
            "heal" => {
                let _ = hook::enqueue(MainThreadCmd::ReplenishAndRepair);
                true
            }
            "clean_player" => {
                let _ = hook::enqueue(MainThreadCmd::CleanPedDamage);
                true
            }
            "clear_wanted" => {
                let _ = hook::enqueue(MainThreadCmd::WipeAllCrimeHeat);
                true
            }
            "tp_waypoint" => {
                let _ = hook::enqueue(MainThreadCmd::TeleportToWaypointSafe);
                true
            }
            "toggle_siren" => {
                let now_on = hook::toggle_vehicle_siren();
                if now_on {
                    PLUGIN_LOOP_MASK_EX2.fetch_or(hook::LOOP_EX2_VEH_SIREN, Ordering::AcqRel);
                } else {
                    PLUGIN_LOOP_MASK_EX2.fetch_and(!hook::LOOP_EX2_VEH_SIREN, Ordering::AcqRel);
                }
                true
            }
            "refill_ammo" => {
                let _ = hook::enqueue(MainThreadCmd::InstantRefillWeaponAmmo);
                true
            }
            "refill_fuel" => {
                let _ = hook::enqueue(MainThreadCmd::RefillVehicleFuel);
                true
            }
            _ => false,
        }
    }
}

#[cfg(not(feature = "coop-standalone"))]
#[inline]
fn queue_status(enqueued: bool) -> i32 {
    if enqueued {
        STATUS_QUEUED
    } else {
        STATUS_UNAVAILABLE
    }
}

extern "C" fn host_invoke_trainer_action_u64(action_key: *const c_char, arg_u64: u64) -> i32 {
    let Some(raw) = read_cstr_opt(action_key) else {
        return STATUS_INVALID_ARG;
    };
    #[cfg(feature = "coop-standalone")]
    {
        let _ = (raw, arg_u64);
        return STATUS_DISABLED_IN_ONLINE_MODE;
    }
    #[cfg(not(feature = "coop-standalone"))]
    {
        let key = normalize_sdk_key(&raw);
        match key.as_str() {
            // --- SDK v5 lossless 64-bit & quick trainer actions ---
            "change_player_model" => {
                if arg_u64 == 0 {
                    return STATUS_INVALID_ARG;
                }
                queue_status(hook::enqueue(MainThreadCmd::SetPlayerSkinHash64(arg_u64)))
            }
            "restore_original_character" => {
                queue_status(hook::enqueue(MainThreadCmd::RestoreOriginalPlayerSkin))
            }
            "repair_vehicle" => queue_status(hook::enqueue(MainThreadCmd::VehicleRepairSilent)),
            "clean_vehicle" => queue_status(hook::enqueue(MainThreadCmd::WashVehicleNative)),
            "flip_vehicle" => queue_status(hook::enqueue(MainThreadCmd::FlipVehicleUpright)),
            "heal" => queue_status(hook::enqueue(MainThreadCmd::ReplenishAndRepair)),
            "clean_player" => queue_status(hook::enqueue(MainThreadCmd::CleanPedDamage)),
            "clear_wanted" => queue_status(hook::enqueue(MainThreadCmd::WipeAllCrimeHeat)),
            "tp_waypoint" => queue_status(hook::enqueue(MainThreadCmd::TeleportToWaypointSafe)),
            "toggle_siren" => {
                let now_on = hook::toggle_vehicle_siren();
                if now_on {
                    PLUGIN_LOOP_MASK_EX2.fetch_or(hook::LOOP_EX2_VEH_SIREN, Ordering::AcqRel);
                } else {
                    PLUGIN_LOOP_MASK_EX2.fetch_and(!hook::LOOP_EX2_VEH_SIREN, Ordering::AcqRel);
                }
                STATUS_APPLIED
            }
            "spawn_last_vehicle" => {
                let hash64 = if arg_u64 != 0 {
                    LAST_SPAWNED_VEH_HASH64.store(arg_u64, Ordering::Relaxed);
                    arg_u64
                } else {
                    LAST_SPAWNED_VEH_HASH64.load(Ordering::Relaxed)
                };
                if hash64 != 0 {
                    queue_status(hook::enqueue(MainThreadCmd::SpawnVehicleHash64 {
                        hash64,
                        keep_prev: true,
                        warp_inside: true,
                    }))
                } else if hook::is_installed() {
                    queue_status(hook::enqueue(MainThreadCmd::WarpIntoLastSpawnedVehicle))
                } else {
                    STATUS_UNAVAILABLE
                }
            }
            "spawn_vehicle" => {
                if arg_u64 == 0 {
                    return STATUS_INVALID_ARG;
                }
                LAST_SPAWNED_VEH_HASH64.store(arg_u64, Ordering::Relaxed);
                queue_status(hook::enqueue(MainThreadCmd::SpawnVehicleHash64 {
                    hash64: arg_u64,
                    keep_prev: true,
                    warp_inside: true,
                }))
            }
            "spawn_ped" => {
                if arg_u64 == 0 {
                    return STATUS_INVALID_ARG;
                }
                queue_status(hook::enqueue(MainThreadCmd::SpawnPedEx {
                    hash64: arg_u64,
                    role: 0,
                    weapon_hash32: 0,
                    invincible: false,
                    add_to_spooner: false,
                }))
            }
            "set_wanted_level" => {
                if arg_u64 > 6 {
                    return STATUS_INVALID_ARG;
                }
                queue_status(hook::enqueue(MainThreadCmd::SetWantedLevel(arg_u64 as i32)))
            }
            "refill_ammo" => queue_status(hook::enqueue(MainThreadCmd::InstantRefillWeaponAmmo)),
            "refill_fuel" => queue_status(hook::enqueue(MainThreadCmd::RefillVehicleFuel)),
            // --- Full parity with every SDK v4 action ---
            "ragdoll_launch" | "force_ragdoll" => {
                queue_status(hook::enqueue(MainThreadCmd::ForcePlayerRagdoll))
            }
            "skyfall" => queue_status(hook::enqueue(MainThreadCmd::ForcePlayerSkyfall)),
            "sky_launch_parachute" => {
                queue_status(hook::enqueue(MainThreadCmd::SkyLaunchParachute))
            }
            "hulk_ground_slam" => queue_status(hook::enqueue(MainThreadCmd::HulkGroundSlam)),
            "grapple_pull_now" => queue_status(hook::enqueue(MainThreadCmd::GrapplePullNow)),
            "orbital_strike" => {
                queue_status(hook::enqueue(MainThreadCmd::OrbitalStrikeAtCrosshair))
            }
            "force_push_shockwave" => {
                let strength = if arg_u64 > 0 {
                    (arg_u64.min(120) as f32).clamp(5.0, 120.0)
                } else {
                    45.0
                };
                queue_status(hook::enqueue(MainThreadCmd::ForcePushShockwave {
                    radius: 25.0,
                    strength,
                }))
            }
            "launch_nearby_peds" => {
                let radius = if arg_u64 > 0 {
                    (arg_u64.min(100) as f32).clamp(10.0, 100.0)
                } else {
                    35.0
                };
                queue_status(hook::enqueue(MainThreadCmd::LaunchNearbyPeds { radius }))
            }
            "launch_nearby_vehicles" => {
                let upward = if arg_u64 > 0 {
                    (arg_u64.min(80) as f32).clamp(5.0, 80.0)
                } else {
                    28.0
                };
                queue_status(hook::enqueue(MainThreadCmd::LaunchNearbyVehicles {
                    radius: 35.0,
                    upward,
                }))
            }
            "explode_nearby_vehicles" => {
                let radius = if arg_u64 > 0 {
                    (arg_u64.min(100) as f32).clamp(10.0, 100.0)
                } else {
                    35.0
                };
                queue_status(hook::enqueue(MainThreadCmd::ExplodeNearbyVehicles { radius }))
            }
            "veh_stunt" => {
                if arg_u64 > 3 {
                    return STATUS_INVALID_ARG;
                }
                queue_status(hook::enqueue(MainThreadCmd::VehicleStunt {
                    kind: arg_u64 as u8,
                }))
            }
            "veh_hop" => queue_status(hook::enqueue(MainThreadCmd::VehicleHopNow)),
            "set_world_gravity" => {
                let g = if arg_u64 == 0 {
                    1.0f32
                } else if arg_u64 <= u32::MAX as u64 {
                    let f = f32::from_bits(arg_u64 as u32);
                    let Some(norm) = normalize_plugin_gravity_scale(f) else {
                        return STATUS_INVALID_ARG;
                    };
                    norm
                } else {
                    return STATUS_INVALID_ARG;
                };
                PLUGIN_GRAVITY_OVERRIDE.store((g - 1.0).abs() > 0.02, Ordering::Release);
                PLUGIN_WORLD_GRAVITY_BITS.store(g.to_bits(), Ordering::Relaxed);
                queue_status(hook::enqueue(MainThreadCmd::SetWorldGravity(g)))
            }
            "firework_show" => queue_status(hook::enqueue(MainThreadCmd::LaunchFireworkShow)),
            "spawn_zombie_horde" => {
                let count = if arg_u64 >= 1 {
                    arg_u64.min(20) as u8
                } else {
                    8
                };
                queue_status(hook::enqueue(MainThreadCmd::SpawnZombieHorde(count)))
            }
            "clear_zombie_horde" => queue_status(hook::enqueue(MainThreadCmd::ClearZombieHorde)),
            "clear_launched_vehicles" => {
                queue_status(hook::enqueue(MainThreadCmd::ClearLaunchedVehicles))
            }
            "drop_portal" => {
                if arg_u64 > 1 {
                    return STATUS_INVALID_ARG;
                }
                queue_status(hook::enqueue(MainThreadCmd::SpoonerDropPortal(
                    arg_u64 as u8,
                )))
            }
            "trigger_timed_randomizer" => {
                queue_status(hook::enqueue(MainThreadCmd::TriggerTimedRandomizerNow))
            }
            "rainbo_swap_street_now" => {
                queue_status(hook::enqueue(MainThreadCmd::RainbomizerSwapStreetNow))
            }
            "rainbo_randomize_player" => {
                queue_status(hook::enqueue(MainThreadCmd::RainboRandomizePlayerAndOutfit))
            }
            "randomize_current_vehicle" => {
                queue_status(hook::enqueue(MainThreadCmd::RandomizeCurrentVehicle))
            }
            "spawn_random_prop_crosshair" => {
                queue_status(hook::enqueue(MainThreadCmd::SpawnRandomPropAtCrosshair))
            }
            "toggle_ride_nearest_ped" => {
                queue_status(hook::enqueue(MainThreadCmd::ToggleRideNearestPed))
            }
            "set_fun_gun_mode" => {
                if arg_u64 > 21 {
                    return STATUS_INVALID_ARG;
                }
                let mode = arg_u64 as u32;
                PLUGIN_FUN_GUN_MODE.store(mode, Ordering::Relaxed);
                hook::set_fun_gun_mode(mode);
                STATUS_APPLIED
            }
            "disable_all_chaos" => {
                clear_all_plugin_feature_loops();
                reset_all_plugin_ui_toggles();
                PLUGIN_WORLD_GRAVITY_BITS.store(1.0f32.to_bits(), Ordering::Relaxed);
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerTraffic {
                    enabled: false,
                    include_all: false,
                });
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerPeds {
                    enabled: false,
                    include_animals: false,
                });
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerTrafficColors(false));
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerNpcOutfits(false));
                let _ = hook::enqueue(MainThreadCmd::SetRainbomizerSky(false));
                let _ = hook::enqueue(MainThreadCmd::SetVehicleInvisible(false));
                let _ = hook::enqueue(MainThreadCmd::ClearRidePed);
                let _ = hook::enqueue(MainThreadCmd::SetWorldGravity(1.0));
                STATUS_APPLIED
            }
            _ => STATUS_UNSUPPORTED,
        }
    }
}

struct CapabilitySpec {
    id: &'static str,
    kind: &'static str,
    arg_type: &'static str,
    min: &'static str,
    max: &'static str,
}

const fn cap_toggle(id: &'static str) -> CapabilitySpec {
    CapabilitySpec {
        id,
        kind: "toggle",
        arg_type: "bool",
        min: "0",
        max: "1",
    }
}

const fn cap_readonly_bool(id: &'static str) -> CapabilitySpec {
    CapabilitySpec {
        id,
        kind: "readonly_bool",
        arg_type: "bool",
        min: "0",
        max: "1",
    }
}

const fn cap_numeric(id: &'static str, min: &'static str, max: &'static str) -> CapabilitySpec {
    CapabilitySpec {
        id,
        kind: "numeric",
        arg_type: "f32",
        min,
        max,
    }
}

const fn cap_action(
    id: &'static str,
    arg_type: &'static str,
    min: &'static str,
    max: &'static str,
) -> CapabilitySpec {
    CapabilitySpec {
        id,
        kind: "action",
        arg_type,
        min,
        max,
    }
}

const FEATURE_CAPABILITIES: &[CapabilitySpec] = &[
    // Core Trainer toggles
    cap_toggle("god_mode"),
    cap_toggle("never_wanted"),
    cap_toggle("noclip"),
    cap_toggle("super_run"),
    cap_toggle("super_swim"),
    cap_toggle("no_ragdoll"),
    cap_toggle("invisible"),
    cap_toggle("seatbelt"),
    cap_toggle("ignored_by_all"),
    cap_toggle("auto_clean"),
    cap_toggle("inf_stamina"),
    cap_toggle("inf_cores"),
    cap_toggle("never_drown"),
    cap_toggle("no_witnesses"),
    cap_toggle("bulletproof_in_veh"),
    cap_toggle("veh_god"),
    cap_toggle("veh_auto_repair"),
    cap_toggle("veh_inf_fuel"),
    cap_toggle("veh_auto_flip"),
    cap_toggle("veh_invisible"),
    cap_toggle("veh_super_brake"),
    cap_toggle("veh_sticky_tires"),
    cap_toggle("veh_super_downforce"),
    cap_toggle("veh_siren"),
    cap_toggle("infinite_nitro"),
    cap_toggle("manual_transmission"),
    cap_toggle("inf_ammo"),
    cap_toggle("no_reload"),
    cap_toggle("one_hit_kill"),
    cap_toggle("explosive_ammo"),
    cap_toggle("aimbot"),
    cap_toggle("no_recoil"),
    cap_toggle("weapons_anywhere"),
    cap_toggle("hurt_protected_npcs"),
    cap_toggle("no_hit_reactions"),
    cap_toggle("disable_vignette"),
    cap_toggle("disable_dof"),
    cap_toggle("big_minimap"),
    cap_toggle("first_person_in_vehicle"),
    cap_toggle("freeze_world"),
    cap_toggle("disable_npcs"),
    cap_toggle("disable_traffic"),
    cap_toggle("auto_tp_waypoint"),
    // Chaos & Fun Pack toggles (v4 parity)
    cap_toggle("super_jump"),
    cap_toggle("fire_breath"),
    cap_toggle("ghost_rider"),
    cap_toggle("forcefield"),
    cap_toggle("super_punch"),
    cap_toggle("explosive_melee"),
    cap_toggle("telekinesis"),
    cap_toggle("hulk_slam"),
    cap_toggle("grapple_pull"),
    cap_toggle("animal_ride"),
    cap_toggle("hand_flame"),
    cap_toggle("drunk_mode"),
    cap_toggle("bird_flight_boost"),
    cap_toggle("gravity_gun"),
    cap_toggle("veh_launch_gun"),
    cap_toggle("portal_gun"),
    cap_toggle("rope_tether"),
    cap_toggle("triggerbot"),
    cap_toggle("tranq_rounds"),
    cap_toggle("fire_ammo"),
    cap_toggle("random_weapon_on_shot"),
    cap_toggle("fun_gun"),
    cap_toggle("horn_boost"),
    cap_toggle("car_fly"),
    cap_toggle("car_jump"),
    cap_toggle("drive_on_water"),
    cap_toggle("ramp_plow"),
    cap_toggle("veh_weapons"),
    cap_toggle("veh_rainbow"),
    cap_toggle("veh_rainbow_neon"),
    cap_toggle("wheel_fire"),
    cap_toggle("tow_magnet"),
    cap_toggle("veh_slipstream"),
    cap_toggle("world_chaos"),
    cap_toggle("riot_mode"),
    cap_toggle("meteor_shower"),
    cap_toggle("black_hole"),
    cap_toggle("jump_around"),
    cap_toggle("anti_grav_traffic"),
    cap_toggle("rainbow_traffic"),
    cap_toggle("zombie_mode"),
    cap_toggle("timed_randomizer"),
    cap_toggle("chaos_street_vehs"),
    cap_toggle("chaos_npc_weapons"),
    cap_toggle("chaos_police_vehs"),
    cap_toggle("strip_world_npcs"),
    cap_toggle("low_gravity"),
    cap_toggle("rainbo_traffic_all"),
    cap_toggle("rainbo_peds_animals"),
    cap_toggle("rainbo_traffic_colors"),
    cap_toggle("rainbo_npc_outfits"),
    cap_toggle("rainbo_sky"),
    cap_toggle("rainbo_in_place"),
    // Live numeric & read-only state queries
    cap_numeric("lod_scale", "0.5", "4.0"),
    cap_numeric("npc_health_mult", "1.0", "10.0"),
    cap_numeric("radar_zoom_scale", "0.5", "3.0"),
    cap_numeric("autopilot_status", "0", "5"),
    cap_numeric("world_gravity", "-5.0", "30.0"),
    cap_numeric("time_scale", "0.1", "2.0"),
    cap_numeric("fun_gun_mode", "0", "21"),
    cap_numeric("portals_active_count", "0", "2"),
    cap_readonly_bool("auto_weather_cycle"),
    cap_numeric("auto_weather_cycle_interval", "5", "600"),
    cap_readonly_bool("freecam_mouse_look"),
    cap_readonly_bool("god_keep_dirt_blood"),
    cap_readonly_bool("player_scale_active"),
];

const ACTION_CAPABILITIES: &[CapabilitySpec] = &[
    // SDK v5 lossless 64-bit & quick trainer actions
    cap_action("change_player_model", "u64_hash", "1", "18446744073709551615"),
    cap_action("restore_original_character", "none", "0", "0"),
    cap_action("repair_vehicle", "none", "0", "0"),
    cap_action("clean_vehicle", "none", "0", "0"),
    cap_action("flip_vehicle", "none", "0", "0"),
    cap_action("heal", "none", "0", "0"),
    cap_action("clean_player", "none", "0", "0"),
    cap_action("clear_wanted", "none", "0", "0"),
    cap_action("tp_waypoint", "none", "0", "0"),
    cap_action("toggle_siren", "none", "0", "0"),
    cap_action("spawn_last_vehicle", "u64_hash", "0", "18446744073709551615"),
    cap_action("spawn_vehicle", "u64_hash", "1", "18446744073709551615"),
    cap_action("spawn_ped", "u64_hash", "1", "18446744073709551615"),
    cap_action("set_wanted_level", "u64", "0", "6"),
    cap_action("refill_ammo", "none", "0", "0"),
    cap_action("refill_fuel", "none", "0", "0"),
    // SDK v4 Chaos & World actions
    cap_action("ragdoll_launch", "none", "0", "0"),
    cap_action("skyfall", "none", "0", "0"),
    cap_action("sky_launch_parachute", "none", "0", "0"),
    cap_action("hulk_ground_slam", "none", "0", "0"),
    cap_action("grapple_pull_now", "none", "0", "0"),
    cap_action("orbital_strike", "none", "0", "0"),
    cap_action("force_push_shockwave", "u64", "5", "120"),
    cap_action("launch_nearby_peds", "u64", "10", "100"),
    cap_action("launch_nearby_vehicles", "u64", "5", "80"),
    cap_action("explode_nearby_vehicles", "u64", "10", "100"),
    cap_action("veh_stunt", "u64", "0", "3"),
    cap_action("veh_hop", "none", "0", "0"),
    cap_action("set_world_gravity", "f32_bits", "0.02", "3.0"),
    cap_action("firework_show", "none", "0", "0"),
    cap_action("spawn_zombie_horde", "u64", "1", "20"),
    cap_action("clear_zombie_horde", "none", "0", "0"),
    cap_action("clear_launched_vehicles", "none", "0", "0"),
    cap_action("drop_portal", "u64", "0", "1"),
    cap_action("trigger_timed_randomizer", "none", "0", "0"),
    cap_action("rainbo_swap_street_now", "none", "0", "0"),
    cap_action("rainbo_randomize_player", "none", "0", "0"),
    cap_action("randomize_current_vehicle", "none", "0", "0"),
    cap_action("spawn_random_prop_crosshair", "none", "0", "0"),
    cap_action("toggle_ride_nearest_ped", "none", "0", "0"),
    cap_action("set_fun_gun_mode", "u64", "0", "21"),
    cap_action("disable_all_chaos", "none", "0", "0"),
];

/// Builds the machine-readable SDK v5 capability discovery JSON catalog.
pub fn build_trainer_capabilities_json() -> String {
    use std::fmt::Write as _;
    let mode = if cfg!(feature = "coop-standalone") {
        "online"
    } else if cfg!(feature = "coop") {
        "both"
    } else {
        "trainer"
    };
    let available = !cfg!(feature = "coop-standalone");
    let hook_live = hook::is_installed();

    let mut out = String::with_capacity(12 * 1024);
    let _ = write!(
        out,
        "{{\"api_version\":{},\"mode\":\"{}\",\"hook_installed\":{},\"status_codes\":{{\"applied\":{},\"queued\":{},\"unsupported\":{},\"unavailable\":{},\"disabled_in_online_mode\":{},\"invalid_arg\":{}}},\"features\":[",
        KARMA_PLUGIN_API_VERSION,
        mode,
        hook_live,
        STATUS_APPLIED,
        STATUS_QUEUED,
        STATUS_UNSUPPORTED,
        STATUS_UNAVAILABLE,
        STATUS_DISABLED_IN_ONLINE_MODE,
        STATUS_INVALID_ARG,
    );
    for (i, c) in FEATURE_CAPABILITIES.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"id\":\"{}\",\"kind\":\"{}\",\"arg_type\":\"{}\",\"min\":{},\"max\":{},\"available_in_mode\":{}}}",
            c.id, c.kind, c.arg_type, c.min, c.max, available
        );
    }
    out.push_str("],\"actions\":[");
    for (i, c) in ACTION_CAPABILITIES.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"id\":\"{}\",\"kind\":\"{}\",\"arg_type\":\"{}\",\"min\":{},\"max\":{},\"available_in_mode\":{}}}",
            c.id, c.kind, c.arg_type, c.min, c.max, available
        );
    }
    out.push_str("]}");
    out
}

extern "C" fn host_list_trainer_capabilities(out_buf: *mut u8, out_cap: usize) -> usize {
    let json = build_trainer_capabilities_json();
    let bytes = json.as_bytes();
    let total = bytes.len();
    let dst_addr = out_buf as usize;
    if dst_addr >= 0x10000
        && out_cap > 0
        && trainer::is_writable_range(dst_addr, out_cap)
    {
        let copy_len = total.min(out_cap.saturating_sub(1));
        // SAFETY: `dst_addr..dst_addr+out_cap` verified writable via Win32 `VirtualQuery`.
        unsafe {
            if copy_len > 0 {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, copy_len);
            }
            *out_buf.add(copy_len) = 0;
        }
    }
    total
}

extern "C" fn host_set_custom_header_png(path_utf8: *const c_char) -> bool {
    let Some(raw) = read_cstr_opt(path_utf8) else {
        return false;
    };
    let clean = crate::config::sanitize_custom_header_path(&raw);
    if clean.is_empty() {
        return false;
    }
    let stuff_dir = PLUGIN_STUFF_DIR
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| PathBuf::from("karmaStuff"));
    let Some(resolved) = crate::config::resolve_custom_header_path(&stuff_dir, &clean) else {
        return false;
    };
    let resolved_str = resolved.to_string_lossy().into_owned();
    {
        let mut g = PLUGIN_CUSTOM_HEADER_PATH
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *g = Some(resolved_str);
    }
    PLUGIN_CUSTOM_HEADER_GEN.fetch_add(1, Ordering::AcqRel);
    crate::render::invalidate_custom_header_cache();
    write_plugin_log("INFO", &format!("SDK v6 plugin set custom header banner: {clean}"));
    true
}

extern "C" fn host_clear_custom_header_png() {
    clear_plugin_custom_header_internal();
    write_plugin_log("INFO", "SDK v6 plugin cleared custom header banner.");
}

extern "C" fn host_add_action(
    submenu_id: u32,
    label: *const c_char,
    description: *const c_char,
    cb: ActionCallback,
    user_data: usize,
) -> u32 {
    let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    if reg.items.len() >= MAX_PLUGIN_ITEMS || !reg.submenus.iter().any(|s| s.id == submenu_id) {
        return 0;
    }
    let id = reg.next_item_id;
    reg.next_item_id = reg.next_item_id.wrapping_add(1).max(1);
    reg.items.push(RegisteredItem {
        id,
        submenu_id,
        label: read_cstr_opt(label).unwrap_or_else(|| "Action".to_owned()),
        description: read_cstr_opt(description).unwrap_or_default(),
        kind: RegisteredItemKind::Action { cb, user_data },
    });
    id
}

extern "C" fn host_add_toggle(
    submenu_id: u32,
    label: *const c_char,
    description: *const c_char,
    initial: bool,
    cb: ToggleCallback,
    user_data: usize,
) -> u32 {
    let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    if reg.items.len() >= MAX_PLUGIN_ITEMS || !reg.submenus.iter().any(|s| s.id == submenu_id) {
        return 0;
    }
    let id = reg.next_item_id;
    reg.next_item_id = reg.next_item_id.wrapping_add(1).max(1);
    reg.items.push(RegisteredItem {
        id,
        submenu_id,
        label: read_cstr_opt(label).unwrap_or_else(|| "Toggle".to_owned()),
        description: read_cstr_opt(description).unwrap_or_default(),
        kind: RegisteredItemKind::Toggle {
            enabled: initial,
            cb,
            user_data,
        },
    });
    id
}

extern "C" fn host_add_slider(
    submenu_id: u32,
    label: *const c_char,
    description: *const c_char,
    initial: f32,
    min: f32,
    max: f32,
    step: f32,
    cb: SliderCallback,
    user_data: usize,
) -> u32 {
    let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    if reg.items.len() >= MAX_PLUGIN_ITEMS || !reg.submenus.iter().any(|s| s.id == submenu_id) {
        return 0;
    }
    let (lo, hi) = if min.is_finite() && max.is_finite() {
        if min <= max { (min, max) } else { (max, min) }
    } else {
        (0.0f32, 1.0f32)
    };
    let val = if initial.is_finite() {
        initial.clamp(lo, hi)
    } else {
        lo
    };
    let st = if step.is_finite() && step > 0.0 {
        step
    } else {
        0.5
    };
    let id = reg.next_item_id;
    reg.next_item_id = reg.next_item_id.wrapping_add(1).max(1);
    reg.items.push(RegisteredItem {
        id,
        submenu_id,
        label: read_cstr_opt(label).unwrap_or_else(|| "Slider".to_owned()),
        description: read_cstr_opt(description).unwrap_or_default(),
        kind: RegisteredItemKind::Slider {
            value: val,
            min: lo,
            max: hi,
            step: st,
            cb,
            user_data,
        },
    });
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    static ACT_HITS: AtomicU32 = AtomicU32::new(0);
    static TOG_LAST: AtomicBool = AtomicBool::new(false);
    static SLD_LAST_BITS: AtomicU32 = AtomicU32::new(0);

    extern "C" fn test_action_cb(ud: usize) {
        ACT_HITS.fetch_add(ud as u32, Ordering::Relaxed);
        let t = CString::new("Test Plugin").unwrap();
        let s = CString::new("Action").unwrap();
        let b = CString::new("Fired cleanly").unwrap();
        host_notify(t.as_ptr(), s.as_ptr(), b.as_ptr());
    }

    extern "C" fn test_toggle_cb(on: bool, _ud: usize) {
        TOG_LAST.store(on, Ordering::Relaxed);
    }

    extern "C" fn test_slider_cb(val: f32, _ud: usize) {
        SLD_LAST_BITS.store(val.to_bits(), Ordering::Relaxed);
    }

    #[test]
    fn plugin_registry_dispatch_safe_mem_and_unload_roundtrip() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        unload_all_plugins();
        assert!(!has_loaded_plugins());
        assert_eq!(loaded_count(), 0);
        // Verify ABI struct sizes match `karma-plugin-sdk` v6 (33 v1–v5 + 2 v6 callbacks = 35).
        assert_eq!(HOST_PLUGIN_API.api_version, KARMA_PLUGIN_API_VERSION);
        assert_eq!(SDK_ABI_VERSION, 6);
        assert_eq!(HOST_PLUGIN_API.struct_size as usize, size_of::<KARMAPluginApi>());
        assert_eq!(size_of::<KARMAPluginInfo>(), size_of::<u64>() * 5);
        assert_eq!(
            size_of::<KARMAPluginApi>(),
            size_of::<u32>() * 2 + size_of::<usize>() * 35
        );

        // Safe memory helpers must succeed on valid stack addresses and reject null/low pages.
        let mut slot = 0x1234_5678_9ABC_DEF0u64;
        let mut read_buf = [0u8; 8];
        assert!(host_safe_read(
            (&slot as *const u64) as u64,
            read_buf.as_mut_ptr(),
            8
        ));
        assert_eq!(u64::from_ne_bytes(read_buf), 0x1234_5678_9ABC_DEF0);
        let new_bytes = 0xCAFE_BABE_0123_4567u64.to_ne_bytes();
        assert!(host_safe_write(
            (&mut slot as *mut u64) as u64,
            new_bytes.as_ptr(),
            8
        ));
        assert_eq!(slot, 0xCAFE_BABE_0123_4567);
        assert!(!host_safe_read(0x100, read_buf.as_mut_ptr(), 8));
        assert!(!host_safe_write(0x100, new_bytes.as_ptr(), 8));

        // Register submenu + action + toggle + slider via the host C-ABI callbacks.
        let sub_t = CString::new("Unit Test Submenu").unwrap();
        let sub_d = CString::new("Submenu desc").unwrap();
        let sub_id = host_register_submenu(sub_t.as_ptr(), sub_d.as_ptr());
        assert_ne!(sub_id, 0);
        assert_eq!(submenu_title(sub_id).as_deref(), Some("Unit Test Submenu"));

        let l_act = CString::new("Run Action").unwrap();
        let l_tog = CString::new("Flip Toggle").unwrap();
        let l_sld = CString::new("Scale Slider").unwrap();
        let d_empty = CString::new("").unwrap();
        let act_id = host_add_action(sub_id, l_act.as_ptr(), d_empty.as_ptr(), test_action_cb, 3);
        let tog_id =
            host_add_toggle(sub_id, l_tog.as_ptr(), d_empty.as_ptr(), false, test_toggle_cb, 0);
        let sld_id = host_add_slider(
            sub_id,
            l_sld.as_ptr(),
            d_empty.as_ptr(),
            1.0,
            0.5,
            5.0,
            0.5,
            test_slider_cb,
            0,
        );
        assert_eq!(submenu_items(sub_id).len(), 3);

        // SDK v2: Nested child submenu & 2D HUD overlay draw queue round-trip
        let child_t = CString::new("Child Toys").unwrap();
        let child_id = host_register_child_submenu(sub_id, child_t.as_ptr(), d_empty.as_ptr());
        assert_ne!(child_id, 0);
        assert_eq!(child_submenus(sub_id).len(), 1);
        assert_eq!(child_submenus(sub_id)[0].title, "Child Toys");
        assert_eq!(registered_submenus().len(), 1);

        assert!(!has_plugin_draw_cmds());
        let txt = CString::new("HUD OK").unwrap();
        host_draw_overlay_rect(10, 20, 120, 30, 0x101010FF);
        host_draw_overlay_text(16, 26, txt.as_ptr(), 0xFFFFFFFF);
        assert!(has_plugin_draw_cmds());
        let cmds = take_plugin_draw_cmds();
        assert_eq!(cmds.len(), 2);
        assert!(!has_plugin_draw_cmds());

        ACT_HITS.store(0, Ordering::Relaxed);
        TOG_LAST.store(false, Ordering::Relaxed);
        SLD_LAST_BITS.store(0, Ordering::Relaxed);
        let _ = drain_notifications();

        assert!(invoke_item(act_id, 0));
        assert_eq!(ACT_HITS.load(Ordering::Relaxed), 3);
        let toasts = drain_notifications();
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].0, "Test Plugin");

        assert!(invoke_item(tog_id, 0));
        assert!(TOG_LAST.load(Ordering::Relaxed));
        assert!(invoke_item(tog_id, 0));
        assert!(!TOG_LAST.load(Ordering::Relaxed));

        assert!(invoke_item(sld_id, 1));
        assert!((f32::from_bits(SLD_LAST_BITS.load(Ordering::Relaxed)) - 1.5).abs() < 1e-4);
        assert!(invoke_item(sld_id, -1));
        assert!((f32::from_bits(SLD_LAST_BITS.load(Ordering::Relaxed)) - 1.0).abs() < 1e-4);

        // Unload clears every submenu & item cleanly.
        unload_all_plugins();
        assert!(registered_submenus().is_empty());
        assert!(submenu_items(sub_id).is_empty());
    }

    #[test]
    fn v314_plugin_malformed_pointers_nan_slider_and_registry_caps() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        unload_all_plugins();

        // 1. Bogus low non-null pointers must NEVER SEGV in CStr or safe_read/safe_write/get_player_pos.
        assert_eq!(read_cstr_opt(0x42usize as *const c_char), None);
        assert!(!host_safe_read(0x10000, 0x42usize as *mut u8, 8));
        assert!(!host_safe_write(0x10000, 0x42usize as *const u8, 8));
        assert!(!host_get_player_pos(0x42usize as *mut f32));

        // 2. Unterminated stack buffer longer than MAX_PLUGIN_CSTR_LEN is cleanly bounded!
        let long_buf = [b'A' as c_char; MAX_PLUGIN_CSTR_LEN + 32];
        let read_back = read_cstr_opt(long_buf.as_ptr()).expect("bounded read");
        assert_eq!(read_back.len(), MAX_PLUGIN_CSTR_LEN);

        // 3. NaN/Inf slider bounds must NOT panic inside extern "C" host_add_slider!
        let sub_t = CString::new("Edge Cases").unwrap();
        let sub_id = host_register_submenu(sub_t.as_ptr(), std::ptr::null());
        assert_ne!(sub_id, 0);
        let lbl = CString::new("NaN Safe").unwrap();
        let sld_id = host_add_slider(
            sub_id,
            lbl.as_ptr(),
            std::ptr::null(),
            f32::NAN,
            f32::NAN,
            f32::INFINITY,
            f32::NAN,
            test_slider_cb,
            0,
        );
        assert_ne!(sld_id, 0);
        let items = submenu_items(sub_id);
        assert_eq!(items.len(), 1);
        match items[0].kind {
            PluginItemKindSnapshot::Slider { value, min, max, step } => {
                assert!(value.is_finite() && min.is_finite() && max.is_finite() && step > 0.0);
                assert!((min - 0.0).abs() < 1e-6 && (max - 1.0).abs() < 1e-6);
            }
            other => panic!("expected slider, got {other:?}"),
        }

        unload_all_plugins();
    }

    #[test]
    fn v318_plugin_draw_double_buffer_no_strobe_and_weather_clamp() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        unload_all_plugins();

        // Direct overlay draw populates front buffer; consecutive snapshots must NOT strobe/empty!
        let txt = CString::new("HUD Counter 42").unwrap();
        host_draw_overlay_rect(10, 20, 120, 28, 0x1020_30CC);
        host_draw_overlay_text(16, 24, txt.as_ptr(), 0xFFFF_FFFF);
        assert!(has_plugin_draw_cmds());

        let snap1 = snapshot_plugin_draw_cmds();
        let snap2 = snapshot_plugin_draw_cmds();
        assert_eq!(snap1.len(), 2);
        assert_eq!(snap1, snap2, "non-destructive snapshots must never strobe at >60 FPS");
        assert!(has_plugin_draw_cmds());

        // Simulated empty plugin tick swaps front buffer to empty cleanly (`0.00 ms` idle).
        {
            let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
            reg.plugins.push(LoadedPlugin {
                plugin_token: 999,
                hmodule: 0,
                filename: "mock.dll".into(),
                name: "Mock".into(),
                version: "1.0".into(),
                author: "Test".into(),
                description: String::new(),
                tick_fn: None,
                shutdown_fn: None,
            });
            PLUGIN_COUNT.store(1, Ordering::Release);
        }
        tick_plugins();
        assert!(!has_plugin_draw_cmds());
        assert!(snapshot_plugin_draw_cmds().is_empty());

        // Out-of-bounds weather IDs are accepted safely after clamping to `-1..=64`.
        let _ = host_set_weather(-999, false);
        let _ = host_set_weather(999, true);

        unload_all_plugins();
    }

    #[test]
    fn v336_plugin_sdk_v3_abi_and_callbacks_test() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        assert_eq!(KARMA_PLUGIN_API_VERSION, 6);
        assert_eq!(KARMA_PLUGIN_API_V1_SIZE, size_of::<u32>() * 2 + size_of::<usize>() * 14);
        assert_eq!(KARMA_PLUGIN_API_V2_SIZE, size_of::<u32>() * 2 + size_of::<usize>() * 24);
        assert_eq!(KARMA_PLUGIN_API_V3_SIZE, size_of::<u32>() * 2 + size_of::<usize>() * 28);
        assert_eq!(KARMA_PLUGIN_API_V4_SIZE, size_of::<u32>() * 2 + size_of::<usize>() * 30);
        assert_eq!(KARMA_PLUGIN_API_V5_SIZE, size_of::<u32>() * 2 + size_of::<usize>() * 33);
        assert_eq!(KARMA_PLUGIN_API_V6_SIZE, size_of::<u32>() * 2 + size_of::<usize>() * 35);
        assert_eq!(size_of::<KARMAPluginApi>(), KARMA_PLUGIN_API_V6_SIZE);
        assert_eq!(
            std::mem::offset_of!(KARMAPluginApi, register_child_submenu),
            KARMA_PLUGIN_API_V1_SIZE
        );
        assert_eq!(
            std::mem::offset_of!(KARMAPluginApi, launch_script_by_hash),
            KARMA_PLUGIN_API_V2_SIZE
        );
        assert_eq!(
            std::mem::offset_of!(KARMAPluginApi, set_trainer_feature),
            KARMA_PLUGIN_API_V3_SIZE
        );
        assert_eq!(
            std::mem::offset_of!(KARMAPluginApi, get_trainer_feature),
            KARMA_PLUGIN_API_V4_SIZE
        );
        assert_eq!(
            std::mem::offset_of!(KARMAPluginApi, set_custom_header_png),
            KARMA_PLUGIN_API_V5_SIZE
        );
        // Zero script hash is always rejected cleanly.
        assert!(!host_launch_script_by_hash(0));
        // Non-zero script hash & v3 helpers invoke cleanly without panicking (hook may be inactive in unit tests).
        let _ = host_launch_script_by_hash(0x1234_5678);
        let _ = host_set_rainbomizer_traffic(true);
        let _ = host_set_rainbomizer_traffic(false);
        let _ = host_set_rainbomizer_peds(true);
        let _ = host_set_rainbomizer_peds(false);
        let _ = host_randomize_player_outfit();

        // SDK v4 feature & action callbacks: reject null/unknown/NaN, toggle loop bits & clean up on unload!
        let k_bad = CString::new("unknown_chaos_key").unwrap();
        assert!(!host_set_trainer_feature(std::ptr::null(), true));
        assert!(!host_set_trainer_feature(k_bad.as_ptr(), true));
        assert!(!host_invoke_trainer_action(std::ptr::null(), 0.0));
        assert!(!host_invoke_trainer_action(k_bad.as_ptr(), 0.0));
        let k_jump = CString::new("super_jump").unwrap();
        let k_grav = CString::new("gravity_gun").unwrap();
        let k_push = CString::new("force_push_shockwave").unwrap();
        let k_stop = CString::new("disable_all_chaos").unwrap();
        assert!(!host_invoke_trainer_action(k_push.as_ptr(), f32::NAN));

        #[cfg(feature = "coop-standalone")]
        {
            assert!(!host_set_trainer_feature(k_jump.as_ptr(), true));
            assert!(!host_set_trainer_feature(k_grav.as_ptr(), true));
            assert!(!host_invoke_trainer_action(k_push.as_ptr(), 30.0));
            assert!(!host_invoke_trainer_action(k_stop.as_ptr(), 0.0));
        }
        #[cfg(not(feature = "coop-standalone"))]
        {
            assert!(host_set_trainer_feature(k_jump.as_ptr(), true));
            assert!(host_set_trainer_feature(k_grav.as_ptr(), true));
            let (pm, pex) = active_plugin_loop_masks();
            assert_ne!(pm & hook::LOOP_SUPER_JUMP, 0);
            assert_ne!(pex & hook::LOOP_EX_GRAVITY_GUN, 0);
            assert_ne!(hook::active_loop_mask() & hook::LOOP_SUPER_JUMP, 0);
            assert_ne!(hook::active_loop_mask_ex() & hook::LOOP_EX_GRAVITY_GUN, 0);
            assert!(host_invoke_trainer_action(k_push.as_ptr(), 45.0));
            assert!(host_invoke_trainer_action(k_stop.as_ptr(), 0.0));
            assert_eq!(active_plugin_loop_masks(), (0, 0));
            assert_eq!(hook::active_loop_mask() & hook::LOOP_SUPER_JUMP, 0);
            assert_eq!(hook::active_loop_mask_ex() & hook::LOOP_EX_GRAVITY_GUN, 0);
        }
    }

    #[test]
    fn v350_sdk_v4_reinforce_preserves_plugin_loops_and_unload_clears_only_plugin_bits() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        unload_all_plugins();

        #[cfg(not(feature = "coop-standalone"))]
        {
            // Simulate a core trainer bit already enabled (`LOOP_PLAYER_GOD`) while plugin toggles `super_jump` & `horn_boost`.
            let prev_m = hook::active_loop_mask();
            let prev_ex = hook::active_loop_mask_ex();
            hook::set_loop_mask(hook::LOOP_PLAYER_GOD);
            hook::set_loop_mask_ex(0);

            for key in [
                "super_jump",
                "fire_breath",
                "animal_ride",
                "telekinesis",
                "gravity_gun",
                "veh_launch_gun",
                "portal_gun",
                "rope_tether",
                "triggerbot",
                "horn_boost",
                "car_fly",
                "world_chaos",
                "riot_mode",
                "low_gravity",
                "explosive_melee",
            ] {
                let c = CString::new(key).unwrap();
                assert!(
                    host_set_trainer_feature(c.as_ptr(), true),
                    "expected SDK v4 feature key `{key}` to be accepted"
                );
            }
            let c_rag = CString::new("ragdoll_launch").unwrap();
            assert!(host_invoke_trainer_action(c_rag.as_ptr(), 0.0));

            // Even if core menu overwrites `LOOP_MASK` / `LOOP_MASK_EX`, `reinforce_plugin_loop_masks` restores plugin bits!
            hook::set_loop_mask(hook::LOOP_PLAYER_GOD);
            hook::set_loop_mask_ex(0);
            reinforce_plugin_loop_masks();
            assert_ne!(hook::active_loop_mask() & hook::LOOP_SUPER_JUMP, 0);
            assert_ne!(hook::active_loop_mask() & hook::LOOP_VEH_HORN_BOOST, 0);
            assert_ne!(hook::active_loop_mask_ex() & hook::LOOP_EX_GRAVITY_GUN, 0);
            assert_ne!(hook::active_loop_mask() & hook::LOOP_PLAYER_GOD, 0);

            // Unloading plugins clears ONLY plugin-owned bits and preserves core trainer `LOOP_PLAYER_GOD`!
            unload_all_plugins();
            assert_eq!(active_plugin_loop_masks(), (0, 0));
            assert_eq!(hook::active_loop_mask() & hook::LOOP_SUPER_JUMP, 0);
            assert_eq!(hook::active_loop_mask_ex() & hook::LOOP_EX_GRAVITY_GUN, 0);
            assert_ne!(hook::active_loop_mask() & hook::LOOP_PLAYER_GOD, 0);

            // Restore initial masks cleanly for subsequent tests.
            hook::set_loop_mask(prev_m);
            hook::set_loop_mask_ex(prev_ex);
        }

        // End-to-end real C-ABI DLL load/invoke/unload test against `karma_chaos_pack.dll` when built.
        let dll_src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("release")
            .join("karma_chaos_pack.dll");
        if dll_src.is_file() {
            let tmp = tempfile::tempdir().expect("tempdir for chaos pack load");
            let pdir = tmp.path().join("plugins");
            std::fs::create_dir_all(&pdir).expect("mkdir plugins");
            std::fs::copy(&dll_src, pdir.join("karma_chaos_pack.dll")).expect("copy chaos dll");

            init_plugins(tmp.path(), true);
            assert_eq!(loaded_count(), 1, "karma_chaos_pack.dll must load cleanly via SDK v4");
            let roots = registered_submenus();
            assert_eq!(roots.len(), 1);
            assert_eq!(roots[0].title, "Chaos & Fun Pack");
            let children: Vec<String> = child_submenus(roots[0].id)
                .into_iter()
                .map(|s| s.title)
                .collect();
            assert_eq!(
                children,
                vec!["Superpowers", "Chaos Weapons", "Vehicle Chaos", "World Chaos"]
            );
            unload_all_plugins();
            assert_eq!(loaded_count(), 0);
            assert_eq!(active_plugin_loop_masks(), (0, 0));
        }
    }

    #[test]
    fn v361_sdk_v5_state_queries_u64_actions_capabilities_and_v4_compat_negotiation() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        unload_all_plugins();

        // 1. Pre-compiled v4 DLL negotiation: a legacy plugin rejecting `api_version > 4` with `-1`
        //    must automatically receive `HOST_PLUGIN_API_V4` (`api_version=4, struct_size=V4_SIZE`)!
        static NEGOTIATED_VER: AtomicU32 = AtomicU32::new(0);
        static NEGOTIATED_SIZE: AtomicU32 = AtomicU32::new(0);
        unsafe extern "C" fn legacy_v4_plugin_init(
            api: *const KARMAPluginApi,
            out_info: *mut KARMAPluginInfo,
        ) -> i32 {
            if api.is_null() {
                return -1;
            }
            let hdr = unsafe { &*(api as *const [u32; 2]) };
            if hdr[0] == 0 || hdr[0] > 4 || (hdr[1] as usize) < KARMA_PLUGIN_API_V4_SIZE {
                return -1;
            }
            NEGOTIATED_VER.store(hdr[0], Ordering::Relaxed);
            NEGOTIATED_SIZE.store(hdr[1], Ordering::Relaxed);
            if !out_info.is_null() {
                unsafe { (*out_info).api_version = 4 };
            }
            0
        }
        let mut info = KARMAPluginInfo::default();
        let rc = invoke_plugin_init_with_compat(legacy_v4_plugin_init, &mut info).expect("no panic");
        assert_eq!(rc, 0, "pre-compiled v4 DLL must negotiate cleanly on v5 host");
        assert_eq!(NEGOTIATED_VER.load(Ordering::Relaxed), 4);
        assert_eq!(NEGOTIATED_SIZE.load(Ordering::Relaxed) as usize, KARMA_PLUGIN_API_V4_SIZE);
        assert_eq!(info.api_version, 4);

        // 2. Pointer & invalid-arg validation on SDK v5 callbacks (never SEGV on low pointers!).
        let k_god = CString::new("god_mode").unwrap();
        let k_swap = CString::new("change_player_model").unwrap();
        let k_bad = CString::new("definitely_not_a_real_key").unwrap();
        let mut out_val = -999.0f32;
        assert_eq!(
            host_get_trainer_feature(std::ptr::null(), &mut out_val),
            STATUS_INVALID_ARG
        );
        assert_eq!(
            host_get_trainer_feature(k_god.as_ptr(), 0x42usize as *mut f32),
            STATUS_INVALID_ARG
        );
        assert_eq!(
            host_invoke_trainer_action_u64(std::ptr::null(), 0),
            STATUS_INVALID_ARG
        );

        // 3. Machine-readable JSON capability catalog via two-call C-ABI sizing.
        let needed = host_list_trainer_capabilities(std::ptr::null_mut(), 0);
        assert!(needed > 2048, "capabilities JSON must list full feature & action catalog");
        let mut buf = vec![0u8; needed + 1];
        let written = host_list_trainer_capabilities(buf.as_mut_ptr(), buf.len());
        assert_eq!(written, needed);
        assert_eq!(buf[needed], 0, "capabilities JSON must be NUL-terminated");
        let json = std::str::from_utf8(&buf[..needed]).expect("valid UTF-8 JSON");
        assert!(json.starts_with("{\"api_version\":6,"));
        assert!(json.contains("\"change_player_model\""));
        assert!(json.contains("\"restore_original_character\""));
        assert!(json.contains("\"toggle_siren\""));
        assert!(json.contains("\"spawn_last_vehicle\""));
        assert!(json.contains("\"god_mode\""));
        assert!(json.contains("\"lod_scale\""));
        // Verify zero duplicate capability IDs & exact JSON array structure (no trailing commas).
        let mut seen_feat = std::collections::HashSet::new();
        for c in FEATURE_CAPABILITIES {
            assert!(seen_feat.insert(c.id), "duplicate feature capability id: {}", c.id);
        }
        let mut seen_act = std::collections::HashSet::new();
        for c in ACTION_CAPABILITIES {
            assert!(seen_act.insert(c.id), "duplicate action capability id: {}", c.id);
        }
        assert!(json.ends_with("]}"));
        assert!(!json.contains(",]"));
        assert!(!json.contains(",}"));
        // Bogus low destination buffer must not SEGV and still returns exact length.
        assert_eq!(
            host_list_trainer_capabilities(0x42usize as *mut u8, 64),
            needed
        );

        // 4. Exhaustive cross-check of EVERY advertised feature & action in current build profile!
        #[cfg(feature = "coop-standalone")]
        {
            assert!(json.contains("\"mode\":\"online\""));
            assert!(json.contains("\"available_in_mode\":false"));
            assert!(!json.contains("\"available_in_mode\":true"));
            for cap in FEATURE_CAPABILITIES {
                let c = CString::new(cap.id).unwrap();
                assert_eq!(
                    host_get_trainer_feature(c.as_ptr(), &mut out_val),
                    STATUS_DISABLED_IN_ONLINE_MODE,
                    "coop-standalone must block feature query {}",
                    cap.id
                );
            }
            for cap in ACTION_CAPABILITIES {
                let c = CString::new(cap.id).unwrap();
                assert_eq!(
                    host_invoke_trainer_action_u64(c.as_ptr(), 0x1234_5678_9ABC_DEF0),
                    STATUS_DISABLED_IN_ONLINE_MODE,
                    "coop-standalone must block action {}",
                    cap.id
                );
            }
            assert_eq!(
                host_get_trainer_feature(k_bad.as_ptr(), &mut out_val),
                STATUS_DISABLED_IN_ONLINE_MODE
            );
            assert_eq!(
                host_invoke_trainer_action_u64(k_swap.as_ptr(), 0),
                STATUS_DISABLED_IN_ONLINE_MODE
            );
        }

        #[cfg(not(feature = "coop-standalone"))]
        {
            assert!(json.contains("\"available_in_mode\":true"));
            let prev_m = hook::active_loop_mask();
            let prev_ex = hook::active_loop_mask_ex();
            let prev_ex2 = hook::active_loop_mask_ex2();
            hook::set_loop_mask(0);
            hook::set_loop_mask_ex(0);
            hook::set_loop_mask_ex2(0);

            assert_eq!(
                host_get_trainer_feature(k_bad.as_ptr(), &mut out_val),
                STATUS_UNSUPPORTED
            );
            assert_eq!(
                host_invoke_trainer_action_u64(k_bad.as_ptr(), 0),
                STATUS_UNSUPPORTED
            );

            // Every advertised feature must be readable (`0 = Applied`), and every toggle must round-trip!
            for cap in FEATURE_CAPABILITIES {
                let c = CString::new(cap.id).unwrap();
                let mut v = -1.0f32;
                assert_eq!(
                    host_get_trainer_feature(c.as_ptr(), &mut v),
                    STATUS_APPLIED,
                    "advertised feature `{}` must be queryable",
                    cap.id
                );
                assert!(v.is_finite(), "feature `{}` returned non-finite {v}", cap.id);
                if cap.kind == "toggle" {
                    assert!(
                        host_set_trainer_feature(c.as_ptr(), true),
                        "advertised toggle `{}` must accept true",
                        cap.id
                    );
                    assert_eq!(host_get_trainer_feature(c.as_ptr(), &mut v), STATUS_APPLIED);
                    assert!(
                        (v - 1.0).abs() < 1e-6,
                        "toggle `{}` must read back 1.0 after set(true), got {v}",
                        cap.id
                    );
                    assert!(host_set_trainer_feature(c.as_ptr(), false));
                    assert_eq!(host_get_trainer_feature(c.as_ptr(), &mut v), STATUS_APPLIED);
                    assert!(
                        v.abs() < 1e-6,
                        "toggle `{}` must read back 0.0 after set(false), got {v}",
                        cap.id
                    );
                }
            }

            // Lossless 64-bit `change_player_model` rejects 0 (`-4`) and accepts full 64-bit hash (`1` or `-2`).
            assert_eq!(
                host_invoke_trainer_action_u64(k_swap.as_ptr(), 0),
                STATUS_INVALID_ARG
            );
            let rc_swap = host_invoke_trainer_action_u64(k_swap.as_ptr(), 0x89AB_CDEF_0123_4567);
            assert!(
                rc_swap == STATUS_QUEUED || rc_swap == STATUS_UNAVAILABLE,
                "change_player_model returned unexpected rc={rc_swap}"
            );

            // `toggle_siren` flips `LOOP_EX2_VEH_SIREN` immediately (`0 = Applied`) and reads back via `get_trainer_feature`!
            let k_siren = CString::new("veh_siren").unwrap();
            let k_tog_siren = CString::new("toggle_siren").unwrap();
            assert_eq!(host_invoke_trainer_action_u64(k_tog_siren.as_ptr(), 0), STATUS_APPLIED);
            assert_eq!(host_get_trainer_feature(k_siren.as_ptr(), &mut out_val), STATUS_APPLIED);
            assert!((out_val - 1.0).abs() < 1e-6);
            assert_ne!(active_plugin_loop_mask_ex2() & hook::LOOP_EX2_VEH_SIREN, 0);
            assert_eq!(host_invoke_trainer_action_u64(k_tog_siren.as_ptr(), 0), STATUS_APPLIED);
            assert_eq!(host_get_trainer_feature(k_siren.as_ptr(), &mut out_val), STATUS_APPLIED);
            assert!(out_val.abs() < 1e-6);

            // `set_fun_gun_mode` applies immediately (`0`) and reflects through `get_trainer_feature("fun_gun_mode")`!
            let k_fg = CString::new("set_fun_gun_mode").unwrap();
            let k_fg_q = CString::new("fun_gun_mode").unwrap();
            assert_eq!(host_invoke_trainer_action_u64(k_fg.as_ptr(), 99), STATUS_INVALID_ARG);
            assert_eq!(host_invoke_trainer_action_u64(k_fg.as_ptr(), 7), STATUS_APPLIED);
            assert_eq!(host_get_trainer_feature(k_fg_q.as_ptr(), &mut out_val), STATUS_APPLIED);
            assert!((out_val - 7.0).abs() < 1e-6);
            assert_eq!(host_invoke_trainer_action_u64(k_fg.as_ptr(), 0), STATUS_APPLIED);

            // Every advertised action in `ACTION_CAPABILITIES` must be supported (never `-1`)!
            for cap in ACTION_CAPABILITIES {
                let c = CString::new(cap.id).unwrap();
                let arg = match cap.arg_type {
                    "u64_hash" => 0x1122_3344_5566_7788u64,
                    "u64" => 1,
                    "f32_bits" => 9.8f32.to_bits() as u64,
                    _ => 0,
                };
                let rc = host_invoke_trainer_action_u64(c.as_ptr(), arg);
                assert_ne!(
                    rc, STATUS_UNSUPPORTED,
                    "advertised action `{}` returned STATUS_UNSUPPORTED",
                    cap.id
                );
            }

            // Unload cleans up all plugin masks (including EX2) and restores cleanly!
            unload_all_plugins();
            assert_eq!(active_plugin_loop_masks(), (0, 0));
            assert_eq!(active_plugin_loop_mask_ex2(), 0);
            LAST_SPAWNED_VEH_HASH64.store(0, Ordering::Relaxed);
            hook::set_loop_mask(prev_m);
            hook::set_loop_mask_ex(prev_ex);
            hook::set_loop_mask_ex2(prev_ex2);
        }

        // 5. Real cross-DLL C-ABI v5 load/invoke/unload test against `hello_plugin.dll` when built!
        let hello_src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("release")
            .join("hello_plugin.dll");
        if hello_src.is_file() {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let tmp_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join("tmp_plugin_v5_tests")
                .join(format!("hello_{}_{}", std::process::id(), unique));
            let pdir = tmp_root.join("plugins");
            std::fs::create_dir_all(&pdir).expect("mkdir plugins on D:");
            std::fs::copy(&hello_src, pdir.join("hello_plugin.dll")).expect("copy hello dll");

            let _ = drain_notifications();
            init_plugins(&tmp_root, true);
            assert_eq!(loaded_count(), 1, "hello_plugin.dll must load cleanly on SDK v5 host");
            let roots = registered_submenus();
            assert_eq!(roots.len(), 1);
            let children = child_submenus(roots[0].id);
            let v5_sub = children
                .iter()
                .find(|s| s.title == "SDK v5 Bridge Demo")
                .expect("hello_plugin.dll must detect ctx.has_v5() and register SDK v5 child submenu");
            let v5_items = submenu_items(v5_sub.id);
            assert_eq!(v5_items.len(), 3);
            for it in &v5_items {
                assert!(invoke_item(it.id, 0));
            }
            let toasts = drain_notifications();
            assert!(
                toasts.iter().any(|(_, sub, body)| sub == "Capabilities" && body.contains("bytes")),
                "SDK v5 capabilities action must emit toast with byte size: {toasts:?}"
            );
            unload_all_plugins();
            assert_eq!(loaded_count(), 0);
            let _ = std::fs::remove_dir_all(&tmp_root);
        }
    }

    #[test]
    fn module_limit_stress_plugin_sdk_v5_exhaustive() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        unload_all_plugins();

        // 1. Exact capability catalog cardinality & JSON schema invariants (`109` features + `42` actions).
        assert_eq!(
            FEATURE_CAPABILITIES.len(),
            109,
            "SDK v5 feature capability count changed unexpectedly"
        );
        assert_eq!(
            ACTION_CAPABILITIES.len(),
            42,
            "SDK v5 action capability count changed unexpectedly"
        );

        let needed = host_list_trainer_capabilities(std::ptr::null_mut(), 0);
        assert!(needed > 4096);
        let mut full_buf = vec![0xAAu8; needed + 16];
        let written = host_list_trainer_capabilities(full_buf.as_mut_ptr(), needed + 1);
        assert_eq!(written, needed);
        assert_eq!(full_buf[needed], 0, "must NUL-terminate at exact length");
        assert_eq!(full_buf[needed + 1], 0xAA, "must NEVER write past out_cap");
        let json = std::str::from_utf8(&full_buf[..needed]).expect("valid UTF-8 capabilities JSON");
        let expected_mode = if cfg!(feature = "coop-standalone") {
            "\"mode\":\"online\""
        } else if cfg!(feature = "coop") {
            "\"mode\":\"both\""
        } else {
            "\"mode\":\"trainer\""
        };
        assert!(json.contains(expected_mode), "capabilities JSON missing {expected_mode}");
        // Verify balanced braces/brackets and exact feature/action occurrence counts in JSON.
        let (mut braces, mut brackets) = (0i32, 0i32);
        for b in json.bytes() {
            match b {
                b'{' => braces += 1,
                b'}' => braces -= 1,
                b'[' => brackets += 1,
                b']' => brackets -= 1,
                _ => {}
            }
            assert!(braces >= 0 && brackets >= 0, "unbalanced JSON delimiter");
        }
        assert_eq!((braces, brackets), (0, 0));
        assert_eq!(json.matches("\"available_in_mode\":").count(), 109 + 42);
        for cap in FEATURE_CAPABILITIES {
            assert!(json.contains(&format!("\"id\":\"{}\"", cap.id)), "missing feature {} in JSON", cap.id);
        }
        for cap in ACTION_CAPABILITIES {
            assert!(json.contains(&format!("\"id\":\"{}\"", cap.id)), "missing action {} in JSON", cap.id);
        }

        // Small / truncated output buffers must NUL-terminate cleanly without overflowing sentinel bytes!
        for cap_sz in [1usize, 2, 16, 128] {
            let mut small = vec![0x55u8; cap_sz + 8];
            let rc_sz = host_list_trainer_capabilities(small.as_mut_ptr(), cap_sz);
            assert_eq!(rc_sz, needed);
            assert_eq!(small[cap_sz - 1], 0, "truncated buf({cap_sz}) must be NUL-terminated");
            assert!(small[cap_sz..].iter().all(|&b| b == 0x55), "buf({cap_sz}) overflowed sentinel");
        }

        // 2. Exhaustive 109 features + 42 actions matrix across BOTH Trainer/Both AND Online-Only builds!
        let mut out_val = -777.0f32;

        #[cfg(feature = "coop-standalone")]
        {
            for cap in FEATURE_CAPABILITIES {
                let c = CString::new(cap.id).unwrap();
                assert_eq!(
                    host_get_trainer_feature(c.as_ptr(), &mut out_val),
                    STATUS_DISABLED_IN_ONLINE_MODE,
                    "Online-Only must reject get_trainer_feature({}) with -3",
                    cap.id
                );
                assert!(
                    !host_set_trainer_feature(c.as_ptr(), true),
                    "Online-Only must reject set_trainer_feature({})",
                    cap.id
                );
            }
            for cap in ACTION_CAPABILITIES {
                let c = CString::new(cap.id).unwrap();
                for arg in [0u64, 1, u64::MAX] {
                    assert_eq!(
                        host_invoke_trainer_action_u64(c.as_ptr(), arg),
                        STATUS_DISABLED_IN_ONLINE_MODE,
                        "Online-Only must reject invoke_trainer_action_u64({}, {arg}) with -3",
                        cap.id
                    );
                }
                assert!(
                    !host_invoke_trainer_action(c.as_ptr(), 1.0),
                    "Online-Only must reject invoke_trainer_action({})",
                    cap.id
                );
            }
        }

        #[cfg(not(feature = "coop-standalone"))]
        {
            let k_unknown = CString::new("totally_unknown_sdk_v5_key").unwrap();
            let prev_m = hook::active_loop_mask();
            let prev_ex = hook::active_loop_mask_ex();
            let prev_ex2 = hook::active_loop_mask_ex2();
            hook::set_loop_mask(0);
            hook::set_loop_mask_ex(0);
            hook::set_loop_mask_ex2(0);

            assert_eq!(host_get_trainer_feature(k_unknown.as_ptr(), &mut out_val), STATUS_UNSUPPORTED);
            assert!(!host_set_trainer_feature(k_unknown.as_ptr(), true));
            assert_eq!(host_invoke_trainer_action_u64(k_unknown.as_ptr(), 0), STATUS_UNSUPPORTED);
            assert!(!host_invoke_trainer_action(k_unknown.as_ptr(), 0.0));

            // Exercise all 109 features (including hyphenated/uppercase normalization on toggles!).
            for cap in FEATURE_CAPABILITIES {
                let c = CString::new(cap.id).unwrap();
                let mut v = f32::NAN;
                assert_eq!(
                    host_get_trainer_feature(c.as_ptr(), &mut v),
                    STATUS_APPLIED,
                    "feature {} read failed",
                    cap.id
                );
                assert!(v.is_finite(), "feature {} returned non-finite {v}", cap.id);
                if cap.kind == "toggle" {
                    let alt = CString::new(format!("  {}  ", cap.id.replace('_', "-").to_ascii_uppercase())).unwrap();
                    assert!(host_set_trainer_feature(alt.as_ptr(), true), "normalized toggle {} failed", cap.id);
                    assert_eq!(host_get_trainer_feature(c.as_ptr(), &mut v), STATUS_APPLIED);
                    assert!((v - 1.0).abs() < 1e-6, "toggle {} expected 1.0, got {v}", cap.id);
                    assert!(host_set_trainer_feature(c.as_ptr(), false));
                    assert_eq!(host_get_trainer_feature(c.as_ptr(), &mut v), STATUS_APPLIED);
                    assert!(v.abs() < 1e-6, "toggle {} expected 0.0, got {v}", cap.id);
                } else {
                    // Numeric & readonly_bool features must NOT be accepted by boolean `set_trainer_feature`.
                    assert!(!host_set_trainer_feature(c.as_ptr(), true));
                }
            }

            // Exercise all 42 actions with valid args, 0, and extreme u64::MAX + float NaN/Inf bounds!
            for cap in ACTION_CAPABILITIES {
                let c = CString::new(cap.id).unwrap();
                let valid_arg = match cap.arg_type {
                    "u64_hash" => 0xDEAD_BEEF_1337_C0DEu64,
                    "u64" => 1,
                    "f32_bits" => 9.8f32.to_bits() as u64,
                    _ => 0,
                };
                let rc_valid = host_invoke_trainer_action_u64(c.as_ptr(), valid_arg);
                assert_ne!(rc_valid, STATUS_UNSUPPORTED, "action {} returned UNSUPPORTED", cap.id);
                assert_ne!(rc_valid, STATUS_INVALID_ARG, "action {} rejected valid arg {valid_arg}", cap.id);

                let rc_zero = host_invoke_trainer_action_u64(c.as_ptr(), 0);
                if matches!(cap.id, "change_player_model" | "spawn_vehicle" | "spawn_ped") {
                    assert_eq!(rc_zero, STATUS_INVALID_ARG, "action {} must reject 0 hash", cap.id);
                } else {
                    assert_ne!(rc_zero, STATUS_UNSUPPORTED);
                }

                let rc_max = host_invoke_trainer_action_u64(c.as_ptr(), u64::MAX);
                if matches!(
                    cap.id,
                    "set_wanted_level" | "veh_stunt" | "drop_portal" | "set_fun_gun_mode" | "set_world_gravity"
                ) {
                    assert_eq!(rc_max, STATUS_INVALID_ARG, "action {} must reject u64::MAX", cap.id);
                } else {
                    assert_ne!(rc_max, STATUS_UNSUPPORTED);
                }

                // v4 float action interface rejects NaN/Inf cleanly without panicking.
                assert!(!host_invoke_trainer_action(c.as_ptr(), f32::NAN));
                assert!(!host_invoke_trainer_action(c.as_ptr(), f32::INFINITY));
                assert!(!host_invoke_trainer_action(c.as_ptr(), f32::NEG_INFINITY));
                let _ = host_invoke_trainer_action(c.as_ptr(), 1.0);
            }
            // Invalid f32_bits payloads for `set_world_gravity` (NaN, +Inf, out-of-range 99.0).
            let k_grav = CString::new("set_world_gravity").unwrap();
            assert_eq!(host_invoke_trainer_action_u64(k_grav.as_ptr(), f32::NAN.to_bits() as u64), STATUS_INVALID_ARG);
            assert_eq!(host_invoke_trainer_action_u64(k_grav.as_ptr(), f32::INFINITY.to_bits() as u64), STATUS_INVALID_ARG);
            assert_eq!(host_invoke_trainer_action_u64(k_grav.as_ptr(), 99.0f32.to_bits() as u64), STATUS_INVALID_ARG);

            unload_all_plugins();
            LAST_SPAWNED_VEH_HASH64.store(0, Ordering::Relaxed);
            hook::set_loop_mask(prev_m);
            hook::set_loop_mask_ex(prev_ex);
            hook::set_loop_mask_ex2(prev_ex2);
        }

        // 3. Adversarial FFI pointer hammering: null, low pages, unmapped high addresses, invalid UTF-8,
        //    zero-len, oversized `usize::MAX` / `1 << 24`, and submenu/item registry caps -> 0 crashes/UB!
        let bad_ptrs: &[*const c_char] = &[
            std::ptr::null(),
            0x1usize as *const c_char,
            0x42usize as *const c_char,
            0xFFFFusize as *const c_char,
            0x0000_7FFF_DEAD_BEEFusize as *const c_char,
        ];
        let invalid_utf8: [u8; 6] = [0xFF, 0xFE, 0x80, 0xC0, 0xAF, 0x00];
        let empty_cstr = CString::new("").unwrap();
        let ws_cstr = CString::new("   \t\r\n  ").unwrap();
        let all_bad_cstrs: Vec<*const c_char> = bad_ptrs
            .iter()
            .copied()
            .chain([
                invalid_utf8.as_ptr() as *const c_char,
                empty_cstr.as_ptr(),
                ws_cstr.as_ptr(),
            ])
            .collect();

        for &p in &all_bad_cstrs {
            let _ = host_get_trainer_feature(p, &mut out_val);
            let _ = host_set_trainer_feature(p, true);
            let _ = host_invoke_trainer_action(p, 0.0);
            let _ = host_invoke_trainer_action_u64(p, 0);
            host_log(0, p);
            host_log(99, p);
            host_notify(p, p, p);
            assert_eq!(host_lookup_rva(p), 0);
            host_draw_overlay_text(0, 0, p, 0xFFFF_FFFF);
        }
        // Null / bogus output pointers & huge capacities
        for bad_out in [0usize, 0x42, 0xFFFF, 0x0000_7FFF_DEAD_BEEF] {
            let k_god = CString::new("god_mode").unwrap();
            assert_eq!(host_get_trainer_feature(k_god.as_ptr(), bad_out as *mut f32), STATUS_INVALID_ARG);
            assert_eq!(host_list_trainer_capabilities(bad_out as *mut u8, 64), needed);
            assert_eq!(host_list_trainer_capabilities(bad_out as *mut u8, usize::MAX), needed);
            assert!(!host_safe_read(0x10000, bad_out as *mut u8, 8));
            assert!(!host_safe_write(0x10000, bad_out as *const u8, 8));
            assert!(!host_get_player_pos(bad_out as *mut f32));
        }
        let mut stack_buf = [0u8; 16];
        assert!(!host_safe_read((&stack_buf as *const u8) as u64, stack_buf.as_mut_ptr(), 0));
        assert!(!host_safe_read((&stack_buf as *const u8) as u64, stack_buf.as_mut_ptr(), usize::MAX));
        assert!(!host_safe_read((&stack_buf as *const u8) as u64, stack_buf.as_mut_ptr(), 1 << 25));
        assert!(!host_safe_write((&mut stack_buf as *mut u8) as u64, stack_buf.as_ptr(), 0));
        assert!(!host_safe_write((&mut stack_buf as *mut u8) as u64, stack_buf.as_ptr(), usize::MAX));
        assert!(!host_safe_write((&mut stack_buf as *mut u8) as u64, stack_buf.as_ptr(), 1 << 25));
        assert_eq!(host_list_trainer_capabilities(stack_buf.as_mut_ptr(), usize::MAX), needed);
        assert_eq!(host_list_trainer_capabilities(stack_buf.as_mut_ptr(), 1 << 24), needed);
        assert!(!host_teleport_player(f32::NAN, 0.0, 0.0));
        assert!(!host_teleport_player(0.0, f32::INFINITY, 0.0));
        assert!(!host_set_time_scale(f32::NAN));
        assert!(!host_set_time_scale(f32::NEG_INFINITY));
        assert!(!host_spawn_vehicle(0, true));
        assert!(!host_spawn_ped(0, 0));
        assert!(!host_give_item(0, 1));
        assert!(!host_equip_wardrobe_item(0, 0));
        assert!(!host_launch_script_by_hash(0));
        host_draw_overlay_rect(0, 0, 0, 10, 0);
        host_draw_overlay_rect(0, 0, -5, -5, 0);

        // Submenu & item registration with null/invalid-UTF-8 titles + hard registry cap enforcement!
        let bad_sub = host_register_submenu(std::ptr::null(), invalid_utf8.as_ptr() as *const c_char);
        assert_ne!(bad_sub, 0);
        assert_eq!(host_register_child_submenu(0, std::ptr::null(), std::ptr::null()), 0);
        assert_eq!(host_register_child_submenu(999_999, std::ptr::null(), std::ptr::null()), 0);
        assert_eq!(host_add_action(999_999, std::ptr::null(), std::ptr::null(), test_action_cb, 0), 0);
        assert_eq!(host_add_toggle(999_999, std::ptr::null(), std::ptr::null(), false, test_toggle_cb, 0), 0);
        assert_eq!(
            host_add_slider(999_999, std::ptr::null(), std::ptr::null(), 0.0, 0.0, 1.0, 0.1, test_slider_cb, 0),
            0
        );
        assert_ne!(host_add_action(bad_sub, std::ptr::null(), invalid_utf8.as_ptr() as *const c_char, test_action_cb, 0), 0);
        assert_ne!(host_add_toggle(bad_sub, invalid_utf8.as_ptr() as *const c_char, std::ptr::null(), true, test_toggle_cb, 0), 0);
        assert_ne!(
            host_add_slider(bad_sub, std::ptr::null(), std::ptr::null(), f32::NEG_INFINITY, 10.0, -10.0, -5.0, test_slider_cb, 0),
            0
        );
        for _ in 0..(MAX_PLUGIN_SUBMENUS + 10) {
            let _ = host_register_submenu(std::ptr::null(), std::ptr::null());
        }
        assert_eq!(
            host_register_submenu(std::ptr::null(), std::ptr::null()),
            0,
            "exceeding MAX_PLUGIN_SUBMENUS must cleanly return 0"
        );

        let _ = drain_notifications();
        let _ = take_plugin_draw_cmds();
        unload_all_plugins();
        assert!(registered_submenus().is_empty());
    }

    #[test]
    fn v420_plugin_sdk_v6_custom_header_and_abi_compat_test() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        unload_all_plugins();
        assert!(plugin_custom_header_override().is_none());

        // 1. Pre-compiled v5 DLL strictly demanding api_version == 5 steps down cleanly on v6 host!
        static NEGOTIATED_V5_VER: AtomicU32 = AtomicU32::new(0);
        static NEGOTIATED_V5_SZ: AtomicU32 = AtomicU32::new(0);
        unsafe extern "C" fn legacy_v5_init(
            api: *const KARMAPluginApi,
            out_info: *mut KARMAPluginInfo,
        ) -> i32 {
            let hdr = unsafe { &*(api as *const [u32; 2]) };
            if hdr[0] != 5 {
                return -1;
            }
            NEGOTIATED_V5_VER.store(hdr[0], Ordering::Relaxed);
            NEGOTIATED_V5_SZ.store(hdr[1], Ordering::Relaxed);
            if !out_info.is_null() {
                unsafe { (*out_info).api_version = 5 };
            }
            0
        }
        let mut info = KARMAPluginInfo::default();
        let rc = invoke_plugin_init_with_compat(legacy_v5_init, &mut info).expect("no panic");
        assert_eq!(rc, 0, "legacy v5 plugin must step down cleanly on v6 host");
        assert_eq!(NEGOTIATED_V5_VER.load(Ordering::Relaxed), 5);
        assert_eq!(NEGOTIATED_V5_SZ.load(Ordering::Relaxed) as usize, KARMA_PLUGIN_API_V5_SIZE);

        // 2. SDK v6 custom header banner callbacks validate path safety, set & clear cleanly!
        let tmp = tempfile::tempdir().expect("tempdir");
        let headers = tmp.path().join("Headers");
        std::fs::create_dir_all(&headers).unwrap();
        let banner_path = headers.join("addon_banner.png");
        std::fs::write(&banner_path, b"\x89PNG\r\n\x1a\n123456").unwrap();
        let prev_dir = {
            let mut g = PLUGIN_STUFF_DIR.lock().unwrap_or_else(|e| e.into_inner());
            g.replace(tmp.path().to_path_buf())
        };

        assert!(!host_set_custom_header_png(std::ptr::null()));
        let bad_ext = CString::new("evil.txt").unwrap();
        assert!(!host_set_custom_header_png(bad_ext.as_ptr()));
        let bad_trav = CString::new("../escape.png").unwrap();
        assert!(!host_set_custom_header_png(bad_trav.as_ptr()));

        let ok_rel = CString::new("addon_banner.png").unwrap();
        let gen0 = plugin_custom_header_gen();
        assert!(host_set_custom_header_png(ok_rel.as_ptr()));
        assert!(plugin_custom_header_gen() > gen0);
        assert_eq!(
            plugin_custom_header_override().as_deref(),
            Some(banner_path.to_string_lossy().as_ref())
        );

        host_clear_custom_header_png();
        assert!(plugin_custom_header_override().is_none());

        // 3. Unloading plugins automatically clears any active plugin header override!
        assert!(host_set_custom_header_png(ok_rel.as_ptr()));
        assert!(plugin_custom_header_override().is_some());
        unload_all_plugins();
        assert!(plugin_custom_header_override().is_none());

        let mut g = PLUGIN_STUFF_DIR.lock().unwrap_or_else(|e| e.into_inner());
        *g = prev_dir;
    }

    #[test]
    fn v429_p0_1_p0_2_p1_16_gravity_scale_drain_and_toggle_reset_tests() {
        // P0-1: Gravity scale normalization (0.02..=3.0, auto-converts legacy >3.0 m/s^2 via /9.8).
        assert_eq!(normalize_plugin_gravity_scale(0.18), Some(0.18));
        assert_eq!(normalize_plugin_gravity_scale(1.0), Some(1.0));
        assert_eq!(normalize_plugin_gravity_scale(0.0), Some(0.02));
        assert!((normalize_plugin_gravity_scale(9.8).unwrap() - 1.0).abs() < 1e-4);
        assert!(normalize_plugin_gravity_scale(-1.0).is_none());
        assert!(normalize_plugin_gravity_scale(99.0).is_none());
        assert!(normalize_plugin_gravity_scale(f32::NAN).is_none());

        // P0-1: Low gravity toggle uses 0.18 scale when ON and 1.0 scale when OFF.
        let k_low = CString::new("low_gravity").unwrap();
        assert!(host_set_trainer_feature(k_low.as_ptr(), true));
        assert!((f32::from_bits(PLUGIN_WORLD_GRAVITY_BITS.load(Ordering::Relaxed)) - 0.18).abs() < 1e-4);
        assert!(host_set_trainer_feature(k_low.as_ptr(), false));
        assert!((f32::from_bits(PLUGIN_WORLD_GRAVITY_BITS.load(Ordering::Relaxed)) - 1.0).abs() < 1e-4);

        // P1-16: `disable_all_chaos` resets registered toggle UI states to false and restores 1.0 scale.
        {
            let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
            reg.items.push(RegisteredItem {
                id: 999_901,
                submenu_id: 999_900,
                label: "Chaos Toggle".to_owned(),
                description: String::new(),
                kind: RegisteredItemKind::Toggle {
                    enabled: true,
                    cb: noop_toggle_cb,
                    user_data: 0,
                },
            });
        }
        let k_dis = CString::new("disable_all_chaos").unwrap();
        assert!(host_invoke_trainer_action(k_dis.as_ptr(), 0.0));
        {
            let mut reg = PLUGIN_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
            let still_on = reg.items.iter().any(|it| {
                it.id == 999_901
                    && matches!(it.kind, RegisteredItemKind::Toggle { enabled: true, .. })
            });
            assert!(!still_on, "disable_all_chaos must reset UI toggle states");
            reg.items.retain(|it| it.id != 999_901);
        }
        assert!((f32::from_bits(PLUGIN_WORLD_GRAVITY_BITS.load(Ordering::Relaxed)) - 1.0).abs() < 1e-4);
    }

    extern "C" fn noop_toggle_cb(_enabled: bool, _ud: usize) {}
}
