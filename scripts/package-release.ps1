<#
.SYNOPSIS
    Packages a standalone prebuilt Release .zip (zero Rust required for end users).
#>
[CmdletBinding()]
param(
    [string]$Version = "v4.3.2",
    [string]$OutDir = "",
    [string]$RvasPath = "",
    [string]$NamesPath = "",
    [string]$CardsPackZip = "",
    [string]$TrainerDll = "",
    [string]$OnlineDll = "",
    [string]$BothDll = "",
    [string]$BothVersionDll = "",
    [string]$BothAsiDll = "",
    [string]$TrainerVersionDll = "",
    [string]$TrainerAsiDll = "",
    [string]$OnlineVersionDll = "",
    [string]$OnlineAsiDll = "",
    [string]$ChaosPackDll = "",
    [string]$LauncherExe = "",
    [string]$ServerExe = "",
    [switch]$BuildAllModes,
    [switch]$PackageOnlineStandalone,
    [switch]$OnlineOnly,
    [switch]$SkipBuild,
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'
$RepoRoot = (Resolve-Path -LiteralPath (Split-Path -Parent $PSScriptRoot)).Path
if (-not $OutDir) { $OutDir = Join-Path $RepoRoot "dist" }

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

function New-PosixZipFromStage([string]$StageDir, [string]$PkgRootName, [string]$ZipPath) {
    if (Test-Path -LiteralPath $ZipPath) {
        Remove-Item -LiteralPath $ZipPath -Force
    }
    $stageFull = (Resolve-Path -LiteralPath $StageDir).Path.TrimEnd('\', '/')
    $zip = [System.IO.Compression.ZipFile]::Open($ZipPath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        $null = $zip.CreateEntry("$PkgRootName/")
        foreach ($item in @(Get-ChildItem -LiteralPath $stageFull -Recurse -Force | Sort-Object FullName)) {
            $rel = $item.FullName.Substring($stageFull.Length).TrimStart('\', '/').Replace('\', '/')
            if (-not $rel) { continue }
            $entryName = "$PkgRootName/$rel"
            if ($item.PSIsContainer) {
                $null = $zip.CreateEntry("$entryName/")
            } else {
                $compLevel = if ($item.Extension -ieq ".png") {
                    [System.IO.Compression.CompressionLevel]::Fastest
                } else {
                    [System.IO.Compression.CompressionLevel]::Optimal
                }
                $null = [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                    $zip,
                    $item.FullName,
                    $entryName,
                    $compLevel
                )
            }
        }
    } finally {
        $zip.Dispose()
    }
    $verifyZip = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    try {
        $badEntries = @($verifyZip.Entries | Where-Object { $_.FullName.Contains('\') })
        if ($badEntries.Count -gt 0) {
            throw "POSIX ZIP verification failed: $($badEntries.Count) entry name(s) contain backslashes (first: $($badEntries[0].FullName))"
        }
        return $verifyZip.Entries.Count
    } finally {
        $verifyZip.Dispose()
    }
}

function Copy-TreeLiteral([string]$SrcDir, [string]$DstDir) {
    if (-not $SrcDir -or (-not (Test-Path -LiteralPath $SrcDir -PathType Container))) { return }
    if (-not (Test-Path -LiteralPath $DstDir -PathType Container)) {
        New-Item -ItemType Directory -Path $DstDir -Force | Out-Null
    }
    foreach ($item in @(Get-ChildItem -LiteralPath $SrcDir -Force -ErrorAction SilentlyContinue)) {
        $dstPath = Join-Path $DstDir $item.Name
        if ($item.PSIsContainer) {
            Copy-TreeLiteral $item.FullName $dstPath
        } else {
            Copy-Item -LiteralPath $item.FullName -Destination $dstPath -Force
        }
    }
}

if (-not $SkipBuild) {
    Push-Location $RepoRoot
    $prevRustFlags = $env:RUSTFLAGS
    try {
        $remapFlags = "--remap-path-prefix=$($env:USERPROFILE)=/src --remap-path-prefix=$($RepoRoot)=/karma"
        $env:RUSTFLAGS = if ($prevRustFlags) { "$prevRustFlags $remapFlags" } else { $remapFlags }
        $generatedArtifacts = New-Object System.Collections.ArrayList

if (-not $OnlineOnly) {
            & cargo build --release --bin karma-preview
            if ($LASTEXITCODE -ne 0) { throw "cargo build --release --bin karma-preview failed" }
            & cargo build --release -p karma-relay --bin karma-relay
            if ($LASTEXITCODE -ne 0) { throw "cargo build --release -p karma-relay failed" }
            if ($BuildAllModes) {
                $varRoot = Join-Path $RepoRoot "target\release\variants"
                New-Item -ItemType Directory -Path "$varRoot\trainer", "$varRoot\online", "$varRoot\both" -Force | Out-Null
                & cargo rustc --release -p karma-dx12-proxy --no-default-features --features proxy-dxgi --lib -- -C link-arg=/DEBUG:NONE
                if ($LASTEXITCODE -ne 0) { throw "cargo rustc (trainer proxy-dxgi) failed" }
                Copy-Item -LiteralPath "$RepoRoot\target\release\dxgi.dll" -Destination "$varRoot\trainer\dxgi.dll" -Force
                & cargo rustc --release -p karma-dx12-proxy --no-default-features --features coop-standalone,proxy-dxgi --lib -- -C link-arg=/DEBUG:NONE
                if ($LASTEXITCODE -ne 0) { throw "cargo rustc (online proxy-dxgi) failed" }
                Copy-Item -LiteralPath "$RepoRoot\target\release\dxgi.dll" -Destination "$varRoot\online\dxgi.dll" -Force
                & cargo rustc --release -p karma-dx12-proxy --no-default-features --features coop,proxy-version --lib -- -C link-arg=/DEBUG:NONE
                if ($LASTEXITCODE -ne 0) { throw "cargo rustc (both proxy-version) failed" }
                Copy-Item -LiteralPath "$RepoRoot\target\release\dxgi.dll" -Destination "$varRoot\both\version.dll" -Force
                & cargo rustc --release -p karma-dx12-proxy --no-default-features --features coop,proxy-asi --lib -- -C link-arg=/DEBUG:NONE
                if ($LASTEXITCODE -ne 0) { throw "cargo rustc (both proxy-asi) failed" }
                Copy-Item -LiteralPath "$RepoRoot\target\release\dxgi.dll" -Destination "$varRoot\both\KARMADX12.dll" -Force
                & cargo rustc --release -p karma-dx12-proxy --no-default-features --features coop,proxy-dxgi --lib -- -C link-arg=/DEBUG:NONE
                if ($LASTEXITCODE -ne 0) { throw "cargo rustc (both proxy-dxgi) failed" }
                Copy-Item -LiteralPath "$RepoRoot\target\release\dxgi.dll" -Destination "$varRoot\both\dxgi.dll" -Force
            } else {
                & cargo rustc --release -p karma-dx12-proxy --no-default-features --features coop,proxy-dxgi --lib -- -C link-arg=/DEBUG:NONE
                if ($LASTEXITCODE -ne 0) { throw "cargo rustc --release -p karma-dx12-proxy failed" }
            }
            if (Test-Path -LiteralPath "$RepoRoot\crates\karma-chaos-pack\Cargo.toml" -PathType Leaf) {
                & cargo rustc --release -p karma-chaos-pack --lib -- -C link-arg=/DEBUG:NONE
                if ($LASTEXITCODE -ne 0) { throw "cargo rustc --release -p karma-chaos-pack failed" }
            }
        }
        if ($PackageOnlineStandalone -or $OnlineOnly) {
            if ($OnlineOnly -and (-not $OnlineDll)) {
                $varOnline = Join-Path $RepoRoot "target\release\variants\online"
                New-Item -ItemType Directory -Path $varOnline -Force | Out-Null
                & cargo rustc --release -p karma-dx12-proxy --no-default-features --features coop-standalone,proxy-dxgi --lib -- -C link-arg=/DEBUG:NONE
                if ($LASTEXITCODE -ne 0) { throw "cargo rustc (online proxy-dxgi) failed" }
                Copy-Item -LiteralPath "$RepoRoot\target\release\dxgi.dll" -Destination "$varOnline\dxgi.dll" -Force
            }
            if (Test-Path -LiteralPath "$RepoRoot\crates\karma-server\Cargo.toml" -PathType Leaf) {
                & cargo build --release -p karma-server --bin karma-server
                if ($LASTEXITCODE -ne 0) { throw "cargo build --release -p karma-server failed" }
            }
            if (Test-Path -LiteralPath "$RepoRoot\crates\karma-launcher\Cargo.toml" -PathType Leaf) {
                & cargo build --release -p karma-launcher --bin karma-online-launcher
                if ($LASTEXITCODE -ne 0) { throw "cargo build --release -p karma-launcher failed" }
            }
        }
    } finally {
        $env:RUSTFLAGS = $prevRustFlags
        Pop-Location
    }
}

$generatedArtifacts = New-Object System.Collections.ArrayList

if (-not $OnlineOnly) {
$pkgName = "KARMA-DX12-$Version-Windows-x64"
$stage   = Join-Path $OutDir $pkgName
$zipPath = Join-Path $OutDir "$pkgName.zip"

Remove-Item $stage, $zipPath -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path "$stage\scripts", "$stage\config", "$stage\config\languages", "$stage\config\scripts", "$stage\karmaStuff\Previews", "$stage\karmaStuff\Headers", "$stage\karmaStuff\Outfits", "$stage\karmaStuff\Vehicles", "$stage\karmaStuff\Loadouts", "$stage\karmaStuff\Spooner", "$stage\karmaStuff\Maps", "$stage\karmaStuff\Sounds", "$stage\karmaStuff\Fonts", "$stage\karmaStuff\Screenshots", "$stage\karmaStuff\plugins", "$stage\karmaStuff\languages", "$stage\karmaStuff\scripts" -Force | Out-Null

@'
KARMA DX12 - Custom Menu Header Banners (karmaStuff\Headers\)
===============================================================

Drop any .png or .jpg/.jpeg banner image directly into this folder.
Recommended size: ~420x110 px (or any wide ~3.8:1 aspect ratio image;
higher-resolution banners such as 840x220 or 1260x330 scale cleanly).

HOW TO USE:
1. Copy your .png or .jpg file into `karmaStuff\Headers\`.
2. In-game, open: Settings -> Appearance -> Menu Header Banner.
3. Cycle `Header Banner File` Left/Right to preview and apply live
   (or click `Rescan Headers Folder` if you added a file while running).

NOTE: When a custom header banner is active, `KARMA DX12` stays
credited in the menu footer bar.
'@ | Set-Content -LiteralPath "$stage\karmaStuff\Headers\README.txt" -Encoding ASCII

@'
KARMA DX12 - Plugins & Scripts Quick-Start Guide (karmaStuff\plugins\)
========================================================================

Want to add your own actions, macros, HUDs, or submenus to KARMA DX12?
Pick whichever option fits you best:

------------------------------------------------------------------------
OPTION A: ZERO-COMPILE .ms SCRIPTS (30 Seconds -- Notepad Only!)
------------------------------------------------------------------------
No compiler or coding tools needed!
1. Open Notepad and save a plain text file inside:
     karmaStuff\scripts\my_script.ms
2. Paste any commands you want (one per line):
     # My First KARMA Script
     notify My Script | Hello from Notepad!
     god_mode on
     never_wanted on
     set_time 18 30
     repeat 2
       set_time_scale 0.50
       wait 600
       set_time_scale 1.00
       wait 400
     end
     notify My Script | Done!
3. Press Ctrl + F7 in-game to hot-reload scripts, then open:
     Main Menu -> Scripts & Macros -> my_script.ms
   (See karmaStuff\scripts\demo_stunt_boost.ms for a live example.
    Supported commands: notify, wait, teleport, spawn_vehicle, spawn_ped,
    give_item, equip_item, set_weather, set_time, set_time_scale, god_mode,
    never_wanted, rainbomizer_traffic, rainbomizer_peds, repeat N ... end.)

------------------------------------------------------------------------
OPTION B: NATIVE 64-BIT .dll PLUGINS (Rust or C/C++, SDK v5 — v1-v4 compatible)
------------------------------------------------------------------------
Drop any compiled 64-bit Windows *.dll into this folder (karmaStuff\plugins\).
KARMA DX12 auto-loads every *.dll here on startup (when [plugins] enabled = true
in karmaStuff\karmaConfig.ini) and exposes their submenus under:
  Main Menu -> Plugins

Hot-reload / unload anytime without restarting:
  Main Menu -> Plugins -> Reload Plugins  /  Unload All Plugins
Diagnostics log to: karmaStuff\plugins.log  (0.00 ms overhead when empty!)

B1. Build the Rust Template (Recommended -- Safe SDK v5):
  1. Clone https://github.com/cxq9dev/KARMA and install Rust (https://rustup.rs/).
  2. Edit `examples/hello-plugin/src/lib.rs` (uses `crates/karma-plugin-sdk` v5:
     nested submenus, actions/toggles/sliders, live feature queries, lossless 64-bit
     action dispatch, JSON capability discovery, world/spawn/script APIs, 2D HUD overlays).
     Full reference: docs\PLUGIN_SDK.md.
  3. Build & drop in:
       cargo build --release -p hello-plugin
     Copy `target\release\hello_plugin.dll` -> `karmaStuff\plugins\`.

B2. Build a 25-Line C / C++ Plugin (Zero SDK Dependencies -- C-ABI v3):
  Save as `my_plugin.c` (export `karma_plugin_init`; optional `karma_plugin_tick`
  and `karma_plugin_shutdown`):

    #include <stdint.h>
    #include <stdbool.h>
    #include <stddef.h>

    typedef struct { uint32_t api_version; const char *name, *ver, *author, *desc; } KARMAPluginInfo;
    typedef struct {
        uint32_t api_version, struct_size;
        void     (*log)(uint32_t level, const char* msg);
        void     (*notify)(const char* title, const char* sub, const char* body);
        uint64_t (*game_base)(void);
        uint64_t (*lookup_rva)(const char* key);
        bool     (*safe_read)(uint64_t addr, uint8_t* dst, size_t len);
        bool     (*safe_write)(uint64_t addr, const uint8_t* src, size_t len);
        uint64_t (*local_ped)(void);
        uint64_t (*current_vehicle)(void);
        bool     (*get_player_pos)(float* out_xyz);
        bool     (*teleport_player)(float x, float y, float z);
        uint32_t (*register_submenu)(const char* title, const char* desc);
        uint32_t (*add_action)(uint32_t sub, const char* lbl, const char* desc, void (*cb)(uintptr_t), uintptr_t ud);
        /* Followed by add_toggle, add_slider + 10 SDK v2 + 4 SDK v3 callbacks (see crates/karma-plugin-sdk/src/lib.rs) */
    } KARMAPluginApi;

    static const KARMAPluginApi* G = NULL;
    static void on_hello(uintptr_t ud) { (void)ud; G->notify("My C Plugin", "Live!", "Hello from C DLL!"); }

    __declspec(dllexport) int32_t karma_plugin_init(const KARMAPluginApi* api, KARMAPluginInfo* info) {
        if (!api || api->api_version < 1) return -1;
        G = api;
        if (info) { info->api_version = 3; info->name = "My C Plugin"; info->ver = "1.0"; info->author = "You"; info->desc = "Minimal C plugin"; }
        uint32_t sub = api->register_submenu("My C Plugin", "Custom C/C++ submenu");
        api->add_action(sub, "Say Hello", "Show a live toast", on_hello, 0);
        return 0;
    }

  Compile (x64):
    MSVC:  cl /LD /O2 my_plugin.c
    MinGW: gcc -shared -O2 my_plugin.c -o my_plugin.dll
  Then copy `my_plugin.dll` into `karmaStuff\plugins\` and press Reload Plugins!

SECURITY NOTE: Only load plugin DLLs from authors you trust -- native DLLs run in-process.
'@ | Set-Content -LiteralPath "$stage\karmaStuff\plugins\README.txt" -Encoding ASCII

Copy-Item "$RepoRoot\Install-KARMA.cmd"               "$stage\Install-KARMA.cmd" -Force
Copy-Item "$RepoRoot\scripts\Update-KARMA.cmd"        "$stage\Update-KARMA.cmd" -Force
Copy-Item "$RepoRoot\scripts\Update-KARMA.cmd"        "$stage\scripts\Update-KARMA.cmd" -Force
@"
@echo off
title KARMA DX12 - Universal Uninstaller
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install.ps1" -Uninstall
if errorlevel 1 (
    echo.
    echo Uninstaller stopped with an error. Check the message above.
)
echo.
pause
"@ | Set-Content -LiteralPath "$stage\Uninstall-KARMA.cmd" -Encoding ASCII
Copy-Item "$RepoRoot\scripts\install.ps1"              "$stage\scripts\install.ps1" -Force
if (Test-Path -LiteralPath "$RepoRoot\scripts\deploy-relay-ubuntu.sh" -PathType Leaf) {
    Copy-Item -LiteralPath "$RepoRoot\scripts\deploy-relay-ubuntu.sh" -Destination "$stage\scripts\deploy-relay-ubuntu.sh" -Force
}
if (Test-Path -LiteralPath "$RepoRoot\scripts\deploy-server-ubuntu.sh" -PathType Leaf) {
    Copy-Item -LiteralPath "$RepoRoot\scripts\deploy-server-ubuntu.sh" -Destination "$stage\scripts\deploy-server-ubuntu.sh" -Force
}
Set-Content -LiteralPath "$stage\karmaStuff\version.txt" -Value $Version -Encoding ASCII
$primaryDll = if ($BothDll -and (Test-Path -LiteralPath $BothDll -PathType Leaf)) {
    $BothDll
} elseif (Test-Path -LiteralPath "$RepoRoot\target\release\variants\both\dxgi.dll" -PathType Leaf) {
    "$RepoRoot\target\release\variants\both\dxgi.dll"
} else {
    "$RepoRoot\target\release\dxgi.dll"
}
Copy-Item -LiteralPath $primaryDll -Destination "$stage\dxgi.dll" -Force

# Stage clean single-role modular binaries in bins/ without duplicating root dxgi.dll into bins/both/dxgi.dll!
# - Root dxgi.dll               -> both (coop,proxy-dxgi: ONLY dxgi.dll exports)
# - bins/both/version.dll       -> both (coop,proxy-version: ONLY version.dll exports)
# - bins/both/KARMADX12.dll    -> both (coop,proxy-asi: ZERO Windows system DLL exports)
# - bins/trainer/dxgi.dll       -> trainer (proxy-dxgi)
# - bins/online/dxgi.dll        -> online (coop-standalone,proxy-dxgi)
$variantFiles = @(
    @{ Rel = "trainer\dxgi.dll";       Src = if ($TrainerDll)        { $TrainerDll }        else { "$RepoRoot\target\release\variants\trainer\dxgi.dll" } },
    @{ Rel = "online\dxgi.dll";        Src = if ($OnlineDll)         { $OnlineDll }         else { "$RepoRoot\target\release\variants\online\dxgi.dll" } },
    @{ Rel = "both\version.dll";       Src = if ($BothVersionDll)    { $BothVersionDll }    else { "$RepoRoot\target\release\variants\both\version.dll" } },
    @{ Rel = "both\KARMADX12.dll";    Src = if ($BothAsiDll)        { $BothAsiDll }        else { "$RepoRoot\target\release\variants\both\KARMADX12.dll" } },
    @{ Rel = "trainer\version.dll";    Src = if ($TrainerVersionDll) { $TrainerVersionDll } else { "$RepoRoot\target\release\variants\trainer\version.dll" } },
    @{ Rel = "trainer\KARMADX12.dll"; Src = if ($TrainerAsiDll)     { $TrainerAsiDll }     else { "$RepoRoot\target\release\variants\trainer\KARMADX12.dll" } },
    @{ Rel = "online\version.dll";     Src = if ($OnlineVersionDll)  { $OnlineVersionDll }  else { "$RepoRoot\target\release\variants\online\version.dll" } },
    @{ Rel = "online\KARMADX12.dll";  Src = if ($OnlineAsiDll)      { $OnlineAsiDll }      else { "$RepoRoot\target\release\variants\online\KARMADX12.dll" } }
)
$stagedVariants = @()
foreach ($vf in $variantFiles) {
    $vSrc = $vf.Src
    if ($vSrc -and (Test-Path -LiteralPath $vSrc -PathType Leaf)) {
        $vDst = Join-Path "$stage\bins" $vf.Rel
        $vDir = Split-Path -Parent $vDst
        if (-not (Test-Path -LiteralPath $vDir -PathType Container)) {
            New-Item -ItemType Directory -Path $vDir -Force | Out-Null
        }
        Copy-Item -LiteralPath $vSrc -Destination $vDst -Force
        $stagedVariants += $vf.Rel.Replace('\', '/')
    }
}
if ($stagedVariants.Count -gt 0) {
    Write-Host "[Bundle] Staged single-role binaries in bins/: $($stagedVariants -join ', ')" -ForegroundColor Green
}

# Stage optional Chaos & Fun Pack addon strictly in addons/ (NEVER auto-installed into karmaStuff/plugins/!).
$resolvedChaosDll = if ($ChaosPackDll) { $ChaosPackDll } else { "$RepoRoot\target\release\karma_chaos_pack.dll" }
if ($resolvedChaosDll -and (Test-Path -LiteralPath $resolvedChaosDll -PathType Leaf)) {
    New-Item -ItemType Directory -Path "$stage\addons" -Force | Out-Null
    Copy-Item -LiteralPath $resolvedChaosDll -Destination "$stage\addons\karma_chaos_pack.dll" -Force
    @'
KARMA DX12 - Optional Chaos & Fun Pack Addon (karma_chaos_pack.dll)
=====================================================================

This official MIT plugin bundles optional novelty/chaos toys kept out of the
clean Core Trainer by default (Superpowers, Gravity / Portal / Launch Guns,
Rope Tether, Car Fly, Horn Boost, World Chaos, Riot Mode & Rainbomizer).

HOW TO INSTALL (OPT-IN):
  - Automatic: Run Install-KARMA.cmd ([1] Trainer or [3] Both) and answer 'Y'
    when asked to install the optional Chaos & Fun Pack addon (or pass -WithChaosPack).
  - Manual: Copy `karma_chaos_pack.dll` into your runner's `karmaStuff\plugins\`
    folder and press Ctrl + F7 (or Plugins -> Reload Plugins) in-game.

HOW TO REMOVE:
  - Delete `karmaStuff\plugins\karma_chaos_pack.dll` anytime.
'@ | Set-Content -LiteralPath "$stage\addons\README.txt" -Encoding ASCII
    Write-Host "[Bundle] Staged optional Chaos & Fun Pack addon in addons/karma_chaos_pack.dll (opt-in only)." -ForegroundColor Green
}

Copy-Item "$RepoRoot\target\release\karma-preview.exe" "$stage\karma-preview.exe" -Force
if (Test-Path -LiteralPath "$RepoRoot\target\release\karma-relay.exe" -PathType Leaf) {
    New-Item -ItemType Directory -Path "$stage\relay" -Force | Out-Null
    Copy-Item -LiteralPath "$RepoRoot\target\release\karma-relay.exe" -Destination "$stage\relay\karma-relay.exe" -Force
    if (Test-Path -LiteralPath "$RepoRoot\scripts\deploy-relay-ubuntu.sh" -PathType Leaf) {
        Copy-Item -LiteralPath "$RepoRoot\scripts\deploy-relay-ubuntu.sh" -Destination "$stage\relay\deploy-relay-ubuntu.sh" -Force
    }
    @'
KARMA DX12 / KARMA ONLINE - Standalone UDP Relay Server (karma-relay)
========================================================================

Zero-dependency UDP rendezvous, STUN / NAT hole-punching & fallback relay
server for 6-character Room Codes (MYRL v1 / MYCP v3, PC & PS5 cross-play).

NOTE: Most players do NOT need to run this manually! Built-in multi-region
relays (Auto / US-East / EU-Central / SA) + automatic UDP NAT hole-punching
work out of the box inside Online (Co-Op).

To host your own Ubuntu 24.04 VPS relay in 1 command:
  sudo bash deploy-relay-ubuntu.sh --region us-east

To host on Windows:
  .\karma-relay.exe --bind 0.0.0.0:27019 --region custom

See docs\RELAY_HOSTING.md and docs\MULTIPLAYER.md for full details.
'@ | Set-Content -LiteralPath "$stage\relay\README.txt" -Encoding ASCII
    Write-Host "[Bundle] Bundled standalone room-code relay server in relay/karma-relay.exe (+ deploy-relay-ubuntu.sh)." -ForegroundColor Green
}
Copy-Item "$RepoRoot\config\karmaConfig.example.ini"  "$stage\config\karmaConfig.example.ini" -Force
Copy-Item "$RepoRoot\config\karmaConfig.example.ini"  "$stage\karmaStuff\karmaConfig.example.ini" -Force
if (Test-Path -LiteralPath "$RepoRoot\config\keybinds.example.ini" -PathType Leaf) {
    Copy-Item -LiteralPath "$RepoRoot\config\keybinds.example.ini" -Destination "$stage\config\keybinds.example.ini" -Force
    Copy-Item -LiteralPath "$RepoRoot\config\keybinds.example.ini" -Destination "$stage\karmaStuff\keybinds.example.ini" -Force
}
Copy-Item "$RepoRoot\config\rvas.example.json"         "$stage\config\rvas.example.json" -Force
Copy-Item "$RepoRoot\config\rvas.example.json"         "$stage\karmaStuff\rvas.example.json" -Force
if (Test-Path -LiteralPath "$RepoRoot\config\names.example.json") {
    Copy-Item "$RepoRoot\config\names.example.json"    "$stage\config\names.example.json" -Force
    Copy-Item "$RepoRoot\config\names.example.json"    "$stage\karmaStuff\names.example.json" -Force
}
if (Test-Path -LiteralPath "$RepoRoot\config\languages" -PathType Container) {
    Copy-TreeLiteral "$RepoRoot\config\languages" "$stage\config\languages"
    Copy-TreeLiteral "$RepoRoot\config\languages" "$stage\karmaStuff\languages"
}
if (Test-Path -LiteralPath "$RepoRoot\config\scripts" -PathType Container) {
    Copy-TreeLiteral "$RepoRoot\config\scripts" "$stage\config\scripts"
    Copy-TreeLiteral "$RepoRoot\config\scripts" "$stage\karmaStuff\scripts"
}
if (Test-Path -LiteralPath "$RepoRoot\examples\scripts" -PathType Container) {
    Copy-TreeLiteral "$RepoRoot\examples\scripts" "$stage\config\scripts"
    Copy-TreeLiteral "$RepoRoot\examples\scripts" "$stage\karmaStuff\scripts"
    Copy-TreeLiteral "$RepoRoot\examples\scripts" "$stage\examples\scripts"
}
foreach ($docName in @("ADDONS_AND_CUSTOMIZATION_GUIDE.md", "INSTALL.md", "FEATURES.md", "MULTIPLAYER.md", "DEDICATED_SERVERS.md", "LUA_SCRIPTING.md", "PLUGIN_SDK.md", "RELAY_HOSTING.md", "MP_WIRE_PROTOCOL.md", "TROUBLESHOOTING.md")) {
    $docSrc = Join-Path "$RepoRoot\docs" $docName
    if (Test-Path -LiteralPath $docSrc -PathType Leaf) {
        New-Item -ItemType Directory -Path "$stage\docs" -Force | Out-Null
        Copy-Item -LiteralPath $docSrc -Destination (Join-Path "$stage\docs" $docName) -Force
    }
}
if ($RvasPath) {
    if (-not (Test-Path -LiteralPath $RvasPath)) {
        throw "RvasPath not found: $RvasPath"
    }
    $rvaJson = Get-Content -LiteralPath $RvasPath -Raw | ConvertFrom-Json
    $nzCount = 0
    foreach ($sec in @("globals", "offsets", "functions", "hooks")) {
        if ($rvaJson.$sec) {
            foreach ($p in $rvaJson.$sec.PSObject.Properties) {
                $sv = "$($p.Value)".Trim()
                if ($sv -and ($sv -notmatch '^(0x)?0+$')) { $nzCount++ }
            }
        }
    }
    if ($nzCount -lt 10) {
        throw "Refusing to bundle empty rvas.json ($nzCount non-zero entries): $RvasPath"
    }
    Copy-Item -LiteralPath $RvasPath -Destination "$stage\karmaStuff\rvas.json" -Force
    Copy-Item -LiteralPath $RvasPath -Destination "$stage\config\rvas.json" -Force
    Write-Host "[Bundle] Bundled rvas.json ($nzCount active RVAs) in karmaStuff/ and config/." -ForegroundColor Green
}
$resolvedNamesPath = $NamesPath
if (-not $resolvedNamesPath) {
    foreach ($candNames in @(
        $env:KARMA_NAMES_JSON,
        $env:KARMA_EMBED_NAMES_PATH,
        (Join-Path (Split-Path -Parent $RepoRoot) "scratch\release_pkg\names_sanitized.json"),
        (Join-Path $RepoRoot "config\names.json")
    )) {
        if ($candNames -and (Test-Path -LiteralPath $candNames -PathType Leaf)) {
            $resolvedNamesPath = $candNames
            break
        }
    }
}
if ($resolvedNamesPath -and ($resolvedNamesPath -ine "none")) {
    if (-not (Test-Path -LiteralPath $resolvedNamesPath -PathType Leaf)) {
        throw "NamesPath not found: $resolvedNamesPath"
    }
    $namesRaw = Get-Content -LiteralPath $resolvedNamesPath -Raw -Encoding UTF8
    $namesCount = 0
    try {
        $namesJson = $namesRaw | ConvertFrom-Json
        foreach ($sec in @("peds", "vehicles", "weapons", "outfits", "animations", "wardrobe_items", "missions", "stats", "body_morphs", "tattoos", "items", "locations", "vehicle_mod_items")) {
            $obj = $namesJson.$sec
            if ($obj) {
                if ($obj -is [System.Array]) {
                    foreach ($entry in $obj) {
                        if ($sec -eq "locations") {
                            if ($entry.name -and (([double]$entry.x -ne 0.0) -or ([double]$entry.y -ne 0.0) -or ([double]$entry.z -ne 0.0))) {
                                $namesCount++
                            }
                            continue
                        }
                        $h = $entry.item_hash
                        if (-not $h) { $h = $entry.expr_hash }
                        if (-not $h) { $h = $entry.dict_hash }
                        if (-not $h) { $h = $entry.script_hash }
                        if (-not $h) { $h = $entry.script_hash32 }
                        if (-not $h) { $h = $entry.hash64 }
                        if (-not $h) { $h = $entry.hash32 }
                        if (-not $h) { $h = $entry.hash }
                        $hs = "$h".Trim()
                        if ($hs -and ($hs -notmatch '^(0x)?0+$')) { $namesCount++ }
                    }
                } else {
                    foreach ($p in $obj.PSObject.Properties) {
                        $k = "$($p.Name)".Trim()
                        if ($k -and ($k -notmatch '^(0x)?0+$')) { $namesCount++ }
                    }
                }
            }
        }
    } catch {
        # Fallback for very large names.json files (>2 MB on Windows PowerShell 5.1).
        foreach ($hit in [regex]::Matches($namesRaw, '"0[xX][0-9a-fA-F]{1,16}"')) {
            if ($hit.Value -notmatch '"0[xX]0+"') { $namesCount++ }
        }
    }
    if ($namesCount -lt 10) {
        throw "Refusing to bundle empty names.json ($namesCount entries): $resolvedNamesPath"
    }
    Copy-Item -LiteralPath $resolvedNamesPath -Destination "$stage\karmaStuff\names.json" -Force
    Copy-Item -LiteralPath $resolvedNamesPath -Destination "$stage\config\names.json" -Force
    Write-Host "[Bundle] Bundled names.json ($namesCount catalog names, incl. v3.6.x/v3.7.x updater compat) in karmaStuff/ and config/." -ForegroundColor Green
}
# Never bundle generic AI fallback PNGs (assets\Previews).
# Always bundle NovoLokoLabs's real vehicle & weapon portrait cards (karmaStuff\Cards\) by default
# unless the caller explicitly passes -CardsPackZip "none".

$resolvedCardsZip = $CardsPackZip
if (-not $resolvedCardsZip) {
    $defaultCardsZip = Join-Path $RepoRoot "dist\KARMA-DX12-InfoCards-Pack-v1.0.zip"
    if (Test-Path -LiteralPath $defaultCardsZip -PathType Leaf) {
        $resolvedCardsZip = $defaultCardsZip
    }
}
if ($resolvedCardsZip -and ($resolvedCardsZip -ine "none")) {
    if (-not (Test-Path -LiteralPath $resolvedCardsZip -PathType Leaf)) {
        throw "CardsPackZip not found: $resolvedCardsZip"
    }
    $cardsStageDir = Join-Path $stage "karmaStuff\Cards"
    New-Item -ItemType Directory -Path $cardsStageDir -Force | Out-Null
    $cardsStageFull = (Resolve-Path -LiteralPath $cardsStageDir).Path.TrimEnd('\', '/')
    $cardFiles = 0
    $cardPngs = 0
    $cz = [System.IO.Compression.ZipFile]::OpenRead($resolvedCardsZip)
    try {
        foreach ($entry in $cz.Entries) {
            $normName = $entry.FullName.Replace('\', '/').TrimStart('/')
            if ($normName.EndsWith('/')) { continue }
            if ($normName -notmatch '^(?i)karmaStuff/Cards/(.+)$') { continue }
            $subRel = $Matches[1]
            if ($subRel -match '(^|/)\.\.(/|$)') { continue }
            if ($subRel -ieq 'README.txt') { continue }
            $destFile = Join-Path $cardsStageFull ($subRel.Replace('/', '\'))
            $destFull = [System.IO.Path]::GetFullPath($destFile)
            if (-not $destFull.StartsWith("$cardsStageFull\", [System.StringComparison]::OrdinalIgnoreCase)) { continue }
            $destParent = Split-Path -Parent $destFull
            if ($destParent -and (-not (Test-Path -LiteralPath $destParent -PathType Container))) {
                New-Item -ItemType Directory -Path $destParent -Force | Out-Null
            }
            [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $destFull, $true)
            $cardFiles++
            if ($subRel -match '\.(?i)png$') { $cardPngs++ }
        }
    } finally {
        $cz.Dispose()
    }
    if ($cardPngs -lt 10) {
        throw "CardsPackZip contained too few portrait card PNGs ($cardPngs): $resolvedCardsZip"
    }
    @'
KARMA DX12 - Vehicle & Weapon Portrait Info Cards (karmaStuff\Cards\)
=======================================================================

Contributed by NovoLokoLabs (600 vehicle PNGs + 207 weapon PNGs, 100% offline).
Portrait Info Cards are enabled by default in KARMA DX12 and can be toggled
anytime in-game under: Settings -> Show Item Preview PNGs.

- index.txt files map vehicle and weapon aliases to content-addressed PNGs.
- Names, ratings, and reference descriptions come from contributor-supplied
  reference data and are not queried from the running game.
- Zero network requests occur when displaying cards.
- Original image creators retain their respective rights.
'@ | Set-Content -LiteralPath (Join-Path $cardsStageFull "README.txt") -Encoding ASCII
    $cardFiles++
    Write-Host "[Bundle] Bundled $cardPngs Portrait Info Cards ($cardFiles files) in karmaStuff/Cards/ from $(Split-Path -Leaf $resolvedCardsZip)." -ForegroundColor Green
}

Copy-Item -LiteralPath "$RepoRoot\LICENSE"             -Destination "$stage\LICENSE" -Force
Copy-Item -LiteralPath "$RepoRoot\README.md"           -Destination "$stage\README.md" -Force
Copy-Item -LiteralPath "$RepoRoot\CHANGELOG.md"        -Destination "$stage\CHANGELOG.md" -Force

@"
KARMA DX12 ($Version) - All-In-One Quick Start (No Rust Needed!)
=================================================================

EASIEST WAY (Automatic 3-Mode Installer):
1. Unzip this entire folder anywhere on your PC.
2. Double-click Install-KARMA.cmd and pick your mode:
     [1] KARMA DX12 Trainer   (Solo mod menu)
     [2] KARMA Online Co-Op   (Pure 1:1 Shared World Co-Op)
     [3] Both                  (Trainer + Online Co-Op)
3. Select the folder that contains your Windows DirectX 12 engine or game .exe
   (NOT a game data folder, and NOT a desktop GUI launcher root -- if you pick
   a desktop launcher folder, Install-KARMA.cmd warns you and installs safely
   into mods\KARMADX12.dll + mods\karmaStuff\ or redirects to engines\*\bin\
   instead of dropping dxgi.dll beside the launcher!).

1-CLICK AUTO-UPDATER:
- Double-click Update-KARMA.cmd anytime (here or inside your runner folder) to check GitHub Releases and update while preserving your chosen mode and 100% of your configs, saves, outfits, loadouts, scripts, plugins & chained DLLs!

OR MANUAL DRAG-AND-DROP:
- Copy BOTH `dxgi.dll` AND the entire `karmaStuff` folder into the same folder as your DirectX 12 engine/game .exe (do NOT drop `dxgi.dll` beside a desktop GUI launcher EXE -- use `mods\KARMADX12.dll` + `mods\karmaStuff\` or the actual `engines\*\bin\` folder instead)!
- Release ZIPs bundle `karmaStuff\karmaConfig.example.ini` instead of `karmaConfig.ini`, so extracting over an existing install never wipes your settings or keybinds. On a fresh install, `Install-KARMA.cmd` seeds `karmaConfig.ini` from the example template, or KARMA creates it automatically on first launch.
- Already using OptiScaler, ReShade, or another `dxgi.dll` mod? Run Install-KARMA.cmd and pick [1] Install as version.dll (keeps your existing dxgi.dll untouched!). NEVER rename dxgi.dll to a random DLL name (Windows checks export tables, so random names will not load; only dxgi.dll, version.dll, or mods\KARMADX12.dll for mods\/ASI loaders work!).

TO UNINSTALL:
- Double-click Uninstall-KARMA.cmd right here in this folder (auto-detects installed engine folders and cleanly removes dxgi.dll, karmaStuff & Uninstall-KARMA.cmd without touching game files or saves!).

IN-GAME:
- Press F7 (or RB + D-Pad Down / R1 + D-Pad Down on controller; customizable or toggleable in Settings) to open/close.
- Press F6 to warp straight to your map waypoint (Shift+F6 opens Waypoint Manager).
- Press Ctrl + F7 to hot-reload config, rvas.json, names.json, languages & scripts live.
- Troubleshooting: check karmaStuff\karma_proxy.log right after launching!
- Discord: https://discord.gg/P5yrCNCDFT
"@ | Set-Content -LiteralPath "$stage\README.txt" -Encoding ASCII

if (Test-Path -LiteralPath "$stage\karmaStuff\karmaConfig.ini") {
    throw "Refusing to bundle karmaStuff\karmaConfig.ini inside Release ZIP (would overwrite existing user settings on manual extract; bundle karmaConfig.example.ini only)."
}
if (Test-Path -LiteralPath "$stage\bins\both\dxgi.dll") {
    throw "Refusing to bundle redundant duplicate bins\both\dxgi.dll (root dxgi.dll is already the combined proxy-dxgi build)."
}

$entryCount = New-PosixZipFromStage -StageDir $stage -PkgRootName $pkgName -ZipPath $zipPath
$szMB = [math]::Round((Get-Item -LiteralPath $zipPath).Length / 1MB, 2)
Write-Host "Packaged POSIX Release ZIP: $zipPath ($szMB MB, $entryCount entries, 0 backslashes)" -ForegroundColor Green
[void]$generatedArtifacts.Add($zipPath)
}

$shouldPackageOnline = $PackageOnlineStandalone -or $OnlineOnly
if (-not $shouldPackageOnline -and $BuildAllModes) {
    $autoLauncher = if ($LauncherExe) { $LauncherExe } else { "$RepoRoot\target\release\karma-online-launcher.exe" }
    $autoServer   = if ($ServerExe)   { $ServerExe }   else { "$RepoRoot\target\release\karma-server.exe" }
    if ((Test-Path -LiteralPath $autoLauncher -PathType Leaf) -and (Test-Path -LiteralPath $autoServer -PathType Leaf)) {
        $shouldPackageOnline = $true
    }
}

if ($shouldPackageOnline) {
    $onlinePkgName = "KARMA-Online-$Version-Windows-x64"
    $onlineStage   = Join-Path $OutDir $onlinePkgName
    $onlineZipPath = Join-Path $OutDir "$onlinePkgName.zip"

    $resolvedLauncher = if ($LauncherExe) { $LauncherExe } else { "$RepoRoot\target\release\karma-online-launcher.exe" }
    $resolvedServer   = if ($ServerExe)   { $ServerExe }   else { "$RepoRoot\target\release\karma-server.exe" }
    $resolvedOnlineDll = if ($OnlineDll)  { $OnlineDll }   else { "$RepoRoot\target\release\variants\online\dxgi.dll" }

    if (-not (Test-Path -LiteralPath $resolvedLauncher -PathType Leaf)) {
        throw "KARMA Online launcher binary not found: $resolvedLauncher (build with: cargo build --release -p karma-launcher --bin karma-online-launcher)"
    }
    if (-not (Test-Path -LiteralPath $resolvedServer -PathType Leaf)) {
        throw "KARMA Online server binary not found: $resolvedServer (build with: cargo build --release -p karma-server --bin karma-server)"
    }
    if (-not (Test-Path -LiteralPath $resolvedOnlineDll -PathType Leaf)) {
        throw "KARMA Online zero-cheats dxgi.dll not found: $resolvedOnlineDll (build with: cargo rustc --release -p karma-dx12-proxy --no-default-features --features coop-standalone,proxy-dxgi --lib)"
    }

    Remove-Item $onlineStage, $onlineZipPath -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Path "$onlineStage\bins\online", "$onlineStage\resources", "$onlineStage\docs", "$onlineStage\scripts" -Force | Out-Null

    Copy-Item -LiteralPath $resolvedLauncher  -Destination "$onlineStage\karma-online-launcher.exe" -Force
    Copy-Item -LiteralPath $resolvedServer    -Destination "$onlineStage\karma-server.exe" -Force
    Copy-Item -LiteralPath $resolvedOnlineDll -Destination "$onlineStage\bins\online\dxgi.dll" -Force

    foreach ($resName in @("freeroam-core", "rp-starter")) {
        $resSrc = Join-Path "$RepoRoot\examples\server-resources" $resName
        if (Test-Path -LiteralPath $resSrc -PathType Container) {
            Copy-TreeLiteral $resSrc (Join-Path "$onlineStage\resources" $resName)
        }
    }
    foreach ($oDoc in @("DEDICATED_SERVERS.md", "LUA_SCRIPTING.md", "MULTIPLAYER.md", "RELAY_HOSTING.md")) {
        $oDocSrc = Join-Path "$RepoRoot\docs" $oDoc
        if (Test-Path -LiteralPath $oDocSrc -PathType Leaf) {
            Copy-Item -LiteralPath $oDocSrc -Destination (Join-Path "$onlineStage\docs" $oDoc) -Force
        }
    }
    if (Test-Path -LiteralPath "$RepoRoot\scripts\deploy-server-ubuntu.sh" -PathType Leaf) {
        Copy-Item -LiteralPath "$RepoRoot\scripts\deploy-server-ubuntu.sh" -Destination "$onlineStage\scripts\deploy-server-ubuntu.sh" -Force
    }
    if (Test-Path -LiteralPath "$RepoRoot\scripts\Update-KARMA-Online.cmd" -PathType Leaf) {
        Copy-Item -LiteralPath "$RepoRoot\scripts\Update-KARMA-Online.cmd" -Destination "$onlineStage\Update-KARMA-Online.cmd" -Force
    }
    Copy-Item -LiteralPath "$RepoRoot\LICENSE" -Destination "$onlineStage\LICENSE" -Force

    @"
KARMA ONLINE ($Version) - Standalone Server Browser & Dedicated Server
=======================================================================

WHAT IS INSIDE:
- karma-online-launcher.exe  Desktop Server Browser, Character & Host Launcher
- karma-server.exe           Dedicated Multiplayer Server (SQLite + Lua 5.4)
- bins\online\dxgi.dll        Online-Only client DLL (zero trainer cheats)
- Update-KARMA-Online.cmd    1-click updater (preserves profile, server.toml, DB & Lua resources)
- resources\freeroam-core\    Example freeroam Lua resource (/tp, /car, /pay, /inv)
- resources\rp-starter\       Example roleplay Lua resource (paycheck, /shop, /buy, /me)
- docs\DEDICATED_SERVERS.md   Dedicated server setup, server.toml & SQLite guide
- docs\LUA_SCRIPTING.md       Lua 5.4 server scripting reference

QUICK START (PLAYERS):
1. Extract this entire folder anywhere on your PC.
2. Open `karma-online-launcher.exe`.
3. In the `Settings` tab, select your DirectX 12 runner `.exe` (and choose
   `dxgi.dll` or `version.dll` coexistence if you already use another DXGI mod).
4. Open the `Servers` tab, pick a server, and click `Join`.

QUICK START (SERVER HOSTS):
- Windows (GUI): Open the `Host` tab inside `karma-online-launcher.exe` and click `Start Server`.
- Windows (CLI): Run `.\karma-server.exe` once to generate `server.toml`, edit it, and run again.
- Ubuntu Linux:  Run `sudo bash scripts/deploy-server-ubuntu.sh` (see `docs\DEDICATED_SERVERS.md`).

Community & support: https://discord.gg/P5yrCNCDFT
"@ | Set-Content -LiteralPath "$onlineStage\README.txt" -Encoding ASCII

    $onlineEntries = New-PosixZipFromStage -StageDir $onlineStage -PkgRootName $onlinePkgName -ZipPath $onlineZipPath
    $onlineSzMB = [math]::Round((Get-Item -LiteralPath $onlineZipPath).Length / 1MB, 2)
    Write-Host "Packaged POSIX Online Standalone ZIP: $onlineZipPath ($onlineSzMB MB, $onlineEntries entries, 0 backslashes)" -ForegroundColor Green
    [void]$generatedArtifacts.Add($onlineZipPath)
}

if ($generatedArtifacts.Count -gt 0) {
    $shaPath = Join-Path $OutDir "SHA256SUMS.txt"
    $sumLines = New-Object System.Collections.ArrayList
    foreach ($artPath in @($generatedArtifacts | Sort-Object { Split-Path -Leaf $_ })) {
        if ($artPath -and (Test-Path -LiteralPath $artPath -PathType Leaf)) {
            $hashHex = (Get-FileHash -LiteralPath $artPath -Algorithm SHA256).Hash.ToLowerInvariant()
            $artName = Split-Path -Leaf $artPath
            [void]$sumLines.Add("$hashHex  $artName")
        }
    }
    if ($sumLines.Count -gt 0) {
        $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
        [System.IO.File]::WriteAllText($shaPath, (($sumLines -join "`n") + "`n"), $utf8NoBom)
        Write-Host "Wrote checksums: $shaPath ($($sumLines.Count) file(s))" -ForegroundColor Green
    }
}
