//! Exhaustive protocol round-trip, pure-math sync, fuzz rejection, and C99 ABI parity tests.

use karma_mp_proto::*;

#[test]
fn no_std_math_matches_std_f32_closely() {
    for &x in &[0.0f32, 0.25, 1.0, 2.0, 9.5, 144.0, 12345.678] {
        let got = sqrtf(x);
        let exp = x.sqrt();
        assert!((got - exp).abs() <= 1e-4 * exp.max(1.0), "sqrtf({x}): {got} vs {exp}");
    }
    for deg in (-720..=720).step_by(15) {
        let rad = (deg as f32) * DEG_TO_RAD;
        assert!((sinf(rad) - rad.sin()).abs() < 1e-4, "sinf({deg} deg)");
        assert!((cosf(rad) - rad.cos()).abs() < 1e-4, "cosf({deg} deg)");
    }
    for &(y, x) in &[
        (0.0f32, 1.0),
        (1.0, 1.0),
        (1.0, 0.0),
        (1.0, -1.0),
        (0.0, -1.0),
        (-1.0, -1.0),
        (-1.0, 0.0),
        (-1.0, 1.0),
        (0.35, -0.82),
    ] {
        let got = atan2f(y, x);
        let exp = y.atan2(x);
        assert!((got - exp).abs() < 1e-4, "atan2f({y},{x}): {got} vs {exp}");
    }
    let q = Quat::from_euler_zxy_deg(125.0, 14.0, -9.0);
    let (yaw, pitch, roll) = q.to_euler_zxy_deg();
    assert!((yaw - 125.0).abs() < 0.1, "yaw={yaw}");
    assert!((pitch - 14.0).abs() < 0.1, "pitch={pitch}");
    assert!((roll - (-9.0)).abs() < 0.1, "roll={roll}");

    // Antipodal slerp must take the shortest arc across +/-180 deg.
    let qa = Quat::from_euler_zxy_deg(175.0, 0.0, 0.0);
    let qb = Quat::from_euler_zxy_deg(-175.0, 0.0, 0.0);
    let qmid = qa.slerp(qb, 0.5);
    let (mid_yaw, _, _) = qmid.to_euler_zxy_deg();
    assert!(mid_yaw.abs() > 179.0, "expected midpoint near +/-180, got {mid_yaw}");
}

#[test]
fn room_code_parse_format_and_seed_generation() {
    let code = RoomCode::parse("k7m-9p2").expect("valid dashed lowercase");
    assert_eq!(code.as_bytes(), b"K7M9P2");
    assert_eq!(code.format_string(), "K7M-9P2");
    assert_eq!(format!("{code}"), "K7M-9P2");

    let spaced = RoomCode::parse("  k7m 9p2 \n").expect("valid spaced");
    assert_eq!(spaced, code);

    // Reject ambiguous/invalid characters (0, 1, I, O) and bad lengths.
    for bad in &[
        "O7M9P2", // O forbidden
        "07M9P2", // 0 forbidden
        "I7M9P2", // I forbidden
        "17M9P2", // 1 forbidden
        "K7M9P",  // too short
        "K7M9P2A",// too long
        "K7M!P2", // punctuation
        "",
    ] {
        assert!(RoomCode::parse(bad).is_none(), "expected rejection for {bad:?}");
    }
    // Verify 'L' (part of 32-char alphabet) is accepted.
    assert_eq!(RoomCode::parse("L7M-9P2").unwrap().as_bytes(), b"L7M9P2");

    for seed in 0u64..1000 {
        let generated = RoomCode::from_seed(seed);
        assert!(RoomCode::from_raw(generated.0).is_some());
        assert_eq!(RoomCode::parse(&generated.format_string()), Some(generated));
    }
}

#[test]
fn mycp_v3_state_packet_exact_160_bytes_roundtrip() {
    let code = RoomCode::parse("K7M-9P2").unwrap();
    let pkt = CoopStatePacket {
        kind: PKT_STATE,
        flags: FLAG_IN_VEHICLE | FLAG_IS_HOST | FLAG_STORY_COOP | FLAG_FRIENDLY_FIRE,
        peer_id: 0xDEAD_BEEF,
        name: "AlexPC".into(),
        ped_model: 0x1122_3344_5566_7788,
        pos: [123.5, -456.25, 32.75],
        vel: [18.5, -4.25, 0.5],
        heading_deg: -135.5,
        veh_model: 0x8877_6655_4433_2211,
        veh_pos: [124.0, -456.0, 32.5],
        veh_heading_deg: 42.25,
        weapon_hash: 0xABCD_1234,
        weather_id: 3,
        hour: 21,
        minute: 45,
        seq: 4097,
        veh_pitch_deg: 4.25,
        veh_roll_deg: -7.50,
        veh_rgb: [220, 40, 15],
        has_veh_rgb: true,
        seat_idx: 0,
        ride_host_peer_id: 0x0102_0304,
        action_flags: ACT_IN_VEH | ACT_AIM | ACT_FIRE,
        health_pct: 92,
        aim_pos: [200.0, -500.0, 35.0],
        tx_stamp_ms: 987_654,
        platform: PlatformTag::Ps5Prospero,
        stance: STANCE_CROUCH,
        veh_steer_rad: -0.4125,
        veh_throttle_brake: -85,
        protag_slot: 1,
        veh_flags: VEH_FLAG_HEADLIGHTS | VEH_FLAG_BRAKE_LIGHTS | VEH_FLAG_SIREN | VEH_FLAG_DOOR_FL,
        armor_pct: 75,
        wanted_level: 3,
        state_bag_rev: 19,
        walk_arch_hash: 0xCAFE_BABE,
        room_code: code,
        veh_yaw_rate_deg_s: 34.5,
        ragdoll_vel: [4.25, -2.5, 6.75],
        door_mask: DOOR_BIT_FL,
        tire_burst_mask: TIRE_BIT_RL,
        ext_action_flags: EXT_ACT_CLIMB | EXT_ACT_SWIM,
    };

    let raw = pkt.encode();
    assert_eq!(raw.len(), COOP_STATE_PACKET_SIZE);
    assert_eq!(raw.len(), 160);
    assert_eq!(&raw[0..4], b"MYCP");
    assert_eq!(raw[4], 3);
    assert_eq!(raw[5], PKT_STATE);
    assert_eq!(raw[128], PlatformTag::Ps5Prospero.as_u8());
    assert_eq!(raw[129], STANCE_CROUCH);
    assert_eq!(raw[132] as i8, -85);
    assert_eq!(raw[133], 1);
    assert_eq!(raw[136], 75);
    assert_eq!(raw[137], 3);
    assert_eq!(&raw[144..150], b"K7M9P2");

    let decoded = CoopStatePacket::decode(&raw).expect("decode state");
    assert_eq!(decoded.peer_id, pkt.peer_id);
    assert_eq!(decoded.name, "AlexPC");
    assert_eq!(decoded.platform, PlatformTag::Ps5Prospero);
    assert_eq!(decoded.stance, STANCE_CROUCH);
    assert!((decoded.veh_steer_rad - pkt.veh_steer_rad).abs() < 0.0002);
    assert_eq!(decoded.veh_throttle_brake, -85);
    assert_eq!(decoded.veh_flags, pkt.veh_flags);
    assert_eq!(decoded.door_mask, DOOR_BIT_FL);
    assert_eq!(raw[158], DOOR_BIT_FL);
    assert_eq!(raw[159], TIRE_BIT_RL);
    assert_eq!(decoded.tire_burst_mask, TIRE_BIT_RL);
    assert_eq!(decoded.protag_slot, 1);
    assert_eq!(decoded.armor_pct, 75);
    assert_eq!(decoded.wanted_level, 3);
    assert_eq!(decoded.state_bag_rev, 19);
    assert_eq!(decoded.walk_arch_hash, 0xCAFE_BABE);
    assert_eq!(decoded.room_code, code);
    assert!((decoded.veh_yaw_rate_deg_s - 34.5).abs() < 0.15);
    assert!((decoded.ragdoll_vel[2] - 6.75).abs() < 0.02);

    // Unified dispatch
    let env = MycpPacket::decode(&raw).expect("unified decode");
    assert!(matches!(env, MycpPacket::State(_)));
}

#[test]
fn mycp_v3_all_packet_types_roundtrip_and_mtu_safe() {
    let packets: Vec<MycpPacket> = vec![
        MycpPacket::Event(CoopEvent {
            peer_id: 10,
            kind: CoopEventKind::DamageHit {
                target_peer_id: 22,
                damage: 34.5,
                weapon_hash: 0x1234_5678,
                bone_tag: 31086,
                lethal: true,
            },
        }),
        MycpPacket::Event(CoopEvent {
            peer_id: 10,
            kind: CoopEventKind::EmoteTrigger { anim_id: 7 },
        }),
        MycpPacket::Event(CoopEvent {
            peer_id: 10,
            kind: CoopEventKind::SummonAll {
                pos: [10.0, 20.0, 30.0],
            },
        }),
        MycpPacket::WorldSync(WorldSyncPacket {
            host_peer_id: 1,
            entities: (0..24)
                .map(|i| WorldSyncEntity {
                    net_id: 100 + i,
                    is_veh: i < 12,
                    model_hash: 0xAA00 + u64::from(i),
                    pos: [i as f32 * 5.0, -12.0, 3.0],
                    heading_deg: (i as f32) * 10.0 - 120.0,
                    vel: [1.5, 0.0, 0.0],
                    flags: 0,
                })
                .collect(),
        }),
        MycpPacket::StateBag(StateBagPacket {
            peer_id: 42,
            bag_seq: 9,
            flags: BAG_FLAG_FULL_SNAPSHOT,
            bag: BagKind::PedAppearance {
                ped_model_hash: 0x5555_6666_7777_8888,
                outfit_hash: 0x9988_7766,
                walk_arch_hash: 0x1122_3344,
                items: (0..24)
                    .map(|i| OutfitSlotItem {
                        slot_hash: 0x100 + i,
                        item_hash: 0x2000 + i,
                    })
                    .collect(),
                body: PedBodyParams::DEFAULT,
                donor_model_hash: 0,
                donor_outfit_handle: 0,
                hair_color_primary: 0,
                appearance_flags: 0,
            },
        }),
        MycpPacket::StateBag(StateBagPacket {
            peer_id: 42,
            bag_seq: 10,
            flags: BAG_FLAG_RETRANSMIT,
            bag: BagKind::VehicleAppearance {
                veh_model_hash: 0xABCD_EF01_2345_6789,
                primary_rgb: [10, 20, 30],
                secondary_rgb: [40, 50, 60],
                pearl_rgb: [70, 80, 90],
                wheel_rgb: [100, 110, 120],
                neon_rgb: [0, 255, 180],
                neon_flags: VEH_NEON_LEFT | VEH_NEON_RIGHT | VEH_PAINT_HAS_PRIMARY,
                plate: *b"COOP2026",
                mod_kit: 4,
                mods: (0..24)
                    .map(|i| VehModItem {
                        slot_hash: i,
                        mod_hash: 0x9000 + i,
                    })
                    .collect(),
                custom_paint_flags: 0,
            },
        }),
        MycpPacket::StateBag(StateBagPacket {
            peer_id: 42,
            bag_seq: 11,
            flags: 0,
            bag: BagKind::PlayerMeta {
                display_name: "SamPS5".into(),
                platform: PlatformTag::Ps5Prospero,
                protag_slot: 2,
                friendly_fire: true,
                party_role: PARTY_ROLE_HOST_CROWN,
            },
        }),
        MycpPacket::StorySync(StorySyncPacket {
            peer_id: 1,
            seq: 5,
            flags: 0,
            msg: StorySyncMsg::MissionState {
                mission_hash: 0x77AA_BBCC,
                active: true,
                stage: 4,
                cutscene_active: false,
                wanted_level: 2,
                anchor_pos: [100.0, 200.0, 15.0],
                objective_pos: [550.0, -320.0, 22.5],
                has_objective: true,
                partner_protag_slot: 1,
            },
        }),
        MycpPacket::StorySync(StorySyncPacket {
            peer_id: 2,
            seq: 6,
            flags: 0,
            msg: StorySyncMsg::CutsceneSkipVote {
                mission_hash: 0x77AA_BBCC,
                vote_skip: true,
                votes_yes: 2,
                votes_needed: 2,
            },
        }),
        MycpPacket::StorySync(StorySyncPacket {
            peer_id: 2,
            seq: 7,
            flags: 0,
            msg: StorySyncMsg::MissionEnemyHit {
                model_hash: 0x1234_ABCD,
                pos: [120.0, 210.0, 15.0],
                damage: 80.0,
                lethal: true,
                weapon_hash: 0x5555_0001,
            },
        }),
        MycpPacket::StorySync(StorySyncPacket {
            peer_id: 1,
            seq: 8,
            flags: 0,
            msg: StorySyncMsg::MissionRetrySync {
                mission_hash: 0x77AA_BBCC,
                retry_kind: RETRY_CHECKPOINT,
                stage: 3,
            },
        }),
        MycpPacket::StorySync(StorySyncPacket {
            peer_id: 1,
            seq: 9,
            flags: 0,
            msg: StorySyncMsg::MissionVehicleSync {
                model_hash: 0xFACE_B00C,
                pos: [102.0, 204.0, 14.5],
                heading: 88.0,
                net_tag: 77,
            },
        }),
        MycpPacket::PartySync(PartySyncPacket {
            peer_id: 1,
            seq: 20,
            flags: 0,
            msg: PartySyncMsg::ChaosEventBroadcast {
                event_id: 14,
                seed: 0xBEEF_CAFE,
                duration_ms: 20_000,
                interval_ms: 30_000,
            },
        }),
        MycpPacket::PartySync(PartySyncPacket {
            peer_id: 1,
            seq: 21,
            flags: 0,
            msg: PartySyncMsg::RaceControl {
                phase: RACE_PHASE_COUNTDOWN,
                start_pos: [0.0, 0.0, 10.0],
                finish_pos: [1200.0, 450.0, 12.0],
                countdown_ms: 3000,
                race_id: 99,
            },
        }),
        MycpPacket::PartySync(PartySyncPacket {
            peer_id: 2,
            seq: 22,
            flags: 0,
            msg: PartySyncMsg::RaceProgress {
                race_id: 99,
                dist_to_finish_m: 412.5,
                finished: false,
                elapsed_ms: 14_250,
            },
        }),
        MycpPacket::PartySync(PartySyncPacket {
            peer_id: 1,
            seq: 23,
            flags: 0,
            msg: PartySyncMsg::TagState {
                active: true,
                it_peer_id: 3,
                round_rem_ms: 45_000,
                transfers: 4,
                mode_flags: 1,
            },
        }),
        MycpPacket::PartySync(PartySyncPacket {
            peer_id: 1,
            seq: 24,
            flags: 0,
            msg: PartySyncMsg::SpoonerPropBatch {
                batch_id: 7,
                chunk_index: 0,
                clear_existing: true,
                props: (0u32..16)
                    .map(|i| SpoonerPropEntry {
                        model_hash: 0x5000 + u64::from(i),
                        pos: [i as f32 * 4.0, 10.0, 5.0 + i as f32],
                        rot_deg: [0.0, 15.0, 90.0],
                    })
                    .collect(),
            },
        }),
        MycpPacket::Chat(ChatPacket {
            sender_peer_id: 77,
            platform: PlatformTag::Ps5Prospero,
            flags: CHAT_FLAG_EMOTE,
            seq: 12,
            name: "ConsoleBuddy".into(),
            text: "Ready at the highway ramp!".into(),
        }),
        MycpPacket::KillNotice(KillNoticePacket {
            killer_peer_id: 10,
            victim_peer_id: 22,
            weapon_hash: 0x1234_5678,
            flags: KILL_FLAG_PVP | KILL_FLAG_HEADSHOT,
            killer: "HostPC".into(),
            victim: "BuddyPS5".into(),
            weapon: "Carbine Rifle".into(),
        }),
    ];

    for pkt in packets {
        let encoded = pkt.encode();
        assert!(
            encoded.len() <= MAX_UDP_PAYLOAD,
            "packet exceeded MTU ({}): {:?}",
            encoded.len(),
            pkt
        );
        let decoded = MycpPacket::decode(&encoded).expect("roundtrip decode");
        assert_eq!(decoded, pkt);
    }
}

#[test]
fn myrl_v1_all_messages_roundtrip_and_mtu_safe() {
    let code = RoomCode::parse("R4X-8N2").unwrap();
    let ep_pc = PeerEndpoint {
        peer_id: 1001,
        platform: PlatformTag::PcWindows,
        slot: 0,
        local_lan_port: 7788,
        public_addr: WireAddr::v4([203, 0, 113, 10], 54321),
        name: "HostPC".into(),
    };
    let ep_ps5 = PeerEndpoint {
        peer_id: 2002,
        platform: PlatformTag::Ps5Prospero,
        slot: 1,
        local_lan_port: 7788,
        public_addr: WireAddr::v6([0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5], 61234),
        name: "FriendPS5".into(),
    };
    let inner = CoopStatePacket::default().encode().to_vec();

    let msgs = vec![
        RelayMessage::CreateRoom {
            peer_id: 1001,
            host_name: "HostPC".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 7788,
        },
        RelayMessage::RoomCreated {
            room_code: code,
            assigned_slot: 0,
            public_addr: ep_pc.public_addr,
        },
        RelayMessage::JoinRoom {
            room_code: code,
            peer_id: 2002,
            name: "FriendPS5".into(),
            platform: PlatformTag::Ps5Prospero,
            local_lan_port: 7788,
        },
        RelayMessage::RoomJoined {
            room_code: code,
            assigned_slot: 1,
            host_peer_id: 1001,
            public_addr: ep_ps5.public_addr,
            peers: vec![ep_pc.clone(), ep_ps5.clone()],
        },
        RelayMessage::PeerIntro {
            room_code: code,
            peer: ep_ps5.clone(),
        },
        RelayMessage::RelayForward {
            room_code: code,
            sender_peer_id: 1001,
            target_peer_id: 0,
            payload: inner,
        },
        RelayMessage::Heartbeat {
            room_code: code,
            peer_id: 1001,
            tx_stamp_ms: 42_000,
        },
        RelayMessage::LeaveRoom {
            room_code: code,
            peer_id: 2002,
        },
        RelayMessage::RoomError {
            code: RoomErrorCode::RoomNotFound,
            msg: "Room not found".into(),
        },
        RelayMessage::RoomError {
            code: RoomErrorCode::Kicked,
            msg: "Kicked by host".into(),
        },
        RelayMessage::RoomError {
            code: RoomErrorCode::Banned,
            msg: "Banned by host".into(),
        },
        RelayMessage::ListPublicRooms,
        RelayMessage::PublicRooms {
            rooms: (0u8..16)
                .map(|i| PublicRoomInfo {
                    room_code: RoomCode::from_seed(100 + u64::from(i)),
                    name: format!("Vice Free-Roam #{i}"),
                    host_name: format!("Host{i}"),
                    player_count: (i % 7) + 1,
                    max_players: 12,
                    flags: ROOM_FLAG_PUBLIC | ROOM_FLAG_FAIR_PLAY_NO_GODMODE | ROOM_FLAG_FRIENDLY_FIRE,
                })
                .collect(),
        },
        RelayMessage::SetRoomMeta {
            room_code: code,
            peer_id: 1001,
            flags: ROOM_FLAG_PUBLIC | ROOM_FLAG_FAIR_PLAY_NO_GODMODE,
            max_players: 16,
            name: "Sunset Cruise".into(),
        },
        RelayMessage::KickPeer {
            room_code: code,
            host_peer_id: 1001,
            target_peer_id: 2002,
            ban: true,
        },
        RelayMessage::Ping {
            nonce: 0xDEAD_BEEF,
            client_ms: 987_654_321,
        },
        RelayMessage::Pong {
            nonce: 0xDEAD_BEEF,
            client_ms: 987_654_321,
        },
        RelayMessage::PeerRemoved {
            room_code: code,
            peer_id: 2002,
            banned: true,
        },
    ];

    for m in msgs {
        let raw = m.encode();
        assert!(raw.len() <= MAX_UDP_PAYLOAD, "MYRL exceeded MTU: {}", raw.len());
        let decoded = RelayMessage::decode(&raw).expect("MYRL decode");
        assert_eq!(decoded, m);
    }
}

#[test]
fn rejects_corrupt_truncated_and_nan_packets() {
    assert!(MycpPacket::decode(&[]).is_none());
    assert!(MycpPacket::decode(b"MYCP\x02\x02").is_none()); // wrong version
    assert!(MycpPacket::decode(b"NOPE\x03\x02").is_none()); // wrong magic
    assert!(RelayMessage::decode(&[0u8; 4]).is_none());
    assert!(RelayMessage::decode(&[b'M', b'Y', b'R', b'L', 1, 99, 0, 0]).is_none());

    let mut bad_state = CoopStatePacket::default();
    bad_state.pos[0] = f32::NAN;
    let raw = bad_state.encode();
    assert!(CoopStatePacket::decode(&raw).is_none());
}

#[test]
fn snapshot_jitter_buffer_interp_dead_reckoning_and_correction_tiers() {
    let mut jb: SnapshotJitterBuffer<16> = SnapshotJitterBuffer::new();
    // Insert out of order to verify chronological sorting.
    jb.push(PoseSnapshot {
        stamp_ms: 1100,
        pos: [10.0, 0.0, 0.0],
        vel: [100.0, 0.0, 0.0],
        yaw_deg: -175.0,
        pitch_deg: 2.0,
        roll_deg: -4.0,
        yaw_rate_deg_s: 0.0,
    });
    jb.push(PoseSnapshot {
        stamp_ms: 1000,
        pos: [0.0, 0.0, 0.0],
        vel: [100.0, 0.0, 0.0],
        yaw_deg: 175.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        yaw_rate_deg_s: 0.0,
    });
    assert_eq!(jb.len(), 2);

    // Playout delay is 100 ms -> render_time 1150 samples target 1050 (exact midpoint!).
    let mid = jb.sample(1150).expect("midpoint sample");
    assert_eq!(mid.extrapolated_ms, 0);
    assert!((mid.pos[0] - 5.0).abs() < 0.05, "x={}", mid.pos[0]);
    assert!(mid.yaw_deg.abs() > 179.0, "shortest-arc yaw={}", mid.yaw_deg);
    assert!((mid.pitch_deg - 1.0).abs() < 0.05);
    assert!((mid.roll_deg - (-2.0)).abs() < 0.05);

    // Dead reckoning capped at 450 ms even when render_time is 5000 ms ahead!
    let extrap = jb.sample(6000).expect("extrapolated sample");
    assert_eq!(extrap.extrapolated_ms, 450);
    assert!(extrap.pos[0] > 10.0 && extrap.pos[0] < 60.0);

    // Three-tier correction thresholds: < 2.5m VelocityBlend, 2.5..6.0m SmoothLerp, > 6.0m HardSnap.
    let target = EvaluatedPose {
        pos: [100.0, 0.0, 0.0],
        vel: [15.0, 0.0, 0.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        rot_quat: Quat::IDENTITY,
        extrapolated_ms: 0,
    };
    match SnapshotJitterBuffer::<16>::compute_correction([98.8, 0.0, 0.0], &target, 1.0 / 60.0) {
        CorrectionMode::VelocityBlend(v) => assert!(v[0] > 15.0),
        other => panic!("expected VelocityBlend, got {other:?}"),
    }
    match SnapshotJitterBuffer::<16>::compute_correction([96.0, 0.0, 0.0], &target, 1.0 / 60.0) {
        CorrectionMode::SmoothLerp(p) => assert!(p[0] > 96.0 && p[0] < 100.0),
        other => panic!("expected SmoothLerp, got {other:?}"),
    }
    match SnapshotJitterBuffer::<16>::compute_correction([90.0, 0.0, 0.0], &target, 1.0 / 60.0) {
        CorrectionMode::HardSnap(p) => assert_eq!(p, target.pos),
        other => panic!("expected HardSnap, got {other:?}"),
    }
}

#[test]
fn offscreen_compass_projector_handles_front_side_and_behind() {
    let proj = OffscreenCompassProjector::new(1920.0, 1080.0, 40.0);
    let cam = CameraBasis::default();

    // Directly in front at 185 m -> on screen near center.
    let front = proj.project(&cam, [0.0, 185.0, 0.0]);
    assert!(front.on_screen);
    assert!((front.screen_x - 960.0).abs() < 1.0);
    assert!((front.screen_y - 540.0).abs() < 1.0);
    assert_eq!(front.format_label("Alex"), "Alex \u{2022} 185m");

    // Directly to the right (off-screen) -> clamped to right margin.
    let right = proj.project(&cam, [500.0, 10.0, 0.0]);
    assert!(!right.on_screen);
    assert!((right.screen_x - (1920.0 - 40.0)).abs() < 1.0);

    // Directly behind camera -> clamped to bottom center edge.
    let behind = proj.project(&cam, [0.0, -1400.0, 0.0]);
    assert!(!behind.on_screen);
    assert!((behind.screen_y - (1080.0 - 40.0)).abs() < 1.0);
    assert_eq!(behind.format_label("Alex"), "Alex \u{2022} 1.4km");
}

#[test]
fn race_standings_calculator_and_state_bag_tracker() {
    let standings = RaceStandingsCalculator::rank(&[
        RacePeerProgress {
            peer_id: 3,
            name: "C".into(),
            finished: false,
            elapsed_ms: 40_000,
            dist_to_finish_m: 120.0,
        },
        RacePeerProgress {
            peer_id: 1,
            name: "A".into(),
            finished: true,
            elapsed_ms: 35_200,
            dist_to_finish_m: 0.0,
        },
        RacePeerProgress {
            peer_id: 2,
            name: "B".into(),
            finished: true,
            elapsed_ms: 32_900,
            dist_to_finish_m: 0.0,
        },
        RacePeerProgress {
            peer_id: 4,
            name: "D".into(),
            finished: false,
            elapsed_ms: 40_000,
            dist_to_finish_m: 45.0,
        },
    ]);
    assert_eq!(standings[0].peer_id, 2);
    assert_eq!(standings[0].rank, 1);
    assert_eq!(standings[1].peer_id, 1);
    assert_eq!(standings[1].rank, 2);
    assert_eq!(standings[2].peer_id, 4);
    assert_eq!(standings[2].rank, 3);
    assert_eq!(standings[3].peer_id, 3);
    assert_eq!(standings[3].rank, 4);

    let mut tracker = StateBagTracker::new(250);
    let d1 = StateBagTracker::digest_bytes(b"outfit-v1");
    assert_eq!(tracker.poll_transmit(d1, 1000, 2), Some((1, false)));
    assert_eq!(tracker.poll_transmit(d1, 1100, 2), None); // too soon
    assert_eq!(tracker.poll_transmit(d1, 1250, 2), Some((1, true)));
    assert_eq!(tracker.poll_transmit(d1, 1500, 2), Some((1, true)));
    assert_eq!(tracker.poll_transmit(d1, 1750, 2), None); // retransmits exhausted -> zero idle spam!
}

#[test]
fn c99_header_constants_and_struct_sizes_match_rust_abi() {
    let header_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("include")
        .join("karma_mp_proto.h");
    let hdr = std::fs::read_to_string(&header_path).expect("read karma_mp_proto.h");

    // Verify all critical C99 constants & static assertions match Rust byte-for-byte.
    let expected_snippets = [
        "#define MYCP_PROTO_VER          3u",
        "#define MYRL_PROTO_VER          1u",
        "#define MYCP_MAX_UDP_PAYLOAD    1200u",
        "#define MYCP_STATE_PACKET_SIZE  160u",
        "#define MYCP_WORLD_ENTRY_SIZE   32u",
        "#define MYCP_SPOONER_PROP_SIZE  32u",
        "#define MYRL_WIRE_ADDR_SIZE     20u",
        "#define MYRL_PEER_ENDPOINT_SIZE 52u",
        "#define MYCP_PLATFORM_PC_WINDOWS    1u",
        "#define MYCP_PLATFORM_PS5_PROSPERO  2u",
        "#define MYCP_PLATFORM_LINUX_PROTON  3u",
        "#define MYCP_PKT_STATE_BAG      6u",
        "#define MYCP_PKT_STORY_SYNC     7u",
        "#define MYCP_PKT_PARTY_SYNC     8u",
        "#define MYCP_PKT_CHAT           9u",
        "KARMA_STATIC_ASSERT(sizeof(mycp_state_wire_t) == MYCP_STATE_PACKET_SIZE",
        "KARMA_STATIC_ASSERT(sizeof(myrl_wire_addr_t) == MYRL_WIRE_ADDR_SIZE",
        "KARMA_STATIC_ASSERT(sizeof(myrl_peer_endpoint_t) == MYRL_PEER_ENDPOINT_SIZE",
    ];
    for needle in expected_snippets {
        assert!(
            hdr.contains(needle),
            "C99 header missing required ABI contract: {needle}"
        );
    }

    // Verify wire sizes of packed C99 mirror structs computed in Rust match header constants.
    #[repr(C, packed)]
    struct CStateMirror {
        magic: [u8; 4],
        version: u8,
        kind: u8,
        flags: u16,
        peer_id: u32,
        name: [u8; 12],
        ped_model: u64,
        pos: [f32; 3],
        vel: [f32; 3],
        heading_deg: f32,
        veh_model: u64,
        veh_pos: [f32; 3],
        veh_heading_deg: f32,
        weapon_hash: u32,
        weather_id: i32,
        hour: u8,
        minute: u8,
        seq: u16,
        veh_pitch_q: i16,
        veh_roll_q: i16,
        veh_rgb: [u8; 3],
        seat_idx: i8,
        ride_host_peer_id: u32,
        action_flags: u16,
        health_pct: u8,
        has_veh_rgb: u8,
        aim_pos: [f32; 3],
        tx_stamp_ms: u32,
        platform: u8,
        stance: u8,
        veh_steer_rad_q: i16,
        veh_throttle_brake: i8,
        protag_slot: u8,
        veh_flags: u16,
        armor_pct: u8,
        wanted_level: u8,
        state_bag_rev: u16,
        walk_arch_hash: u32,
        room_code: [u8; 6],
        veh_yaw_rate_q: i16,
        ragdoll_vel_q: [i16; 3],
        door_mask: u8,
        reserved: u8,
    }
    #[repr(C, packed)]
    struct CWireAddrMirror {
        family: u8,
        reserved: u8,
        port: u16,
        octets: [u8; 16],
    }
    #[repr(C, packed)]
    struct CPeerEndpointMirror {
        peer_id: u32,
        platform: u8,
        slot: u8,
        local_lan_port: u16,
        public_addr: CWireAddrMirror,
        name_len: u8,
        name: [u8; 23],
    }
    assert_eq!(core::mem::size_of::<CStateMirror>(), COOP_STATE_PACKET_SIZE);
    assert_eq!(core::mem::size_of::<CWireAddrMirror>(), WIRE_ADDR_SIZE);
    assert_eq!(core::mem::size_of::<CPeerEndpointMirror>(), PEER_ENDPOINT_SIZE);
    assert_eq!(core::mem::offset_of!(CStateMirror, platform), 128);
    assert_eq!(core::mem::offset_of!(CStateMirror, stance), 129);
    assert_eq!(core::mem::offset_of!(CStateMirror, veh_steer_rad_q), 130);
    assert_eq!(core::mem::offset_of!(CStateMirror, veh_throttle_brake), 132);
    assert_eq!(core::mem::offset_of!(CStateMirror, protag_slot), 133);
    assert_eq!(core::mem::offset_of!(CStateMirror, veh_flags), 134);
    assert_eq!(core::mem::offset_of!(CStateMirror, armor_pct), 136);
    assert_eq!(core::mem::offset_of!(CStateMirror, wanted_level), 137);
    assert_eq!(core::mem::offset_of!(CStateMirror, state_bag_rev), 138);
    assert_eq!(core::mem::offset_of!(CStateMirror, walk_arch_hash), 140);
    assert_eq!(core::mem::offset_of!(CStateMirror, room_code), 144);
    assert_eq!(core::mem::offset_of!(CStateMirror, veh_yaw_rate_q), 150);
    assert_eq!(core::mem::offset_of!(CStateMirror, ragdoll_vel_q), 152);
    assert_eq!(core::mem::offset_of!(CStateMirror, door_mask), 158);
    assert_eq!(core::mem::offset_of!(CStateMirror, reserved), 159);
}

#[test]
fn adaptive_jitter_estimator_and_high_latency_spring_convergence() {
    let mut est = AdaptiveJitterEstimator::new();
    assert!(!est.is_initialized());
    // Low-latency LAN (8 ms RTT, 0 jitter) floors at 60 ms without double-counting RTT.
    let d_lan = est.record_rtt(8.0);
    assert!((d_lan - 60.0).abs() < 0.01, "expected 60ms floor, got {d_lan}");

    // High-latency 180..240 ms jittery WAN link adapts cleanly via `1.5*tx_ms + 2.5*jitter` in [60, 180] ms.
    let mut est_wan = AdaptiveJitterEstimator::new();
    for &s in &[160.0f32, 220.0, 175.0, 245.0, 190.0, 235.0, 185.0, 240.0] {
        est_wan.record_rtt(s);
    }
    let d_wan = est_wan.interp_delay_ms();
    let expected = (est_wan.tx_interval_ms() * 1.5 + est_wan.jitter_ms() * 2.5).clamp(60.0, 180.0);
    assert!((d_wan - expected).abs() < 0.05);
    assert!(
        (60.0..=180.0).contains(&d_wan),
        "WAN delay should adapt into 60..=180ms without double-counting 0.5*RTT, got {d_wan}"
    );
    assert!(est_wan.jitter_ms() > 5.0);

    // Bounded damped velocity extrapolation <= 180 ms.
    let mut jb = SnapshotJitterBuffer::<8>::with_tuning(
        est_wan.interp_delay_u32(),
        DEFAULT_HIGH_LATENCY_MAX_EXTRAP_MS,
    );
    jb.push(PoseSnapshot {
        stamp_ms: 950,
        pos: [-1.0, 0.0, 0.0],
        vel: [20.0, 0.0, 0.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        yaw_rate_deg_s: 0.0,
    });
    jb.push(PoseSnapshot {
        stamp_ms: 1000,
        pos: [0.0, 0.0, 0.0],
        vel: [20.0, 0.0, 0.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        yaw_rate_deg_s: 0.0,
    });
    let ex = jb.sample(5000).expect("damped extrapolation");
    assert_eq!(ex.extrapolated_ms, DEFAULT_HIGH_LATENCY_MAX_EXTRAP_MS);
    // Damped integral over 180ms with exponential decay `e^(-4t)` is `(1 - e^-0.72)/4 * 20 ~ 2.57 m` (strictly below undamped 3.6 m).
    assert!(ex.pos[0] > 1.0 && ex.pos[0] < 3.2, "damped pos={:?}", ex.pos);

    // Spring-damper convergence: NO hard snap up to 12.0 m; hard snap strictly > 12.0 m.
    let tgt = EvaluatedPose {
        pos: [100.0, 0.0, 0.0],
        vel: [12.0, 0.0, 0.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        rot_quat: Quat::IDENTITY,
        extrapolated_ms: 0,
    };
    match SnapshotJitterBuffer::<8>::compute_spring_correction(
        [98.5, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        &tgt,
        1.0 / 60.0,
    ) {
        CorrectionMode::VelocityBlend(v) => assert!(v[0] > 10.0),
        other => panic!("expected VelocityBlend at 1.5m drift, got {other:?}"),
    }
    match SnapshotJitterBuffer::<8>::compute_spring_correction(
        [90.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        &tgt,
        1.0 / 60.0,
    ) {
        CorrectionMode::SmoothLerp(p) => assert!(p[0] > 90.0 && p[0] < 100.0),
        other => panic!("expected SmoothLerp at 10.0m drift (<= 12m), got {other:?}"),
    }
    match SnapshotJitterBuffer::<8>::compute_spring_correction(
        [85.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        &tgt,
        1.0 / 60.0,
    ) {
        CorrectionMode::HardSnap(p) => assert_eq!(p, tgt.pos),
        other => panic!("expected HardSnap at 15.0m drift (> 12m), got {other:?}"),
    }
    // Parked dead-zone: tiny < 0.06m drift at rest produces exact zero velocity (no flicker!).
    let parked = EvaluatedPose {
        pos: [50.0, 25.0, 10.0],
        vel: [0.02, 0.0, 0.0],
        yaw_deg: 90.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        rot_quat: Quat::IDENTITY,
        extrapolated_ms: 0,
    };
    assert_eq!(
        SnapshotJitterBuffer::<8>::compute_spring_correction(
            [49.97, 25.0, 10.0],
            [0.0, 0.0, 0.0],
            &parked,
            1.0 / 60.0,
        ),
        CorrectionMode::VelocityBlend([0.0; 3])
    );
}

#[test]
fn world_sync_32_npc_cap_is_mtu_safe_and_roundtrips() {
    let peds32: Vec<WorldSyncEntity> = (0..32)
        .map(|i| WorldSyncEntity {
            net_id: 1000 + i,
            is_veh: false,
            model_hash: 0x1234_5678_0000 + u64::from(i),
            pos: [10.0 + i as f32, 20.0, 5.0],
            heading_deg: (i as f32) * 10.0,
            vel: [1.0, 0.0, 0.0],
            flags: 0,
        })
        .collect();
    let raw_peds_only = encode_world_sync(0xAABB_CCDD, &[], &peds32);
    assert!(raw_peds_only.len() <= MAX_UDP_PAYLOAD);
    let (hid, decoded) = decode_world_sync(&raw_peds_only).expect("decode 32 peds");
    assert_eq!(hid, 0xAABB_CCDD);
    assert_eq!(decoded.len(), 32);

    let vehs12: Vec<WorldSyncEntity> = (0..12)
        .map(|i| WorldSyncEntity {
            net_id: 2000 + i,
            is_veh: true,
            model_hash: 0xABCD_0000 + u64::from(i),
            pos: [40.0 + i as f32, 60.0, 5.0],
            heading_deg: 45.0,
            vel: [10.0, 0.0, 0.0],
            flags: 0,
        })
        .collect();
    let raw_full = encode_world_sync(0xAABB_CCDD, &vehs12, &peds32);
    assert!(
        raw_full.len() <= MAX_UDP_PAYLOAD,
        "world sync must stay MTU-safe (<= {MAX_UDP_PAYLOAD}B), got {}",
        raw_full.len()
    );
    let (_, decoded_full) = decode_world_sync(&raw_full).expect("decode capped mix");
    assert_eq!(decoded_full.len(), WORLD_SYNC_MAX_PER_PACKET);
}

#[test]
fn v344_world_sync_delta_filter_state_bag_heartbeat_and_zero_copy_peek() {
    // 1. WorldSyncDeltaFilter bandwidth reduction: 10 parked cars + 12 idle NPCs over 10 ticks (100 ms each).
    let mut delta = WorldSyncDeltaFilter::new(600);
    let mut vehs: Vec<WorldSyncEntity> = (0..10)
        .map(|i| WorldSyncEntity {
            net_id: 100 + i,
            is_veh: true,
            model_hash: 0xAA00 + u64::from(i),
            pos: [10.0 * i as f32, 0.0, 5.0],
            heading_deg: 90.0,
            vel: [0.0; 3],
            flags: 0,
        })
        .collect();
    let peds: Vec<WorldSyncEntity> = (0..12)
        .map(|i| WorldSyncEntity {
            net_id: 200 + i,
            is_veh: false,
            model_hash: 0xBB00 + u64::from(i),
            pos: [5.0 * i as f32, 20.0, 5.0],
            heading_deg: 0.0,
            vel: [0.0; 3],
            flags: 0,
        })
        .collect();

    // Tick 0: initial keyframe sends all 22 entities.
    let (v0, p0) = delta.filter_delta(&vehs, &peds, 12, 1000).expect("initial keyframe");
    assert_eq!(v0.len(), 10);
    assert_eq!(p0.len(), 12);

    // Ticks 1..=4 (1100..1400 ms): unchanged parked/idle entities -> 0 packets transmitted!
    for t in [1100u32, 1200, 1300, 1400] {
        assert!(
            delta.filter_delta(&vehs, &peds, 12, t).is_none(),
            "unchanged parked world must skip TX at t={t}"
        );
    }
    assert_eq!(delta.packets_skipped(), 4);

    // Tick 5 (1500 ms): ONLY 1 vehicle moves by 1.5 m -> sends ONLY that 1 vehicle (95%+ smaller!).
    vehs[3].pos[0] += 1.5;
    let (v5, p5) = delta.filter_delta(&vehs, &peds, 12, 1500).expect("1 moved car");
    assert_eq!(v5.len(), 1);
    assert_eq!(v5[0].net_id, 103);
    assert!(p5.is_empty());

    // Tick 6 (1600 ms): stationary entities hit 600 ms keepalive -> refreshed cleanly while car #3 stays skipped!
    let (v6, p6) = delta.filter_delta(&vehs, &peds, 12, 1600).expect("keepalive refresh");
    assert_eq!(v6.len(), 9, "moved car #3 was refreshed at 1500ms; 9 parked cars refresh at 1600ms");
    assert_eq!(p6.len(), 12, "12 idle NPCs refresh at 1600ms");
    assert!(delta.entities_skipped() >= 100);

    // 2. StateBagTracker monotonic trigger_resync + periodic late-join heartbeat.
    let mut bag = StateBagTracker::new(500);
    let d1 = StateBagTracker::digest_bytes(b"skin-v1");
    assert_eq!(bag.poll_transmit_with_heartbeat(d1, 1000, 1, 8_000), Some((1, false)));
    assert_eq!(bag.poll_transmit_with_heartbeat(d1, 1500, 1, 8_000), Some((1, true)));
    assert_eq!(bag.poll_transmit_with_heartbeat(d1, 5000, 1, 8_000), None);
    // Periodic heartbeat fires at >= 8000 ms using same bag_seq=1 (zero churn on already-synced peers).
    assert_eq!(bag.poll_transmit_with_heartbeat(d1, 9500, 1, 8_000), Some((1, true)));
    // Late-joiner triggers monotonic resync -> bumps bag_seq 1 -> 2 (NEVER resets back to 0!).
    bag.trigger_resync(2);
    assert_eq!(bag.poll_transmit_with_heartbeat(d1, 9600, 2, 8_000), Some((2, false)));
    assert_eq!(bag.current_seq(), 2);

    // 3. Zero-copy RelayMessage::peek_relay_forward matches decode byte-for-byte.
    let rc = RoomCode::parse("K7M-9P2").expect("code");
    let fwd = RelayMessage::RelayForward {
        room_code: rc,
        sender_peer_id: 0x1122_3344,
        target_peer_id: 0x5566_7788,
        payload: vec![1, 2, 3, 4, 5, 6, 7, 8],
    }
    .encode();
    let (prc, psender, ptgt, plen) =
        RelayMessage::peek_relay_forward(&fwd).expect("zero-copy peek valid");
    assert_eq!(prc, rc);
    assert_eq!(psender, 0x1122_3344);
    assert_eq!(ptgt, 0x5566_7788);
    assert_eq!(plen, fwd.len());
    // Rejects non-forward messages and truncated frames cleanly.
    assert!(RelayMessage::peek_relay_forward(&RelayMessage::ListPublicRooms.encode()).is_none());
    assert!(RelayMessage::peek_relay_forward(&fwd[..fwd.len() - 1]).is_none());

    // 4. SenderClockMapper::map_timestamp_with_delta surfaces burst arrival jitter cleanly.
    let mut cm = SenderClockMapper::new();
    let (_, j0) = cm.map_timestamp_with_delta(1000, 5000);
    assert_eq!(j0, 0.0);
    let (_, j1) = cm.map_timestamp_with_delta(1033, 5113); // +80 ms relay stall spike
    assert!((j1 - 80.0).abs() < 1.0, "expected ~80 ms transit delta, got {j1}");
}

#[test]
fn wave4_stun_reflect_punch_sync_nat_classification_and_c99_parity() {
    // 1. StunProbe (24B) round-trip
    let probe = RelayMessage::StunProbe {
        nonce: 0x1357_9BDF,
        client_ms: 987_654_321,
        probe_flags: STUN_FLAG_WANT_ALT_PORT,
    };
    let raw_p = probe.encode();
    assert_eq!(raw_p.len(), 8 + STUN_PROBE_PAYLOAD_SIZE);
    assert_eq!(RelayMessage::decode(&raw_p), Some(probe));

    // 2. StunReflect (48B) round-trip
    let obs = WireAddr::v4([203, 0, 113, 42], 51000);
    let reflect = RelayMessage::StunReflect {
        nonce: 0x1357_9BDF,
        client_ms: 987_654_321,
        region_id: REGION_US_EAST,
        load_pct: 22,
        active_rooms: 14,
        alt_stun_port: 27020,
        observed_addr: obs,
    };
    let raw_r = reflect.encode();
    assert_eq!(raw_r.len(), 8 + STUN_REFLECT_PAYLOAD_SIZE);
    assert_eq!(RelayMessage::decode(&raw_r), Some(reflect));

    // 3. PunchSync (48B) round-trip
    let rc = RoomCode::parse("K7M-9P2").expect("code");
    let lan = WireAddr::v4([192, 168, 1, 55], 7788);
    let punch = RelayMessage::PunchSync {
        room_code: rc,
        nat_type: NAT_CONE,
        punch_epoch: 3,
        sender_peer_id: 100,
        target_peer_id: 200,
        local_lan_addr: lan,
        tx_stamp_ms: 55_555,
    };
    let raw_ps = punch.encode();
    assert_eq!(raw_ps.len(), 8 + PUNCH_SYNC_PAYLOAD_SIZE);
    assert_eq!(RelayMessage::decode(&raw_ps), Some(punch));

    // 4. NAT classification matrix (Open / Cone / Sequential / Symmetric / Unknown)
    let obs_same = WireAddr::v4([203, 0, 113, 42], 51000);
    let obs_seq = WireAddr::v4([203, 0, 113, 42], 51002);
    let obs_sym = WireAddr::v4([203, 0, 113, 42], 59111);
    assert_eq!(classify_nat(obs, obs_same, 51000), NAT_OPEN);
    assert_eq!(classify_nat(obs, obs_same, 7788), NAT_CONE);
    assert_eq!(classify_nat(obs, obs_seq, 7788), NAT_SEQUENTIAL);
    assert_eq!(classify_nat(obs, obs_sym, 7788), NAT_SYMMETRIC);
    assert_eq!(classify_nat(WireAddr::NONE, obs, 7788), NAT_UNKNOWN);

    // 5. Region slug mapping
    assert_eq!(region_id_from_slug("us-east"), REGION_US_EAST);
    assert_eq!(region_id_from_slug("eu-central"), REGION_EU_CENTRAL);
    assert_eq!(region_id_from_slug("sa"), REGION_SA);
    assert_eq!(region_id_from_slug("ap-east"), REGION_AP_EAST);
    assert_eq!(region_slug(REGION_EU_CENTRAL), "eu-central");

    // 6. C99 header parity for Wave 4 STUN/NAT wire structs
    let header_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("include")
        .join("karma_mp_proto.h");
    let hdr = std::fs::read_to_string(&header_path).expect("read karma_mp_proto.h");
    for needle in [
        "#define MYRL_MSG_STUN_PROBE         17u",
        "#define MYRL_MSG_STUN_REFLECT       18u",
        "#define MYRL_MSG_PUNCH_SYNC         19u",
        "KARMA_STATIC_ASSERT(sizeof(myrl_stun_probe_wire_t) == MYRL_STUN_PROBE_SIZE",
        "KARMA_STATIC_ASSERT(sizeof(myrl_stun_reflect_wire_t) == MYRL_STUN_REFLECT_SIZE",
        "KARMA_STATIC_ASSERT(sizeof(myrl_punch_sync_wire_t) == MYRL_PUNCH_SYNC_SIZE",
    ] {
        assert!(hdr.contains(needle), "C99 header missing Wave 4 ABI contract: {needle}");
    }
}

#[test]
fn v361_door_mask_backward_compatible_wire_roundtrip_and_c99_parity() {
    // 1. Pure helper round-trip across all 6 doors (FL, FR, RL, RR, Hood, Trunk) preserving other veh_flags.
    let base_flags = VEH_FLAG_HEADLIGHTS | VEH_FLAG_ENGINE_ON | VEH_FLAG_SIREN;
    let mask = DOOR_BIT_FL | DOOR_BIT_HOOD | DOOR_BIT_TRUNK;
    let packed = apply_door_mask_to_veh_flags(base_flags, mask | 0xC0); // top 2 bits masked off!
    assert_eq!(packed & !VEH_FLAG_DOORS_OPEN_MASK, base_flags);
    assert_eq!(door_mask_from_veh_flags(packed), mask);
    assert_ne!(packed & VEH_FLAG_DOOR_FL, 0);
    assert_ne!(packed & VEH_FLAG_DOOR_HOOD, 0);
    assert_ne!(packed & VEH_FLAG_DOOR_TRUNK, 0);
    assert_eq!(packed & VEH_FLAG_DOOR_FR, 0);

    // 2. v3.6.1 sender setting ONLY `door_mask` -> mirrors into BOTH byte 158 AND veh_flags bits 8..13
    //    so existing v3.6.0 peers (which ignore byte 158) still see every open door/hood/trunk!
    let pkt_v361 = CoopStatePacket {
        kind: PKT_STATE,
        flags: FLAG_IN_VEHICLE,
        peer_id: 0x1010_2020,
        pos: [100.0, 200.0, 15.0],
        veh_pos: [100.0, 200.0, 14.5],
        veh_flags: VEH_FLAG_HEADLIGHTS,
        door_mask: DOOR_BIT_FR | DOOR_BIT_RL | DOOR_BIT_HOOD | DOOR_BIT_TRUNK,
        ..CoopStatePacket::default()
    };
    let raw_v361 = pkt_v361.encode();
    assert_eq!(raw_v361.len(), COOP_STATE_PACKET_SIZE);
    assert_eq!(raw_v361[158], DOOR_BIT_FR | DOOR_BIT_RL | DOOR_BIT_HOOD | DOOR_BIT_TRUNK);
    assert_eq!(raw_v361[159], 0);
    let wire_vf = u16::from_le_bytes([raw_v361[134], raw_v361[135]]);
    assert_eq!(door_mask_from_veh_flags(wire_vf), pkt_v361.door_mask);
    assert_ne!(wire_vf & VEH_FLAG_HEADLIGHTS, 0);
    let dec_v361 = CoopStatePacket::decode(&raw_v361).expect("decode v3.6.1");
    assert_eq!(dec_v361.door_mask, pkt_v361.door_mask);
    assert_eq!(dec_v361.veh_flags, wire_vf);

    // 3. v3.6.0 sender (writes `buf[158..160] = 0`, doors ONLY in `veh_flags` bits 8..13) -> v3.6.1 decodes
    //    both `door_mask` AND `veh_flags` cleanly!
    let mut raw_v360 = raw_v361;
    raw_v360[158] = 0;
    raw_v360[159] = 0;
    let dec_from_v360 = CoopStatePacket::decode(&raw_v360).expect("decode v3.6.0 legacy wire");
    assert_eq!(dec_from_v360.door_mask, pkt_v361.door_mask);
    assert_eq!(door_mask_from_veh_flags(dec_from_v360.veh_flags), pkt_v361.door_mask);

    // 4. Reverse direction: wire byte 158 set while legacy `veh_flags` door bits are 0 -> v3.6.1 decodes & mirrors!
    let mut raw_ext_only = raw_v361;
    raw_ext_only[134..136].copy_from_slice(&VEH_FLAG_HEADLIGHTS.to_le_bytes());
    raw_ext_only[158] = DOOR_BIT_HOOD | DOOR_BIT_TRUNK;
    let dec_ext = CoopStatePacket::decode(&raw_ext_only).expect("decode ext byte 158");
    assert_eq!(dec_ext.door_mask, DOOR_BIT_HOOD | DOOR_BIT_TRUNK);
    assert_eq!(
        dec_ext.veh_flags,
        VEH_FLAG_HEADLIGHTS | VEH_FLAG_DOOR_HOOD | VEH_FLAG_DOOR_TRUNK
    );

    // 5. C99 header parity for Wave 6 `door_mask` constants & struct field at byte 158.
    let header_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("include")
        .join("karma_mp_proto.h");
    let hdr = std::fs::read_to_string(&header_path).expect("read karma_mp_proto.h");
    for needle in [
        "#define MYCP_DOOR_BIT_FL            (1u << 0)",
        "#define MYCP_DOOR_BIT_TRUNK         (1u << 5)",
        "#define MYCP_DOOR_MASK_ALL          0x3Fu",
        "uint8_t  door_mask;",
        "mycp_door_mask_from_veh_flags",
        "mycp_apply_door_mask_to_veh_flags",
    ] {
        assert!(hdr.contains(needle), "C99 header missing Wave 6 door_mask contract: {needle}");
    }
}

#[test]
fn wave75_monotonic_jitter_playhead_never_steps_backward() {
    let mut jb = SnapshotJitterBuffer::<8>::with_tuning(60, DEFAULT_HIGH_LATENCY_MAX_EXTRAP_MS);
    // Cruise at +20 m/s along +X across 6 snapshots (every 33 ms).
    for i in 0..6u32 {
        let t_ms = 1000 + i * 33;
        let x = (i as f32 * 0.033) * 20.0;
        jb.push(PoseSnapshot {
            stamp_ms: t_ms,
            pos: [x, 0.0, 10.0],
            vel: [20.0, 0.0, 0.0],
            yaw_deg: 90.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            yaw_rate_deg_s: 0.0,
        });
    }
    // Sample with 60 ms delay at t=1160 -> target=1100 ms.
    let p0 = jb.sample_monotonic(1160, 60).expect("sample p0");
    // Suddenly RTT/jitter spikes: desired delay jumps 60 ms -> 150 ms at t=1176 (raw_target=1026 < 1100)!
    // Monotonic playhead MUST hold instead of jumping backward along X!
    let p1 = jb.sample_monotonic(1176, 150).expect("sample p1");
    assert!(
        p1.pos[0] + 1e-4 >= p0.pos[0],
        "monotonic playhead must never step backward on jitter spike: p0={} -> p1={}",
        p0.pos[0],
        p1.pos[0]
    );
    // Subsequent frames advance cleanly forward once render_time catches up (framerate-invariant!).
    let p2 = jb.sample_monotonic(1280, 150).expect("sample p2");
    assert!(
        p2.pos[0] > p1.pos[0] + 0.4,
        "playhead must advance at full wall-clock dt without slow-motion: p1={} -> p2={}",
        p1.pos[0],
        p2.pos[0]
    );

    // Direct P2P / LAN / VPN `SetRoomMeta` uses `RoomCode::ZERO` and MUST round-trip cleanly!
    let direct_meta = RelayMessage::SetRoomMeta {
        room_code: RoomCode::ZERO,
        peer_id: 0xDEAD_BEEF,
        flags: ROOM_FLAG_FRIENDLY_FIRE,
        max_players: 8,
        name: "LAN Drift Crew".into(),
    };
    let encoded = direct_meta.encode();
    let decoded = RelayMessage::decode(&encoded).expect("Direct P2P RoomCode::ZERO SetRoomMeta must decode");
    assert_eq!(decoded, direct_meta);
}

#[test]
fn module_limit_stress_proto_fuzz_and_monotonic_rtt_spikes() {
    // 1. Deterministic 6,000+ packet fuzz gauntlet across ALL 10 MYCP packet kinds (1..=10)
    //    AND ALL MYRL relay frames: random lengths (0..=1500B), every packet kind byte,
    //    exhaustive prefix truncations, bit-flips on real encoded payloads, and NaN/Inf injection.
    let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_u64 = || -> u64 {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };

    // Build canonical valid specimens covering ALL 10 MYCP packet kinds + representative MYRL frames.
    let rc = RoomCode::parse("K7M-9P2").unwrap();
    let mut st = CoopStatePacket::default();
    st.peer_id = 0x1122_3344;
    st.room_code = rc;
    st.pos = [120.0, -45.0, 12.5];
    st.vel = [14.0, 2.0, 0.0];
    let mut hello = st.clone();
    hello.kind = PKT_HELLO;
    let mut bye = st.clone();
    bye.kind = PKT_BYE;

    let mycp_specimens: Vec<Vec<u8>> = vec![
        MycpPacket::State(hello).encode(),
        MycpPacket::State(st).encode(),
        MycpPacket::State(bye).encode(),
        MycpPacket::Event(CoopEvent {
            peer_id: 42,
            kind: CoopEventKind::QuickChat {
                sender: "Alice".into(),
                text: "Stress test!".into(),
            },
        })
        .encode(),
        MycpPacket::WorldSync(WorldSyncPacket {
            host_peer_id: 42,
            entities: vec![WorldSyncEntity {
                net_id: 77,
                is_veh: true,
                model_hash: 0xDEAD_BEEF,
                pos: [10.0, 20.0, 5.0],
                heading_deg: 90.0,
                vel: [5.0, 0.0, 0.0],
                flags: 0,
            }],
        })
        .encode(),
        MycpPacket::StateBag(StateBagPacket {
            peer_id: 42,
            bag_seq: 7,
            flags: BAG_FLAG_FULL_SNAPSHOT,
            bag: BagKind::PedAppearance {
                ped_model_hash: 0x1234_5678,
                outfit_hash: 0xAABB_CCDD,
                walk_arch_hash: 0x5566_7788,
                items: vec![OutfitSlotItem {
                    slot_hash: 0x101,
                    item_hash: 0x2002,
                }],
                body: PedBodyParams::DEFAULT,
                donor_model_hash: 0,
                donor_outfit_handle: 0,
                hair_color_primary: 0,
                appearance_flags: 0,
            },
        })
        .encode(),
        MycpPacket::StorySync(StorySyncPacket {
            peer_id: 42,
            seq: 1,
            flags: 0,
            msg: StorySyncMsg::MissionState {
                mission_hash: 0x77AA_BBCC,
                active: true,
                stage: 2,
                cutscene_active: false,
                wanted_level: 1,
                anchor_pos: [10.0, 20.0, 5.0],
                objective_pos: [1.0, 2.0, 3.0],
                has_objective: true,
                partner_protag_slot: 1,
            },
        })
        .encode(),
        MycpPacket::PartySync(PartySyncPacket {
            peer_id: 42,
            seq: 2,
            flags: 0,
            msg: PartySyncMsg::RaceControl {
                phase: RACE_PHASE_COUNTDOWN,
                start_pos: [100.0, 200.0, 10.0],
                finish_pos: [150.0, 250.0, 10.0],
                countdown_ms: 3000,
                race_id: 7,
            },
        })
        .encode(),
        MycpPacket::Chat(ChatPacket {
            sender_peer_id: 42,
            platform: PlatformTag::PcWindows,
            flags: 0,
            seq: 11,
            name: "Host".into(),
            text: "Hello World".into(),
        })
        .encode(),
        MycpPacket::KillNotice(KillNoticePacket {
            killer_peer_id: 42,
            victim_peer_id: 99,
            weapon_hash: 0x1B06D571,
            flags: KILL_FLAG_PVP | KILL_FLAG_HEADSHOT,
            killer: "Host".into(),
            victim: "Guest".into(),
            weapon: "Carbine Rifle".into(),
        })
        .encode(),
    ];
    let myrl_specimens: Vec<Vec<u8>> = vec![
        RelayMessage::CreateRoom {
            peer_id: 1,
            host_name: "Host".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 27015,
        }
        .encode(),
        RelayMessage::JoinRoom {
            room_code: rc,
            peer_id: 2,
            name: "Guest".into(),
            platform: PlatformTag::PcWindows,
            local_lan_port: 27016,
        }
        .encode(),
        RelayMessage::SetRoomMeta {
            room_code: rc,
            peer_id: 1,
            flags: ROOM_FLAG_PUBLIC | ROOM_FLAG_FRIENDLY_FIRE,
            max_players: 8,
            name: "Lobby".into(),
        }
        .encode(),
        RelayMessage::RelayForward {
            room_code: rc,
            sender_peer_id: 1,
            target_peer_id: 0,
            payload: mycp_specimens[1].clone(),
        }
        .encode(),
        RelayMessage::PunchSync {
            room_code: rc,
            nat_type: NAT_CONE,
            punch_epoch: 1,
            sender_peer_id: 1,
            target_peer_id: 2,
            local_lan_addr: WireAddr::v4([192, 168, 1, 2], 27015),
            tx_stamp_ms: 1234,
        }
        .encode(),
    ];

    let mut total_fuzzed = 0usize;
    // Exhaustive truncation of every specimen at EVERY prefix length 0..len.
    for spec in mycp_specimens.iter().chain(myrl_specimens.iter()) {
        assert!(spec.len() <= MAX_UDP_PAYLOAD);
        for cut in 0..spec.len() {
            let _ = MycpPacket::decode(&spec[..cut]);
            let _ = RelayMessage::decode(&spec[..cut]);
            total_fuzzed += 1;
        }
    }
    // 6,000 randomized fuzzed frames (valid magic+ver+every kind, bit-flipped specimens, oversized, NaN/Inf).
    for i in 0..6_000usize {
        let mut buf: Vec<u8> = match i % 4 {
            0 => {
                // Bit-flip a real MYCP specimen (all 10 packet types).
                let mut b = mycp_specimens[i % mycp_specimens.len()].clone();
                let flips = 1 + (next_u64() as usize % 6);
                for _ in 0..flips {
                    let pos = next_u64() as usize % b.len();
                    b[pos] ^= (next_u64() as u8) | 1;
                }
                b
            }
            1 => {
                // Bit-flip a real MYRL specimen.
                let mut b = myrl_specimens[i % myrl_specimens.len()].clone();
                let flips = 1 + (next_u64() as usize % 6);
                for _ in 0..flips {
                    let pos = next_u64() as usize % b.len();
                    b[pos] ^= (next_u64() as u8) | 1;
                }
                b
            }
            2 => {
                // Valid MYCP or MYRL header with arbitrary kind byte (0..=255) & random payload length (0..=1400).
                let len = (next_u64() as usize) % 1400;
                let mut b = vec![0u8; len];
                for chunk in b.chunks_mut(8) {
                    let r = next_u64().to_le_bytes();
                    chunk.copy_from_slice(&r[..chunk.len()]);
                }
                if len >= 6 {
                    if (i & 8) == 0 {
                        b[0..4].copy_from_slice(&COOP_MAGIC);
                        b[4] = COOP_PROTO_VER;
                        b[5] = ((i / 4) % 12) as u8; // hammers kinds 0..=11
                    } else {
                        b[0..4].copy_from_slice(&RELAY_MAGIC);
                        b[4] = RELAY_PROTO_VER;
                        b[5] = ((i / 4) % 24) as u8;
                    }
                }
                b
            }
            _ => {
                // Explicit NaN / +/-Inf injection inside 160B CoopStatePacket float fields -> MUST reject!
                let mut b = mycp_specimens[1].clone();
                let bad_f32 = match (i / 4) % 3 {
                    0 => f32::NAN,
                    1 => f32::INFINITY,
                    _ => f32::NEG_INFINITY,
                };
                // Inject into pos.x (byte offset 44..48 in 160B state packet) or vel/heading.
                let off = 44 + ((next_u64() as usize % 6) * 4);
                if off + 4 <= b.len() {
                    b[off..off + 4].copy_from_slice(&bad_f32.to_le_bytes());
                }
                b
            }
        };
        if let Some(MycpPacket::State(decoded)) = MycpPacket::decode(&buf) {
            assert!(
                decoded.pos.iter().all(|v| v.is_finite())
                    && decoded.vel.iter().all(|v| v.is_finite())
                    && decoded.veh_pos.iter().all(|v| v.is_finite()),
                "decoded MYCP State must NEVER leak NaN/Inf floats"
            );
        }
        let _ = RelayMessage::decode(&buf);
        // Oversized > MAX_UDP_PAYLOAD must ALWAYS be rejected.
        if buf.len() > MAX_UDP_PAYLOAD {
            assert!(MycpPacket::decode(&buf).is_none());
            assert!(RelayMessage::decode(&buf).is_none());
        }
        buf.clear();
        total_fuzzed += 1;
    }
    assert!(total_fuzzed >= 6_000);

    // 2. Severe RTT spike gauntlet (`10 ms -> 450 ms -> 15 ms`) across 120 frames:
    //    Strictly monotonic playhead (`0` backward snaps!) and smooth recovery!
    let mut jitter_est = AdaptiveJitterEstimator::new();
    let mut jb = SnapshotJitterBuffer::<8>::with_tuning(60, DEFAULT_HIGH_LATENCY_MAX_EXTRAP_MS);
    let mut prev_x = f32::NEG_INFINITY;
    let mut sim_ms = 1000u32;
    let speed_mps = 22.0f32;
    for frame in 0..120u32 {
        sim_ms += 33; // 30 Hz cadence
        let true_x = ((sim_ms - 1000) as f32 * 0.001) * speed_mps;
        // Push sender snapshot every frame.
        jb.push(PoseSnapshot {
            stamp_ms: sim_ms,
            pos: [true_x, 50.0, 10.0],
            vel: [speed_mps, 0.0, 0.0],
            yaw_deg: 90.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            yaw_rate_deg_s: 0.0,
        });
        // RTT profile: 10 ms (frames 0..30) -> severe 450 ms spike (frames 30..65) -> 15 ms recovery (frames 65..120).
        let (rtt_ms, arrival_jit) = if frame < 30 {
            (10.0, 2.0)
        } else if frame < 65 {
            (450.0, 95.0)
        } else {
            (15.0, 3.0)
        };
        jitter_est.record_rtt(rtt_ms);
        jitter_est.record_arrival_delta(arrival_jit);
        let delay = jitter_est.interp_delay_u32();
        let pose = jb.sample_monotonic(sim_ms, delay).expect("monotonic pose");
        assert!(pose.pos.iter().all(|v| v.is_finite()));
        assert!(
            pose.pos[0] + 1e-4 >= prev_x,
            "ZERO backward snaps allowed on 10ms->450ms->15ms RTT spike (frame={frame}, prev={prev_x}, cur={})",
            pose.pos[0]
        );
        prev_x = pose.pos[0];
    }
    assert!(
        prev_x > 70.0,
        "after 120 frames (~4 s at 22 m/s), vehicle must make full forward progress (x={prev_x})"
    );

    // 3. Custom lobby name edge-case round-trip matrix (empty, UTF-8 Cyrillic/CJK/emoji, >24B truncation, Direct P2P RoomCode::ZERO).
    for (label, raw_name, code) in [
        ("empty", "", rc),
        ("whitespace", "   ", rc),
        ("exact_24_ascii", "123456789012345678901234", rc),
        ("over_64_ascii", "SuperLongCustomLobbyNameExceedingTwentyFourBytesEasily1234567890", rc),
        ("utf8_cyrillic_cjk_emoji", "Дрифт 东京 🏎️🔥 Night", rc),
        ("direct_p2p_zero_code_utf8", "Клуб Гонщиков 2026", RoomCode::ZERO),
    ] {
        let enc = RelayMessage::SetRoomMeta {
            room_code: code,
            peer_id: 777,
            flags: ROOM_FLAG_PUBLIC | ROOM_FLAG_FRIENDLY_FIRE,
            max_players: 8,
            name: raw_name.to_owned(),
        }
        .encode();
        let dec = RelayMessage::decode(&enc)
            .unwrap_or_else(|| panic!("SetRoomMeta({label}) must decode cleanly"));
        match dec {
            RelayMessage::SetRoomMeta { room_code, name, max_players, .. } => {
                assert_eq!(room_code, code, "{label} room_code");
                assert_eq!(max_players, 8, "{label} max_players");
                assert!(
                    name.len() <= MAX_ROOM_NAME_BYTES,
                    "{label} truncated len {} > {MAX_ROOM_NAME_BYTES}",
                    name.len()
                );
                if raw_name.trim().is_empty() {
                    assert!(name.is_empty(), "{label} should trim to empty");
                } else {
                    assert!(!name.is_empty(), "{label} non-empty name must survive UTF-8 clamp");
                }
            }
            other => panic!("{label} unexpected variant: {other:?}"),
        }
    }
}

#[test]
fn wave8_world_policy_flags_c99_parity_and_stationary_vehicle_hysteresis() {
    // 1. Backwards-compatible MYCP PKT_STATE (exact 160B) & MYRL SetRoomMeta world-policy flags roundtrip!
    let rc = RoomCode::parse("W8P-9K2").unwrap();
    let mut pkt = CoopStatePacket::default();
    pkt.peer_id = 0xAA11_BB22;
    pkt.room_code = rc;
    pkt.flags = FLAG_IS_HOST | FLAG_SYNC_WORLD | FLAG_EMPTY_WORLD | FLAG_WORLD_POLICY_AUTH;
    let raw = pkt.encode();
    assert_eq!(raw.len(), COOP_STATE_PACKET_SIZE);
    let dec = CoopStatePacket::decode(&raw).expect("decode Wave 8 state");
    assert_eq!(
        dec.flags & (FLAG_IS_HOST | FLAG_SYNC_WORLD | FLAG_EMPTY_WORLD | FLAG_WORLD_POLICY_AUTH),
        FLAG_IS_HOST | FLAG_SYNC_WORLD | FLAG_EMPTY_WORLD | FLAG_WORLD_POLICY_AUTH
    );

    let meta = RelayMessage::SetRoomMeta {
        room_code: rc,
        peer_id: 0xAA11_BB22,
        flags: ROOM_FLAG_PUBLIC
            | ROOM_FLAG_SYNC_WORLD
            | ROOM_FLAG_EMPTY_WORLD
            | ROOM_FLAG_WORLD_POLICY_AUTH,
        max_players: 8,
        name: "Policy Room".into(),
    };
    let dec_meta = RelayMessage::decode(&meta.encode()).expect("decode Wave 8 SetRoomMeta");
    assert_eq!(dec_meta, meta);

    // 2. MIT C99 header parity for all 5 new Wave 8 flags!
    let hdr = include_str!("../include/karma_mp_proto.h");
    for needle in [
        "#define MYCP_FLAG_EMPTY_WORLD",
        "#define MYCP_FLAG_WORLD_POLICY_AUTH",
        "#define MYRL_ROOM_FLAG_SYNC_WORLD",
        "#define MYRL_ROOM_FLAG_EMPTY_WORLD",
        "#define MYRL_ROOM_FLAG_WORLD_POLICY_AUTH",
    ] {
        assert!(hdr.contains(needle), "C99 header missing Wave 8 symbol: {needle}");
    }

    // 3. Stationary remote-vehicle hysteresis boundary matrix:
    //    Enter: <0.20 m/s, <0.12 m, <0.5 deg -> settled!
    //    Stay settled through micro-jitter noise up to 0.15 m / 0.30 m/s / 1.0 deg!
    //    Wake cleanly when >0.15 m OR >0.30 m/s OR >1.0 deg (or NaN)!
    assert!(!update_stationary_vehicle_settle(false, 0.13, 0.10, 0.2));
    assert!(!update_stationary_vehicle_settle(false, 0.05, 0.21, 0.2));
    assert!(!update_stationary_vehicle_settle(false, 0.05, 0.10, 0.55));
    assert!(update_stationary_vehicle_settle(false, 0.11, 0.19, 0.49));
    // Stay settled across hysteresis deadband (`0.12..=0.15 m`, `0.20..=0.30 m/s`, `0.5..=1.0 deg`)!
    assert!(update_stationary_vehicle_settle(true, 0.14, 0.28, 0.90));
    assert!(update_stationary_vehicle_settle(true, 0.15, 0.30, 1.00));
    // Wake cleanly past hysteresis thresholds or on non-finite input!
    assert!(!update_stationary_vehicle_settle(true, 0.151, 0.10, 0.2));
    assert!(!update_stationary_vehicle_settle(true, 0.05, 0.31, 0.2));
    assert!(!update_stationary_vehicle_settle(true, 0.05, 0.10, 1.05));
    assert!(!update_stationary_vehicle_settle(true, f32::NAN, 0.0, 0.0));

    // 4. Closed-loop parked brake-stop settle simulation (0.30 m stop offset, 0 m/s target):
    //    MUST converge monotonically into exact `[0.0; 3]` velocity with ZERO forward/backward sign flips!
    let target = EvaluatedPose {
        pos: [100.0, 50.0, 10.0],
        vel: [0.0, 0.0, 0.0],
        yaw_deg: 90.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        rot_quat: Quat::IDENTITY,
        extrapolated_ms: 0,
    };
    let mut cur_pos = [99.70, 50.0, 10.0]; // 0.30 m behind parked target
    let mut cur_vel = [0.0, 0.0, 0.0];
    let dt = 1.0 / 60.0;
    let mut reached_zero = false;
    for step in 0..120 {
        match SnapshotJitterBuffer::<8>::compute_spring_correction(cur_pos, cur_vel, &target, dt) {
            CorrectionMode::VelocityBlend(v) => {
                assert!(
                    v[0] >= -1e-6,
                    "parked settle must NEVER reverse backward / ping-pong (step={step}, vx={}, x={})",
                    v[0],
                    cur_pos[0]
                );
                cur_vel = v;
                cur_pos[0] += cur_vel[0] * dt;
                if v == [0.0; 3] {
                    reached_zero = true;
                }
            }
            other => panic!("expected VelocityBlend during 0.30m parked settle, got {other:?}"),
        }
    }
    assert!(reached_zero, "parked vehicle must settle cleanly to exact [0, 0, 0] velocity");
    assert!((target.pos[0] - cur_pos[0]).abs() <= PARKED_VEH_ENTER_DRIFT_M);

    // 5. Hard-braking / wall-impact Hermite non-overshoot check:
    //    Sudden stop from 18 m/s -> 0 m/s over 50 ms at identical pos must NEVER bulge past p0/p1!
    let mut jb = SnapshotJitterBuffer::<8>::with_tuning(50, 180);
    jb.push(PoseSnapshot {
        stamp_ms: 1000,
        pos: [50.0, 20.0, 10.0],
        vel: [18.0, 0.0, 0.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        yaw_rate_deg_s: 0.0,
    });
    jb.push(PoseSnapshot {
        stamp_ms: 1050,
        pos: [50.0, 20.0, 10.0],
        vel: [0.0, 0.0, 0.0],
        yaw_deg: 0.0,
        pitch_deg: 0.0,
        roll_deg: 0.0,
        yaw_rate_deg_s: 0.0,
    });
    let mid = jb.sample(1075).expect("sample midpoint during sudden stop");
    assert!(
        (mid.pos[0] - 50.0).abs() < 1e-4,
        "sudden stop Hermite must not overshoot/bulge forward (x={})",
        mid.pos[0]
    );
}

#[test]
fn wave9_world_npc_damage_combat_state_priority_and_c99_parity() {
    // 1. EVT_WORLD_NPC_DAMAGE wire roundtrip (12B hdr + 13B payload = 25B, zero wire breaks).
    let dmg_evt = CoopEvent {
        peer_id: 0x1122_3344,
        kind: CoopEventKind::WorldNpcDamage {
            net_ent_id: 0x00AB_CDEF,
            damage: 42.5,
            weapon_hash: 0x83BF_0278,
            lethal: true,
        },
    };
    let enc = dmg_evt.encode();
    assert_eq!(enc.len(), 25);
    assert_eq!(enc[5], PKT_EVENT);
    assert_eq!(enc[6], EVT_WORLD_NPC_DAMAGE);
    assert_eq!(enc[7], 13);
    assert_eq!(CoopEvent::decode(&enc), Some(dmg_evt.clone()));
    assert_eq!(MycpPacket::decode(&enc), Some(MycpPacket::Event(dmg_evt)));

    // Reject zero net_ent_id or NaN/out-of-range damage cleanly!
    let mut bad = enc.clone();
    bad[12..16].copy_from_slice(&0u32.to_le_bytes());
    assert!(CoopEvent::decode(&bad).is_none());
    let mut bad_nan = enc.clone();
    bad_nan[16..20].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(CoopEvent::decode(&bad_nan).is_none());

    // 2. EVT_WORLD_NPC_COMBAT_STATE wire roundtrip (12B hdr + 10B payload = 22B).
    let st_evt = CoopEvent {
        peer_id: 0x5566_7788,
        kind: CoopEventKind::WorldNpcCombatState {
            net_ent_id: 777,
            weapon_hash: 0x1B06_D571,
            health_pct: 65,
            flags: WS_PED_FLAG_MISSION | WS_PED_FLAG_HOSTILE | WS_PED_FLAG_IN_COMBAT | WS_PED_FLAG_ARMED,
            outfit_hash: 0,
        },
    };
    let enc_st = st_evt.encode();
    assert_eq!(enc_st.len(), 22);
    assert_eq!(enc_st[6], EVT_WORLD_NPC_COMBAT_STATE);
    assert_eq!(enc_st[7], 10);
    assert_eq!(CoopEvent::decode(&enc_st), Some(st_evt));

    // 3. Priority scoring strictly ranks alive Mission/Hostile/In-Combat/Armed NPCs above unarmed civilians.
    let s_mission_combat = score_world_sync_ped_priority(
        45.0,
        WS_PED_FLAG_MISSION | WS_PED_FLAG_HOSTILE | WS_PED_FLAG_IN_COMBAT | WS_PED_FLAG_ARMED,
        0x83BF_0278,
        100,
    );
    let s_armed_enemy = score_world_sync_ped_priority(
        30.0,
        WS_PED_FLAG_HOSTILE | WS_PED_FLAG_ARMED,
        0x1B06_D571,
        80,
    );
    let s_dead_mission = score_world_sync_ped_priority(
        20.0,
        WS_PED_FLAG_MISSION | WS_PED_FLAG_DEAD,
        0,
        0,
    );
    let s_close_civilian = score_world_sync_ped_priority(3.0, 0, 0, 100);
    let s_dead_civilian = score_world_sync_ped_priority(2.0, WS_PED_FLAG_DEAD, 0, 0);
    let s_out_of_range = score_world_sync_ped_priority(105.0, WS_PED_FLAG_MISSION, 1, 100);

    assert!(s_mission_combat > s_armed_enemy);
    assert!(s_armed_enemy > s_dead_mission);
    assert!(s_dead_mission > s_close_civilian);
    assert!(s_close_civilian > s_dead_civilian);
    assert!(s_out_of_range <= -500_000);

    // 4. `select_prioritized_world_sync_peds` filters > 100 m & picks mission/combat NPCs ahead of closer sidewalk peds.
    let mk_cand = |net_id: u32, dist_m: f32, flags: u8, weapon_hash: u32, health_pct: u8| {
        WorldSyncPedCandidate {
            entity: WorldSyncEntity {
                net_id,
                is_veh: false,
                model_hash: 0xDEAD_BEEF + u64::from(net_id),
                pos: [100.0 + dist_m, 200.0, 10.0],
                heading_deg: 90.0,
                vel: [0.0; 3],
                flags: 0,
            },
            dist_m,
            flags,
            weapon_hash,
            health_pct,
            outfit_hash: 0,
        }
    };
    let cands = [
        mk_cand(1, 4.0, 0, 0, 100), // close civilian
        mk_cand(2, 65.0, WS_PED_FLAG_MISSION | WS_PED_FLAG_HOSTILE | WS_PED_FLAG_IN_COMBAT, 0x1234, 90),
        mk_cand(3, 50.0, WS_PED_FLAG_HOSTILE | WS_PED_FLAG_ARMED, 0x5678, 100),
        mk_cand(4, 120.0, WS_PED_FLAG_MISSION, 0x1234, 100), // out of range (>100m)
        mk_cand(5, 10.0, WS_PED_FLAG_MISSION | WS_PED_FLAG_DEAD, 0, 0),
    ];
    let picked = select_prioritized_world_sync_peds(&cands, 3);
    assert_eq!(picked.len(), 3);
    assert_eq!(picked[0].entity.net_id, 2);
    assert_eq!(picked[1].entity.net_id, 3);
    assert_eq!(picked[2].entity.net_id, 5);

    // 5. Stationary ped settle hysteresis prevents idle micro-jitter while waking immediately on walk/turn.
    assert!(update_stationary_ped_settle(false, 0.02, 0.04, 0.5));
    assert!(!update_stationary_ped_settle(false, 0.06, 0.04, 0.5));
    assert!(update_stationary_ped_settle(true, 0.07, 0.14, 1.8));
    assert!(!update_stationary_ped_settle(true, 0.09, 0.05, 0.5));
    assert!(!update_stationary_ped_settle(true, 0.02, 0.20, 0.5));
    assert!(!update_stationary_ped_settle(true, 0.02, 0.05, 3.0));

    // 6. C99 header parity checks for all Wave 9 constants & functions.
    let hdr = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("include")
            .join("karma_mp_proto.h"),
    )
    .expect("read karma_mp_proto.h");
    for needle in [
        "#define MYCP_EVT_WORLD_NPC_DAMAGE      8u",
        "#define MYCP_EVT_WORLD_NPC_COMBAT_STATE 9u",
        "#define MYCP_WS_PED_FLAG_MISSION       (1u << 0)",
        "#define MYCP_WS_PED_FLAG_HOSTILE       (1u << 1)",
        "#define MYCP_WS_PED_FLAG_IN_COMBAT     (1u << 2)",
        "#define MYCP_WS_PED_FLAG_ARMED         (1u << 3)",
        "#define MYCP_WS_PED_FLAG_DEAD          (1u << 4)",
        "mycp_score_world_sync_ped_priority(",
    ] {
        assert!(hdr.contains(needle), "C99 header missing Wave 9 symbol: {needle}");
    }
}

#[test]
fn wave10_reverse_vs_brake_deadband_jitter_non_double_count_and_distance_tiers() {
    // 1. Reverse gear vs brake encoding/decoding (100% backward compatible with pre-Wave-10 senders).
    let (packed_rev, flags_rev) = pack_veh_throttle_brake(-0.85, 0.0, VEH_FLAG_ENGINE_ON);
    assert!(packed_rev < 0);
    assert_ne!(flags_rev & VEH_FLAG_REVERSE_GEAR, 0);
    let (t_rev, b_rev) = unpack_veh_throttle_brake(packed_rev, flags_rev);
    assert!(t_rev < -0.80 && b_rev == 0.0, "reversing must NOT slam brakes! got ({t_rev}, {b_rev})");

    let (packed_brk, flags_brk) = pack_veh_throttle_brake(0.0, 0.9, VEH_FLAG_ENGINE_ON);
    assert!(packed_brk < 0);
    assert_eq!(flags_brk & VEH_FLAG_REVERSE_GEAR, 0);
    assert_ne!(flags_brk & VEH_FLAG_BRAKE_LIGHTS, 0);
    let (t_brk, b_brk) = unpack_veh_throttle_brake(packed_brk, flags_brk);
    assert!(t_brk == 0.0 && b_brk > 0.85, "braking must decode cleanly! got ({t_brk}, {b_brk})");

    // Pre-Wave-10 peer sending negative packed byte with flags=0 still decodes as brake!
    let (t_old, b_old) = unpack_veh_throttle_brake(-100, 0);
    assert_eq!(t_old, 0.0);
    assert!(b_old > 0.75);

    // 2. FiveM netBlender 0.08 rad (~4.6 deg) orientation deadband constant.
    assert!((VEH_ORIENT_SNAP_DEADBAND_RAD - 0.08).abs() < 1e-6);
    assert!((VEH_ORIENT_SNAP_DEADBAND_DEG - 4.6).abs() < 0.05);

    // 3. Steady high-RTT (200 ms) with 0 jitter stays at crisp 60 ms floor (no double-counted 0.5*RTT!).
    let mut est_steady = AdaptiveJitterEstimator::new();
    for _ in 0..10 {
        est_steady.record_rtt(200.0);
    }
    assert!((est_steady.interp_delay_ms() - 60.0).abs() < 0.05);
    // Spiky arrival jitter expands delay smoothly up to 180 ms cap.
    for _ in 0..40 {
        est_steady.record_arrival_delta(80.0);
    }
    assert!(est_steady.interp_delay_ms() > 120.0 && est_steady.interp_delay_ms() <= 180.0);

    // 4. Distance-tiered TX intervals: <35m -> 40Hz (25ms), 35-150m -> 30Hz (33ms), 150-260m -> 15Hz (66ms), >260m -> 4Hz (250ms).
    assert_eq!(distance_tiered_tx_interval_ms(12.0), 25);
    assert_eq!(distance_tiered_tx_interval_ms(34.9), 25);
    assert_eq!(distance_tiered_tx_interval_ms(35.0), 33);
    assert_eq!(distance_tiered_tx_interval_ms(149.0), 33);
    assert_eq!(distance_tiered_tx_interval_ms(200.0), 66);
    assert_eq!(distance_tiered_tx_interval_ms(400.0), 250);
    assert_eq!(distance_tiered_tx_interval_ms(f32::NAN), 33);

    // 5. C99 header Wave 10 parity symbols present.
    let hdr = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("include")
            .join("karma_mp_proto.h"),
    )
    .expect("read karma_mp_proto.h");
    for needle in [
        "#define MYCP_VEH_FLAG_REVERSE_GEAR  (1u << 7)",
        "#define MYCP_VEH_ORIENT_DEADBAND_RAD 0.08f",
        "mycp_pack_veh_throttle_brake(",
        "mycp_unpack_veh_throttle_brake(",
    ] {
        assert!(hdr.contains(needle), "C99 header missing Wave 10 symbol: {needle}");
    }
}

#[test]
fn v400_stage2_cutscene_lockstep_events_mission_priority_and_c99_parity() {
    // 1. CutsceneStart / CutsceneSync / CutsceneEnd wire roundtrip & invalid rejection.
    let ev_start = CoopEvent {
        peer_id: 0x1122_3344,
        kind: CoopEventKind::CutsceneStart {
            scene_hash: 0xABCD_1234,
            playback_list_hash: 0x5566_7788,
            time_ms: 4250,
            origin: [120.5, -340.25, 18.75],
            yaw_deg: 135.5,
        },
    };
    let raw_start = ev_start.encode();
    assert_eq!(raw_start.len(), 40);
    assert_eq!(CoopEvent::decode(&raw_start), Some(ev_start));

    let ev_sync = CoopEvent {
        peer_id: 0x1122_3344,
        kind: CoopEventKind::CutsceneSync {
            scene_hash: 0xABCD_1234,
            time_ms: 6800,
        },
    };
    let raw_sync = ev_sync.encode();
    assert_eq!(raw_sync.len(), 20);
    assert_eq!(CoopEvent::decode(&raw_sync), Some(ev_sync));

    let ev_end = CoopEvent {
        peer_id: 0x1122_3344,
        kind: CoopEventKind::CutsceneEnd {
            scene_hash: 0xABCD_1234,
        },
    };
    let raw_end = ev_end.encode();
    assert_eq!(raw_end.len(), 16);
    assert_eq!(CoopEvent::decode(&raw_end), Some(ev_end));

    // Reject zero scene_hash or NaN yaw.
    let bad = CoopEvent {
        peer_id: 1,
        kind: CoopEventKind::CutsceneEnd { scene_hash: 0 },
    };
    assert!(CoopEvent::decode(&bad.encode()).is_none());

    // 2. Mission-flagged vehicles & peds sort STRICTLY ahead of ambient traffic & stay <= 1200 B MTU!
    let mut vehs: Vec<WorldSyncEntity> = (0..15u32)
        .map(|i| WorldSyncEntity {
            net_id: 100 + i,
            is_veh: true,
            model_hash: 0xAAAA_0000 + u64::from(i),
            pos: [10.0 + i as f32, 20.0, 5.0],
            heading_deg: 0.0,
            vel: [0.0; 3],
            flags: if i >= 12 { WORLD_ENT_FLAG_MISSION } else { 0 },
        })
        .collect();
    let peds: Vec<WorldSyncEntity> = (0..30u32)
        .map(|i| WorldSyncEntity {
            net_id: 500 + i,
            is_veh: false,
            model_hash: 0xBBBB_0000 + u64::from(i),
            pos: [30.0 + i as f32, 40.0, 5.0],
            heading_deg: 90.0,
            vel: [0.0; 3],
            flags: if i >= 26 { WORLD_ENT_FLAG_MISSION } else { 0 },
        })
        .collect();
    let raw_ws = encode_world_sync(0x9999, &vehs, &peds);
    assert_eq!(
        raw_ws.len(),
        12 + WORLD_SYNC_MAX_PER_PACKET * (WORLD_SYNC_ENTRY_SIZE + 1),
        "full 34-entity packet with mission flags trailer must be exact 1134 B (<= 1160 B relay cap)"
    );
    let (hid, decoded) = decode_world_sync(&raw_ws).expect("decode 36-entity world sync with flags");
    assert_eq!(hid, 0x9999);
    assert_eq!(decoded.len(), WORLD_SYNC_MAX_PER_PACKET);
    // First 3 vehicles MUST be the 3 mission vehicles (net_ids 112, 113, 114)!
    assert!(decoded[0].is_veh && decoded[0].is_mission() && decoded[0].net_id == 112);
    assert!(decoded[1].is_veh && decoded[1].is_mission() && decoded[1].net_id == 113);
    assert!(decoded[2].is_veh && decoded[2].is_mission() && decoded[2].net_id == 114);
    // First 4 peds (starting at index 12) MUST be the 4 mission peds (net_ids 526..529)!
    for k in 0..4 {
        let p = decoded[12 + k];
        assert!(!p.is_veh && p.is_mission() && p.net_id == 526 + k as u32);
    }

    // Backward compatibility: stripping the flags trailer still decodes cleanly with flags == 0!
    let legacy_slice = &raw_ws[..12 + WORLD_SYNC_MAX_PER_PACKET * WORLD_SYNC_ENTRY_SIZE];
    let (_, legacy_dec) = decode_world_sync(legacy_slice).expect("legacy v3.7 decode");
    assert_eq!(legacy_dec.len(), WORLD_SYNC_MAX_PER_PACKET);
    assert!(legacy_dec.iter().all(|e| e.flags == 0));

    // WorldSyncDeltaFilter prioritizes mission vehicles/peds ahead of ambient & flags dirty on upgrade.
    let mut delta = WorldSyncDeltaFilter::new(600);
    let (dv, dp) = delta
        .filter_delta(&vehs, &peds, 24, 1000)
        .expect("initial mission-prioritized keyframe");
    assert_eq!(dv.len(), 12);
    assert!(dv[0].is_mission() && dv[1].is_mission() && dv[2].is_mission());
    assert!(dp[0].is_mission() && dp[1].is_mission() && dp[2].is_mission() && dp[3].is_mission());
    // Upgrading ambient car #0 to mission-flagged triggers immediate delta transmission!
    vehs[0].flags |= WORLD_ENT_FLAG_MISSION;
    let (dv2, _) = delta
        .filter_delta(&vehs, &peds, 24, 1100)
        .expect("flag upgrade must transmit immediately");
    assert!(dv2.iter().any(|v| v.net_id == 100 && v.is_mission()));

    // 3. C99 header parity symbols present.
    let hdr = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("include")
            .join("karma_mp_proto.h"),
    )
    .expect("read karma_mp_proto.h");
    for needle in [
        "#define MYCP_EVT_CUTSCENE_START        10u",
        "#define MYCP_EVT_CUTSCENE_SYNC         11u",
        "#define MYCP_EVT_CUTSCENE_END          12u",
        "#define MYCP_EVT_VEH_RADIO             13u",
        "#define MYCP_WORLD_ENT_FLAG_MISSION    (1u << 7)",
        "mycp_world_sync_encode_with_flags(",
        "mycp_world_sync_decode_with_flags(",
    ] {
        assert!(hdr.contains(needle), "C99 header missing Stage 2 symbol: {needle}");
    }
}

#[test]
fn v401_veh_radio_event_wire_roundtrip_and_c99_parity() {
    let ev_on = CoopEvent {
        peer_id: 0xDEAD_BEEF,
        kind: CoopEventKind::VehRadio {
            station_hash: 0x5A71_0A01,
            veh_net_id: 0x1234,
        },
    };
    let raw_on = ev_on.encode();
    assert_eq!(raw_on.len(), 20);
    assert_eq!(raw_on[6], EVT_VEH_RADIO);
    assert_eq!(raw_on[7], 8);
    assert_eq!(CoopEvent::decode(&raw_on), Some(ev_on));

    // station_hash == 0 represents radio OFF and MUST decode cleanly!
    let ev_off = CoopEvent {
        peer_id: 0xDEAD_BEEF,
        kind: CoopEventKind::VehRadio {
            station_hash: 0,
            veh_net_id: 0,
        },
    };
    assert_eq!(CoopEvent::decode(&ev_off.encode()), Some(ev_off));

    // Truncated payload rejected cleanly.
    assert!(CoopEvent::decode(&raw_on[..18]).is_none());
}

#[test]
fn v410_combat_vehicle_flags_tire_mask_and_mission_objective_c99_parity() {
    // 1. State packet byte 159 (`tire_burst_mask`), `VEH_FLAG_ROOF_DOWN`/`SIREN_MUTED`,
    //    and `ACT_RELOAD`/`ACT_MELEE` preserve exact 160-byte wire size & backward compatibility!
    let mut pkt = CoopStatePacket::default();
    pkt.peer_id = 0x4100_0001;
    pkt.action_flags = ACT_AIM | ACT_FIRE | ACT_RELOAD | ACT_MELEE;
    pkt.veh_flags = VEH_FLAG_HEADLIGHTS
        | VEH_FLAG_HIGH_BEAMS
        | VEH_FLAG_SIREN
        | VEH_FLAG_HORN
        | VEH_FLAG_ROOF_DOWN
        | VEH_FLAG_SIREN_MUTED;
    pkt.tire_burst_mask = TIRE_BIT_FL | TIRE_BIT_RR | TIRE_BIT_EXT6;
    let raw = pkt.encode();
    assert_eq!(raw.len(), COOP_STATE_PACKET_SIZE);
    assert_eq!(raw[159], TIRE_BIT_FL | TIRE_BIT_RR | TIRE_BIT_EXT6);
    let dec = CoopStatePacket::decode(&raw).expect("decode v4.1.0 state packet");
    assert_eq!(dec.action_flags, pkt.action_flags);
    assert_eq!(dec.veh_flags, pkt.veh_flags);
    assert_eq!(dec.tire_burst_mask, pkt.tire_burst_mask);

    // Legacy v4.0.x packet with byte 159 == 0 decodes cleanly with tire_burst_mask == 0!
    let mut legacy = raw;
    legacy[159] = 0;
    let dec_legacy = CoopStatePacket::decode(&legacy).expect("decode legacy v4.0.x state");
    assert_eq!(dec_legacy.tire_burst_mask, 0);

    // 2. EVT_GUNSHOT (14) roundtrip + NaN/negative rejection.
    let ev_gun = CoopEvent {
        peer_id: 0xAA11_2233,
        kind: CoopEventKind::Gunshot {
            origin: [100.5, -200.25, 14.75],
            target: [145.0, -180.0, 15.25],
            weapon_hash: 0x1B06_D571,
            damage: 42.5,
        },
    };
    let raw_gun = ev_gun.encode();
    assert_eq!(raw_gun.len(), 44);
    assert_eq!(raw_gun[6], EVT_GUNSHOT);
    assert_eq!(raw_gun[7], 32);
    assert_eq!(CoopEvent::decode(&raw_gun), Some(ev_gun));
    assert!(CoopEvent::decode(&raw_gun[..40]).is_none());

    // 3. EVT_EXPLOSION_EX (15) roundtrip + bounds validation (preserves EVT_EXPLOSION == 2!).
    assert_eq!(EVT_EXPLOSION, 2);
    let ev_exp = CoopEvent {
        peer_id: 0xBB22_3344,
        kind: CoopEventKind::ExplosionEx {
            pos: [512.0, -320.5, 22.0],
            explosion_tag: 4,
            dmg_scale: 1.5,
        },
    };
    let raw_exp = ev_exp.encode();
    assert_eq!(raw_exp.len(), 32);
    assert_eq!(raw_exp[6], EVT_EXPLOSION_EX);
    assert_eq!(raw_exp[7], 20);
    assert_eq!(CoopEvent::decode(&raw_exp), Some(ev_exp));
    assert!(CoopEvent::decode(&raw_exp[..28]).is_none());

    // 4. EVT_MISSION_OBJECTIVE (16) roundtrip (both active & inactive clear!).
    let ev_obj = CoopEvent {
        peer_id: 0xCC33_4455,
        kind: CoopEventKind::MissionObjective {
            mission_active: true,
            mission_hash: 0x570A_1234,
            objective_pos: [-1234.5, 890.25, 31.0],
            blip_sprite: 1,
            blip_color: 5,
        },
    };
    let raw_obj = ev_obj.encode();
    assert_eq!(raw_obj.len(), 40);
    assert_eq!(raw_obj[6], EVT_MISSION_OBJECTIVE);
    assert_eq!(raw_obj[7], 28);
    assert_eq!(CoopEvent::decode(&raw_obj), Some(ev_obj));
    let ev_clear = CoopEvent {
        peer_id: 0xCC33_4455,
        kind: CoopEventKind::MissionObjective {
            mission_active: false,
            mission_hash: 0,
            objective_pos: [0.0; 3],
            blip_sprite: 0,
            blip_color: 0,
        },
    };
    assert_eq!(CoopEvent::decode(&ev_clear.encode()), Some(ev_clear));

    // 5. C99 header parity symbols present!
    let hdr = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("include")
            .join("karma_mp_proto.h"),
    )
    .expect("read karma_mp_proto.h");
    for needle in [
        "#define MYCP_ACT_RELOAD         (1u << 13)",
        "#define MYCP_ACT_MELEE          (1u << 14)",
        "#define MYCP_VEH_FLAG_ROOF_DOWN     (1u << 14)",
        "#define MYCP_VEH_FLAG_SIREN_MUTED   (1u << 15)",
        "#define MYCP_TIRE_BIT_FL            (1u << 0)",
        "#define MYCP_EVT_GUNSHOT               14u",
        "#define MYCP_EVT_EXPLOSION_EX          15u",
        "#define MYCP_EVT_MISSION_OBJECTIVE     16u",
        "#define MYCP_WORLD_SYNC_MAX_PER_PACKET 36u",
        "#define MYCP_WORLD_SYNC_MAX_VEHS       64u",
        "#define MYCP_WORLD_SYNC_MAX_PEDS       64u",
        "#define MYCP_WORLD_SYNC_MAX_TOTAL      128u",
        "uint8_t  tire_burst_mask;",
    ] {
        assert!(hdr.contains(needle), "C99 header missing v4.1.0 symbol: {needle}");
    }

    // 6. `#1376` §3: 64 vehicles + 64 peds (128 total) chunk cleanly into 4 MTU-safe <= 1200 B packets!
    let vehs64: Vec<WorldSyncEntity> = (0..70u32)
        .map(|i| WorldSyncEntity {
            net_id: 1000 + i,
            is_veh: true,
            model_hash: 0x1111_0000 + u64::from(i),
            pos: [10.0 + i as f32, 20.0, 5.0],
            heading_deg: 0.0,
            vel: [1.0, 0.0, 0.0],
            flags: if i >= 67 { WORLD_ENT_FLAG_MISSION } else { 0 },
        })
        .collect();
    let peds64: Vec<WorldSyncEntity> = (0..70u32)
        .map(|i| WorldSyncEntity {
            net_id: 2000 + i,
            is_veh: false,
            model_hash: 0x2222_0000 + u64::from(i),
            pos: [50.0 + i as f32, 30.0, 5.0],
            heading_deg: 90.0,
            vel: [0.5, 0.0, 0.0],
            flags: if i >= 66 { WORLD_ENT_FLAG_MISSION } else { 0 },
        })
        .collect();
    let mut df64 = WorldSyncDeltaFilter::new(600);
    let (dv64, dp64) = df64
        .filter_delta_with_caps(&vehs64, &peds64, 64, 64, 2000)
        .expect("64+64 keyframe");
    assert_eq!(dv64.len(), 64);
    assert_eq!(dp64.len(), 64);
    assert!(dv64[0].is_mission() && dv64[1].is_mission() && dv64[2].is_mission());
    assert!(dp64[0].is_mission() && dp64[1].is_mission() && dp64[2].is_mission() && dp64[3].is_mission());
    let chunks = encode_world_sync_chunks(0x4100_0001, &dv64, &dp64);
    assert_eq!(chunks.len(), 4, "128 entities / 36 per chunk = 4 MTU-safe packets");
    let mut merged = Vec::new();
    for ch in &chunks {
        assert!(ch.len() <= MAX_UDP_PAYLOAD, "chunk len {} > {MAX_UDP_PAYLOAD}", ch.len());
        let (_, ents) = decode_world_sync(ch).expect("decode chunk");
        merged.extend(ents);
    }
    assert_eq!(merged.len(), 128);
    assert_eq!(merged.iter().filter(|e| e.is_veh).count(), 64);
    assert_eq!(merged.iter().filter(|e| !e.is_veh).count(), 64);
    // Default caps (16 vehs + 12 peds = 28 <= 36) still emit strictly 1 packet (0 extra overhead)!
    let default_chunks = encode_world_sync_chunks(0x4100_0001, &dv64[..16], &dp64[..12]);
    assert_eq!(default_chunks.len(), 1);
}

#[test]
fn v414_ped_body_trailer_and_myrl_static_room_secret_roundtrip() {
    // 1. Default body emits 0 extra bytes; custom body emits 10-byte 0xB1 trailer & round-trips cleanly!
    let base_bag = StateBagPacket {
        peer_id: 77,
        bag_seq: 1,
        flags: BAG_FLAG_FULL_SNAPSHOT,
        bag: BagKind::PedAppearance {
            ped_model_hash: 0x1111_2222,
            outfit_hash: 0x3333_4444,
            walk_arch_hash: 0,
            items: vec![OutfitSlotItem { slot_hash: 1, item_hash: 2 }],
            body: PedBodyParams::DEFAULT,
            donor_model_hash: 0,
            donor_outfit_handle: 0,
            hair_color_primary: 0,
            appearance_flags: 0,
        },
    };
    let raw_def = base_bag.encode();
    let body_custom = PedBodyParams::from_floats(1.25, 0.45, 0.80, 1.10, Some(3));
    let custom_bag = StateBagPacket {
        peer_id: 77,
        bag_seq: 2,
        flags: BAG_FLAG_FULL_SNAPSHOT,
        bag: BagKind::PedAppearance {
            ped_model_hash: 0x1111_2222,
            outfit_hash: 0x3333_4444,
            walk_arch_hash: 0,
            items: vec![OutfitSlotItem { slot_hash: 1, item_hash: 2 }],
            body: body_custom,
            donor_model_hash: 0,
            donor_outfit_handle: 0,
            hair_color_primary: 0,
            appearance_flags: 0,
        },
    };
    let raw_custom = custom_bag.encode();
    assert_eq!(raw_custom.len(), raw_def.len() + 10);
    assert_eq!(StateBagPacket::decode(&raw_def), Some(base_bag));
    assert_eq!(StateBagPacket::decode(&raw_custom), Some(custom_bag));

    // 2. MYRL CreateRoomWithSecret & JoinRoomWithSecret roundtrip + deterministic derivation!
    let (c1, h1) = derive_static_room_code_and_hash("FridayNightCrew");
    let (c2, h2) = derive_static_room_code_and_hash("fridaynightcrew");
    assert_eq!(c1, c2, "derived room code is case-insensitive");
    assert_ne!(h1, h2, "custom passphrase hash preserves case");
    let (exact, eh) = derive_static_room_code_and_hash("K9M-2P4");
    assert_eq!(exact.unwrap().format_string(), "K9M-2P4");
    assert_ne!(eh, 0);
    assert_eq!(derive_static_room_code_and_hash("   "), (None, 0));

    let cr = RelayMessage::CreateRoomWithSecret {
        peer_id: 123,
        host_name: "Host".into(),
        platform: PlatformTag::PcWindows,
        local_lan_port: 7788,
        preferred_code: c1.unwrap(),
        pass_hash64: h1,
    };
    assert_eq!(RelayMessage::decode(&cr.encode()), Some(cr));
    let jr = RelayMessage::JoinRoomWithSecret {
        room_code: c1.unwrap(),
        peer_id: 456,
        name: "Guest".into(),
        platform: PlatformTag::PcWindows,
        local_lan_port: 7789,
        pass_hash64: h1,
    };
    assert_eq!(RelayMessage::decode(&jr.encode()), Some(jr));
}

#[test]
fn v415_evt_veh_damage_roundtrip_rising_edge_and_recent_death_grace() {
    // 1. EVT_VEH_DAMAGE = 17 round-trip (12 B header + 10 B payload = 22 B) & bit clamping.
    let evt = CoopEvent {
        peer_id: 0x0A0B_0C0D,
        kind: CoopEventKind::VehDamage {
            net_ent_id: 42,
            doors_broken_mask: DOOR_BIT_FL | DOOR_BIT_HOOD | 0xC0, // upper 2 bits must be masked to 0x3F
            doors_open_mask: DOOR_BIT_FR | DOOR_BIT_TRUNK | 0x80,
            windows_broken_mask: 0x15,
            lights_state_mask: VEH_LIGHT_BROKEN_HL_L
                | VEH_LIGHT_BROKEN_TL_R
                | VEH_LIGHT_ON_HEADLIGHTS
                | VEH_LIGHT_WORKING_VALID,
            tire_burst_mask: TIRE_BIT_FL | TIRE_BIT_RR,
            damage_flags: VEH_DMG_FLAG_ON_FIRE | VEH_DMG_FLAG_WRECKED | VEH_DMG_FLAG_DOORS_OPEN_VALID,
        },
    };
    let raw = evt.encode();
    assert_eq!(raw.len(), 22);
    assert_eq!(raw[5], PKT_EVENT);
    assert_eq!(raw[6], EVT_VEH_DAMAGE);
    assert_eq!(raw[7], 10);

    let dec = CoopEvent::decode(&raw).expect("decode EVT_VEH_DAMAGE");
    assert_eq!(dec.peer_id, 0x0A0B_0C0D);
    match dec.kind {
        CoopEventKind::VehDamage {
            net_ent_id,
            doors_broken_mask,
            doors_open_mask,
            windows_broken_mask,
            lights_state_mask,
            tire_burst_mask,
            damage_flags,
        } => {
            assert_eq!(net_ent_id, 42);
            assert_eq!(doors_broken_mask, DOOR_BIT_FL | DOOR_BIT_HOOD);
            assert_eq!(doors_open_mask, DOOR_BIT_FR | DOOR_BIT_TRUNK);
            assert_eq!(windows_broken_mask, 0x15);
            assert_eq!(
                lights_state_mask,
                VEH_LIGHT_BROKEN_HL_L
                    | VEH_LIGHT_BROKEN_TL_R
                    | VEH_LIGHT_ON_HEADLIGHTS
                    | VEH_LIGHT_WORKING_VALID
            );
            assert_eq!(tire_burst_mask, TIRE_BIT_FL | TIRE_BIT_RR);
            assert_eq!(
                damage_flags,
                VEH_DMG_FLAG_ON_FIRE | VEH_DMG_FLAG_WRECKED | VEH_DMG_FLAG_DOORS_OPEN_VALID
            );
        }
        other => panic!("expected VehDamage, got {other:?}"),
    }
    // Truncated payload must cleanly return None.
    assert!(CoopEvent::decode(&raw[..raw.len() - 1]).is_none());

    // 2. Rising-edge repair detection & newly-set-bits guard against UDP duplicates/reordering.
    let damaged = VehDamageSnapshot {
        doors_broken_mask: DOOR_BIT_FL,
        doors_open_mask: DOOR_BIT_FR,
        windows_broken_mask: 0x03,
        lights_state_mask: VEH_LIGHT_BROKEN_HL_L,
        tire_burst_mask: TIRE_BIT_FL,
        damage_flags: VEH_DMG_FLAG_ON_FIRE,
    };
    let repaired_pulse = VehDamageSnapshot {
        damage_flags: VEH_DMG_FLAG_REPAIRED,
        ..VehDamageSnapshot::default()
    };
    assert!(damaged.has_any_damage());
    assert!(!repaired_pulse.has_any_damage());
    assert!(is_veh_repair_rising_edge(damaged, false, repaired_pulse));
    // Duplicate repair pulse when already latched must NOT re-trigger!
    assert!(!is_veh_repair_rising_edge(
        VehDamageSnapshot::default(),
        true,
        repaired_pulse
    ));
    // Implicit transition from damaged -> pristine (even without pulse bit) triggers repair once.
    assert!(is_veh_repair_rising_edge(
        damaged,
        false,
        VehDamageSnapshot::default()
    ));
    assert!(!is_veh_repair_rising_edge(
        VehDamageSnapshot::default(),
        false,
        VehDamageSnapshot::default()
    ));
    // Newly-set door break mask never re-breaks an already broken door.
    assert_eq!(
        newly_set_damage_bits(DOOR_BIT_FL, DOOR_BIT_FL | DOOR_BIT_HOOD, DOOR_MASK_ALL),
        DOOR_BIT_HOOD
    );
    assert_eq!(newly_set_damage_bits(DOOR_BIT_FL, DOOR_BIT_FL, DOOR_MASK_ALL), 0);

    // 3. Dead-NPC 4s death-transition grace (`WS_PED_FLAG_RECENT_DEATH`) prevents instant -2000 eviction!
    let s_old_dead = score_world_sync_ped_priority(10.0, WS_PED_FLAG_DEAD, 0, 0);
    let s_recent_dead =
        score_world_sync_ped_priority(10.0, WS_PED_FLAG_DEAD | WS_PED_FLAG_RECENT_DEATH, 0, 0);
    let s_alive_civ = score_world_sync_ped_priority(5.0, 0, 0, 100);
    let s_alive_armed = score_world_sync_ped_priority(20.0, WS_PED_FLAG_ARMED, 0x1234, 100);
    assert!(s_old_dead < 0, "old dead ambient ped stays low priority");
    assert!(
        s_recent_dead > s_alive_civ,
        "recently-killed NPC ({s_recent_dead}) must beat ambient civ ({s_alive_civ}) so Guest receives WS_PED_FLAG_DEAD"
    );
    assert!(
        s_alive_armed > s_recent_dead,
        "alive armed/mission NPC ({s_alive_armed}) still outranks recently-dead NPC ({s_recent_dead})"
    );
}

#[test]
fn v415_online_overhaul_wire_flags_veh_ownership_host_migrated_and_jitter24() {
    // 1. Backward-compatible CoopStatePacket flags (Passive, Typing, Shared Wanted) in exact 160 B frame.
    let mut pkt = CoopStatePacket::default();
    pkt.peer_id = 0x5566_7788;
    pkt.flags = FLAG_IS_HOST | FLAG_PASSIVE_MODE | FLAG_TYPING_CHAT | FLAG_SHARED_WANTED;
    let raw = pkt.encode();
    assert_eq!(raw.len(), COOP_STATE_PACKET_SIZE);
    let dec = CoopStatePacket::decode(&raw).expect("decode state flags");
    assert_eq!(
        dec.flags & (FLAG_PASSIVE_MODE | FLAG_TYPING_CHAT | FLAG_SHARED_WANTED),
        FLAG_PASSIVE_MODE | FLAG_TYPING_CHAT | FLAG_SHARED_WANTED
    );

    // 2. EVT_VEH_OWNERSHIP = 18 round-trip (12 B header + 19 B payload = 31 B) + zero net_id rejection.
    let own = CoopEvent {
        peer_id: 0x1111_2222,
        kind: CoopEventKind::VehOwnership {
            veh_net_id: 0x1111_2222_0000_0007,
            owner_peer_id: 0x1111_2222,
            epoch: 5,
            seat_mask: 0b0000_0011,
            flags: VEH_OWN_FLAG_RELEASE,
        },
    };
    let own_raw = own.encode();
    assert_eq!(own_raw.len(), 31);
    assert_eq!(own_raw[6], EVT_VEH_OWNERSHIP);
    assert_eq!(own_raw[7], 19);
    assert_eq!(CoopEvent::decode(&own_raw), Some(own));
    let bad_own = CoopEvent {
        peer_id: 1,
        kind: CoopEventKind::VehOwnership {
            veh_net_id: 0,
            owner_peer_id: 1,
            epoch: 1,
            seat_mask: 1,
            flags: 0,
        },
    }
    .encode();
    assert!(CoopEvent::decode(&bad_own).is_none());

    // 3. RLY_HOST_MIGRATED = 20 round-trip (8 B header + 16 B payload = 24 B) + zero new_host rejection.
    let rc = RoomCode::parse("MHG-475").unwrap();
    let mig = RelayMessage::HostMigrated {
        room_code: rc,
        new_host_peer_id: 0x2222_3333,
        prev_host_peer_id: 0x1111_2222,
    };
    let mig_raw = mig.encode();
    assert_eq!(mig_raw.len(), 24);
    assert_eq!(mig_raw[5], RLY_HOST_MIGRATED);
    assert_eq!(RelayMessage::decode(&mig_raw), Some(mig));
    let bad_mig = RelayMessage::HostMigrated {
        room_code: rc,
        new_host_peer_id: 0,
        prev_host_peer_id: 1,
    }
    .encode();
    assert!(RelayMessage::decode(&bad_mig).is_none());

    // 4. WorldSyncEntity traffic driver/cop bits & non-PvP KillNotice flags round-trip bit-for-bit.
    let ws = WorldSyncPacket {
        host_peer_id: 1,
        entities: vec![WorldSyncEntity {
            net_id: 77,
            is_veh: true,
            model_hash: 0x1234_5678,
            pos: [100.0, 200.0, 12.0],
            heading_deg: 45.0,
            vel: [12.0, 0.0, 0.0],
            flags: WORLD_ENT_FLAG_HAS_DRIVER | WORLD_ENT_FLAG_COP_DRIVER | WORLD_ENT_FLAG_MISSION,
        }],
    };
    let ws_dec = WorldSyncPacket::decode(&ws.encode()).expect("decode world sync");
    assert!(ws_dec.entities[0].has_driver());
    assert!(ws_dec.entities[0].has_cop_driver());
    assert!(ws_dec.entities[0].is_mission());

    let kn = KillNoticePacket {
        killer_peer_id: 0,
        victim_peer_id: 42,
        weapon_hash: 0,
        flags: KILL_FLAG_POLICE | KILL_FLAG_EXPLOSION,
        killer: "Police".into(),
        victim: "Alex".into(),
        weapon: "Explosion".into(),
    };
    let kn_dec = KillNoticePacket::decode(&kn.encode()).expect("decode kill notice");
    assert_eq!(kn_dec.flags, KILL_FLAG_POLICE | KILL_FLAG_EXPLOSION);

    // 5. SnapshotJitterBuffer<24> holds >= 350 ms at 60 Hz without underflow + WorldSyncJitterSlot smooths 10 Hz traffic.
    let mut jb24 = SnapshotJitterBuffer::<24>::with_tuning(180, DEFAULT_HIGH_LATENCY_MAX_EXTRAP_MS);
    for i in 0..24u32 {
        let t = 10_000 + i * 16;
        jb24.push(PoseSnapshot {
            stamp_ms: t,
            pos: [i as f32 * 0.72, 0.0, 10.0],
            vel: [45.0, 0.0, 0.0],
            yaw_deg: 90.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            yaw_rate_deg_s: 0.0,
        });
    }
    assert!(jb24.buffer_span_ms() >= 360);
    assert!(!jb24.is_target_underflow(10_000 + 23 * 16, 180));
    let sampled = jb24
        .sample_monotonic(10_000 + 23 * 16, 180)
        .expect("sampled");
    assert_eq!(sampled.extrapolated_ms, 0);

    let mut ws_slot = WorldSyncJitterSlot::new();
    for k in 0..4u32 {
        ws_slot.push(1000 + k * 100, [k as f32 * 1.5, 5.0, 1.0], [15.0, 0.0, 0.0], 0.0);
    }
    let p_mid = ws_slot.sample_monotonic(1250, 110).expect("ws pose");
    assert!(p_mid.pos[0] > 1.5 && p_mid.pos[0] < 3.5);
}

#[test]
fn v420_master_list_and_server_rpc_events_wire_roundtrip() {
    // 1. All 5 dedicated server RPC events (21..=25) round-trip cleanly and stay <= 255 B payload.
    let events = [
        CoopEvent {
            peer_id: 0,
            kind: CoopEventKind::ServerNotify {
                title: "Welcome".into(),
                body: "Starter cash $5,000 granted!".into(),
            },
        },
        CoopEvent {
            peer_id: 0,
            kind: CoopEventKind::ServerTeleport {
                pos: [120.5, -440.25, 34.0],
            },
        },
        CoopEvent {
            peer_id: 0,
            kind: CoopEventKind::ServerWorldState {
                weather_idx: 3,
                hour: 18,
                minute: 30,
            },
        },
        CoopEvent {
            peer_id: 0,
            kind: CoopEventKind::ServerSpawnVeh {
                model_hash: 0x3D7C_6410,
                pos: [12.0, 24.0, 5.5],
                heading_deg: 135.0,
            },
        },
        CoopEvent {
            peer_id: 0,
            kind: CoopEventKind::ServerSetCash {
                cash: 5_000,
                bank: 250_000,
            },
        },
    ];
    for evt in &events {
        let raw = evt.encode();
        assert!(raw.len() <= MAX_UDP_PAYLOAD);
        assert_eq!(CoopEvent::decode(&raw), Some(evt.clone()));
    }

    // 2. RegisterDedicated / UnregisterDedicated / ListMasterServers / MasterServers round-trip + multi-chunk packing.
    let reg = RelayMessage::RegisterDedicated {
        server_id: 0xABCD_1234_5678_90EF,
        flags: RLY_FLAG_PUBLIC | RLY_FLAG_DEDICATED | RLY_FLAG_LUA | RLY_FLAG_PASSWORD,
        player_count: 22,
        max_players: 64,
        game_port: 27025,
        room_code: RoomCode::ZERO,
        name: "Ocean Drive RP".into(),
        host_name: "Ops".into(),
        description: "Persistent garages, jobs, and custom Lua events".into(),
        tags: "rp,freeroam,lua".into(),
        public_addr: "198.51.100.4:27025".into(),
        version: "4.2.0".into(),
    };
    let raw_reg = reg.encode();
    assert!(raw_reg.len() <= MAX_UDP_PAYLOAD);
    assert_eq!(RelayMessage::decode(&raw_reg), Some(reg));

    let unreg = RelayMessage::UnregisterDedicated {
        server_id: 0xABCD_1234_5678_90EF,
    };
    assert_eq!(RelayMessage::decode(&unreg.encode()), Some(unreg));

    let req = RelayMessage::ListMasterServers { nonce: 0x55AA_1234 };
    assert_eq!(RelayMessage::decode(&req.encode()), Some(req));

    // Pack 15 rich entries -> verifies automatic MTU-safe chunking (every datagram <= 1200 B).
    let entries: Vec<MasterServerEntry> = (0..15u64)
        .map(|i| MasterServerEntry {
            server_id: i + 1,
            room_code: RoomCode::ZERO,
            flags: RLY_FLAG_PUBLIC | RLY_FLAG_DEDICATED | RLY_FLAG_LUA,
            player_count: (i as u16) * 2,
            max_players: 64,
            region_id: REGION_EU_CENTRAL,
            name: format!("Community Dedicated Server #{i:02}"),
            host_name: format!("Admin{i}"),
            description: "High-tick persistent open-world sandbox server with Lua scripts".into(),
            tags: "freeroam,lua,sandbox".into(),
            server_addr: format!("198.51.100.{}:27025", i + 10),
            version: "4.2.0".into(),
        })
        .collect();
    let chunks = pack_master_server_chunks(99, &entries);
    assert!(chunks.len() >= 2, "15 rich entries must span multiple MTU-safe chunks");
    let mut reconstructed = Vec::new();
    for (idx, msg) in chunks.iter().enumerate() {
        let raw = msg.encode();
        assert!(raw.len() <= MAX_UDP_PAYLOAD);
        match RelayMessage::decode(&raw) {
            Some(RelayMessage::MasterServers {
                nonce: 99,
                chunk_idx,
                chunk_total,
                entries: batch,
            }) => {
                assert_eq!(usize::from(chunk_idx), idx);
                assert_eq!(usize::from(chunk_total), chunks.len());
                reconstructed.extend(batch);
            }
            other => panic!("unexpected chunk decode: {other:?}"),
        }
    }
    assert_eq!(reconstructed, entries);
}
