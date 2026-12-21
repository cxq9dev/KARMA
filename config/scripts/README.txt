KARMA DX12 - Embedded Scripts & Macros Folder (karmaStuff\scripts\)
=====================================================================

HOW TO RUN SCRIPTS (ZERO COMPILER NEEDED):
- Drop plain-text `*.ms` or `*.txt` script files into this folder.
- Open KARMA DX12 in-game -> Main Menu -> Scripts & Macros.
- Select any script to execute it tick-by-tick on the main thread (non-blocking).
- Use `Stop All Scripts` to abort immediately or `Reload Scripts` after editing files.
- When no script is running, the script engine adds 0.00 ms overhead.

SUPPORTED COMMANDS:
  # comment line (or // comment line)
  notify <title> | <message>  (or: notify <message>)
  wait <milliseconds>
  god_mode <on|off>
  never_wanted <on|off>
  set_weather <weather_id> [lock_on|off]
  set_time <hour> <minute> [second]
  set_time_scale <0.1..2.0>
  teleport <x> <y> <z>
  spawn_vehicle <0xhash64> [warp_inside_on|off]
  spawn_ped <0xhash64> [neutral|defender|attacker]
  give_item <0xhash32> [qty]
  equip_item <0xhash32> [0xvar_hash32]
  rainbomizer_traffic <on|off>
  rainbomizer_peds <on|off>
  repeat <count>
    ...
  end

INCLUDED DEMO:
- demo_stunt_boost.ms  -> Activates God Mode, Golden Hour (18:30), and a cinematic
                          slow-mo pulse before cleanly restoring 1.00x normal speed.
