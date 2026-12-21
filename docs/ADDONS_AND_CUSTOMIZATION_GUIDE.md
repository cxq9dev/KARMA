# How to Customize KARMA DX12 (Easy Beginner's Guide)

Welcome! **You do not need to know how to code or make mods to use this guide.**

Everything below is written in plain English with simple **Step 1, Step 2, Step 3** instructions. Most customizations only take Notepad and 1 or 2 minutes — and if you ever want to build your own full plugin later, Section 7 walks you through it from scratch!

> **Super Useful Shortcut:** Almost every time you edit a file in your `karmaStuff` folder, you **don't** have to restart your game. Just switch back to the game and press **`Ctrl + F7`** — KARMA reloads your changes right away!

---

## What's Inside This Guide

1. [Quick Overview: What Can You Change?](#1-quick-overview-what-can-you-change)
2. [One-Click Scripts in Notepad (No Coding!)](#2-one-click-scripts-in-notepad-no-coding)
3. [Colors, Themes, Fonts, Speedometer & Hotkeys](#3-colors-themes-fonts-speedometer--hotkeys)
4. [Change the Menu Sound Effects (`.wav` Files)](#4-change-the-menu-sound-effects-wav-files)
5. [Translate KARMA Into Your Own Language](#5-translate-karma-into-your-own-language)
6. [Share Outfits, Cars, Maps, Pictures & Item IDs](#6-share-outfits-cars-maps-pictures--item-ids)
7. [Make Your Own Plugin Addon (Beginner Walkthrough)](#7-make-your-own-plugin-addon-beginner-walkthrough)

---

## 1. Quick Overview: What Can You Change?

Everything KARMA uses lives inside the **`karmaStuff`** folder (right next to `dxgi.dll` in your game folder).

| What You Want to Do | How Hard Is It? | What You Need | Folder Inside `karmaStuff` |
| :--- | :--- | :--- | :--- |
| **Run a bunch of cheats in 1 click** | Super Easy (1 min) | Notepad | `karmaStuff\scripts\` |
| **Bind Stream Deck, F13–F24 & macro-pad hotkeys** | Super Easy (1 min) | Notepad | `karmaStuff\keybinds.ini` |
| **Change colors, speedometer & hotkeys** | Super Easy (1 min) | In-Game Menu or Notepad | `karmaStuff\karmaConfig.ini` |
| **Swap menu click / beep sounds** | Super Easy (2 min) | Any `.wav` sound file | `karmaStuff\Sounds\` |
| **Use your own custom font** | Super Easy (1 min) | Any `.ttf` or `.otf` font | `karmaStuff\Fonts\` |
| **Use a custom menu header banner** | Super Easy (1 min) | Any `.png` or `.jpg` image | `karmaStuff\Headers\` |
| **Translate the menu to your language** | Easy (10 min) | Notepad | `karmaStuff\languages\` |
| **Share saved cars, outfits & maps** | Super Easy (1 min) | Copy & Paste files | `karmaStuff\{Maps,Outfits,Vehicles}\` |
| **Swap menu preview pictures** | Easy (2 min) | `.png` picture files | `karmaStuff\Previews\` |
| **Build your own new menu tab/addon** | Beginner Friendly (10 min) | Free Rust installer | `karmaStuff\plugins\` |

---

## 2. One-Click Scripts in Notepad (No Coding!)

Think of a `.ms` script like a **to-do list** for KARMA. Instead of clicking 6 different toggles every time you launch your game, you write them down once in Notepad — and then KARMA runs the whole list for you in a single click!

### How to Make Your First Script (30 Seconds)

1. Open your game folder and double-click **`karmaStuff`**, then open the **`scripts`** folder.
2. Right-click empty white space -> click **New -> Text Document**.
3. Name it **`my_setup.ms`** (if Windows leaves `.txt` on the end, don't worry — `.txt` files work too!).
4. Open the file in Notepad, copy-paste this block, and save (`Ctrl + S`):

```text
# Lines starting with # are just notes for yourself (KARMA ignores them)
notify My Setup | Turning on God Mode & Sunset!
god_mode on
never_wanted on
set_time 18 30
set_weather 0 false
notify My Setup | All done -- have fun!
```

5. Go back into your game and press **`Ctrl + F7`** to refresh.
6. Open KARMA -> **`Scripts & Macros`** -> click **`my setup`**. Done!

### 3 Ready-Made Starter Scripts You Can Use Right Away

We already made three fun starter scripts for you inside the **`examples/scripts/`** folder — just copy any of them into **`karmaStuff\scripts\`**:

- **[`examples/scripts/god_cruise.ms`](../examples/scripts/god_cruise.ms)** — Turns on God Mode, Never Wanted, clear sky, sunset (`18:30`), and normal game speed.
- **[`examples/scripts/chaos_party.ms`](../examples/scripts/chaos_party.ms)** — Turns on Rainbomizer traffic & street NPCs at night (`21:00`) with two quick slow-motion bursts.
- **[`examples/scripts/quick_setup.ms`](../examples/scripts/quick_setup.ms)** — Resets everything to a clean sunny midday (`12:00`) sandbox with God Mode and Never Wanted on.

### Simple List of Script Commands

You can mix and match any of these commands — just put **one command per line**:

| Command | Example | What It Does |
| :--- | :--- | :--- |
| `notify Title \| Message` | `notify Drift Mode \| Let's go!` | Pops up a message box on your screen. |
| `wait <milliseconds>` | `wait 1000` | Pauses before the next line (`1000` = 1 second, `500` = half a second). |
| `god_mode on` / `off` | `god_mode on` | Turns God Mode on or off. |
| `never_wanted on` / `off` | `never_wanted on` | Turns Never Wanted on or off (and clears current cops). |
| `set_time <hour> <min>` | `set_time 18 30` | Changes the time of day (`0` to `23` for hours, `0` to `59` for minutes). |
| `set_weather <num> <lock>` | `set_weather 0 false` | Changes weather (`0` = sunny; use `true` to lock it or `false` to unlock). |
| `set_time_scale <speed>` | `set_time_scale 0.50` | Changes game speed (`0.50` = half-speed slow-mo, `1.00` = normal, `2.00` = 2x fast). |
| `tp <x> <y> <z>` | `tp 120.5 -450.0 32.0` | Teleports you (and your car) to exact map coordinates. |
| `spawn_vehicle <ID> true` | `spawn_vehicle 0x123456789ABCDEF0 true` | Spawns a car using its copied ID (`true` puts you inside the driver's seat). |
| `spawn_ped <ID> <role>` | `spawn_ped 0x123456789ABCDEF0 defender` | Spawns a character (`neutral`, `defender` bodyguard, or `attacker`). |
| `give_item <ID> <amount>` | `give_item 0x12345678 1` | Gives an item or weapon using its copied ID. |
| `equip_item <ID>` | `equip_item 0x12345678` | Equips a piece of clothing using its copied ID. |
| `rainbomizer_traffic on` / `off` | `rainbomizer_traffic on` | Turns random traffic cars on or off. |
| `rainbomizer_peds on` / `off` | `rainbomizer_peds on` | Turns random street characters on or off. |
| `repeat <count>` ... `end` | `repeat 3` ... `end` | Runs everything between `repeat` and `end` that many times. |

> **Where do I get those `0x...` IDs?** You never have to guess them! Highlight any car, character, or outfit inside KARMA, click **Copy Hash**, and then press **`Ctrl + V`** straight into Notepad.

---

## 3. Colors, Themes, Fonts, Speedometer & Hotkeys

Think of **`karmaStuff\karmaConfig.ini`** like KARMA's personal settings notebook. Every time you change something in **`Main Menu -> Settings`**, KARMA writes it here automatically.

### Set One-Key Shortcuts for Your Favorite Cheats (Right Inside the Game!)

You don't even have to open Notepad to bind hotkeys:

1. Open KARMA -> **`Settings -> Custom Keybinds`**.
2. Click any cheat you use a lot (`Ragdoll`, `No-Clip`, `God Mode`, `TP Waypoint`, `Repair Vehicle`, `Clean Player`, `Clear Wanted`, `Super Jump`, `Telekinesis`, or `Spawn Last Vehicle`).
3. Press **any single key on your keyboard** (like `K`, `J`, `F9`, or `NUMPAD5`) to assign it — or press **`Esc`** to clear it.
4. Close the menu and tap that key anytime!

### Stream Deck, Macro Pads & Custom `keybinds.ini` (F1–F24 + Modifiers + `.ms` Scripts)

Want multi-key shortcuts (`CTRL+SHIFT+...`), Stream Deck / macro-pad keys (`F13`–`F24`), or 1-tap triggers for your `.ms` scripts while the menu is closed?

1. Open **`karmaStuff\`** and rename (or copy) **`keybinds.example.ini`** to **`keybinds.ini`**.
2. Add one binding per line (`KEY = action`, up to `64` binds, `;` or `#` for comments):

```ini
[keybinds]
F13 = god_mode
F14 = repair_vehicle
F15 = tp_waypoint
F16 = toggle_siren
CTRL+SHIFT+G = never_wanted
ALT+F = flip_vehicle
F20 = script:god_cruise.ms
```

- **Keys:** Optional `CTRL+`, `ALT+`, `SHIFT+` modifiers + `F1..F24`, `NUMPAD0..9` (`NUMPAD_ADD`/`SUB`/`MUL`/`DIV`/`DEC`), `A..Z`, `0..9`, `INSERT`/`DELETE`/`HOME`/`END`/`PGUP`/`PGDN`/`PAUSE`/`SCROLL`/`SPACE`/`TAB`, or hex `VK_0xNN` (your menu open key `F7` and `Ctrl+F7` are always protected).
- **12 Built-In Actions:** `god_mode`, `never_wanted`, `heal`, `repair_vehicle`, `clean_vehicle`, `flip_vehicle`, `tp_waypoint`, `noclip`, `clean_player`, `clear_wanted`, `toggle_siren`, `spawn_last_vehicle`.
- **Run Any `.ms` Script:** Use `script:<filename.ms>` to trigger any script inside `karmaStuff\scripts\` in one tap!
- **Zero Overhead When Unused:** If `keybinds.ini` is absent, polling costs `0.00 ms` (disabled automatically in zero-cheats KARMA Online standalone mode). Press **`Ctrl + F7`** in-game anytime to hot-reload edits!

### Editing `karmaConfig.ini` in Notepad (Optional)

If you ever want to peek inside or tweak settings by hand, open **`karmaStuff\karmaConfig.ini`** in Notepad. Lines starting with `;` are just helpful notes. Here are the most popular settings:

```ini
[settings]
open_key = F7                          ; Key to open/close KARMA (F7, F8, F9, F10, or INSERT)
modern_ui = true                       ; true = Modern style, false = Classic style
mouse_support = true                   ; Lets you click and scroll options with your mouse
block_all_game_input_while_open = false ; false = you can still move/aim while the menu is open (true blocks all game input)
language = en                          ; Menu language (en-US, de-DE, es-ES, fr-FR, it-IT, pt-BR, ru-RU, tr-TR, zh-CN, zh-TW)

[hud]
display_fps = false                    ; Show an FPS counter on screen
display_speedo = true                  ; Show a speedometer while driving
speedo_metric = false                  ; false = MPH, true = KM/H
display_clock = false                  ; Show the clock on screen
display_xyzh = false                   ; Turn on briefly to see your X/Y/Z coords for scripts

[gameplay]
god_keep_dirt_blood = false            ; true = God Mode keeps dirt, blood & battle scars visible
telekinesis_unarmed_lt = false         ; Keeps unarmed LT greetings from knocking NPCs over
npc_health_mult = 1.00                 ; Make nearby NPCs tougher (1.00 = normal, up to 10.00 = boss fights!)

[keybinds]
ragdoll = K
noclip = F3
godmode = NONE
tp_waypoint = NONE
repair_veh = NONE
clean_player = NONE
clear_wanted = NONE
super_jump = NONE
telekinesis = NONE
spawn_last_veh = NONE

[plugins]
enabled = true                         ; Lets KARMA load any .dll addons placed in karmaStuff\plugins\
```

Save the file and press **`Ctrl + F7`** in-game to load your changes!

### Custom Themes, Fonts & Header Banners

- **Save & Share Themes:** Pick your favorite colors under **`Settings -> Themes`** or **`Settings -> Menu Colours`**, then click **`Save Current Theme As... (.ini)`**. Send that `.ini` file to friends so they can use your exact theme!
- **Custom Fonts (`karmaStuff\Fonts\`):** Drop any `.ttf` or `.otf` font file into **`karmaStuff\Fonts\`**, open **`Settings -> Appearance -> Menu Fonts`**, and cycle **`Custom Font File`** Left/Right to preview and apply live.
- **Custom Menu Header Banners (`karmaStuff\Headers\`):**
  1. Drop any `.png`, `.jpg`, or `.jpeg` banner image into **`karmaStuff\Headers\`** (wide `~420×110` / `3.8:1` aspect ratio recommended; higher-res images like `840×220` or `1260×330` scale cleanly with aspect-fill cropping and rounded top corners).
  2. In-game, open **`Settings -> Appearance -> Menu Header Banner`** and cycle **`Header Banner File`** Left/Right (or click **`Rescan Headers Folder`** after dropping in new files, or **`Reset to Default Header`** anytime).
  3. You can also set `custom_header_path = my_banner.png` under `[display]` in `karmaStuff\karmaConfig.ini`, or apply one from a native plugin via SDK v6 (`ctx.set_custom_header_png`).
  4. When a custom header banner is active, **`KARMA DX12`** always remains visible in the menu footer bar so the base menu stays clearly credited.

---

## 4. Change the Menu Sound Effects (`.wav` Files)

Want retro clicks, sci-fi beeps, or your own favorite sound effects when scrolling the menu?

1. Open **`karmaStuff\Sounds\`**.
2. Drop in any short `.wav` sound files and rename them to match the sound you want to replace:

| Exact File Name | When You Hear It |
| :--- | :--- |
| `focus_in.wav` | Opening KARMA |
| `nav_up_down.wav` | Moving up and down the menu |
| `nav_left_right.wav` | Changing a slider or option left/right |
| `select.wav` | Clicking / toggling an option |
| `back.wav` | Going back or closing the menu |
| `text_arrive.wav` | When a notification pops up |
| `error.wav` | When an action is locked or not available |

3. Go back in-game and press **`Ctrl + F7`** (or open **`Settings -> Sound Settings -> Reload Custom WAVs`**). Click **`Test Frontend Cues`** to try them out right away!

> **Sound Tip:** Standard `.wav` files work best when they are short (under half a second). You don't have to replace all 7 — any file you skip will just keep KARMA's default sound.

---

## 5. Translate KARMA Into Your Own Language

KARMA already ships with **100% complete language packs** for **English (`en-US.json` Complete Master Template)**, **Spanish (`es-ES.json`)**, **French (`fr-FR.json`)**, **Portuguese (`pt-BR.json`)**, and **Turkish (`tr-TR.json`)**. You can add your own language in Notepad — no coding needed!

### Step-by-Step

1. Open **`karmaStuff\languages\`**.
2. Make a copy of **`en-US.json`** (our complete English master template containing 100% of every menu label, title, prompt, and footer description!) and rename your copy to your language code — for example **`de-DE.json`** (German), **`it-IT.json`** (Italian), **`pl-PL.json`** (Polish), or **`ru-RU.json`** (Russian).
   - *Note: Leave the original `en-US.json` file untouched in `karmaStuff\languages\` — KARMA keeps the `0.00 ms` built-in English fast path automatically and will never show a duplicate "English" entry unless you edit `en-US.json` on purpose.*
3. Open your new file in Notepad. Look at the top few lines:

```json
{
  "code": "de-DE",
  "name": "Deutsch",
  "strings": {
    "Main Menu": "Hauptmenü",
    "Player Options": "Spieler-Optionen",
    "Vehicle Options": "Fahrzeug-Optionen",
    "Weapon Options": "Waffen-Optionen",
    "Settings": "Einstellungen"
  }
}
```

4. **Just follow 3 simple rules:**
   - **Never edit the words on the LEFT side** (before the `:`) — KARMA uses those exact English words to match each button.
   - **Only change the words inside the `"quotes"` on the RIGHT side** to your language. Try to keep menu button names short (around 40 letters or less) so they fit neatly in the menu!
   - **Don't delete the commas `,`** at the end of lines (and leave NO comma on the very last line before `}`).
   - If you don't finish translating every line, that's totally fine — any line you skip simply shows up in English.
5. Save the file in Notepad (**File -> Save As -> make sure Encoding is set to `UTF-8`**).
6. In-game, go to **`Settings -> Menu Language -> Reload Language Packs`**, then switch **`Language`** to your new language!
7. **Want everyone to enjoy your translation?** Share your `.json` file on our GitHub page ([`https://github.com/cxq9dev/KARMA`](https://github.com/cxq9dev/KARMA)) or Discord so we can include it in the next release!

---

## 6. Share Outfits, Cars, Maps, Pictures & Item IDs

When you save something inside KARMA, it drops a single clean file right into your **`karmaStuff`** folder — making it super easy to share with friends or install community creations!

| Folder | What Goes Inside | How to Use |
| :--- | :--- | :--- |
| `karmaStuff\Outfits\` | Saved outfits & body presets (`.json`) | Save via **`Wardrobe -> Save Current Outfit + Body...`** — drop a friend's `.json` here to wear it! |
| `karmaStuff\Vehicles\` | Saved custom cars (`.json`) | Save via **`Vehicle Options -> Saved Vehicles -> Save Current Vehicle Build...`** — drop `.json` files here to spawn them! |
| `karmaStuff\Maps\` | Custom object / stunt maps (`.json`) | Save via **`Object Spooner -> Save Current Stunt Map...`** — drop `.json` maps here to load them! |
| `karmaStuff\Previews\` | Custom preview pictures (`.png`) | Drop 16:9 `.png` thumbnails into the subfolders below (details right under this table)! |

### Custom Preview Pictures (Per-Weapon, Per-Vehicle, Ped & Prop PNGs)

When **`Settings -> Visual Preview Cards`** is enabled, KARMA displays a crisp floating preview card beside the menu whenever you highlight a weapon, vehicle, ped/skin, prop, or weather preset. You can swap in your own custom PNG pictures with zero coding:

1. Open **`karmaStuff\Previews\`** and pick the matching subfolder:
   - `weapons\` — weapons & loadouts
   - `vehicles\` — vehicles (tip: click **`Vehicle Spawner -> Snap Vehicle Thumbnail (PNG)`** in-game to capture your current car automatically!)
   - `peds\` — playable skins, NPCs & animals
   - `props\` — Object Spooner props
   - `weathers\` — weather presets
2. Save your image as a standard **8-bit 16:9 `.png`** (**`320×180`** or **`640×360`** recommended).
3. KARMA checks **5 filenames in order** and uses the very first match it finds:
   1. **`<name_slug>.png`** — lowercase display name with spaces/symbols turned into `_` (for example `combat_rifle.png` or `sport_coupe.png`)
   2. **`<hash>.png`** — lowercase hex ID without `0x` (for example `1a2b3c4d.png`)
   3. **`0x<hash>.png`** — lowercase hex ID with `0x` (for example `0x1a2b3c4d.png`)
   4. **`<category>.png`** — category fallback image (for example `rifles.png`, `super.png`, or `animals.png`)
   5. **`default.png`** — folder-wide fallback picture if none of the above exist
4. Switch back to your game and press **`Ctrl + F7`** — KARMA hot-reloads your new preview pictures instantly!

### Copying & Using Item IDs (Hashes)

Every character, vehicle, prop, and clothing piece has a unique ID code starting with `0x` (think of it like a barcode):

- **Copy Any ID in 1 Click:** Highlight any item in the **Ped Spawner**, **Vehicle Spawner**, **Prop Spawner**, or **Wardrobe** — you'll see its `0x...` ID in the bottom bar. Click **Copy Hash** to copy it straight to your clipboard!
- **Apply a Clothing ID Directly:** Go to **`Wardrobe & Outfits -> Apply Component Hash / ID`**, press **`Ctrl + V`** to paste any clothing ID you copied (or got from a friend), and press **`Enter`** to put it on immediately!

---

## 7. Make Your Own Plugin Addon (Beginner Walkthrough)

Want to go even further and add **your own custom submenu, buttons, toggles, sliders, or on-screen HUD text** to KARMA?

You can make a real addon `.dll` file using our free starter template — even if it's your very first time building a program! Just follow the 5 steps below one by one.

### Step 1 — Install the Free Rust Tool (Takes ~2 Minutes, One-Time Setup)

1. Go to **[https://rustup.rs/](https://rustup.rs/)** and download **`rustup-init.exe`**.
2. Double-click it and press **`Enter`** to choose the default option.
   - *If it asks you to install **Visual Studio C++ Build Tools**, click Yes / install the free **"Desktop development with C++"** option — Windows needs that to turn your code into a `.dll` file.*
3. When it finishes, open **PowerShell** (press Windows Key, type `PowerShell`, hit Enter) and type:

```powershell
cargo --version
```

If you see a version number pop up, you're all set!

### Step 2 — Download the Starter Template

In PowerShell, type these two lines (one at a time) to download the public KARMA addon starter kit:

```powershell
git clone https://github.com/cxq9dev/KARMA.git
cd karma-dx12
```

*(Don't have `git`? No problem! Go to [`https://github.com/cxq9dev/KARMA`](https://github.com/cxq9dev/KARMA), click the green **Code** button -> **Download ZIP**, unzip it anywhere, right-click inside that folder, and click **Open in Terminal / PowerShell**.)*

### Step 3 — Test-Build the Example Addon First

Before changing anything, let's prove your PC can build the ready-made example plugin. Run this one command in PowerShell:

```powershell
cargo build --release -p hello-plugin
```

Wait a few seconds — when it says **`Finished`**, look inside **`target\release\`** and you will see **`hello_plugin.dll`**! That's a real working KARMA addon!

### Step 4 — Edit the Starter Addon to Make It Yours!

Open **`examples\hello-plugin\src\lib.rs`** in Notepad (or free VS Code).

Don't worry if it looks unfamiliar at first — **just copy-paste this clean starter block and change the words inside the `"quotes"`!** Everything is labeled in plain English:

```rust
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use karma_plugin_sdk::{PluginContext, define_karma_plugin};

// Remember whether our custom on-screen box is ON or OFF, and what speed we picked
static SHOW_HUD: AtomicBool = AtomicBool::new(false);
static MY_SPEED: AtomicU32 = AtomicU32::new(1.0f32.to_bits());

// This runs once when KARMA loads your addon
fn on_init(ctx: PluginContext) -> Result<(), String> {
    ctx.log_info("My First Addon is starting!");

    // 1. Create your own menu inside `Main Menu -> Plugins`
    let menu = ctx
        .register_submenu("My First Addon", "My own custom KARMA menu!")
        .ok_or_else(|| "Could not create menu".to_owned())?;

    // 2. Add a clickable button that pops up a notification with your location
    menu.on_action(
        "Show My Location",
        "Pops up a toast showing where you are standing!",
        move || {
            let text = match ctx.player_pos() {
                Some([x, y, z]) => format!("You are at ({x:.1}, {y:.1}, {z:.1})"),
                None => "Load into gameplay first to see your location!".to_owned(),
            };
            ctx.notify("My First Addon", "Hello!", &text);
        },
    );

    // 3. Add an ON / OFF toggle that draws a custom box on the top-left of your screen
    menu.on_toggle(
        "Show My Custom HUD Box",
        "Draws your own live badge in the top-left corner!",
        false,
        move |is_on| {
            SHOW_HUD.store(is_on, Ordering::Relaxed);
            ctx.notify(
                "My First Addon",
                if is_on { "HUD Turned ON" } else { "HUD Turned OFF" },
                "You can customize the text and colors right in the code!",
            );
        },
    );

    // 4. Add a Left / Right slider (from 0.25x slow-mo up to 2.00x fast)
    menu.on_slider(
        "My Speed Slider",
        "Press Left or Right to change game speed!",
        1.0,  // Starting value
        0.25, // Minimum
        2.0,  // Maximum
        0.25, // Step size
        move |value| {
            MY_SPEED.store(value.to_bits(), Ordering::Relaxed);
            let _ = ctx.set_time_scale(value);
        },
    );

    // 5. Add a sub-folder menu inside your addon (`My First Addon -> Quick Time`)
    if let Some(sub) = menu.register_child_submenu("Quick Time", "One-click time buttons") {
        sub.on_action("Golden Hour (18:30)", "Sets sunny sunset time", move || {
            let _ = ctx.set_time(18, 30, 0);
            let _ = ctx.set_weather(0, false);
            ctx.notify("My First Addon", "Sunset!", "Changed time to 18:30!");
        });
    }

    Ok(())
}

// This runs every frame while the game is running (used to draw your custom HUD box)
fn on_tick(ctx: PluginContext) {
    if SHOW_HUD.load(Ordering::Relaxed) {
        let speed = f32::from_bits(MY_SPEED.load(Ordering::Relaxed));
        // Colors are Red-Green-Blue-Transparency (0xRRGGBBAA):
        ctx.draw_overlay_rect(28, 28, 280, 38, 0x0E121EE0); // Dark see-through box
        ctx.draw_overlay_rect(28, 28, 4, 38, 0x00E5FFFF);   // Bright cyan left stripe
        let label = format!("MY ADDON  |  SPEED: {speed:.2}x");
        ctx.draw_overlay_text(42, 39, &label, 0xFFFFFFFF);  // Solid white text
    }
}

// This runs when you unload your addon or close the game
fn on_shutdown(ctx: PluginContext) {
    SHOW_HUD.store(false, Ordering::Relaxed);
    ctx.log_info("My First Addon unloaded cleanly.");
}

// Fill in your addon's name & author here!
define_karma_plugin! {
    name: "My First Addon",
    version: "1.0.0",
    author: "YourName",
    description: "My first custom KARMA DX12 addon.",
    init: on_init,
    tick: Some(on_tick),
    shutdown: Some(on_shutdown),
}
```

### Step 5 — Put Your Addon Into the Game & Test It Live!

1. Save `lib.rs` and run the build command again in PowerShell:
   ```powershell
   cargo build --release -p hello-plugin
   ```
2. Copy **`target\release\hello_plugin.dll`** into your game folder's **`karmaStuff\plugins\`** folder (you can rename it to anything you want, like **`my_first_addon.dll`**).
3. Switch back to your game, open KARMA, and go to **`Main Menu -> Plugins -> Reload Plugins`**.
4. Your brand-new **`My First Addon`** menu appears instantly — no game restart needed!

> **Already know C or C++?** There is also a tiny 25-line C example inside **`karmaStuff\plugins\README.txt`** that you can compile with Visual Studio (`cl`) or MinGW (`gcc`).

### Quick Troubleshooting (If Something Doesn't Work)

- **My addon isn't showing up under `Main Menu -> Plugins`:**
  - Open **`karmaStuff\plugins.log`** in Notepad — KARMA writes a clear message explaining what loaded or if something went wrong.
  - Double-check that **`[plugins]`** has **`enabled = true`** in `karmaStuff\karmaConfig.ini` (it is on by default).
  - If you downloaded a `.dll` from the internet, right-click the file -> **Properties** -> check **Unblock** -> OK.
- **Windows says "File in use" when I try to copy my updated `.dll`:**
  - Go to **`Main Menu -> Plugins -> Unload All Plugins`** inside the game first! That lets you overwrite the `.dll`, then click **`Reload Plugins`** to test your new version right away.
- **Safety Reminder:** Only drop `.dll` plugins into `karmaStuff\plugins\` if you built them yourself or downloaded them from someone you trust.
