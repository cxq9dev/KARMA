//! `world` menu builders (modular `src/menu/world.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_world_items(&self, sub: SubmenuId, proxy: bool, _has_trainer: bool) -> Option<Vec<MenuItem>> {
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::WorldOptions => {
                items.push(MenuItem::submenu(
                    "Time",
                    SubmenuId::TimeOptions,
                    "World clock, pause sun, real-time sync, slow-mo & turbo speed!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Weather",
                    SubmenuId::WeatherLighting,
                    "Live weather, snow ground cover, wind & custom sky color!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Traffic & Peds",
                    SubmenuId::WorldPopulation,
                    "Traffic & ped density, Ghost Town, NPC toughness & World LOD scale!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Peds & Bodyguards",
                    SubmenuId::PedSpawner,
                    "Spawn NPCs, Armed Defenders/Attackers, Pet Companion, Wave Arena & Squad AI!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Cleanup",
                    SubmenuId::WorldCleanup,
                    "Clear nearby cars/peds/props, freeze traffic & reset world state!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Water Level",
                    SubmenuId::WaterSeaLevel,
                    "Raise or drain global sea level (-50m .. +120m) & ocean storm waves!",
                    true,
                ));
                let ml_lbl = if self.mission_catalog.is_empty() {
                    "Missions".to_owned()
                } else {
                    format!("Missions ({})", self.mission_catalog.len())
                };
                items.push(MenuItem::submenu(
                    &ml_lbl,
                    SubmenuId::MissionLauncher,
                    "Story mission launcher with chapter filter, search, shuffle & skip!",
                    true,
                ));
                items.push(MenuItem::sep("---World Actions---"));
                items.push(MenuItem::toggle(
                    "Reveal Full Map",
                    self.cfg.reveal_full_map,
                    Action::ToggleRevealFullMap,
                    "Reveals the entire Pause Map & Minimap cleanly (saved in config)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset Map Fog",
                    Action::ResetMapFogOfWar,
                    "Restores default Fog of War across the Pause Map & Minimap.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Unlock Nearby Doors",
                    Action::UnlockAndOpenNearbyDoors,
                    "Unlocks & swings open nearby doors, gates & vaults within 25m!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Unlock Doors",
                    self.auto_unlock_doors,
                    Action::ToggleAutoUnlockDoors,
                    "Continuously unlocks doors & vaults as you approach them!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Freeze World",
                    self.freeze_world_photo,
                    Action::ToggleFreezeWorldPhoto,
                    "Freezes nearby NPCs, traffic & world clock mid-action for photos!",
                    true,
                ));
            }

            SubmenuId::WorldPopulation => {
                items.push(MenuItem::sep("---Crowds & NPCs---"));
                items.push(MenuItem::toggle("Ghost Town (No NPCs)", self.disable_all_npcs, Action::ToggleDisableAllNpcs, "Zeroes pedestrian density and clears nearby roaming NPCs!", true));
                items.push(MenuItem::slider("Ped Density", format!("{:.2}x", self.ped_density), Action::AdjustPedDensity, "Live crowd density (0.00x Ghost Town - 3.00x Packed)!", true));
                items.push(MenuItem::toggle("Low Ped Density (0.15x)", self.decrease_peds, Action::ToggleDecreasePeds, "Quick shortcut setting pedestrian density to 0.15x!", true));
                items.push(MenuItem::slider("NPC Health", format!("{:.1}x", self.npc_health_mult), Action::AdjustNpcHealthMult, "Scales nearby NPC max health (1.0x - 10.0x) for longer fights!", true));
                items.push(MenuItem::option("Strip Nearby NPCs", Action::StripNearbyNpcsClothes, "Strips removable clothing off nearby world NPCs within 80m!", true));
                items.push(MenuItem::toggle("Auto-Strip NPCs", self.strip_world_npcs, Action::ToggleStripWorldNpcs, "Continuously strips removable clothing off nearby world NPCs!", true));
                let strip_g_lbl = STRIP_NPC_GENDER_MODES
                    [(self.cfg.strip_npc_gender_filter as usize).min(STRIP_NPC_GENDER_MODES.len() - 1)];
                items.push(MenuItem::slider(
                    "Strip NPCs Gender Filter",
                    strip_g_lbl.into(),
                    Action::CycleStripNpcGenderFilter,
                    "Filter which NPCs get stripped: All, Female Only, or Male Only!",
                    true,
                ));
                items.push(MenuItem::sep("---Street Traffic---"));
                items.push(MenuItem::toggle("Empty Roads (No Traffic)", self.disable_all_traffic, Action::ToggleDisableAllTraffic, "Zeroes traffic density and clears nearby NPC cars continuously!", true));
                items.push(MenuItem::slider("Traffic Density", format!("{:.2}x", self.veh_density), Action::AdjustVehDensity, "Live street traffic density (0.00x Empty - 3.00x Rush Hour)!", true));
                items.push(MenuItem::toggle("Low Traffic (0.15x)", self.decrease_vehs, Action::ToggleDecreaseVehs, "Quick shortcut setting street traffic density to 0.15x!", true));
                items.push(MenuItem::sep("---Draw Distance / LOD---"));
                items.push(MenuItem::slider("World LOD Scale", format!("{:.2}x", self.lod_scale), Action::AdjustLodScale, "Live LOD scale (0.10x Max FPS .. 1.00x Native .. 3.00x Ultra Detail)!", true));
                items.push(MenuItem::option("LOD: 0.25x Performance", Action::SetLodScalePreset(25), "Low-poly distant LODs for max FPS (reversible via 1.00x Default)!", true));
                items.push(MenuItem::option("LOD: 0.50x Low", Action::SetLodScalePreset(50), "Halves distant LOD threshold for smoother performance!", true));
                items.push(MenuItem::option("LOD: 1.00x Default", Action::SetLodScalePreset(100), "Restores standard engine LOD scale (1.00x)!", true));
                items.push(MenuItem::option("LOD: 1.75x High", Action::SetLodScalePreset(175), "Pushes high-detail 3D meshes & trees 1.75x farther out!", true));
                items.push(MenuItem::option("LOD: 2.50x Ultra", Action::SetLodScalePreset(250), "Pushes full-detail geometry & foliage 2.50x farther out!", true));
                if !proxy {
                    items.push(MenuItem::toggle("EMP Blackout", self.emp_blackout, Action::ToggleEmpBlackout, "Blackout indirect lighting across the city!", true));
                }
            }

            SubmenuId::WorldChaos => {
                items.push(MenuItem::sep("---Gravity & Explosions---"));
                items.push(MenuItem::toggle("Meteor Shower Mode", self.meteor_shower, Action::ToggleMeteorShower, "Fiery sky & ground explosions raining around the player!", true));
                items.push(MenuItem::option("Orbital Strike At Crosshair", Action::OrbitalStrikeAtCrosshair, "Fires a 5-stage cascading sky-to-ground orbital beam at your aim!", true));
                items.push(MenuItem::option("Trigger Explosion Ahead", Action::TriggerExplosionAhead, "Spawns one live fireball 16m ahead of your character!", true));
                items.push(MenuItem::toggle("Moon Gravity (0.25x)", self.moon_gravity, Action::ToggleMoonGravity, "Sets live world gravity to 0.25x low-gravity Moon physics!", true));
                items.push(MenuItem::slider("World Gravity Scale", format!("{:.2}x", self.world_gravity), Action::AdjustWorldGravity, "Live physics gravity scale (0.05x Zero-G - 2.50x Heavy Earth)!", true));
                items.push(MenuItem::option("Reset Gravity (1.00x)", Action::ResetWorldGravity, "Restores standard Earth gravity (1.00x)!", true));
                items.push(MenuItem::toggle("Black Hole Vortex (Pull In)", self.black_hole_mode, Action::ToggleBlackHole, "Swirling gravitational vortex pulling nearby cars & NPCs 18m ahead!", true));
                items.push(MenuItem::option("Force Push Shockwave", Action::ForcePushShockwave, "Blasts all nearby vehicles & NPCs radially outward & skyward!", true));
                items.push(MenuItem::sep("---Traffic & Crowd Mayhem---"));
                items.push(MenuItem::toggle("Mayhem / Aggressive Traffic", self.mayhem_traffic, Action::ToggleMayhemTraffic, "Floors nearby NPC traffic forward at high speed for street mayhem!", true));
                items.push(MenuItem::toggle("Anti-Gravity Traffic", self.anti_grav_traffic, Action::ToggleAntiGravTraffic, "Floats nearby street vehicles gently into zero-G air!", true));
                items.push(MenuItem::toggle("Rainbow Traffic Mode", self.rainbow_traffic, Action::ToggleRainbowTraffic, "Cycles vivid neon rainbow paint across nearby street cars!", true));
                items.push(MenuItem::toggle("Ped Riot Mode (All NPCs Brawl)", self.ped_riot_mode, Action::TogglePedRiot, "Turns nearby pedestrians hostile to each other in an all-out brawl!", true));
                items.push(MenuItem::option("Make Nearby Peds Surrender", Action::MakeNearbyPedsSurrender, "Orders nearby NPCs within 45m to put their hands up!", true));
                items.push(MenuItem::option("Explode Nearby Vehicles", Action::ExplodeNearbyVehicles, "Detonates fireballs at nearby NPC cars within 65m (spares yours)!", true));
                items.push(MenuItem::option("Launch Nearby Vehicles", Action::LaunchNearbyVehicles, "Launches nearby NPC cars skyward (spares your current car)!", true));
                items.push(MenuItem::option("Launch Nearby Peds Skyward", Action::LaunchNearbyPeds, "Launches nearby pedestrians +14 m/s skyward!", true));
                items.push(MenuItem::option("Launch Looked-At Car", Action::LaunchLookedAtVehicle, "Launches the exact vehicle under your crosshair skyward!", true));
                items.push(MenuItem::option("Explode Looked-At Car", Action::ExplodeLookedAtVehicle, "Detonates the exact vehicle under your crosshair!", true));
                items.push(MenuItem::toggle("Jump-Around Hydraulics", self.jump_around, Action::ToggleJumpAround, "Hydraulic lowrider bounce on your current vehicle!", true));
            }

            SubmenuId::WorldCleanup => {
                items.push(MenuItem::sep("---Clear Area---"));
                items.push(MenuItem::option("Clear Entire Area (All)", Action::ClearAreaAll, "Clears nearby NPC vehicles, peds & props in one click!", true));
                items.push(MenuItem::option("Clear Nearby Vehicles (80m)", Action::ClearNearbyVehicles, "Safely clears NPC traffic around you (keeps your car)!", true));
                items.push(MenuItem::option("Clear Nearby Peds (80m)", Action::ClearNearbyPeds, "Safely clears nearby NPCs (keeps player & bodyguards)!", true));
                items.push(MenuItem::option("Clear Nearby Props (50m)", Action::ClearNearbyProps, "Safely clears dynamic props around you!", true));
                items.push(MenuItem::sep("---Freeze / Unfreeze Nearby---"));
                items.push(MenuItem::option("Freeze Nearby Vehicles (60m)", Action::FreezeNearbyVehicles(true), "Freezes nearby NPC traffic in place (keeps your car moving)!", true));
                items.push(MenuItem::option("Unfreeze Nearby Vehicles (60m)", Action::FreezeNearbyVehicles(false), "Restores physics on frozen nearby traffic!", true));
                items.push(MenuItem::option("Freeze Nearby Peds (60m)", Action::FreezeNearbyPeds(true), "Freezes nearby pedestrians in place (spares bodyguards)!", true));
                items.push(MenuItem::option("Unfreeze Nearby Peds (60m)", Action::FreezeNearbyPeds(false), "Restores movement on frozen nearby pedestrians!", true));
                items.push(MenuItem::sep("---World Reset & Recovery---"));
                items.push(MenuItem::option("Fix / Re-Enable World Prompts", Action::FixWorldPrompts, "Fixes broken NPC/Safe/Cashier prompts & clears stuck tasks!", true));
                items.push(MenuItem::option("Enter Nearest RV Interior", Action::EnterNearestRvInterior, "Enters the nearest RV / camper walkable interior safely!", true));
                items.push(MenuItem::toggle(
                    "Pause All Cheats",
                    self.cheats_paused_snapshot.is_some(),
                    Action::TogglePauseAllCheats,
                    "Temporarily disables all active cheats (toggle OFF to restore them)!",
                    true,
                ));
                items.push(MenuItem::option("Reset Everything to Default (Vanilla)", Action::ResetAllToVanilla, "Master reset: stops ALL cheats & restores untouched vanilla state!", true));
            }

            SubmenuId::MiscOptions => {
                return Some(self.build_items_for(SubmenuId::WorldChaos));
            }

            SubmenuId::WeatherLighting => {
                items.push(MenuItem::sep("---Ground Snow & Physics---"));
                items.push(MenuItem::option(
                    "Enable Ground Snow & Physics",
                    Action::TriggerSnowWeather,
                    "Covers roads, grass & cars in snow with tire snow spray (no falling flakes).",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Ground Snow",
                    Action::ClearSnowWeather,
                    "Clears ground snow coverage and restores normal dry roads & physics.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Ground Snow Coverage",
                    format!("{}%", (self.snow_coverage * 100.0).round() as u32),
                    Action::AdjustSnowCoverage,
                    "Adjust ground snow accumulation and snow physics depth (0% Off - 100% Full).",
                    true,
                ));
                items.push(MenuItem::sep("---Weather Controls---"));
                let sel_name = self
                    .live_weathers
                    .iter()
                    .find(|w| w.id == self.engine_weather_id)
                    .map_or_else(|| format!("Weather #{}", self.engine_weather_id), |w| w.name.clone());
                items.push(MenuItem::slider(
                    "Weather",
                    sel_name,
                    Action::AdjustEngineWeatherId,
                    "Select any weather condition (Left/Right applies immediately)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Weather",
                    self.engine_weather_locked,
                    Action::ToggleEngineWeatherLock,
                    "Freezes current weather so conditions never drift automatically.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Cycle Weather",
                    Action::CycleEngineWeatherLive,
                    "Cycles to the next available weather condition immediately.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto Weather Cycle",
                    self.cfg.auto_weather_cycle,
                    Action::ToggleAutoWeatherCycle,
                    "Automatically cycles weather on a smooth timer (saved in config)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Auto Weather Interval",
                    format_weather_interval_label(self.cfg.auto_weather_interval_secs),
                    Action::AdjustAutoWeatherInterval,
                    "Time between automatic weather changes (30s to 60m; Left/Right to adjust)!",
                    true,
                ));
                items.push(MenuItem::slider("Weather / Wind Intensity", format!("{:.2}x", self.weather_intensity), Action::AdjustWeatherIntensity, "Rain and storm intensity multiplier (0.00 Calm - 2.00 Storm)!", true));
                let wind_spd_lbl = match self.wind_speed_override {
                    Some(v) => format!("{v:.0} m/s"),
                    None => "Off (Default)".into(),
                };
                items.push(MenuItem::slider("Custom Wind Speed", wind_spd_lbl, Action::AdjustWindSpeed, "Override wind speed (Off = Default, 0 Calm - 40 m/s Hurricane)!", true));
                let wind_dir_lbl = match self.wind_dir_override_deg {
                    Some(d) => format!("{:.0} deg ({})", d, wind_compass_label(d)),
                    None => "Auto (Default)".into(),
                };
                items.push(MenuItem::slider("Wind Direction", wind_dir_lbl, Action::AdjustWindDirection, "Override wind compass direction (Auto = Default, 0-345 deg)!", true));
                items.push(MenuItem::option("Full Random Weather & Wind", Action::RandomizeFullWeatherAndWind, "Randomizes Weather, Wind Speed & Wind Direction in one click!", true));
                items.push(MenuItem::sep("---Sky & Atmosphere Color---"));
                items.push(MenuItem::toggle("Custom Sky Color (Reversible)", self.sky_color_enabled, Action::ToggleSkyColor, "Custom sky, haze & cloud RGB tint (OFF restores default sky)!", true));
                let sky_preset_lbl = SKY_COLOR_PRESETS
                    .get(self.sky_color_preset_idx)
                    .map(|(nm, _)| (*nm).to_owned())
                    .unwrap_or_else(|| "Custom RGB".into());
                items.push(MenuItem::slider("Sky Color Preset", sky_preset_lbl, Action::AdjustSkyColorPreset, "Cycle vibrant atmospheric sky presets or fine-tune R/G/B below!", true));
                items.push(MenuItem::slider("Sky Red (R)", format!("{}", self.sky_color_rgb[0]), Action::AdjustSkyColorChannel(0), "Custom Sky Red intensity (0 - 255)", true));
                items.push(MenuItem::slider("Sky Green (G)", format!("{}", self.sky_color_rgb[1]), Action::AdjustSkyColorChannel(1), "Custom Sky Green intensity (0 - 255)", true));
                items.push(MenuItem::slider("Sky Blue (B)", format!("{}", self.sky_color_rgb[2]), Action::AdjustSkyColorChannel(2), "Custom Sky Blue intensity (0 - 255)", true));
                items.push(MenuItem::option("Randomize Sky Color", Action::RandomizeSkyColorNow, "Picks a vivid random RGB sky color and applies it immediately!", true));
                items.push(MenuItem::option(
                    &format!("Rescan Weathers ({})", self.live_weathers.len()),
                    Action::ScanLiveWeathers,
                    "Refreshes the list of available world weather presets.",
                    true,
                ));
                if !self.live_weathers.is_empty() {
                    items.push(MenuItem::sep("---Weather Presets---"));
                    for (idx, w) in self.live_weathers.iter().enumerate() {
                        let active = self.world.weather_prev == Some(w.id);
                        let w_slug = weather_category_slug(&w.name);
                        let desc = if self.cfg.developer_mode {
                            format!("Apply {} weather (ID #{}, {})", w.name, w.id, w.short_name)
                        } else {
                            format!("Switch world weather to {}", w.name)
                        };
                        let sub_txt = if self.cfg.developer_mode {
                            format!("Weather ID #{}  •  {}", w.id, w.short_name)
                        } else {
                            w.name.clone()
                        };
                        items.push(MenuItem::tick(
                            &w.name,
                            active,
                            Action::ApplyLiveWeather(idx),
                            &desc,
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Weather,
                            title: w.name.clone(),
                            subtitle: sub_txt,
                            badge: w_slug.to_ascii_uppercase(),
                            exact_slug: slugify(&w.name),
                            hash_hex: String::new(),
                            category_slug: w_slug.into(),
                        }));
                    }
                }
                if !proxy {
                    items.push(MenuItem::sep("---Mood Presets---"));
                    for (idx, p) in LIGHTING_PRESETS.iter().enumerate() {
                        let w_slug = weather_category_slug(p.name);
                        items.push(MenuItem::tick(
                            p.name,
                            self.active_lighting_preset == Some(idx) && !self.emp_blackout,
                            Action::ApplyLightingPreset(idx),
                            p.desc,
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Weather,
                            title: p.name.to_owned(),
                            subtitle: p.desc.to_owned(),
                            badge: "LIGHTING".into(),
                            exact_slug: slugify(p.name),
                            hash_hex: String::new(),
                            category_slug: w_slug.into(),
                        }));
                    }
                    items.push(MenuItem::sep("---Ambient GI & SSAO---"));
                    items.push(MenuItem::slider("Ambient Brightness", format!("{:.2}", self.ambient_level), Action::AdjustAmbientLevel, "Indirect diffuse bounce brightness", true));
                    items.push(MenuItem::submenu("Ambient Sky Tint", SubmenuId::WeatherTint, "R/G/B sky light colour with swatch preview", true)
                        .with_preview(Rgba::new(self.ambient_tint[0], self.ambient_tint[1], self.ambient_tint[2], 255)));
                    items.push(MenuItem::slider("SSAO Strength", format!("{:.2}", self.ssao_strength), Action::AdjustSsaoStrength, "Screen-space crease shadow intensity", true));
                    items.push(MenuItem::slider("SSAO Radius", format!("{:.2} m", self.ssao_radius), Action::AdjustSsaoRadius, "World-space ambient occlusion radius", true));
                    items.push(MenuItem::toggle("Hemisphere Bounce", self.ambient_hemi, Action::ToggleAmbientHemi, "View-normal sky/ground lighting modulation", true));
                    items.push(MenuItem::toggle("EMP / Blackout", self.emp_blackout, Action::ToggleEmpBlackout, "Drops indirect GI light to pitch-black 0.00", true));
                    items.push(MenuItem::option("Reset Lighting", Action::ResetLighting, "Restore default balanced cinematic lighting", true));
                }
            }

            SubmenuId::WeatherTint => {
                let preview = Rgba::new(self.ambient_tint[0], self.ambient_tint[1], self.ambient_tint[2], 255);
                items.push(MenuItem::slider("Red", format!("{}", self.ambient_tint[0]), Action::AdjustAmbientR, "Ambient red channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::slider("Green", format!("{}", self.ambient_tint[1]), Action::AdjustAmbientG, "Ambient green channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::slider("Blue", format!("{}", self.ambient_tint[2]), Action::AdjustAmbientB, "Ambient blue channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::sep("---Presets---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let active = self.ambient_tint == *rgb;
                    items.push(MenuItem::tick(
                        name,
                        active,
                        Action::ApplyAmbientTintPreset(idx),
                        "Apply sky bounce colour tint",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
            }

            SubmenuId::TimeOptions => {
                const DAY_SPEEDS: &[&str] = &["Normal (5s/min)", "Slow (15s/min)", "Real-Time (1:1)", "Fast (1s/min)", "Timelapse (150ms/min)"];
                items.push(MenuItem::sep("---World Clock---"));
                items.push(MenuItem::slider("Hour", format!("{:02}", self.time_hour), Action::AdjustTimeHour, "Set world hour immediately (00 - 23).", true));
                items.push(MenuItem::slider("Minute", format!("{:02}", self.time_minute), Action::AdjustTimeMinute, "Set world minute immediately (00 - 59).", true));
                items.push(MenuItem::toggle("Pause Clock", self.time_paused, Action::TogglePauseClock, "Freeze or resume the sun and world clock.", true));
                items.push(MenuItem::toggle("Sync With System", self.time_sync_system, Action::ToggleSyncClock, "Syncs world time and sky to your PC clock.", true));
                items.push(MenuItem::slider("Day Cycle Speed", DAY_SPEEDS[self.clock_speed_idx % DAY_SPEEDS.len()].into(), Action::CycleDayCycleSpeed, "Adjusts how fast in-game minutes pass.", true));
                items.push(MenuItem::sep("---Quick Time Presets---"));
                items.push(MenuItem::option("Morning (07:00)", Action::ApplyTimePreset(7, 0), "Jump straight to bright morning light (07:00).", true));
                items.push(MenuItem::option("Noon (12:00)", Action::ApplyTimePreset(12, 0), "Jump straight to midday high noon (12:00).", true));
                items.push(MenuItem::option("Sunset (19:00)", Action::ApplyTimePreset(19, 0), "Jump straight to golden hour sunset (19:00).", true));
                items.push(MenuItem::option("Midnight (00:00)", Action::ApplyTimePreset(0, 0), "Jump straight to midnight night sky (00:00).", true));
                let w9t = hook::wave9_status();
                items.push(MenuItem::sep("---Time Scale (Slow-Mo / Fast-Mo)---"));
                items.push(MenuItem::slider(
                    "World Time Scale",
                    format!("{:.2}x (Live {:.2}x)", self.world_time_scale, w9t.time_scale),
                    Action::AdjustWorldTimeScale,
                    "Adjust world speed (0.10x Slow-Mo .. 1.00x Normal .. 2.00x Fast-Mo)!",
                    true,
                ));
                items.push(MenuItem::option("0.25x Bullet Time", Action::ApplyWorldTimeScalePreset(25), "Quarter-speed Bullet Time slow motion!", true));
                items.push(MenuItem::option("0.50x Cinematic Slow-Mo", Action::ApplyWorldTimeScalePreset(50), "Half-speed slow motion!", true));
                items.push(MenuItem::option("1.00x Normal Speed (Reset)", Action::ApplyWorldTimeScalePreset(100), "Restores 1.00x normal time scale!", true));
                items.push(MenuItem::option("1.50x Fast-Mo", Action::ApplyWorldTimeScalePreset(150), "1.50x sped-up world time!", true));
                items.push(MenuItem::option("2.00x Turbo Speed", Action::ApplyWorldTimeScalePreset(200), "2.00x maximum Fast-Mo world time!", true));
                items.push(MenuItem::toggle(
                    "Disable Cinematic Slow-Mo Cams",
                    self.disable_cinematic_slowmo,
                    Action::ToggleDisableCinematicSlowmo,
                    "Blocks unwanted death, arrest, crash & shootout slow-motion at 1.00x!",
                    true,
                ));
                if !proxy {
                    items.push(MenuItem::sep("---Game Speed---"));
                    items.push(MenuItem::slider("Game Speed", format!("{:.2}x", self.timescale), Action::AdjustGameSpeed, "Overall game speed multiplier (0.15x - 3.00x)", true));
                    items.push(MenuItem::toggle("Bullet Time On Aim", self.bullet_time_on_aim, Action::ToggleBulletTimeOnAim, "Slows game speed automatically while holding LT / Right-Click", true));
                    items.push(MenuItem::slider("Bullet Time Scale", format!("{:.2}x", self.bullet_time_scale), Action::AdjustBulletTimeScale, "Target timescale while aiming (0.15x - 0.75x)", true));
                    items.push(MenuItem::option("Reset Game Speed", Action::ResetGameSpeed, "Restore normal 1.00x real-time speed", true));
                }
            }

            SubmenuId::WaterSeaLevel => {
                const SEA_STATES: [(&str, i32); 6] = [
                    ("Default (-1)", -1),
                    ("Calm (0)", 0),
                    ("Light (2)", 2),
                    ("Choppy (5)", 5),
                    ("Storm (8)", 8),
                    ("Hurricane (12)", 12),
                ];
                let (wave_lbl, _) = SEA_STATES[self.water_sea_state_idx % SEA_STATES.len()];
                items.push(MenuItem::sep("---Global Sea Level---"));
                items.push(MenuItem::slider(
                    "Sea Level Offset (m)",
                    format!("{:+.1} m", self.sea_level_offset),
                    Action::AdjustSeaLevelOffset,
                    "Adjust global ocean & water quad height (-50.0 m .. +120.0 m, auto-restores on Reset/Unload)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Ocean Wave / Sea State",
                    wave_lbl.into(),
                    Action::CycleWaterSeaState,
                    "Override live ocean wave simulation intensity (-1 Default, 0 Calm .. 12 Hurricane)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset Normal Water & Sea Level",
                    Action::ResetWaterAndSeaLevel,
                    "Restores exact snapshotted original water quad heights and default ocean wave state!",
                    true,
                ));
                items.push(MenuItem::sep("---Flood & Drain Presets---"));
                items.push(MenuItem::option("Normal Sea Level (0 m)", Action::SetSeaLevelPreset(0), "Restores baseline sea level (+0.0 m)", true));
                items.push(MenuItem::option("Ankle Flood (+3 m)", Action::SetSeaLevelPreset(3), "Raises sea level +3.0 m onto low coastal roads", true));
                items.push(MenuItem::option("Street Flood (+8 m)", Action::SetSeaLevelPreset(8), "Submerges downtown streets & beaches (+8.0 m)", true));
                items.push(MenuItem::option("Rooftop Flood (+25 m)", Action::SetSeaLevelPreset(25), "Floods multi-story buildings & overpasses (+25.0 m)", true));
                items.push(MenuItem::option("Atlantis Deep Flood (+60 m)", Action::SetSeaLevelPreset(60), "Extreme city-wide ocean flood (+60.0 m)", true));
                items.push(MenuItem::option("Drain Ocean (-50 m)", Action::SetSeaLevelPreset(-50), "Drops ocean level -50.0 m to explore the dry seabed!", true));
            }

            SubmenuId::ZombieApocalypse => {
                let st = hook::wave2_status();
                items.push(MenuItem::sep("---Zombie Apocalypse Mode---"));
                items.push(MenuItem::toggle(
                    "Zombie Apocalypse Mode",
                    self.zombie_apocalypse_mode,
                    Action::ToggleZombieApocalypse,
                    "Disables cops & turns nearby NPCs into bloodied bare-handed melee zombies chasing you!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Spawn Zombie Horde (5)",
                    Action::SpawnZombieHorde,
                    "Spawns a staggered 5-zombie melee horde around you!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Zombie Horde",
                    Action::ClearZombieHorde,
                    "Destroys spawned horde zombies and resets conversion tracking",
                    true,
                ));
                items.push(MenuItem::sep("---Live Outbreak Status---"));
                items.push(MenuItem::tag(
                    "Spawned Horde / Converted",
                    format!("{} / {}", st.zombie_horde_count, st.zombie_converted_count),
                    "Active spawned horde members and converted nearby world NPCs",
                    true,
                ));
            }

            SubmenuId::MissionLauncher => {
                let st = hook::wave5_status();
                let status_tag = if (st.replay_flags & 1) != 0 {
                    if st.active_mission_hash != 0 {
                        format!("Replay LIVE (0x{:08X})", st.active_mission_hash)
                    } else {
                        "Replay Sandbox LIVE".into()
                    }
                } else if st.replay_stage > 0 {
                    format!("Launching Replay (Stage {}/7)...", st.replay_stage)
                } else if st.pending_mission_hash != 0 {
                    format!(
                        "Streaming 0x{:08X} (slot {})",
                        st.pending_mission_hash, st.pending_mission_stream_idx
                    )
                } else if st.mission_active {
                    if st.active_mission_hash != 0 {
                        format!("Active (0x{:08X})", st.active_mission_hash)
                    } else {
                        "Active".into()
                    }
                } else {
                    "Idle".into()
                };
                let pool_len = if !self.filtered_mission_indices.is_empty() {
                    self.filtered_mission_indices.len()
                } else {
                    self.mission_catalog.len()
                };
                let bag_rem = self.mission_shuffle_bag.remaining(pool_len);
                let chapter_lbl = self
                    .mission_chapters
                    .get(self.mission_chapter_idx)
                    .map(String::as_str)
                    .unwrap_or("All");

                items.push(MenuItem::sep("---Active Mission Controls (Live Pause Channel)---"));
                items.push(MenuItem::option(
                    "Skip Current Mission Stage / Checkpoint",
                    Action::DispatchPauseMissionAction(0),
                    "Dispatches the official Pause Menu Skip Stage event on the always-subscribed Pause channel!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restart Current Mission Stage",
                    Action::DispatchPauseMissionAction(1),
                    "Dispatches the official Pause Menu Restart Stage / Retry Checkpoint event!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restart Current Mission",
                    Action::DispatchPauseMissionAction(2),
                    "Dispatches the official Pause Menu Restart Mission event cleanly!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Quit Active Mission (Clean Exit)",
                    Action::DispatchPauseMissionAction(3),
                    "Dispatches the official Pause Menu Quit Mission event so the story controller exits cleanly!",
                    true,
                ));
                items.push(MenuItem::sep("---Live Mission Control (Async)---"));
                items.push(MenuItem::tag(
                    "Mission Status",
                    status_tag,
                    "Live mission active flag & non-blocking script stream progress (zero freeze)!",
                    true,
                ));
                let w6 = hook::wave6_status();
                items.push(MenuItem::tag(
                    "Replay Telemetry",
                    format!(
                        "stage:{}|err:{}|ret:{}|ok:{}",
                        st.replay_stage,
                        st.replay_err_code,
                        st.ui_replay_ret,
                        st.missions_launched_ok
                    ),
                    "",
                    true,
                ));
                items.push(MenuItem::tag(
                    "Pause Events",
                    format!(
                        "pause:{}|prog:{}|last:{}|ret:{}",
                        w6.pause_channel_subscribed,
                        w6.progress_channel_subscribed,
                        w6.last_pause_mission_action,
                        w6.last_pause_mission_ret
                    ),
                    "",
                    true,
                ));
                items.push(MenuItem::option(
                    &format!("Launch Next Shuffled Mission (Bag: {bag_rem}/{pool_len})"),
                    Action::LaunchNextShuffledMission,
                    "Draws a non-repeating random mission from active filter and launches Story Replay!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Abort / Exit Active Mission Replay",
                    Action::AbortActiveMission,
                    "Cancels pending launch, closes Pause UI & cleanly exits active Replay or script!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Refresh Mission Status",
                    Action::RefreshMissionStatus,
                    "Polls read-only active mission script hash immediately (zero autosave side effects!)",
                    true,
                ));
                if self.cfg.developer_mode {
                    items.push(MenuItem::option(
                        "Dump Script Store Diagnostics",
                        Action::DumpScriptStoreDiag,
                        "Writes read-only script store hashes & active threads to script_store_dump.txt",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Filter & Search---"));
                items.push(MenuItem::slider(
                    "Chapter Filter",
                    chapter_lbl.to_owned(),
                    Action::CycleMissionChapter,
                    "Filter missions by chapter (dynamically loaded from external Schema v3 names.json)",
                    true,
                ));
                let search_lbl = if self.mission_search.is_empty() {
                    "Search Missions...".into()
                } else {
                    format!("Search: \"{}\"", self.mission_search)
                };
                items.push(MenuItem::option(
                    &search_lbl,
                    Action::OpenTextPrompt(TextPromptKind::MissionSearch),
                    "Filter missions by title, chapter, description, or 32-bit hex script hash",
                    true,
                ));
                if !self.mission_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Mission Search",
                        Action::ClearMissionSearch,
                        "Clears active mission text search filter",
                        true,
                    ));
                }
                items.push(MenuItem::sep(&format!(
                    "---Missions ({} / {})---",
                    self.filtered_mission_indices.len(),
                    self.mission_catalog.len()
                )));
                if self.mission_catalog.is_empty() {
                    items.push(MenuItem::tag(
                        "No Missions Loaded",
                        "Schema v3 names.json".into(),
                        "Place names.json in karmaStuff/ and press Ctrl+F7 to populate Mission Launcher!",
                        true,
                    ));
                } else if self.filtered_mission_indices.is_empty() {
                    items.push(MenuItem::tag(
                        "No Matching Missions",
                        "Clear Filter".into(),
                        "No missions matched the current chapter or search text",
                        true,
                    ));
                } else {
                    for &orig_idx in &self.filtered_mission_indices {
                        if let Some(m) = self.mission_catalog.get(orig_idx) {
                            let is_ft = m.description.contains("[Free-Roam Tutorial]")
                                || m.name.starts_with("FT_");
                            let is_non_replay = m.description.contains("[Non-Replayable Scene]");
                            let desc = truncate_menu_label(
                                &if m.description.is_empty() {
                                    if is_ft {
                                        format!(
                                            "[Free-Roam Tutorial] Seamless in-world tutorial trigger [0x{:08X}]",
                                            m.script_hash
                                        )
                                    } else {
                                        format!(
                                            "Async stream & launch mission script 0x{:08X}",
                                            m.script_hash
                                        )
                                    }
                                } else if is_ft && !m.description.contains("[Free-Roam Tutorial]") {
                                    format!(
                                        "[Free-Roam Tutorial] {} [0x{:08X}]",
                                        m.description, m.script_hash
                                    )
                                } else {
                                    format!("{} [0x{:08X}]", m.description, m.script_hash)
                                },
                                90,
                            );
                            let mut item = MenuItem::option(
                                &format!("[{}] {}", m.chapter, m.name),
                                Action::LaunchCatalogMission(orig_idx),
                                &desc,
                                true,
                            );
                            if is_ft {
                                item = item.with_tag("Free-Roam");
                            } else if is_non_replay {
                                item = item.with_tag("Story Only");
                            }
                            items.push(item);
                        }
                    }
                }
            }

            SubmenuId::Rainbomizer => {
                let rand_hud = hook::timed_randomizer_hud_snapshot();
                let rand_iv = TIMED_RANDOMIZER_INTERVALS
                    [self.timed_randomizer_interval_idx % TIMED_RANDOMIZER_INTERVALS.len()];
                let full_rainbo_on = self.rainbo_traffic_on
                    && self.rainbo_peds_on
                    && self.rainbo_traffic_colors
                    && self.rainbo_npc_outfits
                    && self.rainbo_sky_on;
                items.push(MenuItem::submenu(
                    "Chaos Randomizer (RAM-Safe)",
                    SubmenuId::ChaosRandomizer,
                    "Random street cars, NPC/cop weapons, police swaps & mission shuffle!",
                    true,
                ));
                items.push(MenuItem::sep("---Master & Timed Chaos Events---"));
                items.push(MenuItem::toggle(
                    "Full Rainbomizer (All ON / OFF)",
                    full_rainbo_on,
                    Action::ToggleFullRainbomizerAll,
                    "1-click toggles Traffic, Peds, Colors, NPC Outfits & Sky Cycle together!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Timed Randomizer Events",
                    self.timed_randomizer_on,
                    Action::ToggleTimedRandomizer,
                    "Triggers 20 RAM-safe reversible chaos effects on a timer with auto-revert!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Randomizer Event Interval",
                    format!("{rand_iv}s"),
                    Action::CycleTimedRandomizerInterval,
                    "Seconds between Timed Randomizer events (10s / 15s / 20s / 30s / 45s / 60s)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Trigger Random Event Now",
                    Action::TriggerTimedRandomizerNow,
                    "Immediately rolls & triggers one of the 20 RAM-safe reversible chaos effects!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Show Randomizer Countdown Bar",
                    self.timed_randomizer_show_bar,
                    Action::ToggleTimedRandomizerHudBar,
                    "Sleek top-center neon countdown progress bar while Timed Randomizer is active!",
                    true,
                ));
                items.push(MenuItem::tag(
                    "Last Randomizer Event",
                    if rand_hud.total_triggered > 0 {
                        format!("#{} {}", rand_hud.total_triggered, rand_hud.last_effect_name)
                    } else {
                        "Ready".to_owned()
                    },
                    "Most recently rolled Timed Randomizer effect & active reversible timer count!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Randomize Weapon on Every Shot",
                    self.random_wep_on_shot,
                    Action::ToggleRandomWeaponOnShot,
                    "Swaps to a random catalog weapon every time you fire a shot (0.00 ms when OFF)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Randomize Current Vehicle (Mods+Paint)",
                    Action::RandomizeCurrentVehicleNow,
                    "Rolls random paints, neon, license plate & available LSC body/tuning mods!",
                    true,
                ));
                items.push(MenuItem::sep("---Ambient World Rainbomizer---"));
                items.push(MenuItem::toggle(
                    "Ambient Traffic Vehicle Rainbomizer",
                    self.rainbo_traffic_on,
                    Action::ToggleRainboTraffic,
                    "Randomizes spawning road & parked vehicles using loaded models (0 extra RAM)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Traffic Chaos: Include Boats & Aircraft",
                    self.rainbo_traffic_all,
                    Action::ToggleRainboTrafficAll,
                    "OFF: road vehicles only (no deadlocks). ON: allows loaded boats, choppers & planes!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Ambient Ped & Driver Rainbomizer",
                    self.rainbo_peds_on,
                    Action::ToggleRainboPeds,
                    "Randomizes street peds, scenario NPCs & drivers using loaded models (no leads)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Street Peds: Include Animals",
                    self.rainbo_peds_animals,
                    Action::ToggleRainboPedsAnimals,
                    "Allows loaded animals on sidewalks while keeping vehicle drivers human-only!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Randomize Ambient Traffic Colors",
                    self.rainbo_traffic_colors,
                    Action::ToggleRainboTrafficColors,
                    "Splashes vivid random HSV paint colors onto newly-seen ambient street vehicles!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "In-Place World Swap (Continuous)",
                    self.rainbo_in_place_on,
                    Action::ToggleRainboInPlace,
                    "Randomizes nearby street NPCs (skips occupied cars while spawn hooks are ON)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Swap Existing Street Cars (Opt-In)",
                    self.rainbo_existing_cars,
                    Action::ToggleRainboExistingCars,
                    "OFF (default): never ejects drivers from existing cars while traffic hooks are ON!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Randomize Street NPC Outfits",
                    self.rainbo_npc_outfits,
                    Action::ToggleRainboNpcOutfits,
                    "Randomizes nearby street NPC clothing, hair & gear without interrupting them!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Random Sky Color (Rainbomizer)",
                    self.rainbo_sky_on,
                    Action::ToggleRainboSky,
                    "Cycles vivid random atmospheric sky colors every ~4s (OFF restores vanilla sky)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Randomize Weather & Wind Now",
                    Action::RandomizeFullWeatherAndWind,
                    "Randomizes live Weather, Wind Speed & Wind Direction in one click!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Randomize Player & Outfit",
                    Action::RainboRandomizePlayerAndOutfit,
                    "1-click swaps your character to a random human ped & rolls a random outfit!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Randomize Current Street Now",
                    Action::RainboSwapStreetNow,
                    "Instantly randomizes nearby street NPCs (and cars if Swap Existing Cars is ON)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Disable All & Restore Original Callsites",
                    Action::StopAllRainbomizer,
                    "Stops all Rainbomizer toggles, frees model pins & restores original engine bytes!",
                    true,
                ));
            }

            SubmenuId::ChaosRandomizer => {
                const INTERVAL_LABELS: [&str; 4] = [
                    "Fast (60 ticks)",
                    "Normal (90 ticks)",
                    "Relaxed (150 ticks)",
                    "Slow (240 ticks)",
                ];
                let rand_hud = hook::timed_randomizer_hud_snapshot();
                let rand_iv = TIMED_RANDOMIZER_INTERVALS
                    [self.timed_randomizer_interval_idx % TIMED_RANDOMIZER_INTERVALS.len()];
                items.push(MenuItem::sep("---Timed Randomizer Events (Chaos Timer)---"));
                items.push(MenuItem::toggle(
                    "Timed Randomizer Events",
                    self.timed_randomizer_on,
                    Action::ToggleTimedRandomizer,
                    "Triggers 20 RAM-safe reversible chaos effects on a timer with auto-revert!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Randomizer Event Interval",
                    format!("{rand_iv}s"),
                    Action::CycleTimedRandomizerInterval,
                    "Seconds between Timed Randomizer events (10s / 15s / 20s / 30s / 45s / 60s)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Trigger Random Event Now",
                    Action::TriggerTimedRandomizerNow,
                    "Immediately rolls & triggers one of the 20 RAM-safe reversible chaos effects!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Show Randomizer Countdown Bar",
                    self.timed_randomizer_show_bar,
                    Action::ToggleTimedRandomizerHudBar,
                    "Sleek top-center neon countdown progress bar while Timed Randomizer is active!",
                    true,
                ));
                items.push(MenuItem::tag(
                    "Last Randomizer Event",
                    if rand_hud.total_triggered > 0 {
                        format!("#{} {}", rand_hud.total_triggered, rand_hud.last_effect_name)
                    } else {
                        "Ready".to_owned()
                    },
                    "Most recently rolled Timed Randomizer effect & active reversible timer count!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Randomize Weapon on Every Shot",
                    self.random_wep_on_shot,
                    Action::ToggleRandomWeaponOnShot,
                    "Swaps to a random catalog weapon every time you fire a shot (0.00 ms when OFF)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Randomize Current Vehicle (Mods+Paint)",
                    Action::RandomizeCurrentVehicleNow,
                    "Rolls random paints, neon, license plate & available LSC body/tuning mods!",
                    true,
                ));
                items.push(MenuItem::sep("---RAM-Safe Chaos Randomizer---"));
                items.push(MenuItem::toggle(
                    "Chaos Randomizer (Master Toggle)",
                    self.chaos_master,
                    Action::ToggleChaosMaster,
                    "Master switch: ON enables Street Cars, NPC Weapons & Police Swaps; OFF stops all!",
                    true,
                ));
                items.push(MenuItem::sep("---Vehicle Chaos (Max 6 Active)---"));
                items.push(MenuItem::toggle(
                    "Random Street Vehicles + Paint",
                    self.chaos_street_vehs,
                    Action::ToggleChaosStreetVehs,
                    "Spawns random painted vehicles (capped at 6 active to protect VRAM)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Street Vehicle Spawn Interval",
                    INTERVAL_LABELS[self.chaos_street_interval_idx % INTERVAL_LABELS.len()].to_owned(),
                    Action::CycleChaosStreetInterval,
                    "Ticks between chaos vehicle spawns/repaints (60..240 ticks)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Spawn Chaos Street Vehicle Now",
                    Action::TriggerChaosStreetVehNow,
                    "Spawns one random painted vehicle (evicting oldest chaos vehicle if ring == 6)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Random Police Vehicles",
                    self.chaos_police_vehs,
                    Action::ToggleChaosPoliceVehs,
                    "Detects nearby police/siren vehicles and swaps them with chaos variants (<= 6 ring)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Chaos-Swap Police Vehicles Now",
                    Action::TriggerChaosPoliceSwapNow,
                    "Immediately scans nearby police/siren vehicles for chaos repaint & replacement!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Chaos Vehicles & Reset",
                    Action::ClearChaosVehiclesAndReset,
                    "Disables all chaos loops, destroys all tracked chaos vehicles, and resets NPC armed ring!",
                    true,
                ));
                items.push(MenuItem::sep("---NPC & Mission Chaos---"));
                items.push(MenuItem::toggle(
                    "Random NPC & Cop Weapons",
                    self.chaos_npc_weapons,
                    Action::ToggleChaosNpcWeapons,
                    "Arms nearby human NPCs & cops with random catalog weapons (animals skipped)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Arm Nearby NPCs & Cops Now",
                    Action::TriggerChaosNpcWeaponsNow,
                    "Immediately assigns random weapons to up to 3 nearby unarmed human NPCs/cops!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Shuffle Next Mission on Completion",
                    self.chaos_auto_mission,
                    Action::ToggleChaosAutoMission,
                    "Watches mission completion and asynchronously launches the next shuffled mission!",
                    true,
                ));
            }

            _ => return None,
        }
        Some(items)
    }
}
