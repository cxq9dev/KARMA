//! `vehicle` menu builders (modular `src/menu/vehicle.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_vehicle_items(&self, sub: SubmenuId, proxy: bool, _has_trainer: bool) -> Option<Vec<MenuItem>> {
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::VehicleOptions => {
                items.push(MenuItem::submenu(
                    "Spawner",
                    SubmenuId::VehicleSpawner,
                    "Browse & spawn any live vehicle with search, categories & ghost preview!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Customs",
                    SubmenuId::VehicleCustoms,
                    "Paint, RGB, neon, plate, tint, suspension, doors, extras & wheel tuning!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Apex Parts",
                    SubmenuId::VehicleLscMods,
                    "Auto-scans spoilers, bumpers, exhausts, engines, liveries & 1-click Max Out!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Saved Vehicles",
                    SubmenuId::SavedVehicles,
                    "Save & spawn custom tuned rides from karmaStuff/Vehicles/*.json!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Handling",
                    SubmenuId::VehiclePhysics,
                    "Engine power, top speed, stance, drift, grip, nitro, auto-repair & visuals!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Driving Aids",
                    SubmenuId::VehicleDrivingAi,
                    "Auto-Drive waypoint/cruise, manual gearbox, cam auto-center & speedometer!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Ownership & Fuel",
                    SubmenuId::VehicleOwnership,
                    "Register/claim car, keyless unlock, strip trackers, fuel & RV interior!",
                    true,
                ));
                items.push(MenuItem::sep("---Quick Actions---"));
                items.push(MenuItem::option("Fix & Clean", Action::VehicleRepair, "Instantly repairs body & engine damage and washes all dirt off!", true));
                items.push(MenuItem::option("Flip Upright", Action::FlipVehicleUpright, "Levels your vehicle upright and settles tires cleanly onto the road!", true));
                items.push(MenuItem::option(
                    "Register / Claim Current Car",
                    Action::ClaimCurrentVehiclePersonal,
                    "Registers current vehicle as your personal car & strips alarms/trackers!",
                    true,
                ));
                items.push(MenuItem::toggle("God Mode", self.veh_invincible, Action::ToggleVehInvincible, "Makes your vehicle indestructible with continuous auto-repair!", true));
                items.push(MenuItem::toggle("Infinite Fuel", self.veh_inf_fuel, Action::ToggleVehInfFuel, "Locks vehicle fuel tank at 100% (restores normal fuel burn when OFF)!", true));
                items.push(MenuItem::toggle("Seatbelt", self.player_seatbelt, Action::ToggleSeatbelt, "Keeps you seated in cars & bikes during crashes (anti-eject + anti-knockoff)!", true));
                items.push(MenuItem::option("Delete Vehicle", Action::DeleteCurrentVehicle, "Safely exits & removes your current or last spawned vehicle!", true));
            }

            SubmenuId::VehiclePhysics => {
                items.push(MenuItem::sep("---Speed, Handling & Grip---"));
                items.push(MenuItem::slider("Engine Power", format!("{:.2}x", self.veh_power_mult), Action::AdjustVehPowerMult, "Live acceleration & top-speed thrust multiplier while driving (0.5x - 10.0x)!", true));
                let mass_lbl = if self.veh_mass_mult <= 1.05 {
                    "Off (1x)".to_owned()
                } else {
                    format!("{:.0}x", self.veh_mass_mult.round())
                };
                items.push(MenuItem::slider("Heavy Vehicle / Increased Mass", mass_lbl, Action::AdjustVehMassMult, "Scales your vehicle's physics mass for heavy plowing (Off 1x .. 10x).", true));
                items.push(MenuItem::slider("Max Speed", format!("{:.0} m/s", self.veh_max_speed), Action::AdjustVehMaxSpeed, "Top-speed ceiling override (20 - 220 m/s, ~492 MPH max)!", true));
                items.push(MenuItem::slider("Stance / Slam", format!("{:+.2} m", self.veh_slam_z), Action::AdjustVehSlamZ, "Lower or raise ride height suspension stance (-0.35m Slam to +0.35m Lift)!", true));
                items.push(MenuItem::toggle("Bulletproof Tires", self.veh_bulletproof_tires, Action::ToggleVehBulletproofTires, "Prevents tires from bursting from gunfire or spike strips!", true));
                items.push(MenuItem::toggle("Drift Tires", self.veh_drift_mode, Action::ToggleVehDriftMode, "Reduces tire traction for effortless smooth powerslides!", true));
                items.push(MenuItem::slider("Tire Grip", format!("{:.2}x", self.veh_grip_mult), Action::AdjustVehGripMult, "Scales cornering grip (0.25x Ice Drift - 2.50x Race Slicks)!", true));
                items.push(MenuItem::toggle("Infinite Nitro", self.veh_infinite_nitro, Action::ToggleVehInfiniteNitro, "Continuously refills your vehicle's native Nitrous bottle to 100% when using Nitro!", true));
                items.push(MenuItem::toggle("Hydraulics", self.jump_around, Action::ToggleJumpAround, "Hydraulic lowrider bounce on your current vehicle!", true));
                items.push(MenuItem::sep("---State & Visuals---"));
                items.push(MenuItem::toggle("Auto-Repair", self.veh_auto_repair, Action::ToggleVehAutoRepair, "Continuously repairs your current vehicle while driving!", true));
                items.push(MenuItem::toggle("Auto-Flip", self.veh_auto_flip, Action::ToggleVehAutoFlip, "Automatically flips your car upright if it rolls upside-down!", true));
                items.push(MenuItem::toggle("Invisible Vehicle", self.veh_invisible, Action::ToggleVehInvisible, "Makes your current vehicle invisible (restores cleanly when OFF)!", true));
                items.push(MenuItem::toggle("Freeze Vehicle", self.veh_frozen, Action::ToggleVehFrozen, "Freezes or unfreezes your vehicle in place immediately!", true));
                items.push(MenuItem::toggle("Rainbow Paint", self.veh_rainbow, Action::ToggleVehRainbow, "Smooth live rainbow paint cycle on your current vehicle!", true));
                items.push(MenuItem::toggle("Rainbow Neon", self.veh_rainbow_neon, Action::ToggleVehRainbowNeon, "Smooth live rainbow underglow cycle across all 4 neon tubes!", true));
            }

            SubmenuId::VehicleDrivingAi => {
                items.push(MenuItem::sep("---Auto-Drive---"));
                let ap_lbl = Self::autopilot_status_label(hook::autopilot_status());
                items.push(MenuItem::tag(
                    "Auto-Drive Status",
                    ap_lbl.into(),
                    "Live AI Auto-Drive status (Driving, Cruising, Arrived, or Idle)!",
                    true,
                ));
                items.push(MenuItem::option("Drive to Waypoint", Action::AutoPilotDriveToWaypoint, "Drives your car automatically to your active map waypoint!", true));
                items.push(MenuItem::option("Scenic Cruise", Action::AutoPilotDriveWander, "Hands-free scenic AI cruising around the city!", true));
                items.push(MenuItem::option("Stop Auto-Drive", Action::AutoPilotStop, "Cancels active AI Auto-Drive immediately!", true));
                items.push(MenuItem::slider("Auto-Drive Speed", format!("{:.0} m/s", self.autopilot_speed), Action::AdjustAutoPilotSpeed, "Target Auto-Drive cruise speed (12 - 85 m/s)!", true));
                items.push(MenuItem::slider("Driving Style", AUTOPILOT_STYLES[(self.autopilot_style as usize) % AUTOPILOT_STYLES.len()].into(), Action::CycleAutoPilotStyle, "Driving behavior: Normal / Careful / Rush / Ignore Red Lights!", true));
                if !proxy {
                    items.push(MenuItem::toggle("Cruise Hold (RT)", self.auto_drive, Action::ToggleAutoDrive, "Holds Right Trigger smoothly for highway cruising!", true));
                }
                items.push(MenuItem::sep("---Manual Gearbox---"));
                items.push(MenuItem::toggle(
                    "Manual Gearbox",
                    self.veh_manual_transmission,
                    Action::ToggleVehManualTransmission,
                    "Manual gear hold! Shift Up: ] / PgUp | Shift Down: [ / PgDn (0 = R)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Controller Hold LB+RB Toggle",
                    self.manual_trans_pad_toggle,
                    Action::ToggleManualTransPadToggle,
                    "Hold LB+RB 1s in car to toggle Manual Shift (LB/RB) vs Auto/Weapons!",
                    true,
                ));
                let gear_lbl = match hook::live_vehicle_gear() {
                    Some(g) => {
                        let prefix = if self.veh_manual_transmission { "M" } else { "" };
                        let g_txt = if g <= 0 {
                            format!("{prefix}R")
                        } else {
                            format!("{prefix}{g}")
                        };
                        match (hook::live_vehicle_max_gear(), hook::live_vehicle_rpm()) {
                            (Some(mx), Some(rpm)) if mx > 0 => {
                                format!("{g_txt} / {mx} ({:.0}% RPM)", (rpm * 100.0).clamp(0.0, 100.0))
                            }
                            (Some(mx), _) if mx > 0 => format!("{g_txt} / {mx}"),
                            _ => g_txt,
                        }
                    }
                    None => {
                        if self.veh_manual_transmission {
                            "Manual (Enter Car)".to_owned()
                        } else {
                            "Auto (Enter Car)".to_owned()
                        }
                    }
                };
                items.push(MenuItem::tag(
                    "Current Gear",
                    gear_lbl,
                    "Live vehicle gear & RPM readout (0 = R, 1..N; M = Manual mode)!",
                    true,
                ));
                items.push(MenuItem::option("Shift Up (] / PgUp)", Action::ManualShiftGear(1), "Shifts up one gear cleanly (works with Manual Gearbox ON)!", true));
                items.push(MenuItem::option("Shift Down ([ / PgDn)", Action::ManualShiftGear(-1), "Shifts down one gear toward Reverse (R) cleanly!", true));
                items.push(MenuItem::sep("---Camera & Speedometer---"));
                items.push(MenuItem::toggle(
                    "No Cam Auto-Center",
                    self.disable_veh_cam_autocenter,
                    Action::ToggleDisableVehCamAutoCenter,
                    "Stops driving camera auto-recenter in cars, boats & aircraft!",
                    true,
                ));
                items.push(MenuItem::toggle("Speedometer HUD", self.cfg.display_speedo, Action::ToggleDisplaySpeedo, "Bottom-right MPH / KM/H speedometer gauge!", true));
                items.push(MenuItem::slider(
                    "Speedometer Unit",
                    if self.cfg.speedo_kph { "KM/H" } else { "MPH" }.into(),
                    Action::ToggleSpeedoKph,
                    "Switch digital speedometer between MPH and KM/H!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Speedo In-Car Only",
                    self.cfg.speedo_in_vehicle_only,
                    Action::ToggleSpeedoInVehicleOnly,
                    "Hides speedometer on foot and shows it automatically inside vehicles!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Show Speedometer in 1P Driving",
                    self.cfg.speedo_in_fp,
                    Action::ToggleSpeedoInFp,
                    "Automatically shows the digital speedometer while driving in First-Person!",
                    true,
                ));
            }

            SubmenuId::VehicleOwnership => {
                items.push(MenuItem::sep("---Access & Keyless Unlock---"));
                items.push(MenuItem::option("Warp to Last Car", Action::WarpIntoLastVehicle, "Instantly places you in the driver seat of your last spawned vehicle!", true));
                items.push(MenuItem::option("Steal Nearest Car", Action::StealNearestVehicle, "Unlocks & warps you directly into the driver seat of the closest vehicle!", true));
                items.push(MenuItem::toggle(
                    "Unlock All Cars",
                    self.disable_clone_key,
                    Action::ToggleDisableCloneKey,
                    "Unlocks doors, seats & immobilizers on driven and nearby (14m) cars!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Hotwire Nearest Car",
                    Action::BypassCurrentOrNearestVehCloneKey,
                    "Immediately clears entry locks & immobilizers on current and nearby cars!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Grant Key Cloner",
                    Action::GrantPedKeyCloner,
                    "Grants permanent Key Cloner & Lockpick capabilities on your character!",
                    true,
                ));
                items.push(MenuItem::toggle("Lock / Unlock Car", self.veh_locked, Action::ToggleVehLockState, "Locks your ride or unlocks any locked vehicle immediately!", true));
                items.push(MenuItem::sep("---Trackers & Personal Vehicle---"));
                items.push(MenuItem::toggle(
                    "Auto-Strip Trackers",
                    self.disable_veh_tracker,
                    Action::ToggleDisableVehTracker,
                    "Auto-strips vehicle trackers & jams countdowns when entering any car!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Disable Tracker",
                    Action::DisableCurrentVehTracker,
                    "Removes the vehicle tracker & jams any active tracker ping immediately!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Register / Claim Current Car",
                    Action::ClaimCurrentVehiclePersonal,
                    "Disarms alarms/trackers, registers car as owned by you & stops despawning!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Claim Spawns",
                    self.cfg.auto_claim_spawned_vehicle,
                    Action::ToggleAutoClaimSpawnedVehicle,
                    "Automatically claims spawned vehicles as personal so they won't despawn!",
                    true,
                ));
                items.push(MenuItem::sep("---Engine, Radio & Interiors---"));
                items.push(MenuItem::option("Toggle Engine", Action::ToggleVehicleEngine, "Toggles vehicle engine state on or off!", true));
                items.push(MenuItem::toggle("Engine Power", self.veh_engine_on, Action::ToggleVehEnginePower, "Direct engine ignition power switch!", true));
                items.push(MenuItem::toggle("Engine Health", self.veh_alarm_on, Action::ToggleVehAlarm, "ON = healthy engine, OFF = stall/disable engine!", true));
                items.push(MenuItem::toggle("Mute Radio", self.veh_radio_muted, Action::ToggleVehRadioMute, "Mutes or unmutes the vehicle radio!", true));
                items.push(MenuItem::option(
                    "Enter RV Interior",
                    Action::EnterNearestRvInterior,
                    "Enters the nearest RV / camper walkable interior safely!",
                    true,
                ));
            }

            SubmenuId::VehicleTechSystems => {
                let d = hook::live_diag_snapshot();
                let fuel_str = if d.veh_fuel_max > 0.01 {
                    let pct = ((d.veh_fuel_cur / d.veh_fuel_max) * 100.0).clamp(0.0, 100.0);
                    format!("{:.0}% ({:.1}/{:.1})", pct, d.veh_fuel_cur, d.veh_fuel_max)
                } else {
                    "Ready (Refill to Read)".into()
                };
                items.push(MenuItem::sep("---Fuel & Wash---"));
                items.push(MenuItem::tag("Fuel Tank", fuel_str, "Live vehicle fuel tank level readout", true));
                items.push(MenuItem::option("Refill Fuel (100%)", Action::RefillVehicleFuel, "Tops up main fuel tank & auxiliary fuel tanks immediately!", true));
                items.push(MenuItem::toggle("Infinite Fuel", self.veh_inf_fuel, Action::ToggleVehInfFuel, "Continuously locks real-time vehicle fuel tanks at 100%!", true));
                items.push(MenuItem::slider("Fuel Burn Rate", format!("{:.1}x", self.veh_fuel_rate), Action::AdjustVehFuelRate, "Fuel consumption scale (0.0x Zero Burn - 5.0x)", true));
                items.push(MenuItem::option("Super Wash", Action::SuperWashVehicle, "Wipes dirt, mud, blood & snow layers cleanly off vehicle!", true));
                items.push(MenuItem::sep("---Braking & Downforce---"));
                items.push(MenuItem::toggle("Super Brake (X)", self.veh_super_brake, Action::ToggleVehSuperBrake, "Hold X or Gamepad LT+A while driving for instantaneous zero-skid full stop!", true));
                items.push(MenuItem::toggle("Sticky Tires", self.veh_sticky_tires, Action::ToggleVehStickyTires, "Applies extra road-hugging downforce while accelerating!", true));
                items.push(MenuItem::option("Instant Full Stop", Action::VehicleInstantStop, "Zeroes vehicle velocity immediately!", true));
                items.push(MenuItem::sep("---Headlights, Siren & Lighting---"));
                items.push(MenuItem::toggle("Headlights Override", self.veh_headlights, Action::ToggleVehHeadlights, "Force-toggles vehicle headlights ON or OFF.", true));
                items.push(MenuItem::toggle("High Beams Override", self.veh_high_beams, Action::ToggleVehHighBeams, "Force-toggles high-beam headlights ON or OFF.", true));
                items.push(MenuItem::toggle("Aux / Interior Lights", self.veh_aux_lights, Action::ToggleVehAuxLights, "Toggles auxiliary and interior cabin vehicle lights.", true));
                items.push(MenuItem::toggle("Emergency Lights & Siren", self.veh_siren, Action::ToggleVehSiren, "Toggles flashing emergency lightbars & police/ambulance sirens on your vehicle!", true));
                items.push(MenuItem::slider("Headlight Brightness", format!("{:.1}x", self.veh_light_mult), Action::AdjustVehLightMult, "Scales headlight beam intensity (0.5x - 10.0x)!", true));
                items.push(MenuItem::slider("Light Channel Mode", format!("Mode #{}", self.veh_light_mode), Action::AdjustVehLightMode, "Switches vehicle light channel mode (0 - 4).", true));
                items.push(MenuItem::sep("---Hardware Performance Mods---"));
                const MOD_BITS: &[(u32, &str, &str)] = &[
                    (24, "Turbo Tuning", "Toggles forced-induction Turbo kit on your current vehicle."),
                    (23, "Nitrous System", "Toggles Nitrous Oxide boost hardware on your current vehicle."),
                    (25, "Subwoofer System", "Toggles trunk subwoofer audio upgrade on your current vehicle."),
                    (28, "Xenon Headlights", "Toggles bright blue-white Xenon HID headlights."),
                    (27, "Hydraulics Kit", "Toggles lowrider hydraulic suspension kit."),
                    (29, "Fire Retardant", "Toggles fire-retardant protection on your vehicle."),
                ];
                for &(bit, lbl, desc) in MOD_BITS {
                    let on = (self.veh_mod_bits_mask & (1u64 << bit)) != 0;
                    items.push(MenuItem::toggle(lbl, on, Action::ToggleVehModBit(bit), desc, true));
                }
            }

            SubmenuId::VehicleSpawner => {
                let veh_in_folder = |cat: &str, fidx: u8| -> bool {
                    let Some((_, cats)) = VEH_SPAWNER_FOLDERS.get(fidx as usize) else {
                        return true;
                    };
                    cats.is_empty() || cats.iter().any(|&c| c.eq_ignore_ascii_case(cat))
                };
                let fmt_veh_desc = |v: &CheatVehicleEntry, dev: bool| -> String {
                    if dev {
                        if v.model_name.is_empty() {
                            format!("{} · 0x{:016X}", v.category, v.hash64)
                        } else {
                            format!("{} · {} (0x{:016X})", v.category, v.model_name, v.hash64)
                        }
                    } else if v.model_name.is_empty() {
                        format!("{} · Spawn in front of player", v.category)
                    } else {
                        format!("{} · {}", v.category, v.model_name)
                    }
                };
                let needle = self.vehicle_search.trim().to_ascii_lowercase();
                let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);

                if let Some(fidx) = self.veh_spawner_folder {
                    let folder_lbl = VEH_SPAWNER_FOLDERS
                        .get(fidx as usize)
                        .map(|(lbl, _)| *lbl)
                        .unwrap_or("All Vehicles");
                    let search_lbl = if self.vehicle_search.is_empty() {
                        format!("Search in {folder_lbl}...")
                    } else {
                        format!("Search: \"{}\"", self.vehicle_search)
                    };
                    items.push(MenuItem::option(
                        &search_lbl,
                        Action::OpenTextPrompt(TextPromptKind::VehicleSearch),
                        "Filter vehicles inside this class by make, model, or name.",
                        true,
                    ));
                    if !self.vehicle_search.is_empty() {
                        items.push(MenuItem::option(
                            "Clear Search Filter",
                            Action::ClearVehicleSearch,
                            "Show all vehicles in this class.",
                            true,
                        ));
                    }
                    if !self.live_vehicles.is_empty() {
                        let matched: Vec<usize> = self
                            .live_vehicles
                            .iter()
                            .enumerate()
                            .filter(|(_, v)| {
                                veh_in_folder(&v.category, fidx)
                                    && Self::vehicle_matches_search_query(v, &needle, hex_needle)
                            })
                            .map(|(i, _)| i)
                            .collect();
                        items.push(MenuItem::sep(&format!("---{folder_lbl} ({})---", matched.len())));
                        for idx in matched {
                            let v = &self.live_vehicles[idx];
                            let cat_slug = vehicle_category_slug(&v.category, &v.name);
                            let desc = fmt_veh_desc(v, self.cfg.developer_mode);
                            let row_label = truncate_menu_label(&v.name, 36);
                            items.push(
                                MenuItem::option(&row_label, Action::SpawnLiveVehicle(idx), &desc, true)
                                    .with_preview_spec(PreviewSpec {
                                        kind: PreviewKind::Vehicle,
                                        title: v.name.clone(),
                                        subtitle: if self.cfg.developer_mode {
                                            format!("{}  •  0x{:08X}", v.category, (v.hash64 >> 32) as u32)
                                        } else if !v.model_name.is_empty() {
                                            format!("{}  •  {}", v.category, v.model_name)
                                        } else {
                                            v.category.clone()
                                        },
                                        badge: cat_slug.to_ascii_uppercase(),
                                        exact_slug: slugify(&v.name),
                                        hash_hex: format!("{:016x}", v.hash64),
                                        category_slug: cat_slug.into(),
                                    }),
                            );
                        }
                        if items.len() <= 3 {
                            items.push(MenuItem::tag(
                                "No Vehicles Match Filter",
                                "0 Found".into(),
                                "Clear search or press Back to pick another class.",
                                true,
                            ));
                        }
                    } else {
                        items.push(MenuItem::sep(&format!("---{folder_lbl}---")));
                        for (idx, (name, cat)) in VEHICLE_CATALOG.iter().enumerate() {
                            if !veh_in_folder(cat, fidx) {
                                continue;
                            }
                            if !needle.is_empty()
                                && !name.to_ascii_lowercase().contains(&needle)
                                && !cat.to_ascii_lowercase().contains(&needle)
                            {
                                continue;
                            }
                            let cat_slug = vehicle_category_slug(cat, name);
                            items.push(
                                MenuItem::option(name, Action::SpawnVehicle(idx), &format!("Class: {cat}"), false)
                                    .with_preview_spec(PreviewSpec {
                                        kind: PreviewKind::Vehicle,
                                        title: (*name).to_owned(),
                                        subtitle: format!("Class: {cat}"),
                                        badge: cat_slug.to_ascii_uppercase(),
                                        exact_slug: slugify(name),
                                        hash_hex: String::new(),
                                        category_slug: cat_slug.into(),
                                    }),
                            );
                        }
                    }
                } else {
                    let filter_lbl = if self.vehicle_search.is_empty() {
                        "Search All Vehicles...".into()
                    } else {
                        format!("Search: \"{}\"", self.vehicle_search)
                    };
                    items.push(MenuItem::option(
                        &filter_lbl,
                        Action::OpenTextPrompt(TextPromptKind::VehicleSearch),
                        "Search any vehicle by make, model name, or class.",
                        true,
                    ));
                    if !self.vehicle_search.is_empty() {
                        items.push(MenuItem::option(
                            "Clear Search Filter",
                            Action::ClearVehicleSearch,
                            "Return to clickable vehicle class folders.",
                            true,
                        ));
                    }
                    items.push(MenuItem::submenu(
                        &format!("Saved Vehicles ({})", self.saved_vehicles.len()),
                        SubmenuId::SavedVehicles,
                        "Spawn or manage your saved custom vehicles.",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Register / Claim Current Car",
                        Action::ClaimCurrentVehiclePersonal,
                        "Register current vehicle as your personal car & stop despawning.",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Spawn by Model Name...",
                        Action::OpenTextPrompt(TextPromptKind::SpawnHash64),
                        "Type a vehicle model name or hash to stream and spawn immediately.",
                        true,
                    ));
                    let scan_lbl = if CATALOG_ACTIVE_KIND.load(Ordering::Relaxed) == 1 {
                        "Scanning Vehicles...".into()
                    } else if self.live_vehicles.is_empty() {
                        "Scan Live Vehicles".into()
                    } else {
                        format!("Rescan Vehicles ({} Found)", self.live_vehicles.len())
                    };
                    items.push(MenuItem::option(
                        &scan_lbl,
                        Action::ScanLiveVehicles,
                        "Refresh the live list of spawnable vehicles in memory.",
                        true,
                    ));

                    let show_flat = !self.vehicle_search.is_empty() || self.veh_category_idx != 0;
                    if !show_flat {
                        items.push(MenuItem::sep("---Vehicle Classes---"));
                        if !self.live_vehicles.is_empty() {
                            for (fidx, &(flbl, _)) in VEH_SPAWNER_FOLDERS.iter().enumerate() {
                                let cnt = self
                                    .live_vehicles
                                    .iter()
                                    .filter(|v| veh_in_folder(&v.category, fidx as u8))
                                    .count();
                                if cnt == 0 {
                                    continue;
                                }
                                items.push(
                                    MenuItem::option(
                                        flbl,
                                        Action::OpenVehSpawnerFolder(fidx as u8),
                                        "Open this vehicle class folder (press Back to return).",
                                        true,
                                    )
                                    .with_tag(format!("{cnt} >")),
                                );
                            }
                        } else {
                            for (fidx, &(flbl, _)) in VEH_SPAWNER_FOLDERS.iter().enumerate() {
                                let cnt = VEHICLE_CATALOG
                                    .iter()
                                    .filter(|(_, cat)| veh_in_folder(cat, fidx as u8))
                                    .count();
                                if cnt == 0 {
                                    continue;
                                }
                                items.push(
                                    MenuItem::option(
                                        flbl,
                                        Action::OpenVehSpawnerFolder(fidx as u8),
                                        "Open this vehicle class folder (press Back to return).",
                                        true,
                                    )
                                    .with_tag(format!("{cnt} >")),
                                );
                            }
                        }
                        items.push(MenuItem::sep("---Spawn Settings---"));
                        items.push(MenuItem::toggle("Spawn Inside Vehicle", self.cfg.spawn_inside_vehicle, Action::ToggleSpawnInsideVehicle, "Automatically places you in the driver's seat when spawning.", true));
                        items.push(MenuItem::toggle("Keep Previous Spawned Cars", self.cfg.keep_spawned_vehicles, Action::ToggleKeepSpawnedVehicles, "Keeps your previously spawned vehicle instead of replacing it.", true));
                        items.push(MenuItem::toggle("Auto-Claim Spawned Vehicles", self.cfg.auto_claim_spawned_vehicle, Action::ToggleAutoClaimSpawnedVehicle, "Automatically claims spawned vehicles as your personal car!", true));
                        items.push(MenuItem::toggle("Live 3D Ghost Preview (Hover)", self.veh_ghost_preview, Action::ToggleVehGhostPreview, "Shows a translucent spinning 3D vehicle preview ahead on hover!", true));
                        items.push(MenuItem::option("Snap Vehicle Thumbnail (PNG)", Action::SnapVehicleThumbnail, "Saves a 320x180 PNG preview of your active vehicle in karmaStuff/Previews/.", true));
                        if self.cfg.developer_mode {
                            let veh_copy_lbl = if self.last_spawned_veh_hash64 != 0 {
                                format!("Copy Vehicle Hash (0x{:08X}...)", (self.last_spawned_veh_hash64 >> 32) as u32)
                            } else {
                                "Copy Last Vehicle Hash".into()
                            };
                            items.push(MenuItem::option(
                                &veh_copy_lbl,
                                Action::CopyLastHash(0),
                                "Copies the last spawned vehicle 64-bit hex hash to your clipboard.",
                                true,
                            ));
                        }
                    } else {
                        let cat_lbl = VEHICLE_CATEGORIES[self.veh_category_idx % VEHICLE_CATEGORIES.len()];
                        if !self.live_vehicles.is_empty() && cat_lbl != "Built-In Cheats" {
                            let mut last_cat = "";
                            for &idx in &self.filtered_veh_indices {
                                let v = &self.live_vehicles[idx];
                                if v.category != last_cat {
                                    items.push(MenuItem::sep(&format!("---{}---", v.category)));
                                    last_cat = v.category.as_str();
                                }
                                let cat_slug = vehicle_category_slug(&v.category, &v.name);
                                let desc = fmt_veh_desc(v, self.cfg.developer_mode);
                                let row_label = truncate_menu_label(&v.name, 36);
                                items.push(
                                    MenuItem::option(&row_label, Action::SpawnLiveVehicle(idx), &desc, true)
                                        .with_preview_spec(PreviewSpec {
                                            kind: PreviewKind::Vehicle,
                                            title: v.name.clone(),
                                            subtitle: if self.cfg.developer_mode {
                                                format!("{}  •  0x{:08X}", v.category, (v.hash64 >> 32) as u32)
                                            } else {
                                                v.category.clone()
                                            },
                                            badge: cat_slug.to_ascii_uppercase(),
                                            exact_slug: slugify(&v.name),
                                            hash_hex: format!("{:016x}", v.hash64),
                                            category_slug: cat_slug.into(),
                                        }),
                                );
                            }
                            if self.filtered_veh_indices.is_empty() && self.rvas.builtin_vehicles.is_empty() {
                                items.push(MenuItem::tag("No Vehicles Match Filter", "0 Found".into(), "Clear Search Filter above to browse vehicle classes.", true));
                            }
                        } else if self.live_vehicles.is_empty() && cat_lbl != "Built-In Cheats" {
                            items.push(MenuItem::sep("---Vehicles---"));
                            for (idx, (name, cat)) in VEHICLE_CATALOG.iter().enumerate() {
                                if !needle.is_empty()
                                    && !name.to_ascii_lowercase().contains(&needle)
                                    && !cat.to_ascii_lowercase().contains(&needle)
                                {
                                    continue;
                                }
                                let cat_slug = vehicle_category_slug(cat, name);
                                items.push(
                                    MenuItem::option(name, Action::SpawnVehicle(idx), &format!("Class: {cat}"), false)
                                        .with_preview_spec(PreviewSpec {
                                            kind: PreviewKind::Vehicle,
                                            title: (*name).to_owned(),
                                            subtitle: format!("Class: {cat}"),
                                            badge: cat_slug.to_ascii_uppercase(),
                                            exact_slug: slugify(name),
                                            hash_hex: String::new(),
                                            category_slug: cat_slug.into(),
                                        }),
                                );
                            }
                        }
                        if (self.veh_category_idx == 0 || cat_lbl == "Built-In Cheats")
                            && !self.rvas.builtin_vehicles.is_empty()
                        {
                            items.push(MenuItem::sep("---Extra Vehicles---"));
                            for (idx, v) in self.rvas.builtin_vehicles.iter().enumerate() {
                                if !Self::vehicle_matches_search_query(v, &needle, hex_needle) {
                                    continue;
                                }
                                let cat_slug = vehicle_category_slug(&v.category, &v.name);
                                let desc = fmt_veh_desc(v, self.cfg.developer_mode);
                                items.push(
                                    MenuItem::option(&v.name, Action::SpawnBuiltInVehicle(idx), &desc, true)
                                        .with_preview_spec(PreviewSpec {
                                            kind: PreviewKind::Vehicle,
                                            title: v.name.clone(),
                                            subtitle: v.category.clone(),
                                            badge: cat_slug.to_ascii_uppercase(),
                                            exact_slug: slugify(&v.name),
                                            hash_hex: format!("{:016x}", v.hash64),
                                            category_slug: cat_slug.into(),
                                        }),
                                );
                            }
                        }
                    }
                }
            }

            SubmenuId::VehicleCustoms => {
                const TINT_NAMES: [&str; 6] = [
                    "0: Clear / Stock",
                    "1: Light Smoke",
                    "2: Dark Smoke",
                    "3: Limo",
                    "4: Green Tint",
                    "5: Pure Black",
                ];
                const WHEEL_TYPES: [&str; 13] = [
                    "0: Sport",
                    "1: Muscle",
                    "2: Lowrider",
                    "3: SUV",
                    "4: Offroad",
                    "5: Tuner",
                    "6: Bike",
                    "7: High End",
                    "8: Classic",
                    "9: Street",
                    "10: Track",
                    "11: Heavy",
                    "12: Custom",
                ];
                let preview = Rgba::new(self.veh_custom_rgb[0], self.veh_custom_rgb[1], self.veh_custom_rgb[2], 255);
                let preview2 = Rgba::new(self.veh_sec_rgb[0], self.veh_sec_rgb[1], self.veh_sec_rgb[2], 255);
                let preview_neon = Rgba::new(self.veh_neon_rgb[0], self.veh_neon_rgb[1], self.veh_neon_rgb[2], 255);
                let (_lsc_ptr, lsc_cats) = hook::lsc_categories_snapshot();
                items.push(MenuItem::sep("---Body Mods & Garage Submenus---"));
                items.push(MenuItem::submenu(
                    &format!("Apex Customs Parts ({} Slots)", lsc_cats.len()),
                    SubmenuId::VehicleLscMods,
                    "Auto-scans your car's Spoiler, Bumpers, Exhaust, Engine, Brakes & Livery!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Extras (1-13) & Neon Tubes",
                    SubmenuId::VehicleExtras,
                    "Toggle Vehicle Extras #1-#13, Subwoofer & L/R/F/B Neon Tubes!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Lights & Fuel",
                    SubmenuId::VehicleTechSystems,
                    "Real-time fuel, headlights, siren, super wash, super brake & turbo!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Advanced Tuning & Paint IDs",
                    SubmenuId::VehicleTuningIds,
                    "Raw steppers: Livery, Mod Slots (0-31), Paint IDs, Tint, Neon & Grip!",
                    true,
                ));
                items.push(MenuItem::option("Max Upgrade & Repair (All)", Action::MaxUpgradeVehicle, "Equips Turbo/Nitrous/Xenon/Neon/Bulletproof/Gloss, washes & repairs car!", true));
                items.push(MenuItem::option("Max Performance Only", Action::MaxUpgradeVehiclePerfOnly, "Maxes Engine, Transmission, Brakes, Turbo, Nitro & Armor - keeps exterior stock!", true));
                items.push(MenuItem::option("Randomize Current Vehicle (Mods+Paint)", Action::RandomizeCurrentVehicleNow, "Rolls random paints, neon, plate & available body/tuning mods!", true));
                items.push(MenuItem::option("Fix & Wash Vehicle", Action::VehicleRepair, "Instantly repairs body/engine damage and washes all dirt & mud off!", true));
                items.push(MenuItem::submenu("Saved Vehicles", SubmenuId::SavedVehicles, "Save & load custom tuned builds in karmaStuff/Vehicles/*.json!", true));
                items.push(MenuItem::toggle("Vehicle Invincibility", self.veh_invincible, Action::ToggleVehInvincible, "Native damage-proof God Mode for your current/last vehicle", true));

                items.push(MenuItem::sep("---Paint Jobs & Respray (160 Named Paints)---"));
                items.push(MenuItem::slider(
                    "Primary Paint (Main Body)",
                    format_classic_paint_name(self.veh_paint_ids[0]),
                    Action::AdjustVehPaintId(0),
                    "Main body panels — Left/Right cycles all 160 named classic, metallic, matte & chrome!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Secondary Paint (Roof / Trim)",
                    format_classic_paint_name(self.veh_paint_ids[1]),
                    Action::AdjustVehPaintId(1),
                    "Secondary body tone (roof, racing stripes, pillars & bumpers on two-tone vehicles)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Pearlescent Sheen (Sunlight)",
                    format_classic_paint_name(self.veh_paint_ids[2]),
                    Action::AdjustVehPaintId(2),
                    "Sunlight color-shift shimmer over metallic paint (e.g. Black + Hot Pink pearl)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Wheel & Trim Accent Paint",
                    format_classic_paint_name(self.veh_paint_ids[3]),
                    Action::AdjustVehPaintId(3),
                    "Customizes rim finish, calipers & interior trim accent color across all 160 named paints!",
                    true,
                ));
                items.push(MenuItem::slider("Paint Gloss / Clearcoat", format!("{}%", (self.veh_gloss * 100.0).round() as u32), Action::AdjustVehGloss, "Controls wet showroom clearcoat shine (0% Matte Dry - 100% Mirror Gloss)!", true));
                items.push(MenuItem::slider("Body Livery / Decal Index", format!("Livery #{}", self.veh_livery), Action::AdjustVehLivery, "Cycles vehicle racing decals, police markings & body wrap artwork (0 - 31)!", true));
                items.push(MenuItem::toggle("Rainbow Paint Mode", self.veh_rainbow, Action::ToggleVehRainbow, "Smooth live HSV rainbow primary paint cycle!", true));
                items.push(MenuItem::slider("Custom Primary Red", format!("{}", self.veh_custom_rgb[0]), Action::AdjustVehCustomR, "Fine-tune custom RGB primary body Red channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::slider("Custom Primary Green", format!("{}", self.veh_custom_rgb[1]), Action::AdjustVehCustomG, "Fine-tune custom RGB primary body Green channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::slider("Custom Primary Blue", format!("{}", self.veh_custom_rgb[2]), Action::AdjustVehCustomB, "Fine-tune custom RGB primary body Blue channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::slider("Custom Secondary Red", format!("{}", self.veh_sec_rgb[0]), Action::AdjustVehSecR, "Fine-tune custom RGB secondary/trim Red channel (0 - 255)", true).with_preview(preview2));
                items.push(MenuItem::slider("Custom Secondary Green", format!("{}", self.veh_sec_rgb[1]), Action::AdjustVehSecG, "Fine-tune custom RGB secondary/trim Green channel (0 - 255)", true).with_preview(preview2));
                items.push(MenuItem::slider("Custom Secondary Blue", format!("{}", self.veh_sec_rgb[2]), Action::AdjustVehSecB, "Fine-tune custom RGB secondary/trim Blue channel (0 - 255)", true).with_preview(preview2));

                items.push(MenuItem::sep("---Performance Upgrades---"));
                const NAMED_PERF_MODS: &[(u32, &str, &str)] = &[
                    (24, "Turbo Tuning", "Installs forced-induction turbocharger boost & blow-off valve sound!"),
                    (23, "Nitrous System", "Enables vehicle Nitrous Oxide boost hardware!"),
                    (27, "Hydraulics Kit", "Installs lowrider hydraulic suspension hardware!"),
                    (25, "Subwoofer Audio", "Installs upgraded trunk subwoofer & cabin audio system!"),
                    (28, "Xenon Headlights", "Upgrades halogen headlights to bright blue-white Xenon HID beams!"),
                ];
                for &(bit, lbl, desc) in NAMED_PERF_MODS {
                    let on = (self.veh_mod_bits_mask & (1u64 << bit)) != 0;
                    items.push(MenuItem::toggle(lbl, on, Action::ToggleVehModBit(bit), desc, true));
                }
                items.push(MenuItem::slider("Engine Power Multiplier", format!("{:.2}x", self.veh_power_mult), Action::AdjustVehPowerMult, "Scales acceleration & top-speed thrust boost (0.5x - 10.0x)", true));
                items.push(MenuItem::slider("Handling / Driving Style", format!("Style #{}", self.veh_mod_kit), Action::AdjustVehModKit, "Switches vehicle chassis handling & steering response preset (0 - 32)!", true));

                items.push(MenuItem::sep("---Wheels & Tires---"));
                items.push(MenuItem::toggle("Bulletproof Tires", self.veh_bulletproof_tires, Action::ToggleVehBulletproofTires, "Prevents tires from popping from gunfire or spike strips!", true));
                items.push(MenuItem::toggle("Drift / Low-Grip Tires", self.veh_drift_mode, Action::ToggleVehDriftMode, "Reduces rear traction for effortless smooth drift powerslides!", true));
                items.push(MenuItem::slider("Tire Grip Multiplier", format!("{:.2}x", self.veh_grip_mult), Action::AdjustVehGripMult, "Scales tire cornering traction (0.25x Slippery - 2.50x Race Slicks)", true));
                items.push(MenuItem::slider("Tire Compound Preset", WHEEL_TYPES[(self.veh_wheel_type_id as usize) % WHEEL_TYPES.len()].into(), Action::AdjustVehWheelTypeId, "Applies Sport, Track, Offroad or Tuner tire grip compound preset!", true));

                items.push(MenuItem::sep("---Lights & Underglow Neon---"));
                items.push(MenuItem::toggle("Headlights", self.veh_headlights_on, Action::ToggleVehHeadlightsNative, "Toggles vehicle headlights ON/OFF live!", true));
                items.push(MenuItem::toggle("High Beams", self.veh_highbeams_on, Action::ToggleVehHighbeamsNative, "Toggles long-range high-beam headlights ON/OFF live!", true));
                items.push(MenuItem::toggle("Neon Lights (All 4 Sides)", self.veh_neon_enabled, Action::ToggleVehNeon, "Turns Left, Right, Front & Rear underglow neon tubes ON/OFF together!", true));
                items.push(MenuItem::toggle("  Neon Tube: Left", self.veh_neon_channels[0], Action::ToggleVehNeonChannel(0), "Toggles Left side underglow neon strip", true));
                items.push(MenuItem::toggle("  Neon Tube: Right", self.veh_neon_channels[1], Action::ToggleVehNeonChannel(1), "Toggles Right side underglow neon strip", true));
                items.push(MenuItem::toggle("  Neon Tube: Front", self.veh_neon_channels[2], Action::ToggleVehNeonChannel(2), "Toggles Front bumper underglow neon strip", true));
                items.push(MenuItem::toggle("  Neon Tube: Back", self.veh_neon_channels[3], Action::ToggleVehNeonChannel(3), "Toggles Rear bumper underglow neon strip", true));
                items.push(MenuItem::toggle("Rainbow Underglow Neon", self.veh_rainbow_neon, Action::ToggleVehRainbowNeon, "Smooth live rainbow cycle across all 4 underglow tubes!", true));
                items.push(MenuItem::slider("Neon Red", format!("{}", self.veh_neon_rgb[0]), Action::AdjustVehNeonR, "Underglow neon Red channel (0 - 255)", true).with_preview(preview_neon));
                items.push(MenuItem::slider("Neon Green", format!("{}", self.veh_neon_rgb[1]), Action::AdjustVehNeonG, "Underglow neon Green channel (0 - 255)", true).with_preview(preview_neon));
                items.push(MenuItem::slider("Neon Blue", format!("{}", self.veh_neon_rgb[2]), Action::AdjustVehNeonB, "Underglow neon Blue channel (0 - 255)", true).with_preview(preview_neon));

                items.push(MenuItem::sep("---License Plate, Windows & Appearance---"));
                let (live_plate, _, _) = hook::last_vehicle_plate_diag();
                let plate_disp = if !live_plate.is_empty() {
                    live_plate
                } else {
                    self.veh_plate_text.clone()
                };
                items.push(MenuItem::option(&format!("License Plate Text: [{plate_disp}]"), Action::OpenTextPrompt(TextPromptKind::CustomPlate), "Type up to 8 chars (A-Z, 0-9, space) to update plates & save with builds!", true));
                items.push(MenuItem::option("Randomize License Plate", Action::RandomizeVehiclePlate, "Generates a fresh randomized license plate on your current vehicle!", true));
                items.push(MenuItem::slider("Window Tint Level", TINT_NAMES[(self.veh_tint_id as usize) % TINT_NAMES.len()].into(), Action::AdjustVehTintId, "Cycles glass tint from Crystal Clear -> Light Smoke -> Dark Smoke -> Limo -> Pure Black!", true));
                items.push(MenuItem::slider("Window Tint Opacity (%)", format!("{}%", (self.veh_tint_param * 100.0).round() as u32), Action::AdjustVehTintParam, "Fine-tune glass & clearcoat shade opacity (0% Clear - 100% Blackout)!", true));
                items.push(MenuItem::slider("Dirt / Mud Level", format!("{}%", (self.veh_dirt_level * 100.0).round() as u32), Action::AdjustVehDirtLevel, "Live body dirt & mud intensity (0% Showroom Clean - 100% Swamp Mud)", true));
                items.push(MenuItem::slider("Vehicle Opacity (Alpha)", format!("{}", self.veh_alpha), Action::AdjustVehAlpha, "Live vehicle visibility (0 Invisible Stealth - 255 Solid)!", true));
                items.push(MenuItem::submenu("Vehicle Doors, Hood & Trunk", SubmenuId::VehicleDoors, "Open, shut, latch or detach individual doors, hood & trunk!", true));

                items.push(MenuItem::sep("---Quick Paint & Neon Swatches---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let matched = self.veh_neon_enabled && self.veh_neon_rgb == *rgb;
                    items.push(MenuItem::tick(
                        &format!("Neon: {name}"),
                        matched,
                        Action::ApplyVehNeonPreset(idx),
                        "Enable underglow neon & apply preset colour live",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
                items.push(MenuItem::sep("---Primary RGB Swatches---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let matched = !self.veh_rainbow && self.veh_custom_rgb == *rgb;
                    items.push(MenuItem::tick(
                        name,
                        matched,
                        Action::ApplyVehPaintPreset(idx),
                        "Apply custom Primary RGB paint live to vehicle main body",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
                items.push(MenuItem::sep("---Secondary RGB Swatches---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let matched = self.veh_sec_rgb == *rgb;
                    items.push(MenuItem::tick(
                        &format!("2nd: {name}"),
                        matched,
                        Action::ApplyVehSecPreset(idx),
                        "Apply custom Secondary RGB paint live to roof/trim/stripes",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
            }

            SubmenuId::VehicleLscMods => {
                let w9 = hook::wave9_status();
                let (_veh_ptr, cats) = hook::lsc_categories_snapshot();
                items.push(MenuItem::sep("---Customs Quick Actions---"));
                items.push(MenuItem::option(
                    &format!("Scan Current Vehicle Mod Slots ({} Found)", cats.len()),
                    Action::ScanVehicleLscMods,
                    "Scans all available body and performance mod slots for your current vehicle.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Show Hidden / All Mod Categories",
                    self.show_hidden_veh_mods,
                    Action::ToggleShowHiddenVehMods,
                    "Reveals unlisted vehicle mod slots & extra kit presets on your current car.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Apply Hidden Vehicle Mod by Hash (0x...)",
                    Action::OpenTextPrompt(TextPromptKind::ApplyVehModHash),
                    "Applies ANY MetaVehicle mod item hash directly (bypasses kit limits; saves to car)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Remove Vehicle Mod by Hash (0x...)",
                    Action::OpenTextPrompt(TextPromptKind::RemoveVehModHash),
                    "Removes an installed MetaVehicle mod item by 32-bit hex hash from your vehicle!",
                    true,
                ));
                items.push(MenuItem::option(
                    "1-Click Max Out Vehicle (LSC Full Upgrade)",
                    Action::MaxOutVehicleLscMods,
                    "Equips top Engine, Brakes, Suspension, Spoiler, Exhaust, Bumpers & washes car!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset Vehicle to Stock",
                    Action::ResetVehicleToStock,
                    "Removes applied custom parts, presets, tint & neon back to stock!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Instant Wash Vehicle (Native)",
                    Action::WashVehicleNative,
                    "Cleans all dirt/mud via verified veh_wash_native + dirt comp reset!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Headlights (Native)",
                    self.veh_headlights_on,
                    Action::ToggleVehHeadlightsNative,
                    "Direct native veh_set_headlights_native toggle on active vehicle!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "High Beams",
                    self.veh_highbeams_on,
                    Action::ToggleVehHighbeamsNative,
                    "Toggles long-range high beams on your active vehicle.",
                    true,
                ));
                items.push(MenuItem::sep("---Window Tint Presets---"));
                items.push(MenuItem::option("Window Tint: None (0%)", Action::ApplyWindowTintPreset(0), "Clears window tint back to crystal clear (0%).", true));
                items.push(MenuItem::option("Window Tint: Light Smoke (30%)", Action::ApplyWindowTintPreset(1), "Applies 30% Light Smoke window tint.", true));
                items.push(MenuItem::option("Window Tint: Dark Smoke (55%)", Action::ApplyWindowTintPreset(2), "Applies 55% Dark Smoke window tint.", true));
                items.push(MenuItem::option("Window Tint: Limo (90%)", Action::ApplyWindowTintPreset(3), "Applies 90% Limo dark window tint.", true));
                items.push(MenuItem::option("Window Tint: Pure Black (100%)", Action::ApplyWindowTintPreset(4), "Applies 100% Pure Black blackout window tint.", true));
                items.push(MenuItem::sep(&format!(
                    "---Live Vehicle Mod Categories ({} Slots | {} Applied)---",
                    cats.len(),
                    w9.lsc_mods_applied
                )));
                if cats.is_empty() {
                    items.push(MenuItem::tag(
                        "No Vehicle Mod Slots Scanned",
                        "Enter Car & Scan".into(),
                        "Get into any road vehicle and click 'Scan Current Vehicle Mod Slots' above!",
                        true,
                    ));
                } else {
                    for (idx, cat) in cats.iter().enumerate() {
                        let cur_pos = cat
                            .items
                            .iter()
                            .position(|&h| h == cat.current_item)
                            .map(|p| p + 1)
                            .unwrap_or_else(|| {
                                self.lsc_cat_item_indices
                                    .get(idx)
                                    .copied()
                                    .unwrap_or(0)
                                    % (cat.items.len() + 1)
                            });
                        let (val_lbl, named_opt) = if cur_pos == 0 {
                            (format!("Stock / None (0/{})", cat.items.len()), None)
                        } else {
                            let item_h = cat.items.get(cur_pos - 1).copied().unwrap_or(0);
                            let cached_nm = cat.item_names.get(cur_pos - 1).map(String::as_str);
                            format_lsc_item_value_label(item_h, cached_nm, cur_pos, cat.items.len())
                        };
                        let part_desc = describe_lsc_category(&cat.label);
                        let desc = if let Some(full_nm) = named_opt {
                            let item_h = cat.items.get(cur_pos - 1).copied().unwrap_or(0);
                            format!("{full_nm} (0x{item_h:08X}) — Left/Right cycles all {} live parts!", cat.items.len())
                        } else {
                            format!("{part_desc} — Left/Right cycles all {} live parts (0 = Stock)!", cat.items.len())
                        };
                        items.push(MenuItem::slider(
                            &truncate_menu_label(&cat.label, 30),
                            val_lbl,
                            Action::CycleVehicleLscCatItem(idx),
                            &desc,
                            true,
                        ));
                    }
                }
            }

            SubmenuId::VehicleTuningIds => {
                const TINT_NAMES: [&str; 6] = [
                    "0: Stock / Clear",
                    "1: Light Smoke",
                    "2: Dark Smoke",
                    "3: Limo",
                    "4: Green Tint",
                    "5: Pure Black",
                ];
                const WHEEL_TYPES: [&str; 13] = [
                    "0: Sport",
                    "1: Muscle",
                    "2: Lowrider",
                    "3: SUV",
                    "4: Offroad",
                    "5: Tuner",
                    "6: Bike",
                    "7: High End",
                    "8: Classic",
                    "9: Street",
                    "10: Track",
                    "11: Heavy",
                    "12: Custom",
                ];
                let bf1_on = (self.veh_bf1_mask & (1u32 << (self.veh_bf1_slot & 31))) != 0;
                let bf2_on = (self.veh_bf2_mask & (1u32 << (self.veh_bf2_slot & 31))) != 0;
                let grav_lbl = VEH_GRAVITY_PRESETS[self.veh_gravity_idx % VEH_GRAVITY_PRESETS.len()].1;
                let w4 = hook::wave4_status();
                items.push(MenuItem::sep("---Numeric Mod / Extra & Handling IDs---"));
                items.push(MenuItem::slider(
                    "Livery ID (0-255)",
                    format!("#{}", self.veh_livery),
                    Action::AdjustVehLiveryId,
                    "Set vehicle livery / decal index directly (0 - 255).",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Driving Style / Handling ID (0-32)",
                    format!("Style #{}", self.veh_mod_kit),
                    Action::AdjustVehDrivingStyleId,
                    "Vehicle handling preset (0 - 32, road vehicles only).",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Bitfield 1 Mod/Extra Slot (0-31)",
                    format!("Slot #{} [{}]", self.veh_bf1_slot, if bf1_on { "ON" } else { "OFF" }),
                    Action::AdjustVehBf1Slot,
                    "Left/Right picks slot (0 - 31); press Enter to toggle ON/OFF!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    &format!("  Enable Bitfield 1 Slot #{}", self.veh_bf1_slot),
                    bf1_on,
                    Action::ToggleVehBf1Selected,
                    "Toggles the selected Bitfield 1 extra/mod slot ON or OFF.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Bitfield 2 Mod/Extra Slot (0-31)",
                    format!("Slot #{} [{}]", self.veh_bf2_slot, if bf2_on { "ON" } else { "OFF" }),
                    Action::AdjustVehBf2Slot,
                    "Left/Right picks slot (23=Nitro, 24=Turbo, 28=Xenon); Enter toggles!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    &format!("  Enable Bitfield 2 Slot #{}", self.veh_bf2_slot),
                    bf2_on,
                    Action::ToggleVehBf2Selected,
                    "Toggles the selected Bitfield 2 extra/mod slot ON or OFF.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Tire Compound / Grip Preset",
                    WHEEL_TYPES[(self.veh_wheel_type_id as usize) % WHEEL_TYPES.len()].into(),
                    Action::AdjustVehWheelTypeId,
                    "Sets tire traction & grip compound preset (Sport/Track/Offroad/Drift) on road cars!",
                    true,
                ));
                items.push(MenuItem::sep("---Named Classic Paint Slots (0-159)---"));
                items.push(MenuItem::slider(
                    "Primary Paint (Main Body)",
                    format_classic_paint_name(self.veh_paint_ids[0]),
                    Action::AdjustVehPaintId(0),
                    "Main body panels (0 - 159 named classic/metallic/matte/chrome/gold paints)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Secondary Paint (Roof / Trim)",
                    format_classic_paint_name(self.veh_paint_ids[1]),
                    Action::AdjustVehPaintId(1),
                    "Secondary roof, pillars, stripes & trim panels (0 - 159 named paints)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Pearlescent Sheen (Sunlight)",
                    format_classic_paint_name(self.veh_paint_ids[2]),
                    Action::AdjustVehPaintId(2),
                    "Metallic clearcoat sunlight shimmer tone (0 - 159 named paints)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Wheel & Trim Accent Paint",
                    format_classic_paint_name(self.veh_paint_ids[3]),
                    Action::AdjustVehPaintId(3),
                    "Wheel rim & interior accent tone (0 - 159 named paints)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Window Tint ID (0-5)",
                    TINT_NAMES[(self.veh_tint_id as usize) % TINT_NAMES.len()].into(),
                    Action::AdjustVehTintId,
                    "Native window & clearcoat tint level (0 Clear -> 5 Pure Black)!",
                    true,
                ));
                items.push(MenuItem::toggle("Neon Tube: Left", self.veh_neon_channels[0], Action::ToggleVehNeonChannel(0), "Toggle left-side underglow neon strip.", true));
                items.push(MenuItem::toggle("Neon Tube: Right", self.veh_neon_channels[1], Action::ToggleVehNeonChannel(1), "Toggle right-side underglow neon strip.", true));
                items.push(MenuItem::toggle("Neon Tube: Front", self.veh_neon_channels[2], Action::ToggleVehNeonChannel(2), "Toggle front bumper underglow neon strip.", true));
                items.push(MenuItem::toggle("Neon Tube: Back", self.veh_neon_channels[3], Action::ToggleVehNeonChannel(3), "Toggle rear bumper underglow neon strip.", true));
                items.push(MenuItem::sep("---Performance, Grip & Downforce---"));
                items.push(MenuItem::toggle("Bulletproof Tires", self.veh_bulletproof_tires, Action::ToggleVehBulletproofTires, "Prevents tires from bursting from gunfire or spike strips.", true));
                items.push(MenuItem::toggle("Drift / Low-Grip Tires", self.veh_drift_mode, Action::ToggleVehDriftMode, "Reduces tire traction for smooth drift powerslides.", true));
                items.push(MenuItem::slider("Engine Power Multiplier", format!("{:.2}x", self.veh_power_mult), Action::AdjustVehPowerMult, "Acceleration and top-speed thrust boost (0.5x - 10.0x).", true));
                let lsc_mass_lbl = if self.veh_mass_mult <= 1.05 {
                    "Off (1x)".to_owned()
                } else {
                    format!("{:.0}x", self.veh_mass_mult.round())
                };
                items.push(MenuItem::slider("Heavy Vehicle / Increased Mass", lsc_mass_lbl, Action::AdjustVehMassMult, "Scales your vehicle's physics mass for heavy plowing (Off 1x .. 10x).", true));
                items.push(MenuItem::slider("Tire Grip Multiplier", format!("{:.2}x", self.veh_grip_mult), Action::AdjustVehGripMult, "Cornering grip multiplier (0.25x - 2.50x).", true));
                items.push(MenuItem::slider("Vehicle Downforce / Gravity", grav_lbl.into(), Action::AdjustVehGravity, "Vehicle downforce / gravity preset (0.0 Zero-G .. 29.4 Super-Glue).", true));
                items.push(MenuItem::slider("Paint Gloss / Wetness", format!("{}%", (self.veh_gloss * 100.0).round() as u32), Action::AdjustVehGloss, "Paint clearcoat gloss and sheen (0% - 100%).", true));
                items.push(MenuItem::slider("Dirt / Mud Level", format!("{}%", (self.veh_dirt_level * 100.0).round() as u32), Action::AdjustVehDirtLevel, "Vehicle dirt level (0% Clean - 100% Muddy).", true));
                if self.cfg.developer_mode {
                    items.push(MenuItem::tag("Tuning Ops Applied", format!("{} Bitfield | Style #{}", w4.veh_bitfield_ops, w4.veh_driving_style_id), "Guarded road-vehicle operations this session.", true));
                }
            }

            SubmenuId::VehicleExtras => {
                let sub_on = (self.veh_mod_bits_mask & (1u64 << 25)) != 0;
                items.push(MenuItem::sep("---Per-Channel Underglow Neon---"));
                items.push(MenuItem::toggle("Neon Left Channel", self.veh_neon_channels[0], Action::ToggleVehNeonChannel(0), "Toggle left-side underglow neon strip.", true));
                items.push(MenuItem::toggle("Neon Right Channel", self.veh_neon_channels[1], Action::ToggleVehNeonChannel(1), "Toggle right-side underglow neon strip.", true));
                items.push(MenuItem::toggle("Neon Front Channel", self.veh_neon_channels[2], Action::ToggleVehNeonChannel(2), "Toggle front bumper underglow neon strip.", true));
                items.push(MenuItem::toggle("Neon Back Channel", self.veh_neon_channels[3], Action::ToggleVehNeonChannel(3), "Toggle rear bumper underglow neon strip.", true));
                items.push(MenuItem::sep("---Audio & Roof / Trim Extras---"));
                items.push(MenuItem::toggle("Subwoofer System", sub_on, Action::ToggleVehModBit(25), "Toggles upgraded trunk subwoofer audio hardware.", true));
                for extra_id in 1..=13u32 {
                    let on = (self.veh_extras_mask & (1u32 << extra_id)) != 0;
                    items.push(MenuItem::toggle(
                        &format!("Vehicle Extra #{extra_id}"),
                        on,
                        Action::ToggleVehExtra(extra_id),
                        "Toggles vehicle extra part (rollbar, roof rack, luggage, or lightbar).",
                        true,
                    ));
                }
            }

            SubmenuId::VehicleDoors => {
                items.push(MenuItem::option("Open All Doors", Action::VehicleDoorsAll(0), "Swings open all doors, hood & trunk.", true));
                items.push(MenuItem::option("Shut All Doors", Action::VehicleDoorsAll(1), "Closes all doors, hood & trunk cleanly.", true));
                items.push(MenuItem::option("Pop / Detach All Doors", Action::VehicleDoorsAll(2), "Detaches all doors from vehicle hinges.", true));
                items.push(MenuItem::option("Latch Open Hood / Roof", Action::VehicleDoorLatch(4, true), "Latches open the vehicle hood or convertible roof.", true));
                items.push(MenuItem::option("Latch Open Trunk / Tailgate", Action::VehicleDoorLatch(5, true), "Latches open the vehicle trunk or tailgate.", true));
                items.push(MenuItem::sep("---Individual Doors---"));
                const DOOR_NAMES: &[&str] = &[
                    "Front Left (Driver)",
                    "Front Right (Passenger)",
                    "Rear Left",
                    "Rear Right",
                    "Hood / Bonnet",
                    "Trunk / Boot",
                ];
                for (idx, name) in DOOR_NAMES.iter().enumerate() {
                    items.push(MenuItem::option(
                        &format!("Open {name}"),
                        Action::VehicleDoorSingle(0, idx as i32),
                        "Opens this specific vehicle door.",
                        true,
                    ));
                    items.push(MenuItem::option(
                        &format!("Shut {name}"),
                        Action::VehicleDoorSingle(1, idx as i32),
                        "Shuts this specific vehicle door.",
                        true,
                    ));
                }
            }

            SubmenuId::SavedVehicles => {
                items.push(MenuItem::option("Save Current Vehicle Build... (.json)", Action::OpenTextPrompt(TextPromptKind::SaveCustomVehicle), "Saves build JSON to Vehicles\\<name>.json (paint, mods, tint, neon, plate & grip)!", true));
                items.push(MenuItem::tag(
                    "Shareable Build Folder",
                    "karmaStuff\\Vehicles\\*.json".into(),
                    "Drop any .json build file into karmaStuff\\Vehicles\\ to load it in 1 click!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Delete Mode (Select To Remove)",
                    self.saved_vehicle_delete_mode,
                    Action::ToggleSavedVehicleDeleteMode,
                    "When ON, pressing Enter on a saved ride permanently deletes its file from Vehicles/!",
                    true,
                ));
                items.push(MenuItem::sep(&format!("---Saved Rides ({})---", self.saved_vehicles.len())));
                if self.saved_vehicles.is_empty() {
                    items.push(MenuItem::tag("No Saved Rides Yet", "Empty".into(), "Use 'Save Current Vehicle Build...' above to persist your ride!", true));
                } else {
                    for (idx, name) in self.saved_vehicles.iter().enumerate() {
                        let cat_slug = vehicle_category_slug("Cars", name);
                        let (label, action, desc) = if self.saved_vehicle_delete_mode {
                            (
                                format!("[DELETE] {name}"),
                                Action::DeleteSavedVehicle(idx),
                                "Permanently deletes this saved custom ride .json from karmaStuff/Vehicles/!",
                            )
                        } else {
                            (
                                name.clone(),
                                Action::LoadSavedVehicle(idx),
                                "Spawns saved custom vehicle & restores paint, mods, tint, neon RGB, grip & tuning!",
                            )
                        };
                        items.push(MenuItem::option(
                            &label,
                            action,
                            desc,
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Vehicle,
                            title: name.clone(),
                            subtitle: if self.saved_vehicle_delete_mode {
                                "Click To Delete Ride".into()
                            } else {
                                "Saved Apex Customs Build".into()
                            },
                            badge: if self.saved_vehicle_delete_mode {
                                "DEL".into()
                            } else {
                                "SAVED".into()
                            },
                            exact_slug: slugify(name),
                            hash_hex: String::new(),
                            category_slug: cat_slug.into(),
                        }));
                    }
                }
            }

            _ => return None,
        }
        Some(items)
    }
}
