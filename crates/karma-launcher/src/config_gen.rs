//! Pure `server.toml` generation, direct-connect parsing, safe Online-Only DLL staging,
//! `karmaStuff/auto_join.json` serialization, and universal DirectX 12 runner launching.

use std::collections::{HashSet, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Standard Windows PE Optional Header `Subsystem` value (`IMAGE_SUBSYSTEM_XBOX = 14`) used to
/// detect console executables that cannot be launched directly as native Windows processes.
const PE_SUBSYSTEM_CONSOLE_XBOX: u16 = 14;

/// Inspects a PE file's header (first 4 KiB only) and returns `true` when it targets the console
/// subsystem (`IMAGE_SUBSYSTEM_XBOX == 14`) rather than native Windows Desktop (`GUI`/`CUI`).
pub fn is_console_pe_binary(path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut buf = [0u8; 4096];
    let Ok(n) = file.read(&mut buf) else {
        return false;
    };
    if n < 0x40 || &buf[0..2] != b"MZ" {
        return false;
    }
    let pe_off = u32::from_le_bytes([buf[0x3C], buf[0x3D], buf[0x3E], buf[0x3F]]) as usize;
    let opt_off = pe_off.saturating_add(24);
    let subsys_off = opt_off.saturating_add(68);
    if subsys_off + 2 > n || &buf[pe_off..pe_off + 4] != b"PE\0\0" {
        return false;
    }
    let magic = u16::from_le_bytes([buf[opt_off], buf[opt_off + 1]]);
    if magic != 0x010B && magic != 0x020B {
        return false;
    }
    let subsystem = u16::from_le_bytes([buf[subsys_off], buf[subsys_off + 1]]);
    subsystem == PE_SUBSYSTEM_CONSOLE_XBOX
}

use anyhow::{Context, bail};
use karma_mp_proto::RoomCode;

use crate::model::{
    AutoJoinPayload, DllInstallMode, HostServerConfig, LauncherProfile, ServerEntry,
    ensure_valid_uid, normalize_trainer_menu_policy, sanitize_hex_uid,
};

/// Result of parsing the `Direct Connect` input box (`IP:Port` or 6-char room code).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectConnectTarget {
    RoomCode { code: String, password: String },
    IpPort { address: String, password: String },
}

/// Parses a user's direct-connect string (`"1.2.3.4:27025"`, `"ABC-7K9"`, `"ABC-7K9:secret"`,
/// `"myhost:27025"`, or `"[2001:db8::1]:27025"`).
pub fn parse_direct_connect(raw: &str, fallback_password: &str) -> Result<DirectConnectTarget, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter an IP:Port or 6-character room code.".to_owned());
    }
    // `v4.2.9` (`P2-3`): Check IPv6 brackets/multi-colon, dotted hostnames/IPv4s, and `host:port`
    // BEFORE Crockford room-code parsing so 6-char hostnames (e.g. `srv123:27025` or `ab.cd`)
    // are never misparsed as room codes!
    let looks_like_ip_or_domain =
        trimmed.contains('.') || trimmed.starts_with('[') || trimmed.matches(':').count() > 1;
    if !looks_like_ip_or_domain {
        if let Some((left, right)) = trimmed.split_once(':') {
            let left_t = left.trim();
            let right_t = right.trim();
            let is_numeric_host_port =
                !left_t.contains('-') && right_t.parse::<u16>().is_ok_and(|p| p > 0);
            if !is_numeric_host_port
                && let Some(rc) = RoomCode::parse(left_t)
            {
                let pw = if !right_t.is_empty() {
                    right_t.to_owned()
                } else {
                    fallback_password.trim().to_owned()
                };
                return Ok(DirectConnectTarget::RoomCode {
                    code: rc.format_string(),
                    password: pw,
                });
            }
        } else if let Some(rc) = RoomCode::parse(trimmed) {
            return Ok(DirectConnectTarget::RoomCode {
                code: rc.format_string(),
                password: fallback_password.trim().to_owned(),
            });
        }
    }
    // Otherwise treat as `host:port` (or bare host/IP defaulting to `:27025`).
    let has_port = if trimmed.starts_with('[') {
        trimmed.contains("]:")
    } else {
        trimmed.rfind(':').is_some_and(|idx| {
            trimmed[idx + 1..]
                .parse::<u16>()
                .is_ok_and(|p| p > 0)
        })
    };
    let address = if has_port {
        trimmed.to_owned()
    } else if trimmed.contains(':') && !trimmed.starts_with('[') {
        format!("[{trimmed}]:27025")
    } else {
        format!("{trimmed}:27025")
    };
    Ok(DirectConnectTarget::IpPort {
        address,
        password: fallback_password.trim().to_owned(),
    })
}

/// Escapes a string safely as a TOML basic string literal (`"..."`).
pub fn toml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Resolves the target `server.toml` path relative to `server_exe_path`'s parent directory
/// (matching `HostProcessManager::start`) unless `server_toml_path` is already absolute.
pub fn resolve_server_toml_path(cfg: &HostServerConfig) -> PathBuf {
    let exe = crate::host_proc::HostProcessManager::resolve_server_exe(&cfg.server_exe_path);
    let work_dir = exe
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let raw_toml = cfg.server_toml_path.trim();
    let p = PathBuf::from(if raw_toml.is_empty() {
        "server.toml"
    } else {
        raw_toml
    });
    if p.is_absolute() {
        p
    } else {
        work_dir.join(p)
    }
}

/// Generates a clean, valid `server.toml` compatible with `crates/karma-server`.
pub fn generate_server_toml(cfg: &HostServerConfig) -> String {
    let tags: String = cfg
        .tags
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(",");
    let relays: Vec<String> = if cfg.register_master_list {
        cfg.master_relays
            .iter()
            .map(|r| r.trim())
            .filter(|r| !r.is_empty())
            .map(toml_escape)
            .collect()
    } else {
        Vec::new()
    };
    let admins: Vec<String> = cfg
        .admins
        .split([',', ';', '\n', '\r'])
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(toml_escape)
        .collect();
    let max_players = cfg.max_players.clamp(2, 64);
    let autosave = cfg.autosave_secs.max(10);
    let mut out = String::with_capacity(640);
    out.push_str("# Generated by KARMA Online Launcher\n");
    out.push_str(&format!("name = {}\n", toml_escape(cfg.name.trim())));
    out.push_str(&format!(
        "description = {}\n",
        toml_escape(cfg.description.trim())
    ));
    out.push_str(&format!("tags = {}\n", toml_escape(&tags)));
    out.push_str(&format!(
        "bind_addr = {}\n",
        toml_escape(cfg.bind_addr.trim())
    ));
    if !cfg.public_addr.trim().is_empty() {
        out.push_str(&format!(
            "public_addr = {}\n",
            toml_escape(cfg.public_addr.trim())
        ));
    }
    out.push_str(&format!("max_players = {max_players}\n"));
    if !cfg.password.trim().is_empty() {
        out.push_str(&format!("password = {}\n", toml_escape(cfg.password.trim())));
    }
    out.push_str(&format!("public = {}\n", cfg.register_master_list));
    out.push_str(&format!("friendly_fire = {}\n", cfg.friendly_fire));
    out.push_str(&format!(
        "fair_play_no_godmode = {}\n",
        cfg.fair_play_no_godmode
    ));
    out.push_str(&format!(
        "allow_trainer_menu = {}\n",
        toml_escape(normalize_trainer_menu_policy(&cfg.allow_trainer_menu))
    ));
    out.push_str(&format!("admins = [{}]\n", admins.join(", ")));
    out.push_str(&format!("master_relays = [{}]\n", relays.join(", ")));
    out.push_str(&format!("db_path = {}\n", toml_escape(cfg.db_path.trim())));
    out.push_str(&format!(
        "resources_dir = {}\n",
        toml_escape(cfg.resources_dir.trim())
    ));
    out.push_str(&format!("autosave_secs = {autosave}\n"));
    out
}

/// Checks whether an existing DLL on disk is a KARMA proxy DLL (ASCII or UTF-16LE marker) so
/// staging NEVER overwrites an unrelated third-party graphics/system DLL.
pub fn is_karma_proxy_dll(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    const ASCII_MARKERS: &[&[u8]] = &[
        b"KARMADX12ProxyMarker",
        b"KARMA DX12",
        b"KARMA Online",
        b"karma_dx12_proxy",
        b"karma_proxy.log",
        b"karma_proxy_entry",
        b"karmaStuff",
    ];
    if ASCII_MARKERS
        .iter()
        .any(|needle| bytes.windows(needle.len()).any(|w| w == *needle))
    {
        return true;
    }
    // Check UTF-16LE `VS_VERSION_INFO` strings embedded in v4.1.5+ KARMA DLLs.
    for marker in ["KARMA DX12", "karma_dx12_proxy"] {
        let utf16_marker: Vec<u8> = marker
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        if bytes
            .windows(utf16_marker.len())
            .any(|w| w == utf16_marker.as_slice())
        {
            return true;
        }
    }
    false
}

/// Searches standard locations next to `launcher_dir` for the bundled Online-Only `dxgi.dll`.
pub fn find_bundled_online_dll(launcher_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        launcher_dir.join("bins").join("online").join("dxgi.dll"),
        launcher_dir.join("online").join("dxgi.dll"),
        launcher_dir.join("dxgi.dll"),
        launcher_dir
            .join("target")
            .join("release")
            .join("variants")
            .join("online")
            .join("dxgi.dll"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

/// Splits a simple command-line arguments string into tokens, respecting `"..."` quotes.
pub fn split_launch_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

/// `v4.2.9` (`P1-14`): Atomically writes `contents` to `target` via sibling `.tmp` + rename so
/// the running game's 1 Hz `poll_live_auto_join_file()` NEVER observes a partially written file!
pub fn write_file_atomic(target: &Path, contents: &str) -> anyhow::Result<()> {
    let tmp_name = format!(
        ".{}.{}.tmp",
        target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("auto_join.json"),
        std::process::id()
    );
    let tmp_path = target
        .parent()
        .map(|p| p.join(&tmp_name))
        .unwrap_or_else(|| PathBuf::from(&tmp_name));
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp_path)
            .with_context(|| format!("Failed to create temp file {}", tmp_path.display()))?;
        f.write_all(contents.as_bytes())
            .with_context(|| format!("Failed to write temp file {}", tmp_path.display()))?;
        let _ = f.sync_all();
    }
    if let Err(first_err) = std::fs::rename(&tmp_path, target) {
        std::thread::sleep(std::time::Duration::from_millis(15));
        if let Err(_second_err) = std::fs::rename(&tmp_path, target) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(first_err)
                .with_context(|| format!("Failed to atomically rename into {}", target.display()));
        }
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct StagedJoinSummary {
    pub auto_join_path: PathBuf,
    pub staged_dll_path: Option<PathBuf>,
    pub dll_note: String,
}

/// Returns `true` when `dir` / `exe_path` looks like a desktop game launcher front-end root
/// (PyInstaller `_internal\`, WebView2 `WebView2Loader.dll`, Electron `resources\app.asar`,
/// or a launcher `.exe` alongside an `engines\` subfolder — with NO direct `D3D12Core.dll`
/// engine runtime in `dir`). Placing `dxgi.dll` next to such a launcher breaks its own UI.
pub fn is_desktop_launcher_root(dir: &Path, exe_path: &Path) -> bool {
    let exe_low = exe_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let exe_is_launcher = exe_low.contains("launcher")
        || exe_low.contains("updater")
        || exe_low.contains("installer");
    let has_direct_agility = !exe_is_launcher
        && (dir.join("D3D12Core.dll").is_file()
            || dir.join("D3D12").join("D3D12Core.dll").is_file());
    if has_direct_agility {
        return false;
    }
    let has_engines = dir.join("engines").is_dir();
    let has_internal = dir.join("_internal").is_dir();
    let has_webview2 = dir.join("WebView2Loader.dll").is_file()
        || dir.join("_internal").join("WebView2Loader.dll").is_file();
    let has_electron = dir.join("resources").join("app.asar").is_file()
        || dir.join("chrome_100_percent.pak").is_file();
    if has_engines || has_internal || has_webview2 || has_electron {
        return true;
    }
    exe_is_launcher && (dir.join("mods").is_dir() || dir.join("bin").is_dir() || dir.join("bins").is_dir())
}

/// Scans standard engine subfolders (`engines\*\bin`, `engines\*`, `bins\*`, `bins`, `bin`)
/// under a desktop launcher root for actual game/runner binary folders.
pub fn find_engine_bin_candidates(launcher_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push_if_has_exe = |cand: PathBuf| {
        if !cand.is_dir() || out.iter().any(|p| p == &cand) {
            return;
        }
        let has_exe = std::fs::read_dir(&cand)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .any(|e| {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                e.path().is_file()
                    && name.ends_with(".exe")
                    && !name.contains("launcher")
                    && !name.contains("installer")
                    && !name.contains("updater")
                    && !name.starts_with("unins")
            });
        if has_exe {
            out.push(cand);
        }
    };
    for container in ["engines", "bins"] {
        let cdir = launcher_root.join(container);
        if let Ok(rd) = std::fs::read_dir(&cdir) {
            for ent in rd.filter_map(|e| e.ok()) {
                let p = ent.path();
                if p.is_dir() {
                    push_if_has_exe(p.join("bin"));
                    push_if_has_exe(p.join("bins"));
                    push_if_has_exe(p);
                }
            }
        }
    }
    for direct in ["bin", "bins"] {
        push_if_has_exe(launcher_root.join(direct));
    }
    out
}

/// Stages the pure Online-Only DLL (if available and safe to place) and writes
/// `<runner_dir>/karmaStuff/auto_join.json` (schema v1).
pub fn stage_join_files(
    runner_exe: &Path,
    bundled_online_dll: Option<&Path>,
    install_mode: DllInstallMode,
    payload: &AutoJoinPayload,
) -> anyhow::Result<StagedJoinSummary> {
    let runner_dir = runner_exe
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .context("Configured runner executable has no parent directory")?;
    let launcher_root = is_desktop_launcher_root(runner_dir, runner_exe);
    let mods_dir = runner_dir.join("mods");
    let use_mods_coex = launcher_root
        && (mods_dir.is_dir() || mods_dir.join("KARMADX12.dll").is_file());
    if launcher_root && !use_mods_coex {
        let engines = find_engine_bin_candidates(runner_dir);
        if let Some(first_eng) = engines.first() {
            bail!(
                "This folder looks like a desktop game launcher, not the game engine folder. Installing {} next to the launcher can break its UI. Pick the engine .exe inside {} in Settings (or create a mods\\ folder for mods\\KARMADX12.dll coexistence).",
                install_mode.filename(),
                first_eng.display()
            );
        }
        bail!(
            "This folder looks like a desktop game launcher, not the game engine folder. Installing {} next to the launcher can break its UI. Pick your game engine .exe in Settings instead (or use a mods\\ folder).",
            install_mode.filename()
        );
    }

    let stuff_dir = if use_mods_coex {
        mods_dir.join("karmaStuff")
    } else {
        runner_dir.join("karmaStuff")
    };
    std::fs::create_dir_all(&stuff_dir)
        .with_context(|| format!("Failed to create {}", stuff_dir.display()))?;

    let mut staged_dll_path = None;
    let dll_note;

    if let Some(src_dll) = bundled_online_dll
        && src_dll.is_file()
    {
        let (dst_dll, target_label) = if use_mods_coex {
            std::fs::create_dir_all(&mods_dir)
                .with_context(|| format!("Failed to create {}", mods_dir.display()))?;
            (mods_dir.join("KARMADX12.dll"), "mods\\KARMADX12.dll")
        } else {
            (runner_dir.join(install_mode.filename()), install_mode.filename())
        };
        let dst_exists = dst_dll.exists();
        if dst_exists && !is_karma_proxy_dll(&dst_dll) {
            bail!(
                "Refusing to overwrite non-KARMA {} at {}. Switch Install Mode to {} in Settings.",
                target_label,
                dst_dll.display(),
                match install_mode {
                    DllInstallMode::DxgiDll => DllInstallMode::VersionDll.filename(),
                    DllInstallMode::VersionDll => DllInstallMode::DxgiDll.filename(),
                }
            );
        }
        let needs_copy = if !dst_exists {
            true
        } else {
            let src_meta = std::fs::metadata(src_dll).ok();
            let dst_meta = std::fs::metadata(&dst_dll).ok();
            match (src_meta, dst_meta) {
                (Some(s), Some(d)) => {
                    s.len() != d.len()
                        || s.modified().ok() > d.modified().ok()
                }
                _ => true,
            }
        };
        if needs_copy {
            std::fs::copy(src_dll, &dst_dll).with_context(|| {
                format!(
                    "Failed to stage Online-Only DLL to {}",
                    dst_dll.display()
                )
            })?;
            dll_note = if use_mods_coex {
                "Launcher root detected — staged Online-Only mods\\KARMADX12.dll (launcher UI untouched)".to_owned()
            } else {
                format!("Staged Online-Only {target_label}")
            };
        } else {
            dll_note = format!("{target_label} already up to date");
        }
        staged_dll_path = Some(dst_dll);
    } else {
        dll_note = "Using existing DLL in runner folder".to_owned();
    }

    let auto_join_path = stuff_dir.join("auto_join.json");
    let json = serde_json::to_string_pretty(payload)?;
    write_file_atomic(&auto_join_path, &json)
        .with_context(|| format!("Failed to write {}", auto_join_path.display()))?;
    let _ = write_trainer_config_uid(&stuff_dir.join("karmaConfig.ini"), &payload.player_uid);

    Ok(StagedJoinSummary {
        auto_join_path,
        staged_dll_path,
        dll_note,
    })
}

fn validate_runner_exe(profile: &LauncherProfile) -> anyhow::Result<PathBuf> {
    let exe_str = profile.runner_exe_path.trim();
    if exe_str.is_empty() {
        bail!("Set your DirectX 12 runner executable path in Settings first.");
    }
    let runner_exe = PathBuf::from(exe_str);
    if !runner_exe.is_file() {
        bail!("Configured runner executable was not found: {}", runner_exe.display());
    }
    if is_console_pe_binary(&runner_exe) {
        bail!(
            "Selected file is a console PE binary, not a Windows DirectX 12 runner executable. Pick your PC runner/launcher .exe in Settings."
        );
    }
    Ok(runner_exe)
}

/// Writes `karmaStuff/auto_join.json` directly into `<runner_dir>/karmaStuff/` WITHOUT
/// overwriting the already-loaded `dxgi.dll`/`version.dll` (avoiding Windows
/// `ERROR_SHARING_VIOLATION` while the game is running!).
pub fn stage_join_running_game(
    server: &ServerEntry,
    password: &str,
    profile: &LauncherProfile,
) -> anyhow::Result<StagedJoinSummary> {
    let runner_exe = validate_runner_exe(profile)?;
    let runner_dir = runner_exe
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .context("Configured runner executable has no parent directory")?;

    // Check that a proxy DLL exists in the runner folder without opening it for write!
    let mods_dll = runner_dir.join("mods").join("KARMADX12.dll");
    let use_mods_coex = is_desktop_launcher_root(runner_dir, &runner_exe)
        && (mods_dll.is_file() || runner_dir.join("mods").join("karmaStuff").is_dir());
    let preferred_dll = runner_dir.join(profile.install_mode.filename());
    let alt_dll = runner_dir.join(match profile.install_mode {
        DllInstallMode::DxgiDll => DllInstallMode::VersionDll.filename(),
        DllInstallMode::VersionDll => DllInstallMode::DxgiDll.filename(),
    });
    let existing_dll = if use_mods_coex && mods_dll.is_file() {
        Some(mods_dll)
    } else if preferred_dll.is_file() {
        Some(preferred_dll)
    } else if alt_dll.is_file() {
        Some(alt_dll)
    } else if mods_dll.is_file() {
        Some(mods_dll)
    } else {
        None
    };
    let stuff_dir = if use_mods_coex {
        runner_dir.join("mods").join("karmaStuff")
    } else {
        runner_dir.join("karmaStuff")
    };
    std::fs::create_dir_all(&stuff_dir)
        .with_context(|| format!("Failed to create {}", stuff_dir.display()))?;
    let payload = AutoJoinPayload::from_server(server, password, profile);
    let auto_join_path = stuff_dir.join("auto_join.json");
    let json = serde_json::to_string_pretty(&payload)?;
    write_file_atomic(&auto_join_path, &json)
        .with_context(|| format!("Failed to write {}", auto_join_path.display()))?;
    let _ = write_trainer_config_uid(&stuff_dir.join("karmaConfig.ini"), &payload.player_uid);

    let dll_note = if let Some(ref active_dll) = existing_dll {
        let dll_name = active_dll
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("dxgi.dll");
        format!("Detected {dll_name} (left untouched for running game)")
    } else {
        format!(
            "Warning: no {} or {} found in {} — launch via Join once if the game does not auto-connect.",
            DllInstallMode::DxgiDll.filename(),
            DllInstallMode::VersionDll.filename(),
            runner_dir.display()
        )
    };
    Ok(StagedJoinSummary {
        auto_join_path,
        staged_dll_path: existing_dll,
        dll_note,
    })
}

/// Stages `auto_join.json` + Online-Only DLL and spawns the configured DirectX 12 runner `.exe`.
pub fn launch_join_server(
    server: &ServerEntry,
    password: &str,
    profile: &LauncherProfile,
) -> anyhow::Result<StagedJoinSummary> {
    let runner_exe = validate_runner_exe(profile)?;
    let payload = AutoJoinPayload::from_server(server, password, profile);
    let launcher_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let bundled = find_bundled_online_dll(&launcher_dir);
    let summary = stage_join_files(
        &runner_exe,
        bundled.as_deref(),
        profile.install_mode,
        &payload,
    )?;

    let args = split_launch_args(&profile.runner_launch_args);
    let mut cmd = Command::new(&runner_exe);
    if let Some(dir) = runner_exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.args(&args);
    cmd.spawn()
        .with_context(|| format!("Failed to launch {}", runner_exe.display()))?;
    Ok(summary)
}

/// Resolves the active `karmaStuff` directory for `runner_exe`, honoring `mods\karmaStuff`
/// coexistence when `runner_exe` sits in a desktop launcher root with a `mods\` folder.
pub fn resolve_trainer_stuff_dir(runner_exe: &Path) -> Option<PathBuf> {
    let trimmed = runner_exe.to_string_lossy();
    if trimmed.trim().is_empty() {
        return None;
    }
    let runner_dir = if runner_exe.is_dir() {
        runner_exe
    } else {
        runner_exe.parent().filter(|p| !p.as_os_str().is_empty())?
    };
    let mods_dir = runner_dir.join("mods");
    let use_mods_coex = is_desktop_launcher_root(runner_dir, runner_exe)
        && (mods_dir.is_dir()
            || mods_dir.join("KARMADX12.dll").is_file()
            || mods_dir.join("karmaStuff").is_dir());
    if use_mods_coex {
        Some(mods_dir.join("karmaStuff"))
    } else {
        Some(runner_dir.join("karmaStuff"))
    }
}

/// Resolves the target trainer `karmaConfig.ini` path for `runner_exe`.
pub fn resolve_trainer_config_ini_path(runner_exe: &Path) -> Option<PathBuf> {
    resolve_trainer_stuff_dir(runner_exe).map(|dir| dir.join("karmaConfig.ini"))
}

/// Reads an existing persistent 32-char hexadecimal Player UID from a trainer `karmaConfig.ini`.
/// Prefers `[coop] player_uid = ...` and falls back to `coop_player_uid = ...` in any section.
pub fn read_trainer_config_uid(ini_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(ini_path).ok()?;
    let mut section = String::new();
    let mut primary_coop_uid: Option<String> = None;
    let mut fallback_uid: Option<String> = None;

    for raw_line in raw.lines() {
        let line = raw_line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val_clean = v.split([';', '#']).next().unwrap_or(v).trim();
        if section == "coop" && (key == "player_uid" || key == "coop_player_uid") {
            if let Some(uid) = sanitize_hex_uid(val_clean) {
                primary_coop_uid = Some(uid);
            }
        } else if key == "coop_player_uid"
            && fallback_uid.is_none()
            && let Some(uid) = sanitize_hex_uid(val_clean)
        {
            fallback_uid = Some(uid);
        }
    }
    primary_coop_uid.or(fallback_uid)
}

/// Atomically writes or updates `[coop] player_uid = <32-hex>` inside `karmaConfig.ini`
/// while preserving every other section, key, and comment untouched.
pub fn write_trainer_config_uid(ini_path: &Path, uid: &str) -> anyhow::Result<()> {
    let Some(clean_uid) = sanitize_hex_uid(uid) else {
        bail!("Invalid persistent Player UID (expected 32 lowercase hex characters).");
    };
    if let Some(parent) = ini_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }

    let rendered = if ini_path.is_file() {
        let existing = std::fs::read_to_string(ini_path)
            .with_context(|| format!("Failed to read {}", ini_path.display()))?;
        let eol = if existing.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut lines: Vec<String> = existing
            .lines()
            .map(|l| l.trim_end_matches('\r').to_owned())
            .collect();

        let mut section = String::new();
        let mut coop_header_idx: Option<usize> = None;
        let mut coop_end_idx: Option<usize> = None;
        let mut updated_coop_key = false;

        for (idx, raw_line) in lines.iter_mut().enumerate() {
            let trimmed = raw_line.trim_start_matches('\u{feff}').trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                if section == "coop" && coop_end_idx.is_none() {
                    coop_end_idx = Some(idx);
                }
                section = trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase();
                if section == "coop" && coop_header_idx.is_none() {
                    coop_header_idx = Some(idx);
                }
                continue;
            }
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, _)) = trimmed.split_once('=') {
                let key = k.trim().to_ascii_lowercase();
                if section == "coop" && key == "player_uid" {
                    *raw_line = format!("player_uid = {clean_uid}");
                    updated_coop_key = true;
                } else if key == "coop_player_uid" {
                    *raw_line = format!("coop_player_uid = {clean_uid}");
                }
            }
        }

        if !updated_coop_key {
            if let Some(h_idx) = coop_header_idx {
                let insert_at = coop_end_idx.unwrap_or(lines.len()).max(h_idx + 1);
                lines.insert(insert_at, format!("player_uid = {clean_uid}"));
            } else {
                if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push("[coop]".to_owned());
                lines.push(format!("player_uid = {clean_uid}"));
            }
        }
        let mut out = lines.join(eol);
        out.push_str(eol);
        out
    } else {
        format!("[coop]\nplayer_uid = {clean_uid}\n")
    };

    write_file_atomic(ini_path, &rendered)
        .with_context(|| format!("Failed to update {}", ini_path.display()))
}

/// Result of unifying the standalone launcher's `player_uid` with the trainer's `karmaConfig.ini`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UidSyncOutcome {
    /// Imported an existing Player UID from `karmaStuff/karmaConfig.ini` into the launcher profile.
    ImportedFromTrainer,
    /// Wrote the launcher profile's Player UID into `karmaStuff/karmaConfig.ini`.
    ExportedToTrainer,
    /// Both the launcher profile and `karmaStuff/karmaConfig.ini` already shared the exact same UID.
    AlreadySynced,
}

/// Keeps the standalone launcher (`karma_online_profile.json`) and the in-game trainer
/// (`karmaStuff/karmaConfig.ini`) locked to ONE persistent Player UID.
///
/// When `prefer_trainer_ini == true` (on startup or when picking a runner folder), an existing
/// trainer UID in `karmaConfig.ini` is adopted into `profile.player_uid` so players never lose
/// dedicated-server admin permissions or SQLite accounts. Otherwise (`Save Profile` / `Regenerate`),
/// `profile.player_uid` is exported into `karmaConfig.ini`.
pub fn sync_unified_player_uid(
    profile: &mut LauncherProfile,
    prefer_trainer_ini: bool,
) -> anyhow::Result<Option<(UidSyncOutcome, PathBuf)>> {
    let exe_trimmed = profile.runner_exe_path.trim();
    if exe_trimmed.is_empty() {
        return Ok(None);
    }
    let runner_exe = PathBuf::from(exe_trimmed);
    let Some(runner_dir) = runner_exe.parent().filter(|p| p.is_dir()) else {
        return Ok(None);
    };
    // Avoid creating `karmaStuff` inside a bare desktop launcher root without `mods\`.
    let launcher_root = is_desktop_launcher_root(runner_dir, &runner_exe);
    if launcher_root
        && !runner_dir.join("mods").is_dir()
        && !runner_dir.join("mods").join("karmaStuff").is_dir()
    {
        return Ok(None);
    }
    let Some(ini_path) = resolve_trainer_config_ini_path(&runner_exe) else {
        return Ok(None);
    };
    profile.player_uid = ensure_valid_uid(&profile.player_uid);
    let existing = read_trainer_config_uid(&ini_path);
    if prefer_trainer_ini {
        if let Some(trainer_uid) = existing {
            if trainer_uid == profile.player_uid {
                return Ok(Some((UidSyncOutcome::AlreadySynced, ini_path)));
            }
            profile.player_uid = trainer_uid;
            return Ok(Some((UidSyncOutcome::ImportedFromTrainer, ini_path)));
        }
        write_trainer_config_uid(&ini_path, &profile.player_uid)?;
        return Ok(Some((UidSyncOutcome::ExportedToTrainer, ini_path)));
    }
    if existing.as_deref() == Some(profile.player_uid.as_str()) {
        return Ok(Some((UidSyncOutcome::AlreadySynced, ini_path)));
    }
    write_trainer_config_uid(&ini_path, &profile.player_uid)?;
    Ok(Some((UidSyncOutcome::ExportedToTrainer, ini_path)))
}

/// Candidate DirectX 12 runner executable discovered by the automated folder scanner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedRunnerCandidate {
    pub exe_path: PathBuf,
    pub dir_path: PathBuf,
    pub label: String,
    pub is_mods_coex: bool,
    pub has_agility_sdk: bool,
    pub has_karma_installed: bool,
    pub has_trainer_uid: bool,
    pub score: i32,
}

fn is_non_runner_exe_name(name_low: &str) -> bool {
    if !name_low.ends_with(".exe") {
        return true;
    }
    const BLOCKED_SUBSTRS: &[&str] = &[
        "launcher",
        "installer",
        "updater",
        "unins",
        "setup",
        "crash",
        "report",
        "helper",
        "karma-online",
        "karma-server",
        "karma-relay",
        "dxsetup",
        "vcredist",
        "vc_redist",
        "dotnet",
        "webview",
        "msedge",
        "python",
        "cargo",
        "rustc",
        "git",
        "7z",
        "7za",
        "curl",
        "tar",
        "conhost",
        "cmd.exe",
        "powershell",
    ];
    BLOCKED_SUBSTRS.iter().any(|pat| name_low.contains(pat))
}

fn is_skipped_scan_dir_name(name_low: &str) -> bool {
    matches!(
        name_low,
        "windows"
            | "$recycle.bin"
            | "system volume information"
            | ".git"
            | ".svn"
            | "node_modules"
            | "target"
            | "temp"
            | "tmp"
            | "cache"
            | "caches"
            | "shaders"
            | "shader_cache"
            | "shadercache"
            | "crashdumps"
            | "_internal"
            | "resources"
            | "assets"
            | "data"
            | "locales"
            | "logs"
            | "screenshots"
            | "microsoft"
            | "packages"
            | "google"
            | "mozilla"
            | "nvidia"
            | "amd"
            | "intel"
            | "steam"
            | "discord"
            | "spotify"
            | "vscode"
            | "jetbrains"
            | "pip"
            | "npm"
            | "cargo"
            | "rustup"
    )
}

fn pick_best_exe_in_engine_dir(dir: &Path) -> Option<PathBuf> {
    let dir_name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let parent_name = dir
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut exes: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            p.is_file() && !is_non_runner_exe_name(&name) && !is_console_pe_binary(p)
        })
        .collect();
    if exes.is_empty() {
        return None;
    }
    exes.sort_by(|a, b| {
        let rank = |p: &Path| -> i32 {
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let mut r = 0;
            if !dir_name.is_empty() && stem == dir_name {
                r += 20;
            }
            if !parent_name.is_empty() && stem == parent_name {
                r += 15;
            }
            if stem.contains("cli") || stem.contains("tool") || stem.contains("bench") {
                r -= 10;
            }
            r
        };
        rank(b).cmp(&rank(a)).then_with(|| a.cmp(b))
    });
    exes.into_iter().next()
}

fn pick_launcher_exe_in_mods_root(dir: &Path) -> Option<PathBuf> {
    let mut exes: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            p.is_file()
                && name.ends_with(".exe")
                && !name.starts_with("unins")
                && !name.contains("updater")
                && !name.contains("installer")
                && !name.contains("karma-")
                && !name.contains("crash")
                && !is_console_pe_binary(p)
        })
        .collect();
    exes.sort();
    exes.into_iter().next()
}

fn dir_looks_like_launcher_root(dir: &Path) -> bool {
    if dir.join("engines").is_dir()
        || dir.join("_internal").is_dir()
        || dir.join("WebView2Loader.dll").is_file()
        || dir.join("_internal").join("WebView2Loader.dll").is_file()
        || dir.join("resources").join("app.asar").is_file()
        || dir.join("chrome_100_percent.pak").is_file()
    {
        return !(dir.join("D3D12Core.dll").is_file()
            || dir.join("D3D12").join("D3D12Core.dll").is_file());
    }
    if let Ok(rd) = std::fs::read_dir(dir) {
        for ent in rd.filter_map(|e| e.ok()) {
            let p = ent.path();
            if p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                && is_desktop_launcher_root(dir, &p)
            {
                return true;
            }
        }
    }
    false
}

fn evaluate_engine_candidate(
    exe_path: PathBuf,
    is_mods_coex: bool,
    from_engine_tree: bool,
) -> Option<DetectedRunnerCandidate> {
    if !exe_path.is_file() || is_console_pe_binary(&exe_path) {
        return None;
    }
    let dir_path = exe_path.parent()?.to_path_buf();
    if !is_mods_coex && is_desktop_launcher_root(&dir_path, &exe_path) {
        return None;
    }
    let has_agility_sdk = dir_path.join("D3D12Core.dll").is_file()
        || dir_path.join("D3D12").join("D3D12Core.dll").is_file();
    let stuff_dir = if is_mods_coex {
        dir_path.join("mods").join("karmaStuff")
    } else {
        dir_path.join("karmaStuff")
    };
    let ini_path = stuff_dir.join("karmaConfig.ini");
    let has_trainer_uid = read_trainer_config_uid(&ini_path).is_some();
    let has_karma_installed = if is_mods_coex {
        dir_path.join("mods").join("KARMADX12.dll").is_file() || stuff_dir.is_dir()
    } else {
        stuff_dir.is_dir()
            || is_karma_proxy_dll(&dir_path.join("dxgi.dll"))
            || is_karma_proxy_dll(&dir_path.join("version.dll"))
    };
    if !is_mods_coex && !from_engine_tree && !has_agility_sdk && !has_karma_installed {
        return None;
    }

    let mut score = 0;
    if has_agility_sdk {
        score += 40;
    }
    if has_trainer_uid {
        score += 35;
    }
    if has_karma_installed {
        score += 25;
    }
    if from_engine_tree {
        score += 20;
    }
    if !is_mods_coex {
        score += 15;
    }

    let exe_name = exe_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("runner.exe");
    let folder_hint = dir_path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .zip(dir_path.file_name().and_then(|s| s.to_str()))
        .map(|(gp, p)| format!("{gp}\\{p}"))
        .or_else(|| {
            dir_path
                .file_name()
                .and_then(|s| s.to_str())
                .map(str::to_owned)
        })
        .unwrap_or_default();
    let label = if is_mods_coex {
        format!("{exe_name} ({folder_hint} · mods\\ coexistence)")
    } else if !folder_hint.is_empty() {
        format!("{exe_name} ({folder_hint})")
    } else {
        exe_name.to_owned()
    };

    Some(DetectedRunnerCandidate {
        exe_path,
        dir_path,
        label,
        is_mods_coex,
        has_agility_sdk,
        has_karma_installed,
        has_trainer_uid,
        score,
    })
}

/// Resolves the best DirectX 12 engine executable from a user-picked `.exe` or folder path.
/// If the user picks a desktop launcher `.exe` (with `engines\*\bin` or `bin\`), drills down
/// automatically to the highest-scoring real engine `.exe` (or `mods\` coexistence if present).
pub fn resolve_best_runner_exe_from_path(picked_path: &Path) -> Option<DetectedRunnerCandidate> {
    if picked_path.is_dir() {
        let mut best: Vec<DetectedRunnerCandidate> = find_engine_bin_candidates(picked_path)
            .into_iter()
            .filter_map(|d| {
                let exe = pick_best_exe_in_engine_dir(&d)?;
                evaluate_engine_candidate(exe, false, true)
            })
            .collect();
        if let Some(direct_exe) = pick_best_exe_in_engine_dir(picked_path)
            && let Some(cand) = evaluate_engine_candidate(direct_exe, false, true)
        {
            best.push(cand);
        }
        if picked_path.join("mods").is_dir()
            && let Some(lr_exe) = pick_launcher_exe_in_mods_root(picked_path)
            && let Some(cand) = evaluate_engine_candidate(lr_exe, true, false)
        {
            best.push(cand);
        }
        best.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.exe_path.cmp(&b.exe_path)));
        return best.into_iter().next();
    }

    if !picked_path.is_file() || is_console_pe_binary(picked_path) {
        return None;
    }
    let dir = picked_path.parent()?;
    if is_desktop_launcher_root(dir, picked_path) {
        let mut inner: Vec<DetectedRunnerCandidate> = find_engine_bin_candidates(dir)
            .into_iter()
            .filter_map(|d| {
                let exe = pick_best_exe_in_engine_dir(&d)?;
                evaluate_engine_candidate(exe, false, true)
            })
            .collect();
        inner.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.exe_path.cmp(&b.exe_path)));
        if let Some(best_inner) = inner.into_iter().next() {
            return Some(best_inner);
        }
        if dir.join("mods").is_dir() {
            return evaluate_engine_candidate(picked_path.to_path_buf(), true, false);
        }
        return None;
    }

    evaluate_engine_candidate(picked_path.to_path_buf(), false, true)
}

/// Iteratively (stack-safe, depth `<= 3`, cycle-guarded) scans `search_roots` for valid PC
/// DirectX 12 runner executables, automatically drilling through desktop launcher roots into
/// `engines\*\bin`, `bin`, and `bins` while skipping console PEs, installers, and build folders.
pub fn scan_runner_candidates_in_roots(search_roots: &[PathBuf]) -> Vec<DetectedRunnerCandidate> {
    const MAX_DEPTH: usize = 3;
    const MAX_DIRS_VISITED: usize = 2500;

    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();
    let mut seen_exes: HashSet<String> = HashSet::new();
    let mut out: Vec<DetectedRunnerCandidate> = Vec::new();

    for root in search_roots {
        if root.is_dir() {
            queue.push_back((root.clone(), 0));
        }
    }

    let push_cand = |cand: DetectedRunnerCandidate,
                     seen_exes: &mut HashSet<String>,
                     out: &mut Vec<DetectedRunnerCandidate>| {
        let key = cand.exe_path.to_string_lossy().to_ascii_lowercase();
        if seen_exes.insert(key) {
            out.push(cand);
        }
    };

    let mut visited_count = 0usize;
    while let Some((dir, depth)) = queue.pop_front() {
        if visited_count >= MAX_DIRS_VISITED {
            break;
        }
        let norm_key = std::fs::canonicalize(&dir)
            .unwrap_or_else(|_| dir.clone())
            .to_string_lossy()
            .to_ascii_lowercase();
        if !visited_dirs.insert(norm_key) {
            continue;
        }
        visited_count += 1;

        if dir_looks_like_launcher_root(&dir) {
            for eng_dir in find_engine_bin_candidates(&dir) {
                if let Some(exe) = pick_best_exe_in_engine_dir(&eng_dir)
                    && let Some(cand) = evaluate_engine_candidate(exe, false, true)
                {
                    push_cand(cand, &mut seen_exes, &mut out);
                }
            }
            if dir.join("mods").is_dir()
                && let Some(lr_exe) = pick_launcher_exe_in_mods_root(&dir)
                && let Some(cand) = evaluate_engine_candidate(lr_exe, true, false)
            {
                push_cand(cand, &mut seen_exes, &mut out);
            }
            continue;
        }

        if let Some(exe) = pick_best_exe_in_engine_dir(&dir)
            && let Some(cand) = evaluate_engine_candidate(exe, false, false)
        {
            push_cand(cand, &mut seen_exes, &mut out);
        }

        if depth >= MAX_DEPTH {
            continue;
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for ent in rd.filter_map(|e| e.ok()) {
                let p = ent.path();
                if !p.is_dir() {
                    continue;
                }
                let name_low = ent.file_name().to_string_lossy().to_ascii_lowercase();
                if name_low.starts_with('.') || is_skipped_scan_dir_name(&name_low) {
                    continue;
                }
                queue.push_back((p, depth + 1));
            }
        }
    }

    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.has_trainer_uid.cmp(&a.has_trainer_uid))
            .then_with(|| b.has_karma_installed.cmp(&a.has_karma_installed))
            .then_with(|| b.has_agility_sdk.cmp(&a.has_agility_sdk))
            .then_with(|| a.exe_path.cmp(&b.exe_path))
    });
    out
}

/// Auto-detects PC DirectX 12 runner executables across standard user, AppData, sibling, and
/// game directories (100% universal, zero hardcoded brand paths).
pub fn auto_detect_runner_candidates(current_exe_hint: &str) -> Vec<DetectedRunnerCandidate> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut add_root = |p: PathBuf| {
        if p.is_dir() && !roots.iter().any(|existing| existing == &p) {
            roots.push(p);
        }
    };

    let hint_trimmed = current_exe_hint.trim();
    if !hint_trimmed.is_empty() {
        let hp = PathBuf::from(hint_trimmed);
        if hp.is_dir() {
            add_root(hp.clone());
            if let Some(parent) = hp.parent() {
                add_root(parent.to_path_buf());
            }
        } else if let Some(parent) = hp.parent() {
            add_root(parent.to_path_buf());
            if let Some(gp) = parent.parent() {
                add_root(gp.to_path_buf());
            }
        }
    }

    if let Ok(cur_exe) = std::env::current_exe()
        && let Some(dir) = cur_exe.parent()
    {
        add_root(dir.to_path_buf());
        if let Some(parent) = dir.parent() {
            add_root(parent.to_path_buf());
        }
    }

    for var in ["LOCALAPPDATA", "APPDATA"] {
        if let Ok(val) = std::env::var(var)
            && !val.trim().is_empty()
        {
            let base = PathBuf::from(val);
            add_root(base.join("Programs"));
            add_root(base);
        }
    }

    if let Ok(profile_dir) = std::env::var("USERPROFILE")
        && !profile_dir.trim().is_empty()
    {
        let base = PathBuf::from(profile_dir);
        for sub in ["Downloads", "Desktop", "Documents", "Games"] {
            add_root(base.join(sub));
        }
    }

    for common in [
        r"C:\Games",
        r"D:\Games",
        r"E:\Games",
        r"C:\LAUNCHERS",
        r"D:\LAUNCHERS",
        r"C:\Tools",
        r"D:\Tools",
    ] {
        add_root(PathBuf::from(common));
    }

    scan_runner_candidates_in_roots(&roots)
}

/// Builds a synthetic `ServerEntry` from a `DirectConnectTarget` so direct joins share the exact
/// same `auto_join.json` + staging pipeline as browser joins.
pub fn server_entry_from_direct(target: DirectConnectTarget) -> (ServerEntry, String) {
    match target {
        DirectConnectTarget::RoomCode { code, password } => (
            ServerEntry {
                id: format!("direct-code-{code}"),
                name: format!("Room {code}"),
                description: "Direct Room Code join.".to_owned(),
                address: String::new(),
                room_code: code,
                relay_addr: String::new(),
                region: "Direct".to_owned(),
                players: 0,
                max_players: 8,
                ping_ms: None,
                version: concat!("v", env!("CARGO_PKG_VERSION")).to_owned(),
                tags: vec!["direct".into()],
                is_public: false,
                password_required: !password.is_empty(),
                is_dedicated: false,
                has_lua: false,
                source_relay: String::new(),
            },
            password,
        ),
        DirectConnectTarget::IpPort { address, password } => (
            ServerEntry {
                id: format!("direct-ip-{address}"),
                name: address.clone(),
                description: "Direct IP:Port join (Dedicated Server or LAN/VPN Host).".to_owned(),
                address,
                room_code: String::new(),
                relay_addr: String::new(),
                region: "Direct".to_owned(),
                players: 0,
                max_players: 64,
                ping_ms: None,
                version: concat!("v", env!("CARGO_PKG_VERSION")).to_owned(),
                tags: vec!["direct".into()],
                is_public: false,
                password_required: !password.is_empty(),
                is_dedicated: false,
                has_lua: false,
                source_relay: String::new(),
            },
            password,
        ),
    }
}

#[cfg(test)]
mod v426_direct_connect_tests {
    use super::*;

    #[test]
    fn direct_room_code_leaves_relay_addr_empty_for_cross_region_fanout() {
        let target = parse_direct_connect("K7M-9P2:SecretPass", "").expect("valid CODE:PASSWORD");
        let (entry, pw) = server_entry_from_direct(target);
        assert_eq!(entry.room_code, "K7M-9P2");
        assert_eq!(pw, "SecretPass");
        assert!(entry.password_required);
        assert!(
            entry.relay_addr.is_empty(),
            "direct room code must leave relay_addr empty for US/EU/custom cross-region fan-out"
        );
        assert!(entry.source_relay.is_empty());
    }

    #[test]
    fn direct_ip_port_emits_direct_mode_for_dedicated_and_p2p_fallback() {
        let target = parse_direct_connect("192.168.1.50:7788", "pw").expect("valid IP:Port");
        let (entry, pw) = server_entry_from_direct(target);
        assert!(!entry.is_dedicated);
        assert_eq!(entry.join_mode(), "direct");
        let profile = LauncherProfile::default();
        let payload = AutoJoinPayload::from_server(&entry, &pw, &profile);
        assert_eq!(payload.mode, "direct");
        assert_eq!(payload.address, "192.168.1.50:7788");
        assert_eq!(payload.password, "pw");
    }

    #[test]
    fn stage_join_running_game_succeeds_with_locked_readonly_dll_and_warns_when_missing() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let runner_dir = tmp.path().join("runner");
        std::fs::create_dir_all(&runner_dir).unwrap();
        let runner_exe = runner_dir.join("dx12_runner.exe");
        std::fs::write(&runner_exe, b"MZ").unwrap();

        let mut profile = LauncherProfile::default();
        profile.runner_exe_path = runner_exe.display().to_string();
        let srv = &crate::model::demo_servers()[0];

        // 1. Missing proxy DLL -> still writes auto_join.json cleanly AND warns clearly in dll_note.
        let missing = stage_join_running_game(srv, "", &profile)
            .expect("stage_join_running_game must write auto_join.json with missing-DLL warning");
        assert!(missing.auto_join_path.is_file());
        assert!(missing.staged_dll_path.is_none());
        assert!(missing.dll_note.contains("Warning: no dxgi.dll or version.dll"));

        // 2. Existing read-only / locked dxgi.dll -> MUST NOT overwrite or fail!
        let dll_path = runner_dir.join("dxgi.dll");
        std::fs::write(&dll_path, b"MZ...KARMA DX12 Online-Only Proxy...").unwrap();
        let mut perms = std::fs::metadata(&dll_path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&dll_path, perms).unwrap();
        // Keep an open read handle too (simulates OS-loaded DLL lock on Windows).
        let _open_lock = std::fs::File::open(&dll_path).unwrap();

        let summary = stage_join_running_game(srv, "pass123", &profile)
            .expect("stage_join_running_game must succeed even when dxgi.dll is read-only/locked");
        assert!(summary.auto_join_path.is_file());
        assert_eq!(summary.staged_dll_path.as_deref(), Some(dll_path.as_path()));
        assert!(summary.dll_note.contains("left untouched"));
        let parsed: AutoJoinPayload =
            serde_json::from_str(&std::fs::read_to_string(&summary.auto_join_path).unwrap())
                .expect("valid auto_join.json");
        assert_eq!(parsed.password, "pass123");
        assert_eq!(parsed.address, srv.address);

        // Clean up readonly attribute so tempdir removal succeeds on Windows.
        drop(_open_lock);
        let mut rw = std::fs::metadata(&dll_path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        rw.set_readonly(false);
        std::fs::set_permissions(&dll_path, rw).unwrap();
    }

    #[test]
    fn resolve_server_toml_path_uses_server_exe_parent_dir() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let srv_dir = tmp.path().join("dedicated");
        std::fs::create_dir_all(&srv_dir).unwrap();
        let srv_exe = srv_dir.join("karma-server.exe");
        std::fs::write(&srv_exe, b"MZ").unwrap();

        let mut cfg = HostServerConfig::default();
        cfg.server_exe_path = srv_exe.display().to_string();
        cfg.server_toml_path = "server.toml".to_owned();
        assert_eq!(resolve_server_toml_path(&cfg), srv_dir.join("server.toml"));
    }

    #[test]
    fn v429_atomic_write_direct_connect_host_port_and_masked_uid() {
        use crate::model::{MASKED_PLAYER_UID, display_player_uid};

        // P2-3: `host:port` and dotted domains take priority over Crockford room codes!
        assert_eq!(
            parse_direct_connect("srv123:27025", "pw"),
            Ok(DirectConnectTarget::IpPort {
                address: "srv123:27025".to_owned(),
                password: "pw".to_owned(),
            })
        );
        assert_eq!(
            parse_direct_connect("myhost:7788", ""),
            Ok(DirectConnectTarget::IpPort {
                address: "myhost:7788".to_owned(),
                password: String::new(),
            })
        );
        assert_eq!(
            parse_direct_connect("ab.cd", ""),
            Ok(DirectConnectTarget::IpPort {
                address: "ab.cd:27025".to_owned(),
                password: String::new(),
            })
        );
        assert_eq!(
            parse_direct_connect("k7m9p2:mysecret", ""),
            Ok(DirectConnectTarget::RoomCode {
                code: "K7M-9P2".to_owned(),
                password: "mysecret".to_owned(),
            })
        );

        // P1-14: atomic temp+rename write overwrites cleanly without leaving .tmp remnants!
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("auto_join.json");
        write_file_atomic(&target, r#"{"schema":1,"mode":"dedicated"}"#).unwrap();
        write_file_atomic(&target, r#"{"schema":1,"mode":"direct"}"#).unwrap();
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            r#"{"schema":1,"mode":"direct"}"#
        );
        let leftovers: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "atomic write must leave zero .tmp files behind");

        // UID default masking helper
        let uid = "0123456789abcdef0123456789abcdef";
        assert_eq!(display_player_uid(uid, false), MASKED_PLAYER_UID);
        assert_eq!(display_player_uid(uid, true), uid);
    }

    #[test]
    fn v431_desktop_launcher_root_uses_mods_coex_or_blocks_root_dxgi() {
        let tmp = tempfile::tempdir().unwrap();
        let bundled = tmp.path().join("bundled_online.dll");
        std::fs::write(&bundled, b"MZ...KARMADX12ProxyMarker...").unwrap();
        let profile = LauncherProfile::default();
        let srv = &crate::model::demo_servers()[0];
        let payload = AutoJoinPayload::from_server(srv, "", &profile);

        // 1. PyInstaller + WebView2 launcher root WITH mods\ -> stages mods\KARMADX12.dll + mods\karmaStuff\auto_join.json, NEVER root dxgi.dll!
        let lr_mods = tmp.path().join("DesktopLauncherWithMods");
        std::fs::create_dir_all(lr_mods.join("_internal")).unwrap();
        std::fs::create_dir_all(lr_mods.join("mods")).unwrap();
        std::fs::write(lr_mods.join("_internal").join("WebView2Loader.dll"), b"MZ").unwrap();
        let lr_exe = lr_mods.join("MyDesktopApp.exe");
        std::fs::write(&lr_exe, b"MZ").unwrap();
        assert!(is_desktop_launcher_root(&lr_mods, &lr_exe));

        let res = stage_join_files(&lr_exe, Some(&bundled), DllInstallMode::DxgiDll, &payload)
            .expect("launcher root with mods\\ must stage safely into mods\\KARMADX12.dll");
        assert!(!lr_mods.join("dxgi.dll").exists(), "dxgi.dll must NEVER be written in launcher root");
        assert!(lr_mods.join("mods").join("KARMADX12.dll").is_file());
        assert_eq!(res.auto_join_path, lr_mods.join("mods").join("karmaStuff").join("auto_join.json"));
        assert!(res.auto_join_path.is_file());

        // 2. Launcher root WITH engines\runner1\bin\engine.exe (and NO mods\) -> refuses root dxgi.dll and names the engine folder!
        let lr_eng = tmp.path().join("DesktopLauncherWithEngines");
        let eng_bin = lr_eng.join("engines").join("runner1").join("bin");
        std::fs::create_dir_all(&eng_bin).unwrap();
        std::fs::write(lr_eng.join("GameLauncher.exe"), b"MZ").unwrap();
        std::fs::write(eng_bin.join("dx12_engine.exe"), b"MZ").unwrap();
        std::fs::write(eng_bin.join("D3D12Core.dll"), b"MZ").unwrap();
        assert!(is_desktop_launcher_root(&lr_eng, &lr_eng.join("GameLauncher.exe")));
        let cands = find_engine_bin_candidates(&lr_eng);
        assert_eq!(cands, vec![eng_bin.clone()]);

        let err = stage_join_files(
            &lr_eng.join("GameLauncher.exe"),
            Some(&bundled),
            DllInstallMode::DxgiDll,
            &payload,
        )
        .expect_err("launcher root without mods\\ must refuse staging dxgi.dll next to launcher");
        let msg = err.to_string();
        assert!(msg.contains("desktop game launcher"), "unexpected error: {msg}");
        assert!(msg.contains("runner1"), "error should point to detected engine dir: {msg}");
        assert!(!lr_eng.join("dxgi.dll").exists());

        // 3. Real engine bin\ folder inside engines\runner1\bin\ -> NOT a launcher root, stages dxgi.dll normally!
        assert!(!is_desktop_launcher_root(&eng_bin, &eng_bin.join("dx12_engine.exe")));
        let ok_eng = stage_join_files(
            &eng_bin.join("dx12_engine.exe"),
            Some(&bundled),
            DllInstallMode::DxgiDll,
            &payload,
        )
        .expect("real engine bin\\ folder must stage dxgi.dll normally");
        assert!(eng_bin.join("dxgi.dll").is_file());
        assert_eq!(ok_eng.auto_join_path, eng_bin.join("karmaStuff").join("auto_join.json"));
    }

    #[test]
    fn v432_unified_player_uid_reuses_and_persists_trainer_ini() {
        let tmp = tempfile::tempdir().unwrap();
        let runner_dir = tmp.path().join("dx12_runner");
        let stuff_dir = runner_dir.join("karmaStuff");
        std::fs::create_dir_all(&stuff_dir).unwrap();
        let runner_exe = runner_dir.join("engine.exe");
        std::fs::write(&runner_exe, b"MZ").unwrap();

        // 1. Trainer INI already has a persistent UID -> launcher MUST adopt it instead of generating a second UID!
        let trainer_uid = "0123456789abcdef0123456789abcdef";
        let ini_path = stuff_dir.join("karmaConfig.ini");
        std::fs::write(
            &ini_path,
            format!(
                "; Keep user comment\n[settings]\nlanguage = en\n\n[coop]\nplayer_name = Boss\nplayer_uid = {trainer_uid}\n"
            ),
        )
        .unwrap();

        let mut profile = LauncherProfile::default();
        profile.runner_exe_path = runner_exe.display().to_string();
        assert_ne!(profile.player_uid, trainer_uid);

        let res = sync_unified_player_uid(&mut profile, true)
            .expect("sync_unified_player_uid ok")
            .expect("some outcome");
        assert_eq!(res.0, UidSyncOutcome::ImportedFromTrainer);
        assert_eq!(res.1, ini_path);
        assert_eq!(profile.player_uid, trainer_uid);

        // 2. Re-syncing reports AlreadySynced.
        let res2 = sync_unified_player_uid(&mut profile, true)
            .unwrap()
            .unwrap();
        assert_eq!(res2.0, UidSyncOutcome::AlreadySynced);

        // 3. Updating UID in launcher exports cleanly to karmaConfig.ini while preserving comments & other keys!
        let new_uid = "fedcba9876543210fedcba9876543210";
        profile.player_uid = new_uid.to_owned();
        let res3 = sync_unified_player_uid(&mut profile, false)
            .unwrap()
            .unwrap();
        assert_eq!(res3.0, UidSyncOutcome::ExportedToTrainer);
        let updated_ini = std::fs::read_to_string(&ini_path).unwrap();
        assert!(updated_ini.contains("; Keep user comment"));
        assert!(updated_ini.contains("language = en"));
        assert!(updated_ini.contains("player_name = Boss"));
        assert_eq!(read_trainer_config_uid(&ini_path).as_deref(), Some(new_uid));

        // 4. Legacy `[settings] coop_player_uid` fallback also works cleanly.
        let legacy_ini = tmp.path().join("legacy_karmaConfig.ini");
        std::fs::write(
            &legacy_ini,
            "[settings]\ncoop_player_uid = AABBCCDDEEFF00112233445566778899\n",
        )
        .unwrap();
        assert_eq!(
            read_trainer_config_uid(&legacy_ini).as_deref(),
            Some("aabbccddeeff00112233445566778899")
        );

        // 5. Desktop launcher root with `mods\` resolves `mods\karmaStuff\karmaConfig.ini`!
        let lr_dir = tmp.path().join("LauncherMods");
        std::fs::create_dir_all(lr_dir.join("_internal")).unwrap();
        std::fs::create_dir_all(lr_dir.join("mods")).unwrap();
        let lr_exe = lr_dir.join("FrontEndApp.exe");
        std::fs::write(&lr_exe, b"MZ").unwrap();
        let mut p_mods = LauncherProfile::default();
        p_mods.runner_exe_path = lr_exe.display().to_string();
        p_mods.player_uid = new_uid.to_owned();
        let mod_res = sync_unified_player_uid(&mut p_mods, true).unwrap().unwrap();
        assert_eq!(mod_res.0, UidSyncOutcome::ExportedToTrainer);
        assert_eq!(
            mod_res.1,
            lr_dir.join("mods").join("karmaStuff").join("karmaConfig.ini")
        );
        assert_eq!(read_trainer_config_uid(&mod_res.1).as_deref(), Some(new_uid));
    }

    #[test]
    fn v432_auto_detect_runner_candidates_drills_through_launcher_roots_and_skips_console_pe() {
        let tmp = tempfile::tempdir().unwrap();
        let scan_root = tmp.path().join("ScanRoot");
        std::fs::create_dir_all(&scan_root).unwrap();

        // Helper: craft a minimal console-subsystem (IMAGE_SUBSYSTEM_XBOX = 14) PE header.
        let mut console_pe = vec![0u8; 512];
        console_pe[0..2].copy_from_slice(b"MZ");
        console_pe[0x3C..0x40].copy_from_slice(&(0x80u32).to_le_bytes());
        console_pe[0x80..0x84].copy_from_slice(b"PE\0\0");
        // Optional header magic PE32+ (0x020B) at 0x80 + 24 = 0x98; subsystem at +68 = 0xDC.
        console_pe[0x98..0x9A].copy_from_slice(&(0x020Bu16).to_le_bytes());
        console_pe[0xDC..0xDE].copy_from_slice(&(14u16).to_le_bytes());

        // 1. Desktop launcher root with nested `engines\v2\bin\dx12_engine.exe` + Agility SDK + trainer UID!
        let lr_root = scan_root.join("MyDesktopFrontend");
        let eng_bin = lr_root.join("engines").join("v2").join("bin");
        std::fs::create_dir_all(&eng_bin).unwrap();
        std::fs::create_dir_all(eng_bin.join("karmaStuff")).unwrap();
        std::fs::write(lr_root.join("MyLauncher.exe"), b"MZ").unwrap();
        std::fs::write(eng_bin.join("dx12_engine.exe"), b"MZ").unwrap();
        std::fs::write(eng_bin.join("D3D12Core.dll"), b"MZ").unwrap();
        std::fs::write(
            eng_bin.join("karmaStuff").join("karmaConfig.ini"),
            "[coop]\nplayer_uid = 11223344556677889900aabbccddeeff\n",
        )
        .unwrap();

        // 2. Standalone direct DX12 runner folder with D3D12Core.dll.
        let direct_dir = scan_root.join("DirectRunner");
        std::fs::create_dir_all(&direct_dir).unwrap();
        std::fs::write(direct_dir.join("runner_host.exe"), b"MZ").unwrap();
        std::fs::write(direct_dir.join("D3D12Core.dll"), b"MZ").unwrap();

        // 3. Console PE folder (MUST be skipped!).
        let console_dir = scan_root.join("ConsoleBuild");
        std::fs::create_dir_all(&console_dir).unwrap();
        std::fs::write(console_dir.join("console_game.exe"), &console_pe).unwrap();
        std::fs::write(console_dir.join("D3D12Core.dll"), b"MZ").unwrap();

        // 4. Installer-only folder (MUST be skipped!).
        let setup_dir = scan_root.join("SetupTool");
        std::fs::create_dir_all(&setup_dir).unwrap();
        std::fs::write(setup_dir.join("setup_installer.exe"), b"MZ").unwrap();
        std::fs::write(setup_dir.join("D3D12Core.dll"), b"MZ").unwrap();

        let found = scan_runner_candidates_in_roots(&[scan_root]);
        assert_eq!(found.len(), 2, "expected exactly 2 valid PC DX12 runners: {found:?}");
        assert_eq!(
            found[0].exe_path,
            eng_bin.join("dx12_engine.exe"),
            "engine with Agility SDK + existing trainer UID must rank #1"
        );
        assert!(found[0].has_agility_sdk);
        assert!(found[0].has_trainer_uid);
        assert!(!found[0].is_mods_coex);
        assert_eq!(found[1].exe_path, direct_dir.join("runner_host.exe"));

        // Picking the outer desktop launcher `.exe` auto-resolves straight into the inner engine `.exe`!
        let resolved = resolve_best_runner_exe_from_path(&lr_root.join("MyLauncher.exe"))
            .expect("picking desktop launcher exe must resolve inner engine exe");
        assert_eq!(resolved.exe_path, eng_bin.join("dx12_engine.exe"));
    }

    #[test]
    fn v432_server_toml_emits_allow_trainer_menu_policy() {
        let mut hc = HostServerConfig::default();
        assert!(generate_server_toml(&hc).contains(r#"allow_trainer_menu = "everyone""#));

        hc.allow_trainer_menu = "admins".to_owned();
        assert!(generate_server_toml(&hc).contains(r#"allow_trainer_menu = "admins""#));

        hc.allow_trainer_menu = "off".to_owned();
        assert!(generate_server_toml(&hc).contains(r#"allow_trainer_menu = "off""#));
    }
}
