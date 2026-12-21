//! Zero-compile embedded script & macro runner (`karmaStuff/scripts/*.ms` & `*.txt`).
//!
//! - Pure-Rust, zero external dependencies, non-blocking tick-by-tick execution.
//! - **0.00 ms idle overhead** when no script is running (single relaxed `AtomicUsize` check).
//! - Supports `notify`, `wait <ms>`, `teleport <x> <y> <z>`, `spawn_vehicle`, `spawn_ped`,
//!   `give_item`, `equip_item`, `set_weather`, `set_time`, `set_time_scale`, `god_mode`,
//!   `never_wanted`, `rainbomizer_traffic`, `rainbomizer_peds`, and nested `repeat <N> ... end`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::hook::{self, MainThreadCmd};

const MAX_REPEAT_COUNT: usize = 100;
const MAX_REPEAT_DEPTH: usize = 8;
const MAX_EXPANDED_STEPS: usize = 4096;
const MAX_CONCURRENT_SCRIPTS: usize = 8;
const MAX_SCRIPT_FILE_BYTES: u64 = 256 * 1024;
const MAX_SCANNED_SCRIPTS: usize = 128;

/// One parsed instruction inside an embedded `.ms` / `.txt` macro script.
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptStep {
    Notify { title: String, body: String },
    WaitMs(u64),
    Teleport([f32; 3]),
    SpawnVehicle { hash64: u64, warp_inside: bool },
    SpawnPed { hash64: u64, role: u8 },
    GiveItem { item_hash32: u32, quantity: u32 },
    EquipItem { item_hash32: u32, var_hash32: u32 },
    SetWeather { weather_id: i32, lock: bool },
    SetTime { hour: i32, minute: i32, second: i32 },
    SetTimeScale(f32),
    GodMode(bool),
    NeverWanted(bool),
    RainbomizerTraffic(bool),
    RainbomizerPeds(bool),
}

/// UI state sync events emitted by `.ms` scripts so `KARMAState` mirrors script-driven
/// toggles cleanly (preventing `sync_loop_mask()` from clobbering active script cheats).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScriptUiSync {
    GodMode(bool),
    NeverWanted(bool),
    RainboTraffic(bool),
    RainboPeds(bool),
    TimeScale(f32),
}

/// Discovered script file metadata shown in `Main Menu -> Scripts & Macros`.
#[derive(Clone, Debug)]
pub struct ScriptEntry {
    pub name: String,
    pub filename: String,
    pub step_count: usize,
    pub path: PathBuf,
}

/// Live progress snapshot of one active running script.
#[derive(Clone, Debug)]
pub struct RunningScriptStatus {
    pub name: String,
    pub pc: usize,
    pub total: usize,
}

struct RunningScript {
    name: String,
    steps: Vec<ScriptStep>,
    pc: usize,
    wait_until: Option<Instant>,
}

static ACTIVE_SCRIPT_COUNT: AtomicUsize = AtomicUsize::new(0);
static HAS_SCRIPT_TOASTS: AtomicBool = AtomicBool::new(false);
static HAS_SCRIPT_UI_SYNC: AtomicBool = AtomicBool::new(false);
static SCRIPT_STUFF_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static SCRIPT_CATALOG: Mutex<Vec<ScriptEntry>> = Mutex::new(Vec::new());
static RUNNING_SCRIPTS: Mutex<Vec<RunningScript>> = Mutex::new(Vec::new());
static SCRIPT_TOASTS: Mutex<VecDeque<(String, String, String)>> = Mutex::new(VecDeque::new());
static SCRIPT_UI_SYNC: Mutex<VecDeque<ScriptUiSync>> = Mutex::new(VecDeque::new());

/// Lock-free `0.00 ms` idle check for the main simulation tick.
#[inline]
pub fn has_running_scripts() -> bool {
    ACTIVE_SCRIPT_COUNT.load(Ordering::Relaxed) != 0
}

/// Ensures `karmaStuff/scripts/` exists and scans available `*.ms` and `*.txt` scripts.
pub fn init_scripts(stuff_dir: &Path) {
    {
        let mut g = SCRIPT_STUFF_DIR.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(stuff_dir.to_path_buf());
    }
    let dir = stuff_dir.join("scripts");
    let _ = std::fs::create_dir_all(&dir);
    let _ = reload_scripts();
}

/// Rescans `karmaStuff/scripts/` (`*.ms` and `*.txt`, skipping `README.txt`).
pub fn reload_scripts() -> usize {
    let stuff_dir = SCRIPT_STUFF_DIR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let Some(stuff_dir) = stuff_dir else {
        return 0;
    };
    let dir = stuff_dir.join("scripts");
    let _ = std::fs::create_dir_all(&dir);
    let mut entries = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for ent in rd.flatten() {
            if entries.len() >= MAX_SCANNED_SCRIPTS {
                break;
            }
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            let Some(fname) = p.file_name().and_then(|f| f.to_str()) else {
                continue;
            };
            if fname.eq_ignore_ascii_case("README.txt") {
                continue;
            }
            let ext_ok = p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("ms") || e.eq_ignore_ascii_case("txt"));
            if !ext_ok {
                continue;
            }
            if ent
                .metadata()
                .map(|m| m.len() > MAX_SCRIPT_FILE_BYTES)
                .unwrap_or(false)
            {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(&p) else {
                continue;
            };
            let steps = parse_script_source(&src);
            if steps.is_empty() {
                continue;
            }
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(fname)
                .replace('_', " ");
            entries.push(ScriptEntry {
                name: stem,
                filename: fname.to_owned(),
                step_count: steps.len(),
                path: p,
            });
        }
    }
    entries.sort_by(|a, b| a.filename.to_ascii_lowercase().cmp(&b.filename.to_ascii_lowercase()));
    let cnt = entries.len();
    if let Ok(mut cat) = SCRIPT_CATALOG.lock() {
        *cat = entries;
    }
    cnt
}

/// Returns all discovered scripts in `karmaStuff/scripts/`.
pub fn list_scripts() -> Vec<ScriptEntry> {
    SCRIPT_CATALOG
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

/// Returns active running script snapshots.
pub fn running_scripts() -> Vec<RunningScriptStatus> {
    RUNNING_SCRIPTS
        .lock()
        .map(|g| {
            g.iter()
                .map(|s| RunningScriptStatus {
                    name: s.name.clone(),
                    pc: s.pc,
                    total: s.steps.len(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Starts the script at `index` in the catalog, re-reading its latest contents from disk.
pub fn run_script(index: usize) -> Result<String, String> {
    let entry = {
        let cat = SCRIPT_CATALOG.lock().unwrap_or_else(|e| e.into_inner());
        cat.get(index).cloned()
    }
    .ok_or_else(|| "Script index out of range".to_owned())?;
    start_script_from_entry(&entry)
}

/// Starts a script by case-insensitive filename or stem match (useful for automation & hotkeys).
pub fn run_script_by_name(query: &str) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Empty script name".to_owned());
    }
    let entry = {
        let cat = SCRIPT_CATALOG.lock().unwrap_or_else(|e| e.into_inner());
        cat.iter()
            .find(|e| e.filename.eq_ignore_ascii_case(q) || e.name.eq_ignore_ascii_case(q))
            .cloned()
    }
    .ok_or_else(|| format!("Script not found: {q}"))?;
    start_script_from_entry(&entry)
}

fn start_script_from_entry(entry: &ScriptEntry) -> Result<String, String> {
    if let Ok(meta) = std::fs::metadata(&entry.path)
        && meta.len() > MAX_SCRIPT_FILE_BYTES
    {
        return Err(format!(
            "{} exceeds {} KiB script size limit",
            entry.filename,
            MAX_SCRIPT_FILE_BYTES / 1024
        ));
    }
    let src = std::fs::read_to_string(&entry.path)
        .map_err(|e| format!("Failed reading {}: {e}", entry.filename))?;
    let steps = parse_script_source(&src);
    if steps.is_empty() {
        return Err(format!("{} contains no executable commands", entry.filename));
    }
    let mut active = RUNNING_SCRIPTS.lock().unwrap_or_else(|e| e.into_inner());
    if active.len() >= MAX_CONCURRENT_SCRIPTS {
        active.remove(0);
    }
    let n = steps.len();
    active.push(RunningScript {
        name: entry.name.clone(),
        steps,
        pc: 0,
        wait_until: None,
    });
    ACTIVE_SCRIPT_COUNT.store(active.len(), Ordering::Release);
    Ok(format!("Started \"{}\" ({n} steps)", entry.name))
}

/// Stops all currently running scripts immediately.
pub fn stop_all_scripts() {
    if let Ok(mut active) = RUNNING_SCRIPTS.lock() {
        active.clear();
    }
    ACTIVE_SCRIPT_COUNT.store(0, Ordering::Release);
}

/// Drains toast notifications emitted by `notify` script commands.
pub fn drain_script_toasts() -> Vec<(String, String, String)> {
    if !HAS_SCRIPT_TOASTS.load(Ordering::Acquire) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Ok(mut q) = SCRIPT_TOASTS.try_lock() {
        while let Some(t) = q.pop_front() {
            out.push(t);
        }
        HAS_SCRIPT_TOASTS.store(!q.is_empty(), Ordering::Release);
    }
    out
}

fn push_script_toast(title: String, body: String) {
    if let Ok(mut q) = SCRIPT_TOASTS.lock() {
        if q.len() >= 16 {
            q.pop_front();
        }
        q.push_back((title, "Script".to_owned(), body));
        HAS_SCRIPT_TOASTS.store(true, Ordering::Release);
    }
}

/// Drains UI state sync events emitted by running `.ms` scripts (`0.00 ms` idle check).
pub fn drain_ui_sync() -> Vec<ScriptUiSync> {
    if !HAS_SCRIPT_UI_SYNC.load(Ordering::Acquire) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Ok(mut q) = SCRIPT_UI_SYNC.try_lock() {
        while let Some(ev) = q.pop_front() {
            out.push(ev);
        }
        HAS_SCRIPT_UI_SYNC.store(!q.is_empty(), Ordering::Release);
    }
    out
}

fn push_ui_sync(ev: ScriptUiSync) {
    if let Ok(mut q) = SCRIPT_UI_SYNC.lock() {
        if q.len() >= 64 {
            q.pop_front();
        }
        q.push_back(ev);
        HAS_SCRIPT_UI_SYNC.store(true, Ordering::Release);
    }
}

/// Advances all active scripts non-blockingly on the main simulation tick.
/// **0.00 ms** when 0 scripts are running!
pub fn tick_scripts() {
    if ACTIVE_SCRIPT_COUNT.load(Ordering::Relaxed) == 0 {
        return;
    }
    let now = Instant::now();
    let mut pending_cmds: Vec<ScriptStep> = Vec::new();
    {
        let Ok(mut active) = RUNNING_SCRIPTS.try_lock() else {
            return;
        };
        for script in active.iter_mut() {
            if let Some(until) = script.wait_until {
                if now < until {
                    continue;
                }
                script.wait_until = None;
            }
            // Execute up to 32 consecutive non-wait instructions per tick per script.
            let mut budget = 32usize;
            while script.pc < script.steps.len() && budget > 0 {
                budget -= 1;
                let step = script.steps[script.pc].clone();
                script.pc += 1;
                if let ScriptStep::WaitMs(ms) = step {
                    script.wait_until = Some(now + Duration::from_millis(ms));
                    break;
                }
                pending_cmds.push(step);
            }
        }
        active.retain(|s| s.pc < s.steps.len() || s.wait_until.is_some());
        ACTIVE_SCRIPT_COUNT.store(active.len(), Ordering::Release);
    }

    for step in pending_cmds {
        dispatch_script_step(step);
    }
}

fn dispatch_script_step(step: ScriptStep) {
    match step {
        ScriptStep::Notify { title, body } => push_script_toast(title, body),
        ScriptStep::WaitMs(_) => {}
        ScriptStep::Teleport(xyz) => {
            let _ = hook::enqueue(MainThreadCmd::Teleport(xyz));
        }
        ScriptStep::SpawnVehicle {
            hash64,
            warp_inside,
        } => {
            let _ = hook::enqueue(MainThreadCmd::SpawnVehicleHash64 {
                hash64,
                keep_prev: true,
                warp_inside,
            });
        }
        ScriptStep::SpawnPed { hash64, role } => {
            let _ = hook::enqueue(MainThreadCmd::SpawnPedEx {
                hash64,
                role,
                weapon_hash32: 0,
                invincible: role == 1,
                add_to_spooner: false,
            });
        }
        ScriptStep::GiveItem {
            item_hash32,
            quantity,
        } => {
            let _ = hook::enqueue(MainThreadCmd::GiveInventoryItem {
                item_hash32,
                quantity,
            });
        }
        ScriptStep::EquipItem {
            item_hash32,
            var_hash32,
        } => {
            let _ = hook::enqueue(MainThreadCmd::EquipMetaPedItem {
                item_hash: item_hash32,
                var_hash: var_hash32,
                nearest_npc: false,
            });
        }
        ScriptStep::SetWeather { weather_id, lock } => {
            let _ = hook::enqueue(MainThreadCmd::ForceWeather {
                prev: weather_id,
                next: weather_id,
                interp: 1.0,
                lock,
            });
        }
        ScriptStep::SetTime {
            hour,
            minute,
            second,
        } => {
            let _ = hook::enqueue(MainThreadCmd::SetClockTime {
                hour,
                minute,
                second,
            });
        }
        ScriptStep::SetTimeScale(scale) => {
            push_ui_sync(ScriptUiSync::TimeScale(scale));
            let _ = hook::enqueue(MainThreadCmd::SetTimeScale(scale));
        }
        ScriptStep::GodMode(on) => {
            hook::set_loop_bit(hook::LOOP_PLAYER_GOD, on);
            push_ui_sync(ScriptUiSync::GodMode(on));
            let _ = hook::enqueue(MainThreadCmd::SetPlayerGodMode(on));
        }
        ScriptStep::NeverWanted(on) => {
            hook::set_loop_bit(hook::LOOP_NEVER_WANTED, on);
            push_ui_sync(ScriptUiSync::NeverWanted(on));
            if on {
                let _ = hook::enqueue(MainThreadCmd::ClearWantedIfActive);
            }
        }
        ScriptStep::RainbomizerTraffic(on) => {
            push_ui_sync(ScriptUiSync::RainboTraffic(on));
            let _ = hook::enqueue(MainThreadCmd::SetRainbomizerTraffic {
                enabled: on,
                include_all: false,
            });
        }
        ScriptStep::RainbomizerPeds(on) => {
            push_ui_sync(ScriptUiSync::RainboPeds(on));
            let _ = hook::enqueue(MainThreadCmd::SetRainbomizerPeds {
                enabled: on,
                include_animals: false,
            });
        }
    }
}

fn parse_u64_token(tok: &str) -> Option<u64> {
    let t = tok.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<u64>().ok()
    }
}

fn parse_bool_token(tok: &str) -> bool {
    matches!(
        tok.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "on" | "yes" | "enable" | "enabled"
    )
}

fn strip_inline_comment(s: &str) -> &str {
    let mut end = s.len();
    if let Some(i) = s.find('#') {
        end = end.min(i);
    }
    if let Some(i) = s.find("//") {
        end = end.min(i);
    }
    s[..end].trim()
}

fn parse_first_bool_token(rest: &str) -> bool {
    strip_inline_comment(rest)
        .split_whitespace()
        .next()
        .is_some_and(parse_bool_token)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

/// Parses `.ms` / `.txt` script text into a flat bounded list of [`ScriptStep`]s,
/// expanding nested `repeat <N> ... end` blocks safely (capped at `MAX_EXPANDED_STEPS`).
pub fn parse_script_source(src: &str) -> Vec<ScriptStep> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut stack: Vec<(usize, Vec<ScriptStep>)> = vec![(1, Vec::new())];
    let mut ignored_repeat_depth = 0usize;
    for raw in src.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
        let rest_raw = parts.next().unwrap_or("").trim();
        let rest = if cmd == "notify" {
            rest_raw
        } else {
            strip_inline_comment(rest_raw)
        };

        if cmd == "repeat" {
            let count = match rest.split_whitespace().next() {
                Some(tok) => tok
                    .parse::<usize>()
                    .map(|n| n.min(MAX_REPEAT_COUNT))
                    .unwrap_or(1),
                None => 1,
            };
            if stack.len() < MAX_REPEAT_DEPTH && ignored_repeat_depth == 0 {
                stack.push((count, Vec::new()));
            } else {
                ignored_repeat_depth += 1;
            }
            continue;
        }
        if cmd == "end" {
            if ignored_repeat_depth > 0 {
                ignored_repeat_depth -= 1;
                continue;
            }
            if stack.len() > 1
                && let Some((count, body)) = stack.pop()
                && let Some((_, parent)) = stack.last_mut()
            {
                for _ in 0..count {
                    for s in &body {
                        if parent.len() >= MAX_EXPANDED_STEPS {
                            break;
                        }
                        parent.push(s.clone());
                    }
                    if parent.len() >= MAX_EXPANDED_STEPS {
                        break;
                    }
                }
            }
            continue;
        }
        if ignored_repeat_depth > 0 {
            continue;
        }

        let step = match cmd.as_str() {
            "notify" => {
                if rest.is_empty() {
                    None
                } else if let Some((t, b)) = rest.split_once('|') {
                    let title = truncate_chars(t.trim(), 64);
                    let body = truncate_chars(b.trim(), 240);
                    if title.is_empty() && body.is_empty() {
                        None
                    } else {
                        Some(ScriptStep::Notify {
                            title: if title.is_empty() {
                                "Macro Script".to_owned()
                            } else {
                                title
                            },
                            body,
                        })
                    }
                } else {
                    Some(ScriptStep::Notify {
                        title: "Macro Script".to_owned(),
                        body: truncate_chars(rest, 240),
                    })
                }
            }
            "wait" | "sleep" => rest
                .split_whitespace()
                .next()
                .and_then(|t| t.parse::<u64>().ok())
                .map(|ms| ScriptStep::WaitMs(ms.clamp(10, 60_000))),
            "teleport" | "tp" => {
                let nums: Vec<f32> = rest
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .filter(|t| !t.is_empty())
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if nums.len() >= 3
                    && nums[..3]
                        .iter()
                        .all(|v| v.is_finite() && v.abs() < 100_000.0)
                {
                    Some(ScriptStep::Teleport([nums[0], nums[1], nums[2]]))
                } else {
                    None
                }
            }
            "spawn_vehicle" => {
                let mut toks = rest.split_whitespace();
                toks.next().and_then(parse_u64_token).filter(|&h| h != 0).map(|h| {
                    let warp = toks.next().map(parse_bool_token).unwrap_or(true);
                    ScriptStep::SpawnVehicle {
                        hash64: h,
                        warp_inside: warp,
                    }
                })
            }
            "spawn_ped" => {
                let mut toks = rest.split_whitespace();
                toks.next().and_then(parse_u64_token).filter(|&h| h != 0).map(|h| {
                    let role = match toks.next().map(|s| s.to_ascii_lowercase()).as_deref() {
                        Some("defender" | "bodyguard" | "1") => 1,
                        Some("attacker" | "hostile" | "2") => 2,
                        _ => 0,
                    };
                    ScriptStep::SpawnPed { hash64: h, role }
                })
            }
            "give_item" => {
                let mut toks = rest.split_whitespace();
                toks.next()
                    .and_then(parse_u64_token)
                    .and_then(|h| u32::try_from(h).ok())
                    .filter(|&h| h != 0)
                    .map(|h| {
                        let qty = toks
                            .next()
                            .and_then(|t| t.parse::<u32>().ok())
                            .unwrap_or(1)
                            .clamp(1, 99);
                        ScriptStep::GiveItem {
                            item_hash32: h,
                            quantity: qty,
                        }
                    })
            }
            "equip_item" => {
                let mut toks = rest.split_whitespace();
                toks.next()
                    .and_then(parse_u64_token)
                    .and_then(|h| u32::try_from(h).ok())
                    .filter(|&h| h != 0)
                    .map(|h| {
                        let vh = toks
                            .next()
                            .and_then(parse_u64_token)
                            .and_then(|v| u32::try_from(v).ok())
                            .unwrap_or(0);
                        ScriptStep::EquipItem {
                            item_hash32: h,
                            var_hash32: vh,
                        }
                    })
            }
            "set_weather" => {
                let mut toks = rest.split_whitespace();
                toks.next().and_then(|t| t.parse::<i32>().ok()).map(|w| {
                    let lock = toks.next().map(parse_bool_token).unwrap_or(false);
                    ScriptStep::SetWeather {
                        weather_id: w.clamp(-1, 64),
                        lock,
                    }
                })
            }
            "set_time" => {
                let nums: Vec<i32> = rest
                    .split(|c: char| c.is_whitespace() || c == ':')
                    .filter(|t| !t.is_empty())
                    .filter_map(|t| t.parse::<i32>().ok())
                    .collect();
                if !nums.is_empty() {
                    Some(ScriptStep::SetTime {
                        hour: nums[0].clamp(0, 23),
                        minute: nums.get(1).copied().unwrap_or(0).clamp(0, 59),
                        second: nums.get(2).copied().unwrap_or(0).clamp(0, 59),
                    })
                } else {
                    None
                }
            }
            "set_time_scale" | "time_scale" => rest
                .split_whitespace()
                .next()
                .and_then(|t| t.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .map(|s| ScriptStep::SetTimeScale(s.clamp(0.10, 2.00))),
            "god_mode" => Some(ScriptStep::GodMode(parse_first_bool_token(rest))),
            "never_wanted" => Some(ScriptStep::NeverWanted(parse_first_bool_token(rest))),
            "rainbomizer_traffic" => {
                Some(ScriptStep::RainbomizerTraffic(parse_first_bool_token(rest)))
            }
            "rainbomizer_peds" => Some(ScriptStep::RainbomizerPeds(parse_first_bool_token(rest))),
            _ => None,
        };

        if let Some(s) = step
            && let Some((_, top)) = stack.last_mut()
            && top.len() < MAX_EXPANDED_STEPS
        {
            top.push(s);
        }
    }

    // Flush any unclosed repeat blocks safely instead of dropping commands.
    while stack.len() > 1 {
        if let Some((_, body)) = stack.pop()
            && let Some((_, parent)) = stack.last_mut()
        {
            for s in body {
                if parent.len() >= MAX_EXPANDED_STEPS {
                    break;
                }
                parent.push(s);
            }
        }
    }
    stack.pop().map(|(_, v)| v).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_parser_repeat_blocks_and_nonblocking_runner_roundtrip() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        stop_all_scripts();
        assert!(!has_running_scripts());

        let src = r#"
            # Sample cleanroom macro script
            notify Demo | Starting macro!
            god_mode on
            never_wanted true
            set_time 18 30 0
            set_time_scale 0.5
            teleport 100.5, -200.25, 15.0
            spawn_vehicle 0x1122334455667788 true
            spawn_ped 0xAABBCCDD11223344 defender
            give_item 0x12345678 5
            equip_item 0x87654321 0x00001111
            rainbomizer_traffic on
            rainbomizer_peds off
            repeat 3
                notify Loop | Tick
                wait 25
            end
        "#;
        let steps = parse_script_source(src);
        assert_eq!(steps.len(), 12 + 3 * 2);
        assert_eq!(
            steps[0],
            ScriptStep::Notify {
                title: "Demo".into(),
                body: "Starting macro!".into(),
            }
        );
        assert_eq!(steps[4], ScriptStep::SetTimeScale(0.5));
        assert_eq!(steps[5], ScriptStep::Teleport([100.5, -200.25, 15.0]));
        assert_eq!(steps[10], ScriptStep::RainbomizerTraffic(true));
        assert_eq!(steps[11], ScriptStep::RainbomizerPeds(false));
        assert_eq!(steps[13], ScriptStep::WaitMs(25));

        // Catalog load & non-blocking wait tick test
        let dir = std::env::temp_dir().join(format!("karma_scripts_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scripts")).expect("create scripts dir");
        std::fs::write(dir.join("scripts").join("README.txt"), "notify Ignore | Me").unwrap();
        std::fs::write(
            dir.join("scripts").join("demo_macro.ms"),
            "notify Ready | Step 1\nwait 500\nnotify Done | Step 2\n",
        )
        .unwrap();

        init_scripts(&dir);
        let list = list_scripts();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].filename, "demo_macro.ms");

        let _ = drain_script_toasts();
        assert!(run_script(0).is_ok());
        assert!(has_running_scripts());
        tick_scripts();
        // Should have emitted Step 1 toast and paused on `wait 500`!
        let toasts = drain_script_toasts();
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].0, "Ready");
        assert!(has_running_scripts());

        stop_all_scripts();
        assert!(!has_running_scripts());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v314_script_edge_cases_deep_repeat_zero_truncation_and_size_cap() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        stop_all_scripts();

        // 1. `repeat 0` skips body cleanly; overflowing u32 hashes & out-of-range coords rejected.
        let src = r#"
            repeat 0
                notify Skipped | Should not run
            end
            give_item 0x100000000 5
            equip_item 0x100000000 0x1
            teleport 999999.0 0.0 0.0
            teleport NaN 1.0 2.0
            set_weather 999 on
            notify |
        "#;
        let steps = parse_script_source(src);
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0], ScriptStep::SetWeather { weather_id: 64, lock: true });

        // 2. Excessively nested `repeat` (> MAX_REPEAT_DEPTH) must NOT corrupt outer blocks on `end`.
        let mut deep = String::from("repeat 2\nnotify Outer | Before\n");
        for _ in 0..10 {
            deep.push_str("repeat 2\n");
        }
        deep.push_str("notify Deep | Ignored\n");
        for _ in 0..10 {
            deep.push_str("end\n");
        }
        deep.push_str("notify Outer | After\nend\n");
        let deep_steps = parse_script_source(&deep);
        let outer_after = deep_steps
            .iter()
            .filter(|s| matches!(s, ScriptStep::Notify { body, .. } if body == "After"))
            .count();
        assert_eq!(outer_after, 2, "outer repeat block must survive excess nesting");

        // 3. Oversized (> 256 KiB) `.txt` files in `scripts/` are skipped without stalling hot-reload.
        let dir = std::env::temp_dir().join(format!("karma_scripts_cap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scripts")).unwrap();
        std::fs::write(
            dir.join("scripts").join("huge_log.txt"),
            "notify Big | Line\n".repeat(20_000),
        )
        .unwrap();
        std::fs::write(dir.join("scripts").join("small.ms"), "notify Ok | Ready\n").unwrap();
        init_scripts(&dir);
        let list = list_scripts();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].filename, "small.ms");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v318_script_inline_comments_and_ui_sync_queue() {
        let _guard = crate::TEST_INPUT_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _ = drain_ui_sync();

        let src = r#"
            god_mode on # enable invincibility
            never_wanted true // clear wanted level
            rainbomizer_traffic 1 # randomize cars
            rainbomizer_peds off // disable ped rainbo
            set_time_scale 0.50 # half speed
            set_time 18 30 # golden hour
            teleport 10.0 20.0 30.0 # target coords
        "#;
        let steps = parse_script_source(src);
        assert_eq!(
            steps,
            vec![
                ScriptStep::GodMode(true),
                ScriptStep::NeverWanted(true),
                ScriptStep::RainbomizerTraffic(true),
                ScriptStep::RainbomizerPeds(false),
                ScriptStep::SetTimeScale(0.50),
                ScriptStep::SetTime {
                    hour: 18,
                    minute: 30,
                    second: 0,
                },
                ScriptStep::Teleport([10.0, 20.0, 30.0]),
            ]
        );

        for s in steps {
            dispatch_script_step(s);
        }
        let synced = drain_ui_sync();
        assert_eq!(
            synced,
            vec![
                ScriptUiSync::GodMode(true),
                ScriptUiSync::NeverWanted(true),
                ScriptUiSync::RainboTraffic(true),
                ScriptUiSync::RainboPeds(false),
                ScriptUiSync::TimeScale(0.50),
            ]
        );
        // Subsequent drain must be empty (`0.00 ms` idle check).
        assert!(drain_ui_sync().is_empty());
        hook::set_loop_mask(0);
    }
}
