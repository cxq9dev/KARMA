# KARMA DX12 Plugin SDK v6 Reference (MIT)

`crates/karma-plugin-sdk` provides a stable, append-only **C-ABI (`v6`)** and safe Rust wrapper for building native 64-bit Windows `.dll` plugins (custom submenus, 2D HUD overlays, custom menu header banners, chaos packs, and external phone/tablet/Stream Deck control bridges).

Drop any compiled 64-bit `.dll` into `karmaStuff\plugins\` and hot-reload or unload live from **`Main Menu -> Plugins`**.

---

## 1. ABI Compatibility & Negotiation

- **`KARMA_PLUGIN_API_VERSION = 6`** (`SDK_ABI_VERSION = 6`, `KARMA_PLUGIN_API_V6_SIZE = 8 + 35 * sizeof(void*)`).
- **100% Backward-Compatible (v1–v5 -> v6):** Every extension strictly appends callbacks after the previous version's table, and the host automatically negotiates `v6 -> v5 -> v4 -> v3 -> v2 -> v1` during `karma_plugin_init`. Existing pre-compiled v1–v5 DLLs (including `addons\karma_chaos_pack.dll`) continue loading with zero recompilation.
- **Zero-Cheats `Online Only` Enforcement:** In `KARMA Online` (`coop-standalone`), all trainer feature queries and cheat actions strictly return `STATUS_DISABLED_IN_ONLINE_MODE (-3)`, and capability discovery reports `"mode": "online", "available_in_mode": false`.

---

## 2. SDK v6 Capabilities (`ctx.has_v6()`)

SDK v6 appends two callbacks strictly after v5's `list_trainer_capabilities` so community addons can supply a custom menu header banner programmatically (while keeping `KARMA DX12` credited in the menu footer bar):

| C-ABI Callback | Safe Rust Wrapper (`PluginContext`) | Purpose |
| :--- | :--- | :--- |
| `bool (*set_custom_header_png)(const char *path_utf8)` | `ctx.set_custom_header_png(path: &str) -> bool` | Loads a `.png` or `.jpg`/`.jpeg` banner image (filename inside `karmaStuff\Headers\` or an absolute path) as the active menu header. Returns `false` on hosts older than SDK v6 or if the path is invalid/missing. |
| `void (*clear_custom_header_png)(void)` | `ctx.clear_custom_header_png()` | Clears any plugin-supplied custom header banner and restores the user's configured or default menu header. |

```rust
if ctx.has_v6() {
    let _ = ctx.set_custom_header_png("my_community_banner.png");
}
// On plugin shutdown or toggle OFF:
// ctx.clear_custom_header_png();
```

---

## 3. SDK v5 Capabilities (`ctx.has_v5()`)

SDK v5 appends three callbacks strictly after v4's `set_trainer_feature` and `invoke_trainer_action`:

| C-ABI Callback | Safe Rust Wrapper (`PluginContext`) | Purpose |
| :--- | :--- | :--- |
| `i32 (*get_trainer_feature)(const char *key, float *out_value)` | `ctx.get_trainer_feature(key: &str) -> Result<f32, i32>` | Reads live toggle state (`0.0` / `1.0`) or numeric value across **109 features** (43 core toggles, 53 Chaos/Rainbomizer toggles, 13 live numeric/read-only queries such as `lod_scale`, `npc_health_mult`, `world_gravity`, `time_scale`, `fun_gun_mode`, `autopilot_status`, `radar_zoom_scale`) so external dashboards stay 1:1 synced with in-game toggles. |
| `i32 (*invoke_trainer_action_u64)(const char *action, uint64_t arg_u64)` | `ctx.invoke_trainer_action_u64(action: &str, arg_u64: u64) -> i32` | Lossless 64-bit action dispatch across **42 actions** — including `change_player_model` (exact `u64` ped hash, no permanent skin lock, no NPC clone), `restore_original_character`, `repair_vehicle`, `clean_vehicle`, `flip_vehicle`, `heal`, `clean_player`, `clear_wanted`, `tp_waypoint`, `toggle_siren`, `spawn_last_vehicle`, `spawn_vehicle`, `spawn_ped`, `set_wanted_level`, `refill_ammo`, `refill_fuel`, plus all 26 v4 Chaos actions. |
| `size_t (*list_trainer_capabilities)(uint8_t *out_buf, size_t out_cap)` | `ctx.list_trainer_capabilities() -> String` | Two-call UTF-8 JSON discovery catalog (`NULL, 0` returns required byte length; second call writes UTF-8 JSON) exposing `api_version`, `mode` (`"both"` / `"trainer"` / `"online"`), `hook_installed`, `status_codes`, `features[]`, and `actions[]` (`id`, `kind`, `arg_type`, `min`, `max`, `available_in_mode`) without hardcoding or private offsets. |

### Documented SDK v5 Status Codes (`karma_plugin_sdk::STATUS_*`)

| Constant | Value | Meaning |
| :--- | :---: | :--- |
| `STATUS_APPLIED` | `0` | Feature read succeeded or action applied immediately. |
| `STATUS_QUEUED` | `1` | Action validated and queued cleanly onto the game simulation thread. |
| `STATUS_UNSUPPORTED` | `-1` | Unknown feature/action key or host API version `< 5`. |
| `STATUS_UNAVAILABLE` | `-2` | Runtime prerequisite unavailable (e.g., hook not yet attached or no last spawned vehicle). |
| `STATUS_DISABLED_IN_ONLINE_MODE` | `-3` | Blocked in zero-cheats `KARMA Online` (`coop-standalone`) build. |
| `STATUS_INVALID_ARG` | `-4` | Invalid argument (null/empty key, zero required hash, or non-finite value). |

---

## 4. Rust Quick-Start (`examples/hello-plugin`)

```rust
use karma_plugin_sdk::{PluginContext, STATUS_APPLIED, STATUS_QUEUED, define_karma_plugin};

fn on_init(ctx: PluginContext) -> Result<(), String> {
    let menu = ctx
        .register_submenu("My v5 Plugin", "Live state sync & lossless 64-bit actions")
        .ok_or_else(|| "register_submenu failed".to_owned())?;

    menu.on_action("Check God Mode & Capabilities", "Query live v5 state", move || {
        if ctx.has_v5() {
            let god = ctx.get_trainer_feature("god_mode").unwrap_or(0.0) > 0.5;
            let caps_json = ctx.list_trainer_capabilities();
            ctx.notify("SDK v5", if god { "God Mode: ON" } else { "God Mode: OFF" }, &format!("{} B JSON", caps_json.len()));
        }
    });

    menu.on_action("Repair Current Vehicle", "Dispatch lossless v5 action", move || {
        let rc = ctx.invoke_trainer_action_u64("repair_vehicle", 0);
        if rc == STATUS_APPLIED || rc == STATUS_QUEUED {
            ctx.notify("SDK v5", "Repaired", "Vehicle repair dispatched.");
        }
    });

    Ok(())
}

define_karma_plugin! {
    name: "My v5 Plugin",
    version: "1.0.0",
    author: "Author",
    description: "SDK v5 example",
    init: on_init,
}
```

Build and install:

```powershell
cargo build --release -p hello-plugin
Copy-Item target\release\hello_plugin.dll <runner-folder>\karmaStuff\plugins\
```

---

## 5. C / C++ Integration Notes

- Export `__declspec(dllexport) int32_t karma_plugin_init(const KARMAPluginApi* api, KARMAPluginInfo* info)` (optional `karma_plugin_tick` and `karma_plugin_shutdown`).
- Always check `api->api_version >= 6 && api->struct_size >= KARMA_PLUGIN_API_V6_SIZE` before calling v6 header callbacks, and `api->api_version >= 5 && api->struct_size >= KARMA_PLUGIN_API_V5_SIZE` before invoking the 3 v5 callbacks.
- For two-call JSON discovery in C: call `size_t need = api->list_trainer_capabilities(NULL, 0);`, allocate `need + 1` bytes, call `api->list_trainer_capabilities(buf, need);`, and NUL-terminate `buf[need] = '\0'`.
- See [`examples/hello-plugin/src/lib.rs`](../examples/hello-plugin/src/lib.rs) and [`crates/karma-chaos-pack/src/lib.rs`](../crates/karma-chaos-pack/src/lib.rs) for complete working examples.
