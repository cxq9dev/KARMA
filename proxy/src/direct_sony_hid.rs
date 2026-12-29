//! Direct, hook-independent Sony DualSense / DualShock 4 HID input poller.
//!
//! Why this exists: some runners (e.g. Tequila) read controllers from secondary modules
//! (`tequila_native.dll`, `SDL3.dll`, etc.) whose IATs are not hooked by KARMA's main-EXE IAT hooks.
//! That starves RawInput/SDL/RawHID snooping, and legacy WinMM polling is opt-in due to crash history.
//!
//! This module opens Sony DualSense (`VID_054C` PIDs `0x0CE6`/`0x0DF2`) and DualShock 4 HID handles
//! directly in a dedicated background worker thread using shared overlapped `CreateFileW` +
//! `ReadFile` and feeds them through KARMA's own tested `parse_sony_hid_report` parser and
//! `note_raw_hid_gamepad_axes` ingestion. It NEVER mutates any game-bound buffer, hooks nothing,
//! loads `winmm.dll` never, and is disabled automatically in Keyboard-Only Mode.

use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryW};

use super::{
    classify_sony_vid_pid, note_proxy_controller_detected, parse_sony_hid_report, proxy_log, SonyHidKind,
};

const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_READ_WRITE: u32 = 0x0000_0003;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;

const DIGCF_PRESENT: u32 = 0x0000_0002;
const DIGCF_DEVICEINTERFACE: u32 = 0x0000_0010;

const ERROR_IO_PENDING: u32 = 997;
const WAIT_OBJECT_0: u32 = 0x0000_0000;
const INVALID_HANDLE_VALUE_USIZE: usize = usize::MAX;

const SLOT_COUNT: usize = 4;
const READ_BUFFER_LEN: usize = 256;
const KEEPALIVE_PUBLISH_MS: u64 = 8;
const RESCAN_WHEN_EMPTY_MS: u64 = 1_200;
const RESCAN_WHEN_PARTIAL_MS: u64 = 4_000;

static DIRECT_SONY_HID_STARTED: AtomicBool = AtomicBool::new(false);
static LAST_ENUM_WARN_MS: AtomicU64 = AtomicU64::new(0);

#[repr(C)]
#[allow(dead_code)] // Layout ABI Win32 exact requis meme si certains champs ne sont pas lus par Rust
#[derive(Clone, Copy)]
struct WinGuid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
#[allow(dead_code)] // ABI SP_DEVICE_INTERFACE_DATA
struct SpInterfaceData {
    cb_size: u32,
    interface_class_guid: WinGuid,
    flags: u32,
    reserved: *mut c_void,
}

#[repr(C)]
struct HidAttributes {
    size: u32,
    vendor_id: u16,
    product_id: u16,
    version_number: u16,
}

#[repr(C)]
struct WinOverlapped {
    internal: usize,
    internal_high: usize,
    offset: u32,
    offset_high: u32,
    h_event: *mut c_void,
}

type SetupDiGetClassDevsWFn =
    unsafe extern "system" fn(*const WinGuid, *const u16, *mut c_void, u32) -> *mut c_void;
type SetupDiEnumDeviceInterfacesFn =
    unsafe extern "system" fn(*mut c_void, *mut c_void, *const WinGuid, u32, *mut SpInterfaceData) -> i32;
type SetupDiGetDeviceInterfaceDetailWFn = unsafe extern "system" fn(
    *mut c_void,
    *mut SpInterfaceData,
    *mut u8,
    u32,
    *mut u32,
    *mut c_void,
) -> i32;
type SetupDiDestroyDeviceInfoListFn = unsafe extern "system" fn(*mut c_void) -> i32;
type HidDGetHidGuidFn = unsafe extern "system" fn(*mut WinGuid);
type HidDGetAttributesFn = unsafe extern "system" fn(*mut c_void, *mut HidAttributes) -> u8;
type CreateFileWFn = unsafe extern "system" fn(
    *const u16,
    u32,
    u32,
    *const c_void,
    u32,
    u32,
    *mut c_void,
) -> *mut c_void;
type ReadFileFn =
    unsafe extern "system" fn(*mut c_void, *mut c_void, u32, *mut u32, *mut WinOverlapped) -> i32;
type GetOverlappedResultFn =
    unsafe extern "system" fn(*mut c_void, *mut WinOverlapped, *mut u32, i32) -> i32;
type CancelIoExFn = unsafe extern "system" fn(*mut c_void, *mut WinOverlapped) -> i32;
type CreateEventWFn = unsafe extern "system" fn(*const c_void, i32, i32, *const u16) -> *mut c_void;
type ResetEventFn = unsafe extern "system" fn(*mut c_void) -> i32;
type WaitForSingleObjectFn = unsafe extern "system" fn(*mut c_void, u32) -> u32;
type CloseHandleFn = unsafe extern "system" fn(*mut c_void) -> i32;

struct Ffi {
    setup_di_get_class_devs_w: SetupDiGetClassDevsWFn,
    setup_di_enum_device_interfaces: SetupDiEnumDeviceInterfacesFn,
    setup_di_get_device_interface_detail_w: SetupDiGetDeviceInterfaceDetailWFn,
    setup_di_destroy_device_info_list: SetupDiDestroyDeviceInfoListFn,
    hid_d_get_hid_guid: HidDGetHidGuidFn,
    hid_d_get_attributes: HidDGetAttributesFn,
    create_file_w: CreateFileWFn,
    read_file: ReadFileFn,
    get_overlapped_result: GetOverlappedResultFn,
    cancel_io_ex: Option<CancelIoExFn>,
    create_event_w: CreateEventWFn,
    reset_event: ResetEventFn,
    wait_for_single_object: WaitForSingleObjectFn,
    close_handle: CloseHandleFn,
}

fn proc_addr(h_module: *mut c_void, name: &[u8]) -> usize {
    if h_module.is_null() || name.last().copied() != Some(0) {
        return 0;
    }
    unsafe { GetProcAddress(h_module, name.as_ptr()).map_or(0, |f| f as usize) }
}

fn load_system_dll_wide(file_name: &str) -> *mut c_void {
    let mut wide: Vec<u16> = file_name.encode_utf16().collect();
    wide.push(0);
    unsafe { LoadLibraryW(wide.as_ptr()) }
}

impl Ffi {
    fn load() -> Option<Self> {
        let k32 = unsafe { GetModuleHandleA(b"kernel32.dll\0".as_ptr()) };
        if k32.is_null() {
            return None;
        }
        let setup = load_system_dll_wide("setupapi.dll");
        let hid = load_system_dll_wide("hid.dll");
        if setup.is_null() || hid.is_null() {
            return None;
        }

        macro_rules! req {
            ($h:expr, $n:expr, $ty:ty) => {{
                let a = proc_addr($h, $n);
                if a == 0 {
                    return None;
                }
                unsafe { std::mem::transmute::<usize, $ty>(a) }
            }};
        }

        let k32_h = k32 as *mut c_void;
        let setup_h = setup as *mut c_void;
        let hid_h = hid as *mut c_void;

        let cancel_addr = proc_addr(k32_h, b"CancelIoEx\0");
        let cancel_io_ex = if cancel_addr != 0 {
            Some(unsafe { std::mem::transmute::<usize, CancelIoExFn>(cancel_addr) })
        } else {
            None
        };

        Some(Self {
            setup_di_get_class_devs_w: req!(setup_h, b"SetupDiGetClassDevsW\0", SetupDiGetClassDevsWFn),
            setup_di_enum_device_interfaces: req!(
                setup_h,
                b"SetupDiEnumDeviceInterfaces\0",
                SetupDiEnumDeviceInterfacesFn
            ),
            setup_di_get_device_interface_detail_w: req!(
                setup_h,
                b"SetupDiGetDeviceInterfaceDetailW\0",
                SetupDiGetDeviceInterfaceDetailWFn
            ),
            setup_di_destroy_device_info_list: req!(
                setup_h,
                b"SetupDiDestroyDeviceInfoList\0",
                SetupDiDestroyDeviceInfoListFn
            ),
            hid_d_get_hid_guid: req!(hid_h, b"HidD_GetHidGuid\0", HidDGetHidGuidFn),
            hid_d_get_attributes: req!(hid_h, b"HidD_GetAttributes\0", HidDGetAttributesFn),
            create_file_w: req!(k32_h, b"CreateFileW\0", CreateFileWFn),
            read_file: req!(k32_h, b"ReadFile\0", ReadFileFn),
            get_overlapped_result: req!(k32_h, b"GetOverlappedResult\0", GetOverlappedResultFn),
            cancel_io_ex,
            create_event_w: req!(k32_h, b"CreateEventW\0", CreateEventWFn),
            reset_event: req!(k32_h, b"ResetEvent\0", ResetEventFn),
            wait_for_single_object: req!(k32_h, b"WaitForSingleObject\0", WaitForSingleObjectFn),
            close_handle: req!(k32_h, b"CloseHandle\0", CloseHandleFn),
        })
    }
}

/// Politique de publication pure et deterministe (testable sans horloge reelle) :
/// - toute pression de bouton (changement de mask ou de gachette) publie IMMEDIATEMENT (0 ms ajoute) ;
/// - les sticks / keepalive publient au plus a 125 Hz (8 ms), bien en dessous du TTL 500 ms de RawHID.
struct FeedThrottle {
    last_pub_ms: u64,
    last_mask: u32,
    last_trigs: u16,
}

impl FeedThrottle {
    const fn new() -> Self {
        Self {
            last_pub_ms: 0,
            last_mask: 0,
            last_trigs: 0,
        }
    }

    fn should_publish(&mut self, now_ms: u64, mask: u32, lt: u8, rt: u8) -> bool {
        let trigs = u16::from(lt) | (u16::from(rt) << 8);
        if self.last_pub_ms == 0 || mask != self.last_mask || trigs != self.last_trigs {
            self.last_pub_ms = now_ms;
            self.last_mask = mask;
            self.last_trigs = trigs;
            return true;
        }
        if now_ms.saturating_sub(self.last_pub_ms) >= KEEPALIVE_PUBLISH_MS {
            self.last_pub_ms = now_ms;
            return true;
        }
        false
    }
}

struct HidSlot {
    handle: *mut c_void,
    event: *mut c_void,
    kind: SonyHidKind,
    path_key: String,
    ov: WinOverlapped,
    buf: [u8; READ_BUFFER_LEN],
    reading: bool,
    throttle: FeedThrottle,
    first_report_logged: bool,
    last_chord_log_ms: u64,
}

impl HidSlot {
    fn new_empty() -> Self {
        Self {
            handle: std::ptr::null_mut(),
            event: std::ptr::null_mut(),
            kind: SonyHidKind::None,
            path_key: String::new(),
            ov: WinOverlapped {
                internal: 0,
                internal_high: 0,
                offset: 0,
                offset_high: 0,
                h_event: std::ptr::null_mut(),
            },
            buf: [0u8; READ_BUFFER_LEN],
            reading: false,
            throttle: FeedThrottle::new(),
            first_report_logged: false,
            last_chord_log_ms: 0,
        }
    }
}

#[derive(PartialEq, Eq)]
enum OpenOutcome {
    Opened,
    NonSony,
    Failed,
}

fn close_slot(ffi: &Ffi, slot: &mut HidSlot) {
    if slot.handle.is_null() {
        slot.reading = false;
        slot.kind = SonyHidKind::None;
        return;
    }
    let h = slot.handle;
    if slot.reading {
        if let Some(cancel) = ffi.cancel_io_ex {
            unsafe { cancel(h, &mut slot.ov) };
        }
        if !slot.event.is_null() {
            unsafe { (ffi.wait_for_single_object)(slot.event, 600) };
        }
        let mut ignored = 0u32;
        unsafe { (ffi.get_overlapped_result)(h, &mut slot.ov, &mut ignored, 0) };
        slot.reading = false;
    }
    if !slot.event.is_null() {
        unsafe { (ffi.close_handle)(slot.event) };
        slot.event = std::ptr::null_mut();
    }
    unsafe { (ffi.close_handle)(h) };
    slot.handle = std::ptr::null_mut();
    slot.kind = SonyHidKind::None;
    slot.path_key.clear();
}

fn open_slot(ffi: &Ffi, slot: &mut HidSlot, wide_path: &[u16], path_key: &str) -> OpenOutcome {
    if !slot.handle.is_null() || wide_path.is_empty() {
        return OpenOutcome::Failed;
    }
    let h = unsafe {
        (ffi.create_file_w)(
            wide_path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        )
    };
    if h.is_null() || (h as usize) == INVALID_HANDLE_VALUE_USIZE {
        return OpenOutcome::Failed;
    }

    let mut attrs = HidAttributes {
        size: std::mem::size_of::<HidAttributes>() as u32,
        vendor_id: 0,
        product_id: 0,
        version_number: 0,
    };
    let ok_attrs = unsafe { (ffi.hid_d_get_attributes)(h, &mut attrs) };
    if ok_attrs == 0 {
        unsafe { (ffi.close_handle)(h) };
        return OpenOutcome::Failed;
    }
    let kind = classify_sony_vid_pid(u32::from(attrs.vendor_id), u32::from(attrs.product_id));
    if kind == SonyHidKind::None {
        unsafe { (ffi.close_handle)(h) };
        return OpenOutcome::NonSony;
    }

    let ev = unsafe { (ffi.create_event_w)(std::ptr::null(), 1, 0, std::ptr::null()) };
    if ev.is_null() || (ev as usize) == INVALID_HANDLE_VALUE_USIZE {
        unsafe { (ffi.close_handle)(h) };
        return OpenOutcome::Failed;
    }

    slot.handle = h;
    slot.event = ev;
    slot.kind = kind;
    slot.path_key = path_key.to_owned();
    slot.ov = WinOverlapped {
        internal: 0,
        internal_high: 0,
        offset: 0,
        offset_high: 0,
        h_event: ev,
    };
    slot.reading = false;
    slot.throttle = FeedThrottle::new();
    slot.first_report_logged = false;
    slot.last_chord_log_ms = 0;

    proxy_log(&format!(
        "[KARMA DX12] Direct Sony HID poller opened {} (VID=0x{:04X} PID=0x{:04X}) on own shared overlapped handle",
        if kind == SonyHidKind::DualSense { "DualSense" } else { "DualShock4" },
        attrs.vendor_id,
        attrs.product_id
    ));
    OpenOutcome::Opened
}

fn deliver_report(slot: &mut HidSlot, bytes: usize, now_ms: u64) {
    if bytes == 0 || bytes > slot.buf.len() {
        return;
    }
    if let Some(p) = parse_sony_hid_report(slot.kind, &slot.buf[..bytes]) {
        if slot.throttle.should_publish(now_ms, p.mask, p.lt, p.rt) {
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
            if !slot.first_report_logged {
                slot.first_report_logged = true;
                proxy_log(&format!(
                    "[KARMA DX12] Direct Sony HID first parsed input report OK (len={}B mask=0x{:04X}) -> RawHID backend active",
                    bytes, p.mask
                ));
            }
            if (p.mask & 0x0880) == 0x0880
                && (slot.last_chord_log_ms == 0 || now_ms.saturating_sub(slot.last_chord_log_ms) >= 600)
            {
                slot.last_chord_log_ms = now_ms;
                proxy_log(&format!(
                    "[KARMA DX12] Direct Sony HID R1 + D-Pad Down chord observed (mask=0x{:04X})",
                    p.mask
                ));
            }
        }
    }
}

fn start_overlapped_read(ffi: &Ffi, slot: &mut HidSlot, now_ms: u64) {
    if slot.handle.is_null() || slot.reading {
        return;
    }
    unsafe { (ffi.reset_event)(slot.event) };
    slot.ov.internal = 0;
    slot.ov.internal_high = 0;
    slot.ov.offset = 0;
    slot.ov.offset_high = 0;
    slot.ov.h_event = slot.event;

    let buf_ptr = slot.buf.as_mut_ptr() as *mut c_void;
    let buf_len = slot.buf.len() as u32;
    let ok = unsafe { (ffi.read_file)(slot.handle, buf_ptr, buf_len, std::ptr::null_mut(), &mut slot.ov) };
    if ok != 0 {
        let mut n = 0u32;
        let got = unsafe { (ffi.get_overlapped_result)(slot.handle, &mut slot.ov, &mut n, 0) };
        if got != 0 {
            deliver_report(slot, n as usize, now_ms);
            return;
        }
        // get_overlapped_result failed right after sync completion (rare) -> close cleanly
        close_slot(ffi, slot);
        return;
    }
    let err = unsafe { windows_sys::Win32::Foundation::GetLastError() };
    if err == ERROR_IO_PENDING {
        slot.reading = true;
    } else {
        close_slot(ffi, slot);
    }
}

fn poll_completed_reads(ffi: &Ffi, slot: &mut HidSlot, now_ms: u64) {
    if !slot.reading || slot.handle.is_null() || slot.event.is_null() {
        return;
    }
    let wr = unsafe { (ffi.wait_for_single_object)(slot.event, 0) };
    if wr != WAIT_OBJECT_0 {
        return;
    }
    slot.reading = false;
    let mut n = 0u32;
    let got = unsafe { (ffi.get_overlapped_result)(slot.handle, &mut slot.ov, &mut n, 0) };
    if got == 0 {
        close_slot(ffi, slot);
        return;
    }
    deliver_report(slot, n as usize, now_ms);
}

fn enumerate_hid_paths(ffi: &Ffi, hid_guid: &WinGuid, now_ms: u64) -> Vec<(String, Vec<u16>)> {
    let mut out: Vec<(String, Vec<u16>)> = Vec::new();
    let mut n_enum_ok = 0u32;
    let mut n_detail_ok = 0u32;
    let set = unsafe {
        (ffi.setup_di_get_class_devs_w)(
            hid_guid,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if set.is_null() || (set as usize) == INVALID_HANDLE_VALUE_USIZE {
        return out;
    }

    // Windows x64 attend classiquement cbSize=8 (sizeof struct alignee) et certains builds acceptent 6 :
    // on essaie les deux pour etre compatible partout (jamais de skip silencieux de tout le periphetique).
    let cb_candidates: [u32; 2] = if cfg!(target_pointer_width = "32") { [5, 6] } else { [8, 6] };

    for idx in 0..128u32 {
        let mut iface = SpInterfaceData {
            cb_size: std::mem::size_of::<SpInterfaceData>() as u32,
            interface_class_guid: *hid_guid,
            flags: 0,
            reserved: std::ptr::null_mut(),
        };
        let ok_enum = unsafe {
            (ffi.setup_di_enum_device_interfaces)(
                set,
                std::ptr::null_mut(),
                hid_guid,
                idx,
                &mut iface,
            )
        };
        if ok_enum == 0 {
            break;
        }
        n_enum_ok += 1;

        let mut required: u32 = 0;
        unsafe {
            (ffi.setup_di_get_device_interface_detail_w)(
                set,
                &mut iface,
                std::ptr::null_mut(),
                0,
                &mut required,
                std::ptr::null_mut(),
            )
        };
        if required < 8 || required > 8192 {
            continue;
        }

        let mut found_wide: Option<Vec<u16>> = None;
        for &cb_size in &cb_candidates {
            let mut buf = vec![0u8; required as usize];
            if let Some(cb) = buf.get_mut(0..4) {
                cb.copy_from_slice(&cb_size.to_le_bytes());
            }
            let ok_det = unsafe {
                (ffi.setup_di_get_device_interface_detail_w)(
                    set,
                    &mut iface,
                    buf.as_mut_ptr(),
                    required,
                    &mut required,
                    std::ptr::null_mut(),
                )
            };
            if ok_det == 0 {
                continue;
            }
            let base_ptr = buf.as_ptr() as usize + 4;
            let max_chars = (buf.len().saturating_sub(4)) / 2;
            let mut chars: Vec<u16> = Vec::with_capacity(max_chars.min(1024));
            for i in 0..max_chars.min(2048) {
                let cu = unsafe { std::ptr::read_unaligned((base_ptr as *const u16).add(i)) };
                if cu == 0 {
                    break;
                }
                chars.push(cu);
            }
            if !chars.is_empty() {
                found_wide = Some(chars);
                break;
            }
        }
        let Some(mut wide) = found_wide else {
            continue;
        };
        n_detail_ok += 1;
        let key = String::from_utf16_lossy(&wide).to_lowercase();
        wide.push(0);
        out.push((key, wide));
    }

    unsafe { (ffi.setup_di_destroy_device_info_list)(set) };
    if out.is_empty() || now_ms < 15_000 {
        let prev = LAST_ENUM_WARN_MS.load(Ordering::Relaxed);
        if now_ms < 15_000 || now_ms.saturating_sub(prev) >= 15_000 {
            LAST_ENUM_WARN_MS.store(now_ms, Ordering::Relaxed);
            proxy_log(&format!(
                "[KARMA DX12] Direct Sony HID scan interfaces_enum_ok={} detail_ok={} paths_kept={}",
                n_enum_ok,
                n_detail_ok,
                out.len()
            ));
        }
    }
    out
}

fn rescan_devices(
    ffi: &Ffi,
    hid_guid: &WinGuid,
    slots: &mut [HidSlot],
    non_sony_paths: &mut HashSet<String>,
    now_ms: u64,
) {
    let paths = enumerate_hid_paths(ffi, hid_guid, now_ms);
    for (key, wide) in paths {
        if non_sony_paths.contains(&key) {
            continue;
        }
        let already_open = slots
            .iter()
            .any(|s| !s.handle.is_null() && s.path_key.eq_ignore_ascii_case(&key));
        if already_open {
            continue;
        }
        let Some(free_slot) = slots.iter_mut().find(|s| s.handle.is_null()) else {
            break;
        };
        match open_slot(ffi, free_slot, &wide, &key) {
            OpenOutcome::Opened => {}
            OpenOutcome::NonSony => {
                if non_sony_paths.len() < 1024 {
                    non_sony_paths.insert(key);
                }
            }
            OpenOutcome::Failed => {}
        }
    }
}

fn direct_sony_hid_thread_main(ffi: Ffi) {
    let mut hid_guid = WinGuid {
        data1: 0,
        data2: 0,
        data3: 0,
        data4: [0u8; 8],
    };
    unsafe { (ffi.hid_d_get_hid_guid)(&mut hid_guid) };

    proxy_log(
        "[KARMA DX12] Direct Sony HID poller thread started (hook-independent DualSense/DS4 IAT-free path)",
    );

    let mut slots: Vec<HidSlot> = (0..SLOT_COUNT).map(|_| HidSlot::new_empty()).collect();
    let mut non_sony_paths: HashSet<String> = HashSet::new();
    let t0 = Instant::now();
    let mut last_scan_ms: i64 = -10_000;

    loop {
        let now_ms = t0.elapsed().as_millis() as u64;

        if !karma_dx12::config::controller_support_enabled() {
            std::thread::sleep(Duration::from_millis(200));
            last_scan_ms = -10_000;
            continue;
        }

        for slot in &mut slots {
            poll_completed_reads(&ffi, slot, now_ms);
            start_overlapped_read(&ffi, slot, now_ms);
        }

        let open_count = slots.iter().filter(|s| !s.handle.is_null()).count();
        let due = now_ms as i64 - last_scan_ms
            >= if open_count == 0 {
                RESCAN_WHEN_EMPTY_MS as i64
            } else {
                RESCAN_WHEN_PARTIAL_MS as i64
            };
        if due {
            last_scan_ms = now_ms as i64;
            rescan_devices(&ffi, &hid_guid, &mut slots, &mut non_sony_paths, now_ms);
        }

        // Cadence: 3 ms quand au moins une manette est ouverte (latence combo <= 3 ms + 8 ms poll KARMA),
        // 25 ms quand aucune manette n'est ouverte (quasi zero CPU en attente).
        std::thread::sleep(Duration::from_millis(if open_count == 0 { 25 } else { 3 }));
    }
}

/// Appele exclusivement HORS DllMain (scan IAT post-chargement / premier Present).
/// Respecte Keyboard-Only Mode (`controller_support = false`). Opt-out possible via
/// variable d'environnement `KARMA_DISABLE_DIRECT_SONY_HID=1`.
pub fn ensure_started() {
    if std::env::var("KARMA_DISABLE_DIRECT_SONY_HID")
        .ok()
        .as_deref()
        .is_some_and(|v| v.trim() == "1")
    {
        return;
    }
    if !karma_dx12::config::controller_support_enabled() {
        return;
    }
    if DIRECT_SONY_HID_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(ffi) = Ffi::load() else {
        proxy_log("[KARMA DX12] Direct Sony HID poller disabled: kernel32/setupapi/hid functions unavailable");
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("karma-direct-sony-hid".into())
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            direct_sony_hid_thread_main(ffi);
        });
    if let Err(e) = spawned {
        proxy_log(&format!(
            "[KARMA DX12] Direct Sony HID poller thread spawn failed: {}",
            e
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_sony_hid_win32_abi_struct_sizes_match_x64() {
        assert_eq!(std::mem::size_of::<WinGuid>(), 16);
        assert_eq!(std::mem::size_of::<HidAttributes>(), 12);
        assert_eq!(std::mem::size_of::<WinOverlapped>(), 32);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(std::mem::size_of::<SpInterfaceData>(), 32);
    }

    #[test]
    fn direct_sony_hid_r1_down_decodes_0x0880_on_usb_bt_short_and_bt_extended() {
        // USB 64B : b0 index 8 (hat bas = 4 -> D-Pad Down), b1 index 9 (0x02 -> R1)
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[8] = 0x04;
        usb[9] = 0x02;
        let p_usb = parse_sony_hid_report(SonyHidKind::DualSense, &usb).expect("USB R1+Down report");
        assert_eq!(p_usb.mask & 0x0880, 0x0880);

        // BT court 10B : b0 index 5, b1 index 6
        let mut bt10 = [0u8; 10];
        bt10[0] = 0x01;
        bt10[5] = 0x04;
        bt10[6] = 0x02;
        let p_bt10 = parse_sony_hid_report(SonyHidKind::DualSense, &bt10).expect("BT10 R1+Down report");
        assert_eq!(p_bt10.mask & 0x0880, 0x0880);

        // BT etendu 78B (0x31) : b0 index 9, b1 index 10
        let mut bt78 = [0u8; 78];
        bt78[0] = 0x31;
        bt78[1] = 0x01;
        bt78[2] = 128;
        bt78[9] = 0x04;
        bt78[10] = 0x02;
        let p_bt78 = parse_sony_hid_report(SonyHidKind::DualSense, &bt78).expect("BT78 R1+Down report");
        assert_eq!(p_bt78.mask & 0x0880, 0x0880);

        // Verifier le mapping L1/R1 croix/rond cohérent avec le pipeline KARMA
        let mut combo = [0u8; 64];
        combo[0] = 0x01;
        combo[8] = 0x08 | 0x20; // hat neutre (8) + Cross (bit 5 -> bridge 0x0004)
        combo[9] = 0x01; // L1 -> 0x0400
        let pc = parse_sony_hid_report(SonyHidKind::DualSense, &combo).expect("Cross+L1");
        assert_eq!(pc.mask, 0x0400 | 0x0004);
    }

    #[test]
    fn direct_sony_hid_vid_pid_allowlist_rejects_non_gamepads() {
        assert_eq!(classify_sony_vid_pid(0x054C, 0x0CE6), SonyHidKind::DualSense);
        assert_eq!(classify_sony_vid_pid(0x054C, 0x0DF2), SonyHidKind::DualSense);
        assert_eq!(classify_sony_vid_pid(0x054C, 0x05C4), SonyHidKind::DualShock4);
        assert_eq!(classify_sony_vid_pid(0x054C, 0x9999), SonyHidKind::None);
        assert_eq!(classify_sony_vid_pid(0x045E, 0x0B12), SonyHidKind::None);
    }

    #[test]
    fn feed_throttle_publishes_buttons_instantly_and_caps_keepalive_at_125hz() {
        let mut th = FeedThrottle::new();
        // Premier echantillon : publie immediatement
        assert!(th.should_publish(1000, 0, 0, 0));
        // Meme etat 2 ms plus tard : pas encore (keepalive 8 ms)
        assert!(!th.should_publish(1002, 0, 0, 0));
        // Appui bouton R1 a 1 ms d'intervalle : publie IMMEDIATEMENT
        assert!(th.should_publish(1003, 0x0800, 0, 0));
        // Appui D-Pad Down en plus de R1 (combo 0x0880) 1 ms apres : publie IMMEDIATEMENT
        assert!(th.should_publish(1004, 0x0880, 0, 0));
        // Relachement combo a 1 ms : publie IMMEDIATEMENT (pas de bouton bloque !)
        assert!(th.should_publish(1005, 0, 0, 0));
        // Keepalive : dernier envoi etait a 1005 ; a 1012 (7 ms plus tard) on saute ; a 1013 (8 ms) on publie
        assert!(!th.should_publish(1012, 0, 0, 0));
        assert!(th.should_publish(1013, 0, 0, 0));
    }
}
