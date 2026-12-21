//! `weapons` menu builders (modular `src/menu/weapons.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_weapons_items(&self, sub: SubmenuId, proxy: bool, _has_trainer: bool) -> Option<Vec<MenuItem>> {
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::WeaponOptions => {
                items.push(MenuItem::submenu(
                    "Weapon Locker",
                    SubmenuId::WeaponBrowser,
                    "Browse, search & filter all live firearms by category and equip in 1 click!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Ammo & Loadout",
                    SubmenuId::WeaponLoadouts,
                    "Themed loadout presets, custom JSON saved loadouts & quick refill!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Attachments & Wear ({})", self.live_attachments.len()),
                    SubmenuId::WeaponAttachments,
                    "Scopes, suppressors, flashlight, ammo variants & weapon cleaning/wear!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Combat Mods",
                    SubmenuId::WeaponCombatMod,
                    "Explosive/Fire ammo, Delete & Teleport guns, Aimbot, Gore & weapon rules!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "NPC Weapons",
                    SubmenuId::NpcWeaponAssign,
                    "Assign any live weapon to nearby NPCs or disarm hostiles safely!",
                    true,
                ));
                items.push(MenuItem::sep("---Core Weapon Cheats---"));
                items.push(MenuItem::option(
                    "Balanced Loadout",
                    Action::GiveTacticalLoadout,
                    "Grants & equips 12 balanced weapons across Pistols, SMGs, Rifles & Heavy!",
                    true,
                ).with_preview_spec(PreviewSpec {
                    kind: PreviewKind::Weapon,
                    title: "Balanced Tactical Loadout".into(),
                    subtitle: "12 Multi-Class Firearms + Max Reserve Ammo".into(),
                    badge: "LOADOUT".into(),
                    exact_slug: "balanced_loadout".into(),
                    hash_hex: String::new(),
                    category_slug: "rifles".into(),
                }));
                items.push(MenuItem::option("Refill All Ammo", Action::RefillAllAmmo, "Tops up active clip & carried reserve ammo across your arsenal!", true));
                items.push(MenuItem::toggle("Infinite Ammo", self.wep_inf_ammo, Action::ToggleInfAmmo, "Unlimited reserve ammo on active & carried weapons!", true));
                items.push(MenuItem::toggle("No Reload", self.wep_no_reload, Action::ToggleNoReload, "Never reload: keeps your active magazine full (cleanly restores OFF)!", true));
                items.push(MenuItem::toggle(
                    "No Recoil",
                    self.wep_no_recoil_perfect_acc,
                    Action::ToggleNoRecoilPerfectAcc,
                    "Zeroes weapon recoil & shot spread (restores normal 1.0x when OFF)!",
                    true,
                ));
                items.push(MenuItem::toggle("Rapid Fire", self.wep_engine_rapid_fire, Action::ToggleEngineRapidFire, "Live weapon fire-rate scaling (restores original fire rates cleanly)!", true));
                items.push(MenuItem::toggle("One-Hit Kill", self.wep_one_hit, Action::ToggleOneHitKill, "1000x player weapon damage multiplier (restores slider when OFF)!", true));
                items.push(MenuItem::slider("Damage Multiplier", format!("{:.1}x", self.wep_damage_mult), Action::AdjustWeaponDamage, "Scale player weapon damage output (1.0x - 10.0x)!", true));
                items.push(MenuItem::toggle(
                    "Weapons in Interiors",
                    self.wep_anywhere,
                    Action::ToggleWeaponsAnywhere,
                    "Unlocks weapon wheel, aiming & firing inside clubs, safehouses & interiors!",
                    true,
                ));
            }

            SubmenuId::WeaponBrowser => {
                let scan_w_lbl = if self.live_weapons.is_empty() {
                    "Scan Live Weapon Catalog".into()
                } else {
                    format!("Rescan Live Weapons ({} Found)", self.live_weapons.len())
                };
                if let Some(folder_idx) = self.weapon_browser_folder {
                    let folder_name = WEAPON_BROWSER_FOLDERS
                        .get(folder_idx as usize)
                        .copied()
                        .unwrap_or("All Player Weapons");
                    let wsearch_lbl = if self.weapon_search.is_empty() {
                        format!("Search in {folder_name}...")
                    } else {
                        format!("Search: \"{}\"", self.weapon_search)
                    };
                    items.push(MenuItem::option(
                        &wsearch_lbl,
                        Action::OpenTextPrompt(TextPromptKind::WeaponSearch),
                        "Filter weapons in this folder by name or model.",
                        true,
                    ));
                    if !self.weapon_search.is_empty() {
                        items.push(MenuItem::option("Clear Weapon Search", Action::ClearWeaponSearch, "Show all weapons in this folder.", true));
                    }
                    let needle = self.weapon_search.trim().to_ascii_lowercase();
                    let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);
                    let matched: Vec<usize> = self
                        .live_weapons
                        .iter()
                        .enumerate()
                        .filter(|(_, w)| {
                            let wf = crate::names::classify_weapon_folder(&w.category, &w.name);
                            let in_folder = match folder_name {
                                "All Player Weapons" => wf != "Vehicle & Special",
                                other => wf == other,
                            };
                            if !in_folder {
                                return false;
                            }
                            needle.is_empty()
                                || w.name.to_ascii_lowercase().contains(&needle)
                                || (!w.model_name.is_empty()
                                    && w.model_name.to_ascii_lowercase().contains(&needle))
                                || (!hex_needle.is_empty()
                                    && format!("{:08x}", w.hash32).contains(hex_needle))
                        })
                        .map(|(i, _)| i)
                        .collect();
                    items.push(MenuItem::sep(&format!("---{folder_name} ({})---", matched.len())));
                    for idx in matched {
                        let w = &self.live_weapons[idx];
                        let w_slug = weapon_category_slug(&w.category);
                        let desc = if self.cfg.developer_mode {
                            if w.model_name.is_empty() {
                                format!("{} · 0x{:08X}", w.category, w.hash32)
                            } else {
                                format!("{} · {} (0x{:08X})", w.category, w.model_name, w.hash32)
                            }
                        } else if w.model_name.is_empty() {
                            format!("{} · Equip with full reserve ammo", w.category)
                        } else {
                            format!("{} · {}", w.category, w.model_name)
                        };
                        let row_label = truncate_menu_label(&w.name, 36);
                        items.push(MenuItem::option(
                            &row_label,
                            Action::GiveLiveWeapon(idx),
                            &desc,
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Weapon,
                            title: w.name.clone(),
                            subtitle: if self.cfg.developer_mode {
                                format!("{}  •  0x{:08X}", w.category, w.hash32)
                            } else {
                                w.category.clone()
                            },
                            badge: w_slug.to_ascii_uppercase(),
                            exact_slug: slugify(&w.name),
                            hash_hex: format!("{:08x}", w.hash32),
                            category_slug: w_slug.into(),
                        }));
                    }
                    if items.len() <= 3 {
                        items.push(MenuItem::tag("No Weapons Found", "0 Found".into(), "Clear search or press Back to pick another weapon folder.", true));
                    }
                } else {
                    let wsearch_lbl = if self.weapon_search.is_empty() {
                        "Search All Weapons...".into()
                    } else {
                        format!("Search: \"{}\"", self.weapon_search)
                    };
                    items.push(MenuItem::option(&wsearch_lbl, Action::OpenTextPrompt(TextPromptKind::WeaponSearch), "Search all weapons by name or model.", true));
                    if !self.weapon_search.is_empty() {
                        items.push(MenuItem::option("Clear Weapon Search", Action::ClearWeaponSearch, "Return to weapon category folders.", true));
                    }
                    items.push(MenuItem::option(&scan_w_lbl, Action::ScanLiveWeapons, "Scans available weapons from live gameplay memory.", true));
                    items.push(MenuItem::option("Assign Selected -> Nearest NPC", Action::AssignSelectedWeaponNearestNpc, "Quick-equips your selected NPC weapon onto the nearest human NPC!", true));

                    let show_flat = !self.weapon_search.is_empty() || self.wep_category_idx != 0;
                    if !self.live_weapons.is_empty() && !show_flat {
                        items.push(MenuItem::sep("---Weapon Folders---"));
                        for (fidx, &fname) in WEAPON_BROWSER_FOLDERS.iter().enumerate() {
                            let cnt = self
                                .live_weapons
                                .iter()
                                .filter(|w| {
                                    let wf = crate::names::classify_weapon_folder(&w.category, &w.name);
                                    match fname {
                                        "All Player Weapons" => wf != "Vehicle & Special",
                                        other => wf == other,
                                    }
                                })
                                .count();
                            if cnt == 0 {
                                continue;
                            }
                            let desc = if fname == "Vehicle & Special" {
                                "Vehicle turrets and non-player attack hashes."
                            } else {
                                "Open this weapon folder (press Back to return)."
                            };
                            items.push(
                                MenuItem::option(
                                    fname,
                                    Action::OpenWeaponBrowserFolder(fidx as u8),
                                    desc,
                                    true,
                                )
                                .with_tag(format!("{cnt} >")),
                            );
                        }
                    } else if !self.live_weapons.is_empty() {
                        let shown = self.filtered_wep_indices.len();
                        let header = if shown == self.live_weapons.len() {
                            format!("---All Discovered Weapons ({shown})---")
                        } else {
                            format!("---Matching Weapons ({shown} / {})---", self.live_weapons.len())
                        };
                        items.push(MenuItem::sep(&header));
                        for &idx in &self.filtered_wep_indices {
                            let w = &self.live_weapons[idx];
                            let w_slug = weapon_category_slug(&w.category);
                            let desc = if self.cfg.developer_mode {
                                if w.model_name.is_empty() {
                                    format!("{} · 0x{:08X}", w.category, w.hash32)
                                } else {
                                    format!("{} · {} (0x{:08X})", w.category, w.model_name, w.hash32)
                                }
                            } else if w.model_name.is_empty() {
                                format!("{} · Equip with full reserve ammo", w.category)
                            } else {
                                format!("{} · {}", w.category, w.model_name)
                            };
                            let row_label = truncate_menu_label(&w.name, 36);
                            items.push(MenuItem::option(
                                &row_label,
                                Action::GiveLiveWeapon(idx),
                                &desc,
                                true,
                            ).with_preview_spec(PreviewSpec {
                                kind: PreviewKind::Weapon,
                                title: w.name.clone(),
                                subtitle: if self.cfg.developer_mode {
                                    format!("{}  •  0x{:08X}", w.category, w.hash32)
                                } else {
                                    w.category.clone()
                                },
                                badge: w_slug.to_ascii_uppercase(),
                                exact_slug: slugify(&w.name),
                                hash_hex: format!("{:08x}", w.hash32),
                                category_slug: w_slug.into(),
                            }));
                        }
                        if shown == 0 {
                            items.push(MenuItem::tag("No Weapons Match Filter", "0 Found".into(), "Clear Weapon Search above to browse weapon folders.", true));
                        }
                    }
                }
            }

            SubmenuId::WeaponCombatMod => {
                items.push(MenuItem::sep("---Special Ammo & Utility Guns---"));
                items.push(MenuItem::toggle("Explosive Ammo", self.wep_explosive, Action::ToggleExplosiveBullets, "Spawns a live explosion at your shot impact point when firing!", true));
                items.push(MenuItem::toggle("Fire Ammo", self.wep_fire, Action::ToggleFireAmmo, "Ignites a live fire patch at your shot impact point when firing!", true));
                items.push(MenuItem::toggle("Teleport Gun", self.fun_gun_mode == 1, Action::ToggleTeleportGun, "Shoot any surface to warp directly to your aim impact point!", true));
                items.push(MenuItem::toggle("Delete Gun", self.fun_gun_mode == 3, Action::ToggleDeleteGun, "Shoot any vehicle, NPC, or prop to delete it cleanly!", true));
                items.push(MenuItem::slider("Rapid Fire Speed", format!("{:.1}x", self.wep_engine_rapid_fire_mult), Action::AdjustEngineRapidFireMult, "Fire-rate speedup for Rapid Fire (1.5x - 10.0x)!", true));
                items.push(MenuItem::toggle("Fast Reloads", self.wep_fast_reload, Action::ToggleFastReloadFlag, "Removes sluggish reload speed penalties cleanly!", true));
                if !proxy {
                    items.push(MenuItem::toggle("Rapid-Fire Trigger", self.rapid_fire, Action::ToggleRapidFire, "Pulses RT automatically while firing!", true));
                    items.push(MenuItem::slider("Rapid-Fire Rate", format!("{} Hz", self.rapid_fire_hz), Action::AdjustRapidFireHz, "Trigger pulse rate (4 - 25 Hz)!", true));
                }
                items.push(MenuItem::sep("---Aim, Rules & Gore---"));
                items.push(MenuItem::toggle("Soft-Lock Aimbot", self.wep_aimbot, Action::ToggleAimbot, "Head-bone crosshair lock while aiming (3P & 1P, alive targets only)!", true));
                items.push(MenuItem::toggle("Tranquilizer Rounds", self.wep_tranq_rounds, Action::ToggleTranqRounds, "Non-lethal rounds knock down & surrender aimed NPCs without killing!", true));
                items.push(MenuItem::toggle("Hurt Protected NPCs", self.hurt_protected_npcs, Action::ToggleHurtProtectedNpcs, "Clears damage immunity on story/club NPCs (keeps your bodyguards safe)!", true));
                items.push(MenuItem::toggle(
                    "Prevent Shop & Safehouse Lockdown",
                    self.cfg.prevent_shop_lockdown,
                    Action::TogglePreventShopLockdown,
                    "Suppresses clerk panic & shocking events so shops and safehouses stay open!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "All-Weapons Drive-By",
                    self.all_weapons_driveby,
                    Action::ToggleAllWeaponsDriveby,
                    "Allows firing rifles, shotguns & heavy weapons from inside vehicles!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Hide Long Arms on Back",
                    self.hide_back_weapons,
                    Action::ToggleHideBackWeapons,
                    "Hides slung rifles & shotguns on your back (visible instantly when drawn)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Multi-Dismemberment",
                    self.multi_dismember,
                    Action::ToggleMultiDismember,
                    "Unlocks multi-limb severing on any weapon & refreshes corpse cutoff!",
                    true,
                ));
                let dm_mode_lbl = DISMEMBER_FILTER_MODES[(self.cfg.dismember_filter_mode as usize).min(DISMEMBER_FILTER_MODES.len() - 1)];
                items.push(MenuItem::slider(
                    "Dismemberment Mode",
                    dm_mode_lbl.into(),
                    Action::CycleDismemberFilterMode,
                    "Filter gore by weapon class: All Weapons, Heavy & Shotguns, or Limbs Only!",
                    true,
                ));
                items.push(MenuItem::slider("Custom Reticle", CROSSHAIR_STYLES[self.cfg.crosshair_style].into(), Action::CycleCrosshair, "On-screen custom crosshair overlay!", true));
                items.push(MenuItem::sep("---Inventory Cleanup---"));
                items.push(MenuItem::option("Remove Current Weapon", Action::RemoveCurrentWeapon, "Removes only your currently equipped weapon cleanly!", true));
                items.push(MenuItem::option(
                    "Remove All Weapons (Incl. Purchased)",
                    Action::RemoveAllWeapons,
                    "Wipes equipped, purchased & personal trunk weapons safely (keeps phone & fists)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Remove All Weapons (Incl. Locker)",
                    Action::RemoveAllWeaponsInclLocker,
                    "Wipes carried, purchased, trunk & locker weapons safely (keeps phone & fists)!",
                    true,
                ));
            }

            SubmenuId::WeaponFunMods => {
                items.push(MenuItem::sep("---Special Physics Guns---"));
                items.push(MenuItem::submenu("Gravity Gun (Aim & Launch)", SubmenuId::GravityGun, "Aim (RMB/LT) to levitate cars, NPCs & props; Fire (LMB/RT) to launch!", true));
                items.push(MenuItem::submenu("Vehicle Launch Gun", SubmenuId::VehicleLaunchGun, "Fires live cars nose-first along your crosshair with a safe 10-car ring!", true));
                items.push(MenuItem::sep("---3D Raycast Fun Guns---"));
                items.push(MenuItem::slider(
                    "Fun Gun Mode (22 Guns)",
                    FUN_GUN_MODES[self.fun_gun_mode % FUN_GUN_MODES.len()].into(),
                    Action::CycleFunGunMode,
                    "22 Fun Guns: Teleport, Explosive, Fire, Lightning, Hydrant & Delete!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Explosion Type (69 Types)",
                    EXPLOSION_TAGS[self.explosion_tag_idx % EXPLOSION_TAGS.len()].1.into(),
                    Action::CycleExplosionTag,
                    "Choose explosion type for Explosive & Airstrike Fun Guns!",
                    true,
                ));
                items.push(MenuItem::sep("---Fire Rate, Damage & Ammo---"));
                items.push(MenuItem::toggle("Rapid Fire", self.wep_engine_rapid_fire, Action::ToggleEngineRapidFire, "Scales weapon fire rate (cleanly restores original rates when OFF)!", true));
                items.push(MenuItem::slider("Rapid Fire Multiplier", format!("{:.1}x", self.wep_engine_rapid_fire_mult), Action::AdjustEngineRapidFireMult, "Fire-rate multiplier for Rapid Fire (1.5x - 10.0x)!", true));
                items.push(MenuItem::toggle("One-Hit Kill", self.wep_one_hit, Action::ToggleOneHitKill, "1000x weapon damage multiplier (restores normal damage when OFF)!", true));
                items.push(MenuItem::option("Instant Refill Ammo", Action::InstantRefillWeaponAmmo, "Instantly tops up your active weapon clip & reserve ammo!", true));
                items.push(MenuItem::sep("---Bullet & Fire FX---"));
                items.push(MenuItem::toggle("Explosive Ammo", self.wep_explosive, Action::ToggleExplosiveBullets, "Spawns a live explosion at your shot impact point when firing!", true));
                items.push(MenuItem::toggle("Fire Ammo", self.wep_fire, Action::ToggleFireAmmo, "Ignites a live fire patch at your shot impact point when firing!", true));
                items.push(MenuItem::toggle("Explosive Melee", self.wep_explosive_melee, Action::ToggleExplosiveMelee, "Melee swings detonate an explosive shockwave ahead (player blast-proof)!", true));
                items.push(MenuItem::option("Start Fire At Crosshair (20s)", Action::StartWorldFireCrosshair, "Ignites a timed 20s fire at the exact surface under your crosshair!", true));
                items.push(MenuItem::option("Extinguish Self & Nearby Fire", Action::ExtinguishNearbyFire, "Extinguishes fire on player, vehicle & nearby peds/cars within 16m!", true));
            }

            SubmenuId::WeaponAttachments => {
                items.push(MenuItem::sep("---Maintenance, Wear & Ammo---"));
                items.push(MenuItem::toggle("No Weapon Degradation", self.wep_no_degradation, Action::ToggleNoWepDegradation, "Prevents weapon wear & keeps your firearms spotless automatically!", true));
                items.push(MenuItem::option("Clean Active Weapon (0% Wear)", Action::CleanActiveWeapon, "Zeroes active weapon degradation & clears rust, mud & soot!", true));
                items.push(MenuItem::slider("Weapon Soot Wear", format!("{}%", (self.wep_soot * 100.0).round() as u32), Action::AdjustWeaponSoot, "Live firearm soot wear level (0% - 100%)!", true));
                items.push(MenuItem::slider("Weapon Dirt / Mud Wear", format!("{}%", (self.wep_dirt * 100.0).round() as u32), Action::AdjustWeaponDirt, "Live firearm dirt & mud wear level (0% - 100%)!", true));
                items.push(MenuItem::slider("Weapon Rust Wear", format!("{}%", (self.wep_rust * 100.0).round() as u32), Action::AdjustWeaponRust, "Live firearm rust wear level (0% - 100%)!", true));
                items.push(MenuItem::toggle("Weapon Flashlight / Laser", self.wep_flashlight, Action::ToggleWeaponFlashlight, "Toggles tactical flashlight / laser attachment on active firearm!", true));
                items.push(MenuItem::option("Cycle Active Ammo Variant", Action::CycleWeaponAmmoType, "Switches weapon ammo type (Standard / Express / HP / AP)!", true));
                items.push(MenuItem::sep("---Optics & 3D Attachments---"));
                let scan_lbl = if self.live_attachments.is_empty() {
                    "Scan Live Weapon Attachments".into()
                } else {
                    format!("Rescan Live Attachments ({} Found)", self.live_attachments.len())
                };
                items.push(MenuItem::option(&scan_lbl, Action::ScanLiveAttachments, "Scans live 3D weapon scopes, suppressors, magazines & grips!", true));
                if self.last_equipped_att_hash != 0 {
                    items.push(MenuItem::option(
                        &format!("Remove Last Attachment (0x{:08X})", self.last_equipped_att_hash),
                        Action::RemoveLiveAttachment(usize::MAX),
                        "Detaches the last mounted 3D attachment from your active weapon!",
                        true,
                    ));
                }
                items.push(MenuItem::sep(&format!("---Discovered Attachments ({})---", self.live_attachments.len())));
                if self.live_attachments.is_empty() {
                    items.push(MenuItem::tag("No Attachments Scanned Yet", "Scan Above".into(), "Select 'Scan Live Weapon Attachments' while in gameplay!", true));
                } else {
                    for (idx, att) in self.live_attachments.iter().enumerate() {
                        let tag = if att.is_physical_comp { "3D" } else { "Mod" };
                        items.push(MenuItem::option(
                            &format!("{} [{} | {}]", att.name, tag, att.slot_kind),
                            Action::EquipLiveAttachment(idx),
                            &format!("Mount 0x{:08X} ({}) live on active firearm!", att.item_hash32, if att.is_physical_comp { "3D component" } else { "catalog attachment" }),
                            true,
                        ));
                    }
                }
            }

            SubmenuId::WeaponLoadouts => {
                items.push(MenuItem::sep("---Saved & Quick Loadouts---"));
                items.push(MenuItem::submenu(
                    &format!("Saved Loadouts ({})", self.saved_weapon_loadouts.len()),
                    SubmenuId::SavedWeaponLoadouts,
                    "Save, equip in 1 click & delete named loadouts in karmaStuff/Loadouts/!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Instant Refill Ammo",
                    Action::InstantRefillWeaponAmmo,
                    "Instantly refills your active weapon clip & reserve ammo!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Unlock All Weapons in Trunk / Stash",
                    Action::UnlockAllTrunkWeapons,
                    "Populates your personal vehicle trunk / weapon stash with all weapons!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Pull Trunk Weapons to Hand",
                    Action::PullTrunkWeaponsToHand,
                    "Transfers stored weapons from your vehicle trunk straight into your wheel!",
                    true,
                ));
                items.push(MenuItem::sep("---Themed Loadout Presets---"));
                const PRESET_DESCS: [&str; 6] = [
                    "Melee brawlers, compact sidearm, sawed-off shotgun & Molotov!",
                    "Tactical sidearm, SMG, carbine rifle, pump shotgun & grenades!",
                    "Heavy rifles/LMGs, sniper, auto shotgun, launchers & explosives!",
                    "Blades, compact pistol, sniper rifle, SMG & stealth throwables!",
                    "Rocket launchers, heavy ordnance, grenades, mines & shotgun!",
                    "Classic sidearm pistols/revolvers + melee blade/bat!",
                ];
                for (idx, (&name, &desc)) in trainer::WEAPON_LOADOUT_PRESET_NAMES
                    .iter()
                    .zip(PRESET_DESCS.iter())
                    .enumerate()
                {
                    items.push(MenuItem::option(
                        name,
                        Action::ApplyWeaponLoadoutPreset(idx as u8),
                        desc,
                        true,
                    ));
                }
                let saved_cnt = trainer::load_custom_weapon_loadout(&self.stuff_dir).len();
                items.push(MenuItem::sep("---Quick Slot---"));
                items.push(MenuItem::option(
                    "Save Quick Loadout",
                    Action::SaveCurrentWeaponLoadout,
                    "Saves your currently carried weapons to karmaStuff/saved_weapon_loadout.txt!",
                    true,
                ));
                items.push(MenuItem::option(
                    &format!("Equip Quick Loadout ({saved_cnt})"),
                    Action::EquipSavedWeaponLoadout,
                    "Equips your saved quick weapon loadout with full ammo!",
                    true,
                ));
            }

            SubmenuId::SavedWeaponLoadouts => {
                items.push(MenuItem::sep("---Named Weapon Loadouts (JSON)---"));
                items.push(MenuItem::option(
                    "Save Current Weapon Loadout...",
                    Action::OpenTextPrompt(TextPromptKind::SaveWeaponLoadout),
                    "Saves your currently carried weapons & ammo to karmaStuff/Loadouts/<name>.json!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Refresh Saved Loadouts",
                    Action::RefreshSavedWeaponLoadouts,
                    "Rescans karmaStuff/Loadouts/*.json live without restarting!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Delete Mode (Select To Remove)",
                    self.saved_loadout_delete_mode,
                    Action::ToggleSavedLoadoutDeleteMode,
                    "ON: selecting a saved loadout prompts 2-step confirmation to delete its JSON file!",
                    true,
                ));
                items.push(MenuItem::sep(&format!(
                    "---Saved Weapon Loadouts ({})---",
                    self.saved_weapon_loadouts.len()
                )));
                if self.saved_weapon_loadouts.is_empty() {
                    items.push(MenuItem::tag(
                        "No Saved Weapon Loadouts Yet",
                        "0 Saved".into(),
                        "Equip your favourite weapons, then click 'Save Current Weapon Loadout...' above!",
                        true,
                    ));
                } else {
                    for (idx, name) in self.saved_weapon_loadouts.iter().enumerate() {
                        if self.saved_loadout_delete_mode {
                            items.push(
                                MenuItem::option(
                                    &format!("Delete: {name}"),
                                    Action::DeleteSavedWeaponLoadout(idx),
                                    "Press Enter twice (2-step confirm) to delete this saved weapon loadout JSON!",
                                    true,
                                )
                                .with_tag("[DELETE]"),
                            );
                        } else {
                            items.push(MenuItem::option(
                                name,
                                Action::EquipSavedJsonLoadout(idx),
                                "Equips this saved weapon loadout & ammo from karmaStuff/Loadouts/ in 1 click!",
                                true,
                            ));
                        }
                    }
                }
            }
            SubmenuId::NpcWeaponAssign => {
                const NPC_RADII: [f32; 4] = [15.0, 30.0, 45.0, 80.0];
                let (wep_hash, wep_name) = self.selected_ped_weapon();
                let rad = NPC_RADII[self.npc_weapon_radius_idx % NPC_RADII.len()];
                let w4 = hook::wave4_status();
                items.push(MenuItem::sep("---World NPC Weapon Assignment---"));
                items.push(MenuItem::slider(
                    "Selected NPC Weapon",
                    wep_name.clone(),
                    Action::CyclePedWeapon,
                    &if self.cfg.developer_mode {
                        format!("Selected weapon (0x{wep_hash:08X}) — cycles all scanned firearms & melee!")
                    } else {
                        "Choose the firearm or melee weapon to hand to NPCs.".to_owned()
                    },
                    true,
                ));
                items.push(MenuItem::slider(
                    "Target Search Radius",
                    format!("{rad:.0} m"),
                    Action::CycleNpcWeaponRadius,
                    "Radius used when arming or disarming nearby world NPCs (15m / 30m / 45m / 80m)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Assign Selected Weapon -> Nearest NPC",
                    Action::AssignSelectedWeaponNearestNpc,
                    "Equips the selected weapon in the nearest alive human NPC's hand (skips animals)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Arm Nearby NPCs (Selected Weapon)",
                    Action::AssignSelectedWeaponNearbyNpcs,
                    "Equips up to 16 alive human NPCs inside Target Radius with the selected weapon!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Disarm Nearest NPC",
                    Action::DisarmNearestNpc,
                    "Removes all weapons from the nearest alive human NPC.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Disarm Nearby NPCs",
                    Action::DisarmNearbyNpcs,
                    "Removes all weapons from up to 16 alive human NPCs inside Target Radius!",
                    true,
                ));
                items.push(MenuItem::sep("---Safety & Telemetry---"));
                items.push(MenuItem::tag(
                    "NPCs Armed / Disarmed",
                    format!("+{} / -{}", w4.npc_weapons_assigned, w4.npc_weapons_disarmed),
                    "Verified human/MetaPed + live-inventory + !is_ped_dead guarded operations this session",
                    true,
                ));
                items.push(MenuItem::option(
                    "Rescan Live Weapons Catalog",
                    Action::ScanLiveWeapons,
                    "Refreshes all live weapons available in Selected NPC Weapon slider above",
                    true,
                ));
            }

            SubmenuId::GravityGun => {
                let st = hook::wave2_status();
                let held_lbl = match st.grav_held_kind {
                    1 => "Holding Vehicle",
                    2 => "Holding NPC",
                    3 => "Holding Prop",
                    _ => "Idle",
                };
                items.push(MenuItem::sep("---Gravity Gun Controls---"));
                items.push(MenuItem::toggle(
                    "Gravity Gun (RMB/LT Hold, LMB/RT Fire)",
                    self.gravity_gun_mode,
                    Action::ToggleGravityGun,
                    "Aim to smoothly levitate vehicles, NPCs & props; press Fire to blast forward!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Hold Distance",
                    format!("{:.1} m", self.gravity_gun_dist),
                    Action::AdjustGravityGunDist,
                    "Distance in front of the camera where levitated targets hover (4.0 - 25.0 m)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Launch Force",
                    format!("{:.0} m/s", self.gravity_gun_force),
                    Action::AdjustGravityGunForce,
                    "Forward launch velocity when firing a held entity (25 - 150 m/s)",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Include Props / Objects",
                    self.gravity_gun_include_props,
                    Action::ToggleGravityGunProps,
                    "Allow Gravity Gun to grab dynamic world props in addition to vehicles & NPCs",
                    true,
                ));
                items.push(MenuItem::sep("---Live Status---"));
                items.push(MenuItem::tag(
                    "Gravity Gun State",
                    held_lbl.into(),
                    "Shows whether a vehicle, NPC, or prop is currently levitated",
                    true,
                ));
            }

            SubmenuId::VehicleLaunchGun => {
                let st = hook::wave2_status();
                items.push(MenuItem::sep("---Vehicle Launch Gun---"));
                items.push(MenuItem::toggle(
                    "Vehicle Launch Gun (LMB / RT)",
                    self.car_launch_gun_mode,
                    Action::ToggleCarLaunchGun,
                    "Fires live vehicles nose-first 6.5m ahead along your aim ray (~300ms cooldown)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Launch Speed",
                    format!("{:.0} m/s", self.car_launch_speed),
                    Action::AdjustCarLaunchSpeed,
                    "Initial forward muzzle velocity of launched vehicles (40 - 150 m/s)",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Randomize Vehicle Model",
                    self.car_launch_random,
                    Action::ToggleCarLaunchRandom,
                    "ON: launches random scanned road cars; OFF: launches your last selected vehicle",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Launched Vehicles",
                    Action::ClearLaunchedVehicles,
                    "Destroys all active vehicles launched by the Vehicle Launch Gun.",
                    true,
                ));
                items.push(MenuItem::sep("---Launcher Status---"));
                items.push(MenuItem::tag(
                    "Active Launched Cars",
                    format!("{} / 10", st.launched_veh_count),
                    "Auto-cleans oldest cars after 10 launches for zero memory bloat.",
                    true,
                ));
            }

            _ => return None,
        }
        Some(items)
    }
}
