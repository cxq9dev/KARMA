# Changelog

All notable updates to **Menyoo DX12** (`dxgi.dll` universal DirectX 12 overlay + cleanroom trainer).

## [4.3.2] - 2026-12-18

### Installer & Uninstall
- **Fixed installer `CallDepthOverflow` crash (`#196`, `#171`, `#185`):** Broke the recursive folder-scanning cycle when detecting DirectX 12 launchers and engines (thanks `@Jake2K-234`).
- **Deeper `[4] Uninstall` detection (`#167`, `#192`):** Uninstall now searches nested launcher/engine subfolders and `mods\` directories for installed copies, restores any `.menyoo_backup` files, and warns `mods\` / ASI loader users that renaming a DLL inside `mods\` still loads it.

### Camera & First-Person
- **Fixed Native First-Person FOV (`#205`):** Restored Native First-Person FOV applying normally after the v4.3.1 camera regression (thanks `@MoonYueya`).
- **Smoother custom 3rd-person camera (`#178`):** Fixed custom 3rd-person camera offsets dropping out while aiming rifles/RPGs or flickering when looking behind.
- **Recovery for stuck first-person saves (`#198`):** Added **Camera -> Force Third Person / Reset View Mode** to exit stuck first-person or Free Cam cleanly.

### Controls, Audio & Languages
- **`F9` hotkey can now be fully disabled (`#176`, `#190`, `#204`):** Unbinding the Free Cam / Spooner hotkey (`None`) now saves across restarts and stops swallowing `F9` so performance overlays and other tools can use it. Added a 1-click **Disable Free Cam / Spooner Hotkey** button right in `Settings -> Controls`.
- **Controller shortcuts (`#203`):** Added **Disable All Controller Shortcuts** to mute closed-menu combos while keeping menu navigation, and added an opt-in **Waypoint Controller Combo** (`Off` by default).
- **10th language pack & Classic Cues (`#205`, `#189`):** Added **Traditional Chinese (`zh-TW`)** (thanks `@MoonYueya`) and opt-in **Settings -> Sound -> Classic Cues** (thanks `@sturq`; custom WAV files still take priority).
- **Vehicle Density reset (`#191`):** Fixed **Restore Defaults** not resetting Vehicle Density back to `1.00`.

### Multiplayer & Dedicated Servers
- **Co-Op object & passenger sync fixes (`#197`, `#201`):** Fixed guests spawning repeated duplicate mission objects, fixed Story Partners getting stuck on car roofs when boarding moving cars, stopped nearby independent drivers on motorbikes or cars from falsely attaching as passengers, reduced stationary walking-in-place jitter and phantom aiming when unarmed, and added guards against car-exit and vehicle flip-reset crashes. *(Multiplayer sync still has edge cases across different setups — please report back with logs if any of these still happen in your session.)*
- **Dedicated server world sync & launcher QoL (`#177`):** Dedicated servers now hold and broadcast authoritative weather and clock state to connected players and late-joiners, support live admin world commands and `allow_trainer_menu` (`everyone` / `admins` / `off`), and the standalone online launcher now shares the same Player UID with `menyooConfig.ini` and includes an automatic engine folder picker.

### Trainer, Weapons, Vehicles, World & BuckMe
- **Visible bodyguards & squads (`#187`):** Fixed spawned bodyguards and 3v3 squads appearing invisible with floating weapons.
- **Weapon mods & locker wipe:** Fixed **One-Hit Kill**, **Rapid Fire**, and **Tranquilizer Rounds** not taking effect reliably on held weapons, and added **Remove All Weapons (Incl. Locker)** to clear carried, trunk, and safehouse locker weapons while keeping your phone and fists.
- **Prevent Shop Lockdown & Infinite Stamina (`#202`):** Fixed **Prevent Shop Lockdown** making shop item prompts blink rapidly (thanks `@hossdaboss405`), and updated **Infinite Stamina** to block stamina drain directly so gym workout progress works properly (thanks `@YanChen1936`).
- **Mission Launcher safety:** Added guards around Mission Launcher replay calls on early or uninitialized saves to prevent crashes.
- **Vehicles, teleports, weather, time & appearance (`#51`, `#145`, `#184`, `#200`, `#207`):** Fixed newly saved vehicles losing custom pure-black paint, live license plates, or truck-bed extras; improved far vehicle teleports so they settle cleanly on the ground; fixed **Auto Weather Cycle** transitions to rain not spawning raindrops; kept **1:1 Real Time** from drifting back to default game speed; isolated separate protagonist body profiles on character switches; and improved **Copy Appearance of Nearest NPC** outfit and tint matching.
- **BuckMe accounts & save repair (`#63`, `#137`):** Updated cash and savings handling to use Story Checking/Savings containers and respect per-tier savings caps, and added **Player -> Cash & Banking -> Repair BuckMe Accounts** to clean up duplicate containers and rebalance over-cap savings tiers without losing cash (thanks `@vanitytm` and `@ellevidente` — please let us know if your save still has deposit issues).

---

## [4.3.1] - 2026-12-15

### Open Source & Antivirus False-Positive Fixes
- **Full MIT open-source workspace & verifiable releases:** The entire Menyoo DX12 workspace (`src/`, `proxy/`, `crates/`, `scripts/`) is now open-source under the MIT License, with public GitHub Actions CI/Release workflows and `SHA256SUMS.txt` checksums on releases.
- **Single-purpose proxy binaries:** Split `dxgi.dll`, `version.dll`, and `MenyooDX12.dll` (for `mods\` / ASI loaders) into separate single-role builds so `dxgi.dll` no longer exports `version.dll` functions and `MenyooDX12.dll` exports no Windows system DLL functions.
- **Cleaner loader surface & metadata:** Removed unused OptiScaler export-name checks and low-level `win32u.dll` input hooks that tripped static AV heuristics, and added Windows version metadata to `menyoo_chaos_pack.dll`.

### Object Spooner (`F9`) Fixes
- **No player control bleed in Spooner / Free Cam:** Blocked game and character controls while `F9` Spooner or Free Cam is active so pressing `F` or flying around no longer enters nearby vehicles or moves your character.
- **Live camera while Spawn Lists stay open:** Kept the Spooner camera, crosshair, and ghost preview active while Spawn Lists are open so you can look around, line up placement, and spawn multiple entities in a row without closing the menu.
- **Ghost preview cleanup & Ped list crash fix:** Fixed transparent ghost preview peds getting left behind on placement or exit, and fixed a crash when scrolling through `Spooner -> Spawn Peds`.
- **Unarmed neutral peds & expanded Right-Click Properties:** Spooner peds now spawn unarmed and neutral by default; Right-Click Entity Properties now includes Ped Relationship (`Neutral / Friendly / Hostile / Bodyguard`), Weapon selector (including `Unarmed / Disarm`), Clear Tasks, and Vehicle Primary/Secondary Paint selectors.

### Story Mode Co-Op & Mission Replay Fixes
- **Cross-chapter replay & clean Replay Exit:** Fixed cross-chapter Story Replays hanging on a black screen during 4-player Story Co-Op, and fixed `Abort / Exit Active Mission Replay` leaving letterboxed cutscenes stuck or blocking sequential mission replays without rebooting.
- **Cleaner HUD & sync fixes:** Hid Co-Op HUD overlays cleanly over 2D loading screens, black screen fades, and letterboxed cutscenes; fixed world/interior door sync (such as bank interior doors) and non-lethal guest damage hits insta-killing full-health NPCs.

### Camera, Teleport, Watercraft, Installer & Community Fixes
- **Hotkeys (`#156`):** `Alt+F4` now passes through cleanly even when `F4` is bound as your Menyoo or Free Cam hotkey.
- **Menu layout (`#157`):** Surfaced `Peds & Bodyguards` directly at the top level of both `Player` and `World`.
- **Cameras (`#158`):** Fixed First-Person camera locking in place when switching from Free Cam or Spooner, and auto-yielded custom Third-Person camera offsets during ATMs, scripted cameras, and safehouse interiors.
- **Teleports (`#159`):** Improved multi-frame ground-height snapping on long or elevated teleports and added automatic post-teleport fall protection so you do not drop mid-air and die.
- **Watercraft & Auto-Drive:** Excluded boats and watercraft from road-only physics tweaks (Wall Grip, Sticky Tires, Drive on Water, Engine Power, Heavy Vehicle) that pulled boats sideways, and updated Auto-Drive to show `Road Vehicles Only` instead of beaching boats onto land.
- **Config & launcher safety (`#160`):** Release ZIPs now ship `menyooConfig.example.ini` instead of `menyooConfig.ini` so manual drag-and-drop updates never overwrite your settings. The installer and updater now detect desktop launcher root folders and install cleanly into `mods\MenyooDX12.dll` (or `engines\*\bin\`) instead of placing `dxgi.dll` beside a launcher EXE, and `dxgi.dll` passes straight through to System32 if loaded by desktop launcher or WebView2 processes.
- **Fitness / Body (`#136`, partial):** Fixed visual Body Fat/Muscle sliders wiping RPG Muscle, stopped writing an integer into a float field in character physique state (auto-healing previously affected saves), and cleared partial Cardio/Focus ring progress at level 5. *(Note: the phone's `Body & Nutrition` text label on previously affected saves is still being investigated — please comment on `#136` if yours still displays `Lean`.)*

---

## [4.3.0] - 2026-12-14

### Story Mode Co-Op (2-Player Duo & 4-Player Squad)
- **1-click Story Co-Op hosting & cleaner menus:** Added **Host Story Co-Op** (`2P Classic Duo` or `4P Squad`) and **Host Free Roam** right at the top of the `Online` menu, simplified Session Options (`Traffic & Crowds: Normal / Empty`), and moved entity caps under `Advanced Network`.
- **Story Partner stability & 4-player squads:** Rebuilt Story Partner handling so your partner stays synced without spawning duplicate AI partners or disappearing; in 4-player squads, the next teammate automatically becomes Story Partner if the current partner disconnects (or choose any teammate manually via `Set as Story Partner` in `Players & Teleport`).
- **Native mission objectives, subtitles & blips for guests:** Guests now receive native bottom-center mission objectives, spoken dialogue subtitles, search-zone circles, and mission blips directly on the minimap and pause map, with automatic cleanup when a mission ends or you leave the session.
- **Mission doors, interiors, props & checkpoint recovery:** Added syncing for mission door lock/open states, mission interior pinning, mission props, seated mission vehicle occupants, checkpoint retries, and screen fades, and blocked conflicting local mission starts on guests.
- **Guest combat & vehicle sync:** Fixed guest kills and rapid-fire shots not counting against Host mission enemies, and fixed a bug where guests entering synced cars could clip through the floor or get locked out of driving. *(Story Mode Co-Op covers a wide set of scripted missions — if you run into a mission-specific desync or stuck objective, please report the mission name and your `menyoo_proxy.log`.)*

### Multiplayer & HUD Polish
- **Pause Map pins & clean overlay hiding:** Native remote-player pins now appear on both the minimap and pause map, and Co-Op HUD overlays cleanly hide while the pause menu or map is open.
- **Readability & ride smoothness:** Added overhead armor bars and `[Partner]` badges, fixed the guest player-count display in 2P/4P Story lobbies, smoothed high-speed shared vehicle rides, and improved weather, snow, clock, and police siren sync.

### Controls, Trainer & Installer Fixes
- **Free Cam & Object Spooner polish:** Moved **Free Cam / Spooner Hotkey** and **Free Cam Controller Combo** to the top of `Settings -> Controls` (defaulting the controller combo to `Off` so it does not trigger by accident), and fixed exiting `F9` Object Spooner Camera leaving the top `OBJECT SPOONER` banner stuck on screen.
- **Trainer & wardrobe fixes (`#100`, `#127`, `#146`):**
  - Fixed `No Gym Workout Cooldown` hiding Story Mode missions (`#127`).
  - Fixed `No Recoil` corrupting nearby weapon modifier memory and added safeguards for aircraft flight (`#146` — please let us know if any specific aircraft or save still behaves oddly).
  - Fixed `Live Stats` not allowing you to lower integer or float values with the Left arrow.
  - Fixed `Separate Body Profiles` leaking body scales and morphs across protagonist switches.
  - Fixed `Remove Active Slot (Shoes)` leaving sneakers on, fixed saved outfits on protagonists (`#100`), and skipped protagonists when stripping nearby NPCs.
- **Installer, universal proxy & localization:** Updated the installer and universal DirectX 12 proxy to ignore `*installer*.exe` helper executables, and updated all 9 language packs.

---

## [4.2.9] - 2026-12-13

### Classic Object Spooner (`F9`)
- **Full Classic `F9` Object Spooner Camera & HUD:** Added Classic **`F9`** Object Spooner Camera (choose between Object Spooner and HUD-free Cinematic Free Cam via **`F9 Keybind Mode`**) with a live color-coded crosshair, 3D wireframe bounding boxes, top-right spawned-entity counters, and a dynamic bottom control bar.
- **In-camera controls & live crosshair Spawn Previews:**
  - Hold **`LMB`** to drag aimed entities, **`Scroll`** to pitch or adjust drag distance, **`Q / E`** to roll (or rotate Spawn Previews), **`RMB`** to open **Entity Properties** in place without leaving Spooner Camera, **`Up`** to toggle Database tracking, **`Del`** to delete, **`C`** to clone, **`M`** to drop world markers, and **`F`** to open or close the Spooner menu in-camera.
  - Added live crosshair Spawn Previews for Objects, Vehicles, and Peds, an interactive **Entity Properties** menu (real physics collision, dynamic physics, frozen, health, invincible, fireproof, visibility, opacity, gravity, scale, attachments, Vehicle Quick-Edit, and Ped options), world markers, and extended scene/map saving and loading.

### Story Mode Safety, Trainer & Localization
- **Story Mode save-blocking fix (`GH #149`, `GH #132`):** Updated `Never Wanted`, single-player vehicle spawning, `Heal & Refill`, wanted adjustments, weather cycling, and built-in cheat flags so trainer actions no longer lock Story Mode saving.
- **Full German (`Deutsch`) language pack (`GH #147`):** Added complete German localization across the entire menu.
- **Trainer, vehicle & UI fixes (`GH #127`, `GH #148`, `GH #150`):**
  - Added **`Police Response Delay`** (`Vanilla`, `Instant`, `10s–300s`) under **`Player`** (`GH #148`), always-visible **`Restore Original Character`** / **`Restore Male Lead`** / **`Restore Female Lead`** options, **`Copy My Current Outfit`** in Part Transferrer, **`Unlock All Weapons in Trunk / Stash`** and **`Pull Trunk Weapons to Hand`** under **`Weapons -> Ammo & Loadout`**, configurable **`Free Cam Controller Combo`** (default **`RB + D-Pad Left`**), and **`Waypoint Teleport Hotkey`** rebinding + input capture (preventing `F6` cursor clashes).
  - Fixed **`Settings -> Pause All Cheats`** to cleanly pause and restore active cheats (including `Free Purchases` and `Disable AFK Camera`), fixed turning **`Manual Gearbox`** off while the controller hold toggle was active, synced **`Ground Snow Coverage`** back to `0%` on rain/storm weather, fixed Model/Animal Changer entries pinned in **`Favourites`**, and raised the Favourites cap to 256 (`GH #150`).
  - Fixed explicit 3D teleports (Bookmarks, World Atlas, Custom Coords) snapping interiors to roofs or ground level, fixed **`Max All Gym Stats`** turning characters bright red (and automatically clears the red sunburn tint on already-affected saves when adjusting gym stats or resetting body morphs), preserved each protagonist's natural height when resetting body scale (`GH #127`), fixed `Strip Me` / `Strip NPC` base body layers (and synced stripped outfits in Co-Op), and fixed Auto-Pilot waypoints, Seatbelt ragdoll restore, CCTV stealth, Clear Area / Delete Gun Co-Op peer safety, and plugin gravity/unload stability.

### Multiplayer, Dedicated Servers, Relays & Online Launcher
- **Streamer-safe `Player UID` masking:** Masked **`Player UID`** by default (`••••••••••••`) with Reveal and Copy buttons in both `menyoo-online-launcher.exe` and the in-game **`Online -> Session Options`** menu.
- **Session, party & server reliability:**
  - Fixed Street Race finish timers and disconnect pruning, Infected Tag `[IT]` transfers, Story Co-Op cutscene skip voting and partner matching, late-join party mode updates, and clean session teardown when switching servers via **`Join Running Game`**.
  - Added dedicated server IP bans (`banip` / `unbanip`), optional `/register` and `/login` account authentication, optional trainer policy enforcement, returning-player saved-position teleport, background relay DNS resolution, strict coordinate validation before autosave, Lua sandbox hardening (text-only `load` and configurable memory cap), and cross-IP hijack protection + rate limiting on official relays.

---

## [4.2.8] - 2026-12-13

### Multiplayer, Co-Op & Dedicated Servers
- **Custom & copied NPC outfit sync (`GH #100`):** Expanded synced wardrobe capacity to 64 items with clothing prioritized over tattoos, added hair color and item variation sync, streamed donor character models for copied NPC looks, and stripped previous clothing cleanly when swapping to custom or composed outfits. *(Let us know on `#100` if any specific wardrobe pieces still fail to show up on another player's screen.)*
- **Traffic, vehicle paint & mods sync:**
  - Fixed floating bus and car passengers left behind after ambient vehicles despawn, and stopped local drivers from disappearing out of rolling cars nearby.
  - Fixed custom body and wheel paint (including jet black and unmodded cars), headlights, plates, and full mod kits failing to apply on remote players' cars when vehicle models finish streaming in.
- **Combat, movement & world sync:**
  - Fixed menu-given weapons failing to play gunshot audio for remote players, fixed Minigun gunfire and Flare/Bow/Stun Gun handling in Co-Op, and fixed remote melee attacks getting characters stuck in a prone/crawling pose.
  - Fixed crouched/prone aiming stances, smoother high-ping catch-up without snapback, synced emotes, instant seat-switching and vehicle exits, carjack duplicate cars, shared wanted-level races (while respecting `Never Wanted`), water swimming/climb-out buoyancy, and clearing shared Spooner maps on Guests.
- **64-slot Dedicated Servers & Relays:**
  - Fixed players #17–64 not appearing in larger dedicated lobbies, prevented duplicate-account reconnects from rolling back saved cash or leaving ghosts, improved full-auto PvP hit registration and server-side damage checks, added distance-based state throttling, cached player/vehicle appearance on the server for clean late-joins, and made official relays remove disconnected peers immediately.

### Vehicles, Weapons, Player & Camera
- **Vehicle handling, power & paint:**
  - Recalibrated **Tire Grip** (finer `0.05x` steps) and **Engine Power** so live vehicle stats update and values below `1.0x` reduce power smoothly, stopped standing burnouts from cutting out, removed the broken Tire Smoke color option that interfered with vehicle speed, and fixed sticky cached paint overriding Auto Shop resprays.
  - Fixed **`Everyone Ignores Player`** periodically closing Auto Shop doors and pacifying non-hostile shopkeepers.
- **Weapons & loadouts (`GH #126`):**
  - Tightened **No Recoil & Perfect Accuracy** so weapon swaps apply immediately with deeper spread reduction.
  - Moved sports props out of combat weapon presets, excluded placeholder duplicate weapons from themed loadouts, and expanded **`Remove All Weapons`** to disarm first and clear stored vehicle trunk inventories. *(Please report on `#126` if any specific item still remains on your save.)*
- **Gym, fitness, BuckMe, homing & voice (`GH #136`, `GH #137`, `GH #138`):**
  - Cleared all five workout cooldown tables, fixed muscle stat updates in the Phone/Pause readout, and preserved `5/5` steroid strength tiers instead of resetting them back to `4/4`.
  - Updated **`Unlock Bank & Workshops`** and BuckMe cash actions with a multi-step setup flow for early- and late-game saves that do not yet have an active bank account. *(Let us know on `#137` if your save still refuses to open the bank account.)*
  - Improved aircraft homing missile lock-on against airborne targets in Co-Op/LAN PvP (`GH #138`).
  - Fixed **`Protagonist Voice on NPC Swap`** blocking Greet and Taunt prompts on swapped characters.
- **First-Person Real-Body Mode & 1P Speedometer:**
  - Upgraded First-Person body hiding into **`First-Person Body Mode`** under **`Camera -> First-Person`** (`Head Only (Real Body)` by default so your torso, arms, and legs remain visible without hair/hat clipping, plus `Hide Whole Body` and `Show Full Body`).
  - Added **`Show Speedometer in 1P Driving`** (enabled by default) with smooth live vehicle speed updates while driving in First-Person.

---

## [4.2.7] - 2026-12-13

### Classic Cinematic Free Cam (`F9`)
- **1-key Cinematic Free Cam:** Toggle Detached Free Cam directly with **`F9`** (rebindable under **`Camera -> FreeCam`** or `menyooConfig.ini`) or **`LB + D-Pad Right`** (`L1 + D-Pad Right`) while the game world keeps running and your character stays in place.
- **Classic controls, auto-hide HUD & input lock:**
  - Added **`Q / E` up & down** (plus triggers), **`Ctrl` slow precision speed** alongside **`Shift` fast**, camera roll on **`Z / X`** (or `LB / RB`), live FOV zoom (`+` / `-` or `D-Pad Up / Down`), and quick **`T`** teleport player to camera.
  - Added **Auto-Hide HUD & Menu while Free Cam is active** (restoring your HUD cleanly on exit) and full game-input swallowing while flying so camera movement does not trigger player actions.

### Vehicle Customs & Startup Presets
- **`Max Performance Only` upgrade:** Added **`Max Performance Only`** under **`Vehicle -> Customs`** to upgrade engine, transmission, brakes, turbo, nitro, and armor without changing bumpers, bodywork, suspension, or wheels.
- **Aircraft & boat vehicle safety (`GH #141`, `#146`):** Restricted **Manual Transmission**, **Hydraulics / Jump Around**, and **Suspension / Slam** to road vehicles so flying planes or helicopters and boating no longer crash or stall, kept **Wash / Auto-Wash** from cutting aircraft engines mid-flight, and preserved forward speed when hopping a moving car with Hydraulics.
- **Saved Day Cycle Speed (`GH #145`):** **`startup_preset.ini`** now saves and restores your selected **Day Cycle Speed** (including `1:1` real-time).

### Online Co-Op & Menyoo Online Launcher
- **Water & swimming sync fix:** Fixed remote players swimming in pools or water causing FPS drops or frozen swim movement.
- **In-app launcher update panel & staging hygiene:** Replaced instant updater launches in `menyoo-online-launcher.exe` with an in-app **Launcher Updates** panel (**`Check for Updates`**, **`Update Now`** confirmation dialog, and an optional startup check), and switched updater scripts to a standard staging folder name.

---

## [4.2.6] - 2026-12-13

### Official South America Relay
- **New São Paulo (SA-East) official relay (`152.67.61.235:27019`):** Added a third official public relay in São Paulo alongside US-West (San Jose) and EU-Central (Frankfurt). **`Auto (Best Ping)`**, **`Public & LAN Lobbies`**, **`menyoo-online-launcher.exe`**, and dedicated servers now query all three regions automatically and route cross-region room codes between them.

### Online Co-Op — Movement, Weapons & PvP
- **Grounded remote player movement, aiming & weapon sync:**
  - Fixed subtle floating and micro-spasm while remote players stand or turn, and replaced frozen sliding with natural footstep catch-up and planted stops.
  - Fixed crouch sliding, missing jump animations, sprint A-pose/jitter, and characters walking in place after stopping, plus smoother climbing onto car roofs and ledges.
  - Fixed on-foot and drive-by aiming and shooting animations, added retries when a remote player's equipped weapon fails to appear on the first try, and fixed remote weapon flashlights rendering an oversized opaque beam cone.
- **PvP combat & melee (`GH #101`):**
  - Fixed a Host/Client Friendly Fire mismatch and cleared friendly-fire damage blocks when **Friendly Fire** is turned on so shots and melee hits register reliably between players.
  - Lowered the hit-reaction stagger threshold for punches and light weapons, and replaced erratic melee AI animations on remote characters. *(If you still run into weapon hits or melee desync in a live lobby, please report the weapon and setup on `#101` or `#bugs`.)*

### Online Co-Op — Story Missions, Party Modes & World Sync
- **Story Co-Op & Missions:**
  - Fixed live mission objective blips and the gold compass marker on Guests, and kept mission enemies and vehicles syncing cleanly over relays and even when **`Empty World`** is enabled.
  - Fixed Guest cutscene loading, added **`Vote Skip Cutscene`** in the Online menu, paused world/teleport updates safely during cutscenes, synced mission launches and aborts, cleaned up leftover blips/cutscenes on Host Migration, and allowed teammate explosives to damage mission targets when Friendly Fire is off.
- **Party Modes:**
  - **Street Race:** Fixed finish-line detection on elevated roads and bridges, added the cyan finish compass marker, and fixed finished standings display.
  - **Infected Tag:** Added a short cooldown after receiving `[IT]` to stop instant tag-back loops, plus automatic `[IT]` handoff on disconnect.
  - **Chaos Together & Shared Stunt Maps:** Temporary Chaos effects now auto-revert when stopped or leaving a session, and shared stunt props now preserve their full 3D rotation.
- **Vehicles, traffic & NPCs:**
  - Fixed passenger car duplication when the Host exits a shared vehicle, smoothed high-speed passenger and motorcycle sync, fixed close-range synced cars turning invisible and nearby traffic popping in and out while driving, removed phantom explosion audio on first vehicle entry, and improved synced NPC outfits and walking transitions.

### Lobbies, Dedicated Servers & Menyoo Online Launcher
- **Lobbies, chat, menu & safety:**
  - Fixed **`Join by Password`** for private passworded rooms (while keeping unique room codes, automatic password prompts, and `CODE:PASSWORD` support for public locked rooms), and started **`Join by Code`** empty instead of overwriting input with unrelated clipboard text.
  - Fixed live chat message ordering (oldest at top, newest at bottom), ensured kick/ban/disconnect notifications show even after dropping back to offline, restored the Host's previous single-player traffic and ped density after leaving **`Empty World`**, and exposed **`Session Mode`**, **`Ride with Friend`**, and **`Board Vehicle`** actions in the Online menu.
  - Added an **`Accept Host Summons`** toggle under **`Online -> Session Options`** with a summon safety guard (rejecting bad ocean/sky coordinates) and blocked spoofed client events and non-host summons.
- **Dedicated servers (`menyoo-server`):**
  - Fixed solo server status showing `CONNECTED` instead of `CONNECTING...` and expanded the session pill and `[Z]` player list up to 64 players.
  - Added automatic world-sync authority handoff when players join or leave, fixed duplicate state-packet flooding in larger lobbies, fixed kick/ban auto-rejoin loops with a reconnect cooldown, and added server operator roles (`admins` in `server.toml` and `op` / `deop` console commands).
- **Menyoo Online Launcher (`menyoo-online-launcher.exe`):**
  - Fixed **`Join Running Game (No New Window)`** failing when `dxgi.dll`/`version.dll` is already loaded by the running game, applied saved **`Characters`** model hashes automatically on join, enabled **`Direct Connect`** for both dedicated servers and LAN/VPN hosts (plus cross-region room codes and inline password entry for saved Favorites), and fixed **`Write server.toml`** to save beside the server executable with `public`, `friendly_fire`, `fair_play_no_godmode`, and `admins` fields.

---

## [4.2.5] - 2026-12-13

### Online Co-Op & PvP
- **Host-only `Summon All`:** Restricted **`Summon All Friends Here`** so only the active lobby Host can send summons, and clients now ignore incoming summons from non-host peers (with a 3-second cooldown) to stop Summon All spam in public PvP lobbies.
- **Fighter plane & vehicle homing lock-on in Co-Op/LAN PvP (`GH #138`):** When Friendly Fire (PvP) is enabled and Passive Mode is off, remote players' vehicles now clear invincibility/damage-proof blockers and sync targeting flags so aircraft homing missiles can lock onto remote PvP players. *(Make sure **Friendly Fire (PvP)** is enabled and **Passive Mode** is off; let us know on `#138` if homing lock-on still misses on a specific aircraft.)*

### Menyoo Online Launcher
- **Join a server while the game is already running:** Added **`Join Running Game (No New Window)`** (and **`Send to Game`** in Direct Connect) in `menyoo-online-launcher.exe`, plus live auto-join detection in-game so you can join or switch servers from the launcher without opening a second game window.
- **Auto-saving settings & profile:** Profile, DirectX 12 runner path, launch arguments, relays, friends, and characters now save automatically shortly after editing instead of requiring a manual Save click every time.
- **1-click Online Launcher updater (`Update-Menyoo-Online.cmd`):** Added a header **`Update`** button and bundled **`Update-Menyoo-Online.cmd`** inside `Menyoo-Online-v4.2.5-Windows-x64.zip` to update the launcher, dedicated server, and Online DLL in place while keeping your `profile.json`, `server.toml`, database, and Lua `resources/` intact.

### Weapons
- **`Remove All Weapons` improvements (`GH #126`):** Improved inventory and weapon-wheel clearing so more held and stored weapons are removed cleanly while keeping fists, phone, and bags intact. Let us know on `#126` if any specific trunk weapons or sports props still stick around on your save.

---

## [4.2.4] - 2026-12-13

### Online Co-Op & Menyoo Online Launcher
- **Fixed vehicles turning hot pink when entering them in Co-Op:** Stock vehicles hold an unset `#FF008F` shader tint value until a custom RGB tint is explicitly written, which caused Co-Op vehicle sync (and saved/repaired vehicle color checks) to read and broadcast neon pink instead of the car's actual paint color. Paint sync now reads the vehicle's real equipped paint swatch first, ignores the unset shader sentinel (including incoming packets from older clients), and avoids overwriting native paint swatches when a close paint swatch matches.
- **Fixed Online Launcher version badge & runner setup:** The standalone **`Menyoo Online`** launcher now displays its real build version instead of staying stuck on `v4.2.0`, adds a **`Browse...`** button for picking your Windows DirectX 12 runner or launcher `.exe`, warns if a console PE binary is selected instead of a Windows runner, and clarifies that you can also drop `dxgi.dll` + `menyooStuff` into your runner's `bin` folder and join from **`F7 -> Online`** in-game.

### Story Mode, Fitness & UI
- **Vehicle & weapon portrait preview cards enabled by default:** Switched `show_previews = true` in the shipped default `menyooConfig.ini` so vehicle and weapon info cards show right away in the spawner without having to toggle them on first.
- **Hunger/tiredness, `Max All Stats` muscle sync & `Restore Vanilla Body from Stats` (`GH #136`):**
  - Updated **`Disable Hunger & Tiredness`** to also hold overfed state at baseline, reset metabolism hunger/fatigue decay timers, and keep the survival/hunger core replenished.
  - Updated **`Max All Stats`** to include the protagonist muscle stat and refresh the Phone Fitness app without changing body weight.
  - Added **`Restore Vanilla Body from Stats`** under **`Player -> Body & Fitness -> Body, Fat & Muscle Presets`** (localized across all 8 languages) to clear custom body sculpts, height/scale overrides, and outfit locks and rebuild your character's natural body from live weight and muscle stats.
- **Additional mascot bodysuit wardrobe entries (`GH #124`):** Added three previously unlisted mascot bodysuit items/variants (**Spirit Purple Fursuit Suit**, **Vice Graphic Mascot Bodysuit**, and **Vice Graphic Mascot Bodysuit Alt**) to the wardrobe catalog.

---

## [4.2.3] - 2026-12-13

### Online Co-Op
- **Fixed vehicles exploding within 100 m in Co-Op:** Fixed a vehicle-damage sync bug where healthy nearby traffic cars could be falsely marked as wrecked inside the 100 m world-sync bubble and detonated on sync. Vehicle wreck detection now reads the game's wrecked flag properly and never triggers explosions on first sight or spawn.

### Story Mode, Outfits & Camera
- **Saved custom NPC outfits & protagonist switching:** Added **`Keep Protagonist on NPC Outfits`** (on by default under **`Player -> Outfits -> Saved Outfits`**). Loading a saved custom NPC outfit onto Jason or Lucia now wears that character's look and custom clothes/hair while keeping your Story Mode protagonist active so Jason/Lucia switching keeps working. Turning it off performs a full model swap and waits for the new model to settle so your saved clothes apply on the first click instead of being overwritten by the default outfit. Also fixed Wear Appearance saved outfits dropping customized items on reload, and prevented empty tag maps from making characters invisible.
- **Free Purchases (`GH #102`):** Added a **`Free Purchases`** toggle under **`Player -> Cash & Bank`** that sets shop item prices to `$0` while enabled and restores all original prices when turned off or unloaded.
- **Disable AFK Camera (`GH #134`):** Added a **`Disable AFK Camera`** toggle under **`Camera -> Camera & Visuals`** and **`World -> Visual Filters`** to prevent the idle cinematic camera from kicking in while standing still.
- **Windows version metadata on `menyoo-preview.exe`:** Added proper Windows file/version metadata to `menyoo-preview.exe` so every executable and DLL in both release packages carries matching version info.

---

## [4.2.2] - 2026-12-13

### Weather, Vehicles & Physics
- **Wet roads, standing puddles & Hurricane effects:** Fixed rain and storm weather overrides leaving roads completely dry and skipping Hurricane storm effects. Selecting rainy or storm weather now wets surfaces and builds standing puddles properly, and switching back to dry weather clears wetness cleanly.
- **Heavy Vehicle / Increased Mass (`GH #129`):** Fixed `Heavy Vehicle / Increased Mass` (`1x`–`10x`) not changing vehicle weight on parked or active vehicles. Mass scaling now updates your current vehicle's physics weight directly without affecting traffic or other cars of the same model, and restores original weight when turned off or when exiting.
- **Vehicle bouncing fixes (`GH #129`):** Fixed vertical bouncing and suspension hopping when `Engine Power`, `Sticky Tires`, or `Super Downforce` are active by applying smooth physics velocity instead of snapping vehicle height directly.
- **Finer Engine Power steps (`GH #133`):** Changed `Engine Power` multiplier steps from `0.5x` down to `0.05x` so you can dial in subtle power bumps like `1.05x` or `1.15x`.

### Story Mode Cash, Gym Stats & Dedicated Server
- **Lock Wallet / Lock BuckMe / Lock Cash above vanilla caps (`GH #102`):** Fixed `Lock Wallet`, `Lock BuckMe`, and `Lock Cash` failing to restore your locked balance after spending when `Unlock Cash Caps` is off (for example after reloading a save with a high balance). Manual cash adds still respect vanilla caps unless `Unlock Cash Caps` is turned on.
- **Gym Stats & character-switch body clipping (`GH #127`):** Fixed `Max All Gym Stats` and Gym strength/fat adjustments triggering torso scaling overrides that caused shirt clipping after switching characters, and widened default protagonist scale tolerance so Lucia's vanilla height is no longer treated as a custom height override.
- **Dedicated server `server.toml` startup fix:** Fixed `menyoo-online-launcher.exe`'s **Host** tab writing `tags` as a TOML array that stopped `menyoo-server.exe` from starting. Both the launcher and dedicated server now accept comma-separated strings and array `tags` formats.
- **Windows version metadata on standalone tools:** Added proper Windows file/version metadata to `menyoo-online-launcher.exe`, `menyoo-server.exe`, and `menyoo-relay.exe` to help reduce false antivirus warnings.

---

## [4.2.1] - 2026-12-13

### Cash & Bank (BuckMe Checking) & Controls
- **BuckMe Checking cash-add fallback (`GH #89`, `#102`):** Improved Story Mode cash adds so that if the game's normal slot-based bank deposit silently drops on an existing BuckMe Checking balance, Menyoo now checks whether the balance actually changed and falls back to targeting your active Checking stack directly and refreshing the Phone Banking display. Expanded cash-add diagnostics in `menyoo_proxy.log` so any remaining save-specific BuckMe issues can be traced quickly — please test on affected saves and report back with your log if BuckMe Checking adds still do not register.
- **Separate `Lock Wallet (Pocket Cash)` & `Lock BuckMe (Checking)` toggles:** Added dedicated `Lock Wallet (Pocket Cash)` (keeps pocket cash pinned and restores it even if your wallet drops to `$0`) and `Lock BuckMe (Checking)` (restores BuckMe Checking within a second after spending while letting earnings and `Add BuckMe` raise the locked balance) toggles under **`Player -> Cash & Bank`**.
- **Configurable / Disableable Waypoint Hotkey (`F6`):** Added a **`Waypoint Hotkey`** option under **`Settings -> Controls`** (`waypoint_key` in `menyooConfig.ini`, default `F6`) so you can rebind Teleport to Waypoint or set it to **`None (Disabled)`**.

---

## [4.2.0] - 2026-12-13

### Menyoo Online Dedicated Servers & Server Browser Launcher
- **Standalone Desktop Server Browser (`menyoo-online-launcher.exe`):** Added a standalone native launcher for browsing live public and password-protected servers (with search, filter pills, direct connect, saved characters, friends/profile persistence, and 1-click runner auto-join using the zero-cheats Online-Only `dxgi.dll`) plus a built-in **`Host`** tab to configure and manage a local dedicated server.
- **Dedicated Server (`menyoo-server`) with SQLite & Lua 5.4:** Added a standalone authoritative multiplayer server for Windows and Linux (`x86_64` / `aarch64`, up to 64 players) with embedded SQLite persistence (`players`, `inventory`, `vehicles`, `server_kv`), sandboxed Lua 5.4 resource scripting (`freeroam-core` and `rp-starter` example resources included), server-to-client notifications/teleports/world sync/vehicle spawns/cash updates, automatic Master List registration (`[DEDICATED]` / `[LUA]` / `[PW]` tags in both the Desktop Launcher and in-game `Public & LAN Lobbies`), and a 1-command Ubuntu `systemd` deployer (`scripts/deploy-server-ubuntu.sh`).

### Story Mode, Customization & Plugin SDK
- **Drop-In Custom Menu Header Banners (`menyooStuff\Headers\`):** Drop any `.png` or `.jpg` banner (`~420×110` / `3.8:1` recommended) into `menyooStuff\Headers\` and cycle it live under **`Settings -> Appearance -> Menu Header Banner`** (with `MENYOO DX12` kept visible in the menu footer bar). Added **Plugin SDK v6** (`set_custom_header_png` / `clear_custom_header_png`, backward-compatible with v1–v5 plugins).
- **Protagonist Switch Height & Torso Fix (`GH #127`):** Stopped `Separate Protagonist Body Profiles` from normalizing vanilla protagonist scale or writing zeroed fat/muscle morphs on character switches when you have not edited body/height sliders (fixing Jason and Lucia becoming eye-level height and torso shirt clipping on default settings), and prevented unedited incoming protagonists from inheriting outgoing overrides.
- **Weapon Wheel, Drive-By Holster & HUD FPS Fixes (`GH #130`):** Fixed `Allow Weapons Everywhere (Clubs / Interiors)` blocking Unarmed/Fists selection on the weapon wheel; fixed `All Weapons Driveby` dropping rifles and shotguns onto the road when holstered inside a vehicle (preserving the holster attach slot while patching only the in-hand slot); and fixed Menyoo's HUD FPS readout counting presents twice on wrapped/frame-gen swapchains.
- **Saved Copied NPC Outfits Across Zones (`GH #100`):** Saved copied-NPC outfits now record and stream the donor's packfile/look before composing so NPC-specific clothing pieces load cleanly even when re-applied far away from the original NPC's area.
- **Donor Appearance & Wardrobe Fixes (`GH #97`):** `Appearance Outfit Variant` now applies live on Left/Right without re-applying the ped; protagonist facial morph overrides pause while wearing a donor ped face so donor faces no longer distort; and `Head and Hair Only` mode now also copies the donor's skin tone.
- **Heavy Vehicle / Increased Mass (`GH #129`):** Added a `Heavy Vehicle / Increased Mass` (`1x`–`10x`) slider under `Vehicle Options` that scales your current vehicle's real physics mass and restores its original mass cleanly when turned off or when exiting.
- **Always Unidentified (Hollow White Stars):** Added an `Always Unidentified (Hollow White Stars)` toggle under `Player -> Wanted` that clears recognized witness/ID state so active wanted stars stay hollow white.

### Installer, Uninstaller & Packaging
- **Thorough Uninstaller Cleanup:** Expanded `Uninstall-Menyoo.cmd` and `scripts/install.ps1 -Uninstall` to detect both ASCII and UTF-16LE `Menyoo DX12` version-info markers across `dxgi.dll`, `version.dll`, `dxgi_chain.dll`, `dinput8.dll`, `winmm.dll`, `mods\*.dll`, `mods\*.asi`, and `plugins\dxgi.dll` (leaving third-party mods untouched), back up custom `menyooStuff\Headers\` banners alongside other user data, and scan parent/sibling runner folders for any other surviving Menyoo DLL copies so uninstall does not leave a stray copy recreating `menyooStuff\`.
- **Standalone Online Packaging:** Updated `scripts/package-release.ps1` to stage `menyooStuff\Headers\README.txt` and optionally build/package `Menyoo-Online-v4.2.0-Windows-x64.zip` (launcher, dedicated server, Online-Only `dxgi.dll`, Lua resources, and server docs).

---

## [4.1.5] - 2026-12-13

### Multiplayer & Online Co-Op
- **Remote movement, aiming & shooting:** Replaced legacy movement and aim calls so other players visibly walk, sprint, crouch-walk, jump, aim while moving, and play firing animations on foot instead of sliding or standing stiff; fixed weapon sync toggling weapons back off mid-equip and cleared unintended flashlight beams on remote players' weapons.
- **Vehicle drive-by, passenger exit & high-speed smoothness:** Added driver and passenger drive-by aiming and shooting from inside vehicles; replaced teleporting on passenger exit with a natural door-open exit animation at low speeds; and fixed high-speed car/motorcycle jitter and trailing lag over WAN connections.
- **Vehicle ownership & destruction sync:** Stopped duplicate cars from spawning or vanishing under passengers when a host exits or changes vehicles (the driver now always holds vehicle control); synced vehicle door break-offs, window shatters, lights, fire, and repairs; fixed dead NPCs vanishing right after being killed; and added drivers to synced traffic and police cars so they no longer appear empty.
- **Relay host migration & crash fixes:** Updated the relay and client so another player automatically takes over as host if the host leaves or crashes instead of leaving the session stalled (both official US-West and EU-Central relays are already updated to `v4.1.5`), and added null guards targeting two Co-Op ragdoll crashes (`+0x4be11a7` / `+0x01c97b69`).
- **Lobby joining, HUD & session controls:** Fixed `Join by Code` auto-joining clipboard codes before you can edit them, added `Join by Password` directly in the `Online` menu plus password prompts for `[PW]` public lobbies, switched `[T]` chat to a non-blocking bottom-left inline bar (showing recent lines while typing), added a `[Z]` quick player list overlay, moved kill/join/leave events into a unified bottom-left feed with matching player colors across radar blips and 3D nameplates, and added personal `Passive Mode` and Free-Roam `Shared Wanted Level` toggles.

### Story Mode, Trainer & UI
- **Outfits, wardrobe & character fixes:** Fixed copied NPC outfits stripping back to underwear after teleporting or streaming into a new area; fixed a `v4.1.4` regression where swapping into an NPC model could strip the character or lock hair/closet grooming a couple seconds later; fixed fursuit paws/feet and Apex outfit variation matching; added an optional `Protagonist Voice on NPC Swap` toggle in `Skin Changer` (covering both vocal efforts and Greet/Taunt ambient speech); added a `Relationship & Criminal Profile` submenu under `Player -> Body & Stats`; and fixed the default `180 cm` height override and swapped protagonist body profile slots (`Height` now defaults to vanilla until changed).
- **Stutter & FPS regression fix (`GH #128`):** Replaced `v4.1.3`'s per-frame page-cache expiry with a pinned title-image range and tiered cache refresh (still revalidating immediately on character swaps and cutscene transitions), addressing the stutters and frame drops reported when using `Engine Power`, `Tire Grip`, or opening the menu.
- **Weapons, fire & custom fonts:** Fixed `Remove All Weapons` and `Remove Current Weapon` leaving stuck items (such as basketballs or blank-stat placeholder weapons) in the Weapon Locker and hid placeholder zero-damage weapons from normal lists; fixed `Extinguish Nearby Fire`; added custom `.ttf`/`.otf` font loading under `Settings -> Appearance -> Menu Fonts` (`menyooStuff\Fonts\`); and cleaned up the `dxgi.dll` PE layout and version metadata to help reduce antivirus false positives.

---

## [4.1.4] - 2026-12-12

### Online Co-Op Improvements
- **Natural passenger vehicle entry:** Friends boarding your stationary or slow-moving vehicle (`< 3 m/s`, within `8 m`) now walk up and use the door-open entry animation instead of warping straight into the seat, falling back cleanly to instant warp if the car accelerates, moves away, or takes too long.
- **Live Body & Stats sync:** Changes to character height, physique preset, fat, and muscle now sync to other players in the lobby (including resetting back to default), instead of locking everyone to the body shape you joined with.
- **Custom Room Password / Static Lobby Code:** Added an optional `Room Password / Static Code` setting in `Online -> Session Options` so friend groups can host and rejoin using a reusable password or fixed room code instead of a new random code every session (supported by updated relays, with automatic fallback notice on older relays).
- **PvP combat, melee & gunshot audio (`GH #101`):** Fixed friendly-fire remote gunfire skipping ped firing audio/impact events when `Friendly Fire` is ON, constrained remote melee replay to targets in front of the swinging player so punching stops playing random AI animations on distant peds, and added pain vocalization and heavy-hit stagger reactions on PvP hits.

### Character, Wardrobe, Weapons & Controls
- **Copy Nearest NPC & Saved Model / Outfit fixes (`GH #114`, `#ticket-0019`):** Fixed copying a nearby NPC still reporting Jason's hash when saving or copying hashes; Saved Outfits now remember the swapped ped model/appearance donor so reloading a saved NPC model restores that ped instead of turning the protagonist naked or glitched; persisted hair primary/secondary colors across saves; and prevented Lucia's original head from reappearing over custom NPC saves after restoring and reapplying.
- **Standing NPC melee after Skin Swap (`GH #114`):** Swapping into a generic NPC now assigns the player relationship group and player brawling style after model refresh so standing punches and kicks connect on upright NPCs right away (not just vehicles or downed peds).
- **Skin Changer Gender Filter (`GH #114`):** Added an `All / Male / Female` gender filter in `Skin Changer`.
- **Custom action hotkeys in `keybinds.ini` (`GH #121`):** Expanded `keybinds.ini` to support binding arbitrary menu actions (such as `fix_and_clean`, `wipe_heat`, `heal`, `teleport_to_waypoint`, `action:<Name>`, or `label:<English Label>`) with `Create Sample keybinds.ini` and `Reload keybinds.ini` buttons under `Settings -> Controls -> Custom Keybinds`.
- **No Recoil, Bodyguards (`GH #122`) & Strip State:** Upgraded `No Recoil` to also zero weapon camera recoil shake and reticle sway (cleanly restored when toggled OFF); added `Bodyguard Accuracy`, `Bodyguard Engagement Range`, and `Bodyguard Car Sidearm` controls in `Peds & Bodyguards`; and preserved stripped clothing state across `Wipe Heat` and cutscene endings.

### Installer & Uninstaller
- **Automatic user-data backup on uninstall:** `Uninstall-Menyoo.cmd` and `install.ps1 -Uninstall` now automatically back up your saved `Vehicles\`, `Outfits\`, `Loadouts\`, `Spooner\`, `Maps\`, custom `scripts\`, `menyooConfig.ini`, `Favourites.ini`, `teleports.json`, `saved_outfits.json`, `keybinds.ini`, and `startup_preset.ini` into a timestamped `Menyoo-Backup-YYYYMMDD-HHMMSS\` folder before removing `menyooStuff\`.
- **Better runner folder detection:** Added `bins\` / `bins\<version>\` auto-detection across DirectX 12 runners and added a warning + 1-click redirect if you accidentally point the installer at a Cargo build output folder (`sources\*\target\release\`).

---

## [4.1.3] - 2026-12-12

### Crashes & Compatibility
- **Mid-gameplay / mission-swap crash (`GH #106`, `#115`):** Expired cached heap/pool page-validity entries every main tick (keeping only image pages cached) so decommitted memory regions during mission transitions and character switches (such as Hydroblast) are re-checked before reading instead of causing access violations.
- **Menu-open GPU device removal (`GH #106`):** Stopped secondary or frame-gen layer swapchains from taking over the primary swapchain context once the primary swapchain has presented, targeting the `0x887A0004` device reset reported when opening the menu.
- **OptiScaler + XeFG (`GH #98`):** In `version.dll` mode, skipped hooking `dxgi.dll` factory creation when an external `dxgi.dll` / OptiScaler DLL is present so OptiScaler can create its own swapchain buffer count without conflicting with Menyoo's overlay attach. If OptiScaler/XeFG still throws an error on your setup, please share your updated `menyoo_proxy.log`.

### Vehicle & Gameplay Fixes
- **Vehicle paint & livery reset on repair / wipe heat (`GH #111`, `#112`, `#121`, `#51`):** Removed the wear-clearing path added in `v4.1.1` that zeroed vehicle shader color slots and stripped liveries during `Fix & Clean`, `Repair Vehicle`, `Wipe Heat` / `Clear Wanted`, `Auto-Clean`, and `Vehicle God Mode`. Repairs now snapshot and preserve custom RGB/paint colors, and Saved Vehicles re-apply liveries (such as the NOOSE APC) after custom paint settles.
- **Apex Parts & Customs (`GH #110`, `#51`):** `Body Livery / Decal Index` now cycles real vehicle livery mod items when present, switching `Preset Composites` removes the previous preset before applying the next one, selecting `Stock / None` restores the original factory part instead of leaving empty slots, and `Apex Parts` now includes a 1-click `Reset Vehicle to Stock` action that only reverses Menyoo-applied parts and restores replaced factory pieces.
- **Real vehicle & weapon portrait cards restored:** Re-bundled `@NovoLokoLabs`'s real vehicle (600) and weapon (207) InfoCards (`menyooStuff\Cards\`) in every release build with `show_previews = true` by default, and permanently removed all 32 generic AI placeholder images and category fallback icons.
- **Cash cap false positive on late-game saves (`GH #112`, `#102`):** Raised the fallback threshold when checking if a save already exceeds vanilla cash caps so normal late-game saves (e.g. `$500K`) no longer trigger `Unlock Cash Caps` automatically, floored restored caps at your current balance when toggling OFF, and added master cap diagnostics to `menyoo_proxy.log` for BuckMe investigation.
- **Ignored By Everyone & Safe/Vault Prompts:** Stopped `Ignored By Everyone` from writing the world-interaction ignore flags and spamming wanted/aggro clears every tick (which hid Safe/Vault prompts until toggled off), and added reversible relationship-group pacification plus active-combat task clearing on nearby guards and police so they stop spotting and shooting you while leaving prompts intact.
- **Photo Mode, Engine Power, Fatigue, Favourites & Cutscene Height (`GH #115`, `#117`):** Photo Mode now zeroes vehicle velocity and freezes up to 24 nearby vehicles immediately on entry so colliding cars don't hang mid-air; `Engine Power Multiplier` now also responds to native throttle and Up Arrow for DualSense/SDL users; `Disable Hunger & Tiredness` now holds fatigue at fully rested (`0`) instead of half-tired (`50`); protagonist body profiles wait for cutscenes to finish before re-applying so Jason's height doesn't stick onto Lucia after scripted swaps; pinned `Favourites` now search inside the new Vehicle, Ped, Animal, Weapon, Wardrobe, and Landmark folders instead of showing "Option Unavailable"; and `Skin Changer` now displays a save-as-NPC warning banner.

### Online Co-Op Fixes
- **Reload, explosive-weapon & long-session crashes:** Fixed a crash caused by passing the remote ped pointer instead of the held weapon pointer into clip refill when a friend reloads in Co-Op (plus null ammo-array bounds checks), stopped projectile/explosive weapons (`Heavy`, `Launcher`, `Thrown`) from being sent through the hitscan bullet-spawn path (their impacts sync through the explosion path instead), validated active explosion timers and tag bounds (`0..=60`) before syncing, and combined this with the heap page-validity cache fix to address mid-session crashes.
- **Movement, aiming & shooting sync:** Stopped walk/run locomotion tasks from overwriting active aiming (`ACT_AIM`) and reduced `CTaskGun` re-dispatch churn so aiming stays visible; added rising-edge upward jump impulse and 3D airborne Z tracking so jumps show for other players; synced stealth/crouch flags with sender debounce and capped crouched walk blend to stop crouch jitter; widened sprint lead distance/timeouts and drift thresholds to stop sprinting peers from getting stuck in place; and armed remote peers with the incoming weapon before replaying bullets.
- **Vehicle color, radio lock & passenger/bike stability:** Synced both primary and secondary live shader RGB colors (with color flush) so custom and street cars match colors on other screens; added passenger knock-off protection while riding in a friend's vehicle and widened parked-vehicle re-adoption range (`48 m`) to reduce highway-speed vehicle pop-in/out and ejections; and latched the driver's radio station for passengers so passengers stay on the driver's music.
- **NPC & traffic sync:** Stopped Host world sync from sending ambient bus/car passengers as detached on-foot peds (fixing floating bus riders with no bus visible), synced live MetaPed NPC outfit hashes alongside faster Guest ambient NPC cleanup to reduce character/clothing mismatches, and added basic tire-burst, fire, and wrecked state flags for synced NPC vehicles. Please report back with details or logs if any of these still misbehave in live sessions.

---

## [4.1.2] - 2026-12-12

### Crashes & Compatibility
- **Multi-swapchain device removal (`GH #106`):** Tightened the DirectX 12 wrapped-swapchain fallback so Menyoo stops attaching to secondary or read-only swapchains on the same GPU device while the primary game swapchain is still actively presenting, and skips backbuffers without render-target write access before issuing barriers. This targets the `0x887A002B` (`ACCESS_DENIED`) device removals reported on multi-swapchain DirectX 12 runners and frame-generation layers — please report back with your `menyoo_proxy.log` if it still occurs on your setup.

### Gameplay & Menu Fixes
- **Native Ground Snow & Snow Physics:** Replaced the old weather-only snow toggle in `World -> Weather` with native ground snow coverage (`0%–100%`) plus snow tire physics and wheel snow spray, with clean dry-road restore on `Clear Ground Snow`. Note: the game's weather table has no falling snowflake particles, so this covers ground, roofs, cars, and driving physics without falling flakes.
- **Bodyguards (`GH #109`):** Fixed spawned bodyguards fleeing instead of fighting back when police or hostile NPCs attack you, stopped the friendly-fire guard from cancelling bodyguard combat while real enemies are nearby, and fixed a timing bug where newly spawned bodyguards failed to draw their weapon into hand after receiving it.
- **Saved Vehicle Window Tint:** Fixed `Window Tint Opacity (%)` and `Apex Parts -> Window Tint: Pure Black (100%)` not syncing the saved tint index, added live tint readback when saving a vehicle, and fixed saved tint levels reloading lighter than saved.
- **BuckMe Checking (`GH #102`):** Fixed `Add Cash` skipping Checking slots that report unlimited (`-1`) remaining capacity, and added per-slot headroom details to the `Repair Overflowed Cash Caps` log in `menyoo_proxy.log`. If ATM deposits or BuckMe still stay capped on your save, please share your updated `menyoo_proxy.log`.

---

## [4.1.1] - 2026-12-11

### Menu & Names
- Removed the bundled generic preview thumbnails and default floating stat-card popups, cutting the release download from ~82 MB to ~20 MB while keeping the live 3D vehicle ghost preview.
- Rebuilt Vehicle Spawner into clickable vehicle class folders (`Super`, `Sports`, `Sports Classics`, `Muscle`, `SUVs`, `Motorcycles`, `Emergency`, `Helicopters`, `Planes`, `Boats`, and more), plus clickable folders for Animals, Ped Changer (`Main & Story Characters` at the top), Weapons (moving animal attacks and vehicle turrets out of normal folders), Wardrobe slots, and categorized Teleport landmarks.
- Weather and Body Shape presets now live-apply immediately on Left/Right without separate "Apply" buttons, and `World -> Time` now includes 1-click `Morning`, `Noon`, `Sunset`, and `Midnight` presets.
- Added a subtle breadcrumb path under the header, context-aware `Adjust` / `Page` footer hints, and cleaned up hundreds of raw internal vehicle, ped, animal, weapon, and outfit names.
- Added `Lock Wanted Level`, `Lock Cash`, `Partner God Mode`, `Head + Hair Only` wear mode, Ped Outfit Variants (`0..31` plus custom hash, including the police outfit variants from `GH #97`), reversible `Pause All Cheats`, and moved `Register / Claim Current Car` up into Vehicle quick actions.

### Crashes, Compatibility & Installer
- Disabled legacy `winmm.dll` / DirectInput (`dinput.dll`) joystick polling by default to address Windows 11 startup (`0xC0000005`) and idle/AFK (`0xC0000374`) crashes while keeping full XInput, DualSense, DualShock 4, Switch, and HID controller support.
- **OptiScaler & Frame Generation (`GH #98`):** Stopped drawing the overlay a second time on frame-generation presenter threads, picked the correct command queue when the overlay attaches late, fixed a nested hook guard that could drop calls, and fixed a `ResizeBuffers` / swapchain-probe conflict with XeFG / FSR-FG. INI compatibility fallback flags were also added. Please report back with your `menyoo_proxy.log` if OptiScaler or Frame Generation still misbehaves on your setup.
- Improved `version.dll` coexistence, and `Install-Menyoo.cmd` now detects an existing `dxgi.dll` mod and offers a 1-click `version.dll` install across DirectX 12 runners (never manually rename `dxgi.dll` to a random name).

### Gameplay & UI Fixes
- **Closed-menu features (`GH #103`):** `startup_preset.ini` and the in-vehicle Speedometer HUD now start automatically without having to open `F7` first.
- **All-Weapons Drive-By & Hide Long Arms (`GH #81`):** Rifles and heavy weapons now aim and fire from inside vehicles without popping the character out of the seat, and hiding back weapons now also hides the diagonal woven strap.
- **Interiors & Safehouses (`GH #32`):** Unblocked on-foot C4 detonation and weapon switching inside clubs and safehouses.
- **Camera & Scopes:** Fixed third-person FOV breaking sniper/optic scopes, fixed ATM and barber camera conflicts, restored `R3` look-behind on foot and in vehicles, and added native First-Person FOV plus Vehicle-Only First-Person mode.
- **Vehicles (`GH #51`):** Fixed headlight brightness scaling capping out or slowing vehicles down, fixed brown rust overlays appearing on tactical emergency helicopters during wash/spawn, and fixed `Remove All Weapons` leaving items behind or crashing.
- **Saved Vehicles:** Saved Vehicles now keep custom liveries and wraps when reloaded, and `Max Upgrade` plus saved grip and fuel settings now stay on that vehicle instead of carrying over to other cars you enter later. The exact saved JSON folder path and any save errors are also written to `menyoo_proxy.log`.
- **Phone Banking (`GH #89`, `#92`, `#102`):** Fixed several issues in bank unlock flags, unlimited (`-1`) cap handling, and catalog-wide limits, and the bank repair now also cleans up leftover `$0` duplicate bank accounts (not just empty ones). A diagnostic summary is written to `menyoo_proxy.log` when running `Repair` or `Unlock Bank`. If an older save still shows `$0`, `Limit $0`, `Goal $0`, or `Max Balance Reached` after running Repair, please share your `menyoo_proxy.log` so we can trace the rest.
- **Phone Fitness App (`GH #83`):** Setting Strength, Cardio, and Focus levels now updates the phone Fitness app cards directly, and clearing workout cooldowns now removes active workout-window bars without triggering fitness decay.

### Online Co-Op Fixes
- **Vehicles (`GH #101`):** Fixed a bug that made roughly half of players' vehicles invisible or vanish right away for friends, and improved driver seating for cars and motorcycles.
- **Combat:** Improved gunfire, melee, and PvP hit sync with impact feedback; added melee, jump, and reload replay; stopped movement and aiming from fighting each other; and cleared companion, targeting, and damage blocks when Friendly Fire is ON.
- **World Sync:** Local duplicate traffic and pedestrians are now hidden while the host's world sync is active.
- **Direct LAN / VPN:** Invite files (`coop_invite.txt`) now always show the live bound UDP port, with better WireGuard and multi-VPN adapter listing.
- Fixed parked-car enter/exit flapping, cleared queued PvP hits when switching Friendly Fire OFF, fixed passenger radio sync, blocked local slow-mo during Co-Op, and restored the top session status bar. If you still run into sync or connection problems in your lobby, let us know with your setup details.

---

## [4.1.0] - 2026-12-11

### BuckMe & Cash Caps
- Fixed `Checking / Wallet` displaying `/ Unlim` even when **Unlock Cash Caps** was off (it now reads the real Checking cap instead of an unused HUD slot, `#92`).
- Fixed a bug where **Unlock Bank & Workshops** and **Repair Overflowed Cash Caps** could starve later cash slots and leave BuckMe Checking stuck at `$15K`/`$0` or Family Savings at `Goal $0K` (`#89`). Let us know if your save still shows a wrong limit after running **Repair Overflowed Cash Caps**.

### Online Co-Op
- Added synced gunfire damage, aiming/reloading/melee animations, and explosions.
- Added synced police sirens/lightbars, horn, headlights/highbeams, convertible roofs, burst tires, vehicle radio, and enter/exit vehicle animations.
- Host's active Story Mission objective now shows on Guest's minimap, with a **Teleport to Host's Objective** button in **Players & Teleport** during missions.
- Increased close-range LAN/direct update rate and added walk smoothing for on-foot peers, prioritized Story companions (like Cal) in world sync, and raised the **Synced Vehicles** and **Synced NPCs** sliders in **Session Options** up to `64` each.

### Vehicles & Wheel Paint
- Fixed **Wheel & Trim Accent** so it paints actual wheel rim layers on regular cars and locked-kit police cruisers (including N.O.O.S.E. Vapid Lowline steelies, `#51`).
- Saved vehicles now keep wheel paint, vehicle presets, color combos, police liveries, and custom engine audio (like 2-stroke bikes), and no longer save broken `255` kit/driving-style values.

### Crashes & Compatibility
- Fixed several causes of the `0xC0000374` heap crash when `controller_support = true` (wrong XInput ordinal signature, overlapped HID calls, and hooking dynamic `kernel32` file I/O on DirectX 12 runners, `#60`).
- Cleaned up `DllMain` startup and deferred hooking for `mods\` / `version.dll` installs (plus a `MENYOO_DX12_DISABLE_LATE_ATTACH=1` fallback).
- Adjusted the `version.dll` / `mods\` late-attach probe so it stops clashing with OptiScaler's `D3D12CreateDevice` hook.

### Trainer & Other Fixes
- **Hair Color:** Picking a hair color preset now updates hair live in-game and keeps the color across wardrobe changes.
- **Gym Cooldowns (`#90`):** Added **No Gym Workout Cooldown** (pinnable in `[Persistent]`) and **Clear All Workout Cooldowns** under **Player → Body & Stats**.
- **Shops & Safehouses (`#32`):** Added **Prevent Shop & Safehouse Lockdown** (pinnable) under **Weapons → Combat Mods**.
- **Remove All Weapons:** Now also clears purchased weapons across player and trunk inventories without touching your phone, fists, or tools.
- **Karma Lock:** Fixed Karma Lock jumping to *Irredeemable* on a fresh load.
- Updated all 8 language files for the new menu options.

---

## [4.0.1] — 2026-12-11 — Complete Phone Banking & Cash Caps Overhaul (`GH #89`/`#79`/`#82`/`#90`), Official EU Frankfurt Relay, Universal `version.dll` Proxy Coexistence, 5-Row `Online` Hub, Co-Op Seat/Radio Sync & Community Fixes

- **Complete Phone Banking & Cash Caps Overhaul (`GH #89`, `#79`, `#82`, `#90`):**
  - Fixed per-protagonist shared-inventory banking dedupe and container creation (parent-pointer grouping instead of destructive cross-protagonist skipping) so **both protagonists** cleanly receive independent Checking and Family Savings containers and Tier-1 caps — eliminating `$0 / Limit $0K / Goal $0K` and stuck `Limit $10K` / `Max Balance Reached` states!
  - Fixed live account cap readouts to query the active protagonist's primary inventory directly (combining Checking + Wallet slots and preserving `Unlimited` caps cleanly).
  - Added full patch, backup, and repair support for the engine's master capacity override table alongside the exact **24-leaf vanilla catalog** so `Repair Overflowed Cash Caps` heals poisoned saves back to exact vanilla chapter limits when `Unlock Cash Caps` is OFF (or the chosen custom cap `<= $25M` when ON).
  - **Zero Unsolicited Auto-Uncap (`GH #90`):** Adding or setting cash now strictly respects vanilla caps whenever **`Unlock Cash Caps (Spendable)`** is OFF (never mutating bank caps on clean vanilla saves or cash edits!), and **`Reset All to Vanilla`** / toggling **`Unlock Cash Caps`** OFF cleanly restores exact vanilla limits and persists `keep_custom_cash_caps = false`.
- **Official EU-Central (Frankfurt) Public Relay (`130.61.47.123:27019` + Alt STUN `:27020`):**
  - Deployed a second DDoS-hardened official public relay in EU-Central (Frankfurt) alongside US-West (`147.224.15.4:27019` + `:27020`); **`Auto`** now probes both US and EU relays in parallel to pick the lowest-ping region automatically with seamless cross-region Room Code joining!
- **Universal `version.dll` Proxy Coexistence Mode:**
  - Exported all 17 standard Windows `System32\version.dll` APIs from the same compiled Menyoo binary with automatic `mode=version-proxy` late-attach DXGI/D3D12 hooking — keeping **OptiScaler + Streamline Frame Generation**, **ReShade**, and **DLSS** mods completely untouched as `dxgi.dll`!
  - Upgraded `scripts/install.ps1` (`-ProxyName version`, interactive recommendation when third-party `dxgi.dll` is detected, `Find-InstalledMenyooDirs`, NTFS hot-swap `Update-Menyoo.cmd`, and binary-marker-verified `Uninstall-Menyoo.cmd` so non-Menyoo `version.dll` and coexisting `dxgi.dll` files are never touched).
- **Co-Op Polish, Ultra-Clean 5-Row `Online` Hub & `5,239 × 8 = 41,912` Language Parity:**
  - Streamlined the root `Online` menu to **5 clean rows** (`Host Session`, `Join by Code`, `Public & LAN Lobbies`, `Players & Teleport`, `Session Options`), retiring the redundant `Story Co-Op` toggle & submenu (everything syncs 1:1 automatically!).
  - Fixed `Session Status` total-player count (`HOST · 2/8`), fixed duplicate protagonist clone conga-line & invisible remote player bugs, added conflict-free passenger seat alignment around Story NPCs, and added live **vehicle radio station sync** (`EVT_VEH_RADIO` + C99 header parity), with all **8/8** language packs updated to **`5,239` keys × 8 = `41,912` entries** (`0` untranslated).
- **Community Bug Fixes (All Live 4K Verified):**
  - **Motorcycles in Manual Transmission:** Added native motorcycle first-forward-gear handling (`M1..M6`) with clean gear clamping and restoration on exit/toggle OFF.
  - **`GH #86` Custom 3rd-Person Camera Aim Support:** Custom 3rd-Person Camera now stays smoothly active during regular over-the-shoulder aiming while continuing to auto-pause smoothly on R3 weapon scopes, ATMs/scripted cameras, open phone, and cutscenes.
  - **`GH #32` C4 Detonation & Gas Can Pour/Ignite:** Added protected-zone spatial-volume bit bypass so C4 detonation and Gas Can pour/ignite work cleanly inside protected zones when **`Weapons Anywhere`** is enabled.
  - **`#ticket-0016` / `#ticket-0019` Head + Hair Closet, Barber & Item-Wheel Lock:** Expanded grooming lock across 16 head/face/hair categories (replace-mode head restoration + post-settle Saved Outfit face refresh) so closets, barber shops, and item-wheel gear never reset custom heads or hair.

---

## [4.0.0] — 2026-12-10 — Complete Multiplayer & 1:1 Story Co-Op Overhaul, Zero-Config Local Hosting, 6-Row Co-Op UI, Pre-Collision Custom 3P Camera (`GH #86`), Live Gym Phone App Sync (`GH #83`), NTFS Hot-Swap Updater (`GH #88`) & Wine/Proton/Overlay Hardening

- **Zero-Flicker Multiplayer Physics, Clone Ped Lockdown & Lock-Free HUD Overhaul:**
  - Upgraded remote vehicle sync to real wall-clock `dt_s`, atomic world-space PD angular-velocity tracking (`0.08 rad` deadband, eliminating 30 FPS / 120+ FPS matrix-pop flicker), separate reverse-gear vs. brake decoding, parked-vehicle settle guards, recycled-pointer cache eviction, and automatic **boat & guest-vehicle deduplication** (boarding a friend's craft binds to the live handle instead of spawning a duplicate!).
  - Upgraded world-sync NPCs/traffic to smooth dead-reckoning between 10 Hz packets with preserved slope pitch/roll, a `2.5 s` wall-clock TTL (stopping high-FPS cyclic despawn blinks), dead-corpse skip guards, and a single-pass `O(N)` vehicle cache.
  - Hardened remote on-foot peers with 34 verified ped config flags + per-tick ped reset flags (preventing local AI from steering/dodging/fighting remote players), interior-gated portal tracker refreshes, seated-ped position lock, and `>= 200 ms` `LEAD` retask debounce.
  - Replaced per-Present mutex `try_lock()` calls with a single **lock-free atomic HUD snapshot** rendering a crisp single-line top-center session pill (`HOST · K7M-9P2 · 3/8 · Direct 18ms`, `0` nametag/minimap/pill blinks, `0.00 ms` offline), paired with distance-tiered TX pacing (`40 / 30 / 15 / 4 Hz`).
- **1:1 Story Mode Co-Op Engine (`MYCP` v3 + C99 Header Parity):**
  - Added active mission-entity enumeration from the script handler entity pool (`WORLD_ENT_FLAG_MISSION` priority) so Host reliably syncs mission enemies and mission vehicles.
  - Added live **deuteragonist partner takeover** binding Guest #1 directly onto the live AI partner character outside cutscenes (zero duplicate partners!) while cleanly releasing control back during cutscenes.
  - Added pure-C++ **`fwAnimScene` native lockstep cutscene sync** so Clients automatically play the Host's active in-engine cutscene in sync.
- **1-Click Zero-Config Local Hosting & DDoS-Hardened Official Relay:**
  - Built a zero-Tokio pure-`std` 4-tier hosting waterfall combining the built-in Official Public Relay (`147.224.15.4:27019` + Alt STUN `:27020`), **UPnP IGD** (`800 ms`, auto-cleanup on exit), **NAT-PMP (RFC 6886)**, **RFC 5389 STUN**, **Global IPv6 Direct**, and **per-NIC `MYCB` v2 LAN/VPN/IPv6 multicast beacons** (advertising each adapter's own local IPv4 so Radmin/ZeroTier/Tailscale never hide home Wi-Fi lobbies, `#ticket-0017`).
  - Added automatic Windows Defender Firewall inbound rule **`Menyoo DX12 Co-Op UDP`** (`UDP 7788,27016-27020`, `Private` & `Domain` profiles) in `Online` and `Both` installs (strictly skipped in `Trainer` mode; graceful non-elevated no-op; removed cleanly on uninstall).
  - Hardened `menyoo-relay` with application-level DDoS & abuse guards: per-IP unauthenticated control/STUN/listing rate limit (`--max-unauth-pps-per-ip`, default `25` pps/IP) and per-IP active room cap (`--max-rooms-per-ip`, default `4`).
- **Ultra-Simple 6-Row `Online Co-Op` UI & `5,223 × 8 = 41,784` Language Parity:**
  - Collapsed 17 cluttered root rows into 6 clear rows (**`Host Session`**, **`Join by Code`** with instant clipboard auto-peek, unified **`Public & LAN Lobbies`**, **`Players & Teleport (N)`** with a compact per-player action drawer, single top-level **`Session Mode`** slider for `1:1 Shared World` / `Empty World` / `Story Co-Op`, and **`Session Options & Advanced >`**), removed all `[EXPERIMENTAL]` & socket jargon, and synced all **8/8** language packs (`en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `ru-RU`, `tr-TR`, `zh-CN`) to **`5,223` keys × 8 = `41,784` entries** (`0` untranslated, `0` layout overlaps).
- **Major Bug Fixes & Community Requests (All Live 4K Verified):**
  - **Live Gym / Workout Phone App Sync (`GH #83`):** Switched stat writes to synchronous engine writers + fitness Event `0x94` + synchronous stat queue drain for both protagonists and uncapped `PedAttribute::m_MaxRank` against the experience table — **Max All Gym Stats**, **Max All RPG Attributes**, and Gym sliders now update Phone Fitness & Menu Muscle/Cardio levels live!
  - **Custom 3rd-Person Camera Pre-Collision & `Persistent & Startup` (`GH #86`):** Added a native pre-collision orbit hook (eliminating indoor wall clipping automatically!), smooth `~0.25 s` auto-pause blending on R3 weapon scopes, aiming/lock-on reticle, ATMs/scripted cams, open phone & cutscenes, moved **`Third-Person FOV`** directly inside **`Custom 3rd-Person Camera`**, and added **`Settings -> Persistent & Startup`** (`[Persistent]` startup toggle pins!).
  - **Vehicle Spawner Internal Model Search (`GH #85`):** Search now matches both display names AND raw lowercase internal model names (e.g., typing `police` finds every police model).
  - **Friendly-Fire-Safe Bodyguards (`GH #87`):** Hardened bodyguard combat/config flags, relationship grouping, and a fast friendly-fire guard so recruited bodyguards stay loyal even if accidentally shot by the player.
  - **Club & Protected NPC Panic / Reactions (`GH #32`):** Cleared `SET_BLOCKING_OF_NON_TEMPORARY_EVENTS` (plus override and secondary global gates) on nearby NPCs (`<= 35 m`) while **Hurt Protected NPCs** is enabled, with clean restoration when toggled OFF.
  - **Manual Transmission `LB` / `L1` Gun-Draw Fix (`GH #77`):** Masks `LB` / `L1` from game-facing XInput, SDL, DualSense, and DualShock 4 reads while shifting inside a vehicle with the menu closed so downshifting never draws a weapon.
  - **Lifted Vehicle Waypoint Teleport Clearance (`GH #74`):** Raised vehicle ground-Z teleport clearance (`+1.35 m` with zeroed linear and angular velocity) so lifted pickups settle cleanly onto asphalt with zero ground clipping.
  - **Wine / Proton / CrossOver (`GH #76`) & DXGI Hook Recursion Hardening (`GH #70`):** Added automatic Wine detection (`wine=true` in `menyoo_proxy.log`), safe NT HID PDO fallbacks, `System32\dxgi.dll` self-handle guards, and hop-1 TLS mutual-recursion breakers across all 9 DXGI hooks (Steam Overlay & Frame-Generation safe).
  - **NTFS Hot-Swap Auto-Updater (`GH #88`) & AppData Runner Auto-Detect (`#ticket-0018`):** `Update-Menyoo.cmd` and `Install-Menyoo.cmd` now seamlessly hot-swap locked/in-use `dxgi.dll` binaries (`.old.<timestamp>` + friendly restart note, zero raw PowerShell stack traces), and auto-discover DirectX 12 runners under `%LOCALAPPDATA%` (including `%LOCALAPPDATA%\Programs\`) and `%APPDATA%`.

---

## [3.7.2] — 2026-12-10 — Official Public US Relay Server, `0xC0000374` Heap-Corruption & FSR3-FG Crash Fix, OptiScaler Co-Existence, `GH #84` Updater Fix, In-Car Waypoint Teleport, Phone Fitness Sync, Closet Hair Lock, Wardrobe Preview Cam & `GH #81` QoL Pack

- **Official Built-In Public Multiplayer Relay (`147.224.15.4:27019` + Alt STUN `:27020`) & Co-Op Overhaul:**
  - **Zero-Config Public Relay Live Out of the Box:** 1-click **`Host Room`**, **`Join by Code`**, **`Public Lobbies`**, and real Cone/Symmetric NAT detection now work immediately on **`Auto`** with zero port forwarding and zero external tunnel tools.
  - **Custom Relays & DNS Reliability:** Added automatic `:27019` defaulting for bare hostnames (e.g., `play.example.com`), dual-stack IPv4/IPv6 DNS family matching, actionable connection failure messages (`DNS lookup failed`, `UDP timed out`, `Room code not found`), and **Recent Custom Relays** (up to 5 saved endpoints with 1-click switching).
  - **Story Mission Co-Op Assist & Smoothness:** Prioritized armed, hostile, and mission NPCs (`<= 100 m`) during Host world sync with synced Client-to-Host NPC damage and weapon/HP/death mirroring (`MYCP` C99 header parity preserved), added automatic join-time distance coaching (`Peers Far Away` shortcut when `> 150 m` apart), and smoothed on-foot peer locomotion and heading blending.
  - **Native Static Linux Relay Binary:** Fixed Linux dual-stack same-port `IPV6_V6ONLY` binding and shipped a zero-dependency static-PIE `menyoo-relay-linux-x86_64` ELF binary auto-downloaded by `scripts/deploy-relay-ubuntu.sh` (zero Rust toolchain, zero Wine on Linux VPSes).
- **Critical Stability & Frame-Generation Heap-Corruption Fix (`0xC0000374`):**
  - Eliminated all 4 heap-corruption vectors under AMD/NVIDIA Frame Generation and long sessions: added zero-IRP NT kernel device verification before `HidD_GetAttributes` (preventing IOCTLs on unrelated non-HID handles during `ERROR_IO_PENDING`), fixed stale `fence_event` command-allocator resets after shader/streaming hitches, eliminated lock-gap idle GPU cache UAF races under multi-threaded Frame Generation, raised GPU surface retirement delay (`5 -> 16` frames) with deferred pipeline/scratch retirement, and preserved Win32 `GetLastError()` across all proxy hooks.
- **OptiScaler Side-by-Side Co-Existence (`dxgi.dll` + `OptiScaler.dll`):**
  - Added multi-proxy PE fingerprinting, crash-safe misnamed-OptiScaler detection, deadlock-free companion auto-loading of `OptiScaler.dll` / `OptiScaler.asi`, and downstream `dxgi-original.dll` / `plugins\dxgi.dll` support.
  - Upgraded `scripts/install.ps1` and `Uninstall-Menyoo.cmd` to auto-rename existing OptiScaler `dxgi.dll -> OptiScaler.dll` (and auto-heal legacy `dxgi_chain.dll` / `dxgi_optiscaler.dll` on update) with full restore on uninstall, plus documented all 3 verified OptiScaler coexistence modes.
- **`Update-Menyoo.cmd` Integrity Fix (`GH #84`):**
  - Restored pure-MIT `menyooStuff\names.json` inside the Release `.zip` so existing `v3.6.x`/`v3.7.0`/`v3.7.1` updaters upgrade cleanly with zero errors, and updated `v3.7.2+` integrity checks to validate `dxgi.dll` (`> 1 MB`) + `menyooStuff\languages\en-US.json` (treating loose `names.json` as optional).
- **Trainer & QoL Fixes (All Live 4K Verified):**
  - **In-Car Waypoint Teleport Fix (`#bugs`):** Fixed cross-map waypoint teleports ejecting or sky-dropping players seated in vehicles while preserving `#74` on-foot rooftop escape.
  - **Wardrobe Hair/Makeup Filter & Closet Grooming Lock (`#ticket-0016`):** Fixed `Hair Color`, `Makeup`, `Eye Color`, `Face Paint`, and `Tattoos` showing `0 Found` under `Female`/`Male` gender filters with live dynamic `(N)` slot counts, and added **`Lock Custom Hair in Closets`** + **`Snapshot Current Hair & Grooming`** so closets and outfit scripts never reset custom hair/grooming.
  - **Phone Fitness / Gym App Live Sync (`GH #83`):** Fixed **Max All Gym Stats** and **Body Sculpt** sliders to trigger native physique/workout stat observers so Phone Fitness levels update cleanly for both protagonists.
  - **Front-Facing Wardrobe & Model Preview Camera (`#suggestions`):** Added **`Front-Facing Preview Camera`** with `-180°..+180°` orbit slider that automatically restores gameplay camera on submenu exit or menu close.
  - **`GH #81` QoL Pack, `#51` Wheel Paint & `#32` Club NPC Reactions:** Added **`Strip NPCs Gender Filter`** (`All` / `Female` / `Male`), **`Disable Hunger & Tiredness`**, **`Hide Long Arms on Back`**, and **`All-Weapons Drive-By`**; preserved stock black wheel paint across Saved Vehicle save/respawn (`GH #51`); enabled nearby club NPC reaction flags while **`Hurt Protected NPCs`** is ON (`GH #32`); and synced all **8/8** language packs (`en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `ru-RU`, `tr-TR`, `zh-CN`) to **`4,999` keys × 8 = `39,992` entries** (`0` untranslated, `0` layout overlaps).

---

## [3.7.1] — Phone Bank Duplicate-Container Rescue (`#79`/`#82`), `#32` Club Lethal Player Gunfire, `#51` Police / Emergency Multi-Kit Saved Builds, Co-Op Anti-Flicker & Alt-Tab Public Lobby Keepalive, Controller Manual Shift (`Hold LB+RB`) & Native First-Person FOV (`#77`)

- **Phone Bank Unlock Fix & 1-Click Broken-Save Rescue (`#79`, `#82`, `#ticket-0008`):**
  - Fixed **Unlock Bank & Workshops** creating empty duplicate Checking and Savings containers across shared persistent inventories (which caused phone banking to show `$0 / Limit $0K / Goal $0K / Max Balance Reached`).
  - Upgraded both **Unlock Bank & Workshops** and **Repair Overflowed Cash Caps** with automatic duplicate-container deduplication and native Tier-1 Checking & Savings slot restoration whenever capacity is `$0` (1-click rescue for already-broken saves).
- **`#32` Club / Protected-Zone Bullet & Player-Attacker Kill Fix (`#ticket-0013`):**
  - Added 7 active-only reversible detours bypassing club bullet-drop zones, non-lethal injury and health floors, and the player-attacker combat gate while **Hurt Protected NPCs** is enabled — allowing player gunfire to eliminate club NPCs cleanly (`150 -> 0`) and restoring 100% vanilla behavior immediately when toggled OFF.
- **`#51` Saved Police / Emergency Multi-Kit Vehicle Builds + Legacy Corrupt JSON Guard:**
  - Added full model-owned multi-kit and preset resolution (raising the engine item-collection limit from `2,048` to `32,768`) so saved police and tactical emergency builds restore 100% intact with roof lightbars, bullbars, visor lights, spotlights, and liveries while continuing to reject foreign-vehicle mods from legacy corrupted saves.
- **Online Co-Op Anti-Flicker Overhaul, Host-Authoritative World Policy & Alt-Tab Public Lobby Keepalive:**
  - Eliminated remote-vehicle driving flicker and parked micro-jitter via truncation-matched negative-coordinate sector packing, exact vehicle visibility bit checks, post-matrix physics sync commits, extended smooth-lerp matrix cooldown (`0..6 m`), a stationary parked-vehicle hysteresis deadzone, and a `180 ms` driver-exit grace window.
  - Added **Host-Authoritative Room World Policy**: the Host's **`Sync World`** and **`Empty World`** toggles automatically propagate to all connected clients (displaying clear `Host: On` / `Host: Off` badges and restoring each client's local preferences on disconnect), paired with adaptive right-side status pill sizing (`0` awkward `...` truncation).
  - Added a zero-CPU background UDP relay keepalive thread so solo and active Hosted Public Lobbies stay listed and connected even while Alt-Tabbed or paused in the Pause Map.
- **Controller Manual Shift (`Hold LB+RB 1s`), Native First-Person FOV & Gamepad FP Toggle (`#77`, `#81`):**
  - Added **`Controller Hold LB+RB Toggle`** under **`Vehicle -> Driving Aids`** with a minimal bottom-center hold progress bar (`LB+RB` / `L1+R1`, `0.00 ms` idle tax) switching seamlessly between **`MANUAL SHIFT [LB/RB]`** (`LB` downshift / `RB` upshift) and **`AUTO / WEAPONS`**.
  - Added a dedicated **`Native First-Person FOV`** slider (`Default` / `45°..115°`, auto-suspending during cutscenes and open phone use) and **`Gamepad First-Person Toggle`** (`D-Pad Down + RS`).
- **`Ignored by Everyone` Fix, `StartupPreset` Persistence, `F7` Rebind Tip & `4,937 × 8` Localization Parity:**
  - Rebuilt **`Ignored by Everyone`** using the native player-ignore pool entry plus nearby NPC AI flags (removing the flag that hid safe and world interaction prompts) with clean OFF restoration.
  - Persisted **Multi-Dismemberment**, dismemberment filter mode, corpse carry, **No Recoil / Perfect Accuracy**, **Weapons Anywhere**, and **Hurt Protected NPCs** inside `StartupPreset`.
  - Added the universal `F7` open-key rebind tip (`open_key = F8` or controller `RB + D-Pad Down -> Settings -> Menu Open Key`) to `Install-Menyoo.cmd` and `docs/TROUBLESHOOTING.md`, and synced all **8/8** language packs (`en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `ru-RU`, `tr-TR`, `zh-CN`) to **`4,937` keys × 8 = `39,496` entries** (100% parity).

---

## [3.7.0] — Full 12-Module Mega Polish: Cash Cap Overflow Rescue, `#74` On-Foot Waypoint Teleport Fix, `#51` Saved Vehicles Isolation & Motorcycle Swatches, `#32` Throwable Detonate & Protected NPCs, `#75` NPC Face/Eye Preservation, `#49` Vignette & Lens Flare, `#73` Custom 3rd-Person Camera, Co-Op Anti-Flicker & DualSense Bluetooth Fix

- **Cash Cap Overflow Fix & Save Rescue (`#ticket-0008`, `#ticket-0011`):**
  - Lowered **Unlock Cash Caps** to a safe **`$25,000,000` per leaf** (up to `$200M` Checking / `$125M` Savings while staying strictly under signed 32-bit overflow across all 21 cash leaves) and rebuilt **`Repair Overflowed Cash Caps`** across all 6 persistent Story inventories with full phone banking UI sync.
- **On-Foot Waypoint Teleport Rooftop & Sky-Drop Fix (Issue `#74`):**
  - Upgraded on-foot waypoint teleports with minimum-heightmap ground resolution, concentric open-street fallback, live 3D raycast rooftop escape (nudging cleanly off rooftops onto dry street ground), and a physics-freeze + anti-ragdoll settle shield (`0` fall damage).
- **Saved Vehicles Isolation & Motorcycle Headlight / Fork Material Swatches (Issue `#51`):**
  - Scoped live customization mod tracking strictly per vehicle pointer and model hash (eliminating cross-vehicle mod contamination), validated Stage 1/2/3 replay against each vehicle's live mod kit (so even legacy corrupted vehicle JSONs spawn 100% solid intact chassis), and ordered kit -> primary part -> overlay swatch replay cleanly so custom motorcycle headlights and forks restore identically.
- **`#32` Safehouse / Interior Weapons, Throwable Detonate, Hurt Protected NPCs & Animal-Swap Crash Fix:**
  - Expanded blocked-combat action bypass from `10 -> 20` actions (including throwable detonate for sticky explosives) alongside clean firing-block hooks, upgraded **`Hurt Protected NPCs`** to clear invincibility, health thresholds, and damage flags, and added a null health-component guard preventing crashes when swapping to animals while **Hurt Protected NPCs** is enabled.
- **Custom NPC Face & Eye Preservation Across Saved Outfits (Issue `#75`):**
  - Fixed a `v3.5.0+` regression where applying saved outfits or body presets onto custom/swapped NPCs shifted eye color and facial features — preserving the swapped NPC's exact face, eyes, and original outfit tags across consecutive swaps while keeping protagonist neck-seam protection intact.
- **Native `Infinite Nitro` Tank Refill & `Karma Lock` Both-Protagonists Fix:**
  - Added continuous native nitrous tank refill while **Infinite Nitro** is enabled (completely independent of Horn Boost), and fixed **Karma Lock** to pin both protagonists cleanly against drift using safe native lock mode `0`.
- **Visual Filters (`#49`), Non-Repeating Auto Weather Cycle (`#59`) & Custom 3rd-Person Camera (`#73`):**
  - **Real `Disable Vignette` & `Disable Lens Flare` (`#49`):** Added dual-bank Gameplay + TimeCycle vignette suppression (preserving Bloom cleanly) plus a reversible 12-ray sun starburst **`Disable Lens Flare`** toggle.
  - **Auto Weather Cycle (`#59`):** Replaced repetitive random weather picks with a non-repeating Fisher-Yates shuffle-bag across 15 playable ambient weathers.
  - **Custom 3rd-Person Camera (`#73`):** Added **`Left/Right`**, **`In/Out`**, and **`Up/Down`** sliders + **`Reset`** (persisted to `menyooConfig.ini`) that automatically suspend both Custom 3rd-Person Camera and Custom FOV during cutscenes and open smartphone use.
- **Online Co-Op Mega Overhaul:**
  - Eliminated remote-player vehicle TAA flickering and jitter via a framerate-invariant monotonic jitter buffer, 6.0 m peer exclusion during proximity world sync, and a velocity-gated pose snap.
  - Fixed Direct P2P/LAN **Custom Lobby Name** preservation, added OS adapter-aware IPv4 auto-selection (prioritizing Radmin/Tailscale/physical LAN over virtual/WARP adapters), stale-relay auto-recovery, and 1-paste `hostname:port CODE` DNS quick-join.
  - Fixed friends cloning the local player's model (45-tick stream grace), enabled live clothing-only sync on already-spawned peers, and added a 400 ms passenger bump grace with anti-knockoff seatbelt protection.
- **DualSense / DS4 Bluetooth, Controller Search Cancel, DX12 GPU/VRAM Fixes & 126-Submenu UI Sweep:**
  - Fixed Windows file-type filtering that rejected DualSense / DualSense Edge / DS4 Bluetooth HID handles (restoring full wireless navigation and Right-Stick input), wired controller **`B` / `Circle`** and **`Back` / `View`** to cancel Search and text prompts cleanly, and hardened all 9 SDL/HID input hooks.
  - Fixed 5 DX12 GPU/VRAM edge cases (`+inf` scRGB firefly clamp, resize VRAM leak, uninitialized surface flash, MSAA backbuffer guard, and idle 4K Post-FX resource reclaim).
  - Fixed Unicode localized Global Search (`ru-RU` / `zh-CN`), empty `"0 / 0"` list footers, crisp 75%-scale 3-line description text, added **`Join Fluxer`** under **`Settings -> About`**, and swept all **8/8** language packs (`en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `ru-RU`, `tr-TR`, `zh-CN`) to **`4,911` keys × 8 = `39,288` entries** (`0` text overlaps, `0` clipping).

---

## [3.6.1] — `#32` Safehouse Live Gunfire, Combat Focus & Max Attributes Fix, Authentic Protagonist Restore & Ped-Swap Weapons, `Never Wanted` Fix, Top `Search` + `Favourites`, Plugin SDK v5 (`#72`), Auto-Local-Relay Co-Op Door Sync & `Update-Menyoo.cmd` Fix

- **Combat Focus & Max Attributes Fix (`@zenochy`):**
  - Fixed `MaxAllRpgAttributes` and `AdjustRpgAttrRank` scaling RPG attributes cleanly across each stat's true native range (`Lv. 10 -> 100` instead of capping Combat Focus down to `10` and locking out Focus), auto-healing affected saves on re-run, and added a dedicated **`Repair Combat Focus`** action in **`Player -> Body & Stats`**.
- **Ped Swap Weapons, Authentic Protagonist Restore & Targeting Crash Fix (`#ticket-0001`, `@goodsmarts`):**
  - Swapped NPCs now retain your persistent story weapon inventory and receive a valid Player Weapon Wheel handler so carried weapons remain intact and weapon menu options work cleanly after ped swaps.
  - **`Restore Original Character`** now stashes and restores the authentic original protagonist entity (keeping exact entity identity, inventory, and vanilla character switching intact) instead of destroying it, and adds null-ped targeting guards preventing crashes when swapping models while aiming (`LT`) or near interaction prompts.
- **`#32` Safehouse / Neighborhood Live Gunfire (`@hamburgercowgoldfish`):**
  - **`Weapons Anywhere`** now bypasses all three spatial and no-fire restriction layers on protagonist safehouse porches and protected interiors — eliminating the neighborhood popup, auto-holster, and circle-slash reticle so weapons equip and fire live rounds cleanly (restoring native zones when toggled OFF).
- **`Never Wanted` Enforcement Fix:**
  - Enforces native `max_wanted_level = 0` and clears pending stars and heat every 4 ticks while ON so police never agitate or raise 1 star, restoring the native cap cleanly when toggled OFF.
- **Top `Search [Ctrl+F]` & `Favourites` Main Menu, `Remember Last Page` (`#62`) & `4,825 × 8` Localization Parity:**
  - Added 1-click **`Search`** (magnifying-glass icon + `[Ctrl+F]` badge) and **`Favourites`** at the top of the Main Menu (`12` rows Both / `11` rows Trainer-Only / `2` rows Online-Only).
  - Renamed and surfaced **`Remember Last Page`** in **`Settings -> Preferences`** and **`Settings -> Appearance`**, and synced all **8/8** language packs (`en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `ru-RU`, `tr-TR`, `zh-CN`) to **`4,825` keys × 8 = `38,600` entries** (100% parity).
- **Plugin SDK v5 (`#72`, `@sipes1587`):**
  - Added 100% backward-compatible **`MENYOO_PLUGIN_API_VERSION = 5`** (with automatic `v5 -> v1` negotiation so existing v4 DLLs like `Chaos & Fun Pack` load with zero recompilation): exposes `get_trainer_feature` (`109` live features), lossless 64-bit `invoke_trainer_action_u64` (`42` actions including `change_player_model` and `restore_original_character` with typed `STATUS_*` codes), `list_trainer_capabilities` UTF-8 JSON discovery, strict zero-cheats `Online Only` gating, and [`docs/PLUGIN_SDK.md`](docs/PLUGIN_SDK.md).
- **1-Click `Create Room` Auto-Local-Relay & Co-Op Visibility / Door Sync (`@Ghost-PR`, `@alexrainbowcookies`):**
  - Clicking **Host Room** on default settings now automatically starts the built-in local relay and copies your shareable `<IP>:27019 <CODE>` (eliminating `127.0.0.1` loopback timeouts), replaces cryptic loopback timeouts with actionable guidance, adds guaranteed-visible fallback model streaming and stale entity handle auto-recovery, and adds backward-compatible vehicle door/hood/trunk open-state sync (`v3.6.0 <-> v3.6.1` wire-safe, preserved on parked peer cars).
- **`Claim / Make Vehicle Personal` (`#63`), Seatless Trailer Spawn Guard & `Update-Menyoo.cmd` Self-Overwrite Fix:**
  - Added native entity-ownership registration to **Claim / Make Vehicle Personal**, prevented **Spawn Inside Vehicle** from trapping players inside seatless freight trailers, and wrapped **`Update-Menyoo.cmd`** / **`Install-Menyoo.cmd`** in a single RAM-parsed block so self-updating never triggers mid-file batch seek errors (`'s' is not recognized`).

---

## [3.6.0] — Critical `Restore Original Character` Fix, 1:1 Natural Car Boarding & Radmin Direct LAN Stability, Real Glossy Window Tint & Lowered Stance, Native Russian (`#67`) & `4,815 × 8` Localization Sweep, `keybinds.ini` Macro-Pad Hotkeys (`#68`), Police Sirens & NoClip Right-Stick

- **Critical `Restore Original Character` Fix (`#ticket-0001`, `#ticket-0007`):**
  - Fixed a local-player activation regression after **Restore Original Character** so walking, smartphone access, weapon wheel selection, and vanilla character switching all work natively again.
- **1:1 Natural Online Co-Op & Direct LAN / Radmin VPN Stability:**
  - **Natural Passenger Boarding (Zero Menu Toggles):** Removed the manual `"Board Friend's Car"` menu toggle — walk up to any friend's car and press your normal enter-vehicle button (**`F`** / **`Y`** / **`Triangle`**) to hop into an open passenger seat (zero frozen-outside state, zero duplicate car inside the driver), and press again to step out cleanly.
  - **Parked Car Persistence & Roof Vaulting:** Friend vehicles now remain parked in-world when friends exit on foot, and stopped peer vehicles allow climbing and vaulting onto roofs without physics resets.
  - **Direct LAN / Radmin VPN Custom-Port Fix:** Fixed 7 kick-on-join root causes (20 s steady / 30 s join streaming grace, source-verified control packets, NAT/VPN UDP source-port rebind, independent IPv4/IPv6 socket drain, and virtual-LAN VPN punch targeting) plus duplicate-vehicle launch protection on world sync.
  - Surfaced **`Display Name`** directly on the top-level **`Online`** menu right below **`Region`**.
- **Real Glossy Retail Window Tint & Lowered Vehicle Stance:**
  - **Glossy Window Tint:** Uses the native retail optical-absorption tint ladder to render glossy pitch-black Limo tint (and smoke steps) with realistic reflections and clean clear-glass restore, surviving stance resets with zero engine damage.
  - **Lowered Vehicle Stance:** Added real visual chassis lowering (`~13–14 cm` slammed, strictly upright with zero damage) plus exact `0.0 mm` factory Stock Reset.
- **Wardrobe Skin Seam Fix, Companion Body Sliders & Embedded Catalog (`43,752` Entries):**
  - Fixed saved NPC outfits keeping the protagonist's body skin texture (eliminating neck seams head-to-toe), preserved companion protagonist body sliders across character switches, and added **Apex & Chase** fursuit pieces (`43,752` embedded catalog entries, `10,264` wardrobe items).
- **Native Russian Language Pack (`#67`) & Full 8-Language Completeness (`4,815 × 8 = 38,520`):**
  - Added full idiomatic **Russian (`Русский (RU)`)** localization (`config/languages/ru-RU.json`) with automatic Cyrillic glyph fallback (even with Latin-only custom fonts).
  - Completed a full 8-language sweep across `en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `ru-RU`, `tr-TR`, and `zh-CN` (**`4,815` keys × 8 = `38,520` entries** — 100% translated menus, 3-line description bar, status badges, and toasts).
- **Optional `menyooStuff/keybinds.ini` Macro-Pad Hotkeys (`#68`):**
  - Added optional `menyooStuff\keybinds.ini` (starter template bundled at `menyooStuff\keybinds.example.ini`, never overwrites user `keybinds.ini`): bind **`F1..F24`** (Stream Deck & programmable macro pads), **`CTRL+`/`ALT+`/`SHIFT+`**, and **`NUMPAD`** keys to 12 built-in quick actions or any `.ms` script (`script:<name.ms>`), hot-reloaded on **`Ctrl + F7`**, `0.00 ms` idle cost when absent, and disabled automatically in zero-cheats **Online** mode.
- **Gameplay & Quality-of-Life Fixes (`#49`, `#71`):**
  - Added working **Emergency Lights & Siren** toggle (`Vehicle -> Lights & Fuel`), universal **`Disable Vignette`** hook (`#49`), distinct **Automatic 30 s Weather Cycle** (`#71`), and **NoClip Flight controller Right-Stick camera rotation**.

---

## [3.5.0] — Human-Curated Classic Menu De-Bloat, Optional MIT Chaos & Fun Pack Addon, Modular 3-Mode Split (`Trainer` / `Online` / `Both`), Multi-Region STUN/NAT Co-Op & 1:1 Shared World, Embedded Catalog, `#70` / `winmm.dll` Startup Hardening, `#57` Ultrawide Fix, `#51` Garage Paint & Nitrous Saves & `#47` Favourites Polish

- **Human-First Menu De-Bloat, Punchy Classic Naming, Embedded Catalog & 3-Line Description Box:**
  - Pruned redundant filler rows and reorganized the menu into a crisp, human-curated **11-row Main Menu** with punchy 1–3 word labels (**`Player`**, **`Vehicle`**, **`Weapons`**, **`Teleport`**, **`World`**, **`Spooner`**, **`Online`**, **`Camera`**, **`Favourites`**, **`Plugins`**, **`Settings`**), fresh-install `show_description_bar = true` with clean **3-line word-wrapped** descriptions (including CJK/long-path wrapping, `@goodsmarts`, `@UnknownSafe`), lossless automatic migration of pre-`v3.5.0` `MenuFavourites.tsv` pins, and opt-in **`developer_mode = false`** under `[general]` in `menyooConfig.ini` so Developer / Memory / Diagnostics tools stay hidden from normal gameplay.
  - Embedded a zlib-compressed **`43,747`-entry** `names.json` fallback directly inside Trainer and Both `dxgi.dll` builds so catalog names never go missing even on single-DLL installs (`names_src=<embedded>`).
  - Split the menu architecture into clean per-category submodules (`src/menu/{mod,main,player,vehicle,weapons,teleport,world,spooner,camera,coop,settings}.rs`) ready for community contributions, with all Co-Op UI cleanly gated inside `coop.rs` and all **7** language packs (`en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `tr-TR`, `zh-CN`) synced to **4,343 / 4,343** keys (100% parity).
- **Official Optional MIT `Chaos & Fun Pack` Addon (`addons\menyoo_chaos_pack.dll`, OFF by Default) & Plugin SDK v4:**
  - Moved novelty chaos/gimmick toys (`Super Jump`, `Breathe Fire`, `Animal Ride`, `Telekinesis`, `Gravity Gun`, `Portal Gun`, `Vehicle Launch Gun`, `Rope Tether`, `Triggerbot`, `Horn Boost`, `Car Fly`, `World Chaos`, `Riot Mode`, `Rainbomizer`) out of the clean Core Trainer into a standalone MIT Plugin SDK v4 addon (`crates/menyoo-chaos-pack`), keeping fresh installs 100% clutter-free while remaining 1 click away via `Install-Menyoo.cmd` (`-WithChaosPack` or interactive `[y/N]` prompt, default **N**).
  - Extended `crates/menyoo-plugin-sdk` cleanly to **ABI v4** (100% backward-compatible with v1–v3 plugins) with feature/action dispatch callbacks.
- **Modular 3-Mode Architecture & Universal DirectX 12 Installer (`Trainer` | `Online Co-Op` | `Both`):**
  - Added three clean Cargo build profiles and 3-mode installer support in `Install-Menyoo.cmd` / `scripts/install.ps1` / `scripts/package-release.ps1`:
    - **`[1] Menyoo DX12 Trainer`** — Solo mod menu (`10` clean rows, zero Co-Op UI, zero Co-Op strings, zero network sockets).
    - **`[2] Menyoo Online Co-Op`** — Pure zero-cheats 1:1 Shared World multiplayer build (`Online` + `Settings` only).
    - **`[3] Both`** — Full Menyoo DX12 Trainer + Menyoo Online Co-Op combined.
  - Added `menyooStuff\install_mode.txt` persistence so **`Update-Menyoo.cmd`** automatically preserves your chosen mode (plus optional Chaos Pack if opted in, and 100% of user configs, saves, outfits, loadouts, scripts, plugins, custom languages, and chained DLLs) across updates.
- **Startup Compatibility Hardening (`winmm.dll` Fix & GitHub `#70` Overlay/Mod Coexistence):**
  - Removed static `WINMM.dll` import across all release binaries (resolved dynamically from `System32`), eliminating `waveOutReset` entry-point startup crashes alongside third-party `winmm.dll` mods and ASI loaders (`Rentz711`).
  - Fixed `0xC00000FD` stack-overflow crashes when running alongside Steam Overlay (`gameoverlayrenderer64.dll`) and frame-gen/unlocker DLLs (Issue `#70`, `#ticket-0005`) in both primary `dxgi.dll` and `mods\` modes via strict SDL/HID-only IAT allowlisting plus per-entrypoint TLS re-entrancy and depth guards on `CreateDXGIFactory*` and DXGI COM vtable hooks (`@ethan-manny`).
- **Menyoo Online: 1:1 Shared World ON by Default, Multi-Region STUN/NAT, Custom Lobby Names, VPN Auto-Detection & Cross-Play Ecosystem:**
  - **1:1 Automatic Shared World ON by Default:** Creating or joining a lobby automatically enables shared traffic, nearby pedestrians, time of day, and weather — while strictly keeping every player's **Wanted Level / Police Stars, Cash, Loadout, Health/Armor, and Personal Vehicles** independent in Free-Roam (Story Wanted sync moved to opt-in `coop_story_sync_wanted = false`).
  - **Built-In Multi-Region Relays, Custom Lobby Names & Virtual-LAN VPN Fixes:** Added `Auto (Best Ping)`, `US-East`, `EU-Central`, `SA`, `AP-East`, `Custom`, and `Local LAN` region routing (`coop_relay_region` persisted in `menyooConfig.ini`), parallel `<= 400 ms` `STUN_PROBE` auto-ping, dual-server NAT classification (`Open / Cone / Sequential / Symmetric`), cross-region transparent 6-char room-code auto-lookup, simultaneous 3-path hole-punching (`LAN -> Cone -> bounded Sequential`), seamless `< 2.5 s` zero-drop relay failover, live custom lobby name sync (on join and rename), and automatic IPv4 virtual-NIC detection + dual-stack UDP fixes for Radmin VPN, Tailscale, and ZeroTier.
  - **Self-Hosting & Cross-Play Ecosystem:** Added `--region` and `--stun-port` CLI flags to `menyoo-relay`, shipped a hardened 1-command Ubuntu 24.04 systemd + UFW deployer (`scripts/deploy-relay-ubuntu.sh` + [`docs/RELAY_HOSTING.md`](docs/RELAY_HOSTING.md)), and published the standalone MIT C99 wire header (`crates/menyoo-mp-proto/include/menyoo_mp_proto.h` + [`docs/MP_WIRE_PROTOCOL.md`](docs/MP_WIRE_PROTOCOL.md)) for Windows PC, Linux/Proton, and PlayStation 5 (`FreeBSD/Prospero`) cross-play parity.
- **Ultrawide `32:9` / `21:9` `Full Screen Edge` Zero-Stretch Fix (Issue `#57`) & `#47` Controller Favourites Polish:**
  - Fixed horizontal stretching in `Full Screen Edge` mode on `5120×1440` (`32:9`), `3440×1440` (`21:9`), and `7680×2160` displays by expanding the overlay canvas width natively at exact 1:1 aspect ratio (capped within the 4K VRAM ceiling) with deferred GPU surface teardown for crash-free live toggling between `16:9 Safe Edge` and `Full Screen Edge` and exact 1:1 mouse hit-testing (`@UnknownSafe`).
  - Fixed DualSense `R1` hold-repeat, upgraded `L1`/`R1` 10-item jump in **Favourites** (`#47`), and kept Favourites clean and pins-only.
- **Core Stability, `#51` Garage Paint & Nitrous Saves, Workshop Unlocks & Vehicle Safety (`@GDim01`, `qyzdo`, `@dom1n1ck`, `@mystifiedsky`, `@saayk0`):**
  - **Saved Vehicles Garage Paint & 3-Hash Garage Nitrous Preservation (Issue `#51`):** Preserved garage-applied body paint (preventing default placeholder RGB overrides) and all 3 garage-installed Nitrous upgrade variants when saving and respawning custom vehicles (`@GDim01`).
  - **Post-Restore & Early-Chapter Skin-Swap Crash Guards:** Added null-dereference safety guards preventing post-restore teleport/spawn and early-chapter character-swap crashes, plus persistent Story inventory rebinding across swaps (`@saayk0`).
  - **Workshop Unlocks (`qyzdo`), Upright Stance Safety (`@dom1n1ck`) & Stale Waypoint Pin Fix (`@mystifiedsky`):** Added fast 1-click unlock of all 9 vehicle customization workshops (`0.09 ms`, zero deadlock), fixed Vehicle Stance so toggling ON/OFF keeps vehicles strictly upright with clean stock reset (`zero` car-flip or stuck gravity), and tightened native map waypoint reads to avoid stale previous-pin coordinates.

---

## [3.4.5] — `43,747`-Entry MIT Catalog, 1-Click Auto-Updater, Auto-Drive, Manual Transmission, Co-Op HD LOD0 Vehicles, Heavy Rain, `#49` Vignette, `#65`/`#66` Fixes & Input Isolation

- **MIT Hash-DB Catalog Super-Enrichment (`43,747` Entries) & Ped Naming Polish (`@goodsmarts`):**
  - Expanded the bundled cleanroom catalog (`names.json`) strictly from pure MIT hash tables (preserving all existing curated labels with zero overwrites) to **`43,747`** total named entries: **`27,400`** vehicle mods & live customization hashes, **`10,259`** wardrobe items, **`2,714`** characters/peds (restoring searchable **`Alien — UFO Abduction (M)`** and auto-relabeling stale generic `"Loaded NPC"` / `"Wildlife"` entries with real names), and **`379`** curated stats.
  - Wired custom mod-slot label lookups and token humanization directly into the Vehicle Customs resolver so mod-shop categories and parts display readable names instead of raw hashes.
- **1-Click Built-In Auto-Updater (`Update-Menyoo.cmd`, `@wolfcloaked`):**
  - Added standalone **`Update-Menyoo.cmd`** (installed inside your DirectX 12 runner folder alongside `Uninstall-Menyoo.cmd`) and **`[U] Check & Update to Latest Release`** inside `Install-Menyoo.cmd` (`scripts/install.ps1 -Update` / `-ForceUpdate`).
  - Checks official GitHub Releases over TLS 1.2, strictly validates official release download URLs and extracted package integrity, tracks installed versions via `menyooStuff\version.txt`, and updates both extracted Release folders and installed runner folders while preserving **100%** of user data (`menyooConfig.ini`, `Vehicles/`, `SavedVehicles/`, `Outfits/`, `Loadouts/`, `Spooner/`, `Maps/`, `plugins/`, `scripts/`, custom language edits with `.backup/` safety, and chained `dxgi_chain.dll` / `dxgi.dll.bak`).
- **Multiplayer Co-Op 4K HD LOD0 Vehicles, Visibility, Streaming Deadlock Fix & 60 Hz Nametags (`@usernameuserusernameuser`, `@juantavious1`, `@wsilentedits`):**
  - Enforced full high-detail LOD0 model rendering and entity visibility on remote peer vehicles, resolved cold-model streaming deadlocks when peers arrive in newly loaded cars, grounded non-vehicle ped height, and upgraded floating nametags to right-handed camera projection anchored live at 60 Hz directly above remote vehicles and players.
- **Auto-Drive to Waypoint, Cruise Mode & Native Manual Transmission (`Fluxer FS95`, `@nicolau_we`):**
  - Fixed **Auto-Drive to Waypoint** and **Cruise Mode** task dispatch and live native map waypoint resolution, added an **Auto-Pilot Status** indicator with clear arrival / no-waypoint / no-vehicle toasts, and added automatic disengagement on arrival (`<= 14 m`) or vehicle exit.
  - Added **Manual Transmission** under **Vehicle Options** using native gearbox min/max gear clamping (zero auto-shift fighting) with live **Current Gear** + RPM readout, closed-menu hotkeys (**`]`** / **`PageUp`** = Shift Up, **`[`** / **`PageDown`** = Shift Down), a compact Speedometer gear pill (`G1..G8`/`R` Auto, accented `M1..M8`/`MR` Manual), single-gear vehicle filtering, and guaranteed automatic restoration on toggle OFF, vehicle exit, swap, or reset.
- **Heavy Rain Raindrops, `#49` Vignette Shader Hook & `#66` Ground-Snapping Teleports (`@playful_dove_24722`, `@thecharted135-sketch`, `@Deadlineem`):**
  - Fixed **Heavy Rain / Rain / Hurricane** weather overrides so real visible raindrops pour down outdoors, and switching back to **Clear / Sunny** or Reset cleanly stops precipitation.
  - Upgraded **Disable Vignette (`#49`)** with an active-only shader upload hook that clears all vignette intensity parameters cleanly at render upload time (zero overhead when disabled).
  - Upgraded on-foot and in-vehicle teleportation (`#66`) with native ground-placement snapping on arrival (preventing sky-falls and under-map drops) and fixed coastal boardwalk teleport coordinates onto dry ground.
- **Vehicle Fixes: `#65` Cosmetic Auto-Repair, Infinite Nitro Non-Creep + High-Speed Boost, Window Tint Safety & `#63` Ownership (`@willbasic`, `@debug3365`, `@dom1n1ck`, `@ZeffNguyen`, `@monkislink`):**
  - Extended **Vehicle Auto-Repair** and **Vehicle God Mode (`#65`)** to detect and fix cosmetic broken fragments (mirrors, side skirts, bumpers, windows, headlight lenses), detached physics fragments, and mesh deformation while preserving `#64` garage-door cooldown hygiene.
  - Gated **Infinite Nitro** strictly on throttle + horn without aim (eliminating parked horn/interact or lock-on creep) and fixed live vehicle velocity readout so nitro boosts accelerate smoothly to high speed.
  - Fixed **Window Tint** so applying tints no longer damages or explodes the vehicle engine, and wired native player-ownership registration into **Claim / Make Vehicle Personal (`#63`)**.
- **Character & Combat Fixes: `#38` Multi-Swap Strip/Restore & `#32` Hurt Protected NPCs (`@sikrohytv125`, `@hamburgercowgoldfish`):**
  - Preserved original protagonist identity and pre-strip custom appearance across multi-character swaps (`strip -> swap to another protagonist -> strip -> Restore Original Character` returns cleanly to your original protagonist in their original outfit).
  - Verified **Hurt Protected NPCs (`#32`)** clears damage-proof protection on nearby protected NPCs so live gunfire deals real health damage.
- **Controller D-Pad / Keyboard Input Isolation, `#60` Keyboard-Only Mode, Log Privacy & 7-Language Sync (`@miyu444`, `@wsilentedits`, `@Dr3kb`):**
  - Fixed controller D-Pad and keyboard Arrow Key leakage into the game while navigating Menyoo across universal DirectX 12 runners via early outside-`DllMain` controller activation, lazy DualSense/DS4 HID handle discovery, `GetMessageW/A` / `NtUserGetAsyncKeyState` / `joyGetPosEx` input filtering, HID hat-switch neutral auto-detection, and IAT reclaim after third-party overlays.
  - Added automatic Windows username redaction (`\Users\<name>\` -> `\Users\<user>\`) in `menyoo_proxy.log` so diagnostic logs are safe to share.
  - Synced all **7** shipped language packs (`en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `tr-TR`, `zh-CN`) to **3,861 / 3,861** keys (100% parity).

---

## [3.4.4] — Phone Pickup & Infinite Nitro Fixes, Mission Launcher, `#32` Weapons/NPCs, `#64` Garage Doors, Rank-Pinned Karma, `#47`/`#48` Favourites & Combos, Saved Weapon Loadouts, Heavy Rain & Sub-ms Co-Op Relay

- **Phone Pickup Crash & Script-VM Guard Stability (Issue `#53`, Fluxer):**
  - Moved script-VM null-guard installation from the DXGI Present thread to run synchronously on the game Main Thread (eliminating cross-thread torn-instruction races with active scripts), and upgraded both guards to validate canonical user pointers on both object and vtable pointers before dispatch.
- **Fixed Infinite Nitro / Rocket Boost Stuck-Car Bug (Discord):**
  - Removed the unintended fuel-consumption-rate overwrite (`100x` fuel drain) and boarding mod mutation in Infinite Nitro / Rocket Boost that caused vehicles to stall after loading or leaving interiors, and added automatic healing for stuck consumption rates (`@debug3365`).
- **Mission Launcher Reliability, `#32` Weapons Everywhere / Hurt Protected NPCs & `#64` Garage Doors:**
  - Upgraded Mission Launcher with transient error retry backoff and automatic multi-stage direct script fallback (`@sebastian.no`).
  - Expanded **Allow Weapons Everywhere** and **Hurt Protected NPCs** (`#32`) with deeper flag suppression (`60m` sweep + invincibility-reset clearing) and clean restore when toggled OFF (`@hamburgercowgoldfish`).
  - Fixed `#64` garage roller-shutter and sliding doors opening/closing unexpectedly: auto-unlock now targets hinged swing doors (`door_type == 3`) and skips already-open doors, plus silent vehicle repair enforces a per-vehicle cooldown (`@Yklimx`).
- **Rank-Pinned Karma, Direct RPG Attribute Ranks (`#56`), Heavy Rain Raindrops & `#18`/`#38`/`#45` Polish:**
  - Added **Pin Karma to Selected Level** (`karma_pin_enabled` / `karma_pin_score`) with rank presets (*Irredeemable* through *Saint*) and **Pin Current Live Karma** — continuously holds your chosen rank while strictly keeping native lock mode `0` so your story is never forced *Irredeemable* (`@debug3365`, `@goodsmarts`).
  - Added **Direct RPG Attribute Ranks (`Lv. 0–10`)** sliders for Strength, Grit, Instinct, Max Health, Max Stamina, and Focus/Special (`@geovane.mt`, `#56`).
  - Upgraded **Heavy Rain / Thunder / Rain** weather overrides to immediately refresh precipitation particles, wetness, and wind so real visible raindrops fall (`@playful_dove_24722`); fixed `#18` blood-decal handling with `god_keep_dirt_blood`, `#38` fallback skin-tone matching, and `#45` Big Minimap re-assert.
- **Named Saved Weapon Loadouts, `#47` Pt 2 Favourites Reordering & `#48` Ordered Open Combos:**
  - Added **Saved Weapon Loadouts** (`menyooStuff\Loadouts\<name>.json`) to save, browse, 1-click equip, and safely delete full carried weapon + ammo loadouts (`Alucard`).
  - Upgraded **Favourites (`#47` Pt 2)** with 1-tap `[` / `]` Move Up/Down, inline **Reorder Favourites Mode** (`Left`/`Right`), `Y`/`Triangle` quick-pin legend sync, and cleaner `LB`/`RB` 10-item page jump (`@UnknownSafe`).
  - Completed end-to-end **order-sensitive open combo (`#48`)** enforcement across Direct XInput, Host XInput, DualSense/DS4 RawHID, and SDL3/SDL2 while keeping symmetric combos (`LB+RB`, `L3+R3`) order-agnostic.
- **Multiplayer Co-Op Lag Reduction, Sub-Millisecond Relay & `#52`/`#54` Skin/Anim Sync:**
  - Replaced Windows relay sleep polling with kernel event-driven `select`/`poll` (sub-100 µs wakeup, 0% idle CPU) + zero-copy forwarding and ghost-peer eviction (`@kr3ndel0`).
  - Added delta-filtered proximity world sync (>80% parked/idle bandwidth cut), burst coalescing, lossless late-join skin/outfit/vehicle-mod resync (`#52`/`#54`), and locomotion anti-jitter smoothing (`@GrilledChezGandhi`).
- **Configuration Template, 7-Language Parity & Linux / SteamOS / Proton Guide (Issue `#5`):**
  - Synced `config/menyooConfig.example.ini` with all `v3.4.3`/`v3.4.4` keys, staged `menyooStuff\Loadouts\` in `scripts/install.ps1`, added a **Linux / SteamOS / Proton** setup guide (`WINEDLLOVERRIDES="dxgi=n,b"`) in [`docs/TROUBLESHOOTING.md`](docs/TROUBLESHOOTING.md), and synced all **7** language packs (`en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `tr-TR`, `zh-CN`) to **3,827 / 3,827** keys.

---

## [3.4.3] — Controller Hot-Plug & Keyboard-Only Mode (`#60`), Saved Vehicle & Body-Kit Fix (`#51`), Per-Protagonist Morphs (`#58`), Vignette (`#49`), Co-Op Vehicle Flicker & Quick-Join, `16:9` Installer Protection (`#23`) & Italian Language Pack

- **Controller Hot-Plug Stability, Keyboard-Only Mode & Gamepad Wake Fix (Issue `#60`, Discord):**
  - Added **Keyboard-Only Mode** (`controller_support = false` in `menyooConfig.ini` or **Settings -> Controller Support (Restart)**): uses two-phase loader-lock-safe IAT initialization and skips installing all 23 controller/HID/file hooks and all XInput/WinMM/HID polling completely (`@Dr3kb`).
  - Eliminated XInput hot-plug boot crashes and prolonged frame-time spikes when `controller_support = true` via per-slot disconnected XInput/WinMM exponential cooldown backoff (`1.0s -> 2.0s`), a 100% lock-free zero-heap HID device cache, and a 64-bit Bloom fast-path on `CreateFileW/A`, `ReadFile`, and `CloseHandle`.
  - Added **Controller Passthrough While Open** (`controller_passthrough_while_open` in Settings) so triggers and thumbsticks can pass through to the game while D-Pad/A/B navigate the menu (`@kdogg`), and fixed mid-gameplay gamepad menu-open combo lockouts (`@angeloscuro6_03129`).
- **Saved Vehicles, Body-Kit Replacement & Diff-Only Mod Replay (Issue `#51`):**
  - Applying body kits and vehicle customization items now cleanly removes conflicting equipped items in the same category before applying the new part so body kits never stack over existing geometry (`@kaarthik-r`, `@GDim01`).
  - Saved-vehicle replay now diffs against live equipped items and skips unchanged stock slots, applies kits before sub-parts, and filters immutable single-option stock chassis slots on save so vehicle bodies always render intact with all custom modifications applied.
- **Cross-Protagonist Saved Outfit Morph Isolation (Issue `#58`) & Script-VM Stability (Issue `#53`):**
  - Scoped custom granular body morphs independently per protagonist slot and gated saved-outfit physique/morph restore by body-type compatibility so equipping a saved outfit on one protagonist never deforms another on switch (`@KittySorcerer`).
  - Added a reversible script-VM null-object method-call guard alongside the existing offset-load guard to stop secondary phone crashes after character swaps (`@mc711`, `@sikrohytv125`), and hardened engine array/buffer teardown paths against heap corruption (`0xC0000374`).
- **Smooth Ground-Landing Teleport, Never Wanted + Heat Suppression, Vehicle God / Auto-Repair, Vignette (`#49`) & Personal Vehicle (`#63`):**
  - Upgraded teleportation with zero-velocity hover settle, periodic downward terrain collision probes (`WorldProbe`), clean ground snapping, and a brief collision-damage shield so characters no longer plummet from high altitude (`psyduck666`).
  - **Never Wanted** now continuously suppresses both wanted stars and Heat/incident state so police leave the player alone without needing a separate Clear Heat action, while **Vehicle God Mode** enforces all damage-proof flags + bulletproof tires and **Auto-Repair** repairs body/engine deformation cleanly (`@losturcos`, `@zeno890`).
  - **Disable Vignette (`#49`)** now clears intensity and widens radii across all 8 active `PostFXFrameData` vignette slots (`@thecharted135-sketch`).
  - Added **Auto-Claim Spawned Vehicles** (`#63`, `@ZeffNguyen`), **Auto Weather Cycle** + configurable interval (`#59`, `@qwqwrqwer`), and **Remove Current Weapon** (`@asdasd_25221`, `@geovane.mt`).
- **Multiplayer Co-Op Remote Vehicle Flicker Fix, Quick-Join Clipboard Paste & Adjustable NPC Cap (`#54`):**
  - Eliminated observer-side visual flickering/glitching on remote players' vehicles by dropping stale/out-of-order state packets, smoothing vehicle orientation with quaternion slerp and a parked dead-zone, omitting conflicting seated-ped pose writes, and synchronizing physics transforms (`bUpdatePhys = 1`) (`@usernameuserusernameuser`).
  - Added one-click **Paste IP:Port / Room Code from Clipboard** (handling `ip:port CODE`, standalone addresses, and invite blocks), non-silent connection/lobby-browser status messages with Playit.gg UDP wake-up retries (`@goodsmarts`, `@falco7777`), and an adjustable **Synced NPC Cap (`0–32`, default `12`)** (`#54`, `@cruxzzzz`).
- **Menu UX Safety (`#62`, `#57`), Vehicle-Only Speedometer & 7-Language Localization (`it-IT`):**
  - Added **Remember Last Menu Location (`#62`, `@IRAPPIDZ`)**, moved **Clear All Favourites** out of Favourites into **Settings**, added **2-step inline confirmation** on destructive clear/reset/delete actions, and labeled the **Ultrawide Edge** toggle (`16:9 Safe Edge` / `Full Screen Edge`) for `21:9`/`32:9` displays (`#57`, `@UnknownSafe`).
  - Added **Speedometer In-Vehicle Only** (`@triclops7939`) and full idiomatic **Italian (`it-IT.json` / Italiano)** localization (`@angeloscuro6_03129`), syncing all **7** language packs (`en-US`, `es-ES`, `fr-FR`, `it-IT`, `pt-BR`, `tr-TR`, `zh-CN`) to **3,752 / 3,752** keys (100% parity).
- **Universal DirectX 12 Installer & `16:9` Ultrawide Map Protection (Issue `#23`):**
  - Fixed `Find-ConflictingDxgiManager` / `Resolve-ConflictingUltrawideDxgi` in `scripts/install.ps1` to check primary screen aspect ratio and active vs dormant `ultrawide\dxgi.dll` state: dormant `ultrawide\dxgi.dll` subfolders are **never** recommended for chaining on standard `16:9` displays (`aspect < 2.0`), explicitly warning that chaining an ultrawide DLL on `16:9` misaligns the in-game map (and offering 1-key auto-unchain if an earlier install chained it) (`@H4ckerxx44`).
  - Added dedicated **ReShade** and **OptiScaler** detection during install with smooth `dxgi_chain.dll` chaining and `mods\menyoo.dll` guidance across universal DirectX 12 runners, plus comprehensive [`docs/TROUBLESHOOTING.md`](docs/TROUBLESHOOTING.md).

---

## [3.4.2] — Repeated Strip & In-Place Outfit Restore (`#38`), Script-VM Phone Crash Guard (`#53`), Catalog Name Resilience & Auto-Scanned Vehicle Saves (`#51`)

- **Repeated Strip Detail Retention & In-Place Pre-Strip Outfit Restore (Issue `#38`):**
  - Updated **Restore Pre-Strip / Default Outfit (Player)** to restore your snapshotted pre-strip custom appearance in-place first (falling back to the default preset only when no pre-strip snapshot exists) (`@sikrohytv125`).
  - Upgraded **Restore Original Character** to restore your saved custom appearance in-place when you are already playing as your original protagonist, keeping the live story character and phone intact without respawning.
  - Preserved concrete protagonist detail variations, active outfit tag maps, and accurate stripped-state tracking so repeated strips after restoring or re-dressing always retain body details cleanly.
- **Script-VM Null-Read Crash Guard & Protagonist Swap Hygiene (Issue `#53`):**
  - Added a verified, reversible script-VM null-read guard to prevent phone-related crashes after character swaps (`@mc711`, `@sikrohytv125`).
  - Scoped post-swap protagonist identity restoration strictly to non-protagonist swaps so switching directly between story protagonists never clobbers the target protagonist's identity.
- **Catalog `names.json` Resilience & Diagnostics:**
  - Extended `names.json` discovery to check grandparent `menyooStuff\` and `config\` folders alongside the active DLL and executable directories (universal across all DirectX 12 runner folder layouts), prevented empty reloads from wiping an already-loaded name table, logged loaded catalog totals in `menyoo_proxy.log`, and added a clear top **names.json Missing** warning in model/animal/ped spawner lists if the catalog file is missing (`@goodsmarts`).
- **Auto-Scanned Live Vehicle Modifications on Save (Issue `#51`):**
  - Saving a custom vehicle while live-hooked now automatically scans all live vehicle modification categories (materials, calipers, wheel kits/rims, interior parts, turbo, nitrous) plus live paint and license plate text without needing to open the customs menu first (`@GDim01`).
- **6-Language Localization Sync:**
  - Synced all 6 shipped language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) to **3,680 / 3,680** keys (100% parity).

---

## [3.4.1] — Skin-Swap Crash Hotfix, Custom Appearance Restore (`#38`) & Shared-Car Passenger Anti-Explosion Fix

- **Fixed Skin-Swap Crash While Stripped (Issue `#38`):**
  - Guarded expression rebinding until newly swapped or stripped character draw handlers finish streaming, routed swaps out of composed outfits safely through the manager swap path, deferred outfit release until after swap completion, and blocked zero-variant detail items (`@sikrohytv125`).
- **Fixed Custom Appearance Restore & Repeated Stripping (Issue `#38`):**
  - Snapshots full protagonist appearance before stripping so **Strip -> Restore Original Character** restores exact customized hair, beard, clothes, and tattoos without needing a prior model swap, and preserves protagonist body details cleanly across repeated strips after entering buildings or restoring (`@sikrohytv125`).
- **Fixed Multiplayer Shared-Car Passenger Explosions:**
  - Remote passengers (`seat > 0`) entering the same vehicle as the local driver or another remote driver now warp directly into the existing car instead of spawning a second overlapping vehicle at identical coordinates (`@miamivibesgaming`).

---

## [3.4.0] — Multiplayer Free-Roam Overhaul, Public Lobbies Browser, Built-in Local Relay, High-Latency Desync & `#52` Fixes, Sports-Car Theft Alarm Disarm & Personal Vehicle Claim

- **Zero-Friction Built-in Local Relay & Clear Hosting Modes:**
  - Added **`Start / Stop Built-in Local Relay :27019`** directly inside Menyoo so hosts never need to run a separate terminal window — only the Host runs a relay + optional Playit.gg UDP tunnel to `127.0.0.1:27019` (joining friends never need Playit.gg or a relay).
  - Clearly separated **`Create Room (Generates Code)`** from **`Direct LAN / VPN Host (No Room Code)`** (`@GrilledChezGandhi`, `@juantavious1`, `@nicolau_we`).
- **Public Lobbies Browser, Fair Play & Host Moderation:**
  - Added **`Browse Public Lobbies`** with Public/Private toggle, custom lobby names, configurable **`2–16` max players** (default `8`), and 1-click refresh and join.
  - Added **`Fair Play (Disable God Mode in Lobby)`** for automatic fair PvP enforcement (cleanly restoring your local toggles on lobby leave), per-player **`K/D`** and **`RTT ms`** live scoreboard, and Host **`Kick`** / **`Ban IP`** moderation (`@b1lackout`, `@marmous`, `@miamivibesgaming`).
- **Free-Roam Multiplayer HUD (Multi-Rect 4K GPU Accelerated, Toggleable in `[coop]`):**
  - Added top-center live **Session Bar** (`PUBLIC/PRIVATE N/M • Lobby • FAIR PLAY • Players • RTT ms`), bottom-left **Minimap Player Blips** (colored player circles, vehicle diamonds, and host rings aligned inside the minimap), and top-right **Live Killfeed** pills.
- **High-Latency Desync & Peer Visibility / Seating Overhaul (Issue `#52`):**
  - Added live RTT probing (`RLY_PING`/`RLY_PONG`) driving an adaptive jitter buffer (`55–260 ms`), Cubic Hermite spline interpolation, damped extrapolation (`<= 180 ms`), and smooth spring-damper convergence (`<= 12 m`).
  - Kept native peer walking/running locomotion active up to `12 m` without transform fighting (eliminating statue sliding), added periodic physics/portal tracker refreshes and MetaPed outfit/visibility guards (eliminating invisible peers), and upgraded vehicle seat-warping with retry + stationary vehicle hold until seated (eliminating vehicle-inside-ped clipping).
- **Vehicle Theft Alarm Disarm & 1-Click Personal Vehicle Claim:**
  - Disarmed sports-car GPS theft alarms automatically on spawned vehicles so spawned cars no longer trigger alarms or instant wanted stars (`@saayk0`).
  - Added 1-click **`Claim / Make Vehicle Personal`** under **Vehicle Options** (`@7.znn`).
- **6-Language Localization & Universal DX12 Install Docs:**
  - Synced all 6 shipped language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) to **3,675 / 3,675** keys (100% parity).
  - Added universal post-runner-update troubleshooting guidance in `docs/INSTALL.md` across all DirectX 12 runners.

---

## [3.3.9] — Saved Vehicle Persistence (`#51`), Head-Scale Anti-Shrink (`#44`), Skin-Tone Strip Clarity (`#38`), PostFX Toggles (`#49`), Inline Live Favourites (`#47`), Native Animal Combat & DualSense Hardening

- **Saved Vehicles Fix (`#51`) & Anti-Despawn Persistence:**
  - Added a 3-stage post-spawn settle so **Saved Vehicles** cleanly restore saved custom RGB paint, license plate text, and all LSC modifications (`@GDim01`).
  - Promoted manually spawned cars to persistent vehicle ownership so spawned vehicles no longer despawn when walking or looking away (`@losturcos`).
- **Safe Vehicle Tuning Fix & Infinite Nitro / Rocket Boost:**
  - Preserved stock default vehicle bitfields so tuning and mod toggles never corrupt or ignite vehicles, and ensured `0.0x` fuel burn no longer zeroes nitrous capacity (`@neonrays`).
  - Added **Infinite Nitro / Rocket Boost** under **Vehicle Options**, automatically installing native nitrous on road vehicles, locking the boost gauge full, and firing boost + exhaust flames while holding Horn/Boost (`@x439hc`).
- **Disable Vignette & Disable Depth of Field (`#49`):**
  - Added zero-overhead PostFX toggles (**Disable Vignette** and **Disable Depth of Field (DoF)**) under **Vision Hax** and **Camera / Controls** with clean instant revert when turned OFF (`@thecharted135-sketch`, `ksawikkr`).
- **First-Person in Vehicle Only:**
  - Added **First-Person in Vehicle Only** toggle under **Camera / Controls** for automatic native first-person inside vehicles with seamless return to third-person on foot (`@4lfr`, `donmartini`).
- **Native Per-Species Animal Attack Animations, Roar/Warn & Animal-to-Human Swap Crash Fix:**
  - Replaced generic human melee fallback with authentic per-species native animal charge, melee, and roar/warn dispatch (with full animation completion and an **Animal Roar / Warn** action), and fixed crashes when swapping back from animals to human protagonists (`Nunes`, `Shubh`).
- **Head Scale Anti-Shrink Fix (`#44`):**
  - Tracked equipped two-handed weapons and character height ratios alongside a head-gated anti-shrink guard so tall custom characters keep proportional head size when wearing caps/hats, wearing glasses, or holding large rifles — without hair poking through hats (`@AmogusSFS`).
- **Stripped NPC Skin-Tone Matching, Tattoo Clarity, LOD Persistence & Custom Appearance Restore (`#38`):**
  - Preserved outfit tag and overlay-opacity maps during bare outfit composition (eliminating muddy/dirty tattoo bodies), matched intimate details to each NPC's live skin tone, expanded the composed LOD mask (`LOD0..3`) with dead-ped pruning so details stay visible as NPCs move away, preserved customized protagonist hair/beard/outfit/tattoos across **Restore Original Character**, and fixed repeated stripping after restore (`@sikrohytv125`).
- **Inline Live Favourites & Non-Truncated Source Tags (`#47`):**
  - Pinned toggles, sliders, and actions now show live ON/OFF indicators and execute or adjust directly inside **Favourites** without jumping away, while keeping `[Source]` tags visible on long item names (`@UnknownSafe`).
- **Gameplay, Camera, HUD & World Fixes:**
  - **Karma / Temperament Fix:** Fixed locked Karma presets reverting and aligned presets strictly with reachable native tiers (`@x439hc`).
  - **Population Density Fix:** Restored persistent NPC and Vehicle density multipliers and spawn caps (`@nicolau_we`).
  - **Waypoint Teleport Fix:** Fixed user-pin waypoint queries so teleporting without an active user pin never warps to a safehouse (`@krishna_palpattuwar`).
  - **Super Run 360° Direction:** Fixed Super Run direction tracking across all camera/movement angles (`@4lfr`).
  - **Pocket Cash Swap Preservation:** Preserved Pocket Cash across character model swaps (`Lite`).
  - **Separate Protagonist Body Profiles:** Added independent persisted body height/physique profiles per protagonist slot (`@doqabi`).
  - **Recruit Closest NPC as Bodyguard:** Added 1-click recruitment of the nearest NPC as a loyal armed bodyguard (`@triclops7939`).
  - **Full Outfit Save & Load:** Upgraded outfit saving and loading to capture and restore 46+ full appearance slots (body, hair, beard, makeup, tattoos, and accessories).
  - **Map Reveal Discoverability (`#45`), Portrait Card Bounds & List Safety:** Improved **Reveal Full Map (Clear Fog of War)** discoverability (`@angeldanchev90-code`), tightened Portrait Stat Card 1080p/1440p/4K margins, and fixed shrinking-list selection crashes.
  - **Minimap Radar Zoom (`0.25x–4.00x`) + Enhanced Radar (`Nobuyuki`) & Experimental Fallen Snow GPU Override + Hail Weather (`@yuseiyamoto`):** Added radar zoom and enhanced radar controls under **HUD Options**, plus experimental fallen snow GPU coverage and hail weather controls under **Weather & Lighting** (note: tropical road surface shaders remain dry on retail maps).
  - Synced all 6 shipped language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) to **3,623 / 3,623** keys (100% parity).
- **PS5 DualSense Closed-to-Open Combo Fixes & `0xC0000374` Heap-Corruption Hardening:**
  - Fixed 7 DualSense / SDL / RawHID / WinMM closed-to-open combo detection edge cases (`@saayk0`).
  - Hardened DLL teardown, async HID `OVERLAPPED` `CancelIo` cleanup, and vtable/IAT patching against `0xC0000374` heap corruption (`@deadhunterx18`).
- **Universal DirectX 12 Installer UX Improvements (`scripts/install.ps1`):**
  - Added fail-fast 3-case missing-`dxgi.dll` auto-diagnosis before folder scanning (detecting runs inside an unextracted `.zip`, antivirus / Windows Defender quarantine with 3-step Restore guidance, or GitHub's `Code -> Download ZIP` archive).
  - Broadened universal GUI wrapper skipping to `*launcher.exe` / `*setup.exe` across all DirectX 12 runners and clarified option `[2]` as a desktop-only UI preview (not for gameplay).

---

## [3.3.8] — Bundled Portrait Stat Cards, Co-Op Stabilization, Favourites UX (`#47`), Order-Sensitive Combos (`#48`) & Core Fixes

- **Bundled 807 Vehicle & Weapon Portrait Stat Cards (PR `#10`):**
  - Bundled all **807 offline `320x512` portrait stat cards** (600 vehicles + 207 weapons, contributed by `@NovoLokoLabs`) directly inside the Release ZIP under `menyooStuff\Cards\` and enabled preview cards by default (`Settings -> Show Item Preview PNGs`).
  - `Install-Menyoo.cmd` automatically installs all 807 cards alongside `dxgi.dll` with progress output.
- **Favourites UX & Fast Menu Paging (Issue `#47`):**
  - Added 1-button Quick-Pin / Unpin (`Tab` on keyboard, `Y` / `Triangle` on controller), direct unpinning inside **Favourites**, live Grab-and-Reorder (`Space` / `X` / `Square` showing a `[MOVING]` badge and dynamic `Drop` / `Move` prompt with instant save), and ±10 Page Jump (`PgUp` / `PgDn` on keyboard, combo-aware `LB` / `RB` or `L1` / `R1` on controller).
  - Synced all 6 shipped language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) to **3,553 / 3,553** keys (100% parity).
- **Order-Sensitive Controller Open Combos (Issue `#48`):**
  - Asymmetric controller open combos now require holding the first button before pressing the trigger button (preventing reversed or simultaneous gameplay presses like `D-Pad Left + RB` from accidentally toggling a `RB + D-Pad Left` menu combo or stealing game input), while symmetric combos (`LB + RB`, `L3 + R3`) remain pressable in either order. Custom combo rebinding records your chosen press order and persists it in `menyooConfig.ini`.
- **Full Multiplayer / Co-Op Stabilization & Performance Overhaul:**
  - **Zero-Crash 60 Hz Sync:** Hardened remote vehicle occupant, seat, siren/lights, control, ragdoll, and damage updates with live-entity guards, a 250 m streaming bubble, and safe local-player detach before despawning ride-along vehicles.
  - **Smooth Remote Players & Visible Peer Vehicles:** Added velocity-predicted locomotion, sender clock alignment, full remote-player AI lockdown (no ambient fleeing/panicking), dedicated peer vehicle streaming slots with full 3D orientation sync, and automatic **Board Friend's Car** retry while vehicles stream in.
  - **Killable PvP (`Friendly Fire`) & Unkillable God Mode:** Synced Host **Friendly Fire** state across clients with reliable deduplicated damage packets and death/respawn state sync, while hardening **God Mode** so incoming PvP hits and lethal damage bypasses never kill protected players.
  - **Lag-Spike & 4K HUD Performance:** Flipped **Proximity Traffic Sync** default to **OFF** and upgraded Co-Op HUD rendering + DX12 GPU uploads to packed per-widget dirty rectangles (~17× less 4K upload bandwidth).
  - **Relay & Room-Disconnect Fixes:** Keyed `menyoo-relay.exe` rate limiting per endpoint (`1200 pps`, `60s` timeout) for shared-IP tunnels like Playit.gg, and eliminated `"room code not found"` toast/chat spam by throttling stale errors and cleanly auto-disconnecting when a room closes.
- **Strip / Appearance Fixes (Issue `#38`):**
  - Switched character stripping to full native outfit composition so stripped NPCs (including Strip Club Dancers) and protagonist base-body details render cleanly without stripping hair, beard, makeup, or tattoos.
- **Multi-Dismemberment Deadlock & Weapon-Filter Fixes:**
  - Fixed a main-thread deadlock/crash on first shot in Multi-Dismemberment, corrected swapped Head vs Limb thresholds, and fixed weapon-group filtering so pistols and SMGs no longer bypass **Heavy & Shotguns Only** or **Limbs Only** modes.
- **Vehicle Auto-Repair & Spawned-Vehicle Drivability Fixes:**
  - Fixed the `v3.3.7` Vehicle Auto-Repair regression using native vehicle damage, door, and wheel checks (repairing real damage immediately without spamming undamaged cars or interrupting in-car phone animations).
  - Fixed newly spawned vehicles failing to drive when **Unlock All Cars** is OFF via a bounded post-spawn unlock settle while keeping personal vehicle ownership protection intact.
- **Universal DirectX 12 Installer & Launcher Improvements:**
  - Fixed Windows PowerShell 5.1 UTF-8 encoding in the universal launcher `.ps1` guard (preserving UTF-16 BOM or writing UTF-8 with BOM, automatically healing previously patched BOM-less scripts, and validating every write via PowerShell AST parsing with automatic `.menyoo.bak` rollback on error).
  - Upgraded universal auto-detection across all DirectX 12 runners to pure generic PE import scanning, skipping GUI wrapper launchers (`*-launcher.exe`, `setup.exe`) and automatically scanning versioned `%LOCALAPPDATA%\*\builds|versions|runtime\*` engine folders.
  - Added `.github/FUNDING.yml` and an optional Ko-fi support link in `README.md`.
- **Community Thanks:**
  - Huge thanks to `@NovoLokoLabs`, `@UnknownSafe`, `@sikrohytv125`, `@ramsey8126`, `@ezepisiotomy`, `@krishna_palpattuwar`, `Doggo`, `@miamivibesgaming`, and everyone in Discord/GitHub who tested and reported issues!

---

## v3.3.7 — Persistent Over-Cap Cash Across Save/Reload, Personal & Mission Vehicle Protection (`#46`), Base-Body Detail & Grooming Protection (`#38`), Multi-Mod Hook Chaining & Controller Polish

### Schema v47 (`SavegameInventoryV2/V1::PostLoad` Pre-Hooks, `3,538 × 6` Language Packs, Plugin SDK v3, Zero Static `d3d12.dll` Import)
- **Persistent Over-Cap Cash & Savings Across Save/Reload (`src/hook.rs`, `src/trainer.rs`):**
  - Added reversible 19-byte save-load inventory pre-hooks (`SavegameInventoryV2::PostLoad` and `SavegameInventoryV1::PostLoad`) plus early-boot catalog cap sync. Vanilla saves stay 100% untouched, while over-cap pocket, wallet, and phone savings balances above the default `$20,000` cap are preserved cleanly across save and reload instead of clamping back down on load.
- **Personal & Mission Vehicle Spawn Protection (Issue `#46` — `src/hook.rs`):**
  - Removed the `[CVehicle + 0xE8]` `m_nPopType` bit mutation from **Unlock All Cars** that demoted personal and mission vehicles, and guarded background sweeps during active cutscenes and on unboarded personal/mission vehicles so mission cutscenes and personal vehicle spawning never stall.
- **Character Strip Base-Body Details & Grooming Protection (Issue `#38` — `src/hook.rs`):**
  - Restored native protagonist base-body fallback on already-bare protagonists, fixed `model_hash64`-first gender resolution for model-swapped characters, protected all 5 grooming categories (hair, beard, hair color, mustache, stubble) plus all 140 dynamic tattoo categories during strip, and enabled catalog-`0` fallback in the MetaPed item queue for non-protagonist detail overlays.
- **Universal Multi-Mod Coexistence, Live Attach Diagnostics & `causeway.exe` Auto-Detection (`src/lib.rs`, `src/hook.rs`, `src/menu.rs`, `proxy/src/lib.rs`, `scripts/install.ps1`):**
  - Upgraded PE detection to scan `MEM_IMAGE`, `MEM_MAPPED`, and `MEM_PRIVATE` regions (tolerating `PAGE_NOACCESS` or wiped headers) using multi-anchor verification (`>= 2` independent unhooked `RvaTable` callsites), added clean `E8` tick-hook chaining so companion DX12 mods/proxies coexist without dropping Menyoo into Universal Mode, kept attach scanning active indefinitely (2 s backoff), and added early ~5 s diagnostic logging in `menyoo_proxy.log`.
  - Fixed the **Session & Game Info** header (no longer shows `Players` in Universal/pre-hook mode), replaced misleading `None (Universal Mode)` text on embedded-RVA builds with live **RVA Trainer Map** and **Trainer Attach** status rows, updated the Plugins section label to SDK v3, and synced all 6 language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) to **3,538 / 3,538** keys (100% parity).
  - Updated `scripts/install.ps1` to auto-detect `causeway.exe` directly alongside generic PE DX12 import checks and automatically detect and redirect out of `D3D12\` Agility SDK subfolders up to the parent runner `.exe` folder.
- **Controller & Vehicle Polish (`src/lib.rs`, `src/hook.rs`):**
  - Unconditionally rejected axis-less (`num_axes < 2`) WinMM devices in both slot and POV filtering, eliminating stuck phantom D-Pad Up scrolling on GameSir controllers.
  - Added a lock-free rising-edge latch (`PENDING_PAD_OPEN_COMBO` with cross-backend cooldown) and refined XInput/WinMM arbitration so rapid PS5 DualSense `R1 + D-Pad Down` taps reliably open the closed menu.
  - **Auto-Repair** now checks live vehicle health before calling `SET_VEHICLE_FIXED` (stopping in-car phone animations from flipping up and down on undamaged cars), and **Upgrade Everything** applies its tire grip multiplier strictly to the current vehicle instead of globally locking vehicle handling.

---

## v3.3.6 — Reliable Waypoint Teleport & Map Fix (`#23`), Native Cheats, No Recoil, Dismemberment Filters, Clean Vehicle Mods, NPC Body Fix (`#38`), Late-Attach DX12 Discovery & Plugin SDK v3

### Schema v46 (`301` Globals, `228` Offsets, `121` Hooks, `628` Functions, `211` Mod Categories, `3,521 × 6` Language Packs, Plugin SDK v3, Zero Static `d3d12.dll` Import)
- **Reliable Waypoint Teleport & Pause Map Icons / Exit Root-Cause Fix (Issue `#23` — `src/hook.rs`, `src/trainer.rs`, `proxy/src/lib.rs`):**
  - Replaced misidentified waypoint and blip table pointers with verified waypoint manager, blip pool, and native waypoint lookup/clear routines (`g_waypointMgr`, `g_blipPool`, `IS_WAYPOINT_ACTIVE`, `GET_WAYPOINT_COORDS`, `SET_WAYPOINT_OFF`). This fixes flaky Waypoint Teleport warps and removes the root cause of missing pause-map icons and greyed-out map exits.
  - Audited all 7 proxy input hooks (`WndProc`, keyboard state APIs, `PeekMessage`, `RawInput`, `XInput`, Direct HID, `SDL`) with unit tests verifying zero map-exit keys (`Escape`, `M`, `P`, `B`, `Circle`, `Start`) are swallowed or altered while the menu is closed.
- **Native Explosive Ammo, Fire Ammo, Explosive Melee & Super Jump (`src/hook.rs`, `src/trainer.rs`):**
  - Wired `LOOP_EXPLOSIVE_AMMO`, `LOOP_FIRE_AMMO`, `LOOP_EXPLOSIVE_MELEE`, and `LOOP_SUPER_JUMP` directly to the engine's native player cheat flags (preserving mandatory upper guard bits with clean ON/OFF restore), replacing the legacy projectile workaround.
- **No Recoil & Perfect Accuracy + Multi-Dismemberment Weapon-Group Filter (`src/hook.rs`, `src/config.rs`, `src/menu.rs`):**
  - Added persisted **No Recoil & Perfect Accuracy** toggle under **Weapon Options** using native accuracy modifiers and reversible weapon spread control.
  - Added persisted **Multi-Dismemberment Mode** selector (`All Weapons` / `Heavy & Shotguns Only` / `Limbs Only (No Head Pop)`) under **Weapon Options**, **Ped Spawner**, and **Misc Options** so pistols and SMGs no longer pop heads unintentionally.
- **Vehicle Upgrades: Wrecked/Burnt Mod Filter, Infinite Fuel & Full Tracker Cleanup (`src/hook.rs`, `src/config.rs`, `src/menu.rs`):**
  - Added 44-bit mod-shop type bitmask and wrecked/burnt item filtering to vehicle mod scanning and **1-Click Max Out** so customization never applies destroyed or burning vehicle parts.
  - Added persisted **Infinite Fuel** toggle under **Vehicle Options** and expanded the vehicle tracker stripper to cover all 5 tracker tiers.
- **NPC Stripped Base-Body Fix (Issue `#38` — `src/hook.rs`):**
  - Removed the premature early return in `strip_ped_clothes_dynamic` and added native ped gender detection (`IsPedMale` plus state/model fallbacks) so world and swapped female NPCs are no longer misclassified as male and retain valid base-body detail overlays.
- **Corpse Carry, RV Interior Walk-Around & Reliable Mission Launching (`src/hook.rs`, `src/config.rs`, `src/menu.rs`):**
  - Added persisted **Carry Dismembered Corpses** toggle + **Unlock Nearby Corpse Carry** action (**Player Options**, **Animations**, **Ped Spawner**) and **Enter Nearest RV Interior** action (**Vehicle Options**, **Misc Options**).
  - Added TLS-safe `LaunchScriptByHash` native script loading plus a Replay UI timeout fallback so launching missions from restricted states (such as prison) starts reliably.
- **Late-Attach DX12 Vtable Discovery Fallback (`proxy/src/lib.rs`):**
  - In `mods\` / DLL injector (`NonPrimaryDxgi`) mode, a 1-shot loader-lock-safe watcher detects mid-game injection when no swapchain was registered via `IDXGIFactory`, probes DXGI swapchain and `DIRECT` command queue vtables dynamically (zero static `d3d12.dll`/`dxgi.dll` import), attaches on the next `Present`, and immediately unhooks `ExecuteCommandLists` (`0.00 ms` steady-state overhead; `0.00 ms` boot impact in primary `dxgi.dll` mode).
- **Main Menu Version Badge, 1-Click Join Discord, Plugin SDK v3 & 6-Language Sync (`src/menu.rs`, `src/plugins.rs`, `crates/menyoo-plugin-sdk`, `config/languages/*.json`):**
  - Main Menu header now displays the live build version (`MENYOO v3.3.6`) with a **Menyoo Version** badge and 1-click **Join Discord** button (`ShellExecuteW`, zero console flash, zero `Present` hitch).
  - Upgraded Plugin SDK to **API v3** (strictly append-only, 100% backwards-compatible with v1/v2 plugins), adding `launch_script_by_hash`, `set_rainbomizer_traffic`, `set_rainbomizer_peds`, and `randomize_player_outfit`.
  - Synced all 6 language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) with 39 new strings to **3,521 / 3,521** keys (100% parity).
- **Foolproof Installer Raw Game-Data Guard & Auto-Runner Discovery (`scripts/install.ps1`, `README.md`, `docs/INSTALL.md`):**
  - Blocks accidental installs into raw game-data folders (`MicrosoftGame.Config` / `*.rpf` without a Windows DX12 `.exe`), shows an unmissable warning, and automatically discovers real Windows DX12 launcher/runner folders (`Desktop`, `Downloads`, `Documents`, `C:\Games`, `D:\Games`, `C:\LAUNCHERS`, `D:\LAUNCHERS`, `%LOCALAPPDATA%`, and active DX12 processes) for 1-key selection.
  - Clarified missing-`dxgi.dll` messaging and docs so users download the prebuilt Release ZIP instead of GitHub's "Code -> Download ZIP" (no Rust or `Cargo.toml` needed).
- **Community Attribution:**
  - Thanks to community MIT reverse-engineering research (including `letilav0/VISE`) for verified waypoint, cheat-flag, mod-shop bitmask, and late-attach DX12 discovery insights.

---

## v3.3.5 — Universal Multi-Launcher Support (`mods\` IAT Auto-Hook & Universal `.ps1` Guard), Personal Vehicle Trunk Protection, Real MetaVehicle Nitrous Boost & Lowered Max-Out Suspension, Opt-In R3 Voice & Clean Docs

### Schema v45 (`1,259` Built-In Definitions, `3,482 × 6` Language Packs, Zero Static `d3d12.dll` Import)
- **Universal Multi-Launcher Support (`proxy/src/lib.rs`, `src/lib.rs`, `scripts/install.ps1`):**
  - **`mods\` / Injector DXGI IAT Auto-Hook & Multi-Mod Co-Existence:** Loading Menyoo under any filename other than `dxgi.dll` (e.g., copying `dxgi.dll` as **`MenyooDX12.dll`** into a runner's `mods\` folder or using a DLL injector) automatically bypasses `dxgi.dll` proxy forwarding and installs DXGI IAT hooks cleanly without touching `dxgi.dll`. Also skips hidden `<= 128x128` temporary vtable-probe swapchains created by companion mod frameworks and preserves the live game HWND when secondary windows close.
  - **Parent `menyooStuff\` Resolution:** When loaded from a `mods\` (or nested plugin) directory, Menyoo automatically resolves `menyooStuff\` in either the DLL's own folder or its parent runner directory.
  - **Universal Launcher `.ps1` Guard & `.bat`/`.cmd` Warning (`scripts/install.ps1`):** Expanded `Get-LauncherMenuPs1Candidates` from 3 hardcoded names to scan **all `*.ps1` scripts** (`<= 1 MB`, excluding installer/packager/`*Cache*.ps1`) in both the target directory and its parent directory, AST-guarding any `dxgi.dll` auto-delete rules with `.menyoo.bak` backup and universal restore in both `Restore-LauncherMenuPs1Dxgi` and generated `Uninstall-Menyoo.cmd`. Also scans `*.bat`/`*.cmd` scripts to warn if they explicitly delete `dxgi.dll`, and adds generic PE-import (`d3d12.dll`/`dxgi.dll`) `%LOCALAPPDATA%` fallback detection in `Find-CompanionDx12EngineDirs`.
- **Personal Vehicle Trunk Lock & Ownership Protection (Issue `#43` — `src/hook.rs`):**
  - Fixed **`Disable Clone Key / Unlock All Cars`** and manual **`Unlock & Hotwire Current / Nearest Car`** locking down the player's own personal vehicle trunk (forcing a screwdriver to open it!).
  - Fixed inverted `veh_set_doors_locked_direct` polarity (`0` = unlocked, previously passed `1` = locked!), preserved the allow-access bit (`0x02`) in `flags61` and the override bitset (`+0x28`), made all door-lock writes strictly conditional on actually-locked doors, and added **`is_vehicle_owned_by_local_player`** (matching both `CVehicleTrackerComp` owner and `CSeatManager` exclusive driver slots) so personal vehicle ownership, exclusive driver slots, tracker flags, and unlocked trunks are NEVER stripped — and any previously-locked personal car auto-heals cleanly!
- **Real Nitrous Boost (`L3 + RT`) Fix & Supercar-Friendly Max-Out Suspension (Issue `#42` — `src/hook.rs`):**
  - Fixed `safe_veh_apply_variation` passing destructive rebuild flag `1` (which invoked `0x114d600` and wiped already-installed MetaVehicle LSC upgrades & Nitrous!); it now commits with non-destructive flag `0` (`VEH_APPLY_VARIATION_PRESERVE_MODS_ARG = 0`) so toggling any mod bit or opening vehicle customs never strips existing Nitrous.
  - Upgraded **`Nitrous System (Mod 23)`** (`ToggleVehModBit(23)`), **`Max Upgrade & Repair (All)`** (removing its destructive `mod_kit(0)` wipe), and **`1-Click Max Out Vehicle (LSC Full Upgrade)`** to natively install/remove the real MetaVehicle **`Nitrous Boost`** mod item (`0x045f8274`) alongside `VMT_NITROUS` bit 23 so in-game `L3 + RT` Nitrous works immediately.
  - Fixed **`1-Click Max Out Vehicle (LSC Full Upgrade)`** selecting sky-high `60/60` raised suspension on supercars: `"Suspension"` now prefers **`Lowered Suspension Kit`** (`0xf58add5b`) or caps cleanly at item `#5`, and also upgrades **`Turbo / Forced Induction`** + Nitrous.
- **Tap R3 for Random Voice Opt-In Default (Issue `#41` — `src/config.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Changed **`Player Options → Tap R3 for Random Voice (NPC/Animal)`** (`r3_random_voice`) default from `true` to **`false` (opt-in)** so double-tapping R3 on foot or while driving never plays unexpected random voice lines unless explicitly enabled.
- **Fixed Head Scale Resetting When Equipping Hats or Glasses (Issue `#34` — `src/hook.rs`):**
  - Custom character height now detects live wearable/headwear rebuilds, merged skeleton swaps, and expression rebinds (with deferred settle passes) so both head and headwear stay proportionally scaled.
- **Clean Human-Scannable Documentation Split (`README.md`, `docs/INSTALL.md`, `docs/FEATURES.md`, `docs/MULTIPLAYER.md`):**
  - Simplified `README.md` into a concise ~41-line quick-start guide and moved extended references into dedicated [`docs/FEATURES.md`](docs/FEATURES.md) and [`docs/MULTIPLAYER.md`](docs/MULTIPLAYER.md) guides, adding multi-launcher (`dxgi.dll` + `mods\MenyooDX12.dll` + `[settings] open_key`) and Multiplayer networking (LAN, ZeroTier/Hamachi/Tailscale, port-forwarding, hosted `menyoo-relay.exe`) documentation.

---

## v3.3.4 — True 4-Account Cash & Phone Savings Sync + Dedicated Non-Shrinking Phone Savings Cap & Persisted Custom Caps

### Schema v45 (`1,259` Built-In Definitions, `3,482 × 6` Language Packs, Zero Static `d3d12.dll` Import, `250/250` Workspace Tests PASS)
- **True 4-Account Story Mode Cash Architecture — Phone Savings 1:1 Sync (Issue `#39` — `src/trainer.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Separated all **four** distinct Story Mode cash accounts cleanly in **`Player Options → Cash & Bank`**:
    1. **`Pocket Cash`** (green pocket HUD)
    2. **`Checking / Wallet`** (purple wallet HUD & Phone Banking Checking)
    3. **`Phone Savings`** (matches the in-game Phone Banking Savings balance **1:1** instead of reading/writing the Safehouse Safe!)
    4. **`Safe / Stash Bag`** (green stash bag HUD / physical safehouse safe)
  - Added live native **`CInventory::GetMaxCapacity`** querying so every account displays its real live engine balance and cap side-by-side (e.g., `$20,000 / $20K`, `$20,000 / $100K`), plus multi-tier container distribution for Adding and Removing cash across all unlocked chapter tiers and instant Phone Banking UI updates via **`PublishPhoneBankBalances`** (no save/reload required!).
  - Added safe full-container removal fallback so even an account at 100% of a custom lower cap can still be reduced or zeroed out cleanly.
- **Dedicated `Phone Savings Cap`, Non-Shrinking Chapter 2–5 Tiers & Boot Persistence (Issue `#39` — `src/config.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Fixed the Chapter 1 `$5,000` Phone Savings lock completely: added **`Phone Savings Cap`** preset slider (`Follow Cash Cap` / `$5K` / `$20K` / `$100K` / `$500K` / `$1M` / `$2M` / `$10M` / `$250M`) and **`Set Custom Savings Cap...`** exact prompt (`custom_savings_cap`), plus automatic boot persistence (`keep_custom_cash_caps` in `menyooConfig.ini`) so custom Cash and Phone Savings limits stay active automatically across reloads and restarts.
  - Upgraded Cap #2 (`CItemInfo` catalog + per-inventory SwissTable overrides across BOTH protagonists via `CInventoryManager`) and Cap #3 (direct container SwissTable walk covering full `$5K/$5K` containers) to **non-shrinking `target.max(orig)`** semantics — raising Chapter 1 `$5K`/`$15K`/`$20K` limits NEVER shrinks higher vanilla Chapter 2–5 tiers (`$95K`, `$400K`, `$500K`, `$1M`, `$1.5M`), and disabling `Unlock Cash Caps` restores original chapter limits safely across all 4 accounts.
  - Upgraded boot over-cap detection to check each of the 4 accounts individually against its own live `GetMaxCapacity` limit.
- **6-Language Localization Sync (`config/languages/*.json`):**
  - Synced all 6 language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) to **`3,482 / 3,482` keys (100% parity, `0` missing, `0` extra)** covering all new 4-account and Phone Savings Cap strings.

---

## v3.3.3 — True Native-DPI 1440p & 4K UI Rasterization + Offline `320×512` Vehicle & Weapon Portrait Info Cards

### Schema v44 (`1,256` Built-In Definitions, `3,464 × 6` Language Packs, Zero Static `d3d12.dll` Import, `246/246` Workspace Tests PASS)
- **True Native-DPI `2560×1440` (`1.33×`) & `3840×2160` (`2.0×`) UI Rasterization (Issue `#40` — `src/render.rs`, `src/gpu.rs`, `src/d3d12_quad.rs`, `src/config.rs`, `src/menu.rs`, `src/lib.rs`):**
  - Replaced stretched `1920×1080` upscaling with true native-DPI pixel-exact rasterization across fonts (`TextRasterizer` native physical GDI font height with exact logical advance), borders, rounded cards, magnifying-glass search header, and SDF submenu icons (`18×18` / `24×24` / `36×36`).
  - Added endpoint-mapped physical rectangle scaling (`scale_rect`) eliminating sub-pixel adjacent-row seam gaps at fractional `1440p (1.33×)` scale, dynamic D3D12 `GpuSurface` resizing with live resolution switching (`0` crashes), and automatic RCAS bypass at native 1:1 DPI (`tex_h >= back_h`) so text stays razor sharp without over-sharpening halos.
  - Added **`Active UI Canvas`** readout and **`UI Render Resolution`** (`Native (Auto)` [default] / `1080p` / `1440p (1.33x)` / `4K (2.0x)`) under **`Settings → Display & 4K Support`**, persisted under `[display]` (`ui_render_res_mode`) in `menyooConfig.ini`.
- **Offline `320×512` Vehicle & Weapon Portrait Info Cards + Optional Add-On Pack (PR `#10` by `@NovoLokoLabs` — `src/previews.rs`, `src/postfx.rs`, `src/render.rs`, `scripts/install.ps1`):**
  - Added native-aspect PNG decoding (`load_png_native`, up to `2048×2048`) and offline lookup for `menyooStuff\Cards\{vehicles,weapons}\` via exact slug, exact hash (`16`-hex vehicle / `8`-hex weapon), and canonical sorted-token alias matching (`index.txt` + optional `aliases.json`) with path-traversal hardening, ambiguous-alias rejection, bounded 32-card LRU cache, and `Ctrl + F7` hot-reload.
  - Upgraded floating preview rendering (`draw_preview_card`) to display full `320×512` portrait info cards beside the menu in both **Modern Revamp** and **Classic** UI (auto-flipping left/right, zero aspect distortion, seamless fallback to `320×180` `Previews\`).
  - Distributed all **807** offline portrait PNGs (`600` vehicles + `207` weapons, `60.1 MB`) as a separate optional Release asset (**`Menyoo-DX12-InfoCards-Pack-v1.0.zip`**) so the core Release ZIP stays lean (`~8.3 MB`), with automatic `Cards\` staging in `Install-Menyoo.cmd` if extracted alongside the installer.
- **UTF-8 BOM Config & Card Index Fix (`src/config.rs`, `src/previews.rs`):**
  - Fixed `MenyooConfig::parse_ini`, `load_card_index_txt`, and `load_card_aliases_json` to strip leading UTF-8 BOM (`\u{FEFF}`) written by Windows Notepad and PowerShell 5.1 so `[settings]` on line 1 is never silently ignored when users edit `menyooConfig.ini` manually.
- **6-Language Localization Sync (`config/languages/*.json`):**
  - Synced all 6 language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) to **`3,464 / 3,464` keys (100% parity, `0` missing, `0` extra)**.

---

## v3.3.2 — Community Issue Sweep: Customizable Controller Open Combo (`RB/R1 + D-Pad Down`), Chapter-Safe Custom Cash Caps, Gender-Accurate NPC Strip Details, Full 6-Language Dynamic Localization & Skin-Swap Interaction Restore

### Schema v44 (`1,256` Built-In Definitions, `3,449 × 6` Language Packs, Zero Static `d3d12.dll` Import, `243/243` Workspace Tests PASS)
- **Customizable & Toggleable Controller Open Combo — New Default `RB + D-Pad Down` / `R1 + D-Pad Down` (Issues `#37`, `#19` — `src/config.rs`, `src/lib.rs`, `proxy/src/lib.rs`, `src/menu.rs`, `src/render.rs`):**
  - Changed the default controller open/close combo from `RB + D-Pad Left` (which clashed with in-vehicle radio switching) to **`RB + D-Pad Down` / `R1 + D-Pad Down`**.
  - Added **`Settings → Controller Open Combo`** (toggle OFF for keyboard-only opening), **`Controller Open Preset`** (8 curated 2-button chords: `RB + D-Pad Down`, `LB + RB`, `LB + D-Pad Down`, `LB + D-Pad Right`, `RB + D-Pad Right`, `LB + Back/View`, `RB + Back/View`, `RB + D-Pad Left`), and **`Rebind Controller Open Combo...`** (`<Hold 2 Buttons...>` live capture), all persisted under `[controls]` in `menyooConfig.ini` and dynamically wired across XInput, Direct-HID DualSense/DS4, SDL, footer pill, and instructional prompt bar.
  - Added `PAD_TIMER_RESET_OPEN` focus-loss / hot-unplug state reset so `prev_open` can never become stuck after Alt-Tab or controller reconnects (`#19`).
- **Chapter-Safe Cash Cap Restore & Custom Cash Cap Limit (Issue `#39` — `src/hook.rs`, `src/config.rs`, `src/menu.rs`):**
  - Fixed boot-time over-cap detection to inspect the save's live maximum Story Mode cash cap (`read_live_effective_cash_cap`) so vanilla Chapter 1–3+ saves are NEVER falsely auto-unlocked on boot, while genuinely over-cap saves still auto-heal cleanly.
  - Upgraded toggling `Unlock Cash Caps (Spendable)` OFF to prune stale unloaded inventory pointers and floor global catalog defaults against the player's current live balance so later-chapter saves (Chapter 2/3+) never revert back to Chapter 1 limits.
  - Added **`Live Engine Cash Cap`** live readout, **`Cash Cap Limit`** preset slider (`$20K`–`$250M`), and **`Set Custom Cash Cap...`** exact-value input persisted in `menyooConfig.ini`.
- **Gender-Accurate Strip Clothing Body Details on World NPCs (Issue `#38` — `src/hook.rs`):**
  - Fixed `populate_missing_pure_detail_overlays` for stripped world NPCs: resolves concrete drawable detail items & validated variations (`fn_build_metaped_item_handle_12b`) ahead of abstract `*_base` roots, infers NPC body gender directly from equipped `bodyuppers`/`bodylowers` parent lineage (fixing female NPCs that report `mp_type = 0` in the unified human MetaPed catalog!), and enforces strict gender-isolated pure-detail categories (`is_pure_detail_cat_for_gender`) — live-verified on 4K Story Mode female NPCs (`6 → 0` wearable clothes stripped, `2/2` female body detail overlays applied, `0` rejected, `0` floating-head artifacts).
- **Complete Dynamic & Hardcoded UI Localization Across All 6 Languages (Issue `#36`, PR `#35` — `src/i18n.rs`, `config/languages/*.json`):**
  - Upgraded `i18n::tr` with recursive phrase, section-header (`--- ... ---`), dynamic counter/tag (`(0 Found)`, `(0 LIVE)`, `(42 Slots | 3 Applied)`), account suffix (`(Pocket Cash)`, `(Wallet / Bank)`, `(Savings / Safe)`), and prefix (`Pin:`, `Unpin:`, `Add $`, `Remove $`, `Become:`, `Spawn`, `Shut/Open/Break`, `2nd:`, `Chat:`, `Lv.`, `Preset #`, `Vehicle Extra #`, `Outfit Reroll #`, `Page `) translation.
  - Expanded all **6** language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) by `+142` keys to **`3,449 / 3,449` (100% parity, `0` missing, `0` extra)** — visually verified live at 4K in `zh-CN` across Main Menu, Settings, and Favourites.
- **Skin Changer Post-Swap NPC Interaction Restore & Vehicle Entry Audit (Issues `#25`, `#27` — `src/hook.rs`):**
  - Added post-swap settle re-application of `restore_player_greetings_and_taunts` + unarmed default weapon sync (`POST_SWAP_RESTORE_PROTAG_ID`) so human NPC skin swaps keep Greet/Taunt/Focus interactions working after engine settle ticks (`#25`), and verified `0.0 ms` vehicle-entry overhead + clean live 4K vehicle spawning (`#27`).

---

## v3.3.1 — Multiplayer v4 Stress-Test Stability Hotfix (Vehicle Spawn Crash Fix & HUD/Leave Polish)
- **[CRITICAL FIX] Remote Friend Vehicle Spawn Crash (`src/hook.rs`):** Fixed a `0xC0000005` crash triggered whenever a connected friend spawned a live vehicle (`fn_ped_set_mission_owner` queried a Ped-only ECS component that is NULL on vehicles!). Remote proxy vehicles now safely set `pop_type = 6` in-place via `[veh + entity_pop_type_flags_off]` without calling any Ped-only helper; verified live in 4K with **3 simultaneous custom-painted multi-seat vehicles + 6 peers + in-seat passenger riding under 20% packet loss & 95 ms jitter + 12-peer churn & 200 live fuzz packets (`0` crashes, `0` errors across `2,767` ticks)**.
- **Vehicle Lights Alignment Guard (`src/hook.rs`):** Upgraded remote vehicle headlights/high-beams buffer to `#[repr(C, align(16))]` (`48 B`) matching the proven native vehicle lights ABI.
- **Clean `Leave / Stop Lobby` Chaos Teardown (`src/hook.rs`):** Leaving a Co-Op session while **`Chaos Together`** is running now automatically stops and reverts any active Timed Randomizer effect cleanly.
- **Cutscene Skip-Vote Toast Deduplication & Car Tag Disconnect Handoff (`src/coop.rs`):** Eliminated stacked duplicate skip-vote toasts when vote counts haven't changed, and cleanly reassigns or ends **`Car Sumo / Infected Tag ([IT])`** if the tagged peer disconnects or times out.
- **Left-Edge Compass Toast/Chat Clearance (`src/render.rs`):** Clamped left-edge off-screen compass pointers strictly above bottom-left live chat and toast notification cards so edge pills never peek behind notifications.

---

## v3.3.0 — Multiplayer v4: 6-Char Room Codes & Relay, Story Mode Co-Op, Smooth Velocity-Blended Sync, Real PvP, Off-Screen Friend Compass, Live Chat `[T]` & Fun Party Modes

### Schema v44 (`1,256` Built-In Definitions, `3,307 × 6` Language Packs, Zero Static `d3d12.dll` Import, `239/239` Workspace Tests PASS)
- **6-Character Room Codes, Built-In Local Relay & Standalone `menyoo-relay.exe` (`crates/menyoo-mp-proto`, `crates/menyoo-relay`, `src/coop.rs`, `src/menu.rs`):**
  - Added two zero-dependency workspace crates: **`menyoo-mp-proto`** (`#![no_std]` + `alloc` + C99 header `include/menyoo_mp_proto.h`, implementing unified **`MYCP` v3** 160-byte fixed state + 9 packet families and **`MYRL` v1** room-code rendezvous/NAT punch/relay wire protocol) and **`menyoo-relay`** (dual-stack IPv4/IPv6 UDP room-code relay server, embedded inside `dxgi.dll` AND bundled standalone as **`relay\menyoo-relay.exe`**!).
  - Added **4 seamless session modes** under **`Online (P2P Co-Op)`** (`0.00 ms` offline overhead): **`Create Room (6-Char Code)`** (auto-copies `K7M-9P2` to clipboard), **`Start Local Relay + Create Room`** (zero port setup!), **`Join by Room Code...`** (automatic UDP NAT hole-punching + transparent relay fallback + **`Auto-Teleport to Host on Join`**), plus existing LAN Auto-Discovery (`UDP 27016`), direct IPv4/IPv6 hosting, and `[::1]` loopback testing.
  - Cross-platform wire architecture ready for **`[PC]` & `[PS5]`** peers (`PlatformTag` badges across nametags, compass pointers, chat, and race standings; see `docs/PS5_CROSSPLAY_ARCHITECTURE.md`).
- **High-Fidelity Smooth Vehicle, Ped, Combat & Multi-Seat Sync (`src/coop.rs`, `src/hook.rs`, `src/trainer.rs`):**
  - Added per-peer `SnapshotJitterBuffer<8>` (100 ms playout buffer, Hermite/linear interpolation, quaternion Slerp, 450 ms bounded dead-reckoning) with **3-tier velocity-blended correction** (`< 2.5 m` soft velocity blend, `2.5..6.0 m` smooth lerp, `> 6.0 m` hard snap) so remote cars glide smoothly with live suspension and collisions.
  - Added live wheeled-vehicle **steering, throttle, brake & handbrake** replication (guarded strictly to wheeled road classes), edge-mirrored **headlights, high-beams, brake lights, sirens, horns & doors (`0..5`)**, and change-driven **`StateBagTracker`** sync for custom vehicle mods/paint/plates (`BagKind::VehicleAppearance`) and equipped MetaPed wardrobe outfits (`BagKind::PedAppearance`) via zero-allocation direct component walks and non-blocking `METAPED_ITEM_QUEUE`.
  - Added live **Stand / Crouch / Prone** ped stance replication, 16-byte SIMD-aligned **upper-body aiming & shooting IK**, clean **ragdoll** trigger/recovery, **multi-seat passenger boarding** (suspending direct ped matrix/velocity writes while seated), mission-immune proxy ownership (`pop_type == 6`), and real **`Friendly Fire (PvP)`** weapon damage (`health_comp_set_health` + lethal ragdoll).
- **TRUE Story Mode Co-Op (`Online → Story Mode Co-Op` — `src/coop.rs`, `src/hook.rs`, `src/menu.rs`, `src/render.rs`):**
  - Added **`Story Mode Co-Op`** submenu synchronizing Host mission state, wanted level, yellow mission objective compass markers, prioritized `pop_type == 5` mission vehicles & enemies with shared **`MissionEnemyHit`** damage, **`Sync to Host's Mission Objective`**, **`Auto-Match Partner Protagonist`**, automatic **Cutscene Safety Guard** (pauses PvP & forced warps during Story cutscenes so scripts never desync), and **`Vote Skip Cutscene`** toasts.
- **Fun Party Modes (`Online → Party Modes` — `src/coop.rs`, `src/hook.rs`, `src/menu.rs`, `src/render.rs`):**
  - **`Start Chaos Together (Synced)`:** Broadcasts live Timed Randomizer events from Host to every connected player with the top-center Neon Countdown Bar + `CHAOS TOGETHER • LIVE` HUD pill.
  - **`Start Waypoint Street Race`:** Launches a **`3... 2... 1... GO!`** race to the Host's Pause Map waypoint (with automatic `250 m` forward finish-line fallback when `< 30 m`) featuring live **`1st / 2nd / 3rd`** standings HUD & cyan `FINISH` compass marker.
  - **`Start Car Sumo / Infected Tag`:** 3-minute **`[IT]`** crown tag match with proximity transfer (`<= 5 m`), countdown HUD, and `[IT]` badge.
  - **`Sync Spooner Stunt Map to Friends`:** Streams all live Spooner ramps & props to connected friends in chunked batches.
- **Instant "Together" HUD, Press `T` Live Chat & 6-Language Parity (`src/render.rs`, `src/lib.rs`, `config/languages/*.json`):**
  - Added **Off-Screen Friend Compass** (screen-edge rotated directional arrows for friends, `[IT]` crown, yellow `OBJECTIVE`, and cyan `FINISH`, automatically clamped below top-right HUD pills and deduplicated against on-screen 3D nametags), **Press `T` Live In-Game Chat** (up to 6 fading bottom-left lines anchored cleanly above the minimap & toast stack, `0` syscalls when offline), 1-click **`Summon All Friends Here`** & **`Board Friend's Car`**, and top-right Room/Story/Race/Tag pills placed cleanly below the cash HUD.
  - Synced all **6** language packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN`) to **`3,307 / 3,307` (100%) parity** (`+141` keys each), and updated `scripts/install.ps1` firewall helper (`UDP 7788, 27016 & 27019`) & `scripts/package-release.ps1` POSIX Release ZIP builder.

---

## v3.2.4 — Massive Community Bug-Fix Wave: DualSense Bluetooth, 8BitDo & Hall-Effect Anti-Scroll, Launcher `launch.ps1` Guard, Zero-Bounce Tire Grip, Head-Scale Hat/Food Fix, Clubs Weapons Unlock, Visible Co-Op Peers, Karma / Irredeemable, Persistent Favourites & Simplified Chinese (`zh-CN`)

### Schema v43 (`1,192` Built-In Definitions, `3,166 × 6` Language Packs, Zero Static `d3d12.dll` Import, `218/218` Tests PASS)
- **DualSense Bluetooth Detection Fix (Issues `#29`, `#4` — `proxy/src/lib.rs`, `src/lib.rs`):**
  - Fixed DualSense Windows Bluetooth extended Report `0x31` (78 B) header check (real BT input reports carry `(seq << 4) | 0x01`, not output flag `0x02`), widened HID path classification to 384 chars, added `CreateFileA` + `HidD_GetInputReport` + `hidapi.dll` hooks, recognized Bluetooth DualSense/DS4 WinMM PIDs even under generic Windows names, and added one-shot `Controller detected:` logging to `menyoo_proxy.log`.
- **8BitDo Ultimate 2C 1000 Hz & Hall-Effect Keyboard Anti-Scroll Fix (Issues `#26`, `#12` — `src/lib.rs`):**
  - Skipped ALL XInput-compatible & generic WinMM mirrors whenever any XInput controller is connected (stopping duplicate 8BitDo/GameSir WinMM polling), rejected Hall-effect analog keyboards (`Keychron`, `Wooting`, `< 6`-button HID devices) + all-zero idle WinMM phantoms, and added a 24 ms controller contact-bounce debounce.
- **Launcher `launch.ps1` Protection, `F7` Host Conflict Fix, Zero Static `d3d12.dll` Import & Linux POSIX ZIP (Issues `#21`, `#22`, `#17`, `#5` — `scripts/install.ps1`, `scripts/package-release.ps1`, `proxy/src/lib.rs`, `src/d3d12_quad.rs`):**
  - Extended `Install-Menyoo.cmd` (`scripts/install.ps1`) AST-validated `dxgi.dll` delete-protection (with `.menyoo.bak` backup & automatic `Uninstall-Menyoo.cmd` restore) to guard **`launch.ps1`**, **`menu.ps1`**, and **`start.ps1`** in both the target folder and parent folder — fixing 3.0 launchers that silently deleted `dxgi.dll` on boot.
  - Added `PeekMessageW`/`PeekMessageA` open-key swallowing + full key-up suppression so pressing `F7` opens Menyoo cleanly without toggling host camera modes, hardened Streamline/MFG multi-swapchain resolution + `base_scan` retry, eliminated `dxgi.dll`'s static `d3d12.dll` boot import (`D3D12SerializeRootSignature` now resolves dynamically via `GetProcAddress`), and switched Release ZIP packaging to strict POSIX `/` forward slashes for Linux/Steam Deck extractors (`0` backslashes).
- **Zero-Bounce Tire Grip Multiplier (Issue `#33` — `src/hook.rs`, `src/trainer.rs`):**
  - Removed the legacy axle-suspension vector overwrite (`write_vehicle_axle_grip`) that caused rhythmic ~0.5 s idle wheel shaking/bouncing; Tire Grip Multiplier & Drift Mode now write real Pacejka friction delta (`mult - 1.0`) directly into `CVehiclePerfModComp` (`0.00000 m` idle bounce verified live at 4K!).
- **Character Height Head-Shrink Fix on Hat / Food / Outfit Changes (Issue `#34` — `src/hook.rs`, `src/trainer.rs`):**
  - Added MetaPed drawable/bone-list rebuild & food `AnimScene` temp-override detection calling `ped_apply_scale_metab_inner` directly so head, hat, and body remain 100% proportionally scaled after equipping hats, changing outfits, or buying food, and preserved gender-calibrated `cm` height readback (`1.82 m` reference).
- **`Allow Weapons Everywhere` (Clubs / Interiors) & `Hurt Protected NPCs` Fix (Issue `#32` — `src/hook.rs`, `src/trainer.rs`):**
  - Switched `clear_player_combat_disable_flags` to real ECS `CPlayerInfo`, cleared `DISABLE_PLAYER_FIRING`, interior walk/jog speed caps, `GetControl` locks, `CPedWeaponComp` locks (preserving active `Combat Walk` action mode!), full `ePedWeaponResetFlags` (`0x3C`), `slot 0x2a` interior locks, and expanded `Hurt Protected NPCs` scan cap from `16 -> 64` NPCs every `4` ticks for crowded clubs.
- **Co-Op v3 Visible Remote Player Body, Vehicle Deduplication & Proximity Traffic Sync Fix (Issue `#30` — `src/hook.rs`, `src/coop.rs`, `src/menu.rs`):**
  - Fixed remote protagonist peer peds spawning invisible (now runs variation init before `add_ped_to_world` + live MetaPed outfit build — live-verified 100% visible, clothed, shadow-casting peer + 3D nametag!), added nearby unoccupied same-model vehicle adoption to stop car duplication, and made `Proximity Traffic & NPC Sync` auto-disable `Empty World` cleanly.
- **Karma / Temperament (`"Irredeemable"` Status) Upgrade (Issue `#20` — `src/hook.rs`, `src/menu.rs`):**
  - Widened raw score range & tier probe to `[-10000, +10000]`, added instant HUD notification, and added 1-click **`Clear Irredeemable (Reset +25 Clean)`** and **`Set Irredeemable (Tier 0)`** buttons.
- **Community PR Upgrades — Simplified Chinese (`zh-CN`), Toast Localization, Persistent Menu Favourites & Cash Toast Clarity (PRs `#28`, `#15`, `#24` — `config/languages/zh-CN.json`, `src/render.rs`, `src/menu.rs`):**
  - Added full **`Simplified Chinese (简体中文 / zh-CN)`** language pack (bringing all **6** packs `en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN` to **`3,166 / 3,166` 100% parity**), routed toast notifications through `i18n::tr()`, added persistent **`Favourites`** (`menyooStuff\MenuFavourites.tsv`) right under Global Menu Search, and clarified Cash-Add live transaction toasts.

---

## v3.2.3 — Full Combat Jog/Sprint & NPC Walk Styles Fix, Per-Scenario First-Person X/Y/Z & FOV (Both Modes) + Vehicle Braking/Accel Camera Shift, True 4K Monitor Support & Timed Randomizer Hub

### Schema v42 (`1,187` Built-In Definitions, `3,118 × 5` Language Packs, `211/211` Tests PASS)
- **Combat Walk / Jog / Sprint & Named NPC Walk Styles — Jogging & Sprinting Fix (`Player Options` & `Walk & Movement Styles`):**
  - Fixed the player-only locomotion condition gate & decay timer (`set_player_action_mode_timer` + Ped Timers `0x24`/`0x2d` via ECS `CPlayerInfo`) so **`Combat Walk / Jog / Sprint (Action Mode)`** now passes full action-mode locomotion evaluation continuously while walking, jogging, and sprinting, with 100% lossless restore on OFF and `Reset Everything to Default (Vanilla)`.
  - Added a lazy, zero-boot-overhead `IsNPC` ConditionTree eval-context bridge (patched ONLY while a custom NPC walk style is active, and 100% restored on reset) so NPC-gated locomotion branches evaluate cleanly on the player while preserving full player controls.
  - Upgraded `Walk & Movement Styles` with live gait-coverage inspection (`[Jog+Sprint]` vs `[Walk]` badges), a **`Show Full Jog/Sprint Styles Only`** filter toggle, and the **`Combat Walk / Jog / Sprint (Action Mode)`** toggle right at the top of the Walk Styles menu.
- **Per-Scenario First-Person Camera Profiles (BOTH Modes!) + Vehicle Braking / Accel Camera Shift (`First-Person & Camera` -> `First-Person Profiles`):**
  - Added independent **`X / Y / Z` offsets and vertical `FOV`** for all **4 live gameplay scenarios** — **Walking (Unarmed)**, **Holding Weapon (Armed)**, **Aiming (ADS — KBM RMB & Controller LT Lock-On)**, and **Driving (In Vehicle)** — separately configurable for **BOTH** **`Native First-Person`** AND **`First-Person Mode`**, with smooth exponential transition blending and full `menyooConfig.ini` persistence.
  - Added **`Vehicle Braking / Accel Camera Shift`** (critically-damped longitudinal inertia camera shift when braking suddenly or accelerating quickly, with customizable Braking Forward Shift, signed Acceleration Shift, Smoothness/Damping, **`Forward Surge`** & **`Realistic G-Force`** quick presets, and optional 3rd-person driving toggle).
- **True 4K Monitor Support (`Settings` -> `Display & 4K Support`):**
  - Added live swapchain detection (`3840x2160 (4K UHD) | SDR/HDR10/scRGB`), persisted **`Menu UI Scale`** (`75%`–`140%` scaling panel, fonts, icons, search button & mouse hitboxes together) plus 1-click **`Compact 4K Desktop (85%)`**, **`Standard (100%)`**, **`Large 4K TV (120%)`**, and **`Couch 4K TV (135%)`** presets.
  - Upgraded the DirectX 12 overlay shader with **premultiplied-safe 5-tap RCAS `4K Crisp Edge Scaling`** (`Auto (>1080p)` / `Always ON` / `OFF`, `< 0.02 ms` GPU cost, `0` extra VRAM), **`Aspect-Safe Scaling (Ultrawide/4K)`** with exact inverse mouse coordinate mapping, and **`HDR UI Brightness`** (`100–400 nits` paper-white gain for 4K HDR10/scRGB displays).
- **Upgraded `Randomizer & Rainbomizer` Hub & `Timed Randomizer Events`:**
  - Promoted the main-menu entry to **`Randomizer & Rainbomizer`**, adding a 1-click **`Full Rainbomizer (All ON / OFF)`** master switch, **`Randomize Weapon on Every Shot`**, and 1-click **`Randomize Current Vehicle (Mods+Paint)`** (also available in `Menyoo Customs`).
  - Added **`Timed Randomizer Events (Chaos Timer)`** (`10s`–`60s` interval, `Trigger Random Event Now`, sleek top-center **Neon Countdown Bar** HUD when active, `0.00 ms` when OFF) featuring **20 RAM-safe, 100% auto-reversible live effects** (Vehicle Mods+Paint, Street Vehicle Swap, Random Weapon, Ped+Outfit, Walk Style, Traffic Colors, NPC Outfits, Weather+Wind, Sky Burst, Time Jump, Moon Gravity, Fast-Mo, Bullet Time, Super Jump, Launch Traffic, Arm NPCs, Drunk Vision, Tiny/Giant Scale, Meteor Burst, and Mayhem Traffic Surge).
- **Language Pack Parity (`3,118` Keys × 5 Languages):**
  - Updated **`en-US`, `es-ES`, `fr-FR`, `pt-BR`, and `tr-TR`** to **`3,118 / 3,118` (100%) parity** covering every new menu title, setting, HUD bar, and footer description.

---

## v3.2.2 — Community Mega-Wave: Combat Walk & 189 NPC Walk Styles, Hold Crouch → Prone, Unlock Vaults/Doors Anytime, Hidden Vehicle Mods (`9,155` Named Parts), Multi-Part Dismemberment, Complete `2,995`-Key `en-US.json` Master Language Pack & `Max Upgrade` Fix

### Schema v41 (`1,157` Built-In Definitions, `9,155` Named Vehicle Mods, `151` Weapons, `2,995 × 5` Language Packs, `201/201` Tests PASS)
- **Combat Walk / Jog / Sprint & Full Named `Walk & Movement Styles` Submenu (`Player Options` & `Animations, Stances & Carry` — `src/hook.rs`, `src/menu.rs`, `src/trainer.rs`):**
  - Added **`Combat Walk / Jog / Sprint (Action Mode)`** toggle (`set_ped_using_action_mode_comp` + refcount-balanced `Loco_WorldSituation_InCombat`) enabling true protagonist combat walk, jog, and sprint anytime (armed or unarmed, indoors or outdoors), with lossless restore on OFF and `Reset Everything to Default (Vanilla)`.
  - Added full **`Walk & Movement Styles`** submenu that auto-discovers all **`189` bipedal human NPC walk archetypes** live (automatically filtering out quadrupeds/animals), supports **`Search Walk Styles...`**, 1-click **`Copy Walk Style from Nearest NPC`**, real `Loco__Archetype` swaps that stick natively without per-frame fighting, and 1-click **`Reset Walk Style to Default (Vanilla)`**.
- **Hold Crouch → Prone (Commando) & Fixed 5-Stance Enum (`Player Options` & `Animations, Stances & Carry` — `src/hook.rs`, `src/menu.rs`, `src/config.rs`):**
  - Fixed inverted stance enum (`0=Stand`, `1=Crouch`, `2=Prone/Commando`, `3=Alert/Combat`, `4=Cover/Rest`) routing Stand/Crouch/Prone cleanly through `set_ped_stance_012` + `fn_set_ped_stance` with immediate loco-layer refresh.
  - Added persisted **`Hold Crouch -> Prone (Commando)`** toggle (`>= 300 ms` hold on `LCtrl` / `C` / Gamepad `L3` enters native Prone instead of Rest; holding again cleanly stands up) plus 1-click **`Go Prone (Commando Crawl)`**.
- **Open Vaults & Unlock Nearby Doors Anytime (`Misc Options` / World — `src/hook.rs`, `src/menu.rs`):**
  - Added 1-click **`Unlock & Open Nearby Doors / Vaults (25m)`** and throttled **`Auto-Unlock Nearby Doors & Vaults`** (`12 m` unlock / `3.5 m` auto-swing-away open) clearing all `CDoorSystemData` lock priority layers `0..=11` and swinging vaults, bank gates, and locked interior doors open away from the player.
- **Hidden Vehicle Mods, 4th Kit Presets (`9,155` Named Parts) & `151` Weapons (`Menyoo Customs` & `Weapon Options` — `src/hook.rs`, `src/menu.rs`, `src/trainer.rs`):**
  - Added **`Show Hidden / All Mod Categories`** toggle inside `Vehicle LSC Mods` (bypasses the 211-entry curated filter — unlocking up to `389+` categories / `19,372+` items on vehicles, including hidden bumpers, lightbars, turrets, roof racks, and service/police/taxi/military preset composites), plus **`Hidden Kit Presets (Raw)`** from the hidden 4th kit array, **`Apply / Remove Hidden Vehicle Mod by Hash (0x...)`**, and full persistence in `Saved Vehicles`.
  - Enriched `names.json` with **`9,155` named vehicle mod/preset items** (up from `68`) and **`151` weapons** (adding `Binoculars`, `Camera`, `Fishing Rod`, `Flashlight` via live `CarriedInHand` scanning + 6 distinct Golf Club subtypes).
- **Unlimited Multi-Part Dismemberment (`Weapon Options` — 100% Data-Only & Reversible — `src/hook.rs`, `src/menu.rs`):**
  - Added **`Unlimited Multi-Part Dismemberment`** toggle safely bypassing all 3 data limiters (refreshes the `10 s` post-death cutoff on nearby corpses, lowers BSS limb/head thresholds to `1`, and unlocks weapon limb bitmask filters) with 100% lossless restore on OFF and `Reset Everything to Default (Vanilla)`.
- **`Strip Clothing` Native Base-Body Detail Fix, Infinite Cores Keep-Dirt & Unrestricted Photo-Mode FreeCam (`src/hook.rs`, `src/menu.rs`):**
  - Fixed the `v3.1.1` `strip_ped_clothes_dynamic` regression: added `metaped_cat_body_detail_extra` protection + live `metaped_lookup_item` category verification + cached `g_metaped_item_catalogs` RAM scan so stripped NPCs populate missing native base-body detail overlays cleanly while strictly rejecting any `bodyuppers`/`bodylowers` overwrites (`0` floating heads, `0` waist seams).
  - Fixed **`Infinite Cores`** (`apply_ped_replenish_all_cores`) to respect **`God Mode: Keep Dirt / Blood / Wounds`** (tops up `CHealthComponent` directly instead of calling `fn_ped_replenish_silent` so blood, dirt, and wounds stay intact).
  - Upgraded **`Detached Photo / Drone Cam`** to auto-freeze the player ped while flying (restoring cleanly on exit), widened camera roll to **`±180°`**, and added 1-click **`Photo Mode FreeCam (Freeze World + Free Camera)`**.
- **`Max Upgrade & Repair (All)` Mach-9 Fix & Smooth `Engine Power Multiplier` (`src/menu.rs`, `src/hook.rs`):**
  - Stopped `Max Upgrade & Repair (All)` from silently setting global `Engine Power Multiplier = 2.0x` or global Vehicle God Mode across all future cars; rewrote `step_veh_power_boost` to add smooth incremental forward acceleration onto live `(vx, vy, vz)` while preserving vertical velocity `vz` cleanly over hills & jumps.
- **Complete `en-US.json` Master Language Pack (`2,995` Keys × 5 Languages), Per-Item Preview Guide & Installer Release-ZIP Guard (`config/languages/`, `src/i18n.rs`, `docs/ADDONS_AND_CUSTOMIZATION_GUIDE.md`, `scripts/install.ps1`):**
  - Shipped a **100% auto-extracted English master language file (`config/languages/en-US.json`, `2,995` keys)** covering every menu title, row label, prompt, and footer description (with `0.00 ms` identity English fast path and zero duplicate `"English"` entry), and brought **`es-ES`, `fr-FR`, `pt-BR`, and `tr-TR`** to **100% (`2,995 / 2,995`) parity**.
  - Added clear beginner documentation for **per-weapon / per-vehicle / per-ped / per-prop custom `.png` preview packs** in `docs/ADDONS_AND_CUSTOMIZATION_GUIDE.md` and added an upfront Release-ZIP detector in `scripts/install.ps1` (prevents confusing build errors if someone downloads the GitHub Source/SDK ZIP instead of the prebuilt Release ZIP).

---

## v3.2.1 — Controller `RB + D-Pad Left` Open/Close Hotfix (SDL3/SDL2 vs XInput/WinMM Arbitration)

### Critical Controller Input Fix (`src/lib.rs`, `proxy/src/lib.rs`)
- **Fixed XInput & DirectInput Controllers Failing to Open/Close Menyoo (`RB + D-Pad Left`) on SDL3/SDL2 Hosts (Regression Since `v3.1.1`):**
  - **Root Cause Fixed:** When `dxgi.dll`'s XInput hook stripped `D-Pad Left` on the `RB + D-Pad Left` toggle chord (to prevent game bleed), `SDL3.dll` internally saw only `RB` and reported `host_sdl` as active (`mask = RB`, `lt/rt/lx/ly = 0`). Because `choose_winning_pad_sample` ranked downstream `host_sdl` *above* unmasked `direct_xinput` / `host_xinput` / `winmm`, SDL's partial `RB`-only sample dropped `D-Pad Left` before Menyoo checked the open/close shortcut (and also zeroed FreeCam/NoClip analog sticks & triggers while buttons were held).
  - **Full Multi-Backend Fix:**
    - Unmasked native hardware backends (**`RawHID PS > WinMM PS > Direct XInput > Host XInput > WinMM Generic`**) now **ALWAYS** take priority over downstream **`Host SDL`** (which stays active cleanly as the fallback for SDL-only controllers when native backends are idle).
    - Stopped skipping unmasked `winmm` polling when only filtered `host_sdl` is active (fixes Switch Pro / 8BitDo / DirectInput pads on SDL hosts too).
    - Upgraded host XInput snooping (`note_host_xinput_gamepad_slot`) to lock-free 4-slot tracking (`0..4`) with button-over-analog-slot priority so an idle or slightly drifting second XInput controller can never overwrite an active Player 1 controller.
    - Added an `80 ms` 1-frame-lagged SDL release-echo filter so releasing buttons on 125 Hz XInput never ghost-holds for 16–33 ms waiting for the next SDL frame, bumped controller-connected polling to a crisp `125 Hz` (`8 ms`) while keeping idle KB+M at `62.5 Hz` (`16 ms`), and guarded releasing `RB` before `D-Pad Left` from firing a stray Left menu tap.
- **UI Polish — Search & Text Prompt Modal Bounds (`src/render.rs`):**
  - Widened the Search / Text Prompt modal from `560 px` to `640 px`, added the magnifying glass header icon to Global Menu / Animal / Wardrobe / Animation search modals, and clamped all title, hint, and footer lines cleanly inside the modal frame across all 5 languages (`0` text overflow).

---

## v3.2.0 — Co-Op v3 Multiplayer Overhaul (`MYCP` v2), Zero-String Packed Binary Embedded RVA Table, `No Vehicle Camera Auto-Center` Full Fix & 6-Star Combat Teleport Fix

### Multiplayer Co-Op v3, Zero-String Hardened Core & Live Driving/Combat Fixes (Schema v40 — `1,076` Built-In Definitions, `211` Curated LSC Categories, `15,969` Catalog Entries, `708 × 4` Language Strings)
- **Co-Op v3 Multiplayer Overhaul (`MYCP` v2, Schema v40 — `src/coop.rs`, `src/hook.rs`, `src/menu.rs`, `src/render.rs`, `src/lib.rs`):**
  - **60 Hz Smooth Dead-Reckoning & Full 3D Vehicle Sync:** Removed 10 Hz movement throttling so remote peers and vehicles glide at 60 Hz with full orthonormal 3D `(yaw, pitch, roll)` basis interpolation and matched linear velocity (spinning wheels & sharp shadows/TAA; `0.000 ms` CPU when Co-Op is OFF).
  - **Real Remote Locomotion, Gunshots & Live Vehicle Paint (`Schema v40`):** Wired native remote ped walk/run/sprint leg animations (`task_go_straight_to_coord` + live `set_ped_desired_move_blend`), real visible & audible remote gunshots and tracers (`shoot_bullet_between_coords` with validated firearm fallback even when unarmed), and 2-tier live primary vehicle RGB paint sync across peers.
  - **Shared-Car Passenger Ride-Along:** Added exact seat-index & open-seat helpers (`veh_get_ped_seat_idx`, `veh_get_max_seats`, `veh_get_ped_in_seat`) and **`Ride Passenger with Friend`** / **`Leave Friend's Car (Passenger)`** so friends can ride together in the exact same vehicle without spawning duplicates.
  - **Host-Authoritative Proximity Traffic & NPC Sync (`<= 85 m`):** Automatically syncs up to `12` nearest vehicles and `12` nearest NPCs within `65 m` whenever Host & Client are within `85 m` (`0` bytes/sec when apart; zero-leak entity teardown when moving `> 95 m` away or leaving the lobby).
  - **30 Hz 3D Nametags, Fading Quick Chat Pills, Invites & Network Telemetry:** Upgraded floating 3D peer nametags with crisp `[DRV]`/`[PSG]`/on-foot role dots, distance (`42m`), live color-coded `health_pct` bars, and proper Z-order layering cleanly **behind** the open foreground menu; added up to 3 upper-right fading frosted Quick Chat pills (`Send Custom Quick Chat...` + 6 1-click presets), 1-click **`Teleport to Friend`** & **`Teleport Invites`**, 1 Hz bidirectional UDP NAT hole-punch keepalive while `CONNECTING...`, and live **RTT / Jitter ms / Packet Loss %** readouts (with `0.00 ms` GPU / `0.0 MB` VRAM idle reclaim once pills expire).
- **Zero-String Packed Binary Embedded RVA Table (`build.rs`, `src/trainer.rs`):**
  - Replaced embedded JSON blobs completely with a compile-time FNV-1a hashed, SplitMix64 + rolling-rotation masked integer table (`0` JSON text, `0` RVA key strings in `dxgi.dll` OR runtime heap RAM, `< 0.02 ms` decode, `0` leaked hex RVAs, `-36 KB` smaller binary) while preserving 100% optional `menyooStuff/rvas.json` disk override compatibility.
- **`No Vehicle Camera Auto-Center` Full Fix (`src/hook.rs`):**
  - **Root Cause Fixed:** Saved `disable_veh_cam_autocenter = true` previously snapshotted pre-profile `.bss` zeros (`0`) as "vanilla", leaving camera auto-centering permanently dead even after toggling OFF.
  - Never snapshots `0` (sanitizes against verified engine defaults `[10, 10, 4, 4]`, `[5, 5]`, and passenger slot `10`), syncs `LOOP_EX_DISABLE_VEH_CAM_AUTOCENTER` atomically, adds passenger camera auto-center support, and restores all 7 defaults immediately on OFF (live 4K driving verified: `63.8°` lock ON -> `33.8° -> 1.0°` smooth auto-center OFF!).
- **6-Star Combat Teleport Break-Out-of-Ragdoll Fix & 4-Pack i18n Parity (`src/hook.rs`, `config/languages/*.json`):**
  - On-foot manual teleports (`reset_vel == true`) now clear active ragdoll/hit-stun tasks (`fn_clear_ped_tasks`) before warping and zero velocity afterward (`0.043 m` exact landing, zero snap-back).
  - Synced all **17** new Co-Op v3 strings across all **4** language packs (`es-ES`, `fr-FR`, `pt-BR`, `tr-TR`) to **`708` strings each** (`100%` parity, `0` row labels `> 42` chars); **`192/192` full parallel release tests PASS (`0` warnings, `0` flakes)** & **4/4 live 4K pillars verified**.

---

## v3.1.9 — Native Built-In First-Person Camera, Hardened Embedded Schema v39 Core, Anti-Overflow `$250M` Cash Caps & Multi-Account Remove, Real Explosive/Fire Ammo & Melee, Turkish (`tr-TR`) Pack, Custom Keybinds, Weapon Loadouts & Beginner Addons Guide

### Community Bug-Fix & Feature Mega-Wave (Schema v39 — `1,067` Embedded Active RVAs, `211` Curated LSC Categories, `15,969` Catalog Entries, `691 × 4` Language Strings)
- **Built-In Compiled-In Masked RVAs & Hardened Stripped `dxgi.dll` (Schema v39 — `build.rs`, `Cargo.toml`, `src/trainer.rs`, `scripts/*.ps1`, `LICENSE`):**
  - Compiled all **`1,067` Schema v39 RVAs** directly inside `dxgi.dll` using a masked binary blob (`MRV1` rolling XOR + bit rotation, `strip = "symbols"`, `lto = "fat"`, `RUSTFLAGS` source-path scrubbing, `0` leaked plain-text hex RVAs) so the Release ZIP works **100% standalone with zero external `rvas.json` needed** while still honoring optional on-disk `menyooStuff/rvas.json` overrides for future patches.
  - Adopted a clear dual-license model: compiled `dxgi.dll` core (`v3.1.9+`) is proprietary / all rights reserved while `crates/menyoo-plugin-sdk/`, `examples/`, `scripts/`, `config/languages/`, and `docs/` remain **100% open-source (MIT)**.
- **Native Built-In First-Person Camera (`First-Person & Camera` — `src/trainer.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Added **`Native First-Person (Real Legs & Viewmodel)`** powered by Schema v39 native camera mode setters (`get_cam_view_mode_safe`, `set_cam_view_mode(2)`, `get_first_person_cam`, `get_cam_fp_settings`, `is_fp_view_mode`), unlocking the engine's real built-in first-person camera with real legs & viewmodels, smooth ADS/vehicle transitions, mutual exclusion with custom FP / Detached Cam, and clean Third-Person restore (`set_cam_view_mode(0)`) on OFF and `Reset Everything to Default (Vanilla)`.
- **Cash Cap Anti-Overflow Fix (`$250M`/Container, `$1.0B` Total) + Legacy `$2B` Save Auto-Repair + Multi-Account Remove Cash (`Cash & Bank` — `src/hook.rs`, `src/menu.rs`):**
  - **Root Cause Fixed:** Raising each of the 4 currency containers to `$2B` caused the engine's summed total (`4 × $2B = $8B`) to wrap signed 32-bit phone-bank goal/limit arithmetic negative (`-$589,934K` / corrupted `$581K` limit).
  - Lowered the unlocked cash cap safely to **`$250,000,000` per container (`$1.0B` total across 4 containers)** with automatic down-clamping of any legacy `$2B` caps on unlock/cash ops plus an explicit **`Repair Overflowed Cash Caps`** button.
  - Fixed **`Remove Cash`** across **ALL 3 accounts (`Pocket Cash`, `Wallet / Phone Bank`, `Family Savings / Safe`)** with strict container-GUID matching (preventing cross-account deductions on shared leaf slots) and added quick `Remove $1,000,000` / `Remove $10,000,000` buttons.
- **Real Explosive Ammo, Fire Ammo, Explosive Melee & Super Jump (`Weapon Options` & `Player Options` — `src/hook.rs`, `src/menu.rs`):**
  - **Root Cause Fixed:** Writing legacy `0x01/0x02/0x04/0x08` bits to `[CPlayerInfo + 0x14]` was actually setting the engine's firing/melee/aiming disable flags (`0` combat-disable corruption now!).
  - Wired real live shot detection + `WorldProbe` camera-ray impact **`Explosive Ammo`** and incendiary **`Fire Ammo`**, explosion-proof front-cone **`Explosive Melee`**, and crisp jump-edge vertical velocity boost **`Super Jump`**.
- **GameSir (`VID_3537/PID_100F`) & Axis-Less WinMM Infinite Scroll UP Fix + Controller `LT` NPC-Talk Ragdoll Fix (`src/lib.rs`, `src/hook.rs`):**
  - Checked `JOYCAPSW.w_num_axes` so axis-less WinMM devices (`w_num_axes == 0`) are skipped whenever an XInput controller is active and `dwPOV == 0` with `dwButtons == 0` never triggers phantom D-Pad Up scrolling.
  - Gated **Aimbot**, **Triggerbot**, and **Gravity Gun** strictly on holding a firearm (`!is_unarmed_or_melee_group`) and added **`Telekinesis: Allow Unarmed LT`** (default OFF) so pressing `LT` while unarmed to greet an NPC never ragdolls them.
- **Criminal Profile Lock Fix, God Mode `Keep Dirt / Blood / Wounds`, `Allow Weapons Everywhere`, `Hurt Protected NPCs`, Fatigue/Eye-Bags Reset & NPC Toughness (`src/hook.rs`, `src/menu.rs`, `src/config.rs`):**
  - Fixed **`Lock Criminal Profile (Native)`** across both protagonists + direct `[entry + 0x148] = 3` fallback write + 12-tick drift guard + `temp_target_idx.min(3)` and Vanilla Reset `target = 3`.
  - Added **`God Mode: Keep Dirt / Blood / Wounds`** (clears Bullets/Flames/Melee/Anything proof bits on both `+0x10` & `+0x14` while keeping Collision/Explosion protection + per-tick health refill so existing dirt stays and new battle scars accumulate).
  - Added **`Allow Weapons Everywhere (Clubs / Interiors)`** (clears `PCF 19/25/197`, sets `108/214`, clears `[pi+0x10/0x14]` & slot-`0x25` combat locks), **`Hurt Protected NPCs`** (zeroes BOTH `[dp+0x10]` & `[dp+0x14]` plus NPC targeting flags, skipping bodyguards), **`Reset Tiredness / Clear Eye-Bags`** (`SA_Fatigued = 10 -> 0`) + **`Fresh Face (Clear Fatigue + Skin Dirt)`**, and **`NPC Health / Toughness` (`1.0x–10.0x`)** multiplier for longer brawls.
- **Turkish (`tr-TR`, `Türkçe`) Community Language Pack + Unicode GDI Casing (`config/languages/*.json`, `src/i18n.rs`, `src/render.rs`):**
  - Added complete **`tr-TR.json` (`Türkçe`)** pack and synced all **4 community packs (`es-ES`, `fr-FR`, `pt-BR`, `tr-TR`)** to **`691` strings each** (`100%` parity, `0` row labels `> 42` chars).
  - Switched GDI font creation to `DEFAULT_CHARSET` and added Turkish locale-aware dotted/dotless-I uppercasing (`'i' -> 'İ'`, `'ı' -> 'I'`) with dedicated glyph-cache isolation so Turkish characters (`Ç ç Ğ ğ İ ı Ö ö Ş ş Ü ü`) render crisply at 4K with zero missing-glyph boxes.
- **Custom Keybinds, Weapon Loadouts, Model/Wardrobe Hash Tools, Speedometer Units, 10x Flight, Launcher `menu.ps1` Safeguard & Beginner's Addons Guide (`src/lib.rs`, `src/names.rs`, `src/menu.rs`, `scripts/install.ps1`, `docs/ADDONS_AND_CUSTOMIZATION_GUIDE.md`, `examples/scripts/*.ms`):**
  - Added **`Settings -> Custom Keybinds`** (`10` interactive single-key shortcuts persisted under `[keybinds]` with zero-bounce rising-edge capture, `Esc` to clear).
  - Added **`Weapon Options -> Weapon Loadouts`** (6 themed presets — *Street Brawler*, *Tactical SWAT*, *Heavy Assault*, *Stealth Assassin*, *Chaos Explosives*, *Classic Sidearm* — plus *Save Current Loadout* / *Equip Saved Loadout*).
  - Added **Separated Ped Skin Categories** (`PedSkinGroup` exhaustive partition across all `2,714/2,714` peds, `0` dropped), exact `0x...` **Model / Wardrobe Hash Display** + **1-Click Copy Hash** + **`Apply Component Hash / ID...`**, **Speedometer Unit (`MPH` / `KM/H`)**, and **10.0x Flight / 25.0x Turbo** speed ceiling.
  - Added AST-verified **`menu.ps1` Auto-Delete `dxgi.dll` Protection** to `scripts/install.ps1` (backs up to `menu.ps1.menyoo.bak`, safely guards `Remove-Item ... dxgi.dll` lines in target & parent folders, restores cleanly on uninstall).
  - Added plain-English **[Beginner's Guide to Addons & Customization](docs/ADDONS_AND_CUSTOMIZATION_GUIDE.md)** + 3 starter `.ms` scripts (`examples/scripts/{god_cruise.ms, chaos_party.ms, quick_setup.ms}`) + `time_scale` script alias; **`188/188` full parallel release tests PASS (`0` warnings, `0` flakes)** & **6/6 live 4K pillars verified**.

---

## v3.1.8 — True Zero-Explosion Crosshair-Lock Aimbot & Real-Shot Triggerbot, Focus-Only Focus, Save-Persisted Cardio/Strength/Focus, Critical DX12 GPU & Upscaler Chaining Fixes & Full-Codebase Bug Sweep

### Full-Stack Bug Crusher Wave (Schema v38 — `1,050` Active RVAs, `211` Curated LSC Categories, `15,969` Catalog Entries)
- **True Zero-Explosion Crosshair-Lock Aimbot & Real-Shot Triggerbot (Schema v38 — `src/trainer.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Replaced the legacy explosion-based Aimbot & Triggerbot completely with native **`camOrbitController` camera lock** (`cam_has_orbit`, `cam_get_orbit`, `cam_orbit_set_angles` — works unconditionally in 3P hipfire, 3P ADS, and 1P) smoothly tracking target **`SKEL_Head`** world bone coordinates (`ped_get_skeleton`, `skel_bone_id_to_idx`, `skel_get_bone_obj_mtx`, fallback `ped_pos + 0.62*up`) with strict alive + non-bodyguard filtering (`is_ped_dead == 0 && health > 0.0`, `0` explosions, `0.000°` live 4K lock).
  - Rebuilt **`Triggerbot`** around foreground-guarded `SendInput` real weapon shots (`2.2°` alive non-bodyguard cone, `8`-tick cooldown, `0` explosions) and added alive + non-bodyguard filtering to **`Tranquilizer Rounds`**.
- **Focus-Only Infinite Focus & Stamina-Only Infinite Stamina / Scuba (`src/hook.rs`, `src/menu.rs`):**
  - Fixed **`Infinite Focus`** (`LOOP_EX_EAGLE_EYE`) so it refills **strictly** Special/Focus (`fn_ped_replenish_special_cores`) without refilling Health, Stamina, Armor, or Survival cores.
  - Fixed **`Infinite Stamina`** and **`Scuba Dive`** so they no longer secretly refill Health (`apply_ped_replenish_stamina_only`), and fixed `Scuba Dive` / `Super Swim` OFF-restores (`PCF 206/211/213`).
- **Save-Persisted Live Cardio / Strength / Focus Modifiers (Schema v38 — `src/trainer.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Switched Gym Fitness levels to native **`protag_set_attr_rank` / `ped_set_attr_rank` / `ped_get_attr_obj`** across RPG attributes `29/30` (Strength), `31` (Cardio), and `32/33` (Focus) so changes visibly expand live HUD bars, fire real engine stat observers/events, display crisp `Lv.5 (100/100)` live readback without ellipsis clipping, and persist cleanly across saves and character swaps.
- **Critical DX12 GPU Stability, Zero Boot Render Hooks & Upscaler/Proxy Chaining Fixes (`src/d3d12_quad.rs`, `src/gpu.rs`, `proxy/src/lib.rs`, `src/hook.rs`, `scripts/install.ps1`):**
  - **Eliminated Stale-SRV Pointer ABA Hazard:** Replaced raw COM pointer SRV caching with unconditional `CreateShaderResourceView` (~40 ns CPU write) and `DXGI_FORMAT_B8G8R8A8_TYPELESS` overlay textures so idle `GpuSurface` VRAM reclamation and `ResizeBuffers` can never sample freed/reused VRAM.
  - **Eliminated `<= 31 FPS` Upload-Ring Overwrite Race:** Restored `UPLOAD_RING = 4` (matching proxy `NUM_ALLOCS = 4` 1:1 while keeping `0.0 MB` closed-menu idle VRAM reclamation).
  - **Zero Boot-Time Render/Skin Hooks:** Made `sky_tc_apply` and `skin_mtx*` strictly lazy-installed on demand and race-free unpatched when OFF (`0` render/timecycle/skinning `.text` bytes patched at boot).
  - **Upscaler / Third-Party Proxy Chaining (`dxgi_orig.dll` + Direct `System32` Factory):** Added **`dxgi_orig.dll`** chaining (`["dxgi_chain.dll", "dxgi_orig.dll", "dxgi.dll.bak"]`), routed VRAM budget queries directly through `System32\dxgi.dll` (`SYS_CREATE_FACTORY1`) instead of third-party upscaler interposers, upgraded overlay SRV/Post-FX handling for `_SRGB` and linear scRGB HDR (`R16G16B16A16_FLOAT`) swapchains without clipping HDR peaks `> 1.0`, and fixed `scripts/install.ps1` to recognize `dxgi_orig.dll`, refresh `dxgi_chain.dll` cleanly when upgrading a third-party `dxgi.dll`, avoid overwriting third-party `dxgi_chain.dll` on ultrawide conflict resolution, upgrade language packs by string-key count, and display exact active RVA counts.
- **Full-Codebase Bug Sweep (`src/hook.rs`, `src/menu.rs`, `src/scripts.rs`, `src/plugins.rs`, `src/render.rs`, `src/lib.rs`, `src/sound.rs`, `config/languages/*.json`):**
  - Unblocked **Fun Guns #18–#21** (`mode.min(17 -> 21)`: World Fire Impact, Lightning Strike, Water Hydrant Blast, Firework Bullet) and fixed **Fun Guns #3/#4/#12/#13** (safe vehicle delete excluding current car, real Vehicle Launcher forward impulse, toggleable Freeze Gun, reliable Vehicle Hijack warp).
  - Fixed **`Reset All To Vanilla`**: restores **`9.8` Earth vehicle gravity** (`veh_gravity_idx = 3`, fixing accidental Moon/Zero-G reset), resets `PED/VEH_DENSITY = 1.0`, turns Infinite Ammo OFF, unlocks Relationship/Temperament/CCTV, restores `PCF 206/211/213/216/424`, and clears `player_proofs_mask = 0`.
  - Fixed standalone **Sea Level**, **Native Height**, and **Body Morph** idle short-circuit (`need_ex_teardown`); stopped **`Auto-Clean`** from secretly repairing vehicle damage; fixed **Telekinesis** menu-open release and **Rainbomizer Player & Outfit** settling while menu is open.
  - Fixed **`.ms` Script Runner** inline `#` / `//` comments and added `scripts::drain_ui_sync()` so script toggles (`god_mode`, `never_wanted`, `rainbomizer_*`, `set_time_scale`) stay synced with `MenyooState` instead of being clobbered by `sync_loop_mask()`.
  - Fixed **SDK v2 Plugin 2D HUD >60 FPS strobe flicker** (double-buffered `snapshot_plugin_draw_cmds()` + `draw_volatile` text + clamped `host_set_weather` + `plugin_token` submenu counts); fixed `Ctrl+F7` hot-reload spurious menu-open latch and `Alt+H/B/V/T` quick-hotkey game-key leak; closed `HWAVEOUT` immediately on audio mute/disable; synced `pt-BR`/`fr-FR`/`es-ES` packs to **`635` strings each** (`100%` parity, `0` row labels `> 42` chars); **`177/177` full parallel release tests PASS (`0` warnings, `0` flakes)**.

---

## v3.1.7 — Pure Non-Blocking Async Vehicle/Ped/Prop Streaming Fix, Fatal-Crash RVA Breadcrumbs, Native Seamless Player Height Scaling (`Mat34V`), Instant Rainbomizer Cold-Start, Balanced Header/Footer UI Polish & Lazy Click-Free Audio

### Non-Blocking Async Model Streaming, Native Zero-Artifact Height Scaling, Instant Rainbomizer & Audio/VRAM Refinement (Schema v37 — `1,041` Active RVAs, `211` Curated LSC Categories, `15,969` Catalog Entries)
- **Pure Non-Blocking Async Vehicle / Ped / Prop Streaming Fix (`src/hook.rs`):**
  - Replaced all 7 blocking synchronous model-request callsites (which previously triggered a re-entrant synchronous streaming & render-thread flush whenever spawning an uncached vehicle, causing hitches and crashes on frame-generation / external runners) with pure non-blocking async model requests (`request_model_nonblocking`) polled cleanly across normal game frames.
  - Added a null `local_player_ped` guard before invoking the spawner and transferred model-pin token ownership into `PendingVehDrop` so models stay pinned until async vehicle creation completes, expires, or is cancelled.
- **Zero-Heap Chained `SetUnhandledExceptionFilter` Fatal-Crash RVA Breadcrumbs + `[Menyoo VehSpawn]` Diagnostics (`proxy/src/lib.rs`, `src/hook.rs`):**
  - Added a strictly non-VEH, zero-heap chained `SetUnhandledExceptionFilter` (`0.000 ms` normal overhead; never interferes with runner page-guard handlers) that logs an exact stack-formatted `[Menyoo Crash]` module-relative RVA line on fatal exceptions before chaining directly to the previous filter, alongside concise `[Menyoo VehSpawn]` async streaming steps in `menyooStuff/menyoo_proxy.log`.
- **Native Seamless Player Height Scaling (Schema v37 — `src/trainer.rs`, `src/hook.rs`):**
  - Wired Schema v37 native ped-scale helpers (`ped_get_scale_metab`, `ped_set_scale_override`, `ped_clear_scale_override`) and routed `Body Height / Scale` (`0.35x–3.00x` / `120–240 cm`) cleanly through native **`Mat34V` entity-matrix scaling** (`col1.w` / `col2.w` with unit orthonormal `right/fwd/up`).
  - **Zero Visual Seams & `0.000 ms` Skin-Hook Overhead:** Body geometry, hair/beard groom strands, simulated clothing, tattoos, weapons, shadows, and vehicle seating all scale in 100% engine lockstep with zero detached tufts, zero clothing cutouts, and zero movement freeze.
  - **Preserved Across Teleports & No-Clip:** Preserves native `Mat34V` `col1.w`/`col2.w` across all 6 matrix-write sites (Teleport, No-Clip, Object Spooner, Telekinesis, and Co-Op), automatically re-applies across ped swaps, and restores cleanly to `1.0x` on `Reset Everything to Default (Vanilla)` and shutdown.
- **Instant Rainbomizer Cold-Start & Guaranteed `Randomize Player & Outfit` (`src/hook.rs`, `src/names.rs`):**
  - Added `< 0.05 ms` Tick-0 pool pre-seeding from live nearby vehicles and peds so Rainbomizer starts randomizing from Frame 1 without waiting for bucket scans.
  - Added deterministic `names::peds()` fallback so 1-click **`Randomize Player & Outfit`** ALWAYS swaps your character model AND randomizes their outfit immediately.
- **Superpowers, Vehicle-Immobilizer & Ghost-Preview Hardening (`src/hook.rs`, `src/lib.rs`, `proxy/src/lib.rs`):**
  - **Super Punch:** Added strict unarmed/melee weapon-group gate plus rising-edge input & `22`-tick cooldown so firearms never accidentally trigger melee launches and single punches never double-fire.
  - **Telekinesis & Random Small Prop:** Added floor-clearance lift (`+1.1 m` vehicles / `+0.6 m` peds & props), damped hover pocket, gentle settled-only yaw spin, `24`-tick post-launch cooldown + `36`-tick re-grab skip, automatic wheel-capture yield when opening Menyoo (`!is_open()`) or on `Alt+Tab`, and a `128`-bucket model-table fallback for Random Small Prop on empty roads/beaches.
  - **Immobilizer & Ghost-Preview Safety:** Hardened vehicle immobilizer Layer 4 callback checks with `VirtualQuery` executable-page validation (`MEM_COMMIT` + `PAGE_EXECUTE*`) and routed ghost-preview teardown through serialized safe vehicle deletion.
- **Header Search Button, Long-Title Balance, 2-Line Footer Ellipsis, Lazy Audio & Extended VRAM Reclamation (`src/render.rs`, `src/menu.rs`, `src/sound.rs`, `src/lib.rs`, `proxy/src/lib.rs`, `config/languages/*.json`):**
  - Added shared `layout_header_title` in Modern & Classic UI so short titles stay dead-center while medium/long titles across all 4 languages balance cleanly inside `[left_pad .. search_bx - 10]` (zero Search Button overlap) and clamped the hover `Ctrl+F` pill strictly inside header bounds.
  - Fixed `wrap_text` so any overflowing >2-line description across EN / `pt-BR` / `fr-FR` / `es-ES` cleanly appends `...` inside `max_desc_w` (`0` dropped words, `0` bottom-edge clipping), tightened 170+ footer descriptions across all 78 submenus to `<= 92` chars, and synced `pt-BR`/`fr-FR`/`es-ES` to **`632` strings each** (`100%` parity, `0` row labels `> 42` chars).
  - Deferred `waveOutOpen` until the first chime fires and added `20 s` idle `waveOutClose` with a `32`-frame fade-in ramp on reopen (`0` idle WinMM audio handles, click/pop-free); extended non-blocking `0.0 MB` idle `GpuSurface` VRAM reclamation to trigger whenever the menu overlay is closed even with Post-FX or Telemetry active; purged stale Direct-HID `OVERLAPPED` slots cleanly on sync completion/unplug; **`170/170` full parallel release tests PASS (`0` warnings, `0` flakes)**.

---

## v3.1.6 — Live Reversible Sky Color & Wind Control, Superpowers (Super Punch, Control-Style Telekinesis, Prop Drop), TRUE Rainbomizer v3, Named `Preset Composites`, `0.0 MB` Idle VRAM Reclamation & Car-Spawn Safety

### Community Fun Powers, Live Atmosphere Control, Spawn-Time Rainbomizer v3 & Full-Stack Performance Hardening (Schema v36 — `1,038` Active RVAs, `211` Curated LSC Categories, `15,969` Catalog Entries)
- **Live Reversible Sky & Atmosphere Color (`RGB`) + Wind Speed & Wind Direction (`Weather Options` & `TRUE Rainbomizer` — `src/trainer.rs`, `src/hook.rs`, `src/menu.rs`):**
  - **Physically-Based `CTimeCycle` Sky Tint (`Custom Sky Color (Reversible)`):** Hooks the end-of-frame `tcManager::ApplyModifiers` callsite to write all 8 day & night `tcKeyframe` RGB channels (`rayleigh`, `mie_scat`, `tint1/2/3`, `night1/2`, `moon`) across both double buffers (`< 1 ns` bypass when OFF with bit-exact vanilla restore on the next frame). Includes **9 vivid color presets** (`Synthwave Pink`, `Electric Cyan`, `Tropical Sunset`, `Blood Crimson`, `Emerald Aurora`, `Deep Violet`, `Solar Gold`, `Midnight Indigo`, `Toxic Lime`), custom **R/G/B sliders**, **`Randomize Sky Color Now`**, and **`Random Sky Color (Rainbomizer)`**.
  - **Live `CWind` Speed & Compass Direction:** Added **`Custom Wind Speed`** (`0–40 m/s` / `Off (Vanilla)`), **`Wind Direction`** (`0–345°` compass override / `Auto (Vanilla)`), and **`Full Random Weather & Wind`** (`Randomize Weather & Wind Now`) with instant vanilla restore.
- **3 New Fun Powers (`Player Options` & `Weapon Options` — `src/hook.rs`, `src/menu.rs`, `src/lib.rs`, `proxy/src/lib.rs`):**
  - **Super Punch (`Super Punch (Ragdoll Launch)`):** Unarmed/melee attacks ragdoll and launch nearby peds (`<= 3.0 m`) and vehicles (`<= 4.0 m`) in the forward cone at **`42 m/s` forward, `+16 m/s` up** with zero explosion and zero self-damage (`0.000 ms` idle when OFF).
  - ***Control*-Style Telekinesis (`Telekinesis (RMB Hold / Wheel / LMB)`):** Hold Aim (`RMB`/`LT`) to grab and smoothly levitate peds, vehicles, or world props with spring-damped hover + subtle rotation; push/pull hold distance (`4–28 m`) via lock-free closed-menu **Mouse Wheel** capture (strictly armed ONLY while levitating; `0` overhead when idle) or `LB`/`RB`; Fire (`LMB`/`RT`) force-launches straight along crosshair at **`65 m/s`**; mutually exclusive with Gravity Gun and cleanly reset on `Reset Everything to Default`.
  - **Spawn Random Small Prop Above Crosshair (`Spawn Random Prop Above Crosshair`):** Crosshair WorldProbe raycast spawns a random curated small/medium dynamic prop `2.5 m` above your crosshair hit point.
- **TRUE Rainbomizer v3 (`7/7` Spawn-Time Ambient Ped Detours + Never Kick Drivers — `src/hook.rs`, `src/menu.rs`):**
  - Hooked all 3 remaining ambient street-ped spawners (including the inline factory spawner, strictly filtering ambient/scenario population types while skipping player & mission/script peds) for **`7/7` spawn-time ped randomization**.
  - Disabled post-spawn in-place street-car model swapping by default whenever spawn-time vehicle hooks are active so drivers stay calmly seated in their randomized cars (kept opt-in **`Swap Existing Street Cars (Opt-In)`** OFF by default).
  - Added 1-click **`Randomize Player & Outfit`** and budgeted **`Randomize Street NPC Outfits`** toggles.
- **Named `Preset Composites` & Mod Items (`Schema v36` — `src/names.rs`, `src/menu.rs`, `config/names.example.json`, `scripts/*.ps1`):**
  - Added optional `vehicle_mod_items` lookup (`names::lookup_mod_item` + runtime text-table fallback) and pinned **`Preset Composites`** to slot #1 of **`Menyoo Customs → Vehicle LSC Mods`**, resolving all **`68`** bundled composite/mod items (`15,901 -> 15,969` entries, `< 2 MiB` PS 5.1 safe) to clean human-readable stage names.
- **Post-First-Open FPS & VRAM Fix, Car-Spawn Safety, Height Sub-Skeleton & Installer Hardening (`src/gpu.rs`, `src/lib.rs`, `proxy/src/lib.rs`, `src/hook.rs`, `src/menu.rs`, `scripts/install.ps1`, `Install-Menyoo.cmd`, `config/languages/*.json`):**
  - **`0.0 MB` Idle VRAM Reclamation & `-16.6 MB` Upload Ring:** Shrunk the DX12 upload ring `4 -> 2` slots (`-16.6 MB` active VRAM) and added non-blocking **Idle `GpuSurface` Reclamation** that waits for in-flight GPU fences and drops overlay VRAM right back to **`0.0 MB`** ~10 s after closing (keeping compiled PSOs warm for instant `0 ms` reopen).
  - **Closed-Menu & Modern UI CPU Polish:** Halved closed-menu input poller wakeups (`125 Hz -> 60 Hz`, `F7` still `0 ms` via `WM_KEYDOWN`), backed off idle closed-menu WinMM scans `4×` (`250 ms -> 1000 ms`), and disabled Classic `6 Hz` titlebox glare redraws while Modern UI is active (`0` idle open-menu redraws).
  - **Car-Spawn Safety & Height Sub-Skeletons:** Validated image-range function pointers in `bypass_vehicle_immobilizer` Layer 4 and skipped tick-0 ignition notification callbacks on freshly spawned cars (5/5 vehicle classes live-verified, `0` crashes); extended `1.30x` player height scaling to secondary ped skeletons (`skel2`) with `s²` parent-relative compensation.
  - **Installer & i18n Polish:** Updated `scripts/install.ps1` (`Ensure-Built -RequirePreview`) so Install `[1]` works whenever `dxgi.dll` is present, Option `[2]` prints a friendly notice if `menyoo-preview.exe` isn't present instead of falsely claiming `dxgi.dll` is missing, and missing `dxgi.dll` hints about Defender / GitHub Source Code zips; replaced UTF-8 em-dashes in `Install-Menyoo.cmd` & scripts with plain ASCII `-` (zero console mojibake); synced `pt-BR`, `fr-FR`, and `es-ES` language packs to **`628` strings each** (`100%` parity, `0` row labels `> 42` chars); **`160/160` full parallel release tests PASS (`0` warnings, `0` flakes)**.

---

## v3.1.5 — 100% Native Spendable Cash & Reversible `$2B` Cap Unlock, Fixed Player Height / Scale Movement Freeze & Schema v35 `Preset Composites`

### Native Spendable Cash, Movement-Safe Player Height Scaling & 1-Click Composite Vehicle Presets (Schema v35 — `1,014` Active RVAs, `211` Curated LSC Categories, `15,901` Catalog Entries)
- **100% Native Spendable Cash & Reversible `$2B` Cap Unlock (`Cash & Bank` — `src/hook.rs`, `src/config.rs`, `src/menu.rs`):**
  - **Root Cause Fixed:** Direct-poking currency quantities above early-chapter caps (`$15K` / `$20K`) bypassed the engine transaction completion event (leaving the Top-Right HUD & Phone Banking App frozen) and caused shop purchases to fail the engine's post-deduction max-cap validator (`OVER_CAPACITY` rollback).
  - **Reversible 3-Layer Cap Unlocker (`Unlock Cash Caps ($2B Spendable)`):** Cleanly raises all 3 engine cash-cap layers — Per-Inventory Override SwissTable (`i64`), Catalog `CItemInfo` default cap array (`i64`), and Container Slot max qty (`i32`, cash leaf slot only) — to **`$2,000,000,000`**, while saving every original address for exact vanilla restore on toggle OFF, **`Reset Everything to Default (Vanilla)`**, and shutdown (`uninstall()`). Includes automatic one-shot boot unbrick for any existing over-cap save + periodic maintenance while active (`0.000 ms` idle when OFF; persisted in `StartupPreset`).
  - **100% Native Engine ADD & REMOVE Transactions + Exact 1:1 HUD Accounts:** Deleted all raw quantity pokes and pending override patches; `Add`, `Remove`, `Set Exact`, and `Zero Out` now run through native inventory ADD (`try_add_cash_to_slot`) and REMOVE (`inv_remove_item_by_guid`) transactions across **`Pocket Cash`** (top-right green pocket), **`Wallet / ATM Account`** (top-right purple icon & Phone checking), and **`Safe / Stash Bag`** (top-right green bag icon) so added money updates the Top-Right HUD & Phone Banking App live and **spends cleanly in every shop, LSC, and ATM** even in Chapter 1.
- **Fixed Player Height / Scale Movement Freeze (`Body Height / Scale` — `src/hook.rs`, `src/menu.rs`):**
  - Removed the per-tick `CEntity::SetMatrix(..., bUpdatePhys=1, bWarp=1)` physics-warp loop that locked player movement whenever height was changed (`CPed::m_matrix` stays 100% unit orthonormal at all times, with automatic one-time orthonormal recovery if an older session left a scaled matrix).
  - Switched uniform player height scaling (`0.35x–3.00x` / `120–240 cm`) cleanly into the render-time bone scaler (`with_scaled_player_skeleton`) around a self-calibrated ground-plane `z_pivot` so soles stay planted on the ground while walking, sprinting, jumping, climbing, and driving work at full speed (composes cleanly with Fat, Muscle, and Granular Body Sculpt and restores every bone byte-for-byte after GPU upload; `0.000 ms` idle at `1.0x`).
- **Schema v35 — 1-Click `Preset Composites` (`211` Curated Vehicle Mod Categories) & i18n Parity (`config/rvas.example.json`, `config/languages/*.json`):**
  - Added **`Preset Composites`** at slot #1 of `veh_mod_categories` (`210 -> 211`), surfacing 1-click built-in widebody / custom / military composite presets right at the top of **`Menyoo Customs → Vehicle LSC Mods`** on compatible vehicles (`Install-Menyoo.cmd` auto-upgrades existing `v3.1.4` `rvas.json` via Schema `34 -> 35`).
  - Synced `pt-BR`, `fr-FR`, and `es-ES` language packs to **`597` strings each** (`100%` parity, `0` row labels `> 42` chars, PS 5.1 JSON OK); trimmed 2-line footer descriptions cleanly; **`152/152` full parallel release tests PASS (`0` warnings, `0` flakes)**.

---

## v3.1.4 — Direct-HID DualSense/DS4 Phone Isolation, `Block ALL Game Input` Default ON, Animated Header Search Button, Native `No Vehicle Camera Auto-Center`, Real Gym `Muscle Definition (Abs/Flex)`, Center-Locked No-Clip, Explicit-Slot Cash, Co-Op v2 Driving & Full-Stack Optimization

### Controller Direct-HID Isolation, Header Search Button, Community Feature Pack & Full-Stack Optimization (Schema v34 — `1,014` Active RVAs, `210` Curated LSC Categories, `15,901` Catalog Entries)
- **Direct-HID DualSense & DualShock 4 Phone-Bleed Isolation + `Block ALL Game Input While Menu Open` Default ON (`proxy/src/lib.rs`, `src/lib.rs`, `src/config.rs`, `src/menu.rs`):**
  - **Win32 Direct-HID Isolation (`< 1 ns` bypass for non-HID files):** Hooked `hid.dll!HidD_GetAttributes`, `kernel32.dll!{CreateFileW, ReadFile, GetOverlappedResult, GetOverlappedResultEx, CloseHandle}` (plus API-sets & dynamic `GetProcAddress`, expanding `IatHookTarget` to a 64-bit mask) to track verified USB & Bluetooth DualSense / DualShock 4 handles lock-free, feed live unmasked buttons to Menyoo, mask D-Pad/buttons/sticks/triggers in-place when Menyoo is open, and recompute IEEE CRC-32 on mutated Bluetooth `0x31`/`0x11` reports so wired USB and Bluetooth PlayStation controllers never leak D-Pad Up to the phone.
  - **`Block ALL Game Input While Menu Open` Now DEFAULT ON (`true`):** Enabled out of the box (in both `MenyooConfig::default()` and `menyooConfig.example.ini`) so browsing menus never accidentally punches, fires, spins the camera, or walks off ledges — toggle OFF anytime in **`Settings → Block ALL Game Input While Menu Open`** to drive while browsing.
  - **Controller Drift, Hot-Plug & Multi-Monitor High-DPI Hardening:** Raised stick-drift arbitration deadzone to `>= 0.50` (`16384`) and triggers to `>= 48` so mild drift never hijacks active pad focus; added `1000 ms` stale-slot recycling for repeated Bluetooth sleep/wake `SDL_Gamepad*` reconnects + `SDL_EVENT_JOYSTICK_REMOVED` cleanup; staggered disconnected XInput slot probing (`1` slot / `250 ms`); clamped high-DPI & ultrawide (`3440×1440` / `5120×1440`) mouse coordinates cleanly.
- **Animated Clickable Header Magnifying Glass Search Button (`src/render.rs`, `src/menu.rs`):**
  - Added a sleek frosted circular analytical-SDF **Magnifying Glass Search Button** in the top-right header of every submenu (both Modern Revamp & Classic UI, reserving `54 px` right title clearance so long titles never collide).
  - Features a `0.85 s` diagonal welcome glint shimmer on menu open, smooth cubic-eased hover zoom (`1.0 -> 1.14×`), `-12°` tilt, accent rim glow, sliding `Ctrl+F` badge, spring press bounce + expanding quadratic-fade click ripple halo (`17 -> 33 px`), and 1-click jump straight into Global Menu Search (`0.000 ms` idle once settled).
- **Community Feature Pack (Schema v34 — `src/trainer.rs`, `src/hook.rs`, `src/menu.rs`, `src/coop.rs`, `src/config.rs`, `README.md`):**
  - **Native `No Vehicle Camera Auto-Center`:** Zero-hook Schema v34 toggle (`0.000 ms`, 100% vehicle-only across cars, boats & aircraft while leaving on-foot/aim/first-person cameras untouched, reversible on OFF and `ResetAllToVanilla`, persisted in `menyooConfig.ini` under `[camera]`, accessible in **Vehicle Options**, **First-Person & Camera**, and `Ctrl+F`).
  - **Real Native Gym `Muscle Definition (Abs/Flex)` (`0.00–1.50`):** Fixed all 5 native expression-rebind and `gcweightbelly` classification bugs so abs, back, pecs, delts, and flexing biceps sculpt natively without inflating skeleton bones or belly fat — added dedicated **`Muscle Definition (Abs/Flex)`** slider in **Body, Fat & Muscle** and **Body, Nutrition & Profiles**, auto-applied in Gym presets & fitness levels, persisted in `StartupPreset`, and auto-reapplied across outfit swaps.
  - **True Center-Locked No-Clip Flight:** Orbits the camera cleanly behind your character (`3.8 m` on foot / `6.8 m` in vehicle) across 360° mouse-look & gamepad look while smoothly aligning horizontal heading along your flight direction.
  - **Explicit-Slot Cash (`Wallet / ATM Account`, `Bank / Savings`, `Pocket Cash`) & `StartupPreset` 4-Bug Fix:** Implemented `CInventorySlotDef` leaf-slot & GUID resolution across all 6 verified currency slots, eliminating cross-account Pocket spill cleanly. Expanded `StartupPreset` with 32 additional safe toggles (including Gym/Physique & Vehicle options), added a delayed boot settle + save-load/ped-swap re-apply pass, fixed missing One-Hit Kill / Damage Multiplier apply, auto-enabled `auto_apply_startup_preset` on save, and applied saved vehicle presets automatically upon boarding.
  - **Co-Op v2 Remote Peer Vehicle Driving & Weapon Sync (`src/coop.rs`, `src/hook.rs`):** Added wire-compatible (`MYCP` v1) standalone async remote vehicle spawning, driver seating, smooth shortest-arc interpolation, validated weapon sync, `< 50 ns` `O(1)` `is_entity_live_in_pool` guard before every `SetMatrix`, and zero-leak `fn_delete_vehicle_helper` vehicle pool teardown on exit/disconnect.
  - **Mission Launcher Badges & Updated Docs:** Added cleanroom `Free-Roam` / `Story Only` right-side tags for seamless free-roam tutorials & non-replayable scenes, plus an explicit `\bin\` DX12 `.exe` install callout and step-by-step **Online (P2P Co-Op) Quick-Start & Testing Guide** in `README.md`.
- **Full-Stack Performance, Safety, i18n & Installer Hardening (`src/render.rs`, `src/gpu.rs`, `src/d3d12_quad.rs`, `src/scripts.rs`, `src/plugins.rs`, `src/i18n.rs`, `src/names.rs`, `scripts/install.ps1`, `config/languages/*.json`):**
  - **`auto_tp_wp` 44× Faster (`0.181 ms` avg) & Closed-Menu Zero-Syscall Fast Path:** Separated POI/blip scans onto staggered low-frequency ticks, throttled waypoint settle probes 3×, eliminated closed-menu QPC/atomic churn, cached static D3D12 SRV descriptors per ring slot, and added per-device pipeline lookup.
  - **CPU Renderer & Bounds Hardening:** Eliminated duplicate per-frame `build_items()` (~50% fewer open-menu heap allocations), added zero-alloc stack UTF-16 buffers + non-polluting `draw_volatile` for 60 Hz HUD readouts, replaced multi-call speedometer/watch loops with single-pass `fill_horizontal_gradient_rect` & `stroke_circle`, clamped extreme menu positions & 3D Co-Op nametags safely inside the virtual canvas, and fixed `JumpToSearchResult` `enter_sub()` + `ResetAllToVanilla` completeness.
  - **Script Runner, Plugin Host, i18n & Installer Polish:** Hardened `.ms` script deep-`repeat`/truncation/size caps and Plugin SDK C-string/buffer page validation & NaN-safe sliders; synced `pt-BR`, `fr-FR`, and `es-ES` language packs to **`588` strings each** (`100%` parity, `0` row labels `> 42` chars); fixed `scripts/install.ps1` so reinstalling over a prior Menyoo install ALWAYS preserves any newly added third-party `dxgi.dll` as `dxgi_chain.dll` (and restores it on uninstall) plus added outbound `remoteport=7788,27016` to the opt-in Co-Op firewall rule; eliminated all cross-module parallel test races (**`149/149` full parallel release tests PASS, `0` flakes**).

---

## v3.1.3 — Emergency Controller Infinite-Scroll UP & D-Pad Phone-Bleed Fix, Motorbike Seatbelt, Unclamped Cash & Money Remover, 1-Click Become Nearest NPC, VIP Nightlife Hub, Curated `210`-Category LSC Auto-Scan & Full-Stack Performance/Memory Hardening

### Emergency Controller Input Isolation, Community Feature Pack & Stability Hardening (Schema v32 — `997` Active RVAs, `210` Curated LSC Categories, `15,901` Catalog Entries)
- **Emergency Controller Infinite-Scroll UP & D-Pad Phone-Bleed Fix (`proxy/src/lib.rs`, `src/lib.rs`):**
  - **Fixed SDL3 Gamepad Event Constants (`0x650`/`0x651`/`0x652`/`0x654`):** Previously `SDL_EVENT_GAMEPAD_ADDED (0x653)` was misread as `BUTTON_DOWN` with uninitialized button bytes latched permanently into `HOST_SDL_BUTTONS`, while real `BUTTON_DOWN (0x651)` leaked straight to the game and `BUTTON_UP (0x652)` never cleared state. Now uses exact SDL3 event IDs and clears `HOST_SDL_*` + per-handle masks cleanly on `SDL_EVENT_GAMEPAD_REMOVED (0x654)`.
  - **100% Controller D-Pad Phone-Bleed Isolation:** Hooked `SDL3.dll!SDL_GetJoystickHat` and `SDL2.dll!SDL_JoystickGetHat` (returning centered `0` while menu navigation isolates the D-Pad, even with `Block ALL` OFF) and swallowed directional `SDL_EVENT_JOYSTICK_HAT_MOTION (0x602)` while passing centered releases cleanly.
  - **DualSense Bluetooth Padded `0x01` & Non-POV WinMM Fixes:** Properly disambiguates Windows-padded Bluetooth DualSense Report `0x01` (`78B`/`64B`) from USB reports with strict hat validation (`<= 8`) and verified Sony VID/PID filtering; gated WinMM `dw_pov` decoding strictly on `JOYCAPS_HASPOV` so wheels, pedals, analog keyboards, and virtual HID devices reporting `dw_pov == 0` never synthesize permanent `D-Pad Up`.
  - **Multi-Gamepad OR-Merge, Menu-Open Edge-Sync Latch & `Alt+Tab` Safety:** Added lock-free 4-slot per-handle SDL button OR-merging so an idle second controller cannot flip-flop input at 60 Hz; latched `PressTimer` on every `closed -> open` transition (requiring a fresh release-to-press edge before any scroll fires); added exact `DOWN`/`UP` swallowed-input pairing across `WndProc`, `RawInput`, and `SDL` plus full `WM_KILLFOCUS` / `WM_ACTIVATE(WA_INACTIVE)` focus-loss reset (zero stuck movement/aiming on `Alt+Tab` or menu toggle).
- **Community Feature Pack (Schema v32 — `src/trainer.rs`, `src/hook.rs`, `src/menu.rs`, `src/render.rs`, `src/coop.rs`):**
  - **Motorbike Seatbelt & Car Windscreen Immunity (`Seatbelt & Motorbike Grip (No Fall-Off)`):** Added Schema v32 `set_ped_can_be_knocked_off_vehicle` alongside ped config flag `1107` inside `apply_seatbelt`, preventing high-speed motorbike/quadbike/bicycle knock-offs and car windscreen ejections cleanly.
  - **Unclamped Cash & Bank Editor + Money Remover:** Bypassed early-chapter inventory slot clamps across all three clearly named accounts (**`Pocket Cash`**, **`Wallet Cash`**, **`Bank / Family Savings`**) including fresh `$0` Pocket bootstrapping, and added **`Set Exact Cash...`**, **`Remove $1,000 / $10,000 / $100,000`**, **`Remove Custom Cash...`**, and **`Zero Out Account`** (all safely clamped `>= $0`).
  - **1-Click `Become Nearest NPC (Swap Model)` & Data-Driven `VIP Nightlife & Party Hub`:** Added 1-click live nearest-NPC/animal model swapping in **Skin / Model Changer** and a new data-driven **VIP Nightlife & Party Hub** submenu (accessible from **Players**, **Player Options**, **Misc**, and `Ctrl+F`) combining quick Strip/Outfit actions, dance/nightlife animations, club teleports, and quick character Spawn/Become shortcuts.
  - **Curated `210`-Category `Menyoo Customs` LSC Auto-Scan (`0` Raw Hex Slots):** Expanded `veh_mod_categories` (`34 -> 210` curated human-named customizable categories) and pre-filtered `scan_vehicle_lsc_mods` before per-category queries while skipping immutable 1-item stock-only slots (~90% fewer engine calls and zero `Mod Slot 0x...` / internal noise).
  - **Honest Co-Op `CONNECTING...` + Live RTT & Opt-In Firewall Helper (`src/coop.rs`, `scripts/install.ps1`):** Client status now displays `CONNECTING... (0 Replies — Check Host UDP :port)` until the host responds and live `CONNECTED | N PEER(S) (X ms)` RTT once linked; added opt-in Windows Firewall helper (`[4]` in `Install-Menyoo.cmd`, `-AllowCoopFirewall` / `-RemoveCoopFirewall` CLI flags) for UDP `7788 & 27016`.
  - **QA Completeness Fixes:** Fixed `Enter`/`A` live key capture (`dir == 0`) on FreeCam keybinds and Plugin actions; expanded `SavedCustomVehicle` with `paint_ids`, `mod_bits_mask`, `bulletproof_tires`, and `drift_mode` applied atomically after async spawn; extended `Reset Everything to Default (Vanilla)` across vision, seatbelt/ragdoll, granular body morphs, weapon durability, vehicle toggles, ghost preview, detached cam, carried ped, and appearance swaps; guarded bodyguard detach-before-destroy and NaN/Inf velocities; removed all remaining production `.unwrap()` calls in `src/hook.rs`.
- **Performance, Memory, Renderer & Installer Hardening (`src/trainer.rs`, `src/hook.rs`, `src/gpu.rs`, `src/d3d12_quad.rs`, `src/render.rs`, `src/previews.rs`, `proxy/src/lib.rs`, `scripts/*.ps1`, `config/languages/*.json`):**
  - **Remaining `26–54 ms` Continuous-Loop Spikes Eliminated:** Added 2-tier whole-region `REGION_MRU` (`16` slots, `30s` epoch) eliminating multi-MB pool 64 KiB boundary `VirtualQuery` misses, budgeted pool early-breaks, lightweight local `SetMatrix` Co-Op pose sync (`>2×` faster), and micro-sliced Rainbomizer cold scans (**`243×` faster** at `0.006 ms` avg / `0.016 ms` max; `main_tick_total` `0.559 ms` avg under stress).
  - **DX12 / COM / VRAM & TDR Leak Fixes:** Fixed Streamline per-frame backbuffer COM refcount leak via owned RAII `QueryInterface`; reclaimed `33–66 MB` `POSTFX_SCRATCH` VRAM and in-flight readbacks before `ResizeBuffers`; cached compiled FXC quad/postfx bytecode (`0 ms` SDR<->HDR switch); bounded GPU fence waits to `2000 ms` with device-removed (`u64::MAX`) short-circuit; unmapped upload ring buffers on device eviction; cleaned up `ORIG_WNDPROCS` on `WM_NCDESTROY`.
  - **Win32 GDI `0`-Leak Font Cap, Text Clipping & `577`-String i18n Parity:** Bounded `TextRasterizer` font cache to `64` entries with `0` net Win32 GDI handle leak; fixed `MenuFont::Caps` width measurement and Modern UI `"---Section---"` i18n lookup; added shrink-to-fit + binary-search ellipsis guards across titles, breaks, and subtitles; updated preview category slugs for all Schema v31/v32 vehicle classes; synced `pt-BR.json`, `fr-FR.json`, and `es-ES.json` to **`577` strings each** (`100%` 3-way parity, `0` row labels `> 42` chars).
  - **Hardened PowerShell 5.1 Installer & Packager:** Replaced wildcard `-Path` calls with `-LiteralPath` tree copy/archive helpers for `[brackets]`/spaces/Unicode paths, added real Mark-of-the-Web `Unblock-File` across source and installed binaries, added read-only clearing + PID lock diagnostics on busy `dxgi.dll`, and added missing/empty `rvas.json` download guidance.

---

## v3.1.2 — Real Vehicle & Weapon Categories (Schema v31), Reorganized `Menyoo Customs` (160 Named Paints & Auto-Scanned LSC), Master Vanilla Reset, Universal Frame-Gen `F7` Fix, Full Input-Block Option, Bodyguards in Cars, Normal Animal Melee & Co-Op FPS Fix

### Categories, Customs UX, Universal Frame-Gen Fix & Community Polish (Schema v31 — `996` Active RVAs, `15,901` Catalog Entries)
- **Full Real Vehicle Classes (`23` Live `eVehicleClass` Buckets) & Weapon Categories (`6` Live `CWeaponInfoData` Buckets) (`src/trainer.rs`, `src/menu.rs`, Schema v31):**
  - Added Schema v31 `model_info_veh_class` (`eVehicleClass` 5-bit read) and `CWeaponInfoData` (`Group` / `WeaponFlags` / `WeaponType`) classification — replacing the old single `"Cars"` dump and name-regex weapon guesses!
  - Live-verified across all `327` vehicles (`Super`, `Sports`, `Sports Classics`, `Muscle`, `Coupes`, `Sedans`, `Compacts`, `SUVs`, `Off-Road`, `Motorcycles`, `Cycles`, `Vans`, `Commercial`, `Industrial`, `Utility`, `Service`, `Emergency`, `Military`, `Boats`, `Helicopters`, `Planes`, `Trains`, `Special Vehicles`, each displaying live `(N)` counts) and all `146` weapons (`Pistols & Sidearms`, `SMGs`, `Rifles & Snipers`, `Shotguns`, `Heavy & Throwables`, `Melee`).
- **Reorganized `Menyoo Customs` — 160 Named Classic Paints, Auto-Scanned Body/LSC Mods & Named Performance Upgrades (`src/menu.rs`):**
  - Named all **160 Classic Paint IDs (`0..=159`)** (e.g. `#0 Metallic Black`, `#27 Torino Red`, `#38 Sunrise Orange`, `#73 Ultra Blue`, `#120 Chrome`, `#135 Hot Pink`, `#158 Pure Gold`) with clear descriptions of Primary, Secondary, Pearlescent Sheen, and Wheel/Trim Accent slots.
  - Entering **Body & Performance Mods (LSC)** now auto-scans all vehicle slots automatically on vehicle switch with human slot names and descriptions (`Spoilers`, `Front/Rear Bumpers`, `Side Skirts`, `Exhaust`, `Roll Cage`, `Hood`, `Roof`, `Engine`, `Brakes`, `Transmission`, `Suspension`, `Armor`, `Wheels`, `Livery`, etc.).
  - Grouped **Menyoo Customs** cleanly into self-explanatory sections (**Quick Actions & Body Mods**, **Paint Jobs & Respray**, **Performance Upgrades** [`Turbo Tuning`, `Nitrous System`, `Hydraulics Kit`, `Subwoofer Audio`, `Xenon Headlights`], **Wheels, Tires & Smoke**, **Lights & Underglow Neon**, **License Plate & Windows**, **Saved Vehicles (Shareable JSON)** showing exact `menyooStuff\Vehicles\<name>.json` path, and **Advanced Dev IDs** at the bottom).
- **Master 1-Click `Reset Everything to Default (Vanilla)` & Separate `Reset Menu Config` (`src/hook.rs`, `src/menu.rs`):**
  - Added **`Reset Everything to Default (Vanilla)`** near the top of **`Settings`** and **`Misc Options`** (and searchable via `Ctrl+F`) — cleanly zeroes ALL active gameplay loops/toggles, restores Sea Level (`0.0 m` lossless restore), Gravity (`1.0x`), Time Scale (`1.0x`), Weather/Clock, Densities/LOD, Vision/PostFX, Body Morph/Scale, Animation, Vehicle multipliers/neon/opacity, and reverts transformed character models in 1 click!
  - Added a separate **`Reset Menu Config (menyooConfig.ini) to Defaults`** action right below it in **`Settings`** so users never lose custom keybinds when resetting gameplay state.
- **Universal Frame-Gen / `WM_KEYDOWN` `F7` Overlay Fix + Diagnostics (`src/lib.rs`, `proxy/src/lib.rs`):**
  - Fixed dropped `F7` toggles under borderless/launcher focus quirks or `< 8 ms` taps via lock-free swapchain `HWND` `WM_KEYDOWN(open_vk)` capture (`160 ms` deduplicated against `GetAsyncKeyState`, zero double-toggles).
  - Hardened Streamline / Frame-Gen DX12 interop (`try_unwrap_streamline_raw` on backbuffers, `ResizeBuffers1` queue refresh, outer-wrapper `IN_PRESENT` fallthrough guard) plus once-only diagnostic logging in `menyooStuff\menyoo_proxy.log`.
  - Live-verified across **6/6 configurations**: **Default**, **DLSS-FG 2x**, **FSR3-FG 2x**, **Multi-Frame-Gen 2x**, **Fullscreen**, and **Ultrawide (`dxgi_chain.dll`)**!
- **Optional `Block ALL Game Input While Menu Open` (`src/config.rs`, `src/lib.rs`, `proxy/src/lib.rs`, `src/menu.rs`):**
  - Added persisted **`Settings → Block ALL Game Input While Menu Open`** (default OFF so normal driving-while-browsing stays intact; persisted in `menyooConfig.ini` & `StartupPreset`). When ON and menu is open, blocks ALL keyboard keys, mouse buttons/deltas, and ALL controller buttons/sticks/triggers across Win32, `RawInput`, `XInput`, Sony HID, and `SDL3`/`SDL2` (including newly hooked `SDL_GetGamepadAxis`, `SDL_GetMouseState`, and `SDL_GetRelativeMouseState`).
- **Animal Attack = Normal Clean Melee Punches (`src/hook.rs`):**
  - Stripped artificial teleport-lunge, velocity launches, forced ragdoll slaps, and sleeper/grapple animations from transformed animal attacks so attacking performs clean, standard melee punches with instant movement cancel.
- **Bodyguards Automatically Ride in Cars With You (`src/hook.rs`):**
  - Active bodyguards now automatically enter free passenger seats whenever you enter a vehicle (throttled cleanly with safe no-op on full/1-seat vehicles) and resume following when you exit.
- **Criminal Profiles Fix (`src/hook.rs`, `src/menu.rs`):**
  - Fixed protagonist key resolution and widened raw temperament range (`-1000..+500`) with instant live-apply on slider/preset change and live dual-protagonist HUD readback.
- **`Disable Cinematic Slow-Mo Cams` (`src/config.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Persisted toggle in **`Player Options`** and **`Time Options`** keeping `time_scale == 1.0` whenever Menyoo Slow-Mo isn't active to prevent unwanted death/crash/shootout slow-motion cameras.
- **Continuous-Loop Stutter Micro-Caps (`src/hook.rs`):**
  - Tightened remaining single-tick peaks across `zombie_mode` (`ApplyPedDamagePack` throttled to max `1` NPC / `120` ticks -> **`0.29 ms` avg**, down from `1,834 ms` peak!), `black_hole`/`forcefield`/`mayhem_traffic` (`<= 2` ents/pass), `disable_npcs_traffic` (`1` destroy/pass), `auto_tp_wp` (`64` blips/pass), and `rainbomizer` (`32` buckets/pass).
- **`[EXPERIMENTAL]` P2P Co-Op FPS Fix + 1-Click LAN Auto-Discovery & Copy Address (`src/coop.rs`, `src/lib.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Eliminated the 30 Hz 4K nametag re-upload FPS drop (`0.00 ms` solo host; `nametags_need_redraw()` gated to `<= 10 Hz` & `> 2 px` screen motion, UDP drain capped at `8` pkts/tick).
  - Added paired IPv4 LAN + IPv6 sockets, 1-click **Copy LAN IPv4 / Global IPv6 Address** to clipboard + `menyooStuff\coop_invite.txt`, 1-click **Nearby LAN Hosts** Wi-Fi auto-discovery, 64-char join prompt cap, and clear **`[EXPERIMENTAL]`** labeling everywhere.
- **Language Packs Updated to `553` Strings Each (`config/languages/{pt-BR,fr-FR,es-ES}.json`):**
  - Added `+99` new `v3.1.2` translations (all 27 vehicle classes, 7 weapon categories, reorganized Customs headings, Vanilla Reset, Block All Input, Disable Slow-Mo Cams, and `[EXPERIMENTAL]` Co-Op labels) with 100% 3-way parity.

---

## v3.1.1 — Massive Stutter & Frame-Time Overhaul, Direct In-VM Story Mission Replay Launcher (`144 / 145`), True World-Flooding Sea Level, Universal SDL3/DualSense Phone-Bleed Fix, Live License Plate Editor, Global Search (`Ctrl+F`), Instant Pocket Cash & Community Stability Fixes

### Performance, Stutter & Stability Overhaul (Schema v30 — `977` Active RVAs, `15,901` Catalog Entries)
- **Massive Frame-Time & Stutter Elimination (`src/trainer.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Added a thread-local **1,024-entry direct-mapped 64 KiB page validity cache** with monotonic epoch invalidation (`FastSafeReader` / `is_readable_range` / `is_writable_range`), eliminating `>99.5%` of scattered per-entity `VirtualQuery` syscalls, plus **15 rolling budgeted pool cursors**, staggered tick phases, zero-rebuild shader paint for Rainbow Traffic, and smart 4K overlay dirty-gating (~75% fewer idle open-menu redraws).
  - Live 4K `MENYOO_LOOP_PROFILE=1` verified speedups: **Menu Open Idle telemetry `905×` faster** (`17.2 ms -> 19 µs`, `0` spikes), **Strip World NPCs `6,592×` lower max** (`138.4 ms -> 21 µs`, `0` spikes), **Black Hole / Forcefield `2.89 s` physics stall eliminated**, **Zombie Mode / Riot `119×` faster avg** (`305.7 ms -> 2.56 ms`), **Freeze World `20.3×` lower max** (`45.0 ms -> 2.2 ms`), **Rainbow / Mayhem / Anti-Grav Traffic `4.8×–8.4×` faster**, **Closed-Menu overhead strictly `0.00 ms`**, plus a built-in zero-idle 24-slot microsecond profiler (`MENYOO_LOOP_PROFILE=1`).
- **Direct In-VM Story Mission Replay Launcher (`144 / 145` Replayable Missions) (`src/hook.rs`, `src/trainer.rs`, `src/menu.rs`):**
  - Replaced stalled UIApp Progress Menu polling with direct pause-safe **In-VM `MissionReplayService::StartReplayAsync`** invocation inside a heap-pinned RAII VM thread/GC scope guard, with multi-candidate shared-hash `mission_id` resolution (including `_PARENT` child lookup), in-memory medal pre-seeding, `720`-tick confirmation timeout for long cross-map streams, and clean native Pause-channel exit back to Free Roam (`0` crashes).
- **Spawned Cars & Motorcycles Instant Start + Lock Polarity Fix (`src/hook.rs`):**
  - Fixed the `v3.1.0` regression where newly spawned cars and motorcycles wouldn't start until manually toggling the engine Off -> On: stopped raw-setting ignition bit 2 (`m_bEngineOn`) inside `bypass_vehicle_immobilizer` (clearing strictly immobilizer/keyless bits `12, 13, 19`), and fixed inverted `veh_set_lock_flag` polarity across all 5 callers.
- **True World-Flooding Sea Level + Byte-Identical Restore (`src/hook.rs`, `src/trainer.rs`):**
  - Upgraded **Sea Level / Flood Ocean** to dynamically populate a reversible `5×5` tile-window (`2.56 km × 2.56 km`) of full-tile ocean water quads in `g_WaterManager` around the player (auto-recentering as you travel) alongside `g_water_height_offset` and outer horizon VFX water level — genuinely flooding inland streets with live 3D waves and swimming/diving buoyancy, then restoring byte-identically on Reset or `0.0 m`.
- **Instant Live Pocket Cash + Cash Account Selector (`src/hook.rs`, `src/menu.rs`):**
  - Fixed delayed "stored cash" updates and the `+1` off-by-1 HUD delta so adding cash invokes the native `CInventory` batch transaction first (crediting **exact** Pocket Cash with immediate live HUD `+$X` even from `$0` in Chapter 1!) and added a clean **`Cash Account: Pocket Cash / Wallet / Family Savings`** selector in **`Player Options → Cash & Bank`**.
- **Strip All Clothes Base-Body Guard + Clothing Part Saver / 1-Click Exact NPC Outfit Swap (`src/hook.rs`, `src/menu.rs`):**
  - Fixed the `v3.1.0` floating-head regression on **Strip All Clothes** (restoring clean outer-layer strip with protected base-body guards for both protagonists and single-layer NPC models).
  - Fixed 4 root causes in **Clothing Part Saver / Outfit Swap**: removed forced `0x0f` LOD3 lock with automatic LOD fallback (`0x0f -> 0x07 -> 0x03 -> 0x01`), fixed variation hash probing, added additive stacked equipping (`EquipMetaPedItemStacked`), and added **`Take Nearest NPC's Outfit (Exact 1:1 Swap)`**, **`Take Nearest NPC's Full Look (Keep Protag Rig)`**, and **`Clear Old Clothes on Full Apply`**.
- **Natural Gym & Body Shape Proportions (`src/hook.rs`, `src/trainer.rs`, `src/menu.rs`):**
  - Recalibrated torso/limb skeleton multipliers, Fat/Muscle slider ranges, `Gym Lv. 1–5` morph curves, and all 6 body shape presets (`Slim`, `Athletic`, `Shredded`, `Bodybuilder`, `Heavy`, `Powerlifter`) to natural anatomical proportions (no more stick-figure, hulk, or sumo distortion).
- **Universal Input Isolation (Phone-Bleed & PS5 DualSense Fix) + Full 95-Char Symbol Typing & `Ctrl+V` Paste (`src/lib.rs`, `proxy/src/lib.rs`):**
  - Installed early loader-lock-safe IAT + dynamic `GetProcAddress` hooks covering **`SDL3.dll` / `SDL2.dll`** (`SDL_GetGamepadButton`, `SDL_PollEvent`, `SDL_PeepEvents`, `SDL_GetKeyboardState`), **`GetRawInputBuffer` / `GetRawInputData`** (all 5 Sony DualSense/DS4 USB & Bluetooth HID report formats), **`HidP_GetUsages`**, and **XInput** — suppressing D-Pad + `A`/`Cross` + `B`/`Circle` (`0x300F`) with a clean post-close release latch so navigating Menyoo NEVER opens your phone or punches in-game, and idle virtual XInput pads never block DualSense!
  - Added full 95-character printable ASCII typing via **`ToUnicodeEx`** (supporting Shift, CapsLock, AltGr, EU/UK/BR/JP layouts, `: [ ] . - _ /` for IPv6 addresses) + **`Ctrl + V` Windows Clipboard paste** into all text prompts!
- **Live Vehicle License Plate Editor, Global Menu Search (`Ctrl+F`), `No Hit Reactions`, `Tap R3` Voice, 28 Combat Stances & Restart Preset Restore:**
  - **Live Front & Rear License Plate Editor (`Menyoo Customs`):** Set custom auto-centered 8-character plate text (`A–Z`, `0–9`, space) or randomize live with zero random trailing chars and automatic Saved Vehicle persistence.
  - **Global Menu Search (`Main Menu → Search Menu Options... [Ctrl+F]`):** Zero-idle search across all 74 submenus jumping straight to the matching option (`F` suppressed while holding `Ctrl` so you never exit your car!).
  - **`No Hit Reactions (Unflinchable)` (`Player Options`):** Persisted toggle applying 12 verified hit-reaction/flinch/stagger immunity flags.
  - **`Tap R3 for Random Voice (NPC/Animal)` + Skin Changer `F`/`Triangle`/`Square` Fix:** Default-ON R3 vocalization hotkey when menu is closed, and restricted **Auto-Bind Animal Attack (`LMB / R / RT / B`)** strictly to Animal Mode so human NPC skins never hijack `F` / `Triangle` / `Square`!
  - **Saved Presets & Config Auto-Restore on Restart:** Boot restore now triggers reliably after hook init & live ped spawn even while the menu stays closed (`0.00 ms` idle once applied), with 28 additional saved gameplay toggles.
  - **28 Verified Combat Stances (`141` Total Animations, `15,901` Entries):** Added a dedicated **`Combat Stances`** category inside **`Animation Player`** (6 Male Lead, 6 Female Lead, 7 Boxing/Guard/Close Melee, 5 Weapon/Tactical, 4 Boxing/Kickboxing Strikes & Fight Taunts).
- **Installer, Proxy Chaining, Plugin Guide & Language Pack Upgrades (`scripts/install.ps1`, `scripts/package-release.ps1`, `proxy/src/lib.rs`, `README.md`, `config/languages/*.json`):**
  - Hardened `dxgi.dll` CWD independence (`GetModuleFileNameW` + `VirtualQuery` fallback) and **`dxgi_chain.dll` self-forwarder recursion protection**.
  - Upgraded `Install-Menyoo.cmd` / `scripts/install.ps1` with **25× faster (`~1.1 s`) DX12 `.exe` & `\bin\` auto-detection** (Static + Delay-Load PE imports), parent-folder redirect hints, **`ultrawide\dxgi.dll` conflict detection with 1-key `dxgi_chain.dll` chaining / disable & clean uninstall restore**, automatic `rvas.json` Schema v30 version upgrades, and exact `menyoo_proxy.log` path printout.
  - Added a **30-second beginner Plugins & `.ms` Scripts guide** (Notepad `.ms` scripts + Rust SDK v2 + 25-line C/C++ DLL template) in `README.md` and `menyooStuff\plugins\README.txt`, and expanded **`pt-BR`**, **`fr-FR`**, and **`es-ES`** language packs to **`454` strings each** (`+83` new translations, 100% 3-way parity).

---

## v3.1.0 — Wear Any Character Appearance, 100% Named NPCs (`2,714 / 2,714`), Animal Jumping, 5-Layer Vehicle Unlock, FreeCam Mouse-Look, Custom Map Pins, Full Base-Body Strip & True 6-Star Wanted

### 8 Community-Requested Features & Fixes (Schema v28 — `923` Active RVAs, `15,873` Catalog Entries)
- **Wear Any Character Appearance (Keep Protagonist Animations, Melee, Shops & Cutscenes) (`src/hook.rs`, `src/menu.rs`):**
  - Cleanroom MIT reimplementation of appearance-level MetaPed swapping (inspired by and crediting the community `vicky-mod` technical write-up) using **zero-trampoline 5-byte `0xE8` callsite hooks** across all `10` verified dress/factory/session-reset callsites plus a **100% non-blocking async donor MetaPed streaming state machine** (`get_model_look_appearance` -> async stream request -> outfit pin/LOD/token gate -> `dress_existing_ped` with safe non-null callbacks & automatic stream-request destructor cleanup).
  - Adds **Wear Appearance Mode (Keep Protag Rig)**, **Appearance Outfit Variant (`0..7`)** live hair/outfit cycling, and **Revert Character Appearance** (cleanly restoring original protagonist & all 10 callsites) directly inside **`Player Options → Skin / Model Changer`**.
- **100% Named NPC Catalog (`2,714 / 2,714` Peds, `0` False `"Player"` Labels) (`src/names.rs`, `src/trainer.rs`, Release `names.json`):**
  - Expanded external Schema v6 `names.json` from `1,026 -> 2,714` unique, searchable ped names (`15,873` grand total entries across 12 sections; `1,762` exact 64-bit verified models [`+736` newly resolved] + `952` engine-metadata classified NPCs), including **`148` searchable Law / SWAT / Tactical / Police NPCs (`50` female)** with **`0` false `"Player"` labels** on non-protagonists.
  - Hardened `names::is_generic_ped_name` to strip `~x~` inline format tags and reject `"Player 1"` / `"Player Ped"` / `"Player Character"` / `"player_*"` / `"Pedestrian"` variants while preserving descriptive names (such as `"Tennis Player"`), added `names::format_unnamed_ped_fallback`, and removed inline binary-noise vehicle-name reads from ped model scanning.
- **Animal Jumping (`Spacebar / A / Cross` + `Jump Now`) (`src/hook.rs`, `src/menu.rs`, `src/config.rs`):**
  - Added default-ON land-animal jump boost (**Animal Jump**) with smooth parabolic ground-detach lift (`Spacebar`, XInput `A`, PlayStation `Cross`) plus a manual **Jump Now** action inside **`Player Options → Play As Animals`**.
- **5-Layer Owned & Locked Vehicle Entry Unlock (`src/hook.rs`, `src/menu.rs`):**
  - Upgraded `bypass_vehicle_immobilizer` to clear all **5 verified entry-rejection gates** — door locks + 64-bit reason/override bitsets, exclusive driver & seat-manager lock flags, vehicle variation & entry-state bits, keyless/ignition flags, and tracker flags — automatically on normal spawned vehicles and on current + nearby (`14 m`) vehicles when unlocking.
- **FreeCam Mouse-Look (`0.00 ms` Idle) (`src/hook.rs`, `src/menu.rs`, `src/config.rs`):**
  - Added foreground mouse-orbit yaw & pitch control (**FreeCam Mouse-Look**) with configurable **FreeCam Mouse Sensitivity (`0.2x–3.0x`)** for Detached Photo/Drone FreeCam and No-Clip FreeCam (`0.00 ms` overhead when OFF).
- **Pause-Map `ADD MARKER (X)` Custom Pin Teleport (`src/trainer.rs`):**
  - Added a 100% read-only `FastSafeReader` Swiss-table walker (`g_map_marker_mgr`) wired into the active waypoint priority chain so BOTH **`SET DESTINATION (A)`** AND **`ADD MARKER (X)`** green star pins resolve live and teleport accurately (`0.00 m` XY error).
- **Complete Base-Body Strip (`src/hook.rs`, `src/menu.rs`):**
  - Upgraded **Strip All Clothes** to remove all non-base wearable categories and re-equip full unmasked base-body upper, lower, and detail items so cut-down under-clothing meshes never remain.
- **True 6-Star Max Wanted Escalation (`src/hook.rs`):**
  - Fixed the 5-star cap by updating `max_wanted_level` and `max_wanted_points` via `set_max_wanted_level(6)` before applying 6-star wanted level (cleanly restoring `5` on reset to `0`).
- **Schema v28 (`923` Active External RVAs) & Language Pack Update (`371` Strings):**
  - Upgraded `config/rvas.example.json` (`0` non-zero in git) and bundled Release `rvas.json` to Schema **v28** (`+83` additive keys across globals, offsets, hooks & functions; `923` active) and added all 7 new `v3.1.0` UI strings to **`pt-BR`**, **`fr-FR`**, and **`es-ES`** (`371` strings each).

---

## v3.0.1 — Real Pause-Map Pins & Live FOW Unlock, Crash-Free Animal/NPC Melee + Real Health Damage, 64 Live `LocoController` Styles, Visible 3D Backpacks & Pause-Safe Missions

### Verified Community Bug Fixes & Upgrades (Schema v27 — `841` Active RVAs)
- **Real Pause-Map Destination & Map Pin Teleport Fix (`src/trainer.rs`, `src/hook.rs`, `src/menu.rs`):**
  - Expanded the waypoint resolver to an **8-source priority chain** adding `map_marker_active_id`, `map_pin_alt_active`, and GPS Route Slot 1 alongside `CBlip +0x20` — user-placed Pause-Menu destination pins (`SET DESTINATION`) now display live coordinates in `Active Waypoint` (never stuck on `None`) and teleport accurately (`0.00 m` XY error).
- **Live Pause Menu Map Fog of War Unlock (`src/hook.rs`, `src/menu.rs`):**
  - Added a self-validating **`pause_safe_tick_callsite`** hook alongside direct `g_fow_mgr` render-gate and per-layer revealed-flag updates so **Reveal Entire Map (No Fog of War)** wipes Fog of War **live while viewing the open Pause Menu Map** and restores cleanly on toggle OFF.
- **Animal & NPC Melee/Bite Crash Fixed + Real `CHealthComponent` Damage & Ragdoll + 3-Tier Animal Vocalizations (`src/hook.rs`):**
  - Fixed the `is_ped_dead_safe` `ent_id: u32` ABI crash when triggering **Bite / Charge Nearest Target** or pressing the **`B`** attack hotkey while transformed.
  - Upgraded transformed melee/bite attacks to direct `task_put_ped_into_melee` + smooth physical pounce lunge + verified 3-arg **`CHealthComponent::SetCurrentHealth`** (`+0x40 cur / +0x38 max`, applying real live engine health drops: `-60 HP` animal bite / `-45 HP` human melee + NM ragdoll) + **3-tier universal animal vocalization** across all species.
- **Real `LocoController` Movement Style Engine (`64` Live Styles) (`src/hook.rs`, `src/menu.rs`):**
  - Replaced facial-data clipset calls with the real locomotion blackboard API (`set_ped_movement_style` / `reset_ped_movement_style` / `get_ped_movement_style`) and live archetype-validated style enumeration (`64` live styles, clean `0 -> active -> 0` apply/reset).
- **Visible Dual-Layer 3D Backpack & Duffel Carry Bags (`src/hook.rs`, `src/menu.rs`):**
  - Replaced the placeholder scuba tank mesh with authentic dual-layer fabric backpack/duffel shoulder straps plus visible 3D sling backpack body, 5-category atomic removal (zero leftover straps or bags), and an async inventory GUID poller.
- **Pause-Safe Mission Launcher (`src/hook.rs`, `src/menu.rs`):**
  - Routed Progress UIApp DeepLink cleanup through `pause_safe_tick_callsite` to prevent pause freezes, verified direct 0-arg standalone script launching (`tid != 0`), and clearly labeled Story Recap vs Standalone Scripts in the UI.
- **No More Stuck Black Bars (`src/config.rs`, `src/menu.rs`):**
  - Prevented `cinematic_bars` from persisting across game restarts, and fixed **Golden Hour Mode** so toggling ON/OFF restores cleanly.
- **Schema v27 (`843` Core / `877` Total Keys, `841` Active):**
  - Upgraded `config/rvas.example.json` (`0` non-zero in git) and bundled Release `rvas.json` to Schema **v27** (`199` globals, `106` offsets, `100` hooks, `438` functions + `34` `veh_mod_categories`).

---

## v3.0.0 — TRUE Rainbomizer v2, P2P IPv6 Co-Op, Plugin SDK v2, Embedded Scripts, Language Packs & Major Community Fixes

### New Features
- **TRUE Rainbomizer v2 (`Main Menu → TRUE Rainbomizer` & `Misc Options`, `src/hook.rs`, `src/menu.rs`):**
  - **Zero-RAM, Mission-Safe Ambient Hooks:** Self-validating 5-byte `call rel32` trampolines across `4/4` ambient vehicle population callsites and `4/4` ambient pedestrian/driver callsites — skipping mission (`type=7`) and cheat (`type=9`) vehicles, drawing from live loaded model pools, and restoring exact original 5-byte instructions cleanly on toggle-OFF and shutdown.
  - **RAM-Safe Wild Pre-Streamer (`<= 2` Pins):** When **Include Boats & Aircraft** or **Include Animals** is enabled, rotates up to `2` async-streamed wild models (`strRequest`) per kind so boats, aircraft, and wildlife enter the loaded pool and spawn directly on city streets (auto-releasing pins on rotation, toggle-OFF, and unload).
  - **1-for-1 In-Place Street Replacement:** Added **In-Place World Swap (Continuous)** toggle and **Randomize Current Street Now** button to replace already-spawned nearby ambient vehicles & pedestrians 1-for-1 at their exact transform without deleting the player's vehicle, mission entities, or bodyguards, plus optional **Randomize Ambient Traffic Colors**.
- **Experimental IPv6 / UDP P2P Free-Roam Co-Op (`Main Menu → Online (P2P Co-Op)`, `src/coop.rs`, `src/render.rs`, `src/config.rs`):**
  - Pure `std::net::UdpSocket` (zero external dependencies) binding dual-stack `[::]:7788` (with automatic IPv4 `0.0.0.0:7788` fallback), compact 96-byte `MYCP` binary packets at 20 Hz, `<= 8` synced peers, smooth dead-reckoning interpolation, 5-second timeout, and **`0.00 ms` overhead / zero sockets open** when Offline.
  - Includes **Host Lobby** (auto-detecting local routable `[IPv6]:port`), **Join Lobby** (`TextPromptKind::CoopJoinAddr`), **Leave / Stop Lobby** (clean `Bye` + remote proxy despawn), **Empty World (No Traffic / NPCs)** toggle, **Sync Time & Weather from Host**, **Teleport to Peer**, floating **3D Peer Nametags** (glass-pill badges with status dot, `[CAR]` indicator & distance), and **Loopback Test Peer (`[::1]` IPv6)** for solo local verification.
- **Plugin SDK v2 (`API_VERSION = 2`, 100% v1 Backwards-Compatible) & Embedded `.ms` Script Runner (`src/plugins.rs`, `src/scripts.rs`, `crates/menyoo-plugin-sdk`, `examples/hello-plugin`):**
  - Appended 10 SDK v2 C-ABI callbacks after v1's 14 fields: `register_child_submenu`, `spawn_vehicle`, `spawn_ped`, `give_item`, `equip_wardrobe_item`, `set_weather`, `set_time`, `set_time_scale`, `draw_overlay_rect`, and `draw_overlay_text` (non-stacking per-tick 2D HUD queue rendered in `src/render.rs`, `0.00 ms` when empty), plus updated `examples/hello-plugin` v2.0.0 (`"SDK v2 Live Toys"` nested submenu + optional 2D HUD badge).
  - Built zero-compile pure-Rust macro runner (`Main Menu → Scripts & Macros`, `menyooStuff/scripts/*.ms` & `*.txt`) supporting `notify`, `wait`, `teleport`, `spawn_vehicle`, `spawn_ped`, `give_item`, `equip_item`, `set_weather`, `set_time`, `set_time_scale`, `god_mode`, `never_wanted`, `rainbomizer_traffic`, `rainbomizer_peds`, and nested `repeat <N> ... end` (`0.00 ms` idle; ships with `demo_stunt_boost.ms` & `scripts/README.txt`).
- **Community Multi-Language Packs (`src/i18n.rs`, `src/render.rs`, `Settings → Menu Language`, `menyooStuff/languages/*.json`):**
  - Zero-dependency BOM-safe UTF-8 JSON language loader with **`0.00 ms` atomic English fast path** (`Cow::Borrowed`), live `Ctrl+F7` hot-reload, UTF-8 char-safe ellipsis fitting, and 3 bundled cleanroom starter packs (**Português (BR) `pt-BR.json`**, **Français `fr-FR.json`**, **Español `es-ES.json`** — `364` strings each + `languages/README.txt`).
- **Object Spooner 6-DOF Attachments & Stunt Maps (`Object Spooner → Stunt Maps & Builds`, `menyooStuff/Maps/*.json`):**
  - Expanded attachment offset range (`-10..+10 m` X/Y/Z + Pitch/Roll/Yaw), Quick-Attach Presets (**Ramp Bumper**, **Roof Mount**, **Player Hat**, **Player Carry**), **Detach Last** / **Detach All**, and JSON Stunt Map Save/Load/Delete backed by an async `VecDeque` (`PENDING_PROP_LOCATE`) tracking queue restoring full transforms, freeze/collision/alpha, and attachments cleanly.
- **NPC & Animal Melee/Bite Attacks, 3-Engine Real Voices & Keep Weapons on Model Change (`src/hook.rs`, `src/menu.rs`, `src/config.rs`):**
  - Auto-syncs each swapped ped/animal's species `DefaultUnarmedWeapon` via scrThread-free inventory/7-arg equip paths and adds **Attack / Bite Nearest Target** + **Auto-Bind Attack Key (NPC/Animal)** (`F` / `B` / animal `LMB`/`RT`) with automatic task release.
  - Wired all 3 real audio engines: **Human Ambient Speech** (`Greet`, `Friendly Greet`, `Taunt`, `Curse`, `Cheer`, `Thanks`, `Shocked`, `Insult`, `Bye`), **129-Species Animal Vocalizations** (species-matched `bark` / `roar` / `growl` / `hiss` / `attack` / `call` / `warning` / `squawk` / `purr` / `scream` / `snort` / `idle` / `pain`), and **`PLAY_PAIN` (`0..=13`)**.
  - Added **Keep Weapons on Model Change** (`[gameplay] keep_weapons_on_model_change = true`) preserving carried/equipped weapons and ammo across character swaps.
- **True Gym Fat / Muscle / Cardio / Focus Levels (`1–5`), 9 Functional Carry Bags, Reveal Entire Map & Movement Animation Style (`src/hook.rs`, `src/menu.rs`, `src/config.rs`):**
  - Exposed explicit **Gym Fat / Weight**, **Muscle / Strength**, **Cardio**, and **Focus** (`1..=5`) + **Max All Gym Stats (Lv. 5)** dual-syncing current-level stats, max-attribute bars, MetaPed body morphs, and full metabolism.
  - Added all **9 verified functional item-carrying containers** (**Backpack**, **Duffel Bag**, **Stash Bag**, **Explosives Bag**, **Tote Bag**, **Briefcase**, **Cooler**, **Supply Crate**, **Wallet**) + **Remove / Unequip Carry Bag** inside `Wardrobe` & `Inventory`.
  - Added **Reveal Entire Map (No Fog of War)** toggle (persisted in `[world] reveal_full_map` & Startup Presets) + **Reset Map Fog of War** in `Teleport` & `Weather`.
  - Added **Movement Animation Style** (`Default`, `Male Lead`, `Female Lead`, `Generic Male`, `Generic Female`) via main-thread-safe async clipset loading and 3-step clean reset.

### Bug Fixes & Schema v23 (`678` Keys)
- **Fixed Teleport to Waypoint & Map Pins (`src/trainer.rs`, `src/menu.rs`):** Fixed `CBlip` coordinate offset (`+0x90 -> +0x20`), `eBlipState` (`+0xc1 > 3`) + route-flag (`0x0400`) + pool occupancy mask checks, and implemented a 7-priority waypoint/pin/GPS resolver with clear status toasts.
- **Fixed Mission Selector Glitching (`src/hook.rs`, `src/menu.rs`):** Implemented a 5-stage `MissionUiReplayStage` state machine (clean UIApp open -> subscriber wait -> retried event dispatch -> clean close), filtered unsafe daemon/UI/debug script names from direct launch, and tracked spawned threads for clean `terminate_script_thread` abort.
- **Fixed Dark Outfit & Wardrobe Textures (`src/hook.rs`):** Forced HD LOD3 (`0x0f`) on local player outfits (`arg5 = 2`) and wardrobe handles, and replaced hardcoded default fallbacks with stack-backed `metaped_get_variations` (`vars[0]` auto-swatch + live variation cycling).
- **Schema v23 (`678` Keys):** Updated `config/rvas.example.json` to Schema v23 (`678` keys, `0` non-zero in git) alongside bundled Release `rvas.json` & Schema v6 `names.json` (`14,185` entries).

---

## v2.9.0 — Saved Outfits & Garage, Dynamic LSC Mods, Fun Guns & Rapid Fire, 152-Location Atlas, Slow-Mo/Dolly Cam, Hair Colors & Texture Variants

### New Features
- **Saved Custom Outfits & Saved Vehicle Garage (`menyooStuff/Outfits/*.json` & `menyooStuff/Vehicles/*.json`):**
  - Added **`SubmenuId::SavedOutfits`** (under `Wardrobe`) saving & reloading full live outfits (base outfit handle, ped type, stacked MetaPed `(item_hash, var_hash)` pairs, body fat/muscle/height/scale, and all granular body morphs) with 1-click Save, Load, and Delete Mode.
  - Upgraded **`SubmenuId::SavedVehicles`** (under `Vehicle Options`, with new cleanroom SDF `MenuIcon::Garage`) to persist & replay custom vehicle builds including applied LSC `mod_items`, paint preset/RGB, window tint, neon channels/RGB, driving style, grip multiplier, clone-key bypass, and tracker-disable state.
- **Dynamic LSC Visual Vehicle Mods, Window Tint, Neon & Native Wash (`Vehicle Options → Dynamic LSC Vehicle Mods`):**
  - Added **`SubmenuId::VehicleLscMods`** dynamically enumerating live available MetaVehicle mod categories and items on any current vehicle (`34` decoded mod categories including Spoilers, Bumpers, Hoods, Exhausts, Skirts, Roofs, Grilles, Rims, Wheels, Tyres, Windows, Liveries, Plate Frames, Engine, Brakes, Suspension, Transmission) with 1-click **`Max Out Vehicle (LSC Full Upgrade)`**, calibrated **Window Tint** presets (`0% / 30% / 55% / 90% / 100%`), **Neon Underglow** channels & RGB tint, **Headlights / Highbeams**, and **Native Vehicle Wash**.
- **22 Fun Gun Mods, Sync 3D WorldProbe Raycast, Engine Rapid Fire & One-Hit Kill (`Weapon Options → Fun Gun Mods`):**
  - Added **`SubmenuId::WeaponFunMods`** powered by synchronous 3D `WorldProbe` raycasting for exact bullet-impact coordinates, upgrading Teleport, Explosive, Airstrike, and Delete Guns and adding **4 new Fun Guns** (`22` total: World Fire Impact, Lightning Strike, Water Hydrant, Firework) plus a 69-tag explosion selector and instant entity extinguish.
  - Added **Engine Rapid Fire** (live `CWeaponInfo` fire-rate override with exact original-value save & clean restore on toggle-OFF and unload), **One-Hit Kill (`1000.0x` damage multiplier)** with clean restore on OFF, and instant weapon refill.
- **Custom Teleport Bookmarks & 152-Location World Atlas (`Teleport & Waypoints → Bookmarks & World Atlas`):**
  - Added **`SubmenuId::TeleportBookmarks`** (with new cleanroom SDF `MenuIcon::Bookmark`) supporting persistent user bookmarks in `menyooStuff/teleports.json` (Save Current Spot, Teleport, Delete Mode) alongside a **152-location verified World Atlas** loaded dynamically from external Schema v6 `names.json` across `11` categories (Gyms & Fitness, Vehicle Fences & Chop Shops, Customs & Mod Shops, Nightlife, Safehouses & Motels, Scenic Views & Rooftops, Airports, Military & Law Enforcement, Islands & Yachts, Gun Stores & Ranges, and Landmarks & Secrets).
- **True `SET_TIME_SCALE` (`0.10x–2.00x`), Cinema FreeCam Roll, Keyframe Dolly Cam & Wave Survival Arena (`Time Options`, `Camera / Photo Studio`, `Misc`):**
  - Implemented true engine **Slow-Mo (`0.10x–1.00x`) & Fast-Mo (`1.00x–2.00x`)** time-scale control (`world_set_wind_or_scale` + min/max combiner mode, verified live readback, clean `1.00x` restore on unload) and fixed a latent bug where weather intensity adjustments touched time scale.
  - Added **Cinema FreeCam Roll** (`-45°..+45°` via slider or live `Q`/`E`, `LB`/`RB`, `L1`/`R1` with `0.00 ms` closed-menu overhead and toggle-chord protection), widened **Vertical FOV (`20°–115°`)**, **Multi-Point Keyframe Dolly Cam** (cubic ease-in-out path playback, duration, loop, clear; new SDF `MenuIcon::Cinema`), and **Wave Survival Arena** (strictly bounded `<= 6` simultaneous hostiles, escalating wave counter, clean Stop & Despawn).
- **322 Native Hair Colors & Clothing Texture Variant Cycling (`Wardrobe`):**
  - Added **`322` unisex native `haircolor` items** (`slot = "haircolor"`, `grooming = true`, organized across 8 color families: Black, Brunette, Blonde, Fair, Redhead, Grey, Bleached, Dyed) equippable through the native MetaPed pipeline.
  - Added live MetaPed variation enumeration (`metaped_lookup_item` + parent walk) with a **Last Equipped Texture/Color Variant (`#i / N`)** selector and 1-click **Cycle / Randomize Equipped Outfit Textures** — fixing dark default fallbacks on equipped clothing and outfits.
- **Object Spooner Native Entity Attach & Detach (`Object Spooner`):**
  - Added native `ATTACH_ENTITY_TO_ENTITY` (attach props to Player or Vehicle) and `DETACH_ENTITY` controls directly in `Object Spooner`.
- **Schema v21 (`625` Keys), Schema v6 `names.json` (`14,185` Entries) & 23 SDF Icons:**
  - Upgraded `config/rvas.example.json` to Schema v21 (`142` globals, `85` offsets, `17` hooks, `347` functions + `34` `veh_mod_categories` = `625` keys; `0` non-zero in git) and `config/names.example.json` to Schema v6 (backwards-compatible with v1–v5, adding `locations`; `14,185` verified entries bundled in Release ZIP), plus 3 new analytical cleanroom SDF vector icons (`Garage`, `Cinema`, `Bookmark` -> `23` total).

---

## v2.8.0 — Native PS5 DualSense & Glyphs, Multi-Fork Proxy, Startup Presets, Tracker Removal, 241 Inventory Items, Gender Wardrobe Stacking & 3D Ghost Preview

### New Features
- **Native PS5 DualSense / PS4 DualShock / DirectInput Support + Analytical Vector PlayStation Prompts (`src/lib.rs`, `src/render.rs`, `src/config.rs`, `src/menu.rs`, `proxy/src/lib.rs`):**
  - Added a zero-dependency dynamic `winmm.dll` (`joyGetPosEx` + `joyGetDevCapsW`) controller poller with **1 Hz disconnected backoff** (`0.00 ms` idle for KB+M; 125 Hz when connected) that works natively over **both USB and Bluetooth** without DS4Windows, auto-detecting PlayStation controllers (DualSense, DualSense Edge, DS4) alongside XInput and generic DirectInput pads (`R1 + D-Pad Left` toggles menu, `✕` Select, `◯` Back, `L1`/`R1` Page, Left Stick FreeCam/NoClip).
  - Added analytical SDF vector PlayStation button badges (**Blue `✕`**, **Coral `◯`**, **Pink `▢`**, **Mint `△`**, **`R1 + ◀ TOGGLE`**, **`L1 / R1`**) with zero font dependency plus a **`Settings → Controller Prompts`** override (`Auto / XInput / PlayStation (PS5)` persisted in `[controls] controller_glyphs`).
  - Added native `hid.dll` (`HidP_GetUsageValue` / `HidP_GetUsages`) IAT hooks in `proxy/src/lib.rs` giving PlayStation controllers the exact same D-Pad-only & search-modal game isolation as XInput.
  - **Fixed Stationary Mouse-Over-Menu Controller Conflict:** Gated mouse-hover row selection strictly on `>= 2 px` cursor motion so a stationary mouse cursor parked over the menu never steals focus from D-Pad or arrow-key navigation.
- **Multi-Fork / Interposer / Frame-Gen Proxy Hardening (`proxy/src/lib.rs`, `src/lib.rs`):**
  - Patched swapchain `Present`, `Present1`, `ResizeBuffers`, and `ResizeBuffers1` slots across **all distinct COM wrapper / tear-off vtables** (`IDXGISwapChain`, `IDXGISwapChain1`, `IDXGISwapChain3`) and registered all COM interface aliases; extended factory hooking to cover both `IDXGIFactory2` and `IDXGIFactory4`.
  - Added optional dynamic Streamline interposer native-interface unwrapping (`slGetNativeInterface`) with a single-context `GetDevice`-verified fallback, fast `O(1)` preferred base detection + PE-header-stripped fallback, and one-time diagnostic `menyoo_proxy.log` reporting for Streamline, FSR 3 Frame-Gen, D3D12 Agility SDK, and Vulkan layers.
- **Save & Auto-Restore Startup Presets (`Settings` & `Misc Options`, `menyooStuff/startup_preset.ini`):**
  - Added **`Save Current Preset for Next Start`**, **`Load Saved Preset Now`**, **`Auto-Apply Preset on Game Start`** (`[startup_preset] auto_apply`), and **`Clear Saved Preset`**.
  - Persists & auto-applies RAM/performance settings (LOD Scale, Ped/Vehicle Population Density, Disable Traffic/Ambient NPCs, Weather/Time Lock, FOV, Vision Preset, SSAO) and safe cheats (God Mode, Never Wanted, Unlimited Stamina, No Ragdoll, Disable Clone-Key Lock, Disable Vehicle Tracker, Infinite Ammo, Never Reload, Vehicle God Mode, Super Speed/Jump, Scale/Height, Relationship & Temperament Locks) once the local player ped is live — strictly excluding Chaos Randomizer, Zombie Mode, and FreeCam from auto-boot.
- **Vehicle Tracker Removal / Sellable Cars (`Vehicle Options`):**
  - Added 1-click **`Disable Vehicle Tracker (Sellable)`**, always-on **`Auto-Disable Vehicle Trackers`** toggle (also supported by Startup Presets), and live tracker status readback — executing a 2-layer clean removal that strips the installed tracker mod item and sets the component's blocked/cleared state so tracked vehicles can be sold cleanly.
- **241-Item Inventory, Drugs, Buffs & Tools Spawner (`Player Options → Inventory & Consumables` & `Main Menu`):**
  - Added a dedicated **`Inventory & Consumables`** submenu (with new 20th cleanroom SDF vector icon `MenuIcon::Inventory`, slot `"inventory"`) powered by external Schema v5 `names.json` (`241` verified items across `15` categories: Medical & Buffs, Drugs & Smokes, Drugs & Narcotics, Food & Snacks, Drinks & Energy, Alcohol, Tools & Heist Gear, Fishing Lures, Bags & Containers, Valuables & Cash/Tech, Contraband, Throwables, Ammo Packs, Documents).
  - Includes category filtering, live Search (`TextPromptKind::InventorySearch`), quantity cycler (`x1 / x5 / x10 / x25 / x50`), 1-click **`Give Buffs & Meds Pack`**, **`Give Tools & Heist Gear Kit`**, **`Give All in Category`**, and individual item grants.
- **Gender & Grooming-Filtered Wardrobe (`9,665` Items / `353` Outfits) + Multi-Accessory Stack Mode (`Wardrobe`):**
  - Added **`Gender Filter`** (`Auto (Current Ped)` / `Male` / `Female` / `Unisex` / `All`) across both Outfits and Clothing/Hair browsers plus **`Hairstyles & Grooming Only`** quick-filter (`735` grooming items) and **`Stack Mode (Merge Accessories)`** toggle (default ON).
  - Expanded bundled wardrobe catalog by `+1,418` newly categorized items (`755` `Shades / Glasses`, `200` duffel `Bags`, `177` `Dresses`, `152` `Underwear`, `134` `Sweatshirts` -> `9,665` total across `21` slots) with `100%` engine-verified `M`/`F`/`U` gender tags across all `9,665` items and `353` outfits.
  - Verified native additive merge flag (`1u8`) for individual accessories/clothing so stacking hats, glasses, watches, hairstyles, bags, and clothing preserves worn layers cleanly without wiping the base outfit.
- **Opt-In Crash-Safe Live 3D Ghost Vehicle Preview (`Vehicle Spawner`):**
  - Added default-OFF **`Live 3D Ghost Preview (Hover)`** toggle in `Vehicle Spawner` with a **`350 ms` hover debounce**, strictly `<= 1` active ghost entity, camera-forward hovering placement clear of the left-side menu, disabled collision (`keep_physics = 1`), zero gravity, frozen physics, translucent alpha (`160`), smooth turntable spin (`0.025 rad/tick`), and instant clean `destroy_entity` despawn on menu close, leaving `Vehicle Spawner`, toggling OFF, or spawning a real vehicle.
- **Schema v20 (`565` Fields) & Schema v5 `names.json` (`13,711` Entries):**
  - Upgraded `config/rvas.example.json` to Schema v20 (`139` globals, `75` offsets, `17` hooks, `334` functions = `565` keys; `0` non-zero in git) and `config/names.example.json` to Schema v5 (backwards-compatible with v1–v4, adding outfit `gender`, wardrobe `grooming`, and `items`; `13,711` verified entries bundled in Release ZIP).

---

## v2.7.0 — Native Rust/C-ABI Plugin Loader, `menyoo-plugin-sdk` & Hot-Reload Host

### New Features
- **Native Rust & C-ABI Plugin Host Runtime (`src/plugins.rs`, `src/lib.rs`, `src/hook.rs`, `src/config.rs`, `proxy/src/lib.rs`):**
  - Automatically scans **`menyooStuff/plugins/*.dll`** on startup (auto-creates the directory if missing; controlled by `[plugins] enabled = true` in `menyooConfig.ini`) and writes structured load/reload/error diagnostics to **`menyooStuff/plugins.log`**.
  - Calls `menyoo_plugin_init(api, out_info) -> i32`, optional main-thread `menyoo_plugin_tick()`, and optional `menyoo_plugin_shutdown()` with panic-safe unwinding and clean `FreeLibrary` lifecycle (including dynamic `DLL_PROCESS_DETACH` cleanup).
  - **`0.00 ms` Overhead When Empty:** `has_loaded_plugins()` / `tick_plugins()` short-circuit on a single relaxed atomic check when zero plugins are loaded.
  - Exposes page-validated `safe_read` / `safe_write` (`VirtualQuery`-checked so a bad plugin address can never crash the host), live `RvaTable::lookup_by_name(&str)` over all parsed `rvas.json` keys, lock-free cached `local_ped` / `current_vehicle` / `get_player_pos` world snapshots, `teleport_player`, and native in-game toast notifications (`notify`).
- **Cleanroom Plugin SDK (`crates/menyoo-plugin-sdk`):**
  - Published stable C-ABI v1 (`MENYOO_PLUGIN_API_VERSION = 1`, `#[repr(C)] MenyooPluginInfo`, `#[repr(C)] MenyooPluginApi` with all 14 host callbacks) alongside ergonomic, panic-safe Rust wrappers (`PluginContext`, `MenuHandle` with `on_action` / `on_toggle` / `on_slider` closures, and the `define_menyoo_plugin!` macro) so modders can build native DLL plugins in ~20 lines with zero raw FFI boilerplate.
- **In-Game `Main Menu → Plugins` + 19th SDF Plug Icon (`src/menu.rs`, `src/render.rs`):**
  - Added **`Plugins`** directly on the Main Menu displaying the live loaded plugin count, opening each plugin's registered submenu(s) with native **Modern Revamp** & **Classic** Actions, live ON/OFF Toggles, and Left/Right Sliders, plus **`Reload Plugins`** (live hot-reload without restarting) and **`Unload All Plugins`**.
  - Added a 19th built-in analytical cleanroom SDF vector icon (`MenuIcon::Plugins`, slot `"plugins"`, overridable via `menyooStuff/icons/plugins.png`).
- **Compilable Example Plugin Template (`examples/hello-plugin`) & Release Folder Guide (`scripts/package-release.ps1`, `scripts/install.ps1`):**
  - Included a complete `cdylib` demo plugin (`cargo build --release -p hello-plugin` -> `hello_plugin.dll`) registering `"Hello Plugin (SDK Demo)"` with live base/RVA/ped `safe_read` inspection, `+3m` Teleport API hop, Toggle (with live tick counter), and Slider controls.
  - Release packages & installer create `menyooStuff/plugins/README.txt` with quick-start instructions without pre-installing the demo DLL active into players' `plugins/` folder (and preserve any user-installed `*.dll` plugins across upgrades).

---

## v2.6.0 — Keyless Bypass, 27 Body Morphs, 1,458 Tattoos, Save-Persisted Profiles, Skip Stage, 0ms Closed FPS & 17 QA Fixes

### New Features
- **Vehicle Keyless / Immobilizer Bypass (`Vehicle Options`):**
  - **Disable Clone-Key / Immobilizer Lock** (always-on toggle + 1-click unlock for your current or nearest vehicle) so immobilized vehicles start and drive immediately.
  - Added 1-click **Grant Key Cloner & Lockpick** actions right in `Vehicle Options`.
- **Granular Body Sculptor & Tattoo Studio (`Player Options → Body, Nutrition & Profiles` & `Wardrobe`):**
  - **Granular Body Morphs (`27` Sliders):** Independent live proportion sliders across **8 anatomical regions** (bust, glutes, waist, torso, shoulders, limbs, weight & muscle axes) driving both native body morph expressions and a live **20-bone skeleton sculptor** (10 torso + 10 limb bones with `< 1 µs` cached resync) plus 1-click **`Reset All Body Morphs (0.0)`** cleanly snapping back to baseline.
  - **Tattoo Studio (`1,458` Tattoos across `140` Anatomical Slots):** Browse, filter by body region, live Search (`TextPromptKind::TattooSearch`), equip tattoos on **Player** or **Nearest NPC**, and 1-click atomic **`Remove ALL Tattoos`** across all `140` catalog slots in a single pass.
- **Pause-Menu Mission Stage Controls (`Misc Options → Mission Launcher`):**
  - Added official Pause-Menu event triggers for **`Skip Stage`**, **`Restart Stage`**, **`Restart Mission`**, and **`Quit Mission`**, plus fixed free-roam **`Abort Active Mission`** thread-hash matching.
- **Save-Persisted Relationship & Criminal Profiles (`Player Options → Body, Nutrition & Profiles`):**
  - Direct live reads & writes against the save-persisted Relationship & Temperament manager: **Relationship Tier (`1/4–4/4`)**, **`Frosty (Broken)`** toggle, and native **Relationship Lock**, plus **Criminal Temperament Profile** presets, raw score slider, and native **Temperament Lock** — strictly zero lifetime save-stat clobbering (`0 / 3,261` lifetime stats touched).
- **Schema v19 (`559` Fields / `542` Non-Hook Keys) & Schema v4 `names.json` (`12,052` Entries):**
  - Updated `config/rvas.example.json` to Schema v19 (`138` globals, `73` offsets, `17` hooks, `331` functions = **`559`** keys; zero non-zero values in git) and `config/names.example.json` to Schema v4 (backwards-compatible with v1–v3, adding `body_morphs` and `tattoos`; **`12,052`** verified entries bundled in Release ZIP).

### Performance, Zero-Hitch Catalogs & Wardrobe Stability
- **4-Slot Ring-Buffered Partial `D3D12_BOX` Uploader & Cached Modern UI Renderer (`src/gpu.rs`, `src/render.rs`):**
  - Replaced single-buffer full-1080p uploads with a **4-slot ring buffer (`UPLOAD_RING = 4`)** and tight `D3D12_BOX` partial `CopyTextureRegion` driven by exact per-frame dirty-rect tracking & selective clear — cutting upload bandwidth by **`-88.4%`** when the menu is open (`940 KB` vs `8,100 KB`) and **`-99.4%`** for HUD-only frames (`47 KB`).
  - Added bounded Win32 GDI measure (`1,024`) & color-independent glyph (`256`) LRU caches, soft-shadow mask cache, `0.15s` spin-quantized header glare cache, and static Modern UI card chrome cache — dropping warm open Modern UI CPU render time to **`0.518 ms`** and HUD-only to **`0.041 ms`**.
- **True `0.00 ms` Closed-Menu Passthrough & 1 Hz Disconnected-Gamepad Backoff (`src/lib.rs`, `src/config.rs`, `proxy/src/lib.rs`):**
  - Added `[hud] startup_toast` INI toggle (`has_visible_hud() == false` when hidden) so closed-menu frames short-circuit before touching overlay locks, GDI, or D3D12 copy commands; added 1 Hz backoff on disconnected XInput controllers so polling never wastes Present-thread time.
- **Zero-Hitch Background Serialized Catalog Worker (`src/trainer.rs`, `src/hook.rs`):**
  - Upgraded `FastSafeReader` to a single-`VirtualQuery` 4-slot L1 hot ring + `1,024`-region sorted VM cache (~30 syscalls total vs ~1,000,000+ kernel VAD locks) and unified all 7 live catalog scans onto one serialized background worker with lock-free `Present()` result draining — completely eliminating the 3–6 FPS car-rescan stall (`0%` FPS drop).
- **Wardrobe & Outfit Freeze Fixes (`src/hook.rs`, `src/menu.rs`):**
  - Fixed main-thread self-deadlock / ABBA freeze during rapid outfit switching (`< 0.05 ms` indexed outfit lookup + `IN_MAIN_TICK` re-entrancy guard), added 10-tick rapid-outfit coalescing debounce, 4-tick MetaPed streaming queue spacing + deduplication + 90-tick timeout, and visible row caps (`300` outfits / `250` wardrobe items).

### Gameplay Bug Fixes & Full 17-Bug QA Audit (`BUG-01..BUG-17`)
- **Fixed `Infinite Ammo` Endless Rifle Bolt-Cycle Bug:** Removed bogus chamber-cocking bit writes from `Infinite Ammo` (keeping only the native ped infinite-ammo flag), stopping rifles from endlessly racking the bolt instead of firing.
- **Fixed `Never Wanted` Clearing Keypads, Safes & World Prompts at 0 Stars + 1-Click Prompt Recovery:** Gated `Never Wanted` (and Zombie Apocalypse wanted suppression) strictly on `live_wanted_level > 0` so `0`-star gameplay never triggers destructive world-object/robbery-zone teardown callbacks; added toggle-OFF cleanup for sticky witness/open-carry flags and a 1-click **`Fix / Re-Enable World Prompts`** recovery action in `Player Options` & `Misc Options`.
- **Fixed `Current Level: Cardio` Sync & Concurrent `MemScanner` Reads:** Wired `Cardio Workout Level` to update both `Current Level: Cardio (1-4)` and `Stamina Max` cleanly while continuing to guard lifetime counter stats, and hardened concurrent `MemScanner` memory reads.
- **Full 17-Bug QA Sweep (`BUG-01..BUG-17`):** Fixed Player Scale bit reset across unrelated toggles (`BUG-05`), Wheel/Tire preset bounds, Animal & non-human NPC safety guards, Permanent Skin persistence & cleanup, Cross-Ped Wardrobe Transfer edge cases, Gamepad modal input lock, Live Stats `U32`/`U64` direct writes + atomic increments, Rainbow Traffic body paint application, Drive-On-Water sea-level offset alignment, NPC animation stop cleanup, Chaos cruiser occupant ejection, all 4 Modern UI text/footer/toast clipping & overlap bugs (`BUG-15`), double menu audio chimes, and live RVA diagnostic reporting.

---

## v2.5.0 — 145-Mission Async Launcher & RAM-Safe Chaos Randomizer

### New Features
- **Non-Blocking Async 145-Mission Launcher (`Misc Options → Mission Launcher`):**
  - Browse all **`145` decoded missions** loaded dynamically from external `menyooStuff/names.json` (zero hardcoded mission or chapter names in binary) with dynamic **Chapter Filter**, live **Search Missions...** (`TextPromptKind::MissionSearch`), **Launch Selected Mission**, Fisher-Yates **Launch Next Shuffled Mission** (cycles through every mission before repeating), **Abort / Terminate Active Launched Mission**, and read-only active mission status (`get_active_mission_hash`).
  - **100% Main-Thread Safe Async Launch Architecture:** Resolves live script stream indices (`126/145` exact live-verified script hashes + inline mission IDs in bundled `names.json`), requests async streaming (`str_request_set`), polls non-blocking (`stream_has_object_loaded` with bounded timeout and zero freezes), validates loaded script entrypoints under an RAII Domain-2 Script GC scope guard (`scr_gc_scope_enter` / `scr_gc_scope_exit`) for standalone zero-arg scripts while safely routing managed-context story missions through the deferred UI replay event dispatcher (`dispatch_ui_script_event`) so zero-initialized script contexts can never fault the VM, releases stream pins automatically (including on unload), and protects the main story controller thread from accidental termination.
- **RAM-Safe Chaos Randomizer (`Misc Options → Chaos Randomizer (RAM-Safe)`):**
  - Master Toggle + independent granular toggles + 1-click **`Clear Chaos Vehicles & Reset Randomizer`**:
    - **`Random Street Vehicles (Cars / Boats / Planes + Paint)`:** Throttled ambient spawner (`60..240` ticks) spawning random vehicles from **every live vehicle class** (cars, boats, jetskis, planes, helicopters, trucks, heavy machinery, trains) ahead of the active camera, painted with random vivid colors via the 3-Tier **MetaVehicle Paint Shop** pipeline, and strictly bounded by a **`<= 6` vehicle FIFO eviction ring** so VRAM & system RAM stay rock-solid even during sustained chaos.
    - **`Random NPC & Cop Weapons`:** Throttled ambient arming pass equipping nearby civilians and police officers with random live weapons from the full weapon catalog, strictly protected by the human-ped safety guard (`is_safe_human_npc`) so animals, dead peds, and the player are never targeted.
    - **`Random Police Vehicles`:** Detects live police/emergency vehicles via model-info emergency flags and active sirens, substituting random chaotic painted vehicles sharing the same strict `<= 6` FIFO memory cap.
    - **`Auto-Shuffle Next Mission on Completion`:** Watches active-mission completion edges with a safe cooldown to automatically advance the Fisher-Yates mission shuffle bag.
- **Schema v18 (`508` RVAs) & Refreshed Schema v3 `names.json` (`10,567` Entries):**
  - Expanded `config/rvas.example.json` to Schema v18 (`124` globals, `57` offsets, `17` hooks, `310` functions = **`508`** keys; **`507`** active bundled in Release ZIP) and updated external `names.json` (`10,567` verified entries including `126/145` live-verified script store hashes + inline `mission_id` hints and `214` decoded engine stats).
  - Mapped `MissionLauncher`, `ChaosRandomizer`, and `MissionSearch` into Modern Revamp's built-in cleanroom SDF vector icons (`MenuIcon::Missions`, `MenuIcon::Misc`, `MenuIcon::Search`).

---

## v2.4.0 — Body/Nutrition & Live Stats, Profiles, MetaVehicle Paint/Tuning IDs & NPC Weapons

### New Features
- **Native Phone "Body & Nutrition" + Workout Stats & Height (`Player Options → Body, Nutrition & Profiles`):**
  - Syncs **both** live 3D ped morphing (Body Fat, Muscle, all 16 official `BodyShapePresets`, and `16`-byte-aligned `Height` `120..=240 cm` with live visual height scaling) **and** the live engine `CStatMap` stats (`Strength`, `Cardio`, `Focus`, `Body Weight`, `Calorie Balance`, `Health Max`, `Stamina Max`, `Special Ability Max`) so adjustments update both your character's body and in-game Phone UI stats!
- **Relationship & Criminal Profiles Editor + `23,808`-Entry Live Engine Stats Browser (`Player Options → Body, Nutrition & Profiles → Browse All Live Engine Stats`):**
  - High-speed direct-vtable `CStatMap` SwissTable scanner discovers all **`23,808`** live engine stats in `< 5 ms` with zero hardcoded stat hashes in source, combining base and sub-key (`perm_hash`) lookups from external `names.json` (`214` decoded stat names across `Fitness`, `Relationship`, `Criminal`, and `Other` — e.g. `Current Level: Muscle / Cardio / Focus / Body Weight`, `Points: Health Max / Stamina Max / Special Ability Max`, `Games With Partner`, `Honor Current`, `Robbed Vaults Unique`, `Hold Up Cash`).
  - Includes category filters (`All / Fitness / Relationship / Criminal / Other`), live Search, direct live `INT / FLT / BOOL / U32 / U64` editing, Relationship & Criminal Profile tier presets with protagonist interaction refresh, and 1-click **`Dump All Live Stats to TSV`** (`menyooStuff/live_stats_dump.tsv`).
- **Real MetaVehicle Body Paint + Vehicle Tuning by Numeric ID (`Vehicle Options → Tuning & Mod IDs`):**
  - Replaced legacy neon-only paint paths with the real 3-tier **MetaVehicle Paint Shop Item** pipeline (`275` live vehicle paint shop items with live GPU material palette rebaking, RGB swatch matching, and direct paint ID selection — visibly repainting vehicles to vivid metallic colors like Hot Pink, Candy Red, Electric Blue, Gold, etc.).
  - Added numeric ID steppers for **Livery ID (`0..=255`)**, paired **Bitfield 1 (`0..=31`)** & **Bitfield 2 (`0..=31`)** mod/extra toggles, **Wheel Type ID (`0..=12`)**, **Primary / Secondary / Pearl / Wheel Paint IDs**, **Window Tint ID (`0..=5`)** (calibrated `0.00..=0.45` so dark tint never blacks out body paint), **Tyre Smoke RGB**, **Neon Channels**, **Grip/Power/Downforce**, and **Driving Style / Handling Preset (`0..=32`)** — all strictly protected by the `[veh+0xfa] <= 6` road-class & null-component safety guard so boats/watercraft/aircraft never crash.
- **Assign & Disarm Weapons on NPCs/Peds (`Peds → NPC Weapons & Combat` + quick action in `Weapon Options`):**
  - **`Assign Selected Weapon → Nearest NPC`**, **`Arm Nearby NPCs`**, **`Disarm Nearest NPC`**, and **`Disarm Nearby NPCs`** with ambient-prop task clearing so civilian NPCs visibly draw assigned rifles/weapons in-hand, full `CWeaponInventory` stripping on Disarm so weapons vanish cleanly from NPC hands, and strict **Animal Skip Guard** (`PedCatalogCategory::Animal` + human MetaPed type `0/1` check) so dogs and wildlife are never armed or crashed.
- **Schema v17 (`469` RVAs) & Schema v3 `names.json` (`10,567` Entries):** Updated `config/rvas.example.json` (`108` globals, `47` offsets, `17` hooks, `297` functions; `468` active bundled) and `config/names.example.json` (Schema v3 backwards-compatible with v1/v2, adding `stats` (`214`) and pre-loaded `missions` (`145`) for `10,567` total verified entries).

---

## v2.3.0 — Play As Animals, Permanent Skins, Cross-Ped Clothing Transfer, 113-Clip Anim Player & Hands Up Fix

### New Features
- **Play As Animals (`Player Options → Play As Animals`):**
  - Dedicated wildlife/animal switcher covering all **`261` playable animals** (dogs, alligators, sharks/fish, birds, mammals & wildlife) with live Search, **`Random Fur / Scale Variation`**, **`Teleport to Deep Ocean Water`** (with dry-land damage-proof safeguard for aquatic animals), and **`Bird Flight Boost (Spacebar)`** upward/forward propulsion.
  - Strict `ped_has_metaped` guards across all MetaPed wardrobe/strip calls and weapon-equip suppression on non-human models so playing as any animal is 100% crash-free, with 1-click **Restore Original Character**.
- **Permanent Skin Override — Gameplay & Cutscenes (`Skin / Model Changer → Permanent Skin Override`):**
  - Persists `permanent_skin_enabled` and `permanent_skin_hash64` in `menyooConfig.ini` with **`Lock Current Skin Permanently`** and **`Clear Permanent Skin & Restore Protagonist`**.
  - **Two-layer architecture:** Layer 1 main-thread watchdog pins your chosen skin model resident and auto-re-swaps whenever the player ped reverts on respawn/switch/cutscene end; Layer 2 self-validating 14-byte inline redirect hook on ped creation redirects target protagonist spawns to your chosen skin with a matching skeleton-safe outfit (cleanly unhooked on toggle OFF and unload).
- **Cross-Ped Wardrobe Part Saver / Transfer & 8,247-Item Hairstyles, Beards & Shirts Browser (`Player Options → Wardrobe & Saved Outfits`):**
  - **`Clothing Part Saver & Cross-Ped Transfer`:** Reads live equipped clothing parts directly from the current ped (or nearest world NPC), resolves human-readable item names via `names::lookup_wardrobe_item`, supports **Copy All Parts**, **Copy Single Part**, **Remove Single Category**, saving named part presets to `menyooStuff/saved_outfits.json`, and **Apply Copied/Saved Parts → Current Ped OR Nearest NPC** via a skeleton-safe, gender-validated async 5-step direct-equip streaming queue (allowing cross-ped clothing transfer across compatible skeletons and dressing world NPCs in protagonist gear!).
  - **`Hairstyles, Beards & Shirts`:** Browse and directly equip **`8,247` verified individual MetaPed items** across **18 slots** (`Hair`, `Beard`, `Mustache`, `Stubble`, `Shirts`, `T-Shirts`, `Tanktops`, `Jackets`, `Pants`, `Shorts`, `Skirts`, `Shoes`, `Hats`, `Masks`, `Gloves`, `Watches`, `Bags`, `Underwear`) with slot filter, live Search, `Target: Player | Nearest NPC`, and `Remove Active Slot`.
- **Full In-Game Animation Player (`113` Verified Clips) + REAL `Hands Up` Fix (`Player Options → Animations & Stances → Animation Player`):**
  - Browse and play **`113` verified animations** across all 10 categories with live Search, **`Loop`**, **`Upper-Body Only (Walk While Animating)`**, **`Hold Last Frame`**, **`Target: Player | Nearest NPC`**, and **`Stop Animation` (Graceful / Instant)** using byte-exact `0x90`-byte `PlayAnimParams` and async clip-dictionary streaming (automatically released on unload).
  - **Fixed `Hands Up / Surrender`:** Replaced the AI-cop-gated native task with direct clip-dictionary streaming and `task_play_anim` so both male and female player peds reliably raise both hands high in surrender and return cleanly to idle on Stop.
- **Zero-Syscall LRU Preview Cache + `Snap Vehicle Thumbnail` (`src/previews.rs`, `Vehicle Spawner`):**
  - Added negative-miss path caching (`0` per-frame `stat()` syscalls while browsing without per-item PNGs), true LRU eviction (`MAX_ENTRIES = 64`), `0x<hash_hex>.png` filename lookup alongside `<exact_slug>.png` and `<hash_hex>.png`, and a 1-click **`Snap Vehicle Thumbnail (PNG)`** button right inside **`Vehicle Spawner`** capturing real 320×180 live DX12 thumbnails into `menyooStuff/Previews/vehicles/`.
- **Root `Uninstall-Menyoo.cmd` & Smart Auto-Detecting `-Uninstall` (`scripts/install.ps1`, `scripts/package-release.ps1`):**
  - Bundled root **`Uninstall-Menyoo.cmd`** directly next to `Install-Menyoo.cmd` inside the Release ZIP; running it (or option `[3]` in `Install-Menyoo.cmd`) auto-detects installed companion DX12 engine folders and cleanly removes `dxgi.dll`, `menyooStuff`, and `Uninstall-Menyoo.cmd` while restoring any chained third-party `dxgi.dll.bak` and leaving game files & saves untouched.
- **Schema v16 (`430` RVAs) & Schema v2 `names.json` (`10,208` Entries):** Updated `config/rvas.example.json` (`101` globals, `46` offsets, `17` hooks, `266` functions; `429` active bundled) and `config/names.example.json` (Schema v2 backwards-compatible with v1, `10,208` verified entries bundled).

---

## v2.2.0 — Modern UI Revamp, Sea Level Flood, Gravity & Vehicle Launch Guns, Zombie Mode

### New Features
- **Modern Revamp Rounded Glass UI + 18 Cleanroom SDF Vector Icons (`src/render.rs`, `src/config.rs`, `src/menu.rs`):**
  - Default-ON **Modern Revamp** UI (`Settings → UI Style: Modern Revamp / Classic`, persisted as `modern_ui = true` in `menyooConfig.ini`) featuring an anti-aliased SDF rounded glass card (`r = 14px`) with soft ambient drop shadow, midnight-glass body, diagonal theme-gradient header & `<KEY> TOGGLE • DX12` footer with auto-contrasted dark/light ink across all 16 built-in themes + Rainbow mode, crisp `1.5px` theme outer border glow, inset rounded selection pill (`r = 8px`), glowing emerald ON / muted hollow OFF toggles, translucent slider/tag pills, and clean hairline section dividers — while keeping `0.00 ms` closed-menu overhead and exact mouse hit-testing geometry.
  - Matching rounded glass chrome for the **Description Bar**, **Colour Swatch**, **Studio Preview Card** (with rounded artwork corners), **Search / Text Prompt Modal**, **Toast Feed**, and **Instructional Buttons** bar.
  - **18 Built-In Analytical SDF Vector Mini-Icons** (`player`, `peds`, `vehicle`, `weapons`, `teleport`, `wardrobe`, `spooner`, `world`, `time`, `water`, `zombie`, `search`, `settings`, `vision`, `anims`, `stats`, `missions`, `misc`) tinted to row text / theme accent with zero per-frame I/O, plus optional local user icon-pack PNG overrides at `menyooStuff/icons/<slot>.png`.
  - **1-Click Classic Fallback:** Switch `UI Style` to **`Classic`** anytime for the untouched authentic MAFINS layout (sharp rectangles, green/red rank globes, zero icons).
- **Water & Sea Level — Flood World (`Misc Options → Water & Sea Level (Flood World)`):**
  - Live **Sea Level Offset** (`-50m` Drain Ocean to `+120m` Skyscraper Flood) with instant presets (**Drain `-30m`**, **Normal `0m`**, **Flood Streets `+8m`**, **Rooftop Flood `+25m`**, **Skyscraper Flood `+60m`**), **Ocean Wave Intensity / Storm Preset** (`Auto`, `Calm`, `Choppy`, `Rough`, `Storm`, `Tsunami`), and 1-click **Reset Water To Normal**.
  - High-speed bulk VM-validated snapshot, shift, and clean restore of **both** world water quads (`7,216` quads) **and** active spatial-grid frustum-culling `(min_z, max_z)` cells (`4,080` cells) in `< 0.1 ms` per update with zero main-thread stutter and automatic restore on unload.
- **Gravity Gun (`Weapon Options → Gravity Gun (Aim & Launch)`):**
  - Aim (`RMB` / `LT`) to smoothly levitate live **Vehicles**, **Peds/NPCs**, and optional **World Props** along your aim vector with spring-damped physics (`Hold Distance`, `Launch Force`, `Include World Props` toggle persisted in `menyooConfig.ini`); tap Fire (`LMB` / `RT`) to launch the held target violently forward!
  - Ray starts cleanly past the player ped, prioritizes live Vehicles & Peds before Props, and auto-releases immovable static map props so doorways/poles never jam the gun.
- **Vehicle Launch Gun (`Weapon Options → Vehicle Launch Gun`):**
  - Fires live vehicles nose-first along your crosshair on trigger pull (`Vehicle Class` picker, `Launch Speed` `25..180 m/s`, `Auto-Cleanup Ring` bounded FIFO cap `1..10` vehicles so RAM/VRAM never spikes, plus 1-click **Clear Launched Vehicles**).
- **Zombie Apocalypse Mode (`Misc Options → Zombie Apocalypse Mode`):**
  - Turns nearby ambient NPCs into bloodied, disarmed, bare-handed melee hostiles with suppressed wanted level (cleanly restored when disabled), tunable **Aggro Radius**, **Zombie Speed**, and **Spawn Horde** (`+4` hostile melee horde with optional themed model slots when present in the live catalog, bounded cap, and 1-click **Clear Spawned Horde**).
- **Schema v15 (`403` Keys):** Expanded `config/rvas.example.json` and external release schema to Schema v15 (`95` globals, `46` offsets, `17` hooks, `245` functions) and refreshed external `names.json` (`1,848` verified entries).

---

## v2.1.0 — Real Catalog Names, Input Isolation, Engine & Crash Fixes

### New Features
- **Arrow-Keys-Only & D-Pad-Only Game Suppression + Search Keyboard Lock (`proxy/src/lib.rs`, `src/lib.rs`, `src/menu.rs`):** Installs cleanroom IAT hooks across `GetAsyncKeyState`, `GetKeyState`, `GetKeyboardState`, `GetRawInputData`, `PeekMessage`/`GetMessage`, and `XInputGetState` to suppress only menu-navigation inputs (Arrow keys, Numpad `8/2/4/6`, `Enter`, `Backspace`, and controller D-Pad / `A` / `B`) from reaching the game while the overlay is open — keeping character movement (`WASD` / sticks) and camera control untouched while preventing the in-game phone or menus from firing. When typing inside **Search** or text prompts, all game keyboard input (including `WASD` and `Esc`) is locked so typing never moves the player and pressing `Esc` closes the prompt cleanly without opening the Pause Menu.
- **External Real Names Database (`menyooStuff/names.json`, `src/names.rs`) + Search, Category Filters & Uncapped Catalogs:**
  - Added a zero-dependency cleanroom `names.json` loader (Schema v1, `Ctrl+F7` live hot-reload) mapping human-readable names across **Peds/NPCs/Animals**, **Vehicles**, **Weapons**, and **Outfits**.
  - Added **Search...** + **Clear Search** to Skins/Model Changer, Ped Spawner, Vehicle Spawner, Weapon Spawner, and Wardrobe/Outfits, plus a 5-state Ped/Skin category filter (**All**, **Named Only**, **Story / Players**, **NPCs**, **Animals**), **Named-First** sorting with generic placeholder filtering, Unicode-safe row label truncation (full name/model/hash preserved in the footer), and cached index views for zero per-frame overhead.
  - Uncapped all 4 live catalog scanners (`4,096` vehicles, `2,048` weapons including utility/tool entries, `4,096` outfits, `8,192` peds).
  - Updated `scripts/package-release.ps1` (`-NamesPath`) and `scripts/install.ps1` to bundle, install, and auto-upgrade `menyooStuff\names.json` (preserving older user edits in `names.json.bak`) alongside `rvas.json`.
- **Dynamic Wardrobe Strip Clothes (Player & World NPCs) + Nightlife Landmarks:** Added a dynamic ped clothing-category stripper preserving base body meshes for **Player** (playable characters and swapped skins), **Underwear** / **Default** presets, one-shot and continuous low-overhead **Strip World NPCs**, and 4 new nightlife/club district teleports.
- **Persisted Population Controls & Proxy Log Toggle:** Persisted `disable_all_npcs`, `disable_all_traffic`, `ped_density`, `veh_density` (clamped `0.00x – 3.00x`), and `proxy_log_enabled` in `menyooConfig.ini`, applied initial population state on startup & hot-reload, and added a Settings toggle for `menyoo_proxy.log`.

### Engine & Stability Fixes
- **Pause Map Waypoint & Pin Teleport (6-Tier Chain + Nearest POI):** Replaced single-source waypoint reads with a 6-tier active-waypoint resolution chain (Primary Waypoint → Pause Map Pin → Waypoint Blip Pointer → GPS Slots `0`/`1` → Scripted GPS → Blip Pool scan) and added **Teleport To Nearest Map POI**, eliminating false "No active waypoint" errors on Pause Map pins.
- **Animations, Stances, Real Ragdoll & Restraints:** Fixed **Hands Up** (main-thread async clip-dict streaming + refcount pin + null facing target so the animation streams cleanly and never quits on frame 1), native **Ped Stances** (`0..=4`: Stand / Crouch / Low Stealth / Alert / Prone, removing fake velocity nudges), real **Ragdoll Drop / Play Dead** (native physics relax message + ragdoll enable, removing the old upward velocity launch), **Use Nearest Scenario** (enter animation enabled), **Cower**, and **Handcuffs / Bound Ankles** on Restrain.
- **Greetings & Taunts After Skin Swap:** Preserves playable character identity across model swaps, refreshes interaction managers post-swap, and clears the disabled prompt flag (`0x10`) across interaction prompt entries so in-world greetings and taunts remain usable on swapped skins.
- **Watercraft / Boat Max Upgrade Crash Fix:** Guarded all vehicle upgrade calls against null wheel, engine, extra, and variation sub-components on non-wheeled vehicles and gated road-only upgrades (drift/grip, bulletproof tires, mod kits, tire smoke, extras, neon) strictly to wheeled vehicle types (`Car` / `Quad` / `Bike`) — zero crashes when max-upgrading boats or personal watercraft.
- **Spawn In Vehicle Driver-Seat Warp Fix:** Detaches a seated player before despawning a prior spawned vehicle, skips downward drop impulses when spawning inside, unlocks the vehicle, warps straight into the resolved driver seat (with 64-bit flag width fix and bounded 15-tick settle retry), and starts the engine immediately across cars, bikes, boats, helicopters, planes, and trains.
- **Schema v14 (`382` Keys):** Updated `config/rvas.example.json` and external release schema to Schema v14 (`89` globals, `46` offsets, `17` hooks, `230` functions).

---

## v2.0.3 — Smart GUI-Launcher Detection, RVA Auto-Upgrade & Early Proxy Diagnostics

### Fixes & Improvements
- **Smart DirectX 12 Engine Detection (`Install-Menyoo.cmd` / `scripts/install.ps1`):** Added a native PE import-table scanner (`d3d12.dll` / `dxgi.dll`) + generic companion engine auto-discovery so if you accidentally select a desktop GUI launcher/shortcut/wrapper folder instead of the actual DirectX 12 engine `.exe` folder (for example, a Tauri/WebView2 frontend that unpacks its engine under `%LOCALAPPDATA%\<launcher>\engine\` or `target\*\release\`), the installer warns you immediately and offers 1-key redirect straight to the real DirectX 12 engine directory.
- **Automatic `rvas.json` Upgrade & Zero Self-Chaining on Upgrade (`scripts/install.ps1` + `proxy/src/lib.rs`):** Upgrading from older versions (`v2.0.0` / `v2.0.1` / `v2.0.2`) now compares active populated entry counts and automatically upgrades stale `rvas.json` files (backing up your previous file to `menyooStuff\rvas.json.bak`). Both the installer and `dxgi.dll` (`MenyooDX12ProxyMarker`) now detect existing Menyoo DLLs so upgrading a manual drag-and-drop install never creates or chains a duplicate `dxgi.dll.bak`.
- **Always-On Early `menyoo_proxy.log` Diagnostics (`proxy/src/lib.rs`):** Fixed log path resolution so `menyoo_proxy.log` always writes inside `<dxgi.dll folder>\menyooStuff\` regardless of working directory, logs immediately on first DXGI load (`v2.0.3`, PID, executable path, chain backend), and explicitly logs when a non-DX12 (D3D11/WebView2) swapchain or D3D12 init step is skipped — making install troubleshooting instant.

---

## v2.0.2 — Waypoint Manager, Auto-Teleport & F6 Quick Hotkeys

### New Features & Fixes
- **Dedicated Waypoint Manager & GPS (`Teleport & Waypoints → Waypoint Manager [Shift+F6]`):** Renamed `Teleport Options` to **`Teleport & Waypoints`** right on the Main Menu and added a complete **Waypoint Manager** submenu showing live active pin coordinates + distance, **Drop Waypoint By X, Y...**, **Drop Waypoint Ahead (+120m / +500m)**, **Drop Waypoint At Any of 31 Landmarks**, **Drop Waypoint At Saved Favourite**, **Save Active Waypoint To Favourites**, **Auto-Pilot: Drive To Waypoint**, and **Clear Active Waypoint**.
- **1-Key Waypoint Hotkeys (`F6` & `Shift+F6` — works even with menu closed!):**
  - Press **`F6`** anytime in-game to warp straight to your active map waypoint (on foot or in a vehicle).
  - Press **`Shift+F6`** anytime to jump straight into **`Waypoint Manager & GPS`** without navigating submenus.
- **Auto-Teleport To Waypoint Toggle:** Turn it ON once, open the Pause Map (`Esc` / `Start`), drop a pin anywhere on the map, and Menyoo automatically teleports you (and your vehicle) safely onto solid ground once per pin.
- **Native World HeightMap Ground-Z & Anti-Fall-Through Streaming Settle:** Added native `get_world_height_at_xy` (`305` active RVAs bundled) + rejected negative/zero 2D map-pin sentinel Z values (`0.0`, `-200.0`) + added an 18-tick collision-streaming rescue net so cross-map teleports (`5+ km`) always land cleanly on solid ground instead of falling under unloaded terrain.

---

## v2.0.1 — Real-Time 3D Body Fat / Muscle Sculptor Fix

### Fixes & Improvements
- **Real-Time 3D Body Fat, Muscle & Skinny Sculpting (`Player Options → Body, Fat & Muscle`):** Replaced expression-only morphing with a thread-safe **GPU skinning-matrix Physique Sculptor** hooked across all 4 live skinning upload paths (base `3x4`, remapped LOD, MetaPed `3x4` + Dual-Quaternion+Scale, and per-ped sub-skeleton uploads) so **Body Fat** (`-1.50` to `+2.00`), **Body Muscle** (`-1.00` to `+2.00`), and presets (**Skinny / Lean**, **Shredded / Ripped**, **Bodybuilder / Jacked**, **Heavy / Max Fat**, **Reset**) unmistakably sculpt torso, belly, chest, shoulders, biceps, forearms, thighs & calves in real time on both protagonists and swapped skins.
- **Clean Clothing Fit & Zero Head/Hand Distortion:** Propagates topological parent-to-child bone offsets across attached clothing sub-skeletons while locking axial spine vertebrae & hip-socket anchors to their natural centerline — eliminating shirt & shorts clipping and immediately restoring `ObjectTransform` after each GPU upload so head, face, hands, feet, physics, and IK stay strictly at `1.0x`.
- **RVA & Packaging Update:** Fixed `expr_slot_idx_global` RVA for gameplay weight/locomotion parity, added 15 new skinning/skeleton RVA keys (`304` active RVAs total bundled), and auto-synced the in-menu version tag (`v2.0.1 Universal DX12`).

---

## v2.0.0 — Community Requests & Universal DX12 Release

### New Features
- **Player Skin / Model Changer (`Player Options → Skin / Model Changer`):** Become ANY playable ped skin/model from the live game catalog (Story/Player skins, NPCs/Civilians, Animals/Wildlife, or custom `0xHASH64`/name) with full post-swap camera rebinding, **Restore Original Character**, and automatic **Wardrobe** outfit refresh so you can customize clothing on whichever skin you're wearing.
- **Body Fat, Muscle & Height (`Player Options → Body, Fat & Muscle`):** Live **Body Fat** (`-1.50` Ultra Skinny to `+2.00` Super Fat), **Body Muscle / Brawniness** (`-0.50` Lean to `+2.00` Hulk), and **Body Height / Scale** (`0.50x` Mini to `2.00x` Giant) sliders powered by a real-time GPU skinning-matrix Physique Sculptor (topological bone & clothing sub-skeleton scaling across standard 3x4 and Dual-Quaternion skinning uploads, leaving head, hands, feet, physics, and IK strictly at `1.0x` natural scale) plus expression-map parity, **Lock Fat/Muscle Across Outfits**, 6 quick physique presets, and all 16 native engine body build presets.
- **Outfits by Numeric ID / Hash (`Player Options → Wardrobe & Saved Outfits`):** Live **Active Outfit ID** display (`#idx / N (0xHASH)`), exact **Outfit Numeric ID Stepper** (`#0..#N-1`), **`Apply Outfit by Numeric ID / Hash...`** prompt (accepts numeric index `15`/`#60`, hex hash `0x...`, decimal hash, or JOAAT32 name), and `#ID [0xHASH]` shown on every outfit row.
- **Disable / Adjust NPCs & Traffic (`Misc Options` & `Peds, Squad & AI`):** 1-click **Disable All NPCs (Ghost Town)** and **Disable All Traffic (Empty Roads)** toggles that zero all population globals AND clear nearby NPCs/vehicles continuously (cleanly restoring `1.00x` when turned off), plus widened **Ped Density** (`0.00x – 3.00x` across all 6 globals) and **Traffic Density** (`0.00x – 3.00x`) sliders.
- **World LOD (Level of Detail) Scale (`Misc Options` & `Vision Hax`):** Live native `OverrideLodscaleThisFrame` **World LOD Scale** slider (`0.10x` Ultra-Low/FPS boost to `3.00x` Ultra-Sharp distant detail) with 5 instant presets (`0.25x`, `0.50x`, `1.00x`, `1.75x`, `2.50x`).
- **First-Person Mode (`Player Options → First-Person & Camera`):** Live on-foot eye-level POV (auto-hides own body to prevent head/hair clipping, cleanly restores on exit) + Vehicle **Driver Seat / Hood Cam / Bumper Cam** presets + live **FP FOV**, **Eye Height**, and **Forward Offset** sliders + automatic cutscene guard.
- **Detached Photo / Drone FreeCam & Mannequin Freeze:** Fly ONLY the camera freely using your custom FreeCam binds while your character stays posed, **Teleport Player To Photo Cam**, and **Freeze World (Mannequin Photo Mode)** to pause nearby NPCs, traffic & world clock mid-action.
- **Customizable FreeCam Keybinds (`Settings → FreeCam Keybinds`):** Live `<Press Key...>` capture (`Enter`, `Esc` cancels, `Backspace` unbinds) with key-swallowing, Left/Right cycling, 5 instant presets (**WASD**, **ZQSD AZERTY**, **WASD + E/Q**, **Arrows + PgUp/PgDn**, **Numpad Flight**), optional 1-key **Quick Toggle Hotkey**, and `[freecam]` persistence in `menyooConfig.ini`. Vehicle Fly also uses your custom Up/Down/Turbo binds.
- **NPC Vehicle Chaos & Superpowers:**
  - **Mayhem / Aggressive Traffic**, **Launch Looked-At Car**, **Explode Looked-At Car**, and **Steal Nearest Car Instantly**.
  - **Orbital Strike At Crosshair** (5-stage cascading sky-to-ground beam), **Hulk Ground Slam** (instant + `Space+E` / `LB+X` hotkey), and **Grapple / Web Pull** (Hold `G` / `LB+RB`).

### Universal DirectX 12 Proxy & Compatibility
- **Works across all DirectX 12 games:** Full SDR (`RGBA`/`BGRA`), sRGB, Typeless, **HDR10** (`R10G10B10A2`), and **scRGB FP16 HDR** support, Win32 + UWP/Game Pass (`CoreWindow`) + Composition swapchains, `Present`/`Present1`, `ResizeBuffers`/`ResizeBuffers1`, `DXGI_PRESENT_TEST`, and multi-device safety (zero COM refcount held on the game's swapchain).
- **ReShade / OptiScaler / Special K Chaining:** Automatically chains `dxgi_chain.dll` or `dxgi.dll.bak` while falling back to `System32\dxgi.dll` for any unexported internal functions.
- **Universal DX12 Mode (zero dead buttons):** On any DX12 title without a matching `rvas.json`, shows only 100%-working universal tools (**Vision Hax** 16 HLSL shaders, live **FPS / VRAM / RAM** Telemetry Bar, **Frame Rate Cap**, **PNG Screenshot** for SDR/HDR10/FP16, **Live Memory Scanner**, and **Themes**).
- **Instant PE Base Detection & Diagnostics:** Uses `K32EnumProcessModules` (0.05 ms, immune to heap fragmentation), multi-path `rvas.json` auto-discovery, live menu unlock on hook attach, `Ctrl+F7` re-scan, and writes `menyooStuff\menyoo_proxy.log` on launch.

### Fixes & Packaging
- **Drag-and-Drop + 1-Click Installer:** Release zip now ships both `Install-Menyoo.cmd` and a ready-to-drop `dxgi.dll` + `menyooStuff/` folder (Schema v13 with 285+ active RVAs, 32 studio preview PNGs, default `0.00 ms` closed-menu config), auto-unblocks downloaded files (`Unblock-File`), replaces empty `"0x0"` template `rvas.json` files, and warns if installed into a game data folder instead of the runner `.exe` folder.
- **Config Hotkeys:** Accepts both `open_key` and `startup_key` in `menyooConfig.ini` using VK numbers (`118`, `121`) or key names (`F7`, `F10`, `INSERT`).
- **Controller, Physique & Armory Fixes:** Fixed real-time 3D body sculpting for Fat / Muscle / Skinny / Hulk presets via thread-safe GPU skinning-matrix hooks (`skin_mtx_*` + `expr_slot_idx_global` fix) with clean clothing fit across shirts and shorts; fixed `RB + D-Pad Left` repeated open/close/re-open toggle; removed the inventory-cluttering `Give All Weapons` flood button in favor of `Give Balanced Wheel Loadout` + Weapon Browser; and verified visible bodyguards/clones, live 3D FOV, vehicle doors/paint, and Spooner props.
