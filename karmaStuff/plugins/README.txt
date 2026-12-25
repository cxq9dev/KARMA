KARMA DX12 - Plugins & Scripts Quick-Start Guide (karmaStuff\plugins\)
========================================================================

OPTION A: ZERO-COMPILE .ms SCRIPTS (30 Seconds -- Notepad Only!)
- Create `karmaStuff\scripts\my_script.ms` in Notepad (see `demo_stunt_boost.ms`),
  press Ctrl + F7 in-game to hot-reload, and run from Main Menu -> Scripts & Macros.

OPTION B: NATIVE 64-BIT .dll PLUGINS (Rust or C/C++, SDK v2)
- Drop compiled 64-bit Windows plugin DLLs (*.dll) directly into this folder.
- KARMA DX12 loads every *.dll here on startup (when [plugins] enabled = true
  in karmaStuff\karmaConfig.ini) and exposes their submenus under Main Menu -> Plugins.
- Use Main Menu -> Plugins -> Reload Plugins to hot-reload updated DLLs live,
  or Unload All Plugins to unload them cleanly. Diagnostics go to karmaStuff\plugins.log.
- When this folder contains zero *.dll files, the plugin runtime adds 0.00 ms overhead.
- Build the Rust SDK v2 template (`crates/karma-plugin-sdk` + `examples/hello-plugin`
  in https://github.com/cxq9dev/KARMA):
    cargo build --release -p hello-plugin
  Then copy `target\release\hello_plugin.dll` into `karmaStuff\plugins\`.
- Only load plugin DLLs from authors you trust -- native DLLs run in-process.
