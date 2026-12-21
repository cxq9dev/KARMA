//! Headless dedicated multiplayer server for KARMA Online (`v4.2.0`).
//!
//! Combines an authoritative UDP `MYCP v3` session loop, master-list heartbeats into
//! `karma-relay`, embedded WAL-mode SQLite persistence (`rusqlite` bundled), and a
//! sandboxed Lua 5.4 resource runtime (`mlua` vendored).

pub mod config;
pub mod db;
pub mod lua_rt;
pub mod net;
pub mod state;

pub use config::{
    DEFAULT_BIND_ADDR, DEFAULT_MASTER_RELAYS, SERVER_VERSION, ServerConfig, TrainerMenuPolicy,
};
pub use db::{InventoryItem, PlayerRecord, ServerDb, VehicleRecord};
pub use lua_rt::LuaRuntime;
pub use net::{
    ConsoleCommand, DedicatedServerHandle, ServerStatusSnapshot, parse_console_command,
};
pub use state::{
    LivePlayer, ResourceMeta, ServerAction, ServerShared, ServerWorldState, fallback_player_uid,
    joaat_hash, parse_or_hash_model, weather_idx_to_name, weather_name_to_idx,
};
