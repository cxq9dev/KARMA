//! Self-contained DirectX 12 fullscreen alpha-blended RGBA overlay pass.
//!
//! Draws a `DXGI_FORMAT_B8G8R8A8_UNORM` or `R8G8B8A8_UNORM` overlay texture over
//! any host swapchain backbuffer already in `D3D12_RESOURCE_STATE_RENDER_TARGET` state
//! using a single root descriptor table + 3-vertex fullscreen triangle (`DrawInstanced(3, 1, 0, 0)`).

#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
use windows::Win32::Graphics::Direct3D::{
    D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
#[cfg(windows)]
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
#[cfg(windows)]
use windows::Win32::Graphics::Direct3D12::*;
#[cfg(windows)]
use windows::Win32::Graphics::Dxgi::Common::*;
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryA};
#[cfg(windows)]
use windows::core::{HRESULT, PCSTR, s};

#[cfg(windows)]
type SerializeRootSigFn = unsafe extern "system" fn(
    *const D3D12_ROOT_SIGNATURE_DESC,
    D3D_ROOT_SIGNATURE_VERSION,
    *mut Option<ID3DBlob>,
    *mut Option<ID3DBlob>,
) -> HRESULT;

/// Dynamically resolves `d3d12.dll!D3D12SerializeRootSignature` at runtime (preferring an already
/// loaded `d3d12.dll` from the host/Agility SDK, falling back to `LoadLibraryA`) so `dxgi.dll` has
/// ZERO static import-table dependency on `d3d12.dll` at process startup!
#[cfg(windows)]
pub(crate) fn serialize_root_signature_dynamic(
    desc: &D3D12_ROOT_SIGNATURE_DESC,
    version: D3D_ROOT_SIGNATURE_VERSION,
) -> Option<ID3DBlob> {
    static FN_CACHE: OnceLock<Option<SerializeRootSigFn>> = OnceLock::new();
    let f = (*FN_CACHE.get_or_init(|| unsafe {
        let hmod = GetModuleHandleA(s!("d3d12.dll"))
            .or_else(|_| LoadLibraryA(s!("d3d12.dll")))
            .ok()?;
        let proc = GetProcAddress(hmod, s!("D3D12SerializeRootSignature"))?;
        Some(std::mem::transmute::<_, SerializeRootSigFn>(proc))
    }))?;
    let mut rs_blob: Option<ID3DBlob> = None;
    let mut err_blob: Option<ID3DBlob> = None;
    let hr = unsafe { f(desc, version, &mut rs_blob, &mut err_blob) };
    if hr.is_ok() { rs_blob } else { None }
}

/// 32-byte root constant payload (`b0`) for the fullscreen overlay quad pass:
/// drives premultiplied-alpha-safe 4K RCAS-style crisp scaling, aspect-safe 16:9 UV projection,
/// and HDR paper-white brightness scaling with zero extra VRAM or render-target copies!
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayQuadParams {
    pub inv_tex_w: f32,
    pub inv_tex_h: f32,
    pub sharp_strength: f32,
    pub hdr_gain: f32,
    pub uv_scale_x: f32,
    pub uv_scale_y: f32,
    pub uv_offset_x: f32,
    pub uv_offset_y: f32,
}

const _: () = assert!(std::mem::size_of::<OverlayQuadParams>() == 32);

/// User display & 4K presentation preferences forwarded lock-free to the DX12 quad pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayPresentOpts {
    /// `0 = Auto (>1080p)`, `1 = Always ON`, `2 = OFF`.
    pub crisp_4k_mode: u8,
    /// Preserve exact `16:9` UI aspect ratio on Ultrawide (`21:9`/`32:9`) & `16:10` monitors.
    pub aspect_safe_ui: bool,
    /// HDR paper-white UI brightness in nits (`100..=400`, default `200`).
    pub hdr_ui_nits: u16,
}

impl Default for OverlayPresentOpts {
    fn default() -> Self {
        Self {
            crisp_4k_mode: 0,
            aspect_safe_ui: true,
            hdr_ui_nits: 200,
        }
    }
}

/// Computes the `(uv_scale_x, uv_scale_y, uv_offset_x, uv_offset_y)` affine UV transform mapping
/// normalized screen UVs `[0, 1]^2` into the logical `1920x1080` (`16:9`) overlay canvas.
/// Shared verbatim between `d3d12_quad.rs` HLSL and `lib.rs::map_client_point_to_canvas_with_aspect`
/// so mouse hover & clicks remain 100% pixel-exact across 4K, 16:10, 21:9, and 32:9 displays!
#[inline]
pub fn compute_overlay_uv_transform(
    back_w: u32,
    back_h: u32,
    aspect_safe_ui: bool,
) -> (f32, f32, f32, f32) {
    if !aspect_safe_ui || back_w == 0 || back_h == 0 {
        return (1.0, 1.0, 0.0, 0.0);
    }
    let canvas_aspect = 1920.0f32 / 1080.0f32;
    let screen_aspect = (back_w as f32) / (back_h as f32);
    if (screen_aspect - canvas_aspect).abs() < 0.015 {
        (1.0, 1.0, 0.0, 0.0)
    } else if screen_aspect > canvas_aspect {
        let sx = screen_aspect / canvas_aspect;
        let ox = 0.5 * (1.0 - sx);
        (sx, 1.0, ox, 0.0)
    } else {
        let sy = canvas_aspect / screen_aspect;
        let oy = 0.5 * (1.0 - sy);
        (1.0, sy, 0.0, oy)
    }
}

/// Builds the exact 32-byte `OverlayQuadParams` root constant struct for a given swapchain
/// backbuffer resolution, overlay texture dimensions `(tex_w, tex_h)`, normalized RTV format,
/// and user display options (`#40` native-DPI aware: Auto RCAS only runs when upscaling!).
#[cfg(windows)]
pub fn build_overlay_quad_params_for_tex(
    back_w: u32,
    back_h: u32,
    tex_w: u32,
    tex_h: u32,
    rtv_fmt: DXGI_FORMAT,
    opts: OverlayPresentOpts,
) -> OverlayQuadParams {
    let tw = tex_w.max(1);
    let th = tex_h.max(1);
    let sharp_strength = match opts.crisp_4k_mode {
        1 => 0.35,
        2 => 0.0,
        _ => {
            if back_h > th {
                0.35
            } else {
                0.0
            }
        }
    };
    let nits = f32::from(opts.hdr_ui_nits.clamp(100, 400));
    let norm = normalize_rtv_format(rtv_fmt);
    let hdr_gain = match norm {
        DXGI_FORMAT_R16G16B16A16_FLOAT => nits / 80.0,
        DXGI_FORMAT_R10G10B10A2_UNORM => (0.80 + 0.20 * ((nits - 100.0) / 300.0)).clamp(0.80, 1.0),
        _ => 1.0,
    };
    let (uv_scale_x, uv_scale_y, uv_offset_x, uv_offset_y) =
        compute_overlay_uv_transform(back_w, back_h, opts.aspect_safe_ui);
    OverlayQuadParams {
        inv_tex_w: 1.0 / (tw as f32),
        inv_tex_h: 1.0 / (th as f32),
        sharp_strength,
        hdr_gain,
        uv_scale_x,
        uv_scale_y,
        uv_offset_x,
        uv_offset_y,
    }
}

/// Backwards-compatible helper assuming the classic `1920x1080` overlay texture dimensions.
#[cfg(windows)]
pub fn build_overlay_quad_params(
    back_w: u32,
    back_h: u32,
    rtv_fmt: DXGI_FORMAT,
    opts: OverlayPresentOpts,
) -> OverlayQuadParams {
    build_overlay_quad_params_for_tex(back_w, back_h, 1920, 1080, rtv_fmt, opts)
}

#[cfg(windows)]
const SHADER_SRC: &str = r#"
cbuffer OverlayParams : register(b0) {
    float inv_tex_w;
    float inv_tex_h;
    float sharp_strength;
    float hdr_gain;
    float uv_scale_x;
    float uv_scale_y;
    float uv_offset_x;
    float uv_offset_y;
};
Texture2D<float4> gOverlay : register(t0);
SamplerState gSamp : register(s0);

struct VSOut {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

VSOut VSMain(uint id : SV_VertexID) {
    VSOut o;
    float2 p = float2((id == 1) ? 3.0 : -1.0, (id == 2) ? -3.0 : 1.0);
    o.pos = float4(p, 0.0, 1.0);
    o.uv  = float2((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return o;
}

float4 PSMain(VSOut i) : SV_Target {
    float2 cu = i.uv * float2(uv_scale_x, uv_scale_y) + float2(uv_offset_x, uv_offset_y);
    if (cu.x < 0.0 || cu.x > 1.0 || cu.y < 0.0 || cu.y > 1.0) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }
    float4 c = gOverlay.Sample(gSamp, cu);
    if (sharp_strength > 0.001 && c.a > 0.004) {
        float4 n = gOverlay.Sample(gSamp, cu + float2(0.0, -inv_tex_h));
        float4 s = gOverlay.Sample(gSamp, cu + float2(0.0,  inv_tex_h));
        float4 e = gOverlay.Sample(gSamp, cu + float2( inv_tex_w, 0.0));
        float4 w = gOverlay.Sample(gSamp, cu + float2(-inv_tex_w, 0.0));
        float3 avg = 0.25 * (n.rgb + s.rgb + e.rgb + w.rgb);
        float3 hi  = c.rgb - avg;
        float3 mn  = min(c.rgb, min(min(n.rgb, s.rgb), min(e.rgb, w.rgb)));
        float3 mx  = max(c.rgb, max(max(n.rgb, s.rgb), max(e.rgb, w.rgb)));
        c.rgb = clamp(c.rgb + hi * sharp_strength, max(mn * 0.85, 0.0), min(mx * 1.15, c.a));
    }
    c.rgb *= hdr_gain;
    return c;
}
"#;

#[cfg(windows)]
const QUAD_RING: u32 = 8;

#[cfg(windows)]
struct QuadPipeline {
    root_sig: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    rtv_format: DXGI_FORMAT,
    srv_heap: ID3D12DescriptorHeap,
    rtv_heap: ID3D12DescriptorHeap,
    srv_step: u32,
    rtv_step: u32,
    next: u32,
    device_ptr: usize,
}

#[cfg(windows)]
unsafe impl Send for QuadPipeline {}

#[cfg(windows)]
static PIPELINE: Mutex<Vec<QuadPipeline>> = Mutex::new(Vec::new());

#[cfg(windows)]
static POSTFX_PIPELINE: Mutex<Vec<QuadPipeline>> = Mutex::new(Vec::new());

#[cfg(windows)]
struct ScratchCopy {
    tex: ID3D12Resource,
    width: u64,
    height: u32,
    format: DXGI_FORMAT,
    device_ptr: usize,
}

#[cfg(windows)]
unsafe impl Send for ScratchCopy {}

#[cfg(windows)]
static POSTFX_SCRATCH: Mutex<Vec<ScratchCopy>> = Mutex::new(Vec::new());
#[cfg(windows)]
static POSTFX_SCRATCH_LIVE: AtomicBool = AtomicBool::new(false);

/// Cached compiled DXBC shader bytecode (compiled once per process via `D3DCompile`,
/// avoiding repeated FXC stalls on SDR <-> HDR10 <-> scRGB format switches or device resets!).
#[cfg(windows)]
static QUAD_SHADER_CACHE: OnceLock<Option<(Vec<u8>, Vec<u8>)>> = OnceLock::new();
#[cfg(windows)]
static POSTFX_SHADER_CACHE: OnceLock<Option<(Vec<u8>, Vec<u8>)>> = OnceLock::new();

#[cfg(windows)]
const MAX_CACHED_PIPELINES_PER_DEV: usize = 8;
#[cfg(windows)]
const MAX_POSTFX_SCRATCH_PER_DEV: usize = 2;
/// Minimum Present count to hold capacity-evicted `QuadPipeline` / `ScratchCopy` COM objects
/// before dropping them without a blocking fence wait (`16` covers 2x-4x Frame Generation with
/// up to 6 in-flight host GPU submissions so PSOs/heaps/scratch textures are never dropped mid-frame).
#[cfg(windows)]
const RETIRE_DELAY_FRAMES: u64 = 16;

#[cfg(windows)]
static RETIRED_PIPELINES: Mutex<Vec<(u64, QuadPipeline)>> = Mutex::new(Vec::new());
#[cfg(windows)]
static RETIRED_SCRATCH: Mutex<Vec<(u64, ScratchCopy)>> = Mutex::new(Vec::new());
#[cfg(windows)]
static HAS_RETIRED_QUAD_RESOURCES: AtomicBool = AtomicBool::new(false);

/// Lock-free fast-path (`< 0.5 ns` when empty) drain of capacity-evicted pipelines/scratch
/// textures whose Frame-Generation-safe Present retirement deadline has passed.
#[cfg(windows)]
#[inline]
fn drain_retired_quad_resources(cur_frame: u64) {
    if !HAS_RETIRED_QUAD_RESOURCES.load(Ordering::Acquire) {
        return;
    }
    let pipes_empty = if let Ok(mut retired) = RETIRED_PIPELINES.try_lock() {
        if !retired.is_empty() {
            retired.retain(|(retire_at, _)| cur_frame < *retire_at);
        }
        retired.is_empty()
    } else {
        false
    };
    let (scratch_empty, scratch_drained_now) = if let Ok(mut retired) = RETIRED_SCRATCH.try_lock() {
        let was_non_empty = !retired.is_empty();
        if was_non_empty {
            retired.retain(|(retire_at, _)| cur_frame < *retire_at);
        }
        (retired.is_empty(), was_non_empty && retired.is_empty())
    } else {
        (false, false)
    };
    if pipes_empty && scratch_empty {
        HAS_RETIRED_QUAD_RESOURCES.store(false, Ordering::Release);
    }
    if scratch_drained_now
        && let Ok(active) = POSTFX_SCRATCH.try_lock()
        && active.is_empty()
    {
        POSTFX_SCRATCH_LIVE.store(false, Ordering::Release);
    }
}

/// Lock-free check (`< 0.3 ns`) for whether any Post-FX scratch texture currently holds VRAM.
#[cfg(windows)]
#[inline]
pub fn has_postfx_scratch() -> bool {
    POSTFX_SCRATCH_LIVE.load(Ordering::Relaxed)
}

/// Validates a swapchain backbuffer descriptor before binding to our single-sample (`Count == 1`)
/// 2D overlay/Post-FX PSOs or `CopyResource` (prevents `DXGI_ERROR_DEVICE_REMOVED` on MSAA / 0-dim targets).
#[cfg(windows)]
#[inline]
fn backbuffer_desc_valid_for_2d_pass(desc: &D3D12_RESOURCE_DESC) -> bool {
    desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.Width > 0
        && desc.Width <= 16_384
        && desc.Height > 0
        && desc.Height <= 16_384
        && desc.SampleDesc.Count <= 1
}

/// Releases old-resolution / old-format Post-FX scratch textures for `device_ptr` right after
/// `ctx.wait_idle()` and BEFORE `IDXGISwapChain::ResizeBuffers*` allocates new backbuffers,
/// immediately reclaiming 33-66 MB of VRAM on resolution / fullscreen / HDR switches!
#[cfg(windows)]
pub fn on_swapchain_resize(device_ptr: usize) {
    let active_non_empty = {
        let mut scratch = POSTFX_SCRATCH.lock().unwrap_or_else(|e| e.into_inner());
        scratch.retain(|s| s.device_ptr != device_ptr);
        !scratch.is_empty()
    };
    let retired_non_empty = {
        let mut retired = RETIRED_SCRATCH.lock().unwrap_or_else(|e| e.into_inner());
        retired.retain(|(_, s)| s.device_ptr != device_ptr);
        !retired.is_empty()
    };
    POSTFX_SCRATCH_LIVE.store(active_non_empty || retired_non_empty, Ordering::Release);
}

/// Releases ALL cached pipelines, descriptor heaps, and scratch textures associated with
/// `device_ptr` once its command queue has drained and no swapchains remain on it.
/// Prevents zombie `ID3D12Device` leaks and pointer-reuse (ABA) hazards on device recreation.
#[cfg(windows)]
pub fn release_device_resources(device_ptr: usize) {
    on_swapchain_resize(device_ptr);
    PIPELINE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|p| p.device_ptr != device_ptr);
    POSTFX_PIPELINE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|p| p.device_ptr != device_ptr);
    RETIRED_PIPELINES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(_, p)| p.device_ptr != device_ptr);
}

#[cfg(windows)]
const POSTFX_SHADER_SRC: &str = r#"
cbuffer PostFx : register(b0) {
    uint  mode;
    float strength;
    float exposure;
    float contrast;
    float saturation;
    float time_sec;
    float hdr_scrgb;
    float _pad1;
};
Texture2D<float4> gScene : register(t0);
SamplerState gSamp : register(s0);

struct VSOut {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

VSOut VSMain(uint id : SV_VertexID) {
    VSOut o;
    float2 p = float2((id == 1) ? 3.0 : -1.0, (id == 2) ? -3.0 : 1.0);
    o.pos = float4(p, 0.0, 1.0);
    o.uv  = float2((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return o;
}

float hash12(float2 p, float t) {
    return frac(sin(dot(p, float2(12.9898, 78.233)) + t * 37.719) * 43758.5453);
}

float3 flir_ironbow(float l) {
    l = saturate(l);
    if (l < 0.25) return lerp(float3(0.04, 0.03, 0.22), float3(0.36, 0.04, 0.56), l / 0.25);
    if (l < 0.55) return lerp(float3(0.36, 0.04, 0.56), float3(0.88, 0.14, 0.20), (l - 0.25) / 0.30);
    if (l < 0.82) return lerp(float3(0.88, 0.14, 0.20), float3(1.00, 0.72, 0.08), (l - 0.55) / 0.27);
    return lerp(float3(1.00, 0.72, 0.08), float3(1.00, 0.99, 0.90), (l - 0.82) / 0.18);
}

float4 PSMain(VSOut i) : SV_Target {
    float2 uv = i.uv;
    float s = saturate(strength);
    float3 col;
    if (mode == 8u) {
        float amp = 0.014 * s;
        float2 d = float2(
            sin(uv.y * 11.0 + time_sec * 2.4) * amp + cos(uv.x * 5.0 - time_sec * 1.6) * (amp * 0.45),
            cos(uv.x * 9.0 + time_sec * 2.1) * amp
        );
        float ca = 0.005 * s;
        col.r = gScene.Sample(gSamp, saturate(uv + d + float2(ca, 0.0))).r;
        col.g = gScene.Sample(gSamp, saturate(uv + d)).g;
        col.b = gScene.Sample(gSamp, saturate(uv + d - float2(ca, 0.0))).b;
    } else {
        col = gScene.Sample(gSamp, uv).rgb;
    }

    float hdr_peak = 1.0;
    if (hdr_scrgb > 0.5) {
        hdr_peak = max(max(col.r, col.g), max(col.b, 1.0));
        col /= hdr_peak;
    }

    col = saturate((col * exp2(exposure) - 0.5) * contrast + 0.5);
    float luma = saturate(dot(col, float3(0.2126, 0.7152, 0.0722)));
    col = saturate(lerp(luma.xxx, col, saturation));

    float2 p = (uv - 0.5) * 2.0;
    float r2 = dot(p, p);
    float3 graded = col;

    if (mode == 1u) {
        float boosted = saturate(pow(max(luma, 1e-4), 0.62) * 1.48);
        float scan = (fmod(floor(i.pos.y), 4.0) < 1.0) ? 0.86 : 1.0;
        float grain = (hash12(i.pos.xy, time_sec) - 0.5) * 0.11;
        float vig = clamp(1.0 - smoothstep(0.65, 1.65, r2) * 0.72, 0.22, 1.0);
        float g = saturate((boosted + grain) * scan * vig);
        graded = float3(g * 0.12, min(g * 1.05, 1.0), g * 0.26);
    } else if (mode == 2u) {
        float heat = smoothstep(0.04, 0.92, luma * 1.12);
        graded = flir_ironbow(heat);
        if (fmod(floor(i.pos.y), 6.0) < 1.0) graded *= 0.93;
    } else if (mode == 3u) {
        float hi = smoothstep(0.32, 0.86, luma);
        float3 sh = col * float3(0.72, 1.12, 1.28) + float3(0.04, 0.08, 0.14);
        float3 hl = col * float3(1.26, 0.76, 1.16) + float3(0.14, 0.02, 0.10);
        float vig = 1.0 - smoothstep(0.75, 1.85, r2) * 0.28;
        graded = lerp(sh, hl, hi) * vig;
    } else if (mode == 4u) {
        float hi = smoothstep(0.25, 0.85, luma);
        float3 sh = col * float3(0.88, 1.02, 1.10) + float3(0.00, 0.03, 0.04);
        float3 hl = col * float3(1.24, 1.05, 0.74) + float3(0.10, 0.04, 0.00);
        graded = lerp(sh, hl, hi);
    } else if (mode == 5u) {
        float bw = smoothstep(0.08, 0.90, luma);
        float vig = 1.0 - smoothstep(0.50, 1.65, r2) * 0.58;
        graded = float3(0.94, 0.98, 1.06) * (bw * vig);
    } else if (mode == 6u) {
        float hi = smoothstep(0.58, 0.96, luma);
        float3 base_c = col * float3(1.18, 0.62, 1.32) + float3(0.10, 0.00, 0.14);
        float3 spec_c = col * float3(0.65, 1.22, 1.30) + float3(0.00, 0.12, 0.14);
        graded = lerp(base_c, spec_c, hi);
    } else if (mode == 7u) {
        float vig = 1.0 - smoothstep(0.35, 1.50, r2) * 0.55;
        graded = col * float3(0.22, 0.26, 0.36) * vig;
    } else if (mode == 8u) {
        float vig = 1.0 - smoothstep(0.65, 1.75, r2) * 0.35;
        graded = col * float3(1.08, 1.01, 0.92) * vig;
    }

    float3 out_c = (mode == 0u || mode == 8u) ? graded : lerp(col, graded, s);
    if (hdr_scrgb > 0.5) {
        return float4(max(out_c, 0.0) * hdr_peak, 1.0);
    }
    return float4(saturate(out_c), 1.0);
}
"#;

#[cfg(windows)]
fn compile_hlsl_src(src: &str, entry: PCSTR, target: PCSTR) -> Option<ID3DBlob> {
    let mut blob: Option<ID3DBlob> = None;
    let mut err: Option<ID3DBlob> = None;
    unsafe {
        if D3DCompile(
            src.as_ptr().cast(),
            src.len(),
            None,
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut blob,
            Some(&mut err),
        )
        .is_ok()
        {
            blob
        } else {
            let msg = err
                .as_ref()
                .map(|b| {
                    let bytes = std::slice::from_raw_parts(
                        b.GetBufferPointer().cast::<u8>(),
                        b.GetBufferSize(),
                    );
                    String::from_utf8_lossy(bytes).into_owned()
                })
                .unwrap_or_else(|| "unknown D3DCompile error".into());
            tracing::warn!(error = %msg, "KARMA d3d12_quad HLSL compile failed");
            None
        }
    }
}

#[cfg(windows)]
fn blob_to_vec(blob: &ID3DBlob) -> Vec<u8> {
    unsafe {
        std::slice::from_raw_parts(
            blob.GetBufferPointer().cast::<u8>(),
            blob.GetBufferSize(),
        )
        .to_vec()
    }
}

#[cfg(windows)]
fn cached_quad_shaders() -> Option<&'static (Vec<u8>, Vec<u8>)> {
    QUAD_SHADER_CACHE
        .get_or_init(|| {
            let vs = compile_hlsl_src(SHADER_SRC, s!("VSMain"), s!("vs_5_0"))?;
            let ps = compile_hlsl_src(SHADER_SRC, s!("PSMain"), s!("ps_5_0"))?;
            Some((blob_to_vec(&vs), blob_to_vec(&ps)))
        })
        .as_ref()
}

#[cfg(windows)]
fn cached_postfx_shaders() -> Option<&'static (Vec<u8>, Vec<u8>)> {
    POSTFX_SHADER_CACHE
        .get_or_init(|| {
            let vs = compile_hlsl_src(POSTFX_SHADER_SRC, s!("VSMain"), s!("vs_5_0"))?;
            let ps = compile_hlsl_src(POSTFX_SHADER_SRC, s!("PSMain"), s!("ps_5_0"))?;
            Some((blob_to_vec(&vs), blob_to_vec(&ps)))
        })
        .as_ref()
}

#[cfg(windows)]
fn create_pipeline(device: &ID3D12Device, format: DXGI_FORMAT) -> Option<QuadPipeline> {
    let (vs, ps) = cached_quad_shaders()?;

    let range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let params = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Num32BitValues: 8,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
    ];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        MaxLOD: f32::MAX,
        ..Default::default()
    };
    let rs_desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: params.as_ptr(),
        NumStaticSamplers: 1,
        pStaticSamplers: &sampler,
        Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
    };

    unsafe {
        let rs_blob = serialize_root_signature_dynamic(&rs_desc, D3D_ROOT_SIGNATURE_VERSION_1)?;
        let rs_slice = std::slice::from_raw_parts(
            rs_blob.GetBufferPointer().cast::<u8>(),
            rs_blob.GetBufferSize(),
        );
        let root_sig: ID3D12RootSignature = device.CreateRootSignature(0, rs_slice).ok()?;

        let mut pso_desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(root_sig.clone())),
            VS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: vs.as_ptr().cast(),
                BytecodeLength: vs.len(),
            },
            PS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: ps.as_ptr().cast(),
                BytecodeLength: ps.len(),
            },
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                ..Default::default()
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        pso_desc.RTVFormats[0] = format;
        pso_desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            // Canvas pixels are premultiplied BGRA (`pack_premul`): exact Porter-Duff source-over.
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let pso_res: windows::core::Result<ID3D12PipelineState> =
            device.CreateGraphicsPipelineState(&pso_desc);
        std::mem::ManuallyDrop::drop(&mut pso_desc.pRootSignature);
        let pso = pso_res.ok()?;

        let srv_heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: QUAD_RING,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                ..Default::default()
            })
            .ok()?;
        let rtv_heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: QUAD_RING,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                ..Default::default()
            })
            .ok()?;
        let srv_step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        let rtv_step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV);

        Some(QuadPipeline {
            root_sig,
            pso,
            rtv_format: format,
            srv_heap,
            rtv_heap,
            srv_step,
            rtv_step,
            next: 0,
            device_ptr: windows::core::Interface::as_raw(device) as usize,
        })
    }
}

#[cfg(windows)]
fn create_postfx_pipeline(device: &ID3D12Device, format: DXGI_FORMAT) -> Option<QuadPipeline> {
    let (vs, ps) = cached_postfx_shaders()?;

    let range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let params = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Num32BitValues: 8,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
    ];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        MaxLOD: f32::MAX,
        ..Default::default()
    };
    let rs_desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: params.as_ptr(),
        NumStaticSamplers: 1,
        pStaticSamplers: &sampler,
        Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
    };

    unsafe {
        let rs_blob = serialize_root_signature_dynamic(&rs_desc, D3D_ROOT_SIGNATURE_VERSION_1)?;
        let rs_slice = std::slice::from_raw_parts(
            rs_blob.GetBufferPointer().cast::<u8>(),
            rs_blob.GetBufferSize(),
        );
        let root_sig: ID3D12RootSignature = device.CreateRootSignature(0, rs_slice).ok()?;

        let mut pso_desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(root_sig.clone())),
            VS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: vs.as_ptr().cast(),
                BytecodeLength: vs.len(),
            },
            PS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: ps.as_ptr().cast(),
                BytecodeLength: ps.len(),
            },
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                ..Default::default()
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        pso_desc.RTVFormats[0] = format;
        pso_desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: false.into(),
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let pso_res: windows::core::Result<ID3D12PipelineState> =
            device.CreateGraphicsPipelineState(&pso_desc);
        std::mem::ManuallyDrop::drop(&mut pso_desc.pRootSignature);
        let pso = pso_res.ok()?;

        let srv_heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: QUAD_RING,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                ..Default::default()
            })
            .ok()?;
        let rtv_heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: QUAD_RING,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                ..Default::default()
            })
            .ok()?;
        let srv_step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        let rtv_step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV);

        Some(QuadPipeline {
            root_sig,
            pso,
            rtv_format: format,
            srv_heap,
            rtv_heap,
            srv_step,
            rtv_step,
            next: 0,
            device_ptr: windows::core::Interface::as_raw(device) as usize,
        })
    }
}

/// Normalizes typeless swapchain backbuffer formats to a concrete RTV/SRV/PSO-compatible format
/// so SDR, sRGB, typeless, HDR10 (`R10G10B10A2_UNORM`), and scRGB (`R16G16B16A16_FLOAT`) games
/// all render without `CreateGraphicsPipelineState` or `CreateRenderTargetView` failures.
#[cfg(windows)]
pub fn normalize_rtv_format(fmt: DXGI_FORMAT) -> DXGI_FORMAT {
    match fmt {
        DXGI_FORMAT_R8G8B8A8_TYPELESS => DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_TYPELESS => DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_R10G10B10A2_TYPELESS => DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        other => other,
    }
}

/// Chooses a D3D12-legal SRV format for KARMA's sRGB-encoded 2D overlay canvas:
/// `_TYPELESS` overlay textures (`GpuSurface`) resolve to `_UNORM_SRGB` on `_SRGB` and linear
/// scRGB HDR (`R16G16B16A16_FLOAT`) swapchains for accurate gamma decode without double-gamma
/// washout, and to `_UNORM` on standard `_UNORM` / HDR10 swapchains. Already-typed textures keep
/// their exact format so D3D12 typed-resource SRV validation is never violated.
#[cfg(windows)]
pub(crate) fn overlay_srv_format_for_rtv(
    tex_format: DXGI_FORMAT,
    rtv_format: DXGI_FORMAT,
) -> DXGI_FORMAT {
    let wants_linear_decode = matches!(
        normalize_rtv_format(rtv_format),
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
            | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
            | DXGI_FORMAT_R16G16B16A16_FLOAT
    );
    match tex_format {
        DXGI_FORMAT_B8G8R8A8_TYPELESS => {
            if wants_linear_decode {
                DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
            } else {
                DXGI_FORMAT_B8G8R8A8_UNORM
            }
        }
        DXGI_FORMAT_R8G8B8A8_TYPELESS => {
            if wants_linear_decode {
                DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
            } else {
                DXGI_FORMAT_R8G8B8A8_UNORM
            }
        }
        other => normalize_rtv_format(other),
    }
}

/// Alpha-blends `texture` fullscreen onto `back` (`D3D12_RESOURCE_STATE_RENDER_TARGET`)
/// using default 4K/aspect-safe/HDR presentation options.
#[cfg(windows)]
pub fn record_fullscreen_quad(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    texture: &ID3D12Resource,
    tex_format: DXGI_FORMAT,
) -> bool {
    record_fullscreen_quad_with_opts(
        device,
        list,
        back,
        texture,
        tex_format,
        OverlayPresentOpts::default(),
    )
}

/// Alpha-blends `texture` onto `back` (`D3D12_RESOURCE_STATE_RENDER_TARGET`) with live 4K Crisp
/// Edge Scaling, Aspect-Safe 16:9 UV projection, and HDR paper-white nits via 32-byte root constants.
#[cfg(windows)]
pub fn record_fullscreen_quad_with_opts(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    texture: &ID3D12Resource,
    tex_format: DXGI_FORMAT,
    opts: OverlayPresentOpts,
) -> bool {
    let dev_ptr = windows::core::Interface::as_raw(device) as usize;
    let cur_frame = super::menu::BRIDGE.frame_count.load(Ordering::Relaxed);
    drain_retired_quad_resources(cur_frame);
    let back_desc = unsafe { back.GetDesc() };
    if !backbuffer_desc_valid_for_2d_pass(&back_desc) {
        return false;
    }
    let rtv_fmt = normalize_rtv_format(back_desc.Format);
    let tex_desc = unsafe { texture.GetDesc() };
    let tex_w = if tex_desc.Width > 0 { tex_desc.Width as u32 } else { 1920 };
    let tex_h = if tex_desc.Height > 0 { tex_desc.Height } else { 1080 };
    let quad_params = build_overlay_quad_params_for_tex(
        back_desc.Width as u32,
        back_desc.Height,
        tex_w,
        tex_h,
        rtv_fmt,
        opts,
    );
    let mut evicted_pipe: Option<QuadPipeline> = None;
    let mut guard = PIPELINE.lock().unwrap_or_else(|e| e.into_inner());
    let idx = if let Some(i) = guard
        .iter()
        .position(|p| p.device_ptr == dev_ptr && p.rtv_format == rtv_fmt)
    {
        i
    } else {
        let Some(new_p) = create_pipeline(device, rtv_fmt) else {
            return false;
        };
        let dev_count = guard.iter().filter(|p| p.device_ptr == dev_ptr).count();
        if dev_count >= MAX_CACHED_PIPELINES_PER_DEV
            && let Some(evict_i) = guard.iter().position(|p| p.device_ptr == dev_ptr)
        {
            evicted_pipe = Some(guard.remove(evict_i));
        }
        guard.push(new_p);
        guard.len() - 1
    };
    let pipe = &mut guard[idx];
    let slot = pipe.next % QUAD_RING;
    pipe.next = pipe.next.wrapping_add(1);
    let srv_fmt = overlay_srv_format_for_rtv(tex_format, rtv_fmt);

    unsafe {
        let srv_cpu = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: pipe.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                + (slot * pipe.srv_step) as usize,
        };
        let srv_gpu = D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: pipe.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
                + u64::from(slot * pipe.srv_step),
        };
        let rtv_cpu = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: pipe.rtv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                + (slot * pipe.rtv_step) as usize,
        };
        // Always write the SRV descriptor unconditionally (~40 ns CPU write): completely eliminates
        // COM pointer-reuse (ABA) stale-GPU-VA hazards after idle `GpuSurface` VRAM reclamation!
        let srv_desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: srv_fmt,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        };
        device.CreateShaderResourceView(texture, Some(&srv_desc), srv_cpu);
        let rtv_desc = D3D12_RENDER_TARGET_VIEW_DESC {
            Format: pipe.rtv_format,
            ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_RTV {
                    MipSlice: 0,
                    PlaneSlice: 0,
                },
            },
        };
        device.CreateRenderTargetView(back, Some(&rtv_desc), rtv_cpu);

        let vp = D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: back_desc.Width as f32,
            Height: back_desc.Height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let sc = windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: back_desc.Width as i32,
            bottom: back_desc.Height as i32,
        };
        list.OMSetRenderTargets(1, Some(&rtv_cpu), false, None);
        list.RSSetViewports(&[vp]);
        list.RSSetScissorRects(&[sc]);
        list.SetGraphicsRootSignature(&pipe.root_sig);
        list.SetPipelineState(&pipe.pso);
        let heaps = [Some(pipe.srv_heap.clone())];
        list.SetDescriptorHeaps(&heaps);
        list.SetGraphicsRoot32BitConstants(
            0,
            8,
            (&quad_params as *const OverlayQuadParams).cast(),
            0,
        );
        list.SetGraphicsRootDescriptorTable(1, srv_gpu);
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        list.DrawInstanced(3, 1, 0, 0);
    }
    drop(guard);
    if let Some(old) = evicted_pipe {
        RETIRED_PIPELINES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((cur_frame.saturating_add(RETIRE_DELAY_FRAMES), old));
        HAS_RETIRED_QUAD_RESOURCES.store(true, Ordering::Release);
    }
    true
}

/// Records the KARMA Vision Hax / Color Grading fullscreen shader pass from
/// `scene` (`PIXEL_SHADER_RESOURCE`) into `back` (`RENDER_TARGET`).
#[cfg(windows)]
pub fn record_postfx(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    scene: &ID3D12Resource,
    scene_format: DXGI_FORMAT,
    params: super::postfx::PostFxParams,
) -> bool {
    let dev_ptr = windows::core::Interface::as_raw(device) as usize;
    let cur_frame = super::menu::BRIDGE.frame_count.load(Ordering::Relaxed);
    drain_retired_quad_resources(cur_frame);
    let back_desc = unsafe { back.GetDesc() };
    if !backbuffer_desc_valid_for_2d_pass(&back_desc) {
        return false;
    }
    let rtv_fmt = normalize_rtv_format(back_desc.Format);
    let mut evicted_pipe: Option<QuadPipeline> = None;
    let mut guard = POSTFX_PIPELINE.lock().unwrap_or_else(|e| e.into_inner());
    let idx = if let Some(i) = guard
        .iter()
        .position(|p| p.device_ptr == dev_ptr && p.rtv_format == rtv_fmt)
    {
        i
    } else {
        let Some(new_p) = create_postfx_pipeline(device, rtv_fmt) else {
            return false;
        };
        let dev_count = guard.iter().filter(|p| p.device_ptr == dev_ptr).count();
        if dev_count >= MAX_CACHED_PIPELINES_PER_DEV
            && let Some(evict_i) = guard.iter().position(|p| p.device_ptr == dev_ptr)
        {
            evicted_pipe = Some(guard.remove(evict_i));
        }
        guard.push(new_p);
        guard.len() - 1
    };
    let pipe = &mut guard[idx];
    let slot = pipe.next % QUAD_RING;
    pipe.next = pipe.next.wrapping_add(1);
    let srv_fmt = normalize_rtv_format(scene_format);
    let mut gpu_params = params;
    gpu_params._pad0 = if pipe.rtv_format == DXGI_FORMAT_R16G16B16A16_FLOAT {
        1.0
    } else {
        0.0
    };

    unsafe {
        let srv_cpu = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: pipe.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                + (slot * pipe.srv_step) as usize,
        };
        let srv_gpu = D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: pipe.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
                + u64::from(slot * pipe.srv_step),
        };
        let rtv_cpu = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: pipe.rtv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                + (slot * pipe.rtv_step) as usize,
        };
        // Always write the SRV descriptor unconditionally (~40 ns CPU write): completely immune
        // to COM pointer-reuse (ABA) hazards after `on_swapchain_resize` drops `POSTFX_SCRATCH`!
        let srv_desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: srv_fmt,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        };
        device.CreateShaderResourceView(scene, Some(&srv_desc), srv_cpu);
        let rtv_desc = D3D12_RENDER_TARGET_VIEW_DESC {
            Format: pipe.rtv_format,
            ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_RTV {
                    MipSlice: 0,
                    PlaneSlice: 0,
                },
            },
        };
        device.CreateRenderTargetView(back, Some(&rtv_desc), rtv_cpu);

        let vp = D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: back_desc.Width as f32,
            Height: back_desc.Height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let sc = windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: back_desc.Width as i32,
            bottom: back_desc.Height as i32,
        };
        list.OMSetRenderTargets(1, Some(&rtv_cpu), false, None);
        list.RSSetViewports(&[vp]);
        list.RSSetScissorRects(&[sc]);
        list.SetGraphicsRootSignature(&pipe.root_sig);
        list.SetPipelineState(&pipe.pso);
        let heaps = [Some(pipe.srv_heap.clone())];
        list.SetDescriptorHeaps(&heaps);
        list.SetGraphicsRoot32BitConstants(0, 8, (&gpu_params as *const super::postfx::PostFxParams).cast(), 0);
        list.SetGraphicsRootDescriptorTable(1, srv_gpu);
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        list.DrawInstanced(3, 1, 0, 0);
    }
    drop(guard);
    if let Some(old) = evicted_pipe {
        RETIRED_PIPELINES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((cur_frame.saturating_add(RETIRE_DELAY_FRAMES), old));
        HAS_RETIRED_QUAD_RESOURCES.store(true, Ordering::Release);
    }
    true
}

#[cfg(windows)]
fn quad_barrier(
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

/// Copies `back` (which MUST be in `RENDER_TARGET` state) into a lazily allocated
/// SRV-readable scratch texture and applies the Vision Hax / Color Grading shader
/// back onto `back`, leaving `back` in `RENDER_TARGET` state. Works for ALL swapchain
/// paths (single-plane, 2-plane composed, DLAA, and `DENY_SHADER_RESOURCE` sources).
#[cfg(windows)]
pub fn record_postfx_on_backbuffer(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    back: &ID3D12Resource,
    format: DXGI_FORMAT,
    params: super::postfx::PostFxParams,
) -> bool {
    let dev_ptr = windows::core::Interface::as_raw(device) as usize;
    let cur_frame = super::menu::BRIDGE.frame_count.load(Ordering::Relaxed);
    drain_retired_quad_resources(cur_frame);
    let back_desc = unsafe { back.GetDesc() };
    if !backbuffer_desc_valid_for_2d_pass(&back_desc) {
        return false;
    }
    let srv_fmt = normalize_rtv_format(if format == DXGI_FORMAT_UNKNOWN {
        back_desc.Format
    } else {
        format
    });

    let mut evicted_scratch: Option<ScratchCopy> = None;
    let mut scratch_guard = POSTFX_SCRATCH.lock().unwrap_or_else(|e| e.into_inner());
    let s_idx = if let Some(i) = scratch_guard.iter().position(|s| {
        s.device_ptr == dev_ptr
            && s.width == back_desc.Width
            && s.height == back_desc.Height
            && s.format == srv_fmt
    }) {
        i
    } else {
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let tex_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: back_desc.Width,
            Height: back_desc.Height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: srv_fmt,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
            ..Default::default()
        };
        let mut tex: Option<ID3D12Resource> = None;
        let ok = unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &tex_desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut tex,
            )
        };
        match (ok, tex) {
            (Ok(()), Some(t)) => {
                let dev_count = scratch_guard.iter().filter(|s| s.device_ptr == dev_ptr).count();
                if dev_count >= MAX_POSTFX_SCRATCH_PER_DEV
                    && let Some(evict_i) = scratch_guard.iter().position(|s| s.device_ptr == dev_ptr)
                {
                    evicted_scratch = Some(scratch_guard.remove(evict_i));
                }
                scratch_guard.push(ScratchCopy {
                    tex: t,
                    width: back_desc.Width,
                    height: back_desc.Height,
                    format: srv_fmt,
                    device_ptr: dev_ptr,
                });
                POSTFX_SCRATCH_LIVE.store(true, Ordering::Release);
                scratch_guard.len() - 1
            }
            (Err(e), _) => {
                tracing::warn!(error = %e, "KARMA Vision Hax scratch copy creation failed");
                return false;
            }
            _ => return false,
        }
    };
    let scratch = &scratch_guard[s_idx];

    unsafe {
        let mut b_to_src = quad_barrier(
            back,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        );
        list.ResourceBarrier(std::slice::from_ref(&b_to_src));
        std::mem::ManuallyDrop::drop(&mut (*b_to_src.Anonymous.Transition).pResource);

        list.CopyResource(&scratch.tex, back);

        let mut b_pair = [
            quad_barrier(
                back,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            ),
            quad_barrier(
                &scratch.tex,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            ),
        ];
        list.ResourceBarrier(&b_pair);
        for b in &mut b_pair {
            std::mem::ManuallyDrop::drop(&mut (*b.Anonymous.Transition).pResource);
        }
    }

    let ok = record_postfx(device, list, back, &scratch.tex, srv_fmt, params);

    unsafe {
        let mut s_to_dst = quad_barrier(
            &scratch.tex,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        list.ResourceBarrier(std::slice::from_ref(&s_to_dst));
        std::mem::ManuallyDrop::drop(&mut (*s_to_dst.Anonymous.Transition).pResource);
    }
    drop(scratch_guard);
    if let Some(old) = evicted_scratch {
        RETIRED_SCRATCH
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((cur_frame.saturating_add(RETIRE_DELAY_FRAMES), old));
        HAS_RETIRED_QUAD_RESOURCES.store(true, Ordering::Release);
    }
    ok
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn normalize_rtv_format_cached_shaders_and_resize_release_safety() {
        assert_eq!(
            normalize_rtv_format(DXGI_FORMAT_R8G8B8A8_TYPELESS),
            DXGI_FORMAT_R8G8B8A8_UNORM
        );
        assert_eq!(
            normalize_rtv_format(DXGI_FORMAT_B8G8R8A8_TYPELESS),
            DXGI_FORMAT_B8G8R8A8_UNORM
        );
        assert_eq!(
            normalize_rtv_format(DXGI_FORMAT_R10G10B10A2_TYPELESS),
            DXGI_FORMAT_R10G10B10A2_UNORM
        );
        assert_eq!(
            normalize_rtv_format(DXGI_FORMAT_R16G16B16A16_TYPELESS),
            DXGI_FORMAT_R16G16B16A16_FLOAT
        );
        assert_eq!(
            normalize_rtv_format(DXGI_FORMAT_R10G10B10A2_UNORM),
            DXGI_FORMAT_R10G10B10A2_UNORM
        );

        // Shader bytecode compiles once via FXC and returns the exact same cached buffer on reuse.
        let q1 = cached_quad_shaders().expect("quad shaders compile");
        let q2 = cached_quad_shaders().expect("quad shaders cached");
        assert!(!q1.0.is_empty() && !q1.1.is_empty());
        assert_eq!(q1.0.as_ptr(), q2.0.as_ptr());
        assert_eq!(q1.1.as_ptr(), q2.1.as_ptr());

        let p1 = cached_postfx_shaders().expect("postfx shaders compile");
        let p2 = cached_postfx_shaders().expect("postfx shaders cached");
        assert!(!p1.0.is_empty() && !p1.1.is_empty());
        assert_eq!(p1.0.as_ptr(), p2.0.as_ptr());
        assert_eq!(p1.1.as_ptr(), p2.1.as_ptr());

        // Typeless overlay textures promote to `_SRGB` on sRGB & scRGB HDR swapchains for accurate
        // gamma decode, stay `_UNORM` on UNORM & HDR10 swapchains, and already-typed `_UNORM`
        // resources never trigger an illegal D3D12 typed-resource SRV format cast.
        assert_eq!(
            overlay_srv_format_for_rtv(DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM),
            DXGI_FORMAT_B8G8R8A8_UNORM
        );
        assert_eq!(
            overlay_srv_format_for_rtv(
                DXGI_FORMAT_B8G8R8A8_TYPELESS,
                DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
            ),
            DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
        );
        assert_eq!(
            overlay_srv_format_for_rtv(
                DXGI_FORMAT_B8G8R8A8_TYPELESS,
                DXGI_FORMAT_R16G16B16A16_FLOAT
            ),
            DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
        );
        assert_eq!(
            overlay_srv_format_for_rtv(
                DXGI_FORMAT_R8G8B8A8_TYPELESS,
                DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
            ),
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
        );
        assert_eq!(
            overlay_srv_format_for_rtv(DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_R10G10B10A2_UNORM),
            DXGI_FORMAT_B8G8R8A8_UNORM
        );
        assert_eq!(
            overlay_srv_format_for_rtv(DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT),
            DXGI_FORMAT_B8G8R8A8_UNORM
        );

        // Resize & teardown hooks execute cleanly even with no active device entries.
        on_swapchain_resize(0xDEAD_BEEF);
        release_device_resources(0xDEAD_BEEF);
    }

    #[test]
    fn v323_display_4k_quad_params_aspect_uv_and_hdr_gain() {
        let auto = OverlayPresentOpts::default();

        // 1080p SDR: Auto disables sharpening (`sharp_strength == 0.0`), 1:1 UV, `hdr_gain == 1.0`.
        let p1080 = build_overlay_quad_params(1920, 1080, DXGI_FORMAT_R8G8B8A8_UNORM, auto);
        assert_eq!(p1080.sharp_strength, 0.0);
        assert_eq!(p1080.hdr_gain, 1.0);
        assert_eq!((p1080.uv_scale_x, p1080.uv_scale_y, p1080.uv_offset_x, p1080.uv_offset_y), (1.0, 1.0, 0.0, 0.0));

        // 4K UHD SDR: Auto enables 5-tap RCAS sharpening (`sharp_strength == 0.35`), 1:1 16:9 UV!
        let p4k = build_overlay_quad_params(3840, 2160, DXGI_FORMAT_R8G8B8A8_UNORM, auto);
        assert!((p4k.sharp_strength - 0.35).abs() < 1e-5);
        assert_eq!(p4k.hdr_gain, 1.0);
        assert_eq!((p4k.uv_scale_x, p4k.uv_scale_y), (1.0, 1.0));

        // Explicit Always ON at 1080p & Always OFF at 4K!
        let force_on = OverlayPresentOpts { crisp_4k_mode: 1, ..auto };
        let force_off = OverlayPresentOpts { crisp_4k_mode: 2, ..auto };
        assert!((build_overlay_quad_params(1920, 1080, DXGI_FORMAT_B8G8R8A8_UNORM, force_on).sharp_strength - 0.35).abs() < 1e-5);
        assert_eq!(build_overlay_quad_params(3840, 2160, DXGI_FORMAT_B8G8R8A8_UNORM, force_off).sharp_strength, 0.0);

        // scRGB FP16 HDR scales paper-white by `nits / 80.0` (e.g. 240 nits -> 3.0x); HDR10 stays in `[0.80, 1.0]`.
        let hdr_opts = OverlayPresentOpts { hdr_ui_nits: 240, ..auto };
        let p_scrgb = build_overlay_quad_params(3840, 2160, DXGI_FORMAT_R16G16B16A16_FLOAT, hdr_opts);
        assert!((p_scrgb.hdr_gain - 3.0).abs() < 1e-4);
        let p_hdr10 = build_overlay_quad_params(3840, 2160, DXGI_FORMAT_R10G10B10A2_UNORM, hdr_opts);
        assert!(p_hdr10.hdr_gain >= 0.80 && p_hdr10.hdr_gain <= 1.0);

        // Ultrawide 21:9 (`3440x1440`) & Super-Ultrawide 32:9 (`5120x1440`): pillarbox centered (`sx > 1, ox < 0, center -> 0.5`).
        let (sx21, sy21, ox21, oy21) = compute_overlay_uv_transform(3440, 1440, true);
        assert!(sx21 > 1.30 && (sy21 - 1.0).abs() < 1e-5 && oy21 == 0.0);
        assert!((0.5 * sx21 + ox21 - 0.5).abs() < 1e-5);
        let (sx32, sy32, ox32, oy32) = compute_overlay_uv_transform(5120, 1440, true);
        assert!((sx32 - 2.0).abs() < 1e-4 && (sy32 - 1.0).abs() < 1e-5 && (ox32 + 0.5).abs() < 1e-4 && oy32 == 0.0);

        // 16:10 (`2560x1600`): letterbox centered (`sy > 1, oy < 0, center -> 0.5`).
        let (sx16, sy16, ox16, oy16) = compute_overlay_uv_transform(2560, 1600, true);
        assert!((sx16 - 1.0).abs() < 1e-5 && sy16 > 1.10 && ox16 == 0.0);
        assert!((0.5 * sy16 + oy16 - 0.5).abs() < 1e-5);

        // Native-DPI 1440p & 4K (`#40`): when `tex_h >= back_h`, Auto disables RCAS haloing (`0.0`)
        // and sets exact inverse texel sizes (`1/2560, 1/1440` and `1/3840, 1/2160`)!
        let p1440_nat = build_overlay_quad_params_for_tex(2560, 1440, 2560, 1440, DXGI_FORMAT_R8G8B8A8_UNORM, auto);
        assert_eq!(p1440_nat.sharp_strength, 0.0);
        assert!((p1440_nat.inv_tex_w - (1.0 / 2560.0)).abs() < 1e-7);
        assert!((p1440_nat.inv_tex_h - (1.0 / 1440.0)).abs() < 1e-7);
        let p4k_nat = build_overlay_quad_params_for_tex(3840, 2160, 3840, 2160, DXGI_FORMAT_R8G8B8A8_UNORM, auto);
        assert_eq!(p4k_nat.sharp_strength, 0.0);
        assert!((p4k_nat.inv_tex_w - (1.0 / 3840.0)).abs() < 1e-7);
        let p4k_from_1440 = build_overlay_quad_params_for_tex(3840, 2160, 2560, 1440, DXGI_FORMAT_R8G8B8A8_UNORM, auto);
        assert!((p4k_from_1440.sharp_strength - 0.35).abs() < 1e-5);

        // Stretch mode (`aspect_safe_ui = false`) returns identity `(1, 1, 0, 0)`.
        assert_eq!(compute_overlay_uv_transform(5120, 1440, false), (1.0, 1.0, 0.0, 0.0));
    }

    #[test]
    fn v324_issue17_dynamic_d3d12_serialize_root_signature() {
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: 0,
            pParameters: std::ptr::null(),
            NumStaticSamplers: 0,
            pStaticSamplers: std::ptr::null(),
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let blob = serialize_root_signature_dynamic(&desc, D3D_ROOT_SIGNATURE_VERSION_1)
            .expect("dynamic D3D12SerializeRootSignature should resolve and serialize");
        unsafe {
            assert!(blob.GetBufferSize() >= 16);
        }
    }

    #[test]
    fn module_limit_stress_d3d12_quad_aspects_hdr_and_bounds() {
        let resolutions = [
            (0u32, 0u32),
            (0, 1080),
            (1920, 0),
            (1, 1),
            (1, 10_000),
            (10_000, 1),
            (1280, 720),
            (1920, 1080),
            (1920, 1200),
            (2560, 1440),
            (2560, 1600),
            (3440, 1440),
            (3840, 2160),
            (5120, 1440),
            (7680, 2160),
            (7680, 4320),
            (16384, 16384),
        ];
        let formats = [
            DXGI_FORMAT_R8G8B8A8_UNORM,
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
            DXGI_FORMAT_R8G8B8A8_TYPELESS,
            DXGI_FORMAT_B8G8R8A8_UNORM,
            DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
            DXGI_FORMAT_B8G8R8A8_TYPELESS,
            DXGI_FORMAT_R10G10B10A2_UNORM,
            DXGI_FORMAT_R10G10B10A2_TYPELESS,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            DXGI_FORMAT_R16G16B16A16_TYPELESS,
        ];
        for &(w, h) in &resolutions {
            for aspect_safe in [false, true] {
                let (sx, sy, ox, oy) = compute_overlay_uv_transform(w, h, aspect_safe);
                assert!(sx.is_finite() && sy.is_finite() && ox.is_finite() && oy.is_finite());
                assert!(sx >= 1.0 && sy >= 1.0);
                // Screen center `(0.5, 0.5)` MUST always map to logical canvas center `(0.5, 0.5)`!
                assert!((0.5 * sx + ox - 0.5).abs() < 1e-3, "center X drift at {w}x{h} safe={aspect_safe}");
                assert!((0.5 * sy + oy - 0.5).abs() < 1e-3, "center Y drift at {w}x{h} safe={aspect_safe}");
                if !aspect_safe || w == 0 || h == 0 {
                    assert_eq!((sx, sy, ox, oy), (1.0, 1.0, 0.0, 0.0));
                }
            }
            for &fmt in &formats {
                for &nits in &[0u16, 80, 100, 200, 400, 1000, u16::MAX] {
                    for mode in [0u8, 1, 2, 255] {
                        let opts = OverlayPresentOpts {
                            crisp_4k_mode: mode,
                            aspect_safe_ui: true,
                            hdr_ui_nits: nits,
                        };
                        let p = build_overlay_quad_params_for_tex(w, h, 0, 0, fmt, opts);
                        assert!(p.inv_tex_w.is_finite() && p.inv_tex_h.is_finite());
                        assert!(p.sharp_strength.is_finite() && (0.0..=0.5).contains(&p.sharp_strength));
                        assert!(p.hdr_gain.is_finite() && (0.8..=5.01).contains(&p.hdr_gain));
                    }
                }
            }
        }
        // Backbuffer 2D pass validation rejects 0-dim, >16K, BUFFER, and MSAA 4x/8x targets cleanly!
        let mut ok_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 3840,
            Height: 2160,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        assert!(backbuffer_desc_valid_for_2d_pass(&ok_desc));
        ok_desc.SampleDesc.Count = 4;
        assert!(!backbuffer_desc_valid_for_2d_pass(&ok_desc));
        ok_desc.SampleDesc.Count = 1;
        ok_desc.Width = 0;
        assert!(!backbuffer_desc_valid_for_2d_pass(&ok_desc));
        ok_desc.Width = 20_000;
        assert!(!backbuffer_desc_valid_for_2d_pass(&ok_desc));
        ok_desc.Width = 1920;
        ok_desc.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
        assert!(!backbuffer_desc_valid_for_2d_pass(&ok_desc));
        assert!(!has_postfx_scratch());
    }

    #[test]
    fn v372_fg_deferred_quad_retire_delay() {
        assert!(RETIRE_DELAY_FRAMES >= 16);
        drain_retired_quad_resources(0);
        on_swapchain_resize(0xCAFE_0001);
        release_device_resources(0xCAFE_0001);
        assert!(!has_postfx_scratch());
    }
}
