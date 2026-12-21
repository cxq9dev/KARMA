//! Pure-Rust Win32 `VS_VERSION_INFO` `.res` generator for `karma-dx12-proxy`
//! (`dxgi.dll`, `version.dll`, or `KARMADX12.dll` depending on active Cargo proxy role feature).
//!
//! Emits a standard 32-bit Windows `.res` file containing `RT_VERSION` (`#1`, `0x0409`) and links
//! it into the `cdylib` via `cargo:rustc-link-arg-cdylib` on Windows MSVC toolchains,
//! requiring zero external SDK tools (`rc.exe`) or extra build-dependencies.

use std::env;
use std::fs;
use std::path::PathBuf;

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_utf16z(buf: &mut Vec<u8>, s: &str) {
    for unit in s.encode_utf16() {
        push_u16(buf, unit);
    }
    push_u16(buf, 0);
}

fn pad4(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

/// Builds a single Win32 version resource block (`VS_VERSIONINFO`, `StringFileInfo`,
/// `StringTable`, `String`, `VarFileInfo`, or `Var`) with proper 4-byte child alignment.
fn build_version_node(
    w_type: u16,
    w_value_len: u16,
    key: &str,
    value: &[u8],
    children: &[Vec<u8>],
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(64 + value.len());
    push_u16(&mut buf, 0); // placeholder for wLength
    push_u16(&mut buf, w_value_len);
    push_u16(&mut buf, w_type);
    push_utf16z(&mut buf, key);
    if !value.is_empty() {
        pad4(&mut buf);
        buf.extend_from_slice(value);
    }
    for child in children {
        pad4(&mut buf);
        buf.extend_from_slice(child);
    }
    let total_len = u16::try_from(buf.len()).expect("VS_VERSIONINFO node exceeds u16::MAX");
    buf[0..2].copy_from_slice(&total_len.to_le_bytes());
    buf
}

fn build_string_entry(key: &str, value: &str) -> Vec<u8> {
    let mut val_bytes = Vec::with_capacity((value.len() + 1) * 2);
    push_utf16z(&mut val_bytes, value);
    // Win32 `String` blocks store `wValueLength` in UTF-16 code units (including NUL).
    let w_value_len = u16::try_from(val_bytes.len() / 2).expect("version string too long");
    build_version_node(1, w_value_len, key, &val_bytes, &[])
}

fn parse_quad_version(raw: &str) -> (u16, u16, u16, u16) {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    let build = parts.next().unwrap_or(0);
    (major, minor, patch, build)
}

fn proxy_role_metadata() -> (&'static str, &'static str, &'static str) {
    let has_dxgi = env::var_os("CARGO_FEATURE_PROXY_DXGI").is_some();
    let has_version = env::var_os("CARGO_FEATURE_PROXY_VERSION").is_some();
    let has_asi = env::var_os("CARGO_FEATURE_PROXY_ASI").is_some();

    if has_version && !has_dxgi {
        (
            "version.dll",
            "karma_dx12_version_proxy",
            "KARMA DX12 DirectX 12 Overlay (version.dll)",
        )
    } else if !has_dxgi && (has_asi || !has_version) {
        (
            "KARMADX12.dll",
            "karma_dx12_plugin",
            "KARMA DX12 DirectX 12 Overlay Plugin",
        )
    } else {
        (
            "dxgi.dll",
            "karma_dx12_proxy",
            "KARMA DX12 DirectX 12 Overlay",
        )
    }
}

fn build_vs_version_info_blob(major: u16, minor: u16, patch: u16, build: u16) -> Vec<u8> {
    let ver_str = format!("{major}.{minor}.{patch}.{build}");
    let (orig_filename, internal_name, file_desc) = proxy_role_metadata();

    // VS_FIXEDFILEINFO (52 bytes)
    let mut fixed = Vec::with_capacity(52);
    push_u32(&mut fixed, 0xFEEF_04BD); // dwSignature
    push_u32(&mut fixed, 0x0001_0000); // dwStrucVersion (1.0)
    push_u32(&mut fixed, ((major as u32) << 16) | (minor as u32)); // dwFileVersionMS
    push_u32(&mut fixed, ((patch as u32) << 16) | (build as u32)); // dwFileVersionLS
    push_u32(&mut fixed, ((major as u32) << 16) | (minor as u32)); // dwProductVersionMS
    push_u32(&mut fixed, ((patch as u32) << 16) | (build as u32)); // dwProductVersionLS
    push_u32(&mut fixed, 0x0000_003F); // dwFileFlagsMask (VS_FFI_FILEFLAGSMASK)
    push_u32(&mut fixed, 0x0000_0000); // dwFileFlags
    push_u32(&mut fixed, 0x0004_0004); // dwFileOS (VOS_NT_WINDOWS32)
    push_u32(&mut fixed, 0x0000_0002); // dwFileType (VFT_DLL)
    push_u32(&mut fixed, 0x0000_0000); // dwFileSubtype
    push_u32(&mut fixed, 0x0000_0000); // dwFileDateMS
    push_u32(&mut fixed, 0x0000_0000); // dwFileDateLS
    debug_assert_eq!(fixed.len(), 52);

    let strings = vec![
        build_string_entry("CompanyName", "KARMA DX12"),
        build_string_entry("FileDescription", file_desc),
        build_string_entry("FileVersion", &ver_str),
        build_string_entry("InternalName", internal_name),
        build_string_entry("LegalCopyright", "MIT License (c) 2026 joeplenty"),
        build_string_entry("OriginalFilename", orig_filename),
        build_string_entry("ProductName", "KARMA DX12"),
        build_string_entry("ProductVersion", &ver_str),
    ];

    // Lang 0x0409 (English - United States) + Codepage 0x04B0 (1200 Unicode)
    let string_table = build_version_node(1, 0, "040904B0", &[], &strings);
    let string_file_info = build_version_node(1, 0, "StringFileInfo", &[], &[string_table]);

    let translation_val = [0x09u8, 0x04, 0xB0, 0x04]; // MAKELANGID(LANG_ENGLISH, SUBLANG_ENGLISH_US), 1200
    let var_node = build_version_node(0, 4, "Translation", &translation_val, &[]);
    let var_file_info = build_version_node(1, 0, "VarFileInfo", &[], &[var_node]);

    build_version_node(
        0,
        fixed.len() as u16,
        "VS_VERSION_INFO",
        &fixed,
        &[string_file_info, var_file_info],
    )
}

fn wrap_win32_res(version_blob: &[u8]) -> Vec<u8> {
    let mut res = Vec::with_capacity(64 + version_blob.len() + 4);

    // 1. Standard 32-byte empty 32-bit `.res` sentinel header
    push_u32(&mut res, 0); // DataSize
    push_u32(&mut res, 32); // HeaderSize
    push_u16(&mut res, 0xFFFF); // TYPE ordinal prefix
    push_u16(&mut res, 0x0000); // TYPE = 0
    push_u16(&mut res, 0xFFFF); // NAME ordinal prefix
    push_u16(&mut res, 0x0000); // NAME = 0
    push_u32(&mut res, 0); // DataVersion
    push_u16(&mut res, 0); // MemoryFlags
    push_u16(&mut res, 0); // LanguageId
    push_u32(&mut res, 0); // Version
    push_u32(&mut res, 0); // Characteristics
    debug_assert_eq!(res.len(), 32);

    // 2. RT_VERSION (#16), ID #1 (VS_VERSION_INFO), Language 0x0409 (en-US)
    push_u32(&mut res, version_blob.len() as u32); // DataSize
    push_u32(&mut res, 32); // HeaderSize
    push_u16(&mut res, 0xFFFF); // TYPE ordinal prefix
    push_u16(&mut res, 16); // RT_VERSION
    push_u16(&mut res, 0xFFFF); // NAME ordinal prefix
    push_u16(&mut res, 1); // VS_VERSION_INFO (#1)
    push_u32(&mut res, 0); // DataVersion
    push_u16(&mut res, 0x0030); // MemoryFlags (MOVEABLE | PURE)
    push_u16(&mut res, 0x0409); // LanguageId (en-US)
    push_u32(&mut res, 0); // Version
    push_u32(&mut res, 0); // Characteristics
    debug_assert_eq!(res.len(), 64);

    res.extend_from_slice(version_blob);
    pad4(&mut res);
    res
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    println!("cargo:rerun-if-env-changed=KARMA_VERSION_OVERRIDE");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_PROXY_DXGI");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_PROXY_VERSION");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_PROXY_ASI");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let raw_ver = env::var("KARMA_VERSION_OVERRIDE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| env::var("CARGO_PKG_VERSION").ok())
        .unwrap_or_else(|| String::from("4.3.0"));
    let (major, minor, patch, build) = parse_quad_version(&raw_ver);

    let blob = build_vs_version_info_blob(major, minor, patch, build);
    let res_bytes = wrap_win32_res(&blob);

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR set by cargo"));
    let res_path = out_dir.join("version_info.res");
    fs::write(&res_path, &res_bytes).expect("write version_info.res");

    // Link strictly into the `cdylib` (`dxgi.dll`) so unit-test `.exe` targets stay clean.
    println!("cargo:rustc-link-arg-cdylib={}", res_path.display());
}
