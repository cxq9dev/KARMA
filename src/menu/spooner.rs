//! `spooner` menu builders (modular `src/menu/spooner.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_spooner_items(&self, sub: SubmenuId, _proxy: bool, _has_trainer: bool) -> Option<Vec<MenuItem>> {
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::ObjectSpooner => {
                let hud = hook::spooner_hud_snapshot();
                let f9_mode_lbl = if self.cfg.f9_mode == 1 {
                    "Cinematic Free Cam"
                } else {
                    "Object Spooner (Classic F9)"
                };
                items.push(MenuItem::toggle(
                    "Spooner Camera [F9]",
                    hud.spooner_cam_active,
                    Action::ToggleSpoonerCam,
                    "Classic F9 Spooner Camera: LMB drag, RMB props, Scroll pitch, Q/E roll, F menu!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "F9 Keybind Mode",
                    f9_mode_lbl.into(),
                    Action::CycleF9Mode,
                    "Choose whether F9 opens Classic Object Spooner Camera or HUD-free Cinematic Free Cam.",
                    true,
                ));
                items.push(MenuItem::toggle("Spooner Mode", self.spooner_mode, Action::ToggleSpoonerMode, "Prop builder HUD + IJKL/UO/NM/Del controls when menu is closed!", true));
                items.push(MenuItem::toggle("Spooner FreeCam", self.freecam_enabled, Action::ToggleFreeCam, "Fly freely while placing & editing Spooner builds!", true));
                items.push(MenuItem::submenu(
                    "Entity Properties [RMB]",
                    SubmenuId::SpoonerEntityProps,
                    "Edit hovered/selected entity properties: Frozen, God, Collision, Gravity & AI!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Spawn Vehicles (Crosshair)",
                    SubmenuId::SpoonerSpawnVehicles,
                    "Preview & place vehicles live at your Spooner crosshair (Q/E rotate, Enter spawn)!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Spawn Peds (Crosshair)",
                    SubmenuId::SpoonerSpawnPeds,
                    "Preview & place peds live at your Spooner crosshair (Q/E rotate, Enter spawn)!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Markers ({})", hud.marker_count),
                    SubmenuId::SpoonerMarkers,
                    "Place world markers at crosshair [M], teleport to markers, or remove them!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Transform & Attach",
                    SubmenuId::SpoonerTransform,
                    "Move, rotate & scale in 3D, attach to player/car & quick presets!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Entity Database ({})", hud.total_count),
                    SubmenuId::SpoonerDatabase,
                    "Manage every spawned/grabbed Prop, Vehicle & Ped: TP, Bring, AI & Edit!",
                    true,
                ));
                items.push(MenuItem::submenu("Saved Scenes", SubmenuId::SpoonerScenes, "Save & load Object Spooner maps from karmaStuff/Spooner/*.json!", true));
                items.push(MenuItem::submenu(
                    &format!("Stunt Maps ({})", self.spooner_maps.len()),
                    SubmenuId::SpoonerMaps,
                    "Save, load & delete complete Stunt Maps in karmaStuff/Maps/*.json!",
                    true,
                ));
                items.push(MenuItem::submenu("Spooner Settings", SubmenuId::SpoonerSettings, "Configure dynamic physics, invincibility & bounding box HUD!", true));
                items.push(MenuItem::sep("---Grab & Cleanup---"));
                items.push(MenuItem::option("Grab Aimed Entity", Action::SpoonerGrabAimed, "Picks the exact Prop, Vehicle or Ped under your 3D camera crosshair!", true));
                items.push(MenuItem::option("Grab Nearest Prop", Action::SpoonerGrabNearest, "Selects the closest live prop in front of you!", true));
                items.push(MenuItem::option("Track Current Vehicle", Action::SpoonerTrackLastVehicle, "Adds your vehicle to Spooner so you can move, rotate, freeze & save it!", true));
                items.push(MenuItem::option("Delete Selected", Action::SpoonerDeleteSelected, "Safely removes the currently selected Spooner entity!", true));
                items.push(MenuItem::option("Clear All Spawned", Action::SpoonerClearAll, "Deletes all entities currently tracked by Object Spooner!", true));
                items.push(MenuItem::sep("---Prop Spawner---"));
                let scan_p_lbl = if self.live_props.is_empty() {
                    "Scan Live Props".into()
                } else {
                    format!("Rescan Props ({})", self.live_props.len())
                };
                items.push(MenuItem::option(&scan_p_lbl, Action::ScanLiveProps, "Scans live game memory for all spawnable world props!", true));
                let psearch_lbl = if self.prop_search.is_empty() {
                    "Search Props...".into()
                } else {
                    format!("Search: \"{}\"", self.prop_search)
                };
                items.push(MenuItem::option(&psearch_lbl, Action::OpenTextPrompt(TextPromptKind::PropSearch), "Type to filter all discovered props by name or hash!", true));
                if !self.prop_search.is_empty() {
                    items.push(MenuItem::option("Clear Prop Search", Action::ClearPropSearch, "Show full uncapped prop catalog!", true));
                }
                items.push(MenuItem::option("Input Prop Hash64...", Action::OpenTextPrompt(TextPromptKind::SpoonerPropHash64), "Type any 64-bit prop model hash to auto-stream & spawn ahead!", true));
                if self.cfg.developer_mode {
                    let prop_copy_lbl = if self.last_spawned_prop_hash64 != 0 {
                        format!("Copy Prop Hash (0x{:08X}...)", (self.last_spawned_prop_hash64 >> 32) as u32)
                    } else {
                        "Copy Last Prop Hash".into()
                    };
                    items.push(MenuItem::option(
                        &prop_copy_lbl,
                        Action::CopyLastHash(2),
                        "Copies the last spawned prop 64-bit hex hash to your clipboard!",
                        true,
                    ));
                }
                if !self.live_props.is_empty() {
                    let needle = self.prop_search.to_ascii_lowercase();
                    items.push(MenuItem::sep(&format!("---All Live Props ({})---", self.live_props.len())));
                    for (idx, p) in self.live_props.iter().enumerate() {
                        if !needle.is_empty()
                            && !p.name.to_ascii_lowercase().contains(&needle)
                            && !format!("{:016x}", p.hash64).contains(&needle)
                        {
                            continue;
                        }
                        items.push(MenuItem::option(
                            &p.name,
                            Action::SpoonerSpawnLiveProp(idx),
                            &format!("Auto-streams & spawns prop 0x{:016X} ahead (or at crosshair)!", p.hash64),
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Prop,
                            title: p.name.clone(),
                            subtitle: format!("World Prop  •  0x{:08X}", (p.hash64 >> 32) as u32),
                            badge: "PROP".into(),
                            exact_slug: slugify(&p.name),
                            hash_hex: format!("{:016x}", p.hash64),
                            category_slug: "world_prop".into(),
                        }));
                    }
                } else {
                    items.push(MenuItem::sep("---Quick Spawn Props (Launch Game to Scan All)---"));
                    for (idx, prop) in SPOONER_PROPS.iter().enumerate() {
                        items.push(MenuItem::option(prop, Action::SpoonerSpawn(idx), "Spawns live prop from scanned prop catalog!", true).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Prop,
                            title: (*prop).to_owned(),
                            subtitle: "Object Spooner Prop".into(),
                            badge: "PROP".into(),
                            exact_slug: slugify(prop),
                            hash_hex: String::new(),
                            category_slug: "world_prop".into(),
                        }));
                    }
                }
            }

            SubmenuId::SpoonerTransform => {
                let hud = hook::spooner_hud_snapshot();
                let att = hook::spooner_attach_offset();
                let att_rot = hook::spooner_attach_rot();
                let att_tgt = hook::spooner_attach_target() as usize;
                let bone_idx = usize::from(hook::spooner_attach_bone()) % SPOONER_ATTACH_BONES.len();
                let sel_lbl = if hud.total_count == 0 {
                    "None (0)".into()
                } else {
                    format!("#{} / {}", hud.selected_idx + 1, hud.total_count)
                };
                items.push(MenuItem::sep("---Position, Rotation & Scale---"));
                items.push(MenuItem::slider("Selected Entity", sel_lbl, Action::SpoonerSelectProp, "Cycle between your spawned / grabbed entities (Left / Right)!", true));
                items.push(MenuItem::slider("Move X (East/West)", format!("{:.1}", hud.selected_pos[0]), Action::SpoonerNudgeX, "Nudge selected entity along X axis (+/- 0.5m)!", true));
                items.push(MenuItem::slider("Move Y (North/South)", format!("{:.1}", hud.selected_pos[1]), Action::SpoonerNudgeY, "Nudge selected entity along Y axis (+/- 0.5m)!", true));
                items.push(MenuItem::slider("Move Z (Height)", format!("{:.1}", hud.selected_pos[2]), Action::SpoonerNudgeZ, "Raise or lower selected entity (+/- 0.5m)!", true));
                items.push(MenuItem::slider("Rotate Yaw", "< +/- 15 deg >".into(), Action::SpoonerRotateYaw, "Rotate selected entity around Z axis (Yaw)!", true));
                items.push(MenuItem::slider("Rotate Pitch", "< +/- 15 deg >".into(), Action::SpoonerRotatePitch, "Tilt selected entity nose up/down (Pitch)!", true));
                items.push(MenuItem::slider("Rotate Roll", "< +/- 15 deg >".into(), Action::SpoonerRotateRoll, "Bank selected entity left/right (Roll)!", true));
                items.push(MenuItem::option("Clone Selected Entity", Action::SpoonerCloneSelected, "Spawns an instant copy of the currently selected entity!", true));
                items.push(MenuItem::toggle("Freeze Selected Entity", hud.frozen, Action::SpoonerToggleFreeze, "Toggle physics freeze on selected entity!", true));
                items.push(MenuItem::toggle("Invincible Selected Entity", hud.invincible, Action::SpoonerToggleGod, "Toggle indestructible God Mode on selected entity!", true));
                items.push(MenuItem::slider("Selected Opacity (Alpha)", format!("{}", self.spooner_sel_alpha), Action::SpoonerAdjustSelectedAlpha, "Per-entity transparency (0 Invisible - 255 Solid), saved in JSON!", true));
                items.push(MenuItem::slider("Selected Entity Scale", format!("{:.2}x", self.spooner_sel_scale), Action::SpoonerAdjustSelectedScale, "Per-entity 3D scale (0.35x - 3.00x), persisted in Spooner JSON!", true));
                items.push(MenuItem::toggle("Selected Entity Collision", self.spooner_sel_collision, Action::SpoonerToggleSelectedCollision, "Toggles physics collision / freeze state on selected entity!", true));
                items.push(MenuItem::slider("Ped Task Sequence Runner", SPOONER_TASK_SEQS[self.spooner_task_seq_idx % SPOONER_TASK_SEQS.len()].into(), Action::SpoonerCycleTaskSeq, "Runs continuous multi-step AI task loops on selected Spooner Ped!", true));
                items.push(MenuItem::sep("---Attach & Quick Presets---"));
                items.push(MenuItem::slider("Attach Target (Menya-Car)", SPOONER_ATTACH_TARGETS[att_tgt % SPOONER_ATTACH_TARGETS.len()].into(), Action::SpoonerCycleAttachTarget, "Attach selected entity to Player, Current Vehicle, or Prev Entity!", true));
                items.push(MenuItem::slider("Attach Bone Preset", SPOONER_ATTACH_BONES[bone_idx].into(), Action::SpoonerCycleAttachBone, "Snap anchor to Ped Head/Hands/Spine or Veh Roof/Hood/Bumper/Trunk!", true));
                items.push(MenuItem::toggle("Attach Lock Active", hud.attached, Action::SpoonerToggleAttach, "Locks selected entity to chosen Attach Target with 6-DOF offsets!", true));
                items.push(MenuItem::option("Attach -> Player", Action::SpoonerNativeAttachPlayer, "Hard-attaches selected entity onto player ped with zero jitter!", true));
                items.push(MenuItem::option("Attach -> Vehicle", Action::SpoonerNativeAttachVehicle, "Hard-attaches selected entity onto active vehicle with zero jitter!", true));
                items.push(MenuItem::option("Preset: Ramp Bumper (Vehicle)", Action::SpoonerQuickAttachPreset(0), "Snaps selected prop as an angled front-bumper ramp on your vehicle!", true));
                items.push(MenuItem::option("Preset: Roof Mount (Vehicle)", Action::SpoonerQuickAttachPreset(1), "Mounts selected prop centered cleanly on your vehicle's roof!", true));
                items.push(MenuItem::option("Preset: Player Hat / Head", Action::SpoonerQuickAttachPreset(2), "Attaches selected prop cleanly above your character's head!", true));
                items.push(MenuItem::option("Preset: Player Carry Ahead", Action::SpoonerQuickAttachPreset(3), "Attaches selected prop in front of your character at chest height!", true));
                items.push(MenuItem::option("Detach Selected Entity", Action::SpoonerNativeDetach, "Detaches selected entity cleanly & restores normal physics!", true));
                items.push(MenuItem::option("Detach All Attached Entities", Action::SpoonerDetachAll, "Detaches every attached Spooner entity cleanly!", true));
                items.push(MenuItem::slider("Attach Offset X (Side)", format!("{:+.1} m", att[0]), Action::SpoonerAdjustAttachX, "Adjust lateral attachment offset (+/- 0.2m)!", true));
                items.push(MenuItem::slider("Attach Offset Y (Ahead)", format!("{:+.1} m", att[1]), Action::SpoonerAdjustAttachY, "Adjust forward attachment offset (+/- 0.2m)!", true));
                items.push(MenuItem::slider("Attach Offset Z (Height)", format!("{:+.1} m", att[2]), Action::SpoonerAdjustAttachZ, "Adjust vertical attachment offset (+/- 0.2m)!", true));
                items.push(MenuItem::slider("Attach Pitch", format!("{:+.0} deg", att_rot[0]), Action::SpoonerAdjustAttachPitch, "Adjust 6-DOF attachment local Pitch (+/- 15 deg)!", true));
                items.push(MenuItem::slider("Attach Roll", format!("{:+.0} deg", att_rot[1]), Action::SpoonerAdjustAttachRoll, "Adjust 6-DOF attachment local Roll (+/- 15 deg)!", true));
                items.push(MenuItem::slider("Attach Yaw", format!("{:+.0} deg", att_rot[2]), Action::SpoonerAdjustAttachYaw, "Adjust 6-DOF attachment local Yaw (+/- 15 deg)!", true));
                items.push(MenuItem::option("Reset Attach Transform", Action::SpoonerResetAttachTransform, "Resets 6-DOF attachment offsets & angles back to default!", true));
            }

            SubmenuId::SpoonerDatabase => {
                let hud = hook::spooner_hud_snapshot();
                let entries = hook::spooner_database_snapshot();
                items.push(MenuItem::sep("---Selected Entity Quick Actions---"));
                let sel_tag = if entries.is_empty() {
                    "None".into()
                } else {
                    format!("#{} / {} (0x{:X})", hud.selected_idx + 1, entries.len(), hud.selected_ptr)
                };
                items.push(MenuItem::tag("Active Selection", sel_tag, "Currently targeted entity in Object Spooner Database", true));
                items.push(MenuItem::option("Teleport To Selected Entity", Action::SpoonerTeleportToSelected, "Warps player cleanly beside the selected Spooner entity!", true));
                items.push(MenuItem::option("Bring Selected Entity Here", Action::SpoonerBringSelected, "Warps selected Spooner entity 3.5m in front of player!", true));
                items.push(MenuItem::option("Task Ped: Make Armed Defender", Action::SpoonerTaskSelectedPed(1), "Converts selected Spooner Ped into an Armed Defending Bodyguard!", true));
                items.push(MenuItem::option("Task Ped: Make Armed Attacker", Action::SpoonerTaskSelectedPed(2), "Converts selected Spooner Ped into an Armed Hostile Attacker!", true));
                items.push(MenuItem::option("Task Ped: Hands Up (Surrender)", Action::SpoonerTaskSelectedPed(3), "Issues TASK_HANDS_UP on selected Spooner Ped!", true));
                items.push(MenuItem::option("Task Ped: Use Nearest Scenario", Action::SpoonerTaskSelectedPed(5), "Issues TASK_USE_NEAREST_SCENARIO_TO_POS on selected Spooner Ped!", true));
                items.push(MenuItem::option("Task Ped: Drive Car (Wander)", Action::SpoonerTaskSelectedPed(6), "Warps selected Ped into car & cruises Metro via TASK_VEHICLE_DRIVE_WANDER!", true));
                items.push(MenuItem::option("Task Ped: Chase Me In Vehicle", Action::SpoonerTaskSelectedPed(7), "Warps selected Ped into car & pursues you via TASK_VEHICLE_CHASE!", true));
                items.push(MenuItem::option("Task Ped: Clear All Tasks", Action::SpoonerTaskSelectedPed(4), "Calls CLEAR_PED_TASKS on selected Spooner Ped!", true));
                items.push(MenuItem::option("Clone Selected Entity", Action::SpoonerCloneSelected, "Duplicates selected entity!", true));
                items.push(MenuItem::toggle("Freeze Selected Entity", hud.frozen, Action::SpoonerToggleFreeze, "Freeze/unfreeze selected entity physics", true));
                items.push(MenuItem::toggle("Invincible Selected Entity", hud.invincible, Action::SpoonerToggleGod, "Toggle damage-proof God Mode on selected entity", true));
                items.push(MenuItem::option("Delete Selected Entity", Action::SpoonerDeleteSelected, "Deletes selected entity via DestroyEntity", true));
                items.push(MenuItem::sep(&format!("---Tracked Entities ({})---", entries.len())));
                if entries.is_empty() {
                    items.push(MenuItem::tag("Database Empty", "0 Entities".into(), "Spawn a prop, grab an aimed entity, or spawn a squad ped to populate!", true));
                } else {
                    for (idx, kind, ptr, hash64, frozen, god, attached) in entries {
                        let k_lbl = match kind {
                            1 => "VEH",
                            2 => "PED",
                            _ => "PROP",
                        };
                        let flags = format!(
                            "{}{}{}",
                            if frozen { "F" } else { "-" },
                            if god { "G" } else { "-" },
                            if attached { "A" } else { "-" }
                        );
                        items.push(MenuItem::tick(
                            &format!("#{} [{}] 0x{:08X} ({})", idx + 1, k_lbl, (hash64 >> 32) as u32, flags),
                            idx == hud.selected_idx,
                            Action::SpoonerSelectIndex(idx),
                            &format!("Select {} ptr=0x{:X} hash=0x{:016X} (F=Frozen G=God A=Attached)", k_lbl, ptr, hash64),
                            true,
                        ));
                    }
                }
            }

            SubmenuId::SpoonerSettings => {
                items.push(MenuItem::toggle("Spawn Dynamic Props", self.spooner_dynamic, Action::ToggleSpoonerDynamic, "Enable physics on newly spawned objects", true));
                items.push(MenuItem::toggle("Spawn Invincible Entities", self.spooner_invincible, Action::ToggleSpoonerInvincible, "Newly placed props/vehicles are indestructible", true));
                items.push(MenuItem::toggle("Show Bounding Box", self.spooner_box, Action::ToggleSpoonerBox, "Draw wireframe gizmo around selected entity", true));
            }

            SubmenuId::SpoonerScenes => {
                items.push(MenuItem::option("Save Current Spooner Scene...", Action::OpenTextPrompt(TextPromptKind::SaveSpoonerScene), "Saves all tracked props/vehicles/peds to karmaStuff/Spooner/<name>.json", true));
                items.push(MenuItem::sep(&format!("---Saved Scenes ({})---", self.spooner_scenes.len())));
                if self.spooner_scenes.is_empty() {
                    items.push(MenuItem::tag("No Saved Scenes Yet", "Empty".into(), "Spawn or grab props then choose 'Save Current Spooner Scene...' above!", true));
                } else {
                    for (idx, name) in self.spooner_scenes.iter().enumerate() {
                        items.push(MenuItem::option(
                            name,
                            Action::LoadSpoonerScene(idx),
                            "Streams & rebuilds every entity in this saved Spooner map!",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::SpoonerMaps => {
                items.push(MenuItem::option(
                    "Save Current Stunt Map... (Maps/*.json)",
                    Action::OpenTextPrompt(TextPromptKind::SaveSpoonerMapName),
                    "Saves tracked props/cars/peds, transforms & attachments into Maps/<name>.json!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Delete Mode (Select To Remove)",
                    self.spooner_map_delete_mode,
                    Action::ToggleSpoonerMapDeleteMode,
                    "When ON, pressing Enter on a saved map permanently deletes its file from Maps/!",
                    true,
                ));
                items.push(MenuItem::sep(&format!(
                    "---Saved Stunt Maps ({})---",
                    self.spooner_maps.len()
                )));
                if self.spooner_maps.is_empty() {
                    items.push(MenuItem::tag(
                        "No Saved Maps Yet",
                        "Empty".into(),
                        "Spawn props/ramps then select 'Save Current Stunt Map...' above!",
                        true,
                    ));
                } else {
                    for (idx, name) in self.spooner_maps.iter().enumerate() {
                        let (lbl, act, desc) = if self.spooner_map_delete_mode {
                            (
                                format!("[DELETE] {name}"),
                                Action::DeleteSpoonerMap(idx),
                                "Permanently deletes this saved map .json from karmaStuff/Maps/!",
                            )
                        } else {
                            (
                                name.clone(),
                                Action::LoadSpoonerMap(idx),
                                "Restores all props, vehicles, peds, transforms, freeze/alpha/collision & attachments!",
                            )
                        };
                        items.push(MenuItem::option(&lbl, act, desc, true));
                    }
                }
            }

            SubmenuId::SpoonerEntityProps => {
                let p = hook::spooner_target_props_snapshot();
                items = self.build_spooner_entity_props_items(&p);
            }

            SubmenuId::SpoonerMarkers => {
                let markers = hook::spooner_markers_snapshot();
                items.push(MenuItem::sep("---Spooner Markers---"));
                items.push(MenuItem::option(
                    "Place Marker at Crosshair [M]",
                    Action::SpoonerPlaceMarkerNow,
                    "Drops a named Spooner marker at your current crosshair hit point!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear All Markers",
                    Action::SpoonerClearMarkers,
                    "Removes all placed Spooner markers from this session.",
                    true,
                ));
                items.push(MenuItem::sep(&format!("---Placed Markers ({})---", markers.len())));
                if markers.is_empty() {
                    items.push(MenuItem::tag(
                        "No Markers Placed",
                        "0 Markers".into(),
                        "Press M in Spooner Camera [F9] or click Place Marker above!",
                        true,
                    ));
                } else {
                    for m in markers {
                        items.push(MenuItem::option(
                            &format!("TP -> {} (#{})", truncate_menu_label(&m.name, 20), m.id),
                            Action::SpoonerTeleportToMarker(m.id),
                            &format!("Warps directly to marker ({:.0}, {:.0}, {:.0}).", m.pos[0], m.pos[1], m.pos[2]),
                            true,
                        ));
                        items.push(MenuItem::option(
                            &format!("Remove Marker #{}", m.id),
                            Action::SpoonerRemoveMarker(m.id),
                            "Deletes this marker from the Spooner session.",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::SpoonerSpawnVehicles => {
                items.push(MenuItem::sep("---Spooner Crosshair Vehicles---"));
                if self.live_vehicles.is_empty() {
                    items.push(MenuItem::option(
                        "Scan Live Vehicles",
                        Action::ScanLiveVehicles,
                        "Scans live vehicle models so you can preview & place them at crosshair!",
                        true,
                    ));
                    for (idx, v) in self.rvas.builtin_vehicles.iter().enumerate() {
                        items.push(MenuItem::option(
                            &v.name,
                            Action::SpoonerPreviewCommitVehicle(v.hash64),
                            "Highlight to preview at crosshair (Q/E rotate), Enter to spawn!",
                            true,
                        ));
                        let _ = idx;
                    }
                } else {
                    for v in &self.live_vehicles {
                        let lbl = if v.name.trim().is_empty() {
                            format!("Vehicle 0x{:08X}", (v.hash64 >> 32) as u32)
                        } else {
                            v.name.clone()
                        };
                        items.push(MenuItem::option(
                            &truncate_menu_label(&lbl, 34),
                            Action::SpoonerPreviewCommitVehicle(v.hash64),
                            "Highlight to preview at crosshair (Q/E rotate), Enter to spawn!",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::SpoonerSpawnPeds => {
                items.push(MenuItem::sep("---Spooner Crosshair Peds---"));
                if self.live_peds.is_empty() {
                    items.push(MenuItem::option(
                        "Scan Live Peds",
                        Action::ScanLivePeds,
                        "Scans live ped models so you can preview & place them at crosshair!",
                        true,
                    ));
                } else {
                    for p in &self.live_peds {
                        let lbl = crate::names::format_ped_display_name(&p.name, p.hash64, self.cfg.developer_mode);
                        items.push(MenuItem::option(
                            &truncate_menu_label(&lbl, 34),
                            Action::SpoonerPreviewCommitPed(p.hash64),
                            "Highlight to preview at crosshair (Q/E rotate), Enter to spawn!",
                            true,
                        ));
                    }
                }
            }

            _ => return None,
        }
        Some(items)
    }

    pub(super) fn build_spooner_entity_props_items(
        &self,
        p: &hook::SpoonerEntityPropsSnapshot,
    ) -> Vec<MenuItem> {
        let mut items = Vec::with_capacity(32);
        let att_tgt = (p.attach_target as usize) % SPOONER_ATTACH_TARGETS.len();
        let kind_lbl = match p.kind {
            1 => "Vehicle",
            2 => "Ped",
            0 => "Object",
            _ => "None",
        };
        items.push(MenuItem::sep("---Target Entity---"));
        if !p.valid {
            items.push(MenuItem::tag(
                "No Entity Inspected",
                "Aim + RMB".into(),
                "Aim at any Object, Vehicle or Ped in Spooner Camera [F9] and click RMB!",
                true,
            ));
            items.push(MenuItem::option(
                "Inspect Aimed Entity",
                Action::SpoonerInspectHovered,
                "Captures the entity currently under your Spooner crosshair for editing!",
                true,
            ));
            return items;
        }
        let name_tag = if !p.name.is_empty() {
            truncate_menu_label(&p.name, 20)
        } else {
            format!("0x{:08X}", (p.hash64 >> 32) as u32)
        };
        items.push(MenuItem::tag(
            &format!("{kind_lbl} Target"),
            name_tag,
            "Live entity inspected in Classic Object Spooner (stays in Spooner Camera).",
            true,
        ));
        items.push(MenuItem::toggle(
            "Entity Is In Database",
            p.in_db,
            Action::SpoonerTargetToggleDb,
            "Adds or removes this entity from the Spooner Database for scene saving.",
            true,
        ));
        items.push(MenuItem::option(
            "Copy",
            Action::SpoonerTargetClone,
            "Clones this entity in place at its exact pose and scale!",
            true,
        ));
        items.push(MenuItem::option(
            "Delete",
            Action::SpoonerTargetDelete,
            "Deletes this entity cleanly from the world and Spooner Database.",
            true,
        ));
        items.push(MenuItem::sep("---Physics & State---"));
        items.push(MenuItem::toggle(
            "Dynamic",
            p.dynamic,
            Action::SpoonerTargetToggleDynamic,
            "Toggles dynamic physics simulation on this entity.",
            true,
        ));
        items.push(MenuItem::toggle(
            "Frozen In Place",
            p.frozen,
            Action::SpoonerTargetToggleFrozen,
            "Freezes or unfreezes entity position and rotation in mid-air.",
            true,
        ));
        items.push(MenuItem::slider(
            "Health",
            format!("{:.0} / {:.0}", p.health, p.max_health.max(1.0)),
            Action::SpoonerTargetAdjustHealth,
            "Adjusts live entity health (+/- 50 HP).",
            true,
        ));
        items.push(MenuItem::toggle(
            "Invincible",
            p.invincible,
            Action::SpoonerTargetToggleInvincible,
            "Makes this entity indestructible against bullets, crashes & explosions.",
            true,
        ));
        items.push(MenuItem::toggle(
            "Fireproof",
            p.fireproof,
            Action::SpoonerTargetToggleFireproof,
            "Protects this entity from fire damage.",
            true,
        ));
        items.push(MenuItem::toggle(
            "Is On Fire",
            p.on_fire,
            Action::SpoonerTargetToggleOnFire,
            "Ignites or extinguishes fire on this entity.",
            true,
        ));
        items.push(MenuItem::toggle(
            "Visible",
            p.visible,
            Action::SpoonerTargetToggleVisible,
            "Toggles render visibility for this entity.",
            true,
        ));
        items.push(MenuItem::slider(
            "Opacity",
            format!("{}", p.opacity),
            Action::SpoonerTargetAdjustOpacity,
            "Adjusts entity opacity (0 Invisible - 255 Solid).",
            true,
        ));
        items.push(MenuItem::toggle(
            "Collision",
            p.collision,
            Action::SpoonerTargetToggleCollision,
            "Enables or disables real physics collision on this entity.",
            true,
        ));
        items.push(MenuItem::toggle(
            "Gravity",
            p.gravity,
            Action::SpoonerTargetToggleGravity,
            "Enables or disables gravity on this entity.",
            true,
        ));
        items.push(MenuItem::slider(
            "Scale",
            format!("{:.2}x", p.scale.max(0.05)),
            Action::SpoonerTargetAdjustScale,
            "Adjusts 3D entity scale (0.25x - 4.00x).",
            true,
        ));
        items.push(MenuItem::sep("---Movement & Attach---"));
        items.push(MenuItem::option(
            "Go To Entity",
            Action::SpoonerTargetGoTo,
            "Teleports your player cleanly beside this entity.",
            true,
        ));
        items.push(MenuItem::option(
            "Bring To Camera",
            Action::SpoonerTargetBringToCam,
            "Moves this entity straight in front of the Spooner Camera.",
            true,
        ));
        items.push(MenuItem::slider(
            "Attach To...",
            SPOONER_ATTACH_TARGETS[att_tgt].into(),
            Action::SpoonerTargetAttachTo,
            "Left/Right cycles Player, Vehicle, or Prev Entity; Enter attaches cleanly!",
            true,
        ));
        if p.kind == 1 {
            items.push(MenuItem::sep("---Vehicle Quick-Edit---"));
            items.push(MenuItem::slider(
                "Primary Paint",
                format_classic_paint_name(self.spooner_target_veh_primary),
                Action::SpoonerTargetVehPrimaryPaint,
                "Cycles primary paint color (Left/Right or Enter applies live!).",
                true,
            ));
            items.push(MenuItem::slider(
                "Secondary Paint",
                format_classic_paint_name(self.spooner_target_veh_secondary),
                Action::SpoonerTargetVehSecondaryPaint,
                "Cycles secondary paint color (Left/Right or Enter applies live!).",
                true,
            ));
            items.push(MenuItem::option(
                "Repair Vehicle",
                Action::SpoonerTargetVehAction(0),
                "Repairs body & engine damage on this vehicle immediately!",
                true,
            ));
            items.push(MenuItem::option(
                "Max Upgrade Vehicle",
                Action::SpoonerTargetVehAction(1),
                "Applies max tuning, turbo, nitro & repairs on this vehicle!",
                true,
            ));
            items.push(MenuItem::option(
                "Max Performance Only",
                Action::SpoonerTargetVehAction(2),
                "Maxes performance parts on this vehicle while keeping exterior stock!",
                true,
            ));
            items.push(MenuItem::option(
                "Flip Upright",
                Action::SpoonerTargetVehAction(3),
                "Flips this vehicle upright cleanly onto its wheels.",
                true,
            ));
            items.push(MenuItem::option(
                "Toggle Door Lock",
                Action::SpoonerTargetVehAction(4),
                "Locks or unlocks doors on this vehicle.",
                true,
            ));
            items.push(MenuItem::option(
                "Toggle Engine",
                Action::SpoonerTargetVehAction(5),
                "Turns this vehicle's engine ON or OFF.",
                true,
            ));
            items.push(MenuItem::option(
                "Warp Into Driver Seat",
                Action::SpoonerTargetVehAction(6),
                "Warps your player into this vehicle's driver seat.",
                true,
            ));
            items.push(MenuItem::option(
                "Wash & Clean Vehicle",
                Action::SpoonerTargetVehAction(7),
                "Washes dirt and mud cleanly off this vehicle.",
                true,
            ));
        } else if p.kind == 2 {
            let rel_lbl = SPOONER_PED_RELATIONSHIPS
                [(self.spooner_target_ped_rel_idx as usize) % SPOONER_PED_RELATIONSHIPS.len()];
            let wep_lbl = SPOONER_PED_WEAPONS
                [self.spooner_target_ped_wep_idx % SPOONER_PED_WEAPONS.len()]
            .0;
            items.push(MenuItem::sep("---Ped Options---"));
            items.push(MenuItem::slider(
                "Relationship",
                rel_lbl.into(),
                Action::SpoonerTargetPedRelationship,
                "Sets ped allegiance: Neutral, Friendly, Hostile, or Bodyguard.",
                true,
            ));
            items.push(MenuItem::slider(
                "Weapon",
                wep_lbl.into(),
                Action::SpoonerTargetPedGiveWeapon,
                "Selects weapon (Unarmed disarms); Left/Right or Enter applies live!",
                true,
            ));
            items.push(MenuItem::option(
                "Play Scenario",
                Action::SpoonerTargetPedScenario,
                "Starts a realistic ambient scenario on this ped.",
                true,
            ));
            items.push(MenuItem::option(
                "Play Animation",
                Action::SpoonerTargetPedPlayAnim,
                "Plays a waving/idle animation on this ped.",
                true,
            ));
            items.push(MenuItem::option(
                "Clear Tasks / Stop Anim",
                Action::SpoonerTargetPedClearTasks,
                "Clears active animations and AI tasks so this ped returns to idle.",
                true,
            ));
            items.push(MenuItem::toggle(
                "Stand Still / Ignore Everything",
                p.stand_still,
                Action::SpoonerTargetPedStandStill,
                "Freezes ped AI reactions so it stands calmly in place.",
                true,
            ));
        }
        items
    }
}
