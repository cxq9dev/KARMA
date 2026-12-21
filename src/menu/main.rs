//! `main` menu builders (modular `src/menu/main.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_main_items(&self, sub: SubmenuId, _proxy: bool, has_trainer: bool) -> Option<Vec<MenuItem>> {
        let _ = has_trainer;
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::MainMenu => {
                #[cfg(feature = "coop-standalone")]
                {
                    items.push(MenuItem::submenu(
                        "Online",
                        SubmenuId::CoopOnline,
                        "Host or join Co-Op rooms with 1:1 shared world sync, lobbies, chat & party modes.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Settings",
                        SubmenuId::Settings,
                        "Display & 4K scale, controls, themes, appearance, sound, languages & About.",
                        true,
                    ));
                }
                #[cfg(not(feature = "coop-standalone"))]
                if self.global_search_active {
                    let hits_len = self.global_search_hits.len();
                    let query_disp = truncate_menu_label(&self.global_menu_search_query, 18);
                    items.push(MenuItem::option(
                        &format!("Search Menu: \"{query_disp}\" ({hits_len})"),
                        Action::OpenTextPrompt(TextPromptKind::GlobalMenuSearch),
                        "Type a new query to search every option across all KARMA submenus (Ctrl+F)!",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Clear Search (Back to Main Menu)",
                        Action::ClearGlobalSearch,
                        "Clears Global Menu Search and returns to the normal Main Menu.",
                        true,
                    ));
                    items.push(MenuItem::sep(&format!("---Search Results ({hits_len})---")));
                    if self.global_search_hits.is_empty() {
                        items.push(MenuItem::tag(
                            "No Matching Options",
                            "0 Found".into(),
                            "Try a shorter keyword like god, cash, weather, outfit, mission, or plate.",
                            true,
                        ));
                    } else {
                        for (idx, hit) in self.global_search_hits.iter().enumerate() {
                            let row = truncate_menu_label(
                                &format!("[{}] {}", hit.sub_title, hit.label),
                                38,
                            );
                            let desc = truncate_menu_label(
                                &format!("[{}] {}", hit.sub_title, hit.description),
                                92,
                            );
                            items.push(MenuItem::option(
                                &row,
                                Action::JumpToSearchResult(idx),
                                &desc,
                                true,
                            ));
                        }
                    }
                } else if has_trainer {
                    let fav_lbl = if self.menu_favourites.is_empty() {
                        "Favourites".to_owned()
                    } else {
                        format!("Favourites ({})", self.menu_favourites.len())
                    };
                    items.push(
                        MenuItem::option(
                            "Search",
                            Action::OpenTextPrompt(TextPromptKind::GlobalMenuSearch),
                            "Search every option across all KARMA submenus instantly (or press Ctrl+F)!",
                            true,
                        )
                        .with_tag("[Ctrl+F]"),
                    );
                    items.push(MenuItem::submenu(
                        &fav_lbl,
                        SubmenuId::Favourites,
                        "Quick-jump list of your pinned options (Tab / Y to pin any row)!",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Player",
                        SubmenuId::PlayerOptions,
                        "Health, wanted level, wardrobe, body, cash, inventory, animations & movement.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Vehicle",
                        SubmenuId::VehicleOptions,
                        "Spawn rides, customize parts & paint, tune handling, Auto-Drive & Gearbox.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Weapons",
                        SubmenuId::WeaponOptions,
                        "Weapon Locker, loadouts, ammo & combat mods, attachments & NPC weapons.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Teleport",
                        SubmenuId::TeleportOptions,
                        "Warp to waypoints [F6], landmarks, bookmarks, World Atlas & custom coords.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "World",
                        SubmenuId::WorldOptions,
                        "Time, weather, snow, traffic & peds, area cleanup, water level & missions.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Spooner",
                        SubmenuId::ObjectSpooner,
                        "Spawn, move, attach, save & load props, stunt maps and custom world scenes.",
                        true,
                    ));
                    #[cfg(feature = "coop")]
                    items.push(MenuItem::submenu(
                        "Online",
                        SubmenuId::CoopOnline,
                        "Host or join Co-Op rooms with shared world sync, lobbies, chat & party modes.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Camera",
                        SubmenuId::CameraVisuals,
                        "First-person, Photo Mode, FreeCam, Dolly Cam, visual filters & HUD.",
                        true,
                    ));
                    let ps_cnt = crate::plugins::loaded_count() + crate::scripts::list_scripts().len();
                    let ps_lbl = if ps_cnt == 0 {
                        "Plugins".to_owned()
                    } else {
                        format!("Plugins ({ps_cnt})")
                    };
                    items.push(MenuItem::submenu(
                        &ps_lbl,
                        SubmenuId::PluginsAndScripts,
                        "Load native DLL plugins (incl. optional addons) and run automation scripts.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Settings",
                        SubmenuId::Settings,
                        "Display & 4K, controls, themes, appearance, sound, languages & About.",
                        true,
                    ));
                } else {
                    let fav_lbl = if self.menu_favourites.is_empty() {
                        "Favourites".to_owned()
                    } else {
                        format!("Favourites ({})", self.menu_favourites.len())
                    };
                    items.push(
                        MenuItem::option(
                            "Search",
                            Action::OpenTextPrompt(TextPromptKind::GlobalMenuSearch),
                            "Search every option across all KARMA submenus instantly (or press Ctrl+F)!",
                            true,
                        )
                        .with_tag("[Ctrl+F]"),
                    );
                    items.push(MenuItem::submenu(
                        &fav_lbl,
                        SubmenuId::Favourites,
                        "Quick-jump list of your pinned options (saved to MenuFavourites.tsv)!",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Player",
                        SubmenuId::PlayerOptions,
                        "Health, wanted level, wardrobe, body, cash, inventory, animations & movement.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Vehicle",
                        SubmenuId::VehicleOptions,
                        "Spawn rides, customize parts & paint, tune handling, Auto-Drive & Gearbox.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Weapons",
                        SubmenuId::WeaponOptions,
                        "Weapon Locker, loadouts, ammo & combat mods, attachments & NPC weapons.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Teleport",
                        SubmenuId::TeleportOptions,
                        "Warp to waypoints [F6], landmarks, bookmarks, World Atlas & custom coords.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "World",
                        SubmenuId::WorldOptions,
                        "Time, weather, snow, traffic & peds, area cleanup, water level & missions.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Spooner",
                        SubmenuId::ObjectSpooner,
                        "Spawn, move, attach, save & load props, stunt maps and custom world scenes.",
                        true,
                    ));
                    #[cfg(feature = "coop")]
                    items.push(MenuItem::submenu(
                        "Online",
                        SubmenuId::CoopOnline,
                        "Host or join Co-Op rooms with shared world sync, lobbies, chat & party modes.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Camera",
                        SubmenuId::CameraVisuals,
                        "Live DirectX 12 screen filters, colour grading, FPS bar, clocks & crosshairs.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Visual Filters",
                        SubmenuId::VisionHax,
                        "16 live DirectX 12 screen filters + Exposure, Contrast & Saturation.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "HUD",
                        SubmenuId::HudOptions,
                        "Live FPS, stats bar, clocks, cinematic bars & custom crosshairs.",
                        true,
                    ));
                    let p_cnt = crate::plugins::loaded_count();
                    let p_lbl = if p_cnt == 0 {
                        "Plugins".to_owned()
                    } else {
                        format!("Plugins ({p_cnt})")
                    };
                    items.push(MenuItem::submenu(
                        &p_lbl,
                        SubmenuId::PluginsAndScripts,
                        "Load, reload & run native Rust DLL plugins from karmaStuff/plugins/*.dll.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Settings",
                        SubmenuId::Settings,
                        "Themes, colours, fonts, 4K scaling, sounds, controls, languages & About.",
                        true,
                    ));
                    if self.cfg.developer_mode {
                        items.push(MenuItem::submenu(
                            "Developer Tools",
                            SubmenuId::EngineTools,
                            "Live Memory Scanner, FPS Cap, PNG Screenshot, Hot-Reload & Diagnostics.",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::Favourites => {
                items.push(MenuItem::sep("---Pinned Menu Favourites---"));
                if self.menu_favourites.is_empty() {
                    items.push(MenuItem::tag(
                        "No Favourites Pinned Yet",
                        "0 Pinned".into(),
                        "Press Tab (or Y / Triangle) on any option in any submenu to pin it here!",
                        true,
                    ));
                } else {
                    // Cache built source submenus so multiple favourites from the same submenu
                    // resolve live toggle/slider/submenu states in one pass (never recursing).
                    let mut source_cache: Vec<(SubmenuId, Vec<MenuItem>)> = Vec::new();
                    for (idx, fav) in self.menu_favourites.iter().enumerate() {
                        let target_sub = SubmenuId::from_stable_key(&fav.sub_key);
                        let sub_tag = target_sub
                            .map(fav_source_tag)
                            .unwrap_or("Menu");
                        let is_grabbed = self.fav_grab_idx == Some(idx);
                        if is_grabbed {
                            let row = format_fav_label_preserving_source(
                                &format!("^v {}", fav.label),
                                sub_tag,
                                36,
                            );
                            items.push(
                                MenuItem::option(
                                    &row,
                                    Action::JumpToFavourite(idx),
                                    "Up/Dn: Move 1 | PgUp/PgDn or L1/R1: Move 10 | Space/Square/Enter: Drop & save!",
                                    true,
                                )
                                .with_tag("[MOVING]")
                                .with_fav_idx(idx),
                            );
                            continue;
                        }
                        if self.fav_reorder_mode {
                            let row = format_fav_label_preserving_source(&fav.label, sub_tag, 34);
                            items.push(
                                MenuItem::slider(
                                    &row,
                                    format!("#{} / {}", idx + 1, self.menu_favourites.len()),
                                    Action::MoveFavouriteRow(idx),
                                    "Left: Move Favourite Up | Right: Move Favourite Down | Saved instantly!",
                                    true,
                                )
                                .with_fav_idx(idx),
                            );
                            continue;
                        }

                        // Resolve live source item (exact match -> case-insensitive -> dynamic count prefix),
                        // plus direct Model Changer / Play As Animals lookup across grouped folders (`GH #150`)!
                        let live_match = target_sub
                            .filter(|&s| s != SubmenuId::Favourites)
                            .and_then(|s| {
                                let cache_idx = if let Some(pos) =
                                    source_cache.iter().position(|(k, _)| *k == s)
                                {
                                    pos
                                } else {
                                    let built = self.build_items_for(s);
                                    source_cache.push((s, built));
                                    source_cache.len() - 1
                                };
                                find_live_favourite_item(&source_cache[cache_idx].1, &fav.label)
                                    .cloned()
                                    .or_else(|| self.resolve_live_favourite_ped_or_animal(s, &fav.label))
                            });

                        if let Some(mut live) = live_match
                            && !matches!(live.action, Action::None)
                        {
                            let max_chars = match live.right {
                                ItemRight::Slider { .. } | ItemRight::Tag(_) => 34,
                                _ => 40,
                            };
                            live.label =
                                format_fav_label_preserving_source(&fav.label, sub_tag, max_chars);
                            live.fav_idx = Some(idx);
                            items.push(live);
                        } else {
                            let row = format_fav_label_preserving_source(&fav.label, sub_tag, 40);
                            items.push(
                                MenuItem::option(
                                    &row,
                                    Action::JumpToFavourite(idx),
                                    "Enter/A: Open | Tab/Y: Unpin | Space/X: Grab & reorder pinned items!",
                                    true,
                                )
                                .with_fav_idx(idx),
                            );
                        }
                    }
                }
            }

            SubmenuId::PluginsAndScripts => {
                let loaded = crate::plugins::loaded_plugins_summary();
                let scripts = crate::scripts::list_scripts();
                let running = crate::scripts::running_scripts();
                items.push(MenuItem::sep("---Plugins & Scripts---"));
                items.push(MenuItem::submenu(
                    &format!("Native Plugins ({})", loaded.len()),
                    SubmenuId::Plugins,
                    "Load & open community or optional *.dll plugins from karmaStuff/plugins/!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Macro Scripts ({})", scripts.len()),
                    SubmenuId::Scripts,
                    "Run zero-compile *.ms / *.txt automation scripts in karmaStuff/scripts/!",
                    true,
                ));
                items.push(MenuItem::sep("---Actions---"));
                items.push(MenuItem::option("Reload Plugins", Action::ReloadPlugins, "Unloads active plugins & rescans karmaStuff/plugins/*.dll live!", true));
                items.push(MenuItem::option("Reload Scripts", Action::ReloadScripts, "Rescans karmaStuff/scripts/*.ms and *.txt automation macros!", true));
                items.push(MenuItem::option(
                    &format!("Stop All Scripts ({})", running.len()),
                    Action::StopAllScripts,
                    "Immediately halts every running macro script cleanly!",
                    true,
                ));
            }

            SubmenuId::Plugins => {
                let loaded = crate::plugins::loaded_plugins_summary();
                let submenus = crate::plugins::registered_submenus();
                let errs = crate::plugins::last_load_errors();
                items.push(MenuItem::sep("---Native Plugin Host---"));
                items.push(MenuItem::option(
                    "Reload Plugins",
                    Action::ReloadPlugins,
                    "Cleanly unloads active plugins and rescans karmaStuff/plugins/*.dll live!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Unload All Plugins",
                    Action::UnloadAllPlugins,
                    "Calls karma_plugin_shutdown(), clears plugin menus & releases all plugin DLLs cleanly!",
                    true,
                ));
                items.push(MenuItem::tag(
                    "Plugins Folder",
                    "karmaStuff/plugins/".into(),
                    "Drop compiled *.dll plugins built with karma-plugin-sdk into this folder",
                    true,
                ));
                if !submenus.is_empty() {
                    items.push(MenuItem::sep(&format!("---Plugin Menus ({})---", submenus.len())));
                    for sub in submenus {
                        let desc = if sub.description.is_empty() {
                            format!("{} ({} item(s))", sub.plugin_name, sub.item_count)
                        } else {
                            format!("{} — {} ({} item(s))", sub.plugin_name, sub.description, sub.item_count)
                        };
                        items.push(MenuItem::submenu(
                            &truncate_menu_label(&sub.title, 34),
                            SubmenuId::PluginCustom(sub.id),
                            &desc,
                            true,
                        ));
                    }
                }
                items.push(MenuItem::sep(&format!("---Loaded Plugins ({})---", loaded.len())));
                if loaded.is_empty() {
                    items.push(MenuItem::tag(
                        "No Plugins Loaded",
                        "0 Active".into(),
                        "Drop native *.dll plugins into karmaStuff/plugins/ and select Reload Plugins!",
                        true,
                    ));
                } else {
                    for p in loaded {
                        items.push(MenuItem::tag(
                            &truncate_menu_label(&p.name, 26),
                            format!("v{} ({})", p.version, p.filename),
                            &format!("Author: {} | {} ({} menu(s))", p.author, p.description, p.submenu_count),
                            true,
                        ));
                    }
                }
                if !errs.is_empty() {
                    items.push(MenuItem::sep(&format!("---Load Errors ({})---", errs.len())));
                    for e in errs.iter().take(6) {
                        items.push(MenuItem::tag(
                            "Load Error",
                            truncate_menu_label(e, 26),
                            e,
                            false,
                        ));
                    }
                }
            }

            SubmenuId::PluginCustom(sub_id) => {
                let child_subs = crate::plugins::child_submenus(sub_id);
                let p_items = crate::plugins::submenu_items(sub_id);
                if child_subs.is_empty() && p_items.is_empty() {
                    items.push(MenuItem::tag(
                        "Plugin Submenu Empty",
                        "Unloaded / 0 Items".into(),
                        "Return to Plugins menu to reload plugins.",
                        true,
                    ));
                } else {
                    for child in child_subs {
                        let lbl = truncate_menu_label(&child.title, 34);
                        items.push(MenuItem::submenu(
                            &lbl,
                            SubmenuId::PluginCustom(child.id),
                            &child.description,
                            true,
                        ));
                    }
                    for it in p_items {
                        let lbl = truncate_menu_label(&it.label, 34);
                        match it.kind {
                            crate::plugins::PluginItemKindSnapshot::Action => {
                                items.push(MenuItem::option(
                                    &lbl,
                                    Action::PluginInvokeItem(it.id),
                                    &it.description,
                                    true,
                                ));
                            }
                            crate::plugins::PluginItemKindSnapshot::Toggle { enabled } => {
                                items.push(MenuItem::toggle(
                                    &lbl,
                                    enabled,
                                    Action::PluginInvokeItem(it.id),
                                    &it.description,
                                    true,
                                ));
                            }
                            crate::plugins::PluginItemKindSnapshot::Slider { value, .. } => {
                                items.push(MenuItem::slider(
                                    &lbl,
                                    format!("{value:.2}"),
                                    Action::PluginInvokeItem(it.id),
                                    &it.description,
                                    true,
                                ));
                            }
                        }
                    }
                }
            }

            SubmenuId::Scripts => {
                let running = crate::scripts::running_scripts();
                let scripts = crate::scripts::list_scripts();
                items.push(MenuItem::sep("---Macro Script Runner---"));
                items.push(MenuItem::option(
                    &format!("Reload Scripts Folder ({} Found)", scripts.len()),
                    Action::ReloadScripts,
                    "Rescans karmaStuff/scripts/*.ms and *.txt zero-compile automation macros!",
                    true,
                ));
                items.push(MenuItem::option(
                    &format!("Stop All Running Scripts ({} Active)", running.len()),
                    Action::StopAllScripts,
                    "Immediately halts every running macro script cleanly (0.00 ms idle overhead)!",
                    true,
                ));
                if !running.is_empty() {
                    items.push(MenuItem::sep("---Active Running Scripts---"));
                    for r in &running {
                        items.push(MenuItem::tag(
                            &truncate_menu_label(&r.name, 26),
                            format!("Step {}/{}", r.pc, r.total),
                            "Running non-blockingly on main simulation tick",
                            true,
                        ));
                    }
                }
                items.push(MenuItem::sep(&format!(
                    "---Available Scripts ({})---",
                    scripts.len()
                )));
                if scripts.is_empty() {
                    items.push(MenuItem::tag(
                        "No Scripts Found",
                        "karmaStuff/scripts/".into(),
                        "Drop .ms or .txt scripts into karmaStuff/scripts/ and click Reload above!",
                        true,
                    ));
                } else {
                    for (idx, sc) in scripts.iter().enumerate() {
                        let desc = truncate_menu_label(
                            &format!(
                                "Run {} ({} steps) — automation macro from karmaStuff/scripts/.",
                                sc.filename, sc.step_count
                            ),
                            90,
                        );
                        items.push(MenuItem::option(
                            &truncate_menu_label(&sc.name, 34),
                            Action::RunScript(idx),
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
