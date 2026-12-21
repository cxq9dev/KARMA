//! `teleport` menu builders (modular `src/menu/teleport.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_teleport_items(&self, sub: SubmenuId, _proxy: bool, _has_trainer: bool) -> Option<Vec<MenuItem>> {
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::TeleportOptions => {
                let wp_dist_str = match (self.world.waypoint_xyz, self.world.player_xyz) {
                    (Some([wx, wy, _]), Some([px, py, _])) => {
                        let d = (wx - px).hypot(wy - py);
                        format!("ACTIVE ({wx:.0}, {wy:.0}) [{d:.0}m] — Safe HeightMap Ground-Z! Press Enter or F6 anytime!")
                    }
                    (Some([wx, wy, _]), None) => {
                        format!("ACTIVE ({wx:.0}, {wy:.0}) — Safe HeightMap Ground-Z! Press Enter or F6 anytime!")
                    }
                    (None, _) => {
                        "No pin active — Open Pause Map -> Place Pin, or open Waypoint Manager (Shift+F6)!".into()
                    }
                };
                items.push(MenuItem::sep("---Waypoints & Warp---"));
                items.push(MenuItem::option("Teleport To Waypoint [F6]", Action::TeleportWaypoint, &wp_dist_str, true));
                items.push(MenuItem::toggle("Auto-Teleport To Waypoint", self.auto_tp_waypoint, Action::ToggleAutoTpWaypoint, "Auto-warps you (and your car!) onto solid ground when you place a new map pin!", true));
                items.push(MenuItem::submenu("Waypoint Manager [Shift+F6]", SubmenuId::WaypointManager, "Drop pins by X/Y, Landmark, Favourite, Ahead, Auto-Drive & F6 Hotkey!", true));
                items.push(MenuItem::option("Nearest Map POI", Action::TeleportNearestPoiBlip, "Scans live map blips for the nearest venue/POI & warps safely onto ground!", true));
                items.push(MenuItem::option("Forward (+5m)", Action::TeleportForward, "Warp 5 metres ahead along your live 3D heading (+ vehicle!)", true));
                items.push(MenuItem::option("Into Nearest Car", Action::TeleportNearestVehicle, "Finds closest live vehicle and warps you straight into the driver's seat!", true));
                items.push(MenuItem::sep("---Locations & Saved Spots---"));
                let poi_count = if !self.atlas_locations.is_empty() {
                    self.atlas_locations.len()
                } else {
                    METRO_LOCATIONS.len()
                };
                items.push(MenuItem::submenu(
                    &format!("World Landmarks ({poi_count})"),
                    SubmenuId::TeleportMetro,
                    "Browse clickable POI folders: Safehouses, Mod Shops, Gun Stores, Airports & more!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Saved Spots ({})", self.teleport_bookmarks.len()),
                    SubmenuId::TeleportBookmarks,
                    "Save & warp to custom bookmarks in teleports.json plus the full World Atlas!",
                    true,
                ));
                items.push(MenuItem::submenu("Custom Coordinates", SubmenuId::TeleportCustomCoords, "Dial exact X / Y / Z world coordinates", true));
                items.push(MenuItem::submenu("Legacy Favourites", SubmenuId::TeleportFavourites, "Legacy Favourites.ini bookmarks", true));
                items.push(MenuItem::sep("---HUD---"));
                items.push(MenuItem::toggle("Display Coords", self.cfg.display_xyzh, Action::ToggleDisplayXyzh, "Show live X / Y / Z / Heading HUD in top-right", true));
            }

            SubmenuId::WaypointManager => {
                let status_val = match (self.world.waypoint_xyz, self.world.player_xyz) {
                    (Some([wx, wy, _]), Some([px, py, _])) => {
                        format!("{wx:.0}, {wy:.0} ({:.0}m)", (wx - px).hypot(wy - py))
                    }
                    (Some([wx, wy, _]), None) => format!("{wx:.0}, {wy:.0}"),
                    (None, _) => "None".into(),
                };
                items.push(MenuItem::tag(
                    "Active Waypoint",
                    status_val,
                    "Place a pin on the Pause Map (Esc/Start -> Map), or drop one below!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Teleport To Waypoint [F6]",
                    Action::TeleportWaypoint,
                    "Safe ground-height warp straight to your active map/GPS waypoint (+ vehicle)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Teleport To Waypoint",
                    self.auto_tp_waypoint,
                    Action::ToggleAutoTpWaypoint,
                    "Place a pin anywhere on the Pause Map and warp there automatically on solid ground!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "F6 / Shift+F6 Hotkeys",
                    self.waypoint_hotkey_f6,
                    Action::ToggleWaypointHotkey,
                    "F6 = Waypoint Teleport | Shift+F6 = Open Waypoint Manager (works with menu closed)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Waypoint Teleport Hotkey",
                    self.cfg.waypoint_key_label().into(),
                    Action::CycleWaypointKey,
                    "Rebind or disable the Waypoint Teleport key (default F6; None avoids cursor clash).",
                    true,
                ));
                items.push(MenuItem::option(
                    "Auto-Pilot: Drive To Waypoint",
                    Action::AutoPilotDriveToWaypoint,
                    "AI drives your current vehicle straight to the active map/GPS waypoint!",
                    true,
                ));
                items.push(MenuItem::sep("---Drop / Plot Waypoint---"));
                items.push(MenuItem::option(
                    "Drop Waypoint By X, Y...",
                    Action::OpenTextPrompt(TextPromptKind::WaypointCoords),
                    "Type exact X, Y coordinates to drop a live map & GPS waypoint pin!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Drop Waypoint Ahead (+120m)",
                    Action::SetWaypointAhead,
                    "Plots a live map & GPS waypoint 120m ahead of your heading!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Drop Waypoint Ahead (+500m)",
                    Action::SetWaypointAhead500,
                    "Plots a live map & GPS waypoint 500m ahead of your heading!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Drop Waypoint At Landmark ({})", METRO_LOCATIONS.len()),
                    SubmenuId::WaypointLandmarks,
                    "Pick a landmark or venue to plot a GPS route and map pin!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Drop Waypoint At Favourite",
                    SubmenuId::WaypointFavourites,
                    "Plot a live GPS route & map pin to any of your saved Favourites!",
                    true,
                ));
                items.push(MenuItem::sep("---Manage Pin---"));
                items.push(MenuItem::option(
                    "Save Active Waypoint To Favourites...",
                    Action::OpenTextPrompt(TextPromptKind::WaypointFavName),
                    "Bookmark your current active map waypoint to karmaStuff/Favourites.ini!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Active Waypoint",
                    Action::ClearWaypoint,
                    "Clears the active map & GPS waypoint immediately.",
                    true,
                ));
            }

            SubmenuId::WaypointLandmarks => {
                for (idx, (name, c)) in METRO_LOCATIONS.iter().enumerate() {
                    items.push(MenuItem::option(
                        name,
                        Action::SetWaypointPreset(idx),
                        &format!("Plot GPS Waypoint -> ({:.0}, {:.0}) [Press F6 to warp!]", c[0], c[1]),
                        true,
                    ));
                }
            }

            SubmenuId::WaypointFavourites => {
                if self.favourite_coords.is_empty() {
                    items.push(MenuItem::tag(
                        "No Saved Favourites",
                        "Empty".into(),
                        "Save a spot in Teleport & Waypoints -> Favourites first!",
                        true,
                    ));
                } else {
                    for (idx, fav) in self.favourite_coords.iter().enumerate() {
                        items.push(MenuItem::option(
                            &fav.name,
                            Action::SetWaypointFavourite(idx),
                            &format!("Plot GPS Waypoint -> ({:.0}, {:.0}) [Press F6 to warp!]", fav.coords[0], fav.coords[1]),
                            true,
                        ));
                    }
                }
            }

            SubmenuId::TeleportMetro => {
                if !self.atlas_locations.is_empty() {
                    if let Some(ref folder_cat) = self.teleport_poi_folder {
                        let matching: Vec<usize> = self
                            .atlas_locations
                            .iter()
                            .enumerate()
                            .filter(|(_, loc)| {
                                folder_cat == "All" || loc.category.eq_ignore_ascii_case(folder_cat)
                            })
                            .map(|(i, _)| i)
                            .collect();
                        items.push(MenuItem::sep(&format!(
                            "---{} ({})---",
                            folder_cat,
                            matching.len()
                        )));
                        for idx in matching {
                            let loc = &self.atlas_locations[idx];
                            let desc = truncate_menu_label(
                                &if loc.desc.is_empty() {
                                    format!("{} ({:.0}, {:.0}, {:.0})", loc.category, loc.x, loc.y, loc.z)
                                } else {
                                    format!("{} — {}", loc.category, loc.desc)
                                },
                                90,
                            );
                            items.push(MenuItem::option(
                                &truncate_menu_label(&loc.name, 36),
                                Action::TeleportToAtlasLocation(idx),
                                &desc,
                                true,
                            ));
                        }
                    } else {
                        items.push(MenuItem::sep("---World POI Folders---"));
                        for (cat_idx, cat) in self.atlas_categories.iter().enumerate() {
                            if cat == "All" {
                                continue;
                            }
                            let cnt = self
                                .atlas_locations
                                .iter()
                                .filter(|loc| loc.category.eq_ignore_ascii_case(cat))
                                .count();
                            if cnt == 0 {
                                continue;
                            }
                            items.push(
                                MenuItem::option(
                                    cat,
                                    Action::OpenTeleportPoiFolder(cat_idx),
                                    "Open this location folder (press Back to return).",
                                    true,
                                )
                                .with_tag(format!("{cnt} >")),
                            );
                        }
                        items.push(
                            MenuItem::option(
                                "All Landmarks",
                                Action::OpenTeleportPoiFolder(0),
                                "Browse all world landmarks in one list.",
                                true,
                            )
                            .with_tag(format!("{} >", self.atlas_locations.len())),
                        );
                    }
                } else {
                    for (idx, (name, c)) in METRO_LOCATIONS.iter().enumerate() {
                        items.push(MenuItem::option(
                            name,
                            Action::TeleportPreset(idx),
                            &format!("Warp -> XYZ: {:.1}, {:.1}, {:.1}", c[0], c[1], c[2]),
                            true,
                        ));
                    }
                }
            }

            SubmenuId::TeleportCustomCoords => {
                items.push(MenuItem::option("Grab Live Player XYZ", Action::GrabLiveCoords, "Copy your current player X, Y, Z into the coordinate sliders.", true));
                items.push(MenuItem::option("Input X, Y, Z...", Action::OpenTextPrompt(TextPromptKind::CustomCoords), "Type exact coordinates directly (e.g. 1420, -1840, 12.5)", true));
                items.push(MenuItem::slider("  X", format!("{:.1}", self.custom_coords[0]), Action::AdjustCoordX, "Adjust X coordinate (+/- 10m)", true));
                items.push(MenuItem::slider("  Y", format!("{:.1}", self.custom_coords[1]), Action::AdjustCoordY, "Adjust Y coordinate (+/- 10m)", true));
                items.push(MenuItem::slider("  Z", format!("{:.1}", self.custom_coords[2]), Action::AdjustCoordZ, "Adjust Z altitude (+/- 5m)", true));
                items.push(MenuItem::option("Teleport to Coords", Action::ApplyCustomCoords, "Warps cleanly to the dialed X / Y / Z coordinates.", true));
                items.push(MenuItem::option("Save To Favourites...", Action::OpenTextPrompt(TextPromptKind::FavouriteName), "Type custom name and save to karmaStuff/Favourites.ini", true));
            }

            SubmenuId::TeleportFavourites => {
                items.push(MenuItem::option("Save Named Spot...", Action::OpenTextPrompt(TextPromptKind::FavouriteName), "Type custom bookmark name for current XYZ", true));
                items.push(MenuItem::option("Quick Save Current XYZ", Action::SaveFavouriteCoord, "Quickly add current coordinates to Favourites.ini", true));
                items.push(MenuItem::sep("---Saved Locations---"));
                for (idx, fav) in self.favourite_coords.iter().enumerate() {
                    items.push(MenuItem::option(
                        &fav.name,
                        Action::ApplyFavouriteCoord(idx),
                        &format!("Warp -> XYZ: {:.1}, {:.1}, {:.1}", fav.coords[0], fav.coords[1], fav.coords[2]),
                        true,
                    ));
                }
            }

            SubmenuId::TeleportBookmarks => {
                items.push(MenuItem::option(
                    "Save Current Spot... (teleports.json)",
                    Action::OpenTextPrompt(TextPromptKind::SaveBookmarkName),
                    "Saves your current player X, Y, Z & heading into karmaStuff/teleports.json!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Delete Bookmark Mode",
                    self.bookmark_delete_mode,
                    Action::ToggleBookmarkDeleteMode,
                    "When ON, pressing Enter on a custom bookmark removes it from teleports.json!",
                    true,
                ));
                items.push(MenuItem::sep(&format!(
                    "---Custom Bookmarks ({})---",
                    self.teleport_bookmarks.len()
                )));
                if self.teleport_bookmarks.is_empty() {
                    items.push(MenuItem::tag(
                        "No Custom Bookmarks Yet",
                        "Empty".into(),
                        "Select 'Save Current Spot...' above to bookmark your exact XYZ & heading!",
                        true,
                    ));
                } else {
                    for (idx, bm) in self.teleport_bookmarks.iter().enumerate() {
                        let (label, action, desc) = if self.bookmark_delete_mode {
                            (
                                format!("[DELETE] {}", bm.name),
                                Action::DeleteTeleportBookmark(idx),
                                format!(
                                    "Remove bookmark '{}' ({:.1}, {:.1}, {:.1}) from teleports.json",
                                    bm.name, bm.x, bm.y, bm.z
                                ),
                            )
                        } else {
                            (
                                bm.name.clone(),
                                Action::TeleportToBookmark(idx),
                                format!(
                                    "Warp -> XYZ: {:.1}, {:.1}, {:.1} (Hdg {:.0} deg)",
                                    bm.x, bm.y, bm.z, bm.heading_deg
                                ),
                            )
                        };
                        items.push(MenuItem::option(&label, action, &desc, true));
                    }
                }
                let cat_lbl = self
                    .atlas_categories
                    .get(self.atlas_category_idx)
                    .map(String::as_str)
                    .unwrap_or("All");
                let matching: Vec<usize> = self
                    .atlas_locations
                    .iter()
                    .enumerate()
                    .filter(|(_, loc)| cat_lbl == "All" || loc.category.eq_ignore_ascii_case(cat_lbl))
                    .map(|(i, _)| i)
                    .collect();
                items.push(MenuItem::sep(&format!(
                    "---World Atlas ({} / {})---",
                    matching.len(),
                    self.atlas_locations.len()
                )));
                items.push(MenuItem::slider(
                    "Atlas Category",
                    cat_lbl.into(),
                    Action::CycleAtlasCategory,
                    "Filter World Atlas landmarks, interiors, beaches, clubs, airports & rooftops!",
                    true,
                ));
                if self.atlas_locations.is_empty() {
                    items.push(MenuItem::tag(
                        "World Atlas",
                        "No locations in names.json".into(),
                        "Populate locations[] in karmaStuff/names.json (Schema v6) & press Ctrl+F7 to hot-reload!",
                        true,
                    ));
                } else if matching.is_empty() {
                    items.push(MenuItem::tag(
                        "No Matching Locations",
                        "0 Found".into(),
                        "Switch Atlas Category above to browse other spots.",
                        true,
                    ));
                } else {
                    for idx in matching {
                        let loc = &self.atlas_locations[idx];
                        let desc = truncate_menu_label(
                            &if loc.desc.is_empty() {
                                format!(
                                    "{} — {:.1}, {:.1}, {:.1}",
                                    loc.category, loc.x, loc.y, loc.z
                                )
                            } else {
                                format!(
                                    "[{}] {} ({:.1}, {:.1}, {:.1})",
                                    loc.category, loc.desc, loc.x, loc.y, loc.z
                                )
                            },
                            90,
                        );
                        items.push(MenuItem::option(
                            &truncate_menu_label(&loc.name, 38),
                            Action::TeleportToAtlasLocation(idx),
                            &desc,
                            true,
                        ));
                    }
                }
            }

            _ => return None,
        }
        Some(items)
    }
}
