//! `camera` menu builders (modular `src/menu/camera.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_camera_items(&self, sub: SubmenuId, proxy: bool, has_trainer: bool) -> Option<Vec<MenuItem>> {
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::CameraVisuals => {
                let w9 = hook::wave9_status();
                if has_trainer {
                    items.push(MenuItem::sep("---Camera & Display---"));
                    items.push(MenuItem::submenu(
                        "First-Person",
                        SubmenuId::PlayerControls,
                        "True First-Person, Vehicle POV, Eye Height, FOV Profiles & Braking Shift!",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "FreeCam",
                        SubmenuId::CameraFreeCam,
                        "Photo Mode, Detached Drone Cam, No-Clip Flight, Roll, FOV & Keybinds!",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Dolly Cam",
                        SubmenuId::CameraDolly,
                        "Multi-point cinematic Dolly Cam keyframes & World Time Scale slow-motion!",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "Visual Filters",
                        SubmenuId::VisionHax,
                        "Night Vision, Thermal, 16 screen filters & HLSL colour grading!",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "HUD",
                        SubmenuId::HudOptions,
                        "FPS counter, Speedometer, Clocks, Compass, Big Minimap, Crosshair & Bars!",
                        true,
                    ));
                    if !proxy {
                        items.push(MenuItem::submenu(
                            "Mouse & Aim",
                            SubmenuId::CameraInput,
                            "PC Mouse-Look sensitivity, deadzone lift, Y-invert & controller rumble.",
                            true,
                        ));
                    }
                    items.push(MenuItem::sep("---Quick Toggles---"));
                    items.push(MenuItem::toggle(
                        "True First-Person",
                        self.native_first_person,
                        Action::ToggleNativeFirstPerson,
                        "Unlocks built-in First-Person camera with real player body, legs & gun view!",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Force Third Person / Reset View Mode",
                        Action::ForceThirdPersonResetView,
                        "Exits stuck First-Person or Free Cam and forces normal 3rd-person view!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Photo Mode",
                        self.detached_cam_mode && self.freeze_world_photo,
                        Action::TogglePhotoModeFreeCam,
                        "1-click Photo Mode: freezes world + player & detaches FreeCam (+/-180 roll)!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Noclip Flight",
                        self.freecam_enabled,
                        Action::ToggleFreeCam,
                        "3D camera-aligned flight (customize controls in FreeCam Keybinds)!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Disable Vignette",
                        self.disable_vignette,
                        Action::ToggleDisableVignette,
                        "Removes screen-edge darkening vignette from gameplay, stealth & interiors!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Disable DoF",
                        self.disable_dof,
                        Action::ToggleDisableDof,
                        "Disables Depth of Field camera blur during gameplay, aiming & close-ups!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Disable Lens Flare",
                        self.disable_lens_flare,
                        Action::ToggleDisableLensFlare,
                        "Suppresses bright sun & headlight lens flare streaks across the camera!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Disable AFK Camera",
                        self.cfg.disable_afk_cam,
                        Action::ToggleDisableAfkCam,
                        "Prevents the idle/AFK camera from kicking in when standing still.",
                        true,
                    ));
                    items.push(MenuItem::slider(
                        "World Time Scale",
                        format!("{:.2}x (Live {:.2}x)", self.world_time_scale, w9.time_scale),
                        Action::AdjustWorldTimeScale,
                        "Slow-Motion / Fast-Motion game speed (0.10x Bullet Time -> 2.00x Fast-Mo)!",
                        true,
                    ));
                    items.push(MenuItem::sep("---Custom 3rd-Person Camera---"));
                    items.push(MenuItem::toggle(
                        "Custom 3rd-Person Camera",
                        self.cfg.tp_cam_enabled,
                        Action::ToggleTpCamCustom,
                        "Custom 3rd-person X/Y/Z offset (auto-pauses with FOV in cutscenes & phone)!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Auto-Pause on Aim / Scope & ATM",
                        self.cfg.tp_cam_auto_pause_aim_scope,
                        Action::ToggleTpCamAutoPauseAimScope,
                        "Smoothly blends back to vanilla cam when aiming, scoping, or using ATMs/phone.",
                        true,
                    ));
                    items.push(MenuItem::slider(
                        "Offset Left / Right (X)",
                        format!("{:+.2} m", self.cfg.tp_cam_offset_x),
                        Action::AdjustTpCamOffsetX,
                        "Shifts 3rd-person camera left or right (-2.50m to +2.50m; pauses in cutscenes)!",
                        true,
                    ));
                    items.push(MenuItem::slider(
                        "Offset In / Out (Y)",
                        format!("{:+.2} m", self.cfg.tp_cam_offset_y),
                        Action::AdjustTpCamOffsetY,
                        "Moves 3rd-person camera closer or farther (-3.00m to +5.00m; pauses on phone)!",
                        true,
                    ));
                    items.push(MenuItem::slider(
                        "Offset Up / Down (Z)",
                        format!("{:+.2} m", self.cfg.tp_cam_offset_z),
                        Action::AdjustTpCamOffsetZ,
                        "Raises or lowers 3rd-person camera height (-1.50m to +2.50m; auto-pauses)!",
                        true,
                    ));
                    let tp_fov_lbl = if self.cfg.third_person_fov <= 1.0 {
                        "Default".to_owned()
                    } else {
                        format!("{:.0} deg", self.cfg.third_person_fov)
                    };
                    items.push(MenuItem::slider(
                        "Third-Person FOV",
                        tp_fov_lbl,
                        Action::AdjustThirdPersonFov,
                        "Custom 3rd-person FOV (20-115 deg, 0 = Default; saved in karmaConfig.ini)!",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Reset 3rd-Person Camera",
                        Action::ResetTpCamCustom,
                        "Turns off Custom 3rd-Person Camera and resets X / Y / Z offsets to 0.00m!",
                        true,
                    ));
                } else {
                    items.push(MenuItem::submenu(
                        "Visual Filters",
                        SubmenuId::VisionHax,
                        "16 live DirectX 12 screen filters + Exposure, Contrast & Saturation.",
                        true,
                    ));
                    items.push(MenuItem::submenu(
                        "HUD",
                        SubmenuId::HudOptions,
                        "Live FPS, Stats Bar, Clocks, Cinematic Bars & Custom Crosshairs.",
                        true,
                    ));
                }
            }

            SubmenuId::PlayerControls => {
                let veh_pov_lbl = match self.fp_veh_mode {
                    1 => "Hood Cam",
                    2 => "Bumper Cam",
                    _ => "Driver Seat",
                };
                let fp_active_mode_lbl = if self.native_first_person {
                    "Native FP"
                } else if self.first_person_mode {
                    "Custom FP"
                } else {
                    "Off"
                };
                items.push(MenuItem::sep("---First-Person Mode---"));
                items.push(MenuItem::slider(
                    "Active First-Person Mode",
                    fp_active_mode_lbl.to_owned(),
                    Action::CycleActiveFpMode,
                    "Quick-switch cleanly between Off, Native FP (Real Body) & Custom FP POV!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "True First-Person (Real Body)",
                    self.native_first_person,
                    Action::ToggleNativeFirstPerson,
                    "Unlocks built-in First-Person camera with real player body, legs & gun view!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Native First-Person FOV",
                    if self.native_fp_fov_deg <= 1.0 {
                        "Default".to_owned()
                    } else {
                        format!("{:.0} deg", self.native_fp_fov_deg)
                    },
                    Action::AdjustNativeFpFov,
                    "Dedicated Native First-Person FOV (Default or 45-115 deg; pauses in scenes)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Gamepad First-Person Toggle",
                    self.fp_pad_toggle,
                    Action::ToggleFpPadToggle,
                    "Press D-Pad Down + RS to toggle Native First-Person cleanly on controller!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "First-Person in Vehicle Only",
                    self.first_person_in_vehicle_only,
                    Action::ToggleFirstPersonInVehicle,
                    "Auto-switches to First-Person inside vehicles & restores 3rd-Person on foot!",
                    true,
                ));
                items.push(MenuItem::toggle("First-Person Mode", self.first_person_mode, Action::ToggleFirstPerson, "Live First-Person POV on foot & in vehicles (uses native mouse/stick look!)", true));
                items.push(MenuItem::submenu(
                    "First-Person Profiles (X/Y/Z & FOV)",
                    SubmenuId::FpProfiles,
                    "Per-scenario Walking/Armed/Aiming/Driving X/Y/Z & FOV for BOTH FP modes!",
                    true,
                ));
                items.push(MenuItem::slider("First-Person FOV", format!("{:.0} deg", self.fp_fov_deg), Action::AdjustFpFov, "Vertical FOV while First-Person Mode is active (50 - 115 deg, default 82 deg)", true));
                items.push(MenuItem::slider("Vehicle FP View", veh_pov_lbl.into(), Action::CycleFpVehMode, "Camera position when driving in First-Person: Driver Seat / Hood / Bumper", true));
                items.push(MenuItem::slider("FP Eye Height", format!("{:+.2} m", self.fp_eye_z), Action::AdjustFpEyeZ, "Vertical eye height offset (+0.25m to +1.35m, default +0.66m)", true));
                items.push(MenuItem::slider("FP Forward Offset", format!("{:+.2} m", self.fp_fwd_off), Action::AdjustFpFwdOff, "Forward eye/lens offset (-0.35m to +0.85m, default +0.14m)", true));
                let fp_body_lbl = match self.fp_body_mode {
                    0 => "Head Only (Real Body)",
                    1 => "Hide Whole Body",
                    _ => "Show Full Body",
                };
                items.push(MenuItem::slider(
                    "First-Person Body Mode",
                    fp_body_lbl.into(),
                    Action::CycleFpBodyMode,
                    "Head Only hides head/hair/hats so real body & arms stay visible; or hide/show full body.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Show Speedometer in 1P Driving",
                    self.cfg.speedo_in_fp,
                    Action::ToggleSpeedoInFp,
                    "Automatically shows the digital speedometer while driving in First-Person!",
                    true,
                ));
                items.push(MenuItem::option("Reset First-Person Settings", Action::ResetFirstPersonSettings, "Restore default FP FOV (82 deg), Eye Height (+0.66m) & Driver Seat POV", true));
                items.push(MenuItem::option(
                    "Force Third Person / Reset View Mode",
                    Action::ForceThirdPersonResetView,
                    "Exits stuck First-Person or Free Cam and forces normal 3rd-person view!",
                    true,
                ));
                items.push(MenuItem::sep("---Vehicle Braking & Accel Camera Shift---"));
                items.push(MenuItem::toggle(
                    "Vehicle Braking / Accel Camera Shift",
                    self.cfg.veh_cam_shift_enabled,
                    Action::ToggleVehCamShift,
                    "Dynamic G-force camera inertia on sudden braking & acceleration!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Braking Forward Shift",
                    format!("{:+.2} m", self.cfg.veh_cam_brake_shift),
                    Action::AdjustVehCamBrakeShift,
                    "Forward camera surge when braking hard (0.00m to +0.45m, default +0.22m)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Acceleration Camera Shift",
                    format!("{:+.2} m", self.cfg.veh_cam_accel_shift),
                    Action::AdjustVehCamAccelShift,
                    "Forward (+) or pull-back (-) shift under hard acceleration (-0.45m to +0.45m)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Shift Smoothness / Damping",
                    format!("{:.2}x", self.cfg.veh_cam_shift_damping),
                    Action::AdjustVehCamShiftDamping,
                    "Spring responsiveness (0.25x soft to 2.50x snappy)",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Apply Shift in 3rd-Person Driving Too",
                    self.cfg.veh_cam_shift_3p,
                    Action::ToggleVehCamShift3P,
                    "Applies dynamic braking & accel G-force shift in 3rd-person driving too!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Preset: Forward Surge (Brake+Accel)",
                    Action::ApplyVehCamShiftPreset(0),
                    "Sets +0.22m forward on braking and +0.14m forward surge on acceleration!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Preset: Realistic G-Force (Fwd / Back)",
                    Action::ApplyVehCamShiftPreset(1),
                    "Sets +0.24m forward on braking and -0.18m pull-back into seat on accel!",
                    true,
                ));
            }

            SubmenuId::FpProfiles => {
                let is_custom = self.fp_edit_mode_idx != 0;
                let scen_idx = (self.fp_edit_scenario_idx as usize).min(3);
                let live_scen = hook::fp_live_scenario() as usize;
                let prof = if is_custom {
                    self.cfg.custom_fp_profiles[scen_idx]
                } else {
                    self.cfg.native_fp_profiles[scen_idx]
                };
                let mode_lbl = if is_custom { "Custom FP" } else { "Native FP" };
                let scen_lbl = crate::config::FP_SCENARIO_NAMES[scen_idx];
                let live_lbl = crate::config::FP_SCENARIO_NAMES[live_scen.min(3)];
                let fov_str = if prof.fov <= 1.0 {
                    "Default".to_owned()
                } else {
                    format!("{:.0} deg", prof.fov)
                };
                items.push(MenuItem::sep("---Per-Scenario First-Person Profiles---"));
                items.push(MenuItem::tag(
                    "Live Active Scenario",
                    live_lbl.to_owned(),
                    "Real-time lock-free scenario detection (KBM RMB + Controller LT Lock-On)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Profile Mode",
                    mode_lbl.to_owned(),
                    Action::CycleFpProfileMode,
                    "Switch between Native First-Person and Custom First-Person Mode tables!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Scenario",
                    scen_lbl.to_owned(),
                    Action::CycleFpProfileScenario,
                    "Choose scenario: Walking / Holding Weapon / Aiming / Driving!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Camera X Offset (Left / Right)",
                    format!("{:+.2} m", prof.off_x),
                    Action::AdjustFpProfileX,
                    "Lateral camera offset for this scenario (-0.60m left to +0.60m right)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Camera Y Offset (Fwd / Back)",
                    format!("{:+.2} m", prof.off_y),
                    Action::AdjustFpProfileY,
                    "Forward/back camera offset for this scenario (-0.60m back to +0.85m fwd)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Camera Z Offset (Up / Down)",
                    format!("{:+.2} m", prof.off_z),
                    Action::AdjustFpProfileZ,
                    "Vertical camera height offset for this scenario (-0.50m to +1.35m)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Scenario Vertical FOV",
                    fov_str,
                    Action::AdjustFpProfileFov,
                    "Vertical FOV for this scenario (0 = Engine Default, or 20 - 120 deg)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Transition Blend Speed",
                    format!("{:.0}", self.cfg.fp_blend_speed),
                    Action::AdjustFpBlendSpeed,
                    "Smooth exponential blend rate between Walking/Armed/Aiming/Driving (2-25)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Copy Scenario to All 4 Scenarios",
                    Action::CopyFpProfileToAllScenarios,
                    "Copies this scenario's X/Y/Z & FOV across all 4 slots for the active mode!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset Mode Profiles to Default",
                    Action::ResetFpModeProfiles,
                    "Restores default 4-scenario X/Y/Z & FOV table for the selected FP mode!",
                    true,
                ));
                items.push(MenuItem::sep("---Vehicle Braking & Accel Shift---"));
                items.push(MenuItem::toggle(
                    "Vehicle Braking / Accel Camera Shift",
                    self.cfg.veh_cam_shift_enabled,
                    Action::ToggleVehCamShift,
                    "Dynamic G-force longitudinal camera inertia on sudden braking & acceleration!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Braking Forward Shift",
                    format!("{:+.2} m", self.cfg.veh_cam_brake_shift),
                    Action::AdjustVehCamBrakeShift,
                    "Forward camera surge when braking hard (0.00m to +0.45m, default +0.22m)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Acceleration Camera Shift",
                    format!("{:+.2} m", self.cfg.veh_cam_accel_shift),
                    Action::AdjustVehCamAccelShift,
                    "Forward (+) or pull-back (-) shift under hard acceleration (-0.45m to +0.45m)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Shift Smoothness / Damping",
                    format!("{:.2}x", self.cfg.veh_cam_shift_damping),
                    Action::AdjustVehCamShiftDamping,
                    "Critically-damped spring responsiveness (0.25x soft to 2.50x snappy)",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Apply Shift in 3rd-Person Driving Too",
                    self.cfg.veh_cam_shift_3p,
                    Action::ToggleVehCamShift3P,
                    "Applies dynamic braking & accel G-force shift in 3rd-person driving too!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Preset: Forward Surge (Brake+Accel)",
                    Action::ApplyVehCamShiftPreset(0),
                    "Sets +0.22m forward on braking and +0.14m forward surge on acceleration!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Preset: Realistic G-Force (Fwd / Back)",
                    Action::ApplyVehCamShiftPreset(1),
                    "Sets +0.24m forward on braking and -0.18m pull-back into seat on accel!",
                    true,
                ));
            }

            SubmenuId::CameraFreeCam => {
                let live_fov = hook::live_cam_fov_override();
                let eff_fov = if live_fov > 10.0 {
                    live_fov
                } else {
                    self.cam_fov_deg
                };
                let fov_lbl = if eff_fov <= 1.0 {
                    "Default (Unlocked)".into()
                } else {
                    format!("{:.0} deg", eff_fov)
                };
                let w9 = hook::wave9_status();
                let live_roll = if w9.cam_roll_deg.abs() > 0.05 {
                    w9.cam_roll_deg
                } else {
                    self.cam_roll_deg
                };
                let det_key_lbl = if self.pending_rebind == Some(9) {
                    "<Press Key...>".into()
                } else {
                    vk_name(self.cfg.detached_cam_hotkey_vk)
                };
                items.push(MenuItem::sep("---Classic Cinematic Free Cam---"));
                items.push(MenuItem::toggle(
                    "Cinematic Free Cam [F9]",
                    self.detached_cam_mode,
                    Action::ToggleDetachedCam,
                    "Detaches camera freely (WASD + Q/E Up/Down, Shift Fast, Ctrl Slow, LB+Right).",
                    true,
                ));
                items.push(MenuItem::option(
                    "Teleport Player to Camera [T]",
                    Action::TeleportPlayerToPhotoCam,
                    "Warps your character or vehicle straight to the current Free Cam position!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Hide HUD & Menu in Free Cam",
                    self.cfg.freecam_auto_hide_hud,
                    Action::ToggleFreeCamAutoHideHud,
                    "Auto-closes KARMA & hides game radar while flying, restoring HUD on exit.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Camera Fly Speed",
                    format!("{:.2}x", self.noclip_speed),
                    Action::AdjustNoclipSpeed,
                    "Fly speed 0.25x-10.00x (Shift = 4x Fast, Ctrl = 0.22x Slow precision creep).",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Camera FOV",
                    fov_lbl,
                    Action::AdjustCameraFov,
                    "Vertical FOV 20-115 deg (use +/- or D-Pad Up/Down while flying to zoom live).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Q/E Up & Down (Classic KARMA)",
                    self.cfg.detached_cam_qe_ud,
                    Action::ToggleDetachedCamQeUd,
                    "Classic KARMA layout: E/Q = Up/Down, Ctrl = Slow, Z/X = Roll (OFF = Q/E Roll).",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Free Cam Hotkey",
                    det_key_lbl,
                    Action::RebindFreeCam(9),
                    "Global toggle hotkey for Cinematic Free Cam (default F9; Enter = press key).",
                    true,
                ));
                items.push(
                    MenuItem::option(
                        "Disable Free Cam / Spooner Hotkey",
                        Action::DisableDetachedCamHotkey,
                        "1-click unbind & save so F9 passes straight to the game or other tools.",
                        true,
                    )
                    .with_tag(if self.cfg.detached_cam_hotkey_vk == 0 {
                        "Disabled".to_owned()
                    } else {
                        vk_name(self.cfg.detached_cam_hotkey_vk)
                    }),
                );
                let f9_mode_lbl = if self.cfg.f9_mode == 1 {
                    "Cinematic Free Cam"
                } else {
                    "Object Spooner (Classic F9)"
                };
                items.push(MenuItem::slider(
                    "F9 Keybind Mode",
                    f9_mode_lbl.into(),
                    Action::CycleF9Mode,
                    "Choose whether F9 opens Classic Object Spooner Camera or HUD-free Cinematic Free Cam.",
                    true,
                ));
                let det_pad_lbl = match self.cfg.detached_cam_pad_combo.min(3) {
                    0 => "Off",
                    2 => "RB + D-Pad Right",
                    3 => "LB + D-Pad Right",
                    _ => "RB + D-Pad Left",
                };
                items.push(MenuItem::slider(
                    "Free Cam Controller Combo",
                    det_pad_lbl.into(),
                    Action::CycleDetachedCamPadCombo,
                    "Controller shortcut for Free Cam when menu is closed (default RB + D-Pad Left).",
                    true,
                ));
                items.push(MenuItem::sep("---Photo Mode, No-Clip & Controls---"));
                items.push(MenuItem::toggle(
                    "Photo Mode FreeCam",
                    self.detached_cam_mode && self.freeze_world_photo,
                    Action::TogglePhotoModeFreeCam,
                    "1-click Photo Mode: freezes world + player & detaches FreeCam (+/-180 roll)!",
                    true,
                ));
                items.push(MenuItem::toggle("FreeCam (No-Clip Flight)", self.freecam_enabled, Action::ToggleFreeCam, "3D camera-aligned flight (customize binds in FreeCam Keybinds!)", true));
                items.push(MenuItem::toggle("FreeCam Mouse-Look", self.cfg.freecam_mouse_look, Action::ToggleFreeCamMouseLook, "Smooth mouse look in Detached Photo Cam & No-Clip FreeCam!", true));
                items.push(MenuItem::slider("FreeCam Mouse Sensitivity", format!("{:.1}x", self.cfg.freecam_mouse_sens), Action::AdjustFreeCamMouseSens, "Adjust FreeCam Mouse-Look speed (0.2x - 3.0x, default 1.0x)", true));
                items.push(MenuItem::toggle("Freeze World (Mannequin Photo Mode)", self.freeze_world_photo, Action::ToggleFreezeWorldPhoto, "Freezes nearby NPCs, traffic & clock mid-action for Photo Cam shots!", true));
                items.push(MenuItem::submenu("FreeCam Keybinds", SubmenuId::SettingsFreeCamBinds, "Rebind Forward/Back/Left/Right/Up/Down/Turbo/Slow/Hotkey & AZERTY presets", true));
                items.push(MenuItem::sep("---Cinema Roll, FOV & Auto-Center---"));
                items.push(MenuItem::slider("Camera Roll (Dutch Tilt)", format!("{live_roll:+.0} deg"), Action::AdjustCamRollDeg, "Horizon roll (-180 to +180 deg); hold Z/X (or Q/E) / LB/RB in FreeCam!", true));
                items.push(MenuItem::option("Reset Camera Roll (0 deg)", Action::ResetCamRollDeg, "Levels camera horizon back to 0 degrees!", true));
                items.push(MenuItem::option("Reset Default Camera FOV", Action::ResetCameraFov, "Unlocks camera FOV back to standard gameplay default!", true));
                items.push(MenuItem::toggle(
                    "No Vehicle Camera Auto-Center",
                    self.disable_veh_cam_autocenter,
                    Action::ToggleDisableVehCamAutoCenter,
                    "Stops driving camera auto-recenter in cars, boats & aircraft (persisted)!",
                    true,
                ));
            }

            SubmenuId::CameraDolly => {
                let w9 = hook::wave9_status();
                items.push(MenuItem::sep("---Multi-Point Keyframe Dolly Cam---"));
                let dolly_status = format!(
                    "{} Keyframes | {}",
                    w9.dolly_keyframes,
                    if w9.dolly_playing { "PLAYING" } else { "Ready" }
                );
                items.push(MenuItem::tag("Dolly Path Status", dolly_status, "Record 2+ keyframes in Photo/FreeCam and play a smooth eased dolly glide!", true));
                items.push(MenuItem::option("Add Camera Keyframe (Current View)", Action::DollyAddKeyframe, "Captures current live camera position, rotation, roll & FOV as next waypoint!", true));
                items.push(MenuItem::toggle("Play Smooth Dolly Path", w9.dolly_playing, Action::ToggleDollyPlay, "Smoothly glides the camera through all recorded keyframes with ease-in-out!", true));
                items.push(MenuItem::slider("Dolly Segment Duration", format!("{:.1} s", self.dolly_seg_secs), Action::AdjustDollySegSecs, "Seconds per keyframe-to-keyframe camera glide segment (1.0s - 15.0s)", true));
                items.push(MenuItem::toggle("Loop Dolly Path", self.dolly_looped, Action::ToggleDollyLoop, "Continuously loops smoothly from the final keyframe back to keyframe #1!", true));
                items.push(MenuItem::option("Stop & Clear All Keyframes", Action::DollyClearKeyframes, "Stops Dolly playback and clears all recorded camera keyframes!", true));
            }

            SubmenuId::CameraInput => {
                let look = crate::host_bridge::mouse_look_indicator();
                items.push(MenuItem::sep("---PC Keyboard & Mouse---"));
                items.push(MenuItem::toggle("PC Mouse-Look Mode", look, Action::ToggleMouseLookLive, "Toggle cursor-locked gameplay Mouse-Look (F9 / Mid-Click)", true));
                items.push(MenuItem::slider("Mouse Sensitivity", format!("{:.2}", self.mouse_sens), Action::AdjustMouseSens, "Right-stick mouse-look speed multiplier", true));
                items.push(MenuItem::slider("Mouse Deadzone Lift", format!("{:.2}", self.mouse_deadzone), Action::AdjustMouseDeadzone, "Inner right-stick deadzone compensation", true));
                items.push(MenuItem::toggle("Invert Mouse Y-Axis", self.mouse_invert_y, Action::ToggleMouseInvertY, "Invert vertical camera look", true));
                items.push(MenuItem::sep("---Input Assists---"));
                items.push(MenuItem::toggle("Auto-Sprint Hold", self.auto_sprint, Action::ToggleAutoSprint, "Auto-holds sprint when pushing Left Stick forward", true));
                items.push(MenuItem::toggle("Disable Controller Rumble", self.disable_rumble, Action::ToggleDisableRumble, "Mutes all controller vibration motors", true));
                items.push(MenuItem::option("Test Controller Rumble", Action::TestRumble, "Sends a 250ms dual-motor rumble pulse to slot 0", true));
            }

            SubmenuId::VisionHax => {
                if has_trainer {
                    let fov_lbl = if self.cam_fov_deg <= 1.0 {
                        "Default".into()
                    } else {
                        format!("{:.0} deg", self.cam_fov_deg)
                    };
                    items.push(MenuItem::toggle("Night Vision", self.native_nightvision, Action::ToggleNativeNightVision, "Hardware engine night-vision goggles mode!", true));
                    items.push(MenuItem::toggle("Thermal Vision", self.native_thermalvision, Action::ToggleNativeThermalVision, "Hardware engine FLIR thermal heat-vision mode!", true));
                    items.push(MenuItem::slider("Live Camera FOV", fov_lbl, Action::AdjustCameraFov, "Vertical FOV (20-115 deg, 0 = Default; auto-pauses during cutscenes & phone)!", true));
                    items.push(MenuItem::slider("World LOD Scale", format!("{:.2}x", self.lod_scale), Action::AdjustLodScale, "Scale world draw distance (0.10x Max FPS - 1.00x Default - 3.00x Ultra)!", true));
                    items.push(MenuItem::toggle(
                        "Disable Vignette",
                        self.disable_vignette,
                        Action::ToggleDisableVignette,
                        "Removes screen-edge darkening vignette from gameplay, stealth, damage & interior cams!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Disable Depth of Field (DoF)",
                        self.disable_dof,
                        Action::ToggleDisableDof,
                        "Disables native Depth of Field camera blur during gameplay, aiming & close-up views!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Disable Lens Flare",
                        self.disable_lens_flare,
                        Action::ToggleDisableLensFlare,
                        "Suppresses bright sun & headlight lens flare streaks across the camera!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Disable AFK Camera",
                        self.cfg.disable_afk_cam,
                        Action::ToggleDisableAfkCam,
                        "Prevents the idle/AFK camera from kicking in when standing still.",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---D3D12 HLSL Color Grading---"));
                items.push(MenuItem::slider("Filter Intensity", format!("{}%", (self.cfg.vision_strength * 100.0).round() as u32), Action::AdjustVisionStrength, "HLSL Post-FX filter blend strength (10% - 100%)", true));
                items.push(MenuItem::slider("Exposure (EV)", format!("{:+.2}", self.cfg.vision_exposure), Action::AdjustVisionExposure, "HLSL exposure stops (-1.00 to +1.50 EV)", true));
                items.push(MenuItem::slider("Contrast", format!("{:.2}x", self.cfg.vision_contrast), Action::AdjustVisionContrast, "HLSL contrast curve (0.50x - 2.00x)", true));
                items.push(MenuItem::slider("Saturation", format!("{:.2}x", self.cfg.vision_saturation), Action::AdjustVisionSaturation, "HLSL color saturation (0.00x B&W - 2.00x Vivid)", true));
                items.push(MenuItem::option("Reset Color Grading", Action::ResetVisionGrading, "Reset preset, exposure, contrast & saturation to stock bypass", true));
                items.push(MenuItem::sep("---HLSL Vision Shaders---"));
                for (idx, (name, desc)) in VISION_PRESETS.iter().enumerate() {
                    items.push(MenuItem::tick(
                        name,
                        self.cfg.vision_preset == idx,
                        Action::SelectVisionPreset(idx),
                        desc,
                        true,
                    ));
                }
            }

            SubmenuId::StudioPresets => {
                items.push(MenuItem::sep("---Visual Moods & Extras---"));
                items.push(MenuItem::toggle("Golden Hour Mode", self.cfg.cinematic_bars && self.cfg.vision_preset == 4, Action::QuirkTrailer1Mode, "Toggle 2.39:1 bars + Golden Hour filter + Sunset lighting + 0.65x slow-mo", true));
                items.push(MenuItem::option("Neon 1986 Mode", Action::QuirkVice1986Mode, "80s Neon Post-FX + Neon Sunset theme + neon sky tint", true));
                items.push(MenuItem::option("Quick Recovery Button", Action::QuirkPanicButton, "Clears wanted stars, heals/repairs & restores 1.00x speed", true));
                items.push(MenuItem::toggle("Boundary Alert Mode", self.geofence_alert_mode, Action::QuirkToggleGeoFence, "Triggers a boundary alarm popup every time you teleport", true));
                items.push(MenuItem::toggle("Session Uptime Strip", self.cfg.uptime_badge, Action::QuirkToggleDelayBadge, "Shows a compact session uptime strip at bottom of screen", true));
                items.push(MenuItem::toggle("Thermal Optics (FLIR)", self.cfg.vision_preset == 2, Action::QuirkToggleGatorVision, "Toggle FLIR thermal vision filter for night spotting", true));
                items.push(MenuItem::sep("---News Ticker---"));
                items.push(MenuItem::option("Post Breaking Headline", Action::QuirkMetroManHeadline, "Broadcasts a fresh breaking news ticker popup", true));
                items.push(MenuItem::option("Open Key Reminder", Action::QuirkF8MuscleMemory, "Quick reminder of your configured KARMA open key", true));
            }

            SubmenuId::HudOptions => {
                let pm_label = match self.perfmon_mode {
                    1 => "Force ON",
                    2 => "Force OFF",
                    _ => "Default",
                };
                items.push(MenuItem::toggle("Display FPS Counter", self.cfg.display_fps, Action::ToggleDisplayFps, "Classic KARMA FPS & frame-time counter (top-right)", true));
                items.push(MenuItem::toggle("Show FPS & Stats Bar", self.cfg.display_telemetry, Action::ToggleDisplayTelemetry, "Compact FPS, VRAM & RAM live HUD bar", true));
                if !proxy {
                    items.push(MenuItem::slider("Host PerfMon", pm_label.into(), Action::CyclePerfmonWindow, "Show or hide the top-left Win32 PerfMon overlay", true));
                }
                items.push(MenuItem::toggle("Display Clock", self.cfg.display_clock, Action::ToggleDisplayClock, "Digital clock HUD in top-right", true));
                items.push(MenuItem::toggle("Analogue Clock Face", self.cfg.display_analogue_clock, Action::ToggleAnalogueClock, "Classic KARMA circular analogue watch face", true));
                if has_trainer {
                    items.push(MenuItem::toggle("Digital Speedometer", self.cfg.display_speedo, Action::ToggleDisplaySpeedo, "Bottom-right MPH / KM/H speedometer gauge", true));
                    items.push(MenuItem::slider("Speedometer Unit", if self.cfg.speedo_kph { "KM/H" } else { "MPH" }.into(), Action::ToggleSpeedoKph, "Switch digital speedometer between MPH and KM/H (saved in karmaConfig.ini)!", true));
                    items.push(MenuItem::toggle("Speedometer In-Vehicle Only", self.cfg.speedo_in_vehicle_only, Action::ToggleSpeedoInVehicleOnly, "Hides the digital speedometer on foot and shows it automatically inside vehicles!", true));
                    items.push(MenuItem::toggle("Show Speedometer in 1P Driving", self.cfg.speedo_in_fp, Action::ToggleSpeedoInFp, "Automatically shows the digital speedometer while driving in First-Person!", true));
                    items.push(MenuItem::toggle("Compass Heading", self.cfg.display_compass, Action::ToggleCompass, "Top-center N/E/S/W compass strip", true));
                    items.push(MenuItem::toggle("Display Coords (XYZH)", self.cfg.display_xyzh, Action::ToggleDisplayXyzh, "Classic KARMA top-right X / Y / Z / Heading live readout", true));
                    items.push(MenuItem::toggle(
                        "Expanded / Big Minimap",
                        self.big_minimap,
                        Action::ToggleBigMinimap,
                        "Toggles native expanded Bigmap / Big Minimap radar mode on screen (persisted in INI)!",
                        true,
                    ));
                    items.push(MenuItem::slider(
                        "Minimap / Radar Zoom",
                        format!("{:.2}x", self.radar_zoom_scale),
                        Action::AdjustRadarZoomScale,
                        "Scales native minimap & radar zoom range from 0.25x close-up to 4.00x wide overview!",
                        true,
                    ));
                }
                items.push(MenuItem::toggle("Cinematic Bars (2.39:1)", self.cfg.cinematic_bars, Action::ToggleCinematicBars, "Widescreen film letterbox bars", true));
                items.push(MenuItem::slider("Custom Crosshair", CROSSHAIR_STYLES[self.cfg.crosshair_style].into(), Action::CycleCrosshair, "Centre-screen aiming reticle", true));
                items.push(MenuItem::toggle("Feed Notifications", self.cfg.show_notifications, Action::ToggleShowNotifications, "Show classic bottom-left feed popups", true));
                items.push(MenuItem::toggle("Startup Welcome Toast", self.cfg.startup_toast, Action::ToggleStartupToast, "Show 7s loaded toast on launch (OFF = zero frame-0 GPU submit for Frame Gen / Smooth Motion)", true));
                items.push(MenuItem::toggle("Instructional Buttons", self.cfg.show_instructional, Action::ToggleShowInstructional, "Show bottom-right Select / Back / Exit legend", true));
                items.push(MenuItem::toggle("Show Description Bar", self.cfg.show_description_bar, Action::ToggleShowDescriptionBar, "Optional tooltip box under menu footer (OFF = pure 1:1 KARMA)", true));
            }

            _ => return None,
        }
        Some(items)
    }
}
