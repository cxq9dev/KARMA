# Known Issues & Fixes

- **Menu doesn't open in-game / nothing appears:**
  - Make sure `dxgi.dll` + `karmaStuff\` are in the **exact same folder as the Windows `.exe` that renders DirectX 12** — **NOT** next to a desktop GUI launcher/shortcut wrapper (which only spawns the real engine `.exe` in another folder such as `%LOCALAPPDATA%\<Launcher>\engine\` or `target\*\release\`), and **NOT** in a raw console data folder. Re-run **`Install-KARMA.cmd` (`v2.0.3+`)** to auto-detect the real DirectX 12 engine folder!
  - Check **`karmaStuff\karma_proxy.log`** right after launching:
    - If `karma_proxy.log` does **not** exist -> `dxgi.dll` was never loaded by the game/engine `.exe` (wrong folder or blocked by antivirus).
    - If it says `Skipped non-DX12 swapchain` -> `dxgi.dll` is next to a D3D11/WebView2 GUI launcher instead of the actual DX12 engine `.exe`.
    - If it says `SwapChain Present active — overlay ready!` -> KARMA is loaded; press **`F7`** (or **`Fn+F7`** on laptops with Fn-lock, or **`RB + D-Pad Down`** / **`R1 + D-Pad Down`** on controller).
  - To change the hotkey in `karmaStuff\karmaConfig.ini`, set `open_key = F10` (or `open_key = 121`).
  - Set `KARMA_DX12=0` to disable temporarily without deleting `dxgi.dll`.
- **Anti-cheat / online games:** Do **not** drop `dxgi.dll` into multiplayer/anti-cheat games — offline single-player only.
- **Trainer cheats say "Hook Off":** `rvas.example.json` is all `"0x0"` by design. Put your local `rvas.json` inside `<game-folder>\karmaStuff\` and press **`Ctrl + F7`** to reload live.
- **Weapons won't equip in safe zones:** Engine restriction inside certain hubs/neighborhoods. Step outside the zone or use Fun Guns.
- **Invisible bodyguards / clones:** Set `meta_ped_outfit_store`, `get_ped_metaped_comp`, `lookup_metaped_outfit`, `pick_random_metaped_outfit`, `apply_metaped_outfit_direct`, and `reset_entity_alpha` in your local `rvas.json`.
- **FOV slider doesn't visually zoom:** Set `hooks.cam_update_callsite`, `hooks.cam_update_orig_target`, and `globals.cam_fov_deg` in `rvas.json`.
- **FPS drop with menu closed:** Keep persistent HUD widgets (`display_clock`, `display_xyzh`, `display_fps`, etc.) OFF in `karmaConfig.ini` for `0.00 ms` closed overhead.
- **No preview cards showing:** Re-run `Install-KARMA.cmd` (copies `assets/Previews/` to `karmaStuff/Previews/`) and turn **Settings → Preview Cards** ON.
- **Default Windows fonts used:** Drop `.ttf`/`.otf` fonts you own into `karmaStuff/Fonts/`.
- **Vehicles spawning in water / walls:** Move to flat open ground before spawning large vehicles.
