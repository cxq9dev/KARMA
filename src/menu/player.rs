//! `player` menu builders (modular `src/menu/player.rs`).

use super::*;

impl KARMAState {
    pub(super) fn build_player_items(&self, sub: SubmenuId, _proxy: bool, _has_trainer: bool) -> Option<Vec<MenuItem>> {
        let mut items = Vec::with_capacity(24);
        match sub {
            SubmenuId::PlayerOptions => {
                items.push(MenuItem::sep("---Character & Progression---"));
                items.push(MenuItem::submenu(
                    "Wardrobe",
                    SubmenuId::PlayerAppearance,
                    "Skins, playable animals, wardrobe, saved outfits, tattoos & grooming!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Body & Stats",
                    SubmenuId::BodyProfiles,
                    "Fitness, fat/muscle, body morphs, karma, Bank Unlock & live stats!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Cash & Bank",
                    SubmenuId::CashEditor,
                    "Wallet & Bank balances, add/remove cash, cash caps & Bank Unlock!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Inventory ({})", self.inventory_catalog.len()),
                    SubmenuId::InventoryItems,
                    "Consumables, medical buffs, carry bags, tools & heist gear!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Health & Proofs",
                    SubmenuId::SurvivalCores,
                    "Survival cores, focus, stealth shield, damage proofs & realism toggles!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Animations",
                    SubmenuId::PlayerAnimations,
                    "Animation player, walk styles, peds & bodyguards, stances & carry!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Peds & Bodyguards",
                    SubmenuId::PedSpawner,
                    "Spawn NPCs, Armed Defenders/Attackers, Pet Companion, Wave Arena & Squad AI!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Movement",
                    SubmenuId::PlayerMovement,
                    "Fast Run, Fast Swim, No Ragdoll, Unflinchable, Auto-Clean & recovery!",
                    true,
                ));

                items.push(MenuItem::sep("---Core Player Options---"));
                items.push(MenuItem::option(
                    "Heal & Refill",
                    Action::ReplenishPlayer,
                    "Instantly refills Health, Armor, Stamina & repairs your current vehicle!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "God Mode",
                    self.player_invincible,
                    Action::TogglePlayerInvincible,
                    "Full damage immunity + continuous health & armor replenish.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Infinite Stamina",
                    self.player_inf_stamina,
                    Action::ToggleInfStamina,
                    "Continuously refills stamina only (leaves health untouched).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Never Wanted",
                    self.player_never_wanted,
                    Action::ToggleNeverWanted,
                    "Clears & locks police wanted level at 0 stars.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Wanted Level",
                    format!("{} / 6", self.player_wanted_level),
                    Action::AdjustWantedLevel,
                    "Set police wanted level from 0 to 6 stars.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Wanted Level",
                    self.player_lock_wanted,
                    Action::ToggleLockWantedLevel,
                    "Freezes your wanted rating at the chosen star level (0 - 6 stars).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Always Unidentified (Hollow White Stars)",
                    self.player_always_unidentified,
                    Action::ToggleAlwaysUnidentified,
                    "Keeps police stars hollow white so witnesses & police never identify you.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Wipe Heat",
                    Action::WipeAllCrimeHeat,
                    "Clears wanted stars, vehicle plate heat, hot-area timer & bounty!",
                    true,
                ));
                let police_delay_lbl = POLICE_RESPONSE_DELAY_PRESETS
                    [self.police_response_delay_idx % POLICE_RESPONSE_DELAY_PRESETS.len()]
                .0;
                items.push(MenuItem::slider(
                    "Police Response Delay",
                    police_delay_lbl.into(),
                    Action::CyclePoliceResponseDelay,
                    "Adjusts police crime-report & dispatch delay (Vanilla, Instant, or 10s-300s).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Invisibility",
                    self.player_invisible,
                    Action::TogglePlayerInvisible,
                    "Makes your character invisible to the camera (restores cleanly when OFF).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Ignored By Everyone",
                    self.player_ignored,
                    Action::ToggleIgnored,
                    "Police and nearby hostile NPCs ignore you completely.",
                    true,
                ));
            }

            SubmenuId::PlayerAppearance => {
                items.push(MenuItem::sep("---Skins, Animals & Wardrobe---"));
                items.push(MenuItem::submenu(
                    "Skin Changer",
                    SubmenuId::PlayerModelChanger,
                    "Play as ANY live ped skin/model + Permanent Gameplay & Cutscene Skin Override!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Play As Animals",
                    SubmenuId::PlayAsAnimals,
                    "Play as 261 live dogs, gators, sharks, birds & wildlife + Fur Variation!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Wardrobe & Outfits",
                    SubmenuId::WardrobeOutfits,
                    "Quick Strip, Saved Outfits, Outfit Part Transfer, Clothing & Grooming!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Tattoo Studio",
                    SubmenuId::TattooStudio,
                    "Browse & apply 1,458 body tattoos by zone or remove all tattoos cleanly!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Nightlife & Party",
                    SubmenuId::VipNightlifeHub,
                    "Strip clothes, dance & nightlife emotes, club teleports & quick spawns!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Randomize Wardrobe",
                    Action::RandomizeWardrobe,
                    "Applies a fresh randomized clothing & variation roll on your character!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Fresh Face",
                    Action::ClearTirednessEyeBags(true),
                    "Clears fatigue, skin grime, blood decals & eye-bags in one click!",
                    true,
                ));
            }

            SubmenuId::PlayerSuperpowers => {
                items.push(MenuItem::sep("---Combat & Physics Superpowers---"));
                items.push(MenuItem::toggle("Super Punch (Ragdoll Launch)", self.player_super_punch, Action::ToggleSuperPunch, "Unarmed/melee punches launch nearby NPCs & cars flying (zero self-damage)!", true));
                items.push(MenuItem::toggle("Telekinesis (RMB Hold / Wheel / LMB)", self.player_telekinesis, Action::ToggleTelekinesis, "Aim grabs, Wheel/LB/RB sets distance (4-28m), Fire launches at 65 m/s!", true));
                items.push(MenuItem::toggle(
                    "Telekinesis: Allow Unarmed LT",
                    self.cfg.telekinesis_unarmed_lt,
                    Action::ToggleTelekinesisUnarmedLt,
                    "OFF (default): unarmed LT NPC greetings never accidentally grab NPCs!",
                    true,
                ));
                items.push(MenuItem::option("Spawn Random Prop Above Crosshair", Action::SpawnRandomPropAtCrosshair, "Drops a random dynamic world prop 2.5m above your crosshair target!", true));
                items.push(MenuItem::option("Orbital Strike At Crosshair", Action::OrbitalStrikeAtCrosshair, "Drops a 5-stage sky-to-ground orbital beam directly on your crosshair!", true));
                items.push(MenuItem::option("Hulk Ground Slam Now", Action::HulkGroundSlamNow, "Blasts a 44m shockwave ring launching nearby cars & NPCs skyward!", true));
                items.push(MenuItem::toggle("Hulk Slam Hotkey (Space+E / LB+X)", self.hulk_slam_loop, Action::ToggleHulkSlamLoop, "Press Space+E or LB+X on foot anytime to unleash a Hulk Ground Slam!", true));
                items.push(MenuItem::toggle("Grapple / Web Pull (Hold G / LB+RB)", self.grapple_pull_mode, Action::ToggleGrapplePull, "Hold G or LB+RB to zip/swing rapidly along your crosshair vector!", true));
                items.push(MenuItem::toggle("Breathe Fire (Hold F / RB)", self.player_breathe_fire, Action::ToggleBreatheFire, "Hold F or Gamepad RB on foot to breathe dragon flame streams!", true));
                items.push(MenuItem::toggle("Ghost Rider Mode", self.player_ghost_rider, Action::ToggleGhostRider, "Flaming player aura & blazing rear wheel trail when driving!", true));
                items.push(MenuItem::toggle("Player Forcefield Aura", self.player_forcefield, Action::TogglePlayerForcefield, "Continuously repels nearby NPCs & vehicles radially outward!", true));
                items.push(MenuItem::toggle("Flaming Hands FX", self.player_hand_flame_ptfx, Action::ToggleHandFlamePtfx, "Twin flame particle trails streaming from both hands!", true));
                items.push(MenuItem::sep("---Scale, Opacity & Flight---"));
                items.push(MenuItem::slider("Player Scale (Tiny..Giant)", format!("{:.2}x", self.player_scale), Action::AdjustPlayerScale, "Live character 3D scale (0.45x Tiny - 2.00x Giant)!", true));
                items.push(MenuItem::slider("Player Opacity (Alpha)", format!("{}", self.player_alpha), Action::AdjustPlayerAlpha, "Live character transparency (0 Invisible - 255 Solid)!", true));
                items.push(MenuItem::option("Ignite Self (Flame Burst)", Action::IgniteSelfOrNearby(false), "Spawns a flame burst on your character (God Mode recommended!)", true));
                items.push(MenuItem::option("Ignite Nearby Enemies", Action::IgniteSelfOrNearby(true), "Ignites up to 8 nearby hostile NPCs within 32m!", true));
                items.push(MenuItem::option("Sky-Launch + Parachute (+180m)", Action::SkyLaunchParachute, "Warps +180m into the sky with controlled forward glide impulse!", true));
                items.push(MenuItem::option("Skyfall Launch (+26 m/s)", Action::ForcePlayerSkyfall, "Unfreezes & launches you skyward for instant skydiving!", true));
                items.push(MenuItem::toggle("Parachute Glide Mode", self.player_parachute_glide, Action::ToggleParachuteGlide, "Smooth controlled aerodynamic glide whenever airborne above 20m!", true));
                items.push(MenuItem::toggle("Scuba / Deep Dive Mode", self.player_scuba_dive, Action::ToggleScubaDive, "Unlimited underwater breath + W underwater jet propulsion!", true));
            }

            SubmenuId::PlayerMovement => {
                items.push(MenuItem::sep("---Movement & Physics---"));
                items.push(MenuItem::toggle("Fast Run", self.player_super_run, Action::ToggleSuperRun, "Hold W+Shift or Left Stick + A on foot for sprint speed boost.", true));
                items.push(MenuItem::toggle("Fast Swim", self.player_super_swim, Action::ToggleSuperSwim, "Hold Shift + W in water for turbo swim & zero drowning!", true));
                items.push(MenuItem::toggle("No Ragdoll", self.player_no_ragdoll, Action::ToggleNoRagdoll, "Prevents your character from falling into ragdoll on impact.", true));
                items.push(MenuItem::toggle(
                    "Unflinchable",
                    self.player_no_hit_reactions,
                    Action::ToggleNoHitReactions,
                    "Disables melee, bullet & blast flinch, stagger & prop drops!",
                    true,
                ));
                items.push(MenuItem::toggle("Drunk Mode", self.player_drunk_mode, Action::ToggleDrunkMode, "Classic staggered walking weave while on foot!", true));
                items.push(MenuItem::toggle("Auto-Clean", self.player_auto_clean, Action::ToggleAutoClean, "Continuously cleans dirt, mud and damage decals off your character.", true));
                items.push(MenuItem::toggle(
                    "No Slow-Mo Cams",
                    self.disable_cinematic_slowmo,
                    Action::ToggleDisableCinematicSlowmo,
                    "Blocks unwanted death, arrest, crash & killcam slow-motion (persisted)!",
                    true,
                ));
                items.push(MenuItem::sep("---Recovery & Utility---"));
                items.push(MenuItem::option("Unstick Player", Action::ClearPlayerTasks, "Immediately cancels stuck animations or tasks so you can move freely.", true));
                items.push(MenuItem::toggle(
                    "Disable Hunger & Tiredness",
                    self.disable_hunger_tiredness,
                    Action::ToggleDisableHungerTiredness,
                    "Freezes hunger & fatigue decay so your character stays rested & fed!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Fatigue",
                    Action::ClearTirednessEyeBags(false),
                    "Clears character fatigue & dark under-eye bags cleanly!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Fresh Face",
                    Action::ClearTirednessEyeBags(true),
                    "Clears fatigue, skin grime, blood decals & eye-bags in one click!",
                    true,
                ));
                items.push(MenuItem::option("Use Scenario", Action::UseNearestScenario, "Sit on bench, lean, use ATM, or trigger the nearest world prop scenario!", true));
                items.push(MenuItem::option("Force Ragdoll", Action::ForcePlayerRagdoll, "Unfreezes & triggers a brief ragdoll tumble on your character!", true));
                items.push(MenuItem::option("Fix World Prompts", Action::FixWorldPrompts, "Fixes broken NPC/Safe/Cashier prompts & resets stuck freeze flags!", true));
                items.push(MenuItem::option("Max All Stats", Action::MaxAllPlayerStats, "Maxes Health, Armor, Survival Cores, Stamina, Special Bar & Combat Flags!", true));
            }

            SubmenuId::InventoryItems => {
                let cat_lbl = self
                    .inventory_categories
                    .get(self.inventory_category_idx)
                    .map(String::as_str)
                    .unwrap_or("All");
                let qty = INVENTORY_QTY_PRESETS[self.inventory_qty_idx % INVENTORY_QTY_PRESETS.len()];
                let search_lbl = if self.inventory_search.is_empty() {
                    "Search Inventory Items...".into()
                } else {
                    format!("Search: \"{}\"", self.inventory_search)
                };
                items.push(MenuItem::sep("---Quick Packs & Controls---"));
                items.push(MenuItem::option(
                    "Give Buffs & Meds Pack",
                    Action::GiveInventoryBuffsPack,
                    "Grants medical kits, stimulants, vitality buffs & recovery gear into inventory!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Give Tools & Heist Gear Kit",
                    Action::GiveInventoryToolsKit,
                    "Instantly grants tracker jammers, lockpicks, bolt cutters, key cloner, plate changer & gear!",
                    true,
                ));
                items.push(MenuItem::sep("---Backpacks & Functional Carry Bags---"));
                for (bag_idx, (bag_lbl, bag_desc)) in [
                    ("Equip Functional Backpack", "Adds & equips the carry Backpack into your active inventory & duffel slot!"),
                    ("Equip Functional Duffel Bag", "Adds & equips the Duffel Bag into your active inventory & duffel slot!"),
                    ("Equip Functional Stash Bag", "Adds & equips the Stash Bag into your active inventory & duffel slot!"),
                    ("Equip Explosives Carry Bag", "Adds & equips the Explosives Bag into your active inventory & duffel slot!"),
                    ("Equip Tote Carry Bag", "Adds & equips the Tote Bag into your active inventory & duffel slot!"),
                    ("Equip Briefcase", "Adds & equips the Briefcase into your active inventory & duffel slot!"),
                    ("Equip Cooler Box", "Adds & equips the Cooler into your active inventory & duffel slot!"),
                    ("Equip Supply Crate", "Adds & equips the Crate into your active inventory & duffel slot!"),
                    ("Equip Wallet", "Adds & equips the Wallet into your active inventory!"),
                ]
                .iter()
                .enumerate()
                {
                    items.push(MenuItem::option(
                        bag_lbl,
                        Action::EquipFunctionalBag(bag_idx as u8),
                        bag_desc,
                        true,
                    ));
                }
                items.push(MenuItem::option(
                    "Remove / Unequip Carry Bag",
                    Action::RemoveFunctionalBag,
                    "Removes your equipped carry bag GUID from inventory & clears the MetaPed duffel slot!",
                    true,
                ));
                items.push(MenuItem::sep("---All Inventory Items---"));
                items.push(MenuItem::option(
                    &format!("Give All in Category ({cat_lbl}, x{qty})"),
                    Action::GiveInventoryCurrentCategory,
                    "Grants up to 48 items matching the active category & search filter at the chosen quantity!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Item Category",
                    cat_lbl.into(),
                    Action::CycleInventoryCategory,
                    "Filter 15 inventory categories (Medical, Buffs, Food, Drinks, Tools & Valuables)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Grant Quantity",
                    format!("x{qty}"),
                    Action::CycleInventoryQuantity,
                    "Choose stack count per click (x1 / x5 / x10 / x25 / x50)",
                    true,
                ));
                items.push(MenuItem::option(
                    &search_lbl,
                    Action::OpenTextPrompt(TextPromptKind::InventorySearch),
                    "Search consumables, buffs, drugs, drinks, tools, or hex hash!",
                    true,
                ));
                if !self.inventory_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Inventory Search",
                        Action::ClearInventorySearch,
                        "Show all items in the selected category",
                        true,
                    ));
                }
                const MAX_VISIBLE_INV_ROWS: usize = 250;
                let matched = self.filtered_inventory_indices.len();
                let header = if matched > MAX_VISIBLE_INV_ROWS {
                    format!("---Items ({MAX_VISIBLE_INV_ROWS} of {matched} — Filter/Search)---")
                } else {
                    format!("---Items ({matched} / {})---", self.inventory_catalog.len())
                };
                items.push(MenuItem::sep(&header));
                for &idx in self.filtered_inventory_indices.iter().take(MAX_VISIBLE_INV_ROWS) {
                    let it = &self.inventory_catalog[idx];
                    let row = truncate_menu_label(&it.name, 36);
                    let desc = truncate_menu_label(
                        &if it.desc.is_empty() {
                            format!("Give x{qty} [{}] {} (0x{:08X})", it.category, it.name, it.item_hash)
                        } else {
                            format!("[{}] {} (x{qty}) — {}", it.category, it.name, it.desc)
                        },
                        90,
                    );
                    items.push(MenuItem::option(
                        &row,
                        Action::GiveCatalogInventoryItem(idx),
                        &desc,
                        true,
                    ));
                }
                if matched == 0 {
                    items.push(MenuItem::tag(
                        "No Inventory Items Matched",
                        "0 Found".into(),
                        "Ensure karmaStuff/names.json (Schema v5) is present (Ctrl+F7 to reload) or clear search.",
                        true,
                    ));
                }
            }

            SubmenuId::SurvivalCores => {
                items.push(MenuItem::sep("---Health, Cores & Proofs---"));
                items.push(MenuItem::submenu("Damage Proofs", SubmenuId::PlayerProofs, "Toggle individual Bullet, Fire, Collision, Melee, Explosion & Projectile proofs.", true));
                items.push(MenuItem::option("Refill All Cores", Action::ReplenishAllCores, "Refills Health, Armor, Hunger/Survival Cores, Stamina & Special Ability Bar!", true));
                items.push(MenuItem::toggle("Infinite Cores", self.player_inf_cores_special, Action::ToggleInfCoresSpecial, "Continuously locks survival cores, metabolism, stamina & special bar at 100%!", true));
                items.push(MenuItem::toggle(
                    "Partner God Mode",
                    self.cfg.partner_god_mode,
                    Action::TogglePartnerGodMode,
                    "Makes your AI partner protagonist invincible during missions & freeroam!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Disable Hunger & Tiredness",
                    self.disable_hunger_tiredness,
                    Action::ToggleDisableHungerTiredness,
                    "Freezes hunger & fatigue decay so your character stays rested & fed!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Keep Dirt & Blood",
                    self.cfg.god_keep_dirt_blood,
                    Action::ToggleGodKeepDirtBlood,
                    "Keeps battle dirt, mud & blood decals while God Mode or Infinite Cores is ON.",
                    true,
                ));
                items.push(MenuItem::option("Clean Blood & Dirt", Action::CleanPedDamage, "Clears blood splatters, mud & wound decals off your character!", true));
                items.push(MenuItem::option("Clear Bounty & Heat", Action::ClearBountyAndHeat, "Clears global bounty state, bounty flag & active wanted stars!", true));
                items.push(MenuItem::toggle("Infinite Focus", self.player_eagle_eye, Action::ToggleEagleEye, "Continuously refills Focus / Special Ability bar only (leaves health untouched).", true));
                items.push(MenuItem::toggle("CCTV Stealth Shield", self.player_cctv_shield, Action::ToggleCctvStealthShield, "Shields you from security cameras, witnesses & crime recognition!", true));
                items.push(MenuItem::toggle("No Civilian Panic", self.player_no_open_carry_panic, Action::ToggleNoOpenCarryPanic, "Holding firearms in public no longer panics nearby civilians!", true));
                items.push(MenuItem::sep("---Combat & Realism---"));
                items.push(MenuItem::toggle("No Witnesses", self.player_no_witnesses, Action::ToggleNoWitnesses, "Prevents nearby NPCs from witnessing or reporting crimes!", true));
                items.push(MenuItem::toggle("One-Shot Enemies", self.player_one_shot_npcs, Action::ToggleOneShotNpcs, "Nearby hostile & roaming NPCs go down in a single hit!", true));
                items.push(MenuItem::toggle("Never Drown", self.player_never_drown, Action::ToggleNeverDrown, "Infinite underwater breath (even inside sinking vehicles)!", true));
                items.push(MenuItem::toggle("Bulletproof in Cars", self.player_bulletproof_in_veh, Action::ToggleBulletproofInVeh, "Gunfire cannot hit you while seated inside any vehicle!", true));
                items.push(MenuItem::toggle("Keep Engine On", self.player_leave_engine_on, Action::TogglePedConfigFlag(72), "Leaves vehicle engine & headlights running when you step out!", true));
                items.push(MenuItem::toggle("No Auto-Holster", self.player_no_auto_holster, Action::TogglePedConfigFlag(108), "Keeps your weapon drawn instead of auto-holstering!", true));
                items.push(MenuItem::toggle("No Melee Knockout", self.player_no_melee_ko, Action::TogglePedConfigFlag(242), "Prevents getting knocked out during melee brawls!", true));
                items.push(MenuItem::toggle("Never Lose Hat", self.player_keep_props, Action::TogglePedConfigFlag(310), "Keeps hats, helmets & sunglasses securely on during hits!", true));
                items.push(MenuItem::toggle("Force Stealth Stance", self.player_stealth_stance, Action::TogglePedConfigFlag(123), "Enters stealth crouch stance immediately!", true));
            }

            SubmenuId::PlayerProofs => {
                const PROOFS: &[(u32, &str, &str)] = &[
                    (0, "Bullet Proof", "Immune to gunfire damage (eDamageProofFlags::Bullets = 0)"),
                    (1, "Fire Proof", "Immune to flames & burning (eDamageProofFlags::Flames = 1)"),
                    (2, "Collision Proof", "Immune to crash & fall impact (eDamageProofFlags::Collisions = 2)"),
                    (3, "Melee Proof", "Immune to melee & punches (eDamageProofFlags::Melee = 3)"),
                    (6, "Explosion Proof", "Immune to blast waves (eDamageProofFlags::Explosions = 6)"),
                    (11, "Projectile Proof", "Immune to rockets & grenades (eDamageProofFlags::Projectiles = 11)"),
                ];
                items.push(MenuItem::toggle("All-Proof God Mode", self.player_invincible, Action::TogglePlayerInvincible, "Master invincibility toggle (DPF_NotDamagedByAnything = 4)", true));
                items.push(MenuItem::sep("---Individual Damage Proofs---"));
                for &(flag, name, desc) in PROOFS {
                    let on = (self.player_proofs_mask & (1u32 << flag)) != 0;
                    items.push(MenuItem::toggle(name, on, Action::TogglePlayerProof(flag), desc, true));
                }
            }

            SubmenuId::CashEditor => {
                let d = hook::live_diag_snapshot();
                let fmt_dollars = |dollars: i64| -> String {
                    let sign = if dollars < 0 { "-" } else { "" };
                    let raw = dollars.unsigned_abs().to_string();
                    let mut out = String::with_capacity(raw.len() + raw.len() / 3 + 2);
                    for (i, ch) in raw.chars().rev().enumerate() {
                        if i > 0 && i % 3 == 0 {
                            out.push(',');
                        }
                        out.push(ch);
                    }
                    let formatted: String = out.chars().rev().collect();
                    format!("{sign}${formatted}")
                };
                let fmt_bal_cap = |bal: i64, cap: i64| -> String {
                    let b = fmt_dollars(bal);
                    if cap < 0 {
                        format!("{b} / Unlim")
                    } else if cap > 0 {
                        let c = if cap >= 1_000_000 && cap % 1_000_000 == 0 {
                            format!("${}M", cap / 1_000_000)
                        } else if cap >= 1_000 && cap % 1_000 == 0 {
                            format!("${}K", cap / 1_000)
                        } else {
                            fmt_dollars(cap)
                        };
                        format!("{b} / {c}")
                    } else {
                        b
                    }
                };
                items.push(MenuItem::sep("---Live Story Mode Balances---"));
                items.push(MenuItem::tag("Pocket Cash", fmt_bal_cap(d.cash_pocket, d.cap_pocket), "Live Pocket cash / engine cap (shop-spendable, top-right green icon)", true));
                items.push(MenuItem::tag("Checking (BuckMe)", fmt_bal_cap(d.cash_wallet, d.cap_wallet), "Live BuckMe Checking balance / cap (purple icon & Phone Checking)", true));
                items.push(MenuItem::tag("Phone Savings", fmt_bal_cap(d.cash_savings, d.cap_savings), "Live Phone Banking Savings balance / cap (matches Phone Savings 1:1!)", true));
                items.push(MenuItem::tag("Safe / Stash Bag", fmt_bal_cap(d.cash_bank, d.cap_safe), "Live Safehouse Safe / Stash Bag balance / cap (top-right green bag icon)", true));
                items.push(MenuItem::tag(
                    "Total Net Cash",
                    fmt_dollars(
                        d.cash_pocket
                            .saturating_add(d.cash_wallet)
                            .saturating_add(d.cash_savings)
                            .saturating_add(d.cash_bank),
                    ),
                    "Combined Pocket + Checking + Phone Savings + Safe / Stash Bag balance",
                    true,
                ));
                items.push(MenuItem::option("Refresh Balances", Action::RefreshCashBalances, "Queries live Pocket, Checking, Phone Savings & Safe balances!", true));
                items.push(MenuItem::option(
                    "Unlock Bank & Workshops",
                    Action::UnlockBankAndWorkshops,
                    "Unfreezes Checking & Phone Savings accounts and unlocks car workshops right away!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Wallet (Pocket Cash)",
                    self.player_lock_wallet,
                    Action::ToggleLockWallet,
                    "Pins Pocket Cash (refunds spending even from $0, trims pickups).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock BuckMe (Checking)",
                    self.player_lock_buckme,
                    Action::ToggleLockBuckMe,
                    "Prevents BuckMe Checking from dropping on spend (earnings stay).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Cash",
                    self.player_lock_cash,
                    Action::ToggleLockCash,
                    "Freezes your current cash balances so spending never deducts money.",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Free Purchases",
                    self.cfg.free_purchases,
                    Action::ToggleFreePurchases,
                    "Sets shop catalog prices to $0 so items cost nothing (restored when off).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Unlock Cash Caps (Spendable)",
                    self.unlock_cash_caps || hook::cash_caps_unlocked(),
                    Action::ToggleUnlockCashCaps,
                    "Raises Pocket, Checking, Phone Savings & Safe caps (persists across reloads!)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Cash Cap Limit",
                    fmt_dollars(self.cfg.custom_cash_cap),
                    Action::CycleCashCapLimit,
                    "Global cap preset ($20K..$25M/slot; up to $200M Checking / $125M Savings safely!)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Set Custom Cash Cap...",
                    Action::OpenTextPrompt(TextPromptKind::SetCustomCashCap),
                    "Type any exact custom dollar cap per slot ($1,000 - $25,000,000; anti-overflow!)",
                    true,
                ));
                let sav_cap_val = if self.cfg.custom_savings_cap <= 0 {
                    "Follow Cash Cap".to_owned()
                } else {
                    fmt_dollars(self.cfg.custom_savings_cap)
                };
                items.push(MenuItem::slider(
                    "Phone Savings Cap",
                    sav_cap_val,
                    Action::CycleSavingsCapLimit,
                    "Dedicated Phone Savings limit (Follow Cash Cap or $5K..$25M/slot; zero overflow!)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Set Custom Savings Cap...",
                    Action::OpenTextPrompt(TextPromptKind::SetCustomSavingsCap),
                    "Type an exact Phone Savings limit (0 = Follow Cash Cap, or $1K - $25M/slot)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Repair Overflowed Cash Caps",
                    Action::RepairOverflowedCashCaps,
                    "Heals broken BuckMe Limit $0K / Max Balance Reached & clamps caps to <= $25M/slot!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Repair BuckMe Accounts",
                    Action::RepairBuckMeAccounts,
                    "Merges duplicate bank containers & rebalances Savings tiers ($0 cash lost)!",
                    true,
                ));
                let acct_names = [
                    "Pocket Cash",
                    "Checking (BuckMe)",
                    "Phone Savings",
                    "Safe / Stash Bag",
                ];
                let acct_short = [
                    "Pocket Cash",
                    "BuckMe",
                    "Phone Savings",
                    "Safe / Bag",
                ];
                let acct_idx = (self.cash_account_idx as usize) % acct_names.len();
                let acct_lbl = acct_names[acct_idx];
                let acct_tag = acct_short[acct_idx];
                items.push(MenuItem::sep("---Add Cash---"));
                items.push(MenuItem::slider(
                    "Cash Account",
                    acct_lbl.into(),
                    Action::CycleCashAccount,
                    "Select account: Pocket Cash, Checking / Wallet, Phone Savings, or Safe / Bag!",
                    true,
                ));
                items.push(MenuItem::option(&format!("Add $1,000 ({acct_tag})"), Action::AddStoryCashSelected(1_000), "Adds +$1,000 natively into the selected account slot (updates HUD & Phone)!", true));
                items.push(MenuItem::option(&format!("Add $10,000 ({acct_tag})"), Action::AddStoryCashSelected(10_000), "Adds +$10,000 natively into the selected account slot (updates HUD & Phone)!", true));
                items.push(MenuItem::option(&format!("Add $100,000 ({acct_tag})"), Action::AddStoryCashSelected(100_000), "Adds +$100,000 natively into the selected account slot (updates HUD & Phone)!", true));
                items.push(MenuItem::option(&format!("Add $1,000,000 ({acct_tag})"), Action::AddStoryCashSelected(1_000_000), "Adds +$1,000,000 natively into the selected account slot (updates HUD & Phone)!", true));
                items.push(MenuItem::option(&format!("Add $10,000,000 ({acct_tag})"), Action::AddStoryCashSelected(10_000_000), "Adds +$10,000,000 natively into the selected account slot (updates HUD & Phone)!", true));
                items.push(MenuItem::option(&format!("Set Exact Cash... ({acct_tag})"), Action::OpenTextPrompt(TextPromptKind::SetCustomCash), "Type an exact dollar balance for the selected account — 100% native & spendable!", true));
                items.push(MenuItem::sep("---Remove Cash---"));
                items.push(MenuItem::option(&format!("Remove $1,000 ({acct_tag})"), Action::RemoveStoryCashSelected(1_000), "Subtracts -$1,000 natively from the selected account (safely clamped >= $0)!", true));
                items.push(MenuItem::option(&format!("Remove $10,000 ({acct_tag})"), Action::RemoveStoryCashSelected(10_000), "Subtracts -$10,000 natively from the selected account (safely clamped >= $0)!", true));
                items.push(MenuItem::option(&format!("Remove $100,000 ({acct_tag})"), Action::RemoveStoryCashSelected(100_000), "Subtracts -$100,000 natively from the selected account (safely clamped >= $0)!", true));
                items.push(MenuItem::option(&format!("Remove $1,000,000 ({acct_tag})"), Action::RemoveStoryCashSelected(1_000_000), "Subtracts -$1,000,000 natively from the selected account (clamped >= $0)!", true));
                items.push(MenuItem::option(&format!("Remove $10,000,000 ({acct_tag})"), Action::RemoveStoryCashSelected(10_000_000), "Subtracts -$10,000,000 natively from the selected account (clamped >= $0)!", true));
                items.push(MenuItem::option(&format!("Remove Custom Cash... ({acct_tag})"), Action::OpenTextPrompt(TextPromptKind::RemoveCustomCash), "Type a custom dollar amount to subtract natively from the selected account!", true));
                items.push(MenuItem::option(&format!("Zero Out Account ({acct_tag})"), Action::ZeroStoryCashSelected, "Resets the selected Story Mode account balance cleanly to $0!", true));
            }

            SubmenuId::WardrobeOutfits => {
                let ped_spec = PreviewSpec {
                    kind: PreviewKind::Ped,
                    title: format!("Outfit Reroll #{}", self.wardrobe_seed),
                    subtitle: "Native MetaPed & Variation Controls".into(),
                    badge: "WARDROBE".into(),
                    exact_slug: format!("outfit_seed_{}", self.wardrobe_seed),
                    hash_hex: String::new(),
                    category_slug: "metro_npc".into(),
                };
                items.push(MenuItem::sep("---Quick Strip & Base Presets---"));
                items.push(MenuItem::option(
                    "Strip All Clothes (Player)",
                    Action::StripPlayerClothes,
                    "Removes outer clothes (shirts, pants, shoes, hats, gear) while keeping body intact!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Underwear Only Preset (Player)",
                    Action::ApplyPlayerUnderwearPreset,
                    "Applies the shared minimal underwear-only MetaPed preset for both protagonists!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restore Pre-Strip / Default Outfit (Player)",
                    Action::RestoreDefaultOutfit,
                    "Restores your pre-strip custom look (hair, clothes & tattoos) or default outfit!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Strip Clothes (Nearby World NPCs)",
                    Action::StripNearbyNpcsClothes,
                    "Strips removable outer clothing off nearby world NPCs within 80m in one batch!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Continuous Strip World NPCs",
                    self.strip_world_npcs,
                    Action::ToggleStripWorldNpcs,
                    "Continuously strips wearable clothing off nearby world NPCs cleanly with zero frame hitch!",
                    true,
                ));
                let strip_g_lbl = STRIP_NPC_GENDER_MODES
                    [(self.cfg.strip_npc_gender_filter as usize).min(STRIP_NPC_GENDER_MODES.len() - 1)];
                items.push(MenuItem::slider(
                    "Strip NPCs Gender Filter",
                    strip_g_lbl.into(),
                    Action::CycleStripNpcGenderFilter,
                    "Filter which NPCs get stripped: All, Female Only, or Male Only!",
                    true,
                ));

                items.push(MenuItem::sep("---Saved Outfits, Part Saver & Hair---"));
                items.push(MenuItem::toggle(
                    "Front-Facing Preview Camera",
                    self.wardrobe_preview_cam,
                    Action::ToggleWardrobePreviewCam,
                    "Frames your face & outfit to the right of the menu (releases on exit)!",
                    true,
                ));
                if self.wardrobe_preview_cam {
                    items.push(MenuItem::slider(
                        "Preview Camera Angle",
                        format!("{:+.0} deg", self.wardrobe_preview_cam_yaw),
                        Action::AdjustWardrobePreviewCamYaw,
                        "Rotate front-facing preview camera (-180 to +180 deg; Enter resets 0)!",
                        true,
                    ));
                }
                items.push(MenuItem::toggle(
                    "Lock Custom Hair in Closets",
                    self.lock_custom_grooming,
                    Action::ToggleLockCustomGrooming,
                    "Keeps custom Hair, Hair Color & Facial Hair intact after closet swaps!",
                    true,
                ));
                if self.lock_custom_grooming {
                    items.push(
                        MenuItem::option(
                            "Snapshot Current Hair & Grooming",
                            Action::CaptureCustomGroomingLock,
                            "Saves your live Hair, Hair Color & Facial Hair into the closet lock!",
                            true,
                        )
                        .with_tag(format!("{} Locked", hook::locked_grooming_count())),
                    );
                }
                items.push(MenuItem::submenu(
                    &format!("Saved Outfits & Body ({})", self.saved_outfits.len()),
                    SubmenuId::SavedOutfits,
                    "Save, load & delete full outfits (MetaPed items, base handle, height & body morphs)!",
                    true,
                ));
                items.push(MenuItem::option("Save Current Outfit + Body... (.json)", Action::OpenTextPrompt(TextPromptKind::SaveOutfit), "Saves full look (hair, beard, makeup, tattoos, clothes & body) to Outfits/<name>.json", true));
                items.push(MenuItem::submenu(
                    "Clothing Part Saver & Transfer",
                    SubmenuId::WardrobePartTransfer,
                    "Inspect, copy, save & transfer individual clothing parts across Player, Custom Skins & NPCs!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Take Nearest NPC's Outfit (1-Click Exact)",
                    Action::TakeNearestNpcOutfit,
                    "Copies every live clothing item & variation from nearest NPC and equips 1:1 onto you!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Clothing, Hair & Accessories ({})", self.wardrobe_items_catalog.len()),
                    SubmenuId::WardrobeItemsBrowser,
                    "Browse & stack 9,665 hairstyles, hats, shades, bags, shirts & dresses with filters!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Apply Component Hash / ID...",
                    Action::OpenTextPrompt(TextPromptKind::ApplyWardrobeHash),
                    "Type or Ctrl+V paste any 32-bit hex clothing/hair item hash to equip directly!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Tattoo Studio ({} Tattoos)", self.tattoo_catalog.len()),
                    SubmenuId::TattooStudio,
                    "Apply 1,458 catalog tattoos across 13 zones or 1-click remove ALL tattoos live!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Wear Character Appearance (Keep Protag Rig)",
                    SubmenuId::PlayerModelChanger,
                    "Shortcut to Wear Appearance Mode: wear any NPC's look on your protagonist rig!",
                    true,
                ));
                if !self.saved_outfits.is_empty() {
                    items.push(MenuItem::sep(&format!("---Quick Load Saved Outfits ({})---", self.saved_outfits.len())));
                    for (idx, name) in self.saved_outfits.iter().enumerate() {
                        items.push(MenuItem::option(
                            name,
                            Action::LoadSavedOutfit(idx),
                            "Loads & applies saved full outfit (base, stacked items & morphs) from Outfits/",
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Ped,
                            title: name.clone(),
                            subtitle: "Saved Wardrobe Outfit".into(),
                            badge: "OUTFIT".into(),
                            exact_slug: slugify(name),
                            hash_hex: String::new(),
                            category_slug: "metro_npc".into(),
                        }));
                    }
                }

                items.push(MenuItem::sep("---Backpacks & Functional Carry Bags---"));
                for (bag_idx, bag_lbl) in [
                    "Equip Functional Backpack",
                    "Equip Functional Duffel Bag",
                    "Equip Functional Stash Bag",
                    "Equip Explosives Carry Bag",
                    "Equip Tote Carry Bag",
                    "Equip Briefcase",
                    "Equip Cooler Box",
                    "Equip Supply Crate",
                    "Equip Wallet",
                ]
                .iter()
                .enumerate()
                {
                    items.push(MenuItem::option(
                        bag_lbl,
                        Action::EquipFunctionalBag(bag_idx as u8),
                        "Equips this functional carry container in both inventory & MetaPed duffel bag slot!",
                        true,
                    ));
                }
                items.push(MenuItem::option(
                    "Remove / Unequip Carry Bag",
                    Action::RemoveFunctionalBag,
                    "Unequips and removes the functional bag from both inventory & MetaPed duffel slot!",
                    true,
                ));

                items.push(MenuItem::sep("---Variation Randomizer & Texture Variants---"));
                items.push(MenuItem::option("Cycle Equipped Outfit Textures (Fix Dark Look)", Action::CycleEquippedOutfitTextures, "Steps every worn clothing item to its next texture/color variation!", true));
                items.push(MenuItem::option("Randomize Equipped Outfit Textures (Bright/Alt)", Action::RandomizeEquippedOutfitTextures, "Randomizes texture & color variations across all currently worn clothing!", true));
                items.push(MenuItem::option("Randomize Outfit (Full Reroll)", Action::RandomizeWardrobe, "Streams & applies a random valid Story Mode outfit on your character!", true).with_preview_spec(ped_spec.clone()));
                items.push(MenuItem::slider("Wardrobe Preset Index", format!("Preset #{}", self.wardrobe_seed), Action::AdjustWardrobeSeed, "Steps across Story Mode outfit presets (applies immediately)!", true).with_preview_spec(ped_spec));

                items.push(MenuItem::sep(&format!("---Story Mode Outfits ({})---", self.live_outfits.len())));
                let active_h = hook::active_outfit_handle();
                let active_id_lbl = if let Some(pos) =
                    self.live_outfits.iter().position(|o| active_h != 0 && o.handle == active_h)
                {
                    if self.cfg.developer_mode {
                        format!("#{pos} / {} (0x{active_h:08X})", self.live_outfits.len())
                    } else {
                        format!("#{pos} / {}", self.live_outfits.len())
                    }
                } else if active_h != 0 {
                    format!("0x{active_h:08X}")
                } else if !self.live_outfits.is_empty() {
                    format!("#{} / {}", self.active_outfit_idx, self.live_outfits.len())
                } else {
                    "Not Scanned".into()
                };
                items.push(MenuItem::tag("Active Outfit ID", active_id_lbl, "Currently worn outfit index.", true));
                items.push(MenuItem::option(
                    "Apply Outfit by Numeric ID / Hash...",
                    Action::OpenTextPrompt(TextPromptKind::ApplyOutfitById),
                    "Type an outfit index (e.g. 15 or #60), hex hash, or outfit name!",
                    true,
                ));
                let scan_o_lbl = if self.live_outfits.is_empty() {
                    "Scan Story Outfits".into()
                } else {
                    format!("Rescan Story Outfits ({} Found)", self.live_outfits.len())
                };
                items.push(MenuItem::option(&scan_o_lbl, Action::ScanLiveOutfits, "Scans all available outfits for your active character!", true));
                if self.cfg.developer_mode {
                    let w_copy_lbl = if self.last_equipped_wardrobe_hash32 != 0 {
                        format!("Copy Item Hash (0x{:08X})", self.last_equipped_wardrobe_hash32)
                    } else {
                        "Copy Last Equipped Item Hash".into()
                    };
                    items.push(MenuItem::option(
                        &w_copy_lbl,
                        Action::CopyLastHash(3),
                        "Copies the last equipped wardrobe component hex ID to your clipboard!",
                        true,
                    ));
                }
                items.push(MenuItem::slider(
                    "Gender Filter",
                    self.gender_filter_display_label(self.outfit_gender_filter_idx),
                    Action::CycleOutfitGenderFilter,
                    "Filter outfits by Auto (Current Ped), Male, Female, Unisex, or All!",
                    true,
                ));
                let osearch_lbl = if self.outfit_search.is_empty() {
                    "Search Outfits...".into()
                } else {
                    format!("Search: \"{}\"", self.outfit_search)
                };
                items.push(MenuItem::option(
                    &osearch_lbl,
                    Action::OpenTextPrompt(TextPromptKind::OutfitSearch),
                    "Filter live outfits by name, index (#15), or hex hash",
                    true,
                ));
                if !self.outfit_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Outfit Search",
                        Action::ClearOutfitSearch,
                        "Show all scanned outfits",
                        true,
                    ));
                }
                if !self.live_outfits.is_empty() {
                    let cur_idx = self.active_outfit_idx % self.live_outfits.len();
                    let cur_o = &self.live_outfits[cur_idx];
                    items.push(MenuItem::slider(
                        "Outfit Numeric ID Stepper",
                        format!("#{cur_idx} / {} (0x{:08X})", self.live_outfits.len(), cur_o.handle),
                        Action::CycleLiveOutfit,
                        "Left/Right steps exact numeric outfit ID (#0..#N-1) & applies immediately live!",
                        true,
                    ));
                    const MAX_VISIBLE_OUTFIT_ROWS: usize = 300;
                    let matched = self.filtered_outfit_indices.len();
                    if matched != self.live_outfits.len() {
                        items.push(MenuItem::sep(&format!(
                            "---Matched Outfits ({matched} / {})---",
                            self.live_outfits.len()
                        )));
                    }
                    let active_gender = match self.effective_active_metaped_type() {
                        0 => "M",
                        1 => "F",
                        _ => "U",
                    };
                    for &idx in self.filtered_outfit_indices.iter().take(MAX_VISIBLE_OUTFIT_ROWS) {
                        let o = &self.live_outfits[idx];
                        let glbl = crate::names::lookup_outfit_gender(o.handle)
                            .map(|g| crate::names::gender_label(&g))
                            .unwrap_or("Unisex");
                        let clean_name = crate::names::format_outfit_for_gender(&o.name, active_gender);
                        let desc = if self.cfg.developer_mode {
                            format!(
                                "{glbl} · Outfit #{idx} (0x{:08X}, preset #{})",
                                o.handle, o.preset_idx
                            )
                        } else {
                            format!("{glbl} · Outfit #{idx}")
                        };
                        let row_label = truncate_menu_label(&format!("#{idx:03} — {clean_name}"), 36);
                        items.push(MenuItem::option(
                            &row_label,
                            Action::ApplyLiveOutfit(idx),
                            &desc,
                            true,
                        ));
                    }
                    if matched > MAX_VISIBLE_OUTFIT_ROWS {
                        items.push(MenuItem::tag(
                            "More Outfits Available",
                            format!("Showing {MAX_VISIBLE_OUTFIT_ROWS} of {matched} — use Search/Stepper"),
                            "Use Search Outfits or the Numeric ID Stepper above for instant access",
                            true,
                        ));
                    }
                    if matched == 0 {
                        items.push(MenuItem::tag(
                            "No Outfits Match Search",
                            "0 Found".into(),
                            "Clear Outfit Search above to show all outfits.",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::SavedOutfits => {
                items.push(MenuItem::option(
                    "Save Current Outfit + Body... (.json)",
                    Action::OpenTextPrompt(TextPromptKind::SaveOutfit),
                    "Saves full look (hair, beard, makeup, tattoos, clothes & body) to Outfits/<name>.json",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Delete Mode (Select To Remove)",
                    self.saved_outfit_delete_mode,
                    Action::ToggleSavedOutfitDeleteMode,
                    "When ON, pressing Enter on a saved outfit permanently deletes its file from Outfits/!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Keep Protagonist on NPC Outfits",
                    self.cfg.keep_protag_on_saved_npc_outfit,
                    Action::ToggleKeepProtagOnSavedNpcOutfit,
                    "Applies saved NPC looks onto Lucia/Jason without losing character switching.",
                    true,
                ));
                items.push(MenuItem::sep(&format!("---Saved Outfits ({})---", self.saved_outfits.len())));
                if self.saved_outfits.is_empty() {
                    items.push(MenuItem::tag(
                        "No Saved Outfits Yet",
                        "Empty".into(),
                        "Select 'Save Current Outfit + Body...' above to save your current look!",
                        true,
                    ));
                } else {
                    for (idx, name) in self.saved_outfits.iter().enumerate() {
                        let (label, action, desc) = if self.saved_outfit_delete_mode {
                            (
                                format!("[DELETE] {name}"),
                                Action::DeleteSavedOutfit(idx),
                                "Permanently deletes this saved outfit .json from karmaStuff/Outfits/!",
                            )
                        } else {
                            (
                                name.clone(),
                                Action::LoadSavedOutfit(idx),
                                "Loads base outfit, stacked items, physique & body morphs from Outfits/!",
                            )
                        };
                        items.push(
                            MenuItem::option(&label, action, desc, true).with_preview_spec(
                                PreviewSpec {
                                    kind: PreviewKind::Ped,
                                    title: name.clone(),
                                    subtitle: if self.saved_outfit_delete_mode {
                                        "Click To Delete Outfit".into()
                                    } else {
                                        "Saved Full Wardrobe Outfit".into()
                                    },
                                    badge: if self.saved_outfit_delete_mode {
                                        "DEL".into()
                                    } else {
                                        "OUTFIT".into()
                                    },
                                    exact_slug: slugify(name),
                                    hash_hex: String::new(),
                                    category_slug: "metro_npc".into(),
                                },
                            ),
                        );
                    }
                }
            }

            SubmenuId::WardrobePartTransfer => {
                let (inspected_mp, inspected) = hook::inspected_metaped_parts();
                let click_mode_lbl = if self.part_click_remove_mode {
                    "Remove Part"
                } else {
                    "Copy Single Part"
                };
                items.push(MenuItem::sep("---Take Nearest NPC Outfit---"));
                items.push(MenuItem::option(
                    "Take Nearest NPC's Outfit (Exact 1:1 Swap)",
                    Action::TakeNearestNpcOutfit,
                    "Copies nearest NPC's clothes & texture swatches, clears old outerwear & equips 1:1!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Take Nearest NPC's Full Look (Keep Protag Rig)",
                    Action::TakeNearestNpcAppearance,
                    "Wears nearest live NPC's full appearance on your protagonist while keeping all moves!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Clear Old Clothes on Full Apply",
                    self.wardrobe_clear_before_apply,
                    Action::ToggleWardrobeClearBeforeApply,
                    "ON: strips old outerwear before applying a copied NPC outfit so parts match 1:1!",
                    true,
                ));
                items.push(MenuItem::sep("---Inspect & Copy Clothes---"));
                items.push(MenuItem::option(
                    "Copy My Current Outfit",
                    Action::PartTransferCopySelf,
                    "Copies your character's live worn clothing parts straight into Part Transferrer!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Inspect Current Ped Clothes",
                    Action::InspectPedParts(false),
                    "Reads every live equipped MetaPed clothing/hair part from your current character!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Copy Nearest NPC's Clothes",
                    Action::InspectPedParts(true),
                    "Reads & copies every live equipped MetaPed clothing part from the nearest NPC (25m)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Copy All Inspected -> Clipboard",
                    Action::CopyAllInspectedParts,
                    "Copies all currently inspected clothing parts into the Cross-Ped Transfer clipboard!",
                    true,
                ));
                let clip_or_insp_cnt = if !self.part_clipboard.is_empty() {
                    self.part_clipboard.len()
                } else {
                    inspected.len()
                };
                items.push(MenuItem::option(
                    &format!("Save Clipboard Preset ({clip_or_insp_cnt})... (.json)"),
                    Action::OpenTextPrompt(TextPromptKind::SavePartPreset),
                    "Saves all copied/inspected clothing parts to karmaStuff/saved_outfits.json!",
                    true,
                ));
                items.push(MenuItem::sep("---Apply Cross-Ped Transfer---"));
                items.push(MenuItem::option(
                    &format!("Apply Clipboard -> Player ({})", self.part_clipboard.len()),
                    Action::ApplyClipboardParts(false),
                    "Streams & equips copied/saved clothing parts directly onto your current ped (skeleton-safe)!",
                    true,
                ));
                items.push(MenuItem::option(
                    &format!("Apply Clipboard -> Nearest NPC ({})", self.part_clipboard.len()),
                    Action::ApplyClipboardParts(true),
                    "Dresses the nearest live world NPC in your copied/saved clothing parts!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Part Row Click Action",
                    click_mode_lbl.into(),
                    Action::TogglePartClickMode,
                    "Choose whether selecting an inspected part below Copies it or Removes its category!",
                    true,
                ));
                if !inspected.is_empty() {
                    let g_lbl = if inspected_mp == 1 { "Female" } else { "Male" };
                    items.push(MenuItem::sep(&format!(
                        "---Inspected Parts ({} | {g_lbl})---",
                        inspected.len()
                    )));
                    for (idx, part) in inspected.iter().enumerate() {
                        let nice = crate::names::lookup_wardrobe_item(part.item_hash)
                            .map(|it| format!("[{}] {}", it.slot, it.name))
                            .unwrap_or_else(|| {
                                format!(
                                    "Item 0x{:08X} (Cat 0x{:08X})",
                                    part.item_hash, part.category_hash
                                )
                            });
                        let row = truncate_menu_label(&nice, 36);
                        let desc = format!(
                            "{} — Item 0x{:08X}, Cat 0x{:08X} (Mode: {click_mode_lbl})",
                            nice, part.item_hash, part.category_hash
                        );
                        items.push(MenuItem::option(
                            &row,
                            Action::InteractInspectedPart(idx),
                            &desc,
                            true,
                        ));
                    }
                }
                if !self.saved_part_presets.is_empty() {
                    items.push(MenuItem::sep(&format!(
                        "---Saved Part Presets ({})---",
                        self.saved_part_presets.len()
                    )));
                    for (idx, preset) in self.saved_part_presets.iter().enumerate() {
                        let row = truncate_menu_label(
                            &format!("{} ({} parts)", preset.name, preset.parts.len()),
                            36,
                        );
                        items.push(MenuItem::option(
                            &row,
                            Action::ApplySavedPartPreset(idx),
                            "Loads preset into clipboard & equips onto Target Ped (Player/NPC)!",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::WardrobeItemsBrowser => {
                let slot_lbl = WARDROBE_SLOT_DEFS[self.wardrobe_item_slot_idx % WARDROBE_SLOT_DEFS.len()].0;
                let matched = self.filtered_wardrobe_item_indices.len();
                let slot_display = format!("{slot_lbl} ({matched})");
                let tgt_lbl = if self.wardrobe_target_npc { "Nearest NPC" } else { "Player" };
                let mp = self.effective_active_metaped_type();
                let gcode = gender_filter_code(self.wardrobe_gender_filter_idx, mp);
                let item_matches_folder = |slot: &str, fidx: u8| -> bool {
                    let Some((_, keys)) = WARDROBE_FOLDER_DEFS.get(fidx as usize) else {
                        return true;
                    };
                    keys.is_empty() || keys.iter().any(|&k| slot.eq_ignore_ascii_case(k))
                };
                let item_matches_gender = |it: &crate::names::WardrobeItemEntry| -> bool {
                    if is_unisex_wardrobe_slot(&it.slot) {
                        true
                    } else {
                        crate::names::gender_matches(&it.gender, gcode)
                    }
                };
                let needle = self.wardrobe_item_search.trim().to_ascii_lowercase();
                let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);

                if let Some(fidx) = self.wardrobe_slot_folder {
                    let folder_lbl = WARDROBE_FOLDER_DEFS
                        .get(fidx as usize)
                        .map(|(lbl, _)| *lbl)
                        .unwrap_or("All Items");
                    let search_lbl = if self.wardrobe_item_search.is_empty() {
                        format!("Search in {folder_lbl}...")
                    } else {
                        format!("Search: \"{}\"", self.wardrobe_item_search)
                    };
                    items.push(MenuItem::option(
                        &search_lbl,
                        Action::OpenTextPrompt(TextPromptKind::WardrobeItemSearch),
                        "Filter items in this wardrobe slot by name.",
                        true,
                    ));
                    if !self.wardrobe_item_search.is_empty() {
                        items.push(MenuItem::option(
                            "Clear Clothing Search",
                            Action::ClearWardrobeItemSearch,
                            "Show all items in this slot folder.",
                            true,
                        ));
                    }
                    items.push(MenuItem::slider(
                        "Target: Player / Nearest NPC",
                        tgt_lbl.into(),
                        Action::ToggleWardrobeTargetNpc,
                        "Equip clothing or hair onto your Player or the Nearest NPC!",
                        true,
                    ));
                    let w9v = hook::wave9_status();
                    let var_lbl = if w9v.last_item_var_count > 0 {
                        format!("#{} / {}", w9v.last_item_var_idx + 1, w9v.last_item_var_count)
                    } else {
                        "Equip Item First".into()
                    };
                    items.push(MenuItem::slider(
                        "Last Equipped Texture / Color Variant",
                        var_lbl,
                        Action::CycleLastWardrobeItemVariant,
                        "Cycles real texture & color variants of your last equipped item!",
                        true,
                    ));
                    let folder_indices: Vec<usize> = self
                        .wardrobe_items_catalog
                        .iter()
                        .enumerate()
                        .filter(|(_, it)| {
                            item_matches_folder(&it.slot, fidx)
                                && item_matches_gender(it)
                                && (needle.is_empty()
                                    || it.name.to_ascii_lowercase().contains(&needle)
                                    || it.slot.to_ascii_lowercase().contains(&needle)
                                    || (!hex_needle.is_empty()
                                        && format!("{:08x}", it.item_hash).contains(hex_needle)))
                        })
                        .map(|(i, _)| i)
                        .collect();
                    const MAX_VISIBLE_WARDROBE_ROWS: usize = 250;
                    let cnt = folder_indices.len();
                    let header = if cnt > MAX_VISIBLE_WARDROBE_ROWS {
                        format!("---{folder_lbl} ({MAX_VISIBLE_WARDROBE_ROWS} of {cnt} — Search)---")
                    } else {
                        format!("---{folder_lbl} ({cnt})---")
                    };
                    items.push(MenuItem::sep(&header));
                    for idx in folder_indices.into_iter().take(MAX_VISIBLE_WARDROBE_ROWS) {
                        let it = &self.wardrobe_items_catalog[idx];
                        let row = truncate_menu_label(&it.name, 36);
                        let glbl = crate::names::gender_label(&it.gender);
                        let desc = if self.cfg.developer_mode {
                            format!("{} · {} (0x{:08X}) -> {tgt_lbl}", folder_lbl, glbl, it.item_hash)
                        } else {
                            format!("{folder_lbl} · {glbl} -> {tgt_lbl}")
                        };
                        items.push(MenuItem::option(
                            &row,
                            Action::EquipWardrobeCatalogItem(idx),
                            &desc,
                            true,
                        ));
                    }
                    if cnt == 0 {
                        items.push(MenuItem::tag(
                            "No Items Matched",
                            "0 Found".into(),
                            "Clear search or adjust Gender Filter (press Back for slots).",
                            true,
                        ));
                    }
                } else {
                    let search_lbl = if self.wardrobe_item_search.is_empty() {
                        "Search Hair / Clothing...".into()
                    } else {
                        format!("Search: \"{}\"", self.wardrobe_item_search)
                    };
                    items.push(MenuItem::sep("---Wardrobe Controls---"));
                    items.push(MenuItem::option(
                        &search_lbl,
                        Action::OpenTextPrompt(TextPromptKind::WardrobeItemSearch),
                        "Search hairstyles, beards, shades, hats, watches, bags, shirts & shoes!",
                        true,
                    ));
                    if !self.wardrobe_item_search.is_empty() {
                        items.push(MenuItem::option(
                            "Clear Clothing Search",
                            Action::ClearWardrobeItemSearch,
                            "Return to clickable wardrobe slot folders.",
                            true,
                        ));
                    }
                    items.push(MenuItem::slider(
                        "Target: Player / Nearest NPC",
                        tgt_lbl.into(),
                        Action::ToggleWardrobeTargetNpc,
                        "Apply hairstyles or clothing onto your Player or the Nearest NPC!",
                        true,
                    ));
                    items.push(MenuItem::slider(
                        "Gender Filter",
                        self.gender_filter_display_label(self.wardrobe_gender_filter_idx),
                        Action::CycleWardrobeGenderFilter,
                        "Filter items by Auto (Current Ped), Male, Female, Unisex, or All!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Front-Facing Preview Camera",
                        self.wardrobe_preview_cam,
                        Action::ToggleWardrobePreviewCam,
                        "Frames your face & outfit to the right of the menu (releases on exit)!",
                        true,
                    ));
                    if self.wardrobe_preview_cam {
                        items.push(MenuItem::slider(
                            "Preview Camera Angle",
                            format!("{:+.0} deg", self.wardrobe_preview_cam_yaw),
                            Action::AdjustWardrobePreviewCamYaw,
                            "Rotate front-facing preview camera (-180 to +180 deg; Enter resets 0)!",
                            true,
                        ));
                    }
                    items.push(MenuItem::toggle(
                        "Lock Custom Hair in Closets",
                        self.lock_custom_grooming,
                        Action::ToggleLockCustomGrooming,
                        "Keeps custom Hair, Hair Color & Facial Hair intact after closet swaps!",
                        true,
                    ));
                    if self.lock_custom_grooming {
                        items.push(
                            MenuItem::option(
                                "Snapshot Current Hair & Grooming",
                                Action::CaptureCustomGroomingLock,
                                "Saves your live Hair, Hair Color & Facial Hair into the closet lock!",
                                true,
                            )
                            .with_tag(format!("{} Locked", hook::locked_grooming_count())),
                        );
                    }
                    items.push(MenuItem::toggle(
                        "Stack Mode (Merge Accessories)",
                        self.wardrobe_stack_mode,
                        Action::ToggleWardrobeStackMode,
                        "ON: stacks individual items cleanly (Hat + Shades + Watch + Bag + Shirt)!",
                        true,
                    ));
                    items.push(MenuItem::toggle(
                        "Hairstyles & Grooming Only",
                        self.wardrobe_grooming_only,
                        Action::ToggleWardrobeGroomingOnly,
                        "Quick-filter exclusively to Hair, Beards, Mustaches & Stubble!",
                        true,
                    ));
                    let w9v = hook::wave9_status();
                    let var_lbl = if w9v.last_item_var_count > 0 {
                        format!("#{} / {}", w9v.last_item_var_idx + 1, w9v.last_item_var_count)
                    } else {
                        "Equip Item First".into()
                    };
                    items.push(MenuItem::slider(
                        "Last Equipped Texture / Color Variant",
                        var_lbl,
                        Action::CycleLastWardrobeItemVariant,
                        "Cycles real texture & color variants of your last equipped item!",
                        true,
                    ));
                    if self.cfg.developer_mode {
                        items.push(MenuItem::option(
                            "Apply Component Hash / ID...",
                            Action::OpenTextPrompt(TextPromptKind::ApplyWardrobeHash),
                            "Type or paste a 32-bit hex clothing/hair item hash to equip directly.",
                            true,
                        ));
                        let w_copy_lbl = if self.last_equipped_wardrobe_hash32 != 0 {
                            format!("Copy Item Hash (0x{:08X})", self.last_equipped_wardrobe_hash32)
                        } else {
                            "Copy Last Equipped Item Hash".into()
                        };
                        items.push(MenuItem::option(
                            &w_copy_lbl,
                            Action::CopyLastHash(3),
                            "Copies the last equipped wardrobe component hex ID to your clipboard.",
                            true,
                        ));
                    }

                    let show_flat = self.wardrobe_item_slot_idx != 0
                        || !self.wardrobe_item_search.is_empty()
                        || self.wardrobe_grooming_only;
                    if !show_flat && !self.wardrobe_items_catalog.is_empty() {
                        items.push(MenuItem::sep("---Wardrobe Slot Folders---"));
                        for (fidx, &(flbl, _)) in WARDROBE_FOLDER_DEFS.iter().enumerate() {
                            let cnt = self
                                .wardrobe_items_catalog
                                .iter()
                                .filter(|it| {
                                    item_matches_folder(&it.slot, fidx as u8) && item_matches_gender(it)
                                })
                                .count();
                            if cnt == 0 {
                                continue;
                            }
                            items.push(
                                MenuItem::option(
                                    flbl,
                                    Action::OpenWardrobeSlotFolder(fidx as u8),
                                    "Open this wardrobe slot folder (press Back to return).",
                                    true,
                                )
                                .with_tag(format!("{cnt} >")),
                            );
                        }
                    } else {
                        items.push(MenuItem::slider(
                            "Clothing Slot Filter",
                            slot_display,
                            Action::CycleWardrobeItemSlot,
                            "Filter wardrobe slots: Hair, Hair Color, Beard, Shirts, Shades, Hats & more!",
                            true,
                        ));
                        if self.wardrobe_item_slot_idx != 0 {
                            items.push(MenuItem::option(
                                &format!("Remove Active Slot ({slot_lbl})"),
                                Action::RemoveActiveWardrobeSlot,
                                "Removes the currently filtered clothing/hair slot from the target ped.",
                                true,
                            ));
                        }
                        const MAX_VISIBLE_WARDROBE_ROWS: usize = 250;
                        let header = if matched > MAX_VISIBLE_WARDROBE_ROWS {
                            format!("---Items ({MAX_VISIBLE_WARDROBE_ROWS} of {matched} — Filter/Search)---")
                        } else {
                            format!("---Items ({matched} / {})---", self.wardrobe_items_catalog.len())
                        };
                        items.push(MenuItem::sep(&header));
                        for &idx in self.filtered_wardrobe_item_indices.iter().take(MAX_VISIBLE_WARDROBE_ROWS) {
                            let it = &self.wardrobe_items_catalog[idx];
                            let row = truncate_menu_label(&it.name, 36);
                            let glbl = crate::names::gender_label(&it.gender);
                            let desc = if self.cfg.developer_mode {
                                format!("{} · {} (0x{:08X}) -> {tgt_lbl}", it.slot, glbl, it.item_hash)
                            } else {
                                format!("{} · {glbl} -> {tgt_lbl}", it.slot)
                            };
                            items.push(MenuItem::option(
                                &row,
                                Action::EquipWardrobeCatalogItem(idx),
                                &desc,
                                true,
                            ));
                        }
                        if matched == 0 {
                            items.push(MenuItem::tag(
                                "No Items Loaded / Matched",
                                "0 Found".into(),
                                "Ensure karmaStuff/names.json is present or adjust Gender/Slot filters.",
                                true,
                            ));
                        }
                    }
                }
            }

            SubmenuId::TattooStudio => {
                let zone_lbl = self
                    .tattoo_zones
                    .get(self.tattoo_zone_idx)
                    .map(String::as_str)
                    .unwrap_or("All");
                items.push(MenuItem::sep("---Tattoo Target & Atomic Removal---"));
                items.push(MenuItem::toggle(
                    "Target: Nearest Human NPC",
                    self.tattoo_target_npc,
                    Action::ToggleTattooTargetNpc,
                    "OFF = Apply/Remove tattoos on Player | ON = Apply/Remove tattoos on nearest safe human NPC!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Remove ALL Tattoos (1-Click Atomic)",
                    Action::RemoveAllTattoos,
                    "Removes ALL tattoos across all 140 slots in one ~0.05 ms native batch call!",
                    true,
                ));
                items.push(MenuItem::option(
                    &format!("Remove Current Zone Tattoos ({zone_lbl})"),
                    Action::RemoveCurrentZoneTattoos,
                    "Removes all tattoos in the currently selected anatomical zone in one atomic call!",
                    true,
                ));
                items.push(MenuItem::sep("---Filter & Search---"));
                items.push(MenuItem::slider(
                    "Anatomical Zone Filter",
                    zone_lbl.to_owned(),
                    Action::CycleTattooZone,
                    "Filter the 1,458 catalog tattoos by anatomical placement zone (13 zones)",
                    true,
                ));
                let search_lbl = if self.tattoo_search.is_empty() {
                    "Search Tattoos...".into()
                } else {
                    format!("Search: \"{}\"", self.tattoo_search)
                };
                items.push(MenuItem::option(
                    &search_lbl,
                    Action::OpenTextPrompt(TextPromptKind::TattooSearch),
                    "Filter tattoos by name, zone, slot, gender, or 32-bit hex hash",
                    true,
                ));
                if !self.tattoo_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Tattoo Search",
                        Action::ClearTattooSearch,
                        "Clears active tattoo text search filter",
                        true,
                    ));
                }
                items.push(MenuItem::sep(&format!(
                    "---Tattoo Catalog ({} / {})---",
                    self.filtered_tattoo_indices.len(),
                    self.tattoo_catalog.len()
                )));
                if self.tattoo_catalog.is_empty() {
                    items.push(MenuItem::tag(
                        "No Tattoos Loaded",
                        "Schema v4 names.json".into(),
                        "Deploy Schema v4 names.json to karmaStuff/ and press Ctrl+F7.",
                        false,
                    ));
                } else {
                    for &orig_idx in self.filtered_tattoo_indices.iter().take(240) {
                        if let Some(t) = self.tattoo_catalog.get(orig_idx) {
                            items.push(MenuItem::option(
                                &format!("{} [{}]", t.name, t.zone),
                                Action::ApplyCatalogTattoo(orig_idx),
                                &format!(
                                    "Zone: {} | Slot: {} | {} | Item 0x{:08X} | Cat 0x{:08X}",
                                    t.zone, t.slot, t.gender, t.item_hash, t.cat_hash
                                ),
                                true,
                            ));
                        }
                    }
                    if self.filtered_tattoo_indices.len() > 240 {
                        items.push(MenuItem::tag(
                            "More Tattoos Available",
                            format!("Showing 240 of {} — use Zone/Search", self.filtered_tattoo_indices.len()),
                            "Use Zone Filter or Search Tattoos to narrow the 1,458-entry catalog instantaneously",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::PlayerModelChanger => {
                let w3 = hook::wave3_status();
                let app = hook::appearance_swap_status();
                let filter_lbl = PED_CATEGORY_FILTERS[self.skin_filter_idx % PED_CATEGORY_FILTERS.len()];
                if !self.live_peds.is_empty() && crate::names::ped_count() == 0 {
                    items.push(MenuItem::tag(
                        "names.json Missing",
                        "Copy karmaStuff/names.json".into(),
                        "Copy karmaStuff/names.json from Release .zip & press Ctrl+F7!",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Active Player Skin---"));
                items.push(MenuItem::tag(
                    "WARNING: Do Not Save as NPC",
                    "Restore Protag First".into(),
                    "Restore Jason/Lucia before saving — saving as an NPC can break your model on reload!",
                    true,
                ));
                items.push(MenuItem::tag("Active Skin", self.active_skin_label.clone(), "Currently active playable ped model", true));
                items.push(MenuItem::toggle(
                    "Front-Facing Preview Camera",
                    self.wardrobe_preview_cam,
                    Action::ToggleWardrobePreviewCam,
                    "Frames your face & outfit to the right of the menu (releases on exit)!",
                    true,
                ));
                if self.wardrobe_preview_cam {
                    items.push(MenuItem::slider(
                        "Preview Camera Angle",
                        format!("{:+.0} deg", self.wardrobe_preview_cam_yaw),
                        Action::AdjustWardrobePreviewCamYaw,
                        "Rotate front-facing preview camera (-180 to +180 deg; Enter resets 0)!",
                        true,
                    ));
                }
                items.push(MenuItem::option(
                    "Become Nearest NPC (Swap Model)",
                    Action::BecomeNearestNpc,
                    "1-click swap: resolves the nearest live NPC or animal and swaps your model into them!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Wear Appearance Mode (Keep Protag Rig)",
                    self.wear_appearance_mode,
                    Action::ToggleWearAppearanceMode,
                    "ON: wears any human NPC's appearance on your protagonist (keeps moves & cutscenes)!",
                    true,
                ));
                if self.wear_appearance_mode || app.armed || app.state != 0 {
                    items.push(MenuItem::toggle(
                        "Wear Mode: Head + Hair Only",
                        self.cfg.appearance_head_hair_only,
                        Action::ToggleAppearanceHeadHairOnly,
                        "Transfers donor head, hair & skin tone so safehouse wardrobes still work!",
                        true,
                    ));
                    items.push(MenuItem::slider(
                        "Appearance Outfit Variant",
                        format!("Variant {} / 31", self.appearance_variant_idx),
                        Action::AdjustAppearanceVariant,
                        "Choose donor MetaPed outfit variant (0..31; auto-applies live on Left/Right)!",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Apply Custom Outfit Hash...",
                        Action::OpenTextPrompt(TextPromptKind::AppearanceOutfitHash),
                        "Enter an exact hex ped outfit hash (e.g. 0xDC7E739B) for Wear Mode!",
                        true,
                    ));
                    let app_lbl = match app.state {
                        1 => "Streaming Donor Look...".into(),
                        2 => format!("Active (0x{:08X} | {} Hooks)", app.donor_look_id, app.hooks_installed),
                        3 => "No MetaPed Look on Model".into(),
                        4 => "Stream Timeout".into(),
                        5 => "Reverting...".into(),
                        _ => "Inactive".into(),
                    };
                    items.push(MenuItem::tag(
                        "Appearance Swap Status",
                        app_lbl,
                        "Non-blocking async MetaPed appearance streaming with zero-flicker callsite pinning!",
                        true,
                    ));
                    if app.armed || app.state != 0 {
                        items.push(MenuItem::option(
                            "Revert Character Appearance",
                            Action::RevertCharacterAppearance,
                            "Restores your protagonist's native appearance and cleanly unhooks appearance pinning!",
                            true,
                        ));
                    }
                }
                items.push(MenuItem::toggle(
                    "Keep Weapons on Model Change",
                    self.cfg.keep_weapons_on_model_change,
                    Action::ToggleKeepWeaponsOnSwap,
                    "Auto-saves & restores your full weapon loadout and ammo after swapping character skins!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Permanent Skin Override (Cutscenes)",
                    self.permanent_skin_enabled,
                    Action::TogglePermanentSkin,
                    "Pins your chosen skin across gameplay, respawns & cutscenes (watchdog + factory hook)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Lock Current Skin Permanently",
                    Action::LockCurrentSkinPermanently,
                    "Locks whichever skin you are wearing right now as your persistent skin in karmaConfig.ini!",
                    true,
                ));
                if self.permanent_skin_enabled || self.permanent_skin_hash64 != 0 || w3.ped_factory_hook_installed {
                    items.push(MenuItem::option(
                        "Clear Permanent Skin & Restore",
                        Action::ClearPermanentSkin,
                        "Unhooks factory redirect, clears skin pin & swaps cleanly back to your protagonist!",
                        true,
                    ));
                }
                items.push(MenuItem::option(
                    "Restore Original Character",
                    Action::RestoreOriginalSkin,
                    "Swaps back cleanly to your original Story Mode protagonist!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restore Male Lead",
                    Action::RestoreProtagSkin(1),
                    "Swaps directly back to the Story Mode male protagonist cleanly!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restore Female Lead",
                    Action::RestoreProtagSkin(0),
                    "Swaps directly back to the Story Mode female protagonist cleanly!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Current Skin Outfits & Clothing",
                    SubmenuId::WardrobeOutfits,
                    "Browse & apply clothing/outfits by ID or preset for whichever skin you are wearing!",
                    true,
                ));
                let move_lbl = MOVEMENT_STYLE_LABELS[(self.movement_clipset_style as usize) % MOVEMENT_STYLE_LABELS.len()];
                let voice_lbl = VOCALIZE_STYLE_LABELS[(self.vocalize_style_idx as usize) % VOCALIZE_STYLE_LABELS.len()];
                items.push(MenuItem::sep("---Transformed Attack, Voices & Walk Style---"));
                items.push(MenuItem::option(
                    "Attack / Bite Nearest Target",
                    Action::TriggerTransformedMeleeAttack,
                    "Triggers real NPC melee or Animal bite/charge on nearest target within 15m!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Animal Roar / Warn",
                    Action::TriggerAnimalWarnOrRoar,
                    "Triggers authentic animal roar/bark/warn threat animation & audio on your animal!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Bind Animal Attack (LMB / R / RT / B)",
                    self.cfg.npc_animal_attack_hotkey,
                    Action::ToggleNpcAnimalAttackHotkey,
                    "Animal Mode: press LMB/R/RT/B to bite or lunge! Never hijacks human skin controls!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Speak / Bark / Roar Now",
                    Action::PedVocalizeNow,
                    "Plays the selected NPC ambient voice line or Animal vocalization safely on main thread!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Tap R3 for Random Voice (NPC/Animal)",
                    self.cfg.r3_random_voice,
                    Action::ToggleR3RandomVoice,
                    "Tap R3 with menu closed to play a random animal bark/roar or NPC voice line!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Play Random Voice Now",
                    Action::TriggerRandomVoiceNow,
                    "Immediately plays a non-repeating random NPC voice line or animal vocalization!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Voice Line Style",
                    voice_lbl.into(),
                    Action::CycleVocalizeStyle,
                    "Select voice style: Pain/Roar, Greet, Taunt, Cheer, Shocked, Insult, Bye, or Animal!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Vocalization / Pain Type",
                    format!("Type {} / 13", self.vocalize_pain_type),
                    Action::AdjustVocalizePainType,
                    "Select Pain ID (0..=13) for humans or starting vocalization slot for animals!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Movement Animation Style",
                    move_lbl.into(),
                    Action::CycleMovementClipSet,
                    "Swap walk/run movement style live: Default, Male/Female Lead, or Generic Male/Female!",
                    true,
                ));
                items.push(MenuItem::sep("---Browse & Swap Playable Skins---"));
                let gender_lbl =
                    SKIN_GENDER_FILTERS[self.skin_gender_filter_idx % SKIN_GENDER_FILTERS.len()];
                items.push(MenuItem::slider(
                    "Gender Filter",
                    gender_lbl.into(),
                    Action::CycleSkinGenderFilter,
                    "Filter playable skins by gender: All, Male, or Female!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Protagonist Voice on NPC Swap",
                    self.protag_voice_on_npc_swap,
                    Action::ToggleProtagVoiceOnNpcSwap,
                    "Assigns gender-matched protagonist voice lines when swapped into human NPCs.",
                    true,
                ));
                let ped_in_folder = |p: &PedCatalogEntry, gid: u8| -> bool {
                    if !ped_matches_skin_gender_filter(p, self.skin_gender_filter_idx) {
                        return false;
                    }
                    match gid {
                        0 => matches!(
                            p.skin_group(),
                            crate::names::PedSkinGroup::Player | crate::names::PedSkinGroup::StoryMission
                        ),
                        1 => p.skin_group() == crate::names::PedSkinGroup::LawAndService,
                        2 => p.skin_group() == crate::names::PedSkinGroup::GangAndHostile,
                        3 => p.skin_group() == crate::names::PedSkinGroup::MaleCivilian,
                        4 => p.skin_group() == crate::names::PedSkinGroup::FemaleCivilian,
                        5 => p.skin_group() == crate::names::PedSkinGroup::Animal,
                        6 => p.skin_group() == crate::names::PedSkinGroup::OtherNpc,
                        _ => true,
                    }
                };
                let fmt_skin_desc = |p: &PedCatalogEntry, dev: bool| -> String {
                    let clean_dn = crate::names::format_ped_display_name(&p.display_name, p.hash64, dev);
                    if dev {
                        if p.model_name.is_empty() {
                            format!("{clean_dn} · {} (0x{:016X})", p.category.label(), p.hash64)
                        } else {
                            format!("{clean_dn} · {} (0x{:016X})", p.model_name, p.hash64)
                        }
                    } else if p.model_name.is_empty() {
                        format!("{} · {}", p.category.label(), clean_dn)
                    } else {
                        format!("{} · {}", p.category.label(), p.model_name)
                    }
                };

                if let Some(folder_gid) = self.ped_model_folder {
                    let folder_lbl = PED_MODEL_FOLDERS
                        .iter()
                        .find(|&&(g, _)| g == folder_gid)
                        .map(|(_, l)| *l)
                        .unwrap_or("All Skins");
                    let search_lbl = if self.skin_search.is_empty() {
                        format!("Search in {folder_lbl}...")
                    } else {
                        format!("Search: \"{}\"", self.skin_search)
                    };
                    items.push(MenuItem::option(
                        &search_lbl,
                        Action::OpenTextPrompt(TextPromptKind::SkinSearch),
                        "Filter skins in this folder by character name or model alias.",
                        true,
                    ));
                    if !self.skin_search.is_empty() {
                        items.push(MenuItem::option("Clear Skin Search", Action::ClearSkinSearch, "Show all skins in this folder.", true));
                    }
                    let needle = self.skin_search.trim().to_ascii_lowercase();
                    let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);
                    let matched: Vec<usize> = self
                        .live_peds
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| {
                            if !ped_in_folder(p, folder_gid) {
                                return false;
                            }
                            if needle.is_empty() {
                                return true;
                            }
                            p.name.to_ascii_lowercase().contains(&needle)
                                || p.display_name.to_ascii_lowercase().contains(&needle)
                                || (!p.model_name.is_empty()
                                    && p.model_name.to_ascii_lowercase().contains(&needle))
                                || (!hex_needle.is_empty()
                                    && format!("{:016x}", p.hash64).contains(hex_needle))
                                || crate::names::lookup_ped(p.hash64).is_some_and(|e| {
                                    e.name.to_ascii_lowercase().contains(&needle)
                                        || e.model.to_ascii_lowercase().contains(&needle)
                                })
                        })
                        .map(|(i, _)| i)
                        .collect();
                    items.push(MenuItem::sep(&format!("---{folder_lbl} ({})---", matched.len())));
                    let prefix = if self.wear_appearance_mode { "Wear" } else { "Become" };
                    for idx in matched {
                        let p = &self.live_peds[idx];
                        let clean_lbl = crate::names::format_ped_display_name(&p.name, p.hash64, self.cfg.developer_mode);
                        let row_label = truncate_menu_label(&format!("{prefix}: {clean_lbl}"), 36);
                        let desc = fmt_skin_desc(p, self.cfg.developer_mode);
                        items.push(MenuItem::option(&row_label, Action::BecomePlayerSkin(idx), &desc, true));
                    }
                } else {
                    let search_lbl = if self.skin_search.is_empty() {
                        "Search Skins...".into()
                    } else {
                        format!("Search: \"{}\"", self.skin_search)
                    };
                    items.push(MenuItem::option(&search_lbl, Action::OpenTextPrompt(TextPromptKind::SkinSearch), "Search playable skins by character name or model alias.", true));
                    if !self.skin_search.is_empty() {
                        items.push(MenuItem::option("Clear Skin Search", Action::ClearSkinSearch, "Return to character group folders.", true));
                    }
                    let scan_lbl = if self.live_peds.is_empty() {
                        "Scan Live Playable Ped Skins".into()
                    } else {
                        format!("Rescan Live Skins ({} Found)", self.live_peds.len())
                    };
                    items.push(MenuItem::option(&scan_lbl, Action::ScanLivePeds, "Scans all available ped models from live memory.", true));
                    items.push(MenuItem::option(
                        "Become Skin by Hash / Name...",
                        Action::OpenTextPrompt(TextPromptKind::CustomSkinHash),
                        "Enter a character model name or 64-bit hex hash to swap directly.",
                        true,
                    ));
                    if self.cfg.developer_mode {
                        let skin_copy_lbl = if self.last_spawned_ped_hash64 != 0 {
                            format!("Copy Ped Hash (0x{:08X}...)", (self.last_spawned_ped_hash64 >> 32) as u32)
                        } else {
                            "Copy Current Ped Model Hash".into()
                        };
                        items.push(MenuItem::option(
                            &skin_copy_lbl,
                            Action::CopyLastHash(1),
                            "Copies the last selected / current ped model 64-bit hex hash to clipboard.",
                            true,
                        ));
                    }
                    let show_flat = !self.skin_search.is_empty() || self.skin_filter_idx != 0;
                    if !self.live_peds.is_empty() && !show_flat {
                        items.push(MenuItem::sep("---Character & Ped Folders---"));
                        for &(gid, glbl) in PED_MODEL_FOLDERS {
                            let cnt = self
                                .live_peds
                                .iter()
                                .filter(|p| ped_in_folder(p, gid))
                                .count();
                            if cnt == 0 {
                                continue;
                            }
                            items.push(
                                MenuItem::option(
                                    glbl,
                                    Action::OpenPedModelFolder(gid),
                                    "Open this character folder (press Back to return).",
                                    true,
                                )
                                .with_tag(format!("{cnt} >")),
                            );
                        }
                    } else if !self.live_peds.is_empty() {
                        items.push(MenuItem::slider("Category Filter", filter_lbl.into(), Action::CycleSkinFilter, "Filter by character group (Protagonists, Story, Law, Gangs, Civs, Animals).", true));
                        let shown = self.filtered_skin_indices.len();
                        let header = if shown == self.live_peds.len() {
                            format!("---Playable Skins ({shown})---")
                        } else {
                            format!("---Playable Skins ({shown} / {})---", self.live_peds.len())
                        };
                        items.push(MenuItem::sep(&header));
                        let prefix = if self.wear_appearance_mode { "Wear" } else { "Become" };
                        for &idx in &self.filtered_skin_indices {
                            let p = &self.live_peds[idx];
                            let clean_lbl = crate::names::format_ped_display_name(&p.name, p.hash64, self.cfg.developer_mode);
                            let desc = fmt_skin_desc(p, self.cfg.developer_mode);
                            let row_label = truncate_menu_label(&format!("{prefix}: {clean_lbl}"), 36);
                            items.push(MenuItem::option(&row_label, Action::BecomePlayerSkin(idx), &desc, true));
                        }
                        if shown == 0 {
                            items.push(MenuItem::tag("No Skins Match Filter", "0 Found".into(), "Clear search or switch Category Filter above.", true));
                        }
                    }
                }
            }

            SubmenuId::PlayAsAnimals => {
                let w3 = hook::wave3_status();
                if !self.live_peds.is_empty() && crate::names::ped_count() == 0 {
                    items.push(MenuItem::tag(
                        "names.json Missing",
                        "Copy karmaStuff/names.json".into(),
                        "Copy karmaStuff/names.json from Release .zip & press Ctrl+F7!",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Animal Controls & Safeguards---"));
                items.push(MenuItem::tag(
                    "Active Animal / Skin",
                    truncate_menu_label(&self.active_skin_label, 22),
                    "Currently active player model (aquatic animals auto-enable dry-land damage proof!)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restore Original Character",
                    Action::RestoreOriginalSkin,
                    "Swaps cleanly back to your Story Mode protagonist!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restore Male Lead",
                    Action::RestoreProtagSkin(1),
                    "Swaps directly back to the Story Mode male protagonist cleanly!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restore Female Lead",
                    Action::RestoreProtagSkin(0),
                    "Swaps directly back to the Story Mode female protagonist cleanly!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Random Fur / Scale Variation",
                    Action::RandomizePedVariation,
                    "Cycles random fur, feather, or scale variations on your animal!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Bite / Charge Nearest Target",
                    Action::TriggerTransformedMeleeAttack,
                    "Triggers real animal bite/maul/charge on nearest ped within 15m & returns control!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Animal Roar / Warn",
                    Action::TriggerAnimalWarnOrRoar,
                    "Triggers authentic animal roar/bark/warn threat animation & audio on your animal!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Bind Animal Attack (LMB / R / RT / B)",
                    self.cfg.npc_animal_attack_hotkey,
                    Action::ToggleNpcAnimalAttackHotkey,
                    "Animal Mode: press LMB/R/RT/B to lunge & bite nearest target! Safe for human skins!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Bark / Growl / Roar Now",
                    Action::PedVocalizeNow,
                    "Triggers authentic animal vocalization / pain sound on your current animal ped!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Tap R3 for Random Voice (NPC/Animal)",
                    self.cfg.r3_random_voice,
                    Action::ToggleR3RandomVoice,
                    "Tap R3 with menu closed to play a random animal bark, growl, roar, hiss, or squawk!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Play Random Voice Now",
                    Action::TriggerRandomVoiceNow,
                    "Immediately plays a non-repeating random animal vocalization!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Vocalization Type (0..13)",
                    format!("Type {} / 13", self.vocalize_pain_type),
                    Action::AdjustVocalizePainType,
                    "Cycle animal vocal slot (Bark, Roar, Growl, Hiss, Attack, Call, Squawk, Purr, Pain)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Teleport to Deep Ocean Water",
                    Action::TeleportToOcean,
                    "Warps straight into open offshore ocean water (ideal for sharks, dolphins & fish!)",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Animal Jump (Spacebar / A / Cross)",
                    self.cfg.animal_jump,
                    Action::ToggleAnimalJump,
                    "Tap Spacebar or Gamepad A/Cross while playing as an animal to leap cleanly forward & upward!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Jump Now",
                    Action::TriggerAnimalJump,
                    "Immediately performs a crisp animal jump arc forward & upward!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Bird Flight Boost (Spacebar)",
                    self.bird_flight_boost,
                    Action::ToggleBirdFlightBoost,
                    "Hold Spacebar / Jump on foot for gentle upward + forward flight lift when playing as birds!",
                    true,
                ));
                items.push(MenuItem::sep("---Browse Playable Animals---"));
                let animal_in_species = |p: &PedCatalogEntry, folder: &str| -> bool {
                    folder == "All Animals"
                        || crate::names::classify_animal_species(&p.model_name, &p.display_name) == folder
                };
                if let Some(fidx) = self.animal_species_folder {
                    let fname = ANIMAL_SPECIES_FOLDERS
                        .get(fidx as usize)
                        .copied()
                        .unwrap_or("All Animals");
                    let search_lbl = if self.animal_search.is_empty() {
                        format!("Search in {fname}...")
                    } else {
                        format!("Search: \"{}\"", self.animal_search)
                    };
                    items.push(MenuItem::option(
                        &search_lbl,
                        Action::OpenTextPrompt(TextPromptKind::AnimalSearch),
                        "Filter animals in this species folder by name.",
                        true,
                    ));
                    if !self.animal_search.is_empty() {
                        items.push(MenuItem::option("Clear Animal Search", Action::ClearAnimalSearch, "Show all animals in this folder.", true));
                    }
                    let matched: Vec<usize> = self
                        .filtered_animal_indices
                        .iter()
                        .copied()
                        .filter(|&idx| animal_in_species(&self.live_peds[idx], fname))
                        .collect();
                    items.push(MenuItem::sep(&format!("---{fname} ({})---", matched.len())));
                    for idx in matched {
                        let p = &self.live_peds[idx];
                        let aq = is_aquatic_animal_name(&p.display_name, &p.model_name);
                        let clean_dn = crate::names::format_ped_display_name(&p.display_name, p.hash64, self.cfg.developer_mode);
                        let row = truncate_menu_label(
                            &if aq { format!("{clean_dn} [Aquatic]") } else { clean_dn.clone() },
                            36,
                        );
                        let desc = if self.cfg.developer_mode {
                            format!("{fname} · {} (0x{:016X})", p.model_name, p.hash64)
                        } else if aq {
                            format!("{fname} · Aquatic (auto dry-land protection)")
                        } else {
                            format!("{fname} · Play as {clean_dn}")
                        };
                        items.push(MenuItem::option(&row, Action::BecomeAnimalSkin(idx), &desc, true));
                    }
                    if items.len() <= 3 {
                        items.push(MenuItem::tag("No Animals Found", "0 Found".into(), "Clear search or press Back for species folders.", true));
                    }
                } else {
                    let search_lbl = if self.animal_search.is_empty() {
                        "Search Animals...".into()
                    } else {
                        format!("Search: \"{}\"", self.animal_search)
                    };
                    items.push(MenuItem::option(
                        &search_lbl,
                        Action::OpenTextPrompt(TextPromptKind::AnimalSearch),
                        "Filter animals by species or name (dogs, gators, sharks, birds, wildlife).",
                        true,
                    ));
                    if !self.animal_search.is_empty() {
                        items.push(MenuItem::option(
                            "Clear Animal Search",
                            Action::ClearAnimalSearch,
                            "Return to animal species folders.",
                            true,
                        ));
                    }
                    let scan_lbl = if self.live_peds.is_empty() {
                        "Scan Live Animal Models".into()
                    } else {
                        format!("Rescan Animals ({} Found)", self.filtered_animal_indices.len())
                    };
                    items.push(MenuItem::option(
                        &scan_lbl,
                        Action::ScanLivePeds,
                        "Refreshes the list of playable animals in memory.",
                        true,
                    ));
                    if !self.filtered_animal_indices.is_empty() && self.animal_search.is_empty() {
                        items.push(MenuItem::sep(&format!(
                            "---Species Folders (AnimalMode={})---",
                            if w3.is_animal_player { "ON" } else { "OFF" }
                        )));
                        for (fidx, &fname) in ANIMAL_SPECIES_FOLDERS.iter().enumerate() {
                            let cnt = self
                                .filtered_animal_indices
                                .iter()
                                .filter(|&&idx| animal_in_species(&self.live_peds[idx], fname))
                                .count();
                            if cnt == 0 {
                                continue;
                            }
                            items.push(
                                MenuItem::option(
                                    fname,
                                    Action::OpenAnimalSpeciesFolder(fidx as u8),
                                    "Open this animal species folder (press Back to return).",
                                    true,
                                )
                                .with_tag(format!("{cnt} >")),
                            );
                        }
                    } else if !self.filtered_animal_indices.is_empty() {
                        items.push(MenuItem::sep(&format!(
                            "---Matching Animals ({})---",
                            self.filtered_animal_indices.len()
                        )));
                        for &idx in &self.filtered_animal_indices {
                            let p = &self.live_peds[idx];
                            let aq = is_aquatic_animal_name(&p.display_name, &p.model_name);
                            let clean_dn = crate::names::format_ped_display_name(&p.display_name, p.hash64, self.cfg.developer_mode);
                            let row = truncate_menu_label(
                                &if aq { format!("{clean_dn} [Aquatic]") } else { clean_dn.clone() },
                                36,
                            );
                            let species = crate::names::classify_animal_species(&p.model_name, &p.display_name);
                            let desc = if aq {
                                format!("{species} · Aquatic (auto dry-land protection)")
                            } else {
                                format!("{species} · Play as {clean_dn}")
                            };
                            items.push(MenuItem::option(&row, Action::BecomeAnimalSkin(idx), &desc, true));
                        }
                    } else if !self.live_peds.is_empty() {
                        items.push(MenuItem::tag(
                            "No Animals Match Search",
                            "0 Found".into(),
                            "Clear Animal Search above to browse all playable animals.",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::PlayerBodyPhysique => {
                items.push(MenuItem::sep("---Fat, Muscle & Height---"));
                items.push(MenuItem::slider(
                    "Body Fat (Skinny..Heavy)",
                    format!("{:+.2}", self.body_fat),
                    Action::AdjustBodyFat,
                    "Adjust body fat / weight morph (-1.00 Lean | 0.00 Normal | +1.00 Heavy).",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Body Muscle (Lean..Jacked)",
                    format!("{:+.2}", self.body_muscle),
                    Action::AdjustBodyMuscle,
                    "Adjust muscle / athleticism morph (-0.50 Untoned | 0.00 Normal | +1.00 Ripped).",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Muscle Definition (Abs/Flex)",
                    format!("{:.2}", self.body_muscle_def),
                    Action::AdjustBodyMuscleDef,
                    "Muscle definition across abs, back, pecs & arms (0.00 - 1.50).",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Body Height / Scale",
                    format!("{:.2}x", self.body_physique_scale),
                    Action::AdjustBodyPhysiqueScale,
                    "Character body scale (0.50x Mini - 1.00x Normal - 2.00x Giant).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Fat/Muscle Across Outfits",
                    self.lock_body_physique,
                    Action::ToggleLockPhysique,
                    "Automatically re-applies your Fat, Muscle & Height whenever you change outfits!",
                    true,
                ));
                let active_bp_slot = usize::from(hook::active_protag_body_slot().min(2));
                items.push(MenuItem::tag(
                    "Active Body Profile",
                    crate::config::BODY_PROFILE_LABELS[active_bp_slot].into(),
                    "Live protagonist body slot auto-tracked across character swaps (A / B / Custom).",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Separate Protagonist Body Profiles",
                    self.cfg.separate_protag_body_profiles,
                    Action::ToggleSeparateProtagBodyProfiles,
                    "Saves independent height, fat & muscle per protagonist so swaps never cross-apply edits!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Re-Apply Active Body Profile Now",
                    Action::ApplyActiveBodyProfileNow,
                    "Immediately applies the active protagonist's stored body physique profile in-game!",
                    true,
                ));
                items.push(MenuItem::sep("---Quick Physique Presets---"));
                items.push(MenuItem::option("Preset: Slim / Lean", Action::ApplyPhysiqueQuickPreset(0), "Fat -0.55 | Muscle +0.10 | Scale 1.00x (natural lean build)", true));
                items.push(MenuItem::option("Preset: Athletic / Fit", Action::ApplyPhysiqueQuickPreset(1), "Fat -0.20 | Muscle +0.45 | Scale 1.00x", true));
                items.push(MenuItem::option("Preset: Shredded / Ripped", Action::ApplyPhysiqueQuickPreset(2), "Fat -0.35 | Muscle +0.75 | Scale 1.00x", true));
                items.push(MenuItem::option("Preset: Bodybuilder / Strong", Action::ApplyPhysiqueQuickPreset(3), "Fat +0.05 | Muscle +0.90 | Scale 1.00x", true));
                items.push(MenuItem::option("Preset: Heavy / Stocky", Action::ApplyPhysiqueQuickPreset(4), "Fat +0.65 | Muscle +0.15 | Scale 1.00x (natural heavy build)", true));
                items.push(MenuItem::option("Preset: Powerlifter / Broad", Action::ApplyPhysiqueQuickPreset(5), "Fat +0.45 | Muscle +0.85 | Scale 1.02x", true));
                items.push(MenuItem::option("Reset Body to Default", Action::ResetBodyPhysique, "Resets Fat (0.00), Muscle (0.00) & Scale (1.00x) back to default!", true));
                items.push(MenuItem::option("Restore Vanilla Body from Stats", Action::RestoreVanillaBodyFromStats, "Clears custom sculpts & locks and rebuilds natural body from live weight & muscle stats.", true));
                items.push(MenuItem::sep("---Body Build Presets (0-15)---"));
                items.push(MenuItem::slider(
                    "Engine Body Preset",
                    format!("Build #{} / 16", self.body_preset_idx),
                    Action::CycleNativeBodyPreset,
                    "Steps across all 16 body-morph build presets (Left/Right applies immediately)!",
                    true,
                ));
            }

            SubmenuId::BodyProfiles => {
                let w4 = hook::wave4_status();
                let w6 = hook::wave6_status();
                let cal_lbl = match self.calorie_balance_mode {
                    -1 => "Lean / Cut (-)",
                    1 => "Bulk / Heavy (+)",
                    _ => "Balanced (0)",
                };
                let shape_lbl = trainer::OFFICIAL_BODY_SHAPE_PRESETS
                    [self.official_body_shape_idx % trainer::OFFICIAL_BODY_SHAPE_PRESETS.len()]
                .label;
                let rel_mode_lbl = match self.relationship_tier {
                    0 => "Frosty (Broken)",
                    1 => "1/4 (Strained)",
                    2 => "2/4 (Steady)",
                    3 => "3/4 (Close)",
                    _ => "4/4 (Inseparable)",
                };
                let rel_score_lbl = if self.relationship_score < 0 {
                    "Auto (Tier Midpoint)".into()
                } else {
                    format!("{} / 100", self.relationship_score)
                };
                let live_rel_lbl = if !w6.rel_mgr_valid {
                    "Pending Refresh".into()
                } else if w6.rel_frosty {
                    format!(
                        "Frosty ({}){}",
                        w6.rel_score,
                        if w6.rel_frozen { " [LOCKED]" } else { "" }
                    )
                } else {
                    format!(
                        "{}/4 (Score {}){}",
                        (w6.rel_tier + 1).clamp(1, 4),
                        w6.rel_score,
                        if w6.rel_frozen { " [LOCKED]" } else { "" }
                    )
                };
                const TEMP_TARGETS: [&str; 4] = [
                    "Active Protagonist",
                    "Protagonist 1",
                    "Protagonist 2",
                    "Both Protagonists",
                ];
                let temp_target_lbl = TEMP_TARGETS[(self.temp_target_idx as usize) % TEMP_TARGETS.len()];
                let temp_preset_lbl = match self.criminal_tier {
                    0 => "0: Irredeemable / Extreme (HUD 0)",
                    1 | 2 => "2: Violent (HUD 2)",
                    3 => "3: Hardened (HUD 3)",
                    4 => "4: Clean / Professional (HUD 4)",
                    _ => "Custom Raw Score",
                };
                let live_temp_lbl = if w6.temp_active_char_key != 0 {
                    format!(
                        "Act HUD {} ({:.0}){} | P1 H{} ({:.0}) | P2 H{} ({:.0})",
                        w6.temp_active_hud,
                        w6.temp_active_score,
                        if w6.temp_active_lock == 3 { " [L]" } else { "" },
                        w6.temp_p0_hud,
                        w6.temp_p0_score,
                        w6.temp_p1_hud,
                        w6.temp_p1_score
                    )
                } else {
                    "Pending Refresh".into()
                };
                items.push(MenuItem::sep("---Body, Progression & Unlocks---"));
                items.push(MenuItem::submenu(
                    "Body, Fat & Muscle Presets",
                    SubmenuId::PlayerBodyPhysique,
                    "Quick Body Build presets, Fat/Muscle sculpt, Muscle Definition & Height!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Relationship & Criminal Profile",
                    SubmenuId::CriminalProfile,
                    "Edit Relationship tier, Karma/Irredeemable rank & live Criminal Record stats!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Unlock Bank & Workshops",
                    Action::UnlockBankAndWorkshops,
                    "Unfreezes Checking & Phone Savings accounts and unlocks car workshops right away!",
                    true,
                ));
                items.push(MenuItem::option(
                    &format!("Refresh Live Stats ({})", w4.stats_scanned),
                    Action::ScanLiveStats,
                    "Scans live character stats dynamically across Fitness, Relationship & Karma!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Browse Live Stats ({})", w4.stats_scanned),
                    SubmenuId::LiveStatsBrowser,
                    "Search, inspect & live-edit discovered character stats in real time!",
                    true,
                ));
                if self.cfg.developer_mode {
                    items.push(MenuItem::option(
                        "Dump Live Stats to TSV",
                        Action::DumpLiveStatsTsv,
                        "Writes all discovered live stats to karmaStuff/live_stats_dump.tsv!",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Body Morphs & Fitness---"));
                items.push(MenuItem::submenu(
                    &format!("Granular Body Morphs ({} Sliders)", self.body_morph_catalog.len()),
                    SubmenuId::BodyMorphs,
                    "Fine-tune all 27 body proportion morphs (chest, waist, hips, limbs) on Player or NPCs!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Metabolic Rate / Body Weight",
                    cal_lbl.into(),
                    Action::CycleCalorieBalance,
                    "Sets character metabolic rate & active protagonist Body Weight level!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Gym Fat / Weight Level",
                    format!("Lv. {} / 5", self.gym_fat_level),
                    Action::AdjustGymFatLevel,
                    "Sets Fitness Weight Level (1..=5) AND live 3D body weight/metabolism immediately!",
                    true,
                ));
                let [(str_r, str_m), (car_r, car_m), (foc_r, foc_m)] = hook::gym_attr_ranks_diag();
                let fmt_gym_val = |lvl: i32, cur: i32, max_r: i32| -> String {
                    if cur >= 0 && max_r > 0 {
                        format!("Lv.{lvl} ({cur}/{max_r})")
                    } else {
                        format!("Lv. {lvl} / 5")
                    }
                };
                items.push(MenuItem::slider(
                    "Gym Muscle / Strength Level",
                    fmt_gym_val(self.strength_level, str_r, str_m),
                    Action::AdjustStrengthLevel,
                    "Sets persistent Strength RPG rank, live max health & 3D muscle sculpt!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Gym Cardio Level",
                    fmt_gym_val(self.cardio_level, car_r, car_m),
                    Action::AdjustCardioLevel,
                    "Sets persistent Cardio RPG rank & live Stamina Max (saves across reload!)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Gym Focus Level",
                    fmt_gym_val(self.focus_level, foc_r, foc_m),
                    Action::AdjustFocusLevel,
                    "Sets persistent Focus & Special Ability RPG ranks (saves across reload!)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Max All Gym Stats (Lv. 5)",
                    Action::MaxAllGymStats,
                    "Sets Muscle/Cardio/Focus=5, Fat=3 (Athletic), Max Bars=100 & updates live 3D body!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "No Gym Workout Cooldown",
                    self.cfg.no_gym_cooldown,
                    Action::ToggleNoGymCooldown,
                    "Continuously clears workout & gym prop cooldowns so you can train nonstop!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear All Workout Cooldowns",
                    Action::ClearAllWorkoutCooldowns,
                    "Instantly resets all active gym, cardio & scripted interaction cooldowns!",
                    true,
                ));
                items.push(MenuItem::sep("---Direct RPG Attribute Ranks (Lv. 0-10)---"));
                for (i, &(_, lbl, desc)) in RPG_ATTR_DEFS.iter().enumerate() {
                    items.push(MenuItem::slider(
                        lbl,
                        format!("Lv. {} / 10", self.rpg_attr_ranks[i]),
                        Action::AdjustRpgAttrRank(i),
                        desc,
                        true,
                    ));
                }
                items.push(MenuItem::option(
                    "Max All RPG Attributes (Lv. 10)",
                    Action::MaxAllRpgAttributes,
                    "Sets Strength, Grit, Instinct, Health, Stamina & Focus all to Lv. 10 immediately!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Repair Combat Focus",
                    Action::RepairCombatFocus,
                    "Repairs locked Combat Focus / Deadeye bar & restores full focus charge cleanly!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Character Height (cm)",
                    if self.body_height_cm == 0 {
                        "Default".into()
                    } else {
                        format!("{} cm", self.body_height_cm)
                    },
                    Action::AdjustBodyHeightCm,
                    "Adjust character height in centimetres (120 - 240 cm).",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Official Body Shape Preset",
                    shape_lbl.into(),
                    Action::CycleOfficialBodyShape,
                    "Cycle all 16 official body shape presets (Left/Right applies immediately)!",
                    true,
                ));
                items.push(MenuItem::sep("---Relationship Status---"));
                items.push(MenuItem::tag(
                    "Live Relationship",
                    live_rel_lbl,
                    "Current save-persisted relationship tier & score.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Relationship Status Mode",
                    rel_mode_lbl.into(),
                    Action::AdjustRelationshipTier,
                    "Select Frosty or 1/4..4/4 (Left/Right applies & saves immediately)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Relationship Score Override",
                    rel_score_lbl,
                    Action::AdjustRelationshipScore,
                    "Auto midpoint or exact 0-100 score (Left/Right applies immediately)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Relationship Status",
                    self.rel_locked,
                    Action::ToggleRelationshipLock,
                    "Freezes your relationship status so gameplay cannot alter it.",
                    true,
                ));
                items.push(MenuItem::sep("---Karma / Temperament (\"Irredeemable\" Status)---"));
                items.push(MenuItem::tag(
                    "Live Karma / Temperament",
                    live_temp_lbl,
                    "Live Karma / Temperament HUD tier & score (HUD 0 = Irredeemable, HUD 4 = Clean)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Pin Karma to Selected Level",
                    self.cfg.karma_pin_enabled,
                    Action::ToggleKarmaPin,
                    "Continuously keeps Karma at your chosen rank/score WITHOUT forcing Irredeemable!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Pinned Karma Rank / Score",
                    format_karma_pin_label(self.cfg.karma_pin_score),
                    Action::CycleKarmaPinPreset,
                    "Pick pinned rank (Irredeemable/Chaotic/Neutral/Professional/Saint) — no lock bug!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Pin Current Live Karma",
                    Action::PinCurrentLiveKarma,
                    "Captures your current live Karma score & pins it without Irredeemable lock!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Irredeemable (Reset +25 Clean)",
                    Action::KarmaQuickClearIrredeemable,
                    "Sets Karma / Temperament to +25 (Clean HUD Tier 4) to clear Irredeemable status!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Set Irredeemable (Tier 0)",
                    Action::KarmaQuickSetIrredeemable,
                    "Sets Karma / Temperament to Tier 0 (Irredeemable) using live engine thresholds!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Profile Target",
                    temp_target_lbl.into(),
                    Action::CycleTemperamentTarget,
                    "Target Active Protagonist, Lead 1, Lead 2, or Both Protagonists (works offscreen!)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Karma / Temperament Preset",
                    temp_preset_lbl.into(),
                    Action::AdjustCriminalTier,
                    "Applies LIVE on Left/Right or Enter! Uses live engine thresholds (HUD 0=Irredeemable)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Karma / Temperament Raw Score",
                    format!("{:+.0}", self.temp_raw_score),
                    Action::AdjustCriminalScore,
                    "Adjust Karma score (-10000 extreme Irredeemable .. +10000 clean) immediately!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Karma / Profile",
                    self.temp_locked,
                    Action::ToggleTemperamentLock,
                    "Freezes current Karma / Temperament score cleanly without forcing Irredeemable!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Refresh Live Relationship & Profile",
                    Action::RefreshWave6Status,
                    "Re-polls live Relationship & Temperament values directly from engine memory",
                    true,
                ));
                items.push(MenuItem::tag(
                    "Session Ops",
                    format!("Rel {} | Prof {} | Stats {}", w6.rel_ops_ok, w6.temp_ops_ok, w4.stat_writes_ok),
                    "Verified live Relationship, Temperament & Fitness stat writes this session",
                    true,
                ));
            }

            SubmenuId::CriminalProfile => {
                let w4 = hook::wave4_status();
                let w6 = hook::wave6_status();
                let rel_mode_lbl = match self.relationship_tier {
                    0 => "Frosty (Broken)",
                    1 => "1/4 (Strained)",
                    2 => "2/4 (Steady)",
                    3 => "3/4 (Close)",
                    _ => "4/4 (Inseparable)",
                };
                let rel_score_lbl = if self.relationship_score < 0 {
                    "Auto (Tier Midpoint)".into()
                } else {
                    format!("{} / 100", self.relationship_score)
                };
                let live_rel_lbl = if !w6.rel_mgr_valid {
                    "Pending Refresh".into()
                } else if w6.rel_frosty {
                    format!(
                        "Frosty ({}){}",
                        w6.rel_score,
                        if w6.rel_frozen { " [LOCKED]" } else { "" }
                    )
                } else {
                    format!(
                        "{}/4 (Score {}){}",
                        (w6.rel_tier + 1).clamp(1, 4),
                        w6.rel_score,
                        if w6.rel_frozen { " [LOCKED]" } else { "" }
                    )
                };
                const TEMP_TARGETS: [&str; 4] = [
                    "Active Protagonist",
                    "Protagonist 1",
                    "Protagonist 2",
                    "Both Protagonists",
                ];
                let temp_target_lbl =
                    TEMP_TARGETS[(self.temp_target_idx as usize) % TEMP_TARGETS.len()];
                let temp_preset_lbl = match self.criminal_tier {
                    0 => "0: Irredeemable / Extreme (HUD 0)",
                    1 | 2 => "2: Violent (HUD 2)",
                    3 => "3: Hardened (HUD 3)",
                    4 => "4: Clean / Professional (HUD 4)",
                    _ => "Custom Raw Score",
                };
                let live_temp_lbl = if w6.temp_active_char_key != 0 {
                    format!(
                        "Act HUD {} ({:.0}){} | P1 H{} ({:.0}) | P2 H{} ({:.0})",
                        w6.temp_active_hud,
                        w6.temp_active_score,
                        if w6.temp_active_lock == 3 { " [L]" } else { "" },
                        w6.temp_p0_hud,
                        w6.temp_p0_score,
                        w6.temp_p1_hud,
                        w6.temp_p1_score
                    )
                } else {
                    "Pending Refresh".into()
                };
                items.push(MenuItem::sep("---Relationship Status---"));
                items.push(MenuItem::tag(
                    "Live Relationship",
                    live_rel_lbl,
                    "Current save-persisted relationship tier & score.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Relationship Status Mode",
                    rel_mode_lbl.into(),
                    Action::AdjustRelationshipTier,
                    "Select Frosty or 1/4..4/4 (Left/Right applies & saves immediately)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Relationship Score Override",
                    rel_score_lbl,
                    Action::AdjustRelationshipScore,
                    "Auto midpoint or exact 0-100 score (Left/Right applies immediately)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Relationship Status",
                    self.rel_locked,
                    Action::ToggleRelationshipLock,
                    "Freezes your relationship status so gameplay cannot alter it.",
                    true,
                ));
                items.push(MenuItem::sep("---Karma / Temperament (\"Irredeemable\" Status)---"));
                items.push(MenuItem::tag(
                    "Live Karma / Temperament",
                    live_temp_lbl,
                    "Live Karma / Temperament HUD tier & score (HUD 0 = Irredeemable, HUD 4 = Clean)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Pin Karma to Selected Level",
                    self.cfg.karma_pin_enabled,
                    Action::ToggleKarmaPin,
                    "Continuously keeps Karma at your chosen rank/score WITHOUT forcing Irredeemable!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Pinned Karma Rank / Score",
                    format_karma_pin_label(self.cfg.karma_pin_score),
                    Action::CycleKarmaPinPreset,
                    "Pick pinned rank (Irredeemable/Chaotic/Neutral/Professional/Saint) — no lock bug!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Pin Current Live Karma",
                    Action::PinCurrentLiveKarma,
                    "Captures your current live Karma score & pins it without Irredeemable lock!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Irredeemable (Reset +25 Clean)",
                    Action::KarmaQuickClearIrredeemable,
                    "Sets Karma / Temperament to +25 (Clean HUD Tier 4) to clear Irredeemable status!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Set Irredeemable (Tier 0)",
                    Action::KarmaQuickSetIrredeemable,
                    "Sets Karma / Temperament to Tier 0 (Irredeemable) using live engine thresholds!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Profile Target",
                    temp_target_lbl.into(),
                    Action::CycleTemperamentTarget,
                    "Target Active Protagonist, Lead 1, Lead 2, or Both Protagonists (works offscreen!)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Karma / Temperament Preset",
                    temp_preset_lbl.into(),
                    Action::AdjustCriminalTier,
                    "Applies LIVE on Left/Right or Enter! Uses live engine thresholds (HUD 0=Irredeemable)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Karma / Temperament Raw Score",
                    format!("{:+.0}", self.temp_raw_score),
                    Action::AdjustCriminalScore,
                    "Adjust Karma score (-10000 extreme Irredeemable .. +10000 clean) immediately!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Karma / Profile",
                    self.temp_locked,
                    Action::ToggleTemperamentLock,
                    "Freezes current Karma / Temperament score cleanly without forcing Irredeemable!",
                    true,
                ));
                items.push(MenuItem::sep("---Criminal Record & Partner Stats---"));
                items.push(MenuItem::tag(
                    "Live Record Stats",
                    format!(
                        "Crim {} | Rel {}",
                        w4.criminal_stats_found, w4.relationship_stats_found
                    ),
                    "Discovered live Criminal Record and Relationship stats in engine memory.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset Criminal Record & Heat Stats",
                    Action::ResetCriminalRecordStats,
                    "Zeros Crime Count, Busted, Police Heat Duration & Negative Karma stat counters.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Browse Criminal Stats",
                    Action::OpenLiveStatsFiltered(3),
                    "Opens Live Stats filtered to Criminal Record counters for live editing.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Browse Relationship Stats",
                    Action::OpenLiveStatsFiltered(2),
                    "Opens Live Stats filtered to Partner & Relationship stats for live editing.",
                    true,
                ));
                items.push(MenuItem::option(
                    "Refresh Live Relationship & Profile",
                    Action::RefreshWave6Status,
                    "Re-polls live Relationship & Temperament values directly from engine memory",
                    true,
                ));
            }

            SubmenuId::BodyMorphs => {
                let w6 = hook::wave6_status();
                let reg_lbl = self
                    .body_morph_regions
                    .get(self.body_morph_region_idx)
                    .map(String::as_str)
                    .unwrap_or("All");
                items.push(MenuItem::sep("---Granular Body Proportion Controls---"));
                items.push(MenuItem::toggle(
                    "Target: Nearest Human NPC",
                    self.body_morph_target_npc,
                    Action::ToggleBodyMorphTargetNpc,
                    "OFF: Edit Player | ON: Edit nearest alive human world NPC (skips animals & dead!)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Body Region Filter",
                    reg_lbl.to_owned(),
                    Action::CycleBodyMorphRegion,
                    "Filter the 27 official body morph expressions by anatomical region",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Extended Overdrive Range (-1.5..+2.0)",
                    self.body_morph_overdrive,
                    Action::ToggleBodyMorphOverdrive,
                    "OFF = Official safe bounds | ON = Extended creative exaggeration range (-1.50 to +2.00)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset All Body Morphs (0.0)",
                    Action::ResetAllBodyMorphs,
                    "Resets all 27 body proportion expressions back to 0.0 and clears locked morph overrides!",
                    true,
                ));
                items.push(MenuItem::tag(
                    "Active Morph Overrides",
                    format!("{} locked | {} applied", w6.active_body_morph_overrides, w6.body_morphs_applied),
                    "Non-zero morph overrides auto-reapply across outfit swaps while Lock Physique is ON!",
                    true,
                ));
                items.push(MenuItem::sep(&format!(
                    "---Body Morph Sliders ({} / {})---",
                    self.filtered_body_morph_indices.len(),
                    self.body_morph_catalog.len()
                )));
                if self.body_morph_catalog.is_empty() {
                    items.push(MenuItem::tag(
                        "No Body Morphs Loaded",
                        "Schema v4 names.json".into(),
                        "Deploy Schema v4 names.json to karmaStuff/ and press Ctrl+F7.",
                        false,
                    ));
                } else {
                    for &orig_idx in &self.filtered_body_morph_indices {
                        if let Some(m) = self.body_morph_catalog.get(orig_idx) {
                            let val = self.body_morph_values.get(orig_idx).copied().unwrap_or(0.0);
                            items.push(MenuItem::slider(
                                &format!("{} [{}]", m.name, m.region),
                                format!("{val:+.2}"),
                                Action::AdjustBodyMorph(orig_idx),
                                &format!(
                                    "{} | [{:.2}..{:.2}] | 0x{:08X} (Left/Right = Adjust)",
                                    m.region, m.min, m.max, m.expr_hash
                                ),
                                true,
                            ));
                        }
                    }
                }
            }

            SubmenuId::LiveStatsBrowser => {
                const STAT_FILTERS: [&str; 5] = ["All", "Fitness", "Relationship", "Criminal", "Other"];
                const STAT_STEPS: [i32; 5] = [1, 5, 10, 25, 100];
                let step = STAT_STEPS[self.live_stat_step_idx % STAT_STEPS.len()];
                let flt_lbl = STAT_FILTERS[self.live_stat_filter_idx % STAT_FILTERS.len()];
                let search_lbl = if self.live_stat_search.is_empty() {
                    "Search Live Engine Stats...".into()
                } else {
                    format!("Search: \"{}\"", self.live_stat_search)
                };
                items.push(MenuItem::option(
                    &search_lbl,
                    Action::OpenTextPrompt(TextPromptKind::LiveStatSearch),
                    "Filter discovered CStatMap stats by name or hex hash (Enter = Apply)",
                    true,
                ));
                if !self.live_stat_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Stat Search",
                        Action::ClearLiveStatSearch,
                        "Show all stats in active category",
                        true,
                    ));
                }
                items.push(MenuItem::slider(
                    "Stat Category Filter",
                    flt_lbl.into(),
                    Action::CycleLiveStatFilter,
                    "Filter: All -> Fitness -> Relationship -> Criminal -> Other",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Edit Increment Step",
                    format!("+/- {step}"),
                    Action::CycleLiveStatStep,
                    "Step delta used when pressing Left/Right or Enter on any live stat row",
                    true,
                ));
                items.push(MenuItem::option(
                    "Refresh Live CStatMap",
                    Action::ScanLiveStats,
                    "Re-scans CStatMap & refreshes live int/float/bool values!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Dump Live Stats to TSV",
                    Action::DumpLiveStatsTsv,
                    "Writes all discovered live stats to karmaStuff/live_stats_dump.tsv!",
                    true,
                ));
                let matched = self.filtered_live_stats();
                let total_matched = matched.len();
                let capped = total_matched.min(400);
                items.push(MenuItem::sep(&format!(
                    "---Live Stats ({capped} / {total_matched} Shown)---"
                )));
                if matched.is_empty() {
                    items.push(MenuItem::tag(
                        "No Stats Found",
                        "Scan First".into(),
                        "Click 'Refresh Live CStatMap' or clear search/filter above.",
                        true,
                    ));
                } else {
                    for (orig_idx, s) in matched.into_iter().take(400) {
                        let val_str = match s.base_type {
                            2 => format!("{:.2}", s.float_val),
                            4 => if s.bool_val { "TRUE".into() } else { "FALSE".into() },
                            _ => format!("{}", s.int_val),
                        };
                        items.push(MenuItem::slider(
                            &format!("[{}] {}", s.category.tag(), s.name),
                            val_str,
                            Action::EditLiveStat(orig_idx),
                            &format!(
                                "Left/Right = +/-{step}, Enter = +{step}/Toggle | Type {} | ID 0x{:08X}:0x{:08X}:0x{:08X}",
                                trainer::stat_base_type_tag(s.base_type),
                                s.id.base_hash, s.id.perm_hash, s.id.prefix_hash
                            ),
                            true,
                        ));
                    }
                }
            }

            SubmenuId::PlayerAnimations => {
                let carry_on = (hook::active_loop_mask_ex() & hook::LOOP_EX_CARRY_PED) != 0;
                items.push(MenuItem::sep("---Full In-Game Animation Player---"));
                items.push(MenuItem::submenu(
                    &format!("Animation Player ({} Clips)", self.anim_catalog.len()),
                    SubmenuId::AnimationPlayer,
                    "Play dances, emotes, gestures, smoke/drink, fitness, sit & surrender on Player or NPCs!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Walk & Movement Styles",
                    SubmenuId::WalkStyles,
                    "Combat Walk/Jog/Sprint, Named NPC Walk Styles, Copy Nearest NPC Walk & Search!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Peds & Bodyguards",
                    SubmenuId::PedSpawner,
                    "Spawn NPCs, Armed Defenders/Attackers, Pet Companion, Wave Arena & Squad AI!",
                    true,
                ));
                let move_lbl = MOVEMENT_STYLE_LABELS[(self.movement_clipset_style as usize) % MOVEMENT_STYLE_LABELS.len()];
                items.push(MenuItem::slider(
                    "Movement Animation Style",
                    move_lbl.into(),
                    Action::CycleMovementClipSet,
                    "Swap walk/run movement style live: Default, Male/Female Lead, or Generic Male/Female!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Attack / Bite Nearest Target (NPC/Animal)",
                    Action::TriggerTransformedMeleeAttack,
                    "Triggers real engine NPC melee or Animal bite/charge attack on nearest ped within 15m!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Speak / Bark / Roar Now",
                    Action::PedVocalizeNow,
                    "Plays the selected NPC speech line or Animal vocalization/pain roar!",
                    true,
                ));
                items.push(MenuItem::sep("---World Scenarios & Emotes---"));
                items.push(MenuItem::option("Use Nearest World Scenario", Action::PlayerEmoteAction(0), "Native TASK_USE_NEAREST_SCENARIO_TO_POS with enter anim (sit, lean, ATM, prop)!", true));
                items.push(MenuItem::option("Hands Up / Surrender", Action::PlayerEmoteAction(1), "Native TASK_HANDS_UP (clean NULL facing + surrender pose)!", true));
                items.push(MenuItem::toggle(
                    "Hold Crouch -> Prone (Commando)",
                    self.hold_crouch_prone,
                    Action::ToggleHoldCrouchProne,
                    "Hold LCtrl / C / L3 (0.3s) on foot to enter native Prone crawl instead of Rest!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Crawl With Weapons",
                    self.crawl_with_weapons,
                    Action::ToggleCrawlWithWeapons,
                    "Stays in Prone crawl and keeps your weapons firing (local player only)!",
                    true,
                ));
                items.push(MenuItem::option("Alert / Guard Stance", Action::PlayerEmoteAction(2), "Native SET_PED_STANCE(Alert) tactical combat readiness posture!", true));
                items.push(MenuItem::option("Crouch Stance", Action::PlayerEmoteAction(3), "Native set_ped_stance_012(Crouch) smooth crouch posture!", true));
                items.push(MenuItem::option("Go Prone (Commando Crawl)", Action::PlayerEmoteAction(4), "Drops immediately into native Prone / Commando crawl via set_ped_stance_012!", true));
                items.push(MenuItem::option("Cover / Rest (Kneel-Sit)", Action::PlayerEmoteAction(7), "Native SET_PED_STANCE(4) tactical cover / kneel-sit rest stance posture!", true));
                items.push(MenuItem::option("Cower / Take Cover", Action::PlayerEmoteAction(8), "Native TASK_COWER defensive crouch/duck animation!", true));
                items.push(MenuItem::option("Play Dead / Ragdoll Drop", Action::PlayerEmoteAction(5), "Native GIVE_PED_NM_MESSAGE relaxed ragdoll collapse in place!", true));
                items.push(MenuItem::option("Clear Tasks / Stand Up", Action::PlayerEmoteAction(6), "Resets stance to Standing & clears active tasks immediately!", true));
                items.push(MenuItem::sep("---Tactical Ped Actions---"));
                items.push(MenuItem::option("Restrain / Handcuff Nearest Ped", Action::RestrainNearestPed, "Hands up + native handcuffs + bound ankles on nearest human NPC within 14m!", true));
                items.push(MenuItem::option("Unrestrain / Free Nearest Ped", Action::UnrestrainNearestPed, "Removes restraints, unfreezes & clears tasks on last restrained or nearest human NPC!", true));
                items.push(MenuItem::toggle("Body Carry Nearest Ped", carry_on, Action::ToggleCarryNearestPed, "Picks up / drops nearest NPC onto your shoulder!", true));
                items.push(MenuItem::toggle(
                    "Carry Dismembered Corpses",
                    self.carry_dismembered_corpses,
                    Action::ToggleCarryDismemberedCorpses,
                    "Continuously enables native carry pickup prompts on nearby & dismembered corpses!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Unlock Nearby Corpse Carry",
                    Action::EnableCorpseCarryNearby,
                    "Immediately sets native portable carry flags on all nearby fallen & severed peds!",
                    true,
                ));
            }

            SubmenuId::WalkStyles => {
                let catalog = hook::walk_style_catalog_snapshot();
                let applied_arch = hook::applied_walk_arch_hash();
                items.push(MenuItem::sep("---Combat Locomotion & Quick Actions---"));
                items.push(MenuItem::toggle(
                    "Combat Walk / Jog / Sprint (Action Mode)",
                    self.combat_walk,
                    Action::ToggleCombatWalk,
                    "Forces real Combat Walk/Jog/Sprint (Action Mode + InCombat) armed or unarmed anytime!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset Walk Style to Default (Vanilla)",
                    Action::ResetNpcWalkArchetype,
                    "Restores your current character model's exact vanilla walk archetype & locomotion!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Copy Walk Style from Nearest NPC",
                    Action::CopyNearestNpcWalkStyle,
                    "Copies the live human walk/run style directly from the nearest human NPC within 35m!",
                    true,
                ));
                let scan_lbl = if catalog.is_empty() {
                    "Scan All NPC Walk Styles".to_owned()
                } else {
                    format!("Scan All NPC Walk Styles ({} Found)", catalog.len())
                };
                items.push(MenuItem::option(
                    &scan_lbl,
                    Action::ScanNpcWalkStyles,
                    "Discovers all human bipedal NPC walk archetypes in RAM (100% excludes animals/birds)!",
                    true,
                ));
                let search_lbl = if self.walk_style_search.is_empty() {
                    "Search Walk Styles...".to_owned()
                } else {
                    format!("Search: \"{}\"", self.walk_style_search)
                };
                items.push(MenuItem::option(
                    &search_lbl,
                    Action::OpenTextPrompt(TextPromptKind::WalkStyleSearch),
                    "Filter human NPC walk styles by character name, role (guard/gang) or 0x hash!",
                    true,
                ));
                if !self.walk_style_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Walk Style Search",
                        Action::ClearWalkStyleSearch,
                        "Clears the active walk style search filter.",
                        true,
                    ));
                }
                items.push(MenuItem::sep("---Sub-Motion Style (Within Archetype)---"));
                let move_lbl = MOVEMENT_STYLE_LABELS[(self.movement_clipset_style as usize) % MOVEMENT_STYLE_LABELS.len()];
                items.push(MenuItem::slider(
                    "Sub-Motion Style (Within Archetype)",
                    move_lbl.into(),
                    Action::CycleMovementClipSet,
                    "Cycles secondary motion types inside the active walk archetype (Default / Style 1-8)",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Show Full Jog/Sprint Styles Only",
                    self.walk_styles_jog_sprint_only,
                    Action::ToggleWalkStylesJogSprintOnly,
                    "Filter to styles with custom Jog/Run/Sprint animations beyond Walk!",
                    true,
                ));
                let q = self.walk_style_search.trim().to_ascii_lowercase();
                let filtered: Vec<&hook::WalkStyleEntry> = catalog
                    .iter()
                    .filter(|e| {
                        (!self.walk_styles_jog_sprint_only || e.has_custom_jog_sprint)
                            && (q.is_empty()
                                || e.search_tags.contains(&q)
                                || e.label.to_ascii_lowercase().contains(&q))
                    })
                    .collect();
                items.push(MenuItem::sep(&format!(
                    "---Named Human NPC Walk Styles ({} Shown)---",
                    filtered.len()
                )));
                if catalog.is_empty() {
                    items.push(MenuItem::tag(
                        "Scanning Live Human Walk Styles...",
                        "Click Scan".into(),
                        "Click 'Scan All NPC Walk Styles' above once in-game to list all human walks!",
                        true,
                    ));
                } else if filtered.is_empty() {
                    items.push(MenuItem::tag(
                        "No Matching Walk Styles",
                        "Clear Filter".into(),
                        "No human NPC walk styles matched your filter — clear filter to view all!",
                        true,
                    ));
                } else {
                    for entry in filtered {
                        let badge = entry.gait_badge();
                        let row_lbl = format!(
                            "{} [{}]",
                            truncate_menu_label(&entry.label, 28),
                            badge
                        );
                        let desc = if entry.npc_count > 0 {
                            format!(
                                "Applies 0x{:08X} ({} NPCs | {} gait coverage) + IsNPC eval hook!",
                                entry.arch_hash, entry.npc_count, badge
                            )
                        } else {
                            format!(
                                "Applies special human walk 0x{:08X} ({} gait coverage) cleanly!",
                                entry.arch_hash, badge
                            )
                        };
                        items.push(MenuItem::tick(
                            &row_lbl,
                            applied_arch == entry.arch_hash,
                            Action::ApplyNpcWalkArchetype(entry.arch_hash),
                            &desc,
                            true,
                        ));
                    }
                }
            }

            SubmenuId::AnimationPlayer => {
                let w3 = hook::wave3_status();
                let cat_lbl = self
                    .anim_categories
                    .get(self.anim_category_idx)
                    .map(String::as_str)
                    .unwrap_or("All");
                let tgt_lbl = if self.anim_target_npc { "Nearest NPC" } else { "Player" };
                let search_lbl = if self.anim_search.is_empty() {
                    "Search Animations...".into()
                } else {
                    format!("Search: \"{}\"", self.anim_search)
                };
                items.push(MenuItem::sep("---Playback Controls---"));
                items.push(MenuItem::option(
                    &search_lbl,
                    Action::OpenTextPrompt(TextPromptKind::AnimSearch),
                    "Filter verified animations by name, category, or hex hash!",
                    true,
                ));
                if !self.anim_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Animation Search",
                        Action::ClearAnimSearch,
                        "Show all animations in the active category",
                        true,
                    ));
                }
                items.push(MenuItem::slider(
                    "Animation Category",
                    cat_lbl.into(),
                    Action::CycleAnimCategory,
                    "Filter across Dances, Strip & Pole, Emotes, Smoke & Drink, Fitness, Greetings, Sit & more!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Loop Animation",
                    self.anim_looped,
                    Action::ToggleAnimLooped,
                    "Sets TAF_LOOPING (0x1) so the selected clip loops smoothly until stopped!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Upper-Body Only (Walk While Animating)",
                    self.anim_upper_body,
                    Action::ToggleAnimUpperBody,
                    "Plays clip in Secondary Task Slot so you can walk and move freely while animating!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Hold Last Frame",
                    self.anim_hold_last,
                    Action::ToggleAnimHoldLast,
                    "Sets TAF_HOLD_LAST_FRAME (0x2) to freeze on the clip's final pose!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Target Ped",
                    tgt_lbl.into(),
                    Action::ToggleAnimTargetNpc,
                    "Play & stop selected animations on Player or Nearest World NPC!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Stop Animation (Graceful)",
                    Action::StopCatalogAnim(false),
                    "Clears both Secondary (Upper-Body) & Primary animation tasks cleanly!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Stop Animation (Instant Snap)",
                    Action::StopCatalogAnim(true),
                    "Cancels active animation immediately via clear_ped_tasks_immediately!",
                    true,
                ));
                items.push(MenuItem::sep(&format!(
                    "---Clips ({} / {} | Played: {})---",
                    self.filtered_anim_indices.len(),
                    self.anim_catalog.len(),
                    w3.anim_play_count
                )));
                for &idx in &self.filtered_anim_indices {
                    let a = &self.anim_catalog[idx];
                    let row = truncate_menu_label(&a.name, 36);
                    let desc = truncate_menu_label(
                        &format!(
                            "[{}] {} (0x{:08X}/0x{:08X}) -> {tgt_lbl}",
                            a.category, a.name, a.dict_hash, a.clip_hash
                        ),
                        90,
                    );
                    items.push(MenuItem::option(
                        &row,
                        Action::PlayCatalogAnim(idx),
                        &desc,
                        true,
                    ));
                }
                if self.filtered_anim_indices.is_empty() {
                    items.push(MenuItem::tag(
                        "No Animations Loaded / Matched",
                        "0 Found".into(),
                        "Ensure karmaStuff/names.json is present (Ctrl+F7 to reload) or clear search.",
                        true,
                    ));
                }
            }

            SubmenuId::PedSpawner => {
                let (_, wep_name) = self.selected_ped_weapon();
                let role_lbl = PED_SPAWN_ROLES[(self.ped_spawn_role as usize) % PED_SPAWN_ROLES.len()];
                if !self.live_peds.is_empty() && crate::names::ped_count() == 0 {
                    items.push(MenuItem::tag(
                        "names.json Missing",
                        "Copy karmaStuff/names.json".into(),
                        "Copy karmaStuff/names.json from Release .zip & press Ctrl+F7!",
                        true,
                    ));
                }
                items.push(MenuItem::submenu("Skin Changer", SubmenuId::PlayerModelChanger, "Become any live ped skin/model from the game catalog instead of spawning an NPC!", true));
                items.push(MenuItem::submenu("NPC Weapons", SubmenuId::NpcWeaponAssign, "Equip any weapon onto Nearest or Nearby human NPCs & disarm safely (skips animals)!", true));
                items.push(MenuItem::sep("---Nearest NPC Quick Actions---"));
                items.push(MenuItem::option("Become Nearest NPC", Action::BecomeNearestNpc, "Swap your character model into the closest NPC or animal.", true));
                items.push(MenuItem::option("Copy Nearest NPC Outfit", Action::TakeNearestNpcOutfit, "Copies the closest NPC's worn clothing directly onto your character.", true));
                items.push(MenuItem::option("Recruit Closest NPC as Bodyguard", Action::RecruitClosestNpcAsBodyguard, "Recruits the closest NPC into your loyal armed bodyguard squad.", true));
                items.push(MenuItem::option("Arm Nearest NPC", Action::AssignSelectedWeaponNearestNpc, "Hands your selected Squad Firearm to the closest human NPC.", true));
                items.push(MenuItem::sep("---Armed Squad & Combat AI---"));
                let live_bg = hook::active_bodyguard_count().max(hook::bodyguard_count());
                let recruited_bg = hook::recruited_bodyguard_count();
                let defenders_val = if recruited_bg > 0 {
                    format!("{live_bg} ({recruited_bg} Recruited)")
                } else {
                    format!("{live_bg}")
                };
                items.push(MenuItem::tag("Active Defenders", defenders_val, "Armed bodyguards in your squad protecting you & fighting threats", true));
                items.push(MenuItem::tag("Active Attackers", format!("{}", hook::attacker_count()), "Armed hostile hitmen actively hunting you & your defenders", true));
                items.push(MenuItem::slider("Spawn Role", role_lbl.into(), Action::CyclePedSpawnRole, "Choose whether newly spawned peds are Armed Defenders, Attackers or Neutral", true));
                items.push(MenuItem::slider("Squad Firearm", wep_name.clone(), Action::CyclePedWeapon, "Select the firearm equipped on spawned Defenders & Attackers.", true));
                items.push(MenuItem::toggle("Defender Invincibility", self.ped_spawn_invincible, Action::TogglePedSpawnInvincible, "Spawned Defending Bodyguards get damage-proof God Mode.", true));
                items.push(MenuItem::toggle("Bodyguards Follow Player", self.bodyguard_follow, Action::ToggleBodyguardFollow, "Bodyguards automatically follow beside you and warp if they fall behind.", true));
                let bg_acc_lbl = BODYGUARD_ACCURACY_PRESETS
                    [self.bodyguard_accuracy_idx % BODYGUARD_ACCURACY_PRESETS.len()]
                .1;
                let bg_rng_lbl = BODYGUARD_RANGE_PRESETS
                    [self.bodyguard_range_idx % BODYGUARD_RANGE_PRESETS.len()]
                .1;
                let bg_car_lbl = BODYGUARD_CAR_SIDEARM_PRESETS
                    [self.bodyguard_car_sidearm_idx % BODYGUARD_CAR_SIDEARM_PRESETS.len()]
                .1;
                items.push(MenuItem::slider(
                    "Bodyguard Accuracy",
                    bg_acc_lbl.into(),
                    Action::CycleBodyguardAccuracy,
                    "Optional combat accuracy for all active & newly spawned Bodyguards.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Bodyguard Engagement Range",
                    bg_rng_lbl.into(),
                    Action::CycleBodyguardRange,
                    "Optional threat detection & combat engagement radius for Bodyguards.",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Bodyguard Car Sidearm",
                    bg_car_lbl.into(),
                    Action::CycleBodyguardCarSidearm,
                    "Optional sidearm Bodyguards use inside vehicles (restores primary on foot).",
                    true,
                ));
                items.push(MenuItem::option("Summon Armed Bodyguard", Action::SpawnArmedDefender, "Spawns an armed bodyguard who protects you.", true));
                items.push(MenuItem::option("Summon Armed Attacking Hitman", Action::SpawnArmedAttacker, "Spawns an armed hostile enemy who engages you in combat.", true));
                items.push(MenuItem::option("Spawn Bodyguard Escort Car", Action::SpawnEscortConvoy, "Spawns an armored escort car + 2 armed Defenders who drive & escort you!", true));
                let w9 = hook::wave9_status();
                let wave_status = if w9.wave_active {
                    format!("Wave #{} | {}/{} Alive | {} Kills", w9.wave_number, w9.wave_alive, w9.wave_target_total, w9.wave_kills)
                } else {
                    "Idle".into()
                };
                items.push(MenuItem::sep("---Wave Survival Arena---"));
                items.push(MenuItem::tag(
                    "Wave Survival Status",
                    wave_status,
                    "Escalating combat waves capped at <= 6 active hostile peds for smooth FPS.",
                    true,
                ));
                items.push(MenuItem::option(
                    if w9.wave_active {
                        "Restart Wave Survival (Wave 1)"
                    } else {
                        "Start Wave Survival Arena"
                    },
                    Action::StartWaveSurvival,
                    "Starts escalating hostile NPC waves armed with your selected Squad Firearm (<= 6)!",
                    true,
                ));
                if w9.wave_active {
                    items.push(MenuItem::option(
                        "Escalate To Next Wave Now",
                        Action::AdvanceWaveSurvival,
                        "Immediately advances the Wave Survival counter and spawns the next tougher wave!",
                        true,
                    ));
                    items.push(MenuItem::option(
                        "Stop & Despawn Wave Arena",
                        Action::StopWaveSurvival,
                        "Ends Wave Survival cleanly and removes all spawned wave hostiles!",
                        true,
                    ));
                }
                items.push(MenuItem::option("Summon Pet Companion", Action::SummonPetCompanion, "Spawns an invincible friendly pet/companion ped that follows you!", true));
                items.push(MenuItem::option("Board Nearest Train", Action::WarpToNearestTrain, "Finds the closest train within 800m and warps you aboard.", true));
                items.push(MenuItem::option("Spawn 3v3 Shootout", Action::SpawnGangWar3v3, "Spawns 3 Armed Defenders vs 3 Armed Attackers in an instant street shootout!", true));
                items.push(MenuItem::sep("---Squad Orders & Cleanup---"));
                items.push(MenuItem::option("Order: Attack Nearest Threat", Action::CommandDefenders(0), "Orders all Defenders to engage the closest attacker or nearby hostile ped!", true));
                items.push(MenuItem::option("Order: Regroup & Follow Me", Action::CommandDefenders(1), "Orders all Defenders into tight formation beside you.", true));
                items.push(MenuItem::option("Order: Hold & Guard Position", Action::CommandDefenders(2), "Orders all Defenders to hold and guard their current position.", true));
                items.push(MenuItem::option("Order: Hands Up (Surrender)", Action::CommandDefenders(3), "Orders Defenders to put their hands up.", true));
                items.push(MenuItem::option("Arm All Defenders (Selected Gun)", Action::ArmAllBodyguards, "Equips all active Defending Bodyguards with your selected Squad Firearm!", true));
                items.push(MenuItem::option("Dismiss All Attackers", Action::ClearAttackers, "Cleanly removes all spawned hostile Attackers.", true));
                items.push(MenuItem::option("Dismiss All Defenders", Action::ClearBodyguards, "Cleanly removes all spawned Defending Bodyguards.", true));
                items.push(MenuItem::sep("---Ped Model Catalog---"));
                let pfilter_lbl = PED_CATEGORY_FILTERS[self.ped_filter_idx % PED_CATEGORY_FILTERS.len()];
                let filter_lbl = if self.ped_search.is_empty() {
                    "Search Peds...".into()
                } else {
                    format!("Search: \"{}\"", self.ped_search)
                };
                items.push(MenuItem::option(&filter_lbl, Action::OpenTextPrompt(TextPromptKind::PedSearch), "Filter ped models by character name or model alias.", true));
                if !self.ped_search.is_empty() {
                    items.push(MenuItem::option("Clear Ped Search", Action::ClearPedSearch, "Show full ped catalog", true));
                }
                items.push(MenuItem::slider("Ped Category Filter", pfilter_lbl.into(), Action::CyclePedFilter, "Filter by character group (Protagonists, Story, Law, Gangs, Civs, Animals).", true));
                if self.cfg.developer_mode {
                    let ped_copy_lbl = if self.last_spawned_ped_hash64 != 0 {
                        format!("Copy Ped Hash (0x{:08X}...)", (self.last_spawned_ped_hash64 >> 32) as u32)
                    } else {
                        "Copy Last Ped Model Hash".into()
                    };
                    items.push(MenuItem::option(
                        &ped_copy_lbl,
                        Action::CopyLastHash(1),
                        "Copies the last spawned ped model 64-bit hex hash to your clipboard.",
                        true,
                    ));
                }
                let scan_lbl = if self.live_peds.is_empty() {
                    "Scan Live Ped Catalog".into()
                } else {
                    format!("Rescan Live Peds ({} Found)", self.live_peds.len())
                };
                items.push(MenuItem::option(&scan_lbl, Action::ScanLivePeds, "Scans all available ped models from live memory.", true));
                if !self.live_peds.is_empty() {
                    let shown = self.filtered_ped_indices.len();
                    let header = if shown == self.live_peds.len() {
                        format!("---Ped Models ({shown})---")
                    } else {
                        format!("---Ped Models ({shown} / {})---", self.live_peds.len())
                    };
                    items.push(MenuItem::sep(&header));
                    for &idx in &self.filtered_ped_indices {
                        let p = &self.live_peds[idx];
                        let clean_name = crate::names::format_ped_display_name(&p.name, p.hash64, self.cfg.developer_mode);
                        let clean_dn = crate::names::format_ped_display_name(&p.display_name, p.hash64, self.cfg.developer_mode);
                        let desc = if self.cfg.developer_mode {
                            format!("{clean_dn} · {role_lbl} (0x{:016X})", p.hash64)
                        } else if p.model_name.is_empty() {
                            format!("{} · {role_lbl}", p.category.label())
                        } else {
                            format!("{} · {} · {role_lbl}", p.category.label(), p.model_name)
                        };
                        let row_label = truncate_menu_label(&clean_name, 36);
                        items.push(MenuItem::option(
                            &row_label,
                            Action::SpawnLivePed { idx, bodyguard: self.ped_spawn_role == 1 },
                            &desc,
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Ped,
                            title: clean_name,
                            subtitle: if self.cfg.developer_mode {
                                format!("{}  •  0x{:016X}  •  {}", p.category.label(), p.hash64, role_lbl)
                            } else {
                                format!("{}  •  {}", p.category.label(), role_lbl)
                            },
                            badge: "PED".into(),
                            exact_slug: slugify(&clean_dn),
                            hash_hex: format!("{:016x}", p.hash64),
                            category_slug: "metro_npc".into(),
                        }));
                    }
                    if shown == 0 {
                        items.push(MenuItem::tag("No Peds Match Filter", "0 Found".into(), "Clear search or switch Ped Category Filter above.", true));
                    }
                }
            }

            SubmenuId::VipNightlifeHub => {
                items.push(MenuItem::sep("---Quick Strip & Outfit Actions---"));
                items.push(MenuItem::option(
                    "Strip All Clothes (Player)",
                    Action::StripPlayerClothes,
                    "Removes wearable outer clothes cleanly while keeping your character's body intact!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restore Pre-Strip / Default Outfit (Player)",
                    Action::RestoreDefaultOutfit,
                    "Restores your pre-strip custom look (hair, clothes & tattoos) or default outfit!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Strip Nearby NPCs (One-Shot)",
                    Action::StripNearbyNpcsClothes,
                    "Strips wearable outer clothes from nearby roaming world NPCs!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Strip World NPCs",
                    self.strip_world_npcs,
                    Action::ToggleStripWorldNpcs,
                    "Continuously strips wearable outer clothes from nearby world NPCs in real time!",
                    true,
                ));
                let strip_g_lbl = STRIP_NPC_GENDER_MODES
                    [(self.cfg.strip_npc_gender_filter as usize).min(STRIP_NPC_GENDER_MODES.len() - 1)];
                items.push(MenuItem::slider(
                    "Strip NPCs Gender Filter",
                    strip_g_lbl.into(),
                    Action::CycleStripNpcGenderFilter,
                    "Filter which NPCs get stripped: All, Female Only, or Male Only!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Take Nearest NPC's Outfit (1-Click Exact)",
                    Action::TakeNearestNpcOutfit,
                    "Copies the nearest NPC's worn MetaPed clothes & swatches 1:1 onto your character!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Wear Nearest NPC Appearance",
                    Action::TakeNearestNpcAppearance,
                    "Applies nearest NPC's look while keeping full protagonist moves, melee & cutscenes!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Become Nearest NPC (Swap Model)",
                    Action::BecomeNearestNpc,
                    "1-click full model swap into whichever live NPC or animal is closest to you!",
                    true,
                ));

                items.push(MenuItem::sep("---Quick Dance & Nightlife Animations---"));
                items.push(MenuItem::slider(
                    "Animation Target",
                    if self.anim_target_npc { "Nearest NPC" } else { "Local Player" }.into(),
                    Action::ToggleAnimTargetNpc,
                    "Choose whether quick nightlife & dance animations play on You or the Nearest NPC!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Stop Animation / Clear Tasks",
                    Action::StopCatalogAnim(false),
                    "Blends out and clears the active dance or nightlife animation cleanly!",
                    true,
                ));
                let mut dance_rows = 0usize;
                for (idx, a) in self.anim_catalog.iter().enumerate() {
                    let cat_l = a.category.to_ascii_lowercase();
                    let name_l = a.name.to_ascii_lowercase();
                    if cat_l.contains("strip")
                        || cat_l.contains("pole")
                        || cat_l.contains("dance")
                        || name_l.contains("strip")
                        || name_l.contains("pole")
                        || name_l.contains("dance")
                    {
                        items.push(MenuItem::option(
                            &truncate_menu_label(&a.name, 38),
                            Action::PlayCatalogAnim(idx),
                            &truncate_menu_label(
                                &format!(
                                    "Play \"{}\" [{}] (0x{:08X} / 0x{:08X})",
                                    a.name, a.category, a.dict_hash, a.clip_hash
                                ),
                                90,
                            ),
                            true,
                        ));
                        dance_rows += 1;
                        if dance_rows >= 18 {
                            break;
                        }
                    }
                }
                if dance_rows == 0 {
                    items.push(MenuItem::submenu(
                        "Browse Full Animation Player",
                        SubmenuId::AnimationPlayer,
                        "Open the full Animation Player catalog (load karmaStuff/names.json for quick dance clips)!",
                        true,
                    ));
                }

                items.push(MenuItem::sep("---Quick Nightlife & Club Teleports---"));
                let mut club_rows = 0usize;
                for (idx, loc) in self.atlas_locations.iter().enumerate() {
                    let cat_l = loc.category.to_ascii_lowercase();
                    let name_l = loc.name.to_ascii_lowercase();
                    if cat_l.contains("nightlife") || cat_l.contains("club") || name_l.contains("club") {
                        items.push(MenuItem::option(
                            &truncate_menu_label(&loc.name, 38),
                            Action::TeleportToAtlasLocation(idx),
                            &truncate_menu_label(
                                &format!(
                                    "Teleport to {} ({:.0}, {:.0}, {:.0}) [{}]",
                                    loc.name, loc.x, loc.y, loc.z, loc.category
                                ),
                                90,
                            ),
                            true,
                        ));
                        club_rows += 1;
                        if club_rows >= 16 {
                            break;
                        }
                    }
                }
                if club_rows == 0 {
                    items.push(MenuItem::submenu(
                        "Open Teleport Atlas & Bookmarks",
                        SubmenuId::TeleportBookmarks,
                        "Browse all categorized world venues & saved bookmarks!",
                        true,
                    ));
                }

                items.push(MenuItem::sep("---Quick Featured Characters (Spawn / Become)---"));
                let mut featured: Vec<(usize, u8)> = Vec::new();
                for (idx, p) in self.live_peds.iter().enumerate() {
                    if !p.has_display_name {
                        continue;
                    }
                    let prio = if p.category == crate::names::PedCatalogCategory::Player {
                        0u8
                    } else {
                        let dl = p.display_name.to_ascii_lowercase();
                        let ml = p.model_name.to_ascii_lowercase();
                        let is_club = dl.contains("dancer")
                            || dl.contains("club")
                            || dl.contains("nightlife")
                            || dl.contains("vip")
                            || dl.contains("bartender")
                            || dl.contains("bouncer")
                            || dl.contains(" dj")
                            || ml.contains("dancer")
                            || ml.contains("club")
                            || ml.contains("strip");
                        if is_club {
                            if p.is_loaded { 1u8 } else { 2u8 }
                        } else {
                            continue;
                        }
                    };
                    featured.push((idx, prio));
                }
                featured.sort_by_key(|&(idx, prio)| (prio, self.live_peds[idx].display_name.as_str()));
                featured.truncate(10);
                if featured.is_empty() {
                    items.push(MenuItem::option(
                        "Scan Live Ped Catalog",
                        Action::ScanLivePeds,
                        "Scans live world ped models to populate quick Spawn & Become character shortcuts!",
                        true,
                    ));
                } else {
                    for (idx, _) in featured {
                        let p = &self.live_peds[idx];
                        items.push(MenuItem::option(
                            &truncate_menu_label(&format!("Spawn {}", p.display_name), 38),
                            Action::SpawnLivePed { idx, bodyguard: false },
                            &format!("Spawn {} beside you in-world (0x{:016X})", p.display_name, p.hash64),
                            true,
                        ));
                        items.push(MenuItem::option(
                            &truncate_menu_label(&format!("Become {}", p.display_name), 38),
                            Action::BecomePlayerSkin(idx),
                            &format!("Swap your playable character into {} (0x{:016X})", p.display_name, p.hash64),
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
