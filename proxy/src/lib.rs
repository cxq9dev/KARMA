//! Universal DirectX 12 `dxgi.dll` drop-in proxy for `karma-dx12`.
//!
//! Drop `dxgi.dll` + `karmaStuff/` next to any DirectX 12 Windows `.exe`:
//! - Transparently forwards all 19 `System32\dxgi.dll` exports with zero ABI loss.
//! - Intercepts DX12 swapchain creation via COM vtable hooking (`CreateSwapChain`,
//!   `CreateSwapChainForHwnd`, `CreateSwapChainForCoreWindow`, and
//!   `CreateSwapChainForComposition`) to capture the live `ID3D12CommandQueue` & `ID3D12Device`.
//! - Leaves D3D11/D3D10/non-direct callers 100% untouched.
//! - Composites Vision Hax Post-FX and the KARMA DX12 overlay directly inside `Present` /
//!   `Present1` across SDR, sRGB, typeless, HDR10 (`R10G10B10A2`), and scRGB (`FP16`) swapchains
//!   with ~0.00 ms GPU overhead whenever the menu & HUD are hidden.
//! - Handles `ResizeBuffers` & `ResizeBuffers1`, skips `DXGI_PRESENT_TEST`, enforces the
//!   universal Frame Rate Cap, reports real VRAM/RAM telemetry, subclasses `HWND` for wheel +
//!   open-menu key blocking, and enables Live Memory Scanning + optional `rvas.json` hooks.

#![cfg(all(windows, target_arch = "x86_64"))]

use std::cell::{Cell, UnsafeCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, HWND as WinHwnd};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_FENCE_FLAG_NONE,
    D3D12_RESOURCE_BARRIER, D3D12_RESOURCE_BARRIER_0, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
    D3D12_RESOURCE_BARRIER_FLAG_NONE, D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
    D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATES,
    D3D12_RESOURCE_TRANSITION_BARRIER, ID3D12CommandAllocator, ID3D12CommandList,
    ID3D12CommandQueue, ID3D12Device, ID3D12Fence, ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_UNSPECIFIED, DXGI_FORMAT,
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_PRESENT_PARAMETERS, DXGI_QUERY_VIDEO_MEMORY_INFO,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIAdapter3,
    IDXGIFactory2, IDXGIFactory4, IDXGISwapChain1, IDXGISwapChain3,
};
use windows::core::{GUID, HRESULT, IUnknown, Interface};
#[cfg(feature = "proxy-dxgi")]
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HWND, LPARAM, LRESULT, SetLastError, WPARAM,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleA, GetModuleHandleW, GetProcAddress,
    LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW, LoadLibraryW,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOPY, VirtualProtect, VirtualQuery,
};
use windows_sys::Win32::System::ProcessStatus::{
    K32EnumProcessModules, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, GetCurrentProcess, GetCurrentThreadId, ResetEvent, Sleep,
    WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_WNDPROC, IsWindowVisible,
    RegisterClassW, SetWindowLongPtrW, UnregisterClassW, WM_CHAR, WM_KEYDOWN, WM_KEYUP,
    WM_MOUSEWHEEL, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

mod direct_sony_hid;

const NUM_ALLOCS: usize = 4;

static DLL_HMODULE: AtomicUsize = AtomicUsize::new(0);
static DLL_IMAGE_SIZE: AtomicUsize = AtomicUsize::new(0);
static DLL_DIR: OnceLock<PathBuf> = OnceLock::new();
static NON_PRIMARY_DXGI_MODE: AtomicBool = AtomicBool::new(false);
static VERSION_PROXY_MODE: AtomicBool = AtomicBool::new(false);
static CHAINED_DOWNSTREAM_DXGI_MODE: AtomicBool = AtomicBool::new(false);
static REAL_DXGI: AtomicUsize = AtomicUsize::new(0);
static INIT_EXPORTS_ONCE: Once = Once::new();
#[cfg(feature = "proxy-version")]
static REAL_VERSION: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static INIT_VERSION_EXPORTS_ONCE: Once = Once::new();
#[cfg(feature = "proxy-dxgi")]
static COMPANION_LOAD_ONCE: Once = Once::new();
static PROXY_BOOTED: Once = Once::new();
static BASE_SCAN_STARTED: AtomicBool = AtomicBool::new(false);

// Cached real System32\dxgi.dll export addresses for our 3 hooked + 16 pass-through entry points.
static FN_CREATE_FACTORY: AtomicUsize = AtomicUsize::new(0);
static FN_CREATE_FACTORY1: AtomicUsize = AtomicUsize::new(0);
static FN_CREATE_FACTORY2: AtomicUsize = AtomicUsize::new(0);
/// Direct `System32\dxgi.dll!CreateDXGIFactory*` entrypoints (never routed through
/// `dxgi_chain.dll`, `dxgi_orig.dll`, or Streamline/upscaler interposers) used for internal
/// VRAM queries and as a recursion-proof fallback if any chained DLL re-enters our proxy!
static SYS_CREATE_FACTORY: AtomicUsize = AtomicUsize::new(0);
static SYS_CREATE_FACTORY1: AtomicUsize = AtomicUsize::new(0);
static SYS_CREATE_FACTORY2: AtomicUsize = AtomicUsize::new(0);

#[cfg(any(feature = "proxy-dxgi", test))]
const CHAIN_DXGI_CANDIDATES: [&str; 3] = ["dxgi_chain.dll", "dxgi_orig.dll", "dxgi.dll.bak"];
/// Side-by-side companion modules that MUST keep their own canonical filename to initialize
/// (e.g. OptiScaler's `CheckWorkingMode` only activates for `OptiScaler.dll` / `OptiScaler.asi`
/// or exact Windows system proxy names and aborts on custom names like `dxgi_chain.dll` /
/// `dxgi_optiscaler.dll`). Loaded strictly outside `DllMain` and `INIT_EXPORTS_ONCE`!
#[cfg(any(feature = "proxy-dxgi", test))]
const COMPANION_MOD_CANDIDATES: [&str; 2] = ["OptiScaler.dll", "OptiScaler.asi"];
/// Safe runtime filenames under which OptiScaler can already be active in the host process.
const OPTISCALER_RUNTIME_MODULE_NAMES: [&str; 6] = [
    "OptiScaler.dll",
    "OptiScaler.asi",
    "dxgi.dll",
    "version.dll",
    "winmm.dll",
    "d3d12.dll",
];
/// Downstream DXGI proxy filenames loaded BY another primary `dxgi.dll` (e.g. OptiScaler's
/// built-in `dxgi-original.dll`, or ReShade/Special K chains `dxgi_orig.dll` / `dxgi_chain.dll`).
const DOWNSTREAM_DXGI_FILENAMES: [&str; 4] = [
    "dxgi-original.dll",
    "dxgi_orig.dll",
    "dxgi_chain.dll",
    "dxgi.dll.bak",
];

#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_APPLY_COMPAT: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_COMPAT_STRING: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_COMPAT_VALUE: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_D3D10_CREATE_DEV: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_D3D10_CREATE_LAYERED: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_D3D10_GET_LAYERED_SZ: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_D3D10_REG_LAYERS: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_DECLARE_REMOVAL: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_DUMP_JOURNAL: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_GET_DEBUG_IF1: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_REPORT_ADAPTER: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_PIX_BEGIN: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_PIX_END: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_PIX_STATE: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_SET_APPCOMPAT: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-dxgi")]
static PASSTHRU_UPDATE_HMD: AtomicUsize = AtomicUsize::new(0);

// Cached genuine System32\version.dll export addresses for all 17 Win32 version APIs
// (compiled exclusively into the dedicated `proxy-version` build so `dxgi.dll` and
// `KARMADX12.dll` never export unrelated Windows system DLL entrypoints).
#[cfg(feature = "proxy-version")]
static VER_GET_FILE_VERSION_INFO_A: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_GET_FILE_VERSION_INFO_W: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_GET_FILE_VERSION_INFO_EX_A: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_GET_FILE_VERSION_INFO_EX_W: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_GET_FILE_VERSION_INFO_SIZE_A: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_GET_FILE_VERSION_INFO_SIZE_W: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_GET_FILE_VERSION_INFO_SIZE_EX_A: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_GET_FILE_VERSION_INFO_SIZE_EX_W: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_GET_FILE_VERSION_INFO_BY_HANDLE: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_FIND_FILE_A: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_FIND_FILE_W: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_INSTALL_FILE_A: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_INSTALL_FILE_W: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_LANGUAGE_NAME_A: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_LANGUAGE_NAME_W: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_QUERY_VALUE_A: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "proxy-version")]
static VER_QUERY_VALUE_W: AtomicUsize = AtomicUsize::new(0);

#[cfg(feature = "proxy-dxgi")]
static CHAINED_BACKEND: OnceLock<String> = OnceLock::new();
#[cfg(feature = "proxy-dxgi")]
static COMPANION_BACKEND: OnceLock<String> = OnceLock::new();
#[cfg(feature = "proxy-dxgi")]
static SKIPPED_OPTISCALER_CHAIN: OnceLock<String> = OnceLock::new();
static WINE_VERSION_CACHE: OnceLock<Option<String>> = OnceLock::new();

#[inline]
fn chained_backend_label() -> Option<&'static str> {
    #[cfg(feature = "proxy-dxgi")]
    {
        CHAINED_BACKEND.get().map(String::as_str)
    }
    #[cfg(not(feature = "proxy-dxgi"))]
    {
        None
    }
}

/// Parses a NUL-terminated ASCII version string returned by `ntdll.dll!wine_get_version()`.
fn parse_wine_version_bytes(raw: &[u8]) -> Option<String> {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let slice = &raw[..end];
    if slice.is_empty() || slice.len() > 64 {
        return None;
    }
    let mut out = String::with_capacity(slice.len());
    for &b in slice {
        if (0x20..=0x7E).contains(&b) {
            out.push(b as char);
        }
    }
    let trimmed = out.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Detects Wine / Proton / CrossOver compatibility layers via `ntdll.dll!wine_get_version`
/// (cached once, zero file I/O, never force-loads any DLL).
fn detect_wine_version() -> Option<&'static str> {
    WINE_VERSION_CACHE
        .get_or_init(|| unsafe {
            let nt = GetModuleHandleA(b"ntdll.dll\0".as_ptr());
            if nt.is_null() {
                return None;
            }
            let proc = GetProcAddress(nt, b"wine_get_version\0".as_ptr())?;
            let get_ver: unsafe extern "C" fn() -> *const u8 = std::mem::transmute(proc);
            let ptr = get_ver();
            if is_valid_user_ptr(ptr as usize) && proxy_vm_range_valid(ptr as usize, 1, false) {
                let mut buf = [0u8; 64];
                let mut n = 0usize;
                let mut valid_page = (ptr as usize) >> 12;
                while n < buf.len() {
                    let cur = (ptr as usize) + n;
                    let pg = cur >> 12;
                    if pg != valid_page {
                        if !proxy_vm_range_valid(cur, 1, false) {
                            break;
                        }
                        valid_page = pg;
                    }
                    let b = *ptr.add(n);
                    if b == 0 {
                        break;
                    }
                    buf[n] = b;
                    n += 1;
                }
                if let Some(ver) = parse_wine_version_bytes(&buf[..n]) {
                    return Some(ver);
                }
            }
            Some("unknown".to_owned())
        })
        .as_deref()
}

#[inline]
fn is_wine_environment() -> bool {
    detect_wine_version().is_some()
}

/// Formats an optional ` wine=true` telemetry suffix strictly when running under Wine / Proton /
/// CrossOver (empty string on native Windows so native logs stay unchanged).
fn format_wine_log_suffix(wine_ver: Option<&str>) -> String {
    match wine_ver {
        Some(v) if !v.is_empty() && v != "unknown" => format!(" wine=true wine_ver={v}"),
        Some(_) => " wine=true".to_owned(),
        None => String::new(),
    }
}

/// Guards a resolved `System32\dxgi.dll` export address so a Wine/CrossOver loader returning our
/// own `HMODULE` (e.g. under `WINEDLLOVERRIDES="dxgi=n,b"`) can NEVER store a self-address into
/// `SYS_CREATE_FACTORY*`, `FN_CREATE_FACTORY*`, or `PASSTHRU_*`!
#[inline]
fn sanitize_sys_dxgi_export_addr(addr: usize, self_base: usize, self_size: usize) -> usize {
    if addr != 0 && !addr_in_module_range(addr, self_base, self_size) {
        addr
    } else {
        0
    }
}

/// Computes `[base, base + size_of_image)` for a mapped PE module (or `0` on invalid header).
fn module_image_size(base: usize) -> usize {
    if base < 0x10000 {
        return 0;
    }
    unsafe {
        let p = base as *const u8;
        if *(p as *const u16) != 0x5A4D {
            return 0;
        }
        let e_lfanew = *(p.add(0x3C) as *const u32) as usize;
        if !(0x40..0x4000).contains(&e_lfanew) {
            return 0;
        }
        let nt = p.add(e_lfanew);
        if *(nt as *const u32) != 0x0000_4550 {
            return 0;
        }
        *(nt.add(0x50) as *const u32) as usize
    }
}

#[inline]
fn addr_in_module_range(addr: usize, base: usize, size: usize) -> bool {
    base != 0 && size != 0 && addr >= base && addr < base.saturating_add(size)
}

#[inline]
fn addr_in_self_module(addr: usize) -> bool {
    let base = DLL_HMODULE.load(Ordering::Relaxed);
    let size = DLL_IMAGE_SIZE.load(Ordering::Relaxed);
    addr_in_module_range(addr, base, size)
}

/// Selects a chained DXGI export address (`cand_addr`) while guarding against bare PE export
/// forwarders (e.g. `dxgi.CreateDXGIFactory1` inside `dxgi_chain.dll`) that Windows resolves
/// back into our own `dxgi.dll` image (`[self_base, self_base + self_size)`), which would
/// otherwise cause infinite recursion! Always falls back cleanly to `System32\dxgi.dll` (`sys_addr`).
#[inline]
fn resolve_chained_export_addr(
    cand_addr: usize,
    sys_addr: usize,
    self_base: usize,
    self_size: usize,
) -> usize {
    let points_to_self = addr_in_module_range(cand_addr, self_base, self_size);
    if cand_addr != 0 && !points_to_self {
        cand_addr
    } else {
        sys_addr
    }
}

/// Resolves the real downstream `CreateDXGIFactory*` entrypoint for both primary drop-in
/// `dxgi.dll` mode (`iat_orig == 0` -> zero extra overhead) and non-primary `mods\` / injector
/// mode (`iat_orig != 0` -> chains through the captured host IAT / `GetProcAddress` target while
/// guaranteeing it never recurses back into `[self_base, self_base + self_size)`).
#[inline]
fn resolve_factory_dispatch_addr(iat_orig: usize, fn_real: usize) -> usize {
    if iat_orig == 0 {
        return fn_real;
    }
    let self_base = DLL_HMODULE.load(Ordering::Relaxed);
    let self_size = DLL_IMAGE_SIZE.load(Ordering::Relaxed);
    resolve_chained_export_addr(iat_orig, fn_real, self_base, self_size)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProxyLoadRole {
    /// Loaded as the process's primary `dxgi.dll` (zero-overhead drop-in proxy).
    PrimaryDxgi,
    /// Loaded as `version.dll` alongside an untouched third-party `dxgi.dll` (e.g. OptiScaler +
    /// Streamline FG, ReShade, or DLSS5): forwards all 17 `System32\version.dll` exports and
    /// attaches dynamically to DXGI/D3D12 via host IAT / `GetProcAddress` / late-attach hooks.
    VersionProxy,
    /// Loaded downstream by another primary `dxgi.dll` (e.g. OptiScaler's `dxgi-original.dll` or
    /// `plugins\dxgi.dll`, or a ReShade/Special K chain): forwards straight to `System32\dxgi.dll`
    /// with zero host DXGI IAT hijacking and zero recursive chain/companion loading.
    ChainedDownstreamDxgi,
    /// Loaded from a `mods\` folder (e.g. `KARMADX12.dll`) or via DLL injector alongside an
    /// already-loaded `dxgi.dll`; enables host PE IAT + dynamic `GetProcAddress` DXGI hooking.
    NonPrimaryDxgi,
    /// Another KARMA DX12 proxy instance is already active in the process.
    DuplicateProxy,
}

#[inline]
fn is_downstream_dxgi_filename(name: &str) -> bool {
    DOWNSTREAM_DXGI_FILENAMES
        .iter()
        .any(|cand| name.eq_ignore_ascii_case(cand))
}

#[inline]
const fn proxy_load_mode_label(
    version_proxy: bool,
    non_primary: bool,
    downstream_chain: bool,
) -> &'static str {
    if version_proxy {
        "version-proxy"
    } else if non_primary {
        "iat-hook"
    } else if downstream_chain {
        "downstream-chain"
    } else {
        "primary"
    }
}

/// Pure policy helper (`v4.1.0`): ONLY primary / downstream-chained `dxgi.dll` installs Phase-1
/// core IAT hooks during `DllMain` (strictly zero-alloc & zero-TLS via `proxy_safe_read`).
/// `NonPrimaryDxgi` (`mods\` / injector) and `VersionProxy` (`version.dll`) defer ALL
/// `VirtualProtect` / IAT patching strictly outside `LdrpLoaderLock` onto the post-`DllMain`
/// bootstrap thread so third-party mod loaders never race under the OS loader lock!
#[inline]
const fn should_install_iat_in_dllmain(role: ProxyLoadRole) -> bool {
    matches!(
        role,
        ProxyLoadRole::PrimaryDxgi | ProxyLoadRole::ChainedDownstreamDxgi
    )
}

/// Pure decision helper determining how this proxy DLL was loaded into the host process,
/// including `version.dll` coexistence (`VersionProxy`) and downstream chaining
/// (`dxgi-original.dll` or `plugins\dxgi.dll` under OptiScaler).
fn classify_proxy_load_role_ex(
    self_hmod: usize,
    primary_dxgi_hmod: usize,
    self_basename: Option<&str>,
    self_parent_dir: Option<&str>,
    primary_dxgi_is_karma: bool,
) -> ProxyLoadRole {
    if self_hmod == 0 {
        return ProxyLoadRole::PrimaryDxgi;
    }
    if primary_dxgi_is_karma {
        return ProxyLoadRole::DuplicateProxy;
    }
    if self_basename.is_some_and(|n| n.eq_ignore_ascii_case("version.dll")) {
        return ProxyLoadRole::VersionProxy;
    }
    if let Some(name) = self_basename
        && is_downstream_dxgi_filename(name)
    {
        return ProxyLoadRole::ChainedDownstreamDxgi;
    }
    if primary_dxgi_hmod != 0 && primary_dxgi_hmod != self_hmod {
        let is_plugins_dxgi = self_basename.is_some_and(|n| n.eq_ignore_ascii_case("dxgi.dll"))
            && self_parent_dir.is_some_and(|d| d.eq_ignore_ascii_case("plugins"));
        if is_plugins_dxgi {
            return ProxyLoadRole::ChainedDownstreamDxgi;
        }
        return ProxyLoadRole::NonPrimaryDxgi;
    }
    match self_basename {
        Some(name) if !name.eq_ignore_ascii_case("dxgi.dll") => ProxyLoadRole::NonPrimaryDxgi,
        _ => ProxyLoadRole::PrimaryDxgi,
    }
}

/// Pure decision helper determining how this proxy DLL was loaded into the host process.
#[cfg(test)]
fn classify_proxy_load_role(
    self_hmod: usize,
    primary_dxgi_hmod: usize,
    self_basename: Option<&str>,
    primary_dxgi_is_karma: bool,
) -> ProxyLoadRole {
    classify_proxy_load_role_ex(
        self_hmod,
        primary_dxgi_hmod,
        self_basename,
        None,
        primary_dxgi_is_karma,
    )
}

/// Pure guard deciding whether `hook_get_proc_address` should wrap a dynamic
/// `CreateDXGIFactory*` lookup with our factory hook.
#[inline]
fn should_intercept_dynamic_dxgi_proc(
    non_primary_mode: bool,
    h_module: usize,
    self_hmod: usize,
    self_size: usize,
    real_addr: usize,
    target_is_karma_proxy: bool,
) -> bool {
    non_primary_mode
        && h_module != 0
        && h_module != self_hmod
        && real_addr != 0
        && !addr_in_module_range(real_addr, self_hmod, self_size)
        && !target_is_karma_proxy
}

/// Zero-heap, loader-lock-safe basename extractor for a mapped module handle.
fn module_basename_ascii_lower<'a>(hmod: usize, out: &'a mut [u8; 96]) -> Option<&'a str> {
    if hmod < 0x10000 {
        return None;
    }
    let mut wpath = [0u16; 512];
    let n = unsafe {
        GetModuleFileNameW(hmod as *mut c_void, wpath.as_mut_ptr(), wpath.len() as u32) as usize
    };
    if n == 0 || n >= wpath.len() {
        return None;
    }
    let mut start = 0usize;
    for (i, &cu) in wpath[..n].iter().enumerate() {
        if cu == b'\\' as u16 || cu == b'/' as u16 {
            start = i + 1;
        }
    }
    let slice = &wpath[start..n];
    if slice.is_empty() {
        return None;
    }
    let take = slice.len().min(out.len());
    for (dst, &cu) in out[..take].iter_mut().zip(slice[..take].iter()) {
        *dst = if (0x20..=0x7E).contains(&cu) {
            (cu as u8).to_ascii_lowercase()
        } else {
            b'?'
        };
    }
    std::str::from_utf8(&out[..take]).ok()
}

/// Zero-heap, loader-lock-safe parent folder name extractor for a mapped module handle
/// (e.g. returns `Some("plugins")` for `...\plugins\dxgi.dll`).
fn module_parent_dirname_ascii_lower<'a>(hmod: usize, out: &'a mut [u8; 96]) -> Option<&'a str> {
    if hmod < 0x10000 {
        return None;
    }
    let mut wpath = [0u16; 512];
    let n = unsafe {
        GetModuleFileNameW(hmod as *mut c_void, wpath.as_mut_ptr(), wpath.len() as u32) as usize
    };
    if n == 0 || n >= wpath.len() {
        return None;
    }
    let mut last_sep = None;
    let mut prev_sep = None;
    for (i, &cu) in wpath[..n].iter().enumerate() {
        if cu == b'\\' as u16 || cu == b'/' as u16 {
            prev_sep = last_sep;
            last_sep = Some(i);
        }
    }
    let end = last_sep?;
    let start = prev_sep.map_or(0, |p| p + 1);
    if start >= end {
        return None;
    }
    let slice = &wpath[start..end];
    let take = slice.len().min(out.len());
    for (dst, &cu) in out[..take].iter_mut().zip(slice[..take].iter()) {
        *dst = if (0x20..=0x7E).contains(&cu) {
            (cu as u8).to_ascii_lowercase()
        } else {
            b'?'
        };
    }
    std::str::from_utf8(&out[..take]).ok()
}

/// Loader-lock-safe role check executed during `DllMain(DLL_PROCESS_ATTACH)`.
fn detect_proxy_load_role_early(self_hmod: usize) -> ProxyLoadRole {
    if self_hmod < 0x10000 {
        NON_PRIMARY_DXGI_MODE.store(false, Ordering::Release);
        VERSION_PROXY_MODE.store(false, Ordering::Release);
        CHAINED_DOWNSTREAM_DXGI_MODE.store(false, Ordering::Release);
        return ProxyLoadRole::PrimaryDxgi;
    }
    let dxgi_h = unsafe { GetModuleHandleA(b"dxgi.dll\0".as_ptr()) };
    let dxgi_hmod = dxgi_h as usize;
    let primary_is_other_karma = !dxgi_h.is_null()
        && dxgi_hmod != self_hmod
        && unsafe { GetProcAddress(dxgi_h, b"KARMADX12ProxyMarker\0".as_ptr()).is_some() };
    let ver_h = unsafe { GetModuleHandleA(b"version.dll\0".as_ptr()) };
    let version_is_other_karma = !ver_h.is_null()
        && (ver_h as usize) != self_hmod
        && unsafe { GetProcAddress(ver_h, b"KARMADX12ProxyMarker\0".as_ptr()).is_some() };
    let mut name_buf = [0u8; 96];
    let mut parent_buf = [0u8; 96];
    let basename = module_basename_ascii_lower(self_hmod, &mut name_buf);
    let parent_dir = module_parent_dirname_ascii_lower(self_hmod, &mut parent_buf);
    let raw_role = classify_proxy_load_role_ex(
        self_hmod,
        dxgi_hmod,
        basename,
        parent_dir,
        primary_is_other_karma || version_is_other_karma,
    );
    let role = {
        #[cfg(not(any(feature = "proxy-dxgi", feature = "proxy-version")))]
        {
            // Dedicated `proxy-asi` (`mods\KARMADX12.dll`) build: zero Windows system DLL
            // exports, always attaches via non-primary late-attach bootstrap unless a sibling
            // KARMA proxy is already active in the process.
            if raw_role == ProxyLoadRole::DuplicateProxy {
                ProxyLoadRole::DuplicateProxy
            } else {
                ProxyLoadRole::NonPrimaryDxgi
            }
        }
        #[cfg(all(feature = "proxy-version", not(feature = "proxy-dxgi")))]
        {
            match raw_role {
                ProxyLoadRole::PrimaryDxgi | ProxyLoadRole::ChainedDownstreamDxgi => {
                    ProxyLoadRole::VersionProxy
                }
                other => other,
            }
        }
        #[cfg(feature = "proxy-dxgi")]
        {
            raw_role
        }
    };
    VERSION_PROXY_MODE.store(role == ProxyLoadRole::VersionProxy, Ordering::Release);
    NON_PRIMARY_DXGI_MODE.store(
        matches!(role, ProxyLoadRole::NonPrimaryDxgi | ProxyLoadRole::VersionProxy),
        Ordering::Release,
    );
    CHAINED_DOWNSTREAM_DXGI_MODE.store(
        role == ProxyLoadRole::ChainedDownstreamDxgi,
        Ordering::Release,
    );
    role
}

#[inline]
fn is_non_primary_dxgi_mode() -> bool {
    NON_PRIMARY_DXGI_MODE.load(Ordering::Acquire)
}

#[inline]
fn is_version_proxy_mode() -> bool {
    VERSION_PROXY_MODE.load(Ordering::Acquire)
}

#[inline]
fn is_chained_downstream_dxgi_mode() -> bool {
    CHAINED_DOWNSTREAM_DXGI_MODE.load(Ordering::Acquire)
}

/// Set during `DllMain(DLL_PROCESS_ATTACH)` when the host process is a non-game installer,
/// setup, uninstaller, or updater utility that happens to run inside a directory containing
/// `dxgi.dll` or `version.dll`. In pass-through mode all exports forward cleanly to `System32`
/// without installing hooks, spawning background threads, or initializing KARMA.
static HOST_PASSTHROUGH_MODE: AtomicBool = AtomicBool::new(false);
static HOST_PASSTHROUGH_CHECKED: AtomicBool = AtomicBool::new(false);

#[inline]
fn eq_ascii_icase(a: &[u8], b_lower: &[u8]) -> bool {
    a.len() == b_lower.len()
        && a.iter()
            .zip(b_lower.iter())
            .all(|(&x, &y)| x.to_ascii_lowercase() == y)
}

#[inline]
fn starts_with_ascii_icase(haystack: &[u8], prefix_lower: &[u8]) -> bool {
    if haystack.len() < prefix_lower.len() {
        return false;
    }
    haystack[..prefix_lower.len()]
        .iter()
        .zip(prefix_lower.iter())
        .all(|(&h, &p)| h.to_ascii_lowercase() == p)
}

#[inline]
fn ends_with_ascii_icase(haystack: &[u8], suffix_lower: &[u8]) -> bool {
    if haystack.len() < suffix_lower.len() {
        return false;
    }
    haystack[haystack.len() - suffix_lower.len()..]
        .iter()
        .zip(suffix_lower.iter())
        .all(|(&h, &s)| h.to_ascii_lowercase() == s)
}

#[inline]
fn contains_ascii_icase(haystack: &[u8], needle_lower: &[u8]) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    haystack.windows(needle_lower.len()).any(|w| {
        w.iter()
            .zip(needle_lower.iter())
            .all(|(&h, &n)| h.to_ascii_lowercase() == n)
    })
}

#[inline]
fn exe_stem_ascii(exe_path_or_name: &str) -> Option<&[u8]> {
    let base = exe_path_or_name
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("");
    let bytes = base.as_bytes();
    if !ends_with_ascii_icase(bytes, b".exe") {
        return None;
    }
    Some(&bytes[..bytes.len() - 4])
}

#[inline]
fn is_python_runtime_stem(stem: &[u8]) -> bool {
    if !starts_with_ascii_icase(stem, b"python") {
        return false;
    }
    let mut rest = &stem[6..];
    if let Some(&b'w' | &b'W') = rest.first() {
        rest = &rest[1..];
    }
    rest.is_empty() || rest.iter().all(|b| b.is_ascii_digit() || *b == b'.')
}

/// Identifies host executable stems that explicitly denote a game/engine binary so directory-level
/// launcher heuristics never false-positive on a real game that happens to bundle `WebView2Loader.dll`.
#[inline]
fn is_explicit_game_binary_name(exe_path_or_name: &str) -> bool {
    let Some(stem) = exe_stem_ascii(exe_path_or_name) else {
        return false;
    };
    starts_with_ascii_icase(stem, b"game_")
        || ends_with_ascii_icase(stem, b"-win64-shipping")
        || ends_with_ascii_icase(stem, b"_win64_shipping")
        || ends_with_ascii_icase(stem, b"_dx12")
        || ends_with_ascii_icase(stem, b"-dx12")
}

/// Pure host-process pass-through filter: matches installers/setups/uninstallers/updaters,
/// desktop launchers (`*launcher*.exe`), WebView2/CEF/Crashpad helper processes, and scripting /
/// Electron hosts (`python*.exe`, `node.exe`, `electron.exe`) so non-game utilities pass straight
/// through to genuine `System32\dxgi.dll` / `System32\version.dll`.
fn should_passthrough_host_exe_name(exe_path_or_name: &str) -> bool {
    let Some(stem) = exe_stem_ascii(exe_path_or_name) else {
        return false;
    };
    contains_ascii_icase(stem, b"installer")
        || contains_ascii_icase(stem, b"setup")
        || contains_ascii_icase(stem, b"unins")
        || contains_ascii_icase(stem, b"updater")
        || contains_ascii_icase(stem, b"launcher")
        || contains_ascii_icase(stem, b"webview2")
        || starts_with_ascii_icase(stem, b"crashpad_handler")
        || eq_ascii_icase(stem, b"crashpad")
        || starts_with_ascii_icase(stem, b"cef")
        || is_python_runtime_stem(stem)
        || eq_ascii_icase(stem, b"node")
        || eq_ascii_icase(stem, b"electron")
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct HostDirLayoutMarkers {
    has_webview2_loader: bool,
    has_pyinstaller_internal: bool,
    has_engines_dir: bool,
    has_electron_asar: bool,
    has_game_root_marker: bool,
}

/// Pure combined host pass-through policy: returns `true` when the host executable name itself
/// is a non-game utility/launcher/browser helper OR when its directory contains desktop-launcher
/// markers (`WebView2Loader.dll`, `_internal\`, `engines\`, or `resources\app.asar`) without
/// direct game-root markers or an explicit game binary name.
fn should_passthrough_host_exe_with_markers(
    exe_path_or_name: &str,
    markers: HostDirLayoutMarkers,
) -> bool {
    if should_passthrough_host_exe_name(exe_path_or_name) {
        return true;
    }
    let has_launcher_marker = markers.has_webview2_loader
        || markers.has_pyinstaller_internal
        || markers.has_engines_dir
        || markers.has_electron_asar;
    if !has_launcher_marker {
        return false;
    }
    if markers.has_game_root_marker || is_explicit_game_binary_name(exe_path_or_name) {
        return false;
    }
    true
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFileAttributesW(lp_file_name: *const u16) -> u32;
}

const WIN32_INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
const WIN32_FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// Zero-heap, loader-lock-safe attribute check for `<dir_utf16><suffix_ascii>` on the stack.
fn stack_path_attr(dir_utf16: &[u16], suffix_ascii: &[u8]) -> Option<u32> {
    let total = dir_utf16.len() + suffix_ascii.len() + 1;
    if dir_utf16.is_empty() || total > 560 {
        return None;
    }
    let mut buf = [0u16; 560];
    buf[..dir_utf16.len()].copy_from_slice(dir_utf16);
    for (dst, &b) in buf[dir_utf16.len()..dir_utf16.len() + suffix_ascii.len()]
        .iter_mut()
        .zip(suffix_ascii.iter())
    {
        *dst = u16::from(b);
    }
    buf[dir_utf16.len() + suffix_ascii.len()] = 0;
    let attrs = unsafe { GetFileAttributesW(buf.as_ptr()) };
    (attrs != WIN32_INVALID_FILE_ATTRIBUTES).then_some(attrs)
}

#[inline]
fn stack_file_exists(dir_utf16: &[u16], suffix_ascii: &[u8]) -> bool {
    stack_path_attr(dir_utf16, suffix_ascii)
        .is_some_and(|a| (a & WIN32_FILE_ATTRIBUTE_DIRECTORY) == 0)
}

#[inline]
fn stack_dir_exists(dir_utf16: &[u16], suffix_ascii: &[u8]) -> bool {
    stack_path_attr(dir_utf16, suffix_ascii)
        .is_some_and(|a| (a & WIN32_FILE_ATTRIBUTE_DIRECTORY) != 0)
}

/// Zero-heap, loader-lock-safe directory layout probe for `dir_utf16` (must include trailing `\` or `/`).
fn detect_host_dir_markers_from_utf16(dir_utf16: &[u16]) -> HostDirLayoutMarkers {
    let has_webview2_loader = stack_file_exists(dir_utf16, b"WebView2Loader.dll");
    let has_pyinstaller_internal = stack_dir_exists(dir_utf16, b"_internal");
    let has_engines_dir = stack_dir_exists(dir_utf16, b"engines");
    let has_electron_asar = stack_file_exists(dir_utf16, b"resources\\app.asar");
    let has_game_root_marker = if has_webview2_loader
        || has_pyinstaller_internal
        || has_engines_dir
        || has_electron_asar
    {
        stack_file_exists(dir_utf16, b"MicrosoftGame.Config")
            || stack_file_exists(dir_utf16, b"appxmanifest.xml")
            || stack_file_exists(dir_utf16, b"steam_api64.dll")
            || stack_file_exists(dir_utf16, b"EOSSDK-Win64-Shipping.dll")
    } else {
        false
    };
    HostDirLayoutMarkers {
        has_webview2_loader,
        has_pyinstaller_internal,
        has_engines_dir,
        has_electron_asar,
        has_game_root_marker,
    }
}

#[cfg(test)]
fn should_passthrough_host_exe_path(exe_path: &Path) -> bool {
    let name_str = exe_path.to_string_lossy();
    let markers = if let Some(dir) = exe_path.parent() {
        HostDirLayoutMarkers {
            has_webview2_loader: dir.join("WebView2Loader.dll").is_file(),
            has_pyinstaller_internal: dir.join("_internal").is_dir(),
            has_engines_dir: dir.join("engines").is_dir(),
            has_electron_asar: dir.join("resources").join("app.asar").is_file(),
            has_game_root_marker: dir.join("MicrosoftGame.Config").is_file()
                || dir.join("appxmanifest.xml").is_file()
                || dir.join("steam_api64.dll").is_file()
                || dir.join("EOSSDK-Win64-Shipping.dll").is_file(),
        }
    } else {
        HostDirLayoutMarkers::default()
    };
    should_passthrough_host_exe_with_markers(&name_str, markers)
}

/// Zero-heap, loader-lock-safe host executable & launcher-root check executed in `DllMain(DLL_PROCESS_ATTACH)`.
fn detect_host_passthrough_early() -> bool {
    let mut wpath = [0u16; 512];
    let n = unsafe {
        GetModuleFileNameW(std::ptr::null_mut(), wpath.as_mut_ptr(), wpath.len() as u32) as usize
    };
    let passthrough = if n > 0 && n < wpath.len() {
        let mut start = 0usize;
        for (i, &cu) in wpath[..n].iter().enumerate() {
            if cu == b'\\' as u16 || cu == b'/' as u16 {
                start = i + 1;
            }
        }
        let slice = &wpath[start..n];
        let mut buf = [0u8; 256];
        let take = slice.len().min(buf.len());
        for (dst, &cu) in buf[..take].iter_mut().zip(slice[..take].iter()) {
            *dst = if (0x20..=0x7E).contains(&cu) {
                cu as u8
            } else {
                b'_'
            };
        }
        if let Ok(exe_name) = std::str::from_utf8(&buf[..take]) {
            if should_passthrough_host_exe_name(exe_name) {
                true
            } else if start > 0 {
                let markers = detect_host_dir_markers_from_utf16(&wpath[..start]);
                should_passthrough_host_exe_with_markers(exe_name, markers)
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    };
    HOST_PASSTHROUGH_MODE.store(passthrough, Ordering::Release);
    HOST_PASSTHROUGH_CHECKED.store(true, Ordering::Release);
    passthrough
}

#[inline]
fn is_host_passthrough_mode() -> bool {
    HOST_PASSTHROUGH_MODE.load(Ordering::Acquire)
}

/// Pure policy (`GH #98`): decide whether to patch the host `.exe`'s `dxgi.dll!CreateDXGIFactory*`
/// IAT entries. In `version.dll` coexistence mode alongside a third-party `dxgi.dll` (e.g.
/// OptiScaler / XeFG / ReShade), patching `CreateDXGIFactory*` steps ahead of the external proxy's
/// swapchain creation and breaks XeFG native buffer allocation (`result=-17`); leave DXGI factory
/// creation untouched and rely on late-attach DX12 vtable hooks (`ExecuteCommandLists + Present`).
#[inline]
const fn should_hook_dxgi_iat(
    non_primary_dxgi: bool,
    version_proxy: bool,
    external_dxgi_or_optiscaler: bool,
) -> bool {
    non_primary_dxgi && !(version_proxy && external_dxgi_or_optiscaler)
}

/// Case-insensitive check whether a filename contains `"optiscaler"` (zero heap allocs).
#[inline]
fn filename_contains_optiscaler(name: &str) -> bool {
    name.as_bytes()
        .windows(10)
        .any(|w| w.eq_ignore_ascii_case(b"optiscaler"))
}

/// Checks whether a directory contains `OptiScaler.ini`.
#[inline]
fn dir_has_optiscaler_ini(dir: &Path) -> bool {
    dir.join("OptiScaler.ini").is_file()
}

/// Filename-based on-disk check identifying files explicitly named after OptiScaler
/// (e.g. `OptiScaler.dll`, `OptiScaler.asi`, `dxgi_optiscaler.dll`) without reading or parsing
/// binary executable headers.
#[cfg(any(feature = "proxy-dxgi", test))]
fn file_looks_like_optiscaler(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(filename_contains_optiscaler)
}

fn has_external_dxgi_or_optiscaler() -> bool {
    if let Some(dir) = ensure_dll_dir() {
        let sibling_dxgi = dir.join("dxgi.dll");
        if sibling_dxgi.is_file() && (is_version_proxy_mode() || dir_has_optiscaler_ini(dir)) {
            return true;
        }
        if dir.join("OptiScaler.dll").is_file()
            || dir.join("OptiScaler.asi").is_file()
            || dir_has_optiscaler_ini(dir)
            || dir.parent().is_some_and(dir_has_optiscaler_ini)
        {
            return true;
        }
    }
    find_loaded_optiscaler_module().is_some()
}

/// Checks whether a loaded `HMODULE` belongs to OptiScaler using module filename and sibling
/// `OptiScaler.ini` presence (zero binary PE header or export directory parsing):
/// 1. Any non-KARMA module whose filename contains `"optiscaler"` (case-insensitive), e.g.
///    `OptiScaler.dll` or `OptiScaler.asi`.
/// 2. Any local proxy module (`dxgi.dll`, `version.dll`, `winmm.dll`, `d3d12.dll`) located in a
///    folder containing `OptiScaler.ini` (and NOT exporting `KARMADX12ProxyMarker`).
fn is_optiscaler_module(hmod: *mut c_void) -> bool {
    if hmod.is_null() {
        return false;
    }
    if unsafe { GetProcAddress(hmod, b"KARMADX12ProxyMarker\0".as_ptr()).is_some() } {
        return false;
    }
    let mut wpath = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(hmod, wpath.as_mut_ptr(), wpath.len() as u32) as usize };
    if len == 0 || len >= wpath.len() {
        return false;
    }
    let path = PathBuf::from(String::from_utf16_lossy(&wpath[..len]));
    let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    if filename_contains_optiscaler(file_name) {
        return true;
    }
    let is_proxy_slot = file_name.eq_ignore_ascii_case("dxgi.dll")
        || file_name.eq_ignore_ascii_case("version.dll")
        || file_name.eq_ignore_ascii_case("winmm.dll")
        || file_name.eq_ignore_ascii_case("d3d12.dll");
    is_proxy_slot && path.parent().is_some_and(dir_has_optiscaler_ini)
}

/// Scans standard OptiScaler runtime filenames (`OptiScaler.dll`, `OptiScaler.asi`, and local
/// proxy slots paired with `OptiScaler.ini`) to see whether OptiScaler is ALREADY loaded in the
/// host process, preventing duplicate side-by-side loads.
fn find_loaded_optiscaler_module() -> Option<&'static str> {
    let self_hmod = DLL_HMODULE.load(Ordering::Relaxed);
    let mut name_nul = [0u8; 32];
    for &name in &OPTISCALER_RUNTIME_MODULE_NAMES {
        let bytes = name.as_bytes();
        if bytes.len() + 1 > name_nul.len() {
            continue;
        }
        name_nul[..bytes.len()].copy_from_slice(bytes);
        name_nul[bytes.len()] = 0;
        let h = unsafe { GetModuleHandleA(name_nul.as_ptr()) };
        if !h.is_null() && (h as usize) != self_hmod && is_optiscaler_module(h) {
            return Some(name);
        }
    }
    None
}

fn ensure_dll_dir() -> Option<&'static PathBuf> {
    if let Some(dir) = DLL_DIR.get() {
        return Some(dir);
    }
    let hmod = DLL_HMODULE.load(Ordering::Relaxed);
    if hmod < 0x10000 {
        return None;
    }
    let mut buf = [0u16; 1024];
    let len = unsafe {
        GetModuleFileNameW(hmod as *mut c_void, buf.as_mut_ptr(), buf.len() as u32) as usize
    };
    if len > 0 && len < buf.len() {
        let path = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
        if let Some(parent) = path.parent() {
            let _ = DLL_DIR.set(parent.to_path_buf());
        }
    }
    DLL_DIR.get()
}

/// Exported sentinel so newer versions never accidentally chain-load an older backup copy
/// of KARMA's own `dxgi.dll` (`dxgi.dll.bak`).
#[unsafe(no_mangle)]
pub extern "system" fn KARMADX12ProxyMarker() -> u32 {
    0x4D4E_5930
}

/// Lock-free flag (`GH #77`) set by `karma-dx12` when a closed-menu vehicle shift mode owns
/// `LB` / `L1` and must suppress ONLY `LB` / `L1` from reaching the host game while keeping
/// KARMA's own snooped controller state (`note_host_*` / `note_raw_hid_gamepad_axes`) 100% live.
static SUPPRESS_LB_CLOSED: AtomicBool = AtomicBool::new(false);

/// Exported lock-free setter (`GH #77`) enabling or disabling closed-menu host `LB` / `L1`
/// suppression across XInput, SDL3/SDL2 (polling & events), and DualSense/DualShock 4 HID.
#[unsafe(no_mangle)]
pub extern "system" fn karma_proxy_set_suppress_lb(active: bool) {
    SUPPRESS_LB_CLOSED.store(active, Ordering::Release);
}

/// Exported lock-free getter (`GH #77`) returning whether closed-menu host `LB` / `L1`
/// suppression is currently requested.
#[unsafe(no_mangle)]
pub extern "system" fn karma_proxy_get_suppress_lb() -> bool {
    SUPPRESS_LB_CLOSED.load(Ordering::Acquire)
}

#[inline]
fn should_suppress_lb_for_game() -> bool {
    SUPPRESS_LB_CLOSED.load(Ordering::Acquire)
        && karma_dx12::enabled()
        && !karma_dx12::is_open()
}

extern "system" fn init_real_dxgi_exports() {
    INIT_EXPORTS_ONCE.call_once(|| {
        if !HOST_PASSTHROUGH_CHECKED.load(Ordering::Acquire) {
            let _ = detect_host_passthrough_early();
        }
        let host_passthrough = is_host_passthrough_mode();
        // Resolve the folder containing this proxy DLL strictly from our own HMODULE
        // (100% CWD-independent even if a launcher runs `Set-Location` to a parent folder!).
        let mut hmod = DLL_HMODULE.load(Ordering::Relaxed);
        if hmod == 0 {
            // Fallback in case a pass-through export was reached before `DllMain` stored HMODULE.
            let mut mbi = windows_sys::Win32::System::Memory::MEMORY_BASIC_INFORMATION::default();
            let got = unsafe {
                windows_sys::Win32::System::Memory::VirtualQuery(
                    init_real_dxgi_exports as *const () as *const c_void,
                    &mut mbi,
                    std::mem::size_of::<windows_sys::Win32::System::Memory::MEMORY_BASIC_INFORMATION>(),
                )
            };
            if got != 0 && !mbi.AllocationBase.is_null() {
                hmod = mbi.AllocationBase as usize;
                DLL_HMODULE.store(hmod, Ordering::Relaxed);
            }
        }
        let self_size = module_image_size(hmod);
        if self_size != 0 {
            DLL_IMAGE_SIZE.store(self_size, Ordering::Release);
        }
        let _ = ensure_dll_dir();

        // Load genuine `%SystemRoot%\System32\dxgi.dll` as our guaranteed fallback for all 19 exports.
        let mut sys = [0u16; 512];
        let n = unsafe { GetSystemDirectoryW(sys.as_mut_ptr(), sys.len() as u32) as usize };
        if n == 0 || n >= sys.len() - 12 {
            return;
        }
        let mut sys_wide: Vec<u16> = sys[..n].to_vec();
        for ch in "\\dxgi.dll\0".encode_utf16() {
            sys_wide.push(ch);
        }
        let mut sys_h = unsafe { LoadLibraryW(sys_wide.as_ptr()) };
        if !sys_h.is_null() && (sys_h as usize) == hmod {
            // Under Wine/Proton/CrossOver (`WINEDLLOVERRIDES="dxgi=n,b"`), plain `LoadLibraryW`
            // can occasionally return our own loaded basename handle: retry with altered search path!
            let alt = unsafe {
                LoadLibraryExW(
                    sys_wide.as_ptr(),
                    std::ptr::null_mut(),
                    LOAD_WITH_ALTERED_SEARCH_PATH,
                )
            };
            if !alt.is_null() && (alt as usize) != hmod {
                sys_h = alt;
            }
        }
        if sys_h.is_null() {
            return;
        }
        let sys_h_is_self = (sys_h as usize) == hmod;

        // Optional ReShade / Ultrawide / Special K / DLSS chain-loading:
        // when acting as the primary `dxgi.dll`, if `dxgi_chain.dll`, `dxgi_orig.dll`, or
        // `dxgi.dll.bak` exists next to our proxy DLL, chain into it first while falling back
        // to `System32\dxgi.dll` for any unexported or self-forwarding exports!
        // IMPORTANT (OptiScaler): OptiScaler rejects custom filenames (`dxgi_chain.dll` /
        // `dxgi_orig.dll` / `dxgi_optiscaler.dll`) inside `CheckWorkingMode`, leaving its
        // `DxgiProxy::_CreateDxgiFactory*` pointers NULL (`0xC0000005` crash on call!). We
        // detect OptiScaler on disk BEFORE `LoadLibraryW`, skip DXGI-export chaining it, and
        // load OptiScaler cleanly via `load_companion_modules_once()` as `OptiScaler.dll`!
        #[cfg(feature = "proxy-dxgi")]
        let mut primary_h = sys_h;
        #[cfg(not(feature = "proxy-dxgi"))]
        let primary_h = sys_h;
        #[cfg(feature = "proxy-dxgi")]
        if !host_passthrough
            && !is_non_primary_dxgi_mode()
            && !is_chained_downstream_dxgi_mode()
            && let Some(dir) = DLL_DIR.get()
        {
            for cand_name in CHAIN_DXGI_CANDIDATES {
                let cand = dir.join(cand_name);
                if cand.is_file() {
                    if file_looks_like_optiscaler(&cand) {
                        let _ = SKIPPED_OPTISCALER_CHAIN.set(cand_name.to_owned());
                        continue;
                    }
                    let wide: Vec<u16> = cand
                        .as_os_str()
                        .to_string_lossy()
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let ch = unsafe { LoadLibraryW(wide.as_ptr()) };
                    if !ch.is_null() && (ch as usize) != hmod {
                        // Never chain-load another copy of KARMA's own proxy DLL or an OptiScaler
                        // binary under an unsupported filename!
                        if unsafe { GetProcAddress(ch, b"KARMADX12ProxyMarker\0".as_ptr()).is_some() }
                            || is_optiscaler_module(ch)
                        {
                            if is_optiscaler_module(ch) {
                                let _ = SKIPPED_OPTISCALER_CHAIN.set(cand_name.to_owned());
                            }
                            unsafe {
                                let _ = FreeLibrary(ch);
                            }
                            continue;
                        }
                        let has_factory = unsafe {
                            GetProcAddress(ch, b"CreateDXGIFactory1\0".as_ptr()).is_some()
                                || GetProcAddress(ch, b"CreateDXGIFactory2\0".as_ptr()).is_some()
                                || GetProcAddress(ch, b"CreateDXGIFactory\0".as_ptr()).is_some()
                        };
                        // Explicit `dxgi_chain.dll` / `dxgi_orig.dll` stays loaded even for pure
                        // `DllMain` patchers (e.g. ultrawide / upscaler hooks) whose DXGI exports
                        // forward straight to System32!
                        if has_factory || cand_name == "dxgi_chain.dll" || cand_name == "dxgi_orig.dll" {
                            primary_h = ch;
                            let _ = CHAINED_BACKEND.set(cand_name.to_owned());
                            break;
                        }
                        unsafe {
                            let _ = FreeLibrary(ch);
                        }
                    }
                }
            }
        }
        REAL_DXGI.store(primary_h as usize, Ordering::Release);

        let resolve_sys = |name: &[u8]| -> usize {
            if sys_h_is_self {
                return 0;
            }
            let raw = unsafe { GetProcAddress(sys_h, name.as_ptr()).map_or(0, |f| f as usize) };
            sanitize_sys_dxgi_export_addr(raw, hmod, self_size)
        };
        let sys_create_factory = resolve_sys(b"CreateDXGIFactory\0");
        let sys_create_factory1 = resolve_sys(b"CreateDXGIFactory1\0");
        let sys_create_factory2 = resolve_sys(b"CreateDXGIFactory2\0");
        SYS_CREATE_FACTORY.store(sys_create_factory, Ordering::Release);
        SYS_CREATE_FACTORY1.store(sys_create_factory1, Ordering::Release);
        SYS_CREATE_FACTORY2.store(sys_create_factory2, Ordering::Release);

        let resolve = |name: &[u8]| -> usize {
            let sys_addr = resolve_sys(name);
            let cand_addr = if primary_h == sys_h || (primary_h as usize) == hmod {
                0
            } else {
                unsafe { GetProcAddress(primary_h, name.as_ptr()).map_or(0, |f| f as usize) }
            };
            resolve_chained_export_addr(cand_addr, sys_addr, hmod, self_size)
        };
        FN_CREATE_FACTORY.store(resolve(b"CreateDXGIFactory\0"), Ordering::Release);
        FN_CREATE_FACTORY1.store(resolve(b"CreateDXGIFactory1\0"), Ordering::Release);
        FN_CREATE_FACTORY2.store(resolve(b"CreateDXGIFactory2\0"), Ordering::Release);

        #[cfg(feature = "proxy-dxgi")]
        {
            PASSTHRU_APPLY_COMPAT.store(resolve(b"ApplyCompatResolutionQuirking\0"), Ordering::Release);
            PASSTHRU_COMPAT_STRING.store(resolve(b"CompatString\0"), Ordering::Release);
            PASSTHRU_COMPAT_VALUE.store(resolve(b"CompatValue\0"), Ordering::Release);
            PASSTHRU_D3D10_CREATE_DEV.store(resolve(b"DXGID3D10CreateDevice\0"), Ordering::Release);
            PASSTHRU_D3D10_CREATE_LAYERED.store(resolve(b"DXGID3D10CreateLayeredDevice\0"), Ordering::Release);
            PASSTHRU_D3D10_GET_LAYERED_SZ.store(resolve(b"DXGID3D10GetLayeredDeviceSize\0"), Ordering::Release);
            PASSTHRU_D3D10_REG_LAYERS.store(resolve(b"DXGID3D10RegisterLayers\0"), Ordering::Release);
            PASSTHRU_DECLARE_REMOVAL.store(resolve(b"DXGIDeclareAdapterRemovalSupport\0"), Ordering::Release);
            PASSTHRU_DUMP_JOURNAL.store(resolve(b"DXGIDumpJournal\0"), Ordering::Release);
            PASSTHRU_GET_DEBUG_IF1.store(resolve(b"DXGIGetDebugInterface1\0"), Ordering::Release);
            PASSTHRU_REPORT_ADAPTER.store(resolve(b"DXGIReportAdapterConfiguration\0"), Ordering::Release);
            PASSTHRU_PIX_BEGIN.store(resolve(b"PIXBeginCapture\0"), Ordering::Release);
            PASSTHRU_PIX_END.store(resolve(b"PIXEndCapture\0"), Ordering::Release);
            PASSTHRU_PIX_STATE.store(resolve(b"PIXGetCaptureState\0"), Ordering::Release);
            PASSTHRU_SET_APPCOMPAT.store(resolve(b"SetAppCompatStringPointer\0"), Ordering::Release);
            PASSTHRU_UPDATE_HMD.store(resolve(b"UpdateHMDEmulationStatus\0"), Ordering::Release);
        }

        // Non-game installer/setup/uninstaller/updater host: stop here with pure `System32\dxgi.dll`
        // dispatch pointers populated — ZERO input hooks, ZERO config reads, ZERO log writes.
        if host_passthrough {
            return;
        }

        // Parse `[controls] controller_support` cleanly outside DllMain BEFORE installing Phase 2
        // controller/HID IAT hooks (`#60`). In Keyboard-Only Mode (`false`), ZERO XInput/HID/file
        // hooks are ever installed!
        EARLY_CTRL_SCAN_STARTED.store(true, Ordering::Release);
        let ctrl_on = early_init_controller_support_config_once();
        scan_known_input_modules_silent(ctrl_on, true);

        // Write an early diagnostic line immediately on first DXGI call (safe outside DllMain)
        // so users can verify in 1 second whether the proxy was loaded by the right `.exe`.
        let wine_suffix = format_wine_log_suffix(detect_wine_version());
        let version_mode = is_version_proxy_mode();
        let dll_label = if version_mode {
            "version.dll"
        } else if is_non_primary_dxgi_mode() {
            "KARMADX12.dll"
        } else {
            "dxgi.dll"
        };
        let mode_label = proxy_load_mode_label(
            version_mode,
            is_non_primary_dxgi_mode(),
            is_chained_downstream_dxgi_mode(),
        );
        let chain_label = if version_mode {
            "System32\\version.dll"
        } else {
            chained_backend_label().unwrap_or("System32\\dxgi.dll")
        };
        proxy_log(&format!(
            "[KARMA DX12] Loaded {dll_label} proxy v{} pid={} mode={mode_label} exe={} dll_dir={} chain={} controller_support={}{}",
            env!("CARGO_PKG_VERSION"),
            std::process::id(),
            redact_user_path_for_log(&current_exe_name()),
            DLL_DIR.get().map_or_else(
                || "<unknown>".into(),
                |d| redact_user_path_for_log(&d.display().to_string()),
            ),
            redact_user_path_for_log(chain_label),
            if ctrl_on { "true" } else { "false (keyboard-only)" },
            wine_suffix,
        ));
        if sys_h_is_self {
            proxy_log(
                "[KARMA DX12] WARNING: LoadLibraryW(System32\\dxgi.dll) returned self HMODULE (Wine/CrossOver loader override conflict). Ensure WINEDLLOVERRIDES=\"dxgi=n,b\" points to a distinct system dxgi.dll or chain the translation layer's dxgi.dll as dxgi_chain.dll.",
            );
        }
        #[cfg(feature = "proxy-dxgi")]
        if let Some(skipped) = SKIPPED_OPTISCALER_CHAIN.get() {
            proxy_log(&format!(
                "[KARMA DX12] WARNING: Skipped '{skipped}' — OptiScaler refuses custom filenames and crashes if DXGI-chained directly. Either rename OptiScaler to 'OptiScaler.dll' beside KARMA 'dxgi.dll', or keep OptiScaler as 'dxgi.dll' and use KARMA 'version.dll'!"
            ));
        }
    });
}

#[cfg(feature = "proxy-dxgi")]
thread_local! {
    /// Re-entrancy guard for `load_companion_modules_once()` so a companion DLL (e.g. `OptiScaler.dll`)
    /// calling `CreateDXGIFactory*` from inside its own `DllMain` NEVER deadlocks on `COMPANION_LOAD_ONCE`!
    static IN_COMPANION_LOAD: Cell<bool> = const { Cell::new(false) };
}

#[cfg(feature = "proxy-dxgi")]
struct CompanionLoadGuard;
#[cfg(feature = "proxy-dxgi")]
impl Drop for CompanionLoadGuard {
    #[inline]
    fn drop(&mut self) {
        IN_COMPANION_LOAD.with(|c| c.set(false));
    }
}

/// Pure helper selecting which side-by-side companion file (if any) should be auto-loaded from
/// `dll_dir` when KARMA is acting as the primary `dxgi.dll`:
/// - Prefers `OptiScaler.dll`, then `OptiScaler.asi`.
/// - Returns `None` in non-primary (`mods\`), downstream-chained (`dxgi-original.dll` / `plugins\dxgi.dll`),
///   or when OptiScaler is already loaded under another proxy name (e.g. `version.dll` / `d3d12.dll` / `winmm.dll`).
#[cfg(any(feature = "proxy-dxgi", test))]
fn select_companion_mod_candidate(
    dir: &Path,
    primary_mode: bool,
    optiscaler_already_loaded: bool,
) -> Option<&'static str> {
    if !primary_mode || optiscaler_already_loaded {
        return None;
    }
    COMPANION_MOD_CANDIDATES
        .into_iter()
        .find(|&cand| dir.join(cand).is_file())
}

/// Auto-loads a side-by-side companion upscaler/overlay (`OptiScaler.dll` or `OptiScaler.asi`)
/// strictly AFTER `INIT_EXPORTS_ONCE` has populated all `System32\dxgi.dll` dispatch pointers.
/// Returns `true` strictly ONCE per process if a companion was freshly loaded on this call so the
/// caller can re-enter its own (now Detour-hooked) `CreateDXGIFactory*` export for factory #1.
#[cfg(feature = "proxy-dxgi")]
fn load_companion_modules_once() -> bool {
    if is_host_passthrough_mode() || IN_COMPANION_LOAD.with(|c| c.get()) {
        return false;
    }
    let pre_completed = COMPANION_LOAD_ONCE.is_completed();
    if pre_completed {
        return false;
    }
    COMPANION_LOAD_ONCE.call_once(|| {
        IN_COMPANION_LOAD.with(|c| c.set(true));
        let _guard = CompanionLoadGuard;
        let primary_mode = !is_non_primary_dxgi_mode() && !is_chained_downstream_dxgi_mode();
        if !primary_mode {
            return;
        }
        let Some(dir) = DLL_DIR.get() else {
            return;
        };
        if let Some(loaded_name) = find_loaded_optiscaler_module() {
            proxy_log(&format!(
                "[KARMA DX12] Detected active OptiScaler module ('{loaded_name}'); skipping companion load."
            ));
            return;
        }
        if let Some(cand_name) = select_companion_mod_candidate(dir, true, false) {
            let cand_path = dir.join(cand_name);
            let wide: Vec<u16> = cand_path
                .as_os_str()
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let self_hmod = DLL_HMODULE.load(Ordering::Relaxed);
            let ch = unsafe { LoadLibraryW(wide.as_ptr()) };
            if !ch.is_null() && (ch as usize) != self_hmod {
                if unsafe { GetProcAddress(ch, b"KARMADX12ProxyMarker\0".as_ptr()).is_some() } {
                    unsafe {
                        let _ = FreeLibrary(ch);
                    }
                    return;
                }
                let _ = COMPANION_BACKEND.set(cand_name.to_owned());
                proxy_log(&format!(
                    "[KARMA DX12] Auto-loaded companion module '{cand_name}' for side-by-side DXGI coexistence."
                ));
            } else {
                proxy_log(&format!(
                    "[KARMA DX12] WARNING: Found companion '{cand_name}' but LoadLibraryW failed (err={}).",
                    unsafe { GetLastError() }
                ));
            }
        } else {
            // Friendly diagnostic if user manually renamed OptiScaler to `dxgi_optiscaler.dll`.
            let wrong_opti = dir.join("dxgi_optiscaler.dll");
            if wrong_opti.is_file() && file_looks_like_optiscaler(&wrong_opti) {
                proxy_log(
                    "[KARMA DX12] WARNING: Found 'dxgi_optiscaler.dll' (OptiScaler), which OptiScaler refuses to initialize under custom names. Rename it to 'OptiScaler.dll' beside KARMA 'dxgi.dll', or keep OptiScaler as 'dxgi.dll' and use KARMA 'version.dll'!",
                );
            }
        }
    });
    COMPANION_BACKEND.get().is_some()
}

/// Resolves our own exported `CreateDXGIFactory*` entrypoint address so a freshly loaded companion
/// (e.g. `OptiScaler.dll`) that Detour-hooked our prologue during `load_companion_modules_once()`
/// intercepts even the host's very first factory creation cleanly.
#[cfg(feature = "proxy-dxgi")]
#[inline]
fn resolve_self_dxgi_export(name: &[u8]) -> usize {
    let hmod = DLL_HMODULE.load(Ordering::Acquire);
    if hmod < 0x10000 {
        return 0;
    }
    unsafe { GetProcAddress(hmod as *mut c_void, name.as_ptr()).map_or(0, |f| f as usize) }
}

/// Generates a zero-ABI-overhead x64 tail-jump trampoline for pass-through DXGI exports.
/// Preserves all integer & XMM argument registers and stack slots cleanly, even if invoked
/// before `CreateDXGIFactory*` initializes the dispatch table.
#[cfg(feature = "proxy-dxgi")]
macro_rules! dxgi_passthru {
    ($export:ident, $slot:ident) => {
        #[unsafe(no_mangle)]
        #[unsafe(naked)]
        #[unsafe(link_section = ".text$mn")]
        pub unsafe extern "system" fn $export() {
            core::arch::naked_asm!(
                "mov rax, qword ptr [rip + {slot}]",
                "test rax, rax",
                "jnz 2f",
                // Save all Win64 volatile argument registers (`rcx..r9`, `xmm0..xmm3`) & 16-byte
                // align stack (`8 + 0x88 = 0x90`) for lazy init.
                "sub rsp, 0x88",
                "mov qword ptr [rsp + 0x20], rcx",
                "mov qword ptr [rsp + 0x28], rdx",
                "mov qword ptr [rsp + 0x30], r8",
                "mov qword ptr [rsp + 0x38], r9",
                "movdqu xmmword ptr [rsp + 0x40], xmm0",
                "movdqu xmmword ptr [rsp + 0x50], xmm1",
                "movdqu xmmword ptr [rsp + 0x60], xmm2",
                "movdqu xmmword ptr [rsp + 0x70], xmm3",
                "call {init}",
                "mov rcx, qword ptr [rsp + 0x20]",
                "mov rdx, qword ptr [rsp + 0x28]",
                "mov r8,  qword ptr [rsp + 0x30]",
                "mov r9,  qword ptr [rsp + 0x38]",
                "movdqu xmm0, xmmword ptr [rsp + 0x40]",
                "movdqu xmm1, xmmword ptr [rsp + 0x50]",
                "movdqu xmm2, xmmword ptr [rsp + 0x60]",
                "movdqu xmm3, xmmword ptr [rsp + 0x70]",
                "add rsp, 0x88",
                "mov rax, qword ptr [rip + {slot}]",
                "test rax, rax",
                "jz 3f",
                "2:",
                "jmp rax",
                "3:",
                "mov eax, 0x80004001", // E_NOTIMPL fallback
                "ret",
                slot = sym $slot,
                init = sym init_real_dxgi_exports,
            );
        }
    };
}

#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(ApplyCompatResolutionQuirking, PASSTHRU_APPLY_COMPAT);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(CompatString, PASSTHRU_COMPAT_STRING);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(CompatValue, PASSTHRU_COMPAT_VALUE);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(DXGID3D10CreateDevice, PASSTHRU_D3D10_CREATE_DEV);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(DXGID3D10CreateLayeredDevice, PASSTHRU_D3D10_CREATE_LAYERED);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(DXGID3D10GetLayeredDeviceSize, PASSTHRU_D3D10_GET_LAYERED_SZ);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(DXGID3D10RegisterLayers, PASSTHRU_D3D10_REG_LAYERS);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(DXGIDeclareAdapterRemovalSupport, PASSTHRU_DECLARE_REMOVAL);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(DXGIDumpJournal, PASSTHRU_DUMP_JOURNAL);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(DXGIGetDebugInterface1, PASSTHRU_GET_DEBUG_IF1);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(DXGIReportAdapterConfiguration, PASSTHRU_REPORT_ADAPTER);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(PIXBeginCapture, PASSTHRU_PIX_BEGIN);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(PIXEndCapture, PASSTHRU_PIX_END);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(PIXGetCaptureState, PASSTHRU_PIX_STATE);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(SetAppCompatStringPointer, PASSTHRU_SET_APPCOMPAT);
#[cfg(feature = "proxy-dxgi")]
dxgi_passthru!(UpdateHMDEmulationStatus, PASSTHRU_UPDATE_HMD);

// ---------------------------------------------------------------------------
// Transparent `System32\version.dll` Proxy Forwarding (`feature = "proxy-version"`)
// ---------------------------------------------------------------------------

/// Lazily loads genuine `%SystemRoot%\System32\version.dll` and caches all 17 Win32 version API
/// entrypoints strictly outside our own module image (zero self-recursion even under Wine/Proton
/// `WINEDLLOVERRIDES="version=n,b"` and zero DXGI/D3D12 side-effects during early app boot).
#[cfg(feature = "proxy-version")]
extern "system" fn init_real_version_exports() {
    let _err_guard = LastErrorGuard::save();
    INIT_VERSION_EXPORTS_ONCE.call_once(|| {
        let mut hmod = DLL_HMODULE.load(Ordering::Relaxed);
        if hmod == 0 {
            let mut mbi = MEMORY_BASIC_INFORMATION::default();
            let got = unsafe {
                VirtualQuery(
                    init_real_version_exports as *const () as *const c_void,
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if got != 0 && !mbi.AllocationBase.is_null() {
                hmod = mbi.AllocationBase as usize;
            }
        }
        let self_size = module_image_size(hmod);

        let mut sys = [0u16; 512];
        let n = unsafe { GetSystemDirectoryW(sys.as_mut_ptr(), sys.len() as u32) as usize };
        if n == 0 || n >= sys.len() - 16 {
            return;
        }
        let mut sys_wide: Vec<u16> = sys[..n].to_vec();
        for ch in "\\version.dll\0".encode_utf16() {
            sys_wide.push(ch);
        }
        let mut sys_h = unsafe { GetModuleHandleW(sys_wide.as_ptr()) };
        if sys_h.is_null() || (sys_h as usize) == hmod {
            sys_h = unsafe { LoadLibraryW(sys_wide.as_ptr()) };
        }
        if sys_h.is_null() || (sys_h as usize) == hmod {
            let alt = unsafe {
                LoadLibraryExW(
                    sys_wide.as_ptr(),
                    std::ptr::null_mut(),
                    LOAD_WITH_ALTERED_SEARCH_PATH,
                )
            };
            if !alt.is_null() && (alt as usize) != hmod {
                sys_h = alt;
            }
        }
        if sys_h.is_null() || (sys_h as usize) == hmod {
            return;
        }
        REAL_VERSION.store(sys_h as usize, Ordering::Release);

        let resolve_sys_ver = |name: &[u8]| -> usize {
            let raw = unsafe { GetProcAddress(sys_h, name.as_ptr()).map_or(0, |f| f as usize) };
            sanitize_sys_dxgi_export_addr(raw, hmod, self_size)
        };
        VER_GET_FILE_VERSION_INFO_A.store(resolve_sys_ver(b"GetFileVersionInfoA\0"), Ordering::Release);
        VER_GET_FILE_VERSION_INFO_W.store(resolve_sys_ver(b"GetFileVersionInfoW\0"), Ordering::Release);
        VER_GET_FILE_VERSION_INFO_EX_A.store(resolve_sys_ver(b"GetFileVersionInfoExA\0"), Ordering::Release);
        VER_GET_FILE_VERSION_INFO_EX_W.store(resolve_sys_ver(b"GetFileVersionInfoExW\0"), Ordering::Release);
        VER_GET_FILE_VERSION_INFO_SIZE_A.store(resolve_sys_ver(b"GetFileVersionInfoSizeA\0"), Ordering::Release);
        VER_GET_FILE_VERSION_INFO_SIZE_W.store(resolve_sys_ver(b"GetFileVersionInfoSizeW\0"), Ordering::Release);
        VER_GET_FILE_VERSION_INFO_SIZE_EX_A.store(resolve_sys_ver(b"GetFileVersionInfoSizeExA\0"), Ordering::Release);
        VER_GET_FILE_VERSION_INFO_SIZE_EX_W.store(resolve_sys_ver(b"GetFileVersionInfoSizeExW\0"), Ordering::Release);
        VER_GET_FILE_VERSION_INFO_BY_HANDLE.store(resolve_sys_ver(b"GetFileVersionInfoByHandle\0"), Ordering::Release);
        VER_FIND_FILE_A.store(resolve_sys_ver(b"VerFindFileA\0"), Ordering::Release);
        VER_FIND_FILE_W.store(resolve_sys_ver(b"VerFindFileW\0"), Ordering::Release);
        VER_INSTALL_FILE_A.store(resolve_sys_ver(b"VerInstallFileA\0"), Ordering::Release);
        VER_INSTALL_FILE_W.store(resolve_sys_ver(b"VerInstallFileW\0"), Ordering::Release);
        VER_LANGUAGE_NAME_A.store(resolve_sys_ver(b"VerLanguageNameA\0"), Ordering::Release);
        VER_LANGUAGE_NAME_W.store(resolve_sys_ver(b"VerLanguageNameW\0"), Ordering::Release);
        VER_QUERY_VALUE_A.store(resolve_sys_ver(b"VerQueryValueA\0"), Ordering::Release);
        VER_QUERY_VALUE_W.store(resolve_sys_ver(b"VerQueryValueW\0"), Ordering::Release);
    });
}

/// Generates a zero-ABI-overhead x64 tail-jump trampoline for all 17 `System32\version.dll`
/// exports (preserving all register AND stack arguments, including 8-arg `VerFindFile*` /
/// `VerInstallFile*`, returning `0` on unresolvable fallback).
#[cfg(feature = "proxy-version")]
macro_rules! version_passthru {
    ($export:ident, $slot:ident) => {
        #[unsafe(no_mangle)]
        #[unsafe(naked)]
        #[unsafe(link_section = ".text$mn")]
        pub unsafe extern "system" fn $export() {
            core::arch::naked_asm!(
                "mov rax, qword ptr [rip + {slot}]",
                "test rax, rax",
                "jnz 2f",
                "sub rsp, 0x88",
                "mov qword ptr [rsp + 0x20], rcx",
                "mov qword ptr [rsp + 0x28], rdx",
                "mov qword ptr [rsp + 0x30], r8",
                "mov qword ptr [rsp + 0x38], r9",
                "movdqu xmmword ptr [rsp + 0x40], xmm0",
                "movdqu xmmword ptr [rsp + 0x50], xmm1",
                "movdqu xmmword ptr [rsp + 0x60], xmm2",
                "movdqu xmmword ptr [rsp + 0x70], xmm3",
                "call {init}",
                "mov rcx, qword ptr [rsp + 0x20]",
                "mov rdx, qword ptr [rsp + 0x28]",
                "mov r8,  qword ptr [rsp + 0x30]",
                "mov r9,  qword ptr [rsp + 0x38]",
                "movdqu xmm0, xmmword ptr [rsp + 0x40]",
                "movdqu xmm1, xmmword ptr [rsp + 0x50]",
                "movdqu xmm2, xmmword ptr [rsp + 0x60]",
                "movdqu xmm3, xmmword ptr [rsp + 0x70]",
                "add rsp, 0x88",
                "mov rax, qword ptr [rip + {slot}]",
                "test rax, rax",
                "jz 3f",
                "2:",
                "jmp rax",
                "3:",
                "xor eax, eax",
                "ret",
                slot = sym $slot,
                init = sym init_real_version_exports,
            );
        }
    };
}

#[cfg(feature = "proxy-version")]
version_passthru!(GetFileVersionInfoA, VER_GET_FILE_VERSION_INFO_A);
#[cfg(feature = "proxy-version")]
version_passthru!(GetFileVersionInfoW, VER_GET_FILE_VERSION_INFO_W);
#[cfg(feature = "proxy-version")]
version_passthru!(GetFileVersionInfoExA, VER_GET_FILE_VERSION_INFO_EX_A);
#[cfg(feature = "proxy-version")]
version_passthru!(GetFileVersionInfoExW, VER_GET_FILE_VERSION_INFO_EX_W);
#[cfg(feature = "proxy-version")]
version_passthru!(GetFileVersionInfoSizeA, VER_GET_FILE_VERSION_INFO_SIZE_A);
#[cfg(feature = "proxy-version")]
version_passthru!(GetFileVersionInfoSizeW, VER_GET_FILE_VERSION_INFO_SIZE_W);
#[cfg(feature = "proxy-version")]
version_passthru!(GetFileVersionInfoSizeExA, VER_GET_FILE_VERSION_INFO_SIZE_EX_A);
#[cfg(feature = "proxy-version")]
version_passthru!(GetFileVersionInfoSizeExW, VER_GET_FILE_VERSION_INFO_SIZE_EX_W);
#[cfg(feature = "proxy-version")]
version_passthru!(GetFileVersionInfoByHandle, VER_GET_FILE_VERSION_INFO_BY_HANDLE);
#[cfg(feature = "proxy-version")]
version_passthru!(VerFindFileA, VER_FIND_FILE_A);
#[cfg(feature = "proxy-version")]
version_passthru!(VerFindFileW, VER_FIND_FILE_W);
#[cfg(feature = "proxy-version")]
version_passthru!(VerInstallFileA, VER_INSTALL_FILE_A);
#[cfg(feature = "proxy-version")]
version_passthru!(VerInstallFileW, VER_INSTALL_FILE_W);
#[cfg(feature = "proxy-version")]
version_passthru!(VerLanguageNameA, VER_LANGUAGE_NAME_A);
#[cfg(feature = "proxy-version")]
version_passthru!(VerLanguageNameW, VER_LANGUAGE_NAME_W);
#[cfg(feature = "proxy-version")]
version_passthru!(VerQueryValueA, VER_QUERY_VALUE_A);
#[cfg(feature = "proxy-version")]
version_passthru!(VerQueryValueW, VER_QUERY_VALUE_W);

// ---------------------------------------------------------------------------
// DllMain (strictly loader-lock safe: zero heap allocs, zero TLS destructors,
// zero DisableThreadLibraryCalls, preserves GetLastError)
// ---------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(hinst: *mut c_void, reason: u32, reserved: *mut c_void) -> i32 {
    if reason == 1 {
        // DLL_PROCESS_ATTACH — preserve caller `GetLastError()` and NEVER call
        // `DisableThreadLibraryCalls` (unsafe when a Rust DLL registers `thread_local!` drops),
        // `HeapAlloc`, or `karma_dx12::trainer::safe_read` (`PAGE_VALIDITY_CACHE` TLS Box) here!
        let _err_guard = LastErrorGuard::save();
        let self_hmod = hinst as usize;
        DLL_HMODULE.store(self_hmod, Ordering::Relaxed);
        DLL_IMAGE_SIZE.store(module_image_size(self_hmod), Ordering::Relaxed);
        if detect_host_passthrough_early() {
            return 1;
        }
        let role = detect_proxy_load_role_early(self_hmod);
        if role != ProxyLoadRole::DuplicateProxy {
            if should_install_iat_in_dllmain(role) {
                // Primary / downstream-chained `dxgi.dll` only: zero-alloc, zero-TLS Phase-1 core
                // IAT hooks via `proxy_safe_read` (`VirtualQuery`).
                install_early_input_iat_hooks();
            } else if matches!(role, ProxyLoadRole::NonPrimaryDxgi | ProxyLoadRole::VersionProxy) {
                // `NonPrimaryDxgi` (`mods\` / injector) & `VersionProxy` (`version.dll`): do ZERO
                // `VirtualProtect` / IAT patching under `LdrpLoaderLock`! Defer Phase-1 IAT setup
                // and optional late-attach watcher cleanly onto our post-`DllMain` bootstrap thread.
                arm_late_attach_fallback_thread();
            }
        }
    } else if reason == 0 && reserved.is_null() {
        // Strictly loader-lock-safe DLL_PROCESS_DETACH: NEVER call `FreeLibrary`, `WaitForSingleObject`,
        // D3D12 COM `Release()`, heap allocations, or blocking `Mutex::lock()` under the OS loader
        // lock! Only atomic state flags and our zero-alloc, zero-TLS vtable restore run here.
        let _err_guard = LastErrorGuard::save();
        PROXY_DETACHING.store(true, Ordering::Release);
        LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
        unhook_execute_command_lists_if_unchanged();
    }
    1
}

// ---------------------------------------------------------------------------
// Hooked DXGI Factory Creators
// ---------------------------------------------------------------------------

type CreateDxgiFactoryFn = unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> HRESULT;
type CreateDxgiFactory2Fn =
    unsafe extern "system" fn(u32, *const GUID, *mut *mut c_void) -> HRESULT;

thread_local! {
    /// Per-thread recursion depth for `CreateDXGIFactory` (`0`), `CreateDXGIFactory1` (`1`),
    /// and `CreateDXGIFactory2` (`2`).
    static IN_DXGI_FACTORY_DEPTH: Cell<[u8; 3]> = const { Cell::new([0; 3]) };
    /// Last downstream entrypoint dispatched at Depth 0 for each factory creator so Depth 1
    /// NEVER re-invokes the exact same inline-hooked `System32\dxgi.dll` address (fixes GitHub `#70`
    /// Steam `gameoverlayrenderer64.dll` + `MFGUnlocker.dll` `CreateDXGIFactory2` cycles in BOTH
    /// primary `dxgi.dll` and `mods\` modes!).
    static IN_DXGI_FACTORY_LAST_PTR: Cell<[usize; 3]> = const { Cell::new([0; 3]) };
}

struct DxgiFactoryDepthGuard {
    idx: usize,
    prev_last_ptr: usize,
}

impl DxgiFactoryDepthGuard {
    #[inline]
    fn enter(idx: usize) -> (u8, usize, Self) {
        let depth = IN_DXGI_FACTORY_DEPTH.with(|d| {
            let mut arr = d.get();
            let cur = arr[idx];
            arr[idx] = cur.saturating_add(1);
            d.set(arr);
            cur
        });
        let prev_last_ptr = IN_DXGI_FACTORY_LAST_PTR.with(|p| p.get()[idx]);
        (
            depth,
            prev_last_ptr,
            Self {
                idx,
                prev_last_ptr,
            },
        )
    }

    #[inline]
    fn note_dispatched_ptr(&self, ptr: usize) {
        let idx = self.idx;
        IN_DXGI_FACTORY_LAST_PTR.with(|p| {
            let mut arr = p.get();
            arr[idx] = ptr;
            p.set(arr);
        });
    }
}

impl Drop for DxgiFactoryDepthGuard {
    #[inline]
    fn drop(&mut self) {
        let idx = self.idx;
        let prev = self.prev_last_ptr;
        IN_DXGI_FACTORY_DEPTH.with(|d| {
            let mut arr = d.get();
            arr[idx] = arr[idx].saturating_sub(1);
            d.set(arr);
        });
        IN_DXGI_FACTORY_LAST_PTR.with(|p| {
            let mut arr = p.get();
            arr[idx] = prev;
            p.set(arr);
        });
    }
}

/// One-shot fallback to `System32\dxgi.dll!CreateDXGIFactory1` when `CreateDXGIFactory2(0, ...)`
/// or `CreateDXGIFactory(...)` detects that even `SYS_CREATE_FACTORY2` / `SYS_CREATE_FACTORY` is
/// inline-hooked into a cycle (e.g. Steam Overlay + MFG Unlocker), so the game still receives a
/// valid `IDXGIFactory4` without ever overflowing the stack!
unsafe fn try_sys_factory1_cycle_fallback(
    riid: *const GUID,
    pp_factory: *mut *mut c_void,
) -> HRESULT {
    let sys1 = SYS_CREATE_FACTORY1.load(Ordering::Acquire);
    if sys1 == 0 || addr_in_self_module(sys1) {
        return HRESULT(-2147467259i32); // E_FAIL
    }
    let (depth1, _prev1, guard1) = DxgiFactoryDepthGuard::enter(1);
    if depth1 != 0 {
        return HRESULT(-2147467259i32); // Already inside CreateDXGIFactory1 -> break immediately!
    }
    guard1.note_dispatched_ptr(sys1);
    let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(sys1) };
    let hr = unsafe { f(riid, pp_factory) };
    if hr.is_ok() && !pp_factory.is_null() {
        let fac = unsafe { *pp_factory };
        if !fac.is_null() {
            hook_factory_vtable(fac);
        }
    }
    hr
}

/// Symmetric one-shot fallback to `System32\dxgi.dll!CreateDXGIFactory2(0, ...)` when
/// `CreateDXGIFactory1(...)` detects that even `SYS_CREATE_FACTORY1` is inline-hooked into a
/// cycle (`GH #70`), so the host still obtains a valid `IDXGIFactory` without overflowing the stack!
unsafe fn try_sys_factory2_cycle_fallback(
    riid: *const GUID,
    pp_factory: *mut *mut c_void,
) -> HRESULT {
    let sys2 = SYS_CREATE_FACTORY2.load(Ordering::Acquire);
    if sys2 == 0 || addr_in_self_module(sys2) {
        return HRESULT(-2147467259i32); // E_FAIL
    }
    let (depth2, _prev2, guard2) = DxgiFactoryDepthGuard::enter(2);
    if depth2 != 0 {
        return HRESULT(-2147467259i32); // Already inside CreateDXGIFactory2 -> break immediately!
    }
    guard2.note_dispatched_ptr(sys2);
    let f: CreateDxgiFactory2Fn = unsafe { std::mem::transmute(sys2) };
    let hr = unsafe { f(0, riid, pp_factory) };
    if hr.is_ok() && !pp_factory.is_null() {
        let fac = unsafe { *pp_factory };
        if !fac.is_null() {
            hook_factory_vtable(fac);
        }
    }
    hr
}

unsafe extern "system" fn hook_dxgi_create_factory(
    riid: *const GUID,
    pp_factory: *mut *mut c_void,
) -> HRESULT {
    init_real_dxgi_exports();
    if is_host_passthrough_mode() {
        let ptr = SYS_CREATE_FACTORY.load(Ordering::Acquire);
        if ptr == 0 || addr_in_self_module(ptr) {
            return HRESULT(-2147467259i32);
        }
        let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(ptr) };
        return unsafe { f(riid, pp_factory) };
    }
    #[cfg(feature = "proxy-dxgi")]
    if load_companion_modules_once() {
        let self_ep = resolve_self_dxgi_export(b"CreateDXGIFactory\0");
        if self_ep != 0 {
            let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(self_ep) };
            return unsafe { f(riid, pp_factory) };
        }
    }
    let (depth, prev_ptr, guard) = DxgiFactoryDepthGuard::enter(0);
    if depth >= 2 {
        return HRESULT(-2147467259i32); // E_FAIL
    }
    if depth == 1 {
        let sys_ptr = SYS_CREATE_FACTORY.load(Ordering::Acquire);
        if sys_ptr != 0 && !addr_in_self_module(sys_ptr) && sys_ptr != prev_ptr {
            guard.note_dispatched_ptr(sys_ptr);
            let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(sys_ptr) };
            return unsafe { f(riid, pp_factory) };
        }
        return unsafe { try_sys_factory1_cycle_fallback(riid, pp_factory) };
    }
    let ptr = resolve_factory_dispatch_addr(
        ORIG_DXGI_CREATE_FACTORY.load(Ordering::Acquire),
        FN_CREATE_FACTORY.load(Ordering::Acquire),
    );
    if ptr == 0 || addr_in_self_module(ptr) {
        return HRESULT(-2147467259i32); // E_FAIL
    }
    guard.note_dispatched_ptr(ptr);
    let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(ptr) };
    let hr = unsafe { f(riid, pp_factory) };
    if hr.is_ok() && !pp_factory.is_null() {
        let fac = unsafe { *pp_factory };
        if !fac.is_null() {
            hook_factory_vtable(fac);
        }
    }
    hr
}

unsafe extern "system" fn hook_dxgi_create_factory1(
    riid: *const GUID,
    pp_factory: *mut *mut c_void,
) -> HRESULT {
    init_real_dxgi_exports();
    if is_host_passthrough_mode() {
        let ptr = SYS_CREATE_FACTORY1.load(Ordering::Acquire);
        if ptr == 0 || addr_in_self_module(ptr) {
            return HRESULT(-2147467259i32);
        }
        let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(ptr) };
        return unsafe { f(riid, pp_factory) };
    }
    #[cfg(feature = "proxy-dxgi")]
    if load_companion_modules_once() {
        let self_ep = resolve_self_dxgi_export(b"CreateDXGIFactory1\0");
        if self_ep != 0 {
            let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(self_ep) };
            return unsafe { f(riid, pp_factory) };
        }
    }
    let (depth, prev_ptr, guard) = DxgiFactoryDepthGuard::enter(1);
    if depth >= 2 {
        return HRESULT(-2147467259i32);
    }
    if depth == 1 {
        let sys_ptr = SYS_CREATE_FACTORY1.load(Ordering::Acquire);
        if sys_ptr != 0 && !addr_in_self_module(sys_ptr) && sys_ptr != prev_ptr {
            guard.note_dispatched_ptr(sys_ptr);
            let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(sys_ptr) };
            return unsafe { f(riid, pp_factory) };
        }
        return unsafe { try_sys_factory2_cycle_fallback(riid, pp_factory) };
    }
    let ptr = resolve_factory_dispatch_addr(
        ORIG_DXGI_CREATE_FACTORY1.load(Ordering::Acquire),
        FN_CREATE_FACTORY1.load(Ordering::Acquire),
    );
    if ptr == 0 || addr_in_self_module(ptr) {
        return HRESULT(-2147467259i32);
    }
    guard.note_dispatched_ptr(ptr);
    let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(ptr) };
    let hr = unsafe { f(riid, pp_factory) };
    if hr.is_ok() && !pp_factory.is_null() {
        let fac = unsafe { *pp_factory };
        if !fac.is_null() {
            hook_factory_vtable(fac);
        }
    }
    hr
}

unsafe extern "system" fn hook_dxgi_create_factory2(
    flags: u32,
    riid: *const GUID,
    pp_factory: *mut *mut c_void,
) -> HRESULT {
    init_real_dxgi_exports();
    if is_host_passthrough_mode() {
        let ptr = SYS_CREATE_FACTORY2.load(Ordering::Acquire);
        if ptr == 0 || addr_in_self_module(ptr) {
            return HRESULT(-2147467259i32);
        }
        let f: CreateDxgiFactory2Fn = unsafe { std::mem::transmute(ptr) };
        return unsafe { f(flags, riid, pp_factory) };
    }
    #[cfg(feature = "proxy-dxgi")]
    if load_companion_modules_once() {
        let self_ep = resolve_self_dxgi_export(b"CreateDXGIFactory2\0");
        if self_ep != 0 {
            let f: CreateDxgiFactory2Fn = unsafe { std::mem::transmute(self_ep) };
            return unsafe { f(flags, riid, pp_factory) };
        }
    }
    let (depth, prev_ptr, guard) = DxgiFactoryDepthGuard::enter(2);
    if depth >= 2 {
        return HRESULT(-2147467259i32);
    }
    if depth == 1 {
        let sys_ptr = SYS_CREATE_FACTORY2.load(Ordering::Acquire);
        if sys_ptr != 0 && !addr_in_self_module(sys_ptr) && sys_ptr != prev_ptr {
            guard.note_dispatched_ptr(sys_ptr);
            let f: CreateDxgiFactory2Fn = unsafe { std::mem::transmute(sys_ptr) };
            return unsafe { f(flags, riid, pp_factory) };
        }
        // `SYS_CREATE_FACTORY2` itself bounced back into us (e.g. Steam + MFG Unlocker inline hook
        // cycle in primary `dxgi.dll` mode): try `SYS_CREATE_FACTORY1` ONCE when `flags == 0`!
        if flags == 0 {
            return unsafe { try_sys_factory1_cycle_fallback(riid, pp_factory) };
        }
        return HRESULT(-2147467259i32);
    }
    let ptr = resolve_factory_dispatch_addr(
        ORIG_DXGI_CREATE_FACTORY2.load(Ordering::Acquire),
        FN_CREATE_FACTORY2.load(Ordering::Acquire),
    );
    if ptr == 0 || addr_in_self_module(ptr) {
        return HRESULT(-2147467259i32);
    }
    guard.note_dispatched_ptr(ptr);
    let f: CreateDxgiFactory2Fn = unsafe { std::mem::transmute(ptr) };
    let hr = unsafe { f(flags, riid, pp_factory) };
    if hr.is_ok() && !pp_factory.is_null() {
        let fac = unsafe { *pp_factory };
        if !fac.is_null() {
            hook_factory_vtable(fac);
        }
    }
    hr
}

#[cfg(feature = "proxy-dxgi")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CreateDXGIFactory(
    riid: *const GUID,
    pp_factory: *mut *mut c_void,
) -> HRESULT {
    unsafe { hook_dxgi_create_factory(riid, pp_factory) }
}

#[cfg(feature = "proxy-dxgi")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CreateDXGIFactory1(
    riid: *const GUID,
    pp_factory: *mut *mut c_void,
) -> HRESULT {
    unsafe { hook_dxgi_create_factory1(riid, pp_factory) }
}

#[cfg(feature = "proxy-dxgi")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CreateDXGIFactory2(
    flags: u32,
    riid: *const GUID,
    pp_factory: *mut *mut c_void,
) -> HRESULT {
    unsafe { hook_dxgi_create_factory2(flags, riid, pp_factory) }
}

// ---------------------------------------------------------------------------
// COM Vtable Hooks (Factory -> SwapChain -> Present / Present1 / ResizeBuffers / ResizeBuffers1)
// ---------------------------------------------------------------------------

type CreateSwapChainFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    *mut DXGI_SWAP_CHAIN_DESC,
    *mut *mut c_void,
) -> HRESULT;

type CreateSwapChainForHwndFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    HWND,
    *const DXGI_SWAP_CHAIN_DESC1,
    *const c_void,
    *mut c_void,
    *mut *mut c_void,
) -> HRESULT;

type CreateSwapChainForCoreWindowFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *const DXGI_SWAP_CHAIN_DESC1,
    *mut c_void,
    *mut *mut c_void,
) -> HRESULT;

type CreateSwapChainForCompositionFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    *const DXGI_SWAP_CHAIN_DESC1,
    *mut c_void,
    *mut *mut c_void,
) -> HRESULT;

type PresentFn = unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT;
type Present1Fn =
    unsafe extern "system" fn(*mut c_void, u32, u32, *const DXGI_PRESENT_PARAMETERS) -> HRESULT;
type ResizeBuffersFn =
    unsafe extern "system" fn(*mut c_void, u32, u32, u32, DXGI_FORMAT, u32) -> HRESULT;
type ResizeBuffers1Fn = unsafe extern "system" fn(
    *mut c_void,
    u32,
    u32,
    u32,
    DXGI_FORMAT,
    u32,
    *const u32,
    *const *mut c_void,
) -> HRESULT;

#[derive(Default)]
struct VtableHooks {
    factory_create_sc: HashMap<usize, usize>,
    factory_create_sc_hwnd: HashMap<usize, usize>,
    factory_create_sc_core: HashMap<usize, usize>,
    factory_create_sc_comp: HashMap<usize, usize>,
    sc_present: HashMap<usize, usize>,
    sc_present1: HashMap<usize, usize>,
    sc_resize: HashMap<usize, usize>,
    sc_resize1: HashMap<usize, usize>,
}

static VTABLE_HOOKS: OnceLock<Mutex<VtableHooks>> = OnceLock::new();
/// Lock-free single-vtable fast paths for `IDXGISwapChain::Present` / `Present1`
/// so steady-state frames execute ZERO mutex locks on `Present()`.
static FAST_PRESENT_VT: AtomicUsize = AtomicUsize::new(0);
static FAST_PRESENT_FN: AtomicUsize = AtomicUsize::new(0);
static FAST_PRESENT1_VT: AtomicUsize = AtomicUsize::new(0);
static FAST_PRESENT1_FN: AtomicUsize = AtomicUsize::new(0);

fn base_scan_backoff_duration(attempts: u32) -> Duration {
    if attempts < 10 {
        Duration::from_millis(500)
    } else {
        // Never give up permanently and cap steady-state retry cadence at 2 s so late-mapped
        // title images attach promptly with ~0.00 ms CPU overhead.
        Duration::from_secs(2)
    }
}

fn vtable_hooks() -> &'static Mutex<VtableHooks> {
    VTABLE_HOOKS.get_or_init(|| Mutex::new(VtableHooks::default()))
}

/// Zero-allocation, loader-lock-safe spinlock serializing `VirtualProtect` page-protection
/// transitions across `patch_vtable_slot` and `patch_iat_slot` so two threads patching adjacent
/// slots in the same 4 KiB page can NEVER interleave `PAGE_READWRITE` / `PAGE_READONLY` restores!
static PATCH_MEM_LOCK: AtomicBool = AtomicBool::new(false);

struct PatchMemGuard;

impl PatchMemGuard {
    #[inline]
    fn lock() -> Self {
        while PATCH_MEM_LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            std::hint::spin_loop();
        }
        Self
    }
}

impl Drop for PatchMemGuard {
    #[inline]
    fn drop(&mut self) {
        PATCH_MEM_LOCK.store(false, Ordering::Release);
    }
}

/// Pins our DLL module refcount once (strictly OUTSIDE `DllMain`!) after live COM vtable hooks,
/// WndProc subclasses, or background threads are armed so an external `FreeLibrary` call can NEVER
/// unmap our code pages out from under active threads or hooked render callbacks!
static SELF_MODULE_PINNED: AtomicBool = AtomicBool::new(false);

fn pin_self_module_once() {
    if SELF_MODULE_PINNED.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut pinned: *mut c_void = std::ptr::null_mut();
    unsafe {
        let _ = k32_get_module_handle_ex_w(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            pin_self_module_once as *const () as *const u16,
            &mut pinned,
        );
    }
}

unsafe fn patch_vtable_slot(vtable: *mut usize, slot: usize, hook_fn: usize) -> Option<usize> {
    if vtable.is_null() {
        return None;
    }
    let slot_ptr = unsafe { vtable.add(slot) };
    let orig = proxy_safe_read::<usize>(slot_ptr as usize)?;
    if orig == hook_fn || orig == 0 || addr_in_self_module(orig) {
        return None;
    }
    let _guard = PatchMemGuard::lock();
    // Re-read under lock so a concurrent patcher cannot be double-patched.
    let cur = proxy_safe_read::<usize>(slot_ptr as usize)?;
    if cur == hook_fn || cur == 0 || addr_in_self_module(cur) {
        return None;
    }
    let mut old_prot = 0u32;
    let ok = unsafe {
        VirtualProtect(
            slot_ptr.cast(),
            std::mem::size_of::<usize>(),
            PAGE_READWRITE,
            &mut old_prot,
        ) != 0
    };
    if !ok {
        return None;
    }
    unsafe {
        AtomicUsize::from_ptr(slot_ptr).store(hook_fn, Ordering::Release);
        let mut tmp = 0u32;
        let _ = VirtualProtect(
            slot_ptr.cast(),
            std::mem::size_of::<usize>(),
            old_prot,
            &mut tmp,
        );
    }
    Some(cur)
}

fn hook_factory_vtable(factory_raw: *mut c_void) {
    if factory_raw.is_null() {
        return;
    }
    pin_self_module_once();
    let Ok(mut hooks) = vtable_hooks().lock() else {
        return;
    };
    let vtable = unsafe { *(factory_raw as *const *mut usize) };
    if vtable.is_null() {
        return;
    }

    // Helper: patch CreateSwapChain (10) + IDXGIFactory2 slots (15, 16, 24) on any distinct vtable
    // so COM tear-offs and interposer/frame-gen wrappers (`IDXGIFactory2` / `IDXGIFactory4`) are all covered.
    let mut patch_factory_vt = |vt: *mut usize, is_fac2: bool| {
        if vt.is_null() {
            return;
        }
        let key = vt as usize;
        if !hooks.factory_create_sc.contains_key(&key) {
            if let Some(orig) =
                unsafe { patch_vtable_slot(vt, 10, hooked_create_swapchain as *const () as usize) }
            {
                hooks.factory_create_sc.insert(key, orig);
            }
        }
        if !is_fac2 {
            return;
        }
        if !hooks.factory_create_sc_hwnd.contains_key(&key) {
            if let Some(orig) = unsafe {
                patch_vtable_slot(
                    vt,
                    15,
                    hooked_create_swapchain_for_hwnd as *const () as usize,
                )
            } {
                hooks.factory_create_sc_hwnd.insert(key, orig);
            }
        }
        if !hooks.factory_create_sc_core.contains_key(&key) {
            if let Some(orig) = unsafe {
                patch_vtable_slot(
                    vt,
                    16,
                    hooked_create_swapchain_for_core_window as *const () as usize,
                )
            } {
                hooks.factory_create_sc_core.insert(key, orig);
            }
        }
        if !hooks.factory_create_sc_comp.contains_key(&key) {
            if let Some(orig) = unsafe {
                patch_vtable_slot(
                    vt,
                    24,
                    hooked_create_swapchain_for_composition as *const () as usize,
                )
            } {
                hooks.factory_create_sc_comp.insert(key, orig);
            }
        }
    };

    patch_factory_vt(vtable, false);

    // Check if the factory implements IDXGIFactory2 / IDXGIFactory4:
    // Slot 15: CreateSwapChainForHwnd
    // Slot 16: CreateSwapChainForCoreWindow (UWP / Game Pass PC)
    // Slot 24: CreateSwapChainForComposition (DirectComposition)
    let unk = unsafe { IUnknown::from_raw_borrowed(&factory_raw) };
    if let Some(unk) = unk {
        if let Ok(fac2) = unk.cast::<IDXGIFactory2>() {
            let vt2 = unsafe { *(fac2.as_raw() as *const *mut usize) };
            patch_factory_vt(vt2, true);
        }
        if let Ok(fac4) = unk.cast::<IDXGIFactory4>() {
            let vt4 = unsafe { *(fac4.as_raw() as *const *mut usize) };
            patch_factory_vt(vt4, true);
        }
        // Also hook the unwrapped native factory vtable when Streamline / MFG / FG interposers
        // wrap `IDXGIFactory` (`IN_CREATE_SC` guarantees zero double-registration).
        if let Some(inner_unk) = try_unwrap_streamline_iface(unk) {
            let ivt = unsafe { *(inner_unk.as_raw() as *const *mut usize) };
            patch_factory_vt(ivt, false);
            if let Ok(ifac2) = inner_unk.cast::<IDXGIFactory2>() {
                let ivt2 = unsafe { *(ifac2.as_raw() as *const *mut usize) };
                patch_factory_vt(ivt2, true);
            }
            if let Ok(ifac4) = inner_unk.cast::<IDXGIFactory4>() {
                let ivt4 = unsafe { *(ifac4.as_raw() as *const *mut usize) };
                patch_factory_vt(ivt4, true);
            }
        }
    }
}

/// Maximum COM vtable hook nesting depth (`Present` / `Present1` / `ResizeBuffers*` /
/// `CreateSwapChain*` / `ExecuteCommandLists`) across distinct wrapper layers (`GH #70` / `GH #98`:
/// permits Streamline -> OptiScaler -> XeFG/FSR3 -> native chains AND legitimate same-swapchain
/// buffer-count expansions like `ResizeBuffers(3 -> 10)`, while identical `(kind, this, orig, tag)`
/// mutual recursion breaks immediately on hop #1!).
const MAX_VTABLE_HOOK_DEPTH: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VtableActiveFrame {
    kind: u8,
    this_ptr: usize,
    orig_ptr: usize,
    call_tag: u64,
}

impl VtableActiveFrame {
    const EMPTY: Self = Self {
        kind: 0,
        this_ptr: 0,
        orig_ptr: 0,
        call_tag: 0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum DxgiVtableHookKind {
    CreateSwapChain = 1,
    CreateSwapChainForHwnd = 2,
    CreateSwapChainForCoreWindow = 3,
    CreateSwapChainForComposition = 4,
    Present = 5,
    Present1 = 6,
    ResizeBuffers = 7,
    ResizeBuffers1 = 8,
    ExecuteCommandLists = 9,
}

impl DxgiVtableHookKind {
    #[inline]
    const fn label(self) -> &'static str {
        match self {
            Self::CreateSwapChain => "CreateSwapChain",
            Self::CreateSwapChainForHwnd => "CreateSwapChainForHwnd",
            Self::CreateSwapChainForCoreWindow => "CreateSwapChainForCoreWindow",
            Self::CreateSwapChainForComposition => "CreateSwapChainForComposition",
            Self::Present => "Present",
            Self::Present1 => "Present1",
            Self::ResizeBuffers => "ResizeBuffers",
            Self::ResizeBuffers1 => "ResizeBuffers1",
            Self::ExecuteCommandLists => "ExecuteCommandLists",
        }
    }
}

static DIAG_VTABLE_CYCLE_LOGGED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static IN_CREATE_SC: Cell<bool> = const { Cell::new(false) };
    static IN_PRESENT: Cell<bool> = const { Cell::new(false) };
    static IN_RESIZE: Cell<bool> = const { Cell::new(false) };
    static VTABLE_ACTIVE_FRAMES: Cell<[VtableActiveFrame; MAX_VTABLE_HOOK_DEPTH]> =
        const { Cell::new([VtableActiveFrame::EMPTY; MAX_VTABLE_HOOK_DEPTH]) };
    static VTABLE_HOOK_DEPTH: Cell<u8> = const { Cell::new(0) };
    static LAST_FRAME_END: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Pure recursion-cycle detector for COM vtable hooks (`GH #70` / `GH #98`):
/// rejects IMMEDIATELY on hop #1 whenever the exact `(kind, this_ptr, orig_ptr, call_tag)` tuple
/// is already active on the calling thread's stack (breaking Steam Overlay / third-party overlay
/// cycles before large external stack frames can trigger `0xC00000FD` `STATUS_STACK_OVERFLOW`),
/// while permitting:
/// - legitimate multi-swapchain chains sharing the same `CDXGISwapChain` vtable (`this_2 != this_1`,
///   e.g. OptiScaler / XeFG / FSR3 outer -> inner swapchains), AND
/// - legitimate same-swapchain parameter rewrites (e.g. XeFG/OptiScaler expanding `ResizeBuffers`
///   `BufferCount` `3 -> 10` or creating a proxy swapchain inside `CreateSwapChainForHwnd`)!
#[inline]
fn vtable_can_enter_frame_ex(
    frames: &[VtableActiveFrame],
    depth: usize,
    kind: u8,
    this_ptr: usize,
    orig_ptr: usize,
    call_tag: u64,
) -> bool {
    if orig_ptr == 0 || depth >= frames.len() {
        return false;
    }
    !frames[..depth].iter().any(|f| {
        f.kind == kind && f.this_ptr == this_ptr && f.orig_ptr == orig_ptr && f.call_tag == call_tag
    })
}

/// Legacy `(kind, orig_ptr)` helper retained for unit-test coverage of base cycle invariants.
#[cfg(test)]
#[inline]
fn vtable_can_enter_frame(
    frames: &[(u8, usize)],
    depth: usize,
    kind: u8,
    orig_ptr: usize,
) -> bool {
    if orig_ptr == 0 || depth >= frames.len() {
        return false;
    }
    !frames[..depth]
        .iter()
        .any(|&(k, p)| k == kind && p == orig_ptr)
}

#[inline]
fn resize_vtable_call_tag(
    buffer_count: u32,
    width: u32,
    height: u32,
    format: u32,
    flags: u32,
) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in [buffer_count, width, height, format, flags] {
        h ^= u64::from(v);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Argument tag for nested `Present` / `Present1` calls: a genuine same-object recursion cycle
/// repeats identical `(sync_interval, flags, params)`, while a legitimate layered present on the
/// same object with different arguments must still reach the original entrypoint.
#[inline]
fn present_vtable_call_tag(sync_interval: u32, flags: u32, params_ptr: usize) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in [u64::from(sync_interval), u64::from(flags), params_ptr as u64] {
        h ^= v;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Argument tag for nested `ID3D12CommandQueue::ExecuteCommandLists`: a third-party hook that
/// re-submits its OWN command lists on the same queue from inside its hook (different list array)
/// must never be silently dropped, while identical-argument mutual recursion still breaks on hop #1.
#[inline]
fn exec_vtable_call_tag(num_command_lists: u32, lists_ptr: usize) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in [u64::from(num_command_lists), lists_ptr as u64] {
        h ^= v;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[inline]
fn create_sc_vtable_call_tag(
    p_device: usize,
    window_or_hwnd: usize,
    p_desc_ptr: usize,
    buffer_count: u32,
    pp_swapchain: usize,
) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in [
        p_device as u64,
        window_or_hwnd as u64,
        p_desc_ptr as u64,
        u64::from(buffer_count),
        pp_swapchain as u64,
    ] {
        h ^= v;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

struct VtableCallGuard;

impl VtableCallGuard {
    #[inline]
    fn try_enter(
        kind: DxgiVtableHookKind,
        this_ptr: usize,
        orig_ptr: usize,
        call_tag: u64,
    ) -> Option<Self> {
        let k = kind as u8;
        let entered = VTABLE_HOOK_DEPTH.with(|d| {
            let cur = d.get() as usize;
            VTABLE_ACTIVE_FRAMES.with(|f| {
                let mut frames = f.get();
                if !vtable_can_enter_frame_ex(&frames, cur, k, this_ptr, orig_ptr, call_tag) {
                    return false;
                }
                frames[cur] = VtableActiveFrame {
                    kind: k,
                    this_ptr,
                    orig_ptr,
                    call_tag,
                };
                f.set(frames);
                d.set((cur + 1) as u8);
                true
            })
        });
        if entered {
            Some(Self)
        } else {
            if !DIAG_VTABLE_CYCLE_LOGGED.swap(true, Ordering::Relaxed) {
                proxy_log(&format!(
                    "[KARMA DX12] WARNING: Broke DXGI vtable recursion cycle (hook={} this=0x{:X} orig=0x{:X} tag=0x{:X}).",
                    kind.label(),
                    this_ptr,
                    orig_ptr,
                    call_tag,
                ));
            }
            None
        }
    }
}

impl Drop for VtableCallGuard {
    #[inline]
    fn drop(&mut self) {
        VTABLE_HOOK_DEPTH.with(|d| {
            let next = d.get().saturating_sub(1);
            VTABLE_ACTIVE_FRAMES.with(|f| {
                let mut frames = f.get();
                if (next as usize) < frames.len() {
                    frames[next as usize] = VtableActiveFrame::EMPTY;
                    f.set(frames);
                }
            });
            d.set(next);
        });
    }
}

/// RAII restore guard for boolean TLS re-entrancy flags (`IN_CREATE_SC`, `IN_RESIZE`).
struct TlsBoolGuard {
    key: &'static std::thread::LocalKey<Cell<bool>>,
    prev: bool,
}

impl TlsBoolGuard {
    #[inline]
    fn enter(key: &'static std::thread::LocalKey<Cell<bool>>) -> (bool, Self) {
        let prev = key.with(|c| {
            let was = c.get();
            c.set(true);
            was
        });
        (prev, Self { key, prev })
    }
}

impl Drop for TlsBoolGuard {
    #[inline]
    fn drop(&mut self) {
        self.key.with(|c| c.set(self.prev));
    }
}

unsafe extern "system" fn hooked_create_swapchain(
    this: *mut c_void,
    p_device: *mut c_void,
    p_desc: *mut DXGI_SWAP_CHAIN_DESC,
    pp_swapchain: *mut *mut c_void,
) -> HRESULT {
    if this.is_null() {
        return HRESULT(-2147467261i32); // E_POINTER
    }
    let vt_key = unsafe { *(this as *const usize) };
    let orig_ptr = vtable_hooks()
        .lock()
        .ok()
        .and_then(|h| h.factory_create_sc.get(&vt_key).copied())
        .unwrap_or(0);
    if orig_ptr == 0
        || orig_ptr == hooked_create_swapchain as *const () as usize
        || addr_in_self_module(orig_ptr)
    {
        return HRESULT(-2147467259i32);
    }
    let desc_bc = proxy_safe_read::<DXGI_SWAP_CHAIN_DESC>(p_desc as usize)
        .map_or(0, |d| d.BufferCount);
    let call_tag = create_sc_vtable_call_tag(
        p_device as usize,
        0,
        p_desc as usize,
        desc_bc,
        pp_swapchain as usize,
    );
    let Some(_vt_guard) = VtableCallGuard::try_enter(
        DxgiVtableHookKind::CreateSwapChain,
        this as usize,
        orig_ptr,
        call_tag,
    ) else {
        return HRESULT(-2147467259i32); // E_FAIL: break mutual recursion cleanly
    };
    let orig: CreateSwapChainFn = unsafe { std::mem::transmute(orig_ptr) };

    let (was_in, hr) = {
        let (was_in, _in_guard) = TlsBoolGuard::enter(&IN_CREATE_SC);
        let hr = unsafe { orig(this, p_device, p_desc, pp_swapchain) };
        (was_in, hr)
    };

    if !was_in && hr.is_ok() && !pp_swapchain.is_null() {
        let sc = unsafe { *pp_swapchain };
        let hwnd = if !p_desc.is_null() {
            unsafe { (*p_desc).OutputWindow.0 as HWND }
        } else {
            std::ptr::null_mut()
        };
        if !sc.is_null() && !p_device.is_null() {
            try_register_dx12_swapchain(sc, p_device, hwnd);
        }
    }
    hr
}

unsafe extern "system" fn hooked_create_swapchain_for_hwnd(
    this: *mut c_void,
    p_device: *mut c_void,
    hwnd: HWND,
    p_desc: *const DXGI_SWAP_CHAIN_DESC1,
    p_fs_desc: *const c_void,
    p_restrict: *mut c_void,
    pp_swapchain: *mut *mut c_void,
) -> HRESULT {
    if this.is_null() {
        return HRESULT(-2147467261i32);
    }
    let vt_key = unsafe { *(this as *const usize) };
    let orig_ptr = vtable_hooks()
        .lock()
        .ok()
        .and_then(|h| h.factory_create_sc_hwnd.get(&vt_key).copied())
        .unwrap_or(0);
    if orig_ptr == 0
        || orig_ptr == hooked_create_swapchain_for_hwnd as *const () as usize
        || addr_in_self_module(orig_ptr)
    {
        return HRESULT(-2147467259i32);
    }
    let desc_bc = proxy_safe_read::<DXGI_SWAP_CHAIN_DESC1>(p_desc as usize)
        .map_or(0, |d| d.BufferCount);
    let call_tag = create_sc_vtable_call_tag(
        p_device as usize,
        hwnd as usize,
        p_desc as usize,
        desc_bc,
        pp_swapchain as usize,
    );
    let Some(_vt_guard) = VtableCallGuard::try_enter(
        DxgiVtableHookKind::CreateSwapChainForHwnd,
        this as usize,
        orig_ptr,
        call_tag,
    ) else {
        return HRESULT(-2147467259i32);
    };
    let orig: CreateSwapChainForHwndFn = unsafe { std::mem::transmute(orig_ptr) };

    let (was_in, hr) = {
        let (was_in, _in_guard) = TlsBoolGuard::enter(&IN_CREATE_SC);
        let hr = unsafe { orig(this, p_device, hwnd, p_desc, p_fs_desc, p_restrict, pp_swapchain) };
        (was_in, hr)
    };

    if !was_in && hr.is_ok() && !pp_swapchain.is_null() {
        let sc = unsafe { *pp_swapchain };
        if !sc.is_null() && !p_device.is_null() {
            try_register_dx12_swapchain(sc, p_device, hwnd);
        }
    }
    hr
}

unsafe extern "system" fn hooked_create_swapchain_for_core_window(
    this: *mut c_void,
    p_device: *mut c_void,
    p_window: *mut c_void,
    p_desc: *const DXGI_SWAP_CHAIN_DESC1,
    p_restrict: *mut c_void,
    pp_swapchain: *mut *mut c_void,
) -> HRESULT {
    if this.is_null() {
        return HRESULT(-2147467261i32);
    }
    let vt_key = unsafe { *(this as *const usize) };
    let orig_ptr = vtable_hooks()
        .lock()
        .ok()
        .and_then(|h| h.factory_create_sc_core.get(&vt_key).copied())
        .unwrap_or(0);
    if orig_ptr == 0
        || orig_ptr == hooked_create_swapchain_for_core_window as *const () as usize
        || addr_in_self_module(orig_ptr)
    {
        return HRESULT(-2147467259i32);
    }
    let desc_bc = proxy_safe_read::<DXGI_SWAP_CHAIN_DESC1>(p_desc as usize)
        .map_or(0, |d| d.BufferCount);
    let call_tag = create_sc_vtable_call_tag(
        p_device as usize,
        p_window as usize,
        p_desc as usize,
        desc_bc,
        pp_swapchain as usize,
    );
    let Some(_vt_guard) = VtableCallGuard::try_enter(
        DxgiVtableHookKind::CreateSwapChainForCoreWindow,
        this as usize,
        orig_ptr,
        call_tag,
    ) else {
        return HRESULT(-2147467259i32);
    };
    let orig: CreateSwapChainForCoreWindowFn = unsafe { std::mem::transmute(orig_ptr) };

    let (was_in, hr) = {
        let (was_in, _in_guard) = TlsBoolGuard::enter(&IN_CREATE_SC);
        let hr = unsafe { orig(this, p_device, p_window, p_desc, p_restrict, pp_swapchain) };
        (was_in, hr)
    };

    if !was_in && hr.is_ok() && !pp_swapchain.is_null() {
        let sc = unsafe { *pp_swapchain };
        if !sc.is_null() && !p_device.is_null() {
            try_register_dx12_swapchain(sc, p_device, std::ptr::null_mut());
        }
    }
    hr
}

unsafe extern "system" fn hooked_create_swapchain_for_composition(
    this: *mut c_void,
    p_device: *mut c_void,
    p_desc: *const DXGI_SWAP_CHAIN_DESC1,
    p_restrict: *mut c_void,
    pp_swapchain: *mut *mut c_void,
) -> HRESULT {
    if this.is_null() {
        return HRESULT(-2147467261i32);
    }
    let vt_key = unsafe { *(this as *const usize) };
    let orig_ptr = vtable_hooks()
        .lock()
        .ok()
        .and_then(|h| h.factory_create_sc_comp.get(&vt_key).copied())
        .unwrap_or(0);
    if orig_ptr == 0
        || orig_ptr == hooked_create_swapchain_for_composition as *const () as usize
        || addr_in_self_module(orig_ptr)
    {
        return HRESULT(-2147467259i32);
    }
    let desc_bc = proxy_safe_read::<DXGI_SWAP_CHAIN_DESC1>(p_desc as usize)
        .map_or(0, |d| d.BufferCount);
    let call_tag = create_sc_vtable_call_tag(
        p_device as usize,
        0,
        p_desc as usize,
        desc_bc,
        pp_swapchain as usize,
    );
    let Some(_vt_guard) = VtableCallGuard::try_enter(
        DxgiVtableHookKind::CreateSwapChainForComposition,
        this as usize,
        orig_ptr,
        call_tag,
    ) else {
        return HRESULT(-2147467259i32);
    };
    let orig: CreateSwapChainForCompositionFn = unsafe { std::mem::transmute(orig_ptr) };

    let (was_in, hr) = {
        let (was_in, _in_guard) = TlsBoolGuard::enter(&IN_CREATE_SC);
        let hr = unsafe { orig(this, p_device, p_desc, p_restrict, pp_swapchain) };
        (was_in, hr)
    };

    if !was_in && hr.is_ok() && !pp_swapchain.is_null() {
        let sc = unsafe { *pp_swapchain };
        if !sc.is_null() && !p_device.is_null() {
            try_register_dx12_swapchain(sc, p_device, std::ptr::null_mut());
        }
    }
    hr
}

// ---------------------------------------------------------------------------
// Per-SwapChain DX12 Overlay Context
// ---------------------------------------------------------------------------

struct SwapChainOverlayCtx {
    hwnd: usize,
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    adapter3: Option<IDXGIAdapter3>,
    allocs: [ID3D12CommandAllocator; NUM_ALLOCS],
    alloc_fence: [u64; NUM_ALLOCS],
    cmd_list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    fence_val: u64,
    fence_event: HANDLE,
    frame_idx: usize,
    has_dirty_cmd_objs: bool,
    fps_last_time: Instant,
    fps_frames: u32,
    mem_last_time: Instant,
    /// Monotonic ms timestamp (`proxy_monotonic_ms()`) when this context's exact registered
    /// swapchain pointer last presented (`0` = never presented directly yet).
    last_exact_present_ms: u64,
}

// SAFETY: Access is serialized through `SWAPCHAINS` mutex on the host render thread.
unsafe impl Send for SwapChainOverlayCtx {}

impl Drop for SwapChainOverlayCtx {
    fn drop(&mut self) {
        let _ = self.wait_idle();
        if !self.fence_event.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.fence_event.0);
            }
        }
    }
}

const FENCE_WAIT_TIMEOUT_MS: u32 = 2000;
static DIAG_FENCE_TIMEOUT_LOGGED: AtomicBool = AtomicBool::new(false);

/// Pure fence-retirement predicate: returns `true` strictly when the GPU has genuinely retired
/// `target` (`completed != u64::MAX` and `completed >= target`). Returns `false` on both
/// still-in-flight work (`completed < target`) and `DXGI_ERROR_DEVICE_REMOVED` (`u64::MAX`).
#[inline]
const fn fence_value_genuinely_retired(completed: u64, target: u64) -> bool {
    target == 0 || (completed != u64::MAX && completed >= target)
}

impl SwapChainOverlayCtx {
    /// Waits up to `FENCE_WAIT_TIMEOUT_MS` for `target` to retire on the GPU.
    ///
    /// Returns `true` ONLY when `fence.GetCompletedValue()` confirms `target` actually retired
    /// (and the device is not removed). Always resets `self.fence_event` BEFORE calling
    /// `SetEventOnCompletion` and re-verifies `GetCompletedValue()` after every wake so a late
    /// signal from an earlier timed-out wait can NEVER cause `CommandAllocator::Reset()` on an
    /// in-flight GPU allocator (`0xC0000374` driver heap corruption)!
    fn wait_for(&self, target: u64) -> bool {
        if target == 0 {
            return true;
        }
        unsafe {
            let completed = self.fence.GetCompletedValue();
            if completed == u64::MAX {
                return false;
            }
            if completed >= target {
                return true;
            }
            let _ = ResetEvent(self.fence_event.0);
            if self.fence.SetEventOnCompletion(target, self.fence_event).is_err() {
                let now = self.fence.GetCompletedValue();
                return fence_value_genuinely_retired(now, target);
            }
            let deadline = Instant::now() + Duration::from_millis(u64::from(FENCE_WAIT_TIMEOUT_MS));
            loop {
                let cur = self.fence.GetCompletedValue();
                if cur == u64::MAX {
                    return false;
                }
                if cur >= target {
                    return true;
                }
                let rem_ms = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis()
                    .min(u128::from(FENCE_WAIT_TIMEOUT_MS)) as u32;
                if rem_ms == 0 {
                    if !DIAG_FENCE_TIMEOUT_LOGGED.swap(true, Ordering::Relaxed) {
                        proxy_log(&format!(
                            "[KARMA DX12] WARNING: GPU fence wait timed out after {} ms (target={target}, completed={cur}); skipping allocator reset.",
                            FENCE_WAIT_TIMEOUT_MS,
                        ));
                    }
                    return false;
                }
                const WAIT_TIMEOUT: u32 = 0x0000_0102;
                let wr = WaitForSingleObject(self.fence_event.0, rem_ms);
                let after = self.fence.GetCompletedValue();
                if after == u64::MAX {
                    return false;
                }
                if after >= target {
                    return true;
                }
                if wr == WAIT_TIMEOUT {
                    if !DIAG_FENCE_TIMEOUT_LOGGED.swap(true, Ordering::Relaxed) {
                        proxy_log(&format!(
                            "[KARMA DX12] WARNING: GPU fence wait timed out after {} ms (target={target}, completed={after}); skipping allocator reset.",
                            FENCE_WAIT_TIMEOUT_MS,
                        ));
                    }
                    return false;
                }
            }
        }
    }

    fn wait_idle(&self) -> bool {
        self.wait_for(self.fence_val)
    }

    /// Returns `true` when this context's overlay work has either genuinely retired or the
    /// D3D12 device is already removed (`u64::MAX`), meaning cached resources may safely be dropped.
    fn is_retired_or_removed(&self) -> bool {
        self.fence_val == 0 || {
            let done = unsafe { self.fence.GetCompletedValue() };
            done == u64::MAX || done >= self.fence_val
        }
    }

    /// Resets ALL `NUM_ALLOCS` retired command allocators AND rebinds/closes `self.cmd_list`
    /// against clean `allocs[0]` right after GPU retirement so ZERO internal D3D12 driver/runtime
    /// references to old swapchain backbuffers remain alive across `IDXGISwapChain::ResizeBuffers*`
    /// or frame-gen buffer expansions (`GH #98`: e.g. `3 -> 10` native buffers for XeFG / FSR3).
    fn reset_command_objects_after_idle(&mut self) {
        for (i, alloc) in self.allocs.iter().enumerate() {
            if unsafe { alloc.Reset() }.is_ok() {
                self.alloc_fence[i] = 0;
            }
        }
        if unsafe { self.cmd_list.Reset(&self.allocs[0], None) }.is_ok() {
            let _ = unsafe { self.cmd_list.Close() };
        }
        self.has_dirty_cmd_objs = false;
    }

    /// Non-blocking scrub of previously retired allocator ring slots (`i != active_slot`) during
    /// active overlay frames so stale driver references to older swapchain backbuffers are released
    /// as soon as their GPU fence completes.
    fn reset_retired_other_allocs(&mut self, active_slot: usize) {
        let completed = unsafe { self.fence.GetCompletedValue() };
        if completed == u64::MAX {
            return;
        }
        for i in 0..NUM_ALLOCS {
            if i == active_slot {
                continue;
            }
            let target = self.alloc_fence[i];
            if target != 0 && completed >= target && unsafe { self.allocs[i].Reset() }.is_ok() {
                self.alloc_fence[i] = 0;
            }
        }
    }
}

#[allow(dead_code)]
fn teardown_all_swapchains_on_detach() {
    LAST_NONWORKER_PRESENT_MS.store(0, Ordering::Release);
    LAST_NONWORKER_PRESENT_TID.store(0, Ordering::Relaxed);
    PRIMARY_EXACT_SC_PTR.store(0, Ordering::Release);
    PRIMARY_EXACT_SC_CANON.store(0, Ordering::Release);
    PRIMARY_EXACT_SC_MS.store(0, Ordering::Release);
    LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
    unhook_execute_command_lists_if_unchanged();
    clear_late_captured_queues();
    let Some(lock) = SWAPCHAINS.get() else {
        return;
    };
    let drained: Vec<SwapChainOverlayCtx> = if let Ok(mut reg) = lock.lock() {
        reg.aliases.clear();
        reg.wrapped_aliases.clear();
        reg.fps_primary_ctx = 0;
        reg.fps_primary_sc = 0;
        reg.fps_primary_tid = 0;
        reg.fps_primary_last_ms = 0;
        reg.ctxs.drain().map(|(_, ctx)| ctx).collect()
    } else {
        return;
    };
    let mut dev_ptrs: Vec<usize> = Vec::with_capacity(drained.len());
    for ctx in drained {
        let dev_ptr = ctx.device.as_raw() as usize;
        if !dev_ptrs.contains(&dev_ptr) {
            dev_ptrs.push(dev_ptr);
        }
        drop(ctx); // Calls `wait_idle()` and closes `fence_event` HANDLE cleanly.
    }
    for dev_ptr in dev_ptrs {
        karma_dx12::gpu::release_device_resources(dev_ptr);
        karma_dx12::d3d12_quad::release_device_resources(dev_ptr);
    }
}

/// Lock-free exact-swapchain heartbeat so closed-menu fast-path presents keep `last_exact_present`
/// fresh without touching the `SWAPCHAINS` mutex (`GH #106`).
static PRIMARY_EXACT_SC_PTR: AtomicUsize = AtomicUsize::new(0);
static PRIMARY_EXACT_SC_CANON: AtomicUsize = AtomicUsize::new(0);
static PRIMARY_EXACT_SC_MS: AtomicU64 = AtomicU64::new(0);

const DXGI_USAGE_READ_ONLY_BIT: u32 = 0x100;

/// Pure guard (`GH #106` Guard A): allow D3D12 device-identity swapchain fallback ONLY when:
/// 1. Both swapchains report the exact same non-null `HWND` (never adopt composition/offscreen
///    or cross-window swapchains), AND
/// 2. The context's exact registered swapchain has NEVER presented directly (`None`).
///    Once a registered primary swapchain has presented directly even once (`Some(_)`), it is
///    provably not hidden behind a COM interposer wrapper — adopting a second swapchain after a
///    menu-open frame stall submits overlay work on the wrong queue and triggers `0x887A0004`
///    (`DXGI_ERROR_DEVICE_REMOVED`) on multi-swapchain / Streamline runners.
#[inline]
const fn allow_wrapped_sc_device_fallback(
    sc_hwnd: usize,
    ctx_hwnd: usize,
    exact_present_age_ms: Option<u64>,
) -> bool {
    if sc_hwnd == 0 || ctx_hwnd == 0 || sc_hwnd != ctx_hwnd {
        return false;
    }
    exact_present_age_ms.is_none()
}

/// Pure guard (`GH #106` Guard B): verify a swapchain backbuffer is genuinely writable as a
/// D3D12 render target before issuing barriers or RTV draws (`0x887A002B` read-only shared
/// resource protection).
#[inline]
const fn is_backbuffer_writable_rt(buffer_usage: u32, res_flags: i32) -> bool {
    let has_rto = (buffer_usage & DXGI_USAGE_RENDER_TARGET_OUTPUT.0) != 0;
    let is_ro = (buffer_usage & DXGI_USAGE_READ_ONLY_BIT) != 0;
    let allows_rt = (res_flags & D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET.0) != 0;
    has_rto && !is_ro && allows_rt
}

#[derive(Default)]
struct SwapChainRegistry {
    ctxs: HashMap<usize, SwapChainOverlayCtx>,
    /// Fast alias map from any interface pointer (`IDXGISwapChain*` / `IDXGISwapChain3*`)
    /// to its canonical COM `IUnknown` identity key in `ctxs`.
    aliases: HashMap<usize, usize>,
    /// Subset of `aliases` keys that were adopted via D3D12 device-identity fallback rather than
    /// direct COM registration (so wrapped aliases never refresh `last_exact_present_ms`).
    wrapped_aliases: HashSet<usize>,
    /// Active primary `(ctx_key, sc_ptr, tid, last_ms)` owning FPS frame-timing so wrapped/FG
    /// outer + inner swapchains (or secondary presenter threads) never double-count FPS (`GH #130`).
    fps_primary_ctx: usize,
    fps_primary_sc: usize,
    fps_primary_tid: u32,
    fps_primary_last_ms: u64,
}

impl SwapChainRegistry {
    fn effective_exact_present_ms(&self, canon: usize, ctx: &SwapChainOverlayCtx) -> u64 {
        let mut ts = ctx.last_exact_present_ms;
        if PRIMARY_EXACT_SC_CANON.load(Ordering::Acquire) == canon {
            ts = ts.max(PRIMARY_EXACT_SC_MS.load(Ordering::Acquire));
        }
        ts
    }

    fn resolve_key(&mut self, sc_raw: *mut c_void) -> Option<usize> {
        if self.ctxs.is_empty() || sc_raw.is_null() {
            return None;
        }
        let ptr = sc_raw as usize;
        let now_ms = proxy_monotonic_ms();
        if let Some(ctx) = self.ctxs.get_mut(&ptr) {
            ctx.last_exact_present_ms = now_ms;
            return Some(ptr);
        }
        if let Some(&canon) = self.aliases.get(&ptr) {
            if let Some(ctx) = self.ctxs.get_mut(&canon) {
                if !self.wrapped_aliases.contains(&ptr) {
                    ctx.last_exact_present_ms = now_ms;
                }
                return Some(canon);
            }
        }
        let unk = unsafe { IUnknown::from_raw_borrowed(&sc_raw) }?;
        let canon = unk.cast::<IUnknown>().ok()?.as_raw() as usize;
        if let Some(ctx) = self.ctxs.get_mut(&canon) {
            ctx.last_exact_present_ms = now_ms;
            self.aliases.insert(ptr, canon);
            self.wrapped_aliases.remove(&ptr);
            return Some(canon);
        }
        // Fallback for COM interposer / frame-gen wrapped swapchains (e.g. Streamline / MFG / FSR3 /
        // OptiScaler) whose `IUnknown` identity differs from the inner swapchain (`GH #106`):
        // ONLY adopt when the candidate shares the exact same non-null `HWND` AND the registered
        // swapchain's exact pointer has gone quiet (>= 1000 ms) or never presented directly.
        if !self.ctxs.is_empty()
            && let Ok(sc3) = unk.cast::<IDXGISwapChain3>()
            && let Ok(sc_dev) = unsafe { sc3.GetDevice::<ID3D12Device>() }
        {
            let sc_dev_nat = try_unwrap_streamline_iface(&sc_dev);
            let sc_dev_id = sc_dev_nat
                .as_ref()
                .unwrap_or(&sc_dev)
                .cast::<IUnknown>()
                .ok()
                .map_or(0usize, |u| u.as_raw() as usize);
            if sc_dev_id != 0 {
                let sc_hwnd = sc3
                    .cast::<IDXGISwapChain1>()
                    .ok()
                    .and_then(|s1| unsafe { s1.GetHwnd().ok() })
                    .map_or(0usize, |h| h.0 as usize);
                let mut matched_key: Option<usize> = None;
                for (&k, ctx) in &self.ctxs {
                    let ctx_dev_nat = try_unwrap_streamline_iface(&ctx.device);
                    let ctx_dev_id = ctx_dev_nat
                        .as_ref()
                        .unwrap_or(&ctx.device)
                        .cast::<IUnknown>()
                        .ok()
                        .map_or(0usize, |u| u.as_raw() as usize);
                    if ctx_dev_id == sc_dev_id {
                        let last_ms = self.effective_exact_present_ms(k, ctx);
                        let age_ms = (last_ms != 0).then(|| now_ms.saturating_sub(last_ms));
                        if allow_wrapped_sc_device_fallback(sc_hwnd, ctx.hwnd, age_ms) {
                            matched_key = Some(k);
                            break;
                        }
                    }
                }
                if let Some(key) = matched_key {
                    self.aliases.insert(ptr, key);
                    self.wrapped_aliases.insert(ptr);
                    if !WRAPPED_SC_LOGGED.swap(true, Ordering::Relaxed) {
                        proxy_log("[KARMA DX12] Matched wrapped IDXGISwapChain3 via D3D12 device identity.");
                    }
                    return Some(key);
                }
            }
        }
        None
    }
}

static SWAPCHAINS: OnceLock<Mutex<SwapChainRegistry>> = OnceLock::new();

fn swapchains() -> &'static Mutex<SwapChainRegistry> {
    SWAPCHAINS.get_or_init(|| Mutex::new(SwapChainRegistry::default()))
}

fn query_adapter3_for_device(device: &ID3D12Device) -> Option<IDXGIAdapter3> {
    // Always query `System32\dxgi.dll!CreateDXGIFactory1` directly (never through `dxgi_chain.dll`,
    // `dxgi_orig.dll`, or Streamline/upscaler interposers) so VRAM telemetry polling never creates
    // an extra factory inside a third-party upscaler/overlay chain!
    let sys_fn = SYS_CREATE_FACTORY1.load(Ordering::Acquire);
    let create_fn = if sys_fn != 0 {
        sys_fn
    } else {
        FN_CREATE_FACTORY1.load(Ordering::Acquire)
    };
    if create_fn == 0 {
        return None;
    }
    let f: CreateDxgiFactoryFn = unsafe { std::mem::transmute(create_fn) };
    let mut raw: *mut c_void = std::ptr::null_mut();
    let hr = unsafe { f(&IDXGIFactory4::IID, &mut raw) };
    if hr.is_err() || raw.is_null() {
        return None;
    }
    let fac4: IDXGIFactory4 = unsafe { IDXGIFactory4::from_raw(raw) };
    let luid = unsafe { device.GetAdapterLuid() };
    unsafe { fac4.EnumAdapterByLuid::<IDXGIAdapter3>(luid).ok() }
}

fn query_process_ram_mb() -> u32 {
    let mut pmc = PROCESS_MEMORY_COUNTERS::default();
    let sz = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, sz) != 0 };
    if ok {
        (pmc.WorkingSetSize / (1024 * 1024)) as u32
    } else {
        0
    }
}

static PROXY_LOG_INIT: Once = Once::new();
static FIRST_PRESENT_LOGGED: AtomicBool = AtomicBool::new(false);
static NON_DX12_LOGGED: AtomicBool = AtomicBool::new(false);
static NON_DIRECT_LOGGED: AtomicBool = AtomicBool::new(false);
static PROBE_SC_SKIPPED_LOGGED: AtomicBool = AtomicBool::new(false);

/// Detects tiny hidden throwaway DX12 probe swapchains (e.g. `1x1`, `8x8`, `64x64`, `100x100`
/// hidden windows created by third-party DX12 overlay/hook libraries solely to read COM vtable
/// slots and immediately destroyed) so KARMA never leaks strong `ID3D12Device` / queue refs,
/// subclasses temporary probe HWNDs, or perturbs vtable discovery. Real hidden test/startup
/// swapchains (`>= 129 px`, e.g. 640x360 or 1280x720) and all visible windows attach normally.
#[inline]
fn is_hidden_probe_swapchain(width: u32, height: u32, hwnd_visible: bool) -> bool {
    !hwnd_visible && width > 0 && height > 0 && width <= 128 && height <= 128
}
static WRAPPED_SC_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_RESOLVE_MISS_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_GETBUF_ERR_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_RESET_ERR_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_CLOSE_ERR_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_OVERLAY_FAIL_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_FIRST_DRAW_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_FIRST_MENU_OPEN_DRAW_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_OPEN_KEY_SEEN_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_SL_UNWRAP_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_SL_BACK_UNWRAP_LOGGED: AtomicBool = AtomicBool::new(false);
static DIAG_READONLY_BACKBUF_LOGGED: AtomicBool = AtomicBool::new(false);
/// Frame counter when the overlay first became idle (`!want_overlay`); once idle for
/// `OVERLAY_IDLE_RECLAIM_FRAMES` (~5-10s) and GPU fences have retired non-blocking, we drop
/// `GpuSurface` (~25 MB VRAM) back to `0.0 MB` while keeping compiled `d3d12_quad` PSOs warm!
static OVERLAY_IDLE_SINCE_FRAME: AtomicU64 = AtomicU64::new(0);
static POSTFX_IDLE_SINCE_FRAME: AtomicU64 = AtomicU64::new(0);
/// Lock-free flag indicating at least one `SwapChainOverlayCtx` still holds un-reset recorded
/// command allocators / command list referencing a swapchain backbuffer; cleared non-blocking
/// within ~1 frame after overlay/toast draws stop so steady-state closed frames stay 0.00 ms
/// with ZERO held backbuffer refs (`GH #98`).
static HAS_DIRTY_CMD_OBJS: AtomicBool = AtomicBool::new(false);
const OVERLAY_IDLE_RECLAIM_FRAMES: u64 = 300;

/// Official NVIDIA Streamline proxy base interface IID (`{ADEC44E2-61F0-45C3-AD9F-1B37379284FF}`).
/// Standard COM `QueryInterface` returns the underlying native interface with a proper `+1` COM
/// reference count, immediately adopted into an owned RAII `IUnknown` so `Release()` ALWAYS balances
/// cleanly on drop (zero backbuffer COM leaks across `Present` & `ResizeBuffers`!).
const IID_STREAMLINE_BASE: GUID = GUID::from_u128(0xadec44e2_61f0_45c3_ad9f_1b37379284ff);

fn try_unwrap_streamline_iface<T: Interface>(obj: &T) -> Option<T> {
    let mut native: *mut c_void = std::ptr::null_mut();
    // SAFETY: Standard COM `IUnknown::QueryInterface` for Streamline's documented proxy-base IID.
    // On `S_OK`, `native` carries an owned `+1` COM reference adopted via `IUnknown::from_raw`.
    let hr = unsafe { obj.query(&IID_STREAMLINE_BASE, &mut native) };
    if hr.is_ok() && !native.is_null() {
        let owned_unk = unsafe { IUnknown::from_raw(native) };
        if native != obj.as_raw() {
            return owned_unk.cast::<T>().ok();
        }
    }
    None
}

fn detect_loaded_graphics_layers() -> String {
    let mut found: Vec<String> = Vec::new();
    for (dll, label) in [
        (b"sl.interposer.dll\0".as_slice(), "Streamline"),
        (b"sl.dlss_g.dll\0".as_slice(), "SL-DLSSG"),
        (b"nvngx_dlssg.dll\0".as_slice(), "NVNGX-DLSSG"),
        (b"dlssg_to_fsr3_amd_is_better.dll\0".as_slice(), "DLSSG-to-FSR3"),
        (b"SpecialK64.dll\0".as_slice(), "SpecialK"),
        (b"amd_fidelityfx_framegeneration_dx12.dll\0".as_slice(), "FSR3-FG"),
        (b"libxess_fg.dll\0".as_slice(), "XeFG"),
        (b"libxess.dll\0".as_slice(), "XeSS"),
        (b"D3D12Core.dll\0".as_slice(), "D3D12Agility"),
        (b"vulkan-1.dll\0".as_slice(), "Vulkan"),
    ] {
        let h = unsafe { GetModuleHandleA(dll.as_ptr()) };
        if !h.is_null() {
            found.push(label.to_owned());
        }
    }
    if let Some(opti_mod) = find_loaded_optiscaler_module() {
        found.push(format!("OptiScaler({opti_mod})"));
    }
    if let Some(wine_ver) = detect_wine_version() {
        if wine_ver != "unknown" {
            found.push(format!("Wine({wine_ver})"));
        } else {
            found.push("Wine".to_owned());
        }
    }
    if found.is_empty() {
        "none".to_owned()
    } else {
        found.join(",")
    }
}

// Lock-free one-shot controller detection telemetry flushed on the Present thread (0 file I/O
// on hot input threads, 1 Relaxed load steady-state overhead).
const PROXY_CTRL_DS_BT_31: u32 = 1 << 8;
const PROXY_CTRL_DS_BT_01: u32 = 1 << 9;
const PROXY_CTRL_DS_USB_01: u32 = 1 << 10;
const PROXY_CTRL_DS4_BT_11: u32 = 1 << 11;
const PROXY_CTRL_DS4_01: u32 = 1 << 12;
const PROXY_CTRL_XINPUT_HOST: u32 = 1 << 13;
const PROXY_CTRL_SDL_HOST: u32 = 1 << 14;
static PROXY_DETECTED_CTRL_BITS: AtomicU32 = AtomicU32::new(0);
static PROXY_LOGGED_CTRL_BITS: AtomicU32 = AtomicU32::new(0);

#[inline]
fn note_proxy_controller_detected(bit: u32) {
    if bit != 0 && (PROXY_DETECTED_CTRL_BITS.load(Ordering::Relaxed) & bit) == 0 {
        PROXY_DETECTED_CTRL_BITS.fetch_or(bit, Ordering::Relaxed);
    }
}

fn format_detected_controller_label(bit: u32) -> Option<&'static str> {
    match bit {
        PROXY_CTRL_DS_BT_31 => Some("PlayStation DualSense (HID Bluetooth 0x31)"),
        PROXY_CTRL_DS_BT_01 => Some("PlayStation DualSense (HID Bluetooth 0x01)"),
        PROXY_CTRL_DS_USB_01 => Some("PlayStation DualSense (HID USB 0x01)"),
        PROXY_CTRL_DS4_BT_11 => Some("PlayStation DualShock 4 (HID Bluetooth 0x11)"),
        PROXY_CTRL_DS4_01 => Some("PlayStation DualShock 4 (HID 0x01)"),
        PROXY_CTRL_XINPUT_HOST => Some("XInput Gamepad (Host IAT)"),
        PROXY_CTRL_SDL_HOST => Some("SDL Gamepad (Host IAT)"),
        b if b == karma_dx12::CTRL_DETECT_XINPUT_DIRECT => Some("XInput Gamepad (Direct)"),
        b if b == karma_dx12::CTRL_DETECT_WINMM_PS => Some("PlayStation Gamepad (WinMM)"),
        b if b == karma_dx12::CTRL_DETECT_WINMM_GENERIC => Some("Generic Gamepad (WinMM)"),
        _ => None,
    }
}

fn flush_detected_controller_logs() {
    let combined = PROXY_DETECTED_CTRL_BITS.load(Ordering::Relaxed)
        | (karma_dx12::detected_controller_bits()
            & (karma_dx12::CTRL_DETECT_XINPUT_DIRECT
                | karma_dx12::CTRL_DETECT_WINMM_PS
                | karma_dx12::CTRL_DETECT_WINMM_GENERIC));
    let logged = PROXY_LOGGED_CTRL_BITS.load(Ordering::Relaxed);
    let pending = combined & !logged;
    if pending == 0 {
        return;
    }
    let prev = PROXY_LOGGED_CTRL_BITS.fetch_or(pending, Ordering::AcqRel);
    let newly = pending & !prev;
    if newly == 0 {
        return;
    }
    for shift in 0..32u32 {
        let bit = 1u32 << shift;
        if (newly & bit) != 0
            && let Some(label) = format_detected_controller_label(bit)
        {
            proxy_log(&format!("[KARMA DX12] Controller detected: {label}"));
        }
    }
}

/// Resolves the `karmaStuff` directory across both drop-in `dxgi.dll` and `mods\` / injector
/// layouts:
/// 1. `<dll_dir>\karmaStuff` if it already exists,
/// 2. `<dll_dir>\..\karmaStuff` if `<dll_dir>` ends with `mods` (case-insensitive) and that
///    parent `karmaStuff` directory exists,
/// 3. `<exe_dir>\karmaStuff` if it exists,
/// 4. `<exe_dir>\..\karmaStuff` if it exists,
/// 5. Default fallback to `<dll_dir>\karmaStuff` (preserving drop-in behavior).
fn resolve_proxy_stuff_dir_candidates(dll_dir: Option<&Path>, exe_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = dll_dir {
        let direct = dir.join("karmaStuff");
        if direct.is_dir() {
            return direct;
        }
        let is_nested_plugin_dir = dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| {
                n.eq_ignore_ascii_case("mods") || n.eq_ignore_ascii_case("plugins")
            });
        if is_nested_plugin_dir
            && let Some(parent) = dir.parent()
        {
            let parent_stuff = parent.join("karmaStuff");
            if parent_stuff.is_dir() {
                return parent_stuff;
            }
        }
    }
    if let Some(edir) = exe_dir {
        let exe_stuff = edir.join("karmaStuff");
        if exe_stuff.is_dir() {
            return exe_stuff;
        }
        if let Some(eparent) = edir.parent() {
            let eparent_stuff = eparent.join("karmaStuff");
            if eparent_stuff.is_dir() {
                return eparent_stuff;
            }
        }
    }
    dll_dir
        .or(exe_dir)
        .map(|d| d.join("karmaStuff"))
        .unwrap_or_else(|| PathBuf::from("karmaStuff"))
}

fn current_exe_dir() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let n = unsafe {
        GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) as usize
    };
    if n > 0 && n < buf.len() {
        PathBuf::from(String::from_utf16_lossy(&buf[..n]))
            .parent()
            .map(|p| p.to_path_buf())
    } else {
        None
    }
}

fn proxy_stuff_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("KARMA_DX12_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(data) = std::env::var_os("KARMA_DX12_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(data).join("karmaStuff");
    }
    let Some(dll_dir) = ensure_dll_dir() else {
        return karma_dx12::config::resolve_stuff_dir();
    };
    let exe_dir = current_exe_dir();
    resolve_proxy_stuff_dir_candidates(Some(dll_dir.as_path()), exe_dir.as_deref())
}

static EARLY_CTRL_CFG_INIT: Once = Once::new();
static EARLY_CTRL_CFG_READY: AtomicBool = AtomicBool::new(false);
static EARLY_CTRL_SUPPORT: AtomicBool = AtomicBool::new(true);
static EARLY_CTRL_SCAN_STARTED: AtomicBool = AtomicBool::new(false);

/// Lightweight, zero-dependency parser extracting `[controls] controller_support` (or `[settings]` /
/// top-level fallback) from `karmaConfig.ini` BEFORE installing any controller/HID IAT hooks (`#60`).
/// Returns `None` when the key is absent (caller defaults to `true`).
fn parse_controller_support_from_ini(raw: &str) -> Option<bool> {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut section = String::new();
    let mut found: Option<bool> = None;
    for raw_line in text.lines() {
        let mut line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[')
            && let Some(end) = line.find(']')
        {
            section = line[1..end].trim().to_ascii_lowercase();
            continue;
        }
        if let Some(pos) = line.find([';', '#']) {
            line = line[..pos].trim();
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        if key == "controller_support"
            && matches!(section.as_str(), "" | "controls" | "settings")
        {
            let val = v.trim();
            if val.eq_ignore_ascii_case("false")
                || val == "0"
                || val.eq_ignore_ascii_case("no")
                || val.eq_ignore_ascii_case("off")
            {
                found = Some(false);
            } else if val.eq_ignore_ascii_case("true")
                || val == "1"
                || val.eq_ignore_ascii_case("yes")
                || val.eq_ignore_ascii_case("on")
            {
                found = Some(true);
            }
        }
    }
    found
}

fn read_controller_support_from_dir(stuff_dir: &Path) -> bool {
    let ini = stuff_dir.join("karmaConfig.ini");
    let Ok(raw) = std::fs::read_to_string(&ini) else {
        return true;
    };
    parse_controller_support_from_ini(&raw).unwrap_or(true)
}

/// Initializes `controller_support` cleanly OUTSIDE `DllMain` (`#60`) so Keyboard-Only Mode
/// (`controller_support = false` in `karmaConfig.ini` or `KARMA_DX12_CONTROLLER_SUPPORT=0`)
/// skips installing ALL XInput/HID/CreateFileW/ReadFile/CloseHandle controller hooks.
fn early_init_controller_support_config_once() -> bool {
    EARLY_CTRL_CFG_INIT.call_once(|| {
        let saved_err = unsafe { GetLastError() };
        let env_override = std::env::var("KARMA_DX12_CONTROLLER_SUPPORT").ok().and_then(|v| {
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
        });
        let on = env_override.unwrap_or_else(|| read_controller_support_from_dir(&proxy_stuff_dir()));
        EARLY_CTRL_SUPPORT.store(on, Ordering::Release);
        EARLY_CTRL_CFG_READY.store(true, Ordering::Release);
        karma_dx12::config::set_controller_support_enabled(on);
        unsafe {
            SetLastError(saved_err);
        }
    });
    EARLY_CTRL_SUPPORT.load(Ordering::Acquire)
}

/// Lock-free, loader-lock-safe check: true ONLY after `karmaConfig.ini` has been read outside
/// `DllMain` AND controller support is enabled. Used by kernel32 file/handle dynamic hook arms.
#[inline]
fn is_early_ctrl_hooks_ready_and_enabled() -> bool {
    EARLY_CTRL_CFG_READY.load(Ordering::Acquire)
        && EARLY_CTRL_SUPPORT.load(Ordering::Acquire)
        && karma_dx12::config::controller_support_enabled()
}

/// Ensures `MODULE_PHASE_CTRL` (`XInput`, `Hid*`, `CreateFileW/A`, `ReadFile`, `GetOverlappedResult`,
/// `CloseHandle`, `SDL_*`) installs on the VERY FIRST host Win32 input/message/proc call outside
/// `DllMain` — BEFORE `CreateDXGIFactory*` — so runners that open HID/DualSense handles or spawn
/// controller threads at startup never bypass controller suppression, while preserving `#60`
/// Keyboard-Only Mode (`controller_support = false` -> 0 controller/HID hooks!).
#[inline]
fn ensure_early_ctrl_hooks_installed_outside_dllmain() {
    if EARLY_CTRL_SCAN_STARTED.load(Ordering::Acquire)
        || PROXY_DETACHING.load(Ordering::Acquire)
        || DLL_HMODULE.load(Ordering::Relaxed) == 0
    {
        return;
    }
    if EARLY_CTRL_SCAN_STARTED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let saved_err = unsafe { GetLastError() };
        let ctrl_on = early_init_controller_support_config_once()
            && karma_dx12::config::controller_support_enabled();
        // Keep early hook installation strictly lean (`outside_dllmain = false`, zero
        // `K32EnumProcessModules` stack buffer) so arbitrary host worker threads with small
        // stacks never risk stack exhaustion before `CreateDXGIFactory*`!
        scan_known_input_modules_silent(ctrl_on, false);
        unsafe {
            SetLastError(saved_err);
        }
    }
}

/// Privacy redaction helper for diagnostic log output (`karma_proxy.log`): replaces any
/// Windows user-profile path segment (`\users\<name>\` or `/users/<name>/`, case-insensitive)
/// with `\Users\<user>\` (preserving slash style) so shared bug-report logs never expose the
/// user's Windows account name.
fn redact_user_path_for_log(path: &str) -> String {
    let bytes = path.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    while i < len {
        if i + 7 <= len
            && (bytes[i] == b'\\' || bytes[i] == b'/')
            && bytes[i + 1..i + 6].eq_ignore_ascii_case(b"users")
            && (bytes[i + 6] == b'\\' || bytes[i + 6] == b'/')
        {
            let seg_start = i + 7;
            let mut seg_end = seg_start;
            while seg_end < len
                && !matches!(
                    bytes[seg_end],
                    b'\\' | b'/' | b'=' | b'"' | b'\'' | b'\r' | b'\n'
                )
            {
                seg_end += 1;
            }
            if seg_end < len && bytes[seg_end] == b'=' {
                let mut back = seg_end;
                while back > seg_start && !matches!(bytes[back - 1], b' ' | b'\t') {
                    back -= 1;
                }
                if back > seg_start {
                    seg_end = back - 1;
                }
            }
            if seg_end > seg_start {
                out.push(bytes[i] as char);
                out.push_str("Users");
                out.push(bytes[i + 6] as char);
                out.push_str("<user>");
                i = seg_end;
                continue;
            }
        }
        let ch = path[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

static PROXY_LOG_LOCK: Mutex<()> = Mutex::new(());

fn proxy_log(line: &str) {
    if !karma_dx12::proxy_log_enabled() {
        return;
    }
    let redacted = redact_user_path_for_log(line);
    let _log_guard = PROXY_LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let stuff = proxy_stuff_dir();
    let path = stuff.join("karma_proxy.log");
    let _ = std::fs::create_dir_all(&stuff);
    let mut fresh = false;
    PROXY_LOG_INIT.call_once(|| {
        fresh = true;
    });
    use std::io::Write;
    let file = if fresh {
        std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)
    } else {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
    };
    if let Ok(mut f) = file {
        let _ = writeln!(f, "{redacted}");
        let _ = f.flush();
    }
}

// ---------------------------------------------------------------------------
// Zero-Heap Chained `SetUnhandledExceptionFilter` Fatal-Crash Breadcrumb
// (NEVER a VEH — zero overhead, never intercepts emulator guard/page faults!)
// ---------------------------------------------------------------------------

#[repr(C)]
struct WinExceptionRecord {
    exception_code: u32,
    exception_flags: u32,
    exception_record: *const WinExceptionRecord,
    exception_address: *const c_void,
    number_parameters: u32,
    _pad: u32,
    exception_information: [usize; 15],
}

#[repr(C)]
struct WinExceptionPointers {
    exception_record: *const WinExceptionRecord,
    context_record: *const c_void,
}

type UnhandledExceptionFilterFn =
    unsafe extern "system" fn(*const WinExceptionPointers) -> i32;

const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
const EXCEPTION_ACCESS_VIOLATION: u32 = 0xC000_0005;
const EXCEPTION_IN_PAGE_ERROR: u32 = 0xC000_0006;
const GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT: u32 = 0x0000_0002;
const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x0000_0004;
const FILE_APPEND_DATA: u32 = 0x0004;
const FILE_SHARE_RW: u32 = 0x0001 | 0x0002;
const OPEN_ALWAYS: u32 = 4;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

#[link(name = "kernel32")]
unsafe extern "system" {
    #[link_name = "SetUnhandledExceptionFilter"]
    fn k32_set_unhandled_exception_filter(
        filter: Option<UnhandledExceptionFilterFn>,
    ) -> Option<UnhandledExceptionFilterFn>;
    #[link_name = "GetModuleHandleExW"]
    fn k32_get_module_handle_ex_w(
        dw_flags: u32,
        lp_module_name: *const u16,
        ph_module: *mut *mut c_void,
    ) -> i32;
    #[link_name = "CreateFileW"]
    fn k32_create_file_w(
        lp_file_name: *const u16,
        dw_desired_access: u32,
        dw_share_mode: u32,
        lp_security_attributes: *const c_void,
        dw_creation_disposition: u32,
        dw_flags_and_attributes: u32,
        h_template_file: *mut c_void,
    ) -> *mut c_void;
    #[link_name = "WriteFile"]
    fn k32_write_file(
        h_file: *mut c_void,
        lp_buffer: *const c_void,
        n_number_of_bytes_to_write: u32,
        lp_number_of_bytes_written: *mut u32,
        lp_overlapped: *mut c_void,
    ) -> i32;
    #[link_name = "FlushFileBuffers"]
    fn k32_flush_file_buffers(h_file: *mut c_void) -> i32;
    #[link_name = "FreeLibraryAndExitThread"]
    fn k32_free_library_and_exit_thread(h_lib_module: *mut c_void, dw_exit_code: u32) -> !;
}

static CRASH_FILTER_INSTALLED: Once = Once::new();
static CRASH_FILTER_FIRED: AtomicBool = AtomicBool::new(false);
static PREV_UNHANDLED_FILTER: AtomicUsize = AtomicUsize::new(0);
static CRASH_PROXY_BASE: AtomicUsize = AtomicUsize::new(0);
static CRASH_PROXY_SIZE: AtomicUsize = AtomicUsize::new(0);
static CRASH_TARGET_BASE: AtomicUsize = AtomicUsize::new(0);
static CRASH_TARGET_SIZE: AtomicUsize = AtomicUsize::new(0);
static CRASH_LOG_PATH_W: OnceLock<Vec<u16>> = OnceLock::new();

struct StackBufWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl std::fmt::Write for StackBufWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let rem = self.buf.len().saturating_sub(self.pos);
        let take = s.len().min(rem);
        self.buf[self.pos..self.pos + take].copy_from_slice(&s.as_bytes()[..take]);
        self.pos += take;
        Ok(())
    }
}

/// Zero-heap formatter producing ONE concise fatal-crash breadcrumb line into `buf`.
fn format_crash_breadcrumb_line(
    buf: &mut [u8],
    code: u32,
    rip: usize,
    addr: usize,
    target_base: usize,
    target_size: usize,
    proxy_base: usize,
    proxy_size: usize,
    ext_module: Option<(&str, usize)>,
) -> usize {
    use std::fmt::Write;
    let mut w = StackBufWriter { buf, pos: 0 };
    let _ = write!(w, "[KARMA Crash] exc=0x{code:08X} rip=0x{rip:X} (");
    if target_base != 0
        && target_size != 0
        && rip >= target_base
        && rip < target_base.saturating_add(target_size)
    {
        let _ = write!(w, "target+0x{:X}", rip - target_base);
    } else if proxy_base != 0
        && proxy_size != 0
        && rip >= proxy_base
        && rip < proxy_base.saturating_add(proxy_size)
    {
        let _ = write!(w, "proxy+0x{:X}", rip - proxy_base);
    } else if let Some((name, mod_base)) = ext_module {
        if !name.is_empty() && mod_base != 0 && rip >= mod_base {
            let _ = write!(w, "ext:{name}+0x{:X}", rip - mod_base);
        } else {
            let _ = w.write_str("ext");
        }
    } else {
        let _ = w.write_str("ext");
    }
    let _ = write!(w, ") addr=0x{addr:X}\n");
    w.pos
}

/// Resolves an ASCII module basename & base address for an arbitrary `rip` using only stack buffers.
fn resolve_ext_module_basename<'a>(rip: usize, out: &'a mut [u8; 64]) -> Option<(&'a str, usize)> {
    if rip < 0x10000 {
        return None;
    }
    let mut hmod: *mut c_void = std::ptr::null_mut();
    let ok = unsafe {
        k32_get_module_handle_ex_w(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            rip as *const u16,
            &mut hmod,
        )
    };
    if ok == 0 || hmod.is_null() {
        return None;
    }
    let mut wpath = [0u16; 260];
    let n = unsafe { GetModuleFileNameW(hmod, wpath.as_mut_ptr(), wpath.len() as u32) as usize };
    if n == 0 || n >= wpath.len() {
        return None;
    }
    let mut start = 0usize;
    for (i, &cu) in wpath[..n].iter().enumerate() {
        if cu == b'\\' as u16 || cu == b'/' as u16 {
            start = i + 1;
        }
    }
    let mut len = 0usize;
    for &cu in &wpath[start..n] {
        if len >= out.len() {
            break;
        }
        out[len] = if (0x20..=0x7E).contains(&cu) {
            cu as u8
        } else {
            b'?'
        };
        len += 1;
    }
    let name = std::str::from_utf8(&out[..len]).ok()?;
    Some((name, hmod as usize))
}

unsafe extern "system" fn karma_unhandled_exception_filter(
    ptrs: *const WinExceptionPointers,
) -> i32 {
    if !CRASH_FILTER_FIRED.swap(true, Ordering::AcqRel)
        && karma_dx12::proxy_log_enabled()
        && !ptrs.is_null()
        && let Some(log_path_w) = CRASH_LOG_PATH_W.get()
    {
        let rec_ptr = unsafe { (*ptrs).exception_record };
        if !rec_ptr.is_null() {
            let rec = unsafe { &*rec_ptr };
            let code = rec.exception_code;
            let rip = rec.exception_address as usize;
            let addr = if matches!(code, EXCEPTION_ACCESS_VIOLATION | EXCEPTION_IN_PAGE_ERROR)
                && rec.number_parameters >= 2
            {
                rec.exception_information[1]
            } else {
                0
            };
            let target_base = CRASH_TARGET_BASE.load(Ordering::Acquire);
            let target_size = CRASH_TARGET_SIZE.load(Ordering::Acquire);
            let proxy_base = CRASH_PROXY_BASE.load(Ordering::Acquire);
            let proxy_size = CRASH_PROXY_SIZE.load(Ordering::Acquire);
            let mut ext_name_buf = [0u8; 64];
            let ext_mod = resolve_ext_module_basename(rip, &mut ext_name_buf);

            let mut line_buf = [0u8; 256];
            let len = format_crash_breadcrumb_line(
                &mut line_buf,
                code,
                rip,
                addr,
                target_base,
                target_size,
                proxy_base,
                proxy_size,
                ext_mod,
            );
            if len > 0 {
                let h = unsafe {
                    k32_create_file_w(
                        log_path_w.as_ptr(),
                        FILE_APPEND_DATA,
                        FILE_SHARE_RW,
                        std::ptr::null(),
                        OPEN_ALWAYS,
                        FILE_ATTRIBUTE_NORMAL,
                        std::ptr::null_mut(),
                    )
                };
                if !h.is_null() && (h as isize) != -1 {
                    let mut written = 0u32;
                    unsafe {
                        let _ = k32_write_file(
                            h,
                            line_buf.as_ptr().cast(),
                            len as u32,
                            &mut written,
                            std::ptr::null_mut(),
                        );
                        let _ = k32_flush_file_buffers(h);
                        let _ = CloseHandle(h);
                    }
                }
            }
        }
    }
    let prev = PREV_UNHANDLED_FILTER.load(Ordering::Acquire);
    if prev != 0 {
        let f: UnhandledExceptionFilterFn = unsafe { std::mem::transmute(prev) };
        return unsafe { f(ptrs) };
    }
    EXCEPTION_CONTINUE_SEARCH
}

fn install_crash_breadcrumb_filter() {
    CRASH_FILTER_INSTALLED.call_once(|| {
        let proxy_base = DLL_HMODULE.load(Ordering::Relaxed);
        if proxy_base != 0 {
            CRASH_PROXY_BASE.store(proxy_base, Ordering::Release);
            CRASH_PROXY_SIZE.store(module_image_size(proxy_base), Ordering::Release);
        }
        let log_path = proxy_stuff_dir().join("karma_proxy.log");
        let _ = CRASH_LOG_PATH_W.get_or_init(|| {
            use std::os::windows::ffi::OsStrExt;
            let mut wide: Vec<u16> = log_path.as_os_str().encode_wide().collect();
            wide.push(0);
            wide
        });
        let prev = unsafe {
            k32_set_unhandled_exception_filter(Some(karma_unhandled_exception_filter))
        };
        if let Some(f) = prev {
            let addr = f as *const () as usize;
            if addr != karma_unhandled_exception_filter as *const () as usize {
                PREV_UNHANDLED_FILTER.store(addr, Ordering::Release);
            }
        }
    });
}

fn update_crash_target_range(base: usize) {
    if base != 0 {
        let sz = module_image_size(base);
        CRASH_TARGET_SIZE.store(if sz != 0 { sz } else { 0x1000_0000 }, Ordering::Release);
        CRASH_TARGET_BASE.store(base, Ordering::Release);
    }
}

fn current_exe_name() -> String {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) as usize };
    if n > 0 && n < buf.len() {
        String::from_utf16_lossy(&buf[..n])
    } else {
        "<unknown>".into()
    }
}

fn boot_karma_proxy_once() {
    if is_host_passthrough_mode() {
        return;
    }
    PROXY_BOOTED.call_once(|| {
        pin_self_module_once();
        let dll_dir = ensure_dll_dir().map(PathBuf::as_path);
        let exe_dir = current_exe_dir();
        let stuff_dir = (dll_dir.is_some() || exe_dir.is_some())
            .then(|| resolve_proxy_stuff_dir_candidates(dll_dir, exe_dir.as_deref()));
        let _ = early_init_controller_support_config_once();
        // Arm the fatal-crash breadcrumb filter BEFORE `enable_proxy_mode` spawns background
        // input/scan threads so even an early startup crash captures an immediate breadcrumb.
        install_crash_breadcrumb_filter();
        if !karma_dx12::enable_proxy_mode(stuff_dir) {
            return;
        }
        install_host_input_iat_hooks();
        let open_vk = karma_dx12::open_key_vk();
        let ctrl_on = karma_dx12::config::controller_support_enabled();
        let stuff = karma_dx12::config::resolve_stuff_dir();
        let rvas_init = karma_dx12::trainer::RvaTable::load(&stuff);
        let wine_suffix = format_wine_log_suffix(detect_wine_version());
        let mode_label = proxy_load_mode_label(
            is_version_proxy_mode(),
            is_non_primary_dxgi_mode(),
            is_chained_downstream_dxgi_mode(),
        );
        let chain_label = if is_version_proxy_mode() {
            "System32\\version.dll"
        } else {
            chained_backend_label().unwrap_or("System32\\dxgi.dll")
        };
        proxy_log(&format!(
            "[KARMA DX12] Attached pid={} mode={mode_label} exe={} stuff={} chain={} layers={} open_vk={open_vk} (0x{open_vk:02X}) controller_support={} rvas_loaded={} rvas_count={} rvas_src={} names_total={} names_peds={} plugins_loaded={}{}",
            std::process::id(),
            redact_user_path_for_log(&current_exe_name()),
            redact_user_path_for_log(&stuff.display().to_string()),
            redact_user_path_for_log(chain_label),
            detect_loaded_graphics_layers(),
            if ctrl_on { "true" } else { "false (keyboard-only)" },
            rvas_init.loaded,
            rvas_init.populated_count(),
            if rvas_init.source_label.is_empty() {
                "none".to_owned()
            } else {
                redact_user_path_for_log(&rvas_init.source_label)
            },
            karma_dx12::names::total_count(),
            karma_dx12::names::ped_count(),
            karma_dx12::plugins::loaded_count(),
            wine_suffix,
        ));
        if !ctrl_on {
            proxy_log(
                "[KARMA DX12] controller_support=false (keyboard-only): skipped all XInput/HID/file controller hooks & polling.",
            );
        }
        // Always expose the main executable base read-only for the universal Live Memory Scanner
        // so scanning works immediately on ANY DX12 game (never installs hooks by itself!).
        let main_exe = unsafe { GetModuleHandleW(std::ptr::null()) as usize };
        if main_exe != 0 {
            karma_dx12::set_proxy_scan_base(main_exe);
        }
        // Start a lightweight background thread to auto-detect a matching PE image base when
        // a local `karmaStuff/rvas.json` has `main_tick_callsite` configured.
        // Ramps cleanly 500 ms (5 s) -> 2 s (~55 s) -> 5 s -> 10 s to avoid VAD-lock contention!
        if !BASE_SCAN_STARTED.swap(true, Ordering::Relaxed) {
            let _ = std::thread::Builder::new()
                .name("karma-dx12-base-scan".into())
                .spawn(|| {
                    let stuff = karma_dx12::config::resolve_stuff_dir();
                    let mut rvas = karma_dx12::trainer::RvaTable::load(&stuff);
                    if !rvas.loaded || rvas.main_tick_callsite == 0 {
                        karma_dx12::set_title_attach_scanning(false);
                        proxy_log("[KARMA DX12] Universal DX12 Mode (no active rvas.json hook configured).");
                        maybe_run_proxy_verify(0);
                        return;
                    }
                    karma_dx12::set_title_attach_scanning(true);
                    let mut attempts = 0u32;
                    let mut early_diag_logged = false;
                    let mut verify_ran = false;
                    let mut hook_err_logged = false;
                    loop {
                        if karma_dx12::hook::is_installed() {
                            return;
                        }
                        if attempts > 0 && attempts % 10 == 0 {
                            rvas = karma_dx12::trainer::RvaTable::load(&stuff);
                            if !rvas.loaded || rvas.main_tick_callsite == 0 {
                                karma_dx12::set_title_attach_scanning(false);
                                return;
                            }
                        }
                        if let Some(base) = karma_dx12::auto_detect_title_image_base(&rvas) {
                            update_crash_target_range(base);
                            let res = karma_dx12::set_title_image_base_result(base);
                            if karma_dx12::hook::is_installed() {
                                proxy_log(&format!(
                                    "[KARMA DX12] Matched target PE base=0x{base:X} hook_installed=true status={}",
                                    karma_dx12::title_attach_status(),
                                ));
                                maybe_run_proxy_verify(base);
                                return;
                            }
                            if !hook_err_logged {
                                hook_err_logged = true;
                                proxy_log(&format!(
                                    "[KARMA DX12] Matched target PE base=0x{base:X} hook_installed=false status={} (reason={}); retrying...",
                                    karma_dx12::title_attach_status(),
                                    res.err().unwrap_or("unknown"),
                                ));
                            }
                        }
                        attempts = attempts.saturating_add(1);
                        if attempts == 10 && !early_diag_logged && !hook_err_logged {
                            early_diag_logged = true;
                            if let Some(diag) = karma_dx12::diagnose_title_image_base_mismatch(&rvas) {
                                proxy_log(&format!(
                                    "[KARMA DX12] Target PE callsite mismatch after ~5s ({diag}); continuing 2s scan..."
                                ));
                            } else {
                                proxy_log("[KARMA DX12] Target PE not mapped yet after ~5s; continuing 2s scan...");
                            }
                        }
                        if attempts == 35 && !verify_ran {
                            verify_ran = true;
                            if !hook_err_logged {
                                if let Some(diag) = karma_dx12::diagnose_title_image_base_mismatch(&rvas) {
                                    proxy_log(&format!(
                                        "[KARMA DX12] Target PE callsite mismatch after ~55s ({diag}); continuing 2s scan..."
                                    ));
                                } else {
                                    proxy_log("[KARMA DX12] Target PE not mapped yet after ~55s; continuing 2s scan...");
                                }
                            }
                            maybe_run_proxy_verify(0);
                        }
                        std::thread::sleep(base_scan_backoff_duration(attempts));
                    }
                });
        }
    });
}

/// Optional default-OFF self-check (`KARMA_DX12_PROXY_VERIFY_DIR=<dir>`) that exercises
/// `RB + D-Pad Left` open/close/re-open and captures a GPU-composited PNG backbuffer proof.
fn maybe_run_proxy_verify(base: usize) {
    let Some(dir) = std::env::var_os("KARMA_DX12_PROXY_VERIFY_DIR").filter(|v| !v.is_empty())
    else {
        return;
    };
    let dir = PathBuf::from(dir);
    let _ = std::fs::create_dir_all(&dir);
    // Wait for live 3D gameplay ticks & valid player ped before capturing proof screenshots,
    // unless `KARMA_DX12_PROXY_VERIFY_IMMEDIATE=1` asks for immediate title-screen overlay proof.
    let immediate = std::env::var("KARMA_DX12_PROXY_VERIFY_IMMEDIATE")
        .ok()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    if immediate {
        let dl = Instant::now() + Duration::from_secs(30);
        while Instant::now() < dl && !FIRST_PRESENT_LOGGED.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(150));
        }
        std::thread::sleep(Duration::from_secs(2));
    } else {
        let deadline = Instant::now() + Duration::from_secs(90);
        while Instant::now() < deadline {
            let ticks = karma_dx12::hook::tick_count();
            let stuff = karma_dx12::config::resolve_stuff_dir();
            let rvas = karma_dx12::trainer::RvaTable::load(&stuff);
            let has_ped = base != 0
                && rvas.local_player_ped != 0
                && karma_dx12::trainer::safe_read::<u64>(base + rvas.local_player_ped as usize)
                    .is_some_and(|p| p > 0x10000);
            if ticks >= 180 && has_ped {
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        std::thread::sleep(Duration::from_secs(4));
    }

    let pad_toggle_combo: u32 = karma_dx12::config::pad_open_combo_mask();
    let pad_toggle_trig: u32 = karma_dx12::config::pad_open_combo_active_trigger_bit();
    let pad_toggle_mods: u32 = pad_toggle_combo & !pad_toggle_trig;
    const BTN_A: u32 = 0x4;
    let press_toggle_ordered = || -> bool {
        if pad_toggle_mods != 0 {
            let _ = karma_dx12::feed_gamepad_buttons(pad_toggle_mods, true);
        }
        let open_now = karma_dx12::feed_gamepad_buttons(pad_toggle_combo, true);
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        open_now
    };
    let wait_png = |name: &str| -> bool {
        let p = dir.join(name);
        let _ = std::fs::remove_file(&p);
        karma_dx12::gpu::request_composited_png(p.clone());
        let dl = Instant::now() + Duration::from_secs(12);
        while Instant::now() < dl && karma_dx12::gpu::composited_png_pending() {
            std::thread::sleep(Duration::from_millis(80));
        }
        p.is_file() && std::fs::metadata(&p).map_or(false, |m| m.len() > 20_000)
    };

    // 1. Open with configured controller toggle combo (ordered `first -> first+last`), release, capture PNG.
    let open1 = press_toggle_ordered();
    std::thread::sleep(Duration::from_millis(600));
    let png1 = wait_png("proxy_01_main.png");

    // 2. Press A to enter Players submenu (shows live XYZ & hook status), capture PNG.
    let _ = karma_dx12::feed_gamepad_buttons(BTN_A, true);
    let _ = karma_dx12::feed_gamepad_buttons(0, true);
    std::thread::sleep(Duration::from_millis(700));
    let png2 = wait_png("proxy_02_players.png");

    // 3. Close with toggle combo, release, and re-open with toggle combo!
    let closed = !press_toggle_ordered();
    let reopen = press_toggle_ordered();
    if immediate {
        // Leave KARMA open briefly so external HWND window capture verifies actual screen presentation!
        std::thread::sleep(Duration::from_secs(8));
    }
    let _ = press_toggle_ordered();

    // 4. Optional First-Person Mode + Full New Features live GPU visual proof!
    let mut fp_report = String::new();
    if std::env::var_os("KARMA_DX12_PROXY_PROBE_NEW5").is_some()
        && karma_dx12::hook::is_installed()
    {
        let stuff = karma_dx12::config::resolve_stuff_dir();
        let rvas = karma_dx12::trainer::RvaTable::load(&stuff);
        let fp_dl = Instant::now() + Duration::from_secs(75);
        while Instant::now() < fp_dl {
            if let Some((_, _, _, cam_p)) = karma_dx12::trainer::read_camera_mat34(base as u64, &rvas)
                && let Some(ped) = karma_dx12::trainer::safe_read::<u64>(base + rvas.local_player_ped as usize)
                && ped > 0x10000
                && let Some((_, _, _, ped_p)) = karma_dx12::trainer::read_entity_basis_and_pos(ped, &rvas)
            {
                let d2 = (cam_p[0] - ped_p[0]).powi(2)
                    + (cam_p[1] - ped_p[1]).powi(2)
                    + (cam_p[2] - ped_p[2]).powi(2);
                if d2 < 225.0 {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        std::thread::sleep(Duration::from_secs(5));

        let mut log = String::new();
        // Clear any spawn lean scenario & nudge ped slightly back onto the open floor for clear full-body shots!
        if let Some(ped) = karma_dx12::trainer::safe_read::<u64>(base + rvas.local_player_ped as usize)
            && ped > 0x10000
            && let Some((_, fwd, _, ppos)) = karma_dx12::trainer::read_entity_basis_and_pos(ped, &rvas)
        {
            let flen = fwd[0].hypot(fwd[1]).max(0.001);
            let target = [ppos[0] - (fwd[0] / flen) * 1.4, ppos[1] - (fwd[1] / flen) * 1.4, ppos[2] + 0.15];
            karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::Teleport(target));
            std::thread::sleep(Duration::from_millis(900));
        }

        // 1. Baseline full-body shot + Production Fat & Muscle & Scale Verification!
        let classified = karma_dx12::trainer::classify_body_morph_axes(base as u64, &rvas);
        log.push_str(&format!(
            "classified_axes: fat={} belly={} muscle={} all={} presets={}\n",
            classified.fat_ids.len(),
            classified.belly_ids.len(),
            classified.muscle_ids.len(),
            classified.all_ids.len(),
            classified.presets.len(),
        ));
        let _ = wait_png("p3_00_base.png");
        // Max Fat (+1.50 Fat, 0.00 Muscle)
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::ApplyBodyFatMuscle { fat: 1.50, muscle: 0.0 });
        std::thread::sleep(Duration::from_millis(700));
        let _ = wait_png("p3_fat_max.png");
        // Shredded / Max Muscle (-0.85 Fat, +1.50 Muscle)
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::ApplyBodyFatMuscle { fat: -0.85, muscle: 1.50 });
        std::thread::sleep(Duration::from_millis(700));
        let _ = wait_png("p3_muscle_max.png");
        // Skinny (-1.20 Fat, 0.00 Muscle)
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::ApplyBodyFatMuscle { fat: -1.20, muscle: 0.0 });
        std::thread::sleep(Duration::from_millis(700));
        let _ = wait_png("p3_skinny.png");
        // Giant Scale (1.28x) + Reset!
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::SetPedPhysiqueScale(1.28));
        std::thread::sleep(Duration::from_millis(650));
        let _ = wait_png("p3_scale_giant.png");
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::ResetBodyMorphs);
        std::thread::sleep(Duration::from_millis(550));

        // 2. Production LOD Scale (0.15x Low vs 2.50x High vs 1.00x Reset)
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::SetLodScale(0.15));
        std::thread::sleep(Duration::from_millis(800));
        let lod_low_ok = wait_png("p3_lod_low.png");
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::SetLodScale(2.50));
        std::thread::sleep(Duration::from_millis(800));
        let lod_high_ok = wait_png("p3_lod_high.png");
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::SetLodScale(1.0));
        std::thread::sleep(Duration::from_millis(400));
        log.push_str(&format!("lod_low={lod_low_ok} lod_high={lod_high_ok}\n"));

        // 3. Production Outfit-by-Numeric-ID (`#15` -> black tee + blue shorts!)
        let outfits = karma_dx12::trainer::scan_live_player_outfits(base as u64, &rvas);
        log.push_str(&format!("live_outfits_count={}\n", outfits.len()));
        if let Some((idx, hash32)) = karma_dx12::trainer::resolve_outfit_id_input("#15", &outfits) {
            karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::ApplyPedOutfitHandle(hash32));
            std::thread::sleep(Duration::from_millis(2100));
            let ok = wait_png("p3_outfit_id15.png");
            log.push_str(&format!("outfit_id_15: idx={idx:?} hash={hash32:#010x} png={ok}\n"));
        }

        // 4. Production Disable All NPCs + Traffic (verify 0 crashes & clean restore!)
        let prev_ex = karma_dx12::hook::active_loop_mask_ex();
        karma_dx12::hook::set_loop_mask_ex(
            prev_ex | karma_dx12::hook::LOOP_EX_DISABLE_NPCS | karma_dx12::hook::LOOP_EX_DISABLE_TRAFFIC,
        );
        std::thread::sleep(Duration::from_millis(900));
        karma_dx12::hook::set_loop_mask_ex(prev_ex);
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::SetPedDensity(1.0));
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::SetVehDensity(1.0));
        std::thread::sleep(Duration::from_millis(300));
        log.push_str("disable_npcs_traffic_ok=true\n");

        // 5. Production Player Skin Changer (swap to alternate player ped, scan its outfits, apply one, restore original!)
        let peds = karma_dx12::trainer::scan_live_ped_catalog(base as u64, &rvas);
        let cur_ped_before = karma_dx12::trainer::safe_read::<u64>(base + rvas.local_player_ped as usize).unwrap_or(0);
        let cur_h64 = (cur_ped_before > 0x10000)
            .then(|| karma_dx12::trainer::safe_read::<u64>((cur_ped_before + 0x20) as usize))
            .flatten()
            .filter(|&mi| mi > 0x10000)
            .and_then(|mi| karma_dx12::trainer::safe_read::<u64>((mi + 0x60) as usize))
            .unwrap_or(0);
        if let Some(target_skin) = peds.iter().find(|p| p.hash64 != 0 && p.hash64 != cur_h64 && p.name.contains("Player") && p.name.contains("Loaded")).cloned() {
            let seq0 = karma_dx12::hook::player_skin_swap_seq();
            karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::SetPlayerSkinHash64(target_skin.hash64));
            let sdl = Instant::now() + Duration::from_secs(7);
            while Instant::now() < sdl && karma_dx12::hook::player_skin_swap_seq() == seq0 {
                std::thread::sleep(Duration::from_millis(120));
            }
            std::thread::sleep(Duration::from_millis(2200));
            let skin_ok = wait_png("p3_skin_alt_player.png");
            let alt_outfits = karma_dx12::trainer::scan_live_player_outfits(base as u64, &rvas);
            let mut alt_outfit_ok = false;
            if let Some(lo) = alt_outfits.get(10).or_else(|| alt_outfits.first()) {
                karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::ApplyPedOutfitHandle(lo.handle));
                std::thread::sleep(Duration::from_millis(2100));
                alt_outfit_ok = wait_png("p3_skin_alt_outfit.png");
            }
            log.push_str(&format!(
                "skin_alt={} ({:#x}) png={skin_ok} alt_outfits={} alt_outfit_png={alt_outfit_ok}\n",
                target_skin.name,
                target_skin.hash64,
                alt_outfits.len(),
            ));
            let seq_r = karma_dx12::hook::player_skin_swap_seq();
            karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::RestoreOriginalPlayerSkin);
            let rdl = Instant::now() + Duration::from_secs(7);
            while Instant::now() < rdl && karma_dx12::hook::player_skin_swap_seq() == seq_r {
                std::thread::sleep(Duration::from_millis(120));
            }
            std::thread::sleep(Duration::from_millis(1800));
            let rest_ok = wait_png("p3_skin_restored.png");
            log.push_str(&format!("skin_restored seq={} png={rest_ok}\n", karma_dx12::hook::player_skin_swap_seq()));
        }
        fp_report = log;
    } else if std::env::var_os("KARMA_DX12_PROXY_VERIFY_FP").is_some()
        && karma_dx12::hook::is_installed()
    {
        // Wait until live 3rd-person gameplay begins (camera lands < 15m behind local player ped!).
        let stuff = karma_dx12::config::resolve_stuff_dir();
        let rvas = karma_dx12::trainer::RvaTable::load(&stuff);
        let fp_dl = Instant::now() + Duration::from_secs(75);
        while Instant::now() < fp_dl {
            if let Some((_, _, _, cam_p)) = karma_dx12::trainer::read_camera_mat34(base as u64, &rvas)
                && let Some(ped) = karma_dx12::trainer::safe_read::<u64>(base + rvas.local_player_ped as usize)
                && ped > 0x10000
                && let Some((_, _, _, ped_p)) = karma_dx12::trainer::read_entity_basis_and_pos(ped, &rvas)
            {
                let d2 = (cam_p[0] - ped_p[0]).powi(2)
                    + (cam_p[1] - ped_p[1]).powi(2)
                    + (cam_p[2] - ped_p[2]).powi(2);
                if d2 < 225.0 {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        // Let fade-in finish completely into bright daylight 3D gameplay!
        std::thread::sleep(Duration::from_secs(5));

        let read_ped_pos = || -> Option<[f32; 3]> {
            let ped = karma_dx12::trainer::safe_read::<u64>(base + rvas.local_player_ped as usize)?;
            (ped > 0x10000)
                .then(|| karma_dx12::trainer::read_entity_basis_and_pos(ped, &rvas).map(|t| t.3))
                .flatten()
        };
        let read_clock_paused = || -> u8 {
            if rvas.clock_pause_flag != 0 {
                karma_dx12::trainer::safe_read::<u8>(base + rvas.clock_pause_flag as usize).unwrap_or(255)
            } else {
                255
            }
        };

        // 4a. Third-Person baseline -> First-Person On-Foot -> Solo OFF Teardown Verify!
        let fp1 = wait_png("t01_third_person.png");
        let w0 = karma_dx12::hook::first_person_write_count();
        karma_dx12::hook::set_first_person_params(0.66, 0.14, 82.0, true, 0);
        let prev_ex = karma_dx12::hook::active_loop_mask_ex();
        karma_dx12::hook::set_loop_mask_ex(prev_ex | karma_dx12::hook::LOOP_EX_FIRST_PERSON);
        std::thread::sleep(Duration::from_millis(1200));
        let fp2 = wait_png("t02_first_person.png");
        let w1 = karma_dx12::hook::first_person_write_count();
        karma_dx12::hook::set_loop_mask_ex(prev_ex);
        std::thread::sleep(Duration::from_millis(900));
        let fp_restored = wait_png("t02b_fp_restored.png");

        // 4b. Detached Photo / Drone FreeCam (detach + rise +7.5m!)
        karma_dx12::hook::reset_detached_cam_seed();
        karma_dx12::hook::set_loop_mask_ex(prev_ex | karma_dx12::hook::LOOP_EX_DETACHED_CAM);
        std::thread::sleep(Duration::from_millis(500));
        let det_seeded = karma_dx12::hook::detached_cam_pos().is_some();
        let det_nudged = karma_dx12::hook::nudge_detached_cam(0.0, 0.0, 7.5);
        std::thread::sleep(Duration::from_millis(700));
        let fp_det = wait_png("t03_detached_photo_cam.png");
        karma_dx12::hook::set_loop_mask_ex(prev_ex);
        std::thread::sleep(Duration::from_millis(600));

        // 4c. Freeze World (Mannequin Photo Mode) ON -> verify clock=1 -> Solo OFF -> verify clock=0!
        karma_dx12::hook::set_loop_mask_ex(prev_ex | karma_dx12::hook::LOOP_EX_FREEZE_WORLD);
        std::thread::sleep(Duration::from_millis(600));
        let freeze_clk_on = read_clock_paused();
        karma_dx12::hook::set_loop_mask_ex(prev_ex);
        std::thread::sleep(Duration::from_millis(700));
        let freeze_clk_off = read_clock_paused();

        // 4d. Enable Player God Mode, then test Grapple Pull + Orbital Strike + Hulk Ground Slam!
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::SetPlayerGodMode(true));
        std::thread::sleep(Duration::from_millis(300));
        let exec_before = karma_dx12::hook::executed_count();

        let pos_before_grapple = read_ped_pos();
        for _ in 0..8 {
            karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::GrapplePullNow);
            std::thread::sleep(Duration::from_millis(75));
        }
        std::thread::sleep(Duration::from_millis(350));
        let pos_after_grapple = read_ped_pos();
        let grapple_dist = match (pos_before_grapple, pos_after_grapple) {
            (Some(a), Some(b)) => ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt(),
            _ => 0.0,
        };

        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::OrbitalStrikeAtCrosshair);
        std::thread::sleep(Duration::from_millis(350));
        let fp_orb = wait_png("t04_orbital_strike.png");

        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::HulkGroundSlam);
        std::thread::sleep(Duration::from_millis(500));

        // 4e. Steal Nearest Car FIRST (before blowing up nearby cars!) + Vehicle Driver & Hood First-Person POV!
        let nearby_veh_count = read_ped_pos()
            .map(|p| {
                karma_dx12::trainer::find_nearby_entities_in_pool(
                    base as u64,
                    &rvas,
                    rvas.vehicle_pool,
                    p,
                    220.0,
                    &[],
                    16,
                )
                .len()
            })
            .unwrap_or(0);
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::StealNearestVehicle);
        std::thread::sleep(Duration::from_millis(2000));
        let in_veh_after_steal = rvas.current_vehicle != 0
            && karma_dx12::trainer::safe_read::<u64>(base + rvas.current_vehicle as usize)
                .is_some_and(|v| v > 0x10000);
        // Capture Vehicle Driver-Seat First-Person (mode=0) AND Hood Cam (mode=1)!
        karma_dx12::hook::set_first_person_params(0.66, 0.14, 82.0, true, 0);
        karma_dx12::hook::set_loop_mask_ex(prev_ex | karma_dx12::hook::LOOP_EX_FIRST_PERSON);
        std::thread::sleep(Duration::from_millis(1200));
        let fp_veh_driver = wait_png("t05_vehicle_driver_fp.png");
        karma_dx12::hook::set_first_person_params(0.66, 0.14, 82.0, true, 1);
        std::thread::sleep(Duration::from_millis(700));
        let fp_veh_hood = wait_png("t06_vehicle_hood_fp.png");
        karma_dx12::hook::set_loop_mask_ex(prev_ex);
        std::thread::sleep(Duration::from_millis(500));

        // 4f. Mayhem Traffic + Launch Looked-At Car + Explode Looked-At Car!
        karma_dx12::hook::set_loop_mask_ex(prev_ex | karma_dx12::hook::LOOP_EX_MAYHEM_TRAFFIC);
        std::thread::sleep(Duration::from_millis(800));
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::LaunchLookedAtVehicle);
        std::thread::sleep(Duration::from_millis(300));
        karma_dx12::hook::enqueue(karma_dx12::hook::MainThreadCmd::ExplodeLookedAtVehicle);
        std::thread::sleep(Duration::from_millis(450));
        karma_dx12::hook::set_loop_mask_ex(prev_ex);
        std::thread::sleep(Duration::from_millis(400));
        let exec_after = karma_dx12::hook::executed_count();

        fp_report = format!(
            "fp1={fp1}\nfp2={fp2}\nfp_restored={fp_restored}\nfp_writes={}\ndet_seeded={det_seeded}\ndet_nudged={det_nudged}\nfp_det={fp_det}\nfreeze_clk_on={freeze_clk_on}\nfreeze_clk_off={freeze_clk_off}\ngrapple_dist_m={grapple_dist:.2}\nfp_orb={fp_orb}\nnearby_veh_count={nearby_veh_count}\nin_veh_after_steal={in_veh_after_steal}\nfp_veh_driver={fp_veh_driver}\nfp_veh_hood={fp_veh_hood}\ncmds_executed={}\n",
            w1.saturating_sub(w0),
            exec_after.saturating_sub(exec_before),
        );
    }

    let report = format!(
        "base={base:#x}\nhook_installed={}\nticks={}\nrb_left_open1={open1}\nrb_left_close={closed}\nrb_left_reopen={reopen}\npng1={png1}\npng2={png2}\n{fp_report}",
        karma_dx12::hook::is_installed(),
        karma_dx12::hook::tick_count(),
    );
    let _ = std::fs::write(dir.join("proxy_verify.txt"), report);
}



// ---------------------------------------------------------------------------
// Late-Attach DX12 Vtable Discovery Fallback (Non-Primary `mods\` / Injector Mode)
// ---------------------------------------------------------------------------

const LATE_ATTACH_DELAY_MS: u32 = 3500;
const LATE_ATTACH_SLICE_MS: u32 = 100;
const LATE_ATTACH_MAX_WAIT_FOR_D3D12_MS: u32 = 30_000;
const LATE_QUEUE_SEEN_SLOTS: usize = 16;
const D3D12_COMMAND_QUEUE_EXEC_SLOT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum LateAttachState {
    /// Inactive (normal primary `dxgi.dll` mode, or not yet armed).
    Idle = 0,
    /// Delayed 1-shot watcher armed in `NonPrimaryDxgi` mode.
    Armed = 1,
    /// Creating/destroying temporary hidden `64x64` DX12 probe swapchain.
    Probing = 2,
    /// Vtable hooks active on `ExecuteCommandLists` + `Present`/`Present1`/`ResizeBuffers*`.
    HooksInstalled = 3,
    /// Live swapchain attached; `ExecuteCommandLists` unhooked/bypassed (`0.00 ms` steady state).
    Attached = 4,
    /// Exited cleanly (detaching, non-DX12 process, or probe unavailable).
    Exhausted = 5,
}

impl LateAttachState {
    #[inline]
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Armed,
            2 => Self::Probing,
            3 => Self::HooksInstalled,
            4 => Self::Attached,
            5 => Self::Exhausted,
            _ => Self::Idle,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LateAttachWaitStep {
    KeepWaiting,
    RunProbe,
    AbortAlreadyAttached,
    AbortExit,
}

static LATE_ATTACH_STATE: AtomicU8 = AtomicU8::new(LateAttachState::Idle as u8);
static PROXY_DETACHING: AtomicBool = AtomicBool::new(false);
static LATE_EXEC_VT: AtomicUsize = AtomicUsize::new(0);
static LATE_EXEC_ORIG: AtomicUsize = AtomicUsize::new(0);
static LATE_SEEN_QUEUES: [AtomicUsize; LATE_QUEUE_SEEN_SLOTS] =
    [const { AtomicUsize::new(0) }; LATE_QUEUE_SEEN_SLOTS];
/// Owned DIRECT queues captured via `ExecuteCommandLists` during late-attach discovery
/// (`dev_id` = canonical device identity, `raw` = pointer the host passed to `ExecuteCommandLists`).
struct LateCapturedQueue {
    dev_id: usize,
    raw: usize,
    queue: ID3D12CommandQueue,
}

static LATE_CAPTURED_QUEUES: OnceLock<Mutex<Vec<LateCapturedQueue>>> = OnceLock::new();

type D3d12CreateDeviceFn =
    unsafe extern "system" fn(*mut c_void, u32, *const GUID, *mut *mut c_void) -> HRESULT;
type ExecuteCommandListsFn = unsafe extern "system" fn(*mut c_void, u32, *const *mut c_void);

/// Pure state-machine step for the delayed `NonPrimaryDxgi` late-attach wait loop.
/// Waits until `d3d12.dll` has been loaded for `LATE_ATTACH_DELAY_MS` (3.5 s) with no registered
/// swapchain, never force-loading `d3d12.dll` into non-DX12 processes.
fn eval_late_attach_wait_step(
    state: LateAttachState,
    detaching: bool,
    first_present_logged: bool,
    has_registered_swapchain: bool,
    d3d12_loaded: bool,
    d3d12_elapsed_ms: u32,
    total_elapsed_ms: u32,
) -> LateAttachWaitStep {
    if detaching {
        return LateAttachWaitStep::AbortExit;
    }
    if first_present_logged || has_registered_swapchain || state == LateAttachState::Attached {
        return LateAttachWaitStep::AbortAlreadyAttached;
    }
    if state != LateAttachState::Armed {
        return LateAttachWaitStep::AbortExit;
    }
    if d3d12_loaded {
        if d3d12_elapsed_ms >= LATE_ATTACH_DELAY_MS {
            LateAttachWaitStep::RunProbe
        } else {
            LateAttachWaitStep::KeepWaiting
        }
    } else if total_elapsed_ms >= LATE_ATTACH_MAX_WAIT_FOR_D3D12_MS {
        LateAttachWaitStep::AbortExit
    } else {
        LateAttachWaitStep::KeepWaiting
    }
}

/// Pure guard for recording a captured live `(device_id, queue)` pair during late-attach discovery.
#[cfg(test)]
fn should_record_late_queue(
    state: LateAttachState,
    is_direct_queue: bool,
    device_id: usize,
    existing_device_ids: &[usize],
) -> bool {
    state == LateAttachState::HooksInstalled
        && is_direct_queue
        && device_id != 0
        && !existing_device_ids.contains(&device_id)
}

/// Pure guard for recording EVERY distinct live `DIRECT` queue (bounded by `cap`) during late-attach
/// discovery, so the queue actually used on the presenting thread can be preferred later.
fn should_record_late_queue_entry(
    state: LateAttachState,
    is_direct_queue: bool,
    device_id: usize,
    queue_raw: usize,
    existing_queue_raws: &[usize],
    cap: usize,
) -> bool {
    state == LateAttachState::HooksInstalled
        && is_direct_queue
        && device_id != 0
        && queue_raw != 0
        && existing_queue_raws.len() < cap
        && !existing_queue_raws.contains(&queue_raw)
}

/// Pure late-attach queue selection: prefer the DIRECT queue last submitted on the presenting
/// thread (normally the swapchain's own queue: the game's main queue, or a frame-gen runtime's
/// present queue), falling back to the first captured DIRECT queue on the swapchain's device.
fn select_late_queue_index(
    entries: &[(usize, usize)],
    swapchain_device_id: usize,
    preferred_queue_raw: usize,
) -> Option<usize> {
    if swapchain_device_id == 0 {
        return None;
    }
    if preferred_queue_raw != 0
        && let Some(i) = entries
            .iter()
            .position(|&(d, q)| d == swapchain_device_id && q == preferred_queue_raw)
    {
        return Some(i);
    }
    entries.iter().position(|&(d, _)| d == swapchain_device_id)
}

/// Pure canonical-device matching helper pairing a live swapchain's `ID3D12Device` with a
/// `DIRECT` `ID3D12CommandQueue` captured via `ExecuteCommandLists`.
#[cfg(test)]
fn match_late_queue_index_by_device<T>(
    captured: &[(usize, T)],
    swapchain_device_id: usize,
) -> Option<usize> {
    if swapchain_device_id == 0 {
        return None;
    }
    captured
        .iter()
        .position(|(dev_id, _)| *dev_id == swapchain_device_id)
}

#[inline]
fn canon_d3d12_device_id(dev: &ID3D12Device) -> usize {
    let unwrapped = try_unwrap_streamline_iface(dev);
    unwrapped
        .as_ref()
        .unwrap_or(dev)
        .cast::<IUnknown>()
        .ok()
        .map_or(0usize, |u| u.as_raw() as usize)
}

fn has_registered_swapchain() -> bool {
    let Some(lock) = SWAPCHAINS.get() else {
        return false;
    };
    lock.lock().is_ok_and(|reg| !reg.ctxs.is_empty())
}

fn clear_late_captured_queues() {
    if let Some(lock) = LATE_CAPTURED_QUEUES.get()
        && let Ok(mut list) = lock.lock()
    {
        list.clear();
    }
    for slot in &LATE_SEEN_QUEUES {
        slot.store(0, Ordering::Relaxed);
    }
}

fn unhook_execute_command_lists_if_unchanged() {
    let vt = LATE_EXEC_VT.load(Ordering::Acquire) as *mut usize;
    let orig = LATE_EXEC_ORIG.load(Ordering::Acquire);
    if vt.is_null() || orig == 0 {
        return;
    }
    let slot_ptr = unsafe { vt.add(D3D12_COMMAND_QUEUE_EXEC_SLOT) };
    let hook_fn = hooked_execute_command_lists as *const () as usize;
    // Restore original vtable entry ONLY if no other layer chained on top of us; otherwise
    // keep the chain intact and rely on the ~1 ns fast passthrough in `hooked_execute_command_lists`.
    if proxy_safe_read::<usize>(slot_ptr as usize) == Some(hook_fn) {
        let _ = unsafe { patch_vtable_slot(vt, D3D12_COMMAND_QUEUE_EXEC_SLOT, orig) };
    }
    LATE_EXEC_VT.store(0, Ordering::Release);
}

fn claim_late_seen_queue(queue_ptr: usize) -> bool {
    if queue_ptr < 0x10000 {
        return false;
    }
    for slot in &LATE_SEEN_QUEUES {
        let cur = slot.load(Ordering::Acquire);
        if cur == queue_ptr {
            return false;
        }
        if cur == 0 {
            match slot.compare_exchange(0, queue_ptr, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return true,
                Err(existing) if existing == queue_ptr => return false,
                Err(_) => continue,
            }
        }
    }
    false
}

fn try_capture_direct_queue_for_late_attach(queue_raw: *mut c_void) {
    if !claim_late_seen_queue(queue_raw as usize) {
        return;
    }
    let Some(unk) = (unsafe { IUnknown::from_raw_borrowed(&queue_raw) }) else {
        return;
    };
    let unwrapped_q = try_unwrap_streamline_iface(unk);
    let q_ref: &IUnknown = unwrapped_q.as_ref().unwrap_or(unk);
    let Ok(queue) = q_ref.cast::<ID3D12CommandQueue>() else {
        return;
    };
    let is_direct = unsafe { queue.GetDesc().Type } == D3D12_COMMAND_LIST_TYPE_DIRECT;
    if !is_direct {
        return;
    }
    let mut dev_opt: Option<ID3D12Device> = None;
    if unsafe { queue.GetDevice(&mut dev_opt) }.is_err() {
        return;
    }
    let Some(dev) = dev_opt else {
        return;
    };
    let dev_id = canon_d3d12_device_id(&dev);
    if dev_id == 0 {
        return;
    }
    let lock = LATE_CAPTURED_QUEUES.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut list) = lock.lock() {
        let existing: Vec<usize> = list.iter().map(|e| e.raw).collect();
        let cur_state = LateAttachState::from_u8(LATE_ATTACH_STATE.load(Ordering::Acquire));
        if should_record_late_queue_entry(
            cur_state,
            true,
            dev_id,
            queue_raw as usize,
            &existing,
            LATE_QUEUE_SEEN_SLOTS,
        ) {
            list.push(LateCapturedQueue {
                dev_id,
                raw: queue_raw as usize,
                queue,
            });
        }
    }
}

unsafe extern "system" fn hooked_execute_command_lists(
    this: *mut c_void,
    num_command_lists: u32,
    pp_command_lists: *const *mut c_void,
) {
    let orig_ptr = LATE_EXEC_ORIG.load(Ordering::Acquire);
    if orig_ptr == 0
        || orig_ptr == hooked_execute_command_lists as *const () as usize
        || addr_in_self_module(orig_ptr)
    {
        return;
    }
    let Some(_vt_guard) = VtableCallGuard::try_enter(
        DxgiVtableHookKind::ExecuteCommandLists,
        this as usize,
        orig_ptr,
        exec_vtable_call_tag(num_command_lists, pp_command_lists as usize),
    ) else {
        return;
    };
    if LATE_ATTACH_STATE.load(Ordering::Acquire) == LateAttachState::HooksInstalled as u8
        && !this.is_null()
    {
        LAST_DIRECT_EXEC_QUEUE.with(|c| c.set(this as usize));
        try_capture_direct_queue_for_late_attach(this);
    }
    let orig: ExecuteCommandListsFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(this, num_command_lists, pp_command_lists) };
}

fn try_late_register_swapchain_on_present(sc_raw: *mut c_void) {
    if LATE_ATTACH_STATE.load(Ordering::Acquire) != LateAttachState::HooksInstalled as u8 {
        return;
    }
    if has_registered_swapchain() {
        LATE_ATTACH_STATE.store(LateAttachState::Attached as u8, Ordering::Release);
        clear_late_captured_queues();
        unhook_execute_command_lists_if_unchanged();
        return;
    }
    let Some(sc_unk) = (unsafe { IUnknown::from_raw_borrowed(&sc_raw) }) else {
        return;
    };
    let Ok(sc3) = sc_unk.cast::<IDXGISwapChain3>() else {
        return;
    };
    let hwnd = sc_unk
        .cast::<IDXGISwapChain1>()
        .ok()
        .and_then(|s1| unsafe { s1.GetHwnd().ok() })
        .map_or(std::ptr::null_mut(), |h| h.0 as HWND);
    if let Ok(desc1) = unsafe { sc3.GetDesc1() } {
        let hwnd_visible = hwnd.is_null() || unsafe { IsWindowVisible(hwnd) != 0 };
        if is_hidden_probe_swapchain(desc1.Width, desc1.Height, hwnd_visible) {
            return;
        }
    }
    let Ok(sc_dev) = (unsafe { sc3.GetDevice::<ID3D12Device>() }) else {
        return;
    };
    let sc_dev_id = canon_d3d12_device_id(&sc_dev);
    let preferred_raw = LAST_DIRECT_EXEC_QUEUE.with(|c| c.get());
    let matched_queue = LATE_CAPTURED_QUEUES.get().and_then(|lock| {
        let list = lock.lock().ok()?;
        let entries: Vec<(usize, usize)> = list.iter().map(|e| (e.dev_id, e.raw)).collect();
        let idx = select_late_queue_index(&entries, sc_dev_id, preferred_raw)?;
        Some(list[idx].queue.clone())
    });
    let Some(queue) = matched_queue else {
        return;
    };
    let q_raw = queue.as_raw();
    drop(sc_dev);
    drop(sc3);
    try_register_dx12_swapchain(sc_raw, q_raw, hwnd);
    if has_registered_swapchain() {
        LATE_ATTACH_STATE.store(LateAttachState::Attached as u8, Ordering::Release);
        clear_late_captured_queues();
        unhook_execute_command_lists_if_unchanged();
        proxy_log(&format!(
            "[KARMA DX12] Late-attach succeeded on live Present (sc=0x{:X} dev=0x{:X} queue=0x{:X} hwnd=0x{:X}).",
            sc_raw as usize,
            sc_dev_id,
            q_raw as usize,
            hwnd as usize,
        ));
    }
}

/// Pure boolean parser for proxy environment & INI opt-out flags (`1`/`true`/`yes`/`on` vs
/// `0`/`false`/`no`/`off`).
#[inline]
fn parse_ini_bool_token(val: &str) -> Option<bool> {
    let t = val.trim();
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

/// Pure boolean parser for proxy environment escape-hatch flags (`1` / `true` / `yes` / `on`).
#[inline]
fn parse_env_truthy(val: &str) -> bool {
    parse_ini_bool_token(val) == Some(true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ProxyLateAttachConfig {
    dx12_vtable_probe: bool,
    late_attach_hooks: bool,
}

/// Lightweight, zero-dependency parser extracting `[general]` (`[settings]` / `[proxy]` / root)
/// `dx12_vtable_probe` and `late_attach_hooks` settings from `karmaConfig.ini` (`GH #98`).
/// Returns `(None, None)` when keys are absent (callers default both to `true`).
fn parse_proxy_late_attach_cfg_from_ini(raw: &str) -> (Option<bool>, Option<bool>) {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut section = String::new();
    let mut vtable_probe: Option<bool> = None;
    let mut late_attach: Option<bool> = None;
    for raw_line in text.lines() {
        let mut line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[')
            && let Some(end) = line.find(']')
        {
            section = line[1..end].trim().to_ascii_lowercase();
            continue;
        }
        if let Some(pos) = line.find([';', '#']) {
            line = line[..pos].trim();
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if !matches!(section.as_str(), "" | "general" | "settings" | "proxy") {
            continue;
        }
        let key = k.trim().to_ascii_lowercase();
        if key == "dx12_vtable_probe" {
            if let Some(b) = parse_ini_bool_token(v) {
                vtable_probe = Some(b);
            }
        } else if key == "late_attach_hooks" {
            if let Some(b) = parse_ini_bool_token(v) {
                late_attach = Some(b);
            }
        }
    }
    (vtable_probe, late_attach)
}

/// Pure resolver merging `karmaConfig.ini` values with environment overrides
/// (`KARMA_DX12_DISABLE_LATE_ATTACH=1`, `KARMA_DX12_VTABLE_PROBE=0|1`,
/// `KARMA_DX12_LATE_ATTACH_HOOKS=0|1`). Disabling `late_attach_hooks` also disables
/// `dx12_vtable_probe` cleanly.
#[inline]
fn resolve_proxy_late_attach_cfg_values(
    ini_vtable_probe: Option<bool>,
    ini_late_attach: Option<bool>,
    env_disable_all: bool,
    env_vtable_probe: Option<bool>,
    env_late_attach: Option<bool>,
) -> ProxyLateAttachConfig {
    if env_disable_all {
        return ProxyLateAttachConfig {
            dx12_vtable_probe: false,
            late_attach_hooks: false,
        };
    }
    let late_attach_hooks = env_late_attach.or(ini_late_attach).unwrap_or(true);
    let dx12_vtable_probe = if late_attach_hooks {
        env_vtable_probe.or(ini_vtable_probe).unwrap_or(true)
    } else {
        false
    };
    ProxyLateAttachConfig {
        dx12_vtable_probe,
        late_attach_hooks,
    }
}

/// Escape hatch (`KARMA_DX12_DISABLE_LATE_ATTACH=1`) disabling the delayed temporary 64x64 DX12
/// probe device/swapchain while still installing safe post-`DllMain` host IAT/GetProcAddress hooks.
fn is_late_attach_disabled_by_env() -> bool {
    std::env::var("KARMA_DX12_DISABLE_LATE_ATTACH")
        .ok()
        .is_some_and(|v| parse_env_truthy(&v))
}

fn read_proxy_late_attach_cfg_from_dir(stuff_dir: &Path) -> ProxyLateAttachConfig {
    let (ini_probe, ini_late) = std::fs::read_to_string(stuff_dir.join("karmaConfig.ini"))
        .map(|raw| parse_proxy_late_attach_cfg_from_ini(&raw))
        .unwrap_or((None, None));
    let env_disable_all = is_late_attach_disabled_by_env();
    let env_probe = std::env::var("KARMA_DX12_VTABLE_PROBE")
        .ok()
        .and_then(|v| parse_ini_bool_token(&v));
    let env_late = std::env::var("KARMA_DX12_LATE_ATTACH_HOOKS")
        .ok()
        .and_then(|v| parse_ini_bool_token(&v));
    resolve_proxy_late_attach_cfg_values(ini_probe, ini_late, env_disable_all, env_probe, env_late)
}

/// Reads `[general] dx12_vtable_probe` / `late_attach_hooks` (plus env overrides) strictly outside
/// `DllMain`, preserves thread `GetLastError()`, and mirrors the resolved values into `config`.
fn read_proxy_late_attach_cfg() -> ProxyLateAttachConfig {
    let saved_err = unsafe { GetLastError() };
    let cfg = read_proxy_late_attach_cfg_from_dir(&proxy_stuff_dir());
    karma_dx12::config::set_dx12_vtable_probe(cfg.dx12_vtable_probe);
    karma_dx12::config::set_late_attach_hooks(cfg.late_attach_hooks);
    unsafe {
        SetLastError(saved_err);
    }
    cfg
}

fn patch_swapchain_vtable_ptrs(
    vt0: *mut usize,
    vt1: *mut usize,
    vt3: *mut usize,
) {
    let Ok(mut hooks) = vtable_hooks().lock() else {
        return;
    };
    let mut hook_present_resize = |vt: *mut usize, has_present1: bool, has_resize1: bool| {
        if vt.is_null() {
            return;
        }
        let vt_key = vt as usize;
        if !hooks.sc_present.contains_key(&vt_key) {
            if let Some(orig) =
                unsafe { patch_vtable_slot(vt, 8, hooked_present as *const () as usize) }
            {
                hooks.sc_present.insert(vt_key, orig);
                if FAST_PRESENT_VT.load(Ordering::Relaxed) == 0 {
                    FAST_PRESENT_FN.store(orig, Ordering::Relaxed);
                    FAST_PRESENT_VT.store(vt_key, Ordering::Release);
                }
            }
        }
        if !hooks.sc_resize.contains_key(&vt_key) {
            if let Some(orig) =
                unsafe { patch_vtable_slot(vt, 13, hooked_resize_buffers as *const () as usize) }
            {
                hooks.sc_resize.insert(vt_key, orig);
            }
        }
        if has_present1 && !hooks.sc_present1.contains_key(&vt_key) {
            if let Some(orig) =
                unsafe { patch_vtable_slot(vt, 22, hooked_present1 as *const () as usize) }
            {
                hooks.sc_present1.insert(vt_key, orig);
                if FAST_PRESENT1_VT.load(Ordering::Relaxed) == 0 {
                    FAST_PRESENT1_FN.store(orig, Ordering::Relaxed);
                    FAST_PRESENT1_VT.store(vt_key, Ordering::Release);
                }
            }
        }
        if has_resize1 && !hooks.sc_resize1.contains_key(&vt_key) {
            if let Some(orig) =
                unsafe { patch_vtable_slot(vt, 39, hooked_resize_buffers1 as *const () as usize) }
            {
                hooks.sc_resize1.insert(vt_key, orig);
            }
        }
    };

    if !vt0.is_null() {
        hook_present_resize(vt0, false, false);
    }
    if !vt1.is_null() {
        hook_present_resize(vt1, true, false);
    }
    if !vt3.is_null() {
        hook_present_resize(vt3, true, true);
    }
}

fn patch_swapchain_vtables(
    sc_raw: *mut c_void,
    sc1_raw_opt: Option<*mut c_void>,
    sc3_raw: *mut c_void,
) {
    let vt0 = if !sc_raw.is_null() {
        unsafe { *(sc_raw as *const *mut usize) }
    } else {
        std::ptr::null_mut()
    };
    let vt1 = sc1_raw_opt
        .filter(|p| !p.is_null())
        .map_or(std::ptr::null_mut(), |p| unsafe { *(p as *const *mut usize) });
    let vt3 = if !sc3_raw.is_null() {
        unsafe { *(sc3_raw as *const *mut usize) }
    } else {
        std::ptr::null_mut()
    };
    patch_swapchain_vtable_ptrs(vt0, vt1, vt3);
}

struct ProbeWindowGuard {
    hwnd: HWND,
    class_wide: Vec<u16>,
    hinstance: *mut c_void,
}

impl Drop for ProbeWindowGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
            let _ = UnregisterClassW(self.class_wide.as_ptr(), self.hinstance);
        }
    }
}

fn create_hidden_probe_window() -> Option<ProbeWindowGuard> {
    let hinstance = DLL_HMODULE.load(Ordering::Relaxed) as *mut c_void;
    let class_wide: Vec<u16> = format!("KARMADx12LateProbeWnd_{}\0", std::process::id())
        .encode_utf16()
        .collect();
    let wc = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        hInstance: hinstance,
        lpszClassName: class_wide.as_ptr(),
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_wide.as_ptr(),
            class_wide.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            64,
            64,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        unsafe {
            let _ = UnregisterClassW(class_wide.as_ptr(), hinstance);
        }
        return None;
    }
    Some(ProbeWindowGuard {
        hwnd,
        class_wide,
        hinstance,
    })
}

/// Pure late-attach adapter selection policy (`v4.1.0`): when OptiScaler is already loaded in the
/// host process (`dxgi.dll`, `d3d12.dll`, `OptiScaler.dll`, `winmm.dll`, etc.), prefer the WARP
/// software adapter FIRST for our throwaway `64x64` vtable probe so OptiScaler's `hkD3D12CreateDevice`
/// skips our software device and NEVER overwrites its live hardware `currentD3D12Device`/`SwapChain`!
#[cfg(test)]
#[inline]
const fn should_prefer_warp_for_late_probe(optiscaler_active: bool) -> bool {
    optiscaler_active
}

/// Extended WARP-first probe policy (`v4.1.1` / `GH #98`): also prefer WARP when any frame-gen
/// runtime (`libxess_fg.dll` XeFG, FSR3-FG, Streamline DLSS-G, DLSSG-to-FSR3) is loaded in-process.
#[inline]
const fn should_prefer_warp_for_late_probe_ex(
    optiscaler_active: bool,
    fg_layer_active: bool,
) -> bool {
    optiscaler_active || fg_layer_active
}

/// Frame-generation runtimes whose worker / presenter threads call the REAL inner swapchain's
/// `Present` on behalf of a frame-gen proxy swapchain (FSR3 FI, XeFG, DLSS-G, DLSSG-to-FSR3).
const FRAME_GEN_WORKER_MODULES: [&str; 9] = [
    "libxess_fg.dll",
    "amd_fidelityfx_dx12.dll",
    "amd_fidelityfx_framegeneration_dx12.dll",
    "amd_fidelityfx_loader_dx12.dll",
    "ffx_frameinterpolation_x64.dll",
    "ffx_backend_dx12_x64.dll",
    "sl.dlss_g.dll",
    "nvngx_dlssg.dll",
    "dlssg_to_fsr3_amd_is_better.dll",
];

#[inline]
fn is_frame_gen_worker_module_name(basename_lower: &str) -> bool {
    FRAME_GEN_WORKER_MODULES
        .iter()
        .any(|m| basename_lower.eq_ignore_ascii_case(m))
}

fn is_frame_gen_layer_loaded() -> bool {
    let mut name_nul = [0u8; 64];
    for name in FRAME_GEN_WORKER_MODULES {
        let bytes = name.as_bytes();
        if bytes.len() + 1 > name_nul.len() {
            continue;
        }
        name_nul[..bytes.len()].copy_from_slice(bytes);
        name_nul[bytes.len()] = 0;
        if unsafe { !GetModuleHandleA(name_nul.as_ptr()).is_null() } {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Frame-Generation Worker-Thread Present Isolation (OptiScaler / FSR3-FG / XeFG / DLSS-G)
// ---------------------------------------------------------------------------

const FG_THREAD_UNKNOWN: u8 = 0;
const FG_THREAD_NORMAL: u8 = 1;
const FG_THREAD_WORKER: u8 = 2;

/// Monotonic ms timestamp and OS thread ID of the last non-nested `Present`/`Present1` where a
/// REGULAR (non frame-gen worker) thread actually ran `composite_on_swapchain` (`matched == true`).
/// Never armed at swapchain registration time! Frame-gen worker presents pass straight through ONLY
/// when a DIFFERENT non-worker thread (`cur_tid != last_tid`) has presented within
/// `FG_OUTER_PRESENT_WINDOW_MS`, so single-presenter setups where the only presenting thread
/// classifies as a frame-gen worker ALWAYS keep drawing the overlay reliably.
static LAST_NONWORKER_PRESENT_MS: AtomicU64 = AtomicU64::new(0);
static LAST_NONWORKER_PRESENT_TID: AtomicU32 = AtomicU32::new(0);
const FG_OUTER_PRESENT_WINDOW_MS: u64 = 500;
static NT_QUERY_INFO_THREAD_FN: AtomicUsize = AtomicUsize::new(0);
static RTL_CAPTURE_STACK_FN: AtomicUsize = AtomicUsize::new(0);
static DIAG_FG_INNER_ATTACH_LOGGED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Per-thread cached frame-gen worker classification (`0` unknown, `1` normal, `2` worker).
    static FG_THREAD_CLASS: Cell<u8> = const { Cell::new(FG_THREAD_UNKNOWN) };
    /// Raw pointer of the last queue this thread passed to `ExecuteCommandLists` while late-attach
    /// hooks are installed (only ever compared against owned entries in `LATE_CAPTURED_QUEUES`).
    static LAST_DIRECT_EXEC_QUEUE: Cell<usize> = const { Cell::new(0) };
}

type NtQueryInformationThreadFn =
    unsafe extern "system" fn(*mut c_void, u32, *mut c_void, u32, *mut u32) -> i32;
type RtlCaptureStackBackTraceFn =
    unsafe extern "system" fn(u32, u32, *mut *mut c_void, *mut u32) -> u16;

/// Pure frame-gen worker-thread classifier: the thread was created inside a frame-gen runtime
/// (or inside OptiScaler), or its direct caller into our `Present` hook is a frame-gen runtime.
#[inline]
const fn classify_fg_worker_thread(
    start_in_fg_module: bool,
    start_in_optiscaler: bool,
    caller_in_fg_module: bool,
) -> bool {
    start_in_fg_module || start_in_optiscaler || caller_in_fg_module
}

/// Pure passthrough policy: ONLY skip KARMA work on a frame-gen worker thread when a DIFFERENT
/// regular (non-worker) thread actually completed a matched `Present`/`Present1` within the last
/// `FG_OUTER_PRESENT_WINDOW_MS`. Single-presenter setups (where `last_nonworker_present_ms == 0`
/// or `cur_tid == last_nonworker_present_tid`) and late-attach inner-only setups NEVER pass through,
/// guaranteeing the overlay always renders.
#[inline]
const fn should_passthrough_fg_worker_present(
    last_nonworker_present_ms: u64,
    last_nonworker_present_tid: u32,
    now_ms: u64,
    cur_tid: u32,
    is_fg_worker_thread: bool,
) -> bool {
    is_fg_worker_thread
        && last_nonworker_present_ms != 0
        && last_nonworker_present_tid != 0
        && cur_tid != last_nonworker_present_tid
        && now_ms >= last_nonworker_present_ms
        && now_ms - last_nonworker_present_ms <= FG_OUTER_PRESENT_WINDOW_MS
}

#[inline]
fn note_nonworker_present() {
    let tid = unsafe { GetCurrentThreadId() };
    LAST_NONWORKER_PRESENT_TID.store(tid, Ordering::Relaxed);
    LAST_NONWORKER_PRESENT_MS.store(proxy_monotonic_ms(), Ordering::Release);
}

/// Lock-free `Present`/`Present1` check: returns `true` ONLY when the calling thread is a
/// frame-gen worker AND a DIFFERENT non-worker thread matched `composite_on_swapchain` recently.
#[inline]
fn fg_worker_present_should_passthrough(is_fg_worker_thread: bool) -> bool {
    if !is_fg_worker_thread {
        return false;
    }
    let last_ms = LAST_NONWORKER_PRESENT_MS.load(Ordering::Acquire);
    if last_ms == 0 {
        return false;
    }
    let last_tid = LAST_NONWORKER_PRESENT_TID.load(Ordering::Relaxed);
    let cur_tid = unsafe { GetCurrentThreadId() };
    should_passthrough_fg_worker_present(last_ms, last_tid, proxy_monotonic_ms(), cur_tid, true)
}

fn resolve_ntdll_proc(slot: &AtomicUsize, name: &[u8]) -> usize {
    let cur = slot.load(Ordering::Acquire);
    if cur != 0 {
        return if cur == 1 { 0 } else { cur };
    }
    let nt = unsafe { GetModuleHandleA(b"ntdll.dll\0".as_ptr()) };
    let addr = if nt.is_null() {
        0
    } else {
        unsafe { GetProcAddress(nt, name.as_ptr()).map_or(0, |f| f as usize) }
    };
    slot.store(if addr == 0 { 1 } else { addr }, Ordering::Release);
    addr
}

/// Win32 start address of the calling thread (`ThreadQuerySetWin32StartAddress`), or `0`.
fn current_thread_start_address() -> usize {
    let f_addr = resolve_ntdll_proc(&NT_QUERY_INFO_THREAD_FN, b"NtQueryInformationThread\0");
    if f_addr == 0 {
        return 0;
    }
    let f: NtQueryInformationThreadFn = unsafe { std::mem::transmute(f_addr) };
    let mut start: usize = 0;
    // `(HANDLE)-2` = `GetCurrentThread()` pseudo handle; `9` = `ThreadQuerySetWin32StartAddress`.
    let st = unsafe {
        f(
            -2isize as *mut c_void,
            9,
            (&mut start as *mut usize).cast(),
            std::mem::size_of::<usize>() as u32,
            std::ptr::null_mut(),
        )
    };
    if st >= 0 { start } else { 0 }
}

/// First return address on the current stack that lies OUTSIDE our own module (i.e. whoever
/// called into our `Present` hook), or `0` when unavailable.
fn first_foreign_caller_address() -> usize {
    let f_addr = resolve_ntdll_proc(&RTL_CAPTURE_STACK_FN, b"RtlCaptureStackBackTrace\0");
    if f_addr == 0 {
        return 0;
    }
    let f: RtlCaptureStackBackTraceFn = unsafe { std::mem::transmute(f_addr) };
    let mut frames: [*mut c_void; 16] = [std::ptr::null_mut(); 16];
    let n = unsafe { f(0, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    frames[..n.min(frames.len())]
        .iter()
        .map(|&p| p as usize)
        .find(|&a| a >= 0x10000 && !addr_in_self_module(a))
        .unwrap_or(0)
}

/// Resolves the module containing `addr` (no refcount change) and its lowercase basename.
fn module_for_addr<'a>(addr: usize, out: &'a mut [u8; 96]) -> Option<(usize, &'a str)> {
    if addr < 0x10000 {
        return None;
    }
    let mut h: *mut c_void = std::ptr::null_mut();
    let ok = unsafe {
        k32_get_module_handle_ex_w(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            addr as *const u16,
            &mut h,
        ) != 0
    };
    if !ok || h.is_null() {
        return None;
    }
    let base = h as usize;
    module_basename_ascii_lower(base, out).map(|name| (base, name))
}

fn classify_current_thread_fg_worker() -> bool {
    let _err_guard = LastErrorGuard::save();
    let fg_loaded = is_frame_gen_layer_loaded();
    let opti_loaded = find_loaded_optiscaler_module().is_some();
    if !fg_loaded && !opti_loaded {
        return false;
    }
    let mut start_buf = [0u8; 96];
    let (start_fg, start_opti) = match module_for_addr(current_thread_start_address(), &mut start_buf) {
        Some((base, name)) => (
            is_frame_gen_worker_module_name(name),
            opti_loaded
                && base != DLL_HMODULE.load(Ordering::Relaxed)
                && is_optiscaler_module(base as *mut c_void),
        ),
        None => (false, false),
    };
    let mut caller_buf = [0u8; 96];
    let caller_fg = fg_loaded
        && module_for_addr(first_foreign_caller_address(), &mut caller_buf)
            .is_some_and(|(_, name)| is_frame_gen_worker_module_name(name));
    classify_fg_worker_thread(start_fg, start_opti, caller_fg)
}

/// Per-thread cached frame-gen worker classification (computed once per thread on its first
/// non-nested `Present`; steady-state cost is a single TLS read).
#[inline]
fn current_thread_is_fg_worker() -> bool {
    FG_THREAD_CLASS.with(|c| match c.get() {
        FG_THREAD_NORMAL => false,
        FG_THREAD_WORKER => true,
        _ => {
            let fg = classify_current_thread_fg_worker();
            c.set(if fg { FG_THREAD_WORKER } else { FG_THREAD_NORMAL });
            fg
        }
    })
}

/// Resolves `D3D12CreateDevice` strictly from genuine `%SystemRoot%\System32\d3d12.dll` whenever
/// the process's primary `d3d12.dll` is an OptiScaler proxy module, avoiding proxy re-entrancy
/// during temporary late-attach vtable discovery.
fn resolve_d3d12_create_device_for_probe(d3d12_h: *mut c_void) -> usize {
    if d3d12_h.is_null() {
        return 0;
    }
    if is_optiscaler_module(d3d12_h) {
        let mut sys = [0u16; 512];
        let n = unsafe { GetSystemDirectoryW(sys.as_mut_ptr(), sys.len() as u32) as usize };
        if n > 0 && n < sys.len() - 16 {
            let mut sys_wide: Vec<u16> = sys[..n].to_vec();
            for ch in "\\d3d12.dll\0".encode_utf16() {
                sys_wide.push(ch);
            }
            let sys_d3d12 = unsafe { GetModuleHandleW(sys_wide.as_ptr()) };
            if !sys_d3d12.is_null() && sys_d3d12 != d3d12_h {
                return unsafe {
                    GetProcAddress(sys_d3d12, b"D3D12CreateDevice\0".as_ptr())
                        .map_or(0, |f| f as usize)
                };
            }
        }
    }
    unsafe { GetProcAddress(d3d12_h, b"D3D12CreateDevice\0".as_ptr()).map_or(0, |f| f as usize) }
}

fn run_late_attach_dx12_probe() {
    let la_cfg = read_proxy_late_attach_cfg();
    if !la_cfg.late_attach_hooks || !la_cfg.dx12_vtable_probe {
        LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
        return;
    }
    if LATE_ATTACH_STATE
        .compare_exchange(
            LateAttachState::Armed as u8,
            LateAttachState::Probing as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_err()
    {
        return;
    }
    init_real_dxgi_exports();

    let optiscaler_mod = find_loaded_optiscaler_module();
    let fg_layer_active = is_frame_gen_layer_loaded();
    let prefer_warp = should_prefer_warp_for_late_probe_ex(optiscaler_mod.is_some(), fg_layer_active);
    let sys_fac1_addr = SYS_CREATE_FACTORY1.load(Ordering::Acquire);
    let d3d12_h = unsafe { GetModuleHandleA(b"d3d12.dll\0".as_ptr()) };
    let d3d12_create_addr = resolve_d3d12_create_device_for_probe(d3d12_h);
    if sys_fac1_addr == 0 || d3d12_create_addr == 0 {
        LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
        return;
    }

    let create_fac1: CreateDxgiFactoryFn = unsafe { std::mem::transmute(sys_fac1_addr) };
    let create_dev: D3d12CreateDeviceFn = unsafe { std::mem::transmute(d3d12_create_addr) };

    let mut fac_raw: *mut c_void = std::ptr::null_mut();
    if unsafe { create_fac1(&IDXGIFactory4::IID, &mut fac_raw) }.is_err() || fac_raw.is_null() {
        LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
        return;
    }
    let fac4: IDXGIFactory4 = unsafe { IDXGIFactory4::from_raw(fac_raw) };

    // When OptiScaler or a frame-gen runtime (XeFG / FSR3-FG / Streamline) is active in-process,
    // probe on the WARP software adapter FIRST so third-party `hkD3D12CreateDevice` hooks skip our
    // throwaway device and leave the game's live hardware device/swapchain 100% untouched.
    let mut dev_raw: *mut c_void = std::ptr::null_mut();
    let mut dev_hr = HRESULT(-2147467259i32);
    if prefer_warp {
        if let Ok(warp) = unsafe { fac4.EnumWarpAdapter::<IDXGIAdapter>() } {
            dev_hr = unsafe {
                create_dev(
                    warp.as_raw(),
                    D3D_FEATURE_LEVEL_11_0.0 as u32,
                    &ID3D12Device::IID,
                    &mut dev_raw,
                )
            };
        }
    }
    if dev_hr.is_err() || dev_raw.is_null() {
        dev_raw = std::ptr::null_mut();
        dev_hr = unsafe {
            create_dev(
                std::ptr::null_mut(),
                D3D_FEATURE_LEVEL_11_0.0 as u32,
                &ID3D12Device::IID,
                &mut dev_raw,
            )
        };
    }
    if !prefer_warp && (dev_hr.is_err() || dev_raw.is_null()) {
        dev_raw = std::ptr::null_mut();
        if let Ok(warp) = unsafe { fac4.EnumWarpAdapter::<IDXGIAdapter>() } {
            dev_hr = unsafe {
                create_dev(
                    warp.as_raw(),
                    D3D_FEATURE_LEVEL_11_0.0 as u32,
                    &ID3D12Device::IID,
                    &mut dev_raw,
                )
            };
        }
    }
    if dev_hr.is_err() || dev_raw.is_null() {
        LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
        return;
    }
    let device: ID3D12Device = unsafe { ID3D12Device::from_raw(dev_raw) };

    let Ok(queue) = (unsafe {
        device.CreateCommandQueue::<ID3D12CommandQueue>(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            ..Default::default()
        })
    }) else {
        LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
        return;
    };

    // Prefer windowless `CreateSwapChainForComposition` FIRST (`GH #98`): it yields the EXACT
    // same `CDXGISwapChain` COM vtable pointers as `CreateSwapChainForHwnd` on Windows 10/11
    // WITHOUT creating a temporary Win32 HWND or invoking OptiScaler / XeFG / overlay Detours
    // installed on `IDXGIFactory2::CreateSwapChainForHwnd`! Fall back to hidden-HWND creation
    // only on environments (e.g. Wine/Proton) where DirectComposition swapchains are unavailable.
    let comp_desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: 64,
        Height: 64,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        ..Default::default()
    };
    let mut probe_wnd: Option<ProbeWindowGuard> = None;
    let mut probe_mode = "composition";
    let sc1 = match unsafe { fac4.CreateSwapChainForComposition(&queue, &comp_desc, None) } {
        Ok(sc) => sc,
        Err(_) => {
            probe_mode = "hwnd";
            let Some(wnd) = create_hidden_probe_window() else {
                LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
                return;
            };
            let hwnd = wnd.hwnd;
            probe_wnd = Some(wnd);
            let hwnd_desc = DXGI_SWAP_CHAIN_DESC1 {
                AlphaMode: DXGI_ALPHA_MODE_UNSPECIFIED,
                ..comp_desc
            };
            match unsafe {
                fac4.CreateSwapChainForHwnd(&queue, WinHwnd(hwnd), &hwnd_desc, None, None)
            } {
                Ok(sc) => sc,
                Err(_) => {
                    LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
                    return;
                }
            }
        }
    };
    let Ok(sc3) = sc1.cast::<IDXGISwapChain3>() else {
        LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
        return;
    };

    // Extract static COM vtable pointers FIRST, then destroy ALL temporary probe GPU objects
    // and any fallback hidden HWND completely BEFORE patching a single vtable slot! This ensures
    // our own temporary COM teardown never races against live hooks or third-party overlay layers.
    let q_vt = unsafe { *(queue.as_raw() as *const *mut usize) };
    let sc1_vt = unsafe { *(sc1.as_raw() as *const *mut usize) };
    let sc3_vt = unsafe { *(sc3.as_raw() as *const *mut usize) };
    drop(sc3);
    drop(sc1);
    drop(queue);
    drop(device);
    drop(fac4);
    drop(probe_wnd);

    if PROXY_DETACHING.load(Ordering::Acquire) || has_registered_swapchain() {
        let next = if has_registered_swapchain() {
            LateAttachState::Attached
        } else {
            LateAttachState::Exhausted
        };
        LATE_ATTACH_STATE.store(next as u8, Ordering::Release);
        return;
    }

    let exec_hooked = if !q_vt.is_null() {
        let hook_fn = hooked_execute_command_lists as *const () as usize;
        // Publish `LATE_EXEC_ORIG` BEFORE patching `q_vt[10]` so a live render thread hitting
        // `hooked_execute_command_lists` concurrently can NEVER observe `LATE_EXEC_ORIG == 0`!
        let pre_orig = proxy_safe_read::<usize>(unsafe {
            q_vt.add(D3D12_COMMAND_QUEUE_EXEC_SLOT) as usize
        })
        .unwrap_or(0);
        if pre_orig != 0 && pre_orig != hook_fn {
            let _ = LATE_EXEC_ORIG.compare_exchange(0, pre_orig, Ordering::AcqRel, Ordering::Acquire);
        }
        if let Some(orig_exec) =
            unsafe { patch_vtable_slot(q_vt, D3D12_COMMAND_QUEUE_EXEC_SLOT, hook_fn) }
        {
            LATE_EXEC_ORIG.store(orig_exec, Ordering::Release);
            LATE_EXEC_VT.store(q_vt as usize, Ordering::Release);
            pin_self_module_once();
            true
        } else {
            LATE_EXEC_ORIG.load(Ordering::Acquire) != 0
        }
    } else {
        false
    };
    if exec_hooked {
        patch_swapchain_vtable_ptrs(sc1_vt, sc1_vt, sc3_vt);
    }

    if exec_hooked && !PROXY_DETACHING.load(Ordering::Acquire) && !has_registered_swapchain() {
        LATE_ATTACH_STATE.store(LateAttachState::HooksInstalled as u8, Ordering::Release);
        proxy_log(&format!(
            "[KARMA DX12] Late-attach DX12 vtable probe hooks active (probe={probe_mode} warp_first={prefer_warp}; waiting for live ExecuteCommandLists + Present)."
        ));
    } else {
        unhook_execute_command_lists_if_unchanged();
        let next = if has_registered_swapchain() {
            LateAttachState::Attached
        } else {
            LateAttachState::Exhausted
        };
        LATE_ATTACH_STATE.store(next as u8, Ordering::Release);
    }
}

unsafe extern "system" fn late_attach_thread_proc(_param: *mut c_void) -> u32 {
    // Pin our module refcount for the brief duration of this watcher so dynamic unload cannot
    // unmap our code pages while sleeping; always released cleanly via `FreeLibraryAndExitThread`.
    let mut self_pin: *mut c_void = std::ptr::null_mut();
    let pinned = unsafe {
        k32_get_module_handle_ex_w(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            late_attach_thread_proc as *const () as *const u16,
            &mut self_pin,
        ) != 0
            && !self_pin.is_null()
    };

    // In `NonPrimaryDxgi` (`mods\` / injector) and `VersionProxy` (`version.dll`) modes, ALL
    // Phase-1 host IAT patching was deferred out of `DllMain` (`LdrpLoaderLock`): install it now
    // cleanly outside the OS loader lock BEFORE waiting for late-attach fallback!
    if !PROXY_DETACHING.load(Ordering::Acquire) {
        install_early_input_iat_hooks();
    }
    let la_cfg = read_proxy_late_attach_cfg();
    if !la_cfg.late_attach_hooks || !la_cfg.dx12_vtable_probe {
        LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
        let reason = if is_late_attach_disabled_by_env() {
            "KARMA_DX12_DISABLE_LATE_ATTACH=1"
        } else if !la_cfg.late_attach_hooks {
            "late_attach_hooks=false"
        } else {
            "dx12_vtable_probe=false"
        };
        proxy_log(&format!(
            "[KARMA DX12] Late-attach DX12 vtable probe disabled ({reason}; using host IAT/GetProcAddress DXGI hooks only)."
        ));
        if pinned {
            unsafe { k32_free_library_and_exit_thread(self_pin, 0) };
        }
        return 0;
    }

    let mut d3d12_elapsed_ms = 0u32;
    let mut total_elapsed_ms = 0u32;
    loop {
        unsafe { Sleep(LATE_ATTACH_SLICE_MS) };
        total_elapsed_ms = total_elapsed_ms.saturating_add(LATE_ATTACH_SLICE_MS);
        let d3d12_loaded = unsafe { !GetModuleHandleA(b"d3d12.dll\0".as_ptr()).is_null() };
        if d3d12_loaded {
            d3d12_elapsed_ms = d3d12_elapsed_ms.saturating_add(LATE_ATTACH_SLICE_MS);
        }
        let step = eval_late_attach_wait_step(
            LateAttachState::from_u8(LATE_ATTACH_STATE.load(Ordering::Acquire)),
            PROXY_DETACHING.load(Ordering::Acquire),
            FIRST_PRESENT_LOGGED.load(Ordering::Acquire),
            has_registered_swapchain(),
            d3d12_loaded,
            d3d12_elapsed_ms,
            total_elapsed_ms,
        );
        match step {
            LateAttachWaitStep::KeepWaiting => continue,
            LateAttachWaitStep::RunProbe => {
                run_late_attach_dx12_probe();
                break;
            }
            LateAttachWaitStep::AbortAlreadyAttached => {
                LATE_ATTACH_STATE.store(LateAttachState::Attached as u8, Ordering::Release);
                break;
            }
            LateAttachWaitStep::AbortExit => {
                if LATE_ATTACH_STATE.load(Ordering::Acquire) == LateAttachState::Armed as u8 {
                    LATE_ATTACH_STATE.store(LateAttachState::Exhausted as u8, Ordering::Release);
                }
                break;
            }
        }
    }

    if pinned {
        unsafe { k32_free_library_and_exit_thread(self_pin, 0) };
    }
    0
}

/// Loader-lock-safe helper called strictly in `NonPrimaryDxgi` mode during `DllMain`.
/// Spawns a single delayed watcher thread without waiting or allocating Rust runtime state.
fn arm_late_attach_fallback_thread() {
    if LATE_ATTACH_STATE
        .compare_exchange(
            LateAttachState::Idle as u8,
            LateAttachState::Armed as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_err()
    {
        return;
    }
    let h = unsafe {
        CreateThread(
            std::ptr::null(),
            0,
            Some(late_attach_thread_proc),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        )
    };
    if h.is_null() {
        LATE_ATTACH_STATE.store(LateAttachState::Idle as u8, Ordering::Release);
    } else {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
}

fn try_register_dx12_swapchain(sc_raw: *mut c_void, device_or_queue: *mut c_void, hwnd: HWND) {
    // Never register our own temporary probe swapchain created by `run_late_attach_dx12_probe`.
    if LATE_ATTACH_STATE.load(Ordering::Acquire) == LateAttachState::Probing as u8 {
        return;
    }
    // Only attach to DirectX 12 swapchains whose `pDevice` is a DIRECT `ID3D12CommandQueue`
    // (leaves D3D11/D3D10/compute/copy callers 100% untouched!).
    // If Streamline (`sl.interposer.dll`) wrapped `pDevice`, safely unwrap to the native queue with RAII COM refcounting!
    let Some(dev_unk) = (unsafe { IUnknown::from_raw_borrowed(&device_or_queue) }) else {
        return;
    };
    let unwrapped_q_unk = try_unwrap_streamline_iface(dev_unk);
    let sl_q_unwrapped = unwrapped_q_unk.is_some();
    if sl_q_unwrapped && !DIAG_SL_UNWRAP_LOGGED.swap(true, Ordering::Relaxed) {
        proxy_log("[KARMA DX12] Unwrapped Streamline proxy ID3D12CommandQueue via IID_STREAMLINE_BASE.");
    }
    let q_unk_ref: &IUnknown = unwrapped_q_unk.as_ref().unwrap_or(dev_unk);
    let Ok(queue) = q_unk_ref.cast::<ID3D12CommandQueue>() else {
        if !NON_DX12_LOGGED.swap(true, Ordering::Relaxed) {
            proxy_log("[KARMA DX12] Skipped non-DX12 swapchain (device is not ID3D12CommandQueue — e.g. D3D11/WebView2 GUI launcher). If this is a launcher UI, install dxgi.dll next to the actual DirectX 12 engine/game .exe instead.");
        }
        return;
    };
    let q_type = unsafe { queue.GetDesc().Type };
    if q_type != D3D12_COMMAND_LIST_TYPE_DIRECT {
        if !NON_DIRECT_LOGGED.swap(true, Ordering::Relaxed) {
            proxy_log(&format!(
                "[KARMA DX12] Skipped non-DIRECT D3D12 command queue swapchain (type={}).",
                q_type.0
            ));
        }
        return;
    }
    let mut device_opt: Option<ID3D12Device> = None;
    if let Err(e) = unsafe { queue.GetDevice(&mut device_opt) } {
        proxy_log(&format!("[KARMA DX12] Failed queue.GetDevice(ID3D12Device): {e}"));
        return;
    }
    let Some(raw_device) = device_opt else {
        proxy_log("[KARMA DX12] queue.GetDevice returned null ID3D12Device.");
        return;
    };
    let (device, sl_dev_unwrapped) = if let Some(unwrapped_dev) = try_unwrap_streamline_iface(&raw_device) {
        (unwrapped_dev, true)
    } else {
        (raw_device, false)
    };
    let Some(sc_unk) = (unsafe { IUnknown::from_raw_borrowed(&sc_raw) }) else {
        return;
    };
    let Ok(swapchain3) = sc_unk.cast::<IDXGISwapChain3>() else {
        proxy_log("[KARMA DX12] SwapChain does not support IDXGISwapChain3; skipping overlay attach.");
        return;
    };
    // Resolve the target HWND early (even for CoreWindow / CreateSwapChain callers) so tiny
    // hidden throwaway DX12 vtable-probe swapchains created by third-party overlay/hook loaders
    // are skipped before allocating GPU objects, subclassing HWNDs, or patching swapchain vtables.
    let hwnd = if !hwnd.is_null() {
        hwnd
    } else if let Ok(sc1) = sc_unk.cast::<IDXGISwapChain1>() {
        unsafe { sc1.GetHwnd().map_or(std::ptr::null_mut(), |h| h.0 as HWND) }
    } else {
        std::ptr::null_mut()
    };
    if let Ok(desc1) = unsafe { swapchain3.GetDesc1() } {
        let hwnd_visible = hwnd.is_null() || unsafe { IsWindowVisible(hwnd) != 0 };
        if is_hidden_probe_swapchain(desc1.Width, desc1.Height, hwnd_visible) {
            if !PROBE_SC_SKIPPED_LOGGED.swap(true, Ordering::Relaxed) {
                proxy_log(&format!(
                    "[KARMA DX12] Skipped hidden probe swapchain ({}x{} hwnd=0x{:X}) for clean third-party DX12 overlay coexistence.",
                    desc1.Width,
                    desc1.Height,
                    hwnd as usize,
                ));
            }
            return;
        }
    }
    let canon_key = sc_unk
        .cast::<IUnknown>()
        .map_or(sc_raw as usize, |u| u.as_raw() as usize);

    boot_karma_proxy_once();

    // Create isolated command allocators, list & fence so we never interfere with host lists.
    let mut allocs_vec = Vec::with_capacity(NUM_ALLOCS);
    for i in 0..NUM_ALLOCS {
        match unsafe {
            device.CreateCommandAllocator::<ID3D12CommandAllocator>(D3D12_COMMAND_LIST_TYPE_DIRECT)
        } {
            Ok(a) => allocs_vec.push(a),
            Err(e) => {
                proxy_log(&format!("[KARMA DX12] Failed CreateCommandAllocator[{i}]: {e}"));
                return;
            }
        }
    }
    let Ok(allocs): Result<[ID3D12CommandAllocator; NUM_ALLOCS], _> = allocs_vec.try_into() else {
        return;
    };
    let cmd_list = match unsafe {
        device.CreateCommandList::<_, _, ID3D12GraphicsCommandList>(
            0,
            D3D12_COMMAND_LIST_TYPE_DIRECT,
            &allocs[0],
            None,
        )
    } {
        Ok(cl) => cl,
        Err(e) => {
            proxy_log(&format!("[KARMA DX12] Failed CreateCommandList: {e}"));
            return;
        }
    };
    let _ = unsafe { cmd_list.Close() };
    let fence = match unsafe { device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE) } {
        Ok(f) => f,
        Err(e) => {
            proxy_log(&format!("[KARMA DX12] Failed CreateFence: {e}"));
            return;
        }
    };
    let ev_raw = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
    if ev_raw.is_null() {
        proxy_log("[KARMA DX12] Failed CreateEventW for overlay fence.");
        return;
    }

    if !hwnd.is_null() {
        install_wheel_subclass(hwnd);
    }

    // Hook IDXGISwapChain::Present (8), ResizeBuffers (13), Present1 (22), ResizeBuffers1 (39)
    // across ALL distinct COM tear-off / wrapper vtables (`sc_raw`, `IDXGISwapChain1`, `IDXGISwapChain3`,
    // plus any Streamline-unwrapped inner swapchain!) so Streamline (`sl::DXGISwapChain`),
    // OptiScaler (`WrappedIDXGISwapChain`), & AMD FSR3 (`DXGISwapChain3FSR`) can never bypass `Present`!
    let sc1_opt = sc_unk.cast::<IDXGISwapChain1>().ok();
    let sc1_raw = sc1_opt.as_ref().map_or(0usize, |s| s.as_raw() as usize);
    patch_swapchain_vtables(
        sc_raw,
        sc1_opt.as_ref().map(|s| s.as_raw()),
        swapchain3.as_raw(),
    );
    drop(sc1_opt);

    let mut inner_sc_aliases = [0usize; 3];
    if let Some(inner_sc_unk) = try_unwrap_streamline_iface(sc_unk) {
        let inner_sc1 = inner_sc_unk.cast::<IDXGISwapChain1>().ok();
        let inner_sc3 = inner_sc_unk.cast::<IDXGISwapChain3>().ok();
        inner_sc_aliases[0] = inner_sc_unk.as_raw() as usize;
        inner_sc_aliases[1] = inner_sc1.as_ref().map_or(0usize, |s| s.as_raw() as usize);
        inner_sc_aliases[2] = inner_sc3.as_ref().map_or(0usize, |s| s.as_raw() as usize);
        patch_swapchain_vtables(
            inner_sc_unk.as_raw(),
            inner_sc1.as_ref().map(|s| s.as_raw()),
            inner_sc3.as_ref().map_or(std::ptr::null_mut(), |s| s.as_raw()),
        );
        drop(inner_sc3);
        drop(inner_sc1);
        drop(inner_sc_unk);
    }

    let adapter3 = query_adapter3_for_device(&device);
    let sc3_raw = swapchain3.as_raw() as usize;
    drop(swapchain3); // Never hold a strong COM ref on the game's swapchain!
    let now = Instant::now();
    let hwnd_key = hwnd as usize;
    // Wrap `ev_raw` in RAII `SwapChainOverlayCtx` BEFORE locking `SWAPCHAINS` so `CloseHandle`
    // is guaranteed on every error path (zero Win32 HANDLE leaks!).
    let new_ctx = SwapChainOverlayCtx {
        hwnd: hwnd_key,
        device,
        queue,
        adapter3,
        allocs,
        alloc_fence: [0; NUM_ALLOCS],
        cmd_list,
        fence,
        fence_val: 0,
        fence_event: HANDLE(ev_raw),
        frame_idx: 0,
        has_dirty_cmd_objs: false,
        fps_last_time: now,
        fps_frames: 0,
        mem_last_time: now.checked_sub(Duration::from_secs(1)).unwrap_or(now),
        last_exact_present_ms: 0,
    };
    let mut evicted: Vec<(SwapChainOverlayCtx, bool)> = Vec::new();
    if let Ok(mut reg) = swapchains().lock() {
        let mut stale_ctxs: Vec<SwapChainOverlayCtx> = Vec::new();
        // Evict any superseded swapchain context on the same HWND (e.g. resolution/HDR/device recreate)
        // so old GPU allocators, fence handles & device refs are freed cleanly.
        if hwnd_key != 0 {
            let stale_keys: Vec<usize> = reg
                .ctxs
                .iter()
                .filter_map(|(&k, v)| (v.hwnd == hwnd_key && k != canon_key).then_some(k))
                .collect();
            for k in stale_keys {
                if let Some(old) = reg.ctxs.remove(&k) {
                    stale_ctxs.push(old);
                }
                let reg_ref = &mut *reg;
                reg_ref.aliases.retain(|_, v| *v != k);
                reg_ref.wrapped_aliases.retain(|p| reg_ref.aliases.contains_key(p));
            }
        }
        reg.aliases.insert(sc_raw as usize, canon_key);
        reg.wrapped_aliases.remove(&(sc_raw as usize));
        if sc1_raw != 0 {
            reg.aliases.insert(sc1_raw, canon_key);
            reg.wrapped_aliases.remove(&sc1_raw);
        }
        reg.aliases.insert(sc3_raw, canon_key);
        reg.wrapped_aliases.remove(&sc3_raw);
        for alias in inner_sc_aliases {
            if alias != 0 {
                reg.aliases.insert(alias, canon_key);
                reg.wrapped_aliases.remove(&alias);
            }
        }
        PRIMARY_EXACT_SC_PTR.store(sc_raw as usize, Ordering::Release);
        PRIMARY_EXACT_SC_CANON.store(canon_key, Ordering::Release);
        PRIMARY_EXACT_SC_MS.store(0, Ordering::Release);
        reg.fps_primary_ctx = 0;
        reg.fps_primary_sc = 0;
        reg.fps_primary_tid = 0;
        reg.fps_primary_last_ms = 0;
        if let Some(replaced) = reg.ctxs.insert(canon_key, new_ctx) {
            stale_ctxs.push(replaced);
        }
        // Reset non-worker present proof on swapchain registration (never assume an outer
        // non-worker presenter exists until one actually matches `composite_on_swapchain`!).
        LAST_NONWORKER_PRESENT_MS.store(0, Ordering::Release);
        LAST_NONWORKER_PRESENT_TID.store(0, Ordering::Relaxed);
        let fg_inner = FG_THREAD_CLASS.with(|c| c.get()) == FG_THREAD_WORKER;
        if fg_inner && !DIAG_FG_INNER_ATTACH_LOGGED.swap(true, Ordering::Relaxed) {
            proxy_log(
                "[KARMA DX12] Attached on a frame-generation presenter thread (only the inner swapchain is visible in this load mode); overlay is submitted on that thread's own queue.",
            );
        }
        for old in stale_ctxs {
            let old_dev = old.device.as_raw() as usize;
            let dev_still_live = reg
                .ctxs
                .values()
                .any(|c| (c.device.as_raw() as usize) == old_dev);
            evicted.push((old, dev_still_live));
        }
        proxy_log(&format!(
            "[KARMA DX12] SwapChain registered: sc=0x{:X} canon=0x{:X} hwnd=0x{:X} sl_q={} sl_dev={} ctxs={}",
            sc_raw as usize,
            canon_key,
            hwnd_key,
            sl_q_unwrapped,
            sl_dev_unwrapped,
            reg.ctxs.len(),
        ));
    }
    if LATE_ATTACH_STATE.load(Ordering::Acquire) != LateAttachState::Idle as u8 {
        LATE_ATTACH_STATE.store(LateAttachState::Attached as u8, Ordering::Release);
        clear_late_captured_queues();
        unhook_execute_command_lists_if_unchanged();
    }
    // Drain & release evicted contexts cleanly, then serialize device cache cleanup under
    // `SWAPCHAINS` so concurrent Frame-Gen / Present threads can never race against resource drop!
    for (old_ctx, _dev_still_live) in evicted {
        let old_dev = old_ctx.device.as_raw() as usize;
        drop(old_ctx); // Waits GPU idle & closes `fence_event` HANDLE cleanly.
        if let Ok(reg) = swapchains().lock() {
            let mut any_live = false;
            let mut all_drained = true;
            for ctx in reg.ctxs.values() {
                if (ctx.device.as_raw() as usize) == old_dev {
                    any_live = true;
                    if !ctx.wait_idle() && !ctx.is_retired_or_removed() {
                        all_drained = false;
                    }
                }
            }
            if any_live {
                if all_drained {
                    karma_dx12::gpu::on_swapchain_resize(old_dev);
                    karma_dx12::d3d12_quad::on_swapchain_resize(old_dev);
                }
            } else {
                karma_dx12::gpu::release_device_resources(old_dev);
                karma_dx12::d3d12_quad::release_device_resources(old_dev);
            }
        }
    }
}

fn transition_barrier(
    res: &ID3D12Resource,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: std::mem::ManuallyDrop::new(Some(res.clone())),
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

fn try_reclaim_idle_gpu_caches(sc_raw: *mut c_void, reclaim_surface: bool, reclaim_postfx: bool) {
    if !reclaim_surface && !reclaim_postfx {
        return;
    }
    let Some(lock) = SWAPCHAINS.get() else {
        return;
    };
    let Ok(mut reg) = lock.try_lock() else {
        return;
    };
    let Some(key) = reg.resolve_key(sc_raw) else {
        return;
    };
    let Some(dev_ptr) = reg.ctxs.get(&key).map(|c| c.device.as_raw() as usize) else {
        return;
    };
    // Strictly non-blocking GPU retirement check across ALL swapchains sharing `dev_ptr`,
    // keeping `SWAPCHAINS` locked across reclamation so a concurrent Frame-Gen / Present thread
    // can NEVER bind/submit a command list referencing `GpuSurface`/`POSTFX_SCRATCH` mid-drop!
    let all_retired = reg
        .ctxs
        .values()
        .filter(|c| (c.device.as_raw() as usize) == dev_ptr)
        .all(SwapChainOverlayCtx::is_retired_or_removed);
    if all_retired {
        if reclaim_surface && !karma_dx12::has_overlay_to_draw() {
            karma_dx12::gpu::release_idle_surface(dev_ptr);
            OVERLAY_IDLE_SINCE_FRAME.store(0, Ordering::Relaxed);
        }
        if reclaim_postfx && karma_dx12::live_postfx_params().is_none() {
            karma_dx12::d3d12_quad::on_swapchain_resize(dev_ptr);
            POSTFX_IDLE_SINCE_FRAME.store(0, Ordering::Relaxed);
        }
    }
}

/// Non-blocking post-retirement scrub of recorded overlay command allocators & command lists
/// once the overlay/toast stops drawing (`GH #98`). Releases 100% of internal DX12 backbuffer
/// references within ~1 frame even if a third-party frame-gen layer (XeFG / OptiScaler / FSR3)
/// invokes a saved Detour `oResizeBuffers` trampoline directly without hitting our vtable hook!
fn try_reclaim_retired_command_objects() {
    let Some(lock) = SWAPCHAINS.get() else {
        HAS_DIRTY_CMD_OBJS.store(false, Ordering::Release);
        return;
    };
    let Ok(mut reg) = lock.try_lock() else {
        return;
    };
    let mut any_still_dirty = false;
    for ctx in reg.ctxs.values_mut() {
        if !ctx.has_dirty_cmd_objs {
            continue;
        }
        if ctx.is_retired_or_removed() {
            ctx.reset_command_objects_after_idle();
        } else {
            any_still_dirty = true;
        }
    }
    if !any_still_dirty {
        HAS_DIRTY_CMD_OBJS.store(false, Ordering::Release);
    }
}

const DXGI_PRESENT_TEST_FLAG: u32 = 0x1;
const DXGI_PRESENT_DO_NOT_SEQUENCE_FLAG: u32 = 0x2;
const DXGI_STATUS_OCCLUDED_HR: i32 = 0x087A_0001u32 as i32;
const FPS_PRIMARY_HANDOFF_MS: u64 = 500;

/// Returns `true` for DXGI `Present*` flags that do NOT sequence a new backbuffer to screen
/// (`DXGI_PRESENT_TEST` dry-runs and `DXGI_PRESENT_DO_NOT_SEQUENCE` VBlank/pacing repeats).
#[inline]
const fn is_non_presenting_flags(flags: u32) -> bool {
    (flags & (DXGI_PRESENT_TEST_FLAG | DXGI_PRESENT_DO_NOT_SEQUENCE_FLAG)) != 0
}

/// Returns `true` strictly when `Present*` succeeded AND actually presented (excludes failures
/// like `DXGI_ERROR_WAS_STILL_DRAWING` and non-presenting `DXGI_STATUS_OCCLUDED`).
#[inline]
const fn is_presented_hresult(hr: i32) -> bool {
    hr >= 0 && hr != DXGI_STATUS_OCCLUDED_HR
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FpsCountDecision {
    CountActive,
    AdoptAndCount,
    SkipSecondary,
}

/// Pure single-primary FPS counting policy (`GH #130`): ensures FPS frame-timing increments
/// ONCE per actually composited primary swapchain present — never double-counted when both an
/// outer/wrapped swapchain and an inner/secondary aliased swapchain (or secondary FG thread)
/// present against the same registry. Automatically hands off if the previous primary goes
/// silent for `> FPS_PRIMARY_HANDOFF_MS`.
#[inline]
#[allow(clippy::too_many_arguments)]
const fn decide_fps_present_count(
    primary_ctx: usize,
    primary_sc: usize,
    primary_tid: u32,
    primary_last_ms: u64,
    cur_ctx: usize,
    cur_sc: usize,
    cur_tid: u32,
    now_ms: u64,
) -> FpsCountDecision {
    if cur_ctx == 0 || cur_sc == 0 || cur_tid == 0 {
        return FpsCountDecision::SkipSecondary;
    }
    if primary_ctx == 0 || primary_sc == 0 || primary_tid == 0 {
        return FpsCountDecision::AdoptAndCount;
    }
    if cur_ctx == primary_ctx && cur_sc == primary_sc && cur_tid == primary_tid {
        return FpsCountDecision::CountActive;
    }
    if now_ms < primary_last_ms || now_ms - primary_last_ms > FPS_PRIMARY_HANDOFF_MS {
        FpsCountDecision::AdoptAndCount
    } else {
        FpsCountDecision::SkipSecondary
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CompositeOutcome {
    matched: bool,
    ctx_key: usize,
    count_fps: bool,
}

impl CompositeOutcome {
    const NONE: Self = Self {
        matched: false,
        ctx_key: 0,
        count_fps: false,
    };
}

fn record_primary_present_fps(sc_ptr: usize, ctx_key: usize) {
    if sc_ptr == 0 || ctx_key == 0 {
        return;
    }
    let cur_tid = unsafe { GetCurrentThreadId() };
    let now_ms = proxy_monotonic_ms();
    let Ok(mut reg) = swapchains().lock() else {
        return;
    };
    let decision = decide_fps_present_count(
        reg.fps_primary_ctx,
        reg.fps_primary_sc,
        reg.fps_primary_tid,
        reg.fps_primary_last_ms,
        ctx_key,
        sc_ptr,
        cur_tid,
        now_ms,
    );
    if decision == FpsCountDecision::SkipSecondary {
        return;
    }
    let is_handoff = decision == FpsCountDecision::AdoptAndCount && reg.fps_primary_ctx != 0;
    reg.fps_primary_ctx = ctx_key;
    reg.fps_primary_sc = sc_ptr;
    reg.fps_primary_tid = cur_tid;
    reg.fps_primary_last_ms = now_ms;

    let Some(ctx) = reg.ctxs.get_mut(&ctx_key) else {
        return;
    };
    if is_handoff {
        ctx.fps_last_time = Instant::now();
        ctx.fps_frames = 0;
    }
    ctx.fps_frames = ctx.fps_frames.saturating_add(1);
    let elapsed = ctx.fps_last_time.elapsed();
    if elapsed >= Duration::from_millis(250) {
        let secs = elapsed.as_secs_f32().max(0.001);
        let fps = ctx.fps_frames as f32 / secs;
        let frame_ms = 1000.0 / fps.max(0.1);
        let mut snap = karma_dx12::host_bridge::latest_perf();
        snap.fps = fps;
        snap.frame_ms = frame_ms;
        if karma_dx12::wants_memory_telemetry()
            && ctx.mem_last_time.elapsed() >= Duration::from_millis(500)
        {
            if let Some(ref adapter) = ctx.adapter3 {
                let mut vmi = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                if unsafe {
                    adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut vmi)
                }
                .is_ok()
                {
                    snap.vram_used_mb = (vmi.CurrentUsage / (1024 * 1024)) as u32;
                    snap.vram_budget_mb = (vmi.Budget / (1024 * 1024)) as u32;
                }
            }
            snap.ram_ws_mb = query_process_ram_mb();
            ctx.mem_last_time = Instant::now();
        }
        karma_dx12::host_bridge::update_perf(snap);
        ctx.fps_last_time = Instant::now();
        ctx.fps_frames = 0;
    }
}

fn composite_on_swapchain(sc_raw: *mut c_void) -> CompositeOutcome {
    karma_dx12::note_present_frame();
    // Lock-free exact-swapchain heartbeat (`GH #106`): keeps `PRIMARY_EXACT_SC_MS` fresh across
    // closed-menu frames so reopening the menu never falsely adopts a secondary swapchain.
    let sc_addr = sc_raw as usize;
    if sc_addr != 0
        && (sc_addr == PRIMARY_EXACT_SC_PTR.load(Ordering::Relaxed)
            || sc_addr == PRIMARY_EXACT_SC_CANON.load(Ordering::Relaxed))
    {
        PRIMARY_EXACT_SC_MS.store(proxy_monotonic_ms(), Ordering::Release);
    }
    if !FIRST_PRESENT_LOGGED.load(Ordering::Relaxed)
        && !FIRST_PRESENT_LOGGED.swap(true, Ordering::AcqRel)
    {
        // Re-scan lazily loaded input DLLs (e.g. SDL3.dll / SDL2.dll / hidapi.dll loaded after DXGI attach).
        scan_late_input_modules_and_log();
        proxy_log("[KARMA DX12] SwapChain Present active — overlay ready! Press your open key (default F7) or RB + D-Pad Down.");
    }
    flush_detected_controller_logs();
    // 4 Hz (`250 ms`) lock-free closed-menu maintenance (`GH #103`): lets Speedometer HUD detect
    // vehicle entry and `startup_preset.ini` finish boot/settle/ped-swap re-apply without opening
    // F7, while idle closed frames skip immediately in ~0.3 ns with ZERO locks and ZERO GPU submits.
    karma_dx12::tick_closed_menu_if_due();

    let want_postfx = karma_dx12::live_postfx_params().is_some();
    let want_overlay = karma_dx12::has_overlay_to_draw();
    let want_fps = karma_dx12::wants_fps_telemetry();
    // Whenever no 2D overlay/HUD (or Vision Hax Post-FX) is active for `OVERLAY_IDLE_RECLAIM_FRAMES`,
    // reclaim idle VRAM (~25-130 MB `GpuSurface` and ~33-66 MB 4K Post-FX scratch -> 0.0 MB) non-blocking!
    let mut reclaim_surface = false;
    let mut reclaim_postfx = false;
    if !want_overlay {
        if karma_dx12::gpu::has_live_surface() {
            let cur_frame = karma_dx12::menu::BRIDGE.frame_count.load(Ordering::Relaxed);
            let idle_since = OVERLAY_IDLE_SINCE_FRAME.load(Ordering::Relaxed);
            if idle_since == 0 {
                OVERLAY_IDLE_SINCE_FRAME.store(cur_frame.max(1), Ordering::Relaxed);
            } else if cur_frame.saturating_sub(idle_since) >= OVERLAY_IDLE_RECLAIM_FRAMES {
                reclaim_surface = true;
            }
        }
    } else if OVERLAY_IDLE_SINCE_FRAME.load(Ordering::Relaxed) != 0 {
        OVERLAY_IDLE_SINCE_FRAME.store(0, Ordering::Relaxed);
    }
    if !want_postfx {
        if karma_dx12::d3d12_quad::has_postfx_scratch() {
            let cur_frame = karma_dx12::menu::BRIDGE.frame_count.load(Ordering::Relaxed);
            let idle_since = POSTFX_IDLE_SINCE_FRAME.load(Ordering::Relaxed);
            if idle_since == 0 {
                POSTFX_IDLE_SINCE_FRAME.store(cur_frame.max(1), Ordering::Relaxed);
            } else if cur_frame.saturating_sub(idle_since) >= OVERLAY_IDLE_RECLAIM_FRAMES {
                reclaim_postfx = true;
            }
        }
    } else if POSTFX_IDLE_SINCE_FRAME.load(Ordering::Relaxed) != 0 {
        POSTFX_IDLE_SINCE_FRAME.store(0, Ordering::Relaxed);
    }
    if reclaim_surface || reclaim_postfx {
        try_reclaim_idle_gpu_caches(sc_raw, reclaim_surface, reclaim_postfx);
    }
    if !want_postfx && !want_overlay && HAS_DIRTY_CMD_OBJS.load(Ordering::Acquire) {
        try_reclaim_retired_command_objects();
    }
    // Ultra-fast 0.00 ms closed-menu passthrough: ZERO mutex locks, ZERO OS memory queries,
    // and ZERO Direct-queue `ExecuteCommandLists` / `Signal` submits (preserves Smooth Motion / FG!).
    if !want_postfx && !want_overlay && !want_fps {
        return CompositeOutcome {
            matched: true,
            ctx_key: 0,
            count_fps: false,
        };
    }

    let Ok(mut reg) = swapchains().lock() else {
        return CompositeOutcome::NONE;
    };
    let Some(key) = reg.resolve_key(sc_raw) else {
        if !DIAG_RESOLVE_MISS_LOGGED.swap(true, Ordering::Relaxed) {
            proxy_log(&format!(
                "[KARMA DX12] Present skipped: swapchain 0x{:X} not in registry (ctxs={}, layers={}).",
                sc_raw as usize,
                reg.ctxs.len(),
                detect_loaded_graphics_layers(),
            ));
        }
        return CompositeOutcome::NONE;
    };
    let Some(ctx) = reg.ctxs.get_mut(&key) else {
        return CompositeOutcome::NONE;
    };

    if !want_postfx && !want_overlay {
        return CompositeOutcome {
            matched: true,
            ctx_key: key,
            count_fps: want_fps,
        };
    }

    let skip_composite = CompositeOutcome {
        matched: true,
        ctx_key: key,
        count_fps: false,
    };

    let slot = ctx.frame_idx % NUM_ALLOCS;
    // NEVER call `CommandAllocator::Reset()` if the previous submission in this ring slot is still
    // in flight (timeout) or the D3D12 device was removed — skip drawing this frame cleanly instead!
    if !ctx.wait_for(ctx.alloc_fence[slot]) {
        return skip_composite;
    }

    let Some(sc_unk) = (unsafe { IUnknown::from_raw_borrowed(&sc_raw) }) else {
        return skip_composite;
    };
    let Ok(swapchain3) = sc_unk.cast::<IDXGISwapChain3>() else {
        return skip_composite;
    };
    let sc_usage = unsafe { swapchain3.GetDesc1() }
        .map(|d| d.BufferUsage.0)
        .unwrap_or(DXGI_USAGE_RENDER_TARGET_OUTPUT.0);
    let back_idx = unsafe { swapchain3.GetCurrentBackBufferIndex() };
    let raw_back = match unsafe { swapchain3.GetBuffer::<ID3D12Resource>(back_idx) } {
        Ok(b) => b,
        Err(e) => {
            if !DIAG_GETBUF_ERR_LOGGED.swap(true, Ordering::Relaxed) {
                proxy_log(&format!("[KARMA DX12] swapchain3.GetBuffer({back_idx}) failed: {e}"));
            }
            return skip_composite;
        }
    };
    let (back, sl_back_unwrapped) = if let Some(unwrapped_res) = try_unwrap_streamline_iface(&raw_back) {
        if !DIAG_SL_BACK_UNWRAP_LOGGED.swap(true, Ordering::Relaxed) {
            proxy_log("[KARMA DX12] Unwrapped Streamline proxy backbuffer ID3D12Resource via IID_STREAMLINE_BASE.");
        }
        (unwrapped_res, true)
    } else {
        (raw_back, false)
    };
    let desc = unsafe { back.GetDesc() };
    if !is_backbuffer_writable_rt(sc_usage, desc.Flags.0) {
        if !DIAG_READONLY_BACKBUF_LOGGED.swap(true, Ordering::Relaxed) {
            proxy_log(&format!(
                "[KARMA DX12] Skipping overlay composite on non-writable/read-only backbuffer (sc=0x{:X} usage=0x{:X} flags=0x{:X}).",
                sc_raw as usize, sc_usage, desc.Flags.0,
            ));
        }
        return skip_composite;
    }
    let format = karma_dx12::d3d12_quad::normalize_rtv_format(desc.Format);
    let size = (desc.Width as u32, desc.Height);
    if size.0 == 0 || size.1 == 0 {
        return skip_composite;
    }

    if let Err(e) = unsafe { ctx.allocs[slot].Reset() } {
        if !DIAG_RESET_ERR_LOGGED.swap(true, Ordering::Relaxed) {
            proxy_log(&format!("[KARMA DX12] CommandAllocator.Reset failed: {e}"));
        }
        return skip_composite;
    }
    if let Err(e) = unsafe { ctx.cmd_list.Reset(&ctx.allocs[slot], None) } {
        if !DIAG_RESET_ERR_LOGGED.swap(true, Ordering::Relaxed) {
            proxy_log(&format!("[KARMA DX12] CommandList.Reset failed: {e}"));
        }
        return skip_composite;
    }

    ctx.has_dirty_cmd_objs = true;
    HAS_DIRTY_CMD_OBJS.store(true, Ordering::Release);
    let mut b_in = transition_barrier(&back, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET);
    unsafe {
        ctx.cmd_list.ResourceBarrier(std::slice::from_ref(&b_in));
        std::mem::ManuallyDrop::drop(&mut (*b_in.Anonymous.Transition).pResource);
    }

    let mut drew = false;
    if want_postfx {
        drew |= karma_dx12::record_present_postfx(&ctx.device, &ctx.cmd_list, &back, format);
    }
    if want_overlay {
        let ov_ok = karma_dx12::record_present_overlay(&ctx.device, &ctx.cmd_list, &back, format, size);
        // Only log an error when `has_overlay_to_draw()` is STILL true (avoids false positives on
        // natural startup-toast timeout where `has_visible_hud()` flipped false inside `tick_animations`).
        if !ov_ok
            && karma_dx12::has_overlay_to_draw()
            && !DIAG_OVERLAY_FAIL_LOGGED.swap(true, Ordering::Relaxed)
        {
            proxy_log(&format!(
                "[KARMA DX12] ERROR: record_present_overlay returned false (raw_fmt={} norm_fmt={} size={}x{} back_idx={} sl_back={})",
                desc.Format.0, format.0, size.0, size.1, back_idx, sl_back_unwrapped
            ));
        }
        drew |= ov_ok;
    }

    let mut b_out = transition_barrier(&back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PRESENT);
    unsafe {
        ctx.cmd_list.ResourceBarrier(std::slice::from_ref(&b_out));
        std::mem::ManuallyDrop::drop(&mut (*b_out.Anonymous.Transition).pResource);
    }

    let close_res = unsafe { ctx.cmd_list.Close() };
    if let Err(ref e) = close_res {
        if !DIAG_CLOSE_ERR_LOGGED.swap(true, Ordering::Relaxed) {
            proxy_log(&format!("[KARMA DX12] ERROR: CommandList.Close failed: {e}"));
        }
    }
    if want_overlay && !DIAG_FIRST_DRAW_LOGGED.swap(true, Ordering::Relaxed) {
        proxy_log(&format!(
            "[KARMA DX12] First overlay composite: sc=0x{:X} back_idx={} fmt={}->{} size={}x{} sl_back={} drew={} close_ok={}",
            sc_raw as usize,
            back_idx,
            desc.Format.0,
            format.0,
            size.0,
            size.1,
            sl_back_unwrapped,
            drew,
            close_res.is_ok(),
        ));
    }
    if want_overlay && karma_dx12::is_open() && !DIAG_FIRST_MENU_OPEN_DRAW_LOGGED.swap(true, Ordering::Relaxed) {
        proxy_log(&format!(
            "[KARMA DX12] First open-menu frame drawn: sc=0x{:X} back_idx={} fmt={}->{} size={}x{} drew={} close_ok={}",
            sc_raw as usize,
            back_idx,
            desc.Format.0,
            format.0,
            size.0,
            size.1,
            drew,
            close_res.is_ok(),
        ));
    }
    let composited = close_res.is_ok() && drew;
    if composited {
        let lists: [Option<ID3D12CommandList>; 1] = [Some(ctx.cmd_list.clone().into())];
        unsafe { ctx.queue.ExecuteCommandLists(&lists) };
        let next_val = ctx.fence_val.wrapping_add(1).max(1);
        // Only commit `fence_val` / `alloc_fence[slot]` if `Signal` succeeded; otherwise a TDR or
        // interposer queue reset could leave `alloc_fence` waiting on an unsignaled fence forever!
        if unsafe { ctx.queue.Signal(&ctx.fence, next_val) }.is_ok() {
            ctx.fence_val = next_val;
            ctx.alloc_fence[slot] = next_val;
            ctx.frame_idx = ctx.frame_idx.wrapping_add(1);
        }
        ctx.reset_retired_other_allocs(slot);
    }
    CompositeOutcome {
        matched: true,
        ctx_key: key,
        count_fps: want_fps && composited,
    }
}

/// Hybrid sleep + micro-spin frame pacer honoring KARMA's universal Frame Rate Cap
/// across every DirectX 12 title. Called after `Present` with zero locks held.
fn pace_fps_cap() {
    let cap = karma_dx12::fps_cap();
    if cap == 0 {
        LAST_FRAME_END.with(|c| {
            if c.get().is_some() {
                c.set(None);
            }
        });
        return;
    }
    let target = Duration::from_nanos(1_000_000_000 / u64::from(cap.max(1)));
    let now = Instant::now();
    let prev = LAST_FRAME_END.with(|c| c.get());
    if let Some(prev) = prev {
        let deadline = prev + target;
        if deadline > now {
            let rem = deadline - now;
            if rem > Duration::from_millis(2) {
                std::thread::sleep(rem - Duration::from_millis(2));
            }
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
        }
    }
    LAST_FRAME_END.with(|c| c.set(Some(Instant::now())));
}

unsafe extern "system" fn hooked_present(
    this: *mut c_void,
    sync_interval: u32,
    flags: u32,
) -> HRESULT {
    if this.is_null() {
        return HRESULT(-2147467261i32);
    }
    let vt_key = unsafe { *(this as *const usize) };
    let orig_ptr = if FAST_PRESENT_VT.load(Ordering::Acquire) == vt_key {
        FAST_PRESENT_FN.load(Ordering::Relaxed)
    } else {
        vtable_hooks()
            .lock()
            .ok()
            .and_then(|h| h.sc_present.get(&vt_key).copied())
            .unwrap_or(0)
    };
    if orig_ptr == 0
        || orig_ptr == hooked_present as *const () as usize
        || addr_in_self_module(orig_ptr)
    {
        return HRESULT(-2147467259i32);
    }
    let Some(_vt_guard) = VtableCallGuard::try_enter(
        DxgiVtableHookKind::Present,
        this as usize,
        orig_ptr,
        present_vtable_call_tag(sync_interval, flags, 0),
    ) else {
        return HRESULT(0); // S_OK: break corrupted overlay/interposer vtable cycle cleanly on hop #1
    };
    let orig: PresentFn = unsafe { std::mem::transmute(orig_ptr) };

    let is_non_presenting = is_non_presenting_flags(flags);
    let was_in = IN_PRESENT.with(|c| c.get());
    let is_fg_worker = !was_in && !is_non_presenting && current_thread_is_fg_worker();
    // Frame-gen presenter thread presenting the INNER real swapchain while a DIFFERENT non-worker
    // thread is actively compositing our outer swapchain: hand straight through.
    if is_fg_worker && fg_worker_present_should_passthrough(true) {
        return unsafe { orig(this, sync_interval, flags) };
    }
    if !was_in
        && !is_non_presenting
        && LATE_ATTACH_STATE.load(Ordering::Acquire) == LateAttachState::HooksInstalled as u8
    {
        try_late_register_swapchain_on_present(this);
        if LATE_ATTACH_STATE.load(Ordering::Acquire) != LateAttachState::Attached as u8 {
            return unsafe { orig(this, sync_interval, flags) };
        }
    }
    let mut outcome = CompositeOutcome::NONE;
    if !was_in && !is_non_presenting {
        IN_PRESENT.with(|c| c.set(true));
        outcome = composite_on_swapchain(this);
        if outcome.matched && !is_fg_worker {
            note_nonworker_present();
        }
        if !outcome.matched {
            IN_PRESENT.with(|c| c.set(false));
        }
    }
    let hr = unsafe { orig(this, sync_interval, flags) };
    if outcome.matched {
        IN_PRESENT.with(|c| c.set(was_in));
    }
    if outcome.count_fps && is_presented_hresult(hr.0) {
        record_primary_present_fps(this as usize, outcome.ctx_key);
    }
    if !was_in && !is_non_presenting && is_presented_hresult(hr.0) {
        pace_fps_cap();
    }
    hr
}

unsafe extern "system" fn hooked_present1(
    this: *mut c_void,
    sync_interval: u32,
    flags: u32,
    present_params: *const DXGI_PRESENT_PARAMETERS,
) -> HRESULT {
    if this.is_null() {
        return HRESULT(-2147467261i32);
    }
    let vt_key = unsafe { *(this as *const usize) };
    let orig_ptr = if FAST_PRESENT1_VT.load(Ordering::Acquire) == vt_key {
        FAST_PRESENT1_FN.load(Ordering::Relaxed)
    } else {
        vtable_hooks()
            .lock()
            .ok()
            .and_then(|h| h.sc_present1.get(&vt_key).copied())
            .unwrap_or(0)
    };
    if orig_ptr == 0
        || orig_ptr == hooked_present1 as *const () as usize
        || addr_in_self_module(orig_ptr)
    {
        return HRESULT(-2147467259i32);
    }
    let Some(_vt_guard) = VtableCallGuard::try_enter(
        DxgiVtableHookKind::Present1,
        this as usize,
        orig_ptr,
        present_vtable_call_tag(sync_interval, flags, present_params as usize),
    ) else {
        return HRESULT(0); // S_OK: break corrupted overlay/interposer vtable cycle cleanly on hop #1
    };
    let orig: Present1Fn = unsafe { std::mem::transmute(orig_ptr) };

    let is_non_presenting = is_non_presenting_flags(flags);
    let was_in = IN_PRESENT.with(|c| c.get());
    let is_fg_worker = !was_in && !is_non_presenting && current_thread_is_fg_worker();
    if is_fg_worker && fg_worker_present_should_passthrough(true) {
        return unsafe { orig(this, sync_interval, flags, present_params) };
    }
    if !was_in
        && !is_non_presenting
        && LATE_ATTACH_STATE.load(Ordering::Acquire) == LateAttachState::HooksInstalled as u8
    {
        try_late_register_swapchain_on_present(this);
        if LATE_ATTACH_STATE.load(Ordering::Acquire) != LateAttachState::Attached as u8 {
            return unsafe { orig(this, sync_interval, flags, present_params) };
        }
    }
    let mut outcome = CompositeOutcome::NONE;
    if !was_in && !is_non_presenting {
        IN_PRESENT.with(|c| c.set(true));
        outcome = composite_on_swapchain(this);
        if outcome.matched && !is_fg_worker {
            note_nonworker_present();
        }
        if !outcome.matched {
            IN_PRESENT.with(|c| c.set(false));
        }
    }
    let hr = unsafe { orig(this, sync_interval, flags, present_params) };
    if outcome.matched {
        IN_PRESENT.with(|c| c.set(was_in));
    }
    if outcome.count_fps && is_presented_hresult(hr.0) {
        record_primary_present_fps(this as usize, outcome.ctx_key);
    }
    if !was_in && !is_non_presenting && is_presented_hresult(hr.0) {
        pace_fps_cap();
    }
    hr
}

fn drain_swapchain_before_resize(sc_raw: *mut c_void) {
    let Ok(mut reg) = swapchains().lock() else {
        return;
    };
    if reg.ctxs.is_empty() {
        return;
    }
    // Resolve which `ID3D12Device`(s) own `sc_raw`:
    // 1. Registered/aliased swapchain key (`resolve_key`),
    // 2. Canonical `IDXGISwapChain3::GetDevice()` identity (catches unaliased XeFG / OptiScaler /
    //    Streamline internal swapchains),
    // 3. Fallback to draining ALL live contexts (ResizeBuffers is rare and non-hot-path).
    let mut target_dev_ptrs: Vec<usize> = Vec::new();
    if let Some(key) = reg.resolve_key(sc_raw)
        && let Some(dev_ptr) = reg.ctxs.get(&key).map(|c| c.device.as_raw() as usize)
    {
        target_dev_ptrs.push(dev_ptr);
    } else if let Some(sc_unk) = (unsafe { IUnknown::from_raw_borrowed(&sc_raw) })
        && let Ok(sc3) = sc_unk.cast::<IDXGISwapChain3>()
        && let Ok(sc_dev) = (unsafe { sc3.GetDevice::<ID3D12Device>() })
    {
        let sc_dev_id = canon_d3d12_device_id(&sc_dev);
        for ctx in reg.ctxs.values() {
            if sc_dev_id != 0 && canon_d3d12_device_id(&ctx.device) == sc_dev_id {
                let dp = ctx.device.as_raw() as usize;
                if !target_dev_ptrs.contains(&dp) {
                    target_dev_ptrs.push(dp);
                }
            }
        }
    }
    if target_dev_ptrs.is_empty() {
        for ctx in reg.ctxs.values() {
            let dp = ctx.device.as_raw() as usize;
            if !target_dev_ptrs.contains(&dp) {
                target_dev_ptrs.push(dp);
            }
        }
    }

    for drained_dev in target_dev_ptrs {
        let mut all_drained = true;
        for ctx in reg.ctxs.values_mut() {
            if (ctx.device.as_raw() as usize) == drained_dev {
                if ctx.wait_idle() || ctx.is_retired_or_removed() {
                    // Reset ALL command allocators & cmd_list so 0 internal D3D12 driver
                    // backbuffer references survive into `ResizeBuffers*` (`GH #98`)!
                    ctx.reset_command_objects_after_idle();
                } else {
                    all_drained = false;
                }
            }
        }
        if drained_dev != 0 && all_drained {
            // Keep `SWAPCHAINS` locked across resize cleanup so no concurrent Frame-Gen / Present
            // thread can submit work referencing old-resolution scratch/surface resources mid-drop!
            OVERLAY_IDLE_SINCE_FRAME.store(0, Ordering::Relaxed);
            POSTFX_IDLE_SINCE_FRAME.store(0, Ordering::Relaxed);
            karma_dx12::gpu::on_swapchain_resize(drained_dev);
            karma_dx12::d3d12_quad::on_swapchain_resize(drained_dev);
        }
    }
    if !reg.ctxs.values().any(|c| c.has_dirty_cmd_objs) {
        HAS_DIRTY_CMD_OBJS.store(false, Ordering::Release);
    }
}

unsafe extern "system" fn hooked_resize_buffers(
    this: *mut c_void,
    buffer_count: u32,
    width: u32,
    height: u32,
    new_format: DXGI_FORMAT,
    flags: u32,
) -> HRESULT {
    if this.is_null() {
        return HRESULT(-2147467261i32);
    }
    let vt_key = unsafe { *(this as *const usize) };
    let orig_ptr = vtable_hooks()
        .lock()
        .ok()
        .and_then(|h| h.sc_resize.get(&vt_key).copied())
        .unwrap_or(0);
    if orig_ptr == 0
        || orig_ptr == hooked_resize_buffers as *const () as usize
        || addr_in_self_module(orig_ptr)
    {
        return HRESULT(-2147467259i32);
    }
    let call_tag = resize_vtable_call_tag(buffer_count, width, height, new_format.0 as u32, flags);
    let Some(_vt_guard) = VtableCallGuard::try_enter(
        DxgiVtableHookKind::ResizeBuffers,
        this as usize,
        orig_ptr,
        call_tag,
    ) else {
        return HRESULT(-2147467259i32);
    };
    let (was_in, _in_guard) = TlsBoolGuard::enter(&IN_RESIZE);
    if !was_in {
        drain_swapchain_before_resize(this);
    }
    let orig: ResizeBuffersFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(this, buffer_count, width, height, new_format, flags) }
}

unsafe extern "system" fn hooked_resize_buffers1(
    this: *mut c_void,
    buffer_count: u32,
    width: u32,
    height: u32,
    new_format: DXGI_FORMAT,
    swapchain_flags: u32,
    p_creation_node_mask: *const u32,
    pp_present_queue: *const *mut c_void,
) -> HRESULT {
    if this.is_null() {
        return HRESULT(-2147467261i32);
    }
    let vt_key = unsafe { *(this as *const usize) };
    let orig_ptr = vtable_hooks()
        .lock()
        .ok()
        .and_then(|h| h.sc_resize1.get(&vt_key).copied())
        .unwrap_or(0);
    if orig_ptr == 0
        || orig_ptr == hooked_resize_buffers1 as *const () as usize
        || addr_in_self_module(orig_ptr)
    {
        return HRESULT(-2147467259i32);
    }
    let call_tag =
        resize_vtable_call_tag(buffer_count, width, height, new_format.0 as u32, swapchain_flags);
    let Some(_vt_guard) = VtableCallGuard::try_enter(
        DxgiVtableHookKind::ResizeBuffers1,
        this as usize,
        orig_ptr,
        call_tag,
    ) else {
        return HRESULT(-2147467259i32);
    };
    let (was_in, _in_guard) = TlsBoolGuard::enter(&IN_RESIZE);
    if !was_in {
        drain_swapchain_before_resize(this);
    }
    let orig: ResizeBuffers1Fn = unsafe { std::mem::transmute(orig_ptr) };
    let hr = unsafe {
        orig(
            this,
            buffer_count,
            width,
            height,
            new_format,
            swapchain_flags,
            p_creation_node_mask,
            pp_present_queue,
        )
    };
    // If `ResizeBuffers1` reassigned the swapchain's command queue (e.g. interposer / FG pacing),
    // update `ctx.queue` cleanly so subsequent overlay submits stay synchronized on the active queue!
    if !was_in && hr.is_ok() && !pp_present_queue.is_null() {
        let raw_q = proxy_safe_read::<*mut c_void>(pp_present_queue as usize)
            .unwrap_or(std::ptr::null_mut());
        if !raw_q.is_null()
            && let Some(unk) = (unsafe { IUnknown::from_raw_borrowed(&raw_q) })
        {
            let unwrapped_q = try_unwrap_streamline_iface(unk);
            let q_ref: &IUnknown = unwrapped_q.as_ref().unwrap_or(unk);
            if let Ok(new_q) = q_ref.cast::<ID3D12CommandQueue>()
                && unsafe { new_q.GetDesc().Type } == D3D12_COMMAND_LIST_TYPE_DIRECT
                && let Ok(mut reg) = swapchains().lock()
                && let Some(key) = reg.resolve_key(this)
                && let Some(ctx) = reg.ctxs.get_mut(&key)
                && new_q.as_raw() != ctx.queue.as_raw()
            {
                let _ = ctx.wait_idle();
                ctx.queue = new_q;
            }
        }
    }
    hr
}

// ---------------------------------------------------------------------------
// HWND Subclass for Smooth Mouse-Wheel Scrolling & Open-Menu Key Suppression
// ---------------------------------------------------------------------------

static ORIG_WNDPROCS: OnceLock<Mutex<HashMap<usize, isize>>> = OnceLock::new();
static FAST_WNDPROC_HWND: AtomicUsize = AtomicUsize::new(0);
static FAST_WNDPROC_FN: AtomicUsize = AtomicUsize::new(0);

/// Exact `DOWN`/`UP` pairing bitmaps for `proxy_wndproc` and `RawInput` so keys/mouse buttons
/// held BEFORE opening KARMA (even with `Block ALL Game Input While Menu Open = ON`) ALWAYS
/// deliver their release (`WM_KEYUP` / `WM_*BUTTONUP` / `RI_KEY_BREAK` / `RI_MOUSE_*_UP`) cleanly!
static WNDPROC_SWALLOWED_VKS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static WNDPROC_SWALLOWED_MOUSE_BTNS: AtomicU32 = AtomicU32::new(0);
static PEEK_SWALLOWED_VKS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static RAWINPUT_SWALLOWED_VKS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static RAWINPUT_SWALLOWED_MOUSE_BTNS: AtomicU32 = AtomicU32::new(0);

#[inline]
fn mark_vk_bit(table: &[AtomicU64; 4], vk: u32) {
    if vk < 256 {
        table[(vk >> 6) as usize].fetch_or(1u64 << (vk & 63), Ordering::Relaxed);
    }
}

#[inline]
fn take_vk_bit(table: &[AtomicU64; 4], vk: u32) -> bool {
    if vk >= 256 {
        return false;
    }
    let bit = 1u64 << (vk & 63);
    (table[(vk >> 6) as usize].fetch_and(!bit, Ordering::Relaxed) & bit) != 0
}

fn clear_all_swallowed_input_bitmaps() {
    for w in &WNDPROC_SWALLOWED_VKS {
        w.store(0, Ordering::Relaxed);
    }
    WNDPROC_SWALLOWED_MOUSE_BTNS.store(0, Ordering::Relaxed);
    for w in &PEEK_SWALLOWED_VKS {
        w.store(0, Ordering::Relaxed);
    }
    for w in &RAWINPUT_SWALLOWED_VKS {
        w.store(0, Ordering::Relaxed);
    }
    RAWINPUT_SWALLOWED_MOUSE_BTNS.store(0, Ordering::Relaxed);
    for w in &SDL_SWALLOWED_SCANCODES {
        w.store(0, Ordering::Relaxed);
    }
    SDL_SWALLOWED_PAD_BTNS.store(0, Ordering::Relaxed);
    SDL_SWALLOWED_MOUSE_BTNS.store(0, Ordering::Relaxed);
    SDL_SWALLOWED_JOY_BTNS.store(0, Ordering::Relaxed);
    SDL_SWALLOWED_JOY_HAT.store(false, Ordering::Relaxed);
    for slot in &SDL_PAD_MASKS {
        slot.store(0, Ordering::Relaxed);
    }
    for ts in &SDL_PAD_LAST_SEEN_MS {
        ts.store(0, Ordering::Relaxed);
    }
}

fn orig_wndprocs() -> &'static Mutex<HashMap<usize, isize>> {
    ORIG_WNDPROCS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remove_wndproc_entry(hwnd_key: usize) -> isize {
    let mut prev = 0isize;
    let mut remaining: Option<(usize, isize)> = None;
    if let Ok(mut map) = orig_wndprocs().lock() {
        prev = map.remove(&hwnd_key).unwrap_or(0);
        if let Some((&k, &v)) = map.iter().next() {
            remaining = Some((k, v));
        }
    }
    if FAST_WNDPROC_HWND.load(Ordering::Acquire) == hwnd_key {
        let fast = FAST_WNDPROC_FN.load(Ordering::Relaxed) as isize;
        if let Some((next_hwnd, next_fn)) = remaining {
            FAST_WNDPROC_FN.store(next_fn as usize, Ordering::Relaxed);
            FAST_WNDPROC_HWND.store(next_hwnd, Ordering::Release);
            karma_dx12::set_swapchain_hwnd(next_hwnd);
        } else {
            FAST_WNDPROC_HWND.store(0, Ordering::Release);
            FAST_WNDPROC_FN.store(0, Ordering::Relaxed);
            karma_dx12::set_swapchain_hwnd(0);
        }
        if prev == 0 {
            prev = fast;
        }
    }
    prev
}

fn install_wheel_subclass(hwnd: HWND) {
    let key = hwnd as usize;
    let Ok(mut map) = orig_wndprocs().lock() else {
        return;
    };
    if map.contains_key(&key) {
        return;
    }
    let self_wndproc = proxy_wndproc as *const () as isize;
    let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, self_wndproc) };
    if prev != 0 && prev != self_wndproc {
        map.insert(key, prev);
        karma_dx12::set_swapchain_hwnd(key);
        if FAST_WNDPROC_HWND.load(Ordering::Relaxed) == 0 {
            FAST_WNDPROC_FN.store(prev as usize, Ordering::Relaxed);
            FAST_WNDPROC_HWND.store(key, Ordering::Release);
        }
    }
}

#[inline]
fn wndproc_mouse_btn_bit(msg: u32, wparam: WPARAM) -> Option<(u32, bool)> {
    // Returns `(bit_mask, is_up)` for Win32 mouse button messages so `UP` events for buttons
    // pressed BEFORE opening KARMA ALWAYS pass through to the game (zero stuck aim/fire!).
    match msg {
        0x0201 | 0x0203 => Some((1 << 0, false)), // WM_LBUTTONDOWN / WM_LBUTTONDBLCLK
        0x0202 => Some((1 << 0, true)),           // WM_LBUTTONUP
        0x0204 | 0x0206 => Some((1 << 1, false)), // WM_RBUTTONDOWN / WM_RBUTTONDBLCLK
        0x0205 => Some((1 << 1, true)),           // WM_RBUTTONUP
        0x0207 | 0x0209 => Some((1 << 2, false)), // WM_MBUTTONDOWN / WM_MBUTTONDBLCLK
        0x0208 => Some((1 << 2, true)),           // WM_MBUTTONUP
        0x020B | 0x020D => {
            let xbtn = ((wparam >> 16) & 0xFFFF) as u32;
            Some((if xbtn == 2 { 1 << 4 } else { 1 << 3 }, false))
        }
        0x020C => {
            let xbtn = ((wparam >> 16) & 0xFFFF) as u32;
            Some((if xbtn == 2 { 1 << 4 } else { 1 << 3 }, true))
        }
        _ => None,
    }
}

unsafe extern "system" fn proxy_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const WM_ACTIVATE: u32 = 0x0006;
    const WM_SETFOCUS: u32 = 0x0007;
    const WM_KILLFOCUS: u32 = 0x0008;
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_DEADCHAR: u32 = 0x0103;
    const WM_SYSDEADCHAR: u32 = 0x0107;
    const WM_UNICHAR: u32 = 0x0109;

    // Clean up our `ORIG_WNDPROCS` entry when the HWND is destroyed so reused HWND values
    // never dispatch to a stale WndProc and long sessions never leak map entries.
    if msg == WM_NCDESTROY {
        let prev = remove_wndproc_entry(hwnd as usize);
        if prev != 0 {
            let f: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
                unsafe { std::mem::transmute(prev) };
            return unsafe { CallWindowProcW(Some(f), hwnd, msg, wparam, lparam) };
        }
        return 0;
    }

    // Alt+Tab / focus-loss safety: ALWAYS clear swallowed key/mouse bitmaps & KARMA's edge/repeat
    // state and forward focus messages verbatim so neither KARMA nor the host game sticks keys!
    if msg == WM_KILLFOCUS || (msg == WM_ACTIVATE && (wparam & 0xFFFF) == 0) {
        clear_all_swallowed_input_bitmaps();
        karma_dx12::notify_focus_lost();
    } else if msg == WM_SETFOCUS || (msg == WM_ACTIVATE && (wparam & 0xFFFF) != 0) {
        karma_dx12::set_swapchain_focus_active(true);
    }

    if msg == WM_MOUSEWHEEL {
        if karma_dx12::is_open() {
            let delta = ((wparam >> 16) as u16) as i16 as i32;
            karma_dx12::notify_mouse_wheel(delta);
            return 0;
        }
        if karma_dx12::spooner_cam_closed_capture_active() {
            let delta = ((wparam >> 16) as u16) as i16 as i32;
            karma_dx12::notify_spooner_wheel(delta);
            return 0;
        }
        if karma_dx12::is_spooner_or_detached_cam_active() {
            return 0;
        }
        if karma_dx12::telekinesis_wheel_capture_active() {
            let delta = ((wparam >> 16) as u16) as i16 as i32;
            karma_dx12::notify_telekinesis_wheel(delta);
            return 0;
        }
    }
    if let Some((btn_bit, is_up)) = wndproc_mouse_btn_bit(msg, wparam) {
        if is_up {
            if btn_bit == (1 << 0) && karma_dx12::spooner_lmb_held() {
                karma_dx12::notify_spooner_lmb(false);
            }
            // ONLY swallow `WM_*BUTTONUP` if we swallowed its matching `DOWN` (zero stuck buttons!).
            if (WNDPROC_SWALLOWED_MOUSE_BTNS.fetch_and(!btn_bit, Ordering::Relaxed) & btn_bit) != 0 {
                return 0;
            }
        } else if karma_dx12::spooner_cam_closed_capture_active()
            && (btn_bit == (1 << 0) || btn_bit == (1 << 1))
        {
            WNDPROC_SWALLOWED_MOUSE_BTNS.fetch_or(btn_bit, Ordering::Relaxed);
            if btn_bit == (1 << 0) {
                karma_dx12::notify_spooner_lmb(true);
            } else {
                karma_dx12::notify_spooner_rmb_click();
            }
            return 0;
        } else if karma_dx12::blocks_game_all_analog_and_mouse()
            || karma_dx12::is_spooner_or_detached_cam_active()
        {
            WNDPROC_SWALLOWED_MOUSE_BTNS.fetch_or(btn_bit, Ordering::Relaxed);
            return 0;
        }
    } else if matches!(msg, 0x0200 | 0x020A | 0x020E)
        && (karma_dx12::blocks_game_all_analog_and_mouse()
            || karma_dx12::is_spooner_or_detached_cam_active())
    {
        return 0;
    }
    if msg == WM_SETFOCUS
        || (matches!(msg, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP)
            && (wparam & 0xFFFF) == 0x14)
    {
        if let Some(gks) = resolve_real_user32_get_key_state() {
            // SAFETY: UI-thread query of unhooked `user32!GetKeyState(VK_CAPITAL)`.
            karma_dx12::note_caps_lock_state(unsafe { (gks(0x14) & 1) != 0 });
        }
    }
    if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let vk = (wparam & 0xFFFF) as u32;
        let alt_mod = is_win32_alt_modified_key_msg(msg, vk, lparam, is_real_alt_held());
        // GH #156: NEVER trigger a hotkey or swallow Windows `Alt+F4` (`VK_F4 = 0x73`),
        // even when `open_key_vk == F4`, `detached_cam_hotkey_vk == F4`, or menu/text prompt is open!
        if !(vk == 0x73 && alt_mod) {
            let open_vk = karma_dx12::open_key_vk();
            // Forward fresh (non-repeat) non-Alt open-key edges directly from the game's HWND so
            // the toggle key works reliably even on `< 8 ms` taps or unusual focus setups!
            if !alt_mod && open_vk != 0 && vk == open_vk && ((lparam as usize) & (1usize << 30)) == 0 {
                let ctrl_held = resolve_real_user32_get_key_state()
                    .is_some_and(|gks| unsafe { gks(0x11) < 0 });
                karma_dx12::notify_wndproc_open_key(ctrl_held);
                if !DIAG_OPEN_KEY_SEEN_LOGGED.swap(true, Ordering::Relaxed) {
                    proxy_log(&format!(
                        "[KARMA DX12] Open key WM_KEYDOWN seen on hwnd=0x{:X} (vk=0x{vk:02X}, ctrl={ctrl_held}).",
                        hwnd as usize,
                    ));
                }
            }
            if !(alt_mod && open_vk != 0 && vk == open_vk && !karma_dx12::is_open())
                && karma_dx12::blocks_game_vk(vk)
            {
                mark_vk_bit(&WNDPROC_SWALLOWED_VKS, vk);
                return 0;
            }
        }
    } else if matches!(msg, WM_KEYUP | WM_SYSKEYUP) {
        let vk = (wparam & 0xFFFF) as u32;
        let alt_mod = is_win32_alt_modified_key_msg(msg, vk, lparam, is_real_alt_held());
        let open_vk = karma_dx12::open_key_vk();
        // Exact `DOWN`/`UP` pairing: pre-open held keys and `Alt+F4` / `Alt+<open_vk>` ALWAYS
        // deliver `UP` cleanly, while plain open-key `UP` is always swallowed!
        if !(vk == 0x73 && alt_mod)
            && (take_vk_bit(&WNDPROC_SWALLOWED_VKS, vk) || (!alt_mod && open_vk != 0 && vk == open_vk))
        {
            return 0;
        }
    }
    if matches!(
        msg,
        WM_CHAR | WM_SYSCHAR | WM_DEADCHAR | WM_SYSDEADCHAR | WM_UNICHAR
    ) && karma_dx12::blocks_game_char()
    {
        // Forward synthetic/Unicode-keyboard (`scancode == 0`, e.g. Touch Keyboard / Steam Deck)
        // `WM_CHAR` directly into the active text prompt without double-typing physical keys!
        if msg == WM_CHAR
            && (((lparam as usize) >> 16) & 0xFF) == 0
            && let Some(ch) = char::from_u32((wparam & 0xFFFF) as u32)
        {
            karma_dx12::push_synthetic_text_char(ch);
        }
        return 0;
    }
    let key = hwnd as usize;
    let prev = if FAST_WNDPROC_HWND.load(Ordering::Acquire) == key {
        FAST_WNDPROC_FN.load(Ordering::Relaxed) as isize
    } else {
        orig_wndprocs()
            .lock()
            .ok()
            .and_then(|m| m.get(&key).copied())
            .unwrap_or(0)
    };
    if prev != 0 {
        let f: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
            unsafe { std::mem::transmute(prev) };
        return unsafe { CallWindowProcW(Some(f), hwnd, msg, wparam, lparam) };
    }
    0
}

fn resolve_real_user32_get_key_state() -> Option<GetKeyStateFn> {
    // Always resolve genuine `user32.dll!GetKeyState` directly (never routing through
    // `ORIG_GET_KEY_STATE` which could belong to a third-party IAT hook!).
    static FN: OnceLock<Option<GetKeyStateFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let h = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if h.is_null() {
            return None;
        }
        GetProcAddress(h, b"GetKeyState\0".as_ptr()).and_then(|p| {
            let addr = p as usize;
            if addr == 0 || addr_in_self_module(addr) {
                None
            } else {
                Some(std::mem::transmute::<usize, GetKeyStateFn>(addr))
            }
        })
    })
}

fn resolve_real_user32_get_async_key_state() -> Option<GetAsyncKeyStateFn> {
    static FN: OnceLock<Option<GetAsyncKeyStateFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let h = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if h.is_null() {
            return None;
        }
        GetProcAddress(h, b"GetAsyncKeyState\0".as_ptr()).and_then(|p| {
            let addr = p as usize;
            if addr == 0 || addr_in_self_module(addr) {
                None
            } else {
                Some(std::mem::transmute::<usize, GetAsyncKeyStateFn>(addr))
            }
        })
    })
}

/// Returns `true` when `Alt` (`VK_MENU = 0x12`) is currently held according to unhooked Win32 state.
#[inline]
fn is_real_alt_held() -> bool {
    resolve_real_user32_get_async_key_state().is_some_and(|gaks| unsafe { gaks(0x12) < 0 })
        || resolve_real_user32_get_key_state().is_some_and(|gks| unsafe { gks(0x12) < 0 })
}

/// Returns `true` when `Alt` (`VK_MENU`) is associated with a Win32 key message:
/// `lparam` bit 29 (`KF_ALTDOWN`) is set, live `Alt` is held, or the message is
/// `WM_SYSKEYDOWN`/`WM_SYSKEYUP` for any key other than `VK_F10` (`0x79`)
/// (Windows delivers plain `F10` as `WM_SYSKEY*` with `KF_ALTDOWN == 0`).
#[inline]
fn is_win32_alt_modified_key_msg(msg: u32, vk: u32, lparam: isize, live_alt_held: bool) -> bool {
    let kf_altdown = ((lparam as usize) & (1usize << 29)) != 0;
    let is_sys_non_f10 = matches!(msg, WM_SYSKEYDOWN | WM_SYSKEYUP) && vk != 0x79;
    kf_altdown || is_sys_non_f10 || live_alt_held
}

// ---------------------------------------------------------------------------
// Crash-Safe Host PE IAT & Dynamic GetProcAddress Input Hooks
// (Win32 + RawInput + XInput + HID + SDL3/SDL2 Universal Menu Isolation)
// ---------------------------------------------------------------------------

static INPUT_IAT_LOGGED: Once = Once::new();

static ORIG_GET_ASYNC_KEY_STATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_GET_KEY_STATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_GET_KEYBOARD_STATE: AtomicUsize = AtomicUsize::new(0);

/// Maximum nested Win32/input hook depth per thread before breaking potential mutual recursion
/// with third-party overlay/wrapper detours (normal nested `PeekMessageW -> WndProc ->
/// PeekMessageW -> GetKeyState` calls stay at depth `<= 4`, while infinite mutual recursion
/// terminates cleanly at depth `12` instead of crashing with `0xC00000FD` `STATUS_STACK_OVERFLOW`!).
const MAX_HOOK_REENTRY_DEPTH: u8 = 12;

thread_local! {
    static HOOK_REENTRY_DEPTH: Cell<u8> = const { Cell::new(0) };
    static IN_GET_PROC_ADDR_HOOK: Cell<bool> = const { Cell::new(false) };
}

struct HookDepthGuard;

impl HookDepthGuard {
    #[inline]
    fn try_enter() -> Option<Self> {
        HOOK_REENTRY_DEPTH.with(|d| {
            let cur = d.get();
            if cur >= MAX_HOOK_REENTRY_DEPTH {
                None
            } else {
                d.set(cur + 1);
                Some(Self)
            }
        })
    }
}

impl Drop for HookDepthGuard {
    #[inline]
    fn drop(&mut self) {
        HOOK_REENTRY_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

struct GetProcAddrHookGuard;

impl GetProcAddrHookGuard {
    #[inline]
    fn try_enter() -> Option<Self> {
        IN_GET_PROC_ADDR_HOOK.with(|flag| {
            if flag.get() {
                None
            } else {
                flag.set(true);
                Some(Self)
            }
        })
    }
}

impl Drop for GetProcAddrHookGuard {
    #[inline]
    fn drop(&mut self) {
        IN_GET_PROC_ADDR_HOOK.with(|flag| flag.set(false));
    }
}

/// Fast canonical Win64 user-mode pointer guard (`>= 64 KiB`, `<= 0x0000_7FFF_FFFF_FFFF`).
/// Rejects null, small integer sentinels (`0x0001..=0xFFFF`), and non-canonical/kernel pointers
/// in 2 instructions (~0.3 ns) without syscalls. Never pass opaque Win32 `HANDLE` values here!
#[inline]
const fn is_valid_user_ptr(addr: usize) -> bool {
    addr >= 0x10000 && addr <= 0x0000_7FFF_FFFF_FFFF
}

/// Live (uncached) `VirtualQuery` page-permission validation across `[addr, addr + len)` that
/// preserves the calling thread's `GetLastError()` verbatim. Guards variable-length and async
/// caller buffers (`OVERLAPPED` HID buffers, `HidP_GetUsages` arrays, `SDL_PeepEvents`,
/// `SDL_GetKeyboardState`, `GetRawInputBuffer`) against freed/unmapped memory (`0xC0000005` /
/// `0xC0000374`) without adding syscalls to idle non-HID hot paths.
fn proxy_vm_range_valid(addr: usize, len: usize, need_write: bool) -> bool {
    if !is_valid_user_ptr(addr) || len == 0 {
        return false;
    }
    let Some(end) = addr.checked_add(len) else {
        return false;
    };
    if end > 0x0000_8000_0000_0000 {
        return false;
    }
    let saved_err = unsafe { GetLastError() };
    let mut cur = addr;
    let mut ok = true;
    while cur < end {
        let mut mbi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `VirtualQuery` inspects VM metadata without dereferencing `cur`.
        let n = unsafe {
            VirtualQuery(
                cur as *const c_void,
                &mut mbi,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if n == 0 || mbi.State != MEM_COMMIT || mbi.RegionSize == 0 {
            ok = false;
            break;
        }
        let prot = mbi.Protect;
        if (prot & (PAGE_NOACCESS | PAGE_GUARD)) != 0 {
            ok = false;
            break;
        }
        let is_writable = (prot
            & (PAGE_READWRITE
                | PAGE_WRITECOPY
                | PAGE_EXECUTE_READWRITE
                | PAGE_EXECUTE_WRITECOPY))
            != 0;
        let is_readable = is_writable || (prot & (PAGE_READONLY | PAGE_EXECUTE_READ)) != 0;
        if (need_write && !is_writable) || !is_readable {
            ok = false;
            break;
        }
        let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
        if region_end <= cur {
            ok = false;
            break;
        }
        cur = region_end;
    }
    unsafe {
        SetLastError(saved_err);
    }
    ok
}

/// Zero-allocation, zero-TLS, loader-lock-safe memory reader backed directly by uncached
/// `VirtualQuery` (`proxy_vm_range_valid`). Preserves `GetLastError()` verbatim and NEVER
/// touches `karma_dx12::trainer::safe_read`'s `PAGE_VALIDITY_CACHE` (`Box::new` + Rust TLS
/// destructor registration), making it 100% safe inside `DllMain`, IAT patching, and vtable hooks!
#[inline]
fn proxy_safe_read<T: Copy>(addr: usize) -> Option<T> {
    let sz = std::mem::size_of::<T>();
    if sz == 0 || !proxy_vm_range_valid(addr, sz, false) {
        return None;
    }
    // SAFETY: `proxy_vm_range_valid` verified `[addr, addr + sz)` is committed and readable.
    Some(unsafe { std::ptr::read_unaligned(addr as *const T) })
}
static ORIG_GET_RAW_INPUT_DATA: AtomicUsize = AtomicUsize::new(0);
static ORIG_GET_RAW_INPUT_BUFFER: AtomicUsize = AtomicUsize::new(0);
static ORIG_PEEK_MESSAGE_W: AtomicUsize = AtomicUsize::new(0);
static ORIG_PEEK_MESSAGE_A: AtomicUsize = AtomicUsize::new(0);
static ORIG_GET_MESSAGE_W: AtomicUsize = AtomicUsize::new(0);
static ORIG_GET_MESSAGE_A: AtomicUsize = AtomicUsize::new(0);
static ORIG_WINMM_JOY_GET_POS_EX: AtomicUsize = AtomicUsize::new(0);
static ORIG_GET_PROC_ADDRESS: AtomicUsize = AtomicUsize::new(0);
static ORIG_XINPUT_1_4: AtomicUsize = AtomicUsize::new(0);
static ORIG_XINPUT_1_4_EX: AtomicUsize = AtomicUsize::new(0);
static ORIG_XINPUT_9_1_0: AtomicUsize = AtomicUsize::new(0);
static ORIG_XINPUT_1_3: AtomicUsize = AtomicUsize::new(0);
static ORIG_XINPUT_1_3_EX: AtomicUsize = AtomicUsize::new(0);
static ORIG_XINPUT_DYN_0: AtomicUsize = AtomicUsize::new(0);
static ORIG_XINPUT_DYN_1: AtomicUsize = AtomicUsize::new(0);
static ORIG_HIDP_GET_USAGE_VALUE: AtomicUsize = AtomicUsize::new(0);
static ORIG_HIDP_GET_USAGES: AtomicUsize = AtomicUsize::new(0);
static ORIG_HIDD_GET_ATTRIBUTES: AtomicUsize = AtomicUsize::new(0);
static ORIG_HIDD_GET_INPUT_REPORT: AtomicUsize = AtomicUsize::new(0);
static ORIG_CREATE_FILE_W: AtomicUsize = AtomicUsize::new(0);
static ORIG_CREATE_FILE_A: AtomicUsize = AtomicUsize::new(0);
static ORIG_READ_FILE: AtomicUsize = AtomicUsize::new(0);
static ORIG_GET_OVERLAPPED_RESULT: AtomicUsize = AtomicUsize::new(0);
static ORIG_GET_OVERLAPPED_RESULT_EX: AtomicUsize = AtomicUsize::new(0);
static ORIG_CANCEL_IO: AtomicUsize = AtomicUsize::new(0);
static ORIG_CANCEL_IO_EX: AtomicUsize = AtomicUsize::new(0);
static ORIG_CLOSE_HANDLE: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL3_GET_GAMEPAD_BUTTON: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL2_GET_GAMEPAD_BUTTON: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL3_GET_GAMEPAD_AXIS: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL2_GET_GAMEPAD_AXIS: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL3_GET_JOYSTICK_HAT: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL2_GET_JOYSTICK_HAT: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL3_GET_JOYSTICK_BUTTON: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL2_GET_JOYSTICK_BUTTON: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL3_GET_JOYSTICK_AXIS: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL2_GET_JOYSTICK_AXIS: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL_GET_MOUSE_STATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL_GET_REL_MOUSE_STATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL3_POLL_EVENT: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL2_POLL_EVENT: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL3_PEEP_EVENTS: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL2_PEEP_EVENTS: AtomicUsize = AtomicUsize::new(0);
static ORIG_SDL_GET_KEYBOARD_STATE: AtomicUsize = AtomicUsize::new(0);
static ORIG_DXGI_CREATE_FACTORY: AtomicUsize = AtomicUsize::new(0);
static ORIG_DXGI_CREATE_FACTORY1: AtomicUsize = AtomicUsize::new(0);
static ORIG_DXGI_CREATE_FACTORY2: AtomicUsize = AtomicUsize::new(0);

/// Tracks swallowed `KEY_DOWN` scancodes (`0..512`) so matching `KEY_UP` events are also
/// swallowed while keys held BEFORE the menu opened still deliver their `KEY_UP` cleanly!
static SDL_SWALLOWED_SCANCODES: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
/// Tracks swallowed `GAMEPAD_BUTTON_DOWN` buttons (`0..32`) for exact `DOWN`/`UP` pairing.
static SDL_SWALLOWED_PAD_BTNS: AtomicU32 = AtomicU32::new(0);
/// Tracks swallowed `MOUSE_BUTTON_DOWN` buttons (`0..32`) for exact `DOWN`/`UP` pairing.
static SDL_SWALLOWED_MOUSE_BTNS: AtomicU32 = AtomicU32::new(0);
/// Tracks swallowed `JOYSTICK_BUTTON_DOWN` buttons (`0..64`) for exact `DOWN`/`UP` pairing.
static SDL_SWALLOWED_JOY_BTNS: AtomicU64 = AtomicU64::new(0);
/// Tracks whether a non-centered `SDL_EVENT_JOYSTICK_HAT_MOTION` was swallowed so centered (`0`)
/// releases for hats held BEFORE menu open still pass through cleanly!
static SDL_SWALLOWED_JOY_HAT: AtomicBool = AtomicBool::new(false);
/// Lock-free 4-slot per-handle SDL gamepad button state table with 1 s stale-handle recycling so
/// hosts polling multiple SDL controllers (or BT sleep/wake reconnecting with new `SDL_Gamepad*`
/// pointers) never exhaust slots or flip-flop `HOST_SDL_BUTTONS`!
static SDL_PAD_HANDLES: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static SDL_PAD_MASKS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static SDL_PAD_LAST_SEEN_MS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static PROXY_EPOCH: OnceLock<Instant> = OnceLock::new();
const SDL_PAD_HANDLE_STALE_MS: u64 = 1000;

#[inline]
fn proxy_monotonic_ms() -> u64 {
    (PROXY_EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64).saturating_add(1)
}

/// Lock-free deduplication table of PE module bases and installed IAT hook phases:
/// `MODULE_PHASE_CORE` (KBM/window/loader/DXGI, safe in `DllMain`) vs `MODULE_PHASE_CTRL`
/// (XInput/HID/CreateFile/ReadFile/CloseHandle/SDL-gamepad, installed strictly outside `DllMain`
/// and skipped completely when `controller_support = false`, `#60`).
const MODULE_PHASE_CORE: u8 = 1 << 0;
const MODULE_PHASE_CTRL: u8 = 1 << 1;
static HOOKED_MODULE_BASES: [AtomicUsize; 128] = [const { AtomicUsize::new(0) }; 128];
static HOOKED_MODULE_PHASES: [AtomicU8; 128] = [const { AtomicU8::new(0) }; 128];
/// Bitmask of `IatHookTarget` entries patched via PE IAT (safe to update in `DllMain`).
static HOOKED_TARGET_BITS: AtomicU64 = AtomicU64::new(0);
/// Bitmask of `IatHookTarget` entries intercepted dynamically via `hook_get_proc_address`.
static DYNAMIC_HOOK_BITS: AtomicU64 = AtomicU64::new(0);
static LAST_LOGGED_IAT_BITS: AtomicU64 = AtomicU64::new(0);
static LAST_LOGGED_DYN_BITS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// Per-thread shadow copy of SDL's keyboard state array used ONLY when menu/capture is open
    /// or `open_vk` is currently pressed (never mutates SDL's internal buffer; 0-copy when closed!).
    static SDL_KBD_SHADOW: UnsafeCell<[u8; 512]> = const { UnsafeCell::new([0u8; 512]) };
}

type GetAsyncKeyStateFn = unsafe extern "system" fn(i32) -> i16;
type GetKeyStateFn = unsafe extern "system" fn(i32) -> i16;
type GetKeyboardStateFn = unsafe extern "system" fn(*mut u8) -> i32;
type GetRawInputDataFn =
    unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut u32, u32) -> u32;
#[repr(C)]
struct WinMsg {
    hwnd: HWND,
    message: u32,
    _pad0: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    time: u32,
    pt_x: i32,
    pt_y: i32,
    _pad1: u32,
}

const _: () = assert!(std::mem::size_of::<WinMsg>() == 48);

type GetRawInputBufferFn = unsafe extern "system" fn(*mut c_void, *mut u32, u32) -> u32;
type PeekMessageFn = unsafe extern "system" fn(*mut WinMsg, HWND, u32, u32, u32) -> i32;
type GetMessageFn = unsafe extern "system" fn(*mut WinMsg, HWND, u32, u32) -> i32;
type WinmmJoyGetPosExFn = unsafe extern "system" fn(u32, *mut JoyInfoEx) -> u32;
type GetProcAddressFn = unsafe extern "system" fn(*mut c_void, *const u8) -> *mut c_void;
type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;
type HidPGetUsageValueFn = unsafe extern "system" fn(
    u32,
    u16,
    u16,
    u16,
    *mut u32,
    *mut c_void,
    *mut u8,
    u32,
) -> i32;
type HidPGetUsagesFn = unsafe extern "system" fn(
    u32,
    u16,
    u16,
    *mut u16,
    *mut u32,
    *mut c_void,
    *mut u8,
    u32,
) -> i32;
#[repr(C)]
struct HidDAttributes {
    size: u32,
    vendor_id: u16,
    product_id: u16,
    version_number: u16,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct WinOverlapped {
    internal: usize,
    internal_high: usize,
    offset_or_ptr: u64,
    h_event: *mut c_void,
}
#[repr(C)]
struct HidPValueCaps {
    usage_page: u16,
    report_id: u8,
    is_alias: u8,
    bit_field: u16,
    link_collection: u16,
    link_usage: u16,
    link_usage_page: u16,
    is_range: u8,
    is_string_range: u8,
    is_designator_range: u8,
    is_absolute: u8,
    has_null: u8,
    reserved: u8,
    bit_size: u16,
    report_count: u16,
    reserved2: [u16; 5],
    units_exp: u32,
    units: u32,
    logical_min: i32,
    logical_max: i32,
    physical_min: i32,
    physical_max: i32,
    usage_union: [u16; 8],
}

const _: () = assert!(std::mem::size_of::<HidPValueCaps>() == 72);

type HidPGetSpecificValueCapsFn = unsafe extern "system" fn(
    u32,
    u16,
    u16,
    u16,
    *mut HidPValueCaps,
    *mut u16,
    *mut c_void,
) -> i32;
type GetFileTypeFn = unsafe extern "system" fn(*mut c_void) -> u32;
const FILE_TYPE_UNKNOWN: u32 = 0x0000;
const FILE_TYPE_CHAR: u32 = 0x0002;
/// Maximum Sony DualSense / DualShock 4 HID report size (DualSense BT max HID buffer = 547 B).
const SONY_HID_MAX_REPORT_BYTES: usize = 547;
/// Maximum `ReadFile` buffer request size eligible for one-shot lazy Sony HID discovery.
const SONY_HID_LAZY_MAX_READ_REQ: u32 = 1024;
const HID_USAGE_GENERIC_SYS_DPAD_UP: u16 = 0x90;
const HID_USAGE_GENERIC_SYS_DPAD_DOWN: u16 = 0x91;
const HID_USAGE_GENERIC_SYS_DPAD_RIGHT: u16 = 0x92;
const HID_USAGE_GENERIC_SYS_DPAD_LEFT: u16 = 0x93;

type HidDGetAttributesFn = unsafe extern "system" fn(*mut c_void, *mut HidDAttributes) -> u8;
type HidDGetInputReportFn = unsafe extern "system" fn(*mut c_void, *mut c_void, u32) -> u8;
type CreateFileWFn = unsafe extern "system" fn(
    *const u16,
    u32,
    u32,
    *const c_void,
    u32,
    u32,
    *mut c_void,
) -> *mut c_void;
type CreateFileAFn = unsafe extern "system" fn(
    *const u8,
    u32,
    u32,
    *const c_void,
    u32,
    u32,
    *mut c_void,
) -> *mut c_void;
type ReadFileFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    u32,
    *mut u32,
    *mut WinOverlapped,
) -> i32;
type GetOverlappedResultFn =
    unsafe extern "system" fn(*mut c_void, *mut WinOverlapped, *mut u32, i32) -> i32;
type GetOverlappedResultExFn =
    unsafe extern "system" fn(*mut c_void, *mut WinOverlapped, *mut u32, u32, i32) -> i32;
type CancelIoFn = unsafe extern "system" fn(*mut c_void) -> i32;
type CancelIoExFn = unsafe extern "system" fn(*mut c_void, *mut WinOverlapped) -> i32;
type CloseHandleFn = unsafe extern "system" fn(*mut c_void) -> i32;
type SdlGetGamepadButtonFn = unsafe extern "C" fn(*mut c_void, i32) -> u8;
type SdlGetGamepadAxisFn = unsafe extern "C" fn(*mut c_void, i32) -> i16;
type SdlGetJoystickHatFn = unsafe extern "C" fn(*mut c_void, i32) -> u8;
type SdlGetMouseStateFn = unsafe extern "C" fn(*mut u32, *mut u32) -> u32;
type SdlPollEventFn = unsafe extern "C" fn(*mut c_void) -> i32;
type SdlPeepEventsFn = unsafe extern "C" fn(*mut c_void, i32, i32, u32, u32) -> i32;
type SdlGetKeyboardStateFn = unsafe extern "C" fn(*mut i32) -> *const u8;

const HIDP_STATUS_SUCCESS: i32 = 0x0011_0000;
const HIDP_INPUT_REPORT: u32 = 0;
const HID_USAGE_PAGE_GENERIC_DESKTOP: u16 = 0x01;
const HID_USAGE_GENERIC_HATSWITCH: u16 = 0x39;
const HID_USAGE_PAGE_BUTTON: u16 = 0x09;
const HID_USAGE_PLAYSTATION_L1: u16 = 5;
const HID_HATSWITCH_NEUTRAL: u32 = 8;
const XINPUT_GAMEPAD_LEFT_SHOULDER: u16 = 0x0100;
const SDL_GAMEPAD_BUTTON_LEFT_SHOULDER: i32 = 9;

const RID_INPUT: u32 = 0x1000_0003;
const RIM_TYPEMOUSE: u32 = 0;
const RIM_TYPEKEYBOARD: u32 = 1;
const RIM_TYPEHID: u32 = 2;
const RIDI_DEVICEINFO: u32 = 0x2000_000B;
const SONY_VID: u32 = 0x054C;

// Verified SDL3 / SDL2 event type constants & struct strides (`SDL_events.h`).
// Note: `0x650..=0x652` (AXIS_MOTION / BUTTON_DOWN / BUTTON_UP) are IDENTICAL in SDL2 & SDL3!
// (`0x653` is `SDL_EVENT_GAMEPAD_ADDED` and `0x654` is `SDL_EVENT_GAMEPAD_REMOVED`!)
const SDL_EVENT_KEY_DOWN: u32 = 0x300;
const SDL_EVENT_KEY_UP: u32 = 0x301;
const SDL_EVENT_TEXT_INPUT: u32 = 0x303;
const SDL_EVENT_MOUSE_MOTION: u32 = 0x400;
const SDL_EVENT_MOUSE_BUTTON_DOWN: u32 = 0x401;
const SDL_EVENT_MOUSE_BUTTON_UP: u32 = 0x402;
const SDL_EVENT_MOUSE_WHEEL: u32 = 0x403;
const SDL_EVENT_JOYSTICK_AXIS_MOTION: u32 = 0x600;
const SDL_EVENT_JOYSTICK_HAT_MOTION: u32 = 0x602;
const SDL_EVENT_JOYSTICK_BUTTON_DOWN: u32 = 0x603;
const SDL_EVENT_JOYSTICK_BUTTON_UP: u32 = 0x604;
const SDL_EVENT_JOYSTICK_REMOVED: u32 = 0x606;
const SDL3_EVENT_GAMEPAD_AXIS_MOTION: u32 = 0x650;
const SDL3_EVENT_GAMEPAD_BUTTON_DOWN: u32 = 0x651;
const SDL3_EVENT_GAMEPAD_BUTTON_UP: u32 = 0x652;
const SDL3_EVENT_GAMEPAD_REMOVED: u32 = 0x654;
const SDL2_EVENT_CONTROLLER_AXIS_MOTION: u32 = 0x650;
const SDL2_EVENT_CONTROLLER_BUTTON_DOWN: u32 = 0x651;
const SDL2_EVENT_CONTROLLER_BUTTON_UP: u32 = 0x652;
const SDL2_EVENT_CONTROLLER_REMOVED: u32 = 0x654;
const SDL3_EVENT_STRIDE: usize = 128;
const SDL2_EVENT_STRIDE: usize = 56;
const SDL_PEEKEVENT: i32 = 1;
const SDL_GETEVENT: i32 = 2;

type GetRawInputDeviceInfoWFn =
    unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut u32) -> u32;

#[repr(C)]
#[derive(Clone, Copy)]
struct RidDeviceInfoHid {
    dw_vendor_id: u32,
    dw_product_id: u32,
    dw_version_number: u32,
    us_usage_page: u16,
    us_usage: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RidDeviceInfo {
    cb_size: u32,
    dw_type: u32,
    hid: RidDeviceInfoHid,
    _union_pad: [u32; 2], // Matches largest union arm `RID_DEVICE_INFO_KEYBOARD` (24B -> total 32B)
}

#[repr(C)]
struct RawHidHeader {
    header: RawInputHeader,
    dw_size_hid: u32,
    dw_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SonyHidKind {
    None,
    DualSense,
    DualShock4,
}

impl SonyHidKind {
    #[inline]
    const fn to_u32(self) -> u32 {
        match self {
            Self::None => 0,
            Self::DualSense => 1,
            Self::DualShock4 => 2,
        }
    }

    #[inline]
    const fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::DualSense,
            2 => Self::DualShock4,
            _ => Self::None,
        }
    }
}

#[inline]
fn classify_sony_vid_pid(vid: u32, pid: u32) -> SonyHidKind {
    // Bluetooth PnP DI hardware IDs carry a 16-bit VendorIDSource (`1`=BT SIG, `2`=USB-IF)
    // in the upper 16 bits (`0x0002_054C`); normalize low 16 bits cleanly.
    let vid16 = if (vid >> 16) <= 3 { vid & 0xFFFF } else { vid };
    if vid16 != SONY_VID || (pid >> 16) != 0 {
        return SonyHidKind::None;
    }
    match pid {
        0x0CE6 | 0x0DF2 => SonyHidKind::DualSense,
        0x05C4 | 0x09CC | 0x0BA0 => SonyHidKind::DualShock4,
        // Never guess DualSense layout on unknown Sony PIDs (e.g. PS3/PSVR/adapters)
        // whose button/hat byte offsets differ and could decode `0x00` as D-Pad Up!
        _ => SonyHidKind::None,
    }
}

const SLOT_EMPTY: u32 = 0;
const SLOT_LOCKED: u32 = 1;
const SLOT_LIVE: u32 = 2;

const SONY_HID_HANDLE_SLOTS: usize = 16;
const PENDING_HID_OVERLAPPED_SLOTS: usize = 16;

struct SonyHidHandleSlot {
    state: AtomicU32,
    handle: AtomicUsize,
    kind: AtomicU32,
}

impl SonyHidHandleSlot {
    const fn new() -> Self {
        Self {
            state: AtomicU32::new(SLOT_EMPTY),
            handle: AtomicUsize::new(0),
            kind: AtomicU32::new(0),
        }
    }
}

/// Maximum lifetime (ms) of an in-flight async `OVERLAPPED` Sony HID read record before
/// `finish_overlapped_hid_result` treats it as stale/abandoned and refuses to mutate `buf`
/// (protects against Windows LFH heap UAF -> `0xC0000374` `STATUS_HEAP_CORRUPTION` when a caller
/// cancels/abandons an async HID read outside our IAT and later reuses the same `OVERLAPPED` slot).
const PENDING_HID_OVERLAPPED_TTL_MS: u64 = 5_000;

struct PendingHidOverlappedSlot {
    state: AtomicU32,
    overlapped: AtomicUsize,
    h_file: AtomicUsize,
    buf: AtomicUsize,
    cap: AtomicUsize,
    kind: AtomicU32,
    h_event: AtomicUsize,
    stashed_ms: AtomicU64,
}

impl PendingHidOverlappedSlot {
    const fn new() -> Self {
        Self {
            state: AtomicU32::new(SLOT_EMPTY),
            overlapped: AtomicUsize::new(0),
            h_file: AtomicUsize::new(0),
            buf: AtomicUsize::new(0),
            cap: AtomicUsize::new(0),
            kind: AtomicU32::new(0),
            h_event: AtomicUsize::new(0),
            stashed_ms: AtomicU64::new(0),
        }
    }
}

/// Pure freshness & identity verifier for a popped `PendingHidOverlappedSlot`:
/// rejects any stale record whose `OVERLAPPED.hEvent` changed (reallocated device/event) OR
/// whose age exceeds `PENDING_HID_OVERLAPPED_TTL_MS` (5 s), preventing stale heap buffer writes!
#[inline]
const fn is_pending_hid_overlapped_fresh(
    stashed_event: usize,
    cur_event: usize,
    stashed_ms: u64,
    now_ms: u64,
) -> bool {
    stashed_event == cur_event
        && stashed_ms != 0
        && now_ms.saturating_sub(stashed_ms) <= PENDING_HID_OVERLAPPED_TTL_MS
}

/// Lock-free 16-slot registry of open Sony DualSense / DualShock 4 direct Win32 HID handles.
/// Fast-path `< 1 ns` bypass (`SONY_HID_HANDLE_COUNT == 0`) guarantees zero overhead for all
/// non-HID disk/pipe I/O and is 100% safe to call from any thread without touching `GetLastError`.
static SONY_HID_HANDLES: [SonyHidHandleSlot; SONY_HID_HANDLE_SLOTS] =
    [const { SonyHidHandleSlot::new() }; SONY_HID_HANDLE_SLOTS];
static SONY_HID_HANDLE_COUNT: AtomicUsize = AtomicUsize::new(0);
/// Conservative 64-bit Bloom filter over registered Sony HID handles so >98% of non-HID
/// `ReadFile`/`CloseHandle`/`CreateFile*` calls reject in 2 atomic loads without scanning 16 slots!
static SONY_HID_HANDLE_BLOOM: AtomicU64 = AtomicU64::new(0);
static SONY_HID_EVICT_CURSOR: AtomicUsize = AtomicUsize::new(0);

#[inline]
const fn sony_hid_handle_bloom_bit(h: usize) -> u64 {
    1u64 << (((h >> 2) ^ (h >> 8)) & 63)
}

/// Lock-free 16-slot registry of in-flight async `OVERLAPPED` `ReadFile` calls on Sony HID handles.
static PENDING_HID_OVERLAPPED: [PendingHidOverlappedSlot; PENDING_HID_OVERLAPPED_SLOTS] =
    [const { PendingHidOverlappedSlot::new() }; PENDING_HID_OVERLAPPED_SLOTS];
static PENDING_HID_OVERLAPPED_COUNT: AtomicUsize = AtomicUsize::new(0);
static PENDING_HID_EVICT_CURSOR: AtomicUsize = AtomicUsize::new(0);

fn register_sony_hid_handle(h: usize, kind: SonyHidKind) {
    if h == 0 || h == usize::MAX || kind == SonyHidKind::None {
        return;
    }
    SONY_HID_HANDLE_BLOOM.fetch_or(sony_hid_handle_bloom_bit(h), Ordering::Release);
    let kind_u32 = kind.to_u32();
    // Pass 1: idempotent update if this handle is already registered (e.g. CreateFileW + HidD_GetAttributes).
    for slot in &SONY_HID_HANDLES {
        if slot.state.load(Ordering::Acquire) == SLOT_LIVE
            && slot.handle.load(Ordering::Relaxed) == h
            && slot
                .state
                .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let matched = slot.handle.load(Ordering::Relaxed) == h;
            if matched {
                slot.kind.store(kind_u32, Ordering::Relaxed);
            }
            slot.state.store(SLOT_LIVE, Ordering::Release);
            if matched {
                return;
            }
        }
    }
    // Pass 2: claim an empty slot cleanly.
    for slot in &SONY_HID_HANDLES {
        if slot.state.load(Ordering::Relaxed) == SLOT_EMPTY
            && slot
                .state
                .compare_exchange(SLOT_EMPTY, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            slot.handle.store(h, Ordering::Relaxed);
            slot.kind.store(kind_u32, Ordering::Relaxed);
            slot.state.store(SLOT_LIVE, Ordering::Release);
            SONY_HID_HANDLE_COUNT.fetch_add(1, Ordering::Release);
            return;
        }
    }
    // Pass 3: ring-evict one slot if all 16 were saturated (e.g. handles closed via unhooked
    // `NtClose` across BT sleep/wake cycles) so fresh DualSense handles are never locked out!
    let idx = SONY_HID_EVICT_CURSOR.fetch_add(1, Ordering::Relaxed) % SONY_HID_HANDLE_SLOTS;
    let slot = &SONY_HID_HANDLES[idx];
    if slot
        .state
        .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let old_h = slot.handle.load(Ordering::Relaxed);
        slot.handle.store(h, Ordering::Relaxed);
        slot.kind.store(kind_u32, Ordering::Relaxed);
        slot.state.store(SLOT_LIVE, Ordering::Release);
        if old_h != 0 && old_h != h {
            purge_pending_hid_for_handle(old_h);
        }
    }
}

#[inline]
fn lookup_sony_hid_handle(h: usize) -> SonyHidKind {
    if h == 0
        || h == usize::MAX
        || SONY_HID_HANDLE_COUNT.load(Ordering::Acquire) == 0
        || (SONY_HID_HANDLE_BLOOM.load(Ordering::Acquire) & sony_hid_handle_bloom_bit(h)) == 0
    {
        return SonyHidKind::None;
    }
    for slot in &SONY_HID_HANDLES {
        if slot.state.load(Ordering::Acquire) == SLOT_LIVE {
            let sh = slot.handle.load(Ordering::Relaxed);
            if sh == h {
                let sk = slot.kind.load(Ordering::Relaxed);
                if slot.state.load(Ordering::Acquire) == SLOT_LIVE
                    && slot.handle.load(Ordering::Relaxed) == h
                {
                    return SonyHidKind::from_u32(sk);
                }
            }
        }
    }
    SonyHidKind::None
}

fn unregister_sony_hid_handle(h: usize) {
    if h == 0
        || h == usize::MAX
        || SONY_HID_HANDLE_COUNT.load(Ordering::Acquire) == 0
        || (SONY_HID_HANDLE_BLOOM.load(Ordering::Acquire) & sony_hid_handle_bloom_bit(h)) == 0
    {
        return;
    }
    let mut removed = false;
    for slot in &SONY_HID_HANDLES {
        if slot.state.load(Ordering::Acquire) == SLOT_LIVE
            && slot.handle.load(Ordering::Relaxed) == h
            && slot
                .state
                .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            if slot.handle.load(Ordering::Relaxed) == h {
                slot.handle.store(0, Ordering::Relaxed);
                slot.kind.store(0, Ordering::Relaxed);
                slot.state.store(SLOT_EMPTY, Ordering::Release);
                SONY_HID_HANDLE_COUNT.fetch_sub(1, Ordering::AcqRel);
                removed = true;
                break;
            } else {
                slot.state.store(SLOT_LIVE, Ordering::Release);
            }
        }
    }
    if removed {
        purge_pending_hid_for_handle(h);
    }
}

fn stash_pending_hid_overlapped_ex(
    overlapped: usize,
    h_file: usize,
    buf: usize,
    cap: usize,
    kind: SonyHidKind,
    h_event: usize,
    now_ms: u64,
) {
    if overlapped == 0 || buf == 0 || cap == 0 || kind == SonyHidKind::None {
        return;
    }
    let kind_u32 = kind.to_u32();
    // Pass 1: reuse existing slot for the same `OVERLAPPED*` address (standard caller reuse pattern).
    for slot in &PENDING_HID_OVERLAPPED {
        if slot.state.load(Ordering::Acquire) == SLOT_LIVE
            && slot.overlapped.load(Ordering::Relaxed) == overlapped
            && slot
                .state
                .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let matched = slot.overlapped.load(Ordering::Relaxed) == overlapped;
            if matched {
                slot.h_file.store(h_file, Ordering::Relaxed);
                slot.buf.store(buf, Ordering::Relaxed);
                slot.cap.store(cap, Ordering::Relaxed);
                slot.kind.store(kind_u32, Ordering::Relaxed);
                slot.h_event.store(h_event, Ordering::Relaxed);
                slot.stashed_ms.store(now_ms, Ordering::Relaxed);
            }
            slot.state.store(SLOT_LIVE, Ordering::Release);
            if matched {
                return;
            }
        }
    }
    // Pass 2: claim an empty slot.
    for slot in &PENDING_HID_OVERLAPPED {
        if slot.state.load(Ordering::Relaxed) == SLOT_EMPTY
            && slot
                .state
                .compare_exchange(SLOT_EMPTY, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            slot.overlapped.store(overlapped, Ordering::Relaxed);
            slot.h_file.store(h_file, Ordering::Relaxed);
            slot.buf.store(buf, Ordering::Relaxed);
            slot.cap.store(cap, Ordering::Relaxed);
            slot.kind.store(kind_u32, Ordering::Relaxed);
            slot.h_event.store(h_event, Ordering::Relaxed);
            slot.stashed_ms.store(now_ms, Ordering::Relaxed);
            slot.state.store(SLOT_LIVE, Ordering::Release);
            PENDING_HID_OVERLAPPED_COUNT.fetch_add(1, Ordering::Release);
            return;
        }
    }
    // Pass 3: ring-evict one slot if all 16 were saturated so fresh HID reads are never dropped.
    let idx = PENDING_HID_EVICT_CURSOR.fetch_add(1, Ordering::Relaxed) % PENDING_HID_OVERLAPPED_SLOTS;
    let slot = &PENDING_HID_OVERLAPPED[idx];
    if slot
        .state
        .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        slot.overlapped.store(overlapped, Ordering::Relaxed);
        slot.h_file.store(h_file, Ordering::Relaxed);
        slot.buf.store(buf, Ordering::Relaxed);
        slot.cap.store(cap, Ordering::Relaxed);
        slot.kind.store(kind_u32, Ordering::Relaxed);
        slot.h_event.store(h_event, Ordering::Relaxed);
        slot.stashed_ms.store(now_ms, Ordering::Relaxed);
        slot.state.store(SLOT_LIVE, Ordering::Release);
    }
}

#[cfg(test)]
fn stash_pending_hid_overlapped(
    overlapped: usize,
    h_file: usize,
    buf: usize,
    cap: usize,
    kind: SonyHidKind,
) {
    stash_pending_hid_overlapped_ex(overlapped, h_file, buf, cap, kind, 0, proxy_monotonic_ms());
}

fn take_pending_hid_overlapped(
    overlapped: usize,
    h_file: usize,
) -> Option<(usize, usize, SonyHidKind, usize, u64)> {
    if overlapped == 0 || PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire) == 0 {
        return None;
    }
    for slot in &PENDING_HID_OVERLAPPED {
        if slot.state.load(Ordering::Acquire) == SLOT_LIVE
            && slot.overlapped.load(Ordering::Relaxed) == overlapped
            && (h_file == 0 || slot.h_file.load(Ordering::Relaxed) == h_file)
            && slot
                .state
                .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let matched = slot.overlapped.load(Ordering::Relaxed) == overlapped
                && (h_file == 0 || slot.h_file.load(Ordering::Relaxed) == h_file);
            if matched {
                let buf = slot.buf.load(Ordering::Relaxed);
                let cap = slot.cap.load(Ordering::Relaxed);
                let kind = SonyHidKind::from_u32(slot.kind.load(Ordering::Relaxed));
                let h_event = slot.h_event.load(Ordering::Relaxed);
                let stashed_ms = slot.stashed_ms.load(Ordering::Relaxed);
                slot.overlapped.store(0, Ordering::Relaxed);
                slot.h_file.store(0, Ordering::Relaxed);
                slot.buf.store(0, Ordering::Relaxed);
                slot.cap.store(0, Ordering::Relaxed);
                slot.kind.store(0, Ordering::Relaxed);
                slot.h_event.store(0, Ordering::Relaxed);
                slot.stashed_ms.store(0, Ordering::Relaxed);
                slot.state.store(SLOT_EMPTY, Ordering::Release);
                PENDING_HID_OVERLAPPED_COUNT.fetch_sub(1, Ordering::AcqRel);
                return Some((buf, cap, kind, h_event, stashed_ms));
            }
            slot.state.store(SLOT_LIVE, Ordering::Release);
        }
    }
    None
}

/// Unconditionally purges any pending record bound to `overlapped` (for ANY handle) before a
/// fresh `ReadFile` starts on that `OVERLAPPED` struct so an abandoned prior buffer can never linger.
#[inline]
fn purge_pending_hid_for_overlapped(overlapped: usize) {
    let _ = take_pending_hid_overlapped(overlapped, 0);
}

/// Purges all pending records whose `h_file` OR `OVERLAPPED.hEvent` matches `hv` (called on
/// `CloseHandle` regardless of whether `hv` is still in `SONY_HID_HANDLES`!).
fn purge_pending_hid_for_handle_or_event(hv: usize) {
    if hv == 0 || PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire) == 0 {
        return;
    }
    for slot in &PENDING_HID_OVERLAPPED {
        if slot.state.load(Ordering::Acquire) == SLOT_LIVE {
            let sf = slot.h_file.load(Ordering::Relaxed);
            let se = slot.h_event.load(Ordering::Relaxed);
            if (sf == hv || (se != 0 && se == hv))
                && slot
                    .state
                    .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            {
                let sf2 = slot.h_file.load(Ordering::Relaxed);
                let se2 = slot.h_event.load(Ordering::Relaxed);
                if sf2 == hv || (se2 != 0 && se2 == hv) {
                    slot.overlapped.store(0, Ordering::Relaxed);
                    slot.h_file.store(0, Ordering::Relaxed);
                    slot.buf.store(0, Ordering::Relaxed);
                    slot.cap.store(0, Ordering::Relaxed);
                    slot.kind.store(0, Ordering::Relaxed);
                    slot.h_event.store(0, Ordering::Relaxed);
                    slot.stashed_ms.store(0, Ordering::Relaxed);
                    slot.state.store(SLOT_EMPTY, Ordering::Release);
                    PENDING_HID_OVERLAPPED_COUNT.fetch_sub(1, Ordering::AcqRel);
                } else {
                    slot.state.store(SLOT_LIVE, Ordering::Release);
                }
            }
        }
    }
}

fn purge_pending_hid_for_handle(h_file: usize) {
    purge_pending_hid_for_handle_or_event(h_file);
}

/// Lock-free 256-slot negative cache of non-Sony-HID file handles so lazy already-opened HID
/// discovery in `hook_read_file` never probes the same disk/pipe/device handle twice even across
/// long multi-minute gameplay sessions (cleared immediately on `CloseHandle` / `CreateFile*` reuse).
const NON_HID_HANDLE_SLOTS: usize = 256;
static NON_HID_HANDLES: [AtomicUsize; NON_HID_HANDLE_SLOTS] =
    [const { AtomicUsize::new(0) }; NON_HID_HANDLE_SLOTS];
static NON_HID_HANDLE_BLOOM: AtomicU64 = AtomicU64::new(0);
static NON_HID_EVICT_CURSOR: AtomicUsize = AtomicUsize::new(0);
static LAZY_SONY_HID_DISCOVERED: AtomicU32 = AtomicU32::new(0);

/// Zero-cost RAII guard preserving the calling thread's Win32 `GetLastError()` verbatim across
/// hook post-processing (e.g. `ERROR_ALREADY_EXISTS` on `CreateFileW`, `ERROR_IO_PENDING` on `ReadFile`).
struct LastErrorGuard(u32);

impl LastErrorGuard {
    #[inline]
    fn save() -> Self {
        Self(unsafe { GetLastError() })
    }
}

impl Drop for LastErrorGuard {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            SetLastError(self.0);
        }
    }
}

#[inline]
fn is_cached_non_hid_handle(h: usize) -> bool {
    if h == 0 || h == usize::MAX {
        return true;
    }
    if (NON_HID_HANDLE_BLOOM.load(Ordering::Acquire) & sony_hid_handle_bloom_bit(h)) == 0 {
        return false;
    }
    for slot in &NON_HID_HANDLES {
        if slot.load(Ordering::Relaxed) == h {
            return true;
        }
    }
    false
}

fn cache_non_hid_handle(h: usize) {
    if h == 0 || h == usize::MAX {
        return;
    }
    NON_HID_HANDLE_BLOOM.fetch_or(sony_hid_handle_bloom_bit(h), Ordering::Release);
    for slot in &NON_HID_HANDLES {
        let cur = slot.load(Ordering::Relaxed);
        if cur == h {
            return;
        }
        if cur == 0
            && slot
                .compare_exchange(0, h, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        {
            return;
        }
    }
    let idx = NON_HID_EVICT_CURSOR.fetch_add(1, Ordering::Relaxed) % NON_HID_HANDLE_SLOTS;
    NON_HID_HANDLES[idx].store(h, Ordering::Release);
}

#[inline]
fn invalidate_non_hid_handle_cache(h: usize) {
    if h == 0
        || h == usize::MAX
        || (NON_HID_HANDLE_BLOOM.load(Ordering::Acquire) & sony_hid_handle_bloom_bit(h)) == 0
    {
        return;
    }
    for slot in &NON_HID_HANDLES {
        if slot.load(Ordering::Relaxed) == h {
            let _ = slot.compare_exchange(h, 0, Ordering::AcqRel, Ordering::Relaxed);
        }
    }
}

fn resolve_real_get_file_type() -> Option<GetFileTypeFn> {
    static FN: OnceLock<Option<GetFileTypeFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let k32 = GetModuleHandleA(b"kernel32.dll\0".as_ptr());
        if k32.is_null() {
            return None;
        }
        GetProcAddress(k32, b"GetFileType\0".as_ptr())
            .map(|f| std::mem::transmute::<_, GetFileTypeFn>(f))
    })
}

fn resolve_real_hidd_get_attributes() -> Option<HidDGetAttributesFn> {
    let orig = ORIG_HIDD_GET_ATTRIBUTES.load(Ordering::Acquire);
    if orig != 0 {
        return Some(unsafe { std::mem::transmute::<usize, HidDGetAttributesFn>(orig) });
    }
    unsafe {
        let hid = GetModuleHandleA(b"hid.dll\0".as_ptr());
        if hid.is_null() {
            return None;
        }
        GetProcAddress(hid, b"HidD_GetAttributes\0".as_ptr()).and_then(|f| {
            let addr = f as usize;
            if addr == 0 || addr_in_self_module(addr) {
                None
            } else {
                Some(std::mem::transmute::<usize, HidDGetAttributesFn>(addr))
            }
        })
    }
}

/// Returns `true` if a `GetFileType(h)` + `GetLastError()` result can belong to a Windows HID
/// device handle. Windows `hidclass.sys` / `hidbth.sys` PDOs (`\\?\hid#...`) return
/// `FILE_TYPE_UNKNOWN (0)` with `GetLastError() == 0` (`NO_ERROR`), whereas disk files return
/// `FILE_TYPE_DISK (1)`, pipes return `FILE_TYPE_PIPE (3)`, and invalid handles return
/// `FILE_TYPE_UNKNOWN (0)` with `ERROR_INVALID_HANDLE (6)`.
#[inline]
const fn hid_file_type_is_candidate(file_type: u32, last_err: u32) -> bool {
    file_type == FILE_TYPE_CHAR || (file_type == FILE_TYPE_UNKNOWN && last_err == 0)
}

const FILE_DEVICE_UNKNOWN: u32 = 0x0000_0022;
const FILE_DEVICE_SECURE_OPEN: u32 = 0x0000_0100 >> 1; // 0x0000_0080
const FILE_FS_DEVICE_INFORMATION_CLASS: u32 = 4;
const OBJECT_NAME_INFORMATION_CLASS: u32 = 1;

#[repr(C)]
struct NtIoStatusBlock {
    status_or_ptr: usize,
    information: usize,
}
const _: () = assert!(std::mem::size_of::<NtIoStatusBlock>() == 16);

#[repr(C)]
struct FileFsDeviceInformation {
    device_type: u32,
    characteristics: u32,
}
const _: () = assert!(std::mem::size_of::<FileFsDeviceInformation>() == 8);

#[repr(C)]
struct NtUnicodeString {
    length: u16,
    maximum_length: u16,
    _pad: u32,
    buffer: *const u16,
}
const _: () = assert!(std::mem::size_of::<NtUnicodeString>() == 16);

type NtQueryVolumeInformationFileFn = unsafe extern "system" fn(
    *mut c_void,
    *mut NtIoStatusBlock,
    *mut c_void,
    u32,
    u32,
) -> i32;

type NtQueryObjectFn =
    unsafe extern "system" fn(*mut c_void, u32, *mut c_void, u32, *mut u32) -> i32;

fn resolve_nt_query_volume_info() -> Option<NtQueryVolumeInformationFileFn> {
    static FN: OnceLock<Option<NtQueryVolumeInformationFileFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let nt = GetModuleHandleA(b"ntdll.dll\0".as_ptr());
        if nt.is_null() {
            return None;
        }
        GetProcAddress(nt, b"NtQueryVolumeInformationFile\0".as_ptr())
            .map(|f| std::mem::transmute::<_, NtQueryVolumeInformationFileFn>(f))
    })
}

fn resolve_nt_query_object() -> Option<NtQueryObjectFn> {
    static FN: OnceLock<Option<NtQueryObjectFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let nt = GetModuleHandleA(b"ntdll.dll\0".as_ptr());
        if nt.is_null() {
            return None;
        }
        GetProcAddress(nt, b"NtQueryObject\0".as_ptr())
            .map(|f| std::mem::transmute::<_, NtQueryObjectFn>(f))
    })
}

/// Outcome of Stage-2 `NtQueryVolumeInformationFile(FileFsDeviceInformation)` HID verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NtHidProbeVerdict {
    /// Definitely NOT a HID device (or invalid handle): skip `HidD_GetAttributes` & cache negative.
    Reject,
    /// Valid `FILE_DEVICE_UNKNOWN` candidate: verify NT object name in Stage 3.
    CheckObjName,
    /// Wine/Proton/CrossOver returned an unimplemented/unsupported NTSTATUS (`0xC0000002` /
    /// `0xC0000003` / `0xC0000010` / `0xC00000BB`): allow safe fallback to `HidD_GetAttributes`!
    AcceptWineFallback,
}

const NT_STATUS_NOT_IMPLEMENTED: i32 = 0xC000_0002u32 as i32;
const NT_STATUS_INVALID_INFO_CLASS: i32 = 0xC000_0003u32 as i32;
const NT_STATUS_INVALID_DEVICE_REQUEST: i32 = 0xC000_0010u32 as i32;
const NT_STATUS_NOT_SUPPORTED: i32 = 0xC000_00BBu32 as i32;

/// Pure zero-IRP kernel `FILE_FS_DEVICE_INFORMATION` filter: genuine Windows HID class PDOs
/// (`hidclass.sys` / `hidusb.sys` / `hidbth.sys`) ALWAYS report `FILE_DEVICE_UNKNOWN (0x22)` with
/// `FILE_DEVICE_SECURE_OPEN (0x80)`, whereas disks (`0x07`), pipes/sockets (`0x11`), mount-point
/// managers (`0x12`), and NUL (`0x15`) are immediately rejected without sending ANY IRP!
#[inline]
const fn nt_fs_device_info_is_hid_candidate(device_type: u32, characteristics: u32) -> bool {
    device_type == FILE_DEVICE_UNKNOWN && (characteristics & FILE_DEVICE_SECURE_OPEN) != 0
}

/// Wine/Proton/CrossOver-aware Stage-2 evaluator for `NtQueryVolumeInformationFile`:
/// - On native Windows (`!is_wine`), strictly enforces `STATUS_SUCCESS` + `FILE_DEVICE_UNKNOWN` +
///   `FILE_DEVICE_SECURE_OPEN` (zero false positives on `\\.\MountPointManager` / `\\.\NUL`).
/// - Under Wine/Proton/CrossOver (`is_wine`), tolerates omitted `FILE_DEVICE_SECURE_OPEN` on
///   `FILE_DEVICE_UNKNOWN` and `STATUS_NOT_IMPLEMENTED`/`STATUS_INVALID_DEVICE_REQUEST`/
///   `STATUS_NOT_SUPPORTED`/`STATUS_INVALID_INFO_CLASS` while STILL rejecting known non-HID device
///   types (`disk`, `pipe`, `network`, `null`, `console`) and invalid handles!
#[inline]
const fn eval_nt_hid_device_info_probe(
    nt_status: i32,
    device_type: u32,
    characteristics: u32,
    is_wine: bool,
) -> NtHidProbeVerdict {
    if nt_status == 0 {
        if nt_fs_device_info_is_hid_candidate(device_type, characteristics) {
            return NtHidProbeVerdict::CheckObjName;
        }
        if is_wine && device_type == FILE_DEVICE_UNKNOWN {
            return NtHidProbeVerdict::CheckObjName;
        }
        return NtHidProbeVerdict::Reject;
    }
    if is_wine
        && matches!(
            nt_status,
            NT_STATUS_NOT_IMPLEMENTED
                | NT_STATUS_INVALID_INFO_CLASS
                | NT_STATUS_INVALID_DEVICE_REQUEST
                | NT_STATUS_NOT_SUPPORTED
        )
    {
        NtHidProbeVerdict::AcceptWineFallback
    } else {
        NtHidProbeVerdict::Reject
    }
}

/// Pure NT object-name filter verifying a `FILE_DEVICE_UNKNOWN` handle belongs to either an
/// auto-generated PnP PDO (`\Device\000000xx`, used by Windows `hidclass.sys` USB & Bluetooth HID
/// PDOs), a named HID minidriver (`\Device\*hid*`, case-insensitive), or Wine's `winebus.sys` PDO
/// (`\Device\WINEBUS*`), rejecting non-HID kernel devices (`\Device\NDIS`,
/// `\Device\MountPointManager`, `\Device\Afd`, `\Device\DxgKrnl`, `\Device\Null`,
/// `\Device\HarddiskVolume...`) BEFORE `HidD_GetAttributes`!
fn nt_hid_object_name_is_candidate(name_utf16: &[u16]) -> bool {
    const PREFIX: &[u8; 8] = b"\\device\\";
    if name_utf16.len() < PREFIX.len() + 3 {
        return false;
    }
    for (i, &want) in PREFIX.iter().enumerate() {
        let cu = name_utf16[i];
        if cu > 0x7F || (cu as u8).to_ascii_lowercase() != want {
            return false;
        }
    }
    let rest = &name_utf16[PREFIX.len()..];
    // Split off the device segment up to any optional trailing `\`.
    let seg_end = rest
        .iter()
        .position(|&cu| cu == b'\\' as u16)
        .unwrap_or(rest.len());
    let seg = &rest[..seg_end];
    if seg.len() < 3 {
        return false;
    }
    // 1. Standard Windows PnP auto-generated PDO name: 4..=16 ASCII hex digits (`\Device\0000009e`).
    if (4..=16).contains(&seg.len())
        && seg
            .iter()
            .all(|&cu| cu <= 0x7F && (cu as u8).is_ascii_hexdigit())
    {
        return true;
    }
    // 2. Named/virtual HID minidriver (`\Device\HID...`, `\Device\_HID...`, `\Device\BthHid...`)
    //    or Wine `winebus.sys` HID bus PDO (`\Device\WINEBUS#...`).
    let mut lower = [0u8; 64];
    let take = seg.len().min(lower.len());
    for (dst, &cu) in lower[..take].iter_mut().zip(seg[..take].iter()) {
        *dst = if cu <= 0x7F {
            (cu as u8).to_ascii_lowercase()
        } else {
            b'?'
        };
    }
    lower[..take].windows(3).any(|w| w == b"hid")
        || lower[..take].windows(7).any(|w| w == b"winebus")
}

/// Strictly zero-IRP kernel-metadata verifier ensuring `lazy_discover_sony_hid_handle` NEVER sends
/// `HidD_GetAttributes` (`IOCTL_HID_GET_COLLECTION_INFORMATION = 0x000B01A8`) to non-HID devices
/// on native Windows, while degrading gracefully under Wine / Proton / CrossOver (`GH #76`)!
fn nt_handle_is_hid_pdo_candidate(h_file: *mut c_void) -> bool {
    let is_wine = is_wine_environment();
    let Some(nt_qvol) = resolve_nt_query_volume_info() else {
        return is_wine;
    };
    let mut iosb = NtIoStatusBlock {
        status_or_ptr: 0,
        information: 0,
    };
    let mut dev_info = FileFsDeviceInformation {
        device_type: 0,
        characteristics: 0,
    };
    // Stage 2: 100% zero-IRP read of `FILE_OBJECT->DeviceObject->{DeviceType, Characteristics}`.
    let st = unsafe {
        nt_qvol(
            h_file,
            &mut iosb,
            (&mut dev_info as *mut FileFsDeviceInformation).cast(),
            std::mem::size_of::<FileFsDeviceInformation>() as u32,
            FILE_FS_DEVICE_INFORMATION_CLASS,
        )
    };
    match eval_nt_hid_device_info_probe(st, dev_info.device_type, dev_info.characteristics, is_wine)
    {
        NtHidProbeVerdict::Reject => return false,
        NtHidProbeVerdict::AcceptWineFallback => return true,
        NtHidProbeVerdict::CheckObjName => {}
    }
    // Stage 3: Confirm NT object name is a PnP PDO (`\Device\000000xx`), HID minidriver, or Wine
    // `winebus` PDO. Reached ONLY for `FILE_TYPE_UNKNOWN` + `FILE_DEVICE_UNKNOWN` (never pipes,
    // disks, sockets, or consoles!).
    if let Some(nt_qobj) = resolve_nt_query_object() {
        let mut raw_buf = [0u64; 128]; // 1024 B, 8-byte aligned
        let mut ret_len = 0u32;
        let qst = unsafe {
            nt_qobj(
                h_file,
                OBJECT_NAME_INFORMATION_CLASS,
                raw_buf.as_mut_ptr().cast(),
                std::mem::size_of_val(&raw_buf) as u32,
                &mut ret_len,
            )
        };
        if qst == 0 {
            let us = unsafe { &*(raw_buf.as_ptr() as *const NtUnicodeString) };
            let buf_start = raw_buf.as_ptr() as usize;
            let buf_end = buf_start + std::mem::size_of_val(&raw_buf);
            let str_addr = us.buffer as usize;
            let str_bytes = usize::from(us.length);
            if str_bytes >= 2
                && (str_bytes & 1) == 0
                && str_addr >= buf_start
                && str_addr
                    .checked_add(str_bytes)
                    .is_some_and(|e| e <= buf_end)
            {
                let units = unsafe { std::slice::from_raw_parts(us.buffer, str_bytes / 2) };
                return nt_hid_object_name_is_candidate(units);
            }
            return is_wine;
        }
        return is_wine;
    }
    true
}

/// Lazily probes an unknown file handle that just produced a HID-sized (`<= 1024 B`) `ReadFile` or
/// `HidD_GetInputReport` call: if it is a Sony DualSense / DualShock 4 HID device opened BEFORE
/// `CreateFileW` / `HidD_GetAttributes` were hooked (early runner startup, Bluetooth reconnect, or
/// late-attach / `mods\` injection!), registers it in `SONY_HID_HANDLES` immediately and returns
/// its `SonyHidKind`.
///
/// When `caller_verified_hid` is `false` (called from generic `ReadFile`), strictly verifies the
/// handle via zero-IRP `GetFileType` + `NtQueryVolumeInformationFile(FileFsDeviceInformation)` +
/// `NtQueryObject(ObjectNameInformation)` BEFORE ever invoking `HidD_GetAttributes`, so non-HID
/// kernel device handles (`\\.\MountPointManager`, `\\.\NUL`, sockets, pipes, GPU/driver handles)
/// NEVER receive spurious `IOCTL_HID_GET_COLLECTION_INFORMATION` requests!
/// Preserves the calling thread's Win32 `GetLastError()` verbatim!
fn lazy_discover_sony_hid_handle_ex(h_file: *mut c_void, caller_verified_hid: bool) -> SonyHidKind {
    let hv = h_file as usize;
    if hv == 0 || hv == usize::MAX || is_cached_non_hid_handle(hv) {
        return SonyHidKind::None;
    }
    let _err_guard = LastErrorGuard::save();
    // If `hid.dll` is not loaded (e.g. minimal Wine/WinMac prefix without HID), cache & skip
    // immediately with zero extra NT syscalls!
    let Some(get_attrs) = resolve_real_hidd_get_attributes() else {
        cache_non_hid_handle(hv);
        return SonyHidKind::None;
    };
    let mut found = SonyHidKind::None;
    let is_candidate = if caller_verified_hid {
        true
    } else {
        resolve_real_get_file_type().is_some_and(|get_type| {
            unsafe { SetLastError(0) };
            let ft = unsafe { get_type(h_file) };
            let ft_err = unsafe { GetLastError() };
            hid_file_type_is_candidate(ft, ft_err)
        }) && nt_handle_is_hid_pdo_candidate(h_file)
    };
    if is_candidate {
        let mut attrs = HidDAttributes {
            size: std::mem::size_of::<HidDAttributes>() as u32,
            vendor_id: 0,
            product_id: 0,
            version_number: 0,
        };
        if unsafe { get_attrs(h_file, &mut attrs) } != 0 {
            found = classify_sony_vid_pid(u32::from(attrs.vendor_id), u32::from(attrs.product_id));
        }
        if found != SonyHidKind::None {
            register_sony_hid_handle(hv, found);
            LAZY_SONY_HID_DISCOVERED.fetch_add(1, Ordering::Relaxed);
        } else {
            cache_non_hid_handle(hv);
        }
    } else {
        cache_non_hid_handle(hv);
    }
    found
}

#[inline]
fn lazy_discover_sony_hid_handle(h_file: *mut c_void) -> SonyHidKind {
    lazy_discover_sony_hid_handle_ex(h_file, false)
}

/// Lock-free 16-slot `preparsed_data -> neutral_hat_value` cache so `hook_hidp_get_usage_value`
/// writes the EXACT out-of-range neutral value for BOTH `0..=7` Sony hats (`8`) AND `1..=8`
/// standard BT/8BitDo/generic HID hats (`0`, NEVER `8 = Up-Left` which would leak D-Pad Up!).
const HIDP_HAT_CACHE_SLOTS: usize = 16;

struct HidPHatNeutralSlot {
    state: AtomicU32,
    preparsed: AtomicUsize,
    neutral: AtomicU32,
}

impl HidPHatNeutralSlot {
    const fn new() -> Self {
        Self {
            state: AtomicU32::new(SLOT_EMPTY),
            preparsed: AtomicUsize::new(0),
            neutral: AtomicU32::new(HID_HATSWITCH_NEUTRAL),
        }
    }
}

static HIDP_HAT_NEUTRAL_CACHE: [HidPHatNeutralSlot; HIDP_HAT_CACHE_SLOTS] =
    [const { HidPHatNeutralSlot::new() }; HIDP_HAT_CACHE_SLOTS];
static HIDP_HAT_EVICT_CURSOR: AtomicUsize = AtomicUsize::new(0);

/// Pure USB HID 1.11 neutral hat-switch resolver for any `(logical_min, logical_max)` range:
/// - `0..=7` (Sony DualSense/DS4): `8` (`> max`).
/// - `1..=8` (standard BT HID / 8BitDo / generic DirectInput HID): `0` (`< min`; NEVER `8` = Up-Left!).
/// - Any other valid range: `0` when `logical_min > 0`, else `logical_max + 1`.
#[inline]
const fn hid_hatswitch_neutral_for_range(logical_min: i32, logical_max: i32) -> u32 {
    if logical_min == 0 && logical_max == 7 {
        HID_HATSWITCH_NEUTRAL
    } else if logical_min > 0 {
        0
    } else if logical_max >= 0 {
        (logical_max as u32).saturating_add(1)
    } else {
        HID_HATSWITCH_NEUTRAL
    }
}

fn resolve_real_hidp_get_specific_value_caps() -> Option<HidPGetSpecificValueCapsFn> {
    unsafe {
        let hid = GetModuleHandleA(b"hid.dll\0".as_ptr());
        if hid.is_null() {
            return None;
        }
        GetProcAddress(hid, b"HidP_GetSpecificValueCaps\0".as_ptr())
            .map(|f| std::mem::transmute::<_, HidPGetSpecificValueCapsFn>(f))
    }
}

fn resolve_hidp_hat_neutral(preparsed_data: *mut c_void) -> u32 {
    let key = preparsed_data as usize;
    if !is_valid_user_ptr(key) {
        return HID_HATSWITCH_NEUTRAL;
    }
    for slot in &HIDP_HAT_NEUTRAL_CACHE {
        if slot.state.load(Ordering::Acquire) == SLOT_LIVE
            && slot.preparsed.load(Ordering::Relaxed) == key
        {
            let v = slot.neutral.load(Ordering::Relaxed);
            if slot.state.load(Ordering::Acquire) == SLOT_LIVE
                && slot.preparsed.load(Ordering::Relaxed) == key
            {
                return v;
            }
        }
    }
    let mut neutral = HID_HATSWITCH_NEUTRAL;
    if !proxy_vm_range_valid(key, 16, false) {
        return neutral;
    }
    if let Some(get_caps) = resolve_real_hidp_get_specific_value_caps() {
        let mut caps: HidPValueCaps = unsafe { std::mem::zeroed() };
        let mut len = 1u16;
        let st = unsafe {
            get_caps(
                HIDP_INPUT_REPORT,
                HID_USAGE_PAGE_GENERIC_DESKTOP,
                0,
                HID_USAGE_GENERIC_HATSWITCH,
                &mut caps,
                &mut len,
                preparsed_data,
            )
        };
        if st == HIDP_STATUS_SUCCESS && len >= 1 {
            neutral = hid_hatswitch_neutral_for_range(caps.logical_min, caps.logical_max);
        }
    }
    for slot in &HIDP_HAT_NEUTRAL_CACHE {
        if slot.state.load(Ordering::Relaxed) == SLOT_EMPTY
            && slot
                .state
                .compare_exchange(SLOT_EMPTY, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            slot.preparsed.store(key, Ordering::Relaxed);
            slot.neutral.store(neutral, Ordering::Relaxed);
            slot.state.store(SLOT_LIVE, Ordering::Release);
            return neutral;
        }
    }
    let idx = hidp_evict_cursor_next();
    let slot = &HIDP_HAT_NEUTRAL_CACHE[idx];
    if slot
        .state
        .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        slot.preparsed.store(key, Ordering::Relaxed);
        slot.neutral.store(neutral, Ordering::Relaxed);
        slot.state.store(SLOT_LIVE, Ordering::Release);
    }
    neutral
}

#[inline]
fn hidp_evict_cursor_next() -> usize {
    HIDP_HAT_EVICT_CURSOR.fetch_add(1, Ordering::Relaxed) % HIDP_HAT_CACHE_SLOTS
}

#[cfg(test)]
fn reset_direct_hid_tracking_tables() {
    for slot in &SONY_HID_HANDLES {
        slot.handle.store(0, Ordering::Relaxed);
        slot.kind.store(0, Ordering::Relaxed);
        slot.state.store(SLOT_EMPTY, Ordering::Release);
    }
    SONY_HID_HANDLE_COUNT.store(0, Ordering::Release);
    SONY_HID_HANDLE_BLOOM.store(0, Ordering::Release);
    for slot in &NON_HID_HANDLES {
        slot.store(0, Ordering::Relaxed);
    }
    NON_HID_HANDLE_BLOOM.store(0, Ordering::Release);
    LAZY_SONY_HID_DISCOVERED.store(0, Ordering::Relaxed);
    for slot in &HIDP_HAT_NEUTRAL_CACHE {
        slot.preparsed.store(0, Ordering::Relaxed);
        slot.neutral.store(HID_HATSWITCH_NEUTRAL, Ordering::Relaxed);
        slot.state.store(SLOT_EMPTY, Ordering::Release);
    }
    for slot in &PENDING_HID_OVERLAPPED {
        slot.overlapped.store(0, Ordering::Relaxed);
        slot.h_file.store(0, Ordering::Relaxed);
        slot.buf.store(0, Ordering::Relaxed);
        slot.cap.store(0, Ordering::Relaxed);
        slot.kind.store(0, Ordering::Relaxed);
        slot.h_event.store(0, Ordering::Relaxed);
        slot.stashed_ms.store(0, Ordering::Relaxed);
        slot.state.store(SLOT_EMPTY, Ordering::Release);
    }
    PENDING_HID_OVERLAPPED_COUNT.store(0, Ordering::Release);
}

/// Zero-allocation hex parser for `vid[_&]<hex>` / `pid[_&]<hex>` tokens inside lowercase Windows
/// USB & Bluetooth HID device interface paths (e.g. `vid_054c&pid_0ce6`, `vid&0002054c_pid&0ce6`,
/// `vid&02054c&pid&0df2`, `vid&0000054c_pid&000009cc`).
fn extract_hid_vid_pid(s: &str) -> Option<(u32, u32)> {
    fn parse_token_hex(bytes: &[u8], tag: &[u8; 3]) -> Option<u32> {
        let mut i = 0usize;
        while i + 5 <= bytes.len() {
            if &bytes[i..i + 3] == tag && matches!(bytes[i + 3], b'_' | b'&') {
                let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
                if prev_ok {
                    let mut j = i + 4;
                    let mut val = 0u32;
                    let mut digits = 0usize;
                    while j < bytes.len() && digits < 8 {
                        let d = match bytes[j] {
                            b'0'..=b'9' => u32::from(bytes[j] - b'0'),
                            b'a'..=b'f' => u32::from(bytes[j] - b'a' + 10),
                            _ => break,
                        };
                        val = (val << 4) | d;
                        digits += 1;
                        j += 1;
                    }
                    if digits >= 4 && (j == bytes.len() || !bytes[j].is_ascii_hexdigit()) {
                        return Some(val);
                    }
                }
            }
            i += 1;
        }
        None
    }
    let bytes = s.as_bytes();
    let vid = parse_token_hex(bytes, b"vid")?;
    let pid = parse_token_hex(bytes, b"pid")?;
    Some((vid, pid))
}

/// Shared case-insensitive Sony HID device interface path classifier (accepts USB & Bluetooth
/// HID paths under `\\?\hid#` and `\\.\hid#`, including Windows 10/11 BT Classic/BLE PnP formats
/// like `{00001124-...}_vid&0002054c_pid&0ce6`, `vid&02054c&pid&0df2`, and `vid_054c&pid_09cc`).
#[inline]
fn classify_sony_hid_path_str(s: &str) -> SonyHidKind {
    if let Some((vid, pid)) = extract_hid_vid_pid(s) {
        return classify_sony_vid_pid(vid, pid);
    }
    SonyHidKind::None
}

/// Ultra-fast zero-allocation, zero-`RefCell` classifier for Win32 `CreateFileW` HID device
/// interface paths. Rejects 99.999% of normal files on the first UTF-16 code unit (`'\\'`),
/// then matches verified Sony DualSense (`0x0CE6`/`0x0DF2`) and DualShock 4 (`0x05C4`/`0x09CC`/`0x0BA0`)
/// VID/PID tokens across USB and Windows Bluetooth HID paths up to 384 chars without touching
/// `PAGE_VALIDITY_CACHE` TLS `RefCell` or clobbering `GetLastError()`.
unsafe fn classify_sony_hid_path_w(lp_file_name: *const u16) -> SonyHidKind {
    let base = lp_file_name as usize;
    if !is_valid_user_ptr(base) || !proxy_vm_range_valid(base, 2, false) {
        return SonyHidKind::None;
    }
    let first = unsafe { *lp_file_name };
    if first != b'\\' as u16 {
        return SonyHidKind::None;
    }
    if !proxy_vm_range_valid(base, 16, false) {
        return SonyHidKind::None;
    }
    let mut prefix = [0u8; 8];
    for (i, slot) in prefix.iter_mut().enumerate() {
        let cu = unsafe { *lp_file_name.add(i) };
        if cu == 0 || cu > 0x7F {
            return SonyHidKind::None;
        }
        *slot = (cu as u8).to_ascii_lowercase();
    }
    if &prefix != b"\\\\?\\hid#" && &prefix != b"\\\\.\\hid#" {
        return SonyHidKind::None;
    }
    let mut lower = [0u8; 384];
    let mut len = 0usize;
    let mut validated_page = (base + 14) >> 12;
    while len < lower.len() {
        let cur_ptr = unsafe { lp_file_name.add(8 + len) };
        let cur_addr = cur_ptr as usize;
        let end_page = (cur_addr + 1) >> 12;
        if end_page != validated_page {
            if !proxy_vm_range_valid(cur_addr, 2, false) {
                return SonyHidKind::None;
            }
            validated_page = end_page;
        }
        let cu = unsafe { *cur_ptr };
        if cu == 0 {
            break;
        }
        lower[len] = if cu <= 0x7F {
            (cu as u8).to_ascii_lowercase()
        } else {
            b'?'
        };
        len += 1;
    }
    let Ok(s) = std::str::from_utf8(&lower[..len]) else {
        return SonyHidKind::None;
    };
    classify_sony_hid_path_str(s)
}

/// Zero-allocation, zero-`RefCell` ANSI equivalent of [`classify_sony_hid_path_w`] for `CreateFileA`.
unsafe fn classify_sony_hid_path_a(lp_file_name: *const u8) -> SonyHidKind {
    let base = lp_file_name as usize;
    if !is_valid_user_ptr(base) || !proxy_vm_range_valid(base, 1, false) {
        return SonyHidKind::None;
    }
    let first = unsafe { *lp_file_name };
    if first != b'\\' {
        return SonyHidKind::None;
    }
    if !proxy_vm_range_valid(base, 8, false) {
        return SonyHidKind::None;
    }
    let mut prefix = [0u8; 8];
    for (i, slot) in prefix.iter_mut().enumerate() {
        let b = unsafe { *lp_file_name.add(i) };
        if b == 0 {
            return SonyHidKind::None;
        }
        *slot = b.to_ascii_lowercase();
    }
    if &prefix != b"\\\\?\\hid#" && &prefix != b"\\\\.\\hid#" {
        return SonyHidKind::None;
    }
    let mut lower = [0u8; 384];
    let mut len = 0usize;
    let mut validated_page = (base + 7) >> 12;
    while len < lower.len() {
        let cur_ptr = unsafe { lp_file_name.add(8 + len) };
        let cur_addr = cur_ptr as usize;
        let cur_page = cur_addr >> 12;
        if cur_page != validated_page {
            if !proxy_vm_range_valid(cur_addr, 1, false) {
                return SonyHidKind::None;
            }
            validated_page = cur_page;
        }
        let b = unsafe { *cur_ptr };
        if b == 0 {
            break;
        }
        lower[len] = if b <= 0x7F {
            b.to_ascii_lowercase()
        } else {
            b'?'
        };
        len += 1;
    }
    let Ok(s) = std::str::from_utf8(&lower[..len]) else {
        return SonyHidKind::None;
    };
    classify_sony_hid_path_str(s)
}

/// Standard IEEE 802.3 CRC-32 seeded with Bluetooth HIDP `DATA | INPUT` header byte `0xA1`
/// over `report[0..74]` for Sony DualSense (`0x31`, 78 B) & DualShock 4 (`0x11`, 78 B) BT reports.
#[inline]
fn crc32_ieee_step(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    crc
}

#[inline]
fn sony_bt_hid_crc32(report_prefix: &[u8]) -> u32 {
    let crc = crc32_ieee_step(0xFFFF_FFFF, &[0xA1]);
    !crc32_ieee_step(crc, report_prefix)
}

const RAW_HID_DEV_CACHE_SLOTS: usize = 16;

struct RawHidDevCacheSlot {
    state: AtomicU32,
    handle: AtomicUsize,
    kind: AtomicU8,
}

impl RawHidDevCacheSlot {
    const fn new() -> Self {
        Self {
            state: AtomicU32::new(SLOT_EMPTY),
            handle: AtomicUsize::new(0),
            kind: AtomicU8::new(0),
        }
    }
}

/// 100% lock-free, zero-heap 16-slot RawInput `hDevice -> SonyHidKind` cache (`#60`).
/// Replaces the old `Mutex<HashMap>` so 1000 Hz HID RawInput threads never block or allocate!
static RAW_HID_DEV_CACHE: [RawHidDevCacheSlot; RAW_HID_DEV_CACHE_SLOTS] =
    [const { RawHidDevCacheSlot::new() }; RAW_HID_DEV_CACHE_SLOTS];
static RAW_HID_DEV_EVICT_CURSOR: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn lookup_raw_hid_dev_cache(key: usize) -> Option<SonyHidKind> {
    for slot in &RAW_HID_DEV_CACHE {
        if slot.state.load(Ordering::Acquire) == SLOT_LIVE && slot.handle.load(Ordering::Relaxed) == key
        {
            let k = slot.kind.load(Ordering::Relaxed);
            if slot.state.load(Ordering::Acquire) == SLOT_LIVE
                && slot.handle.load(Ordering::Relaxed) == key
            {
                return Some(SonyHidKind::from_u32(u32::from(k)));
            }
        }
    }
    None
}

fn store_raw_hid_dev_cache(key: usize, kind: SonyHidKind) {
    if key == 0 {
        return;
    }
    let kv = kind.to_u32() as u8;
    for slot in &RAW_HID_DEV_CACHE {
        if slot.state.load(Ordering::Acquire) == SLOT_LIVE
            && slot.handle.load(Ordering::Relaxed) == key
            && slot
                .state
                .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let matched = slot.handle.load(Ordering::Relaxed) == key;
            if matched {
                slot.kind.store(kv, Ordering::Relaxed);
            }
            slot.state.store(SLOT_LIVE, Ordering::Release);
            if matched {
                return;
            }
        }
    }
    for slot in &RAW_HID_DEV_CACHE {
        if slot.state.load(Ordering::Relaxed) == SLOT_EMPTY
            && slot
                .state
                .compare_exchange(SLOT_EMPTY, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            slot.handle.store(key, Ordering::Relaxed);
            slot.kind.store(kv, Ordering::Relaxed);
            slot.state.store(SLOT_LIVE, Ordering::Release);
            return;
        }
    }
    let idx = RAW_HID_DEV_EVICT_CURSOR.fetch_add(1, Ordering::Relaxed) % RAW_HID_DEV_CACHE_SLOTS;
    let slot = &RAW_HID_DEV_CACHE[idx];
    if slot
        .state
        .compare_exchange(SLOT_LIVE, SLOT_LOCKED, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        slot.handle.store(key, Ordering::Relaxed);
        slot.kind.store(kv, Ordering::Relaxed);
        slot.state.store(SLOT_LIVE, Ordering::Release);
    }
}

#[cfg(test)]
fn reset_raw_hid_dev_cache() {
    for slot in &RAW_HID_DEV_CACHE {
        slot.handle.store(0, Ordering::Relaxed);
        slot.kind.store(0, Ordering::Relaxed);
        slot.state.store(SLOT_EMPTY, Ordering::Release);
    }
}

fn resolve_get_raw_input_device_info_w() -> Option<GetRawInputDeviceInfoWFn> {
    static FN: OnceLock<Option<GetRawInputDeviceInfoWFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let h = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if h.is_null() {
            return None;
        }
        GetProcAddress(h, b"GetRawInputDeviceInfoW\0".as_ptr()).map(|p| {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, GetRawInputDeviceInfoWFn>(p)
        })
    })
}

fn classify_raw_hid_device(h_device: *mut c_void) -> SonyHidKind {
    if h_device.is_null() || !karma_dx12::config::controller_support_enabled() {
        return SonyHidKind::None;
    }
    let key = h_device as usize;
    if let Some(cached) = lookup_raw_hid_dev_cache(key) {
        return cached;
    }
    let mut kind = SonyHidKind::None;
    if let Some(get_info) = resolve_get_raw_input_device_info_w() {
        let _err_guard = LastErrorGuard::save();
        let mut info = RidDeviceInfo {
            cb_size: std::mem::size_of::<RidDeviceInfo>() as u32,
            dw_type: 0,
            hid: RidDeviceInfoHid {
                dw_vendor_id: 0,
                dw_product_id: 0,
                dw_version_number: 0,
                us_usage_page: 0,
                us_usage: 0,
            },
            _union_pad: [0; 2],
        };
        let mut sz = std::mem::size_of::<RidDeviceInfo>() as u32;
        // SAFETY: valid `user32!GetRawInputDeviceInfoW` entrypoint & initialized 32-byte `RID_DEVICE_INFO`.
        let ret = unsafe {
            get_info(
                h_device,
                RIDI_DEVICEINFO,
                (&mut info as *mut RidDeviceInfo).cast(),
                &mut sz,
            )
        };
        if ret > 0
            && ret != u32::MAX
            && info.dw_type == RIM_TYPEHID
            && info.hid.us_usage_page == HID_USAGE_PAGE_GENERIC_DESKTOP
            && matches!(info.hid.us_usage, 0x04 | 0x05 | 0x08)
        {
            kind = classify_sony_vid_pid(info.hid.dw_vendor_id, info.hid.dw_product_id);
        }
    }
    store_raw_hid_dev_cache(key, kind);
    kind
}

#[inline]
fn norm_hid_u8_axis(raw: u8, invert: bool) -> f32 {
    const DZ: f32 = 0.24;
    let centered = (f32::from(raw) - 127.5) / 127.5;
    let v = if invert { -centered } else { centered };
    if v.abs() <= DZ {
        0.0
    } else {
        ((v.abs() - DZ) / (1.0 - DZ)).clamp(0.0, 1.0).copysign(v)
    }
}

struct SonyHidParsed {
    mask: u32,
    lt: u8,
    rt: u8,
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    lx_i: usize,
    ly_i: usize,
    rx_i: usize,
    ry_i: usize,
    lt_i: usize,
    rt_i: usize,
    b0_i: usize,
    b1_i: usize,
    b2_i: Option<usize>,
    b2_btn_mask: u8,
    has_bt_crc: bool,
    detect_bit: u32,
}

/// Parses standard Sony PS5 DualSense & PS4 DualShock 4 USB / Bluetooth HID input reports.
///
/// Correctly disambiguates Bluetooth short Report `0x01` even when Windows pads `dwSizeHid` to
/// 78 bytes or 64 bytes (even with L2/R2 held!), decodes BOTH Left-Stick (`lx`/`ly`) and
/// Right-Stick (`rx`/`ry`), and accepts genuine DualSense Bluetooth extended Report `0x31` INPUT
/// packets (payload shifted `+1` vs USB `0x01`, IEEE CRC-32 at `74..78` for `len >= 78`).
fn parse_sony_hid_report(kind: SonyHidKind, report: &[u8]) -> Option<SonyHidParsed> {
    if report.is_empty() {
        return None;
    }
    let (lx_i, ly_i, lt_i, rt_i, b0_i, b1_i, b2_i, b2_btn_mask, has_bt_crc, detect_bit) =
        match (kind, report[0], report.len()) {
            // DualSense USB (Report ID 0x01, 64B full report) vs BT short Report 0x01 zero-padded to 64B:
            // On BT short 0x01, bytes 10..64 are always zero, byte 5 holds `b0` (hat `0..=8`), byte 6
            // holds `b1` (L2/R2 digital bits `0x04`/`0x08`), byte 7 holds `b2` (`<= 0x07`), and bytes
            // 8/9 hold L2/R2 analog triggers. Detect BT short 0x01 cleanly even when L2/R2 are pulled!
            (SonyHidKind::DualSense, 0x01, 64) => {
                let tail_all_zero = report[10..].iter().all(|&b| b == 0);
                let bt_trigger_sig = report[5] == 0x08
                    && (report[6] & 0x0C) != 0
                    && (report[6] & !0x0F) == 0
                    && report[7] <= 0x07
                    && ((report[6] & 0x04) == 0 || report[8] > 0)
                    && ((report[6] & 0x08) == 0 || report[9] > 0);
                if tail_all_zero
                    && (report[5] & 0x0F) <= 8
                    && ((report[8] == 0 && report[9] == 0)
                        || (report[8] & 0x0F) > 8
                        || bt_trigger_sig)
                {
                    (1, 2, 8, 9, 5, 6, Some(7), 0x07, false, PROXY_CTRL_DS_BT_01)
                } else {
                    (1, 2, 5, 6, 8, 9, Some(10), 0x07, false, PROXY_CTRL_DS_USB_01)
                }
            }
            // DualSense Bluetooth short mode (Report ID 0x01, 10B..63B or 78B+ max-report-size padded!)
            (SonyHidKind::DualSense, 0x01, len) if len >= 10 => {
                (1, 2, 8, 9, 5, 6, Some(7), 0x07, false, PROXY_CTRL_DS_BT_01)
            }
            // DualSense Bluetooth extended mode (Report ID 0x31, 78B or oversized BT HID buffer):
            // Byte 1 is `(seq << 4) | 0x01` on real DualSense BT INPUT packets (`0x02` is output-only,
            // though some stacks/adapters use `0x02` or `0x00` with live payload bytes in `report[2..12]`).
            // Reject ONLY uninitialized all-zero dummy `[0x31, 0, 0, ...]` buffers!
            (SonyHidKind::DualSense, 0x31, len)
                if len >= 12
                    && ((report[1] & 0x03) != 0 || report[2..12].iter().any(|&b| b != 0)) =>
            {
                (2, 3, 6, 7, 9, 10, Some(11), 0x07, len >= 78, PROXY_CTRL_DS_BT_31)
            }
            // DualShock 4 USB (Report ID 0x01, 64B) & Bluetooth short mode (10B / 78B)
            (SonyHidKind::DualShock4, 0x01, len) if len >= 10 => {
                (1, 2, 8, 9, 5, 6, Some(7), 0x03, false, PROXY_CTRL_DS4_01)
            }
            // DualShock 4 Bluetooth extended mode (Report ID 0x11, 78B or oversized BT HID buffer)
            (SonyHidKind::DualShock4, 0x11, len) if len >= 12 => {
                (3, 4, 10, 11, 7, 8, Some(9), 0x03, len >= 78, PROXY_CTRL_DS4_BT_11)
            }
            _ => return None,
        };
    let rx_i = lx_i + 2;
    let ry_i = ly_i + 2;
    let b0 = report[b0_i];
    // Standard Sony HID hat nibble is strictly `0..=7` (8 directions) or `8` (neutral); reject junk `9..=15`!
    if (b0 & 0x0F) > 8 {
        return None;
    }
    let b1 = report[b1_i];
    let mut mask = 0u32;
    match b0 & 0x0F {
        0 => mask |= 0x0040,          // N (Up)
        1 => mask |= 0x0040 | 0x0200, // NE
        2 => mask |= 0x0200,          // E (Right)
        3 => mask |= 0x0080 | 0x0200, // SE
        4 => mask |= 0x0080,          // S (Down)
        5 => mask |= 0x0080 | 0x0100, // SW
        6 => mask |= 0x0100,          // W (Left)
        7 => mask |= 0x0040 | 0x0100, // NW
        _ => {}
    }
    if (b0 & 0x10) != 0 { mask |= 0x0010; } // Square -> X
    if (b0 & 0x20) != 0 { mask |= 0x0004; } // Cross  -> A (Select)
    if (b0 & 0x40) != 0 { mask |= 0x0008; } // Circle -> B (Back)
    if (b0 & 0x80) != 0 { mask |= 0x0020; } // Triangle -> Y
    if (b1 & 0x01) != 0 { mask |= 0x0400; } // L1 -> LB
    if (b1 & 0x02) != 0 { mask |= 0x0800; } // R1 -> RB
    if (b1 & 0x10) != 0 { mask |= 0x0002; } // Create/Share -> Back
    if (b1 & 0x20) != 0 { mask |= 0x0001; } // Options -> Start
    if (b1 & 0x40) != 0 { mask |= 0x1000; } // L3
    if (b1 & 0x80) != 0 { mask |= 0x2000; } // R3
    let lt = report[lt_i];
    let rt = report[rt_i];
    let lx = norm_hid_u8_axis(report[lx_i], false);
    let ly = norm_hid_u8_axis(report[ly_i], true);
    let rx = norm_hid_u8_axis(report[rx_i], false);
    let ry = norm_hid_u8_axis(report[ry_i], true);
    Some(SonyHidParsed {
        mask,
        lt,
        rt,
        lx,
        ly,
        rx,
        ry,
        lx_i,
        ly_i,
        rx_i,
        ry_i,
        lt_i,
        rt_i,
        b0_i,
        b1_i,
        b2_i,
        b2_btn_mask,
        has_bt_crc,
        detect_bit,
    })
}

#[repr(C)]
struct RawInputHeader {
    dw_type: u32,
    dw_size: u32,
    h_device: *mut c_void,
    w_param: usize,
}

#[repr(C)]
struct RawMouse {
    us_flags: u16,
    _pad: u16,
    ul_buttons: u32,
    ul_raw_buttons: u32,
    l_last_x: i32,
    l_last_y: i32,
    ul_extra_information: u32,
}

#[repr(C)]
struct RawInputMousePacket {
    header: RawInputHeader,
    mouse: RawMouse,
}

#[repr(C)]
struct RawKeyboard {
    make_code: u16,
    flags: u16,
    reserved: u16,
    vkey: u16,
    message: u32,
    extra_information: u32,
}

#[repr(C)]
struct RawInputKeyboardPacket {
    header: RawInputHeader,
    keyboard: RawKeyboard,
}

#[repr(C)]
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
struct XInputState {
    dw_packet_number: u32,
    gamepad: XInputGamepad,
}

#[repr(C)]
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

#[repr(C)]
#[derive(Clone, Copy)]
struct ImageImportDescriptor {
    original_first_thunk: u32,
    time_date_stamp: u32,
    forwarder_chain: u32,
    name: u32,
    first_thunk: u32,
}

unsafe extern "system" fn hook_get_async_key_state(vk: i32) -> i16 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    ensure_early_ctrl_hooks_installed_outside_dllmain();
    if vk >= 0 && !(vk == 0x73 && is_real_alt_held()) && karma_dx12::blocks_game_vk(vk as u32) {
        return 0;
    }
    let orig_ptr = ORIG_GET_ASYNC_KEY_STATE.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: GetAsyncKeyStateFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(vk) }
}

unsafe extern "system" fn hook_get_key_state(vk: i32) -> i16 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    ensure_early_ctrl_hooks_installed_outside_dllmain();
    if vk >= 0 && !(vk == 0x73 && is_real_alt_held()) && karma_dx12::blocks_game_vk(vk as u32) {
        return 0;
    }
    let orig_ptr = ORIG_GET_KEY_STATE.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: GetKeyStateFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(vk) }
}

unsafe extern "system" fn hook_get_keyboard_state(lp_key_state: *mut u8) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    ensure_early_ctrl_hooks_installed_outside_dllmain();
    let orig_ptr = ORIG_GET_KEYBOARD_STATE.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: GetKeyboardStateFn = unsafe { std::mem::transmute(orig_ptr) };
    let ok = unsafe { orig(lp_key_state) };
    if ok != 0 && is_valid_user_ptr(lp_key_state as usize) && karma_dx12::enabled() {
        let buf_alt = unsafe { (*lp_key_state.add(0x12) & 0x80) != 0 };
        let buf_ctrl = unsafe { (*lp_key_state.add(0x11) & 0x80) != 0 };
        let alt_only = !buf_ctrl && (buf_alt || is_real_alt_held());
        let open_vk = karma_dx12::open_key_vk();
        let is_open = karma_dx12::is_open();
        for vk in 0u32..256u32 {
            if (vk == 0x73 && alt_only) || (alt_only && !is_open && open_vk != 0 && vk == open_vk) {
                continue;
            }
            if karma_dx12::blocks_game_vk(vk) {
                unsafe {
                    *lp_key_state.add(vk as usize) = 0;
                }
            }
        }
    }
    ok
}

/// Neutralizes removed `PeekMessageW/A` and `GetMessageW/A` key/char events BEFORE the host's
/// Win32 message loop inspects `msg.message` or calls `DispatchMessageW` (covering hosts that
/// bind `F7`/Arrow keys inside their message loop or install a `GWLP_WNDPROC` subclass above
/// `proxy_wndproc`!). Preserves exact `DOWN`/`UP` pairing via `PEEK_SWALLOWED_VKS` so keys held
/// BEFORE opening KARMA always deliver their `WM_KEYUP` cleanly. Never modifies `PM_NOREMOVE`
/// peeks or unblocked closed-menu keys (~1 ns idle overhead).
#[inline]
unsafe fn filter_win32_message_key(lp_msg: *mut WinMsg, is_removed: bool, ret: i32) {
    const WM_DEADCHAR: u32 = 0x0103;
    const WM_SYSDEADCHAR: u32 = 0x0107;
    const WM_UNICHAR: u32 = 0x0109;
    if ret <= 0
        || !is_removed
        || !is_valid_user_ptr(lp_msg as usize)
        || !karma_dx12::enabled()
    {
        return;
    }
    let m = unsafe { (*lp_msg).message };
    if matches!(m, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let vk = unsafe { ((*lp_msg).wparam & 0xFFFF) as u32 };
        let lparam = unsafe { (*lp_msg).lparam };
        if vk == 0x14 {
            if let Some(gks) = resolve_real_user32_get_key_state() {
                karma_dx12::note_caps_lock_state(unsafe { (gks(0x14) & 1) != 0 });
            }
        }
        let alt_mod = is_win32_alt_modified_key_msg(m, vk, lparam, is_real_alt_held());
        // GH #156: NEVER neutralize `Alt+F4` (`WM_SYSKEYDOWN(VK_F4)` or `VK_F4` with `Alt` held)
        // into `WM_NULL`, even when `open_key_vk == F4`, `detached_cam_hotkey_vk == F4`, or menu is open!
        if vk == 0x73 && alt_mod {
            return;
        }
        let open_vk = karma_dx12::open_key_vk();
        if !alt_mod && open_vk != 0 && vk == open_vk {
            if ((lparam as usize) & (1usize << 30)) == 0 {
                let ctrl_held = resolve_real_user32_get_key_state()
                    .is_some_and(|gks| unsafe { gks(0x11) < 0 });
                karma_dx12::notify_wndproc_open_key(ctrl_held);
            }
            unsafe {
                (*lp_msg).message = 0; // WM_NULL (documented Win32 no-op for TranslateMessage / DispatchMessage)
                (*lp_msg).wparam = 0;
                (*lp_msg).lparam = 0;
            }
            return;
        }
        if !(alt_mod && open_vk != 0 && vk == open_vk && !karma_dx12::is_open())
            && karma_dx12::blocks_game_vk(vk)
        {
            mark_vk_bit(&PEEK_SWALLOWED_VKS, vk);
            unsafe {
                (*lp_msg).message = 0;
                (*lp_msg).wparam = 0;
                (*lp_msg).lparam = 0;
            }
        }
    } else if matches!(m, WM_KEYUP | WM_SYSKEYUP) {
        let vk = unsafe { ((*lp_msg).wparam & 0xFFFF) as u32 };
        let lparam = unsafe { (*lp_msg).lparam };
        if vk == 0x14 {
            if let Some(gks) = resolve_real_user32_get_key_state() {
                karma_dx12::note_caps_lock_state(unsafe { (gks(0x14) & 1) != 0 });
            }
        }
        let alt_mod = is_win32_alt_modified_key_msg(m, vk, lparam, is_real_alt_held());
        if vk == 0x73 && alt_mod {
            return;
        }
        let open_vk = karma_dx12::open_key_vk();
        if take_vk_bit(&PEEK_SWALLOWED_VKS, vk) || (!alt_mod && open_vk != 0 && vk == open_vk) {
            unsafe {
                (*lp_msg).message = 0;
                (*lp_msg).wparam = 0;
                (*lp_msg).lparam = 0;
            }
        }
    } else if matches!(
        m,
        WM_CHAR | WM_SYSCHAR | WM_DEADCHAR | WM_SYSDEADCHAR | WM_UNICHAR
    ) && karma_dx12::blocks_game_char()
    {
        if m == WM_CHAR
            && ((unsafe { (*lp_msg).lparam as usize } >> 16) & 0xFF) == 0
            && let Some(ch) = char::from_u32(unsafe { ((*lp_msg).wparam & 0xFFFF) as u32 })
        {
            karma_dx12::push_synthetic_text_char(ch);
        }
        unsafe {
            (*lp_msg).message = 0;
            (*lp_msg).wparam = 0;
            (*lp_msg).lparam = 0;
        }
    }
}

#[inline]
unsafe fn peek_message_filter_open_key(lp_msg: *mut WinMsg, w_remove_msg: u32, ret: i32) {
    const PM_REMOVE: u32 = 0x0001;
    unsafe { filter_win32_message_key(lp_msg, (w_remove_msg & PM_REMOVE) != 0, ret) };
}

unsafe extern "system" fn hook_peek_message_w(
    lp_msg: *mut WinMsg,
    hwnd: HWND,
    msg_filter_min: u32,
    msg_filter_max: u32,
    w_remove_msg: u32,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    ensure_early_ctrl_hooks_installed_outside_dllmain();
    let orig_ptr = ORIG_PEEK_MESSAGE_W.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: PeekMessageFn = unsafe { std::mem::transmute(orig_ptr) };
    let ret = unsafe { orig(lp_msg, hwnd, msg_filter_min, msg_filter_max, w_remove_msg) };
    unsafe { peek_message_filter_open_key(lp_msg, w_remove_msg, ret) };
    ret
}

unsafe extern "system" fn hook_peek_message_a(
    lp_msg: *mut WinMsg,
    hwnd: HWND,
    msg_filter_min: u32,
    msg_filter_max: u32,
    w_remove_msg: u32,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    ensure_early_ctrl_hooks_installed_outside_dllmain();
    let orig_ptr = ORIG_PEEK_MESSAGE_A.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: PeekMessageFn = unsafe { std::mem::transmute(orig_ptr) };
    let ret = unsafe { orig(lp_msg, hwnd, msg_filter_min, msg_filter_max, w_remove_msg) };
    unsafe { peek_message_filter_open_key(lp_msg, w_remove_msg, ret) };
    ret
}

unsafe extern "system" fn hook_get_message_w(
    lp_msg: *mut WinMsg,
    hwnd: HWND,
    msg_filter_min: u32,
    msg_filter_max: u32,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    ensure_early_ctrl_hooks_installed_outside_dllmain();
    let orig_ptr = ORIG_GET_MESSAGE_W.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return -1;
    }
    let orig: GetMessageFn = unsafe { std::mem::transmute(orig_ptr) };
    let ret = unsafe { orig(lp_msg, hwnd, msg_filter_min, msg_filter_max) };
    unsafe { filter_win32_message_key(lp_msg, true, ret) };
    ret
}

unsafe extern "system" fn hook_get_message_a(
    lp_msg: *mut WinMsg,
    hwnd: HWND,
    msg_filter_min: u32,
    msg_filter_max: u32,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    ensure_early_ctrl_hooks_installed_outside_dllmain();
    let orig_ptr = ORIG_GET_MESSAGE_A.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return -1;
    }
    let orig: GetMessageFn = unsafe { std::mem::transmute(orig_ptr) };
    let ret = unsafe { orig(lp_msg, hwnd, msg_filter_min, msg_filter_max) };
    unsafe { filter_win32_message_key(lp_msg, true, ret) };
    ret
}

/// Filters `winmm.dll!joyGetPosEx` (legacy/classic WinMM joystick polling) so D-Pad POV (`dwPOV`)
/// never leaks to the game while KARMA is open or in modal capture, and full-block mode also
/// neutralizes buttons & axes (while leaving KARMA's own internal WinMM poller untouched!).
unsafe extern "system" fn hook_winmm_joy_get_pos_ex(u_joy_id: u32, pji: *mut JoyInfoEx) -> u32 {
    const JOY_POVCENTERED: u32 = 0xFFFF;
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 165; // JOYERR_PARMS
    };
    let orig_ptr = ORIG_WINMM_JOY_GET_POS_EX.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 165; // JOYERR_PARMS
    }
    let orig: WinmmJoyGetPosExFn = unsafe { std::mem::transmute(orig_ptr) };
    let res = unsafe { orig(u_joy_id, pji) };
    if res != 0
        || !is_valid_user_ptr(pji as usize)
        || !karma_dx12::enabled()
        || !karma_dx12::config::controller_support_enabled()
        || !proxy_vm_range_valid(pji as usize, std::mem::size_of::<JoyInfoEx>(), true)
    {
        return res;
    }
    let info = unsafe { &mut *pji };
    if (info.dw_size as usize) < std::mem::size_of::<JoyInfoEx>() {
        return res;
    }
    let block_all_pad = karma_dx12::blocks_game_all_analog_and_mouse()
        && !karma_dx12::config::controller_passthrough_while_open();
    if block_all_pad {
        info.dw_xpos = 0x8000;
        info.dw_ypos = 0x8000;
        info.dw_zpos = 0x8000;
        info.dw_rpos = 0x8000;
        info.dw_upos = 0x8000;
        info.dw_vpos = 0x8000;
        info.dw_buttons = 0;
        info.dw_button_number = 0;
        info.dw_pov = JOY_POVCENTERED;
    } else if karma_dx12::blocks_game_pad_capture() {
        info.dw_buttons = 0;
        info.dw_button_number = 0;
        info.dw_pov = JOY_POVCENTERED;
    } else if karma_dx12::blocks_game_dpad() {
        info.dw_pov = JOY_POVCENTERED;
    }
    res
}

/// Filters a single Sony DualSense / DualShock 4 HID input report in-place:
/// - Always feeds unmasked live state to KARMA's lock-free RawHID poller.
/// - `Block ALL` mode: centers sticks (`128`), zeroes triggers (`0`), neutralizes hat (`0x08`),
///   and clears face/shoulder/system buttons (preserving DS4's 6-bit packet counter in `b2`).
/// - Modal capture: clears hat + face/shoulder/system buttons (preserves L3/R3 & sticks/triggers).
/// - Menu open (`Block ALL` OFF): neutralizes D-Pad hat (`0x08`) AND clears Cross (`0x20`) + Circle (`0x40`),
///   leaving Square (`0x10`), Triangle (`0x80`), L1/R1, L2/R2, sticks & triggers untouched!
/// - Closed toggle-chord / post-close release latch: masks hat and any still-latched Cross/Circle.
/// - Bluetooth extended reports (`0x31` / `0x11`, 78 B): whenever mutated, recomputes IEEE CRC-32
///   over `[0xA1] + rep[0..74]` into `rep[74..78]` so strict Bluetooth readers never drop the packet!
fn filter_sony_hid_report_in_place(kind: SonyHidKind, rep: &mut [u8]) {
    if !karma_dx12::config::controller_support_enabled() {
        return;
    }
    let Some(p) = parse_sony_hid_report(kind, rep) else {
        return;
    };
    note_proxy_controller_detected(p.detect_bit);
    karma_dx12::note_raw_hid_gamepad_axes(
        p.mask,
        p.lt,
        p.rt,
        p.lx,
        p.ly,
        p.rx,
        p.ry,
        karma_dx12::PAD_KIND_PLAYSTATION,
    );
    let mut mutated = false;
    let mut set_byte = |buf: &mut [u8], idx: usize, val: u8| {
        if buf[idx] != val {
            buf[idx] = val;
            mutated = true;
        }
    };
    if karma_dx12::blocks_game_controller_analog() {
        set_byte(rep, p.lx_i, 128);
        set_byte(rep, p.ly_i, 128);
        set_byte(rep, p.rx_i, 128);
        set_byte(rep, p.ry_i, 128);
        set_byte(rep, p.lt_i, 0);
        set_byte(rep, p.rt_i, 0);
        set_byte(rep, p.b0_i, 0x08);
        set_byte(rep, p.b1_i, 0);
        if let Some(b2_i) = p.b2_i {
            let masked = rep[b2_i] & !p.b2_btn_mask;
            set_byte(rep, b2_i, masked);
        }
    } else {
        let block_capture = karma_dx12::blocks_game_pad_capture();
        let menu_open = karma_dx12::is_open();
        let block_dpad = karma_dx12::blocks_game_dpad();
        if block_capture {
            set_byte(rep, p.b0_i, 0x08); // Neutral hat + clear Square/Cross/Circle/Triangle
            let b1_masked = rep[p.b1_i] & 0xC0; // Preserve L3/R3, clear L1/R1/L2/R2/Create/Options
            set_byte(rep, p.b1_i, b1_masked);
            if let Some(b2_i) = p.b2_i {
                let masked = rep[b2_i] & !p.b2_btn_mask;
                set_byte(rep, b2_i, masked);
            }
        } else if menu_open {
            // Neutral hat (0x08) + clear Cross (0x20) & Circle (0x40); keep Square (0x10) & Triangle (0x80)!
            let b0_masked = (rep[p.b0_i] & 0x90) | 0x08;
            set_byte(rep, p.b0_i, b0_masked);
        } else {
            let chord_suppress = karma_dx12::raw_hid_toggle_chord_suppress_bridge_mask(p.mask);
            let mut b0 = rep[p.b0_i];
            let mut b1 = rep[p.b1_i];
            if block_dpad || (chord_suppress & 0x03C0) != 0 {
                b0 = (b0 & 0xF0) | 0x08;
            }
            if (chord_suppress & 0x0010) != 0 { b0 &= !0x10; } // Square / X
            if (chord_suppress & 0x0004) != 0 { b0 &= !0x20; } // Cross / A
            if (chord_suppress & 0x0008) != 0 { b0 &= !0x40; } // Circle / B
            if (chord_suppress & 0x0020) != 0 { b0 &= !0x80; } // Triangle / Y
            if (chord_suppress & 0x0400) != 0 || should_suppress_lb_for_game() {
                b1 &= !0x01; // L1 / LB (also masks closed-menu shift mode `GH #77` + recomputes BT CRC)
            }
            if (chord_suppress & 0x0800) != 0 { b1 &= !0x02; } // R1 / RB
            if (chord_suppress & 0x0002) != 0 { b1 &= !0x10; } // Create / Share
            if (chord_suppress & 0x0001) != 0 { b1 &= !0x20; } // Options / Start
            if (chord_suppress & 0x1000) != 0 { b1 &= !0x40; } // L3
            if (chord_suppress & 0x2000) != 0 { b1 &= !0x80; } // R3
            if (b0 & 0x20) != 0 && karma_dx12::blocks_game_sdl_gamepad_button(0) {
                b0 &= !0x20;
            }
            if (b0 & 0x40) != 0 && karma_dx12::blocks_game_sdl_gamepad_button(1) {
                b0 &= !0x40;
            }
            set_byte(rep, p.b0_i, b0);
            set_byte(rep, p.b1_i, b1);
        }
    }
    if mutated && p.has_bt_crc && rep.len() >= 78 {
        let crc = sony_bt_hid_crc32(&rep[..74]);
        rep[74..78].copy_from_slice(&crc.to_le_bytes());
    }
}

#[inline]
unsafe fn process_sony_direct_hid_report(kind: SonyHidKind, buf: *mut c_void, len: usize) {
    let addr = buf as usize;
    if kind == SonyHidKind::None
        || !is_valid_user_ptr(addr)
        || !(10..=SONY_HID_MAX_REPORT_BYTES).contains(&len)
        || !karma_dx12::enabled()
        || !karma_dx12::config::controller_support_enabled()
        || !proxy_vm_range_valid(addr, len, true)
    {
        return;
    }
    let rep = unsafe { std::slice::from_raw_parts_mut(buf as *mut u8, len) };
    filter_sony_hid_report_in_place(kind, rep);
}

/// Shared in-place filter for a single `RAWINPUT` packet returned by `GetRawInputData` or
/// `GetRawInputBuffer`, preserving exact make/break (`DOWN`/`UP`) pairing so keys & mouse buttons
/// held BEFORE opening KARMA ALWAYS deliver their release packets cleanly to the game!
unsafe fn filter_raw_input_packet(p_data: *mut c_void, pkt_len: usize) {
    const RI_KEY_BREAK: u16 = 0x0001;
    const RI_MOUSE_BTN_PAIRS: [(u16, u16, u32); 5] = [
        (0x0001, 0x0002, 1 << 0), // LBUTTON
        (0x0004, 0x0008, 1 << 1), // RBUTTON
        (0x0010, 0x0020, 1 << 2), // MBUTTON
        (0x0040, 0x0080, 1 << 3), // XBUTTON1
        (0x0100, 0x0200, 1 << 4), // XBUTTON2
    ];
    if !is_valid_user_ptr(p_data as usize) || pkt_len < std::mem::size_of::<RawHidHeader>() {
        return;
    }
    let hdr = unsafe { &*(p_data as *const RawInputHeader) };
    if hdr.dw_type == RIM_TYPEMOUSE && pkt_len >= std::mem::size_of::<RawInputMousePacket>() {
        let pkt = unsafe { &mut *(p_data as *mut RawInputMousePacket) };
        let block_all = karma_dx12::blocks_game_all_analog_and_mouse()
            || karma_dx12::is_spooner_or_detached_cam_active();
        if block_all {
            let orig_flags = (pkt.mouse.ul_buttons & 0xFFFF) as u16;
            let mut kept_up_flags = 0u16;
            for &(down_f, up_f, bit) in &RI_MOUSE_BTN_PAIRS {
                if (orig_flags & down_f) != 0 {
                    RAWINPUT_SWALLOWED_MOUSE_BTNS.fetch_or(bit, Ordering::Relaxed);
                }
                if (orig_flags & up_f) != 0 {
                    // Only suppress `UP` if we swallowed its matching `DOWN`; pre-open held buttons pass `UP`!
                    let was_swallowed =
                        (RAWINPUT_SWALLOWED_MOUSE_BTNS.fetch_and(!bit, Ordering::Relaxed) & bit) != 0;
                    if !was_swallowed {
                        kept_up_flags |= up_f;
                    }
                }
            }
            pkt.mouse.ul_buttons = u32::from(kept_up_flags);
            pkt.mouse.ul_raw_buttons = 0;
            pkt.mouse.l_last_x = 0;
            pkt.mouse.l_last_y = 0;
            pkt.mouse.ul_extra_information = 0;
        } else if RAWINPUT_SWALLOWED_MOUSE_BTNS.load(Ordering::Relaxed) != 0 {
            // Menu just closed: strip any trailing `UP` whose `DOWN` was swallowed while open.
            let mut flags = (pkt.mouse.ul_buttons & 0xFFFF) as u16;
            for &(_down_f, up_f, bit) in &RI_MOUSE_BTN_PAIRS {
                if (flags & up_f) != 0
                    && (RAWINPUT_SWALLOWED_MOUSE_BTNS.fetch_and(!bit, Ordering::Relaxed) & bit) != 0
                {
                    flags &= !up_f;
                }
            }
            pkt.mouse.ul_buttons = (pkt.mouse.ul_buttons & 0xFFFF_0000) | u32::from(flags);
        }
        if !block_all && karma_dx12::spooner_cam_closed_capture_active() {
            const RI_MOUSE_WHEEL: u32 = 0x0400;
            let orig_flags = (pkt.mouse.ul_buttons & 0xFFFF) as u16;
            let mut flags = orig_flags;
            for &(down_f, up_f, bit) in &RI_MOUSE_BTN_PAIRS[..2] {
                if (orig_flags & down_f) != 0 {
                    RAWINPUT_SWALLOWED_MOUSE_BTNS.fetch_or(bit, Ordering::Relaxed);
                    flags &= !down_f;
                }
                if (orig_flags & up_f) != 0
                    && (RAWINPUT_SWALLOWED_MOUSE_BTNS.fetch_and(!bit, Ordering::Relaxed) & bit) != 0
                {
                    flags &= !up_f;
                }
            }
            pkt.mouse.ul_buttons = (pkt.mouse.ul_buttons & 0xFFFF_0000) | u32::from(flags);
            if (pkt.mouse.ul_buttons & RI_MOUSE_WHEEL) != 0 {
                pkt.mouse.ul_buttons &= !(RI_MOUSE_WHEEL | 0xFFFF_0000);
            }
        } else if !block_all && karma_dx12::telekinesis_wheel_capture_active() {
            const RI_MOUSE_WHEEL: u32 = 0x0400;
            if (pkt.mouse.ul_buttons & RI_MOUSE_WHEEL) != 0 {
                // Keep mouse aim (`l_last_x/y`) and LMB/RMB clicks 100% live while stripping ONLY
                // vertical wheel so Telekinesis push/pull never cycles weapons in RawInput games.
                pkt.mouse.ul_buttons &= !(RI_MOUSE_WHEEL | 0xFFFF_0000);
            }
        }
    } else if hdr.dw_type == RIM_TYPEKEYBOARD && pkt_len >= std::mem::size_of::<RawInputKeyboardPacket>() {
        let pkt = unsafe { &mut *(p_data as *mut RawInputKeyboardPacket) };
        let vkey = u32::from(pkt.keyboard.vkey);
        let open_vk = karma_dx12::open_key_vk();
        let is_break = (pkt.keyboard.flags & RI_KEY_BREAK) != 0
            || matches!(pkt.keyboard.message, WM_KEYUP | WM_SYSKEYUP);
        let alt_mod = (matches!(pkt.keyboard.message, WM_SYSKEYDOWN | WM_SYSKEYUP) && vkey != 0x79)
            || is_real_alt_held();
        let suppress = if vkey == 0x73 && alt_mod {
            false
        } else if is_break {
            // Exact make/break pairing: pre-open held keys and `Alt+F4` / `Alt+<open_vk>` ALWAYS
            // deliver `RI_KEY_BREAK` cleanly, while plain open-key break is suppressed!
            take_vk_bit(&RAWINPUT_SWALLOWED_VKS, vkey) || (!alt_mod && open_vk != 0 && vkey == open_vk)
        } else {
            let block = !(alt_mod && open_vk != 0 && vkey == open_vk && !karma_dx12::is_open())
                && (karma_dx12::blocks_game_vk(vkey)
                    || (vkey == 0xFF && karma_dx12::blocks_game_char()));
            if block {
                mark_vk_bit(&RAWINPUT_SWALLOWED_VKS, vkey);
            }
            block
        };
        if suppress {
            pkt.keyboard.make_code = 0;
            pkt.keyboard.flags = 0;
            pkt.keyboard.reserved = 0;
            pkt.keyboard.vkey = 0;
            pkt.keyboard.message = 0;
            pkt.keyboard.extra_information = 0;
        }
    } else if hdr.dw_type == RIM_TYPEHID && karma_dx12::config::controller_support_enabled() {
        let kind = classify_raw_hid_device(hdr.h_device);
        if kind != SonyHidKind::None {
            let hid_hdr = unsafe { &*(p_data as *const RawHidHeader) };
            let stride = hid_hdr.dw_size_hid as usize;
            let count = (hid_hdr.dw_count as usize).min(8);
            let data_off = std::mem::size_of::<RawHidHeader>();
            let total_bytes = stride.saturating_mul(count);
            if (10..=(SONY_HID_LAZY_MAX_READ_REQ as usize)).contains(&stride)
                && count > 0
                && total_bytes > 0
                && data_off.saturating_add(total_bytes) <= pkt_len
            {
                let base_ptr = unsafe { (p_data as *mut u8).add(data_off) };
                if proxy_vm_range_valid(base_ptr as usize, total_bytes, true) {
                    for i in 0..count {
                        let rep = unsafe {
                            std::slice::from_raw_parts_mut(base_ptr.add(i * stride), stride)
                        };
                        filter_sony_hid_report_in_place(kind, rep);
                    }
                }
            }
        }
    }
}

unsafe extern "system" fn hook_get_raw_input_data(
    h_raw_input: *mut c_void,
    ui_command: u32,
    p_data: *mut c_void,
    pcb_size: *mut u32,
    cb_size_header: u32,
) -> u32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return u32::MAX;
    };
    ensure_early_ctrl_hooks_installed_outside_dllmain();
    let orig_ptr = ORIG_GET_RAW_INPUT_DATA.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return u32::MAX;
    }
    let orig: GetRawInputDataFn = unsafe { std::mem::transmute(orig_ptr) };
    let res = unsafe { orig(h_raw_input, ui_command, p_data, pcb_size, cb_size_header) };
    // Never alter size-query calls (`p_data == NULL`), errors (`u32::MAX`), or non-RID_INPUT reads.
    if !is_valid_user_ptr(p_data as usize)
        || res == 0
        || res == u32::MAX
        || ui_command != RID_INPUT
        || cb_size_header as usize != std::mem::size_of::<RawInputHeader>()
        || !karma_dx12::enabled()
        || !proxy_vm_range_valid(p_data as usize, (res as usize).min(65536), true)
    {
        return res;
    }
    unsafe { filter_raw_input_packet(p_data, res as usize) };
    res
}

/// Filters batched `RAWINPUT` packets returned by `user32!GetRawInputBuffer` (used by SDL3's
/// Windows raw-input backend!) using Win64 8-byte `NEXTRAWINPUTBLOCK` alignment.
unsafe extern "system" fn hook_get_raw_input_buffer(
    p_data: *mut c_void,
    pcb_size: *mut u32,
    cb_size_header: u32,
) -> u32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return u32::MAX;
    };
    ensure_early_ctrl_hooks_installed_outside_dllmain();
    let orig_ptr = ORIG_GET_RAW_INPUT_BUFFER.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return u32::MAX;
    }
    let cap_bytes = proxy_safe_read::<u32>(pcb_size as usize).map_or(0, |v| v as usize);
    let orig: GetRawInputBufferFn = unsafe { std::mem::transmute(orig_ptr) };
    let count = unsafe { orig(p_data, pcb_size, cb_size_header) };
    if !is_valid_user_ptr(p_data as usize)
        || count == 0
        || count == u32::MAX
        || cb_size_header as usize != std::mem::size_of::<RawInputHeader>()
        || cap_bytes < std::mem::size_of::<RawInputHeader>()
        || !karma_dx12::enabled()
    {
        return count;
    }
    let safe_cap = cap_bytes.min(65536);
    if !proxy_vm_range_valid(p_data as usize, safe_cap, true) {
        return count;
    }
    let base = p_data as *mut u8;
    let base_addr = base as usize;
    let mut off = 0usize;
    let max_pkts = (count as usize).min(128);
    for _ in 0..max_pkts {
        if off.saturating_add(std::mem::size_of::<RawInputHeader>()) > safe_cap {
            break;
        }
        let pkt_ptr = unsafe { base.add(off) };
        let pkt_sz = unsafe { (*(pkt_ptr as *const RawInputHeader)).dw_size as usize };
        if pkt_sz < std::mem::size_of::<RawInputHeader>() || off.saturating_add(pkt_sz) > safe_cap {
            break;
        }
        unsafe { filter_raw_input_packet(pkt_ptr.cast(), pkt_sz) };
        let next_addr = base_addr
            .saturating_add(off)
            .saturating_add(pkt_sz)
            .saturating_add(7)
            & !7usize;
        let next_off = next_addr.saturating_sub(base_addr);
        if next_off <= off {
            break;
        }
        off = next_off;
    }
    count
}

/// Per-slot disconnected XInput cooldown (`1.0 s -> 2.0 s`, `#60`) preventing empty slots on
/// third-party wireless XInput/HID drivers from stalling the host main thread at 60-120 Hz.
static HOST_XINPUT_DISCONN_UNTIL_MS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static HOST_XINPUT_DISCONN_MISSES: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

#[inline]
const fn host_xinput_disconn_backoff_ms(misses: u32) -> u64 {
    if misses <= 1 { 1000 } else { 2000 }
}

#[cfg(test)]
fn reset_host_xinput_backoff() {
    for i in 0..4 {
        HOST_XINPUT_DISCONN_UNTIL_MS[i].store(0, Ordering::Release);
        HOST_XINPUT_DISCONN_MISSES[i].store(0, Ordering::Relaxed);
    }
}

#[inline]
unsafe fn xinput_get_state_filtered(
    orig_slot: &AtomicUsize,
    dw_user_index: u32,
    p_state: *mut XInputState,
) -> u32 {
    const ERROR_DEVICE_NOT_CONNECTED: u32 = 1167;
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return ERROR_DEVICE_NOT_CONNECTED;
    };
    let orig_ptr = orig_slot.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return ERROR_DEVICE_NOT_CONNECTED;
    }
    let slot_idx = if dw_user_index < 4 && is_valid_user_ptr(p_state as usize) {
        Some(dw_user_index as usize)
    } else {
        None
    };
    let mut now_ms = 0u64;
    if let Some(slot) = slot_idx {
        let until = HOST_XINPUT_DISCONN_UNTIL_MS[slot].load(Ordering::Acquire);
        if until != 0 {
            now_ms = proxy_monotonic_ms();
            if now_ms < until {
                return ERROR_DEVICE_NOT_CONNECTED;
            }
        }
    }
    let orig: XInputGetStateFn = unsafe { std::mem::transmute(orig_ptr) };
    let res = unsafe { orig(dw_user_index, p_state) };
    if let Some(slot) = slot_idx {
        if res == ERROR_DEVICE_NOT_CONNECTED {
            let t = if now_ms != 0 {
                now_ms
            } else {
                proxy_monotonic_ms()
            };
            let misses = HOST_XINPUT_DISCONN_MISSES[slot]
                .fetch_add(1, Ordering::Relaxed)
                .saturating_add(1)
                .min(8);
            HOST_XINPUT_DISCONN_UNTIL_MS[slot].store(
                t.saturating_add(host_xinput_disconn_backoff_ms(misses)),
                Ordering::Release,
            );
            return res;
        } else if res == 0 {
            if HOST_XINPUT_DISCONN_UNTIL_MS[slot].load(Ordering::Relaxed) != 0 {
                HOST_XINPUT_DISCONN_UNTIL_MS[slot].store(0, Ordering::Release);
            }
            if HOST_XINPUT_DISCONN_MISSES[slot].load(Ordering::Relaxed) != 0 {
                HOST_XINPUT_DISCONN_MISSES[slot].store(0, Ordering::Relaxed);
            }
        }
    }
    if res == 0
        && is_valid_user_ptr(p_state as usize)
        && karma_dx12::enabled()
        && karma_dx12::config::controller_support_enabled()
        && proxy_vm_range_valid(p_state as usize, std::mem::size_of::<XInputState>(), true)
    {
        note_proxy_controller_detected(PROXY_CTRL_XINPUT_HOST);
        let gp = unsafe { &mut (*p_state).gamepad };
        if dw_user_index < 4 {
            karma_dx12::note_host_xinput_gamepad_slot(
                dw_user_index,
                gp.w_buttons,
                gp.b_left_trigger,
                gp.b_right_trigger,
                gp.s_thumb_lx,
                gp.s_thumb_ly,
            );
        }
        let suppress_mask =
            karma_dx12::xinput_suppressed_buttons_mask_for(dw_user_index, gp.w_buttons);
        if karma_dx12::blocks_game_controller_analog() {
            gp.w_buttons = 0;
            gp.b_left_trigger = 0;
            gp.b_right_trigger = 0;
            gp.s_thumb_lx = 0;
            gp.s_thumb_ly = 0;
            gp.s_thumb_rx = 0;
            gp.s_thumb_ry = 0;
        } else if suppress_mask != 0 {
            gp.w_buttons &= !suppress_mask;
        } else {
            let chord_suppress =
                karma_dx12::xinput_toggle_chord_suppress_mask_for(dw_user_index, gp.w_buttons);
            if chord_suppress != 0 {
                // Suppress the configured toggle trigger button on the exact ordered chord frame before the 125 Hz poller wakes.
                gp.w_buttons &= !chord_suppress;
            }
        }
        if should_suppress_lb_for_game() {
            // GH #77: mask ONLY `LB` (`0x0100`) from the host game while closed (after
            // `note_host_xinput_gamepad_slot` already fed unmasked `LB` to KARMA!).
            gp.w_buttons &= !XINPUT_GAMEPAD_LEFT_SHOULDER;
        }
    }
    res
}

unsafe extern "system" fn hook_xinput_get_state_1_4(
    dw_user_index: u32,
    p_state: *mut XInputState,
) -> u32 {
    unsafe { xinput_get_state_filtered(&ORIG_XINPUT_1_4, dw_user_index, p_state) }
}

unsafe extern "system" fn hook_xinput_get_state_ex_1_4(
    dw_user_index: u32,
    p_state: *mut XInputState,
) -> u32 {
    unsafe { xinput_get_state_filtered(&ORIG_XINPUT_1_4_EX, dw_user_index, p_state) }
}

unsafe extern "system" fn hook_xinput_get_state_9_1_0(
    dw_user_index: u32,
    p_state: *mut XInputState,
) -> u32 {
    unsafe { xinput_get_state_filtered(&ORIG_XINPUT_9_1_0, dw_user_index, p_state) }
}

unsafe extern "system" fn hook_xinput_get_state_1_3(
    dw_user_index: u32,
    p_state: *mut XInputState,
) -> u32 {
    unsafe { xinput_get_state_filtered(&ORIG_XINPUT_1_3, dw_user_index, p_state) }
}

unsafe extern "system" fn hook_xinput_get_state_ex_1_3(
    dw_user_index: u32,
    p_state: *mut XInputState,
) -> u32 {
    unsafe { xinput_get_state_filtered(&ORIG_XINPUT_1_3_EX, dw_user_index, p_state) }
}

unsafe extern "system" fn hook_xinput_get_state_dyn_0(
    dw_user_index: u32,
    p_state: *mut XInputState,
) -> u32 {
    unsafe { xinput_get_state_filtered(&ORIG_XINPUT_DYN_0, dw_user_index, p_state) }
}

unsafe extern "system" fn hook_xinput_get_state_dyn_1(
    dw_user_index: u32,
    p_state: *mut XInputState,
) -> u32 {
    unsafe { xinput_get_state_filtered(&ORIG_XINPUT_DYN_1, dw_user_index, p_state) }
}

/// Masks ONLY the HID D-Pad Hat Switch (`UsagePage 0x01 / Usage 0x39`) to the exact out-of-range
/// neutral value (`8` for `0..=7` hats, `0` for `1..=8` standard BT/8BitDo/generic HID hats)
/// while KARMA is open or toggling, preserving sticks & triggers when passthrough is ON!
unsafe extern "system" fn hook_hidp_get_usage_value(
    report_type: u32,
    usage_page: u16,
    link_collection: u16,
    usage: u16,
    usage_value: *mut u32,
    preparsed_data: *mut c_void,
    report: *mut u8,
    report_length: u32,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return -1;
    };
    let orig_ptr = ORIG_HIDP_GET_USAGE_VALUE.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return -1;
    }
    let orig: HidPGetUsageValueFn = unsafe { std::mem::transmute(orig_ptr) };
    let status = unsafe {
        orig(
            report_type,
            usage_page,
            link_collection,
            usage,
            usage_value,
            preparsed_data,
            report,
            report_length,
        )
    };
    if status == HIDP_STATUS_SUCCESS
        && report_type == HIDP_INPUT_REPORT
        && usage_page == HID_USAGE_PAGE_GENERIC_DESKTOP
        && is_valid_user_ptr(usage_value as usize)
        && karma_dx12::enabled()
        && karma_dx12::config::controller_support_enabled()
        && proxy_vm_range_valid(usage_value as usize, std::mem::size_of::<u32>(), true)
    {
        if usage == HID_USAGE_GENERIC_HATSWITCH && karma_dx12::blocks_game_dpad() {
            let neutral = resolve_hidp_hat_neutral(preparsed_data);
            unsafe {
                *usage_value = neutral;
            }
        } else if karma_dx12::blocks_game_controller_analog() {
            match usage {
                0x30 | 0x31 | 0x32 | 0x35 => unsafe {
                    *usage_value = if *usage_value > 0xFF { 0x8000 } else { 0x80 };
                },
                0x33 | 0x34 => unsafe {
                    *usage_value = 0;
                },
                _ => {}
            }
        }
    }
    status
}

/// Filters native HID button & System D-Pad arrays:
/// - `UsagePage 0x01` (Generic Desktop): strips System D-Pad usages (`0x90..=0x93`) whenever
///   `blocks_game_dpad()` is true so non-hat HID gamepads never leak D-Pad Up to the phone!
/// - `UsagePage 0x09` (Buttons): zeroes the entire button list during modal capture or Block ALL,
///   and strips PlayStation Cross (`2`) & Circle (`3`) when passthrough is active.
unsafe extern "system" fn hook_hidp_get_usages(
    report_type: u32,
    usage_page: u16,
    link_collection: u16,
    usage_list: *mut u16,
    usage_length: *mut u32,
    preparsed_data: *mut c_void,
    report: *mut u8,
    report_length: u32,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return -1;
    };
    let orig_ptr = ORIG_HIDP_GET_USAGES.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return -1;
    }
    let orig: HidPGetUsagesFn = unsafe { std::mem::transmute(orig_ptr) };
    let status = unsafe {
        orig(
            report_type,
            usage_page,
            link_collection,
            usage_list,
            usage_length,
            preparsed_data,
            report,
            report_length,
        )
    };
    if status == HIDP_STATUS_SUCCESS
        && report_type == HIDP_INPUT_REPORT
        && is_valid_user_ptr(usage_length as usize)
        && karma_dx12::enabled()
        && karma_dx12::config::controller_support_enabled()
        && proxy_vm_range_valid(usage_length as usize, std::mem::size_of::<u32>(), true)
    {
        if usage_page == HID_USAGE_PAGE_GENERIC_DESKTOP
            && karma_dx12::blocks_game_dpad()
            && is_valid_user_ptr(usage_list as usize)
        {
            let count = (unsafe { *usage_length as usize }).min(256);
            if count > 0
                && proxy_vm_range_valid(
                    usage_list as usize,
                    count * std::mem::size_of::<u16>(),
                    true,
                )
            {
                let mut write = 0usize;
                for read in 0..count {
                    let u = unsafe { *usage_list.add(read) };
                    if !matches!(
                        u,
                        HID_USAGE_GENERIC_SYS_DPAD_UP
                            | HID_USAGE_GENERIC_SYS_DPAD_DOWN
                            | HID_USAGE_GENERIC_SYS_DPAD_RIGHT
                            | HID_USAGE_GENERIC_SYS_DPAD_LEFT
                    ) {
                        if write != read {
                            unsafe {
                                *usage_list.add(write) = u;
                            }
                        }
                        write += 1;
                    }
                }
                unsafe {
                    *usage_length = write as u32;
                }
            }
        } else if usage_page == HID_USAGE_PAGE_BUTTON {
            if karma_dx12::blocks_game_pad_capture() || karma_dx12::blocks_game_controller_analog()
            {
                unsafe {
                    *usage_length = 0;
                }
            } else if karma_dx12::is_open()
                && karma_dx12::menu::BRIDGE.pad_kind.load(Ordering::Relaxed)
                    == karma_dx12::PAD_KIND_PLAYSTATION
                && is_valid_user_ptr(usage_list as usize)
            {
                let count = (unsafe { *usage_length as usize }).min(256);
                if count > 0
                    && proxy_vm_range_valid(
                        usage_list as usize,
                        count * std::mem::size_of::<u16>(),
                        true,
                    )
                {
                    let mut write = 0usize;
                    for read in 0..count {
                        let u = unsafe { *usage_list.add(read) };
                        if !matches!(u, 2 | 3) {
                            if write != read {
                                unsafe {
                                    *usage_list.add(write) = u;
                                }
                            }
                            write += 1;
                        }
                    }
                    unsafe {
                        *usage_length = write as u32;
                    }
                }
            } else if should_suppress_lb_for_game()
                && karma_dx12::menu::BRIDGE.pad_kind.load(Ordering::Relaxed)
                    == karma_dx12::PAD_KIND_PLAYSTATION
                && is_valid_user_ptr(usage_list as usize)
            {
                let count = (unsafe { *usage_length as usize }).min(256);
                if count > 0
                    && proxy_vm_range_valid(
                        usage_list as usize,
                        count * std::mem::size_of::<u16>(),
                        true,
                    )
                {
                    let mut write = 0usize;
                    for read in 0..count {
                        let u = unsafe { *usage_list.add(read) };
                        if u != HID_USAGE_PLAYSTATION_L1 {
                            if write != read {
                                unsafe {
                                    *usage_list.add(write) = u;
                                }
                            }
                            write += 1;
                        }
                    }
                    unsafe {
                        *usage_length = write as u32;
                    }
                }
            }
        }
    }
    status
}

// ---------------------------------------------------------------------------
// Direct Win32 HID (`HidD_GetAttributes` + `CreateFileW`/`ReadFile`/`OVERLAPPED`)
// Intercepts hosts that read DualSense / DualShock 4 directly via Win32 HID I/O,
// bypassing RawInput, XInput, WinMM, and SDL entirely.
// ---------------------------------------------------------------------------

const ERROR_IO_INCOMPLETE: u32 = 996;
const ERROR_IO_PENDING: u32 = 997;
const WIN32_WAIT_TIMEOUT: u32 = 258;
const WIN32_WAIT_IO_COMPLETION: u32 = 192;

unsafe extern "system" fn hook_hidd_get_attributes(
    hid_device_object: *mut c_void,
    attributes: *mut HidDAttributes,
) -> u8 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let orig_ptr = ORIG_HIDD_GET_ATTRIBUTES.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: HidDGetAttributesFn = unsafe { std::mem::transmute(orig_ptr) };
    let ok = unsafe { orig(hid_device_object, attributes) };
    if ok != 0
        && !hid_device_object.is_null()
        && is_valid_user_ptr(attributes as usize)
    {
        let _err_guard = LastErrorGuard::save();
        if proxy_vm_range_valid(attributes as usize, std::mem::size_of::<HidDAttributes>(), false) {
            let attrs = unsafe { &*attributes };
            if (attrs.size as usize) >= std::mem::size_of::<HidDAttributes>() {
                let kind =
                    classify_sony_vid_pid(u32::from(attrs.vendor_id), u32::from(attrs.product_id));
                if kind != SonyHidKind::None {
                    register_sony_hid_handle(hid_device_object as usize, kind);
                }
            }
        }
    }
    ok
}

unsafe extern "system" fn hook_hidd_get_input_report(
    hid_device_object: *mut c_void,
    report_buffer: *mut c_void,
    report_buffer_length: u32,
) -> u8 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let orig_ptr = ORIG_HIDD_GET_INPUT_REPORT.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: HidDGetInputReportFn = unsafe { std::mem::transmute(orig_ptr) };
    let ok = unsafe { orig(hid_device_object, report_buffer, report_buffer_length) };
    if ok != 0
        && !hid_device_object.is_null()
        && is_valid_user_ptr(report_buffer as usize)
        && (10..=(SONY_HID_MAX_REPORT_BYTES as u32)).contains(&report_buffer_length)
        && karma_dx12::enabled()
        && karma_dx12::config::controller_support_enabled()
    {
        let _err_guard = LastErrorGuard::save();
        let mut kind = lookup_sony_hid_handle(hid_device_object as usize);
        if kind == SonyHidKind::None {
            // `HidD_GetInputReport` just succeeded on `hid_device_object`, proving it is a HID handle!
            kind = lazy_discover_sony_hid_handle_ex(hid_device_object, true);
        }
        if kind != SonyHidKind::None {
            unsafe {
                process_sony_direct_hid_report(kind, report_buffer, report_buffer_length as usize);
            }
        }
    }
    ok
}

unsafe extern "system" fn hook_create_file_a(
    lp_file_name: *const u8,
    dw_desired_access: u32,
    dw_share_mode: u32,
    lp_security_attributes: *const c_void,
    dw_creation_disposition: u32,
    dw_flags_and_attributes: u32,
    h_template_file: *mut c_void,
) -> *mut c_void {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return (-1isize) as *mut c_void;
    };
    let orig_ptr = ORIG_CREATE_FILE_A.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return (-1isize) as *mut c_void;
    }
    let orig: CreateFileAFn = unsafe { std::mem::transmute(orig_ptr) };
    let h = unsafe {
        orig(
            lp_file_name,
            dw_desired_access,
            dw_share_mode,
            lp_security_attributes,
            dw_creation_disposition,
            dw_flags_and_attributes,
            h_template_file,
        )
    };
    let hv = h as usize;
    if hv != 0 && hv != usize::MAX {
        // Preserve Win32 `GetLastError()` (e.g. `ERROR_ALREADY_EXISTS = 183` on `OPEN_ALWAYS`).
        let _err_guard = LastErrorGuard::save();
        invalidate_non_hid_handle_cache(hv);
        let kind = unsafe { classify_sony_hid_path_a(lp_file_name) };
        if kind != SonyHidKind::None {
            register_sony_hid_handle(hv, kind);
        } else if SONY_HID_HANDLE_COUNT.load(Ordering::Relaxed) != 0
            && (SONY_HID_HANDLE_BLOOM.load(Ordering::Relaxed) & sony_hid_handle_bloom_bit(hv)) != 0
        {
            unregister_sony_hid_handle(hv);
        }
    }
    h
}

unsafe extern "system" fn hook_create_file_w(
    lp_file_name: *const u16,
    dw_desired_access: u32,
    dw_share_mode: u32,
    lp_security_attributes: *const c_void,
    dw_creation_disposition: u32,
    dw_flags_and_attributes: u32,
    h_template_file: *mut c_void,
) -> *mut c_void {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return (-1isize) as *mut c_void;
    };
    let orig_ptr = ORIG_CREATE_FILE_W.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return (-1isize) as *mut c_void;
    }
    let orig: CreateFileWFn = unsafe { std::mem::transmute(orig_ptr) };
    let h = unsafe {
        orig(
            lp_file_name,
            dw_desired_access,
            dw_share_mode,
            lp_security_attributes,
            dw_creation_disposition,
            dw_flags_and_attributes,
            h_template_file,
        )
    };
    let hv = h as usize;
    if hv != 0 && hv != usize::MAX {
        // Preserve Win32 `GetLastError()` (e.g. `ERROR_ALREADY_EXISTS = 183` on `OPEN_ALWAYS`).
        let _err_guard = LastErrorGuard::save();
        invalidate_non_hid_handle_cache(hv);
        let kind = unsafe { classify_sony_hid_path_w(lp_file_name) };
        if kind != SonyHidKind::None {
            register_sony_hid_handle(hv, kind);
        } else if SONY_HID_HANDLE_COUNT.load(Ordering::Relaxed) != 0
            && (SONY_HID_HANDLE_BLOOM.load(Ordering::Relaxed) & sony_hid_handle_bloom_bit(hv)) != 0
        {
            // Guard against OS handle-number reuse if a tracked HID handle was closed outside our IAT.
            unregister_sony_hid_handle(hv);
        }
    }
    h
}

unsafe extern "system" fn hook_close_handle(h_object: *mut c_void) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let hv = h_object as usize;
    if hv != 0 && hv != usize::MAX {
        invalidate_non_hid_handle_cache(hv);
        // Always purge any pending OVERLAPPED HID records bound to `hv` (either as `h_file` —
        // even if evicted from `SONY_HID_HANDLES` — OR as `OVERLAPPED.hEvent`!), preventing stale
        // freed-buffer writes (`0xC0000374` `STATUS_HEAP_CORRUPTION`)!
        if PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Relaxed) != 0 {
            purge_pending_hid_for_handle_or_event(hv);
        }
        if SONY_HID_HANDLE_COUNT.load(Ordering::Relaxed) != 0
            && (SONY_HID_HANDLE_BLOOM.load(Ordering::Relaxed) & sony_hid_handle_bloom_bit(hv)) != 0
        {
            unregister_sony_hid_handle(hv);
        }
    }
    let orig_ptr = ORIG_CLOSE_HANDLE.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: CloseHandleFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(h_object) }
}

unsafe extern "system" fn hook_read_file(
    h_file: *mut c_void,
    lp_buffer: *mut c_void,
    n_number_of_bytes_to_read: u32,
    lp_number_of_bytes_read: *mut u32,
    lp_overlapped: *mut WinOverlapped,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let orig_ptr = ORIG_READ_FILE.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: ReadFileFn = unsafe { std::mem::transmute(orig_ptr) };
    // Unconditionally purge any prior stashed record for `lp_overlapped` BEFORE issuing the new
    // read so an abandoned or reused `OVERLAPPED` struct can NEVER retain a stale freed `buf`!
    let ov_addr = lp_overlapped as usize;
    if is_valid_user_ptr(ov_addr) && PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Relaxed) != 0 {
        purge_pending_hid_for_overlapped(ov_addr);
    }
    // `< 1 ns` fast-path for all normal disk/pipe I/O when no Sony HID handles match.
    let hv = h_file as usize;
    let mut kind = if SONY_HID_HANDLE_COUNT.load(Ordering::Relaxed) == 0 {
        SonyHidKind::None
    } else {
        lookup_sony_hid_handle(hv)
    };
    let ok = unsafe {
        orig(
            h_file,
            lp_buffer,
            n_number_of_bytes_to_read,
            lp_number_of_bytes_read,
            lp_overlapped,
        )
    };
    if !is_valid_user_ptr(lp_buffer as usize) {
        return ok;
    }
    if ok != 0 {
        let _err_guard = LastErrorGuard::save();
        // When `FILE_FLAG_OVERLAPPED` completes synchronously, Windows may leave
        // `*lp_number_of_bytes_read == 0` while populating `lp_overlapped->InternalHigh`.
        let mut raw_len =
            proxy_safe_read::<u32>(lp_number_of_bytes_read as usize).map_or(0, |v| v as usize);
        if raw_len == 0 && is_valid_user_ptr(ov_addr) {
            raw_len = proxy_safe_read::<WinOverlapped>(ov_addr).map_or(0, |ov| ov.internal_high);
        }
        let len = raw_len.min(n_number_of_bytes_to_read as usize);
        // Lazy already-opened Sony HID discovery is STRICTLY limited to synchronous (`lp_overlapped
        // == NULL`) reads! NEVER invoke synchronous `HidD_GetAttributes` (`DeviceIoControl(..., NULL)`)
        // on a `FILE_FLAG_OVERLAPPED` handle — Windows forbids sync IOCTLs without OVERLAPPED on
        // overlapped handles (stack/event corruption!).
        if kind == SonyHidKind::None
            && lp_overlapped.is_null()
            && n_number_of_bytes_to_read <= SONY_HID_LAZY_MAX_READ_REQ
            && (10..=SONY_HID_MAX_REPORT_BYTES).contains(&len)
            && karma_dx12::enabled()
            && karma_dx12::config::controller_support_enabled()
            && !is_cached_non_hid_handle(hv)
            && proxy_vm_range_valid(lp_buffer as usize, 1, false)
            && matches!(unsafe { *(lp_buffer as *const u8) }, 0x01 | 0x11 | 0x31)
        {
            kind = lazy_discover_sony_hid_handle(h_file);
        }
        if kind == SonyHidKind::None {
            return ok;
        }
        unsafe {
            process_sony_direct_hid_report(kind, lp_buffer, len);
        }
    } else if is_valid_user_ptr(ov_addr) && kind != SonyHidKind::None {
        // Only stash verified Sony HID handles (`CreateFile*` / `HidD_GetAttributes`) on
        // `ERROR_IO_PENDING` — NEVER probe unknown overlapped handles with sync `HidD_GetAttributes`
        // while an async `ReadFile` IRP is actively in flight!
        let err = unsafe { GetLastError() };
        if err == ERROR_IO_PENDING {
            let h_event =
                proxy_safe_read::<WinOverlapped>(ov_addr).map_or(0, |ov| ov.h_event as usize);
            stash_pending_hid_overlapped_ex(
                ov_addr,
                hv,
                lp_buffer as usize,
                n_number_of_bytes_to_read as usize,
                kind,
                h_event,
                proxy_monotonic_ms(),
            );
        }
        unsafe {
            SetLastError(err);
        }
    }
    ok
}

#[inline]
unsafe fn finish_overlapped_hid_result(
    h_file: *mut c_void,
    lp_overlapped: *mut WinOverlapped,
    lp_bytes_transferred: *mut u32,
    ok: i32,
) {
    let ov_addr = lp_overlapped as usize;
    if !is_valid_user_ptr(ov_addr) {
        return;
    }
    if ok != 0 {
        let _err_guard = LastErrorGuard::save();
        if let Some((buf, cap, kind, stashed_event, stashed_ms)) =
            take_pending_hid_overlapped(ov_addr, h_file as usize)
        {
            // Guard against LFH heap UAF (`0xC0000374`): verify `h_file` is still registered,
            // `OVERLAPPED.hEvent` still matches the stashed event handle, age <= 5 s, `len <= 547 B`,
            // and `[buf, buf + len)` is committed & writable before touching a single byte!
            if lookup_sony_hid_handle(h_file as usize) == kind
                && let Some(cur_ov) = proxy_safe_read::<WinOverlapped>(ov_addr)
                && is_pending_hid_overlapped_fresh(
                    stashed_event,
                    cur_ov.h_event as usize,
                    stashed_ms,
                    proxy_monotonic_ms(),
                )
            {
                let mut raw_len = proxy_safe_read::<u32>(lp_bytes_transferred as usize)
                    .map_or(0, |v| v as usize);
                if raw_len == 0 {
                    raw_len = cur_ov.internal_high;
                }
                let len = raw_len.min(cap);
                if (10..=SONY_HID_MAX_REPORT_BYTES).contains(&len) {
                    unsafe {
                        process_sony_direct_hid_report(kind, buf as *mut c_void, len);
                    }
                }
            }
        }
    } else {
        let err = unsafe { GetLastError() };
        if !matches!(
            err,
            ERROR_IO_INCOMPLETE | WIN32_WAIT_TIMEOUT | WIN32_WAIT_IO_COMPLETION
        ) {
            let _ = take_pending_hid_overlapped(ov_addr, h_file as usize);
        }
        unsafe {
            SetLastError(err);
        }
    }
}

unsafe extern "system" fn hook_get_overlapped_result(
    h_file: *mut c_void,
    lp_overlapped: *mut WinOverlapped,
    lp_number_of_bytes_transferred: *mut u32,
    b_wait: i32,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let orig_ptr = ORIG_GET_OVERLAPPED_RESULT.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: GetOverlappedResultFn = unsafe { std::mem::transmute(orig_ptr) };
    if PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Relaxed) == 0 {
        return unsafe { orig(h_file, lp_overlapped, lp_number_of_bytes_transferred, b_wait) };
    }
    let ok = unsafe { orig(h_file, lp_overlapped, lp_number_of_bytes_transferred, b_wait) };
    unsafe {
        finish_overlapped_hid_result(h_file, lp_overlapped, lp_number_of_bytes_transferred, ok);
    }
    ok
}

unsafe extern "system" fn hook_get_overlapped_result_ex(
    h_file: *mut c_void,
    lp_overlapped: *mut WinOverlapped,
    lp_number_of_bytes_transferred: *mut u32,
    dw_milliseconds: u32,
    b_alertable: i32,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let orig_ptr = ORIG_GET_OVERLAPPED_RESULT_EX.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: GetOverlappedResultExFn = unsafe { std::mem::transmute(orig_ptr) };
    if PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Relaxed) == 0 {
        return unsafe {
            orig(
                h_file,
                lp_overlapped,
                lp_number_of_bytes_transferred,
                dw_milliseconds,
                b_alertable,
            )
        };
    }
    let ok = unsafe {
        orig(
            h_file,
            lp_overlapped,
            lp_number_of_bytes_transferred,
            dw_milliseconds,
            b_alertable,
        )
    };
    unsafe {
        finish_overlapped_hid_result(h_file, lp_overlapped, lp_number_of_bytes_transferred, ok);
    }
    ok
}

/// Purges any stashed async `OVERLAPPED` HID buffers for `h_file` on `CancelIo` (`< 1 ns` bypass
/// when no Sony HID async reads are pending) so a cancelled caller freeing its read buffer can
/// NEVER suffer a stale write (`0xC0000374` `STATUS_HEAP_CORRUPTION`).
unsafe extern "system" fn hook_cancel_io(h_file: *mut c_void) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    if PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Relaxed) != 0 && !h_file.is_null() {
        purge_pending_hid_for_handle(h_file as usize);
    }
    let orig_ptr = ORIG_CANCEL_IO.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: CancelIoFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(h_file) }
}

/// Purges cancelled async `OVERLAPPED` HID buffer record(s) on `CancelIoEx` (`lp_overlapped == NULL`
/// cancels all pending I/O on `h_file`).
unsafe extern "system" fn hook_cancel_io_ex(
    h_file: *mut c_void,
    lp_overlapped: *mut WinOverlapped,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    if PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Relaxed) != 0 && !h_file.is_null() {
        if lp_overlapped.is_null() {
            purge_pending_hid_for_handle(h_file as usize);
        } else {
            let _ = take_pending_hid_overlapped(lp_overlapped as usize, h_file as usize);
        }
    }
    let orig_ptr = ORIG_CANCEL_IO_EX.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: CancelIoExFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(h_file, lp_overlapped) }
}

// ---------------------------------------------------------------------------
// SDL3 / SDL2 Universal Input Suppression & Lock-Free Gamepad Snooping
// ---------------------------------------------------------------------------

/// Merges button state across up to 4 concurrently polled SDL gamepad handles so polling an
/// idle secondary controller never flip-flops an active controller's button bits at 60 Hz!
#[inline]
fn update_sdl_pad_handle_button_at(
    gamepad: *mut c_void,
    button: i32,
    pressed: bool,
    now_ms: u64,
) -> bool {
    if !(0..=14).contains(&button) || gamepad.is_null() {
        return pressed;
    }
    let h = gamepad as usize;
    let bit = 1u32 << (button as u32);

    // Reclaim any disconnected / BT-sleeping handle slot not polled for > 1 s so hot-plug
    // cycles with fresh `SDL_Gamepad*` pointers can never exhaust the 4-slot table!
    for i in 0..4 {
        let cur = SDL_PAD_HANDLES[i].load(Ordering::Acquire);
        if cur != 0 && cur != h {
            let last = SDL_PAD_LAST_SEEN_MS[i].load(Ordering::Relaxed);
            if last != 0 && now_ms.saturating_sub(last) > SDL_PAD_HANDLE_STALE_MS {
                SDL_PAD_MASKS[i].store(0, Ordering::Relaxed);
                SDL_PAD_LAST_SEEN_MS[i].store(0, Ordering::Relaxed);
                let _ = SDL_PAD_HANDLES[i].compare_exchange(cur, 0, Ordering::AcqRel, Ordering::Acquire);
            }
        }
    }

    let mut slot_idx = None;
    for (i, slot) in SDL_PAD_HANDLES.iter().enumerate() {
        let cur = slot.load(Ordering::Acquire);
        if cur == h {
            slot_idx = Some(i);
            break;
        }
        if cur == 0 {
            match slot.compare_exchange(0, h, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => {
                    SDL_PAD_MASKS[i].store(0, Ordering::Relaxed);
                    slot_idx = Some(i);
                    break;
                }
                Err(existing) if existing == h => {
                    slot_idx = Some(i);
                    break;
                }
                Err(_) => continue,
            }
        }
    }
    if let Some(i) = slot_idx {
        SDL_PAD_LAST_SEEN_MS[i].store(now_ms, Ordering::Relaxed);
        if pressed {
            SDL_PAD_MASKS[i].fetch_or(bit, Ordering::Relaxed);
        } else {
            SDL_PAD_MASKS[i].fetch_and(!bit, Ordering::Relaxed);
        }
        let mut merged = 0u32;
        for m in &SDL_PAD_MASKS {
            merged |= m.load(Ordering::Relaxed);
        }
        (merged & bit) != 0
    } else {
        pressed
    }
}

#[inline]
fn update_sdl_pad_handle_button(gamepad: *mut c_void, button: i32, pressed: bool) -> bool {
    update_sdl_pad_handle_button_at(gamepad, button, pressed, proxy_monotonic_ms())
}

#[inline]
unsafe fn sdl_get_gamepad_button_impl(
    orig_slot: &AtomicUsize,
    gamepad: *mut c_void,
    button: i32,
) -> u8 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let orig_ptr = orig_slot.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: SdlGetGamepadButtonFn = unsafe { std::mem::transmute(orig_ptr) };
    let raw = unsafe { orig(gamepad, button) };
    if karma_dx12::enabled() && karma_dx12::config::controller_support_enabled() {
        note_proxy_controller_detected(PROXY_CTRL_SDL_HOST);
        let pressed = raw != 0;
        let merged_pressed = update_sdl_pad_handle_button(gamepad, button, pressed);
        karma_dx12::note_host_sdl_gamepad_button(button, merged_pressed);
        if pressed
            && (karma_dx12::blocks_game_sdl_gamepad_button(button)
                || (button == SDL_GAMEPAD_BUTTON_LEFT_SHOULDER && should_suppress_lb_for_game()))
        {
            return 0;
        }
    }
    raw
}

unsafe extern "C" fn hook_sdl3_get_gamepad_button(gamepad: *mut c_void, button: i32) -> u8 {
    unsafe { sdl_get_gamepad_button_impl(&ORIG_SDL3_GET_GAMEPAD_BUTTON, gamepad, button) }
}

unsafe extern "C" fn hook_sdl2_get_gamepad_button(gamepad: *mut c_void, button: i32) -> u8 {
    unsafe { sdl_get_gamepad_button_impl(&ORIG_SDL2_GET_GAMEPAD_BUTTON, gamepad, button) }
}

#[inline]
unsafe fn sdl_get_gamepad_axis_impl(
    orig_slot: &AtomicUsize,
    gamepad: *mut c_void,
    axis: i32,
) -> i16 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    if karma_dx12::blocks_game_controller_analog() {
        return 0;
    }
    let orig_ptr = orig_slot.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: SdlGetGamepadAxisFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(gamepad, axis) }
}

unsafe extern "C" fn hook_sdl3_get_gamepad_axis(gamepad: *mut c_void, axis: i32) -> i16 {
    unsafe { sdl_get_gamepad_axis_impl(&ORIG_SDL3_GET_GAMEPAD_AXIS, gamepad, axis) }
}

unsafe extern "C" fn hook_sdl2_get_gamepad_axis(gamepad: *mut c_void, axis: i32) -> i16 {
    unsafe { sdl_get_gamepad_axis_impl(&ORIG_SDL2_GET_GAMEPAD_AXIS, gamepad, axis) }
}

/// Masks `SDL_GetJoystickHat` (SDL3) / `SDL_JoystickGetHat` (SDL2) to `0` (`SDL_HAT_CENTERED`)
/// whenever KARMA is suppressing D-Pad navigation so D-Pad Up never opens the in-game phone!
#[inline]
unsafe fn sdl_get_joystick_hat_impl(
    orig_slot: &AtomicUsize,
    joystick: *mut c_void,
    hat: i32,
) -> u8 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    if karma_dx12::blocks_game_dpad() {
        return 0; // SDL_HAT_CENTERED
    }
    let orig_ptr = orig_slot.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: SdlGetJoystickHatFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(joystick, hat) }
}

unsafe extern "C" fn hook_sdl3_get_joystick_hat(joystick: *mut c_void, hat: i32) -> u8 {
    unsafe { sdl_get_joystick_hat_impl(&ORIG_SDL3_GET_JOYSTICK_HAT, joystick, hat) }
}

unsafe extern "C" fn hook_sdl2_get_joystick_hat(joystick: *mut c_void, hat: i32) -> u8 {
    unsafe { sdl_get_joystick_hat_impl(&ORIG_SDL2_GET_JOYSTICK_HAT, joystick, hat) }
}

#[inline]
unsafe fn sdl_get_joystick_button_impl(
    orig_slot: &AtomicUsize,
    joystick: *mut c_void,
    button: i32,
) -> u8 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    if karma_dx12::blocks_game_controller_analog() || karma_dx12::blocks_game_pad_capture() {
        return 0;
    }
    let orig_ptr = orig_slot.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: SdlGetGamepadButtonFn = unsafe { std::mem::transmute(orig_ptr) };
    unsafe { orig(joystick, button) }
}

unsafe extern "C" fn hook_sdl3_get_joystick_button(joystick: *mut c_void, button: i32) -> u8 {
    unsafe { sdl_get_joystick_button_impl(&ORIG_SDL3_GET_JOYSTICK_BUTTON, joystick, button) }
}

unsafe extern "C" fn hook_sdl2_get_joystick_button(joystick: *mut c_void, button: i32) -> u8 {
    unsafe { sdl_get_joystick_button_impl(&ORIG_SDL2_GET_JOYSTICK_BUTTON, joystick, button) }
}

unsafe extern "C" fn hook_sdl3_get_joystick_axis(joystick: *mut c_void, axis: i32) -> i16 {
    unsafe { sdl_get_gamepad_axis_impl(&ORIG_SDL3_GET_JOYSTICK_AXIS, joystick, axis) }
}

unsafe extern "C" fn hook_sdl2_get_joystick_axis(joystick: *mut c_void, axis: i32) -> i16 {
    unsafe { sdl_get_gamepad_axis_impl(&ORIG_SDL2_GET_JOYSTICK_AXIS, joystick, axis) }
}

unsafe extern "C" fn hook_sdl_get_mouse_state(x: *mut u32, y: *mut u32) -> u32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let orig_ptr = ORIG_SDL_GET_MOUSE_STATE.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: SdlGetMouseStateFn = unsafe { std::mem::transmute(orig_ptr) };
    let mask = unsafe { orig(x, y) };
    if karma_dx12::blocks_game_all_analog_and_mouse()
        || karma_dx12::is_spooner_or_detached_cam_active()
    {
        0
    } else {
        mask
    }
}

unsafe extern "C" fn hook_sdl_get_rel_mouse_state(x: *mut u32, y: *mut u32) -> u32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let orig_ptr = ORIG_SDL_GET_REL_MOUSE_STATE.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: SdlGetMouseStateFn = unsafe { std::mem::transmute(orig_ptr) };
    let mask = unsafe { orig(x, y) };
    if karma_dx12::blocks_game_all_analog_and_mouse()
        || karma_dx12::is_spooner_or_detached_cam_active()
    {
        // Bit pattern `0u32` equals both `0i32` (SDL2) and `0.0f32` (SDL3)!
        if is_valid_user_ptr(x as usize) && proxy_vm_range_valid(x as usize, 4, true) {
            unsafe { *x = 0 };
        }
        if is_valid_user_ptr(y as usize) && proxy_vm_range_valid(y as usize, 4, true) {
            unsafe { *y = 0 };
        }
        return 0;
    }
    mask
}

/// Evaluates whether a single `SDL_Event` should be swallowed from the host game, with exact
/// `DOWN`/`UP` pairing so keys/buttons held BEFORE opening KARMA never get stuck!
///
/// Verified Win64 struct offsets:
/// - SDL3: `SDL_KeyboardEvent.scancode` @ `+24` (`u32`), `SDL_GamepadButtonEvent.button` @ `+20` (`u8`).
/// - SDL2: `SDL_KeyboardEvent.keysym.scancode` @ `+16` (`u32`), `SDL_ControllerButtonEvent.button` @ `+12` (`u8`).
unsafe fn should_swallow_sdl_event(ev_ptr: *const c_void, is_v2: bool, consume: bool) -> bool {
    if !is_valid_user_ptr(ev_ptr as usize) {
        return false;
    }
    let base = ev_ptr as *const u8;
    let ev_type = unsafe { *(base as *const u32) };
    match ev_type {
        SDL_EVENT_KEY_DOWN => {
            let sc_off = if is_v2 { 16usize } else { 24usize };
            let sc = unsafe { *(base.add(sc_off) as *const u32) };
            // Both SDL2 (`keysym.mod` @ +24) and SDL3 (`mod` @ +32) store `SDL_Keymod` (`u16`) at `sc_off + 8`.
            let sdl_mod = unsafe { *(base.add(sc_off + 8) as *const u16) };
            let sdl_alt = (sdl_mod & 0x0300) != 0 || is_real_alt_held();
            let open_sc = karma_dx12::open_key_sdl_scancode();
            if (sc == 61 && sdl_alt)
                || (sdl_alt && open_sc != 0 && sc == open_sc && !karma_dx12::is_open())
            {
                return false;
            }
            if karma_dx12::blocks_game_sdl_scancode(sc) {
                if consume && (sc as usize) < 512 {
                    SDL_SWALLOWED_SCANCODES[(sc >> 6) as usize]
                        .fetch_or(1u64 << (sc & 63), Ordering::Relaxed);
                }
                return true;
            }
            false
        }
        SDL_EVENT_KEY_UP => {
            let sc_off = if is_v2 { 16usize } else { 24usize };
            let sc = unsafe { *(base.add(sc_off) as *const u32) };
            let sdl_mod = unsafe { *(base.add(sc_off + 8) as *const u16) };
            let sdl_alt = (sdl_mod & 0x0300) != 0 || is_real_alt_held();
            if sc == 61 && sdl_alt {
                return false;
            }
            let open_sc = karma_dx12::open_key_sdl_scancode();
            if (sc as usize) < 512 {
                let word = &SDL_SWALLOWED_SCANCODES[(sc >> 6) as usize];
                let bit = 1u64 << (sc & 63);
                let prev = if consume {
                    word.fetch_and(!bit, Ordering::Relaxed)
                } else {
                    word.load(Ordering::Relaxed)
                };
                if (prev & bit) != 0 {
                    return true;
                }
            }
            !sdl_alt && open_sc != 0 && sc == open_sc
        }
        SDL_EVENT_TEXT_INPUT => karma_dx12::blocks_game_char(),
        SDL_EVENT_MOUSE_BUTTON_DOWN => {
            let btn_off = if is_v2 { 16usize } else { 24usize };
            let btn = unsafe { *base.add(btn_off) };
            let spooner_btn = karma_dx12::spooner_cam_closed_capture_active()
                && (btn == 1 || btn == 3);
            if karma_dx12::blocks_game_all_analog_and_mouse()
                || karma_dx12::is_spooner_or_detached_cam_active()
                || spooner_btn
            {
                if consume && btn < 32 {
                    SDL_SWALLOWED_MOUSE_BTNS.fetch_or(1u32 << btn, Ordering::Relaxed);
                }
                return true;
            }
            false
        }
        SDL_EVENT_MOUSE_BUTTON_UP => {
            let btn_off = if is_v2 { 16usize } else { 24usize };
            let btn = unsafe { *base.add(btn_off) };
            if btn < 32 {
                let bit = 1u32 << btn;
                let prev = if consume {
                    SDL_SWALLOWED_MOUSE_BTNS.fetch_and(!bit, Ordering::Relaxed)
                } else {
                    SDL_SWALLOWED_MOUSE_BTNS.load(Ordering::Relaxed)
                };
                if (prev & bit) != 0 {
                    return true;
                }
            }
            false
        }
        SDL_EVENT_JOYSTICK_BUTTON_DOWN => {
            if !karma_dx12::config::controller_support_enabled() {
                return false;
            }
            let btn_off = if is_v2 { 12usize } else { 20usize };
            let btn = unsafe { *base.add(btn_off) };
            if karma_dx12::blocks_game_controller_analog() {
                if consume && btn < 64 {
                    SDL_SWALLOWED_JOY_BTNS.fetch_or(1u64 << btn, Ordering::Relaxed);
                }
                return true;
            }
            false
        }
        SDL_EVENT_JOYSTICK_BUTTON_UP => {
            if !karma_dx12::config::controller_support_enabled() {
                return false;
            }
            let btn_off = if is_v2 { 12usize } else { 20usize };
            let btn = unsafe { *base.add(btn_off) };
            if btn < 64 {
                let bit = 1u64 << btn;
                let prev = if consume {
                    SDL_SWALLOWED_JOY_BTNS.fetch_and(!bit, Ordering::Relaxed)
                } else {
                    SDL_SWALLOWED_JOY_BTNS.load(Ordering::Relaxed)
                };
                if (prev & bit) != 0 {
                    return true;
                }
            }
            false
        }
        SDL_EVENT_JOYSTICK_HAT_MOTION => {
            if !karma_dx12::config::controller_support_enabled() {
                return false;
            }
            // `SDL_JoyHatEvent.value` (`Uint8`): +21 in SDL3, +13 in SDL2 (`0 = SDL_HAT_CENTERED`).
            // Always suppress directional hat presses while KARMA is open/toggling (`blocks_game_dpad()`),
            // even when `Block ALL Game Input` is OFF, while letting pre-open centered (`0`) releases pass!
            let val_off = if is_v2 { 13usize } else { 21usize };
            let hat_val = unsafe { *base.add(val_off) };
            if hat_val == 0 {
                if consume {
                    SDL_SWALLOWED_JOY_HAT.swap(false, Ordering::Relaxed)
                } else {
                    SDL_SWALLOWED_JOY_HAT.load(Ordering::Relaxed)
                }
            } else if karma_dx12::blocks_game_dpad() {
                if consume {
                    SDL_SWALLOWED_JOY_HAT.store(true, Ordering::Relaxed);
                }
                true
            } else {
                false
            }
        }
        SDL_EVENT_JOYSTICK_REMOVED => {
            if consume {
                SDL_SWALLOWED_JOY_BTNS.store(0, Ordering::Relaxed);
                SDL_SWALLOWED_JOY_HAT.store(false, Ordering::Relaxed);
            }
            false
        }
        SDL_EVENT_MOUSE_WHEEL => {
            karma_dx12::blocks_game_all_analog_and_mouse()
                || karma_dx12::is_spooner_or_detached_cam_active()
                || karma_dx12::spooner_cam_closed_capture_active()
                || karma_dx12::telekinesis_wheel_capture_active()
        }
        SDL_EVENT_MOUSE_MOTION => {
            karma_dx12::blocks_game_all_analog_and_mouse()
                || karma_dx12::is_spooner_or_detached_cam_active()
        }
        SDL_EVENT_JOYSTICK_AXIS_MOTION => karma_dx12::blocks_game_controller_analog(),
        t if (!is_v2 && t == SDL3_EVENT_GAMEPAD_REMOVED)
            || (is_v2 && t == SDL2_EVENT_CONTROLLER_REMOVED) =>
        {
            if consume {
                for m in &SDL_PAD_MASKS {
                    m.store(0, Ordering::Relaxed);
                }
                for h in &SDL_PAD_HANDLES {
                    h.store(0, Ordering::Relaxed);
                }
                for ts in &SDL_PAD_LAST_SEEN_MS {
                    ts.store(0, Ordering::Relaxed);
                }
                SDL_SWALLOWED_PAD_BTNS.store(0, Ordering::Relaxed);
                SDL_SWALLOWED_JOY_BTNS.store(0, Ordering::Relaxed);
                SDL_SWALLOWED_JOY_HAT.store(false, Ordering::Relaxed);
                karma_dx12::clear_host_sdl_gamepad();
            }
            false
        }
        t if (!is_v2 && t == SDL3_EVENT_GAMEPAD_AXIS_MOTION)
            || (is_v2 && t == SDL2_EVENT_CONTROLLER_AXIS_MOTION) =>
        {
            karma_dx12::blocks_game_controller_analog()
        }
        t if (!is_v2 && t == SDL3_EVENT_GAMEPAD_BUTTON_DOWN)
            || (is_v2 && t == SDL2_EVENT_CONTROLLER_BUTTON_DOWN) =>
        {
            if !karma_dx12::config::controller_support_enabled() {
                return false;
            }
            let btn_off = if is_v2 { 12usize } else { 20usize };
            let btn = unsafe { i32::from(*base.add(btn_off)) };
            if consume {
                note_proxy_controller_detected(PROXY_CTRL_SDL_HOST);
                karma_dx12::note_host_sdl_gamepad_button(btn, true);
            }
            if karma_dx12::blocks_game_sdl_gamepad_button(btn)
                || (btn == SDL_GAMEPAD_BUTTON_LEFT_SHOULDER && should_suppress_lb_for_game())
            {
                if consume && (0..32).contains(&btn) {
                    SDL_SWALLOWED_PAD_BTNS.fetch_or(1u32 << (btn as u32), Ordering::Relaxed);
                }
                return true;
            }
            false
        }
        t if (!is_v2 && t == SDL3_EVENT_GAMEPAD_BUTTON_UP)
            || (is_v2 && t == SDL2_EVENT_CONTROLLER_BUTTON_UP) =>
        {
            if !karma_dx12::config::controller_support_enabled() {
                return false;
            }
            let btn_off = if is_v2 { 12usize } else { 20usize };
            let btn = unsafe { i32::from(*base.add(btn_off)) };
            if consume {
                karma_dx12::note_host_sdl_gamepad_button(btn, false);
            }
            if (0..32).contains(&btn) {
                let bit = 1u32 << (btn as u32);
                let prev = if consume {
                    SDL_SWALLOWED_PAD_BTNS.fetch_and(!bit, Ordering::Relaxed)
                } else {
                    SDL_SWALLOWED_PAD_BTNS.load(Ordering::Relaxed)
                };
                if (prev & bit) != 0 {
                    return true;
                }
            }
            false
        }
        _ => false,
    }
}

#[inline]
unsafe fn sdl_poll_event_impl(
    orig_slot: &AtomicUsize,
    event: *mut c_void,
    is_v2: bool,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return 0;
    };
    let orig_ptr = orig_slot.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return 0;
    }
    let orig: SdlPollEventFn = unsafe { std::mem::transmute(orig_ptr) };
    // Keep held SDL gamepad buttons (e.g. holding `R1` > 500 ms before tapping `D-Pad Down`)
    // alive while an event-driven SDL host actively pumps `SDL_PollEvent`.
    karma_dx12::note_host_sdl_poll_alive();
    // `SDL_PollEvent(NULL)` only peeks queue non-emptiness; pass through verbatim (and never
    // dereference non-canonical/low pointers).
    if !is_valid_user_ptr(event as usize) {
        return unsafe { orig(event) };
    }
    for _ in 0..64 {
        let ret = unsafe { orig(event) };
        let has_ev = if is_v2 { ret != 0 } else { (ret & 0xFF) != 0 };
        if !has_ev {
            return 0;
        }
        if !karma_dx12::enabled() || !unsafe { should_swallow_sdl_event(event, is_v2, true) } {
            return 1;
        }
    }
    0
}

unsafe extern "C" fn hook_sdl3_poll_event(event: *mut c_void) -> i32 {
    unsafe { sdl_poll_event_impl(&ORIG_SDL3_POLL_EVENT, event, false) }
}

unsafe extern "C" fn hook_sdl2_poll_event(event: *mut c_void) -> i32 {
    unsafe { sdl_poll_event_impl(&ORIG_SDL2_POLL_EVENT, event, true) }
}

#[inline]
unsafe fn sdl_peep_events_impl(
    orig_slot: &AtomicUsize,
    events: *mut c_void,
    numevents: i32,
    action: i32,
    min_type: u32,
    max_type: u32,
    is_v2: bool,
) -> i32 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return -1;
    };
    let orig_ptr = orig_slot.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return -1;
    }
    let orig: SdlPeepEventsFn = unsafe { std::mem::transmute(orig_ptr) };
    karma_dx12::note_host_sdl_poll_alive();
    let count = unsafe { orig(events, numevents, action, min_type, max_type) };
    if count <= 0
        || numevents <= 0
        || !is_valid_user_ptr(events as usize)
        || !matches!(action, SDL_PEEKEVENT | SDL_GETEVENT)
        || !karma_dx12::enabled()
    {
        return count;
    }
    let stride = if is_v2 {
        SDL2_EVENT_STRIDE
    } else {
        SDL3_EVENT_STRIDE
    };
    let safe_count = (count as usize).min(numevents as usize).min(256);
    if safe_count == 0 || !proxy_vm_range_valid(events as usize, safe_count * stride, true) {
        return count;
    }
    let consume = action == SDL_GETEVENT;
    let base = events as *mut u8;
    let mut write_idx = 0usize;
    for read_idx in 0..safe_count {
        let src = unsafe { base.add(read_idx * stride) };
        if !unsafe { should_swallow_sdl_event(src.cast(), is_v2, consume) } {
            if write_idx != read_idx {
                unsafe {
                    std::ptr::copy_nonoverlapping(src, base.add(write_idx * stride), stride);
                }
            }
            write_idx += 1;
        }
    }
    write_idx as i32
}

unsafe extern "C" fn hook_sdl3_peep_events(
    events: *mut c_void,
    numevents: i32,
    action: i32,
    min_type: u32,
    max_type: u32,
) -> i32 {
    unsafe {
        sdl_peep_events_impl(
            &ORIG_SDL3_PEEP_EVENTS,
            events,
            numevents,
            action,
            min_type,
            max_type,
            false,
        )
    }
}

unsafe extern "C" fn hook_sdl2_peep_events(
    events: *mut c_void,
    numevents: i32,
    action: i32,
    min_type: u32,
    max_type: u32,
) -> i32 {
    unsafe {
        sdl_peep_events_impl(
            &ORIG_SDL2_PEEP_EVENTS,
            events,
            numevents,
            action,
            min_type,
            max_type,
            true,
        )
    }
}

/// Zero-copy closed fast-path `SDL_GetKeyboardState` wrapper:
/// returns SDL's original pointer verbatim when KARMA is closed and `open_vk` is idle;
/// otherwise populates a thread-local 512-byte shadow copy with suppressed nav scancodes zeroed
/// (never mutates SDL's internal keyboard buffer!).
static SDL_KBD_VERIFIED_PTR: AtomicUsize = AtomicUsize::new(0);
static SDL_KBD_VERIFIED_LEN: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn hook_sdl_get_keyboard_state(numkeys: *mut i32) -> *const u8 {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return std::ptr::null();
    };
    let orig_ptr = ORIG_SDL_GET_KEYBOARD_STATE.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return std::ptr::null();
    }
    let orig: SdlGetKeyboardStateFn = unsafe { std::mem::transmute(orig_ptr) };
    let mut local_n = 0i32;
    let ptr = unsafe { orig(&mut local_n) };
    if is_valid_user_ptr(numkeys as usize) && proxy_vm_range_valid(numkeys as usize, 4, true) {
        unsafe {
            *numkeys = local_n;
        }
    }
    let ptr_addr = ptr as usize;
    if !is_valid_user_ptr(ptr_addr) || local_n <= 0 || !karma_dx12::enabled() {
        return ptr;
    }
    let n = (local_n as usize).min(512);
    // Validate SDL's static keyboard array once per `(ptr, n)` so a buggy wrapper returning an
    // unmapped/undersized pointer can never fault while steady-state calls pay 0 syscalls!
    if SDL_KBD_VERIFIED_PTR.load(Ordering::Acquire) != ptr_addr
        || SDL_KBD_VERIFIED_LEN.load(Ordering::Relaxed) < n
    {
        if !proxy_vm_range_valid(ptr_addr, n, false) {
            return ptr;
        }
        SDL_KBD_VERIFIED_LEN.store(n, Ordering::Relaxed);
        SDL_KBD_VERIFIED_PTR.store(ptr_addr, Ordering::Release);
    }
    if !karma_dx12::is_open()
        && !karma_dx12::blocks_game_char()
        && !karma_dx12::is_spooner_or_detached_cam_active()
    {
        let open_sc = karma_dx12::open_key_sdl_scancode() as usize;
        if open_sc == 0 || open_sc >= n || unsafe { *ptr.add(open_sc) } == 0 {
            return ptr;
        }
    }
    SDL_KBD_SHADOW.with(|cell| {
        let dst = unsafe { &mut *cell.get() };
        unsafe {
            std::ptr::copy_nonoverlapping(ptr, dst.as_mut_ptr(), n);
        }
        if n < 512 {
            dst[n..].fill(0);
        }
        let sdl_ctrl = (224 < n && dst[224] != 0) || (228 < n && dst[228] != 0);
        let sdl_alt = !sdl_ctrl
            && ((226 < n && dst[226] != 0) || (230 < n && dst[230] != 0) || is_real_alt_held());
        let open_sc = karma_dx12::open_key_sdl_scancode() as usize;
        let is_open = karma_dx12::is_open();
        for (sc, slot) in dst[..n].iter_mut().enumerate() {
            if (sc == 61 && sdl_alt) || (sdl_alt && !is_open && open_sc != 0 && sc == open_sc) {
                continue;
            }
            if *slot != 0 && karma_dx12::blocks_game_sdl_scancode(sc as u32) {
                *slot = 0;
            }
        }
        dst.as_ptr()
    })
}

// ---------------------------------------------------------------------------
// Dynamic `kernel32!GetProcAddress` Interceptor (Catches LoadLibrary + SDL3/XInput)
// ---------------------------------------------------------------------------

#[inline]
fn bind_dynamic_hook(target: IatHookTarget, real: usize) -> *mut c_void {
    let (slot, hook_fn, _label) = target.spec();
    if real == 0 || real == hook_fn {
        return real as *mut c_void;
    }
    match slot.compare_exchange(0, real, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => {
            DYNAMIC_HOOK_BITS.fetch_or(target.bit(), Ordering::Relaxed);
            hook_fn as *mut c_void
        }
        Err(existing) if existing == real => {
            DYNAMIC_HOOK_BITS.fetch_or(target.bit(), Ordering::Relaxed);
            hook_fn as *mut c_void
        }
        Err(_) => real as *mut c_void,
    }
}

#[inline]
fn module_equals_cstr(h_module: *mut c_void, dll_cstr: &[u8]) -> bool {
    if h_module.is_null() {
        return false;
    }
    let loaded = unsafe { GetModuleHandleA(dll_cstr.as_ptr()) };
    !loaded.is_null() && loaded == h_module
}

/// Pure XInput ordinal classifier preventing ABI type confusion (`v4.1.0`):
/// - `xinput1_4.dll` & `xinput1_3.dll`: `#2 = XInputGetState`, `#100 = XInputGetStateEx`
///   (`#4` is 3-arg `XInputGetCapabilities` — MUST return `None`!).
/// - `xinput9_1_0.dll`: `#4 = XInputGetState` (`#2` is 3-arg `XInputGetCapabilities` — MUST return `None`!).
/// - Other side-by-side `xinput*.dll`: ONLY `#2 | #100` (`Some(None)` -> `XInputDyn*`), NEVER `#4`!
#[inline]
fn classify_xinput_ordinal_for_basename(
    basename_lower: &str,
    ord: u16,
) -> Option<Option<IatHookTarget>> {
    if !basename_lower.starts_with("xinput") || !basename_lower.ends_with(".dll") {
        return None;
    }
    match (basename_lower, ord) {
        ("xinput1_4.dll", 2) => Some(Some(IatHookTarget::XInput14)),
        ("xinput1_4.dll", 100) => Some(Some(IatHookTarget::XInput14Ex)),
        ("xinput1_3.dll", 2) => Some(Some(IatHookTarget::XInput13)),
        ("xinput1_3.dll", 100) => Some(Some(IatHookTarget::XInput13Ex)),
        ("xinput9_1_0.dll", 4) => Some(Some(IatHookTarget::XInput910)),
        ("xinput1_4.dll" | "xinput1_3.dll" | "xinput9_1_0.dll", _) => None,
        (_, 2 | 100) => Some(None),
        _ => None,
    }
}

/// Zero-heap lowercase basename check for side-by-side / bundled `xinput*.dll` modules (e.g.
/// `\x64\XInput1_3.dll`, `xinputuap.dll`, `xinput1_2.dll`) that `GetModuleHandleA` misses when
/// loaded from a custom folder alongside System32 `xinput1_4.dll`.
fn module_xinput_basename<'a>(h_module: *mut c_void, out: &'a mut [u8; 32]) -> Option<&'a str> {
    if !is_valid_user_ptr(h_module as usize) {
        return None;
    }
    let self_hmod = DLL_HMODULE.load(Ordering::Relaxed);
    if self_hmod != 0 && (h_module as usize) == self_hmod {
        return None;
    }
    let mut wpath = [0u16; 260];
    let n = unsafe { GetModuleFileNameW(h_module, wpath.as_mut_ptr(), wpath.len() as u32) as usize };
    if n == 0 || n >= wpath.len() {
        return None;
    }
    let slice = &wpath[..n];
    let start = slice
        .iter()
        .rposition(|&c| c == b'\\' as u16 || c == b'/' as u16)
        .map_or(0, |i| i + 1);
    let base = &slice[start..];
    // Minimum `"xinput.dll"` is 10 chars; compare ASCII lowercase prefix `"xinput"` and suffix `".dll"`.
    if base.len() < 10 || base.len() > out.len() {
        return None;
    }
    for (dst, &cu) in out.iter_mut().zip(base.iter()) {
        if cu > 0x7F {
            return None;
        }
        *dst = (cu as u8).to_ascii_lowercase();
    }
    let name = std::str::from_utf8(&out[..base.len()]).ok()?;
    (name.starts_with("xinput") && name.ends_with(".dll")).then_some(name)
}

#[inline]
fn module_basename_is_xinput(h_module: *mut c_void) -> bool {
    let mut buf = [0u8; 32];
    module_xinput_basename(h_module, &mut buf).is_some()
}

/// Pure lock-free check used inside `hook_get_proc_address` (ZERO file I/O, ZERO heap allocation,
/// ZERO `VirtualProtect` / Phase-2 IAT scanning inside `GetProcAddress`, which can execute while a
/// third-party mod loader or another DLL's `DllMain` holds the OS loader lock!):
/// honors `EARLY_CTRL_SUPPORT` once `karmaConfig.ini` has been parsed outside `DllMain`, and
/// otherwise reads the lock-free `controller_support_enabled()` atomic directly.
#[inline]
fn is_ctrl_hook_allowed_in_gpa() -> bool {
    if EARLY_CTRL_CFG_READY.load(Ordering::Acquire) {
        EARLY_CTRL_SUPPORT.load(Ordering::Acquire)
            && karma_dx12::config::controller_support_enabled()
    } else {
        karma_dx12::config::controller_support_enabled()
    }
}

/// Binds a dynamically resolved `XInputGetState` / `XInputGetStateEx` export to its preferred slot,
/// falling back cleanly to `XInputDyn0` / `XInputDyn1` when a runner loads a side-by-side copy or
/// custom `xinput*.dll` variant!
fn bind_xinput_dynamic_hook(preferred: Option<IatHookTarget>, real: usize) -> *mut c_void {
    if let Some(t) = preferred {
        let p = bind_dynamic_hook(t, real);
        if p as usize != real {
            return p;
        }
    }
    for fallback in [IatHookTarget::XInputDyn0, IatHookTarget::XInputDyn1] {
        let p = bind_dynamic_hook(fallback, real);
        if p as usize != real {
            return p;
        }
    }
    real as *mut c_void
}

/// Intercepts dynamic `GetProcAddress` calls from the host executable (and `SDL3.dll`/`SDL2.dll`)
/// so runtime-loaded `SDL_*`, `XInputGetState`, `user32`, and `hid` input entry points are
/// transparently routed through KARMA's input isolation hooks!
///
/// Fast-path first-byte filter (`'S' | 'X' | 'G' | 'H'` or ordinal `2 | 4 | 100`) ensures ~3 ns
/// overhead on unrelated dynamic lookups; `dxgi.dll` itself never calls through this hook.
unsafe extern "system" fn hook_get_proc_address(
    h_module: *mut c_void,
    lp_proc_name: *const u8,
) -> *mut c_void {
    let Some(_depth) = HookDepthGuard::try_enter() else {
        return std::ptr::null_mut();
    };
    let orig_ptr = ORIG_GET_PROC_ADDRESS.load(Ordering::Acquire);
    if orig_ptr == 0 {
        return std::ptr::null_mut();
    }
    let orig: GetProcAddressFn = unsafe { std::mem::transmute(orig_ptr) };
    // If re-entered on the same thread (e.g. via a third-party detour inside `orig`),
    // return the raw OS export directly without wrapping or running early module scans!
    let Some(_gpa_guard) = GetProcAddrHookGuard::try_enter() else {
        return unsafe {
            GetProcAddress(h_module, lp_proc_name)
                .map_or(std::ptr::null_mut(), |f| f as *mut c_void)
        };
    };
    let real = unsafe { orig(h_module, lp_proc_name) };
    if real.is_null() || h_module.is_null() || lp_proc_name.is_null() {
        return real;
    }
    let real_addr = real as usize;
    let raw_name = lp_proc_name as usize;
    // Ordinal lookup (`HIWORD(lpProcName) == 0`): only XInput ordinals #2, #4, #100 matter!
    if raw_name <= 0xFFFF {
        let ord = raw_name as u16;
        if !matches!(ord, 2 | 4 | 100) {
            return real;
        }
        let _err_guard = LastErrorGuard::save();
        let mut xname_buf = [0u8; 32];
        let matched_slot = match ord {
            2 if module_equals_cstr(h_module, b"xinput1_4.dll\0") => Some(Some(IatHookTarget::XInput14)),
            2 if module_equals_cstr(h_module, b"xinput1_3.dll\0") => Some(Some(IatHookTarget::XInput13)),
            4 if module_equals_cstr(h_module, b"xinput9_1_0.dll\0") => Some(Some(IatHookTarget::XInput910)),
            100 if module_equals_cstr(h_module, b"xinput1_4.dll\0") => Some(Some(IatHookTarget::XInput14Ex)),
            100 if module_equals_cstr(h_module, b"xinput1_3.dll\0") => Some(Some(IatHookTarget::XInput13Ex)),
            _ => module_xinput_basename(h_module, &mut xname_buf)
                .and_then(|bn| classify_xinput_ordinal_for_basename(bn, ord)),
        };
        if let Some(preferred) = matched_slot {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            // Defense-in-depth ABI guard: NEVER wrap 3-arg `XInputGetCapabilities` or
            // `XInputSetState` with our 2-arg `XInputGetState` hook (`0xC0000374` corruption!).
            let cap_ptr = unsafe { orig(h_module, b"XInputGetCapabilities\0".as_ptr()) };
            let set_ptr = unsafe { orig(h_module, b"XInputSetState\0".as_ptr()) };
            if real == cap_ptr || real == set_ptr {
                return real;
            }
            return bind_xinput_dynamic_hook(preferred, real_addr);
        }
        return real;
    }

    if !is_valid_user_ptr(raw_name) {
        return real;
    }
    // Ultra-fast first-byte filter (~3 ns reject on >98% of calls).
    let b0 = unsafe { *lp_proc_name };
    if !matches!(b0, b'S' | b'X' | b'G' | b'H' | b'C' | b'R' | b'P' | b'j' | b'N') {
        return real;
    }
    let mut name_buf = [0u8; 40];
    let mut len = 0usize;
    while len < name_buf.len() {
        let ch = unsafe { *lp_proc_name.add(len) };
        if ch == 0 {
            break;
        }
        name_buf[len] = ch;
        len += 1;
    }
    if len == name_buf.len() {
        return real; // Longer than any tracked export name.
    }
    let name = &name_buf[..len];
    let _err_guard = LastErrorGuard::save();

    match name {
        // Pure lock-free dynamic binding ONLY inside `hook_get_proc_address`: NEVER run file I/O
        // (`early_init_controller_support_config_once`) or `VirtualProtect` Phase-2 IAT scans here
        // because `GetProcAddress` may execute under a mod loader lock or another DLL's `DllMain`!
        b"SDL_GetGamepadButton" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl3GetGamepadButton, real_addr)
        }
        b"SDL_GameControllerGetButton" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl2GetGamepadButton, real_addr)
        }
        b"SDL_GetGamepadAxis" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl3GetGamepadAxis, real_addr)
        }
        b"SDL_GameControllerGetAxis" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl2GetGamepadAxis, real_addr)
        }
        b"SDL_GetJoystickHat" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl3GetJoystickHat, real_addr)
        }
        b"SDL_JoystickGetHat" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl2GetJoystickHat, real_addr)
        }
        b"SDL_GetJoystickButton" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl3GetJoystickButton, real_addr)
        }
        b"SDL_JoystickGetButton" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl2GetJoystickButton, real_addr)
        }
        b"SDL_GetJoystickAxis" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl3GetJoystickAxis, real_addr)
        }
        b"SDL_JoystickGetAxis" => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::Sdl2GetJoystickAxis, real_addr)
        }
        b"SDL_GetMouseState" => bind_dynamic_hook(IatHookTarget::SdlGetMouseState, real_addr),
        b"SDL_GetRelativeMouseState" => {
            bind_dynamic_hook(IatHookTarget::SdlGetRelativeMouseState, real_addr)
        }
        b"SDL_PollEvent" => {
            let is_v2 = unsafe {
                orig(h_module, b"SDL_GetGamepadButton\0".as_ptr()).is_null()
                    && !orig(h_module, b"SDL_GameControllerGetButton\0".as_ptr()).is_null()
            };
            let t = if is_v2 {
                IatHookTarget::Sdl2PollEvent
            } else {
                IatHookTarget::Sdl3PollEvent
            };
            bind_dynamic_hook(t, real_addr)
        }
        b"SDL_PeepEvents" => {
            let is_v2 = unsafe {
                orig(h_module, b"SDL_GetGamepadButton\0".as_ptr()).is_null()
                    && !orig(h_module, b"SDL_GameControllerGetButton\0".as_ptr()).is_null()
            };
            let t = if is_v2 {
                IatHookTarget::Sdl2PeepEvents
            } else {
                IatHookTarget::Sdl3PeepEvents
            };
            bind_dynamic_hook(t, real_addr)
        }
        b"SDL_GetKeyboardState" => {
            bind_dynamic_hook(IatHookTarget::SdlGetKeyboardState, real_addr)
        }
        b"XInputGetState" => {
            let preferred = if module_equals_cstr(h_module, b"xinput9_1_0.dll\0") {
                Some(IatHookTarget::XInput910)
            } else if module_equals_cstr(h_module, b"xinput1_3.dll\0") {
                Some(IatHookTarget::XInput13)
            } else if module_equals_cstr(h_module, b"xinput1_4.dll\0") {
                Some(IatHookTarget::XInput14)
            } else if module_basename_is_xinput(h_module) {
                None
            } else {
                return real;
            };
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_xinput_dynamic_hook(preferred, real_addr)
        }
        b"XInputGetStateEx" => {
            let preferred = if module_equals_cstr(h_module, b"xinput1_3.dll\0") {
                Some(IatHookTarget::XInput13Ex)
            } else if module_equals_cstr(h_module, b"xinput1_4.dll\0") {
                Some(IatHookTarget::XInput14Ex)
            } else if module_basename_is_xinput(h_module) {
                None
            } else {
                return real;
            };
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_xinput_dynamic_hook(preferred, real_addr)
        }
        b"GetAsyncKeyState" if module_equals_cstr(h_module, b"user32.dll\0") => {
            bind_dynamic_hook(IatHookTarget::GetAsyncKeyState, real_addr)
        }
        b"GetKeyState" if module_equals_cstr(h_module, b"user32.dll\0") => {
            bind_dynamic_hook(IatHookTarget::GetKeyState, real_addr)
        }
        b"GetKeyboardState" if module_equals_cstr(h_module, b"user32.dll\0") => {
            bind_dynamic_hook(IatHookTarget::GetKeyboardState, real_addr)
        }
        b"GetRawInputData" if module_equals_cstr(h_module, b"user32.dll\0") => {
            bind_dynamic_hook(IatHookTarget::GetRawInputData, real_addr)
        }
        b"GetRawInputBuffer" if module_equals_cstr(h_module, b"user32.dll\0") => {
            bind_dynamic_hook(IatHookTarget::GetRawInputBuffer, real_addr)
        }
        b"PeekMessageW" if module_equals_cstr(h_module, b"user32.dll\0") => {
            bind_dynamic_hook(IatHookTarget::PeekMessageW, real_addr)
        }
        b"PeekMessageA" if module_equals_cstr(h_module, b"user32.dll\0") => {
            bind_dynamic_hook(IatHookTarget::PeekMessageA, real_addr)
        }
        b"GetMessageW" if module_equals_cstr(h_module, b"user32.dll\0") => {
            bind_dynamic_hook(IatHookTarget::GetMessageW, real_addr)
        }
        b"GetMessageA" if module_equals_cstr(h_module, b"user32.dll\0") => {
            bind_dynamic_hook(IatHookTarget::GetMessageA, real_addr)
        }
        b"joyGetPosEx"
            if module_equals_cstr(h_module, b"winmm.dll\0")
                || module_equals_cstr(h_module, b"winmmbase.dll\0") =>
        {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::WinmmJoyGetPosEx, real_addr)
        }
        b"HidP_GetUsageValue" if module_equals_cstr(h_module, b"hid.dll\0") => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::HidPGetUsageValue, real_addr)
        }
        b"HidP_GetUsages" if module_equals_cstr(h_module, b"hid.dll\0") => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::HidPGetUsages, real_addr)
        }
        b"HidD_GetAttributes" if module_equals_cstr(h_module, b"hid.dll\0") => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::HidDGetAttributes, real_addr)
        }
        b"HidD_GetInputReport" if module_equals_cstr(h_module, b"hid.dll\0") => {
            if !is_ctrl_hook_allowed_in_gpa() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::HidDGetInputReport, real_addr)
        }
        // NEVER hijack dynamic `GetProcAddress(kernel32/kernelbase, "CreateFileW"|"CreateFileA"|
        // "ReadFile"|"GetOverlappedResult"|"GetOverlappedResultEx"|"CloseHandle")`: host runtimes
        // and translation layers resolve those dynamically for guest/engine disk & streaming I/O
        // (whereas HID libraries import them statically in their own IAT!). Keep ONLY `CancelIo`
        // and `CancelIoEx` here (`< 1 ns` no-op unless an async Sony HID read is pending) so
        // `SDL3.dll`'s dynamic `CancelIoEx` lookup always purges pending HID buffers cleanly!
        b"CancelIo"
            if module_equals_cstr(h_module, b"kernel32.dll\0")
                || module_equals_cstr(h_module, b"kernelbase.dll\0") =>
        {
            if !is_early_ctrl_hooks_ready_and_enabled() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::CancelIo, real_addr)
        }
        b"CancelIoEx"
            if module_equals_cstr(h_module, b"kernel32.dll\0")
                || module_equals_cstr(h_module, b"kernelbase.dll\0") =>
        {
            if !is_early_ctrl_hooks_ready_and_enabled() {
                return real;
            }
            bind_dynamic_hook(IatHookTarget::CancelIoEx, real_addr)
        }
        b"CreateDXGIFactory" | b"CreateDXGIFactory1" | b"CreateDXGIFactory2" => {
            let non_primary = is_non_primary_dxgi_mode();
            let self_hmod = DLL_HMODULE.load(Ordering::Relaxed);
            let self_size = DLL_IMAGE_SIZE.load(Ordering::Relaxed);
            let target_is_karma = non_primary
                && (h_module as usize) != self_hmod
                && unsafe { !orig(h_module, b"KARMADX12ProxyMarker\0".as_ptr()).is_null() };
            if !should_intercept_dynamic_dxgi_proc(
                non_primary,
                h_module as usize,
                self_hmod,
                self_size,
                real_addr,
                target_is_karma,
            ) {
                return real;
            }
            let target = match name {
                b"CreateDXGIFactory" => IatHookTarget::DxgiCreateFactory,
                b"CreateDXGIFactory1" => IatHookTarget::DxgiCreateFactory1,
                _ => IatHookTarget::DxgiCreateFactory2,
            };
            bind_dynamic_hook(target, real_addr)
        }
        _ => real,
    }
}

/// Zero-allocation, zero-TLS PE C-string reader (100% loader-lock-safe for `DllMain`).
/// Validates page readability once per 4 KiB page boundary via `proxy_vm_range_valid`.
fn read_pe_cstr_buf(base: usize, rva: usize, image_size: usize, out: &mut [u8]) -> Option<usize> {
    if rva == 0 || rva >= image_size {
        return None;
    }
    let limit = out.len().min(image_size - rva);
    let mut len = 0usize;
    let mut validated_page = usize::MAX;
    while len < limit {
        let addr = base.checked_add(rva + len)?;
        let pg = addr >> 12;
        if pg != validated_page {
            if !proxy_vm_range_valid(addr, 1, false) {
                return None;
            }
            validated_page = pg;
        }
        // SAFETY: page containing `addr` was verified committed & readable above.
        let b = unsafe { *(addr as *const u8) };
        if b == 0 {
            break;
        }
        out[len] = b;
        len += 1;
    }
    (len > 0).then_some(len)
}

fn extract_dll_basename_lower<'a>(raw: &[u8], out: &'a mut [u8; 96]) -> Option<&'a str> {
    let start = raw
        .iter()
        .rposition(|&b| b == b'\\' || b == b'/')
        .map_or(0, |i| i + 1);
    let slice = &raw[start..];
    if slice.is_empty() || slice.len() > out.len() {
        return None;
    }
    for (dst, &src) in out.iter_mut().zip(slice.iter()) {
        *dst = src.to_ascii_lowercase();
    }
    std::str::from_utf8(&out[..slice.len()]).ok()
}

fn patch_iat_slot(slot_ptr: *mut usize, hook_fn: usize, orig_slot: &AtomicUsize) -> bool {
    let Some(prev) = proxy_safe_read::<usize>(slot_ptr as usize) else {
        return false;
    };
    if prev == 0 || prev == hook_fn || addr_in_self_module(prev) {
        return false;
    }
    // Publish original target BEFORE overwriting the IAT slot so concurrent host threads
    // immediately observe a valid function pointer on the very first hooked call.
    let _ = orig_slot.compare_exchange(0, prev, Ordering::AcqRel, Ordering::Acquire);

    let _guard = PatchMemGuard::lock();
    let Some(cur) = proxy_safe_read::<usize>(slot_ptr as usize) else {
        return false;
    };
    if cur == 0 || cur == hook_fn || addr_in_self_module(cur) {
        return false;
    }
    let mut old_prot = 0u32;
    let ok = unsafe {
        VirtualProtect(
            slot_ptr.cast(),
            std::mem::size_of::<usize>(),
            PAGE_READWRITE,
            &mut old_prot,
        ) != 0
    };
    if !ok {
        return false;
    }
    unsafe {
        AtomicUsize::from_ptr(slot_ptr).store(hook_fn, Ordering::Release);
        let mut tmp = 0u32;
        let _ = VirtualProtect(
            slot_ptr.cast(),
            std::mem::size_of::<usize>(),
            old_prot,
            &mut tmp,
        );
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IatHookTarget {
    GetAsyncKeyState = 0,
    GetKeyState = 1,
    GetKeyboardState = 2,
    GetRawInputData = 3,
    GetRawInputBuffer = 4,
    GetProcAddress = 5,
    XInput14 = 6,
    XInput14Ex = 7,
    XInput910 = 8,
    XInput13 = 9,
    XInput13Ex = 10,
    HidPGetUsageValue = 11,
    HidPGetUsages = 12,
    Sdl3GetGamepadButton = 13,
    Sdl3PollEvent = 14,
    Sdl3PeepEvents = 15,
    SdlGetKeyboardState = 16,
    Sdl2GetGamepadButton = 17,
    Sdl2PollEvent = 18,
    Sdl2PeepEvents = 19,
    Sdl3GetGamepadAxis = 20,
    Sdl2GetGamepadAxis = 21,
    SdlGetMouseState = 22,
    SdlGetRelativeMouseState = 23,
    Sdl3GetJoystickHat = 24,
    Sdl2GetJoystickHat = 25,
    HidDGetAttributes = 26,
    CreateFileW = 27,
    ReadFile = 28,
    GetOverlappedResult = 29,
    GetOverlappedResultEx = 30,
    CloseHandle = 31,
    PeekMessageW = 32,
    PeekMessageA = 33,
    CreateFileA = 34,
    HidDGetInputReport = 35,
    DxgiCreateFactory = 36,
    DxgiCreateFactory1 = 37,
    DxgiCreateFactory2 = 38,
    CancelIo = 39,
    CancelIoEx = 40,
    XInputDyn0 = 41,
    XInputDyn1 = 42,
    Sdl3GetJoystickButton = 43,
    Sdl2GetJoystickButton = 44,
    Sdl3GetJoystickAxis = 45,
    Sdl2GetJoystickAxis = 46,
    GetMessageW = 47,
    GetMessageA = 48,
    WinmmJoyGetPosEx = 49,
}

const ALL_IAT_TARGETS: [IatHookTarget; 50] = [
    IatHookTarget::GetAsyncKeyState,
    IatHookTarget::GetKeyState,
    IatHookTarget::GetKeyboardState,
    IatHookTarget::GetRawInputData,
    IatHookTarget::GetRawInputBuffer,
    IatHookTarget::GetProcAddress,
    IatHookTarget::XInput14,
    IatHookTarget::XInput14Ex,
    IatHookTarget::XInput910,
    IatHookTarget::XInput13,
    IatHookTarget::XInput13Ex,
    IatHookTarget::HidPGetUsageValue,
    IatHookTarget::HidPGetUsages,
    IatHookTarget::Sdl3GetGamepadButton,
    IatHookTarget::Sdl3PollEvent,
    IatHookTarget::Sdl3PeepEvents,
    IatHookTarget::SdlGetKeyboardState,
    IatHookTarget::Sdl2GetGamepadButton,
    IatHookTarget::Sdl2PollEvent,
    IatHookTarget::Sdl2PeepEvents,
    IatHookTarget::Sdl3GetGamepadAxis,
    IatHookTarget::Sdl2GetGamepadAxis,
    IatHookTarget::SdlGetMouseState,
    IatHookTarget::SdlGetRelativeMouseState,
    IatHookTarget::Sdl3GetJoystickHat,
    IatHookTarget::Sdl2GetJoystickHat,
    IatHookTarget::HidDGetAttributes,
    IatHookTarget::CreateFileW,
    IatHookTarget::ReadFile,
    IatHookTarget::GetOverlappedResult,
    IatHookTarget::GetOverlappedResultEx,
    IatHookTarget::CloseHandle,
    IatHookTarget::PeekMessageW,
    IatHookTarget::PeekMessageA,
    IatHookTarget::CreateFileA,
    IatHookTarget::HidDGetInputReport,
    IatHookTarget::DxgiCreateFactory,
    IatHookTarget::DxgiCreateFactory1,
    IatHookTarget::DxgiCreateFactory2,
    IatHookTarget::CancelIo,
    IatHookTarget::CancelIoEx,
    IatHookTarget::XInputDyn0,
    IatHookTarget::XInputDyn1,
    IatHookTarget::Sdl3GetJoystickButton,
    IatHookTarget::Sdl2GetJoystickButton,
    IatHookTarget::Sdl3GetJoystickAxis,
    IatHookTarget::Sdl2GetJoystickAxis,
    IatHookTarget::GetMessageW,
    IatHookTarget::GetMessageA,
    IatHookTarget::WinmmJoyGetPosEx,
];

impl IatHookTarget {
    #[inline]
    const fn bit(self) -> u64 {
        1u64 << (self as u32)
    }

    /// Classifies whether an IAT hook target belongs exclusively to controller/HID interception
    /// (`MODULE_PHASE_CTRL`) — deferred until outside `DllMain` and skipped completely when
    /// Keyboard-Only Mode (`controller_support = false`, `#60`) is active!
    #[inline]
    const fn is_controller_or_hid(self) -> bool {
        match self {
            Self::GetAsyncKeyState
            | Self::GetKeyState
            | Self::GetKeyboardState
            | Self::GetRawInputData
            | Self::GetRawInputBuffer
            | Self::PeekMessageW
            | Self::PeekMessageA
            | Self::GetMessageW
            | Self::GetMessageA
            | Self::GetProcAddress
            | Self::Sdl3PollEvent
            | Self::Sdl3PeepEvents
            | Self::Sdl2PollEvent
            | Self::Sdl2PeepEvents
            | Self::SdlGetKeyboardState
            | Self::SdlGetMouseState
            | Self::SdlGetRelativeMouseState
            | Self::DxgiCreateFactory
            | Self::DxgiCreateFactory1
            | Self::DxgiCreateFactory2 => false,
            Self::XInput14
            | Self::XInput14Ex
            | Self::XInput910
            | Self::XInput13
            | Self::XInput13Ex
            | Self::XInputDyn0
            | Self::XInputDyn1
            | Self::HidPGetUsageValue
            | Self::HidPGetUsages
            | Self::HidDGetAttributes
            | Self::HidDGetInputReport
            | Self::CreateFileW
            | Self::CreateFileA
            | Self::ReadFile
            | Self::GetOverlappedResult
            | Self::GetOverlappedResultEx
            | Self::CancelIo
            | Self::CancelIoEx
            | Self::CloseHandle
            | Self::Sdl3GetGamepadButton
            | Self::Sdl2GetGamepadButton
            | Self::Sdl3GetGamepadAxis
            | Self::Sdl2GetGamepadAxis
            | Self::Sdl3GetJoystickHat
            | Self::Sdl2GetJoystickHat
            | Self::Sdl3GetJoystickButton
            | Self::Sdl2GetJoystickButton
            | Self::Sdl3GetJoystickAxis
            | Self::Sdl2GetJoystickAxis
            | Self::WinmmJoyGetPosEx => true,
        }
    }

    #[inline]
    const fn is_file_io_hook(self) -> bool {
        matches!(
            self,
            Self::CreateFileW
                | Self::CreateFileA
                | Self::ReadFile
                | Self::GetOverlappedResult
                | Self::GetOverlappedResultEx
                | Self::CancelIo
                | Self::CancelIoEx
                | Self::CloseHandle
        )
    }

    fn spec(self) -> (&'static AtomicUsize, usize, &'static str) {
        match self {
            Self::GetAsyncKeyState => (
                &ORIG_GET_ASYNC_KEY_STATE,
                hook_get_async_key_state as *const () as usize,
                "user32.dll!GetAsyncKeyState",
            ),
            Self::GetKeyState => (
                &ORIG_GET_KEY_STATE,
                hook_get_key_state as *const () as usize,
                "user32.dll!GetKeyState",
            ),
            Self::GetKeyboardState => (
                &ORIG_GET_KEYBOARD_STATE,
                hook_get_keyboard_state as *const () as usize,
                "user32.dll!GetKeyboardState",
            ),
            Self::GetRawInputData => (
                &ORIG_GET_RAW_INPUT_DATA,
                hook_get_raw_input_data as *const () as usize,
                "user32.dll!GetRawInputData",
            ),
            Self::GetRawInputBuffer => (
                &ORIG_GET_RAW_INPUT_BUFFER,
                hook_get_raw_input_buffer as *const () as usize,
                "user32.dll!GetRawInputBuffer",
            ),
            Self::GetProcAddress => (
                &ORIG_GET_PROC_ADDRESS,
                hook_get_proc_address as *const () as usize,
                "kernel32.dll!GetProcAddress",
            ),
            Self::XInput14 => (
                &ORIG_XINPUT_1_4,
                hook_xinput_get_state_1_4 as *const () as usize,
                "xinput1_4.dll!XInputGetState",
            ),
            Self::XInput14Ex => (
                &ORIG_XINPUT_1_4_EX,
                hook_xinput_get_state_ex_1_4 as *const () as usize,
                "xinput1_4.dll!#100",
            ),
            Self::XInput910 => (
                &ORIG_XINPUT_9_1_0,
                hook_xinput_get_state_9_1_0 as *const () as usize,
                "xinput9_1_0.dll!XInputGetState",
            ),
            Self::XInput13 => (
                &ORIG_XINPUT_1_3,
                hook_xinput_get_state_1_3 as *const () as usize,
                "xinput1_3.dll!XInputGetState",
            ),
            Self::XInput13Ex => (
                &ORIG_XINPUT_1_3_EX,
                hook_xinput_get_state_ex_1_3 as *const () as usize,
                "xinput1_3.dll!#100",
            ),
            Self::HidPGetUsageValue => (
                &ORIG_HIDP_GET_USAGE_VALUE,
                hook_hidp_get_usage_value as *const () as usize,
                "hid.dll!HidP_GetUsageValue",
            ),
            Self::HidPGetUsages => (
                &ORIG_HIDP_GET_USAGES,
                hook_hidp_get_usages as *const () as usize,
                "hid.dll!HidP_GetUsages",
            ),
            Self::Sdl3GetGamepadButton => (
                &ORIG_SDL3_GET_GAMEPAD_BUTTON,
                hook_sdl3_get_gamepad_button as *const () as usize,
                "SDL3.dll!SDL_GetGamepadButton",
            ),
            Self::Sdl3PollEvent => (
                &ORIG_SDL3_POLL_EVENT,
                hook_sdl3_poll_event as *const () as usize,
                "SDL3.dll!SDL_PollEvent",
            ),
            Self::Sdl3PeepEvents => (
                &ORIG_SDL3_PEEP_EVENTS,
                hook_sdl3_peep_events as *const () as usize,
                "SDL3.dll!SDL_PeepEvents",
            ),
            Self::SdlGetKeyboardState => (
                &ORIG_SDL_GET_KEYBOARD_STATE,
                hook_sdl_get_keyboard_state as *const () as usize,
                "SDL!SDL_GetKeyboardState",
            ),
            Self::Sdl2GetGamepadButton => (
                &ORIG_SDL2_GET_GAMEPAD_BUTTON,
                hook_sdl2_get_gamepad_button as *const () as usize,
                "SDL2.dll!SDL_GameControllerGetButton",
            ),
            Self::Sdl2PollEvent => (
                &ORIG_SDL2_POLL_EVENT,
                hook_sdl2_poll_event as *const () as usize,
                "SDL2.dll!SDL_PollEvent",
            ),
            Self::Sdl2PeepEvents => (
                &ORIG_SDL2_PEEP_EVENTS,
                hook_sdl2_peep_events as *const () as usize,
                "SDL2.dll!SDL_PeepEvents",
            ),
            Self::Sdl3GetGamepadAxis => (
                &ORIG_SDL3_GET_GAMEPAD_AXIS,
                hook_sdl3_get_gamepad_axis as *const () as usize,
                "SDL3.dll!SDL_GetGamepadAxis",
            ),
            Self::Sdl2GetGamepadAxis => (
                &ORIG_SDL2_GET_GAMEPAD_AXIS,
                hook_sdl2_get_gamepad_axis as *const () as usize,
                "SDL2.dll!SDL_GameControllerGetAxis",
            ),
            Self::SdlGetMouseState => (
                &ORIG_SDL_GET_MOUSE_STATE,
                hook_sdl_get_mouse_state as *const () as usize,
                "SDL!SDL_GetMouseState",
            ),
            Self::SdlGetRelativeMouseState => (
                &ORIG_SDL_GET_REL_MOUSE_STATE,
                hook_sdl_get_rel_mouse_state as *const () as usize,
                "SDL!SDL_GetRelativeMouseState",
            ),
            Self::Sdl3GetJoystickHat => (
                &ORIG_SDL3_GET_JOYSTICK_HAT,
                hook_sdl3_get_joystick_hat as *const () as usize,
                "SDL3.dll!SDL_GetJoystickHat",
            ),
            Self::Sdl2GetJoystickHat => (
                &ORIG_SDL2_GET_JOYSTICK_HAT,
                hook_sdl2_get_joystick_hat as *const () as usize,
                "SDL2.dll!SDL_JoystickGetHat",
            ),
            Self::HidDGetAttributes => (
                &ORIG_HIDD_GET_ATTRIBUTES,
                hook_hidd_get_attributes as *const () as usize,
                "hid.dll!HidD_GetAttributes",
            ),
            Self::CreateFileW => (
                &ORIG_CREATE_FILE_W,
                hook_create_file_w as *const () as usize,
                "kernel32.dll!CreateFileW",
            ),
            Self::ReadFile => (
                &ORIG_READ_FILE,
                hook_read_file as *const () as usize,
                "kernel32.dll!ReadFile",
            ),
            Self::GetOverlappedResult => (
                &ORIG_GET_OVERLAPPED_RESULT,
                hook_get_overlapped_result as *const () as usize,
                "kernel32.dll!GetOverlappedResult",
            ),
            Self::GetOverlappedResultEx => (
                &ORIG_GET_OVERLAPPED_RESULT_EX,
                hook_get_overlapped_result_ex as *const () as usize,
                "kernel32.dll!GetOverlappedResultEx",
            ),
            Self::CloseHandle => (
                &ORIG_CLOSE_HANDLE,
                hook_close_handle as *const () as usize,
                "kernel32.dll!CloseHandle",
            ),
            Self::PeekMessageW => (
                &ORIG_PEEK_MESSAGE_W,
                hook_peek_message_w as *const () as usize,
                "user32.dll!PeekMessageW",
            ),
            Self::PeekMessageA => (
                &ORIG_PEEK_MESSAGE_A,
                hook_peek_message_a as *const () as usize,
                "user32.dll!PeekMessageA",
            ),
            Self::CreateFileA => (
                &ORIG_CREATE_FILE_A,
                hook_create_file_a as *const () as usize,
                "kernel32.dll!CreateFileA",
            ),
            Self::HidDGetInputReport => (
                &ORIG_HIDD_GET_INPUT_REPORT,
                hook_hidd_get_input_report as *const () as usize,
                "hid.dll!HidD_GetInputReport",
            ),
            Self::DxgiCreateFactory => (
                &ORIG_DXGI_CREATE_FACTORY,
                hook_dxgi_create_factory as *const () as usize,
                "dxgi.dll!CreateDXGIFactory",
            ),
            Self::DxgiCreateFactory1 => (
                &ORIG_DXGI_CREATE_FACTORY1,
                hook_dxgi_create_factory1 as *const () as usize,
                "dxgi.dll!CreateDXGIFactory1",
            ),
            Self::DxgiCreateFactory2 => (
                &ORIG_DXGI_CREATE_FACTORY2,
                hook_dxgi_create_factory2 as *const () as usize,
                "dxgi.dll!CreateDXGIFactory2",
            ),
            Self::CancelIo => (
                &ORIG_CANCEL_IO,
                hook_cancel_io as *const () as usize,
                "kernel32.dll!CancelIo",
            ),
            Self::CancelIoEx => (
                &ORIG_CANCEL_IO_EX,
                hook_cancel_io_ex as *const () as usize,
                "kernel32.dll!CancelIoEx",
            ),
            Self::XInputDyn0 => (
                &ORIG_XINPUT_DYN_0,
                hook_xinput_get_state_dyn_0 as *const () as usize,
                "xinput*.dll!XInputGetState(dyn0)",
            ),
            Self::XInputDyn1 => (
                &ORIG_XINPUT_DYN_1,
                hook_xinput_get_state_dyn_1 as *const () as usize,
                "xinput*.dll!XInputGetState(dyn1)",
            ),
            Self::Sdl3GetJoystickButton => (
                &ORIG_SDL3_GET_JOYSTICK_BUTTON,
                hook_sdl3_get_joystick_button as *const () as usize,
                "SDL3.dll!SDL_GetJoystickButton",
            ),
            Self::Sdl2GetJoystickButton => (
                &ORIG_SDL2_GET_JOYSTICK_BUTTON,
                hook_sdl2_get_joystick_button as *const () as usize,
                "SDL2.dll!SDL_JoystickGetButton",
            ),
            Self::Sdl3GetJoystickAxis => (
                &ORIG_SDL3_GET_JOYSTICK_AXIS,
                hook_sdl3_get_joystick_axis as *const () as usize,
                "SDL3.dll!SDL_GetJoystickAxis",
            ),
            Self::Sdl2GetJoystickAxis => (
                &ORIG_SDL2_GET_JOYSTICK_AXIS,
                hook_sdl2_get_joystick_axis as *const () as usize,
                "SDL2.dll!SDL_JoystickGetAxis",
            ),
            Self::GetMessageW => (
                &ORIG_GET_MESSAGE_W,
                hook_get_message_w as *const () as usize,
                "user32.dll!GetMessageW",
            ),
            Self::GetMessageA => (
                &ORIG_GET_MESSAGE_A,
                hook_get_message_a as *const () as usize,
                "user32.dll!GetMessageA",
            ),
            Self::WinmmJoyGetPosEx => (
                &ORIG_WINMM_JOY_GET_POS_EX,
                hook_winmm_joy_get_pos_ex as *const () as usize,
                "winmm.dll!joyGetPosEx",
            ),
        }
    }
}

fn format_hook_bits(bits: u64) -> String {
    let mut labels = Vec::new();
    for t in ALL_IAT_TARGETS {
        if (bits & t.bit()) != 0 {
            labels.push(t.spec().2);
        }
    }
    if labels.is_empty() {
        "none".to_owned()
    } else {
        labels.join(", ")
    }
}

fn match_iat_by_name(dll_lower: &str, fn_name: &str) -> Option<IatHookTarget> {
    match dll_lower {
        "user32.dll"
        | "ext-ms-win-ntuser-keyboard-l1-1-0.dll"
        | "ext-ms-win-ntuser-message-l1-1-0.dll"
        | "ext-ms-win-ntuser-rawinput-l1-1-0.dll" => match fn_name {
            "GetAsyncKeyState" => Some(IatHookTarget::GetAsyncKeyState),
            "GetKeyState" => Some(IatHookTarget::GetKeyState),
            "GetKeyboardState" => Some(IatHookTarget::GetKeyboardState),
            "GetRawInputData" => Some(IatHookTarget::GetRawInputData),
            "GetRawInputBuffer" => Some(IatHookTarget::GetRawInputBuffer),
            "PeekMessageW" => Some(IatHookTarget::PeekMessageW),
            "PeekMessageA" => Some(IatHookTarget::PeekMessageA),
            "GetMessageW" => Some(IatHookTarget::GetMessageW),
            "GetMessageA" => Some(IatHookTarget::GetMessageA),
            _ => None,
        },
        "winmm.dll" | "winmmbase.dll" if fn_name == "joyGetPosEx" => {
            Some(IatHookTarget::WinmmJoyGetPosEx)
        }
        "kernel32.dll" | "kernelbase.dll" => match fn_name {
            "GetProcAddress" => Some(IatHookTarget::GetProcAddress),
            "CreateFileW" => Some(IatHookTarget::CreateFileW),
            "CreateFileA" => Some(IatHookTarget::CreateFileA),
            "ReadFile" => Some(IatHookTarget::ReadFile),
            "GetOverlappedResult" => Some(IatHookTarget::GetOverlappedResult),
            "GetOverlappedResultEx" => Some(IatHookTarget::GetOverlappedResultEx),
            "CancelIo" => Some(IatHookTarget::CancelIo),
            "CancelIoEx" => Some(IatHookTarget::CancelIoEx),
            "CloseHandle" => Some(IatHookTarget::CloseHandle),
            _ => None,
        },
        "api-ms-win-core-libraryloader-l1-2-0.dll"
        | "api-ms-win-core-libraryloader-l1-1-0.dll"
        | "api-ms-win-core-libraryloader-l1-2-1.dll"
            if fn_name == "GetProcAddress" =>
        {
            Some(IatHookTarget::GetProcAddress)
        }
        "api-ms-win-core-file-l1-1-0.dll"
        | "api-ms-win-core-file-l1-2-0.dll"
        | "api-ms-win-core-file-l1-2-1.dll"
        | "api-ms-win-core-file-l1-2-2.dll" => match fn_name {
            "CreateFileW" => Some(IatHookTarget::CreateFileW),
            "CreateFileA" => Some(IatHookTarget::CreateFileA),
            "ReadFile" => Some(IatHookTarget::ReadFile),
            _ => None,
        },
        "api-ms-win-core-io-l1-1-0.dll" | "api-ms-win-core-io-l1-1-1.dll" => match fn_name {
            "GetOverlappedResult" => Some(IatHookTarget::GetOverlappedResult),
            "GetOverlappedResultEx" => Some(IatHookTarget::GetOverlappedResultEx),
            "CancelIo" => Some(IatHookTarget::CancelIo),
            "CancelIoEx" => Some(IatHookTarget::CancelIoEx),
            _ => None,
        },
        "api-ms-win-core-handle-l1-1-0.dll" if fn_name == "CloseHandle" => {
            Some(IatHookTarget::CloseHandle)
        }
        "xinput1_4.dll" if fn_name == "XInputGetState" => Some(IatHookTarget::XInput14),
        "xinput9_1_0.dll" if fn_name == "XInputGetState" => Some(IatHookTarget::XInput910),
        "xinput1_3.dll" if fn_name == "XInputGetState" => Some(IatHookTarget::XInput13),
        "hid.dll" => match fn_name {
            "HidP_GetUsageValue" => Some(IatHookTarget::HidPGetUsageValue),
            "HidP_GetUsages" => Some(IatHookTarget::HidPGetUsages),
            "HidD_GetAttributes" => Some(IatHookTarget::HidDGetAttributes),
            "HidD_GetInputReport" => Some(IatHookTarget::HidDGetInputReport),
            _ => None,
        },
        "sdl3.dll" => match fn_name {
            "SDL_GetGamepadButton" => Some(IatHookTarget::Sdl3GetGamepadButton),
            "SDL_GetGamepadAxis" => Some(IatHookTarget::Sdl3GetGamepadAxis),
            "SDL_GetJoystickHat" => Some(IatHookTarget::Sdl3GetJoystickHat),
            "SDL_GetJoystickButton" => Some(IatHookTarget::Sdl3GetJoystickButton),
            "SDL_GetJoystickAxis" => Some(IatHookTarget::Sdl3GetJoystickAxis),
            "SDL_GetMouseState" => Some(IatHookTarget::SdlGetMouseState),
            "SDL_GetRelativeMouseState" => Some(IatHookTarget::SdlGetRelativeMouseState),
            "SDL_PollEvent" => Some(IatHookTarget::Sdl3PollEvent),
            "SDL_PeepEvents" => Some(IatHookTarget::Sdl3PeepEvents),
            "SDL_GetKeyboardState" => Some(IatHookTarget::SdlGetKeyboardState),
            _ => None,
        },
        "sdl2.dll" => match fn_name {
            "SDL_GameControllerGetButton" => Some(IatHookTarget::Sdl2GetGamepadButton),
            "SDL_GameControllerGetAxis" => Some(IatHookTarget::Sdl2GetGamepadAxis),
            "SDL_JoystickGetHat" => Some(IatHookTarget::Sdl2GetJoystickHat),
            "SDL_JoystickGetButton" => Some(IatHookTarget::Sdl2GetJoystickButton),
            "SDL_JoystickGetAxis" => Some(IatHookTarget::Sdl2GetJoystickAxis),
            "SDL_GetMouseState" => Some(IatHookTarget::SdlGetMouseState),
            "SDL_GetRelativeMouseState" => Some(IatHookTarget::SdlGetRelativeMouseState),
            "SDL_PollEvent" => Some(IatHookTarget::Sdl2PollEvent),
            "SDL_PeepEvents" => Some(IatHookTarget::Sdl2PeepEvents),
            "SDL_GetKeyboardState" => Some(IatHookTarget::SdlGetKeyboardState),
            _ => None,
        },
        "dxgi.dll" => match fn_name {
            "CreateDXGIFactory" => Some(IatHookTarget::DxgiCreateFactory),
            "CreateDXGIFactory1" => Some(IatHookTarget::DxgiCreateFactory1),
            "CreateDXGIFactory2" => Some(IatHookTarget::DxgiCreateFactory2),
            _ => None,
        },
        _ => None,
    }
}

fn match_iat_by_ordinal(dll_lower: &str, ordinal: u16) -> Option<IatHookTarget> {
    match (dll_lower, ordinal) {
        // Verified System32 export ordinals:
        // xinput1_4.dll & xinput1_3.dll: #2 = XInputGetState, #100 = XInputGetStateEx
        // xinput9_1_0.dll:               #4 = XInputGetState (#2 is XInputGetCapabilities!)
        ("xinput1_4.dll", 2) => Some(IatHookTarget::XInput14),
        ("xinput1_4.dll", 100) => Some(IatHookTarget::XInput14Ex),
        ("xinput1_3.dll", 2) => Some(IatHookTarget::XInput13),
        ("xinput1_3.dll", 100) => Some(IatHookTarget::XInput13Ex),
        ("xinput9_1_0.dll", 4) => Some(IatHookTarget::XInput910),
        _ => None,
    }
}

fn match_iat_by_resolved_addr(dll_lower: &str, iat_addr: usize) -> Option<IatHookTarget> {
    let resolve_export = |dll_cstr: &[u8], proc_name: *const u8| -> usize {
        unsafe {
            let h = GetModuleHandleA(dll_cstr.as_ptr());
            if h.is_null() {
                return 0;
            }
            GetProcAddress(h, proc_name).map_or(0, |f| f as usize)
        }
    };
    match dll_lower {
        "user32.dll"
        | "ext-ms-win-ntuser-keyboard-l1-1-0.dll"
        | "ext-ms-win-ntuser-message-l1-1-0.dll"
        | "ext-ms-win-ntuser-rawinput-l1-1-0.dll" => {
            for (name, target) in [
                (b"GetAsyncKeyState\0".as_slice(), IatHookTarget::GetAsyncKeyState),
                (b"GetKeyState\0".as_slice(), IatHookTarget::GetKeyState),
                (b"GetKeyboardState\0".as_slice(), IatHookTarget::GetKeyboardState),
                (b"GetRawInputData\0".as_slice(), IatHookTarget::GetRawInputData),
                (b"GetRawInputBuffer\0".as_slice(), IatHookTarget::GetRawInputBuffer),
                (b"PeekMessageW\0".as_slice(), IatHookTarget::PeekMessageW),
                (b"PeekMessageA\0".as_slice(), IatHookTarget::PeekMessageA),
                (b"GetMessageW\0".as_slice(), IatHookTarget::GetMessageW),
                (b"GetMessageA\0".as_slice(), IatHookTarget::GetMessageA),
            ] {
                if resolve_export(b"user32.dll\0", name.as_ptr()) == iat_addr {
                    return Some(target);
                }
            }
            None
        }
        "winmm.dll" | "winmmbase.dll" => {
            if resolve_export(b"winmm.dll\0", b"joyGetPosEx\0".as_ptr()) == iat_addr
                || resolve_export(b"winmmbase.dll\0", b"joyGetPosEx\0".as_ptr()) == iat_addr
            {
                return Some(IatHookTarget::WinmmJoyGetPosEx);
            }
            None
        }
        "kernel32.dll"
        | "kernelbase.dll"
        | "api-ms-win-core-libraryloader-l1-2-0.dll"
        | "api-ms-win-core-libraryloader-l1-1-0.dll"
        | "api-ms-win-core-libraryloader-l1-2-1.dll"
        | "api-ms-win-core-file-l1-1-0.dll"
        | "api-ms-win-core-file-l1-2-0.dll"
        | "api-ms-win-core-file-l1-2-1.dll"
        | "api-ms-win-core-file-l1-2-2.dll"
        | "api-ms-win-core-io-l1-1-0.dll"
        | "api-ms-win-core-io-l1-1-1.dll"
        | "api-ms-win-core-handle-l1-1-0.dll" => {
            for (name, target) in [
                (b"GetProcAddress\0".as_slice(), IatHookTarget::GetProcAddress),
                (b"CreateFileW\0".as_slice(), IatHookTarget::CreateFileW),
                (b"CreateFileA\0".as_slice(), IatHookTarget::CreateFileA),
                (b"ReadFile\0".as_slice(), IatHookTarget::ReadFile),
                (
                    b"GetOverlappedResult\0".as_slice(),
                    IatHookTarget::GetOverlappedResult,
                ),
                (
                    b"GetOverlappedResultEx\0".as_slice(),
                    IatHookTarget::GetOverlappedResultEx,
                ),
                (b"CancelIo\0".as_slice(), IatHookTarget::CancelIo),
                (b"CancelIoEx\0".as_slice(), IatHookTarget::CancelIoEx),
                (b"CloseHandle\0".as_slice(), IatHookTarget::CloseHandle),
            ] {
                if resolve_export(b"kernel32.dll\0", name.as_ptr()) == iat_addr
                    || resolve_export(b"kernelbase.dll\0", name.as_ptr()) == iat_addr
                {
                    return Some(target);
                }
            }
            None
        }
        "xinput1_4.dll" => {
            if resolve_export(b"xinput1_4.dll\0", b"XInputGetState\0".as_ptr()) == iat_addr {
                return Some(IatHookTarget::XInput14);
            }
            if resolve_export(b"xinput1_4.dll\0", 100usize as *const u8) == iat_addr {
                return Some(IatHookTarget::XInput14Ex);
            }
            None
        }
        "xinput9_1_0.dll" => {
            if resolve_export(b"xinput9_1_0.dll\0", b"XInputGetState\0".as_ptr()) == iat_addr {
                return Some(IatHookTarget::XInput910);
            }
            None
        }
        "xinput1_3.dll" => {
            if resolve_export(b"xinput1_3.dll\0", b"XInputGetState\0".as_ptr()) == iat_addr {
                return Some(IatHookTarget::XInput13);
            }
            if resolve_export(b"xinput1_3.dll\0", 100usize as *const u8) == iat_addr {
                return Some(IatHookTarget::XInput13Ex);
            }
            None
        }
        "hid.dll" => {
            if resolve_export(b"hid.dll\0", b"HidP_GetUsageValue\0".as_ptr()) == iat_addr {
                return Some(IatHookTarget::HidPGetUsageValue);
            }
            if resolve_export(b"hid.dll\0", b"HidP_GetUsages\0".as_ptr()) == iat_addr {
                return Some(IatHookTarget::HidPGetUsages);
            }
            if resolve_export(b"hid.dll\0", b"HidD_GetAttributes\0".as_ptr()) == iat_addr {
                return Some(IatHookTarget::HidDGetAttributes);
            }
            if resolve_export(b"hid.dll\0", b"HidD_GetInputReport\0".as_ptr()) == iat_addr {
                return Some(IatHookTarget::HidDGetInputReport);
            }
            None
        }
        "sdl3.dll" => {
            for (name, target) in [
                (b"SDL_GetGamepadButton\0".as_slice(), IatHookTarget::Sdl3GetGamepadButton),
                (b"SDL_GetGamepadAxis\0".as_slice(), IatHookTarget::Sdl3GetGamepadAxis),
                (b"SDL_GetJoystickHat\0".as_slice(), IatHookTarget::Sdl3GetJoystickHat),
                (b"SDL_GetJoystickButton\0".as_slice(), IatHookTarget::Sdl3GetJoystickButton),
                (b"SDL_GetJoystickAxis\0".as_slice(), IatHookTarget::Sdl3GetJoystickAxis),
                (b"SDL_GetMouseState\0".as_slice(), IatHookTarget::SdlGetMouseState),
                (b"SDL_GetRelativeMouseState\0".as_slice(), IatHookTarget::SdlGetRelativeMouseState),
                (b"SDL_PollEvent\0".as_slice(), IatHookTarget::Sdl3PollEvent),
                (b"SDL_PeepEvents\0".as_slice(), IatHookTarget::Sdl3PeepEvents),
                (b"SDL_GetKeyboardState\0".as_slice(), IatHookTarget::SdlGetKeyboardState),
            ] {
                if resolve_export(b"SDL3.dll\0", name.as_ptr()) == iat_addr {
                    return Some(target);
                }
            }
            None
        }
        "sdl2.dll" => {
            for (name, target) in [
                (b"SDL_GameControllerGetButton\0".as_slice(), IatHookTarget::Sdl2GetGamepadButton),
                (b"SDL_GameControllerGetAxis\0".as_slice(), IatHookTarget::Sdl2GetGamepadAxis),
                (b"SDL_JoystickGetHat\0".as_slice(), IatHookTarget::Sdl2GetJoystickHat),
                (b"SDL_JoystickGetButton\0".as_slice(), IatHookTarget::Sdl2GetJoystickButton),
                (b"SDL_JoystickGetAxis\0".as_slice(), IatHookTarget::Sdl2GetJoystickAxis),
                (b"SDL_GetMouseState\0".as_slice(), IatHookTarget::SdlGetMouseState),
                (b"SDL_GetRelativeMouseState\0".as_slice(), IatHookTarget::SdlGetRelativeMouseState),
                (b"SDL_PollEvent\0".as_slice(), IatHookTarget::Sdl2PollEvent),
                (b"SDL_PeepEvents\0".as_slice(), IatHookTarget::Sdl2PeepEvents),
                (b"SDL_GetKeyboardState\0".as_slice(), IatHookTarget::SdlGetKeyboardState),
            ] {
                if resolve_export(b"SDL2.dll\0", name.as_ptr()) == iat_addr {
                    return Some(target);
                }
            }
            None
        }
        "dxgi.dll" => {
            let self_hmod = DLL_HMODULE.load(Ordering::Relaxed);
            let h = unsafe { GetModuleHandleA(b"dxgi.dll\0".as_ptr()) };
            if h.is_null() || (h as usize) == self_hmod {
                return None;
            }
            for (name, target) in [
                (b"CreateDXGIFactory\0".as_slice(), IatHookTarget::DxgiCreateFactory),
                (b"CreateDXGIFactory1\0".as_slice(), IatHookTarget::DxgiCreateFactory1),
                (b"CreateDXGIFactory2\0".as_slice(), IatHookTarget::DxgiCreateFactory2),
            ] {
                let addr = unsafe { GetProcAddress(h, name.as_ptr()).map_or(0, |f| f as usize) };
                if addr != 0 && addr == iat_addr {
                    return Some(target);
                }
            }
            None
        }
        _ => None,
    }
}

fn claim_module_phases(base: usize, want_phases: u8) -> u8 {
    if base < 0x10000 || want_phases == 0 {
        return 0;
    }
    let self_hmod = DLL_HMODULE.load(Ordering::Relaxed);
    if self_hmod != 0 && base == self_hmod {
        return 0;
    }
    for (slot, phase_slot) in HOOKED_MODULE_BASES.iter().zip(HOOKED_MODULE_PHASES.iter()) {
        let cur = slot.load(Ordering::Acquire);
        if cur == base {
            let prev = phase_slot.fetch_or(want_phases, Ordering::AcqRel);
            return want_phases & !prev;
        }
        if cur == 0 {
            match slot.compare_exchange(0, base, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => {
                    let prev = phase_slot.fetch_or(want_phases, Ordering::AcqRel);
                    return want_phases & !prev;
                }
                Err(existing) if existing == base => {
                    let prev = phase_slot.fetch_or(want_phases, Ordering::AcqRel);
                    return want_phases & !prev;
                }
                Err(_) => continue,
            }
        }
    }
    0
}

/// Loader-lock-safe two-phase IAT hooker for a single PE module (deduplicated per `(base, phase)`).
/// Never performs file I/O, never calls `LoadLibrary`, and never self-hooks `dxgi.dll`.
fn hook_module_input_iat_once_ex(base: usize, include_ctrl: bool, allow_file_io: bool) -> u64 {
    let want = if include_ctrl {
        MODULE_PHASE_CORE | MODULE_PHASE_CTRL
    } else {
        MODULE_PHASE_CORE
    };
    let phases = claim_module_phases(base, want);
    if phases == 0 {
        return 0;
    }
    let bits = hook_module_input_iat_phases(base, phases, allow_file_io);
    if bits != 0 {
        HOOKED_TARGET_BITS.fetch_or(bits, Ordering::Relaxed);
    }
    bits
}

/// Strict allowlist classifying whether a loaded DLL path (lowercase ASCII) may be scanned during
/// our outside-`DllMain` `K32EnumProcessModules` sweep.
///
/// ONLY known input-backend libraries (`SDL3.dll`, `SDL2.dll`, `hidapi.dll`, `SDL3_hidapi.dll`,
/// including side-by-side copies loaded from subfolders) plus Tequila's own game runtime input module
/// (`<tequila>\native\tequila_native.dll`) are permitted! NEVER patch arbitrary non-system DLLs
/// (`GameOverlayRenderer64.dll`, `DiscordHook64.dll`, `RTSSHooks64.dll`, `ReShade64.dll`,
/// `SpecialK64.dll`, `graphics-hook64.dll`, `dinput8.dll`, `GameInput*.dll`, third-party mods, or
/// runner wrappers), because patching a third-party hook/overlay DLL's own IAT creates mutual
/// recursion (`KARMA -> Overlay -> KARMA`) -> `0xC00000FD` (`STATUS_STACK_OVERFLOW`)!
/// `tequila_native.dll` is Tequila's own game code (loaded by the main `tequila.exe` from its own
/// `native\` directory and owning the real gamepad/RawInput/HidP/XInput reads), never an overlay.
static TEQUILA_NATIVE_HOOK_LOGGED: AtomicBool = AtomicBool::new(false);

fn should_scan_enumerated_module_path(path_lower: &str) -> (bool, bool) {
    let base = path_lower
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path_lower);
    if matches!(
        base,
        "sdl3.dll" | "sdl2.dll" | "hidapi.dll" | "sdl3_hidapi.dll"
    ) {
        return (true, true);
    }
    // Tequila runtime native input module: strictly `<...>\native\tequila_native.dll` (never a lookalike
    // elsewhere on disk, never in `mods\` or an overlay folder).
    if base == "tequila_native.dll"
        && (path_lower.ends_with("\\native\\tequila_native.dll")
            || path_lower.ends_with("/native/tequila_native.dll"))
    {
        return (true, true);
    }
    (false, false)
}

/// Outside-`DllMain` process-module sweep catching side-by-side copies of our allowlisted input
/// libraries (`SDL3.dll`, `SDL2.dll`, `hidapi.dll`, `SDL3_hidapi.dll`) without ever touching
/// third-party overlays, hooks, drivers, or Windows system DLLs.
fn scan_enumerated_input_modules_outside_dllmain(include_ctrl: bool) {
    let mut mods: [*mut c_void; 128] = [std::ptr::null_mut(); 128];
    let mut needed = 0u32;
    let ok = unsafe {
        K32EnumProcessModules(
            GetCurrentProcess(),
            mods.as_mut_ptr(),
            std::mem::size_of_val(&mods) as u32,
            &mut needed,
        )
    };
    if ok == 0 || needed == 0 {
        return;
    }
    let count = ((needed as usize) / std::mem::size_of::<*mut c_void>()).min(mods.len());
    let self_hmod = DLL_HMODULE.load(Ordering::Relaxed);
    let main_base = unsafe { GetModuleHandleW(std::ptr::null()) as usize };
    let mut wpath = [0u16; 260];
    let mut lower = [0u8; 260];
    for &h in &mods[..count] {
        let base = h as usize;
        if base < 0x10000 || base == main_base || (self_hmod != 0 && base == self_hmod) {
            continue;
        }
        let n = unsafe { GetModuleFileNameW(h, wpath.as_mut_ptr(), wpath.len() as u32) as usize };
        if n == 0 || n >= wpath.len() {
            continue;
        }
        let mut len = 0usize;
        for &cu in &wpath[..n] {
            if len >= lower.len() {
                break;
            }
            lower[len] = if cu <= 0x7F {
                (cu as u8).to_ascii_lowercase()
            } else {
                b'?'
            };
            len += 1;
        }
        let Ok(path_str) = std::str::from_utf8(&lower[..len]) else {
            continue;
        };
        let (should_scan, allow_file_io) = should_scan_enumerated_module_path(path_str);
        if should_scan {
            let bits = hook_module_input_iat_once_ex(base, include_ctrl, allow_file_io);
            if bits != 0
                && path_str.ends_with("native\\tequila_native.dll")
                && !TEQUILA_NATIVE_HOOK_LOGGED.swap(true, Ordering::AcqRel)
            {
                proxy_log(&format!(
                    "[KARMA DX12] Tequila game-input isolation IAT hooks installed on native\\tequila_native.dll (include_ctrl={} bits=0x{:X})",
                    include_ctrl, bits
                ));
            }
        }
    }
}

/// Zero-allocation, zero-TLS PE import check deciding whether the host `.exe` (`main_base`)
/// statically imports `hid.dll` for direct Win32 HID handle I/O. Dedicated HID/gamepad libraries
/// (`SDL3.dll`, `SDL2.dll`, `hidapi.dll`, `SDL3_hidapi.dll`) always retain file-I/O hooks
/// unconditionally, while non-HID host runtimes & translation layers keep 100% of their disk,
/// save, shader, and guest file-system I/O (`CreateFileW`/`ReadFile`/`CloseHandle`) untouched!
fn pe_module_uses_direct_hid_io(base: usize) -> bool {
    if base < 0x10000 || proxy_safe_read::<u16>(base) != Some(0x5A4D) {
        return false;
    }
    let Some(e_lfanew) = proxy_safe_read::<u32>(base + 0x3C) else {
        return false;
    };
    if !(0x40..0x10000).contains(&e_lfanew) {
        return false;
    }
    let Some(nt) = base.checked_add(e_lfanew as usize) else {
        return false;
    };
    if proxy_safe_read::<u32>(nt) != Some(0x0000_4550) {
        return false;
    }
    let opt = nt + 0x18;
    if proxy_safe_read::<u16>(opt) != Some(0x020B) {
        return false;
    }
    let Some(size_of_image) = proxy_safe_read::<u32>(opt + 0x38).map(|v| v as usize) else {
        return false;
    };
    if size_of_image < 0x1000 {
        return false;
    }
    let Some(num_dirs) = proxy_safe_read::<u32>(opt + 0x6C) else {
        return false;
    };
    if num_dirs <= 1 {
        return false;
    }
    let Some(import_rva) = proxy_safe_read::<u32>(opt + 0x78).map(|v| v as usize) else {
        return false;
    };
    const DESC_SIZE: usize = std::mem::size_of::<ImageImportDescriptor>();
    if import_rva == 0 || import_rva + DESC_SIZE > size_of_image {
        return false;
    }
    let mut dll_raw_buf = [0u8; 256];
    let mut dll_lower_buf = [0u8; 96];
    for desc_idx in 0..1024usize {
        let Some(desc_rva) = import_rva.checked_add(desc_idx * DESC_SIZE) else {
            break;
        };
        if desc_rva + DESC_SIZE > size_of_image {
            break;
        }
        let Some(desc) = proxy_safe_read::<ImageImportDescriptor>(base + desc_rva) else {
            break;
        };
        if desc.original_first_thunk == 0 && desc.name == 0 && desc.first_thunk == 0 {
            break;
        }
        if desc.name == 0 || desc.first_thunk == 0 {
            continue;
        }
        let Some(dll_len) =
            read_pe_cstr_buf(base, desc.name as usize, size_of_image, &mut dll_raw_buf)
        else {
            continue;
        };
        let Some(dll_base) = extract_dll_basename_lower(&dll_raw_buf[..dll_len], &mut dll_lower_buf)
        else {
            continue;
        };
        if dll_base == "hid.dll" {
            return true;
        }
    }
    false
}

fn scan_known_input_modules_silent(include_ctrl: bool, outside_dllmain: bool) {
    if outside_dllmain && include_ctrl {
        direct_sony_hid::ensure_started();
    }
    let main_base = unsafe { GetModuleHandleW(std::ptr::null()) as usize };
    let main_allow_file_io = include_ctrl && pe_module_uses_direct_hid_io(main_base);
    hook_module_input_iat_once_ex(main_base, include_ctrl, main_allow_file_io);
    for dll in [
        b"SDL3.dll\0".as_slice(),
        b"SDL2.dll\0".as_slice(),
        b"hidapi.dll\0".as_slice(),
        b"SDL3_hidapi.dll\0".as_slice(),
    ] {
        let h = unsafe { GetModuleHandleA(dll.as_ptr()) as usize };
        if h >= 0x10000 {
            hook_module_input_iat_once_ex(h, include_ctrl, true);
        }
    }
    // Tequila's own `native\tequila_native.dll` owns the gamepad reads (RawInput, HidP, XInput, ReadFile,
    // and dynamic GetProcAddress). Hook ONLY its IAT when outside loader lock (or CORE-only under lock)
    // and only enable file-I/O hooks if it actually imports `hid.dll` (its `ReadFile` hook only touches
    // handles registered via Sony VID/PID allowlist anyway, never game asset files).
    {
        let h = unsafe { GetModuleHandleA(b"tequila_native.dll\0".as_ptr()) as usize };
        if h >= 0x10000 {
            let allow_fio = include_ctrl && pe_module_uses_direct_hid_io(h);
            let bits = hook_module_input_iat_once_ex(h, include_ctrl, allow_fio);
            if bits != 0
                && outside_dllmain
                && include_ctrl
                && !TEQUILA_NATIVE_HOOK_LOGGED.swap(true, Ordering::AcqRel)
            {
                proxy_log(&format!(
                    "[KARMA DX12] Tequila game-input isolation IAT hooks installed on native\\tequila_native.dll (direct scan bits=0x{:X})",
                    bits
                ));
            }
        }
    }
    if outside_dllmain {
        scan_enumerated_input_modules_outside_dllmain(include_ctrl);
    }
}

/// Re-verifies the main executable's PE IAT (bypassing `claim_module_phases` deduplication) so
/// if a third-party overlay or mod loaded after `DllMain` overwrote any `user32`/`xinput`/`hid`/
/// `kernel32` IAT slot, KARMA reclaims it idempotently (`patch_iat_slot` is a zero-write no-op
/// whenever the slot already points to our hook!).
fn reverify_main_exe_input_iat(include_ctrl: bool) -> u64 {
    let main_base = unsafe { GetModuleHandleW(std::ptr::null()) as usize };
    if main_base < 0x10000 {
        return 0;
    }
    let phases = if include_ctrl {
        MODULE_PHASE_CORE | MODULE_PHASE_CTRL
    } else {
        MODULE_PHASE_CORE
    };
    let main_allow_file_io = include_ctrl && pe_module_uses_direct_hid_io(main_base);
    let reclaimed = hook_module_input_iat_phases(main_base, phases, main_allow_file_io);
    if reclaimed != 0 {
        HOOKED_TARGET_BITS.fetch_or(reclaimed, Ordering::Relaxed);
    }
    reclaimed
}

/// Called directly from `DllMain(DLL_PROCESS_ATTACH)` (strictly loader-lock-safe: ZERO file I/O,
/// ZERO `LoadLibrary`, ZERO mutexes). Installs ONLY `MODULE_PHASE_CORE` hooks (`include_ctrl = false`)
/// so `CreateFileW`/`ReadFile`/`CloseHandle`/`XInput`/`Hid*` are NEVER patched under Loader Lock
/// or when Keyboard-Only Mode (`controller_support = false`, `#60`) is configured!
fn install_early_input_iat_hooks() {
    scan_known_input_modules_silent(false, false);
}

/// Ensures host `.exe` + loaded `SDL3.dll`/`SDL2.dll` IATs are patched and logs installed hooks
/// cleanly outside `DllMain`.
fn install_host_input_iat_hooks() {
    INPUT_IAT_LOGGED.call_once(|| {
        let ctrl_on = karma_dx12::config::controller_support_enabled();
        scan_known_input_modules_silent(ctrl_on, true);
        let reclaimed = reverify_main_exe_input_iat(ctrl_on);
        let iat_bits = HOOKED_TARGET_BITS.load(Ordering::Relaxed);
        let dyn_bits = DYNAMIC_HOOK_BITS.load(Ordering::Relaxed);
        LAST_LOGGED_IAT_BITS.store(iat_bits, Ordering::Relaxed);
        LAST_LOGGED_DYN_BITS.store(dyn_bits, Ordering::Relaxed);
        proxy_log(&format!(
            "[KARMA DX12] Input hooks active (controller_support={}): iat=[{}] dynamic=[{}]",
            if ctrl_on { "true" } else { "false (keyboard-only)" },
            format_hook_bits(iat_bits),
            format_hook_bits(dyn_bits),
        ));
        if reclaimed != 0 {
            proxy_log(&format!(
                "[KARMA DX12] Reclaimed main-exe input IAT hooks after third-party module load: main_exe_reclaimed=[{}]",
                format_hook_bits(reclaimed),
            ));
        }
    });
}

/// Called once on first `Present` to catch any `SDL3.dll`/`SDL2.dll` loaded lazily after DXGI init
/// and reclaim any main-exe IAT slots overwritten by late-loading third-party overlays/mods.
fn scan_late_input_modules_and_log() {
    let ctrl_on = karma_dx12::config::controller_support_enabled();
    scan_known_input_modules_silent(ctrl_on, true);
    let reclaimed = reverify_main_exe_input_iat(ctrl_on);
    let iat_bits = HOOKED_TARGET_BITS.load(Ordering::Relaxed);
    let dyn_bits = DYNAMIC_HOOK_BITS.load(Ordering::Relaxed);
    let prev_iat = LAST_LOGGED_IAT_BITS.swap(iat_bits, Ordering::Relaxed);
    let prev_dyn = LAST_LOGGED_DYN_BITS.swap(dyn_bits, Ordering::Relaxed);
    if iat_bits != prev_iat || dyn_bits != prev_dyn || reclaimed != 0 {
        proxy_log(&format!(
            "[KARMA DX12] Input hooks updated on Present: iat=[{}] dynamic=[{}] main_exe_reclaimed=[{}]",
            format_hook_bits(iat_bits),
            format_hook_bits(dyn_bits),
            format_hook_bits(reclaimed),
        ));
    }
}

fn hook_module_input_iat_phases(base: usize, phases: u8, allow_file_io: bool) -> u64 {
    let want_core = (phases & MODULE_PHASE_CORE) != 0;
    let want_ctrl = (phases & MODULE_PHASE_CTRL) != 0;
    if !want_core && !want_ctrl {
        return 0;
    }
    let mut hooked_bits = 0u64;
    // 1. Validate DOS header (`MZ`) and `e_lfanew` (strictly zero-alloc/zero-TLS via `proxy_safe_read`).
    if proxy_safe_read::<u16>(base) != Some(0x5A4D) {
        return 0;
    }
    let Some(e_lfanew) = proxy_safe_read::<u32>(base + 0x3C) else {
        return 0;
    };
    if !(0x40..0x10000).contains(&e_lfanew) {
        return 0;
    }
    // 2. Validate NT64 signature (`PE\0\0`) and PE32+ optional header magic (`0x020B`).
    let Some(nt) = base.checked_add(e_lfanew as usize) else {
        return 0;
    };
    if proxy_safe_read::<u32>(nt) != Some(0x0000_4550) {
        return 0;
    }
    let opt = nt + 0x18;
    if proxy_safe_read::<u16>(opt) != Some(0x020B) {
        return 0;
    }
    let Some(size_of_image) = proxy_safe_read::<u32>(opt + 0x38).map(|v| v as usize)
    else {
        return 0;
    };
    if size_of_image < 0x1000 {
        return 0;
    }
    let Some(num_dirs) = proxy_safe_read::<u32>(opt + 0x6C) else {
        return 0;
    };
    if num_dirs <= 1 {
        return 0;
    }
    // DataDirectory[1] = IMAGE_DIRECTORY_ENTRY_IMPORT (offset +0x78 from OptionalHeader).
    let Some(import_rva) = proxy_safe_read::<u32>(opt + 0x78).map(|v| v as usize)
    else {
        return 0;
    };
    if import_rva == 0 || import_rva + std::mem::size_of::<ImageImportDescriptor>() > size_of_image
    {
        return 0;
    }

    // 3. Walk IMAGE_IMPORT_DESCRIPTOR table with strict bounds checks & zero heap allocations.
    let hook_dxgi_iat = should_hook_dxgi_iat(
        is_non_primary_dxgi_mode(),
        is_version_proxy_mode(),
        has_external_dxgi_or_optiscaler(),
    );
    const DESC_SIZE: usize = std::mem::size_of::<ImageImportDescriptor>();
    let mut dll_raw_buf = [0u8; 256];
    let mut dll_lower_buf = [0u8; 96];
    let mut fn_raw_buf = [0u8; 128];
    for desc_idx in 0..1024usize {
        let Some(desc_rva) = import_rva.checked_add(desc_idx * DESC_SIZE) else {
            break;
        };
        if desc_rva + DESC_SIZE > size_of_image {
            break;
        }
        let Some(desc) = proxy_safe_read::<ImageImportDescriptor>(base + desc_rva) else {
            break;
        };
        if desc.original_first_thunk == 0 && desc.name == 0 && desc.first_thunk == 0 {
            break;
        }
        if desc.name == 0 || desc.first_thunk == 0 {
            continue;
        }
        let Some(dll_len) = read_pe_cstr_buf(base, desc.name as usize, size_of_image, &mut dll_raw_buf)
        else {
            continue;
        };
        let Some(dll_base) = extract_dll_basename_lower(&dll_raw_buf[..dll_len], &mut dll_lower_buf)
        else {
            continue;
        };
        if dll_base == "dxgi.dll" {
            if !want_core || !hook_dxgi_iat {
                continue;
            }
        } else if !want_ctrl
            && matches!(
                dll_base,
                "api-ms-win-core-file-l1-1-0.dll"
                    | "api-ms-win-core-file-l1-2-0.dll"
                    | "api-ms-win-core-file-l1-2-1.dll"
                    | "api-ms-win-core-file-l1-2-2.dll"
                    | "api-ms-win-core-io-l1-1-0.dll"
                    | "api-ms-win-core-io-l1-1-1.dll"
                    | "api-ms-win-core-handle-l1-1-0.dll"
                    | "xinput1_4.dll"
                    | "xinput9_1_0.dll"
                    | "xinput1_3.dll"
                    | "hid.dll"
                    | "winmm.dll"
                    | "winmmbase.dll"
            )
        {
            continue;
        } else if !want_core
            && matches!(
                dll_base,
                "user32.dll"
                    | "ext-ms-win-ntuser-keyboard-l1-1-0.dll"
                    | "ext-ms-win-ntuser-message-l1-1-0.dll"
                    | "ext-ms-win-ntuser-rawinput-l1-1-0.dll"
                    | "api-ms-win-core-libraryloader-l1-2-0.dll"
                    | "api-ms-win-core-libraryloader-l1-1-0.dll"
                    | "api-ms-win-core-libraryloader-l1-2-1.dll"
            )
        {
            continue;
        } else if !matches!(
            dll_base,
            "user32.dll"
                | "ext-ms-win-ntuser-keyboard-l1-1-0.dll"
                | "ext-ms-win-ntuser-message-l1-1-0.dll"
                | "ext-ms-win-ntuser-rawinput-l1-1-0.dll"
                | "kernel32.dll"
                | "kernelbase.dll"
                | "api-ms-win-core-libraryloader-l1-2-0.dll"
                | "api-ms-win-core-libraryloader-l1-1-0.dll"
                | "api-ms-win-core-libraryloader-l1-2-1.dll"
                | "api-ms-win-core-file-l1-1-0.dll"
                | "api-ms-win-core-file-l1-2-0.dll"
                | "api-ms-win-core-file-l1-2-1.dll"
                | "api-ms-win-core-file-l1-2-2.dll"
                | "api-ms-win-core-io-l1-1-0.dll"
                | "api-ms-win-core-io-l1-1-1.dll"
                | "api-ms-win-core-handle-l1-1-0.dll"
                | "xinput1_4.dll"
                | "xinput9_1_0.dll"
                | "xinput1_3.dll"
                | "hid.dll"
                | "winmm.dll"
                | "winmmbase.dll"
                | "sdl3.dll"
                | "sdl2.dll"
        ) {
            continue;
        }

        let iat_base_rva = desc.first_thunk as usize;
        let ilt_base_rva = desc.original_first_thunk as usize;
        for thunk_idx in 0..8192usize {
            let Some(iat_rva) = iat_base_rva.checked_add(thunk_idx * 8) else {
                break;
            };
            if iat_rva + 8 > size_of_image {
                break;
            }
            let Some(iat_val) = proxy_safe_read::<u64>(base + iat_rva) else {
                break;
            };
            if iat_val == 0 {
                break;
            }

            let target = if ilt_base_rva != 0 {
                let Some(ilt_rva) = ilt_base_rva.checked_add(thunk_idx * 8) else {
                    break;
                };
                if ilt_rva + 8 > size_of_image {
                    break;
                }
                let Some(ilt_val) = proxy_safe_read::<u64>(base + ilt_rva) else {
                    break;
                };
                if ilt_val == 0 {
                    break;
                }
                if (ilt_val & (1u64 << 63)) != 0 {
                    match_iat_by_ordinal(dll_base, (ilt_val & 0xFFFF) as u16)
                } else {
                    let name_rva = (ilt_val as usize).saturating_add(2);
                    read_pe_cstr_buf(base, name_rva, size_of_image, &mut fn_raw_buf)
                        .and_then(|n| std::str::from_utf8(&fn_raw_buf[..n]).ok())
                        .and_then(|fn_name| match_iat_by_name(dll_base, fn_name))
                }
            } else {
                match_iat_by_resolved_addr(dll_base, iat_val as usize)
            };

            if let Some(t) = target {
                let allow = if t.is_file_io_hook() {
                    want_ctrl && allow_file_io
                } else if t.is_controller_or_hid() {
                    want_ctrl
                } else {
                    want_core
                };
                if allow {
                    let (orig_slot, hook_fn, _label) = t.spec();
                    if patch_iat_slot((base + iat_rva) as *mut usize, hook_fn, orig_slot) {
                        hooked_bits |= t.bit();
                    }
                }
            }
        }
    }
    hooked_bits
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes proxy hook tests that mutate global `ORIG_*` slots or `BRIDGE` atomics.
    static TEST_HOOK_LOCK: Mutex<()> = Mutex::new(());

    /// Presses KARMA's default ordered open/close combo (`RB -> RB + D-Pad Down`) and returns
    /// the `feed_gamepad_buttons` result on the trigger frame (`#48`).
    fn test_press_open_combo() -> bool {
        const RB: u32 = 0x0800;
        let _ = karma_dx12::feed_gamepad_buttons(RB, true);
        karma_dx12::feed_gamepad_buttons(karma_dx12::config::PAD_OPEN_COMBO_DEFAULT, true)
    }

    #[test]
    fn base_scan_backoff_schedule_ramps_cleanly() {
        assert_eq!(base_scan_backoff_duration(0), Duration::from_millis(500));
        assert_eq!(base_scan_backoff_duration(9), Duration::from_millis(500));
        assert_eq!(base_scan_backoff_duration(10), Duration::from_secs(2));
        assert_eq!(base_scan_backoff_duration(34), Duration::from_secs(2));
        assert_eq!(base_scan_backoff_duration(35), Duration::from_secs(2));
        assert_eq!(base_scan_backoff_duration(500), Duration::from_secs(2));
    }

    #[test]
    fn raw_input_and_xinput_struct_layouts_match_win64_abi() {
        assert_eq!(std::mem::size_of::<RawInputHeader>(), 24);
        assert_eq!(std::mem::size_of::<RawMouse>(), 24);
        assert_eq!(std::mem::size_of::<RawInputMousePacket>(), 48);
        assert_eq!(std::mem::size_of::<RawKeyboard>(), 16);
        assert_eq!(std::mem::size_of::<RawInputKeyboardPacket>(), 40);
        assert_eq!(std::mem::size_of::<XInputGamepad>(), 12);
        assert_eq!(std::mem::size_of::<XInputState>(), 16);
        assert_eq!(std::mem::size_of::<ImageImportDescriptor>(), 20);
        assert_eq!(std::mem::size_of::<HidDAttributes>(), 12);
        assert_eq!(std::mem::size_of::<WinOverlapped>(), 32);
        assert_eq!(IatHookTarget::CloseHandle.bit(), 1u64 << 31);
    }

    #[test]
    fn iat_matcher_maps_exact_dll_names_and_ordinals() {
        assert!(matches!(
            match_iat_by_name("user32.dll", "GetAsyncKeyState"),
            Some(IatHookTarget::GetAsyncKeyState)
        ));
        assert!(matches!(
            match_iat_by_name("user32.dll", "GetKeyState"),
            Some(IatHookTarget::GetKeyState)
        ));
        assert!(matches!(
            match_iat_by_name("user32.dll", "GetKeyboardState"),
            Some(IatHookTarget::GetKeyboardState)
        ));
        assert!(matches!(
            match_iat_by_name("user32.dll", "GetRawInputData"),
            Some(IatHookTarget::GetRawInputData)
        ));
        assert!(matches!(
            match_iat_by_name("user32.dll", "GetRawInputBuffer"),
            Some(IatHookTarget::GetRawInputBuffer)
        ));
        assert!(matches!(
            match_iat_by_name("user32.dll", "GetMessageW"),
            Some(IatHookTarget::GetMessageW)
        ));
        assert!(matches!(
            match_iat_by_name("user32.dll", "GetMessageA"),
            Some(IatHookTarget::GetMessageA)
        ));
        assert!(matches!(
            match_iat_by_name("ext-ms-win-ntuser-keyboard-l1-1-0.dll", "GetAsyncKeyState"),
            Some(IatHookTarget::GetAsyncKeyState)
        ));
        assert!(match_iat_by_name("user32.dll", "SetWindowTextW").is_none());

        assert!(matches!(
            match_iat_by_name("kernel32.dll", "GetProcAddress"),
            Some(IatHookTarget::GetProcAddress)
        ));
        assert!(matches!(
            match_iat_by_name("api-ms-win-core-libraryloader-l1-2-0.dll", "GetProcAddress"),
            Some(IatHookTarget::GetProcAddress)
        ));
        assert!(matches!(
            match_iat_by_name("hid.dll", "HidD_GetAttributes"),
            Some(IatHookTarget::HidDGetAttributes)
        ));
        assert!(matches!(
            match_iat_by_name("kernel32.dll", "CreateFileW"),
            Some(IatHookTarget::CreateFileW)
        ));
        assert!(matches!(
            match_iat_by_name("api-ms-win-core-file-l1-1-0.dll", "CreateFileW"),
            Some(IatHookTarget::CreateFileW)
        ));
        assert!(matches!(
            match_iat_by_name("api-ms-win-core-file-l1-2-0.dll", "ReadFile"),
            Some(IatHookTarget::ReadFile)
        ));
        assert!(matches!(
            match_iat_by_name("api-ms-win-core-io-l1-1-0.dll", "GetOverlappedResult"),
            Some(IatHookTarget::GetOverlappedResult)
        ));
        assert!(matches!(
            match_iat_by_name("api-ms-win-core-io-l1-1-1.dll", "GetOverlappedResultEx"),
            Some(IatHookTarget::GetOverlappedResultEx)
        ));
        assert!(matches!(
            match_iat_by_name("api-ms-win-core-handle-l1-1-0.dll", "CloseHandle"),
            Some(IatHookTarget::CloseHandle)
        ));
        assert!(match_iat_by_name("kernel32.dll", "LoadLibraryW").is_none());

        assert!(matches!(
            match_iat_by_name("sdl3.dll", "SDL_GetGamepadButton"),
            Some(IatHookTarget::Sdl3GetGamepadButton)
        ));
        assert!(matches!(
            match_iat_by_name("sdl3.dll", "SDL_PollEvent"),
            Some(IatHookTarget::Sdl3PollEvent)
        ));
        assert!(matches!(
            match_iat_by_name("sdl3.dll", "SDL_PeepEvents"),
            Some(IatHookTarget::Sdl3PeepEvents)
        ));
        assert!(matches!(
            match_iat_by_name("sdl3.dll", "SDL_GetKeyboardState"),
            Some(IatHookTarget::SdlGetKeyboardState)
        ));
        assert!(matches!(
            match_iat_by_name("sdl2.dll", "SDL_GameControllerGetButton"),
            Some(IatHookTarget::Sdl2GetGamepadButton)
        ));
        assert!(matches!(
            match_iat_by_name("sdl2.dll", "SDL_PollEvent"),
            Some(IatHookTarget::Sdl2PollEvent)
        ));
        assert!(matches!(
            match_iat_by_name("sdl2.dll", "SDL_PeepEvents"),
            Some(IatHookTarget::Sdl2PeepEvents)
        ));
        assert!(matches!(
            match_iat_by_name("sdl2.dll", "SDL_GetKeyboardState"),
            Some(IatHookTarget::SdlGetKeyboardState)
        ));

        assert!(matches!(
            match_iat_by_name("xinput1_4.dll", "XInputGetState"),
            Some(IatHookTarget::XInput14)
        ));
        assert!(matches!(
            match_iat_by_ordinal("xinput1_4.dll", 2),
            Some(IatHookTarget::XInput14)
        ));
        assert!(matches!(
            match_iat_by_ordinal("xinput1_4.dll", 100),
            Some(IatHookTarget::XInput14Ex)
        ));
        // Critical safety check: ordinal #2 on xinput9_1_0.dll is XInputGetCapabilities, NOT XInputGetState (#4)!
        assert!(match_iat_by_ordinal("xinput9_1_0.dll", 2).is_none());
        assert!(matches!(
            match_iat_by_ordinal("xinput9_1_0.dll", 4),
            Some(IatHookTarget::XInput910)
        ));
        assert!(matches!(
            match_iat_by_ordinal("xinput1_3.dll", 2),
            Some(IatHookTarget::XInput13)
        ));
    }

    #[test]
    fn hooks_suppress_only_arrows_dpad_and_open_key_while_open() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe extern "system" fn mock_get_async(vk: i32) -> i16 {
            let _ = vk;
            -32768i16 // 0x8000 (key held)
        }
        unsafe extern "system" fn mock_get_kbd_state(buf: *mut u8) -> i32 {
            if !buf.is_null() {
                unsafe { std::ptr::write_bytes(buf, 0x80, 256) };
            }
            1
        }
        unsafe extern "system" fn mock_get_raw_input(
            h_raw: *mut c_void,
            ui_cmd: u32,
            p_data: *mut c_void,
            pcb_size: *mut u32,
            cb_hdr: u32,
        ) -> u32 {
            let _ = (ui_cmd, cb_hdr);
            let sz = std::mem::size_of::<RawInputKeyboardPacket>() as u32;
            if p_data.is_null() {
                if !pcb_size.is_null() {
                    unsafe { *pcb_size = sz };
                }
                return 0;
            }
            let vk = (h_raw as usize & 0xFFFF) as u16;
            let dw_type = ((h_raw as usize >> 16) & 0xFFFF) as u32;
            let pkt = unsafe { &mut *(p_data as *mut RawInputKeyboardPacket) };
            pkt.header = RawInputHeader {
                dw_type,
                dw_size: sz,
                h_device: std::ptr::null_mut(),
                w_param: 0,
            };
            pkt.keyboard = RawKeyboard {
                make_code: 0x48,
                flags: 0,
                reserved: 0,
                vkey: vk,
                message: WM_KEYDOWN,
                extra_information: 0x1234,
            };
            sz
        }
        unsafe extern "system" fn mock_xinput(idx: u32, p_state: *mut XInputState) -> u32 {
            if p_state.is_null() {
                return 1167;
            }
            unsafe {
                (*p_state) = XInputState {
                    dw_packet_number: 7,
                    gamepad: XInputGamepad {
                        w_buttons: idx as u16,
                        b_left_trigger: 200,
                        b_right_trigger: 150,
                        s_thumb_lx: 12345,
                        s_thumb_ly: -23456,
                        s_thumb_rx: 4321,
                        s_thumb_ry: -8765,
                    },
                };
            }
            0
        }

        let tmp = std::env::temp_dir().join("karma_proxy_unit_test_stuff");
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        let prev_block = karma_dx12::block_all_game_input_while_open();

        ORIG_GET_ASYNC_KEY_STATE.store(mock_get_async as *const () as usize, Ordering::Release);
        ORIG_GET_KEY_STATE.store(mock_get_async as *const () as usize, Ordering::Release);
        ORIG_GET_KEYBOARD_STATE.store(mock_get_kbd_state as *const () as usize, Ordering::Release);
        ORIG_GET_RAW_INPUT_DATA.store(mock_get_raw_input as *const () as usize, Ordering::Release);
        ORIG_XINPUT_1_4.store(mock_xinput as *const () as usize, Ordering::Release);

        // Open menu via controller toggle chord, then release.
        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());

        let open_vk = karma_dx12::open_key_vk() as i32;
        // 0. Default-ON mode (`block_all_game_input_while_open = true`) blocks WASD, mouse & sticks
        //    for the game while STILL allowing menu nav + F7 + RB+Left toggle!
        karma_dx12::set_block_all_game_input_while_open(true);
        assert!(karma_dx12::blocks_game_all_analog_and_mouse());
        for vk in [0x01, 0x02, 0x57, 0x41, 0x53, 0x44, 0x26, open_vk] {
            assert_eq!(unsafe { hook_get_async_key_state(vk) }, 0);
            assert_eq!(unsafe { hook_get_key_state(vk) }, 0);
        }
        let mut xst_def = XInputState {
            dw_packet_number: 0,
            gamepad: XInputGamepad {
                w_buttons: 0,
                b_left_trigger: 0,
                b_right_trigger: 0,
                s_thumb_lx: 0,
                s_thumb_ly: 0,
                s_thumb_rx: 0,
                s_thumb_ry: 0,
            },
        };
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0xFFFF, &mut xst_def) }, 0);
        assert_eq!(xst_def.gamepad.w_buttons, 0);
        assert_eq!(xst_def.gamepad.b_left_trigger, 0);
        assert_eq!(xst_def.gamepad.b_right_trigger, 0);
        assert_eq!(xst_def.gamepad.s_thumb_lx, 0);
        assert_eq!(xst_def.gamepad.s_thumb_ry, 0);
        // Menu still closes and re-opens cleanly via RB + D-Pad Left while block_all = true!
        assert!(!test_press_open_combo());
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(!karma_dx12::is_open());
        assert!(test_press_open_combo());
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(karma_dx12::is_open());

        // 1. Optional OFF mode (`block_all_game_input_while_open = false`): block ONLY arrows + open_vk.
        karma_dx12::set_block_all_game_input_while_open(false);
        for vk in [0x25, 0x26, 0x27, 0x28, open_vk] {
            assert_eq!(unsafe { hook_get_async_key_state(vk) }, 0);
            assert_eq!(unsafe { hook_get_key_state(vk) }, 0);
        }
        for vk in [0x57, 0x41, 0x53, 0x44, 0x0D, 0x08, 0x20, 0x1B, 0x68] {
            assert_eq!(unsafe { hook_get_async_key_state(vk) }, -32768);
            assert_eq!(unsafe { hook_get_key_state(vk) }, -32768);
        }

        // 2. GetKeyboardState: zeroes ONLY arrows + open_vk.
        let mut ks = [0u8; 256];
        assert_eq!(unsafe { hook_get_keyboard_state(ks.as_mut_ptr()) }, 1);
        for vk in [0x25usize, 0x26, 0x27, 0x28, open_vk as usize] {
            assert_eq!(ks[vk], 0);
        }
        for vk in [0x57usize, 0x41, 0x53, 0x44, 0x0D, 0x08, 0x20, 0x1B] {
            assert_eq!(ks[vk], 0x80);
        }

        // 3. GetRawInputData: size query untouched, VK_UP neutralized, W & mouse untouched.
        let mut qsz = 0u32;
        let hdr_sz = std::mem::size_of::<RawInputHeader>() as u32;
        assert_eq!(
            unsafe {
                hook_get_raw_input_data(
                    std::ptr::null_mut(),
                    RID_INPUT,
                    std::ptr::null_mut(),
                    &mut qsz,
                    hdr_sz,
                )
            },
            0
        );
        assert_eq!(qsz, std::mem::size_of::<RawInputKeyboardPacket>() as u32);

        let mut pkt = RawInputKeyboardPacket {
            header: RawInputHeader {
                dw_type: 0,
                dw_size: 0,
                h_device: std::ptr::null_mut(),
                w_param: 0,
            },
            keyboard: RawKeyboard {
                make_code: 0,
                flags: 0,
                reserved: 0,
                vkey: 0,
                message: 0,
                extra_information: 0,
            },
        };
        let mut psz = qsz;
        let h_up = ((RIM_TYPEKEYBOARD as usize) << 16) | 0x26;
        let n = unsafe {
            hook_get_raw_input_data(
                h_up as *mut c_void,
                RID_INPUT,
                (&mut pkt as *mut RawInputKeyboardPacket).cast(),
                &mut psz,
                hdr_sz,
            )
        };
        assert_eq!(n, qsz);
        assert_eq!(pkt.keyboard.vkey, 0);
        assert_eq!(pkt.keyboard.make_code, 0);
        assert_eq!(pkt.keyboard.message, 0);

        let h_w = ((RIM_TYPEKEYBOARD as usize) << 16) | 0x57;
        let _ = unsafe {
            hook_get_raw_input_data(
                h_w as *mut c_void,
                RID_INPUT,
                (&mut pkt as *mut RawInputKeyboardPacket).cast(),
                &mut psz,
                hdr_sz,
            )
        };
        assert_eq!(pkt.keyboard.vkey, 0x57);
        assert_eq!(pkt.keyboard.message, WM_KEYDOWN);

        // 4. XInputGetState: while open, clears D-Pad + A + B (0x300F); preserves X/Y/RB/sticks/triggers!
        let mut xst = XInputState {
            dw_packet_number: 0,
            gamepad: XInputGamepad {
                w_buttons: 0,
                b_left_trigger: 0,
                b_right_trigger: 0,
                s_thumb_lx: 0,
                s_thumb_ly: 0,
                s_thumb_rx: 0,
                s_thumb_ry: 0,
            },
        };
        let btns_all: u32 = 0x1000 | 0x2000 | 0x4000 | 0x8000 | 0x0200 | 0x000F; // A + B + X + Y + RB + all 4 D-Pad
        assert_eq!(unsafe { hook_xinput_get_state_1_4(btns_all, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, 0xC200); // X + Y + RB intact, D-Pad + A + B masked!
        assert_eq!(xst.gamepad.b_left_trigger, 200);
        assert_eq!(xst.gamepad.b_right_trigger, 150);
        assert_eq!(xst.gamepad.s_thumb_lx, 12345);
        assert_eq!(xst.gamepad.s_thumb_ly, -23456);

        // 5. While text prompt is active, ENTIRE keyboard (0x08..=0xFE) + WM_CHAR are blocked across ALL hooks!
        karma_dx12::menu::BRIDGE
            .text_prompt_active
            .store(true, Ordering::Release);
        assert!(karma_dx12::blocks_game_char());
        for vk in [0x57, 0x41, 0x53, 0x44, 0x0D, 0x08, 0x20, 0x1B, 0x26] {
            assert_eq!(unsafe { hook_get_async_key_state(vk) }, 0);
            assert_eq!(unsafe { hook_get_key_state(vk) }, 0);
        }
        let mut ks_prompt = [0u8; 256];
        assert_eq!(unsafe { hook_get_keyboard_state(ks_prompt.as_mut_ptr()) }, 1);
        for vk in 0x08usize..=0xFEusize {
            assert_eq!(ks_prompt[vk], 0, "expected vk {vk:#x} zeroed during text_prompt");
        }
        assert_eq!(ks_prompt[0x01], 0x80, "mouse button must remain untouched during text_prompt");
        let _ = unsafe {
            hook_get_raw_input_data(
                h_w as *mut c_void,
                RID_INPUT,
                (&mut pkt as *mut RawInputKeyboardPacket).cast(),
                &mut psz,
                hdr_sz,
            )
        };
        assert_eq!(pkt.keyboard.vkey, 0);
        assert_eq!(pkt.keyboard.message, 0);
        karma_dx12::menu::BRIDGE
            .text_prompt_active
            .store(false, Ordering::Release);
        assert!(!karma_dx12::blocks_game_char());

        // Close menu cleanly, verify release clears latch and closed D-Pad passes EXCEPT default RB + D-Pad Down chord!
        assert!(!test_press_open_combo());
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(!karma_dx12::is_open());
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0x0000, &mut xst) }, 0);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0x0001, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, 0x0001); // D-Pad Up untouched while closed!
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0x0204, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, 0x0204); // RB + D-Pad Left passes untouched (in-car radio)!
        // Ordered slot-0 `RB (0x0200) -> RB + D-Pad Down (0x0202)` strips ONLY D-Pad Down (`#48`)!
        static MOCK_SLOT0_BTN: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_xinput_slot0(idx: u32, p_state: *mut XInputState) -> u32 {
            if !p_state.is_null() && idx == 0 {
                unsafe {
                    (*p_state).gamepad.w_buttons = MOCK_SLOT0_BTN.load(Ordering::Relaxed) as u16;
                }
            }
            0
        }
        ORIG_XINPUT_1_4.store(mock_xinput_slot0 as *const () as usize, Ordering::Release);
        MOCK_SLOT0_BTN.store(0x0200, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, 0x0200);
        MOCK_SLOT0_BTN.store(0x0202, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, 0x0200); // RB + D-Pad Down ordered chord strips ONLY D-Pad Down!
        MOCK_SLOT0_BTN.store(0, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);

        karma_dx12::set_block_all_game_input_while_open(prev_block);
        ORIG_GET_ASYNC_KEY_STATE.store(0, Ordering::Release);
        ORIG_GET_KEY_STATE.store(0, Ordering::Release);
        ORIG_GET_KEYBOARD_STATE.store(0, Ordering::Release);
        ORIG_GET_RAW_INPUT_DATA.store(0, Ordering::Release);
        ORIG_XINPUT_1_4.store(0, Ordering::Release);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn hooks_suppress_controller_capture_during_text_prompt_and_rebind() {
        use std::sync::atomic::AtomicU16;
        use std::time::Duration;

        static MOCK_PAD_BUTTONS: AtomicU16 = AtomicU16::new(0);
        unsafe extern "system" fn mock_xinput_atomic(idx: u32, p_state: *mut XInputState) -> u32 {
            if p_state.is_null() || idx >= 4 {
                return 1167;
            }
            unsafe {
                (*p_state) = XInputState {
                    dw_packet_number: 11,
                    gamepad: XInputGamepad {
                        w_buttons: MOCK_PAD_BUTTONS.load(Ordering::Relaxed),
                        b_left_trigger: 180,
                        b_right_trigger: 90,
                        s_thumb_lx: 9876,
                        s_thumb_ly: -5432,
                        s_thumb_rx: 2222,
                        s_thumb_ry: -3333,
                    },
                };
            }
            0
        }

        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "karma_proxy_pad_capture_test_stuff_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        let prev_block = karma_dx12::block_all_game_input_while_open();
        karma_dx12::set_block_all_game_input_while_open(false);
        ORIG_XINPUT_1_4.store(mock_xinput_atomic as *const () as usize, Ordering::Release);

        const ALL_CAPTURED: u16 = karma_dx12::XINPUT_CAPTURE_BUTTONS_MASK; // 0xF33F
        const L3_R3: u16 = 0x00C0;

        // Ensure menu is open in normal navigation mode.
        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());

        let mut xst = XInputState {
            dw_packet_number: 0,
            gamepad: XInputGamepad {
                w_buttons: 0,
                b_left_trigger: 0,
                b_right_trigger: 0,
                s_thumb_lx: 0,
                s_thumb_ly: 0,
                s_thumb_rx: 0,
                s_thumb_ry: 0,
            },
        };

        // 1. Normal open-menu mode: mask D-Pad + A + B (0x300F); X/Y/LB/RB/Start/Back/L3/R3 pass!
        MOCK_PAD_BUTTONS.store(ALL_CAPTURED | L3_R3, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(
            xst.gamepad.w_buttons,
            (ALL_CAPTURED | L3_R3) & !karma_dx12::XINPUT_MENU_NAV_MASK
        );
        assert_eq!(xst.gamepad.b_left_trigger, 180);
        assert_eq!(xst.gamepad.s_thumb_lx, 9876);

        // 2. text_prompt active: mask ALL D-Pad + A/B/X/Y/LB/RB/Start/Back (0xF33F), keep L3/R3 + analog!
        karma_dx12::menu::BRIDGE
            .text_prompt_active
            .store(true, Ordering::Release);
        MOCK_PAD_BUTTONS.store(ALL_CAPTURED | L3_R3, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, L3_R3);
        assert_eq!(xst.gamepad.b_left_trigger, 180);
        assert_eq!(xst.gamepad.b_right_trigger, 90);
        assert_eq!(xst.gamepad.s_thumb_lx, 9876);
        assert_eq!(xst.gamepad.s_thumb_ly, -5432);
        // Toggle chord must NOT close the menu behind an open text_prompt!
        assert!(test_press_open_combo());
        assert!(karma_dx12::is_open());

        // 3. Exit text_prompt while holding X (0x4000): grace window suppresses 0xF33F, then per-button latch holds X!
        MOCK_PAD_BUTTONS.store(0x4000, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, 0);
        karma_dx12::menu::BRIDGE
            .text_prompt_active
            .store(false, Ordering::Release);
        // Immediately on exit (inside 50 ms grace): all 0xF33F remain suppressed.
        MOCK_PAD_BUTTONS.store(ALL_CAPTURED | L3_R3, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, L3_R3);
        // Hold ONLY X (0x4000) across the end of the 50 ms grace window.
        MOCK_PAD_BUTTONS.store(0x4000, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        std::thread::sleep(Duration::from_millis(65));
        // X stays suppressed while still held, whereas freshly pressed Y (0x8000) passes!
        MOCK_PAD_BUTTONS.store(0x4000 | 0x8000 | 0x0001, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, 0x8000);
        // Release X -> release latch clears immediately, returning to normal D-Pad+A+B open mode!
        MOCK_PAD_BUTTONS.store(0x0000, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(!karma_dx12::blocks_game_pad_capture());
        MOCK_PAD_BUTTONS.store(ALL_CAPTURED, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, ALL_CAPTURED & !karma_dx12::XINPUT_MENU_NAV_MASK);

        // 4. awaiting_rebind active: mask ALL 0xF33F + suppress toggle chord + release latch on exit!
        karma_dx12::menu::BRIDGE
            .awaiting_rebind
            .store(true, Ordering::Release);
        MOCK_PAD_BUTTONS.store(ALL_CAPTURED | L3_R3, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, L3_R3);
        assert!(test_press_open_combo());
        assert!(karma_dx12::is_open());

        karma_dx12::menu::BRIDGE
            .awaiting_rebind
            .store(false, Ordering::Release);
        MOCK_PAD_BUTTONS.store(ALL_CAPTURED, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, 0);
        MOCK_PAD_BUTTONS.store(0x0000, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        std::thread::sleep(Duration::from_millis(65));
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(!karma_dx12::blocks_game_pad_capture());

        // Close menu cleanly and restore static hook slots.
        assert!(!test_press_open_combo());
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(!karma_dx12::is_open());
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        ORIG_XINPUT_1_4.store(0, Ordering::Release);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn hid_iat_hooks_mask_dpad_hatswitch_when_open_and_buttons_only_in_modal() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(matches!(
            match_iat_by_name("hid.dll", "HidP_GetUsageValue"),
            Some(IatHookTarget::HidPGetUsageValue)
        ));
        assert!(matches!(
            match_iat_by_name("hid.dll", "HidP_GetUsages"),
            Some(IatHookTarget::HidPGetUsages)
        ));

        unsafe extern "system" fn mock_hid_val(
            _rt: u32,
            _up: u16,
            _lc: u16,
            _u: u16,
            val: *mut u32,
            _ppd: *mut c_void,
            _rep: *mut u8,
            _len: u32,
        ) -> i32 {
            if !val.is_null() {
                unsafe { *val = 6 }; // West (D-Pad Left)
            }
            HIDP_STATUS_SUCCESS
        }
        unsafe extern "system" fn mock_hid_usages(
            _rt: u32,
            _up: u16,
            _lc: u16,
            list: *mut u16,
            len: *mut u32,
            _ppd: *mut c_void,
            _rep: *mut u8,
            _rlen: u32,
        ) -> i32 {
            if !list.is_null() && !len.is_null() && unsafe { *len } >= 2 {
                unsafe {
                    *list = 2; // Cross
                    *list.add(1) = 6; // R1
                    *len = 2;
                }
            }
            HIDP_STATUS_SUCCESS
        }

        let tmp = std::env::temp_dir().join(format!("karma_proxy_hid_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        let prev_block = karma_dx12::block_all_game_input_while_open();
        karma_dx12::set_block_all_game_input_while_open(false);
        ORIG_HIDP_GET_USAGE_VALUE.store(mock_hid_val as *const () as usize, Ordering::Release);
        ORIG_HIDP_GET_USAGES.store(mock_hid_usages as *const () as usize, Ordering::Release);

        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }

        // Closed: Hat Switch (0x01/0x39) and Buttons (0x09) pass through untouched!
        let mut val = 0u32;
        assert_eq!(
            unsafe {
                hook_hidp_get_usage_value(0, 0x01, 0, 0x39, &mut val, std::ptr::null_mut(), std::ptr::null_mut(), 0)
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(val, 6);
        let mut btns = [0u16; 8];
        let mut blen = 8u32;
        assert_eq!(
            unsafe {
                hook_hidp_get_usages(0, 0x09, 0, btns.as_mut_ptr(), &mut blen, std::ptr::null_mut(), std::ptr::null_mut(), 0)
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(blen, 2);

        // Open normal nav: Hat Switch (D-Pad) masked to 8 (neutral); Left Stick X (0x30) & Buttons (0x09) untouched!
        assert!(test_press_open_combo());
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(karma_dx12::is_open());

        assert_eq!(
            unsafe {
                hook_hidp_get_usage_value(0, 0x01, 0, 0x39, &mut val, std::ptr::null_mut(), std::ptr::null_mut(), 0)
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(val, HID_HATSWITCH_NEUTRAL);
        assert_eq!(
            unsafe {
                hook_hidp_get_usage_value(0, 0x01, 0, 0x30, &mut val, std::ptr::null_mut(), std::ptr::null_mut(), 0)
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(val, 6, "stick axis must NOT be masked");
        // Non-PlayStation generic HID: non-modal button page stays intact (avoid mis-mapping).
        let prev_pad_kind = karma_dx12::menu::BRIDGE
            .pad_kind
            .swap(karma_dx12::PAD_KIND_XBOX, Ordering::Relaxed);
        blen = 8;
        assert_eq!(
            unsafe {
                hook_hidp_get_usages(0, 0x09, 0, btns.as_mut_ptr(), &mut blen, std::ptr::null_mut(), std::ptr::null_mut(), 0)
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(blen, 2, "generic HID face buttons stay untouched in normal menu nav");

        // PlayStation DualSense/DS4 active: Cross (2) & Circle (3) are stripped while R1 (6) stays intact!
        karma_dx12::menu::BRIDGE
            .pad_kind
            .store(karma_dx12::PAD_KIND_PLAYSTATION, Ordering::Relaxed);
        blen = 8;
        assert_eq!(
            unsafe {
                hook_hidp_get_usages(0, 0x09, 0, btns.as_mut_ptr(), &mut blen, std::ptr::null_mut(), std::ptr::null_mut(), 0)
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(blen, 1, "DualSense Cross(2) must be stripped while open");
        assert_eq!(btns[0], 6, "DualSense R1(6) must remain untouched");
        karma_dx12::menu::BRIDGE
            .pad_kind
            .store(prev_pad_kind, Ordering::Relaxed);

        // Modal text_prompt active: Button Page (0x09) zeroed (`blen == 0`)!
        karma_dx12::menu::BRIDGE
            .text_prompt_active
            .store(true, Ordering::Release);
        blen = 8;
        assert_eq!(
            unsafe {
                hook_hidp_get_usages(0, 0x09, 0, btns.as_mut_ptr(), &mut blen, std::ptr::null_mut(), std::ptr::null_mut(), 0)
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(blen, 0);
        karma_dx12::menu::BRIDGE
            .text_prompt_active
            .store(false, Ordering::Release);

        // Cleanup
        let _ = test_press_open_combo();
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        ORIG_HIDP_GET_USAGE_VALUE.store(0, Ordering::Release);
        ORIG_HIDP_GET_USAGES.store(0, Ordering::Release);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sony_dualsense_and_ds4_raw_hid_reports_parse_usb_and_bluetooth() {
        assert_eq!(std::mem::size_of::<RawHidHeader>(), 32);
        assert_eq!(std::mem::size_of::<RidDeviceInfo>(), 32);

        // 1. DualSense USB (Report ID 0x01, 64B): R1 (b9=0x02) + D-Pad Left (b8 low=6) + Cross (b8=0x20)
        let mut ds_usb = [0u8; 64];
        ds_usb[0] = 0x01;
        ds_usb[1] = 128;
        ds_usb[2] = 128;
        ds_usb[5] = 0;
        ds_usb[6] = 255; // R2 full
        ds_usb[8] = 0x20 | 6; // Cross + West (D-Pad Left)
        ds_usb[9] = 0x02; // R1
        let p = parse_sony_hid_report(SonyHidKind::DualSense, &ds_usb).expect("DualSense USB");
        assert_eq!(p.mask, 0x0800 | 0x0100 | 0x0004);
        assert_eq!((p.lt, p.rt, p.b0_i, p.b1_i), (0, 255, 8, 9));

        // 2. DualSense Bluetooth Short Mode (Report ID 0x01, 10B): R1 + D-Pad Left + Circle
        let mut ds_bt10 = [0u8; 10];
        ds_bt10[0] = 0x01;
        ds_bt10[1] = 128;
        ds_bt10[2] = 128;
        ds_bt10[5] = 0x40 | 6; // Circle + West (D-Pad Left)
        ds_bt10[6] = 0x02; // R1
        let p = parse_sony_hid_report(SonyHidKind::DualSense, &ds_bt10).expect("DualSense BT 10B");
        assert_eq!(p.mask, 0x0800 | 0x0100 | 0x0008);
        assert_eq!((p.b0_i, p.b1_i), (5, 6));

        // 3. DualSense Bluetooth Extended Mode (Report ID 0x31, 78B): R1 + D-Pad Left + Right Stick/LX
        let mut ds_bt78 = [0u8; 78];
        ds_bt78[0] = 0x31;
        ds_bt78[1] = 0x02;
        ds_bt78[2] = 255; // Left stick full right
        ds_bt78[3] = 128;
        ds_bt78[9] = 6; // D-Pad Left
        ds_bt78[10] = 0x02; // R1
        let p = parse_sony_hid_report(SonyHidKind::DualSense, &ds_bt78).expect("DualSense BT 78B");
        assert_eq!(p.mask, 0x0800 | 0x0100);
        assert!(p.lx > 0.9);
        assert_eq!((p.b0_i, p.b1_i), (9, 10));

        // 4. DualShock 4 USB (0x01) and Bluetooth (0x11)
        let mut ds4_usb = [0u8; 64];
        ds4_usb[0] = 0x01;
        ds4_usb[1] = 128;
        ds4_usb[2] = 128;
        ds4_usb[5] = 0x20 | 0; // Cross + D-Pad Up
        ds4_usb[6] = 0x01; // L1
        let p = parse_sony_hid_report(SonyHidKind::DualShock4, &ds4_usb).expect("DS4 USB");
        assert_eq!(p.mask, 0x0004 | 0x0040 | 0x0400);

        let mut ds4_bt = [0u8; 78];
        ds4_bt[0] = 0x11;
        ds4_bt[3] = 128;
        ds4_bt[4] = 128;
        ds4_bt[7] = 6; // D-Pad Left
        ds4_bt[8] = 0x02; // R1
        let p = parse_sony_hid_report(SonyHidKind::DualShock4, &ds4_bt).expect("DS4 BT");
        assert_eq!(p.mask, 0x0800 | 0x0100);
    }

    #[test]
    fn sdl3_and_sdl2_gamepad_keyboard_and_event_hooks_suppress_nav_and_prevent_stuck_keys() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("karma_proxy_sdl_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        let prev_block = karma_dx12::block_all_game_input_while_open();
        karma_dx12::set_block_all_game_input_while_open(false);

        static MOCK_SDL_BTN_MASK: AtomicU32 = AtomicU32::new(0);
        static MOCK_SDL_KBD: Mutex<[u8; 512]> = Mutex::new([0u8; 512]);
        static MOCK_SDL3_QUEUE: Mutex<Vec<[u8; SDL3_EVENT_STRIDE]>> = Mutex::new(Vec::new());
        static MOCK_SDL2_QUEUE: Mutex<Vec<[u8; SDL2_EVENT_STRIDE]>> = Mutex::new(Vec::new());

        unsafe extern "C" fn mock_sdl_get_btn(_pad: *mut c_void, btn: i32) -> u8 {
            if (0..32).contains(&btn) && (MOCK_SDL_BTN_MASK.load(Ordering::Relaxed) & (1u32 << btn)) != 0
            {
                1
            } else {
                0
            }
        }
        unsafe extern "C" fn mock_sdl_get_kbd(numkeys: *mut i32) -> *const u8 {
            if !numkeys.is_null() {
                unsafe { *numkeys = 512 };
            }
            // Return pointer to a static copy updated from MOCK_SDL_KBD under TEST_HOOK_LOCK.
            static mut KBD_SNAPSHOT: [u8; 512] = [0u8; 512];
            if let Ok(g) = MOCK_SDL_KBD.lock() {
                unsafe {
                    KBD_SNAPSHOT = *g;
                }
            }
            std::ptr::addr_of!(KBD_SNAPSHOT).cast()
        }
        unsafe extern "C" fn mock_sdl3_poll(ev: *mut c_void) -> i32 {
            let mut q = MOCK_SDL3_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            if q.is_empty() {
                // Intentionally set upper junk byte to prove SDL3 `bool` (low byte) check works!
                return 0x0000_7F00;
            }
            if ev.is_null() {
                return 1;
            }
            let item = q.remove(0);
            unsafe {
                std::ptr::copy_nonoverlapping(item.as_ptr(), ev as *mut u8, SDL3_EVENT_STRIDE);
            }
            1
        }
        unsafe extern "C" fn mock_sdl3_peep(
            events: *mut c_void,
            numevents: i32,
            action: i32,
            _min: u32,
            _max: u32,
        ) -> i32 {
            if events.is_null() || numevents <= 0 || !matches!(action, SDL_PEEKEVENT | SDL_GETEVENT)
            {
                return 0;
            }
            let mut q = MOCK_SDL3_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            let take = (numevents as usize).min(q.len());
            for i in 0..take {
                let item = if action == SDL_GETEVENT { q.remove(0) } else { q[i] };
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        item.as_ptr(),
                        (events as *mut u8).add(i * SDL3_EVENT_STRIDE),
                        SDL3_EVENT_STRIDE,
                    );
                }
            }
            take as i32
        }
        unsafe extern "C" fn mock_sdl2_peep(
            events: *mut c_void,
            numevents: i32,
            action: i32,
            _min: u32,
            _max: u32,
        ) -> i32 {
            if events.is_null() || numevents <= 0 || !matches!(action, SDL_PEEKEVENT | SDL_GETEVENT)
            {
                return 0;
            }
            let mut q = MOCK_SDL2_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            let take = (numevents as usize).min(q.len());
            for i in 0..take {
                let item = if action == SDL_GETEVENT { q.remove(0) } else { q[i] };
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        item.as_ptr(),
                        (events as *mut u8).add(i * SDL2_EVENT_STRIDE),
                        SDL2_EVENT_STRIDE,
                    );
                }
            }
            take as i32
        }

        let make_sdl3_key = |ev_type: u32, scancode: u32| -> [u8; SDL3_EVENT_STRIDE] {
            let mut b = [0u8; SDL3_EVENT_STRIDE];
            b[0..4].copy_from_slice(&ev_type.to_le_bytes());
            b[24..28].copy_from_slice(&scancode.to_le_bytes());
            b
        };
        let make_sdl3_pad = |ev_type: u32, btn: u8| -> [u8; SDL3_EVENT_STRIDE] {
            let mut b = [0u8; SDL3_EVENT_STRIDE];
            b[0..4].copy_from_slice(&ev_type.to_le_bytes());
            b[20] = btn;
            b
        };
        let make_sdl2_key = |ev_type: u32, scancode: u32| -> [u8; SDL2_EVENT_STRIDE] {
            let mut b = [0u8; SDL2_EVENT_STRIDE];
            b[0..4].copy_from_slice(&ev_type.to_le_bytes());
            b[16..20].copy_from_slice(&scancode.to_le_bytes());
            b
        };
        let make_sdl2_pad = |ev_type: u32, btn: u8| -> [u8; SDL2_EVENT_STRIDE] {
            let mut b = [0u8; SDL2_EVENT_STRIDE];
            b[0..4].copy_from_slice(&ev_type.to_le_bytes());
            b[12] = btn;
            b
        };

        ORIG_SDL3_GET_GAMEPAD_BUTTON.store(mock_sdl_get_btn as *const () as usize, Ordering::Release);
        ORIG_SDL_GET_KEYBOARD_STATE.store(mock_sdl_get_kbd as *const () as usize, Ordering::Release);
        ORIG_SDL3_POLL_EVENT.store(mock_sdl3_poll as *const () as usize, Ordering::Release);
        ORIG_SDL3_PEEP_EVENTS.store(mock_sdl3_peep as *const () as usize, Ordering::Release);
        ORIG_SDL2_PEEP_EVENTS.store(mock_sdl2_peep as *const () as usize, Ordering::Release);
        for w in &SDL_SWALLOWED_SCANCODES {
            w.store(0, Ordering::Relaxed);
        }
        SDL_SWALLOWED_PAD_BTNS.store(0, Ordering::Relaxed);

        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(!karma_dx12::is_open());

        // 1. Closed zero-copy fast path for `SDL_GetKeyboardState`: returns SDL's exact raw ptr!
        {
            let mut kbd = MOCK_SDL_KBD.lock().unwrap();
            kbd.fill(0);
            kbd[26] = 1; // W
            kbd[82] = 1; // UP arrow (passes when closed!)
        }
        let mut nk = 0i32;
        let orig_ptr = unsafe { mock_sdl_get_kbd(&mut nk) };
        let closed_ptr = unsafe { hook_sdl_get_keyboard_state(&mut nk) };
        assert_eq!(closed_ptr, orig_ptr, "closed fast path must return SDL's pointer with 0 copies");
        assert_eq!(unsafe { *closed_ptr.add(82) }, 1);

        // 2. Open menu: `SDL_GetKeyboardState` returns shadow copy zeroing UP(82)/RETURN(40)/BACKSPACE(42)/F7(64),
        //    leaving W(26) intact AND never mutating SDL's internal buffer!
        assert!(test_press_open_combo());
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(karma_dx12::is_open());
        let open_sc = karma_dx12::open_key_sdl_scancode() as usize;
        {
            let mut kbd = MOCK_SDL_KBD.lock().unwrap();
            kbd.fill(0);
            kbd[26] = 1; // W (keep!)
            kbd[82] = 1; // UP (block!)
            kbd[40] = 1; // RETURN (block!)
            kbd[42] = 1; // BACKSPACE (block!)
            if open_sc > 0 && open_sc < 512 {
                kbd[open_sc] = 1;
            }
        }
        let shadow_ptr = unsafe { hook_sdl_get_keyboard_state(&mut nk) };
        assert_ne!(shadow_ptr, orig_ptr, "open menu must use shadow copy, never mutate SDL buffer");
        assert_eq!(unsafe { *shadow_ptr.add(26) }, 1, "W must pass through");
        assert_eq!(unsafe { *shadow_ptr.add(82) }, 0, "UP must be zeroed");
        assert_eq!(unsafe { *shadow_ptr.add(40) }, 0, "RETURN must be zeroed");
        assert_eq!(unsafe { *shadow_ptr.add(42) }, 0, "BACKSPACE must be zeroed");
        if open_sc > 0 && open_sc < 512 {
            assert_eq!(unsafe { *shadow_ptr.add(open_sc) }, 0, "open key must be zeroed");
        }
        // Verify SDL's own internal buffer remained untouched!
        assert_eq!(unsafe { *orig_ptr.add(82) }, 1);

        // 3. `SDL_GetGamepadButton` while open: suppresses DPAD_UP(11), A(0), B(1); preserves X(2), Y(3), RB(10)!
        MOCK_SDL_BTN_MASK.store(
            (1 << 0) | (1 << 1) | (1 << 2) | (1 << 3) | (1 << 10) | (1 << 11) | (1 << 13),
            Ordering::Relaxed,
        );
        for blocked in [0, 1, 11, 13] {
            assert_eq!(
                unsafe { hook_sdl3_get_gamepad_button(std::ptr::null_mut(), blocked) },
                0,
                "SDL button {blocked} must be suppressed while open"
            );
        }
        for allowed in [2, 3, 10] {
            assert_eq!(
                unsafe { hook_sdl3_get_gamepad_button(std::ptr::null_mut(), allowed) },
                1,
                "SDL button {allowed} must pass through while open"
            );
        }

        // 4. `SDL_PollEvent` (SDL3 +24 scancode / +20 button): swallows UP DOWN + matching UP,
        //    swallows DPAD_UP(11) & A(0) DOWN + matching UP, delivers W(26) & pre-existing KEY_UP(4)!
        {
            let mut q = MOCK_SDL3_QUEUE.lock().unwrap();
            q.clear();
            q.push(make_sdl3_key(SDL_EVENT_KEY_DOWN, 82)); // UP DOWN -> swallow
            q.push(make_sdl3_key(SDL_EVENT_KEY_UP, 82));   // UP UP (matched!) -> swallow
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_DOWN, 11)); // DPAD_UP DOWN -> swallow
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_UP, 11));   // DPAD_UP UP -> swallow
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_DOWN, 0));  // A/Cross DOWN -> swallow
            q.push(make_sdl3_key(SDL_EVENT_KEY_UP, 4));    // A-key UP held from before -> MUST DELIVER!
            q.push(make_sdl3_key(SDL_EVENT_KEY_DOWN, 26)); // W DOWN -> MUST DELIVER!
        }
        let mut ev3 = [0u8; SDL3_EVENT_STRIDE];
        assert_eq!(unsafe { hook_sdl3_poll_event(ev3.as_mut_ptr().cast()) }, 1);
        assert_eq!(u32::from_le_bytes(ev3[0..4].try_into().unwrap()), SDL_EVENT_KEY_UP);
        assert_eq!(u32::from_le_bytes(ev3[24..28].try_into().unwrap()), 4);
        assert_eq!(unsafe { hook_sdl3_poll_event(ev3.as_mut_ptr().cast()) }, 1);
        assert_eq!(u32::from_le_bytes(ev3[0..4].try_into().unwrap()), SDL_EVENT_KEY_DOWN);
        assert_eq!(u32::from_le_bytes(ev3[24..28].try_into().unwrap()), 26);
        // Empty queue returns 0 even when mock returns junk upper byte `0x7F00`!
        assert_eq!(unsafe { hook_sdl3_poll_event(ev3.as_mut_ptr().cast()) }, 0);

        // 5. `SDL_PeepEvents` (SDL3 128B & SDL2 56B) compacts surviving events in-place!
        {
            let mut q = MOCK_SDL3_QUEUE.lock().unwrap();
            q.clear();
            q.push(make_sdl3_key(SDL_EVENT_KEY_DOWN, 82)); // swallow
            q.push(make_sdl3_key(SDL_EVENT_KEY_DOWN, 26)); // keep
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_DOWN, 1)); // B/Circle -> swallow
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_DOWN, 2)); // X/Square -> keep
        }
        let mut batch3 = [[0u8; SDL3_EVENT_STRIDE]; 4];
        let kept3 = unsafe { hook_sdl3_peep_events(batch3.as_mut_ptr().cast(), 4, SDL_GETEVENT, 0, u32::MAX) };
        assert_eq!(kept3, 2);
        assert_eq!(u32::from_le_bytes(batch3[0][24..28].try_into().unwrap()), 26);
        assert_eq!(batch3[1][20], 2);

        {
            let mut q2 = MOCK_SDL2_QUEUE.lock().unwrap();
            q2.clear();
            q2.push(make_sdl2_key(SDL_EVENT_KEY_DOWN, 82)); // swallow (+16)
            q2.push(make_sdl2_key(SDL_EVENT_KEY_DOWN, 26)); // keep (+16)
            q2.push(make_sdl2_pad(SDL2_EVENT_CONTROLLER_BUTTON_DOWN, 11)); // swallow (+12)
            q2.push(make_sdl2_pad(SDL2_EVENT_CONTROLLER_BUTTON_DOWN, 3));  // Y -> keep (+12)
        }
        let mut batch2 = [[0u8; SDL2_EVENT_STRIDE]; 4];
        let kept2 = unsafe { hook_sdl2_peep_events(batch2.as_mut_ptr().cast(), 4, SDL_GETEVENT, 0, u32::MAX) };
        assert_eq!(kept2, 2);
        assert_eq!(u32::from_le_bytes(batch2[0][16..20].try_into().unwrap()), 26);
        assert_eq!(batch2[1][12], 3);

        // 6. Close menu while B(1) is held -> `SDL_GetGamepadButton(1)` stays latched until released!
        MOCK_SDL_BTN_MASK.store(1 << 1, Ordering::Relaxed);
        assert_eq!(unsafe { hook_sdl3_get_gamepad_button(std::ptr::null_mut(), 1) }, 0);
        assert!(!karma_dx12::feed_gamepad_buttons(0x0008, true)); // B closes Main Menu
        assert!(!karma_dx12::is_open());
        assert_eq!(
            unsafe { hook_sdl3_get_gamepad_button(std::ptr::null_mut(), 1) },
            0,
            "still-held B(1) must remain suppressed immediately after menu close"
        );
        // Release B(1) -> clears latch -> fresh B(1) passes straight through!
        MOCK_SDL_BTN_MASK.store(0, Ordering::Relaxed);
        assert_eq!(unsafe { hook_sdl3_get_gamepad_button(std::ptr::null_mut(), 1) }, 0);
        MOCK_SDL_BTN_MASK.store(1 << 1, Ordering::Relaxed);
        assert_eq!(
            unsafe { hook_sdl3_get_gamepad_button(std::ptr::null_mut(), 1) },
            1,
            "fresh B(1) after release must pass through to game"
        );

        // Cleanup
        MOCK_SDL_BTN_MASK.store(0, Ordering::Relaxed);
        let _ = unsafe { hook_sdl3_get_gamepad_button(std::ptr::null_mut(), 1) };
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        ORIG_SDL3_GET_GAMEPAD_BUTTON.store(0, Ordering::Release);
        ORIG_SDL_GET_KEYBOARD_STATE.store(0, Ordering::Release);
        ORIG_SDL3_POLL_EVENT.store(0, Ordering::Release);
        ORIG_SDL3_PEEP_EVENTS.store(0, Ordering::Release);
        ORIG_SDL2_PEEP_EVENTS.store(0, Ordering::Release);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn get_raw_input_buffer_sony_hid_and_get_proc_address_hooks_work_cleanly() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!("karma_proxy_gpa_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        let prev_block = karma_dx12::block_all_game_input_while_open();
        karma_dx12::set_block_all_game_input_while_open(false);

        // Open menu for filtering checks.
        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());

        // 1. `GetRawInputBuffer`: 2 batched 8-byte aligned keyboard packets (VK_UP blocked, VK_W preserved).
        unsafe extern "system" fn mock_get_raw_buf(
            p_data: *mut c_void,
            pcb_size: *mut u32,
            _cb_hdr: u32,
        ) -> u32 {
            let sz = std::mem::size_of::<RawInputKeyboardPacket>() as u32;
            if p_data.is_null() {
                if !pcb_size.is_null() {
                    unsafe { *pcb_size = sz * 2 };
                }
                return 0;
            }
            let pkts = p_data as *mut RawInputKeyboardPacket;
            unsafe {
                (*pkts).header = RawInputHeader {
                    dw_type: RIM_TYPEKEYBOARD,
                    dw_size: sz,
                    h_device: std::ptr::null_mut(),
                    w_param: 0,
                };
                (*pkts).keyboard = RawKeyboard {
                    make_code: 0x48,
                    flags: 0,
                    reserved: 0,
                    vkey: 0x26, // VK_UP -> neutralize!
                    message: WM_KEYDOWN,
                    extra_information: 1,
                };
                (*pkts.add(1)).header = RawInputHeader {
                    dw_type: RIM_TYPEKEYBOARD,
                    dw_size: sz,
                    h_device: std::ptr::null_mut(),
                    w_param: 0,
                };
                (*pkts.add(1)).keyboard = RawKeyboard {
                    make_code: 0x11,
                    flags: 0,
                    reserved: 0,
                    vkey: 0x57, // VK_W -> keep!
                    message: WM_KEYDOWN,
                    extra_information: 2,
                };
            }
            2
        }
        ORIG_GET_RAW_INPUT_BUFFER.store(mock_get_raw_buf as *const () as usize, Ordering::Release);
        let mut buf = [0u64; 16]; // 128 bytes, 8-byte aligned
        let mut bsz = (buf.len() * 8) as u32;
        let cnt = unsafe {
            hook_get_raw_input_buffer(
                buf.as_mut_ptr().cast(),
                &mut bsz,
                std::mem::size_of::<RawInputHeader>() as u32,
            )
        };
        assert_eq!(cnt, 2);
        let pkts = buf.as_ptr() as *const RawInputKeyboardPacket;
        unsafe {
            assert_eq!((*pkts).keyboard.vkey, 0, "batched VK_UP must be neutralized");
            assert_eq!((*pkts).keyboard.message, 0);
            assert_eq!((*pkts.add(1)).keyboard.vkey, 0x57, "batched VK_W must remain untouched");
            assert_eq!((*pkts.add(1)).keyboard.message, WM_KEYDOWN);
        }

        // 2. Sony DualSense HID in-place masking while open: neutralizes Hat + clears Cross(0x20) & Circle(0x40),
        //    preserving Square(0x10) & Triangle(0x80)!
        let mut ds = [0u8; 64];
        ds[0] = 0x01;
        ds[1] = 128;
        ds[2] = 128;
        ds[8] = 0x10 | 0x20 | 0x40 | 0x80 | 0x00; // Square+Cross+Circle+Triangle + D-Pad Up(0)
        ds[9] = 0x02; // R1
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut ds);
        assert_eq!(ds[8], 0x98, "expected Hat=8 + Square(0x10) + Triangle(0x80), Cross & Circle cleared");
        assert_eq!(ds[9], 0x02, "R1 must stay untouched");

        // 3. `hook_get_proc_address` intercepts SDL3 dynamic lookups & fast-rejects unrelated exports!
        unsafe extern "system" fn mock_gpa(_hmod: *mut c_void, name: *const u8) -> *mut c_void {
            if (name as usize) <= 0xFFFF {
                return std::ptr::null_mut();
            }
            let mut len = 0usize;
            while len < 64 && unsafe { *name.add(len) } != 0 {
                len += 1;
            }
            let s = unsafe { std::slice::from_raw_parts(name, len) };
            match s {
                b"SDL_GetGamepadButton" => 0xDEAD_0001usize as *mut c_void,
                b"SDL_PollEvent" => 0xDEAD_0002usize as *mut c_void,
                b"SDL_PeepEvents" => 0xDEAD_0003usize as *mut c_void,
                b"SDL_GetKeyboardState" => 0xDEAD_0004usize as *mut c_void,
                b"vkCreateInstance" => 0xDEAD_0099usize as *mut c_void,
                _ => std::ptr::null_mut(),
            }
        }
        ORIG_GET_PROC_ADDRESS.store(mock_gpa as *const () as usize, Ordering::Release);
        ORIG_SDL3_GET_GAMEPAD_BUTTON.store(0, Ordering::Release);
        ORIG_SDL3_POLL_EVENT.store(0, Ordering::Release);
        ORIG_SDL3_PEEP_EVENTS.store(0, Ordering::Release);
        ORIG_SDL_GET_KEYBOARD_STATE.store(0, Ordering::Release);

        let fake_sdl3 = 0x1234usize as *mut c_void;
        let p_btn = unsafe { hook_get_proc_address(fake_sdl3, b"SDL_GetGamepadButton\0".as_ptr()) };
        let p_poll = unsafe { hook_get_proc_address(fake_sdl3, b"SDL_PollEvent\0".as_ptr()) };
        let p_peep = unsafe { hook_get_proc_address(fake_sdl3, b"SDL_PeepEvents\0".as_ptr()) };
        let p_kbd = unsafe { hook_get_proc_address(fake_sdl3, b"SDL_GetKeyboardState\0".as_ptr()) };
        let p_vk = unsafe { hook_get_proc_address(fake_sdl3, b"vkCreateInstance\0".as_ptr()) };

        assert_eq!(p_btn as usize, hook_sdl3_get_gamepad_button as *const () as usize);
        assert_eq!(p_poll as usize, hook_sdl3_poll_event as *const () as usize);
        assert_eq!(p_peep as usize, hook_sdl3_peep_events as *const () as usize);
        assert_eq!(p_kbd as usize, hook_sdl_get_keyboard_state as *const () as usize);
        assert_eq!(p_vk as usize, 0xDEAD_0099usize);
        assert_eq!(ORIG_SDL3_GET_GAMEPAD_BUTTON.load(Ordering::Acquire), 0xDEAD_0001usize);
        assert_eq!(ORIG_SDL3_POLL_EVENT.load(Ordering::Acquire), 0xDEAD_0002usize);
        assert_eq!(ORIG_SDL3_PEEP_EVENTS.load(Ordering::Acquire), 0xDEAD_0003usize);
        assert_eq!(ORIG_SDL_GET_KEYBOARD_STATE.load(Ordering::Acquire), 0xDEAD_0004usize);

        // Cleanup
        let _ = test_press_open_combo();
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        ORIG_GET_RAW_INPUT_BUFFER.store(0, Ordering::Release);
        ORIG_GET_PROC_ADDRESS.store(0, Ordering::Release);
        ORIG_SDL3_GET_GAMEPAD_BUTTON.store(0, Ordering::Release);
        ORIG_SDL3_POLL_EVENT.store(0, Ordering::Release);
        ORIG_SDL3_PEEP_EVENTS.store(0, Ordering::Release);
        ORIG_SDL_GET_KEYBOARD_STATE.store(0, Ordering::Release);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn text_prompt_blocks_symbol_vks_and_deadchars_in_proxy_hooks() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "karma_proxy_sym_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }

        karma_dx12::menu::BRIDGE
            .text_prompt_active
            .store(true, Ordering::Release);
        assert!(karma_dx12::blocks_game_char());

        // Symbol VKs (`:` 0xBA, `[` 0xDB, `]` 0xDD, `.` 0xBE, `-` 0xBD, `/` 0xBF, `@` 0x32, `V` 0x56)
        // must all be suppressed from the host game while `text_prompt` is active!
        for vk in [0xBAu32, 0xDB, 0xDD, 0xBE, 0xBD, 0xBF, 0x32, 0x56, 0x10, 0x11] {
            assert!(
                karma_dx12::blocks_game_vk(vk),
                "expected symbol/modifier VK {vk:#x} blocked from game during text_prompt"
            );
        }

        // `proxy_wndproc` swallows `WM_CHAR` (`':'`), `WM_DEADCHAR` (`0x0103`), and `WM_UNICHAR` (`0x0109`).
        let fake_hwnd = std::ptr::null_mut();
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_CHAR, ':' as usize, 0) }, 0);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0103, '^' as usize, 0) }, 0);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0109, '[' as usize, 0) }, 0);

        karma_dx12::menu::BRIDGE
            .text_prompt_active
            .store(false, Ordering::Release);
        assert!(!karma_dx12::blocks_game_char());
        for vk in [0xBAu32, 0xDB, 0xDD, 0xBE, 0xBD, 0xBF, 0x32, 0x56] {
            assert!(
                !karma_dx12::blocks_game_vk(vk),
                "expected symbol VK {vk:#x} unblocked after closing text_prompt"
            );
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn dxgi_chain_export_resolver_blocks_self_forwarder_loops() {
        const SELF_BASE: usize = 0x7FF8_1000_0000;
        const SELF_SIZE: usize = 0x0040_0000;
        const SYS_EXPORT: usize = 0x7FFA_9900_1234;
        const CHAIN_EXPORT: usize = 0x7FF9_5500_ABCD;

        // Distinct export inside `dxgi_chain.dll` is chosen over `System32\dxgi.dll`.
        assert_eq!(
            resolve_chained_export_addr(CHAIN_EXPORT, SYS_EXPORT, SELF_BASE, SELF_SIZE),
            CHAIN_EXPORT
        );
        // Missing export (`0`) falls back cleanly to `System32\dxgi.dll`.
        assert_eq!(
            resolve_chained_export_addr(0, SYS_EXPORT, SELF_BASE, SELF_SIZE),
            SYS_EXPORT
        );
        // Export forwarder pointing back inside our own `dxgi.dll` image (`dxgi.CreateDXGIFactory1`)
        // MUST fall back to `System32\dxgi.dll` so chaining never recurses!
        assert_eq!(
            resolve_chained_export_addr(SELF_BASE + 0x1234, SYS_EXPORT, SELF_BASE, SELF_SIZE),
            SYS_EXPORT
        );
        // Module size parser works cleanly on our own executable image.
        let main_mod = unsafe { GetModuleHandleW(std::ptr::null()) as usize };
        assert!(module_image_size(main_mod) >= 0x1000);
    }

    #[test]
    fn block_all_game_input_while_open_zeroes_analog_mouse_hid_and_sdl_in_proxy() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "karma_proxy_block_all_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        let prev_block = karma_dx12::block_all_game_input_while_open();

        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());

        karma_dx12::set_block_all_game_input_while_open(true);
        assert!(karma_dx12::blocks_game_all_analog_and_mouse());

        // 1. XInput: zeroes ALL buttons, triggers, AND both thumbsticks!
        unsafe extern "system" fn mock_xinput(_idx: u32, st: *mut XInputState) -> u32 {
            unsafe {
                (*st).gamepad = XInputGamepad {
                    w_buttons: 0xFFFF,
                    b_left_trigger: 200,
                    b_right_trigger: 255,
                    s_thumb_lx: 28000,
                    s_thumb_ly: -24000,
                    s_thumb_rx: 19000,
                    s_thumb_ry: -15000,
                };
            }
            0
        }
        ORIG_XINPUT_1_4.store(mock_xinput as *const () as usize, Ordering::Release);
        let mut st = XInputState {
            dw_packet_number: 1,
            gamepad: XInputGamepad {
                w_buttons: 0,
                b_left_trigger: 0,
                b_right_trigger: 0,
                s_thumb_lx: 0,
                s_thumb_ly: 0,
                s_thumb_rx: 0,
                s_thumb_ry: 0,
            },
        };
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut st) }, 0);
        assert_eq!(st.gamepad.w_buttons, 0);
        assert_eq!(st.gamepad.b_left_trigger, 0);
        assert_eq!(st.gamepad.b_right_trigger, 0);
        assert_eq!(st.gamepad.s_thumb_lx, 0);
        assert_eq!(st.gamepad.s_thumb_ly, 0);
        assert_eq!(st.gamepad.s_thumb_rx, 0);
        assert_eq!(st.gamepad.s_thumb_ry, 0);

        // 2. RawInput `RIM_TYPEMOUSE`: zeroes relative motion & mouse button flags!
        let mut mp = RawInputMousePacket {
            header: RawInputHeader {
                dw_type: RIM_TYPEMOUSE,
                dw_size: std::mem::size_of::<RawInputMousePacket>() as u32,
                h_device: std::ptr::null_mut(),
                w_param: 0,
            },
            mouse: RawMouse {
                us_flags: 0,
                _pad: 0,
                ul_buttons: 0x0001,
                ul_raw_buttons: 0x0001,
                l_last_x: 42,
                l_last_y: -31,
                ul_extra_information: 7,
            },
        };
        unsafe {
            filter_raw_input_packet(
                (&mut mp as *mut RawInputMousePacket).cast(),
                std::mem::size_of::<RawInputMousePacket>(),
            );
        }
        assert_eq!(mp.mouse.ul_buttons, 0);
        assert_eq!(mp.mouse.l_last_x, 0);
        assert_eq!(mp.mouse.l_last_y, 0);

        // 3. Sony DualSense HID: centers ALL 4 sticks to 128, zeroes L2/R2, clears all buttons!
        let mut ds = [0u8; 64];
        ds[0] = 0x01;
        ds[1] = 250; // LX
        ds[2] = 10;  // LY
        ds[3] = 240; // RX
        ds[4] = 20;  // RY
        ds[5] = 200; // LT
        ds[6] = 255; // RT
        ds[8] = 0xF0; // all face + Up
        ds[9] = 0xFF; // shoulders/options/L3/R3
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut ds);
        assert_eq!([ds[1], ds[2], ds[3], ds[4]], [128, 128, 128, 128]);
        assert_eq!([ds[5], ds[6]], [0, 0]);
        assert_eq!(ds[8], 0x08);
        assert_eq!(ds[9], 0x00);

        // 4. `proxy_wndproc` swallows mouse move & click messages (`0x0200`, `0x0201`).
        assert_eq!(unsafe { proxy_wndproc(std::ptr::null_mut(), 0x0200, 0, 0) }, 0);
        assert_eq!(unsafe { proxy_wndproc(std::ptr::null_mut(), 0x0201, 1, 0) }, 0);

        // 5. SDL3 axis, relative mouse, and mouse/axis events are suppressed cleanly!
        unsafe extern "C" fn mock_sdl_axis(_gp: *mut c_void, _ax: i32) -> i16 {
            24500
        }
        unsafe extern "C" fn mock_sdl_rel(x: *mut u32, y: *mut u32) -> u32 {
            if !x.is_null() { unsafe { *x = 123 }; }
            if !y.is_null() { unsafe { *y = 456 }; }
            1
        }
        ORIG_SDL3_GET_GAMEPAD_AXIS.store(mock_sdl_axis as *const () as usize, Ordering::Release);
        ORIG_SDL_GET_REL_MOUSE_STATE.store(mock_sdl_rel as *const () as usize, Ordering::Release);
        assert_eq!(unsafe { hook_sdl3_get_gamepad_axis(std::ptr::null_mut(), 0) }, 0);
        let (mut mx, mut my) = (99u32, 88u32);
        assert_eq!(unsafe { hook_sdl_get_rel_mouse_state(&mut mx, &mut my) }, 0);
        assert_eq!((mx, my), (0, 0));

        let mut ev_axis = [0u8; SDL3_EVENT_STRIDE];
        ev_axis[0..4].copy_from_slice(&SDL3_EVENT_GAMEPAD_AXIS_MOTION.to_le_bytes());
        assert!(unsafe { should_swallow_sdl_event(ev_axis.as_ptr().cast(), false, true) });
        let mut ev_mouse = [0u8; SDL3_EVENT_STRIDE];
        ev_mouse[0..4].copy_from_slice(&SDL_EVENT_MOUSE_MOTION.to_le_bytes());
        assert!(unsafe { should_swallow_sdl_event(ev_mouse.as_ptr().cast(), false, true) });

        // 6. Turn setting OFF: sticks, triggers, and mouse flow straight through again!
        karma_dx12::set_block_all_game_input_while_open(false);
        assert_eq!(unsafe { hook_sdl3_get_gamepad_axis(std::ptr::null_mut(), 0) }, 24500);
        assert_eq!(unsafe { hook_sdl_get_rel_mouse_state(&mut mx, &mut my) }, 1);
        assert_eq!((mx, my), (123, 456));
        assert!(!unsafe { should_swallow_sdl_event(ev_axis.as_ptr().cast(), false, true) });
        assert!(!unsafe { should_swallow_sdl_event(ev_mouse.as_ptr().cast(), false, true) });

        // Cleanup
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        let _ = test_press_open_combo();
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        ORIG_XINPUT_1_4.store(0, Ordering::Release);
        ORIG_SDL3_GET_GAMEPAD_AXIS.store(0, Ordering::Release);
        ORIG_SDL_GET_REL_MOUSE_STATE.store(0, Ordering::Release);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v313_sdl3_event_ids_dualsense_bt_padding_and_joystick_hat_phone_isolation() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "karma_proxy_v313_pad_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        let prev_block = karma_dx12::block_all_game_input_while_open();
        karma_dx12::set_block_all_game_input_while_open(false);
        clear_all_swallowed_input_bitmaps();
        karma_dx12::clear_host_sdl_gamepad();

        // 1. Exact SDL3 `SDL_events.h` event IDs (`0x650` axis, `0x651` down, `0x652` up, `0x654` removed).
        assert_eq!(SDL3_EVENT_GAMEPAD_AXIS_MOTION, 0x650);
        assert_eq!(SDL3_EVENT_GAMEPAD_BUTTON_DOWN, 0x651);
        assert_eq!(SDL3_EVENT_GAMEPAD_BUTTON_UP, 0x652);
        assert_eq!(SDL3_EVENT_GAMEPAD_REMOVED, 0x654);

        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());

        // `SDL_EVENT_GAMEPAD_ADDED (0x653)` with junk byte `11` (DPAD_UP) at +20 MUST NOT be
        // misread as a button press or swallowed!
        let mut ev_added = [0u8; SDL3_EVENT_STRIDE];
        ev_added[0..4].copy_from_slice(&0x653u32.to_le_bytes());
        ev_added[20] = 11;
        assert!(
            !unsafe { should_swallow_sdl_event(ev_added.as_ptr().cast(), false, true) },
            "SDL_EVENT_GAMEPAD_ADDED (0x653) must never be swallowed or treated as BUTTON_DOWN"
        );

        // `SDL_EVENT_GAMEPAD_BUTTON_DOWN (0x651)` for DPAD_UP (11) IS swallowed while open (`block_all=false`)!
        let mut ev_dpad_up_down = [0u8; SDL3_EVENT_STRIDE];
        ev_dpad_up_down[0..4].copy_from_slice(&SDL3_EVENT_GAMEPAD_BUTTON_DOWN.to_le_bytes());
        ev_dpad_up_down[20] = 11;
        assert!(unsafe { should_swallow_sdl_event(ev_dpad_up_down.as_ptr().cast(), false, true) });
        let mut ev_dpad_up_up = [0u8; SDL3_EVENT_STRIDE];
        ev_dpad_up_up[0..4].copy_from_slice(&SDL3_EVENT_GAMEPAD_BUTTON_UP.to_le_bytes());
        ev_dpad_up_up[20] = 11;
        assert!(unsafe { should_swallow_sdl_event(ev_dpad_up_up.as_ptr().cast(), false, true) });

        // `SDL_EVENT_JOYSTICK_HAT_MOTION (0x602)`: pre-open centered (`0`) passes through;
        // in-menu UP (`1`) + matching centered (`0`) are BOTH swallowed even when `block_all=false`!
        let mut ev_hat = [0u8; SDL3_EVENT_STRIDE];
        ev_hat[0..4].copy_from_slice(&SDL_EVENT_JOYSTICK_HAT_MOTION.to_le_bytes());
        ev_hat[21] = 0; // Pre-open hat released -> MUST pass through!
        assert!(!unsafe { should_swallow_sdl_event(ev_hat.as_ptr().cast(), false, true) });
        ev_hat[21] = 1; // SDL_HAT_UP while open -> SWALLOW (never opens in-game phone!)
        assert!(unsafe { should_swallow_sdl_event(ev_hat.as_ptr().cast(), false, true) });
        ev_hat[21] = 0; // Matching release of swallowed hat -> SWALLOW
        assert!(unsafe { should_swallow_sdl_event(ev_hat.as_ptr().cast(), false, true) });

        // `SDL_GetJoystickHat` / `SDL_JoystickGetHat` return `0` (`SDL_HAT_CENTERED`) while open!
        unsafe extern "C" fn mock_joy_hat(_j: *mut c_void, _h: i32) -> u8 {
            1 // SDL_HAT_UP
        }
        ORIG_SDL3_GET_JOYSTICK_HAT.store(mock_joy_hat as *const () as usize, Ordering::Release);
        ORIG_SDL2_GET_JOYSTICK_HAT.store(mock_joy_hat as *const () as usize, Ordering::Release);
        assert_eq!(unsafe { hook_sdl3_get_joystick_hat(std::ptr::null_mut(), 0) }, 0);
        assert_eq!(unsafe { hook_sdl2_get_joystick_hat(std::ptr::null_mut(), 0) }, 0);

        // Multi-gamepad `SDL_GetGamepadButton` merging: pad A holds UP(11), pad B is idle -> merged stays true!
        assert!(update_sdl_pad_handle_button(0x1111usize as *mut c_void, 11, true));
        assert!(update_sdl_pad_handle_button(0x2222usize as *mut c_void, 11, false));
        assert!(!update_sdl_pad_handle_button(0x1111usize as *mut c_void, 11, false));

        // DualSense Bluetooth short Report `0x01` padded by Windows to `78B` (or zero-padded `64B`):
        // byte 5 = `0x08` (neutral hat), byte 8 = `0x00` (LT released). MUST NOT decode as D-Pad Up!
        let mut ds_bt78_pad = [0u8; 78];
        ds_bt78_pad[0] = 0x01;
        ds_bt78_pad[1] = 128;
        ds_bt78_pad[2] = 128;
        ds_bt78_pad[5] = 0x08; // neutral hat
        let p_bt78 = parse_sony_hid_report(SonyHidKind::DualSense, &ds_bt78_pad).expect("BT78 short");
        assert_eq!(p_bt78.mask, 0, "padded 78B DualSense BT Report 0x01 must be neutral");
        assert_eq!((p_bt78.b0_i, p_bt78.b1_i), (5, 6));

        let mut ds_bt64_pad = [0u8; 64];
        ds_bt64_pad[0] = 0x01;
        ds_bt64_pad[1] = 128;
        ds_bt64_pad[2] = 128;
        ds_bt64_pad[5] = 0x08; // neutral hat; bytes 10..64 all zero
        let p_bt64 = parse_sony_hid_report(SonyHidKind::DualSense, &ds_bt64_pad).expect("BT64 short");
        assert_eq!(p_bt64.mask, 0, "zero-padded 64B DualSense BT Report 0x01 must be neutral");
        assert_eq!((p_bt64.b0_i, p_bt64.b1_i), (5, 6));

        // While open, DualSense BT padded 78B report with D-Pad Up (`0x00`) at byte 5 masks byte 5 -> `0x08`!
        ds_bt78_pad[5] = 0x00; // D-Pad Up
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut ds_bt78_pad);
        assert_eq!(ds_bt78_pad[5], 0x08, "BT DualSense D-Pad Up at byte 5 must neutralize to 0x08!");

        // Reject invalid hat nibble (`0x0F`) and non-HID-data `0x31` packets (`report[1] == 0x00`).
        let mut bad_hat = [0u8; 10];
        bad_hat[0] = 0x01;
        bad_hat[5] = 0x0F;
        assert!(parse_sony_hid_report(SonyHidKind::DualSense, &bad_hat).is_none());
        let mut bad_31 = [0u8; 78];
        bad_31[0] = 0x31;
        bad_31[1] = 0x00;
        assert!(parse_sony_hid_report(SonyHidKind::DualSense, &bad_31).is_none());

        // Close menu -> `SDL_GetJoystickHat` returns live hat (`1` = UP) cleanly!
        let _ = test_press_open_combo();
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(!karma_dx12::is_open());
        assert_eq!(unsafe { hook_sdl3_get_joystick_hat(std::ptr::null_mut(), 0) }, 1);
        assert_eq!(unsafe { hook_sdl2_get_joystick_hat(std::ptr::null_mut(), 0) }, 1);

        // Cleanup
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        ORIG_SDL3_GET_JOYSTICK_HAT.store(0, Ordering::Release);
        ORIG_SDL2_GET_JOYSTICK_HAT.store(0, Ordering::Release);
        clear_all_swallowed_input_bitmaps();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v313_block_all_down_up_pairing_alt_tab_ncdestroy_and_streamline_iid() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "karma_proxy_v313_latch_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        let prev_block = karma_dx12::block_all_game_input_while_open();
        clear_all_swallowed_input_bitmaps();

        static MOCK_ORIG_CALLS: AtomicU32 = AtomicU32::new(0);
        static MOCK_LAST_MSG: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_orig_wndproc(
            _hwnd: HWND,
            msg: u32,
            _wparam: WPARAM,
            _lparam: LPARAM,
        ) -> LRESULT {
            MOCK_ORIG_CALLS.fetch_add(1, Ordering::Relaxed);
            MOCK_LAST_MSG.store(msg, Ordering::Relaxed);
            777
        }

        let fake_hwnd = 0x1234_5678usize as HWND;
        if let Ok(mut map) = orig_wndprocs().lock() {
            map.insert(fake_hwnd as usize, mock_orig_wndproc as *const () as isize);
        }
        FAST_WNDPROC_FN.store(mock_orig_wndproc as *const () as usize, Ordering::Relaxed);
        FAST_WNDPROC_HWND.store(fake_hwnd as usize, Ordering::Release);

        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        karma_dx12::set_block_all_game_input_while_open(true);
        assert!(karma_dx12::blocks_game_all_analog_and_mouse());

        // 1. Pre-open held `W` (0x57) & `LMB` (0x0201) were NOT swallowed on DOWN -> their `UP`
        //    messages MUST pass straight through to the game (`777`) so nothing gets stuck!
        MOCK_ORIG_CALLS.store(0, Ordering::Relaxed);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_KEYUP, 0x57, 0) }, 777);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0202, 0, 0) }, 777); // WM_LBUTTONUP
        assert_eq!(MOCK_ORIG_CALLS.load(Ordering::Relaxed), 2);

        // Newly pressed `D` (0x44) & `RMB` (0x0204) while open -> BOTH DOWN and UP are swallowed (`0`)!
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_KEYDOWN, 0x44, 0) }, 0);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_KEYUP, 0x44, 0) }, 0);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0204, 0, 0) }, 0); // WM_RBUTTONDOWN
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0205, 0, 0) }, 0); // WM_RBUTTONUP
        assert_eq!(MOCK_ORIG_CALLS.load(Ordering::Relaxed), 2);

        // 2. RawInput exact make/break & mouse button pairing:
        //    Pre-open held `W` `RI_KEY_BREAK` passes through intact; newly pressed `D` DOWN+BREAK both neutralized!
        let mut kp_w_up = RawInputKeyboardPacket {
            header: RawInputHeader {
                dw_type: RIM_TYPEKEYBOARD,
                dw_size: std::mem::size_of::<RawInputKeyboardPacket>() as u32,
                h_device: std::ptr::null_mut(),
                w_param: 0,
            },
            keyboard: RawKeyboard {
                make_code: 0x11,
                flags: 0x0001, // RI_KEY_BREAK
                reserved: 0,
                vkey: 0x57,
                message: WM_KEYUP,
                extra_information: 0,
            },
        };
        unsafe {
            filter_raw_input_packet(
                (&mut kp_w_up as *mut RawInputKeyboardPacket).cast(),
                std::mem::size_of::<RawInputKeyboardPacket>(),
            );
        }
        assert_eq!(kp_w_up.keyboard.vkey, 0x57, "pre-open RawInput RI_KEY_BREAK(W) must pass through");

        // RawInput mouse: pre-open `RI_MOUSE_LEFT_BUTTON_UP (0x0002)` passes through while motion is zeroed;
        // newly pressed `RI_MOUSE_RIGHT_BUTTON_DOWN (0x0004)` + `UP (0x0008)` are both stripped!
        let mut mp = RawInputMousePacket {
            header: RawInputHeader {
                dw_type: RIM_TYPEMOUSE,
                dw_size: std::mem::size_of::<RawInputMousePacket>() as u32,
                h_device: std::ptr::null_mut(),
                w_param: 0,
            },
            mouse: RawMouse {
                us_flags: 0,
                _pad: 0,
                ul_buttons: 0x0002 | 0x0004, // pre-open LMB UP + new RMB DOWN
                ul_raw_buttons: 0x0002,
                l_last_x: 30,
                l_last_y: -15,
                ul_extra_information: 1,
            },
        };
        unsafe {
            filter_raw_input_packet(
                (&mut mp as *mut RawInputMousePacket).cast(),
                std::mem::size_of::<RawInputMousePacket>(),
            );
        }
        assert_eq!(mp.mouse.ul_buttons, 0x0002, "pre-open LMB UP must pass, new RMB DOWN stripped");
        assert_eq!((mp.mouse.l_last_x, mp.mouse.l_last_y), (0, 0));
        mp.mouse.ul_buttons = 0x0008; // Matching RMB UP -> stripped!
        unsafe {
            filter_raw_input_packet(
                (&mut mp as *mut RawInputMousePacket).cast(),
                std::mem::size_of::<RawInputMousePacket>(),
            );
        }
        assert_eq!(mp.mouse.ul_buttons, 0, "matching RMB UP must be stripped");

        // 3. SDL mouse & joystick button `DOWN`/`UP` pairing:
        let mut ev_m = [0u8; SDL3_EVENT_STRIDE];
        ev_m[0..4].copy_from_slice(&SDL_EVENT_MOUSE_BUTTON_UP.to_le_bytes());
        ev_m[24] = 1; // Pre-open LMB UP -> MUST deliver!
        assert!(!unsafe { should_swallow_sdl_event(ev_m.as_ptr().cast(), false, true) });
        ev_m[0..4].copy_from_slice(&SDL_EVENT_MOUSE_BUTTON_DOWN.to_le_bytes());
        ev_m[24] = 3; // New RMB DOWN -> SWALLOW!
        assert!(unsafe { should_swallow_sdl_event(ev_m.as_ptr().cast(), false, true) });
        ev_m[0..4].copy_from_slice(&SDL_EVENT_MOUSE_BUTTON_UP.to_le_bytes());
        ev_m[24] = 3; // Matching RMB UP -> SWALLOW!
        assert!(unsafe { should_swallow_sdl_event(ev_m.as_ptr().cast(), false, true) });

        // 4. `Alt+Tab` (`WM_KILLFOCUS = 0x0008`): clears swallowed bitmaps AND forwards to orig WndProc!
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_KEYDOWN, 0x41, 0) }, 0);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0008, 0, 0) }, 777);
        assert_eq!(MOCK_LAST_MSG.load(Ordering::Relaxed), 0x0008);
        assert_eq!(
            unsafe { proxy_wndproc(fake_hwnd, WM_KEYUP, 0x41, 0) },
            777,
            "WM_KILLFOCUS must clear swallowed VKs so subsequent WM_KEYUP passes cleanly"
        );

        // 5. `WM_NCDESTROY (0x0082)` removes `fake_hwnd` from `ORIG_WNDPROCS` & clears fast cache!
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0082, 0, 0) }, 777);
        assert_eq!(FAST_WNDPROC_HWND.load(Ordering::Acquire), 0);
        assert!(!orig_wndprocs().lock().unwrap().contains_key(&(fake_hwnd as usize)));

        // 6. Verify NVIDIA Streamline `IID_STREAMLINE_BASE` bytes (`{ADEC44E2-61F0-45C3-AD9F-1B37379284FF}`).
        assert_eq!(IID_STREAMLINE_BASE.data1, 0xadec_44e2);
        assert_eq!(IID_STREAMLINE_BASE.data2, 0x61f0);
        assert_eq!(IID_STREAMLINE_BASE.data3, 0x45c3);
        assert_eq!(IID_STREAMLINE_BASE.data4, [0xad, 0x9f, 0x1b, 0x37, 0x37, 0x92, 0x84, 0xff]);

        // Cleanup
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        let _ = test_press_open_combo();
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        clear_all_swallowed_input_bitmaps();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v314_sdl_hotplug_slot_recycling_joystick_removed_and_wheel_closed_gate() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "karma_proxy_v314_hotplug_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        clear_all_swallowed_input_bitmaps();
        for h in &SDL_PAD_HANDLES {
            h.store(0, Ordering::Relaxed);
        }

        // 1. Fill all 4 SDL gamepad handle slots with pressed buttons at t=100, then simulate BT
        //    sleep/reconnect with a 5th fresh `SDL_Gamepad*` pointer at t=1500 (> 1000 ms stale):
        //    stale handles MUST evict cleanly & their old pressed bits MUST NOT leak into slot 5!
        for i in 0..4usize {
            let h = (0x5000 + i * 0x100) as *mut c_void;
            assert!(update_sdl_pad_handle_button_at(h, 11, true, 100));
        }
        let h5 = 0x9000usize as *mut c_void;
        assert!(
            !update_sdl_pad_handle_button_at(h5, 11, false, 1500),
            "stale disconnected SDL handles must be evicted and never leak held DPAD_UP into new handle"
        );
        assert!(update_sdl_pad_handle_button_at(h5, 11, true, 1500));
        assert!(!update_sdl_pad_handle_button_at(h5, 11, false, 1505));

        // 2. `SDL_EVENT_JOYSTICK_REMOVED (0x606)` clears swallowed joystick hat/buttons on unplug!
        SDL_SWALLOWED_JOY_HAT.store(true, Ordering::Relaxed);
        SDL_SWALLOWED_JOY_BTNS.store(0xFFFF, Ordering::Relaxed);
        let mut ev_rem = [0u8; SDL3_EVENT_STRIDE];
        ev_rem[0..4].copy_from_slice(&SDL_EVENT_JOYSTICK_REMOVED.to_le_bytes());
        assert!(!unsafe { should_swallow_sdl_event(ev_rem.as_ptr().cast(), false, true) });
        assert!(!SDL_SWALLOWED_JOY_HAT.load(Ordering::Relaxed));
        assert_eq!(SDL_SWALLOWED_JOY_BTNS.load(Ordering::Relaxed), 0);

        // 3. Closed menu `WM_MOUSEWHEEL` forwards straight to game (does NOT swallow!).
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(!karma_dx12::is_open());
        static WHEEL_FWD: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_wheel_proc(
            _hwnd: HWND,
            msg: u32,
            _wp: WPARAM,
            _lp: LPARAM,
        ) -> LRESULT {
            if msg == WM_MOUSEWHEEL {
                WHEEL_FWD.fetch_add(1, Ordering::Relaxed);
            }
            42
        }
        let fake_hwnd = 0x2222_3333usize as HWND;
        if let Ok(mut map) = orig_wndprocs().lock() {
            map.insert(fake_hwnd as usize, mock_wheel_proc as *const () as isize);
        }
        FAST_WNDPROC_FN.store(mock_wheel_proc as *const () as usize, Ordering::Relaxed);
        FAST_WNDPROC_HWND.store(fake_hwnd as usize, Ordering::Release);
        WHEEL_FWD.store(0, Ordering::Relaxed);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_MOUSEWHEEL, 120 << 16, 0) }, 42);
        assert_eq!(WHEEL_FWD.load(Ordering::Relaxed), 1);

        // Cleanup
        let _ = remove_wndproc_entry(fake_hwnd as usize);
        clear_all_swallowed_input_bitmaps();
        for h in &SDL_PAD_HANDLES {
            h.store(0, Ordering::Relaxed);
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v314_direct_hid_readfile_and_overlapped_dualsense_ds4_phone_isolation() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "karma_proxy_v314_direct_hid_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        let prev_block = karma_dx12::block_all_game_input_while_open();
        clear_all_swallowed_input_bitmaps();
        reset_direct_hid_tracking_tables();

        // 0. Verify standard IEEE 802.3 CRC-32 check vector (`"123456789"` -> `0xCBF43926`).
        assert_eq!(!crc32_ieee_step(0xFFFF_FFFF, b"123456789"), 0xCBF4_3926);

        // 1. `CreateFileW` path classification (USB + Bluetooth Sony HID vs disk/non-Sony HID)
        //    + `HidD_GetAttributes` handle tracking (idempotent) + `CloseHandle` eviction!
        let to_wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let usb_ds_path = to_wide(
            r"\\?\HID#VID_054C&PID_0CE6&MI_03#8&1a2b3c4d&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}",
        );
        let bt_ds_path = to_wide(
            r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&0ce6#a&1234#{4d1e55b2-f16f-11cf-88cb-001111000030}",
        );
        let ds4_path = to_wide(r"\\?\hid#vid_054c&pid_09cc#7&deadbeef#{4d1e55b2-f16f-11cf-88cb-001111000030}");
        let xbox_hid_path = to_wide(r"\\?\hid#vid_045e&pid_02ea#7&1234#{4d1e55b2-f16f-11cf-88cb-001111000030}");
        let disk_path = to_wide(r"D:\saves\profile.dat");

        assert_eq!(unsafe { classify_sony_hid_path_w(usb_ds_path.as_ptr()) }, SonyHidKind::DualSense);
        assert_eq!(unsafe { classify_sony_hid_path_w(bt_ds_path.as_ptr()) }, SonyHidKind::DualSense);
        assert_eq!(unsafe { classify_sony_hid_path_w(ds4_path.as_ptr()) }, SonyHidKind::DualShock4);
        assert_eq!(unsafe { classify_sony_hid_path_w(xbox_hid_path.as_ptr()) }, SonyHidKind::None);
        assert_eq!(unsafe { classify_sony_hid_path_w(disk_path.as_ptr()) }, SonyHidKind::None);

        const H_DS_USB: usize = 0x4100;
        const H_DS_BT: usize = 0x4200;
        const H_DS4_ATTR: usize = 0x4300;
        const H_DISK: usize = 0x4400;

        static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "system" fn mock_create_file_w(
            _name: *const u16,
            _acc: u32,
            _share: u32,
            _sec: *const c_void,
            _disp: u32,
            _flags: u32,
            _tmpl: *mut c_void,
        ) -> *mut c_void {
            NEXT_HANDLE.load(Ordering::Acquire) as *mut c_void
        }
        unsafe extern "system" fn mock_hidd_get_attrs(
            h: *mut c_void,
            attrs: *mut HidDAttributes,
        ) -> u8 {
            if !attrs.is_null() {
                unsafe {
                    (*attrs).size = std::mem::size_of::<HidDAttributes>() as u32;
                    (*attrs).vendor_id = 0x054C;
                    (*attrs).product_id = if (h as usize) == H_DS4_ATTR { 0x09CC } else { 0x0CE6 };
                    (*attrs).version_number = 0x0100;
                }
            }
            1
        }
        unsafe extern "system" fn mock_close_handle(_h: *mut c_void) -> i32 {
            1
        }

        ORIG_CREATE_FILE_W.store(mock_create_file_w as *const () as usize, Ordering::Release);
        ORIG_HIDD_GET_ATTRIBUTES.store(mock_hidd_get_attrs as *const () as usize, Ordering::Release);
        ORIG_CLOSE_HANDLE.store(mock_close_handle as *const () as usize, Ordering::Release);

        NEXT_HANDLE.store(H_DS_USB, Ordering::Release);
        let h_usb = unsafe { hook_create_file_w(usb_ds_path.as_ptr(), 0, 0, std::ptr::null(), 3, 0, std::ptr::null_mut()) };
        assert_eq!(h_usb as usize, H_DS_USB);
        assert_eq!(lookup_sony_hid_handle(H_DS_USB), SonyHidKind::DualSense);
        assert_eq!(SONY_HID_HANDLE_COUNT.load(Ordering::Acquire), 1);

        // Calling `HidD_GetAttributes` on the SAME already-tracked handle must be idempotent (count stays 1)!
        let mut attrs = HidDAttributes { size: 12, vendor_id: 0, product_id: 0, version_number: 0 };
        assert_eq!(unsafe { hook_hidd_get_attributes(h_usb, &mut attrs) }, 1);
        assert_eq!(SONY_HID_HANDLE_COUNT.load(Ordering::Acquire), 1);

        // Register a Bluetooth DualSense via `CreateFileW` + a DS4 purely via `HidD_GetAttributes` + a non-Sony disk file!
        NEXT_HANDLE.store(H_DS_BT, Ordering::Release);
        let h_bt = unsafe { hook_create_file_w(bt_ds_path.as_ptr(), 0, 0, std::ptr::null(), 3, 0, std::ptr::null_mut()) };
        assert_eq!(lookup_sony_hid_handle(h_bt as usize), SonyHidKind::DualSense);

        assert_eq!(unsafe { hook_hidd_get_attributes(H_DS4_ATTR as *mut c_void, &mut attrs) }, 1);
        assert_eq!(lookup_sony_hid_handle(H_DS4_ATTR), SonyHidKind::DualShock4);

        NEXT_HANDLE.store(H_DISK, Ordering::Release);
        let h_disk = unsafe { hook_create_file_w(disk_path.as_ptr(), 0, 0, std::ptr::null(), 3, 0, std::ptr::null_mut()) };
        assert_eq!(lookup_sony_hid_handle(h_disk as usize), SonyHidKind::None);
        assert_eq!(SONY_HID_HANDLE_COUNT.load(Ordering::Acquire), 3);

        // Open KARMA for navigation suppression tests.
        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());

        // 2. Wired USB DualSense `0x01` (64B) sync `ReadFile` with D-Pad Up (`b0 = 0x00`) + Cross + Square:
        //    - `Block ALL = OFF`: D-Pad Up neutralized (`0x08`), Cross cleared, Square kept (`0x18`), sticks kept!
        //    - `Block ALL = ON`: ALL sticks centered (`128`), triggers `0`, `b0 = 0x08`, `b1 = 0`, `b2 = 0`!
        unsafe extern "system" fn mock_read_file_sync(
            _h: *mut c_void,
            buf: *mut c_void,
            n: u32,
            bytes_read: *mut u32,
            _ov: *mut WinOverlapped,
        ) -> i32 {
            let s = unsafe { std::slice::from_raw_parts_mut(buf as *mut u8, n as usize) };
            s.fill(0);
            s[0] = 0x01;
            s[1] = 240; // LX deflected
            s[2] = 20;  // LY deflected
            s[3] = 250; // RX deflected
            s[4] = 10;  // RY deflected
            s[5] = 200; // L2
            s[6] = 180; // R2
            s[7] = 0x33; // USB sequence counter
            s[8] = 0x10 | 0x20 | 0x00; // Square + Cross + D-Pad Up (0x00)
            s[9] = 0x02; // R1
            s[10] = 0x02; // Touchpad click
            s[12] = 0x42; // Non-zero USB sensor timestamp byte
            s[53] = 0x18; // USB charging/battery byte
            if !bytes_read.is_null() {
                unsafe { *bytes_read = n };
            }
            1
        }
        ORIG_READ_FILE.store(mock_read_file_sync as *const () as usize, Ordering::Release);

        // 2a. `Block ALL = OFF`: D-Pad Up -> `0x08` neutral (phone NEVER opens!), Square preserved, sticks preserved!
        karma_dx12::set_block_all_game_input_while_open(false);
        let mut usb_buf = [0u8; 64];
        let mut got = 0u32;
        assert_eq!(
            unsafe { hook_read_file(h_usb, usb_buf.as_mut_ptr().cast(), 64, &mut got, std::ptr::null_mut()) },
            1
        );
        assert_eq!(got, 64);
        assert_eq!(usb_buf[8], 0x18, "USB DualSense D-Pad Up must neutralize to 0x08 & clear Cross while keeping Square");
        assert_eq!(usb_buf[9], 0x02, "R1 preserved when Block ALL is OFF");
        assert_eq!(usb_buf[1], 240, "sticks preserved when Block ALL is OFF");

        // 2b. `Block ALL = ON`: full neutralization of sticks, triggers, hat, b1, b2!
        karma_dx12::set_block_all_game_input_while_open(true);
        assert_eq!(
            unsafe { hook_read_file(h_usb, usb_buf.as_mut_ptr().cast(), 64, &mut got, std::ptr::null_mut()) },
            1
        );
        assert_eq!([usb_buf[1], usb_buf[2], usb_buf[3], usb_buf[4]], [128, 128, 128, 128]);
        assert_eq!([usb_buf[5], usb_buf[6]], [0, 0]);
        assert_eq!([usb_buf[8], usb_buf[9], usb_buf[10]], [0x08, 0, 0]);

        // 2c. Non-Sony disk file `ReadFile` MUST bypass completely untouched even with `Block ALL = ON`!
        let mut disk_buf = [0u8; 64];
        assert_eq!(
            unsafe { hook_read_file(h_disk, disk_buf.as_mut_ptr().cast(), 64, &mut got, std::ptr::null_mut()) },
            1
        );
        assert_eq!(disk_buf[8], 0x30, "non-Sony disk ReadFile must NEVER be altered");
        assert_eq!(disk_buf[1], 240, "non-Sony disk ReadFile bytes must stay intact");

        // 3. Async `OVERLAPPED` DualSense USB `ReadFile` (`ERROR_IO_PENDING`) -> `GetOverlappedResult`:
        //    Verifies `GetLastError() == 997` preservation AND masking when `GetOverlappedResult` completes!
        static ASYNC_TARGET_BUF: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "system" fn mock_read_file_async(
            _h: *mut c_void,
            buf: *mut c_void,
            _n: u32,
            _bytes_read: *mut u32,
            _ov: *mut WinOverlapped,
        ) -> i32 {
            ASYNC_TARGET_BUF.store(buf as usize, Ordering::Release);
            unsafe { SetLastError(ERROR_IO_PENDING) };
            0
        }
        unsafe extern "system" fn mock_get_overlapped_result(
            _h: *mut c_void,
            _ov: *mut WinOverlapped,
            transferred: *mut u32,
            _wait: i32,
        ) -> i32 {
            let ptr = ASYNC_TARGET_BUF.load(Ordering::Acquire) as *mut u8;
            if !ptr.is_null() {
                let s = unsafe { std::slice::from_raw_parts_mut(ptr, 64) };
                s.fill(0);
                s[0] = 0x01;
                s[1] = 255;
                s[2] = 0;
                s[5] = 255;
                s[8] = 0x00; // Pure D-Pad Up!
                s[9] = 0x01; // L1
                s[12] = 0x99; // USB sensor timestamp
            }
            if !transferred.is_null() {
                unsafe { *transferred = 64 };
            }
            1
        }
        ORIG_READ_FILE.store(mock_read_file_async as *const () as usize, Ordering::Release);
        ORIG_GET_OVERLAPPED_RESULT.store(
            mock_get_overlapped_result as *const () as usize,
            Ordering::Release,
        );

        let mut ov = WinOverlapped {
            internal: 0,
            internal_high: 0,
            offset_or_ptr: 0,
            h_event: std::ptr::null_mut(),
        };
        let mut async_buf = [0u8; 64];
        assert_eq!(
            unsafe { hook_read_file(h_usb, async_buf.as_mut_ptr().cast(), 64, std::ptr::null_mut(), &mut ov) },
            0
        );
        assert_eq!(
            unsafe { GetLastError() },
            ERROR_IO_PENDING,
            "ReadFile hook MUST preserve ERROR_IO_PENDING (997)"
        );
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 1);

        let mut xfer = 0u32;
        assert_eq!(
            unsafe { hook_get_overlapped_result(h_usb, &mut ov, &mut xfer, 1) },
            1
        );
        assert_eq!(xfer, 64);
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 0);
        assert_eq!(async_buf[8], 0x08, "async OVERLAPPED USB DualSense D-Pad Up must neutralize to 0x08!");
        assert_eq!([async_buf[1], async_buf[2], async_buf[5], async_buf[9]], [128, 128, 0, 0]);

        // 4. Bluetooth DualSense `0x31` (78B) via `GetOverlappedResultEx` + exact IEEE CRC-32 recomputation!
        unsafe extern "system" fn mock_get_overlapped_result_ex_bt31(
            _h: *mut c_void,
            _ov: *mut WinOverlapped,
            transferred: *mut u32,
            _ms: u32,
            _alertable: i32,
        ) -> i32 {
            let ptr = ASYNC_TARGET_BUF.load(Ordering::Acquire) as *mut u8;
            if !ptr.is_null() {
                let s = unsafe { std::slice::from_raw_parts_mut(ptr, 78) };
                s.fill(0);
                s[0] = 0x31;
                s[1] = 0x02; // HID data flag
                s[2] = 255;  // LX
                s[3] = 10;   // LY
                s[4] = 200;  // RX
                s[5] = 40;   // RY
                s[6] = 250;  // L2
                s[7] = 190;  // R2
                s[9] = 0x20 | 0x00; // Cross + D-Pad Up
                s[10] = 0x03; // L1 + R1
                s[11] = 0x07; // PS + Touchpad + Mute
                let orig_crc = sony_bt_hid_crc32(&s[..74]);
                s[74..78].copy_from_slice(&orig_crc.to_le_bytes());
            }
            if !transferred.is_null() {
                unsafe { *transferred = 78 };
            }
            1
        }
        ORIG_GET_OVERLAPPED_RESULT_EX.store(
            mock_get_overlapped_result_ex_bt31 as *const () as usize,
            Ordering::Release,
        );

        let mut bt_buf = [0u8; 78];
        assert_eq!(
            unsafe { hook_read_file(h_bt, bt_buf.as_mut_ptr().cast(), 78, std::ptr::null_mut(), &mut ov) },
            0
        );
        assert_eq!(unsafe { GetLastError() }, ERROR_IO_PENDING);
        assert_eq!(
            unsafe { hook_get_overlapped_result_ex(h_bt, &mut ov, &mut xfer, 10, 0) },
            1
        );
        assert_eq!(xfer, 78);
        assert_eq!([bt_buf[2], bt_buf[3], bt_buf[4], bt_buf[5]], [128, 128, 128, 128]);
        assert_eq!([bt_buf[6], bt_buf[7]], [0, 0]);
        assert_eq!([bt_buf[9], bt_buf[10], bt_buf[11]], [0x08, 0, 0]);
        let expected_bt31_crc = sony_bt_hid_crc32(&bt_buf[..74]);
        let actual_bt31_crc = u32::from_le_bytes([bt_buf[74], bt_buf[75], bt_buf[76], bt_buf[77]]);
        assert_eq!(
            actual_bt31_crc, expected_bt31_crc,
            "mutated BT DualSense 0x31 report MUST carry valid IEEE CRC-32 over [0xA1] + report[0..74]"
        );

        // 5. Bluetooth DS4 `0x11` (78B): clears buttons & sticks, preserves 6-bit sequence counter in `b2[2..7]`, updates CRC-32!
        let mut ds4_bt = [0u8; 78];
        ds4_bt[0] = 0x11;
        ds4_bt[3] = 255; // LX
        ds4_bt[4] = 0;   // LY
        ds4_bt[7] = 0x20 | 0x00; // Cross + D-Pad Up
        ds4_bt[8] = 0x02; // R1
        ds4_bt[9] = 0xA4 | 0x03; // 6-bit seq counter `0xA4` + PS(0x01) + Touchpad(0x02)
        ds4_bt[10] = 255; // L2
        ds4_bt[11] = 255; // R2
        filter_sony_hid_report_in_place(SonyHidKind::DualShock4, &mut ds4_bt);
        assert_eq!([ds4_bt[3], ds4_bt[4], ds4_bt[5], ds4_bt[6]], [128, 128, 128, 128]);
        assert_eq!([ds4_bt[7], ds4_bt[8], ds4_bt[9]], [0x08, 0, 0xA4]);
        assert_eq!([ds4_bt[10], ds4_bt[11]], [0, 0]);
        assert_eq!(
            u32::from_le_bytes([ds4_bt[74], ds4_bt[75], ds4_bt[76], ds4_bt[77]]),
            sony_bt_hid_crc32(&ds4_bt[..74]),
            "mutated BT DS4 0x11 report MUST carry valid IEEE CRC-32"
        );

        // 6. `CloseHandle` cleanly evicts Sony handles AND purges any pending `OVERLAPPED` entries!
        assert_eq!(
            unsafe { hook_read_file(h_usb, async_buf.as_mut_ptr().cast(), 64, std::ptr::null_mut(), &mut ov) },
            0
        );
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 1);
        assert_eq!(unsafe { hook_close_handle(h_usb) }, 1);
        assert_eq!(lookup_sony_hid_handle(H_DS_USB), SonyHidKind::None);
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 0);
        assert_eq!(unsafe { hook_close_handle(h_bt) }, 1);
        assert_eq!(unsafe { hook_close_handle(H_DS4_ATTR as *mut c_void) }, 1);
        assert_eq!(SONY_HID_HANDLE_COUNT.load(Ordering::Acquire), 0);

        // Cleanup
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        let _ = test_press_open_combo();
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        ORIG_CREATE_FILE_W.store(0, Ordering::Release);
        ORIG_HIDD_GET_ATTRIBUTES.store(0, Ordering::Release);
        ORIG_READ_FILE.store(0, Ordering::Release);
        ORIG_GET_OVERLAPPED_RESULT.store(0, Ordering::Release);
        ORIG_GET_OVERLAPPED_RESULT_EX.store(0, Ordering::Release);
        ORIG_CLOSE_HANDLE.store(0, Ordering::Release);
        reset_direct_hid_tracking_tables();
        clear_all_swallowed_input_bitmaps();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v316_telekinesis_closed_menu_mouse_wheel_capture_and_rawinput_aim_isolation() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "karma_proxy_v316_tk_wheel_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(!karma_dx12::is_open());
        karma_dx12::set_telekinesis_wheel_capture(false);

        static TK_WHEEL_FWD: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_tk_wndproc(
            _hwnd: HWND,
            msg: u32,
            _wp: WPARAM,
            _lp: LPARAM,
        ) -> LRESULT {
            if msg == WM_MOUSEWHEEL {
                TK_WHEEL_FWD.fetch_add(1, Ordering::Relaxed);
            }
            99
        }
        let fake_hwnd = 0x3333_4444usize as HWND;
        if let Ok(mut map) = orig_wndprocs().lock() {
            map.insert(fake_hwnd as usize, mock_tk_wndproc as *const () as isize);
        }
        FAST_WNDPROC_FN.store(mock_tk_wndproc as *const () as usize, Ordering::Relaxed);
        FAST_WNDPROC_HWND.store(fake_hwnd as usize, Ordering::Release);
        TK_WHEEL_FWD.store(0, Ordering::Relaxed);

        // 1. Capture OFF: closed-menu `WM_MOUSEWHEEL` + RawInput `RI_MOUSE_WHEEL` pass straight through!
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_MOUSEWHEEL, (120u16 as usize) << 16, 0) }, 99);
        assert_eq!(TK_WHEEL_FWD.load(Ordering::Relaxed), 1);
        assert_eq!(karma_dx12::take_telekinesis_wheel_delta(), 0);

        let mut mp = RawInputMousePacket {
            header: RawInputHeader {
                dw_type: RIM_TYPEMOUSE,
                dw_size: std::mem::size_of::<RawInputMousePacket>() as u32,
                h_device: std::ptr::null_mut(),
                w_param: 0,
            },
            mouse: RawMouse {
                us_flags: 0,
                _pad: 0,
                ul_buttons: ((120u32) << 16) | 0x0400 | 0x0001, // RI_MOUSE_WHEEL + LMB down
                ul_raw_buttons: 0,
                l_last_x: 18,
                l_last_y: -9,
                ul_extra_information: 0,
            },
        };
        unsafe {
            filter_raw_input_packet(
                (&mut mp as *mut RawInputMousePacket).cast(),
                std::mem::size_of::<RawInputMousePacket>(),
            );
        }
        assert_eq!(mp.mouse.ul_buttons & 0x0400, 0x0400, "RawInput wheel untouched when Telekinesis capture OFF");

        // 2. Capture ON (levitating entity while menu closed):
        //    - `WM_MOUSEWHEEL` swallowed (`0`) & accumulated into `take_telekinesis_wheel_delta()`!
        //    - `RawInput` strips ONLY `RI_MOUSE_WHEEL` while keeping aim (`l_last_x/y`) & LMB click 100% live!
        //    - `SDL_EVENT_MOUSE_WHEEL` swallowed cleanly!
        karma_dx12::set_telekinesis_wheel_capture(true);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_MOUSEWHEEL, (120u16 as usize) << 16, 0) }, 0);
        let neg_wp = ((-120i16 as u16) as usize) << 16;
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_MOUSEWHEEL, neg_wp, 0) }, 0);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_MOUSEWHEEL, (240u16 as usize) << 16, 0) }, 0);
        assert_eq!(TK_WHEEL_FWD.load(Ordering::Relaxed), 1, "Telekinesis wheel must not leak to game WndProc");
        assert_eq!(karma_dx12::take_telekinesis_wheel_delta(), 240);

        unsafe {
            filter_raw_input_packet(
                (&mut mp as *mut RawInputMousePacket).cast(),
                std::mem::size_of::<RawInputMousePacket>(),
            );
        }
        assert_eq!(mp.mouse.ul_buttons, 0x0001, "RI_MOUSE_WHEEL stripped while LMB throw click stays intact");
        assert_eq!((mp.mouse.l_last_x, mp.mouse.l_last_y), (18, -9), "mouse aiming stays 100% live");

        let mut ev_w = [0u8; SDL3_EVENT_STRIDE];
        ev_w[0..4].copy_from_slice(&SDL_EVENT_MOUSE_WHEEL.to_le_bytes());
        assert!(unsafe { should_swallow_sdl_event(ev_w.as_ptr().cast(), false, true) });

        // 3. Capture OFF again: normal game scroll resumes immediately!
        karma_dx12::set_telekinesis_wheel_capture(false);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_MOUSEWHEEL, (120u16 as usize) << 16, 0) }, 99);
        assert_eq!(TK_WHEEL_FWD.load(Ordering::Relaxed), 2);
        assert!(!unsafe { should_swallow_sdl_event(ev_w.as_ptr().cast(), false, true) });

        // Cleanup
        let _ = remove_wndproc_entry(fake_hwnd as usize);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v317_direct_hid_overlapped_reused_sync_and_unplug_purge() {
        const ERROR_DEVICE_NOT_CONNECTED: u32 = 1167;
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        static MODE: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn fake_read_file(
            _h: *mut c_void,
            buf: *mut c_void,
            cap: u32,
            bytes_read: *mut u32,
            ov: *mut WinOverlapped,
        ) -> i32 {
            match MODE.load(Ordering::Relaxed) {
                0 => {
                    unsafe { SetLastError(ERROR_IO_PENDING) };
                    0
                }
                1 => {
                    // Synchronous completion reusing the same OVERLAPPED with DualSense USB report (D-Pad Up = 0)
                    let s = unsafe { std::slice::from_raw_parts_mut(buf as *mut u8, cap as usize) };
                    s.fill(0);
                    s[0] = 0x01;
                    s[1] = 128;
                    s[2] = 128;
                    s[3] = 128;
                    s[4] = 128;
                    s[8] = 0x00; // D-Pad Up
                    if !bytes_read.is_null() {
                        unsafe { *bytes_read = 64 };
                    }
                    if !ov.is_null() {
                        unsafe { (*ov).internal_high = 64 };
                    }
                    1
                }
                _ => {
                    unsafe { SetLastError(ERROR_DEVICE_NOT_CONNECTED) };
                    0
                }
            }
        }

        let prev_read = ORIG_READ_FILE.swap(fake_read_file as *const () as usize, Ordering::AcqRel);
        let h_usb = 0x4567_8900usize as *mut c_void;
        register_sony_hid_handle(h_usb as usize, SonyHidKind::DualSense);

        let mut buf = [0u8; 64];
        let mut ov = WinOverlapped {
            internal: 0,
            internal_high: 0,
            offset_or_ptr: 0,
            h_event: std::ptr::null_mut(),
        };

        // 1. Pending async read stashes OVERLAPPED entry.
        MODE.store(0, Ordering::Relaxed);
        assert_eq!(
            unsafe { hook_read_file(h_usb, buf.as_mut_ptr().cast(), 64, std::ptr::null_mut(), &mut ov) },
            0
        );
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 1);

        // 2. Reused OVERLAPPED completing synchronously purges stale pending entry cleanly!
        MODE.store(1, Ordering::Relaxed);
        let mut got = 0u32;
        assert_eq!(
            unsafe { hook_read_file(h_usb, buf.as_mut_ptr().cast(), 64, &mut got, &mut ov) },
            1
        );
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 0);

        // 3. Re-stash pending async read, then simulate USB unplug (`ERROR_DEVICE_NOT_CONNECTED`):
        //    stale entry must purge and `GetLastError()` must remain `ERROR_DEVICE_NOT_CONNECTED`!
        MODE.store(0, Ordering::Relaxed);
        assert_eq!(
            unsafe { hook_read_file(h_usb, buf.as_mut_ptr().cast(), 64, std::ptr::null_mut(), &mut ov) },
            0
        );
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 1);

        MODE.store(2, Ordering::Relaxed);
        assert_eq!(
            unsafe { hook_read_file(h_usb, buf.as_mut_ptr().cast(), 64, std::ptr::null_mut(), &mut ov) },
            0
        );
        assert_eq!(unsafe { GetLastError() }, ERROR_DEVICE_NOT_CONNECTED);
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 0);

        // Cleanup
        unregister_sony_hid_handle(h_usb as usize);
        ORIG_READ_FILE.store(prev_read, Ordering::Release);
    }

    #[test]
    fn format_crash_breadcrumb_line_classifies_target_proxy_and_ext_cleanly() {
        assert_eq!(std::mem::offset_of!(WinExceptionRecord, exception_code), 0x00);
        assert_eq!(std::mem::offset_of!(WinExceptionRecord, exception_address), 0x10);
        assert_eq!(std::mem::offset_of!(WinExceptionRecord, number_parameters), 0x18);
        assert_eq!(std::mem::offset_of!(WinExceptionRecord, exception_information), 0x20);

        let mut buf = [0u8; 256];
        let t_base = 0x7FF8_0000_0000usize;
        let p_base = 0x7FF9_1000_0000usize;

        // 1. Fault inside target PE image
        let n1 = format_crash_breadcrumb_line(
            &mut buf,
            EXCEPTION_ACCESS_VIOLATION,
            t_base + 0x0012_3456,
            0x0000_0000_0000_0028,
            t_base,
            0x0C00_0000,
            p_base,
            0x0045_0000,
            None,
        );
        assert_eq!(
            std::str::from_utf8(&buf[..n1]).unwrap(),
            "[KARMA Crash] exc=0xC0000005 rip=0x7FF800123456 (target+0x123456) addr=0x28\n"
        );

        // 2. Fault inside proxy dxgi.dll image
        let n2 = format_crash_breadcrumb_line(
            &mut buf,
            EXCEPTION_ACCESS_VIOLATION,
            p_base + 0x4_ABCD,
            0xDEAD_BEEF,
            t_base,
            0x0C00_0000,
            p_base,
            0x0045_0000,
            None,
        );
        assert_eq!(
            std::str::from_utf8(&buf[..n2]).unwrap(),
            "[KARMA Crash] exc=0xC0000005 rip=0x7FF91004ABCD (proxy+0x4ABCD) addr=0xDEADBEEF\n"
        );

        // 3. Fault inside external module with resolved basename
        let n3 = format_crash_breadcrumb_line(
            &mut buf,
            0xC000_001D,
            0x7FFA_2000_1234,
            0,
            t_base,
            0x0C00_0000,
            p_base,
            0x0045_0000,
            Some(("d3d12core.dll", 0x7FFA_2000_0000)),
        );
        assert_eq!(
            std::str::from_utf8(&buf[..n3]).unwrap(),
            "[KARMA Crash] exc=0xC000001D rip=0x7FFA20001234 (ext:d3d12core.dll+0x1234) addr=0x0\n"
        );

        // 4. Fault outside known modules + tiny buffer truncation safety
        let n4 = format_crash_breadcrumb_line(
            &mut buf,
            EXCEPTION_ACCESS_VIOLATION,
            0x1234_5678,
            0x10,
            t_base,
            0x0C00_0000,
            p_base,
            0x0045_0000,
            None,
        );
        assert_eq!(
            std::str::from_utf8(&buf[..n4]).unwrap(),
            "[KARMA Crash] exc=0xC0000005 rip=0x12345678 (ext) addr=0x10\n"
        );
        let mut tiny = [0u8; 16];
        let nt = format_crash_breadcrumb_line(&mut tiny, 0xC000_0005, 0x1, 0x2, 0, 0, 0, 0, None);
        assert_eq!(nt, 16);
    }

    #[test]
    fn v318_chain_candidates_include_dxgi_orig_in_priority_order() {
        assert_eq!(
            CHAIN_DXGI_CANDIDATES,
            ["dxgi_chain.dll", "dxgi_orig.dll", "dxgi.dll.bak"]
        );
    }

    #[test]
    fn v324_dualsense_bt_0x31_hid_paths_and_f7_peek_message_and_up_blocking() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = std::env::temp_dir().join(format!(
            "karma_proxy_v324_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        clear_all_swallowed_input_bitmaps();

        // 1. Real DualSense Windows Bluetooth extended Report `0x31` (78 B) carries
        //    `report[1] = (seq << 4) | 0x01` (bit 1 == 0!). Previously rejected 100% of real BT pads!
        for bt_hdr in [0x01u8, 0x11, 0x21, 0xF1, 0x02, 0x00] {
            let mut rep = [0u8; 78];
            rep[0] = 0x31;
            rep[1] = bt_hdr;
            rep[2] = 128; // LX center
            rep[3] = 128; // LY center
            rep[4] = 128; // RX center
            rep[5] = 128; // RY center
            rep[9] = 0x06 | 0x20; // D-Pad Left (6) + Cross (0x20)
            rep[10] = 0x02; // R1
            let p = parse_sony_hid_report(SonyHidKind::DualSense, &rep)
                .unwrap_or_else(|| panic!("BT 0x31 with header 0x{bt_hdr:02X} must parse"));
            assert_eq!(p.mask, 0x0100 | 0x0004 | 0x0800, "R1 + D-Pad Left + Cross");
            assert_eq!(p.detect_bit, PROXY_CTRL_DS_BT_31);
            assert!(p.has_bt_crc);
        }

        // Filtering a real BT `0x31` (`report[1] == 0x21`) during ordered `R1 -> R1 + D-Pad Down`
        // neutralizes hat and writes a valid IEEE CRC-32 seeded with `0xA1` at `rep[74..78]`!
        // Reversed order (`D-Pad Down` first, then `R1 + D-Pad Down`) MUST keep hat `0x04` untouched (`#48`)!
        let mut bt31_down = [0u8; 78];
        bt31_down[0] = 0x31;
        bt31_down[1] = 0x21;
        bt31_down[2] = 128;
        bt31_down[3] = 128;
        bt31_down[9] = 0x04; // D-Pad Down first (wrong order!)
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut bt31_down);
        let mut bt31_rev = bt31_down;
        bt31_rev[10] = 0x02; // R1 added while Down already held -> wrong order!
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut bt31_rev);
        assert_eq!(bt31_rev[9], 0x04, "reversed Down -> R1+Down must NOT neutralize hat");

        let mut bt31_r1 = [0u8; 78];
        bt31_r1[0] = 0x31;
        bt31_r1[1] = 0x21;
        bt31_r1[2] = 128;
        bt31_r1[3] = 128;
        bt31_r1[9] = 0x08; // neutral hat
        bt31_r1[10] = 0x02; // R1 held first (arms order state!)
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut bt31_r1);

        let mut bt31 = bt31_r1;
        bt31[9] = 0x04; // D-Pad Down pressed while R1 is already held -> valid ordered chord!
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut bt31);
        assert_eq!(bt31[9], 0x08, "BT 0x31 ordered toggle chord hat must neutralize to 0x08");
        let want_crc = sony_bt_hid_crc32(&bt31[..74]).to_le_bytes();
        assert_eq!(&bt31[74..78], &want_crc);
        assert_ne!(
            PROXY_DETECTED_CTRL_BITS.load(Ordering::Relaxed) & PROXY_CTRL_DS_BT_31,
            0
        );
        assert_eq!(
            format_detected_controller_label(PROXY_CTRL_DS_BT_31),
            Some("PlayStation DualSense (HID Bluetooth 0x31)")
        );

        // 2. DualSense 78B-padded (Windows HID max report size) & 10B Bluetooth short Report `0x01`
        //    WITH L2/R2 triggers held parse cleanly as BT short (`b0_i = 5`, `lt = 255`, `rt = 180`)!
        let mut bt78_trigs = [0u8; 78];
        bt78_trigs[0] = 0x01;
        bt78_trigs[1] = 128;
        bt78_trigs[2] = 128;
        bt78_trigs[5] = 0x06; // D-Pad Left
        bt78_trigs[6] = 0x02; // R1
        bt78_trigs[8] = 255;  // L2 held!
        bt78_trigs[9] = 180;  // R2 held!
        let p_bt78 = parse_sony_hid_report(SonyHidKind::DualSense, &bt78_trigs)
            .expect("78B-padded BT 0x01 with triggers held");
        assert_eq!((p_bt78.b0_i, p_bt78.b1_i), (5, 6));
        assert_eq!((p_bt78.lt, p_bt78.rt), (255, 180));
        assert_eq!(p_bt78.mask, 0x0100 | 0x0800);
        assert_eq!(p_bt78.detect_bit, PROXY_CTRL_DS_BT_01);

        // 3. Bluetooth & `\\.\hid#` & >256-char HID paths in both UTF-16 & ANSI!
        let long_bt_w: Vec<u16> = format!(
            "\\\\.\\HID#{{00001124-0000-1000-8000-00805f9b34fb}}_{}_VID&0002054C_PID&0CE6#9&1a2b3c4d&0&0000#{{4d1e55b2-f16f-11cf-88cb-001111000030}}\0",
            "x".repeat(220)
        )
        .encode_utf16()
        .collect();
        assert_eq!(unsafe { classify_sony_hid_path_w(long_bt_w.as_ptr()) }, SonyHidKind::DualSense);
        let ansi_bt = b"\\\\?\\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&0df2#8&1234\0";
        assert_eq!(unsafe { classify_sony_hid_path_a(ansi_bt.as_ptr()) }, SonyHidKind::DualSense);
        let ansi_ds4 = b"\\\\.\\hid#vid_054c&pid_09cc#7&abcd\0";
        assert_eq!(unsafe { classify_sony_hid_path_a(ansi_ds4.as_ptr()) }, SonyHidKind::DualShock4);

        // 4. `HidD_GetInputReport` & `CreateFileA` & `PeekMessageW/A` IAT matchers!
        assert!(matches!(
            match_iat_by_name("hid.dll", "HidD_GetInputReport"),
            Some(IatHookTarget::HidDGetInputReport)
        ));
        assert!(matches!(
            match_iat_by_name("kernel32.dll", "CreateFileA"),
            Some(IatHookTarget::CreateFileA)
        ));
        assert!(matches!(
            match_iat_by_name("user32.dll", "PeekMessageW"),
            Some(IatHookTarget::PeekMessageW)
        ));
        assert!(matches!(
            match_iat_by_name("user32.dll", "PeekMessageA"),
            Some(IatHookTarget::PeekMessageA)
        ));

        // 5. `F7` (`open_vk`) ALWAYS blocked on `UP` / `BREAK` across WndProc, RawInput, SDL,
        //    AND `PeekMessageW` (`PM_REMOVE` neutralizes to `WM_NULL`, while `PM_NOREMOVE` and
        //    unrelated keys like `'W'` pass through 100% untouched!).
        let open_vk = karma_dx12::open_key_vk();
        assert_eq!(open_vk, 0x76);

        // RawInput `RI_KEY_BREAK` for `F7` without prior `DOWN` -> STILL neutralized!
        let mut f7_break = RawInputKeyboardPacket {
            header: RawInputHeader {
                dw_type: RIM_TYPEKEYBOARD,
                dw_size: std::mem::size_of::<RawInputKeyboardPacket>() as u32,
                h_device: std::ptr::null_mut(),
                w_param: 0,
            },
            keyboard: RawKeyboard {
                make_code: 0x41,
                flags: 0x0001, // RI_KEY_BREAK
                reserved: 0,
                vkey: open_vk as u16,
                message: WM_KEYUP,
                extra_information: 0,
            },
        };
        unsafe {
            filter_raw_input_packet(
                (&mut f7_break as *mut RawInputKeyboardPacket).cast(),
                std::mem::size_of::<RawInputKeyboardPacket>(),
            );
        }
        assert_eq!(f7_break.keyboard.vkey, 0, "F7 RI_KEY_BREAK must always be neutralized");
        assert_eq!(f7_break.keyboard.message, 0);

        // SDL3 `KEY_UP` for `F7` (scancode 64) without prior `KEY_DOWN` -> STILL swallowed!
        let mut ev_f7_up = [0u8; SDL3_EVENT_STRIDE];
        ev_f7_up[0..4].copy_from_slice(&SDL_EVENT_KEY_UP.to_le_bytes());
        ev_f7_up[24..28].copy_from_slice(&64u32.to_le_bytes());
        assert!(unsafe { should_swallow_sdl_event(ev_f7_up.as_ptr().cast(), false, true) });

        // `PeekMessage` filter: `PM_REMOVE` on `F7` DOWN/UP -> `WM_NULL`; `PM_NOREMOVE` & `'W'` untouched!
        let mut msg_f7 = WinMsg {
            hwnd: std::ptr::null_mut(),
            message: WM_KEYDOWN,
            _pad0: 0,
            wparam: open_vk as WPARAM,
            lparam: 1isize << 30, // repeat flag so test doesn't enqueue live toggle
            time: 0,
            pt_x: 0,
            pt_y: 0,
            _pad1: 0,
        };
        unsafe { peek_message_filter_open_key(&mut msg_f7, 0x0000, 1) }; // PM_NOREMOVE -> untouched!
        assert_eq!(msg_f7.message, WM_KEYDOWN);
        unsafe { peek_message_filter_open_key(&mut msg_f7, 0x0001, 1) }; // PM_REMOVE -> WM_NULL!
        assert_eq!(msg_f7.message, 0);
        assert_eq!(msg_f7.wparam, 0);

        let mut msg_w = WinMsg {
            hwnd: std::ptr::null_mut(),
            message: WM_KEYDOWN,
            _pad0: 0,
            wparam: 0x57, // 'W'
            lparam: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
            _pad1: 0,
        };
        unsafe { peek_message_filter_open_key(&mut msg_w, 0x0001, 1) };
        assert_eq!(msg_w.message, WM_KEYDOWN, "non-open keys must never be touched by PeekMessage hook");
        assert_eq!(msg_w.wparam, 0x57);

        clear_all_swallowed_input_bitmaps();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    struct TempDirGuard(PathBuf);

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn v335_resolve_proxy_stuff_dir_candidates_all_layouts() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("karma_proxy_v335_stuff_dir_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let _cleanup = TempDirGuard(root.clone());

        // 1. Standard drop-in `bin\dxgi.dll` with existing `bin\karmaStuff`.
        let case1 = root.join("case_bin");
        let bin1 = case1.join("bin");
        let bin1_stuff = bin1.join("karmaStuff");
        std::fs::create_dir_all(&bin1_stuff).unwrap();
        assert_eq!(
            resolve_proxy_stuff_dir_candidates(Some(&bin1), Some(&bin1)),
            bin1_stuff
        );

        // 2. `mods\KARMADX12.dll` (and uppercase `MODS\`) with parent `<root>\karmaStuff`.
        let case2 = root.join("case_mods_parent");
        let mods2 = case2.join("mods");
        let bin2 = case2.join("bin");
        let parent2_stuff = case2.join("karmaStuff");
        std::fs::create_dir_all(&mods2).unwrap();
        std::fs::create_dir_all(&bin2).unwrap();
        std::fs::create_dir_all(&parent2_stuff).unwrap();
        assert_eq!(
            resolve_proxy_stuff_dir_candidates(Some(&mods2), Some(&bin2)),
            parent2_stuff
        );

        let case2_upper = root.join("case_mods_upper");
        let mods2_upper = case2_upper.join("MODS");
        let parent2_upper_stuff = case2_upper.join("karmaStuff");
        std::fs::create_dir_all(&mods2_upper).unwrap();
        std::fs::create_dir_all(&parent2_upper_stuff).unwrap();
        assert_eq!(
            resolve_proxy_stuff_dir_candidates(Some(&mods2_upper), None),
            parent2_upper_stuff
        );

        // 3. When BOTH `mods\karmaStuff` and `<root>\karmaStuff` exist, prefer `<dll_dir>\karmaStuff`.
        let mods2_stuff = mods2.join("karmaStuff");
        std::fs::create_dir_all(&mods2_stuff).unwrap();
        assert_eq!(
            resolve_proxy_stuff_dir_candidates(Some(&mods2), Some(&bin2)),
            mods2_stuff
        );

        // 4. `mods\KARMADX12.dll` without local/parent `karmaStuff`, falling back to `<exe_dir>\karmaStuff`.
        let case4 = root.join("case_exe_stuff");
        let mods4 = case4.join("mods");
        let bin4 = case4.join("bin");
        let exe4_stuff = bin4.join("karmaStuff");
        std::fs::create_dir_all(&mods4).unwrap();
        std::fs::create_dir_all(&exe4_stuff).unwrap();
        assert_eq!(
            resolve_proxy_stuff_dir_candidates(Some(&mods4), Some(&bin4)),
            exe4_stuff
        );

        // 5. Injector DLL in arbitrary folder (`tools\`), finding `<exe_dir>\..\karmaStuff`.
        let case5 = root.join("case_injector_exe_parent");
        let tools5 = case5.join("tools");
        let app5_bin = case5.join("app").join("bin");
        let app5_stuff = case5.join("app").join("karmaStuff");
        std::fs::create_dir_all(&tools5).unwrap();
        std::fs::create_dir_all(&app5_bin).unwrap();
        std::fs::create_dir_all(&app5_stuff).unwrap();
        // A plain file named `karmaStuff` next to the DLL must NOT shadow the real directory.
        std::fs::write(tools5.join("karmaStuff"), b"not-a-dir").unwrap();
        assert_eq!(
            resolve_proxy_stuff_dir_candidates(Some(&tools5), Some(&app5_bin)),
            app5_stuff
        );

        // 6. Fresh install fallback: no `karmaStuff` exists anywhere -> `<dll_dir>\karmaStuff`.
        let case6 = root.join("case_fallback");
        let dll6 = case6.join("mods");
        let exe6 = case6.join("bin");
        std::fs::create_dir_all(&dll6).unwrap();
        std::fs::create_dir_all(&exe6).unwrap();
        assert_eq!(
            resolve_proxy_stuff_dir_candidates(Some(&dll6), Some(&exe6)),
            dll6.join("karmaStuff")
        );
        assert_eq!(
            resolve_proxy_stuff_dir_candidates(None, Some(&exe6)),
            exe6.join("karmaStuff")
        );
    }

    #[test]
    fn v335_non_primary_dxgi_role_dynamic_guard_and_iat_matching() {
        const SELF_BASE: usize = 0x7FF9_0000_0000;
        const SELF_SIZE: usize = 0x0040_0000;
        const SYS_DXGI_BASE: usize = 0x7FFA_1000_0000;
        const SYS_FACTORY1: usize = SYS_DXGI_BASE + 0x1234;
        const CHAIN_FACTORY1: usize = 0x7FF8_5000_2000;

        // 1. Primary `dxgi.dll` drop-in stays 100% untouched.
        assert_eq!(
            classify_proxy_load_role(SELF_BASE, SELF_BASE, Some("dxgi.dll"), false),
            ProxyLoadRole::PrimaryDxgi
        );
        assert_eq!(
            classify_proxy_load_role(SELF_BASE, SELF_BASE, Some("DXGI.DLL"), false),
            ProxyLoadRole::PrimaryDxgi
        );
        assert_eq!(
            classify_proxy_load_role(0, SYS_DXGI_BASE, Some("KARMADX12.dll"), false),
            ProxyLoadRole::PrimaryDxgi
        );

        // 2. `mods\KARMADX12.dll` (both before and after `System32\dxgi.dll` loads) and injected
        //    copies loaded alongside an existing `dxgi.dll` activate `NonPrimaryDxgi` mode.
        assert_eq!(
            classify_proxy_load_role(SELF_BASE, 0, Some("KARMADX12.dll"), false),
            ProxyLoadRole::NonPrimaryDxgi
        );
        assert_eq!(
            classify_proxy_load_role(SELF_BASE, SYS_DXGI_BASE, Some("KARMADX12.dll"), false),
            ProxyLoadRole::NonPrimaryDxgi
        );
        assert_eq!(
            classify_proxy_load_role(SELF_BASE, SYS_DXGI_BASE, Some("dxgi.dll"), false),
            ProxyLoadRole::NonPrimaryDxgi
        );

        // 3. Another copy of KARMA already acting as primary `dxgi.dll` -> `DuplicateProxy`.
        assert_eq!(
            classify_proxy_load_role(SELF_BASE, SYS_DXGI_BASE, Some("KARMADX12.dll"), true),
            ProxyLoadRole::DuplicateProxy
        );

        // 4. Dynamic `GetProcAddress` DXGI guard: disabled in primary mode, active in non-primary
        //    mode, and immune to self-module / self-range / duplicate-proxy recursion.
        assert!(!should_intercept_dynamic_dxgi_proc(
            false,
            SYS_DXGI_BASE,
            SELF_BASE,
            SELF_SIZE,
            SYS_FACTORY1,
            false
        ));
        assert!(should_intercept_dynamic_dxgi_proc(
            true,
            SYS_DXGI_BASE,
            SELF_BASE,
            SELF_SIZE,
            SYS_FACTORY1,
            false
        ));
        assert!(!should_intercept_dynamic_dxgi_proc(
            true,
            SELF_BASE,
            SELF_BASE,
            SELF_SIZE,
            SYS_FACTORY1,
            false
        ));
        assert!(!should_intercept_dynamic_dxgi_proc(
            true,
            SYS_DXGI_BASE,
            SELF_BASE,
            SELF_SIZE,
            SELF_BASE + 0x5678,
            false
        ));
        assert!(!should_intercept_dynamic_dxgi_proc(
            true,
            SYS_DXGI_BASE,
            SELF_BASE,
            SELF_SIZE,
            SYS_FACTORY1,
            true
        ));

        // 5. Chained / IAT dispatch anti-recursion guard covers `mods\` mode too.
        assert_eq!(
            resolve_chained_export_addr(CHAIN_FACTORY1, SYS_FACTORY1, SELF_BASE, SELF_SIZE),
            CHAIN_FACTORY1
        );
        assert_eq!(
            resolve_chained_export_addr(0, SYS_FACTORY1, SELF_BASE, SELF_SIZE),
            SYS_FACTORY1
        );
        assert_eq!(
            resolve_chained_export_addr(SELF_BASE + 0x1000, SYS_FACTORY1, SELF_BASE, SELF_SIZE),
            SYS_FACTORY1
        );

        // 6. DXGI IAT matchers and bitmask formatting.
        assert_eq!(
            match_iat_by_name("dxgi.dll", "CreateDXGIFactory"),
            Some(IatHookTarget::DxgiCreateFactory)
        );
        assert_eq!(
            match_iat_by_name("dxgi.dll", "CreateDXGIFactory1"),
            Some(IatHookTarget::DxgiCreateFactory1)
        );
        assert_eq!(
            match_iat_by_name("dxgi.dll", "CreateDXGIFactory2"),
            Some(IatHookTarget::DxgiCreateFactory2)
        );
        assert!(match_iat_by_name("dxgi.dll", "DXGIGetDebugInterface1").is_none());
        let dxgi_bits = IatHookTarget::DxgiCreateFactory.bit()
            | IatHookTarget::DxgiCreateFactory1.bit()
            | IatHookTarget::DxgiCreateFactory2.bit();
        assert_eq!(dxgi_bits.count_ones(), 3);
        let formatted = format_hook_bits(dxgi_bits);
        assert!(formatted.contains("dxgi.dll!CreateDXGIFactory"));
        assert!(formatted.contains("dxgi.dll!CreateDXGIFactory1"));
        assert!(formatted.contains("dxgi.dll!CreateDXGIFactory2"));

        // 7. Hidden DX12 vtable-probe swapchain guard: skips tiny hidden probe windows (1x1..128x128)
        //    created by third-party overlay/hook loaders while preserving real hidden startup/test
        //    swapchains (e.g. 640x360, 1280x720) and all visible windows.
        assert!(is_hidden_probe_swapchain(1, 1, false));
        assert!(is_hidden_probe_swapchain(8, 8, false));
        assert!(is_hidden_probe_swapchain(64, 64, false));
        assert!(is_hidden_probe_swapchain(100, 100, false));
        assert!(is_hidden_probe_swapchain(128, 128, false));
        assert!(!is_hidden_probe_swapchain(64, 64, true));
        assert!(!is_hidden_probe_swapchain(640, 360, false));
        assert!(!is_hidden_probe_swapchain(1280, 720, false));
        assert!(!is_hidden_probe_swapchain(0, 0, false));
    }

    #[test]
    fn v336_late_attach_probe_state_machine_and_device_queue_matching() {
        // 1. `LateAttachState` round-trip & `ID3D12CommandQueue::ExecuteCommandLists` COM slot 10.
        assert_eq!(D3D12_COMMAND_QUEUE_EXEC_SLOT, 10);
        for (raw, expected) in [
            (0, LateAttachState::Idle),
            (1, LateAttachState::Armed),
            (2, LateAttachState::Probing),
            (3, LateAttachState::HooksInstalled),
            (4, LateAttachState::Attached),
            (5, LateAttachState::Exhausted),
            (99, LateAttachState::Idle),
        ] {
            assert_eq!(LateAttachState::from_u8(raw), expected);
        }

        // 2. Wait-loop state machine:
        //    - Normal `PrimaryDxgi` (`Idle`) exits immediately (never probes).
        assert_eq!(
            eval_late_attach_wait_step(LateAttachState::Idle, false, false, false, true, 5000, 5000),
            LateAttachWaitStep::AbortExit
        );
        //    - Detaching exits immediately.
        assert_eq!(
            eval_late_attach_wait_step(LateAttachState::Armed, true, false, false, true, 5000, 5000),
            LateAttachWaitStep::AbortExit
        );
        //    - Normal factory attach (`first_present_logged` OR `has_registered_swapchain`) aborts cleanly.
        assert_eq!(
            eval_late_attach_wait_step(LateAttachState::Armed, false, true, false, true, 500, 500),
            LateAttachWaitStep::AbortAlreadyAttached
        );
        assert_eq!(
            eval_late_attach_wait_step(LateAttachState::Armed, false, false, true, true, 500, 500),
            LateAttachWaitStep::AbortAlreadyAttached
        );
        //    - Non-DX12 process (`d3d12.dll` not loaded) never probes and times out cleanly at 30 s.
        assert_eq!(
            eval_late_attach_wait_step(LateAttachState::Armed, false, false, false, false, 0, 3500),
            LateAttachWaitStep::KeepWaiting
        );
        assert_eq!(
            eval_late_attach_wait_step(
                LateAttachState::Armed,
                false,
                false,
                false,
                false,
                0,
                LATE_ATTACH_MAX_WAIT_FOR_D3D12_MS
            ),
            LateAttachWaitStep::AbortExit
        );
        //    - DX12 process (`d3d12.dll` loaded) with no swapchain waits until 3.5 s, then runs probe.
        assert_eq!(
            eval_late_attach_wait_step(
                LateAttachState::Armed,
                false,
                false,
                false,
                true,
                LATE_ATTACH_DELAY_MS - 100,
                LATE_ATTACH_DELAY_MS - 100
            ),
            LateAttachWaitStep::KeepWaiting
        );
        assert_eq!(
            eval_late_attach_wait_step(
                LateAttachState::Armed,
                false,
                false,
                false,
                true,
                LATE_ATTACH_DELAY_MS,
                LATE_ATTACH_DELAY_MS
            ),
            LateAttachWaitStep::RunProbe
        );

        // 3. `ExecuteCommandLists` queue recording guard: accepts ONLY `DIRECT` queues with valid
        //    non-zero canonical device ID while `HooksInstalled`, rejecting compute/copy & duplicates.
        let existing = [0x1000usize];
        assert!(should_record_late_queue(
            LateAttachState::HooksInstalled,
            true,
            0x2000,
            &existing
        ));
        assert!(!should_record_late_queue(
            LateAttachState::HooksInstalled,
            false,
            0x2000,
            &existing
        ));
        assert!(!should_record_late_queue(
            LateAttachState::HooksInstalled,
            true,
            0,
            &existing
        ));
        assert!(!should_record_late_queue(
            LateAttachState::HooksInstalled,
            true,
            0x1000,
            &existing
        ));
        assert!(!should_record_late_queue(
            LateAttachState::Attached,
            true,
            0x2000,
            &existing
        ));
        assert!(!should_record_late_queue(
            LateAttachState::Probing,
            true,
            0x2000,
            &existing
        ));

        // 4. Device-to-queue matching helper on multi-device table.
        let captured = [(0x1000usize, "queue_a"), (0x2000usize, "queue_b")];
        assert_eq!(match_late_queue_index_by_device(&captured, 0x1000), Some(0));
        assert_eq!(match_late_queue_index_by_device(&captured, 0x2000), Some(1));
        assert_eq!(match_late_queue_index_by_device(&captured, 0x3000), None);
        assert_eq!(match_late_queue_index_by_device(&captured, 0), None);

        // 5. Closed-menu map-exit input audit: when KARMA is closed (`!is_open()`), Escape/M/P/B
        //    and gamepad B/Circle + Start are never blocked or swallowed by proxy hooks.
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("karma_proxy_v336_closed_input_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let _cleanup = TempDirGuard(tmp.clone());
        assert!(karma_dx12::enable_proxy_mode(Some(tmp)));
        clear_all_swallowed_input_bitmaps();
        assert!(!karma_dx12::is_open());
        for vk in [0x1Bu32, 0x4D, 0x50, 0x42] {
            // VK_ESCAPE, 'M', 'P', 'B'
            assert!(!karma_dx12::blocks_game_vk(vk), "closed menu must never block vk 0x{vk:02X}");
        }
        for sc in [41u32, 16, 19, 5] {
            // SDL Escape, M, P, B
            assert!(
                !karma_dx12::blocks_game_sdl_scancode(sc),
                "closed menu must never block SDL scancode {sc}"
            );
        }
        // XInput B (0x2000) & Start (0x0010) and SDL B/Circle (1) & Start (6) untouched when closed.
        assert_eq!(karma_dx12::xinput_suppressed_buttons_mask_for(0, 0x2010), 0);
        assert!(!karma_dx12::blocks_game_sdl_gamepad_button(1));
        assert!(!karma_dx12::blocks_game_sdl_gamepad_button(6));
    }

    #[test]
    fn v338_order_sensitive_xinput_and_sony_hid_chord_suppression() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("karma_proxy_v338_order_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let _cleanup = TempDirGuard(tmp.clone());
        assert!(karma_dx12::enable_proxy_mode(Some(tmp)));
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        let prev_on = karma_dx12::config::pad_open_combo_enabled();
        let prev_mask = karma_dx12::config::pad_open_combo_mask();
        let prev_trig = karma_dx12::config::pad_open_combo_trigger();
        karma_dx12::config::set_pad_open_combo_config_ordered(
            true,
            karma_dx12::config::PAD_OPEN_COMBO_DEFAULT,
            0,
        );

        static MOCK_XB_BUTTONS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_xinput_get_state(
            _user_index: u32,
            p_state: *mut XInputState,
        ) -> u32 {
            if !p_state.is_null() {
                unsafe {
                    (*p_state) = XInputState {
                        dw_packet_number: 1,
                        gamepad: XInputGamepad {
                            w_buttons: MOCK_XB_BUTTONS.load(Ordering::Relaxed) as u16,
                            b_left_trigger: 0,
                            b_right_trigger: 0,
                            s_thumb_lx: 0,
                            s_thumb_ly: 0,
                            s_thumb_rx: 0,
                            s_thumb_ry: 0,
                        },
                    };
                }
            }
            0
        }
        let prev_orig = ORIG_XINPUT_1_4.swap(
            mock_xinput_get_state as *const () as usize,
            Ordering::AcqRel,
        );
        let mut st = XInputState {
            dw_packet_number: 0,
            gamepad: XInputGamepad {
                w_buttons: 0,
                b_left_trigger: 0,
                b_right_trigger: 0,
                s_thumb_lx: 0,
                s_thumb_ly: 0,
                s_thumb_rx: 0,
                s_thumb_ry: 0,
            },
        };

        // 1. Reversed XInput (`D-Pad Down` first, then `RB + D-Pad Down`) MUST NOT mask `D-Pad Down`!
        MOCK_XB_BUTTONS.store(0x0002, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut st) }, 0);
        assert_eq!(st.gamepad.w_buttons, 0x0002);
        MOCK_XB_BUTTONS.store(0x0200 | 0x0002, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut st) }, 0);
        assert_eq!(
            st.gamepad.w_buttons,
            0x0200 | 0x0002,
            "reversed Down -> RB+Down must NOT suppress D-Pad Down in XInput proxy"
        );

        // 2. Release, then ordered XInput (`RB` first, then `RB + D-Pad Down`) MUST suppress `D-Pad Down`!
        MOCK_XB_BUTTONS.store(0, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut st) }, 0);
        MOCK_XB_BUTTONS.store(0x0200, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut st) }, 0);
        assert_eq!(st.gamepad.w_buttons, 0x0200);
        MOCK_XB_BUTTONS.store(0x0200 | 0x0002, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut st) }, 0);
        assert_eq!(
            st.gamepad.w_buttons, 0x0200,
            "ordered RB -> RB+Down must suppress D-Pad Down (0x0002) while preserving RB"
        );

        // Cleanup
        MOCK_XB_BUTTONS.store(0, Ordering::Relaxed);
        let _ = unsafe { hook_xinput_get_state_1_4(0, &mut st) };
        ORIG_XINPUT_1_4.store(prev_orig, Ordering::Release);
        karma_dx12::config::set_pad_open_combo_config_ordered(prev_on, prev_mask, prev_trig);
    }

    #[test]
    fn v339_dualsense_hid_bt64_16slot_eviction_cancel_io_and_heap_safety_guards() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("karma_proxy_v339_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));
        reset_direct_hid_tracking_tables();

        // 1. DualSense BT short Report `0x01` zero-padded to 64B WITH resting L2 trigger noise
        //    whose low nibble is > 8 (e.g. `0x1F = 31`, impossible for USB `b0` hat!) MUST parse
        //    as BT short (`b0=5, b1=6`) so `R1 + D-Pad Down` is never lost!
        let mut ds_bt64_trig_noise = [0u8; 64];
        ds_bt64_trig_noise[0] = 0x01;
        ds_bt64_trig_noise[1] = 128;
        ds_bt64_trig_noise[2] = 128;
        ds_bt64_trig_noise[5] = 0x04; // D-Pad Down (S)
        ds_bt64_trig_noise[6] = 0x02; // R1
        ds_bt64_trig_noise[8] = 0x1F; // Resting/light L2 trigger (low nibble 0xF > 8)
        ds_bt64_trig_noise[9] = 0x03; // Light R2 trigger
        let p = parse_sony_hid_report(SonyHidKind::DualSense, &ds_bt64_trig_noise)
            .expect("64B BT short 0x01 with L2 trigger noise must parse");
        assert_eq!((p.b0_i, p.b1_i, p.lt, p.rt), (5, 6, 0x1F, 0x03));
        assert_eq!(p.mask, 0x0800 | 0x0080, "R1 + D-Pad Down must decode cleanly");
        assert_eq!(p.detect_bit, PROXY_CTRL_DS_BT_01);

        // 2. Extended 8-hex-digit BT HID paths classify cleanly.
        assert_eq!(
            classify_sony_hid_path_str("{00001124-0000-1000-8000-00805f9b34fb}_vid&0000054c_pid&00000ce6#8&1"),
            SonyHidKind::DualSense
        );
        assert_eq!(
            classify_sony_hid_path_str("{00001124-0000-1000-8000-00805f9b34fb}_vid&0003054c_pid&00000df2#8&2"),
            SonyHidKind::DualSense
        );

        // 3. 16-slot `SONY_HID_HANDLES` table + ring eviction: registering 20 handles never locks out #17..#20!
        for i in 1usize..=20usize {
            register_sony_hid_handle(0x1000 + i * 4, SonyHidKind::DualSense);
        }
        assert_eq!(
            lookup_sony_hid_handle(0x1000 + 20 * 4),
            SonyHidKind::DualSense,
            "fresh DualSense handle after 16+ stale handles must be registered via ring eviction"
        );

        // 4. `CancelIo` / `CancelIoEx` immediately purge pending `OVERLAPPED` buffers (prevents `0xC0000374` UAF!).
        reset_direct_hid_tracking_tables();
        let h_pad = 0x2200usize;
        register_sony_hid_handle(h_pad, SonyHidKind::DualSense);
        let mut fake_buf = [0xAAu8; 64];
        let mut ov = WinOverlapped {
            internal: 0,
            internal_high: 64,
            offset_or_ptr: 0,
            h_event: std::ptr::null_mut(),
        };
        stash_pending_hid_overlapped(
            (&mut ov as *mut WinOverlapped) as usize,
            h_pad,
            fake_buf.as_mut_ptr() as usize,
            fake_buf.len(),
            SonyHidKind::DualSense,
        );
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 1);

        unsafe extern "system" fn mock_cancel_io_ex(
            _h: *mut c_void,
            _ov: *mut WinOverlapped,
        ) -> i32 {
            1
        }
        let prev_cancel_ex = ORIG_CANCEL_IO_EX.swap(
            mock_cancel_io_ex as *const () as usize,
            Ordering::AcqRel,
        );
        assert_eq!(unsafe { hook_cancel_io_ex(h_pad as *mut c_void, &mut ov) }, 1);
        assert_eq!(
            PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire),
            0,
            "CancelIoEx must purge stashed OVERLAPPED entry immediately"
        );
        ORIG_CANCEL_IO_EX.store(prev_cancel_ex, Ordering::Release);

        // 5. Closed-handle UAF guard in `finish_overlapped_hid_result`: if `h_file` is no longer in
        //    `SONY_HID_HANDLES`, `finish_overlapped_hid_result` MUST NOT write into `buf`!
        let mut untouched = [0u8; 78];
        untouched[0] = 0x31;
        untouched[1] = 0x21;
        untouched[2] = 128;
        untouched[3] = 128;
        untouched[9] = 0x04; // D-Pad Down
        let dead_h = 0x3300usize;
        stash_pending_hid_overlapped(
            (&mut ov as *mut WinOverlapped) as usize,
            dead_h,
            untouched.as_mut_ptr() as usize,
            untouched.len(),
            SonyHidKind::DualSense,
        );
        let mut xfer = 78u32;
        unsafe {
            finish_overlapped_hid_result(dead_h as *mut c_void, &mut ov, &mut xfer, 1);
        }
        assert_eq!(
            untouched[9], 0x04,
            "unregistered/closed handle must NEVER mutate stashed OVERLAPPED buffer"
        );

        // 6. `sdl_peep_events_impl` clamps buggy `count > numevents` so it NEVER overflows caller buffer!
        unsafe extern "C" fn mock_buggy_peep(
            _events: *mut c_void,
            _numevents: i32,
            _action: i32,
            _min: u32,
            _max: u32,
        ) -> i32 {
            999 // Buggy wrapper claiming more events than `numevents`!
        }
        let prev_peep = ORIG_SDL3_PEEP_EVENTS.swap(
            mock_buggy_peep as *const () as usize,
            Ordering::AcqRel,
        );
        let mut one_ev = [0u8; SDL3_EVENT_STRIDE];
        let got = unsafe {
            hook_sdl3_peep_events(one_ev.as_mut_ptr().cast(), 1, SDL_GETEVENT, 0, 0xFFFF)
        };
        assert_eq!(got, 1, "sdl_peep_events_impl must clamp loop to numevents (zero OOB copy!)");
        ORIG_SDL3_PEEP_EVENTS.store(prev_peep, Ordering::Release);

        // 7. Null `this` COM vtable guards & `CancelIo`/`CancelIoEx` IAT matchers & Atomic PASSTHRU layout!
        assert_eq!(
            unsafe { hooked_present(std::ptr::null_mut(), 0, 0) },
            HRESULT(-2147467261i32)
        );
        assert_eq!(
            unsafe {
                hooked_create_swapchain(
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            },
            HRESULT(-2147467261i32)
        );
        assert_eq!(
            match_iat_by_name("kernel32.dll", "CancelIo"),
            Some(IatHookTarget::CancelIo)
        );
        assert_eq!(
            match_iat_by_name("api-ms-win-core-io-l1-1-0.dll", "CancelIoEx"),
            Some(IatHookTarget::CancelIoEx)
        );
        assert_eq!(std::mem::size_of::<AtomicUsize>(), 8);

        reset_direct_hid_tracking_tables();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v343_keyboard_only_ini_parse_gating_xinput_backoff_passthrough_and_lockfree_hid() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("karma_v343_proxy_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));

        let prev_ctrl = karma_dx12::config::controller_support_enabled();
        let prev_block = karma_dx12::block_all_game_input_while_open();
        let prev_pass = karma_dx12::config::controller_passthrough_while_open();
        let prev_early_ready = EARLY_CTRL_CFG_READY.load(Ordering::Acquire);
        let prev_early_sup = EARLY_CTRL_SUPPORT.load(Ordering::Acquire);

        // 1. P0 `#60`: Early `karmaConfig.ini` parser (BOM, sections, inline comments, defaults).
        assert_eq!(
            parse_controller_support_from_ini("\u{feff}[controls]\ncontroller_support = false ; kb only\n"),
            Some(false)
        );
        assert_eq!(
            parse_controller_support_from_ini("[settings]\ncontroller_support = 0\n"),
            Some(false)
        );
        assert_eq!(
            parse_controller_support_from_ini("[controls]\ncontroller_support = true # pad on\n"),
            Some(true)
        );
        assert_eq!(
            parse_controller_support_from_ini("[hud]\ncontroller_support = false\n"),
            None,
            "unrelated section must not toggle controller_support"
        );
        assert_eq!(parse_controller_support_from_ini("[controls]\ncontroller_glyphs = 2\n"), None);
        let ini_path = tmp.join("karmaConfig.ini");
        std::fs::write(&ini_path, "[controls]\ncontroller_support = false\n").unwrap();
        assert!(!read_controller_support_from_dir(&tmp));
        std::fs::write(&ini_path, "[controls]\ncontroller_support = true\n").unwrap();
        assert!(read_controller_support_from_dir(&tmp));

        // 2. P0 `#60`: Two-phase IAT hook classification & deduplication (`PHASE_CORE` vs `PHASE_CTRL`).
        for core_t in [
            IatHookTarget::GetAsyncKeyState,
            IatHookTarget::GetKeyState,
            IatHookTarget::GetKeyboardState,
            IatHookTarget::GetRawInputData,
            IatHookTarget::GetRawInputBuffer,
            IatHookTarget::PeekMessageW,
            IatHookTarget::PeekMessageA,
            IatHookTarget::GetProcAddress,
            IatHookTarget::Sdl3PollEvent,
            IatHookTarget::SdlGetKeyboardState,
            IatHookTarget::SdlGetMouseState,
            IatHookTarget::DxgiCreateFactory1,
        ] {
            assert!(!core_t.is_controller_or_hid(), "{core_t:?} must be PHASE_CORE");
        }
        for ctrl_t in [
            IatHookTarget::XInput14,
            IatHookTarget::XInput14Ex,
            IatHookTarget::XInput910,
            IatHookTarget::XInput13,
            IatHookTarget::XInput13Ex,
            IatHookTarget::HidPGetUsageValue,
            IatHookTarget::HidPGetUsages,
            IatHookTarget::HidDGetAttributes,
            IatHookTarget::HidDGetInputReport,
            IatHookTarget::CreateFileW,
            IatHookTarget::CreateFileA,
            IatHookTarget::ReadFile,
            IatHookTarget::GetOverlappedResult,
            IatHookTarget::GetOverlappedResultEx,
            IatHookTarget::CancelIo,
            IatHookTarget::CancelIoEx,
            IatHookTarget::CloseHandle,
            IatHookTarget::Sdl3GetGamepadButton,
            IatHookTarget::Sdl2GetGamepadButton,
            IatHookTarget::Sdl3GetGamepadAxis,
            IatHookTarget::Sdl2GetGamepadAxis,
            IatHookTarget::Sdl3GetJoystickHat,
            IatHookTarget::Sdl2GetJoystickHat,
        ] {
            assert!(ctrl_t.is_controller_or_hid(), "{ctrl_t:?} must be PHASE_CTRL");
        }
        let fake_mod_base = 0x7FFF_0123_0000usize;
        assert_eq!(claim_module_phases(fake_mod_base, MODULE_PHASE_CORE), MODULE_PHASE_CORE);
        assert_eq!(claim_module_phases(fake_mod_base, MODULE_PHASE_CORE), 0);
        assert_eq!(
            claim_module_phases(fake_mod_base, MODULE_PHASE_CORE | MODULE_PHASE_CTRL),
            MODULE_PHASE_CTRL
        );
        assert_eq!(
            claim_module_phases(fake_mod_base, MODULE_PHASE_CORE | MODULE_PHASE_CTRL),
            0
        );
        for (slot, ph) in HOOKED_MODULE_BASES.iter().zip(HOOKED_MODULE_PHASES.iter()) {
            if slot.load(Ordering::Acquire) == fake_mod_base {
                slot.store(0, Ordering::Release);
                ph.store(0, Ordering::Release);
            }
        }

        // 3. P0 `#60`: Dynamic `GetProcAddress` skips controller/HID/file hooks when Keyboard-Only!
        unsafe extern "system" fn mock_gpa_v343(
            _hmod: *mut c_void,
            name: *const u8,
        ) -> *mut c_void {
            if name.is_null() {
                return std::ptr::null_mut();
            }
            let s = unsafe { std::ffi::CStr::from_ptr(name.cast()) }.to_bytes();
            match s {
                b"SDL_GetGamepadButton" => 0x5110_0001usize as *mut c_void,
                b"SDL_GetKeyboardState" => 0x5110_0002usize as *mut c_void,
                b"CreateFileW" => 0x5110_0003usize as *mut c_void,
                b"CloseHandle" => 0x5110_0004usize as *mut c_void,
                _ => std::ptr::null_mut(),
            }
        }
        let prev_gpa = ORIG_GET_PROC_ADDRESS.swap(
            mock_gpa_v343 as *const () as usize,
            Ordering::AcqRel,
        );
        let prev_sdl_btn = ORIG_SDL3_GET_GAMEPAD_BUTTON.swap(0, Ordering::AcqRel);
        let prev_sdl_kbd = ORIG_SDL_GET_KEYBOARD_STATE.swap(0, Ordering::AcqRel);
        let prev_cfw = ORIG_CREATE_FILE_W.swap(0, Ordering::AcqRel);
        let prev_ch = ORIG_CLOSE_HANDLE.swap(0, Ordering::AcqRel);
        karma_dx12::config::set_controller_support_enabled(false);
        EARLY_CTRL_CFG_READY.store(true, Ordering::Release);
        EARLY_CTRL_SUPPORT.store(false, Ordering::Release);
        let fake_sdl = 0x4444_0000usize as *mut c_void;
        let k32 = unsafe { GetModuleHandleA(b"kernel32.dll\0".as_ptr()) };
        assert_eq!(
            unsafe { hook_get_proc_address(fake_sdl, b"SDL_GetGamepadButton\0".as_ptr()) } as usize,
            0x5110_0001,
            "keyboard-only mode must return real unhooked SDL_GetGamepadButton"
        );
        assert_eq!(
            unsafe { hook_get_proc_address(fake_sdl, b"SDL_GetKeyboardState\0".as_ptr()) } as usize,
            hook_sdl_get_keyboard_state as *const () as usize,
            "keyboard-only mode must STILL hook SDL_GetKeyboardState"
        );
        if !k32.is_null() {
            assert_eq!(
                unsafe { hook_get_proc_address(k32, b"CreateFileW\0".as_ptr()) } as usize,
                0x5110_0003,
                "keyboard-only mode must return real unhooked CreateFileW"
            );
            assert_eq!(
                unsafe { hook_get_proc_address(k32, b"CloseHandle\0".as_ptr()) } as usize,
                0x5110_0004,
                "keyboard-only mode must return real unhooked CloseHandle"
            );
        }
        ORIG_GET_PROC_ADDRESS.store(prev_gpa, Ordering::Release);
        ORIG_SDL3_GET_GAMEPAD_BUTTON.store(prev_sdl_btn, Ordering::Release);
        ORIG_SDL_GET_KEYBOARD_STATE.store(prev_sdl_kbd, Ordering::Release);
        ORIG_CREATE_FILE_W.store(prev_cfw, Ordering::Release);
        ORIG_CLOSE_HANDLE.store(prev_ch, Ordering::Release);

        // 4. P0 `#60`: Per-slot disconnected XInput cooldown backoff (`1.0 s -> 2.0 s`) in `xinput_get_state_filtered`.
        static MOCK_XI_CALLS: AtomicU32 = AtomicU32::new(0);
        static MOCK_XI_RET: AtomicU32 = AtomicU32::new(1167);
        unsafe extern "system" fn mock_xinput_backoff(idx: u32, p_state: *mut XInputState) -> u32 {
            let _ = idx;
            MOCK_XI_CALLS.fetch_add(1, Ordering::Relaxed);
            let r = MOCK_XI_RET.load(Ordering::Relaxed);
            if r == 0 && !p_state.is_null() {
                unsafe {
                    (*p_state) = XInputState {
                        dw_packet_number: 1,
                        gamepad: XInputGamepad {
                            w_buttons: 0xF20F, // A+B+X+Y+RB+D-Pad
                            b_left_trigger: 210,
                            b_right_trigger: 185,
                            s_thumb_lx: 16000,
                            s_thumb_ly: -14000,
                            s_thumb_rx: 9000,
                            s_thumb_ry: -8000,
                        },
                    };
                }
            }
            r
        }
        karma_dx12::config::set_controller_support_enabled(true);
        reset_host_xinput_backoff();
        MOCK_XI_CALLS.store(0, Ordering::Relaxed);
        MOCK_XI_RET.store(1167, Ordering::Relaxed);
        let prev_xi = ORIG_XINPUT_1_4.swap(mock_xinput_backoff as *const () as usize, Ordering::AcqRel);
        let mut xst = XInputState {
            dw_packet_number: 0,
            gamepad: XInputGamepad {
                w_buttons: 0,
                b_left_trigger: 0,
                b_right_trigger: 0,
                s_thumb_lx: 0,
                s_thumb_ly: 0,
                s_thumb_rx: 0,
                s_thumb_ry: 0,
            },
        };
        assert_eq!(unsafe { hook_xinput_get_state_1_4(2, &mut xst) }, 1167);
        assert_eq!(MOCK_XI_CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(HOST_XINPUT_DISCONN_MISSES[2].load(Ordering::Relaxed), 1);
        for _ in 0..8 {
            assert_eq!(unsafe { hook_xinput_get_state_1_4(2, &mut xst) }, 1167);
        }
        assert_eq!(
            MOCK_XI_CALLS.load(Ordering::Relaxed),
            1,
            "disconnected slot must short-circuit 1167 during 1s backoff without calling driver"
        );
        // Simulate cooldown expiry -> 2nd miss ramps to 2000 ms backoff!
        HOST_XINPUT_DISCONN_UNTIL_MS[2].store(1, Ordering::Release);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(2, &mut xst) }, 1167);
        assert_eq!(MOCK_XI_CALLS.load(Ordering::Relaxed), 2);
        assert_eq!(HOST_XINPUT_DISCONN_MISSES[2].load(Ordering::Relaxed), 2);
        assert_eq!(host_xinput_disconn_backoff_ms(2), 2000);
        // Simulate controller plugged in -> clears backoff immediately!
        MOCK_XI_RET.store(0, Ordering::Relaxed);
        HOST_XINPUT_DISCONN_UNTIL_MS[2].store(1, Ordering::Release);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(2, &mut xst) }, 0);
        assert_eq!(MOCK_XI_CALLS.load(Ordering::Relaxed), 3);
        assert_eq!(HOST_XINPUT_DISCONN_UNTIL_MS[2].load(Ordering::Acquire), 0);
        assert_eq!(HOST_XINPUT_DISCONN_MISSES[2].load(Ordering::Relaxed), 0);

        // 5. Controller Passthrough While Open (`controller_passthrough_while_open = true`):
        //    Triggers & sticks pass through across XInput, DualSense RawHID, HidP, & SDL while
        //    D-Pad/A/B stay suppressed and mouse/keyboard stay blocked!
        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());
        karma_dx12::set_block_all_game_input_while_open(true);
        karma_dx12::config::set_controller_passthrough_while_open(true);

        // 5a. XInput passthrough
        assert_eq!(unsafe { hook_xinput_get_state_1_4(2, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, 0xC200, "D-Pad+A+B masked, X+Y+RB intact");
        assert_eq!(xst.gamepad.b_left_trigger, 210);
        assert_eq!(xst.gamepad.b_right_trigger, 185);
        assert_eq!(xst.gamepad.s_thumb_lx, 16000);
        assert_eq!(xst.gamepad.s_thumb_ry, -8000);

        // 5b. Sony DualSense USB 0x01 HID report passthrough
        let mut ds_rep = [0u8; 64];
        ds_rep[0] = 0x01;
        ds_rep[1] = 220; // LX
        ds_rep[2] = 40;  // LY
        ds_rep[3] = 210; // RX
        ds_rep[4] = 50;  // RY
        ds_rep[5] = 200; // L2
        ds_rep[6] = 190; // R2
        ds_rep[8] = 0x04 | 0x10 | 0x20 | 0x40 | 0x80; // D-Pad Down + Square+Cross+Circle+Triangle
        ds_rep[9] = 0x02; // R1
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut ds_rep);
        assert_eq!(ds_rep[1], 220, "DualSense LX must pass through");
        assert_eq!(ds_rep[5], 200, "DualSense L2 must pass through");
        assert_eq!(ds_rep[6], 190, "DualSense R2 must pass through");
        assert_eq!(ds_rep[8], 0x98, "DualSense hat neutralized (0x08), Cross/Circle cleared, Square/Triangle kept");
        assert_eq!(ds_rep[9], 0x02, "DualSense R1 preserved");

        // 5c. SDL axis & event passthrough (mouse motion STILL blocked!)
        unsafe extern "C" fn mock_sdl_axis(_gp: *mut c_void, _axis: i32) -> i16 {
            24576
        }
        let prev_sdl_ax = ORIG_SDL3_GET_GAMEPAD_AXIS.swap(
            mock_sdl_axis as *const () as usize,
            Ordering::AcqRel,
        );
        assert_eq!(unsafe { hook_sdl3_get_gamepad_axis(std::ptr::null_mut(), 0) }, 24576);
        ORIG_SDL3_GET_GAMEPAD_AXIS.store(prev_sdl_ax, Ordering::Release);

        let mut ev_pad_axis = [0u8; SDL3_EVENT_STRIDE];
        ev_pad_axis[0..4].copy_from_slice(&SDL3_EVENT_GAMEPAD_AXIS_MOTION.to_le_bytes());
        assert!(!unsafe { should_swallow_sdl_event(ev_pad_axis.as_ptr().cast(), false, true) });
        let mut ev_mouse = [0u8; SDL3_EVENT_STRIDE];
        ev_mouse[0..4].copy_from_slice(&SDL_EVENT_MOUSE_MOTION.to_le_bytes());
        assert!(unsafe { should_swallow_sdl_event(ev_mouse.as_ptr().cast(), false, true) });

        // 5d. HidP_GetUsageValue passthrough (Hat still neutral, stick/trigger intact)
        unsafe extern "system" fn mock_hidp_val(
            _rt: u32,
            _up: u16,
            _lc: u16,
            usage: u16,
            val: *mut u32,
            _ppd: *mut c_void,
            _rep: *mut u8,
            _rlen: u32,
        ) -> i32 {
            if !val.is_null() {
                unsafe {
                    *val = if usage == HID_USAGE_GENERIC_HATSWITCH { 4 } else { 230 };
                }
            }
            HIDP_STATUS_SUCCESS
        }
        let prev_hidp_val = ORIG_HIDP_GET_USAGE_VALUE.swap(
            mock_hidp_val as *const () as usize,
            Ordering::AcqRel,
        );
        let mut v_hat = 0u32;
        let mut v_lx = 0u32;
        assert_eq!(
            unsafe {
                hook_hidp_get_usage_value(
                    HIDP_INPUT_REPORT,
                    HID_USAGE_PAGE_GENERIC_DESKTOP,
                    0,
                    HID_USAGE_GENERIC_HATSWITCH,
                    &mut v_hat,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(v_hat, HID_HATSWITCH_NEUTRAL);
        assert_eq!(
            unsafe {
                hook_hidp_get_usage_value(
                    HIDP_INPUT_REPORT,
                    HID_USAGE_PAGE_GENERIC_DESKTOP,
                    0,
                    0x30,
                    &mut v_lx,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(v_lx, 230, "HidP stick axis must pass through while passthrough is ON");
        ORIG_HIDP_GET_USAGE_VALUE.store(prev_hidp_val, Ordering::Release);

        // 6. Lock-free `RAW_HID_DEV_CACHE` (zero Mutex, 16-slot + ring eviction) & `SONY_HID_HANDLE_BLOOM`.
        reset_raw_hid_dev_cache();
        for i in 1usize..=20usize {
            let k = if i % 2 == 0 {
                SonyHidKind::DualSense
            } else {
                SonyHidKind::None
            };
            store_raw_hid_dev_cache(0x9000 + i * 4, k);
        }
        assert_eq!(lookup_raw_hid_dev_cache(0x9000 + 20 * 4), Some(SonyHidKind::DualSense));
        assert_eq!(lookup_raw_hid_dev_cache(0x9000 + 19 * 4), Some(SonyHidKind::None));
        reset_raw_hid_dev_cache();

        reset_direct_hid_tracking_tables();
        let h_sony = 0x6040usize;
        register_sony_hid_handle(h_sony, SonyHidKind::DualSense);
        assert_ne!(
            SONY_HID_HANDLE_BLOOM.load(Ordering::Acquire) & sony_hid_handle_bloom_bit(h_sony),
            0
        );
        assert_eq!(lookup_sony_hid_handle(h_sony), SonyHidKind::DualSense);
        assert_eq!(lookup_sony_hid_handle(0x6044), SonyHidKind::None);
        unregister_sony_hid_handle(h_sony);
        assert_eq!(lookup_sony_hid_handle(h_sony), SonyHidKind::None);

        // Close menu & restore global state cleanly.
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        ORIG_XINPUT_1_4.store(prev_xi, Ordering::Release);
        reset_host_xinput_backoff();
        reset_direct_hid_tracking_tables();
        EARLY_CTRL_CFG_READY.store(prev_early_ready, Ordering::Release);
        EARLY_CTRL_SUPPORT.store(prev_early_sup, Ordering::Release);
        karma_dx12::config::set_controller_support_enabled(prev_ctrl);
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        karma_dx12::config::set_controller_passthrough_while_open(prev_pass);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v344_issue48_proxy_sdl_xinput_and_custom_dualsense_order_suppression() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("karma_v344_proxy_order_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));

        let prev_ctrl = karma_dx12::config::controller_support_enabled();
        let prev_on = karma_dx12::config::pad_open_combo_enabled();
        let prev_mask = karma_dx12::config::pad_open_combo_mask();
        let prev_trig = karma_dx12::config::pad_open_combo_trigger();

        karma_dx12::config::set_controller_support_enabled(true);
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(!karma_dx12::is_open());
        karma_dx12::clear_host_sdl_gamepad();
        clear_all_swallowed_input_bitmaps();

        const DOWN: u32 = 0x0080;
        const RB: u32 = 0x0800;
        const RB_DOWN: u32 = RB | DOWN;
        const LB_RB: u32 = 0x0400 | 0x0800;

        // 1. SDL3 `hook_sdl3_get_gamepad_button` & `should_swallow_sdl_event`:
        //    reversed `D-Pad Down (12) -> RB (10)` MUST NOT swallow `D-Pad Down` even with live XInput!
        karma_dx12::config::set_pad_open_combo_config_ordered(true, RB_DOWN, 0);
        static MOCK_SDL_MASK: AtomicU32 = AtomicU32::new(0);
        unsafe extern "C" fn mock_sdl_btn(_gp: *mut c_void, btn: i32) -> u8 {
            if (0..32).contains(&btn) && (MOCK_SDL_MASK.load(Ordering::Relaxed) & (1u32 << btn)) != 0
            {
                1
            } else {
                0
            }
        }
        let prev_sdl_btn = ORIG_SDL3_GET_GAMEPAD_BUTTON.swap(
            mock_sdl_btn as *const () as usize,
            Ordering::AcqRel,
        );
        let gp = 0x7777_0001usize as *mut c_void;

        // Reversed: Down (12) first, then RB (10) -> must pass Down through unmasked (`1`)!
        karma_dx12::note_host_xinput_gamepad_slot(0, 0x0002, 0, 0, 0, 0);
        MOCK_SDL_MASK.store(1 << 12, Ordering::Relaxed);
        assert_eq!(unsafe { hook_sdl3_get_gamepad_button(gp, 12) }, 1);
        karma_dx12::note_host_xinput_gamepad_slot(0, 0x0202, 0, 0, 0, 0);
        MOCK_SDL_MASK.store((1 << 10) | (1 << 12), Ordering::Relaxed);
        assert_eq!(unsafe { hook_sdl3_get_gamepad_button(gp, 10) }, 1);
        assert_eq!(
            unsafe { hook_sdl3_get_gamepad_button(gp, 12) },
            1,
            "reversed Down -> RB on SDL3 must NEVER swallow D-Pad Down"
        );
        let mut ev_down = [0u8; SDL3_EVENT_STRIDE];
        ev_down[0..4].copy_from_slice(&SDL3_EVENT_GAMEPAD_BUTTON_DOWN.to_le_bytes());
        ev_down[20] = 12;
        assert!(
            !unsafe { should_swallow_sdl_event(ev_down.as_ptr().cast(), false, true) },
            "SDL3 event hook must pass reversed Down -> RB event through to game"
        );

        // Release, then ordered `RB (10) -> Down (12)` -> MUST suppress `Down (12)`!
        MOCK_SDL_MASK.store(0, Ordering::Relaxed);
        let _ = unsafe { hook_sdl3_get_gamepad_button(gp, 10) };
        let _ = unsafe { hook_sdl3_get_gamepad_button(gp, 12) };
        karma_dx12::note_host_xinput_gamepad_slot(0, 0, 0, 0, 0, 0);

        karma_dx12::note_host_xinput_gamepad_slot(0, 0x0200, 0, 0, 0, 0);
        MOCK_SDL_MASK.store(1 << 10, Ordering::Relaxed);
        assert_eq!(unsafe { hook_sdl3_get_gamepad_button(gp, 10) }, 1);
        karma_dx12::note_host_xinput_gamepad_slot(0, 0x0202, 0, 0, 0, 0);
        MOCK_SDL_MASK.store((1 << 10) | (1 << 12), Ordering::Relaxed);
        assert_eq!(
            unsafe { hook_sdl3_get_gamepad_button(gp, 12) },
            0,
            "ordered RB -> Down on SDL3 must suppress D-Pad Down cleanly"
        );
        MOCK_SDL_MASK.store(0, Ordering::Relaxed);
        let _ = unsafe { hook_sdl3_get_gamepad_button(gp, 10) };
        let _ = unsafe { hook_sdl3_get_gamepad_button(gp, 12) };
        karma_dx12::note_host_xinput_gamepad_slot(0, 0, 0, 0, 0, 0);
        ORIG_SDL3_GET_GAMEPAD_BUTTON.store(prev_sdl_btn, Ordering::Release);

        // 2. Host XInput: simultaneous `0 -> RB + Down` MUST NOT strip `Down`, whereas symmetric
        //    `0 -> LB + RB` simultaneous MUST strip trigger cleanly!
        static MOCK_XI_BTNS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_xi_order(_idx: u32, p_state: *mut XInputState) -> u32 {
            if !p_state.is_null() {
                unsafe {
                    (*p_state) = XInputState {
                        dw_packet_number: 1,
                        gamepad: XInputGamepad {
                            w_buttons: MOCK_XI_BTNS.load(Ordering::Relaxed) as u16,
                            b_left_trigger: 0,
                            b_right_trigger: 0,
                            s_thumb_lx: 0,
                            s_thumb_ly: 0,
                            s_thumb_rx: 0,
                            s_thumb_ry: 0,
                        },
                    };
                }
            }
            0
        }
        let prev_xi = ORIG_XINPUT_1_4.swap(mock_xi_order as *const () as usize, Ordering::AcqRel);
        reset_host_xinput_backoff();
        let mut xst = XInputState {
            dw_packet_number: 0,
            gamepad: XInputGamepad {
                w_buttons: 0,
                b_left_trigger: 0,
                b_right_trigger: 0,
                s_thumb_lx: 0,
                s_thumb_ly: 0,
                s_thumb_rx: 0,
                s_thumb_ry: 0,
            },
        };
        MOCK_XI_BTNS.store(0, Ordering::Relaxed);
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        MOCK_XI_BTNS.store(0x0202, Ordering::Relaxed); // Simultaneous RB + Down from idle
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(
            xst.gamepad.w_buttons, 0x0202,
            "simultaneous asymmetric 0 -> RB+Down must NOT strip D-Pad Down"
        );
        MOCK_XI_BTNS.store(0, Ordering::Relaxed);
        let _ = unsafe { hook_xinput_get_state_1_4(0, &mut xst) };

        karma_dx12::config::set_pad_open_combo_config_ordered(true, LB_RB, 0);
        MOCK_XI_BTNS.store(0x0300, Ordering::Relaxed); // Simultaneous symmetric LB + RB
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(
            xst.gamepad.w_buttons, 0x0100,
            "symmetric simultaneous LB+RB must strip trigger RB (0x0200) cleanly"
        );
        MOCK_XI_BTNS.store(0, Ordering::Relaxed);
        let _ = unsafe { hook_xinput_get_state_1_4(0, &mut xst) };
        ORIG_XINPUT_1_4.store(prev_xi, Ordering::Release);

        // 3. Sony DualSense RawHID custom order (`D-Pad Down` first, `R1` trigger):
        //    reversed `R1 -> R1+Down` touches nothing; ordered `Down -> Down+R1` strips ONLY `R1`!
        karma_dx12::config::set_pad_open_combo_config_ordered(true, RB_DOWN, RB);
        let mut rep = [0u8; 64];
        rep[0] = 0x01;
        rep[1] = 128;
        rep[2] = 128;
        rep[3] = 128;
        rep[4] = 128;
        // Reversed: R1 first, then Down -> nothing stripped!
        rep[8] = 0x08;
        rep[9] = 0x02; // R1
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut rep);
        rep[8] = 0x04; // D-Pad Down added while R1 already held (wrong order for Down->R1!)
        rep[9] = 0x02;
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut rep);
        assert_eq!(rep[8], 0x04);
        assert_eq!(rep[9], 0x02, "reversed R1 -> Down+R1 must not strip R1 or hat");

        // Release, then ordered `Down` -> `Down + R1`: preserves hat `0x04`, strips ONLY `R1` (`0x02`)!
        rep[8] = 0x08;
        rep[9] = 0x00;
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut rep);
        rep[8] = 0x04; // D-Pad Down first (arms!)
        rep[9] = 0x00;
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut rep);
        rep[8] = 0x04;
        rep[9] = 0x02; // R1 trigger pressed second!
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut rep);
        assert_eq!(rep[8], 0x04, "custom Down -> R1 combo must preserve D-Pad Down hat");
        assert_eq!(rep[9], 0x00, "custom Down -> R1 combo must strip R1 trigger bit (0x02)");

        // Cleanup cleanly.
        rep[8] = 0x08;
        rep[9] = 0x00;
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut rep);
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        karma_dx12::clear_host_sdl_gamepad();
        clear_all_swallowed_input_bitmaps();
        karma_dx12::config::set_controller_support_enabled(prev_ctrl);
        karma_dx12::config::set_pad_open_combo_config_ordered(prev_on, prev_mask, prev_trig);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v345_early_ctrl_hooks_hid_hat_ranges_side_by_side_xinput_and_lazy_hid_discovery() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("test_v345_ctrl_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create target test dir");
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));

        let prev_ctrl = karma_dx12::config::controller_support_enabled();
        let prev_block = karma_dx12::block_all_game_input_while_open();
        let prev_pass = karma_dx12::config::controller_passthrough_while_open();
        let prev_early_ready = EARLY_CTRL_CFG_READY.load(Ordering::Acquire);
        let prev_early_sup = EARLY_CTRL_SUPPORT.load(Ordering::Acquire);
        let prev_early_scan = EARLY_CTRL_SCAN_STARTED.load(Ordering::Acquire);

        karma_dx12::config::set_controller_support_enabled(true);
        karma_dx12::set_block_all_game_input_while_open(true);
        karma_dx12::config::set_controller_passthrough_while_open(false);
        EARLY_CTRL_CFG_READY.store(true, Ordering::Release);
        EARLY_CTRL_SUPPORT.store(true, Ordering::Release);
        EARLY_CTRL_SCAN_STARTED.store(true, Ordering::Release);

        // 1. HID hat-switch neutral range resolver: `0..=7` -> 8, `1..=8` -> 0 (NEVER 8 = Up-Left!).
        assert_eq!(hid_hatswitch_neutral_for_range(0, 7), 8);
        assert_eq!(hid_hatswitch_neutral_for_range(1, 8), 0);
        assert_eq!(hid_hatswitch_neutral_for_range(0, 15), 16);
        assert_eq!(hid_hatswitch_neutral_for_range(1, 4), 0);

        // 2. `hook_hidp_get_usages` MUST strip Generic Desktop (`0x01`) System D-Pad (`0x90..=0x93`)
        //    while menu is open (even with passthrough ON!), preserving non-D-Pad usages!
        unsafe extern "system" fn mock_hidp_sys_dpad(
            _rt: u32,
            _up: u16,
            _lc: u16,
            list: *mut u16,
            len: *mut u32,
            _ppd: *mut c_void,
            _rep: *mut u8,
            _rlen: u32,
        ) -> i32 {
            unsafe {
                *list.add(0) = HID_USAGE_GENERIC_SYS_DPAD_UP;
                *list.add(1) = 0x85; // unrelated system usage
                *list.add(2) = HID_USAGE_GENERIC_SYS_DPAD_DOWN;
                *len = 3;
            }
            HIDP_STATUS_SUCCESS
        }
        let prev_hidp_usages =
            ORIG_HIDP_GET_USAGES.swap(mock_hidp_sys_dpad as *const () as usize, Ordering::AcqRel);
        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());
        karma_dx12::config::set_controller_passthrough_while_open(true);
        let mut usages = [0u16; 8];
        let mut ulen = 8u32;
        assert_eq!(
            unsafe {
                hook_hidp_get_usages(
                    HIDP_INPUT_REPORT,
                    HID_USAGE_PAGE_GENERIC_DESKTOP,
                    0,
                    usages.as_mut_ptr(),
                    &mut ulen,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(ulen, 1, "System D-Pad Up/Down (0x90/0x91) must be stripped while menu open");
        assert_eq!(usages[0], 0x85);
        ORIG_HIDP_GET_USAGES.store(prev_hidp_usages, Ordering::Release);

        // 3. Side-by-side `XInputGetState` dynamic fallback binds `XInputDyn0` & `XInputDyn1` cleanly
        //    when primary slot is already bound to a different DLL copy!
        let prev_xi13 = ORIG_XINPUT_1_3.swap(0x1111_0000, Ordering::AcqRel);
        let prev_dyn0 = ORIG_XINPUT_DYN_0.swap(0, Ordering::AcqRel);
        let prev_dyn1 = ORIG_XINPUT_DYN_1.swap(0, Ordering::AcqRel);
        let p0 = bind_xinput_dynamic_hook(Some(IatHookTarget::XInput13), 0x2222_0000);
        assert_eq!(p0 as usize, hook_xinput_get_state_dyn_0 as *const () as usize);
        let p1 = bind_xinput_dynamic_hook(None, 0x3333_0000);
        assert_eq!(p1 as usize, hook_xinput_get_state_dyn_1 as *const () as usize);
        ORIG_XINPUT_1_3.store(prev_xi13, Ordering::Release);
        ORIG_XINPUT_DYN_0.store(prev_dyn0, Ordering::Release);
        ORIG_XINPUT_DYN_1.store(prev_dyn1, Ordering::Release);

        // 4. Enumerated module path filter: STRICT allowlist (ONLY SDL3/SDL2/hidapi/SDL3_hidapi)
        //    so third-party overlays/hooks/drivers/dinput8/GameInput/mods can NEVER form IAT loops!
        assert_eq!(should_scan_enumerated_module_path(r"d:\app\bin\sdl3.dll"), (true, true));
        assert_eq!(should_scan_enumerated_module_path(r"d:\app\bin\sdl2.dll"), (true, true));
        assert_eq!(should_scan_enumerated_module_path(r"d:\app\bin\hidapi.dll"), (true, true));
        assert_eq!(should_scan_enumerated_module_path(r"d:\app\bin\sdl3_hidapi.dll"), (true, true));
        assert_eq!(should_scan_enumerated_module_path(r"d:\tequila-win64\native\tequila_native.dll"), (true, true));
        assert_eq!(should_scan_enumerated_module_path(r"d:\tequila-win64\tequila_native.dll"), (false, false));
        assert_eq!(should_scan_enumerated_module_path(r"d:\tequila-win64\mods\tequila_native.dll"), (false, false));
        assert_eq!(should_scan_enumerated_module_path(r"c:\windows\system32\dinput8.dll"), (false, false));
        assert_eq!(should_scan_enumerated_module_path(r"d:\app\bin\gameinputredist.dll"), (false, false));
        assert_eq!(should_scan_enumerated_module_path(r"c:\windows\system32\gameinput.dll"), (false, false));
        assert_eq!(should_scan_enumerated_module_path(r"c:\windows\system32\kernel32.dll"), (false, false));
        assert_eq!(should_scan_enumerated_module_path(r"d:\app\bin\nvngx_dlss.dll"), (false, false));
        assert_eq!(should_scan_enumerated_module_path(r"d:\app\bin\xinput1_3.dll"), (false, false));
        assert_eq!(should_scan_enumerated_module_path(r"d:\app\bin\custom_input_helper.dll"), (false, false));

        // 5. Lock-free `NON_HID_HANDLE_CACHE` caches & invalidates cleanly on handle close/reuse!
        reset_direct_hid_tracking_tables();
        let fake_h = 0x0000_07A4usize;
        assert!(!is_cached_non_hid_handle(fake_h));
        cache_non_hid_handle(fake_h);
        assert!(is_cached_non_hid_handle(fake_h));
        invalidate_non_hid_handle_cache(fake_h);
        assert!(!is_cached_non_hid_handle(fake_h));

        // 6. All new controller targets classify as `MODULE_PHASE_CTRL` (`is_controller_or_hid == true`),
        //    while `GetMessageW`/`GetMessageA` classify as `MODULE_PHASE_CORE` (`is_controller_or_hid == false`).
        for t in [
            IatHookTarget::XInputDyn0,
            IatHookTarget::XInputDyn1,
            IatHookTarget::Sdl3GetJoystickButton,
            IatHookTarget::Sdl2GetJoystickButton,
            IatHookTarget::Sdl3GetJoystickAxis,
            IatHookTarget::Sdl2GetJoystickAxis,
            IatHookTarget::WinmmJoyGetPosEx,
        ] {
            assert!(t.is_controller_or_hid(), "{t:?} must be MODULE_PHASE_CTRL");
            assert!(!t.is_file_io_hook(), "{t:?} must not be classified as file I/O hook");
        }
        assert_eq!(std::mem::size_of::<JoyInfoEx>(), 52);
        assert_eq!(match_iat_by_name("winmm.dll", "joyGetPosEx"), Some(IatHookTarget::WinmmJoyGetPosEx));
        assert_eq!(match_iat_by_name("user32.dll", "GetAsyncKeyState"), Some(IatHookTarget::GetAsyncKeyState));
        assert_eq!(match_iat_by_name("user32.dll", "GetKeyState"), Some(IatHookTarget::GetKeyState));

        // 6b. `hook_winmm_joy_get_pos_ex` centers `dw_pov` (0xFFFF) while menu is open even with
        //     `controller_passthrough_while_open = true`, and zeroes buttons/axes in `block_all` mode!
        unsafe extern "system" fn mock_joy_get_pos_ex(_id: u32, pji: *mut JoyInfoEx) -> u32 {
            unsafe {
                (*pji).dw_xpos = 0xFFFF;
                (*pji).dw_buttons = 0x000F;
                (*pji).dw_button_number = 4;
                (*pji).dw_pov = 0; // 0 deg = D-Pad Up!
            }
            0
        }
        let prev_joy = ORIG_WINMM_JOY_GET_POS_EX.swap(
            mock_joy_get_pos_ex as *const () as usize,
            Ordering::AcqRel,
        );
        let mut ji = JoyInfoEx {
            dw_size: 52,
            dw_flags: 0xFF,
            dw_xpos: 0,
            dw_ypos: 0,
            dw_zpos: 0,
            dw_rpos: 0,
            dw_upos: 0,
            dw_vpos: 0,
            dw_buttons: 0,
            dw_button_number: 0,
            dw_pov: 0,
            dw_reserved1: 0,
            dw_reserved2: 0,
        };
        karma_dx12::set_block_all_game_input_while_open(true);
        karma_dx12::config::set_controller_passthrough_while_open(true);
        assert_eq!(unsafe { hook_winmm_joy_get_pos_ex(0, &mut ji) }, 0);
        assert_eq!(ji.dw_pov, 0xFFFF, "WinMM POV D-Pad Up must be centered while open even with passthrough ON");
        assert_eq!(ji.dw_xpos, 0xFFFF, "WinMM stick passes through when controller_passthrough_while_open = true");
        karma_dx12::config::set_controller_passthrough_while_open(false);
        assert_eq!(unsafe { hook_winmm_joy_get_pos_ex(0, &mut ji) }, 0);
        assert_eq!(ji.dw_pov, 0xFFFF);
        assert_eq!(ji.dw_buttons, 0, "WinMM buttons must be zeroed in block_all mode");
        assert_eq!(ji.dw_xpos, 0x8000, "WinMM axes must be centered in block_all mode");
        ORIG_WINMM_JOY_GET_POS_EX.store(prev_joy, Ordering::Release);
        for t in [IatHookTarget::GetMessageW, IatHookTarget::GetMessageA] {
            assert!(!t.is_controller_or_hid(), "{t:?} must be MODULE_PHASE_CORE");
            assert!(!t.is_file_io_hook());
        }

        // 7. `PeekMessageW/A` & `GetMessageW/A` block Arrow Up (`0x26`) while menu is open (even with
        //    `block_all = false`!), pair `WM_KEYUP` cleanly after close, and never stick pre-open keys!
        clear_all_swallowed_input_bitmaps();
        karma_dx12::set_block_all_game_input_while_open(false);
        let mut msg_up_down = WinMsg {
            hwnd: std::ptr::null_mut(),
            message: WM_KEYDOWN,
            _pad0: 0,
            wparam: 0x26, // VK_UP (Arrow Up)
            lparam: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
            _pad1: 0,
        };
        // PM_NOREMOVE must stay untouched even while open.
        unsafe { peek_message_filter_open_key(&mut msg_up_down, 0x0000, 1) };
        assert_eq!(msg_up_down.message, WM_KEYDOWN);
        // Removed GetMessageW/PeekMessageW for Arrow Up while open -> WM_NULL!
        unsafe { filter_win32_message_key(&mut msg_up_down, true, 1) };
        assert_eq!(msg_up_down.message, 0, "Arrow Up WM_KEYDOWN must be neutralized while menu open");
        assert_eq!(msg_up_down.wparam, 0);
        // Pre-open held 'W' WM_KEYUP while open -> MUST pass through (never sticks movement!).
        let mut msg_w_up = WinMsg {
            hwnd: std::ptr::null_mut(),
            message: WM_KEYUP,
            _pad0: 0,
            wparam: 0x57,
            lparam: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
            _pad1: 0,
        };
        unsafe { filter_win32_message_key(&mut msg_w_up, true, 1) };
        assert_eq!(msg_w_up.message, WM_KEYUP, "pre-open held W WM_KEYUP must pass through");

        // Close menu -> paired Arrow Up WM_KEYUP is STILL swallowed once, then closed Arrow Up passes!
        let _ = test_press_open_combo();
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(!karma_dx12::is_open());
        let mut msg_up_up = WinMsg {
            hwnd: std::ptr::null_mut(),
            message: WM_KEYUP,
            _pad0: 0,
            wparam: 0x26,
            lparam: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
            _pad1: 0,
        };
        unsafe { filter_win32_message_key(&mut msg_up_up, true, 1) };
        assert_eq!(msg_up_up.message, 0, "paired Arrow Up WM_KEYUP must be swallowed after close");
        let mut msg_up_closed = WinMsg {
            hwnd: std::ptr::null_mut(),
            message: WM_KEYDOWN,
            _pad0: 0,
            wparam: 0x26,
            lparam: 0,
            time: 0,
            pt_x: 0,
            pt_y: 0,
            _pad1: 0,
        };
        unsafe { filter_win32_message_key(&mut msg_up_closed, true, 1) };
        assert_eq!(msg_up_closed.message, WM_KEYDOWN, "Arrow Up must pass through when menu is closed");

        // Cleanup cleanly.
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        clear_all_swallowed_input_bitmaps();
        reset_direct_hid_tracking_tables();
        EARLY_CTRL_CFG_READY.store(prev_early_ready, Ordering::Release);
        EARLY_CTRL_SUPPORT.store(prev_early_sup, Ordering::Release);
        EARLY_CTRL_SCAN_STARTED.store(prev_early_scan, Ordering::Release);
        karma_dx12::config::set_controller_support_enabled(prev_ctrl);
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        karma_dx12::config::set_controller_passthrough_while_open(prev_pass);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v345_redact_user_path_for_log_privacy_hardening() {
        assert_eq!(
            redact_user_path_for_log(r"C:\Users\JohnSmith\Desktop\app\bin\game.exe"),
            r"C:\Users\<user>\Desktop\app\bin\game.exe"
        );
        assert_eq!(
            redact_user_path_for_log(r"c:\users\Jane.Doe\AppData\Local\runner\mods\KARMADX12.dll"),
            r"c:\Users\<user>\AppData\Local\runner\mods\KARMADX12.dll"
        );
        assert_eq!(
            redact_user_path_for_log("C:/Users/John Smith/Documents/app/bin/game.exe"),
            "C:/Users/<user>/Documents/app/bin/game.exe"
        );
        assert_eq!(
            redact_user_path_for_log(r"C:\Users\José\Desktop\app\karmaStuff"),
            r"C:\Users\<user>\Desktop\app\karmaStuff"
        );
        assert_eq!(
            redact_user_path_for_log(r"D:\games\app\bin\game.exe"),
            r"D:\games\app\bin\game.exe"
        );
        assert_eq!(
            redact_user_path_for_log(r"D:\MyUsers\JohnSmith\game.exe"),
            r"D:\MyUsers\JohnSmith\game.exe"
        );
        assert_eq!(
            redact_user_path_for_log(r"System32\dxgi.dll"),
            r"System32\dxgi.dll"
        );
        // Full multi-field log line redaction & idempotency.
        let line = r"[KARMA DX12] Attached exe=C:\Users\Alice\bin\app.exe stuff=C:\Users\Alice\bin\karmaStuff chain=C:\Users\Alice\bin\dxgi_chain.dll";
        let redacted = redact_user_path_for_log(line);
        assert_eq!(
            redacted,
            r"[KARMA DX12] Attached exe=C:\Users\<user>\bin\app.exe stuff=C:\Users\<user>\bin\karmaStuff chain=C:\Users\<user>\bin\dxgi_chain.dll"
        );
        assert_eq!(redact_user_path_for_log(&redacted), redacted);
        // Trailing profile root before next `key=val` field must not swallow next key.
        assert_eq!(
            redact_user_path_for_log(r"stuff=C:\Users\Alice chain=System32\dxgi.dll"),
            r"stuff=C:\Users\<user> chain=System32\dxgi.dll"
        );
    }

    #[test]
    fn v350_stack_overflow_reentry_guards_and_strict_module_allowlist() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // 1. Strict module allowlist rejects all third-party overlays, wrappers, and system/mod DLLs
        //    that previously caused `0xC00000FD` (`STATUS_STACK_OVERFLOW`) IAT recursion cycles!
        for rejected in [
            r"c:\program files (x86)\steam\gameoverlayrenderer64.dll",
            r"c:\users\alice\appdata\local\discord\discordhook64.dll",
            r"c:\program files (x86)\rivatuner statistics server\rtsshooks64.dll",
            r"d:\app\bin\reshade64.dll",
            r"d:\app\bin\specialk64.dll",
            r"c:\programdata\obs-studio-hook\graphics-hook64.dll",
            r"d:\app\bin\dinput8.dll",
            r"d:\app\bin\gameinputredist.dll",
            r"d:\app\mods\third_party_mod.dll",
        ] {
            assert_eq!(
                should_scan_enumerated_module_path(rejected),
                (false, false),
                "third-party/overlay module must NEVER be IAT-patched: {rejected}"
            );
        }
        for allowed in [
            r"d:\app\bin\sdl3.dll",
            r"d:\app\bin\sub\sdl2.dll",
            r"d:\app\bin\hidapi.dll",
            r"d:\app\bin\sdl3_hidapi.dll",
            r"d:\tequila-win64\native\tequila_native.dll",
        ] {
            assert_eq!(
                should_scan_enumerated_module_path(allowed),
                (true, true),
                "allowlisted SDL/HID module must still be scanned: {allowed}"
            );
        }

        // 2. `user32.dll!GetAsyncKeyState` and `user32.dll!GetKeyState` have distinct `ORIG_*` slots.
        let (u32_async, u32_async_fn, _) = IatHookTarget::GetAsyncKeyState.spec();
        let (u32_key, u32_key_fn, _) = IatHookTarget::GetKeyState.spec();
        assert!(!std::ptr::eq(u32_async, u32_key));
        assert_ne!(u32_async_fn, u32_key_fn);

        // 3. Mutual recursion on `hook_peek_message_w` breaks deterministically at `MAX_HOOK_REENTRY_DEPTH`
        //    with ZERO stack overflow (and resets TLS depth cleanly to 0 after unwind!).
        static PEEK_RECUR_COUNT: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_recursive_peek(
            lp_msg: *mut WinMsg,
            hwnd: HWND,
            min: u32,
            max: u32,
            rem: u32,
        ) -> i32 {
            PEEK_RECUR_COUNT.fetch_add(1, Ordering::Relaxed);
            unsafe { hook_peek_message_w(lp_msg, hwnd, min, max, rem) }
        }
        PEEK_RECUR_COUNT.store(0, Ordering::Relaxed);
        let prev_scan = EARLY_CTRL_SCAN_STARTED.swap(true, Ordering::AcqRel);
        let prev_peek = ORIG_PEEK_MESSAGE_W.swap(
            mock_recursive_peek as *const () as usize,
            Ordering::AcqRel,
        );
        let ret = unsafe { hook_peek_message_w(std::ptr::null_mut(), std::ptr::null_mut(), 0, 0, 0) };
        ORIG_PEEK_MESSAGE_W.store(prev_peek, Ordering::Release);
        EARLY_CTRL_SCAN_STARTED.store(prev_scan, Ordering::Release);
        assert_eq!(ret, 0);
        assert_eq!(
            PEEK_RECUR_COUNT.load(Ordering::Relaxed),
            u32::from(MAX_HOOK_REENTRY_DEPTH),
            "re-entrant PeekMessageW cycle must terminate cleanly at MAX_HOOK_REENTRY_DEPTH"
        );
        HOOK_REENTRY_DEPTH.with(|d| assert_eq!(d.get(), 0, "TLS depth must unwind to 0"));

        // 4. Mutual recursion on `hook_xinput_get_state_1_4` terminates cleanly at `MAX_HOOK_REENTRY_DEPTH`.
        static XINPUT_RECUR_COUNT: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_recursive_xinput(idx: u32, st: *mut XInputState) -> u32 {
            XINPUT_RECUR_COUNT.fetch_add(1, Ordering::Relaxed);
            unsafe { hook_xinput_get_state_1_4(idx, st) }
        }
        reset_host_xinput_backoff();
        XINPUT_RECUR_COUNT.store(0, Ordering::Relaxed);
        let prev_xi = ORIG_XINPUT_1_4.swap(
            mock_recursive_xinput as *const () as usize,
            Ordering::AcqRel,
        );
        let xi_ret = unsafe { hook_xinput_get_state_1_4(0, std::ptr::null_mut()) };
        ORIG_XINPUT_1_4.store(prev_xi, Ordering::Release);
        reset_host_xinput_backoff();
        assert_eq!(xi_ret, 1167);
        assert_eq!(XINPUT_RECUR_COUNT.load(Ordering::Relaxed), u32::from(MAX_HOOK_REENTRY_DEPTH));
        HOOK_REENTRY_DEPTH.with(|d| assert_eq!(d.get(), 0));

        // 5. Mutual recursion on `hook_get_proc_address` exits cleanly on depth 1 via raw OS `GetProcAddress`.
        static GPA_RECUR_COUNT: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_recursive_gpa(h: *mut c_void, n: *const u8) -> *mut c_void {
            GPA_RECUR_COUNT.fetch_add(1, Ordering::Relaxed);
            unsafe { hook_get_proc_address(h, n) }
        }
        GPA_RECUR_COUNT.store(0, Ordering::Relaxed);
        let prev_gpa = ORIG_GET_PROC_ADDRESS.swap(
            mock_recursive_gpa as *const () as usize,
            Ordering::AcqRel,
        );
        let k32 = unsafe { GetModuleHandleA(b"kernel32.dll\0".as_ptr()) };
        let resolved = unsafe { hook_get_proc_address(k32, b"GetCurrentProcessId\0".as_ptr()) };
        ORIG_GET_PROC_ADDRESS.store(prev_gpa, Ordering::Release);
        assert!(!resolved.is_null(), "re-entered GetProcAddress must still resolve real OS export");
        assert_eq!(GPA_RECUR_COUNT.load(Ordering::Relaxed), 1, "GetProcAddress recursion breaks at depth 1");
        IN_GET_PROC_ADDR_HOOK.with(|f| assert!(!f.get()));
        HOOK_REENTRY_DEPTH.with(|d| assert_eq!(d.get(), 0));

        // 6. GitHub `#70` `CreateDXGIFactory2` re-entrancy protection in BOTH primary `dxgi.dll`
        //    and `mods\` modes:
        //    - Primary mode where even `SYS_CREATE_FACTORY2` is inline-hooked in a cycle
        //      (`Steam -> MFGUnlocker -> KARMA -> SYS_CREATE_FACTORY2`): Depth 1 detects
        //      `sys_ptr == prev_ptr` and falls back ONCE to `SYS_CREATE_FACTORY1` when `flags == 0`
        //      (returning `S_OK`), or terminates immediately with `E_FAIL` when `flags != 0` or
        //      when `SYS_CREATE_FACTORY1` also cycles — ZERO stack overflow!
        //    - Non-primary `mods\` mode where `ORIG_DXGI_CREATE_FACTORY2 != SYS_CREATE_FACTORY2`:
        //      Depth 1 bypasses directly to `SYS_CREATE_FACTORY2` and succeeds with `S_OK`!
        init_real_dxgi_exports();
        static FAC2_CYCLE_CALLS: AtomicU32 = AtomicU32::new(0);
        static FAC1_FALLBACK_CALLS: AtomicU32 = AtomicU32::new(0);
        static FAC2_SYS_DIRECT_CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_steam_mfg_cycle_fac2(
            flags: u32,
            riid: *const GUID,
            pp: *mut *mut c_void,
        ) -> HRESULT {
            FAC2_CYCLE_CALLS.fetch_add(1, Ordering::Relaxed);
            unsafe { hook_dxgi_create_factory2(flags, riid, pp) }
        }
        unsafe extern "system" fn mock_sys_fac1_ok(
            _riid: *const GUID,
            pp: *mut *mut c_void,
        ) -> HRESULT {
            FAC1_FALLBACK_CALLS.fetch_add(1, Ordering::Relaxed);
            if !pp.is_null() {
                unsafe { *pp = std::ptr::null_mut() };
            }
            HRESULT(0)
        }
        unsafe extern "system" fn mock_sys_fac1_cycle(
            riid: *const GUID,
            pp: *mut *mut c_void,
        ) -> HRESULT {
            FAC1_FALLBACK_CALLS.fetch_add(1, Ordering::Relaxed);
            unsafe { hook_dxgi_create_factory1(riid, pp) }
        }
        unsafe extern "system" fn mock_sys_fac2_ok(
            _flags: u32,
            _riid: *const GUID,
            pp: *mut *mut c_void,
        ) -> HRESULT {
            FAC2_SYS_DIRECT_CALLS.fetch_add(1, Ordering::Relaxed);
            if !pp.is_null() {
                unsafe { *pp = std::ptr::null_mut() };
            }
            HRESULT(0)
        }

        // Temporarily clear `DLL_IMAGE_SIZE` so our test mock functions (linked inside this test
        // binary) simulate external `System32\dxgi.dll` / third-party addresses rather than tripping
        // `addr_in_self_module` (which is tested separately in `dxgi_chain_export_resolver_*`).
        let prev_self_size = DLL_IMAGE_SIZE.swap(0, Ordering::AcqRel);
        let prev_orig2 = ORIG_DXGI_CREATE_FACTORY2.swap(0, Ordering::AcqRel);
        let prev_fn2 = FN_CREATE_FACTORY2.swap(
            mock_steam_mfg_cycle_fac2 as *const () as usize,
            Ordering::AcqRel,
        );
        let prev_sys2 = SYS_CREATE_FACTORY2.swap(
            mock_steam_mfg_cycle_fac2 as *const () as usize,
            Ordering::AcqRel,
        );
        let prev_sys1 = SYS_CREATE_FACTORY1.swap(
            mock_sys_fac1_ok as *const () as usize,
            Ordering::AcqRel,
        );
        let prev_fn1 = FN_CREATE_FACTORY1.swap(
            mock_sys_fac1_cycle as *const () as usize,
            Ordering::AcqRel,
        );
        let prev_orig1 = ORIG_DXGI_CREATE_FACTORY1.swap(0, Ordering::AcqRel);

        // 6a. Primary mode (`FN == SYS == cyclic Steam/MFG`), `flags == 0`: falls back cleanly to `SYS_CREATE_FACTORY1`!
        FAC2_CYCLE_CALLS.store(0, Ordering::Relaxed);
        FAC1_FALLBACK_CALLS.store(0, Ordering::Relaxed);
        let mut out_fac: *mut c_void = std::ptr::null_mut();
        let hr_fb = unsafe { hook_dxgi_create_factory2(0, &IDXGIFactory4::IID, &mut out_fac) };
        assert_eq!(hr_fb, HRESULT(0), "flags==0 self-cycle must succeed via SYS_CREATE_FACTORY1 fallback");
        assert_eq!(FAC2_CYCLE_CALLS.load(Ordering::Relaxed), 1, "must NOT re-call cyclic SYS_CREATE_FACTORY2");
        assert_eq!(FAC1_FALLBACK_CALLS.load(Ordering::Relaxed), 1);

        // 6b. Primary mode (`FN == SYS == cyclic`), `flags != 0`: breaks immediately at Depth 1 with E_FAIL!
        FAC2_CYCLE_CALLS.store(0, Ordering::Relaxed);
        FAC1_FALLBACK_CALLS.store(0, Ordering::Relaxed);
        let hr_dbg = unsafe { hook_dxgi_create_factory2(1, &IDXGIFactory4::IID, &mut out_fac) };
        assert_eq!(hr_dbg, HRESULT(-2147467259i32), "non-zero flags self-cycle must return E_FAIL cleanly");
        assert_eq!(FAC2_CYCLE_CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(FAC1_FALLBACK_CALLS.load(Ordering::Relaxed), 0);

        // 6c. Worst-case double-cycle (BOTH `SYS_CREATE_FACTORY2` AND `SYS_CREATE_FACTORY1` bounce back):
        //     terminates cleanly at bounded depth with E_FAIL and ZERO stack overflow!
        SYS_CREATE_FACTORY1.store(mock_sys_fac1_cycle as *const () as usize, Ordering::Release);
        FAC2_CYCLE_CALLS.store(0, Ordering::Relaxed);
        FAC1_FALLBACK_CALLS.store(0, Ordering::Relaxed);
        let hr_dbl = unsafe { hook_dxgi_create_factory2(0, &IDXGIFactory4::IID, &mut out_fac) };
        assert_eq!(hr_dbl, HRESULT(-2147467259i32));
        assert_eq!(FAC2_CYCLE_CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(FAC1_FALLBACK_CALLS.load(Ordering::Relaxed), 1);

        // 6d. Non-primary `mods\` mode (`ORIG_DXGI_CREATE_FACTORY2` cycles, distinct `SYS_CREATE_FACTORY2` is healthy):
        //     Depth 1 bypasses straight to `SYS_CREATE_FACTORY2` and returns S_OK!
        ORIG_DXGI_CREATE_FACTORY2.store(mock_steam_mfg_cycle_fac2 as *const () as usize, Ordering::Release);
        SYS_CREATE_FACTORY2.store(mock_sys_fac2_ok as *const () as usize, Ordering::Release);
        FAC2_CYCLE_CALLS.store(0, Ordering::Relaxed);
        FAC2_SYS_DIRECT_CALLS.store(0, Ordering::Relaxed);
        let hr_mods = unsafe { hook_dxgi_create_factory2(0, &IDXGIFactory4::IID, &mut out_fac) };
        assert_eq!(hr_mods, HRESULT(0), "mods\\ mode cycle must bypass straight to SYS_CREATE_FACTORY2");
        assert_eq!(FAC2_CYCLE_CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(FAC2_SYS_DIRECT_CALLS.load(Ordering::Relaxed), 1);

        // Restore all DXGI factory pointers cleanly and verify TLS depth/last_ptr unwound to 0.
        DLL_IMAGE_SIZE.store(prev_self_size, Ordering::Release);
        ORIG_DXGI_CREATE_FACTORY2.store(prev_orig2, Ordering::Release);
        FN_CREATE_FACTORY2.store(prev_fn2, Ordering::Release);
        SYS_CREATE_FACTORY2.store(prev_sys2, Ordering::Release);
        SYS_CREATE_FACTORY1.store(prev_sys1, Ordering::Release);
        FN_CREATE_FACTORY1.store(prev_fn1, Ordering::Release);
        ORIG_DXGI_CREATE_FACTORY1.store(prev_orig1, Ordering::Release);
        IN_DXGI_FACTORY_DEPTH.with(|d| assert_eq!(d.get(), [0; 3], "DXGI factory depth must unwind to [0,0,0]"));
        IN_DXGI_FACTORY_LAST_PTR.with(|p| assert_eq!(p.get(), [0; 3]));

        // 7. Synthetic COM vtable `hooked_present` mutual recursion cycle terminates IMMEDIATELY on
        //    hop #1 (`VtableCallGuard` catches duplicate `(Present, orig_ptr)`!) with ZERO stack
        //    overflow and unwinds TLS depth & active frames cleanly to 0!
        static PRESENT_RECUR_COUNT: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_recursive_present(
            this: *mut c_void,
            sync: u32,
            flags: u32,
        ) -> HRESULT {
            PRESENT_RECUR_COUNT.fetch_add(1, Ordering::Relaxed);
            unsafe { hooked_present(this, sync, flags) }
        }
        let prev_self_sz_pres = DLL_IMAGE_SIZE.swap(0, Ordering::AcqRel);
        let mut fake_vtable = [0usize; 16];
        let vt_key = fake_vtable.as_mut_ptr() as usize;
        let mut fake_sc_obj: usize = vt_key;
        PRESENT_RECUR_COUNT.store(0, Ordering::Relaxed);
        let prev_fast_vt = FAST_PRESENT_VT.swap(vt_key, Ordering::AcqRel);
        let prev_fast_fn = FAST_PRESENT_FN.swap(
            mock_recursive_present as *const () as usize,
            Ordering::AcqRel,
        );
        let hr_pres = unsafe {
            hooked_present(
                (&mut fake_sc_obj as *mut usize).cast::<c_void>(),
                0,
                DXGI_PRESENT_TEST_FLAG,
            )
        };
        FAST_PRESENT_VT.store(prev_fast_vt, Ordering::Release);
        FAST_PRESENT_FN.store(prev_fast_fn, Ordering::Release);
        DLL_IMAGE_SIZE.store(prev_self_sz_pres, Ordering::Release);
        assert_eq!(hr_pres, HRESULT(0));
        assert_eq!(
            PRESENT_RECUR_COUNT.load(Ordering::Relaxed),
            1,
            "corrupted Present vtable cycle must break immediately on hop #1"
        );
        VTABLE_HOOK_DEPTH.with(|d| assert_eq!(d.get(), 0, "vtable TLS depth must unwind cleanly to 0"));
    }

    #[test]
    fn v362_dualsense_and_ds4_bluetooth_reports_right_stick_and_suppression() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("test_v362_dualsense_bt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create target test dir");
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));

        let prev_ctrl = karma_dx12::config::controller_support_enabled();
        let prev_block = karma_dx12::block_all_game_input_while_open();
        let prev_pass = karma_dx12::config::controller_passthrough_while_open();
        karma_dx12::config::set_controller_support_enabled(true);
        karma_dx12::set_block_all_game_input_while_open(false);
        karma_dx12::config::set_controller_passthrough_while_open(false);
        reset_direct_hid_tracking_tables();

        const UP: u32 = 0x0040;
        const DOWN: u32 = 0x0080;
        const LEFT: u32 = 0x0100;
        const RIGHT: u32 = 0x0200;
        const CROSS: u32 = 0x0004;
        const CIRCLE: u32 = 0x0008;
        const R1: u32 = 0x0800;

        // 1. Bluetooth & USB Sony HID path + VID/PID classification (DualSense, Edge, DS4).
        for path in [
            r"{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&0ce6#a&1234",
            r"{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c&pid&0ce6#a&1234",
            r"{00001124-0000-1000-8000-00805f9b34fb}_vid&02054c_pid&0df2#a&5678",
            r"vid_054c&pid_0ce6&mi_03#8&1a2b",
            r"vid_054c&pid_0df2&mi_03#8&9a8b",
        ] {
            assert_eq!(
                classify_sony_hid_path_str(path),
                SonyHidKind::DualSense,
                "expected DualSense for {path}"
            );
        }
        for path in [
            r"{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&05c4#a&1",
            r"{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c&pid&09cc#a&2",
            r"{00001124-0000-1000-8000-00805f9b34fb}_vid&0001054c_pid&0ba0#a&3",
        ] {
            assert_eq!(
                classify_sony_hid_path_str(path),
                SonyHidKind::DualShock4,
                "expected DualShock4 for {path}"
            );
        }
        assert_eq!(classify_sony_vid_pid(0x0002_054C, 0x0CE6), SonyHidKind::DualSense);
        assert_eq!(classify_sony_vid_pid(0x0002_054C, 0x0DF2), SonyHidKind::DualSense);
        assert_eq!(classify_sony_vid_pid(0x054C, 0x09CC), SonyHidKind::DualShock4);
        assert_eq!(classify_sony_vid_pid(0x054C, 0x0268), SonyHidKind::None); // PS3 rejected
        assert_eq!(classify_sony_vid_pid(0x045E, 0x0CE6), SonyHidKind::None); // Non-Sony rejected

        // 2. Windows HID kernel `GetFileType` candidate filter: `FILE_TYPE_UNKNOWN (0)` with
        //    `GetLastError() == 0` MUST be accepted (real `hidclass.sys` / `hidbth.sys` PDOs!),
        //    while disk (`1`), pipe (`3`), and invalid handles (`0`, `err=6`) are rejected!
        assert!(hid_file_type_is_candidate(FILE_TYPE_UNKNOWN, 0));
        assert!(hid_file_type_is_candidate(FILE_TYPE_CHAR, 0));
        assert!(!hid_file_type_is_candidate(FILE_TYPE_UNKNOWN, 6));
        assert!(!hid_file_type_is_candidate(1, 0)); // FILE_TYPE_DISK
        assert!(!hid_file_type_is_candidate(3, 0)); // FILE_TYPE_PIPE

        // 3. Report-format builders covering ALL 4 Sony report types:
        //    - DualSense USB `0x01` (64 B)
        //    - DualSense BT Enhanced `0x31` (78 B + 128 B oversized buffer)
        //    - DualSense BT Basic `0x01` (10 B, 64 B padded with R2 held, 78 B padded)
        //    - DS4 BT Enhanced `0x11` (78 B + 128 B oversized buffer)
        fn build_ds_usb_01(hat: u8, face: u8, b1: u8, rx: u8, ry: u8) -> Vec<u8> {
            let mut r = vec![0u8; 64];
            r[0] = 0x01;
            r[1] = 128; r[2] = 128; r[3] = rx; r[4] = ry;
            r[5] = 110; r[6] = 220;
            r[8] = (hat & 0x0F) | (face & 0xF0);
            r[9] = b1;
            r[12] = 0x5A; // USB timestamp byte
            r
        }
        fn build_ds_bt_31(len: usize, hat: u8, face: u8, b1: u8, rx: u8, ry: u8) -> Vec<u8> {
            let mut r = vec![0u8; len];
            r[0] = 0x31;
            r[1] = 0x11; // real DualSense BT input header `(seq << 4) | 0x01`
            r[2] = 128; r[3] = 128; r[4] = rx; r[5] = ry;
            r[6] = 110; r[7] = 220;
            r[9] = (hat & 0x0F) | (face & 0xF0);
            r[10] = b1;
            if len >= 78 {
                let crc = sony_bt_hid_crc32(&r[..74]);
                r[74..78].copy_from_slice(&crc.to_le_bytes());
            }
            r
        }
        fn build_ds_bt_01(len: usize, hat: u8, face: u8, b1: u8, rx: u8, ry: u8) -> Vec<u8> {
            let mut r = vec![0u8; len];
            r[0] = 0x01;
            r[1] = 128; r[2] = 128; r[3] = rx; r[4] = ry;
            r[5] = (hat & 0x0F) | (face & 0xF0);
            r[6] = b1;
            r[8] = 0; r[9] = 0;
            r
        }
        fn build_ds4_bt_11(len: usize, hat: u8, face: u8, b1: u8, rx: u8, ry: u8) -> Vec<u8> {
            let mut r = vec![0u8; len];
            r[0] = 0x11;
            r[1] = 0xC0;
            r[3] = 128; r[4] = 128; r[5] = rx; r[6] = ry;
            r[7] = (hat & 0x0F) | (face & 0xF0);
            r[8] = b1;
            r[10] = 110; r[11] = 220;
            if len >= 78 {
                let crc = sony_bt_hid_crc32(&r[..74]);
                r[74..78].copy_from_slice(&crc.to_le_bytes());
            }
            r
        }

        type ReportMaker = Box<dyn Fn(u8, u8, u8, u8, u8) -> Vec<u8>>;
        let cases: [(&str, SonyHidKind, u32, bool, ReportMaker); 6] = [
            ("DS USB 0x01 (64B)", SonyHidKind::DualSense, PROXY_CTRL_DS_USB_01, false, Box::new(build_ds_usb_01)),
            ("DS BT 0x31 (78B)", SonyHidKind::DualSense, PROXY_CTRL_DS_BT_31, true, Box::new(|h, f, b1, rx, ry| build_ds_bt_31(78, h, f, b1, rx, ry))),
            ("DS BT 0x31 (128B)", SonyHidKind::DualSense, PROXY_CTRL_DS_BT_31, true, Box::new(|h, f, b1, rx, ry| build_ds_bt_31(128, h, f, b1, rx, ry))),
            ("DS BT 0x01 (10B)", SonyHidKind::DualSense, PROXY_CTRL_DS_BT_01, false, Box::new(|h, f, b1, rx, ry| build_ds_bt_01(10, h, f, b1, rx, ry))),
            ("DS BT 0x01 (78B pad)", SonyHidKind::DualSense, PROXY_CTRL_DS_BT_01, false, Box::new(|h, f, b1, rx, ry| build_ds_bt_01(78, h, f, b1, rx, ry))),
            ("DS4 BT 0x11 (78B)", SonyHidKind::DualShock4, PROXY_CTRL_DS4_BT_11, true, Box::new(|h, f, b1, rx, ry| build_ds4_bt_11(78, h, f, b1, rx, ry))),
        ];

        for (label, kind, expect_det, expect_crc, make) in &cases {
            // R1 + D-Pad Down
            let p_r1_down = parse_sony_hid_report(*kind, &make(4, 0, 0x02, 128, 128)).expect(label);
            assert_eq!(p_r1_down.mask, R1 | DOWN, "{label}: R1 + D-Pad Down");
            assert_eq!(p_r1_down.detect_bit, *expect_det, "{label}: detect_bit");
            assert_eq!(p_r1_down.has_bt_crc, *expect_crc, "{label}: has_bt_crc");
            assert_eq!((p_r1_down.rx, p_r1_down.ry), (0.0, 0.0), "{label}: centered right stick");

            // R1 + D-Pad Left
            let p_r1_left = parse_sony_hid_report(*kind, &make(6, 0, 0x02, 128, 128)).expect(label);
            assert_eq!(p_r1_left.mask, R1 | LEFT, "{label}: R1 + D-Pad Left");

            // All 4 D-Pad directions + Cross/Circle + Right-Stick full corners!
            assert_eq!(parse_sony_hid_report(*kind, &make(0, 0, 0, 128, 128)).unwrap().mask, UP);
            assert_eq!(parse_sony_hid_report(*kind, &make(4, 0, 0, 128, 128)).unwrap().mask, DOWN);
            assert_eq!(parse_sony_hid_report(*kind, &make(6, 0, 0, 128, 128)).unwrap().mask, LEFT);
            assert_eq!(parse_sony_hid_report(*kind, &make(2, 0, 0, 128, 128)).unwrap().mask, RIGHT);
            let p_xc = parse_sony_hid_report(*kind, &make(8, 0x20 | 0x40, 0, 255, 0)).expect(label);
            assert_eq!(p_xc.mask, CROSS | CIRCLE, "{label}: Cross + Circle");
            assert!((p_xc.rx - 1.0).abs() < 1e-4, "{label}: right stick full right");
            assert!((p_xc.ry - 1.0).abs() < 1e-4, "{label}: right stick full up");
            let p_neg = parse_sony_hid_report(*kind, &make(8, 0, 0, 0, 255)).expect(label);
            assert!((p_neg.rx + 1.0).abs() < 1e-4, "{label}: right stick full left");
            assert!((p_neg.ry + 1.0).abs() < 1e-4, "{label}: right stick full down");
        }

        // 4. DualSense BT short `0x01` zero-padded to 64 B with R2 held (no phantom D-Pad Up!).
        let mut ds_bt64_r2 = [0u8; 64];
        ds_bt64_r2[0] = 0x01;
        ds_bt64_r2[1] = 128; ds_bt64_r2[2] = 128; ds_bt64_r2[3] = 255; ds_bt64_r2[4] = 128;
        ds_bt64_r2[5] = 0x08; // neutral hat
        ds_bt64_r2[6] = 0x08; // digital R2 bit
        ds_bt64_r2[9] = 210;  // analog R2 trigger
        let p_bt64_r2 = parse_sony_hid_report(SonyHidKind::DualSense, &ds_bt64_r2).expect("BT64 R2");
        assert_eq!(p_bt64_r2.detect_bit, PROXY_CTRL_DS_BT_01);
        assert_eq!(p_bt64_r2.mask, 0, "64B-padded BT 0x01 with R2 held must NEVER decode phantom D-Pad Up");
        assert_eq!(p_bt64_r2.rt, 210);
        assert!((p_bt64_r2.rx - 1.0).abs() < 1e-4);

        // 5. Controller log label check & Right-Stick propagation via `filter_sony_hid_report_in_place`!
        assert_eq!(
            format_detected_controller_label(PROXY_CTRL_DS_BT_31),
            Some("PlayStation DualSense (HID Bluetooth 0x31)")
        );
        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());

        // 6. Oversized 128 B BT `0x31` report via sync `OVERLAPPED` `ReadFile` where `*bytes_read == 0`
        //    and `ov.internal_high == 128` -> decodes Right-Stick, suppresses D-Pad/Cross/Circle,
        //    and recomputes valid IEEE CRC-32 at `[74..78]`!
        const H_BT_SYNC_OV: usize = 0x4510;
        register_sony_hid_handle(H_BT_SYNC_OV, SonyHidKind::DualSense);
        unsafe extern "system" fn mock_read_bt31_sync_ov(
            _h: *mut c_void,
            buf: *mut c_void,
            _n: u32,
            bytes_read: *mut u32,
            ov: *mut WinOverlapped,
        ) -> i32 {
            let s = unsafe { std::slice::from_raw_parts_mut(buf as *mut u8, 128) };
            s.fill(0);
            s[0] = 0x31;
            s[1] = 0x21; // `(seq=2 << 4) | 0x01`
            s[2] = 128; s[3] = 128;
            s[4] = 255; s[5] = 0; // Right stick full right + full up
            s[9] = 0x20 | 0x40 | 0x00; // Cross + Circle + D-Pad Up
            s[10] = 0x02; // R1
            let orig_crc = sony_bt_hid_crc32(&s[..74]);
            s[74..78].copy_from_slice(&orig_crc.to_le_bytes());
            if !bytes_read.is_null() {
                unsafe { *bytes_read = 0 }; // Windows overlapped quirk: 0 here, count in InternalHigh!
            }
            if !ov.is_null() {
                unsafe { (*ov).internal_high = 128 };
            }
            1
        }
        let prev_rf = ORIG_READ_FILE.swap(mock_read_bt31_sync_ov as *const () as usize, Ordering::AcqRel);
        let mut bt128 = [0u8; 128];
        let mut got = 99u32;
        let mut ov = WinOverlapped {
            internal: 0,
            internal_high: 0,
            offset_or_ptr: 0,
            h_event: std::ptr::null_mut(),
        };
        assert_eq!(
            unsafe { hook_read_file(H_BT_SYNC_OV as *mut c_void, bt128.as_mut_ptr().cast(), 128, &mut got, &mut ov) },
            1
        );
        ORIG_READ_FILE.store(prev_rf, Ordering::Release);
        assert_eq!(bt128[9], 0x08, "BT 0x31 D-Pad Up + Cross + Circle must neutralize while open");
        assert_eq!(
            u32::from_le_bytes([bt128[74], bt128[75], bt128[76], bt128[77]]),
            sony_bt_hid_crc32(&bt128[..74]),
            "oversized 128B BT 0x31 buffer must still recompute valid IEEE CRC-32 at [74..78]"
        );
        let (rx, ry) = karma_dx12::raw_hid_right_stick();
        assert!((rx - 1.0).abs() < 1e-4 && (ry - 1.0).abs() < 1e-4);

        // 7. `HidD_GetInputReport` with 547 B Bluetooth buffer suppresses BT `0x31` cleanly!
        unsafe extern "system" fn mock_hidd_in_bt31(
            _h: *mut c_void,
            buf: *mut c_void,
            len: u32,
        ) -> u8 {
            let s = unsafe { std::slice::from_raw_parts_mut(buf as *mut u8, len as usize) };
            s.fill(0);
            s[0] = 0x31;
            s[1] = 0x31;
            s[2] = 128; s[3] = 128; s[4] = 0; s[5] = 255; // RX full left, RY full down
            s[9] = 0x04 | 0x20; // D-Pad Down + Cross
            let crc = sony_bt_hid_crc32(&s[..74]);
            s[74..78].copy_from_slice(&crc.to_le_bytes());
            1
        }
        let prev_in = ORIG_HIDD_GET_INPUT_REPORT.swap(
            mock_hidd_in_bt31 as *const () as usize,
            Ordering::AcqRel,
        );
        let mut bt547 = vec![0u8; 547];
        assert_eq!(
            unsafe { hook_hidd_get_input_report(H_BT_SYNC_OV as *mut c_void, bt547.as_mut_ptr().cast(), 547) },
            1
        );
        ORIG_HIDD_GET_INPUT_REPORT.store(prev_in, Ordering::Release);
        assert_eq!(bt547[9], 0x08, "547B HidD_GetInputReport BT 0x31 must suppress D-Pad/Cross");
        assert_eq!(
            u32::from_le_bytes([bt547[74], bt547[75], bt547[76], bt547[77]]),
            sony_bt_hid_crc32(&bt547[..74])
        );
        let (rx2, ry2) = karma_dx12::raw_hid_right_stick();
        assert!((rx2 + 1.0).abs() < 1e-4 && (ry2 + 1.0).abs() < 1e-4);

        // Cleanup
        let _ = test_press_open_combo();
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        reset_direct_hid_tracking_tables();
        karma_dx12::config::set_controller_support_enabled(prev_ctrl);
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        karma_dx12::config::set_controller_passthrough_while_open(prev_pass);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v362_controller_hooks_null_low_ptr_oob_and_reentry_hardening() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("test_v362_ctrl_safety_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create target test dir");
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));

        let prev_ctrl = karma_dx12::config::controller_support_enabled();
        let prev_block = karma_dx12::block_all_game_input_while_open();
        karma_dx12::config::set_controller_support_enabled(true);
        karma_dx12::set_block_all_game_input_while_open(true);
        reset_direct_hid_tracking_tables();
        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(karma_dx12::is_open());

        // 1. Canonical user-pointer & live VM validation reject null, low sentinels, non-canonical
        //    kernel addresses, and unmapped pages while preserving `GetLastError()`!
        let low_ptr = 0x42usize;
        let kernel_ptr = 0xFFFF_8000_0000_1234usize;
        let unmapped_ptr = 0x0000_0001_0000_0000usize;
        assert!(!is_valid_user_ptr(0));
        assert!(!is_valid_user_ptr(low_ptr));
        assert!(!is_valid_user_ptr(kernel_ptr));
        unsafe { SetLastError(12345) };
        assert!(!proxy_vm_range_valid(low_ptr, 64, true));
        assert!(!proxy_vm_range_valid(kernel_ptr, 64, true));
        assert_eq!(unsafe { GetLastError() }, 12345, "proxy_vm_range_valid must preserve GetLastError");

        // 2. Bogus/low/kernel pointers into path, HID, RawInput, WinMsg, and SDL event helpers NEVER crash!
        assert_eq!(unsafe { classify_sony_hid_path_w(low_ptr as *const u16) }, SonyHidKind::None);
        assert_eq!(unsafe { classify_sony_hid_path_w(kernel_ptr as *const u16) }, SonyHidKind::None);
        assert_eq!(unsafe { classify_sony_hid_path_a(low_ptr as *const u8) }, SonyHidKind::None);
        assert_eq!(unsafe { classify_sony_hid_path_a(kernel_ptr as *const u8) }, SonyHidKind::None);
        unsafe {
            process_sony_direct_hid_report(SonyHidKind::DualSense, low_ptr as *mut c_void, 78);
            process_sony_direct_hid_report(SonyHidKind::DualSense, kernel_ptr as *mut c_void, 78);
            process_sony_direct_hid_report(SonyHidKind::DualSense, unmapped_ptr as *mut c_void, 78);
            filter_raw_input_packet(low_ptr as *mut c_void, 128);
            filter_raw_input_packet(kernel_ptr as *mut c_void, 128);
            filter_win32_message_key(low_ptr as *mut WinMsg, true, 1);
            filter_win32_message_key(kernel_ptr as *mut WinMsg, true, 1);
        }
        assert!(!unsafe { should_swallow_sdl_event(low_ptr as *const c_void, false, true) });
        assert!(!unsafe { should_swallow_sdl_event(kernel_ptr as *const c_void, true, true) });

        // 3. `hook_hidp_get_usages` with adversarial `u32::MAX` length or bogus `usage_list` pointer
        //    NEVER walks out of bounds or faults!
        unsafe extern "system" fn mock_hidp_huge_len(
            _rt: u32,
            _up: u16,
            _lc: u16,
            _list: *mut u16,
            len: *mut u32,
            _ppd: *mut c_void,
            _rep: *mut u8,
            _rlen: u32,
        ) -> i32 {
            if is_valid_user_ptr(len as usize) {
                unsafe { *len = u32::MAX };
            }
            HIDP_STATUS_SUCCESS
        }
        let prev_hidp = ORIG_HIDP_GET_USAGES.swap(mock_hidp_huge_len as *const () as usize, Ordering::AcqRel);
        let mut bogus_len = 0u32;
        assert_eq!(
            unsafe {
                hook_hidp_get_usages(
                    HIDP_INPUT_REPORT,
                    HID_USAGE_PAGE_GENERIC_DESKTOP,
                    0,
                    low_ptr as *mut u16,
                    &mut bogus_len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(
            unsafe {
                hook_hidp_get_usages(
                    HIDP_INPUT_REPORT,
                    HID_USAGE_PAGE_GENERIC_DESKTOP,
                    0,
                    std::ptr::null_mut(),
                    low_ptr as *mut u32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            },
            HIDP_STATUS_SUCCESS
        );
        ORIG_HIDP_GET_USAGES.store(prev_hidp, Ordering::Release);

        // 4. `finish_overlapped_hid_result` with a stashed unmapped/freed buffer pointer NEVER faults!
        const H_STALE_OV: usize = 0x4520;
        register_sony_hid_handle(H_STALE_OV, SonyHidKind::DualSense);
        let mut ov = WinOverlapped {
            internal: 0,
            internal_high: 78,
            offset_or_ptr: 0,
            h_event: std::ptr::null_mut(),
        };
        stash_pending_hid_overlapped(
            (&mut ov as *mut WinOverlapped) as usize,
            H_STALE_OV,
            unmapped_ptr,
            78,
            SonyHidKind::DualSense,
        );
        let mut xfer = 78u32;
        unsafe {
            finish_overlapped_hid_result(H_STALE_OV as *mut c_void, &mut ov, &mut xfer, 1);
            finish_overlapped_hid_result(H_STALE_OV as *mut c_void, low_ptr as *mut WinOverlapped, low_ptr as *mut u32, 1);
        }
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 0);

        // 5. `hook_sdl_get_keyboard_state` returning bogus/negative-length/low pointer NEVER faults!
        unsafe extern "C" fn mock_bad_sdl_kbd(n: *mut i32) -> *const u8 {
            if !n.is_null() {
                unsafe { *n = 512 };
            }
            0x42usize as *const u8
        }
        let prev_skbd = ORIG_SDL_GET_KEYBOARD_STATE.swap(
            mock_bad_sdl_kbd as *const () as usize,
            Ordering::AcqRel,
        );
        assert_eq!(
            unsafe { hook_sdl_get_keyboard_state(low_ptr as *mut i32) } as usize,
            0x42
        );
        ORIG_SDL_GET_KEYBOARD_STATE.store(prev_skbd, Ordering::Release);

        // 6. Mutual recursion across SDL gamepad/poll/peep/keyboard hooks breaks deterministically
        //    at `MAX_HOOK_REENTRY_DEPTH` with ZERO stack overflow and unwinds TLS depth to 0!
        static SDL_BTN_RECUR: AtomicU32 = AtomicU32::new(0);
        unsafe extern "C" fn mock_recur_sdl_btn(gp: *mut c_void, b: i32) -> u8 {
            SDL_BTN_RECUR.fetch_add(1, Ordering::Relaxed);
            unsafe { hook_sdl3_get_gamepad_button(gp, b) }
        }
        SDL_BTN_RECUR.store(0, Ordering::Relaxed);
        let prev_sbtn = ORIG_SDL3_GET_GAMEPAD_BUTTON.swap(
            mock_recur_sdl_btn as *const () as usize,
            Ordering::AcqRel,
        );
        assert_eq!(unsafe { hook_sdl3_get_gamepad_button(std::ptr::null_mut(), 11) }, 0);
        ORIG_SDL3_GET_GAMEPAD_BUTTON.store(prev_sbtn, Ordering::Release);
        assert_eq!(SDL_BTN_RECUR.load(Ordering::Relaxed), u32::from(MAX_HOOK_REENTRY_DEPTH));
        HOOK_REENTRY_DEPTH.with(|d| assert_eq!(d.get(), 0));

        static SDL_POLL_RECUR: AtomicU32 = AtomicU32::new(0);
        unsafe extern "C" fn mock_recur_sdl_poll(ev: *mut c_void) -> i32 {
            SDL_POLL_RECUR.fetch_add(1, Ordering::Relaxed);
            unsafe { hook_sdl3_poll_event(ev) }
        }
        SDL_POLL_RECUR.store(0, Ordering::Relaxed);
        let prev_spoll = ORIG_SDL3_POLL_EVENT.swap(
            mock_recur_sdl_poll as *const () as usize,
            Ordering::AcqRel,
        );
        assert_eq!(unsafe { hook_sdl3_poll_event(std::ptr::null_mut()) }, 0);
        ORIG_SDL3_POLL_EVENT.store(prev_spoll, Ordering::Release);
        assert_eq!(SDL_POLL_RECUR.load(Ordering::Relaxed), u32::from(MAX_HOOK_REENTRY_DEPTH));
        HOOK_REENTRY_DEPTH.with(|d| assert_eq!(d.get(), 0));

        // Cleanup
        let _ = test_press_open_combo();
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        reset_direct_hid_tracking_tables();
        karma_dx12::config::set_controller_support_enabled(prev_ctrl);
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn module_limit_stress_hid_fuzz_dxgi_reentry_and_hook_resilience() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("test_module_limit_stress_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create target test dir");
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));

        let prev_ctrl = karma_dx12::config::controller_support_enabled();
        let prev_block = karma_dx12::block_all_game_input_while_open();
        let prev_pass = karma_dx12::config::controller_passthrough_while_open();
        karma_dx12::config::set_controller_support_enabled(true);
        karma_dx12::set_block_all_game_input_while_open(false);
        karma_dx12::config::set_controller_passthrough_while_open(false);
        reset_direct_hid_tracking_tables();

        // 1. Exhaustive Sony HID report matrix + malformed/truncated/oversized/fuzzed buffers!
        //    Tests DualSense USB 0x01, DualSense BT 0x31 (78/128/547B), DualSense BT short 0x01
        //    (10/64/78B), DualSense Edge paths, DS4 USB 0x01 (64B), DS4 BT 0x11 (78/128/547B),
        //    plus 0..9B truncated, invalid IDs, invalid hat nibbles `9..=15`, >547B oversized,
        //    and 500 deterministic pseudo-random fuzzed reports across open/closed/block-all modes!
        for kind in [SonyHidKind::DualSense, SonyHidKind::DualShock4] {
            for len in 0..=9usize {
                for id in [0x00u8, 0x01, 0x11, 0x31, 0xFF] {
                    let mut short = vec![0x80u8; len];
                    if !short.is_empty() {
                        short[0] = id;
                    }
                    assert!(
                        parse_sony_hid_report(kind, &short).is_none(),
                        "truncated {len}B report (id={id:#x}) must be rejected"
                    );
                }
            }
            for bad_id in [0x00u8, 0x02, 0x05, 0x10, 0x30, 0x32, 0xFF] {
                let mut r = [0x80u8; 78];
                r[0] = bad_id;
                assert!(parse_sony_hid_report(kind, &r).is_none());
            }
            // Reject invalid hat nibbles 9..=15 on every valid layout.
            for bad_hat in 9u8..=15u8 {
                let mut r_short = [128u8; 10];
                r_short[0] = 0x01;
                r_short[5] = bad_hat;
                assert!(parse_sony_hid_report(kind, &r_short).is_none());
                if kind == SonyHidKind::DualSense {
                    let mut r_31 = [128u8; 78];
                    r_31[0] = 0x31;
                    r_31[1] = 0x11;
                    r_31[9] = bad_hat;
                    assert!(parse_sony_hid_report(kind, &r_31).is_none());
                } else {
                    let mut r_11 = [128u8; 78];
                    r_11[0] = 0x11;
                    r_11[1] = 0xC0;
                    r_11[7] = bad_hat;
                    assert!(parse_sony_hid_report(kind, &r_11).is_none());
                }
            }
            // Exhaustive 9 hat values (0..=8) on BT extended (78B & 547B) + USB 0x01 (64B).
            for hat in 0u8..=8u8 {
                let mut usb = [0u8; 64];
                usb[0] = 0x01;
                usb[1] = 0; usb[2] = 255; usb[3] = 255; usb[4] = 0;
                usb[12] = 0x77;
                if kind == SonyHidKind::DualSense {
                    usb[8] = hat;
                    usb[9] = 0x03;
                } else {
                    usb[5] = hat;
                    usb[6] = 0x03;
                }
                let p_usb = parse_sony_hid_report(kind, &usb).expect("valid USB 0x01");
                assert_eq!(p_usb.mask & 0x0C00, 0x0C00);
                assert!((p_usb.rx - 1.0).abs() < 1e-4 && (p_usb.ry - 1.0).abs() < 1e-4);

                for bt_len in [78usize, 547usize] {
                    let mut bt = vec![0u8; bt_len];
                    if kind == SonyHidKind::DualSense {
                        bt[0] = 0x31;
                        bt[1] = 0x11;
                        bt[2] = 128; bt[3] = 128; bt[4] = 0; bt[5] = 255;
                        bt[9] = hat | 0x20;
                        bt[10] = 0x02;
                    } else {
                        bt[0] = 0x11;
                        bt[1] = 0xC0;
                        bt[3] = 128; bt[4] = 128; bt[5] = 0; bt[6] = 255;
                        bt[7] = hat | 0x20;
                        bt[8] = 0x02;
                    }
                    let p_bt = parse_sony_hid_report(kind, &bt).expect("valid BT extended");
                    assert!(p_bt.has_bt_crc);
                    assert_eq!(p_bt.mask & 0x0804, 0x0804); // R1 + Cross
                    assert!((p_bt.rx + 1.0).abs() < 1e-4 && (p_bt.ry + 1.0).abs() < 1e-4);
                }
            }
        }
        // Oversized (> 547B) buffers into `process_sony_direct_hid_report` must be safely skipped!
        let mut oversized = vec![0x31u8; 1024];
        oversized[1] = 0x11;
        oversized[9] = 0x00;
        if !karma_dx12::is_open() {
            assert!(test_press_open_combo());
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        unsafe {
            process_sony_direct_hid_report(
                SonyHidKind::DualSense,
                oversized.as_mut_ptr().cast(),
                oversized.len(),
            );
        }
        assert_eq!(oversized[9], 0x00, ">547B direct HID buffer must be skipped untouched");

        // 500 deterministic pseudo-random fuzzed HID reports (0..=600B) across open/block-all modes!
        let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next_u8 = || -> u8 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng & 0xFF) as u8
        };
        for i in 0..500usize {
            karma_dx12::set_block_all_game_input_while_open((i & 1) == 0);
            let len = (i * 19) % 601;
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = next_u8();
            }
            if !buf.is_empty() && (i % 3 != 0) {
                buf[0] = match i % 3 {
                    1 => 0x31,
                    2 => 0x11,
                    _ => 0x01,
                };
            }
            let kind = if (i & 2) == 0 {
                SonyHidKind::DualSense
            } else {
                SonyHidKind::DualShock4
            };
            let before = buf.clone();
            let parsed = parse_sony_hid_report(kind, &buf);
            filter_sony_hid_report_in_place(kind, &mut buf);
            if let Some(p) = parsed
                && p.has_bt_crc
                && buf.len() >= 78
                && buf[..74] != before[..74]
            {
                assert_eq!(
                    u32::from_le_bytes([buf[74], buf[75], buf[76], buf[77]]),
                    sony_bt_hid_crc32(&buf[..74]),
                    "fuzzed mutated BT report #{i} must have valid IEEE CRC-32"
                );
            }
        }

        // 2. Re-entrant DXGI `CreateDXGIFactory` / `CreateDXGIFactory1` / `CreateDXGIFactory2`
        //    + `Present` depth-limit stress (`0..=16`) — zero stack overflow, exact TLS unwind!
        init_real_dxgi_exports();
        static FAC0_CALLS: AtomicU32 = AtomicU32::new(0);
        static FAC1_CALLS: AtomicU32 = AtomicU32::new(0);
        static FAC2_CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_recur_fac0(riid: *const GUID, pp: *mut *mut c_void) -> HRESULT {
            let n = FAC0_CALLS.fetch_add(1, Ordering::Relaxed);
            if n < 16 {
                unsafe { hook_dxgi_create_factory(riid, pp) }
            } else {
                HRESULT(-2147467259i32)
            }
        }
        unsafe extern "system" fn mock_recur_fac1(riid: *const GUID, pp: *mut *mut c_void) -> HRESULT {
            let n = FAC1_CALLS.fetch_add(1, Ordering::Relaxed);
            if n < 16 {
                unsafe { hook_dxgi_create_factory1(riid, pp) }
            } else {
                HRESULT(-2147467259i32)
            }
        }
        unsafe extern "system" fn mock_recur_fac2(flags: u32, riid: *const GUID, pp: *mut *mut c_void) -> HRESULT {
            let n = FAC2_CALLS.fetch_add(1, Ordering::Relaxed);
            if n < 16 {
                unsafe { hook_dxgi_create_factory2(flags, riid, pp) }
            } else {
                HRESULT(-2147467259i32)
            }
        }
        let prev_self_sz = DLL_IMAGE_SIZE.swap(0, Ordering::AcqRel);
        let prev_f0 = FN_CREATE_FACTORY.swap(mock_recur_fac0 as *const () as usize, Ordering::AcqRel);
        let prev_s0 = SYS_CREATE_FACTORY.swap(mock_recur_fac0 as *const () as usize, Ordering::AcqRel);
        let prev_o0 = ORIG_DXGI_CREATE_FACTORY.swap(0, Ordering::AcqRel);
        let prev_f1 = FN_CREATE_FACTORY1.swap(mock_recur_fac1 as *const () as usize, Ordering::AcqRel);
        let prev_s1 = SYS_CREATE_FACTORY1.swap(mock_recur_fac1 as *const () as usize, Ordering::AcqRel);
        let prev_o1 = ORIG_DXGI_CREATE_FACTORY1.swap(0, Ordering::AcqRel);
        let prev_f2 = FN_CREATE_FACTORY2.swap(mock_recur_fac2 as *const () as usize, Ordering::AcqRel);
        let prev_s2 = SYS_CREATE_FACTORY2.swap(mock_recur_fac2 as *const () as usize, Ordering::AcqRel);
        let prev_o2 = ORIG_DXGI_CREATE_FACTORY2.swap(0, Ordering::AcqRel);

        let mut out_fac: *mut c_void = std::ptr::null_mut();
        for _ in 0..8 {
            FAC0_CALLS.store(0, Ordering::Relaxed);
            FAC1_CALLS.store(0, Ordering::Relaxed);
            FAC2_CALLS.store(0, Ordering::Relaxed);
            let _ = unsafe { hook_dxgi_create_factory(&IDXGIFactory4::IID, &mut out_fac) };
            let _ = unsafe { hook_dxgi_create_factory1(&IDXGIFactory4::IID, &mut out_fac) };
            let _ = unsafe { hook_dxgi_create_factory2(1, &IDXGIFactory4::IID, &mut out_fac) };
            assert!(FAC0_CALLS.load(Ordering::Relaxed) <= 3);
            assert!(FAC1_CALLS.load(Ordering::Relaxed) <= 3);
            assert!(FAC2_CALLS.load(Ordering::Relaxed) <= 3);
            IN_DXGI_FACTORY_DEPTH.with(|d| assert_eq!(d.get(), [0; 3]));
            IN_DXGI_FACTORY_LAST_PTR.with(|p| assert_eq!(p.get(), [0; 3]));
        }

        DLL_IMAGE_SIZE.store(prev_self_sz, Ordering::Release);
        FN_CREATE_FACTORY.store(prev_f0, Ordering::Release);
        SYS_CREATE_FACTORY.store(prev_s0, Ordering::Release);
        ORIG_DXGI_CREATE_FACTORY.store(prev_o0, Ordering::Release);
        FN_CREATE_FACTORY1.store(prev_f1, Ordering::Release);
        SYS_CREATE_FACTORY1.store(prev_s1, Ordering::Release);
        ORIG_DXGI_CREATE_FACTORY1.store(prev_o1, Ordering::Release);
        FN_CREATE_FACTORY2.store(prev_f2, Ordering::Release);
        SYS_CREATE_FACTORY2.store(prev_s2, Ordering::Release);
        ORIG_DXGI_CREATE_FACTORY2.store(prev_o2, Ordering::Release);

        // Nested `Present` same-orig cycle stress across 4 consecutive invocations (breaks on hop #1!).
        static STRESS_PRES_CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_stress_pres(this: *mut c_void, s: u32, f: u32) -> HRESULT {
            let n = STRESS_PRES_CALLS.fetch_add(1, Ordering::Relaxed);
            if n < 16 {
                unsafe { hooked_present(this, s, f) }
            } else {
                HRESULT(0)
            }
        }
        let prev_self_sz_sp = DLL_IMAGE_SIZE.swap(0, Ordering::AcqRel);
        let mut fake_vt = [0usize; 16];
        let vt_key = fake_vt.as_mut_ptr() as usize;
        let mut fake_sc: usize = vt_key;
        let prev_fvt = FAST_PRESENT_VT.swap(vt_key, Ordering::AcqRel);
        let prev_ffn = FAST_PRESENT_FN.swap(mock_stress_pres as *const () as usize, Ordering::AcqRel);
        for _ in 0..4 {
            STRESS_PRES_CALLS.store(0, Ordering::Relaxed);
            let _ = unsafe { hooked_present((&mut fake_sc as *mut usize).cast(), 0, DXGI_PRESENT_TEST_FLAG) };
            assert_eq!(STRESS_PRES_CALLS.load(Ordering::Relaxed), 1);
            VTABLE_HOOK_DEPTH.with(|d| assert_eq!(d.get(), 0));
        }
        FAST_PRESENT_VT.store(prev_fvt, Ordering::Release);
        FAST_PRESENT_FN.store(prev_ffn, Ordering::Release);
        DLL_IMAGE_SIZE.store(prev_self_sz_sp, Ordering::Release);

        // 3. Adversarial pointer matrix (`0`, `0x1`, `0x42`, `0xFFFF`, unmapped `0x1_0000_0000`,
        //    kernel `0xFFFF_8000_0000_0000`, `usize::MAX`) across EVERY proxy input/HID/SDL hook!
        let bad_ptrs: [usize; 7] = [
            0,
            0x1,
            0x42,
            0xFFFF,
            0x0000_0001_0000_0000,
            0xFFFF_8000_0000_0000,
            usize::MAX,
        ];
        unsafe extern "system" fn noop_kbd(_p: *mut u8) -> i32 { 1 }
        unsafe extern "system" fn noop_joy(_id: u32, _p: *mut JoyInfoEx) -> u32 { 0 }
        unsafe extern "system" fn noop_xi(_idx: u32, _p: *mut XInputState) -> u32 { 0 }
        unsafe extern "system" fn noop_rid(_h: *mut c_void, _cmd: u32, _p: *mut c_void, _sz: *mut u32, _hsz: u32) -> u32 { 128 }
        unsafe extern "system" fn noop_rib(_p: *mut c_void, _sz: *mut u32, _hsz: u32) -> u32 { 4 }
        unsafe extern "system" fn noop_hidd_attrs(_h: *mut c_void, _a: *mut HidDAttributes) -> u8 { 1 }
        unsafe extern "system" fn noop_hidd_in(_h: *mut c_void, _b: *mut c_void, _l: u32) -> u8 { 1 }
        unsafe extern "system" fn noop_hidp_val(_rt: u32, _up: u16, _lc: u16, _u: u16, _v: *mut u32, _ppd: *mut c_void, _r: *mut u8, _rl: u32) -> i32 { HIDP_STATUS_SUCCESS }
        unsafe extern "system" fn noop_rf(_h: *mut c_void, _b: *mut c_void, _n: u32, _br: *mut u32, _ov: *mut WinOverlapped) -> i32 { 1 }
        unsafe extern "C" fn noop_sdl_rel(_x: *mut u32, _y: *mut u32) -> u32 { 1 }
        unsafe extern "C" fn noop_sdl_peep(_e: *mut c_void, _n: i32, _a: i32, _mn: u32, _mx: u32) -> i32 { 8 }
        unsafe extern "system" fn noop_gpa(_h: *mut c_void, _n: *const u8) -> *mut c_void { 0xCAFE_0000usize as *mut c_void }

        let prev_scan = EARLY_CTRL_SCAN_STARTED.swap(true, Ordering::AcqRel);
        let prev_gkbs = ORIG_GET_KEYBOARD_STATE.swap(noop_kbd as *const () as usize, Ordering::AcqRel);
        let prev_joy = ORIG_WINMM_JOY_GET_POS_EX.swap(noop_joy as *const () as usize, Ordering::AcqRel);
        let prev_xi = ORIG_XINPUT_1_4.swap(noop_xi as *const () as usize, Ordering::AcqRel);
        let prev_rid = ORIG_GET_RAW_INPUT_DATA.swap(noop_rid as *const () as usize, Ordering::AcqRel);
        let prev_rib = ORIG_GET_RAW_INPUT_BUFFER.swap(noop_rib as *const () as usize, Ordering::AcqRel);
        let prev_ha = ORIG_HIDD_GET_ATTRIBUTES.swap(noop_hidd_attrs as *const () as usize, Ordering::AcqRel);
        let prev_hi = ORIG_HIDD_GET_INPUT_REPORT.swap(noop_hidd_in as *const () as usize, Ordering::AcqRel);
        let prev_hv = ORIG_HIDP_GET_USAGE_VALUE.swap(noop_hidp_val as *const () as usize, Ordering::AcqRel);
        let prev_rf = ORIG_READ_FILE.swap(noop_rf as *const () as usize, Ordering::AcqRel);
        let prev_sr = ORIG_SDL_GET_REL_MOUSE_STATE.swap(noop_sdl_rel as *const () as usize, Ordering::AcqRel);
        let prev_sp = ORIG_SDL3_PEEP_EVENTS.swap(noop_sdl_peep as *const () as usize, Ordering::AcqRel);
        let prev_gpa = ORIG_GET_PROC_ADDRESS.swap(noop_gpa as *const () as usize, Ordering::AcqRel);
        reset_host_xinput_backoff();

        let mut cap_sz = 256u32;
        let mut read_len = 78u32;
        const H_BAD_PTR_HID: usize = 0x4530;
        register_sony_hid_handle(H_BAD_PTR_HID, SonyHidKind::DualSense);
        for &bad in &bad_ptrs {
            unsafe {
                // Only pass unmapped pointer to hooks that validate via `proxy_vm_range_valid`;
                // pass all canonical-rejected pointers (`0`, `0x1`, `0x42`, `0xFFFF`, kernel, MAX) to every hook!
                if !is_valid_user_ptr(bad) {
                    let _ = hook_get_keyboard_state(bad as *mut u8);
                    let _ = hook_winmm_joy_get_pos_ex(0, bad as *mut JoyInfoEx);
                    let _ = hook_xinput_get_state_1_4(0, bad as *mut XInputState);
                    let _ = hook_get_raw_input_data(std::ptr::null_mut(), RID_INPUT, bad as *mut c_void, &mut cap_sz, 24);
                    let _ = hook_get_raw_input_buffer(bad as *mut c_void, bad as *mut u32, 24);
                    let _ = hook_sdl_get_rel_mouse_state(bad as *mut u32, bad as *mut u32);
                    let _ = hook_get_proc_address(0x1234usize as *mut c_void, bad as *const u8);
                    filter_win32_message_key(bad as *mut WinMsg, true, 1);
                }
                let _ = hook_hidd_get_attributes(H_BAD_PTR_HID as *mut c_void, bad as *mut HidDAttributes);
                let _ = hook_hidd_get_input_report(H_BAD_PTR_HID as *mut c_void, bad as *mut c_void, 78);
                let _ = hook_hidp_get_usage_value(
                    HIDP_INPUT_REPORT,
                    HID_USAGE_PAGE_GENERIC_DESKTOP,
                    0,
                    HID_USAGE_GENERIC_HATSWITCH,
                    bad as *mut u32,
                    bad as *mut c_void,
                    std::ptr::null_mut(),
                    0,
                );
                assert_eq!(resolve_hidp_hat_neutral(bad as *mut c_void), HID_HATSWITCH_NEUTRAL);
                let _ = hook_read_file(
                    H_BAD_PTR_HID as *mut c_void,
                    bad as *mut c_void,
                    78,
                    &mut read_len,
                    std::ptr::null_mut(),
                );
                let _ = hook_sdl3_peep_events(bad as *mut c_void, 8, SDL_GETEVENT, 0, 0xFFFF);
                let _ = hook_get_raw_input_buffer(bad as *mut c_void, &mut cap_sz, 24);
                assert_eq!(classify_sony_hid_path_w(bad as *const u16), SonyHidKind::None);
                assert_eq!(classify_sony_hid_path_a(bad as *const u8), SonyHidKind::None);
            }
            HOOK_REENTRY_DEPTH.with(|d| assert_eq!(d.get(), 0));
        }

        // Restore all hook originals cleanly.
        ORIG_GET_KEYBOARD_STATE.store(prev_gkbs, Ordering::Release);
        ORIG_WINMM_JOY_GET_POS_EX.store(prev_joy, Ordering::Release);
        ORIG_XINPUT_1_4.store(prev_xi, Ordering::Release);
        ORIG_GET_RAW_INPUT_DATA.store(prev_rid, Ordering::Release);
        ORIG_GET_RAW_INPUT_BUFFER.store(prev_rib, Ordering::Release);
        ORIG_HIDD_GET_ATTRIBUTES.store(prev_ha, Ordering::Release);
        ORIG_HIDD_GET_INPUT_REPORT.store(prev_hi, Ordering::Release);
        ORIG_HIDP_GET_USAGE_VALUE.store(prev_hv, Ordering::Release);
        ORIG_READ_FILE.store(prev_rf, Ordering::Release);
        ORIG_SDL_GET_REL_MOUSE_STATE.store(prev_sr, Ordering::Release);
        ORIG_SDL3_PEEP_EVENTS.store(prev_sp, Ordering::Release);
        ORIG_GET_PROC_ADDRESS.store(prev_gpa, Ordering::Release);
        EARLY_CTRL_SCAN_STARTED.store(prev_scan, Ordering::Release);
        reset_host_xinput_backoff();

        // Final cleanup
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        reset_direct_hid_tracking_tables();
        karma_dx12::config::set_controller_support_enabled(prev_ctrl);
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        karma_dx12::config::set_controller_passthrough_while_open(prev_pass);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v372_optiscaler_coexistence_clean_detection_companion_and_downstream_roles() {
        // 1. Clean filename & config detection (zero binary PE header/export parsing).
        assert!(filename_contains_optiscaler("OptiScaler.dll"));
        assert!(filename_contains_optiscaler("OPTISCALER.ASI"));
        assert!(filename_contains_optiscaler("dxgi_optiscaler.dll"));
        assert!(!filename_contains_optiscaler("dxgi.dll"));
        assert!(!filename_contains_optiscaler("version.dll"));
        assert!(!filename_contains_optiscaler("dxgi_chain.dll"));
        assert!(!filename_contains_optiscaler(""));

        // 2. Real loaded Windows system DLLs (`dxgi.dll`, `version.dll`) never false-positive.
        let sys_dxgi = unsafe { GetModuleHandleA(b"dxgi.dll\0".as_ptr()) };
        if !sys_dxgi.is_null() {
            assert!(!is_optiscaler_module(sys_dxgi));
        }
        let sys_ver = unsafe { GetModuleHandleA(b"version.dll\0".as_ptr()) };
        if !sys_ver.is_null() {
            assert!(!is_optiscaler_module(sys_ver));
        }
        assert!(!is_optiscaler_module(std::ptr::null_mut()));

        // 3. On-disk `file_looks_like_optiscaler`, `dir_has_optiscaler_ini`, and
        //    `select_companion_mod_candidate` priority & guards!
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("test_v372_optiscaler_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let plugins_dir = tmp.join("plugins");
        let root_stuff = tmp.join("karmaStuff");
        std::fs::create_dir_all(&plugins_dir).expect("create plugins dir");
        std::fs::create_dir_all(&root_stuff).expect("create root karmaStuff");

        assert!(!dir_has_optiscaler_ini(&tmp));
        std::fs::write(tmp.join("OptiScaler.ini"), b"[Menu]\n").expect("write OptiScaler.ini");
        assert!(dir_has_optiscaler_ini(&tmp));

        let reshade_chain = tmp.join("dxgi_orig.dll");
        std::fs::write(&reshade_chain, b"stub").expect("write reshade fixture");
        assert!(!file_looks_like_optiscaler(&reshade_chain));

        // Unsupported `dxgi_optiscaler.dll` alone is NOT auto-loaded as a companion (OptiScaler rejects it).
        let wrong_opti = tmp.join("dxgi_optiscaler.dll");
        std::fs::write(&wrong_opti, b"stub").expect("write dxgi_optiscaler fixture");
        assert!(file_looks_like_optiscaler(&wrong_opti));
        assert_eq!(select_companion_mod_candidate(&tmp, true, false), None);

        // `OptiScaler.asi` is selected when present, and `OptiScaler.dll` takes priority over `.asi`.
        let opti_asi = tmp.join("OptiScaler.asi");
        std::fs::write(&opti_asi, b"stub").expect("write OptiScaler.asi");
        assert!(file_looks_like_optiscaler(&opti_asi));
        assert_eq!(
            select_companion_mod_candidate(&tmp, true, false),
            Some("OptiScaler.asi")
        );
        let opti_dll = tmp.join("OptiScaler.dll");
        std::fs::write(&opti_dll, b"stub").expect("write OptiScaler.dll");
        assert!(file_looks_like_optiscaler(&opti_dll));
        assert_eq!(
            select_companion_mod_candidate(&tmp, true, false),
            Some("OptiScaler.dll")
        );
        // Never double-load when OptiScaler is already loaded (e.g. as `version.dll` / `d3d12.dll`),
        // nor when KARMA is in non-primary / downstream-chained mode!
        assert_eq!(select_companion_mod_candidate(&tmp, true, true), None);
        assert_eq!(select_companion_mod_candidate(&tmp, false, false), None);

        // 4. `ProxyLoadRole::ChainedDownstreamDxgi` covers OptiScaler's `dxgi-original.dll` AND
        //    `plugins\dxgi.dll`, while `mods\KARMADX12.dll` stays `NonPrimaryDxgi`!
        const SELF_BASE: usize = 0x0000_7FF7_1000_0000;
        const OPTI_DXGI: usize = 0x0000_7FF7_2000_0000;
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, OPTI_DXGI, Some("dxgi-original.dll"), Some("bin"), false),
            ProxyLoadRole::ChainedDownstreamDxgi
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, 0, Some("DXGI-ORIGINAL.DLL"), Some("bin"), false),
            ProxyLoadRole::ChainedDownstreamDxgi
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, OPTI_DXGI, Some("dxgi_chain.dll"), Some("bin"), false),
            ProxyLoadRole::ChainedDownstreamDxgi
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, OPTI_DXGI, Some("dxgi.dll"), Some("plugins"), false),
            ProxyLoadRole::ChainedDownstreamDxgi
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, OPTI_DXGI, Some("KARMADX12.dll"), Some("mods"), false),
            ProxyLoadRole::NonPrimaryDxgi
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, SELF_BASE, Some("dxgi.dll"), Some("bin"), false),
            ProxyLoadRole::PrimaryDxgi
        );

        // 5. `plugins\dxgi.dll` (OptiScaler `plugins` folder chaining) resolves parent `karmaStuff\`!
        assert_eq!(
            resolve_proxy_stuff_dir_candidates(Some(&plugins_dir), None),
            root_stuff
        );
        assert_eq!(COMPANION_MOD_CANDIDATES, ["OptiScaler.dll", "OptiScaler.asi"]);
        assert_eq!(OPTISCALER_RUNTIME_MODULE_NAMES.len(), 6);
        assert!(OPTISCALER_RUNTIME_MODULE_NAMES.contains(&"version.dll"));
        assert!(OPTISCALER_RUNTIME_MODULE_NAMES.contains(&"d3d12.dll"));
        assert!(OPTISCALER_RUNTIME_MODULE_NAMES.contains(&"winmm.dll"));
        assert!(OPTISCALER_RUNTIME_MODULE_NAMES.contains(&"OptiScaler.dll"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v372_p0_heap_corruption_hardening_nt_hid_filter_last_error_and_fence_safety() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_direct_hid_tracking_tables();

        // 1. Zero-IRP `FILE_FS_DEVICE_INFORMATION` filter strictly matches Windows HID PDOs (`0x22` + `0x80`).
        assert!(nt_fs_device_info_is_hid_candidate(0x22, 0x80));
        assert!(nt_fs_device_info_is_hid_candidate(0x22, 0x0000_0180));
        assert!(!nt_fs_device_info_is_hid_candidate(0x22, 0x00)); // Missing FILE_DEVICE_SECURE_OPEN
        assert!(!nt_fs_device_info_is_hid_candidate(0x07, 0x80)); // FILE_DEVICE_DISK
        assert!(!nt_fs_device_info_is_hid_candidate(0x11, 0x80)); // FILE_DEVICE_NAMED_PIPE / socket
        assert!(!nt_fs_device_info_is_hid_candidate(0x12, 0x100)); // MountPointManager
        assert!(!nt_fs_device_info_is_hid_candidate(0x15, 0x100)); // FILE_DEVICE_NULL

        // 2. NT object-name filter accepts real Windows PnP HID PDOs & HID minidrivers, rejects unrelated drivers.
        let to_u16 = |s: &str| -> Vec<u16> { s.encode_utf16().collect() };
        assert!(nt_hid_object_name_is_candidate(&to_u16("\\Device\\0000009e")));
        assert!(nt_hid_object_name_is_candidate(&to_u16("\\DEVICE\\000000AB")));
        assert!(nt_hid_object_name_is_candidate(&to_u16("\\Device\\HID#0001")));
        assert!(nt_hid_object_name_is_candidate(&to_u16("\\Device\\BthHidDevice")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("\\Device\\MountPointManager")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("\\Device\\Afd")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("\\Device\\NDIS")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("\\Device\\Null")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("\\Device\\DxgKrnl")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("\\Device\\HarddiskVolume1\\test.bin")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("\\Device\\NamedPipe\\ipc")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("\\Device\\01")));

        // 3. Live Windows non-HID handles (`\\.\MountPointManager` = `FILE_TYPE_UNKNOWN`, `\\.\NUL` = `FILE_TYPE_CHAR`)
        //    must NEVER invoke `HidD_GetAttributes` AND must preserve thread `GetLastError()` verbatim!
        static HIDD_PROBE_CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_hidd_counting(
            _h: *mut c_void,
            _attrs: *mut HidDAttributes,
        ) -> u8 {
            HIDD_PROBE_CALLS.fetch_add(1, Ordering::Relaxed);
            0
        }
        HIDD_PROBE_CALLS.store(0, Ordering::Relaxed);
        let prev_hidd = ORIG_HIDD_GET_ATTRIBUTES.swap(
            mock_hidd_counting as *const () as usize,
            Ordering::AcqRel,
        );
        let open_ro = |path: &str| -> *mut c_void {
            let w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                k32_create_file_w(
                    w.as_ptr(),
                    0,
                    FILE_SHARE_RW,
                    std::ptr::null(),
                    3, // OPEN_EXISTING
                    0,
                    std::ptr::null_mut(),
                )
            }
        };
        for dev_path in ["\\\\.\\MountPointManager", "\\\\.\\NUL"] {
            let h = open_ro(dev_path);
            assert!(
                !h.is_null() && (h as isize) != -1,
                "expected valid handle for {dev_path}"
            );
            unsafe { SetLastError(0x1234) };
            assert_eq!(lazy_discover_sony_hid_handle(h), SonyHidKind::None);
            assert_eq!(
                unsafe { GetLastError() },
                0x1234,
                "lazy_discover_sony_hid_handle must preserve GetLastError on {dev_path}"
            );
            assert!(is_cached_non_hid_handle(h as usize));
            unsafe {
                let _ = CloseHandle(h);
            }
            invalidate_non_hid_handle_cache(h as usize);
        }
        assert_eq!(
            HIDD_PROBE_CALLS.load(Ordering::Relaxed),
            0,
            "non-HID kernel devices must NEVER receive HidD_GetAttributes IOCTLs!"
        );
        ORIG_HIDD_GET_ATTRIBUTES.store(prev_hidd, Ordering::Release);

        // 4. `hook_create_file_w` & `hook_create_file_a` preserve `ERROR_ALREADY_EXISTS (183)`
        //    on both long `\\?\` paths and Sony DualSense HID paths without `RefCell` TLS borrows!
        const ERROR_ALREADY_EXISTS: u32 = 183;
        unsafe extern "system" fn mock_cfw_exists(
            _name: *const u16,
            _acc: u32,
            _sh: u32,
            _sa: *const c_void,
            _disp: u32,
            _fl: u32,
            _tpl: *mut c_void,
        ) -> *mut c_void {
            unsafe { SetLastError(ERROR_ALREADY_EXISTS) };
            0x0000_0000_0000_5550usize as *mut c_void
        }
        unsafe extern "system" fn mock_cfa_exists(
            _name: *const u8,
            _acc: u32,
            _sh: u32,
            _sa: *const c_void,
            _disp: u32,
            _fl: u32,
            _tpl: *mut c_void,
        ) -> *mut c_void {
            unsafe { SetLastError(ERROR_ALREADY_EXISTS) };
            0x0000_0000_0000_5554usize as *mut c_void
        }
        let prev_cfw = ORIG_CREATE_FILE_W.swap(mock_cfw_exists as *const () as usize, Ordering::AcqRel);
        let prev_cfa = ORIG_CREATE_FILE_A.swap(mock_cfa_exists as *const () as usize, Ordering::AcqRel);
        let long_disk_w: Vec<u16> = "\\\\?\\D:\\test\\cache.bin\0".encode_utf16().collect();
        let ds_hid_w: Vec<u16> = "\\\\?\\hid#vid_054c&pid_0ce6#7&1234\0".encode_utf16().collect();
        let h1 = unsafe {
            hook_create_file_w(long_disk_w.as_ptr(), 0, 0, std::ptr::null(), 4, 0, std::ptr::null_mut())
        };
        assert_eq!(h1 as usize, 0x5550);
        assert_eq!(unsafe { GetLastError() }, ERROR_ALREADY_EXISTS);
        let h2 = unsafe {
            hook_create_file_w(ds_hid_w.as_ptr(), 0, 0, std::ptr::null(), 4, 0, std::ptr::null_mut())
        };
        assert_eq!(h2 as usize, 0x5550);
        assert_eq!(unsafe { GetLastError() }, ERROR_ALREADY_EXISTS);
        assert_eq!(lookup_sony_hid_handle(0x5550), SonyHidKind::DualSense);

        let ds_hid_a = b"\\\\?\\hid#vid_054c&pid_0df2#7&abcd\0";
        let h3 = unsafe {
            hook_create_file_a(ds_hid_a.as_ptr(), 0, 0, std::ptr::null(), 4, 0, std::ptr::null_mut())
        };
        assert_eq!(h3 as usize, 0x5554);
        assert_eq!(unsafe { GetLastError() }, ERROR_ALREADY_EXISTS);
        assert_eq!(lookup_sony_hid_handle(0x5554), SonyHidKind::DualSense);
        ORIG_CREATE_FILE_W.store(prev_cfw, Ordering::Release);
        ORIG_CREATE_FILE_A.store(prev_cfa, Ordering::Release);

        // 5. `hook_get_proc_address` preserves `GetLastError()` across tracked slow-path probes.
        unsafe extern "system" fn mock_gpa_err(
            _hmod: *mut c_void,
            _name: *const u8,
        ) -> *mut c_void {
            unsafe { SetLastError(0x5678) };
            0x0000_7FF7_CAFE_0000usize as *mut c_void
        }
        let prev_gpa = ORIG_GET_PROC_ADDRESS.swap(mock_gpa_err as *const () as usize, Ordering::AcqRel);
        let p = unsafe { hook_get_proc_address(0x0000_7FF7_1111_0000usize as *mut c_void, b"CreateFileW\0".as_ptr()) };
        assert_eq!(p as usize, 0x0000_7FF7_CAFE_0000usize);
        assert_eq!(unsafe { GetLastError() }, 0x5678);
        ORIG_GET_PROC_ADDRESS.store(prev_gpa, Ordering::Release);

        // 6. Fence retirement predicate rejects both still-in-flight work AND device removal (`u64::MAX`).
        assert!(fence_value_genuinely_retired(0, 0));
        assert!(fence_value_genuinely_retired(10, 0));
        assert!(fence_value_genuinely_retired(5, 5));
        assert!(fence_value_genuinely_retired(6, 5));
        assert!(!fence_value_genuinely_retired(4, 5));
        assert!(!fence_value_genuinely_retired(u64::MAX, 5));
        assert!(fence_value_genuinely_retired(u64::MAX, 0));

        // 7. Expanded 256-slot non-HID negative cache holds 200 simultaneous handles with zero eviction!
        assert!(NON_HID_HANDLE_SLOTS >= 256);
        reset_direct_hid_tracking_tables();
        for i in 1usize..=200usize {
            cache_non_hid_handle(i * 4);
        }
        for i in 1usize..=200usize {
            assert!(is_cached_non_hid_handle(i * 4));
        }

        reset_direct_hid_tracking_tables();
    }

    #[test]
    fn v400_wine_proton_compat_and_dxgi_vtable_recursion_guards() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // 1. `GH #76` Wine / Proton / CrossOver version parsing & log suffix formatting.
        assert_eq!(parse_wine_version_bytes(b"9.0\0"), Some("9.0".to_owned()));
        assert_eq!(
            parse_wine_version_bytes(b"10.0-rc3\0extra"),
            Some("10.0-rc3".to_owned())
        );
        assert_eq!(parse_wine_version_bytes(b""), None);
        assert_eq!(parse_wine_version_bytes(b"\0"), None);
        assert_eq!(format_wine_log_suffix(None), "");
        assert_eq!(format_wine_log_suffix(Some("unknown")), " wine=true");
        assert_eq!(
            format_wine_log_suffix(Some("9.0")),
            " wine=true wine_ver=9.0"
        );
        // Native Windows host reports no `wine_get_version` export.
        assert!(!is_wine_environment());

        // 2. `GH #76` Wine/Proton NT HID PDO probe fallback vs strict native Windows protection!
        // Native Windows: strictly requires `STATUS_SUCCESS` + `FILE_DEVICE_UNKNOWN (0x22)` + `FILE_DEVICE_SECURE_OPEN (0x80)`.
        assert_eq!(
            eval_nt_hid_device_info_probe(0, FILE_DEVICE_UNKNOWN, FILE_DEVICE_SECURE_OPEN, false),
            NtHidProbeVerdict::CheckObjName
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(0, FILE_DEVICE_UNKNOWN, 0, false),
            NtHidProbeVerdict::Reject
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(NT_STATUS_NOT_IMPLEMENTED, 0, 0, false),
            NtHidProbeVerdict::Reject
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(0, 0x12, 0x100, false), // MountPointManager
            NtHidProbeVerdict::Reject
        );
        // Wine / Proton / CrossOver: tolerates omitted `FILE_DEVICE_SECURE_OPEN` and unimplemented
        // NTSTATUS codes (`STATUS_NOT_IMPLEMENTED`, `STATUS_INVALID_DEVICE_REQUEST`, `STATUS_NOT_SUPPORTED`),
        // while STILL rejecting concrete non-HID devices (`disk 0x07`, `pipe 0x11`, `mount 0x12`, `null 0x15`)
        // and invalid handle errors (`0xC0000008`)!
        assert_eq!(
            eval_nt_hid_device_info_probe(0, FILE_DEVICE_UNKNOWN, 0, true),
            NtHidProbeVerdict::CheckObjName
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(NT_STATUS_NOT_IMPLEMENTED, 0, 0, true),
            NtHidProbeVerdict::AcceptWineFallback
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(NT_STATUS_INVALID_DEVICE_REQUEST, 0, 0, true),
            NtHidProbeVerdict::AcceptWineFallback
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(NT_STATUS_NOT_SUPPORTED, 0, 0, true),
            NtHidProbeVerdict::AcceptWineFallback
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(NT_STATUS_INVALID_INFO_CLASS, 0, 0, true),
            NtHidProbeVerdict::AcceptWineFallback
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(0xC000_0008u32 as i32, 0, 0, true), // STATUS_INVALID_HANDLE
            NtHidProbeVerdict::Reject
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(0, 0x07, 0x20, true), // FILE_DEVICE_DISK
            NtHidProbeVerdict::Reject
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(0, 0x11, 0, true), // FILE_DEVICE_NAMED_PIPE
            NtHidProbeVerdict::Reject
        );
        assert_eq!(
            eval_nt_hid_device_info_probe(0, 0x15, 0x100, true), // FILE_DEVICE_NULL
            NtHidProbeVerdict::Reject
        );

        // Wine `winebus.sys` PDO names pass `nt_hid_object_name_is_candidate`, non-HID rejected.
        let to_u16 = |s: &str| -> Vec<u16> { s.encode_utf16().collect() };
        assert!(nt_hid_object_name_is_candidate(&to_u16("\\Device\\WINEBUS#0001")));
        assert!(nt_hid_object_name_is_candidate(&to_u16("\\Device\\winebus_hid0")));
        assert!(!nt_hid_object_name_is_candidate(&to_u16("\\Device\\WineDrvAudio")));

        // 3. `GH #76` `sanitize_sys_dxgi_export_addr` prevents Wine self-handle export poisoning!
        const SELF_BASE: usize = 0x0000_7FF7_1000_0000;
        const SELF_SIZE: usize = 0x0040_0000;
        assert_eq!(sanitize_sys_dxgi_export_addr(SELF_BASE + 0x1234, SELF_BASE, SELF_SIZE), 0);
        assert_eq!(sanitize_sys_dxgi_export_addr(0, SELF_BASE, SELF_SIZE), 0);
        assert_eq!(
            sanitize_sys_dxgi_export_addr(0x0000_7FF8_9000_1234, SELF_BASE, SELF_SIZE),
            0x0000_7FF8_9000_1234
        );

        // 4. `GH #70` Pure `vtable_can_enter_frame` recursion-cycle detector:
        let empty = [(0u8, 0usize); MAX_VTABLE_HOOK_DEPTH];
        assert!(vtable_can_enter_frame(&empty, 0, DxgiVtableHookKind::Present as u8, 0x1000));
        assert!(!vtable_can_enter_frame(&empty, 0, DxgiVtableHookKind::Present as u8, 0));
        let mut active = [(0u8, 0usize); MAX_VTABLE_HOOK_DEPTH];
        active[0] = (DxgiVtableHookKind::Present as u8, 0x1000);
        // Exact same `(Present, 0x1000)` rejected on hop #1!
        assert!(!vtable_can_enter_frame(&active, 1, DxgiVtableHookKind::Present as u8, 0x1000));
        // Distinct downstream `Present` wrapper (`0x2000`) or `Present1` (`0x1000`) allowed!
        assert!(vtable_can_enter_frame(&active, 1, DxgiVtableHookKind::Present as u8, 0x2000));
        assert!(vtable_can_enter_frame(&active, 1, DxgiVtableHookKind::Present1 as u8, 0x1000));
        // Hard depth cap (`MAX_VTABLE_HOOK_DEPTH = 6`) always enforced.
        assert!(!vtable_can_enter_frame(
            &active,
            MAX_VTABLE_HOOK_DEPTH,
            DxgiVtableHookKind::Present as u8,
            0x9999
        ));

        // 5. `GH #70` Live end-to-end recursion tests across EVERY DXGI vtable hook:
        //    `Present1`, `ResizeBuffers`, `ResizeBuffers1`, `CreateSwapChain`,
        //    `CreateSwapChainForHwnd`, `ExecuteCommandLists`, plus legitimate `Present -> Present1`
        //    and `ResizeBuffers1 -> ResizeBuffers` wrapper chains AND `CreateDXGIFactory1 -> SYS_CREATE_FACTORY2`!
        let prev_self_sz = DLL_IMAGE_SIZE.swap(0, Ordering::AcqRel);

        // 5a. `CreateDXGIFactory1` inline-hook cycle falls back cleanly to `SYS_CREATE_FACTORY2(0, ...)`!
        static F1_CYCLE_CALLS: AtomicU32 = AtomicU32::new(0);
        static F2_FALLBACK_CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_f1_cycle(
            riid: *const GUID,
            pp: *mut *mut c_void,
        ) -> HRESULT {
            F1_CYCLE_CALLS.fetch_add(1, Ordering::Relaxed);
            unsafe { hook_dxgi_create_factory1(riid, pp) }
        }
        unsafe extern "system" fn mock_f2_ok(
            flags: u32,
            _riid: *const GUID,
            pp: *mut *mut c_void,
        ) -> HRESULT {
            assert_eq!(flags, 0);
            F2_FALLBACK_CALLS.fetch_add(1, Ordering::Relaxed);
            if !pp.is_null() {
                unsafe { *pp = std::ptr::null_mut() };
            }
            HRESULT(0)
        }
        let prev_o1 = ORIG_DXGI_CREATE_FACTORY1.swap(0, Ordering::AcqRel);
        let prev_fn1 = FN_CREATE_FACTORY1.swap(mock_f1_cycle as *const () as usize, Ordering::AcqRel);
        let prev_sys1 = SYS_CREATE_FACTORY1.swap(mock_f1_cycle as *const () as usize, Ordering::AcqRel);
        let prev_sys2 = SYS_CREATE_FACTORY2.swap(mock_f2_ok as *const () as usize, Ordering::AcqRel);
        F1_CYCLE_CALLS.store(0, Ordering::Relaxed);
        F2_FALLBACK_CALLS.store(0, Ordering::Relaxed);
        let mut out_fac: *mut c_void = std::ptr::null_mut();
        let hr_f1 = unsafe { hook_dxgi_create_factory1(&IDXGIFactory4::IID, &mut out_fac) };
        assert_eq!(hr_f1, HRESULT(0), "CreateDXGIFactory1 cycle must recover via SYS_CREATE_FACTORY2(0)");
        assert_eq!(F1_CYCLE_CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(F2_FALLBACK_CALLS.load(Ordering::Relaxed), 1);
        ORIG_DXGI_CREATE_FACTORY1.store(prev_o1, Ordering::Release);
        FN_CREATE_FACTORY1.store(prev_fn1, Ordering::Release);
        SYS_CREATE_FACTORY1.store(prev_sys1, Ordering::Release);
        SYS_CREATE_FACTORY2.store(prev_sys2, Ordering::Release);
        IN_DXGI_FACTORY_DEPTH.with(|d| assert_eq!(d.get(), [0; 3]));

        // 5b. `Present1`, `ResizeBuffers`, `ResizeBuffers1`, `CreateSwapChain`,
        //     `CreateSwapChainForHwnd`, and `ExecuteCommandLists` all break cycles on hop #1!
        static P1_CALLS: AtomicU32 = AtomicU32::new(0);
        static RB_CALLS: AtomicU32 = AtomicU32::new(0);
        static RB1_CALLS: AtomicU32 = AtomicU32::new(0);
        static CSC_CALLS: AtomicU32 = AtomicU32::new(0);
        static CSCH_CALLS: AtomicU32 = AtomicU32::new(0);
        static EXEC_CALLS: AtomicU32 = AtomicU32::new(0);

        unsafe extern "system" fn mock_p1_cycle(
            this: *mut c_void,
            s: u32,
            f: u32,
            p: *const DXGI_PRESENT_PARAMETERS,
        ) -> HRESULT {
            P1_CALLS.fetch_add(1, Ordering::Relaxed);
            unsafe { hooked_present1(this, s, f, p) }
        }
        unsafe extern "system" fn mock_rb_cycle(
            this: *mut c_void,
            bc: u32,
            w: u32,
            h: u32,
            fmt: DXGI_FORMAT,
            fl: u32,
        ) -> HRESULT {
            RB_CALLS.fetch_add(1, Ordering::Relaxed);
            unsafe { hooked_resize_buffers(this, bc, w, h, fmt, fl) }
        }
        unsafe extern "system" fn mock_rb1_to_rb(
            this: *mut c_void,
            bc: u32,
            w: u32,
            h: u32,
            fmt: DXGI_FORMAT,
            fl: u32,
            _nm: *const u32,
            _pq: *const *mut c_void,
        ) -> HRESULT {
            RB1_CALLS.fetch_add(1, Ordering::Relaxed);
            // Legitimate nested ResizeBuffers1 -> ResizeBuffers followed by ResizeBuffers cycle!
            let _ = unsafe { hooked_resize_buffers(this, bc, w, h, fmt, fl) };
            // And also attempt direct ResizeBuffers1 self-recursion -> must break on hop #1!
            unsafe { hooked_resize_buffers1(this, bc, w, h, fmt, fl, std::ptr::null(), std::ptr::null()) }
        }
        unsafe extern "system" fn mock_csc_cycle(
            this: *mut c_void,
            dev: *mut c_void,
            desc: *mut DXGI_SWAP_CHAIN_DESC,
            pp: *mut *mut c_void,
        ) -> HRESULT {
            CSC_CALLS.fetch_add(1, Ordering::Relaxed);
            unsafe { hooked_create_swapchain(this, dev, desc, pp) }
        }
        unsafe extern "system" fn mock_csch_cycle(
            this: *mut c_void,
            dev: *mut c_void,
            hwnd: HWND,
            desc: *const DXGI_SWAP_CHAIN_DESC1,
            fs: *const c_void,
            res: *mut c_void,
            pp: *mut *mut c_void,
        ) -> HRESULT {
            CSCH_CALLS.fetch_add(1, Ordering::Relaxed);
            unsafe { hooked_create_swapchain_for_hwnd(this, dev, hwnd, desc, fs, res, pp) }
        }
        unsafe extern "system" fn mock_exec_cycle(
            this: *mut c_void,
            n: u32,
            lists: *const *mut c_void,
        ) {
            EXEC_CALLS.fetch_add(1, Ordering::Relaxed);
            unsafe { hooked_execute_command_lists(this, n, lists) };
        }

        let mut vt_arr = [0usize; 40];
        let vt_key = vt_arr.as_mut_ptr() as usize;
        let mut fake_obj: usize = vt_key;
        let obj_ptr = (&mut fake_obj as *mut usize).cast::<c_void>();
        {
            let mut h = vtable_hooks().lock().unwrap();
            h.sc_present1.insert(vt_key, mock_p1_cycle as *const () as usize);
            h.sc_resize.insert(vt_key, mock_rb_cycle as *const () as usize);
            h.sc_resize1.insert(vt_key, mock_rb1_to_rb as *const () as usize);
            h.factory_create_sc.insert(vt_key, mock_csc_cycle as *const () as usize);
            h.factory_create_sc_hwnd.insert(vt_key, mock_csch_cycle as *const () as usize);
        }
        P1_CALLS.store(0, Ordering::Relaxed);
        RB_CALLS.store(0, Ordering::Relaxed);
        RB1_CALLS.store(0, Ordering::Relaxed);
        CSC_CALLS.store(0, Ordering::Relaxed);
        CSCH_CALLS.store(0, Ordering::Relaxed);
        EXEC_CALLS.store(0, Ordering::Relaxed);

        let hr_p1 = unsafe { hooked_present1(obj_ptr, 0, DXGI_PRESENT_TEST_FLAG, std::ptr::null()) };
        assert_eq!(hr_p1, HRESULT(0));
        assert_eq!(P1_CALLS.load(Ordering::Relaxed), 1);

        let hr_rb1 = unsafe {
            hooked_resize_buffers1(
                obj_ptr,
                2,
                1920,
                1080,
                DXGI_FORMAT_R8G8B8A8_UNORM,
                0,
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        assert_eq!(hr_rb1, HRESULT(-2147467259i32));
        assert_eq!(RB1_CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(RB_CALLS.load(Ordering::Relaxed), 1, "nested ResizeBuffers1 -> ResizeBuffers allowed once, cycle blocked on hop #1");
        IN_RESIZE.with(|c| assert!(!c.get(), "IN_RESIZE must unwind to false"));

        let mut sc_out: *mut c_void = std::ptr::null_mut();
        let hr_csc = unsafe {
            hooked_create_swapchain(obj_ptr, std::ptr::null_mut(), std::ptr::null_mut(), &mut sc_out)
        };
        assert_eq!(hr_csc, HRESULT(-2147467259i32));
        assert_eq!(CSC_CALLS.load(Ordering::Relaxed), 1);

        let hr_csch = unsafe {
            hooked_create_swapchain_for_hwnd(
                obj_ptr,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                &mut sc_out,
            )
        };
        assert_eq!(hr_csch, HRESULT(-2147467259i32));
        assert_eq!(CSCH_CALLS.load(Ordering::Relaxed), 1);
        IN_CREATE_SC.with(|c| assert!(!c.get(), "IN_CREATE_SC must unwind to false"));

        let prev_exec_orig = LATE_EXEC_ORIG.swap(mock_exec_cycle as *const () as usize, Ordering::AcqRel);
        unsafe { hooked_execute_command_lists(obj_ptr, 0, std::ptr::null()) };
        LATE_EXEC_ORIG.store(prev_exec_orig, Ordering::Release);
        assert_eq!(EXEC_CALLS.load(Ordering::Relaxed), 1);

        // 5c. Legitimate multi-layer wrapper (`Present` on vtA -> `Present1` on vtB) executes cleanly!
        static WRAP_OUTER_CALLS: AtomicU32 = AtomicU32::new(0);
        static WRAP_INNER_CALLS: AtomicU32 = AtomicU32::new(0);
        static WRAP_INNER_SC_PTR: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "system" fn mock_outer_present(
            _this: *mut c_void,
            s: u32,
            f: u32,
        ) -> HRESULT {
            WRAP_OUTER_CALLS.fetch_add(1, Ordering::Relaxed);
            let inner = WRAP_INNER_SC_PTR.load(Ordering::Acquire) as *mut c_void;
            unsafe { hooked_present1(inner, s, f, std::ptr::null()) }
        }
        unsafe extern "system" fn mock_inner_present1(
            _this: *mut c_void,
            _s: u32,
            _f: u32,
            _p: *const DXGI_PRESENT_PARAMETERS,
        ) -> HRESULT {
            WRAP_INNER_CALLS.fetch_add(1, Ordering::Relaxed);
            HRESULT(0)
        }
        let mut vt_outer = [0usize; 16];
        let mut vt_inner = [0usize; 24];
        let mut obj_outer = vt_outer.as_mut_ptr() as usize;
        let mut obj_inner = vt_inner.as_mut_ptr() as usize;
        WRAP_INNER_SC_PTR.store((&mut obj_inner as *mut usize) as usize, Ordering::Release);
        {
            let mut h = vtable_hooks().lock().unwrap();
            h.sc_present.insert(vt_outer.as_mut_ptr() as usize, mock_outer_present as *const () as usize);
            h.sc_present1.insert(vt_inner.as_mut_ptr() as usize, mock_inner_present1 as *const () as usize);
        }
        WRAP_OUTER_CALLS.store(0, Ordering::Relaxed);
        WRAP_INNER_CALLS.store(0, Ordering::Relaxed);
        let hr_chain = unsafe {
            hooked_present(
                (&mut obj_outer as *mut usize).cast(),
                0,
                DXGI_PRESENT_TEST_FLAG,
            )
        };
        assert_eq!(hr_chain, HRESULT(0));
        assert_eq!(WRAP_OUTER_CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(WRAP_INNER_CALLS.load(Ordering::Relaxed), 1);

        // Cleanup vtable map & verify zero TLS leakage!
        {
            let mut h = vtable_hooks().lock().unwrap();
            h.sc_present.remove(&(vt_outer.as_mut_ptr() as usize));
            h.sc_present1.remove(&(vt_inner.as_mut_ptr() as usize));
            h.sc_present1.remove(&vt_key);
            h.sc_resize.remove(&vt_key);
            h.sc_resize1.remove(&vt_key);
            h.factory_create_sc.remove(&vt_key);
            h.factory_create_sc_hwnd.remove(&vt_key);
        }
        DLL_IMAGE_SIZE.store(prev_self_sz, Ordering::Release);
        VTABLE_HOOK_DEPTH.with(|d| assert_eq!(d.get(), 0));
        VTABLE_ACTIVE_FRAMES
            .with(|f| assert_eq!(f.get(), [VtableActiveFrame::EMPTY; MAX_VTABLE_HOOK_DEPTH]));
    }

    #[test]
    fn v400_gh77_suppress_lb_closed_menu_xinput_sdl_and_sony_hid() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("test_v400_gh77_lb_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create test temp dir");
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));

        let prev_block = karma_dx12::block_all_game_input_while_open();
        karma_dx12::set_block_all_game_input_while_open(false);
        // Ensure menu starts closed and LB suppression starts OFF.
        if karma_dx12::is_open() {
            let _ = test_press_open_combo();
            let _ = karma_dx12::feed_gamepad_buttons(0, true);
        }
        assert!(!karma_dx12::is_open());
        karma_proxy_set_suppress_lb(false);
        assert!(!karma_proxy_get_suppress_lb());
        assert!(!should_suppress_lb_for_game());
        clear_all_swallowed_input_bitmaps();
        reset_host_xinput_backoff();

        // 1. Exported lock-free getter/setter toggles cleanly and is gated on `!is_open()`.
        karma_proxy_set_suppress_lb(true);
        assert!(karma_proxy_get_suppress_lb());
        assert!(should_suppress_lb_for_game());

        // 2. XInput (`hook_xinput_get_state_1_4`): masks ONLY `LB` (`0x0100`) when closed,
        //    leaving `RB` (`0x0200`), `A` (`0x1000`), triggers, and sticks untouched!
        static MOCK_XI_BTNS: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
        unsafe extern "system" fn mock_xi_gh77(_slot: u32, out: *mut XInputState) -> u32 {
            unsafe {
                (*out) = XInputState {
                    dw_packet_number: 77,
                    gamepad: XInputGamepad {
                        w_buttons: MOCK_XI_BTNS.load(Ordering::Relaxed),
                        b_left_trigger: 200,
                        b_right_trigger: 240,
                        s_thumb_lx: 12000,
                        s_thumb_ly: -8000,
                        s_thumb_rx: 4000,
                        s_thumb_ry: -6000,
                    },
                };
            }
            0
        }
        let prev_xi = ORIG_XINPUT_1_4.swap(mock_xi_gh77 as *const () as usize, Ordering::AcqRel);
        const XI_LB: u16 = 0x0100;
        const XI_RB: u16 = 0x0200;
        const XI_A: u16 = 0x1000;
        MOCK_XI_BTNS.store(XI_LB | XI_RB | XI_A, Ordering::Relaxed);
        let mut xst = unsafe { std::mem::zeroed::<XInputState>() };
        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(
            xst.gamepad.w_buttons,
            XI_RB | XI_A,
            "XInput must mask ONLY LB (0x0100) while closed + suppress_lb=true"
        );
        assert_eq!(xst.gamepad.b_left_trigger, 200);
        assert_eq!(xst.gamepad.b_right_trigger, 240);
        assert_eq!(xst.gamepad.s_thumb_lx, 12000);
        assert_eq!(xst.gamepad.s_thumb_ly, -8000);
        assert_eq!(xst.gamepad.s_thumb_rx, 4000);
        assert_eq!(xst.gamepad.s_thumb_ry, -6000);

        // 3. SDL3 polling (`hook_sdl3_get_gamepad_button`) + SDL3/SDL2 event queues (`PollEvent` / `PeepEvents`):
        //    - Masks ONLY button `9` (`LB`) while closed, preserving `RB` (`10`) & `A` (`0`).
        //    - Still feeds unmasked `LB` into `SDL_PAD_MASKS` / `note_host_sdl_gamepad_button`!
        //    - Swallows paired `LB` DOWN + `LB` UP cleanly even if `suppress_lb` turns OFF before `LB` is released!
        static MOCK_SDL_MASK_GH77: AtomicU32 = AtomicU32::new(0);
        static MOCK_SDL3_Q_GH77: Mutex<Vec<[u8; SDL3_EVENT_STRIDE]>> = Mutex::new(Vec::new());
        static MOCK_SDL2_Q_GH77: Mutex<Vec<[u8; SDL2_EVENT_STRIDE]>> = Mutex::new(Vec::new());
        unsafe extern "C" fn mock_sdl_btn_gh77(_pad: *mut c_void, btn: i32) -> u8 {
            if (0..32).contains(&btn)
                && (MOCK_SDL_MASK_GH77.load(Ordering::Relaxed) & (1u32 << (btn as u32))) != 0
            {
                1
            } else {
                0
            }
        }
        unsafe extern "C" fn mock_sdl3_poll_gh77(ev: *mut c_void) -> i32 {
            let mut q = MOCK_SDL3_Q_GH77.lock().unwrap();
            if q.is_empty() {
                return 0;
            }
            let item = q.remove(0);
            unsafe {
                std::ptr::copy_nonoverlapping(item.as_ptr(), ev as *mut u8, SDL3_EVENT_STRIDE);
            }
            1
        }
        unsafe extern "C" fn mock_sdl2_peep_gh77(
            evs: *mut c_void,
            n: i32,
            action: i32,
            _min_t: u32,
            _max_t: u32,
        ) -> i32 {
            if action != SDL_GETEVENT || n <= 0 {
                return 0;
            }
            let mut q = MOCK_SDL2_Q_GH77.lock().unwrap();
            let take = (n as usize).min(q.len());
            for i in 0..take {
                let item = q.remove(0);
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        item.as_ptr(),
                        (evs as *mut u8).add(i * SDL2_EVENT_STRIDE),
                        SDL2_EVENT_STRIDE,
                    );
                }
            }
            take as i32
        }
        let make_sdl3_pad = |ev_type: u32, btn: u8| -> [u8; SDL3_EVENT_STRIDE] {
            let mut b = [0u8; SDL3_EVENT_STRIDE];
            b[0..4].copy_from_slice(&ev_type.to_le_bytes());
            b[20] = btn;
            b
        };
        let make_sdl2_pad = |ev_type: u32, btn: u8| -> [u8; SDL2_EVENT_STRIDE] {
            let mut b = [0u8; SDL2_EVENT_STRIDE];
            b[0..4].copy_from_slice(&ev_type.to_le_bytes());
            b[12] = btn;
            b
        };

        let prev_sdl_btn = ORIG_SDL3_GET_GAMEPAD_BUTTON
            .swap(mock_sdl_btn_gh77 as *const () as usize, Ordering::AcqRel);
        let prev_sdl3_poll = ORIG_SDL3_POLL_EVENT
            .swap(mock_sdl3_poll_gh77 as *const () as usize, Ordering::AcqRel);
        let prev_sdl2_peep = ORIG_SDL2_PEEP_EVENTS
            .swap(mock_sdl2_peep_gh77 as *const () as usize, Ordering::AcqRel);
        for h in &SDL_PAD_HANDLES {
            h.store(0, Ordering::Release);
        }
        for m in &SDL_PAD_MASKS {
            m.store(0, Ordering::Relaxed);
        }
        let fake_pad = 0x0000_7FF7_CAFE_0077usize as *mut c_void;
        MOCK_SDL_MASK_GH77.store((1 << 0) | (1 << 9) | (1 << 10), Ordering::Relaxed);
        assert_eq!(
            unsafe { hook_sdl3_get_gamepad_button(fake_pad, 9) },
            0,
            "SDL3 polling must mask LB (9) while closed + suppress_lb=true"
        );
        // Verify unmasked LB (bit 9) WAS captured in proxy's handle mask before suppression!
        let mut merged_sdl_mask = 0u32;
        for m in &SDL_PAD_MASKS {
            merged_sdl_mask |= m.load(Ordering::Relaxed);
        }
        assert_ne!(
            merged_sdl_mask & (1 << 9),
            0,
            "KARMA snooped SDL gamepad mask must still receive unmasked LB"
        );
        assert_eq!(
            unsafe { hook_sdl3_get_gamepad_button(fake_pad, 10) },
            1,
            "SDL3 polling must leave RB (10) untouched"
        );
        assert_eq!(
            unsafe { hook_sdl3_get_gamepad_button(fake_pad, 0) },
            1,
            "SDL3 polling must leave A (0) untouched"
        );

        // SDL3 PollEvent: swallows LB (9) DOWN while delivering RB (10) DOWN + A (0) DOWN,
        // and STILL swallows matching LB (9) UP even after `suppress_lb` turns OFF!
        {
            let mut q = MOCK_SDL3_Q_GH77.lock().unwrap();
            q.clear();
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_DOWN, 9));  // swallow + mark bit 9
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_DOWN, 10)); // deliver RB
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_DOWN, 0));  // deliver A
        }
        let mut ev3 = [0u8; SDL3_EVENT_STRIDE];
        assert_eq!(unsafe { hook_sdl3_poll_event(ev3.as_mut_ptr().cast()) }, 1);
        assert_eq!(ev3[20], 10, "RB DOWN must pass through SDL3 PollEvent");
        assert_eq!(unsafe { hook_sdl3_poll_event(ev3.as_mut_ptr().cast()) }, 1);
        assert_eq!(ev3[20], 0, "A DOWN must pass through SDL3 PollEvent");
        assert_ne!(
            SDL_SWALLOWED_PAD_BTNS.load(Ordering::Relaxed) & (1 << 9),
            0,
            "swallowed LB DOWN must mark SDL_SWALLOWED_PAD_BTNS bit 9"
        );
        // Simulate Shift Mode turning OFF before the user lifts LB: matching LB UP must still be swallowed!
        karma_proxy_set_suppress_lb(false);
        {
            let mut q = MOCK_SDL3_Q_GH77.lock().unwrap();
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_UP, 9));    // paired UP -> swallow
            q.push(make_sdl3_pad(SDL3_EVENT_GAMEPAD_BUTTON_DOWN, 9));  // fresh press with suppress=false -> deliver!
        }
        assert_eq!(unsafe { hook_sdl3_poll_event(ev3.as_mut_ptr().cast()) }, 1);
        assert_eq!(
            u32::from_le_bytes(ev3[0..4].try_into().unwrap()),
            SDL3_EVENT_GAMEPAD_BUTTON_DOWN
        );
        assert_eq!(ev3[20], 9, "fresh LB DOWN after suppress_lb=false must reach game");
        assert_eq!(SDL_SWALLOWED_PAD_BTNS.load(Ordering::Relaxed) & (1 << 9), 0);

        // SDL2 PeepEvents (`SDL_GETEVENT`) compacts out LB (9) while keeping RB (10)!
        karma_proxy_set_suppress_lb(true);
        {
            let mut q2 = MOCK_SDL2_Q_GH77.lock().unwrap();
            q2.clear();
            q2.push(make_sdl2_pad(SDL2_EVENT_CONTROLLER_BUTTON_DOWN, 9));
            q2.push(make_sdl2_pad(SDL2_EVENT_CONTROLLER_BUTTON_DOWN, 10));
            q2.push(make_sdl2_pad(SDL2_EVENT_CONTROLLER_BUTTON_UP, 9));
        }
        let mut batch2 = [[0u8; SDL2_EVENT_STRIDE]; 3];
        let kept2 =
            unsafe { hook_sdl2_peep_events(batch2.as_mut_ptr().cast(), 3, SDL_GETEVENT, 0, u32::MAX) };
        assert_eq!(kept2, 1);
        assert_eq!(batch2[0][12], 10);

        // 4. Sony DualSense (USB `0x01` + BT `0x31` 78B CRC) & DualShock 4 (USB `0x01` + BT `0x11` 78B CRC):
        //    Masks ONLY `L1` (`b1 & 0x01`), preserves `R1` (`0x02`), face buttons, sticks, triggers,
        //    feeds unmasked RawHID state to KARMA, AND recomputes valid BT IEEE CRC-32!
        let mut ds_usb = [0u8; 64];
        ds_usb[0] = 0x01;
        ds_usb[1] = 200; // LX
        ds_usb[2] = 64;  // LY
        ds_usb[3] = 255; // RX (+1.0)
        ds_usb[4] = 128; // RY (0.0)
        ds_usb[5] = 180; // LT
        ds_usb[6] = 220; // RT
        ds_usb[8] = 0x20 | 0x10 | 0x08; // Cross + Square + Neutral hat
        ds_usb[9] = 0x01 | 0x02; // L1 + R1
        ds_usb[12] = 0x55; // non-zero tail => USB 0x01 layout
        assert_ne!(
            parse_sony_hid_report(SonyHidKind::DualSense, &ds_usb)
                .expect("parse ds_usb pre")
                .mask
                & 0x0400,
            0
        );
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut ds_usb);
        assert_eq!(ds_usb[9], 0x02, "DualSense USB must clear ONLY L1 (0x01), keeping R1 (0x02)");
        assert_eq!(ds_usb[8], 0x38, "DualSense USB face buttons & hat must stay untouched");
        assert_eq!((ds_usb[5], ds_usb[6]), (180, 220), "DualSense USB triggers untouched");
        assert!(
            karma_dx12::raw_hid_right_stick().0 > 0.9,
            "KARMA RawHID snooper must still ingest unmasked report before L1 masking"
        );

        let mut ds_bt = [0u8; 78];
        ds_bt[0] = 0x31;
        ds_bt[1] = 0x01;
        ds_bt[2] = 128;
        ds_bt[3] = 128;
        ds_bt[4] = 128;
        ds_bt[5] = 128;
        ds_bt[6] = 90;
        ds_bt[7] = 190;
        ds_bt[9] = 0x20 | 0x08; // Cross + Neutral hat
        ds_bt[10] = 0x01 | 0x02; // L1 + R1
        let orig_ds_crc = sony_bt_hid_crc32(&ds_bt[..74]);
        ds_bt[74..78].copy_from_slice(&orig_ds_crc.to_le_bytes());
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut ds_bt);
        assert_eq!(ds_bt[10], 0x02, "DualSense BT 0x31 must clear ONLY L1");
        let new_ds_crc = u32::from_le_bytes(ds_bt[74..78].try_into().unwrap());
        assert_eq!(new_ds_crc, sony_bt_hid_crc32(&ds_bt[..74]), "DualSense BT CRC-32 must be recomputed");
        assert_ne!(new_ds_crc, orig_ds_crc);

        let mut ds4_usb = [0u8; 64];
        ds4_usb[0] = 0x01;
        ds4_usb[1] = 128;
        ds4_usb[2] = 128;
        ds4_usb[3] = 128;
        ds4_usb[4] = 128;
        ds4_usb[5] = 0x20 | 0x08; // Cross + Neutral hat
        ds4_usb[6] = 0x01 | 0x02; // L1 + R1
        ds4_usb[7] = 0xFC; // DS4 6-bit packet counter
        ds4_usb[8] = 100;
        ds4_usb[9] = 200;
        filter_sony_hid_report_in_place(SonyHidKind::DualShock4, &mut ds4_usb);
        assert_eq!(ds4_usb[6], 0x02, "DS4 USB must clear ONLY L1");
        assert_eq!(ds4_usb[7], 0xFC, "DS4 packet counter must stay untouched");

        let mut ds4_bt = [0u8; 78];
        ds4_bt[0] = 0x11;
        ds4_bt[1] = 0xC0;
        ds4_bt[3] = 128;
        ds4_bt[4] = 128;
        ds4_bt[5] = 128;
        ds4_bt[6] = 128;
        ds4_bt[7] = 0x20 | 0x08;
        ds4_bt[8] = 0x01 | 0x02; // L1 + R1
        ds4_bt[9] = 0xA4;
        let orig_ds4_crc = sony_bt_hid_crc32(&ds4_bt[..74]);
        ds4_bt[74..78].copy_from_slice(&orig_ds4_crc.to_le_bytes());
        filter_sony_hid_report_in_place(SonyHidKind::DualShock4, &mut ds4_bt);
        assert_eq!(ds4_bt[8], 0x02, "DS4 BT 0x11 must clear ONLY L1");
        let new_ds4_crc = u32::from_le_bytes(ds4_bt[74..78].try_into().unwrap());
        assert_eq!(new_ds4_crc, sony_bt_hid_crc32(&ds4_bt[..74]), "DS4 BT CRC-32 must be recomputed");
        assert_ne!(new_ds4_crc, orig_ds4_crc);

        // 5. PlayStation `hook_hidp_get_usages` (`UsagePage 0x09`): strips ONLY Usage `5` (`L1`) while closed!
        unsafe extern "system" fn mock_hidp_usages_gh77(
            _rt: u32,
            _up: u16,
            _lc: u16,
            list: *mut u16,
            len: *mut u32,
            _ppd: *mut c_void,
            _rep: *mut u8,
            _rlen: u32,
        ) -> i32 {
            let btns = [1u16, 2, 5, 6]; // Square, Cross, L1, R1
            unsafe {
                std::ptr::copy_nonoverlapping(btns.as_ptr(), list, btns.len());
                *len = btns.len() as u32;
            }
            HIDP_STATUS_SUCCESS
        }
        let prev_hidp = ORIG_HIDP_GET_USAGES
            .swap(mock_hidp_usages_gh77 as *const () as usize, Ordering::AcqRel);
        let prev_pad_kind = karma_dx12::menu::BRIDGE
            .pad_kind
            .swap(karma_dx12::PAD_KIND_PLAYSTATION, Ordering::AcqRel);
        let mut usages = [0u16; 8];
        let mut ulen = 8u32;
        assert_eq!(
            unsafe {
                hook_hidp_get_usages(
                    HIDP_INPUT_REPORT,
                    HID_USAGE_PAGE_BUTTON,
                    0,
                    usages.as_mut_ptr(),
                    &mut ulen,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(&usages[..ulen as usize], &[1, 2, 6], "HidP_GetUsages must strip ONLY L1 (5)");

        // 6. Menu OPEN + `suppress_lb == true`: closed-menu LB suppression MUST stand down!
        assert!(test_press_open_combo());
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(karma_dx12::is_open());
        assert!(!should_suppress_lb_for_game());

        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_ne!(
            xst.gamepad.w_buttons & XI_LB,
            0,
            "XInput LB must NOT be masked by suppress_lb while menu is open"
        );
        assert_eq!(
            unsafe { hook_sdl3_get_gamepad_button(fake_pad, 9) },
            1,
            "SDL3 LB must NOT be masked by suppress_lb while menu is open"
        );
        let mut ds_open = [0u8; 64];
        ds_open[0] = 0x01;
        ds_open[8] = 0x20 | 0x08;
        ds_open[9] = 0x01 | 0x02;
        ds_open[12] = 0x55;
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut ds_open);
        assert_eq!(
            ds_open[9],
            0x01 | 0x02,
            "DualSense L1 must stay untouched while menu is open"
        );

        // Close menu & turn `suppress_lb` OFF -> LB/L1 passes straight through everywhere!
        assert!(!test_press_open_combo());
        let _ = karma_dx12::feed_gamepad_buttons(0, true);
        assert!(!karma_dx12::is_open());
        karma_proxy_set_suppress_lb(false);
        assert!(!karma_proxy_get_suppress_lb());

        assert_eq!(unsafe { hook_xinput_get_state_1_4(0, &mut xst) }, 0);
        assert_eq!(xst.gamepad.w_buttons, XI_LB | XI_RB | XI_A);
        assert_eq!(unsafe { hook_sdl3_get_gamepad_button(fake_pad, 9) }, 1);
        let mut ds_off = [0u8; 64];
        ds_off[0] = 0x01;
        ds_off[8] = 0x20 | 0x08;
        ds_off[9] = 0x01 | 0x02;
        ds_off[12] = 0x55;
        filter_sony_hid_report_in_place(SonyHidKind::DualSense, &mut ds_off);
        assert_eq!(ds_off[9], 0x01 | 0x02);
        ulen = 8;
        assert_eq!(
            unsafe {
                hook_hidp_get_usages(
                    HIDP_INPUT_REPORT,
                    HID_USAGE_PAGE_BUTTON,
                    0,
                    usages.as_mut_ptr(),
                    &mut ulen,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            },
            HIDP_STATUS_SUCCESS
        );
        assert_eq!(&usages[..ulen as usize], &[1, 2, 5, 6]);

        // Cleanup all global state & temp dir.
        karma_proxy_set_suppress_lb(false);
        karma_dx12::menu::BRIDGE
            .pad_kind
            .store(prev_pad_kind, Ordering::Release);
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        ORIG_XINPUT_1_4.store(prev_xi, Ordering::Release);
        ORIG_SDL3_GET_GAMEPAD_BUTTON.store(prev_sdl_btn, Ordering::Release);
        ORIG_SDL3_POLL_EVENT.store(prev_sdl3_poll, Ordering::Release);
        ORIG_SDL2_PEEP_EVENTS.store(prev_sdl2_peep, Ordering::Release);
        ORIG_HIDP_GET_USAGES.store(prev_hidp, Ordering::Release);
        for h in &SDL_PAD_HANDLES {
            h.store(0, Ordering::Release);
        }
        for m in &SDL_PAD_MASKS {
            m.store(0, Ordering::Relaxed);
        }
        clear_all_swallowed_input_bitmaps();
        reset_host_xinput_backoff();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v401_version_dll_proxy_exports_role_and_optiscaler_coexistence() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // 1. `ProxyLoadRole::VersionProxy` & `mode=version-proxy` classification across all load orders:
        //    - Renamed to `version.dll` (case-insensitive) BEFORE `dxgi.dll` loads -> `VersionProxy`.
        //    - Renamed to `version.dll` ALONGSIDE third-party `dxgi.dll` (OptiScaler / ReShade / DLSS5) -> `VersionProxy`.
        //    - Renamed to `version.dll` when another KARMA copy is already active -> `DuplicateProxy`.
        //    - Primary `dxgi.dll`, `mods\KARMADX12.dll`, and downstream `dxgi-original.dll` / `plugins\dxgi.dll` unchanged!
        const SELF_BASE: usize = 0x0000_7FF7_1000_0000;
        const THIRD_PARTY_DXGI: usize = 0x0000_7FF7_2000_0000;
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, 0, Some("version.dll"), Some("bin"), false),
            ProxyLoadRole::VersionProxy
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, THIRD_PARTY_DXGI, Some("VERSION.DLL"), Some("bin"), false),
            ProxyLoadRole::VersionProxy
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, THIRD_PARTY_DXGI, Some("version.dll"), Some("bin"), true),
            ProxyLoadRole::DuplicateProxy
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, SELF_BASE, Some("dxgi.dll"), Some("bin"), false),
            ProxyLoadRole::PrimaryDxgi
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, THIRD_PARTY_DXGI, Some("KARMADX12.dll"), Some("mods"), false),
            ProxyLoadRole::NonPrimaryDxgi
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, THIRD_PARTY_DXGI, Some("dxgi-original.dll"), Some("bin"), false),
            ProxyLoadRole::ChainedDownstreamDxgi
        );
        assert_eq!(
            classify_proxy_load_role_ex(SELF_BASE, THIRD_PARTY_DXGI, Some("dxgi.dll"), Some("plugins"), false),
            ProxyLoadRole::ChainedDownstreamDxgi
        );

        assert_eq!(proxy_load_mode_label(true, true, false), "version-proxy");
        assert_eq!(proxy_load_mode_label(false, true, false), "iat-hook");
        assert_eq!(proxy_load_mode_label(false, false, true), "downstream-chain");
        assert_eq!(proxy_load_mode_label(false, false, false), "primary");

        // 2. Single-role `proxy-version` / `proxy-dxgi` / `proxy-asi` separation: KARMA's own
        //    filenames never match OptiScaler detection, while `OptiScaler.dll` / `.asi` do.
        assert!(!filename_contains_optiscaler("dxgi.dll"));
        assert!(!filename_contains_optiscaler("version.dll"));
        assert!(!filename_contains_optiscaler("KARMADX12.dll"));
        assert!(filename_contains_optiscaler("OptiScaler.dll"));

        // 3 & 4. Dedicated `proxy-version` build resolves ALL 17 genuine `System32\version.dll`
        //        exports strictly outside our own module, preserves `GetLastError()`, and
        //        executes live end-to-end Win32 calls through all naked trampolines.
        #[cfg(feature = "proxy-version")]
        {
            unsafe { SetLastError(0x401A) };
            init_real_version_exports();
            assert_eq!(
                unsafe { GetLastError() },
                0x401A,
                "init_real_version_exports must preserve GetLastError()"
            );
            let sys_ver_h = REAL_VERSION.load(Ordering::Acquire) as *mut c_void;
            assert!(!sys_ver_h.is_null(), "System32\\version.dll handle must be resolved");

            let all_17: [(&[u8], &AtomicUsize, usize); 17] = [
                (b"GetFileVersionInfoA\0", &VER_GET_FILE_VERSION_INFO_A, GetFileVersionInfoA as *const () as usize),
                (b"GetFileVersionInfoW\0", &VER_GET_FILE_VERSION_INFO_W, GetFileVersionInfoW as *const () as usize),
                (b"GetFileVersionInfoExA\0", &VER_GET_FILE_VERSION_INFO_EX_A, GetFileVersionInfoExA as *const () as usize),
                (b"GetFileVersionInfoExW\0", &VER_GET_FILE_VERSION_INFO_EX_W, GetFileVersionInfoExW as *const () as usize),
                (b"GetFileVersionInfoSizeA\0", &VER_GET_FILE_VERSION_INFO_SIZE_A, GetFileVersionInfoSizeA as *const () as usize),
                (b"GetFileVersionInfoSizeW\0", &VER_GET_FILE_VERSION_INFO_SIZE_W, GetFileVersionInfoSizeW as *const () as usize),
                (b"GetFileVersionInfoSizeExA\0", &VER_GET_FILE_VERSION_INFO_SIZE_EX_A, GetFileVersionInfoSizeExA as *const () as usize),
                (b"GetFileVersionInfoSizeExW\0", &VER_GET_FILE_VERSION_INFO_SIZE_EX_W, GetFileVersionInfoSizeExW as *const () as usize),
                (b"GetFileVersionInfoByHandle\0", &VER_GET_FILE_VERSION_INFO_BY_HANDLE, GetFileVersionInfoByHandle as *const () as usize),
                (b"VerFindFileA\0", &VER_FIND_FILE_A, VerFindFileA as *const () as usize),
                (b"VerFindFileW\0", &VER_FIND_FILE_W, VerFindFileW as *const () as usize),
                (b"VerInstallFileA\0", &VER_INSTALL_FILE_A, VerInstallFileA as *const () as usize),
                (b"VerInstallFileW\0", &VER_INSTALL_FILE_W, VerInstallFileW as *const () as usize),
                (b"VerLanguageNameA\0", &VER_LANGUAGE_NAME_A, VerLanguageNameA as *const () as usize),
                (b"VerLanguageNameW\0", &VER_LANGUAGE_NAME_W, VerLanguageNameW as *const () as usize),
                (b"VerQueryValueA\0", &VER_QUERY_VALUE_A, VerQueryValueA as *const () as usize),
                (b"VerQueryValueW\0", &VER_QUERY_VALUE_W, VerQueryValueW as *const () as usize),
            ];
            for (name, slot, trampoline_addr) in all_17 {
                let expected = unsafe { GetProcAddress(sys_ver_h, name.as_ptr()).map_or(0, |f| f as usize) };
                let cached = slot.load(Ordering::Acquire);
                let label = std::str::from_utf8(&name[..name.len() - 1]).unwrap();
                assert_ne!(expected, 0, "System32\\version.dll must export {label}");
                assert_eq!(cached, expected, "cached slot for {label} must match System32\\version.dll");
                assert_ne!(trampoline_addr, expected, "trampoline for {label} must be distinct from System32 target");
            }

            #[repr(C)]
            struct VsFixedFileInfo {
                dw_signature: u32,
                dw_struc_version: u32,
                dw_file_version_ms: u32,
                dw_file_version_ls: u32,
                dw_product_version_ms: u32,
                dw_product_version_ls: u32,
                dw_file_flags_mask: u32,
                dw_file_flags: u32,
                dw_file_os: u32,
                dw_file_type: u32,
                dw_file_subtype: u32,
                dw_file_date_ms: u32,
                dw_file_date_ls: u32,
            }
            const VS_FFI_SIGNATURE: u32 = 0xFEEF_04BD;
            const FILE_VER_GET_LOCALISED: u32 = 0x01;

            type GetVerSizeWFn = unsafe extern "system" fn(*const u16, *mut u32) -> u32;
            type GetVerInfoWFn = unsafe extern "system" fn(*const u16, u32, u32, *mut c_void) -> i32;
            type GetVerSizeExWFn = unsafe extern "system" fn(u32, *const u16, *mut u32) -> u32;
            type GetVerInfoExWFn = unsafe extern "system" fn(u32, *const u16, u32, u32, *mut c_void) -> i32;
            type VerQueryValueWFn = unsafe extern "system" fn(*const c_void, *const u16, *mut *mut c_void, *mut u32) -> i32;
            type GetVerSizeAFn = unsafe extern "system" fn(*const u8, *mut u32) -> u32;
            type GetVerInfoAFn = unsafe extern "system" fn(*const u8, u32, u32, *mut c_void) -> i32;
            type GetVerSizeExAFn = unsafe extern "system" fn(u32, *const u8, *mut u32) -> u32;
            type GetVerInfoExAFn = unsafe extern "system" fn(u32, *const u8, u32, u32, *mut c_void) -> i32;
            type VerQueryValueAFn = unsafe extern "system" fn(*const c_void, *const u8, *mut *mut c_void, *mut u32) -> i32;
            type VerLangNameWFn = unsafe extern "system" fn(u32, *mut u16, u32) -> u32;
            type VerLangNameAFn = unsafe extern "system" fn(u32, *mut u8, u32) -> u32;
            type VerFindFileWFn = unsafe extern "system" fn(
                u32, *const u16, *const u16, *const u16, *mut u16, *mut u32, *mut u16, *mut u32,
            ) -> u32;
            type VerFindFileAFn = unsafe extern "system" fn(
                u32, *const u8, *const u8, *const u8, *mut u8, *mut u32, *mut u8, *mut u32,
            ) -> u32;

            let f_size_w: GetVerSizeWFn = unsafe { std::mem::transmute(GetFileVersionInfoSizeW as *const ()) };
            let f_info_w: GetVerInfoWFn = unsafe { std::mem::transmute(GetFileVersionInfoW as *const ()) };
            let f_size_ex_w: GetVerSizeExWFn = unsafe { std::mem::transmute(GetFileVersionInfoSizeExW as *const ()) };
            let f_info_ex_w: GetVerInfoExWFn = unsafe { std::mem::transmute(GetFileVersionInfoExW as *const ()) };
            let f_query_w: VerQueryValueWFn = unsafe { std::mem::transmute(VerQueryValueW as *const ()) };
            let f_size_a: GetVerSizeAFn = unsafe { std::mem::transmute(GetFileVersionInfoSizeA as *const ()) };
            let f_info_a: GetVerInfoAFn = unsafe { std::mem::transmute(GetFileVersionInfoA as *const ()) };
            let f_size_ex_a: GetVerSizeExAFn = unsafe { std::mem::transmute(GetFileVersionInfoSizeExA as *const ()) };
            let f_info_ex_a: GetVerInfoExAFn = unsafe { std::mem::transmute(GetFileVersionInfoExA as *const ()) };
            let f_query_a: VerQueryValueAFn = unsafe { std::mem::transmute(VerQueryValueA as *const ()) };
            let f_lang_w: VerLangNameWFn = unsafe { std::mem::transmute(VerLanguageNameW as *const ()) };
            let f_lang_a: VerLangNameAFn = unsafe { std::mem::transmute(VerLanguageNameA as *const ()) };
            let f_find_w: VerFindFileWFn = unsafe { std::mem::transmute(VerFindFileW as *const ()) };
            let f_find_a: VerFindFileAFn = unsafe { std::mem::transmute(VerFindFileA as *const ()) };

            let k32_w: Vec<u16> = "kernel32.dll\0".encode_utf16().collect();
            let root_w: Vec<u16> = "\\\0".encode_utf16().collect();

            // Wide `GetFileVersionInfoSizeW` -> `GetFileVersionInfoW` -> `VerQueryValueW`
            let mut handle = 0u32;
            let sz_w = unsafe { f_size_w(k32_w.as_ptr(), &mut handle) };
            assert!(sz_w >= 64, "GetFileVersionInfoSizeW(kernel32.dll) must succeed");
            let mut buf_w = vec![0u8; sz_w as usize];
            assert_ne!(
                unsafe { f_info_w(k32_w.as_ptr(), handle, sz_w, buf_w.as_mut_ptr().cast()) },
                0
            );
            let mut ffi_ptr: *mut c_void = std::ptr::null_mut();
            let mut ffi_len = 0u32;
            assert_ne!(
                unsafe { f_query_w(buf_w.as_ptr().cast(), root_w.as_ptr(), &mut ffi_ptr, &mut ffi_len) },
                0
            );
            assert!(ffi_len as usize >= std::mem::size_of::<VsFixedFileInfo>());
            let ffi_w = unsafe { &*(ffi_ptr as *const VsFixedFileInfo) };
            assert_eq!(ffi_w.dw_signature, VS_FFI_SIGNATURE);
            assert_ne!(ffi_w.dw_file_version_ms, 0);

            // Wide Ex (`GetFileVersionInfoSizeExW` + `GetFileVersionInfoExW` — 5 args, 1 on stack!)
            let sz_ex_w = unsafe { f_size_ex_w(FILE_VER_GET_LOCALISED, k32_w.as_ptr(), &mut handle) };
            assert!(sz_ex_w >= 64);
            let mut buf_ex_w = vec![0u8; sz_ex_w as usize];
            assert_ne!(
                unsafe { f_info_ex_w(FILE_VER_GET_LOCALISED, k32_w.as_ptr(), handle, sz_ex_w, buf_ex_w.as_mut_ptr().cast()) },
                0
            );
            ffi_ptr = std::ptr::null_mut();
            ffi_len = 0;
            assert_ne!(
                unsafe { f_query_w(buf_ex_w.as_ptr().cast(), root_w.as_ptr(), &mut ffi_ptr, &mut ffi_len) },
                0
            );
            assert_eq!(unsafe { (*(ffi_ptr as *const VsFixedFileInfo)).dw_signature }, VS_FFI_SIGNATURE);

            // ANSI `GetFileVersionInfoSizeA` / `GetFileVersionInfoA` / `ExA` / `VerQueryValueA`
            let k32_a = b"kernel32.dll\0";
            let root_a = b"\\\0";
            let sz_a = unsafe { f_size_a(k32_a.as_ptr(), &mut handle) };
            assert!(sz_a >= 64);
            let mut buf_a = vec![0u8; sz_a as usize];
            assert_ne!(
                unsafe { f_info_a(k32_a.as_ptr(), handle, sz_a, buf_a.as_mut_ptr().cast()) },
                0
            );
            ffi_ptr = std::ptr::null_mut();
            ffi_len = 0;
            assert_ne!(
                unsafe { f_query_a(buf_a.as_ptr().cast(), root_a.as_ptr(), &mut ffi_ptr, &mut ffi_len) },
                0
            );
            assert_eq!(unsafe { (*(ffi_ptr as *const VsFixedFileInfo)).dw_signature }, VS_FFI_SIGNATURE);

            let sz_ex_a = unsafe { f_size_ex_a(FILE_VER_GET_LOCALISED, k32_a.as_ptr(), &mut handle) };
            assert!(sz_ex_a >= 64);
            let mut buf_ex_a = vec![0u8; sz_ex_a as usize];
            assert_ne!(
                unsafe { f_info_ex_a(FILE_VER_GET_LOCALISED, k32_a.as_ptr(), handle, sz_ex_a, buf_ex_a.as_mut_ptr().cast()) },
                0
            );
            ffi_ptr = std::ptr::null_mut();
            ffi_len = 0;
            assert_ne!(
                unsafe { f_query_a(buf_ex_a.as_ptr().cast(), root_a.as_ptr(), &mut ffi_ptr, &mut ffi_len) },
                0
            );
            assert_eq!(unsafe { (*(ffi_ptr as *const VsFixedFileInfo)).dw_signature }, VS_FFI_SIGNATURE);

            // `VerLanguageNameW` & `VerLanguageNameA` (`0x0409` = English (United States))
            let mut lang_w = [0u16; 128];
            let lw = unsafe { f_lang_w(0x0409, lang_w.as_mut_ptr(), lang_w.len() as u32) as usize };
            assert!(lw > 0 && lw < lang_w.len());
            let lang_w_str = String::from_utf16_lossy(&lang_w[..lw]);
            assert!(lang_w_str.contains("English"), "unexpected VerLanguageNameW(0x0409): {lang_w_str}");

            let mut lang_a = [0u8; 128];
            let la = unsafe { f_lang_a(0x0409, lang_a.as_mut_ptr(), lang_a.len() as u32) as usize };
            assert!(la > 0 && la < lang_a.len());
            let lang_a_str = String::from_utf8_lossy(&lang_a[..la]);
            assert!(lang_a_str.contains("English"), "unexpected VerLanguageNameA(0x0409): {lang_a_str}");

            // 8-argument `VerFindFileW` & `VerFindFileA` (verifies Win64 stack args `[rsp+0x28]..[rsp+0x48]` survive naked trampoline!)
            let empty_w: [u16; 1] = [0];
            let dot_w: Vec<u16> = ".\0".encode_utf16().collect();
            let mut cur_w = [0u16; 260];
            let mut cur_w_len = cur_w.len() as u32;
            let mut dst_w = [0u16; 260];
            let mut dst_w_len = dst_w.len() as u32;
            let _flags_w = unsafe {
                f_find_w(
                    0,
                    k32_w.as_ptr(),
                    empty_w.as_ptr(),
                    dot_w.as_ptr(),
                    cur_w.as_mut_ptr(),
                    &mut cur_w_len,
                    dst_w.as_mut_ptr(),
                    &mut dst_w_len,
                )
            };
            assert!(dst_w_len > 0, "VerFindFileW must populate destination path length cleanly");

            let empty_a = b"\0";
            let dot_a = b".\0";
            let mut cur_a = [0u8; 260];
            let mut cur_a_len = cur_a.len() as u32;
            let mut dst_a = [0u8; 260];
            let mut dst_a_len = dst_a.len() as u32;
            let _flags_a = unsafe {
                f_find_a(
                    0,
                    k32_a.as_ptr(),
                    empty_a.as_ptr(),
                    dot_a.as_ptr(),
                    cur_a.as_mut_ptr(),
                    &mut cur_a_len,
                    dst_a.as_mut_ptr(),
                    &mut dst_a_len,
                )
            };
            assert!(dst_a_len > 0, "VerFindFileA must populate destination path length cleanly");
        }
    }

    #[test]
    fn v410_dllmain_zero_alloc_safe_read_deferred_iat_and_late_attach_guard() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // 1. Zero-alloc, zero-TLS `proxy_safe_read<T>`: validates readable/unaligned memory,
        //    rejects null/low/kernel/unmapped pointers, and preserves `GetLastError()` verbatim!
        let sample: [u8; 16] = [
            0x4D, 0x5A, 0x90, 0x00, 0x78, 0x56, 0x34, 0x12,
            0xEF, 0xCD, 0xAB, 0x89, 0x67, 0x45, 0x23, 0x01,
        ];
        let base_addr = sample.as_ptr() as usize;
        unsafe { SetLastError(0x410B) };
        assert_eq!(proxy_safe_read::<u16>(base_addr), Some(0x5A4D));
        // Unaligned u32 read at +1
        assert_eq!(proxy_safe_read::<u32>(base_addr + 1), Some(0x7800_905A));
        assert_eq!(proxy_safe_read::<u64>(base_addr + 8), Some(0x0123_4567_89AB_CDEF));
        // Reject null, low sentinel, kernel canonical high-half, and non-canonical addresses
        assert_eq!(proxy_safe_read::<u32>(0), None);
        assert_eq!(proxy_safe_read::<u32>(0x1234), None);
        assert_eq!(proxy_safe_read::<u32>(0xFFFF_8000_0000_1000), None);
        assert_eq!(proxy_safe_read::<u32>(0x0000_7FFF_FFFF_FFFE), None);
        assert_eq!(
            unsafe { GetLastError() },
            0x410B,
            "proxy_safe_read must preserve thread GetLastError() across valid & rejected reads"
        );

        // `read_pe_cstr_buf` reads NUL-terminated PE import strings cleanly via page-guarded reads.
        let mut pe_str_buf = [0u8; 32];
        let mut fake_img = [0u8; 64];
        fake_img[16..24].copy_from_slice(b"dxgi.dll");
        fake_img[24] = 0;
        let slen = read_pe_cstr_buf(fake_img.as_ptr() as usize, 16, fake_img.len(), &mut pe_str_buf)
            .expect("read_pe_cstr_buf must succeed on valid C-string");
        assert_eq!(&pe_str_buf[..slen], b"dxgi.dll");

        // 2. `should_install_iat_in_dllmain`: ONLY primary/downstream `dxgi.dll` runs Phase-1 IAT
        //    hooks in `DllMain`; `NonPrimaryDxgi` (`mods\`) & `VersionProxy` (`version.dll`) defer
        //    ALL `VirtualProtect`/IAT writes cleanly outside `LdrpLoaderLock`!
        assert!(should_install_iat_in_dllmain(ProxyLoadRole::PrimaryDxgi));
        assert!(should_install_iat_in_dllmain(ProxyLoadRole::ChainedDownstreamDxgi));
        assert!(!should_install_iat_in_dllmain(ProxyLoadRole::NonPrimaryDxgi));
        assert!(!should_install_iat_in_dllmain(ProxyLoadRole::VersionProxy));
        assert!(!should_install_iat_in_dllmain(ProxyLoadRole::DuplicateProxy));

        // 3. `KARMA_DX12_DISABLE_LATE_ATTACH=1` parser + `run_late_attach_dx12_probe()` immediate bypass.
        assert!(parse_env_truthy("1"));
        assert!(parse_env_truthy(" TRUE "));
        assert!(parse_env_truthy("yes"));
        assert!(parse_env_truthy("On"));
        assert!(!parse_env_truthy("0"));
        assert!(!parse_env_truthy("false"));
        assert!(!parse_env_truthy(""));

        let prev_env = std::env::var_os("KARMA_DX12_DISABLE_LATE_ATTACH");
        let prev_la_state = LATE_ATTACH_STATE.swap(LateAttachState::Armed as u8, Ordering::AcqRel);
        unsafe { std::env::set_var("KARMA_DX12_DISABLE_LATE_ATTACH", "1") };
        assert!(is_late_attach_disabled_by_env());
        run_late_attach_dx12_probe();
        assert_eq!(
            LATE_ATTACH_STATE.load(Ordering::Acquire),
            LateAttachState::Exhausted as u8,
            "KARMA_DX12_DISABLE_LATE_ATTACH=1 must immediately exhaust probe without creating DX12 device"
        );
        match prev_env {
            Some(v) => unsafe { std::env::set_var("KARMA_DX12_DISABLE_LATE_ATTACH", v) },
            None => unsafe { std::env::remove_var("KARMA_DX12_DISABLE_LATE_ATTACH") },
        }
        LATE_ATTACH_STATE.store(prev_la_state, Ordering::Release);

        // 4. `hook_get_proc_address` NEVER invokes synchronous Phase-2 `EARLY_CTRL_SCAN_STARTED`
        //    IAT patching or file I/O (`SDL_Init`, `SDL_GetGamepadButton`, `XInputGetState`,
        //    `HidD_GetAttributes`, `joyGetPosEx`), while still binding cleanly via pure lock-free checks!
        unsafe extern "system" fn mock_gpa_v410(
            _hmod: *mut c_void,
            name: *const u8,
        ) -> *mut c_void {
            if name.is_null() || (name as usize) <= 0xFFFF {
                return std::ptr::null_mut();
            }
            let s = unsafe { std::ffi::CStr::from_ptr(name.cast()) }.to_bytes();
            match s {
                b"SDL_Init" => 0x6100_0001usize as *mut c_void,
                b"SDL_GetGamepadButton" => 0x6100_0002usize as *mut c_void,
                b"XInputGetState" => 0x6100_0003usize as *mut c_void,
                b"HidD_GetAttributes" => 0x6100_0004usize as *mut c_void,
                _ => std::ptr::null_mut(),
            }
        }
        let prev_gpa = ORIG_GET_PROC_ADDRESS.swap(mock_gpa_v410 as *const () as usize, Ordering::AcqRel);
        let prev_scan = EARLY_CTRL_SCAN_STARTED.swap(false, Ordering::AcqRel);
        let prev_ready = EARLY_CTRL_CFG_READY.swap(false, Ordering::AcqRel);
        let prev_sup = EARLY_CTRL_SUPPORT.swap(true, Ordering::AcqRel);
        let prev_ctrl = karma_dx12::config::controller_support_enabled();
        let prev_sdl_btn = ORIG_SDL3_GET_GAMEPAD_BUTTON.swap(0, Ordering::AcqRel);
        let prev_hmod = DLL_HMODULE.swap(0x0000_7FF7_ABCD_0000, Ordering::AcqRel);

        karma_dx12::config::set_controller_support_enabled(true);
        unsafe { SetLastError(0x410C) };
        let fake_sdl = 0x0000_7FF7_5555_0000usize as *mut c_void;
        let p_init = unsafe { hook_get_proc_address(fake_sdl, b"SDL_Init\0".as_ptr()) };
        assert_eq!(p_init as usize, 0x6100_0001, "SDL_Init must pass through without IAT scanning");
        let p_btn = unsafe { hook_get_proc_address(fake_sdl, b"SDL_GetGamepadButton\0".as_ptr()) };
        assert_eq!(p_btn as usize, hook_sdl3_get_gamepad_button as *const () as usize);
        assert!(
            !EARLY_CTRL_SCAN_STARTED.load(Ordering::Acquire),
            "hook_get_proc_address must NEVER trigger synchronous Phase-2 IAT scanning"
        );
        assert!(
            !EARLY_CTRL_CFG_READY.load(Ordering::Acquire),
            "hook_get_proc_address must NEVER trigger synchronous INI file I/O"
        );
        assert_eq!(unsafe { GetLastError() }, 0x410C);

        // Restore all globals cleanly.
        DLL_HMODULE.store(prev_hmod, Ordering::Release);
        ORIG_SDL3_GET_GAMEPAD_BUTTON.store(prev_sdl_btn, Ordering::Release);
        karma_dx12::config::set_controller_support_enabled(prev_ctrl);
        EARLY_CTRL_SUPPORT.store(prev_sup, Ordering::Release);
        EARLY_CTRL_CFG_READY.store(prev_ready, Ordering::Release);
        EARLY_CTRL_SCAN_STARTED.store(prev_scan, Ordering::Release);
        ORIG_GET_PROC_ADDRESS.store(prev_gpa, Ordering::Release);

        // 5. Static source check: ZERO `DisableThreadLibraryCalls` calls in `proxy/src/lib.rs`!
        let src = include_str!("lib.rs");
        let forbidden = concat!("DisableThreadLibrary", "Calls(");
        assert!(
            !src.contains(forbidden),
            "DisableThreadLibraryCalls must never be called in a Rust DLL using TLS destructors"
        );
    }

    #[test]
    fn v410_ctrl_heap_corruption_hardening_and_optiscaler_warp_probe() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_direct_hid_tracking_tables();

        // 1. XInput ordinal classifier MUST NEVER wrap 3-arg `XInputGetCapabilities` (`#4` on
        //    `xinput1_4`/`xinput1_3` or `#2` on `xinput9_1_0`) as 2-arg `XInputGetState`!
        assert_eq!(
            classify_xinput_ordinal_for_basename("xinput1_4.dll", 2),
            Some(Some(IatHookTarget::XInput14))
        );
        assert_eq!(
            classify_xinput_ordinal_for_basename("xinput1_4.dll", 100),
            Some(Some(IatHookTarget::XInput14Ex))
        );
        assert_eq!(
            classify_xinput_ordinal_for_basename("xinput1_4.dll", 4),
            None,
            "xinput1_4.dll!#4 is XInputGetCapabilities (3 args) and MUST NOT be hooked"
        );
        assert_eq!(
            classify_xinput_ordinal_for_basename("xinput1_3.dll", 4),
            None,
            "xinput1_3.dll!#4 is XInputGetCapabilities (3 args) and MUST NOT be hooked"
        );
        assert_eq!(
            classify_xinput_ordinal_for_basename("xinput9_1_0.dll", 4),
            Some(Some(IatHookTarget::XInput910))
        );
        assert_eq!(
            classify_xinput_ordinal_for_basename("xinput9_1_0.dll", 2),
            None,
            "xinput9_1_0.dll!#2 is XInputGetCapabilities (3 args) and MUST NOT be hooked"
        );
        assert_eq!(
            classify_xinput_ordinal_for_basename("xinput9_1_0.dll", 100),
            None
        );
        assert_eq!(
            classify_xinput_ordinal_for_basename("xinputuap.dll", 2),
            Some(None)
        );
        assert_eq!(
            classify_xinput_ordinal_for_basename("xinputuap.dll", 4),
            None
        );
        assert_eq!(classify_xinput_ordinal_for_basename("kernel32.dll", 2), None);

        // Live `hook_get_proc_address` check against real System32 `xinput1_4.dll` & `kernel32.dll`:
        // - `xinput1_4.dll!#4` (`XInputGetCapabilities`) MUST pass through unhooked!
        // - `kernel32.dll!CreateFileW` / `ReadFile` / `CloseHandle` / `GetOverlappedResult` MUST
        //   pass through unhooked even when `controller_support = true`, while `CancelIoEx` stays hooked!
        let prev_ctrl = karma_dx12::config::controller_support_enabled();
        let prev_ready = EARLY_CTRL_CFG_READY.swap(true, Ordering::AcqRel);
        let prev_sup = EARLY_CTRL_SUPPORT.swap(true, Ordering::AcqRel);
        let prev_gpa = ORIG_GET_PROC_ADDRESS.load(Ordering::Acquire);
        let prev_cancel_ex = ORIG_CANCEL_IO_EX.swap(0, Ordering::AcqRel);
        let prev_dyn0 = ORIG_XINPUT_DYN_0.swap(0, Ordering::AcqRel);
        let prev_dyn1 = ORIG_XINPUT_DYN_1.swap(0, Ordering::AcqRel);
        karma_dx12::config::set_controller_support_enabled(true);

        let k32 = unsafe { GetModuleHandleA(b"kernel32.dll\0".as_ptr()) };
        assert!(!k32.is_null());
        let real_gpa = unsafe { GetProcAddress(k32, b"GetProcAddress\0".as_ptr()).unwrap() as usize };
        ORIG_GET_PROC_ADDRESS.store(real_gpa, Ordering::Release);

        let xi14 = unsafe { LoadLibraryW("xinput1_4.dll\0".encode_utf16().collect::<Vec<_>>().as_ptr()) };
        if !xi14.is_null() {
            let real_cap = unsafe { GetProcAddress(xi14, b"XInputGetCapabilities\0".as_ptr()).unwrap() as usize };
            let got_ord4 = unsafe { hook_get_proc_address(xi14, 4usize as *const u8) as usize };
            assert_eq!(
                got_ord4, real_cap,
                "xinput1_4.dll!#4 (XInputGetCapabilities) must return real OS export, NEVER XInputGetState hook!"
            );
            assert_eq!(ORIG_XINPUT_DYN_0.load(Ordering::Acquire), 0);
        }
        for name in [
            b"CreateFileW\0".as_slice(),
            b"CreateFileA\0".as_slice(),
            b"ReadFile\0".as_slice(),
            b"GetOverlappedResult\0".as_slice(),
            b"CloseHandle\0".as_slice(),
        ] {
            let real_fn = unsafe { GetProcAddress(k32, name.as_ptr()).unwrap() as usize };
            let got_fn = unsafe { hook_get_proc_address(k32, name.as_ptr()) as usize };
            assert_eq!(
                got_fn, real_fn,
                "dynamic kernel32 file I/O lookup must pass through unhooked even with controller_support=true"
            );
        }
        let got_cancel_ex = unsafe { hook_get_proc_address(k32, b"CancelIoEx\0".as_ptr()) as usize };
        assert_eq!(
            got_cancel_ex,
            hook_cancel_io_ex as *const () as usize,
            "dynamic kernel32!CancelIoEx must remain hooked for async HID purge"
        );

        ORIG_XINPUT_DYN_0.store(prev_dyn0, Ordering::Release);
        ORIG_XINPUT_DYN_1.store(prev_dyn1, Ordering::Release);
        ORIG_CANCEL_IO_EX.store(prev_cancel_ex, Ordering::Release);
        ORIG_GET_PROC_ADDRESS.store(prev_gpa, Ordering::Release);
        EARLY_CTRL_SUPPORT.store(prev_sup, Ordering::Release);
        EARLY_CTRL_CFG_READY.store(prev_ready, Ordering::Release);
        karma_dx12::config::set_controller_support_enabled(prev_ctrl);

        // 2. `hook_read_file` MUST NEVER call sync `HidD_GetAttributes` on an OVERLAPPED handle
        //    (neither on `ERROR_IO_PENDING` nor on sync completion with non-null `lp_overlapped`)!
        static OV_HIDD_CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_hidd_count_v410(_h: *mut c_void, _a: *mut HidDAttributes) -> u8 {
            OV_HIDD_CALLS.fetch_add(1, Ordering::Relaxed);
            0
        }
        unsafe extern "system" fn mock_rf_pending_v410(
            _h: *mut c_void,
            buf: *mut c_void,
            _n: u32,
            bytes: *mut u32,
            ov: *mut WinOverlapped,
        ) -> i32 {
            if !bytes.is_null() {
                unsafe {
                    *(buf as *mut u8) = 0x01;
                    *bytes = 64;
                }
                return 1;
            }
            let _ = ov;
            unsafe { SetLastError(ERROR_IO_PENDING) };
            0
        }
        OV_HIDD_CALLS.store(0, Ordering::Relaxed);
        let prev_hidd = ORIG_HIDD_GET_ATTRIBUTES.swap(mock_hidd_count_v410 as *const () as usize, Ordering::AcqRel);
        let prev_rf = ORIG_READ_FILE.swap(mock_rf_pending_v410 as *const () as usize, Ordering::AcqRel);
        let prev_c2 = karma_dx12::config::controller_support_enabled();
        karma_dx12::config::set_controller_support_enabled(true);
        let mut ov_probe = WinOverlapped {
            internal: 0,
            internal_high: 64,
            offset_or_ptr: 0,
            h_event: 0x0000_0330usize as *mut c_void,
        };
        let mut rbuf = [0u8; 64];
        let unknown_h = 0x0000_0774usize as *mut c_void;
        let _ = unsafe { hook_read_file(unknown_h, rbuf.as_mut_ptr().cast(), 64, std::ptr::null_mut(), &mut ov_probe) };
        let mut got_sync = 0u32;
        let _ = unsafe { hook_read_file(unknown_h, rbuf.as_mut_ptr().cast(), 64, &mut got_sync, &mut ov_probe) };
        assert_eq!(
            OV_HIDD_CALLS.load(Ordering::Relaxed),
            0,
            "hook_read_file must NEVER send sync HidD_GetAttributes IOCTL on an OVERLAPPED handle!"
        );
        karma_dx12::config::set_controller_support_enabled(prev_c2);
        ORIG_READ_FILE.store(prev_rf, Ordering::Release);
        ORIG_HIDD_GET_ATTRIBUTES.store(prev_hidd, Ordering::Release);

        // 3. `PENDING_HID_OVERLAPPED` stale-buffer heap UAF guards:
        //    - Freshness rejects mismatched `hEvent` and expired TTL (> 5000 ms).
        //    - `hook_close_handle(ov.h_event)` purges the pending slot even without closing `h_file`!
        assert!(is_pending_hid_overlapped_fresh(0x100, 0x100, 1000, 1000));
        assert!(is_pending_hid_overlapped_fresh(0x100, 0x100, 1000, 6000));
        assert!(!is_pending_hid_overlapped_fresh(0x100, 0x100, 1000, 6001));
        assert!(!is_pending_hid_overlapped_fresh(0x100, 0x200, 1000, 1005));
        assert!(!is_pending_hid_overlapped_fresh(0, 0, 0, 100));

        reset_direct_hid_tracking_tables();
        let h_pad = 0x0000_0884usize;
        let h_ev = 0x0000_0994usize;
        let mut stale_buf = [0xAAu8; 64];
        stale_buf[0] = 0x01;
        let mut ov_uaf = WinOverlapped {
            internal: 0,
            internal_high: 64,
            offset_or_ptr: 0,
            h_event: h_ev as *mut c_void,
        };
        register_sony_hid_handle(h_pad, SonyHidKind::DualSense);
        stash_pending_hid_overlapped_ex(
            &ov_uaf as *const WinOverlapped as usize,
            h_pad,
            stale_buf.as_mut_ptr() as usize,
            64,
            SonyHidKind::DualSense,
            h_ev,
            proxy_monotonic_ms(),
        );
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 1);
        // Simulate caller closing `ov.hEvent` before freeing `stale_buf`:
        unsafe extern "system" fn mock_close_ok(_h: *mut c_void) -> i32 {
            1
        }
        let prev_ch = ORIG_CLOSE_HANDLE.swap(mock_close_ok as *const () as usize, Ordering::AcqRel);
        assert_eq!(unsafe { hook_close_handle(h_ev as *mut c_void) }, 1);
        ORIG_CLOSE_HANDLE.store(prev_ch, Ordering::Release);
        assert_eq!(
            PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire),
            0,
            "closing OVERLAPPED.hEvent MUST purge its pending HID read slot immediately"
        );

        // Simulate changed `ov.h_event` (LFH reuse for new device): `finish_overlapped_hid_result`
        // MUST reject without mutating a single byte of `stale_buf`!
        let mut sentinel_buf = [0u8; 64];
        sentinel_buf[0] = 0x01;
        sentinel_buf[8] = 0x00; // D-Pad Up (would be mutated to 0x08 if accepted!)
        stash_pending_hid_overlapped_ex(
            &ov_uaf as *const WinOverlapped as usize,
            h_pad,
            sentinel_buf.as_mut_ptr() as usize,
            64,
            SonyHidKind::DualSense,
            h_ev,
            proxy_monotonic_ms(),
        );
        ov_uaf.h_event = (h_ev + 4) as *mut c_void;
        let mut xfer = 64u32;
        unsafe {
            finish_overlapped_hid_result(h_pad as *mut c_void, &mut ov_uaf, &mut xfer, 1);
        }
        assert_eq!(
            sentinel_buf[8], 0x00,
            "mismatched OVERLAPPED.hEvent MUST prevent mutating stale buffer"
        );
        assert_eq!(PENDING_HID_OVERLAPPED_COUNT.load(Ordering::Acquire), 0);

        // 4. `pe_module_uses_direct_hid_io` rejects null/invalid bases cleanly and inspects live exe.
        assert!(!pe_module_uses_direct_hid_io(0));
        assert!(!pe_module_uses_direct_hid_io(0x1000));
        let self_exe = unsafe { GetModuleHandleW(std::ptr::null()) as usize };
        assert!(
            !pe_module_uses_direct_hid_io(self_exe),
            "standard Rust test exe without hid.dll / ReadFile+GetOverlappedResult must skip main-exe file I/O hooks"
        );

        // 5. OptiScaler `#1373` WARP-first late-attach probe policy!
        assert!(should_prefer_warp_for_late_probe(true));
        assert!(!should_prefer_warp_for_late_probe(false));

        // Live Windows check: WARP adapter probe yields IDENTICAL `ID3D12CommandQueue` &
        // `IDXGISwapChain3` COM vtable pointers as the hardware GPU adapter!
        init_real_dxgi_exports();
        let sys_fac1 = SYS_CREATE_FACTORY1.load(Ordering::Acquire);
        let d3d12_h = unsafe { LoadLibraryW("d3d12.dll\0".encode_utf16().collect::<Vec<_>>().as_ptr()) };
        let d3d12_create = resolve_d3d12_create_device_for_probe(d3d12_h);
        if sys_fac1 != 0 && d3d12_create != 0 {
            let create_fac1: CreateDxgiFactoryFn = unsafe { std::mem::transmute(sys_fac1) };
            let create_dev: D3d12CreateDeviceFn = unsafe { std::mem::transmute(d3d12_create) };
            let mut fac_raw: *mut c_void = std::ptr::null_mut();
            if unsafe { create_fac1(&IDXGIFactory4::IID, &mut fac_raw) }.is_ok() && !fac_raw.is_null() {
                let fac4: IDXGIFactory4 = unsafe { IDXGIFactory4::from_raw(fac_raw) };
                if let Ok(warp) = unsafe { fac4.EnumWarpAdapter::<IDXGIAdapter>() } {
                    let mut w_dev_raw: *mut c_void = std::ptr::null_mut();
                    let mut h_dev_raw: *mut c_void = std::ptr::null_mut();
                    if unsafe {
                        create_dev(warp.as_raw(), D3D_FEATURE_LEVEL_11_0.0 as u32, &ID3D12Device::IID, &mut w_dev_raw)
                    }
                    .is_ok()
                        && !w_dev_raw.is_null()
                        && unsafe {
                            create_dev(std::ptr::null_mut(), D3D_FEATURE_LEVEL_11_0.0 as u32, &ID3D12Device::IID, &mut h_dev_raw)
                        }
                        .is_ok()
                        && !h_dev_raw.is_null()
                    {
                        let w_dev: ID3D12Device = unsafe { ID3D12Device::from_raw(w_dev_raw) };
                        let h_dev: ID3D12Device = unsafe { ID3D12Device::from_raw(h_dev_raw) };
                        let desc = D3D12_COMMAND_QUEUE_DESC {
                            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                            ..Default::default()
                        };
                        if let (Ok(wq), Ok(hq)) = (
                            unsafe { w_dev.CreateCommandQueue::<ID3D12CommandQueue>(&desc) },
                            unsafe { h_dev.CreateCommandQueue::<ID3D12CommandQueue>(&desc) },
                        ) {
                            let w_vt = unsafe { *(wq.as_raw() as *const usize) };
                            let h_vt = unsafe { *(hq.as_raw() as *const usize) };
                            assert_eq!(
                                w_vt, h_vt,
                                "WARP and hardware ID3D12CommandQueue must share identical static COM vtable"
                            );
                        }
                    }
                }
            }
        }

        reset_direct_hid_tracking_tables();
    }

    #[test]
    fn v411_gh98_xefg_resize_vtable_guard_composition_probe_and_ini_flags() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // 1. `VtableCallGuard` (`GH #98`):
        //    - Allows same-swapchain `ResizeBuffers(3 -> 10)` buffer-count expansion (XeFG / OptiScaler).
        //    - Allows outer -> inner swapchain `ResizeBuffers(3 -> 3)` sharing the SAME `CDXGISwapChain` vtable (`this_2 != this_1`).
        //    - Allows nested `CreateSwapChainForHwnd(bc=3 -> bc=10)` on the SAME `IDXGIFactory`!
        //    - STILL breaks identical `(kind, this, orig, tag)` mutual-recursion cycles on hop #1!
        let prev_self_sz = DLL_IMAGE_SIZE.swap(0, Ordering::AcqRel);

        static XEFG_RB_OUTER: AtomicU32 = AtomicU32::new(0);
        static XEFG_RB_EXPANDED: AtomicU32 = AtomicU32::new(0);
        static XEFG_RB_INNER_SC: AtomicU32 = AtomicU32::new(0);
        static XEFG_INNER_SC_PTR: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "system" fn mock_xefg_resize(
            this: *mut c_void,
            bc: u32,
            w: u32,
            h: u32,
            fmt: DXGI_FORMAT,
            fl: u32,
        ) -> HRESULT {
            let inner_sc = XEFG_INNER_SC_PTR.load(Ordering::Acquire) as *mut c_void;
            if this == inner_sc {
                XEFG_RB_INNER_SC.fetch_add(1, Ordering::Relaxed);
                return HRESULT(0);
            }
            if bc == 3 {
                XEFG_RB_OUTER.fetch_add(1, Ordering::Relaxed);
                // First: legitimate same-`this` expansion `3 -> 10` (must succeed, NOT return E_FAIL!)
                let hr_expand = unsafe { hooked_resize_buffers(this, 10, w, h, fmt, fl) };
                if hr_expand.is_err() {
                    return hr_expand;
                }
                // Second: legitimate nested call on a distinct inner swapchain sharing the same vtable!
                return unsafe { hooked_resize_buffers(inner_sc, 3, w, h, fmt, fl) };
            }
            if bc == 10 {
                XEFG_RB_EXPANDED.fetch_add(1, Ordering::Relaxed);
                return HRESULT(0);
            }
            HRESULT(-2147467259i32)
        }

        static XEFG_CSCH_3: AtomicU32 = AtomicU32::new(0);
        static XEFG_CSCH_10: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_xefg_csch(
            this: *mut c_void,
            dev: *mut c_void,
            hwnd: HWND,
            desc: *const DXGI_SWAP_CHAIN_DESC1,
            fs: *const c_void,
            res: *mut c_void,
            pp: *mut *mut c_void,
        ) -> HRESULT {
            let bc = unsafe { (*desc).BufferCount };
            if bc == 3 {
                XEFG_CSCH_3.fetch_add(1, Ordering::Relaxed);
                let mut desc10 = unsafe { *desc };
                desc10.BufferCount = 10;
                let mut inner_out: *mut c_void = std::ptr::null_mut();
                return unsafe {
                    hooked_create_swapchain_for_hwnd(
                        this,
                        dev,
                        hwnd,
                        &desc10,
                        fs,
                        res,
                        &mut inner_out,
                    )
                };
            }
            if bc == 10 {
                XEFG_CSCH_10.fetch_add(1, Ordering::Relaxed);
                if !pp.is_null() {
                    unsafe { *pp = std::ptr::null_mut() };
                }
                return HRESULT(0);
            }
            HRESULT(-2147467259i32)
        }

        let mut shared_vt = [0usize; 40];
        let vt_key = shared_vt.as_mut_ptr() as usize;
        let mut sc_outer: usize = vt_key;
        let mut sc_inner: usize = vt_key;
        let mut fac_obj: usize = vt_key;
        XEFG_INNER_SC_PTR.store((&mut sc_inner as *mut usize) as usize, Ordering::Release);
        {
            let mut h = vtable_hooks().lock().unwrap();
            h.sc_resize.insert(vt_key, mock_xefg_resize as *const () as usize);
            h.factory_create_sc_hwnd
                .insert(vt_key, mock_xefg_csch as *const () as usize);
        }
        XEFG_RB_OUTER.store(0, Ordering::Relaxed);
        XEFG_RB_EXPANDED.store(0, Ordering::Relaxed);
        XEFG_RB_INNER_SC.store(0, Ordering::Relaxed);
        let hr_rb = unsafe {
            hooked_resize_buffers(
                (&mut sc_outer as *mut usize).cast(),
                3,
                2560,
                1440,
                DXGI_FORMAT_R8G8B8A8_UNORM,
                0,
            )
        };
        assert_eq!(
            hr_rb,
            HRESULT(0),
            "XeFG ResizeBuffers(3 -> 10) + inner swapchain resize sharing CDXGISwapChain vtable must succeed (not E_FAIL!)"
        );
        assert_eq!(XEFG_RB_OUTER.load(Ordering::Relaxed), 1);
        assert_eq!(XEFG_RB_EXPANDED.load(Ordering::Relaxed), 1);
        assert_eq!(XEFG_RB_INNER_SC.load(Ordering::Relaxed), 1);

        XEFG_CSCH_3.store(0, Ordering::Relaxed);
        XEFG_CSCH_10.store(0, Ordering::Relaxed);
        let desc3 = DXGI_SWAP_CHAIN_DESC1 {
            Width: 2560,
            Height: 1440,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 3,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_UNSPECIFIED,
            ..Default::default()
        };
        let mut sc_out: *mut c_void = std::ptr::null_mut();
        let hr_csch = unsafe {
            hooked_create_swapchain_for_hwnd(
                (&mut fac_obj as *mut usize).cast(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &desc3,
                std::ptr::null(),
                std::ptr::null_mut(),
                &mut sc_out,
            )
        };
        assert_eq!(
            hr_csch,
            HRESULT(0),
            "nested CreateSwapChainForHwnd(bc=3 -> bc=10) on same factory must succeed (not E_FAIL!)"
        );
        assert_eq!(XEFG_CSCH_3.load(Ordering::Relaxed), 1);
        assert_eq!(XEFG_CSCH_10.load(Ordering::Relaxed), 1);

        {
            let mut h = vtable_hooks().lock().unwrap();
            h.sc_resize.remove(&vt_key);
            h.factory_create_sc_hwnd.remove(&vt_key);
        }
        DLL_IMAGE_SIZE.store(prev_self_sz, Ordering::Release);
        VTABLE_HOOK_DEPTH.with(|d| assert_eq!(d.get(), 0));
        VTABLE_ACTIVE_FRAMES
            .with(|f| assert_eq!(f.get(), [VtableActiveFrame::EMPTY; MAX_VTABLE_HOOK_DEPTH]));

        // 2. Extended WARP-first policy (`OptiScaler` OR any FG runtime such as `libxess_fg.dll`).
        assert!(should_prefer_warp_for_late_probe_ex(true, false));
        assert!(should_prefer_warp_for_late_probe_ex(false, true));
        assert!(should_prefer_warp_for_late_probe_ex(true, true));
        assert!(!should_prefer_warp_for_late_probe_ex(false, false));

        // 3. INI parser & env override resolution for `dx12_vtable_probe` + `late_attach_hooks` (`GH #98`).
        assert_eq!(parse_proxy_late_attach_cfg_from_ini(""), (None, None));
        assert_eq!(
            parse_proxy_late_attach_cfg_from_ini(
                "\u{feff}[general]\ndx12_vtable_probe = false ; opt out\nlate_attach_hooks = true # keep\n"
            ),
            (Some(false), Some(true))
        );
        assert_eq!(
            parse_proxy_late_attach_cfg_from_ini(
                "[settings]\ndx12_vtable_probe = 0\nlate_attach_hooks = off\n"
            ),
            (Some(false), Some(false))
        );
        assert_eq!(
            parse_proxy_late_attach_cfg_from_ini(
                "[proxy]\ndx12_vtable_probe = yes\nlate_attach_hooks = no\n"
            ),
            (Some(true), Some(false))
        );
        assert_eq!(
            parse_proxy_late_attach_cfg_from_ini("dx12_vtable_probe = false\n"),
            (Some(false), None)
        );
        assert_eq!(
            parse_proxy_late_attach_cfg_from_ini(
                "[controls]\ndx12_vtable_probe = false\nlate_attach_hooks = false\n"
            ),
            (None, None),
            "unrelated INI sections must not override [general] proxy settings"
        );
        // Precedence: `KARMA_DX12_DISABLE_LATE_ATTACH=1` disables both; `late_attach_hooks=false`
        // disables `dx12_vtable_probe`; defaults are `(true, true)`.
        assert_eq!(
            resolve_proxy_late_attach_cfg_values(None, None, false, None, None),
            ProxyLateAttachConfig {
                dx12_vtable_probe: true,
                late_attach_hooks: true,
            }
        );
        assert_eq!(
            resolve_proxy_late_attach_cfg_values(Some(true), Some(true), true, Some(true), Some(true)),
            ProxyLateAttachConfig {
                dx12_vtable_probe: false,
                late_attach_hooks: false,
            }
        );
        assert_eq!(
            resolve_proxy_late_attach_cfg_values(Some(true), Some(false), false, None, None),
            ProxyLateAttachConfig {
                dx12_vtable_probe: false,
                late_attach_hooks: false,
            }
        );
        assert_eq!(
            resolve_proxy_late_attach_cfg_values(Some(false), Some(true), false, None, None),
            ProxyLateAttachConfig {
                dx12_vtable_probe: false,
                late_attach_hooks: true,
            }
        );
        assert_eq!(
            resolve_proxy_late_attach_cfg_values(Some(false), Some(false), false, Some(true), Some(true)),
            ProxyLateAttachConfig {
                dx12_vtable_probe: true,
                late_attach_hooks: true,
            }
        );

        // End-to-end temp INI directory read (`read_proxy_late_attach_cfg_from_dir`).
        let tmp = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("target")
            .join(format!("test_v411_ini_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("karmaConfig.ini"),
            "[general]\ndx12_vtable_probe = false\nlate_attach_hooks = true\n",
        )
        .unwrap();
        let prev_dis = std::env::var_os("KARMA_DX12_DISABLE_LATE_ATTACH");
        let prev_vp = std::env::var_os("KARMA_DX12_VTABLE_PROBE");
        let prev_la = std::env::var_os("KARMA_DX12_LATE_ATTACH_HOOKS");
        unsafe {
            std::env::remove_var("KARMA_DX12_DISABLE_LATE_ATTACH");
            std::env::remove_var("KARMA_DX12_VTABLE_PROBE");
            std::env::remove_var("KARMA_DX12_LATE_ATTACH_HOOKS");
        }
        assert_eq!(
            read_proxy_late_attach_cfg_from_dir(&tmp),
            ProxyLateAttachConfig {
                dx12_vtable_probe: false,
                late_attach_hooks: true,
            }
        );
        if let Some(v) = prev_dis {
            unsafe { std::env::set_var("KARMA_DX12_DISABLE_LATE_ATTACH", v) };
        }
        if let Some(v) = prev_vp {
            unsafe { std::env::set_var("KARMA_DX12_VTABLE_PROBE", v) };
        }
        if let Some(v) = prev_la {
            unsafe { std::env::set_var("KARMA_DX12_LATE_ATTACH_HOOKS", v) };
        }
        let _ = std::fs::remove_dir_all(&tmp);

        // 4. Live Windows DX12 check:
        //    (a) Windowless `CreateSwapChainForComposition` on WARP yields the EXACT same
        //        `IDXGISwapChain1` / `IDXGISwapChain3` COM vtable pointers as a hardware
        //        `CreateSwapChainForHwnd` swapchain (avoiding HWND creation & `hkCreateSwapChainForHwnd`!).
        //    (b) Recording a backbuffer transition into a `SwapChainOverlayCtx`, executing it on
        //        the GPU, waiting idle, and calling `reset_command_objects_after_idle()` releases
        //        100% of backbuffer references so real DXGI `ResizeBuffers(3 -> 10)` returns `S_OK`!
        init_real_dxgi_exports();
        let sys_fac1 = SYS_CREATE_FACTORY1.load(Ordering::Acquire);
        let d3d12_h = unsafe { LoadLibraryW("d3d12.dll\0".encode_utf16().collect::<Vec<_>>().as_ptr()) };
        let d3d12_create = resolve_d3d12_create_device_for_probe(d3d12_h);
        if sys_fac1 != 0 && d3d12_create != 0 {
            let create_fac1: CreateDxgiFactoryFn = unsafe { std::mem::transmute(sys_fac1) };
            let create_dev: D3d12CreateDeviceFn = unsafe { std::mem::transmute(d3d12_create) };
            let mut fac_raw: *mut c_void = std::ptr::null_mut();
            if unsafe { create_fac1(&IDXGIFactory4::IID, &mut fac_raw) }.is_ok() && !fac_raw.is_null() {
                let fac4: IDXGIFactory4 = unsafe { IDXGIFactory4::from_raw(fac_raw) };
                if let Ok(warp) = unsafe { fac4.EnumWarpAdapter::<IDXGIAdapter>() } {
                    let mut w_dev_raw: *mut c_void = std::ptr::null_mut();
                    let mut h_dev_raw: *mut c_void = std::ptr::null_mut();
                    if unsafe {
                        create_dev(warp.as_raw(), D3D_FEATURE_LEVEL_11_0.0 as u32, &ID3D12Device::IID, &mut w_dev_raw)
                    }
                    .is_ok()
                        && !w_dev_raw.is_null()
                        && unsafe {
                            create_dev(std::ptr::null_mut(), D3D_FEATURE_LEVEL_11_0.0 as u32, &ID3D12Device::IID, &mut h_dev_raw)
                        }
                        .is_ok()
                        && !h_dev_raw.is_null()
                    {
                        let w_dev: ID3D12Device = unsafe { ID3D12Device::from_raw(w_dev_raw) };
                        let h_dev: ID3D12Device = unsafe { ID3D12Device::from_raw(h_dev_raw) };
                        let qdesc = D3D12_COMMAND_QUEUE_DESC {
                            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                            ..Default::default()
                        };
                        if let (Ok(wq), Ok(hq)) = (
                            unsafe { w_dev.CreateCommandQueue::<ID3D12CommandQueue>(&qdesc) },
                            unsafe { h_dev.CreateCommandQueue::<ID3D12CommandQueue>(&qdesc) },
                        ) {
                            let comp_desc = DXGI_SWAP_CHAIN_DESC1 {
                                Width: 64,
                                Height: 64,
                                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                                BufferCount: 3,
                                Scaling: DXGI_SCALING_STRETCH,
                                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                                ..Default::default()
                            };
                            if let Ok(sc_comp) =
                                unsafe { fac4.CreateSwapChainForComposition(&wq, &comp_desc, None) }
                                && let Some(wnd) = create_hidden_probe_window()
                            {
                                let hwnd_desc = DXGI_SWAP_CHAIN_DESC1 {
                                    AlphaMode: DXGI_ALPHA_MODE_UNSPECIFIED,
                                    ..comp_desc
                                };
                                if let Ok(sc_hwnd) = unsafe {
                                    fac4.CreateSwapChainForHwnd(
                                        &hq,
                                        WinHwnd(wnd.hwnd),
                                        &hwnd_desc,
                                        None,
                                        None,
                                    )
                                } {
                                    let comp_vt1 = unsafe { *(sc_comp.as_raw() as *const usize) };
                                    let hwnd_vt1 = unsafe { *(sc_hwnd.as_raw() as *const usize) };
                                    assert_eq!(
                                        comp_vt1, hwnd_vt1,
                                        "WARP CreateSwapChainForComposition and HW CreateSwapChainForHwnd must share identical IDXGISwapChain1 vtable"
                                    );
                                    let sc_comp3 = sc_comp.cast::<IDXGISwapChain3>().unwrap();
                                    let sc_hwnd3 = sc_hwnd.cast::<IDXGISwapChain3>().unwrap();
                                    let comp_vt3 = unsafe { *(sc_comp3.as_raw() as *const usize) };
                                    let hwnd_vt3 = unsafe { *(sc_hwnd3.as_raw() as *const usize) };
                                    assert_eq!(
                                        comp_vt3, hwnd_vt3,
                                        "WARP CreateSwapChainForComposition and HW CreateSwapChainForHwnd must share identical IDXGISwapChain3 vtable"
                                    );

                                    // (b) Live DX12 backbuffer record -> execute -> wait_idle ->
                                    // `reset_command_objects_after_idle()` -> `ResizeBuffers(3 -> 10)`!
                                    let mut allocs_v = Vec::with_capacity(NUM_ALLOCS);
                                    for _ in 0..NUM_ALLOCS {
                                        allocs_v.push(
                                            unsafe {
                                                h_dev.CreateCommandAllocator::<ID3D12CommandAllocator>(
                                                    D3D12_COMMAND_LIST_TYPE_DIRECT,
                                                )
                                            }
                                            .unwrap(),
                                        );
                                    }
                                    let allocs: [ID3D12CommandAllocator; NUM_ALLOCS] =
                                        allocs_v.try_into().unwrap();
                                    let cmd_list: ID3D12GraphicsCommandList = unsafe {
                                        h_dev.CreateCommandList(
                                            0,
                                            D3D12_COMMAND_LIST_TYPE_DIRECT,
                                            &allocs[0],
                                            None,
                                        )
                                    }
                                    .unwrap();
                                    let _ = unsafe { cmd_list.Close() };
                                    let fence: ID3D12Fence = unsafe {
                                        h_dev.CreateFence(0, D3D12_FENCE_FLAG_NONE)
                                    }
                                    .unwrap();
                                    let ev_raw = unsafe {
                                        CreateEventW(std::ptr::null(), 0, 0, std::ptr::null())
                                    };
                                    assert!(!ev_raw.is_null());
                                    let now = Instant::now();
                                    let mut ctx = SwapChainOverlayCtx {
                                        hwnd: wnd.hwnd as usize,
                                        device: h_dev.clone(),
                                        queue: hq.clone(),
                                        adapter3: None,
                                        allocs,
                                        alloc_fence: [0; NUM_ALLOCS],
                                        cmd_list,
                                        fence,
                                        fence_val: 0,
                                        fence_event: HANDLE(ev_raw),
                                        frame_idx: 0,
                                        has_dirty_cmd_objs: false,
                                        fps_last_time: now,
                                        fps_frames: 0,
                                        mem_last_time: now,
                                        last_exact_present_ms: 0,
                                    };
                                    {
                                        let back_idx = unsafe { sc_hwnd3.GetCurrentBackBufferIndex() };
                                        let back: ID3D12Resource =
                                            unsafe { sc_hwnd3.GetBuffer(back_idx) }.unwrap();
                                        unsafe { ctx.allocs[0].Reset() }.unwrap();
                                        unsafe { ctx.cmd_list.Reset(&ctx.allocs[0], None) }.unwrap();
                                        let mut b_in = transition_barrier(
                                            &back,
                                            D3D12_RESOURCE_STATE_PRESENT,
                                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                                        );
                                        let mut b_out = transition_barrier(
                                            &back,
                                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                                            D3D12_RESOURCE_STATE_PRESENT,
                                        );
                                        unsafe {
                                            ctx.cmd_list
                                                .ResourceBarrier(std::slice::from_ref(&b_in));
                                            std::mem::ManuallyDrop::drop(
                                                &mut (*b_in.Anonymous.Transition).pResource,
                                            );
                                            ctx.cmd_list
                                                .ResourceBarrier(std::slice::from_ref(&b_out));
                                            std::mem::ManuallyDrop::drop(
                                                &mut (*b_out.Anonymous.Transition).pResource,
                                            );
                                            ctx.cmd_list.Close().unwrap();
                                            let lists: [Option<ID3D12CommandList>; 1] =
                                                [Some(ctx.cmd_list.clone().into())];
                                            ctx.queue.ExecuteCommandLists(&lists);
                                            ctx.queue.Signal(&ctx.fence, 1).unwrap();
                                        }
                                        ctx.fence_val = 1;
                                        ctx.alloc_fence[0] = 1;
                                        ctx.has_dirty_cmd_objs = true;
                                    }
                                    assert!(ctx.wait_idle(), "GPU must retire backbuffer command list");
                                    ctx.reset_command_objects_after_idle();
                                    assert!(!ctx.has_dirty_cmd_objs);
                                    assert_eq!(ctx.alloc_fence, [0; NUM_ALLOCS]);
                                    unsafe {
                                        sc_hwnd3.ResizeBuffers(
                                            10,
                                            64,
                                            64,
                                            DXGI_FORMAT_R8G8B8A8_UNORM,
                                            windows::Win32::Graphics::Dxgi::DXGI_SWAP_CHAIN_FLAG(0),
                                        )
                                    }
                                    .expect("ResizeBuffers(3 -> 10) must return S_OK after reset_command_objects_after_idle()");
                                    assert_eq!(
                                        unsafe { sc_hwnd3.GetDesc1() }.unwrap().BufferCount,
                                        10,
                                        "live DX12 swapchain must expand cleanly from 3 to 10 native buffers!"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn v411_fg_worker_present_passthrough_queue_affinity_and_guard_tags() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        // 1. Frame-gen runtime module classification (case-insensitive), never matching DXGI,
        //    D3D12, Streamline's interposer, OptiScaler itself, the XeSS upscaler, or host modules.
        for m in [
            "libxess_fg.dll",
            "LIBXESS_FG.DLL",
            "amd_fidelityfx_dx12.dll",
            "amd_fidelityfx_framegeneration_dx12.dll",
            "amd_fidelityfx_loader_dx12.dll",
            "ffx_frameinterpolation_x64.dll",
            "sl.dlss_g.dll",
            "nvngx_dlssg.dll",
            "dlssg_to_fsr3_amd_is_better.dll",
        ] {
            assert!(is_frame_gen_worker_module_name(m), "{m} must classify as frame-gen runtime");
        }
        for m in ["dxgi.dll", "d3d12.dll", "sl.interposer.dll", "optiscaler.dll", "libxess.dll", "game.exe", "ucrtbase.dll"] {
            assert!(!is_frame_gen_worker_module_name(m), "{m} must NOT classify as frame-gen runtime");
        }

        // 2. Pure worker classifier + passthrough policy.
        assert!(!classify_fg_worker_thread(false, false, false));
        assert!(classify_fg_worker_thread(true, false, false));
        assert!(classify_fg_worker_thread(false, true, false));
        assert!(classify_fg_worker_thread(false, false, true));
        assert!(should_passthrough_fg_worker_present(1000, 11, 1200, 22, true));
        assert!(should_passthrough_fg_worker_present(1000, 11, 1500, 22, true));
        assert!(
            !should_passthrough_fg_worker_present(1000, 11, 1501, 22, true),
            "stale non-worker present (> 500 ms) must not pass through"
        );
        assert!(
            !should_passthrough_fg_worker_present(1000, 11, 1200, 11, true),
            "same thread ID must NEVER pass through itself"
        );
        assert!(!should_passthrough_fg_worker_present(1000, 0, 1200, 22, true));
        assert!(!should_passthrough_fg_worker_present(1000, 11, 1200, 22, false));
        assert!(
            !should_passthrough_fg_worker_present(0, 11, 1200, 22, true),
            "single-presenter: a worker that is the ONLY presenting thread must keep compositing"
        );
        assert!(!should_passthrough_fg_worker_present(2000, 11, 1200, 22, true));

        // 3. Live thread introspection on this (regular) test thread: non-zero start address and
        //    foreign caller, kernel32 resolves by address, and the cached class is NORMAL.
        assert_ne!(current_thread_start_address(), 0);
        assert_ne!(first_foreign_caller_address(), 0);
        let k32 = unsafe { GetModuleHandleA(b"kernel32.dll\0".as_ptr()) } as usize;
        let mut nb = [0u8; 96];
        assert_eq!(
            module_for_addr(k32 + 0x1000, &mut nb).map(|(b, n)| (b, n.to_owned())),
            Some((k32, "kernel32.dll".to_owned()))
        );
        FG_THREAD_CLASS.with(|c| c.set(FG_THREAD_UNKNOWN));
        unsafe { SetLastError(0x5A5A) };
        assert!(!current_thread_is_fg_worker());
        assert_eq!(unsafe { GetLastError() }, 0x5A5A, "classification must preserve GetLastError()");
        assert_eq!(FG_THREAD_CLASS.with(|c| c.get()), FG_THREAD_NORMAL);

        // 4. Live single-presenter vs dual-presenter passthrough behavior:
        //    (a) Single-presenter: when NO different non-worker thread has recently presented
        //        (`LAST_NONWORKER_PRESENT_MS == 0`, OR same TID), even a thread classified as
        //        `FG_THREAD_WORKER` MUST enter `composite_on_swapchain` (`IN_PRESENT` armed)!
        //    (b) Dual-presenter: once a DIFFERENT non-worker thread presented within `500 ms`,
        //        the `FG_THREAD_WORKER` thread bypasses `composite_on_swapchain` cleanly (`IN_PRESENT == false`)!
        let prev_self_sz = DLL_IMAGE_SIZE.swap(0, Ordering::AcqRel);
        let prev_nw_ms = LAST_NONWORKER_PRESENT_MS.swap(0, Ordering::AcqRel);
        let prev_nw_tid = LAST_NONWORKER_PRESENT_TID.swap(0, Ordering::AcqRel);
        static PT_P_CALLS: AtomicU32 = AtomicU32::new(0);
        static PT_P1_CALLS: AtomicU32 = AtomicU32::new(0);
        static PT_SAW_IN_PRESENT: AtomicBool = AtomicBool::new(false);
        unsafe extern "system" fn mock_pt_present(_this: *mut c_void, _s: u32, _f: u32) -> HRESULT {
            PT_P_CALLS.fetch_add(1, Ordering::Relaxed);
            if IN_PRESENT.with(|c| c.get()) {
                PT_SAW_IN_PRESENT.store(true, Ordering::Relaxed);
            }
            HRESULT(0)
        }
        unsafe extern "system" fn mock_pt_present1(
            _this: *mut c_void,
            _s: u32,
            _f: u32,
            _p: *const DXGI_PRESENT_PARAMETERS,
        ) -> HRESULT {
            PT_P1_CALLS.fetch_add(1, Ordering::Relaxed);
            if IN_PRESENT.with(|c| c.get()) {
                PT_SAW_IN_PRESENT.store(true, Ordering::Relaxed);
            }
            HRESULT(0)
        }
        let mut pt_vt = [0usize; 40];
        let pt_key = pt_vt.as_mut_ptr() as usize;
        let mut pt_obj: usize = pt_key;
        let pt_ptr = (&mut pt_obj as *mut usize).cast::<c_void>();
        {
            let mut h = vtable_hooks().lock().unwrap();
            h.sc_present.insert(pt_key, mock_pt_present as *const () as usize);
            h.sc_present1.insert(pt_key, mock_pt_present1 as *const () as usize);
        }
        // (4a) Single-presenter: `LAST_NONWORKER_PRESENT_MS == 0` -> worker MUST still enter
        //      `composite_on_swapchain` (proven deterministically by `BRIDGE.frame_count` +1)!
        let cur_tid = unsafe { GetCurrentThreadId() };
        PT_P_CALLS.store(0, Ordering::Relaxed);
        PT_P1_CALLS.store(0, Ordering::Relaxed);
        PT_SAW_IN_PRESENT.store(false, Ordering::Relaxed);
        FG_THREAD_CLASS.with(|c| c.set(FG_THREAD_WORKER));
        LAST_NONWORKER_PRESENT_MS.store(0, Ordering::Release);
        LAST_NONWORKER_PRESENT_TID.store(0, Ordering::Relaxed);
        let fc0 = karma_dx12::menu::BRIDGE.frame_count.load(Ordering::Acquire);
        assert_eq!(unsafe { hooked_present(pt_ptr, 1, 0) }, HRESULT(0));
        assert_eq!(PT_P_CALLS.load(Ordering::Relaxed), 1);
        let fc1 = karma_dx12::menu::BRIDGE.frame_count.load(Ordering::Acquire);
        assert_eq!(
            fc1,
            fc0 + 1,
            "single-presenter worker (no prior non-worker present) MUST enter composite_on_swapchain!"
        );
        // Same TID even with fresh timestamp -> MUST STILL enter composite (never self-passthrough)!
        LAST_NONWORKER_PRESENT_TID.store(cur_tid, Ordering::Relaxed);
        LAST_NONWORKER_PRESENT_MS.store(proxy_monotonic_ms(), Ordering::Release);
        assert_eq!(unsafe { hooked_present1(pt_ptr, 1, 0, std::ptr::null()) }, HRESULT(0));
        assert_eq!(PT_P1_CALLS.load(Ordering::Relaxed), 1);
        let fc2 = karma_dx12::menu::BRIDGE.frame_count.load(Ordering::Acquire);
        assert_eq!(
            fc2,
            fc1 + 1,
            "worker sharing TID with LAST_NONWORKER_PRESENT_TID MUST enter composite_on_swapchain!"
        );
        // (4b) Dual-presenter: DIFFERENT non-worker thread presented recently -> worker bypasses
        //      composite completely (`frame_count` unchanged AND `IN_PRESENT` never armed)!
        PT_P_CALLS.store(0, Ordering::Relaxed);
        PT_P1_CALLS.store(0, Ordering::Relaxed);
        PT_SAW_IN_PRESENT.store(false, Ordering::Relaxed);
        let other_tid = cur_tid.wrapping_add(1).max(1);
        LAST_NONWORKER_PRESENT_TID.store(other_tid, Ordering::Relaxed);
        LAST_NONWORKER_PRESENT_MS.store(proxy_monotonic_ms(), Ordering::Release);
        assert_eq!(unsafe { hooked_present(pt_ptr, 1, 0) }, HRESULT(0));
        assert_eq!(unsafe { hooked_present1(pt_ptr, 1, 0, std::ptr::null()) }, HRESULT(0));
        assert_eq!(PT_P_CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(PT_P1_CALLS.load(Ordering::Relaxed), 1);
        assert_eq!(
            karma_dx12::menu::BRIDGE.frame_count.load(Ordering::Acquire),
            fc2,
            "frame-gen worker present while a DIFFERENT non-worker thread presented recently must NOT enter composite"
        );
        assert!(
            !PT_SAW_IN_PRESENT.load(Ordering::Relaxed),
            "frame-gen worker present while a DIFFERENT non-worker thread presented recently must bypass composite"
        );
        IN_PRESENT.with(|c| assert!(!c.get()));

        // 5. Guard tags: nested `Present1` on the same object with DIFFERENT args reaches the original
        //    once more, while an identical-args re-entry still breaks on hop #1.
        FG_THREAD_CLASS.with(|c| c.set(FG_THREAD_NORMAL));
        static TAG_P1_CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_tag_present1(
            this: *mut c_void,
            s: u32,
            f: u32,
            p: *const DXGI_PRESENT_PARAMETERS,
        ) -> HRESULT {
            TAG_P1_CALLS.fetch_add(1, Ordering::Relaxed);
            if s == 0 {
                return unsafe { hooked_present1(this, 1, f, p) };
            }
            unsafe { hooked_present1(this, s, f, p) }
        }
        vtable_hooks()
            .lock()
            .unwrap()
            .sc_present1
            .insert(pt_key, mock_tag_present1 as *const () as usize);
        TAG_P1_CALLS.store(0, Ordering::Relaxed);
        let hr_tag = unsafe { hooked_present1(pt_ptr, 0, DXGI_PRESENT_TEST_FLAG, std::ptr::null()) };
        assert_eq!(hr_tag, HRESULT(0));
        assert_eq!(
            TAG_P1_CALLS.load(Ordering::Relaxed),
            2,
            "distinct-args nested Present1 allowed once, identical-args cycle blocked on hop #1"
        );

        // 6. Guard tags on `ExecuteCommandLists`: a hook re-submitting its OWN lists on the same queue
        //    from inside its hook is NOT dropped, identical-args recursion still breaks.
        static TAG_EXEC_CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_tag_exec(this: *mut c_void, n: u32, lists: *const *mut c_void) {
            TAG_EXEC_CALLS.fetch_add(1, Ordering::Relaxed);
            if n == 1 {
                unsafe { hooked_execute_command_lists(this, 2, lists) };
            } else {
                unsafe { hooked_execute_command_lists(this, n, lists) };
            }
        }
        let prev_la = LATE_ATTACH_STATE.swap(LateAttachState::Idle as u8, Ordering::AcqRel);
        let prev_exec = LATE_EXEC_ORIG.swap(mock_tag_exec as *const () as usize, Ordering::AcqRel);
        TAG_EXEC_CALLS.store(0, Ordering::Relaxed);
        unsafe { hooked_execute_command_lists(pt_ptr, 1, std::ptr::null()) };
        assert_eq!(TAG_EXEC_CALLS.load(Ordering::Relaxed), 2);
        LATE_EXEC_ORIG.store(prev_exec, Ordering::Release);
        LATE_ATTACH_STATE.store(prev_la, Ordering::Release);

        {
            let mut h = vtable_hooks().lock().unwrap();
            h.sc_present.remove(&pt_key);
            h.sc_present1.remove(&pt_key);
        }
        FG_THREAD_CLASS.with(|c| c.set(FG_THREAD_UNKNOWN));
        LAST_NONWORKER_PRESENT_MS.store(prev_nw_ms, Ordering::Release);
        LAST_NONWORKER_PRESENT_TID.store(prev_nw_tid, Ordering::Relaxed);
        DLL_IMAGE_SIZE.store(prev_self_sz, Ordering::Release);
        VTABLE_HOOK_DEPTH.with(|d| assert_eq!(d.get(), 0));

        // 7. Late-attach queue affinity: prefer the DIRECT queue last submitted on the presenting
        //    thread (same device), else the first captured queue on that device.
        let entries = [(0x1000usize, 0xA0usize), (0x1000, 0xB0), (0x2000, 0xC0)];
        assert_eq!(select_late_queue_index(&entries, 0x1000, 0xB0), Some(1));
        assert_eq!(select_late_queue_index(&entries, 0x1000, 0), Some(0));
        assert_eq!(select_late_queue_index(&entries, 0x1000, 0xC0), Some(0));
        assert_eq!(select_late_queue_index(&entries, 0x2000, 0xC0), Some(2));
        assert_eq!(select_late_queue_index(&entries, 0x3000, 0xA0), None);
        assert_eq!(select_late_queue_index(&entries, 0, 0xA0), None);
        let hi = LateAttachState::HooksInstalled;
        assert!(should_record_late_queue_entry(hi, true, 0x1000, 0xB0, &[0xA0], 16));
        assert!(!should_record_late_queue_entry(hi, true, 0x1000, 0xA0, &[0xA0], 16));
        assert!(!should_record_late_queue_entry(hi, false, 0x1000, 0xB0, &[0xA0], 16));
        assert!(!should_record_late_queue_entry(hi, true, 0, 0xB0, &[0xA0], 16));
        assert!(!should_record_late_queue_entry(hi, true, 0x1000, 0, &[0xA0], 16));
        assert!(!should_record_late_queue_entry(hi, true, 0x1000, 0xB0, &[0xA0], 1));
        assert!(!should_record_late_queue_entry(LateAttachState::Attached, true, 0x1000, 0xB0, &[], 16));

        // 8. GH #106 Guard A & Guard B: wrapped swapchain fallback & read-only backbuffer check.
        assert!(!allow_wrapped_sc_device_fallback(0x1111, 0x1111, Some(0)));
        assert!(!allow_wrapped_sc_device_fallback(0x1111, 0x1111, Some(999)));
        assert!(!allow_wrapped_sc_device_fallback(0x1111, 0x1111, Some(1000)));
        assert!(!allow_wrapped_sc_device_fallback(0x1111, 0x1111, Some(5000)));
        assert!(allow_wrapped_sc_device_fallback(0x1111, 0x1111, None));
        assert!(!allow_wrapped_sc_device_fallback(0, 0x1111, None));
        assert!(!allow_wrapped_sc_device_fallback(0x1111, 0, None));
        assert!(!allow_wrapped_sc_device_fallback(0x2222, 0x1111, None));
        assert!(!allow_wrapped_sc_device_fallback(0x2222, 0x1111, Some(5000)));

        // 9. GH #98: version.dll coexistence with external dxgi.dll / OptiScaler skips DXGI IAT hooks.
        assert!(!should_hook_dxgi_iat(false, false, false));
        assert!(should_hook_dxgi_iat(true, false, false));
        assert!(should_hook_dxgi_iat(true, false, true));
        assert!(should_hook_dxgi_iat(true, true, false));
        assert!(!should_hook_dxgi_iat(true, true, true));

        let rto = DXGI_USAGE_RENDER_TARGET_OUTPUT.0;
        let rt_flag = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET.0;
        assert!(is_backbuffer_writable_rt(rto, rt_flag));
        assert!(!is_backbuffer_writable_rt(rto | DXGI_USAGE_READ_ONLY_BIT, rt_flag));
        assert!(!is_backbuffer_writable_rt(0, rt_flag));
        assert!(!is_backbuffer_writable_rt(rto, 0));
    }

    #[test]
    fn gh130_fps_single_primary_present_dedup_and_flags() {
        // 1. Non-presenting DXGI flags (TEST + DO_NOT_SEQUENCE) must never advance FPS timing.
        assert!(!is_non_presenting_flags(0));
        assert!(!is_non_presenting_flags(0x200)); // DXGI_PRESENT_ALLOW_TEARING
        assert!(is_non_presenting_flags(DXGI_PRESENT_TEST_FLAG));
        assert!(is_non_presenting_flags(DXGI_PRESENT_DO_NOT_SEQUENCE_FLAG));
        assert!(is_non_presenting_flags(
            DXGI_PRESENT_DO_NOT_SEQUENCE_FLAG | 0x200
        ));

        // 2. Only genuine presented HRESULTs count (not OCCLUDED / WAS_STILL_DRAWING / E_FAIL).
        assert!(is_presented_hresult(0)); // S_OK
        assert!(!is_presented_hresult(DXGI_STATUS_OCCLUDED_HR));
        assert!(!is_presented_hresult(0x887A_000Au32 as i32)); // DXGI_ERROR_WAS_STILL_DRAWING
        assert!(!is_presented_hresult(-2147467259i32)); // E_FAIL

        // 3. Wrapped/FG swapchain simulation: outer (0x1000, tid 10) AND inner (0x2000, tid 20)
        //    both resolve to the same ctx (0xC000) across 100 frames (~85.6 FPS = ~11 ms cadence).
        //    FPS counter MUST increment exactly 100 times — NEVER 200!
        let mut p_ctx = 0usize;
        let mut p_sc = 0usize;
        let mut p_tid = 0u32;
        let mut p_ms = 0u64;
        let mut counted = 0u32;
        for frame in 0..100u64 {
            let now = 1000 + frame * 12;
            // Outer primary swapchain present
            let d_outer = decide_fps_present_count(p_ctx, p_sc, p_tid, p_ms, 0xC000, 0x1000, 10, now);
            assert!(matches!(
                d_outer,
                FpsCountDecision::AdoptAndCount | FpsCountDecision::CountActive
            ));
            p_ctx = 0xC000;
            p_sc = 0x1000;
            p_tid = 10;
            p_ms = now;
            counted += 1;

            // Inner aliased swapchain present on same or different thread -> MUST skip!
            assert_eq!(
                decide_fps_present_count(p_ctx, p_sc, p_tid, p_ms, 0xC000, 0x2000, 10, now + 1),
                FpsCountDecision::SkipSecondary
            );
            assert_eq!(
                decide_fps_present_count(p_ctx, p_sc, p_tid, p_ms, 0xC000, 0x2000, 20, now + 2),
                FpsCountDecision::SkipSecondary
            );
            // Secondary FG thread hitting same sc pointer -> MUST skip!
            assert_eq!(
                decide_fps_present_count(p_ctx, p_sc, p_tid, p_ms, 0xC000, 0x1000, 20, now + 3),
                FpsCountDecision::SkipSecondary
            );
            // Secondary swapchain ctx -> MUST skip!
            assert_eq!(
                decide_fps_present_count(p_ctx, p_sc, p_tid, p_ms, 0xD000, 0x3000, 30, now + 4),
                FpsCountDecision::SkipSecondary
            );
        }
        assert_eq!(counted, 100);

        // 4. Clean handoff after primary silence (> FPS_PRIMARY_HANDOFF_MS = 500 ms).
        assert_eq!(
            decide_fps_present_count(
                p_ctx,
                p_sc,
                p_tid,
                p_ms,
                0xC000,
                0x2000,
                20,
                p_ms + FPS_PRIMARY_HANDOFF_MS
            ),
            FpsCountDecision::SkipSecondary
        );
        assert_eq!(
            decide_fps_present_count(
                p_ctx,
                p_sc,
                p_tid,
                p_ms,
                0xC000,
                0x2000,
                20,
                p_ms + FPS_PRIMARY_HANDOFF_MS + 1
            ),
            FpsCountDecision::AdoptAndCount
        );
    }

    #[test]
    fn v430_host_exe_passthrough_excludes_installers_and_helpers() {
        // Reported installer helper + common installer/setup/uninstaller/updater patterns must
        // pass straight through to System32 dxgi.dll / version.dll without loading KARMA.
        for skipped in [
            "VI-Body-Preset-Installer.exe",
            r"D:\Mods\VI-Body-Preset-Installer.exe",
            "C:/Tools/vi-body-preset-installer.EXE",
            "installer.exe",
            "ModInstaller64.exe",
            "setup.exe",
            "DXSETUP.exe",
            "MyMod_Setup_v2.exe",
            "unins000.exe",
            "Uninstall.exe",
            "uninstall-helper.exe",
            "updater.exe",
            "AutoUpdater.exe",
            "  mod-updater.exe  ",
        ] {
            assert!(
                should_passthrough_host_exe_name(skipped),
                "helper executable '{skipped}' must pass through without injecting KARMA"
            );
        }

        // Real game/runtime executables (and non-.exe paths) must continue loading KARMA normally.
        for allowed in [
            "game_master.exe",
            "GameEngine-Win64-Shipping.exe",
            "Runtime.exe",
            "DirectX12Host.exe",
            "AppRuntime64.exe",
            r"D:\Games\Title\MainApp.exe",
            r"D:\InstallerFolder\GameApp.exe",
            "",
            "installer.dll",
            "setup.bat",
        ] {
            assert!(
                !should_passthrough_host_exe_name(allowed),
                "executable '{allowed}' must NOT be excluded from KARMA"
            );
        }
    }

    #[test]
    fn v431_gh156_proxy_alt_f4_never_swallowed_across_all_hooks() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base_dir = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("target"));
        let tmp = base_dir.join(format!("karma_proxy_gh156_alt_f4_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));

        // 1. Pure Win32 Alt-chord classification (including plain F10 `WM_SYSKEYDOWN` exception).
        assert!(is_win32_alt_modified_key_msg(WM_SYSKEYDOWN, 0x73, 1isize << 29, false));
        assert!(is_win32_alt_modified_key_msg(WM_SYSKEYUP, 0x73, 0, false));
        assert!(is_win32_alt_modified_key_msg(WM_KEYDOWN, 0x73, 0, true));
        assert!(!is_win32_alt_modified_key_msg(WM_KEYDOWN, 0x73, 0, false));
        assert!(
            !is_win32_alt_modified_key_msg(WM_SYSKEYDOWN, 0x79, 0, false),
            "plain F10 arrives as WM_SYSKEYDOWN with KF_ALTDOWN=0 and must still work as open key"
        );
        assert!(is_win32_alt_modified_key_msg(WM_SYSKEYDOWN, 0x79, 1isize << 29, false));

        // Save all global state mutated by this test.
        let prev_open_vk = karma_dx12::menu::BRIDGE.open_vk.swap(0x73, Ordering::Relaxed); // VK_F4
        let prev_det_vk = karma_dx12::menu::BRIDGE
            .detached_cam_hotkey_vk
            .swap(0x73, Ordering::Relaxed); // VK_F4
        let prev_menu_open = karma_dx12::menu::BRIDGE.menu_open.swap(false, Ordering::Relaxed);
        let prev_text_prompt = karma_dx12::menu::BRIDGE
            .text_prompt_active
            .swap(false, Ordering::Relaxed);
        let prev_block = karma_dx12::block_all_game_input_while_open();
        let prev_orig_gks = ORIG_GET_KEYBOARD_STATE.load(Ordering::Acquire);
        let prev_orig_sdl_kbd = ORIG_SDL_GET_KEYBOARD_STATE.load(Ordering::Acquire);
        let prev_fast_hwnd = FAST_WNDPROC_HWND.load(Ordering::Acquire);
        let prev_fast_fn = FAST_WNDPROC_FN.load(Ordering::Relaxed);
        clear_all_swallowed_input_bitmaps();

        static MOCK_WNDPROC_CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn mock_orig_wndproc(
            _hwnd: HWND,
            _msg: u32,
            _wparam: WPARAM,
            _lparam: LPARAM,
        ) -> LRESULT {
            MOCK_WNDPROC_CALLS.fetch_add(1, Ordering::Relaxed);
            777
        }
        let fake_hwnd = 0x2234_5678usize as HWND;
        if let Ok(mut map) = orig_wndprocs().lock() {
            map.insert(fake_hwnd as usize, mock_orig_wndproc as *const () as isize);
        }
        FAST_WNDPROC_FN.store(mock_orig_wndproc as *const () as usize, Ordering::Relaxed);
        FAST_WNDPROC_HWND.store(fake_hwnd as usize, Ordering::Release);

        // 2. `PeekMessageW` / `GetMessageW` filter (`filter_win32_message_key`):
        //    Closed, Open (`block_all=true`), and TextPrompt states must ALL leave `Alt+F4`
        //    (`WM_SYSKEYDOWN(VK_F4)` and `WM_SYSKEYUP(VK_F4)`) 100% intact, while plain `F4`
        //    (`WM_KEYDOWN` / `WM_KEYUP`) is neutralized to `WM_NULL`!
        let make_msg = |message: u32, vk: u32, lparam: isize| WinMsg {
            hwnd: fake_hwnd,
            message,
            _pad0: 0,
            wparam: vk as WPARAM,
            lparam,
            time: 0,
            pt_x: 0,
            pt_y: 0,
            _pad1: 0,
        };
        for &(menu_open, text_prompt, label) in &[
            (false, false, "closed"),
            (true, false, "menu_open+block_all"),
            (true, true, "text_prompt"),
        ] {
            karma_dx12::menu::BRIDGE.menu_open.store(menu_open, Ordering::Relaxed);
            karma_dx12::menu::BRIDGE
                .text_prompt_active
                .store(text_prompt, Ordering::Relaxed);
            karma_dx12::set_block_all_game_input_while_open(true);
            clear_all_swallowed_input_bitmaps();

            let mut sys_down = make_msg(WM_SYSKEYDOWN, 0x73, 1isize << 29);
            unsafe { peek_message_filter_open_key(&mut sys_down, 0x0001, 1) };
            assert_eq!(sys_down.message, WM_SYSKEYDOWN, "PeekMessage must never rewrite Alt+F4 DOWN ({label})");
            assert_eq!(sys_down.wparam, 0x73);

            let mut sys_up = make_msg(WM_SYSKEYUP, 0x73, 1isize << 29);
            unsafe { peek_message_filter_open_key(&mut sys_up, 0x0001, 1) };
            assert_eq!(sys_up.message, WM_SYSKEYUP, "PeekMessage must never rewrite Alt+F4 UP ({label})");
            assert_eq!(sys_up.wparam, 0x73);

            // 3. `proxy_wndproc`: `Alt+F4` DOWN/UP always reaches `orig_wndproc` (`777`)!
            MOCK_WNDPROC_CALLS.store(0, Ordering::Relaxed);
            assert_eq!(
                unsafe { proxy_wndproc(fake_hwnd, WM_SYSKEYDOWN, 0x73, 1isize << 29) },
                777,
                "WndProc must never swallow Alt+F4 DOWN ({label})"
            );
            assert_eq!(
                unsafe { proxy_wndproc(fake_hwnd, WM_SYSKEYUP, 0x73, 1isize << 29) },
                777,
                "WndProc must never swallow Alt+F4 UP ({label})"
            );
            assert_eq!(MOCK_WNDPROC_CALLS.load(Ordering::Relaxed), 2);

            // 4. RawInput: `WM_SYSKEYDOWN(F4)` and `WM_SYSKEYUP(F4)` stay untouched!
            let mut raw_sys_down = RawInputKeyboardPacket {
                header: RawInputHeader {
                    dw_type: RIM_TYPEKEYBOARD,
                    dw_size: std::mem::size_of::<RawInputKeyboardPacket>() as u32,
                    h_device: std::ptr::null_mut(),
                    w_param: 0,
                },
                keyboard: RawKeyboard {
                    make_code: 0x3E,
                    flags: 0,
                    reserved: 0,
                    vkey: 0x73,
                    message: WM_SYSKEYDOWN,
                    extra_information: 0,
                },
            };
            unsafe {
                filter_raw_input_packet(
                    (&mut raw_sys_down as *mut RawInputKeyboardPacket).cast(),
                    std::mem::size_of::<RawInputKeyboardPacket>(),
                );
            }
            assert_eq!(raw_sys_down.keyboard.vkey, 0x73, "RawInput must never swallow Alt+F4 DOWN ({label})");
            assert_eq!(raw_sys_down.keyboard.message, WM_SYSKEYDOWN);

            let mut raw_sys_up = raw_sys_down;
            raw_sys_up.keyboard.flags = 0x0001; // RI_KEY_BREAK
            raw_sys_up.keyboard.message = WM_SYSKEYUP;
            unsafe {
                filter_raw_input_packet(
                    (&mut raw_sys_up as *mut RawInputKeyboardPacket).cast(),
                    std::mem::size_of::<RawInputKeyboardPacket>(),
                );
            }
            assert_eq!(raw_sys_up.keyboard.vkey, 0x73, "RawInput must never swallow Alt+F4 UP ({label})");
            assert_eq!(raw_sys_up.keyboard.message, WM_SYSKEYUP);

            // 5. SDL3 & SDL2 `SDL_EVENT_KEY_DOWN` / `SDL_EVENT_KEY_UP` with `SDL_KMOD_LALT` (`0x0100`):
            let mut ev3_down = [0u8; SDL3_EVENT_STRIDE];
            ev3_down[0..4].copy_from_slice(&SDL_EVENT_KEY_DOWN.to_le_bytes());
            ev3_down[24..28].copy_from_slice(&61u32.to_le_bytes()); // SDL_SCANCODE_F4
            ev3_down[32..34].copy_from_slice(&0x0100u16.to_le_bytes()); // SDL_KMOD_LALT
            assert!(
                !unsafe { should_swallow_sdl_event(ev3_down.as_ptr().cast(), false, true) },
                "SDL3 Alt+F4 DOWN must never be swallowed ({label})"
            );
            ev3_down[0..4].copy_from_slice(&SDL_EVENT_KEY_UP.to_le_bytes());
            assert!(
                !unsafe { should_swallow_sdl_event(ev3_down.as_ptr().cast(), false, true) },
                "SDL3 Alt+F4 UP must never be swallowed ({label})"
            );

            let mut ev2_down = [0u8; SDL2_EVENT_STRIDE];
            ev2_down[0..4].copy_from_slice(&SDL_EVENT_KEY_DOWN.to_le_bytes());
            ev2_down[16..20].copy_from_slice(&61u32.to_le_bytes()); // SDL_SCANCODE_F4
            ev2_down[24..26].copy_from_slice(&0x0200u16.to_le_bytes()); // KMOD_RALT
            assert!(
                !unsafe { should_swallow_sdl_event(ev2_down.as_ptr().cast(), true, true) },
                "SDL2 Alt+F4 DOWN must never be swallowed ({label})"
            );
            ev2_down[0..4].copy_from_slice(&SDL_EVENT_KEY_UP.to_le_bytes());
            assert!(
                !unsafe { should_swallow_sdl_event(ev2_down.as_ptr().cast(), true, true) },
                "SDL2 Alt+F4 UP must never be swallowed ({label})"
            );
        }

        // 6. Plain F4 (no Alt) when `open_key_vk == F4` IS still swallowed across PeekMessage, WndProc, RawInput & SDL!
        karma_dx12::menu::BRIDGE.menu_open.store(false, Ordering::Relaxed);
        karma_dx12::menu::BRIDGE.text_prompt_active.store(false, Ordering::Relaxed);
        clear_all_swallowed_input_bitmaps();
        let mut plain_down = make_msg(WM_KEYDOWN, 0x73, 1isize << 30); // repeat bit set so no live toggle queued
        unsafe { peek_message_filter_open_key(&mut plain_down, 0x0001, 1) };
        assert_eq!(plain_down.message, 0, "plain F4 open_key DOWN must still neutralize to WM_NULL");
        let mut plain_up = make_msg(WM_KEYUP, 0x73, 0);
        unsafe { peek_message_filter_open_key(&mut plain_up, 0x0001, 1) };
        assert_eq!(plain_up.message, 0, "plain F4 open_key UP must still neutralize to WM_NULL");
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_KEYDOWN, 0x73, 1isize << 30) }, 0);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_KEYUP, 0x73, 0) }, 0);

        // 7. `GetKeyboardState` and `SDL_GetKeyboardState` preserve `F4` while `Alt` is set in the buffer!
        static MOCK_KS_ALT: AtomicBool = AtomicBool::new(true);
        unsafe extern "system" fn mock_get_kbd_state(buf: *mut u8) -> i32 {
            unsafe {
                std::ptr::write_bytes(buf, 0, 256);
                *buf.add(0x73) = 0x80; // VK_F4
                if MOCK_KS_ALT.load(Ordering::Relaxed) {
                    *buf.add(0x12) = 0x80; // VK_MENU
                }
            }
            1
        }
        ORIG_GET_KEYBOARD_STATE.store(mock_get_kbd_state as *const () as usize, Ordering::Release);
        karma_dx12::menu::BRIDGE.menu_open.store(true, Ordering::Relaxed);
        karma_dx12::set_block_all_game_input_while_open(true);
        let mut ks = [0u8; 256];
        MOCK_KS_ALT.store(true, Ordering::Relaxed);
        assert_eq!(unsafe { hook_get_keyboard_state(ks.as_mut_ptr()) }, 1);
        assert_eq!(ks[0x73], 0x80, "GetKeyboardState must keep VK_F4 when VK_MENU is set");
        MOCK_KS_ALT.store(false, Ordering::Relaxed);
        assert_eq!(unsafe { hook_get_keyboard_state(ks.as_mut_ptr()) }, 1);
        assert_eq!(ks[0x73], 0, "GetKeyboardState must zero plain VK_F4 when open_vk == F4");

        static MOCK_SDL_KBD_GH156: Mutex<[u8; 512]> = Mutex::new([0u8; 512]);
        unsafe extern "C" fn mock_sdl_kbd_gh156(numkeys: *mut i32) -> *const u8 {
            if !numkeys.is_null() {
                unsafe { *numkeys = 512 };
            }
            static mut BUF: [u8; 512] = [0u8; 512];
            if let Ok(g) = MOCK_SDL_KBD_GH156.lock() {
                unsafe { BUF = *g };
            }
            std::ptr::addr_of!(BUF) as *const u8
        }
        ORIG_SDL_GET_KEYBOARD_STATE.store(mock_sdl_kbd_gh156 as *const () as usize, Ordering::Release);
        {
            let mut k = MOCK_SDL_KBD_GH156.lock().unwrap();
            k.fill(0);
            k[61] = 1;  // SDL_SCANCODE_F4
            k[226] = 1; // SDL_SCANCODE_LALT
        }
        let mut nk = 0i32;
        let ptr_alt = unsafe { hook_sdl_get_keyboard_state(&mut nk) };
        assert_eq!(unsafe { *ptr_alt.add(61) }, 1, "SDL_GetKeyboardState must keep F4 when LAlt is set");
        {
            let mut k = MOCK_SDL_KBD_GH156.lock().unwrap();
            k[226] = 0;
        }
        let ptr_plain = unsafe { hook_sdl_get_keyboard_state(&mut nk) };
        assert_eq!(unsafe { *ptr_plain.add(61) }, 0, "SDL_GetKeyboardState must zero plain F4 when open_vk == F4");

        // Restore all globals cleanly!
        ORIG_GET_KEYBOARD_STATE.store(prev_orig_gks, Ordering::Release);
        ORIG_SDL_GET_KEYBOARD_STATE.store(prev_orig_sdl_kbd, Ordering::Release);
        FAST_WNDPROC_FN.store(prev_fast_fn, Ordering::Relaxed);
        FAST_WNDPROC_HWND.store(prev_fast_hwnd, Ordering::Release);
        if let Ok(mut map) = orig_wndprocs().lock() {
            map.remove(&(fake_hwnd as usize));
        }
        karma_dx12::set_block_all_game_input_while_open(prev_block);
        karma_dx12::menu::BRIDGE.text_prompt_active.store(prev_text_prompt, Ordering::Relaxed);
        karma_dx12::menu::BRIDGE.menu_open.store(prev_menu_open, Ordering::Relaxed);
        karma_dx12::menu::BRIDGE.detached_cam_hotkey_vk.store(prev_det_vk, Ordering::Relaxed);
        karma_dx12::menu::BRIDGE.open_vk.store(prev_open_vk, Ordering::Relaxed);
        clear_all_swallowed_input_bitmaps();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v431_launcher_and_webview_passthrough_protects_desktop_frontends_not_runners() {
        // 1. WebView2 / CEF / Crashpad / desktop launcher / script-runtime EXE names pass through!
        for skipped in [
            "msedgewebview2.exe",
            r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\msedgewebview2.exe",
            "WebView2Helper.exe",
            "crashpad_handler.exe",
            "crashpad_handler_x64.exe",
            "cefclient.exe",
            "CefSharp.BrowserSubprocess.exe",
            "Launcher.exe",
            "DesktopLauncher.exe",
            "MyMod_Launcher64.exe",
            "python.exe",
            "pythonw.exe",
            "python3.exe",
            "python3.12.exe",
            "pythonw3.12.exe",
            "node.exe",
            "electron.exe",
        ] {
            assert!(
                should_passthrough_host_exe_name(skipped),
                "desktop launcher/WebView/runtime '{skipped}' must pass through transparently"
            );
        }

        // 2. Genuine game & translation-runner EXEs are NEVER excluded by name!
        for allowed in [
            "runner.exe",
            "dx12_runner.exe",
            "game_master.exe",
            "GameTitle-Win64-Shipping.exe",
            "CustomHostApp.exe",
            "PythonQuest.exe",
            r"D:\FrontEnd\engines\alpha\bin\runner.exe",
        ] {
            assert!(
                !should_passthrough_host_exe_name(allowed),
                "genuine runner/game '{allowed}' must NOT be excluded by name"
            );
        }

        // 3. Staged directory layout tests (strictly under CARGO_TARGET_DIR / D:, testing BOTH
        //    Path-based helper AND zero-heap Win32 `GetFileAttributesW` stack probe!).
        let base_dir = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("target"));
        let root = base_dir.join(format!("karma_proxy_v431_launcher_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let _cleanup = TempDirGuard(root.clone());

        let eval_stack_probe = |exe_path: &Path| -> bool {
            let dir = exe_path.parent().unwrap();
            let mut dir_w: Vec<u16> = dir.as_os_str().to_string_lossy().encode_utf16().collect();
            if dir_w.last().copied() != Some(b'\\' as u16) {
                dir_w.push(b'\\' as u16);
            }
            let name = exe_path.file_name().unwrap().to_string_lossy();
            let markers = detect_host_dir_markers_from_utf16(&dir_w);
            should_passthrough_host_exe_with_markers(&name, markers)
        };

        // 3a. PyInstaller + WebView2 launcher root (`Frontend.exe` beside `_internal\`, `WebView2Loader.dll`, `engines\demo\bin\runner.exe`):
        let py_root = root.join("py_launcher_root");
        let engine_bin = py_root.join("engines").join("demo").join("bin");
        std::fs::create_dir_all(py_root.join("_internal")).unwrap();
        std::fs::create_dir_all(&engine_bin).unwrap();
        std::fs::write(py_root.join("WebView2Loader.dll"), b"stub").unwrap();
        let frontend_exe = py_root.join("Frontend.exe");
        let nested_runner_exe = engine_bin.join("runner.exe");
        assert!(should_passthrough_host_exe_path(&frontend_exe));
        assert!(eval_stack_probe(&frontend_exe));
        assert!(
            !should_passthrough_host_exe_path(&nested_runner_exe),
            "engine runner in engines\\demo\\bin\\ must still hook normally"
        );
        assert!(!eval_stack_probe(&nested_runner_exe));

        // 3b. Launcher root with ONLY `engines\` subfolder (`Hub.exe`):
        let engines_only = root.join("engines_only_root");
        std::fs::create_dir_all(engines_only.join("engines")).unwrap();
        let hub_exe = engines_only.join("Hub.exe");
        assert!(should_passthrough_host_exe_path(&hub_exe));
        assert!(eval_stack_probe(&hub_exe));

        // 3c. Launcher root with ONLY `_internal\` dir (`DesktopApp.exe`):
        let internal_only = root.join("internal_only_root");
        std::fs::create_dir_all(internal_only.join("_internal")).unwrap();
        let desktop_exe = internal_only.join("DesktopApp.exe");
        assert!(should_passthrough_host_exe_path(&desktop_exe));
        assert!(eval_stack_probe(&desktop_exe));

        // 3d. Electron launcher root (`resources\app.asar`):
        let electron_root = root.join("electron_root");
        std::fs::create_dir_all(electron_root.join("resources")).unwrap();
        std::fs::write(electron_root.join("resources").join("app.asar"), b"stub").unwrap();
        let elec_exe = electron_root.join("ModHub.exe");
        assert!(should_passthrough_host_exe_path(&elec_exe));
        assert!(eval_stack_probe(&elec_exe));

        // 3e. Standalone runner folder (`bin\runner.exe` with no launcher markers):
        let runner_dir = root.join("standalone_runner").join("bin");
        std::fs::create_dir_all(&runner_dir).unwrap();
        let standalone_runner = runner_dir.join("runner.exe");
        assert!(!should_passthrough_host_exe_path(&standalone_runner));
        assert!(!eval_stack_probe(&standalone_runner));

        // 3f. Real game root that bundles `WebView2Loader.dll` next to `steam_api64.dll` or `game_master.exe`:
        let game_root = root.join("real_game_root");
        std::fs::create_dir_all(&game_root).unwrap();
        std::fs::write(game_root.join("WebView2Loader.dll"), b"stub").unwrap();
        let explicit_game_exe = game_root.join("game_master.exe");
        assert!(
            !should_passthrough_host_exe_path(&explicit_game_exe),
            "explicit game_*.exe must still hook even if WebView2Loader.dll sits beside it"
        );
        assert!(!eval_stack_probe(&explicit_game_exe));

        std::fs::write(game_root.join("steam_api64.dll"), b"stub").unwrap();
        let generic_game_exe = game_root.join("MyTitle.exe");
        assert!(
            !should_passthrough_host_exe_path(&generic_game_exe),
            "real game dir with steam_api64.dll must still hook even with WebView2Loader.dll"
        );
        assert!(!eval_stack_probe(&generic_game_exe));

        let launcher_in_game_dir = game_root.join("MyTitleLauncher.exe");
        assert!(
            should_passthrough_host_exe_path(&launcher_in_game_dir),
            "*Launcher*.exe must ALWAYS pass through even inside a game directory"
        );
        assert!(eval_stack_probe(&launcher_in_game_dir));
    }

    #[cfg(not(feature = "coop-standalone"))]
    #[test]
    fn v431_scorty_spooner_proxy_blocks_f_space_lmb_rmb_keeps_alt_f4_and_esc() {
        let _guard = TEST_HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base_dir = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("target"));
        let tmp = base_dir.join(format!("karma_proxy_scorty_spooner_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        assert!(karma_dx12::enable_proxy_mode(Some(tmp.clone())));

        let prev_sc = karma_dx12::hook::is_spooner_cam_active();
        let prev_ex = karma_dx12::hook::active_loop_mask_ex();
        let prev_open = karma_dx12::menu::BRIDGE.menu_open.swap(false, Ordering::Relaxed);
        let prev_orig_sdl_kbd = ORIG_SDL_GET_KEYBOARD_STATE.load(Ordering::Acquire);
        let prev_fast_hwnd = FAST_WNDPROC_HWND.load(Ordering::Acquire);
        let prev_fast_fn = FAST_WNDPROC_FN.load(Ordering::Relaxed);
        clear_all_swallowed_input_bitmaps();

        unsafe extern "system" fn mock_orig_wndproc(
            _hwnd: HWND,
            _msg: u32,
            _wparam: WPARAM,
            _lparam: LPARAM,
        ) -> LRESULT {
            777
        }
        let fake_hwnd = 0x3234_5678usize as HWND;
        if let Ok(mut map) = orig_wndprocs().lock() {
            map.insert(fake_hwnd as usize, mock_orig_wndproc as *const () as isize);
        }
        FAST_WNDPROC_FN.store(mock_orig_wndproc as *const () as usize, Ordering::Relaxed);
        FAST_WNDPROC_HWND.store(fake_hwnd as usize, Ordering::Release);

        karma_dx12::hook::set_spooner_cam_active(true);
        karma_dx12::hook::set_loop_mask_ex(prev_ex | karma_dx12::hook::LOOP_EX_DETACHED_CAM);

        // 1. WndProc swallows F (0x46), Space (0x20), LMB (0x0201), RMB (0x0204), Wheel, and MouseMove
        //    while passing Esc (0x1B) and Alt+F4 (`WM_SYSKEYDOWN VK_F4`) cleanly to `orig_wndproc` (`777`)!
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_KEYDOWN, 0x46, 0) }, 0);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_KEYDOWN, 0x20, 0) }, 0);
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0201, 1, 0) }, 0); // LMB down
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0202, 0, 0) }, 0); // LMB up
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0204, 2, 0) }, 0); // RMB down
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0205, 0, 0) }, 0); // RMB up
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, 0x0200, 0, 0) }, 0); // MouseMove
        assert_eq!(unsafe { proxy_wndproc(fake_hwnd, WM_KEYDOWN, 0x1B, 0) }, 777); // Esc passes!
        assert_eq!(
            unsafe { proxy_wndproc(fake_hwnd, WM_SYSKEYDOWN, 0x73, 1isize << 29) },
            777
        ); // Alt+F4 passes!

        // 2. SDL_GetKeyboardState closed fast path does NOT bypass Spooner Camera: zeroes F (sc=9) & Space (sc=44)!
        static MOCK_SDL_KBD_SCORTY: Mutex<[u8; 512]> = Mutex::new([0u8; 512]);
        unsafe extern "C" fn mock_sdl_kbd_scorty(numkeys: *mut i32) -> *const u8 {
            if !numkeys.is_null() {
                unsafe { *numkeys = 512 };
            }
            static mut BUF: [u8; 512] = [0u8; 512];
            if let Ok(g) = MOCK_SDL_KBD_SCORTY.lock() {
                unsafe { BUF = *g };
            }
            std::ptr::addr_of!(BUF) as *const u8
        }
        ORIG_SDL_GET_KEYBOARD_STATE.store(mock_sdl_kbd_scorty as *const () as usize, Ordering::Release);
        {
            let mut k = MOCK_SDL_KBD_SCORTY.lock().unwrap();
            k.fill(0);
            k[9] = 1;  // F
            k[44] = 1; // Space
            k[41] = 1; // Esc
        }
        let mut nk = 0i32;
        let p = unsafe { hook_sdl_get_keyboard_state(&mut nk) };
        assert_eq!(unsafe { *p.add(9) }, 0, "SDL_GetKeyboardState must zero F during F9 Spooner");
        assert_eq!(unsafe { *p.add(44) }, 0, "SDL_GetKeyboardState must zero Space during F9 Spooner");
        assert_eq!(unsafe { *p.add(41) }, 1, "SDL_GetKeyboardState must keep Esc unblocked");

        // 3. RawInput mouse motion & buttons zeroed for game while F9 Spooner is active!
        let mut mpkt = RawInputMousePacket {
            header: RawInputHeader {
                dw_type: RIM_TYPEMOUSE,
                dw_size: std::mem::size_of::<RawInputMousePacket>() as u32,
                h_device: std::ptr::null_mut(),
                w_param: 0,
            },
            mouse: RawMouse {
                us_flags: 0,
                _pad: 0,
                ul_buttons: 0x0001, // RI_MOUSE_LEFT_BUTTON_DOWN
                ul_raw_buttons: 1,
                l_last_x: 42,
                l_last_y: -18,
                ul_extra_information: 0,
            },
        };
        unsafe {
            filter_raw_input_packet(
                (&mut mpkt as *mut RawInputMousePacket).cast(),
                std::mem::size_of::<RawInputMousePacket>(),
            );
        }
        assert_eq!(mpkt.mouse.ul_buttons, 0);
        assert_eq!(mpkt.mouse.l_last_x, 0);
        assert_eq!(mpkt.mouse.l_last_y, 0);

        // Restore all globals cleanly
        ORIG_SDL_GET_KEYBOARD_STATE.store(prev_orig_sdl_kbd, Ordering::Release);
        FAST_WNDPROC_FN.store(prev_fast_fn, Ordering::Relaxed);
        FAST_WNDPROC_HWND.store(prev_fast_hwnd, Ordering::Release);
        if let Ok(mut map) = orig_wndprocs().lock() {
            map.remove(&(fake_hwnd as usize));
        }
        karma_dx12::hook::set_spooner_cam_active(prev_sc);
        karma_dx12::hook::set_loop_mask_ex(prev_ex);
        karma_dx12::menu::BRIDGE.menu_open.store(prev_open, Ordering::Relaxed);
        clear_all_swallowed_input_bitmaps();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
