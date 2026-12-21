//! Standalone KARMA Online Desktop Server Browser, Profile Manager, and Dedicated Server Host UI.

pub mod app;
pub mod config_gen;
pub mod host_proc;
pub mod master_client;
pub mod model;
pub mod png_encode;
pub mod theme;
pub mod updater;

#[cfg(test)]
mod tests {
    use crate::config_gen::{
        DirectConnectTarget, generate_server_toml, is_karma_proxy_dll, parse_direct_connect,
        split_launch_args, stage_join_files,
    };
    use crate::model::{
        AUTO_JOIN_SCHEMA_VERSION, AutoJoinPayload, CharacterPreset, DllInstallMode,
        HostServerConfig, LauncherProfile, ServerFilter, compute_filter_counts, demo_servers,
        filter_servers, load_profile, save_profile,
    };
    use crate::png_encode::encode_rgba_png;

    #[test]
    fn filter_pills_and_search_match_correctly() {
        let servers = demo_servers();
        let counts = compute_filter_counts(&servers);
        assert_eq!(counts.all, 5);
        assert_eq!(counts.has_space, 4);
        assert_eq!(counts.no_password, 4);
        assert_eq!(counts.dedicated, 4);

        let ded = filter_servers(&servers, ServerFilter::Dedicated, "");
        assert_eq!(ded.len(), 4);
        assert!(ded.iter().all(|s| s.is_dedicated));

        let no_pw = filter_servers(&servers, ServerFilter::NoPassword, "");
        assert_eq!(no_pw.len(), 4);
        assert!(no_pw.iter().all(|s| !s.password_required));

        let space = filter_servers(&servers, ServerFilter::HasSpace, "");
        assert_eq!(space.len(), 4);
        assert!(space.iter().all(|s| s.players < s.max_players));

        let by_tag = filter_servers(&servers, ServerFilter::All, "DRIFT");
        assert_eq!(by_tag.len(), 1);
        assert!(by_tag[0].name.contains("Drift"));

        let by_code = filter_servers(&servers, ServerFilter::All, "hwy-7k9");
        assert_eq!(by_code.len(), 1);
        assert_eq!(by_code[0].room_code, "HWY-7K9");
    }

    #[test]
    fn profile_persistence_roundtrip_preserves_uid_favorites_and_characters() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("sub").join("karma_online_profile.json");

        let mut profile = LauncherProfile::default();
        assert_eq!(profile.player_uid.len(), 32);
        profile.display_name = "CoastalDriver".to_owned();
        profile.runner_exe_path = r"D:\Runners\ExampleRunner.exe".to_owned();
        profile.install_mode = DllInstallMode::VersionDll;
        profile.custom_relays = vec!["10.0.0.5:27019".to_owned()];
        profile.characters.push(CharacterPreset {
            id: "char-racer".to_owned(),
            name: "Night Racer".to_owned(),
            model_hash: "0x1234abcd".to_owned(),
            notes: "Drift loadout".to_owned(),
        });
        profile.selected_character_id = Some("char-racer".to_owned());
        let demo = demo_servers();
        assert!(profile.toggle_favorite(&demo[0]));
        assert!(profile.is_favorite(&demo[0]));

        save_profile(&path, &profile).expect("save profile");
        let loaded = load_profile(&path);
        assert_eq!(loaded.display_name, "CoastalDriver");
        assert_eq!(loaded.player_uid, profile.player_uid);
        assert_eq!(loaded.install_mode, DllInstallMode::VersionDll);
        assert_eq!(loaded.active_character_model_hash(), "0x1234abcd");
        assert_eq!(loaded.favorite_servers.len(), 1);
        assert_eq!(loaded.custom_relays, vec!["10.0.0.5:27019"]);
    }

    #[test]
    fn server_toml_generation_escapes_and_clamps_cleanly() {
        let mut cfg = HostServerConfig::default();
        cfg.name = "Crew \"Alpha\" Server".to_owned();
        cfg.tags = "freeroam, economy,  lua ".to_owned();
        cfg.max_players = 999; // clamps to 64
        cfg.password = "Secret\\Pass".to_owned();
        cfg.register_master_list = true;
        cfg.friendly_fire = true;
        cfg.fair_play_no_godmode = true;
        cfg.admins = "deadbeef01,  HostAdmin ".to_owned();

        let toml = generate_server_toml(&cfg);
        assert!(toml.contains("name = \"Crew \\\"Alpha\\\" Server\""));
        assert!(toml.contains("tags = \"freeroam,economy,lua\""));
        assert!(toml.contains("max_players = 64"));
        assert!(toml.contains("password = \"Secret\\\\Pass\""));
        assert!(toml.contains("public = true"));
        assert!(toml.contains("friendly_fire = true"));
        assert!(toml.contains("fair_play_no_godmode = true"));
        assert!(toml.contains("admins = [\"deadbeef01\", \"HostAdmin\"]"));
        assert!(toml.contains(
            "master_relays = [\"147.224.15.4:27019\", \"130.61.47.123:27019\", \"152.67.61.235:27019\"]"
        ));

        cfg.register_master_list = false;
        let private_toml = generate_server_toml(&cfg);
        assert!(private_toml.contains("public = false"));
        assert!(private_toml.contains("master_relays = []"));
    }

    #[test]
    fn auto_join_json_schema_v1_and_safe_dll_staging() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let runner_dir = tmp.path().join("runner");
        std::fs::create_dir_all(&runner_dir).unwrap();
        let runner_exe = runner_dir.join("dx12_runner.exe");
        std::fs::write(&runner_exe, b"MZ").unwrap();

        let bundled_dll = tmp.path().join("online_dxgi.dll");
        std::fs::write(&bundled_dll, b"MZ...KARMA DX12 Online-Only Proxy...").unwrap();
        assert!(is_karma_proxy_dll(&bundled_dll));

        let mut profile = LauncherProfile::default();
        profile.display_name = "TesterOne".to_owned();
        profile.characters[0].model_hash = "0xdeadbeef".to_owned();

        let srv = &demo_servers()[0];
        let payload = AutoJoinPayload::from_server(srv, "pw123", &profile);
        assert_eq!(payload.schema, AUTO_JOIN_SCHEMA_VERSION);
        assert_eq!(payload.mode, "dedicated");
        assert_eq!(payload.address, "147.224.15.4:27025");
        assert_eq!(payload.password, "pw123");
        assert_eq!(payload.character_model_hash, "0xdeadbeef");

        // 1. Clean staging places dxgi.dll + karmaStuff/auto_join.json
        let summary = stage_join_files(
            &runner_exe,
            Some(&bundled_dll),
            DllInstallMode::DxgiDll,
            &payload,
        )
        .expect("stage join files");
        assert!(summary.auto_join_path.is_file());
        assert!(runner_dir.join("dxgi.dll").is_file());
        let parsed: AutoJoinPayload =
            serde_json::from_str(&std::fs::read_to_string(&summary.auto_join_path).unwrap())
                .expect("valid auto_join.json");
        assert_eq!(parsed.schema, 1);
        assert_eq!(parsed.server_name, srv.name);
        assert_eq!(parsed.player_uid, profile.player_uid);

        // 2. Third-party non-KARMA DLL MUST NOT be overwritten!
        let foreign_dll = runner_dir.join("version.dll");
        std::fs::write(&foreign_dll, b"MZ...ThirdPartyGraphicsOverlay...").unwrap();
        assert!(!is_karma_proxy_dll(&foreign_dll));
        let err = stage_join_files(
            &runner_exe,
            Some(&bundled_dll),
            DllInstallMode::VersionDll,
            &payload,
        )
        .expect_err("must refuse overwriting non-KARMA DLL");
        assert!(err.to_string().contains("Refusing to overwrite non-KARMA"));
    }

    #[test]
    fn direct_connect_and_args_parser_and_png_encoder() {
        assert_eq!(
            parse_direct_connect("k7m-9p2", ""),
            Ok(DirectConnectTarget::RoomCode {
                code: "K7M-9P2".to_owned(),
                password: String::new(),
            })
        );
        assert_eq!(
            parse_direct_connect("k7m9p2:mysecret", ""),
            Ok(DirectConnectTarget::RoomCode {
                code: "K7M-9P2".to_owned(),
                password: "mysecret".to_owned(),
            })
        );
        assert_eq!(
            parse_direct_connect("147.224.15.4:27025", "pw"),
            Ok(DirectConnectTarget::IpPort {
                address: "147.224.15.4:27025".to_owned(),
                password: "pw".to_owned(),
            })
        );
        assert_eq!(
            parse_direct_connect("example.net", ""),
            Ok(DirectConnectTarget::IpPort {
                address: "example.net:27025".to_owned(),
                password: String::new(),
            })
        );
        assert_eq!(
            split_launch_args("--flag \"arg with spaces\" -x"),
            vec!["--flag", "arg with spaces", "-x"]
        );

        let rgba = vec![0x24, 0xE5, 0xDC, 0xFF, 0x0D, 0x11, 0x17, 0xFF, 0, 0, 0, 255, 255, 255, 255, 255];
        let png = encode_rgba_png(2, 2, &rgba).expect("encode 2x2 PNG");
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes([png[16], png[17], png[18], png[19]]), 2);
        assert_eq!(u32::from_be_bytes([png[20], png[21], png[22], png[23]]), 2);
    }

    #[test]
    fn master_server_conversion_and_multi_relay_dedup() {
        use crate::master_client::{merge_and_sort_servers, server_entry_from_master};
        use karma_mp_proto::{
            MasterServerEntry, REGION_EU_CENTRAL, REGION_US_EAST, RLY_FLAG_DEDICATED,
            RLY_FLAG_LUA, RLY_FLAG_PASSWORD, RLY_FLAG_PUBLIC, RoomCode,
        };

        let ded_us = server_entry_from_master(
            MasterServerEntry {
                server_id: 0x1122_3344_5566_7788,
                room_code: RoomCode::ZERO,
                flags: RLY_FLAG_PUBLIC | RLY_FLAG_DEDICATED | RLY_FLAG_LUA | RLY_FLAG_PASSWORD,
                player_count: 14,
                max_players: 32,
                region_id: REGION_US_EAST,
                name: "Coastal Dedicated".to_owned(),
                host_name: "Admin".to_owned(),
                description: "Lua economy server".to_owned(),
                tags: "rp, economy, lua".to_owned(),
                server_addr: "147.224.15.4:27025".to_owned(),
                version: "4.2.0".to_owned(),
            },
            "US-West",
            "147.224.15.4:27019",
            Some(28),
        );
        assert!(ded_us.is_dedicated);
        assert!(ded_us.has_lua);
        assert!(ded_us.password_required);
        assert_eq!(ded_us.version, "v4.2.0");
        assert_eq!(ded_us.tags, vec!["rp", "economy", "lua"]);
        assert_eq!(ded_us.room_code, "");
        assert_eq!(ded_us.join_mode(), "dedicated");

        // Same dedicated server seen through EU-Central with higher ping must dedup to the 28 ms US observation.
        let mut ded_eu = ded_us.clone();
        ded_eu.region = "EU-Central".to_owned();
        ded_eu.ping_ms = Some(115);

        let p2p = server_entry_from_master(
            MasterServerEntry {
                server_id: 0,
                room_code: RoomCode::parse("HWY-7K9").unwrap(),
                flags: RLY_FLAG_PUBLIC,
                player_count: 3,
                max_players: 8,
                region_id: REGION_EU_CENTRAL,
                name: "Evening Cruise".to_owned(),
                host_name: "Alex".to_owned(),
                description: String::new(),
                tags: String::new(),
                server_addr: String::new(),
                version: String::new(),
            },
            "Custom 1",
            "130.61.47.123:27019",
            Some(45),
        );
        assert!(!p2p.is_dedicated);
        assert_eq!(p2p.room_code, "HWY-7K9");
        assert_eq!(p2p.region, "EU-Central");
        assert_eq!(p2p.join_mode(), "room_code");

        let merged = merge_and_sort_servers(vec![vec![ded_eu, p2p], vec![ded_us]]);
        assert_eq!(merged.len(), 2);
        assert!(merged[0].is_dedicated);
        assert_eq!(merged[0].ping_ms, Some(28));
        assert_eq!(merged[0].region, "US-West");
        assert_eq!(merged[1].room_code, "HWY-7K9");
    }

    #[test]
    fn launcher_version_tracks_cargo_pkg_and_detects_console_pe_subsystem() {
        use crate::config_gen::is_console_pe_binary;
        use crate::model::LAUNCHER_VERSION;

        assert_eq!(LAUNCHER_VERSION, env!("CARGO_PKG_VERSION"));

        let tmp = tempfile::tempdir().expect("tempdir");
        let make_pe = |subsystem: u16| -> Vec<u8> {
            let mut b = vec![0u8; 256];
            b[0] = b'M';
            b[1] = b'Z';
            b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
            b[0x80..0x84].copy_from_slice(b"PE\0\0");
            let opt = 0x80 + 24;
            b[opt..opt + 2].copy_from_slice(&0x020Bu16.to_le_bytes()); // PE32+
            b[opt + 68..opt + 70].copy_from_slice(&subsystem.to_le_bytes());
            b
        };
        let console_bin = tmp.path().join("console_target.exe");
        let win_gui = tmp.path().join("runner_gui.exe");
        let not_pe = tmp.path().join("notes.txt");
        std::fs::write(&console_bin, make_pe(14)).unwrap();
        std::fs::write(&win_gui, make_pe(2)).unwrap();
        std::fs::write(&not_pe, b"hello").unwrap();

        assert!(is_console_pe_binary(&console_bin));
        assert!(!is_console_pe_binary(&win_gui));
        assert!(!is_console_pe_binary(&not_pe));

        // v4.2.5: stage_join_running_game writes auto_join.json without spawning a second window,
        // and rejects console PE binaries cleanly!
        let mut prof = crate::model::LauncherProfile::default();
        prof.runner_exe_path = win_gui.to_string_lossy().into_owned();
        let srv = crate::model::demo_servers().remove(0);
        let staged = crate::config_gen::stage_join_running_game(&srv, "", &prof)
            .expect("stage_join_running_game must succeed on Windows PE runner");
        assert!(staged.auto_join_path.is_file());
        let raw_aj = std::fs::read_to_string(&staged.auto_join_path).unwrap();
        assert!(raw_aj.contains(&srv.name));

        prof.runner_exe_path = console_bin.to_string_lossy().into_owned();
        assert!(crate::config_gen::stage_join_running_game(&srv, "", &prof).is_err());
    }

    #[test]
    fn v427_updater_semver_comparison_json_parse_and_auto_check_profile_default() {
        use crate::model::{
            LauncherProfile, is_newer_semver, load_profile, parse_github_latest_release_json,
            parse_semver_triple, save_profile,
        };

        assert_eq!(parse_semver_triple("v4.2.7"), Some((4, 2, 7)));
        assert_eq!(parse_semver_triple("4.2.6-rc1"), Some((4, 2, 6)));
        assert!(is_newer_semver("4.2.6", "v4.2.7"));
        assert!(is_newer_semver("v4.2.6", "4.3.0"));
        assert!(!is_newer_semver("4.2.6", "v4.2.6"));
        assert!(!is_newer_semver("4.2.7", "v4.2.6"));

        let sample = r#"{"tag_name":"v4.2.7","html_url":"https://github.com/cxq9dev/KARMA/releases/tag/v4.2.7"}"#;
        let (tag, url) = parse_github_latest_release_json(sample).expect("parse github json");
        assert_eq!(tag, "v4.2.7");
        assert!(url.contains("/releases/tag/v4.2.7"));
        assert!(parse_github_latest_release_json("{}").is_none());

        // Legacy profile JSON without `auto_check_updates` defaults to `true`, and toggles round-trip!
        let tmp = tempfile::tempdir().expect("tempdir");
        let p = tmp.path().join("profile.json");
        std::fs::write(&p, r#"{"display_name":"UpdaterTest"}"#).unwrap();
        let legacy = load_profile(&p);
        assert!(legacy.auto_check_updates);

        let mut custom = LauncherProfile::default();
        custom.auto_check_updates = false;
        save_profile(&p, &custom).unwrap();
        let reloaded = load_profile(&p);
        assert!(!reloaded.auto_check_updates);
    }
}
