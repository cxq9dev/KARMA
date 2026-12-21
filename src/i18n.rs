//! Zero-dependency external language pack loader (`<karmaStuff>/languages/*.json`).
//!
//! Built-in English (`"en"`) short-circuits on a single relaxed `AtomicBool` load
//! (`0.00 ms` overhead, zero locks, zero heap allocations). Any installed JSON language
//! pack under `<karmaStuff>/languages/*.json` can be switched live without restarting.
//!
//! Expected JSON format:
//! ```json
//! {
//!   "code": "pt-BR",
//!   "name": "Português (BR)",
//!   "strings": {
//!     "Main Menu": "Menu Principal",
//!     "Player Options": "Opções do Jogador"
//!   }
//! }
//! ```

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

/// Lock-free fast-path gate: when `true` (default `"en"`), `tr()` returns `Cow::Borrowed(key)`
/// without acquiring any lock or performing any hash lookup (`0.00 ms`).
static IS_ENGLISH: AtomicBool = AtomicBool::new(true);

/// Lock-free Turkish casing flag (`'i' -> 'İ'`, `'ı' -> 'I'`) for ALL-CAPS headers & banners
/// when a `tr` / `tr-TR` pack is active (`0.00 ms` relaxed atomic check).
static IS_TURKISH: AtomicBool = AtomicBool::new(false);

#[inline]
fn is_turkish_code(code: &str) -> bool {
    let trimmed = code.trim();
    trimmed.eq_ignore_ascii_case("tr")
        || trimmed.len() >= 3
            && trimmed[..2].eq_ignore_ascii_case("tr")
            && (trimmed.as_bytes()[2] == b'-' || trimmed.as_bytes()[2] == b'_')
}

#[inline]
fn is_english_us_code(code: &str) -> bool {
    let trimmed = code.trim();
    trimmed.eq_ignore_ascii_case("en-us") || trimmed.eq_ignore_ascii_case("en_us")
}

#[derive(Clone, Debug)]
struct LanguagePack {
    code: String,
    name: String,
    strings: HashMap<String, String>,
    strings_ci: HashMap<String, String>,
}

#[derive(Debug)]
struct I18nState {
    active_code: String,
    active_idx: Option<usize>,
    packs: Vec<LanguagePack>,
}

impl Default for I18nState {
    fn default() -> Self {
        Self {
            active_code: "en".to_owned(),
            active_idx: None,
            packs: Vec::new(),
        }
    }
}

static STATE: OnceLock<RwLock<I18nState>> = OnceLock::new();

fn state_lock() -> &'static RwLock<I18nState> {
    STATE.get_or_init(|| RwLock::new(I18nState::default()))
}

fn find_pack_index(packs: &[LanguagePack], requested: &str) -> Option<usize> {
    if let Some(idx) = packs.iter().position(|p| p.code.eq_ignore_ascii_case(requested)) {
        return Some(idx);
    }
    if !requested.contains('-') && !requested.contains('_') {
        let mut dash_prefix = String::with_capacity(requested.len() + 1);
        dash_prefix.push_str(requested);
        dash_prefix.push('-');
        let mut under_prefix = String::with_capacity(requested.len() + 1);
        under_prefix.push_str(requested);
        under_prefix.push('_');
        if let Some(idx) = packs.iter().position(|p| {
            p.code.len() > dash_prefix.len()
                && (p.code[..dash_prefix.len()].eq_ignore_ascii_case(&dash_prefix)
                    || p.code[..under_prefix.len()].eq_ignore_ascii_case(&under_prefix))
        }) {
            return Some(idx);
        }
    }
    packs.iter().position(|p| p.name.eq_ignore_ascii_case(requested))
}

/// Scans `<stuff_dir>/languages/*.json` and activates `active_code` (falling back to `"en"`).
pub fn init_languages(stuff_dir: &Path, active_code: &str) {
    #[cfg(test)]
    let _parallel_test_guard = acquire_i18n_lock_if_not_held();
    let packs = scan_language_dir(&stuff_dir.join("languages"));
    let requested = active_code.trim();
    {
        let mut st = state_lock().write().unwrap_or_else(|e| e.into_inner());
        st.packs = packs;
        if requested.is_empty()
            || requested.eq_ignore_ascii_case("en")
            || requested.eq_ignore_ascii_case("english")
        {
            st.active_code = "en".to_owned();
            st.active_idx = None;
            IS_ENGLISH.store(true, Ordering::Release);
            IS_TURKISH.store(false, Ordering::Release);
        } else if let Some(idx) = find_pack_index(&st.packs, requested) {
            let code = st.packs[idx].code.clone();
            IS_TURKISH.store(is_turkish_code(&code), Ordering::Release);
            st.active_code = code;
            st.active_idx = Some(idx);
            IS_ENGLISH.store(false, Ordering::Release);
        } else {
            st.active_code = "en".to_owned();
            st.active_idx = None;
            IS_ENGLISH.store(true, Ordering::Release);
            IS_TURKISH.store(false, Ordering::Release);
        }
    }
}

/// Re-scans `<stuff_dir>/languages/*.json` while preserving the active language code if still present.
/// Returns the number of loaded external language packs.
pub fn reload_languages(stuff_dir: &Path) -> usize {
    let prev = active_language();
    init_languages(stuff_dir, &prev);
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    st.packs.len()
}

/// Switches the active UI language (`"en"` = built-in English, `0.00 ms` atomic bypass).
/// Returns `true` if the language was found and activated, `false` otherwise.
pub fn set_language(code: &str) -> bool {
    #[cfg(test)]
    let _parallel_test_guard = acquire_i18n_lock_if_not_held();
    let trimmed = code.trim();
    let mut st = state_lock().write().unwrap_or_else(|e| e.into_inner());
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("en")
        || trimmed.eq_ignore_ascii_case("english")
    {
        st.active_code = "en".to_owned();
        st.active_idx = None;
        IS_ENGLISH.store(true, Ordering::Release);
        IS_TURKISH.store(false, Ordering::Release);
        return true;
    }
    if let Some(idx) = find_pack_index(&st.packs, trimmed) {
        let code = st.packs[idx].code.clone();
        IS_TURKISH.store(is_turkish_code(&code), Ordering::Release);
        st.active_code = code;
        st.active_idx = Some(idx);
        IS_ENGLISH.store(false, Ordering::Release);
        return true;
    }
    if is_english_us_code(trimmed) {
        st.active_code = "en".to_owned();
        st.active_idx = None;
        IS_ENGLISH.store(true, Ordering::Release);
        IS_TURKISH.store(false, Ordering::Release);
        return true;
    }
    false
}

/// Returns `true` when the built-in English `0.00 ms` fast path is active.
#[inline]
pub fn is_english() -> bool {
    IS_ENGLISH.load(Ordering::Relaxed)
}

/// Returns `true` when Turkish locale-aware uppercasing (`'i' -> 'İ'`, `'ı' -> 'I'`) is active.
#[inline]
pub fn uses_turkish_casing() -> bool {
    IS_TURKISH.load(Ordering::Relaxed)
}

/// Converts a UI label to uppercase, honoring Turkish dotted/dotless I (`'i' -> 'İ'`, `'ı' -> 'I'`)
/// whenever a `tr` / `tr-TR` pack is active.
pub fn to_ui_uppercase(s: &str) -> String {
    if !uses_turkish_casing() {
        return s.to_uppercase();
    }
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'i' => out.push('İ'),
            'ı' => out.push('I'),
            _ => {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
            }
        }
    }
    out
}

/// Returns the active language code (e.g. `"en"`, `"pt-BR"`, `"fr-FR"`, `"es-ES"`, `"tr-TR"`).
pub fn active_language() -> String {
    if IS_ENGLISH.load(Ordering::Relaxed) {
        return "en".to_owned();
    }
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    st.active_code.clone()
}

/// Returns the display name of the active language (e.g. `"English"`, `"Português (BR)"`).
pub fn active_language_name() -> String {
    if IS_ENGLISH.load(Ordering::Relaxed) {
        return "English".to_owned();
    }
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    st.active_idx
        .and_then(|i| st.packs.get(i))
        .map_or_else(|| "English".to_owned(), |p| p.name.clone())
}

/// Returns all available languages as `(code, display_name)` pairs with built-in
/// `("en", "English")` always first, followed by loaded external packs sorted by code.
pub fn available_languages() -> Vec<(String, String)> {
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::with_capacity(1 + st.packs.len());
    out.push(("en".to_owned(), "English".to_owned()));
    for p in &st.packs {
        out.push((p.code.clone(), p.name.clone()));
    }
    out
}

/// Translates a UI string key using the active language pack.
///
/// When English (`"en"`) is active, returns `Cow::Borrowed(key)` immediately via a single
/// relaxed `AtomicBool` load (`0.00 ms` overhead).
#[inline]
pub fn tr(key: &str) -> Cow<'_, str> {
    if IS_ENGLISH.load(Ordering::Relaxed) || key.is_empty() {
        return Cow::Borrowed(key);
    }
    tr_slow(key)
}

fn is_all_caps_phrase(s: &str) -> bool {
    let mut letters = 0usize;
    for ch in s.chars() {
        if ch.is_alphabetic() {
            if !ch.is_uppercase() {
                return false;
            }
            letters += 1;
        }
    }
    letters >= 2
}

fn lookup_in_pack(pack: &LanguagePack, key: &str) -> Option<String> {
    if let Some(exact) = pack.strings.get(key) {
        return Some(exact.clone());
    }
    let lower = key.to_lowercase();
    if let Some(ci) = pack.strings_ci.get(&lower) {
        return Some(if is_all_caps_phrase(key) {
            to_ui_uppercase(ci)
        } else {
            ci.clone()
        });
    }
    None
}

fn translate_paren_inner(pack: &LanguagePack, inner: &str, depth: u8) -> Option<String> {
    if inner.is_empty() || depth >= 3 {
        return None;
    }
    if let Some(hit) = lookup_in_pack(pack, inner) {
        return Some(hit);
    }
    // Pipe-separated compound parenthesized tags: e.g. `"42 Slots | 3 Applied"` or `"12 | Female"`.
    if inner.contains(" | ") {
        let mut any = false;
        let parts: Vec<String> = inner
            .split(" | ")
            .map(|seg| {
                if let Some(tr) = translate_paren_inner(pack, seg.trim(), depth + 1) {
                    any = true;
                    tr
                } else {
                    seg.trim().to_owned()
                }
            })
            .collect();
        if any {
            return Some(parts.join(" | "));
        }
    }
    // Dynamic counter suffixes inside parens: e.g. `"0 Found"`, `"12 LIVE"`, `"3 Active"`,
    // `"15 / 214 Shown"`, `"120 Tattoos"`, `"27 Sliders"`, `"141 Clips"`, `"152 Spots"`.
    if let Some(sp) = inner.rfind(' ') {
        let head = inner[..sp].trim();
        let tail = inner[sp + 1..].trim();
        let head_is_num = !head.is_empty()
            && head.bytes().all(|b| {
                b.is_ascii_digit()
                    || matches!(b, b'#' | b'+' | b',' | b'.' | b'/' | b' ' | b'-')
            })
            && head.bytes().any(|b| b.is_ascii_digit());
        if head_is_num && !tail.is_empty() {
            if let Some(tail_hit) = lookup_in_pack(pack, tail) {
                return Some(format!("{head} {tail_hit}"));
            }
        }
    }
    // Mod number tag: e.g. `"Mod 24"` -> `"<Mod> 24"`.
    if let Some(sp) = inner.find(' ') {
        let head = &inner[..sp];
        let tail = inner[sp + 1..].trim();
        if head.eq_ignore_ascii_case("Mod")
            && !tail.is_empty()
            && tail.bytes().all(|b| b.is_ascii_digit())
            && let Some(mod_hit) = lookup_in_pack(pack, "Mod")
        {
            return Some(format!("{mod_hit} {tail}"));
        }
    }
    None
}

fn translate_phrase(pack: &LanguagePack, key: &str, depth: u8) -> Option<String> {
    if key.is_empty() || depth >= 3 {
        return None;
    }

    // 1. Direct exact or case-insensitive lookup.
    if let Some(hit) = lookup_in_pack(pack, key) {
        return Some(hit);
    }

    // 2. Classic section breaks formatted as `"--- Section Title ---"` or `"---Title---"`.
    let trimmed = key.trim();
    if trimmed.starts_with('-') && trimmed.ends_with('-') {
        let inner = trimmed.trim_matches('-').trim();
        if !inner.is_empty()
            && let Some(hit) = translate_phrase(pack, inner, depth + 1)
        {
            return Some(format!("--- {hit} ---"));
        }
    }

    // 2b. Top-level pipe-separated status tags: e.g. `"Offline | Detecting..."` or `"Offline | Open NAT"`.
    if key.contains(" | ") {
        let mut any = false;
        let parts: Vec<String> = key
            .split(" | ")
            .map(|seg| {
                if let Some(tr) = translate_phrase(pack, seg.trim(), depth + 1) {
                    any = true;
                    tr
                } else {
                    seg.trim().to_owned()
                }
            })
            .collect();
        if any {
            return Some(parts.join(" | "));
        }
    }

    // 3. Dynamic parenthesized counters & account/context suffixes:
    //    - `"Saved Outfits & Body (3)"`, `"PLAYABLE SKINS (2714)"`, `"Balanced (0)"`
    //    - `"Scan / Refresh Live Engine Stats (0 Found)"`, `"STORY MODE OUTFITS (0 LIVE)"`
    //    - `"Zero Out Account (Pocket Cash)"`, `"Add $1,000,000 (Wallet / Bank)"`, `"Auto (Current Ped)"`
    if key.ends_with(')')
        && let Some(idx) = key.rfind(" (")
    {
        let prefix = &key[..idx];
        let inner = &key[idx + 2..key.len() - 1];
        if !prefix.is_empty() && !inner.is_empty() {
            let p_hit = translate_phrase(pack, prefix, depth + 1);
            let i_hit = translate_paren_inner(pack, inner, depth + 1);
            let first_inner = inner.as_bytes()[0];
            let numeric_inner =
                first_inner.is_ascii_digit() || first_inner == b'#' || first_inner == b'+';
            if p_hit.is_some() || i_hit.is_some() {
                if p_hit.is_some() || i_hit.is_some() || numeric_inner {
                    return Some(format!(
                        "{} ({})",
                        p_hit.as_deref().unwrap_or(prefix),
                        i_hit.as_deref().unwrap_or(inner)
                    ));
                }
            }
        }
    }

    // 3b. Dynamic parenthesized suffix followed by `"..."`, e.g. `"Join by Address ([::1]:7788)..."`.
    if let Some(stem) = key.strip_suffix("...")
        && stem.ends_with(')')
        && let Some(hit) = translate_phrase(pack, stem, depth + 1)
    {
        return Some(format!("{hit}..."));
    }

    // 4. Dynamic cash amount labels (`"Add $1,000,000"`, `"Remove $10,000"`).
    for (pfx, tok) in [("Add $", "Add"), ("Remove $", "Remove")] {
        if let Some(rest) = key.strip_prefix(pfx)
            && !rest.is_empty()
            && let Some(hit) = lookup_in_pack(pack, tok)
        {
            return Some(format!("{hit} ${rest}"));
        }
    }

    // 5. Dynamic action / status prefixes (`Pin: <label>`, `Unpin: <label>`, `Become: <name>`,
    //    `Spawn <name>`, `Shut/Open/Break <door>`, `2nd: <color>`, `Chat: <msg>`, `Lv. <n> / 5`,
    //    `Preset #<n>`, `Vehicle Extra #<n>`, `Outfit Reroll #<n>`, `Page <n>/<m>`).
    for (pfx, tok, sep) in [
        ("Pin: ", "Pin", ": "),
        ("Unpin: ", "Unpin", ": "),
        ("Become: ", "Become", ": "),
        ("2nd: ", "2nd:", " "),
        ("Chat: ", "Chat", ": "),
        ("Lv. ", "Lv.", " "),
        ("Preset #", "Preset", " #"),
        ("Vehicle Extra #", "Vehicle Extra", " #"),
        ("Outfit Reroll #", "Outfit Reroll", " #"),
        ("Page ", "Page", " "),
        ("Use Relay: ", "Use Relay:", " "),
        ("Clipboard: ", "Clipboard", ": "),
        ("Host: ", "Host", ": "),
    ] {
        if let Some(rest) = key.strip_prefix(pfx)
            && !rest.is_empty()
            && let Some(hit) = lookup_in_pack(pack, tok)
        {
            let rest_tr = translate_phrase(pack, rest, depth + 1);
            let final_rest = rest_tr.as_deref().unwrap_or(rest);
            return Some(format!("{hit}{sep}{final_rest}"));
        }
    }
    for (pfx, tok) in [
        ("Spawn ", "Spawn"),
        ("Shut ", "Shut"),
        ("Open ", "Open"),
        ("Break ", "Break"),
        ("Teleport to ", "Teleport to"),
        ("Kick ", "Kick"),
        ("Ban (IP) ", "Ban (IP)"),
    ] {
        if let Some(rest) = key.strip_prefix(pfx)
            && !rest.is_empty()
            && let Some(hit) = lookup_in_pack(pack, tok)
        {
            let rest_tr = translate_phrase(pack, rest, depth + 1);
            let final_rest = rest_tr.as_deref().unwrap_or(rest);
            return Some(format!("{hit} {final_rest}"));
        }
    }

    None
}

fn tr_slow(key: &str) -> Cow<'_, str> {
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    let Some(pack) = st.active_idx.and_then(|i| st.packs.get(i)) else {
        return Cow::Borrowed(key);
    };

    if let Some(hit) = translate_phrase(pack, key, 0) {
        return Cow::Owned(hit);
    }

    Cow::Borrowed(key)
}

const MAX_LANGUAGE_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LANGUAGE_PACKS: usize = 64;

fn scan_language_dir(dir: &Path) -> Vec<LanguagePack> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut packs: Vec<LanguagePack> = Vec::new();
    for entry in entries.flatten() {
        if packs.len() >= MAX_LANGUAGE_PACKS {
            break;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_json = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        if !is_json {
            continue;
        }
        if entry
            .metadata()
            .map(|m| m.len() > MAX_LANGUAGE_FILE_BYTES)
            .unwrap_or(false)
        {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(pack) = parse_language_pack(&raw, stem) {
            // Keep built-in "en" reserved for the zero-overhead fast path and dedupe by code.
            // Also skip unmodified identity `en-US.json` master templates (all `k == v`) so the
            // bundled translator reference file adds zero duplicate menu entry & zero RAM cost,
            // while still loading `en-US.json` if a user edits any custom English override!
            if pack.code.eq_ignore_ascii_case("en")
                || pack.code.eq_ignore_ascii_case("english")
                || (is_english_us_code(&pack.code)
                    && pack.strings.iter().all(|(k, v)| k == v))
            {
                continue;
            }
            if let Some(existing) = packs
                .iter_mut()
                .find(|p| p.code.eq_ignore_ascii_case(&pack.code))
            {
                *existing = pack;
            } else {
                packs.push(pack);
            }
        }
    }
    packs.sort_by(|a, b| a.code.to_ascii_lowercase().cmp(&b.code.to_ascii_lowercase()));
    packs
}

// ============================================================================
// Self-contained zero-dependency UTF-8 JSON parser for language packs
// ============================================================================

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        // Strip optional UTF-8 BOM (Windows PowerShell `Set-Content -Encoding UTF8` writes it).
        let clean = src.strip_prefix('\u{FEFF}').unwrap_or(src);
        Self {
            bytes: clean.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn consume(&mut self, expected: u8) -> bool {
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        if self.pos + 4 > self.bytes.len() {
            return None;
        }
        let mut val = 0u16;
        for i in 0..4 {
            let b = self.bytes[self.pos + i];
            let d = match b {
                b'0'..=b'9' => (b - b'0') as u16,
                b'a'..=b'f' => (b - b'a' + 10) as u16,
                b'A'..=b'F' => (b - b'A' + 10) as u16,
                _ => return None,
            };
            val = (val << 4) | d;
        }
        self.pos += 4;
        Some(val)
    }

    fn parse_string(&mut self) -> Option<String> {
        if !self.consume(b'"') {
            return None;
        }
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Some(out);
            }
            if b == b'\\' {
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
                        let u1 = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&u1) {
                            if self.bytes.get(self.pos) == Some(&b'\\')
                                && self.bytes.get(self.pos + 1) == Some(&b'u')
                            {
                                self.pos += 2;
                                let u2 = self.parse_hex4()?;
                                if (0xDC00..=0xDFFF).contains(&u2) {
                                    let cp = 0x10000
                                        + (((u1 as u32 - 0xD800) << 10) | (u2 as u32 - 0xDC00));
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    }
                                }
                            }
                        } else if let Some(ch) = char::from_u32(u1 as u32) {
                            out.push(ch);
                        }
                    }
                    _ => return None,
                }
            } else {
                // Copy a contiguous run of raw UTF-8 bytes directly (valid UTF-8 since `bytes` came from `&str`).
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && self.bytes[self.pos] != b'"'
                    && self.bytes[self.pos] != b'\\'
                {
                    self.pos += 1;
                }
                let slice = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                out.push_str(slice);
            }
        }
        None
    }

    fn skip_value(&mut self, depth: usize) -> Option<()> {
        if depth >= 32 {
            return None;
        }
        match self.peek()? {
            b'"' => {
                let _ = self.parse_string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Some(());
                }
                loop {
                    let _ = self.parse_string()?;
                    if !self.consume(b':') {
                        return None;
                    }
                    self.skip_value(depth + 1)?;
                    if self.consume(b',') {
                        continue;
                    }
                    if self.consume(b'}') {
                        return Some(());
                    }
                    return None;
                }
            }
            b'[' => {
                self.pos += 1;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Some(());
                }
                loop {
                    self.skip_value(depth + 1)?;
                    if self.consume(b',') {
                        continue;
                    }
                    if self.consume(b']') {
                        return Some(());
                    }
                    return None;
                }
            }
            b't' => {
                if self.bytes[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    Some(())
                } else {
                    None
                }
            }
            b'f' => {
                if self.bytes[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    Some(())
                } else {
                    None
                }
            }
            b'n' => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Some(())
                } else {
                    None
                }
            }
            b'-' | b'0'..=b'9' => {
                while self.pos < self.bytes.len() {
                    match self.bytes[self.pos] {
                        b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9' => self.pos += 1,
                        _ => break,
                    }
                }
                Some(())
            }
            _ => None,
        }
    }

    fn parse_string_map(&mut self) -> Option<HashMap<String, String>> {
        if !self.consume(b'{') {
            return None;
        }
        let mut map = HashMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(map);
        }
        loop {
            let k = self.parse_string()?;
            if !self.consume(b':') {
                return None;
            }
            if self.peek() == Some(b'"') {
                let v = self.parse_string()?;
                if !k.is_empty() && !v.is_empty() {
                    map.insert(k, v);
                }
            } else {
                self.skip_value(0)?;
            }
            if self.consume(b',') {
                // Allow trailing comma gracefully before closing brace.
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Some(map);
                }
                continue;
            }
            if self.consume(b'}') {
                return Some(map);
            }
            return None;
        }
    }
}

fn parse_language_pack(src: &str, fallback_code: &str) -> Option<LanguagePack> {
    let mut p = JsonParser::new(src);
    if !p.consume(b'{') {
        return None;
    }
    let mut code = String::new();
    let mut name = String::new();
    let mut strings: HashMap<String, String> = HashMap::new();

    if p.peek() != Some(b'}') {
        loop {
            let key = p.parse_string()?;
            if !p.consume(b':') {
                return None;
            }
            match key.as_str() {
                "code" if p.peek() == Some(b'"') => {
                    code = p.parse_string()?.trim().to_owned();
                }
                "name" if p.peek() == Some(b'"') => {
                    name = p.parse_string()?.trim().to_owned();
                }
                "strings" if p.peek() == Some(b'{') => {
                    strings = p.parse_string_map()?;
                }
                _ => {
                    p.skip_value(0)?;
                }
            }
            if p.consume(b',') {
                if p.peek() == Some(b'}') {
                    break;
                }
                continue;
            }
            if p.consume(b'}') {
                break;
            }
            return None;
        }
    }

    if code.is_empty() {
        code = fallback_code.trim().to_owned();
    }
    if code.is_empty() {
        return None;
    }
    if name.is_empty() {
        name = code.clone();
    }

    let mut strings_ci = HashMap::with_capacity(strings.len());
    for (k, v) in &strings {
        strings_ci.entry(k.to_lowercase()).or_insert_with(|| v.clone());
    }

    Some(LanguagePack {
        code,
        name,
        strings,
        strings_ci,
    })
}

#[cfg(test)]
static I18N_TEST_GUARD: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
thread_local! {
    static HOLDS_I18N_TEST_LOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) struct I18nTestGuard(Option<std::sync::MutexGuard<'static, ()>>);

#[cfg(test)]
impl Drop for I18nTestGuard {
    fn drop(&mut self) {
        if self.0.is_some() {
            HOLDS_I18N_TEST_LOCK.with(|c| c.set(false));
        }
    }
}

#[cfg(test)]
fn acquire_i18n_lock_if_not_held() -> I18nTestGuard {
    if HOLDS_I18N_TEST_LOCK.with(|c| c.get()) {
        I18nTestGuard(None)
    } else {
        let g = I18N_TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        HOLDS_I18N_TEST_LOCK.with(|c| c.set(true));
        I18nTestGuard(Some(g))
    }
}

/// Serializes cross-module unit tests that mutate global `i18n` state (including indirect
/// `KARMAState::new()` calls on other test threads) so parallel `cargo test` never races.
#[cfg(test)]
pub(crate) fn test_lock() -> I18nTestGuard {
    acquire_i18n_lock_if_not_held()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_stuff(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "karma_i18n_test_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("languages")).unwrap();
        dir
    }

    #[test]
    fn english_bypass_and_multilang_packs_roundtrip() {
        let _lock = test_lock();
        let root = make_temp_stuff("roundtrip");
        let lang_dir = root.join("languages");

        // Write PT-BR with UTF-8 BOM + accents, FR-FR with \uXXXX escapes, ES-ES standard UTF-8,
        // plus a corrupt JSON file to prove graceful resilience.
        std::fs::write(
            lang_dir.join("pt-BR.json"),
            "\u{FEFF}{\n  \"code\": \"pt-BR\",\n  \"name\": \"Português (BR)\",\n  \"version\": 1,\n  \"strings\": {\n    \"Main Menu\": \"Menu Principal\",\n    \"Player Options\": \"Opções do Jogador\",\n    \"Core Features\": \"Recursos Principais\",\n    \"Saved Outfits\": \"Trajes Salvos\",\n    \"Select\": \"Selecionar\",\n    \"Back\": \"Voltar\"\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            lang_dir.join("fr-FR.json"),
            "{\n  \"code\": \"fr-FR\",\n  \"name\": \"Fran\\u00e7ais\",\n  \"strings\": {\n    \"Main Menu\": \"Menu Principal\",\n    \"Player Options\": \"Options du Joueur\",\n    \"Back\": \"Retour\"\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            lang_dir.join("es-ES.json"),
            "{\n  \"code\": \"es-ES\",\n  \"name\": \"Español\",\n  \"strings\": {\n    \"Main Menu\": \"Menú Principal\",\n    \"Player Options\": \"Opciones del Jugador\",\n    \"Back\": \"Volver\"\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(lang_dir.join("broken.json"), "{ invalid json !!!").unwrap();

        // 1. Default English: 0.00ms atomic bypass returns Cow::Borrowed!
        init_languages(&root, "en");
        assert!(is_english());
        assert_eq!(active_language(), "en");
        assert_eq!(active_language_name(), "English");
        assert!(matches!(tr("Player Options"), Cow::Borrowed("Player Options")));

        let avail = available_languages();
        assert_eq!(avail.len(), 4);
        assert_eq!(avail[0], ("en".to_owned(), "English".to_owned()));
        assert_eq!(avail[1], ("es-ES".to_owned(), "Español".to_owned()));
        assert_eq!(avail[2], ("fr-FR".to_owned(), "Français".to_owned()));
        assert_eq!(avail[3], ("pt-BR".to_owned(), "Português (BR)".to_owned()));

        // 2. Switch to PT-BR (case-insensitive code match) & verify exact, ALL-CAPS, breaks, counts, fallback.
        assert!(set_language("pt-br"));
        assert!(!is_english());
        assert_eq!(active_language(), "pt-BR");
        assert_eq!(active_language_name(), "Português (BR)");
        assert_eq!(tr("Player Options").as_ref(), "Opções do Jogador");
        assert_eq!(tr("PLAYER OPTIONS").as_ref(), "OPÇÕES DO JOGADOR");
        assert_eq!(tr("--- Core Features ---").as_ref(), "--- Recursos Principais ---");
        assert_eq!(tr("Saved Outfits (3)").as_ref(), "Trajes Salvos (3)");
        assert_eq!(tr("Select").as_ref(), "Selecionar");
        assert!(matches!(tr("Untranslated Model XYZ"), Cow::Borrowed("Untranslated Model XYZ")));

        // 3. Switch to FR-FR & ES-ES.
        assert!(set_language("fr-FR"));
        assert_eq!(tr("Player Options").as_ref(), "Options du Joueur");
        assert_eq!(tr("Back").as_ref(), "Retour");

        assert!(set_language("es-ES"));
        assert_eq!(tr("Main Menu").as_ref(), "Menú Principal");
        assert_eq!(tr("Player Options").as_ref(), "Opciones del Jugador");

        // 4. Unknown language rejected cleanly without altering active pack.
        assert!(!set_language("zz-ZZ"));
        assert_eq!(active_language(), "es-ES");

        // 5. Switch back to English -> 0.00ms bypass restored!
        assert!(set_language("en"));
        assert!(is_english());
        assert!(!uses_turkish_casing());
        assert!(matches!(tr("Main Menu"), Cow::Borrowed("Main Menu")));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v319_turkish_pack_and_dotted_i_uppercase() {
        let _lock = test_lock();
        let root = make_temp_stuff("turkish");
        let lang_dir = root.join("languages");

        std::fs::write(
            lang_dir.join("tr-TR.json"),
            "{\n  \"code\": \"tr-TR\",\n  \"name\": \"Türkçe\",\n  \"strings\": {\n    \"Main Menu\": \"Ana Menü\",\n    \"Player Options\": \"Oyuncu Seçenekleri\",\n    \"Weapon Options\": \"Silah Seçenekleri\",\n    \"Saved Outfits\": \"Kayıtlı Kıyafetler\",\n    \"Core Features\": \"Temel Özellikler\"\n  }\n}\n",
        )
        .unwrap();

        init_languages(&root, "tr-TR");
        assert!(!is_english());
        assert!(uses_turkish_casing());
        assert_eq!(active_language(), "tr-TR");
        assert_eq!(active_language_name(), "Türkçe");
        assert_eq!(tr("Main Menu").as_ref(), "Ana Menü");
        // Dotted/dotless Turkish uppercase: 'i' -> 'İ', 'ı' -> 'I', 'ç' -> 'Ç', 'ğ' -> 'Ğ', 'ş' -> 'Ş'
        assert_eq!(tr("PLAYER OPTIONS").as_ref(), "OYUNCU SEÇENEKLERİ");
        assert_eq!(tr("WEAPON OPTIONS").as_ref(), "SİLAH SEÇENEKLERİ");
        assert_eq!(tr("SAVED OUTFITS").as_ref(), "KAYITLI KIYAFETLER");
        assert_eq!(tr("--- Core Features ---").as_ref(), "--- Temel Özellikler ---");
        assert_eq!(tr("Saved Outfits (5)").as_ref(), "Kayıtlı Kıyafetler (5)");
        assert_eq!(to_ui_uppercase("ışık & görüş & bilgi"), "IŞIK & GÖRÜŞ & BİLGİ");

        // Switching back to English clears Turkish casing flag cleanly.
        assert!(set_language("en"));
        assert!(is_english());
        assert!(!uses_turkish_casing());
        assert_eq!(to_ui_uppercase("info"), "INFO");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v322_identity_en_us_template_bypass_and_modified_override() {
        let _lock = test_lock();
        let root = make_temp_stuff("en_us_template");
        let lang_dir = root.join("languages");

        // 1. Unmodified identity `en-US.json` master template -> skipped (zero duplicate menu
        //    entry, 0.00 ms IS_ENGLISH fast path preserved, `set_language("en-US")` -> `"en"`).
        std::fs::write(
            lang_dir.join("en-US.json"),
            "{\n  \"code\": \"en-US\",\n  \"name\": \"English (Master Template)\",\n  \"strings\": {\n    \"Main Menu\": \"Main Menu\",\n    \"Player Options\": \"Player Options\"\n  }\n}\n",
        )
        .unwrap();

        init_languages(&root, "en-US");
        assert!(is_english());
        assert_eq!(active_language(), "en");
        assert_eq!(available_languages(), vec![("en".to_owned(), "English".to_owned())]);
        assert!(matches!(tr("Main Menu"), Cow::Borrowed("Main Menu")));
        assert!(set_language("en-US"));
        assert!(is_english());
        assert_eq!(active_language(), "en");

        // 2. Modified `en-US.json` (at least one `k != v`) -> loaded as custom override!
        std::fs::write(
            lang_dir.join("en-US.json"),
            "{\n  \"code\": \"en-US\",\n  \"name\": \"English (Custom)\",\n  \"strings\": {\n    \"Main Menu\": \"Custom Hub\",\n    \"Player Options\": \"Player Options\"\n  }\n}\n",
        )
        .unwrap();

        init_languages(&root, "en-US");
        assert!(!is_english());
        assert_eq!(active_language(), "en-US");
        assert_eq!(tr("Main Menu").as_ref(), "Custom Hub");
        assert_eq!(available_languages().len(), 2);
        assert!(set_language("en"));
        assert!(is_english());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v332_dynamic_i18n_patterns_for_issue_36() {
        let _lock = test_lock();
        let root = make_temp_stuff("v332_issue36");
        let lang_dir = root.join("languages");
        // Load our real repository `zh-CN.json` pack to prove live end-to-end coverage!
        let zh_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("config/languages/zh-CN.json");
        std::fs::copy(&zh_src, lang_dir.join("zh-CN.json")).unwrap();

        init_languages(&root, "zh-CN");
        assert!(!is_english());
        assert_eq!(active_language(), "zh-CN");

        // Static + dynamic labels reported in GitHub issue #36 MUST translate cleanly!
        let cases = [
            "Copy Current Ped Model Hash",
            "Scan Live Playable Ped Skins",
            "Search Skins...",
            "Search Animals...",
            "Scan Live Animal Models",
            "Scan Live Story Outfits (MetaPed)",
            "Search Outfits...",
            "Not Scanned",
            "Auto (Current Ped)",
            "Turbo Tuning (Mod 24)",
            "Nitrous System (Mod 23)",
            "Xenon Headlights (Mod 28)",
            "Hydraulics Kit (Mod 27)",
            "Fire Retardant (Mod 29)",
            "Custom Tire Smoke (Mod 26)",
            "Saved Outfits & Body (0)",
            "--- STORY MODE OUTFITS (0 LIVE) ---",
            "--- PLAYABLE SKINS (2714) ---",
            "Scan / Refresh Live Engine Stats (0 Found)",
            "Browse All Live Engine Stats (0)",
            "Balanced (0)",
            "Add $1,000,000 (Pocket Cash)",
            "Remove $1,000 (Wallet / Bank)",
            "Zero Out Account (Savings / Safe)",
            "Set Exact Cash... (Pocket Cash)",
            "Become: Story Character",
            "Spawn Dancer",
            "Shut Front Left (Driver)",
            "2nd: Sunset Neon",
            "Lv. 3 / 5",
            "Preset #0",
            "Vehicle Extra #1",
            "Join by Address ([::1]:7788)...",
            "---Live Vehicle Mod Categories (42 Slots | 3 Applied)---",
            "Controller Open Combo",
            "Live Engine Cash Cap",
            "Pin: FreeCam Keybinds",
            "Unpin: God Mode",
            "Auto",
            "0 Pinned",
        ];
        for s in cases {
            let out = tr(s);
            assert_ne!(
                out.as_ref(),
                s,
                "expected zh-CN translation for `{s}`, got untranslated English"
            );
        }

        assert!(set_language("en"));
        assert!(is_english());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v343_italian_language_pack_roundtrip() {
        let _lock = test_lock();
        let root = make_temp_stuff("v343_it_it");
        let lang_dir = root.join("languages");
        let it_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("config/languages/it-IT.json");
        std::fs::copy(&it_src, lang_dir.join("it-IT.json")).expect("copy it-IT.json");

        // Short code ("it"), full locale ("it-IT"), and native name ("Italiano") all resolve cleanly!
        init_languages(&root, "it");
        assert!(!is_english());
        assert!(!uses_turkish_casing());
        assert_eq!(active_language(), "it-IT");
        assert_eq!(active_language_name(), "Italiano");
        assert!(available_languages().iter().any(|(c, n)| c == "it-IT" && n == "Italiano"));

        assert!(set_language("en"));
        assert!(is_english());
        assert!(set_language("Italiano"));
        assert_eq!(active_language(), "it-IT");
        assert!(set_language("it-IT"));
        assert_eq!(active_language(), "it-IT");

        let cases = [
            "Main Menu",
            "Player Options",
            "Vehicle Options",
            "Weapon Options",
            "Settings",
            "Remember Last Menu Location",
            "Controller Support (Restart)",
            "Controller Passthrough While Open",
            "Ultrawide Edge",
            "16:9 Safe Edge",
            "Full Screen Edge",
            "Auto Weather Cycle",
            "Auto-Claim Spawned Vehicles",
            "Speedometer In-Vehicle Only",
            "Confirm: Press Enter again...",
            "Saved Outfits (3)",
            "Pin Karma to Selected Level",
            "Saved Weapon Loadouts",
            "Reorder Favourites Mode",
            "Move Up/Dn",
            "Auto-Pilot Status",
            "Manual Transmission",
        ];
        for s in cases {
            let out = tr(s);
            assert_ne!(
                out.as_ref(),
                s,
                "expected it-IT translation for `{s}`, got untranslated English"
            );
        }

        assert!(set_language("en"));
        assert!(is_english());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v360_russian_language_pack_roundtrip() {
        let _lock = test_lock();
        let root = make_temp_stuff("v360_ru_ru");
        let lang_dir = root.join("languages");
        let ru_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("config/languages/ru-RU.json");
        std::fs::copy(&ru_src, lang_dir.join("ru-RU.json")).expect("copy ru-RU.json");

        // Short code ("ru"), full locale ("ru-RU"), and native name ("Русский (RU)") all resolve cleanly!
        init_languages(&root, "ru");
        assert!(!is_english());
        assert!(!uses_turkish_casing());
        assert_eq!(active_language(), "ru-RU");
        assert_eq!(active_language_name(), "Русский (RU)");
        assert!(
            available_languages()
                .iter()
                .any(|(c, n)| c == "ru-RU" && n == "Русский (RU)")
        );

        assert!(set_language("en"));
        assert!(is_english());
        assert!(set_language("Русский (RU)"));
        assert_eq!(active_language(), "ru-RU");
        assert!(set_language("ru-RU"));
        assert_eq!(active_language(), "ru-RU");

        let cases = [
            "Main Menu",
            "Search",
            "Search every option across all KARMA submenus instantly (or press Ctrl+F)!",
            "Remember Last Page",
            "Reopens KARMA at your exact last page & cursor row when closed with F7 / combo!",
            "Repair Combat Focus",
            "Repairs locked Combat Focus / Deadeye bar & restores full focus charge cleanly!",
            "Custom 3rd-Person Camera",
            "Disable Lens Flare",
            "Reset 3rd-Person Camera",
            "Player",
            "Vehicle",
            "Weapons",
            "Teleport",
            "World",
            "Spooner",
            "Online",
            "Camera",
            "Favourites",
            "Plugins",
            "Settings",
            "God Mode",
            "Emergency Lights & Siren",
            "Display Name",
            "Display Name Updated",
            "Saved Outfits (3)",
            "--- Quick Actions ---",
            "Developer Tools",
            "Auto (Best Ping)",
            "Manual Gearbox",
            "Auto-Drive Status",
            "Offline | Detecting...",
            "Health, wanted level, wardrobe, body, cash, inventory, animations & movement.",
            "Live Co-Op status, Direct P2P / Relay link badge, NAT type & ping!",
            "Auto picks lowest-ping region with automatic Direct P2P hole-punching!",
            "Chugged a Sprunk & topped off your gear. Health & car restored!",
            "KARMA DX12 Overlay — Pure-Rust DirectX 12 Mod Menu",
            "God Mode ON — Native DPF_NotDamagedByAnything + health/armor lock.",
        ];
        for s in cases {
            let out = tr(s);
            assert_ne!(
                out.as_ref(),
                s,
                "expected ru-RU translation for `{s}`, got untranslated English"
            );
            assert!(
                out.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
                "expected Cyrillic characters in ru-RU translation for `{s}`, got `{out}`"
            );
        }
        assert_eq!(tr("Offline | Detecting...").as_ref(), "Офлайн | Определение...");

        // Verify ALL-CAPS Cyrillic uppercasing works cleanly too (e.g., menu header titles).
        let upper_menu = tr("MAIN MENU");
        assert!(upper_menu.chars().any(|c| ('\u{0410}'..='\u{042F}').contains(&c) || c == 'Ё'));

        assert!(set_language("en"));
        assert!(is_english());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v350_wave4_seven_language_parity_and_clean_menu_keys() {
        let _lock = test_lock();
        let lang_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/languages");
        let locales = [
            "en-US", "de-DE", "es-ES", "fr-FR", "it-IT", "pt-BR", "ru-RU", "tr-TR", "zh-CN",
            "zh-TW",
        ];
        let mut packs: Vec<(String, LanguagePack)> = Vec::new();
        let retired_tunnel = concat!("play", "it");
        for loc in locales {
            let path = lang_dir.join(format!("{loc}.json"));
            let raw = std::fs::read_to_string(&path).expect("read language pack");
            assert!(
                !raw.to_ascii_lowercase().contains(retired_tunnel),
                "{loc}.json must contain zero stale retired-tunnel references"
            );
            let pack = parse_language_pack(&raw, loc).expect("parse language pack");
            assert!(
                pack.strings.values().all(|v| !v.trim().is_empty()),
                "{loc}.json must have zero empty values"
            );
            packs.push((loc.to_owned(), pack));
        }

        // Exact 10/10 identical key sets across all packs!
        let ref_len = packs[0].1.strings.len();
        for (loc, pack) in &packs[1..] {
            assert_eq!(
                pack.strings.len(),
                ref_len,
                "{loc}.json key count {} != en-US.json {ref_len}",
                pack.strings.len()
            );
            for k in packs[0].1.strings.keys() {
                assert!(pack.strings.contains_key(k), "{loc}.json missing key {k:?}");
            }
        }

        // Every non-English pack translates core Wave 4 + Wave 5 menu keys cleanly!
        let required_keys = [
            "Teleport",
            "World",
            "Camera",
            "Developer Tools",
            "Unlock Bank & Workshops",
            "Delete Gun",
            "Teleport Gun",
            "Driving Aids",
            "Combat Mods",
            "Traffic & Peds",
            "Auto (Best Ping)",
            "Re-Ping All Regions",
            "Sync Story Wanted Level (Opt-In)",
            "Emergency Lights & Siren",
            "Display Name",
            "Display Name Updated",
            "Search",
            "Search every option across all KARMA submenus instantly (or press Ctrl+F)!",
            "Remember Last Page",
            "Reopens KARMA at your exact last page & cursor row when closed with F7 / combo!",
            "Repair Combat Focus",
            "Repairs locked Combat Focus / Deadeye bar & restores full focus charge cleanly!",
            "Custom 3rd-Person Camera",
            "Disable Lens Flare",
            "Reset 3rd-Person Camera",
            "No Gym Workout Cooldown",
            "Clear All Workout Cooldowns",
            "Prevent Shop & Safehouse Lockdown",
            "Remove All Weapons (Incl. Purchased)",
            "Lock Karma / Profile",
            "Teleport to Host's Objective",
            "Synced Vehicles Cap",
            "Synced NPCs Cap",
            "Active First-Person Mode",
            "Partner God Mode",
            "Wear Mode: Head + Hair Only",
            "Apply Custom Outfit Hash...",
            "Pause All Cheats",
        ];
        for (loc, pack) in &packs[1..] {
            for k in required_keys {
                let v = pack.strings.get(k).expect("required key present");
                assert_ne!(
                    v.as_str(),
                    k,
                    "{loc}.json left key {k:?} untranslated"
                );
            }
        }
    }

    #[test]
    fn module_limit_stress_i18n_parser_and_ten_packs() {
        let _lock = test_lock();

        // 1. Adversarial JSON fuzzing: truncated, invalid escapes, lone surrogates, 1000x nesting,
        //    mixed value types, huge strings, and trailing commas -> 0 panics / 0 stack overflow!
        let deep_arr = format!(
            "{{\"code\":\"xx\",\"junk\":{}{},\"strings\":{{\"A\":\"B\"}}}}",
            "[".repeat(1000),
            "]".repeat(1000)
        );
        let deep_obj = format!(
            "{{\"code\":\"xx\",\"junk\":{}{},\"strings\":{{\"A\":\"B\"}}}}",
            "{\"a\":".repeat(1000),
            "}".repeat(1000)
        );
        let huge_str = format!(
            "{{\"code\":\"xx\",\"name\":\"Huge\",\"strings\":{{\"K\":\"{}\"}}}}",
            "Я".repeat(4096)
        );
        let malformed_cases = [
            "",
            "   ",
            "{",
            "}",
            "[]",
            "null",
            "{\"code\":",
            "{\"code\":\"x\",\"strings\":{\"k\":\"unterminated",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\q\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\u12\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uZZZZ\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uD800\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uDC00\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uD800\\u0041\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uD83D\\uDE00\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":123,\"m\":true,\"n\":null,\"o\":[1,2],\"p\":{\"z\":9},\"ok\":\"yes\",}}",
            "\u{FEFF}{\"code\":\"bom\",\"name\":\"BOM Pack\",\"strings\":{\"Main Menu\":\"BOM Menu\",},}",
            deep_arr.as_str(),
            deep_obj.as_str(),
            huge_str.as_str(),
        ];
        for raw in malformed_cases {
            let _ = parse_language_pack(raw, "fallback");
        }
        assert!(parse_language_pack(&deep_arr, "xx").is_none(), "1000-deep JSON must hit depth cap safely");
        assert!(parse_language_pack(&deep_obj, "xx").is_none(), "1000-deep object must hit depth cap safely");
        let parsed_huge = parse_language_pack(&huge_str, "xx").expect("valid huge UTF-8 pack must parse");
        assert_eq!(parsed_huge.strings.get("K").map(|s| s.chars().count()), Some(4096));

        // 2. Live end-to-end load of ALL 10 repository language packs & dynamic phrase stress!
        let repo_lang_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/languages");
        let root = make_temp_stuff("limit_stress_10packs");
        let dst_lang_dir = root.join("languages");
        let locales = [
            "en-US", "de-DE", "es-ES", "fr-FR", "it-IT", "pt-BR", "ru-RU", "tr-TR", "zh-CN",
            "zh-TW",
        ];
        for loc in locales {
            std::fs::copy(
                repo_lang_dir.join(format!("{loc}.json")),
                dst_lang_dir.join(format!("{loc}.json")),
            )
            .expect("copy language pack");
        }
        init_languages(&root, "en");
        assert!(is_english());
        // Built-in English + 9 non-English packs (identity en-US template skipped for 0.00ms bypass).
        assert_eq!(available_languages().len(), 10);

        let dynamic_cases = [
            "--- Quick Actions ---",
            "Saved Outfits (42)",
            "Offline | Detecting...",
            "Add $5,000,000",
            "Remove $10,000",
            "Pin: God Mode",
            "Unpin: God Mode",
            "Lv. 5 / 5",
            "Preset #3",
            "Vehicle Extra #2",
            "Join by Address ([::1]:7788)...",
            "---Live Vehicle Mod Categories (42 Slots | 3 Applied)---",
            "Clipboard: K7M-9P2",
            "Host: 1:1 Shared World",
            "Teleport to Alex",
            "Kick Alex",
            "Ban (IP) Alex",
            "Copy Invite Code (K7M-9P2)",
            "Players & Teleport (3)",
            "---Nearby LAN / VPN Lobbies (2)---",
            "---Public Online Lobbies (4)---",
        ];
        for &loc in &locales[1..] {
            assert!(set_language(loc), "failed to activate {loc}");
            assert_eq!(active_language(), loc);
            assert_eq!(uses_turkish_casing(), loc == "tr-TR");
            for phrase in dynamic_cases {
                let out = tr(phrase);
                assert!(
                    !out.trim().is_empty(),
                    "{loc}: dynamic phrase {phrase:?} produced empty output"
                );
                assert_ne!(
                    out.as_ref(),
                    phrase,
                    "{loc}: dynamic phrase {phrase:?} fell back untranslated"
                );
            }
            // Empty & weird keys must never panic.
            assert_eq!(tr("").as_ref(), "");
            let _ = tr("()");
            let _ = tr(" --- ");
            let _ = tr(" | | | ");
            let _ = tr(&"Ж".repeat(512));
        }

        assert!(set_language("en"));
        assert!(is_english());
        assert!(!uses_turkish_casing());
        let _ = std::fs::remove_dir_all(&root);
    }
}
