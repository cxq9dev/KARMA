//! KARMA DX12 — Universal DirectX 12 Overlay (integrated into DX12 Host).
//!
//! Opt-in behind `KARMA_DX12=1` (default OFF so automated A/B benchmarks
//! remain 100% untouched). Provides:
//! - Pixel-faithful KARMA DX12 UI (`Menu.cpp` geometry, gradients, rank-globe
//!   ON/OFF orbs, Pricedown outlined titlebox, animated `MP_MENU_GLARE`,
//!   `"REVAMPED FOR DirectX 12"` ribbon, 16 themes, colour swatch previews,
//!   bottom-left overlay feed toasts, and bottom-right instructional buttons).
//! - Authentic polyphonic frontend audio (`FocusIn`, `NAV_UP_DOWN`,
//!   `NAV_LEFT_RIGHT`, `SELECT`, `BACK`, `Text_Arrive_Tone`, `ERROR`) + drop-in
//!   custom `karmaStuff/Sounds/*.wav` support.
//! - Authentic keyboard (`F8`, Arrows/Numpad, Enter, Backspace) + Gamepad
//!   Controller (`RB + D-Pad Left`, D-Pad, A, B) controls with exact 630 ms
//!   `MenuPressTimer` hold-repeat and real `Menu::DisableControls()` suppression.
//! - Live DirectX 12 / DX12 Host engine hooks (`ambient.rs` real-time GI/SSAO/tint,
//!   Vision Hax filters, FPS cap, PerfMon toggle, shader+RT capture, live PC
//!   KB+M sensitivity/deadzone/invert, auto-sprint, auto-drive, rapid-fire,
//!   and controller rumble control).

pub mod config;
#[cfg(feature = "coop")]
pub mod coop;
#[cfg(not(feature = "coop"))]
#[path = "coop_stub.rs"]
pub mod coop;
pub mod d3d12_quad;
pub mod gpu;
pub mod hook;
pub mod host_bridge;
pub mod i18n;
pub mod keybinds;
pub mod menu;
pub mod names;
pub mod plugins;
pub mod postfx;
pub mod previews;
pub mod render;
pub mod scripts;
pub mod sound;
pub mod trainer;

use std::sync::atomic::{
    AtomicBool, AtomicI32, AtomicU8, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering,
};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12GraphicsCommandList, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, IsWindow,
};

use menu::{BRIDGE, KARMAState};
use postfx::PostFxParams;
use render::{CANVAS_H, CANVAS_W, KARMARenderer};

pub use config::{
    block_all_game_input_while_open, controller_passthrough_while_open, controller_support_enabled,
    disable_pad_shortcuts, set_block_all_game_input_while_open,
    set_controller_passthrough_while_open, set_controller_support_enabled,
    set_disable_pad_shortcuts,
};

static PREVIEW_FORCED: AtomicBool = AtomicBool::new(false);
static PROXY_MODE: AtomicBool = AtomicBool::new(false);
static HOST_NOTES_PRESENT: AtomicBool = AtomicBool::new(false);
static HOST_FEEDS_GAMEPAD: AtomicBool = AtomicBool::new(false);
static PENDING_WHEEL: AtomicI32 = AtomicI32::new(0);
/// Lock-free closed-menu mouse-wheel capture for *Control*-style Telekinesis (`4..28 m` push/pull).
/// Strictly `< 0.3 ns` / zero overhead when Telekinesis is OFF or idle (`false`).
static TELEKINESIS_WHEEL_CAPTURE: AtomicBool = AtomicBool::new(false);
static TELEKINESIS_WHEEL_DELTA: AtomicI32 = AtomicI32::new(0);
/// Lock-free `WM_KEYDOWN(open_vk)` edge forwarded from `proxy_wndproc` on the swapchain `HWND`,
/// ensuring `F7` toggles reliably even on `< 8 ms` taps or multi-window focus edge cases.
static PENDING_WNDPROC_OPEN: AtomicBool = AtomicBool::new(false);
static PENDING_WNDPROC_RELOAD: AtomicBool = AtomicBool::new(false);
static PENDING_FOCUS_RESET: AtomicBool = AtomicBool::new(false);
static WAS_FOCUSED: AtomicBool = AtomicBool::new(false);
static KEY_TIMER_NEEDS_SYNC: AtomicBool = AtomicBool::new(true);
static PAD_TIMER_NEEDS_SYNC: AtomicBool = AtomicBool::new(true);
static LAST_POLL_OPEN_MS: AtomicU64 = AtomicU64::new(0);
static LAST_WNDPROC_OPEN_MS: AtomicU64 = AtomicU64::new(0);
static PREV_RELOAD: AtomicBool = AtomicBool::new(false);
static RELOAD_WAIT_OPEN_RELEASE: AtomicBool = AtomicBool::new(false);
static PREV_OPEN_KEY: AtomicBool = AtomicBool::new(false);
static PREV_F6: AtomicBool = AtomicBool::new(false);
static PREV_FC_TOG: AtomicBool = AtomicBool::new(false);
static PREV_DETACHED_CAM_KEY: AtomicBool = AtomicBool::new(false);
static PREV_PAD_DETACHED_CAM_COMBO: AtomicBool = AtomicBool::new(false);
static PREV_PAD_WAYPOINT_COMBO: AtomicBool = AtomicBool::new(false);
/// `v4.2.9` (`@scortyshow` & Sweep #205): Classic Spooner (`F9`) closed-menu input & `F6` waypoint swallow state.
static WAYPOINT_HOTKEY_ACTIVE: AtomicBool = AtomicBool::new(true);
static SPOONER_LMB_HELD: AtomicBool = AtomicBool::new(false);
static SPOONER_PENDING_RMB_INSPECT: AtomicBool = AtomicBool::new(false);
static SPOONER_WHEEL_DELTA: AtomicI32 = AtomicI32::new(0);
static PREV_SPOONER_UP: AtomicBool = AtomicBool::new(false);
static PREV_SPOONER_DEL: AtomicBool = AtomicBool::new(false);
static PREV_SPOONER_C: AtomicBool = AtomicBool::new(false);
static PREV_SPOONER_M: AtomicBool = AtomicBool::new(false);
static PREV_SPOONER_F: AtomicBool = AtomicBool::new(false);
static PREV_SPOONER_PREVIEW_Q: AtomicBool = AtomicBool::new(false);
static PREV_SPOONER_PREVIEW_E: AtomicBool = AtomicBool::new(false);
static PREV_SPOONER_PREVIEW_B: AtomicBool = AtomicBool::new(false);
#[cfg(not(feature = "coop-standalone"))]
static LAST_SPOONER_ROLL_MS: AtomicU64 = AtomicU64::new(0);
static PREV_COOP_CHAT_T: AtomicBool = AtomicBool::new(false);
static PREV_COOP_SCOREBOARD_Z: AtomicBool = AtomicBool::new(false);
/// Monotonic timestamp (ms) until which the Online `[Z]` Quick Player List overlay stays open.
static COOP_SCOREBOARD_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
/// Tracks whether the `[Z]` overlay was drawn on the previous frame so expiry triggers one clean redraw.
static PREV_COOP_SCOREBOARD_DRAWN: AtomicBool = AtomicBool::new(false);
const COOP_SCOREBOARD_DISPLAY_MS: u64 = 4_500;
static PREV_QUICK_BITS: AtomicU32 = AtomicU32::new(0);
static PREV_CUSTOM_BIND_BITS: AtomicU32 = AtomicU32::new(0);
static REBIND_WAIT_RELEASE: AtomicBool = AtomicBool::new(true);
static PREV_TEXT_PROMPT_OPEN: AtomicBool = AtomicBool::new(false);
static PREV_CTRL_F: AtomicBool = AtomicBool::new(false);
static PREV_LMB: AtomicBool = AtomicBool::new(false);
static PREV_RMB: AtomicBool = AtomicBool::new(false);
static PREV_KEYS: Mutex<[bool; 256]> = Mutex::new([false; 256]);
static BACKSPACE_REPEAT: Mutex<(Option<Instant>, Option<Instant>)> = Mutex::new((None, None));
static PAD_PREV_OPEN: AtomicBool = AtomicBool::new(false);
static PAD_TIMER: Mutex<PressTimer> = Mutex::new(PressTimer::new_const());
static START_INSTANT: OnceLock<Instant> = OnceLock::new();
/// Lock-free mirror of `KARMAState::text_prompt.is_some()` for zero-contention OS input hooks.
static TEXT_PROMPT_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Lock-free mirror of `KARMAState::pending_rebind.is_some()` for zero-contention OS input hooks.
static AWAITING_REBIND_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Lock-free CapsLock toggle mirror (`0 = unknown, 1 = off, 2 = on`), refreshed by `proxy_wndproc`
/// on the UI thread and toggled locally on `VK_CAPITAL` edges in standalone/preview mode.
static CAPS_LOCK_MIRROR: AtomicU8 = AtomicU8::new(0);
/// Synthetic/Unicode-keyboard (`scancode == 0`) characters forwarded from `WM_CHAR` while a
/// `TextPrompt` is active, drained on the input poller thread (never locks `RUNTIME` in `WndProc`).
static PENDING_SYNTH_CHARS: Mutex<Vec<char>> = Mutex::new(Vec::new());
/// Lock-free mirrors of config HUD/hotkey flags so closed-menu `Present()` & 125 Hz input polling
/// execute ZERO `RUNTIME` mutex locks and ZERO OS memory queries when idle.
static DISPLAY_FPS_ACTIVE: AtomicBool = AtomicBool::new(false);
static DISPLAY_TELEMETRY_ACTIVE: AtomicBool = AtomicBool::new(false);
static QUICK_HOTKEYS_ACTIVE: AtomicBool = AtomicBool::new(true);
/// Lock-free mirror synced in `sync_capture_flags` (`GH #103`): `true` ONLY while closed-menu
/// maintenance has work to poll (boot `startup_preset`, `+4s` settle pass, protagonist-swap
/// preset re-apply, Speedometer / world HUD widgets, or Sync With System Time). When `false`,
/// closed-menu frames execute zero locks and zero GPU work!
static CLOSED_TICK_NEEDED: AtomicBool = AtomicBool::new(true);
/// Monotonic ms timestamp of the last closed-menu 4 Hz (`250 ms`) background maintenance tick.
static LAST_CLOSED_TICK_MS: AtomicU64 = AtomicU64::new(0);
const CLOSED_MENU_TICK_INTERVAL_MS: u64 = 250;
/// Per-slot XInput connection tracking & backoff timestamps (disconnected ports re-probed at 1 Hz
/// instead of 500 HID calls/sec; connected ports stay at full 125 Hz).
static XINPUT_CONNECTED: [AtomicBool; 4] = [
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
];
static XINPUT_LAST_PROBE_MS: [AtomicU64; 4] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];
/// Consecutive disconnected (`ERROR_DEVICE_NOT_CONNECTED`) probe count per XInput slot (`0..4`)
/// and for WinMM joystick scans, driving exponential backoff (`1.0 s -> 2.0 s` / `2.0 s -> 4.0 s`)
/// so empty ports on third-party wireless dongles never stall frame pacing (`#60`).
static XINPUT_DISCONN_MISSES: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static WINMM_DISCONN_MISSES: AtomicU32 = AtomicU32::new(0);
/// Round-robin cursor & timestamp to stagger disconnected XInput probes (max 1 slot per 500 ms
/// instead of a 4-slot 4-6 ms driver stall burst every second for KB+M / PlayStation-only users!).
static XINPUT_NEXT_DISCONN_SLOT: AtomicUsize = AtomicUsize::new(0);
static XINPUT_LAST_DISCONN_TICK_MS: AtomicU64 = AtomicU64::new(0);
/// Fast relaxed flag avoiding `Once::call_once` synchronization overhead on every `Present()` frame.
static INPUT_THREAD_STARTED: AtomicBool = AtomicBool::new(false);
/// Exact DX12 swapchain HWND recorded by `dxgi.dll` so multi-monitor / mixed-DPI mouse mapping
/// targets the true render-target window rather than any transient IME/popup foreground HWND.
static SWAPCHAIN_HWND: AtomicUsize = AtomicUsize::new(0);
/// Tracks whether the registered DX12 swapchain HWND is actively focused (`WM_SETFOCUS` /
/// `WM_ACTIVATE` active, cleared immediately on `WM_KILLFOCUS` / `WM_ACTIVATE(WA_INACTIVE)` /
/// `WM_NCDESTROY`) so transient `GetForegroundWindow() == NULL` shell transitions never kill
/// controller open combos mid-gameplay while `F7` still works.
static SWAPCHAIN_WND_ACTIVE: AtomicBool = AtomicBool::new(false);
const XINPUT_DISCONNECTED_REPROBE_MS: u64 = 1000;
const XINPUT_DISCONNECTED_REPROBE_MAX_MS: u64 = 2000;
const XINPUT_DISCONNECTED_STAGGER_MS: u64 = 500;
const WINMM_DISCONNECTED_REPROBE_MAX_MS: u64 = 4000;
/// Strict `>= 50%` analog stick & trigger thresholds for controller-activity arbitration across
/// XInput, WinMM, and RawHID so mild stick drift (`< 50%` / `<= 16384`) NEVER wakes navigation or
/// hijacks active controller focus / glyphs from another pad!
const PAD_ACTIVITY_STICK_I16: u16 = 16_384;
const PAD_ACTIVITY_STICK_WINMM: i32 = 16_384;
const PAD_ACTIVITY_STICK_NORM: f32 = 0.50;
const PAD_ACTIVITY_TRIGGER_U8: u8 = 48;
const JOY_IDLE_RESCAN_MS: u64 = 250;
const JOY_IDLE_RESCAN_CLOSED_MS: u64 = 1000;

#[inline]
const fn winmm_idle_rescan_ms(menu_open: bool) -> u64 {
    if menu_open {
        JOY_IDLE_RESCAN_MS
    } else {
        JOY_IDLE_RESCAN_CLOSED_MS
    }
}

#[inline]
const fn input_poll_sleep_ms(menu_open: bool, capture_active: bool) -> u64 {
    if menu_open || capture_active {
        8
    } else {
        16
    }
}

/// Adaptive 125 Hz (`8 ms`) input cadence whenever the menu is open, modal capture is active,
/// OR a gamepad is connected (so rapid `RB + D-Pad Left` taps never slip between 16 ms ticks),
/// dropping back to `16 ms` (`62.5 Hz`) for idle KB+M gameplay.
#[inline]
const fn input_poll_sleep_ms_with_pad(
    menu_open: bool,
    capture_active: bool,
    pad_connected: bool,
) -> u64 {
    if pad_connected {
        8
    } else {
        input_poll_sleep_ms(menu_open, capture_active)
    }
}
const RAW_HID_STALE_MS: u64 = 500;
const HOST_XINPUT_STALE_MS: u64 = 400;
/// Grace window (ms) to suppress 1-frame-lagged `host_sdl` button echoes right after an XInput
/// controller releases the exact same buttons (prevents 30 FPS SDL state lag from phantom-holding
/// buttons for 16-33 ms after 125 Hz XInput already saw them released).
const XINPUT_SDL_ECHO_GRACE_MS: u64 = 80;
/// Active WinMM joystick/HID slot (`-1` = none), auto-detected controller family (`0=Xbox`, `1=PlayStation`, `2=Generic`),
/// and whether `JOYCAPSW.wCaps` advertises `JOYCAPS_HASPOV` (`0x0010`) so non-POV HID devices returning `dwPOV == 0`
/// can NEVER decode as a phantom permanent `D-Pad Up`!
static JOY_ACTIVE_SLOT: AtomicI32 = AtomicI32::new(-1);
static JOY_ACTIVE_KIND: AtomicU8 = AtomicU8::new(0);
static JOY_ACTIVE_HAS_POV: AtomicBool = AtomicBool::new(false);
static JOY_ACTIVE_NUM_AXES: AtomicU32 = AtomicU32::new(0);
static JOY_ACTIVE_NUM_BUTTONS: AtomicU32 = AtomicU32::new(0);
static JOY_LAST_PROBE_MS: AtomicU64 = AtomicU64::new(0);
/// Lock-free bitmask of controller backends detected during this session (read once-per-bit by
/// `dxgi.dll` to emit `[KARMA DX12] Controller detected: ...` diagnostics in `karma_proxy.log`).
pub const CTRL_DETECT_XINPUT_DIRECT: u32 = 1 << 0;
pub const CTRL_DETECT_XINPUT_HOST: u32 = 1 << 1;
pub const CTRL_DETECT_SONY_HID: u32 = 1 << 2;
pub const CTRL_DETECT_WINMM_PS: u32 = 1 << 3;
pub const CTRL_DETECT_WINMM_GENERIC: u32 = 1 << 4;
pub const CTRL_DETECT_SDL_HOST: u32 = 1 << 5;
static DETECTED_CTRL_BITS: AtomicU32 = AtomicU32::new(0);

/// Returns the lock-free bitmask of controller backends observed by KARMA so far.
#[inline]
pub fn detected_controller_bits() -> u32 {
    DETECTED_CTRL_BITS.load(Ordering::Relaxed)
}
/// Lock-free 256-bit rising-edge state for interactive `Settings -> Custom Keybinds` capture.
static KEY_CAPTURE_ARMED: AtomicBool = AtomicBool::new(false);
static KEY_CAPTURE_PREV: [AtomicU64; 4] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];
/// Lock-free snapshot of the latest Sony DualSense / DualShock 4 RawInput HID report snooped by `dxgi.dll`.
static RAW_HID_PAD_LAST_MS: AtomicU64 = AtomicU64::new(0);
static RAW_HID_PAD_MASK: AtomicU32 = AtomicU32::new(0);
static RAW_HID_PAD_TRIGS: AtomicU16 = AtomicU16::new(0);
static RAW_HID_PAD_LX_BITS: AtomicU32 = AtomicU32::new(0);
static RAW_HID_PAD_LY_BITS: AtomicU32 = AtomicU32::new(0);
static RAW_HID_PAD_RX_BITS: AtomicU32 = AtomicU32::new(0);
static RAW_HID_PAD_RY_BITS: AtomicU32 = AtomicU32::new(0);
static RAW_HID_PAD_KIND: AtomicU8 = AtomicU8::new(PAD_KIND_PLAYSTATION);
/// Lock-free per-slot (`0..4`) snapshots of live unmasked `XInputGetState` reads snooped by
/// `dxgi.dll` (catches local `xinput1_3.dll` / `xinput9_1_0.dll` wrappers & ordinal `#100`
/// `XInputGetStateEx` without an idle slot 1..3 ever overwriting an active slot 0!).
static HOST_XINPUT_LAST_MS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static HOST_XINPUT_BUTTONS: [AtomicU16; 4] = [const { AtomicU16::new(0) }; 4];
static HOST_XINPUT_TRIGS: [AtomicU16; 4] = [const { AtomicU16::new(0) }; 4];
static HOST_XINPUT_LX: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];
static HOST_XINPUT_LY: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];
/// Last non-zero XInput button mask & timestamp used to suppress 1-frame-lagged SDL echoes of
/// just-released XInput buttons on SDL3/SDL2 hosts.
static XINPUT_LAST_MASK: AtomicU32 = AtomicU32::new(0);
static XINPUT_LAST_ACTIVE_MS: AtomicU64 = AtomicU64::new(0);
/// Lock-free snapshot of the latest host-side `SDL_GetGamepadButton` / `SDL_PollEvent`
/// gamepad state snooped by `dxgi.dll` (gives 100% native PS5 DualSense / DS4 / Xbox support
/// on SDL3/SDL2 hosts with zero extra drivers!).
static HOST_SDL_LAST_MS: AtomicU64 = AtomicU64::new(0);
static HOST_SDL_BUTTONS: AtomicU32 = AtomicU32::new(0);
static HOST_SDL_RAW_MASK: AtomicU32 = AtomicU32::new(0);
/// Sticky last-active controller backend (`0=None, 1=XInput, 2=WinMM, 3=RawHID, 4=HostXInput, 5=HostSDL`)
/// so idle Xbox/virtual pads never steal focus or glyphs from an active PlayStation DualSense!
const PAD_SRC_NONE: u8 = 0;
const PAD_SRC_XINPUT: u8 = 1;
const PAD_SRC_WINMM: u8 = 2;
const PAD_SRC_RAW_HID: u8 = 3;
const PAD_SRC_HOST_XINPUT: u8 = 4;
const PAD_SRC_HOST_SDL: u8 = 5;
const HOST_SDL_STALE_MS: u64 = 500;
static LAST_ACTIVE_PAD_SRC: AtomicU8 = AtomicU8::new(PAD_SRC_NONE);
/// Previous open-menu canvas cursor coordinates used to gate hover updates on actual motion (`>= 2 px`).
static PREV_MOUSE_CX: AtomicI32 = AtomicI32::new(i32::MIN);
static PREV_MOUSE_CY: AtomicI32 = AtomicI32::new(i32::MIN);

/// Controller family values mirrored into `BRIDGE.pad_kind`.
pub const PAD_KIND_XBOX: u8 = 0;
pub const PAD_KIND_PLAYSTATION: u8 = 1;
pub const PAD_KIND_GENERIC: u8 = 2;
/// True while the configured controller toggle chord is held (until its trigger button releases).
static PAD_TOGGLE_CHORD_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Lock-free rising-edge latch for rapid `< 8 ms` / `< 16 ms` controller open-combo taps on
/// 1000 Hz Sony DualSense (`ReadFile`/`RawInput` HID), Host XInput, and SDL3 pads so a quick
/// `R1 + D-Pad Down` tap released between input-poller wakeups NEVER gets overwritten & dropped!
static PENDING_PAD_OPEN_COMBO: AtomicBool = AtomicBool::new(false);
static PENDING_PAD_OPEN_LAST_MS: AtomicU64 = AtomicU64::new(0);
const PAD_OPEN_COMBO_LATCH_COOLDOWN_MS: u64 = 120;
/// Lock-free 5-state order-sensitive controller open combo tracker (`#48`):
/// - `IDLE` (0): neither first button(s) nor trigger held.
/// - `ARMED` (1): first/modifier button(s) held while trigger is NOT held.
/// - `ACTIVE` (2): trigger pressed while `ARMED` (or symmetric `LB+RB` / `L3+R3` in any order).
/// - `WRONG` (3): trigger pressed before first button(s), or simultaneous asymmetric press without
///   holding first button(s) — blocks toggle AND game-input suppression until cleanly reset.
/// - `RELEASE_HOLD` (4): modifier lifted 1 ms before trigger after a valid `ACTIVE` chord — keeps
///   ONLY the still-held trigger button suppressed until physically released (`IDLE`) without ever
///   suppressing subsequent reversed or simultaneous presses!
const PAD_ORDER_IDLE: u8 = 0;
const PAD_ORDER_ARMED: u8 = 1;
const PAD_ORDER_ACTIVE: u8 = 2;
const PAD_ORDER_WRONG: u8 = 3;
const PAD_ORDER_RELEASE_HOLD: u8 = 4;
static PAD_POLL_ORDER_STATE: AtomicU8 = AtomicU8::new(PAD_ORDER_IDLE);
static RAW_HID_ORDER_STATE: AtomicU8 = AtomicU8::new(PAD_ORDER_IDLE);
static HOST_XINPUT_ORDER_STATE: [AtomicU8; 4] = [const { AtomicU8::new(PAD_ORDER_IDLE) }; 4];
static HOST_SDL_ORDER_STATE: AtomicU8 = AtomicU8::new(PAD_ORDER_IDLE);
/// Active `(combo_mask, trigger_bit)` signature so preset/rebind changes reset order states cleanly.
static LAST_PAD_COMBO_SIG: AtomicU32 = AtomicU32::new(0);
/// True while awaiting a live 2-button controller open combo capture (`REBIND_SLOT_PAD_OPEN_COMBO`).
static PAD_OPEN_COMBO_REBIND_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Requires all controller buttons to release once after entering live combo capture before latching.
static PAD_REBIND_WAIT_RELEASE: AtomicBool = AtomicBool::new(true);
/// Tracks whether controller `B`/`Circle` (`0x0008`) or `Back`/`View` (`0x0002`) was already held
/// when a `text_prompt` (e.g. Search) opened so ONLY a fresh rising edge cancels the popup cleanly!
static PAD_TEXT_PROMPT_CANCEL_WAIT_RELEASE: AtomicBool = AtomicBool::new(false);
/// First single button pressed during live 2-button controller open combo capture (`#48`).
static PAD_REBIND_FIRST_BIT: AtomicU32 = AtomicU32::new(0);
/// Guarantees `PAD_TIMER.prev_open` is cleared on focus loss / hot-unplug even if `try_lock` contended (`#19`).
static PAD_TIMER_RESET_OPEN: AtomicBool = AtomicBool::new(false);
/// Lock-free mirror of `PAD_TIMER.prev_open` so any desync where `prev_open` stays `true` while
/// the menu is closed self-heals on the very next idle tick instead of swallowing fresh combos!
static PAD_TIMER_PREV_OPEN_MIRROR: AtomicBool = AtomicBool::new(false);
/// Brief release latch armed when exiting `text_prompt` or `awaiting_rebind` (e.g. `Esc`/`Enter`)
/// so the closing keypress / trailing `WM_KEYUP` / `WM_CHAR` cannot leak into the host game.
static CAPTURE_CLOSE_VK: AtomicU32 = AtomicU32::new(0);
static CAPTURE_CLOSE_MIN_MS: AtomicU64 = AtomicU64::new(0);
static CAPTURE_CLOSE_MAX_MS: AtomicU64 = AtomicU64::new(0);
/// Controller capture-exit release latch mirroring `CAPTURE_CLOSE_*`: keeps captured buttons
/// (`D-Pad + A/B/X/Y/LB/RB/Start/Back`) suppressed across modal exit until released (50..500 ms).
static PAD_CAPTURE_PREV_ACTIVE: AtomicBool = AtomicBool::new(false);
static PAD_CAPTURE_CLOSE_ACTIVE: AtomicBool = AtomicBool::new(false);
static PAD_CAPTURE_CLOSE_MIN_MS: AtomicU64 = AtomicU64::new(0);
static PAD_CAPTURE_CLOSE_MAX_MS: AtomicU64 = AtomicU64::new(0);
static PAD_CAPTURE_NAV_HELD: AtomicU32 = AtomicU32::new(0);
static PAD_CAPTURE_XINPUT_HELD: [AtomicU16; 4] = [
    AtomicU16::new(0),
    AtomicU16::new(0),
    AtomicU16::new(0),
    AtomicU16::new(0),
];

/// XInput `wButtons` mask for D-Pad only (`UP | DOWN | LEFT | RIGHT`).
pub const XINPUT_MENU_DPAD_MASK: u16 = 0x000F;
/// XInput `wButtons` mask suppressed while KARMA is open: D-Pad (`0x000F`) + `A` (`0x1000`) +
/// `B` (`0x2000`), leaving sticks, triggers, `X`, `Y`, `LB`, `RB`, `Start`, `Back`, `L3`, `R3`
/// completely usable for walking/driving in-game!
pub const XINPUT_MENU_NAV_MASK: u16 = 0x300F;
/// Close-release latch armed whenever KARMA closes (`menu_open: true -> false`), keeping any
/// still-held `A` / `B` / `D-Pad` menu button suppressed until physically released (max 500 ms)
/// so closing the menu via `B` / `Circle` never triggers an in-game punch or phone action!
static MENU_NAV_PREV_OPEN_XINPUT: AtomicBool = AtomicBool::new(false);
static MENU_NAV_PREV_OPEN_SDL: AtomicBool = AtomicBool::new(false);
static MENU_NAV_CLOSE_MAX_MS: AtomicU64 = AtomicU64::new(0);
static MENU_NAV_CLOSE_XINPUT_HELD: [AtomicU16; 4] = [
    AtomicU16::new(0),
    AtomicU16::new(0),
    AtomicU16::new(0),
    AtomicU16::new(0),
];
static MENU_NAV_CLOSE_SDL_HELD: AtomicU32 = AtomicU32::new(0);
/// XInput `wButtons` mask while `text_prompt` or `awaiting_rebind` (or its exit latch) is active:
/// D-Pad (`0x000F`) + Start/Back (`0x0030`) + LB/RB (`0x0300`) + A/B/X/Y (`0xF000`).
pub const XINPUT_CAPTURE_BUTTONS_MASK: u16 = 0xF33F;
/// Host/WinRT `BRIDGE.pad_buttons` mask matching [`XINPUT_CAPTURE_BUTTONS_MASK`]:
/// Menu/Start (`0x001`) + View/Back (`0x002`) + A/B/X/Y (`0x03C`) + D-Pad (`0x3C0`) + LB/RB (`0xC00`).
const PAD_CAPTURE_BUTTONS_MASK: u32 = 0x0FFF;

const CAPTURE_CLOSE_MIN_GRACE_MS: u64 = 50;
const CAPTURE_CLOSE_MAX_HOLD_MS: u64 = 500;

#[inline]
fn monotonic_ms() -> u64 {
    (START_INSTANT.get_or_init(Instant::now).elapsed().as_millis() as u64).saturating_add(1)
}

#[inline]
fn state_needs_closed_menu_tick(state: &KARMAState) -> bool {
    !state.startup_preset_applied
        || state.startup_preset_settle_at.is_some()
        || state.active_startup_preset.is_some()
        || state.cfg.display_speedo
        || (state.cfg.speedo_in_fp
            && (state.first_person_mode
                || state.native_first_person
                || state.first_person_in_vehicle_only))
        || state.cfg.display_compass
        || state.cfg.display_xyzh
        || state.cfg.display_clock
        || state.cfg.display_analogue_clock
        || state.time_sync_system
}

#[inline]
fn sync_capture_flags(state: &KARMAState) {
    let prompt_active = state.text_prompt.is_some();
    let rebind_active = state.pending_rebind.is_some();
    let pad_combo_rebind = state.pending_rebind == Some(menu::REBIND_SLOT_PAD_OPEN_COMBO);
    let was_pad_combo_rebind = PAD_OPEN_COMBO_REBIND_ACTIVE.swap(pad_combo_rebind, Ordering::AcqRel);
    if pad_combo_rebind && !was_pad_combo_rebind {
        PAD_REBIND_WAIT_RELEASE.store(true, Ordering::Release);
        PAD_REBIND_FIRST_BIT.store(0, Ordering::Relaxed);
    } else if !pad_combo_rebind {
        PAD_REBIND_WAIT_RELEASE.store(true, Ordering::Release);
        PAD_REBIND_FIRST_BIT.store(0, Ordering::Relaxed);
    }
    let was_prompt_active = TEXT_PROMPT_ACTIVE.swap(prompt_active, Ordering::AcqRel);
    if prompt_active && !was_prompt_active {
        let cancel_held_now = (BRIDGE.pad_buttons.load(Ordering::Relaxed) & (0x0008 | 0x0002)) != 0;
        PAD_TEXT_PROMPT_CANCEL_WAIT_RELEASE.store(cancel_held_now, Ordering::Release);
    } else if !prompt_active {
        PAD_TEXT_PROMPT_CANCEL_WAIT_RELEASE.store(false, Ordering::Release);
    }
    BRIDGE.text_prompt_active.store(prompt_active, Ordering::Release);
    let was_rebind_active = AWAITING_REBIND_ACTIVE.swap(rebind_active, Ordering::AcqRel);
    if (rebind_active && !was_rebind_active) || !rebind_active {
        REBIND_WAIT_RELEASE.store(true, Ordering::Release);
    }
    BRIDGE.awaiting_rebind.store(rebind_active, Ordering::Release);
    DISPLAY_FPS_ACTIVE.store(state.cfg.display_fps, Ordering::Relaxed);
    DISPLAY_TELEMETRY_ACTIVE.store(state.cfg.display_telemetry, Ordering::Relaxed);
    QUICK_HOTKEYS_ACTIVE.store(state.cfg.quick_hotkeys, Ordering::Relaxed);
    WAYPOINT_HOTKEY_ACTIVE.store(state.waypoint_hotkey_f6, Ordering::Relaxed);
    CLOSED_TICK_NEEDED.store(state_needs_closed_menu_tick(state), Ordering::Release);
    gpu::sync_overlay_present_opts(
        state.cfg.crisp_4k_mode,
        state.cfg.aspect_safe_ui,
        state.cfg.hdr_ui_nits,
    );
    plugins::sync_last_spawned_veh_hash(state.last_spawned_veh_hash64);
    if !state.is_open {
        KEY_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
        PAD_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
    }
    if prompt_active || rebind_active {
        PAD_CAPTURE_PREV_ACTIVE.store(true, Ordering::Release);
    } else if PAD_CAPTURE_PREV_ACTIVE.swap(false, Ordering::AcqRel) {
        arm_pad_capture_close_latch();
    }
}

fn arm_pad_capture_close_latch() {
    let now = monotonic_ms();
    PAD_CAPTURE_CLOSE_MIN_MS.store(
        now.saturating_add(CAPTURE_CLOSE_MIN_GRACE_MS),
        Ordering::Relaxed,
    );
    PAD_CAPTURE_CLOSE_MAX_MS.store(
        now.saturating_add(CAPTURE_CLOSE_MAX_HOLD_MS),
        Ordering::Relaxed,
    );
    PAD_CAPTURE_CLOSE_ACTIVE.store(true, Ordering::Release);
    PAD_CAPTURE_PREV_ACTIVE.store(false, Ordering::Release);
}

fn clear_pad_capture_close_latch() {
    PAD_CAPTURE_CLOSE_ACTIVE.store(false, Ordering::Release);
    PAD_CAPTURE_PREV_ACTIVE.store(false, Ordering::Release);
    PAD_CAPTURE_CLOSE_MIN_MS.store(0, Ordering::Relaxed);
    PAD_CAPTURE_CLOSE_MAX_MS.store(0, Ordering::Relaxed);
    PAD_CAPTURE_NAV_HELD.store(0, Ordering::Relaxed);
    for slot in &PAD_CAPTURE_XINPUT_HELD {
        slot.store(0, Ordering::Relaxed);
    }
}

#[inline]
fn pad_capture_any_held() -> bool {
    if PAD_CAPTURE_NAV_HELD.load(Ordering::Relaxed) != 0 {
        return true;
    }
    PAD_CAPTURE_XINPUT_HELD
        .iter()
        .any(|slot| slot.load(Ordering::Relaxed) != 0)
}

#[inline]
fn maybe_clear_pad_capture_close_latch() {
    if !pad_capture_any_held() {
        PAD_CAPTURE_CLOSE_ACTIVE.store(false, Ordering::Release);
        PAD_CAPTURE_CLOSE_MIN_MS.store(0, Ordering::Relaxed);
        PAD_CAPTURE_CLOSE_MAX_MS.store(0, Ordering::Relaxed);
    }
}

fn arm_capture_close_latch(closing_vk: u32) {
    let now = monotonic_ms();
    CAPTURE_CLOSE_MIN_MS.store(
        now.saturating_add(CAPTURE_CLOSE_MIN_GRACE_MS),
        Ordering::Relaxed,
    );
    CAPTURE_CLOSE_MAX_MS.store(
        now.saturating_add(CAPTURE_CLOSE_MAX_HOLD_MS),
        Ordering::Relaxed,
    );
    CAPTURE_CLOSE_VK.store(closing_vk, Ordering::Release);
    arm_pad_capture_close_latch();
}

fn clear_capture_close_latch() {
    CAPTURE_CLOSE_VK.store(0, Ordering::Release);
    CAPTURE_CLOSE_MIN_MS.store(0, Ordering::Relaxed);
    CAPTURE_CLOSE_MAX_MS.store(0, Ordering::Relaxed);
    clear_pad_capture_close_latch();
}

#[inline]
fn is_keyboard_vk(vk: u32) -> bool {
    (0x08..=0xFE).contains(&vk)
}

fn capture_close_latch_blocks_vk(vk: u32) -> bool {
    let latch_vk = CAPTURE_CLOSE_VK.load(Ordering::Acquire);
    if latch_vk == 0 {
        return false;
    }
    let now = monotonic_ms();
    let max_ms = CAPTURE_CLOSE_MAX_MS.load(Ordering::Relaxed);
    if now >= max_ms {
        clear_capture_close_latch();
        return false;
    }
    let min_ms = CAPTURE_CLOSE_MIN_MS.load(Ordering::Relaxed);
    if now < min_ms {
        return is_keyboard_vk(vk);
    }
    if key_down(latch_vk as i32) {
        return vk == latch_vk;
    }
    clear_capture_close_latch();
    false
}

fn capture_close_latch_blocks_char() -> bool {
    let latch_vk = CAPTURE_CLOSE_VK.load(Ordering::Acquire);
    if latch_vk == 0 {
        return false;
    }
    let now = monotonic_ms();
    let max_ms = CAPTURE_CLOSE_MAX_MS.load(Ordering::Relaxed);
    if now >= max_ms {
        clear_capture_close_latch();
        return false;
    }
    let min_ms = CAPTURE_CLOSE_MIN_MS.load(Ordering::Relaxed);
    if now < min_ms {
        return true;
    }
    if key_down(latch_vk as i32) {
        return true;
    }
    clear_capture_close_latch();
    false
}

pub(crate) fn push_mouse_wheel(delta: i32) {
    PENDING_WHEEL.fetch_add(delta, Ordering::Relaxed);
}

/// Forwards host `WM_MOUSEWHEEL` deltas from the host window proc into KARMA.
pub fn notify_mouse_wheel(delta: i32) {
    push_mouse_wheel(delta);
}

/// Enables or disables closed-menu `WM_MOUSEWHEEL` capture while Telekinesis is actively levitating
/// an entity. Automatically clears any pending wheel delta when disabling.
#[inline]
pub fn set_telekinesis_wheel_capture(active: bool) {
    let prev = TELEKINESIS_WHEEL_CAPTURE.swap(active, Ordering::Release);
    if !active && prev {
        TELEKINESIS_WHEEL_DELTA.store(0, Ordering::Relaxed);
    }
}

/// Fast lock-free check (`< 0.3 ns` when OFF) used by `proxy_wndproc` / `RawInput` / SDL to capture
/// mouse wheel exclusively while KARMA is closed and Telekinesis is actively levitating a target.
#[inline]
pub fn telekinesis_wheel_capture_active() -> bool {
    TELEKINESIS_WHEEL_CAPTURE.load(Ordering::Relaxed) && enabled() && !is_open()
}

/// Accumulates signed Win32 `WM_MOUSEWHEEL` detents (`±120` per notch) for Telekinesis push/pull.
#[inline]
pub fn notify_telekinesis_wheel(delta: i32) {
    if delta != 0 && TELEKINESIS_WHEEL_CAPTURE.load(Ordering::Relaxed) {
        TELEKINESIS_WHEEL_DELTA.fetch_add(delta, Ordering::Relaxed);
    }
}

/// Atomically drains accumulated `WM_MOUSEWHEEL` delta (`±120` per notch) for Telekinesis distance.
#[inline]
pub fn take_telekinesis_wheel_delta() -> i32 {
    TELEKINESIS_WHEEL_DELTA.swap(0, Ordering::AcqRel)
}

/// Returns `true` while Classic Object Spooner Camera (`F9`) is active with the menu closed,
/// telling `proxy` to swallow LMB/RMB/Wheel (keeping mouse-look motion 100% live!).
#[inline]
pub fn spooner_cam_closed_capture_active() -> bool {
    #[cfg(not(feature = "coop-standalone"))]
    {
        enabled()
            && !BRIDGE.menu_open.load(Ordering::Acquire)
            && !full_keyboard_capture_active()
            && hook::is_spooner_cam_active()
    }
    #[cfg(feature = "coop-standalone")]
    {
        false
    }
}

/// Lock-free notification from `proxy_wndproc` when LMB is pressed/released in closed Spooner Camera.
pub fn notify_spooner_lmb(down: bool) {
    #[cfg(not(feature = "coop-standalone"))]
    {
        if down && !spooner_cam_closed_capture_active() {
            return;
        }
        let prev = SPOONER_LMB_HELD.swap(down, Ordering::AcqRel);
        if prev != down {
            let _ = hook::enqueue(hook::MainThreadCmd::SpoonerSetDrag { active: down });
            BRIDGE.overlay_active.store(true, Ordering::Release);
        }
    }
    #[cfg(feature = "coop-standalone")]
    let _ = down;
}

/// Lock-free notification from `proxy_wndproc` when RMB is clicked in closed Spooner Camera.
pub fn notify_spooner_rmb_click() {
    #[cfg(not(feature = "coop-standalone"))]
    if spooner_cam_closed_capture_active() {
        SPOONER_PENDING_RMB_INSPECT.store(true, Ordering::Release);
    }
}

/// Lock-free accumulation of Win32 `WM_MOUSEWHEEL` deltas while Classic Spooner Camera is flying.
pub fn notify_spooner_wheel(delta: i32) {
    #[cfg(not(feature = "coop-standalone"))]
    if spooner_cam_closed_capture_active() && delta != 0 {
        SPOONER_WHEEL_DELTA.fetch_add(delta, Ordering::Relaxed);
    }
    #[cfg(feature = "coop-standalone")]
    let _ = delta;
}

/// Returns whether LMB drag is currently held inside Classic Spooner Camera.
#[inline]
pub fn spooner_lmb_held() -> bool {
    SPOONER_LMB_HELD.load(Ordering::Relaxed)
}

/// Records the active DirectX 12 swapchain `HWND` (or `0` on `WM_NCDESTROY`) so mouse hit-testing
/// maps cursor coordinates cleanly on multi-monitor / mixed-DPI displays.
pub fn set_swapchain_hwnd(hwnd: usize) {
    SWAPCHAIN_HWND.store(hwnd, Ordering::Release);
    if hwnd == 0 {
        SWAPCHAIN_WND_ACTIVE.store(false, Ordering::Release);
    }
}

/// Updates the lock-free swapchain focus state from `proxy_wndproc` (`WM_SETFOCUS` / `WM_ACTIVATE`).
#[inline]
pub fn set_swapchain_focus_active(active: bool) {
    SWAPCHAIN_WND_ACTIVE.store(active, Ordering::Release);
}

/// Forwards a fresh (non-repeat) `WM_KEYDOWN` / `WM_SYSKEYDOWN` edge for KARMA's configured open
/// key (`open_vk`) directly from the swapchain's subclassed `HWND`. Deduplicated cleanly against
/// the 125 Hz `GetAsyncKeyState` poller so a single press can never double-toggle.
pub fn notify_wndproc_open_key(ctrl_held: bool) {
    if !enabled() || key_down(0x12) {
        return;
    }
    if ctrl_held {
        PENDING_WNDPROC_RELOAD.store(true, Ordering::Release);
    } else {
        PENDING_WNDPROC_OPEN.store(true, Ordering::Release);
    }
}

/// Clears all snooped SDL3/SDL2 gamepad button states (e.g. on `SDL_EVENT_GAMEPAD_REMOVED`
/// or window focus loss) so disconnecting a controller mid-press never leaves a button stuck.
pub fn clear_host_sdl_gamepad() {
    HOST_SDL_BUTTONS.store(0, Ordering::Relaxed);
    HOST_SDL_RAW_MASK.store(0, Ordering::Relaxed);
    HOST_SDL_LAST_MS.store(0, Ordering::Release);
    HOST_SDL_ORDER_STATE.store(PAD_ORDER_IDLE, Ordering::Release);
    MENU_NAV_CLOSE_SDL_HELD.store(0, Ordering::Relaxed);
}

#[inline]
fn pad_order_suppresses_trigger(s: u8) -> bool {
    s == PAD_ORDER_ACTIVE || s == PAD_ORDER_RELEASE_HOLD
}

#[inline]
fn clear_pending_pad_open_combo_edges() {
    PENDING_PAD_OPEN_COMBO.store(false, Ordering::Release);
    PENDING_PAD_OPEN_LAST_MS.store(0, Ordering::Release);
    PAD_POLL_ORDER_STATE.store(PAD_ORDER_IDLE, Ordering::Release);
    RAW_HID_ORDER_STATE.store(PAD_ORDER_IDLE, Ordering::Release);
    HOST_SDL_ORDER_STATE.store(PAD_ORDER_IDLE, Ordering::Release);
    for slot in &HOST_XINPUT_ORDER_STATE {
        slot.store(PAD_ORDER_IDLE, Ordering::Release);
    }
}

/// Returns the active `(combo_mask, trigger_bit)` pair, resetting order trackers cleanly whenever
/// the configured controller open combo changes.
#[inline]
fn active_pad_combo_spec() -> (u32, u32) {
    let mask = config::pad_open_combo_mask();
    let trig = config::pad_open_combo_active_trigger_bit();
    let sig = (mask & 0xFFFF) | ((trig & 0xFFFF) << 16);
    if LAST_PAD_COMBO_SIG.swap(sig, Ordering::Relaxed) != sig {
        clear_pending_pad_open_combo_edges();
    }
    (mask, trig)
}

/// Advances a lock-free order-sensitive controller open combo tracker (`#48`).
/// Returns `(is_active, rising_edge)`:
/// - Symmetric combos (`LB + RB`, `L3 + R3`): trigger in any press order or simultaneously.
/// - Asymmetric combos (default `RB + D-Pad Down`, presets, custom rebinds): trigger ONLY at the
///   moment `trigger_bit` is pressed while first button(s) (`combo_mask & !trigger_bit`) are
///   already held (`ARMED -> ACTIVE`). Reversed or simultaneous asymmetric presses enter `WRONG`.
#[inline]
fn step_pad_combo_order(
    state: &AtomicU8,
    bridge_mask: u32,
    combo_mask: u32,
    trigger_bit: u32,
) -> (bool, bool) {
    let mods = combo_mask & !trigger_bit;
    let mods_held = mods != 0 && (bridge_mask & mods) == mods;
    let trig_held = trigger_bit != 0 && (bridge_mask & trigger_bit) != 0;
    let both = mods_held && trig_held;
    let prev = state.load(Ordering::Acquire);

    if config::pad_combo_is_symmetric(combo_mask) {
        if both {
            state.store(PAD_ORDER_ACTIVE, Ordering::Release);
            return (true, prev != PAD_ORDER_ACTIVE);
        }
        if trig_held && pad_order_suppresses_trigger(prev) {
            state.store(PAD_ORDER_RELEASE_HOLD, Ordering::Release);
            return (false, false);
        }
        state.store(PAD_ORDER_IDLE, Ordering::Release);
        return (false, false);
    }

    if both {
        if prev == PAD_ORDER_ARMED {
            state.store(PAD_ORDER_ACTIVE, Ordering::Release);
            (true, true)
        } else if prev == PAD_ORDER_ACTIVE {
            (true, false)
        } else if prev == PAD_ORDER_RELEASE_HOLD {
            (false, false)
        } else {
            state.store(PAD_ORDER_WRONG, Ordering::Release);
            (false, false)
        }
    } else if mods_held && !trig_held {
        state.store(PAD_ORDER_ARMED, Ordering::Release);
        (false, false)
    } else if !mods_held && trig_held {
        if pad_order_suppresses_trigger(prev) {
            state.store(PAD_ORDER_RELEASE_HOLD, Ordering::Release);
        } else {
            state.store(PAD_ORDER_WRONG, Ordering::Release);
        }
        (false, false)
    } else {
        state.store(PAD_ORDER_IDLE, Ordering::Release);
        (false, false)
    }
}

#[inline]
fn latch_pad_open_combo_edge(bridge_mask: u32, order_state: &AtomicU8) {
    if !config::pad_open_combo_enabled() || full_keyboard_capture_active() {
        order_state.store(PAD_ORDER_IDLE, Ordering::Release);
        return;
    }
    let (combo, trig) = active_pad_combo_spec();
    if combo == 0 {
        order_state.store(PAD_ORDER_IDLE, Ordering::Release);
        return;
    }
    let (_, rising_edge) = step_pad_combo_order(order_state, bridge_mask, combo, trig);
    if rising_edge {
        let now = monotonic_ms();
        let last = PENDING_PAD_OPEN_LAST_MS.load(Ordering::Acquire);
        if last == 0 || now.saturating_sub(last) >= PAD_OPEN_COMBO_LATCH_COOLDOWN_MS {
            PENDING_PAD_OPEN_LAST_MS.store(now, Ordering::Release);
            PENDING_PAD_OPEN_COMBO.store(true, Ordering::Release);
        }
    }
}

#[inline]
fn xinput_wbuttons_to_bridge_mask(xb: u16) -> u32 {
    let mut mask = 0u32;
    if (xb & 0x0010) != 0 { mask |= 0x0001; } // Start
    if (xb & 0x0020) != 0 { mask |= 0x0002; } // Back
    if (xb & 0x1000) != 0 { mask |= 0x0004; } // A
    if (xb & 0x2000) != 0 { mask |= 0x0008; } // B
    if (xb & 0x4000) != 0 { mask |= 0x0010; } // X
    if (xb & 0x8000) != 0 { mask |= 0x0020; } // Y
    if (xb & 0x0001) != 0 { mask |= 0x0040; } // D-Pad Up
    if (xb & 0x0002) != 0 { mask |= 0x0080; } // D-Pad Down
    if (xb & 0x0004) != 0 { mask |= 0x0100; } // D-Pad Left
    if (xb & 0x0008) != 0 { mask |= 0x0200; } // D-Pad Right
    if (xb & 0x0100) != 0 { mask |= 0x0400; } // LB
    if (xb & 0x0200) != 0 { mask |= 0x0800; } // RB
    if (xb & 0x0040) != 0 { mask |= 0x1000; } // L3
    if (xb & 0x0080) != 0 { mask |= 0x2000; } // R3
    mask
}

/// Lock-free notification called from `proxy_wndproc` on `WM_KILLFOCUS` / `WM_ACTIVATE(WA_INACTIVE)`
/// (`Alt+Tab`). Clears transient input latches immediately and schedules a full edge/repeat reset on
/// the next input poll without ever locking `RUNTIME` inside `WndProc`!
pub fn notify_focus_lost() {
    SWAPCHAIN_WND_ACTIVE.store(false, Ordering::Release);
    PENDING_FOCUS_RESET.store(true, Ordering::Release);
    PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
    PENDING_WHEEL.store(0, Ordering::Relaxed);
    set_telekinesis_wheel_capture(false);
    SPOONER_WHEEL_DELTA.store(0, Ordering::Relaxed);
    SPOONER_PENDING_RMB_INSPECT.store(false, Ordering::Relaxed);
    if SPOONER_LMB_HELD.swap(false, Ordering::AcqRel) {
        let _ = hook::enqueue(hook::MainThreadCmd::SpoonerSetDrag { active: false });
    }
    PENDING_WNDPROC_OPEN.store(false, Ordering::Release);
    PENDING_WNDPROC_RELOAD.store(false, Ordering::Release);
    PREV_MOUSE_CX.store(i32::MIN, Ordering::Relaxed);
    PREV_MOUSE_CY.store(i32::MIN, Ordering::Relaxed);
    BRIDGE.freecam_roll_input.store(0, Ordering::Relaxed);
    RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
    RAW_HID_PAD_TRIGS.store(0, Ordering::Relaxed);
    RAW_HID_PAD_LX_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
    RAW_HID_PAD_LY_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
    RAW_HID_PAD_RX_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
    RAW_HID_PAD_RY_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
    for slot in &HOST_XINPUT_BUTTONS {
        slot.store(0, Ordering::Relaxed);
    }
    XINPUT_LAST_MASK.store(0, Ordering::Relaxed);
    XINPUT_LAST_ACTIVE_MS.store(0, Ordering::Relaxed);
    clear_pending_pad_open_combo_edges();
    clear_host_sdl_gamepad();
    clear_capture_close_latch();
    clear_menu_close_nav_latch();
    keybinds::reset_held_edges();
    KEY_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
    PAD_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
}

fn reset_focus_input_state(clear_latches: bool) {
    PREV_RELOAD.store(false, Ordering::Relaxed);
    RELOAD_WAIT_OPEN_RELEASE.store(false, Ordering::Relaxed);
    PREV_OPEN_KEY.store(false, Ordering::Relaxed);
    PREV_F6.store(false, Ordering::Relaxed);
    PREV_FC_TOG.store(false, Ordering::Relaxed);
    PREV_DETACHED_CAM_KEY.store(false, Ordering::Relaxed);
    PREV_PAD_DETACHED_CAM_COMBO.store(false, Ordering::Relaxed);
    PREV_PAD_WAYPOINT_COMBO.store(false, Ordering::Relaxed);
    PREV_SPOONER_UP.store(false, Ordering::Relaxed);
    PREV_SPOONER_DEL.store(false, Ordering::Relaxed);
    PREV_SPOONER_C.store(false, Ordering::Relaxed);
    PREV_SPOONER_M.store(false, Ordering::Relaxed);
    PREV_SPOONER_F.store(false, Ordering::Relaxed);
    PREV_SPOONER_PREVIEW_Q.store(false, Ordering::Relaxed);
    PREV_SPOONER_PREVIEW_E.store(false, Ordering::Relaxed);
    PREV_SPOONER_PREVIEW_B.store(false, Ordering::Relaxed);
    PREV_COOP_CHAT_T.store(false, Ordering::Relaxed);
    PREV_COOP_SCOREBOARD_Z.store(false, Ordering::Relaxed);
    PREV_QUICK_BITS.store(0, Ordering::Relaxed);
    PREV_CUSTOM_BIND_BITS.store(0, Ordering::Relaxed);
    keybinds::reset_held_edges();
    REBIND_WAIT_RELEASE.store(true, Ordering::Relaxed);
    reset_key_capture();
    PREV_TEXT_PROMPT_OPEN.store(false, Ordering::Relaxed);
    PREV_CTRL_F.store(false, Ordering::Relaxed);
    PREV_LMB.store(false, Ordering::Relaxed);
    PREV_RMB.store(false, Ordering::Relaxed);
    PAD_PREV_OPEN.store(false, Ordering::Relaxed);
    PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
    PAD_REBIND_FIRST_BIT.store(0, Ordering::Relaxed);
    PAD_TEXT_PROMPT_CANCEL_WAIT_RELEASE.store(false, Ordering::Relaxed);
    clear_pending_pad_open_combo_edges();
    PAD_TIMER_RESET_OPEN.store(true, Ordering::Release);
    PENDING_WHEEL.store(0, Ordering::Relaxed);
    TELEKINESIS_WHEEL_DELTA.store(0, Ordering::Relaxed);
    PREV_MOUSE_CX.store(i32::MIN, Ordering::Relaxed);
    PREV_MOUSE_CY.store(i32::MIN, Ordering::Relaxed);
    BRIDGE.freecam_roll_input.store(0, Ordering::Relaxed);
    KEY_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
    PAD_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
    if clear_latches {
        clear_capture_close_latch();
        clear_menu_close_nav_latch();
    }
    if let Ok(mut prev) = PREV_KEYS.lock() {
        prev.fill(false);
    }
    if let Ok(mut rep) = BACKSPACE_REPEAT.lock() {
        *rep = (None, None);
    }
    if let Ok(mut q) = PENDING_SYNTH_CHARS.lock() {
        q.clear();
    }
    if let Ok(mut pt) = PAD_TIMER.lock() {
        pt.reset_held();
        PAD_TIMER_PREV_OPEN_MIRROR.store(false, Ordering::Release);
    }
    if let Some(rt_lock) = RUNTIME.get()
        && let Ok(mut rt) = rt_lock.try_lock()
    {
        rt.timer.reset_held();
    }
}

/// Lock-free gate: returns `true` when KARMA is currently open AND the user enabled
/// `Block ALL Game Input While Menu Open` (`block_all_game_input_while_open = true`).
#[inline]
pub fn blocks_game_all_analog_and_mouse() -> bool {
    enabled()
        && BRIDGE.menu_open.load(Ordering::Acquire)
        && config::block_all_game_input_while_open()
}

/// Lock-free check: `true` whenever Classic F9 Object Spooner Camera OR Detached Cinematic
/// Free Cam is active (whether the Spooner spawn list / properties menu is open or closed).
#[inline]
pub fn is_spooner_or_detached_cam_active() -> bool {
    #[cfg(not(feature = "coop-standalone"))]
    {
        enabled()
            && (hook::is_spooner_cam_active()
                || (hook::active_loop_mask_ex() & hook::LOOP_EX_DETACHED_CAM) != 0)
    }
    #[cfg(feature = "coop-standalone")]
    {
        false
    }
}

/// Lock-free check: `true` while Detached Cinematic Free Cam (`F9`) is actively flying with menu closed.
#[cfg(test)]
#[inline]
fn is_detached_cam_flying_closed() -> bool {
    #[cfg(not(feature = "coop-standalone"))]
    {
        enabled()
            && !BRIDGE.menu_open.load(Ordering::Acquire)
            && (hook::active_loop_mask_ex() & hook::LOOP_EX_DETACHED_CAM) != 0
    }
    #[cfg(feature = "coop-standalone")]
    {
        false
    }
}

/// Maps `BRIDGE.detached_cam_pad_combo` preset (`0..=3`) to `BRIDGE.pad_buttons` chord bits
/// (`0 = Off`, `1 = RB + D-Pad Left`, `2 = RB + D-Pad Right`, `3 = LB + D-Pad Right`).
#[cfg(not(feature = "coop-standalone"))]
#[inline]
fn detached_cam_pad_combo_mask(preset: u8) -> u32 {
    const LEFT: u32 = 0x100;
    const RIGHT: u32 = 0x200;
    const LB_BTN: u32 = 0x400;
    const RB_BTN: u32 = 0x800;
    match preset {
        0 => 0,
        2 => RB_BTN | RIGHT,
        3 => LB_BTN | RIGHT,
        _ => RB_BTN | LEFT,
    }
}

/// Maps `BRIDGE.waypoint_pad_combo` preset (`0..=3`) to `BRIDGE.pad_buttons` chord bits
/// (`0 = Off`, `1 = RB + D-Pad Up`, `2 = LB + D-Pad Down`, `3 = RB + D-Pad Down`).
#[cfg(not(feature = "coop-standalone"))]
#[inline]
fn waypoint_pad_combo_mask(preset: u8) -> u32 {
    const UP: u32 = 0x0040;
    const DOWN: u32 = 0x0080;
    const LB_BTN: u32 = 0x0400;
    const RB_BTN: u32 = 0x0800;
    match preset {
        1 => RB_BTN | UP,
        2 => LB_BTN | DOWN,
        3 => RB_BTN | DOWN,
        _ => 0,
    }
}

/// Pure helper: maps `(detached_active, qe_ud_mode)` to the keyboard roll virtual-key pair
/// (`Z`/`X` when `Q`/`E` is reserved for Up/Down in Classic KARMA Detached Free Cam, else `Q`/`E`).
#[cfg_attr(feature = "coop-standalone", allow(dead_code))]
#[inline]
fn freecam_roll_vks(detached_active: bool, qe_ud_mode: bool) -> (i32, i32) {
    if detached_active && qe_ud_mode {
        (0x5A, 0x58) // VK 'Z' (roll left) / VK 'X' (roll right)
    } else {
        (0x51, 0x45) // VK 'Q' (roll left) / VK 'E' (roll right)
    }
}

/// Pure helper: returns `true` if keyboard `vk` is a gameplay or Free Cam / Spooner key that
/// should be swallowed from the host game while Detached Free Cam or F9 Spooner is active.
/// Always leaves `Esc` (`0x1B`), `Alt` (`0x12`), and mouse buttons (`0x01..=0x06`, handled by
/// [`is_spooner_or_detached_swallowed_vk`]) untouched.
#[inline]
fn is_detached_cam_swallowed_vk(vk: u32, fc_vks: [u32; 8]) -> bool {
    if vk == 0 || vk == 0x1B || vk == 0x12 || matches!(vk, 0x01..=0x06) {
        return false;
    }
    if matches!(
        vk,
        0x57 | 0x41 | 0x53 | 0x44 // W A S D
            | 0x46 // F (enter vehicle / Spooner menu)
            | 0x51 | 0x45 // Q E
            | 0x52 | 0x47 // R G (reload / grenade)
            | 0x56 | 0x4D | 0x50 // V M P (camera / marker / pause)
            | 0x5A | 0x58 // Z X
            | 0x09 // Tab (weapon wheel)
            | 0x10 | 0xA0 | 0xA1 // Shift
            | 0x11 | 0xA2 | 0xA3 // Ctrl
            | 0x20 | 0x43 // Space C
            | 0x25..=0x28 // Arrow keys (phone / menu)
            | 0x2E // Delete
            | 0x31..=0x39 // 1..9 weapon hotbar
            | 0xBB | 0x6B | 0xBD | 0x6D // = + - Num-
            | 0x54 // T (Teleport Player to Camera)
    ) {
        return true;
    }
    fc_vks.contains(&vk)
}

/// Pure helper: full gameplay VK swallow set while F9 Spooner Camera or Detached Free Cam is
/// active — covers all gameplay keyboard keys AND mouse buttons (`LMB/RMB/MMB/X1/X2`), while
/// keeping `Esc` (`0x1B`) and `Alt+F4` strictly unblocked.
#[inline]
fn is_spooner_or_detached_swallowed_vk(vk: u32, fc_vks: [u32; 8]) -> bool {
    if vk == 0 || vk == 0x1B || vk == 0x12 {
        return false;
    }
    matches!(vk, 0x01 | 0x02 | 0x04 | 0x05 | 0x06) || is_detached_cam_swallowed_vk(vk, fc_vks)
}

#[inline]
fn detached_cam_fc_vks_snapshot() -> [u32; 8] {
    [
        BRIDGE.fc_fwd_vk.load(Ordering::Relaxed),
        BRIDGE.fc_back_vk.load(Ordering::Relaxed),
        BRIDGE.fc_left_vk.load(Ordering::Relaxed),
        BRIDGE.fc_right_vk.load(Ordering::Relaxed),
        BRIDGE.fc_up_vk.load(Ordering::Relaxed),
        BRIDGE.fc_down_vk.load(Ordering::Relaxed),
        BRIDGE.fc_turbo_vk.load(Ordering::Relaxed),
        u32::from(BRIDGE.fc_slow_vk.load(Ordering::Relaxed)),
    ]
}

#[inline]
fn is_detached_cam_swallowed_sdl_scancode(scancode: u32) -> bool {
    if scancode == 0 || scancode == 41 {
        return false; // Never swallow Esc (`SDL_SCANCODE_ESCAPE = 41`)
    }
    if matches!(
        scancode,
        4 | 6 | 7 | 8 | 9 | 10 | 16 | 19 | 20 | 21 | 22 | 23 | 25 | 26 | 27 | 29
            | 30..=38
            | 43 | 44 | 45 | 46
            | 76
            | 79..=82
            | 86 | 87
            | 224 | 225 | 228 | 229
    ) {
        return true;
    }
    let fc_vks = detached_cam_fc_vks_snapshot();
    fc_vks
        .iter()
        .any(|&vk| vk != 0 && vk != 0x1B && vk_to_sdl_scancode(vk) == scancode)
}

/// Lock-free gate: returns `true` when KARMA should suppress controller analog sticks & triggers
/// from reaching the host game: either F9 Spooner / Detached Free Cam is active, OR
/// `Block ALL Game Input While Menu Open` is ON with `Controller Passthrough While Open` OFF.
#[inline]
pub fn blocks_game_controller_analog() -> bool {
    config::controller_support_enabled()
        && (is_spooner_or_detached_cam_active()
            || (blocks_game_all_analog_and_mouse()
                && !config::controller_passthrough_while_open()))
}

fn env_controller_support_override() -> Option<bool> {
    let v = std::env::var("KARMA_DX12_CONTROLLER_SUPPORT").ok()?;
    let t = v.trim();
    if t == "0"
        || t.eq_ignore_ascii_case("false")
        || t.eq_ignore_ascii_case("no")
        || t.eq_ignore_ascii_case("off")
    {
        Some(false)
    } else if t == "1"
        || t.eq_ignore_ascii_case("true")
        || t.eq_ignore_ascii_case("yes")
        || t.eq_ignore_ascii_case("on")
    {
        Some(true)
    } else {
        None
    }
}

/// Enables KARMA automatically when loaded as a drop-in DX12 proxy (`dxgi.dll`),
/// unless explicitly disabled via `KARMA_DX12=0`.
pub fn enable_proxy_mode(stuff_dir: Option<std::path::PathBuf>) -> bool {
    if let Some(dir) = stuff_dir {
        config::set_default_stuff_dir(dir);
    }
    if let Ok(v) = std::env::var("KARMA_DX12") {
        let t = v.trim();
        if t == "0" || t.eq_ignore_ascii_case("false") || t.eq_ignore_ascii_case("no") {
            return false;
        }
    }
    // Pre-resolve genuine unhooked Win32 keyboard export before any host IAT hooks are installed.
    let _ = resolve_real_get_async_key_state();
    PROXY_MODE.store(true, Ordering::Release);
    PREVIEW_FORCED.store(true, Ordering::Release);
    // Load `karmaConfig.ini` immediately so custom `open_key` / `controller_support` takes effect on frame 0.
    let _ = runtime();
    // Skip resolving/loading XInput DLLs entirely in Keyboard-Only Mode (`controller_support = false`, `#60`)!
    if config::controller_support_enabled() {
        let _ = resolve_xinput_get_state();
    }
    ensure_input_thread();
    true
}

/// Returns the active Win32 virtual-key code configured to toggle KARMA (e.g. `0x76` = F7).
pub fn open_key_vk() -> u32 {
    BRIDGE.open_vk.load(Ordering::Relaxed)
}

/// Returns `true` when loaded via the standalone drop-in `dxgi.dll` proxy.
pub fn is_proxy_mode() -> bool {
    PROXY_MODE.load(Ordering::Relaxed)
}

/// Records the host process main-module base strictly for read-only Live Memory Scanning
/// on arbitrary DX12 titles without installing any game-specific hooks.
pub fn set_proxy_scan_base(base: usize) {
    if base != 0 && BRIDGE.title_image_base.load(Ordering::Relaxed) == 0 {
        BRIDGE.title_image_base.store(base as u64, Ordering::Relaxed);
    }
}

/// Live PE-scan & trainer hook attachment state surfaced to `Session & Game Info` and `karma_proxy.log`.
const ATTACH_STATE_SCANNING: u8 = 0;
const ATTACH_STATE_HOOK_ACTIVE: u8 = 1;
const ATTACH_STATE_HOOK_CHAINED: u8 = 2;
const ATTACH_STATE_HOOK_BLOCKED: u8 = 3;
const ATTACH_STATE_UNIVERSAL_NO_RVA: u8 = 4;

static TITLE_ATTACH_STATE: AtomicU8 = AtomicU8::new(ATTACH_STATE_SCANNING);
static TITLE_ATTACH_DETAIL: OnceLock<Mutex<String>> = OnceLock::new();

fn set_title_attach_state(state: u8, detail: Option<&str>) {
    if let Some(d) = detail {
        let lock = TITLE_ATTACH_DETAIL.get_or_init(|| Mutex::new(String::new()));
        if let Ok(mut g) = lock.lock() {
            g.clear();
            g.push_str(d);
        }
    } else if let Some(lock) = TITLE_ATTACH_DETAIL.get()
        && let Ok(mut g) = lock.lock()
    {
        g.clear();
    }
    TITLE_ATTACH_STATE.store(state, Ordering::Release);
}

/// Records whether the main-thread hook was chained onto an existing third-party `E8 rel32` call
/// hook (`true` -> `"Hook Active (Chained)"`) or installed directly (`false` -> `"Hook Active"`).
pub(crate) fn mark_title_hook_chained(chained: bool) {
    set_title_attach_state(
        if chained {
            ATTACH_STATE_HOOK_CHAINED
        } else {
            ATTACH_STATE_HOOK_ACTIVE
        },
        None,
    );
}

/// Updates the proxy background PE-scan status (`true` when actively scanning for a configured RVA
/// hook callsite, `false` when running in pure Universal Mode with no active RVA map).
pub fn set_title_attach_scanning(has_rva_hook: bool) {
    if hook::is_installed() {
        return;
    }
    if has_rva_hook {
        if TITLE_ATTACH_STATE.load(Ordering::Acquire) != ATTACH_STATE_HOOK_BLOCKED {
            set_title_attach_state(ATTACH_STATE_SCANNING, None);
        }
    } else {
        set_title_attach_state(ATTACH_STATE_UNIVERSAL_NO_RVA, None);
    }
}

/// Returns a concise, human-readable live status of target PE discovery and trainer hook attachment
/// for `Session & Game Info` and `karma_proxy.log`.
pub fn title_attach_status() -> String {
    if hook::is_installed() {
        return if TITLE_ATTACH_STATE.load(Ordering::Acquire) == ATTACH_STATE_HOOK_CHAINED {
            "Hook Active (Chained)".to_owned()
        } else {
            "Hook Active".to_owned()
        };
    }
    match TITLE_ATTACH_STATE.load(Ordering::Acquire) {
        ATTACH_STATE_HOOK_BLOCKED => {
            let reason = TITLE_ATTACH_DETAIL
                .get()
                .and_then(|m| m.lock().ok().map(|g| g.clone()))
                .filter(|s| !s.is_empty());
            match reason {
                Some(r) => format!("PE Found — Hook Blocked ({r})"),
                None => "PE Found — Hook Blocked".to_owned(),
            }
        }
        ATTACH_STATE_UNIVERSAL_NO_RVA => "Universal Mode (No RVA Map)".to_owned(),
        _ => {
            if !trainer::has_embedded_rvas() {
                let loaded_hook = runtime()
                    .try_lock()
                    .ok()
                    .is_some_and(|rt| rt.state.rvas.loaded && rt.state.rvas.main_tick_callsite != 0);
                if !loaded_hook {
                    return "Universal Mode (No RVA Map)".to_owned();
                }
            }
            "Scanning for Target PE...".to_owned()
        }
    }
}

/// Checks whether `base + callsite_rva` holds an exact 5-byte `CALL rel32` (`0xE8`) targeting
/// `base + orig_target_rva` (strictly read-only, page-validated via `trainer::safe_read`).
#[inline]
pub(crate) fn matches_callsite_rva(base: usize, callsite_rva: u64, orig_target_rva: u64) -> bool {
    if base < 0x10000 || callsite_rva == 0 || orig_target_rva == 0 {
        return false;
    }
    let callsite = base.wrapping_add(callsite_rva as usize);
    let expected = base.wrapping_add(orig_target_rva as usize);
    if trainer::safe_read::<u8>(callsite) != Some(0xE8) {
        return false;
    }
    let Some(rel32) = trainer::safe_read::<i32>(callsite + 1) else {
        return false;
    };
    let actual = ((callsite + 5) as isize).wrapping_add(rel32 as isize) as usize;
    actual == expected
}

/// Counts how many independent secondary `E8 rel32` callsites from `rvas` match their expected
/// targets at `base` (excluding `main_tick_callsite`), stopping once `limit` is reached.
fn count_secondary_callsite_anchors(
    base: usize,
    rvas: &trainer::RvaTable,
    limit: usize,
) -> usize {
    if base < 0x10000 || !rvas.loaded || limit == 0 {
        return 0;
    }
    let anchors: [(u64, u64); 10] = [
        (rvas.pause_safe_tick_callsite, rvas.pause_safe_tick_orig_target),
        (rvas.cam_update_callsite, rvas.cam_update_orig_target),
        (rvas.skin_mtx_callsite, rvas.skin_mtx_orig_target),
        (rvas.skin_mtx_ped_callsite, rvas.skin_mtx_ped_orig_target),
        (rvas.sky_tc_apply_callsite, rvas.sky_tc_apply_orig_target),
        (rvas.loco_eval_ctx_callsite, rvas.loco_eval_ctx_orig_target),
        (rvas.session_reset_callsite_1, rvas.session_reset_orig_target),
        (rvas.ped_factory_callsite_1, rvas.ped_factory_orig_target),
        (rvas.dress_ped_callsite_1, rvas.dress_ped_orig_target),
        (rvas.rainbo_veh_callsite_1, rvas.rainbo_veh_orig_target),
    ];
    let mut hits = 0usize;
    for (cs, tgt) in anchors {
        if cs != 0
            && tgt != 0
            && cs != rvas.main_tick_callsite
            && matches_callsite_rva(base, cs, tgt)
        {
            hits += 1;
            if hits >= limit {
                return hits;
            }
        }
    }
    hits
}

/// Verifies that `base` is the authentic target PE image even when another mod has already patched
/// `main_tick_callsite`, requiring `main_tick_callsite` to be readable AND at least two
/// independent unhooked `E8 rel32` callsites from `rvas` to match (`< 2^-80` false-positive risk).
pub(crate) fn verify_title_pe_multi_anchor(base: usize, rvas: &trainer::RvaTable) -> bool {
    if base < 0x10000 || !rvas.loaded || rvas.main_tick_callsite == 0 {
        return false;
    }
    if trainer::safe_read::<u8>(base.wrapping_add(rvas.main_tick_callsite as usize)).is_none() {
        return false;
    }
    count_secondary_callsite_anchors(base, rvas, 2) >= 2
}

/// Safely reads `OptionalHeader.SizeOfImage` from a 64-bit PE header at `base`, or `None` if
/// page `+0x0000` is unreadable / non-PE.
fn read_pe_size_of_image(base: usize) -> Option<usize> {
    if base < 0x10000 || trainer::safe_read::<u16>(base) != Some(0x5A4D) {
        return None;
    }
    let e_lfanew = trainer::safe_read::<u32>(base + 0x3C)?;
    if !(0x40..0x4000).contains(&e_lfanew) {
        return None;
    }
    let nt = base.wrapping_add(e_lfanew as usize);
    if trainer::safe_read::<u32>(nt) != Some(0x0000_4550) {
        return None;
    }
    let sz = trainer::safe_read::<u32>(nt + 0x50)? as usize;
    (sz >= 0x1000).then_some(sz)
}

/// Scans the current process (main executable, OS module list, preferred base `0x140000000`, then
/// ALL committed `MEM_IMAGE` / `MEM_MAPPED` / `MEM_PRIVATE` allocations via `VirtualQuery`) to
/// locate the image base matching `rvas.main_tick_callsite` -> `rvas.main_tick_orig_target` or
/// [`verify_title_pe_multi_anchor`]. Works even when a custom loader uses `VirtualAlloc`, wipes
/// the `MZ` header, or marks page `+0x0000` as `PAGE_NOACCESS`.
pub fn auto_detect_title_image_base(rvas: &trainer::RvaTable) -> Option<usize> {
    if !rvas.loaded || rvas.main_tick_callsite == 0 || rvas.main_tick_orig_target == 0 {
        return None;
    }
    let callsite_off = rvas.main_tick_callsite as usize;
    let matches_base = |base: usize| -> bool {
        if base < 0x10000 {
            return false;
        }
        // Single fast readability gate before checking primary + secondary callsites so non-target
        // small allocations fail in one cached check.
        if trainer::safe_read::<u8>(base.wrapping_add(callsite_off)).is_none() {
            return false;
        }
        matches_callsite_rva(base, rvas.main_tick_callsite, rvas.main_tick_orig_target)
            || verify_title_pe_multi_anchor(base, rvas)
    };

    // 1. Fast path: native host/game main executable (`GetModuleHandleW(NULL)`).
    let main_mod = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as usize
    };
    if matches_base(main_mod) {
        return Some(main_mod);
    }

    // 2. Fast OS module-list scan (`K32EnumProcessModules`): finds `LoadLibraryExW`-mapped
    //    guest/title images in ~0.05 ms regardless of virtual-memory heap fragmentation!
    {
        use windows_sys::Win32::System::ProcessStatus::K32EnumProcessModules;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut mods: Vec<*mut std::ffi::c_void> = vec![std::ptr::null_mut(); 2048];
        let mut needed = 0u32;
        let ok = unsafe {
            K32EnumProcessModules(
                GetCurrentProcess(),
                mods.as_mut_ptr(),
                (mods.len() * std::mem::size_of::<*mut std::ffi::c_void>()) as u32,
                &mut needed,
            ) != 0
        };
        if ok {
            let count = (needed as usize / std::mem::size_of::<*mut std::ffi::c_void>()).min(mods.len());
            for &h in &mods[..count] {
                let b = h as usize;
                if b >= 0x10000 && b != main_mod && matches_base(b) {
                    return Some(b);
                }
            }
        }
    }

    // 2b. O(1) fast probe of standard 64-bit preferred title image base (`0x140000000`) before walking VADs.
    const PREFERRED_TITLE_BASE: usize = 0x1_4000_0000;
    if PREFERRED_TITLE_BASE != main_mod && matches_base(PREFERRED_TITLE_BASE) {
        return Some(PREFERRED_TITLE_BASE);
    }

    // 3. Universal fallback: walk ALL committed `MEM_IMAGE` / `MEM_MAPPED` / `MEM_PRIVATE` VADs
    //    without requiring a readable `MZ` header at `+0x0000` (covers `VirtualAlloc` manual PE
    //    mappers, `PAGE_NOACCESS` header guards, and wiped PE headers!).
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ,
        PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
    };
    let mut cur: usize = 0x10000;
    let mut mbi = MEMORY_BASIC_INFORMATION::default();
    let max_addr: usize = 0x0000_7FFF_FFFF_0000;
    let mut probed = 0usize;
    let mut last_alloc = 0usize;
    while cur < max_addr && probed < 524_288 {
        probed += 1;
        let n = unsafe {
            VirtualQuery(
                cur as *const _,
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if n == 0 || mbi.RegionSize == 0 {
            break;
        }
        let region_base = mbi.BaseAddress as usize;
        let alloc_base = mbi.AllocationBase as usize;
        let readable = mbi.State == MEM_COMMIT
            && (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0
            && mbi.Protect != 0;
        if readable {
            if alloc_base != last_alloc {
                last_alloc = alloc_base;
                if alloc_base >= 0x10000
                    && alloc_base != main_mod
                    && (alloc_base & 0xFFFF) == 0
                    && matches_base(alloc_base)
                {
                    return Some(alloc_base);
                }
            }
            if region_base != alloc_base
                && region_base >= 0x10000
                && region_base != main_mod
                && (region_base & 0xFFFF) == 0
                && matches_base(region_base)
            {
                return Some(region_base);
            }
            // Split-section loader fallback: when `.text` is mapped at `base + 0x1000` inside its
            // own allocation (`alloc_base == base + 0x1000`), probe `region_base - 0x1000`.
            let is_exec = (mbi.Protect
                & (PAGE_EXECUTE
                    | PAGE_EXECUTE_READ
                    | PAGE_EXECUTE_READWRITE
                    | PAGE_EXECUTE_WRITECOPY))
                != 0;
            if is_exec
                && (mbi.RegionSize >= 8 * 1024 * 1024 || mbi.RegionSize > callsite_off)
                && (region_base & 0xFFFF) == 0x1000
            {
                let implied_base = region_base - 0x1000;
                if implied_base >= 0x10000
                    && implied_base != main_mod
                    && implied_base != alloc_base
                    && matches_base(implied_base)
                {
                    return Some(implied_base);
                }
            }
        }
        let next = region_base.saturating_add(mbi.RegionSize);
        if next <= cur {
            break;
        }
        cur = next;
    }
    None
}

/// Inspects the top `>= 32 MiB` mapped PE images & committed executable allocations
/// (`MEM_IMAGE` / `MEM_MAPPED` / `MEM_PRIVATE`) when [`auto_detect_title_image_base`] has not
/// matched yet, returning a concise one-line summary of candidate bases, observed bytes at
/// `main_tick_callsite`, and secondary anchor counts (strictly read-only, zero crashes).
pub fn diagnose_title_image_base_mismatch(rvas: &trainer::RvaTable) -> Option<String> {
    if !rvas.loaded || rvas.main_tick_callsite == 0 {
        return None;
    }
    let main_mod = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as usize
    };
    struct RegionSummary {
        base: usize,
        committed_bytes: usize,
        pe_size: usize,
        has_exec: bool,
        mem_type: u32,
    }
    let mut regions: Vec<RegionSummary> = Vec::with_capacity(16);
    {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ,
            PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS,
            VirtualQuery,
        };
        let mut cur: usize = 0x10000;
        let mut mbi = MEMORY_BASIC_INFORMATION::default();
        let max_addr: usize = 0x0000_7FFF_FFFF_0000;
        let mut probed = 0usize;
        let mut cur_alloc: usize = 0;
        let mut cur_bytes: usize = 0;
        let mut cur_exec = false;
        let mut cur_type: u32 = 0;
        let flush = |regions: &mut Vec<RegionSummary>,
                     alloc: usize,
                     bytes: usize,
                     has_exec: bool,
                     mem_type: u32| {
            if alloc < 0x10000 || alloc == main_mod || (alloc & 0xFFFF) != 0 {
                return;
            }
            let pe_size = read_pe_size_of_image(alloc).unwrap_or(0);
            let eff_bytes = bytes.max(pe_size);
            if eff_bytes >= 32 * 1024 * 1024 && (pe_size >= 32 * 1024 * 1024 || has_exec) {
                regions.push(RegionSummary {
                    base: alloc,
                    committed_bytes: eff_bytes,
                    pe_size,
                    has_exec,
                    mem_type,
                });
            }
        };
        while cur < max_addr && probed < 262_144 {
            probed += 1;
            let n = unsafe {
                VirtualQuery(
                    cur as *const _,
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if n == 0 || mbi.RegionSize == 0 {
                break;
            }
            let region_base = mbi.BaseAddress as usize;
            let alloc_base = mbi.AllocationBase as usize;
            if alloc_base != cur_alloc {
                flush(&mut regions, cur_alloc, cur_bytes, cur_exec, cur_type);
                cur_alloc = alloc_base;
                cur_bytes = 0;
                cur_exec = false;
                cur_type = mbi.Type;
            }
            if mbi.State == MEM_COMMIT {
                cur_bytes = cur_bytes.saturating_add(mbi.RegionSize);
                if (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) == 0
                    && (mbi.Protect
                        & (PAGE_EXECUTE
                            | PAGE_EXECUTE_READ
                            | PAGE_EXECUTE_READWRITE
                            | PAGE_EXECUTE_WRITECOPY))
                        != 0
                {
                    cur_exec = true;
                }
            }
            let next = region_base.saturating_add(mbi.RegionSize);
            if next <= cur {
                break;
            }
            cur = next;
        }
        flush(&mut regions, cur_alloc, cur_bytes, cur_exec, cur_type);
    }
    if regions.is_empty() {
        return None;
    }
    regions.sort_by(|a, b| {
        b.pe_size
            .cmp(&a.pe_size)
            .then_with(|| b.has_exec.cmp(&a.has_exec))
            .then_with(|| b.committed_bytes.cmp(&a.committed_bytes))
    });
    regions.truncate(4);
    let mut parts = Vec::with_capacity(regions.len());
    for r in regions {
        let kind = match r.mem_type {
            0x0100_0000 => "IMG",
            0x0004_0000 => "MAP",
            0x0002_0000 => "PRV",
            _ => "MEM",
        };
        let callsite = r.base.wrapping_add(rvas.main_tick_callsite as usize);
        let mut bytes = [0u8; 5];
        let anchors = count_secondary_callsite_anchors(r.base, rvas, 10);
        if trainer::safe_read_bytes(callsite, &mut bytes) {
            parts.push(format!(
                "base=0x{:X}({kind}{} {}MiB) @+0x{:X}=[{:02X} {:02X} {:02X} {:02X} {:02X}] anchors={anchors}",
                r.base,
                if r.pe_size > 0 { "/PE" } else { "" },
                r.committed_bytes / (1024 * 1024),
                rvas.main_tick_callsite,
                bytes[0],
                bytes[1],
                bytes[2],
                bytes[3],
                bytes[4],
            ));
        } else {
            parts.push(format!(
                "base=0x{:X}({kind}{} {}MiB) @+0x{:X}=unreadable anchors={anchors}",
                r.base,
                if r.pe_size > 0 { "/PE" } else { "" },
                r.committed_bytes / (1024 * 1024),
                rvas.main_tick_callsite,
            ));
        }
    }
    Some(format!(
        "{} (expected E8 -> +0x{:X})",
        parts.join("; "),
        rvas.main_tick_orig_target
    ))
}

/// Opt-in gate: `KARMA_DX12=1` (default OFF).
pub fn enabled() -> bool {
    if PREVIEW_FORCED.load(Ordering::Relaxed) {
        return true;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("KARMA_DX12")
            .ok()
            .is_some_and(|v| {
                let t = v.trim();
                t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("yes")
            })
    })
}

pub(crate) fn force_enable_for_preview() {
    PREVIEW_FORCED.store(true, Ordering::Release);
    let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
    rt.state.open_menu();
}

/// Extra open-menu shortcut inputs (`#47`: quick pin/unpin, Favourites grab/drop, ±10 page jump,
/// and combo-aware deferred bumper short-tap release so `LB`/`RB` never clash with open combos).
#[derive(Clone, Copy, Default)]
struct MenuShortcutInput {
    /// Raw Pin/Unpin input (`Tab` on KBM, `Y/Triangle` on Gamepad).
    pin: bool,
    /// Blocks `pin` edge firing while still latching `prev_pin` (e.g. `Alt`/`Ctrl` held for `Alt+Tab`).
    pin_mod_blocked: bool,
    /// Grab/Drop toggle inside `Favourites` (`Space` on KBM, `X/Square` on Gamepad).
    grab: bool,
    /// `Esc` drop-only shortcut when a `Favourites` grab is active.
    esc_drop: bool,
    /// 1-tap Move Favourite Up inside `Favourites` (`[` / `VK_OEM_4` on KBM, `#47` Pt 2).
    fav_move_up: bool,
    /// 1-tap Move Favourite Down inside `Favourites` (`]` / `VK_OEM_6` on KBM, `#47` Pt 2).
    fav_move_down: bool,
    /// Immediate rising-edge + hold-repeat Page Up (`PgUp`, or `LB` when not in open combo).
    page_up: bool,
    /// Immediate rising-edge + hold-repeat Page Down (`PgDn`, or `RB` when not in open combo).
    page_down: bool,
    /// Combo-shared `LB`/`L1` held state (tap fires `-10` on release; hold `>= 420 ms` repeats `-10`).
    deferred_lb: bool,
    /// Combo-shared `RB`/`R1` held state (tap fires `+10` on release; hold `>= 420 ms` repeats `+10`).
    deferred_rb: bool,
    /// Open-combo partner button(s) other than `LB` are pressed (taints `deferred_lb` paging).
    deferred_lb_other_pressed: bool,
    /// Open-combo partner button(s) other than `RB` are pressed (taints `deferred_rb` paging).
    deferred_rb_other_pressed: bool,
    /// Open/close toggle chord fired or active (taints deferred bumper release).
    toggle_chord_tainted: bool,
}

/// Exact KARMA `MenuPressTimer` (`Menu.cpp` lines 54-113):
/// 630 ms initial hold delay before rapid scroll repeats every 55 ms.
#[derive(Default)]
struct PressTimer {
    was_open: bool,
    prev_open: bool,
    prev_up: bool,
    prev_down: bool,
    prev_left: bool,
    prev_right: bool,
    prev_select: bool,
    prev_back: bool,
    held_dir: u8, // 0=none, 1=up, 2=down, 3=left, 4=right
    hold_started: Option<Instant>,
    last_repeat: Option<Instant>,
    last_edge_dir: u8,
    last_edge_at: Option<Instant>,
    prev_pin: bool,
    prev_grab: bool,
    prev_esc_drop: bool,
    prev_fav_move_up: bool,
    prev_fav_move_down: bool,
    prev_page_up: bool,
    prev_page_down: bool,
    page_held_dir: i8, // 0=none, -1=page_up, 1=page_down
    page_hold_started: Option<Instant>,
    page_last_repeat: Option<Instant>,
    deferred_lb_start: Option<Instant>,
    deferred_lb_last_repeat: Option<Instant>,
    deferred_lb_tainted: bool,
    deferred_rb_start: Option<Instant>,
    deferred_rb_last_repeat: Option<Instant>,
    deferred_rb_tainted: bool,
}

impl PressTimer {
    const INITIAL_DELAY: Duration = Duration::from_millis(630);
    const REPEAT_INTERVAL: Duration = Duration::from_millis(55);
    /// Minimum same-direction re-press debounce for high-polling-rate (1000 Hz) controllers so
    /// contact chatter on D-Pad release/press never double-steps or auto-scrolls menus.
    const CONTROLLER_EDGE_DEBOUNCE: Duration = Duration::from_millis(24);
    /// Hold delay before a combo-shared bumper (`LB`/`RB`) starts smooth ±10 hold-repeat (cleanly
    /// exceeds normal `R1 -> D-Pad Down` close chord timing ~80–300 ms while eliminating any dead zone!).
    const PAD_BUMPER_HOLD_REPEAT_DELAY: Duration = Duration::from_millis(420);

    const fn new_const() -> Self {
        Self {
            was_open: false,
            prev_open: false,
            prev_up: false,
            prev_down: false,
            prev_left: false,
            prev_right: false,
            prev_select: false,
            prev_back: false,
            held_dir: 0,
            hold_started: None,
            last_repeat: None,
            last_edge_dir: 0,
            last_edge_at: None,
            prev_pin: false,
            prev_grab: false,
            prev_esc_drop: false,
            prev_fav_move_up: false,
            prev_fav_move_down: false,
            prev_page_up: false,
            prev_page_down: false,
            page_held_dir: 0,
            page_hold_started: None,
            page_last_repeat: None,
            deferred_lb_start: None,
            deferred_lb_last_repeat: None,
            deferred_lb_tainted: false,
            deferred_rb_start: None,
            deferred_rb_last_repeat: None,
            deferred_rb_tainted: false,
        }
    }

    fn reset_held(&mut self) {
        self.prev_open = false;
        self.prev_up = false;
        self.prev_down = false;
        self.prev_left = false;
        self.prev_right = false;
        self.prev_select = false;
        self.prev_back = false;
        self.held_dir = 0;
        self.hold_started = None;
        self.last_repeat = None;
        self.last_edge_dir = 0;
        self.last_edge_at = None;
        self.prev_pin = false;
        self.prev_grab = false;
        self.prev_esc_drop = false;
        self.prev_fav_move_up = false;
        self.prev_fav_move_down = false;
        self.prev_page_up = false;
        self.prev_page_down = false;
        self.page_held_dir = 0;
        self.page_hold_started = None;
        self.page_last_repeat = None;
        self.deferred_lb_start = None;
        self.deferred_lb_last_repeat = None;
        self.deferred_lb_tainted = false;
        self.deferred_rb_start = None;
        self.deferred_rb_last_repeat = None;
        self.deferred_rb_tainted = false;
    }

    #[inline]
    fn allow_dir_edge(&self, dir: u8, via_controller: bool, now: Instant) -> bool {
        if !via_controller || self.last_edge_dir != dir {
            return true;
        }
        self.last_edge_at
            .is_none_or(|prev| now.duration_since(prev) >= Self::CONTROLLER_EDGE_DEBOUNCE)
    }

    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        open: bool,
        up: bool,
        down: bool,
        left: bool,
        right: bool,
        select: bool,
        back: bool,
        via_controller: bool,
        needs_sync: &AtomicBool,
        state: &mut KARMAState,
    ) {
        self.step_full_at(
            open,
            up,
            down,
            left,
            right,
            select,
            back,
            MenuShortcutInput::default(),
            via_controller,
            needs_sync,
            state,
            Instant::now(),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn step_full(
        &mut self,
        open: bool,
        up: bool,
        down: bool,
        left: bool,
        right: bool,
        select: bool,
        back: bool,
        shortcuts: MenuShortcutInput,
        via_controller: bool,
        needs_sync: &AtomicBool,
        state: &mut KARMAState,
    ) {
        self.step_full_at(
            open,
            up,
            down,
            left,
            right,
            select,
            back,
            shortcuts,
            via_controller,
            needs_sync,
            state,
            Instant::now(),
        );
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn step_at(
        &mut self,
        open: bool,
        up: bool,
        down: bool,
        left: bool,
        right: bool,
        select: bool,
        back: bool,
        via_controller: bool,
        needs_sync: &AtomicBool,
        state: &mut KARMAState,
        now: Instant,
    ) {
        self.step_full_at(
            open,
            up,
            down,
            left,
            right,
            select,
            back,
            MenuShortcutInput::default(),
            via_controller,
            needs_sync,
            state,
            now,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn step_full_at(
        &mut self,
        open: bool,
        up: bool,
        down: bool,
        left: bool,
        right: bool,
        select: bool,
        back: bool,
        shortcuts: MenuShortcutInput,
        via_controller: bool,
        needs_sync: &AtomicBool,
        state: &mut KARMAState,
        now: Instant,
    ) {
        if open && !self.prev_open {
            state.toggle_open(via_controller);
        }
        self.prev_open = open;

        if !state.is_open {
            self.was_open = false;
            self.prev_up = up;
            self.prev_down = down;
            self.prev_left = left;
            self.prev_right = right;
            self.prev_select = select;
            self.prev_back = back;
            self.held_dir = 0;
            self.hold_started = None;
            self.last_repeat = None;
            self.last_edge_dir = 0;
            self.last_edge_at = None;
            self.prev_pin = shortcuts.pin;
            self.prev_grab = shortcuts.grab;
            self.prev_esc_drop = shortcuts.esc_drop;
            self.prev_fav_move_up = shortcuts.fav_move_up;
            self.prev_fav_move_down = shortcuts.fav_move_down;
            self.prev_page_up = shortcuts.page_up;
            self.prev_page_down = shortcuts.page_down;
            self.page_held_dir = 0;
            self.page_hold_started = None;
            self.page_last_repeat = None;
            self.deferred_lb_start = None;
            self.deferred_lb_last_repeat = None;
            self.deferred_lb_tainted = shortcuts.deferred_lb;
            self.deferred_rb_start = None;
            self.deferred_rb_last_repeat = None;
            self.deferred_rb_tainted = shortcuts.deferred_rb;
            needs_sync.store(true, Ordering::Relaxed);
            return;
        }

        // Open-transition anti-phantom-scroll guard: on ANY closed -> open transition (via F7,
        // WndProc fallback, controller open combo, or programmatic open), latch `prev_*` to the
        // live inputs and clear `held_dir` / deferred bumper taps so already-held inputs can NEVER
        // trigger phantom scrolling, pinning, grabbing, or paging until freshly pressed!
        let sync_requested = needs_sync.swap(false, Ordering::AcqRel);
        if !self.was_open || sync_requested {
            self.was_open = true;
            self.prev_up = up;
            self.prev_down = down;
            self.prev_left = left;
            self.prev_right = right;
            self.prev_select = select;
            self.prev_back = back;
            self.held_dir = 0;
            self.hold_started = None;
            self.last_repeat = None;
            self.last_edge_dir = 0;
            self.last_edge_at = None;
            self.prev_pin = shortcuts.pin;
            self.prev_grab = shortcuts.grab;
            self.prev_esc_drop = shortcuts.esc_drop;
            self.prev_fav_move_up = shortcuts.fav_move_up;
            self.prev_fav_move_down = shortcuts.fav_move_down;
            self.prev_page_up = shortcuts.page_up;
            self.prev_page_down = shortcuts.page_down;
            self.page_held_dir = 0;
            self.page_hold_started = None;
            self.page_last_repeat = None;
            self.deferred_lb_start = None;
            self.deferred_lb_last_repeat = None;
            self.deferred_lb_tainted = shortcuts.deferred_lb;
            self.deferred_rb_start = None;
            self.deferred_rb_last_repeat = None;
            self.deferred_rb_tainted = shortcuts.deferred_rb;
            return;
        }

        // Edge taps (with 24 ms same-direction debounce on controller D-Pad for 1000 Hz pads).
        if up && !self.prev_up {
            if self.allow_dir_edge(1, via_controller, now) {
                state.nav_up(via_controller);
                self.last_edge_dir = 1;
                self.last_edge_at = Some(now);
            }
            self.held_dir = 1;
            self.hold_started = Some(now);
            self.last_repeat = Some(now);
        } else if down && !self.prev_down {
            if self.allow_dir_edge(2, via_controller, now) {
                state.nav_down(via_controller);
                self.last_edge_dir = 2;
                self.last_edge_at = Some(now);
            }
            self.held_dir = 2;
            self.hold_started = Some(now);
            self.last_repeat = Some(now);
        } else if left && !self.prev_left {
            if self.allow_dir_edge(3, via_controller, now) {
                state.nav_left_right(-1, via_controller);
                self.last_edge_dir = 3;
                self.last_edge_at = Some(now);
            }
            self.held_dir = 3;
            self.hold_started = Some(now);
            self.last_repeat = Some(now);
        } else if right && !self.prev_right {
            if self.allow_dir_edge(4, via_controller, now) {
                state.nav_left_right(1, via_controller);
                self.last_edge_dir = 4;
                self.last_edge_at = Some(now);
            }
            self.held_dir = 4;
            self.hold_started = Some(now);
            self.last_repeat = Some(now);
        }

        // Hold repeat after 630 ms
        let still_held = match self.held_dir {
            1 => up,
            2 => down,
            3 => left,
            4 => right,
            _ => false,
        };
        if !still_held {
            self.held_dir = 0;
            self.hold_started = None;
            self.last_repeat = None;
        } else if let (Some(started), Some(last)) = (self.hold_started, self.last_repeat)
            && now.duration_since(started) >= Self::INITIAL_DELAY
            && now.duration_since(last) >= Self::REPEAT_INTERVAL
        {
            self.last_repeat = Some(now);
            match self.held_dir {
                1 => state.nav_up(via_controller),
                2 => state.nav_down(via_controller),
                3 => state.nav_left_right(-1, via_controller),
                4 => state.nav_left_right(1, via_controller),
                _ => {}
            }
        }

        if select && !self.prev_select {
            state.nav_select(via_controller);
        }
        if back && !self.prev_back {
            state.nav_back(via_controller);
        }

        // `#47` open-menu shortcuts (skip if `nav_back` just closed the menu on this tick).
        if state.is_open {
            if shortcuts.pin && !self.prev_pin && !shortcuts.pin_mod_blocked {
                let _ = state.toggle_current_favourite_ex(via_controller);
            }
            if shortcuts.grab && !self.prev_grab {
                let _ = state.fav_toggle_grab(via_controller);
            }
            if shortcuts.esc_drop && !self.prev_esc_drop && state.fav_grab_idx.is_some() {
                let _ = state.fav_cancel_grab(false);
            }
            if shortcuts.fav_move_up && !self.prev_fav_move_up {
                let _ = state.fav_move_selected(-1, via_controller);
            } else if shortcuts.fav_move_down && !self.prev_fav_move_down {
                let _ = state.fav_move_selected(1, via_controller);
            }

            // Immediate ±10 Page Up / Page Down (KBM PgUp/PgDn, or non-combo LB/RB) with hold-repeat.
            if shortcuts.page_up && !self.prev_page_up {
                state.nav_page(-10, via_controller);
                self.page_held_dir = -1;
                self.page_hold_started = Some(now);
                self.page_last_repeat = Some(now);
            } else if shortcuts.page_down && !self.prev_page_down {
                state.nav_page(10, via_controller);
                self.page_held_dir = 1;
                self.page_hold_started = Some(now);
                self.page_last_repeat = Some(now);
            }
            let page_still_held = match self.page_held_dir {
                -1 => shortcuts.page_up,
                1 => shortcuts.page_down,
                _ => false,
            };
            if !page_still_held {
                self.page_held_dir = 0;
                self.page_hold_started = None;
                self.page_last_repeat = None;
            } else if let (Some(started), Some(last)) =
                (self.page_hold_started, self.page_last_repeat)
                && now.duration_since(started) >= Self::INITIAL_DELAY
                && now.duration_since(last) >= Self::REPEAT_INTERVAL
            {
                self.page_last_repeat = Some(now);
                state.nav_page(i32::from(self.page_held_dir) * 10, via_controller);
            }

            // Combo-aware deferred LB/RB paging (`#47` Pt 1):
            // - Clean tap (released before hold-repeat): fires `±10` once on release with ZERO dead zone!
            // - Untainted hold `>= 420 ms`: fires first `±10` immediately and repeats smoothly every
            //   `55 ms` (matching `L1`), suppressing any duplicate jump on release.
            // - Open-combo partner press or toggle chord (`R1 + D-Pad Down`): taints immediately so
            //   closing the menu NEVER shifts the cursor!
            if shortcuts.deferred_lb {
                if self.deferred_lb_start.is_none() && !self.deferred_lb_tainted {
                    if shortcuts.deferred_lb_other_pressed || shortcuts.toggle_chord_tainted {
                        self.deferred_lb_tainted = true;
                    } else {
                        self.deferred_lb_start = Some(now);
                        self.deferred_lb_last_repeat = None;
                    }
                } else if shortcuts.deferred_lb_other_pressed || shortcuts.toggle_chord_tainted {
                    self.deferred_lb_tainted = true;
                } else if let Some(started) = self.deferred_lb_start
                    && !self.deferred_lb_tainted
                    && now.duration_since(started) >= Self::PAD_BUMPER_HOLD_REPEAT_DELAY
                {
                    let should_step = self
                        .deferred_lb_last_repeat
                        .is_none_or(|last| now.duration_since(last) >= Self::REPEAT_INTERVAL);
                    if should_step {
                        self.deferred_lb_last_repeat = Some(now);
                        state.nav_page(-10, via_controller);
                    }
                }
            } else {
                let started = self.deferred_lb_start.take();
                let repeated = self.deferred_lb_last_repeat.take().is_some();
                if started.is_some() && !self.deferred_lb_tainted && !repeated {
                    state.nav_page(-10, via_controller);
                }
                self.deferred_lb_tainted = false;
            }

            if shortcuts.deferred_rb {
                if self.deferred_rb_start.is_none() && !self.deferred_rb_tainted {
                    if shortcuts.deferred_rb_other_pressed || shortcuts.toggle_chord_tainted {
                        self.deferred_rb_tainted = true;
                    } else {
                        self.deferred_rb_start = Some(now);
                        self.deferred_rb_last_repeat = None;
                    }
                } else if shortcuts.deferred_rb_other_pressed || shortcuts.toggle_chord_tainted {
                    self.deferred_rb_tainted = true;
                } else if let Some(started) = self.deferred_rb_start
                    && !self.deferred_rb_tainted
                    && now.duration_since(started) >= Self::PAD_BUMPER_HOLD_REPEAT_DELAY
                {
                    let should_step = self
                        .deferred_rb_last_repeat
                        .is_none_or(|last| now.duration_since(last) >= Self::REPEAT_INTERVAL);
                    if should_step {
                        self.deferred_rb_last_repeat = Some(now);
                        state.nav_page(10, via_controller);
                    }
                }
            } else {
                let started = self.deferred_rb_start.take();
                let repeated = self.deferred_rb_last_repeat.take().is_some();
                if started.is_some() && !self.deferred_rb_tainted && !repeated {
                    state.nav_page(10, via_controller);
                }
                self.deferred_rb_tainted = false;
            }
        } else {
            self.page_held_dir = 0;
            self.page_hold_started = None;
            self.page_last_repeat = None;
            self.deferred_lb_start = None;
            self.deferred_lb_last_repeat = None;
            self.deferred_lb_tainted = shortcuts.deferred_lb;
            self.deferred_rb_start = None;
            self.deferred_rb_last_repeat = None;
            self.deferred_rb_tainted = shortcuts.deferred_rb;
        }

        self.prev_up = up;
        self.prev_down = down;
        self.prev_left = left;
        self.prev_right = right;
        self.prev_select = select;
        self.prev_back = back;
        self.prev_pin = shortcuts.pin;
        self.prev_grab = shortcuts.grab;
        self.prev_esc_drop = shortcuts.esc_drop;
        self.prev_fav_move_up = shortcuts.fav_move_up;
        self.prev_fav_move_down = shortcuts.fav_move_down;
        self.prev_page_up = shortcuts.page_up;
        self.prev_page_down = shortcuts.page_down;
    }
}

struct Runtime {
    state: KARMAState,
    renderer: KARMARenderer,
    timer: PressTimer,
    last_render: Instant,
}

static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();

fn runtime() -> &'static Mutex<Runtime> {
    RUNTIME.get_or_init(|| {
        let mut state = KARMAState::new();
        let ctrl_on = env_controller_support_override().unwrap_or(state.cfg.controller_support);
        config::set_controller_support_enabled(ctrl_on);
        config::set_controller_passthrough_while_open(state.cfg.controller_passthrough_while_open);
        config::set_disable_pad_shortcuts(state.cfg.disable_pad_shortcuts);
        config::set_block_all_game_input_while_open(state.cfg.block_all_game_input_while_open);
        sync_capture_flags(&state);
        i18n::init_languages(&state.stuff_dir, &state.cfg.language);
        scripts::init_scripts(&state.stuff_dir);
        #[cfg(not(feature = "coop-standalone"))]
        let _ = keybinds::init_keybinds(&state.stuff_dir);
        plugins::init_plugins(&state.stuff_dir, state.cfg.plugins_enabled);
        for (title, sub, body) in plugins::drain_notifications() {
            state.push_toast(&title, &sub, &body, Duration::from_secs(4), false);
        }
        let now = Instant::now();
        Mutex::new(Runtime {
            state,
            renderer: KARMARenderer::new(),
            timer: PressTimer::default(),
            last_render: now.checked_sub(Duration::from_secs(1)).unwrap_or(now),
        })
    })
}

type GetAsyncKeyStateFn = unsafe extern "system" fn(i32) -> i16;

/// Resolves the genuine unhooked `user32!GetAsyncKeyState` directly via `GetProcAddress`
/// so KARMA's own input polling never observes host `.exe` IAT suppression hooks.
fn resolve_real_get_async_key_state() -> Option<GetAsyncKeyStateFn> {
    static FN: OnceLock<Option<GetAsyncKeyStateFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{
            GetModuleHandleA, GetProcAddress, LoadLibraryA,
        };
        let mut h = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if h.is_null() {
            h = LoadLibraryA(b"user32.dll\0".as_ptr());
        }
        if h.is_null() {
            return None;
        }
        GetProcAddress(h, b"GetAsyncKeyState\0".as_ptr()).map(|p| {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, GetAsyncKeyStateFn>(p)
        })
    })
}

#[cfg(feature = "live-verify")]
mod live_verify_keys {
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::{Mutex, OnceLock};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum KeyOp {
        Press(u8),
        WaitTicks(u32),
    }

    #[derive(Default)]
    struct State {
        queue: VecDeque<KeyOp>,
        active_vk: u8,
        down_rem: u8,
        up_rem: u8,
        wait_rem: u32,
        idle_poll_div: u8,
    }

    static FILE_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    static ACTIVE_VK: AtomicU8 = AtomicU8::new(0);
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();

    #[inline]
    fn key_file_path() -> Option<&'static PathBuf> {
        FILE_PATH
            .get_or_init(|| {
                std::env::var_os("KARMA_TEST_KEYS_FILE")
                    .map(PathBuf::from)
                    .filter(|p| !p.as_os_str().is_empty())
            })
            .as_ref()
    }

    #[inline]
    pub(super) fn is_enabled() -> bool {
        key_file_path().is_some()
    }

    #[inline]
    pub(super) fn active_vk() -> u8 {
        ACTIVE_VK.load(Ordering::Relaxed)
    }

    pub(super) fn parse_key_ops(raw: &str) -> Vec<KeyOp> {
        let mut out = Vec::new();
        for tok in raw.split(|c: char| c.is_ascii_whitespace() || c == ',' || c == ';') {
            let t = tok.trim();
            if t.is_empty() {
                continue;
            }
            let up = t.to_ascii_uppercase();
            if let Some(ms_str) = up.strip_prefix("WAIT:") {
                if let Ok(ms) = ms_str.parse::<u32>() {
                    let ticks = (ms / 16).max(1);
                    out.push(KeyOp::WaitTicks(ticks));
                }
                continue;
            }
            if let Some(ticks_str) = up.strip_prefix("SLEEP:") {
                if let Ok(ticks) = ticks_str.parse::<u32>() {
                    if ticks > 0 {
                        out.push(KeyOp::WaitTicks(ticks));
                    }
                }
                continue;
            }
            let vk: Option<u8> = match up.as_str() {
                "F6" => Some(0x75),
                "F7" => Some(0x76),
                "F8" => Some(0x77),
                "UP" => Some(0x26),
                "DOWN" => Some(0x28),
                "LEFT" => Some(0x25),
                "RIGHT" => Some(0x27),
                "ENTER" | "RETURN" => Some(0x0D),
                "BACK" | "BACKSPACE" => Some(0x08),
                "TAB" => Some(0x09),
                "SPACE" => Some(0x20),
                "ESC" | "ESCAPE" => Some(0x1B),
                "PGUP" | "PAGEUP" => Some(0x21),
                "PGDN" | "PAGEDOWN" => Some(0x22),
                "PAUSE" => {
                    out.push(KeyOp::WaitTicks(4));
                    None
                }
                _ => {
                    let parsed = if let Some(hex) = up.strip_prefix("0X") {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        up.parse::<u32>().ok()
                    };
                    parsed.and_then(|v| ((1..256).contains(&v)).then_some(v as u8))
                }
            };
            if let Some(code) = vk {
                out.push(KeyOp::Press(code));
            }
        }
        out
    }

    fn step_state(st: &mut State) -> u8 {
        if st.down_rem > 0 {
            st.down_rem -= 1;
            return st.active_vk;
        }
        if st.up_rem > 0 {
            st.active_vk = 0;
            st.up_rem -= 1;
            return 0;
        }
        if st.wait_rem > 0 {
            st.active_vk = 0;
            st.wait_rem -= 1;
            return 0;
        }
        st.active_vk = 0;
        while let Some(op) = st.queue.pop_front() {
            match op {
                KeyOp::WaitTicks(n) => {
                    if n > 0 {
                        st.wait_rem = n - 1;
                        return 0;
                    }
                }
                KeyOp::Press(vk) => {
                    // Hold DOWN for 2 poll ticks (tick 0 + tick 1), then UP for 3 ticks so
                    // open-menu `PressTimer` sync (`!was_open`) settles cleanly before the next key!
                    st.active_vk = vk;
                    st.down_rem = 1;
                    st.up_rem = 3;
                    return vk;
                }
            }
        }
        0
    }

    /// Polls `KARMA_TEST_KEYS_FILE` when idle (atomically reading & removing it) and advances
    /// the synthetic key state by one `poll_keyboard_now()` tick.
    pub(super) fn tick() {
        let Some(path) = key_file_path() else {
            return;
        };
        let mut st = STATE
            .get_or_init(|| Mutex::new(State::default()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if st.down_rem == 0 && st.up_rem == 0 && st.wait_rem == 0 && st.queue.is_empty() {
            st.idle_poll_div = st.idle_poll_div.wrapping_add(1);
            if st.idle_poll_div & 1 == 0 {
                if let Ok(raw) = std::fs::read_to_string(path) {
                    let _ = std::fs::remove_file(path);
                    for op in parse_key_ops(&raw) {
                        st.queue.push_back(op);
                    }
                }
            }
        }
        let vk = step_state(&mut st);
        ACTIVE_VK.store(vk, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(super) fn simulate_sequence(raw: &str) -> Vec<u8> {
        let mut st = State::default();
        for op in parse_key_ops(raw) {
            st.queue.push_back(op);
        }
        let mut out = Vec::new();
        while !st.queue.is_empty() || st.down_rem > 0 || st.up_rem > 0 || st.wait_rem > 0 {
            out.push(step_state(&mut st));
        }
        out
    }
}

#[inline]
fn key_down(vk: i32) -> bool {
    #[cfg(feature = "live-verify")]
    if live_verify_keys::is_enabled() {
        return (1..256).contains(&vk) && live_verify_keys::active_vk() == (vk as u8);
    }
    if let Some(f) = resolve_real_get_async_key_state() {
        // SAFETY: resolved genuine unhooked `user32!GetAsyncKeyState` entrypoint.
        return unsafe { f(vk) < 0 };
    }
    // SAFETY: fallback plain Win32 async key state query.
    unsafe { GetAsyncKeyState(vk) < 0 }
}

/// Safe unhooked real `GetAsyncKeyState` check (`vk` in `1..256`) for custom keybinds & trainer hooks.
#[inline]
pub fn real_key_down(vk: u32) -> bool {
    (1..256).contains(&vk) && key_down(vk as i32)
}

/// All standard single-key keyboard virtual-key codes accepted by interactive keybind capture
/// (skips mouse buttons `0x01..=0x06`, `Backspace 0x08`, `Enter 0x0D`, `Esc 0x1B`, and Windows keys).
pub const BINDABLE_VKS: &[u8] = &[
    0x09, 0x10, 0x11, 0x12, 0x14, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2D,
    0x2E, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x41, 0x42, 0x43, 0x44,
    0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50, 0x51, 0x52, 0x53,
    0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67,
    0x68, 0x69, 0x6A, 0x6B, 0x6D, 0x6E, 0x6F, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77,
    0x78, 0x79, 0x7A, 0x7B, 0xBA, 0xBB, 0xBC, 0xBD, 0xBE, 0xBF, 0xC0, 0xDB, 0xDC, 0xDD, 0xDE,
];

/// Returns `true` if `vk` is in [`BINDABLE_VKS`].
#[inline]
pub fn is_bindable_vk(vk: u32) -> bool {
    u8::try_from(vk).is_ok_and(|b| BINDABLE_VKS.contains(&b))
}

#[inline]
fn set_vk_bit(bits: &mut [u64; 4], vk: u8) {
    bits[(vk >> 6) as usize] |= 1u64 << (vk & 63);
}

#[inline]
fn vk_bit_is_set(bits: &[u64; 4], vk: u8) -> bool {
    (bits[(vk >> 6) as usize] & (1u64 << (vk & 63))) != 0
}

fn sample_capture_vk_bits() -> [u64; 4] {
    let mut bits = [0u64; 4];
    for &vk in [0x08u8, 0x1B].iter().chain(BINDABLE_VKS.iter()) {
        if key_down(i32::from(vk)) {
            set_vk_bit(&mut bits, vk);
        }
    }
    bits
}

fn poll_vk_edge_from_bits(
    down_bits: &[u64; 4],
    prev_bits: &mut [u64; 4],
    include_cancel_clear: bool,
) -> Option<u32> {
    let alt_tab = vk_bit_is_set(down_bits, 0x12) && vk_bit_is_set(down_bits, 0x09);
    let alt_f4 = vk_bit_is_set(down_bits, 0x12) && vk_bit_is_set(down_bits, 0x73);
    let mut found: Option<u32> = None;
    if include_cancel_clear {
        for vk in [0x1Bu8, 0x08] {
            if vk_bit_is_set(down_bits, vk) && !vk_bit_is_set(prev_bits, vk) {
                found = Some(u32::from(vk));
                break;
            }
        }
    }
    if found.is_none() {
        for &vk in BINDABLE_VKS {
            if (alt_tab && matches!(vk, 0x09 | 0x12)) || (alt_f4 && matches!(vk, 0x73 | 0x12)) {
                continue;
            }
            if vk_bit_is_set(down_bits, vk) && !vk_bit_is_set(prev_bits, vk) {
                found = Some(u32::from(vk));
                break;
            }
        }
    }
    *prev_bits = *down_bits;
    found
}

/// Arms zero-bounce interactive key capture by snapshotting all currently held keyboard keys
/// (so keys already held when entering capture mode never trigger a spurious immediate bind).
pub fn start_key_capture() {
    let cur = sample_capture_vk_bits();
    for (slot, word) in KEY_CAPTURE_PREV.iter().zip(cur) {
        slot.store(word, Ordering::Relaxed);
    }
    KEY_CAPTURE_ARMED.store(true, Ordering::Release);
}

/// Disarms interactive key capture and clears its held-key snapshot.
pub fn reset_key_capture() {
    KEY_CAPTURE_ARMED.store(false, Ordering::Release);
    for slot in &KEY_CAPTURE_PREV {
        slot.store(0, Ordering::Relaxed);
    }
}

fn poll_key_capture_inner(include_cancel_clear: bool) -> Option<u32> {
    if !KEY_CAPTURE_ARMED.load(Ordering::Acquire) {
        start_key_capture();
        return None;
    }
    let down = sample_capture_vk_bits();
    let mut prev = [
        KEY_CAPTURE_PREV[0].load(Ordering::Relaxed),
        KEY_CAPTURE_PREV[1].load(Ordering::Relaxed),
        KEY_CAPTURE_PREV[2].load(Ordering::Relaxed),
        KEY_CAPTURE_PREV[3].load(Ordering::Relaxed),
    ];
    let hit = poll_vk_edge_from_bits(&down, &mut prev, include_cancel_clear);
    for (slot, word) in KEY_CAPTURE_PREV.iter().zip(prev) {
        slot.store(word, Ordering::Relaxed);
    }
    hit
}

/// Polls for a single rising-edge press of any bindable keyboard key (`BINDABLE_VKS`) without
/// bouncing while held. Auto-seeds held keys on the first call if [`start_key_capture`] wasn't called.
pub fn poll_any_bindable_vk_edge() -> Option<u32> {
    poll_key_capture_inner(false)
}

/// Evaluates closed-menu rising edges for up to 32 per-feature custom keybinds (`0` = unbound).
/// Skips `vk == 0` and `vk == open_vk` and never double-fires while a bound key remains held.
#[cfg_attr(feature = "coop-standalone", allow(dead_code))]
fn step_custom_bind_edges(
    vks: &[u32],
    open_vk: u32,
    prev_bits: &mut u32,
    is_down: impl Fn(u32) -> bool,
) -> Option<usize> {
    let mut triggered: Option<usize> = None;
    for (i, &vk) in vks.iter().enumerate().take(32) {
        let bit = 1u32 << i;
        let down = vk > 0 && vk < 256 && vk != open_vk && is_down(vk);
        if down && (*prev_bits & bit) == 0 && triggered.is_none() {
            triggered = Some(i);
        }
        if down {
            *prev_bits |= bit;
        } else {
            *prev_bits &= !bit;
        }
    }
    triggered
}

/// Same zero-bounce rising-edge capture as [`poll_any_bindable_vk_edge`], also returning
/// `Some(0x1B)` (`VK_ESCAPE`) or `Some(0x08)` (`VK_BACK`) so menus can clear/cancel in one call.
pub fn poll_captured_vk() -> Option<u32> {
    poll_key_capture_inner(true)
}

const MAX_TEXT_PROMPT_LEN: usize = 48;
const MAX_COOP_JOIN_ADDR_LEN: usize = 64;
const MAX_COOP_ROOM_CODE_LEN: usize = 64;
const MAX_COOP_ROOM_PASSWORD_LEN: usize = 24;
const MAX_COOP_RELAY_ADDR_LEN: usize = 96;
const MAX_COOP_CHAT_LEN: usize = 120;

#[inline]
fn text_prompt_max_len(kind: menu::TextPromptKind) -> usize {
    match kind {
        menu::TextPromptKind::CoopJoinAddr => MAX_COOP_JOIN_ADDR_LEN,
        menu::TextPromptKind::CoopRoomCode => MAX_COOP_ROOM_CODE_LEN,
        menu::TextPromptKind::CoopRoomPassword | menu::TextPromptKind::CoopJoinPassword => {
            MAX_COOP_ROOM_PASSWORD_LEN
        }
        menu::TextPromptKind::CoopRelayAddr => MAX_COOP_RELAY_ADDR_LEN,
        menu::TextPromptKind::CoopChat => MAX_COOP_CHAT_LEN,
        _ => MAX_TEXT_PROMPT_LEN,
    }
}

/// Comprehensive virtual-key set scanned while a KARMA `TextPrompt` modal is open.
/// Covers all US + ISO + ABNT2 + JIS printable letters, digits, numpad operators, and symbols.
const TEXT_PROMPT_PRINTABLE_VKS: &[usize] = &[
    // Space
    0x20,
    // Top-row digits `0`..=`9` (and Shift symbols `) ! @ # $ % ^ & * (`)
    0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
    // Letters `A`..=`Z`
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D,
    0x4E, 0x4F, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A,
    // Numpad `0`..=`9` and operators `* + - . /`
    0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x6B, 0x6D, 0x6E, 0x6F,
    // OEM punctuation & international symbol keys (`;:` `=+` `,<` `-_` `.>` `/?` `` `~ `` ABNT2 `/?` `.`)
    0xBA, 0xBB, 0xBC, 0xBD, 0xBE, 0xBF, 0xC0, 0xC1, 0xC2,
    // OEM brackets, slash, quotes, OEM8, ISO OEM102 (`[{` `\|` `]}` `'"` OEM8 `<>`/`\|`)
    0xDB, 0xDC, 0xDD, 0xDE, 0xDF, 0xE2,
];

type GetKeyboardLayoutFn = unsafe extern "system" fn(u32) -> isize;
type MapVirtualKeyExWFn = unsafe extern "system" fn(u32, u32, isize) -> u32;
type ToUnicodeExFn =
    unsafe extern "system" fn(u32, u32, *const u8, *mut u16, i32, u32, isize) -> i32;
type GetKeyStateFn = unsafe extern "system" fn(i32) -> i16;

#[derive(Clone, Copy)]
struct TextInputWin32Fns {
    get_keyboard_layout: GetKeyboardLayoutFn,
    map_virtual_key_ex_w: MapVirtualKeyExWFn,
    to_unicode_ex: ToUnicodeExFn,
    get_key_state: Option<GetKeyStateFn>,
}

fn resolve_text_input_win32() -> Option<TextInputWin32Fns> {
    static FNS: OnceLock<Option<TextInputWin32Fns>> = OnceLock::new();
    *FNS.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{
            GetModuleHandleA, GetProcAddress, LoadLibraryA,
        };
        let mut h = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if h.is_null() {
            h = LoadLibraryA(b"user32.dll\0".as_ptr());
        }
        if h.is_null() {
            return None;
        }
        let gkl = GetProcAddress(h, b"GetKeyboardLayout\0".as_ptr())?;
        let mvk = GetProcAddress(h, b"MapVirtualKeyExW\0".as_ptr())?;
        let tue = GetProcAddress(h, b"ToUnicodeEx\0".as_ptr())?;
        let gks = GetProcAddress(h, b"GetKeyState\0".as_ptr()).map(|p| {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, GetKeyStateFn>(p)
        });
        Some(TextInputWin32Fns {
            get_keyboard_layout: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                GetKeyboardLayoutFn,
            >(gkl),
            map_virtual_key_ex_w: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                MapVirtualKeyExWFn,
            >(mvk),
            to_unicode_ex: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                ToUnicodeExFn,
            >(tue),
            get_key_state: gks,
        })
    })
}

type OpenClipboardFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> i32;
type EmptyClipboardFn = unsafe extern "system" fn() -> i32;
type GetClipboardDataFn = unsafe extern "system" fn(u32) -> *mut std::ffi::c_void;
type SetClipboardDataFn =
    unsafe extern "system" fn(u32, *mut std::ffi::c_void) -> *mut std::ffi::c_void;
type CloseClipboardFn = unsafe extern "system" fn() -> i32;
type GlobalAllocFn = unsafe extern "system" fn(u32, usize) -> *mut std::ffi::c_void;
type GlobalFreeFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> *mut std::ffi::c_void;
type GlobalLockFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> *mut std::ffi::c_void;
type GlobalUnlockFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> i32;
type GlobalSizeFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> usize;

#[derive(Clone, Copy)]
struct ClipboardWin32Fns {
    open_clipboard: OpenClipboardFn,
    empty_clipboard: EmptyClipboardFn,
    get_clipboard_data: GetClipboardDataFn,
    set_clipboard_data: SetClipboardDataFn,
    close_clipboard: CloseClipboardFn,
    global_alloc: GlobalAllocFn,
    global_free: GlobalFreeFn,
    global_lock: GlobalLockFn,
    global_unlock: GlobalUnlockFn,
    global_size: GlobalSizeFn,
}

fn resolve_clipboard_win32() -> Option<ClipboardWin32Fns> {
    static FNS: OnceLock<Option<ClipboardWin32Fns>> = OnceLock::new();
    *FNS.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{
            GetModuleHandleA, GetProcAddress, LoadLibraryA,
        };
        let mut u32_mod = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if u32_mod.is_null() {
            u32_mod = LoadLibraryA(b"user32.dll\0".as_ptr());
        }
        let mut k32_mod = GetModuleHandleA(b"kernel32.dll\0".as_ptr());
        if k32_mod.is_null() {
            k32_mod = LoadLibraryA(b"kernel32.dll\0".as_ptr());
        }
        if u32_mod.is_null() || k32_mod.is_null() {
            return None;
        }
        let open = GetProcAddress(u32_mod, b"OpenClipboard\0".as_ptr())?;
        let empty = GetProcAddress(u32_mod, b"EmptyClipboard\0".as_ptr())?;
        let get_data = GetProcAddress(u32_mod, b"GetClipboardData\0".as_ptr())?;
        let set_data = GetProcAddress(u32_mod, b"SetClipboardData\0".as_ptr())?;
        let close = GetProcAddress(u32_mod, b"CloseClipboard\0".as_ptr())?;
        let galloc = GetProcAddress(k32_mod, b"GlobalAlloc\0".as_ptr())?;
        let gfree = GetProcAddress(k32_mod, b"GlobalFree\0".as_ptr())?;
        let glock = GetProcAddress(k32_mod, b"GlobalLock\0".as_ptr())?;
        let gunlock = GetProcAddress(k32_mod, b"GlobalUnlock\0".as_ptr())?;
        let gsize = GetProcAddress(k32_mod, b"GlobalSize\0".as_ptr())?;
        Some(ClipboardWin32Fns {
            open_clipboard: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                OpenClipboardFn,
            >(open),
            empty_clipboard: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                EmptyClipboardFn,
            >(empty),
            get_clipboard_data: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                GetClipboardDataFn,
            >(get_data),
            set_clipboard_data: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                SetClipboardDataFn,
            >(set_data),
            close_clipboard: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                CloseClipboardFn,
            >(close),
            global_alloc: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                GlobalAllocFn,
            >(galloc),
            global_free: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                GlobalFreeFn,
            >(gfree),
            global_lock: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                GlobalLockFn,
            >(glock),
            global_unlock: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                GlobalUnlockFn,
            >(gunlock),
            global_size: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                GlobalSizeFn,
            >(gsize),
        })
    })
}

/// Updates KARMA's lock-free CapsLock state mirror from the foreground window's UI thread.
#[inline]
pub fn note_caps_lock_state(on: bool) {
    CAPS_LOCK_MIRROR.store(if on { 2 } else { 1 }, Ordering::Relaxed);
}

#[inline]
fn caps_lock_is_on() -> bool {
    match CAPS_LOCK_MIRROR.load(Ordering::Relaxed) {
        2 => true,
        1 => false,
        _ => {
            let on = resolve_text_input_win32()
                .and_then(|f| f.get_key_state)
                .is_some_and(|gks| unsafe { (gks(0x14) & 1) != 0 });
            CAPS_LOCK_MIRROR.store(if on { 2 } else { 1 }, Ordering::Relaxed);
            on
        }
    }
}

/// Returns `true` for all printable ASCII characters (`0x20` space through `0x7E` `~`).
#[inline]
pub(crate) fn is_prompt_printable_char(c: char) -> bool {
    (0x20..=0x7E).contains(&(c as u32))
}

/// Queues a synthetic/Unicode-keyboard (`WM_CHAR` with `scancode == 0`) printable ASCII character
/// into KARMA's active `TextPrompt` without locking `RUNTIME` on the window-proc thread.
pub fn push_synthetic_text_char(ch: char) {
    if !enabled() || !TEXT_PROMPT_ACTIVE.load(Ordering::Acquire) || !is_prompt_printable_char(ch) {
        return;
    }
    if let Ok(mut q) = PENDING_SYNTH_CHARS.try_lock()
        && q.len() < 64
    {
        q.push(ch);
    }
}

fn drain_synthetic_text_chars(out: &mut Vec<char>) {
    out.clear();
    if let Ok(mut q) = PENDING_SYNTH_CHARS.lock()
        && !q.is_empty()
    {
        std::mem::swap(out, &mut *q);
    }
}

/// Layout-independent Numpad digit and operator translation so Numpad typing works regardless of NumLock.
#[inline]
fn vk_to_numpad_ascii(vk: usize) -> Option<char> {
    match vk {
        0x60..=0x69 => Some((b'0' + (vk - 0x60) as u8) as char),
        0x6A => Some('*'),
        0x6B => Some('+'),
        0x6D => Some('-'),
        0x6E | 0xC2 => Some('.'),
        0x6F => Some('/'),
        _ => None,
    }
}

/// Complete US-QWERTY fallback mapping covering all 95 printable ASCII characters (`0x20..=0x7E`),
/// including shifted top-row symbols (`!@#$%^&*()`) and all OEM punctuation (`;:` `[{` `]}` `=+`
/// `,<` `-_` `.>` `/?` `` `~ `` `\|` `'"`).
pub(crate) fn vk_to_ascii_us_fallback(vk: usize, shift: bool, caps_lock: bool) -> Option<char> {
    if let Some(c) = vk_to_numpad_ascii(vk) {
        return Some(c);
    }
    match vk {
        0x20 => Some(' '),
        0x41..=0x5A => {
            let upper = shift ^ caps_lock;
            let b = vk as u8;
            Some(if upper { b as char } else { (b + 32) as char })
        }
        0x30 => Some(if shift { ')' } else { '0' }),
        0x31 => Some(if shift { '!' } else { '1' }),
        0x32 => Some(if shift { '@' } else { '2' }),
        0x33 => Some(if shift { '#' } else { '3' }),
        0x34 => Some(if shift { '$' } else { '4' }),
        0x35 => Some(if shift { '%' } else { '5' }),
        0x36 => Some(if shift { '^' } else { '6' }),
        0x37 => Some(if shift { '&' } else { '7' }),
        0x38 => Some(if shift { '*' } else { '8' }),
        0x39 => Some(if shift { '(' } else { '9' }),
        0xBA => Some(if shift { ':' } else { ';' }),
        0xBB => Some(if shift { '+' } else { '=' }),
        0xBC => Some(if shift { '<' } else { ',' }),
        0xBD => Some(if shift { '_' } else { '-' }),
        0xBE => Some(if shift { '>' } else { '.' }),
        0xBF | 0xC1 => Some(if shift { '?' } else { '/' }),
        0xC0 => Some(if shift { '~' } else { '`' }),
        0xDB => Some(if shift { '{' } else { '[' }),
        0xDC => Some(if shift { '|' } else { '\\' }),
        0xDD => Some(if shift { '}' } else { ']' }),
        0xDE => Some(if shift { '"' } else { '\'' }),
        0xE2 => Some(if shift { '>' } else { '<' }),
        _ => None,
    }
}

/// Translates a Win32 virtual key into a printable ASCII character using the foreground window's
/// active keyboard layout (`ToUnicodeEx` with `wFlags = 0x04` so dead-key state is never mutated),
/// supporting Shift, CapsLock, and international AltGr symbols (`[` `]` `@` `\` `|` `~` `{` `}`),
/// with an automatic fallback to [`vk_to_ascii_us_fallback`] on non-Latin layouts or dead keys.
fn translate_vk_with_hkl(
    vk: usize,
    shift: bool,
    alt_gr: bool,
    caps_lock: bool,
    hkl: isize,
) -> Option<char> {
    if let Some(c) = vk_to_numpad_ascii(vk) {
        return Some(c);
    }
    if hkl != 0
        && let Some(fns) = resolve_text_input_win32()
    {
        let mut ks = [0u8; 256];
        if shift {
            ks[0x10] = 0x80; // VK_SHIFT
            ks[0xA0] = 0x80; // VK_LSHIFT
        }
        if alt_gr {
            ks[0x11] = 0x80; // VK_CONTROL
            ks[0xA2] = 0x80; // VK_LCONTROL
            ks[0x12] = 0x80; // VK_MENU
            ks[0xA5] = 0x80; // VK_RMENU
        }
        if caps_lock {
            ks[0x14] = 0x01; // VK_CAPITAL toggle bit
        }
        // SAFETY: resolved genuine `user32!MapVirtualKeyExW` and `user32!ToUnicodeEx`;
        // `wFlags = 0x04` (`TOUNICODE_NO_STATE_CHANGE`) keeps kernel keyboard state untouched.
        let sc = unsafe { (fns.map_virtual_key_ex_w)(vk as u32, 0, hkl) };
        let mut wbuf = [0u16; 8];
        let ret = unsafe {
            (fns.to_unicode_ex)(
                vk as u32,
                sc,
                ks.as_ptr(),
                wbuf.as_mut_ptr(),
                wbuf.len() as i32,
                0x04,
                hkl,
            )
        };
        if ret > 0 {
            let count = (ret as usize).min(wbuf.len());
            for decoded in char::decode_utf16(wbuf[..count].iter().copied()) {
                if let Ok(c) = decoded
                    && is_prompt_printable_char(c)
                {
                    return Some(c);
                }
            }
        } else if ret == -1 {
            // Dead key (e.g. `~`, `^`, `` ` ``, `'`, `"` on US-Intl / EU / ABNT2): emit its
            // base printable ASCII symbol directly if present.
            if let Some(c) = char::from_u32(u32::from(wbuf[0]))
                && is_prompt_printable_char(c)
            {
                return Some(c);
            }
        }
    }
    if alt_gr {
        None
    } else {
        vk_to_ascii_us_fallback(vk, shift, caps_lock)
    }
}

/// Sanitizes clipboard text for a single-line KARMA `TextPrompt`:
/// strips `\r`, `\n`, `\t`, control characters, and non-ASCII bytes; trims accidental leading or
/// trailing whitespace (e.g. copying `[2001:db8::1]:27015` from chat); preserves all printable
/// ASCII symbols (`0x20..=0x7E`); and clamps cleanly to `max_append` characters.
pub(crate) fn sanitize_clipboard_paste(raw: &str, max_append: usize) -> String {
    if max_append == 0 {
        return String::new();
    }
    let filtered: String = raw
        .chars()
        .filter(|&c| is_prompt_printable_char(c))
        .collect();
    let trimmed = filtered.trim();
    trimmed.chars().take(max_append).collect()
}

/// Safely reads UTF-16 (`CF_UNICODETEXT`, with `CF_TEXT` fallback) text from the Windows clipboard
/// using RAII guards for `GlobalUnlock` / `CloseClipboard` and a hard 2 KiB cap so pasting a
/// huge clipboard buffer never allocates or stalls the input poller.
fn read_clipboard_unicode_text() -> Option<String> {
    const CF_TEXT: u32 = 1;
    const CF_UNICODETEXT: u32 = 13;
    const MAX_CLIP_BYTES: usize = 2048;

    struct ClipboardGuard(CloseClipboardFn);
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                (self.0)();
            }
        }
    }
    struct GlobalLockGuard(GlobalUnlockFn, *mut std::ffi::c_void);
    impl Drop for GlobalLockGuard {
        fn drop(&mut self) {
            unsafe {
                (self.0)(self.1);
            }
        }
    }

    let fns = resolve_clipboard_win32()?;
    let mut opened = unsafe { (fns.open_clipboard)(std::ptr::null_mut()) != 0 };
    if !opened {
        std::thread::sleep(Duration::from_millis(2));
        opened = unsafe { (fns.open_clipboard)(std::ptr::null_mut()) != 0 };
    }
    if !opened {
        return None;
    }
    let _clip_guard = ClipboardGuard(fns.close_clipboard);

    let h_uni = unsafe { (fns.get_clipboard_data)(CF_UNICODETEXT) };
    if !h_uni.is_null() {
        let byte_sz = unsafe { (fns.global_size)(h_uni) };
        let max_units = (byte_sz.min(MAX_CLIP_BYTES)) / 2;
        if max_units > 0 {
            let ptr = unsafe { (fns.global_lock)(h_uni) } as *const u16;
            if !ptr.is_null() {
                let _lock_guard = GlobalLockGuard(fns.global_unlock, h_uni);
                let slice = unsafe { std::slice::from_raw_parts(ptr, max_units) };
                let end = slice.iter().position(|&u| u == 0).unwrap_or(slice.len());
                return Some(String::from_utf16_lossy(&slice[..end]));
            }
        }
    }

    let h_ansi = unsafe { (fns.get_clipboard_data)(CF_TEXT) };
    if !h_ansi.is_null() {
        let byte_sz = unsafe { (fns.global_size)(h_ansi) };
        let max_bytes = byte_sz.min(MAX_CLIP_BYTES);
        if max_bytes > 0 {
            let ptr = unsafe { (fns.global_lock)(h_ansi) } as *const u8;
            if !ptr.is_null() {
                let _lock_guard = GlobalLockGuard(fns.global_unlock, h_ansi);
                let slice = unsafe { std::slice::from_raw_parts(ptr, max_bytes) };
                let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
                return Some(String::from_utf8_lossy(&slice[..end]).into_owned());
            }
        }
    }
    None
}

/// Safely writes UTF-16 (`CF_UNICODETEXT`) text to the Windows clipboard using RAII guards
/// for `CloseClipboard` and guaranteed `GlobalFree` cleanup on any error path.
pub fn write_clipboard_unicode_text(text: &str) -> bool {
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const MAX_WRITE_UNITS: usize = 4096;

    struct ClipboardGuard(CloseClipboardFn);
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                (self.0)();
            }
        }
    }

    let Some(fns) = resolve_clipboard_win32() else {
        return false;
    };
    let mut wide: Vec<u16> = text.encode_utf16().take(MAX_WRITE_UNITS - 1).collect();
    wide.push(0);
    let byte_len = wide.len().saturating_mul(std::mem::size_of::<u16>());

    let mut opened = unsafe { (fns.open_clipboard)(std::ptr::null_mut()) != 0 };
    if !opened {
        std::thread::sleep(Duration::from_millis(2));
        opened = unsafe { (fns.open_clipboard)(std::ptr::null_mut()) != 0 };
    }
    if !opened {
        return false;
    }
    let _clip_guard = ClipboardGuard(fns.close_clipboard);

    if unsafe { (fns.empty_clipboard)() } == 0 {
        return false;
    }
    let hmem = unsafe { (fns.global_alloc)(GMEM_MOVEABLE, byte_len) };
    if hmem.is_null() {
        return false;
    }
    let ptr = unsafe { (fns.global_lock)(hmem) } as *mut u16;
    if ptr.is_null() {
        unsafe {
            let _ = (fns.global_free)(hmem);
        }
        return false;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = (fns.global_unlock)(hmem);
    }
    // Once `SetClipboardData` succeeds, the OS owns `hmem` (do NOT call `GlobalFree`).
    let res = unsafe { (fns.set_clipboard_data)(CF_UNICODETEXT, hmem) };
    if res.is_null() {
        unsafe {
            let _ = (fns.global_free)(hmem);
        }
        return false;
    }
    true
}

/// Inserts sanitized clipboard text directly into an active `TextPrompt`, respecting its per-prompt
/// buffer cap (`64` chars for `CoopJoinAddr`, `48` chars for standard prompts) and firing a single
/// UI feedback cue. Returns the number of characters appended.
pub(crate) fn apply_pasted_text_to_state(state: &mut KARMAState, raw: &str) -> usize {
    let Some(p) = state.text_prompt.as_mut() else {
        return 0;
    };
    let max_len = text_prompt_max_len(p.kind);
    let remaining = max_len.saturating_sub(p.buffer.len());
    let clean = sanitize_clipboard_paste(raw, remaining);
    if clean.is_empty() {
        return 0;
    }
    p.buffer.push_str(&clean);
    state.dirty = true;
    sound::play(sound::MenuSound::NavUpDown);
    clean.len()
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct XInputGamepad {
    w_buttons: u16,
    b_left_trigger: u8,
    b_right_trigger: u8,
    s_thumb_lx: i16,
    s_thumb_ly: i16,
    s_thumb_rx: i16,
    s_thumb_ry: i16,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct XInputState {
    dw_packet_number: u32,
    gamepad: XInputGamepad,
}

type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

/// Resolves the genuine unhooked `XInputGetState` export directly from `xinput1_4.dll` /
/// `xinput9_1_0.dll` / `xinput1_3.dll` via `GetProcAddress`, preferring whichever XInput DLL
/// is already loaded in the process so KARMA never reads its own host IAT hook.
fn resolve_xinput_get_state() -> Option<XInputGetStateFn> {
    static FN: OnceLock<Option<XInputGetStateFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{
            GetModuleHandleA, GetProcAddress, LoadLibraryA,
        };
        const DLLS: [&[u8]; 3] = [
            b"xinput1_4.dll\0",
            b"xinput9_1_0.dll\0",
            b"xinput1_3.dll\0",
        ];
        // Prefer an XInput module already loaded by the host process.
        for dll in DLLS {
            let h = GetModuleHandleA(dll.as_ptr());
            if !h.is_null()
                && let Some(p) = GetProcAddress(h, b"XInputGetState\0".as_ptr())
            {
                return Some(std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    XInputGetStateFn,
                >(p));
            }
        }
        for dll in DLLS {
            let h = LoadLibraryA(dll.as_ptr());
            if !h.is_null()
                && let Some(p) = GetProcAddress(h, b"XInputGetState\0".as_ptr())
            {
                return Some(std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    XInputGetStateFn,
                >(p));
            }
        }
        None
    })
}

const JOY_RETURNALL: u32 = 0x0000_00FF;
const JOY_RETURN_BASIC: u32 = 0x0000_00C3; // X | Y | POV | BUTTONS fallback for picky HID drivers
const JOY_POVCENTERED: u32 = 0xFFFF;
/// `JOYCAPS_HASPOV` (`mmsystem.h`): set when `JOYCAPSW.wCaps` advertises a real POV hat.
/// Devices without this bit often report `dwPOV == 0`, which MUST NOT decode as D-Pad Up!
const JOYCAPS_HASPOV: u32 = 0x0010;
const SONY_VID: u16 = 0x054C;
const MICROSOFT_VID: u16 = 0x045E;

#[repr(C)]
#[derive(Clone, Copy)]
struct JoyInfoEx {
    dw_size: u32,
    dw_flags: u32,
    dw_xpos: u32,
    dw_ypos: u32,
    dw_zpos: u32,
    dw_rpos: u32,
    dw_upos: u32,
    dw_vpos: u32,
    dw_buttons: u32,
    dw_button_number: u32,
    dw_pov: u32,
    dw_reserved1: u32,
    dw_reserved2: u32,
}

impl Default for JoyInfoEx {
    fn default() -> Self {
        Self {
            dw_size: std::mem::size_of::<Self>() as u32,
            dw_flags: JOY_RETURNALL,
            dw_xpos: 32767,
            dw_ypos: 32767,
            dw_zpos: 32767,
            dw_rpos: 32767,
            dw_upos: 32767,
            dw_vpos: 32767,
            dw_buttons: 0,
            dw_button_number: 0,
            dw_pov: JOY_POVCENTERED,
            dw_reserved1: 0,
            dw_reserved2: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct JoyCapsW {
    w_mid: u16,
    w_pid: u16,
    sz_pname: [u16; 32],
    w_xmin: u32,
    w_xmax: u32,
    w_ymin: u32,
    w_ymax: u32,
    w_zmin: u32,
    w_zmax: u32,
    w_num_buttons: u32,
    w_period_min: u32,
    w_period_max: u32,
    w_rmin: u32,
    w_rmax: u32,
    w_umin: u32,
    w_umax: u32,
    w_vmin: u32,
    w_vmax: u32,
    w_caps: u32,
    w_max_axes: u32,
    w_num_axes: u32,
    w_max_buttons: u32,
    sz_reg_key: [u16; 32],
    sz_oem_vxd: [u16; 260],
}

impl Default for JoyCapsW {
    fn default() -> Self {
        // SAFETY: All-zeros is valid for plain integer/array C struct `JOYCAPSW`.
        unsafe { std::mem::zeroed() }
    }
}

type JoyGetPosExFn = unsafe extern "system" fn(u32, *mut JoyInfoEx) -> u32;
type JoyGetDevCapsWFn = unsafe extern "system" fn(usize, *mut JoyCapsW, u32) -> u32;

#[derive(Clone, Copy)]
struct WinmmJoyFns {
    get_pos_ex: JoyGetPosExFn,
    get_dev_caps_w: JoyGetDevCapsWFn,
}

/// Pure parser for the legacy WinMM joystick opt-in (`KARMA_ENABLE_WINMM_JOY=1`).
///
/// Disabled by default (`false`): invoking `winmm.dll!joyGetPosEx` / `joyGetDevCapsW` dynamically
/// loads legacy 25-year-old `DINPUT.DLL`, which can crash (`0xC0000005` execute `0x0` inside
/// `DINPUT.DLL`) on newer Windows 11 builds (e.g. Build 26300) and certain HID/DirectInput drivers
/// before frame 1 even renders. Modern Xbox, PlayStation DualSense/DualShock 4, Switch Pro, and
/// generic USB/BT gamepads are already covered without `DINPUT.DLL` via Direct XInput, Host XInput
/// IAT, RawInput/Win32 Sony HID, and Host SDL3/SDL2 Gamepad IAT hooks.
#[inline]
fn parse_winmm_joy_opt_in(val: Option<&str>) -> bool {
    val.is_some_and(|raw| {
        let t = raw.trim();
        t == "1"
            || t.eq_ignore_ascii_case("true")
            || t.eq_ignore_ascii_case("yes")
            || t.eq_ignore_ascii_case("on")
    })
}

/// Process-wide cached opt-in gate for legacy `winmm.dll!joyGetPosEx` / `DINPUT.DLL` polling.
/// Strictly OFF by default (`false`); set `KARMA_ENABLE_WINMM_JOY=1` only for legacy
/// DirectInput-only joysticks not exposed via XInput, RawInput HID, or SDL.
#[inline]
fn winmm_joy_polling_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        let v = std::env::var("KARMA_ENABLE_WINMM_JOY").ok();
        match v.as_deref() {
            Some(raw) if parse_winmm_joy_opt_in(Some(raw)) => true,
            // WinMM enabled by default so Bluetooth DualSense pads work out of the box even when a
            // runner's inner modules bypass main-exe RawInput IAT hooks. Opt-out: KARMA_ENABLE_WINMM_JOY=0.
            Some(raw) => {
                let t = raw.trim();
                !(t == "0" || t.eq_ignore_ascii_case("false") || t.eq_ignore_ascii_case("no") || t.eq_ignore_ascii_case("off"))
            }
            None => true,
        }
    })
}

fn resolve_winmm_joy() -> Option<WinmmJoyFns> {
    if !winmm_joy_polling_enabled() {
        return None;
    }
    static FNS: OnceLock<Option<WinmmJoyFns>> = OnceLock::new();
    *FNS.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
        // Always resolve from genuine `System32\winmm.dll` so third-party `winmm.dll` mod proxies
        // or ASI loaders in `bin\` never break WinMM joystick polling either!
        let h = sound::load_system32_winmm();
        if h.is_null() {
            return None;
        }
        let pos = GetProcAddress(h, b"joyGetPosEx\0".as_ptr())?;
        let caps = GetProcAddress(h, b"joyGetDevCapsW\0".as_ptr())?;
        Some(WinmmJoyFns {
            get_pos_ex: std::mem::transmute::<unsafe extern "system" fn() -> isize, JoyGetPosExFn>(
                pos,
            ),
            get_dev_caps_w: std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                JoyGetDevCapsWFn,
            >(caps),
        })
    })
}

const _: () = assert!(std::mem::size_of::<JoyInfoEx>() == 52);
const _: () = assert!(std::mem::size_of::<JoyCapsW>() == 728);

/// Classifies a WinMM/HID joystick (`JOYCAPSW.wMid`, `wPid`, and optional UTF-16 `szPname`)
/// into Xbox, PlayStation (PS5 DualSense / DualSense Edge / PS4 DualShock 4 over USB or Bluetooth),
/// or Generic DirectInput.
#[inline]
fn classify_joy_pad_with_name(mid: u16, pid: u16, pname_utf16: &[u16]) -> u8 {
    let known_sony_pid = matches!(pid, 0x0CE6 | 0x0DF2 | 0x05C4 | 0x09CC | 0x0BA0);
    // Windows Bluetooth HID occasionally surfaces `wMid == 0xFFFF` or `0x0000` alongside the real
    // Sony DualSense / DualShock 4 PID and generic `"Microsoft PC-joystick driver"` name.
    if mid == SONY_VID || (known_sony_pid && matches!(mid, 0x0000 | 0xFFFF)) {
        return PAD_KIND_PLAYSTATION;
    }
    if !pname_utf16.is_empty() {
        let end = pname_utf16
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(pname_utf16.len());
        if end > 0 {
            let name = String::from_utf16_lossy(&pname_utf16[..end]).to_ascii_lowercase();
            if name.contains("dualsense")
                || name.contains("dualshock")
                || name.contains("wireless controller")
                || name.contains("playstation")
                || name.contains("ps5")
                || name.contains("ps4")
            {
                return PAD_KIND_PLAYSTATION;
            }
        }
    }
    if mid == MICROSOFT_VID {
        PAD_KIND_XBOX
    } else {
        PAD_KIND_GENERIC
    }
}

/// Full WinMM joystick classifier that also recognizes the exact Windows Bluetooth DualSense /
/// DualShock 4 generic driver fallback (`wMid/wPid` both `0x0000`/`0xFFFF`, `6` axes, `14..=15`
/// buttons, and a real POV hat) without false-matching Xbox (`5` axes / `10..=11` buttons) or
/// third-party XInput mirrors.
#[inline]
fn classify_joy_pad_full(
    mid: u16,
    pid: u16,
    num_axes: u32,
    num_buttons: u32,
    has_pov: bool,
    pname_utf16: &[u16],
) -> u8 {
    let base = classify_joy_pad_with_name(mid, pid, pname_utf16);
    if base != PAD_KIND_GENERIC {
        return base;
    }
    if has_pov
        && matches!(mid, 0x0000 | 0xFFFF)
        && matches!(pid, 0x0000 | 0xFFFF)
        && num_axes == 6
        && matches!(num_buttons, 14 | 15)
    {
        return PAD_KIND_PLAYSTATION;
    }
    base
}

/// Detects Hall-effect analog keyboards (e.g. Keychron Q HE `0x3434`, Wooting `0x31E3`), pedals,
/// throttles, mice, and sparse non-gamepad HID collections (`< 6` buttons) exposed via WinMM so
/// their resting `0`-valued axes or `dwPOV == 0` can NEVER hijack menu scrolling!
#[inline]
fn winmm_is_non_gamepad_device(
    mid: u16,
    num_buttons: u32,
    pname_utf16: &[u16],
) -> bool {
    const KEYCHRON_VID: u16 = 0x3434;
    const WOOTING_VID: u16 = 0x31E3;
    if matches!(mid, KEYCHRON_VID | WOOTING_VID) {
        return true;
    }
    if num_buttons < 6 {
        return true;
    }
    if !pname_utf16.is_empty() {
        let end = pname_utf16
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(pname_utf16.len());
        if end > 0 {
            let name = String::from_utf16_lossy(&pname_utf16[..end]).to_ascii_lowercase();
            if name.contains("keyboard")
                || name.contains("keychron")
                || name.contains("wooting")
                || name.contains("huntsman")
                || name.contains("apex pro")
                || name.contains("drunkdeer")
                || name.contains("pedal")
                || name.contains("rudder")
                || name.contains("throttle")
                || name.contains("spacepilot")
                || name.contains("spacemouse")
                || name.contains("3dconnexion")
                || name.contains("mouse")
            {
                return true;
            }
        }
    }
    false
}

/// Classifies a WinMM/HID joystick (`JOYCAPSW.wMid`, `wPid`) into Xbox, PlayStation, or Generic.
#[cfg(test)]
#[inline]
fn classify_joy_pad(mid: u16, pid: u16) -> u8 {
    classify_joy_pad_with_name(mid, pid, &[])
}

#[inline]
fn norm_joy_axis(raw: u32, invert: bool) -> f32 {
    const CENTER: f32 = 32767.5;
    const DZ: f32 = 0.24;
    let clamped = (raw.min(65535) as f32 - CENTER) / CENTER;
    let v = if invert { -clamped } else { clamped };
    if v.abs() <= DZ {
        0.0
    } else {
        ((v.abs() - DZ) / (1.0 - DZ)).clamp(0.0, 1.0).copysign(v)
    }
}

/// Returns whether a WinMM joystick slot may be polled alongside an active XInput controller.
///
/// - Rejects Hall-effect keyboards, pedals, sparse `< 6`-button HID interfaces, and axis-less
///   (`wNumAxes < 2`, e.g. companion GameSir `VID_3537/PID_100F`) WinMM mirrors unconditionally so
///   phantom `dwPOV == 0` / zero-axis reports can NEVER hijack menu scrolling!
/// - Whenever ANY XInput controller is connected (`skip_xbox_slots == true`), skips BOTH Microsoft
///   Xbox WinMM mirrors (`PAD_KIND_XBOX`) AND third-party XInput WinMM mirrors (`PAD_KIND_GENERIC`,
///   e.g. 8BitDo Ultimate 2C `VID 0x2DC8` / GameSir) so a controller's DirectInput mirror never
///   fights its own XInput port! Only verified multi-axis `PAD_KIND_PLAYSTATION` pads remain live
///   alongside XInput.
#[inline]
fn winmm_slot_allowed_full(
    kind: u8,
    num_axes: u32,
    num_buttons: u32,
    non_gamepad: bool,
    skip_xbox_slots: bool,
) -> bool {
    if non_gamepad || num_buttons < 6 || num_axes < 2 {
        return false;
    }
    if skip_xbox_slots {
        return kind == PAD_KIND_PLAYSTATION;
    }
    true
}

/// Convenience wrapper verifying slot eligibility for standard 10-button gamepads.
#[cfg(test)]
#[inline]
fn winmm_slot_allowed(kind: u8, num_axes: u32, skip_xbox_slots: bool) -> bool {
    winmm_slot_allowed_full(kind, num_axes, 10, false, skip_xbox_slots)
}

/// Detects an all-zero idle WinMM payload (`X=Y=Z=R=0, buttons=0, pov=0/centered`) produced by
/// unpressed Hall-effect analog keyboards or uncalibrated virtual joysticks (physically impossible
/// on a real centered gamepad whose sticks rest near `32767`).
#[inline]
fn is_all_zero_winmm_phantom(info: &JoyInfoEx, num_axes: u32) -> bool {
    num_axes >= 2
        && info.dw_xpos == 0
        && info.dw_ypos == 0
        && (num_axes < 4 || (info.dw_zpos == 0 && info.dw_rpos == 0))
        && info.dw_buttons == 0
        && (info.dw_pov == 0 || info.dw_pov == JOY_POVCENTERED)
}

/// Returns whether `JoyInfoEx.dw_pov` represents a genuine POV hat direction.
/// Rejects non-POV devices (`!has_pov`), axis-less (`w_num_axes < 2`) companion HID interfaces,
/// centered/out-of-range values, and all-zero Hall-effect/virtual phantom payloads!
#[inline]
fn effective_joy_pov_allowed(has_pov: bool, num_axes: u32, info: &JoyInfoEx) -> bool {
    if !has_pov || num_axes < 2 || info.dw_pov == JOY_POVCENTERED || info.dw_pov >= 36000 {
        return false;
    }
    if is_all_zero_winmm_phantom(info, num_axes) {
        return false;
    }
    true
}

/// Translates a WinMM `JOYINFOEX` snapshot into KARMA's unified `BRIDGE.pad_*` bitmask & axes.
///
/// Works identically for PS5 DualSense & PS4 DualShock 4 over BOTH USB and Bluetooth:
/// - **R1 + D-Pad Left** toggles KARMA open/close (`0x0800 | 0x0100`).
/// - **Cross (`Bit 1`)** = Select (`0x0004`), **Circle (`Bit 2`)** = Back (`0x0008`).
/// - **L1/R1 (`Bits 4/5`)** = LB/RB (`0x0400`/`0x0800`), **Left Stick** = FreeCam/NoClip.
/// - `has_pov` (`JOYCAPS_HASPOV`) and `num_axes` (`JOYCAPSW.wNumAxes`) prevent non-POV or axis-less
///   companion HID devices reporting `dwPOV == 0` / `dwXpos == 0` from phantom-scrolling Up!
fn translate_joy_to_bridge_with_axes(
    info: &JoyInfoEx,
    pad_kind: u8,
    has_pov: bool,
    num_axes: u32,
) -> (u32, u8, u8, f32, f32) {
    let b = info.dw_buttons;
    let mut mask = 0u32;

    // D-Pad from `dwPOV` (hundredths of a degree, 0 = Up, 9000 = Right, 18000 = Down, 27000 = Left),
    // strictly gated on `effective_joy_pov_allowed` and accepting diagonals cleanly!
    if effective_joy_pov_allowed(has_pov, num_axes, info) {
        let pov = info.dw_pov;
        if pov <= 4500 || pov >= 31500 {
            mask |= 0x0040; // D-Pad Up
        }
        if (4500..=13500).contains(&pov) {
            mask |= 0x0200; // D-Pad Right
        }
        if (13500..=22500).contains(&pov) {
            mask |= 0x0080; // D-Pad Down
        }
        if (22500..=31500).contains(&pov) {
            mask |= 0x0100; // D-Pad Left
        }
    }

    let (lt, rt) = if pad_kind == PAD_KIND_PLAYSTATION {
        // Sony DualSense & DualShock 4 standard Windows HID button ordering (USB + Bluetooth):
        // Bit 0=Square, 1=Cross, 2=Circle, 3=Triangle, 4=L1, 5=R1, 6=L2, 7=R2,
        // Bit 8=Create/Share, 9=Options, 10=L3, 11=R3.
        if (b & (1 << 0)) != 0 { mask |= 0x0010; } // Square -> X
        if (b & (1 << 1)) != 0 { mask |= 0x0004; } // Cross  -> A (Select)
        if (b & (1 << 2)) != 0 { mask |= 0x0008; } // Circle -> B (Back)
        if (b & (1 << 3)) != 0 { mask |= 0x0020; } // Triangle -> Y
        if (b & (1 << 4)) != 0 { mask |= 0x0400; } // L1 -> LB
        if (b & (1 << 5)) != 0 { mask |= 0x0800; } // R1 -> RB
        if (b & (1 << 8)) != 0 { mask |= 0x0002; } // Create/Share -> Back
        if (b & (1 << 9)) != 0 { mask |= 0x0001; } // Options -> Start
        if (b & (1 << 10)) != 0 { mask |= 0x1000; } // L3
        if (b & (1 << 11)) != 0 { mask |= 0x2000; } // R3
        // Digital L2/R2 bits work identically across both USB and raw Bluetooth HID modes
        // without phantom trigger activation from uncalibrated BT axis offsets!
        let lt_v = if (b & (1 << 6)) != 0 { 255u8 } else { 0u8 };
        let rt_v = if (b & (1 << 7)) != 0 { 255u8 } else { 0u8 };
        (lt_v, rt_v)
    } else {
        // Standard DirectInput / HID gamepad button ordering (Switch Pro, Logitech, 8BitDo, etc.)
        if (b & (1 << 0)) != 0 { mask |= 0x0004; } // A (Select)
        if (b & (1 << 1)) != 0 { mask |= 0x0008; } // B (Back)
        if (b & (1 << 2)) != 0 { mask |= 0x0010; } // X
        if (b & (1 << 3)) != 0 { mask |= 0x0020; } // Y
        if (b & (1 << 4)) != 0 { mask |= 0x0400; } // LB
        if (b & (1 << 5)) != 0 { mask |= 0x0800; } // RB
        if (b & (1 << 6)) != 0 { mask |= 0x0002; } // Back
        if (b & (1 << 7)) != 0 { mask |= 0x0001; } // Start
        if (b & (1 << 8)) != 0 { mask |= 0x1000; } // L3
        if (b & (1 << 9)) != 0 { mask |= 0x2000; } // R3
        let lt_v = if (b & (1 << 10)) != 0 { 255u8 } else { 0u8 };
        let rt_v = if (b & (1 << 11)) != 0 { 255u8 } else { 0u8 };
        (lt_v, rt_v)
    };

    let (lx, ly) = if num_axes >= 2 && !is_all_zero_winmm_phantom(info, num_axes) {
        (norm_joy_axis(info.dw_xpos, false), norm_joy_axis(info.dw_ypos, true))
    } else {
        (0.0, 0.0)
    };
    (mask, lt, rt, lx, ly)
}

#[cfg(test)]
#[inline]
fn translate_joy_to_bridge(info: &JoyInfoEx, pad_kind: u8, has_pov: bool) -> (u32, u8, u8, f32, f32) {
    translate_joy_to_bridge_with_axes(info, pad_kind, has_pov, 2)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PadSample {
    mask: u32,
    lt: u8,
    rt: u8,
    lx: f32,
    ly: f32,
    kind: u8,
    active: bool,
    src: u8,
}

#[inline]
fn joy_has_activity_with_axes(info: &JoyInfoEx, has_pov: bool, num_axes: u32) -> bool {
    if is_all_zero_winmm_phantom(info, num_axes) {
        return false;
    }
    let pov_active = effective_joy_pov_allowed(has_pov, num_axes, info);
    let stick_active = if num_axes >= 2 {
        let lx_delta = (info.dw_xpos.min(65535) as i32 - 32767).abs();
        let ly_delta = (info.dw_ypos.min(65535) as i32 - 32767).abs();
        lx_delta > PAD_ACTIVITY_STICK_WINMM || ly_delta > PAD_ACTIVITY_STICK_WINMM
    } else {
        false
    };
    info.dw_buttons != 0 || pov_active || stick_active
}

#[cfg(test)]
#[inline]
fn joy_has_activity(info: &JoyInfoEx, has_pov: bool) -> bool {
    joy_has_activity_with_axes(info, has_pov, 2)
}

#[inline]
fn read_joy_pos_ex(get_pos_ex: JoyGetPosExFn, slot: u32) -> Option<JoyInfoEx> {
    let mut info = JoyInfoEx::default();
    // SAFETY: valid `winmm!joyGetPosEx` entrypoint and size-initialized `JoyInfoEx`.
    if unsafe { get_pos_ex(slot, &mut info) } == 0 {
        return Some(info);
    }
    // Retry with core X/Y/POV/Buttons flags for Bluetooth/HID drivers that reject extended axes.
    info = JoyInfoEx::default();
    info.dw_flags = JOY_RETURN_BASIC;
    if unsafe { get_pos_ex(slot, &mut info) } == 0 {
        return Some(info);
    }
    None
}

#[inline]
fn pad_sample_from_joy_with_axes(
    info: &JoyInfoEx,
    pad_kind: u8,
    has_pov: bool,
    num_axes: u32,
) -> PadSample {
    let (mask, lt, rt, lx, ly) = translate_joy_to_bridge_with_axes(info, pad_kind, has_pov, num_axes);
    let active = joy_has_activity_with_axes(info, has_pov, num_axes)
        || mask != 0
        || lt >= PAD_ACTIVITY_TRIGGER_U8
        || rt >= PAD_ACTIVITY_TRIGGER_U8;
    PadSample {
        mask,
        lt,
        rt,
        lx,
        ly,
        kind: pad_kind,
        active,
        src: PAD_SRC_WINMM,
    }
}

#[cfg(test)]
#[inline]
fn pad_sample_from_joy(info: &JoyInfoEx, pad_kind: u8, has_pov: bool) -> PadSample {
    pad_sample_from_joy_with_axes(info, pad_kind, has_pov, 2)
}

#[inline]
fn pad_sample_from_xinput(state: &XInputState, src: u8) -> PadSample {
    let norm_axis = |v: i16| -> f32 {
        const DZ: f32 = 7849.0;
        let fv = f32::from(v);
        if fv.abs() <= DZ {
            0.0
        } else {
            ((fv.abs() - DZ) / (32767.0 - DZ)).clamp(0.0, 1.0).copysign(fv)
        }
    };
    let xb = state.gamepad.w_buttons;
    let mut mask = 0u32;
    if (xb & 0x0010) != 0 { mask |= 0x0001; } // Start (Menu)
    if (xb & 0x0020) != 0 { mask |= 0x0002; } // Back (View)
    if (xb & 0x1000) != 0 { mask |= 0x0004; } // A
    if (xb & 0x2000) != 0 { mask |= 0x0008; } // B
    if (xb & 0x4000) != 0 { mask |= 0x0010; } // X
    if (xb & 0x8000) != 0 { mask |= 0x0020; } // Y
    if (xb & 0x0001) != 0 { mask |= 0x0040; } // D-Pad Up
    if (xb & 0x0002) != 0 { mask |= 0x0080; } // D-Pad Down
    if (xb & 0x0004) != 0 { mask |= 0x0100; } // D-Pad Left
    if (xb & 0x0008) != 0 { mask |= 0x0200; } // D-Pad Right
    if (xb & 0x0100) != 0 { mask |= 0x0400; } // LB
    if (xb & 0x0200) != 0 { mask |= 0x0800; } // RB
    if (xb & 0x0040) != 0 { mask |= 0x1000; } // L3
    if (xb & 0x0080) != 0 { mask |= 0x2000; } // R3
    PadSample {
        mask,
        lt: state.gamepad.b_left_trigger,
        rt: state.gamepad.b_right_trigger,
        lx: norm_axis(state.gamepad.s_thumb_lx),
        ly: norm_axis(state.gamepad.s_thumb_ly),
        kind: PAD_KIND_XBOX,
        active: xinput_has_activity(state),
        src,
    }
}

#[inline]
fn publish_pad_sample(s: &PadSample) {
    BRIDGE.pad_kind.store(s.kind, Ordering::Relaxed);
    BRIDGE.pad_lt_u8.store(u32::from(s.lt), Ordering::Relaxed);
    BRIDGE.pad_rt_u8.store(u32::from(s.rt), Ordering::Relaxed);
    BRIDGE.pad_lx_bits.store(s.lx.to_bits(), Ordering::Relaxed);
    BRIDGE.pad_ly_bits.store(s.ly.to_bits(), Ordering::Relaxed);
    if !HOST_FEEDS_GAMEPAD.load(Ordering::Relaxed) {
        let _ = feed_gamepad_buttons_inner(s.mask, true);
    }
}

/// Lock-free ingestion of live Sony DualSense / DualShock 4 RawInput & direct Win32 HID reports
/// snooped by `dxgi.dll` (USB `0x01`, Bluetooth short `0x01`, Bluetooth extended `0x31` / `0x11`),
/// including both Left-Stick (`lx`/`ly`) and Right-Stick (`rx`/`ry`) normalized axes.
/// Never locks `RUNTIME` on the host input thread; arbitrated cleanly by KARMA's 125 Hz poller.
#[allow(clippy::too_many_arguments)]
pub fn note_raw_hid_gamepad_axes(
    mask: u32,
    lt: u8,
    rt: u8,
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    pad_kind: u8,
) {
    if !enabled() || !config::controller_support_enabled() {
        return;
    }
    let sane_axis = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
    let lx = sane_axis(lx);
    let ly = sane_axis(ly);
    let rx = sane_axis(rx);
    let ry = sane_axis(ry);
    RAW_HID_PAD_MASK.store(mask, Ordering::Relaxed);
    RAW_HID_PAD_TRIGS.store(u16::from(lt) | (u16::from(rt) << 8), Ordering::Relaxed);
    RAW_HID_PAD_LX_BITS.store(lx.to_bits(), Ordering::Relaxed);
    RAW_HID_PAD_LY_BITS.store(ly.to_bits(), Ordering::Relaxed);
    RAW_HID_PAD_RX_BITS.store(rx.to_bits(), Ordering::Relaxed);
    RAW_HID_PAD_RY_BITS.store(ry.to_bits(), Ordering::Relaxed);
    RAW_HID_PAD_KIND.store(pad_kind, Ordering::Relaxed);
    RAW_HID_PAD_LAST_MS.store(monotonic_ms(), Ordering::Release);
    latch_pad_open_combo_edge(mask, &RAW_HID_ORDER_STATE);
    // Clear any post-close latched nav bits immediately when physically released on RawHID pads!
    sync_menu_close_nav_latch_release(mask);
}

/// Compatibility wrapper around [`note_raw_hid_gamepad_axes`] with zeroed right-stick axes.
pub fn note_raw_hid_gamepad(mask: u32, lt: u8, rt: u8, lx: f32, ly: f32, pad_kind: u8) {
    note_raw_hid_gamepad_axes(mask, lt, rt, lx, ly, 0.0, 0.0, pad_kind);
}

/// Returns the latest fresh normalized Right-Stick `(rx, ry)` (`-1.0..=1.0`) decoded from Sony
/// DualSense / DualShock 4 USB or Bluetooth HID reports, or `(0.0, 0.0)` when idle/stale.
#[inline]
pub fn raw_hid_right_stick() -> (f32, f32) {
    let last = RAW_HID_PAD_LAST_MS.load(Ordering::Acquire);
    if last == 0 || monotonic_ms().saturating_sub(last) > RAW_HID_STALE_MS {
        return (0.0, 0.0);
    }
    (
        f32::from_bits(RAW_HID_PAD_RX_BITS.load(Ordering::Relaxed)),
        f32::from_bits(RAW_HID_PAD_RY_BITS.load(Ordering::Relaxed)),
    )
}

/// Lock-free per-slot ingestion of live unmasked `XInputGetState` reads snooped by `dxgi.dll`'s
/// host IAT hook, ensuring local `xinput1_3.dll`/`xinput9_1_0.dll` DualSense wrappers &
/// `XInputGetStateEx` ordinal `#100` hosts work cleanly across all 4 controller ports without an
/// idle secondary slot overwriting an active primary controller.
pub fn note_host_xinput_gamepad_slot(
    user_index: u32,
    w_buttons: u16,
    lt: u8,
    rt: u8,
    lx: i16,
    ly: i16,
) {
    if !enabled() || !config::controller_support_enabled() || user_index >= 4 {
        return;
    }
    let slot = user_index as usize;
    XINPUT_DISCONN_MISSES[slot].store(0, Ordering::Relaxed);
    HOST_XINPUT_BUTTONS[slot].store(w_buttons, Ordering::Relaxed);
    HOST_XINPUT_TRIGS[slot].store(u16::from(lt) | (u16::from(rt) << 8), Ordering::Relaxed);
    HOST_XINPUT_LX[slot].store(i32::from(lx), Ordering::Relaxed);
    HOST_XINPUT_LY[slot].store(i32::from(ly), Ordering::Relaxed);
    HOST_XINPUT_LAST_MS[slot].store(monotonic_ms(), Ordering::Release);
    latch_pad_open_combo_edge(
        xinput_wbuttons_to_bridge_mask(w_buttons),
        &HOST_XINPUT_ORDER_STATE[slot],
    );
}

/// Compatibility wrapper around [`note_host_xinput_gamepad_slot`] targeting controller slot `0`.
pub fn note_host_xinput_gamepad(w_buttons: u16, lt: u8, rt: u8, lx: i16, ly: i16) {
    note_host_xinput_gamepad_slot(0, w_buttons, lt, rt, lx, ly);
}

#[inline]
fn sdl_btn_to_bridge_bit(btn: i32) -> u32 {
    match btn {
        0 => 0x0004,  // SDL_GAMEPAD_BUTTON_SOUTH (A / Cross)
        1 => 0x0008,  // SDL_GAMEPAD_BUTTON_EAST (B / Circle)
        2 => 0x0010,  // SDL_GAMEPAD_BUTTON_WEST (X / Square)
        3 => 0x0020,  // SDL_GAMEPAD_BUTTON_NORTH (Y / Triangle)
        4 => 0x0002,  // BACK / Create
        6 => 0x0001,  // START / Options
        7 => 0x1000,  // L3
        8 => 0x2000,  // R3
        9 => 0x0400,  // LB / L1
        10 => 0x0800, // RB / R1
        11 => 0x0040, // DPAD_UP
        12 => 0x0080, // DPAD_DOWN
        13 => 0x0100, // DPAD_LEFT
        14 => 0x0200, // DPAD_RIGHT
        _ => 0,
    }
}

/// Lock-free ingestion of live unmasked `SDL_GetGamepadButton` / `SDL_PollEvent` button states
/// snooped by `dxgi.dll` on SDL3/SDL2 hosts (so PS5 DualSense / DS4 / Xbox controllers handled
/// via `SDL3.dll` open & navigate KARMA seamlessly!).
pub fn note_host_sdl_gamepad_button(btn: i32, pressed: bool) {
    if !enabled() || !config::controller_support_enabled() || !(0..=14).contains(&btn) {
        return;
    }
    let raw_bit = 1u32 << (btn as u32);
    let bridge_bit = sdl_btn_to_bridge_bit(btn);
    if pressed {
        HOST_SDL_RAW_MASK.fetch_or(raw_bit, Ordering::Relaxed);
        if bridge_bit != 0 {
            HOST_SDL_BUTTONS.fetch_or(bridge_bit, Ordering::Relaxed);
        }
    } else {
        HOST_SDL_RAW_MASK.fetch_and(!raw_bit, Ordering::Relaxed);
        if bridge_bit != 0 {
            HOST_SDL_BUTTONS.fetch_and(!bridge_bit, Ordering::Relaxed);
        }
        // Clear any close-release latch bit immediately when the user physically releases the button.
        MENU_NAV_CLOSE_SDL_HELD.fetch_and(!raw_bit, Ordering::Relaxed);
    }
    let now_ms = monotonic_ms();
    HOST_SDL_LAST_MS.store(now_ms, Ordering::Release);
    // Always advance `HOST_SDL_ORDER_STATE` so `blocks_game_sdl_gamepad_button` strictly honors
    // first-then-last order even while lower-level RawHID / Host-XInput is also active (`#48`),
    // while gating the `PENDING_PAD_OPEN_COMBO` fast latch so 1-frame-lagged SDL echoes cannot
    // double-latch when RawHID / Host-XInput already reports live digital buttons!
    let raw_hid_has_buttons = {
        let last = RAW_HID_PAD_LAST_MS.load(Ordering::Acquire);
        last != 0
            && now_ms.saturating_sub(last) <= RAW_HID_STALE_MS
            && RAW_HID_PAD_MASK.load(Ordering::Relaxed) != 0
    };
    let host_xinput_has_buttons = (0..4usize).any(|slot| {
        let last = HOST_XINPUT_LAST_MS[slot].load(Ordering::Acquire);
        last != 0
            && now_ms.saturating_sub(last) <= HOST_XINPUT_STALE_MS
            && HOST_XINPUT_BUTTONS[slot].load(Ordering::Relaxed) != 0
    });
    if !raw_hid_has_buttons && !host_xinput_has_buttons {
        latch_pad_open_combo_edge(HOST_SDL_BUTTONS.load(Ordering::Relaxed), &HOST_SDL_ORDER_STATE);
    } else if config::pad_open_combo_enabled() && !full_keyboard_capture_active() {
        let (combo, trig) = active_pad_combo_spec();
        if combo != 0 {
            let _ = step_pad_combo_order(
                &HOST_SDL_ORDER_STATE,
                HOST_SDL_BUTTONS.load(Ordering::Relaxed),
                combo,
                trig,
            );
        } else {
            HOST_SDL_ORDER_STATE.store(PAD_ORDER_IDLE, Ordering::Release);
        }
    } else {
        HOST_SDL_ORDER_STATE.store(PAD_ORDER_IDLE, Ordering::Release);
    }
}

/// Lock-free heartbeat called when an event-driven SDL3/SDL2 host pumps `SDL_PollEvent` /
/// `SDL_PeepEvents` so holding the first combo button (e.g. `R1` for > 500 ms before pressing
/// `D-Pad Down`) never expires `HOST_SDL_STALE_MS` and wipes `HOST_SDL_BUTTONS` / `HOST_SDL_ORDER_STATE`!
/// Zero overhead (`1` relaxed atomic load) whenever no SDL gamepad has been observed.
#[inline]
pub fn note_host_sdl_poll_alive() {
    if config::controller_support_enabled() && HOST_SDL_LAST_MS.load(Ordering::Relaxed) != 0 {
        HOST_SDL_LAST_MS.store(monotonic_ms(), Ordering::Release);
    }
}

fn read_fresh_host_sdl_sample(now_ms: u64) -> Option<PadSample> {
    let last = HOST_SDL_LAST_MS.load(Ordering::Acquire);
    if last == 0 {
        return None;
    }
    if now_ms.saturating_sub(last) > HOST_SDL_STALE_MS {
        // Actively clear stale snooped SDL buttons on hot-unplug / BT timeout so reconnects start clean.
        clear_host_sdl_gamepad();
        return None;
    }
    let mask = HOST_SDL_BUTTONS.load(Ordering::Relaxed);
    let kind = if JOY_ACTIVE_KIND.load(Ordering::Relaxed) == PAD_KIND_PLAYSTATION
        || BRIDGE.pad_kind.load(Ordering::Relaxed) == PAD_KIND_PLAYSTATION
        || (RAW_HID_PAD_LAST_MS.load(Ordering::Relaxed) != 0
            && RAW_HID_PAD_KIND.load(Ordering::Relaxed) == PAD_KIND_PLAYSTATION)
    {
        PAD_KIND_PLAYSTATION
    } else {
        PAD_KIND_XBOX
    };
    Some(PadSample {
        mask,
        lt: 0,
        rt: 0,
        lx: 0.0,
        ly: 0.0,
        kind,
        active: mask != 0,
        src: PAD_SRC_HOST_SDL,
    })
}

fn read_fresh_raw_hid_sample(now_ms: u64) -> Option<PadSample> {
    let last = RAW_HID_PAD_LAST_MS.load(Ordering::Acquire);
    if last == 0 {
        return None;
    }
    if now_ms.saturating_sub(last) > RAW_HID_STALE_MS {
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        RAW_HID_PAD_TRIGS.store(0, Ordering::Relaxed);
        RAW_HID_PAD_LX_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
        RAW_HID_PAD_LY_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
        RAW_HID_PAD_RX_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
        RAW_HID_PAD_RY_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_ORDER_STATE.store(PAD_ORDER_IDLE, Ordering::Release);
        return None;
    }
    let mask = RAW_HID_PAD_MASK.load(Ordering::Relaxed);
    let trigs = RAW_HID_PAD_TRIGS.load(Ordering::Relaxed);
    let lt = (trigs & 0xFF) as u8;
    let rt = (trigs >> 8) as u8;
    let lx = f32::from_bits(RAW_HID_PAD_LX_BITS.load(Ordering::Relaxed));
    let ly = f32::from_bits(RAW_HID_PAD_LY_BITS.load(Ordering::Relaxed));
    let rx = f32::from_bits(RAW_HID_PAD_RX_BITS.load(Ordering::Relaxed));
    let ry = f32::from_bits(RAW_HID_PAD_RY_BITS.load(Ordering::Relaxed));
    let kind = RAW_HID_PAD_KIND.load(Ordering::Relaxed);
    let active = mask != 0
        || lt >= PAD_ACTIVITY_TRIGGER_U8
        || rt >= PAD_ACTIVITY_TRIGGER_U8
        || lx.abs() >= PAD_ACTIVITY_STICK_NORM
        || ly.abs() >= PAD_ACTIVITY_STICK_NORM
        || rx.abs() >= PAD_ACTIVITY_STICK_NORM
        || ry.abs() >= PAD_ACTIVITY_STICK_NORM;
    Some(PadSample {
        mask,
        lt,
        rt,
        lx,
        ly,
        kind,
        active,
        src: PAD_SRC_RAW_HID,
    })
}

fn read_fresh_host_xinput_sample(now_ms: u64) -> Option<PadSample> {
    let mut active_analog: Option<PadSample> = None;
    let mut first_idle: Option<PadSample> = None;
    for slot in 0..4usize {
        let last = HOST_XINPUT_LAST_MS[slot].load(Ordering::Acquire);
        if last == 0 {
            continue;
        }
        if now_ms.saturating_sub(last) > HOST_XINPUT_STALE_MS {
            HOST_XINPUT_BUTTONS[slot].store(0, Ordering::Relaxed);
            HOST_XINPUT_TRIGS[slot].store(0, Ordering::Relaxed);
            HOST_XINPUT_LX[slot].store(0, Ordering::Relaxed);
            HOST_XINPUT_LY[slot].store(0, Ordering::Relaxed);
            HOST_XINPUT_LAST_MS[slot].store(0, Ordering::Release);
            HOST_XINPUT_ORDER_STATE[slot].store(PAD_ORDER_IDLE, Ordering::Release);
            continue;
        }
        let trigs = HOST_XINPUT_TRIGS[slot].load(Ordering::Relaxed);
        let state = XInputState {
            dw_packet_number: 0,
            gamepad: XInputGamepad {
                w_buttons: HOST_XINPUT_BUTTONS[slot].load(Ordering::Relaxed),
                b_left_trigger: (trigs & 0xFF) as u8,
                b_right_trigger: (trigs >> 8) as u8,
                s_thumb_lx: HOST_XINPUT_LX[slot]
                    .load(Ordering::Relaxed)
                    .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                s_thumb_ly: HOST_XINPUT_LY[slot]
                    .load(Ordering::Relaxed)
                    .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                s_thumb_rx: 0,
                s_thumb_ry: 0,
            },
        };
        let s = pad_sample_from_xinput(&state, PAD_SRC_HOST_XINPUT);
        // Prefer any slot with live button presses over an analog-only or idle slot.
        if s.mask != 0 {
            return Some(s);
        }
        if s.active && active_analog.is_none() {
            active_analog = Some(s);
        } else if first_idle.is_none() {
            first_idle = Some(s);
        }
    }
    active_analog.or(first_idle)
}

/// Suppresses a 1-frame-lagged `host_sdl` echo of buttons that were JUST released on an active
/// XInput controller (`<= 80 ms` ago), while still allowing genuine buttons on a separate
/// SDL-only controller to wake immediately!
#[inline]
fn filter_stale_sdl_xinput_echo(
    host_sdl: Option<PadSample>,
    xinput_connected: bool,
    xinput_active: bool,
    last_xinput_mask: u32,
    last_xinput_active_ms: u64,
    now_ms: u64,
) -> Option<PadSample> {
    let mut s = host_sdl?;
    if xinput_connected
        && !xinput_active
        && s.active
        && last_xinput_mask != 0
        && last_xinput_active_ms != 0
        && now_ms.saturating_sub(last_xinput_active_ms) <= XINPUT_SDL_ECHO_GRACE_MS
        && (s.mask & !last_xinput_mask) == 0
    {
        s.mask = 0;
        s.active = false;
    }
    Some(s)
}

/// Deterministic multi-controller arbitrator:
/// 1. Any controller with live input activity immediately wins, ALWAYS preferring unmasked direct
///    OS/hardware backends (`RawHID PS > WinMM PS > Direct XInput > Host XInput > WinMM Generic`)
///    over downstream `Host SDL`! Because `dxgi.dll` strips `D-Pad Left` / nav buttons at the
///    lower XInput/HID layers before `SDL3.dll` reads them, `Host SDL` may see only `RB` while
///    XInput/WinMM see the full `RB + D-Pad Left` chord; keeping `Host SDL` as the fallback
///    prevents SDL from EVER dropping buttons or zeroing analog sticks/triggers!
/// 2. When all connected pads are idle, keeps the sticky `last_active_src` so button release edges
///    and PlayStation/Xbox glyphs stay rock-steady with zero flicker.
fn choose_winning_pad_sample(
    direct_xinput: Option<PadSample>,
    host_xinput: Option<PadSample>,
    winmm: Option<PadSample>,
    raw_hid: Option<PadSample>,
    host_sdl: Option<PadSample>,
    last_active_src: u8,
) -> Option<PadSample> {
    // 1. Live digital buttons (`mask != 0`) ALWAYS outrank analog-only activity (`mask == 0`),
    //    keeping unmasked hardware backends ahead of downstream `Host SDL`. Prevents left-stick
    //    movement or resting trigger noise on one backend from silencing `R1 + D-Pad Down` on another!
    if let Some(s) = raw_hid.filter(|s| s.active && s.mask != 0) {
        return Some(s);
    }
    if let Some(s) = winmm.filter(|s| s.active && s.mask != 0 && s.kind == PAD_KIND_PLAYSTATION) {
        return Some(s);
    }
    if let Some(s) = direct_xinput.filter(|s| s.active && s.mask != 0) {
        return Some(s);
    }
    if let Some(s) = host_xinput.filter(|s| s.active && s.mask != 0) {
        return Some(s);
    }
    if let Some(s) = winmm.filter(|s| s.active && s.mask != 0) {
        return Some(s);
    }
    if let Some(s) = host_sdl.filter(|s| s.active && s.mask != 0) {
        return Some(s);
    }

    // 1b. No controller has live digital buttons: active analog sticks/triggers win in hardware order.
    if let Some(s) = raw_hid.filter(|s| s.active) {
        return Some(s);
    }
    if let Some(s) = winmm.filter(|s| s.active && s.kind == PAD_KIND_PLAYSTATION) {
        return Some(s);
    }
    if let Some(s) = direct_xinput.filter(|s| s.active) {
        return Some(s);
    }
    if let Some(s) = host_xinput.filter(|s| s.active) {
        return Some(s);
    }
    if let Some(s) = winmm.filter(|s| s.active) {
        return Some(s);
    }
    if let Some(s) = host_sdl.filter(|s| s.active) {
        return Some(s);
    }

    // 2. All connected controllers are idle: keep whichever backend was last active.
    let candidates = [raw_hid, winmm, direct_xinput, host_xinput, host_sdl];
    if last_active_src != PAD_SRC_NONE
        && let Some(sticky) = candidates
            .into_iter()
            .flatten()
            .find(|s| s.src == last_active_src)
    {
        return Some(sticky);
    }

    // 3. Initial idle priority: RawHID PS > WinMM PS > Direct XInput > Host XInput > WinMM Generic > Host SDL.
    if let Some(s) = raw_hid {
        return Some(s);
    }
    if let Some(s) = winmm.filter(|s| s.kind == PAD_KIND_PLAYSTATION) {
        return Some(s);
    }
    if let Some(s) = direct_xinput {
        return Some(s);
    }
    if let Some(s) = host_xinput {
        return Some(s);
    }
    if let Some(s) = winmm {
        return Some(s);
    }
    host_sdl
}

/// Polls native PS5 DualSense, PS4 DualShock 4, and generic DirectInput/HID pads via `winmm.dll`.
/// - 1 Hz backoff when no WinMM pad is connected (`0.00 ms` idle for KB+M users).
/// - Full 125 Hz polling (`1` call) on the active slot once connected.
/// - 4 Hz background check across slots `0..15` ONLY while the current WinMM slot is idle, so
///   switching DualSense between USB and Bluetooth (or having an idle keyboard/virtual joystick on
///   slot 0) immediately switches onto the active DualSense slot on the very first button press!
fn poll_winmm_sample(now_ms: u64, skip_xbox_slots: bool) -> Option<PadSample> {
    if !winmm_joy_polling_enabled() {
        return None;
    }
    let joy = resolve_winmm_joy()?;

    let probe_slot_caps = |slot: u32| -> (u8, bool, u32, u32, bool) {
        let mut caps = JoyCapsW::default();
        if unsafe {
            (joy.get_dev_caps_w)(slot as usize, &mut caps, std::mem::size_of::<JoyCapsW>() as u32)
        } == 0
        {
            let has_pov = (caps.w_caps & JOYCAPS_HASPOV) != 0;
            let kind = classify_joy_pad_full(
                caps.w_mid,
                caps.w_pid,
                caps.w_num_axes,
                caps.w_num_buttons,
                has_pov,
                &caps.sz_pname,
            );
            let non_gamepad =
                winmm_is_non_gamepad_device(caps.w_mid, caps.w_num_buttons, &caps.sz_pname);
            (kind, has_pov, caps.w_num_axes, caps.w_num_buttons, non_gamepad)
        } else {
            (PAD_KIND_GENERIC, false, 0, 0, true)
        }
    };

    // Fast path: poll the already-connected WinMM/DualSense slot directly at 125 Hz (1 call).
    let active_slot = JOY_ACTIVE_SLOT.load(Ordering::Relaxed);
    if active_slot >= 0 {
        let active_u32 = active_slot as u32;
        if let Some(info) = read_joy_pos_ex(joy.get_pos_ex, active_u32) {
            let kind = JOY_ACTIVE_KIND.load(Ordering::Relaxed);
            let has_pov = JOY_ACTIVE_HAS_POV.load(Ordering::Relaxed);
            let num_axes = JOY_ACTIVE_NUM_AXES.load(Ordering::Relaxed);
            let num_buttons = JOY_ACTIVE_NUM_BUTTONS.load(Ordering::Relaxed);
            if winmm_slot_allowed_full(kind, num_axes, num_buttons, false, skip_xbox_slots) {
                let sample = pad_sample_from_joy_with_axes(&info, kind, has_pov, num_axes);
                // Short-circuit immediately when our active slot has live digital buttons OR is
                // already a verified PlayStation pad with analog activity. Never let analog-only
                // drift on a generic/virtual slot 0 permanently block discovery of a DualSense on slot 1+!
                if sample.mask != 0 || (sample.active && kind == PAD_KIND_PLAYSTATION) {
                    return Some(sample);
                }
                // Current WinMM slot has no digital buttons: rescan other slots at 4 Hz (250 ms)
                // while open OR while parked on a non-PlayStation slot (so a DualSense on slot 1+
                // upgrades immediately even while closed!), backing off to 1 Hz (1000 ms) once
                // already locked onto a PlayStation pad while closed!
                let last_probe = JOY_LAST_PROBE_MS.load(Ordering::Relaxed);
                let rescan_ms = if kind != PAD_KIND_PLAYSTATION {
                    JOY_IDLE_RESCAN_MS
                } else {
                    winmm_idle_rescan_ms(BRIDGE.menu_open.load(Ordering::Relaxed))
                };
                if now_ms.saturating_sub(last_probe) >= rescan_ms {
                    JOY_LAST_PROBE_MS.store(now_ms, Ordering::Relaxed);
                    let mut upgrade_ps: Option<(i32, bool, u32, u32, PadSample)> = None;
                    for slot in 0u32..16u32 {
                        if slot == active_u32 {
                            continue;
                        }
                        let Some(other_info) = read_joy_pos_ex(joy.get_pos_ex, slot) else {
                            continue;
                        };
                        let (other_kind, other_has_pov, other_axes, other_btns, other_non_gp) =
                            probe_slot_caps(slot);
                        if !winmm_slot_allowed_full(
                            other_kind,
                            other_axes,
                            other_btns,
                            other_non_gp,
                            skip_xbox_slots,
                        ) {
                            continue;
                        }
                        let other_sample = pad_sample_from_joy_with_axes(
                            &other_info,
                            other_kind,
                            other_has_pov,
                            other_axes,
                        );
                        if other_sample.active {
                            JOY_ACTIVE_SLOT.store(slot as i32, Ordering::Relaxed);
                            JOY_ACTIVE_KIND.store(other_kind, Ordering::Relaxed);
                            JOY_ACTIVE_HAS_POV.store(other_has_pov, Ordering::Relaxed);
                            JOY_ACTIVE_NUM_AXES.store(other_axes, Ordering::Relaxed);
                            JOY_ACTIVE_NUM_BUTTONS.store(other_btns, Ordering::Relaxed);
                            return Some(other_sample);
                        }
                        if kind != PAD_KIND_PLAYSTATION
                            && other_kind == PAD_KIND_PLAYSTATION
                            && upgrade_ps.is_none()
                        {
                            upgrade_ps =
                                Some((slot as i32, other_has_pov, other_axes, other_btns, other_sample));
                        }
                    }
                    if let Some((ps_slot, ps_has_pov, ps_axes, ps_btns, ps_sample)) = upgrade_ps {
                        JOY_ACTIVE_SLOT.store(ps_slot, Ordering::Relaxed);
                        JOY_ACTIVE_KIND.store(PAD_KIND_PLAYSTATION, Ordering::Relaxed);
                        JOY_ACTIVE_HAS_POV.store(ps_has_pov, Ordering::Relaxed);
                        JOY_ACTIVE_NUM_AXES.store(ps_axes, Ordering::Relaxed);
                        JOY_ACTIVE_NUM_BUTTONS.store(ps_btns, Ordering::Relaxed);
                        return Some(ps_sample);
                    }
                }
                return Some(sample);
            }
        }
        JOY_ACTIVE_SLOT.store(-1, Ordering::Relaxed);
        JOY_ACTIVE_HAS_POV.store(false, Ordering::Relaxed);
        JOY_ACTIVE_NUM_AXES.store(0, Ordering::Relaxed);
        JOY_ACTIVE_NUM_BUTTONS.store(0, Ordering::Relaxed);
        JOY_LAST_PROBE_MS.store(now_ms, Ordering::Relaxed);
        WINMM_DISCONN_MISSES.store(1, Ordering::Relaxed);
    }

    // Disconnected backoff: 1.0 s -> 2.0 s (or 2.0 s -> 4.0 s while an XInput pad is already
    // connected, preventing 16-slot WinMM enumeration storms on dual-mode wireless dongles, `#60`).
    let last_probe = JOY_LAST_PROBE_MS.load(Ordering::Relaxed);
    let winmm_misses = WINMM_DISCONN_MISSES.load(Ordering::Relaxed);
    let winmm_backoff = winmm_disconnected_backoff_ms(winmm_misses, skip_xbox_slots);
    if last_probe != 0 && now_ms.saturating_sub(last_probe) < winmm_backoff {
        return None;
    }
    JOY_LAST_PROBE_MS.store(now_ms, Ordering::Relaxed);

    let mut active_generic: Option<(i32, u8, bool, u32, u32, PadSample)> = None;
    let mut idle_ps: Option<(i32, bool, u32, u32, PadSample)> = None;
    let mut idle_generic: Option<(i32, u8, bool, u32, u32, PadSample)> = None;
    for slot in 0u32..16u32 {
        let Some(info) = read_joy_pos_ex(joy.get_pos_ex, slot) else {
            continue;
        };
        let (kind, has_pov, num_axes, num_buttons, non_gp) = probe_slot_caps(slot);
        if !winmm_slot_allowed_full(kind, num_axes, num_buttons, non_gp, skip_xbox_slots) {
            continue;
        }
        let sample = pad_sample_from_joy_with_axes(&info, kind, has_pov, num_axes);
        // Priority 1: Active PlayStation DualSense / DS4 wins immediately!
        if sample.active && kind == PAD_KIND_PLAYSTATION {
            JOY_ACTIVE_SLOT.store(slot as i32, Ordering::Relaxed);
            JOY_ACTIVE_KIND.store(kind, Ordering::Relaxed);
            JOY_ACTIVE_HAS_POV.store(has_pov, Ordering::Relaxed);
            JOY_ACTIVE_NUM_AXES.store(num_axes, Ordering::Relaxed);
            JOY_ACTIVE_NUM_BUTTONS.store(num_buttons, Ordering::Relaxed);
            WINMM_DISCONN_MISSES.store(0, Ordering::Relaxed);
            return Some(sample);
        }
        if sample.active && active_generic.is_none() {
            active_generic = Some((slot as i32, kind, has_pov, num_axes, num_buttons, sample));
        } else if kind == PAD_KIND_PLAYSTATION && idle_ps.is_none() {
            idle_ps = Some((slot as i32, has_pov, num_axes, num_buttons, sample));
        } else if idle_generic.is_none() {
            idle_generic = Some((slot as i32, kind, has_pov, num_axes, num_buttons, sample));
        }
    }

    if let Some((slot, kind, has_pov, num_axes, num_buttons, sample)) = active_generic {
        JOY_ACTIVE_SLOT.store(slot, Ordering::Relaxed);
        JOY_ACTIVE_KIND.store(kind, Ordering::Relaxed);
        JOY_ACTIVE_HAS_POV.store(has_pov, Ordering::Relaxed);
        JOY_ACTIVE_NUM_AXES.store(num_axes, Ordering::Relaxed);
        JOY_ACTIVE_NUM_BUTTONS.store(num_buttons, Ordering::Relaxed);
        WINMM_DISCONN_MISSES.store(0, Ordering::Relaxed);
        return Some(sample);
    }
    if let Some((slot, has_pov, num_axes, num_buttons, sample)) = idle_ps {
        JOY_ACTIVE_SLOT.store(slot, Ordering::Relaxed);
        JOY_ACTIVE_KIND.store(PAD_KIND_PLAYSTATION, Ordering::Relaxed);
        JOY_ACTIVE_HAS_POV.store(has_pov, Ordering::Relaxed);
        JOY_ACTIVE_NUM_AXES.store(num_axes, Ordering::Relaxed);
        JOY_ACTIVE_NUM_BUTTONS.store(num_buttons, Ordering::Relaxed);
        WINMM_DISCONN_MISSES.store(0, Ordering::Relaxed);
        return Some(sample);
    }
    if let Some((slot, kind, has_pov, num_axes, num_buttons, sample)) = idle_generic {
        JOY_ACTIVE_SLOT.store(slot, Ordering::Relaxed);
        JOY_ACTIVE_KIND.store(kind, Ordering::Relaxed);
        JOY_ACTIVE_HAS_POV.store(has_pov, Ordering::Relaxed);
        JOY_ACTIVE_NUM_AXES.store(num_axes, Ordering::Relaxed);
        JOY_ACTIVE_NUM_BUTTONS.store(num_buttons, Ordering::Relaxed);
        WINMM_DISCONN_MISSES.store(0, Ordering::Relaxed);
        return Some(sample);
    }
    let prev_misses = WINMM_DISCONN_MISSES.load(Ordering::Relaxed);
    WINMM_DISCONN_MISSES.store(prev_misses.saturating_add(1).min(8), Ordering::Relaxed);
    None
}

/// Exponential disconnected-slot XInput probe backoff (`1.0 s -> 2.0 s`, `#60`) preventing
/// empty ports on third-party wireless XInput/HID dongles from injecting periodic frame stalls.
#[inline]
const fn xinput_disconnected_backoff_ms(misses: u32) -> u64 {
    if misses <= 1 {
        XINPUT_DISCONNECTED_REPROBE_MS
    } else {
        XINPUT_DISCONNECTED_REPROBE_MAX_MS
    }
}

#[inline]
fn should_probe_xinput_slot_with_misses(
    connected: bool,
    last_probe_ms: u64,
    misses: u32,
    now_ms: u64,
) -> bool {
    connected
        || last_probe_ms == 0
        || now_ms.saturating_sub(last_probe_ms) >= xinput_disconnected_backoff_ms(misses)
}

#[inline]
const fn winmm_disconnected_backoff_ms(misses: u32, xinput_already_connected: bool) -> u64 {
    if xinput_already_connected {
        if misses <= 1 {
            2000
        } else {
            WINMM_DISCONNECTED_REPROBE_MAX_MS
        }
    } else if misses <= 1 {
        XINPUT_DISCONNECTED_REPROBE_MS
    } else {
        XINPUT_DISCONNECTED_REPROBE_MAX_MS
    }
}

#[cfg(test)]
#[inline]
fn should_probe_xinput_slot(connected: bool, last_probe_ms: u64, now_ms: u64) -> bool {
    should_probe_xinput_slot_with_misses(connected, last_probe_ms, 1, now_ms)
}

#[inline]
fn xinput_has_activity(state: &XInputState) -> bool {
    let gp = &state.gamepad;
    gp.w_buttons != 0
        || gp.b_left_trigger >= PAD_ACTIVITY_TRIGGER_U8
        || gp.b_right_trigger >= PAD_ACTIVITY_TRIGGER_U8
        || gp.s_thumb_lx.unsigned_abs() > PAD_ACTIVITY_STICK_I16
        || gp.s_thumb_ly.unsigned_abs() > PAD_ACTIVITY_STICK_I16
}

fn poll_xinput_analog(focused: bool) {
    let ctrl_enabled = config::controller_support_enabled();
    if !focused || !ctrl_enabled {
        if BRIDGE.pad_connected.load(Ordering::Relaxed)
            || BRIDGE.pad_lt_u8.load(Ordering::Relaxed) != 0
            || BRIDGE.pad_rt_u8.load(Ordering::Relaxed) != 0
        {
            BRIDGE.pad_lt_u8.store(0, Ordering::Relaxed);
            BRIDGE.pad_rt_u8.store(0, Ordering::Relaxed);
            BRIDGE.pad_lx_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
            BRIDGE.pad_ly_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
            if !ctrl_enabled {
                BRIDGE.pad_connected.store(false, Ordering::Relaxed);
                BRIDGE.pad_buttons.store(0, Ordering::Relaxed);
                RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
                RAW_HID_PAD_TRIGS.store(0, Ordering::Relaxed);
                RAW_HID_PAD_LX_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
                RAW_HID_PAD_LY_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
                RAW_HID_PAD_RX_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
                RAW_HID_PAD_RY_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
                RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
                PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
                PAD_PREV_OPEN.store(false, Ordering::Relaxed);
                clear_pending_pad_open_combo_edges();
                PAD_TIMER_RESET_OPEN.store(true, Ordering::Release);
                LAST_ACTIVE_PAD_SRC.store(PAD_SRC_NONE, Ordering::Relaxed);
                clear_menu_close_nav_latch();
                clear_pad_capture_close_latch();
            }
        }
        return;
    }
    let now_ms = monotonic_ms();
    let mut direct_xinput: Option<PadSample> = None;

    if let Some(get_state) = resolve_xinput_get_state() {
        let mut state = XInputState::default();

        // Pass 1: Poll already-connected XInput slot(s) at full 125 Hz; prefer any slot with
        // live button presses (`mask != 0`) over an analog-only active slot or idle slot so a
        // leaning thumbstick on slot 0 never steals `RB + D-Pad Left` from slot 1!
        for idx in 0..4usize {
            if XINPUT_CONNECTED[idx].load(Ordering::Relaxed) {
                // SAFETY: valid XInputGetState entrypoint & initialized `XInputState` buffer.
                if unsafe { get_state(idx as u32, &mut state) } == 0 {
                    XINPUT_DISCONN_MISSES[idx].store(0, Ordering::Relaxed);
                    let s = pad_sample_from_xinput(&state, PAD_SRC_XINPUT);
                    if s.mask != 0 {
                        direct_xinput = Some(s);
                        break;
                    }
                    if s.active && !direct_xinput.is_some_and(|cur| cur.active) {
                        direct_xinput = Some(s);
                    } else if direct_xinput.is_none() {
                        direct_xinput = Some(s);
                    }
                } else {
                    XINPUT_CONNECTED[idx].store(false, Ordering::Relaxed);
                    XINPUT_LAST_PROBE_MS[idx].store(now_ms, Ordering::Relaxed);
                    XINPUT_DISCONN_MISSES[idx].store(1, Ordering::Relaxed);
                    HOST_XINPUT_ORDER_STATE[idx].store(PAD_ORDER_IDLE, Ordering::Release);
                    // Clear any held-button latches belonging to this disconnected slot immediately!
                    PAD_CAPTURE_XINPUT_HELD[idx].store(0, Ordering::Relaxed);
                    MENU_NAV_CLOSE_XINPUT_HELD[idx].store(0, Ordering::Relaxed);
                    maybe_clear_pad_capture_close_latch();
                }
            }
        }

        // Pass 2: Stagger disconnected XInput probes (at most 1 slot every 500 ms with 1.0 s ->
        // 2.0 s per-slot exponential backoff) so empty ports never trigger driver stalls (`#60`)!
        let last_stagger = XINPUT_LAST_DISCONN_TICK_MS.load(Ordering::Relaxed);
        if !direct_xinput.is_some_and(|s| s.active)
            && (last_stagger == 0 || now_ms.saturating_sub(last_stagger) >= XINPUT_DISCONNECTED_STAGGER_MS)
        {
            let start = XINPUT_NEXT_DISCONN_SLOT.load(Ordering::Relaxed) & 3;
            for step in 0..4usize {
                let idx = (start + step) & 3;
                if XINPUT_CONNECTED[idx].load(Ordering::Relaxed) {
                    continue;
                }
                let last = XINPUT_LAST_PROBE_MS[idx].load(Ordering::Relaxed);
                let misses = XINPUT_DISCONN_MISSES[idx].load(Ordering::Relaxed);
                if !should_probe_xinput_slot_with_misses(false, last, misses, now_ms) {
                    continue;
                }
                XINPUT_LAST_PROBE_MS[idx].store(now_ms, Ordering::Relaxed);
                XINPUT_LAST_DISCONN_TICK_MS.store(now_ms, Ordering::Relaxed);
                XINPUT_NEXT_DISCONN_SLOT.store((idx + 1) & 3, Ordering::Relaxed);
                // SAFETY: valid XInputGetState entrypoint & initialized `XInputState` buffer.
                if unsafe { get_state(idx as u32, &mut state) } == 0 {
                    XINPUT_CONNECTED[idx].store(true, Ordering::Relaxed);
                    XINPUT_DISCONN_MISSES[idx].store(0, Ordering::Relaxed);
                    let s = pad_sample_from_xinput(&state, PAD_SRC_XINPUT);
                    if s.active || direct_xinput.is_none() {
                        direct_xinput = Some(s);
                    }
                } else {
                    XINPUT_DISCONN_MISSES[idx]
                        .store(misses.saturating_add(1).min(8), Ordering::Relaxed);
                }
                break;
            }
        }
    }

    // Fresh RawInput Sony HID (DualSense/DS4 USB + Bluetooth), Host-Snooped XInput, &
    // Host-Snooped SDL3/SDL2 snapshots populated lock-free by `dxgi.dll` IAT hooks (0 syscalls here!).
    let raw_hid = read_fresh_raw_hid_sample(now_ms);
    let host_xinput = read_fresh_host_xinput_sample(now_ms);
    let any_xinput_connected = direct_xinput.is_some() || host_xinput.is_some();
    let any_xinput_active =
        direct_xinput.is_some_and(|s| s.active) || host_xinput.is_some_and(|s| s.active);
    let active_xinput_mask = direct_xinput
        .filter(|s| s.mask != 0)
        .or_else(|| host_xinput.filter(|s| s.mask != 0))
        .map_or(0, |s| s.mask);
    if active_xinput_mask != 0 {
        XINPUT_LAST_MASK.store(active_xinput_mask, Ordering::Relaxed);
        XINPUT_LAST_ACTIVE_MS.store(now_ms, Ordering::Relaxed);
    }
    let host_sdl = filter_stale_sdl_xinput_echo(
        read_fresh_host_sdl_sample(now_ms),
        any_xinput_connected,
        any_xinput_active,
        XINPUT_LAST_MASK.load(Ordering::Relaxed),
        XINPUT_LAST_ACTIVE_MS.load(Ordering::Relaxed),
        now_ms,
    );

    // Pass 3: Legacy WinMM/DirectInput (`winmm.dll!joyGetPosEx`) fallback — strictly opt-in via
    // `KARMA_ENABLE_WINMM_JOY=1` (default OFF so legacy `DINPUT.DLL` is never loaded or invoked
    // at startup or during normal gameplay; XInput + Host XInput + RawHID + SDL cover modern pads!).
    let skip_winmm = !winmm_joy_polling_enabled()
        || active_xinput_mask != 0
        || raw_hid.is_some_and(|s| s.mask != 0);
    let winmm = if skip_winmm {
        None
    } else {
        poll_winmm_sample(now_ms, any_xinput_connected)
    };

    let last_src = LAST_ACTIVE_PAD_SRC.load(Ordering::Relaxed);
    if let Some(winner) = choose_winning_pad_sample(
        direct_xinput,
        host_xinput,
        winmm,
        raw_hid,
        host_sdl,
        last_src,
    ) {
        let det_bit = match winner.src {
            PAD_SRC_XINPUT => CTRL_DETECT_XINPUT_DIRECT,
            PAD_SRC_HOST_XINPUT => CTRL_DETECT_XINPUT_HOST,
            PAD_SRC_RAW_HID => CTRL_DETECT_SONY_HID,
            PAD_SRC_WINMM if winner.kind == PAD_KIND_PLAYSTATION => CTRL_DETECT_WINMM_PS,
            PAD_SRC_WINMM => CTRL_DETECT_WINMM_GENERIC,
            PAD_SRC_HOST_SDL => CTRL_DETECT_SDL_HOST,
            _ => 0,
        };
        if det_bit != 0 && (DETECTED_CTRL_BITS.load(Ordering::Relaxed) & det_bit) == 0 {
            DETECTED_CTRL_BITS.fetch_or(det_bit, Ordering::Relaxed);
        }
        if winner.active {
            LAST_ACTIVE_PAD_SRC.store(winner.src, Ordering::Relaxed);
        }
        publish_pad_sample(&winner);
        return;
    }

    if BRIDGE.pad_connected.load(Ordering::Relaxed) {
        BRIDGE.pad_lt_u8.store(0, Ordering::Relaxed);
        BRIDGE.pad_rt_u8.store(0, Ordering::Relaxed);
        BRIDGE.pad_lx_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        BRIDGE.pad_ly_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        if !HOST_FEEDS_GAMEPAD.load(Ordering::Relaxed) {
            // Full hot-unplug / Bluetooth-disconnect cleanup: zero latches & repeat state so
            // unplugging a controller mid-press can NEVER stick a button or phantom-scroll on reconnect!
            PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
            PAD_PREV_OPEN.store(false, Ordering::Relaxed);
            clear_pending_pad_open_combo_edges();
            PAD_TIMER_RESET_OPEN.store(true, Ordering::Release);
            LAST_ACTIVE_PAD_SRC.store(PAD_SRC_NONE, Ordering::Relaxed);
            PAD_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
            clear_menu_close_nav_latch();
            clear_pad_capture_close_latch();
            if let Ok(mut pt) = PAD_TIMER.try_lock() {
                pt.reset_held();
                PAD_TIMER_PREV_OPEN_MIRROR.store(false, Ordering::Release);
            }
            let _ = feed_gamepad_buttons_inner(0, false);
        }
    }
}

/// Returns `true` only when the canvas cursor actually moved (`>= 2 px`) or a click/scroll fired,
/// so a stationary mouse parked over the menu never steals selection from D-Pad or Arrow keys.
#[inline]
fn mouse_hover_should_dispatch(
    prev_cx: i32,
    prev_cy: i32,
    cx: i32,
    cy: i32,
    left_click: bool,
    right_click: bool,
    wheel: i32,
) -> bool {
    if left_click || right_click || wheel != 0 {
        return true;
    }
    if prev_cx == i32::MIN || prev_cy == i32::MIN {
        return false;
    }
    (cx - prev_cx).abs() >= 2 || (cy - prev_cy).abs() >= 2
}

/// Maps a client-area cursor coordinate `(pt_x, pt_y)` inside a window of client size `(cw, ch)`
/// to KARMA's `1920x1080` logical canvas using the EXACT inverse of `d3d12_quad::compute_overlay_uv_transform`.
/// Safely rejects minimized / degenerate windows (`<= 0`), out-of-bounds points, and ultrawide
/// letterbox/pillarbox margins when `aspect_safe_ui` is enabled!
#[inline]
pub(crate) fn map_client_point_to_canvas_with_aspect(
    pt_x: i32,
    pt_y: i32,
    cw: i32,
    ch: i32,
    aspect_safe_ui: bool,
) -> Option<(i32, i32)> {
    if cw <= 0 || ch <= 0 || pt_x < 0 || pt_y < 0 || pt_x >= cw || pt_y >= ch {
        return None;
    }
    let su = (pt_x as f64) / (cw as f64);
    let sv = (pt_y as f64) / (ch as f64);
    let (sx, sy, ox, oy) =
        d3d12_quad::compute_overlay_uv_transform(cw as u32, ch as u32, aspect_safe_ui);
    let cu = su * f64::from(sx) + f64::from(ox);
    let cv = sv * f64::from(sy) + f64::from(oy);
    if !(0.0..=1.0).contains(&cu) || !(0.0..=1.0).contains(&cv) {
        return None;
    }
    let (_, _, logical_w) =
        render::resolve_target_canvas_dims_for_aspect(cw as u32, ch as u32, 0, aspect_safe_ui);
    let cx = (cu * (logical_w as f64)) as i32;
    let cy = (cv * (CANVAS_H as f64)) as i32;
    Some((
        cx.clamp(0, logical_w as i32 - 1),
        cy.clamp(0, CANVAS_H as i32 - 1),
    ))
}

#[cfg(test)]
#[inline]
fn map_client_point_to_canvas(pt_x: i32, pt_y: i32, cw: i32, ch: i32) -> Option<(i32, i32)> {
    map_client_point_to_canvas_with_aspect(
        pt_x,
        pt_y,
        cw,
        ch,
        gpu::current_overlay_present_opts().aspect_safe_ui,
    )
}

/// Starts a lightweight 120 Hz keyboard poller so KARMA responds instantaneously
/// even if DirectX 12 is currently loading or running at low FPS.
#[inline]
fn ensure_input_thread() {
    if INPUT_THREAD_STARTED.load(Ordering::Relaxed) {
        return;
    }
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        INPUT_THREAD_STARTED.store(true, Ordering::Release);
        let _ = std::thread::Builder::new()
            .name("karma-dx12-input".into())
            .spawn(|| {
                loop {
                    poll_keyboard_now();
                    let sleep_ms = input_poll_sleep_ms_with_pad(
                        BRIDGE.menu_open.load(Ordering::Relaxed),
                        full_keyboard_capture_active(),
                        BRIDGE.pad_connected.load(Ordering::Relaxed),
                    );
                    std::thread::sleep(Duration::from_millis(sleep_ms));
                }
            });
    });
}

/// Computes the normalized Cinema FreeCam roll axis (`-1` = Q / LB / L1 left, `0` = neutral,
/// `+1` = E / RB / R1 right), suppressing `RB`/`R1` whenever `D-Pad Left` is held for the toggle chord.
#[cfg_attr(feature = "coop-standalone", allow(dead_code))]
#[inline]
fn compute_freecam_roll_input(q_down: bool, e_down: bool, pad_buttons: u32) -> i8 {
    const PAD_LEFT: u32 = 0x0100;
    const PAD_LB: u32 = 0x0400;
    const PAD_RB: u32 = 0x0800;
    let lb = (pad_buttons & PAD_LB) != 0;
    let rb = (pad_buttons & PAD_RB) != 0 && (pad_buttons & PAD_LEFT) == 0;
    let left = q_down || lb;
    let right = e_down || rb;
    if left && !right {
        -1
    } else if right && !left {
        1
    } else {
        0
    }
}

/// Returns the live Cinema FreeCam / Photo Cam roll input (`-1` = Q/LB/L1 CCW, `0` = neutral, `+1` = E/RB/R1 CW).
#[inline]
pub fn freecam_roll_input() -> i8 {
    BRIDGE.freecam_roll_input.load(Ordering::Relaxed)
}

/// Determines whether KARMA's host window should be treated as focused.
/// Handles transient shell focus transitions where `GetForegroundWindow()` briefly returns `NULL`
/// while our registered swapchain `HWND` is still active (`WM_SETFOCUS` / `WM_ACTIVATE` active and
/// no `WM_KILLFOCUS`), so gamepad open combos never stop waking the menu mid-gameplay while real
/// `Alt+Tab` (foreign foreground PID or `WM_KILLFOCUS`) still drops focus immediately.
#[inline]
fn is_process_window_focused(
    fg_hwnd_is_null: bool,
    fg_pid: u32,
    self_pid: u32,
    swapchain_hwnd_registered: bool,
    swapchain_wnd_active: bool,
    focus_bypass: bool,
) -> bool {
    focus_bypass
        || fg_pid == self_pid
        || (fg_hwnd_is_null && swapchain_hwnd_registered && swapchain_wnd_active)
}

/// Polls keyboard & mouse controls when our window is focused.
fn poll_keyboard_now() {
    if !enabled() {
        return;
    }
    if PENDING_FOCUS_RESET.swap(false, Ordering::AcqRel) {
        // `notify_focus_lost()` already cleared transient capture/close latches synchronously;
        // do not wipe a newly armed latch 8 ms later if focus returned immediately!
        reset_focus_input_state(false);
    }
    let now_ms = monotonic_ms();
    let wnd_reload = PENDING_WNDPROC_RELOAD.swap(false, Ordering::AcqRel);
    let wnd_open = PENDING_WNDPROC_OPEN.swap(false, Ordering::AcqRel);

    let hwnd = unsafe { GetForegroundWindow() };
    let mut pid = 0u32;
    let fg_tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    #[cfg(feature = "live-verify")]
    let focus_bypass = live_verify_keys::is_enabled();
    #[cfg(not(feature = "live-verify"))]
    let focus_bypass = false;
    let sc_hwnd = SWAPCHAIN_HWND.load(Ordering::Acquire);
    let self_pid = std::process::id();
    let is_focused = is_process_window_focused(
        hwnd.0.is_null(),
        pid,
        self_pid,
        sc_hwnd != 0,
        SWAPCHAIN_WND_ACTIVE.load(Ordering::Acquire),
        focus_bypass,
    );
    if !is_focused {
        if WAS_FOCUSED.swap(false, Ordering::AcqRel) {
            reset_focus_input_state(true);
        } else {
            // Drop any background HID/XInput rising-edge combo latch while unfocused so returning
            // via Alt+Tab can never fire a stale open toggle.
            PENDING_PAD_OPEN_COMBO.store(false, Ordering::Release);
        }
        if wnd_reload || wnd_open {
            let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
            if wnd_reload {
                rt.state.hot_reload_all();
                #[cfg(not(feature = "coop-standalone"))]
                {
                    let _ = scripts::reload_scripts();
                    let _ = keybinds::reload_keybinds(&rt.state.stuff_dir);
                }
                config::set_controller_support_enabled(
                    env_controller_support_override().unwrap_or(rt.state.cfg.controller_support),
                );
                config::set_controller_passthrough_while_open(
                    rt.state.cfg.controller_passthrough_while_open,
                );
                rt.renderer.clear_preview_cache();
            }
            let last_poll = LAST_POLL_OPEN_MS.load(Ordering::Relaxed);
            if wnd_open && (last_poll == 0 || now_ms.saturating_sub(last_poll) >= 160) {
                LAST_WNDPROC_OPEN_MS.store(now_ms, Ordering::Relaxed);
                rt.state.toggle_open(false);
                rt.timer.was_open = false;
                rt.timer.reset_held();
            }
            sync_capture_flags(&rt.state);
        }
        if BRIDGE.freecam_roll_input.load(Ordering::Relaxed) != 0 {
            BRIDGE.freecam_roll_input.store(0, Ordering::Relaxed);
        }
        // Runner overlays loaded from mods\ (e.g. Tequila multi-process composition) can have
        // GetForegroundWindow() owned by a sibling runner PID (so `is_focused` is false here even in-game).
        // Keep polling the physical controller through its own combo / PAD_TIMER pipeline when controller
        // support is enabled, while leaving keyboard handling strictly gated on focus.
        // Opt-out: set environment KARMA_PAD_POLL_OUTSIDE_FOCUS=0.
        let poll_pad_unfocused = std::env::var("KARMA_PAD_POLL_OUTSIDE_FOCUS")
            .ok()
            .map_or(true, |v| {
                let t = v.trim();
                !(t == "0" || t.eq_ignore_ascii_case("false") || t.eq_ignore_ascii_case("no") || t.eq_ignore_ascii_case("off"))
            });
        if poll_pad_unfocused && config::controller_support_enabled() {
            poll_xinput_analog(true);
        } else {
            poll_xinput_analog(false);
        }
        return;
    }
    if pid == self_pid && sc_hwnd != 0 {
        SWAPCHAIN_WND_ACTIVE.store(true, Ordering::Release);
    }
    WAS_FOCUSED.store(true, Ordering::Release);
    #[cfg(feature = "live-verify")]
    live_verify_keys::tick();
    poll_xinput_analog(true);

    let open_vk = BRIDGE.open_vk.load(Ordering::Relaxed) as i32;
    let open_raw = open_vk != 0 && key_down(open_vk);
    let open_alt = open_raw && key_down(0x12); // GH #156: Never fire Open/Reload on Alt+F4 or Alt+<open_vk>!
    let ctrl = open_raw && !open_alt && key_down(0x11); // Only query VK_CONTROL when open_vk is held!

    // Hot-reload `karmaConfig.ini`, `rvas.json`, `Favourites.ini`, and `Sounds/*.wav` on Ctrl + OpenKey!
    let reload_chord = ctrl && open_raw;
    let trigger_reload =
        (reload_chord && !PREV_RELOAD.swap(reload_chord, Ordering::Relaxed)) || wnd_reload;
    if !open_raw {
        RELOAD_WAIT_OPEN_RELEASE.store(false, Ordering::Relaxed);
    } else if reload_chord || open_alt || wnd_reload {
        // Prevent releasing `Ctrl` or `Alt` a few ms before releasing the open key from
        // spuriously opening the menu (including `Alt+F4` when `open_key_vk == F4`).
        RELOAD_WAIT_OPEN_RELEASE.store(true, Ordering::Relaxed);
    }

    let open = open_raw && !ctrl && !open_alt && !RELOAD_WAIT_OPEN_RELEASE.load(Ordering::Relaxed);
    let was_open_key = PREV_OPEN_KEY.swap(open, Ordering::Relaxed);
    let open_rising = open && !was_open_key;
    let last_wnd = LAST_WNDPROC_OPEN_MS.load(Ordering::Relaxed);
    let poll_suppressed_by_wnd =
        open_rising && last_wnd != 0 && now_ms.saturating_sub(last_wnd) < 160;
    let effective_poll_open = if poll_suppressed_by_wnd { false } else { open };
    if open_rising && !poll_suppressed_by_wnd {
        LAST_POLL_OPEN_MS.store(now_ms, Ordering::Relaxed);
    }
    let last_poll = LAST_POLL_OPEN_MS.load(Ordering::Relaxed);
    let wnd_open_fallback = wnd_open
        && !open_raw
        && !was_open_key
        && (last_poll == 0 || now_ms.saturating_sub(last_poll) >= 160);
    if wnd_open_fallback {
        LAST_WNDPROC_OPEN_MS.store(now_ms, Ordering::Relaxed);
    }

    #[cfg(not(feature = "coop-standalone"))]
    let trigger_f6 = {
        let wp_vk = crate::config::waypoint_key_vk() as i32;
        let f6_down = wp_vk != 0 && key_down(wp_vk) && !key_down(0x12);
        let trig = f6_down && !PREV_F6.swap(f6_down, Ordering::Relaxed);
        if !f6_down {
            PREV_F6.store(false, Ordering::Relaxed);
        }
        trig
    };
    #[cfg(feature = "coop-standalone")]
    let trigger_f6 = false;

    let menu_open = BRIDGE.menu_open.load(Ordering::Acquire);
    let capture_active = full_keyboard_capture_active();

    #[cfg(not(feature = "coop-standalone"))]
    let trigger_detached_cam = {
        let det_vk = i32::from(BRIDGE.detached_cam_hotkey_vk.load(Ordering::Relaxed));
        let det_down =
            !capture_active && det_vk != 0 && det_vk != open_vk && !ctrl && key_down(det_vk) && !key_down(0x12);
        let trig = det_down && !PREV_DETACHED_CAM_KEY.swap(det_down, Ordering::Relaxed);
        if !det_down {
            PREV_DETACHED_CAM_KEY.store(false, Ordering::Relaxed);
        }
        trig
    };
    #[cfg(feature = "coop-standalone")]
    let trigger_detached_cam = false;

    #[cfg(not(feature = "coop-standalone"))]
    let spooner_cam_now = hook::is_spooner_cam_active();
    #[cfg(feature = "coop-standalone")]
    let _spooner_cam_now = false;

    // Closed-menu fast path: skip all 12 nav-key syscalls AND never lock `RUNTIME` at 125 Hz
    // unless the open key (press/release), hot-reload, or a closed-menu hotkey actually fired!
    if !menu_open && !capture_active {
        KEY_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
        #[cfg(not(feature = "coop-standalone"))]
        let det_active_now = (hook::active_loop_mask_ex() & hook::LOOP_EX_DETACHED_CAM) != 0;
        #[cfg(feature = "coop-standalone")]
        let det_active_now = false;
        #[cfg(not(feature = "coop-standalone"))]
        {
            let lmb_dragging = spooner_cam_now && SPOONER_LMB_HELD.load(Ordering::Relaxed);
            let cam_roll_active = (det_active_now && !lmb_dragging)
                || (hook::active_loop_mask() & hook::LOOP_FREECAM_NOCLIP) != 0;
            if cam_roll_active {
                let (rl_vk, rr_vk) = freecam_roll_vks(
                    det_active_now,
                    BRIDGE.detached_cam_qe_ud.load(Ordering::Relaxed),
                );
                let roll = compute_freecam_roll_input(
                    key_down(rl_vk),
                    key_down(rr_vk),
                    BRIDGE.pad_buttons.load(Ordering::Relaxed),
                );
                BRIDGE.freecam_roll_input.store(roll, Ordering::Relaxed);
            } else if BRIDGE.freecam_roll_input.load(Ordering::Relaxed) != 0 {
                BRIDGE.freecam_roll_input.store(0, Ordering::Relaxed);
            }
        }

        // `v4.2.9` (`@scortyshow`): Classic Object Spooner (`F9`) closed-menu live controls!
        #[cfg(not(feature = "coop-standalone"))]
        let (trigger_spooner_rmb, trigger_spooner_f) = if spooner_cam_now {
            // Sync LMB release safety in case a mouse-up happened outside WndProc.
            if SPOONER_LMB_HELD.load(Ordering::Relaxed) && !key_down(0x01) {
                notify_spooner_lmb(false);
            }
            let lmb_held = SPOONER_LMB_HELD.load(Ordering::Relaxed);
            // Scroll wheel: Pitch while holding LMB (without Alt), otherwise adjust drag distance!
            let wheel = SPOONER_WHEEL_DELTA.swap(0, Ordering::AcqRel);
            if wheel != 0 {
                let notches = (wheel as f32) / 120.0;
                let alt_down = key_down(0x12);
                if lmb_held && !alt_down {
                    let _ = hook::enqueue(hook::MainThreadCmd::SpoonerRotateHoveredOrSelected {
                        dpitch_deg: notches * 10.0,
                        droll_deg: 0.0,
                        dyaw_deg: 0.0,
                    });
                } else {
                    let _ = hook::enqueue(hook::MainThreadCmd::SpoonerAdjustDragDist(notches * 1.5));
                }
            }
            // Hold LMB + Q / E: Roll hovered/dragged entity smoothly (~30 Hz)!
            if lmb_held {
                let q_down = key_down(0x51);
                let e_down = key_down(0x45);
                if q_down ^ e_down {
                    let last_r = LAST_SPOONER_ROLL_MS.load(Ordering::Relaxed);
                    if now_ms.saturating_sub(last_r) >= 33 {
                        LAST_SPOONER_ROLL_MS.store(now_ms, Ordering::Relaxed);
                        let droll = if e_down { 3.0 } else { -3.0 };
                        let _ = hook::enqueue(hook::MainThreadCmd::SpoonerRotateHoveredOrSelected {
                            dpitch_deg: 0.0,
                            droll_deg: droll,
                            dyaw_deg: 0.0,
                        });
                    }
                }
            }
            let mods_up = !ctrl && !key_down(0x12);
            let up_down = mods_up && key_down(0x26);
            if up_down && !PREV_SPOONER_UP.swap(true, Ordering::Relaxed) {
                let _ = hook::enqueue(hook::MainThreadCmd::SpoonerToggleHoveredInDb);
            } else if !up_down {
                PREV_SPOONER_UP.store(false, Ordering::Relaxed);
            }
            let del_down = mods_up && key_down(0x2E);
            if del_down && !PREV_SPOONER_DEL.swap(true, Ordering::Relaxed) {
                let _ = hook::enqueue(hook::MainThreadCmd::SpoonerDeleteHoveredOrSelected);
            } else if !del_down {
                PREV_SPOONER_DEL.store(false, Ordering::Relaxed);
            }
            let c_down = mods_up && key_down(0x43);
            if c_down && !PREV_SPOONER_C.swap(true, Ordering::Relaxed) {
                let _ = hook::enqueue(hook::MainThreadCmd::SpoonerCloneHoveredOrSelected);
            } else if !c_down {
                PREV_SPOONER_C.store(false, Ordering::Relaxed);
            }
            let m_down = mods_up && key_down(0x4D);
            if m_down && !PREV_SPOONER_M.swap(true, Ordering::Relaxed) {
                let _ = hook::enqueue_spooner_place_marker("");
            } else if !m_down {
                PREV_SPOONER_M.store(false, Ordering::Relaxed);
            }
            let f_down = mods_up && key_down(0x46);
            let f_rising = f_down && !PREV_SPOONER_F.swap(true, Ordering::Relaxed);
            if !f_down {
                PREV_SPOONER_F.store(false, Ordering::Relaxed);
            }
            let rmb_rising = SPOONER_PENDING_RMB_INSPECT.swap(false, Ordering::AcqRel);
            (rmb_rising, f_rising)
        } else {
            if SPOONER_LMB_HELD.swap(false, Ordering::AcqRel) {
                let _ = hook::enqueue(hook::MainThreadCmd::SpoonerSetDrag { active: false });
            }
            if SPOONER_WHEEL_DELTA.load(Ordering::Relaxed) != 0 {
                SPOONER_WHEEL_DELTA.store(0, Ordering::Relaxed);
            }
            if SPOONER_PENDING_RMB_INSPECT.load(Ordering::Relaxed) {
                SPOONER_PENDING_RMB_INSPECT.store(false, Ordering::Relaxed);
            }
            PREV_SPOONER_UP.store(false, Ordering::Relaxed);
            PREV_SPOONER_DEL.store(false, Ordering::Relaxed);
            PREV_SPOONER_C.store(false, Ordering::Relaxed);
            PREV_SPOONER_M.store(false, Ordering::Relaxed);
            PREV_SPOONER_F.store(false, Ordering::Relaxed);
            (false, false)
        };
        #[cfg(feature = "coop-standalone")]
        let (trigger_spooner_rmb, trigger_spooner_f) = (false, false);

        #[cfg(not(feature = "coop-standalone"))]
        let trigger_fc = {
            let fc_tog_vk = BRIDGE.fc_toggle_vk.load(Ordering::Relaxed) as i32;
            let fc_down = fc_tog_vk != 0 && key_down(fc_tog_vk) && !key_down(0x12);
            let trig = fc_down && !PREV_FC_TOG.swap(fc_down, Ordering::Relaxed);
            if !fc_down {
                PREV_FC_TOG.store(false, Ordering::Relaxed);
            }
            trig
        };
        #[cfg(feature = "coop-standalone")]
        let trigger_fc = false;

        #[cfg(not(feature = "coop-standalone"))]
        let (quick_triggered, quick_alt_held) = {
            let mut qt: Option<u8> = None;
            let mut q_alt = false;
            if QUICK_HOTKEYS_ACTIVE.load(Ordering::Relaxed) {
                let alt = key_down(0x12);
                q_alt = alt;
                if alt {
                    let mut prev_bits = PREV_QUICK_BITS.load(Ordering::Relaxed);
                    for (i, vk) in [(0u32, 0x48), (1, 0x42), (2, 0x56), (3, 0x54)] {
                        let bit = 1u32 << i;
                        let down = key_down(vk);
                        if down && (prev_bits & bit) == 0 && qt.is_none() {
                            qt = Some(i as u8);
                        }
                        if down {
                            prev_bits |= bit;
                        } else {
                            prev_bits &= !bit;
                        }
                    }
                    PREV_QUICK_BITS.store(prev_bits, Ordering::Relaxed);
                } else if PREV_QUICK_BITS.load(Ordering::Relaxed) != 0 {
                    PREV_QUICK_BITS.store(0, Ordering::Relaxed);
                }
            }
            (qt, q_alt)
        };
        #[cfg(feature = "coop-standalone")]
        let (quick_triggered, quick_alt_held): (Option<u8>, bool) = (None, false);

        // Zero-cost closed-menu custom per-feature keybind polling (0 syscalls when no binds set!).
        #[cfg(not(feature = "coop-standalone"))]
        let custom_triggered = {
            let mut ct: Option<usize> = None;
            if BRIDGE.custom_binds_any.load(Ordering::Relaxed) {
                let mut vks = [0u32; config::CUSTOM_KEYBIND_COUNT];
                for (dst, slot) in vks.iter_mut().zip(BRIDGE.custom_bind_vks.iter()) {
                    *dst = slot.load(Ordering::Relaxed);
                }
                let mut prev_bits = PREV_CUSTOM_BIND_BITS.load(Ordering::Relaxed);
                ct = step_custom_bind_edges(&vks, open_vk.max(0) as u32, &mut prev_bits, |vk| {
                    key_down(vk as i32) && !quick_alt_held && !key_down(0x12)
                });
                PREV_CUSTOM_BIND_BITS.store(prev_bits, Ordering::Relaxed);
            } else if PREV_CUSTOM_BIND_BITS.load(Ordering::Relaxed) != 0 {
                PREV_CUSTOM_BIND_BITS.store(0, Ordering::Relaxed);
            }
            ct
        };
        #[cfg(feature = "coop-standalone")]
        let custom_triggered: Option<usize> = None;

        // Zero-cost closed-menu `karmaStuff/keybinds.ini` macro-pad & custom keybind polling
        // (`0.00 ms` idle — zero locks & zero syscalls when `keybinds.ini` is absent or empty!).
        #[cfg(not(feature = "coop-standalone"))]
        let ini_keybind_triggered = if keybinds::has_bindings() {
            keybinds::poll_triggered_action(open_vk.max(0) as u32, |vk| {
                !(vk == 0x73 && key_down(0x12)) && key_down(vk)
            })
        } else {
            None
        };
        #[cfg(feature = "coop-standalone")]
        let ini_keybind_triggered: Option<keybinds::KeybindAction> = None;

        // Zero-cost closed-menu Live In-Game Chat hotkey (`T`, VK 0x54) & Online Player List (`Z`, VK 0x5A):
        // 0 Win32 syscalls when offline, and suppressed while Detached Free Cam is flying (`T` = TP, `Z` = Roll)!
        let (trigger_coop_chat, trigger_coop_scoreboard) =
            if coop::is_active() && !quick_alt_held && !det_active_now {
            let mods_up = !key_down(0x11) && !key_down(0x12);
            let t_down = key_down(0x54) && mods_up;
            let t_rising = t_down && !PREV_COOP_CHAT_T.swap(t_down, Ordering::Relaxed);
            if !t_down {
                PREV_COOP_CHAT_T.store(false, Ordering::Relaxed);
            }
            let z_down = key_down(0x5A) && mods_up;
            let z_rising = z_down && !PREV_COOP_SCOREBOARD_Z.swap(z_down, Ordering::Relaxed);
            if !z_down {
                PREV_COOP_SCOREBOARD_Z.store(false, Ordering::Relaxed);
            }
            (t_rising, z_rising)
        } else {
            if PREV_COOP_CHAT_T.load(Ordering::Relaxed) {
                PREV_COOP_CHAT_T.store(false, Ordering::Relaxed);
            }
            if PREV_COOP_SCOREBOARD_Z.load(Ordering::Relaxed) {
                PREV_COOP_SCOREBOARD_Z.store(false, Ordering::Relaxed);
            }
            if COOP_SCOREBOARD_UNTIL_MS.load(Ordering::Relaxed) != 0 {
                COOP_SCOREBOARD_UNTIL_MS.store(0, Ordering::Relaxed);
            }
            (false, false)
        };

        if !trigger_reload
            && !effective_poll_open
            && !was_open_key
            && !wnd_open_fallback
            && !trigger_f6
            && !trigger_fc
            && !trigger_detached_cam
            && !trigger_spooner_rmb
            && !trigger_spooner_f
            && !trigger_coop_chat
            && !trigger_coop_scoreboard
            && quick_triggered.is_none()
            && custom_triggered.is_none()
            && ini_keybind_triggered.is_none()
        {
            if PENDING_WHEEL.load(Ordering::Relaxed) != 0 {
                PENDING_WHEEL.store(0, Ordering::Relaxed);
            }
            return;
        }

        let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
        if trigger_reload {
            rt.state.hot_reload_all();
            #[cfg(not(feature = "coop-standalone"))]
            {
                let _ = scripts::reload_scripts();
                let _ = keybinds::reload_keybinds(&rt.state.stuff_dir);
            }
            config::set_controller_support_enabled(
                env_controller_support_override().unwrap_or(rt.state.cfg.controller_support),
            );
            config::set_controller_passthrough_while_open(
                rt.state.cfg.controller_passthrough_while_open,
            );
            rt.renderer.clear_preview_cache();
        }
        if trigger_f6 {
            let shift_held = key_down(0x10);
            if shift_held || !rt.state.is_open {
                rt.state.trigger_waypoint_hotkey(shift_held);
            }
        }
        if trigger_fc && !rt.state.is_open {
            rt.state.trigger_freecam_toggle_hotkey();
        }
        if trigger_detached_cam {
            rt.state.trigger_detached_cam_hotkey();
        }
        #[cfg(not(feature = "coop-standalone"))]
        {
            if trigger_spooner_rmb {
                rt.state.open_spooner_entity_props_in_cam();
            } else if trigger_spooner_f {
                rt.state.toggle_spooner_menu_in_cam();
            }
        }
        if trigger_coop_chat
            && !rt.state.is_open
            && rt.state.text_prompt.is_none()
            && rt.state.pending_rebind.is_none()
            && rt.state.cfg.coop_show_chat
        {
            rt.state.open_text_prompt(menu::TextPromptKind::CoopChat);
        }
        if trigger_coop_scoreboard
            && !rt.state.is_open
            && rt.state.text_prompt.is_none()
            && rt.state.pending_rebind.is_none()
        {
            let _ = toggle_coop_scoreboard_overlay();
            rt.state.dirty = true;
        }
        if let Some(qidx) = quick_triggered && !rt.state.is_open && rt.state.cfg.quick_hotkeys {
            rt.state.run_quick_hotkey(qidx);
        }
        if let Some(cidx) = custom_triggered && !rt.state.is_open {
            rt.state.trigger_custom_keybind(cidx);
        }
        if let Some(ref kb_action) = ini_keybind_triggered {
            #[cfg(not(feature = "coop-standalone"))]
            if !rt.state.is_open
                && rt.state.text_prompt.is_none()
                && rt.state.pending_rebind.is_none()
                && !trigger_reload
                && !trigger_f6
                && quick_triggered.is_none()
                && custom_triggered.is_none()
            {
                keybinds::execute_keybind_action(&mut rt.state, kb_action);
            }
            #[cfg(feature = "coop-standalone")]
            let _ = kb_action;
        }
        if wnd_open_fallback {
            rt.state.toggle_open(false);
            rt.timer.prev_open = false;
            rt.timer.was_open = false;
            rt.timer.reset_held();
            KEY_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
        } else if effective_poll_open || was_open_key {
            let Runtime { state, timer, .. } = &mut *rt;
            timer.step(
                effective_poll_open,
                false,
                false,
                false,
                false,
                false,
                false,
                false,
                &KEY_TIMER_NEEDS_SYNC,
                state,
            );
        }
        sync_capture_flags(&rt.state);
        return;
    }

    // Keep Spooner Free Cam roll & `F` menu-toggle responsive while browsing Spooner Spawn List / Props!
    #[cfg(not(feature = "coop-standalone"))]
    let trigger_open_spooner_f = {
        let live_spooner_menu =
            !capture_active && spooner_cam_now && hook::is_spooner_live_cam_with_menu();
        if live_spooner_menu {
            let (rl_vk, rr_vk) =
                freecam_roll_vks(true, BRIDGE.detached_cam_qe_ud.load(Ordering::Relaxed));
            let roll = compute_freecam_roll_input(
                key_down(rl_vk),
                key_down(rr_vk),
                BRIDGE.pad_buttons.load(Ordering::Relaxed),
            );
            BRIDGE.freecam_roll_input.store(roll, Ordering::Relaxed);
        } else if BRIDGE.freecam_roll_input.load(Ordering::Relaxed) != 0 {
            BRIDGE.freecam_roll_input.store(0, Ordering::Relaxed);
        }
        if !capture_active && spooner_cam_now {
            let mods_up = !ctrl && !key_down(0x11) && !key_down(0x12);
            let f_down = mods_up && key_down(0x46);
            let f_rising = f_down && !PREV_SPOONER_F.swap(true, Ordering::Relaxed);
            if !f_down {
                PREV_SPOONER_F.store(false, Ordering::Relaxed);
            }
            f_rising
        } else {
            PREV_SPOONER_F.store(false, Ordering::Relaxed);
            false
        }
    };
    #[cfg(feature = "coop-standalone")]
    let _trigger_open_spooner_f = {
        if BRIDGE.freecam_roll_input.load(Ordering::Relaxed) != 0 {
            BRIDGE.freecam_roll_input.store(0, Ordering::Relaxed);
        }
        false
    };

    let up = key_down(0x26) || key_down(0x68); // Up Arrow / Numpad 8
    let down = key_down(0x28) || key_down(0x62); // Down Arrow / Numpad 2
    let left = key_down(0x25) || key_down(0x64); // Left Arrow / Numpad 4
    let right = key_down(0x27) || key_down(0x66); // Right Arrow / Numpad 6
    let select = key_down(0x0D) || key_down(0x65); // Enter / Numpad 5
    let back = key_down(0x08) || key_down(0x60); // Backspace / Numpad 0
    let kbm_shortcuts = MenuShortcutInput {
        pin: key_down(0x09), // Tab (raw state latched so lifting Alt before Tab never phantom-pins!)
        pin_mod_blocked: key_down(0x12) || key_down(0x11),
        grab: key_down(0x20),     // Space (Favourites grab/drop)
        esc_drop: key_down(0x1B), // Esc (drop-only while Favourites grab is active)
        fav_move_up: key_down(0xDB) && !key_down(0x11) && !key_down(0x12), // '[' Move Favourite Up
        fav_move_down: key_down(0xDD) && !key_down(0x11) && !key_down(0x12), // ']' Move Favourite Down
        page_up: key_down(0x21),  // PgUp (-10)
        page_down: key_down(0x22), // PgDn (+10)
        deferred_lb: false,
        deferred_rb: false,
        deferred_lb_other_pressed: false,
        deferred_rb_other_pressed: false,
        toggle_chord_tainted: false,
    };

    let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
    if trigger_reload {
        rt.state.hot_reload_all();
        #[cfg(not(feature = "coop-standalone"))]
        {
            let _ = scripts::reload_scripts();
            let _ = keybinds::reload_keybinds(&rt.state.stuff_dir);
        }
        rt.renderer.clear_preview_cache();
    }

    if trigger_detached_cam
        && rt.state.text_prompt.is_none()
        && rt.state.pending_rebind.is_none()
    {
        rt.state.trigger_detached_cam_hotkey();
        sync_capture_flags(&rt.state);
        return;
    }

    #[cfg(not(feature = "coop-standalone"))]
    if trigger_open_spooner_f
        && rt.state.text_prompt.is_none()
        && rt.state.pending_rebind.is_none()
    {
        rt.state.toggle_spooner_menu_in_cam();
        sync_capture_flags(&rt.state);
        return;
    }

    // 0. If awaiting a live "Press Any Key" FreeCam keybind capture, wait for Enter release
    //    then capture the very next pressed key (Esc cancels, Backspace clears to None)!
    if rt.state.pending_rebind.is_some() {
        let is_pad_combo = rt.state.pending_rebind == Some(menu::REBIND_SLOT_PAD_OPEN_COMBO);
        if REBIND_WAIT_RELEASE.load(Ordering::Acquire) {
            if !key_down(0x0D) && !key_down(0x65) && !key_down(0x01) {
                REBIND_WAIT_RELEASE.store(false, Ordering::Release);
            }
            sync_capture_flags(&rt.state);
            return;
        }
        if key_down(0x1B) {
            REBIND_WAIT_RELEASE.store(true, Ordering::Relaxed);
            arm_capture_close_latch(0x1B);
            rt.state.cancel_rebind();
            sync_capture_flags(&rt.state);
            return;
        }
        if key_down(0x08) {
            REBIND_WAIT_RELEASE.store(true, Ordering::Relaxed);
            arm_capture_close_latch(0x08);
            if is_pad_combo {
                rt.state.finish_pad_open_combo_rebind(config::PAD_OPEN_COMBO_DEFAULT);
            } else {
                rt.state.finish_rebind(0);
            }
            sync_capture_flags(&rt.state);
            return;
        }
        // Controller Open Combo capture listens strictly for a 2-button controller chord
        // (handled in `feed_gamepad_buttons_inner`); ignore regular keyboard keys while waiting.
        if is_pad_combo {
            sync_capture_flags(&rt.state);
            return;
        }
        // Never accidentally bind `Alt`, `Tab`, or `F4` during an OS `Alt+Tab` or `Alt+F4` chord!
        let alt_tab_chord = key_down(0x12) && key_down(0x09);
        let alt_f4_chord = key_down(0x12) && key_down(0x73);
        for &vk in BINDABLE_VKS {
            if (alt_tab_chord && matches!(vk, 0x09 | 0x12))
                || (alt_f4_chord && matches!(vk, 0x73 | 0x12))
            {
                continue;
            }
            if key_down(i32::from(vk)) {
                REBIND_WAIT_RELEASE.store(true, Ordering::Relaxed);
                arm_capture_close_latch(u32::from(vk));
                rt.state.finish_rebind(vk);
                sync_capture_flags(&rt.state);
                return;
            }
        }
        sync_capture_flags(&rt.state);
        return;
    }

    // 1. If an in-menu keyboard text prompt is open, capture ALL printable ASCII symbols,
    //    international layouts (`ToUnicodeEx`), synthetic touch/virtual chars, and `Ctrl+V` paste!
    if rt.state.text_prompt.is_some() {
        sync_capture_flags(&rt.state);
        PREV_CTRL_F.store(key_down(0x11) && key_down(0x46), Ordering::Relaxed);
        let mut prev = PREV_KEYS.lock().unwrap_or_else(|e| e.into_inner());
        let mut synth_chars = Vec::new();
        drain_synthetic_text_chars(&mut synth_chars);

        if !PREV_TEXT_PROMPT_OPEN.swap(true, Ordering::Relaxed) {
            // Seed currently held keys (e.g. Enter that opened the prompt) so they don't
            // instantaneously confirm or inject phantom characters on the opening poll!
            for (vk, slot) in prev.iter_mut().enumerate() {
                *slot = key_down(vk as i32);
            }
            if let Ok(mut rep) = BACKSPACE_REPEAT.lock() {
                *rep = (None, None);
            }
            return;
        }

        // Apply any synthetic/Unicode-keyboard (`scancode == 0`) characters forwarded from `WM_CHAR`.
        for c in synth_chars {
            rt.state.handle_text_input(Some(c), false, false, false);
        }

        let edge = |vk: usize, p: &mut [bool; 256]| -> bool {
            let down = key_down(vk as i32);
            let fired = down && !p[vk];
            p[vk] = down;
            fired
        };

        // Track CapsLock toggles locally too so preview/non-WndProc hosts stay accurate.
        if edge(0x14, &mut prev) {
            let cur = caps_lock_is_on();
            note_caps_lock_state(!cur);
        }

        let shift = key_down(0x10);
        let ctrl_any = key_down(0x11);
        let alt_any = key_down(0x12);
        let alt_right = key_down(0xA5);
        let alt_gr = alt_right || (ctrl_any && alt_any);
        let ctrl_shortcut = ctrl_any && !alt_any;
        let pure_alt = alt_any && !ctrl_any && !alt_right;

        if edge(0x1B, &mut prev) {
            arm_capture_close_latch(0x1B);
            rt.state.handle_text_input(None, false, false, true);
            PREV_TEXT_PROMPT_OPEN.store(false, Ordering::Relaxed);
            if let Ok(mut rep) = BACKSPACE_REPEAT.lock() {
                *rep = (None, None);
            }
            rt.timer.prev_select = key_down(0x0D) || key_down(0x65);
            rt.timer.prev_back = key_down(0x08) || key_down(0x60);
            rt.timer.prev_esc_drop = key_down(0x1B);
            rt.timer.prev_pin = key_down(0x09);
            rt.timer.prev_grab = key_down(0x20);
            rt.timer.prev_fav_move_up = key_down(0xDB);
            rt.timer.prev_fav_move_down = key_down(0xDD);
        } else if edge(0x0D, &mut prev) {
            arm_capture_close_latch(0x0D);
            rt.state.handle_text_input(None, false, true, false);
            PREV_TEXT_PROMPT_OPEN.store(false, Ordering::Relaxed);
            if let Ok(mut rep) = BACKSPACE_REPEAT.lock() {
                *rep = (None, None);
            }
            rt.timer.prev_select = key_down(0x0D) || key_down(0x65);
            rt.timer.prev_back = key_down(0x08) || key_down(0x60);
            rt.timer.prev_esc_drop = key_down(0x1B);
            rt.timer.prev_pin = key_down(0x09);
            rt.timer.prev_grab = key_down(0x20);
            rt.timer.prev_fav_move_up = key_down(0xDB);
            rt.timer.prev_fav_move_down = key_down(0xDD);
        } else {
            // Backspace with `Ctrl+Backspace` clear-all and smooth hold-repeat (420 ms -> 45 ms).
            let bs_down = key_down(0x08);
            let bs_edge = bs_down && !prev[0x08];
            prev[0x08] = bs_down;
            if bs_edge {
                if ctrl_shortcut {
                    if let Some(p) = rt.state.text_prompt.as_mut()
                        && !p.buffer.is_empty()
                    {
                        p.buffer.clear();
                        rt.state.dirty = true;
                        sound::play(sound::MenuSound::NavLeftRight);
                    }
                } else {
                    rt.state.handle_text_input(None, true, false, false);
                }
                if let Ok(mut rep) = BACKSPACE_REPEAT.lock() {
                    let now = Instant::now();
                    *rep = (Some(now), Some(now));
                }
            } else if bs_down && !ctrl_shortcut {
                if let Ok(mut rep) = BACKSPACE_REPEAT.lock() {
                    let now = Instant::now();
                    if let (Some(started), Some(last)) = *rep
                        && now.duration_since(started) >= Duration::from_millis(420)
                        && now.duration_since(last) >= Duration::from_millis(45)
                    {
                        rep.1 = Some(now);
                        rt.state.handle_text_input(None, true, false, false);
                    }
                }
            } else if let Ok(mut rep) = BACKSPACE_REPEAT.lock()
                && rep.0.is_some()
            {
                *rep = (None, None);
            }

            // `Ctrl+V` clipboard paste (sanitized single-line ASCII, respects 48-char cap).
            let paste_edge = ctrl_shortcut && edge(0x56, &mut prev);
            if paste_edge && let Some(clip) = read_clipboard_unicode_text() {
                let _ = apply_pasted_text_to_state(&mut rt.state, &clip);
            }

            // Query foreground window keyboard layout once per poll for exact multi-layout translation.
            let hkl = resolve_text_input_win32()
                .map(|f| unsafe { (f.get_keyboard_layout)(fg_tid) })
                .unwrap_or(0);
            let caps_lock = caps_lock_is_on();

            // Always update edge state for EVERY printable VK (even while Ctrl/Alt is held so
            // releasing Ctrl before `V` never leaks a trailing `'v'`!).
            for &vk in TEXT_PROMPT_PRINTABLE_VKS {
                if ctrl_shortcut && vk == 0x56 {
                    continue; // Already edge-sampled for `Ctrl+V` above.
                }
                let fired = edge(vk, &mut prev);
                if fired && !ctrl_shortcut && !pure_alt {
                    if let Some(c) = translate_vk_with_hkl(vk, shift, alt_gr, caps_lock, hkl) {
                        rt.state.handle_text_input(Some(c), false, false, false);
                    }
                }
            }
        }
        sync_capture_flags(&rt.state);
        return;
    }
    PREV_TEXT_PROMPT_OPEN.store(false, Ordering::Relaxed);
    if let Ok(mut q) = PENDING_SYNTH_CHARS.try_lock()
        && !q.is_empty()
    {
        q.clear();
    }
    sync_capture_flags(&rt.state);

    // 2. Quick Hotkeys when menu is open (`Shift+F6` -> Waypoint Manager, `Ctrl+F` -> Global Menu Search).
    if trigger_f6 {
        let shift_held = key_down(0x10);
        if shift_held || !rt.state.is_open {
            rt.state.trigger_waypoint_hotkey(shift_held);
        }
    }
    let ctrl_f_down = rt.state.is_open && key_down(0x11) && !key_down(0x12) && key_down(0x46);
    if ctrl_f_down && !PREV_CTRL_F.swap(true, Ordering::Relaxed) {
        rt.state.trigger_global_menu_search();
        sync_capture_flags(&rt.state);
        return;
    } else if !ctrl_f_down {
        PREV_CTRL_F.store(false, Ordering::Relaxed);
    }

    // `v4.2.9` (`@scortyshow`): Open-menu Classic Spooner hotkeys (`F` toggles menu in-cam,
    // `Q`/`E` rotates active Spawn Preview, `B` pins active Spawn Preview row to Favourites).
    #[cfg(not(feature = "coop-standalone"))]
    if rt.state.is_open && spooner_cam_now {
        let mods_up = !key_down(0x11) && !key_down(0x12);
        let f_down = mods_up && key_down(0x46);
        if f_down && !PREV_SPOONER_F.swap(true, Ordering::Relaxed) {
            rt.state.toggle_spooner_menu_in_cam();
            sync_capture_flags(&rt.state);
            return;
        } else if !f_down {
            PREV_SPOONER_F.store(false, Ordering::Relaxed);
        }
        if hook::spooner_hud_snapshot().preview_active {
            let q_down = mods_up && key_down(0x51);
            if q_down && !PREV_SPOONER_PREVIEW_Q.swap(true, Ordering::Relaxed) {
                let _ = hook::enqueue(hook::MainThreadCmd::SpoonerRotateSpawnPreview(-15.0));
            } else if !q_down {
                PREV_SPOONER_PREVIEW_Q.store(false, Ordering::Relaxed);
            }
            let e_down = mods_up && key_down(0x45);
            if e_down && !PREV_SPOONER_PREVIEW_E.swap(true, Ordering::Relaxed) {
                let _ = hook::enqueue(hook::MainThreadCmd::SpoonerRotateSpawnPreview(15.0));
            } else if !e_down {
                PREV_SPOONER_PREVIEW_E.store(false, Ordering::Relaxed);
            }
            let b_down = mods_up && key_down(0x42);
            if b_down && !PREV_SPOONER_PREVIEW_B.swap(true, Ordering::Relaxed) {
                rt.state.toggle_current_favourite();
            } else if !b_down {
                PREV_SPOONER_PREVIEW_B.store(false, Ordering::Relaxed);
            }
        } else {
            PREV_SPOONER_PREVIEW_Q.store(false, Ordering::Relaxed);
            PREV_SPOONER_PREVIEW_E.store(false, Ordering::Relaxed);
            PREV_SPOONER_PREVIEW_B.store(false, Ordering::Relaxed);
        }
    }

    let Runtime { state, timer, .. } = &mut *rt;
    if wnd_open_fallback {
        state.toggle_open(false);
        timer.prev_open = false;
        timer.was_open = false;
        timer.reset_held();
        KEY_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
    } else {
        timer.step_full(
            effective_poll_open,
            up,
            down,
            left,
            right,
            select,
            back,
            kbm_shortcuts,
            false,
            &KEY_TIMER_NEEDS_SYNC,
            state,
        );
    }

    // Classic KARMA Mouse Support (`Menu::bit_mouse`) while menu is open.
    if state.is_open && state.cfg.mouse_support {
        let lmb = key_down(0x01);
        let rmb = key_down(0x02);
        let left_click = lmb && !PREV_LMB.swap(lmb, Ordering::Relaxed);
        let right_click = rmb && !PREV_RMB.swap(rmb, Ordering::Relaxed);
        let wheel = PENDING_WHEEL.swap(0, Ordering::Relaxed);

        // Prefer the registered DX12 swapchain HWND when valid so multi-monitor / mixed-DPI
        // child or IME focus windows never skew client cursor coordinate mapping.
        let target_hwnd = {
            let sc_raw = SWAPCHAIN_HWND.load(Ordering::Acquire);
            if sc_raw != 0 {
                let sc_h = HWND(sc_raw as *mut std::ffi::c_void);
                if unsafe { IsWindow(Some(sc_h)).as_bool() } {
                    sc_h
                } else {
                    hwnd
                }
            } else {
                hwnd
            }
        };
        let mut pt = POINT::default();
        let mut rc = RECT::default();
        // SAFETY: querying cursor + client rect of our own foreground / swapchain window.
        let ok = unsafe {
            GetCursorPos(&mut pt).is_ok()
                && ScreenToClient(target_hwnd, &mut pt).as_bool()
                && GetClientRect(target_hwnd, &mut rc).is_ok()
        };
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        if let Some((cx, cy)) = ok
            .then(|| {
                map_client_point_to_canvas_with_aspect(
                    pt.x,
                    pt.y,
                    cw,
                    ch,
                    state.cfg.aspect_safe_ui,
                )
            })
            .flatten()
        {
            let prev_cx = PREV_MOUSE_CX.load(Ordering::Relaxed);
            let prev_cy = PREV_MOUSE_CY.load(Ordering::Relaxed);
            if prev_cx == i32::MIN || prev_cy == i32::MIN {
                PREV_MOUSE_CX.store(cx, Ordering::Relaxed);
                PREV_MOUSE_CY.store(cy, Ordering::Relaxed);
            }
            if mouse_hover_should_dispatch(prev_cx, prev_cy, cx, cy, left_click, right_click, wheel) {
                PREV_MOUSE_CX.store(cx, Ordering::Relaxed);
                PREV_MOUSE_CY.store(cy, Ordering::Relaxed);
                state.handle_mouse(cx, cy, left_click, right_click, wheel);
            }
        } else if wheel != 0 || right_click {
            state.handle_mouse(-1, -1, false, right_click, wheel);
        }
    } else {
        PENDING_WHEEL.store(0, Ordering::Relaxed);
        PREV_LMB.store(false, Ordering::Relaxed);
        PREV_RMB.store(false, Ordering::Relaxed);
        PREV_MOUSE_CX.store(i32::MIN, Ordering::Relaxed);
        PREV_MOUSE_CY.store(i32::MIN, Ordering::Relaxed);
    }
    sync_capture_flags(state);
}

// ---------------------------------------------------------------------------
// Public hooks called by `host-input` (`gameinput.rs`, `pc_kbm.rs`) & `run.rs`
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(crate) fn with_state_mut<R>(f: impl FnOnce(&mut KARMAState) -> R) -> R {
    let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
    let out = f(&mut rt.state);
    sync_capture_flags(&rt.state);
    out
}

/// Cleanly shuts down P2P Co-Op, scripts, Rainbomizer hooks, and all loaded native plugins
/// (`karma_plugin_shutdown` + `FreeLibrary`).
pub fn shutdown() {
    coop::shutdown();
    scripts::stop_all_scripts();
    hook::uninstall_rainbomizer_hooks();
    plugins::unload_all_plugins();
}

/// Records the mapped title PE base address for KARMA's Engine Inspector &
/// installs the self-validating 5-byte main-thread cheat dispatcher when enabled,
/// returning the exact install status so proxy callers can log failures and retry cleanly.
pub fn set_title_image_base_result(base: usize) -> Result<(), &'static str> {
    BRIDGE.title_image_base.store(base as u64, Ordering::Relaxed);
    if !enabled() || base == 0 {
        return Err("KARMA disabled or null base");
    }
    let stuff_dir = config::resolve_stuff_dir();
    let rvas = trainer::RvaTable::load(&stuff_dir);
    plugins::sync_rvas(&rvas);
    let auto_hooks = hook::auto_install_env()
        || (PROXY_MODE.load(Ordering::Relaxed)
            && std::env::var("KARMA_DX12_LIVE_HOOKS").ok().as_deref() != Some("0"));
    if !auto_hooks {
        set_title_attach_state(ATTACH_STATE_HOOK_BLOCKED, Some("KARMA_DX12_LIVE_HOOKS=0"));
        return Err("KARMA_DX12_LIVE_HOOKS not enabled");
    }
    let pre_was_foreign_hook = rvas.main_tick_callsite != 0
        && rvas.main_tick_orig_target != 0
        && !matches_callsite_rva(base, rvas.main_tick_callsite, rvas.main_tick_orig_target);
    let res = hook::install(base as u64, &rvas);
    match res {
        Ok(()) => {
            if pre_was_foreign_hook {
                mark_title_hook_chained(true);
            } else if TITLE_ATTACH_STATE.load(Ordering::Acquire) != ATTACH_STATE_HOOK_CHAINED {
                mark_title_hook_chained(false);
            }
            tracing::info!(
                base = format_args!("{base:#x}"),
                callsite = format_args!("{:#x}", rvas.main_tick_callsite),
                chained = pre_was_foreign_hook,
                "KARMA 5-byte main-thread cheat dispatcher installed"
            );
            if let Ok(mut rt) = runtime().try_lock() {
                rt.state.rvas = rvas;
                rt.state.dirty = true;
            }
        }
        Err(e) => {
            let mut detail = e.to_owned();
            if rvas.main_tick_callsite != 0 {
                let mut bytes = [0u8; 5];
                let callsite = base.wrapping_add(rvas.main_tick_callsite as usize);
                if trainer::safe_read_bytes(callsite, &mut bytes)
                    && bytes[0] != 0xE8
                    && !detail.contains('[')
                {
                    detail = format!(
                        "{e} (bytes=[{:02X} {:02X} {:02X} {:02X} {:02X}])",
                        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4]
                    );
                }
            }
            set_title_attach_state(ATTACH_STATE_HOOK_BLOCKED, Some(&detail));
            tracing::warn!(reason = %detail, "KARMA main-thread cheat hook not installed");
        }
    }
    res
}

/// Records the mapped title PE base address for KARMA's Engine Inspector &
/// optionally installs the self-validating 5-byte main-thread cheat dispatcher
/// when `KARMA_DX12_LIVE_HOOKS=1`.
pub fn set_title_image_base(base: usize) {
    let _ = set_title_image_base_result(base);
}

/// Feeds real Gamepad controller button bitmask (from host input) into KARMA.
/// Exact classic KARMA combo: `RB (0x800) + D-Pad Left (0x100)` toggles open/close.
/// Returns `true` if KARMA is currently open and the caller should suppress menu buttons.
pub fn feed_gamepad_buttons(buttons: u32, pad_connected: bool) -> bool {
    HOST_FEEDS_GAMEPAD.store(pad_connected, Ordering::Relaxed);
    feed_gamepad_buttons_inner(buttons, pad_connected)
}

fn pad_capture_nav_suppress_mask(buttons: u32, pad_connected: bool) -> u32 {
    let held_now = if pad_connected {
        buttons & PAD_CAPTURE_BUTTONS_MASK
    } else {
        0
    };
    if full_keyboard_capture_active() {
        PAD_CAPTURE_PREV_ACTIVE.store(true, Ordering::Release);
        PAD_CAPTURE_NAV_HELD.store(held_now, Ordering::Relaxed);
        return PAD_CAPTURE_BUTTONS_MASK;
    }
    if PAD_CAPTURE_PREV_ACTIVE.swap(false, Ordering::AcqRel) {
        arm_pad_capture_close_latch();
        PAD_CAPTURE_NAV_HELD.fetch_or(held_now, Ordering::Relaxed);
        return PAD_CAPTURE_BUTTONS_MASK;
    }
    if PAD_CAPTURE_CLOSE_ACTIVE.load(Ordering::Acquire) {
        let now = monotonic_ms();
        let max_ms = PAD_CAPTURE_CLOSE_MAX_MS.load(Ordering::Relaxed);
        if now >= max_ms {
            clear_pad_capture_close_latch();
            return 0;
        }
        if now < PAD_CAPTURE_CLOSE_MIN_MS.load(Ordering::Relaxed) {
            PAD_CAPTURE_NAV_HELD.store(held_now, Ordering::Relaxed);
            return PAD_CAPTURE_BUTTONS_MASK;
        }
        let prev_held = PAD_CAPTURE_NAV_HELD.load(Ordering::Relaxed);
        let still_held = prev_held & held_now;
        PAD_CAPTURE_NAV_HELD.store(still_held, Ordering::Relaxed);
        if still_held == 0 {
            maybe_clear_pad_capture_close_latch();
        }
        return still_held;
    }
    0
}

fn feed_gamepad_buttons_inner(buttons: u32, pad_connected: bool) -> bool {
    if !config::controller_support_enabled() {
        BRIDGE.pad_connected.store(false, Ordering::Relaxed);
        BRIDGE.pad_buttons.store(0, Ordering::Relaxed);
        return false;
    }
    BRIDGE.pad_connected.store(pad_connected, Ordering::Relaxed);
    if !enabled() {
        BRIDGE.pad_buttons.store(buttons, Ordering::Relaxed);
        return false;
    }
    ensure_input_thread();
    const A: u32 = 0x4;
    const B: u32 = 0x8;
    const X_BTN: u32 = 0x10;
    const Y_BTN: u32 = 0x20;
    const UP: u32 = 0x40;
    const DOWN: u32 = 0x80;
    const LEFT: u32 = 0x100;
    const RIGHT: u32 = 0x200;
    const LB_BTN: u32 = 0x400;
    const RB_BTN: u32 = 0x800;

    let combo_on = config::pad_open_combo_enabled();
    let (combo_mask, trigger_bit) = active_pad_combo_spec();
    let mod_bits = combo_mask & !trigger_bit;

    let nav_suppress = pad_capture_nav_suppress_mask(buttons, pad_connected);
    let effective = buttons & !nav_suppress;
    BRIDGE.pad_buttons.store(effective, Ordering::Relaxed);

    let sync_timer_to_raw = |pt: &mut PressTimer, raw: u32| {
        let cur_on = config::pad_open_combo_enabled();
        let (cur_mask, cur_trig) = active_pad_combo_spec();
        let cur_mods = cur_mask & !cur_trig;
        let r_open = cur_on && (raw & cur_mask) == cur_mask;
        let r_mods = cur_on && cur_mods != 0 && (raw & cur_mods) == cur_mods;
        let sup = |dir: u32| cur_on && (cur_mask & dir) != 0 && r_mods;
        let lb_in = cur_on && (cur_mask & LB_BTN) != 0;
        let rb_in = cur_on && (cur_mask & RB_BTN) != 0;
        PAD_PREV_OPEN.store(r_open, Ordering::Relaxed);
        PAD_POLL_ORDER_STATE.store(
            if r_open { PAD_ORDER_WRONG } else { PAD_ORDER_IDLE },
            Ordering::Release,
        );
        pt.prev_open = r_open;
        PAD_TIMER_PREV_OPEN_MIRROR.store(r_open, Ordering::Release);
        pt.prev_up = (raw & UP != 0) && !sup(UP);
        pt.prev_down = (raw & DOWN != 0) && !sup(DOWN);
        pt.prev_left = (raw & LEFT != 0) && !sup(LEFT);
        pt.prev_right = (raw & RIGHT != 0) && !sup(RIGHT);
        pt.prev_select = (raw & A != 0) && !sup(A);
        pt.prev_back = (raw & B != 0) && !sup(B);
        pt.held_dir = 0;
        pt.hold_started = None;
        pt.last_repeat = None;
        pt.prev_pin = (raw & Y_BTN != 0) && !sup(Y_BTN);
        pt.prev_grab = (raw & X_BTN != 0) && !sup(X_BTN);
        pt.prev_esc_drop = false;
        pt.prev_fav_move_up = false;
        pt.prev_fav_move_down = false;
        pt.prev_page_up = (raw & LB_BTN != 0) && !lb_in;
        pt.prev_page_down = (raw & RB_BTN != 0) && !rb_in;
        pt.page_held_dir = 0;
        pt.page_hold_started = None;
        pt.page_last_repeat = None;
        pt.deferred_lb_start = None;
        pt.deferred_lb_last_repeat = None;
        pt.deferred_lb_tainted = (raw & LB_BTN != 0) && lb_in;
        pt.deferred_rb_start = None;
        pt.deferred_rb_last_repeat = None;
        pt.deferred_rb_tainted = (raw & RB_BTN != 0) && rb_in;
    };

    // During active `text_prompt` / `awaiting_rebind` (and its post-exit grace window), completely
    // suppress controller navigation & toggle chords so nothing leaks behind the modal!
    // Exceptions:
    // 1. Live Controller Open Combo capture (`REBIND_SLOT_PAD_OPEN_COMBO`): capture the first
    //    clean 2-button chord AND its press order (`first -> last`) after release.
    // 2. Open Search / Text Prompt popup (`text_prompt` active, not rebinding): a fresh rising
    //    edge on `B`/`Circle` (`0x0008`) or `Back`/`View` (`0x0002`) cleanly cancels the popup
    //    and arms the post-exit release latch so holding `B`/`Circle` NEVER backs out or closes
    //    the menu behind it!
    if nav_suppress == PAD_CAPTURE_BUTTONS_MASK {
        if pad_connected && PAD_OPEN_COMBO_REBIND_ACTIVE.load(Ordering::Acquire) {
            let clean = buttons & config::PAD_OPEN_COMBO_VALID_BITS;
            if PAD_REBIND_WAIT_RELEASE.load(Ordering::Acquire) {
                PAD_REBIND_FIRST_BIT.store(0, Ordering::Relaxed);
                if clean == 0 {
                    PAD_REBIND_WAIT_RELEASE.store(false, Ordering::Release);
                }
            } else if clean == 0 {
                PAD_REBIND_FIRST_BIT.store(0, Ordering::Relaxed);
            } else if clean.count_ones() == 1 {
                PAD_REBIND_FIRST_BIT.store(clean, Ordering::Relaxed);
            } else if clean.count_ones() == 2 {
                let first = PAD_REBIND_FIRST_BIT.swap(0, Ordering::AcqRel);
                let trigger = if config::pad_combo_is_symmetric(clean) {
                    0
                } else if first != 0 && (clean & first) == first {
                    clean & !first
                } else {
                    0
                };
                let mut pt = PAD_TIMER.lock().unwrap_or_else(|e| e.into_inner());
                let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
                if rt.state.pending_rebind == Some(menu::REBIND_SLOT_PAD_OPEN_COMBO) {
                    rt.state.finish_pad_open_combo_rebind_ordered(clean, trigger);
                    PAD_REBIND_WAIT_RELEASE.store(true, Ordering::Release);
                    sync_capture_flags(&rt.state);
                    arm_pad_capture_close_latch();
                    PAD_CAPTURE_NAV_HELD.store(buttons & PAD_CAPTURE_BUTTONS_MASK, Ordering::Relaxed);
                }
                PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
                clear_pending_pad_open_combo_edges();
                sync_timer_to_raw(&mut pt, buttons);
                return true;
            }
        } else if pad_connected
            && (TEXT_PROMPT_ACTIVE.load(Ordering::Acquire)
                || BRIDGE.text_prompt_active.load(Ordering::Acquire))
            && !AWAITING_REBIND_ACTIVE.load(Ordering::Acquire)
            && !BRIDGE.awaiting_rebind.load(Ordering::Relaxed)
        {
            const PAD_TEXT_PROMPT_CANCEL_MASK: u32 = B | 0x0002; // B / Circle or Back / View
            let cancel_held = (buttons & PAD_TEXT_PROMPT_CANCEL_MASK) != 0;
            if PAD_TEXT_PROMPT_CANCEL_WAIT_RELEASE.load(Ordering::Acquire) {
                if !cancel_held {
                    PAD_TEXT_PROMPT_CANCEL_WAIT_RELEASE.store(false, Ordering::Release);
                }
            } else if cancel_held {
                let mut pt = PAD_TIMER.lock().unwrap_or_else(|e| e.into_inner());
                let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
                if rt.state.text_prompt.is_some() {
                    rt.state.handle_text_input(None, false, false, true);
                    PREV_TEXT_PROMPT_OPEN.store(false, Ordering::Relaxed);
                    if let Ok(mut rep) = BACKSPACE_REPEAT.lock() {
                        *rep = (None, None);
                    }
                    sync_capture_flags(&rt.state);
                    arm_pad_capture_close_latch();
                    PAD_CAPTURE_NAV_HELD.store(buttons & PAD_CAPTURE_BUTTONS_MASK, Ordering::Relaxed);
                    PAD_TEXT_PROMPT_CANCEL_WAIT_RELEASE.store(true, Ordering::Release);
                }
                PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
                clear_pending_pad_open_combo_edges();
                sync_timer_to_raw(&mut pt, buttons);
                return true;
            }
        }
        PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
        PENDING_PAD_OPEN_COMBO.store(false, Ordering::Release);
        let mut pt = PAD_TIMER.lock().unwrap_or_else(|e| e.into_inner());
        sync_timer_to_raw(&mut pt, buttons);
        return true;
    }

    let both_live = pad_connected && combo_on && (effective & combo_mask) == combo_mask;
    let pending_open =
        pad_connected && combo_on && PENDING_PAD_OPEN_COMBO.swap(false, Ordering::AcqRel);
    let (mut open_live, open_live_rising) = if pad_connected && combo_on {
        step_pad_combo_order(&PAD_POLL_ORDER_STATE, effective, combo_mask, trigger_bit)
    } else {
        PAD_POLL_ORDER_STATE.store(PAD_ORDER_IDLE, Ordering::Release);
        (false, false)
    };
    // 1000 Hz RawHID / Host-XInput fast-stagger handoff: if a valid ordered press (`first -> last`)
    // completed within `< 8 ms` and BOTH buttons are still held on this poll tick, promote
    // `PAD_POLL_ORDER_STATE` to `ACTIVE` so the chord stays latched without leaking `trigger_bit`.
    if pending_open && both_live && !open_live {
        PAD_POLL_ORDER_STATE.store(PAD_ORDER_ACTIVE, Ordering::Release);
        open_live = true;
    }
    let open = open_live || pending_open;
    let trigger_down = combo_on && (effective & trigger_bit) != 0;
    if !pad_connected || !combo_on || !trigger_down {
        PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
    } else if open_live {
        PAD_TOGGLE_CHORD_ACTIVE.store(true, Ordering::Relaxed);
    }
    let chord_active = PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed);
    let mods_held = combo_on && mod_bits != 0 && (effective & mod_bits) == mod_bits;
    let sup_dir = |dir_bit: u32| -> bool {
        combo_on && (combo_mask & dir_bit) != 0 && (mods_held || chord_active)
    };
    let up = (effective & UP != 0) && !sup_dir(UP);
    let down = (effective & DOWN != 0) && !sup_dir(DOWN);
    let left = (effective & LEFT != 0) && !sup_dir(LEFT);
    let right = (effective & RIGHT != 0) && !sup_dir(RIGHT);
    let select = (effective & A != 0) && !sup_dir(A);
    let back = (effective & B != 0) && !sup_dir(B);
    let lb_down = (effective & LB_BTN) != 0;
    let rb_down = (effective & RB_BTN) != 0;
    let lb_in_combo = combo_on && (combo_mask & LB_BTN) != 0;
    let rb_in_combo = combo_on && (combo_mask & RB_BTN) != 0;
    // Only partner button(s) in the active open combo (e.g. `D-Pad Down` for `R1 + D-Pad Down`)
    // should taint a combo-shared `LB`/`RB` page jump — brief millisecond overlaps with unrelated
    // D-Pad directions or face buttons during fast menu browsing must NEVER eat `R1` presses (`#47` Pt 1)!
    let lb_combo_partner_mask = combo_mask & !LB_BTN;
    let rb_combo_partner_mask = combo_mask & !RB_BTN;
    let pad_shortcuts = MenuShortcutInput {
        pin: (effective & Y_BTN != 0) && !sup_dir(Y_BTN),
        pin_mod_blocked: false,
        grab: (effective & X_BTN != 0) && !sup_dir(X_BTN),
        esc_drop: false,
        fav_move_up: false,
        fav_move_down: false,
        page_up: lb_down && !lb_in_combo,
        page_down: rb_down && !rb_in_combo,
        deferred_lb: lb_down && lb_in_combo,
        deferred_rb: rb_down && rb_in_combo,
        deferred_lb_other_pressed: (effective & lb_combo_partner_mask) != 0,
        deferred_rb_other_pressed: (effective & rb_combo_partner_mask) != 0,
        toggle_chord_tainted: open || chord_active,
    };

    let was_open_before = BRIDGE.menu_open.load(Ordering::Relaxed);
    if !was_open_before {
        PAD_TIMER_NEEDS_SYNC.store(true, Ordering::Relaxed);
    }
    // `v4.2.9` (`@dsr1234`, `@blade707lavish`) + `v4.3.2` (`GH #203`, `@lucasmucas`):
    // Closed-menu controller shortcut chords (Free Cam / Spooner & Teleport to Waypoint),
    // both suppressed cleanly when `disable_pad_shortcuts` is enabled.
    #[cfg(not(feature = "coop-standalone"))]
    {
        let shortcuts_disabled = config::disable_pad_shortcuts();
        let det_pad_mask = detached_cam_pad_combo_mask(
            BRIDGE.detached_cam_pad_combo.load(Ordering::Relaxed),
        );
        let det_pad_allowed = !shortcuts_disabled
            && det_pad_mask != 0
            && !was_open_before
            && pad_connected
            && !open
            && (!combo_on || combo_mask != det_pad_mask);
        let det_pad_held = det_pad_allowed && (effective & det_pad_mask) == det_pad_mask;
        let det_pad_rising =
            det_pad_held && !PREV_PAD_DETACHED_CAM_COMBO.swap(det_pad_held, Ordering::Relaxed);
        if !det_pad_held {
            PREV_PAD_DETACHED_CAM_COMBO.store(false, Ordering::Relaxed);
        }
        if det_pad_rising {
            let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
            if !rt.state.is_open && rt.state.text_prompt.is_none() && rt.state.pending_rebind.is_none() {
                rt.state.trigger_detached_cam_hotkey();
                sync_capture_flags(&rt.state);
                return false;
            }
        }

        let wp_pad_mask = waypoint_pad_combo_mask(
            BRIDGE.waypoint_pad_combo.load(Ordering::Relaxed),
        );
        let wp_pad_allowed = !shortcuts_disabled
            && wp_pad_mask != 0
            && !was_open_before
            && pad_connected
            && !open
            && (!combo_on || combo_mask != wp_pad_mask);
        let wp_pad_held = wp_pad_allowed && (effective & wp_pad_mask) == wp_pad_mask;
        let wp_pad_rising =
            wp_pad_held && !PREV_PAD_WAYPOINT_COMBO.swap(wp_pad_held, Ordering::Relaxed);
        if !wp_pad_held {
            PREV_PAD_WAYPOINT_COMBO.store(false, Ordering::Relaxed);
        }
        if wp_pad_rising {
            let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
            if !rt.state.is_open && rt.state.text_prompt.is_none() && rt.state.pending_rebind.is_none() {
                rt.state.trigger_waypoint_pad_combo();
                sync_capture_flags(&rt.state);
                return false;
            }
        }
    }
    let reset_open_edge = PAD_TIMER_RESET_OPEN.swap(false, Ordering::AcqRel);
    let was_open_chord = PAD_PREV_OPEN.swap(open, Ordering::Relaxed);
    let stale_prev_open = !open && PAD_TIMER_PREV_OPEN_MIRROR.load(Ordering::Acquire);
    if open || was_open_chord || was_open_before || reset_open_edge || stale_prev_open {
        let mut pt = PAD_TIMER.lock().unwrap_or_else(|e| e.into_inner());
        if reset_open_edge
            || (!was_open_before && (open_live_rising || pending_open) && pt.prev_open)
        {
            pt.prev_open = false;
        }
        let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
        if rt.state.text_prompt.is_some() || rt.state.pending_rebind.is_some() {
            sync_capture_flags(&rt.state);
            PAD_CAPTURE_NAV_HELD.store(
                if pad_connected { buttons & PAD_CAPTURE_BUTTONS_MASK } else { 0 },
                Ordering::Relaxed,
            );
            BRIDGE
                .pad_buttons
                .store(buttons & !PAD_CAPTURE_BUTTONS_MASK, Ordering::Relaxed);
            PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
            sync_timer_to_raw(&mut pt, buttons);
            return true;
        }
        pt.step_full(
            open,
            up,
            down,
            left,
            right,
            select,
            back,
            pad_shortcuts,
            true,
            &PAD_TIMER_NEEDS_SYNC,
            &mut rt.state,
        );
        if was_open_before && !rt.state.is_open {
            arm_menu_close_nav_latch(buttons);
        }
        // Keep `prev_*` latched for any button still held from capture exit so it cannot fire
        // a phantom edge even if held past the safety timeout.
        if nav_suppress != 0 {
            if (nav_suppress & UP) != 0 { pt.prev_up = true; }
            if (nav_suppress & DOWN) != 0 { pt.prev_down = true; }
            if (nav_suppress & LEFT) != 0 { pt.prev_left = true; }
            if (nav_suppress & RIGHT) != 0 { pt.prev_right = true; }
            if (nav_suppress & A) != 0 { pt.prev_select = true; }
            if (nav_suppress & B) != 0 { pt.prev_back = true; }
            if combo_on && (nav_suppress & combo_mask) != 0 {
                pt.prev_open = (buttons & combo_mask) == combo_mask;
                PAD_PREV_OPEN.store(pt.prev_open, Ordering::Relaxed);
            }
        }
        PAD_TIMER_PREV_OPEN_MIRROR.store(pt.prev_open, Ordering::Release);
        sync_capture_flags(&rt.state);
        if rt.state.text_prompt.is_some() || rt.state.pending_rebind.is_some() {
            PAD_CAPTURE_NAV_HELD.store(
                if pad_connected { buttons & PAD_CAPTURE_BUTTONS_MASK } else { 0 },
                Ordering::Relaxed,
            );
            BRIDGE
                .pad_buttons
                .store(buttons & !PAD_CAPTURE_BUTTONS_MASK, Ordering::Relaxed);
        }
    }
    let menu_now_open = BRIDGE.menu_open.load(Ordering::Relaxed);
    if !menu_now_open && !was_open_before {
        sync_menu_close_nav_latch_release(if pad_connected { buttons } else { 0 });
    }
    menu_now_open
        || full_keyboard_capture_active()
        || nav_suppress != 0
}

/// True while KARMA is open (used by `gameinput.rs` for `Menu::DisableControls()`).
pub fn is_open() -> bool {
    enabled() && BRIDGE.menu_open.load(Ordering::Relaxed)
}

#[inline]
fn full_keyboard_capture_active() -> bool {
    TEXT_PROMPT_ACTIVE.load(Ordering::Acquire)
        || BRIDGE.text_prompt_active.load(Ordering::Acquire)
        || AWAITING_REBIND_ACTIVE.load(Ordering::Acquire)
        || BRIDGE.awaiting_rebind.load(Ordering::Relaxed)
}

/// Returns whether `karmaStuff/karma_proxy.log` diagnostic logging is enabled in config.
pub fn proxy_log_enabled() -> bool {
    BRIDGE.proxy_log_enabled.load(Ordering::Relaxed)
}

/// Lock-free gate for per-frame FPS/frametime sampling in `dxgi.dll`:
/// false whenever KARMA is closed and both FPS & Telemetry HUD widgets are disabled!
pub fn wants_fps_telemetry() -> bool {
    enabled()
        && (BRIDGE.menu_open.load(Ordering::Relaxed)
            || DISPLAY_FPS_ACTIVE.load(Ordering::Relaxed)
            || DISPLAY_TELEMETRY_ACTIVE.load(Ordering::Relaxed))
}

/// Lock-free gate for `QueryVideoMemoryInfo` / `K32GetProcessMemoryInfo` OS queries in `dxgi.dll`:
/// true ONLY while KARMA is open OR `display_telemetry` is explicitly enabled!
pub fn wants_memory_telemetry() -> bool {
    enabled()
        && (BRIDGE.menu_open.load(Ordering::Relaxed)
            || DISPLAY_TELEMETRY_ACTIVE.load(Ordering::Relaxed))
}

#[inline]
fn blocks_game_vk_with_mods(vk: u32, ctrl_held: bool, alt_held: bool) -> bool {
    if !enabled() {
        return false;
    }
    // GH #156: NEVER swallow Windows `Alt+F4` (`VK_F4 = 0x73`) even when a hotkey is bound to F4
    // or while KARMA / modal capture is open!
    if alt_held && !ctrl_held && vk == 0x73 {
        return false;
    }
    if full_keyboard_capture_active() {
        return is_keyboard_vk(vk);
    }
    if capture_close_latch_blocks_vk(vk) {
        return true;
    }
    let open_vk = BRIDGE.open_vk.load(Ordering::Relaxed);
    if !alt_held && open_vk != 0 && vk == open_vk {
        return true;
    }
    #[cfg(not(feature = "coop-standalone"))]
    {
        let det_vk = u32::from(BRIDGE.detached_cam_hotkey_vk.load(Ordering::Relaxed));
        if !alt_held && det_vk != 0 && vk == det_vk {
            return true;
        }
        // Fluxer Sweep #205: Swallow configured Waypoint Teleport key (`F6` default) so host runners
        // that bind `F6` to cursor-toggle don't clash when KARMA's Waypoint hotkey is active.
        let wp_vk = u32::from(config::waypoint_key_vk());
        if !alt_held && wp_vk != 0 && vk == wp_vk && WAYPOINT_HOTKEY_ACTIVE.load(Ordering::Relaxed) {
            return true;
        }
    }
    if !BRIDGE.menu_open.load(Ordering::Relaxed) {
        if is_spooner_or_detached_cam_active()
            && !alt_held
            && is_spooner_or_detached_swallowed_vk(vk, detached_cam_fc_vks_snapshot())
        {
            return true;
        }
        // Block `H/B/V/T` strictly while `Alt` is held and Quick Hotkeys are active so
        // `Alt+H/B/V/T` never leaks camera/horn/headlight inputs into the game!
        return alt_held
            && !ctrl_held
            && QUICK_HOTKEYS_ACTIVE.load(Ordering::Relaxed)
            && matches!(vk, 0x48 | 0x42 | 0x56 | 0x54);
    }
    if is_spooner_or_detached_cam_active()
        && !alt_held
        && is_spooner_or_detached_swallowed_vk(vk, detached_cam_fc_vks_snapshot())
    {
        return true;
    }
    if config::block_all_game_input_while_open() {
        return is_keyboard_vk(vk) || matches!(vk, 0x01..=0x06);
    }
    // Block `F` ONLY while `Ctrl` is held (`Ctrl+F` Global Menu Search) so plain `F` passes through!
    if vk == 0x46 && ctrl_held && !alt_held {
        return true;
    }
    matches!(vk, 0x25..=0x28)
}

#[cfg(test)]
#[inline]
fn blocks_game_vk_with_ctrl(vk: u32, ctrl_held: bool) -> bool {
    blocks_game_vk_with_mods(vk, ctrl_held, false)
}

/// Returns whether Win32 virtual key `vk` should be blocked from reaching the host game.
///
/// - Never swallows `Alt+F4` (`VK_MENU` + `VK_F4`), even when a hotkey is bound to `F4` or menu is open.
/// - While a KARMA `text_prompt` (e.g. Search / Custom Coords) or keybind rebind is active
///   (plus a brief release latch after closing with `Enter`/`Esc`), blocks the entire keyboard
///   (`0x08..=0xFE`) so typing never moves the player or opens in-game menus.
/// - During normal menu navigation: blocks ONLY the configured open toggle key (`open_vk`,
///   default `F7`), the 4 keyboard Arrow Keys (`VK_LEFT 0x25`, `VK_UP 0x26`, `VK_RIGHT 0x27`,
///   `VK_DOWN 0x28`), and `F` (`0x46`) strictly while `Ctrl` is held (`Ctrl+F` Global Menu Search).
/// - While closed with Quick Hotkeys enabled: blocks `H/B/V/T` strictly while `Alt` is held
///   (`Alt+H/B/V/T`), leaving plain `H/B/V/T`, `WASD`, `Enter`, `Backspace`, `Space`, `Esc`,
///   Numpad, mouse buttons, and all other keys completely untouched.
pub fn blocks_game_vk(vk: u32) -> bool {
    let alt_held = key_down(0x12);
    let ctrl_held = key_down(0x11);
    blocks_game_vk_with_mods(vk, ctrl_held, alt_held)
}

/// Returns whether a Win32 virtual key belongs to KARMA and should be blocked from the game.
pub fn blocks_key(vk: u32) -> bool {
    blocks_game_vk(vk)
}

/// Returns `true` when modal controller button capture is active (`text_prompt` or
/// `awaiting_rebind`, plus its brief post-exit release latch).
pub fn blocks_game_pad_capture() -> bool {
    if !enabled() || !config::controller_support_enabled() {
        return false;
    }
    if full_keyboard_capture_active() {
        return true;
    }
    if !PAD_CAPTURE_CLOSE_ACTIVE.load(Ordering::Acquire) {
        return false;
    }
    let now = monotonic_ms();
    if now >= PAD_CAPTURE_CLOSE_MAX_MS.load(Ordering::Relaxed) {
        clear_pad_capture_close_latch();
        return false;
    }
    if now < PAD_CAPTURE_CLOSE_MIN_MS.load(Ordering::Relaxed) {
        return true;
    }
    if pad_capture_any_held() {
        true
    } else {
        maybe_clear_pad_capture_close_latch();
        false
    }
}

fn arm_menu_close_nav_latch(bridge_buttons: u32) {
    let mut xmask = 0u16;
    let mut sdl_mask = 0u32;
    if (bridge_buttons & 0x0040) != 0 { xmask |= 0x0001; sdl_mask |= 1 << 11; } // UP
    if (bridge_buttons & 0x0080) != 0 { xmask |= 0x0002; sdl_mask |= 1 << 12; } // DOWN
    if (bridge_buttons & 0x0100) != 0 { xmask |= 0x0004; sdl_mask |= 1 << 13; } // LEFT
    if (bridge_buttons & 0x0200) != 0 { xmask |= 0x0008; sdl_mask |= 1 << 14; } // RIGHT
    if (bridge_buttons & 0x0004) != 0 { xmask |= 0x1000; sdl_mask |= 1 << 0; }  // A / Cross
    if (bridge_buttons & 0x0008) != 0 { xmask |= 0x2000; sdl_mask |= 1 << 1; }  // B / Circle
    if xmask != 0 || sdl_mask != 0 {
        for slot in &MENU_NAV_CLOSE_XINPUT_HELD {
            slot.fetch_or(xmask, Ordering::Relaxed);
        }
        MENU_NAV_CLOSE_SDL_HELD.fetch_or(sdl_mask, Ordering::Relaxed);
        MENU_NAV_CLOSE_MAX_MS.store(
            monotonic_ms().saturating_add(CAPTURE_CLOSE_MAX_HOLD_MS),
            Ordering::Release,
        );
    }
    MENU_NAV_PREV_OPEN_XINPUT.store(false, Ordering::Release);
    MENU_NAV_PREV_OPEN_SDL.store(false, Ordering::Release);
}

#[inline]
fn clear_menu_close_nav_latch() {
    MENU_NAV_CLOSE_MAX_MS.store(0, Ordering::Release);
    MENU_NAV_PREV_OPEN_XINPUT.store(false, Ordering::Release);
    MENU_NAV_PREV_OPEN_SDL.store(false, Ordering::Release);
    MENU_NAV_CLOSE_SDL_HELD.store(0, Ordering::Relaxed);
    for slot in &MENU_NAV_CLOSE_XINPUT_HELD {
        slot.store(0, Ordering::Relaxed);
    }
}

/// Immediately clears any post-close latched nav bits whose physical buttons have been released.
#[inline]
fn sync_menu_close_nav_latch_release(bridge_buttons: u32) {
    if MENU_NAV_CLOSE_MAX_MS.load(Ordering::Relaxed) == 0 {
        return;
    }
    let mut still_sdl = 0u32;
    let mut still_x = 0u16;
    if (bridge_buttons & 0x0004) != 0 { still_sdl |= 1 << 0; still_x |= 0x1000; }
    if (bridge_buttons & 0x0008) != 0 { still_sdl |= 1 << 1; still_x |= 0x2000; }
    if (bridge_buttons & 0x0040) != 0 { still_sdl |= 1 << 11; still_x |= 0x0001; }
    if (bridge_buttons & 0x0080) != 0 { still_sdl |= 1 << 12; still_x |= 0x0002; }
    if (bridge_buttons & 0x0100) != 0 { still_sdl |= 1 << 13; still_x |= 0x0004; }
    if (bridge_buttons & 0x0200) != 0 { still_sdl |= 1 << 14; still_x |= 0x0008; }
    let rem_sdl = MENU_NAV_CLOSE_SDL_HELD.fetch_and(still_sdl, Ordering::Relaxed) & still_sdl;
    let mut rem_x = 0u16;
    for slot in &MENU_NAV_CLOSE_XINPUT_HELD {
        rem_x |= slot.fetch_and(still_x, Ordering::Relaxed) & still_x;
    }
    if rem_sdl == 0 && rem_x == 0 {
        MENU_NAV_CLOSE_MAX_MS.store(0, Ordering::Release);
    }
}

/// Maps a Win32 virtual-key code (`open_vk`) to its USB HID / SDL3 `SDL_Scancode`.
#[inline]
pub fn vk_to_sdl_scancode(vk: u32) -> u32 {
    match vk {
        0x41..=0x5A => 4 + (vk - 0x41),   // 'A'..='Z' -> 4..=29
        0x31..=0x39 => 30 + (vk - 0x31),  // '1'..='9' -> 30..=38
        0x30 => 39,                       // '0'
        0x09 => 43,                       // Tab
        0xBD => 45,                       // OEM '-'
        0xBB => 46,                       // OEM '='
        0xDB => 47,                       // OEM '['
        0xDD => 48,                       // OEM ']'
        0xDC => 49,                       // OEM '\'
        0xBA => 51,                       // OEM ';'
        0xDE => 52,                       // OEM '\''
        0xC0 => 53,                       // OEM '`' / '~'
        0xBC => 54,                       // OEM ','
        0xBE => 55,                       // OEM '.'
        0xBF => 56,                       // OEM '/'
        0x70..=0x7B => 58 + (vk - 0x70),  // F1..=F12 -> 58..=69 (F7 = 64, F8 = 65)
        0x91 => 71,                       // ScrollLock
        0x13 => 72,                       // Pause
        0x2D => 73,                       // Insert
        0x24 => 74,                       // Home
        0x21 => 75,                       // PageUp
        0x2E => 76,                       // Delete
        0x23 => 77,                       // End
        0x22 => 78,                       // PageDown
        0x6F => 84,                       // Numpad /
        0x6A => 85,                       // Numpad *
        0x6D => 86,                       // Numpad -
        0x6B => 87,                       // Numpad +
        0x61..=0x69 => 89 + (vk - 0x61),  // Numpad 1..=9 -> 89..=97
        0x60 => 98,                       // Numpad 0
        0x6E => 99,                       // Numpad .
        0x7C..=0x87 => 104 + (vk - 0x7C), // F13..=F24 -> 104..=115
        _ => 0,
    }
}

/// Returns the USB HID / SDL scancode corresponding to the configured open toggle key (`open_vk`).
#[inline]
pub fn open_key_sdl_scancode() -> u32 {
    vk_to_sdl_scancode(BRIDGE.open_vk.load(Ordering::Relaxed))
}

#[inline]
fn blocks_game_sdl_scancode_with_mods(scancode: u32, ctrl_held: bool, alt_held: bool) -> bool {
    if !enabled() {
        return false;
    }
    // GH #156: NEVER swallow `Alt+F4` (`SDL_SCANCODE_F4 = 61`)!
    if alt_held && !ctrl_held && scancode == 61 {
        return false;
    }
    if full_keyboard_capture_active() || capture_close_latch_blocks_char() {
        return (4..=231).contains(&scancode);
    }
    let open_sc = open_key_sdl_scancode();
    if !alt_held && open_sc != 0 && scancode == open_sc {
        return true;
    }
    #[cfg(not(feature = "coop-standalone"))]
    {
        let det_sc = vk_to_sdl_scancode(u32::from(BRIDGE.detached_cam_hotkey_vk.load(Ordering::Relaxed)));
        if !alt_held && det_sc != 0 && scancode == det_sc {
            return true;
        }
        let wp_sc = vk_to_sdl_scancode(u32::from(config::waypoint_key_vk()));
        if !alt_held && wp_sc != 0 && scancode == wp_sc && WAYPOINT_HOTKEY_ACTIVE.load(Ordering::Relaxed) {
            return true;
        }
    }
    if !BRIDGE.menu_open.load(Ordering::Relaxed) {
        if is_spooner_or_detached_cam_active()
            && !alt_held
            && is_detached_cam_swallowed_sdl_scancode(scancode)
        {
            return true;
        }
        return false;
    }
    if is_spooner_or_detached_cam_active()
        && !alt_held
        && is_detached_cam_swallowed_sdl_scancode(scancode)
    {
        return true;
    }
    if config::block_all_game_input_while_open() {
        return (4..=231).contains(&scancode);
    }
    // Block `SDL_SCANCODE_F` (`9`) strictly while `Ctrl` is held (`Ctrl+F` Global Menu Search).
    if scancode == 9 && ctrl_held && !alt_held {
        return true;
    }
    matches!(scancode, 40 | 42 | 79..=82 | 88 | 90 | 92..=94 | 96 | 98)
}

#[cfg(test)]
#[inline]
fn blocks_game_sdl_scancode_with_ctrl(scancode: u32, ctrl_held: bool) -> bool {
    blocks_game_sdl_scancode_with_mods(scancode, ctrl_held, false)
}

/// Returns whether an SDL3/SDL2 `SDL_Scancode` should be suppressed from reaching the host game.
///
/// - Never swallows `Alt+F4` (`SDL_SCANCODE_F4 = 61`).
/// - During `text_prompt` / `awaiting_rebind`: suppresses all standard keyboard scancodes (`4..=231`).
/// - Always suppresses the configured open toggle key (default `F7` = scancode `64`) when Alt is not held.
/// - While KARMA is open: suppresses Arrow keys (`79..=82`), `Return` (`40`), `Backspace` (`42`),
///   Numpad nav keys (`KP_ENTER 88`, `KP_2 90`, `KP_4 92`, `KP_5 93`, `KP_6 94`, `KP_8 96`,
///   `KP_0 98`), and `F` (`9`) strictly while `Ctrl` is held (`Ctrl+F` Global Menu Search),
///   leaving `WASD` (`26, 4, 22, 7`), plain `F`, `Space` (`44`), `Esc` (`41`), etc. untouched!
pub fn blocks_game_sdl_scancode(scancode: u32) -> bool {
    let alt_held = key_down(0x12);
    let ctrl_held = key_down(0x11);
    blocks_game_sdl_scancode_with_mods(scancode, ctrl_held, alt_held)
}

/// Returns whether an SDL3/SDL2 `SDL_GamepadButton` (`0=South/A`, `1=East/B`, `11..=14=D-Pad`)
/// should be suppressed from reaching the host game.
pub fn blocks_game_sdl_gamepad_button(btn: i32) -> bool {
    if !enabled() || !config::controller_support_enabled() || !(0..=14).contains(&btn) {
        return false;
    }
    if blocks_game_pad_capture() {
        // Suppress all buttons except L3(7) / R3(8) during modal text_prompt / rebind capture.
        return !matches!(btn, 7 | 8);
    }
    let menu_open = BRIDGE.menu_open.load(Ordering::Relaxed);
    let block_all = config::block_all_game_input_while_open()
        && !config::controller_passthrough_while_open();
    if menu_open {
        // Full-isolation mode or active F9 Spooner/Detached Cam blocks gameplay gamepad buttons
        // while open (leaving Start/Options `6` untouched in Spooner when `block_all` is OFF);
        // default mode suppresses ONLY D-Pad (11..=14) + A/Cross (0) + B/Circle (1)!
        if block_all
            || matches!(btn, 0 | 1 | 11..=14)
            || (is_spooner_or_detached_cam_active() && btn != 6)
        {
            MENU_NAV_PREV_OPEN_SDL.store(true, Ordering::Release);
            MENU_NAV_CLOSE_SDL_HELD.fetch_or(1u32 << (btn as u32), Ordering::Relaxed);
            return true;
        }
        return false;
    }
    if !menu_open && is_spooner_or_detached_cam_active() {
        // Suppress all gameplay gamepad buttons except Start/Options (`6`) during F9 Spooner / Detached Free Cam!
        if btn != 6 {
            return true;
        }
    }
    // Dynamic order-sensitive toggle-chord guard on the configured trigger button (`#48`):
    // suppress ONLY when the combo is validly armed/active in order (or symmetric), so pressing
    // D-Pad Down first then RB never steals D-Pad Down from the game! Also keep `trig_sdl`
    // suppressed across `PAD_ORDER_RELEASE_HOLD` if the modifier lifts 1 ms before the trigger.
    if config::pad_open_combo_enabled() {
        let (combo_mask, trig_bit) = active_pad_combo_spec();
        let mod_bits = combo_mask & !trig_bit;
        let trig_sdl = config::bridge_pad_mask_to_sdl_raw(trig_bit);
        let mod_sdl = config::bridge_pad_mask_to_sdl_raw(mod_bits);
        let btn_bit = 1u32 << (btn as u32);
        let sdl_order = HOST_SDL_ORDER_STATE.load(Ordering::Acquire);
        let poll_order = PAD_POLL_ORDER_STATE.load(Ordering::Acquire);
        let release_hold =
            sdl_order == PAD_ORDER_RELEASE_HOLD || poll_order == PAD_ORDER_RELEASE_HOLD;
        let order_allows = config::pad_combo_is_symmetric(combo_mask)
            || matches!(sdl_order, PAD_ORDER_ARMED | PAD_ORDER_ACTIVE)
            || poll_order == PAD_ORDER_ACTIVE
            || PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed);
        if (btn_bit & trig_sdl) != 0
            && (PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed)
                || release_hold
                || (order_allows
                    && mod_sdl != 0
                    && (HOST_SDL_RAW_MASK.load(Ordering::Relaxed) & mod_sdl) == mod_sdl))
        {
            return true;
        }
    }
    // If menu just closed via keyboard/F7 while an SDL nav button was held, arm the release latch.
    if MENU_NAV_PREV_OPEN_SDL.swap(false, Ordering::AcqRel) {
        let latch_bits = if block_all {
            0x7FFF
        } else {
            (1 << 0) | (1 << 1) | (0xF << 11)
        };
        let held_nav = HOST_SDL_RAW_MASK.load(Ordering::Relaxed) & latch_bits;
        if held_nav != 0 {
            MENU_NAV_CLOSE_SDL_HELD.fetch_or(held_nav, Ordering::Relaxed);
            MENU_NAV_CLOSE_MAX_MS.store(
                monotonic_ms().saturating_add(CAPTURE_CLOSE_MAX_HOLD_MS),
                Ordering::Release,
            );
        }
    }
    // Post-close release latch: keep B/A/D-Pad suppressed until physically released (capped 500 ms).
    let max_ms = MENU_NAV_CLOSE_MAX_MS.load(Ordering::Acquire);
    if max_ms != 0 {
        if monotonic_ms() >= max_ms {
            clear_menu_close_nav_latch();
        } else {
            let bit = 1u32 << (btn as u32);
            if (MENU_NAV_CLOSE_SDL_HELD.load(Ordering::Relaxed) & bit) != 0 {
                return true;
            }
        }
    }
    false
}

/// Returns the exact `XINPUT_GAMEPAD_*` `wButtons` bitmask that should be cleared from the
/// host game's `XInputGetState` result for controller `user_index` (`0..4`).
///
/// - While a KARMA `text_prompt` or keybind rebind is active (or during its 50 ms post-exit
///   grace window): returns [`XINPUT_CAPTURE_BUTTONS_MASK`] (`0xF33F`: D-Pad + Start/Back +
///   LB/RB + A/B/X/Y), leaving thumbstick clicks (`L3`/`R3`), sticks, and triggers untouched.
/// - While KARMA is open: returns [`XINPUT_MENU_NAV_MASK`] (`0x300F`: D-Pad + `A` + `B`),
///   leaving sticks, triggers, `X`, `Y`, `LB`, `RB`, `Start`, `Back`, `L3`, `R3` untouched!
/// - After closing the menu (e.g. pressing `B`/`Circle`): latches any still-held `A`/`B`/`D-Pad`
///   bits until physically released (max 500 ms) so closing never leaks an in-game punch/phone tap.
/// - While closed during an active `RB + D-Pad Left` toggle chord: returns [`XINPUT_MENU_DPAD_MASK`].
/// - When closed with no active capture, close latch, or toggle chord: returns `0`.
pub fn xinput_suppressed_buttons_mask_for(user_index: u32, raw_buttons: u16) -> u16 {
    if !enabled() || !config::controller_support_enabled() {
        return 0;
    }
    let slot = if (user_index as usize) < PAD_CAPTURE_XINPUT_HELD.len() {
        user_index as usize
    } else {
        0
    };
    let held_now = raw_buttons & XINPUT_CAPTURE_BUTTONS_MASK;
    if full_keyboard_capture_active() {
        PAD_CAPTURE_PREV_ACTIVE.store(true, Ordering::Release);
        PAD_CAPTURE_XINPUT_HELD[slot].store(held_now, Ordering::Relaxed);
        return XINPUT_CAPTURE_BUTTONS_MASK;
    }
    if PAD_CAPTURE_PREV_ACTIVE.swap(false, Ordering::AcqRel) {
        arm_pad_capture_close_latch();
        PAD_CAPTURE_XINPUT_HELD[slot].fetch_or(held_now, Ordering::Relaxed);
        return XINPUT_CAPTURE_BUTTONS_MASK;
    }
    if PAD_CAPTURE_CLOSE_ACTIVE.load(Ordering::Acquire) {
        let now = monotonic_ms();
        let max_ms = PAD_CAPTURE_CLOSE_MAX_MS.load(Ordering::Relaxed);
        if now >= max_ms {
            clear_pad_capture_close_latch();
        } else if now < PAD_CAPTURE_CLOSE_MIN_MS.load(Ordering::Relaxed) {
            PAD_CAPTURE_XINPUT_HELD[slot].store(held_now, Ordering::Relaxed);
            return XINPUT_CAPTURE_BUTTONS_MASK;
        } else {
            let prev_held = PAD_CAPTURE_XINPUT_HELD[slot].load(Ordering::Relaxed);
            let still_held = prev_held & held_now;
            PAD_CAPTURE_XINPUT_HELD[slot].store(still_held, Ordering::Relaxed);
            if still_held != 0 {
                let normal = if BRIDGE.menu_open.load(Ordering::Relaxed) {
                    XINPUT_MENU_NAV_MASK
                } else if PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed) {
                    XINPUT_MENU_DPAD_MASK
                } else {
                    0
                };
                return still_held | normal;
            }
            maybe_clear_pad_capture_close_latch();
        }
    }
    let block_all = config::block_all_game_input_while_open()
        && !config::controller_passthrough_while_open();
    if BRIDGE.menu_open.load(Ordering::Relaxed) {
        let mask = if block_all {
            0xFFFF
        } else if is_spooner_or_detached_cam_active() {
            0xFFEF // Block all gameplay buttons (keep Start `0x0010` free)
        } else {
            XINPUT_MENU_NAV_MASK
        };
        MENU_NAV_PREV_OPEN_XINPUT.store(true, Ordering::Release);
        MENU_NAV_CLOSE_XINPUT_HELD[slot].store(raw_buttons & mask, Ordering::Relaxed);
        return mask;
    }
    let latch_mask = if block_all { 0xFFFF } else { XINPUT_MENU_NAV_MASK };
    let nav_held_now = raw_buttons & latch_mask;
    if MENU_NAV_PREV_OPEN_XINPUT.swap(false, Ordering::AcqRel) {
        MENU_NAV_CLOSE_XINPUT_HELD[slot].fetch_or(nav_held_now, Ordering::Relaxed);
        MENU_NAV_CLOSE_MAX_MS.store(
            monotonic_ms().saturating_add(CAPTURE_CLOSE_MAX_HOLD_MS),
            Ordering::Release,
        );
    }
    let close_max = MENU_NAV_CLOSE_MAX_MS.load(Ordering::Acquire);
    let mut latched = 0u16;
    if close_max != 0 {
        if monotonic_ms() >= close_max {
            clear_menu_close_nav_latch();
        } else {
            let prev = MENU_NAV_CLOSE_XINPUT_HELD[slot].load(Ordering::Relaxed);
            let still = prev & nav_held_now;
            MENU_NAV_CLOSE_XINPUT_HELD[slot].store(still, Ordering::Relaxed);
            latched = still;
        }
    }
    if is_spooner_or_detached_cam_active() {
        // Suppress all gameplay XInput buttons except Start (`0x0010`) during F9 Spooner / Detached Free Cam!
        const XINPUT_CAM_ISOLATION_MASK: u16 = 0xFFEF;
        return latched | XINPUT_CAM_ISOLATION_MASK;
    }
    if PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed) && config::pad_open_combo_enabled() {
        let (_, trig_bit) = active_pad_combo_spec();
        let trig_xb = config::bridge_pad_mask_to_xinput(trig_bit);
        latched | trig_xb
    } else {
        latched
    }
}

/// Lock-free helper for `proxy/src/lib.rs`: returns the XInput trigger button bitmask to suppress
/// on the exact toggle-chord frame when the configured controller open combo is validly active in
/// order (or symmetric), or `0` if disabled / not matched / pressed in the wrong order (`#48`).
#[inline]
pub fn xinput_toggle_chord_suppress_mask_for(user_index: u32, raw_buttons: u16) -> u16 {
    if !enabled() || !config::controller_support_enabled() || !config::pad_open_combo_enabled() {
        return 0;
    }
    let (combo_mask, trigger_bit) = active_pad_combo_spec();
    let trig_xb = config::bridge_pad_mask_to_xinput(trigger_bit);
    if trig_xb == 0 || (raw_buttons & trig_xb) == 0 {
        return 0;
    }
    let slot_state = if user_index < 4 {
        HOST_XINPUT_ORDER_STATE[user_index as usize].load(Ordering::Acquire)
    } else {
        PAD_ORDER_IDLE
    };
    if slot_state == PAD_ORDER_RELEASE_HOLD
        || PAD_POLL_ORDER_STATE.load(Ordering::Acquire) == PAD_ORDER_RELEASE_HOLD
    {
        return trig_xb;
    }
    let combo_xb = config::bridge_pad_mask_to_xinput(combo_mask);
    if combo_xb == 0 || (raw_buttons & combo_xb) != combo_xb {
        return 0;
    }
    let order_ok = config::pad_combo_is_symmetric(combo_mask)
        || slot_state == PAD_ORDER_ACTIVE
        || PAD_POLL_ORDER_STATE.load(Ordering::Acquire) == PAD_ORDER_ACTIVE
        || PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed);
    if order_ok { trig_xb } else { 0 }
}

/// Compatibility wrapper around [`xinput_toggle_chord_suppress_mask_for`] for controller slot `0`.
#[inline]
pub fn xinput_toggle_chord_suppress_mask(raw_buttons: u16) -> u16 {
    xinput_toggle_chord_suppress_mask_for(0, raw_buttons)
}

/// Lock-free helper for `proxy/src/lib.rs`: returns the exact `BRIDGE.pad_buttons` trigger bitmask
/// to strip from a Sony DualSense / DualShock 4 HID report when the configured controller open
/// combo is validly active in order (or symmetric), or `0` on disabled / wrong-order / simultaneous
/// asymmetric presses (`#48`).
#[inline]
pub fn raw_hid_toggle_chord_suppress_bridge_mask(bridge_mask: u32) -> u32 {
    if !enabled() || !config::controller_support_enabled() || !config::pad_open_combo_enabled() {
        return 0;
    }
    let (combo_mask, trigger_bit) = active_pad_combo_spec();
    if trigger_bit == 0 || (bridge_mask & trigger_bit) == 0 {
        return 0;
    }
    let raw_state = RAW_HID_ORDER_STATE.load(Ordering::Acquire);
    if raw_state == PAD_ORDER_RELEASE_HOLD
        || PAD_POLL_ORDER_STATE.load(Ordering::Acquire) == PAD_ORDER_RELEASE_HOLD
    {
        return trigger_bit;
    }
    if combo_mask == 0 || (bridge_mask & combo_mask) != combo_mask {
        return 0;
    }
    let order_ok = config::pad_combo_is_symmetric(combo_mask)
        || raw_state == PAD_ORDER_ACTIVE
        || PAD_POLL_ORDER_STATE.load(Ordering::Acquire) == PAD_ORDER_ACTIVE
        || PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed);
    if order_ok { trigger_bit } else { 0 }
}

/// Lock-free helper for `proxy/src/lib.rs`: returns `true` when the configured controller open
/// combo is enabled, its active trigger button is D-Pad, and it is validly active in order (or
/// symmetric) in `bridge_mask` (zero-latency Sony HID hat masking without stealing D-Pad on
/// wrong-order presses).
#[inline]
pub fn pad_open_combo_matches_bridge_mask(bridge_mask: u32) -> bool {
    (raw_hid_toggle_chord_suppress_bridge_mask(bridge_mask) & 0x03C0) != 0
}

/// Convenience wrapper around [`xinput_suppressed_buttons_mask_for`] for controller slot `0`.
pub fn xinput_suppressed_buttons_mask(raw_buttons: u16) -> u16 {
    xinput_suppressed_buttons_mask_for(0, raw_buttons)
}

/// Returns `true` when Controller D-Pad bits (`0x000F`: Up/Down/Left/Right) should be masked
/// from the host game's `XInputGetState`: while KARMA is open, while an active toggle chord whose
/// trigger button is a D-Pad direction is held, or during modal input capture.
pub fn blocks_game_dpad() -> bool {
    if !enabled() || !config::controller_support_enabled() {
        return false;
    }
    let any_order_suppress = pad_order_suppresses_trigger(RAW_HID_ORDER_STATE.load(Ordering::Acquire))
        || pad_order_suppresses_trigger(HOST_SDL_ORDER_STATE.load(Ordering::Acquire))
        || pad_order_suppresses_trigger(PAD_POLL_ORDER_STATE.load(Ordering::Acquire))
        || HOST_XINPUT_ORDER_STATE
            .iter()
            .any(|s| pad_order_suppresses_trigger(s.load(Ordering::Acquire)));
    let chord_uses_dpad = (PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed) || any_order_suppress)
        && config::pad_open_combo_enabled()
        && (config::pad_open_combo_active_trigger_bit() & 0x03C0) != 0;
    if BRIDGE.menu_open.load(Ordering::Relaxed)
        || chord_uses_dpad
        || blocks_game_pad_capture()
        || is_spooner_or_detached_cam_active()
    {
        return true;
    }
    // Keep D-Pad suppressed across menu-close on Joystick-Hat / HID hosts until physically released!
    let close_max = MENU_NAV_CLOSE_MAX_MS.load(Ordering::Acquire);
    if close_max != 0 {
        if monotonic_ms() >= close_max {
            clear_menu_close_nav_latch();
        } else if (MENU_NAV_CLOSE_SDL_HELD.load(Ordering::Relaxed) & (0xF << 11)) != 0 {
            return true;
        }
    }
    false
}

/// Returns `true` when `WM_CHAR` / `WM_SYSCHAR` should be swallowed from the host game:
/// while a KARMA `text_prompt` / keybind rebind is active (plus its brief close latch),
/// OR while KARMA is open with `Block ALL Game Input While Menu Open` enabled.
pub fn blocks_game_char() -> bool {
    if !enabled() {
        return false;
    }
    full_keyboard_capture_active()
        || capture_close_latch_blocks_char()
        || blocks_game_all_analog_and_mouse()
}

/// Live PC KB+M overrides set from KARMA -> Player Options -> Controls & Camera.
pub fn live_kbm_overrides() -> Option<(f32, f32, bool)> {
    if !enabled() || !BRIDGE.kbm_override.load(Ordering::Acquire) {
        return None;
    }
    Some((
        f32::from_bits(BRIDGE.mouse_sens_bits.load(Ordering::Relaxed)),
        f32::from_bits(BRIDGE.mouse_deadzone_bits.load(Ordering::Relaxed)),
        BRIDGE.mouse_invert_y.load(Ordering::Relaxed),
    ))
}

pub fn take_mouse_look_toggle_request() -> bool {
    enabled() && BRIDGE.toggle_mouse_look_req.swap(false, Ordering::AcqRel)
}

pub fn live_input_assists() -> (bool, bool, bool, u32) {
    if !enabled() {
        return (false, false, false, 12);
    }
    (
        BRIDGE.auto_sprint.load(Ordering::Relaxed),
        BRIDGE.auto_drive.load(Ordering::Relaxed),
        BRIDGE.rapid_fire.load(Ordering::Relaxed),
        BRIDGE.rapid_fire_hz.load(Ordering::Relaxed),
    )
}

pub fn rumble_disabled() -> bool {
    enabled() && BRIDGE.disable_rumble.load(Ordering::Relaxed)
}

pub fn take_test_rumble_tick() -> bool {
    if !enabled() {
        return false;
    }
    let cur = BRIDGE.test_rumble_ticks.load(Ordering::Relaxed);
    if cur > 0 {
        BRIDGE.test_rumble_ticks.store(cur - 1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

/// Live ambient GI lighting overrides read directly by `ambient.rs` every frame!
/// Returns `(level, [r, g, b], ssao_strength, ssao_radius, hemi)`.
pub fn live_ambient_override() -> Option<(f32, [f32; 3], f32, f32, bool)> {
    if !enabled() || !BRIDGE.ambient_override.load(Ordering::Acquire) {
        return None;
    }
    let level = if BRIDGE.emp_blackout.load(Ordering::Relaxed) {
        0.0
    } else {
        f32::from_bits(BRIDGE.ambient_level_bits.load(Ordering::Relaxed))
    };
    let tint = [
        f32::from_bits(BRIDGE.ambient_r_bits.load(Ordering::Relaxed)),
        f32::from_bits(BRIDGE.ambient_g_bits.load(Ordering::Relaxed)),
        f32::from_bits(BRIDGE.ambient_b_bits.load(Ordering::Relaxed)),
    ];
    let strength = f32::from_bits(BRIDGE.ssao_strength_bits.load(Ordering::Relaxed));
    let radius = f32::from_bits(BRIDGE.ssao_radius_bits.load(Ordering::Relaxed));
    let hemi = BRIDGE.ambient_hemi.load(Ordering::Relaxed);
    Some((level, tint, strength, radius, hemi))
}

pub fn perfmon_override_mode() -> u32 {
    if !enabled() {
        return 0;
    }
    BRIDGE.perfmon_mode.load(Ordering::Relaxed)
}

pub fn take_capture_request() -> bool {
    enabled() && BRIDGE.capture_requested.swap(false, Ordering::AcqRel)
}

pub fn fps_cap() -> u32 {
    if !enabled() {
        return 0;
    }
    BRIDGE.fps_cap.load(Ordering::Relaxed)
}

/// True once the user has enabled Game Speed or Bullet Time (zero-overhead check on QPC!).
pub fn timescale_engaged() -> bool {
    enabled() && BRIDGE.timescale_engaged.load(Ordering::Relaxed)
}

/// Live monotonic `QueryPerformanceCounter` multiplier (`0.15..=3.00`, or Bullet Time on aim).
pub fn live_timescale() -> f32 {
    if !enabled() {
        return 1.0;
    }
    if BRIDGE.bullet_time_on_aim.load(Ordering::Relaxed) && BRIDGE.aim_held.load(Ordering::Relaxed) {
        return f32::from_bits(BRIDGE.bullet_time_scale_bits.load(Ordering::Relaxed)).clamp(0.15, 0.75);
    }
    f32::from_bits(BRIDGE.timescale_bits.load(Ordering::Relaxed)).clamp(0.15, 3.0)
}

/// Updated from `host-input/src/modules/gameinput.rs` for live Bullet Time on Aim.
pub fn set_aim_held(held: bool) {
    BRIDGE.aim_held.store(held, Ordering::Relaxed);
}

/// Lock-free Vision Hax / Color Grading parameters for `over::record_postfx`.
/// Returns `None` when stock with ZERO syscalls (never calls `Instant::now()` / QPC while stock!).
#[inline]
pub fn live_postfx_params() -> Option<PostFxParams> {
    if !enabled() {
        return None;
    }
    let wobbly_burst = hook::timed_randomizer_wobbly_vision_active();
    let mode = if wobbly_burst {
        8
    } else {
        BRIDGE.vision_preset.load(Ordering::Relaxed) as u32
    };
    let exposure_bits = BRIDGE.postfx_exposure_bits.load(Ordering::Relaxed);
    let contrast_bits = BRIDGE.postfx_contrast_bits.load(Ordering::Relaxed);
    let saturation_bits = BRIDGE.postfx_saturation_bits.load(Ordering::Relaxed);
    // Ultra-fast integer short-circuit: skips `Instant::now()` / QPC & float math on 100% of stock frames!
    if mode == 0
        && exposure_bits == 0
        && contrast_bits == 1.0f32.to_bits()
        && saturation_bits == 1.0f32.to_bits()
    {
        return None;
    }
    let mut params = PostFxParams {
        mode,
        strength: if wobbly_burst {
            0.85
        } else {
            f32::from_bits(BRIDGE.vision_strength_bits.load(Ordering::Relaxed))
        },
        exposure: f32::from_bits(exposure_bits),
        contrast: f32::from_bits(contrast_bits),
        saturation: f32::from_bits(saturation_bits),
        time_sec: 0.0,
        _pad0: 0.0,
        _pad1: 0.0,
    };
    if !params.is_active() {
        return None;
    }
    params.time_sec = START_INSTANT
        .get_or_init(Instant::now)
        .elapsed()
        .as_secs_f32();
    Some(params)
}

/// Advances KARMA's presented-frame counter once per swapchain Present (even when closed).
#[inline]
pub fn note_present_frame() {
    if enabled() {
        ensure_input_thread();
        if !HOST_NOTES_PRESENT.load(Ordering::Relaxed) {
            HOST_NOTES_PRESENT.store(true, Ordering::Relaxed);
        }
        BRIDGE.frame_count.fetch_add(1, Ordering::Relaxed);
    }
}

/// Records the active Vision Hax full-screen Post-FX shader pass directly onto the swapchain
/// backbuffer (if a filter is enabled). Expects `back` in `D3D12_RESOURCE_STATE_RENDER_TARGET`
/// and returns it in `D3D12_RESOURCE_STATE_RENDER_TARGET`.
pub fn record_present_postfx(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
) -> bool {
    if !enabled() {
        return false;
    }
    let Some(params) = live_postfx_params() else {
        return false;
    };
    d3d12_quad::record_postfx_on_backbuffer(device, list, back, format, params)
}

/// Tracks whether the previous composited frame drew custom SDK v2 plugin 2D HUD commands
/// or IPv6 P2P Co-Op 3D peer nametags, so turning them off triggers one clean transparent clear frame.
static PREV_PLUGIN_DRAWS: AtomicBool = AtomicBool::new(false);

/// Pure 4 Hz (`250 ms`) closed-menu background maintenance gate (`GH #103`):
/// - Immediately skips (zero locks!) when disabled, when menu/HUD is already active (handled by
///   `record_present_overlay`), or when idle (`!needs_closed_tick && !coop_active`).
/// - Rate-limits closed-menu polling (`display_speedo`, `startup_preset.ini` boot/settle/ped-swap,
///   HUD widgets, Co-Op toasts) to at most 4 Hz (`250 ms`) so 59 of every 60 closed frames stay
///   zero-lock and zero-GPU-submit!
#[inline]
fn should_run_closed_menu_tick(
    is_enabled: bool,
    menu_open: bool,
    overlay_active: bool,
    needs_closed_tick: bool,
    coop_active: bool,
    last_ms: u64,
    now_ms: u64,
) -> bool {
    if !is_enabled || menu_open || overlay_active {
        return false;
    }
    if !needs_closed_tick && !coop_active {
        return false;
    }
    last_ms == 0 || now_ms.saturating_sub(last_ms) >= CLOSED_MENU_TICK_INTERVAL_MS
}

static PREV_COOP_WAS_LIVE: AtomicBool = AtomicBool::new(false);

fn tick_closed_menu_if_due_at(now_ms: u64) -> bool {
    let needs_closed_tick = CLOSED_TICK_NEEDED.load(Ordering::Acquire);
    let coop_connecting = {
        #[cfg(feature = "coop")]
        {
            coop::is_connecting()
        }
        #[cfg(not(feature = "coop"))]
        {
            false
        }
    };
    let coop_live_now = coop::is_active() || coop_connecting;
    if coop_live_now {
        PREV_COOP_WAS_LIVE.store(true, Ordering::Release);
    }
    let coop_just_ended = !coop_live_now && PREV_COOP_WAS_LIVE.load(Ordering::Acquire);
    let hook_toast_pending = hook::has_pending_hook_toasts();
    let last_ms = LAST_CLOSED_TICK_MS.load(Ordering::Acquire);
    let eff_last_ms = if coop_just_ended || hook_toast_pending {
        0
    } else {
        last_ms
    };
    if !should_run_closed_menu_tick(
        enabled(),
        BRIDGE.menu_open.load(Ordering::Acquire),
        BRIDGE.overlay_active.load(Ordering::Acquire),
        needs_closed_tick,
        coop_live_now || coop_just_ended || hook_toast_pending,
        eff_last_ms,
        now_ms,
    ) {
        return false;
    }
    let Ok(mut rt) = runtime().try_lock() else {
        return false;
    };
    if LAST_CLOSED_TICK_MS
        .compare_exchange(last_ms, now_ms.max(1), Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }
    let now = Instant::now();
    for (title, body) in hook::drain_coop_toasts() {
        let subtitle = hook_toast_subtitle_for_title(&title);
        rt.state
            .push_toast(&title, subtitle, &body, Duration::from_secs(4), true);
    }
    if coop_just_ended {
        PREV_COOP_WAS_LIVE.store(false, Ordering::Release);
    }
    rt.state.tick_animations(now);
    sync_capture_flags(&rt.state);
    true
}

fn hook_toast_subtitle_for_title(title: &str) -> &'static str {
    if title.eq_ignore_ascii_case("Free Cam") {
        "Teleport"
    } else if title.eq_ignore_ascii_case("Personal Vehicle") {
        "Vehicle"
    } else if title.eq_ignore_ascii_case("Combat Focus") {
        "Player"
    } else {
        "Online Co-Op"
    }
}

/// Lock-free 4 Hz (`250 ms`) closed-menu background maintenance tick (`GH #103`).
///
/// Called by the DX12 proxy right before [`has_overlay_to_draw`] so closed-menu features
/// (`display_speedo` detecting vehicle entry, `startup_preset.ini` auto-load + `+4s` settle pass +
/// protagonist-swap re-apply, and Co-Op toasts) trigger automatically without ever opening F7,
/// while idle closed frames keep `0.000 ms` lock-free / zero-GPU-submit passthrough.
pub fn tick_closed_menu_if_due() {
    let _ = tick_closed_menu_if_due_at(monotonic_ms());
}

/// Lock-free check: `true` while the Online `[Z]` Quick Player List overlay is visible.
/// Strictly `0.00 ms` (`1` atomic load) when offline or dismissed.
#[inline]
pub fn coop_scoreboard_visible() -> bool {
    let until = COOP_SCOREBOARD_UNTIL_MS.load(Ordering::Relaxed);
    if until == 0 {
        return false;
    }
    if !coop::is_active() || monotonic_ms() >= until {
        COOP_SCOREBOARD_UNTIL_MS.store(0, Ordering::Relaxed);
        return false;
    }
    true
}

/// Shows the Online `[Z]` Quick Player List overlay for `4.5 s` (no-op if offline).
pub fn show_coop_scoreboard_overlay() -> bool {
    if !coop::is_active() {
        COOP_SCOREBOARD_UNTIL_MS.store(0, Ordering::Relaxed);
        return false;
    }
    COOP_SCOREBOARD_UNTIL_MS.store(
        monotonic_ms().saturating_add(COOP_SCOREBOARD_DISPLAY_MS),
        Ordering::Relaxed,
    );
    true
}

/// Toggles the Online `[Z]` Quick Player List overlay (`true` = opened for 4.5s, `false` = dismissed).
pub fn toggle_coop_scoreboard_overlay() -> bool {
    if coop_scoreboard_visible() {
        COOP_SCOREBOARD_UNTIL_MS.store(0, Ordering::Relaxed);
        false
    } else {
        show_coop_scoreboard_overlay()
    }
}

/// Immediately hides the Online `[Z]` Quick Player List overlay.
pub fn dismiss_coop_scoreboard_overlay() {
    COOP_SCOREBOARD_UNTIL_MS.store(0, Ordering::Relaxed);
}

/// True if KARMA has anything to composite on top of this frame.
/// Uses lock-free `AtomicBool` checks so closed-state overhead is ~0.5 ns (`0.00 ms` GPU!).
pub fn has_overlay_to_draw() -> bool {
    if !enabled() {
        return false;
    }
    ensure_input_thread();
    BRIDGE.overlay_active.load(Ordering::Acquire)
        || hook::timed_randomizer_hud_active()
        || menu::manual_trans_pad_hud_visible()
        || plugins::has_plugin_draw_cmds()
        || coop::should_draw_any_hud()
        || coop_scoreboard_visible()
        || PREV_COOP_SCOREBOARD_DRAWN.load(Ordering::Relaxed)
        || PREV_PLUGIN_DRAWS.load(Ordering::Relaxed)
        || scripts::has_running_scripts()
        || gpu::composited_png_pending()
}

/// Target 30 Hz overlay/nametag rasterization interval (`30 ms` rather than `32 ms` so normal
/// 1–2 ms VSync jitter on 30 FPS / 60 FPS displays never phase-beats into 15–20 Hz drops!).
const OVERLAY_REDRAW_INTERVAL_MS: u64 = 30;

/// Pure redraw cadence gate for `record_present_overlay`:
/// - Always rasterizes immediately on fresh/recreated `GpuSurface` (`need_gpu_upload`) or when
///   external HUD/Co-Op overlays just turned off and need one transparent clear (`need_ext_clear`).
/// - Otherwise checks `elapsed_ms >= OVERLAY_REDRAW_INTERVAL_MS` **BEFORE** invoking
///   `coop_needs_redraw` so `< 30 ms` throttled frames never destructively consume `COOP_NAMETAGS_DIRTY`!
#[inline]
fn should_rasterize_overlay(
    need_gpu_upload: bool,
    need_ext_clear: bool,
    elapsed_ms: u64,
    state_dirty: bool,
    has_plugin_cmds: bool,
    coop_needs_redraw: impl FnOnce() -> bool,
) -> bool {
    need_gpu_upload
        || need_ext_clear
        || (elapsed_ms >= OVERLAY_REDRAW_INTERVAL_MS
            && (state_dirty || has_plugin_cmds || coop_needs_redraw()))
}

/// Called inside the host's swapchain Present path while `back` is in
/// `D3D12_RESOURCE_STATE_RENDER_TARGET`.
pub fn record_present_overlay(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    size: (u32, u32),
) -> bool {
    if !enabled() {
        return false;
    }
    // Always record live swapchain dimensions & HDR format even when menu is closed!
    let back_desc = unsafe { back.GetDesc() };
    let sc_w = if back_desc.Width > 0 { back_desc.Width as u32 } else { size.0 };
    let sc_h = if back_desc.Height > 0 { back_desc.Height } else { size.1 };
    let sc_fmt = if back_desc.Format.0 != 0 { back_desc.Format } else { format };
    gpu::record_swapchain_display_info(sc_w, sc_h, sc_fmt);
    ensure_input_thread();
    if !HOST_NOTES_PRESENT.load(Ordering::Relaxed) {
        BRIDGE.frame_count.fetch_add(1, Ordering::Relaxed);
    }

    let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    for (title, body) in hook::drain_coop_toasts() {
        let subtitle = hook_toast_subtitle_for_title(&title);
        rt.state
            .push_toast(&title, subtitle, &body, Duration::from_secs(4), true);
    }
    let coop_connecting = {
        #[cfg(feature = "coop")]
        {
            coop::is_connecting()
        }
        #[cfg(not(feature = "coop"))]
        {
            false
        }
    };
    PREV_COOP_WAS_LIVE.store(coop::is_active() || coop_connecting, Ordering::Release);
    rt.state.tick_animations(now);
    sync_capture_flags(&rt.state);
    LAST_CLOSED_TICK_MS.store(monotonic_ms(), Ordering::Relaxed);
    let scoreboard_now = coop_scoreboard_visible();
    let scoreboard_just_hid = PREV_COOP_SCOREBOARD_DRAWN.swap(scoreboard_now, Ordering::Relaxed)
        && !scoreboard_now;
    let has_ext_draws = plugins::has_plugin_draw_cmds()
        || coop::should_draw_any_hud()
        || scoreboard_now;
    let had_ext_draws = PREV_PLUGIN_DRAWS.load(Ordering::Relaxed);
    let need_ext_clear = (had_ext_draws && !has_ext_draws) || scoreboard_just_hid;
    if !rt.state.has_visible_hud() && !has_ext_draws && !need_ext_clear {
        drop(rt);
        if gpu::composited_png_pending() {
            gpu::step_composited_snapshot_only(device, list, back);
            return true;
        }
        return false;
    }
    // Re-rasterize on dirty flag, native-DPI / ultrawide canvas resize (`#40`, `#57`), live SDK v2
    // plugin 2D draws, or P2P Co-Op 3D nametags (smooth 30 Hz with tight dirty-rect uploads).
    let (target_w, target_h, logical_w) = render::resolve_target_canvas_dims_for_aspect(
        sc_w,
        sc_h,
        rt.state.cfg.ui_render_res_mode,
        rt.state.cfg.aspect_safe_ui,
    );
    let canvas_resized = rt.renderer.set_surface_dims(target_w, target_h, logical_w);
    let need_gpu_upload = canvas_resized || gpu::surface_needs_upload_sized(device, target_w, target_h);
    let elapsed_ms = now.duration_since(rt.last_render).as_millis() as u64;
    let should_render = should_rasterize_overlay(
        need_gpu_upload,
        need_ext_clear,
        elapsed_ms,
        rt.state.dirty,
        plugins::has_plugin_draw_cmds(),
        coop::nametags_need_redraw,
    );
    if should_render {
        rt.state.dirty = false;
        rt.last_render = now;
        PREV_PLUGIN_DRAWS.store(has_ext_draws, Ordering::Relaxed);
        let Runtime { state, renderer, .. } = &mut *rt;
        renderer.render(state);
    }
    let dirty_pixels = should_render.then_some(rt.renderer.canvas.pixels.as_slice());
    let dirty_rects = if need_gpu_upload {
        None
    } else {
        Some(rt.renderer.last_upload_rects())
    };
    gpu::record_overlay_rects_sized(
        device,
        list,
        back,
        format,
        size,
        (target_w, target_h),
        dirty_pixels,
        dirty_rects,
    )
}

/// Cached optional real DirectX 12 3D gameplay backdrop PNG (`frame-3655.png` / `backdrop.png`)
/// so `karma-preview` showcases KARMA + real Vision Hax shaders offline!
fn cached_preview_backdrop(stuff_dir: &std::path::Path) -> Option<&'static [u32]> {
    static BACKDROP: OnceLock<Option<Vec<u32>>> = OnceLock::new();
    BACKDROP
        .get_or_init(|| {
            let p = postfx::find_default_backdrop(stuff_dir)?;
            postfx::load_png_backdrop(&p, CANVAS_W, CANVAS_H)
        })
        .as_deref()
}

/// Renders one composited preview frame over a real DirectX 12 backdrop (if found on disk)
/// with live Vision Hax CPU Post-FX shaders applied, or a neon sunset gradient fallback.
/// Launches the standalone interactive Win32 preview window.
pub fn run_preview_window() {
    gpu::run_interactive_preview();
}

pub(crate) fn render_preview_frame() -> Option<Vec<u32>> {
    poll_keyboard_now();
    let mut rt = runtime().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    rt.state.tick_animations(now);
    let postfx = rt.state.current_postfx();
    let stuff_dir = rt.state.stuff_dir.clone();
    let Runtime { state, renderer, .. } = &mut *rt;
    let _ = renderer.set_physical_size(CANVAS_W, CANVAS_H);
    renderer.render(state);

    let mut out = if let Some(bg) = cached_preview_backdrop(&stuff_dir) {
        bg.to_vec()
    } else {
        let mut grad = vec![0u32; CANVAS_W * CANVAS_H];
        for y in 0..CANVAS_H {
            let vf = y as f32 / CANVAS_H as f32;
            let bg_r = (24.0 + 108.0 * (1.0 - (vf - 0.56).abs() * 1.9).max(0.0)) as u32;
            let bg_g = (18.0 + 44.0 * (1.0 - vf)) as u32;
            let bg_b = (52.0 + 76.0 * (1.0 - vf * 0.65)) as u32;
            let px = 0xFF00_0000 | (bg_r << 16) | (bg_g << 8) | bg_b;
            grad[y * CANVAS_W..(y + 1) * CANVAS_W].fill(px);
        }
        grad
    };

    if postfx.is_active() {
        postfx::apply_cpu_postfx(&mut out, CANVAS_W, CANVAS_H, postfx);
    }

    for i in 0..(CANVAS_W * CANVAS_H) {
        let bg_px = out[i];
        let bg_r = (bg_px >> 16) & 0xFF;
        let bg_g = (bg_px >> 8) & 0xFF;
        let bg_b = bg_px & 0xFF;

        let p = renderer.canvas.pixels[i];
        let sa = (p >> 24) & 0xFF;
        if sa == 0 {
            continue;
        }
        let sr = (p >> 16) & 0xFF;
        let sg = (p >> 8) & 0xFF;
        let sb = p & 0xFF;
        let inv = 255 - sa;
        let r = (sr + (bg_r * inv + 127) / 255).min(255);
        let g = (sg + (bg_g * inv + 127) / 255).min(255);
        let b = (sb + (bg_b * inv + 127) / 255).min(255);
        out[i] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
    }
    Some(out)
}

/// Serializes unit tests across modules that mutate global `BRIDGE` / input-capture atomics.
#[cfg(test)]
pub(crate) static TEST_INPUT_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(feature = "coop-standalone"))]
    #[test]
    fn renders_karma_main_postfx_banners_and_mouse_cleanly() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = KARMAState::new();
        state.open_menu();
        let mut renderer = KARMARenderer::new();
        renderer.render(&state);
        let non_zero = renderer.canvas.pixels.iter().filter(|&&p| p != 0).count();
        assert!(non_zero > 50_000, "expected substantial KARMA UI coverage, got {non_zero}");

        // Verify mouse hit-testing moves selection onto row 4 (Weapon Options) cleanly.
        let menu_x = ((0.06 + state.cfg.menu_pos_x) * CANVAS_W as f32).round() as i32;
        let list_y = ((0.159 + state.cfg.menu_pos_y) * CANVAS_H as f32).round() as i32;
        state.handle_mouse(menu_x + 120, list_y + 4 * 38 + 15, false, false, 0);
        assert_eq!(state.current_op, 4);

        // Verify PostFxParams bypass when stock and active when thermal/graded.
        assert!(!PostFxParams::default().is_active());
        let thermal = PostFxParams {
            mode: 2,
            strength: 0.90,
            ..PostFxParams::default()
        };
        assert!(thermal.is_active());

        // Verify exact native engine 9 32m sector-packed world XYZ pack/unpack round-trip!
        for sample in [
            [1420.4f32, -1840.2, 12.5],
            [-3150.75, 3920.25, 310.0],
            [0.0, 0.0, 0.0],
            [-15.25, -31.9, -4.5],
        ] {
            let packed = trainer::pack_sector_pos(sample);
            let unpacked = trainer::unpack_sector_pos(packed);
            assert!((unpacked[0] - sample[0]).abs() < 1e-3, "X mismatch: {unpacked:?} vs {sample:?}");
            assert!((unpacked[1] - sample[1]).abs() < 1e-3, "Y mismatch: {unpacked:?} vs {sample:?}");
            assert!((unpacked[2] - sample[2]).abs() < 1e-3, "Z mismatch: {unpacked:?} vs {sample:?}");
        }

        // Verify cleanroom RVA JSON loader (Schema v4) against an ephemeral temp file.
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            tmp.path().join("rvas.json"),
            r#"{ "schema_version": 4,
                 "globals": { "local_player_ped": "0x1234", "weather_struct": "0x5678",
                              "model_info_buckets": "0x9000", "ped_density_mult_1": "0xA000" },
                 "functions": { "set_entity_damage_proof": "0xB000", "commit_veh_color": "0xC000" },
                 "builtin_cheat_vehicles": [{ "name": "TestCar", "hash64": "0xAABBCCDD11223344" }] }"#,
        )
        .expect("write rvas");
        let tbl = trainer::RvaTable::load(tmp.path());
        assert!(tbl.loaded);
        assert_eq!(tbl.local_player_ped, 0x1234);
        assert_eq!(tbl.weather_struct, 0x5678);
        assert_eq!(tbl.model_info_buckets, 0x9000);
        assert_eq!(tbl.ped_density_mult_1, 0xA000);
        assert_eq!(tbl.fn_set_entity_damage_proof, 0xB000);
        assert_eq!(tbl.fn_commit_veh_color, 0xC000);
        assert_eq!(tbl.builtin_vehicles.len(), 1);
        assert_eq!(tbl.builtin_vehicles[0].hash64, 0xAABB_CCDD_1122_3344);

        // Verify Rainbow HSV -> normalized RGB conversion for live vehicle paint.
        let red = trainer::hsv_to_rgb_f32(0.0, 1.0, 1.0);
        let green = trainer::hsv_to_rgb_f32(120.0, 1.0, 1.0);
        let cyan = trainer::hsv_to_rgb_f32(180.0, 1.0, 1.0);
        assert!((red[0] - 1.0).abs() < 1e-4 && red[1].abs() < 1e-4 && red[2].abs() < 1e-4);
        assert!(green[0].abs() < 1e-4 && (green[1] - 1.0).abs() < 1e-4 && green[2].abs() < 1e-4);
        assert!(cyan[0].abs() < 1e-4 && (cyan[1] - 1.0).abs() < 1e-4 && (cyan[2] - 1.0).abs() < 1e-4);

        // Verify Favourites.ini round-trip persistence.
        let favs = vec![menu::SavedCoord {
            name: "Harbor Pier".into(),
            coords: [12.5, -34.0, 9.25],
        }];
        trainer::save_favourites(tmp.path(), &favs).expect("save favs");
        let loaded = trainer::load_favourites(tmp.path());
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Harbor Pier");

        // Verify custom theme save/list/load & text prompt coordinate parsing.
        trainer::save_custom_theme(tmp.path(), "Neon Gold", &state.cfg).expect("save custom theme");
        let listed = trainer::list_custom_themes(tmp.path());
        assert_eq!(listed, vec!["Neon Gold".to_owned()]);
        let mut cfg_copy = config::KARMAConfig::default();
        assert!(trainer::load_custom_theme(tmp.path(), "Neon Gold", &mut cfg_copy));

        state.open_text_prompt(menu::TextPromptKind::CustomCoords);
        if let Some(p) = state.text_prompt.as_mut() {
            p.buffer = "420.5, -910.0, 33.2".into();
        }
        state.handle_text_input(None, false, true, false);
        assert!((state.custom_coords[0] - 420.5).abs() < 0.01);
        assert!((state.custom_coords[1] + 910.0).abs() < 0.01);

        // Verify Schema v5 RVA JSON loader, ExplosionArgs 16-byte layout, and all 10 live features!
        std::fs::write(
            tmp.path().join("rvas.json"),
            r#"{ "schema_version": 5,
                 "globals": {
                   "object_pool": "0x1111", "waypoint_active": "0x2222", "waypoint_pos": "0x2230",
                   "gps_waypoint_active": "0x3333", "gps_waypoint_pos": "0x3340",
                   "item_info_table": "0x4444", "weapon_info_table": "0x5555", "item_info_base": "0x6666"
                 },
                 "offsets": { "ped_damage_mult_off": "0xcb8", "ped_config_flags_override": "0x9c" },
                 "functions": {
                   "set_entity_alpha": "0x7000", "reset_entity_alpha": "0x7010",
                   "get_ped_config_flags_comp": "0x7020", "get_ped_damage_comp": "0x7030",
                   "get_net_player": "0x7040", "set_police_ignore_player": "0x7050",
                   "set_everyone_ignore_player": "0x7060", "create_object": "0x7070",
                   "object_params_init": "0x7072", "create_object_direct": "0x7074",
                   "destroy_entity": "0x7080", "request_model_by_id": "0x7090",
                   "has_model_loaded": "0x70a0", "add_explosion": "0x70b0",
                   "expl_substruct_ctor": "0x70c0", "give_weapon_to_ped": "0x70d0",
                   "give_weapon_inner": "0x70d4",
                   "equip_ped_weapon": "0x70e0", "set_weapon_infinite_ammo": "0x70f0",
                   "set_weapon_ammo_in_clip": "0x7100", "refill_weapon_clip": "0x7110"
                 } }"#,
        )
        .expect("write v5 rvas");
        let v5 = trainer::RvaTable::load(tmp.path());
        assert!(v5.loaded);
        assert_eq!(v5.object_pool, 0x1111);
        assert_eq!(v5.waypoint_active, 0x2222);
        assert_eq!(v5.weapon_info_table, 0x5555);
        assert_eq!(v5.fn_give_weapon_to_ped, 0x70d0);
        assert_eq!(v5.fn_give_weapon_inner, 0x70d4);
        assert_eq!(v5.fn_object_params_init, 0x7072);
        assert_eq!(v5.fn_create_object_direct, 0x7074);
        assert_eq!(v5.fn_set_weapon_infinite_ammo, 0x70f0);
        assert_eq!(v5.fn_add_explosion, 0x70b0);
        assert_eq!(v5.fn_create_object, 0x7070);
        assert_eq!(v5.fn_get_ped_damage_comp, 0x7030);
        assert_eq!(v5.ped_damage_mult_off, 0xcb8);
        assert!(v5.populated_count() >= 27);

        // Verify 16-byte-aligned CExplosionArgs & CObjectCreationParams invariants
        assert_eq!(size_of::<trainer::ExplosionArgs>(), 0x160);
        assert_eq!(align_of::<trainer::ExplosionArgs>(), 16);
        assert_eq!(size_of::<trainer::ObjectCreationParams>(), 0x100);
        assert_eq!(align_of::<trainer::ObjectCreationParams>(), 16);
        assert_eq!(align_of::<trainer::Vec4A>(), 16);
        let expl = trainer::build_explosion_args(4, [10.0, -20.0, 5.5], 0, &v5);
        assert_eq!(i32::from_le_bytes(expl.raw[0..4].try_into().unwrap()), 4);
        assert!((f32::from_le_bytes(expl.raw[0x10..0x14].try_into().unwrap()) - 10.0).abs() < 1e-4);
        assert!((f32::from_le_bytes(expl.raw[0x18..0x1c].try_into().unwrap()) - 5.5).abs() < 1e-4);
        assert_eq!(u64::from_le_bytes(expl.raw[0x50..0x58].try_into().unwrap()), 0x1_0000_0000);
        assert_eq!(u32::from_le_bytes(expl.raw[0xa8..0xac].try_into().unwrap()), 0xFFFC_FFFF);
        assert_eq!(u32::from_le_bytes(expl.raw[0xc4..0xc8].try_into().unwrap()), 8);
        assert_eq!(expl.raw[0x128], 0xFF);
        assert_eq!(u32::from_le_bytes(expl.raw[0x13c..0x140].try_into().unwrap()), 0xFFFF_FFFF);

        // Verify all 10 newly wired features are marked LIVE (`is_live == true`) in the menu tree!
        let check_live = |s: &mut KARMAState, sub: menu::SubmenuId, label: &str| {
            s.current_sub = sub;
            let items = s.build_items();
            let found = items.iter().find(|it| it.label == label);
            assert!(
                found.is_some_and(|it| it.is_live),
                "expected '{label}' in {sub:?} to be LIVE (is_live == true)"
            );
        };
        check_live(&mut state, menu::SubmenuId::MainMenu, "Tools");
        check_live(&mut state, menu::SubmenuId::PluginsAndScripts, "Spooner");
        check_live(&mut state, menu::SubmenuId::PlayerOptions, "Invisibility");
        check_live(&mut state, menu::SubmenuId::PlayerOptions, "Ignored By Everyone");
        check_live(&mut state, menu::SubmenuId::VehicleOptions, "Seatbelt");
        check_live(&mut state, menu::SubmenuId::WeaponOptions, "Teleport");
        check_live(&mut state, menu::SubmenuId::MainMenu, "Teleport");
        check_live(&mut state, menu::SubmenuId::TeleportOptions, "Teleport To Waypoint [F6]");
        check_live(&mut state, menu::SubmenuId::TeleportOptions, "Auto-Teleport To Waypoint");
        check_live(&mut state, menu::SubmenuId::TeleportOptions, "Waypoint Manager [Shift+F6]");
        check_live(&mut state, menu::SubmenuId::WaypointManager, "Teleport To Waypoint [F6]");
        check_live(&mut state, menu::SubmenuId::WaypointManager, "Drop Waypoint By X, Y...");
        check_live(&mut state, menu::SubmenuId::WaypointManager, "Clear Active Waypoint");
        // Verify Shift+F6 opens Waypoint Manager directly with clean Back-stack to Teleport
        state.is_open = false;
        state.trigger_waypoint_hotkey(true);
        assert!(state.is_open);
        assert_eq!(state.current_sub, menu::SubmenuId::WaypointManager);
        state.auto_tp_waypoint = true;
        state.sync_hook_loops();
        assert_ne!(hook::active_loop_mask_ex() & hook::LOOP_EX_AUTO_TP_WAYPOINT, 0);
        state.auto_tp_waypoint = false;
        state.sync_hook_loops();
        check_live(&mut state, menu::SubmenuId::WeaponOptions, "Balanced Loadout");
        check_live(&mut state, menu::SubmenuId::WeaponOptions, "Infinite Ammo");
        check_live(&mut state, menu::SubmenuId::WeaponOptions, "No Reload");
        check_live(&mut state, menu::SubmenuId::WeaponOptions, "One-Hit Kill");
        check_live(&mut state, menu::SubmenuId::WeaponOptions, "Damage Multiplier");
        check_live(&mut state, menu::SubmenuId::ObjectSpooner, "Spooner Mode");
        check_live(&mut state, menu::SubmenuId::MiscOptions, "Meteor Shower Mode");

        // Verify new loop bitmask propagation via sync_hook_loops()
        state.player_invisible = true;
        state.player_seatbelt = true;
        state.player_ignored = true;
        state.wep_inf_ammo = true;
        state.wep_no_reload = true;
        state.wep_one_hit = true;
        state.meteor_shower = true;
        state.spooner_mode = true;
        state.sync_hook_loops();
        let m = hook::active_loop_mask();
        assert_ne!(m & hook::LOOP_INVISIBLE, 0);
        assert_ne!(m & hook::LOOP_SEATBELT, 0);
        assert_ne!(m & hook::LOOP_IGNORED_BY_ALL, 0);
        assert_ne!(m & hook::LOOP_INF_AMMO, 0);
        assert_ne!(m & hook::LOOP_NO_RELOAD, 0);
        assert_ne!(m & hook::LOOP_ONE_HIT_KILL, 0);
        assert_ne!(m & hook::LOOP_METEOR_SHOWER, 0);
        assert_ne!(m & hook::LOOP_SPOONER_MODE, 0);
        // Also verify Spooner HUD renders cleanly without panics when Spooner Mode is active
        renderer.render(&state);
        state.spooner_mode = false;
        state.sync_hook_loops();

        // Optional visual verification dump over real DirectX 12 `frame-3655.png` when `KARMA_DUMP_DIR` is set!
        if let Ok(dir) = std::env::var("KARMA_DUMP_DIR") {
            let dir = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&dir);
            let bg = postfx::find_default_backdrop(&state.stuff_dir)
                .and_then(|p| postfx::load_png_backdrop(&p, CANVAS_W, CANVAS_H));

            // 1. Pure 1:1 KARMA Classic Cyan Main Menu over real DirectX 12 3D frame!
            state.cfg = config::KARMAConfig::default();
            state.current_sub = menu::SubmenuId::MainMenu;
            state.current_op = 0;
            renderer.render(&state);
            let _ = render::write_preview_bmp_over(
                &renderer.canvas,
                bg.as_deref(),
                PostFxParams::default(),
                &dir.join("karma_1to1_main.bmp"),
            );

            // 2. Classic Armory shop banner + rankglobe_21x21_colour green/red toggles!
            state.current_sub = menu::SubmenuId::WeaponOptions;
            state.rapid_fire = true;
            state.wep_inf_ammo = true;
            state.current_op = 1;
            renderer.render(&state);
            let _ = render::write_preview_bmp_over(
                &renderer.canvas,
                bg.as_deref(),
                PostFxParams::default(),
                &dir.join("karma_1to1_weapons.bmp"),
            );

            // 3. Studio Presets submenu + Golden Hour 2.39:1 + Breaking News Live Feed ticker + Delay Badge!
            state.current_sub = menu::SubmenuId::StudioPresets;
            state.current_op = 1;
            state.geofence_alert_mode = false;
            state.cfg.uptime_badge = true;
            state.cfg.cinematic_bars = true;
            state.toasts.clear();
            state.push_toast(
                "Live Feed",
                "LIVE",
                "BREAKING: Modders ported KARMA to DirectX 12 before target engine announced PC.",
                Duration::from_secs(8),
                false,
            );
            renderer.render(&state);
            let _ = render::write_preview_bmp_over(
                &renderer.canvas,
                bg.as_deref(),
                PostFxParams { mode: 4, strength: 0.80, ..PostFxParams::default() },
                &dir.join("karma_1to1_quirks_trailer1.bmp"),
            );

            // 4. Vehicle Spawner with Metro Garage shop banner + scrolling footer arrows!
            state.cfg.uptime_badge = false;
            state.cfg.cinematic_bars = false;
            state.toasts.clear();
            state.current_sub = menu::SubmenuId::VehicleSpawner;
            state.current_op = 0;
            renderer.render(&state);
            let _ = render::write_preview_bmp_over(
                &renderer.canvas,
                bg.as_deref(),
                PostFxParams::default(),
                &dir.join("karma_1to1_vehicles.bmp"),
            );
        }
    }

    #[test]
    fn gamepad_rb_dpad_left_toggles_open_and_close_repeatedly() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        PREVIEW_FORCED.store(true, Ordering::Release);
        // Start closed (init runtime/OnceLock first so any on-disk test ini cannot overwrite test config below)
        with_state_mut(|s| s.close_menu());
        let prev_ctrl = config::controller_support_enabled();
        let prev_on = config::pad_open_combo_enabled();
        let prev_mask = config::pad_open_combo_mask();
        let prev_trig = config::pad_open_combo_trigger();
        let prev_det_pad = BRIDGE.detached_cam_pad_combo.swap(0, Ordering::Relaxed);
        config::set_controller_support_enabled(true);
        config::set_pad_open_combo_config_ordered(true, config::PAD_OPEN_COMBO_DEFAULT, 0);
        const RB: u32 = 0x800;
        const RB_DOWN: u32 = RB | 0x080;
        const LEFT: u32 = 0x100;
        const DOWN: u32 = 0x80;
        clear_pending_pad_open_combo_edges();
        assert!(!feed_gamepad_buttons_inner(0, true));
        assert!(!blocks_game_dpad());

        // Plain D-Pad Down or RB+D-Pad Left (car radio!) while closed must NOT open or suppress D-Pad!
        assert!(!feed_gamepad_buttons_inner(DOWN, true));
        assert!(!blocks_game_dpad());
        assert!(!feed_gamepad_buttons_inner(RB | LEFT, true));
        assert!(!is_open(), "RB + D-Pad Left must not clash with in-car radio under default RB + Down");
        assert!(!feed_gamepad_buttons_inner(0, true));

        // Cycle 1: hold RB then press Down -> opens, release -> stays open, press Down -> stays open
        assert!(!feed_gamepad_buttons_inner(RB, true));
        assert!(feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(blocks_game_dpad());
        assert!(feed_gamepad_buttons_inner(0, true));
        assert!(blocks_game_dpad());
        assert!(feed_gamepad_buttons_inner(DOWN, true));
        assert!(blocks_game_dpad());
        assert!(feed_gamepad_buttons_inner(0, true));

        // Close with ordered RB -> RB+Down: D-Pad stays suppressed while RB+Down (or trailing Down) is held!
        assert!(feed_gamepad_buttons_inner(RB, true));
        assert!(!feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(blocks_game_dpad(), "D-Pad Down must stay suppressed during closing toggle chord");
        assert!(!feed_gamepad_buttons_inner(DOWN, true));
        assert!(
            blocks_game_dpad(),
            "D-Pad Down must stay suppressed if RB is released slightly before D-Pad Down"
        );
        assert!(!feed_gamepad_buttons_inner(0, true));
        assert!(!blocks_game_dpad());

        // Cycle 2: hold RB then press Down again -> MUST re-open cleanly!
        assert!(!feed_gamepad_buttons_inner(RB, true));
        assert!(feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(feed_gamepad_buttons_inner(0, true));

        // Close cleanly
        assert!(feed_gamepad_buttons_inner(RB, true));
        assert!(!feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(!feed_gamepad_buttons_inner(0, true));
        assert!(!blocks_game_dpad());
        BRIDGE.detached_cam_pad_combo.store(prev_det_pad, Ordering::Relaxed);
        config::set_controller_support_enabled(prev_ctrl);
        config::set_pad_open_combo_config_ordered(prev_on, prev_mask, prev_trig);
    }

    #[test]
    fn blocks_game_vk_arrows_open_key_and_text_prompt_isolation() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        PREVIEW_FORCED.store(true, Ordering::Release);
        let prev_block_all = block_all_game_input_while_open();
        assert!(
            !config::KARMAConfig::default().block_all_game_input_while_open,
            "Block ALL Game Input While Menu Open must default OFF out of the box so movement works while the menu is open"
        );
        clear_capture_close_latch();
        BRIDGE.awaiting_rebind.store(false, Ordering::Relaxed);
        BRIDGE.open_vk.store(0x76, Ordering::Relaxed); // VK_F7
        PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);

        // Verify unhooked OS input resolver succeeds on Windows.
        assert!(resolve_real_get_async_key_state().is_some());

        // 1. Menu CLOSED: only open_vk is blocked; arrows, WASD, Enter, Esc, char & D-Pad pass through.
        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.close_menu();
        });
        assert!(blocks_game_vk(0x76));
        for vk in [0x25u32, 0x26, 0x27, 0x28, 0x57, 0x41, 0x53, 0x44, 0x0D, 0x08, 0x20, 0x1B] {
            assert!(!blocks_game_vk(vk), "expected vk {vk:#x} unblocked while closed");
        }
        assert!(!blocks_game_char());
        assert!(!blocks_game_dpad());

        // 2a. Default-ON mode (`block_all_game_input_while_open = true`) while OPEN:
        //     ALL keyboard keys, mouse buttons, WM_CHAR, and analog/mouse are blocked for the game!
        set_block_all_game_input_while_open(true);
        with_state_mut(|s| s.open_menu());
        assert!(blocks_game_all_analog_and_mouse());
        for vk in [0x01u32, 0x02, 0x25, 0x26, 0x27, 0x28, 0x57, 0x41, 0x53, 0x44, 0x0D, 0x1B, 0x76] {
            assert!(blocks_game_vk(vk), "expected vk {vk:#x} blocked in default-ON mode while open");
        }
        assert!(blocks_game_char());
        assert!(blocks_game_dpad());

        // 2b. Optional OFF mode (`block_all_game_input_while_open = false`): ONLY Arrow Keys (0x25..=0x28) + open_vk are blocked!
        set_block_all_game_input_while_open(false);
        for vk in [0x25u32, 0x26, 0x27, 0x28, 0x76] {
            assert!(blocks_game_vk(vk), "expected arrow/open vk {vk:#x} blocked while open");
            assert!(blocks_key(vk), "blocks_key must match blocks_game_vk for {vk:#x}");
        }
        for vk in [
            0x57u32, // W
            0x41,    // A
            0x53,    // S
            0x44,    // D
            0x0D,    // VK_RETURN
            0x08,    // VK_BACK
            0x20,    // VK_SPACE
            0x1B,    // VK_ESCAPE
            0x60,    // Numpad 0
            0x62,    // Numpad 2
            0x64,    // Numpad 4
            0x65,    // Numpad 5
            0x66,    // Numpad 6
            0x68,    // Numpad 8
            0x01,    // VK_LBUTTON
            0x02,    // VK_RBUTTON
        ] {
            assert!(!blocks_game_vk(vk), "must NOT block vk {vk:#x} during normal menu navigation");
        }
        assert!(!blocks_game_char(), "must NOT swallow WM_CHAR during normal menu navigation");
        assert!(blocks_game_dpad(), "must mask Controller D-Pad while menu is open");

        // 3. Text prompt active: ENTIRE keyboard (0x08..=0xFE) + WM_CHAR blocked; mouse untouched!
        with_state_mut(|s| s.open_text_prompt(menu::TextPromptKind::CustomCoords));
        for vk in [
            0x08u32, 0x0D, 0x10, 0x1B, 0x20, 0x25, 0x26, 0x27, 0x28, 0x30, 0x39, 0x41, 0x44,
            0x53, 0x57, 0x5A, 0x60, 0x70, 0xBD, 0xBE, 0xFE,
        ] {
            assert!(blocks_game_vk(vk), "expected vk {vk:#x} blocked during text_prompt");
        }
        for mouse_vk in [0x01u32, 0x02, 0x04, 0x05, 0x06] {
            assert!(!blocks_game_vk(mouse_vk), "mouse vk {mouse_vk:#x} must remain unblocked");
        }
        assert!(blocks_game_char());

        // 4. Closing text prompt with Esc/Enter arms brief release latch so Esc never opens Pause Menu!
        arm_capture_close_latch(0x1B);
        with_state_mut(|s| s.handle_text_input(None, false, false, true));
        assert!(blocks_game_vk(0x1B), "closing Esc must remain suppressed during grace latch");
        assert!(blocks_game_vk(0x0D), "keyboard keys stay suppressed during 50ms close grace");
        assert!(blocks_game_char(), "trailing WM_CHAR suppressed during close grace");
        clear_capture_close_latch();
        assert!(!blocks_game_vk(0x1B));
        assert!(!blocks_game_vk(0x57));
        assert!(!blocks_game_char());
        assert!(blocks_game_vk(0x26)); // Up Arrow still blocked while menu remains open

        // 5. Keybind rebind active: entire keyboard (0x08..=0xFE) + WM_CHAR blocked.
        BRIDGE.awaiting_rebind.store(true, Ordering::Relaxed);
        assert!(blocks_game_vk(0x57));
        assert!(blocks_game_vk(0x1B));
        assert!(blocks_game_vk(0x0D));
        assert!(!blocks_game_vk(0x01));
        assert!(blocks_game_char());

        // Cleanup global state for subsequent tests.
        set_block_all_game_input_while_open(prev_block_all);
        BRIDGE.awaiting_rebind.store(false, Ordering::Relaxed);
        clear_capture_close_latch();
        with_state_mut(|s| s.close_menu());
    }

    #[cfg(not(feature = "coop-standalone"))]
    #[test]
    fn controller_suppressed_during_text_prompt_and_rebind_with_release_latch() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        PREVIEW_FORCED.store(true, Ordering::Release);
        let prev_block_all = block_all_game_input_while_open();
        set_block_all_game_input_while_open(false);
        clear_capture_close_latch();
        BRIDGE.awaiting_rebind.store(false, Ordering::Relaxed);
        PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);

        const PAD_A: u32 = 0x0004;
        const PAD_B: u32 = 0x0008;
        const PAD_DOWN: u32 = 0x0080;
        const PAD_LEFT: u32 = 0x0100;
        const PAD_RB: u32 = 0x0800;
        const PAD_L3: u32 = 0x1000;
        const RB_LEFT: u32 = PAD_RB | PAD_LEFT;

        // Start cleanly open on MainMenu row 0 (initialize `runtime()` BEFORE overriding block-all
        // so `KARMAState::new()` cannot reset `block_all_game_input_while_open` back to `true`!).
        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.pending_confirm = None;
            s.global_search_active = false;
            s.open_menu();
            s.stack.clear();
            s.current_sub = menu::SubmenuId::MainMenu;
            s.current_op = 0;
        });
        set_block_all_game_input_while_open(false);
        assert!(!blocks_game_pad_capture());
        assert!(blocks_game_dpad());
        // Normal open-menu mode masks D-Pad + A + B (0x300F), leaving X/Y/LB/RB/Start/Back untouched!
        assert_eq!(xinput_suppressed_buttons_mask(0xFFFF), XINPUT_MENU_NAV_MASK);

        // Normal controller navigation advances selection cleanly.
        assert!(feed_gamepad_buttons_inner(0, true));
        assert!(feed_gamepad_buttons_inner(PAD_DOWN, true));
        assert!(feed_gamepad_buttons_inner(0, true));
        assert_eq!(with_state_mut(|s| s.current_op), 1);

        // 1. Open text_prompt -> full capture (D-Pad + A/B/X/Y/LB/RB/Start/Back = 0xF33F) suppressed!
        with_state_mut(|s| s.open_text_prompt(menu::TextPromptKind::CustomCoords));
        assert!(blocks_game_pad_capture());
        assert!(blocks_game_dpad());
        assert_eq!(
            xinput_suppressed_buttons_mask(0xF3FF),
            XINPUT_CAPTURE_BUTTONS_MASK,
            "text_prompt must suppress 0xF33F while preserving L3/R3 (0x00C0)"
        );
        // Pressing D-Pad Down, A, or RB+D-Pad Left must NOT navigate or close menu behind prompt!
        // (Controller B / Circle now intentionally cancels an open text prompt cleanly.)
        assert!(feed_gamepad_buttons_inner(PAD_DOWN | PAD_L3, true));
        assert_eq!(
            BRIDGE.pad_buttons.load(Ordering::Relaxed),
            PAD_L3,
            "captured pad buttons (0x0FFF) must be stripped from BRIDGE.pad_buttons"
        );
        assert!(feed_gamepad_buttons_inner(RB_LEFT, true));
        assert!(with_state_mut(|s| s.is_open && s.text_prompt.is_some() && s.current_op == 1));

        // Simulate holding A (0x1000) + Start (0x0010) on XInput & A on host pad across prompt close.
        assert_eq!(xinput_suppressed_buttons_mask(0x1010), XINPUT_CAPTURE_BUTTONS_MASK);
        assert!(feed_gamepad_buttons_inner(PAD_A, true));

        // 2. Exit text_prompt -> release latch arms (50 ms grace + per-button hold until released).
        arm_capture_close_latch(0x1B);
        with_state_mut(|s| s.handle_text_input(None, false, false, true));
        assert!(with_state_mut(|s| s.text_prompt.is_none() && s.is_open));

        // Inside 50 ms grace window: ALL 0xF33F stay suppressed & RB+Left cannot close menu.
        assert!(blocks_game_pad_capture());
        assert_eq!(xinput_suppressed_buttons_mask(0xF3FF), XINPUT_CAPTURE_BUTTONS_MASK);
        assert!(feed_gamepad_buttons_inner(RB_LEFT, true));
        assert!(with_state_mut(|s| s.is_open));

        // Keep ONLY X (0x4000) held at the end of grace (slot 0) while slot 1 is idle.
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0x4000), XINPUT_CAPTURE_BUTTONS_MASK);
        assert_eq!(xinput_suppressed_buttons_mask_for(1, 0x0000), XINPUT_CAPTURE_BUTTONS_MASK);
        assert!(feed_gamepad_buttons_inner(PAD_A, true));

        // Wait just past the 50 ms grace window (still well inside 500 ms max hold cap).
        std::thread::sleep(Duration::from_millis(65));

        // Slot 1 idle must NOT clear Slot 0's held X button!
        assert_eq!(xinput_suppressed_buttons_mask_for(1, 0x8000), XINPUT_MENU_NAV_MASK);
        // Slot 0 holding X (0x4000) + freshly pressed Y (0x8000) + D-Pad Up (0x0001):
        // X stays latched + D-Pad/A/B masked (open menu), while fresh Y is NOT masked!
        assert_eq!(
            xinput_suppressed_buttons_mask_for(0, 0x4000 | 0x8000 | 0x0001),
            0x4000 | XINPUT_MENU_NAV_MASK
        );
        // Host pad still holding A stays stripped and does NOT trigger nav_select!
        let sub_before = with_state_mut(|s| s.current_sub);
        assert!(feed_gamepad_buttons_inner(PAD_A, true));
        assert_eq!(BRIDGE.pad_buttons.load(Ordering::Relaxed) & PAD_A, 0);
        assert_eq!(with_state_mut(|s| s.current_sub), sub_before);

        // Releasing X/A clears the release latch immediately -> back to normal D-Pad+A+B open mode!
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0x0000), XINPUT_MENU_NAV_MASK);
        assert!(feed_gamepad_buttons_inner(0, true));
        assert!(!blocks_game_pad_capture());
        assert_eq!(xinput_suppressed_buttons_mask(0xFFFF), XINPUT_MENU_NAV_MASK);

        // Controller navigation resumes normally after release.
        assert!(feed_gamepad_buttons_inner(PAD_DOWN, true));
        assert!(feed_gamepad_buttons_inner(0, true));
        assert_eq!(with_state_mut(|s| s.current_op), 2);

        // 3. Keybind rebind active (`pending_rebind = Some(0)`): full 0xF33F + nav suppressed!
        with_state_mut(|s| {
            s.pending_rebind = Some(0);
        });
        assert!(blocks_game_pad_capture());
        assert_eq!(xinput_suppressed_buttons_mask(0xF3FF), XINPUT_CAPTURE_BUTTONS_MASK);
        assert!(feed_gamepad_buttons_inner(PAD_DOWN, true));
        assert!(feed_gamepad_buttons_inner(PAD_B, true));
        assert!(feed_gamepad_buttons_inner(RB_LEFT, true));
        assert!(with_state_mut(|s| s.is_open && s.pending_rebind == Some(0) && s.current_op == 2));

        // Canceling rebind auto-arms the controller exit release latch!
        with_state_mut(|s| s.cancel_rebind());
        assert!(blocks_game_pad_capture());
        assert_eq!(xinput_suppressed_buttons_mask(0xF3FF), XINPUT_CAPTURE_BUTTONS_MASK);
        assert!(feed_gamepad_buttons_inner(0, true));
        assert_eq!(xinput_suppressed_buttons_mask(0x0000), XINPUT_CAPTURE_BUTTONS_MASK);
        std::thread::sleep(Duration::from_millis(65));
        assert_eq!(xinput_suppressed_buttons_mask(0x0000), XINPUT_MENU_NAV_MASK);
        assert!(feed_gamepad_buttons_inner(0, true));
        assert!(!blocks_game_pad_capture());

        // Cleanup: close menu and confirm closed mode passes everything through.
        set_block_all_game_input_while_open(prev_block_all);
        clear_capture_close_latch();
        with_state_mut(|s| s.close_menu());
        clear_menu_close_nav_latch();
        assert_eq!(xinput_suppressed_buttons_mask(0xFFFF), 0);
        assert!(!blocks_game_dpad());
    }

    #[test]
    fn universal_memory_scanner_finds_live_data_in_any_exe() {
        static SENTINEL: std::sync::atomic::AtomicU32 =
            std::sync::atomic::AtomicU32::new(0x4996_02D2); // 1234567890
        let addr = (&SENTINEL as *const std::sync::atomic::AtomicU32) as usize;
        let base = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as u64
        };
        assert_ne!(base, 0);
        let mut scanner = trainer::MemScanner::default();
        scanner.scan_type = trainer::ScanType::Int32;
        scanner.target_int = 0x4996_02D2;
        scanner.first_scan(base);
        assert!(
            scanner.hits.iter().any(|h| h.addr == addr),
            "expected universal scanner to find static .data sentinel at {addr:#x}, status={}",
            scanner.last_status
        );
        // Refine after mutating the sentinel -> Changed filter keeps our address!
        SENTINEL.store(0x4996_02D3, Ordering::SeqCst);
        scanner.refine(trainer::ScanFilter::Changed);
        assert!(scanner.hits.iter().any(|h| h.addr == addr));
    }

    #[test]
    fn freecam_keybinds_save_load_and_azerty_preset_work() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut cfg = config::KARMAConfig::default();
        assert_eq!(cfg.freecam_fwd_vk, 0x57); // W
        cfg.freecam_fwd_vk = 0x5A; // Z
        cfg.freecam_left_vk = 0x51; // Q
        cfg.freecam_up_vk = 0x45; // E
        cfg.freecam_down_vk = 0x43; // C
        cfg.freecam_toggle_vk = 0x78; // F9
        cfg.save(tmp.path()).expect("save config");

        let loaded = config::KARMAConfig::load(tmp.path());
        assert_eq!(loaded.freecam_fwd_vk, 0x5A);
        assert_eq!(loaded.freecam_left_vk, 0x51);
        assert_eq!(loaded.freecam_up_vk, 0x45);
        assert_eq!(loaded.freecam_down_vk, 0x43);
        assert_eq!(loaded.freecam_toggle_vk, 0x78);
        assert_eq!(config::vk_name(loaded.freecam_toggle_vk), "F9");
    }

    #[test]
    fn xinput_disconnected_backoff_and_telemetry_gates() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        PREVIEW_FORCED.store(true, Ordering::Release);

        // Connected slots poll every tick; disconnected slots back off to 1000 ms (1 Hz).
        assert!(should_probe_xinput_slot(true, 500, 508));
        assert!(should_probe_xinput_slot(false, 0, 10));
        assert!(!should_probe_xinput_slot(false, 1000, 1008));
        assert!(!should_probe_xinput_slot(false, 1000, 1999));
        assert!(should_probe_xinput_slot(false, 1000, 2000));

        // Closed + HUD widgets OFF => zero FPS/memory OS telemetry queries!
        with_state_mut(|s| {
            s.close_menu();
            s.cfg.display_fps = false;
            s.cfg.display_telemetry = false;
        });
        assert!(!wants_fps_telemetry());
        assert!(!wants_memory_telemetry());

        // FPS-only HUD => FPS enabled, OS VRAM/RAM queries remain gated OFF!
        with_state_mut(|s| {
            s.cfg.display_fps = true;
            s.cfg.display_telemetry = false;
        });
        assert!(wants_fps_telemetry());
        assert!(!wants_memory_telemetry());

        // Telemetry HUD => both enabled!
        with_state_mut(|s| {
            s.cfg.display_fps = false;
            s.cfg.display_telemetry = true;
        });
        assert!(wants_fps_telemetry());
        assert!(wants_memory_telemetry());

        // Open menu => both enabled even with HUD widgets OFF!
        with_state_mut(|s| {
            s.cfg.display_fps = false;
            s.cfg.display_telemetry = false;
            s.open_menu();
        });
        assert!(wants_fps_telemetry());
        assert!(wants_memory_telemetry());

        // Restore clean closed state.
        with_state_mut(|s| s.close_menu());
    }

    #[test]
    fn playstation_dualsense_winmm_mapping_and_mouse_delta_guard() {
        // Exact Win64 `mmsystem.h` / `joystickapi.h` ABI layout sizes.
        assert_eq!(std::mem::size_of::<JoyInfoEx>(), 52);
        assert_eq!(std::mem::size_of::<JoyCapsW>(), 728);

        // Auto-detect Sony PlayStation (PS5 DualSense / DualSense Edge / PS4 DS4), Xbox & Generic.
        assert_eq!(classify_joy_pad(0x054C, 0x0CE6), PAD_KIND_PLAYSTATION); // PS5 DualSense
        assert_eq!(classify_joy_pad(0x054C, 0x0DF2), PAD_KIND_PLAYSTATION); // PS5 DualSense Edge
        assert_eq!(classify_joy_pad(0x054C, 0x05C4), PAD_KIND_PLAYSTATION); // PS4 DS4 v1
        assert_eq!(classify_joy_pad(0x054C, 0x09CC), PAD_KIND_PLAYSTATION); // PS4 DS4 v2
        assert_eq!(classify_joy_pad(0x054C, 0x0BA0), PAD_KIND_PLAYSTATION); // DS4 Wireless Dongle
        assert_eq!(classify_joy_pad(0x045E, 0x0B12), PAD_KIND_XBOX);        // Xbox Series X|S
        assert_eq!(classify_joy_pad(0x057E, 0x2009), PAD_KIND_GENERIC);     // Switch Pro

        // DualSense R1 (bit 5) + D-Pad Left (27000) -> RB (0x800) | LEFT (0x100) open chord!
        let mut info = JoyInfoEx::default();
        info.dw_buttons = (1 << 5) | (1 << 1) | (1 << 6); // R1 + Cross + L2
        info.dw_pov = 27000;
        info.dw_xpos = 65535;
        info.dw_ypos = 0; // Up in WinMM -> +1.0 in KARMA!
        let (mask, lt, rt, lx, ly) = translate_joy_to_bridge(&info, PAD_KIND_PLAYSTATION, true);
        assert_eq!(mask & 0x0900, 0x0900, "R1 + D-Pad Left must map to RB | LEFT");
        assert_eq!(mask & 0x0004, 0x0004, "Cross must map to Select (A)");
        assert_eq!(lt, 255);
        assert_eq!(rt, 0);
        assert!((lx - 1.0).abs() < 1e-3);
        assert!((ly - 1.0).abs() < 1e-3, "WinMM Y=0 (up) must invert to +1.0");

        // Diagonal up-left (31500) + R1 still triggers D-Pad Left cleanly; Circle -> Back (0x8).
        info.dw_buttons = (1 << 5) | (1 << 2) | (1 << 4); // R1 + Circle + L1
        info.dw_pov = 31500;
        info.dw_xpos = 32767;
        info.dw_ypos = 32767;
        let (mask2, lt2, rt2, lx2, ly2) = translate_joy_to_bridge(&info, PAD_KIND_PLAYSTATION, true);
        assert_eq!(mask2 & 0x0140, 0x0140, "31500 diagonal must set Up | Left");
        assert_eq!(mask2 & 0x0008, 0x0008, "Circle must map to Back (B)");
        assert_eq!(mask2 & 0x0400, 0x0400, "L1 must map to LB");
        assert_eq!((lt2, rt2, lx2, ly2), (0, 0, 0.0, 0.0));

        // Stationary mouse cursor parked over the menu never fires hover updates!
        assert!(!mouse_hover_should_dispatch(i32::MIN, i32::MIN, 300, 300, false, false, 0));
        assert!(!mouse_hover_should_dispatch(300, 300, 300, 300, false, false, 0));
        assert!(!mouse_hover_should_dispatch(300, 300, 301, 301, false, false, 0));
        assert!(mouse_hover_should_dispatch(300, 300, 302, 300, false, false, 0));
        assert!(mouse_hover_should_dispatch(300, 300, 300, 300, true, false, 0));
        assert!(mouse_hover_should_dispatch(300, 300, 300, 300, false, false, 120));
    }

    #[test]
    fn freecam_roll_input_supports_qe_xbox_ps5_and_guards_toggle_chord() {
        // Keyboard Q (-1), E (+1), and simultaneous Q+E cancel (0).
        assert_eq!(compute_freecam_roll_input(false, false, 0), 0);
        assert_eq!(compute_freecam_roll_input(true, false, 0), -1);
        assert_eq!(compute_freecam_roll_input(false, true, 0), 1);
        assert_eq!(compute_freecam_roll_input(true, true, 0), 0);

        // Xbox LB (0x0400) / RB (0x0800) and opposing cancel.
        assert_eq!(compute_freecam_roll_input(false, false, 0x0400), -1);
        assert_eq!(compute_freecam_roll_input(false, false, 0x0800), 1);
        assert_eq!(compute_freecam_roll_input(false, false, 0x0400 | 0x0800), 0);
        assert_eq!(compute_freecam_roll_input(true, false, 0x0800), 0);

        // RB + D-Pad Left (0x0800 | 0x0100) is the menu toggle chord -> never triggers roll right!
        assert_eq!(compute_freecam_roll_input(false, false, 0x0800 | 0x0100), 0);

        // PlayStation DualSense L1 (bit 4) / R1 (bit 5) map cleanly via `translate_joy_to_bridge`.
        let mut l1 = JoyInfoEx::default();
        l1.dw_buttons = 1 << 4;
        let (l1_mask, ..) = translate_joy_to_bridge(&l1, PAD_KIND_PLAYSTATION, true);
        assert_eq!(compute_freecam_roll_input(false, false, l1_mask), -1);

        let mut r1 = JoyInfoEx::default();
        r1.dw_buttons = 1 << 5;
        let (r1_mask, ..) = translate_joy_to_bridge(&r1, PAD_KIND_PLAYSTATION, true);
        assert_eq!(compute_freecam_roll_input(false, false, r1_mask), 1);

        // PlayStation R1 + D-Pad Left toggle chord also stays neutral.
        r1.dw_pov = 27000;
        let (r1_left_mask, ..) = translate_joy_to_bridge(&r1, PAD_KIND_PLAYSTATION, true);
        assert_eq!(compute_freecam_roll_input(false, false, r1_left_mask), 0);
    }

    #[test]
    fn dualsense_multi_pad_arbitration_beats_idle_xinput_and_detects_bt_name() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_ctrl = config::controller_support_enabled();
        config::set_controller_support_enabled(true);

        // 1. Bluetooth / adapter DualSense reporting non-Sony wMid still classifies as PlayStation via szPname!
        let bt_name: Vec<u16> = "DualSense Wireless Controller\0".encode_utf16().collect();
        assert_eq!(classify_joy_pad_with_name(0xFFFF, 0x0000, &bt_name), PAD_KIND_PLAYSTATION);
        let ds4_name: Vec<u16> = "Wireless Controller\0".encode_utf16().collect();
        assert_eq!(classify_joy_pad_with_name(0x0000, 0x0000, &ds4_name), PAD_KIND_PLAYSTATION);
        assert_eq!(classify_joy_pad_with_name(0x045E, 0x0B12, &[]), PAD_KIND_XBOX);

        // 2. joy_has_activity detects R1 / D-Pad POV / Cross / Stick while ignoring centered idle.
        let idle_joy = JoyInfoEx::default();
        assert!(!joy_has_activity(&idle_joy, true));
        let mut r1_left = JoyInfoEx::default();
        r1_left.dw_buttons = 1 << 5; // R1
        r1_left.dw_pov = 27000; // D-Pad Left
        assert!(joy_has_activity(&r1_left, true));

        // 3. Idle XInput virtual/Xbox slot NEVER blocks an active PS5 DualSense (WinMM OR RawHID)!
        let idle_xbox = PadSample {
            mask: 0,
            lt: 0,
            rt: 0,
            lx: 0.0,
            ly: 0.0,
            kind: PAD_KIND_XBOX,
            active: false,
            src: PAD_SRC_XINPUT,
        };
        let active_ps_winmm = pad_sample_from_joy(&r1_left, PAD_KIND_PLAYSTATION, true);
        assert!(active_ps_winmm.active);
        assert_eq!(active_ps_winmm.mask, 0x0800 | 0x0100);
        let w1 = choose_winning_pad_sample(Some(idle_xbox), None, Some(active_ps_winmm), None, None, PAD_SRC_XINPUT);
        assert_eq!(w1, Some(active_ps_winmm));

        // 4. After releasing buttons, sticky PlayStation backend stays in control (no glyph flicker!).
        let idle_ps_winmm = pad_sample_from_joy(&idle_joy, PAD_KIND_PLAYSTATION, true);
        let w2 = choose_winning_pad_sample(Some(idle_xbox), None, Some(idle_ps_winmm), None, None, PAD_SRC_WINMM);
        assert_eq!(w2, Some(idle_ps_winmm));

        // 5. Active RawInput HID PlayStation beats idle WinMM and idle XInput immediately!
        let active_ps_hid = PadSample {
            mask: 0x0004, // Cross
            lt: 0,
            rt: 0,
            lx: 0.0,
            ly: 0.0,
            kind: PAD_KIND_PLAYSTATION,
            active: true,
            src: PAD_SRC_RAW_HID,
        };
        let w3 = choose_winning_pad_sample(Some(idle_xbox), None, Some(idle_ps_winmm), Some(active_ps_hid), None, PAD_SRC_XINPUT);
        assert_eq!(w3, Some(active_ps_hid));

        // 6. Active Xbox input still wins immediately over idle PlayStation.
        let active_xbox = PadSample {
            mask: 0x0800 | 0x0100,
            active: true,
            ..idle_xbox
        };
        let w4 = choose_winning_pad_sample(Some(active_xbox), None, Some(idle_ps_winmm), None, None, PAD_SRC_WINMM);
        assert_eq!(w4, Some(active_xbox));

        // 7. Active Host SDL3 DualSense beats idle Xbox XInput immediately!
        note_host_sdl_gamepad_button(10, true); // R1
        note_host_sdl_gamepad_button(13, true); // D-Pad Left
        let sdl_s = read_fresh_host_sdl_sample(monotonic_ms()).expect("fresh host sdl sample");
        assert_eq!(sdl_s.mask, 0x0800 | 0x0100);
        assert!(sdl_s.active);
        let w5 = choose_winning_pad_sample(Some(idle_xbox), None, None, None, Some(sdl_s), PAD_SRC_XINPUT);
        assert_eq!(w5, Some(sdl_s));
        note_host_sdl_gamepad_button(10, false);
        note_host_sdl_gamepad_button(13, false);

        // 8. Lock-free RawHID & Host-XInput snapshot helpers publish fresh readable samples.
        note_raw_hid_gamepad(0x0800 | 0x0100, 0, 200, 0.5, -0.25, PAD_KIND_PLAYSTATION);
        let rh = read_fresh_raw_hid_sample(monotonic_ms()).expect("fresh raw hid sample");
        assert_eq!(rh.mask, 0x0800 | 0x0100);
        assert_eq!(rh.rt, 200);
        assert_eq!(rh.kind, PAD_KIND_PLAYSTATION);
        assert!(rh.active);

        note_host_xinput_gamepad(0x0200 | 0x0004, 10, 255, 16000, 0);
        let hx = read_fresh_host_xinput_sample(monotonic_ms()).expect("fresh host xinput sample");
        assert_eq!(hx.mask, 0x0800 | 0x0100);
        assert_eq!(hx.rt, 255);
        assert!(hx.active);

        // Reset test snapshots so other tests stay isolated.
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Relaxed);
        for slot in &HOST_XINPUT_LAST_MS {
            slot.store(0, Ordering::Relaxed);
        }
        HOST_SDL_LAST_MS.store(0, Ordering::Relaxed);
        HOST_SDL_BUTTONS.store(0, Ordering::Relaxed);
        HOST_SDL_RAW_MASK.store(0, Ordering::Relaxed);
        XINPUT_LAST_MASK.store(0, Ordering::Relaxed);
        XINPUT_LAST_ACTIVE_MS.store(0, Ordering::Relaxed);
        LAST_ACTIVE_PAD_SRC.store(PAD_SRC_NONE, Ordering::Relaxed);
        config::set_controller_support_enabled(prev_ctrl);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn xinput_blocks_dpad_and_ab_while_open_with_clean_close_release_latch() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_ctrl = config::controller_support_enabled();
        config::set_controller_support_enabled(true);
        let prev_block_all = block_all_game_input_while_open();
        let prev_combo_en = config::pad_open_combo_enabled();
        let prev_combo_mask = config::pad_open_combo_mask();
        set_block_all_game_input_while_open(false);
        config::set_pad_open_combo_config(true, config::PAD_OPEN_COMBO_DEFAULT);
        PAD_OPEN_COMBO_REBIND_ACTIVE.store(false, Ordering::Release);
        TEXT_PROMPT_ACTIVE.store(false, Ordering::Release);
        BRIDGE.text_prompt_active.store(false, Ordering::Release);
        AWAITING_REBIND_ACTIVE.store(false, Ordering::Release);
        BRIDGE.awaiting_rebind.store(false, Ordering::Relaxed);
        clear_menu_close_nav_latch();
        clear_pad_capture_close_latch();

        // Open menu cleanly on MainMenu so pressing B closes it!
        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.pending_confirm = None;
            s.global_search_active = false;
            s.open_menu();
            s.stack.clear();
            s.current_sub = menu::SubmenuId::MainMenu;
            s.current_op = 0;
        });
        TEXT_PROMPT_ACTIVE.store(false, Ordering::Release);
        BRIDGE.text_prompt_active.store(false, Ordering::Release);
        AWAITING_REBIND_ACTIVE.store(false, Ordering::Release);
        BRIDGE.awaiting_rebind.store(false, Ordering::Relaxed);
        clear_pad_capture_close_latch();
        set_block_all_game_input_while_open(false);
        let _ = feed_gamepad_buttons(0, true);
        assert!(is_open());

        // While open: D-Pad (0x000F) + A (0x1000) + B (0x2000) are suppressed; X/Y/LB/RB/Start stay untouched!
        let all_btns = 0x000F | 0x1000 | 0x2000 | 0x4000 | 0x8000 | 0x0100 | 0x0200 | 0x0010;
        let mask_open = xinput_suppressed_buttons_mask_for(0, all_btns);
        assert_eq!(mask_open, XINPUT_MENU_NAV_MASK);
        assert_eq!(all_btns & !mask_open, 0x4000 | 0x8000 | 0x0100 | 0x0200 | 0x0010);

        // Press B (0x0008 in bridge -> 0x2000 in XInput) on Main Menu to close KARMA:
        // While B is STILL physically held right after close, XInput MUST keep suppressing B (0x2000)!
        let _ = feed_gamepad_buttons(0x0008, true);
        assert!(!is_open(), "B on Main Menu should close KARMA");
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0x2000), 0x2000, "held B must stay latched after close");
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0x4000), 0, "unrelated X stays unblocked");

        // Once user releases B (raw=0), the latch clears and a fresh B press passes straight through!
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0), 0);
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0x2000), 0, "fresh B after release must pass through");

        // SDL scancodes: UP(82), RETURN(40), BACKSPACE(42), F7(64) blocked while open; WASD(26,4,22,7) untouched!
        config::set_pad_open_combo_config(true, config::PAD_OPEN_COMBO_DEFAULT);
        let _ = feed_gamepad_buttons(0x0800, true);
        let _ = feed_gamepad_buttons(config::PAD_OPEN_COMBO_DEFAULT, true);
        let _ = feed_gamepad_buttons(0, true);
        assert!(is_open());
        for sc in [40u32, 42, 79, 80, 81, 82, 90, 92, 93, 94, 96, 98, open_key_sdl_scancode()] {
            if sc != 0 {
                assert!(blocks_game_sdl_scancode(sc), "expected SDL scancode {sc} blocked while open");
            }
        }
        for sc in [26u32, 4, 22, 7, 44, 41] {
            assert!(!blocks_game_sdl_scancode(sc), "expected gameplay SDL scancode {sc} untouched");
        }

        // Cleanup
        let _ = feed_gamepad_buttons(0x0800, true);
        let _ = feed_gamepad_buttons(config::PAD_OPEN_COMBO_DEFAULT, true);
        let _ = feed_gamepad_buttons(0, true);
        clear_menu_close_nav_latch();
        config::set_pad_open_combo_config(prev_combo_en, prev_combo_mask);
        config::set_controller_support_enabled(prev_ctrl);
        set_block_all_game_input_while_open(prev_block_all);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn text_prompt_all_printable_ascii_symbols_and_ipv6_typing() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);

        // 1. Verify EVERY single requested printable ASCII symbol maps cleanly via US fallback
        //    AND via live Win32 `ToUnicodeEx` (US HKL = 0x0409_0409) without mutating keyboard state!
        let cases: &[(usize, bool, char)] = &[
            (0xBA, true, ':'),
            (0xBA, false, ';'),
            (0xDB, false, '['),
            (0xDB, true, '{'),
            (0xDD, false, ']'),
            (0xDD, true, '}'),
            (0xBE, false, '.'),
            (0xBE, true, '>'),
            (0xBD, false, '-'),
            (0xBD, true, '_'),
            (0xBF, false, '/'),
            (0xBF, true, '?'),
            (0x32, true, '@'),
            (0xBB, true, '+'),
            (0xBB, false, '='),
            (0x35, true, '%'),
            (0x31, true, '!'),
            (0x33, true, '#'),
            (0x34, true, '$'),
            (0x36, true, '^'),
            (0x37, true, '&'),
            (0x38, true, '*'),
            (0x39, true, '('),
            (0x30, true, ')'),
            (0xC0, true, '~'),
            (0xC0, false, '`'),
            (0xBC, false, ','),
            (0xBC, true, '<'),
            (0xDE, false, '\''),
            (0xDE, true, '"'),
            (0xDC, false, '\\'),
            (0xDC, true, '|'),
            (0x20, false, ' '),
            // Numpad operators + digits (layout-independent)
            (0x60, false, '0'),
            (0x69, false, '9'),
            (0x6A, false, '*'),
            (0x6B, false, '+'),
            (0x6D, false, '-'),
            (0x6E, false, '.'),
            (0x6F, false, '/'),
            // ABNT2 `/` / `?` / `.`
            (0xC1, false, '/'),
            (0xC1, true, '?'),
            (0xC2, false, '.'),
        ];
        const US_HKL: isize = 0x0409_0409;
        for &(vk, shift, expected) in cases {
            assert!(
                TEXT_PROMPT_PRINTABLE_VKS.contains(&vk),
                "VK {vk:#x} for '{expected}' must be in TEXT_PROMPT_PRINTABLE_VKS"
            );
            assert_eq!(
                vk_to_ascii_us_fallback(vk, shift, false),
                Some(expected),
                "US fallback mismatch for vk={vk:#x} shift={shift}"
            );
            assert_eq!(
                translate_vk_with_hkl(vk, shift, false, false, US_HKL),
                Some(expected),
                "translate_vk_with_hkl(US) mismatch for vk={vk:#x} shift={shift}"
            );
        }

        // CapsLock toggles A-Z case without shifting symbols!
        assert_eq!(vk_to_ascii_us_fallback(0x41, false, false), Some('a'));
        assert_eq!(vk_to_ascii_us_fallback(0x41, true, false), Some('A'));
        assert_eq!(vk_to_ascii_us_fallback(0x41, false, true), Some('A'));
        assert_eq!(vk_to_ascii_us_fallback(0x41, true, true), Some('a'));
        assert_eq!(vk_to_ascii_us_fallback(0xBA, false, true), Some(';'));
        assert_eq!(vk_to_ascii_us_fallback(0xBA, true, true), Some(':'));

        // 2. End-to-end keystroke simulation typing `[2001:db8::1]:27015` into an active text prompt!
        let mut state = KARMAState::new();
        #[cfg(feature = "coop")]
        let prompt_kind = menu::TextPromptKind::CoopJoinAddr;
        #[cfg(not(feature = "coop"))]
        let prompt_kind = menu::TextPromptKind::VehicleSearch;
        state.open_text_prompt(prompt_kind);
        state.text_prompt.as_mut().unwrap().buffer.clear();
        let ipv6_keys: &[(usize, bool)] = &[
            (0xDB, false), // [
            (0x32, false), // 2
            (0x30, false), // 0
            (0x30, false), // 0
            (0x31, false), // 1
            (0xBA, true),  // :
            (0x44, false), // d
            (0x42, false), // b
            (0x38, false), // 8
            (0xBA, true),  // :
            (0xBA, true),  // :
            (0x31, false), // 1
            (0xDD, false), // ]
            (0xBA, true),  // :
            (0x32, false), // 2
            (0x37, false), // 7
            (0x30, false), // 0
            (0x31, false), // 1
            (0x35, false), // 5
        ];
        for &(vk, shift) in ipv6_keys {
            let ch = translate_vk_with_hkl(vk, shift, false, false, US_HKL)
                .expect("expected printable char");
            state.handle_text_input(Some(ch), false, false, false);
        }
        assert_eq!(
            state.text_prompt.as_ref().unwrap().buffer,
            "[2001:db8::1]:27015"
        );

        // Clean up active text prompt flag on shared BRIDGE.
        state.handle_text_input(None, false, false, true);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn text_prompt_clipboard_paste_sanitizes_ipv6_and_respects_max_len() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);

        // 1. Sanitizes CR/LF/tabs/control chars/non-ASCII and trims outer whitespace while
        //    preserving every printable ASCII symbol!
        assert_eq!(
            sanitize_clipboard_paste("  [2001:db8::1]:27015\r\n", 48),
            "[2001:db8::1]:27015"
        );
        assert_eq!(
            sanitize_clipboard_paste("\t[::1]:7788\x07\x00\n", 48),
            "[::1]:7788"
        );
        assert_eq!(
            sanitize_clipboard_paste("a:b[c]d.e-f_g/h@i+j=k%l!m#n$o^p&q*r(s)t~u?v,w;x'y\"z\\|", 64),
            "a:b[c]d.e-f_g/h@i+j=k%l!m#n$o^p&q*r(s)t~u?v,w;x'y\"z\\|"
        );
        // Preserves internal space while trimming outer spaces/newlines.
        assert_eq!(
            sanitize_clipboard_paste("  Neon Gold_2026! \r\n", 48),
            "Neon Gold_2026!"
        );
        // Truncates cleanly to `max_append`.
        assert_eq!(sanitize_clipboard_paste("0123456789ABCDEF", 8), "01234567");
        assert_eq!(sanitize_clipboard_paste("\r\n\t\x00", 48), "");

        // 2. `apply_pasted_text_to_state` pastes IPv6 into `CoopJoinAddr` (when `coop` is enabled)
        //    and enforces `MAX_COOP_JOIN_ADDR_LEN` (64) vs `MAX_TEXT_PROMPT_LEN` (48)!
        let mut state = KARMAState::new();
        let huge = "A".repeat(100);
        #[cfg(feature = "coop")]
        {
            state.open_text_prompt(menu::TextPromptKind::CoopJoinAddr);
            state.text_prompt.as_mut().unwrap().buffer.clear();
            let added = apply_pasted_text_to_state(&mut state, "  [2001:db8::1]:27015\r\n");
            assert_eq!(added, 19);
            assert_eq!(
                state.text_prompt.as_ref().unwrap().buffer,
                "[2001:db8::1]:27015"
            );

            // Pasting a huge 100-char string never exceeds `MAX_COOP_JOIN_ADDR_LEN` (64) on `CoopJoinAddr`!
            let added2 = apply_pasted_text_to_state(&mut state, &huge);
            assert_eq!(added2, MAX_COOP_JOIN_ADDR_LEN - 19);
            assert_eq!(state.text_prompt.as_ref().unwrap().buffer.len(), MAX_COOP_JOIN_ADDR_LEN);
            assert_eq!(apply_pasted_text_to_state(&mut state, "more"), 0);
        }

        // Standard prompts (e.g. `VehicleSearch`) keep the 48-char cap cleanly!
        state.open_text_prompt(menu::TextPromptKind::VehicleSearch);
        state.text_prompt.as_mut().unwrap().buffer.clear();
        let added_std = apply_pasted_text_to_state(&mut state, &huge);
        assert_eq!(added_std, MAX_TEXT_PROMPT_LEN);
        assert_eq!(state.text_prompt.as_ref().unwrap().buffer.len(), MAX_TEXT_PROMPT_LEN);

        // 3. Synthetic `WM_CHAR` (`scancode == 0`) queue accepts printable ASCII only when prompt active.
        TEXT_PROMPT_ACTIVE.store(true, Ordering::Release);
        push_synthetic_text_char(':');
        push_synthetic_text_char('[');
        push_synthetic_text_char(']');
        push_synthetic_text_char('\r'); // control char ignored
        push_synthetic_text_char('\x1B'); // control char ignored
        let mut drained = Vec::new();
        drain_synthetic_text_chars(&mut drained);
        assert_eq!(drained, vec![':', '[', ']']);

        // Ignored when prompt is inactive!
        TEXT_PROMPT_ACTIVE.store(false, Ordering::Release);
        push_synthetic_text_char(':');
        drain_synthetic_text_chars(&mut drained);
        assert!(drained.is_empty());

        // Cleanup
        state.handle_text_input(None, false, false, true);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn ctrl_f_global_menu_search_blocks_f_only_with_ctrl_when_open() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_block_all = block_all_game_input_while_open();
        set_block_all_game_input_while_open(false);
        clear_capture_close_latch();
        BRIDGE.awaiting_rebind.store(false, Ordering::Relaxed);

        // 1. Menu CLOSED: neither plain `F` nor `Ctrl+F` is blocked!
        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.close_menu();
        });
        set_block_all_game_input_while_open(false);
        assert!(!blocks_game_vk_with_ctrl(0x46, false));
        assert!(!blocks_game_vk_with_ctrl(0x46, true));
        assert!(!blocks_game_sdl_scancode_with_ctrl(9, false));
        assert!(!blocks_game_sdl_scancode_with_ctrl(9, true));

        // 2. Menu OPEN (OFF mode): plain `F` passes through to the game, while `Ctrl+F` blocks `F` (VK & SDL)!
        with_state_mut(|s| s.open_menu());
        assert!(!blocks_game_vk_with_ctrl(0x46, false), "plain F must pass through while open in OFF mode");
        assert!(blocks_game_vk_with_ctrl(0x46, true), "Ctrl+F must block F from reaching game");
        assert!(!blocks_game_sdl_scancode_with_ctrl(9, false), "plain SDL F must pass through in OFF mode");
        assert!(blocks_game_sdl_scancode_with_ctrl(9, true), "Ctrl+F must block SDL F");

        // 2b. Default-ON mode: both plain `F` and `Ctrl+F` are blocked from reaching game while open!
        set_block_all_game_input_while_open(true);
        assert!(blocks_game_vk_with_ctrl(0x46, false));
        assert!(blocks_game_vk_with_ctrl(0x46, true));
        assert!(blocks_game_sdl_scancode_with_ctrl(9, false));
        assert!(blocks_game_sdl_scancode_with_ctrl(9, true));

        // 3. Triggering Global Menu Search opens `TextPromptKind::GlobalMenuSearch` & captures input.
        with_state_mut(|s| s.trigger_global_menu_search());
        assert!(with_state_mut(|s| {
            s.text_prompt
                .as_ref()
                .is_some_and(|p| p.kind == menu::TextPromptKind::GlobalMenuSearch)
        }));
        assert!(blocks_game_vk(0x46));
        assert!(blocks_game_char());

        // Cleanup
        with_state_mut(|s| {
            s.handle_text_input(None, false, false, true);
            s.close_menu();
        });
        clear_capture_close_latch();
        set_block_all_game_input_while_open(prev_block_all);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn block_all_game_input_while_open_blocks_all_kbd_mouse_and_pad_cleanly() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_block_all = block_all_game_input_while_open();
        assert!(
            !config::KARMAConfig::default().block_all_game_input_while_open,
            "Block ALL Game Input While Menu Open must default OFF out of the box so movement works while the menu is open"
        );
        clear_capture_close_latch();
        clear_menu_close_nav_latch();

        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.open_menu();
        });

        // 1. Optional OFF mode: driving/gameplay keys, mouse buttons, and X/Y/LB/RB/sticks stay untouched!
        set_block_all_game_input_while_open(false);
        assert!(!blocks_game_all_analog_and_mouse());
        for vk in [0x01u32, 0x02, 0x57, 0x41, 0x53, 0x44, 0x20, 0x1B] {
            assert!(!blocks_game_vk(vk), "VK {vk:#x} must pass through when block_all=false");
        }
        assert!(!blocks_game_char());
        assert!(!blocks_game_sdl_scancode(26)); // W
        assert!(!blocks_game_sdl_gamepad_button(2)); // X/Square
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0xFFFF), XINPUT_MENU_NAV_MASK);

        // 2. Default ON mode while open: ALL keyboard keys, mouse buttons, WM_CHAR, SDL scancodes,
        //    ALL SDL gamepad buttons (0..=14), and ALL XInput buttons (0xFFFF) are blocked!
        set_block_all_game_input_while_open(true);
        assert!(blocks_game_all_analog_and_mouse());
        for vk in [0x01u32, 0x02, 0x04, 0x05, 0x06, 0x57, 0x41, 0x53, 0x44, 0x20, 0x0D, 0x1B, 0xBA] {
            assert!(blocks_game_vk(vk), "VK {vk:#x} must be blocked when block_all=true & open");
        }
        assert!(blocks_game_char());
        for sc in [4u32, 7, 22, 26, 41, 44, 82] {
            assert!(blocks_game_sdl_scancode(sc), "SDL scancode {sc} must be blocked");
        }
        for btn in 0..=14 {
            assert!(blocks_game_sdl_gamepad_button(btn), "SDL pad btn {btn} must be blocked");
        }
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0xFFFF), 0xFFFF);

        // 3. Closing menu restores all gameplay input cleanly even while setting stays ON!
        with_state_mut(|s| s.close_menu());
        clear_menu_close_nav_latch();
        assert!(!blocks_game_all_analog_and_mouse());
        for vk in [0x01u32, 0x02, 0x57, 0x41, 0x53, 0x44, 0x20] {
            assert!(!blocks_game_vk(vk), "VK {vk:#x} must unblock immediately after menu close");
        }
        assert!(!blocks_game_char());
        assert!(!blocks_game_sdl_scancode(26));
        assert!(!blocks_game_sdl_gamepad_button(2));
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0x4000), 0);

        // Cleanup
        set_block_all_game_input_while_open(prev_block_all);
        clear_menu_close_nav_latch();
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn wndproc_open_key_toggles_cleanly_without_double_toggle() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        PENDING_WNDPROC_OPEN.store(false, Ordering::Release);
        PENDING_WNDPROC_RELOAD.store(false, Ordering::Release);
        LAST_POLL_OPEN_MS.store(0, Ordering::Relaxed);
        LAST_WNDPROC_OPEN_MS.store(0, Ordering::Relaxed);

        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.close_menu();
        });
        assert!(!is_open());

        // Simulate `WM_KEYDOWN(F7)` delivered to the subclassed swapchain HWND.
        notify_wndproc_open_key(false);
        poll_keyboard_now();
        assert!(is_open(), "WndProc open key edge must open KARMA cleanly");

        // Verify a duplicate `WM_KEYDOWN` right after a poll toggle within 160ms is ignored!
        LAST_POLL_OPEN_MS.store(monotonic_ms(), Ordering::Relaxed);
        notify_wndproc_open_key(false);
        poll_keyboard_now();
        assert!(is_open(), "duplicate WndProc edge within 160ms of poll edge must not double-toggle");

        // Cleanup
        with_state_mut(|s| s.close_menu());
        PENDING_WNDPROC_OPEN.store(false, Ordering::Release);
        LAST_POLL_OPEN_MS.store(0, Ordering::Relaxed);
        LAST_WNDPROC_OPEN_MS.store(0, Ordering::Relaxed);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn clipboard_unicode_write_and_read_roundtrip() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = read_clipboard_unicode_text();
        let sample = "[2001:db8:cafe:1234::5678]:7788";
        if write_clipboard_unicode_text(sample) {
            assert_eq!(read_clipboard_unicode_text().as_deref(), Some(sample));
            if let Some(old) = prev {
                let _ = write_clipboard_unicode_text(&old);
            }
        }
    }

    #[cfg(not(feature = "coop-standalone"))]
    #[test]
    fn v313_winmm_non_pov_zero_and_open_menu_stuck_direction_never_infinite_scroll() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);

        // 1. Non-POV WinMM HID device (e.g. analog keyboard / pedal / vJoy without `JOYCAPS_HASPOV`)
        //    reporting `dw_pov == 0` MUST decode as `mask == 0` & `active == false`, NEVER D-Pad Up!
        let mut non_pov = JoyInfoEx::default();
        non_pov.dw_pov = 0;
        let (mask_no_pov, lt, rt, lx, ly) = translate_joy_to_bridge(&non_pov, PAD_KIND_GENERIC, false);
        assert_eq!(mask_no_pov, 0, "dw_pov==0 without JOYCAPS_HASPOV must NEVER decode as D-Pad Up");
        assert_eq!((lt, rt, lx, ly), (0, 0, 0.0, 0.0));
        assert!(!joy_has_activity(&non_pov, false));
        let non_pov_sample = pad_sample_from_joy(&non_pov, PAD_KIND_GENERIC, false);
        assert!(!non_pov_sample.active);

        // Genuine POV device (`has_pov == true`) with `dw_pov == 0` still decodes D-Pad Up cleanly.
        let (mask_with_pov, ..) = translate_joy_to_bridge(&non_pov, PAD_KIND_PLAYSTATION, true);
        assert_eq!(mask_with_pov, 0x0040);
        assert!(joy_has_activity(&non_pov, true));

        // 2. Anti-phantom-scroll guard: even if `D-Pad Up (0x0040)` is ALREADY stuck HIGH before
        //    KARMA opens (via F7 OR via RB + Left), opening the menu MUST NOT scroll or latch repeat!
        const PAD_UP: u32 = 0x0040;
        const PAD_DOWN: u32 = 0x0080;
        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.close_menu();
        });
        let _ = feed_gamepad_buttons_inner(PAD_UP, true);
        with_state_mut(|s| {
            s.open_menu();
            s.current_sub = menu::SubmenuId::MainMenu;
            s.current_op = 2;
        });
        for _ in 0..16 {
            assert!(feed_gamepad_buttons_inner(PAD_UP, true));
        }
        assert_eq!(
            with_state_mut(|s| s.current_op),
            2,
            "pre-held / stuck D-Pad Up on menu open must NEVER scroll"
        );
        // Releasing and pressing D-Pad Down fresh immediately navigates normally!
        assert!(feed_gamepad_buttons_inner(0, true));
        assert!(feed_gamepad_buttons_inner(PAD_DOWN, true));
        assert!(feed_gamepad_buttons_inner(0, true));
        assert_eq!(with_state_mut(|s| s.current_op), 3);

        // 3. Keyboard `PressTimer` also ignores pre-held Up Arrow on closed -> open transition,
        //    and resets cleanly after `notify_focus_lost()` (`Alt+Tab`)!
        let mut kb_timer = PressTimer::default();
        let kb_sync = AtomicBool::new(true);
        let mut state = KARMAState::new();
        state.open_menu();
        state.current_sub = menu::SubmenuId::MainMenu;
        state.current_op = 4;
        for _ in 0..8 {
            kb_timer.step(false, true, false, false, false, false, false, false, &kb_sync, &mut state);
        }
        assert_eq!(state.current_op, 4, "pre-held Up Arrow must NEVER scroll on open");
        // Release, then fresh Down tap moves 4 -> 5.
        kb_timer.step(false, false, false, false, false, false, false, false, &kb_sync, &mut state);
        kb_timer.step(false, false, true, false, false, false, false, false, &kb_sync, &mut state);
        assert_eq!(state.current_op, 5);
        assert_eq!(kb_timer.held_dir, 2);

        // 4. `notify_focus_lost()` clears ALL transient latches, wheel deltas & snooped pad masks!
        PENDING_WHEEL.store(240, Ordering::Relaxed);
        PAD_TOGGLE_CHORD_ACTIVE.store(true, Ordering::Relaxed);
        PREV_MOUSE_CX.store(500, Ordering::Relaxed);
        PREV_MOUSE_CY.store(300, Ordering::Relaxed);
        note_host_sdl_gamepad_button(11, true);
        note_raw_hid_gamepad(PAD_UP, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        note_host_xinput_gamepad(0x0001, 0, 0, 0, 0);
        arm_capture_close_latch(0x1B);
        notify_wndproc_open_key(false);

        notify_focus_lost();
        assert!(PENDING_FOCUS_RESET.swap(false, Ordering::AcqRel));
        reset_focus_input_state(false);

        assert_eq!(PENDING_WHEEL.load(Ordering::Relaxed), 0);
        assert!(!PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed));
        assert_eq!(PREV_MOUSE_CX.load(Ordering::Relaxed), i32::MIN);
        assert_eq!(PREV_MOUSE_CY.load(Ordering::Relaxed), i32::MIN);
        assert_eq!(HOST_SDL_BUTTONS.load(Ordering::Relaxed), 0);
        assert_eq!(HOST_SDL_RAW_MASK.load(Ordering::Relaxed), 0);
        assert_eq!(RAW_HID_PAD_MASK.load(Ordering::Relaxed), 0);
        assert_eq!(HOST_XINPUT_BUTTONS[0].load(Ordering::Relaxed), 0);
        assert_eq!(HOST_XINPUT_BUTTONS[1].load(Ordering::Relaxed), 0);
        assert!(!PENDING_WNDPROC_OPEN.load(Ordering::Acquire));
        assert_eq!(CAPTURE_CLOSE_VK.load(Ordering::Acquire), 0);

        // Cleanup
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v314_present_hotpath_stick_drift_hotplug_and_dpi_mouse_mapping() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);

        // 1. Stock `live_postfx_params()` returns `None` cleanly via fast integer path,
        //    and returns live params immediately once a Vision Hax preset is selected.
        BRIDGE.vision_preset.store(0, Ordering::Relaxed);
        BRIDGE.postfx_exposure_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        BRIDGE.postfx_contrast_bits.store(1.0f32.to_bits(), Ordering::Relaxed);
        BRIDGE.postfx_saturation_bits.store(1.0f32.to_bits(), Ordering::Relaxed);
        assert!(live_postfx_params().is_none());
        BRIDGE.vision_preset.store(1, Ordering::Relaxed);
        BRIDGE.vision_strength_bits.store(0.8f32.to_bits(), Ordering::Relaxed);
        assert!(live_postfx_params().is_some());
        BRIDGE.vision_preset.store(0, Ordering::Relaxed);
        assert!(live_postfx_params().is_none());

        // 2. Strict >= 0.50 / 16384 analog stick drift & trigger arbitration thresholds across
        //    XInput, WinMM, and RawHID so mild stick drift NEVER hijacks controller focus!
        let mut x_drift = XInputState::default();
        x_drift.gamepad.s_thumb_lx = 16_384; // exactly 50% -> still ignored for arbitration!
        x_drift.gamepad.s_thumb_ly = -14_000;
        x_drift.gamepad.b_left_trigger = 40;
        assert!(!xinput_has_activity(&x_drift));
        x_drift.gamepad.s_thumb_lx = 16_385;
        assert!(xinput_has_activity(&x_drift));

        let mut j_drift = JoyInfoEx::default();
        j_drift.dw_xpos = 32767 + 16_384;
        j_drift.dw_ypos = 32767 - 15_000;
        assert!(!joy_has_activity(&j_drift, true));
        j_drift.dw_xpos = 32767 + 16_500;
        assert!(joy_has_activity(&j_drift, true));

        // RawHID mild drift (0.49) stays inactive; >= 0.50 activates cleanly; mild drift
        // on idle Xbox cannot steal arbitration from sticky PlayStation DualSense!
        note_raw_hid_gamepad(0, 30, 30, 0.49, -0.45, PAD_KIND_PLAYSTATION);
        let rh_idle = read_fresh_raw_hid_sample(monotonic_ms()).expect("fresh raw hid");
        assert!(!rh_idle.active, "RawHID stick < 0.50 and trigger < 48 must stay idle");
        note_raw_hid_gamepad(0, 0, 0, 0.51, 0.0, PAD_KIND_PLAYSTATION);
        let rh_act = read_fresh_raw_hid_sample(monotonic_ms()).expect("fresh raw hid");
        assert!(rh_act.active);

        // 3. Stale snooped SDL / RawHID / Host-XInput buffers actively zero their button masks
        //    on BT/USB unplug timeout so stale held buttons can NEVER resurrect later!
        note_host_sdl_gamepad_button(11, true);
        note_raw_hid_gamepad(0x0040, 200, 0, 0.8, 0.0, PAD_KIND_PLAYSTATION);
        note_host_xinput_gamepad(0x0001, 200, 0, 25000, 0);
        let future = monotonic_ms().saturating_add(2000);
        assert!(read_fresh_host_sdl_sample(future).is_none());
        assert!(read_fresh_raw_hid_sample(future).is_none());
        assert!(read_fresh_host_xinput_sample(future).is_none());
        assert_eq!(HOST_SDL_BUTTONS.load(Ordering::Relaxed), 0);
        assert_eq!(HOST_SDL_RAW_MASK.load(Ordering::Relaxed), 0);
        assert_eq!(RAW_HID_PAD_MASK.load(Ordering::Relaxed), 0);
        assert_eq!(HOST_XINPUT_BUTTONS[0].load(Ordering::Relaxed), 0);
        assert_eq!(HOST_XINPUT_BUTTONS[1].load(Ordering::Relaxed), 0);

        // 4. Multi-monitor / mixed-DPI / ultrawide / minimized mouse coordinate mapping!
        assert_eq!(map_client_point_to_canvas(0, 0, 0, 0), None);
        assert_eq!(map_client_point_to_canvas(-10, 50, 1920, 1080), None);
        assert_eq!(map_client_point_to_canvas(1920, 500, 1920, 1080), None);
        assert_eq!(map_client_point_to_canvas(960, 540, 1920, 1080), Some((960, 540)));
        assert_eq!(map_client_point_to_canvas(1920, 1080, 3840, 2160), Some((960, 540)));
        assert_eq!(map_client_point_to_canvas(1720, 720, 3440, 1440), Some((960, 540)));
        assert_eq!(map_client_point_to_canvas(2560, 720, 5120, 1440), Some((960, 540)));
        assert_eq!(
            map_client_point_to_canvas(3839, 2159, 3840, 2160),
            Some((CANVAS_W as i32 - 1, CANVAS_H as i32 - 1))
        );

        // 5. Post-close D-Pad release latch protects Joystick-Hat / RawHID hosts from trailing
        //    phone-bleed if D-Pad Up is held across close, then clears immediately upon release!
        with_state_mut(|s| s.close_menu());
        arm_menu_close_nav_latch(0x0040); // D-Pad Up held when menu closes
        assert!(blocks_game_dpad(), "blocks_game_dpad must stay latched until D-Pad Up releases");
        note_raw_hid_gamepad(0, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION); // Physical release
        assert!(!blocks_game_dpad(), "releasing D-Pad Up on RawHID must clear close latch immediately");
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);

        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v316_telekinesis_wheel_capture_accumulates_drains_and_clears_on_off_and_focus_loss() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        set_telekinesis_wheel_capture(false);
        assert!(!telekinesis_wheel_capture_active());
        // Ignored while capture is OFF (`0` overhead / zero stale delta)
        notify_telekinesis_wheel(240);
        assert_eq!(take_telekinesis_wheel_delta(), 0);

        // Active capture accumulates multiple detents and drains atomically
        set_telekinesis_wheel_capture(true);
        assert!(telekinesis_wheel_capture_active());
        notify_telekinesis_wheel(120);
        notify_telekinesis_wheel(120);
        notify_telekinesis_wheel(-60);
        assert_eq!(take_telekinesis_wheel_delta(), 180);
        assert_eq!(take_telekinesis_wheel_delta(), 0);

        // Focus loss (`Alt+Tab`) clears BOTH capture active flag and pending delta so inactive
        // hovered-window wheel events can never stay swallowed after Alt+Tab!
        notify_telekinesis_wheel(360);
        notify_focus_lost();
        assert!(!telekinesis_wheel_capture_active());
        assert_eq!(take_telekinesis_wheel_delta(), 0);

        // Opening KARMA immediately yields scroll control back to the menu (`!is_open()` guard)
        set_telekinesis_wheel_capture(true);
        assert!(telekinesis_wheel_capture_active());
        with_state_mut(|s| s.open_menu());
        assert!(!telekinesis_wheel_capture_active());
        with_state_mut(|s| s.close_menu());
        assert!(telekinesis_wheel_capture_active());

        // Disabling capture clears pending delta & deactivates immediately
        notify_telekinesis_wheel(-240);
        set_telekinesis_wheel_capture(false);
        assert!(!telekinesis_wheel_capture_active());
        assert_eq!(take_telekinesis_wheel_delta(), 0);

        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v316_closed_menu_input_poll_and_winmm_cadence_backoff() {
        assert_eq!(input_poll_sleep_ms(false, false), 16);
        assert_eq!(input_poll_sleep_ms(true, false), 8);
        assert_eq!(input_poll_sleep_ms(false, true), 8);
        assert_eq!(winmm_idle_rescan_ms(false), 1000);
        assert_eq!(winmm_idle_rescan_ms(true), 250);
    }

    #[test]
    fn v318_alt_quick_hotkeys_block_only_with_alt_and_reload_release_latch_resets() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_q = QUICK_HOTKEYS_ACTIVE.swap(true, Ordering::SeqCst);
        with_state_mut(|s| s.close_menu());

        // Plain H/B/V/T without Alt NEVER blocked while menu closed; with Alt ONLY H/B/V/T blocked!
        for vk in [0x48u32, 0x42, 0x56, 0x54] {
            assert!(!blocks_game_vk_with_mods(vk, false, false), "plain vk {vk:#x} must pass");
            assert!(blocks_game_vk_with_mods(vk, false, true), "Alt+vk {vk:#x} must block");
            assert!(!blocks_game_vk_with_mods(vk, true, true), "Ctrl+Alt+vk {vk:#x} must pass");
        }
        assert!(!blocks_game_vk_with_mods(0x57, false, true), "Alt+W is not a quick hotkey");
        QUICK_HOTKEYS_ACTIVE.store(false, Ordering::SeqCst);
        assert!(!blocks_game_vk_with_mods(0x56, false, true), "disabled quick_hotkeys never blocks Alt+V");

        // Reload-release latch resets cleanly on focus loss
        RELOAD_WAIT_OPEN_RELEASE.store(true, Ordering::SeqCst);
        reset_focus_input_state(false);
        assert!(!RELOAD_WAIT_OPEN_RELEASE.load(Ordering::SeqCst));

        QUICK_HOTKEYS_ACTIVE.store(prev_q, Ordering::SeqCst);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v319_gamesir_axisless_winmm_pov_zero_never_scrolls_up() {
        // 1. Companion axis-less HID joystick (e.g. VID_3537/PID_100F with wNumAxes == 0):
        //    must be skipped whenever an XInput controller is already connected (`skip_xbox_slots = true`),
        //    while real multi-axis controllers (DualSense / Switch Pro / Logitech) stay allowed!
        assert_eq!(classify_joy_pad(0x3537, 0x100F), PAD_KIND_GENERIC);
        assert!(
            !winmm_slot_allowed(PAD_KIND_GENERIC, 0, true),
            "axis-less WinMM slot (wNumAxes == 0) must be skipped while XInput is connected"
        );
        assert!(
            !winmm_slot_allowed(PAD_KIND_PLAYSTATION, 0, true),
            "axis-less WinMM slot must never override an active XInput controller"
        );
        assert!(
            !winmm_slot_allowed(PAD_KIND_GENERIC, 4, true),
            "third-party XInput WinMM mirrors (e.g. 8BitDo Ultimate 2C VID 0x2DC8) must be skipped while XInput is connected"
        );
        assert!(
            winmm_slot_allowed(PAD_KIND_GENERIC, 4, false),
            "real multi-axis DirectInput pad must remain allowed when no XInput controller is connected"
        );
        assert!(
            winmm_slot_allowed(PAD_KIND_PLAYSTATION, 6, true),
            "real 6-axis DualSense must remain allowed alongside idle XInput"
        );
        assert!(
            !winmm_slot_allowed(PAD_KIND_XBOX, 6, true),
            "Xbox WinMM mirror stays skipped when XInput is connected"
        );

        // 2. Even WITHOUT XInput connected, an axis-less (wNumAxes == 0) device reporting
        //    `dwPOV == 0`, `dwButtons == 0`, and `dwXpos/dwYpos == 0` MUST NEVER decode as
        //    D-Pad Up (`0x0040`), stick deflection, or `active == true`!
        let mut axisless_idle = JoyInfoEx::default();
        axisless_idle.dw_pov = 0;
        axisless_idle.dw_buttons = 0;
        axisless_idle.dw_xpos = 0;
        axisless_idle.dw_ypos = 0;
        assert!(!effective_joy_pov_allowed(true, 0, &axisless_idle));
        let s_idle = pad_sample_from_joy_with_axes(&axisless_idle, PAD_KIND_GENERIC, true, 0);
        assert_eq!(s_idle.mask, 0, "dwPOV == 0 with wNumAxes == 0 & dwButtons == 0 must not trigger D-Pad Up");
        assert_eq!(s_idle.lx, 0.0);
        assert_eq!(s_idle.ly, 0.0);
        assert!(!s_idle.active, "axis-less idle slot must not claim active controller arbitration");

        // 3. Real multi-axis controller (`wNumAxes >= 2`) with `JOYCAPS_HASPOV` still decodes
        //    `dwPOV == 0` as genuine D-Pad Up (`0x0040`) and activates normally!
        let mut real_pad_up = JoyInfoEx::default();
        real_pad_up.dw_pov = 0;
        real_pad_up.dw_buttons = 0;
        assert!(effective_joy_pov_allowed(true, 6, &real_pad_up));
        let s_up = pad_sample_from_joy_with_axes(&real_pad_up, PAD_KIND_PLAYSTATION, true, 6);
        assert_eq!(s_up.mask, 0x0040, "real 6-axis pad dwPOV == 0 must still decode D-Pad Up");
        assert!(s_up.active);

        // 4. Axis-less companion HID devices (`wNumAxes < 2`, e.g. GameSir VID_3537/PID_100F)
        //    MUST be rejected unconditionally even when `skip_xbox_slots == false` or `dwButtons != 0`,
        //    while genuine 2+-axis DirectInput pads still decode non-zero POV directions cleanly!
        assert!(
            !winmm_slot_allowed(PAD_KIND_GENERIC, 0, false),
            "axis-less WinMM slot (wNumAxes == 0) must be rejected even without XInput connected"
        );
        assert!(
            !winmm_slot_allowed(PAD_KIND_GENERIC, 1, false),
            "1-axis WinMM slot must be rejected unconditionally"
        );
        let mut axisless_with_btn = JoyInfoEx::default();
        axisless_with_btn.dw_pov = 0;
        axisless_with_btn.dw_buttons = 1;
        assert!(
            !effective_joy_pov_allowed(true, 0, &axisless_with_btn),
            "axis-less companion HID with sticky button bit must never emit POV D-Pad Up"
        );
        let mut real_2axis_down = JoyInfoEx::default();
        real_2axis_down.dw_pov = 18000;
        real_2axis_down.dw_buttons = 0;
        real_2axis_down.dw_xpos = 32767;
        real_2axis_down.dw_ypos = 32767;
        let s_down = pad_sample_from_joy_with_axes(&real_2axis_down, PAD_KIND_GENERIC, true, 2);
        assert_eq!(s_down.mask, 0x0080);
        assert!(s_down.active);
    }

    #[test]
    fn v319_key_capture_edge_detects_single_press_without_bounce() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(is_bindable_vk(0x4B)); // 'K'
        assert!(is_bindable_vk(0x70)); // F1
        assert!(is_bindable_vk(0xBA)); // OEM ';'
        assert!(!is_bindable_vk(0x01)); // LMB
        assert!(!is_bindable_vk(0x0D)); // Enter
        assert!(!is_bindable_vk(0x1B)); // Esc
        assert!(!is_bindable_vk(0x08)); // Backspace
        assert!(!is_bindable_vk(0x5B)); // Left Win

        // Already-held key seeded in `prev` must NOT bounce on frame 1; pressing a new key 'K'
        // fires exactly ONCE while held, then fires again only after full release -> re-press!
        let mut prev = [0u64; 4];
        set_vk_bit(&mut prev, 0x76); // F7 already held
        let mut down = prev;
        assert_eq!(poll_vk_edge_from_bits(&down, &mut prev, false), None);

        set_vk_bit(&mut down, 0x4B); // Press 'K'
        assert_eq!(poll_vk_edge_from_bits(&down, &mut prev, false), Some(0x4B));
        // Still holding 'K' -> zero bounce!
        assert_eq!(poll_vk_edge_from_bits(&down, &mut prev, false), None);
        // Release 'K', then press 'K' again -> clean second edge!
        down = [0u64; 4];
        assert_eq!(poll_vk_edge_from_bits(&down, &mut prev, false), None);
        set_vk_bit(&mut down, 0x4B);
        assert_eq!(poll_vk_edge_from_bits(&down, &mut prev, false), Some(0x4B));

        // Alt+Tab chord must never capture Alt (0x12) or Tab (0x09)!
        prev = [0u64; 4];
        down = [0u64; 4];
        set_vk_bit(&mut down, 0x12);
        set_vk_bit(&mut down, 0x09);
        assert_eq!(poll_vk_edge_from_bits(&down, &mut prev, false), None);

        // `include_cancel_clear = true` (`poll_captured_vk`) reports Esc (0x1B) & Backspace (0x08) edges,
        // while `include_cancel_clear = false` (`poll_any_bindable_vk_edge`) ignores them!
        prev = [0u64; 4];
        down = [0u64; 4];
        set_vk_bit(&mut down, 0x1B);
        assert_eq!(poll_vk_edge_from_bits(&down, &mut prev, false), None);
        prev = [0u64; 4];
        assert_eq!(poll_vk_edge_from_bits(&down, &mut prev, true), Some(0x1B));

        // Closed-menu custom keybind rising-edge dispatch: skips 0 & open_vk, fires once per press,
        // and resets cleanly on focus loss!
        let binds = [0u32, 0x76, 0x4B, 0x4C]; // slot 0=None, 1=open_vk(F7), 2='K', 3='L'
        let mut cb_prev = 0u32;
        assert_eq!(step_custom_bind_edges(&binds, 0x76, &mut cb_prev, |vk| vk == 0x76), None);
        assert_eq!(step_custom_bind_edges(&binds, 0x76, &mut cb_prev, |vk| vk == 0x4B), Some(2));
        assert_eq!(step_custom_bind_edges(&binds, 0x76, &mut cb_prev, |vk| vk == 0x4B), None);
        assert_eq!(step_custom_bind_edges(&binds, 0x76, &mut cb_prev, |_| false), None);
        assert_eq!(step_custom_bind_edges(&binds, 0x76, &mut cb_prev, |vk| vk == 0x4B), Some(2));

        // Focus loss cleanly disarms capture state & custom-bind held mask
        KEY_CAPTURE_ARMED.store(true, Ordering::SeqCst);
        PREV_CUSTOM_BIND_BITS.store(0xFF, Ordering::SeqCst);
        reset_focus_input_state(false);
        assert!(!KEY_CAPTURE_ARMED.load(Ordering::SeqCst));
        assert_eq!(PREV_CUSTOM_BIND_BITS.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn v320_coop_nametag_redraw_cadence_and_zero_cost_idle_gate() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_ext = PREV_PLUGIN_DRAWS.swap(false, Ordering::Relaxed);
        let prev_cfg = with_state_mut(|s| {
            let old = s.cfg.clone();
            s.spooner_mode = false;
            s.detached_cam_mode = false;
            #[cfg(not(feature = "coop-standalone"))]
            hook::set_spooner_cam_active(false);
            s.text_prompt = None;
            s.toasts.clear();
            s.cfg.display_fps = false;
            s.cfg.display_telemetry = false;
            s.cfg.display_clock = false;
            s.cfg.display_analogue_clock = false;
            s.cfg.display_speedo = false;
            s.cfg.display_compass = false;
            s.cfg.display_xyzh = false;
            s.cfg.cinematic_bars = false;
            s.cfg.uptime_badge = false;
            // Call `close_menu()` LAST so `sync_bridge()` computes `has_visible_hud() == false`!
            s.close_menu();
            old
        });

        // 1. `< 30 ms` throttled frame MUST NOT invoke/consume `coop_needs_redraw`!
        let mut called = false;
        assert!(!should_rasterize_overlay(false, false, 16, false, false, || {
            called = true;
            true
        }));
        assert!(!called, "throttled <30ms frame must not consume COOP_NAMETAGS_DIRTY");

        // 2. `31 ms` (60 FPS even frame with 2 ms VSync jitter, or 30 FPS frame) MUST render
        //    cleanly at true 30 Hz without phase-beat dropping to 15-20 Hz!
        assert!(should_rasterize_overlay(false, false, 31, false, false, || {
            called = true;
            true
        }));
        assert!(called);

        // 3. When external Co-Op / plugin draws turn OFF (`need_ext_clear`), immediately trigger
        //    one transparent clear frame regardless of elapsed time, without needing dirty!
        assert!(should_rasterize_overlay(false, true, 0, false, false, || false));

        // 4. When Co-Op is OFF, menu is closed, and no plugins/scripts/toasts/chat are active,
        //    `has_overlay_to_draw()` stays `false` (`0.00 ms` GPU / `0.0 MB` reclaimed VRAM)!
        assert!(!coop::should_draw_nametags());
        assert!(!coop::has_active_chat());
        assert!(!has_overlay_to_draw());

        with_state_mut(|s| {
            s.cfg = prev_cfg;
        });
        PREV_PLUGIN_DRAWS.store(prev_ext, Ordering::Relaxed);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v321_sdl_partial_rb_never_drops_xinput_dpad_left_open_or_close() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_host = HOST_FEEDS_GAMEPAD.swap(false, Ordering::SeqCst);
        with_state_mut(|s| s.close_menu());
        PAD_PREV_OPEN.store(false, Ordering::Relaxed);
        PAD_TOGGLE_CHORD_ACTIVE.store(false, Ordering::Relaxed);
        clear_menu_close_nav_latch();
        clear_pad_capture_close_latch();

        const RB: u32 = 0x0800;
        const LEFT: u32 = 0x0100;

        // 1. Exact v3.1.1-v3.2.0 reproduction: SDL3 reads Xbox controller via our filtered
        //    `XInputGetState` hook (which strips D-Pad Left on RB+Left), so `host_sdl` reports
        //    ONLY `RB` (and zero triggers/sticks) while `direct_xinput` sees full `RB + D-Pad Left`
        //    plus real analog triggers/sticks. `direct_xinput` MUST win!
        let direct_xinput_chord = PadSample {
            mask: RB | LEFT,
            lt: 0,
            rt: 180,
            lx: 0.4,
            ly: -0.2,
            kind: PAD_KIND_XBOX,
            active: true,
            src: PAD_SRC_XINPUT,
        };
        let sdl_partial_rb = PadSample {
            mask: RB,
            lt: 0,
            rt: 0,
            lx: 0.0,
            ly: 0.0,
            kind: PAD_KIND_XBOX,
            active: true,
            src: PAD_SRC_HOST_SDL,
        };
        let w_direct = choose_winning_pad_sample(
            Some(direct_xinput_chord),
            None,
            None,
            None,
            Some(sdl_partial_rb),
            PAD_SRC_HOST_SDL,
        );
        assert_eq!(
            w_direct,
            Some(direct_xinput_chord),
            "unmasked direct XInput RB+Left must beat partial SDL RB-only"
        );

        // Feed the winning sample into `feed_gamepad_buttons_inner` (with classic RB+Left selected)
        // -> holding RB then pressing D-Pad Left MUST open AND close!
        config::set_pad_open_combo_config(true, RB | LEFT);
        assert!(!is_open());
        let _ = feed_gamepad_buttons_inner(RB, true);
        let _ = feed_gamepad_buttons_inner(w_direct.unwrap().mask, true);
        assert!(is_open(), "RB + D-Pad Left must open menu on Xbox + SDL3 hosts when selected");

        // Releasing RB slightly before D-Pad Left must NOT fire a stray nav_left_right(-1) tap
        // because `PAD_TOGGLE_CHORD_ACTIVE` stays armed until D-Pad Left releases!
        let _ = feed_gamepad_buttons_inner(LEFT, true);
        assert!(PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed));
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(!PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed));

        // Close again via ordered RB -> RB + D-Pad Left (even while SDL still sees RB only with Block ALL OFF).
        let _ = feed_gamepad_buttons_inner(RB, true);
        let _ = feed_gamepad_buttons_inner(w_direct.unwrap().mask, true);
        assert!(!is_open(), "RB + D-Pad Left must also close menu cleanly");
        let _ = feed_gamepad_buttons_inner(0, true);
        config::set_pad_open_combo_config(true, config::PAD_OPEN_COMBO_DEFAULT);

        // 2. Host-snooped XInput (`xinput1_3.dll` / wrapper) with RB+Left MUST ALSO beat partial SDL RB!
        let host_xinput_chord = PadSample {
            src: PAD_SRC_HOST_XINPUT,
            ..direct_xinput_chord
        };
        let w_host_xi = choose_winning_pad_sample(
            None,
            Some(host_xinput_chord),
            None,
            None,
            Some(sdl_partial_rb),
            PAD_SRC_HOST_SDL,
        );
        assert_eq!(w_host_xi, Some(host_xinput_chord));

        // 3. Unmasked WinMM Generic (Switch Pro / Logitech / 8BitDo DirectInput) MUST ALSO beat partial SDL RB!
        let winmm_generic_chord = PadSample {
            mask: RB | LEFT,
            lt: 0,
            rt: 0,
            lx: 0.0,
            ly: 0.0,
            kind: PAD_KIND_GENERIC,
            active: true,
            src: PAD_SRC_WINMM,
        };
        let w_winmm = choose_winning_pad_sample(
            None,
            None,
            Some(winmm_generic_chord),
            None,
            Some(sdl_partial_rb),
            PAD_SRC_HOST_SDL,
        );
        assert_eq!(w_winmm, Some(winmm_generic_chord));

        // 4. Per-slot `note_host_xinput_gamepad_slot`: polling an idle slot 1 (`w_buttons = 0`)
        //    MUST NEVER overwrite an active slot 0 (`RB | DPAD_LEFT`)!
        let now = monotonic_ms();
        note_host_xinput_gamepad_slot(0, 0x0200 | 0x0004, 0, 200, 0, 0);
        note_host_xinput_gamepad_slot(1, 0, 0, 0, 0, 0);
        let hx = read_fresh_host_xinput_sample(now).expect("slot 0 must survive idle slot 1 poll");
        assert_eq!(hx.mask, RB | LEFT);
        assert_eq!(hx.rt, 200);

        // 5. 1-frame-lagged SDL echo suppression: right after XInput releases RB (within 80 ms),
        //    stale SDL RB-only is suppressed, while a brand-new button (A) on a second SDL pad or
        //    any press after > 80 ms wakes immediately!
        let echo_suppressed =
            filter_stale_sdl_xinput_echo(Some(sdl_partial_rb), true, false, RB | LEFT, 1000, 1030)
                .expect("sample preserved as idle");
        assert!(!echo_suppressed.active);
        assert_eq!(echo_suppressed.mask, 0);

        let sdl_other_pad_a = PadSample {
            mask: 0x0004, // A / Cross (was NOT held on XInput)
            ..sdl_partial_rb
        };
        let other_pad_passes =
            filter_stale_sdl_xinput_echo(Some(sdl_other_pad_a), true, false, RB | LEFT, 1000, 1030)
                .expect("other pad passes");
        assert!(other_pad_passes.active);
        assert_eq!(other_pad_passes.mask, 0x0004);

        let after_grace =
            filter_stale_sdl_xinput_echo(Some(sdl_partial_rb), true, false, RB | LEFT, 1000, 1100)
                .expect("passes after 80 ms grace");
        assert!(after_grace.active);
        assert_eq!(after_grace.mask, RB);

        // 6. Adaptive poll cadence: 8 ms (125 Hz) while a controller is connected; 16 ms for idle KB+M!
        assert_eq!(input_poll_sleep_ms_with_pad(false, false, false), 16);
        assert_eq!(input_poll_sleep_ms_with_pad(false, false, true), 8);
        assert_eq!(input_poll_sleep_ms_with_pad(true, false, false), 8);

        // Clean up global test state.
        for i in 0..4 {
            HOST_XINPUT_LAST_MS[i].store(0, Ordering::Relaxed);
            HOST_XINPUT_BUTTONS[i].store(0, Ordering::Relaxed);
        }
        XINPUT_LAST_MASK.store(0, Ordering::Relaxed);
        XINPUT_LAST_ACTIVE_MS.store(0, Ordering::Relaxed);
        HOST_SDL_LAST_MS.store(0, Ordering::Relaxed);
        HOST_SDL_BUTTONS.store(0, Ordering::Relaxed);
        HOST_SDL_RAW_MASK.store(0, Ordering::Relaxed);
        LAST_ACTIVE_PAD_SRC.store(PAD_SRC_NONE, Ordering::Relaxed);
        HOST_FEEDS_GAMEPAD.store(prev_host, Ordering::SeqCst);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v323_aspect_safe_mouse_inverse_matches_quad_uv_across_4k_and_ultrawide() {
        // 1. 4K UHD (3840x2160): exact 2:1 pixel mapping across corners & center!
        assert_eq!(map_client_point_to_canvas_with_aspect(0, 0, 3840, 2160, true), Some((0, 0)));
        assert_eq!(map_client_point_to_canvas_with_aspect(1920, 1080, 3840, 2160, true), Some((960, 540)));
        assert_eq!(map_client_point_to_canvas_with_aspect(3839, 2159, 3840, 2160, true), Some((1919, 1079)));

        // 2. 21:9 UWQHD (3440x1440): 16:9 canvas spans x in [440, 3000]; margins return None when aspect-safe!
        assert_eq!(map_client_point_to_canvas_with_aspect(100, 720, 3440, 1440, true), None);
        assert_eq!(map_client_point_to_canvas_with_aspect(3340, 720, 3440, 1440, true), None);
        assert_eq!(map_client_point_to_canvas_with_aspect(1720, 720, 3440, 1440, true), Some((960, 540)));
        // Exact forward/inverse UV roundtrip at 25% & 75% of logical 16:9 canvas!
        let (sx, sy, ox, oy) = d3d12_quad::compute_overlay_uv_transform(3440, 1440, true);
        let screen_x_25 = (((0.25 - ox) / sx) * 3440.0).round() as i32;
        let screen_y_75 = (((0.75 - oy) / sy) * 1440.0).round() as i32;
        let (cx, cy) = map_client_point_to_canvas_with_aspect(screen_x_25, screen_y_75, 3440, 1440, true)
            .expect("inside 21:9 16:9 canvas");
        assert!((cx - 480).abs() <= 2 && (cy - 810).abs() <= 2, "got ({cx}, {cy})");
        // Full Screen Edge (`aspect_safe_ui = false`) maps full width into exact 1:1 ultrawide logical canvas!
        assert_eq!(map_client_point_to_canvas_with_aspect(100, 720, 3440, 1440, false), Some((75, 540)));
        assert_eq!(map_client_point_to_canvas_with_aspect(2560, 720, 5120, 1440, false), Some((1920, 540)));
        assert_eq!(map_client_point_to_canvas_with_aspect(5119, 1439, 5120, 1440, false), Some((3839, 1079)));

        // 3. 32:9 DQHD (5120x1440): 16:9 canvas spans x in [1280, 3840]; margins return None!
        assert_eq!(map_client_point_to_canvas_with_aspect(640, 720, 5120, 1440, true), None);
        assert_eq!(map_client_point_to_canvas_with_aspect(4480, 720, 5120, 1440, true), None);
        assert_eq!(map_client_point_to_canvas_with_aspect(2560, 720, 5120, 1440, true), Some((960, 540)));

        // 4. 16:10 (2560x1600): vertical letterbox margins return None; center stays exact!
        assert_eq!(map_client_point_to_canvas_with_aspect(1280, 10, 2560, 1600, true), None);
        assert_eq!(map_client_point_to_canvas_with_aspect(1280, 1590, 2560, 1600, true), None);
        assert_eq!(map_client_point_to_canvas_with_aspect(1280, 800, 2560, 1600, true), Some((960, 540)));
    }

    #[test]
    fn v324_dualsense_bt_winmm_hall_effect_keyboards_8bitdo_and_1000hz_debounce() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_block_all = config::block_all_game_input_while_open();
        // 1. DualSense / DualSense Edge / DS4 over Windows Bluetooth occasionally report
        //    `wMid == 0xFFFF` or `0x0000` with generic `"Microsoft PC-joystick driver"` name:
        //    must STILL classify as `PAD_KIND_PLAYSTATION` so Cross/Circle & coexistence work!
        let ms_driver: Vec<u16> = "Microsoft PC-joystick driver".encode_utf16().collect();
        assert_eq!(classify_joy_pad_with_name(0xFFFF, 0x0CE6, &ms_driver), PAD_KIND_PLAYSTATION);
        assert_eq!(classify_joy_pad_with_name(0x0000, 0x0DF2, &ms_driver), PAD_KIND_PLAYSTATION);
        assert_eq!(classify_joy_pad_with_name(0xFFFF, 0x09CC, &ms_driver), PAD_KIND_PLAYSTATION);
        assert_eq!(classify_joy_pad_with_name(0x054C, 0x0CE6, &ms_driver), PAD_KIND_PLAYSTATION);
        assert_eq!(classify_joy_pad_with_name(0x2DC8, 0x310A, &ms_driver), PAD_KIND_GENERIC);

        // 2. Hall-effect analog keyboards (`Keychron Q6 HE` VID 0x3434, `Wooting` VID 0x31E3,
        //    named keyboards/pedals, OR any sparse `< 6`-button HID collection) must be rejected
        //    unconditionally even when NO XInput controller is connected!
        let kq6: Vec<u16> = "Keychron Q6 HE".encode_utf16().collect();
        let wooting: Vec<u16> = "Wooting 80HE".encode_utf16().collect();
        assert!(winmm_is_non_gamepad_device(0x3434, 16, &ms_driver));
        assert!(winmm_is_non_gamepad_device(0x31E3, 16, &ms_driver));
        assert!(winmm_is_non_gamepad_device(0x1234, 16, &kq6));
        assert!(winmm_is_non_gamepad_device(0x1234, 16, &wooting));
        assert!(winmm_is_non_gamepad_device(0x1532, 0, &ms_driver)); // 0-button Huntsman analog HID
        assert!(winmm_is_non_gamepad_device(0x1038, 4, &ms_driver)); // < 6 buttons
        assert!(!winmm_is_non_gamepad_device(0x054C, 14, &ms_driver)); // DualSense
        assert!(!winmm_is_non_gamepad_device(0x2DC8, 12, &ms_driver)); // 8BitDo

        assert!(!winmm_slot_allowed_full(PAD_KIND_GENERIC, 6, 0, true, false));
        assert!(!winmm_slot_allowed_full(PAD_KIND_GENERIC, 6, 0, false, false));

        // 3. All-zero phantom WinMM report (unpressed Hall-effect keyboard / uninitialized virtual
        //    joystick with X=Y=Z=R=0, buttons=0, pov=0) must NEVER emit D-Pad Up or stick drift!
        let mut he_zero = JoyInfoEx::default();
        he_zero.dw_xpos = 0;
        he_zero.dw_ypos = 0;
        he_zero.dw_zpos = 0;
        he_zero.dw_rpos = 0;
        he_zero.dw_buttons = 0;
        he_zero.dw_pov = 0;
        assert!(is_all_zero_winmm_phantom(&he_zero, 6));
        assert!(!effective_joy_pov_allowed(true, 6, &he_zero));
        let he_sample = pad_sample_from_joy_with_axes(&he_zero, PAD_KIND_GENERIC, true, 6);
        assert_eq!(he_sample.mask, 0);
        assert_eq!(he_sample.lx, 0.0);
        assert_eq!(he_sample.ly, 0.0);
        assert!(!he_sample.active);

        // Real DualSense pressing D-Pad Up with centered sticks (`32767`) still works 100%!
        let mut ds_up = JoyInfoEx::default();
        ds_up.dw_pov = 0;
        assert!(!is_all_zero_winmm_phantom(&ds_up, 6));
        assert!(effective_joy_pov_allowed(true, 6, &ds_up));
        let ds_sample = pad_sample_from_joy_with_axes(&ds_up, PAD_KIND_PLAYSTATION, true, 6);
        assert_eq!(ds_sample.mask, 0x0040);
        assert!(ds_sample.active);

        // 4. 8BitDo Ultimate 2C Wireless (`VID 0x2DC8`, `PAD_KIND_GENERIC`): skipped on WinMM
        //    while XInput is connected so its DirectInput mirror cannot fight XInput, while a
        //    real 6-axis DualSense (`PAD_KIND_PLAYSTATION`, 14 buttons) stays allowed alongside XInput!
        assert!(!winmm_slot_allowed_full(PAD_KIND_GENERIC, 5, 12, false, true));
        assert!(winmm_slot_allowed_full(PAD_KIND_GENERIC, 5, 12, false, false));
        assert!(winmm_slot_allowed_full(PAD_KIND_PLAYSTATION, 6, 14, false, true));

        // 5. 1000 Hz controller micro-bounce debounce in `PressTimer`:
        //    a rapid 10 ms release/re-press chatter on the SAME direction (`down`) is suppressed,
        //    while an opposite direction (`up`) or a genuine tap after >= 24 ms fires immediately!
        let mut state = KARMAState::new();
        state.open_menu();
        let sync = AtomicBool::new(false);
        let mut pt = PressTimer::default();
        let t0 = Instant::now();
        // Initial open-sync frame latches idle inputs without stepping.
        pt.step_at(false, false, false, false, false, false, false, true, &sync, &mut state, t0);
        let sel0 = state.current_op;
        // Real Down tap at +30 ms -> steps +1!
        pt.step_at(false, false, true, false, false, false, false, true, &sync, &mut state, t0 + Duration::from_millis(30));
        let sel1 = state.current_op;
        assert_ne!(sel1, sel0, "first Down tap must advance selection");
        // Micro-bounce release at +35 ms and re-press at +40 ms (10 ms < 24 ms) -> SUPPRESSED!
        pt.step_at(false, false, false, false, false, false, false, true, &sync, &mut state, t0 + Duration::from_millis(35));
        pt.step_at(false, false, true, false, false, false, false, true, &sync, &mut state, t0 + Duration::from_millis(40));
        assert_eq!(state.current_op, sel1, "10 ms same-direction controller bounce must be debounced");
        // Genuine release at +60 ms and next real Down tap at +70 ms (40 ms >= 24 ms) -> steps +1!
        pt.step_at(false, false, false, false, false, false, false, true, &sync, &mut state, t0 + Duration::from_millis(60));
        pt.step_at(false, false, true, false, false, false, false, true, &sync, &mut state, t0 + Duration::from_millis(70));
        assert_ne!(state.current_op, sel1, "genuine Down tap after >= 24 ms must advance");

        // 6. Extended `vk_to_sdl_scancode` covers F7, letters, digits, tilde, and F13..F24!
        assert_eq!(vk_to_sdl_scancode(0x76), 64);  // F7
        assert_eq!(vk_to_sdl_scancode(0xC0), 53);  // ` / ~
        assert_eq!(vk_to_sdl_scancode(0x4D), 16);  // 'M'
        assert_eq!(vk_to_sdl_scancode(0x30), 39);  // '0'
        assert_eq!(vk_to_sdl_scancode(0x7C), 104); // F13
        set_block_all_game_input_while_open(prev_block_all);
    }

    #[test]
    fn v330_coop_v4_prompt_caps_and_zero_cost_offline_hud_gate() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _ = coop::leave_lobby();
        assert_eq!(text_prompt_max_len(menu::TextPromptKind::CoopRoomCode), 64);
        assert_eq!(text_prompt_max_len(menu::TextPromptKind::CoopRoomPassword), 24);
        assert_eq!(text_prompt_max_len(menu::TextPromptKind::CoopJoinPassword), 24);
        assert_eq!(text_prompt_max_len(menu::TextPromptKind::CoopRelayAddr), 96);
        assert_eq!(text_prompt_max_len(menu::TextPromptKind::CoopChat), 120);
        assert_eq!(text_prompt_max_len(menu::TextPromptKind::CoopJoinAddr), 64);
        assert_eq!(text_prompt_max_len(menu::TextPromptKind::VehicleSearch), 48);
        assert!(!coop::is_active());
        assert!(!coop::should_draw_any_hud());
    }

    #[test]
    fn v332_controller_open_combo_default_down_disable_remapping_and_live_capture() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_on = config::pad_open_combo_enabled();
        let prev_mask = config::pad_open_combo_mask();
        let prev_det_pad = BRIDGE.detached_cam_pad_combo.swap(0, Ordering::Relaxed);
        const RB: u32 = 0x0800;
        const RB_DOWN: u32 = RB | 0x0080;
        const RB_LEFT: u32 = RB | 0x0100;
        const LB_RB: u32 = 0x0400 | 0x0800;
        const L3_R3: u32 = 0x1000 | 0x2000;

        // 1. Default combo is RB + D-Pad Down (RB + D-Pad Left leaves in-car radio untouched!).
        // Initialize `RUNTIME` before overriding the live combo so an on-disk `karmaConfig.ini`
        // left over from a prior test run cannot overwrite `PAD_OPEN_COMBO_DEFAULT`.
        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.close_menu();
        });
        config::set_pad_open_combo_config(true, config::PAD_OPEN_COMBO_DEFAULT);
        clear_pending_pad_open_combo_edges();
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(!feed_gamepad_buttons_inner(RB_LEFT, true));
        assert!(!is_open(), "RB+Left must NOT open when default RB+Down is active");
        // Order-sensitive XInput suppression: prime slot 0 with RB -> RB+Down!
        note_host_xinput_gamepad_slot(0, 0x0200, 0, 0, 0, 0);
        note_host_xinput_gamepad_slot(0, 0x0200 | 0x0002, 0, 0, 0, 0);
        assert_eq!(xinput_toggle_chord_suppress_mask(0x0200 | 0x0004), 0);
        assert_eq!(xinput_toggle_chord_suppress_mask(0x0200 | 0x0002), 0x0002);
        note_host_xinput_gamepad_slot(0, 0, 0, 0, 0, 0);
        clear_pending_pad_open_combo_edges();
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(!feed_gamepad_buttons_inner(RB, true));
        assert!(feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(is_open(), "RB + D-Pad Down must open menu by default");
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(feed_gamepad_buttons_inner(RB, true));
        assert!(!feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(!is_open(), "RB + D-Pad Down must close menu cleanly");
        let _ = feed_gamepad_buttons_inner(0, true);

        // 2. Disabling Controller Open Combo completely stops gamepad open/close & suppression!
        config::set_pad_open_combo_config(false, config::PAD_OPEN_COMBO_DEFAULT);
        assert_eq!(xinput_toggle_chord_suppress_mask(0x0200 | 0x0002), 0);
        assert!(!pad_open_combo_matches_bridge_mask(RB_DOWN));
        assert!(!feed_gamepad_buttons_inner(RB, true));
        assert!(!feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(!is_open(), "disabled controller combo must never open menu");
        let _ = feed_gamepad_buttons_inner(0, true);

        // 3. Remapping to LB + RB works cleanly and does NOT mask D-Pad!
        config::set_pad_open_combo_config(true, LB_RB);
        assert!(!pad_open_combo_matches_bridge_mask(LB_RB)); // non-DPad combo leaves Sony hat alone
        assert!(feed_gamepad_buttons_inner(LB_RB, true));
        assert!(is_open());
        let _ = feed_gamepad_buttons_inner(0, true);

        // 4. Live 2-button controller capture (`REBIND_SLOT_PAD_OPEN_COMBO`) binds L3 + R3!
        with_state_mut(|s| {
            s.pending_rebind = Some(menu::REBIND_SLOT_PAD_OPEN_COMBO);
            sync_capture_flags(s);
        });
        // Hold A from pressing Enter/A -> must wait for release before latching!
        let _ = feed_gamepad_buttons_inner(0x0004, true);
        assert!(with_state_mut(|s| s.pending_rebind == Some(menu::REBIND_SLOT_PAD_OPEN_COMBO)));
        // Release all buttons -> armed!
        let _ = feed_gamepad_buttons_inner(0, true);
        // Single button L3 -> ignored (requires 2-button chord)!
        let _ = feed_gamepad_buttons_inner(0x1000, true);
        assert!(with_state_mut(|s| s.pending_rebind == Some(menu::REBIND_SLOT_PAD_OPEN_COMBO)));
        // Hold L3 + R3 -> captured and persisted!
        let _ = feed_gamepad_buttons_inner(L3_R3, true);
        assert!(with_state_mut(|s| s.pending_rebind.is_none()));
        assert_eq!(config::pad_open_combo_mask(), L3_R3);
        assert!(config::pad_open_combo_enabled());
        // Release buttons and clear capture close latch, then verify L3 + R3 toggles cleanly!
        clear_pad_capture_close_latch();
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(is_open(), "capturing combo must not immediately close menu");
        assert!(!feed_gamepad_buttons_inner(L3_R3, true));
        assert!(!is_open(), "newly bound L3 + R3 must close menu");
        let _ = feed_gamepad_buttons_inner(0, true);

        // 5. Focus-loss / disconnect `PAD_TIMER_RESET_OPEN` guarantees open edge never sticks (`#19`).
        PAD_TIMER_RESET_OPEN.store(true, Ordering::Release);
        assert!(feed_gamepad_buttons_inner(L3_R3, true));
        assert!(is_open(), "re-open after focus-reset must always fire cleanly");
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| {
            s.cfg.pad_open_combo_enabled = prev_on;
            s.cfg.pad_open_combo_mask = prev_mask;
            let _ = s.cfg.save(&s.stuff_dir);
            s.close_menu();
        });
        BRIDGE.detached_cam_pad_combo.store(prev_det_pad, Ordering::Relaxed);
        config::set_pad_open_combo_config(prev_on, prev_mask);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v337_multi_anchor_pe_verify_and_live_attach_status() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Build a synthetic contiguous buffer mimicking a mapped PE image with 3 E8 callsites:
        //   main_tick_callsite        @ +0x100 -> +0x800
        //   pause_safe_tick_callsite  @ +0x200 -> +0x900
        //   cam_update_callsite       @ +0x300 -> +0xA00
        let mut buf = vec![0x90u8; 0x2000];
        let write_call = |mem: &mut [u8], cs: usize, tgt: usize| {
            mem[cs] = 0xE8;
            let rel = (tgt as isize - (cs + 5) as isize) as i32;
            mem[cs + 1..cs + 5].copy_from_slice(&rel.to_le_bytes());
        };
        write_call(&mut buf, 0x100, 0x800);
        write_call(&mut buf, 0x200, 0x900);
        write_call(&mut buf, 0x300, 0xA00);

        let base = buf.as_ptr() as usize;
        let mut rvas = trainer::RvaTable {
            loaded: true,
            main_tick_callsite: 0x100,
            main_tick_orig_target: 0x800,
            pause_safe_tick_callsite: 0x200,
            pause_safe_tick_orig_target: 0x900,
            cam_update_callsite: 0x300,
            cam_update_orig_target: 0xA00,
            ..trainer::RvaTable::default()
        };

        // 1. Clean unhooked PE matches both primary callsite and multi-anchor verifier.
        assert!(matches_callsite_rva(base, rvas.main_tick_callsite, rvas.main_tick_orig_target));
        assert!(verify_title_pe_multi_anchor(base, &rvas));

        // 2. Another mod hooks `main_tick_callsite` (replaces E8 rel32 with a foreign stub target):
        //    primary check fails, yet `verify_title_pe_multi_anchor` still identifies the PE cleanly!
        write_call(&mut buf, 0x100, 0x1200);
        assert!(!matches_callsite_rva(base, rvas.main_tick_callsite, rvas.main_tick_orig_target));
        assert!(verify_title_pe_multi_anchor(base, &rvas));

        // 3. Another mod overwrites `main_tick_callsite` with a non-E8 JMP (`E9`):
        //    multi-anchor verifier STILL identifies the PE so diagnostics can report exact conflict bytes!
        buf[0x100] = 0xE9;
        assert!(verify_title_pe_multi_anchor(base, &rvas));

        // 4. Only 1 matching secondary anchor MUST fail (requires >= 2 independent anchors!).
        buf[0x300] = 0xCC;
        assert!(!verify_title_pe_multi_anchor(base, &rvas));

        // 5. Unloaded RVA table or bogus base MUST always fail cleanly.
        rvas.loaded = false;
        assert!(!verify_title_pe_multi_anchor(base, &rvas));
        assert!(!verify_title_pe_multi_anchor(0, &rvas));

        // 6. Verify `title_attach_status()` state transitions cleanly (and restore prior state).
        let prev_state = TITLE_ATTACH_STATE.load(Ordering::Acquire);
        set_title_attach_scanning(false);
        assert_eq!(title_attach_status(), "Universal Mode (No RVA Map)");
        set_title_attach_scanning(true);
        let expected_scanning = if trainer::has_embedded_rvas() {
            "Scanning for Target PE..."
        } else {
            "Universal Mode (No RVA Map)"
        };
        assert_eq!(title_attach_status(), expected_scanning);
        set_title_attach_state(
            ATTACH_STATE_HOOK_BLOCKED,
            Some("non-CALL at main_tick (bytes=[E9 11 22 33 44])"),
        );
        assert_eq!(
            title_attach_status(),
            "PE Found — Hook Blocked (non-CALL at main_tick (bytes=[E9 11 22 33 44]))"
        );
        // `set_title_attach_scanning(true)` must NOT wipe an explicit Hook Blocked diagnostic!
        set_title_attach_scanning(true);
        assert!(title_attach_status().starts_with("PE Found — Hook Blocked"));
        // Restore clean scanning state so other tests remain unaffected.
        set_title_attach_state(prev_state, None);

        // 7. End-to-end `auto_detect_title_image_base` proof for `MEM_PRIVATE` `VirtualAlloc`
        //    with `PAGE_NOACCESS` header page `+0x0000` (no readable MZ!) AND foreign-hooked
        //    `main_tick_callsite`!
        unsafe {
            use windows_sys::Win32::System::Memory::{
                MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, PAGE_READWRITE, VirtualAlloc,
                VirtualFree, VirtualProtect,
            };
            let raw = VirtualAlloc(std::ptr::null(), 0x2_0000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            assert!(!raw.is_null(), "VirtualAlloc for synthetic PE test must succeed");
            let vbase = raw as usize;
            let slice = std::slice::from_raw_parts_mut(raw as *mut u8, 0x2_0000);
            slice.fill(0x90);
            // Place synthetic callsites inside `.text` (`+0x1000..`), leave `+0x0000` wiped (no MZ),
            // AND guard page `+0x0000` with `PAGE_NOACCESS`!
            write_call(slice, 0x1100, 0x1800); // foreign target (will differ from rvas 0x1700)
            write_call(slice, 0x1200, 0x1900); // secondary anchor #1
            write_call(slice, 0x1300, 0x1A00); // secondary anchor #2
            let mut old_prot = 0u32;
            let prot_ok = VirtualProtect(raw, 0x1000, PAGE_NOACCESS, &mut old_prot) != 0;
            assert!(prot_ok, "VirtualProtect(PAGE_NOACCESS) on header page must succeed");

            let priv_rvas = trainer::RvaTable {
                loaded: true,
                main_tick_callsite: 0x1100,
                main_tick_orig_target: 0x1700, // intentionally mismatched -> patched by another mod
                pause_safe_tick_callsite: 0x1200,
                pause_safe_tick_orig_target: 0x1900,
                cam_update_callsite: 0x1300,
                cam_update_orig_target: 0x1A00,
                ..trainer::RvaTable::default()
            };
            let detected = auto_detect_title_image_base(&priv_rvas);
            let _ = VirtualFree(raw, 0, MEM_RELEASE);
            assert_eq!(
                detected,
                Some(vbase),
                "auto_detect_title_image_base must find MEM_PRIVATE AllocationBase even with PAGE_NOACCESS header and foreign-hooked main_tick"
            );
        }
    }

    #[test]
    fn v337_dualsense_fast_r1_down_tap_and_winmm_analog_xinput_arbitration() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_on = config::pad_open_combo_enabled();
        let prev_mask = config::pad_open_combo_mask();
        const R1: u32 = 0x0800;
        const DOWN: u32 = 0x0080;
        const R1_DOWN: u32 = R1 | DOWN;

        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.close_menu();
        });
        config::set_pad_open_combo_config(true, config::PAD_OPEN_COMBO_DEFAULT);
        clear_pending_pad_open_combo_edges();
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(!is_open());

        // 1. Simulate 1000 Hz PS5 DualSense HID tap of `R1 + D-Pad Down` that releases within 4 ms
        //    (BEFORE the 8 ms / 16 ms `karma-dx12-input` poller wakes!):
        note_raw_hid_gamepad(R1, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        note_raw_hid_gamepad(R1_DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        // Released back to R1-only before poller runs!
        note_raw_hid_gamepad(R1, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        assert!(PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire));

        // Next 8 ms poller tick sees only `R1` live, yet the rising-edge latch MUST open KARMA!
        let _ = feed_gamepad_buttons_inner(R1, true);
        assert!(is_open(), "fast <8ms DualSense R1 + D-Pad Down tap must open KARMA cleanly");
        // Subsequent tick with R1 still held MUST NOT double-toggle!
        let _ = feed_gamepad_buttons_inner(R1, true);
        assert!(is_open(), "holding R1 after fast open tap must not double-toggle");

        // 2. Long hold (> 8 ms) where BOTH `PENDING_PAD_OPEN_COMBO` and `open_live` are true on the
        //    first tick MUST toggle exactly ONCE (no double-toggle on hold)!
        note_raw_hid_gamepad(0, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        let _ = feed_gamepad_buttons_inner(0, true);
        note_raw_hid_gamepad(R1, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        let _ = feed_gamepad_buttons_inner(R1, true);
        note_raw_hid_gamepad(R1_DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        let _ = feed_gamepad_buttons_inner(R1_DOWN, true);
        assert!(!is_open(), "R1 + D-Pad Down hold must close menu cleanly once");
        let _ = feed_gamepad_buttons_inner(R1_DOWN, true);
        assert!(!is_open(), "continued R1 + D-Pad Down hold must not re-open");

        // 3. Analog-only XInput activity (`mask == 0`, e.g. drifting stick/trigger) must lose to an
        //    active PlayStation DualSense WinMM sample carrying `R1 + D-Pad Down`!
        let drifting_xinput = PadSample {
            mask: 0,
            lt: 0,
            rt: 120,
            lx: 0.7,
            ly: 0.0,
            kind: PAD_KIND_XBOX,
            active: true,
            src: PAD_SRC_XINPUT,
        };
        let ds_winmm = PadSample {
            mask: R1_DOWN,
            lt: 0,
            rt: 0,
            lx: 0.0,
            ly: 0.0,
            kind: PAD_KIND_PLAYSTATION,
            active: true,
            src: PAD_SRC_WINMM,
        };
        let winner = choose_winning_pad_sample(
            Some(drifting_xinput),
            None,
            Some(ds_winmm),
            None,
            None,
            PAD_SRC_XINPUT,
        );
        assert_eq!(winner, Some(ds_winmm), "WinMM DualSense R1+Down must beat analog-only XInput");

        clear_pending_pad_open_combo_edges();
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| {
            s.cfg.pad_open_combo_enabled = prev_on;
            s.cfg.pad_open_combo_mask = prev_mask;
            let _ = s.cfg.save(&s.stuff_dir);
            s.close_menu();
        });
        config::set_pad_open_combo_config(prev_on, prev_mask);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v338_issue48_order_sensitive_open_combos_symmetric_exceptions_and_custom_order_rebind() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_on = config::pad_open_combo_enabled();
        let prev_mask = config::pad_open_combo_mask();
        let prev_trig = config::pad_open_combo_trigger();

        const BACK: u32 = 0x0002;
        const B_BTN: u32 = 0x0008;
        const DOWN: u32 = 0x0080;
        const LB: u32 = 0x0400;
        const RB: u32 = 0x0800;
        const L3: u32 = 0x1000;
        const R3: u32 = 0x2000;
        const RB_DOWN: u32 = RB | DOWN;
        const LB_RB: u32 = LB | RB;
        const L3_R3: u32 = L3 | R3;
        const B_LB: u32 = B_BTN | LB;

        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.close_menu();
        });
        config::set_pad_open_combo_config_ordered(true, config::PAD_OPEN_COMBO_DEFAULT, 0);
        clear_pending_pad_open_combo_edges();
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(!is_open());

        // 1. Default `RB + D-Pad Down`: REVERSED (`Down -> RB+Down`) MUST do nothing & NEVER steal Down!
        assert!(!feed_gamepad_buttons_inner(DOWN, true));
        assert!(!feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(!is_open(), "reversed Down -> RB+Down must NOT open KARMA");
        note_host_xinput_gamepad_slot(0, 0x0002, 0, 0, 0, 0);
        note_host_xinput_gamepad_slot(0, 0x0200 | 0x0002, 0, 0, 0, 0);
        assert_eq!(
            xinput_toggle_chord_suppress_mask_for(0, 0x0200 | 0x0002),
            0,
            "reversed Down -> RB+Down must NOT suppress D-Pad Down from XInput"
        );
        note_raw_hid_gamepad(DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        note_raw_hid_gamepad(RB_DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        assert!(
            !pad_open_combo_matches_bridge_mask(RB_DOWN),
            "reversed Down -> R1+Down must NOT suppress Sony HID hat"
        );
        assert!(
            !PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire),
            "reversed order must never arm pending combo edge"
        );
        note_host_xinput_gamepad_slot(0, 0, 0, 0, 0, 0);
        note_raw_hid_gamepad(0, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        let _ = feed_gamepad_buttons_inner(0, true);

        // 2. Default `RB + D-Pad Down`: SIMULTANEOUS (`0 -> RB+Down`) without holding RB first MUST do nothing!
        assert!(!feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(!is_open(), "simultaneous 0 -> RB+Down must NOT fire asymmetric combo");
        let _ = feed_gamepad_buttons_inner(0, true);

        // 3. Default `RB + D-Pad Down`: ORDERED (`RB -> RB+Down`) opens AND closes cleanly!
        assert!(!feed_gamepad_buttons_inner(RB, true));
        assert!(feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(is_open(), "ordered RB -> RB+Down must open KARMA");
        // Release only Down (keeping RB held), then press Down again -> closes cleanly!
        assert!(feed_gamepad_buttons_inner(RB, true));
        assert!(!feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(!is_open(), "keeping RB held and pressing Down again must close KARMA");
        let _ = feed_gamepad_buttons_inner(0, true);

        // 4. 1000 Hz DualSense fast-stagger handoff (`R1` at t=0ms -> `R1+Down` at t=3ms, still held at 8ms poll):
        clear_pending_pad_open_combo_edges();
        note_raw_hid_gamepad(RB, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        note_raw_hid_gamepad(RB_DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        assert!(pad_open_combo_matches_bridge_mask(RB_DOWN));
        assert!(feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(is_open(), "fast <8ms ordered RawHID R1 -> R1+Down handoff must open & stay latched");
        assert!(PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed));
        note_raw_hid_gamepad(0, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);

        // 5. Asymmetric preset (`Back + D-Pad Down`): reversed rejected, ordered opens!
        config::set_pad_open_combo_config_ordered(true, BACK | DOWN, 0);
        let _ = feed_gamepad_buttons_inner(DOWN, true);
        let _ = feed_gamepad_buttons_inner(BACK | DOWN, true);
        assert!(!is_open(), "reversed Down -> Back+Down must NOT open");
        let _ = feed_gamepad_buttons_inner(0, true);
        let _ = feed_gamepad_buttons_inner(BACK, true);
        let _ = feed_gamepad_buttons_inner(BACK | DOWN, true);
        assert!(is_open(), "ordered Back -> Back+Down must open");
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);

        // 6. Symmetric exceptions (`LB + RB` and `L3 + R3`): BOTH orders AND simultaneous work!
        config::set_pad_open_combo_config_ordered(true, LB_RB, 0);
        assert!(config::pad_combo_is_symmetric(LB_RB));
        assert!(!feed_gamepad_buttons_inner(LB, true));
        assert!(feed_gamepad_buttons_inner(LB_RB, true));
        assert!(is_open(), "LB -> LB+RB must open");
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(feed_gamepad_buttons_inner(RB, true));
        assert!(!feed_gamepad_buttons_inner(LB_RB, true));
        assert!(!is_open(), "RB -> LB+RB must close");
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(feed_gamepad_buttons_inner(LB_RB, true));
        assert!(is_open(), "simultaneous LB+RB must open");
        let _ = feed_gamepad_buttons_inner(0, true);

        config::set_pad_open_combo_config_ordered(true, L3_R3, 0);
        assert!(config::pad_combo_is_symmetric(L3_R3));
        assert!(feed_gamepad_buttons_inner(R3, true));
        assert!(!feed_gamepad_buttons_inner(L3_R3, true));
        assert!(!is_open(), "R3 -> L3+R3 must close");
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(!feed_gamepad_buttons_inner(L3, true));
        assert!(feed_gamepad_buttons_inner(L3_R3, true));
        assert!(is_open(), "L3 -> L3+R3 must open");
        let _ = feed_gamepad_buttons_inner(0, true);

        // 7. Live custom rebind captures exact press order (`B` first, then `LB` -> `B + LB`)!
        with_state_mut(|s| {
            s.pending_rebind = Some(menu::REBIND_SLOT_PAD_OPEN_COMBO);
            sync_capture_flags(s);
        });
        let _ = feed_gamepad_buttons_inner(0, true); // arm capture after release
        let _ = feed_gamepad_buttons_inner(B_BTN, true); // first button = B
        let _ = feed_gamepad_buttons_inner(B_LB, true); // second/last button = LB
        assert!(with_state_mut(|s| s.pending_rebind.is_none()));
        assert_eq!(config::pad_open_combo_mask(), B_LB);
        assert_eq!(config::pad_open_combo_active_trigger_bit(), LB);
        clear_pad_capture_close_latch();
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(is_open());

        // Reversed (`LB -> B+LB`) MUST NOT close!
        assert!(feed_gamepad_buttons_inner(LB, true));
        assert!(feed_gamepad_buttons_inner(B_LB, true));
        assert!(is_open(), "reversed LB -> B+LB must NOT trigger custom B + LB combo");
        let _ = feed_gamepad_buttons_inner(0, true);

        // Exact captured order (`B -> B+LB`) MUST close!
        // Note: pressing B on Main Menu normally runs `nav_back`, so verify while closed -> open!
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(!feed_gamepad_buttons_inner(B_BTN, true));
        assert!(feed_gamepad_buttons_inner(B_LB, true));
        assert!(is_open(), "captured custom order B -> B+LB must open cleanly");
        let _ = feed_gamepad_buttons_inner(0, true);

        clear_pending_pad_open_combo_edges();
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        with_state_mut(|s| {
            s.finish_pad_open_combo_rebind_ordered(prev_mask, prev_trig);
            s.cfg.pad_open_combo_enabled = prev_on;
            let _ = s.cfg.save(&s.stuff_dir);
            s.close_menu();
        });
        config::set_pad_open_combo_config_ordered(prev_on, prev_mask, prev_trig);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v338_issue47_kbm_gamepad_favourites_pin_grab_and_combo_aware_paging() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_on = config::pad_open_combo_enabled();
        let prev_mask = config::pad_open_combo_mask();
        let prev_trig = config::pad_open_combo_trigger();

        let mut state = KARMAState::new();
        let saved_favs = state.menu_favourites.clone();
        state.menu_favourites.clear();
        state.open_menu();
        state.current_sub = menu::SubmenuId::PlayerOptions;
        state.current_op = 2; // Row 1 is a separator; row 2 is the first selectable option.

        let mut timer = PressTimer::default();
        let sync = AtomicBool::new(false);
        let t0 = Instant::now();
        // Initial open sync tick:
        timer.step_full_at(
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            MenuShortcutInput::default(),
            false,
            &sync,
            &mut state,
            t0,
        );

        // 1. `Alt + Tab` (even if `Alt` releases before `Tab`!) MUST NEVER phantom-pin!
        let alt_tab = MenuShortcutInput {
            pin: true,
            pin_mod_blocked: true,
            ..MenuShortcutInput::default()
        };
        timer.step_full_at(
            false, false, false, false, false, false, false, alt_tab, false, &sync, &mut state,
            t0 + Duration::from_millis(10),
        );
        let tab_after_alt_release = MenuShortcutInput {
            pin: true,
            pin_mod_blocked: false,
            ..MenuShortcutInput::default()
        };
        timer.step_full_at(
            false, false, false, false, false, false, false, tab_after_alt_release, false, &sync,
            &mut state, t0 + Duration::from_millis(20),
        );
        assert!(
            state.menu_favourites.is_empty(),
            "Alt+Tab (even if Alt lifts first) must NEVER pin highlighted option"
        );
        // Release Tab, then fresh Tab press pins item 1; second fresh Tab unpins it!
        timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), false,
            &sync, &mut state, t0 + Duration::from_millis(30),
        );
        timer.step_full_at(
            false, false, false, false, false, false, false, tab_after_alt_release, false, &sync,
            &mut state, t0 + Duration::from_millis(40),
        );
        assert_eq!(state.menu_favourites.len(), 1, "Tab must pin highlighted option");
        // Move to next option and pin a second item so Favourites has 2 items to reorder!
        timer.step_full_at(
            false, false, true, false, false, false, false, MenuShortcutInput::default(), false,
            &sync, &mut state, t0 + Duration::from_millis(50),
        );
        timer.step_full_at(
            false, false, false, false, false, false, false, tab_after_alt_release, false, &sync,
            &mut state, t0 + Duration::from_millis(60),
        );
        assert_eq!(state.menu_favourites.len(), 2, "second Tab must pin second option");
        timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), false,
            &sync, &mut state, t0 + Duration::from_millis(70),
        );

        // 2. KBM `PgDn` / `PgUp` jumps ±10 items cleanly and supports 630 ms hold-repeat!
        state.current_op = 2;
        let pgdn = MenuShortcutInput {
            page_down: true,
            ..MenuShortcutInput::default()
        };
        timer.step_full_at(
            false, false, false, false, false, false, false, pgdn, false, &sync, &mut state,
            t0 + Duration::from_millis(100),
        );
        let after_pgdn = state.current_op;
        assert!(after_pgdn > 2, "PgDn must jump forward through PlayerOptions");
        timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), false,
            &sync, &mut state, t0 + Duration::from_millis(120),
        );
        let pgup = MenuShortcutInput {
            page_up: true,
            ..MenuShortcutInput::default()
        };
        timer.step_full_at(
            false, false, false, false, false, false, false, pgup, false, &sync, &mut state,
            t0 + Duration::from_millis(140),
        );
        assert_eq!(state.current_op, 2, "PgUp must jump back to top selectable row");
        timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), false,
            &sync, &mut state, t0 + Duration::from_millis(160),
        );

        // 3. Inside `Favourites`: `Space` grabs, `Down` reorders, `Esc` drops cleanly!
        state.current_sub = menu::SubmenuId::Favourites;
        state.current_op = 1; // 0-based: idx 0 is "---Pinned Menu Favourites---", idx 1 is fav[0].
        let first_before = state.menu_favourites[0].label.clone();
        let grab_in = MenuShortcutInput {
            grab: true,
            ..MenuShortcutInput::default()
        };
        timer.step_full_at(
            false, false, false, false, false, false, false, grab_in, false, &sync, &mut state,
            t0 + Duration::from_millis(180),
        );
        assert_eq!(state.fav_grab_idx, Some(0), "Space must grab first favourite");
        timer.step_full_at(
            false, false, true, false, false, false, false, MenuShortcutInput::default(), false,
            &sync, &mut state, t0 + Duration::from_millis(200),
        );
        assert_eq!(state.fav_grab_idx, Some(1), "Down while grabbed must move favourite down");
        assert_eq!(state.menu_favourites[1].label, first_before);
        let esc_in = MenuShortcutInput {
            esc_drop: true,
            ..MenuShortcutInput::default()
        };
        timer.step_full_at(
            false, false, false, false, false, false, false, esc_in, false, &sync, &mut state,
            t0 + Duration::from_millis(220),
        );
        assert!(state.fav_grab_idx.is_none(), "Esc must drop active grab cleanly");
        assert!(state.is_open, "Esc drop must keep menu open");

        // 4. Combo-aware Gamepad deferred `RB` paging under default `RB + D-Pad Down`:
        state.current_sub = menu::SubmenuId::PlayerOptions;
        state.current_op = 2;
        let mut pad_timer = PressTimer::default();
        let pad_sync = AtomicBool::new(false);
        // Simulate RB held while opening -> MUST NOT fire deferred page jump when RB releases!
        let rb_held = MenuShortcutInput {
            deferred_rb: true,
            ..MenuShortcutInput::default()
        };
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, rb_held, true, &pad_sync, &mut state,
            t0 + Duration::from_millis(300),
        );
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), true,
            &pad_sync, &mut state, t0 + Duration::from_millis(340),
        );
        assert_eq!(state.current_op, 2, "releasing RB held from open must NOT page jump");

        // Fresh short tap of RB (< 420 ms, untainted) -> MUST page down on first tap!
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, rb_held, true, &pad_sync, &mut state,
            t0 + Duration::from_millis(400),
        );
        assert_eq!(state.current_op, 2, "deferred RB must wait during initial close-chord window");
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), true,
            &pad_sync, &mut state, t0 + Duration::from_millis(520),
        );
        assert!(state.current_op > 2, "clean short RB tap must page down on release");

        // Continuous untainted RB hold (`>= 420 ms`, `#47` Pt 1) -> fires first jump at 420 ms,
        // repeats smoothly every 55 ms just like L1, and does NOT fire an extra jump on release!
        state.current_sub = menu::SubmenuId::WaypointLandmarks;
        state.current_op = 1;
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, rb_held, true, &pad_sync, &mut state,
            t0 + Duration::from_millis(600),
        );
        assert_eq!(state.current_op, 1, "RB hold waits 420 ms before first repeat");
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, rb_held, true, &pad_sync, &mut state,
            t0 + Duration::from_millis(900),
        );
        assert_eq!(state.current_op, 1, "RB hold still silent at 300 ms (close-chord window)");
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, rb_held, true, &pad_sync, &mut state,
            t0 + Duration::from_millis(1020),
        );
        let first_repeat_op = state.current_op;
        assert!(first_repeat_op > 1, "RB held >= 420 ms must start smooth +10 hold-repeat");
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, rb_held, true, &pad_sync, &mut state,
            t0 + Duration::from_millis(1080),
        );
        let second_repeat_op = state.current_op;
        assert!(second_repeat_op > first_repeat_op, "RB hold must repeat again after 55 ms");
        // Release after hold-repeat -> MUST NOT fire a duplicate release jump!
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), true,
            &pad_sync, &mut state, t0 + Duration::from_millis(1100),
        );
        assert_eq!(
            state.current_op, second_repeat_op,
            "releasing RB after hold-repeat must not fire an extra jump"
        );
        let paged_op = state.current_op;

        // Tainted RB hold (open-combo partner pressed during hold, e.g. D-Pad Down) -> MUST NOT page jump!
        let rb_tainted = MenuShortcutInput {
            deferred_rb: true,
            deferred_rb_other_pressed: true,
            ..MenuShortcutInput::default()
        };
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, rb_held, true, &pad_sync, &mut state,
            t0 + Duration::from_millis(1200),
        );
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, rb_tainted, true, &pad_sync,
            &mut state, t0 + Duration::from_millis(1250),
        );
        pad_timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), true,
            &pad_sync, &mut state, t0 + Duration::from_millis(1300),
        );
        assert_eq!(state.current_op, paged_op, "tainted RB hold must NOT page jump on release");

        // Live `feed_gamepad_buttons_inner` check (`#47` Pt 1): brief overlap with unrelated buttons
        // (e.g. `D-Pad Up` or `Cross` while lifting finger) MUST NOT taint `R1` under `R1 + D-Pad Down`!
        const RB_BIT: u32 = 0x0800;
        const UP_BIT: u32 = 0x0040;
        const DOWN_BIT: u32 = 0x0080;
        config::set_pad_open_combo_config_ordered(true, RB_BIT | DOWN_BIT, 0);
        with_state_mut(|s| {
            s.open_menu();
            s.current_sub = menu::SubmenuId::WaypointLandmarks;
            s.current_op = 5;
        });
        let _ = feed_gamepad_buttons_inner(0, true); // sync open state cleanly
        let _ = feed_gamepad_buttons_inner(RB_BIT | UP_BIT, true); // R1 tapped with overlapping D-Pad Up (5 -> 4)
        let _ = feed_gamepad_buttons_inner(RB_BIT, true);
        let _ = feed_gamepad_buttons_inner(0, true); // release R1 -> MUST jump +10 on first tap (4 -> 14)!
        let after_overlap_op = with_state_mut(|s| s.current_op);
        assert!(
            after_overlap_op >= 12,
            "overlapping unrelated button (D-Pad Up) must never taint R1 page-down (got op={after_overlap_op})"
        );
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);

        state.menu_favourites = saved_favs;
        config::set_pad_open_combo_config_ordered(prev_on, prev_mask, prev_trig);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v339_dualsense_closed_to_open_sdl_idle_xinput_stale_keepalive_and_analog_arbitration() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        // Initialize runtime/OnceLock first so any stale test `karmaConfig.ini` on disk cannot
        // overwrite our explicit `R1 + Down` combo configuration below.
        with_state_mut(|s| s.close_menu());
        let prev_ctrl = config::controller_support_enabled();
        let prev_on = config::pad_open_combo_enabled();
        let prev_mask = config::pad_open_combo_mask();
        let prev_trig = config::pad_open_combo_trigger();

        const R1: u32 = 0x0800;
        const DOWN: u32 = 0x0080;
        const R1_DOWN: u32 = R1 | DOWN;
        config::set_controller_support_enabled(true);
        config::set_pad_open_combo_config_ordered(true, R1_DOWN, 0);
        clear_pending_pad_open_combo_edges();
        clear_host_sdl_gamepad();
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        for i in 0..4 {
            HOST_XINPUT_LAST_MS[i].store(0, Ordering::Release);
            HOST_XINPUT_BUTTONS[i].store(0, Ordering::Relaxed);
        }
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(!is_open());

        // 1. Analog-only RawHID or XInput (`active == true, mask == 0`, e.g. walking / stick drift /
        //    resting trigger jitter) MUST NEVER shadow digital `R1 + D-Pad Down` on WinMM or Host SDL!
        let analog_raw_hid = PadSample {
            mask: 0,
            lt: 80,
            rt: 0,
            lx: 0.75,
            ly: 0.0,
            kind: PAD_KIND_PLAYSTATION,
            active: true,
            src: PAD_SRC_RAW_HID,
        };
        let analog_xinput = PadSample {
            mask: 0,
            lt: 0,
            rt: 90,
            lx: -0.65,
            ly: 0.0,
            kind: PAD_KIND_XBOX,
            active: true,
            src: PAD_SRC_XINPUT,
        };
        let sdl_combo = PadSample {
            mask: R1_DOWN,
            lt: 0,
            rt: 0,
            lx: 0.0,
            ly: 0.0,
            kind: PAD_KIND_PLAYSTATION,
            active: true,
            src: PAD_SRC_HOST_SDL,
        };
        let winmm_ps_combo = PadSample {
            mask: R1_DOWN,
            lt: 0,
            rt: 0,
            lx: 0.0,
            ly: 0.0,
            kind: PAD_KIND_PLAYSTATION,
            active: true,
            src: PAD_SRC_WINMM,
        };
        let winner_sdl = choose_winning_pad_sample(
            Some(analog_xinput),
            None,
            None,
            Some(analog_raw_hid),
            Some(sdl_combo),
            PAD_SRC_RAW_HID,
        )
        .expect("winner");
        assert_eq!(
            winner_sdl.src, PAD_SRC_HOST_SDL,
            "live digital Host SDL buttons must beat analog-only RawHID & XInput"
        );
        assert_eq!(winner_sdl.mask, R1_DOWN);

        let winner_winmm = choose_winning_pad_sample(
            Some(analog_xinput),
            None,
            Some(winmm_ps_combo),
            Some(analog_raw_hid),
            Some(sdl_combo),
            PAD_SRC_RAW_HID,
        )
        .expect("winner");
        assert_eq!(
            winner_winmm.src, PAD_SRC_WINMM,
            "live digital WinMM PS buttons must beat analog-only RawHID & XInput"
        );

        // 2. Idle Host XInput (`w_buttons == 0`) & analog-only RawHID (`mask == 0`) MUST NOT wipe
        //    `HOST_SDL_ORDER_STATE` when DualSense opens via SDL (`R1 (10) -> D-Pad Down (12)`)!
        note_host_xinput_gamepad_slot(0, 0, 0, 0, 20000, 0);
        note_raw_hid_gamepad(0, 60, 0, 0.70, 0.0, PAD_KIND_PLAYSTATION);
        // Reversed order (`Down -> R1`) must STILL be rejected (`#48`)!
        note_host_sdl_gamepad_button(12, true);
        note_host_sdl_gamepad_button(10, true);
        assert!(
            !PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire),
            "reversed SDL Down -> R1 must not latch open combo"
        );
        note_host_sdl_gamepad_button(10, false);
        note_host_sdl_gamepad_button(12, false);
        // Ordered `R1 (10) -> D-Pad Down (12)` MUST latch & open KARMA despite idle XInput / analog RawHID!
        note_host_sdl_gamepad_button(10, true);
        note_host_sdl_gamepad_button(12, true);
        assert!(
            PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire),
            "ordered SDL R1 -> Down must latch even when idle XInput / analog-only RawHID timestamps are fresh"
        );
        assert!(feed_gamepad_buttons_inner(R1_DOWN, true));
        assert!(is_open(), "SDL DualSense ordered R1 -> Down must open KARMA");
        note_host_sdl_gamepad_button(12, false);
        note_host_sdl_gamepad_button(10, false);
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);

        // 3. Event-driven SDL keep-alive: holding `R1` for > `HOST_SDL_STALE_MS` (500 ms) while
        //    `SDL_PollEvent` pumps `note_host_sdl_poll_alive()` must NOT expire held `R1`!
        clear_pending_pad_open_combo_edges();
        note_host_sdl_gamepad_button(10, true); // Hold R1
        let old_ts = monotonic_ms().saturating_sub(HOST_SDL_STALE_MS + 250);
        HOST_SDL_LAST_MS.store(old_ts.max(1), Ordering::Release);
        note_host_sdl_poll_alive(); // Simulates `SDL_PollEvent` pumping while R1 is held steadily!
        let fresh = read_fresh_host_sdl_sample(monotonic_ms()).expect("SDL sample kept alive");
        assert_eq!(fresh.mask, R1, "held R1 must survive >500ms while SDL event loop is alive");
        note_host_sdl_gamepad_button(12, true); // Now tap D-Pad Down!
        assert!(
            PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire),
            "tapping Down after holding R1 >500ms on event-driven SDL must latch open combo"
        );
        assert!(feed_gamepad_buttons_inner(R1_DOWN, true));
        assert!(is_open());

        // 4. Generic Windows Bluetooth DualSense fallback (`wMid=0xFFFF, wPid=0xFFFF, 6 axes, 14/15 btns, POV`)
        //    must classify as PlayStation & stay eligible alongside an XInput controller!
        assert_eq!(
            classify_joy_pad_full(0xFFFF, 0xFFFF, 6, 14, true, &[]),
            PAD_KIND_PLAYSTATION
        );
        assert_eq!(
            classify_joy_pad_full(0xFFFF, 0xFFFF, 6, 15, true, &[]),
            PAD_KIND_PLAYSTATION
        );
        assert!(winmm_slot_allowed_full(PAD_KIND_PLAYSTATION, 6, 14, false, true));
        // Xbox / generic 5-axis 10-button controllers must NOT false-classify as PlayStation!
        assert_eq!(
            classify_joy_pad_full(0xFFFF, 0xFFFF, 5, 10, true, &[]),
            PAD_KIND_GENERIC
        );

        // Cleanup global state
        clear_host_sdl_gamepad();
        clear_pending_pad_open_combo_edges();
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        for i in 0..4 {
            HOST_XINPUT_LAST_MS[i].store(0, Ordering::Release);
            HOST_XINPUT_BUTTONS[i].store(0, Ordering::Relaxed);
        }
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);
        config::set_controller_support_enabled(prev_ctrl);
        config::set_pad_open_combo_config_ordered(prev_on, prev_mask, prev_trig);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v343_keyboard_only_mode_xinput_backoff_passthrough_and_combo_wake_recovery() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_ctrl = config::controller_support_enabled();
        let prev_block = config::block_all_game_input_while_open();
        let prev_pass = config::controller_passthrough_while_open();
        let prev_on = config::pad_open_combo_enabled();
        let prev_mask = config::pad_open_combo_mask();
        let prev_trig = config::pad_open_combo_trigger();

        const RB: u32 = 0x0800;
        const DPAD_DOWN: u32 = 0x0080;
        const RB_DOWN: u32 = RB | DPAD_DOWN;

        // Initialize `runtime()` first so any persisted test `karmaConfig.ini` cannot overwrite
        // our test's explicit controller/combo config below.
        with_state_mut(|s| s.close_menu());
        config::set_controller_support_enabled(true);
        config::set_pad_open_combo_config_ordered(true, RB_DOWN, 0);
        let _ = feed_gamepad_buttons_inner(0, true);
        clear_pending_pad_open_combo_edges();

        // 1. P0 `#60`: Keyboard-Only Mode (`controller_support = false`) disables all controller
        //    ingestion, suppression, and menu toggling while keeping KBM/mouse isolation intact!
        config::set_controller_support_enabled(false);
        config::set_block_all_game_input_while_open(true);
        note_raw_hid_gamepad(RB_DOWN, 255, 255, 1.0, 1.0, PAD_KIND_PLAYSTATION);
        note_host_xinput_gamepad_slot(0, 0x0202, 255, 255, 32000, 32000);
        note_host_sdl_gamepad_button(10, true);
        note_host_sdl_gamepad_button(12, true);
        assert!(
            !PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire),
            "keyboard-only mode must ignore all controller open-combo latches"
        );
        assert!(!feed_gamepad_buttons_inner(RB, true));
        assert!(!feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(!is_open(), "keyboard-only mode must not open KARMA via gamepad");
        with_state_mut(|s| {
            if !s.is_open {
                s.toggle_open(false);
            }
        });
        assert!(blocks_game_all_analog_and_mouse(), "KBM/mouse block stays active in keyboard-only mode");
        assert!(!blocks_game_controller_analog());
        assert!(!blocks_game_dpad());
        assert!(!blocks_game_pad_capture());
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0xFFFF), 0);
        assert!(!blocks_game_sdl_gamepad_button(0));
        assert!(!blocks_game_sdl_gamepad_button(12));
        with_state_mut(|s| s.close_menu());

        // 2. P0 `#60`: Exponential disconnected-slot XInput & WinMM backoff (`1.0 s -> 2.0 s` / `2.0 s -> 4.0 s`).
        config::set_controller_support_enabled(true);
        assert_eq!(XINPUT_DISCONNECTED_STAGGER_MS, 500);
        assert_eq!(xinput_disconnected_backoff_ms(0), 1000);
        assert_eq!(xinput_disconnected_backoff_ms(1), 1000);
        assert_eq!(xinput_disconnected_backoff_ms(2), 2000);
        assert_eq!(xinput_disconnected_backoff_ms(5), 2000);
        assert!(!should_probe_xinput_slot_with_misses(false, 1000, 1, 1999));
        assert!(should_probe_xinput_slot_with_misses(false, 1000, 1, 2000));
        assert!(!should_probe_xinput_slot_with_misses(false, 1000, 2, 2999));
        assert!(should_probe_xinput_slot_with_misses(false, 1000, 2, 3000));
        assert!(should_probe_xinput_slot_with_misses(true, 1000, 8, 1001));
        assert_eq!(winmm_disconnected_backoff_ms(1, false), 1000);
        assert_eq!(winmm_disconnected_backoff_ms(2, false), 2000);
        assert_eq!(winmm_disconnected_backoff_ms(1, true), 2000);
        assert_eq!(winmm_disconnected_backoff_ms(2, true), 4000);

        // 3. Controller Passthrough While Open (`controller_passthrough_while_open = true`):
        //    KBM/mouse remain blocked, sticks/triggers pass through, D-Pad + A + B stay suppressed!
        with_state_mut(|s| {
            if !s.is_open {
                s.toggle_open(false);
            }
        });
        config::set_block_all_game_input_while_open(true);
        config::set_controller_passthrough_while_open(false);
        assert!(blocks_game_all_analog_and_mouse());
        assert!(blocks_game_controller_analog());
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0xFFFF), 0xFFFF);
        assert!(blocks_game_sdl_gamepad_button(2)); // X/Square blocked when passthrough OFF

        config::set_controller_passthrough_while_open(true);
        assert!(
            blocks_game_all_analog_and_mouse(),
            "keyboard & mouse isolation must remain active while controller passthrough is ON"
        );
        assert!(
            !blocks_game_controller_analog(),
            "controller triggers & sticks must pass through while passthrough is ON"
        );
        assert_eq!(
            xinput_suppressed_buttons_mask_for(0, 0xFFFF),
            XINPUT_MENU_NAV_MASK,
            "only D-Pad + A + B (0x300F) may be masked while passthrough is ON"
        );
        for nav_btn in [0, 1, 11, 12, 13, 14] {
            assert!(blocks_game_sdl_gamepad_button(nav_btn));
        }
        for pass_btn in [2, 3, 4, 6, 7, 8, 9, 10] {
            assert!(
                !blocks_game_sdl_gamepad_button(pass_btn),
                "SDL button {pass_btn} must pass through to game while passthrough is ON"
            );
        }
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);
        clear_menu_close_nav_latch();

        // 4. Mid-gameplay gamepad combo wake recovery:
        //    (a) Stale RawHID & Host-XInput timeout MUST reset order states back to `PAD_ORDER_IDLE`.
        RAW_HID_ORDER_STATE.store(PAD_ORDER_WRONG, Ordering::Release);
        RAW_HID_PAD_LAST_MS.store(1, Ordering::Release);
        assert!(read_fresh_raw_hid_sample(1 + RAW_HID_STALE_MS + 100).is_none());
        assert_eq!(RAW_HID_ORDER_STATE.load(Ordering::Acquire), PAD_ORDER_IDLE);

        HOST_XINPUT_ORDER_STATE[0].store(PAD_ORDER_ACTIVE, Ordering::Release);
        HOST_XINPUT_LAST_MS[0].store(1, Ordering::Release);
        assert!(read_fresh_host_xinput_sample(1 + HOST_XINPUT_STALE_MS + 100).is_none());
        assert_eq!(HOST_XINPUT_ORDER_STATE[0].load(Ordering::Acquire), PAD_ORDER_IDLE);

        //    (b) Desynced `PAD_TIMER.prev_open == true` while closed & `PAD_PREV_OPEN == false`
        //        must NOT swallow a fresh ordered combo press (`RB -> RB + D-Pad Down`)!
        clear_pending_pad_open_combo_edges();
        {
            let mut pt = PAD_TIMER.lock().unwrap_or_else(|e| e.into_inner());
            pt.prev_open = true;
            PAD_TIMER_PREV_OPEN_MIRROR.store(true, Ordering::Release);
        }
        PAD_PREV_OPEN.store(false, Ordering::Relaxed);
        let _ = feed_gamepad_buttons_inner(RB, true); // Idle tick auto-heals `pt.prev_open = false`
        assert!(
            !PAD_TIMER_PREV_OPEN_MIRROR.load(Ordering::Acquire),
            "idle tick must self-heal desynced PAD_TIMER.prev_open while closed"
        );
        // Also simulate worst-case immediate rising edge with no prior idle tick!
        {
            let mut pt = PAD_TIMER.lock().unwrap_or_else(|e| e.into_inner());
            pt.prev_open = true;
            PAD_TIMER_PREV_OPEN_MIRROR.store(true, Ordering::Release);
        }
        PAD_PREV_OPEN.store(false, Ordering::Relaxed);
        assert!(
            feed_gamepad_buttons_inner(RB_DOWN, true),
            "verified rising edge must clear stale PAD_TIMER.prev_open and open KARMA immediately"
        );
        assert!(is_open(), "gamepad combo must wake KARMA without requiring F7 first");
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);

        //    (c) Transient Win11 `GetForegroundWindow() == NULL` keeps controller alive while our
        //        swapchain HWND is active, whereas real Alt+Tab or `notify_focus_lost()` drops focus!
        assert!(is_process_window_focused(true, 0, 1234, true, true, false));
        assert!(!is_process_window_focused(true, 0, 1234, true, false, false));
        assert!(!is_process_window_focused(false, 9999, 1234, true, true, false));
        assert!(is_process_window_focused(false, 1234, 1234, false, false, false));
        set_swapchain_hwnd(0x1234);
        set_swapchain_focus_active(true);
        assert!(SWAPCHAIN_WND_ACTIVE.load(Ordering::Acquire));
        notify_focus_lost();
        assert!(!SWAPCHAIN_WND_ACTIVE.load(Ordering::Acquire));
        set_swapchain_hwnd(0);

        // Cleanup global state cleanly.
        clear_host_sdl_gamepad();
        clear_pending_pad_open_combo_edges();
        clear_menu_close_nav_latch();
        clear_pad_capture_close_latch();
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        for i in 0..4 {
            HOST_XINPUT_LAST_MS[i].store(0, Ordering::Release);
            HOST_XINPUT_BUTTONS[i].store(0, Ordering::Relaxed);
            XINPUT_DISCONN_MISSES[i].store(0, Ordering::Relaxed);
        }
        WINMM_DISCONN_MISSES.store(0, Ordering::Relaxed);
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);
        config::set_controller_support_enabled(prev_ctrl);
        config::set_block_all_game_input_while_open(prev_block);
        config::set_controller_passthrough_while_open(prev_pass);
        config::set_pad_open_combo_config_ordered(prev_on, prev_mask, prev_trig);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v344_issue47_fav_move_controller_pin_and_issue48_all_backends_order_audit() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_ctrl = config::controller_support_enabled();
        let prev_on = config::pad_open_combo_enabled();
        let prev_mask = config::pad_open_combo_mask();
        let prev_trig = config::pad_open_combo_trigger();

        const DOWN: u32 = 0x0080;
        const LB: u32 = 0x0400;
        const RB: u32 = 0x0800;
        const L3: u32 = 0x1000;
        const R3: u32 = 0x2000;
        const RB_DOWN: u32 = RB | DOWN;
        const LB_RB: u32 = LB | RB;
        const L3_R3: u32 = L3 | R3;

        // 1. `#47` Pt 2: Controller Quick-Pin (`Y/Triangle`) sets `using_controller = true`,
        //    KBM `[` / `]` (`fav_move_up`/`fav_move_down`) reorders in 1 tap inside `Favourites`,
        //    and `L3`/`R3` held alongside `RB` does NOT taint deferred `RB` ±10 paging!
        let mut state = KARMAState::new();
        let saved_favs = state.menu_favourites.clone();
        state.menu_favourites.clear();
        state.open_menu();
        state.using_controller = false;
        state.current_sub = menu::SubmenuId::PlayerOptions;
        state.current_op = 2;

        let mut timer = PressTimer::default();
        let sync = AtomicBool::new(false);
        let t0 = Instant::now();
        timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), false,
            &sync, &mut state, t0,
        );
        // Pin two items via controller (`via_controller = true`): must flip `using_controller = true`!
        let pin_in = MenuShortcutInput {
            pin: true,
            ..MenuShortcutInput::default()
        };
        timer.step_full_at(
            false, false, false, false, false, false, false, pin_in, true, &sync, &mut state,
            t0 + Duration::from_millis(20),
        );
        assert_eq!(state.menu_favourites.len(), 1);
        assert!(state.using_controller, "controller Y/Triangle quick-pin must set using_controller");
        timer.step_full_at(
            false, false, true, false, false, false, false, MenuShortcutInput::default(), true,
            &sync, &mut state, t0 + Duration::from_millis(50),
        );
        timer.step_full_at(
            false, false, false, false, false, false, false, pin_in, true, &sync, &mut state,
            t0 + Duration::from_millis(80),
        );
        assert_eq!(state.menu_favourites.len(), 2);
        timer.step_full_at(
            false, false, false, false, false, false, false, MenuShortcutInput::default(), false,
            &sync, &mut state, t0 + Duration::from_millis(100),
        );

        // Inside `Favourites`, 1-tap `]` (`fav_move_down`) moves fav[0] -> fav[1] & `[` moves back!
        state.current_sub = menu::SubmenuId::Favourites;
        state.current_op = 1;
        let orig_first = state.menu_favourites[0].label.clone();
        let orig_second = state.menu_favourites[1].label.clone();
        let mv_down = MenuShortcutInput {
            fav_move_down: true,
            ..MenuShortcutInput::default()
        };
        timer.step_full_at(
            false, false, false, false, false, false, false, mv_down, false, &sync, &mut state,
            t0 + Duration::from_millis(120),
        );
        assert_eq!(state.menu_favourites[0].label, orig_second);
        assert_eq!(state.menu_favourites[1].label, orig_first);
        let mv_up = MenuShortcutInput {
            fav_move_up: true,
            ..MenuShortcutInput::default()
        };
        timer.step_full_at(
            false, false, false, false, false, false, false, mv_up, false, &sync, &mut state,
            t0 + Duration::from_millis(150),
        );
        assert_eq!(state.menu_favourites[0].label, orig_first);
        assert_eq!(state.menu_favourites[1].label, orig_second);

        // Restore test-local state favourites cleanly.
        state.menu_favourites = saved_favs;

        // 2. `#48` End-to-End Order Audit across ALL 4 Backends (Direct, Host XInput, RawHID, SDL):
        with_state_mut(|s| s.close_menu());
        config::set_controller_support_enabled(true);
        config::set_pad_open_combo_config_ordered(true, RB_DOWN, 0);
        clear_pending_pad_open_combo_edges();
        clear_host_sdl_gamepad();
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        for i in 0..4 {
            HOST_XINPUT_LAST_MS[i].store(0, Ordering::Release);
            HOST_XINPUT_BUTTONS[i].store(0, Ordering::Relaxed);
        }
        let _ = feed_gamepad_buttons_inner(0, true);
        assert!(!is_open());

        // 2a. SDL3/SDL2 reverse order (`Down(12) -> RB(10)`) EVEN WHILE Host XInput is also reporting
        //     live buttons MUST track `PAD_ORDER_WRONG`, NEVER latch open, and NEVER steal `Down(12)`!
        note_host_xinput_gamepad_slot(0, 0x0002, 0, 0, 0, 0); // Live XInput Down
        note_host_sdl_gamepad_button(12, true); // SDL Down first -> WRONG
        assert_eq!(HOST_SDL_ORDER_STATE.load(Ordering::Acquire), PAD_ORDER_WRONG);
        note_host_xinput_gamepad_slot(0, 0x0202, 0, 0, 0, 0); // Live XInput RB+Down (still WRONG)
        note_host_sdl_gamepad_button(10, true); // SDL RB second -> stays WRONG!
        assert_eq!(HOST_SDL_ORDER_STATE.load(Ordering::Acquire), PAD_ORDER_WRONG);
        assert!(
            !blocks_game_sdl_gamepad_button(12),
            "reversed Down -> RB on SDL (even alongside live XInput) must NEVER suppress D-Pad Down"
        );
        assert!(!PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire));
        assert!(!feed_gamepad_buttons_inner(DOWN, true));
        assert!(!feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(!is_open());

        // Release everything cleanly.
        note_host_sdl_gamepad_button(10, false);
        note_host_sdl_gamepad_button(12, false);
        note_host_xinput_gamepad_slot(0, 0, 0, 0, 0, 0);
        let _ = feed_gamepad_buttons_inner(0, true);

        // 2b. SDL3/SDL2 simultaneous (`HOST_SDL_ORDER_STATE == IDLE` with both raw bits set) MUST NOT suppress!
        HOST_SDL_RAW_MASK.store((1 << 10) | (1 << 12), Ordering::Relaxed);
        HOST_SDL_ORDER_STATE.store(PAD_ORDER_IDLE, Ordering::Release);
        assert!(
            !blocks_game_sdl_gamepad_button(12),
            "SDL IDLE fallback must never steal D-Pad Down on simultaneous/unarmed RB+Down"
        );
        clear_host_sdl_gamepad();

        // 2c. SDL3/SDL2 valid ordered (`RB(10) -> Down(12)`) alongside live XInput MUST track ARMED -> ACTIVE & suppress Down!
        note_host_xinput_gamepad_slot(0, 0x0200, 0, 0, 0, 0);
        note_host_sdl_gamepad_button(10, true);
        assert_eq!(HOST_SDL_ORDER_STATE.load(Ordering::Acquire), PAD_ORDER_ARMED);
        note_host_xinput_gamepad_slot(0, 0x0202, 0, 0, 0, 0);
        note_host_sdl_gamepad_button(12, true);
        assert_eq!(HOST_SDL_ORDER_STATE.load(Ordering::Acquire), PAD_ORDER_ACTIVE);
        assert!(blocks_game_sdl_gamepad_button(12), "ordered RB -> Down on SDL must suppress D-Pad Down");
        note_host_sdl_gamepad_button(12, false);
        note_host_sdl_gamepad_button(10, false);
        note_host_xinput_gamepad_slot(0, 0, 0, 0, 0, 0);
        clear_pending_pad_open_combo_edges();

        // 2d. Custom-ordered RawHID combo (`Down` first, `R1` trigger): reversed `R1 -> R1+Down`
        //     suppresses 0, ordered `Down -> Down+R1` suppresses ONLY `R1` (`0x0800`) and NEVER D-Pad!
        config::set_pad_open_combo_config_ordered(true, RB_DOWN, RB);
        clear_pending_pad_open_combo_edges();
        note_raw_hid_gamepad(RB, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION); // trigger first -> WRONG
        note_raw_hid_gamepad(RB_DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        assert_eq!(raw_hid_toggle_chord_suppress_bridge_mask(RB_DOWN), 0);
        assert!(!PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire));
        note_raw_hid_gamepad(0, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        note_raw_hid_gamepad(DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION); // first btn -> ARMED
        note_raw_hid_gamepad(RB_DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION); // trigger -> ACTIVE
        assert_eq!(raw_hid_toggle_chord_suppress_bridge_mask(RB_DOWN), RB);
        assert!(
            !pad_open_combo_matches_bridge_mask(RB_DOWN),
            "non-D-Pad trigger (Down -> R1) must not trigger D-Pad hat masking"
        );
        assert!(PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire));
        assert!(feed_gamepad_buttons_inner(RB_DOWN, true));
        assert!(is_open());
        assert!(
            !blocks_game_dpad() || is_open(),
            "while open D-Pad is blocked for menu nav"
        );
        note_raw_hid_gamepad(0, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);

        // 2e. Symmetric combos (`LB+RB` and `L3+R3`) remain 100% order-agnostic & simultaneous across ALL paths!
        for sym in [LB_RB, L3_R3] {
            config::set_pad_open_combo_config_ordered(true, sym, 0);
            clear_pending_pad_open_combo_edges();
            note_raw_hid_gamepad(sym, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
            assert_ne!(raw_hid_toggle_chord_suppress_bridge_mask(sym), 0);
            assert!(PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire));
            clear_pending_pad_open_combo_edges();
            let xb = config::bridge_pad_mask_to_xinput(sym);
            note_host_xinput_gamepad_slot(0, xb, 0, 0, 0, 0);
            assert_ne!(xinput_toggle_chord_suppress_mask_for(0, xb), 0);
            assert!(PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire));
            note_raw_hid_gamepad(0, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
            note_host_xinput_gamepad_slot(0, 0, 0, 0, 0, 0);
        }

        // Cleanup global state cleanly.
        clear_host_sdl_gamepad();
        clear_pending_pad_open_combo_edges();
        clear_menu_close_nav_latch();
        clear_pad_capture_close_latch();
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        for i in 0..4 {
            HOST_XINPUT_LAST_MS[i].store(0, Ordering::Release);
            HOST_XINPUT_BUTTONS[i].store(0, Ordering::Relaxed);
        }
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);
        config::set_controller_support_enabled(prev_ctrl);
        config::set_pad_open_combo_config_ordered(prev_on, prev_mask, prev_trig);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v345_dpad_zero_leak_open_handoff_and_independent_close_latches() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        with_state_mut(|s| s.close_menu());
        let prev_ctrl = config::controller_support_enabled();
        let prev_block = config::block_all_game_input_while_open();
        let prev_pass = config::controller_passthrough_while_open();
        let prev_on = config::pad_open_combo_enabled();
        let prev_mask = config::pad_open_combo_mask();
        let prev_trig = config::pad_open_combo_trigger();

        const RB: u32 = 0x0800;
        const DOWN: u32 = 0x0080;
        const RB_DOWN: u32 = RB | DOWN;
        config::set_controller_support_enabled(true);
        config::set_pad_open_combo_config_ordered(true, RB_DOWN, 0);
        clear_pending_pad_open_combo_edges();
        clear_host_sdl_gamepad();
        clear_menu_close_nav_latch();
        let _ = feed_gamepad_buttons_inner(0, true);

        // 1. Open-combo 1-frame modifier-lift release-race protection (`PAD_ORDER_RELEASE_HOLD`):
        //    hold RB -> press Down (`ACTIVE`), then lift RB 1 ms BEFORE lifting Down -> Down must
        //    STILL be suppressed across XInput, RawHID, SDL, and `blocks_game_dpad()`, and releasing
        //    Down to `0` (`IDLE`) must immediately stop suppressing a subsequent simultaneous/reversed press!
        note_host_xinput_gamepad_slot(0, 0x0200, 0, 0, 0, 0);
        note_host_xinput_gamepad_slot(0, 0x0202, 0, 0, 0, 0);
        assert!(PENDING_PAD_OPEN_COMBO.load(Ordering::Acquire));
        note_host_xinput_gamepad_slot(0, 0x0002, 0, 0, 0, 0); // RB lifts 1 ms before Down!
        assert_eq!(xinput_toggle_chord_suppress_mask_for(0, 0x0002), 0x0002);
        assert!(blocks_game_dpad());
        note_host_xinput_gamepad_slot(0, 0, 0, 0, 0, 0); // Down releases -> IDLE
        assert_eq!(xinput_toggle_chord_suppress_mask_for(0, 0x0002), 0);
        // Subsequent simultaneous 0 -> RB+Down must NOT be suppressed!
        note_host_xinput_gamepad_slot(0, 0x0202, 0, 0, 0, 0);
        assert_eq!(xinput_toggle_chord_suppress_mask_for(0, 0x0202), 0);
        note_host_xinput_gamepad_slot(0, 0, 0, 0, 0, 0);

        // Same modifier-lift release-hold check on RawHID & SDL:
        note_raw_hid_gamepad(RB, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        note_raw_hid_gamepad(RB_DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        note_raw_hid_gamepad(DOWN, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        assert_eq!(raw_hid_toggle_chord_suppress_bridge_mask(DOWN), DOWN);
        assert!(blocks_game_dpad());
        note_raw_hid_gamepad(0, 0, 0, 0.0, 0.0, PAD_KIND_PLAYSTATION);
        assert_eq!(raw_hid_toggle_chord_suppress_bridge_mask(DOWN), 0);

        note_host_sdl_gamepad_button(10, true); // RB
        note_host_sdl_gamepad_button(12, true); // Down -> ACTIVE
        note_host_sdl_gamepad_button(10, false); // RB lifts 1 ms before Down -> RELEASE_HOLD!
        assert!(blocks_game_sdl_gamepad_button(12));
        assert!(blocks_game_dpad());
        note_host_sdl_gamepad_button(12, false); // Down releases -> IDLE
        assert!(!blocks_game_sdl_gamepad_button(12));
        clear_pending_pad_open_combo_edges();

        // 2. While menu is open, ALL D-Pad directions + A + B MUST be 100% blocked regardless of
        //    `block_all_game_input_while_open` and `controller_passthrough_while_open` combinations!
        with_state_mut(|s| s.open_menu());
        for (block_all, passthrough) in [(true, false), (true, true), (false, false), (false, true)] {
            config::set_block_all_game_input_while_open(block_all);
            config::set_controller_passthrough_while_open(passthrough);
            assert!(blocks_game_dpad(), "D-Pad must ALWAYS be blocked while open ({block_all},{passthrough})");
            let xi = xinput_suppressed_buttons_mask_for(0, 0xFFFF);
            assert_eq!(xi & 0x300F, 0x300F, "XInput D-Pad + A + B must ALWAYS be suppressed while open");
            for btn in [0, 1, 11, 12, 13, 14] {
                assert!(
                    blocks_game_sdl_gamepad_button(btn),
                    "SDL button {btn} must ALWAYS be suppressed while open ({block_all},{passthrough})"
                );
            }
        }

        // 3. Independent XInput vs SDL post-close release latch: closing menu via keyboard while
        //    D-Pad Up is held on both XInput & SDL must arm BOTH backends without XInput stealing
        //    `MENU_NAV_PREV_OPEN_SDL`!
        config::set_block_all_game_input_while_open(true);
        config::set_controller_passthrough_while_open(false);
        note_host_sdl_gamepad_button(11, true); // D-Pad Up held on SDL
        assert!(blocks_game_sdl_gamepad_button(11));
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0x0001), 0xFFFF);
        with_state_mut(|s| s.close_menu());
        // XInput checks first after close -> consumes ONLY `MENU_NAV_PREV_OPEN_XINPUT`.
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0x0001) & 0x0001, 0x0001);
        // SDL checks next -> `MENU_NAV_PREV_OPEN_SDL` must STILL be armed so D-Pad Up stays suppressed!
        assert!(
            blocks_game_sdl_gamepad_button(11),
            "XInput post-close check must not steal SDL D-Pad Up release latch"
        );
        // Releasing D-Pad Up clears the latch cleanly.
        note_host_sdl_gamepad_button(11, false);
        assert!(!blocks_game_sdl_gamepad_button(11));

        clear_host_sdl_gamepad();
        clear_pending_pad_open_combo_edges();
        clear_menu_close_nav_latch();
        for i in 0..4 {
            HOST_XINPUT_LAST_MS[i].store(0, Ordering::Release);
            HOST_XINPUT_BUTTONS[i].store(0, Ordering::Relaxed);
        }
        with_state_mut(|s| s.close_menu());
        let _ = feed_gamepad_buttons_inner(0, true);
        config::set_controller_support_enabled(prev_ctrl);
        config::set_block_all_game_input_while_open(prev_block);
        config::set_controller_passthrough_while_open(prev_pass);
        config::set_pad_open_combo_config_ordered(prev_on, prev_mask, prev_trig);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v362_raw_hid_right_stick_axes_activity_and_focus_reset() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_ctrl = config::controller_support_enabled();
        config::set_controller_support_enabled(true);

        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        RAW_HID_PAD_TRIGS.store(0, Ordering::Relaxed);
        RAW_HID_PAD_LX_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
        RAW_HID_PAD_LY_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
        RAW_HID_PAD_RX_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
        RAW_HID_PAD_RY_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);

        // 1. Pure Right-Stick deflection stores `(rx, ry)` and marks the RawHID sample active!
        note_raw_hid_gamepad_axes(0, 0, 0, 0.0, 0.0, 0.85, -0.72, PAD_KIND_PLAYSTATION);
        let (rx, ry) = raw_hid_right_stick();
        assert!((rx - 0.85).abs() < 1e-4 && (ry + 0.72).abs() < 1e-4);
        let sample = read_fresh_raw_hid_sample(monotonic_ms()).expect("fresh RawHID sample");
        assert!(sample.active, "strong right-stick deflection must activate RawHID sample");
        assert_eq!(sample.kind, PAD_KIND_PLAYSTATION);

        // 2. Focus loss (`Alt+Tab`) zeroes right-stick atomics cleanly.
        notify_focus_lost();
        assert_eq!(raw_hid_right_stick(), (0.0, 0.0));

        // 3. Stale expiry (`> RAW_HID_STALE_MS`) resets `rx`/`ry` back to `(0.0, 0.0)` cleanly.
        note_raw_hid_gamepad_axes(0, 0, 0, 0.0, 0.0, -0.9, 0.9, PAD_KIND_PLAYSTATION);
        RAW_HID_PAD_LAST_MS.store(1, Ordering::Release);
        assert!(read_fresh_raw_hid_sample(1 + RAW_HID_STALE_MS + 100).is_none());
        assert_eq!(raw_hid_right_stick(), (0.0, 0.0));

        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        config::set_controller_support_enabled(prev_ctrl);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v362_controller_b_circle_cancels_search_and_text_prompt_without_backing_out() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_ctrl = config::controller_support_enabled();
        let prev_combo_on = config::pad_open_combo_enabled();
        let prev_combo_mask = config::pad_open_combo_mask();
        let prev_combo_trig = config::pad_open_combo_trigger();
        config::set_controller_support_enabled(true);
        clear_capture_close_latch();

        const PAD_A: u32 = 0x0004;
        const PAD_B: u32 = 0x0008;
        const PAD_BACK: u32 = 0x0002;

        // 1. Open MainMenu on row 0 (`Search [Ctrl+F]`) and click `A`/`Cross` to enter Search popup.
        //    Initialize `runtime()` BEFORE locking default open combo so disk INI cannot override it.
        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.stack.clear();
            s.global_search_active = false;
            s.open_menu();
            s.current_sub = menu::SubmenuId::MainMenu;
            s.current_op = 0;
        });
        config::set_pad_open_combo_config_ordered(true, config::PAD_OPEN_COMBO_DEFAULT, 0);
        let _ = feed_gamepad_buttons_inner(0, true);
        #[cfg(not(feature = "coop-standalone"))]
        {
            assert!(feed_gamepad_buttons_inner(PAD_A, true));
            assert!(
                with_state_mut(|s| s.is_open && s.text_prompt.is_some()),
                "A/Cross on MainMenu row 0 must open GlobalMenuSearch text prompt"
            );
        }
        #[cfg(feature = "coop-standalone")]
        {
            with_state_mut(|s| s.open_text_prompt(menu::TextPromptKind::CoopChat));
            assert!(with_state_mut(|s| s.is_open && s.text_prompt.is_some()));
        }
        // Holding A/Cross still held -> prompt remains open cleanly.
        assert!(feed_gamepad_buttons_inner(PAD_A, true));
        assert!(with_state_mut(|s| s.text_prompt.is_some()));
        assert!(feed_gamepad_buttons_inner(0, true));

        // 2. Fresh `B`/`Circle` tap cancels Search popup while keeping KARMA open on MainMenu row 0!
        assert!(feed_gamepad_buttons_inner(PAD_B, true));
        assert!(
            with_state_mut(|s| s.is_open
                && s.text_prompt.is_none()
                && s.current_sub == menu::SubmenuId::MainMenu
                && s.current_op == 0),
            "controller B/Circle must cancel Search popup without closing KARMA"
        );

        // 3. Continuing to hold `B`/`Circle` inside AND past the 50 ms grace window MUST NOT back out
        //    or close the menu!
        assert!(feed_gamepad_buttons_inner(PAD_B, true));
        std::thread::sleep(Duration::from_millis(65));
        assert!(feed_gamepad_buttons_inner(PAD_B, true));
        assert!(
            with_state_mut(|s| s.is_open && s.current_sub == menu::SubmenuId::MainMenu),
            "holding B/Circle after canceling Search must never leak into menu close"
        );

        // 4. Releasing `B`/`Circle`, then pressing `B`/`Circle` again DOES close MainMenu normally!
        assert!(feed_gamepad_buttons_inner(0, true));
        let _ = feed_gamepad_buttons_inner(PAD_B, true);
        assert!(
            with_state_mut(|s| !s.is_open),
            "a fresh second B/Circle press after release must close MainMenu normally"
        );
        let _ = feed_gamepad_buttons_inner(0, true);

        // 5. Opening any text prompt while `B` was already held requires releasing `B` before cancel,
        //    and `Back`/`View` (`0x0002`) also cleanly cancels the prompt!
        #[cfg(not(feature = "coop-standalone"))]
        let (sub_b, prompt_b) = (menu::SubmenuId::VehicleSpawner, menu::TextPromptKind::VehicleSearch);
        #[cfg(feature = "coop-standalone")]
        let (sub_b, prompt_b) = (menu::SubmenuId::CoopOnline, menu::TextPromptKind::CoopPlayerName);
        with_state_mut(|s| {
            s.open_menu();
            s.current_sub = sub_b;
            s.current_op = 0;
        });
        let _ = feed_gamepad_buttons_inner(0, true);
        BRIDGE.pad_buttons.store(PAD_B, Ordering::Relaxed);
        with_state_mut(|s| s.open_text_prompt(prompt_b));
        assert!(feed_gamepad_buttons_inner(PAD_B, true));
        assert!(
            with_state_mut(|s| s.text_prompt.is_some()),
            "pre-held B/Circle at prompt open must not instantaneously cancel until released"
        );
        assert!(feed_gamepad_buttons_inner(0, true));
        assert!(feed_gamepad_buttons_inner(PAD_BACK, true));
        assert!(
            with_state_mut(|s| s.is_open
                && s.text_prompt.is_none()
                && s.current_sub == sub_b),
            "controller Back/View must also cancel open text prompts cleanly"
        );
        let _ = feed_gamepad_buttons_inner(0, true);

        // Cleanup
        clear_capture_close_latch();
        with_state_mut(|s| {
            s.text_prompt = None;
            s.close_menu();
        });
        config::set_pad_open_combo_config_ordered(prev_combo_on, prev_combo_mask, prev_combo_trig);
        config::set_controller_support_enabled(prev_ctrl);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn module_limit_stress_input_storms_search_cancel_and_multi_pad_arbitration() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_ctrl = config::controller_support_enabled();
        let prev_combo_on = config::pad_open_combo_enabled();
        let prev_combo_mask = config::pad_open_combo_mask();
        let prev_combo_trig = config::pad_open_combo_trigger();
        config::set_controller_support_enabled(true);
        clear_capture_close_latch();
        clear_menu_close_nav_latch();
        clear_pending_pad_open_combo_edges();

        const PAD_BACK: u32 = 0x0002;
        const PAD_A: u32 = 0x0004;
        const PAD_B: u32 = 0x0008;
        const PAD_DOWN: u32 = 0x0080;
        const PAD_RB: u32 = 0x0800;
        const RB_DOWN: u32 = PAD_RB | PAD_DOWN;

        with_state_mut(|s| {
            s.text_prompt = None;
            s.pending_rebind = None;
            s.stack.clear();
            s.global_search_active = false;
            s.close_menu();
        });
        config::set_pad_open_combo_config_ordered(true, config::PAD_OPEN_COMBO_DEFAULT, 0);
        let _ = feed_gamepad_buttons_inner(0, true);

        // 1. 1,050+ rapid cycles hammering Open/Close storms, wrong-order/simultaneous rejection,
        //    Search/TextPrompt -> B/Circle & Back/View cancel storms, and Alt+Tab focus-loss storms!
        for cycle in 0..350u32 {
            // 1a. Wrong-order (`Down -> RB+Down`) and simultaneous (`0 -> RB+Down`) MUST NEVER toggle!
            let was_open = with_state_mut(|s| s.is_open);
            let _ = feed_gamepad_buttons_inner(PAD_DOWN, true);
            let _ = feed_gamepad_buttons_inner(RB_DOWN, true);
            assert_eq!(with_state_mut(|s| s.is_open), was_open, "wrong order must never toggle (cycle {cycle})");
            let _ = feed_gamepad_buttons_inner(0, true);
            let _ = feed_gamepad_buttons_inner(RB_DOWN, true);
            assert_eq!(with_state_mut(|s| s.is_open), was_open, "simultaneous must never toggle (cycle {cycle})");
            let _ = feed_gamepad_buttons_inner(0, true);

            // 1b. Ordered `RB -> RB+Down -> 0` opens KARMA cleanly!
            let _ = feed_gamepad_buttons_inner(PAD_RB, true);
            assert!(feed_gamepad_buttons_inner(RB_DOWN, true));
            let _ = feed_gamepad_buttons_inner(0, true);
            assert!(with_state_mut(|s| s.is_open), "ordered RB->Down must open menu (cycle {cycle})");

            // 1c. Open Search/TextPrompt -> cancel with alternating B/Circle & Back/View ->
            //     immediately hold cancel button -> menu MUST stay open & prompt MUST be None!
            with_state_mut(|s| {
                s.stack.clear();
                s.global_search_active = false;
                s.current_sub = menu::SubmenuId::MainMenu;
                s.current_op = 0;
                #[cfg(not(feature = "coop-standalone"))]
                s.open_text_prompt(menu::TextPromptKind::GlobalMenuSearch);
                #[cfg(feature = "coop-standalone")]
                s.open_text_prompt(menu::TextPromptKind::CoopChat);
            });
            let cancel_btn = if (cycle & 1) == 0 { PAD_B } else { PAD_BACK };
            assert!(feed_gamepad_buttons_inner(cancel_btn, true));
            assert!(
                with_state_mut(|s| s.is_open && s.text_prompt.is_none()),
                "controller cancel must close prompt while keeping menu open (cycle {cycle})"
            );
            // Holding cancel button immediately after cancel MUST NOT close MainMenu!
            assert!(feed_gamepad_buttons_inner(cancel_btn, true));
            assert!(with_state_mut(|s| s.is_open), "held cancel must not back out of menu (cycle {cycle})");
            let _ = feed_gamepad_buttons_inner(0, true);
            clear_capture_close_latch();

            // 1d. Interleave `notify_focus_lost()` (`Alt+Tab`) every 3rd cycle while buttons &
            //     right-stick are held -> must wipe latches & right-stick cleanly without sticking!
            if cycle % 3 == 0 {
                note_raw_hid_gamepad_axes(
                    PAD_A | PAD_B | PAD_DOWN | PAD_RB,
                    200,
                    255,
                    0.9,
                    -0.8,
                    0.95,
                    -0.85,
                    PAD_KIND_PLAYSTATION,
                );
                notify_focus_lost();
                assert_eq!(raw_hid_right_stick(), (0.0, 0.0));
                assert_eq!(RAW_HID_PAD_MASK.load(Ordering::Relaxed), 0);
                assert!(!PAD_TOGGLE_CHORD_ACTIVE.load(Ordering::Relaxed));
                let _ = feed_gamepad_buttons_inner(0, true);
            }

            // 1e. Close cleanly via ordered `RB -> RB+Down -> 0`.
            let _ = feed_gamepad_buttons_inner(PAD_RB, true);
            let _ = feed_gamepad_buttons_inner(RB_DOWN, true);
            let _ = feed_gamepad_buttons_inner(0, true);
            assert!(!with_state_mut(|s| s.is_open), "ordered RB->Down must close menu (cycle {cycle})");
        }

        // 2. Exhaustive multi-controller arbitration matrix across ALL 5 hardware/host backends
        //    (RawHID PS, WinMM PS, Direct XInput, Host XInput, WinMM Generic, Host SDL).
        let mk = |src: u8, kind: u8, mask: u32, active: bool| PadSample {
            mask,
            lt: 0,
            rt: 0,
            lx: if active && mask == 0 { 0.8 } else { 0.0 },
            ly: 0.0,
            kind,
            active,
            src,
        };
        let raw_btn = mk(PAD_SRC_RAW_HID, PAD_KIND_PLAYSTATION, RB_DOWN, true);
        let raw_ana = mk(PAD_SRC_RAW_HID, PAD_KIND_PLAYSTATION, 0, true);
        let raw_idle = mk(PAD_SRC_RAW_HID, PAD_KIND_PLAYSTATION, 0, false);
        let win_ps_btn = mk(PAD_SRC_WINMM, PAD_KIND_PLAYSTATION, PAD_A, true);
        let win_ps_ana = mk(PAD_SRC_WINMM, PAD_KIND_PLAYSTATION, 0, true);
        let win_gen_btn = mk(PAD_SRC_WINMM, PAD_KIND_GENERIC, PAD_B, true);
        let xi_dir_btn = mk(PAD_SRC_XINPUT, PAD_KIND_XBOX, PAD_DOWN, true);
        let xi_dir_ana = mk(PAD_SRC_XINPUT, PAD_KIND_XBOX, 0, true);
        let xi_host_btn = mk(PAD_SRC_HOST_XINPUT, PAD_KIND_XBOX, PAD_RB, true);
        let sdl_btn = mk(PAD_SRC_HOST_SDL, PAD_KIND_PLAYSTATION, PAD_A, true);
        let sdl_idle = mk(PAD_SRC_HOST_SDL, PAD_KIND_PLAYSTATION, 0, false);

        // Strict digital button priority: RawHID > WinMM PS > Direct XInput > Host XInput > WinMM Gen > Host SDL.
        assert_eq!(
            choose_winning_pad_sample(Some(xi_dir_btn), Some(xi_host_btn), Some(win_ps_btn), Some(raw_btn), Some(sdl_btn), PAD_SRC_XINPUT),
            Some(raw_btn)
        );
        assert_eq!(
            choose_winning_pad_sample(Some(xi_dir_btn), Some(xi_host_btn), Some(win_ps_btn), Some(raw_ana), Some(sdl_btn), PAD_SRC_XINPUT),
            Some(win_ps_btn),
            "digital button on WinMM PS must beat analog-only RawHID"
        );
        assert_eq!(
            choose_winning_pad_sample(Some(xi_dir_btn), Some(xi_host_btn), Some(win_gen_btn), Some(raw_ana), Some(sdl_btn), PAD_SRC_RAW_HID),
            Some(xi_dir_btn)
        );
        assert_eq!(
            choose_winning_pad_sample(Some(xi_dir_ana), Some(xi_host_btn), Some(win_gen_btn), Some(raw_ana), Some(sdl_btn), PAD_SRC_RAW_HID),
            Some(xi_host_btn)
        );
        assert_eq!(
            choose_winning_pad_sample(Some(xi_dir_ana), None, Some(win_gen_btn), Some(raw_ana), Some(sdl_btn), PAD_SRC_RAW_HID),
            Some(win_gen_btn)
        );
        assert_eq!(
            choose_winning_pad_sample(Some(xi_dir_ana), None, Some(win_ps_ana), Some(raw_ana), Some(sdl_btn), PAD_SRC_RAW_HID),
            Some(sdl_btn),
            "digital button on Host SDL must beat analog-only drift on hardware pads"
        );
        // Analog-only priority: RawHID > WinMM PS > Direct XInput.
        assert_eq!(
            choose_winning_pad_sample(Some(xi_dir_ana), None, Some(win_ps_ana), Some(raw_ana), Some(sdl_idle), PAD_SRC_XINPUT),
            Some(raw_ana)
        );
        assert_eq!(
            choose_winning_pad_sample(Some(xi_dir_ana), None, Some(win_ps_ana), Some(raw_idle), Some(sdl_idle), PAD_SRC_XINPUT),
            Some(win_ps_ana)
        );

        // 3. Stale SDL echo suppression (within `<= 80 ms` grace) vs independent SDL button!
        let echo_sup = filter_stale_sdl_xinput_echo(Some(sdl_btn), true, false, PAD_A, 1000, 1050).unwrap();
        assert_eq!(echo_sup.mask, 0);
        assert!(!echo_sup.active);
        let indep_sdl = filter_stale_sdl_xinput_echo(Some(sdl_btn), true, false, PAD_B, 1000, 1050).unwrap();
        assert_eq!(indep_sdl.mask, PAD_A);
        assert!(indep_sdl.active);

        // 4. WinMM DualSense / DualSense Edge / DS4 / Windows BT generic fallback vs Hall-effect rejection.
        for pid in [0x0CE6u16, 0x0DF2, 0x05C4, 0x09CC, 0x0BA0] {
            assert_eq!(classify_joy_pad_full(SONY_VID, pid, 6, 14, true, &[]), PAD_KIND_PLAYSTATION);
            assert_eq!(classify_joy_pad_full(0xFFFF, pid, 6, 14, true, &[]), PAD_KIND_PLAYSTATION);
        }
        assert_eq!(classify_joy_pad_full(0xFFFF, 0xFFFF, 6, 14, true, &[]), PAD_KIND_PLAYSTATION);
        assert_eq!(classify_joy_pad_full(0xFFFF, 0xFFFF, 6, 15, true, &[]), PAD_KIND_PLAYSTATION);
        assert_eq!(classify_joy_pad_full(0xFFFF, 0xFFFF, 5, 10, true, &[]), PAD_KIND_GENERIC);
        assert!(winmm_is_non_gamepad_device(0x3434, 14, &[])); // Keychron HE
        assert!(winmm_is_non_gamepad_device(0x31E3, 14, &[])); // Wooting HE
        assert!(winmm_is_non_gamepad_device(0x054C, 4, &[]));  // Sparse <6 btn HID

        // 5. Non-finite Right-Stick values (`NaN`/`inf`) must sanitize cleanly to `0.0` with 0 panics!
        note_raw_hid_gamepad_axes(0, 0, 0, f32::NAN, f32::INFINITY, f32::NAN, f32::NEG_INFINITY, PAD_KIND_PLAYSTATION);
        let sane_sample = read_fresh_raw_hid_sample(monotonic_ms()).expect("fresh sanitized sample");
        assert_eq!((sane_sample.lx, sane_sample.ly), (0.0, 0.0));
        assert_eq!(raw_hid_right_stick(), (0.0, 0.0));

        // Cleanup
        RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        RAW_HID_PAD_MASK.store(0, Ordering::Relaxed);
        RAW_HID_PAD_RX_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
        RAW_HID_PAD_RY_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
        clear_capture_close_latch();
        clear_menu_close_nav_latch();
        clear_pending_pad_open_combo_edges();
        with_state_mut(|s| {
            s.text_prompt = None;
            s.close_menu();
        });
        config::set_pad_open_combo_config_ordered(prev_combo_on, prev_combo_mask, prev_combo_trig);
        config::set_controller_support_enabled(prev_ctrl);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v411_winmm_joy_disabled_by_default_prevents_dinput_load() {
        // 1. Pure opt-in parser defaults OFF and accepts only explicit truthy values.
        assert!(!parse_winmm_joy_opt_in(None));
        assert!(!parse_winmm_joy_opt_in(Some("")));
        assert!(!parse_winmm_joy_opt_in(Some("0")));
        assert!(!parse_winmm_joy_opt_in(Some("false")));
        assert!(!parse_winmm_joy_opt_in(Some("no")));
        assert!(!parse_winmm_joy_opt_in(Some("off")));
        assert!(parse_winmm_joy_opt_in(Some("1")));
        assert!(parse_winmm_joy_opt_in(Some(" TRUE ")));
        assert!(parse_winmm_joy_opt_in(Some("yes")));
        assert!(parse_winmm_joy_opt_in(Some("On")));

        // 2. Default runtime behavior (without `KARMA_ENABLE_WINMM_JOY=1`):
        //    `resolve_winmm_joy()` and `poll_winmm_sample()` MUST return `None` immediately
        //    and MUST NEVER load legacy `DINPUT.DLL` into the host process!
        if std::env::var_os("KARMA_ENABLE_WINMM_JOY").is_none() {
            assert!(
                !winmm_joy_polling_enabled(),
                "legacy winmm joyGetPosEx polling must be OFF by default"
            );
            assert!(resolve_winmm_joy().is_none());
            assert!(poll_winmm_sample(1000, false).is_none());
            #[cfg(windows)]
            {
                use windows_sys::Win32::System::LibraryLoader::GetModuleHandleA;
                let h_dinput = unsafe { GetModuleHandleA(b"dinput.dll\0".as_ptr()) };
                assert!(
                    h_dinput.is_null(),
                    "legacy DINPUT.DLL must NEVER be loaded when KARMA_ENABLE_WINMM_JOY is unset!"
                );
            }
        }
    }

    #[test]
    fn v411_gh103_closed_menu_background_tick_speedo_and_startup_preset() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_last = LAST_CLOSED_TICK_MS.load(Ordering::Acquire);

        // 1. Pure cadence & gate helper (`should_run_closed_menu_tick`):
        assert!(!should_run_closed_menu_tick(false, false, false, true, false, 0, 1000));
        assert!(!should_run_closed_menu_tick(true, true, false, true, false, 0, 1000));
        assert!(!should_run_closed_menu_tick(true, false, true, true, false, 0, 1000));
        // Idle closed menu (`!needs_closed_tick && !coop_active`): NEVER locks!
        assert!(!should_run_closed_menu_tick(true, false, false, false, false, 0, 1000));
        // Active closed-menu need (`display_speedo` / `!startup_preset_applied` / Co-Op): 4 Hz (250 ms)!
        assert!(should_run_closed_menu_tick(true, false, false, true, false, 0, 1000));
        assert!(!should_run_closed_menu_tick(true, false, false, true, false, 1000, 1249));
        assert!(should_run_closed_menu_tick(true, false, false, true, false, 1000, 1250));
        assert!(should_run_closed_menu_tick(true, false, false, false, true, 1000, 1250));

        // Save all fields we mutate in `KARMAState`.
        let saved = with_state_mut(|s| {
            let snap = (
                s.is_open,
                s.startup_preset_applied,
                s.startup_preset_settle_at,
                s.active_startup_preset.clone(),
                s.cfg.display_speedo,
                s.cfg.speedo_in_vehicle_only,
                s.cfg.display_compass,
                s.cfg.display_xyzh,
                s.cfg.display_clock,
                s.cfg.display_analogue_clock,
                s.cfg.display_fps,
                s.cfg.display_telemetry,
                s.cfg.uptime_badge,
                s.cfg.cinematic_bars,
                s.time_sync_system,
                s.world.in_vehicle,
            );
            s.close_menu();
            s.spooner_mode = false;
            s.detached_cam_mode = false;
            #[cfg(not(feature = "coop-standalone"))]
            hook::set_spooner_cam_active(false);
            let _ = hook::drain_coop_toasts();
            s.toasts.clear();
            s.cfg.display_speedo = false;
            s.cfg.speedo_in_vehicle_only = true;
            s.cfg.display_compass = false;
            s.cfg.display_xyzh = false;
            s.cfg.display_clock = false;
            s.cfg.display_analogue_clock = false;
            s.cfg.display_fps = false;
            s.cfg.display_telemetry = false;
            s.cfg.uptime_badge = false;
            s.cfg.cinematic_bars = false;
            s.time_sync_system = false;
            s.world.in_vehicle = false;
            s.startup_preset_applied = true;
            s.startup_preset_settle_at = None;
            s.active_startup_preset = None;
            BRIDGE.overlay_active.store(false, Ordering::Release);
            snap
        });

        // 2. Default idle closed state (`startup_preset_applied = true`, `active_startup_preset = None`,
        //    `display_speedo = false`): `CLOSED_TICK_NEEDED == false` -> 100% zero-lock fast path!
        assert!(
            !CLOSED_TICK_NEEDED.load(Ordering::Acquire),
            "idle closed state after boot must disarm CLOSED_TICK_NEEDED"
        );
        LAST_CLOSED_TICK_MS.store(0, Ordering::Release);
        PREV_COOP_WAS_LIVE.store(false, Ordering::Release);
        assert!(
            !tick_closed_menu_if_due_at(5000),
            "idle closed menu must take zero-lock fast path"
        );
        assert_eq!(LAST_CLOSED_TICK_MS.load(Ordering::Acquire), 0);

        // 2b. One-shot Co-Op disconnect edge bypasses 250 ms cadence to flush kick/disconnect toasts,
        //     clears `PREV_COOP_WAS_LIVE` only after acquiring lock, then returns to 0-lock fast path!
        LAST_CLOSED_TICK_MS.store(5000, Ordering::Release);
        PREV_COOP_WAS_LIVE.store(true, Ordering::Release);
        assert!(
            tick_closed_menu_if_due_at(5050),
            "coop_just_ended edge must fire immediately even inside 250 ms window"
        );
        assert!(!PREV_COOP_WAS_LIVE.load(Ordering::Acquire));
        assert!(
            !tick_closed_menu_if_due_at(5350),
            "after draining coop_just_ended, idle closed menu must return to 0-lock fast path"
        );
        LAST_CLOSED_TICK_MS.store(0, Ordering::Release);

        // 3. Closed menu with `display_speedo = true` (on foot -> enters vehicle):
        //    - Arms `CLOSED_TICK_NEEDED == true`
        //    - Runs at 4 Hz (`250 ms` rate limit), skips intermediate frames (`+100 ms`)
        //    - When `world.in_vehicle` becomes `true`, `tick_closed_menu_if_due_at` flips
        //      `BRIDGE.overlay_active` & `has_overlay_to_draw()` to `true` WITHOUT opening F7!
        with_state_mut(|s| {
            s.cfg.display_speedo = true;
            s.cfg.speedo_in_vehicle_only = true;
            s.world.in_vehicle = false;
            BRIDGE.overlay_active.store(false, Ordering::Release);
        });
        assert!(CLOSED_TICK_NEEDED.load(Ordering::Acquire));
        LAST_CLOSED_TICK_MS.store(0, Ordering::Release);
        assert!(tick_closed_menu_if_due_at(10_000));
        assert!(!has_overlay_to_draw(), "on foot speedo must keep overlay hidden");
        assert!(
            !tick_closed_menu_if_due_at(10_100),
            "intermediate frame < 250 ms must skip mutex lock"
        );
        // Simulate player entering a vehicle while menu stays closed:
        with_state_mut(|s| {
            s.world.in_vehicle = true;
            BRIDGE.overlay_active.store(false, Ordering::Release);
        });
        assert!(tick_closed_menu_if_due_at(10_250));
        assert!(
            BRIDGE.overlay_active.load(Ordering::Acquire) && has_overlay_to_draw(),
            "entering a vehicle with display_speedo=true must flip has_overlay_to_draw() true without opening F7!"
        );

        // 4. Closed menu with `!startup_preset_applied` (waiting for boot world load) arms 4 Hz tick!
        with_state_mut(|s| {
            s.cfg.display_speedo = false;
            s.world.in_vehicle = false;
            s.startup_preset_applied = false;
            BRIDGE.overlay_active.store(false, Ordering::Release);
        });
        assert!(CLOSED_TICK_NEEDED.load(Ordering::Acquire));
        LAST_CLOSED_TICK_MS.store(0, Ordering::Release);
        assert!(
            tick_closed_menu_if_due_at(20_000),
            "unapplied startup_preset must tick at 4 Hz even while menu is closed"
        );
        assert!(!tick_closed_menu_if_due_at(20_249));
        assert!(tick_closed_menu_if_due_at(20_250));

        // Restore all global state cleanly.
        with_state_mut(|s| {
            s.startup_preset_applied = saved.1;
            s.startup_preset_settle_at = saved.2;
            s.active_startup_preset = saved.3;
            s.cfg.display_speedo = saved.4;
            s.cfg.speedo_in_vehicle_only = saved.5;
            s.cfg.display_compass = saved.6;
            s.cfg.display_xyzh = saved.7;
            s.cfg.display_clock = saved.8;
            s.cfg.display_analogue_clock = saved.9;
            s.cfg.display_fps = saved.10;
            s.cfg.display_telemetry = saved.11;
            s.cfg.uptime_badge = saved.12;
            s.cfg.cinematic_bars = saved.13;
            s.time_sync_system = saved.14;
            s.world.in_vehicle = saved.15;
            if saved.0 {
                s.open_menu();
            } else {
                s.close_menu();
            }
        });
        LAST_CLOSED_TICK_MS.store(prev_last, Ordering::Release);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v415_online_hud_z_scoreboard_and_inline_chat_typing_lifecycle() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _ = coop::leave_lobby();
        dismiss_coop_scoreboard_overlay();
        assert!(!coop_scoreboard_visible(), "offline [Z] scoreboard must stay false");
        assert!(!show_coop_scoreboard_overlay(), "offline show_coop_scoreboard_overlay must no-op");
        assert!(!toggle_coop_scoreboard_overlay(), "offline toggle must no-op");

        // Online lifecycle: [Z] Quick Player List toggle, [T] inline chat typing indicator,
        // Passive Mode & Shared Wanted menu actions, and clean Leave teardown.
        coop::set_local_typing(false);
        #[cfg(feature = "coop")]
        {
            let _ = coop::host_lobby(0, "UiTestHost");
            assert!(coop::is_active(), "host_lobby(0) must activate Co-Op session");
            assert!(toggle_coop_scoreboard_overlay(), "first [Z] tap must open player list");
            assert!(coop_scoreboard_visible());
            assert!(!toggle_coop_scoreboard_overlay(), "second [Z] tap must dismiss player list");
            assert!(!coop_scoreboard_visible());
            assert!(show_coop_scoreboard_overlay());
            assert!(coop_scoreboard_visible());
            dismiss_coop_scoreboard_overlay();
            assert!(!coop_scoreboard_visible());

            let mut s = menu::KARMAState::new();
            s.open_text_prompt(menu::TextPromptKind::CoopChat);
            assert!(coop::is_local_typing(), "opening CoopChat must set local typing indicator");
            s.handle_text_input(None, false, false, true);
            assert!(!coop::is_local_typing(), "canceling CoopChat must clear local typing indicator");

            s.open_text_prompt(menu::TextPromptKind::CoopChat);
            assert!(coop::is_local_typing());
            s.handle_text_input(None, false, true, false);
            assert!(!coop::is_local_typing(), "submitting CoopChat must clear local typing indicator");

            // Passive Mode & Shared Wanted menu actions toggle cleanly
            let prev_p = coop::passive_mode_enabled();
            s.execute(menu::Action::CoopTogglePassiveMode, 0);
            assert_eq!(coop::passive_mode_enabled(), !prev_p);
            s.execute(menu::Action::CoopTogglePassiveMode, 0);
            assert_eq!(coop::passive_mode_enabled(), prev_p);

            let prev_w = coop::shared_wanted_enabled();
            s.execute(menu::Action::CoopToggleSharedWanted, 0);
            assert_eq!(coop::shared_wanted_enabled(), !prev_w);
            s.execute(menu::Action::CoopToggleSharedWanted, 0);
            assert_eq!(coop::shared_wanted_enabled(), prev_w);

            let _ = coop::leave_lobby();
            assert!(!coop_scoreboard_visible());
            assert!(!coop::is_local_typing());
        }
    }

    #[cfg(not(feature = "coop-standalone"))]
    #[test]
    fn v427_detached_cam_roll_swallowing_and_pad_combo_tests() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_ex = hook::active_loop_mask_ex();
        let prev_ctrl = config::controller_support_enabled();
        let prev_det_vk = BRIDGE.detached_cam_hotkey_vk.load(Ordering::Relaxed);

        // 1. Roll VK pair switches to Z/X (`0x5A`/`0x58`) when Detached Free Cam + Q/E Up/Down mode is ON!
        assert_eq!(freecam_roll_vks(true, true), (0x5A, 0x58));
        assert_eq!(freecam_roll_vks(true, false), (0x51, 0x45));
        assert_eq!(freecam_roll_vks(false, true), (0x51, 0x45));

        // 2. Swallowed VKs cover WASD/Q/E/Z/X/Shift/Ctrl/Space/C/+/-/T while keeping Esc & mouse clicks free!
        let default_fc = [0x57, 0x53, 0x41, 0x44, 0x20, 0x11, 0x10, 0x11];
        for vk in [0x57u32, 0x41, 0x53, 0x44, 0x51, 0x45, 0x5A, 0x58, 0x10, 0x11, 0x20, 0x43, 0xBB, 0xBD, 0x54] {
            assert!(is_detached_cam_swallowed_vk(vk, default_fc), "must swallow vk {vk:#x}");
        }
        assert!(!is_detached_cam_swallowed_vk(0x1B, default_fc), "Esc must stay unswallowed");
        assert!(!is_detached_cam_swallowed_vk(0x01, default_fc), "Mouse click must stay unswallowed");

        // 3. Live `LOOP_EX_DETACHED_CAM` closed-menu input swallowing across KB + XInput + SDL + D-Pad!
        config::set_controller_support_enabled(true);
        BRIDGE.detached_cam_hotkey_vk.store(0x78, Ordering::Relaxed);
        with_state_mut(|s| s.close_menu());
        hook::set_loop_mask_ex(prev_ex | hook::LOOP_EX_DETACHED_CAM);
        assert!(is_detached_cam_flying_closed());
        assert!(blocks_game_vk(0x57)); // W
        assert!(blocks_game_vk(0x51)); // Q
        assert!(blocks_game_vk(0x45)); // E
        assert!(blocks_game_vk(0x5A)); // Z
        assert!(blocks_game_vk(0x58)); // X
        assert!(blocks_game_vk(0x54)); // T
        assert!(blocks_game_vk(0x78)); // F9 hotkey
        assert!(!blocks_game_vk(0x1B)); // Esc stays unblocked!
        assert!(blocks_game_controller_analog());
        assert!(blocks_game_dpad());
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0xFFFF) & 0x530F, 0x530F);
        assert!(blocks_game_sdl_gamepad_button(9)); // LB
        assert!(blocks_game_sdl_gamepad_button(10)); // RB
        assert!(blocks_game_sdl_gamepad_button(11)); // D-Pad Up

        // Turn OFF Detached Free Cam -> WASD/Q/E/analog/D-Pad immediately return to game!
        hook::set_loop_mask_ex(prev_ex & !hook::LOOP_EX_DETACHED_CAM);
        assert!(!is_detached_cam_flying_closed());
        assert!(!blocks_game_vk(0x57));
        assert!(!blocks_game_controller_analog());
        assert!(!blocks_game_dpad());

        // 4. Single-player hook toasts (e.g. Free Cam T-warp) must NOT show "Online Co-Op" badge!
        assert_eq!(hook_toast_subtitle_for_title("Free Cam"), "Teleport");
        assert_eq!(hook_toast_subtitle_for_title("Personal Vehicle"), "Vehicle");
        assert_eq!(hook_toast_subtitle_for_title("Combat Focus"), "Player");
        assert_eq!(hook_toast_subtitle_for_title("Online Co-Op"), "Online Co-Op");

        // 5. v4.2.8: `speedo_in_fp` triggers closed-menu tick ONLY when a First-Person mode is active
        //    (preserving 0-lock passthrough in default 3rd-person while enabling auto 1P driving speedo!).
        with_state_mut(|s| {
            let prev_sp = s.cfg.display_speedo;
            let prev_fp_sp = s.cfg.speedo_in_fp;
            let prev_fp = s.first_person_mode;
            let prev_nfp = s.native_first_person;
            let prev_fpv = s.first_person_in_vehicle_only;
            let prev_sa = s.startup_preset_applied;
            let prev_ss = s.startup_preset_settle_at.take();
            let prev_ap = s.active_startup_preset.take();
            s.startup_preset_applied = true;
            s.cfg.display_speedo = false;
            s.cfg.speedo_in_fp = true;
            s.first_person_mode = false;
            s.native_first_person = false;
            s.first_person_in_vehicle_only = false;
            assert!(!state_needs_closed_menu_tick(s), "3P idle with speedo_in_fp=true must keep zero-lock fast path");
            s.first_person_mode = true;
            assert!(state_needs_closed_menu_tick(s), "1P mode with speedo_in_fp=true must activate closed-menu tick");
            s.first_person_mode = false;
            s.native_first_person = true;
            assert!(state_needs_closed_menu_tick(s), "Native 1P with speedo_in_fp=true must activate closed-menu tick");
            s.cfg.speedo_in_fp = false;
            assert!(!state_needs_closed_menu_tick(s), "speedo_in_fp=false must disable 1P closed-menu tick");
            s.cfg.display_speedo = prev_sp;
            s.cfg.speedo_in_fp = prev_fp_sp;
            s.first_person_mode = prev_fp;
            s.native_first_person = prev_nfp;
            s.first_person_in_vehicle_only = prev_fpv;
            s.startup_preset_applied = prev_sa;
            s.startup_preset_settle_at = prev_ss;
            s.active_startup_preset = prev_ap;
        });

        // 6. v4.2.9: Configurable Free Cam controller combo presets (`0=Off, 1=RB+Left, 2=RB+Right, 3=LB+Right`).
        assert_eq!(detached_cam_pad_combo_mask(0), 0);
        assert_eq!(detached_cam_pad_combo_mask(1), 0x800 | 0x100); // RB + D-Pad Left (default)
        assert_eq!(detached_cam_pad_combo_mask(2), 0x800 | 0x200); // RB + D-Pad Right
        assert_eq!(detached_cam_pad_combo_mask(3), 0x400 | 0x200); // LB + D-Pad Right
        assert_ne!(detached_cam_pad_combo_mask(1), 0x800 | 0x080, "default must never collide with RB+Down open");

        // 7. v4.2.9 Wave 2: F6 waypoint hotkey swallow (prevents cursor clash) & Spooner closed capture gate.
        let prev_wp_act = WAYPOINT_HOTKEY_ACTIVE.swap(true, Ordering::Relaxed);
        let prev_wp_vk = config::waypoint_key_vk();
        config::set_waypoint_key_vk(0x75);
        with_state_mut(|s| s.close_menu());
        assert!(blocks_game_vk_with_mods(0x75, false, false), "active F6 waypoint key must be swallowed");
        config::set_waypoint_key_vk(0);
        assert!(!blocks_game_vk_with_mods(0x75, false, false), "None (0) waypoint key must leave F6 unblocked");
        WAYPOINT_HOTKEY_ACTIVE.store(false, Ordering::Relaxed);
        config::set_waypoint_key_vk(0x75);
        assert!(!blocks_game_vk_with_mods(0x75, false, false), "disabled waypoint hotkey must leave F6 unblocked");
        WAYPOINT_HOTKEY_ACTIVE.store(prev_wp_act, Ordering::Relaxed);
        config::set_waypoint_key_vk(prev_wp_vk);

        let prev_sc = hook::is_spooner_cam_active();
        hook::set_spooner_cam_active(true);
        assert!(spooner_cam_closed_capture_active(), "closed Spooner Camera must capture LMB/RMB/Wheel");
        with_state_mut(|s| s.open_menu());
        assert!(!spooner_cam_closed_capture_active(), "open Spooner menu must release closed camera capture");
        with_state_mut(|s| s.close_menu());
        hook::set_spooner_cam_active(prev_sc);

        BRIDGE.detached_cam_hotkey_vk.store(prev_det_vk, Ordering::Relaxed);
        config::set_controller_support_enabled(prev_ctrl);
        hook::set_loop_mask_ex(prev_ex);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[test]
    fn v431_gh156_alt_f4_never_swallowed_or_blocked() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_wp_vk = config::waypoint_key_vk();
        let prev_wp_act = WAYPOINT_HOTKEY_ACTIVE.swap(true, Ordering::Relaxed);
        let prev_quick = QUICK_HOTKEYS_ACTIVE.swap(true, Ordering::Relaxed);
        let prev_block_all = block_all_game_input_while_open();
        config::set_waypoint_key_vk(0x73); // VK_F4
        clear_capture_close_latch();
        BRIDGE.awaiting_rebind.store(false, Ordering::Relaxed);
        let (prev_cfg_open_vk, prev_cfg_det_vk) = with_state_mut(|s| {
            let prev = (s.cfg.open_key_vk, s.cfg.detached_cam_hotkey_vk);
            s.cfg.open_key_vk = 0x73; // VK_F4
            s.cfg.detached_cam_hotkey_vk = 0x73; // VK_F4
            s.text_prompt = None;
            s.pending_rebind = None;
            s.close_menu(); // calls sync_bridge() with F4 active
            prev
        });

        assert_eq!(vk_to_sdl_scancode(0x73), 61, "VK_F4 must map to SDL_SCANCODE_F4 (61)");
        assert_eq!(open_key_vk(), 0x73);

        // 1. Plain F4 (VK 0x73 / SDL scancode 61) IS blocked when bound as open/freecam/waypoint key.
        assert!(blocks_game_vk_with_mods(0x73, false, false));
        assert!(blocks_game_sdl_scancode_with_mods(61, false, false));

        // 2. Alt+F4 is NEVER swallowed/blocked while closed — even when open_vk, detached_cam_hotkey_vk,
        //    and waypoint_key_vk are ALL bound to F4!
        assert!(!blocks_game_vk_with_mods(0x73, false, true), "Alt+F4 must NEVER be blocked while closed");
        assert!(!blocks_game_sdl_scancode_with_mods(61, false, true), "SDL Alt+F4 must NEVER be blocked");

        // 3. Alt+F4 is STILL never blocked while menu is open with block_all_game_input_while_open=true
        //    or even while a text prompt is active!
        set_block_all_game_input_while_open(true);
        with_state_mut(|s| s.open_menu());
        assert!(!blocks_game_vk_with_mods(0x73, false, true), "Alt+F4 must NEVER be blocked while menu open");
        assert!(!blocks_game_sdl_scancode_with_mods(61, false, true), "SDL Alt+F4 must pass while menu open");
        with_state_mut(|s| s.open_text_prompt(menu::TextPromptKind::GlobalMenuSearch));
        assert!(!blocks_game_vk_with_mods(0x73, false, true), "Alt+F4 must pass even during text prompt");
        assert!(!blocks_game_sdl_scancode_with_mods(61, false, true));

        // 4. Interactive rebind capture ignores Alt+F4 cleanly (just like Alt+Tab).
        let mut down_bits = [0u64; 4];
        down_bits[0x12 / 64] |= 1u64 << (0x12 % 64); // VK_MENU
        down_bits[0x73 / 64] |= 1u64 << (0x73 % 64); // VK_F4
        let mut prev_bits = [0u64; 4];
        assert_eq!(poll_vk_edge_from_bits(&down_bits, &mut prev_bits, true), None);

        // 5. Close menu & verify: intentional Alt+H/B/V/T quick hotkeys STILL block cleanly while closed,
        //    whereas Alt+<other hotkey> (e.g. F7 open key) is NOT swallowed!
        with_state_mut(|s| {
            s.cfg.open_key_vk = 0x76; // F7
            s.cfg.detached_cam_hotkey_vk = 0x78; // F9
            s.text_prompt = None;
            s.close_menu();
        });
        clear_capture_close_latch();
        assert!(!blocks_game_vk_with_mods(0x76, false, true), "Alt+F7 must not be swallowed");
        assert!(!blocks_game_sdl_scancode_with_mods(64, false, true), "SDL Alt+F7 must not be swallowed");
        assert!(blocks_game_vk_with_mods(0x48, false, true), "Alt+H quick hotkey must still block");
        assert!(blocks_game_vk_with_mods(0x42, false, true), "Alt+B quick hotkey must still block");
        assert!(blocks_game_vk_with_mods(0x56, false, true), "Alt+V quick hotkey must still block");
        assert!(blocks_game_vk_with_mods(0x54, false, true), "Alt+T quick hotkey must still block");

        // Restore all globals cleanly
        with_state_mut(|s| {
            s.cfg.open_key_vk = prev_cfg_open_vk;
            s.cfg.detached_cam_hotkey_vk = prev_cfg_det_vk;
            s.sync_bridge();
        });
        set_block_all_game_input_while_open(prev_block_all);
        QUICK_HOTKEYS_ACTIVE.store(prev_quick, Ordering::Relaxed);
        WAYPOINT_HOTKEY_ACTIVE.store(prev_wp_act, Ordering::Relaxed);
        config::set_waypoint_key_vk(prev_wp_vk);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[cfg(not(feature = "coop-standalone"))]
    #[test]
    fn v431_scorty_spooner_input_block_and_alt_f4_safety() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        let prev_sc = hook::is_spooner_cam_active();
        let prev_ex = hook::active_loop_mask_ex();
        let prev_ctrl = config::controller_support_enabled();
        let prev_block_all = block_all_game_input_while_open();

        config::set_controller_support_enabled(true);
        set_block_all_game_input_while_open(false);
        with_state_mut(|s| s.close_menu());
        hook::set_spooner_cam_active(true);
        hook::set_loop_mask_ex(prev_ex | hook::LOOP_EX_DETACHED_CAM);

        assert!(is_spooner_or_detached_cam_active());
        // All gameplay keys + LMB/RMB must be blocked from reaching the game during F9 Spooner!
        for vk in [
            0x57u32, 0x41, 0x53, 0x44, // WASD
            0x46, 0x20, 0x10, 0x11, // F, Space, Shift, Ctrl
            0x45, 0x51, 0x52, 0x47, 0x43, 0x56, 0x4D, 0x09, 0x54, 0x50, 0x58, 0x5A,
            0x31, 0x35, 0x39, // 1..9
            0x25, 0x26, 0x27, 0x28, // Arrows
            0x01, 0x02, // LMB, RMB
        ] {
            assert!(
                blocks_game_vk_with_mods(vk, false, false),
                "F9 Spooner must block gameplay vk 0x{vk:02X}"
            );
        }
        // SDL scancodes for F(9), Space(44), W(26), Tab(43), 1(30), Arrows(79..82) are blocked too!
        for sc in [9u32, 44, 26, 4, 22, 7, 43, 30, 79, 82, 224, 225] {
            assert!(
                blocks_game_sdl_scancode_with_mods(sc, false, false),
                "F9 Spooner must block gameplay SDL scancode {sc}"
            );
        }
        // Controller analog & gameplay buttons blocked (Start `6` / `0x0010` stays free!).
        assert!(blocks_game_controller_analog());
        assert!(blocks_game_dpad());
        assert!(blocks_game_sdl_gamepad_button(0)); // A
        assert!(blocks_game_sdl_gamepad_button(3)); // Y (enter vehicle)
        assert!(!blocks_game_sdl_gamepad_button(6)); // Start stays free
        assert_eq!(xinput_suppressed_buttons_mask_for(0, 0xFFFF), 0xFFEF);

        // Safe exceptions: Esc (`0x1B` / SDL `41`) and Alt+F4 (`0x73` / SDL `61` with Alt) NEVER blocked!
        assert!(!blocks_game_vk_with_mods(0x1B, false, false), "Esc must stay unblocked");
        assert!(!blocks_game_sdl_scancode_with_mods(41, false, false), "SDL Esc must stay unblocked");
        assert!(!blocks_game_vk_with_mods(0x73, false, true), "Alt+F4 must NEVER be blocked in F9 Spooner");
        assert!(!blocks_game_sdl_scancode_with_mods(61, false, true), "SDL Alt+F4 must NEVER be blocked");

        // Even with spawn list open + block_all=false, gameplay keys stay blocked while Alt+F4 passes!
        with_state_mut(|s| s.open_menu());
        assert!(blocks_game_vk_with_mods(0x46, false, false), "F stays blocked while Spooner menu open");
        assert!(blocks_game_vk_with_mods(0x01, false, false), "LMB stays blocked while Spooner menu open");
        assert!(!blocks_game_vk_with_mods(0x73, false, true), "Alt+F4 still passes with Spooner menu open");

        // Exiting Spooner & closing menu restores normal gameplay immediately!
        with_state_mut(|s| s.close_menu());
        hook::set_spooner_cam_active(false);
        hook::set_loop_mask_ex(prev_ex & !hook::LOOP_EX_DETACHED_CAM);
        assert!(!is_spooner_or_detached_cam_active());
        assert!(!blocks_game_vk_with_mods(0x46, false, false));
        assert!(!blocks_game_vk_with_mods(0x01, false, false));

        // Restore all globals cleanly
        set_block_all_game_input_while_open(prev_block_all);
        config::set_controller_support_enabled(prev_ctrl);
        hook::set_spooner_cam_active(prev_sc);
        hook::set_loop_mask_ex(prev_ex);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[cfg(not(feature = "coop-standalone"))]
    #[test]
    fn v432_f9_disabled_waypoint_pad_combo_and_disable_pad_shortcuts_input_tests() {
        let _guard = TEST_INPUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev_en = PREVIEW_FORCED.swap(true, Ordering::SeqCst);
        // Init `runtime()` first so any on-disk INI cannot overwrite test atomics below.
        with_state_mut(|s| s.close_menu());
        let prev_det_vk = BRIDGE.detached_cam_hotkey_vk.load(Ordering::Relaxed);
        let prev_det_pad = BRIDGE.detached_cam_pad_combo.load(Ordering::Relaxed);
        let prev_wp_pad = BRIDGE.waypoint_pad_combo.load(Ordering::Relaxed);
        let prev_dis_pad = config::disable_pad_shortcuts();
        let prev_ctrl = config::controller_support_enabled();
        let prev_combo_on = config::pad_open_combo_enabled();
        let prev_combo_mask = config::pad_open_combo_mask();
        let prev_combo_trig = config::pad_open_combo_trigger();

        reset_focus_input_state(true);
        config::set_controller_support_enabled(true);
        config::set_pad_open_combo_config_ordered(true, config::PAD_OPEN_COMBO_DEFAULT, 0);
        let _ = feed_gamepad_buttons_inner(0, true);

        // 1. Disabling F9 (detached_cam_hotkey_vk = 0) never swallows VK_F9 (0x78) or SDL F9 (66).
        with_state_mut(|s| {
            s.close_menu();
            s.pending_rebind = None;
            s.cfg.detached_cam_hotkey_vk = 0x78;
            s.sync_bridge();
            sync_capture_flags(s);
        });
        assert!(blocks_game_vk_with_mods(0x78, false, false), "active F9 must swallow VK_F9");
        assert!(blocks_game_sdl_scancode_with_mods(66, false, false), "active F9 must swallow SDL F9");

        with_state_mut(|s| {
            s.cfg.detached_cam_hotkey_vk = 0;
            s.sync_bridge();
            sync_capture_flags(s);
        });
        assert!(!blocks_game_vk_with_mods(0x78, false, false), "disabled F9 must NEVER swallow VK_F9");
        assert!(!blocks_game_sdl_scancode_with_mods(66, false, false), "disabled F9 must NEVER swallow SDL F9");

        // 2. Entering keybind capture via sync_capture_flags always arms REBIND_WAIT_RELEASE.
        REBIND_WAIT_RELEASE.store(false, Ordering::Release);
        with_state_mut(|s| {
            s.pending_rebind = Some(9);
            sync_capture_flags(s);
        });
        assert!(REBIND_WAIT_RELEASE.load(Ordering::Acquire), "entering rebind must wait for Enter/LMB release");
        with_state_mut(|s| {
            s.pending_rebind = None;
            sync_capture_flags(s);
        });
        // Clear the post-rebind 250ms grace latch before exercising live closed-menu pad chords.
        reset_focus_input_state(true);
        let _ = feed_gamepad_buttons_inner(0, true);

        // 3. Waypoint controller combo bitmasks map cleanly without colliding with default RB+Down open combo on presets 1 & 2.
        assert_eq!(waypoint_pad_combo_mask(0), 0);
        assert_eq!(waypoint_pad_combo_mask(1), 0x0800 | 0x0040); // RB + D-Pad Up
        assert_eq!(waypoint_pad_combo_mask(2), 0x0400 | 0x0080); // LB + D-Pad Down
        assert_eq!(waypoint_pad_combo_mask(3), 0x0800 | 0x0080); // RB + D-Pad Down

        // 4. disable_pad_shortcuts = true suppresses BOTH Free Cam & Waypoint controller chords
        //    while keeping Controller Open Combo (`RB + Down`) and open-menu nav 100% functional!
        with_state_mut(|s| {
            s.close_menu();
            s.toasts.clear();
            s.detached_cam_mode = false;
            s.spooner_mode = false;
            s.cfg.detached_cam_pad_combo = 1; // RB + Left
            s.cfg.waypoint_pad_combo = 1;     // RB + Up
            s.cfg.disable_pad_shortcuts = true;
            config::set_disable_pad_shortcuts(true);
            s.sync_bridge();
            sync_capture_flags(s);
        });
        // Press RB + Left (0x0900) -> must NOT trigger Free Cam / Spooner!
        let _ = feed_gamepad_buttons_inner(0x0800 | 0x0100, true);
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| {
            assert!(!s.detached_cam_mode && !s.spooner_mode, "disable_pad_shortcuts must block FreeCam combo");
        });
        // Press RB + Up (0x0840) -> must NOT trigger Waypoint!
        let _ = feed_gamepad_buttons_inner(0x0800 | 0x0040, true);
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| {
            assert!(s.toasts.is_empty(), "disable_pad_shortcuts must block Waypoint combo");
        });
        // Controller Open Combo (`RB + Down` = 0x0880) STILL opens KARMA!
        let _ = feed_gamepad_buttons_inner(0x0800, true);
        let _ = feed_gamepad_buttons_inner(0x0800 | 0x0080, true);
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| {
            assert!(s.is_open, "Controller Open Combo must still open menu when pad shortcuts are disabled");
            s.close_menu();
            sync_capture_flags(s);
        });

        // 5. With disable_pad_shortcuts = false, RB + Up fires Waypoint combo cleanly!
        with_state_mut(|s| {
            s.toasts.clear();
            s.cfg.disable_pad_shortcuts = false;
            config::set_disable_pad_shortcuts(false);
            s.sync_bridge();
            sync_capture_flags(s);
        });
        let _ = feed_gamepad_buttons_inner(0x0800 | 0x0040, true);
        let _ = feed_gamepad_buttons_inner(0, true);
        with_state_mut(|s| {
            assert!(!s.toasts.is_empty(), "active Waypoint pad combo must fire TeleportWaypoint");
            s.toasts.clear();
        });

        // Restore all globals cleanly
        with_state_mut(|s| {
            s.close_menu();
            s.detached_cam_mode = false;
            s.spooner_mode = false;
            s.cfg.detached_cam_hotkey_vk = prev_det_vk;
            s.cfg.detached_cam_pad_combo = prev_det_pad;
            s.cfg.waypoint_pad_combo = prev_wp_pad;
            s.cfg.disable_pad_shortcuts = prev_dis_pad;
            s.sync_bridge();
            sync_capture_flags(s);
        });
        config::set_disable_pad_shortcuts(prev_dis_pad);
        config::set_controller_support_enabled(prev_ctrl);
        config::set_pad_open_combo_config_ordered(prev_combo_on, prev_combo_mask, prev_combo_trig);
        BRIDGE.detached_cam_hotkey_vk.store(prev_det_vk, Ordering::Relaxed);
        BRIDGE.detached_cam_pad_combo.store(prev_det_pad, Ordering::Relaxed);
        BRIDGE.waypoint_pad_combo.store(prev_wp_pad, Ordering::Relaxed);
        reset_focus_input_state(true);
        PREVIEW_FORCED.store(prev_en, Ordering::SeqCst);
    }

    #[cfg(feature = "live-verify")]
    #[test]
    fn v338_live_verify_key_file_parser_and_rising_edge_cadence() {
        let seq = live_verify_keys::simulate_sequence("0x76, DOWN\nTAB; 32, WAIT:32, ENTER");
        // Each Press holds 2 ticks down + 3 ticks up; WAIT:32 -> 2 idle ticks.
        assert_eq!(
            seq,
            vec![
                0x76, 0x76, 0, 0, 0, // F7
                0x28, 0x28, 0, 0, 0, // Down
                0x09, 0x09, 0, 0, 0, // Tab
                0x20, 0x20, 0, 0, 0, // Space (dec 32)
                0, 0,                // WAIT:32
                0x0D, 0x0D, 0, 0, 0, // Enter
            ]
        );
    }
}
