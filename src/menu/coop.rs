//! `coop` menu builders (modular `src/menu/coop.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_coop_items(&self, sub: SubmenuId, _proxy: bool, _has_trainer: bool) -> Option<Vec<MenuItem>> {
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::CoopOnline => {
                let st = crate::coop::status();
                let ts = crate::coop::transport_summary();
                let tier_badge = if !st.transport_tier_badge.is_empty() {
                    st.transport_tier_badge.as_str()
                } else {
                    ts.link_badge.as_str()
                };
                let net_suffix = if let Some(ms) = st.rtt_ms
                    && !tier_badge.ends_with("ms")
                {
                    format!(" {ms}ms")
                } else {
                    String::new()
                };
                items.push(MenuItem::sep("---Online Co-Op---"));

                // Live session status & contextual Story Mission bar appear cleanly at the top only when live!
                if st.mode != crate::coop::COOP_MODE_OFF {
                    let total_players = st.peer_count.saturating_add(1);
                    let max_players = usize::from(st.lobby_max_players.clamp(2, 64));
                    let story_prefix = if crate::coop::is_story_coop_mode() {
                        if crate::coop::story_coop_max_players() >= 4 {
                            "STORY 4P · "
                        } else {
                            "STORY 2P · "
                        }
                    } else {
                        ""
                    };
                    let status_val = match st.mode {
                        crate::coop::COOP_MODE_HOST => {
                            format!("{story_prefix}HOST · {total_players}/{max_players} · {tier_badge}{net_suffix}")
                        }
                        crate::coop::COOP_MODE_CLIENT
                            if st.peer_count == 0 && crate::coop::is_dedicated_server() =>
                        {
                            format!("CONNECTED · {total_players}/{max_players} · {tier_badge}{net_suffix}")
                        }
                        crate::coop::COOP_MODE_CLIENT if st.peer_count == 0 => {
                            "CONNECTING...".to_owned()
                        }
                        _ => {
                            format!("{story_prefix}LIVE · {total_players}/{max_players} · {tier_badge}{net_suffix}")
                        }
                    };
                    items.push(MenuItem::tag(
                        "Session Status",
                        truncate_menu_label(&status_val, 36),
                        "Live session status, active connection tier, player count & ping.",
                        true,
                    ));
                    // Contextual In-Mission Bar: appears ONLY during an active Story Mission!
                    if crate::coop::is_story_mission_active() {
                        let party_badge = if crate::coop::story_coop_max_players() >= 4 {
                            "Story 4P"
                        } else {
                            "Story 2P"
                        };
                        items.push(MenuItem::tag(
                            "Mission: Active",
                            party_badge.to_owned(),
                            "Synchronized Story Mission active (objectives, blips, doors & NPCs synced).",
                            true,
                        ));
                        if st.mode == crate::coop::COOP_MODE_CLIENT {
                            items.push(MenuItem::option(
                                "Teleport to Host / Objective",
                                Action::CoopTeleportToHostOrObjective,
                                "Warps straight to the Host's active mission objective or beside the Host!",
                                true,
                            ));
                        }
                    }
                    if crate::coop::is_cutscene_paused() {
                        let story = crate::coop::story_state();
                        let vote_tag = if story.skip_votes_needed > 0 {
                            format!("{}/{}", story.skip_votes_yes, story.skip_votes_needed)
                        } else {
                            "Active".to_owned()
                        };
                        items.push(
                            MenuItem::option(
                                "Vote Skip Cutscene",
                                Action::CoopVoteSkipCutscene,
                                "Votes to skip the active synchronized Story cutscene.",
                                true,
                            )
                            .with_tag(vote_tag),
                        );
                    }
                }

                // Surface connection alerts or far-away peers ONLY when actively triggered.
                if let Some(err) = st.last_error.clone().or_else(crate::coop::last_connection_error) {
                    let short_err = truncate_menu_label(&err, 36);
                    let desc_err = truncate_menu_label(&err, 90);
                    items.push(MenuItem::tag("Connection Error", short_err, &desc_err, true));
                }
                if st.mode != crate::coop::COOP_MODE_OFF
                    && st.peers_out_of_bubble > 0
                    && let Some(summary) = crate::coop::peers_out_of_bubble_summary()
                {
                    let dist_tag = st
                        .nearest_peer_dist_m
                        .map(crate::coop::format_peer_distance)
                        .unwrap_or_else(|| format!("{} Far", st.peers_out_of_bubble));
                    items.push(
                        MenuItem::option(
                            "Peers Far Away",
                            Action::CoopTeleportToPeer,
                            &truncate_menu_label(&summary, 90),
                            true,
                        )
                        .with_tag(dist_tag),
                    );
                }

                // 1-Click Hosting: Host Story Co-Op (2P/4P) & Host Free Roam (when live -> Copy Invite Code + Leave Session).
                if st.mode == crate::coop::COOP_MODE_OFF {
                    let story_p = if self.cfg.coop_story_party_size >= 4 { 4 } else { 2 };
                    let priv_lbl = if self.cfg.coop_lobby_public { "Public" } else { "Private" };
                    let story_tag = if crate::coop::room_password_is_set() {
                        format!("{story_p}P · [PW]")
                    } else {
                        format!("{story_p}P · {priv_lbl}")
                    };
                    items.push(
                        MenuItem::option(
                            "Host Story Co-Op",
                            Action::CoopHostStoryCoop,
                            "Starts 1:1 Story Mode Co-Op with synced missions, cutscenes, doors & blips!",
                            true,
                        )
                        .with_tag(story_tag),
                    );
                    let party_lbl = if story_p >= 4 {
                        "4P Squad"
                    } else {
                        "2P Classic Duo"
                    };
                    items.push(MenuItem::slider(
                        "Story Party Size",
                        party_lbl.to_owned(),
                        Action::CoopCycleStoryPartySize,
                        "Pick 2P Classic Duo (Lead 1 + Partner) or 4P Squad for Story Co-Op.",
                        true,
                    ));
                    let max_p = self.cfg.coop_lobby_max_players.clamp(2, 16);
                    let roam_tag = if crate::coop::room_password_is_set() {
                        format!("{priv_lbl} · [PW]")
                    } else {
                        format!("{priv_lbl} · {max_p}P")
                    };
                    items.push(
                        MenuItem::option(
                            "Host Free Roam",
                            Action::CoopHostFreeRoam,
                            "Starts open-world Free Roam co-op and copies your invite code to clipboard.",
                            true,
                        )
                        .with_tag(roam_tag),
                    );
                } else {
                    if !st.room_code.is_empty() {
                        let is_pw = st.mode == crate::coop::COOP_MODE_HOST
                            && crate::coop::room_password_is_set();
                        let copy_desc = if is_pw {
                            "Copies invite code — share code + password (or CODE:PASSWORD) with friends."
                        } else {
                            "Copies your 6-character invite code so friends can join in 1 click."
                        };
                        let row = MenuItem::option(
                            &format!("Copy Invite Code ({})", st.room_code),
                            Action::CoopCopyRoomCode,
                            copy_desc,
                            true,
                        );
                        items.push(if is_pw { row.with_tag("[PW]") } else { row });
                    } else if st.mode == crate::coop::COOP_MODE_HOST && !st.lan_ipv4_display.is_empty() {
                        items.push(MenuItem::option(
                            &format!("Copy Host Address ({})", truncate_menu_label(&st.lan_ipv4_display, 22)),
                            Action::CoopCopyLanIpv4,
                            "Copies your live bound LAN/VPN IPv4:Port to clipboard & coop_invite.txt!",
                            true,
                        ));
                    }
                    items.push(MenuItem::option(
                        "Leave Session",
                        Action::CoopLeaveLobby,
                        "Cleanly leaves the online session and removes remote players.",
                        true,
                    ));
                }

                // Row 2: Join by Code (always opens clean empty prompt — Ctrl+V pastes clipboard!).
                let join_row = if let Some(ref hint) = self.coop_clipboard_hint {
                    MenuItem::option(
                        "Join by Code",
                        Action::CoopJoinSmartOrPrompt,
                        "Type a code or press Ctrl+V to paste your clipboard invite.",
                        true,
                    )
                    .with_tag(format!("Clipboard: {}", truncate_menu_label(hint, 16)))
                } else {
                    MenuItem::option(
                        "Join by Code",
                        Action::CoopJoinSmartOrPrompt,
                        "Enter a 6-char code (K7M-9P2), CODE:PASSWORD, host code, or IP:Port.",
                        true,
                    )
                };
                items.push(join_row);

                // Row 3: Join by Password (private lobby password OR CODE:PASSWORD for public locked rooms!).
                let pw_row = if let Some(saved_code) = crate::coop::room_password_static_code() {
                    MenuItem::option(
                        "Join by Password",
                        Action::OpenTextPrompt(TextPromptKind::CoopJoinPassword),
                        "Enter a private lobby password, or CODE:PASSWORD for public locked rooms.",
                        true,
                    )
                    .with_tag(format!("Saved: {}", saved_code.format_string()))
                } else {
                    MenuItem::option(
                        "Join by Password",
                        Action::OpenTextPrompt(TextPromptKind::CoopJoinPassword),
                        "Enter a private lobby password, or CODE:PASSWORD for public locked rooms.",
                        true,
                    )
                };
                items.push(pw_row);

                // Row 3: Public & LAN Lobbies (unified live browser!).
                items.push(MenuItem::submenu(
                    "Public & LAN Lobbies",
                    SubmenuId::CoopPublicLobbies,
                    "Browse nearby Wi-Fi/LAN hosts and open public lobbies in 1 click.",
                    true,
                ));

                // Row 4: Players & Teleport (N).
                let sb_cnt = if st.mode != crate::coop::COOP_MODE_OFF {
                    crate::coop::scoreboard_snapshot().len().max(1)
                } else {
                    0
                };
                items.push(MenuItem::submenu(
                    &format!("Players & Teleport ({sb_cnt})"),
                    SubmenuId::CoopPlayers,
                    "Teleport, summon friends, inspect ping & K/D, or open player actions.",
                    true,
                ));

                // Row 5: Session Options (ultra-clean 5-row hub; 1:1 Shared World & Story sync automatically!).
                items.push(MenuItem::submenu(
                    "Session Options",
                    SubmenuId::CoopSessionSettings,
                    "Display name, privacy, PvP, traffic/NPCs, HUD, chat & network.",
                    true,
                ));
            }

            SubmenuId::CoopPlayers => {
                let st = crate::coop::status();
                let sb = if st.mode != crate::coop::COOP_MODE_OFF {
                    crate::coop::scoreboard_snapshot()
                } else {
                    Vec::new()
                };

                // Compact Per-Player Action Drawer when a player row is opened.
                if let Some(sel_id) = self.coop_selected_peer_id
                    && let Some(row) = sb.iter().find(|r| r.peer_id == sel_id)
                {
                    let short_name = truncate_menu_label(&row.name, 20);
                    let is_partner = crate::coop::is_story_coop_mode()
                        && crate::coop::is_designated_story_partner(row.peer_id);
                    let role_prefix = if row.is_host {
                        "HOST · "
                    } else if is_partner && row.is_local {
                        "YOU · PARTNER · "
                    } else if is_partner {
                        "PARTNER · "
                    } else if row.is_local {
                        "YOU · "
                    } else {
                        ""
                    };
                    items.push(MenuItem::sep(&format!("---{short_name}---")));
                    items.push(MenuItem::tag(
                        "Player Status",
                        format!("{role_prefix}K:{} D:{} · {}ms", row.kills, row.deaths, row.rtt_ms),
                        "Live K/D score, ping & role for this connected player.",
                        true,
                    ));
                    if !row.is_local {
                        if st.mode == crate::coop::COOP_MODE_HOST
                            && crate::coop::is_story_coop_mode()
                        {
                            if is_partner {
                                items.push(MenuItem::tag(
                                    "Story Partner",
                                    "Active".into(),
                                    "This player is assigned as the active Story Partner for mission scripts.",
                                    true,
                                ));
                            } else {
                                items.push(MenuItem::option(
                                    "Set as Story Partner",
                                    Action::CoopSetStoryPartner(row.peer_id),
                                    "Assigns this player as the designated Story Partner in 3P/4P lobbies.",
                                    true,
                                ));
                            }
                        }
                        items.push(MenuItem::option(
                            &format!("Teleport to {}", truncate_menu_label(&row.name, 20)),
                            Action::CoopTeleportToSpecificPeer(row.peer_id),
                            "Warps beside this friend! Walk up & press F / Y / Triangle to ride!",
                            true,
                        ));
                        if row.in_vehicle {
                            items.push(MenuItem::option(
                                &format!("Board {}'s Vehicle", truncate_menu_label(&row.name, 16)),
                                Action::CoopBoardFriendsCar(row.peer_id),
                                "Warps into an open passenger seat in this friend's vehicle.",
                                true,
                            ));
                        }
                        if st.mode == crate::coop::COOP_MODE_HOST {
                            items.push(MenuItem::option(
                                &format!("Kick {}", truncate_menu_label(&row.name, 24)),
                                Action::CoopKickPeer(row.peer_id),
                                "Host moderation: immediately removes this player from your session.",
                                true,
                            ));
                            items.push(MenuItem::option(
                                &format!("Ban (IP) {}", truncate_menu_label(&row.name, 20)),
                                Action::CoopBanPeer(row.peer_id),
                                "Host moderation: kicks and blocks this player from rejoining.",
                                true,
                            ));
                        }
                    }
                    items.push(MenuItem::option(
                        "Back to Players List",
                        Action::CoopClosePlayerDrawer,
                        "Returns to the connected players list (or press Back).",
                        true,
                    ));
                    return Some(items);
                }

                items.push(MenuItem::sep("---Quick Travel---"));
                items.push(MenuItem::option(
                    "Teleport to Friend",
                    Action::CoopTeleportToPeer,
                    "Warps beside your friend! Walk up & press F / Y / Triangle to ride!",
                    true,
                ));
                let ride_row = MenuItem::option(
                    "Ride with Friend",
                    Action::CoopRideWithFriend,
                    "Hops into a connected friend's vehicle passenger seat (or exits if riding).",
                    true,
                );
                items.push(if crate::coop::ride_along_peer_id() != 0 {
                    ride_row.with_tag("Exit Seat")
                } else {
                    ride_row
                });
                if st.mode == crate::coop::COOP_MODE_CLIENT
                    && crate::coop::host_mission_objective().is_some_and(|o| o.mission_active)
                {
                    items.push(MenuItem::option(
                        "Teleport to Host's Objective",
                        Action::CoopTeleportToObjective,
                        "Warps straight to the Session Host's live Story Mission objective blip!",
                        true,
                    ));
                }
                items.push(MenuItem::option(
                    "Summon All Friends Here",
                    Action::CoopSummonAllFriends,
                    "Host only: summons all connected players to your current location.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Send Teleport Invite",
                    Action::CoopSendTeleportInvite,
                    "Shares your location so friends can warp to you in 1 click.",
                    true,
                ));
                if let Some((inv_name, _)) = crate::coop::last_teleport_invite() {
                    items.push(MenuItem::option(
                        &format!("Accept Teleport Invite ({})", truncate_menu_label(&inv_name, 14)),
                        Action::CoopAcceptTeleportInvite,
                        "Warps directly to your friend's live Teleport Invite location.",
                        true,
                    ));
                }
                if st.mode != crate::coop::COOP_MODE_OFF {
                    let peers_info = crate::coop::connected_peers();
                    let local_xyz = self.world.player_xyz;
                    items.push(MenuItem::sep(&format!(
                        "---Connected Players ({})---",
                        sb.len().max(1)
                    )));
                    for row in &sb {
                        let is_partner = crate::coop::is_story_coop_mode()
                            && crate::coop::is_designated_story_partner(row.peer_id);
                        let role_tag = if row.is_host {
                            " [HOST]"
                        } else if is_partner && row.is_local {
                            " [YOU] [Partner]"
                        } else if is_partner {
                            " [Partner]"
                        } else if row.is_local {
                            " [YOU]"
                        } else {
                            ""
                        };
                        let name_lbl = format!(
                            "{}{role_tag}",
                            truncate_menu_label(&row.name, 16)
                        );
                        let dist_opt = if !row.is_local {
                            local_xyz.and_then(|lp| {
                                peers_info.iter().find(|p| p.peer_id == row.peer_id).map(|p| {
                                    let dx = p.pos[0] - lp[0];
                                    let dy = p.pos[1] - lp[1];
                                    let dz = p.pos[2] - lp[2];
                                    (dx * dx + dy * dy + dz * dz).sqrt()
                                })
                            })
                        } else {
                            None
                        };
                        let right_val = if let Some(d_m) = dist_opt {
                            format!(
                                "{}ms · {}",
                                row.rtt_ms,
                                crate::coop::format_peer_distance(d_m)
                            )
                        } else {
                            format!("{}ms · K:{} D:{}", row.rtt_ms, row.kills, row.deaths)
                        };
                        let desc = if row.is_local {
                            "Open details for your live session stats and ping."
                        } else if st.mode == crate::coop::COOP_MODE_HOST {
                            "Open actions for this player: Teleport, Kick, or Ban."
                        } else {
                            "Open actions for this player: Teleport beside them."
                        };
                        items.push(
                            MenuItem::option(
                                &name_lbl,
                                Action::CoopOpenPlayerDrawer(row.peer_id),
                                desc,
                                true,
                            )
                            .with_tag(right_val),
                        );
                    }
                } else {
                    items.push(MenuItem::sep("---Connected Players (0)---"));
                    items.push(MenuItem::tag(
                        "Not In A Session",
                        "Offline".into(),
                        "Host or join a session in Online to see live players here.",
                        true,
                    ));
                }
            }

            SubmenuId::CoopSessionSettings => {
                let st = crate::coop::status();
                let (locked_by_host, _host_sync, host_empty) =
                    crate::coop::coop_world_policy_status();
                items.push(MenuItem::sep("---Session Settings---"));
                items.push(
                    MenuItem::option(
                        "Display Name",
                        Action::OpenTextPrompt(TextPromptKind::CoopPlayerName),
                        "Set your Co-Op display name (up to 24 chars, saved to karmaConfig.ini)!",
                        true,
                    )
                    .with_tag(truncate_menu_label(&self.cfg.coop_player_name, 18)),
                );
                items.push(
                    MenuItem::option(
                        "Player UID",
                        Action::CoopToggleRevealUid,
                        "Hidden by default for streamers; press Enter to reveal or hide your UID.",
                        true,
                    )
                    .with_tag(format_player_uid_for_ui(
                        &self.cfg.coop_player_uid,
                        self.coop_uid_revealed,
                    )),
                );
                items.push(MenuItem::option(
                    "Copy Player UID",
                    Action::CoopCopyPlayerUid,
                    "Copies your persistent Player UID to clipboard without displaying it on screen.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Public Lobby",
                    self.cfg.coop_lobby_public,
                    Action::CoopToggleLobbyPublic,
                    "Lists your hosted session in Public & LAN Lobbies for 1-click joins.",
                    true,
                ));
                items.push(MenuItem::option(
                    &format!(
                        "Lobby Name ({})",
                        truncate_menu_label(&self.cfg.coop_lobby_name, 20)
                    ),
                    Action::OpenTextPrompt(TextPromptKind::CoopLobbyName),
                    "Set a custom lobby name (up to 24 chars) shown in the Browser!",
                    true,
                ));
                items.push(
                    MenuItem::option(
                        "Room Password / Static Code",
                        Action::OpenTextPrompt(TextPromptKind::CoopRoomPassword),
                        "Reusable static room code & password (up to 24 chars; blank clears; hidden on HUD).",
                        true,
                    )
                    .with_tag(crate::coop::room_password_masked_tag()),
                );
                items.push(MenuItem::slider(
                    "Max Players",
                    format!("{} Players", self.cfg.coop_lobby_max_players.clamp(2, 16)),
                    Action::CoopCycleLobbyMaxPlayers,
                    "Maximum players allowed in your hosted session (2 to 16, default 8).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Friendly Fire (PvP)",
                    self.cfg.coop_friendly_fire,
                    Action::CoopToggleFriendlyFire,
                    "Enables weapon PvP damage & ragdoll between connected friends.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Passive Mode",
                    st.passive_mode,
                    Action::CoopTogglePassiveMode,
                    "Ghost yourself from PvP damage and attacks while exploring Free-Roam.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Shared Wanted Level",
                    st.shared_wanted,
                    Action::CoopToggleSharedWanted,
                    "Shares police wanted stars across all players in Free-Roam & Story Co-Op.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Accept Host Summons",
                    self.cfg.coop_accept_summons,
                    Action::CoopToggleAcceptSummons,
                    "Allows the Session Host to teleport you via Summon All (OFF = invite only).",
                    true,
                ));
                let traffic_val = if locked_by_host {
                    if host_empty { "Host: Empty" } else { "Host: Normal" }
                } else if crate::coop::status().empty_world {
                    "Empty"
                } else {
                    "Normal"
                };
                items.push(MenuItem::slider(
                    "Traffic & Crowds",
                    traffic_val.to_owned(),
                    Action::CoopToggleEmptyWorld,
                    "Normal keeps synced streets; Empty clears ambient traffic & crowds in Free Roam.",
                    true,
                ));
                items.push(MenuItem::sep("---Extras & Network---"));
                items.push(MenuItem::submenu(
                    "HUD & Chat",
                    SubmenuId::CoopHudChat,
                    "Session bar, minimap blips, killfeed, compass, nametags & live chat!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Party Modes",
                    SubmenuId::CoopParty,
                    "Chaos Together, Waypoint Street Races, Infected Tag & Spooner Sync!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Advanced Network",
                    SubmenuId::CoopAdvancedNet,
                    "Region, NAT/UPnP/IPv6 diagnostics, custom relays, NPC cap & direct LAN.",
                    true,
                ));
            }

            SubmenuId::CoopHudChat => {
                let st = crate::coop::status();
                items.push(MenuItem::sep("---Multiplayer HUD Overlays---"));
                items.push(MenuItem::toggle(
                    "Top Session Bar HUD",
                    self.cfg.coop_show_session_bar,
                    Action::CoopToggleSessionBar,
                    "Shows top-center Session Bar (invite badge, lobby name, players & ping).",
                    true,
                ));
                items.push(MenuItem::option(
                    "Show Player List [Z]",
                    Action::CoopShowPlayerListOverlay,
                    "Toggles the top-left online player list card (or press Z in-game).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Minimap Player Blips",
                    self.cfg.coop_show_minimap_blips,
                    Action::CoopToggleMinimapBlips,
                    "Projects live colored peer dots onto your bottom-left minimap!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Live Killfeed HUD",
                    self.cfg.coop_show_killfeed,
                    Action::CoopToggleKillfeed,
                    "Shows fading top-right live Killfeed pills!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Off-Screen Friend Compass",
                    self.cfg.coop_show_compass,
                    Action::CoopToggleCompass,
                    "Draws screen-edge directional arrows for friends & race finishes!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Live Chat HUD [T]",
                    self.cfg.coop_show_chat,
                    Action::CoopToggleLiveChat,
                    "Shows fading bottom-left live in-game chat box (press T to chat)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Show 3D Peer Nametags",
                    st.show_nametags,
                    Action::CoopToggleNametags,
                    "Draws floating name, distance, HP bar & [DRV]/[PSG] above peers!",
                    true,
                ));
                items.push(MenuItem::sep("---In-Game Chat & Quick Presets---"));
                items.push(MenuItem::option(
                    "Send Live Chat Message... [T]",
                    Action::OpenTextPrompt(TextPromptKind::CoopChat),
                    "Type a live chat message (or press T in-game; up to 120 chars)!",
                    true,
                ));
                for (idx, &preset) in crate::coop::COOP_QUICK_CHAT_PRESETS.iter().enumerate() {
                    items.push(MenuItem::option(
                        &format!("Chat: \"{preset}\""),
                        Action::CoopSendQuickChat(idx),
                        "Sends this Quick Chat message live to all connected peers!",
                        true,
                    ));
                }
            }

            SubmenuId::CoopAdvancedNet => {
                let st = crate::coop::status();
                let ts = crate::coop::transport_summary();
                let tier_badge = if !st.transport_tier_badge.is_empty() {
                    st.transport_tier_badge.clone()
                } else {
                    ts.link_badge.clone()
                };
                items.push(MenuItem::sep("---Connection Diagnostics---"));
                items.push(MenuItem::tag(
                    "Transport Tier",
                    truncate_menu_label(&tier_badge, 32),
                    "Active path: LAN Direct, UPnP/IPv6 Direct, NAT-Punched P2P, or Relay.",
                    true,
                ));
                items.push(MenuItem::tag(
                    "NAT Type",
                    truncate_menu_label(ts.nat_label, 32),
                    "Live STUN NAT classification for automatic peer-to-peer hole-punching.",
                    true,
                ));
                items.push(MenuItem::tag(
                    "UPnP / NAT-PMP",
                    st.upnp_mapped_addr
                        .as_deref()
                        .map(|a| truncate_menu_label(a, 28))
                        .unwrap_or_else(|| "Not Mapped".to_owned()),
                    "Automatic router port mapping status for direct peer-to-peer hosting.",
                    true,
                ));
                items.push(MenuItem::tag(
                    "Global IPv6",
                    st.global_ipv6_addr
                        .as_deref()
                        .map(|a| truncate_menu_label(a, 28))
                        .unwrap_or_else(|| "Unavailable".to_owned()),
                    "Public IPv6 reachability for direct NAT-free peer connections.",
                    true,
                ));
                items.push(MenuItem::tag(
                    "Public STUN Address",
                    st.public_stun_addr
                        .as_deref()
                        .map(|a| truncate_menu_label(a, 28))
                        .unwrap_or_else(|| "Detecting...".to_owned()),
                    "External endpoint discovered via STUN for automatic hole-punching.",
                    true,
                ));

                items.push(MenuItem::sep("---Region & Relay---"));
                items.push(MenuItem::slider(
                    "Region",
                    crate::coop::relay_region_display(),
                    Action::CoopCycleRelayRegion,
                    "Pick Auto (Official), US, EU, SA, AP, Custom, or Local LAN.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Re-Ping All Regions",
                    Action::CoopProbeRegions,
                    "Measures live latency & NAT reachability across all relay regions.",
                    true,
                ));
                items.push(MenuItem::option(
                    &format!(
                        "Custom Relay Server ({})",
                        truncate_menu_label(&self.cfg.coop_relay_addr, 18)
                    ),
                    Action::OpenTextPrompt(TextPromptKind::CoopRelayAddr),
                    "Custom relay host or host:port (bare hostnames default to :27019)!",
                    true,
                ));
                let recent_relays = crate::coop::recent_custom_relays();
                if !recent_relays.is_empty() {
                    items.push(MenuItem::sep(&format!(
                        "---Recent Custom Relays ({})---",
                        recent_relays.len()
                    )));
                    for (idx, addr) in recent_relays.iter().enumerate() {
                        items.push(MenuItem::option(
                            &format!("Use Relay: {}", truncate_menu_label(addr, 24)),
                            Action::CoopSelectRecentRelay(idx),
                            "1-click switch to this saved custom relay & refresh lobbies!",
                            true,
                        ));
                    }
                    items.push(MenuItem::option(
                        "Clear Recent Relays",
                        Action::CoopClearRecentRelays,
                        "Clears saved recent custom relay server addresses!",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Advanced Session Options---"));
                items.push(MenuItem::toggle(
                    "Fair Play (Disable God Mode)",
                    self.cfg.coop_fair_play,
                    Action::CoopToggleFairPlay,
                    "Disables God Mode inside the session (cleanly restores when leaving).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Teleport to Host on Join",
                    self.cfg.coop_auto_tp_host,
                    Action::CoopToggleAutoTpHost,
                    "Automatically warps you beside the Host when joining their session.",
                    true,
                ));
                let veh_cap_lbl = if self.cfg.coop_veh_sync_cap == 0 {
                    "0 (Off)".to_owned()
                } else {
                    format!("{} Cars", self.cfg.coop_veh_sync_cap)
                };
                items.push(MenuItem::slider(
                    "Synced Vehicles Cap",
                    veh_cap_lbl,
                    Action::CoopAdjustVehSyncCap,
                    "Caps synced world vehicles in Co-Op (0 = Off, default 16, max 64; Enter = presets).",
                    true,
                ));
                let npc_cap_lbl = if self.cfg.coop_npc_sync_cap == 0 {
                    "0 (Off)".to_owned()
                } else {
                    format!("{} NPCs", self.cfg.coop_npc_sync_cap)
                };
                items.push(MenuItem::slider(
                    "Synced NPCs Cap",
                    npc_cap_lbl,
                    Action::CoopAdjustNpcSyncCap,
                    "Caps synced world pedestrians in Co-Op (0 = Off, default 12, max 64; Enter = presets).",
                    true,
                ));

                items.push(MenuItem::sep("---Direct LAN & Local Relay---"));
                let embedded_port = crate::coop::embedded_relay_port();
                items.push(MenuItem::option(
                    &if let Some(port) = embedded_port {
                        format!("Stop Local Relay (Port {port})")
                    } else {
                        "Start Built-in Local Relay (27019)".to_owned()
                    },
                    Action::CoopToggleEmbeddedRelay,
                    "Starts or stops the built-in local relay on port 27019.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Start Local Relay + Create Room",
                    Action::CoopStartLocalRelayAndRoom,
                    "Starts local relay & creates a 6-char room for LAN / local play!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Direct LAN / VPN Host (No Room Code)",
                    Action::CoopHostLobby,
                    "Hosts directly on IPv6 + LAN IPv4 for same Wi-Fi or VPN play.",
                    true,
                ));
                if st.mode == crate::coop::COOP_MODE_HOST {
                    if !st.lan_ipv4_display.is_empty() {
                        items.push(MenuItem::option(
                            &format!("Copy LAN IPv4 ({})", truncate_menu_label(&st.lan_ipv4_display, 22)),
                            Action::CoopCopyLanIpv4,
                            "Copies your LAN IPv4 address to clipboard & coop_invite.txt!",
                            true,
                        ));
                    }
                    if !st.ipv6_display.is_empty() {
                        items.push(MenuItem::option(
                            "Copy Global IPv6 Address",
                            Action::CoopCopyIpv6,
                            "Copies your Global IPv6 address to clipboard & coop_invite.txt!",
                            true,
                        ));
                    }
                } else if !st.remote_addr.is_empty() {
                    items.push(MenuItem::tag(
                        "Remote Host",
                        truncate_menu_label(&st.remote_addr, 36),
                        "Currently connected remote host address.",
                        true,
                    ));
                }
                items.push(MenuItem::option(
                    &format!("Join by Address ({})...", truncate_menu_label(&self.cfg.coop_last_peer, 18)),
                    Action::OpenTextPrompt(TextPromptKind::CoopJoinAddr),
                    "Paste (Ctrl+V) or type IPv4/[IPv6]:port to join directly!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Paste & Join from Clipboard",
                    Action::CoopPasteAndJoinClipboard,
                    "Reads your clipboard and joins any invite code, relay, or IP:Port.",
                    true,
                ));
                items.push(MenuItem::sep(&format!(
                    "---Nearby LAN Hosts ({} on Wi-Fi)---",
                    self.coop_lan_hosts.len()
                )));
                items.push(MenuItem::option(
                    "Scan / Refresh Nearby LAN Hosts",
                    Action::CoopRefreshLanHosts,
                    "Scans Wi-Fi/LAN for active KARMA hosts (zero IP typing).",
                    true,
                ));
                if self.coop_lan_hosts.is_empty() {
                    items.push(MenuItem::tag(
                        "No LAN Hosts Found Yet",
                        "Same Wi-Fi".into(),
                        "Host a session on another PC on your Wi-Fi; it appears in ~2s.",
                        true,
                    ));
                } else {
                    for (idx, h) in self.coop_lan_hosts.iter().enumerate() {
                        items.push(MenuItem::option(
                            &format!("Join \"{}\" ({})", truncate_menu_label(&h.host_name, 14), h.addr),
                            Action::CoopJoinLanHost(idx),
                            &format!("1-click LAN join ({} players online).", h.peer_count.max(1)),
                            true,
                        ));
                    }
                }
                if self.cfg.developer_mode {
                    items.push(MenuItem::sep("---Diagnostics---"));
                    items.push(MenuItem::toggle(
                        "Loopback Test Peer ([::1] IPv6)",
                        st.loopback_active,
                        Action::CoopToggleLoopbackPeer,
                        "Spawns a local [::1] IPv6 test peer for offline testing.",
                        true,
                    ));
                }
            }

            SubmenuId::CoopPublicLobbies => {
                let rooms = crate::coop::public_rooms_snapshot();
                items.push(MenuItem::sep("---Public & LAN Lobbies---"));
                items.push(MenuItem::option(
                    "Scan / Refresh Lobbies",
                    Action::CoopRefreshPublicRooms,
                    "Scans Wi-Fi/LAN and fetches the latest open public lobbies.",
                    true,
                ));
                let browser_st = if crate::coop::is_fetching_public_rooms() {
                    "Refreshing...".to_owned()
                } else {
                    let ps = crate::coop::public_rooms_status();
                    if ps.is_empty() {
                        "Ready".to_owned()
                    } else {
                        truncate_menu_label(&ps, 36)
                    }
                };
                let browser_desc = {
                    let ps = crate::coop::public_rooms_status();
                    if ps.is_empty() {
                        "Live lobby browser status (press Scan / Refresh Lobbies to update)."
                            .to_owned()
                    } else {
                        truncate_menu_label(&ps, 90)
                    }
                };
                items.push(MenuItem::tag(
                    "Lobby Browser Status",
                    browser_st,
                    &browser_desc,
                    true,
                ));
                if let Some(err) = crate::coop::status()
                    .last_error
                    .or_else(crate::coop::last_connection_error)
                {
                    items.push(MenuItem::tag(
                        "Connection Error",
                        truncate_menu_label(&err, 36),
                        &truncate_menu_label(&err, 90),
                        true,
                    ));
                }

                // Top Section: Nearby LAN / VPN Lobbies (1-click join, 0 IP typing).
                items.push(MenuItem::sep(&format!(
                    "---Nearby LAN / VPN Lobbies ({})---",
                    self.coop_lan_hosts.len()
                )));
                if self.coop_lan_hosts.is_empty() {
                    items.push(MenuItem::tag(
                        "No LAN Lobbies Found",
                        "Same Wi-Fi".into(),
                        "Host a session on another PC on your Wi-Fi or VPN; appears in ~2s.",
                        true,
                    ));
                } else {
                    for (idx, h) in self.coop_lan_hosts.iter().enumerate() {
                        let label = truncate_menu_label(&h.host_name, 22);
                        let desc = format!(
                            "Join {} on local network in 1 click ({} players).",
                            truncate_menu_label(&h.host_name, 16),
                            h.peer_count.max(1)
                        );
                        items.push(
                            MenuItem::option(&label, Action::CoopJoinLanHost(idx), &desc, true)
                                .with_tag("LAN · 1ms"),
                        );
                    }
                }

                // Bottom Section: Public Online Lobbies (1-click join).
                items.push(MenuItem::sep(&format!(
                    "---Public Online Lobbies ({})---",
                    rooms.len()
                )));
                if rooms.is_empty() {
                    items.push(MenuItem::tag(
                        "No Public Lobbies Listed",
                        "0 Online".into(),
                        "No open public lobbies yet — press Refresh or host a Public Lobby.",
                        true,
                    ));
                } else {
                    for (idx, r) in rooms.iter().enumerate() {
                        let fp = (r.flags & crate::coop::ROOM_FLAG_FAIR_PLAY_NO_GODMODE) != 0;
                        let ff = (r.flags & crate::coop::ROOM_FLAG_FRIENDLY_FIRE) != 0;
                        let pw = (r.flags & crate::coop::ROOM_FLAG_PASSWORD_PROTECTED) != 0;
                        let ded = r.is_dedicated;
                        let lua = r.has_lua;
                        let code_bytes = r.room_code.format_dashed();
                        let code_str = std::str::from_utf8(&code_bytes).unwrap_or("------");
                        let title = if r.name.trim().is_empty() {
                            code_str.to_owned()
                        } else {
                            truncate_menu_label(r.name.trim(), 16)
                        };
                        let mut badges = String::new();
                        if ded {
                            badges.push_str("[DEDICATED]");
                        }
                        if lua {
                            badges.push_str("[LUA]");
                        }
                        if fp && !ded {
                            badges.push_str("[FP]");
                        }
                        if ff {
                            badges.push_str("[PvP]");
                        }
                        if pw {
                            badges.push_str("[PW]");
                        }
                        let label = if badges.is_empty() {
                            title
                        } else {
                            format!("{title} {badges}")
                        };
                        let right_tag = if ded && pw {
                            format!("DEDICATED PW · {}/{}", r.player_count, r.max_players)
                        } else if ded {
                            format!("DEDICATED · {}/{}", r.player_count, r.max_players)
                        } else if pw {
                            format!("PASSWORD · {}/{}", r.player_count, r.max_players)
                        } else {
                            format!("PUBLIC · {}/{}", r.player_count, r.max_players)
                        };
                        let host_short = truncate_menu_label(&r.host_name, 14);
                        let desc = if ded {
                            let tag_part = if r.tags.trim().is_empty() {
                                if lua { "Dedicated Lua Server" } else { "Dedicated Server" }
                            } else {
                                r.tags.trim()
                            };
                            format!(
                                "Join dedicated server ({}{}{}).",
                                truncate_menu_label(tag_part, 36),
                                if lua && !r.tags.trim().is_empty() { " · Lua" } else { "" },
                                if pw { " · Password" } else { "" },
                            )
                        } else {
                            format!(
                                "Join {code_str} by {host_short} ({}{}{}).",
                                if fp { "Fair Play" } else { "Free-Roam" },
                                if ff { " + PvP" } else { "" },
                                if pw { " + Password" } else { "" },
                            )
                        };
                        items.push(
                            MenuItem::option(&label, Action::CoopJoinPublicRoom(idx), &desc, true)
                                .with_tag(right_tag),
                        );
                    }
                }
            }

            SubmenuId::CoopParty => {
                let hud = crate::coop::party_hud_snapshot();
                items.push(MenuItem::sep("---Party Modes (Synced Fun)---"));
                items.push(MenuItem::option(
                    "Start Chaos Together (Synced)",
                    Action::CoopStartChaosTogether,
                    "Starts Timed Chaos Randomizer & shares every effect live with friends.",
                    true,
                ));
                if hud.chaos_together_active {
                    items.push(MenuItem::option(
                        "Stop Chaos Together",
                        Action::CoopStopChaosTogether,
                        "Stops synced Chaos Together cleanly for the session.",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Instant Waypoint Street Race---"));
                items.push(MenuItem::option(
                    "Start Waypoint Street Race",
                    Action::CoopStartStreetRace,
                    "Launches a 3-2-1-GO! race to your Pause Map waypoint with live standings.",
                    true,
                ));
                if hud.race_phase != crate::coop::RACE_PHASE_IDLE {
                    items.push(MenuItem::option(
                        "Stop Street Race",
                        Action::CoopStopStreetRace,
                        "Ends the active Street Race & clears the finish compass & standings.",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Car Sumo / Infected Tag---"));
                items.push(MenuItem::option(
                    "Start Car Sumo / Infected Tag",
                    Action::CoopStartInfectedTag,
                    "Starts a 3-minute [IT] crown tag match (collide within 5m to transfer).",
                    true,
                ));
                if hud.tag_active {
                    items.push(MenuItem::option(
                        "Stop Infected Tag",
                        Action::CoopStopInfectedTag,
                        "Stops the active Car Sumo / Infected Tag round cleanly.",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Shared Stunt Maps---"));
                items.push(MenuItem::option(
                    "Sync Spooner Stunt Map to Friends",
                    Action::CoopSyncSpoonerMap,
                    "Shares all your live Spooner ramps & props with every connected friend.",
                    true,
                ));
            }

            _ => return None,
        }
        Some(items)
    }

    pub(super) fn coop_text_prompt_spec(&self, kind: TextPromptKind) -> (&'static str, &'static str, String) {
        match kind {
            TextPromptKind::CoopJoinAddr => (
                "Join by Direct Address (IPv4 or [IPv6]:port)",
                "Port auto-appended if omitted! Examples: 192.168.1.50, [2601::1]:7788",
                self.cfg.coop_last_peer.clone(),
            ),
            TextPromptKind::CoopQuickChat => (
                "Co-Op Quick Chat",
                "Type a short message (up to 48 characters) to share with your session.",
                String::new(),
            ),
            TextPromptKind::CoopRoomCode => (
                "Join Online Session",
                "Type code (K7M-9P2), CODE:PASSWORD, or IP:Port (Ctrl+V to paste, Enter joins)",
                String::new(),
            ),
            TextPromptKind::CoopRelayAddr => (
                "Custom Relay Server",
                "Enter relay host or host:port (bare hostnames default to :27019)",
                self.cfg.coop_relay_addr.clone(),
            ),
            TextPromptKind::CoopLobbyName => (
                "Lobby Name",
                "Enter a lobby name (up to 24 chars, shown in browser & top session bar)",
                self.cfg.coop_lobby_name.clone(),
            ),
            TextPromptKind::CoopRoomPassword => (
                "Room Password / Static Code",
                "Enter secret (up to 24 chars) for a reusable static room code & lock; empty clears",
                String::new(),
            ),
            TextPromptKind::CoopJoinPassword => {
                if self.coop_pending_pw_room_code.is_some() {
                    (
                        "Enter Lobby Password",
                        "Enter the Host's password to join this password-protected lobby",
                        String::new(),
                    )
                } else {
                    (
                        "Join by Password",
                        "Enter a private password, or CODE:PASSWORD for public passworded rooms",
                        String::new(),
                    )
                }
            }
            TextPromptKind::CoopPlayerName => (
                "Display Name",
                "Enter your Co-Op display name (up to 24 chars, shown above head & chat)",
                self.cfg.coop_player_name.clone(),
            ),
            TextPromptKind::CoopChat => (
                "Live In-Game Chat [T]",
                "Type a live message (up to 120 chars; Enter to send, Esc to cancel)",
                String::new(),
            ),
            _ => ("", "", String::new()),
        }
    }

    pub(super) fn commit_coop_text_prompt(&mut self, kind: TextPromptKind, val: &str) {
        match kind {
            TextPromptKind::CoopJoinAddr => {
                let addr = val.trim();
                if addr.is_empty() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Enter an Address",
                        "Type a host IPv4 or [IPv6]:port to join directly.",
                        Duration::from_secs(4),
                        false,
                    );
                    return;
                }
                self.cfg.coop_last_peer = addr.to_owned();
                let _ = self.cfg.save(&self.stuff_dir);
                if crate::coop::start_join_smart_async(
                    addr.to_owned(),
                    self.cfg.coop_player_name.clone(),
                ) {
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        "Joining Session...",
                        &format!("Connecting to {}...", truncate_menu_label(addr, 30)),
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Could Not Connect",
                        "Check the address format (e.g. 192.168.1.50:7788) and try again.",
                        Duration::from_secs(5),
                        false,
                    );
                }
            }
            TextPromptKind::CoopQuickChat => {
                let msg = val.trim();
                if !msg.is_empty() && crate::coop::send_quick_chat(msg) {
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        "Quick Chat Sent",
                        &truncate_menu_label(msg, 48),
                        Duration::from_secs(3),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first to send chat messages.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            TextPromptKind::CoopRoomCode => {
                let raw = val.trim();
                if raw.is_empty() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Enter a Room Code (or press Ctrl+V)",
                        "Type a 6-char code (e.g. K7M-9P2), CODE:PASSWORD, or IP:Port.",
                        Duration::from_secs(4),
                        false,
                    );
                    return;
                }
                let eff_input = raw.to_owned();
                // Never echo any inline `:PASSWORD` portion in toasts!
                let (parsed_addr, parsed_code, _) = crate::coop::parse_coop_join_input(&eff_input);
                let safe_display = parsed_code
                    .or(parsed_addr)
                    .unwrap_or_else(|| truncate_menu_label(&eff_input, 24));
                if crate::coop::start_join_smart_async(
                    eff_input,
                    self.cfg.coop_player_name.clone(),
                ) {
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        "Joining Session...",
                        &format!(
                            "Connecting to {} — Auto-TP will warp you to Host on arrival.",
                            truncate_menu_label(&safe_display, 24)
                        ),
                        Duration::from_secs(5),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Invalid Invite",
                        "Check your 6-char invite code (e.g. K7M-9P2) or IP:Port and try again.",
                        Duration::from_secs(5),
                        false,
                    );
                }
            }
            TextPromptKind::CoopRelayAddr => {
                let raw = val.trim();
                if !raw.is_empty() {
                    self.cfg.coop_relay_addr = raw.to_owned();
                    crate::coop::push_recent_custom_relay(raw);
                    self.cfg.coop_recent_relays = crate::coop::recent_custom_relays();
                    let _ = self.cfg.save(&self.stuff_dir);
                    sync_coop_v340_config(&self.cfg);
                    sound::play(MenuSound::Select);
                    if is_local_or_lan_relay_addr(raw) {
                        self.push_toast(
                            "Online Co-Op",
                            "Local / LAN Relay Set",
                            &format!(
                                "Set {raw} (same PC/Wi-Fi only — pick Auto or a public relay for online friends)."
                            ),
                            Duration::from_secs(6),
                            true,
                        );
                    } else {
                        self.push_toast(
                            "Online Co-Op",
                            "Relay Server Updated",
                            &format!("Switched custom relay server to {raw}."),
                            Duration::from_secs(4),
                            true,
                        );
                    }
                } else {
                    sound::play(MenuSound::Error);
                }
            }
            TextPromptKind::CoopLobbyName => {
                let clean: String = val
                    .trim()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(24)
                    .collect();
                if !clean.is_empty() {
                    self.cfg.coop_lobby_name = clean.clone();
                    let _ = self.cfg.save(&self.stuff_dir);
                    crate::coop::set_lobby_name(&clean);
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        "Lobby Name Updated",
                        &format!("Lobby name set to \"{clean}\" (shown in browser & top bar)."),
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                }
            }
            TextPromptKind::CoopRoomPassword => {
                let clean = crate::config::sanitize_coop_room_password(val);
                self.cfg.coop_room_password = clean.clone();
                let _ = self.cfg.save(&self.stuff_dir);
                crate::coop::set_room_password(&clean);
                sound::play(MenuSound::Select);
                if clean.is_empty() {
                    self.push_toast(
                        "Online Co-Op",
                        "Room Password Cleared",
                        "Sessions will use random open room codes again.",
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    let static_str = crate::coop::room_password_static_code()
                        .map(|c| c.format_string())
                        .unwrap_or_else(|| "Static".to_owned());
                    let suffix = if crate::coop::is_active() {
                        "Re-host to apply the new password."
                    } else {
                        "Friends join via Join by Password (private) or CODE:PASSWORD (public)."
                    };
                    self.push_toast(
                        "Online Co-Op",
                        "Room Password Saved",
                        &format!("Private static code: {static_str} — {suffix}"),
                        Duration::from_secs(5),
                        true,
                    );
                }
            }
            TextPromptKind::CoopJoinPassword => {
                let pending_code = self.coop_pending_pw_room_code.take();
                let clean_pw = crate::config::sanitize_coop_room_password(val);
                let use_saved = clean_pw.is_empty()
                    && pending_code.is_none()
                    && crate::coop::has_room_password();
                if clean_pw.is_empty() && !use_saved {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Enter a Password",
                        "Type the Host's room password to join their password-protected lobby.",
                        Duration::from_secs(4),
                        false,
                    );
                    return;
                }
                let code_display = pending_code
                    .clone()
                    .or_else(|| {
                        if use_saved {
                            crate::coop::room_password_static_code().map(|c| c.format_string())
                        } else {
                            crate::coop::derive_static_room_code_and_hash(&clean_pw)
                                .0
                                .map(|c| c.format_string())
                        }
                    })
                    .unwrap_or_else(|| "Lobby".to_owned());
                if crate::coop::start_join_by_password_async(
                    clean_pw,
                    pending_code,
                    self.cfg.coop_player_name.clone(),
                ) {
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        "Joining Password Lobby...",
                        &format!(
                            "Connecting to {code_display} — Auto-TP will warp you to Host on arrival."
                        ),
                        Duration::from_secs(5),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Already Connecting",
                        "A join attempt is already running — please wait a moment.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            TextPromptKind::CoopPlayerName => {
                // Keep within both 24 chars AND 24 UTF-8 bytes so `config.rs` (`n.len() <= 24`)
                // reloads ASCII and multi-byte (e.g. Cyrillic) display names losslessly!
                let mut clean = String::new();
                for ch in val.trim().chars().filter(|c| !c.is_control()) {
                    if clean.len() + ch.len_utf8() > 24 {
                        break;
                    }
                    clean.push(ch);
                }
                if !clean.is_empty() {
                    self.cfg.coop_player_name = clean.clone();
                    let _ = self.cfg.save(&self.stuff_dir);
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        "Display Name Updated",
                        &format!("Display name set to \"{clean}\" (saved for your next session)."),
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                }
            }
            TextPromptKind::CoopChat => {
                let msg = val.trim();
                if !msg.is_empty() && crate::coop::send_chat(msg) {
                    sound::play(MenuSound::Select);
                } else if !msg.is_empty() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first to send chat.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            _ => {}
        }
    }

    pub(super) fn execute_coop(&mut self, action: Action, dir: i32, step_dir: i32) {
        match action {
            Action::CoopHostStoryCoop => {
                let party_sz = if self.cfg.coop_story_party_size >= 4 { 4 } else { 2 };
                // Ensure ambient traffic & crowds are active when launching Story Co-Op!
                if self.disable_all_npcs || self.disable_all_traffic {
                    if !self.restore_coop_host_density() {
                        self.apply_coop_world_density(false, false, 1.0, 1.0, false, false);
                    }
                }
                self.cfg.coop_story_sync = true;
                self.cfg.coop_friendly_fire = false;
                if crate::coop::start_host_story_coop(self.cfg.coop_player_name.clone(), party_sz) {
                    self.push_toast(
                        "Story Mode Co-Op",
                        &format!("Starting {party_sz}P Story Co-Op..."),
                        "1:1 missions, objectives, cutscenes & blips enabled — invite code auto-copies!",
                        Duration::from_secs(5),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Story Mode Co-Op",
                        "Already Connecting",
                        "Session startup is already running — please wait a moment.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopCycleStoryPartySize => {
                self.cfg.coop_story_party_size = if self.cfg.coop_story_party_size >= 4 { 2 } else { 4 };
                if self.cfg.sync_with_config {
                    let _ = self.cfg.save(&self.stuff_dir);
                }
                let (sub, body) = if self.cfg.coop_story_party_size >= 4 {
                    (
                        "4P Squad",
                        "Story Co-Op will host up to 4 players (Lead 1 + Partner + 2 Crew Squad).",
                    )
                } else {
                    (
                        "2P Classic Duo",
                        "Story Co-Op will host 2 players (Lead 1 + Designated Story Partner).",
                    )
                };
                self.push_toast("Story Party Size", sub, body, Duration::from_secs(3), true);
            }
            Action::CoopHostFreeRoam => {
                let empty_world = crate::coop::status().empty_world;
                let max_p = self.cfg.coop_lobby_max_players.clamp(2, 16);
                if crate::coop::start_host_free_roam(self.cfg.coop_player_name.clone(), empty_world) {
                    crate::coop::set_lobby_max_players(max_p);
                    self.push_toast(
                        "Online Co-Op",
                        "Starting Free Roam...",
                        "Opening open-world Free Roam session — your invite code will auto-copy!",
                        Duration::from_secs(5),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Already Connecting",
                        "Session startup is already running — please wait a moment.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopJoinSmartOrPrompt => {
                self.coop_clipboard_hint = crate::coop::peek_clipboard_join_hint();
                self.open_text_prompt(TextPromptKind::CoopRoomCode);
            }
            Action::CoopTeleportToHostOrObjective => {
                if crate::coop::is_cutscene_paused() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Story Mode Co-Op",
                        "Cutscene Active",
                        "Wait for the synchronized cutscene to finish before teleporting.",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                let obj_pos = crate::coop::host_mission_objective()
                    .filter(|o| {
                        o.mission_active
                            && o.objective_pos.iter().all(|v| v.is_finite())
                            && (o.objective_pos[0].abs() + o.objective_pos[1].abs()) > 1.0
                    })
                    .map(|o| [o.objective_pos[0], o.objective_pos[1], o.objective_pos[2] + 1.0]);
                if let Some(target) = obj_pos {
                    if !hook::enqueue(MainThreadCmd::TeleportSafe(target)) {
                        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                        let _ = trainer::direct_teleport(base, &self.rvas, target);
                    }
                    self.push_toast(
                        "Story Mode Co-Op",
                        "Warped to Objective",
                        "Teleported to the Host's active Story Mission objective!",
                        Duration::from_secs(4),
                        true,
                    );
                } else if let Some((peer_name, pos)) = crate::coop::scoreboard_snapshot()
                    .into_iter()
                    .find(|r| r.is_host && !r.is_local)
                    .and_then(|r| crate::coop::peer_pos_by_id(r.peer_id).map(|pos| (r.name, pos)))
                    .or_else(crate::coop::first_peer_pos)
                {
                    let target = [pos[0] + 2.0, pos[1], pos[2] + 0.4];
                    if !hook::enqueue(MainThreadCmd::TeleportSafe(target)) {
                        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                        let _ = trainer::direct_teleport(base, &self.rvas, target);
                    }
                    self.push_toast(
                        "Story Mode Co-Op",
                        "Teleported to Host",
                        &format!("Warped beside {peer_name}!"),
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Story Mode Co-Op",
                        "Host Position Unavailable",
                        "Waiting for Host position or active mission objective — try again shortly.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopSetStoryPartner(peer_id) => {
                if crate::coop::set_designated_story_partner(peer_id) {
                    let peer_name = crate::coop::scoreboard_snapshot()
                        .into_iter()
                        .find(|r| r.peer_id == peer_id)
                        .map(|r| r.name)
                        .unwrap_or_else(|| format!("Player {}", peer_id & 0xFF));
                    self.push_toast(
                        "Story Partner",
                        &truncate_menu_label(&peer_name, 22),
                        "Assigned as the designated Story Partner for mission scripts!",
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Story Partner",
                        "Host Only",
                        "Only the Host in an active Story Co-Op session can reassign the Story Partner.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopOpenPlayerDrawer(peer_id) => {
                self.coop_selected_peer_id = Some(peer_id);
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::CoopClosePlayerDrawer => {
                self.coop_selected_peer_id = None;
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::CoopTeleportToSpecificPeer(peer_id) => {
                if let Some(pos) = crate::coop::peer_pos_by_id(peer_id) {
                    let peer_name = crate::coop::connected_peers()
                        .into_iter()
                        .find(|p| p.peer_id == peer_id)
                        .map(|p| p.name)
                        .or_else(|| {
                            crate::coop::scoreboard_snapshot()
                                .into_iter()
                                .find(|r| r.peer_id == peer_id)
                                .map(|r| r.name)
                        })
                        .unwrap_or_else(|| format!("Player {}", peer_id & 0xFF));
                    let target = [pos[0] + 2.0, pos[1], pos[2] + 0.4];
                    if !hook::enqueue(MainThreadCmd::TeleportSafe(target)) {
                        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                        let _ = trainer::direct_teleport(base, &self.rvas, target);
                    }
                    self.push_toast(
                        "Online Co-Op",
                        "Teleported to Friend",
                        &format!("Warped beside {peer_name}! Press F / Y / Triangle by their car to ride."),
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Player Position Unavailable",
                        "Waiting for a valid position from that player — try again in a moment.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopHostLobby => {
                match crate::coop::host_lobby(self.cfg.coop_port, &self.cfg.coop_player_name) {
                    Ok(bind_addr) => {
                        let st = crate::coop::status();
                        let share_addr = if !st.lan_ipv4_display.is_empty() {
                            st.lan_ipv4_display.clone()
                        } else {
                            bind_addr
                        };
                        let copied = crate::coop::copy_text_to_clipboard(&share_addr);
                        let _ = crate::coop::write_invite_file(
                            &self.stuff_dir,
                            &st.lan_ipv4_display,
                            &st.ipv6_display,
                        );
                        self.push_toast(
                            "Online Co-Op",
                            "LAN Session Live",
                            &format!(
                                "Hosting on {share_addr}{} — saved to karmaStuff/coop_invite.txt!",
                                if copied { " (copied!)" } else { "" }
                            ),
                            Duration::from_secs(6),
                            true,
                        );
                    }
                    Err(e) => {
                        sound::play(MenuSound::Error);
                        self.push_toast("Online Co-Op", "Host Failed", &e, Duration::from_secs(5), false);
                    }
                }
            }
            Action::CoopCopyLanIpv4 => {
                let st = crate::coop::status();
                if !st.lan_ipv4_display.is_empty() {
                    let ok = crate::coop::copy_text_to_clipboard(&st.lan_ipv4_display);
                    let _ = crate::coop::write_invite_file(
                        &self.stuff_dir,
                        &st.lan_ipv4_display,
                        &st.ipv6_display,
                    );
                    self.push_toast(
                        "Online Co-Op",
                        if ok { "Copied LAN IPv4" } else { "Saved Invite File" },
                        &format!("{} (also saved to karmaStuff/coop_invite.txt)", st.lan_ipv4_display),
                        Duration::from_secs(5),
                        true,
                    );
                }
            }
            Action::CoopCopyIpv6 => {
                let st = crate::coop::status();
                if !st.ipv6_display.is_empty() {
                    let ok = crate::coop::copy_text_to_clipboard(&st.ipv6_display);
                    let _ = crate::coop::write_invite_file(
                        &self.stuff_dir,
                        &st.lan_ipv4_display,
                        &st.ipv6_display,
                    );
                    self.push_toast(
                        "Online Co-Op",
                        if ok { "Copied Global IPv6" } else { "Saved Invite File" },
                        &format!("{} (also saved to karmaStuff/coop_invite.txt)", st.ipv6_display),
                        Duration::from_secs(5),
                        true,
                    );
                }
            }
            Action::CoopRefreshLanHosts => {
                self.coop_lan_hosts = crate::coop::poll_lan_hosts();
                self.coop_lan_last_poll = Some(Instant::now());
                let n = self.coop_lan_hosts.len();
                self.push_toast(
                    "Online Co-Op",
                    "LAN Scan Complete",
                    &format!("Found {n} nearby session(s) on your Wi-Fi / LAN."),
                    Duration::from_secs(3),
                    n > 0,
                );
            }
            Action::CoopJoinLanHost(idx) => {
                if let Some(h) = self.coop_lan_hosts.get(idx).cloned() {
                    self.cfg.coop_last_peer = h.addr.clone();
                    let _ = self.cfg.save(&self.stuff_dir);
                    if crate::coop::start_join_smart_async(
                        h.addr.clone(),
                        self.cfg.coop_player_name.clone(),
                    ) {
                        self.push_toast(
                            "Online Co-Op",
                            "Joining LAN Lobby...",
                            &format!("Connecting to \"{}\" on your local network...", h.host_name),
                            Duration::from_secs(4),
                            true,
                        );
                    } else {
                        sound::play(MenuSound::Error);
                        self.push_toast(
                            "Online Co-Op",
                            "LAN Join Failed",
                            "Could not reach that LAN host — press Scan / Refresh Lobbies and try again.",
                            Duration::from_secs(5),
                            false,
                        );
                    }
                }
            }
            Action::CoopLeaveLobby => {
                self.coop_selected_peer_id = None;
                crate::coop::set_local_typing(false);
                crate::dismiss_coop_scoreboard_overlay();
                if crate::coop::party_hud_snapshot().chaos_together_active {
                    let _ = crate::coop::stop_chaos_together();
                }
                if self.timed_randomizer_on {
                    self.timed_randomizer_on = false;
                    self.sync_hook_loops();
                }
                let restored_host = self.restore_coop_host_density();
                let restored_client = if let Some((npcs, traf, pd, vd, dp, dv)) =
                    self.coop_saved_local_density.take()
                {
                    self.coop_host_empty_policy = None;
                    self.apply_coop_world_density(npcs, traf, pd, vd, dp, dv);
                    true
                } else {
                    false
                };
                if crate::coop::status().empty_world {
                    crate::coop::set_session_mode(crate::coop::CoopSessionMode::SharedWorld);
                    if !restored_host && !restored_client {
                        self.apply_coop_world_density(false, false, 1.0, 1.0, false, false);
                    }
                }
                // Synchronously detach the session & queue entity despawns for the main thread so
                // an immediate Host/Join never races against a deferred Leave command!
                let _ = crate::coop::leave_lobby_and_queue_despawns();
                self.coop_last_seen_active = false;
                self.push_toast(
                    "Online Co-Op",
                    "Left Session",
                    "Disconnected cleanly and removed remote players.",
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::CoopToggleEmptyWorld => {
                let (locked_by_host, _, _) = crate::coop::coop_world_policy_status();
                if locked_by_host {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Controlled by Host",
                        "Only the Session Host can change shared world settings.",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                let next = !crate::coop::status().empty_world;
                if next {
                    self.save_coop_host_density_if_unset();
                    crate::coop::set_session_mode(crate::coop::CoopSessionMode::EmptyWorld);
                    self.apply_coop_world_density(true, true, 0.0, 0.0, true, true);
                } else {
                    crate::coop::set_session_mode(crate::coop::CoopSessionMode::SharedWorld);
                    if !self.restore_coop_host_density() {
                        self.apply_coop_world_density(false, false, 1.0, 1.0, false, false);
                    }
                }
                self.cfg.coop_story_sync = crate::coop::story_sync_enabled();
                self.push_toast(
                    "Online Co-Op",
                    if next { "Empty World" } else { "1:1 Synced World" },
                    if next {
                        "Traffic & NPC density cleared — quiet city for Co-Op!"
                    } else {
                        "Restored 1:1 synced traffic, NPCs & missions!"
                    },
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::CoopToggleSyncWorld => {
                let (locked_by_host, _, _) = crate::coop::coop_world_policy_status();
                if locked_by_host {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Controlled by Host",
                        "Only the Session Host can change shared world settings.",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                let next = !crate::coop::status().sync_world;
                crate::coop::set_sync_world(next);
            }
            Action::CoopToggleNametags => {
                let next = !crate::coop::status().show_nametags;
                crate::coop::set_show_nametags(next);
            }
            Action::CoopTeleportToPeer => {
                if let Some((peer_name, pos)) = crate::coop::first_peer_pos() {
                    let target = [pos[0] + 2.0, pos[1], pos[2] + 0.4];
                    if !hook::enqueue(MainThreadCmd::TeleportSafe(target)) {
                        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                        let _ = trainer::direct_teleport(base, &self.rvas, target);
                    }
                    self.push_toast(
                        "Online Co-Op",
                        "Teleported to Friend",
                        &format!("Warped beside {peer_name}! Press F / Y / Triangle by their car to ride."),
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "No Connected Friends",
                        "Host or join an online session first, then try Teleport again.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopTeleportToObjective => {
                if crate::coop::is_cutscene_paused() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Cutscene Active",
                        "Wait for the synchronized cutscene to finish before teleporting.",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                if let Some(obj) =
                    crate::coop::host_mission_objective().filter(|o| o.mission_active)
                {
                    let target = [
                        obj.objective_pos[0],
                        obj.objective_pos[1],
                        obj.objective_pos[2] + 1.0,
                    ];
                    if !hook::enqueue(MainThreadCmd::TeleportSafe(target)) {
                        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                        let _ = trainer::direct_teleport(base, &self.rvas, target);
                    }
                    self.push_toast(
                        "Online Co-Op",
                        "Warped to Objective",
                        "Teleported to the Host's live Story Mission objective!",
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "No Active Objective",
                        "Wait for the Session Host to start a Story Mission objective first.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopToggleLoopbackPeer => {
                let active = crate::coop::status().loopback_active;
                if active {
                    if !hook::enqueue(MainThreadCmd::CoopStopLoopbackPeer) {
                        crate::coop::stop_loopback_test_peer();
                    }
                    self.push_toast(
                        "Online Co-Op",
                        "Loopback Stopped",
                        "Stopped the local [::1] test peer.",
                        Duration::from_secs(3),
                        false,
                    );
                } else {
                    if !hook::enqueue(MainThreadCmd::CoopStartLoopbackPeer) {
                        let _ = crate::coop::start_loopback_test_peer(
                            [0.0, 0.0, 10.0],
                            self.rvas.protag_model_hash_0,
                        );
                    }
                    self.push_toast(
                        "Online Co-Op",
                        "Loopback Peer Active",
                        "Local [::1] test peer spawned nearby for offline testing.",
                        Duration::from_secs(4),
                        true,
                    );
                }
            }
            Action::CoopRideWithFriend => {
                if !crate::coop::is_active() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first!",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                let riding = crate::coop::ride_along_peer_id() != 0;
                if riding {
                    if !hook::enqueue(MainThreadCmd::CoopRideWithFriend) {
                        crate::coop::set_ride_along_peer(0);
                    }
                    self.push_toast(
                        "Online Co-Op",
                        "Left Passenger Seat",
                        "Stepped out of your friend's vehicle cleanly.",
                        Duration::from_secs(3),
                        false,
                    );
                } else if let Some((_, peer_name, _, _)) = crate::coop::first_peer_in_vehicle() {
                    let _ = hook::enqueue(MainThreadCmd::CoopRideWithFriend);
                    self.push_toast(
                        "Online Co-Op",
                        "Riding Passenger",
                        &format!("Hopping into the passenger seat with {peer_name}!"),
                        Duration::from_secs(3),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "No Friend Driving",
                        "Wait for a connected friend to get into a vehicle first.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopSendQuickChat(idx) => {
                if let Some(&msg) = crate::coop::COOP_QUICK_CHAT_PRESETS.get(idx) {
                    if crate::coop::send_quick_chat(msg) {
                        self.push_toast(
                            "Online Co-Op",
                            "Quick Chat Sent",
                            msg,
                            Duration::from_secs(3),
                            true,
                        );
                    } else {
                        sound::play(MenuSound::Error);
                        self.push_toast(
                            "Online Co-Op",
                            "Not Connected",
                            "Host or join an online session first!",
                            Duration::from_secs(3),
                            false,
                        );
                    }
                }
            }
            Action::CoopSendTeleportInvite => {
                if !crate::coop::is_active() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first!",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                if hook::enqueue(MainThreadCmd::CoopSendTeleportInvite) {
                    self.push_toast(
                        "Online Co-Op",
                        "Teleport Invite Sent",
                        "Shared your location with all connected friends!",
                        Duration::from_secs(3),
                        true,
                    );
                } else if let Some(p) = self.world.player_xyz
                    && crate::coop::send_teleport_invite(p)
                {
                    self.push_toast(
                        "Online Co-Op",
                        "Teleport Invite Sent",
                        "Shared your location with connected friends!",
                        Duration::from_secs(3),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first!",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopCreateRoom => {
                let relay = self.cfg.coop_relay_addr.clone();
                match crate::coop::create_room(&relay, &self.cfg.coop_player_name) {
                    Ok(code) => {
                        let st = crate::coop::status();
                        let share_text =
                            if st.embedded_relay_active && !st.lan_ipv4_display.is_empty() {
                                format!("{} {code}", st.lan_ipv4_display)
                            } else {
                                code.clone()
                            };
                        let copied = crate::coop::copy_text_to_clipboard(&share_text);
                        if st.embedded_relay_active {
                            let _ = crate::coop::write_invite_file(
                                &self.stuff_dir,
                                &st.lan_ipv4_display,
                                &st.ipv6_display,
                            );
                        }
                        self.push_toast(
                            "Online Co-Op",
                            &format!("Session {code} Ready"),
                            &if st.embedded_relay_active {
                                format!(
                                    "Share {share_text}{}",
                                    if copied { " (copied!)" } else { "!" }
                                )
                            } else if copied {
                                "Invite code copied to clipboard! Share it with friends to join."
                                    .to_owned()
                            } else {
                                "Session ready! Share the 6-char invite code with friends to join."
                                    .to_owned()
                            },
                            Duration::from_secs(6),
                            true,
                        );
                    }
                    Err(e) => {
                        sound::play(MenuSound::Error);
                        self.push_toast("Online Co-Op", "Could Not Host", &e, Duration::from_secs(5), false);
                    }
                }
            }
            Action::CoopStartLocalRelayAndRoom => {
                match crate::coop::start_local_relay_and_create_room(&self.cfg.coop_player_name) {
                    Ok((code, relay_addr)) => {
                        self.cfg.coop_relay_addr = relay_addr.clone();
                        let _ = self.cfg.save(&self.stuff_dir);
                        let invite = format!("{relay_addr} {code}");
                        let copied = crate::coop::copy_text_to_clipboard(&invite);
                        let st = crate::coop::status();
                        let _ = crate::coop::write_invite_file(
                            &self.stuff_dir,
                            &st.lan_ipv4_display,
                            &st.ipv6_display,
                        );
                        self.push_toast(
                            "Online Co-Op",
                            &format!("Session {code} Live"),
                            &format!(
                                "Share {invite}{}",
                                if copied { " (copied!)" } else { "!" }
                            ),
                            Duration::from_secs(6),
                            true,
                        );
                    }
                    Err(e) => {
                        sound::play(MenuSound::Error);
                        self.push_toast("Online Co-Op", "Local Relay Failed", &e, Duration::from_secs(5), false);
                    }
                }
            }
            Action::CoopToggleRevealUid => {
                self.coop_uid_revealed = !self.coop_uid_revealed;
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Player UID",
                    if self.coop_uid_revealed { "Revealed" } else { "Hidden" },
                    if self.coop_uid_revealed {
                        "Your persistent Player UID is now visible in Session Options."
                    } else {
                        "Your persistent Player UID is masked for streamer privacy."
                    },
                    Duration::from_secs(3),
                    self.coop_uid_revealed,
                );
            }
            Action::CoopCopyPlayerUid => {
                if self.cfg.coop_player_uid.trim().is_empty() {
                    self.cfg.coop_player_uid = crate::config::generate_coop_player_uid();
                    crate::coop::set_local_player_uid(&self.cfg.coop_player_uid);
                    let _ = self.cfg.save(&self.stuff_dir);
                }
                let ok = crate::coop::copy_text_to_clipboard(&self.cfg.coop_player_uid);
                sound::play(if ok { MenuSound::Select } else { MenuSound::Error });
                self.push_toast(
                    "Player UID",
                    if ok { "Copied to Clipboard" } else { "Copy Failed" },
                    if ok {
                        "Copied your persistent Player UID to clipboard (kept hidden on screen)."
                    } else {
                        "Could not access Windows clipboard right now."
                    },
                    Duration::from_secs(3),
                    ok,
                );
            }
            Action::CoopCopyRoomCode => {
                let st = crate::coop::status();
                let code = st.room_code;
                if !code.is_empty() {
                    let clip_text = if st.embedded_relay_active
                        && !st.lan_ipv4_display.is_empty()
                    {
                        format!("{} {code}", st.lan_ipv4_display)
                    } else {
                        code.clone()
                    };
                    let ok = crate::coop::copy_text_to_clipboard(&clip_text);
                    let is_pw = st.mode == crate::coop::COOP_MODE_HOST
                        && crate::coop::room_password_is_set();
                    let sub = match (ok, is_pw) {
                        (true, true) => "Invite Code Copied [PW]",
                        (true, false) => "Invite Code Copied",
                        (false, true) => "Invite Code [PW]",
                        (false, false) => "Invite Code",
                    };
                    let body = if is_pw {
                        format!(
                            "Share {clip_text} + password (or CODE:PASSWORD) with friends."
                        )
                    } else {
                        format!("Share {clip_text} with friends — they can press Join by Code!")
                    };
                    self.push_toast(
                        "Online Co-Op",
                        sub,
                        &body,
                        Duration::from_secs(4),
                        true,
                    );
                }
            }
            Action::CoopSummonAllFriends => {
                if !crate::coop::is_active() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first!",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                let st = crate::coop::status();
                if st.mode != crate::coop::COOP_MODE_HOST && !crate::coop::is_dedicated_server() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Host Only",
                        "Only the lobby Host can Summon All.",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                if st.peer_count == 0 {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "No Other Players",
                        "Wait for another player to join before summoning.",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                if !hook::enqueue(MainThreadCmd::CoopSummonAllFriends)
                    && let Some(p) = self.world.player_xyz
                {
                    if crate::coop::send_summon_all(p) {
                        self.push_toast(
                            "Online Co-Op",
                            "Summon Sent",
                            "Sent summon coordinates to all connected players.",
                            Duration::from_secs(3),
                            true,
                        );
                    } else {
                        sound::play(MenuSound::Error);
                        self.push_toast(
                            "Online Co-Op",
                            "Host Only",
                            "Only the lobby Host or server admin can Summon All.",
                            Duration::from_secs(3),
                            false,
                        );
                    }
                }
            }
            Action::CoopToggleAutoTpHost => {
                self.cfg.coop_auto_tp_host = !self.cfg.coop_auto_tp_host;
                crate::coop::set_auto_tp_host(self.cfg.coop_auto_tp_host);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopToggleAcceptSummons => {
                self.cfg.coop_accept_summons = !self.cfg.coop_accept_summons;
                crate::coop::set_accept_summons(self.cfg.coop_accept_summons);
                let _ = self.cfg.save(&self.stuff_dir);
                self.push_toast(
                    "Online Co-Op",
                    if self.cfg.coop_accept_summons {
                        "Accept Host Summons ON"
                    } else {
                        "Accept Host Summons OFF"
                    },
                    if self.cfg.coop_accept_summons {
                        "Host Summon All will teleport you automatically."
                    } else {
                        "Host summons are saved as optional teleport invites instead."
                    },
                    Duration::from_secs(3),
                    self.cfg.coop_accept_summons,
                );
            }
            Action::CoopToggleFriendlyFire => {
                self.cfg.coop_friendly_fire = !self.cfg.coop_friendly_fire;
                crate::coop::set_friendly_fire(self.cfg.coop_friendly_fire);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopTogglePassiveMode => {
                let on = crate::coop::toggle_passive_mode();
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Online Co-Op",
                    if on { "Passive Mode ON" } else { "Passive Mode OFF" },
                    if on {
                        "Protected from PvP damage — shown as ghosted on radar & nameplates."
                    } else {
                        "Returned to normal combat mode."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::CoopToggleSharedWanted => {
                let on = crate::coop::toggle_shared_wanted();
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Online Co-Op",
                    if on { "Shared Wanted ON" } else { "Shared Wanted OFF" },
                    if on {
                        "Police wanted stars now sync across connected players."
                    } else {
                        "Police wanted stars are now independent per player."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::CoopShowPlayerListOverlay => {
                if crate::coop::is_active() {
                    if crate::show_coop_scoreboard_overlay() {
                        self.is_open = false;
                        BRIDGE.menu_open.store(false, Ordering::Release);
                        sound::play(MenuSound::Select);
                    }
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not In A Session",
                        "Host or join a session first, then press Z anytime for the player list.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopToggleCompass => {
                self.cfg.coop_show_compass = !self.cfg.coop_show_compass;
                crate::coop::set_show_compass(self.cfg.coop_show_compass);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopToggleLiveChat => {
                self.cfg.coop_show_chat = !self.cfg.coop_show_chat;
                crate::coop::set_show_chat(self.cfg.coop_show_chat);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopToggleEmbeddedRelay => {
                if crate::coop::embedded_relay_port().is_some() {
                    crate::coop::stop_embedded_relay();
                    self.push_toast(
                        "Online Co-Op",
                        "Local Relay Stopped",
                        "Stopped the built-in local relay server cleanly.",
                        Duration::from_secs(3),
                        false,
                    );
                } else {
                    match crate::coop::start_embedded_relay(27019) {
                        Ok(port) => {
                            let addr = format!("127.0.0.1:{port}");
                            self.cfg.coop_relay_addr = addr.clone();
                            let _ = self.cfg.save(&self.stuff_dir);
                            crate::coop::set_relay_addr(&addr);
                            self.push_toast(
                                "Online Co-Op",
                                "Local Relay Started",
                                &format!("Built-in local relay ready on port {port} for LAN play."),
                                Duration::from_secs(5),
                                true,
                            );
                        }
                        Err(e) => {
                            sound::play(MenuSound::Error);
                            self.push_toast("Online Co-Op", "Local Relay Failed", &e, Duration::from_secs(5), false);
                        }
                    }
                }
            }
            Action::CoopToggleLobbyPublic => {
                self.cfg.coop_lobby_public = !self.cfg.coop_lobby_public;
                crate::coop::set_lobby_public(self.cfg.coop_lobby_public);
                let _ = self.cfg.save(&self.stuff_dir);
                self.push_toast(
                    "Online Co-Op",
                    if self.cfg.coop_lobby_public { "Public Lobby ON" } else { "Private Lobby" },
                    if self.cfg.coop_lobby_public {
                        "Your hosted session will appear in Public & LAN Lobbies!"
                    } else {
                        "Your hosted session is now Private (join by Invite Code only)."
                    },
                    Duration::from_secs(3),
                    self.cfg.coop_lobby_public,
                );
            }
            Action::CoopCycleLobbyMaxPlayers => {
                let d = if step_dir == 0 { 1 } else { step_dir };
                let cur = i32::from(self.cfg.coop_lobby_max_players.clamp(2, 16)) - 2;
                let next = ((cur + d).rem_euclid(15) + 2) as u8;
                self.cfg.coop_lobby_max_players = next;
                crate::coop::set_lobby_max_players(next);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopToggleFairPlay => {
                self.cfg.coop_fair_play = !self.cfg.coop_fair_play;
                crate::coop::set_fair_play_no_godmode(self.cfg.coop_fair_play);
                let _ = self.cfg.save(&self.stuff_dir);
                self.push_toast(
                    "Online Co-Op",
                    if self.cfg.coop_fair_play { "Fair Play ON" } else { "Fair Play OFF" },
                    if self.cfg.coop_fair_play {
                        "God Mode & Infinite Health paused in this session (restores on exit)."
                    } else {
                        "Standard Free-Roam mode — trainer toggles allowed."
                    },
                    Duration::from_secs(4),
                    self.cfg.coop_fair_play,
                );
            }
            Action::CoopRefreshPublicRooms => {
                self.coop_lan_hosts = crate::coop::poll_lan_hosts();
                self.coop_lan_last_poll = Some(Instant::now());
                let _ = crate::coop::request_public_rooms_async(None);
                self.push_toast(
                    "Online Co-Op",
                    "Scanning Lobbies...",
                    "Checking your local network and public lobby directory.",
                    Duration::from_secs(2),
                    true,
                );
            }
            Action::CoopJoinPublicRoom(idx) => {
                let rooms = crate::coop::public_rooms_snapshot();
                if let Some(room) = rooms.get(idx) {
                    let code_bytes = room.room_code.format_dashed();
                    let code = std::str::from_utf8(&code_bytes).unwrap_or("").to_owned();
                    let room_lbl = truncate_menu_label(&room.name, 20);
                    let needs_pw = (room.flags & crate::coop::ROOM_FLAG_PASSWORD_PROTECTED) != 0;
                    if needs_pw {
                        self.coop_pending_pw_room_code = Some(code);
                        self.open_text_prompt(TextPromptKind::CoopJoinPassword);
                    } else if crate::coop::start_join_smart_async(
                        code.clone(),
                        self.cfg.coop_player_name.clone(),
                    ) {
                        self.push_toast(
                            "Online Co-Op",
                            &format!("Joining {room_lbl}..."),
                            &format!("Connecting to lobby {code}..."),
                            Duration::from_secs(4),
                            true,
                        );
                    } else {
                        sound::play(MenuSound::Error);
                        self.push_toast(
                            "Online Co-Op",
                            "Join Failed",
                            "Could not join that lobby — press Scan / Refresh Lobbies and try again.",
                            Duration::from_secs(5),
                            false,
                        );
                    }
                }
            }
            Action::CoopKickPeer(peer_id) => {
                if crate::coop::kick_or_ban_peer(peer_id, false) {
                    self.coop_selected_peer_id = None;
                    self.push_toast(
                        "Online Co-Op",
                        "Player Kicked",
                        "Removed that player from your session.",
                        Duration::from_secs(3),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                }
            }
            Action::CoopBanPeer(peer_id) => {
                if crate::coop::kick_or_ban_peer(peer_id, true) {
                    self.coop_selected_peer_id = None;
                    self.push_toast(
                        "Online Co-Op",
                        "Player Banned",
                        "Removed & blocked that player from rejoining this session.",
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                }
            }
            Action::CoopToggleSessionBar => {
                self.cfg.coop_show_session_bar = !self.cfg.coop_show_session_bar;
                crate::coop::set_show_session_bar(self.cfg.coop_show_session_bar);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopToggleMinimapBlips => {
                self.cfg.coop_show_minimap_blips = !self.cfg.coop_show_minimap_blips;
                crate::coop::set_show_minimap_blips(self.cfg.coop_show_minimap_blips);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopToggleKillfeed => {
                self.cfg.coop_show_killfeed = !self.cfg.coop_show_killfeed;
                crate::coop::set_show_killfeed(self.cfg.coop_show_killfeed);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopToggleStorySync => {
                self.cfg.coop_story_sync = !self.cfg.coop_story_sync;
                crate::coop::set_story_sync(self.cfg.coop_story_sync);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopSyncToHostObjective => {
                if !hook::enqueue(MainThreadCmd::CoopSyncToHostObjective) {
                    let st = crate::coop::story_state();
                    let target = if st.has_objective {
                        Some(st.objective_pos)
                    } else {
                        crate::coop::first_peer_pos().map(|(_, p)| p)
                    };
                    if let Some(p) = target {
                        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                        let _ = trainer::direct_teleport(base, &self.rvas, [p[0] + 2.0, p[1], p[2] + 0.5]);
                    }
                }
            }
            Action::CoopVoteSkipCutscene => {
                if crate::coop::send_cutscene_skip_vote() {
                    self.push_toast(
                        "Online Co-Op",
                        "Cutscene Skip Vote",
                        "Sent your vote to skip this cutscene cleanly.",
                        Duration::from_secs(3),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first!",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopToggleAutoMatchPartner => {
                let next = !crate::coop::auto_match_partner_enabled();
                crate::coop::set_auto_match_partner(next);
            }
            Action::CoopStartChaosTogether => {
                if !crate::coop::is_active() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first!",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                crate::coop::set_chaos_together_active(true);
                self.timed_randomizer_on = true;
                self.sync_hook_loops();
                if !hook::enqueue(MainThreadCmd::CoopStartChaosTogether) {
                    let _ = crate::coop::broadcast_chaos_event(0, 0xC4A0_5123, 20_000, 30_000);
                }
                self.push_toast(
                    "Online Co-Op",
                    "Chaos Together ON",
                    "Synced Chaos Randomizer started for all connected friends!",
                    Duration::from_secs(4),
                    true,
                );
            }
            Action::CoopStopChaosTogether => {
                let _ = crate::coop::stop_chaos_together();
                self.timed_randomizer_on = false;
                self.sync_hook_loops();
                self.push_toast(
                    "Online Co-Op",
                    "Chaos Together Stopped",
                    "Stopped synced Chaos Randomizer cleanly.",
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::CoopStartStreetRace => {
                if !hook::enqueue(MainThreadCmd::CoopStartStreetRace) {
                    if let (Some(p), Some(wp)) = (self.world.player_xyz, self.world.waypoint_xyz) {
                        let _ = crate::coop::start_street_race(p, wp);
                    } else {
                        self.push_toast(
                            "Online Co-Op",
                            "Set Waypoint First",
                            "Place a Pause Map waypoint to mark the Street Race finish line!",
                            Duration::from_secs(4),
                            false,
                        );
                    }
                }
            }
            Action::CoopStopStreetRace => {
                let _ = crate::coop::stop_street_race();
                self.push_toast(
                    "Online Co-Op",
                    "Street Race Stopped",
                    "Ended the active Waypoint Street Race cleanly.",
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::CoopStartInfectedTag => {
                if crate::coop::start_infected_tag(180, 0) {
                    self.push_toast(
                        "Online Co-Op",
                        "Infected Tag Started!",
                        "3-minute [IT] crown tag live! Tag others within 5m.",
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first!",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopStopInfectedTag => {
                let _ = crate::coop::stop_infected_tag();
                self.push_toast(
                    "Online Co-Op",
                    "Infected Tag Stopped",
                    "Ended the Car Sumo / Infected Tag match cleanly.",
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::CoopSyncSpoonerMap => {
                if !hook::enqueue(MainThreadCmd::CoopSyncSpoonerMap) {
                    self.push_toast(
                        "Online Co-Op",
                        "Spooner Sync",
                        "Spawn Spooner props in-game to share your stunt map with friends!",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::CoopBoardFriendsCar(peer_id) => {
                if !crate::coop::is_active() {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Not Connected",
                        "Host or join an online session first!",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                let _ = hook::enqueue(MainThreadCmd::CoopBoardFriendsCar { peer_id });
            }
            Action::CoopAcceptTeleportInvite => {
                if let Some((inv_name, pos)) = crate::coop::last_teleport_invite() {
                    let target = [pos[0] + 2.0, pos[1], pos[2] + 0.4];
                    if !hook::enqueue(MainThreadCmd::TeleportSafe(target)) {
                        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                        let _ = trainer::direct_teleport(base, &self.rvas, target);
                    }
                    self.push_toast(
                        "Online Co-Op",
                        "Accepted Invite",
                        &format!("Warped right beside {inv_name}!"),
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::CoopToggleProximityTrafficSync => {
                let (locked_by_host, _, host_empty) = crate::coop::coop_world_policy_status();
                let st = crate::coop::status();
                let next = !st.proximity_traffic_sync;
                if next && locked_by_host && host_empty {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Controlled by Host",
                        "Host enabled Empty World — only the Session Host can restore traffic & NPCs.",
                        Duration::from_secs(3),
                        false,
                    );
                    return;
                }
                let was_empty = st.empty_world || self.disable_all_npcs || self.disable_all_traffic;
                crate::coop::set_proximity_traffic_sync(next);
                if next && was_empty {
                    self.disable_all_npcs = false;
                    self.disable_all_traffic = false;
                    self.ped_density = 1.0;
                    self.veh_density = 1.0;
                    self.decrease_peds = false;
                    self.decrease_vehs = false;
                    self.sync_hook_loops();
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                    if !hook::enqueue(MainThreadCmd::SetPedDensity(1.0)) {
                        let _ = trainer::direct_set_ped_density(base, &self.rvas, 1.0);
                    }
                    if !hook::enqueue(MainThreadCmd::SetVehDensity(1.0)) {
                        let _ = trainer::direct_set_veh_density(base, &self.rvas, 1.0);
                    }
                }
                self.push_toast(
                    "Online Co-Op",
                    if next { "Proximity Sync ON" } else { "Proximity Sync OFF" },
                    if next && was_empty {
                        "Turned off Empty World and enabled nearby Traffic & NPC Sync!"
                    } else if next {
                        "Enabled nearby Traffic & NPC Sync around players!"
                    } else {
                        "Disabled nearby Traffic & NPC Sync cleanly."
                    },
                    Duration::from_secs(3),
                    next,
                );
            }
            Action::CoopAdjustNpcSyncCap => {
                let next = if dir == 0 {
                    const PRESETS: [u8; 9] = [0, 4, 8, 12, 16, 24, 32, 48, 64];
                    let pos = PRESETS
                        .iter()
                        .position(|&v| v > self.cfg.coop_npc_sync_cap)
                        .unwrap_or(0);
                    PRESETS[pos]
                } else {
                    (i32::from(self.cfg.coop_npc_sync_cap) + dir)
                        .clamp(0, i32::from(crate::config::COOP_SYNC_CAP_MAX))
                        as u8
                };
                self.cfg.coop_npc_sync_cap = next;
                crate::config::set_coop_npc_sync_cap(next);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopAdjustVehSyncCap => {
                let next = if dir == 0 {
                    const PRESETS: [u8; 9] = [0, 4, 8, 12, 16, 24, 32, 48, 64];
                    let pos = PRESETS
                        .iter()
                        .position(|&v| v > self.cfg.coop_veh_sync_cap)
                        .unwrap_or(0);
                    PRESETS[pos]
                } else {
                    (i32::from(self.cfg.coop_veh_sync_cap) + dir)
                        .clamp(0, i32::from(crate::config::COOP_SYNC_CAP_MAX))
                        as u8
                };
                self.cfg.coop_veh_sync_cap = next;
                crate::config::set_coop_veh_sync_cap(next);
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::CoopPasteAndJoinClipboard => {
                if dir != 0 {
                    return;
                }
                match crate::coop::read_clipboard_text() {
                    Some(raw) => {
                        let _ = self.join_from_coop_clipboard_text(&raw);
                    }
                    None => {
                        sound::play(MenuSound::Error);
                        self.push_toast(
                            "Online Co-Op",
                            "Clipboard Empty",
                            "Copy a 6-char invite code (e.g. K7M-9P2) or IP:Port first!",
                            Duration::from_secs(5),
                            false,
                        );
                    }
                }
            }
            Action::CoopCycleRelayRegion => {
                let next = crate::coop::cycle_relay_region(step_dir);
                self.cfg.coop_relay_region = next.slug().to_owned();
                let _ = self.cfg.save(&self.stuff_dir);
                let disp = crate::coop::relay_region_display();
                sound::play(MenuSound::NavLeftRight);
                self.push_toast(
                    "Online Co-Op",
                    &disp,
                    "Selected relay region (Auto picks lowest ping with direct connect).",
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::CoopProbeRegions => {
                let started = crate::coop::probe_regions_async();
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Online Co-Op",
                    if started { "Testing Regions..." } else { "Regions Cached" },
                    "Measuring live ping & NAT reachability across relay regions.",
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::CoopToggleStoryWantedSync => {
                let next = !crate::coop::story_wanted_sync_enabled();
                self.cfg.coop_story_sync_wanted = next;
                crate::coop::set_story_wanted_sync(next);
                let _ = self.cfg.save(&self.stuff_dir);
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Online Co-Op",
                    if next { "Wanted Sync ON" } else { "Wanted Independent" },
                    if next {
                        "Host police wanted level will sync during Story Co-Op."
                    } else {
                        "Your police wanted level stays independent from other players."
                    },
                    Duration::from_secs(3),
                    next,
                );
            }
            Action::CoopSelectRecentRelay(idx) => {
                if let Some(addr) = crate::coop::select_recent_custom_relay(idx) {
                    self.cfg.coop_relay_addr = addr.clone();
                    self.cfg.coop_relay_region = "custom".to_owned();
                    self.cfg.coop_recent_relays = crate::coop::recent_custom_relays();
                    if self.cfg.sync_with_config {
                        let _ = self.cfg.save(&self.stuff_dir);
                    }
                    let _ = crate::coop::request_public_rooms_async(None);
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        "Recent Relay Selected",
                        &format!("Switched to custom relay: {addr}"),
                        Duration::from_secs(3),
                        true,
                    );
                } else {
                    sound::play(MenuSound::Error);
                }
            }
            Action::CoopClearRecentRelays => {
                crate::coop::clear_recent_custom_relays();
                self.cfg.coop_recent_relays.clear();
                if self.cfg.sync_with_config {
                    let _ = self.cfg.save(&self.stuff_dir);
                }
                self.push_toast(
                    "Online Co-Op",
                    "Recent Relays Cleared",
                    "Cleared saved recent custom relay addresses.",
                    Duration::from_secs(3),
                    false,
                );
            }
            _ => {}
        }
    }

    /// Parses pasted clipboard text (`IP:Port`, `Invite Code`, or `Relay + Code`) and initiates
    /// the matching Co-Op join flow cleanly (`v3.4.3` / `v3.8.0`).
    pub fn join_from_coop_clipboard_text(&mut self, raw: &str) -> bool {
        let (addr_opt, code_opt) = crate::coop::parse_coop_clipboard(raw);
        match (addr_opt, code_opt) {
            (Some(relay), Some(code)) => {
                self.cfg.coop_relay_addr = relay.clone();
                let _ = self.cfg.save(&self.stuff_dir);
                sync_coop_v340_config(&self.cfg);
                let combined = format!("{relay} {code}");
                if crate::coop::start_join_smart_async(combined, self.cfg.coop_player_name.clone()) {
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        &format!("Joining {code}..."),
                        &format!("Connecting via {relay} from clipboard..."),
                        Duration::from_secs(5),
                        true,
                    );
                    true
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Join Failed",
                        "Could not start connection from clipboard — check the invite and try again.",
                        Duration::from_secs(5),
                        false,
                    );
                    false
                }
            }
            (None, Some(code)) => {
                if crate::coop::start_join_smart_async(
                    code.clone(),
                    self.cfg.coop_player_name.clone(),
                ) {
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        &format!("Joining {code}..."),
                        "Connecting via clipboard invite code — Auto-TP warps you on arrival.",
                        Duration::from_secs(5),
                        true,
                    );
                    true
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Join Failed",
                        "Check your 6-char invite code (e.g. K7M-9P2) and try again.",
                        Duration::from_secs(5),
                        false,
                    );
                    false
                }
            }
            (Some(addr), None) => {
                self.cfg.coop_last_peer = addr.clone();
                let _ = self.cfg.save(&self.stuff_dir);
                if crate::coop::start_join_smart_async(addr.clone(), self.cfg.coop_player_name.clone())
                {
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Online Co-Op",
                        "Joining Session...",
                        &format!("Connecting directly to {addr} from clipboard..."),
                        Duration::from_secs(5),
                        true,
                    );
                    true
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Online Co-Op",
                        "Join Failed",
                        "Could not reach that host address — check IP:Port and try again.",
                        Duration::from_secs(5),
                        false,
                    );
                    false
                }
            }
            (None, None) => {
                sound::play(MenuSound::Error);
                self.push_toast(
                    "Online Co-Op",
                    "Clipboard Empty",
                    "Copy a 6-char invite code (e.g. K7M-9P2) or IP:Port first!",
                    Duration::from_secs(5),
                    false,
                );
                false
            }
        }
    }
}

/// Detects loopback or RFC-1918 LAN relay addresses so the UI can remind hosts to use a
/// regional cloud relay or public hostname/IP when inviting online friends outside LAN.
pub(super) fn is_local_or_lan_relay_addr(raw: &str) -> bool {
    let trimmed = raw.trim().to_ascii_lowercase();
    let host = if let Some(rest) = trimmed.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        trimmed.split(':').next().unwrap_or("")
    };
    if host == "localhost" || host == "::1" || host == "0.0.0.0" || host.starts_with("127.") {
        return true;
    }
    if host.starts_with("192.168.") || host.starts_with("10.") {
        return true;
    }
    if let Some(rest) = host.strip_prefix("172.")
        && let Some(oct2) = rest.split('.').next().and_then(|s| s.parse::<u8>().ok())
        && (16..=31).contains(&oct2)
    {
        return true;
    }
    false
}
