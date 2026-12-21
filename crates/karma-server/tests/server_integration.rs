use std::net::UdpSocket;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use karma_mp_proto::{
    ChatPacket, CoopEvent, CoopEventKind, CoopStatePacket, DedicatedAuthReply,
    DedicatedAuthRequest, MAX_UDP_PAYLOAD, PKT_BYE, PKT_CHAT, PKT_EVENT, PKT_HELLO, PKT_STATE,
    PlatformTag, derive_static_room_code_and_hash, ping_relay_ms, query_master_list,
};
use karma_relay::{RelayConfig, RelayServerHandle};
use karma_server::{
    ConsoleCommand, DedicatedServerHandle, LuaRuntime, ServerConfig, ServerDb, ServerShared,
};

fn recv_matching<F, T>(sock: &UdpSocket, timeout: Duration, mut pred: F) -> Option<T>
where
    F: FnMut(&[u8]) -> Option<T>,
{
    let deadline = Instant::now() + timeout;
    let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];
    while Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(Instant::now());
        let _ = sock.set_read_timeout(Some(rem.min(Duration::from_millis(50))));
        if let Ok((n, _)) = sock.recv_from(&mut buf)
            && let Some(hit) = pred(&buf[..n])
        {
            return Some(hit);
        }
    }
    None
}

#[test]
fn config_auto_generates_and_parses_default_toml() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("cfg").join("server.toml");
    assert!(!path.exists());
    let cfg = ServerConfig::load_or_create(&path).expect("load_or_create");
    assert!(path.is_file());
    assert_eq!(cfg.max_players, 32);
    assert_eq!(cfg.master_relays.len(), 3);
    assert_eq!(cfg.password_hash64(), 0);

    let mut cfg2 = cfg.clone();
    cfg2.password = "secret123".into();
    cfg2.max_players = 999;
    cfg2.sanitize();
    assert_eq!(cfg2.max_players, 64);
    assert_ne!(cfg2.password_hash64(), 0);
}

#[test]
fn sqlite_persistence_survives_db_reopen() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("data").join("test_server.db");

    {
        let mut db = ServerDb::open(&db_path).expect("open db");
        assert_eq!(db.schema_version().expect("schema_ver"), 2);

        let (rec, is_new) = db
            .upsert_player_login("uid_alice", "Alice")
            .expect("upsert alice");
        assert!(is_new);
        assert_eq!(rec.cash, 0);

        let (_, is_new_again) = db
            .upsert_player_login("uid_alice", "AliceRenamed")
            .expect("relogin");
        assert!(!is_new_again);

        db.set_player_money("uid_alice", 5_000, 12_500)
            .expect("set money");
        let (c, b) = db.give_player_money("uid_alice", -750).expect("give money");
        assert_eq!((c, b), (4_250, 12_500));

        assert_eq!(
            db.inventory_add("uid_alice", "medkit", "Medkit", 3, r#"{"hp":100}"#)
                .expect("inv add"),
            3
        );
        assert!(
            !db.inventory_remove("uid_alice", "medkit", 5)
                .expect("over-remove rejected")
        );
        assert!(
            db.inventory_remove("uid_alice", "medkit", 1)
                .expect("remove 1")
        );
        assert_eq!(db.inventory_count("uid_alice", "medkit").expect("count"), 2);

        let veh = db
            .vehicles_give("uid_alice", 0x3D7C_6410, "SUNSET1", "downtown")
            .expect("give veh");
        assert_eq!(veh.plate, "SUNSET1");

        db.kv_set("economy", "tax_rate", "0.08").expect("kv set");
        db.set_player_ban("uid_griefer", true, "Exploiting")
            .expect("offline ban");
    }

    // Reopen fresh connection from disk and verify full durability.
    let db = ServerDb::open(&db_path).expect("reopen db");
    let alice = db
        .get_player("uid_alice")
        .expect("get alice")
        .expect("alice exists");
    assert_eq!(alice.display_name, "AliceRenamed");
    assert_eq!(alice.cash, 4_250);
    assert_eq!(alice.bank, 12_500);

    let inv = db.inventory_list("uid_alice").expect("inv list");
    assert_eq!(inv.len(), 1);
    assert_eq!(inv[0].item_id, "medkit");
    assert_eq!(inv[0].qty, 2);

    let vehs = db.vehicles_list("uid_alice").expect("veh list");
    assert_eq!(vehs.len(), 1);
    assert_eq!(vehs[0].plate, "SUNSET1");
    assert_eq!(vehs[0].model_hash, 0x3D7C_6410);

    assert_eq!(
        db.kv_get("economy", "tax_rate").expect("kv get").as_deref(),
        Some("0.08")
    );
    let griefer = db
        .get_player("uid_griefer")
        .expect("get griefer")
        .expect("griefer tombstone exists");
    assert!(griefer.banned);
    assert_eq!(griefer.ban_reason, "Exploiting");
}

#[test]
fn lua_sandbox_blocks_dangerous_globals_and_aborts_infinite_loop() {
    let cfg = ServerConfig::default();
    let db = ServerDb::open_in_memory().expect("in-mem db");
    let shared = Arc::new(Mutex::new(ServerShared::new(&cfg, db)));
    let dir = tempfile::tempdir().expect("tempdir");
    let rt = LuaRuntime::new(Arc::clone(&shared), dir.path(), 25_000).expect("lua rt");

    // Verify all host escape hatches are stripped while safe os.time/math/string remain.
    rt.eval_chunk(
        "sandbox_check",
        r#"
            assert(io == nil, "io must be nil")
            assert(dofile == nil, "dofile must be nil")
            assert(loadfile == nil, "loadfile must be nil")
            assert(debug == nil, "debug must be nil")
            assert(package.loadlib == nil, "package.loadlib must be nil")
            assert(os.execute == nil, "os.execute must be nil")
            assert(os.remove == nil, "os.remove must be nil")
            assert(os.exit == nil, "os.exit must be nil")
            assert(type(os.time()) == "number", "safe os.time() works")
            assert(type(joaat("adder")) == "number", "joaat helper works")
        "#,
    )
    .expect("sandbox assertions pass");

    // Verify infinite loop aborts swiftly under instruction limit without hanging.
    let t0 = Instant::now();
    let res = rt.eval_chunk("runaway_loop", "while true do end");
    assert!(res.is_err(), "infinite loop MUST abort with error");
    assert!(
        t0.elapsed() < Duration::from_secs(2),
        "infinite loop must abort rapidly, took {:?}",
        t0.elapsed()
    );

    // Runtime remains healthy after aborting a runaway script!
    rt.eval_chunk("post_abort_ok", "db.set('test', 'alive', true)")
        .expect("VM remains usable after loop abort");
    let guard = shared.lock().unwrap();
    assert_eq!(
        guard.db.kv_get("test", "alive").unwrap().as_deref(),
        Some("true")
    );
}

#[test]
fn official_example_resources_e2e_udp_and_master_list_heartbeat() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("dedicated.db");
    let resources_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
        .join("server-resources");
    assert!(
        resources_dir.join("freeroam-core").join("server.lua").is_file(),
        "freeroam-core example resource must exist"
    );
    assert!(
        resources_dir.join("rp-starter").join("server.lua").is_file(),
        "rp-starter example resource must exist"
    );

    // 1. Start a local master relay.
    let relay = RelayServerHandle::spawn(RelayConfig {
        bind_addr: "127.0.0.1:0".into(),
        ..RelayConfig::default()
    })
    .expect("spawn relay");
    let relay_addr = relay.local_addr().to_string();

    // 2. Start dedicated server pointing at local relay + official example resources!
    let pass_plain = "ocean2026";
    let pass_hash = derive_static_room_code_and_hash(pass_plain).1;
    let cfg = ServerConfig {
        name: "Integration Freeroam & RP".into(),
        description: "E2E test dedicated server".into(),
        tags: "freeroam,rp,lua".into(),
        bind_addr: "127.0.0.1:0".into(),
        max_players: 48,
        password: pass_plain.into(),
        public: true,
        master_relays: vec![relay_addr.clone()],
        db_path: db_path.to_string_lossy().into_owned(),
        resources_dir: resources_dir.to_string_lossy().into_owned(),
        autosave_secs: 60,
        heartbeat_secs: 5,
        ..ServerConfig::default()
    };
    let srv = DedicatedServerHandle::spawn(cfg).expect("spawn dedicated server");
    let srv_addr = srv.local_addr();

    let snap = srv.status_snapshot();
    assert!(snap.password_protected, "passworded server must report password_protected=true");
    assert!(snap.loaded_resources.contains(&"freeroam-core".to_owned()));
    assert!(snap.loaded_resources.contains(&"rp-starter".to_owned()));

    // 3. Direct ping to dedicated server works + master relay lists it!
    assert!(ping_relay_ms(&srv_addr.to_string(), Duration::from_millis(400)).is_some());
    std::thread::sleep(Duration::from_millis(60));
    let master = query_master_list(&relay_addr, Duration::from_millis(600)).expect("master list");
    assert_eq!(master.len(), 1);
    assert!(master[0].is_dedicated());
    assert!(master[0].has_lua());
    assert!(master[0].has_password());
    assert_eq!(master[0].max_players, 48);
    assert_eq!(master[0].name, "Integration Freeroam & RP");
    assert_eq!(master[0].server_addr, srv_addr.to_string());

    // 4. Client 1 with WRONG password is rejected cleanly.
    let c1 = UdpSocket::bind("127.0.0.1:0").expect("bind c1");
    c1.send_to(
        &DedicatedAuthRequest {
            peer_id: 101,
            pass_hash64: 0x1111,
            platform: PlatformTag::PcWindows,
            player_uid: "uid_player_one".into(),
            display_name: "DriverOne".into(),
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    let bad_reply = recv_matching(&c1, Duration::from_millis(500), DedicatedAuthReply::decode)
        .expect("auth rejection reply");
    assert!(!bad_reply.accepted);

    // 5. Client 1 & Client 2 authenticate with valid password -> receive starter $5,000 from freeroam-core!
    c1.send_to(
        &DedicatedAuthRequest {
            peer_id: 101,
            pass_hash64: pass_hash,
            platform: PlatformTag::PcWindows,
            player_uid: "uid_player_one".into(),
            display_name: "DriverOne".into(),
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    let ok1 = recv_matching(&c1, Duration::from_millis(500), DedicatedAuthReply::decode)
        .expect("auth ok c1");
    assert!(ok1.accepted);
    assert_eq!(ok1.assigned_peer_id, 1);
    let p1_id = ok1.assigned_peer_id;

    let starter_cash_1 = recv_matching(&c1, Duration::from_millis(600), |b| {
        if b.len() >= 6 && b[5] == PKT_EVENT
            && let Some(CoopEvent {
                kind: CoopEventKind::ServerSetCash { cash: 5_000, bank: 0 },
                ..
            }) = CoopEvent::decode(b)
        {
            return Some(5_000i64);
        }
        None
    });
    assert_eq!(
        starter_cash_1,
        Some(5_000),
        "freeroam-core must grant $5,000 starter cash via EVT_SERVER_SET_CASH"
    );

    let c2 = UdpSocket::bind("127.0.0.1:0").expect("bind c2");
    c2.send_to(
        &DedicatedAuthRequest {
            peer_id: 202,
            pass_hash64: pass_hash,
            platform: PlatformTag::PcWindows,
            player_uid: "uid_player_two".into(),
            display_name: "DriverTwo".into(),
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    let ok2 = recv_matching(&c2, Duration::from_millis(500), DedicatedAuthReply::decode)
        .expect("auth ok c2");
    assert!(ok2.accepted);
    assert_eq!(ok2.assigned_peer_id, 2);
    let p2_id = ok2.assigned_peer_id;

    // 6. State forwarding between clients works.
    let st1 = CoopStatePacket {
        kind: PKT_HELLO,
        peer_id: p1_id,
        name: "DriverOne".into(),
        pos: [10.0, 20.0, 5.0],
        ..CoopStatePacket::default()
    };
    c1.send_to(&st1.encode(), srv_addr).unwrap();
    let fwd_to_c2 = recv_matching(&c2, Duration::from_millis(500), |b| {
        if b.len() >= 6 && (b[5] == PKT_HELLO || b[5] == PKT_STATE) {
            CoopStatePacket::decode(b)
        } else {
            None
        }
    })
    .expect("c2 receives c1 state");
    assert_eq!(fwd_to_c2.peer_id, p1_id);
    assert_eq!(fwd_to_c2.pos, [10.0, 20.0, 5.0]);

    // 7. Slash commands across BOTH freeroam-core & rp-starter:
    // /tp -> EVT_SERVER_TELEPORT
    c1.send_to(
        &ChatPacket {
            sender_peer_id: p1_id,
            platform: PlatformTag::PcWindows,
            flags: 0,
            seq: 1,
            name: "DriverOne".into(),
            text: "/tp 123.5 -456.0 28.0".into(),
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    let tp_pos = recv_matching(&c1, Duration::from_millis(500), |b| {
        if let Some(CoopEvent {
            kind: CoopEventKind::ServerTeleport { pos },
            ..
        }) = CoopEvent::decode(b)
        {
            Some(pos)
        } else {
            None
        }
    });
    assert_eq!(tp_pos, Some([123.5, -456.0, 28.0]));

    // /car -> EVT_SERVER_SPAWN_VEH
    c1.send_to(
        &ChatPacket {
            sender_peer_id: p1_id,
            platform: PlatformTag::PcWindows,
            flags: 0,
            seq: 2,
            name: "DriverOne".into(),
            text: "/car 0x12345678".into(),
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    let spawned_hash = recv_matching(&c1, Duration::from_millis(500), |b| {
        if let Some(CoopEvent {
            kind: CoopEventKind::ServerSpawnVeh { model_hash, .. },
            ..
        }) = CoopEvent::decode(b)
        {
            Some(model_hash)
        } else {
            None
        }
    });
    assert_eq!(spawned_hash, Some(0x1234_5678));

    // /weather rain & /time 21 15 -> EVT_SERVER_WORLD_STATE
    c1.send_to(
        &ChatPacket {
            sender_peer_id: p1_id,
            platform: PlatformTag::PcWindows,
            flags: 0,
            seq: 3,
            name: "DriverOne".into(),
            text: "/weather rain".into(),
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    let w_idx = recv_matching(&c2, Duration::from_millis(500), |b| {
        if let Some(CoopEvent {
            kind: CoopEventKind::ServerWorldState { weather_idx, .. },
            ..
        }) = CoopEvent::decode(b)
        {
            Some(weather_idx)
        } else {
            None
        }
    });
    assert_eq!(w_idx, Some(6));

    // /pay <p2_id> 1250 -> DriverOne ($3,750), DriverTwo ($6,250)
    c1.send_to(
        &ChatPacket {
            sender_peer_id: p1_id,
            platform: PlatformTag::PcWindows,
            flags: 0,
            seq: 4,
            name: "DriverOne".into(),
            text: format!("/pay {p2_id} 1250"),
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    let p2_cash = recv_matching(&c2, Duration::from_millis(500), |b| {
        if let Some(CoopEvent {
            kind: CoopEventKind::ServerSetCash { cash, .. },
            ..
        }) = CoopEvent::decode(b)
            && cash == 6_250
        {
            Some(cash)
        } else {
            None
        }
    });
    assert_eq!(p2_cash, Some(6_250));

    // /buy medkit 2 (rp-starter SQLite shop: 2 * $250 = $500 -> DriverOne $3,250)
    c1.send_to(
        &ChatPacket {
            sender_peer_id: p1_id,
            platform: PlatformTag::PcWindows,
            flags: 0,
            seq: 5,
            name: "DriverOne".into(),
            text: "/buy medkit 2".into(),
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    let p1_after_buy = recv_matching(&c1, Duration::from_millis(500), |b| {
        if let Some(CoopEvent {
            kind: CoopEventKind::ServerSetCash { cash, .. },
            ..
        }) = CoopEvent::decode(b)
            && cash == 3_250
        {
            Some(cash)
        } else {
            None
        }
    });
    assert_eq!(p1_after_buy, Some(3_250));

    // /garage add 0xABCDEF01 MNY01
    c1.send_to(
        &ChatPacket {
            sender_peer_id: p1_id,
            platform: PlatformTag::PcWindows,
            flags: 0,
            seq: 6,
            name: "DriverOne".into(),
            text: "/garage add 0xABCDEF01 MNY01".into(),
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    let garage_reply = recv_matching(&c1, Duration::from_millis(500), |b| {
        if b.len() >= 6 && b[5] == PKT_CHAT
            && let Some(ch) = ChatPacket::decode(b)
            && ch.text.contains("MNY01")
        {
            Some(ch.text)
        } else {
            None
        }
    });
    assert!(garage_reply.is_some());

    // Console reload works live!
    assert!(srv.send_command(ConsoleCommand::Reload));
    std::thread::sleep(Duration::from_millis(80));

    // Clean leave + server shutdown -> unregisters from relay + persists everything to SQLite!
    c1.send_to(
        &CoopStatePacket {
            kind: PKT_BYE,
            peer_id: p1_id,
            ..CoopStatePacket::default()
        }
        .encode(),
        srv_addr,
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(50));
    srv.stop();
    std::thread::sleep(Duration::from_millis(60));

    let after_stop = query_master_list(&relay_addr, Duration::from_millis(600))
        .expect("query after stop");
    assert!(
        after_stop.is_empty(),
        "dedicated server must unregister from master relay on clean shutdown"
    );
    relay.stop();

    // Reopen SQLite database from disk and prove persistence across restarts!
    let db = ServerDb::open(&db_path).expect("reopen dedicated db");
    let p1 = db.get_player("uid_player_one").unwrap().unwrap();
    let p2 = db.get_player("uid_player_two").unwrap().unwrap();
    assert_eq!(p1.cash, 3_250);
    assert_eq!(p2.cash, 6_250);
    assert_eq!(db.inventory_count("uid_player_one", "medkit").unwrap(), 2);
    let vehs = db.vehicles_list("uid_player_one").unwrap();
    assert_eq!(vehs.len(), 1);
    assert_eq!(vehs[0].plate, "MNY01");
    assert_eq!(vehs[0].model_hash, 0xABCD_EF01);
    assert!(
        db.kv_get("freeroam_last_seen", "uid_player_one")
            .unwrap()
            .is_some(),
        "freeroam-core playerLeave must persist last_seen KV"
    );
}
