//! Pure-Rust Win32 `VS_VERSION_INFO` `.res` generator for `karma-online-launcher.exe`.
//! Requires zero external SDK tools (`rc.exe`) or extra build-dependencies.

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

fn build_version_node(
    w_type: u16,
    w_value_len: u16,
    key: &str,
    value: &[u8],
    children: &[Vec<u8>],
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(64 + value.len());
    push_u16(&mut buf, 0);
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
    let w_value_len = u16::try_from(val_bytes.len() / 2).expect("version string too long");
    build_version_node(1, w_value_len, key, &val_bytes, &[])
}

fn parse_quad_version(raw: &str) -> (u16, u16, u16, u16) {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn build_vs_version_info_blob(major: u16, minor: u16, patch: u16, build: u16) -> Vec<u8> {
    let ver_str = format!("{major}.{minor}.{patch}.{build}");
    let mut fixed = Vec::with_capacity(52);
    push_u32(&mut fixed, 0xFEEF_04BD);
    push_u32(&mut fixed, 0x0001_0000);
    push_u32(&mut fixed, ((major as u32) << 16) | (minor as u32));
    push_u32(&mut fixed, ((patch as u32) << 16) | (build as u32));
    push_u32(&mut fixed, ((major as u32) << 16) | (minor as u32));
    push_u32(&mut fixed, ((patch as u32) << 16) | (build as u32));
    push_u32(&mut fixed, 0x0000_003F);
    push_u32(&mut fixed, 0x0000_0000);
    push_u32(&mut fixed, 0x0004_0004); // VOS_NT_WINDOWS32
    push_u32(&mut fixed, 0x0000_0001); // VFT_APP
    push_u32(&mut fixed, 0x0000_0000);
    push_u32(&mut fixed, 0x0000_0000);
    push_u32(&mut fixed, 0x0000_0000);

    let strings = vec![
        build_string_entry("CompanyName", "KARMA DX12"),
        build_string_entry("FileDescription", "KARMA Online Server Browser & Launcher"),
        build_string_entry("FileVersion", &ver_str),
        build_string_entry("InternalName", "karma-online-launcher"),
        build_string_entry("LegalCopyright", "KARMA DX12"),
        build_string_entry("OriginalFilename", "karma-online-launcher.exe"),
        build_string_entry("ProductName", "KARMA Online"),
        build_string_entry("ProductVersion", &ver_str),
    ];
    let string_table = build_version_node(1, 0, "040904B0", &[], &strings);
    let string_file_info = build_version_node(1, 0, "StringFileInfo", &[], &[string_table]);
    let translation_val = [0x09u8, 0x04, 0xB0, 0x04];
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

fn build_res_file(version_blob: &[u8]) -> Vec<u8> {
    let mut res = Vec::with_capacity(64 + version_blob.len());
    push_u32(&mut res, 0);
    push_u32(&mut res, 32);
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0x0000);
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 0x0000);
    push_u32(&mut res, 0);
    push_u16(&mut res, 0);
    push_u16(&mut res, 0);
    push_u32(&mut res, 0);
    push_u32(&mut res, 0);

    push_u32(&mut res, u32::try_from(version_blob.len()).expect("version blob too large"));
    push_u32(&mut res, 32);
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 16); // RT_VERSION
    push_u16(&mut res, 0xFFFF);
    push_u16(&mut res, 1); // VS_VERSION_INFO = #1
    push_u32(&mut res, 0);
    push_u16(&mut res, 0x0030);
    push_u16(&mut res, 0x0409);
    push_u32(&mut res, 0);
    push_u32(&mut res, 0);

    res.extend_from_slice(version_blob);
    pad4(&mut res);
    res
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "4.3.0".to_owned());
    let (maj, min, pat, bld) = parse_quad_version(&pkg_ver);
    let blob = build_vs_version_info_blob(maj, min, pat, bld);
    let res = build_res_file(&blob);

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_path = out_dir.join("karma_launcher_version.res");
    fs::write(&res_path, res).expect("failed to write version .res");
    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}
