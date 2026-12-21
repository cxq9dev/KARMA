#![cfg(all(windows, target_arch = "x86_64"))]

use std::ffi::c_void;
use std::path::PathBuf;

use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_FENCE_FLAG_NONE,
    D3D12CreateDevice, ID3D12CommandQueue, ID3D12Device, ID3D12Fence,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_UNSPECIFIED, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_PRESENT_PARAMETERS, DXGI_PRESENT_TEST, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
    IDXGIFactory4, IDXGISwapChain1, IDXGISwapChain3,
};
use windows::core::{GUID, HRESULT, Interface};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WS_OVERLAPPEDWINDOW, WNDCLASSW,
};

fn flush_queue(device: &ID3D12Device, queue: &ID3D12CommandQueue) {
    unsafe {
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("CreateFence");
        let ev = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
        queue.Signal(&fence, 1).expect("Signal");
        if fence.GetCompletedValue() < 1 {
            fence.SetEventOnCompletion(1, HANDLE(ev)).expect("SetEventOnCompletion");
            WaitForSingleObject(ev, INFINITE);
        }
        CloseHandle(ev);
    }
}

#[test]
fn live_dxgi_proxy_loads_forwards_and_presents_dx12_swapchain() {
    // Locate the built `dxgi.dll` in target/{release,debug}.
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir.parent().unwrap();
    let dll_path = [
        root.join("target").join("release").join("dxgi.dll"),
        root.join("target").join("debug").join("dxgi.dll"),
    ]
    .into_iter()
    .find(|p| p.is_file());
    let Some(dll_path) = dll_path else {
        eprintln!("Skipping live dxgi.dll test (build proxy first with `cargo build`).");
        return;
    };

    // Point KARMA_DX12_DIR to a temp folder with `display_fps = true` + `display_telemetry = true`
    // + `vision_preset = 2` (Thermal FLIR) so BOTH Vision Hax Post-FX and the KARMA DX12 overlay
    // execute on real GPU backbuffers across SDR, BGRA, HDR10, and scRGB FP16 swapchains!
    let tmp = std::env::temp_dir().join(format!("karma_proxy_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let _ = std::fs::write(
        tmp.join("karmaConfig.ini"),
        "display_fps = true\ndisplay_telemetry = true\nvision_preset = 2\n",
    );
    unsafe {
        std::env::set_var("KARMA_DX12_DIR", &tmp);
    }

    let wide: Vec<u16> = dll_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let hmod = unsafe { LoadLibraryW(wide.as_ptr()) };
    assert!(!hmod.is_null(), "LoadLibraryW failed for {:?}", dll_path);

    // 1. Verify pass-through export trampoline works cleanly before/after factory creation.
    let p_decl = unsafe { GetProcAddress(hmod, b"DXGIDeclareAdapterRemovalSupport\0".as_ptr()) };
    assert!(p_decl.is_some(), "DXGIDeclareAdapterRemovalSupport export missing");
    let decl_fn: unsafe extern "system" fn() -> HRESULT =
        unsafe { std::mem::transmute(p_decl.unwrap()) };
    let _ = unsafe { decl_fn() };

    // 2. Call our proxy's CreateDXGIFactory2 to obtain a hooked IDXGIFactory4.
    let p_fac2 = unsafe { GetProcAddress(hmod, b"CreateDXGIFactory2\0".as_ptr()) };
    assert!(p_fac2.is_some(), "CreateDXGIFactory2 export missing");
    let create_fac2: unsafe extern "system" fn(u32, *const GUID, *mut *mut c_void) -> HRESULT =
        unsafe { std::mem::transmute(p_fac2.unwrap()) };

    let mut fac_raw: *mut c_void = std::ptr::null_mut();
    let hr = unsafe { create_fac2(0, &IDXGIFactory4::IID, &mut fac_raw) };
    assert!(hr.is_ok() && !fac_raw.is_null(), "CreateDXGIFactory2 failed: {hr:?}");
    let factory: IDXGIFactory4 = unsafe { IDXGIFactory4::from_raw(fac_raw) };

    // 3. Create real DX12 device + direct command queue (skip gracefully on headless machines).
    let mut dev_opt: Option<ID3D12Device> = None;
    if unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut dev_opt) }.is_err() {
        eprintln!("Skipping live GPU swapchain check (no DX12 adapter available).");
        let _ = std::fs::remove_dir_all(&tmp);
        return;
    }
    let device = dev_opt.unwrap();
    let queue: ID3D12CommandQueue = unsafe {
        device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            ..Default::default()
        })
    }
    .expect("CreateCommandQueue");

    // 4. Create a hidden Win32 window & DX12 swapchain through our hooked factory.
    let cls_name: Vec<u16> = "KARMADxgiProxyTestWnd\0".encode_utf16().collect();
    let wc = WNDCLASSW {
        lpfnWndProc: Some(DefWindowProcW),
        lpszClassName: cls_name.as_ptr(),
        ..Default::default()
    };
    unsafe { RegisterClassW(&wc) };
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls_name.as_ptr(),
            cls_name.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            640,
            360,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    assert!(!hwnd.is_null(), "CreateWindowExW failed");

    let make_sc = |q: &ID3D12CommandQueue, fmt: DXGI_FORMAT| -> IDXGISwapChain1 {
        let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: 640,
            Height: 360,
            Format: fmt,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_UNSPECIFIED,
            ..Default::default()
        };
        unsafe { factory.CreateSwapChainForHwnd(q, HWND(hwnd), &sc_desc, None, None) }
            .unwrap_or_else(|e| panic!("CreateSwapChainForHwnd ({fmt:?}) failed: {e:?}"))
    };

    // 5a. Standard SDR R8G8B8A8_UNORM + Present + DXGI_PRESENT_TEST + ResizeBuffers!
    {
        let sc = make_sc(&queue, DXGI_FORMAT_R8G8B8A8_UNORM);
        for i in 0..4 {
            let phr = unsafe { sc.Present(0, DXGI_PRESENT(0)) };
            assert!(phr.is_ok(), "SDR Present #{i} failed: {phr:?}");
        }
        let thr = unsafe { sc.Present(0, DXGI_PRESENT_TEST) };
        assert!(thr.is_ok(), "DXGI_PRESENT_TEST failed: {thr:?}");
        let rhr = unsafe { sc.ResizeBuffers(2, 800, 450, DXGI_FORMAT_R8G8B8A8_UNORM, Default::default()) };
        assert!(rhr.is_ok(), "ResizeBuffers failed: {rhr:?}");
        for i in 0..3 {
            let phr = unsafe { sc.Present(0, DXGI_PRESENT(0)) };
            assert!(phr.is_ok(), "Post-resize Present #{i} failed: {phr:?}");
        }
        flush_queue(&device, &queue);
    }

    // 5b. BGRA SDR + Present1!
    {
        let sc = make_sc(&queue, DXGI_FORMAT_B8G8R8A8_UNORM);
        let pp = DXGI_PRESENT_PARAMETERS::default();
        for i in 0..3 {
            let phr = unsafe { sc.Present1(0, DXGI_PRESENT(0), &pp) };
            assert!(phr.is_ok(), "BGRA Present1 #{i} failed: {phr:?}");
        }
        flush_queue(&device, &queue);
    }

    // 5c. HDR10 R10G10B10A2_UNORM + IDXGISwapChain3::ResizeBuffers1!
    {
        let sc = make_sc(&queue, DXGI_FORMAT_R10G10B10A2_UNORM);
        let sc3: IDXGISwapChain3 = sc.cast().expect("cast IDXGISwapChain3");
        for i in 0..3 {
            let phr = unsafe { sc3.Present(0, DXGI_PRESENT(0)) };
            assert!(phr.is_ok(), "HDR10 Present #{i} failed: {phr:?}");
        }
        let masks = [0u32, 0u32];
        let q_unk: windows::core::IUnknown = queue.cast().expect("queue IUnknown");
        let queues = [Some(q_unk.clone()), Some(q_unk)];
        let rhr = unsafe {
            sc3.ResizeBuffers1(
                2,
                800,
                450,
                DXGI_FORMAT_R10G10B10A2_UNORM,
                Default::default(),
                masks.as_ptr(),
                queues.as_ptr(),
            )
        };
        assert!(rhr.is_ok(), "HDR10 ResizeBuffers1 failed: {rhr:?}");
        for i in 0..3 {
            let phr = unsafe { sc3.Present(0, DXGI_PRESENT(0)) };
            assert!(phr.is_ok(), "HDR10 post-ResizeBuffers1 Present #{i} failed: {phr:?}");
        }
        flush_queue(&device, &queue);
    }

    // 5d. scRGB FP16 HDR on a SECOND independent ID3D12Device (proves multi-device safety)!
    {
        let mut dev2_opt: Option<ID3D12Device> = None;
        unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut dev2_opt) }
            .expect("second D3D12CreateDevice");
        let dev2 = dev2_opt.unwrap();
        let queue2: ID3D12CommandQueue = unsafe {
            dev2.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })
        }
        .expect("second CreateCommandQueue");
        let sc = make_sc(&queue2, DXGI_FORMAT_R16G16B16A16_FLOAT);
        for i in 0..4 {
            let phr = unsafe { sc.Present(0, DXGI_PRESENT(0)) };
            assert!(phr.is_ok(), "FP16 scRGB multi-device Present #{i} failed: {phr:?}");
        }
        flush_queue(&dev2, &queue2);
    }

    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
