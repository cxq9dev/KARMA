//! Cleanroom C-ABI and safe Rust SDK for authoring native `*.dll` plugins for `karma-dx12`.
//!
//! Drop compiled `cdylib` DLLs into `karmaStuff/plugins/` and load/reload them live from
//! `Main Menu -> Plugins`.
//!
//! # Quick Start
//! ```no_run
//! use karma_plugin_sdk::{PluginContext, define_karma_plugin};
//!
//! fn on_init(ctx: PluginContext) -> Result<(), String> {
//!     let menu = ctx
//!         .register_submenu("My Plugin", "Custom native plugin actions")
//!         .ok_or_else(|| "Failed to register submenu".to_owned())?;
//!     menu.on_action("Say Hello", "Show an in-game toast", move || {
//!         ctx.notify("My Plugin", "Hello!", "Native Rust plugin is live.");
//!     });
//!     Ok(())
//! }
//!
//! define_karma_plugin! {
//!     name: "My Plugin",
//!     version: "1.0.0",
//!     author: "Author",
//!     description: "Example native plugin",
//!     init: on_init,
//! }
//! ```

use std::ffi::{CStr, CString, c_char};
use std::mem::{MaybeUninit, size_of};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicPtr, Ordering};

/// Stable C-ABI version expected by `karma-dx12` v4.2.0+ (100% backwards-compatible with v1–v5 DLLs).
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

/// Log severity levels accepted by [`KARMAPluginApi::log`].
pub const LOG_LEVEL_INFO: u32 = 0;
pub const LOG_LEVEL_WARN: u32 = 1;
pub const LOG_LEVEL_ERROR: u32 = 2;

/// Raw C-ABI callback invoked when a plugin menu Action is selected.
pub type ActionCallback = extern "C" fn(user_data: usize);
/// Raw C-ABI callback invoked when a plugin menu Toggle changes state.
pub type ToggleCallback = extern "C" fn(enabled: bool, user_data: usize);
/// Raw C-ABI callback invoked when a plugin menu Slider changes value.
pub type SliderCallback = extern "C" fn(value: f32, user_data: usize);

/// Metadata filled by the plugin inside `karma_plugin_init`.
///
/// All string pointers MUST reference static NUL-terminated UTF-8 strings valid for the lifetime
/// of the loaded plugin DLL.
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

/// Host function table passed by `karma-dx12` to `karma_plugin_init`.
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
    // --- SDK v2 extensions (appended strictly after all 14 v1 fields for 100% v1 ABI compatibility) ---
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
    // --- SDK v3 extensions (appended strictly after all v1+v2 fields for 100% v1/v2 ABI compatibility) ---
    pub launch_script_by_hash: extern "C" fn(script_hash32: u32) -> bool,
    pub set_rainbomizer_traffic: extern "C" fn(enabled: bool) -> bool,
    pub set_rainbomizer_peds: extern "C" fn(enabled: bool) -> bool,
    pub randomize_player_outfit: extern "C" fn() -> bool,
    // --- SDK v4 extensions (appended strictly after all v1+v2+v3 fields for 100% v1-v3 ABI compatibility) ---
    pub set_trainer_feature: extern "C" fn(feature_key: *const c_char, enabled: bool) -> bool,
    pub invoke_trainer_action: extern "C" fn(action_key: *const c_char, arg_f32: f32) -> bool,
    // --- SDK v5 extensions (appended strictly after all v1-v4 fields for 100% v1-v4 ABI compatibility) ---
    pub get_trainer_feature: extern "C" fn(feature_key: *const c_char, out_value: *mut f32) -> i32,
    pub invoke_trainer_action_u64: extern "C" fn(action_key: *const c_char, arg_u64: u64) -> i32,
    pub list_trainer_capabilities: extern "C" fn(out_buf: *mut u8, out_cap: usize) -> usize,
    // --- SDK v6 extensions (appended strictly after all v1-v5 fields for 100% v1-v5 ABI compatibility) ---
    pub set_custom_header_png: extern "C" fn(path_utf8: *const c_char) -> bool,
    pub clear_custom_header_png: extern "C" fn(),
}

/// Safe ergonomic wrapper around the host [`KARMAPluginApi`] table.
#[derive(Clone, Copy)]
pub struct PluginContext {
    api: *const KARMAPluginApi,
}

// SAFETY: Host API callbacks are thread-safe and valid for the lifetime of the loaded plugin.
unsafe impl Send for PluginContext {}
unsafe impl Sync for PluginContext {}

fn to_cstring_lossy(s: &str) -> CString {
    match CString::new(s) {
        Ok(c) => c,
        Err(_) => {
            let cleaned: String = s.chars().filter(|&ch| ch != '\0').collect();
            CString::new(cleaned).unwrap_or_default()
        }
    }
}

impl PluginContext {
    /// Wraps a raw host API pointer after validating non-null, version, and struct size.
    ///
    /// # Safety
    /// `api` must point to a valid [`KARMAPluginApi`] that outlives the plugin's active session.
    pub unsafe fn from_raw(api: *const KARMAPluginApi) -> Option<Self> {
        if api.is_null() {
            return None;
        }
        // SAFETY: Caller guarantees `api` points to a readable `KARMAPluginApi` prefix.
        let hdr = unsafe { &*(api as *const [u32; 2]) };
        let ver = hdr[0];
        let sz = hdr[1] as usize;
        // Accept append-only future host versions up to 64 while rejecting zero / garbage headers.
        if ver == 0 || ver > 64 || sz < KARMA_PLUGIN_API_V1_SIZE {
            return None;
        }
        Some(Self { api })
    }

    /// Returns `true` if the host exposes SDK v2 callbacks (`api_version >= 2` and `struct_size >= V2`).
    #[inline]
    pub fn has_v2(&self) -> bool {
        // SAFETY: Validated non-null header in `from_raw`.
        let hdr = unsafe { &*(self.api as *const [u32; 2]) };
        hdr[0] >= 2 && (hdr[1] as usize) >= KARMA_PLUGIN_API_V2_SIZE
    }

    /// Returns `true` if the host exposes SDK v3 callbacks (`api_version >= 3` and `struct_size >= V3`).
    #[inline]
    pub fn has_v3(&self) -> bool {
        // SAFETY: Validated non-null header in `from_raw`.
        let hdr = unsafe { &*(self.api as *const [u32; 2]) };
        hdr[0] >= 3 && (hdr[1] as usize) >= KARMA_PLUGIN_API_V3_SIZE
    }

    /// Returns `true` if the host exposes SDK v4 callbacks (`api_version >= 4` and `struct_size >= V4`).
    #[inline]
    pub fn has_v4(&self) -> bool {
        // SAFETY: Validated non-null header in `from_raw`.
        let hdr = unsafe { &*(self.api as *const [u32; 2]) };
        hdr[0] >= 4 && (hdr[1] as usize) >= KARMA_PLUGIN_API_V4_SIZE
    }

    /// Returns `true` if the host exposes SDK v5 callbacks (`api_version >= 5` and `struct_size >= V5`).
    #[inline]
    pub fn has_v5(&self) -> bool {
        // SAFETY: Validated non-null header in `from_raw`.
        let hdr = unsafe { &*(self.api as *const [u32; 2]) };
        hdr[0] >= 5 && (hdr[1] as usize) >= KARMA_PLUGIN_API_V5_SIZE
    }

    /// Returns `true` if the host exposes SDK v6 callbacks (`api_version >= 6` and `struct_size >= V6`).
    #[inline]
    pub fn has_v6(&self) -> bool {
        // SAFETY: Validated non-null header in `from_raw`.
        let hdr = unsafe { &*(self.api as *const [u32; 2]) };
        hdr[0] >= 6 && (hdr[1] as usize) >= KARMA_PLUGIN_API_V6_SIZE
    }

    #[inline]
    fn api(&self) -> &KARMAPluginApi {
        // SAFETY: Validated non-null and matching layout in `from_raw`.
        unsafe { &*self.api }
    }

    /// Returns the negotiated plugin API version.
    pub fn api_version(&self) -> u32 {
        // SAFETY: Validated non-null header in `from_raw`.
        unsafe { *(self.api as *const u32) }
    }

    /// Writes a message to `karmaStuff/plugins.log` at the given severity (`0=info, 1=warn, 2=error`).
    pub fn log(&self, level: u32, msg: &str) {
        let c = to_cstring_lossy(msg);
        (self.api().log)(level, c.as_ptr());
    }

    pub fn log_info(&self, msg: &str) {
        self.log(LOG_LEVEL_INFO, msg);
    }

    pub fn log_warn(&self, msg: &str) {
        self.log(LOG_LEVEL_WARN, msg);
    }

    pub fn log_error(&self, msg: &str) {
        self.log(LOG_LEVEL_ERROR, msg);
    }

    /// Displays an in-game KARMA bottom-left feed toast notification.
    pub fn notify(&self, title: &str, subtitle: &str, body: &str) {
        let t = to_cstring_lossy(title);
        let s = to_cstring_lossy(subtitle);
        let b = to_cstring_lossy(body);
        (self.api().notify)(t.as_ptr(), s.as_ptr(), b.as_ptr());
    }

    /// Returns the title image base address (`0` if running in standalone preview mode).
    pub fn game_base(&self) -> u64 {
        (self.api().game_base)()
    }

    /// Looks up a named RVA from `rvas.json`, returning `None` if missing or zero.
    pub fn lookup_rva(&self, key: &str) -> Option<u64> {
        let c = to_cstring_lossy(key);
        let rva = (self.api().lookup_rva)(c.as_ptr());
        (rva != 0).then_some(rva)
    }

    /// Page-validated memory read into `buf`. Returns `false` if any page in the range is unreadable.
    pub fn safe_read_bytes(&self, addr: u64, buf: &mut [u8]) -> bool {
        if addr < 0x10000 || buf.is_empty() {
            return false;
        }
        (self.api().safe_read)(addr, buf.as_mut_ptr(), buf.len())
    }

    /// Page-validated typed memory read (`Copy` POD types).
    pub fn safe_read<T: Copy>(&self, addr: u64) -> Option<T> {
        if addr < 0x10000 || size_of::<T>() == 0 {
            return None;
        }
        let mut val = MaybeUninit::<T>::uninit();
        let ok = (self.api().safe_read)(addr, val.as_mut_ptr().cast::<u8>(), size_of::<T>());
        if ok {
            // SAFETY: `safe_read` initialized all `size_of::<T>()` bytes when returning `true`.
            Some(unsafe { val.assume_init() })
        } else {
            None
        }
    }

    /// Page-validated memory write from `data`. Returns `false` if any page in the range is unwritable.
    pub fn safe_write_bytes(&self, addr: u64, data: &[u8]) -> bool {
        if addr < 0x10000 || data.is_empty() {
            return false;
        }
        (self.api().safe_write)(addr, data.as_ptr(), data.len())
    }

    /// Page-validated typed memory write (`Copy` POD types).
    pub fn safe_write<T: Copy>(&self, addr: u64, val: T) -> bool {
        if addr < 0x10000 || size_of::<T>() == 0 {
            return false;
        }
        let ptr = (&val as *const T).cast::<u8>();
        (self.api().safe_write)(addr, ptr, size_of::<T>())
    }

    /// Returns the live local player ped pointer (`None` when unavailable).
    pub fn local_ped(&self) -> Option<u64> {
        let p = (self.api().local_ped)();
        (p > 0x10000).then_some(p)
    }

    /// Returns the player's current vehicle pointer (`None` when on foot or unavailable).
    pub fn current_vehicle(&self) -> Option<u64> {
        let v = (self.api().current_vehicle)();
        (v > 0x10000).then_some(v)
    }

    /// Reads the player's live world `[x, y, z]` coordinates.
    pub fn player_pos(&self) -> Option<[f32; 3]> {
        let mut xyz = [0.0f32; 3];
        if (self.api().get_player_pos)(xyz.as_mut_ptr()) {
            Some(xyz)
        } else {
            None
        }
    }

    /// Queues a safe main-thread teleport of the local player (and active vehicle) to `[x, y, z]`.
    pub fn teleport_player(&self, pos: [f32; 3]) -> bool {
        (self.api().teleport_player)(pos[0], pos[1], pos[2])
    }

    /// Registers a new submenu under `Main Menu -> Plugins`.
    pub fn register_submenu(&self, title: &str, description: &str) -> Option<MenuHandle> {
        let t = to_cstring_lossy(title);
        let d = to_cstring_lossy(description);
        let id = (self.api().register_submenu)(t.as_ptr(), d.as_ptr());
        (id != 0).then_some(MenuHandle { ctx: *self, id })
    }

    /// SDK v2: Queues a vehicle spawn by 64-bit model hash.
    pub fn spawn_vehicle(&self, hash64: u64, warp_inside: bool) -> bool {
        self.has_v2() && (self.api().spawn_vehicle)(hash64, warp_inside)
    }

    /// SDK v2: Queues a ped spawn by 64-bit model hash (`role: 0=Neutral, 1=Defender, 2=Attacker`).
    pub fn spawn_ped(&self, hash64: u64, role: u8) -> bool {
        self.has_v2() && (self.api().spawn_ped)(hash64, role)
    }

    /// SDK v2: Grants `quantity` of an inventory item by 32-bit hash.
    pub fn give_item(&self, item_hash32: u32, quantity: u32) -> bool {
        self.has_v2() && (self.api().give_item)(item_hash32, quantity)
    }

    /// SDK v2: Equips a MetaPed clothing/hair/accessory item (`var_hash32 = 0` for default).
    pub fn equip_wardrobe_item(&self, item_hash32: u32, var_hash32: u32) -> bool {
        self.has_v2() && (self.api().equip_wardrobe_item)(item_hash32, var_hash32)
    }

    /// SDK v2: Forces world weather ID (optionally locked).
    pub fn set_weather(&self, weather_id: i32, lock: bool) -> bool {
        self.has_v2() && (self.api().set_weather)(weather_id, lock)
    }

    /// SDK v2: Sets live world clock `(hour, minute, second)`.
    pub fn set_time(&self, hour: i32, minute: i32, second: i32) -> bool {
        self.has_v2() && (self.api().set_time)(hour, minute, second)
    }

    /// SDK v2: Sets live native world time scale (`0.10..=2.00`, Slow-Mo & Fast-Mo).
    pub fn set_time_scale(&self, scale: f32) -> bool {
        self.has_v2() && (self.api().set_time_scale)(scale)
    }

    /// SDK v2: Queues a custom 2D HUD filled rectangle (`rgba` packed `0xRRGGBBAA`) for this frame.
    pub fn draw_overlay_rect(&self, x: i32, y: i32, w: i32, h: i32, rgba: u32) {
        if self.has_v2() {
            (self.api().draw_overlay_rect)(x, y, w, h, rgba);
        }
    }

    /// SDK v2: Queues a custom 2D HUD text label (`rgba` packed `0xRRGGBBAA`) for this frame.
    pub fn draw_overlay_text(&self, x: i32, y: i32, text: &str, rgba: u32) {
        if self.has_v2() {
            let c = to_cstring_lossy(text);
            (self.api().draw_overlay_text)(x, y, c.as_ptr(), rgba);
        }
    }

    /// SDK v3: Requests and starts an engine script asynchronously by 32-bit name hash.
    pub fn launch_script_by_hash(&self, script_hash32: u32) -> bool {
        self.has_v3() && script_hash32 != 0 && (self.api().launch_script_by_hash)(script_hash32)
    }

    /// SDK v3: Enables or disables ambient traffic vehicle Rainbomizer randomization.
    pub fn set_rainbomizer_traffic(&self, enabled: bool) -> bool {
        self.has_v3() && (self.api().set_rainbomizer_traffic)(enabled)
    }

    /// SDK v3: Enables or disables ambient pedestrian & driver Rainbomizer randomization.
    pub fn set_rainbomizer_peds(&self, enabled: bool) -> bool {
        self.has_v3() && (self.api().set_rainbomizer_peds)(enabled)
    }

    /// SDK v3: Randomizes the local player ped's outfit variation cleanly on the main thread.
    pub fn randomize_player_outfit(&self) -> bool {
        self.has_v3() && (self.api().randomize_player_outfit)()
    }

    /// SDK v4: Toggles a named host trainer/chaos feature loop (e.g. `"super_jump"`, `"gravity_gun"`, `"horn_boost"`).
    pub fn set_trainer_feature(&self, feature_key: &str, enabled: bool) -> bool {
        if !self.has_v4() || feature_key.is_empty() {
            return false;
        }
        let key = to_cstring_lossy(feature_key);
        (self.api().set_trainer_feature)(key.as_ptr(), enabled)
    }

    /// SDK v4: Invokes a named one-shot host trainer/chaos action with an optional finite float parameter.
    pub fn invoke_trainer_action(&self, action_key: &str, arg_f32: f32) -> bool {
        if !self.has_v4() || action_key.is_empty() || !arg_f32.is_finite() {
            return false;
        }
        let key = to_cstring_lossy(action_key);
        (self.api().invoke_trainer_action)(key.as_ptr(), arg_f32)
    }

    /// SDK v5: Queries the live state of a named trainer toggle (`0.0` / `1.0`) or numeric feature.
    ///
    /// Returns `Ok(value)` on [`STATUS_APPLIED`] (`0`), or `Err(status_code)` (`STATUS_UNSUPPORTED`,
    /// `STATUS_UNAVAILABLE`, `STATUS_DISABLED_IN_ONLINE_MODE`, `STATUS_INVALID_ARG`).
    pub fn get_trainer_feature(&self, feature_key: &str) -> Result<f32, i32> {
        if !self.has_v5() {
            return Err(STATUS_UNSUPPORTED);
        }
        if feature_key.is_empty() {
            return Err(STATUS_INVALID_ARG);
        }
        let key = to_cstring_lossy(feature_key);
        let mut value = 0.0f32;
        let rc = (self.api().get_trainer_feature)(key.as_ptr(), &mut value as *mut f32);
        if rc == STATUS_APPLIED {
            Ok(value)
        } else {
            Err(rc)
        }
    }

    /// SDK v5: Dispatches a named host trainer action with a lossless 64-bit `u64` argument
    /// (e.g. `"change_player_model"` with exact 64-bit ped model hash, `"restore_original_character"`,
    /// `"repair_vehicle"`, `"clean_vehicle"`, `"flip_vehicle"`, `"heal"`, `"clear_wanted"`,
    /// `"tp_waypoint"`, `"toggle_siren"`, `"spawn_last_vehicle"`, plus all v4 actions).
    ///
    /// Returns a documented `STATUS_*` code (`0 = Applied`, `1 = Queued`, `-1 = Unsupported`,
    /// `-2 = Unavailable`, `-3 = DisabledInOnlineMode`, `-4 = InvalidArg`).
    pub fn invoke_trainer_action_u64(&self, action_key: &str, arg_u64: u64) -> i32 {
        if !self.has_v5() {
            return STATUS_UNSUPPORTED;
        }
        if action_key.is_empty() {
            return STATUS_INVALID_ARG;
        }
        let key = to_cstring_lossy(action_key);
        (self.api().invoke_trainer_action_u64)(key.as_ptr(), arg_u64)
    }

    /// SDK v5: Returns a machine-readable UTF-8 JSON catalog describing every supported trainer
    /// feature and action (id, kind, arg_type, min/max, available_in_mode, and active build mode).
    /// Returns `"{}"` on hosts older than SDK v5.
    pub fn list_trainer_capabilities(&self) -> String {
        if !self.has_v5() {
            return "{}".to_owned();
        }
        let needed = (self.api().list_trainer_capabilities)(std::ptr::null_mut(), 0);
        if needed == 0 {
            return "{}".to_owned();
        }
        let cap = needed.saturating_add(1).min(1024 * 1024);
        let mut buf = vec![0u8; cap];
        let total = (self.api().list_trainer_capabilities)(buf.as_mut_ptr(), buf.len());
        let len = total.min(buf.len().saturating_sub(1));
        buf.truncate(len);
        String::from_utf8(buf).unwrap_or_else(|_| "{}".to_owned())
    }

    /// SDK v6: Registers a custom header banner image (`.png` / `.jpg` / `.jpeg` inside
    /// `karmaStuff/Headers/` or an absolute path). Returns `false` on hosts older than SDK v6
    /// or when the path is invalid/missing.
    pub fn set_custom_header_png(&self, path: &str) -> bool {
        if !self.has_v6() || path.is_empty() {
            return false;
        }
        let c = to_cstring_lossy(path);
        (self.api().set_custom_header_png)(c.as_ptr())
    }

    /// SDK v6: Clears any plugin-supplied custom header banner and restores the user's configured
    /// or default menu header.
    pub fn clear_custom_header_png(&self) {
        if self.has_v6() {
            (self.api().clear_custom_header_png)();
        }
    }
}

/// Safe handle to a submenu registered under `Main Menu -> Plugins`.
#[derive(Clone, Copy)]
pub struct MenuHandle {
    ctx: PluginContext,
    id: u32,
}

impl MenuHandle {
    pub fn id(&self) -> u32 {
        self.id
    }

    /// SDK v2: Registers a nested child submenu inside this submenu.
    pub fn register_child_submenu(&self, title: &str, description: &str) -> Option<MenuHandle> {
        if !self.ctx.has_v2() {
            return None;
        }
        let t = to_cstring_lossy(title);
        let d = to_cstring_lossy(description);
        let id = (self.ctx.api().register_child_submenu)(self.id, t.as_ptr(), d.as_ptr());
        (id != 0).then_some(MenuHandle { ctx: self.ctx, id })
    }

    /// Adds a raw C-ABI Action item to this submenu.
    pub fn add_action(
        &self,
        label: &str,
        description: &str,
        cb: ActionCallback,
        user_data: usize,
    ) -> u32 {
        let l = to_cstring_lossy(label);
        let d = to_cstring_lossy(description);
        (self.ctx.api().add_action)(self.id, l.as_ptr(), d.as_ptr(), cb, user_data)
    }

    /// Adds a raw C-ABI Toggle item to this submenu.
    pub fn add_toggle(
        &self,
        label: &str,
        description: &str,
        initial: bool,
        cb: ToggleCallback,
        user_data: usize,
    ) -> u32 {
        let l = to_cstring_lossy(label);
        let d = to_cstring_lossy(description);
        (self.ctx.api().add_toggle)(self.id, l.as_ptr(), d.as_ptr(), initial, cb, user_data)
    }

    /// Adds a raw C-ABI Slider item to this submenu.
    #[allow(clippy::too_many_arguments)]
    pub fn add_slider(
        &self,
        label: &str,
        description: &str,
        initial: f32,
        min: f32,
        max: f32,
        step: f32,
        cb: SliderCallback,
        user_data: usize,
    ) -> u32 {
        let l = to_cstring_lossy(label);
        let d = to_cstring_lossy(description);
        (self.ctx.api().add_slider)(
            self.id,
            l.as_ptr(),
            d.as_ptr(),
            initial,
            min,
            max,
            step,
            cb,
            user_data,
        )
    }

    /// Ergonomic closure-based Action item (automatically freed & panic-guarded on unload).
    pub fn on_action<F>(&self, label: &str, description: &str, f: F) -> u32
    where
        F: Fn() + Send + Sync + 'static,
    {
        let raw = __private::register_action_closure(f);
        self.add_action(label, description, __private::action_trampoline, raw)
    }

    /// Ergonomic closure-based Toggle item (automatically freed & panic-guarded on unload).
    pub fn on_toggle<F>(&self, label: &str, description: &str, initial: bool, f: F) -> u32
    where
        F: Fn(bool) + Send + Sync + 'static,
    {
        let raw = __private::register_toggle_closure(f);
        self.add_toggle(label, description, initial, __private::toggle_trampoline, raw)
    }

    /// Ergonomic closure-based Slider item (automatically freed & panic-guarded on unload).
    #[allow(clippy::too_many_arguments)]
    pub fn on_slider<F>(
        &self,
        label: &str,
        description: &str,
        initial: f32,
        min: f32,
        max: f32,
        step: f32,
        f: F,
    ) -> u32
    where
        F: Fn(f32) + Send + Sync + 'static,
    {
        let raw = __private::register_slider_closure(f);
        self.add_slider(
            label,
            description,
            initial,
            min,
            max,
            step,
            __private::slider_trampoline,
            raw,
        )
    }
}

/// Internal runtime support used by [`define_karma_plugin!`] and closure callbacks.
#[doc(hidden)]
pub mod __private {
    use super::*;

    type DynAction = Box<dyn Fn() + Send + Sync>;
    type DynToggle = Box<dyn Fn(bool) + Send + Sync>;
    type DynSlider = Box<dyn Fn(f32) + Send + Sync>;

    enum StoredCallback {
        Action(*mut DynAction),
        Toggle(*mut DynToggle),
        Slider(*mut DynSlider),
    }

    // SAFETY: Raw pointers belong exclusively to this plugin's callback arena and are freed only
    // after the host unregisters all plugin menu items during shutdown.
    unsafe impl Send for StoredCallback {}

    impl Drop for StoredCallback {
        fn drop(&mut self) {
            // SAFETY: Each pointer was created by `Box::into_raw(Box::new(...))` once.
            unsafe {
                match *self {
                    Self::Action(p) => drop(Box::from_raw(p)),
                    Self::Toggle(p) => drop(Box::from_raw(p)),
                    Self::Slider(p) => drop(Box::from_raw(p)),
                }
            }
        }
    }

    static ACTIVE_API: AtomicPtr<KARMAPluginApi> = AtomicPtr::new(std::ptr::null_mut());
    static CALLBACK_ARENA: Mutex<Vec<StoredCallback>> = Mutex::new(Vec::new());

    pub fn active_context() -> Option<PluginContext> {
        let p = ACTIVE_API.load(Ordering::Acquire);
        // SAFETY: Stored by `init_entry` after validation; cleared in `shutdown_entry`.
        unsafe { PluginContext::from_raw(p) }
    }

    pub fn register_action_closure<F>(f: F) -> usize
    where
        F: Fn() + Send + Sync + 'static,
    {
        let boxed: Box<DynAction> = Box::new(Box::new(f));
        let ptr = Box::into_raw(boxed);
        CALLBACK_ARENA
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(StoredCallback::Action(ptr));
        ptr as usize
    }

    pub fn register_toggle_closure<F>(f: F) -> usize
    where
        F: Fn(bool) + Send + Sync + 'static,
    {
        let boxed: Box<DynToggle> = Box::new(Box::new(f));
        let ptr = Box::into_raw(boxed);
        CALLBACK_ARENA
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(StoredCallback::Toggle(ptr));
        ptr as usize
    }

    pub fn register_slider_closure<F>(f: F) -> usize
    where
        F: Fn(f32) + Send + Sync + 'static,
    {
        let boxed: Box<DynSlider> = Box::new(Box::new(f));
        let ptr = Box::into_raw(boxed);
        CALLBACK_ARENA
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(StoredCallback::Slider(ptr));
        ptr as usize
    }

    pub extern "C" fn action_trampoline(user_data: usize) {
        if user_data == 0 {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: Valid pointer registered in `CALLBACK_ARENA` until plugin shutdown.
            let cb = unsafe { &*(user_data as *const DynAction) };
            cb();
        }));
    }

    pub extern "C" fn toggle_trampoline(enabled: bool, user_data: usize) {
        if user_data == 0 {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: Valid pointer registered in `CALLBACK_ARENA` until plugin shutdown.
            let cb = unsafe { &*(user_data as *const DynToggle) };
            cb(enabled);
        }));
    }

    pub extern "C" fn slider_trampoline(value: f32, user_data: usize) {
        if user_data == 0 {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: Valid pointer registered in `CALLBACK_ARENA` until plugin shutdown.
            let cb = unsafe { &*(user_data as *const DynSlider) };
            cb(value);
        }));
    }

    /// Entry helper invoked by [`define_karma_plugin!`].
    ///
    /// # Safety
    /// Called across the C-ABI boundary by the `karma-dx12` plugin loader.
    pub unsafe fn init_entry(
        api: *const KARMAPluginApi,
        out_info: *mut KARMAPluginInfo,
        name: &'static CStr,
        version: &'static CStr,
        author: &'static CStr,
        description: &'static CStr,
        init_fn: fn(PluginContext) -> Result<(), String>,
    ) -> i32 {
        let Some(ctx) = (unsafe { PluginContext::from_raw(api) }) else {
            return -1;
        };
        if !out_info.is_null() {
            // SAFETY: Host provides a writable `KARMAPluginInfo` pointer.
            unsafe {
                *out_info = KARMAPluginInfo {
                    api_version: KARMA_PLUGIN_API_VERSION,
                    name: name.as_ptr(),
                    version: version.as_ptr(),
                    author: author.as_ptr(),
                    description: description.as_ptr(),
                };
            }
        }
        ACTIVE_API.store(api as *mut KARMAPluginApi, Ordering::Release);
        match catch_unwind(AssertUnwindSafe(|| init_fn(ctx))) {
            Ok(Ok(())) => 0,
            Ok(Err(err)) => {
                ctx.log_error(&format!("Plugin init failed: {err}"));
                ACTIVE_API.store(std::ptr::null_mut(), Ordering::Release);
                CALLBACK_ARENA
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clear();
                -2
            }
            Err(_) => {
                ctx.log_error("Plugin init panicked");
                ACTIVE_API.store(std::ptr::null_mut(), Ordering::Release);
                CALLBACK_ARENA
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clear();
                -3
            }
        }
    }

    pub fn tick_entry(tick_fn: Option<fn(PluginContext)>) {
        if let (Some(f), Some(ctx)) = (tick_fn, active_context()) {
            let _ = catch_unwind(AssertUnwindSafe(|| f(ctx)));
        }
    }

    pub fn shutdown_entry(shutdown_fn: Option<fn(PluginContext)>) {
        if let (Some(f), Some(ctx)) = (shutdown_fn, active_context()) {
            let _ = catch_unwind(AssertUnwindSafe(|| f(ctx)));
        }
        ACTIVE_API.store(std::ptr::null_mut(), Ordering::Release);
        CALLBACK_ARENA
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

/// Declares the C-ABI entry points (`karma_plugin_init`, `karma_plugin_tick`,
/// `karma_plugin_shutdown`) for a native `karma-dx12` plugin with zero manual FFI boilerplate.
#[macro_export]
macro_rules! define_karma_plugin {
    (
        name: $name:literal,
        version: $version:literal,
        author: $author:literal,
        description: $description:literal,
        init: $init:path $(,)?
    ) => {
        $crate::define_karma_plugin! {
            name: $name,
            version: $version,
            author: $author,
            description: $description,
            init: $init,
            tick: None,
            shutdown: None,
        }
    };
    (
        name: $name:literal,
        version: $version:literal,
        author: $author:literal,
        description: $description:literal,
        init: $init:path,
        tick: $tick:path $(,)?
    ) => {
        $crate::define_karma_plugin! {
            name: $name,
            version: $version,
            author: $author,
            description: $description,
            init: $init,
            tick: Some($tick),
            shutdown: None,
        }
    };
    (
        name: $name:literal,
        version: $version:literal,
        author: $author:literal,
        description: $description:literal,
        init: $init:path,
        shutdown: $shutdown:path $(,)?
    ) => {
        $crate::define_karma_plugin! {
            name: $name,
            version: $version,
            author: $author,
            description: $description,
            init: $init,
            tick: None,
            shutdown: Some($shutdown),
        }
    };
    (
        name: $name:literal,
        version: $version:literal,
        author: $author:literal,
        description: $description:literal,
        init: $init:path,
        tick: $tick:expr,
        shutdown: $shutdown:expr $(,)?
    ) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn karma_plugin_init(
            api: *const $crate::KARMAPluginApi,
            out_info: *mut $crate::KARMAPluginInfo,
        ) -> i32 {
            const NAME: &::std::ffi::CStr =
                match ::std::ffi::CStr::from_bytes_with_nul(concat!($name, "\0").as_bytes()) {
                    Ok(s) => s,
                    Err(_) => panic!("plugin name must not contain interior NUL bytes"),
                };
            const VERSION: &::std::ffi::CStr =
                match ::std::ffi::CStr::from_bytes_with_nul(concat!($version, "\0").as_bytes()) {
                    Ok(s) => s,
                    Err(_) => panic!("plugin version must not contain interior NUL bytes"),
                };
            const AUTHOR: &::std::ffi::CStr =
                match ::std::ffi::CStr::from_bytes_with_nul(concat!($author, "\0").as_bytes()) {
                    Ok(s) => s,
                    Err(_) => panic!("plugin author must not contain interior NUL bytes"),
                };
            const DESCRIPTION: &::std::ffi::CStr =
                match ::std::ffi::CStr::from_bytes_with_nul(concat!($description, "\0").as_bytes())
                {
                    Ok(s) => s,
                    Err(_) => panic!("plugin description must not contain interior NUL bytes"),
                };
            // SAFETY: Validated inside `init_entry`.
            unsafe {
                $crate::__private::init_entry(
                    api,
                    out_info,
                    NAME,
                    VERSION,
                    AUTHOR,
                    DESCRIPTION,
                    $init,
                )
            }
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn karma_plugin_tick() {
            $crate::__private::tick_entry($tick);
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn karma_plugin_shutdown() {
            $crate::__private::shutdown_entry($shutdown);
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU32};

    static LOGS: AtomicU32 = AtomicU32::new(0);
    static NOTIFIES: AtomicU32 = AtomicU32::new(0);
    static TELEPORTS: AtomicU32 = AtomicU32::new(0);
    static ACTIONS: AtomicU32 = AtomicU32::new(0);
    static TOGGLE_STATE: AtomicBool = AtomicBool::new(false);
    static SLIDER_VAL_BITS: AtomicU32 = AtomicU32::new(0);

    extern "C" fn mock_log(_level: u32, _msg: *const c_char) {
        LOGS.fetch_add(1, Ordering::Relaxed);
    }
    extern "C" fn mock_notify(_t: *const c_char, _s: *const c_char, _b: *const c_char) {
        NOTIFIES.fetch_add(1, Ordering::Relaxed);
    }
    extern "C" fn mock_game_base() -> u64 {
        0x14000_0000
    }
    extern "C" fn mock_lookup_rva(key: *const c_char) -> u64 {
        if key.is_null() {
            return 0;
        }
        let s = unsafe { CStr::from_ptr(key) }.to_str().unwrap_or("");
        if s == "local_player_ped" { 0x1234 } else { 0 }
    }
    extern "C" fn mock_safe_read(addr: u64, dst: *mut u8, len: usize) -> bool {
        if addr < 0x10000 || dst.is_null() || len == 0 {
            return false;
        }
        unsafe { std::ptr::copy_nonoverlapping(addr as *const u8, dst, len) };
        true
    }
    extern "C" fn mock_safe_write(addr: u64, src: *const u8, len: usize) -> bool {
        if addr < 0x10000 || src.is_null() || len == 0 {
            return false;
        }
        unsafe { std::ptr::copy_nonoverlapping(src, addr as *mut u8, len) };
        true
    }
    extern "C" fn mock_local_ped() -> u64 {
        0x2000_0000
    }
    extern "C" fn mock_current_vehicle() -> u64 {
        0
    }
    extern "C" fn mock_get_player_pos(out_xyz: *mut f32) -> bool {
        if out_xyz.is_null() {
            return false;
        }
        unsafe {
            *out_xyz.add(0) = 10.0;
            *out_xyz.add(1) = 20.0;
            *out_xyz.add(2) = 30.0;
        }
        true
    }
    extern "C" fn mock_teleport_player(_x: f32, _y: f32, _z: f32) -> bool {
        TELEPORTS.fetch_add(1, Ordering::Relaxed);
        true
    }
    extern "C" fn mock_register_submenu(_t: *const c_char, _d: *const c_char) -> u32 {
        7
    }
    extern "C" fn mock_add_action(
        _sub: u32,
        _l: *const c_char,
        _d: *const c_char,
        cb: ActionCallback,
        ud: usize,
    ) -> u32 {
        cb(ud);
        101
    }
    extern "C" fn mock_add_toggle(
        _sub: u32,
        _l: *const c_char,
        _d: *const c_char,
        initial: bool,
        cb: ToggleCallback,
        ud: usize,
    ) -> u32 {
        cb(!initial, ud);
        102
    }
    extern "C" fn mock_add_slider(
        _sub: u32,
        _l: *const c_char,
        _d: *const c_char,
        initial: f32,
        _min: f32,
        _max: f32,
        step: f32,
        cb: SliderCallback,
        ud: usize,
    ) -> u32 {
        cb(initial + step, ud);
        103
    }
    extern "C" fn mock_register_child_submenu(
        _parent: u32,
        _t: *const c_char,
        _d: *const c_char,
    ) -> u32 {
        8
    }
    extern "C" fn mock_spawn_vehicle(_h: u64, _w: bool) -> bool {
        true
    }
    extern "C" fn mock_spawn_ped(_h: u64, _r: u8) -> bool {
        true
    }
    extern "C" fn mock_give_item(_h: u32, _q: u32) -> bool {
        true
    }
    extern "C" fn mock_equip_wardrobe(_h: u32, _v: u32) -> bool {
        true
    }
    extern "C" fn mock_set_weather(_w: i32, _l: bool) -> bool {
        true
    }
    extern "C" fn mock_set_time(_h: i32, _m: i32, _s: i32) -> bool {
        true
    }
    extern "C" fn mock_set_time_scale(_s: f32) -> bool {
        true
    }
    extern "C" fn mock_draw_rect(_x: i32, _y: i32, _w: i32, _h: i32, _rgba: u32) {}
    extern "C" fn mock_draw_text(_x: i32, _y: i32, _t: *const c_char, _rgba: u32) {}

    static LAST_SCRIPT_HASH: AtomicU32 = AtomicU32::new(0);
    static RAINBO_TRAFFIC: AtomicBool = AtomicBool::new(false);
    static RAINBO_PEDS: AtomicBool = AtomicBool::new(false);
    static OUTFIT_RANDOMIZES: AtomicU32 = AtomicU32::new(0);
    static FEATURE_CALLS: AtomicU32 = AtomicU32::new(0);
    static ACTION_CALLS: AtomicU32 = AtomicU32::new(0);
    static LAST_ACTION_ARG_BITS: AtomicU32 = AtomicU32::new(0);
    static LAST_ACTION_U64: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    const MOCK_CAPS_JSON: &str =
        r#"{"api_version":5,"mode":"both","features":[{"id":"god_mode","kind":"toggle"}],"actions":[{"id":"change_player_model","kind":"action","arg_type":"u64_hash"}]}"#;

    extern "C" fn mock_get_trainer_feature(
        feature_key: *const c_char,
        out_value: *mut f32,
    ) -> i32 {
        if feature_key.is_null() || out_value.is_null() {
            return STATUS_INVALID_ARG;
        }
        let s = unsafe { CStr::from_ptr(feature_key) }.to_str().unwrap_or("");
        match s {
            "god_mode" => {
                unsafe { *out_value = 1.0 };
                STATUS_APPLIED
            }
            "lod_scale" => {
                unsafe { *out_value = 1.5 };
                STATUS_APPLIED
            }
            "" => STATUS_INVALID_ARG,
            _ => STATUS_UNSUPPORTED,
        }
    }

    extern "C" fn mock_invoke_trainer_action_u64(
        action_key: *const c_char,
        arg_u64: u64,
    ) -> i32 {
        if action_key.is_null() {
            return STATUS_INVALID_ARG;
        }
        let s = unsafe { CStr::from_ptr(action_key) }.to_str().unwrap_or("");
        match s {
            "change_player_model" => {
                if arg_u64 == 0 {
                    return STATUS_INVALID_ARG;
                }
                LAST_ACTION_U64.store(arg_u64, Ordering::Relaxed);
                STATUS_QUEUED
            }
            "heal" => STATUS_QUEUED,
            "toggle_siren" => STATUS_APPLIED,
            "" => STATUS_INVALID_ARG,
            _ => STATUS_UNSUPPORTED,
        }
    }

    extern "C" fn mock_list_trainer_capabilities(out_buf: *mut u8, out_cap: usize) -> usize {
        let bytes = MOCK_CAPS_JSON.as_bytes();
        if !out_buf.is_null() && out_cap > 0 {
            let n = bytes.len().min(out_cap - 1);
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, n);
                *out_buf.add(n) = 0;
            }
        }
        bytes.len()
    }

    extern "C" fn mock_launch_script_by_hash(hash32: u32) -> bool {
        if hash32 == 0 {
            return false;
        }
        LAST_SCRIPT_HASH.store(hash32, Ordering::Relaxed);
        true
    }
    extern "C" fn mock_set_rainbo_traffic(enabled: bool) -> bool {
        RAINBO_TRAFFIC.store(enabled, Ordering::Relaxed);
        true
    }
    extern "C" fn mock_set_rainbo_peds(enabled: bool) -> bool {
        RAINBO_PEDS.store(enabled, Ordering::Relaxed);
        true
    }
    extern "C" fn mock_randomize_player_outfit() -> bool {
        OUTFIT_RANDOMIZES.fetch_add(1, Ordering::Relaxed);
        true
    }
    extern "C" fn mock_set_trainer_feature(feature_key: *const c_char, _enabled: bool) -> bool {
        if feature_key.is_null() {
            return false;
        }
        let s = unsafe { CStr::from_ptr(feature_key) }.to_str().unwrap_or("");
        if s.is_empty() {
            return false;
        }
        FEATURE_CALLS.fetch_add(1, Ordering::Relaxed);
        true
    }
    extern "C" fn mock_invoke_trainer_action(action_key: *const c_char, arg_f32: f32) -> bool {
        if action_key.is_null() || !arg_f32.is_finite() {
            return false;
        }
        let s = unsafe { CStr::from_ptr(action_key) }.to_str().unwrap_or("");
        if s.is_empty() {
            return false;
        }
        LAST_ACTION_ARG_BITS.store(arg_f32.to_bits(), Ordering::Relaxed);
        ACTION_CALLS.fetch_add(1, Ordering::Relaxed);
        true
    }

    static CUSTOM_HEADER_SET_CALLS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    static CUSTOM_HEADER_CLEAR_CALLS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);

    extern "C" fn mock_set_custom_header_png(path_utf8: *const c_char) -> bool {
        if path_utf8.is_null() {
            return false;
        }
        let s = unsafe { CStr::from_ptr(path_utf8) }.to_str().unwrap_or("");
        if s.is_empty() {
            return false;
        }
        CUSTOM_HEADER_SET_CALLS.fetch_add(1, Ordering::Relaxed);
        true
    }
    extern "C" fn mock_clear_custom_header_png() {
        CUSTOM_HEADER_CLEAR_CALLS.fetch_add(1, Ordering::Relaxed);
    }

    fn make_mock_api(version: u32, struct_size: u32) -> KARMAPluginApi {
        KARMAPluginApi {
            api_version: version,
            struct_size,
            log: mock_log,
            notify: mock_notify,
            game_base: mock_game_base,
            lookup_rva: mock_lookup_rva,
            safe_read: mock_safe_read,
            safe_write: mock_safe_write,
            local_ped: mock_local_ped,
            current_vehicle: mock_current_vehicle,
            get_player_pos: mock_get_player_pos,
            teleport_player: mock_teleport_player,
            register_submenu: mock_register_submenu,
            add_action: mock_add_action,
            add_toggle: mock_add_toggle,
            add_slider: mock_add_slider,
            register_child_submenu: mock_register_child_submenu,
            spawn_vehicle: mock_spawn_vehicle,
            spawn_ped: mock_spawn_ped,
            give_item: mock_give_item,
            equip_wardrobe_item: mock_equip_wardrobe,
            set_weather: mock_set_weather,
            set_time: mock_set_time,
            set_time_scale: mock_set_time_scale,
            draw_overlay_rect: mock_draw_rect,
            draw_overlay_text: mock_draw_text,
            launch_script_by_hash: mock_launch_script_by_hash,
            set_rainbomizer_traffic: mock_set_rainbo_traffic,
            set_rainbomizer_peds: mock_set_rainbo_peds,
            randomize_player_outfit: mock_randomize_player_outfit,
            set_trainer_feature: mock_set_trainer_feature,
            invoke_trainer_action: mock_invoke_trainer_action,
            get_trainer_feature: mock_get_trainer_feature,
            invoke_trainer_action_u64: mock_invoke_trainer_action_u64,
            list_trainer_capabilities: mock_list_trainer_capabilities,
            set_custom_header_png: mock_set_custom_header_png,
            clear_custom_header_png: mock_clear_custom_header_png,
        }
    }

    static SDK_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn sdk_abi_layout_and_context_roundtrip() {
        let _lock = SDK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(KARMA_PLUGIN_API_VERSION, 6);
        assert_eq!(SDK_ABI_VERSION, 6);
        assert_eq!(
            size_of::<KARMAPluginInfo>(),
            size_of::<u64>() * 5 // u32 + 4B pad + 4 pointers on x64
        );
        assert_eq!(
            KARMA_PLUGIN_API_V1_SIZE,
            size_of::<u32>() * 2 + size_of::<usize>() * 14
        );
        assert_eq!(
            KARMA_PLUGIN_API_V2_SIZE,
            size_of::<u32>() * 2 + size_of::<usize>() * 24
        );
        assert_eq!(
            KARMA_PLUGIN_API_V3_SIZE,
            size_of::<u32>() * 2 + size_of::<usize>() * 28
        );
        assert_eq!(
            KARMA_PLUGIN_API_V4_SIZE,
            size_of::<u32>() * 2 + size_of::<usize>() * 30
        );
        assert_eq!(
            KARMA_PLUGIN_API_V5_SIZE,
            size_of::<u32>() * 2 + size_of::<usize>() * 33
        );
        assert_eq!(
            KARMA_PLUGIN_API_V6_SIZE,
            size_of::<u32>() * 2 + size_of::<usize>() * 35
        );
        assert_eq!(size_of::<KARMAPluginApi>(), KARMA_PLUGIN_API_V6_SIZE);

        let api = make_mock_api(KARMA_PLUGIN_API_VERSION, size_of::<KARMAPluginApi>() as u32);

        // Version mismatch & null must be rejected cleanly
        assert!(unsafe { PluginContext::from_raw(std::ptr::null()) }.is_none());
        let mut bad_api = api;
        bad_api.api_version = 99;
        assert!(unsafe { PluginContext::from_raw(&bad_api) }.is_none());

        let ctx = unsafe { PluginContext::from_raw(&api) }.expect("valid ctx");
        assert_eq!(ctx.api_version(), 6);
        assert!(ctx.has_v2());
        assert!(ctx.has_v3());
        assert!(ctx.has_v4());
        assert!(ctx.has_v5());
        assert!(ctx.has_v6());
        let prev_hdr_set = CUSTOM_HEADER_SET_CALLS.load(Ordering::Relaxed);
        let prev_hdr_clr = CUSTOM_HEADER_CLEAR_CALLS.load(Ordering::Relaxed);
        assert!(ctx.set_custom_header_png("community_banner.png"));
        assert!(!ctx.set_custom_header_png(""));
        assert_eq!(CUSTOM_HEADER_SET_CALLS.load(Ordering::Relaxed), prev_hdr_set + 1);
        ctx.clear_custom_header_png();
        assert_eq!(CUSTOM_HEADER_CLEAR_CALLS.load(Ordering::Relaxed), prev_hdr_clr + 1);
        assert_eq!(ctx.get_trainer_feature("god_mode"), Ok(1.0));
        assert_eq!(ctx.get_trainer_feature("lod_scale"), Ok(1.5));
        assert_eq!(ctx.get_trainer_feature(""), Err(STATUS_INVALID_ARG));
        assert_eq!(ctx.get_trainer_feature("nope"), Err(STATUS_UNSUPPORTED));
        assert_eq!(
            ctx.invoke_trainer_action_u64("change_player_model", 0xDEADBEEF_CAFEBABEu64),
            STATUS_QUEUED
        );
        assert_eq!(
            LAST_ACTION_U64.load(Ordering::Relaxed),
            0xDEADBEEF_CAFEBABEu64
        );
        assert_eq!(
            ctx.invoke_trainer_action_u64("change_player_model", 0),
            STATUS_INVALID_ARG
        );
        assert_eq!(ctx.invoke_trainer_action_u64("toggle_siren", 0), STATUS_APPLIED);
        assert_eq!(ctx.invoke_trainer_action_u64("unknown_act", 0), STATUS_UNSUPPORTED);
        assert_eq!(ctx.list_trainer_capabilities(), MOCK_CAPS_JSON);
        assert!(ctx.set_time_scale(0.5));
        assert!(ctx.set_time(12, 0, 0));
        assert!(ctx.set_weather(0, false));
        assert!(ctx.spawn_vehicle(0x1111, true));
        assert!(ctx.spawn_ped(0x2222, 1));
        assert!(ctx.give_item(0x3333, 5));
        assert!(ctx.equip_wardrobe_item(0x4444, 0));
        ctx.draw_overlay_rect(10, 10, 100, 24, 0x101010D0);
        ctx.draw_overlay_text(14, 14, "SDK v4", 0xFFFFFFFF);
        assert!(ctx.launch_script_by_hash(0xCAFE_BABE));
        assert!(!ctx.launch_script_by_hash(0));
        assert_eq!(LAST_SCRIPT_HASH.load(Ordering::Relaxed), 0xCAFE_BABE);
        assert!(ctx.set_rainbomizer_traffic(true));
        assert!(RAINBO_TRAFFIC.load(Ordering::Relaxed));
        assert!(ctx.set_rainbomizer_peds(true));
        assert!(RAINBO_PEDS.load(Ordering::Relaxed));
        let prev_outfits = OUTFIT_RANDOMIZES.load(Ordering::Relaxed);
        assert!(ctx.randomize_player_outfit());
        assert_eq!(OUTFIT_RANDOMIZES.load(Ordering::Relaxed), prev_outfits + 1);
        let prev_feats = FEATURE_CALLS.load(Ordering::Relaxed);
        assert!(ctx.set_trainer_feature("super_jump", true));
        assert!(!ctx.set_trainer_feature("", true));
        assert_eq!(FEATURE_CALLS.load(Ordering::Relaxed), prev_feats + 1);
        let prev_acts = ACTION_CALLS.load(Ordering::Relaxed);
        assert!(ctx.invoke_trainer_action("force_push_shockwave", 42.5));
        assert!(!ctx.invoke_trainer_action("", 1.0));
        assert!(!ctx.invoke_trainer_action("force_push_shockwave", f32::NAN));
        assert_eq!(ACTION_CALLS.load(Ordering::Relaxed), prev_acts + 1);
        assert!((f32::from_bits(LAST_ACTION_ARG_BITS.load(Ordering::Relaxed)) - 42.5).abs() < 1e-6);
        assert_eq!(ctx.game_base(), 0x14000_0000);
        assert_eq!(ctx.lookup_rva("local_player_ped"), Some(0x1234));
        assert_eq!(ctx.lookup_rva("missing_key"), None);
        assert_eq!(ctx.local_ped(), Some(0x2000_0000));
        assert_eq!(ctx.current_vehicle(), None);
        assert_eq!(ctx.player_pos(), Some([10.0, 20.0, 30.0]));
        assert!(ctx.teleport_player([10.0, 20.0, 33.0]));
        assert_eq!(TELEPORTS.load(Ordering::Relaxed), 1);

        let mut slot = 0x1122_3344_5566_7788u64;
        let ptr = (&mut slot as *mut u64) as u64;
        assert_eq!(ctx.safe_read::<u64>(ptr), Some(0x1122_3344_5566_7788));
        assert!(ctx.safe_write::<u64>(ptr, 0xAABB_CCDD_EEFF_0011));
        assert_eq!(slot, 0xAABB_CCDD_EEFF_0011);

        let menu = ctx.register_submenu("Demo", "Desc").expect("submenu");
        assert_eq!(menu.id(), 7);
        let child = menu
            .register_child_submenu("Child Demo", "Nested")
            .expect("child submenu");
        assert_eq!(child.id(), 8);
        assert_eq!(
            menu.on_action("Act", "D", || {
                ACTIONS.fetch_add(1, Ordering::Relaxed);
            }),
            101
        );
        assert_eq!(
            menu.on_toggle("Tog", "D", false, |on| {
                TOGGLE_STATE.store(on, Ordering::Relaxed);
            }),
            102
        );
        assert_eq!(
            menu.on_slider("Sld", "D", 1.0, 0.5, 5.0, 0.5, |v| {
                SLIDER_VAL_BITS.store(v.to_bits(), Ordering::Relaxed);
            }),
            103
        );
        assert_eq!(ACTIONS.load(Ordering::Relaxed), 1);
        assert!(TOGGLE_STATE.load(Ordering::Relaxed));
        assert!((f32::from_bits(SLIDER_VAL_BITS.load(Ordering::Relaxed)) - 1.5).abs() < 1e-6);

        ctx.log_info("hello");
        ctx.notify("Title", "Sub", "Body");
        assert_eq!(LOGS.load(Ordering::Relaxed), 1);
        assert_eq!(NOTIFIES.load(Ordering::Relaxed), 1);
        __private::shutdown_entry(None);
    }

    #[test]
    fn v336_sdk_v1_v2_v3_abi_size_and_gating_compat() {
        let _lock = SDK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Strict append-only layout offsets guarantee 100% ABI compatibility for v1, v2 & v3 DLLs!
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
        assert_eq!(size_of::<KARMAPluginApi>(), KARMA_PLUGIN_API_V6_SIZE);

        // Simulated v1 host: v1 methods work, v2/v3/v4 methods cleanly gate to `false`!
        let v1_api = make_mock_api(1, KARMA_PLUGIN_API_V1_SIZE as u32);
        let ctx1 = unsafe { PluginContext::from_raw(&v1_api) }.expect("v1 host accepted");
        assert_eq!(ctx1.api_version(), 1);
        assert!(!ctx1.has_v2());
        assert!(!ctx1.has_v3());
        assert!(!ctx1.has_v4());
        assert!(!ctx1.set_time_scale(0.5));
        assert!(!ctx1.launch_script_by_hash(0x1234_5678));
        assert!(!ctx1.set_rainbomizer_traffic(true));
        assert!(!ctx1.set_rainbomizer_peds(true));
        assert!(!ctx1.randomize_player_outfit());
        assert!(!ctx1.set_trainer_feature("super_jump", true));
        assert!(!ctx1.invoke_trainer_action("firework_show", 0.0));

        // Simulated v2 host: v1 & v2 methods work, v3 & v4 methods cleanly gate to `false`!
        let v2_api = make_mock_api(2, KARMA_PLUGIN_API_V2_SIZE as u32);
        let ctx2 = unsafe { PluginContext::from_raw(&v2_api) }.expect("v2 host accepted");
        assert_eq!(ctx2.api_version(), 2);
        assert!(ctx2.has_v2());
        assert!(!ctx2.has_v3());
        assert!(!ctx2.has_v4());
        assert!(ctx2.set_time_scale(0.5));
        assert!(!ctx2.launch_script_by_hash(0x1234_5678));
        assert!(!ctx2.set_rainbomizer_traffic(true));
        assert!(!ctx2.set_rainbomizer_peds(true));
        assert!(!ctx2.randomize_player_outfit());
        assert!(!ctx2.set_trainer_feature("super_jump", true));
        assert!(!ctx2.invoke_trainer_action("firework_show", 0.0));

        // Simulated v3 host: v1–v3 methods work, v4 methods cleanly gate to `false`!
        let v3_api = make_mock_api(3, KARMA_PLUGIN_API_V3_SIZE as u32);
        let ctx3 = unsafe { PluginContext::from_raw(&v3_api) }.expect("v3 host accepted");
        assert_eq!(ctx3.api_version(), 3);
        assert!(ctx3.has_v2());
        assert!(ctx3.has_v3());
        assert!(!ctx3.has_v4());
        assert!(ctx3.randomize_player_outfit());
        assert!(!ctx3.set_trainer_feature("super_jump", true));
        assert!(!ctx3.invoke_trainer_action("firework_show", 0.0));

        // Undersized v4 struct header must NOT claim `has_v4()`.
        let bad_v4_size = make_mock_api(4, KARMA_PLUGIN_API_V3_SIZE as u32);
        let ctx_bad = unsafe { PluginContext::from_raw(&bad_v4_size) }.expect("prefix valid");
        assert!(ctx_bad.has_v3());
        assert!(!ctx_bad.has_v4());
        assert!(!ctx_bad.has_v5());
        assert!(!ctx_bad.set_trainer_feature("super_jump", true));
        assert!(!ctx_bad.invoke_trainer_action("firework_show", 0.0));
        assert_eq!(ctx_bad.get_trainer_feature("god_mode"), Err(STATUS_UNSUPPORTED));
        assert_eq!(
            ctx_bad.invoke_trainer_action_u64("change_player_model", 1),
            STATUS_UNSUPPORTED
        );
        assert_eq!(ctx_bad.list_trainer_capabilities(), "{}");

        // Simulated v4 host: v1-v4 methods work, v5 methods cleanly gate to `STATUS_UNSUPPORTED` / `"{}"`!
        let v4_api = make_mock_api(4, KARMA_PLUGIN_API_V4_SIZE as u32);
        let ctx4 = unsafe { PluginContext::from_raw(&v4_api) }.expect("v4 host accepted");
        assert_eq!(ctx4.api_version(), 4);
        assert!(ctx4.has_v4());
        assert!(!ctx4.has_v5());
        assert!(ctx4.set_trainer_feature("super_jump", true));
        assert_eq!(ctx4.get_trainer_feature("god_mode"), Err(STATUS_UNSUPPORTED));
        assert_eq!(
            ctx4.invoke_trainer_action_u64("change_player_model", 0x1234),
            STATUS_UNSUPPORTED
        );
        assert_eq!(ctx4.list_trainer_capabilities(), "{}");

        // Undersized v5 struct header must NOT claim `has_v5()`.
        let bad_v5_size = make_mock_api(5, KARMA_PLUGIN_API_V4_SIZE as u32);
        let ctx_bad5 = unsafe { PluginContext::from_raw(&bad_v5_size) }.expect("v5 prefix valid");
        assert!(ctx_bad5.has_v4());
        assert!(!ctx_bad5.has_v5());
        assert_eq!(ctx_bad5.get_trainer_feature("god_mode"), Err(STATUS_UNSUPPORTED));

        // Simulated v5 host: v1-v5 methods work, v6 header callbacks cleanly gate off!
        let v5_api = make_mock_api(5, KARMA_PLUGIN_API_V5_SIZE as u32);
        let ctx5 = unsafe { PluginContext::from_raw(&v5_api) }.expect("v5 host accepted");
        assert_eq!(ctx5.api_version(), 5);
        assert!(ctx5.has_v5());
        assert!(!ctx5.has_v6());
        assert!(!ctx5.set_custom_header_png("banner.png"));
        let before_clr = CUSTOM_HEADER_CLEAR_CALLS.load(Ordering::Relaxed);
        ctx5.clear_custom_header_png();
        assert_eq!(CUSTOM_HEADER_CLEAR_CALLS.load(Ordering::Relaxed), before_clr);

        // Undersized v6 struct header must NOT claim `has_v6()`.
        let bad_v6_size = make_mock_api(6, KARMA_PLUGIN_API_V5_SIZE as u32);
        let ctx_bad6 = unsafe { PluginContext::from_raw(&bad_v6_size) }.expect("v6 prefix valid");
        assert!(ctx_bad6.has_v5());
        assert!(!ctx_bad6.has_v6());
        assert!(!ctx_bad6.set_custom_header_png("banner.png"));

        // Forward compatibility: hypothetical v7 append-only host is accepted cleanly by v6 SDK!
        let v7_api = make_mock_api(7, KARMA_PLUGIN_API_V6_SIZE as u32 + 8);
        let ctx7 = unsafe { PluginContext::from_raw(&v7_api) }.expect("future v7 host accepted");
        assert_eq!(ctx7.api_version(), 7);
        assert!(ctx7.has_v5());
        assert!(ctx7.has_v6());
        assert_eq!(ctx7.get_trainer_feature("god_mode"), Ok(1.0));
        assert!(ctx7.set_custom_header_png("banner.png"));
    }
}
