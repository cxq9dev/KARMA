use std::collections::HashMap;
use std::env;
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::PathBuf;

/// 64-bit FNV-1a hash (mirrors `src/trainer.rs::fnv1a_64`).
const fn fnv1a_64(s: &str) -> u64 {
    let bytes = s.as_bytes();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    h
}

/// Per-entry SplitMix64 rolling mixer (mirrors `src/trainer.rs::rva_mix64`).
const fn rva_mix64(idx: u64, key_hash: u64) -> u64 {
    let mut z = key_hash
        .wrapping_add(idx.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(0xD1B5_4A32_D192_ED03);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

const fn mask_rva_u64(val: u64, idx: u64, key_hash: u64) -> u64 {
    let rot = ((idx % 53) + 7) as u32;
    val.rotate_left(rot) ^ rva_mix64(idx, key_hash)
}

const fn mask_rva_u32(val: u32, idx: u64, key_hash: u64) -> u32 {
    let rot = ((idx % 25) + 5) as u32;
    val.rotate_left(rot) ^ (rva_mix64(idx, key_hash) as u32)
}

fn find_json_section_object<'a>(text: &'a str, section_key: &str) -> Option<&'a str> {
    let needle = format!("\"{section_key}\"");
    let start = text.find(&needle)?;
    let rest = &text[start + needle.len()..];
    let open = rest.find('{')?;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut esc = false;
    for (idx, b) in rest[open..].bytes().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&rest[open + 1..open + idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_flat_hex_pairs(slice: &str, out: &mut Vec<(String, u64)>) {
    let bytes = slice.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            i += 1;
            continue;
        }
        let ks = i + 1;
        i += 1;
        while i < bytes.len() && bytes[i] != b'"' {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
            } else {
                i += 1;
            }
        }
        if i >= bytes.len() {
            break;
        }
        let key = &slice[ks..i];
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b':' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || matches!(bytes[i], b'{' | b'[') {
            continue;
        }
        let tok_slice = if bytes[i] == b'"' {
            let vs = i + 1;
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if i >= bytes.len() {
                break;
            }
            let s = &slice[vs..i];
            i += 1;
            s.trim()
        } else {
            let vs = i;
            while i < bytes.len()
                && !matches!(bytes[i], b',' | b'}' | b']' | b'\n' | b'\r' | b' ' | b'\t')
            {
                i += 1;
            }
            slice[vs..i].trim()
        };
        let parsed = if let Some(hex) = tok_slice
            .strip_prefix("0x")
            .or_else(|| tok_slice.strip_prefix("0X"))
        {
            u64::from_str_radix(hex, 16).ok()
        } else {
            tok_slice.parse::<u64>().ok()
        };
        if let Some(val) = parsed {
            if val != 0 && !key.is_empty() && key != "schema_version" {
                out.push((key.to_owned(), val));
            }
        }
    }
}

fn parse_veh_mod_categories(text: &str) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    let Some(slice) = find_json_section_object(text, "veh_mod_categories") else {
        return out;
    };
    let mut raw = Vec::new();
    parse_flat_hex_pairs(slice, &mut raw);
    for (k, v) in raw {
        if v != 0 && v <= u32::MAX as u64 {
            out.push((k, v as u32));
        }
    }
    out
}

fn extract_json_str(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let pos = body.find(&needle)?;
    let rest = &body[pos + needle.len()..];
    let colon = rest.find(':')?;
    let s = rest[colon + 1..].trim_start().strip_prefix('"')?;
    let end = s.find('"')?;
    Some(s[..end].to_owned())
}

fn parse_builtin_vehicles(text: &str) -> Vec<(String, String, u64)> {
    let mut out = Vec::new();
    let Some(arr_start) = text.find("\"builtin_cheat_vehicles\"") else {
        return out;
    };
    let rest = &text[arr_start..];
    let Some(open) = rest.find('[') else {
        return out;
    };
    let Some(close) = rest[open..].find(']') else {
        return out;
    };
    let slice = &rest[open + 1..open + close];
    for entry in slice.split('{').skip(1) {
        let Some(body) = entry.split('}').next() else {
            continue;
        };
        let raw_name = extract_json_str(body, "name").unwrap_or_else(|| "Vehicle".into());
        let category =
            extract_json_str(body, "category").unwrap_or_else(|| "Built-In Cheats".into());
        let mut pairs = Vec::new();
        parse_flat_hex_pairs(body, &mut pairs);
        if let Some((_, h64)) = pairs.into_iter().find(|(k, _)| k == "hash64") {
            out.push((raw_name, category, h64));
        }
    }
    out
}

fn parse_rva_entries(text: &str) -> Vec<(u64, u64)> {
    let mut raw_pairs: Vec<(String, u64)> = Vec::new();
    let mut found_section = false;
    for sec in ["globals", "offsets", "hooks", "functions", "patches", "hashes"] {
        if let Some(obj) = find_json_section_object(text, sec) {
            found_section = true;
            parse_flat_hex_pairs(obj, &mut raw_pairs);
        }
    }
    if !found_section {
        parse_flat_hex_pairs(text, &mut raw_pairs);
    }

    // Check for zero FNV-1a collisions across distinct key names, deduplicate identical keys.
    let mut by_hash: HashMap<u64, (String, u64)> = HashMap::with_capacity(raw_pairs.len());
    for (k, v) in raw_pairs {
        let h = fnv1a_64(&k);
        if let Some((prev_k, _)) = by_hash.get(&h) {
            assert!(
                prev_k == &k,
                "FNV-1a 64-bit collision between RVA keys '{prev_k}' and '{k}' (0x{h:016X})"
            );
            continue;
        }
        by_hash.insert(h, (k, v));
    }
    // Sort strictly by key hash for deterministic builds and zero source-order leakage.
    let mut entries: Vec<(u64, u64)> = by_hash.into_iter().map(|(h, (_, v))| (h, v)).collect();
    entries.sort_unstable_by_key(|&(h, _)| h);
    entries
}

fn generate_empty_rs() -> String {
    String::from(
        "pub const HAS_EMBEDDED_RVAS: bool = false;\n\
         pub const EMBEDDED_RVA_PAIRS: &[(u64, u64)] = &[];\n\
         pub const EMBEDDED_VEH_MOD_CATS: &[(&str, u32)] = &[];\n\
         pub const EMBEDDED_BUILTIN_VEHS: &[(&str, &str, u64)] = &[];\n",
    )
}

fn generate_packed_rs(text: &str) -> String {
    let rvas = parse_rva_entries(text);
    if rvas.is_empty() {
        return generate_empty_rs();
    }
    let veh_mod_cats = parse_veh_mod_categories(text);
    let builtin_vehs = parse_builtin_vehicles(text);

    let mut out = String::with_capacity(rvas.len() * 44 + veh_mod_cats.len() * 40 + 512);
    out.push_str("pub const HAS_EMBEDDED_RVAS: bool = true;\n");
    out.push_str("pub const EMBEDDED_RVA_PAIRS: &[(u64, u64)] = &[\n");
    for (idx, &(kh, val)) in rvas.iter().enumerate() {
        let masked = mask_rva_u64(val, idx as u64, kh);
        let _ = writeln!(out, "    (0x{kh:016X}u64, 0x{masked:016X}u64),");
    }
    out.push_str("];\n");

    out.push_str("pub const EMBEDDED_VEH_MOD_CATS: &[(&str, u32)] = &[\n");
    for (idx, (label, h32)) in veh_mod_cats.iter().enumerate() {
        let kh = fnv1a_64(label);
        let masked = mask_rva_u32(*h32, idx as u64, kh);
        let _ = writeln!(out, "    ({label:?}, 0x{masked:08X}u32),");
    }
    out.push_str("];\n");

    out.push_str("pub const EMBEDDED_BUILTIN_VEHS: &[(&str, &str, u64)] = &[\n");
    for (idx, (name, cat, h64)) in builtin_vehs.iter().enumerate() {
        let kh = fnv1a_64(name);
        let masked = mask_rva_u64(*h64, idx as u64, kh);
        let _ = writeln!(out, "    ({name:?}, {cat:?}, 0x{masked:016X}u64),");
    }
    out.push_str("];\n");
    out
}

/// Minifies valid UTF-8 JSON by stripping all whitespace outside string literals.
/// Preserves string contents byte-for-byte (including escapes and multi-byte UTF-8)
/// and verifies balanced `{}`/`[]` nesting before returning.
fn minify_json(raw: &str) -> Option<String> {
    let trimmed = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let mut out = Vec::with_capacity(trimmed.len());
    let mut in_str = false;
    let mut escaped = false;
    let mut depth = 0usize;

    for &b in trimmed.as_bytes() {
        if in_str {
            out.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b' ' | b'\t' | b'\r' | b'\n' => {}
            b'"' => {
                in_str = true;
                out.push(b);
            }
            b'{' | b'[' => {
                depth += 1;
                out.push(b);
            }
            b'}' | b']' => {
                depth = depth.checked_sub(1)?;
                out.push(b);
            }
            _ => out.push(b),
        }
    }

    if in_str || depth != 0 || out.is_empty() {
        return None;
    }
    String::from_utf8(out).ok()
}

fn emit_embedded_names(out_dir: &PathBuf) {
    println!("cargo:rerun-if-env-changed=KARMA_EMBED_NAMES_PATH");
    let json_dst = out_dir.join("embedded_names.json");
    let rs_dst = out_dir.join("embedded_names_gen.rs");

    // Keep zero-cheats `coop-standalone` (`online/dxgi.dll`) lean with zero trainer catalog data.
    if env::var_os("CARGO_FEATURE_COOP_STANDALONE").is_some() {
        fs::write(&json_dst, b"").expect("write empty embedded_names.json");
        fs::write(
            &rs_dst,
            "pub const HAS_EMBEDDED_NAMES: bool = false;\n\
             pub const EMBEDDED_NAMES_JSON: &str = \"\";\n",
        )
        .expect("write empty embedded_names_gen.rs");
        return;
    }

    let candidate: Option<PathBuf> = env::var_os("KARMA_EMBED_NAMES_PATH")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR")?);
            let fallback = manifest
                .parent()?
                .join("scratch")
                .join("release_pkg")
                .join("names_sanitized.json");
            fallback.is_file().then_some(fallback)
        });

    if let Some(src) = candidate {
        println!("cargo:rerun-if-changed={}", src.display());
        if let Ok(raw) = fs::read_to_string(&src) {
            if let Some(compact) = minify_json(&raw) {
                fs::write(&json_dst, compact.as_bytes()).expect("write embedded_names.json");
                fs::write(
                    &rs_dst,
                    "pub const HAS_EMBEDDED_NAMES: bool = true;\n\
                     pub const EMBEDDED_NAMES_JSON: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/embedded_names.json\"));\n",
                )
                .expect("write embedded_names_gen.rs");
                return;
            }
        }
    }

    fs::write(&json_dst, b"").expect("write empty embedded_names.json");
    fs::write(
        &rs_dst,
        "pub const HAS_EMBEDDED_NAMES: bool = false;\n\
         pub const EMBEDDED_NAMES_JSON: &str = \"\";\n",
    )
    .expect("write empty embedded_names_gen.rs");
}

fn emit_preview_version_res(out_dir: &PathBuf) {
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    fn push_u16(buf: &mut Vec<u8>, v: u16) {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fn push_u32(buf: &mut Vec<u8>, v: u32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    fn push_utf16z(buf: &mut Vec<u8>, s: &str) {
        for u in s.encode_utf16() {
            push_u16(buf, u);
        }
        push_u16(buf, 0);
    }
    fn pad4(buf: &mut Vec<u8>) {
        while buf.len() % 4 != 0 {
            buf.push(0);
        }
    }
    fn node(w_type: u16, w_val_len: u16, key: &str, val: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
        let mut b = Vec::with_capacity(64 + val.len());
        push_u16(&mut b, 0);
        push_u16(&mut b, w_val_len);
        push_u16(&mut b, w_type);
        push_utf16z(&mut b, key);
        if !val.is_empty() {
            pad4(&mut b);
            b.extend_from_slice(val);
        }
        for c in children {
            pad4(&mut b);
            b.extend_from_slice(c);
        }
        let len = u16::try_from(b.len()).expect("VS_VERSIONINFO node overflow");
        b[0..2].copy_from_slice(&len.to_le_bytes());
        b
    }
    fn str_entry(k: &str, v: &str) -> Vec<u8> {
        let mut vb = Vec::with_capacity((v.len() + 1) * 2);
        push_utf16z(&mut vb, v);
        node(1, (vb.len() / 2) as u16, k, &vb, &[])
    }

    let raw = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "4.3.0".to_owned());
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let (maj, min, pat, bld) = (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    );
    let ver_str = format!("{maj}.{min}.{pat}.{bld}");
    let mut fixed = Vec::with_capacity(52);
    push_u32(&mut fixed, 0xFEEF_04BD);
    push_u32(&mut fixed, 0x0001_0000);
    push_u32(&mut fixed, ((maj as u32) << 16) | (min as u32));
    push_u32(&mut fixed, ((pat as u32) << 16) | (bld as u32));
    push_u32(&mut fixed, ((maj as u32) << 16) | (min as u32));
    push_u32(&mut fixed, ((pat as u32) << 16) | (bld as u32));
    push_u32(&mut fixed, 0x0000_003F);
    push_u32(&mut fixed, 0x0000_0000);
    push_u32(&mut fixed, 0x0004_0004);
    push_u32(&mut fixed, 0x0000_0001);
    push_u32(&mut fixed, 0x0000_0000);
    push_u32(&mut fixed, 0x0000_0000);
    push_u32(&mut fixed, 0x0000_0000);

    let strings = vec![
        str_entry("CompanyName", "KARMA DX12"),
        str_entry("FileDescription", "KARMA DX12 Desktop Preview"),
        str_entry("FileVersion", &ver_str),
        str_entry("InternalName", "karma-preview"),
        str_entry("LegalCopyright", "KARMA DX12"),
        str_entry("OriginalFilename", "karma-preview.exe"),
        str_entry("ProductName", "KARMA DX12"),
        str_entry("ProductVersion", &ver_str),
    ];
    let st = node(1, 0, "040904B0", &[], &strings);
    let sfi = node(1, 0, "StringFileInfo", &[], &[st]);
    let var = node(0, 4, "Translation", &[0x09, 0x04, 0xB0, 0x04], &[]);
    let vfi = node(1, 0, "VarFileInfo", &[], &[var]);
    let blob = node(0, fixed.len() as u16, "VS_VERSION_INFO", &fixed, &[sfi, vfi]);

    let mut res = Vec::with_capacity(64 + blob.len());
    for v in [0u32, 32] {
        push_u32(&mut res, v);
    }
    for v in [0xFFFFu16, 0, 0xFFFF, 0] {
        push_u16(&mut res, v);
    }
    push_u32(&mut res, 0);
    for v in [0u16, 0] {
        push_u16(&mut res, v);
    }
    push_u32(&mut res, 0);
    push_u32(&mut res, 0);
    push_u32(&mut res, blob.len() as u32);
    push_u32(&mut res, 32);
    for v in [0xFFFFu16, 16, 0xFFFF, 1] {
        push_u16(&mut res, v);
    }
    push_u32(&mut res, 0);
    push_u16(&mut res, 0x0030);
    push_u16(&mut res, 0x0409);
    push_u32(&mut res, 0);
    push_u32(&mut res, 0);
    res.extend_from_slice(&blob);
    pad4(&mut res);

    let res_path = out_dir.join("karma_preview_version.res");
    fs::write(&res_path, res).expect("write karma_preview_version.res");
    println!(
        "cargo:rustc-link-arg-bin=karma-preview={}",
        res_path.display()
    );
}

fn main() {
    println!("cargo:rerun-if-env-changed=KARMA_EMBED_RVAS_PATH");
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR set by cargo"));
    emit_preview_version_res(&out_dir);
    emit_embedded_names(&out_dir);

    let dst = out_dir.join("embedded_rvas_gen.rs");

    let candidate: Option<PathBuf> = env::var_os("KARMA_EMBED_RVAS_PATH")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR")?);
            let fallback = manifest
                .parent()?
                .join("scratch")
                .join("release_pkg")
                .join("rvas_sanitized.json");
            fallback.is_file().then_some(fallback)
        });

    if let Some(src) = candidate {
        println!("cargo:rerun-if-changed={}", src.display());
        if let Ok(text) = fs::read_to_string(&src) {
            if !text.trim().is_empty() {
                let code = generate_packed_rs(&text);
                fs::write(&dst, code).expect("write embedded_rvas_gen.rs");
                return;
            }
        }
    }

    fs::write(&dst, generate_empty_rs()).expect("write empty embedded_rvas_gen.rs");
}
