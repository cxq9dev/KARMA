//! Standalone headless `karma-server` CLI binary with interactive admin console.

use std::env;
use std::io::{self, BufRead};
use std::path::PathBuf;
use std::process;
use std::thread;
use std::time::Duration;

use karma_server::{
    ConsoleCommand, DedicatedServerHandle, SERVER_VERSION, ServerConfig, parse_console_command,
};

fn print_usage() {
    println!("karma-server v{SERVER_VERSION} — Dedicated Multiplayer Server (SQLite + Lua 5.4)");
    println!();
    println!("USAGE:");
    println!("  karma-server [OPTIONS]");
    println!();
    println!("OPTIONS:");
    println!("  --config <PATH>    Path to server.toml (default: server.toml; auto-created if missing)");
    println!("  -h, --help         Show this help message");
    println!();
    println!("CONSOLE COMMANDS (stdin):");
    println!("  status | players | say <msg> | weather <name|0..32> | time <h> [m] | traffic <normal|empty> | pvp <on|off> | fairplay <on|off> | trainer <everyone|admins|off>");
    println!("  kick <id> [reason] | ban <uid|id|name> [reason] | banip <ip|player> [reason] | unbanip <ip> | op/deop <target> | reload | stop");
}

fn parse_config_path() -> Result<PathBuf, String> {
    let mut cfg_path = PathBuf::from("server.toml");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage();
                process::exit(0);
            }
            "--config" => {
                i += 1;
                let p = args
                    .get(i)
                    .ok_or_else(|| "--config requires a file path".to_owned())?;
                cfg_path = PathBuf::from(p);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    Ok(cfg_path)
}

fn main() {
    let cfg_path = match parse_config_path() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {e}");
            print_usage();
            process::exit(2);
        }
    };

    let cfg = match ServerConfig::load_or_create(&cfg_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[karma-server] failed to load {}: {e:#}", cfg_path.display());
            process::exit(1);
        }
    };

    let master_count = cfg.master_relays.len();
    let db_path = cfg.db_path.clone();
    let res_dir = cfg.resources_dir.clone();
    let passworded = !cfg.password.trim().is_empty();

    let handle = match DedicatedServerHandle::spawn(cfg) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("[karma-server] startup failed: {e:#}");
            process::exit(1);
        }
    };

    let snap = handle.status_snapshot();
    println!(
        "[karma-server] v{SERVER_VERSION} listening on {} — '{}' (max_players={}, password={}, relays={}, db='{}', resources='{}' [{}])",
        snap.bind_addr,
        snap.name,
        snap.max_players,
        passworded,
        master_count,
        db_path,
        res_dir,
        snap.loaded_resources.join(", ")
    );
    println!("[karma-server] Type 'status', 'players', 'say <msg>', 'weather <name>', 'time <h> [m]', 'traffic <normal|empty>', 'pvp <on|off>', 'trainer <everyone|admins|off>', 'kick/ban/op/deop', 'reload', or 'stop'.");

    // Interactive console loop; if stdin reaches EOF (headless systemd/docker service), keep running cleanly.
    let stdin = io::stdin();
    let mut line = String::new();
    loop {
        line.clear();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => {
                // Non-interactive service mode (stdin closed): park cleanly while server thread runs.
                while handle.is_running() {
                    thread::sleep(Duration::from_secs(1));
                }
                break;
            }
            Ok(_) => {
                if let Some(cmd) = parse_console_command(&line) {
                    let is_stop = matches!(cmd, ConsoleCommand::Stop);
                    let _ = handle.send_command(cmd);
                    if is_stop {
                        break;
                    }
                } else if !line.trim().is_empty() {
                    println!(
                        "[console] Unknown command. Try: status, players, say, weather, time, traffic, pvp, fairplay, trainer, kick, ban, banip, unbanip, op, deop, reload, stop"
                    );
                }
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(250));
            }
        }
    }

    println!("[karma-server] shutting down cleanly (autosaving SQLite & unregistering)...");
    handle.stop();
}
