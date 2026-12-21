//! Sandboxed Lua 5.4 scripting runtime (`mlua` vendored) with resource manifest loader,
//! live hot-reload, instruction-count infinite-loop guard, and full server API bindings.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use mlua::{
    Function, HookTriggers, Lua, LuaOptions, LuaSerdeExt, MultiValue, Result as LuaResult, StdLib,
    Table, Value, VmState,
};
use serde::Deserialize;

use crate::db::{InventoryItem, VehicleRecord, unix_now_secs};
use crate::state::{
    LivePlayer, ResourceMeta, ServerAction, ServerShared, joaat_hash, parse_or_hash_model,
    weather_name_to_idx,
};

const HOOK_STEP_INSTRUCTIONS: u32 = 2_000;
/// `v4.2.9` (`P0-12`): Default Lua VM heap ceiling (`64 MiB`).
pub const DEFAULT_LUA_MEMORY_LIMIT_BYTES: usize = 64 * 1024 * 1024;

/// Manifest parsed from `<resources_dir>/<resource>/resource.toml`.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
struct ResourceManifest {
    name: String,
    version: String,
    author: String,
    description: String,
    entry: String,
    enabled: bool,
}

impl Default for ResourceManifest {
    fn default() -> Self {
        Self {
            name: String::new(),
            version: "1.0.0".to_owned(),
            author: String::new(),
            description: String::new(),
            entry: "server.lua".to_owned(),
            enabled: true,
        }
    }
}

/// Owns the sandboxed Lua 5.4 VM, instruction watchdog, and resource loader.
pub struct LuaRuntime {
    lua: Lua,
    shared: Arc<Mutex<ServerShared>>,
    resources_dir: PathBuf,
    instruction_limit: u32,
    memory_limit_bytes: usize,
    instruction_counter: Arc<AtomicU32>,
    started_at: Instant,
}

impl LuaRuntime {
    /// Initializes a freshly sandboxed Lua 5.4 runtime with the default `64 MiB` memory limit
    /// and loads all enabled resources in `resources_dir`.
    pub fn new(
        shared: Arc<Mutex<ServerShared>>,
        resources_dir: impl Into<PathBuf>,
        instruction_limit: u32,
    ) -> Result<Self> {
        Self::new_with_limits(
            shared,
            resources_dir,
            instruction_limit,
            DEFAULT_LUA_MEMORY_LIMIT_BYTES,
        )
    }

    /// Initializes a freshly sandboxed Lua 5.4 runtime with explicit instruction and memory ceilings.
    pub fn new_with_limits(
        shared: Arc<Mutex<ServerShared>>,
        resources_dir: impl Into<PathBuf>,
        instruction_limit: u32,
        memory_limit_bytes: usize,
    ) -> Result<Self> {
        let dir = resources_dir.into();
        let limit = instruction_limit.clamp(10_000, 10_000_000);
        let mem_limit = memory_limit_bytes.clamp(4 * 1024 * 1024, 1024 * 1024 * 1024);
        let counter = Arc::new(AtomicU32::new(0));
        let started_at = Instant::now();
        let lua = build_sandboxed_vm(&shared, &counter, limit, mem_limit, started_at)?;
        let mut rt = Self {
            lua,
            shared,
            resources_dir: dir,
            instruction_limit: limit,
            memory_limit_bytes: mem_limit,
            instruction_counter: counter,
            started_at,
        };
        let _ = rt.load_all_resources()?;
        Ok(rt)
    }

    /// Rebuilds the sandboxed VM cleanly and reloads all enabled Lua resources from disk.
    pub fn reload(&mut self) -> Result<Vec<ResourceMeta>> {
        self.lua = build_sandboxed_vm(
            &self.shared,
            &self.instruction_counter,
            self.instruction_limit,
            self.memory_limit_bytes,
            self.started_at,
        )?;
        self.load_all_resources()
    }

    /// Evaluates an inline Lua snippet inside the sandbox (useful for tests and diagnostics).
    pub fn eval_chunk(&self, name: &str, code: &str) -> Result<()> {
        self.reset_budget();
        self.lua
            .load(code)
            .set_name(name)
            .exec()
            .map_err(|e| anyhow!("Lua chunk '{name}' failed: {e}"))
    }

    /// Scans `resources_dir` for `<name>/resource.toml` manifests and executes each enabled entry script.
    pub fn load_all_resources(&mut self) -> Result<Vec<ResourceMeta>> {
        let mut loaded = Vec::new();
        if !self.resources_dir.exists() {
            if let Ok(mut sh) = self.shared.lock() {
                sh.loaded_resources.clear();
            }
            return Ok(loaded);
        }

        let mut entries: Vec<PathBuf> = fs::read_dir(&self.resources_dir)
            .with_context(|| format!("reading resources dir {}", self.resources_dir.display()))?
            .filter_map(|e| e.ok().map(|ent| ent.path()))
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();

        for res_dir in entries {
            let manifest_path = res_dir.join("resource.toml");
            if !manifest_path.is_file() {
                continue;
            }
            let raw_manifest = match fs::read_to_string(&manifest_path) {
                Ok(s) => s,
                Err(e) => {
                    self.log_err(&format!(
                        "[lua] failed reading {}: {e}",
                        manifest_path.display()
                    ));
                    continue;
                }
            };
            let mut manifest: ResourceManifest = match toml::from_str(&raw_manifest) {
                Ok(m) => m,
                Err(e) => {
                    self.log_err(&format!(
                        "[lua] invalid TOML in {}: {e}",
                        manifest_path.display()
                    ));
                    continue;
                }
            };
            if !manifest.enabled {
                continue;
            }
            if manifest.name.trim().is_empty() {
                manifest.name = res_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unnamed")
                    .to_owned();
            }
            if !is_safe_relative_entry(&manifest.entry) {
                self.log_err(&format!(
                    "[lua] rejected unsafe entry path '{}' in resource '{}'",
                    manifest.entry, manifest.name
                ));
                continue;
            }
            let script_path = res_dir.join(&manifest.entry);
            let script_src = match fs::read_to_string(&script_path) {
                Ok(s) => s,
                Err(e) => {
                    self.log_err(&format!(
                        "[lua] failed reading script {}: {e}",
                        script_path.display()
                    ));
                    continue;
                }
            };

            self.reset_budget();
            let chunk_name = format!("@{}/{}", manifest.name, manifest.entry);
            match self.lua.load(&script_src).set_name(&chunk_name).exec() {
                Ok(()) => {
                    let meta = ResourceMeta {
                        name: manifest.name.clone(),
                        version: manifest.version.clone(),
                        author: manifest.author.clone(),
                        description: manifest.description.clone(),
                        entry: manifest.entry.clone(),
                    };
                    self.log_info(&format!(
                        "[lua] loaded resource '{}' v{} ({})",
                        meta.name, meta.version, meta.entry
                    ));
                    loaded.push(meta);
                }
                Err(e) => {
                    self.log_err(&format!("[lua] error loading '{}': {e}", manifest.name));
                }
            }
        }

        if let Ok(mut sh) = self.shared.lock() {
            sh.loaded_resources = loaded.clone();
        }
        Ok(loaded)
    }

    #[inline]
    fn reset_budget(&self) {
        self.instruction_counter.store(0, Ordering::Relaxed);
    }

    fn log_info(&self, msg: &str) {
        if let Ok(mut sh) = self.shared.lock() {
            sh.push_log(msg.to_owned());
        }
    }

    fn log_err(&self, msg: &str) {
        eprintln!("{msg}");
        if let Ok(mut sh) = self.shared.lock() {
            sh.push_log(msg.to_owned());
        }
    }

    fn emit_handlers(&self, event: &str, args: MultiValue) -> bool {
        let Ok(handlers_tbl) = self.lua.globals().get::<Table>("__karma_handlers") else {
            return true;
        };
        let Ok(list) = handlers_tbl.get::<Table>(event) else {
            return true;
        };
        let mut allowed = true;
        let len = list.raw_len();
        for idx in 1..=len {
            let Ok(func) = list.raw_get::<Function>(idx) else {
                continue;
            };
            self.reset_budget();
            match func.call::<Value>(args.clone()) {
                Ok(Value::Boolean(false)) => {
                    allowed = false;
                }
                Ok(_) => {}
                Err(e) => {
                    self.log_err(&format!("[lua] error in on('{event}') handler #{idx}: {e}"));
                }
            }
        }
        allowed
    }

    /// Fires `on("playerJoin", player, is_new)`.
    pub fn emit_player_join(&self, player: &LivePlayer, is_new: bool) {
        if let Ok(pt) = player_to_lua_table(&self.lua, player) {
            let args = MultiValue::from_vec(vec![Value::Table(pt), Value::Boolean(is_new)]);
            let _ = self.emit_handlers("playerJoin", args);
        }
    }

    /// Fires `on("playerLeave", player, reason)`.
    pub fn emit_player_leave(&self, player: &LivePlayer, reason: &str) {
        if let Ok(pt) = player_to_lua_table(&self.lua, player)
            && let Ok(rs) = self.lua.create_string(reason)
        {
            let args = MultiValue::from_vec(vec![Value::Table(pt), Value::String(rs)]);
            let _ = self.emit_handlers("playerLeave", args);
        }
    }

    /// Fires `on("chatMessage", player, text)`. Returns `false` if any listener cancelled broadcast.
    pub fn emit_chat_message(&self, player: &LivePlayer, text: &str) -> bool {
        if let Ok(pt) = player_to_lua_table(&self.lua, player)
            && let Ok(ts) = self.lua.create_string(text)
        {
            let args = MultiValue::from_vec(vec![Value::Table(pt), Value::String(ts)]);
            return self.emit_handlers("chatMessage", args);
        }
        true
    }

    /// Fires `on("playerMove", player)`.
    pub fn emit_player_move(&self, player: &LivePlayer) {
        if let Ok(pt) = player_to_lua_table(&self.lua, player) {
            let args = MultiValue::from_vec(vec![Value::Table(pt)]);
            let _ = self.emit_handlers("playerMove", args);
        }
    }

    /// Fires `on("playerDeath", player)`.
    pub fn emit_player_death(&self, player: &LivePlayer) {
        if let Ok(pt) = player_to_lua_table(&self.lua, player) {
            let args = MultiValue::from_vec(vec![Value::Table(pt)]);
            let _ = self.emit_handlers("playerDeath", args);
        }
    }

    /// Fires `on("vehicleEnter", player, veh_model)`.
    pub fn emit_vehicle_enter(&self, player: &LivePlayer, veh_model: u64) {
        if let Ok(pt) = player_to_lua_table(&self.lua, player) {
            let args = MultiValue::from_vec(vec![Value::Table(pt), Value::Integer(veh_model as i64)]);
            let _ = self.emit_handlers("vehicleEnter", args);
        }
    }

    /// Fires `on("tick", dt_secs)` once per second.
    pub fn emit_tick(&self, dt_secs: f64) {
        let args = MultiValue::from_vec(vec![Value::Number(dt_secs)]);
        let _ = self.emit_handlers("tick", args);
    }

    /// Dispatches a `/command args...` invocation to `commands.register` and `on("command", ...)`.
    /// Returns `true` if a registered command handled it.
    pub fn dispatch_command(
        &self,
        player: &LivePlayer,
        raw_cmd: &str,
        args_slice: &[String],
    ) -> bool {
        let cmd = raw_cmd.trim().trim_start_matches('/').to_ascii_lowercase();
        if cmd.is_empty() {
            return false;
        }
        let Ok(pt) = player_to_lua_table(&self.lua, player) else {
            return false;
        };
        let Ok(args_tbl) = self.lua.create_table() else {
            return false;
        };
        for (i, arg) in args_slice.iter().enumerate() {
            let _ = args_tbl.raw_set(i + 1, arg.as_str());
        }

        let mut handled = false;
        if let Ok(cmds_tbl) = self.lua.globals().get::<Table>("__karma_commands")
            && let Ok(entry) = cmds_tbl.get::<Table>(cmd.as_str())
            && let Ok(func) = entry.get::<Function>("handler")
        {
            handled = true;
            self.reset_budget();
            if let Err(e) = func.call::<Value>((pt.clone(), args_tbl.clone(), cmd.as_str())) {
                self.log_err(&format!("[lua] error in command '/{cmd}': {e}"));
                if let Ok(mut sh) = self.shared.lock() {
                    sh.actions.push(ServerAction::Chat {
                        target_id: player.id,
                        sender: "Server".to_owned(),
                        text: format!("Command /{cmd} failed (see server log)."),
                        system: true,
                    });
                }
            }
        }

        if let Ok(cmd_str) = self.lua.create_string(&cmd) {
            let ev_args = MultiValue::from_vec(vec![
                Value::Table(pt),
                Value::String(cmd_str),
                Value::Table(args_tbl),
            ]);
            let _ = self.emit_handlers("command", ev_args);
        }
        handled
    }
}

fn is_safe_relative_entry(entry: &str) -> bool {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return false;
    }
    let p = Path::new(trimmed);
    if p.is_absolute() {
        return false;
    }
    for comp in p.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => return false,
        }
    }
    true
}

fn build_sandboxed_vm(
    shared: &Arc<Mutex<ServerShared>>,
    counter: &Arc<AtomicU32>,
    instruction_limit: u32,
    memory_limit_bytes: usize,
    started_at: Instant,
) -> Result<Lua> {
    build_sandboxed_vm_inner(
        shared,
        counter,
        instruction_limit,
        memory_limit_bytes,
        started_at,
    )
    .map_err(|e| anyhow!("initializing sandboxed Lua 5.4 VM: {e}"))
}

fn build_sandboxed_vm_inner(
    shared: &Arc<Mutex<ServerShared>>,
    counter: &Arc<AtomicU32>,
    instruction_limit: u32,
    memory_limit_bytes: usize,
    started_at: Instant,
) -> LuaResult<Lua> {
    // Base library is always loaded; deliberately omit StdLib::IO, StdLib::OS, StdLib::DEBUG
    // so scripts cannot access host filesystem, spawn processes, or inspect internal VM state.
    let libs = StdLib::COROUTINE
        | StdLib::TABLE
        | StdLib::STRING
        | StdLib::UTF8
        | StdLib::MATH
        | StdLib::PACKAGE;
    let lua = Lua::new_with(libs, LuaOptions::default())?;
    // `v4.2.9` (`P0-12`): Enforce VM heap ceiling so malicious/buggy Lua scripts cannot OOM the server.
    lua.set_memory_limit(memory_limit_bytes)?;

    // Install per-invocation instruction-count guard so runaway/infinite loops abort safely.
    let hook_counter = Arc::clone(counter);
    let _ = lua.set_hook(
        HookTriggers::new().every_nth_instruction(HOOK_STEP_INSTRUCTIONS),
        move |_lua, _debug| {
            let prev = hook_counter.fetch_add(HOOK_STEP_INSTRUCTIONS, Ordering::Relaxed);
            if prev.saturating_add(HOOK_STEP_INSTRUCTIONS) > instruction_limit {
                return Err(mlua::Error::RuntimeError(format!(
                    "Lua instruction limit ({instruction_limit}) exceeded"
                )));
            }
            Ok(VmState::Continue)
        },
    );

    let g = lua.globals();
    // Strip all filesystem / dynamic-library escape hatches from BASE & PACKAGE.
    g.set("dofile", Value::Nil)?;
    g.set("loadfile", Value::Nil)?;
    g.set("io", Value::Nil)?;
    g.set("debug", Value::Nil)?;
    // `v4.2.9` (`P0-12`): Wrap global `load()` to enforce text-only `"t"` mode and reject `\x1b` bytecode!
    if let Ok(orig_load) = g.get::<Function>("load") {
        let safe_load = lua.create_function(
            move |_lua,
                  (chunk, chunkname, mode, env): (
                Value,
                Option<Value>,
                Option<String>,
                Option<Value>,
            )| {
                if let Value::String(ref s) = chunk {
                    if s.as_bytes().starts_with(b"\x1b") {
                        return Err(mlua::Error::RuntimeError(
                            "binary Lua bytecode is disallowed in sandbox".into(),
                        ));
                    }
                } else if !matches!(chunk, Value::Function(_)) {
                    return Err(mlua::Error::RuntimeError(
                        "load() chunk must be a text string or reader function".into(),
                    ));
                }
                if let Some(ref m) = mode
                    && m.contains('b')
                {
                    return Err(mlua::Error::RuntimeError(
                        "binary mode ('b') is disallowed in sandboxed load()".into(),
                    ));
                }
                match env {
                    Some(env_val) => {
                        orig_load.call::<MultiValue>((chunk, chunkname, "t", env_val))
                    }
                    None => orig_load.call::<MultiValue>((chunk, chunkname, "t")),
                }
            },
        )?;
        g.set("load", safe_load)?;
    }
    if let Ok(pkg) = g.get::<Table>("package") {
        pkg.set("loadlib", Value::Nil)?;
        pkg.set("cpath", "")?;
        pkg.set("path", "")?;
        if let Ok(searchers) = pkg.get::<Table>("searchers") {
            // Keep only searcher #1 (package.preload); strip filesystem & C-library loaders.
            let len = searchers.raw_len();
            for i in 2..=len {
                let _ = searchers.raw_set(i, Value::Nil);
            }
        }
    }

    // Provide a minimal safe `os` table (time/clock/difftime ONLY — NO execute/remove/exit/getenv).
    let safe_os = lua.create_table()?;
    safe_os.set(
        "time",
        lua.create_function(|_, ()| Ok(unix_now_secs()))?,
    )?;
    safe_os.set(
        "clock",
        lua.create_function(move |_, ()| Ok(started_at.elapsed().as_secs_f64()))?,
    )?;
    safe_os.set(
        "difftime",
        lua.create_function(|_, (t2, t1): (f64, f64)| Ok(t2 - t1))?,
    )?;
    g.set("os", safe_os)?;

    // Global JOAAT hash helper for model names.
    g.set(
        "joaat",
        lua.create_function(|_, name: String| Ok(joaat_hash(&name)))?,
    )?;

    // Internal registries for event handlers and slash commands.
    g.set("__karma_handlers", lua.create_table()?)?;
    g.set("__karma_commands", lua.create_table()?)?;

    // `on(event, fn)`
    g.set(
        "on",
        lua.create_function(|lua, (event, func): (String, Function)| {
            let handlers: Table = lua.globals().get("__karma_handlers")?;
            let list: Table = match handlers.get::<Value>(event.as_str())? {
                Value::Table(t) => t,
                _ => {
                    let t = lua.create_table()?;
                    handlers.set(event.as_str(), t.clone())?;
                    t
                }
            };
            let next_idx = list.raw_len() + 1;
            list.raw_set(next_idx, func)?;
            Ok(())
        })?,
    )?;

    register_players_api(&lua, &g, shared)?;
    register_inventory_api(&lua, &g, shared)?;
    register_vehicles_api(&lua, &g, shared)?;
    register_world_api(&lua, &g, shared)?;
    register_commands_api(&lua, &g)?;
    register_db_api(&lua, &g, shared)?;
    register_server_api(&lua, &g, shared)?;

    Ok(lua)
}

fn register_players_api(
    lua: &Lua,
    globals: &Table,
    shared: &Arc<Mutex<ServerShared>>,
) -> LuaResult<()> {
    let tbl = lua.create_table()?;

    // players.all()
    let sh = Arc::clone(shared);
    tbl.set(
        "all",
        lua.create_function(move |lua, ()| {
            let guard = lock_shared(&sh)?;
            let out = lua.create_table()?;
            let mut list: Vec<&LivePlayer> = guard.players.values().collect();
            list.sort_by_key(|p| p.id);
            for (i, p) in list.into_iter().enumerate() {
                out.raw_set(i + 1, player_to_lua_table(lua, p)?)?;
            }
            Ok(out)
        })?,
    )?;

    // players.get(id)
    let sh = Arc::clone(shared);
    tbl.set(
        "get",
        lua.create_function(move |lua, id: u32| {
            let guard = lock_shared(&sh)?;
            match guard.players.get(&id) {
                Some(p) => Ok(Value::Table(player_to_lua_table(lua, p)?)),
                None => Ok(Value::Nil),
            }
        })?,
    )?;

    // players.kick(id, reason)
    let sh = Arc::clone(shared);
    tbl.set(
        "kick",
        lua.create_function(move |_, (id, reason): (u32, Option<String>)| {
            let mut guard = lock_shared(&sh)?;
            guard.actions.push(ServerAction::Kick {
                target_id: id,
                reason: reason.unwrap_or_else(|| "Kicked by server".to_owned()),
            });
            Ok(())
        })?,
    )?;

    // players.ban(id, reason)
    let sh = Arc::clone(shared);
    tbl.set(
        "ban",
        lua.create_function(move |_, (id, reason): (u32, Option<String>)| {
            let mut guard = lock_shared(&sh)?;
            guard.actions.push(ServerAction::Ban {
                target_id: id,
                reason: reason.unwrap_or_else(|| "Banned by server".to_owned()),
            });
            Ok(())
        })?,
    )?;

    // players.notify(id, title, body)
    let sh = Arc::clone(shared);
    tbl.set(
        "notify",
        lua.create_function(move |_, (id, title, body): (u32, String, String)| {
            let mut guard = lock_shared(&sh)?;
            guard.actions.push(ServerAction::Notify {
                target_id: id,
                title,
                body,
            });
            Ok(())
        })?,
    )?;

    // players.chat(id, text)
    let sh = Arc::clone(shared);
    tbl.set(
        "chat",
        lua.create_function(move |_, (id, text): (u32, String)| {
            let mut guard = lock_shared(&sh)?;
            guard.actions.push(ServerAction::Chat {
                target_id: id,
                sender: "Server".to_owned(),
                text,
                system: true,
            });
            Ok(())
        })?,
    )?;

    // players.broadcast(text)
    let sh = Arc::clone(shared);
    tbl.set(
        "broadcast",
        lua.create_function(move |_, text: String| {
            let mut guard = lock_shared(&sh)?;
            guard.actions.push(ServerAction::Chat {
                target_id: 0,
                sender: "Server".to_owned(),
                text,
                system: true,
            });
            Ok(())
        })?,
    )?;

    // players.teleport(id, x, y, z)
    let sh = Arc::clone(shared);
    tbl.set(
        "teleport",
        lua.create_function(move |_, (id, x, y, z): (u32, f32, f32, f32)| {
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return Err(mlua::Error::RuntimeError(
                    "teleport coordinates must be finite".into(),
                ));
            }
            let mut guard = lock_shared(&sh)?;
            if let Some(p) = guard.players.get_mut(&id) {
                p.pos = [x, y, z];
            }
            guard.actions.push(ServerAction::Teleport {
                target_id: id,
                pos: [x, y, z],
            });
            Ok(())
        })?,
    )?;

    // players.get_money(id) -> (cash, bank)
    let sh = Arc::clone(shared);
    tbl.set(
        "get_money",
        lua.create_function(move |_, id: u32| {
            let guard = lock_shared(&sh)?;
            match guard.players.get(&id) {
                Some(p) => Ok((p.cash, p.bank)),
                None => Ok((0i64, 0i64)),
            }
        })?,
    )?;

    // players.set_money(id, cash, bank)
    let sh = Arc::clone(shared);
    tbl.set(
        "set_money",
        lua.create_function(move |_, (id, cash, bank): (u32, i64, Option<i64>)| {
            let mut guard = lock_shared(&sh)?;
            let next_cash = cash.max(0);
            let (uid, next_bank) = match guard.players.get_mut(&id) {
                Some(p) => {
                    let nb = bank.unwrap_or(p.bank).max(0);
                    p.cash = next_cash;
                    p.bank = nb;
                    (p.uid.clone(), nb)
                }
                None => return Ok(false),
            };
            guard
                .db
                .set_player_money(&uid, next_cash, next_bank)
                .map_err(to_lua_err)?;
            guard.actions.push(ServerAction::SetCash {
                target_id: id,
                cash: next_cash,
                bank: next_bank,
            });
            Ok(true)
        })?,
    )?;

    // players.give_money(id, delta) -> (cash, bank)
    let sh = Arc::clone(shared);
    tbl.set(
        "give_money",
        lua.create_function(move |_, (id, delta): (u32, i64)| {
            let mut guard = lock_shared(&sh)?;
            let uid = match guard.players.get(&id) {
                Some(p) => p.uid.clone(),
                None => return Ok((0i64, 0i64)),
            };
            let (cash, bank) = guard
                .db
                .give_player_money(&uid, delta)
                .map_err(to_lua_err)?;
            if let Some(p) = guard.players.get_mut(&id) {
                p.cash = cash;
                p.bank = bank;
            }
            guard.actions.push(ServerAction::SetCash {
                target_id: id,
                cash,
                bank,
            });
            Ok((cash, bank))
        })?,
    )?;

    globals.set("players", tbl)?;
    Ok(())
}

fn register_inventory_api(
    lua: &Lua,
    globals: &Table,
    shared: &Arc<Mutex<ServerShared>>,
) -> LuaResult<()> {
    let tbl = lua.create_table()?;

    // inventory.list(uid)
    let sh = Arc::clone(shared);
    tbl.set(
        "list",
        lua.create_function(move |lua, uid: String| {
            let guard = lock_shared(&sh)?;
            let items = guard.db.inventory_list(&uid).map_err(to_lua_err)?;
            let out = lua.create_table()?;
            for (i, item) in items.into_iter().enumerate() {
                out.raw_set(i + 1, inventory_item_to_lua(lua, &item)?)?;
            }
            Ok(out)
        })?,
    )?;

    // inventory.count(uid, item)
    let sh = Arc::clone(shared);
    tbl.set(
        "count",
        lua.create_function(move |_, (uid, item): (String, String)| {
            let guard = lock_shared(&sh)?;
            guard.db.inventory_count(&uid, &item).map_err(to_lua_err)
        })?,
    )?;

    // inventory.add(uid, item, label, qty, meta)
    let sh = Arc::clone(shared);
    tbl.set(
        "add",
        lua.create_function(
            move |lua,
                  (uid, item, label, qty, meta): (
                String,
                String,
                Option<String>,
                i64,
                Option<Value>,
            )| {
                let meta_json = match meta {
                    None | Some(Value::Nil) => "{}".to_owned(),
                    Some(Value::String(s)) => s.to_str()?.to_owned(),
                    Some(other) => {
                        let jv: serde_json::Value = lua.from_value(other)?;
                        serde_json::to_string(&jv).unwrap_or_else(|_| "{}".to_owned())
                    }
                };
                let eff_label = label.unwrap_or_else(|| item.clone());
                let mut guard = lock_shared(&sh)?;
                guard
                    .db
                    .inventory_add(&uid, &item, &eff_label, qty, &meta_json)
                    .map_err(to_lua_err)
            },
        )?,
    )?;

    // inventory.remove(uid, item, qty) -> bool
    let sh = Arc::clone(shared);
    tbl.set(
        "remove",
        lua.create_function(move |_, (uid, item, qty): (String, String, i64)| {
            let mut guard = lock_shared(&sh)?;
            guard
                .db
                .inventory_remove(&uid, &item, qty)
                .map_err(to_lua_err)
        })?,
    )?;

    globals.set("inventory", tbl)?;
    Ok(())
}

fn register_vehicles_api(
    lua: &Lua,
    globals: &Table,
    shared: &Arc<Mutex<ServerShared>>,
) -> LuaResult<()> {
    let tbl = lua.create_table()?;

    // vehicles.list(uid)
    let sh = Arc::clone(shared);
    tbl.set(
        "list",
        lua.create_function(move |lua, uid: String| {
            let guard = lock_shared(&sh)?;
            let vehs = guard.db.vehicles_list(&uid).map_err(to_lua_err)?;
            let out = lua.create_table()?;
            for (i, v) in vehs.into_iter().enumerate() {
                out.raw_set(i + 1, vehicle_to_lua(lua, &v)?)?;
            }
            Ok(out)
        })?,
    )?;

    // vehicles.give(uid, model_hash, plate)
    let sh = Arc::clone(shared);
    tbl.set(
        "give",
        lua.create_function(
            move |lua, (uid, model_val, plate, garage): (String, Value, Option<String>, Option<String>)| {
                let model_hash = lua_value_to_model_hash(&model_val).ok_or_else(|| {
                    mlua::Error::RuntimeError("invalid vehicle model_hash".into())
                })?;
                let mut guard = lock_shared(&sh)?;
                let rec = guard
                    .db
                    .vehicles_give(
                        &uid,
                        u64::from(model_hash),
                        plate.as_deref().unwrap_or(""),
                        garage.as_deref().unwrap_or("main"),
                    )
                    .map_err(to_lua_err)?;
                vehicle_to_lua(lua, &rec)
            },
        )?,
    )?;

    // vehicles.spawn(id, model_hash, x, y, z [, heading])
    let sh = Arc::clone(shared);
    tbl.set(
        "spawn",
        lua.create_function(
            move |_,
                  (id, model_val, x, y, z, heading): (
                u32,
                Value,
                Option<f32>,
                Option<f32>,
                Option<f32>,
                Option<f32>,
            )| {
                let model_hash = lua_value_to_model_hash(&model_val).ok_or_else(|| {
                    mlua::Error::RuntimeError("invalid vehicle model_hash".into())
                })?;
                let mut guard = lock_shared(&sh)?;
                let (default_pos, default_hdg) = guard
                    .players
                    .get(&id)
                    .map(|p| {
                        let rad = p.heading.to_radians();
                        (
                            [p.pos[0] - rad.sin() * 3.5, p.pos[1] + rad.cos() * 3.5, p.pos[2]],
                            p.heading,
                        )
                    })
                    .unwrap_or(([0.0, 0.0, 0.0], 0.0));
                let pos = [
                    x.unwrap_or(default_pos[0]),
                    y.unwrap_or(default_pos[1]),
                    z.unwrap_or(default_pos[2]),
                ];
                let hdg = heading.unwrap_or(default_hdg);
                if !pos[0].is_finite()
                    || !pos[1].is_finite()
                    || !pos[2].is_finite()
                    || !hdg.is_finite()
                {
                    return Err(mlua::Error::RuntimeError(
                        "vehicle spawn coordinates and heading must be finite".into(),
                    ));
                }
                guard.actions.push(ServerAction::SpawnVehicle {
                    target_id: id,
                    model_hash,
                    pos,
                    heading_deg: hdg,
                });
                Ok(true)
            },
        )?,
    )?;

    globals.set("vehicles", tbl)?;
    Ok(())
}

fn register_world_api(
    lua: &Lua,
    globals: &Table,
    shared: &Arc<Mutex<ServerShared>>,
) -> LuaResult<()> {
    let tbl = lua.create_table()?;

    // world.set_weather(name_or_idx)
    let sh = Arc::clone(shared);
    tbl.set(
        "set_weather",
        lua.create_function(move |_, val: Value| {
            let idx = match val {
                Value::Integer(n) if (0..=32).contains(&n) => n as i16,
                Value::Number(f) if f.is_finite() && (0.0..=32.0).contains(&f) => f as i16,
                Value::String(s) => weather_name_to_idx(&s.to_str()?).ok_or_else(|| {
                    mlua::Error::RuntimeError("unknown weather name".into())
                })?,
                _ => {
                    return Err(mlua::Error::RuntimeError(
                        "weather must be an index (0..32) or weather name".into(),
                    ));
                }
            };
            let mut guard = lock_shared(&sh)?;
            guard.world.weather_idx = idx;
            guard.world.snow_active = matches!(idx, 10..=13);
            guard.world.rain_level = match idx {
                6 => 0.65,
                7 => 0.95,
                _ => 0.0,
            };
            let w = guard.world;
            guard.actions.push(ServerAction::SyncWorld {
                weather_idx: w.weather_idx,
                hour: w.hour,
                minute: w.minute,
            });
            Ok(idx)
        })?,
    )?;

    // world.get_weather() -> weather_idx (-1 if unset)
    let sh = Arc::clone(shared);
    tbl.set(
        "get_weather",
        lua.create_function(move |_, ()| {
            let guard = lock_shared(&sh)?;
            Ok(guard.world.weather_idx)
        })?,
    )?;

    // world.set_time(h, m)
    let sh = Arc::clone(shared);
    tbl.set(
        "set_time",
        lua.create_function(move |_, (hour, minute): (i64, Option<i64>)| {
            let h = hour.clamp(0, 23) as i8;
            let m = minute.unwrap_or(0).clamp(0, 59) as i8;
            let mut guard = lock_shared(&sh)?;
            guard.world.hour = h;
            guard.world.minute = m;
            let w = guard.world;
            guard.actions.push(ServerAction::SyncWorld {
                weather_idx: w.weather_idx,
                hour: w.hour,
                minute: w.minute,
            });
            Ok((h, m))
        })?,
    )?;

    // world.get_time() -> (hour, minute, clock_paused)
    let sh = Arc::clone(shared);
    tbl.set(
        "get_time",
        lua.create_function(move |_, ()| {
            let guard = lock_shared(&sh)?;
            Ok((guard.world.hour, guard.world.minute, guard.world.clock_paused))
        })?,
    )?;

    globals.set("world", tbl)?;
    Ok(())
}

fn register_commands_api(lua: &Lua, globals: &Table) -> LuaResult<()> {
    let tbl = lua.create_table()?;

    // commands.register(name, help, fn)
    tbl.set(
        "register",
        lua.create_function(|lua, (name, help, handler): (String, String, Function)| {
            let norm = name.trim().trim_start_matches('/').to_ascii_lowercase();
            if norm.is_empty() {
                return Err(mlua::Error::RuntimeError("command name cannot be empty".into()));
            }
            let cmds: Table = lua.globals().get("__karma_commands")?;
            let entry = lua.create_table()?;
            entry.set("name", norm.as_str())?;
            entry.set("help", help)?;
            entry.set("handler", handler)?;
            cmds.set(norm.as_str(), entry)?;
            Ok(())
        })?,
    )?;

    // commands.list() -> array of { name, help } sorted alphabetically
    tbl.set(
        "list",
        lua.create_function(|lua, ()| {
            let cmds: Table = lua.globals().get("__karma_commands")?;
            let mut rows: Vec<(String, String)> = Vec::new();
            for pair in cmds.pairs::<String, Table>() {
                let (k, entry) = pair?;
                let help: String = entry.get("help").unwrap_or_default();
                rows.push((k, help));
            }
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            let out = lua.create_table()?;
            for (idx, (name, help)) in rows.into_iter().enumerate() {
                let row = lua.create_table()?;
                row.set("name", name)?;
                row.set("help", help)?;
                out.raw_set(idx + 1, row)?;
            }
            Ok(out)
        })?,
    )?;

    globals.set("commands", tbl)?;
    Ok(())
}

fn register_db_api(
    lua: &Lua,
    globals: &Table,
    shared: &Arc<Mutex<ServerShared>>,
) -> LuaResult<()> {
    let tbl = lua.create_table()?;

    // db.get(ns, key)
    let sh = Arc::clone(shared);
    tbl.set(
        "get",
        lua.create_function(move |lua, (ns, key): (String, String)| {
            let guard = lock_shared(&sh)?;
            let Some(raw) = guard.db.kv_get(&ns, &key).map_err(to_lua_err)? else {
                return Ok(Value::Nil);
            };
            match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(jv) => lua.to_value(&jv),
                Err(_) => Ok(Value::String(lua.create_string(&raw)?)),
            }
        })?,
    )?;

    // db.set(ns, key, val)
    let sh = Arc::clone(shared);
    tbl.set(
        "set",
        lua.create_function(move |lua, (ns, key, val): (String, String, Value)| {
            let mut guard = lock_shared(&sh)?;
            if matches!(val, Value::Nil) {
                guard.db.kv_delete(&ns, &key).map_err(to_lua_err)?;
                return Ok(());
            }
            let jv: serde_json::Value = lua.from_value(val)?;
            let raw = serde_json::to_string(&jv).map_err(to_lua_err)?;
            guard.db.kv_set(&ns, &key, &raw).map_err(to_lua_err)?;
            Ok(())
        })?,
    )?;

    globals.set("db", tbl)?;
    Ok(())
}

fn register_server_api(
    lua: &Lua,
    globals: &Table,
    shared: &Arc<Mutex<ServerShared>>,
) -> LuaResult<()> {
    let tbl = lua.create_table()?;

    // server.log(msg)
    let sh = Arc::clone(shared);
    tbl.set(
        "log",
        lua.create_function(move |_, msg: String| {
            let formatted = format!("[lua] {msg}");
            println!("{formatted}");
            if let Ok(mut guard) = sh.lock() {
                guard.push_log(formatted);
            }
            Ok(())
        })?,
    )?;

    // server.info()
    let sh = Arc::clone(shared);
    tbl.set(
        "info",
        lua.create_function(move |lua, ()| {
            let guard = lock_shared(&sh)?;
            let info = lua.create_table()?;
            info.set("name", guard.server_name.as_str())?;
            info.set("description", guard.description.as_str())?;
            info.set("tags", guard.tags.as_str())?;
            info.set("max_players", guard.max_players)?;
            info.set("player_count", guard.players.len())?;
            info.set("version", guard.version.as_str())?;
            let res_tbl = lua.create_table()?;
            for (i, r) in guard.loaded_resources.iter().enumerate() {
                res_tbl.raw_set(i + 1, r.name.as_str())?;
            }
            info.set("resources", res_tbl)?;
            Ok(info)
        })?,
    )?;

    globals.set("server", tbl)?;
    Ok(())
}

fn player_to_lua_table(lua: &Lua, p: &LivePlayer) -> LuaResult<Table> {
    let t = lua.create_table()?;
    t.set("id", p.id)?;
    t.set("uid", p.uid.as_str())?;
    t.set("name", p.name.as_str())?;
    t.set("role", p.role.as_str())?;
    t.set("cash", p.cash)?;
    t.set("bank", p.bank)?;
    t.set("xp", p.xp)?;
    t.set("level", p.level)?;
    t.set("x", p.pos[0])?;
    t.set("y", p.pos[1])?;
    t.set("z", p.pos[2])?;
    t.set("heading", p.heading)?;
    t.set("in_vehicle", p.in_vehicle)?;
    t.set("veh_model", p.veh_model as i64)?;
    t.set("dead", p.dead)?;
    Ok(t)
}

fn inventory_item_to_lua(lua: &Lua, item: &InventoryItem) -> LuaResult<Table> {
    let t = lua.create_table()?;
    t.set("item_id", item.item_id.as_str())?;
    t.set("label", item.label.as_str())?;
    t.set("qty", item.qty)?;
    match serde_json::from_str::<serde_json::Value>(&item.metadata_json) {
        Ok(jv) => t.set("metadata", lua.to_value(&jv)?)?,
        Err(_) => t.set("metadata", item.metadata_json.as_str())?,
    }
    t.set("updated_at", item.updated_at)?;
    Ok(t)
}

fn vehicle_to_lua(lua: &Lua, v: &VehicleRecord) -> LuaResult<Table> {
    let t = lua.create_table()?;
    t.set("veh_uid", v.veh_uid.as_str())?;
    t.set("owner_uid", v.owner_uid.as_str())?;
    t.set("model_hash", v.model_hash as i64)?;
    t.set("plate", v.plate.as_str())?;
    t.set("primary_rgb", v.primary_rgb)?;
    t.set("secondary_rgb", v.secondary_rgb)?;
    t.set("stored", v.stored)?;
    t.set("garage_name", v.garage_name.as_str())?;
    t.set("pos_x", v.pos_x)?;
    t.set("pos_y", v.pos_y)?;
    t.set("pos_z", v.pos_z)?;
    Ok(t)
}

fn lua_value_to_model_hash(val: &Value) -> Option<u32> {
    match val {
        Value::Integer(n) if *n > 0 => Some(*n as u32),
        Value::Number(f) if f.is_finite() && *f > 0.0 => Some(*f as u32),
        Value::String(s) => s.to_str().ok().and_then(|st| parse_or_hash_model(&st)),
        _ => None,
    }
}

fn lock_shared(shared: &Arc<Mutex<ServerShared>>) -> LuaResult<std::sync::MutexGuard<'_, ServerShared>> {
    shared
        .lock()
        .map_err(|_| mlua::Error::RuntimeError("server state mutex poisoned".into()))
}

fn to_lua_err(err: impl std::fmt::Display) -> mlua::Error {
    mlua::Error::RuntimeError(err.to_string())
}
