//! Cleanroom external catalog name database (`<karmaStuff>/names.json`).
//!
//! Zero game-specific names or hashes are embedded in source: all human-readable
//! labels for peds, vehicles, weapons, and outfits are loaded dynamically (and
//! hot-reloaded on `Ctrl+F7`) from `<karmaStuff>/names.json`.
//!
//! Uses a small self-contained std-only JSON parser so compile times stay fast
//! and zero extra crate dependencies are required.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

mod embedded_names_gen {
    include!(concat!(env!("OUT_DIR"), "/embedded_names_gen.rs"));
}

static LOADED_FROM_EMBEDDED: AtomicBool = AtomicBool::new(false);

/// Returns `true` when this binary was built with a compact uncompressed UTF-8 fallback catalog.
pub fn has_embedded_names() -> bool {
    embedded_names_gen::HAS_EMBEDDED_NAMES && !embedded_names_gen::EMBEDDED_NAMES_JSON.is_empty()
}

/// Returns `true` when the currently active name table was loaded from the embedded fallback
/// (rather than an external disk `karmaStuff/names.json` override).
#[allow(dead_code)]
pub fn loaded_from_embedded() -> bool {
    LOADED_FROM_EMBEDDED.load(Ordering::Relaxed)
}

/// Returns a short source label (`"disk"`, `"<embedded>"`, or `"none"`) for diagnostics.
#[allow(dead_code)]
pub fn names_source_label() -> &'static str {
    if total_count() == 0 {
        "none"
    } else if LOADED_FROM_EMBEDDED.load(Ordering::Relaxed) {
        "<embedded>"
    } else {
        "disk"
    }
}

/// Returns the optional build-time embedded compact UTF-8 `names.json` catalog without copying.
pub fn embedded_names_str() -> Option<&'static str> {
    has_embedded_names().then_some(embedded_names_gen::EMBEDDED_NAMES_JSON)
}

/// Returns an owned copy of the optional build-time embedded `names.json` catalog (if present).
pub fn embedded_names_json() -> Option<String> {
    embedded_names_str().map(str::to_owned)
}

/// Broad catalog category used for filtering and badging ped entries in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PedCatalogCategory {
    Player,
    Npc,
    Animal,
}

/// Fine-grained exhaustive skin group for Ped Spawner & Model Changer tabs.
///
/// Every ped entry maps to exactly one `PedSkinGroup` so zero models are ever
/// silently dropped when switching separated skin categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PedSkinGroup {
    Player,
    StoryMission,
    LawAndService,
    GangAndHostile,
    MaleCivilian,
    FemaleCivilian,
    Animal,
    OtherNpc,
}

impl PedSkinGroup {
    /// Deterministic display order of all separated Ped Spawner skin groups.
    pub const ALL: &'static [PedSkinGroup] = &[
        Self::Player,
        Self::StoryMission,
        Self::LawAndService,
        Self::GangAndHostile,
        Self::MaleCivilian,
        Self::FemaleCivilian,
        Self::Animal,
        Self::OtherNpc,
    ];

    /// Human-readable category filter title for menus and headers.
    pub fn label(self) -> &'static str {
        match self {
            Self::Player => "Protagonists",
            Self::StoryMission => "Story & Mission",
            Self::LawAndService => "Law & Service",
            Self::GangAndHostile => "Gangs & Hostiles",
            Self::MaleCivilian => "Male Civilians",
            Self::FemaleCivilian => "Female Civilians",
            Self::Animal => "Animals & Wildlife",
            Self::OtherNpc => "Other NPCs",
        }
    }

    /// Compact badge tag for spawner footers and list rows.
    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Player => "Player",
            Self::StoryMission => "Story",
            Self::LawAndService => "Law/Svc",
            Self::GangAndHostile => "Gang",
            Self::MaleCivilian => "Civ (M)",
            Self::FemaleCivilian => "Civ (F)",
            Self::Animal => "Animal",
            Self::OtherNpc => "NPC",
        }
    }
}

impl PedCatalogCategory {
    /// Short human-readable label for UI tags and filters.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Player => "Player",
            Self::Npc => "NPC",
            Self::Animal => "Animal",
        }
    }

    /// Parses a category string from `names.json` (case-insensitive; defaults to `Npc`).
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "player" | "protagonist" | "story" | "main" => Self::Player,
            "animal" | "wildlife" | "creature" | "pet" | "bird" | "fish" | "reptile" | "mammal"
            | "amphibian" => Self::Animal,
            _ => Self::Npc,
        }
    }
}

/// Resolved name metadata for a ped model hash (`hash64`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedNameEntry {
    /// Canonical model identifier (e.g. `example_ped_01`), if known.
    pub model: String,
    /// Human-readable display name shown in the menu.
    pub name: String,
    /// Catalog category (`Player`, `Npc`, or `Animal`).
    pub category: PedCatalogCategory,
}

/// Resolved name & gender metadata for a wardrobe outfit (`hash32`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutfitNameEntry {
    pub name: String,
    /// Normalized engine gender code: `"M"` (Male), `"F"` (Female), or `"U"` (Unisex/Shared).
    pub gender: String,
}

/// Verified animation clip entry loaded from external `names.json` (`"animations"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimCatalogEntry {
    pub category: String,
    pub name: String,
    pub dict_hash: u32,
    pub clip_hash: u32,
    pub looped: bool,
    pub upper_body: bool,
}

/// Verified individual clothing/hair/accessory catalog entry loaded from external `names.json` (`"wardrobe_items"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WardrobeItemEntry {
    pub slot: String,
    pub name: String,
    pub item_hash: u32,
    pub cat_hash: u32,
    /// Normalized engine gender code: `"M"` (Male), `"F"` (Female), or `"U"` (Unisex/Any).
    pub gender: String,
    /// `true` for hairstyle and facial-hair grooming slots (`hair`, `beard`, `mustache`, `stubble`).
    pub grooming: bool,
}

/// Verified inventory consumable / buff / tool / valuable entry loaded from external `names.json` (`"items"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InventoryItemEntry {
    pub category: String,
    pub name: String,
    pub desc: String,
    pub item_hash: u32,
    pub default_qty: u32,
}

/// Verified world atlas / landmark / interior coordinate entry loaded from external `names.json` (`"locations"`).
#[derive(Clone, Debug, PartialEq)]
pub struct LocationEntry {
    pub category: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub desc: String,
}

/// Verified mission script entry loaded from external `names.json` (`"missions"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionCatalogEntry {
    pub chapter: String,
    pub name: String,
    pub description: String,
    pub script_hash: u32,
}

/// Verified body morph expression entry loaded from external `names.json` (`"body_morphs"`).
#[derive(Clone, Debug, PartialEq)]
pub struct BodyMorphEntry {
    pub region: String,
    pub name: String,
    pub expr_hash: u32,
    pub min: f32,
    pub max: f32,
}

/// Verified tattoo catalog entry loaded from external `names.json` (`"tattoos"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TattooEntry {
    pub zone: String,
    pub slot: String,
    pub name: String,
    pub item_hash: u32,
    pub cat_hash: u32,
    pub gender: String,
}

#[derive(Clone, Debug, Default)]
struct NameTable {
    peds: HashMap<u64, PedNameEntry>,
    vehicles: HashMap<u64, String>,
    weapons: HashMap<u32, String>,
    outfits: HashMap<u32, OutfitNameEntry>,
    animations: Vec<AnimCatalogEntry>,
    wardrobe_items: Vec<WardrobeItemEntry>,
    wardrobe_by_hash: HashMap<u32, usize>,
    wardrobe_var_overrides: HashMap<u32, u32>,
    missions: Vec<MissionCatalogEntry>,
    stats_map: HashMap<u32, (String, String)>,
    body_morphs: Vec<BodyMorphEntry>,
    tattoos: Vec<TattooEntry>,
    tattoos_by_hash: HashMap<u32, usize>,
    tattoo_cat_hashes: Vec<u32>,
    items: Vec<InventoryItemEntry>,
    items_by_hash: HashMap<u32, usize>,
    locations: Vec<LocationEntry>,
    vehicle_mod_items: HashMap<u32, String>,
}

impl NameTable {
    fn total(&self) -> usize {
        self.peds.len()
            + self.vehicles.len()
            + self.weapons.len()
            + self.outfits.len()
            + self.animations.len()
            + self.wardrobe_items.len()
            + self.missions.len()
            + self.stats_map.len()
            + self.body_morphs.len()
            + self.tattoos.len()
            + self.items.len()
            + self.locations.len()
            + self.vehicle_mod_items.len()
    }

    fn parse_json(raw: &str) -> Self {
        let mut table = Self::default();
        let trimmed = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
        let Some(JsonValue::Object(root)) = JsonParser::new(trimmed).parse() else {
            return table;
        };

        for (section, value) in root {
            match section.as_str() {
                "peds" => parse_peds_section(value, &mut table.peds),
                "vehicles" => parse_u64_name_section(value, &mut table.vehicles),
                "weapons" => parse_u32_name_section(value, &mut table.weapons),
                "outfits" => parse_outfits_section(value, &mut table.outfits),
                "animations" => parse_animations_section(value, &mut table.animations),
                "wardrobe_items" => parse_wardrobe_items_section(
                    value,
                    &mut table.wardrobe_items,
                    &mut table.wardrobe_by_hash,
                    &mut table.wardrobe_var_overrides,
                ),
                "missions" => parse_missions_section(value, &mut table.missions),
                "stats" => parse_stats_section(value, &mut table.stats_map),
                "body_morphs" => parse_body_morphs_section(value, &mut table.body_morphs),
                "tattoos" => parse_tattoos_section(
                    value,
                    &mut table.tattoos,
                    &mut table.tattoos_by_hash,
                    &mut table.tattoo_cat_hashes,
                ),
                "items" | "inventory_items" => parse_inventory_items_section(
                    value,
                    &mut table.items,
                    &mut table.items_by_hash,
                ),
                "locations" => parse_locations_section(value, &mut table.locations),
                "vehicle_mod_items" => {
                    parse_u32_name_section(value, &mut table.vehicle_mod_items)
                }
                _ => {}
            }
        }
        table
    }
}

static NAME_TABLE: OnceLock<RwLock<NameTable>> = OnceLock::new();

fn global_table() -> &'static RwLock<NameTable> {
    NAME_TABLE.get_or_init(|| RwLock::new(NameTable::default()))
}

#[cfg(windows)]
fn current_module_dir() -> Option<PathBuf> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStringExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleExW(
            dw_flags: u32,
            lp_module_name: *const c_void,
            ph_module: *mut *mut c_void,
        ) -> i32;
        fn GetModuleFileNameW(h_module: *mut c_void, lp_filename: *mut u16, n_size: u32) -> u32;
    }

    const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x0000_0004;
    const GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT: u32 = 0x0000_0002;
    let mut hmod: *mut c_void = std::ptr::null_mut();
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            current_module_dir as *const c_void,
            &mut hmod,
        )
    };
    if ok == 0 || hmod.is_null() {
        return None;
    }
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetModuleFileNameW(hmod, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(&buf[..n]));
    path.parent().map(Path::to_path_buf)
}

#[cfg(not(windows))]
fn current_module_dir() -> Option<PathBuf> {
    None
}

fn push_unique_candidate(out: &mut Vec<PathBuf>, p: PathBuf) {
    if !out.iter().any(|existing| existing == &p) {
        out.push(p);
    }
}

/// Loads (or hot-reloads) `<dir>/names.json` into the global lookup cache.
///
/// Mirrors `RvaTable::load` search fallbacks (`<dir>/names.json`, sibling
/// `karmaStuff/names.json`, `config/names.json`, DLL-relative, executable-relative,
/// and working-directory `karmaStuff/names.json`), preferring the first candidate
/// containing at least one non-zero entry.
/// Returns the total number of loaded entries across all catalog sections.
pub fn reload(dir: &Path) -> usize {
    #[cfg(test)]
    let _parallel_test_guard = acquire_names_lock_if_not_held();
    let mut candidates: Vec<PathBuf> = Vec::with_capacity(24);
    if let Ok(env_p) = std::env::var("KARMA_NAMES_PATH") {
        let trimmed = env_p.trim();
        if !trimmed.is_empty() {
            let pb = PathBuf::from(trimmed);
            if pb.is_dir() {
                push_unique_candidate(&mut candidates, pb.join("names.json"));
            } else {
                push_unique_candidate(&mut candidates, pb);
            }
        }
    }
    push_unique_candidate(&mut candidates, dir.join("names.json"));
    push_unique_candidate(&mut candidates, dir.join("karmaStuff").join("names.json"));
    push_unique_candidate(&mut candidates, dir.join("config").join("names.json"));
    if let Some(parent) = dir.parent() {
        push_unique_candidate(&mut candidates, parent.join("karmaStuff").join("names.json"));
        push_unique_candidate(&mut candidates, parent.join("names.json"));
        push_unique_candidate(&mut candidates, parent.join("config").join("names.json"));
        if let Some(grandparent) = parent.parent() {
            push_unique_candidate(&mut candidates, grandparent.join("karmaStuff").join("names.json"));
            push_unique_candidate(&mut candidates, grandparent.join("config").join("names.json"));
            push_unique_candidate(&mut candidates, grandparent.join("names.json"));
        }
    }
    if let Some(dll_dir) = current_module_dir() {
        push_unique_candidate(&mut candidates, dll_dir.join("karmaStuff").join("names.json"));
        push_unique_candidate(&mut candidates, dll_dir.join("config").join("names.json"));
        push_unique_candidate(&mut candidates, dll_dir.join("names.json"));
        if let Some(dll_parent) = dll_dir.parent() {
            push_unique_candidate(&mut candidates, dll_parent.join("karmaStuff").join("names.json"));
            push_unique_candidate(&mut candidates, dll_parent.join("config").join("names.json"));
            push_unique_candidate(&mut candidates, dll_parent.join("names.json"));
            if let Some(dll_gp) = dll_parent.parent() {
                push_unique_candidate(&mut candidates, dll_gp.join("karmaStuff").join("names.json"));
                push_unique_candidate(&mut candidates, dll_gp.join("config").join("names.json"));
            }
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        push_unique_candidate(&mut candidates, exe_dir.join("karmaStuff").join("names.json"));
        push_unique_candidate(&mut candidates, exe_dir.join("config").join("names.json"));
        push_unique_candidate(&mut candidates, exe_dir.join("names.json"));
        if let Some(exe_parent) = exe_dir.parent() {
            push_unique_candidate(&mut candidates, exe_parent.join("karmaStuff").join("names.json"));
            push_unique_candidate(&mut candidates, exe_parent.join("config").join("names.json"));
            if let Some(exe_gp) = exe_parent.parent() {
                push_unique_candidate(&mut candidates, exe_gp.join("karmaStuff").join("names.json"));
                push_unique_candidate(&mut candidates, exe_gp.join("config").join("names.json"));
            }
        }
    }
    #[cfg(not(test))]
    if let Ok(cwd) = std::env::current_dir() {
        push_unique_candidate(&mut candidates, cwd.join("karmaStuff").join("names.json"));
        push_unique_candidate(&mut candidates, cwd.join("config").join("names.json"));
        push_unique_candidate(&mut candidates, cwd.join("names.json"));
        if let Some(cwd_parent) = cwd.parent() {
            push_unique_candidate(&mut candidates, cwd_parent.join("karmaStuff").join("names.json"));
        }
    }

    const MAX_NAMES_JSON_BYTES: u64 = 32 * 1024 * 1024;
    let mut chosen = NameTable::default();
    for cand in candidates {
        if cand
            .metadata()
            .map(|m| m.len() > MAX_NAMES_JSON_BYTES)
            .unwrap_or(false)
        {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&cand) {
            let parsed = NameTable::parse_json(&text);
            if parsed.total() > 0 {
                chosen = parsed;
                break;
            }
        }
    }

    let total = chosen.total();
    let mut guard = global_table().write().unwrap_or_else(|e| e.into_inner());
    if total > 0 {
        *guard = chosen;
        LOADED_FROM_EMBEDDED.store(false, Ordering::Relaxed);
        return total;
    }
    // Never wipe an already-populated `NAME_TABLE` (e.g. prior disk load) if a later reload
    // scans an empty folder; only fall back to the embedded compact UTF-8 catalog when cold!
    let existing = guard.total();
    if existing > 0 {
        return existing;
    }
    if let Some(text) = embedded_names_str() {
        let parsed = NameTable::parse_json(text);
        let emb_total = parsed.total();
        if emb_total > 0 {
            *guard = parsed;
            LOADED_FROM_EMBEDDED.store(true, Ordering::Relaxed);
            return emb_total;
        }
    }
    0
}

/// Number of ped model names currently loaded from `names.json`.
pub fn ped_count() -> usize {
    global_table()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .peds
        .len()
}

/// Total entries currently loaded in the global `names.json` lookup table.
pub fn total_count() -> usize {
    global_table()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .total()
}

/// Looks up a ped model entry by its 64-bit model hash.
pub fn lookup_ped(hash64: u64) -> Option<PedNameEntry> {
    if hash64 == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.peds.get(&hash64).cloned()
}

/// Parses a non-zero 64-bit model hash from user input (accepts `"0x..."`, bare hex,
/// or bracketed tags like `"[0x1234...]"`).
pub fn parse_hash64(raw: &str) -> Option<u64> {
    let cleaned = raw.trim().trim_matches(|c| matches!(c, '[' | ']' | '(' | ')'));
    parse_hex_u64(cleaned)
}

/// Parses a non-zero 32-bit item/component/outfit/weapon hash from user input
/// (accepts `"0x..."`, bare hex, or bracketed tags like `"[0x12345678]"`).
pub fn parse_hash32(raw: &str) -> Option<u32> {
    let cleaned = raw.trim().trim_matches(|c| matches!(c, '[' | ']' | '(' | ')'));
    parse_hex_u32(cleaned)
}

/// Canonical uppercase 64-bit hex hash display string (`0x{:016X}`).
pub fn format_hash64(hash64: u64) -> String {
    format!("0x{hash64:016X}")
}

/// Canonical uppercase 32-bit hex hash display string (`0x{:08X}`).
pub fn format_hash32(hash32: u32) -> String {
    format!("0x{hash32:08X}")
}

/// Looks up a ped model entry by a hex string (`"0x..."` or bare hex), returning `(hash64, entry)`.
pub fn lookup_ped_by_hex(hex: &str) -> Option<(u64, PedNameEntry)> {
    let h = parse_hash64(hex)?;
    lookup_ped(h).map(|e| (h, e))
}

/// Looks up a vehicle display name by a hex string (`"0x..."` or bare hex), returning `(hash64, name)`.
pub fn lookup_vehicle_by_hex(hex: &str) -> Option<(u64, String)> {
    let h = parse_hash64(hex)?;
    lookup_vehicle(h).map(|n| (h, n))
}

/// Looks up a wardrobe item entry by a 32-bit hex string (`"0x..."` or bare hex).
pub fn lookup_wardrobe_item_by_hex(hex: &str) -> Option<(u32, WardrobeItemEntry)> {
    let h = parse_hash32(hex)?;
    lookup_wardrobe_item(h).map(|e| (h, e))
}

/// Exhaustively classifies any ped into a separated `PedSkinGroup` using clean generic
/// category/model/label heuristics. Never returns `None` so zero models are ever dropped.
pub fn classify_ped_skin_group(
    category: PedCatalogCategory,
    model: &str,
    display_name: &str,
    is_law: bool,
) -> PedSkinGroup {
    match category {
        PedCatalogCategory::Player => return PedSkinGroup::Player,
        PedCatalogCategory::Animal => return PedSkinGroup::Animal,
        PedCatalogCategory::Npc => {}
    }

    let m = model.trim().to_ascii_lowercase();
    let n = display_name.trim().to_ascii_lowercase();

    const LAW_PREFIXES: &[&str] = &[
        "s_m_y_cop",
        "s_f_y_cop",
        "s_m_y_sheriff",
        "s_f_y_sheriff",
        "s_m_y_swat",
        "s_m_y_hwaycop",
        "s_m_y_ranger",
        "s_m_y_fireman",
        "s_m_m_paramedic",
        "s_m_m_security",
        "s_m_m_marine",
        "s_m_y_marine",
        "s_m_m_armoured",
        "s_m_y_uscg",
        "s_m_m_fib",
        "s_m_m_cia",
    ];
    const LAW_PHRASES: &[&str] = &[
        "police",
        "sheriff",
        "swat",
        "officer",
        "deputy",
        "trooper",
        "firefighter",
        "paramedic",
        "security",
        "coast guard",
        "military",
        "marine",
        "ranger",
        "marshal",
        "detective",
        "guard",
    ];
    let has_law_tok = n
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|t| matches!(t, "cop" | "cops" | "emt" | "army" | "law"));
    if is_law
        || LAW_PREFIXES.iter().any(|p| m.starts_with(p))
        || LAW_PHRASES.iter().any(|p| n.contains(p))
        || has_law_tok
    {
        return PedSkinGroup::LawAndService;
    }

    const GANG_PHRASES: &[&str] = &[
        "gang",
        "cartel",
        "mafia",
        "thug",
        "enforcer",
        "smuggler",
        "bandit",
        "outlaw",
        "pirate",
        "robber",
        "heist",
    ];
    let has_hostile_biker = n.contains("biker") && !n.contains("mountain biker");
    let has_mob_tok = n
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|t| t == "mob");
    if m.starts_with("g_m_")
        || m.starts_with("g_f_")
        || GANG_PHRASES.iter().any(|p| n.contains(p))
        || has_hostile_biker
        || has_mob_tok
    {
        return PedSkinGroup::GangAndHostile;
    }

    const STORY_PREFIXES: &[&str] = &[
        "cs_", "csc_", "css_", "cti_", "ig_", "m_", "ie_", "cmp_", "com_", "act_", "ag_", "ex_",
    ];
    const STORY_LABEL_PREFIXES: &[&str] = &[
        "story:",
        "mission:",
        "cutscene:",
        "camp:",
        "contact:",
        "side chapter:",
        "side:",
        "ambient encounter:",
        "encounter:",
        "activity:",
        "script npc:",
        "pilot npc:",
        "discovery:",
        "extra:",
        "special:",
    ];
    if STORY_PREFIXES.iter().any(|p| m.starts_with(p))
        || STORY_LABEL_PREFIXES.iter().any(|p| n.starts_with(p))
    {
        return PedSkinGroup::StoryMission;
    }

    if m.starts_with("a_f_") || m.starts_with("s_f_") || m.starts_with("u_f_") || n.contains("(f)") || m.contains("_f_") {
        return PedSkinGroup::FemaleCivilian;
    }
    if m.starts_with("a_m_") || m.starts_with("s_m_") || m.starts_with("u_m_") || n.contains("(m)") || m.contains("_m_") {
        return PedSkinGroup::MaleCivilian;
    }

    PedSkinGroup::OtherNpc
}

/// Exhaustive human ped gender bucket for Skin Changer (`All / Male / Female`) filtering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PedGender {
    Male,
    Female,
    Unknown,
}

/// Classifies a ped's gender (`Male`, `Female`, or `Unknown`) from generic category, model prefix,
/// and display label cues. Checks leading `<class>_<gender>_<age>_` prefixes BEFORE embedded
/// age tokens (`_m_` = middle-aged in `a_f_m_*`) so female middle-aged NPCs are never misbucketed.
pub fn classify_ped_gender(
    category: PedCatalogCategory,
    model: &str,
    display_name: &str,
) -> PedGender {
    if category == PedCatalogCategory::Animal {
        return PedGender::Unknown;
    }
    let m = model.trim().to_ascii_lowercase();
    let n = display_name.trim().to_ascii_lowercase();

    // 1. Explicit leading engine `<class>_<gender>_` prefixes (takes priority over `_m_` age tokens!).
    const FEMALE_MODEL_PREFIXES: &[&str] = &[
        "a_f_", "s_f_", "u_f_", "g_f_", "p_f_", "cs_f_", "ig_f_", "mp_f_", "player_f",
    ];
    const MALE_MODEL_PREFIXES: &[&str] = &[
        "a_m_", "s_m_", "u_m_", "g_m_", "p_m_", "cs_m_", "ig_m_", "mp_m_", "player_m",
    ];
    if FEMALE_MODEL_PREFIXES.iter().any(|p| m.starts_with(p)) {
        return PedGender::Female;
    }
    if MALE_MODEL_PREFIXES.iter().any(|p| m.starts_with(p)) {
        return PedGender::Male;
    }

    // 2. Explicit `(F)` / `(M)` display tags from `names.json`.
    let has_f_tag = n.contains("(f)");
    let has_m_tag = n.contains("(m)");
    if has_f_tag && !has_m_tag {
        return PedGender::Female;
    }
    if has_m_tag && !has_f_tag {
        return PedGender::Male;
    }

    // 3. Embedded `_f_` / `_m_` or trailing `_f` / `_m` tokens in mission/story model identifiers.
    let m_tokens: Vec<&str> = m.split('_').filter(|t| !t.is_empty()).collect();
    let m_has_f = m_tokens.contains(&"f") || m_tokens.contains(&"female");
    let m_has_m = m_tokens.contains(&"m") || m_tokens.contains(&"male");
    if m_has_f && !m_has_m {
        return PedGender::Female;
    }
    if m_has_m && !m_has_f {
        return PedGender::Male;
    }

    // 4. Whole-word display-name gender cues.
    let mut word_f = false;
    let mut word_m = false;
    for tok in n.split(|c: char| !c.is_ascii_alphanumeric()) {
        match tok {
            "female" | "woman" | "women" | "girl" | "girls" | "lady" | "ladies" | "actress"
            | "waitress" | "hostess" | "queen" | "nun" | "mother" | "mom" | "sister"
            | "daughter" | "wife" | "girlfriend" | "stripper" | "dancer" | "prostitute" => {
                word_f = true;
            }
            "male" | "man" | "men" | "boy" | "boys" | "guy" | "guys" | "gentleman" | "waiter"
            | "king" | "priest" | "father" | "dad" | "brother" | "son" | "husband"
            | "boyfriend" => {
                word_m = true;
            }
            _ => {}
        }
    }
    if word_f && !word_m {
        return PedGender::Female;
    }
    if word_m && !word_f {
        return PedGender::Male;
    }

    PedGender::Unknown
}

/// Convenience wrapper classifying a loaded `PedNameEntry` into its `PedSkinGroup`.
pub fn classify_ped_entry(entry: &PedNameEntry, is_law: bool) -> PedSkinGroup {
    classify_ped_skin_group(entry.category, &entry.model, &entry.name, is_law)
}

/// Returns exhaustive per-group counts across all currently loaded `names.json` peds.
/// The sum of all 8 counts always equals `stats().0`.
pub fn ped_skin_group_counts() -> [(PedSkinGroup, usize); 8] {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    let mut counts = [
        (PedSkinGroup::Player, 0usize),
        (PedSkinGroup::StoryMission, 0),
        (PedSkinGroup::LawAndService, 0),
        (PedSkinGroup::GangAndHostile, 0),
        (PedSkinGroup::MaleCivilian, 0),
        (PedSkinGroup::FemaleCivilian, 0),
        (PedSkinGroup::Animal, 0),
        (PedSkinGroup::OtherNpc, 0),
    ];
    for entry in guard.peds.values() {
        let idx = match classify_ped_entry(entry, false) {
            PedSkinGroup::Player => 0,
            PedSkinGroup::StoryMission => 1,
            PedSkinGroup::LawAndService => 2,
            PedSkinGroup::GangAndHostile => 3,
            PedSkinGroup::MaleCivilian => 4,
            PedSkinGroup::FemaleCivilian => 5,
            PedSkinGroup::Animal => 6,
            PedSkinGroup::OtherNpc => 7,
        };
        counts[idx].1 += 1;
    }
    counts
}

/// Returns all loaded ped catalog entries `(hash64, PedNameEntry)` sorted deterministically
/// by `hash64`.
pub fn peds() -> Vec<(u64, PedNameEntry)> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<(u64, PedNameEntry)> = guard
        .peds
        .iter()
        .map(|(&h, e)| (h, e.clone()))
        .collect();
    out.sort_unstable_by_key(|(h, _)| *h);
    out
}

/// Looks up a vehicle display name by its 64-bit model hash.
pub fn lookup_vehicle(hash64: u64) -> Option<String> {
    if hash64 == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.vehicles.get(&hash64).cloned()
}

/// Looks up a weapon display name by its 32-bit hash.
pub fn lookup_weapon(hash32: u32) -> Option<String> {
    if hash32 == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.weapons.get(&hash32).cloned()
}

/// Cleanroom keyword lookup over loaded weapon catalog entries (`names.json`): returns the first
/// deterministic non-zero weapon hash matching the earliest keyword in `keywords` (case-insensitive).
pub fn find_weapon_hash_by_keywords(keywords: &[&str]) -> u32 {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    if guard.weapons.is_empty() {
        return 0;
    }
    for &kw in keywords {
        let needle = kw.to_ascii_lowercase();
        let mut best: Option<u32> = None;
        for (&h, name) in &guard.weapons {
            if h != 0
                && name.to_ascii_lowercase().contains(&needle)
                && best.is_none_or(|b| h < b)
            {
                best = Some(h);
            }
        }
        if let Some(h) = best {
            return h;
        }
    }
    0
}

/// Looks up a wardrobe outfit display name by its 32-bit outfit handle/hash.
pub fn lookup_outfit(hash32: u32) -> Option<String> {
    if hash32 == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.outfits.get(&hash32).map(|e| e.name.clone())
}

/// Looks up a wardrobe outfit's full `(name, gender)` metadata (`"M"` / `"F"` / `"U"`).
pub fn lookup_outfit_entry(hash32: u32) -> Option<OutfitNameEntry> {
    if hash32 == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.outfits.get(&hash32).cloned()
}

/// Looks up a wardrobe outfit's normalized gender code (`"M"`, `"F"`, or `"U"`) by its 32-bit hash.
pub fn lookup_outfit_gender(hash32: u32) -> Option<String> {
    if hash32 == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.outfits.get(&hash32).map(|e| e.gender.clone())
}

/// Returns loaded entry counts as `(peds, vehicles, weapons, outfits)`.
pub fn stats() -> (usize, usize, usize, usize) {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    (
        guard.peds.len(),
        guard.vehicles.len(),
        guard.weapons.len(),
        guard.outfits.len(),
    )
}

/// Returns all loaded animation clips from external `names.json` (`"animations"`).
pub fn animations() -> Vec<AnimCatalogEntry> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.animations.clone()
}

/// Returns all loaded individual wardrobe items from external `names.json` (`"wardrobe_items"`).
pub fn wardrobe_items() -> Vec<WardrobeItemEntry> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.wardrobe_items.clone()
}

/// Looks up a wardrobe item's metadata (slot, display name, category hash, gender) by `item_hash`.
pub fn lookup_wardrobe_item(item_hash: u32) -> Option<WardrobeItemEntry> {
    if item_hash == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    let &idx = guard.wardrobe_by_hash.get(&item_hash)?;
    guard.wardrobe_items.get(idx).cloned()
}

/// Looks up an optional preferred MetaPed `var_hash` override for `item_hash` from `names.json`
/// (`"var_hash"` / `"var"`, `0` when unspecified, `GH #124`).
pub fn lookup_wardrobe_item_var_hash(item_hash: u32) -> u32 {
    if item_hash == 0 {
        return 0;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.wardrobe_var_overrides.get(&item_hash).copied().unwrap_or(0)
}

/// Returns loaded extended catalog counts as `(animations, wardrobe_items)`.
pub fn extended_stats() -> (usize, usize) {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    (guard.animations.len(), guard.wardrobe_items.len())
}

/// Returns all loaded mission entries from external `names.json` (`"missions"`).
pub fn missions() -> Vec<MissionCatalogEntry> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.missions.clone()
}

/// Returns the number of loaded mission entries from external `names.json`.
pub fn mission_count() -> usize {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.missions.len()
}

/// Looks up a stat's human-readable `(name, category)` by its 32-bit base/stat hash
/// from external `names.json` (`"stats"` section). Category is one of
/// `"fitness"`, `"relationship"`, `"criminal"`, `"combat"`, `"vehicle"`, `"world"`, or `"other"`.
pub fn lookup_stat(hash32: u32) -> Option<(String, String)> {
    if hash32 == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.stats_map.get(&hash32).cloned()
}

/// Returns the number of loaded stat name entries from external `names.json`.
pub fn stat_count() -> usize {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.stats_map.len()
}

/// Returns all loaded body morph expression entries from external `names.json` (`"body_morphs"`).
pub fn body_morphs() -> Vec<BodyMorphEntry> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.body_morphs.clone()
}

/// Returns all loaded tattoo catalog entries from external `names.json` (`"tattoos"`).
pub fn tattoos() -> Vec<TattooEntry> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.tattoos.clone()
}

/// Returns a deduplicated, sorted list of all non-zero tattoo category hashes (`cat_hash`)
/// loaded from external `names.json`, for one-click removal of all equipped tattoos.
pub fn tattoo_category_hashes() -> Vec<u32> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.tattoo_cat_hashes.clone()
}

/// Looks up a tattoo entry's metadata (zone, slot, display name, category hash, gender) by `item_hash`.
pub fn lookup_tattoo(item_hash: u32) -> Option<TattooEntry> {
    if item_hash == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    let &idx = guard.tattoos_by_hash.get(&item_hash)?;
    guard.tattoos.get(idx).cloned()
}

/// Returns loaded Schema v4 catalog counts as `(body_morphs, tattoos)`.
pub fn wave6_stats() -> (usize, usize) {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    (guard.body_morphs.len(), guard.tattoos.len())
}

/// Normalizes any gender string (`"M"`, `"male"`, `"F"`, `"female"`, `"U"`, `"unisex"`, `"any"`)
/// into the canonical Schema v5 code (`"M"`, `"F"`, or `"U"`).
pub fn normalize_gender_code(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "m" | "male" => "M",
        "f" | "female" => "F",
        _ => "U",
    }
}

/// Returns a clean human-readable gender label (`"Male"`, `"Female"`, or `"Unisex"`).
pub fn gender_label(raw: &str) -> &'static str {
    match normalize_gender_code(raw) {
        "M" => "Male",
        "F" => "Female",
        _ => "Unisex",
    }
}

/// Returns `true` when `slot` is a hairstyle, hair color, or facial-hair grooming category.
pub fn is_grooming_slot(slot: &str) -> bool {
    matches!(
        slot.trim().to_ascii_lowercase().as_str(),
        "hair" | "haircolor" | "beard" | "mustache" | "stubble"
    )
}

/// Tests whether an item/outfit gender (`"M"`/`"F"`/`"U"` or legacy `"male"`/`"female"`/`"any"`)
/// matches a UI filter (`"all"`, `"M"`/`"male"`, `"F"`/`"female"`, `"U"`/`"unisex"`/`"any"`,
/// or ped-auto filters `"M+U"`/`"F+U"` which include unisex items for that ped).
pub fn gender_matches(entry_gender: &str, filter: &str) -> bool {
    let f = filter.trim().to_ascii_lowercase();
    if f.is_empty() || f == "all" {
        return true;
    }
    let g = normalize_gender_code(entry_gender);
    match f.as_str() {
        "m" | "male" => g == "M",
        "f" | "female" => g == "F",
        "u" | "unisex" | "any" | "shared" => g == "U",
        "m+u" | "auto_m" => g == "M" || g == "U",
        "f+u" | "auto_f" => g == "F" || g == "U",
        _ => true,
    }
}

/// Returns wardrobe items filtered by gender (`"all"`, `"M"`, `"F"`, `"U"`, `"M+U"`, `"F+U"`)
/// and optional `grooming_only` flag (`hair`/`beard`/`mustache`/`stubble`).
pub fn wardrobe_items_filtered(gender_filter: &str, grooming_only: bool) -> Vec<WardrobeItemEntry> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard
        .wardrobe_items
        .iter()
        .filter(|it| {
            (!grooming_only || it.grooming) && gender_matches(&it.gender, gender_filter)
        })
        .cloned()
        .collect()
}

/// Returns all loaded inventory consumable / buff / tool / valuable items from external `names.json` (`"items"`).
pub fn inventory_items() -> Vec<InventoryItemEntry> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.items.clone()
}

/// Returns inventory items filtered by category (case-insensitive; `"all"` or `""` returns every item).
pub fn inventory_items_by_category(category: &str) -> Vec<InventoryItemEntry> {
    let cat = category.trim();
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    if cat.is_empty() || cat.eq_ignore_ascii_case("all") {
        return guard.items.clone();
    }
    guard
        .items
        .iter()
        .filter(|it| it.category.eq_ignore_ascii_case(cat))
        .cloned()
        .collect()
}

/// Looks up an inventory item entry by its 32-bit `item_hash`.
pub fn lookup_inventory_item(item_hash: u32) -> Option<InventoryItemEntry> {
    if item_hash == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    let &idx = guard.items_by_hash.get(&item_hash)?;
    guard.items.get(idx).cloned()
}

/// Returns the number of loaded inventory item entries from external `names.json` (`"items"`).
pub fn inventory_item_count() -> usize {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.items.len()
}

/// Returns all loaded world atlas / secret location entries from external `names.json` (`"locations"`).
pub fn locations() -> Vec<LocationEntry> {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.locations.clone()
}

/// Returns world atlas locations filtered by category (case-insensitive; `"all"` or `""` returns every location).
pub fn locations_by_category(category: &str) -> Vec<LocationEntry> {
    let cat = category.trim();
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    if cat.is_empty() || cat.eq_ignore_ascii_case("all") {
        return guard.locations.clone();
    }
    guard
        .locations
        .iter()
        .filter(|loc| loc.category.eq_ignore_ascii_case(cat))
        .cloned()
        .collect()
}

/// Returns the number of loaded world atlas location entries from external `names.json` (`"locations"`).
pub fn location_count() -> usize {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.locations.len()
}

/// Humanizes a raw vehicle mod slot/item identifier (e.g. `slotid_vmod_front_bumper`,
/// `vehiclemod_spoiler_gt_02`) into clean Title Case with automotive acronyms preserved.
/// Already-humanized labels (e.g. `"Widebody Street Kit"`) pass through verbatim.
pub fn humanize_mod_token(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    let has_raw_prefix = lower.starts_with("slotid_vmod_")
        || lower.starts_with("slotid_")
        || lower.starts_with("vehiclemod_")
        || lower.starts_with("vehmod_")
        || lower.starts_with("vmod_")
        || lower.starts_with("cmn_");
    if !has_raw_prefix && (trimmed.contains(' ') || !trimmed.contains('_')) {
        return trimmed.to_owned();
    }
    let stripped = lower
        .strip_prefix("slotid_vmod_")
        .or_else(|| lower.strip_prefix("slotid_"))
        .or_else(|| lower.strip_prefix("vehiclemod_"))
        .or_else(|| lower.strip_prefix("vehmod_"))
        .or_else(|| lower.strip_prefix("vmod_"))
        .or_else(|| lower.strip_prefix("cmn_"))
        .unwrap_or(&lower);
    let mut parts: Vec<String> = Vec::new();
    for tok in stripped.split('_').filter(|s| !s.is_empty()) {
        let formatted = match tok {
            "gt" | "gtr" | "rs" | "ss" | "st" | "led" | "hid" | "uv" | "v6" | "v8" | "v10"
            | "v12" | "awd" | "rwd" | "fwd" | "4wd" | "abs" | "nos" | "rpm" | "gps" | "suv"
            | "atv" | "hud" | "lsc" | "oem" | "hd" | "xl" | "xxl" | "2d" | "3d" | "4x4"
            | "vfx" => tok.to_ascii_uppercase(),
            "bumf" => "Front Bumper".to_owned(),
            "bumr" | "bumr2" => "Rear Bumper".to_owned(),
            "stwheel" => "Steering Wheel".to_owned(),
            "lplate" => "License Plate".to_owned(),
            "pframe" => "Plate Frame".to_owned(),
            "brakedisc" => "Brake Disc".to_owned(),
            "histr" => "High-Street".to_owned(),
            "hrmu" => "Hot Rod Muscle".to_owned(),
            "offr" => "Off-Road".to_owned(),
            "allbk" => "Bike".to_owned(),
            "chopbk" => "Chopper".to_owned(),
            "scootbk" => "Scooter".to_owned(),
            "offrbk" => "Dirt Bike".to_owned(),
            "sprtbk" => "Sportbike".to_owned(),
            "wheeliebar" => "Wheelie Bar".to_owned(),
            "dmg" => "Damaged".to_owned(),
            _ if tok.bytes().all(|b| b.is_ascii_digit()) => {
                let no_zero = tok.trim_start_matches('0');
                if no_zero.is_empty() {
                    "0".to_owned()
                } else {
                    no_zero.to_owned()
                }
            }
            _ => {
                let mut chars = tok.chars();
                match chars.next() {
                    Some(first) => {
                        let mut w = String::with_capacity(tok.len());
                        w.extend(first.to_uppercase());
                        w.push_str(chars.as_str());
                        w
                    }
                    None => continue,
                }
            }
        };
        parts.push(formatted);
    }
    if parts.is_empty() {
        trimmed.to_owned()
    } else {
        parts.join(" ")
    }
}

/// Looks up a human-readable vehicle mod / composite preset item label by its 32-bit item hash
/// from external `names.json` (`"vehicle_mod_items"`), humanizing any raw token if needed.
pub fn lookup_mod_item(hash32: u32) -> Option<String> {
    if hash32 == 0 {
        return None;
    }
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard
        .vehicle_mod_items
        .get(&hash32)
        .map(|s| humanize_mod_token(s))
        .filter(|s| !s.is_empty())
}

/// Looks up a human-readable vehicle mod category / slot label by its 32-bit category hash
/// (`slotid_vmod_*`) from external `names.json` (`"vehicle_mod_items"`).
pub fn lookup_mod_slot(cat_hash32: u32) -> Option<String> {
    lookup_mod_item(cat_hash32)
}

/// Returns the number of loaded vehicle mod item name entries from external `names.json`
/// (`"vehicle_mod_items"`).
pub fn mod_item_count() -> usize {
    let guard = global_table().read().unwrap_or_else(|e| e.into_inner());
    guard.vehicle_mod_items.len()
}

/// Returns `true` when `name` is an unhelpful generic placeholder (such as `"Player"`,
/// `"Ped"`, `"NPC"`, `"Civilian"`, `"Unknown"`, or a raw hex identifier) rather than
/// a meaningful character or creature name.
pub fn is_generic_ped_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return true;
    }
    if looks_like_bare_hex(trimmed) {
        return true;
    }

    // Strip inline formatting codes (`~x~`, `~s~`, etc.) and bracketed tags (`[Loaded]`, `[Law]`, `[0x12345678]`).
    let mut cleaned = String::with_capacity(trimmed.len());
    let mut depth = 0u32;
    let mut in_tilde = false;
    for ch in trimmed.chars() {
        match ch {
            '~' if depth == 0 => in_tilde = !in_tilde,
            '[' if !in_tilde => depth = depth.saturating_add(1),
            ']' if !in_tilde => depth = depth.saturating_sub(1),
            _ if depth == 0 && !in_tilde => cleaned.push(ch),
            _ => {}
        }
    }

    let cleaned = cleaned.trim();
    if cleaned.is_empty() || !cleaned.chars().any(char::is_alphabetic) {
        return true;
    }

    // Strip trailing `#123` or bare numeric suffixes (e.g. `"Ped #001"` -> `"ped"`).
    let core = strip_trailing_index(cleaned).trim();
    if core.is_empty() || looks_like_bare_hex(core) {
        return true;
    }

    let lower = core.to_ascii_lowercase();
    if lower.starts_with("player_")
        || lower.starts_with("player-")
        || lower.starts_with("ped_")
        || lower.starts_with("npc_")
    {
        return true;
    }
    matches!(
        lower.as_str(),
        "player"
            | "player ped"
            | "player character"
            | "player model"
            | "player skin"
            | "local player"
            | "main player"
            | "story player"
            | "default player"
            | "mp player"
            | "freemode player"
            | "online player"
            | "single player"
            | "network player"
            | "ai player"
            | "npc player"
            | "ped player"
            | "protagonist"
            | "hero"
            | "avatar"
            | "ped"
            | "ped model"
            | "pedestrian"
            | "human ped"
            | "generic ped"
            | "ambient ped"
            | "unnamed ped"
            | "default ped"
            | "story ped"
            | "npc"
            | "ambient npc"
            | "metro npc"
            | "civilian"
            | "metro civilian"
            | "civ"
            | "citizen"
            | "bystander"
            | "crowd"
            | "ambient"
            | "animal"
            | "wildlife"
            | "wildlife / animal"
            | "creature"
            | "character"
            | "char"
            | "human"
            | "person"
            | "actor"
            | "model"
            | "skin"
            | "body"
            | "base"
            | "default"
            | "unknown"
            | "unnamed"
            | "generic"
            | "placeholder"
            | "none"
            | "null"
            | "nil"
            | "na"
            | "n/a"
            | "test"
            | "dummy"
            | "temp"
            | "male"
            | "female"
            | "man"
            | "woman"
            | "guy"
            | "girl"
            | "boy"
            | "lady"
            | "gentleman"
            | "stranger"
            | "enemy"
            | "hostile"
            | "ally"
            | "friend"
            | "companion"
            | "guard"
            | "cop"
            | "police"
            | "officer"
            | "law"
            | "law officer"
            | "missing"
            | "invalid"
            | "error"
            | "undefined"
            | "unassigned"
            | "unlabeled"
            | "tbd"
            | "wip"
    )
}

/// Formats a deterministic, non-`"Player"` fallback label for an unnamed ped model hash.
/// Shows clean human numbering (`"Civilian #N"`, `"Officer #N"`, `"Wildlife #N"`) by default,
/// appending `[0xXXXXXXXX]` only when `developer_mode` is enabled.
pub fn format_unnamed_ped_fallback(
    category: PedCatalogCategory,
    is_law: bool,
    _is_loaded: bool,
    hash64: u64,
) -> String {
    let cls = if is_law {
        "Officer"
    } else {
        match category {
            PedCatalogCategory::Animal => "Wildlife",
            PedCatalogCategory::Player => "Lead Character",
            PedCatalogCategory::Npc => "Civilian",
        }
    };
    let hi = (hash64 >> 32) as u32;
    if crate::config::developer_mode() {
        format!("{cls} [0x{hi:08X}]")
    } else {
        let num = (hi % 999) + 1;
        format!("{cls} #{num}")
    }
}

/// Cleans a ped display label for player-facing menus: rewrites raw `[0xXXXXXXXX]` fallback
/// suffixes into clean `#N` numbering when `developer_mode` is OFF, and preserves hex IDs
/// when `developer_mode` is ON.
pub fn format_ped_display_name(raw_name: &str, hash64: u64, developer_mode: bool) -> String {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return format_unnamed_ped_fallback(PedCatalogCategory::Npc, false, false, hash64);
    }
    if let Some(bracket) = trimmed.find(" [0x")
        && trimmed.ends_with(']')
    {
        let prefix = trimmed[..bracket].trim();
        let clean_cls = match prefix {
            "Loaded NPC" | "NPC Ped" => "Civilian",
            "Law Officer" => "Officer",
            other => other,
        };
        if developer_mode {
            return format!("{clean_cls}{}", &trimmed[bracket..]);
        }
        let hi = (hash64 >> 32) as u32;
        let num = (hi % 999) + 1;
        return format!("{clean_cls} #{num}");
    }
    trimmed.to_owned()
}

/// Splits a dual-protagonist `"Female Outfit / Male Outfit #N"` label by active protagonist
/// gender (`"F"` picks left half, `"M"` picks right half) while preserving internal phrases
/// (`"Naked / Base Body"`, `"Medical / Underwear"`) and trailing `#N` variant numbers.
pub fn format_outfit_for_gender(raw: &str, active_gender: &str) -> String {
    let trimmed = raw.trim();
    let g = normalize_gender_code(active_gender);
    if g == "U" || !trimmed.contains(" / ") {
        return trimmed.to_owned();
    }
    // Extract optional trailing " #<digits>" suffix so both halves inherit it cleanly.
    let (body, suffix) = if let Some(pos) = trimmed.rfind(" #") {
        let tail = &trimmed[pos + 2..];
        if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
            (&trimmed[..pos], &trimmed[pos..])
        } else {
            (trimmed, "")
        }
    } else {
        (trimmed, "")
    };

    // Find the primary split " / " that is NOT part of "Naked / Base Body" or "Medical / Underwear".
    let mut split_at: Option<usize> = None;
    let mut scan = 0usize;
    while let Some(rel) = body[scan..].find(" / ") {
        let idx = scan + rel;
        let before = &body[..idx];
        let after = &body[idx + 3..];
        let is_internal = (before.ends_with("Naked") && after.starts_with("Base Body"))
            || (before.ends_with("Medical") && after.starts_with("Underwear"));
        if !is_internal {
            split_at = Some(idx);
            break;
        }
        scan = idx + 3;
    }

    let Some(idx) = split_at else {
        return trimmed.to_owned();
    };
    let chosen = if g == "F" {
        body[..idx].trim()
    } else {
        body[idx + 3..].trim()
    };
    if chosen.is_empty() {
        return trimmed.to_owned();
    }
    // Strip redundant single-word protagonist parenthetical at end (e.g. "(NameA)"), keeping
    // descriptive multi-word parentheticals like "(No Clothes)" or "(Shoes Only)".
    let cleaned = if chosen.ends_with(')') {
        if let Some(lp) = chosen.rfind(" (") {
            let inside = &chosen[lp + 2..chosen.len() - 1];
            let is_single_name = !inside.is_empty()
                && !inside.contains(' ')
                && inside.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && inside.chars().all(|c| c.is_ascii_alphabetic() || c == '-' || c == '\'');
            if is_single_name && !matches!(inside, "Alt" | "Clean" | "Dirty" | "Casual" | "Formal" | "Default") {
                chosen[..lp].trim()
            } else {
                chosen
            }
        } else {
            chosen
        }
    } else {
        chosen
    };
    format!("{cleaned}{suffix}")
}

/// Classifies an animal model/name into one of 5 clickable species folders.
pub fn classify_animal_species(model: &str, name: &str) -> &'static str {
    let m = model.trim().to_ascii_lowercase();
    if m.starts_with("crm_") {
        return "Mammals";
    }
    if m.starts_with("crb_") {
        return "Birds";
    }
    if m.starts_with("crf_") {
        return "Fish & Marine";
    }
    if m.starts_with("crr_") {
        return "Reptiles";
    }
    if m.starts_with("cra_") || m.starts_with("crc_") || m.starts_with("cri_") {
        return "Amphibians & Crabs";
    }
    let n = name.to_ascii_lowercase();
    if [
        "bird", "eagle", "hawk", "owl", "crow", "raven", "pigeon", "gull", "seagull", "pelican",
        "duck", "chicken", "hen", "rooster", "turkey", "parrot", "macaw", "cockatoo", "jay",
        "woodpecker", "ibis", "heron", "egret", "flamingo", "stork", "cormorant", "anhinga",
        "finch", "cardinal", "mockingbird", "sanderling", "frigatebird", "dodo", "vulture",
        "falcon", "osprey", "swan", "goose", "spoonbill",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Birds";
    }
    if [
        "shark", "fish", "bass", "snapper", "grouper", "tuna", "marlin", "swordfish", "eel",
        "ray", "stingray", "tarpon", "snook", "jack", "porgy", "barracuda", "mackerel",
        "dolphin", "whale", "orca", "manatee", "mermaid", "jellyfish", "octopus", "squid",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Fish & Marine";
    }
    if [
        "alligator", "gator", "crocodile", "caiman", "snake", "python", "viper", "rattlesnake",
        "cottonmouth", "iguana", "lizard", "gecko", "turtle", "tortoise",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Reptiles";
    }
    if ["frog", "bullfrog", "toad", "crab", "lobster", "shrimp", "fly", "spider", "insect"]
        .iter()
        .any(|k| n.contains(k))
    {
        return "Amphibians & Crabs";
    }
    "Mammals"
}

/// Returns `true` for non-player animal attack hashes or vehicle-mounted turrets that should
/// stay out of standard player weapon folders.
pub fn is_non_player_weapon_name(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    if n.is_empty() {
        return false;
    }
    [
        " bite",
        " maul",
        " kick",
        " antler",
        " venom",
        "animal attack",
        "cougar attack",
        "tank cannon",
        "turret",
        "water cannon",
        "manure spray",
    ]
    .iter()
    .any(|k| n.contains(k))
        || matches!(n.as_str(), "missile" | "missiles" | "rockets")
}

/// Returns `true` for sports balls, minigame throwables, and novelty toys that belong in
/// `"Props & Toys"` rather than combat `"Heavy & Throwables"` folders (`GH #126`).
pub fn is_prop_or_toy_weapon_name(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    if n.is_empty()
        || n.contains("bat")
        || n.contains("club")
        || n.contains("racket")
        || n.contains("cue")
    {
        return false;
    }
    [
        "football",
        "basketball",
        "volleyball",
        "soccer",
        "rugby",
        "beach ball",
        "baseball",
        "softball",
        "tennis ball",
        "golf ball",
        "frisbee",
        "disc",
        "easter egg",
        "snowball",
        "water balloon",
        "toy",
    ]
    .iter()
    .any(|k| n.contains(k))
}

/// Maps a weapon entry (using its catalog category + display name) into one of the player
/// folders (`"Pistols"`, `"SMGs"`, `"Rifles & Snipers"`, `"Shotguns"`, `"Heavy & Throwables"`,
/// `"Melee"`, `"Props & Toys"`) or `"Vehicle & Special"` for animal/turret hashes.
pub fn classify_weapon_folder(category: &str, name: &str) -> &'static str {
    if is_non_player_weapon_name(name) {
        return "Vehicle & Special";
    }
    if is_prop_or_toy_weapon_name(name) {
        return "Props & Toys";
    }
    let c = category.trim().to_ascii_lowercase();
    if c.contains("prop") || c.contains("toy") {
        return "Props & Toys";
    }
    if c.contains("pistol") || c.contains("handgun") || c.contains("revolver") {
        return "Pistols";
    }
    if c.contains("smg") || c.contains("submachine") {
        return "SMGs";
    }
    if c.contains("shotgun") {
        return "Shotguns";
    }
    if c.contains("rifle") || c.contains("sniper") || c.contains("carbine") || c.contains("lmg") || c.contains("mg") {
        return "Rifles & Snipers";
    }
    if c.contains("heavy") || c.contains("launcher") || c.contains("throw") || c.contains("explosive") || c.contains("grenade") {
        return "Heavy & Throwables";
    }
    if c.contains("melee") || c.contains("blade") || c.contains("knife") || c.contains("unarmed") || c.contains("tool") {
        return "Melee";
    }
    let n = name.to_ascii_lowercase();
    if [
        "knife", "bat", "baton", "hammer", "wrench", "crowbar", "machete", "cleaver", "golf club",
        "pool cue", "shovel", "spade", "mallet", "pipe", "knuckles", "switchblade", "unarmed",
        "racket", "fishing rod", "detector", "flashlight", "binoculars", "camera",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Melee";
    }
    if [
        "grenade", "molotov", "sticky", "mine", "gas can", "launcher", "rpg", "glr", "boomer",
        "thrown", "spray",
    ]
    .iter()
    .any(|k| n.contains(k))
    {
        return "Heavy & Throwables";
    }
    if ["shotgun", "comshot", "dsg"].iter().any(|k| n.contains(k)) {
        return "Shotguns";
    }
    if ["smg", "pd-90", "vf5", "sm-69", "sms-01", "submachine"].iter().any(|k| n.contains(k)) {
        return "SMGs";
    }
    if ["pistol", ".38", ".357", "k17", "es9", "es18", "shocker", "revolver"].iter().any(|k| n.contains(k)) {
        return "Pistols";
    }
    "Rifles & Snipers"
}

/// Infers a ped's catalog category from its model identifier or display name using
/// generic naming heuristics (`player_` -> `Player`, `a_c_` / animal terms -> `Animal`,
/// otherwise `Npc`).
pub fn infer_ped_category(model_or_name: &str) -> PedCatalogCategory {
    let lower = model_or_name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return PedCatalogCategory::Npc;
    }
    if lower.starts_with("player_")
        || lower == "player"
        || lower.contains("protagonist")
        || lower.starts_with("mp_m_freemode")
        || lower.starts_with("mp_f_freemode")
    {
        return PedCatalogCategory::Player;
    }
    if lower.starts_with("a_c_") {
        return PedCatalogCategory::Animal;
    }

    // Whole-token animal keyword check avoids false positives (e.g. "pirate" != "rat").
    for tok in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        if tok.is_empty() {
            continue;
        }
        if is_animal_token(tok) {
            return PedCatalogCategory::Animal;
        }
    }
    PedCatalogCategory::Npc
}

fn is_animal_token(tok: &str) -> bool {
    const EXACT_ANIMALS: &[&str] = &[
        "animal",
        "animals",
        "wildlife",
        "creature",
        "dog",
        "dogs",
        "puppy",
        "hound",
        "terrier",
        "shepherd",
        "retriever",
        "spaniel",
        "poodle",
        "pinscher",
        "doberman",
        "rottweiler",
        "husky",
        "chihuahua",
        "pug",
        "bulldog",
        "pitbull",
        "dachshund",
        "beagle",
        "boxer",
        "collie",
        "corgi",
        "maltese",
        "dalmatian",
        "cat",
        "cats",
        "kitten",
        "panther",
        "cougar",
        "puma",
        "bobcat",
        "lynx",
        "lion",
        "tiger",
        "jaguar",
        "leopard",
        "wolf",
        "coyote",
        "fox",
        "bear",
        "deer",
        "buck",
        "doe",
        "elk",
        "moose",
        "boar",
        "pig",
        "hog",
        "cow",
        "bull",
        "calf",
        "horse",
        "pony",
        "donkey",
        "mule",
        "goat",
        "sheep",
        "ram",
        "lamb",
        "rabbit",
        "hare",
        "squirrel",
        "raccoon",
        "opossum",
        "possum",
        "skunk",
        "otter",
        "beaver",
        "badger",
        "armadillo",
        "bat",
        "rat",
        "mouse",
        "monkey",
        "chimp",
        "gorilla",
        "ape",
        "bird",
        "birds",
        "eagle",
        "hawk",
        "falcon",
        "osprey",
        "owl",
        "vulture",
        "crow",
        "raven",
        "pigeon",
        "dove",
        "seagull",
        "gull",
        "pelican",
        "heron",
        "egret",
        "crane",
        "stork",
        "ibis",
        "flamingo",
        "duck",
        "goose",
        "swan",
        "chicken",
        "hen",
        "rooster",
        "turkey",
        "parrot",
        "macaw",
        "toucan",
        "woodpecker",
        "oriole",
        "cardinal",
        "sparrow",
        "robin",
        "jay",
        "finch",
        "swallow",
        "cormorant",
        "anhinga",
        "spoonbill",
        "sandpiper",
        "sanderling",
        "killdeer",
        "plover",
        "tern",
        "alligator",
        "gator",
        "crocodile",
        "croc",
        "caiman",
        "snake",
        "python",
        "boa",
        "viper",
        "cobra",
        "rattlesnake",
        "cottonmouth",
        "lizard",
        "iguana",
        "gecko",
        "monitor",
        "anole",
        "skink",
        "turtle",
        "tortoise",
        "terrapin",
        "frog",
        "toad",
        "salamander",
        "newt",
        "fish",
        "shark",
        "whale",
        "orca",
        "dolphin",
        "porpoise",
        "manatee",
        "seal",
        "walrus",
        "stingray",
        "manta",
        "ray",
        "barracuda",
        "tarpon",
        "marlin",
        "sailfish",
        "tuna",
        "snapper",
        "grouper",
        "bass",
        "trout",
        "salmon",
        "catfish",
        "gar",
        "snook",
        "cobia",
        "mackerel",
        "mullet",
        "perch",
        "pike",
        "pickerel",
        "pickeral",
        "eel",
        "crab",
        "lobster",
        "shrimp",
        "crawfish",
        "octopus",
        "squid",
        "jellyfish",
        "starfish",
        "clam",
        "oyster",
        "insect",
        "spider",
        "beetle",
        "butterfly",
        "moth",
        "dragonfly",
        "bee",
        "wasp",
    ];
    if EXACT_ANIMALS.contains(&tok) {
        return true;
    }
    const COMPOUND_SUFFIXES: &[&str] = &[
        "fish",
        "bird",
        "shark",
        "snake",
        "whale",
        "hound",
        "terrier",
        "shepherd",
        "retriever",
        "spaniel",
        "poodle",
        "pinscher",
        "gator",
        "alligator",
        "crocodile",
        "turtle",
        "lizard",
        "iguana",
        "frog",
        "toad",
        "crab",
        "duck",
        "goose",
        "gull",
        "hawk",
        "eagle",
        "owl",
        "heron",
        "egret",
        "crane",
        "deer",
        "rabbit",
        "squirrel",
        "panther",
        "dolphin",
        "stingray",
    ];
    tok.len() >= 6 && COMPOUND_SUFFIXES.iter().any(|suf| tok.ends_with(suf))
}

fn looks_like_bare_hex(s: &str) -> bool {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    (s.len() == 8 || s.len() == 16) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn strip_trailing_index(s: &str) -> &str {
    let mut cur = s.trim_end();
    loop {
        if let Some(idx) = cur.rfind('#') {
            let after = cur[idx + 1..].trim();
            if !after.is_empty() && after.bytes().all(|b| b.is_ascii_digit()) {
                cur = cur[..idx].trim_end();
                continue;
            }
        }
        if let Some(idx) = cur.rfind(char::is_whitespace) {
            let after = cur[idx..].trim();
            if !after.is_empty() && after.bytes().all(|b| b.is_ascii_digit()) {
                cur = cur[..idx].trim_end();
                continue;
            }
        }
        break;
    }
    cur
}

// ---------------------------------------------------------------------------
// Section decoders (supports both map `{ "0xHASH": ... }` and array `[...]`)
// ---------------------------------------------------------------------------

fn parse_hex_u64(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let hex = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u64::from_str_radix(hex, 16).ok().filter(|&v| v != 0)
}

fn parse_hex_u32(raw: &str) -> Option<u32> {
    let v = parse_hex_u64(raw)?;
    u32::try_from(v).ok().filter(|&x| x != 0)
}

fn parse_peds_section(val: JsonValue, out: &mut HashMap<u64, PedNameEntry>) {
    match val {
        JsonValue::Object(entries) => {
            for (key, entry_val) in entries {
                let Some(hash) = parse_hex_u64(&key) else {
                    continue;
                };
                if let Some(entry) = decode_ped_entry(entry_val) {
                    out.insert(hash, entry);
                }
            }
        }
        JsonValue::Array(items) => {
            for item in items {
                let JsonValue::Object(fields) = item else {
                    continue;
                };
                let mut hash = None;
                let mut model = String::new();
                let mut name = String::new();
                let mut cat_str: Option<String> = None;
                for (k, v) in fields {
                    match k.as_str() {
                        "hash64" | "hash" => {
                            if let JsonValue::String(s) = v {
                                hash = parse_hex_u64(&s);
                            }
                        }
                        "model" => {
                            if let JsonValue::String(s) = v {
                                model = s;
                            }
                        }
                        "name" | "display_name" => {
                            if let JsonValue::String(s) = v {
                                name = s;
                            }
                        }
                        "category" => {
                            if let JsonValue::String(s) = v {
                                cat_str = Some(s);
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(h) = hash
                    && let Some(entry) = build_ped_entry(model, name, cat_str)
                {
                    out.insert(h, entry);
                }
            }
        }
        _ => {}
    }
}

fn decode_ped_entry(val: JsonValue) -> Option<PedNameEntry> {
    match val {
        JsonValue::String(s) => {
            let t = s.trim().to_owned();
            if t.is_empty() {
                return None;
            }
            let cat = infer_ped_category(&t);
            Some(PedNameEntry {
                model: String::new(),
                name: t,
                category: cat,
            })
        }
        JsonValue::Object(fields) => {
            let mut model = String::new();
            let mut name = String::new();
            let mut cat_str: Option<String> = None;
            for (k, v) in fields {
                match k.as_str() {
                    "model" => {
                        if let JsonValue::String(s) = v {
                            model = s;
                        }
                    }
                    "name" | "display_name" => {
                        if let JsonValue::String(s) = v {
                            name = s;
                        }
                    }
                    "category" => {
                        if let JsonValue::String(s) = v {
                            cat_str = Some(s);
                        }
                    }
                    _ => {}
                }
            }
            build_ped_entry(model, name, cat_str)
        }
        _ => None,
    }
}

fn build_ped_entry(
    model: String,
    name: String,
    cat_str: Option<String>,
) -> Option<PedNameEntry> {
    let model = model.trim().to_owned();
    let mut name = name.trim().to_owned();
    if name.is_empty() {
        if model.is_empty() {
            return None;
        }
        name = model.clone();
    }
    let category = match cat_str {
        Some(c) if !c.trim().is_empty() => PedCatalogCategory::parse(&c),
        _ => {
            let probe = if !model.is_empty() { &model } else { &name };
            let c = infer_ped_category(probe);
            if c == PedCatalogCategory::Npc && !model.is_empty() && name != model {
                infer_ped_category(&name)
            } else {
                c
            }
        }
    };
    Some(PedNameEntry {
        model,
        name,
        category,
    })
}

fn parse_u64_name_section(val: JsonValue, out: &mut HashMap<u64, String>) {
    match val {
        JsonValue::Object(entries) => {
            for (key, entry_val) in entries {
                let Some(hash) = parse_hex_u64(&key) else {
                    continue;
                };
                if let Some(name) = extract_display_string(entry_val) {
                    out.insert(hash, name);
                }
            }
        }
        JsonValue::Array(items) => {
            for item in items {
                let JsonValue::Object(fields) = item else {
                    continue;
                };
                let mut hash = None;
                let mut name = None;
                for (k, v) in fields {
                    match k.as_str() {
                        "hash64" | "hash" => {
                            if let JsonValue::String(s) = v {
                                hash = parse_hex_u64(&s);
                            }
                        }
                        "name" | "display_name" => {
                            if let JsonValue::String(s) = v {
                                let t = s.trim().to_owned();
                                if !t.is_empty() {
                                    name = Some(t);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if let (Some(h), Some(n)) = (hash, name) {
                    out.insert(h, n);
                }
            }
        }
        _ => {}
    }
}

fn parse_u32_name_section(val: JsonValue, out: &mut HashMap<u32, String>) {
    match val {
        JsonValue::Object(entries) => {
            for (key, entry_val) in entries {
                let Some(hash) = parse_hex_u32(&key) else {
                    continue;
                };
                if let Some(name) = extract_display_string(entry_val) {
                    out.insert(hash, name);
                }
            }
        }
        JsonValue::Array(items) => {
            for item in items {
                let JsonValue::Object(fields) = item else {
                    continue;
                };
                let mut hash = None;
                let mut name = None;
                for (k, v) in fields {
                    match k.as_str() {
                        "hash32" | "handle" | "hash" => {
                            if let JsonValue::String(s) = v {
                                hash = parse_hex_u32(&s);
                            }
                        }
                        "name" | "display_name" => {
                            if let JsonValue::String(s) = v {
                                let t = s.trim().to_owned();
                                if !t.is_empty() {
                                    name = Some(t);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if let (Some(h), Some(n)) = (hash, name) {
                    out.insert(h, n);
                }
            }
        }
        _ => {}
    }
}

fn extract_display_string(val: JsonValue) -> Option<String> {
    match val {
        JsonValue::String(s) => {
            let t = s.trim().to_owned();
            (!t.is_empty()).then_some(t)
        }
        JsonValue::Object(fields) => {
            let mut fallback = None;
            for (k, v) in fields {
                if let JsonValue::String(s) = v {
                    let t = s.trim().to_owned();
                    if t.is_empty() {
                        continue;
                    }
                    if k == "name" || k == "display_name" {
                        return Some(t);
                    }
                    if k == "model" && fallback.is_none() {
                        fallback = Some(t);
                    }
                }
            }
            fallback
        }
        _ => None,
    }
}

fn parse_animations_section(val: JsonValue, out: &mut Vec<AnimCatalogEntry>) {
    let JsonValue::Array(items) = val else {
        return;
    };
    out.reserve(items.len());
    for item in items {
        let JsonValue::Object(fields) = item else {
            continue;
        };
        let mut category = String::new();
        let mut name = String::new();
        let mut dict_hash = 0u32;
        let mut clip_hash = 0u32;
        let mut looped = false;
        let mut upper_body = false;

        for (k, v) in fields {
            match k.as_str() {
                "category" => {
                    if let JsonValue::String(s) = v {
                        category = s.trim().to_owned();
                    }
                }
                "name" | "display_name" => {
                    if let JsonValue::String(s) = v {
                        name = s.trim().to_owned();
                    }
                }
                "dict_hash" | "dict_hash32" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        dict_hash = h;
                    }
                }
                "clip_hash" | "clip_hash32" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        clip_hash = h;
                    }
                }
                "looped" | "loop" => {
                    if let JsonValue::Bool(b) = v {
                        looped = b;
                    }
                }
                "upper_body" => {
                    if let JsonValue::Bool(b) = v {
                        upper_body = b;
                    }
                }
                _ => {}
            }
        }
        if dict_hash == 0 || clip_hash == 0 || name.is_empty() {
            continue;
        }
        if category.is_empty() {
            category = "General".to_owned();
        }
        out.push(AnimCatalogEntry {
            category,
            name,
            dict_hash,
            clip_hash,
            looped,
            upper_body,
        });
    }
}

fn parse_outfits_section(val: JsonValue, out: &mut HashMap<u32, OutfitNameEntry>) {
    match val {
        JsonValue::Object(entries) => {
            for (key, entry_val) in entries {
                let Some(hash) = parse_hex_u32(&key) else {
                    continue;
                };
                match entry_val {
                    JsonValue::String(s) => {
                        let t = s.trim().to_owned();
                        if !t.is_empty() {
                            out.insert(
                                hash,
                                OutfitNameEntry {
                                    name: t,
                                    gender: "U".to_owned(),
                                },
                            );
                        }
                    }
                    JsonValue::Object(fields) => {
                        let mut name = String::new();
                        let mut gender = "U".to_owned();
                        for (k, v) in fields {
                            if let JsonValue::String(s) = v {
                                match k.as_str() {
                                    "name" | "display_name" => name = s.trim().to_owned(),
                                    "gender" => gender = normalize_gender_code(&s).to_owned(),
                                    _ => {}
                                }
                            }
                        }
                        if !name.is_empty() {
                            out.insert(hash, OutfitNameEntry { name, gender });
                        }
                    }
                    _ => {}
                }
            }
        }
        JsonValue::Array(items) => {
            for item in items {
                let JsonValue::Object(fields) = item else {
                    continue;
                };
                let mut hash = None;
                let mut name = String::new();
                let mut gender = "U".to_owned();
                for (k, v) in fields {
                    if let JsonValue::String(s) = v {
                        match k.as_str() {
                            "hash32" | "handle" | "hash" => hash = parse_hex_u32(&s),
                            "name" | "display_name" => name = s.trim().to_owned(),
                            "gender" => gender = normalize_gender_code(&s).to_owned(),
                            _ => {}
                        }
                    }
                }
                if let Some(h) = hash
                    && !name.is_empty()
                {
                    out.insert(h, OutfitNameEntry { name, gender });
                }
            }
        }
        _ => {}
    }
}

fn parse_wardrobe_items_section(
    val: JsonValue,
    out: &mut Vec<WardrobeItemEntry>,
    by_hash: &mut HashMap<u32, usize>,
    var_overrides: &mut HashMap<u32, u32>,
) {
    let JsonValue::Array(items) = val else {
        return;
    };
    out.reserve(items.len());
    by_hash.reserve(items.len());
    for item in items {
        let JsonValue::Object(fields) = item else {
            continue;
        };
        let mut slot = String::new();
        let mut name = String::new();
        let mut item_hash = 0u32;
        let mut cat_hash = 0u32;
        let mut var_hash = 0u32;
        let mut gender = String::new();
        let mut grooming_explicit: Option<bool> = None;

        for (k, v) in fields {
            match k.as_str() {
                "slot" | "category" => {
                    if let JsonValue::String(s) = v {
                        slot = s.trim().to_owned();
                    }
                }
                "name" | "display_name" => {
                    if let JsonValue::String(s) = v {
                        name = s.trim().to_owned();
                    }
                }
                "item_hash" | "hash32" | "hash" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        item_hash = h;
                    }
                }
                "cat_hash" | "category_hash" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        cat_hash = h;
                    }
                }
                "var_hash" | "var" | "variation_hash" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        var_hash = h;
                    }
                }
                "gender" => {
                    if let JsonValue::String(s) = v {
                        gender = normalize_gender_code(&s).to_owned();
                    }
                }
                "grooming" => {
                    if let JsonValue::Bool(b) = v {
                        grooming_explicit = Some(b);
                    }
                }
                _ => {}
            }
        }
        if item_hash == 0 || name.is_empty() {
            continue;
        }
        if var_hash != 0 {
            var_overrides.entry(item_hash).or_insert(var_hash);
        }
        if slot.is_empty() {
            slot = "misc".to_owned();
        }
        if gender.is_empty() {
            gender = "U".to_owned();
        }
        let grooming = grooming_explicit.unwrap_or_else(|| is_grooming_slot(&slot));
        let idx = out.len();
        out.push(WardrobeItemEntry {
            slot,
            name,
            item_hash,
            cat_hash,
            gender,
            grooming,
        });
        by_hash.entry(item_hash).or_insert(idx);
    }
}

fn parse_u32_json(val: &JsonValue) -> Option<u32> {
    match val {
        JsonValue::Number(n) if n.is_finite() && *n >= 0.0 => Some(n.round() as u32),
        JsonValue::String(s) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

fn parse_inventory_items_section(
    val: JsonValue,
    out: &mut Vec<InventoryItemEntry>,
    by_hash: &mut HashMap<u32, usize>,
) {
    let JsonValue::Array(items) = val else {
        return;
    };
    out.reserve(items.len());
    by_hash.reserve(items.len());
    for item in items {
        let JsonValue::Object(fields) = item else {
            continue;
        };
        let mut category = String::new();
        let mut name = String::new();
        let mut desc = String::new();
        let mut item_hash = 0u32;
        let mut default_qty = 1u32;

        for (k, v) in fields {
            match k.as_str() {
                "category" | "group" => {
                    if let JsonValue::String(s) = v {
                        category = s.trim().to_owned();
                    }
                }
                "name" | "display_name" => {
                    if let JsonValue::String(s) = v {
                        name = s.trim().to_owned();
                    }
                }
                "desc" | "description" => {
                    if let JsonValue::String(s) = v {
                        desc = s.trim().to_owned();
                    }
                }
                "hash" | "item_hash" | "hash32" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        item_hash = h;
                    }
                }
                "default_qty" | "qty" | "quantity" => {
                    if let Some(q) = parse_u32_json(&v) {
                        default_qty = q.max(1);
                    }
                }
                _ => {}
            }
        }
        if item_hash == 0 || name.is_empty() {
            continue;
        }
        if category.is_empty() {
            category = "General".to_owned();
        }
        if by_hash.contains_key(&item_hash) {
            continue;
        }
        let idx = out.len();
        out.push(InventoryItemEntry {
            category,
            name,
            desc,
            item_hash,
            default_qty,
        });
        by_hash.insert(item_hash, idx);
    }
}

fn parse_locations_section(val: JsonValue, out: &mut Vec<LocationEntry>) {
    let JsonValue::Array(items) = val else {
        return;
    };
    out.reserve(items.len());
    for item in items {
        let JsonValue::Object(fields) = item else {
            continue;
        };
        let mut category = String::new();
        let mut name = String::new();
        let mut desc = String::new();
        let mut x: Option<f32> = None;
        let mut y: Option<f32> = None;
        let mut z: Option<f32> = None;

        for (k, v) in fields {
            match k.as_str() {
                "category" | "group" => {
                    if let JsonValue::String(s) = v {
                        category = s.trim().to_owned();
                    }
                }
                "name" | "display_name" | "title" => {
                    if let JsonValue::String(s) = v {
                        name = s.trim().to_owned();
                    }
                }
                "desc" | "description" => {
                    if let JsonValue::String(s) = v {
                        desc = s.trim().to_owned();
                    }
                }
                "x" => x = parse_f32_json(&v),
                "y" => y = parse_f32_json(&v),
                "z" => z = parse_f32_json(&v),
                _ => {}
            }
        }
        let (Some(x), Some(y), Some(z)) = (x, y, z) else {
            continue;
        };
        if name.is_empty() || (x == 0.0 && y == 0.0 && z == 0.0) {
            continue;
        }
        if category.is_empty() {
            category = "Landmarks".to_owned();
        }
        out.push(LocationEntry {
            category,
            name,
            x,
            y,
            z,
            desc,
        });
    }
}

fn parse_missions_section(val: JsonValue, out: &mut Vec<MissionCatalogEntry>) {
    let JsonValue::Array(items) = val else {
        return;
    };
    out.reserve(items.len());
    for item in items {
        let JsonValue::Object(fields) = item else {
            continue;
        };
        let mut chapter = String::new();
        let mut name = String::new();
        let mut description = String::new();
        let mut script_hash = 0u32;

        for (k, v) in fields {
            match k.as_str() {
                "chapter" | "category" => {
                    if let JsonValue::String(s) = v {
                        chapter = s.trim().to_owned();
                    }
                }
                "name" | "title" | "display_name" => {
                    if let JsonValue::String(s) = v {
                        name = s.trim().to_owned();
                    }
                }
                "description" | "desc" => {
                    if let JsonValue::String(s) = v {
                        description = s.trim().to_owned();
                    }
                }
                "script_hash" | "script_hash32" | "hash32" | "hash" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        script_hash = h;
                    }
                }
                _ => {}
            }
        }
        if script_hash == 0 || name.is_empty() {
            continue;
        }
        if chapter.is_empty() {
            chapter = "Story".to_owned();
        }
        out.push(MissionCatalogEntry {
            chapter,
            name,
            description,
            script_hash,
        });
    }
}

fn parse_stats_section(val: JsonValue, out: &mut HashMap<u32, (String, String)>) {
    let normalize_cat = |raw: &str| -> String {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fitness" | "body" | "nutrition" | "workout" => "fitness".to_owned(),
            "relationship" | "bond" | "trust" | "romance" => "relationship".to_owned(),
            "criminal" | "profile" | "reputation" | "crime" => "criminal".to_owned(),
            "combat" | "weapon" | "weapons" | "shooting" => "combat".to_owned(),
            "vehicle" | "vehicles" | "driving" | "racing" => "vehicle".to_owned(),
            "world" | "explore" | "exploration" | "activity" => "world".to_owned(),
            _ => "other".to_owned(),
        }
    };
    match val {
        JsonValue::Object(entries) => {
            for (key, entry_val) in entries {
                let Some(hash) = parse_hex_u32(&key) else {
                    continue;
                };
                match entry_val {
                    JsonValue::String(s) => {
                        let nm = s.trim().to_owned();
                        if !nm.is_empty() {
                            out.insert(hash, (nm, "other".to_owned()));
                        }
                    }
                    JsonValue::Object(fields) => {
                        let mut name = String::new();
                        let mut category = "other".to_owned();
                        for (k, v) in fields {
                            if let JsonValue::String(s) = v {
                                match k.as_str() {
                                    "name" | "display_name" => name = s.trim().to_owned(),
                                    "category" | "group" => category = normalize_cat(&s),
                                    _ => {}
                                }
                            }
                        }
                        if !name.is_empty() {
                            out.insert(hash, (name, category));
                        }
                    }
                    _ => {}
                }
            }
        }
        JsonValue::Array(items) => {
            for item in items {
                let JsonValue::Object(fields) = item else {
                    continue;
                };
                let mut hash = None;
                let mut name = String::new();
                let mut category = "other".to_owned();
                for (k, v) in fields {
                    if let JsonValue::String(s) = v {
                        match k.as_str() {
                            "hash32" | "hash" | "stat_hash" => hash = parse_hex_u32(&s),
                            "name" | "display_name" => name = s.trim().to_owned(),
                            "category" | "group" => category = normalize_cat(&s),
                            _ => {}
                        }
                    }
                }
                if let Some(h) = hash
                    && !name.is_empty()
                {
                    out.insert(h, (name, category));
                }
            }
        }
        _ => {}
    }
}

fn parse_f32_json(val: &JsonValue) -> Option<f32> {
    match val {
        JsonValue::Number(n) if n.is_finite() => {
            let f = *n as f32;
            f.is_finite().then_some(f)
        }
        JsonValue::String(s) => {
            let f = s.trim().parse::<f32>().ok()?;
            f.is_finite().then_some(f)
        }
        _ => None,
    }
}

fn parse_body_morphs_section(val: JsonValue, out: &mut Vec<BodyMorphEntry>) {
    let JsonValue::Array(items) = val else {
        return;
    };
    out.reserve(items.len());
    for item in items {
        let JsonValue::Object(fields) = item else {
            continue;
        };
        let mut region = String::new();
        let mut name = String::new();
        let mut expr_hash = 0u32;
        let mut min = -1.0f32;
        let mut max = 1.5f32;

        for (k, v) in fields {
            match k.as_str() {
                "region" | "group" | "category" => {
                    if let JsonValue::String(s) = v {
                        region = s.trim().to_owned();
                    }
                }
                "name" | "display_name" => {
                    if let JsonValue::String(s) = v {
                        name = s.trim().to_owned();
                    }
                }
                "expr_hash" | "hash32" | "hash" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        expr_hash = h;
                    }
                }
                "min" | "min_val" | "recommended_slider_min" => {
                    if let Some(f) = parse_f32_json(&v) {
                        min = f;
                    }
                }
                "max" | "max_val" | "recommended_slider_max" => {
                    if let Some(f) = parse_f32_json(&v) {
                        max = f;
                    }
                }
                _ => {}
            }
        }
        if expr_hash == 0 || name.is_empty() {
            continue;
        }
        if region.is_empty() {
            region = "Body".to_owned();
        }
        if min > max {
            std::mem::swap(&mut min, &mut max);
        } else if (max - min).abs() < f32::EPSILON {
            min = -1.0;
            max = 1.5;
        }
        out.push(BodyMorphEntry {
            region,
            name,
            expr_hash,
            min,
            max,
        });
    }
}

fn parse_tattoos_section(
    val: JsonValue,
    out: &mut Vec<TattooEntry>,
    by_hash: &mut HashMap<u32, usize>,
    cat_hashes: &mut Vec<u32>,
) {
    let JsonValue::Array(items) = val else {
        return;
    };
    out.reserve(items.len());
    by_hash.reserve(items.len());
    for item in items {
        let JsonValue::Object(fields) = item else {
            continue;
        };
        let mut zone = String::new();
        let mut slot = String::new();
        let mut name = String::new();
        let mut item_hash = 0u32;
        let mut cat_hash = 0u32;
        let mut gender = String::new();

        for (k, v) in fields {
            match k.as_str() {
                "zone" | "region" | "body_zone" => {
                    if let JsonValue::String(s) = v {
                        zone = s.trim().to_owned();
                    }
                }
                "slot" | "slot_raw" | "category" => {
                    if let JsonValue::String(s) = v {
                        slot = s.trim().to_owned();
                    }
                }
                "name" | "display_name" => {
                    if let JsonValue::String(s) = v {
                        name = s.trim().to_owned();
                    }
                }
                "item_hash" | "hash32" | "hash" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        item_hash = h;
                    }
                }
                "cat_hash" | "category_hash" | "slot_hash" => {
                    if let JsonValue::String(s) = v
                        && let Some(h) = parse_hex_u32(&s)
                    {
                        cat_hash = h;
                    }
                }
                "gender" => {
                    if let JsonValue::String(s) = v {
                        gender = match s.trim().to_ascii_lowercase().as_str() {
                            "male" | "m" => "male".to_owned(),
                            "female" | "f" => "female".to_owned(),
                            _ => "any".to_owned(),
                        };
                    }
                }
                _ => {}
            }
        }
        if item_hash == 0 || name.is_empty() {
            continue;
        }
        if zone.is_empty() {
            zone = "Other".to_owned();
        }
        if slot.is_empty() {
            slot = zone.to_ascii_lowercase();
        }
        if gender.is_empty() {
            gender = "any".to_owned();
        }
        if cat_hash != 0 {
            cat_hashes.push(cat_hash);
        }
        let idx = out.len();
        out.push(TattooEntry {
            zone,
            slot,
            name,
            item_hash,
            cat_hash,
            gender,
        });
        by_hash.entry(item_hash).or_insert(idx);
    }
    cat_hashes.sort_unstable();
    cat_hashes.dedup();
}

// ---------------------------------------------------------------------------
// Minimal std-only recursive-descent JSON parser (UTF-8 + \uXXXX safe)
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

struct JsonParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> JsonParser<'a> {
    const MAX_DEPTH: usize = 32;

    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn parse(&mut self) -> Option<JsonValue> {
        self.skip_ws();
        let val = self.parse_value()?;
        self.skip_ws();
        (self.pos == self.bytes.len()).then_some(val)
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Option<JsonValue> {
        self.skip_ws();
        match self.peek()? {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonValue::String),
            b't' => self.consume_lit(b"true").then_some(JsonValue::Bool(true)),
            b'f' => self.consume_lit(b"false").then_some(JsonValue::Bool(false)),
            b'n' => self.consume_lit(b"null").then_some(JsonValue::Null),
            b'-' | b'0'..=b'9' => self.parse_number().map(JsonValue::Number),
            _ => None,
        }
    }

    fn consume_lit(&mut self, lit: &[u8]) -> bool {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }

    fn parse_number(&mut self) -> Option<f64> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == digits_start {
            self.pos = start;
            return None;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let frac_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == frac_start {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exp_start {
                return None;
            }
        }
        self.src[start..self.pos].parse::<f64>().ok()
    }

    fn parse_object(&mut self) -> Option<JsonValue> {
        if self.depth >= Self::MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Some(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return None;
            }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek()? {
                b',' => {
                    self.pos += 1;
                }
                b'}' => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Some(JsonValue::Object(entries));
                }
                _ => return None,
            }
        }
    }

    fn parse_array(&mut self) -> Option<JsonValue> {
        if self.depth >= Self::MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Some(JsonValue::Array(items));
        }
        loop {
            let val = self.parse_value()?;
            items.push(val);
            self.skip_ws();
            match self.peek()? {
                b',' => {
                    self.pos += 1;
                }
                b']' => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Some(JsonValue::Array(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        let mut seg_start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            match b {
                b'"' => {
                    out.push_str(&self.src[seg_start..self.pos]);
                    self.pos += 1;
                    return Some(out);
                }
                b'\\' => {
                    out.push_str(&self.src[seg_start..self.pos]);
                    self.pos += 1;
                    let esc = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                // High surrogate: require matching \uXXXX low surrogate.
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return None;
                                }
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return None;
                                }
                                let cp = 0x10000
                                    + (((u32::from(code) - 0xD800) << 10)
                                        | (u32::from(low) - 0xDC00));
                                out.push(char::from_u32(cp)?);
                            } else {
                                out.push(char::from_u32(u32::from(code))?);
                            }
                        }
                        _ => return None,
                    }
                    seg_start = self.pos;
                }
                0x00..=0x1F => return None,
                _ => {
                    self.pos += 1;
                }
            }
        }
        None
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        let slice = self.src.get(self.pos..self.pos + 4)?;
        if !slice.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        self.pos += 4;
        u16::from_str_radix(slice, 16).ok()
    }
}

#[cfg(test)]
static NAMES_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
thread_local! {
    static HOLDS_NAMES_TEST_LOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) struct NamesTestGuard(Option<std::sync::MutexGuard<'static, ()>>);

#[cfg(test)]
impl Drop for NamesTestGuard {
    fn drop(&mut self) {
        if self.0.is_some() {
            HOLDS_NAMES_TEST_LOCK.with(|c| c.set(false));
        }
    }
}

#[cfg(test)]
fn acquire_names_lock_if_not_held() -> NamesTestGuard {
    if HOLDS_NAMES_TEST_LOCK.with(|c| c.get()) {
        NamesTestGuard(None)
    } else {
        let g = NAMES_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        HOLDS_NAMES_TEST_LOCK.with(|c| c.set(true));
        NamesTestGuard(Some(g))
    }
}

/// Serializes unit tests that reload the process-global `NAME_TABLE` (including indirect
/// `KARMAState::new()` calls on other test threads) so parallel `cargo test` never races.
#[cfg(test)]
pub(crate) fn test_lock() -> NamesTestGuard {
    acquire_names_lock_if_not_held()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn global_lock() -> NamesTestGuard {
        test_lock()
    }

    #[test]
    fn category_parse_and_label() {
        assert_eq!(PedCatalogCategory::parse("player"), PedCatalogCategory::Player);
        assert_eq!(PedCatalogCategory::parse("PROTAGONIST"), PedCatalogCategory::Player);
        assert_eq!(PedCatalogCategory::parse("animal"), PedCatalogCategory::Animal);
        assert_eq!(PedCatalogCategory::parse("wildlife"), PedCatalogCategory::Animal);
        assert_eq!(PedCatalogCategory::parse("npc"), PedCatalogCategory::Npc);
        assert_eq!(PedCatalogCategory::parse("other"), PedCatalogCategory::Npc);
        assert_eq!(PedCatalogCategory::Player.label(), "Player");
        assert_eq!(PedCatalogCategory::Npc.label(), "NPC");
        assert_eq!(PedCatalogCategory::Animal.label(), "Animal");
    }

    #[test]
    fn infer_category_heuristics() {
        assert_eq!(infer_ped_category("player_zero"), PedCatalogCategory::Player);
        assert_eq!(infer_ped_category("a_c_wolf_01"), PedCatalogCategory::Animal);
        assert_eq!(infer_ped_category("German Shepherd"), PedCatalogCategory::Animal);
        assert_eq!(infer_ped_category("Atlantic Sailfish"), PedCatalogCategory::Animal);
        assert_eq!(infer_ped_category("Patrol Officer"), PedCatalogCategory::Npc);
        // Must NOT trigger false positives on substrings like "rat" in "pirate" or "cat" in "caterer".
        assert_eq!(infer_ped_category("Pirate Captain"), PedCatalogCategory::Npc);
        assert_eq!(infer_ped_category("Event Caterer"), PedCatalogCategory::Npc);
    }

    #[test]
    fn generic_ped_name_filter() {
        for generic in [
            "",
            "   ",
            "Player",
            "Player [Loaded]",
            "PED",
            "NPC",
            "Civilian",
            "Animal",
            "Character",
            "Human",
            "Default",
            "Unknown",
            "Ped #042 [0x12345678]",
            "Metro NPC #03 [Loaded]",
            "Wildlife / Animal #09",
            "0xDEADBEEF",
            "0123456789abcdef",
        ] {
            assert!(
                is_generic_ped_name(generic),
                "expected {generic:?} to be treated as generic"
            );
        }

        for real in [
            "Alex",
            "M\u{00E9}ndez",
            "German Shepherd",
            "Harbor Captain",
            "Street Musician",
            "Red Fox",
        ] {
            assert!(
                !is_generic_ped_name(real),
                "expected {real:?} to be kept as a real name"
            );
        }
    }

    #[test]
    fn parse_map_schema_with_unicode_and_zero_filtering() {
        let json = "\u{FEFF}{\n\
            \"schema_version\": 1,\n\
            \"notes\": \"template \\\"quoted\\\" text\",\n\
            \"peds\": {\n\
                \"0x0\": { \"model\": \"zero\", \"name\": \"Ignored\", \"category\": \"npc\" },\n\
                \"0x1111222233334444\": { \"model\": \"player_alpha\", \"name\": \"Alpha\", \"category\": \"player\" },\n\
                \"0x2222333344445555\": { \"model\": \"a_c_wolf_01\", \"name\": \"Gray Wolf\", \"category\": \"animal\" },\n\
                \"3333444455556666\": { \"model\": \"npc_chef_01\", \"name\": \"M\\u00e9ndez\" }\n\
            },\n\
            \"vehicles\": {\n\
                \"0x0\": \"Ignored\",\n\
                \"0xaaaa0000bbbb0001\": \"\\u00dcber Touring\"\n\
            },\n\
            \"weapons\": {\n\
                \"0x0\": \"Ignored\",\n\
                \"0x12345678\": \"Compact Carbine\"\n\
            },\n\
            \"outfits\": {\n\
                \"0x0\": \"Ignored\",\n\
                \"0x87654321\": \"Beach Casual\"\n\
            }\n\
        }";

        let tbl = NameTable::parse_json(json);
        assert_eq!(tbl.peds.len(), 3);
        assert_eq!(tbl.vehicles.len(), 1);
        assert_eq!(tbl.weapons.len(), 1);
        assert_eq!(tbl.outfits.len(), 1);

        let p1 = tbl.peds.get(&0x1111_2222_3333_4444).expect("p1");
        assert_eq!(p1.model, "player_alpha");
        assert_eq!(p1.name, "Alpha");
        assert_eq!(p1.category, PedCatalogCategory::Player);

        let p2 = tbl.peds.get(&0x2222_3333_4444_5555).expect("p2");
        assert_eq!(p2.category, PedCatalogCategory::Animal);

        let p3 = tbl.peds.get(&0x3333_4444_5555_6666).expect("p3");
        assert_eq!(p3.name, "M\u{00E9}ndez");
        assert_eq!(p3.category, PedCatalogCategory::Npc);

        assert_eq!(
            tbl.vehicles.get(&0xAAAA_0000_BBBB_0001).map(String::as_str),
            Some("\u{00DC}ber Touring")
        );
        assert_eq!(
            tbl.weapons.get(&0x1234_5678).map(String::as_str),
            Some("Compact Carbine")
        );
        assert_eq!(
            tbl.outfits.get(&0x8765_4321).map(|e| e.name.as_str()),
            Some("Beach Casual")
        );
    }

    #[test]
    fn global_reload_and_lookup_roundtrip() {
        let _lock = global_lock();
        let dir = std::env::temp_dir().join(format!(
            "karma_names_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 1,
            "peds": {
                "0x00000000000000a1": { "model": "a_c_fox_01", "name": "Red Fox", "category": "animal" }
            },
            "vehicles": {
                "0x00000000000000b2": "Sport Coupe"
            },
            "weapons": {
                "0x000000c3": "Service Pistol"
            },
            "outfits": {
                "0x000000d4": "Evening Suit"
            }
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write names.json");

        let count = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(count, 4);
        assert_eq!(stats(), (1, 1, 1, 1));
        assert_eq!(
            lookup_ped(0xA1),
            Some(PedNameEntry {
                model: "a_c_fox_01".into(),
                name: "Red Fox".into(),
                category: PedCatalogCategory::Animal,
            })
        );
        assert_eq!(lookup_vehicle(0xB2).as_deref(), Some("Sport Coupe"));
        assert_eq!(lookup_weapon(0xC3).as_deref(), Some("Service Pistol"));
        assert_eq!(lookup_outfit(0xD4).as_deref(), Some("Evening Suit"));
        assert_eq!(lookup_ped(0), None);
        assert_eq!(lookup_vehicle(0), None);
        assert_eq!(lookup_weapon(0), None);
        assert_eq!(lookup_outfit(0), None);
    }

    #[test]
    fn malformed_json_fails_gracefully() {
        let tbl = NameTable::parse_json("{ not valid json");
        assert_eq!(tbl.total(), 0);
        let deep = "[".repeat(64) + &"]".repeat(64);
        assert_eq!(NameTable::parse_json(&deep).total(), 0);
    }

    #[test]
    fn animations_and_wardrobe_items_roundtrip_and_zero_filter() {
        let _lock = global_lock();
        let dir = std::env::temp_dir().join(format!(
            "karma_names_ext_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 2,
            "animations": [
                { "category": "Dances", "name": "Ignored Zero", "dict_hash": "0x0", "clip_hash": "0x1", "looped": true, "upper_body": false },
                { "category": "Dances", "name": "Club Groove", "dict_hash": "0x11223344", "clip_hash": "0x55667788", "looped": true, "upper_body": false },
                { "category": "Gestures", "name": "Friendly Wave", "dict_hash32": "0x99aabbcc", "clip_hash32": "0xddeeff01", "loop": false, "upper_body": true }
            ],
            "wardrobe_items": [
                { "slot": "hair", "name": "Ignored Zero", "item_hash": "0x0", "cat_hash": "0x0", "gender": "any" },
                { "slot": "hair", "name": "Short Fade #01", "item_hash": "0x1234abcd", "cat_hash": "0x11112222", "gender": "male" },
                { "slot": "shirts", "name": "Floral Resort Shirt #01", "item_hash": "0x5678ef01", "cat_hash": "0x33334444", "gender": "any" }
            ]
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write names.json");

        let count = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(count, 4);
        assert_eq!(extended_stats(), (2, 2));

        let anims = animations();
        assert_eq!(anims.len(), 2);
        assert_eq!(anims[0].name, "Club Groove");
        assert_eq!(anims[0].dict_hash, 0x1122_3344);
        assert_eq!(anims[0].clip_hash, 0x5566_7788);
        assert!(anims[0].looped);
        assert!(!anims[0].upper_body);
        assert_eq!(anims[1].name, "Friendly Wave");
        assert!(!anims[1].looped);
        assert!(anims[1].upper_body);

        let items = wardrobe_items();
        assert_eq!(items.len(), 2);
        assert_eq!(
            lookup_wardrobe_item(0x1234_ABCD),
            Some(WardrobeItemEntry {
                slot: "hair".into(),
                name: "Short Fade #01".into(),
                item_hash: 0x1234_ABCD,
                cat_hash: 0x1111_2222,
                gender: "M".into(),
                grooming: true,
            })
        );
        assert_eq!(lookup_wardrobe_item(0), None);
        assert_eq!(lookup_wardrobe_item(0xDEAD_BEEF), None);
    }

    #[test]
    fn missions_section_roundtrip_and_zero_filter() {
        let _lock = global_lock();
        let dir = std::env::temp_dir().join(format!(
            "karma_names_missions_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 3,
            "missions": [
                { "chapter": "Chapter 1", "name": "Ignored Zero", "description": "Skip me", "script_hash": "0x0" },
                { "chapter": "Chapter 1", "name": "Opening Run", "description": "Introductory objective.", "script_hash": "0x11223344" },
                { "chapter": "Chapter 2", "title": "Harbor Heist", "desc": "Cross-dock extraction.", "script_hash32": "0x55667788" }
            ]
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write names.json");

        let count = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(count, 2);
        assert_eq!(mission_count(), 2);

        let list = missions();
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0],
            MissionCatalogEntry {
                chapter: "Chapter 1".into(),
                name: "Opening Run".into(),
                description: "Introductory objective.".into(),
                script_hash: 0x1122_3344,
            }
        );
        assert_eq!(
            list[1],
            MissionCatalogEntry {
                chapter: "Chapter 2".into(),
                name: "Harbor Heist".into(),
                description: "Cross-dock extraction.".into(),
                script_hash: 0x5566_7788,
            }
        );
    }

    #[test]
    fn stats_section_roundtrip_and_zero_filter() {
        let _lock = global_lock();
        let dir = std::env::temp_dir().join(format!(
            "karma_names_stats_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 3,
            "stats": {
                "0x0": { "name": "Ignored Zero", "category": "fitness" },
                "0x11223344": { "name": "Cardio Level", "category": "fitness" },
                "0x55667788": { "name": "Partner Trust", "category": "relationship" },
                "0x99aabbcc": { "name": "Street Notoriety", "category": "criminal" },
                "0xddeeff01": "Total Distance Driven"
            }
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write names.json");

        let count = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(count, 4);
        assert_eq!(stat_count(), 4);
        assert_eq!(
            lookup_stat(0x1122_3344),
            Some(("Cardio Level".into(), "fitness".into()))
        );
        assert_eq!(
            lookup_stat(0x5566_7788),
            Some(("Partner Trust".into(), "relationship".into()))
        );
        assert_eq!(
            lookup_stat(0x99AA_BBCC),
            Some(("Street Notoriety".into(), "criminal".into()))
        );
        assert_eq!(
            lookup_stat(0xDDEE_FF01),
            Some(("Total Distance Driven".into(), "other".into()))
        );
        assert_eq!(lookup_stat(0), None);
    }

    #[test]
    fn body_morphs_and_tattoos_schema_v4_roundtrip_and_zero_filter() {
        let _lock = global_lock();
        let dir = std::env::temp_dir().join(format!(
            "karma_names_v4_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 4,
            "body_morphs": [
                { "region": "Weight", "name": "Ignored Zero", "expr_hash": "0x0", "min": -1.0, "max": 1.5 },
                { "region": "Body Shape", "name": "Torso Build", "expr_hash": "0x11223344", "min": -1.0, "max": 1.5 },
                { "region": "Muscle", "name": "Upper Arms Muscle", "expr_hash": "0x55667788", "min": -0.5, "max": 1.5 }
            ],
            "tattoos": [
                { "zone": "Back", "slot": "back_full", "name": "Ignored Zero", "item_hash": "0x0", "cat_hash": "0x1", "gender": "any" },
                { "zone": "Back", "slot": "back_full", "name": "Compass Rose #01", "item_hash": "0x10101010", "cat_hash": "0x0000bbbb", "gender": "any" },
                { "zone": "Left Arm", "slot": "arm_upper_left", "name": "Anchor Motif #01", "item_hash": "0x20202020", "cat_hash": "0x0000aaaa", "gender": "male" },
                { "zone": "Back", "slot": "back_full", "name": "Palm Silhouette #02", "item_hash": "0x30303030", "cat_hash": "0x0000bbbb", "gender": "female" }
            ]
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write names.json");

        let count = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(count, 5);
        assert_eq!(wave6_stats(), (2, 3));

        let morphs = body_morphs();
        assert_eq!(morphs.len(), 2);
        assert_eq!(
            morphs[0],
            BodyMorphEntry {
                region: "Body Shape".into(),
                name: "Torso Build".into(),
                expr_hash: 0x1122_3344,
                min: -1.0,
                max: 1.5,
            }
        );
        assert_eq!(morphs[1].region, "Muscle");
        assert_eq!(morphs[1].expr_hash, 0x5566_7788);
        assert!((morphs[1].min - (-0.5)).abs() < 1e-6);
        assert!((morphs[1].max - 1.5).abs() < 1e-6);

        let tat_list = tattoos();
        assert_eq!(tat_list.len(), 3);
        assert_eq!(
            lookup_tattoo(0x2020_2020),
            Some(TattooEntry {
                zone: "Left Arm".into(),
                slot: "arm_upper_left".into(),
                name: "Anchor Motif #01".into(),
                item_hash: 0x2020_2020,
                cat_hash: 0x0000_AAAA,
                gender: "male".into(),
            })
        );
        assert_eq!(lookup_tattoo(0), None);
        assert_eq!(lookup_tattoo(0xDEAD_BEEF), None);

        // Deduplicated and sorted tattoo category hashes for 1-click removal.
        assert_eq!(tattoo_category_hashes(), vec![0x0000_AAAA, 0x0000_BBBB]);
    }

    #[test]
    fn schema_v5_gender_grooming_outfits_and_inventory_items_roundtrip() {
        let _lock = global_lock();
        let dir = std::env::temp_dir().join(format!(
            "karma_names_v5_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 5,
            "outfits": {
                "0x0": { "name": "Ignored Zero", "gender": "M" },
                "0x11111111": { "name": "Tactical Gear", "gender": "M" },
                "0x22222222": { "name": "Evening Dress", "gender": "F" },
                "0x33333333": "Legacy Plain Outfit"
            },
            "wardrobe_items": [
                { "slot": "hair", "name": "Classic Fade", "item_hash": "0xaaaa0001", "cat_hash": "0x10000001", "gender": "M", "grooming": true },
                { "slot": "shades", "name": "Aviator Shades", "item_hash": "0xaaaa0002", "cat_hash": "0x10000002", "gender": "F", "grooming": false },
                { "slot": "bags", "name": "Utility Pack", "item_hash": "0xaaaa0003", "cat_hash": "0x10000003", "var_hash": "0x55667788", "gender": "U" }
            ],
            "items": [
                { "category": "Medical & Buffs", "name": "Ignored Zero", "desc": "Skip", "hash": "0x0", "default_qty": 1 },
                { "category": "Medical & Buffs", "name": "Field Medkit", "desc": "Restores health.", "hash": "0xbbbb0001", "default_qty": 10 },
                { "category": "Tools & Gear", "name": "Signal Jammer", "desc": "Blocks trackers.", "hash": "0xbbbb0002", "default_qty": 1 }
            ]
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write names.json");

        let count = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(count, 8);
        assert_eq!(inventory_item_count(), 2);

        // Outfits: both v5 object and v1-v4 legacy string work seamlessly!
        assert_eq!(lookup_outfit(0x1111_1111).as_deref(), Some("Tactical Gear"));
        assert_eq!(lookup_outfit_gender(0x1111_1111).as_deref(), Some("M"));
        assert_eq!(lookup_outfit_gender(0x2222_2222).as_deref(), Some("F"));
        assert_eq!(lookup_outfit(0x3333_3333).as_deref(), Some("Legacy Plain Outfit"));
        assert_eq!(lookup_outfit_gender(0x3333_3333).as_deref(), Some("U"));
        assert_eq!(
            lookup_outfit_entry(0x2222_2222),
            Some(OutfitNameEntry {
                name: "Evening Dress".into(),
                gender: "F".into(),
            })
        );

        // Wardrobe gender & grooming filters:
        assert_eq!(wardrobe_items_filtered("M", false).len(), 1);
        assert_eq!(wardrobe_items_filtered("M+U", false).len(), 2);
        assert_eq!(wardrobe_items_filtered("all", true).len(), 1);
        assert_eq!(wardrobe_items_filtered("F", true).len(), 0);
        assert_eq!(gender_label("M"), "Male");
        assert_eq!(gender_label("female"), "Female");
        assert_eq!(gender_label("any"), "Unisex");
        assert_eq!(lookup_wardrobe_item_var_hash(0xAAAA_0003), 0x5566_7788);
        assert_eq!(lookup_wardrobe_item_var_hash(0xAAAA_0002), 0);
        assert_eq!(lookup_wardrobe_item_var_hash(0), 0);

        // Inventory items lookup & category filter:
        let all_inv = inventory_items();
        assert_eq!(all_inv.len(), 2);
        assert_eq!(
            lookup_inventory_item(0xBBBB_0001),
            Some(InventoryItemEntry {
                category: "Medical & Buffs".into(),
                name: "Field Medkit".into(),
                desc: "Restores health.".into(),
                item_hash: 0xBBBB_0001,
                default_qty: 10,
            })
        );
        assert_eq!(inventory_items_by_category("Tools & Gear").len(), 1);
        assert_eq!(inventory_items_by_category("All").len(), 2);
        assert_eq!(lookup_inventory_item(0), None);
    }

    #[test]
    fn schema_v6_locations_atlas_roundtrip_and_zero_filter() {
        let _lock = global_lock();
        let dir = std::env::temp_dir().join(format!(
            "karma_names_v6_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 6,
            "locations": [
                { "category": "Landmarks", "name": "Ignored Origin", "x": 0.0, "y": 0.0, "z": 0.0, "desc": "Template placeholder" },
                { "category": "Gyms", "name": "Downtown Fitness", "x": 125.5, "y": -430.25, "z": 12.0, "desc": "Outdoor training spot." },
                { "category": "Meditation", "name": "Coastal Overlook", "x": -910.0, "y": 240.0, "z": 48.5, "desc": "Scenic ridge vista." }
            ]
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write names.json");

        let count = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(count, 2);
        assert_eq!(location_count(), 2);

        let all = locations();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].category, "Gyms");
        assert_eq!(all[0].name, "Downtown Fitness");
        assert!((all[0].x - 125.5).abs() < 1e-5);
        assert!((all[0].y - (-430.25)).abs() < 1e-5);
        assert!((all[0].z - 12.0).abs() < 1e-5);
        assert_eq!(locations_by_category("meditation").len(), 1);
        assert_eq!(locations_by_category("all").len(), 2);
        assert_eq!(locations_by_category("missing").len(), 0);
    }

    #[test]
    fn generic_ped_name_rejects_formatted_player_variants_and_preserves_descriptive_names() {
        for bad in [
            "Player",
            "player",
            "~r~Player~s~",
            "~s~Player [Loaded]",
            "Player 1",
            "Player #002",
            "Player Ped",
            "Player Character",
            "Player Model",
            "Default Player",
            "Freemode Player",
            "MP Player",
            "player_00",
            "player-default",
            "Pedestrian",
            "Ambient NPC",
            "Unnamed Ped",
        ] {
            assert!(is_generic_ped_name(bad), "expected generic rejection for {bad:?}");
        }
        for good in [
            "Tennis Player",
            "Guitar Player",
            "Basketball Player",
            "Tactical Officer (F)",
            "Patrol Police Officer (F)",
            "Harbor Security Guard (M)",
            "Red Fox",
        ] {
            assert!(!is_generic_ped_name(good), "unexpected generic rejection for {good:?}");
        }
        crate::config::set_developer_mode(false);
        let law_fb = format_unnamed_ped_fallback(PedCatalogCategory::Npc, true, false, 0xABCD_1234_0000_0001);
        assert!(law_fb.starts_with("Officer #") && !law_fb.contains("0x"));
        assert!(!law_fb.to_ascii_lowercase().contains("player"));
        let npc_fb = format_unnamed_ped_fallback(PedCatalogCategory::Npc, false, false, 0x1122_3344_5566_7788);
        assert!(npc_fb.starts_with("Civilian #") && !npc_fb.contains("0x"));
        assert!(!npc_fb.to_ascii_lowercase().contains("player"));
        let anim_fb = format_unnamed_ped_fallback(PedCatalogCategory::Animal, false, true, 0x5566_7788_0000_0000);
        assert!(anim_fb.starts_with("Wildlife #") && !anim_fb.contains("0x"));
        crate::config::set_developer_mode(true);
        assert_eq!(
            format_unnamed_ped_fallback(PedCatalogCategory::Npc, true, false, 0xABCD_1234_0000_0001),
            "Officer [0xABCD1234]"
        );
        crate::config::set_developer_mode(false);
    }

    #[test]
    fn v316_vehicle_mod_items_roundtrip_and_zero_filter() {
        let _lock = global_lock();
        let dir = std::env::temp_dir().join(format!(
            "karma_names_mod_items_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 6,
            "vehicle_mod_items": {
                "0x0": "Ignored Zero Placeholder",
                "0x11223344": "Widebody Street Kit",
                "0x55667788": "Track Aero Package"
            }
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write names.json");

        let count = reload(&dir);
        assert_eq!(count, 2);
        assert_eq!(mod_item_count(), 2);
        assert_eq!(
            lookup_mod_item(0x1122_3344).as_deref(),
            Some("Widebody Street Kit")
        );
        assert_eq!(
            lookup_mod_item(0x5566_7788).as_deref(),
            Some("Track Aero Package")
        );
        assert_eq!(lookup_mod_item(0), None);
        assert_eq!(lookup_mod_item(0xDEAD_BEEF), None);

        // Older names.json without `vehicle_mod_items` must still parse cleanly with 0 mod items.
        let legacy_payload = r#"{
            "schema_version": 6,
            "weapons": { "0xAAAA1111": "Test Sidearm" }
        }"#;
        std::fs::write(dir.join("names.json"), legacy_payload).expect("write legacy names.json");
        let legacy_count = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(legacy_count, 1);
        assert_eq!(mod_item_count(), 0);
        assert_eq!(lookup_mod_item(0x1122_3344), None);
    }

    #[test]
    fn v319_ped_skin_groups_exhaustive_and_hex_hash_lookups() {
        let _lock = global_lock();
        let dir = std::env::temp_dir().join(format!(
            "karma_names_v319_ped_groups_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 6,
            "peds": {
                "0x1000000000000001": { "model": "player_zero", "name": "Lead A", "category": "player" },
                "0x1000000000000002": { "model": "cs_contact_01", "name": "Story Contact", "category": "npc" },
                "0x1000000000000003": { "model": "s_m_y_cop_01", "name": "Patrol Officer (M)", "category": "npc" },
                "0x1000000000000004": { "model": "g_m_y_crew_01", "name": "Street Gang Enforcer (M)", "category": "npc" },
                "0x1000000000000005": { "model": "a_m_m_tourist_01", "name": "Beach Tourist (M)", "category": "npc" },
                "0x1000000000000006": { "model": "a_f_m_mountainbiker_01", "name": "Mountain Biker Sport (F)", "category": "npc" },
                "0x1000000000000007": { "model": "a_c_shepherd", "name": "Shepherd Dog", "category": "animal" },
                "0x1000000000000008": { "model": "", "name": "Mystery Traveler", "category": "npc" }
            },
            "vehicles": {
                "0x2000000000000001": "Test Coupe GT"
            },
            "wardrobe_items": [
                { "slot": "hats", "name": "Sun Cap", "item_hash": "0x33445566", "cat_hash": "0x778899AA", "gender": "U" }
            ]
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write names.json");

        let total = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(total, 10);
        assert_eq!(stats().0, 8);

        // Exhaustive partition: every single ped belongs to exactly one PedSkinGroup (0 dropped!).
        let counts = ped_skin_group_counts();
        let sum: usize = counts.iter().map(|(_, c)| *c).sum();
        assert_eq!(sum, stats().0);
        for (grp, cnt) in counts {
            assert_eq!(cnt, 1, "expected exactly 1 sample in {grp:?}");
        }

        // Mountain Biker must stay FemaleCivilian, NOT misclassified into GangAndHostile!
        let (_, mb) = lookup_ped_by_hex("0x1000000000000006").expect("mountain biker");
        assert_eq!(classify_ped_entry(&mb, false), PedSkinGroup::FemaleCivilian);

        // v4.1.4 (GH #114): Skin Changer ped gender classification (`a_f_m_*` middle-aged female MUST be Female!).
        assert_eq!(
            classify_ped_gender(
                PedCatalogCategory::Npc,
                "a_f_m_aa_corporate_formal_mixed_high_00",
                "Upscale Corporate Formal (F)"
            ),
            PedGender::Female
        );
        assert_eq!(
            classify_ped_gender(
                PedCatalogCategory::Npc,
                "a_m_m_tourist_01",
                "Beach Tourist (M)"
            ),
            PedGender::Male
        );
        assert_eq!(
            classify_ped_gender(PedCatalogCategory::Npc, "m_int_chase_f_00", "Int Chase (F)"),
            PedGender::Female
        );
        assert_eq!(
            classify_ped_gender(PedCatalogCategory::Npc, "m_int_chase_m_00", "Int Chase (M)"),
            PedGender::Male
        );
        assert_eq!(
            classify_ped_gender(PedCatalogCategory::Animal, "a_c_gator_01", "Alligator"),
            PedGender::Unknown
        );

        // Hex parsing & formatting helpers accept 0x, bare hex, and bracketed tags; reject zero.
        assert_eq!(parse_hash64("[0x1000000000000001]"), Some(0x1000_0000_0000_0001));
        assert_eq!(parse_hash64("1000000000000002"), Some(0x1000_0000_0000_0002));
        assert_eq!(parse_hash64("0x0"), None);
        assert_eq!(parse_hash32("[0x33445566]"), Some(0x3344_5566));
        assert_eq!(parse_hash32("0x00000000"), None);
        assert_eq!(format_hash64(0x1000_0000_0000_0001), "0x1000000000000001");
        assert_eq!(format_hash32(0x3344_5566), "0x33445566");

        let (vh, vname) = lookup_vehicle_by_hex("0x2000000000000001").expect("vehicle hex");
        assert_eq!(vh, 0x2000_0000_0000_0001);
        assert_eq!(vname, "Test Coupe GT");

        let (wh, witem) = lookup_wardrobe_item_by_hex("33445566").expect("wardrobe hex");
        assert_eq!(wh, 0x3344_5566);
        assert_eq!(witem.name, "Sun Cap");
    }

    #[test]
    fn v342_names_grandparent_probe_non_wipe_and_counts() {
        let _lock = global_lock();
        let root = std::env::temp_dir().join(format!(
            "karma_names_v342_gp_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let gp_stuff = root.join("karmaStuff");
        let nested_stuff = root.join("bin").join("karmaStuff");
        let empty_dir = root.join("empty_reload").join("sub");
        std::fs::create_dir_all(&gp_stuff).expect("create grandparent karmaStuff");
        std::fs::create_dir_all(&nested_stuff).expect("create nested bin/karmaStuff");
        std::fs::create_dir_all(&empty_dir).expect("create empty dir");
        let payload = r#"{
            "schema_version": 6,
            "peds": {
                "0x1000000000000011": { "model": "a_c_husky", "name": "Husky", "category": "animal" },
                "0x1000000000000012": { "model": "s_m_y_cop_01", "name": "Officer", "category": "npc" }
            },
            "vehicles": {
                "0x2000000000000011": "Dominator"
            }
        }"#;
        std::fs::write(gp_stuff.join("names.json"), payload).expect("write gp names.json");

        // 1. Nested `<runner>/bin/karmaStuff` must discover `<runner>/karmaStuff/names.json` via grandparent probe!
        let loaded = reload(&nested_stuff);
        assert_eq!(loaded, 3);
        assert_eq!(total_count(), 3);
        assert_eq!(ped_count(), 2);

        // 2. Subsequent reload from an empty folder must NEVER wipe the populated NAME_TABLE!
        let preserved = reload(&empty_dir);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(preserved, 3);
        assert_eq!(total_count(), 3);
        assert_eq!(ped_count(), 2);
    }

    #[test]
    fn v345_mod_slot_and_item_humanize_and_stat_categories() {
        let _lock = global_lock();
        assert_eq!(
            humanize_mod_token("slotid_vmod_front_bumper"),
            "Front Bumper"
        );
        assert_eq!(
            humanize_mod_token("vehiclemod_spoiler_gt_02"),
            "Spoiler GT 2"
        );
        assert_eq!(
            humanize_mod_token("vmod_led_v8_exhaust"),
            "LED V8 Exhaust"
        );
        assert_eq!(
            humanize_mod_token("Widebody Street Kit"),
            "Widebody Street Kit"
        );

        let dir = std::env::temp_dir().join(format!(
            "karma_names_v345_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let payload = r#"{
            "schema_version": 6,
            "vehicle_mod_items": {
                "0xAA000001": "slotid_vmod_rear_diffuser",
                "0xAA000002": "vehiclemod_hood_vent_rs_01",
                "0xAA000003": "Carbon Track Wing"
            },
            "stats": {
                "0xBB000001": { "name": "Headshot Accuracy", "category": "combat" },
                "0xBB000002": { "name": "Top Drift Speed", "category": "vehicle" },
                "0xBB000003": { "name": "Districts Visited", "category": "world" },
                "0xBB000004": { "name": "Bench Press Max", "category": "fitness" }
            }
        }"#;
        std::fs::write(dir.join("names.json"), payload).expect("write v345 names.json");

        let total = reload(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(total, 7);
        assert_eq!(
            lookup_mod_slot(0xAA00_0001).as_deref(),
            Some("Rear Diffuser")
        );
        assert_eq!(
            lookup_mod_item(0xAA00_0002).as_deref(),
            Some("Hood Vent RS 1")
        );
        assert_eq!(
            lookup_mod_item(0xAA00_0003).as_deref(),
            Some("Carbon Track Wing")
        );
        assert_eq!(
            lookup_stat(0xBB00_0001),
            Some(("Headshot Accuracy".into(), "combat".into()))
        );
        assert_eq!(
            lookup_stat(0xBB00_0002),
            Some(("Top Drift Speed".into(), "vehicle".into()))
        );
        assert_eq!(
            lookup_stat(0xBB00_0003),
            Some(("Districts Visited".into(), "world".into()))
        );
        assert_eq!(
            lookup_stat(0xBB00_0004),
            Some(("Bench Press Max".into(), "fitness".into()))
        );
    }

    #[test]
    fn v345_wave35_bare_mod_humanize_and_nested_names_discovery() {
        let _lock = global_lock();
        assert_eq!(
            humanize_mod_token("cmn_stwheel_offr_04"),
            "Steering Wheel Off-Road 4"
        );
        assert_eq!(
            humanize_mod_token("lplate_mount01"),
            "License Plate Mount01"
        );
        assert_eq!(
            humanize_mod_token("brakedisc_std_001"),
            "Brake Disc Std 1"
        );
        assert_eq!(
            humanize_mod_token("coupe_bumf_histr_02"),
            "Coupe Front Bumper High-Street 2"
        );
        assert_eq!(
            humanize_mod_token("truck_dmg_bumr_01"),
            "Truck Damaged Rear Bumper 1"
        );

        let root = std::env::temp_dir().join(format!(
            "karma_names_v345_w35_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let sibling_stuff = root.join("karmaStuff");
        let passed_root = root.join("runner");
        std::fs::create_dir_all(&sibling_stuff).expect("create sibling karmaStuff");
        std::fs::create_dir_all(&passed_root).expect("create runner dir");
        let payload = r#"{
            "schema_version": 6,
            "peds": {
                "0x193DE05CAD8D5822": { "model": "css_special_m_00", "name": "Alien — UFO Abduction (M)", "category": "npc" }
            },
            "vehicle_mod_items": {
                "0x00D34C67": "License Plate Mount #1",
                "0xABAFCCFF": "Brake Disc Standard #1"
            }
        }"#;
        std::fs::write(sibling_stuff.join("names.json"), payload).expect("write sibling names.json");

        // Probing from sibling `root/runner` must discover `root/karmaStuff/names.json` via parent/karmaStuff!
        let total = reload(&passed_root);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(total, 3);
        assert_eq!(
            lookup_mod_item(0x00D3_4C67).as_deref(),
            Some("License Plate Mount #1")
        );
        assert_eq!(
            lookup_mod_item(0xABAF_CCFF).as_deref(),
            Some("Brake Disc Standard #1")
        );
        let alien = lookup_ped(0x193D_E05C_AD8D_5822).expect("alien ped");
        assert!(alien.name.to_ascii_lowercase().contains("alien"));
    }

    #[test]
    fn v350_embedded_names_compact_utf8_fallback_and_disk_override() {
        let _lock = global_lock();
        let sample = r#"{"schema_version":6,"vehicles":{"0x2000000000000099":"Test Coupe"}}"#;

        // 1. Cold empty-dir reload activates embedded compact UTF-8 fallback when built with the
        //    embedded catalog (and never embeds catalog data in zero-cheats `coop-standalone`!).
        {
            let mut g = global_table().write().unwrap_or_else(|e| e.into_inner());
            *g = NameTable::default();
            LOADED_FROM_EMBEDDED.store(false, Ordering::Relaxed);
        }
        let empty = std::env::temp_dir().join(format!(
            "karma_names_v350_emb_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&empty).expect("create empty dir");
        let cold_total = reload(&empty);
        if cfg!(feature = "coop-standalone") {
            assert!(!has_embedded_names(), "coop-standalone must not embed trainer names catalog");
            assert!(embedded_names_str().is_none());
            assert!(embedded_names_json().is_none());
            assert_eq!(cold_total, 0);
            assert_eq!(names_source_label(), "none");
        } else if has_embedded_names() {
            let emb = embedded_names_str().expect("embedded UTF-8 JSON");
            assert!(emb.starts_with('{') && emb.ends_with('}'));
            assert!(
                !emb.contains('\n'),
                "embedded names JSON should be compact minified UTF-8"
            );
            assert!(
                cold_total >= 43_752,
                "embedded fallback should populate full catalog (>=43,752 entries), got {cold_total}"
            );
            assert!(ped_count() >= 2_500, "embedded fallback should include ped catalog");
            assert!(loaded_from_embedded());
            assert_eq!(names_source_label(), "<embedded>");
        }

        // 2. Explicit disk `names.json` ALWAYS overrides embedded fallback cleanly!
        let override_dir = empty.join("override");
        std::fs::create_dir_all(&override_dir).expect("create override dir");
        std::fs::write(override_dir.join("names.json"), sample).expect("write disk override");
        let disk_total = reload(&override_dir);
        let _ = std::fs::remove_dir_all(&empty);
        assert_eq!(disk_total, 1);
        assert!(!loaded_from_embedded());
        assert_eq!(names_source_label(), "disk");
        assert_eq!(
            lookup_vehicle(0x2000_0000_0000_0099).as_deref(),
            Some("Test Coupe")
        );
    }

    #[test]
    fn v411_clean_naming_helpers_outfit_split_species_and_weapon_folders() {
        // Dual-protagonist outfit splitting (preserving internal "Naked / Base Body" & "#N")
        let dual = "Tank Top, Shorts & Shoes (ProtagA) / Naked / Base Body (No Clothes) (ProtagB) #1";
        assert_eq!(format_outfit_for_gender(dual, "F"), "Tank Top, Shorts & Shoes #1");
        assert_eq!(format_outfit_for_gender(dual, "M"), "Naked / Base Body (No Clothes) #1");
        assert_eq!(
            format_outfit_for_gender("Bra & Shoes / T-Shirt, Shorts & Shoes #2", "F"),
            "Bra & Shoes #2"
        );
        assert_eq!(
            format_outfit_for_gender("Bra & Shoes / T-Shirt, Shorts & Shoes #2", "M"),
            "T-Shirt, Shorts & Shoes #2"
        );
        assert_eq!(
            format_outfit_for_gender("Tank Top / Medical / Underwear #1", "M"),
            "Medical / Underwear #1"
        );

        // Animal species folder partition
        assert_eq!(classify_animal_species("crm_deer_whitetailed_m_00", "White-Tailed Deer"), "Mammals");
        assert_eq!(classify_animal_species("crb_cockatoo_crestedyellow_m_00", "Yellow-Crested Cockatoo"), "Birds");
        assert_eq!(classify_animal_species("crf_swordfish_atlanticnorth_m_00", "North Atlantic Swordfish"), "Fish & Marine");
        assert_eq!(classify_animal_species("crr_snake_kingflorida_m_00", "Florida Kingsnake"), "Reptiles");
        assert_eq!(classify_animal_species("cra_frog_bullamerican_m_00", "American Bull Frog"), "Amphibians & Crabs");
        assert_eq!(classify_animal_species("crc_crab_stoneflorida_m_00", "Florida Stone Crab"), "Amphibians & Crabs");

        // Non-player weapon filtering & player folder classification
        assert!(is_non_player_weapon_name("Alligator Bite"));
        assert!(is_non_player_weapon_name("Tank Cannon (Standard)"));
        assert!(is_non_player_weapon_name("Missile Turret Jet"));
        assert!(!is_non_player_weapon_name("Assault Rifle"));
        assert_eq!(classify_weapon_folder("", "Alligator Bite"), "Vehicle & Special");
        assert_eq!(classify_weapon_folder("Pistols", "Service Pistol"), "Pistols");
        assert_eq!(classify_weapon_folder("Melee", "Combat Knife"), "Melee");

        // Dynamic ped display name cleaning respects developer_mode
        assert!(!format_ped_display_name("Loaded NPC [0x193DE05C]", 0x193D_E05C_0000_0001, false).contains("0x"));
        assert!(format_ped_display_name("Loaded NPC [0x193DE05C]", 0x193D_E05C_0000_0001, false).starts_with("Civilian #"));
        assert_eq!(
            format_ped_display_name("Loaded NPC [0x193DE05C]", 0x193D_E05C_0000_0001, true),
            "Civilian [0x193DE05C]"
        );
    }
}
