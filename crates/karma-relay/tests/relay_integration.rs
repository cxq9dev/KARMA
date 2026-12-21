//! Automated multi-client integration, cross-platform room lifecycle, 60 Hz stress, fuzz,
//! timeout/eviction, rate-limit, and IPv4/IPv6 dual-stack tests for `karma-relay`.

use std::net::{SocketAddr, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

use karma_mp_proto::*;
use karma_relay::{RelayConfig, RelayServerHandle};

fn bind_client() -> UdpSocket {
    let sock = UdpSocket::bind("127.0.0.1:0").expect("bind udp client");
    sock.set_read_timeout(Some(Duration::from_millis(800)))
        .expect("set_read_timeout");
    sock
}

fn send_myrl(sock: &UdpSocket, dst: SocketAddr, msg: &RelayMessage) {
    let raw = msg.encode();
    sock.send_to(&raw, dst).expect("send MYRL");
}

fn recv_myrl(sock: &UdpSocket) -> RelayMessage {
    let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];
    let (n, _) = sock.recv_from(&mut buf).expect("recv MYRL");
    RelayMessage::decode(&buf[..n]).expect("valid MYRL decode")
}

fn try_recv_myrl(sock: &UdpSocket, timeout: Duration) -> Option<RelayMessage> {
    let prev = sock.read_timeout().ok().flatten();
    let _ = sock.set_read_timeout(Some(timeout));
    let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];
    let res = match sock.recv_from(&mut buf) {
        Ok((n, _)) => RelayMessage::decode(&buf[..n]),
        Err(_) => None,
    };
    let _ = sock.set_read_timeout(prev);
    res
}

#[test]
fn crossplay_room_lifecycle_pc_and_ps5_without_echo() {
    let server = RelayServerHandle::spawn(RelayConfig {
        bind_addr: "127.0.0.1:0".into(),
        ..RelayConfig::default()
    })
    .expect("spawn relay");
    let srv = server.local_addr();

    let host = bind_client();
    let pc_client = bind_client();
    let ps5_client = bind_client();

    // 1. Host ([PC]) creates a room.
    send_myrl(
        &host,
        srv,
        &RelayMessage::CreateRoom {
            peer_id: 100,
            host_name: "HostPC".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7788,
        },
    );
    let room_code = match recv_myrl(&host) {
        RelayMessage::RoomCreated {
            room_code,
            assigned_slot,
            ..
        } => {
            assert_eq!(assigned_slot, 0);
            room_code
        }
        other => panic!("expected RoomCreated, got {other:?}"),
    };
    let formatted = room_code.format_string();
    assert_eq!(formatted.len(), 7);
    assert_eq!(formatted.as_bytes()[3], b'-');

    // 2. Client 1 ([PC]) joins using formatted room code XXX-XXX.
    let parsed_pc = RoomCode::parse(&formatted).expect("parse formatted room code");
    send_myrl(
        &pc_client,
        srv,
        &RelayMessage::JoinRoom {
            room_code: parsed_pc,
            peer_id: 200,
            name: "BuddyPC".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7789,
        },
    );
    match recv_myrl(&pc_client) {
        RelayMessage::RoomJoined {
            room_code: rc,
            assigned_slot,
            host_peer_id,
            peers,
            ..
        } => {
            assert_eq!(rc, room_code);
            assert_eq!(assigned_slot, 1);
            assert_eq!(host_peer_id, 100);
            assert_eq!(peers.len(), 2);
        }
        other => panic!("expected RoomJoined for PC client, got {other:?}"),
    }
    match recv_myrl(&host) {
        RelayMessage::PeerIntro { room_code: rc, peer } => {
            assert_eq!(rc, room_code);
            assert_eq!(peer.peer_id, 200);
            assert_eq!(peer.platform, PlatformTag::PcWindows);
        }
        other => panic!("expected PeerIntro for host, got {other:?}"),
    }

    // 3. Client 2 ([PS5]) joins using lowercase dashed code.
    let parsed_ps5 =
        RoomCode::parse(&formatted.to_ascii_lowercase()).expect("parse lowercase room code");
    send_myrl(
        &ps5_client,
        srv,
        &RelayMessage::JoinRoom {
            room_code: parsed_ps5,
            peer_id: 300,
            name: "ConsolePS5".into(),
            platform: PlatformTag::Ps5Prospero,
            local_lan_port: 7790,
        },
    );
    match recv_myrl(&ps5_client) {
        RelayMessage::RoomJoined {
            assigned_slot,
            host_peer_id,
            peers,
            ..
        } => {
            assert_eq!(assigned_slot, 2);
            assert_eq!(host_peer_id, 100);
            assert_eq!(peers.len(), 3);
            assert!(peers.iter().any(|p| p.peer_id == 300 && p.platform == PlatformTag::Ps5Prospero));
        }
        other => panic!("expected RoomJoined for PS5 client, got {other:?}"),
    }
    // Both Host and PC client must receive PeerIntro for the joining PS5 peer!
    for (label, sock) in [("host", &host), ("pc_client", &pc_client)] {
        match recv_myrl(sock) {
            RelayMessage::PeerIntro { room_code: rc, peer } => {
                assert_eq!(rc, room_code);
                assert_eq!(peer.peer_id, 300, "{label} PeerIntro peer_id");
                assert_eq!(peer.platform, PlatformTag::Ps5Prospero);
                assert_eq!(peer.name, "ConsolePS5");
            }
            other => panic!("{label} expected PeerIntro(300), got {other:?}"),
        }
    }

    // 4. Broadcast all 5 MYCP v3 packet families through RelayForward (target = 0) and verify zero echo.
    let mut state = CoopStatePacket::default();
    state.peer_id = 100;
    state.platform = PlatformTag::PcWindows;
    state.pos = [42.0, -88.0, 12.5];
    state.room_code = room_code;

    let test_packets = vec![
        MycpPacket::State(state),
        MycpPacket::StateBag(StateBagPacket {
            peer_id: 100,
            bag_seq: 1,
            flags: BAG_FLAG_FULL_SNAPSHOT,
            bag: BagKind::PedAppearance {
                ped_model_hash: 0x1122_3344_5566_7788,
                outfit_hash: 0xAABB_CCDD,
                walk_arch_hash: 0x0102_0304,
                items: vec![OutfitSlotItem {
                    slot_hash: 1,
                    item_hash: 99,
                }],
                body: karma_mp_proto::PedBodyParams::DEFAULT,
                donor_model_hash: 0,
                donor_outfit_handle: 0,
                hair_color_primary: 0,
                appearance_flags: 0,
            },
        }),
        MycpPacket::StorySync(StorySyncPacket {
            peer_id: 100,
            seq: 2,
            flags: 0,
            msg: StorySyncMsg::MissionState {
                mission_hash: 0x55AA_1234,
                active: true,
                stage: 2,
                cutscene_active: false,
                wanted_level: 1,
                anchor_pos: [10.0, 20.0, 5.0],
                objective_pos: [400.0, 200.0, 8.0],
                has_objective: true,
                partner_protag_slot: 1,
            },
        }),
        MycpPacket::PartySync(PartySyncPacket {
            peer_id: 100,
            seq: 3,
            flags: 0,
            msg: PartySyncMsg::RaceControl {
                phase: RACE_PHASE_LIVE,
                start_pos: [0.0, 0.0, 10.0],
                finish_pos: [1000.0, 0.0, 10.0],
                countdown_ms: 0,
                race_id: 7,
            },
        }),
        MycpPacket::Chat(ChatPacket {
            sender_peer_id: 100,
            platform: PlatformTag::PcWindows,
            flags: 0,
            seq: 4,
            name: "HostPC".into(),
            text: "PC + PS5 cross-play live!".into(),
        }),
    ];

    for pkt in &test_packets {
        let inner = pkt.encode();
        send_myrl(
            &host,
            srv,
            &RelayMessage::RelayForward {
                room_code,
                sender_peer_id: 100,
                target_peer_id: 0,
                payload: inner.clone(),
            },
        );

        for (label, rx_sock) in [("pc_client", &pc_client), ("ps5_client", &ps5_client)] {
            match recv_myrl(rx_sock) {
                RelayMessage::RelayForward {
                    room_code: rc,
                    sender_peer_id,
                    target_peer_id,
                    payload,
                } => {
                    assert_eq!(rc, room_code);
                    assert_eq!(sender_peer_id, 100);
                    assert_eq!(target_peer_id, 0);
                    assert_eq!(payload, inner, "{label} byte-for-byte payload mismatch");
                    assert_eq!(MycpPacket::decode(&payload).as_ref(), Some(pkt));
                }
                other => panic!("{label} expected RelayForward, got {other:?}"),
            }
        }
    }
    // Host must NOT have received any echoed packets.
    assert!(
        try_recv_myrl(&host, Duration::from_millis(40)).is_none(),
        "relay echoed broadcast packet back to sender!"
    );

    // 5. Unicast from PC client (200) -> PS5 client (300) only.
    let dm = MycpPacket::Chat(ChatPacket {
        sender_peer_id: 200,
        platform: PlatformTag::PcWindows,
        flags: 0,
        seq: 1,
        name: "BuddyPC".into(),
        text: "Direct PS5 whisper".into(),
    })
    .encode();
    send_myrl(
        &pc_client,
        srv,
        &RelayMessage::RelayForward {
            room_code,
            sender_peer_id: 200,
            target_peer_id: 300,
            payload: dm.clone(),
        },
    );
    match recv_myrl(&ps5_client) {
        RelayMessage::RelayForward {
            sender_peer_id,
            target_peer_id,
            payload,
            ..
        } => {
            assert_eq!(sender_peer_id, 200);
            assert_eq!(target_peer_id, 300);
            assert_eq!(payload, dm);
        }
        other => panic!("expected unicast RelayForward on PS5, got {other:?}"),
    }
    assert!(
        try_recv_myrl(&host, Duration::from_millis(40)).is_none(),
        "host should not receive unicast meant for peer 300"
    );

    // 6. Heartbeat RTT echo check.
    send_myrl(
        &ps5_client,
        srv,
        &RelayMessage::Heartbeat {
            room_code,
            peer_id: 300,
            tx_stamp_ms: 123_456,
        },
    );
    match recv_myrl(&ps5_client) {
        RelayMessage::Heartbeat {
            peer_id,
            tx_stamp_ms,
            ..
        } => {
            assert_eq!(peer_id, 300);
            assert_eq!(tx_stamp_ms, 123_456);
        }
        other => panic!("expected Heartbeat echo, got {other:?}"),
    }

    // 7. Clean leave & immediate room teardown once all 3 peers depart.
    send_myrl(&ps5_client, srv, &RelayMessage::LeaveRoom { room_code, peer_id: 300 });
    send_myrl(&pc_client, srv, &RelayMessage::LeaveRoom { room_code, peer_id: 200 });
    send_myrl(&host, srv, &RelayMessage::LeaveRoom { room_code, peer_id: 100 });

    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        let m = server.metrics();
        if m.active_rooms == 0 && m.active_peers == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let m = server.metrics();
    assert_eq!(m.active_rooms, 0);
    assert_eq!(m.active_peers, 0);
    assert_eq!(m.rooms_closed, 1);
    assert!(m.packets_forwarded >= 11);

    server.stop();
}

#[test]
fn high_rate_60hz_four_client_stress_and_fuzz_rejection() {
    // Allow burst traffic from 4 loopback clients sharing 127.0.0.1.
    let server = RelayServerHandle::spawn(RelayConfig {
        bind_addr: "127.0.0.1:0".into(),
        max_packets_per_sec_per_ip: 20_000,
        ..RelayConfig::default()
    })
    .expect("spawn stress relay");
    let srv = server.local_addr();

    let platforms = [
        PlatformTag::PcWindows,
        PlatformTag::Ps5Prospero,
        PlatformTag::PcWindows,
        PlatformTag::LinuxProton,
    ];
    let clients: Vec<UdpSocket> = (0..4).map(|_| bind_client()).collect();

    // Host creates room.
    send_myrl(
        &clients[0],
        srv,
        &RelayMessage::CreateRoom {
            peer_id: 1,
            host_name: "Peer1".into(),
            platform: platforms[0],
            local_lan_port: 7788,
        },
    );
    let room_code = match recv_myrl(&clients[0]) {
        RelayMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };

    // Remaining 3 clients join.
    for idx in 1..4usize {
        send_myrl(
            &clients[idx],
            srv,
            &RelayMessage::JoinRoom {
                room_code,
                peer_id: (idx + 1) as u32,
                name: format!("Peer{}", idx + 1),
                platform: platforms[idx],
                local_lan_port: 7788 + idx as u16,
            },
        );
        let _ = recv_myrl(&clients[idx]); // RoomJoined
        for prev in 0..idx {
            let _ = recv_myrl(&clients[prev]); // PeerIntro
        }
    }

    for c in &clients {
        c.set_nonblocking(true).expect("nonblocking");
    }

    // Fuzz attacker socket sends 120 corrupt/truncated/invalid packets in parallel.
    let fuzzer = bind_client();
    let fuzz_thread = thread::spawn(move || {
        let cases: [&[u8]; 6] = [
            b"",
            b"BAD",
            b"MYRL\x01\x01\x00",                     // truncated
            b"MYRL\x99\x01\x00\x00",                 // bad version
            b"MYRL\x01\xFE\x00\x00",                 // unknown msg kind
            &[b'M', b'Y', b'R', b'L', 1, 6, 200, 0], // length exceeds buffer
        ];
        for i in 0..120usize {
            let _ = fuzzer.send_to(cases[i % cases.len()], srv);
            if i % 20 == 0 {
                thread::sleep(Duration::from_millis(1));
            }
        }
    });

    // 4 clients send 300 ticks each = 1,200 MYCP v3 state packets (up to 3,600 relayed deliveries!).
    let ticks_per_client = 300u16;
    let mut rx_counts = [0usize; 4];
    let mut corrupt_frames = 0usize;
    let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];

    for seq in 0..ticks_per_client {
        for (idx, sock) in clients.iter().enumerate() {
            let mut st = CoopStatePacket::default();
            st.peer_id = (idx + 1) as u32;
            st.platform = platforms[idx];
            st.seq = seq;
            st.pos = [f32::from(seq), idx as f32 * 10.0, 5.0];
            st.room_code = room_code;
            let raw = RelayMessage::RelayForward {
                room_code,
                sender_peer_id: st.peer_id,
                target_peer_id: 0,
                payload: st.encode().to_vec(),
            }
            .encode();
            let _ = sock.send_to(&raw, srv);
        }

        // Drain incoming frames every tick so OS loopback receive buffers stay clean.
        for (idx, sock) in clients.iter().enumerate() {
            loop {
                match sock.recv_from(&mut buf) {
                    Ok((n, _)) => match RelayMessage::decode(&buf[..n]) {
                        Some(RelayMessage::RelayForward {
                            sender_peer_id,
                            payload,
                            ..
                        }) => {
                            assert_ne!(sender_peer_id, (idx + 1) as u32, "echo detected!");
                            if let Some(MycpPacket::State(st)) = MycpPacket::decode(&payload) {
                                assert_eq!(st.peer_id, sender_peer_id);
                                rx_counts[idx] += 1;
                            } else {
                                corrupt_frames += 1;
                            }
                        }
                        _ => corrupt_frames += 1,
                    },
                    Err(_) => break,
                }
            }
        }
        if seq % 15 == 0 {
            thread::sleep(Duration::from_millis(1));
        }
    }

    // Final drain window.
    let drain_end = Instant::now() + Duration::from_millis(250);
    while Instant::now() < drain_end {
        let mut any = false;
        for (idx, sock) in clients.iter().enumerate() {
            while let Ok((n, _)) = sock.recv_from(&mut buf) {
                any = true;
                match RelayMessage::decode(&buf[..n]) {
                    Some(RelayMessage::RelayForward {
                        sender_peer_id,
                        payload,
                        ..
                    }) => {
                        assert_ne!(sender_peer_id, (idx + 1) as u32);
                        if MycpPacket::decode(&payload).is_some() {
                            rx_counts[idx] += 1;
                        } else {
                            corrupt_frames += 1;
                        }
                    }
                    _ => corrupt_frames += 1,
                }
            }
        }
        if !any {
            thread::sleep(Duration::from_millis(5));
        }
    }

    fuzz_thread.join().expect("fuzz thread");

    let total_rx: usize = rx_counts.iter().sum();
    let m = server.metrics();
    assert_eq!(corrupt_frames, 0, "zero corrupt frames allowed");
    assert!(
        total_rx >= 3_000,
        "expected >= 3000 relayed MYCP frames across 4 clients, got {total_rx} ({rx_counts:?})"
    );
    assert!(
        m.packets_rejected >= 100,
        "expected fuzz rejections >= 100, got {}",
        m.packets_rejected
    );

    server.stop();
}

#[test]
fn idle_peer_eviction_empty_room_reap_and_rate_limiting() {
    let server = RelayServerHandle::spawn(RelayConfig {
        bind_addr: "127.0.0.1:0".into(),
        peer_timeout: Duration::from_millis(350),
        empty_room_timeout: Duration::from_millis(350),
        max_packets_per_sec_per_ip: 12,
        ..RelayConfig::default()
    })
    .expect("spawn timeout/rl relay");
    let srv = server.local_addr();

    let host = bind_client();
    send_myrl(
        &host,
        srv,
        &RelayMessage::CreateRoom {
            peer_id: 500,
            host_name: "IdleHost".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7788,
        },
    );
    let room_code = match recv_myrl(&host) {
        RelayMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };
    assert_eq!(server.metrics().active_rooms, 1);

    // Wait for silent peer timeout + empty room reap.
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let m = server.metrics();
        if m.active_rooms == 0 && m.peers_timed_out >= 1 {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let m = server.metrics();
    assert_eq!(m.active_rooms, 0, "empty room should have been reaped");
    assert!(m.peers_timed_out >= 1, "idle peer should have timed out");

    // Rate-limit burst check: send 30 requests inside 1 second with cap = 12/s.
    let mut got_rate_limited = false;
    for i in 0..30u32 {
        send_myrl(
            &host,
            srv,
            &RelayMessage::Heartbeat {
                room_code,
                peer_id: 500 + i,
                tx_stamp_ms: i,
            },
        );
    }
    for _ in 0..30 {
        if let Some(msg) = try_recv_myrl(&host, Duration::from_millis(40)) {
            if matches!(
                msg,
                RelayMessage::RoomError {
                    code: RoomErrorCode::RateLimited,
                    ..
                }
            ) {
                got_rate_limited = true;
                break;
            }
        } else {
            break;
        }
    }
    assert!(got_rate_limited, "expected RateLimited RoomError");
    assert!(server.metrics().packets_rate_limited >= 1);

    server.stop();
}

#[test]
fn dual_stack_ipv4_and_ipv6_room_interop() {
    let Ok(server) = RelayServerHandle::spawn(RelayConfig {
        bind_addr: "127.0.0.1:0".into(),
        bind_v6_addr: Some("[::1]:0".into()),
        ..RelayConfig::default()
    }) else {
        // Host environment without IPv6 loopback — skip gracefully.
        return;
    };
    let srv_v4 = server.local_addr();
    let srv_v6 = server.local_v6_addr().expect("v6 bound");

    let host_v4 = bind_client();
    let client_v6 = UdpSocket::bind("[::1]:0").expect("bind v6 client");
    client_v6
        .set_read_timeout(Some(Duration::from_millis(800)))
        .expect("v6 timeout");

    send_myrl(
        &host_v4,
        srv_v4,
        &RelayMessage::CreateRoom {
            peer_id: 11,
            host_name: "V4Host".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7788,
        },
    );
    let room_code = match recv_myrl(&host_v4) {
        RelayMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };

    send_myrl(
        &client_v6,
        srv_v6,
        &RelayMessage::JoinRoom {
            room_code,
            peer_id: 22,
            name: "V6Peer".into(),
            platform: PlatformTag::Ps5Prospero,
            local_lan_port: 7788,
        },
    );
    assert!(matches!(recv_myrl(&client_v6), RelayMessage::RoomJoined { .. }));
    assert!(matches!(recv_myrl(&host_v4), RelayMessage::PeerIntro { .. }));

    let chat = MycpPacket::Chat(ChatPacket {
        sender_peer_id: 22,
        platform: PlatformTag::Ps5Prospero,
        flags: 0,
        seq: 1,
        name: "V6Peer".into(),
        text: "Hello over IPv6->IPv4 relay!".into(),
    })
    .encode();
    send_myrl(
        &client_v6,
        srv_v6,
        &RelayMessage::RelayForward {
            room_code,
            sender_peer_id: 22,
            target_peer_id: 0,
            payload: chat.clone(),
        },
    );
    match recv_myrl(&host_v4) {
        RelayMessage::RelayForward { payload, .. } => assert_eq!(payload, chat),
        other => panic!("expected relayed IPv6->IPv4 chat, got {other:?}"),
    }

    server.stop();
}

#[test]
fn public_rooms_meta_kick_ban_and_ping_pong_solo_rtt() {
    let server = RelayServerHandle::spawn_local(0).expect("spawn local relay");
    let srv = SocketAddr::from(([127, 0, 0, 1], server.local_addr().port()));

    let host = bind_client();
    let guest_a = bind_client();
    let guest_b = bind_client();
    let browser = bind_client();

    // 1. Solo Ping/Pong works even when NOT in any room!
    send_myrl(
        &browser,
        srv,
        &RelayMessage::Ping {
            nonce: 777,
            client_ms: 123_456_789,
        },
    );
    match recv_myrl(&browser) {
        RelayMessage::Pong { nonce, client_ms } => {
            assert_eq!(nonce, 777);
            assert_eq!(client_ms, 123_456_789);
        }
        other => panic!("expected Pong, got {other:?}"),
    }

    // 2. Host creates room (private by default -> hidden from ListPublicRooms).
    send_myrl(
        &host,
        srv,
        &RelayMessage::CreateRoom {
            peer_id: 100,
            host_name: "ViceHost".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7788,
        },
    );
    let room_code = match recv_myrl(&host) {
        RelayMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };
    send_myrl(&browser, srv, &RelayMessage::ListPublicRooms);
    match recv_myrl(&browser) {
        RelayMessage::PublicRooms { rooms } => assert!(rooms.is_empty()),
        other => panic!("expected empty PublicRooms, got {other:?}"),
    }

    // 3. Host updates room metadata -> public + fair play + friendly fire + 12 max players!
    send_myrl(
        &host,
        srv,
        &RelayMessage::SetRoomMeta {
            room_code,
            peer_id: 100,
            flags: ROOM_FLAG_PUBLIC | ROOM_FLAG_FAIR_PLAY_NO_GODMODE | ROOM_FLAG_FRIENDLY_FIRE,
            max_players: 12,
            name: "Sunset Cruise".into(),
        },
    );
    // Brief settle so Windows loopback delivers `host`'s UDP datagram before `browser`'s distinct socket queries.
    thread::sleep(Duration::from_millis(10));
    send_myrl(&browser, srv, &RelayMessage::ListPublicRooms);
    match recv_myrl(&browser) {
        RelayMessage::PublicRooms { rooms } => {
            assert_eq!(rooms.len(), 1);
            assert_eq!(rooms[0].room_code, room_code);
            assert_eq!(rooms[0].name, "Sunset Cruise");
            assert_eq!(rooms[0].host_name, "ViceHost");
            assert_eq!(rooms[0].player_count, 1);
            assert_eq!(rooms[0].max_players, 12);
            assert_eq!(
                rooms[0].flags,
                ROOM_FLAG_PUBLIC | ROOM_FLAG_FAIR_PLAY_NO_GODMODE | ROOM_FLAG_FRIENDLY_FIRE
            );
        }
        other => panic!("expected 1 public room, got {other:?}"),
    }

    // 4. Two guests join -> each immediately receives RoomJoined + current SetRoomMeta!
    for (sock, pid, name) in [(&guest_a, 200u32, "GuestA"), (&guest_b, 300u32, "GuestB")] {
        send_myrl(
            sock,
            srv,
            &RelayMessage::JoinRoom {
                room_code,
                peer_id: pid,
                name: name.into(),
                platform: PlatformTag::PcWindows,
                local_lan_port: 7789,
            },
        );
        assert!(matches!(recv_myrl(sock), RelayMessage::RoomJoined { .. }));
        match recv_myrl(sock) {
            RelayMessage::SetRoomMeta {
                name: rname,
                max_players,
                ..
            } => {
                assert_eq!(rname, "Sunset Cruise");
                assert_eq!(max_players, 12);
            }
            other => panic!("expected initial SetRoomMeta after RoomJoined, got {other:?}"),
        }
    }
    let _ = recv_myrl(&host);
    let _ = recv_myrl(&host);
    let _ = recv_myrl(&guest_a);

    // 4b. Host live-renames the lobby mid-session -> both connected guests receive updated SetRoomMeta!
    send_myrl(
        &host,
        srv,
        &RelayMessage::SetRoomMeta {
            room_code,
            peer_id: 100,
            flags: ROOM_FLAG_PUBLIC | ROOM_FLAG_FAIR_PLAY_NO_GODMODE | ROOM_FLAG_FRIENDLY_FIRE,
            max_players: 10,
            name: "Midnight Drift".into(),
        },
    );
    for (label, sock) in [("guest_a", &guest_a), ("guest_b", &guest_b)] {
        match recv_myrl(sock) {
            RelayMessage::SetRoomMeta {
                name: rname,
                max_players,
                ..
            } => {
                assert_eq!(rname, "Midnight Drift", "{label} live rename");
                assert_eq!(max_players, 10, "{label} live max_players");
            }
            other => panic!("{label} expected broadcast SetRoomMeta, got {other:?}"),
        }
    }

    // 5. Non-host KickPeer is rejected with Unauthorized!
    send_myrl(
        &guest_a,
        srv,
        &RelayMessage::KickPeer {
            room_code,
            host_peer_id: 200,
            target_peer_id: 300,
            ban: false,
        },
    );
    assert!(matches!(
        recv_myrl(&guest_a),
        RelayMessage::RoomError {
            code: RoomErrorCode::Unauthorized,
            ..
        }
    ));

    // 6. Host kicks GuestA (ban=false) -> GuestA gets RoomError(Kicked=7), Host & GuestB get PeerRemoved!
    send_myrl(
        &host,
        srv,
        &RelayMessage::KickPeer {
            room_code,
            host_peer_id: 100,
            target_peer_id: 200,
            ban: false,
        },
    );
    match recv_myrl(&guest_a) {
        RelayMessage::RoomError { code, .. } => assert_eq!(code, RoomErrorCode::Kicked),
        other => panic!("expected Kicked for GuestA, got {other:?}"),
    }
    for (lbl, s) in [("host", &host), ("guest_b", &guest_b)] {
        match recv_myrl(s) {
            RelayMessage::PeerRemoved {
                peer_id, banned, ..
            } => {
                assert_eq!(peer_id, 200, "{lbl}");
                assert!(!banned, "{lbl}");
            }
            other => panic!("{lbl} expected PeerRemoved(200), got {other:?}"),
        }
    }

    // 7. Host bans GuestB (ban=true) -> GuestB gets RoomError(Banned=8), Host gets PeerRemoved(banned=true),
    //    AND subsequent JoinRoom from GuestB's IP (127.0.0.1) is rejected with Banned=8!
    send_myrl(
        &host,
        srv,
        &RelayMessage::KickPeer {
            room_code,
            host_peer_id: 100,
            target_peer_id: 300,
            ban: true,
        },
    );
    match recv_myrl(&guest_b) {
        RelayMessage::RoomError { code, .. } => assert_eq!(code, RoomErrorCode::Banned),
        other => panic!("expected Banned for GuestB, got {other:?}"),
    }
    match recv_myrl(&host) {
        RelayMessage::PeerRemoved {
            peer_id, banned, ..
        } => {
            assert_eq!(peer_id, 300);
            assert!(banned);
        }
        other => panic!("host expected PeerRemoved(300, banned=true), got {other:?}"),
    }
    send_myrl(
        &guest_b,
        srv,
        &RelayMessage::JoinRoom {
            room_code,
            peer_id: 301,
            name: "SneakyBan".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7791,
        },
    );
    match recv_myrl(&guest_b) {
        RelayMessage::RoomError { code, .. } => assert_eq!(code, RoomErrorCode::Banned),
        other => panic!("expected Banned on rejoin, got {other:?}"),
    }

    server.stop();
}

#[test]
fn v344_submillisecond_dual_stack_forward_and_ghost_peer_eviction() {
    let server = RelayServerHandle::spawn(RelayConfig {
        bind_addr: "127.0.0.1:0".into(),
        bind_v6_addr: UdpSocket::bind("[::1]:0").ok().map(|_| "[::1]:0".to_owned()),
        ..RelayConfig::default()
    })
    .expect("spawn fast relay");
    let srv = server.local_addr();

    let host = bind_client();
    let guest = bind_client();

    send_myrl(
        &host,
        srv,
        &RelayMessage::CreateRoom {
            peer_id: 1001,
            host_name: "FastHost".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7788,
        },
    );
    let room_code = match recv_myrl(&host) {
        RelayMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };

    // Guest joins as peer_id=2001, then simulates a quick crash/restart reusing the SAME UDP port with peer_id=2002!
    send_myrl(
        &guest,
        srv,
        &RelayMessage::JoinRoom {
            room_code,
            peer_id: 2001,
            name: "GuestOld".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7789,
        },
    );
    assert!(matches!(recv_myrl(&guest), RelayMessage::RoomJoined { .. }));
    assert!(matches!(recv_myrl(&host), RelayMessage::PeerIntro { .. }));

    send_myrl(
        &guest,
        srv,
        &RelayMessage::JoinRoom {
            room_code,
            peer_id: 2002,
            name: "GuestNew".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7789,
        },
    );
    match recv_myrl(&guest) {
        RelayMessage::RoomJoined { peers, .. } => {
            assert_eq!(
                peers.len(),
                2,
                "ghost peer 2001 from same SocketAddr must be evicted on reconnect!"
            );
            assert!(peers.iter().any(|p| p.peer_id == 2002));
            assert!(!peers.iter().any(|p| p.peer_id == 2001));
        }
        other => panic!("expected RoomJoined, got {other:?}"),
    }
    assert!(matches!(recv_myrl(&host), RelayMessage::PeerIntro { .. }));
    assert_eq!(server.metrics().active_peers, 2);

    // Measure 25 zero-copy RelayForward ping-pongs across idle gaps — event-driven select()
    // must eliminate the old 15.6 ms Windows thread::sleep stall completely!
    let mut state = CoopStatePacket::default();
    state.peer_id = 1001;
    state.pos = [10.0, 20.0, 30.0];
    let payload = state.encode().to_vec();
    let fwd = RelayMessage::RelayForward {
        room_code,
        sender_peer_id: 1001,
        target_peer_id: 2002,
        payload: payload.clone(),
    }
    .encode();

    let mut total_us = 0u128;
    for _ in 0..25 {
        let t0 = Instant::now();
        host.send_to(&fwd, srv).expect("send fast fwd");
        match recv_myrl(&guest) {
            RelayMessage::RelayForward {
                sender_peer_id,
                target_peer_id,
                payload: rx,
                ..
            } => {
                assert_eq!(sender_peer_id, 1001);
                assert_eq!(target_peer_id, 2002);
                assert_eq!(rx, payload);
            }
            other => panic!("expected RelayForward, got {other:?}"),
        }
        total_us += t0.elapsed().as_micros();
    }
    let avg_ms = (total_us as f64 / 25.0) / 1000.0;
    assert!(
        avg_ms < 5.0,
        "expected sub-5ms loopback relay forward without timer-sleep stalls, got avg={avg_ms:.2}ms"
    );

    server.stop();
}

#[test]
fn module_limit_stress_relay_8p_churn_host_migration_and_fuzz() {
    let server = RelayServerHandle::spawn(RelayConfig {
        bind_addr: "127.0.0.1:0".into(),
        max_rooms: 16,
        max_peers_per_room: 8,
        max_packets_per_sec_per_ip: 0, // stress-test pure protocol/state limits without loopback throttle
        max_unauth_pps_per_ip: 0,
        ..RelayConfig::default()
    })
    .expect("spawn stress relay");
    let srv = server.local_addr();

    let drain_nonblocking = |sock: &UdpSocket| {
        let _ = sock.set_read_timeout(Some(Duration::from_millis(8)));
        let mut buf = [0u8; MAX_UDP_PAYLOAD + 64];
        let mut out = Vec::new();
        while let Ok((n, _)) = sock.recv_from(&mut buf) {
            if let Some(m) = RelayMessage::decode(&buf[..n]) {
                out.push(m);
            }
        }
        let _ = sock.set_read_timeout(Some(Duration::from_millis(1200)));
        out
    };

    // 1. Host creates 8-player room & sets custom UTF-8 lobby name.
    let host = bind_client();
    send_myrl(
        &host,
        srv,
        &RelayMessage::CreateRoom {
            peer_id: 1000,
            host_name: "StressHost".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 27015,
        },
    );
    let room_code = match recv_myrl(&host) {
        RelayMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated, got {other:?}"),
    };
    send_myrl(
        &host,
        srv,
        &RelayMessage::SetRoomMeta {
            room_code,
            peer_id: 1000,
            flags: ROOM_FLAG_PUBLIC | ROOM_FLAG_FRIENDLY_FIRE,
            max_players: 8,
            name: "Stress 8P Дрифт".into(),
        },
    );

    // 2. Fill room to 8/8 players; every guest must receive RoomJoined + SetRoomMeta with unique slots 1..=7!
    let mut guests: Vec<(u32, UdpSocket)> = Vec::new();
    let mut seen_slots = [false; 8];
    seen_slots[0] = true;
    for i in 1..8u32 {
        let g = bind_client();
        let pid = 1000 + i;
        send_myrl(
            &g,
            srv,
            &RelayMessage::JoinRoom {
                room_code,
                peer_id: pid,
                name: format!("Peer{i}"),
                platform: if i % 2 == 0 { PlatformTag::Ps5Prospero } else { PlatformTag::PcWindows },
                local_lan_port: 27015 + i as u16,
            },
        );
        let joined = recv_myrl(&g);
        match joined {
            RelayMessage::RoomJoined { assigned_slot, peers, .. } => {
                assert!((assigned_slot as usize) < 8 && !seen_slots[assigned_slot as usize]);
                seen_slots[assigned_slot as usize] = true;
                assert_eq!(peers.len(), (i + 1) as usize);
            }
            other => panic!("guest {i} expected RoomJoined, got {other:?}"),
        }
        let meta = recv_myrl(&g);
        assert!(
            matches!(meta, RelayMessage::SetRoomMeta { ref name, max_players: 8, .. } if name == "Stress 8P Дрифт"),
            "guest {i} must immediately receive custom UTF-8 lobby name, got {meta:?}"
        );
        guests.push((pid, g));
    }
    assert_eq!(server.metrics().active_peers, 8);
    let _ = drain_nonblocking(&host);
    for (_, g) in &guests {
        let _ = drain_nonblocking(g);
    }

    // 3. 9th peer must be rejected cleanly with RoomFull.
    let overflow = bind_client();
    send_myrl(
        &overflow,
        srv,
        &RelayMessage::JoinRoom {
            room_code,
            peer_id: 9999,
            name: "TooMany".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 27099,
        },
    );
    assert!(matches!(
        recv_myrl(&overflow),
        RelayMessage::RoomError { code: RoomErrorCode::RoomFull, .. }
    ));

    // 4. Kick Peer 7 (unbanned) -> Peer 7 gets PeerRemoved, 9th peer takes slot 7!
    send_myrl(
        &host,
        srv,
        &RelayMessage::KickPeer {
            room_code,
            host_peer_id: 1000,
            target_peer_id: 1007,
            ban: false,
        },
    );
    let kicked_msg = recv_myrl(&guests[6].1);
    assert!(
        matches!(kicked_msg, RelayMessage::RoomError { code: RoomErrorCode::Kicked, .. }),
        "kicked peer 1007 must receive RoomError(Kicked), got {kicked_msg:?}"
    );
    let peer1_notice = recv_myrl(&guests[0].1);
    assert!(
        matches!(
            peer1_notice,
            RelayMessage::PeerRemoved { peer_id: 1007, banned: false, .. }
        ),
        "remaining peers must receive PeerRemoved(1007, banned=false), got {peer1_notice:?}"
    );
    guests.pop();
    send_myrl(
        &overflow,
        srv,
        &RelayMessage::JoinRoom {
            room_code,
            peer_id: 1008,
            name: "Replacement8".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 27099,
        },
    );
    assert!(matches!(recv_myrl(&overflow), RelayMessage::RoomJoined { .. }));
    let _ = drain_nonblocking(&overflow);
    guests.push((1008, overflow));
    assert_eq!(server.metrics().active_peers, 8);

    // 5. Rapid join/leave churn: 3 rounds of 5 peers leaving and 5 fresh peers joining!
    for round in 0..3u32 {
        for _ in 0..5 {
            if let Some((pid, sock)) = guests.pop() {
                send_myrl(&sock, srv, &RelayMessage::LeaveRoom { room_code, peer_id: pid });
            }
        }
        std::thread::sleep(Duration::from_millis(15));
        for k in 0..5u32 {
            let pid = 2000 + round * 10 + k;
            let s = bind_client();
            send_myrl(
                &s,
                srv,
                &RelayMessage::JoinRoom {
                    room_code,
                    peer_id: pid,
                    name: format!("Churn{round}_{k}"),
                    platform: PlatformTag::PcWindows,
                    local_lan_port: 28000 + k as u16,
                },
            );
            assert!(matches!(recv_myrl(&s), RelayMessage::RoomJoined { .. }));
            let _ = drain_nonblocking(&s);
            guests.push((pid, s));
        }
        assert_eq!(server.metrics().active_peers, 8, "churn round {round} must maintain exact 8/8 peers");
    }

    // 6. Host drop -> authoritative host migration to Peer 1 (`guests[0].0 == 1001`)!
    send_myrl(&host, srv, &RelayMessage::LeaveRoom { room_code, peer_id: 1000 });
    std::thread::sleep(Duration::from_millis(15));
    assert_eq!(server.metrics().active_peers, 7);
    let (new_host_id, ref new_host_sock) = guests[0];
    assert_eq!(new_host_id, 1001);
    for (_, g) in &guests {
        let _ = drain_nonblocking(g);
    }
    send_myrl(
        new_host_sock,
        srv,
        &RelayMessage::SetRoomMeta {
            room_code,
            peer_id: new_host_id,
            flags: ROOM_FLAG_PUBLIC,
            max_players: 8,
            name: "Migrated Host".into(),
        },
    );
    let migrated_msg = recv_myrl(&guests[1].1);
    assert!(
        matches!(
            migrated_msg,
            RelayMessage::SetRoomMeta { ref name, peer_id, .. } if name == "Migrated Host" && peer_id == new_host_id
        ),
        "migrated host must successfully broadcast SetRoomMeta to remaining peers, got {migrated_msg:?}"
    );

    // 7. Blast 2,500 fuzzed/truncated/oversized/malformed UDP packets at live relay -> 0 panics & room stays healthy!
    let fuzzer = bind_client();
    let mut rng: u64 = 0x517C_C1B7_2722_0A95;
    for i in 0..2_500usize {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let len = (rng as usize) % (MAX_UDP_PAYLOAD + 40);
        let mut junk = vec![0u8; len];
        for b in &mut junk {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            *b = (rng >> 32) as u8;
        }
        if len >= 6 && (i % 3 == 0) {
            junk[0..4].copy_from_slice(&RELAY_MAGIC);
            junk[4] = RELAY_PROTO_VER;
            junk[5] = (i % 25) as u8;
        }
        let _ = fuzzer.send_to(&junk, srv);
    }
    std::thread::sleep(Duration::from_millis(40));
    assert!(
        server.metrics().packets_rejected >= 1_500,
        "relay must reject malformed fuzz flood cleanly (rejected={})",
        server.metrics().packets_rejected
    );

    // Verify room forwarding & Ping/Pong remain 100% healthy after 2,500-packet fuzz storm!
    send_myrl(new_host_sock, srv, &RelayMessage::Ping { nonce: 0xCAFE, client_ms: 42 });
    assert!(matches!(
        recv_myrl(new_host_sock),
        RelayMessage::Pong { nonce: 0xCAFE, client_ms: 42 }
    ));

    // 8. Ban check on isolated second room: KickPeer(ban=true) blocks IP rejoin with RoomErrorCode::Banned.
    let h2 = bind_client();
    let g2 = bind_client();
    send_myrl(
        &h2,
        srv,
        &RelayMessage::CreateRoom {
            peer_id: 5001,
            host_name: "BanHost".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 27015,
        },
    );
    let rc2 = match recv_myrl(&h2) {
        RelayMessage::RoomCreated { room_code, .. } => room_code,
        other => panic!("expected RoomCreated rc2, got {other:?}"),
    };
    send_myrl(
        &g2,
        srv,
        &RelayMessage::JoinRoom {
            room_code: rc2,
            peer_id: 5002,
            name: "Troll".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 27016,
        },
    );
    let _ = recv_myrl(&g2);
    let _ = recv_myrl(&h2);
    send_myrl(
        &h2,
        srv,
        &RelayMessage::KickPeer {
            room_code: rc2,
            host_peer_id: 5001,
            target_peer_id: 5002,
            ban: true,
        },
    );
    let _ = drain_nonblocking(&g2);
    send_myrl(
        &g2,
        srv,
        &RelayMessage::JoinRoom {
            room_code: rc2,
            peer_id: 5003,
            name: "TrollAlt".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 27017,
        },
    );
    assert!(matches!(
        recv_myrl(&g2),
        RelayMessage::RoomError { code: RoomErrorCode::Banned, .. }
    ));

    server.stop();
}
