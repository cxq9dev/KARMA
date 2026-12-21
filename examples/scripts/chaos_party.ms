# KARMA DX12 Starter Script: Chaos Party (Rainbomizer + Action Slow-Mo Pulse)
# Copy this file into `karmaStuff\scripts\chaos_party.ms`
# Press Ctrl+F7 in-game, then run: Main Menu -> Scripts & Macros -> chaos party

notify Chaos Party | Launching Rainbomizer Traffic & Peds!
god_mode on
never_wanted on
rainbomizer_traffic on  # Randomize ambient street vehicles
rainbomizer_peds on     # Randomize ambient street peds
set_time 21 00          # Neon night atmosphere (21:00)

# Two quick cinematic slow-mo action pulses:
repeat 2
  set_time_scale 0.45
  wait 650
  set_time_scale 1.00
  wait 400
end

notify Chaos Party | Rainbomizer is LIVE! (Toggle off anytime in Rainbomizer menu)
