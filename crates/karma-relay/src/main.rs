//! Standalone CLI binary for the 6-Character Room-Code UDP Rendezvous & Transparent Relay Server.

use std::env;
use std::process;
use std::thread;
use std::time::Duration;

use karma_mp_proto::{DEFAULT_RELAY_PORT, region_id_from_slug, region_slug};
use karma_relay::{RelayConfig, RelayServerHandle};

fn print_usage() {
    println!("karma-relay — MYRL v1 Room-Code Rendezvous, UDP STUN NAT Hole-Punch & Transparent Relay");
    println!();
    println!("USAGE:");
    println!("  karma-relay [OPTIONS]");
    println!();
    println!("OPTIONS:");
    println!("  --bind <ADDR:PORT>             Primary UDP bind address (default: 0.0.0.0:{DEFAULT_RELAY_PORT})");
    println!("  --bind-v6 <ADDR:PORT>          Optional secondary IPv6 UDP bind address (e.g. [::]:{DEFAULT_RELAY_PORT})");
    println!("  --region <SLUG>                Region tag: us-east | eu-central | sa | ap-east | custom (default: custom)");
    println!("  --stun-port <PORT>             Optional secondary UDP STUN reflection port for single-VPS NAT classification (0=off)");
    println!("  --max-rooms <N>                Maximum concurrent rooms (default: 64)");
    println!("  --max-rooms-per-ip <N>         Maximum concurrent rooms per source IP (default: 4, 0=unlimited)");
    println!("  --peer-timeout-secs <S>        Idle peer eviction timeout in seconds (default: 60)");
    println!("  --empty-room-timeout-secs <S>  Empty room retention timeout in seconds (default: 300)");
    println!("  --max-pps-per-ip <N>           Per-endpoint packets/sec rate limit (default: 1200, 0=off)");
    println!("  --max-unauth-pps-per-ip <N>    Per-IP unauth STUN/Ping/List/Create rate limit (default: 25, 0=off)");
    println!("  --metrics-interval-secs <S>    Metrics log interval in seconds (default: 30, 0=off)");
    println!("  -h, --help                     Show this help message");
}

fn parse_args() -> Result<RelayConfig, String> {
    let mut cfg = RelayConfig {
        metrics_log_interval: Some(Duration::from_secs(30)),
        ..RelayConfig::default()
    };
    let mut stun_port: u16 = 0;
    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "-h" | "--help" => {
                print_usage();
                process::exit(0);
            }
            "--bind" => {
                i += 1;
                cfg.bind_addr = args
                    .get(i)
                    .ok_or_else(|| "--bind requires an argument".to_owned())?
                    .clone();
            }
            "--bind-v6" => {
                i += 1;
                cfg.bind_v6_addr = Some(
                    args.get(i)
                        .ok_or_else(|| "--bind-v6 requires an argument".to_owned())?
                        .clone(),
                );
            }
            "--region" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| "--region requires a region slug".to_owned())?;
                cfg.region_id = region_id_from_slug(raw);
            }
            "--stun-port" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| "--stun-port requires a port number".to_owned())?;
                stun_port = raw
                    .parse::<u16>()
                    .map_err(|_| format!("invalid --stun-port value: {raw}"))?;
            }
            "--max-rooms" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| "--max-rooms requires a number".to_owned())?;
                cfg.max_rooms = raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --max-rooms value: {raw}"))?;
            }
            "--max-rooms-per-ip" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| "--max-rooms-per-ip requires a number".to_owned())?;
                cfg.max_rooms_per_ip = raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --max-rooms-per-ip value: {raw}"))?;
            }
            "--peer-timeout-secs" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| "--peer-timeout-secs requires a number".to_owned())?;
                let secs = raw
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --peer-timeout-secs value: {raw}"))?;
                cfg.peer_timeout = Duration::from_secs(secs.max(1));
            }
            "--empty-room-timeout-secs" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| "--empty-room-timeout-secs requires a number".to_owned())?;
                let secs = raw
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --empty-room-timeout-secs value: {raw}"))?;
                cfg.empty_room_timeout = Duration::from_secs(secs);
            }
            "--max-pps-per-ip" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| "--max-pps-per-ip requires a number".to_owned())?;
                cfg.max_packets_per_sec_per_ip = raw
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --max-pps-per-ip value: {raw}"))?;
            }
            "--max-unauth-pps-per-ip" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| "--max-unauth-pps-per-ip requires a number".to_owned())?;
                cfg.max_unauth_pps_per_ip = raw
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --max-unauth-pps-per-ip value: {raw}"))?;
            }
            "--metrics-interval-secs" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| "--metrics-interval-secs requires a number".to_owned())?;
                let secs = raw
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --metrics-interval-secs value: {raw}"))?;
                cfg.metrics_log_interval = if secs == 0 {
                    None
                } else {
                    Some(Duration::from_secs(secs))
                };
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    if stun_port != 0 {
        let host = cfg
            .bind_addr
            .rsplit_once(':')
            .map_or("0.0.0.0", |(h, _)| h);
        cfg.stun_bind_addr = Some(format!("{host}:{stun_port}"));
    }
    Ok(cfg)
}

fn main() {
    let cfg = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            print_usage();
            process::exit(2);
        }
    };

    let max_rooms = cfg.max_rooms;
    let max_rooms_per_ip = cfg.max_rooms_per_ip;
    let max_unauth_pps = cfg.max_unauth_pps_per_ip;
    let peer_timeout_s = cfg.peer_timeout.as_secs();
    let empty_timeout_s = cfg.empty_room_timeout.as_secs();
    let region_label = region_slug(cfg.region_id);
    let handle = match RelayServerHandle::spawn(cfg) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("failed to start karma-relay: {e}");
            process::exit(1);
        }
    };

    println!(
        "[karma-relay] region={} listening on {} (v6={:?}, stun={:?}, max_rooms={}, max_rooms_per_ip={}, unauth_pps_cap={}, peer_timeout={}s, empty_room_timeout={}s)",
        region_label,
        handle.local_addr(),
        handle.local_v6_addr(),
        handle.local_stun_addr(),
        max_rooms,
        max_rooms_per_ip,
        max_unauth_pps,
        peer_timeout_s,
        empty_timeout_s
    );

    // Park main thread cleanly until process termination.
    loop {
        thread::sleep(Duration::from_secs(60));
    }
}
