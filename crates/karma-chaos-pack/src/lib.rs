//! Official Optional **Chaos & Fun Pack** Addon (`karma_chaos_pack.dll`) for KARMA DX12.
//!
//! Pure-MIT cleanroom native plugin built exclusively on `karma-plugin-sdk` v4 (zero raw RVAs).
//! Drop `karma_chaos_pack.dll` into `karmaStuff/plugins/` (or opt in via `Install-KARMA.cmd`)
//! to unlock Superpowers, Chaos Weapons, Vehicle Chaos, World Chaos & Rainbomizer under:
//!   `Main Menu -> Plugins -> Chaos & Fun Pack`

use karma_plugin_sdk::{MenuHandle, PluginContext, define_karma_plugin};

fn add_feature_toggle(
    menu: &MenuHandle,
    ctx: PluginContext,
    label: &'static str,
    desc: &'static str,
    feature_key: &'static str,
) {
    menu.on_toggle(label, desc, false, move |enabled| {
        let ok = ctx.set_trainer_feature(feature_key, enabled);
        if ok {
            let state = if enabled { "ON" } else { "OFF" };
            ctx.notify("Chaos & Fun Pack", label, &format!("{label} {state}"));
        } else {
            ctx.notify(
                "Chaos & Fun Pack",
                "Requires Trainer Host",
                "Load this addon with KARMA Trainer (SDK v4) to use Chaos features.",
            );
        }
    });
}

fn add_chaos_action(
    menu: &MenuHandle,
    ctx: PluginContext,
    label: &'static str,
    desc: &'static str,
    action_key: &'static str,
    arg_f32: f32,
) {
    menu.on_action(label, desc, move || {
        let ok = ctx.invoke_trainer_action(action_key, arg_f32);
        if ok {
            ctx.notify("Chaos & Fun Pack", label, "Triggered!");
        } else {
            ctx.notify(
                "Chaos & Fun Pack",
                "Requires Trainer Host",
                "Load this addon with KARMA Trainer (SDK v4) to use Chaos features.",
            );
        }
    });
}

fn on_init(ctx: PluginContext) -> Result<(), String> {
    if !ctx.has_v4() {
        ctx.log_warn("Chaos & Fun Pack requires KARMA Plugin SDK v4 or newer.");
        return Err("Host plugin API version < 4".to_owned());
    }

    let root = ctx
        .register_submenu(
            "Chaos & Fun Pack",
            "Optional superpowers, chaos weapons, vehicle stunts, world chaos & Rainbomizer.",
        )
        .ok_or_else(|| "Failed to register Chaos & Fun Pack submenu".to_owned())?;

    // 1. Superpowers
    if let Some(sub) = root.register_child_submenu(
        "Superpowers",
        "Super Jump, Breathe Fire, Telekinesis, Hulk Slam, Animal Ride & shockwaves.",
    ) {
        add_feature_toggle(&sub, ctx, "Super Jump", "Leap sky-high over buildings and streets.", "super_jump");
        add_feature_toggle(&sub, ctx, "Breathe Fire", "Blast flames forward on command.", "fire_breath");
        add_feature_toggle(&sub, ctx, "Ghost Rider", "Flaming aura around player and vehicle.", "ghost_rider");
        add_feature_toggle(&sub, ctx, "Forcefield", "Repel nearby pedestrians and vehicles away.", "forcefield");
        add_feature_toggle(&sub, ctx, "Super Punch", "Launch targets flying with every punch.", "super_punch");
        add_feature_toggle(&sub, ctx, "Explosive Melee", "Detonate explosions on melee impact.", "explosive_melee");
        add_feature_toggle(&sub, ctx, "Telekinesis", "Lift and throw nearby objects with RMB / LT.", "telekinesis");
        add_feature_toggle(&sub, ctx, "Hulk Ground Slam", "Shockwave slam on hard landings.", "hulk_slam");
        add_feature_toggle(&sub, ctx, "Grapple Pull", "Reel yourself or targets across streets.", "grapple_pull");
        add_feature_toggle(&sub, ctx, "Animal Ride", "Mount and ride the nearest animal.", "animal_ride");
        add_feature_toggle(&sub, ctx, "Drunk Mode", "Classic wobbly ragdoll walk & camera sway.", "drunk_mode");
        add_chaos_action(&sub, ctx, "Force Push Shockwave", "Blast everything around you outward.", "force_push_shockwave", 45.0);
        add_chaos_action(&sub, ctx, "Ragdoll Launch", "Fling your character into instant ragdoll.", "ragdoll_launch", 0.0);
        add_chaos_action(&sub, ctx, "Skyfall", "Launch high into the sky for a freefall drop.", "skyfall", 0.0);
    }

    // 2. Chaos Weapons
    if let Some(sub) = root.register_child_submenu(
        "Chaos Weapons",
        "Gravity Gun, Vehicle Launch Gun, Portal Gun, Rope Tether & Orbital Strike.",
    ) {
        add_feature_toggle(&sub, ctx, "Gravity Gun", "Grab and fling vehicles or peds with aim.", "gravity_gun");
        add_feature_toggle(&sub, ctx, "Vehicle Launch Gun", "Fire flying vehicles straight from your barrel.", "veh_launch_gun");
        add_chaos_action(&sub, ctx, "Clear Launched Vehicles", "Delete vehicles spawned by Vehicle Launch Gun.", "clear_launched_vehicles", 0.0);
        add_feature_toggle(&sub, ctx, "Portal Gun", "Walk through linked Entry & Exit portals.", "portal_gun");
        add_chaos_action(&sub, ctx, "Drop Entry Portal (A)", "Place Portal A at your current spot.", "drop_portal", 0.0);
        add_chaos_action(&sub, ctx, "Drop Exit Portal (B)", "Place Portal B at your current spot.", "drop_portal", 1.0);
        add_feature_toggle(&sub, ctx, "Rope Tether", "Attach elastic tethers between shot targets.", "rope_tether");
        add_feature_toggle(&sub, ctx, "Triggerbot", "Auto-fire when crosshair sweeps an enemy.", "triggerbot");
        add_feature_toggle(&sub, ctx, "Tranquilizer Rounds", "Knock out shot targets non-lethally.", "tranq_rounds");
        add_feature_toggle(&sub, ctx, "Fire Ammo", "Ignite anything your bullets hit.", "fire_ammo");
        add_feature_toggle(&sub, ctx, "Random Weapon on Shot", "Swap to a random weapon after every shot.", "random_weapon_on_shot");
        add_chaos_action(&sub, ctx, "Orbital Strike", "Call down a massive blast at your crosshair.", "orbital_strike", 0.0);
    }

    // 3. Vehicle Chaos
    if let Some(sub) = root.register_child_submenu(
        "Vehicle Chaos",
        "Horn Boost, Car Fly, Car Jump, Drive on Water, Ramp Plow & Vehicle Weapons.",
    ) {
        add_feature_toggle(&sub, ctx, "Horn Boost", "Hold horn for instant forward rocket boost.", "horn_boost");
        add_feature_toggle(&sub, ctx, "Car Fly", "Fly your vehicle freely through the sky.", "car_fly");
        add_feature_toggle(&sub, ctx, "Car Jump", "Hop your vehicle vertically on demand.", "car_jump");
        add_feature_toggle(&sub, ctx, "Drive on Water", "Cruise smoothly across lakes and oceans.", "drive_on_water");
        add_feature_toggle(&sub, ctx, "Ramp Plow", "Fling oncoming traffic skyward on contact.", "ramp_plow");
        add_feature_toggle(&sub, ctx, "Vehicle Weapons", "Fire rockets and cannons from any vehicle.", "veh_weapons");
        add_feature_toggle(&sub, ctx, "Rainbow Paint", "Cycle vibrant RGB vehicle paint live.", "veh_rainbow");
        add_feature_toggle(&sub, ctx, "Wheel Fire", "Leave blazing fire trails behind tires.", "wheel_fire");
        add_feature_toggle(&sub, ctx, "Tow Magnet", "Magnetically tow nearby cars behind you.", "tow_magnet");
        add_chaos_action(&sub, ctx, "Nitro Stunt Launch", "Instant forward stunt impulse boost.", "veh_stunt", 0.0);
        add_chaos_action(&sub, ctx, "Sky Launch Vehicle", "Catapult current vehicle straight up.", "veh_stunt", 2.0);
        add_chaos_action(&sub, ctx, "Randomize Vehicle", "Randomize current vehicle paint & mods.", "randomize_current_vehicle", 0.0);
    }

    // 4. World Chaos & Rainbomizer
    if let Some(sub) = root.register_child_submenu(
        "World Chaos",
        "Rainbomizer, Ped Riot, Meteor Shower, Low Gravity, Black Hole & Zombies.",
    ) {
        sub.on_toggle(
            "Rainbomizer Traffic",
            "Randomize ambient street vehicles as they spawn (SDK v3).",
            false,
            move |enabled| {
                let _ = ctx.set_rainbomizer_traffic(enabled);
                ctx.notify(
                    "Chaos & Fun Pack",
                    "Rainbomizer Traffic",
                    if enabled { "Traffic randomizer ON" } else { "Traffic randomizer OFF" },
                );
            },
        );
        sub.on_toggle(
            "Rainbomizer Peds",
            "Randomize ambient pedestrians and drivers (SDK v3).",
            false,
            move |enabled| {
                let _ = ctx.set_rainbomizer_peds(enabled);
                ctx.notify(
                    "Chaos & Fun Pack",
                    "Rainbomizer Peds",
                    if enabled { "Ped randomizer ON" } else { "Ped randomizer OFF" },
                );
            },
        );
        sub.on_action(
            "Randomize Outfit",
            "Shuffle your character's outfit immediately (SDK v3).",
            move || {
                let _ = ctx.randomize_player_outfit();
                ctx.notify("Chaos & Fun Pack", "Outfit Shuffled", "Randomized player wardrobe!");
            },
        );
        add_chaos_action(&sub, ctx, "Swap Street Cars Now", "Instantly swap nearby traffic models.", "rainbo_swap_street_now", 0.0);
        add_feature_toggle(&sub, ctx, "Mayhem Traffic", "Send nearby drivers into total road chaos.", "world_chaos");
        add_feature_toggle(&sub, ctx, "Ped Riot Mode", "Every nearby pedestrian starts brawling.", "riot_mode");
        add_feature_toggle(&sub, ctx, "Meteor Shower", "Rain explosive impacts across the city.", "meteor_shower");
        add_feature_toggle(&sub, ctx, "Black Hole", "Pull nearby cars and peds into a vortex.", "black_hole");
        add_feature_toggle(&sub, ctx, "Low Gravity", "Float across streets in moon gravity.", "low_gravity");
        add_feature_toggle(&sub, ctx, "Anti-Grav Traffic", "Float nearby cars gently into the air.", "anti_grav_traffic");
        add_feature_toggle(&sub, ctx, "Zombie Mode", "Unleash aggressive zombie hordes nearby.", "zombie_mode");
        add_feature_toggle(&sub, ctx, "Timed Randomizer", "Trigger random chaos twists on a timer.", "timed_randomizer");
        add_chaos_action(&sub, ctx, "Launch Nearby Vehicles", "Fling nearby street cars into the sky.", "launch_nearby_vehicles", 28.0);
        add_chaos_action(&sub, ctx, "Launch Nearby Peds", "Toss nearby pedestrians upward.", "launch_nearby_peds", 35.0);
        add_chaos_action(&sub, ctx, "Firework Show", "Launch a celebratory fireworks barrage.", "firework_show", 0.0);
    }

    // Master Reset on Root Menu
    add_chaos_action(
        &root,
        ctx,
        "Stop All Chaos",
        "Immediately disables every active Chaos Pack toggle and restores normal gravity.",
        "disable_all_chaos",
        0.0,
    );

    ctx.log_info("Chaos & Fun Pack v4.1.1 initialized (SDK v4, 4 categories ready).");
    Ok(())
}

fn on_shutdown(ctx: PluginContext) {
    let _ = ctx.invoke_trainer_action("disable_all_chaos", 0.0);
    ctx.log_info("Chaos & Fun Pack v4.1.1 shut down and cleaned up all chaos toggles.");
}

define_karma_plugin! {
    name: "Chaos & Fun Pack",
    version: "4.1.1",
    author: "KARMA DX12",
    description: "Optional Superpowers, Chaos Weapons, Vehicle Chaos, World Chaos & Rainbomizer addon (SDK v4).",
    init: on_init,
    shutdown: on_shutdown,
}

#[cfg(test)]
mod tests {
    use super::*;
    use karma_plugin_sdk::{
        ActionCallback, KARMA_PLUGIN_API_VERSION, KARMAPluginApi, KARMAPluginInfo,
        SliderCallback, ToggleCallback,
    };
    use std::ffi::{CStr, c_char};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    static ROOT_SUBS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static CHILD_SUBS: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());
    static FEATURES_CALLED: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
    static ACTIONS_CALLED: Mutex<Vec<(String, f32)>> = Mutex::new(Vec::new());
    static RAINBO_TRAFFIC_CALLED: AtomicBool = AtomicBool::new(false);
    static RAINBO_PEDS_CALLED: AtomicBool = AtomicBool::new(false);
    static OUTFIT_CALLED: AtomicBool = AtomicBool::new(false);
    static RVA_LOOKUPS: AtomicU32 = AtomicU32::new(0);
    static NEXT_SUB_ID: AtomicU32 = AtomicU32::new(1);
    static NEXT_ITEM_ID: AtomicU32 = AtomicU32::new(1);

    extern "C" fn m_log(_lvl: u32, _msg: *const c_char) {}
    extern "C" fn m_notify(_t: *const c_char, _s: *const c_char, _b: *const c_char) {}
    extern "C" fn m_game_base() -> u64 { 0 }
    extern "C" fn m_lookup_rva(_key: *const c_char) -> u64 {
        RVA_LOOKUPS.fetch_add(1, Ordering::Relaxed);
        0
    }
    extern "C" fn m_safe_read(_a: u64, _d: *mut u8, _l: usize) -> bool { false }
    extern "C" fn m_safe_write(_a: u64, _s: *const u8, _l: usize) -> bool { false }
    extern "C" fn m_local_ped() -> u64 { 0 }
    extern "C" fn m_current_veh() -> u64 { 0 }
    extern "C" fn m_get_pos(_o: *mut f32) -> bool { false }
    extern "C" fn m_tp(_x: f32, _y: f32, _z: f32) -> bool { false }
    extern "C" fn m_reg_sub(title: *const c_char, _desc: *const c_char) -> u32 {
        let s = unsafe { CStr::from_ptr(title) }.to_string_lossy().into_owned();
        ROOT_SUBS.lock().unwrap().push(s);
        NEXT_SUB_ID.fetch_add(1, Ordering::Relaxed)
    }
    extern "C" fn m_reg_child(parent: u32, title: *const c_char, _desc: *const c_char) -> u32 {
        let s = unsafe { CStr::from_ptr(title) }.to_string_lossy().into_owned();
        CHILD_SUBS.lock().unwrap().push((parent, s));
        NEXT_SUB_ID.fetch_add(1, Ordering::Relaxed)
    }
    extern "C" fn m_add_action(
        _sub: u32,
        _l: *const c_char,
        _d: *const c_char,
        cb: ActionCallback,
        ud: usize,
    ) -> u32 {
        cb(ud);
        NEXT_ITEM_ID.fetch_add(1, Ordering::Relaxed)
    }
    extern "C" fn m_add_toggle(
        _sub: u32,
        _l: *const c_char,
        _d: *const c_char,
        initial: bool,
        cb: ToggleCallback,
        ud: usize,
    ) -> u32 {
        cb(!initial, ud);
        NEXT_ITEM_ID.fetch_add(1, Ordering::Relaxed)
    }
    extern "C" fn m_add_slider(
        _sub: u32,
        _l: *const c_char,
        _d: *const c_char,
        initial: f32,
        _min: f32,
        _max: f32,
        _step: f32,
        cb: SliderCallback,
        ud: usize,
    ) -> u32 {
        cb(initial, ud);
        NEXT_ITEM_ID.fetch_add(1, Ordering::Relaxed)
    }
    extern "C" fn m_spawn_veh(_h: u64, _w: bool) -> bool { true }
    extern "C" fn m_spawn_ped(_h: u64, _r: u8) -> bool { true }
    extern "C" fn m_give_item(_h: u32, _q: u32) -> bool { true }
    extern "C" fn m_equip_wardrobe(_h: u32, _v: u32) -> bool { true }
    extern "C" fn m_set_weather(_w: i32, _l: bool) -> bool { true }
    extern "C" fn m_set_time(_h: i32, _m: i32, _s: i32) -> bool { true }
    extern "C" fn m_set_time_scale(_s: f32) -> bool { true }
    extern "C" fn m_draw_rect(_x: i32, _y: i32, _w: i32, _h: i32, _rgba: u32) {}
    extern "C" fn m_draw_text(_x: i32, _y: i32, _t: *const c_char, _rgba: u32) {}
    extern "C" fn m_launch_script(_h: u32) -> bool { true }
    extern "C" fn m_rainbo_traffic(on: bool) -> bool {
        RAINBO_TRAFFIC_CALLED.store(on, Ordering::Relaxed);
        true
    }
    extern "C" fn m_rainbo_peds(on: bool) -> bool {
        RAINBO_PEDS_CALLED.store(on, Ordering::Relaxed);
        true
    }
    extern "C" fn m_rand_outfit() -> bool {
        OUTFIT_CALLED.store(true, Ordering::Relaxed);
        true
    }
    extern "C" fn m_set_feature(key: *const c_char, on: bool) -> bool {
        let s = unsafe { CStr::from_ptr(key) }.to_string_lossy().into_owned();
        FEATURES_CALLED.lock().unwrap().push((s, on));
        true
    }
    extern "C" fn m_invoke_action(key: *const c_char, arg: f32) -> bool {
        let s = unsafe { CStr::from_ptr(key) }.to_string_lossy().into_owned();
        ACTIONS_CALLED.lock().unwrap().push((s, arg));
        true
    }
    extern "C" fn m_get_feature(_key: *const c_char, _out: *mut f32) -> i32 {
        -1
    }
    extern "C" fn m_invoke_action_u64(_key: *const c_char, _arg: u64) -> i32 {
        -1
    }
    extern "C" fn m_list_caps(_buf: *mut u8, _cap: usize) -> usize {
        0
    }
    extern "C" fn m_set_custom_header_png(_path: *const c_char) -> bool {
        true
    }
    extern "C" fn m_clear_custom_header_png() {}

    #[test]
    fn chaos_pack_init_registers_four_categories_zero_rvas_and_clean_shutdown() {
        ROOT_SUBS.lock().unwrap().clear();
        CHILD_SUBS.lock().unwrap().clear();
        FEATURES_CALLED.lock().unwrap().clear();
        ACTIONS_CALLED.lock().unwrap().clear();
        RAINBO_TRAFFIC_CALLED.store(false, Ordering::Relaxed);
        RAINBO_PEDS_CALLED.store(false, Ordering::Relaxed);
        OUTFIT_CALLED.store(false, Ordering::Relaxed);
        RVA_LOOKUPS.store(0, Ordering::Relaxed);
        NEXT_SUB_ID.store(1, Ordering::Relaxed);

        let api = KARMAPluginApi {
            api_version: KARMA_PLUGIN_API_VERSION,
            struct_size: std::mem::size_of::<KARMAPluginApi>() as u32,
            log: m_log,
            notify: m_notify,
            game_base: m_game_base,
            lookup_rva: m_lookup_rva,
            safe_read: m_safe_read,
            safe_write: m_safe_write,
            local_ped: m_local_ped,
            current_vehicle: m_current_veh,
            get_player_pos: m_get_pos,
            teleport_player: m_tp,
            register_submenu: m_reg_sub,
            add_action: m_add_action,
            add_toggle: m_add_toggle,
            add_slider: m_add_slider,
            register_child_submenu: m_reg_child,
            spawn_vehicle: m_spawn_veh,
            spawn_ped: m_spawn_ped,
            give_item: m_give_item,
            equip_wardrobe_item: m_equip_wardrobe,
            set_weather: m_set_weather,
            set_time: m_set_time,
            set_time_scale: m_set_time_scale,
            draw_overlay_rect: m_draw_rect,
            draw_overlay_text: m_draw_text,
            launch_script_by_hash: m_launch_script,
            set_rainbomizer_traffic: m_rainbo_traffic,
            set_rainbomizer_peds: m_rainbo_peds,
            randomize_player_outfit: m_rand_outfit,
            set_trainer_feature: m_set_feature,
            invoke_trainer_action: m_invoke_action,
            get_trainer_feature: m_get_feature,
            invoke_trainer_action_u64: m_invoke_action_u64,
            list_trainer_capabilities: m_list_caps,
            set_custom_header_png: m_set_custom_header_png,
            clear_custom_header_png: m_clear_custom_header_png,
        };

        let mut info = KARMAPluginInfo::default();
        let rc = unsafe { karma_plugin_init(&api, &mut info) };
        assert_eq!(rc, 0, "chaos pack must initialize cleanly on SDK v4/v5");
        assert_eq!(info.api_version, KARMA_PLUGIN_API_VERSION);

        let roots = ROOT_SUBS.lock().unwrap().clone();
        assert_eq!(roots, vec!["Chaos & Fun Pack".to_owned()]);

        let children: Vec<String> = CHILD_SUBS
            .lock()
            .unwrap()
            .iter()
            .map(|(_, t)| t.clone())
            .collect();
        assert_eq!(
            children,
            vec![
                "Superpowers".to_owned(),
                "Chaos Weapons".to_owned(),
                "Vehicle Chaos".to_owned(),
                "World Chaos".to_owned(),
            ]
        );

        let feats = FEATURES_CALLED.lock().unwrap().clone();
        for required in [
            "super_jump",
            "fire_breath",
            "animal_ride",
            "telekinesis",
            "gravity_gun",
            "veh_launch_gun",
            "portal_gun",
            "rope_tether",
            "triggerbot",
            "horn_boost",
            "car_fly",
            "world_chaos",
            "riot_mode",
            "low_gravity",
            "explosive_melee",
        ] {
            assert!(
                feats.iter().any(|(k, on)| k == required && *on),
                "expected chaos feature {required} to be registered & callable"
            );
        }

        assert!(RAINBO_TRAFFIC_CALLED.load(Ordering::Relaxed));
        assert!(RAINBO_PEDS_CALLED.load(Ordering::Relaxed));
        assert!(OUTFIT_CALLED.load(Ordering::Relaxed));
        assert_eq!(RVA_LOOKUPS.load(Ordering::Relaxed), 0, "chaos pack must use ZERO raw RVAs");

        ACTIONS_CALLED.lock().unwrap().clear();
        karma_plugin_shutdown();
        let shut_acts = ACTIONS_CALLED.lock().unwrap().clone();
        assert!(
            shut_acts.iter().any(|(k, _)| k == "disable_all_chaos"),
            "shutdown must invoke disable_all_chaos"
        );
    }
}
