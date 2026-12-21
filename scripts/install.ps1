<#
.SYNOPSIS
    Universal Windows installer for KARMA DX12 (`dxgi.dll` drop-in proxy + standalone preview).
.DESCRIPTION
    Builds `dxgi.dll` and `karma-preview.exe`, stages `karmaStuff/` (config, 32 studio preview
    PNGs, Fonts, Sounds, saves, and `rvas.example.json`), and installs drop-in `dxgi.dll` into
    any DirectX 12 game or runner folder -- or launches the standalone desktop preview window.
.EXAMPLE
    .\scripts\install.ps1 -Interactive
.EXAMPLE
    .\scripts\install.ps1 -GameDir "C:\Games\MyDX12Game"
.EXAMPLE
    .\scripts\install.ps1 -LaunchPreview
.EXAMPLE
    .\scripts\install.ps1 -Uninstall -GameDir "C:\Games\MyDX12Game"
#>
param(
    [string]$GameDir = "",
    [string]$InstallDir = "",
    [ValidateSet("", "trainer", "online", "both")]
    [string]$Mode = "",
    [ValidateSet("", "dxgi", "version", "mods")]
    [string]$ProxyName = "",
    [switch]$WithChaosPack,
    [switch]$Interactive,
    [switch]$Uninstall,
    [switch]$Update,
    [switch]$ForceUpdate,
    [switch]$SkipBuild,
    [switch]$LaunchPreview,
    [switch]$AllowCoopFirewall,
    [switch]$RemoveCoopFirewall
)

$ErrorActionPreference = 'Stop'
$SCRIPT_VERSION = "v4.3.2"
$RepoRoot = (Resolve-Path -LiteralPath (Split-Path -Parent $PSScriptRoot)).Path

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
            if ($item.Extension -match '^(?i)\.(dll|exe)$') {
                if (-not (Copy-FileSafeHotSwap $item.FullName $dstPath $DstDir)) {
                    exit 1
                }
            } else {
                if (Test-Path -LiteralPath $dstPath -PathType Leaf) {
                    try {
                        $fi = Get-Item -LiteralPath $dstPath -Force -ErrorAction SilentlyContinue
                        if ($fi -and $fi.IsReadOnly) { $fi.IsReadOnly = $false }
                    } catch {}
                }
                Copy-Item -LiteralPath $item.FullName -Destination $dstPath -Force
            }
        }
    }
}

function Unblock-KARMAFiles([string]$RootDir) {
    if (-not $RootDir -or (-not (Test-Path -LiteralPath $RootDir -PathType Container))) { return }
    try {
        foreach ($f in @(Get-ChildItem -LiteralPath $RootDir -Recurse -File -ErrorAction SilentlyContinue | Where-Object {
            ($_.Extension -match '^\.(dll|exe|ps1|cmd|bat|json)$')
        })) {
            try { Unblock-File -LiteralPath $f.FullName -ErrorAction SilentlyContinue } catch {}
        }
    } catch {}
}

function Copy-FileSafeHotSwap([string]$SrcPath, [string]$DstPath, [string]$TargetDir = "") {
    if (-not $SrcPath -or (-not $DstPath)) { return $false }
    $destDir = if ($TargetDir) { $TargetDir } else { Split-Path -Parent $DstPath }
    $leaf = Split-Path -Leaf $DstPath

    # 1. Best-effort cleanup of stale *.old* leftovers from previous hot-swap updates.
    if ($destDir -and (Test-Path -LiteralPath $destDir -PathType Container)) {
        foreach ($stale in @(Get-ChildItem -LiteralPath $destDir -Filter "$leaf.old*" -File -Force -ErrorAction SilentlyContinue)) {
            try {
                if ($stale.IsReadOnly) { $stale.IsReadOnly = $false }
                Remove-Item -LiteralPath $stale.FullName -Force -ErrorAction SilentlyContinue
            } catch {}
        }
    }

    if (Test-Path -LiteralPath $DstPath -PathType Leaf) {
        try {
            $fi = Get-Item -LiteralPath $DstPath -Force -ErrorAction SilentlyContinue
            if ($fi -and $fi.IsReadOnly) {
                $fi.IsReadOnly = $false
                Write-Host "[Repair] Cleared Read-Only attribute on existing $DstPath" -ForegroundColor Yellow
            }
        } catch {}
    }

    # 2. Fast path: standard Copy-Item -Force.
    try {
        Copy-Item -LiteralPath $SrcPath -Destination $DstPath -Force -ErrorAction Stop
        return $true
    } catch {
        $copyErr = $_
        $isLockErr = ($copyErr.Exception -is [System.IO.IOException]) -or
                     ($copyErr.Exception -is [System.UnauthorizedAccessException])

        # 3. NTFS hot-swap for locked/in-use mapped binaries (Windows allows renaming mapped DLLs/EXEs in-place!).
        if ($isLockErr -and (Test-Path -LiteralPath $DstPath -PathType Leaf)) {
            $stamp = (Get-Date).ToString("yyyyMMdd_HHmmss") + "_" + $PID
            $oldDst = "$DstPath.old.$stamp"
            $suffix = 0
            while (Test-Path -LiteralPath $oldDst) {
                $suffix++
                $oldDst = "$DstPath.old.${stamp}_$suffix"
            }
            $moved = $false
            try {
                Move-Item -LiteralPath $DstPath -Destination $oldDst -Force -ErrorAction Stop
                $moved = $true
                Copy-Item -LiteralPath $SrcPath -Destination $DstPath -Force -ErrorAction Stop
                $oldLeaf = Split-Path -Leaf $oldDst
                Write-Host "[Note] Replaced in-use $leaf via hot-swap (old copy moved to $oldLeaf -- restart your launcher/game to load the update)." -ForegroundColor Yellow
                return $true
            } catch {
                if ($moved -and (-not (Test-Path -LiteralPath $DstPath -PathType Leaf)) -and (Test-Path -LiteralPath $oldDst -PathType Leaf)) {
                    try { Move-Item -LiteralPath $oldDst -Destination $DstPath -Force -ErrorAction SilentlyContinue } catch {}
                }
            }
        }

        # 4. Exclusive non-delete lock or permission failure: report cleanly without a raw PowerShell stack trace!
        $lockers = New-Object System.Collections.Generic.List[string]
        $seenLockers = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
        try {
            $checkDirs = New-Object System.Collections.Generic.List[string]
            if ($destDir) {
                $normDir = $destDir.TrimEnd('\') + '\'
                $checkDirs.Add($normDir)
                if ((Split-Path -Leaf $destDir) -match '^(?i)bins?$') {
                    $parentDir = Split-Path -Parent $destDir
                    if ($parentDir -and $parentDir.Length -gt 3) {
                        $checkDirs.Add(($parentDir.TrimEnd('\') + '\'))
                    }
                }
            }
            foreach ($p in @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)) {
                if (-not $p.ExecutablePath) { continue }
                foreach ($cd in $checkDirs) {
                    if ($p.ExecutablePath.StartsWith($cd, [System.StringComparison]::OrdinalIgnoreCase)) {
                        $lbl = "{0} (PID {1})" -f $p.Name, $p.ProcessId
                        if ($seenLockers.Add($lbl)) { $lockers.Add($lbl) }
                        break
                    }
                }
            }
        } catch {}

        Write-Host ""
        Write-Host "  [!] Could not update '$DstPath' -- the file is exclusively locked by another app or access was denied." -ForegroundColor Red
        if ($lockers.Count -gt 0) {
            Write-Host ("      Running app(s) inside this folder: {0}" -f ($lockers -join ", ")) -ForegroundColor Yellow
            Write-Host ("      Please close {0} completely (check Task Manager if needed), then re-run Install-KARMA.cmd / Update-KARMA.cmd." -f ($lockers -join ", ")) -ForegroundColor Yellow
        } else {
            Write-Host "      Please close your running launcher/game completely (check Task Manager if needed), then re-run Install-KARMA.cmd / Update-KARMA.cmd." -ForegroundColor Yellow
        }
        Write-Host "      (If installed under Program Files, right-click Install-KARMA.cmd / Update-KARMA.cmd -> Run as Administrator.)" -ForegroundColor DarkGray
        Write-Host ""
        return $false
    }
}

function Copy-ProxyDllSafe([string]$SrcDll, [string]$DstDll, [string]$TargetDir) {
    if (-not (Copy-FileSafeHotSwap $SrcDll $DstDll $TargetDir)) {
        exit 1
    }
}

$COOP_FW_RULE_NAME = "KARMA DX12 Co-Op UDP"
$LEGACY_COOP_FW_RULE_NAME = "KARMA DX12 P2P Co-Op (UDP 7788/27016/27019)"
$COOP_FW_UDP_PORTS = "7788,27016-27020"
$COOP_FW_PROFILES = "private,domain"

function Test-IsAdministrator {
    try {
        $id = [System.Security.Principal.WindowsIdentity]::GetCurrent()
        $pr = New-Object System.Security.Principal.WindowsPrincipal($id)
        return $pr.IsInRole([System.Security.Principal.WindowsBuiltInRole]::Administrator)
    } catch {
        return $false
    }
}

function Test-FirewallRuleExists([string]$RuleName) {
    if (-not $RuleName) { return $false }
    $prevEap = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        $null = & netsh advfirewall firewall show rule name="$RuleName" 2>$null
        return ($LASTEXITCODE -eq 0)
    } catch {
        return $false
    } finally {
        $ErrorActionPreference = $prevEap
    }
}

function Test-CoopFirewallRuleExists([switch]$IncludeLegacy) {
    if (Test-FirewallRuleExists $COOP_FW_RULE_NAME) { return $true }
    if ($IncludeLegacy -and (Test-FirewallRuleExists $LEGACY_COOP_FW_RULE_NAME)) { return $true }
    return $false
}

function Invoke-CoopFirewallRule([switch]$Remove, [switch]$NoElevate) {
    if (-not (Test-IsAdministrator)) {
        if ($NoElevate) {
            if ($Remove) {
                Write-Host "  [Firewall] Not elevated -- skipped removing '$COOP_FW_RULE_NAME' (re-run as Administrator or run scripts\install.ps1 -RemoveCoopFirewall to remove it)." -ForegroundColor Yellow
            } else {
                Write-Host "  [Firewall] Not elevated -- skipped adding '$COOP_FW_RULE_NAME' (UDP $COOP_FW_UDP_PORTS; Private/Domain). Run Install-KARMA.cmd -> [5] as Admin if LAN peers cannot connect." -ForegroundColor Yellow
            }
            return $false
        }
        $flag = if ($Remove) { "-RemoveCoopFirewall" } else { "-AllowCoopFirewall" }
        Write-Host ""
        if ($Remove) {
            Write-Host "  [Firewall] Requesting Administrator permission to remove '$COOP_FW_RULE_NAME'..." -ForegroundColor Yellow
        } else {
            Write-Host "  [Firewall] Requesting Administrator permission to allow Co-Op UDP ports $COOP_FW_UDP_PORTS (Private/Domain)..." -ForegroundColor Cyan
        }
        try {
            $argList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"", $flag)
            $proc = Start-Process -FilePath "powershell.exe" -ArgumentList $argList -Verb RunAs -Wait -PassThru
            if ($proc.ExitCode -eq 0) {
                if ($Remove) {
                    Write-Host "  [Firewall] Removed Windows Defender Firewall rule '$COOP_FW_RULE_NAME'." -ForegroundColor Green
                } else {
                    Write-Host "  [Firewall] Allowed Inbound UDP $COOP_FW_UDP_PORTS on Private/Domain ('$COOP_FW_RULE_NAME')!" -ForegroundColor Green
                }
                return $true
            } else {
                Write-Host "  [Firewall] Elevated netsh exited with code $($proc.ExitCode)." -ForegroundColor Yellow
                return $false
            }
        } catch {
            Write-Host "  [Firewall] Elevation cancelled or unavailable ($($_.Exception.Message))." -ForegroundColor Yellow
            return $false
        }
    }

    $prevEap = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        # Remove any prior current/legacy rules so re-running stays idempotent (zero duplicates).
        $null = & netsh advfirewall firewall delete rule name="$COOP_FW_RULE_NAME" 2>$null
        $null = & netsh advfirewall firewall delete rule name="$LEGACY_COOP_FW_RULE_NAME" 2>$null
        if ($Remove) {
            Write-Host "[Firewall] Removed Windows Defender Firewall rule '$COOP_FW_RULE_NAME'." -ForegroundColor Green
            return $true
        }

        $null = & netsh advfirewall firewall add rule name="$COOP_FW_RULE_NAME" dir=in action=allow protocol=UDP localport=$COOP_FW_UDP_PORTS profile=$COOP_FW_PROFILES enable=yes 2>$null
        $rcIn = $LASTEXITCODE
        if ($rcIn -ne 0) {
            if ($NoElevate) {
                Write-Host "  [Firewall] Note: Could not configure '$COOP_FW_RULE_NAME' automatically (netsh exit $rcIn) -- run Install-KARMA.cmd -> [5] as Admin if LAN discovery is blocked." -ForegroundColor Yellow
                return $false
            }
            throw "netsh advfirewall failed (in=$rcIn)"
        }
        Write-Host "[Firewall] Added Windows Defender Firewall inbound rule '$COOP_FW_RULE_NAME' (UDP $COOP_FW_UDP_PORTS; Private/Domain)." -ForegroundColor Green
        return $true
    } finally {
        $ErrorActionPreference = $prevEap
    }
}

function Ensure-CoopLanFirewallForInstall([string]$ModeKey, [bool]$AllowPrompt = $false) {
    $normMode = if ($ModeKey) { $ModeKey.Trim().ToLowerInvariant() } else { "" }
    if ($normMode -ne "both" -and $normMode -ne "online") {
        # NEVER touch Windows Defender Firewall in Trainer-Only mode.
        return "skipped-trainer"
    }

    if (Test-FirewallRuleExists $COOP_FW_RULE_NAME) {
        Write-Host "[Firewall] Windows Defender Firewall rule '$COOP_FW_RULE_NAME' (UDP $COOP_FW_UDP_PORTS; Private/Domain) is already configured." -ForegroundColor Green
        return "already-present"
    }

    if (Test-IsAdministrator) {
        if (Invoke-CoopFirewallRule -NoElevate) {
            return "applied"
        }
        return "skipped-error"
    }

    # Not elevated: NEVER prompt UAC unexpectedly or fail install.
    if ($AllowPrompt) {
        Write-Host ""
        Write-Host "  [Firewall] LAN Co-Op inbound rule '$COOP_FW_RULE_NAME' (UDP $COOP_FW_UDP_PORTS; Private/Domain) requires Administrator." -ForegroundColor Yellow
        $fwAns = (Read-Host "  Add Windows Defender Firewall rule for LAN Co-Op now (prompts UAC)? [y/N]").Trim()
        if ($fwAns -ieq "Y" -or $fwAns -ieq "YES") {
            if (Invoke-CoopFirewallRule) {
                return "applied-elevated"
            }
            return "declined-uac"
        }
        Write-Host "  [Firewall] Skipped (not elevated; run Install-KARMA.cmd -> [5] anytime if LAN peers cannot see your lobby)." -ForegroundColor DarkGray
        return "skipped-not-elevated"
    }

    Write-Host "[Firewall] Skipped LAN inbound rule '$COOP_FW_RULE_NAME' (not elevated; run Install-KARMA.cmd -> [5] as Admin if LAN peers cannot connect)." -ForegroundColor Yellow
    return "skipped-not-elevated"
}

function Show-Banner {
    Write-Host ""
    Write-Host "  ================================================" -ForegroundColor Cyan
    Write-Host "    KARMA DX12 - Universal DirectX 12 Installer" -ForegroundColor Cyan
    Write-Host "  ================================================" -ForegroundColor Cyan
    Write-Host ""
}

function Pick-FolderDialog([string]$Title) {
    try {
        Add-Type -AssemblyName System.Windows.Forms | Out-Null
        $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
        $dlg.Description = $Title
        $dlg.ShowNewFolderButton = $false
        if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
            return $dlg.SelectedPath
        }
    } catch {}
    return ""
}

function Resolve-Binaries {
    $dll = @(
        "$RepoRoot\dxgi.dll",
        "$RepoRoot\target\release\dxgi.dll"
    ) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    $exe = @(
        "$RepoRoot\karma-preview.exe",
        "$RepoRoot\target\release\karma-preview.exe"
    ) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    return @{ Dll = $dll; Exe = $exe }
}

function Test-IsRunningInsideZipTemp {
    foreach ($p in @($RepoRoot, $PSScriptRoot)) {
        if (-not $p) { continue }
        if (($p -match '(?i)\\AppData\\Local\\Temp\\.*\.zip(\\|$)') -or
            ($p -match '(?i)\\Temp\\Temp\d+_') -or
            ($p -match '(?i)\\Temp\\Rar\$') -or
            ($p -match '(?i)\\Temp\\7z[A-Za-z0-9]+(\\|$)')) {
            return $true
        }
    }
    return $false
}

function Throw-MissingDxgiDiagnosis {
    $releasesUrl = "https://github.com/cxq9dev/KARMA/releases/latest"
    if (Test-IsRunningInsideZipTemp) {
        Write-Host ""
        Write-Host "  ==========================================================================" -ForegroundColor Red
        Write-Host "   [!] YOU RAN Install-KARMA.cmd FROM INSIDE THE .ZIP!" -ForegroundColor Red
        Write-Host "  ==========================================================================" -ForegroundColor Red
        Write-Host "   You ran Install-KARMA.cmd from INSIDE the .zip! Close this window," -ForegroundColor Yellow
        Write-Host "   right-click the .zip -> Extract All, then run Install-KARMA.cmd from" -ForegroundColor Yellow
        Write-Host "   the extracted folder. (You NEVER need Rust or 'cargo'.)" -ForegroundColor Yellow
        Write-Host ""
        throw "You ran Install-KARMA.cmd from INSIDE the .zip ('$RepoRoot')! Close this window, right-click the .zip -> Extract All, then run Install-KARMA.cmd from the extracted folder."
    }

    $hasExtractedReleaseMarkers =
        (Test-Path -LiteralPath (Join-Path $RepoRoot "karmaStuff") -PathType Container) -or
        (Test-Path -LiteralPath (Join-Path $RepoRoot "Uninstall-KARMA.cmd") -PathType Leaf)

    if ($hasExtractedReleaseMarkers) {
        Write-Host ""
        Write-Host "  ==========================================================================" -ForegroundColor Red
        Write-Host "   [!] Windows Defender / your antivirus quarantined 'dxgi.dll' after extracting!" -ForegroundColor Red
        Write-Host "  ==========================================================================" -ForegroundColor Red
        Write-Host "   Your extracted Release folder has karmaStuff\ / Uninstall-KARMA.cmd, so" -ForegroundColor White
        Write-Host "   you downloaded the right .zip -- but your antivirus removed 'dxgi.dll'." -ForegroundColor White
        Write-Host ""
        Write-Host "   Fix in 3 quick steps:" -ForegroundColor Yellow
        Write-Host "     1. Open Windows Security -> Virus & threat protection -> Protection history" -ForegroundColor Cyan
        Write-Host "     2. Find the blocked 'dxgi.dll' entry -> click Actions -> Restore" -ForegroundColor Cyan
        Write-Host "     3. Or add a folder exclusion for '$RepoRoot' and re-extract the .zip" -ForegroundColor Cyan
        Write-Host ""
        Write-Host "   You can also grab the latest release anytime from:" -ForegroundColor Gray
        Write-Host "     -> $releasesUrl" -ForegroundColor Cyan
        Write-Host ""
        throw "Windows Defender / your antivirus quarantined 'dxgi.dll' in '$RepoRoot'! Open Windows Security -> Virus & threat protection -> Protection history -> Restore 'dxgi.dll' (or add a folder exclusion and re-extract the Release .zip from $releasesUrl)."
    }

    Write-Host ""
    Write-Host "  ==========================================================================" -ForegroundColor Yellow
    Write-Host "   [!] Wrong download -- 'dxgi.dll' is NOT in GitHub's 'Code -> Download ZIP'!" -ForegroundColor Yellow
    Write-Host "  ==========================================================================" -ForegroundColor Yellow
    Write-Host "   It looks like you downloaded GitHub's green 'Code -> Download ZIP' source" -ForegroundColor White
    Write-Host "   archive instead of the prebuilt Release .zip. No Rust or Cargo.toml is needed!" -ForegroundColor White
    Write-Host ""
    Write-Host "   Download the prebuilt Release archive from Releases instead:" -ForegroundColor Gray
    Write-Host "     -> KARMA-DX12-$SCRIPT_VERSION-Windows-x64.zip  (no Rust/Cargo.toml required!)" -ForegroundColor Cyan
    Write-Host "     -> $releasesUrl" -ForegroundColor Cyan
    Write-Host ""
    if (-not $NonInteractive) {
        $openRel = Read-Host "   Open the GitHub Releases download page in your browser now? [Y/n]"
        if (-not $openRel -or $openRel.Trim().ToLowerInvariant().StartsWith("y")) {
            try { Start-Process $releasesUrl } catch {}
        }
    }
    throw "Missing prebuilt dxgi.dll in '$RepoRoot'. Do NOT use GitHub's green 'Code -> Download ZIP' button -- no Rust or Cargo.toml is needed! Download 'KARMA-DX12-$SCRIPT_VERSION-Windows-x64.zip' from $releasesUrl and extract it first."
}

function Assert-PrebuiltInstallReady {
    if (Test-IsRunningInsideZipTemp) {
        Throw-MissingDxgiDiagnosis
    }
    if ($SkipBuild) { return }
    $bins = Resolve-Binaries
    if ($bins.Dll) { return }
    $hasCoreSource = (Test-Path -LiteralPath (Join-Path $RepoRoot "Cargo.toml") -PathType Leaf) -and (Test-Path -LiteralPath (Join-Path $RepoRoot "proxy\Cargo.toml") -PathType Leaf)
    if (-not $hasCoreSource) {
        Throw-MissingDxgiDiagnosis
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Throw-MissingDxgiDiagnosis
    }
}

function Ensure-Built {
    param([switch]$RequirePreview)
    if (Test-IsRunningInsideZipTemp) {
        Throw-MissingDxgiDiagnosis
    }
    $bins = Resolve-Binaries
    if (-not $RequirePreview) {
        if ($bins.Dll -and ($bins.Dll -eq "$RepoRoot\dxgi.dll")) {
            Write-Host "[Ready] Using prebuilt Release dxgi.dll (no Rust required)." -ForegroundColor Green
            return $bins
        }
    } else {
        if ($bins.Exe -and ($bins.Exe -eq "$RepoRoot\karma-preview.exe")) {
            Write-Host "[Ready] Using prebuilt karma-preview.exe (no Rust required)." -ForegroundColor Green
            return $bins
        }
    }
    if ($SkipBuild) {
        Write-Host "[Build] Skipped (-SkipBuild)." -ForegroundColor Yellow
        return $bins
    }
    $hasCoreSource = (Test-Path -LiteralPath (Join-Path $RepoRoot "Cargo.toml") -PathType Leaf) -and (Test-Path -LiteralPath (Join-Path $RepoRoot "proxy\Cargo.toml") -PathType Leaf)
    if (-not $hasCoreSource) {
        if ($RequirePreview -and $bins.Exe) {
            Write-Host "[Ready] Using existing karma-preview.exe (no Rust required)." -ForegroundColor Green
            return $bins
        }
        if ((-not $RequirePreview) -and $bins.Dll) {
            Write-Host "[Ready] Using existing dxgi.dll (no Rust required)." -ForegroundColor Green
            return $bins
        }
        Throw-MissingDxgiDiagnosis
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        if ($RequirePreview) {
            if ($bins.Exe) {
                Write-Host "[Ready] Using existing karma-preview.exe (no Rust required)." -ForegroundColor Green
                return $bins
            }
            Write-Host ""
            Write-Host "  [Info] Standalone Desktop Preview (karma-preview.exe) is not present in this folder" -ForegroundColor Yellow
            Write-Host "         (developer-only tool not required to play) and Rust/Cargo is not installed." -ForegroundColor Yellow
            if ($bins.Dll) {
                Write-Host "         Your prebuilt dxgi.dll IS ready right here! Re-run Install-KARMA.cmd and press [1]" -ForegroundColor Green
                Write-Host "         to install KARMA DX12 into your DirectX 12 game or runner folder." -ForegroundColor Green
            } else {
                Write-Host "         Download the prebuilt Release .zip from GitHub Releases and press [1] to install." -ForegroundColor Cyan
            }
            Write-Host ""
            return $bins
        }
        if ($bins.Dll) {
            Write-Host "[Ready] Using existing dxgi.dll (no Rust required)." -ForegroundColor Green
            return $bins
        }
        Throw-MissingDxgiDiagnosis
    }
    Write-Host "[Build] Building dxgi.dll + karma-preview.exe (cargo build --release)..." -ForegroundColor Green
    Push-Location $RepoRoot
    try {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed (exit $LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
    $bins = Resolve-Binaries
    if (-not $bins.Dll) { throw "Expected dxgi.dll after build." }
    if ($RequirePreview -and (-not $bins.Exe)) { throw "Expected karma-preview.exe after build." }
    return $bins
}

function Get-RvaSchemaVersion([string]$Path) {
    if (-not $Path -or (-not (Test-Path -LiteralPath $Path -PathType Leaf))) { return 0 }
    try {
        $j = Get-Content -LiteralPath $Path -Raw -ErrorAction Stop | ConvertFrom-Json
        if ($null -ne $j.schema_version) {
            return [int]$j.schema_version
        }
        return 0
    } catch {
        return 0
    }
}

function Get-PopulatedRvaCount([string]$Path) {
    if (-not $Path -or (-not (Test-Path -LiteralPath $Path))) { return 0 }
    try {
        $j = Get-Content -LiteralPath $Path -Raw -ErrorAction Stop | ConvertFrom-Json
        $n = 0
        foreach ($sec in @("globals", "offsets", "hooks", "functions")) {
            $obj = $j.$sec
            if ($obj) {
                foreach ($p in $obj.PSObject.Properties) {
                    $v = $p.Value
                    if ($null -eq $v) { continue }
                    $s = "$v".Trim()
                    if ($s -and ($s -notmatch '^(0x)?0+$')) {
                        $n++
                    }
                }
            }
        }
        if ($j.builtin_cheat_vehicles) {
            $n += @($j.builtin_cheat_vehicles).Count
        }
        return $n
    } catch {
        return 0
    }
}

function Get-PopulatedNamesCount([string]$Path) {
    if (-not $Path -or (-not (Test-Path -LiteralPath $Path))) { return 0 }
    try {
        $raw = Get-Content -LiteralPath $Path -Raw -Encoding UTF8 -ErrorAction Stop
        if (-not $raw) { return 0 }
        try {
            $j = $raw | ConvertFrom-Json
            $n = 0
            foreach ($sec in @("peds", "vehicles", "weapons", "outfits", "animations", "wardrobe_items", "missions", "stats", "body_morphs", "tattoos", "items", "locations", "vehicle_mod_items")) {
                $obj = $j.$sec
                if ($obj) {
                    if ($obj -is [System.Array]) {
                        foreach ($entry in $obj) {
                            if ($sec -eq "locations") {
                                if ($entry.name -and (([double]$entry.x -ne 0.0) -or ([double]$entry.y -ne 0.0) -or ([double]$entry.z -ne 0.0))) {
                                    $n++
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
                            if ($hs -and ($hs -notmatch '^(0x)?0+$')) {
                                $n++
                            }
                        }
                    } else {
                        foreach ($p in $obj.PSObject.Properties) {
                            $k = "$($p.Name)".Trim()
                            if ($k -and ($k -notmatch '^(0x)?0+$')) {
                                $n++
                            }
                        }
                    }
                }
            }
            return $n
        } catch {
            # Fallback for very large names.json files (>2 MB on Windows PowerShell 5.1).
            $m = [regex]::Matches($raw, '"(?:0[xX][0-9a-fA-F]{1,16}|item_hash|dict_hash)"\s*:\s*(?:"0[xX][0-9a-fA-F]{1,16}"|[{"] )?')
            $n = 0
            foreach ($hit in [regex]::Matches($raw, '"0[xX][0-9a-fA-F]{1,16}"')) {
                if ($hit.Value -notmatch '"0[xX]0+"') { $n++ }
            }
            return $n
        }
    } catch {
        return 0
    }
}

function Test-ExeImportsDx12([string]$ExePath) {
    if (-not $ExePath -or (-not (Test-Path -LiteralPath $ExePath -PathType Leaf))) { return $false }
    try {
        $fs = [System.IO.File]::Open($ExePath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        try {
            $br = New-Object System.IO.BinaryReader($fs)
            if ($fs.Length -lt 256) { return $false }
            if ($br.ReadUInt16() -ne 0x5A4D) { return $false } # 'MZ'
            $fs.Position = 0x3C
            $peOff = [int64]$br.ReadUInt32()
            if ($peOff -lt 64 -or ($peOff + 264) -gt $fs.Length) { return $false }
            $fs.Position = $peOff
            if ($br.ReadUInt32() -ne 0x00004550) { return $false } # 'PE\0\0'
            $null = $br.ReadUInt16() # Machine
            $numSec = $br.ReadUInt16()
            $fs.Position = $peOff + 20
            $optSize = $br.ReadUInt16()
            $fs.Position = $peOff + 24
            $magic = $br.ReadUInt16()
            $impDirOff   = if ($magic -eq 0x020B) { $peOff + 24 + 120 } elseif ($magic -eq 0x010B) { $peOff + 24 + 104 } else { return $false }
            $delayDirOff = if ($magic -eq 0x020B) { $peOff + 24 + 216 } elseif ($magic -eq 0x010B) { $peOff + 24 + 200 } else { return $false }
            $fs.Position = $impDirOff
            $impRva = $br.ReadUInt32()
            $null = $br.ReadUInt32()
            $fs.Position = $delayDirOff
            $delayRva = $br.ReadUInt32()
            $null = $br.ReadUInt32()
            if (($impRva -eq 0 -and $delayRva -eq 0) -or $numSec -eq 0 -or $numSec -gt 96) { return $false }

            $secTableOff = $peOff + 24 + $optSize
            $secs = New-Object System.Collections.ArrayList
            for ($i = 0; $i -lt $numSec; $i++) {
                $sOff = $secTableOff + ($i * 40)
                if (($sOff + 40) -gt $fs.Length) { break }
                $fs.Position = $sOff + 8
                $vSize = [uint64]$br.ReadUInt32()
                $vAddr = [uint64]$br.ReadUInt32()
                $rSize = [uint64]$br.ReadUInt32()
                $rPtr  = [uint64]$br.ReadUInt32()
                $span = if ($vSize -gt $rSize) { $vSize } else { $rSize }
                [void]$secs.Add(@{ VA = $vAddr; End = ($vAddr + $span); Raw = $rPtr })
            }

            $rvaToOff = {
                param([uint64]$rva)
                foreach ($s in $secs) {
                    if ($rva -ge $s.VA -and $rva -lt $s.End) {
                        return [int64]($s.Raw + ($rva - $s.VA))
                    }
                }
                return [int64]-1
            }

            $readAsciiAtRva = {
                param([uint64]$rva)
                $nameOff = & $rvaToOff $rva
                if ($nameOff -lt 0 -or $nameOff -ge $fs.Length) { return "" }
                $fs.Position = $nameOff
                $buf = $br.ReadBytes(64)
                if ($null -eq $buf -or $buf.Length -eq 0) { return "" }
                $z = [Array]::IndexOf($buf, [byte]0)
                $len = if ($z -ge 0) { $z } else { $buf.Length }
                if ($len -le 0) { return "" }
                return [System.Text.Encoding]::ASCII.GetString($buf, 0, $len).ToLowerInvariant()
            }

            # 1. Check standard PE Import Directory (#1)
            if ($impRva -ne 0) {
                $descOff = & $rvaToOff ([uint64]$impRva)
                if ($descOff -ge 0) {
                    for ($idx = 0; $idx -lt 512; $idx++) {
                        $cur = $descOff + ($idx * 20)
                        if (($cur + 20) -gt $fs.Length) { break }
                        $fs.Position = $cur
                        $oft = $br.ReadUInt32()
                        $null = $br.ReadUInt32()
                        $null = $br.ReadUInt32()
                        $nameRva = $br.ReadUInt32()
                        $ft = $br.ReadUInt32()
                        if ($oft -eq 0 -and $nameRva -eq 0 -and $ft -eq 0) { break }
                        if ($nameRva -eq 0) { continue }
                        $dllName = & $readAsciiAtRva ([uint64]$nameRva)
                        if ($dllName -eq "d3d12.dll" -or $dllName -eq "dxgi.dll") {
                            return $true
                        }
                    }
                }
            }

            # 2. Check PE Delay-Load Import Directory (#13)
            if ($delayRva -ne 0) {
                $dOff = & $rvaToOff ([uint64]$delayRva)
                if ($dOff -ge 0) {
                    for ($idx = 0; $idx -lt 256; $idx++) {
                        $cur = $dOff + ($idx * 32)
                        if (($cur + 32) -gt $fs.Length) { break }
                        $fs.Position = $cur
                        $attrs = $br.ReadUInt32()
                        $nameRva = $br.ReadUInt32()
                        if ($attrs -eq 0 -and $nameRva -eq 0) { break }
                        if ($nameRva -eq 0 -or (($attrs -band 1) -eq 0)) { continue }
                        $dllName = & $readAsciiAtRva ([uint64]$nameRva)
                        if ($dllName -eq "d3d12.dll" -or $dllName -eq "dxgi.dll") {
                            return $true
                        }
                    }
                }
            }
            return $false
        } finally {
            $fs.Dispose()
        }
    } catch {
        return $false
    }
}

function Find-CompanionDx12EngineDirs([string]$PickedDir, [int]$Depth = 0) {
    if ($Depth -gt 3 -or (-not $PickedDir) -or (-not (Test-Path -LiteralPath $PickedDir -PathType Container))) { return @() }
    $visited = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $found = New-Object System.Collections.ArrayList

    $checkDir = {
        param([string]$CandDir)
        if (-not $CandDir -or (-not (Test-Path -LiteralPath $CandDir -PathType Container))) { return }
        try { $norm = (Resolve-Path -LiteralPath $CandDir).Path } catch { return }
        if ($norm.Equals($PickedDir, [System.StringComparison]::OrdinalIgnoreCase)) { return }
        if ($norm.Equals($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) { return }
        if (-not $visited.Add($norm)) { return }
        if ($seen.Contains($norm)) { return }
        if ((Test-IsDesktopLauncherRoot $norm $true ($Depth + 1)).IsLauncherRoot) { return }
        $candExes = @(Get-ChildItem -LiteralPath $norm -Filter "*.exe" -File -ErrorAction SilentlyContinue |
            Where-Object {
                ($_.Name -notmatch '^(karma-preview|unins|setup|vc_redist|dxsetup|crashpad|updater|elevat|helper)') -and
                ($_.Name -notmatch '(?i)(launcher|launcher-setup|setup|installer[^\\]*)\.exe$')
            } |
            Sort-Object LastWriteTime -Descending |
            Select-Object -First 8)
        $dxExes = @($candExes | Where-Object { Test-ExeImportsDx12 $_.FullName })
        if ($dxExes.Count -eq 0 -and $candExes.Count -gt 0) {
            if ((Test-Path -LiteralPath (Join-Path $norm "D3D12\D3D12Core.dll") -PathType Leaf) -or
                (Test-Path -LiteralPath (Join-Path $norm "D3D12Core.dll") -PathType Leaf)) {
                $dxExes = $candExes
            }
        }
        if ($dxExes.Count -gt 0) {
            [void]$seen.Add($norm)
            $shown = @($dxExes | Select-Object -First 3 | ForEach-Object { $_.Name })
            if ($dxExes.Count -gt 3) { $shown += "+$($dxExes.Count - 3) more" }
            [void]$found.Add([PSCustomObject]@{
                Dir  = $norm
                Exes = $shown
            })
        }
    }

    $scanRootForEngine = {
        param([string]$Root)
        if (-not $Root -or (-not (Test-Path -LiteralPath $Root -PathType Container))) { return }
        foreach ($sub in @("", "bins", "bins\x64", "bin", "bin\x64", "engine", "Binaries\Win64", "app", "runtime", "probes")) {
            $d = if ($sub) { Join-Path $Root $sub } else { $Root }
            & $checkDir $d
        }
        foreach ($verContainer in @("engines", "bins", "builds", "versions", "runtime")) {
            $vcDir = Join-Path $Root $verContainer
            if (Test-Path -LiteralPath $vcDir -PathType Container) {
                foreach ($verSub in @(Get-ChildItem -LiteralPath $vcDir -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 8)) {
                    & $checkDir $verSub.FullName
                    & $checkDir (Join-Path $verSub.FullName "bins")
                    & $checkDir (Join-Path $verSub.FullName "bins\x64")
                    & $checkDir (Join-Path $verSub.FullName "bin")
                    & $checkDir (Join-Path $verSub.FullName "bin\x64")
                }
            }
        }
        if ($found.Count -eq 0) {
            foreach ($sub in @("target\release", "target\diagfast", "target\diag")) {
                & $checkDir (Join-Path $Root $sub)
            }
            $targetDir = Join-Path $Root "target"
            if (Test-Path -LiteralPath $targetDir -PathType Container) {
                foreach ($proj in @(Get-ChildItem -LiteralPath $targetDir -Directory -ErrorAction SilentlyContinue)) {
                    & $checkDir $proj.FullName
                    foreach ($prof in @("release", "diagfast", "diag", "debug")) {
                        & $checkDir (Join-Path $proj.FullName $prof)
                    }
                }
            }
        }
    }

    # 0. If user picked a D3D12\ Agility SDK subfolder (D3D12Core.dll with no .exe), check its parent runner folder first!
    $pickedLeaf = Split-Path -Leaf $PickedDir
    $pickedHasD3D12Core = Test-Path -LiteralPath (Join-Path $PickedDir "D3D12Core.dll") -PathType Leaf
    if (($pickedLeaf -ieq "D3D12") -or $pickedHasD3D12Core) {
        $pickedParent = Split-Path -Parent $PickedDir
        if ($pickedParent -and $pickedParent.Length -gt 3) {
            & $checkDir $pickedParent
        }
    }

    # 1. Check standard nested engine/build subfolders inside the picked directory (e.g. .\bins\*.exe, .\bin\*.exe).
    & $scanRootForEngine $PickedDir

    # 1b. If user picked a parent folder one level higher (e.g. Downloads\ or Games\), scan recently modified
    #     subfolders + their \bins, \bin, and \engine directories (sorted newest-first so newly unpacked runners match fast!).
    if ($found.Count -eq 0) {
        $childDirs = @(Get-ChildItem -LiteralPath $PickedDir -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -notmatch '^(\.|karmaStuff|cache|logs|data|saves|screenshots|__pycache__|node_modules|Windows|Program Files)' } |
            Sort-Object LastWriteTime -Descending |
            Select-Object -First 35)
        foreach ($cd in $childDirs) {
            & $checkDir $cd.FullName
            foreach ($sub in @("bins", "bins\x64", "bin", "bin\x64", "engine", "Binaries\Win64")) {
                & $checkDir (Join-Path $cd.FullName $sub)
            }
        }
    }

    # 2. Check .bat/.cmd launcher scripts in the picked directory for relative/absolute .exe targets.
    foreach ($bat in @(Get-ChildItem -LiteralPath $PickedDir -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -ieq ".bat" -or $_.Extension -ieq ".cmd" })) {
        if ($bat.Name -match '^(Install|Uninstall)-KARMA\.cmd$') { continue }
        $txt = Get-Content -LiteralPath $bat.FullName -Raw -ErrorAction SilentlyContinue
        if (-not $txt) { continue }
        $matches = [regex]::Matches($txt, '(?i)([A-Za-z]:\\[^"''\r\n<>|]+\.exe|[A-Za-z0-9_.\-\\]+\\[^"''\r\n<>|\s]+\.exe)')
        foreach ($m in $matches) {
            $raw = $m.Groups[1].Value.Trim()
            $candExe = if ([System.IO.Path]::IsPathRooted($raw)) { $raw } else { Join-Path $PickedDir $raw }
            if (Test-Path -LiteralPath $candExe -PathType Leaf) {
                & $checkDir (Split-Path -Parent $candExe)
            }
        }
    }

    # 3. Collect launcher stems from .exe files and .lnk shortcuts in the picked directory
    #    and inspect standard AppData companion engine/build directories.
    $stems = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($exe in @(Get-ChildItem -LiteralPath $PickedDir -Filter "*.exe" -File -ErrorAction SilentlyContinue)) {
        $stem = [System.IO.Path]::GetFileNameWithoutExtension($exe.Name)
        if ($stem -and $stem -notmatch '^karma') { [void]$stems.Add($stem) }
    }
    $lnks = @(Get-ChildItem -LiteralPath $PickedDir -Filter "*.lnk" -File -ErrorAction SilentlyContinue)
    if ($lnks.Count -gt 0) {
        try {
            $wsh = New-Object -ComObject WScript.Shell
            foreach ($lnk in $lnks) {
                $sName = [System.IO.Path]::GetFileNameWithoutExtension($lnk.Name)
                if ($sName) { [void]$stems.Add($sName) }
                try {
                    $sc = $wsh.CreateShortcut($lnk.FullName)
                    if ($sc.TargetPath -and (Test-Path -LiteralPath $sc.TargetPath -PathType Leaf)) {
                        $tStem = [System.IO.Path]::GetFileNameWithoutExtension($sc.TargetPath)
                        if ($tStem) { [void]$stems.Add($tStem) }
                        & $scanRootForEngine (Split-Path -Parent $sc.TargetPath)
                    }
                } catch {}
            }
        } catch {}
    }

    foreach ($stem in $stems) {
        if ($env:LOCALAPPDATA) {
            & $scanRootForEngine (Join-Path $env:LOCALAPPDATA $stem)
        }
        if ($env:APPDATA) {
            $cfgDir = Join-Path $env:APPDATA $stem
            foreach ($cfgName in @("config.json", "settings.json")) {
                $cfgFile = Join-Path $cfgDir $cfgName
                if (Test-Path -LiteralPath $cfgFile -PathType Leaf) {
                    try {
                        $cj = Get-Content -LiteralPath $cfgFile -Raw | ConvertFrom-Json
                        foreach ($prop in @("installDir", "install_dir", "workspace", "engineDir", "engine_dir")) {
                            $pv = $cj.$prop
                            if ($pv -is [string] -and $pv.Trim() -and (Test-Path -LiteralPath $pv.Trim() -PathType Container)) {
                                & $scanRootForEngine $pv.Trim()
                            }
                        }
                    } catch {}
                }
            }
        }
    }

    # 4. If nothing was found directly inside the picked directory or via launcher stems,
    #    generically scan standard AppData companion runner roots using PE d3d12.dll / dxgi.dll import inspection.
    if ($found.Count -eq 0) {
        if ($env:LOCALAPPDATA -and (Test-Path -LiteralPath $env:LOCALAPPDATA -PathType Container)) {
            foreach ($appDir in @(Get-ChildItem -LiteralPath $env:LOCALAPPDATA -Directory -ErrorAction SilentlyContinue |
                Where-Object { $_.Name -notmatch '^(\.|Microsoft|Packages|Temp|Programs|Google|Mozilla|NVIDIA|AMD|Intel|Steam|EpicGamesLauncher|CrashDumps|D3DSCache|NuGet|pip|uv|cache|npm|Yarn|KARMADX12|ElevatedDiagnostics|ConnectedDevicesPlatform|Comms|Publishers|SquirrelTemp|OneDrive)' } |
                Sort-Object LastWriteTime -Descending |
                Select-Object -First 80)) {
                & $scanRootForEngine $appDir.FullName
            }
        }
        if ($env:APPDATA -and (Test-Path -LiteralPath $env:APPDATA -PathType Container)) {
            foreach ($appDir in @(Get-ChildItem -LiteralPath $env:APPDATA -Directory -ErrorAction SilentlyContinue |
                Where-Object { $_.Name -notmatch '^(\.|Microsoft|Google|Mozilla|NVIDIA|AMD|Intel|npm|Yarn|Code|Discord|Spotify)' } |
                Sort-Object LastWriteTime -Descending |
                Select-Object -First 60)) {
                foreach ($cfgName in @("config.json", "settings.json")) {
                    $cfgFile = Join-Path $appDir.FullName $cfgName
                    if (Test-Path -LiteralPath $cfgFile -PathType Leaf) {
                        try {
                            $cj = Get-Content -LiteralPath $cfgFile -Raw -ErrorAction Stop | ConvertFrom-Json
                            foreach ($prop in @("installDir", "install_dir", "workspace", "engineDir", "engine_dir")) {
                                $pv = $cj.$prop
                                if ($pv -is [string] -and $pv.Trim() -and (Test-Path -LiteralPath $pv.Trim() -PathType Container)) {
                                    & $scanRootForEngine $pv.Trim()
                                }
                            }
                        } catch {}
                    }
                }
            }
        }
    }

    return @($found)
}

function Test-FileLockedExclusively([string]$Path) {
    if (-not $Path -or (-not (Test-Path -LiteralPath $Path -PathType Leaf))) { return $false }
    try {
        $fs = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
        $fs.Dispose()
        return $false
    } catch [System.IO.IOException] {
        return $true
    } catch {
        return $false
    }
}

function Test-IsKARMAProxyDll([string]$DllPath) {
    if (-not $DllPath -or (-not (Test-Path -LiteralPath $DllPath -PathType Leaf))) { return $false }
    try {
        $fi = Get-Item -LiteralPath $DllPath -ErrorAction Stop
        if ($fi.Length -gt 32MB -or $fi.Length -lt 16) { return $false }
        try {
            $vi = $fi.VersionInfo
            if ($vi) {
                if (($vi.ProductName -and ($vi.ProductName -match '(?i)KARMA\s*DX12')) -or
                    ($vi.InternalName -and ($vi.InternalName -ieq 'karma_dx12_proxy')) -or
                    ($vi.FileDescription -and ($vi.FileDescription -match '(?i)KARMA\s*DX12'))) {
                    return $true
                }
            }
        } catch {}
        $fs = [System.IO.File]::Open($DllPath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
        try {
            $len = [int]$fs.Length
            $bytes = New-Object byte[] $len
            $offset = 0
            while ($offset -lt $len) {
                $n = $fs.Read($bytes, $offset, ($len - $offset))
                if ($n -le 0) { break }
                $offset += $n
            }
        } finally {
            $fs.Dispose()
        }
        $ascii = [System.Text.Encoding]::ASCII.GetString($bytes, 0, $offset)
        if (($ascii.IndexOf("KARMADX12ProxyMarker", [System.StringComparison]::Ordinal) -ge 0) -or
            ($ascii.IndexOf("karma_proxy.log", [System.StringComparison]::Ordinal) -ge 0) -or
            ($ascii.IndexOf("karma_dx12_proxy", [System.StringComparison]::Ordinal) -ge 0)) {
            return $true
        }
        $evenLen = $offset - ($offset % 2)
        if ($evenLen -ge 22) {
            $utf16 = [System.Text.Encoding]::Unicode.GetString($bytes, 0, $evenLen)
            if (($utf16.IndexOf("KARMA DX12", [System.StringComparison]::Ordinal) -ge 0) -or
                ($utf16.IndexOf("karma_dx12_proxy", [System.StringComparison]::Ordinal) -ge 0)) {
                return $true
            }
        }
        return $false
    } catch {
        return $false
    }
}

function Find-KARMAProxyDllsInDir([string]$Dir) {
    $hits = New-Object System.Collections.Generic.List[string]
    if (-not $Dir -or (-not (Test-Path -LiteralPath $Dir -PathType Container))) { return @() }
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $checkFile = {
        param([string]$P)
        if (-not $P -or (-not (Test-Path -LiteralPath $P -PathType Leaf))) { return }
        try { $norm = (Resolve-Path -LiteralPath $P).Path } catch { $norm = $P }
        if ($seen.Contains($norm)) { return }
        if (Test-IsKARMAProxyDll $norm) {
            [void]$seen.Add($norm)
            $hits.Add($norm)
        }
    }
    foreach ($rel in @("dxgi.dll", "version.dll", "dxgi_chain.dll", "dinput8.dll", "winmm.dll", "dxgi-original.dll", "KARMADX12.dll", "KARMADX12.asi", "mods\KARMADX12.dll", "mods\KARMADX12.asi", "mods\karma.dll", "plugins\dxgi.dll", "plugins\KARMADX12.dll", "plugins\KARMADX12.asi")) {
        & $checkFile (Join-Path $Dir $rel)
    }
    $modsDir = Join-Path $Dir "mods"
    if (Test-Path -LiteralPath $modsDir -PathType Container) {
        foreach ($mf in @(Get-ChildItem -LiteralPath $modsDir -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -ieq ".dll" -or $_.Extension -ieq ".asi" })) {
            & $checkFile $mf.FullName
        }
        foreach ($mSub in @(Get-ChildItem -LiteralPath $modsDir -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -ine "karmaStuff" } | Select-Object -First 12)) {
            foreach ($mf in @(Get-ChildItem -LiteralPath $mSub.FullName -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -ieq ".dll" -or $_.Extension -ieq ".asi" })) {
                & $checkFile $mf.FullName
            }
        }
    }
    $pluginsDir = Join-Path $Dir "plugins"
    if (Test-Path -LiteralPath $pluginsDir -PathType Container) {
        foreach ($pf in @(Get-ChildItem -LiteralPath $pluginsDir -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -ieq ".dll" -or $_.Extension -ieq ".asi" })) {
            & $checkFile $pf.FullName
        }
    }
    return @($hits)
}

function Find-KARMADirsRecursive(
    [string]$RootDir,
    [int]$MaxDepth,
    [System.Collections.Generic.HashSet[string]]$VisitedDirs,
    [System.Collections.ArrayList]$OutDirs,
    [System.Collections.Generic.HashSet[string]]$OutSeen,
    [string]$ExcludeDir = ""
) {
    if (-not $RootDir -or $MaxDepth -lt 0 -or (-not (Test-Path -LiteralPath $RootDir -PathType Container))) { return }
    try { $startNorm = (Resolve-Path -LiteralPath $RootDir).Path.TrimEnd('\', '/') } catch { return }
    $repoNorm = if ($RepoRoot) { $RepoRoot.TrimEnd('\', '/') } else { "" }
    $exNorm = if ($ExcludeDir) { $ExcludeDir.TrimEnd('\', '/') } else { "" }
    $skipSubRx = '^(\.|karmaStuff|cache|caches|shader_?cache|shaders|logs|data|saves|screenshots|dlcpacks|common|assets|textures|audio|media|videos|node_modules|__pycache__|CrashDumps|D3DSCache|GPUCache|Code Cache|CacheStorage|Service Worker|IndexedDB|Local Storage|Session Storage|blob_storage|WebStorage|EBWebView|Crashpad|Temp|tmp|KARMA-Backup-.*|KARMA-DX12.*|karma-dx12|Packages|Microsoft|Windows|ProgramData|Google|Mozilla|NVIDIA|AMD|Intel|Steam|EpicGamesLauncher|NuGet|pip|uv|npm|Yarn|Code|Discord|Spotify|Slack|Teams|OneDrive|Antigravity|Cursor|Claude|Windsurf|Python|Git|Common|Docker|Ollama|SquirrelTemp|ElevatedDiagnostics|ConnectedDevicesPlatform|Comms|Publishers|KARMADX12|probes|scratch|dist)$'
    $probeNames = @("dxgi.dll", "version.dll", "dxgi_chain.dll", "dinput8.dll", "winmm.dll", "dxgi-original.dll", "KARMADX12.dll", "KARMADX12.asi", "karmaStuff", "mods", "plugins")

    $queue = New-Object 'System.Collections.Generic.Queue[object]'
    $queue.Enqueue([PSCustomObject]@{ Dir = $startNorm; Depth = 0 })

    while ($queue.Count -gt 0) {
        $item = $queue.Dequeue()
        $cur = $item.Dir
        $dep = [int]$item.Depth
        if ($dep -gt $MaxDepth) { continue }
        if ($repoNorm -and ($cur.Equals($repoNorm, [System.StringComparison]::OrdinalIgnoreCase) -or $cur.StartsWith("$repoNorm\", [System.StringComparison]::OrdinalIgnoreCase))) { continue }
        if (-not $VisitedDirs.Add($cur)) { continue }

        # Fast-path presence check before inspecting PE markers inside Test-HasKARMAInstall.
        $hasProbe = $false
        foreach ($pn in $probeNames) {
            if (Test-Path -LiteralPath (Join-Path $cur $pn)) {
                $hasProbe = $true
                break
            }
        }
        if ($hasProbe) {
            $skipSelf = $exNorm -and $cur.Equals($exNorm, [System.StringComparison]::OrdinalIgnoreCase)
            if ((-not $skipSelf) -and (-not $OutSeen.Contains($cur)) -and (Test-HasKARMAInstall $cur)) {
                [void]$OutSeen.Add($cur)
                [void]$OutDirs.Add($cur)
            }
        }

        if ($dep -ge $MaxDepth) { continue }
        foreach ($sub in @(Get-ChildItem -LiteralPath $cur -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 40)) {
            # Skip NTFS junctions / symlinks so directory cycles can never loop or escape root.
            if (($sub.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
            if ($sub.Name -match $skipSubRx) { continue }
            $queue.Enqueue([PSCustomObject]@{ Dir = $sub.FullName.TrimEnd('\', '/'); Depth = ($dep + 1) })
        }
    }
}

function Find-SurvivingKARMACopies([string]$ExcludeDir) {
    $exNorm = ""
    if ($ExcludeDir) {
        try { $exNorm = (Resolve-Path -LiteralPath $ExcludeDir).Path.TrimEnd('\', '/') } catch { $exNorm = $ExcludeDir.TrimEnd('\', '/') }
    }
    $repoNorm = if ($RepoRoot) { $RepoRoot.TrimEnd('\', '/') } else { "" }
    $scanDirs = New-Object System.Collections.ArrayList
    $dirSeen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $visitedRec = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $addScanDir = {
        param([string]$D)
        if (-not $D -or (-not (Test-Path -LiteralPath $D -PathType Container))) { return }
        try { $n = (Resolve-Path -LiteralPath $D).Path.TrimEnd('\', '/') } catch { return }
        if ($exNorm -and $n.Equals($exNorm, [System.StringComparison]::OrdinalIgnoreCase)) { return }
        if ($repoNorm -and ($n.Equals($repoNorm, [System.StringComparison]::OrdinalIgnoreCase) -or $n.StartsWith("$repoNorm\", [System.StringComparison]::OrdinalIgnoreCase))) { return }
        if ($dirSeen.Add($n)) { [void]$scanDirs.Add($n) }
    }
    if ($exNorm) {
        # Cycle-safe depth <= 4 recursive scan inside $exNorm itself (catches engines\*, runners\*, bin\*, mods\*, etc.).
        Find-KARMADirsRecursive $exNorm 4 $visitedRec $scanDirs $dirSeen $exNorm

        # Walk up to nearest launcher/container root (e.g. if uninstalling from <Launcher>\engines\v1\bin\ or <Launcher>\bin\)
        # and run a cycle-safe depth <= 4 scan there too so sibling engine builds & root mods\ copies are always surfaced!
        $containerRoot = ""
        $curUp = $exNorm
        for ($up = 0; $up -lt 3; $up++) {
            $par = Split-Path -Parent $curUp
            if (-not $par -or $par.Length -le 3 -or (-not (Test-Path -LiteralPath $par -PathType Container))) { break }
            $parLeaf = Split-Path -Leaf $par
            # Never recursively scan broad root/user/AppData directories directly as a single launcher tree.
            if ($parLeaf -match '^(?i)(Local|Roaming|AppData|Users|Downloads|Desktop|Documents|Games|LAUNCHERS|Programs|Program Files|Program Files \(x86\))$') {
                break
            }
            & $addScanDir $par
            $curLeaf = Split-Path -Leaf $curUp
            if (($curLeaf -match '^(?i)(bin|bins|x64|engine|engines|runner|runners|runtime|builds|versions|mods)$') -or
                (Test-IsDesktopLauncherRoot $par $true 2).IsLauncherRoot) {
                $containerRoot = $par
            }
            $curUp = $par
        }
        if ($containerRoot) {
            Find-KARMADirsRecursive $containerRoot 4 $visitedRec $scanDirs $dirSeen $exNorm
        }
    }
    foreach ($otherInst in @(Find-InstalledKARMADirs)) { & $addScanDir $otherInst }

    $foundCopies = New-Object System.Collections.Generic.List[PSCustomObject]
    $fileSeen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($sd in $scanDirs) {
        foreach ($dllPath in @(Find-KARMAProxyDllsInDir $sd)) {
            if ($fileSeen.Add($dllPath)) {
                $foundCopies.Add([PSCustomObject]@{ Dir = $sd; DllPath = $dllPath })
            }
        }
    }
    return @($foundCopies)
}

function Get-LanguagePackStringCount([string]$Path) {
    if (-not $Path -or (-not (Test-Path -LiteralPath $Path -PathType Leaf))) { return -1 }
    try {
        $j = Get-Content -LiteralPath $Path -Raw -Encoding UTF8 -ErrorAction Stop | ConvertFrom-Json
        if ($j -and $j.strings) {
            return @($j.strings.PSObject.Properties).Count
        }
        return 0
    } catch {
        return -1
    }
}

function Stage-StuffDir([string]$TargetStuff, [string]$SourceRoot = "", [switch]$SkipSeedUserConfig) {
    $srcBase = if ($SourceRoot) { $SourceRoot } else { $RepoRoot }
    $folders = @(
        $TargetStuff,
        "$TargetStuff\Outfits",
        "$TargetStuff\Vehicles",
        "$TargetStuff\Loadouts",
        "$TargetStuff\Spooner",
        "$TargetStuff\Maps",
        "$TargetStuff\Sounds",
        "$TargetStuff\Fonts",
        "$TargetStuff\Headers",
        "$TargetStuff\Previews",
        "$TargetStuff\Captures",
        "$TargetStuff\plugins",
        "$TargetStuff\languages",
        "$TargetStuff\scripts"
    )
    foreach ($f in $folders) {
        if (-not (Test-Path -LiteralPath $f)) {
            New-Item -ItemType Directory -Path $f -Force | Out-Null
        }
    }

    $pluginsReadmeSrc = "$srcBase\karmaStuff\plugins\README.txt"
    $pluginsReadmeDst = "$TargetStuff\plugins\README.txt"
    if (Test-Path -LiteralPath $pluginsReadmeSrc -PathType Leaf) {
        if ([System.IO.Path]::GetFullPath($pluginsReadmeSrc) -ine [System.IO.Path]::GetFullPath($pluginsReadmeDst)) {
            Copy-Item -LiteralPath $pluginsReadmeSrc -Destination $pluginsReadmeDst -Force
        }
    } elseif (-not (Test-Path -LiteralPath $pluginsReadmeDst -PathType Leaf)) {
        @'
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
'@ | Set-Content -LiteralPath $pluginsReadmeDst -Encoding ASCII
    }

    $headersReadmeSrc = "$srcBase\karmaStuff\Headers\README.txt"
    $headersReadmeDst = "$TargetStuff\Headers\README.txt"
    if (Test-Path -LiteralPath $headersReadmeSrc -PathType Leaf) {
        if ([System.IO.Path]::GetFullPath($headersReadmeSrc) -ine [System.IO.Path]::GetFullPath($headersReadmeDst)) {
            Copy-Item -LiteralPath $headersReadmeSrc -Destination $headersReadmeDst -Force
        }
    } elseif (-not (Test-Path -LiteralPath $headersReadmeDst -PathType Leaf)) {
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
'@ | Set-Content -LiteralPath $headersReadmeDst -Encoding ASCII
    }

    $srcLanguages = @(
        "$srcBase\karmaStuff\languages",
        "$srcBase\config\languages"
    ) | Where-Object { Test-Path -LiteralPath $_ -PathType Container } | Select-Object -First 1
    if ($srcLanguages) {
        $langInstalled = 0
        foreach ($lf in @(Get-ChildItem -LiteralPath $srcLanguages -File -ErrorAction SilentlyContinue)) {
            $dstLang = Join-Path "$TargetStuff\languages" $lf.Name
            if ([System.IO.Path]::GetFullPath($lf.FullName) -ieq [System.IO.Path]::GetFullPath($dstLang)) { continue }
            if ($lf.Name -ieq "README.txt" -or (-not (Test-Path -LiteralPath $dstLang -PathType Leaf))) {
                Copy-Item -LiteralPath $lf.FullName -Destination $dstLang -Force
                if ($lf.Extension -ieq ".json") { $langInstalled++ }
            } elseif ($lf.Extension -ieq ".json") {
                # Upgrade starter language pack whenever bundled string count exceeds installed count
                # (avoids false skips when LF vs CRLF line endings make an older file slightly larger in bytes),
                # while saving any previous local copy into languages\.backup\ to preserve custom edits.
                $srcCount = Get-LanguagePackStringCount $lf.FullName
                $dstCount = Get-LanguagePackStringCount $dstLang
                $shouldUpgrade = if ($srcCount -ge 0 -and $dstCount -ge 0) {
                    $srcCount -gt $dstCount
                } else {
                    $lf.Length -gt (Get-Item -LiteralPath $dstLang).Length
                }
                if ($shouldUpgrade) {
                    try {
                        $langBakDir = Join-Path "$TargetStuff\languages" ".backup"
                        if (-not (Test-Path -LiteralPath $langBakDir -PathType Container)) {
                            New-Item -ItemType Directory -Path $langBakDir -Force | Out-Null
                        }
                        Copy-Item -LiteralPath $dstLang -Destination (Join-Path $langBakDir $lf.Name) -Force -ErrorAction SilentlyContinue
                    } catch {}
                    Copy-Item -LiteralPath $lf.FullName -Destination $dstLang -Force
                    $langInstalled++
                }
            }
        }
        if ($langInstalled -gt 0) {
            Write-Host "[i18n] Installed/updated $langInstalled language pack(s) in $TargetStuff\languages" -ForegroundColor Green
        }
    }

    $srcScripts = @(
        "$srcBase\karmaStuff\scripts",
        "$srcBase\config\scripts"
    ) | Where-Object { Test-Path -LiteralPath $_ -PathType Container } | Select-Object -First 1
    if ($srcScripts) {
        foreach ($sf in @(Get-ChildItem -LiteralPath $srcScripts -File -ErrorAction SilentlyContinue)) {
            $dstScript = Join-Path "$TargetStuff\scripts" $sf.Name
            if ([System.IO.Path]::GetFullPath($sf.FullName) -ieq [System.IO.Path]::GetFullPath($dstScript)) { continue }
            if ($sf.Name -ieq "README.txt" -or (-not (Test-Path -LiteralPath $dstScript -PathType Leaf))) {
                Copy-Item -LiteralPath $sf.FullName -Destination $dstScript -Force
            }
        }
    }

    # Only copy custom user-captured previews if present in karmaStuff\Previews (never auto-copy generic AI assets\Previews).
    $srcPreviews = "$srcBase\karmaStuff\Previews"
    if ((Test-Path -LiteralPath $srcPreviews -PathType Container) -and ([System.IO.Path]::GetFullPath($srcPreviews).TrimEnd('\') -ine [System.IO.Path]::GetFullPath("$TargetStuff\Previews").TrimEnd('\')) -and (@(Get-ChildItem -LiteralPath $srcPreviews -File -ErrorAction SilentlyContinue | Select-Object -First 1).Count -gt 0)) {
        Copy-TreeLiteral $srcPreviews "$TargetStuff\Previews"
    }

    # Optional Portrait Info Cards pack (only installed if user explicitly placed karmaStuff\Cards)
    $srcCards = "$srcBase\karmaStuff\Cards"
    if ((Test-Path -LiteralPath $srcCards -PathType Container) -and ([System.IO.Path]::GetFullPath($srcCards).TrimEnd('\') -ine [System.IO.Path]::GetFullPath("$TargetStuff\Cards").TrimEnd('\'))) {
        $cardPngs = @(Get-ChildItem -LiteralPath $srcCards -Filter "*.png" -Recurse -File -ErrorAction SilentlyContinue)
        if ($cardPngs.Count -gt 0) {
            Write-Host "[Cards] Installing $($cardPngs.Count) optional Portrait Info Cards -> $TargetStuff\Cards ..." -ForegroundColor Cyan
            Copy-TreeLiteral $srcCards "$TargetStuff\Cards"
            Write-Host "[Cards] Installed $($cardPngs.Count) optional Portrait Info Cards in $TargetStuff\Cards (toggle under Settings -> Show Item Preview PNGs)." -ForegroundColor Green
        }
    }

    $srcCfgExample = @(
        "$srcBase\config\karmaConfig.example.ini",
        "$srcBase\karmaStuff\karmaConfig.example.ini"
    ) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    if ($srcCfgExample) {
        $exampleCfgDst = "$TargetStuff\karmaConfig.example.ini"
        if ([System.IO.Path]::GetFullPath($srcCfgExample) -ine [System.IO.Path]::GetFullPath($exampleCfgDst)) {
            Copy-Item -LiteralPath $srcCfgExample -Destination $exampleCfgDst -Force
        }
    }
    $srcCfg = @(
        "$srcBase\config\karmaConfig.example.ini",
        "$srcBase\karmaStuff\karmaConfig.example.ini",
        "$srcBase\karmaStuff\karmaConfig.ini"
    ) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    $cfgDst = "$TargetStuff\karmaConfig.ini"
    if (-not $SkipSeedUserConfig) {
        if (-not (Test-Path -LiteralPath $cfgDst -PathType Leaf)) {
            if ($srcCfg) {
                Copy-Item -LiteralPath $srcCfg -Destination $cfgDst -Force
                Write-Host "[Config] Created default config: $cfgDst" -ForegroundColor Green
            } else {
                Write-Host "[Config] No template found; KARMA will auto-create karmaConfig.ini on first launch." -ForegroundColor Cyan
            }
        } else {
            Write-Host "[Config] Preserved existing config: $cfgDst" -ForegroundColor Yellow
        }
    } elseif (Test-Path -LiteralPath $cfgDst -PathType Leaf) {
        Write-Host "[Config] Preserved existing config: $cfgDst" -ForegroundColor Yellow
    }

    $exampleRvasPath = "$srcBase\config\rvas.example.json"
    $expectedSchema = 0
    if (Test-Path -LiteralPath $exampleRvasPath) {
        Copy-Item -LiteralPath $exampleRvasPath -Destination "$TargetStuff\rvas.example.json" -Force
        $expectedSchema = Get-RvaSchemaVersion $exampleRvasPath
    }
    $bundledRvas = @(
        "$srcBase\karmaStuff\rvas.json",
        "$srcBase\config\rvas.json"
    ) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    $rvasDst = "$TargetStuff\rvas.json"
    if ($bundledRvas) {
        $bundledCount  = Get-PopulatedRvaCount $bundledRvas
        $bundledSchema = Get-RvaSchemaVersion $bundledRvas
        $needInstallRvas = -not (Test-Path -LiteralPath $rvasDst)
        $isUpgrade = $false
        $existingCount = 0
        $existingSchema = 0
        if (-not $needInstallRvas) {
            $existingTxt    = Get-Content -LiteralPath $rvasDst -Raw -ErrorAction SilentlyContinue
            $existingCount  = Get-PopulatedRvaCount $rvasDst
            $existingSchema = Get-RvaSchemaVersion $rvasDst
            if (-not $existingTxt -or ($existingTxt -match '"main_tick_callsite"\s*:\s*"?0x0+"?(?=[,\s\}])') -or $existingCount -eq 0) {
                $needInstallRvas = $true
                Write-Host "[Schema] Replacing empty template rvas.json with working Release rvas.json..." -ForegroundColor Yellow
            } elseif (($bundledSchema -gt $existingSchema) -or ($bundledCount -gt $existingCount)) {
                $needInstallRvas = $true
                $isUpgrade = $true
                Copy-Item -LiteralPath $rvasDst -Destination "$rvasDst.bak" -Force
            }
        }
        if ($needInstallRvas) {
            Copy-Item -LiteralPath $bundledRvas -Destination $rvasDst -Force
            if ($isUpgrade) {
                Write-Host "[Schema] Upgraded rvas.json (Schema v$existingSchema -> v$bundledSchema, $existingCount -> $bundledCount entries; previous saved to rvas.json.bak)" -ForegroundColor Green
            } else {
                Write-Host "[Schema] Installed ready-to-use rvas.json (Schema v$bundledSchema, $bundledCount entries): $rvasDst" -ForegroundColor Green
            }
        } else {
            Write-Host "[Schema] Verified existing rvas.json is up-to-date (Schema v$existingSchema, $existingCount entries): $rvasDst" -ForegroundColor Green
        }
    }
    if ((Test-Path -LiteralPath $rvasDst -PathType Leaf) -and $expectedSchema -gt 0) {
        $finalSchema = Get-RvaSchemaVersion $rvasDst
        if ($finalSchema -gt 0 -and $finalSchema -lt $expectedSchema) {
            if ($bundledRvas) {
                Write-Host "[Schema] WARNING: $rvasDst is Schema v$finalSchema, but this build expects Schema v$expectedSchema!" -ForegroundColor Yellow
                Write-Host "         Update rvas.json from the latest Release package so all features work properly." -ForegroundColor Yellow
            } else {
                Write-Host "[Schema] Built-in embedded defaults (Schema v$expectedSchema) are compiled inside dxgi.dll;" -ForegroundColor Cyan
                Write-Host "         existing older $rvasDst (v$finalSchema) kept as optional override (delete it to use pure embedded defaults)." -ForegroundColor Cyan
            }
        }
    }

    $srcKeybindsEx = @(
        "$srcBase\config\keybinds.example.ini",
        "$srcBase\karmaStuff\keybinds.example.ini"
    ) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    if ($srcKeybindsEx) {
        $kbExDst = "$TargetStuff\keybinds.example.ini"
        if ([System.IO.Path]::GetFullPath($srcKeybindsEx) -ine [System.IO.Path]::GetFullPath($kbExDst)) {
            Copy-Item -LiteralPath $srcKeybindsEx -Destination $kbExDst -Force
        }
    }

    if (Test-Path -LiteralPath "$srcBase\config\names.example.json") {
        Copy-Item -LiteralPath "$srcBase\config\names.example.json" -Destination "$TargetStuff\names.example.json" -Force
    }
    $bundledNames = @(
        "$srcBase\karmaStuff\names.json",
        "$srcBase\config\names.json"
    ) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    $namesDst = "$TargetStuff\names.json"
    if ($bundledNames) {
        $bundledNamesCount = Get-PopulatedNamesCount $bundledNames
        $needInstallNames = -not (Test-Path -LiteralPath $namesDst)
        $isNamesUpgrade = $false
        $existingNamesCount = 0
        if (-not $needInstallNames) {
            $existingNamesCount = Get-PopulatedNamesCount $namesDst
            if ($existingNamesCount -eq 0 -and $bundledNamesCount -gt 0) {
                $needInstallNames = $true
                Write-Host "[Names] Replacing empty template names.json with Release names.json..." -ForegroundColor Yellow
            } elseif ($bundledNamesCount -gt $existingNamesCount) {
                $needInstallNames = $true
                $isNamesUpgrade = $true
                Copy-Item -LiteralPath $namesDst -Destination "$namesDst.bak" -Force
            }
        }
        if ($needInstallNames) {
            Copy-Item -LiteralPath $bundledNames -Destination $namesDst -Force
            if ($isNamesUpgrade) {
                Write-Host "[Names] Upgraded names.json ($existingNamesCount -> $bundledNamesCount entries; previous saved to names.json.bak)" -ForegroundColor Green
            } else {
                Write-Host "[Names] Installed ready-to-use names.json ($bundledNamesCount entries): $namesDst" -ForegroundColor Green
            }
        } else {
            Write-Host "[Names] Preserved existing up-to-date names.json ($existingNamesCount entries): $namesDst" -ForegroundColor Yellow
        }
    }
}

function Get-PrimaryDisplayAspectRatio {
    $w = 0
    $h = 0
    try {
        Add-Type -AssemblyName System.Windows.Forms -ErrorAction Stop
        $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        if ($b -and $b.Width -gt 0 -and $b.Height -gt 0) {
            $w = [int]$b.Width
            $h = [int]$b.Height
        }
    } catch {}
    if ($w -le 0 -or $h -le 0) {
        try {
            $vc = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { $_.CurrentHorizontalResolution -gt 0 -and $_.CurrentVerticalResolution -gt 0 } | Select-Object -First 1)
            if ($vc.Count -gt 0) {
                $w = [int]$vc[0].CurrentHorizontalResolution
                $h = [int]$vc[0].CurrentVerticalResolution
            }
        } catch {}
    }
    if ($w -le 0 -or $h -le 0) {
        # Safe fallback: assume standard 16:9 so dormant ultrawide DLLs are NEVER auto-chained by mistake.
        return [PSCustomObject]@{ Width = 1920; Height = 1080; Aspect = 1.778; IsUltrawide = $false; Detected = $false }
    }
    $aspect = [math]::Round(($w / [double]$h), 3)
    return [PSCustomObject]@{
        Width       = $w
        Height      = $h
        Aspect      = $aspect
        IsUltrawide = ($aspect -ge 2.0)
        Detected    = $true
    }
}

function Get-ThirdPartyDxgiKind([string]$DllPath, [string]$TargetDir) {
    $desc = ""
    $kind = "Third-Party"
    if ($DllPath -and (Test-Path -LiteralPath $DllPath -PathType Leaf)) {
        try {
            $fi = Get-Item -LiteralPath $DllPath -ErrorAction SilentlyContinue
            if ($fi -and $fi.VersionInfo) {
                $vi = $fi.VersionInfo
                $meta = (@($vi.ProductName, $vi.InternalName, $vi.FileDescription, $vi.OriginalFilename, $vi.CompanyName) | Where-Object { $_ -and $_.Trim() }) -join " "
                $parts = @($vi.ProductName, $vi.FileDescription) | Where-Object { $_ -and $_.Trim() } | Select-Object -Unique
                if ($parts.Count -gt 0) { $desc = ($parts -join " / ").Trim() }
                if ($meta -match '(?i)reshade') { $kind = "ReShade" }
                elseif (($meta -match '(?i)optiscaler') -or ($vi.OriginalFilename -ieq "OptiScaler.dll")) { $kind = "OptiScaler" }
                elseif ($meta -match '(?i)streamline|dlss|sl\.interposer') { $kind = "Streamline / DLSS" }
                elseif ($meta -match '(?i)ultrawide|aspect') { $kind = "Ultrawide" }
            }
        } catch {}
        if ($kind -eq "Third-Party") {
            try {
                $fs = [System.IO.File]::Open($DllPath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
                try {
                    $maxLen = [int][math]::Min($fs.Length, 262144)
                    $buf = New-Object byte[] $maxLen
                    $read = $fs.Read($buf, 0, $maxLen)
                    if ($read -gt 0) {
                        $txt = [System.Text.Encoding]::ASCII.GetString($buf, 0, $read)
                        if ($txt -match '(?i)ReShade(\.ini|64|FX|::)') { $kind = "ReShade" }
                        elseif ($txt -match '(?i)OptiScaler(\.ini|::|_)|nvngx_dlssg') { $kind = "OptiScaler" }
                        elseif ($txt -match '(?i)sl\.interposer|Streamline|nvngx_dlss') { $kind = "Streamline / DLSS" }
                    }
                } finally { $fs.Dispose() }
            } catch {}
        }
    }
    if ($kind -eq "Third-Party" -and $TargetDir -and (Test-Path -LiteralPath $TargetDir -PathType Container)) {
        if ((Test-Path -LiteralPath (Join-Path $TargetDir "ReShade.ini") -PathType Leaf) -or
            (Test-Path -LiteralPath (Join-Path $TargetDir "ReShade.log") -PathType Leaf)) {
            $kind = "ReShade"
        } elseif ((Test-Path -LiteralPath (Join-Path $TargetDir "OptiScaler.ini") -PathType Leaf) -or
                  (Test-Path -LiteralPath (Join-Path $TargetDir "nvngx.ini") -PathType Leaf)) {
            $kind = "OptiScaler"
        } elseif (Test-Path -LiteralPath (Join-Path $TargetDir "sl.interposer.dll") -PathType Leaf) {
            $kind = "Streamline / DLSS"
        }
    }
    if (-not $desc -and $kind -ne "Third-Party") { $desc = $kind }
    return [PSCustomObject]@{ Kind = $kind; Description = $desc }
}

function Repair-LegacyMisnamedOptiScaler([string]$TargetDir, [string]$StuffDir) {
    if (-not $TargetDir -or (-not (Test-Path -LiteralPath $TargetDir -PathType Container))) { return }
    $optiDst  = Join-Path $TargetDir "OptiScaler.dll"
    $optiMark = Join-Path $StuffDir ".karma_renamed_optiscaler_from_dxgi"
    $tpMark   = Join-Path $StuffDir ".karma_chained_from_thirdparty_dxgi"
    foreach ($legacyName in @("dxgi_chain.dll", "dxgi_optiscaler.dll")) {
        $legacyPath = Join-Path $TargetDir $legacyName
        if (-not (Test-Path -LiteralPath $legacyPath -PathType Leaf)) { continue }
        if (Test-IsKARMAProxyDll $legacyPath) { continue }
        # Only inspect PE VersionInfo + binary strings (pass "" for TargetDir so OptiScaler.ini doesn't misclassify ReShade!)
        $info = Get-ThirdPartyDxgiKind $legacyPath ""
        if ($info.Kind -ne "OptiScaler") {
            # Also check TargetDir hint ONLY for dxgi_optiscaler.dll or when dxgi_chain.dll wasn't ReShade/Ultrawide
            if ($legacyName -ieq "dxgi_optiscaler.dll") {
                $info = Get-ThirdPartyDxgiKind $legacyPath $TargetDir
            }
        }
        if ($info.Kind -ne "OptiScaler") { continue }
        if (-not (Test-Path -LiteralPath $optiDst -PathType Leaf)) {
            Move-Item -LiteralPath $legacyPath -Destination $optiDst -Force
            try { Unblock-File -LiteralPath $optiDst -ErrorAction SilentlyContinue } catch {}
            if (-not (Test-Path -LiteralPath $StuffDir -PathType Container)) {
                New-Item -ItemType Directory -Path $StuffDir -Force | Out-Null
            }
            Set-Content -LiteralPath $optiMark -Value "dxgi.dll" -Encoding ASCII
            if (($legacyName -ieq "dxgi_chain.dll") -and (Test-Path -LiteralPath $tpMark -PathType Leaf)) {
                Remove-Item -LiteralPath $tpMark -Force -ErrorAction SilentlyContinue
            }
            Write-Host "[OptiScaler] Auto-healed legacy misnamed $legacyName -> OptiScaler.dll (required by OptiScaler to run cleanly alongside KARMA DX12)." -ForegroundColor Green
        } else {
            $dupBak = "$legacyPath.optiscaler.bak"
            Move-Item -LiteralPath $legacyPath -Destination $dupBak -Force -ErrorAction SilentlyContinue
            if (($legacyName -ieq "dxgi_chain.dll") -and (Test-Path -LiteralPath $tpMark -PathType Leaf)) {
                Remove-Item -LiteralPath $tpMark -Force -ErrorAction SilentlyContinue
            }
            Write-Host "[OptiScaler] Moved duplicate misnamed $legacyName -> $(Split-Path -Leaf $dupBak) (OptiScaler.dll already present)." -ForegroundColor Yellow
        }
    }
}

function Find-ConflictingDxgiManager([string]$TargetDir, [string]$ActiveThirdPartyHash = "", [PSCustomObject]$DisplayInfo = $null) {
    if (-not $TargetDir -or (-not (Test-Path -LiteralPath $TargetDir -PathType Container))) { return $null }
    $uwDll = Join-Path $TargetDir "ultrawide\dxgi.dll"
    $hasUwDll = Test-Path -LiteralPath $uwDll -PathType Leaf
    $chainDll = Join-Path $TargetDir "dxgi_chain.dll"
    $conflictScripts = New-Object System.Collections.ArrayList

    $scanDirs = @($TargetDir)
    if ((Split-Path -Leaf $TargetDir) -match '^(?i)bins?$') {
        $parent = Split-Path -Parent $TargetDir
        if ($parent -and (Test-Path -LiteralPath $parent -PathType Container)) {
            $scanDirs += $parent
        }
    }
    foreach ($sd in $scanDirs) {
        foreach ($f in @(Get-ChildItem -LiteralPath $sd -File -ErrorAction SilentlyContinue | Where-Object {
            ($_.Extension -ieq ".ps1" -or $_.Extension -ieq ".cmd" -or $_.Extension -ieq ".bat") -and
            ($_.Name -notmatch '^(Install|Uninstall)-KARMA\.(cmd|ps1)$')
        } | Select-Object -First 20)) {
            try {
                if ($f.Length -gt 512KB) { continue }
                $txt = Get-Content -LiteralPath $f.FullName -Raw -ErrorAction SilentlyContinue
                if (-not $txt) { continue }
                if (($txt -match '(?i)ultrawide[/\\]dxgi\.dll') -or
                    (($txt -match '(?i)dxgi\.dll') -and ($txt -match '(?i)(Remove-Item|Copy-Item|\bdel\b|\berase\b|\bmove\b)') -and ($txt -match '(?i)ultrawide'))) {
                    [void]$conflictScripts.Add($f.FullName)
                }
            } catch {}
        }
    }

    $isUwActive = $false
    if ($hasUwDll) {
        try {
            $uwHash = (Get-FileHash -LiteralPath $uwDll -Algorithm SHA256).Hash
            if ($ActiveThirdPartyHash -and ($ActiveThirdPartyHash -ieq $uwHash)) {
                $isUwActive = $true
            } elseif ((Test-Path -LiteralPath $chainDll -PathType Leaf) -and (-not (Test-IsKARMAProxyDll $chainDll))) {
                $chHash = (Get-FileHash -LiteralPath $chainDll -Algorithm SHA256).Hash
                if ($chHash -ieq $uwHash) { $isUwActive = $true }
            }
        } catch {}
    }

    $prevChainedUw = Test-Path -LiteralPath (Join-Path $TargetDir "karmaStuff\.karma_chained_from_ultrawide") -PathType Leaf
    if (-not $hasUwDll -and (-not $prevChainedUw) -and $conflictScripts.Count -eq 0) { return $null }
    if ($null -eq $DisplayInfo) { $DisplayInfo = Get-PrimaryDisplayAspectRatio }

    return [PSCustomObject]@{
        UltrawideDll        = $uwDll
        HasUltrawideDll     = $hasUwDll
        IsUltrawideActive   = $isUwActive
        PrevChainedFromUw   = $prevChainedUw
        Display             = $DisplayInfo
        RecommendChain      = ($DisplayInfo.IsUltrawide -or ($isUwActive -and $DisplayInfo.IsUltrawide))
        ConflictScripts     = @($conflictScripts)
    }
}

function Resolve-ConflictingUltrawideDxgi([string]$TargetDir, [string]$StuffDir, [bool]$AllowPrompt, [string]$ActiveThirdPartyHash = "", [PSCustomObject]$DisplayInfo = $null) {
    $info = Find-ConflictingDxgiManager $TargetDir $ActiveThirdPartyHash $DisplayInfo
    if ($null -eq $info) { return }

    $uwDll      = $info.UltrawideDll
    $uwDisabled = "$uwDll.disabled"
    $chainDst   = Join-Path $TargetDir "dxgi_chain.dll"
    $chainMark  = Join-Path $StuffDir ".karma_chained_from_ultrawide"
    $disp       = $info.Display
    $aspectTxt  = "{0}x{1} (aspect {2})" -f $disp.Width, $disp.Height, $disp.Aspect

    # Auto-heal warning if an earlier install chained ultrawide\dxgi.dll -> dxgi_chain.dll on a standard 16:9 (< 2.0) monitor (#23).
    if ((-not $info.HasUltrawideDll) -and $info.PrevChainedFromUw -and (-not $disp.IsUltrawide) -and (Test-Path -LiteralPath $chainDst -PathType Leaf)) {
        Write-Host ""
        Write-Host "  [!] STANDARD DISPLAY DETECTED ($aspectTxt) WITH PREVIOUSLY CHAINED ULTRAWIDE DLL!" -ForegroundColor Red
        Write-Host "      An earlier install chained 'ultrawide\dxgi.dll' into 'dxgi_chain.dll'." -ForegroundColor Yellow
        Write-Host "      WARNING: Chaining an ultrawide DLL on a 16:9 monitor misaligns the in-game map!" -ForegroundColor Yellow
        if ($AllowPrompt) {
            $healAns = (Read-Host "  Press Enter to unchain & disable it now (Recommended on 16:9), or type 'K' to keep it").Trim()
            if ($healAns -ine "K") {
                $uwDir = Split-Path -Parent $uwDll
                if (-not (Test-Path -LiteralPath $uwDir -PathType Container)) { New-Item -ItemType Directory -Path $uwDir -Force | Out-Null }
                Move-Item -LiteralPath $chainDst -Destination $uwDisabled -Force
                Remove-Item -LiteralPath $chainMark -Force -ErrorAction SilentlyContinue
                Write-Host "  [Fixed] Unchained dxgi_chain.dll -> ultrawide\dxgi.dll.disabled (fixes 16:9 map alignment!)." -ForegroundColor Green
            }
        } else {
            Write-Host "      Fix: Move-Item `"$chainDst`" `"$uwDisabled`"  (stops 16:9 in-game map misalignment)." -ForegroundColor Cyan
        }
        Write-Host ""
        return
    }

    if (-not $info.HasUltrawideDll) { return }

    # Standard 16:9 / non-ultrawide display (aspect < 2.0): NEVER recommend chaining a dormant ultrawide\dxgi.dll (#23)!
    if (-not $disp.IsUltrawide) {
        Write-Host ""
        if ($info.IsUltrawideActive) {
            Write-Host "  [!] ULTRAWIDE 'dxgi.dll' DETECTED ON A STANDARD DISPLAY ($aspectTxt)!" -ForegroundColor Yellow
        } else {
            Write-Host "  [!] DORMANT 'ultrawide\dxgi.dll' SUBFOLDER DETECTED ON A STANDARD DISPLAY ($aspectTxt)!" -ForegroundColor Yellow
        }
        Write-Host "      WARNING: Chaining an ultrawide DLL on a 16:9 monitor misaligns the in-game map and UI!" -ForegroundColor Red
        if ($info.ConflictScripts.Count -gt 0) {
            $names = @($info.ConflictScripts | ForEach-Object { Split-Path -Leaf $_ }) -join ", "
            Write-Host "      Launcher script(s) ($names) may delete dxgi.dll if 'ultrawide\dxgi.dll' stays enabled." -ForegroundColor Yellow
        }
        Write-Host ""

        if ($AllowPrompt) {
            Write-Host "      Choose how to handle dormant 'ultrawide\dxgi.dll' (chaining disabled on 16:9):" -ForegroundColor Cyan
            Write-Host "        [1] Disable dormant ultrawide\dxgi.dll (Recommended on 16:9 -- renames to" -ForegroundColor Green
            Write-Host "            ultrawide\dxgi.dll.disabled without chaining it; restored on uninstall)" -ForegroundColor Green
            Write-Host "        [2] Leave untouched (Skip -- do NOT chain into dxgi_chain.dll)" -ForegroundColor White
            Write-Host ""
            $ans = (Read-Host "  Press Enter for [1], or enter 1 or 2").Trim()
            if (-not $ans -or $ans -eq "1") {
                Move-Item -LiteralPath $uwDll -Destination $uwDisabled -Force
                Write-Host "  [Disabled] Renamed dormant ultrawide\dxgi.dll -> ultrawide\dxgi.dll.disabled (NOT chained; restored on uninstall)." -ForegroundColor Green
            } else {
                Write-Host "  [Skipped] Left dormant ultrawide\dxgi.dll untouched (NOT chained into dxgi_chain.dll)." -ForegroundColor Cyan
            }
        } else {
            Write-Host "      Unattended mode (-GameDir): left dormant 'ultrawide\dxgi.dll' untouched (NOT chained on 16:9)." -ForegroundColor Cyan
            Write-Host "      If your launcher deletes dxgi.dll on boot, disable it (do NOT chain it on 16:9):" -ForegroundColor White
            Write-Host "        Rename-Item `"$uwDll`" `"dxgi.dll.disabled`"" -ForegroundColor Cyan
        }
        Write-Host ""
        return
    }

    # Genuine ultrawide display (aspect >= 2.0): safe to offer chaining or disabling.
    Write-Host ""
    Write-Host "  [!] COMPANION 'ultrawide\dxgi.dll' DETECTED ON ULTRAWIDE DISPLAY ($aspectTxt)!" -ForegroundColor Yellow
    if ($info.ConflictScripts.Count -gt 0) {
        $names = @($info.ConflictScripts | ForEach-Object { Split-Path -Leaf $_ }) -join ", "
        Write-Host "      Local launcher script(s) ($names) delete or overwrite dxgi.dll on every launch" -ForegroundColor Yellow
    } else {
        Write-Host "      Some launcher scripts delete or overwrite dxgi.dll on every launch" -ForegroundColor Yellow
    }
    Write-Host "      whenever 'ultrawide\dxgi.dll' is present -- which silently prevents KARMA from loading!" -ForegroundColor Yellow
    Write-Host ""

    if ($AllowPrompt) {
        Write-Host "      Choose how to resolve this conflict:" -ForegroundColor Cyan
        Write-Host "        [1] Chain both mods (Recommended on ultrawide -- moves ultrawide\dxgi.dll -> dxgi_chain.dll" -ForegroundColor Green
        Write-Host "            so KARMA chains it AND the launcher stops deleting dxgi.dll)" -ForegroundColor Green
        Write-Host "        [2] Disable ultrawide\dxgi.dll (renames to ultrawide\dxgi.dll.disabled" -ForegroundColor White
        Write-Host "            so the launcher stops deleting KARMA's dxgi.dll)" -ForegroundColor White
        Write-Host "        [3] Skip (keep as-is -- launcher may delete/overwrite dxgi.dll on launch)" -ForegroundColor DarkGray
        Write-Host ""
        $ans = (Read-Host "  Press Enter for [1], or enter 1, 2, or 3").Trim()
        if (-not $ans -or $ans -eq "1") {
            if ((Test-Path -LiteralPath $chainDst -PathType Leaf) -and (-not (Test-IsKARMAProxyDll $chainDst))) {
                # Never overwrite an already-chained third-party dxgi_chain.dll (e.g. Streamline/ReShade/OptiScaler)
                # into an unloaded .bak; disable ultrawide\dxgi.dll cleanly so both primary chain & KARMA survive!
                Move-Item -LiteralPath $uwDll -Destination $uwDisabled -Force
                Write-Host "  [Keep Chain] Preserved existing third-party $chainDst intact (not overwritten!)." -ForegroundColor Green
                Write-Host "  [Disabled]   Renamed ultrawide\dxgi.dll -> ultrawide\dxgi.dll.disabled to stop launcher overwrite (restored on uninstall)." -ForegroundColor Yellow
            } else {
                Move-Item -LiteralPath $uwDll -Destination $chainDst -Force
                Set-Content -LiteralPath $chainMark -Value "ultrawide\dxgi.dll" -Encoding ASCII
                Write-Host "  [Chain] Moved ultrawide\dxgi.dll -> $chainDst (KARMA will auto-chain it; restored on uninstall)." -ForegroundColor Green
            }
        } elseif ($ans -eq "2") {
            Move-Item -LiteralPath $uwDll -Destination $uwDisabled -Force
            Write-Host "  [Disabled] Renamed ultrawide\dxgi.dll -> ultrawide\dxgi.dll.disabled (restored on uninstall)." -ForegroundColor Green
        } else {
            Write-Host "  [Skipped] Left ultrawide\dxgi.dll untouched. If F7 does not load, re-run installer and pick [1] or [2]." -ForegroundColor Yellow
        }
    } else {
        Write-Host "      Unattended mode (-GameDir): left 'ultrawide\dxgi.dll' untouched." -ForegroundColor Yellow
        Write-Host "      To prevent the launcher from deleting KARMA's dxgi.dll on launch, pick one:" -ForegroundColor White
        Write-Host "        Option 1 (Chain on ultrawide): Move-Item `"$uwDll`" `"$chainDst`"" -ForegroundColor Cyan
        Write-Host "        Option 2 (Disable UW):         Rename-Item `"$uwDll`" `"dxgi.dll.disabled`"" -ForegroundColor Cyan
    }
    Write-Host ""
}

function Get-LauncherMenuPs1Candidates([string]$TargetDir) {
    $out = New-Object System.Collections.Generic.List[string]
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    if (-not $TargetDir -or (-not (Test-Path -LiteralPath $TargetDir -PathType Container))) { return @() }
    $dirs = New-Object System.Collections.Generic.List[string]
    $dirs.Add($TargetDir)
    $parent = Split-Path -Parent $TargetDir
    if ($parent -and $parent.Length -gt 3 -and (Test-Path -LiteralPath $parent -PathType Container)) {
        try { $parentNorm = (Resolve-Path -LiteralPath $parent).Path } catch { $parentNorm = $parent }
        if (-not $parentNorm.Equals($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
            $dirs.Add($parentNorm)
        }
    }
    foreach ($d in $dirs) {
        foreach ($f in @(Get-ChildItem -LiteralPath $d -Filter "*.ps1" -File -ErrorAction SilentlyContinue | Sort-Object Name)) {
            if ($f.Length -le 0 -or $f.Length -gt 1MB) { continue }
            if ($f.Name -match '^(?i)(Install-KARMA|Uninstall-KARMA|install|package-release)\.ps1$') { continue }
            if ($f.Name -like '*Cache*.ps1') { continue }
            try { $norm = (Resolve-Path -LiteralPath $f.FullName).Path } catch { $norm = $f.FullName }
            if ($seen.Add($norm)) { $out.Add($norm) }
        }
    }
    return @($out)
}

function Protect-LauncherMenuPs1Dxgi([string]$TargetDir, [string]$StuffDir) {
    $candidates = @(Get-LauncherMenuPs1Candidates $TargetDir)
    if ($candidates.Count -eq 0) { return }

    $markerPath = Join-Path $StuffDir ".karma_patched_menu_ps1"
    $recorded = New-Object System.Collections.Generic.List[string]
    $recSeen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    if (Test-Path -LiteralPath $markerPath -PathType Leaf) {
        foreach ($ln in @(Get-Content -LiteralPath $markerPath -ErrorAction SilentlyContinue)) {
            $t = "$ln".Trim()
            if ($t -and $recSeen.Add($t)) { $recorded.Add($t) }
        }
    }

    foreach ($menuPath in $candidates) {
        try {
            $fi = Get-Item -LiteralPath $menuPath -Force -ErrorAction Stop
            if ($fi.Length -le 0 -or $fi.Length -gt 1MB) { continue }
            $rawBytes = [System.IO.File]::ReadAllBytes($menuPath)
            if ($null -eq $rawBytes -or $rawBytes.Length -eq 0) { continue }

            # Detect BOM & decode faithfully; always write patched .ps1 files with UTF-16 BOM (if UTF-16)
            # or UTF-8 WITH BOM (EF BB BF) so Windows PowerShell 5.1 never misreads UTF-8 punctuation
            # (e.g. em-dash E2 80 94 where 0x94 becomes a smart closing quote in Windows-1252!).
            $isUtf16Le = ($rawBytes.Length -ge 2 -and $rawBytes[0] -eq 0xFF -and $rawBytes[1] -eq 0xFE)
            $isUtf16Be = ($rawBytes.Length -ge 2 -and $rawBytes[0] -eq 0xFE -and $rawBytes[1] -eq 0xFF)
            $isUtf8Bom = ($rawBytes.Length -ge 3 -and $rawBytes[0] -eq 0xEF -and $rawBytes[1] -eq 0xBB -and $rawBytes[2] -eq 0xBF)
            $hasBom = $isUtf16Le -or $isUtf16Be -or $isUtf8Bom
            $hasNonAscii = $false
            for ($bi = 0; $bi -lt $rawBytes.Length; $bi++) {
                if ($rawBytes[$bi] -ge 0x80) { $hasNonAscii = $true; break }
            }

            if ($isUtf16Le) {
                $raw = [System.Text.Encoding]::Unicode.GetString($rawBytes, 2, $rawBytes.Length - 2)
                $writeEncoding = New-Object System.Text.UnicodeEncoding($false, $true)
            } elseif ($isUtf16Be) {
                $raw = [System.Text.Encoding]::BigEndianUnicode.GetString($rawBytes, 2, $rawBytes.Length - 2)
                $writeEncoding = New-Object System.Text.UnicodeEncoding($true, $true)
            } elseif ($isUtf8Bom) {
                $raw = [System.Text.Encoding]::UTF8.GetString($rawBytes, 3, $rawBytes.Length - 3)
                $writeEncoding = New-Object System.Text.UTF8Encoding($true)
            } else {
                try {
                    $strictUtf8 = New-Object System.Text.UTF8Encoding($false, $true)
                    $raw = $strictUtf8.GetString($rawBytes)
                } catch {
                    $raw = [System.Text.Encoding]::Default.GetString($rawBytes)
                }
                $writeEncoding = New-Object System.Text.UTF8Encoding($true)
            }
            if (-not $raw) { continue }

            $tokens = $null
            $parseErrors = $null
            $ast = [System.Management.Automation.Language.Parser]::ParseInput($raw, [ref]$tokens, [ref]$parseErrors)
            if ($null -eq $ast -or ($parseErrors -and $parseErrors.Count -gt 0)) { continue }

            # Collect any variable names assigned a path ending in dxgi.dll (excluding dxgi.dll.bak / dxgi_chain.dll).
            $dxgiVars = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
            foreach ($assign in @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] }, $true))) {
                $rhsText = $assign.Right.Extent.Text
                if ($rhsText -match '(?i)dxgi\.dll(?![.\w])') {
                    $lhs = $assign.Left
                    while ($lhs -is [System.Management.Automation.Language.ConvertExpressionAst]) {
                        $lhs = $lhs.Child
                    }
                    if ($lhs -is [System.Management.Automation.Language.VariableExpressionAst]) {
                        [void]$dxgiVars.Add($lhs.VariablePath.UserPath)
                    }
                }
            }

            $targetsDxgi = {
                param([string]$text)
                if ($text -match '(?i)dxgi\.dll(?![.\w])') { return $true }
                foreach ($vn in $dxgiVars) {
                    if ($text -match ('(?i)\$(?:\{' + [regex]::Escape($vn) + '\}|' + [regex]::Escape($vn) + '\b)')) { return $true }
                }
                return $false
            }

            # Find every command, pipeline delete, or [System.IO.File]::Delete(...) call that deletes dxgi.dll.
            $hits = New-Object System.Collections.ArrayList
            foreach ($cmd in @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true))) {
                $cmdName = $cmd.GetCommandName()
                if ($cmdName -and ($cmdName -match '^(?i)(Remove-Item|Microsoft\.PowerShell\.Management\\Remove-Item|ri|del|rm|erase)$')) {
                    if (& $targetsDxgi $cmd.Extent.Text) {
                        [void]$hits.Add($cmd.Extent)
                    } elseif (($cmd.Parent -is [System.Management.Automation.Language.PipelineAst]) -and
                              ($cmd.Parent.PipelineElements.Count -ge 2) -and
                              ($cmd.Parent.PipelineElements[-1] -eq $cmd) -and
                              (& $targetsDxgi $cmd.Parent.Extent.Text)) {
                        [void]$hits.Add($cmd.Parent.Extent)
                    }
                }
            }
            foreach ($inv in @($ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.InvokeMemberExpressionAst] }, $true))) {
                $memName = if ($inv.Member) { $inv.Member.Extent.Text } else { "" }
                if ($memName -ieq "Delete" -and ($inv.Expression.Extent.Text -match '(?i)(System\.IO\.File|IO\.File|File)')) {
                    if (& $targetsDxgi $inv.Extent.Text) {
                        [void]$hits.Add($inv.Extent)
                    }
                }
            }

            if ($hits.Count -eq 0) {
                $bakPath = "$menuPath.karma.bak"
                if ($raw -match '\[KARMA DX12\]') {
                    # Auto-heal previously patched BOM-less .ps1 files that contain non-ASCII UTF-8 bytes
                    # or fail Windows PowerShell 5.1 disk parsing (Parser::ParseFile).
                    $curDiskTok = $null
                    $curDiskErr = $null
                    [void][System.Management.Automation.Language.Parser]::ParseFile($menuPath, [ref]$curDiskTok, [ref]$curDiskErr)
                    $needsBomHeal = ((-not $hasBom) -and $hasNonAscii) -or ($curDiskErr -and $curDiskErr.Count -gt 0)
                    if ($needsBomHeal) {
                        if ($fi.IsReadOnly) { $fi.IsReadOnly = $false }
                        [System.IO.File]::WriteAllText($menuPath, $raw, $writeEncoding)
                        $healTok = $null
                        $healErr = $null
                        [void][System.Management.Automation.Language.Parser]::ParseFile($menuPath, [ref]$healTok, [ref]$healErr)
                        if ($healErr -and $healErr.Count -gt 0) {
                            if (Test-Path -LiteralPath $bakPath -PathType Leaf) {
                                Copy-Item -LiteralPath $bakPath -Destination $menuPath -Force
                            }
                            Write-Host "[Launcher] WARNING: Auto-heal parse check failed on $menuPath ($($healErr.Count) error(s)); restored original from $(Split-Path -Leaf $bakPath)." -ForegroundColor Yellow
                            continue
                        }
                        Write-Host "[Launcher] Repaired UTF-8 BOM encoding in previously guarded $menuPath (PowerShell 5.1 parse verified: 0 errors)." -ForegroundColor Green
                    } elseif (Test-Path -LiteralPath $bakPath -PathType Leaf) {
                        Write-Host "[Launcher] $menuPath is already guarded to preserve KARMA dxgi.dll." -ForegroundColor Green
                    }
                    if ($recSeen.Add($menuPath)) { $recorded.Add($menuPath) }
                }
                continue
            }

            # Deduplicate overlapping extents (keep outermost) and sort descending by StartOffset.
            $ordered = @($hits | Sort-Object @{ Expression = { $_.StartOffset }; Descending = $false }, @{ Expression = { $_.EndOffset }; Descending = $true })
            $nonOverlap = New-Object System.Collections.ArrayList
            $lastEnd = -1
            foreach ($ext in $ordered) {
                if ($ext.StartOffset -ge $lastEnd) {
                    [void]$nonOverlap.Add($ext)
                    $lastEnd = $ext.EndOffset
                }
            }
            $edits = @($nonOverlap | Sort-Object @{ Expression = { $_.StartOffset }; Descending = $true })

            $nl = if ($raw.Contains("`r`n")) { "`r`n" } else { "`n" }
            $patched = $raw
            foreach ($ext in $edits) {
                $sOff = $ext.StartOffset
                $eOff = $ext.EndOffset
                $stmtText = $patched.Substring($sOff, $eOff - $sOff)

                # Determine whether this delete command is standalone on its own line(s).
                $lineStart = $patched.LastIndexOf("`n", [Math]::Max(0, $sOff - 1))
                $lineStart = if ($lineStart -lt 0) { 0 } else { $lineStart + 1 }
                $beforeOnLine = $patched.Substring($lineStart, $sOff - $lineStart)

                $nextNl = $patched.IndexOf("`n", $eOff)
                $lineEnd = if ($nextNl -lt 0) { $patched.Length } else { $nextNl }
                $afterOnLine = $patched.Substring($eOff, $lineEnd - $eOff).TrimEnd("`r")

                if (($beforeOnLine -match '^[ \t]*$') -and ($afterOnLine -match '^[ \t]*(?:#.*)?$')) {
                    $indent = $beforeOnLine
                    $commentedLines = @($stmtText -split "`r?`n" | ForEach-Object {
                        if ($_.Length -gt 0) { "# $_" } else { "#" }
                    })
                    $replacement = "# [KARMA DX12] Preserved dxgi.dll (restored on uninstall):$nl$indent" + ($commentedLines -join "$nl$indent")
                    $patched = $patched.Substring(0, $sOff) + $replacement + $patched.Substring($eOff)
                } else {
                    $replacement = '$null <# [KARMA DX12] Preserved dxgi.dll #>'
                    $patched = $patched.Substring(0, $sOff) + $replacement + $patched.Substring($eOff)
                }
            }

            # Syntax-verify patched script via PowerShell AST parser BEFORE touching disk!
            $t2 = $null
            $e2 = $null
            [void][System.Management.Automation.Language.Parser]::ParseInput($patched, [ref]$t2, [ref]$e2)
            if ($e2 -and $e2.Count -gt 0) {
                Write-Host "[Launcher] WARNING: Skipped auto-guarding $menuPath (patched AST check reported $($e2.Count) error(s)); original left untouched." -ForegroundColor Yellow
                continue
            }

            $bakPath = "$menuPath.karma.bak"
            $createdNewBak = $false
            if (-not (Test-Path -LiteralPath $bakPath -PathType Leaf)) {
                Copy-Item -LiteralPath $menuPath -Destination $bakPath -Force
                $createdNewBak = $true
            }
            if ($fi.IsReadOnly) { $fi.IsReadOnly = $false }
            [System.IO.File]::WriteAllText($menuPath, $patched, $writeEncoding)

            # Mandatory post-write PowerShell 5.1 disk AST verification with automatic rollback on any parse error.
            $diskTok = $null
            $diskErr = $null
            [void][System.Management.Automation.Language.Parser]::ParseFile($menuPath, [ref]$diskTok, [ref]$diskErr)
            if ($diskErr -and $diskErr.Count -gt 0) {
                if (Test-Path -LiteralPath $bakPath -PathType Leaf) {
                    if ($createdNewBak) {
                        Move-Item -LiteralPath $bakPath -Destination $menuPath -Force
                    } else {
                        Copy-Item -LiteralPath $bakPath -Destination $menuPath -Force
                    }
                }
                Write-Host "[Launcher] WARNING: Post-write PowerShell 5.1 parse check failed on $menuPath ($($diskErr.Count) error(s)); rolled back cleanly to original." -ForegroundColor Yellow
                continue
            }

            if ($recSeen.Add($menuPath)) { $recorded.Add($menuPath) }
            Write-Host "[Launcher] Guarded $($edits.Count) dxgi.dll auto-delete rule(s) in $menuPath (backup: $(Split-Path -Leaf $bakPath); restored on uninstall)." -ForegroundColor Green
        } catch {
            Write-Host "[Launcher] NOTE: Could not inspect/guard $menuPath ($($_.Exception.Message))." -ForegroundColor Yellow
        }
    }

    if ($recorded.Count -gt 0) {
        try {
            [System.IO.File]::WriteAllLines($markerPath, $recorded.ToArray(), (New-Object System.Text.UTF8Encoding($false)))
        } catch {}
    }
}

function Warn-LauncherBatchDxgiDelete([string]$TargetDir) {
    if (-not $TargetDir -or (-not (Test-Path -LiteralPath $TargetDir -PathType Container))) { return }
    $dirs = New-Object System.Collections.Generic.List[string]
    $dirs.Add($TargetDir)
    $parent = Split-Path -Parent $TargetDir
    if ($parent -and $parent.Length -gt 3 -and (Test-Path -LiteralPath $parent -PathType Container)) {
        try { $parentNorm = (Resolve-Path -LiteralPath $parent).Path } catch { $parentNorm = $parent }
        if (-not $parentNorm.Equals($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
            $dirs.Add($parentNorm)
        }
    }

    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($d in $dirs) {
        foreach ($f in @(Get-ChildItem -LiteralPath $d -File -ErrorAction SilentlyContinue | Where-Object {
            ($_.Extension -ieq ".cmd" -or $_.Extension -ieq ".bat") -and
            ($_.Name -notmatch '^(?i)(Install|Uninstall)-KARMA\.(cmd|bat)$')
        } | Sort-Object Name)) {
            if ($f.Length -le 0 -or $f.Length -gt 1MB) { continue }
            try { $norm = (Resolve-Path -LiteralPath $f.FullName).Path } catch { $norm = $f.FullName }
            if (-not $seen.Add($norm)) { continue }
            try {
                $raw = [System.IO.File]::ReadAllText($norm, [System.Text.Encoding]::UTF8)
                if (-not $raw) { continue }
                $batVars = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
                $foundDelete = $false
                foreach ($line in @($raw -split "`r?`n")) {
                    $trim = $line.Trim()
                    if (-not $trim) { continue }
                    if ($trim -match '^(?i)(@?rem\b|::)') { continue }
                    if ($trim -match '^(?i)@?set\s+"?([A-Za-z0-9_]+)=[^\r\n]*dxgi\.dll(?![.\w])') {
                        [void]$batVars.Add($Matches[1])
                    }
                    if ($trim -match '(?i)(?:^|[\s&|(@])(?:del|erase)\b[^\r\n]*dxgi\.dll(?![.\w])') {
                        $foundDelete = $true
                        break
                    }
                    if ($batVars.Count -gt 0 -and ($trim -match '(?i)(?:^|[\s&|(@])(?:del|erase)\b')) {
                        foreach ($bv in $batVars) {
                            $esc = [regex]::Escape($bv)
                            if ($trim -match "(?i)[%!]$esc[%!]") {
                                $foundDelete = $true
                                break
                            }
                        }
                        if ($foundDelete) { break }
                    }
                }
                if ($foundDelete) {
                    Write-Host ""
                    Write-Host "  [Launcher] WARNING: Batch script '$norm' appears to delete dxgi.dll on launch!" -ForegroundColor Yellow
                    Write-Host "             If KARMA does not open in-game, remove/comment out that dxgi.dll delete line," -ForegroundColor Yellow
                    Write-Host "             or copy dxgi.dll as KARMADX12.dll into your runner's mods\ folder instead." -ForegroundColor Yellow
                }
            } catch {}
        }
    }
}

function Restore-LauncherMenuPs1Dxgi([string]$TargetDir, [string]$StuffDir) {
    $toCheck = New-Object System.Collections.Generic.List[string]
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)

    $markerPath = Join-Path $StuffDir ".karma_patched_menu_ps1"
    if (Test-Path -LiteralPath $markerPath -PathType Leaf) {
        foreach ($ln in @(Get-Content -LiteralPath $markerPath -ErrorAction SilentlyContinue)) {
            $t = "$ln".Trim()
            if ($t -and $seen.Add($t)) { $toCheck.Add($t) }
        }
    }
    foreach ($cand in @(Get-LauncherMenuPs1Candidates $TargetDir)) {
        if ($seen.Add($cand)) { $toCheck.Add($cand) }
    }
    if ($TargetDir -and (Test-Path -LiteralPath $TargetDir -PathType Container)) {
        foreach ($bakFile in @(Get-ChildItem -LiteralPath $TargetDir -Filter "*.ps1.karma.bak" -File -ErrorAction SilentlyContinue)) {
            $origPath = $bakFile.FullName.Substring(0, $bakFile.FullName.Length - ".karma.bak".Length)
            if ($origPath -and $seen.Add($origPath)) { $toCheck.Add($origPath) }
        }
    }

    foreach ($menuPath in $toCheck) {
        $bakPath = "$menuPath.karma.bak"
        if (Test-Path -LiteralPath $bakPath -PathType Leaf) {
            try {
                if (Test-Path -LiteralPath $menuPath -PathType Leaf) {
                    $fi = Get-Item -LiteralPath $menuPath -Force -ErrorAction SilentlyContinue
                    if ($fi -and $fi.IsReadOnly) { $fi.IsReadOnly = $false }
                }
                Move-Item -LiteralPath $bakPath -Destination $menuPath -Force
                Write-Host "[Uninstall] Restored original $menuPath from $(Split-Path -Leaf $bakPath)." -ForegroundColor Yellow
            } catch {
                Write-Host "[Uninstall] Could not restore $menuPath from backup ($($_.Exception.Message))." -ForegroundColor Yellow
            }
        }
    }
}

function Test-HasRpfFiles([string]$TargetDir) {
    if (-not $TargetDir -or (-not (Test-Path -LiteralPath $TargetDir -PathType Container))) { return $false }
    if (@(Get-ChildItem -LiteralPath $TargetDir -Filter "*.rpf" -File -ErrorAction SilentlyContinue | Select-Object -First 1).Count -gt 0) {
        return $true
    }
    foreach ($sub in @("x64", "update", "data")) {
        $subDir = Join-Path $TargetDir $sub
        if (Test-Path -LiteralPath $subDir -PathType Container) {
            if (@(Get-ChildItem -LiteralPath $subDir -Filter "*.rpf" -File -ErrorAction SilentlyContinue | Select-Object -First 1).Count -gt 0) {
                return $true
            }
        }
    }
    return $false
}

function Test-IsCargoBuildDir([string]$Dir) {
    if (-not $Dir -or (-not (Test-Path -LiteralPath $Dir -PathType Container))) { return $false }
    $norm = $Dir.TrimEnd('\', '/')
    $isSourcesTarget = ($norm -match '(?i)\\sources\\[^\\]+\\target\\(release|debug|diagfast|diag|x86_64-pc-windows-[^\\]+\\(release|debug))$')
    if ($isSourcesTarget) { return $true }
    $isTargetProfile = ($norm -match '(?i)\\target\\(release|debug|diagfast|diag|x86_64-pc-windows-[^\\]+\\(release|debug))$')
    if (-not $isTargetProfile) { return $false }
    foreach ($marker in @("deps", ".fingerprint", "build", "incremental")) {
        if (Test-Path -LiteralPath (Join-Path $norm $marker) -PathType Container) { return $true }
    }
    $anc = $norm
    for ($depth = 0; $depth -lt 4; $depth++) {
        $anc = Split-Path -Parent $anc
        if (-not $anc -or $anc.Length -le 3) { break }
        if (Test-Path -LiteralPath (Join-Path $anc "Cargo.toml") -PathType Leaf) { return $true }
    }
    return $false
}

function Find-NonCargoRuntimeCandidates([string]$CargoDir, [int]$Depth = 0) {
    if ($Depth -gt 3 -or (-not $CargoDir) -or (-not (Test-Path -LiteralPath $CargoDir -PathType Container))) { return @() }
    $visited = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $found = New-Object System.Collections.ArrayList
    $tryRuntimeDir = {
        param([string]$CandDir)
        if (-not $CandDir -or (-not (Test-Path -LiteralPath $CandDir -PathType Container))) { return }
        try { $norm = (Resolve-Path -LiteralPath $CandDir).Path } catch { return }
        if ($norm.Equals($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) { return }
        if (-not $visited.Add($norm)) { return }
        if (Test-IsCargoBuildDir $norm) { return }
        if ($seen.Contains($norm)) { return }
        if ((Test-IsDesktopLauncherRoot $norm $true ($Depth + 1)).IsLauncherRoot) { return }
        $candExes = @(Get-ChildItem -LiteralPath $norm -Filter "*.exe" -File -ErrorAction SilentlyContinue |
            Where-Object { ($_.Name -notmatch '^(karma-preview|unins|setup|vc_redist|dxsetup|crashpad|updater|elevat|helper)') -and ($_.Name -notmatch '(?i)(launcher|launcher-setup|setup|installer[^\\]*)\.exe$') } |
            Sort-Object LastWriteTime -Descending |
            Select-Object -First 6)
        $dxExes = @($candExes | Where-Object { Test-ExeImportsDx12 $_.FullName })
        if ($dxExes.Count -eq 0 -and $candExes.Count -gt 0) {
            if ((Test-Path -LiteralPath (Join-Path $norm "D3D12\D3D12Core.dll") -PathType Leaf) -or
                (Test-Path -LiteralPath (Join-Path $norm "D3D12Core.dll") -PathType Leaf)) {
                $dxExes = $candExes
            }
        }
        if ($dxExes.Count -gt 0) {
            [void]$seen.Add($norm)
            $shown = @($dxExes | Select-Object -First 3 | ForEach-Object { $_.Name })
            if ($dxExes.Count -gt 3) { $shown += "+$($dxExes.Count - 3) more" }
            [void]$found.Add([PSCustomObject]@{ Dir = $norm; Exes = $shown })
        }
    }
    $anc = $CargoDir
    for ($depth = 0; $depth -lt 5; $depth++) {
        $anc = Split-Path -Parent $anc
        if (-not $anc -or $anc.Length -le 3) { break }
        foreach ($sub in @("bins", "bins\x64", "bin", "bin\x64", "engine", "runtime")) {
            & $tryRuntimeDir (Join-Path $anc $sub)
        }
        $binsSub = Join-Path $anc "bins"
        if (Test-Path -LiteralPath $binsSub -PathType Container) {
            foreach ($bChild in @(Get-ChildItem -LiteralPath $binsSub -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 8)) {
                & $tryRuntimeDir $bChild.FullName
                & $tryRuntimeDir (Join-Path $bChild.FullName "bin")
            }
        }
    }
    return @($found)
}

function Test-IsDesktopLauncherRoot([string]$Dir, [bool]$SkipCompanionScan = $false, [int]$Depth = 0) {
    if ($Depth -gt 3 -or (-not $Dir) -or (-not (Test-Path -LiteralPath $Dir -PathType Container))) {
        return [PSCustomObject]@{ IsLauncherRoot = $false; Reasons = @(); HasModsDir = $false; HasEnginesDir = $false; EngineCandidates = @() }
    }
    try { $norm = (Resolve-Path -LiteralPath $Dir).Path.TrimEnd('\', '/') } catch { $norm = $Dir.TrimEnd('\', '/') }

    $reasons = New-Object System.Collections.Generic.List[string]
    $hasEnginesDir  = Test-Path -LiteralPath (Join-Path $norm "engines") -PathType Container
    $hasInternalDir = Test-Path -LiteralPath (Join-Path $norm "_internal") -PathType Container
    $hasModsDir     = Test-Path -LiteralPath (Join-Path $norm "mods") -PathType Container
    $hasWebView2    = (Test-Path -LiteralPath (Join-Path $norm "WebView2Loader.dll") -PathType Leaf) -or
                      (Test-Path -LiteralPath (Join-Path $norm "_internal\WebView2Loader.dll") -PathType Leaf)
    $hasElectron    = (Test-Path -LiteralPath (Join-Path $norm "resources\app.asar") -PathType Leaf) -or
                      (Test-Path -LiteralPath (Join-Path $norm "chrome_100_percent.pak") -PathType Leaf)

    if ($hasEnginesDir)  { $reasons.Add("engines\ subfolder") }
    if ($hasInternalDir) { $reasons.Add("_internal\ bundle folder") }
    if ($hasWebView2)    { $reasons.Add("WebView2Loader.dll") }
    if ($hasElectron)    { $reasons.Add("Electron / Chromium UI resources") }

    $exes = @(Get-ChildItem -LiteralPath $norm -Filter "*.exe" -File -ErrorAction SilentlyContinue)
    $launcherExes = @($exes | Where-Object { $_.Name -match '(?i)(launcher|updater|frontend|manager)[^\\]*\.exe$' })
    $nonWrapExes  = @($exes | Where-Object {
        ($_.Name -notmatch '^(karma-preview|unins|setup|vc_redist|dxsetup|crashpad|updater|elevat|helper)') -and
        ($_.Name -notmatch '(?i)(launcher|launcher-setup|setup|installer[^\\]*)\.exe$')
    })
    $hasDirectAgility = ((Test-Path -LiteralPath (Join-Path $norm "D3D12\D3D12Core.dll") -PathType Leaf) -or
                         (Test-Path -LiteralPath (Join-Path $norm "D3D12Core.dll") -PathType Leaf)) -and ($nonWrapExes.Count -gt 0)
    $directDx12Exes = @($nonWrapExes | Where-Object { Test-ExeImportsDx12 $_.FullName })

    # Only scan local engine subfolders inside $norm (engines\*\bin\, bins\, bin\, etc.) when not nested inside a companion scan.
    $engineCands = @()
    $strongMarkers = ($hasEnginesDir -or $hasInternalDir -or $hasWebView2 -or $hasElectron)
    if ((-not $SkipCompanionScan) -and ($Depth -lt 3) -and ($strongMarkers -or ($launcherExes.Count -gt 0 -and $directDx12Exes.Count -eq 0 -and (-not $hasDirectAgility)))) {
        $allComp = @(Find-CompanionDx12EngineDirs $norm ($Depth + 1))
        $localComp = @($allComp | Where-Object { $_.Dir.StartsWith("$norm\", [System.StringComparison]::OrdinalIgnoreCase) })
        $engineCands = if ($localComp.Count -gt 0) { $localComp } else { $allComp }
    }

    $hasLocalBinSub = (Test-Path -LiteralPath (Join-Path $norm "bin") -PathType Container) -or
                      (Test-Path -LiteralPath (Join-Path $norm "bins") -PathType Container)
    $isLauncherRoot = $false
    if ($strongMarkers -and (-not $hasDirectAgility)) {
        $isLauncherRoot = $true
    } elseif (($launcherExes.Count -gt 0) -and ($directDx12Exes.Count -eq 0) -and (-not $hasDirectAgility) -and ($hasModsDir -or $hasLocalBinSub -or $engineCands.Count -gt 0)) {
        $reasons.Add("launcher executable ($($launcherExes[0].Name))")
        $isLauncherRoot = $true
    }

    return [PSCustomObject]@{
        IsLauncherRoot   = $isLauncherRoot
        Reasons          = @($reasons)
        HasModsDir       = $hasModsDir
        HasEnginesDir    = $hasEnginesDir
        EngineCandidates = @($engineCands)
    }
}

function Get-KARMAStuffDirForTarget([string]$RunnerDir, [string]$ProxyRelPath, [bool]$PreferModsStuff = $false) {
    if (-not $RunnerDir) { return "" }
    $rootStuff = Join-Path $RunnerDir "karmaStuff"
    if ($ProxyRelPath -like "mods\*") {
        $modsStuff = Join-Path $RunnerDir "mods\karmaStuff"
        if (Test-Path -LiteralPath $modsStuff -PathType Container) { return $modsStuff }
        if ($PreferModsStuff) { return $modsStuff }
        if (Test-Path -LiteralPath $rootStuff -PathType Container) { return $rootStuff }
        return $modsStuff
    }
    return $rootStuff
}

function Install-IntoGameFolder([string]$Dir, [bool]$AllowRedirect = $false, [string]$InstallMode = "") {
    $Dir = $Dir.Trim().Trim('"')
    if ($Dir.Length -gt 3) { $Dir = $Dir.TrimEnd('\', '/') }
    if (-not $Dir -or -not (Test-Path -LiteralPath $Dir -PathType Container)) {
        throw "Folder not found: '$Dir'"
    }
    $Dir = (Resolve-Path -LiteralPath $Dir).Path

    # Clear Windows Mark-of-the-Web (Zone.Identifier) on downloaded Release binaries so SmartScreen/LoadLibrary never blocks dxgi.dll.
    Unblock-KARMAFiles $RepoRoot

    # Hard guard: NEVER silently install dxgi.dll into a raw game-data folder (MicrosoftGame.Config / *.rpf with no Windows DX12 .exe).
    while ($true) {
        $hasMsGameCfg = Test-Path -LiteralPath (Join-Path $Dir "MicrosoftGame.Config")
        $hasRpfFiles  = Test-HasRpfFiles $Dir
        $exes         = @(Get-ChildItem -LiteralPath $Dir -Filter "*.exe" -File -ErrorAction SilentlyContinue)
        $nonWrapExes  = @($exes | Where-Object { $_.Name -notmatch '(?i)(launcher|launcher-setup|setup|installer[^\\]*)\.exe$' })
        $hasD3D12Core = ((Test-Path -LiteralPath (Join-Path $Dir "D3D12\D3D12Core.dll")) -or (Test-Path -LiteralPath (Join-Path $Dir "D3D12Core.dll"))) -and ($nonWrapExes.Count -gt 0)
        $dx12Exes     = @($nonWrapExes | Where-Object { Test-ExeImportsDx12 $_.FullName })
        $isRawGameData = ($hasMsGameCfg -or $hasRpfFiles) -and ($dx12Exes.Count -eq 0) -and (-not $hasD3D12Core)
        if (-not $isRawGameData) { break }

        Write-Host ""
        Write-Host "  ==========================================================================" -ForegroundColor Red
        Write-Host "   [!] WRONG FOLDER -- THAT IS THE RAW GAME FILES FOLDER, NOT YOUR LAUNCHER / RUNNER FOLDER!" -ForegroundColor Red
        Write-Host "  ==========================================================================" -ForegroundColor Red
        Write-Host "   Picked folder: $Dir" -ForegroundColor Yellow
        Write-Host "   KARMA's dxgi.dll must go into your Windows DX12 runner folder (the folder" -ForegroundColor Yellow
        Write-Host "   with your runner .exe or its \bin\ subfolder), NOT the folder containing" -ForegroundColor Yellow
        Write-Host "   MicrosoftGame.Config / .rpf files." -ForegroundColor Yellow
        Write-Host ""

        $seenCand = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
        $runnerCandidates = New-Object System.Collections.ArrayList
        foreach ($cand in @(@(Find-AutoDetectedDx12Targets) + @(Find-CompanionDx12EngineDirs $Dir))) {
            if (-not $cand -or (-not $cand.Dir)) { continue }
            if ($seenCand.Contains($cand.Dir)) { continue }
            [void]$seenCand.Add($cand.Dir)
            [void]$runnerCandidates.Add($cand)
        }

        if ($runnerCandidates.Count -gt 0) {
            Write-Host "   Detected Windows DX12 runner folder(s) on this PC:" -ForegroundColor Green
            for ($i = 0; $i -lt $runnerCandidates.Count; $i++) {
                $rc = $runnerCandidates[$i]
                $badge = if ($rc.PSObject.Properties["Installed"] -and $rc.Installed) { " [Existing Install - Upgrade]" } else { "" }
                Write-Host ("     [{0}] {1}  ({2}){3}" -f ($i + 1), $rc.Dir, ($rc.Exes -join ", "), $badge) -ForegroundColor Cyan
            }
            Write-Host ""
        }

        if (-not $AllowRedirect) {
            if ($runnerCandidates.Count -gt 0) {
                Write-Host "   Tip: Re-run with -GameDir `"$($runnerCandidates[0].Dir)`" to install into your DX12 runner folder." -ForegroundColor Cyan
            }
            throw "WRONG FOLDER -- '$Dir' is the raw game files folder (MicrosoftGame.Config / .rpf detected with no Windows DX12 .exe), NOT your launcher / runner folder! Pass your Windows DX12 runner folder (the folder with your runner .exe or its \bin\ subfolder) to -GameDir instead."
        }

        Write-Host "     [B] Browse again for your LAUNCHER / RUNNER folder" -ForegroundColor White
        Write-Host "     [Q] Cancel install" -ForegroundColor DarkGray
        Write-Host ""
        $prompt = if ($runnerCandidates.Count -gt 0) {
            "  Press Enter for [1], enter a number [1-$($runnerCandidates.Count)], [B]rowse again, or [Q]uit"
        } else {
            "  Press [B] to browse for your LAUNCHER / RUNNER folder, or [Q] to cancel"
        }
        $ans = (Read-Host $prompt).Trim()
        if ($ans -ieq "Q") {
            throw "Install cancelled. Re-run Install-KARMA.cmd and select your Windows DX12 launcher / runner folder (NOT your raw game files folder)."
        } elseif ((-not $ans) -and ($runnerCandidates.Count -gt 0)) {
            $Dir = $runnerCandidates[0].Dir
            Write-Host "  [Redirect] Installing into: $Dir" -ForegroundColor Green
        } elseif (($ans -match '^\d+$') -and ([int]$ans -ge 1) -and ([int]$ans -le $runnerCandidates.Count)) {
            $Dir = $runnerCandidates[[int]$ans - 1].Dir
            Write-Host "  [Redirect] Installing into: $Dir" -ForegroundColor Green
        } else {
            $rePicked = Pick-FolderDialog "Select your LAUNCHER / RUNNER folder (NOT your raw game files folder!)"
            if (-not $rePicked) {
                $rePicked = (Read-Host "  Paste your LAUNCHER / RUNNER folder path (or leave blank to cancel)").Trim()
            }
            if (-not $rePicked) {
                throw "Install cancelled. Re-run Install-KARMA.cmd and select your Windows DX12 launcher / runner folder (NOT your raw game files folder)."
            }
            $rePicked = $rePicked.Trim().Trim('"')
            if ($rePicked.Length -gt 3) { $rePicked = $rePicked.TrimEnd('\', '/') }
            if (-not (Test-Path -LiteralPath $rePicked -PathType Container)) {
                throw "Folder not found: '$rePicked'"
            }
            $Dir = (Resolve-Path -LiteralPath $rePicked).Path
        }
    }

    # Guard: warn clearly when user picks a Rust/Cargo build directory (e.g. sources\*\target\release\)
    # instead of the launcher's actual runtime bins\ / bin\ folder (#ticket-0027).
    if (Test-IsCargoBuildDir $Dir) {
        $runtimeCands = @(Find-NonCargoRuntimeCandidates $Dir)
        Write-Host ""
        Write-Host "  ==========================================================================" -ForegroundColor Yellow
        Write-Host "   [!] CARGO / SOURCE BUILD DIRECTORY DETECTED!" -ForegroundColor Yellow
        Write-Host "  ==========================================================================" -ForegroundColor Yellow
        Write-Host "   Picked folder: $Dir" -ForegroundColor White
        Write-Host "   This looks like a Rust/Cargo compiler output cache (e.g. sources\...\target\release\)." -ForegroundColor Yellow
        Write-Host "   Launchers usually copy the compiled runner .exe into a 'bins\' or 'bin\' folder" -ForegroundColor Yellow
        Write-Host "   and run it from there -- installing dxgi.dll here usually will NOT load in-game" -ForegroundColor Yellow
        Write-Host "   and can be wiped whenever the launcher rebuilds!" -ForegroundColor Yellow
        Write-Host ""
        if ($runtimeCands.Count -gt 0) {
            Write-Host "   Found sibling runtime runner folder(s):" -ForegroundColor Green
            for ($i = 0; $i -lt $runtimeCands.Count; $i++) {
                $rc = $runtimeCands[$i]
                Write-Host ("     [{0}] {1}  ({2})" -f ($i + 1), $rc.Dir, ($rc.Exes -join ", ")) -ForegroundColor Cyan
            }
            Write-Host ""
        }
        if ($AllowRedirect) {
            if ($runtimeCands.Count -gt 0) {
                Write-Host "     [B] Browse for your runner's bins\ or bin\ folder" -ForegroundColor White
                Write-Host "     [H] Install in this Cargo build directory anyway (advanced)" -ForegroundColor DarkGray
                Write-Host "     [Q] Cancel install" -ForegroundColor DarkGray
                Write-Host ""
                $cargoAns = ("$(Read-Host "  Press Enter for [1], enter [1-$($runtimeCands.Count)], [B]rowse, [H]ere, or [Q]uit")").Trim()
                if ($cargoAns -ieq "Q") {
                    throw "Install cancelled. Re-run Install-KARMA.cmd and select your runner's runtime bins\ or bin\ folder (NOT sources\...\target\release\)."
                } elseif (-not $cargoAns) {
                    $Dir = $runtimeCands[0].Dir
                    Write-Host "  [Redirect] Installing into runtime folder: $Dir" -ForegroundColor Green
                } elseif (($cargoAns -match '^\d+$') -and ([int]$cargoAns -ge 1) -and ([int]$cargoAns -le $runtimeCands.Count)) {
                    $Dir = $runtimeCands[[int]$cargoAns - 1].Dir
                    Write-Host "  [Redirect] Installing into runtime folder: $Dir" -ForegroundColor Green
                } elseif ($cargoAns -ieq "B") {
                    $rePicked = Pick-FolderDialog "Select your runner's runtime bins\ or bin\ folder (NOT target\release\)"
                    if (-not $rePicked) { $rePicked = ("$(Read-Host "  Paste your runtime bins\ or bin\ folder path")").Trim() }
                    if (-not $rePicked) { throw "Install cancelled." }
                    $rePicked = $rePicked.Trim().Trim('"')
                    if ($rePicked.Length -gt 3) { $rePicked = $rePicked.TrimEnd('\', '/') }
                    if (-not (Test-Path -LiteralPath $rePicked -PathType Container)) { throw "Folder not found: '$rePicked'" }
                    $Dir = (Resolve-Path -LiteralPath $rePicked).Path
                } elseif ($cargoAns -ine "H") {
                    $Dir = $runtimeCands[0].Dir
                    Write-Host "  [Redirect] Installing into runtime folder: $Dir" -ForegroundColor Green
                }
            } else {
                $cargoAns = ("$(Read-Host "  Install into this Cargo build directory anyway? [y/N] (pick your launcher's bins\ or bin\ folder instead)")").Trim()
                if ($cargoAns -ine "Y" -and $cargoAns -ine "YES") {
                    throw "Install cancelled. Re-run Install-KARMA.cmd and select your runner's runtime bins\ or bin\ folder (NOT target\release\)."
                }
            }
            $hasMsGameCfg = Test-Path -LiteralPath (Join-Path $Dir "MicrosoftGame.Config")
            $hasRpfFiles  = Test-HasRpfFiles $Dir
            $exes = @(Get-ChildItem -LiteralPath $Dir -Filter "*.exe" -File -ErrorAction SilentlyContinue)
            $nonWrapExes = @($exes | Where-Object { $_.Name -notmatch '(?i)(launcher|launcher-setup|setup|installer[^\\]*)\.exe$' })
            $hasD3D12Core = ((Test-Path -LiteralPath (Join-Path $Dir "D3D12\D3D12Core.dll")) -or (Test-Path -LiteralPath (Join-Path $Dir "D3D12Core.dll"))) -and ($nonWrapExes.Count -gt 0)
            $dx12Exes = @($nonWrapExes | Where-Object { Test-ExeImportsDx12 $_.FullName })
        } elseif ($runtimeCands.Count -gt 0) {
            Write-Host "   Tip: Re-run with -GameDir `"$($runtimeCands[0].Dir)`" to install into your launcher's runtime folder instead." -ForegroundColor Cyan
        }
    }

    $forceLauncherModsMode = $false
    $launcherInfo = Test-IsDesktopLauncherRoot $Dir
    if ($launcherInfo.IsLauncherRoot) {
        $reasonTxt = if ($launcherInfo.Reasons.Count -gt 0) { $launcherInfo.Reasons -join ", " } else { "desktop launcher layout" }
        Write-Host ""
        Write-Host "  ==========================================================================" -ForegroundColor Yellow
        Write-Host "   [!] DESKTOP GAME LAUNCHER FOLDER DETECTED!" -ForegroundColor Yellow
        Write-Host "  ==========================================================================" -ForegroundColor Yellow
        Write-Host "   Picked folder : $Dir" -ForegroundColor White
        Write-Host "   Detected      : $reasonTxt" -ForegroundColor DarkGray
        Write-Host "   This folder looks like a desktop game launcher, not the game engine folder." -ForegroundColor Yellow
        Write-Host "   Installing dxgi.dll next to the launcher can break its UI." -ForegroundColor Yellow
        Write-Host ""

        $engCands = @($launcherInfo.EngineCandidates)
        if ($AllowRedirect) {
            if ($launcherInfo.HasModsDir -and $engCands.Count -gt 0) {
                Write-Host "   Choose a safe install location (dxgi.dll will NOT be placed beside the launcher):" -ForegroundColor Cyan
                Write-Host "     [1] Install as mods\KARMADX12.dll + mods\karmaStuff\ (Recommended -- keeps launcher UI untouched)" -ForegroundColor Green
                for ($i = 0; $i -lt $engCands.Count; $i++) {
                    Write-Host ("     [{0}] Install into engine folder: {1}  ({2})" -f ($i + 2), $engCands[$i].Dir, ($engCands[$i].Exes -join ", ")) -ForegroundColor White
                }
                Write-Host "     [B] Browse for your game engine folder" -ForegroundColor Cyan
                Write-Host "     [Q] Cancel install" -ForegroundColor DarkGray
                Write-Host ""
                $lAns = ("$(Read-Host "  Press Enter for [1] mods\KARMADX12.dll, enter a number, [B]rowse, or [Q]uit")").Trim()
                if ($lAns -ieq "Q") {
                    throw "Install cancelled. Select your engine folder (e.g. engines\...\bin\) or use mods\KARMADX12.dll."
                } elseif (-not $lAns -or $lAns -eq "1") {
                    $forceLauncherModsMode = $true
                    Write-Host "  [Safe Mode] Installing as mods\KARMADX12.dll + mods\karmaStuff\ so the launcher UI stays untouched." -ForegroundColor Green
                } elseif (($lAns -match '^\d+$') -and ([int]$lAns -ge 2) -and ([int]$lAns -le ($engCands.Count + 1))) {
                    $Dir = $engCands[[int]$lAns - 2].Dir
                    Write-Host "  [Redirect] Installing into engine folder: $Dir" -ForegroundColor Green
                } elseif ($lAns -ieq "B") {
                    $rePicked = Pick-FolderDialog "Select your game engine .exe folder (NOT the desktop launcher root)"
                    if (-not $rePicked) { $rePicked = ("$(Read-Host "  Paste your game engine folder path")").Trim() }
                    if (-not $rePicked) { throw "Install cancelled." }
                    $rePicked = $rePicked.Trim().Trim('"')
                    if ($rePicked.Length -gt 3) { $rePicked = $rePicked.TrimEnd('\', '/') }
                    if (-not (Test-Path -LiteralPath $rePicked -PathType Container)) { throw "Folder not found: '$rePicked'" }
                    $Dir = (Resolve-Path -LiteralPath $rePicked).Path
                } else {
                    $forceLauncherModsMode = $true
                    Write-Host "  [Safe Mode] Installing as mods\KARMADX12.dll + mods\karmaStuff\ so the launcher UI stays untouched." -ForegroundColor Green
                }
            } elseif ($engCands.Count -gt 0) {
                Write-Host "   Found engine folder(s) inside this launcher:" -ForegroundColor Green
                for ($i = 0; $i -lt $engCands.Count; $i++) {
                    Write-Host ("     [{0}] {1}  ({2})" -f ($i + 1), $engCands[$i].Dir, ($engCands[$i].Exes -join ", ")) -ForegroundColor Cyan
                }
                Write-Host "     [M] Install as mods\KARMADX12.dll + mods\karmaStuff\ (keeps launcher UI untouched)" -ForegroundColor White
                Write-Host "     [B] Browse for a different folder" -ForegroundColor White
                Write-Host "     [Q] Cancel install" -ForegroundColor DarkGray
                Write-Host ""
                $lAns = ("$(Read-Host "  Press Enter for [1], enter [1-$($engCands.Count)], [M]ods mode, [B]rowse, or [Q]uit")").Trim()
                if ($lAns -ieq "Q") {
                    throw "Install cancelled. Select your engine folder (e.g. engines\...\bin\) or use mods\KARMADX12.dll."
                } elseif ($lAns -ieq "M") {
                    $forceLauncherModsMode = $true
                    Write-Host "  [Safe Mode] Installing as mods\KARMADX12.dll + mods\karmaStuff\ so the launcher UI stays untouched." -ForegroundColor Green
                } elseif (-not $lAns) {
                    $Dir = $engCands[0].Dir
                    Write-Host "  [Redirect] Installing into engine folder: $Dir" -ForegroundColor Green
                } elseif (($lAns -match '^\d+$') -and ([int]$lAns -ge 1) -and ([int]$lAns -le $engCands.Count)) {
                    $Dir = $engCands[[int]$lAns - 1].Dir
                    Write-Host "  [Redirect] Installing into engine folder: $Dir" -ForegroundColor Green
                } elseif ($lAns -ieq "B") {
                    $rePicked = Pick-FolderDialog "Select your game engine .exe folder (NOT the desktop launcher root)"
                    if (-not $rePicked) { $rePicked = ("$(Read-Host "  Paste your game engine folder path")").Trim() }
                    if (-not $rePicked) { throw "Install cancelled." }
                    $rePicked = $rePicked.Trim().Trim('"')
                    if ($rePicked.Length -gt 3) { $rePicked = $rePicked.TrimEnd('\', '/') }
                    if (-not (Test-Path -LiteralPath $rePicked -PathType Container)) { throw "Folder not found: '$rePicked'" }
                    $Dir = (Resolve-Path -LiteralPath $rePicked).Path
                } else {
                    $Dir = $engCands[0].Dir
                    Write-Host "  [Redirect] Installing into engine folder: $Dir" -ForegroundColor Green
                }
            } else {
                Write-Host "   KARMA will install as mods\KARMADX12.dll + mods\karmaStuff\ so the launcher's" -ForegroundColor Green
                Write-Host "   own DXGI/UI keeps working." -ForegroundColor Green
                Write-Host "     [1] Install as mods\KARMADX12.dll + mods\karmaStuff\ (Recommended)" -ForegroundColor Green
                Write-Host "     [B] Browse for your game engine .exe folder instead" -ForegroundColor Cyan
                Write-Host "     [Q] Cancel install" -ForegroundColor DarkGray
                Write-Host ""
                $lAns = ("$(Read-Host "  Press Enter for [1] mods\KARMADX12.dll, [B]rowse, or [Q]uit")").Trim()
                if ($lAns -ieq "Q") {
                    throw "Install cancelled."
                } elseif ($lAns -ieq "B") {
                    $rePicked = Pick-FolderDialog "Select your game engine .exe folder (NOT the desktop launcher root)"
                    if (-not $rePicked) { $rePicked = ("$(Read-Host "  Paste your game engine folder path")").Trim() }
                    if (-not $rePicked) { throw "Install cancelled." }
                    $rePicked = $rePicked.Trim().Trim('"')
                    if ($rePicked.Length -gt 3) { $rePicked = $rePicked.TrimEnd('\', '/') }
                    if (-not (Test-Path -LiteralPath $rePicked -PathType Container)) { throw "Folder not found: '$rePicked'" }
                    $Dir = (Resolve-Path -LiteralPath $rePicked).Path
                } else {
                    $forceLauncherModsMode = $true
                    Write-Host "  [Safe Mode] Installing as mods\KARMADX12.dll + mods\karmaStuff\." -ForegroundColor Green
                }
            }
        } else {
            # Unattended (-GameDir): NEVER drop dxgi.dll or version.dll beside a desktop launcher EXE!
            $reqProxy = $ProxyName.Trim().ToLowerInvariant()
            if ($reqProxy -eq "dxgi" -or $reqProxy -eq "version") {
                $engHint = if ($engCands.Count -gt 0) { " or pass -GameDir `"$($engCands[0].Dir)`"" } else { "" }
                throw "Refusing to install $reqProxy.dll next to a desktop game launcher in '$Dir' (this can break the launcher UI). Re-run with -ProxyName mods to install into mods\KARMADX12.dll$engHint."
            }
            if ($launcherInfo.HasModsDir -or ($reqProxy -eq "mods")) {
                $forceLauncherModsMode = $true
                Write-Host "   [Safe Mode] Targeting mods\KARMADX12.dll + mods\karmaStuff\ so the launcher's own DXGI/UI keeps working." -ForegroundColor Green
            } elseif ($engCands.Count -gt 0) {
                $Dir = $engCands[0].Dir
                Write-Host "   [Redirect] Automatically targeting engine folder instead of launcher root: $Dir" -ForegroundColor Green
            } else {
                $forceLauncherModsMode = $true
                Write-Host "   [Safe Mode] Targeting mods\KARMADX12.dll + mods\karmaStuff\ so the launcher's own DXGI/UI keeps working." -ForegroundColor Green
            }
        }
        $hasMsGameCfg = Test-Path -LiteralPath (Join-Path $Dir "MicrosoftGame.Config")
        $hasRpfFiles  = Test-HasRpfFiles $Dir
        $exes = @(Get-ChildItem -LiteralPath $Dir -Filter "*.exe" -File -ErrorAction SilentlyContinue)
        $nonWrapExes = @($exes | Where-Object { $_.Name -notmatch '(?i)(launcher|launcher-setup|setup|installer[^\\]*)\.exe$' })
        $hasD3D12Core = ((Test-Path -LiteralPath (Join-Path $Dir "D3D12\D3D12Core.dll")) -or (Test-Path -LiteralPath (Join-Path $Dir "D3D12Core.dll"))) -and ($nonWrapExes.Count -gt 0)
        $dx12Exes = @($nonWrapExes | Where-Object { Test-ExeImportsDx12 $_.FullName })
    }

    if ((-not $forceLauncherModsMode) -and $dx12Exes.Count -eq 0 -and (-not $hasD3D12Core)) {
        $isD3D12Subdir = (((Split-Path -Leaf $Dir) -ieq "D3D12") -or (Test-Path -LiteralPath (Join-Path $Dir "D3D12Core.dll") -PathType Leaf)) -and ($exes.Count -eq 0)
        $companions = @(Find-CompanionDx12EngineDirs $Dir)
        if ($companions.Count -gt 0) {
            Write-Host ""
            if ($isD3D12Subdir) {
                Write-Host "  [!] D3D12\ AGILITY SDK SUBFOLDER DETECTED: '$Dir'" -ForegroundColor Yellow
                Write-Host "      dxgi.dll MUST go in the parent runner folder next to your .exe (NOT inside D3D12\)!" -ForegroundColor Yellow
            } elseif ($exes.Count -eq 0) {
                Write-Host "  [!] PARENT FOLDER DETECTED: '$Dir'" -ForegroundColor Yellow
                Write-Host "      No .exe was found directly in this folder -- dxgi.dll MUST go inside the .exe subfolder!" -ForegroundColor Yellow
                Write-Host "      (For example, if your runner lives inside a '\bin\' subfolder, pick that '\bin\' folder.)" -ForegroundColor Yellow
            } else {
                Write-Host "  [!] GUI LAUNCHER / WRAPPER FOLDER DETECTED: '$Dir'" -ForegroundColor Yellow
                Write-Host "      None of the .exe files here directly import d3d12.dll / dxgi.dll." -ForegroundColor Yellow
                Write-Host "      Installing dxgi.dll next to a GUI launcher will NOT load inside the game!" -ForegroundColor Yellow
            }
            Write-Host ""
            Write-Host "      Found the actual DirectX 12 engine .exe folder(s):" -ForegroundColor Green
            for ($i = 0; $i -lt $companions.Count; $i++) {
                $c = $companions[$i]
                Write-Host ("        [{0}] {1}  ({2})" -f ($i + 1), $c.Dir, ($c.Exes -join ", ")) -ForegroundColor Cyan
            }
            Write-Host ""
            if ($AllowRedirect) {
                $ans = Read-Host "  Press Enter to install into [1], enter a number, or type 'H' to force install in original folder"
                $t = $ans.Trim()
                if (-not $t) {
                    $Dir = $companions[0].Dir
                    Write-Host "  [Redirect] Installing into: $Dir" -ForegroundColor Green
                } elseif ($t -match '^\d+$') {
                    $pickIdx = [int]$t - 1
                    if ($pickIdx -ge 0 -and $pickIdx -lt $companions.Count) {
                        $Dir = $companions[$pickIdx].Dir
                        Write-Host "  [Redirect] Installing into: $Dir" -ForegroundColor Green
                    }
                } elseif ($t -ine "H") {
                    Write-Host "  [Redirect] Installing into: $($companions[0].Dir)" -ForegroundColor Green
                    $Dir = $companions[0].Dir
                }
            } else {
                Write-Host "      Tip: Re-run with -GameDir `"$($companions[0].Dir)`" to install into the real DX12 engine .exe folder." -ForegroundColor Yellow
            }
            # Refresh checks for the resolved target folder
            $hasMsGameCfg = Test-Path -LiteralPath (Join-Path $Dir "MicrosoftGame.Config")
            $hasRpfFiles  = Test-HasRpfFiles $Dir
            $exes = @(Get-ChildItem -LiteralPath $Dir -Filter "*.exe" -File -ErrorAction SilentlyContinue)
            $nonWrapExes = @($exes | Where-Object { $_.Name -notmatch '(?i)(launcher|launcher-setup|setup|installer[^\\]*)\.exe$' })
            $hasD3D12Core = ((Test-Path -LiteralPath (Join-Path $Dir "D3D12\D3D12Core.dll")) -or (Test-Path -LiteralPath (Join-Path $Dir "D3D12Core.dll"))) -and ($nonWrapExes.Count -gt 0)
            $dx12Exes = @($nonWrapExes | Where-Object { Test-ExeImportsDx12 $_.FullName })
        }
    }

    if (($hasMsGameCfg -or $hasRpfFiles) -and ($dx12Exes.Count -eq 0) -and (-not $hasD3D12Core)) {
        throw "WRONG FOLDER -- '$Dir' is the raw game files folder (MicrosoftGame.Config / .rpf detected with no Windows DX12 .exe), NOT your launcher / runner folder! Install KARMA into your Windows DX12 runner folder (the folder with your runner .exe or its \bin\ subfolder) instead."
    } elseif ($exes.Count -eq 0) {
        Write-Host ""
        Write-Host "  [!] WARNING: No .exe found in '$Dir'!" -ForegroundColor Yellow
        Write-Host "      You likely picked a parent folder instead of the folder containing your .exe." -ForegroundColor Yellow
        Write-Host "      dxgi.dll MUST sit in the EXACT folder as your game or runner .exe (for example, '...\bin\')." -ForegroundColor Yellow
        $nestedExes = @(Get-ChildItem -LiteralPath $Dir -Directory -ErrorAction SilentlyContinue | Select-Object -First 25 | ForEach-Object {
            Get-ChildItem -LiteralPath $_.FullName -Filter "*.exe" -File -ErrorAction SilentlyContinue
            foreach ($bName in @("bins", "bin")) {
                $binSub = Join-Path $_.FullName $bName
                if (Test-Path -LiteralPath $binSub -PathType Container) {
                    Get-ChildItem -LiteralPath $binSub -Filter "*.exe" -File -ErrorAction SilentlyContinue
                }
            }
        } | Select-Object -First 5)
        if ($nestedExes.Count -gt 0) {
            Write-Host "      Hint -- found .exe file(s) inside nearby subfolder(s):" -ForegroundColor Cyan
            foreach ($ne in $nestedExes) {
                Write-Host ("        -> {0}  ({1})" -f $ne.DirectoryName, $ne.Name) -ForegroundColor White
            }
        }
        Write-Host ""
    } elseif ($dx12Exes.Count -eq 0 -and (-not $hasD3D12Core)) {
        Write-Host ""
        Write-Host "  [!] NOTE: None of the .exe files in '$Dir' statically import d3d12.dll / dxgi.dll." -ForegroundColor Yellow
        Write-Host "      If this is a desktop GUI launcher that spawns a separate engine .exe elsewhere," -ForegroundColor Yellow
        Write-Host "      install dxgi.dll into that engine .exe folder instead. (Check karmaStuff\karma_proxy.log after launch!)" -ForegroundColor Yellow
        Write-Host ""
    }

    $bins = Ensure-Built

    $effectiveMode = Resolve-KARMAInstallMode $InstallMode $Dir
    $dstDll = Join-Path $Dir "dxgi.dll"
    $verDll = Join-Path $Dir "version.dll"
    $modsDir = Join-Path $Dir "mods"
    $modsDll = Join-Path $modsDir "KARMADX12.dll"
    $chainDll = Join-Path $Dir "dxgi_chain.dll"
    $optiDll = Join-Path $Dir "OptiScaler.dll"
    $origDll = Join-Path $Dir "dxgi_orig.dll"
    $stuff = Join-Path $Dir "karmaStuff"
    $marker = Join-Path $stuff ".karma_dxgi_installed"
    $verMarker = Join-Path $stuff ".karma_version_installed"
    $modsMarker = Join-Path $stuff ".karma_mods_installed"
    $thirdPartyChainMark = Join-Path $stuff ".karma_chained_from_thirdparty_dxgi"
    $optiRenamedMark = Join-Path $stuff ".karma_renamed_optiscaler_from_dxgi"

    # Determine target proxy filename (`dxgi.dll`, `version.dll`, or `mods\KARMADX12.dll`).
    $existingProxyRel = Get-InstalledKARMAProxyRelPath $Dir
    if ($forceLauncherModsMode) {
        $targetProxyRel = if ($existingProxyRel -like "mods\*") { $existingProxyRel } else { "mods\KARMADX12.dll" }
    } else {
        $targetProxyRel = switch ($ProxyName.Trim().ToLowerInvariant()) {
            "version" { "version.dll" }
            "mods"    { "mods\KARMADX12.dll" }
            "dxgi"    { "dxgi.dll" }
            default   { if ($existingProxyRel) { $existingProxyRel } else { "dxgi.dll" } }
        }
    }
    $stuff = Get-KARMAStuffDirForTarget $Dir $targetProxyRel $forceLauncherModsMode
    $marker = Join-Path $stuff ".karma_dxgi_installed"
    $verMarker = Join-Path $stuff ".karma_version_installed"
    $modsMarker = Join-Path $stuff ".karma_mods_installed"
    $thirdPartyChainMark = Join-Path $stuff ".karma_chained_from_thirdparty_dxgi"
    $optiRenamedMark = Join-Path $stuff ".karma_renamed_optiscaler_from_dxgi"

    $dstLockedForRead = (Test-Path -LiteralPath $dstDll -PathType Leaf) -and (Test-FileLockedExclusively $dstDll)
    $hasThirdPartyDxgi = (Test-Path -LiteralPath $dstDll -PathType Leaf) -and (-not $dstLockedForRead) -and (-not (Test-IsKARMAProxyDll $dstDll))
    $verLockedForRead = (Test-Path -LiteralPath $verDll -PathType Leaf) -and (Test-FileLockedExclusively $verDll)
    $hasThirdPartyVersion = (Test-Path -LiteralPath $verDll -PathType Leaf) -and (-not $verLockedForRead) -and (-not (Test-IsKARMAProxyDll $verDll))

    # When an existing third-party dxgi.dll (OptiScaler / ReShade / Streamline / DLSS / camera) is detected during
    # interactive install (and user didn't force -ProxyName), offer `version.dll` coexistence as the recommended choice
    # so OptiScaler + Streamline FG / ReShade / DLSS 5 keep `dxgi.dll` 100% untouched!
    if ($hasThirdPartyDxgi -and (-not $ProxyName) -and (-not $existingProxyRel) -and (-not $forceLauncherModsMode) -and $AllowRedirect) {
        $preKb = 0
        try {
            $pfi = Get-Item -LiteralPath $dstDll -ErrorAction SilentlyContinue
            if ($pfi) { $preKb = [math]::Round($pfi.Length / 1KB, 1) }
        } catch {}
        $preInfo = Get-ThirdPartyDxgiKind $dstDll $Dir
        $preKind = $preInfo.Kind
        $preTag  = if ($preInfo.Description) { "$($preInfo.Description) ($preKb KB)" } else { "$preKb KB third-party mod DLL" }
        Write-Host ""
        Write-Host "  [!] EXISTING 'dxgi.dll' MOD DETECTED ($preTag)!" -ForegroundColor Yellow
        Write-Host "      Keeping your existing '$preKind' dxgi.dll untouched lets OptiScaler, ReShade," -ForegroundColor Green
        Write-Host "      other mod menus, and multiplayer loaders keep working automatically." -ForegroundColor Green
        Write-Host ""
        Write-Host "      IMPORTANT: Never rename dxgi.dll to a random DLL name -- Windows checks DLL" -ForegroundColor Yellow
        Write-Host "      export tables, so random names will NOT load! Always install KARMA as" -ForegroundColor Yellow
        Write-Host "      'version.dll' (or 'mods\KARMADX12.dll' for mods\ / ASI loaders) instead." -ForegroundColor Yellow
        Write-Host ""
        if (-not $hasThirdPartyVersion) {
            Write-Host "      Choose how to install KARMA DX12 alongside ${preKind}:" -ForegroundColor Cyan
            Write-Host "        [1] Install as version.dll (Recommended -- keeps your existing dxgi.dll mod working automatically!)" -ForegroundColor Green
            Write-Host "        [2] Install as dxgi.dll (preserves OptiScaler as OptiScaler.dll / chains others as dxgi_chain.dll)" -ForegroundColor White
            Write-Host "        [3] Install as mods\KARMADX12.dll (keeps dxgi.dll untouched -- for mods\ / ASI loaders)" -ForegroundColor White
            Write-Host ""
            $coexAns = (Read-Host "  Press Enter for [1] version.dll, or enter 1, 2, or 3").Trim()
            if (-not $coexAns -or $coexAns -eq "1") {
                $targetProxyRel = "version.dll"
                Write-Host "  [Coexistence] Installing KARMA as 'version.dll' (existing $preKind dxgi.dll left 100% untouched!)." -ForegroundColor Green
            } elseif ($coexAns -eq "3") {
                $targetProxyRel = "mods\KARMADX12.dll"
                Write-Host "  [Coexistence] Installing KARMA into 'mods\KARMADX12.dll' (existing $preKind dxgi.dll left 100% untouched!)." -ForegroundColor Green
            } else {
                $targetProxyRel = "dxgi.dll"
            }
        } else {
            Write-Host "      Note: A third-party 'version.dll' is also present here (will NOT be overwritten)." -ForegroundColor Yellow
            Write-Host "        [1] Install as dxgi.dll (preserves OptiScaler as OptiScaler.dll / chains others as dxgi_chain.dll)" -ForegroundColor Green
            Write-Host "        [2] Install as mods\KARMADX12.dll (keeps dxgi.dll and version.dll untouched -- for mods\ / ASI loaders)" -ForegroundColor White
            Write-Host ""
            $coexAns = (Read-Host "  Press Enter for [1] dxgi.dll, or enter 1 or 2").Trim()
            if ($coexAns -eq "2") {
                $targetProxyRel = "mods\KARMADX12.dll"
                Write-Host "  [Coexistence] Installing KARMA into 'mods\KARMADX12.dll' (existing dxgi.dll left 100% untouched!)." -ForegroundColor Green
            } else {
                $targetProxyRel = "dxgi.dll"
            }
        }
        Write-Host ""
    }

    if (($targetProxyRel -ieq "version.dll") -and $hasThirdPartyVersion) {
        Write-Host ""
        Write-Host "  [!] Refusing to overwrite existing third-party '$verDll' (not a KARMA DX12 proxy DLL)!" -ForegroundColor Red
        Write-Host "      Re-run with -ProxyName dxgi or -ProxyName mods instead so your existing version.dll is preserved." -ForegroundColor Yellow
        Write-Host ""
        exit 1
    }

    $preservedThirdPartyTarget = ""
    $preservedOptiScaler = $false
    $activeThirdPartyHash = ""
    $installedProxyPath = Join-Path $Dir $targetProxyRel
    $srcDll = Resolve-ModeProxyDll $RepoRoot $effectiveMode $bins.Dll $targetProxyRel
    if (-not $srcDll -or -not (Test-Path -LiteralPath $srcDll)) {
        throw "Could not find KARMA proxy DLL for mode '$effectiveMode' ($targetProxyRel)."
    }

    if ($targetProxyRel -ieq "dxgi.dll") {
        # Clean up any accidental self-backup / self-chain of an older KARMA dxgi.dll from a prior manual install.
        $bak = "$dstDll.bak"
        if ((Test-Path -LiteralPath $bak) -and (Test-IsKARMAProxyDll $bak)) {
            Remove-Item -LiteralPath $bak -Force -ErrorAction SilentlyContinue
            Write-Host "[Upgrade] Removed stale KARMA self-backup: $bak" -ForegroundColor Yellow
        }
        if ((Test-Path -LiteralPath $chainDll) -and (Test-IsKARMAProxyDll $chainDll)) {
            Remove-Item -LiteralPath $chainDll -Force -ErrorAction SilentlyContinue
            Write-Host "[Upgrade] Removed stale KARMA self-chain DLL: $chainDll" -ForegroundColor Yellow
        }
        if ((Test-Path -LiteralPath $origDll) -and (Test-IsKARMAProxyDll $origDll)) {
            Remove-Item -LiteralPath $origDll -Force -ErrorAction SilentlyContinue
            Write-Host "[Upgrade] Removed stale KARMA self-orig DLL: $origDll" -ForegroundColor Yellow
        }
        # If switching back from a prior KARMA version.dll or mods\ install, remove ONLY verified KARMA copies so KARMA never double-loads.
        if ((Test-Path -LiteralPath $verDll -PathType Leaf) -and (Test-IsKARMAProxyDll $verDll)) {
            Remove-Item -LiteralPath $verDll -Force -ErrorAction SilentlyContinue
            Write-Host "[Switch] Removed previous KARMA version.dll to avoid double-loading." -ForegroundColor Yellow
        }
        if ((Test-Path -LiteralPath $modsDll -PathType Leaf) -and (Test-IsKARMAProxyDll $modsDll)) {
            Remove-Item -LiteralPath $modsDll -Force -ErrorAction SilentlyContinue
            Write-Host "[Switch] Removed previous KARMA mods\KARMADX12.dll to avoid double-loading." -ForegroundColor Yellow
        }

        # Preserve ANY non-KARMA dxgi.dll safely so users NEVER lose another mod's dxgi.dll:
        # - OptiScaler MUST be renamed to `OptiScaler.dll` (OptiScaler rejects `dxgi_chain.dll` / `dxgi_optiscaler.dll`!).
        # - ReShade, camera, ultrawide, Special K, and other mods chain cleanly via `dxgi_chain.dll`.
        if ($hasThirdPartyDxgi) {
            $modKb = 0
            try {
                $fi = Get-Item -LiteralPath $dstDll -ErrorAction SilentlyContinue
                if ($fi) { $modKb = [math]::Round($fi.Length / 1KB, 1) }
                $activeThirdPartyHash = (Get-FileHash -LiteralPath $dstDll -Algorithm SHA256).Hash
            } catch {}
            $modInfo = Get-ThirdPartyDxgiKind $dstDll $Dir
            $modDesc = $modInfo.Description
            $modKind = $modInfo.Kind
            $modTag = if ($modDesc) { "$modDesc ($modKb KB)" } else { "$modKb KB third-party mod DLL" }

            if ($modKind -eq "OptiScaler") {
                if (Test-Path -LiteralPath $optiDll -PathType Leaf) {
                    $sameAsOpti = $false
                    try {
                        $hOpti = (Get-FileHash -LiteralPath $optiDll -Algorithm SHA256).Hash
                        $sameAsOpti = ($activeThirdPartyHash -and ($activeThirdPartyHash -ieq $hOpti))
                    } catch {}
                    if (-not $sameAsOpti) {
                        Copy-Item -LiteralPath $optiDll -Destination "$optiDll.prev.bak" -Force -ErrorAction SilentlyContinue
                        Copy-Item -LiteralPath $dstDll -Destination $optiDll -Force
                    }
                } else {
                    Copy-Item -LiteralPath $dstDll -Destination $optiDll -Force
                }
                $preservedThirdPartyTarget = $optiDll
                $preservedOptiScaler = $true
            } elseif (-not (Test-Path -LiteralPath $chainDll -PathType Leaf)) {
                Copy-Item -LiteralPath $dstDll -Destination $chainDll -Force
                $preservedThirdPartyTarget = $chainDll
            } else {
                $sameAsChain = $false
                try {
                    $hChain = (Get-FileHash -LiteralPath $chainDll -Algorithm SHA256).Hash
                    $sameAsChain = ($activeThirdPartyHash -and ($activeThirdPartyHash -ieq $hChain))
                } catch {}
                if ($sameAsChain) {
                    $preservedThirdPartyTarget = $chainDll
                } elseif (Test-Path -LiteralPath $thirdPartyChainMark -PathType Leaf) {
                    # User upgraded their third-party mod's dxgi.dll after a previous KARMA install:
                    # back up the older dxgi_chain.dll and promote the NEW dxgi.dll into dxgi_chain.dll!
                    Copy-Item -LiteralPath $chainDll -Destination "$chainDll.prev.bak" -Force -ErrorAction SilentlyContinue
                    Copy-Item -LiteralPath $dstDll -Destination $chainDll -Force
                    $preservedThirdPartyTarget = $chainDll
                } else {
                    # User manually placed a separate dxgi_chain.dll; keep it intact and back up this dxgi.dll.
                    Copy-Item -LiteralPath $dstDll -Destination $bak -Force
                    $preservedThirdPartyTarget = $bak
                }
            }
            Write-Host ""
            if ($modKind -eq "OptiScaler") {
                Write-Host "  [!] OptiScaler DETECTED IN TARGET FOLDER ($modTag)!" -ForegroundColor Yellow
                Write-Host "      Preserved OptiScaler safely as: OptiScaler.dll (NOT dxgi_chain.dll -- OptiScaler requires OptiScaler.dll!)" -ForegroundColor Green
                Write-Host "      KARMA DX12 auto-loads OptiScaler.dll side by side on startup so BOTH run together cleanly," -ForegroundColor Green
                Write-Host "      and Uninstall-KARMA.cmd restores OptiScaler.dll back to dxgi.dll automatically." -ForegroundColor Cyan
                Write-Host "      Tip: For Streamline FG requiring OptiScaler as dxgi.dll, use -ProxyName version (or run interactively)." -ForegroundColor Cyan
            } elseif ($modKind -eq "ReShade") {
                Write-Host "  [!] ReShade DETECTED IN TARGET FOLDER ($modTag)!" -ForegroundColor Yellow
                Write-Host "      Preserved ReShade safely as: $(Split-Path -Leaf $preservedThirdPartyTarget) (NOT deleted or overwritten!)" -ForegroundColor Green
                Write-Host "      KARMA DX12 will chain-load ReShade automatically on startup so BOTH run together." -ForegroundColor Green
                Write-Host "      Tip: You can also keep ReShade as dxgi.dll and install KARMA via -ProxyName version or -ProxyName mods." -ForegroundColor Cyan
            } else {
                Write-Host "  [!] EXISTING THIRD-PARTY 'dxgi.dll' DETECTED ($modTag)!" -ForegroundColor Yellow
                Write-Host "      Preserved safely as: $(Split-Path -Leaf $preservedThirdPartyTarget) (NOT deleted or overwritten!)" -ForegroundColor Green
                Write-Host "      KARMA DX12 will automatically chain-load it on startup so BOTH mods work together" -ForegroundColor Green
                Write-Host "      (e.g. camera / ultrawide / ReShade), and Uninstall restores your original dxgi.dll." -ForegroundColor Cyan
                Write-Host "      Tip: You can also keep dxgi.dll untouched and install KARMA via -ProxyName version or -ProxyName mods." -ForegroundColor Cyan
            }
            Write-Host ""
        }

        Copy-ProxyDllSafe $srcDll $dstDll $Dir
        try { Unblock-File -LiteralPath $dstDll -ErrorAction SilentlyContinue } catch {}
        Stage-StuffDir $stuff
        Set-Content -LiteralPath $marker -Value "karma-dx12-proxy" -Encoding ASCII
        Remove-Item -LiteralPath $verMarker -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $modsMarker -Force -ErrorAction SilentlyContinue
        if ($preservedOptiScaler) {
            Set-Content -LiteralPath $optiRenamedMark -Value "dxgi.dll" -Encoding ASCII
        } elseif ($preservedThirdPartyTarget -and ($preservedThirdPartyTarget -ieq $chainDll)) {
            Set-Content -LiteralPath $thirdPartyChainMark -Value "dxgi.dll" -Encoding ASCII
        }
        Repair-LegacyMisnamedOptiScaler $Dir $stuff
        Resolve-ConflictingUltrawideDxgi $Dir $stuff $AllowRedirect $activeThirdPartyHash
    } else {
        # Coexistence mode (`version.dll` or `mods\KARMADX12.dll`): leave any third-party dxgi.dll 100% untouched!
        if ((Test-Path -LiteralPath $dstDll -PathType Leaf) -and (Test-IsKARMAProxyDll $dstDll)) {
            Remove-Item -LiteralPath $dstDll -Force -ErrorAction SilentlyContinue
            Write-Host "[Switch] Removed previous KARMA dxgi.dll to avoid double-loading." -ForegroundColor Yellow
        }
        if (($targetProxyRel -ieq "version.dll") -and (Test-Path -LiteralPath $modsDll -PathType Leaf) -and (Test-IsKARMAProxyDll $modsDll)) {
            Remove-Item -LiteralPath $modsDll -Force -ErrorAction SilentlyContinue
            Write-Host "[Switch] Removed previous KARMA mods\KARMADX12.dll to avoid double-loading." -ForegroundColor Yellow
        }
        if (($targetProxyRel -like "mods\*") -and (Test-Path -LiteralPath $verDll -PathType Leaf) -and (Test-IsKARMAProxyDll $verDll)) {
            Remove-Item -LiteralPath $verDll -Force -ErrorAction SilentlyContinue
            Write-Host "[Switch] Removed previous KARMA version.dll to avoid double-loading." -ForegroundColor Yellow
        }

        $proxyParent = Split-Path -Parent $installedProxyPath
        if ($proxyParent -and (-not (Test-Path -LiteralPath $proxyParent -PathType Container))) {
            New-Item -ItemType Directory -Path $proxyParent -Force | Out-Null
        }
        Copy-ProxyDllSafe $srcDll $installedProxyPath $proxyParent
        try { Unblock-File -LiteralPath $installedProxyPath -ErrorAction SilentlyContinue } catch {}
        Stage-StuffDir $stuff
        Remove-Item -LiteralPath $marker -Force -ErrorAction SilentlyContinue
        if ($targetProxyRel -ieq "version.dll") {
            Set-Content -LiteralPath $verMarker -Value "karma-dx12-version-proxy" -Encoding ASCII
            Remove-Item -LiteralPath $modsMarker -Force -ErrorAction SilentlyContinue
        } else {
            Set-Content -LiteralPath $modsMarker -Value $targetProxyRel -Encoding ASCII
            Remove-Item -LiteralPath $verMarker -Force -ErrorAction SilentlyContinue
        }
    }

    Write-KARMAProxyRelPathFile $stuff $targetProxyRel
    Register-InstalledKARMADir $Dir
    if ($targetProxyRel -ieq "dxgi.dll") {
        Protect-LauncherMenuPs1Dxgi $Dir $stuff
        Warn-LauncherBatchDxgiDelete $Dir
    }
    try {
        if (Test-Path -LiteralPath $optiDll -PathType Leaf) {
            Unblock-File -LiteralPath $optiDll -ErrorAction SilentlyContinue
        }
        if (Test-Path -LiteralPath $chainDll -PathType Leaf) {
            Unblock-File -LiteralPath $chainDll -ErrorAction SilentlyContinue
        }
        if (Test-Path -LiteralPath $origDll -PathType Leaf) {
            Unblock-File -LiteralPath $origDll -ErrorAction SilentlyContinue
        }
        Unblock-KARMAFiles $stuff
    } catch {}

    # Drop a 1-click updater + uninstaller right into the target folder and record installed version & mode.
    $installedVer = Get-LocalKARMAVersion $RepoRoot
    Write-KARMAVersionFile $stuff $installedVer
    Write-KARMAInstallModeFile $stuff $effectiveMode

    # Optional Chaos & Fun Pack addon (strictly OFF by default; never installed in zero-cheats Online mode).
    $chaosInstalled = $false
    $existingChaosDst = Join-Path $stuff "plugins\karma_chaos_pack.dll"
    if ($effectiveMode -eq "online") {
        if (Test-Path -LiteralPath $existingChaosDst -PathType Leaf) {
            Remove-Item -LiteralPath $existingChaosDst -Force -ErrorAction SilentlyContinue
            Write-Host "[Addon] Removed karma_chaos_pack.dll (Online mode is zero-cheats)." -ForegroundColor Yellow
        }
    } else {
        $chaosSrc = Get-ChaosPackSourceDll $RepoRoot
        if ($chaosSrc) {
            $wantChaos = [bool]$WithChaosPack
            if ((-not $wantChaos) -and $AllowRedirect) {
                Write-Host ""
                $chaosAns = (Read-Host "  Install optional Chaos & Fun Pack addon (Superpowers, Gravity/Portal Guns, Car Fly, Rainbomizer)? [y/N]").Trim()
                if ($chaosAns -ieq "Y" -or $chaosAns -ieq "YES") {
                    $wantChaos = $true
                }
            }
            if ($wantChaos) {
                $chaosInstalled = Sync-OptionalChaosPack $RepoRoot $stuff $true
            }
        }
    }
    try {
        $selfScript = if ($PSCommandPath -and (Test-Path -LiteralPath $PSCommandPath -PathType Leaf)) { $PSCommandPath } else { Join-Path $RepoRoot "scripts\install.ps1" }
        if ($selfScript -and (Test-Path -LiteralPath $selfScript -PathType Leaf)) {
            $dstSelfScript = Join-Path $stuff "install.ps1"
            if (-not $selfScript.Equals($dstSelfScript, [System.StringComparison]::OrdinalIgnoreCase)) {
                Copy-Item -LiteralPath $selfScript -Destination $dstSelfScript -Force
            }
        }
    } catch {}
    $updaterCmd = Join-Path $Dir "Update-KARMA.cmd"
    Write-UpdateKARMACmd $updaterCmd

    $fwStatus = Ensure-CoopLanFirewallForInstall $effectiveMode $AllowRedirect

    $uninst = Join-Path $Dir "Uninstall-KARMA.cmd"
    Write-UninstallKARMACmd $uninst

    Write-Host ""
    Write-Host "  Installed KARMA DX12 successfully!" -ForegroundColor Cyan
    Write-Host "  Game / Runner folder : $Dir" -ForegroundColor White
    Write-Host "  Proxy DLL            : $installedProxyPath" -ForegroundColor White
    Write-Host "  Config & Previews    : $stuff" -ForegroundColor White
    Write-Host "  Log (after launch)   : $stuff\karma_proxy.log" -ForegroundColor White
    if (($targetProxyRel -ne "dxgi.dll") -and $hasThirdPartyDxgi) {
        Write-Host "  Coexisting dxgi.dll  : $dstDll (left 100% untouched!)" -ForegroundColor Green
    } elseif (Test-Path -LiteralPath (Join-Path $Dir "dxgi_chain.dll") -PathType Leaf) {
        Write-Host "  Chained DXGI Mod     : $(Join-Path $Dir 'dxgi_chain.dll') (auto-chained)" -ForegroundColor Green
    } elseif (Test-Path -LiteralPath (Join-Path $Dir "dxgi_orig.dll") -PathType Leaf) {
        Write-Host "  Chained DXGI Mod     : $(Join-Path $Dir 'dxgi_orig.dll') (auto-chained)" -ForegroundColor Green
    }
    $installedRvasPath = "$stuff\rvas.json"
    $instSchema = Get-RvaSchemaVersion $installedRvasPath
    $instRvas   = Get-PopulatedRvaCount $installedRvasPath
    $expSchema  = Get-RvaSchemaVersion "$RepoRoot\config\rvas.example.json"
    if ($instRvas -gt 0) {
        $schemaTag  = if ($expSchema -gt 0 -and $instSchema -lt $expSchema) { "Built-in v$expSchema + v$instSchema override ($instRvas entries)" } elseif ($instSchema -gt 0) { "v$instSchema ($instRvas entries -- OK)" } else { "$instRvas entries" }
        Write-Host "  RVA Database         : $schemaTag" -ForegroundColor Green
    } else {
        $embVer = if ($expSchema -gt 0) { "Schema v$expSchema " } else { "" }
        Write-Host "  RVA Database         : Built-in embedded (${embVer}inside dxgi.dll -- ready to play!)" -ForegroundColor Green
    }
    Write-Host "  Install Mode         : $(Get-KARMAInstallModeLabel $effectiveMode)" -ForegroundColor Cyan
    if (($effectiveMode -eq "both" -or $effectiveMode -eq "online") -and ($fwStatus -in @("applied", "applied-elevated", "already-present"))) {
        Write-Host "  LAN Firewall Rule    : $COOP_FW_RULE_NAME (UDP $COOP_FW_UDP_PORTS; Private/Domain -- OK)" -ForegroundColor Green
    }
    if ($chaosInstalled) {
        Write-Host "  Optional Addon       : Chaos & Fun Pack (karmaStuff\plugins\karma_chaos_pack.dll)" -ForegroundColor Cyan
    }
    Write-Host "  Updater              : $updaterCmd" -ForegroundColor DarkGray
    Write-Host "  Uninstaller          : $uninst" -ForegroundColor DarkGray
    Write-Host ""
    Write-Host "  NEXT STEPS:" -ForegroundColor Green
    Write-Host "   1. Launch your game normally." -ForegroundColor White
    Write-Host "   2. Press F7 (or RB + D-Pad Down on controller) in-game!" -ForegroundColor White
    Write-Host ""
}

function Get-InstallRegistryPath {
    if (-not $env:LOCALAPPDATA) { return "" }
    return Join-Path $env:LOCALAPPDATA "KARMADX12\installed_dirs.txt"
}

function Register-InstalledKARMADir([string]$Dir) {
    $reg = Get-InstallRegistryPath
    if (-not $reg -or -not $Dir) { return }
    try {
        $norm = (Resolve-Path -LiteralPath $Dir).Path
        $parent = Split-Path -Parent $reg
        if (-not (Test-Path -LiteralPath $parent)) {
            New-Item -ItemType Directory -Path $parent -Force | Out-Null
        }
        $existing = @()
        if (Test-Path -LiteralPath $reg -PathType Leaf) {
            $existing = @(Get-Content -LiteralPath $reg -ErrorAction SilentlyContinue | Where-Object { $_ -and $_.Trim() })
        }
        $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
        $list = New-Object System.Collections.Generic.List[string]
        foreach ($p in $existing) {
            $t = $p.Trim()
            if ($t -and $seen.Add($t)) { $list.Add($t) }
        }
        if ($seen.Add($norm)) { $list.Add($norm) }
        Set-Content -LiteralPath $reg -Value $list -Encoding UTF8
    } catch {}
}

function Unregister-InstalledKARMADir([string]$Dir) {
    $reg = Get-InstallRegistryPath
    if (-not $reg -or (-not (Test-Path -LiteralPath $reg -PathType Leaf))) { return }
    try {
        $norm = $Dir.Trim().Trim('"')
        try { $norm = (Resolve-Path -LiteralPath $norm).Path } catch {}
        $kept = @(Get-Content -LiteralPath $reg -ErrorAction SilentlyContinue | Where-Object {
            $t = "$($_)".Trim()
            $t -and (-not $t.Equals($norm, [System.StringComparison]::OrdinalIgnoreCase))
        })
        if ($kept.Count -gt 0) {
            Set-Content -LiteralPath $reg -Value $kept -Encoding UTF8
        } else {
            Remove-Item -LiteralPath $reg -Force -ErrorAction SilentlyContinue
        }
    } catch {}
}

function Get-InstalledKARMAProxyRelPath([string]$RunnerDir) {
    if (-not $RunnerDir -or (-not (Test-Path -LiteralPath $RunnerDir -PathType Container))) { return "" }
    foreach ($pfRel in @("mods\karmaStuff\install_proxy.txt", "karmaStuff\install_proxy.txt")) {
        $pf = Join-Path $RunnerDir $pfRel
        if (Test-Path -LiteralPath $pf -PathType Leaf) {
            try {
                $raw = (Get-Content -LiteralPath $pf -Raw -ErrorAction Stop).Trim()
                if ($raw -ieq "version.dll") {
                    $vp = Join-Path $RunnerDir "version.dll"
                    if ((-not (Test-Path -LiteralPath $vp -PathType Leaf)) -or (Test-FileLockedExclusively $vp) -or (Test-IsKARMAProxyDll $vp)) {
                        return "version.dll"
                    }
                } elseif ($raw -ieq "mods\KARMADX12.dll" -or $raw -ieq "mods\karma.dll") {
                    return $raw
                } elseif ($raw -ieq "dxgi.dll") {
                    return "dxgi.dll"
                }
            } catch {}
        }
    }
    foreach ($mmRel in @("mods\karmaStuff\.karma_mods_installed", "karmaStuff\.karma_mods_installed")) {
        $mm = Join-Path $RunnerDir $mmRel
        if (Test-Path -LiteralPath $mm -PathType Leaf) {
            try {
                $mval = (Get-Content -LiteralPath $mm -Raw -ErrorAction Stop).Trim()
                if ($mval -like "mods\*") { return $mval }
            } catch {}
            return "mods\KARMADX12.dll"
        }
    }
    foreach ($mRel in @("mods\KARMADX12.dll", "mods\karma.dll")) {
        $mp = Join-Path $RunnerDir $mRel
        if ((Test-Path -LiteralPath $mp -PathType Leaf) -and (Test-IsKARMAProxyDll $mp)) { return $mRel }
    }
    $verDll = Join-Path $RunnerDir "version.dll"
    if ((Test-Path -LiteralPath $verDll -PathType Leaf) -and (Test-IsKARMAProxyDll $verDll)) { return "version.dll" }
    $dxgiDll = Join-Path $RunnerDir "dxgi.dll"
    if ((Test-Path -LiteralPath $dxgiDll -PathType Leaf) -and (Test-IsKARMAProxyDll $dxgiDll)) { return "dxgi.dll" }
    return ""
}

function Write-KARMAProxyRelPathFile([string]$StuffDir, [string]$ProxyRelPath) {
    if (-not $StuffDir -or (-not $ProxyRelPath)) { return }
    try {
        if (-not (Test-Path -LiteralPath $StuffDir -PathType Container)) {
            New-Item -ItemType Directory -Path $StuffDir -Force | Out-Null
        }
        Set-Content -LiteralPath (Join-Path $StuffDir "install_proxy.txt") -Value $ProxyRelPath -Encoding ASCII
    } catch {}
}

function Backup-KARMAUserData([string]$TargetDir, [string]$StuffDir) {
    if (-not $TargetDir -or (-not $StuffDir) -or (-not (Test-Path -LiteralPath $StuffDir -PathType Container))) {
        return [PSCustomObject]@{ Ok = $true; BackupDir = ""; ItemCount = 0 }
    }
    $userDirs  = @("Vehicles", "Outfits", "Loadouts", "Spooner", "Maps")
    $userFiles = @("karmaConfig.ini", "Favourites.ini", "MenuFavourites.tsv", "teleports.json", "saved_outfits.json", "keybinds.ini", "startup_preset.ini")
    $bundledScriptNames = @("README.txt", "demo_stunt_boost.ms")

    $toCopyDirs = New-Object System.Collections.Generic.List[string]
    foreach ($dName in $userDirs) {
        $srcD = Join-Path $StuffDir $dName
        if (Test-Path -LiteralPath $srcD -PathType Container) {
            $realFiles = @(Get-ChildItem -LiteralPath $srcD -Recurse -File -Force -ErrorAction SilentlyContinue | Where-Object {
                ($_.Name -notlike '.karma_*') -and ($_.Name -notlike '*.log')
            })
            if ($realFiles.Count -gt 0) { $toCopyDirs.Add($dName) }
        }
    }
    $userScriptFiles = @()
    $scriptsDir = Join-Path $StuffDir "scripts"
    if (Test-Path -LiteralPath $scriptsDir -PathType Container) {
        $userScriptFiles = @(Get-ChildItem -LiteralPath $scriptsDir -Recurse -File -Force -ErrorAction SilentlyContinue | Where-Object {
            ($_.Name -notlike '.karma_*') -and ($_.Name -notlike '*.log') -and ($bundledScriptNames -notcontains $_.Name)
        })
    }
    $userHeaderFiles = @()
    $headersDir = Join-Path $StuffDir "Headers"
    if (Test-Path -LiteralPath $headersDir -PathType Container) {
        $userHeaderFiles = @(Get-ChildItem -LiteralPath $headersDir -Recurse -File -Force -ErrorAction SilentlyContinue | Where-Object {
            ($_.Name -notlike '.karma_*') -and ($_.Name -notlike '*.log') -and ($_.Name -ine 'README.txt')
        })
    }
    $toCopyFiles = New-Object System.Collections.Generic.List[string]
    foreach ($fName in $userFiles) {
        $srcF = Join-Path $StuffDir $fName
        if (Test-Path -LiteralPath $srcF -PathType Leaf) { $toCopyFiles.Add($fName) }
    }

    if ($toCopyDirs.Count -eq 0 -and $toCopyFiles.Count -eq 0 -and $userScriptFiles.Count -eq 0 -and $userHeaderFiles.Count -eq 0) {
        return [PSCustomObject]@{ Ok = $true; BackupDir = ""; ItemCount = 0 }
    }

    $stamp = (Get-Date).ToString("yyyyMMdd-HHmmss")
    $backupDir = Join-Path $TargetDir ("KARMA-Backup-$stamp")
    $suffix = 0
    while (Test-Path -LiteralPath $backupDir) {
        $suffix++
        $backupDir = Join-Path $TargetDir ("KARMA-Backup-${stamp}_$suffix")
    }

    $copiedCount = 0
    try {
        New-Item -ItemType Directory -Path $backupDir -Force -ErrorAction Stop | Out-Null
        foreach ($dName in $toCopyDirs) {
            $srcRoot = (Resolve-Path -LiteralPath (Join-Path $StuffDir $dName)).Path.TrimEnd('\', '/')
            foreach ($f in @(Get-ChildItem -LiteralPath $srcRoot -Recurse -File -Force -ErrorAction Stop | Where-Object {
                ($_.Name -notlike '.karma_*') -and ($_.Name -notlike '*.log')
            })) {
                $rel = $f.FullName.Substring($srcRoot.Length).TrimStart('\', '/')
                $dstFile = Join-Path (Join-Path $backupDir $dName) $rel
                $dstPar = Split-Path -Parent $dstFile
                if ($dstPar -and (-not (Test-Path -LiteralPath $dstPar -PathType Container))) {
                    New-Item -ItemType Directory -Path $dstPar -Force -ErrorAction Stop | Out-Null
                }
                Copy-Item -LiteralPath $f.FullName -Destination $dstFile -Force -ErrorAction Stop
                $copiedCount++
            }
        }
        if ($userScriptFiles.Count -gt 0) {
            $scrRoot = (Resolve-Path -LiteralPath $scriptsDir).Path.TrimEnd('\', '/')
            foreach ($sf in $userScriptFiles) {
                $rel = $sf.FullName.Substring($scrRoot.Length).TrimStart('\', '/')
                $dstFile = Join-Path (Join-Path $backupDir "scripts") $rel
                $dstPar = Split-Path -Parent $dstFile
                if ($dstPar -and (-not (Test-Path -LiteralPath $dstPar -PathType Container))) {
                    New-Item -ItemType Directory -Path $dstPar -Force -ErrorAction Stop | Out-Null
                }
                Copy-Item -LiteralPath $sf.FullName -Destination $dstFile -Force -ErrorAction Stop
                $copiedCount++
            }
        }
        if ($userHeaderFiles.Count -gt 0) {
            $hdrRoot = (Resolve-Path -LiteralPath $headersDir).Path.TrimEnd('\', '/')
            foreach ($hf in $userHeaderFiles) {
                $rel = $hf.FullName.Substring($hdrRoot.Length).TrimStart('\', '/')
                $dstFile = Join-Path (Join-Path $backupDir "Headers") $rel
                $dstPar = Split-Path -Parent $dstFile
                if ($dstPar -and (-not (Test-Path -LiteralPath $dstPar -PathType Container))) {
                    New-Item -ItemType Directory -Path $dstPar -Force -ErrorAction Stop | Out-Null
                }
                Copy-Item -LiteralPath $hf.FullName -Destination $dstFile -Force -ErrorAction Stop
                $copiedCount++
            }
        }
        foreach ($fName in $toCopyFiles) {
            Copy-Item -LiteralPath (Join-Path $StuffDir $fName) -Destination (Join-Path $backupDir $fName) -Force -ErrorAction Stop
            $copiedCount++
        }
        Write-Host "[Backup] Backed up $copiedCount user data file(s) to: $backupDir" -ForegroundColor Cyan
        return [PSCustomObject]@{ Ok = $true; BackupDir = $backupDir; ItemCount = $copiedCount }
    } catch {
        Write-Host "[Backup] WARNING: Could not finish backing up user data ($($_.Exception.Message)) -- keeping karmaStuff intact so your saves are not lost!" -ForegroundColor Red
        return [PSCustomObject]@{ Ok = $false; BackupDir = $backupDir; ItemCount = $copiedCount }
    }
}

function Write-UninstallKARMACmd([string]$DstPath) {
    if (-not $DstPath) { return }
    $cmdBody = @'
@echo off
title KARMA DX12 - Uninstaller
echo Removing KARMA DX12 (proxy DLL, karmaStuff, Update-KARMA.cmd, Uninstall-KARMA.cmd)...
set "KARMA_UNINST_DIR=%~dp0"
powershell -NoProfile -Command "$d=$env:KARMA_UNINST_DIR;if($d.Length -gt 3){$d=$d.TrimEnd('\','/')};function IsM([string]$p){try{$fi=Get-Item -LiteralPath $p -ErrorAction Stop;if($fi.Length -lt 16 -or $fi.Length -gt 32MB){return $false};try{$vi=$fi.VersionInfo;if($vi -and (($vi.ProductName -match '(?i)KARMA\s*DX12') -or ($vi.InternalName -ieq 'karma_dx12_proxy') -or ($vi.FileDescription -match '(?i)KARMA\s*DX12'))){return $true}}catch{};$fs=[IO.File]::Open($p,'Open','Read',[IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete);try{$b=New-Object byte[] $fs.Length;$n=$fs.Read($b,0,$b.Length)}finally{$fs.Dispose()};$a=[Text.Encoding]::ASCII.GetString($b,0,$n);if($a.IndexOf('KARMADX12ProxyMarker') -ge 0 -or $a.IndexOf('karma_proxy.log') -ge 0 -or $a.IndexOf('karma_dx12_proxy') -ge 0){return $true};$el=($n -band -2);if($el -ge 22){$u=[Text.Encoding]::Unicode.GetString($b,0,$el);if($u.IndexOf('KARMA DX12') -ge 0 -or $u.IndexOf('karma_dx12_proxy') -ge 0){return $true}}}catch{};return $false};$cands=New-Object System.Collections.Generic.List[string];foreach($r in @('dxgi.dll','version.dll','dxgi_chain.dll','dinput8.dll','winmm.dll','dxgi-original.dll','mods\KARMADX12.dll','mods\karma.dll','plugins\dxgi.dll','plugins\KARMADX12.dll')){$p=Join-Path $d $r;if(Test-Path -LiteralPath $p -PathType Leaf){$cands.Add($p)}};foreach($sub in @('mods','plugins')){$md=Join-Path $d $sub;if(Test-Path -LiteralPath $md -PathType Container){foreach($mf in @(Get-ChildItem -LiteralPath $md -File -ErrorAction SilentlyContinue|Where-Object{$_.Extension -ieq '.dll' -or $_.Extension -ieq '.asi'})){if(-not $cands.Contains($mf.FullName)){$cands.Add($mf.FullName)}}}};foreach($p in $cands){if(IsM $p){try{Remove-Item -LiteralPath $p -Force;Write-Host ('Removed KARMA '+$p.Substring($d.Length).TrimStart('\','/'))}catch{Write-Host ('Could not remove '+$p+': '+$_.Exception.Message)}}elseif($p -match '(?i)\\(dxgi|version)\.dll$'){Write-Host ('Skipped '+[IO.Path]::GetFileName($p)+' - non-KARMA file left untouched.')}}"
if exist "%~dp0dxgi.dll.old.*" del /f /q "%~dp0dxgi.dll.old.*" >nul 2>&1
if exist "%~dp0version.dll.old.*" del /f /q "%~dp0version.dll.old.*" >nul 2>&1
if exist "%~dp0dinput8.dll.old.*" del /f /q "%~dp0dinput8.dll.old.*" >nul 2>&1
if exist "%~dp0winmm.dll.old.*" del /f /q "%~dp0winmm.dll.old.*" >nul 2>&1
if exist "%~dp0mods\KARMADX12.dll.old.*" del /f /q "%~dp0mods\KARMADX12.dll.old.*" >nul 2>&1
if exist "%~dp0mods\karma.dll.old.*" del /f /q "%~dp0mods\karma.dll.old.*" >nul 2>&1
if exist "%~dp0Update-KARMA.cmd" del /f /q "%~dp0Update-KARMA.cmd"
if exist "%~dp0karmaStuff\.karma_renamed_optiscaler_from_dxgi" (
    if exist "%~dp0OptiScaler.dll" if not exist "%~dp0dxgi.dll" (
        ren "%~dp0OptiScaler.dll" "dxgi.dll"
        echo Restored OptiScaler from OptiScaler.dll back to dxgi.dll.
    )
)
if exist "%~dp0karmaStuff\.karma_chained_from_thirdparty_dxgi" (
    if exist "%~dp0dxgi_chain.dll" if not exist "%~dp0dxgi.dll" (
        ren "%~dp0dxgi_chain.dll" "dxgi.dll"
        echo Restored previous third-party dxgi.dll from dxgi_chain.dll.
    )
)
if exist "%~dp0dxgi.dll.bak" if not exist "%~dp0dxgi.dll" (
    ren "%~dp0dxgi.dll.bak" "dxgi.dll"
    echo Restored previous dxgi.dll from backup.
)
if exist "%~dp0dxgi.dll.karma_backup" if not exist "%~dp0dxgi.dll" (
    ren "%~dp0dxgi.dll.karma_backup" "dxgi.dll"
    echo Restored previous dxgi.dll from .karma_backup.
)
if exist "%~dp0version.dll.karma_backup" if not exist "%~dp0version.dll" (
    ren "%~dp0version.dll.karma_backup" "version.dll"
    echo Restored previous version.dll from .karma_backup.
)
if exist "%~dp0karmaStuff\.karma_chained_from_ultrawide" (
    if exist "%~dp0dxgi_chain.dll" if not exist "%~dp0ultrawide\dxgi.dll" (
        if not exist "%~dp0ultrawide" mkdir "%~dp0ultrawide"
        move /y "%~dp0dxgi_chain.dll" "%~dp0ultrawide\dxgi.dll" >nul
        echo Restored ultrawide\dxgi.dll from dxgi_chain.dll.
    )
)
if exist "%~dp0ultrawide\dxgi.dll.disabled" if not exist "%~dp0ultrawide\dxgi.dll" (
    ren "%~dp0ultrawide\dxgi.dll.disabled" "dxgi.dll"
    echo Restored ultrawide\dxgi.dll from disabled state.
)
if exist "%~dp0karmaStuff\.karma_patched_menu_ps1" (
    for /f "usebackq delims=" %%P in ("%~dp0karmaStuff\.karma_patched_menu_ps1") do (
        if exist "%%~fP.karma.bak" (
            move /y "%%~fP.karma.bak" "%%~fP" >nul
            echo Restored original %%~nxP from backup.
        )
    )
)
for %%B in ("%~dp0*.ps1.karma.bak") do (
    if exist "%%~fB" (
        for %%M in ("%%~dpnB") do (
            move /y "%%~fB" "%%~dpnM" >nul
            echo Restored original %%~nM from backup.
        )
    )
)
if exist "%~dp0karmaStuff" (
    set "KARMA_UNINST_DIR=%~dp0"
    powershell -NoProfile -Command "$ErrorActionPreference='Stop';try{$d=$env:KARMA_UNINST_DIR;if($d.Length -gt 3){$d=$d.TrimEnd('\','/')};$s=Join-Path $d 'karmaStuff';$dirs=@('Vehicles','Outfits','Loadouts','Spooner','Maps');$files=@('karmaConfig.ini','Favourites.ini','MenuFavourites.tsv','teleports.json','saved_outfits.json','keybinds.ini','startup_preset.ini');$skipScr=@('README.txt','demo_stunt_boost.ms');$cDirs=@($dirs|Where-Object{$p=Join-Path $s $_;(Test-Path -LiteralPath $p -PathType Container)-and(@(Get-ChildItem -LiteralPath $p -Recurse -File -Force -ErrorAction SilentlyContinue|Where-Object{$_.Name -notlike '.karma_*' -and $_.Name -notlike '*.log'}).Count -gt 0)});$scrDir=Join-Path $s 'scripts';$cScr=if(Test-Path -LiteralPath $scrDir -PathType Container){@(Get-ChildItem -LiteralPath $scrDir -Recurse -File -Force -ErrorAction SilentlyContinue|Where-Object{$_.Name -notlike '.karma_*' -and $_.Name -notlike '*.log' -and $skipScr -notcontains $_.Name})}else{@()};$hdrDir=Join-Path $s 'Headers';$cHdr=if(Test-Path -LiteralPath $hdrDir -PathType Container){@(Get-ChildItem -LiteralPath $hdrDir -Recurse -File -Force -ErrorAction SilentlyContinue|Where-Object{$_.Name -notlike '.karma_*' -and $_.Name -notlike '*.log' -and $_.Name -ine 'README.txt'})}else{@()};$cFiles=@($files|Where-Object{Test-Path -LiteralPath (Join-Path $s $_) -PathType Leaf});if($cDirs.Count -eq 0 -and $cScr.Count -eq 0 -and $cHdr.Count -eq 0 -and $cFiles.Count -eq 0){exit 0};$ts=(Get-Date).ToString('yyyyMMdd-HHmmss');$bk=Join-Path $d ('KARMA-Backup-'+$ts);$n=0;while(Test-Path -LiteralPath $bk){$n++;$bk=Join-Path $d ('KARMA-Backup-'+$ts+'_'+$n)};New-Item -ItemType Directory -Path $bk -Force|Out-Null;$cnt=0;foreach($dn in $cDirs){$sr=(Resolve-Path -LiteralPath (Join-Path $s $dn)).Path.TrimEnd('\','/');foreach($f in @(Get-ChildItem -LiteralPath $sr -Recurse -File -Force|Where-Object{$_.Name -notlike '.karma_*' -and $_.Name -notlike '*.log'})){$rel=$f.FullName.Substring($sr.Length).TrimStart('\','/');$df=Join-Path (Join-Path $bk $dn) $rel;$dp=Split-Path -Parent $df;if($dp -and -not(Test-Path -LiteralPath $dp -PathType Container)){New-Item -ItemType Directory -Path $dp -Force|Out-Null};Copy-Item -LiteralPath $f.FullName -Destination $df -Force;$cnt++}};if($cScr.Count -gt 0){$sr=(Resolve-Path -LiteralPath $scrDir).Path.TrimEnd('\','/');foreach($f in $cScr){$rel=$f.FullName.Substring($sr.Length).TrimStart('\','/');$df=Join-Path (Join-Path $bk 'scripts') $rel;$dp=Split-Path -Parent $df;if($dp -and -not(Test-Path -LiteralPath $dp -PathType Container)){New-Item -ItemType Directory -Path $dp -Force|Out-Null};Copy-Item -LiteralPath $f.FullName -Destination $df -Force;$cnt++}};if($cHdr.Count -gt 0){$sr=(Resolve-Path -LiteralPath $hdrDir).Path.TrimEnd('\','/');foreach($f in $cHdr){$rel=$f.FullName.Substring($sr.Length).TrimStart('\','/');$df=Join-Path (Join-Path $bk 'Headers') $rel;$dp=Split-Path -Parent $df;if($dp -and -not(Test-Path -LiteralPath $dp -PathType Container)){New-Item -ItemType Directory -Path $dp -Force|Out-Null};Copy-Item -LiteralPath $f.FullName -Destination $df -Force;$cnt++}};foreach($fn in $cFiles){Copy-Item -LiteralPath (Join-Path $s $fn) -Destination (Join-Path $bk $fn) -Force;$cnt++};Write-Host ('[Backup] Saved '+$cnt+' user file(s) to: '+$bk);exit 0}catch{Write-Host ('[Backup] WARNING: Backup failed - keeping karmaStuff intact: '+$_.Exception.Message);exit 1}"
    if not errorlevel 1 (
        rmdir /s /q "%~dp0karmaStuff"
    ) else (
        echo Skipped removing karmaStuff because user-data backup failed.
    )
)
if exist "%~dp0mods\karmaStuff" (
    set "KARMA_UNINST_DIR=%~dp0"
    powershell -NoProfile -Command "$ErrorActionPreference='Stop';try{$d=$env:KARMA_UNINST_DIR;if($d.Length -gt 3){$d=$d.TrimEnd('\','/')};$s=Join-Path $d 'mods\karmaStuff';$dirs=@('Vehicles','Outfits','Loadouts','Spooner','Maps');$files=@('karmaConfig.ini','Favourites.ini','MenuFavourites.tsv','teleports.json','saved_outfits.json','keybinds.ini','startup_preset.ini');$skipScr=@('README.txt','demo_stunt_boost.ms');$cDirs=@($dirs|Where-Object{$p=Join-Path $s $_;(Test-Path -LiteralPath $p -PathType Container)-and(@(Get-ChildItem -LiteralPath $p -Recurse -File -Force -ErrorAction SilentlyContinue|Where-Object{$_.Name -notlike '.karma_*' -and $_.Name -notlike '*.log'}).Count -gt 0)});$scrDir=Join-Path $s 'scripts';$cScr=if(Test-Path -LiteralPath $scrDir -PathType Container){@(Get-ChildItem -LiteralPath $scrDir -Recurse -File -Force -ErrorAction SilentlyContinue|Where-Object{$_.Name -notlike '.karma_*' -and $_.Name -notlike '*.log' -and $skipScr -notcontains $_.Name})}else{@()};$hdrDir=Join-Path $s 'Headers';$cHdr=if(Test-Path -LiteralPath $hdrDir -PathType Container){@(Get-ChildItem -LiteralPath $hdrDir -Recurse -File -Force -ErrorAction SilentlyContinue|Where-Object{$_.Name -notlike '.karma_*' -and $_.Name -notlike '*.log' -and $_.Name -ine 'README.txt'})}else{@()};$cFiles=@($files|Where-Object{Test-Path -LiteralPath (Join-Path $s $_) -PathType Leaf});if($cDirs.Count -eq 0 -and $cScr.Count -eq 0 -and $cHdr.Count -eq 0 -and $cFiles.Count -eq 0){exit 0};$ts=(Get-Date).ToString('yyyyMMdd-HHmmss');$bk=Join-Path $d ('KARMA-Backup-'+$ts);$n=0;while(Test-Path -LiteralPath $bk){$n++;$bk=Join-Path $d ('KARMA-Backup-'+$ts+'_'+$n)};New-Item -ItemType Directory -Path $bk -Force|Out-Null;$cnt=0;foreach($dn in $cDirs){$sr=(Resolve-Path -LiteralPath (Join-Path $s $dn)).Path.TrimEnd('\','/');foreach($f in @(Get-ChildItem -LiteralPath $sr -Recurse -File -Force|Where-Object{$_.Name -notlike '.karma_*' -and $_.Name -notlike '*.log'})){$rel=$f.FullName.Substring($sr.Length).TrimStart('\','/');$df=Join-Path (Join-Path $bk $dn) $rel;$dp=Split-Path -Parent $df;if($dp -and -not(Test-Path -LiteralPath $dp -PathType Container)){New-Item -ItemType Directory -Path $dp -Force|Out-Null};Copy-Item -LiteralPath $f.FullName -Destination $df -Force;$cnt++}};if($cScr.Count -gt 0){$sr=(Resolve-Path -LiteralPath $scrDir).Path.TrimEnd('\','/');foreach($f in $cScr){$rel=$f.FullName.Substring($sr.Length).TrimStart('\','/');$df=Join-Path (Join-Path $bk 'scripts') $rel;$dp=Split-Path -Parent $df;if($dp -and -not(Test-Path -LiteralPath $dp -PathType Container)){New-Item -ItemType Directory -Path $dp -Force|Out-Null};Copy-Item -LiteralPath $f.FullName -Destination $df -Force;$cnt++}};if($cHdr.Count -gt 0){$sr=(Resolve-Path -LiteralPath $hdrDir).Path.TrimEnd('\','/');foreach($f in $cHdr){$rel=$f.FullName.Substring($sr.Length).TrimStart('\','/');$df=Join-Path (Join-Path $bk 'Headers') $rel;$dp=Split-Path -Parent $df;if($dp -and -not(Test-Path -LiteralPath $dp -PathType Container)){New-Item -ItemType Directory -Path $dp -Force|Out-Null};Copy-Item -LiteralPath $f.FullName -Destination $df -Force;$cnt++}};foreach($fn in $cFiles){Copy-Item -LiteralPath (Join-Path $s $fn) -Destination (Join-Path $bk $fn) -Force;$cnt++};Write-Host ('[Backup] Saved '+$cnt+' user file(s) to: '+$bk);exit 0}catch{Write-Host ('[Backup] WARNING: Backup failed - keeping mods\karmaStuff intact: '+$_.Exception.Message);exit 1}"
    if not errorlevel 1 (
        rmdir /s /q "%~dp0mods\karmaStuff"
    ) else (
        echo Skipped removing mods\karmaStuff because user-data backup failed.
    )
)
powershell -NoProfile -Command "$d=$env:KARMA_UNINST_DIR;if($d.Length -gt 3){$d=$d.TrimEnd('\','/')};function IsM([string]$p){try{$fi=Get-Item -LiteralPath $p -ErrorAction Stop;if($fi.Length -lt 16 -or $fi.Length -gt 32MB){return $false};try{$vi=$fi.VersionInfo;if($vi -and (($vi.ProductName -match '(?i)KARMA\s*DX12') -or ($vi.InternalName -ieq 'karma_dx12_proxy'))){return $true}}catch{};$fs=[IO.File]::Open($p,'Open','Read',[IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete);try{$b=New-Object byte[] $fs.Length;$n=$fs.Read($b,0,$b.Length)}finally{$fs.Dispose()};$a=[Text.Encoding]::ASCII.GetString($b,0,$n);if($a.IndexOf('KARMADX12ProxyMarker') -ge 0 -or $a.IndexOf('karma_proxy.log') -ge 0 -or $a.IndexOf('karma_dx12_proxy') -ge 0){return $true};$el=($n -band -2);if($el -ge 22){$u=[Text.Encoding]::Unicode.GetString($b,0,$el);if($u.IndexOf('KARMA DX12') -ge 0 -or $u.IndexOf('karma_dx12_proxy') -ge 0){return $true}}}catch{};return $false};$skipRx='^(\.|karmaStuff|cache|caches|shaders|logs|data|saves|screenshots|dlcpacks|common|assets|textures|node_modules|__pycache__|CrashDumps|D3DSCache|GPUCache|EBWebView|Temp|tmp|KARMA-Backup-.*)$';$dirs=New-Object System.Collections.Generic.List[string];$seen=New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase);$walk={param($root,$maxD);if(-not $root -or -not (Test-Path -LiteralPath $root -PathType Container)){return};$q=New-Object 'System.Collections.Generic.Queue[object]';$q.Enqueue([PSCustomObject]@{P=$root.TrimEnd('\','/');D=0});while($q.Count -gt 0){$it=$q.Dequeue();if($it.D -gt $maxD){continue};if(-not $seen.Add($it.P)){continue};if(-not $it.P.Equals($d,[StringComparison]::OrdinalIgnoreCase)){$dirs.Add($it.P)};if($it.D -ge $maxD){continue};foreach($c in @(Get-ChildItem -LiteralPath $it.P -Directory -ErrorAction SilentlyContinue|Select-Object -First 40)){if(($c.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0){continue};if($c.Name -match $skipRx){continue};$q.Enqueue([PSCustomObject]@{P=$c.FullName.TrimEnd('\','/');D=($it.D+1)})}}};& $walk $d 4;$par=Split-Path -Parent $d;if($par -and $par.Length -gt 3 -and ((Split-Path -Leaf $par) -notmatch '^(?i)(Local|Roaming|AppData|Users|Downloads|Desktop|Documents|Games|LAUNCHERS|Programs)$')){& $walk $par 4};$hits=New-Object System.Collections.Generic.List[string];foreach($sd in $dirs){foreach($r in @('dxgi.dll','version.dll','dxgi_chain.dll','dinput8.dll','winmm.dll','dxgi-original.dll','KARMADX12.dll','KARMADX12.asi','mods\KARMADX12.dll','mods\KARMADX12.asi','mods\karma.dll','plugins\dxgi.dll','plugins\KARMADX12.dll')){$fp=Join-Path $sd $r;if((Test-Path -LiteralPath $fp -PathType Leaf) -and (IsM $fp)){$hits.Add($fp)}};foreach($sub in @('mods','plugins')){$md=Join-Path $sd $sub;if(Test-Path -LiteralPath $md -PathType Container){foreach($mf in @(Get-ChildItem -LiteralPath $md -File -ErrorAction SilentlyContinue|Where-Object{$_.Extension -ieq '.dll' -or $_.Extension -ieq '.asi'})){if((-not $hits.Contains($mf.FullName)) -and (IsM $mf.FullName)){$hits.Add($mf.FullName)}}}}};if($hits.Count -gt 0){Write-Host ('[!] WARNING: Found '+$hits.Count+' other surviving KARMA DLL copy/copies in nearby runner folder(s):');foreach($h in $hits){Write-Host ('    -> '+$h)};Write-Host '    Delete those copies or run Uninstall-KARMA.cmd there too so KARMA stops loading!';Write-Host '    Note (mods\ / ASI loaders): renaming a .dll inside mods\ still loads it -- delete or move it out of mods\!'}"
netsh advfirewall firewall show rule name="KARMA DX12 Co-Op UDP" >nul 2>&1
if not errorlevel 1 (
    netsh advfirewall firewall delete rule name="KARMA DX12 Co-Op UDP" >nul 2>&1
    if not errorlevel 1 (
        echo Removed Windows Defender Firewall rule "KARMA DX12 Co-Op UDP".
    ) else (
        echo Note: Re-run Uninstall-KARMA.cmd as Administrator to remove optional firewall rule "KARMA DX12 Co-Op UDP".
    )
)
netsh advfirewall firewall show rule name="KARMA DX12 P2P Co-Op (UDP 7788/27016/27019)" >nul 2>&1
if not errorlevel 1 (
    netsh advfirewall firewall delete rule name="KARMA DX12 P2P Co-Op (UDP 7788/27016/27019)" >nul 2>&1
)
echo Done! KARMA DX12 removed cleanly (your game files and saves were not touched).
if not defined KARMA_NO_PAUSE pause
(goto) 2>nul & del /f /q "%~f0" >nul 2>&1
'@
    $normBody = ($cmdBody -replace "`r?`n", "`r`n")
    [System.IO.File]::WriteAllText($DstPath, ($normBody + "`r`n"), [System.Text.Encoding]::ASCII)
}

function Test-HasKARMAInstall([string]$Dir) {
    if (-not $Dir -or (-not (Test-Path -LiteralPath $Dir -PathType Container))) { return $false }
    try {
        $norm = (Resolve-Path -LiteralPath $Dir).Path
        # Never treat the Release ZIP extraction folder itself as an installed game folder!
        if ($norm.Equals($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) { return $false }
    } catch { return $false }
    foreach ($mRel in @("karmaStuff\.karma_dxgi_installed", "karmaStuff\.karma_version_installed", "karmaStuff\.karma_mods_installed", "mods\karmaStuff\.karma_mods_installed", "karmaStuff\version.txt", "karmaStuff\karma_proxy.log", "mods\karmaStuff\version.txt", "mods\karmaStuff\karma_proxy.log")) {
        if (Test-Path -LiteralPath (Join-Path $Dir $mRel) -PathType Leaf) { return $true }
    }
    if (@(Find-KARMAProxyDllsInDir $Dir).Count -gt 0) { return $true }
    return $false
}

function Find-InstalledKARMADirs {
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $visitedRoots = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $visitedRec = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $found = New-Object System.Collections.ArrayList
    $skipScanDirRx = '^(\.|KARMA-DX12|karma-dx12|karmaStuff|Windows|ProgramData|\$Recycle\.Bin|System Volume Information|Microsoft|Packages|Temp|Programs|Google|Mozilla|NVIDIA|AMD|Intel|Steam|EpicGamesLauncher|CrashDumps|D3DSCache|NuGet|pip|uv|cache|npm|Yarn|node_modules|probes|scratch|target|dist|Code|Discord|Spotify|Slack|Teams|OneDrive|Antigravity|Cursor|Claude|Windsurf|Python|Git|Common|Docker|Ollama|ElevatedDiagnostics|ConnectedDevicesPlatform|Comms|Publishers|SquirrelTemp|KARMADX12)'

    $tryAdd = {
        param([string]$CandDir)
        if (-not $CandDir -or (-not (Test-Path -LiteralPath $CandDir -PathType Container))) { return }
        try { $norm = (Resolve-Path -LiteralPath $CandDir).Path.TrimEnd('\', '/') } catch { return }
        if ($seen.Contains($norm)) { return }
        if (Test-HasKARMAInstall $norm) {
            [void]$seen.Add($norm)
            [void]$found.Add($norm)
        }
    }

    # Cycle-safe depth <= 4 recursive scan inside any launcher/runner root (catches engines\*, runners\*, bin\*, mods\*, etc.).
    $scanRoot = {
        param([string]$Root, [int]$MaxDepth = 4)
        if (-not $Root -or (-not (Test-Path -LiteralPath $Root -PathType Container))) { return }
        try { $rNorm = (Resolve-Path -LiteralPath $Root).Path.TrimEnd('\', '/') } catch { return }
        if (-not $visitedRoots.Add($rNorm)) { return }
        Find-KARMADirsRecursive $rNorm $MaxDepth $visitedRec $found $seen
    }

    $scanShallowContainer = {
        param([string]$Root, [int]$ChildDepth = 4)
        if (-not $Root -or (-not (Test-Path -LiteralPath $Root -PathType Container))) { return }
        & $tryAdd $Root
        $kids = @(Get-ChildItem -LiteralPath $Root -Directory -ErrorAction SilentlyContinue |
            Where-Object { (($_.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -eq 0) -and ($_.Name -notmatch $skipScanDirRx) } |
            Sort-Object LastWriteTime -Descending |
            Select-Object -First 30)
        foreach ($k in $kids) {
            & $scanRoot $k.FullName $ChildDepth
        }
    }

    # 1. Previously recorded installs from Install-KARMA.cmd (plus depth <= 4 inside their root & parent launcher root).
    $reg = Get-InstallRegistryPath
    if ($reg -and (Test-Path -LiteralPath $reg -PathType Leaf)) {
        foreach ($line in @(Get-Content -LiteralPath $reg -ErrorAction SilentlyContinue)) {
            $t = "$line".Trim()
            if ($t) {
                & $tryAdd $t
                & $scanRoot $t 4
            }
        }
    }

    # 2. Auto-detect installed engine/launcher folders under %LOCALAPPDATA% (including Programs\) and %APPDATA% (cycle-safe depth <= 4).
    $skipAppRx = '^(Microsoft|Packages|Temp|Programs|Google|Mozilla|NVIDIA|AMD|Intel|Steam|EpicGamesLauncher|CrashDumps|D3DSCache|NuGet|pip|uv|cache|npm|Yarn|Code|Discord|Spotify|Slack|Teams|OneDrive|Antigravity|Cursor|Claude|Windsurf|Python|Git|Common|Docker|Ollama|KARMADX12|ElevatedDiagnostics|ConnectedDevicesPlatform|Comms|Publishers|SquirrelTemp)'
    if ($env:LOCALAPPDATA -and (Test-Path -LiteralPath $env:LOCALAPPDATA -PathType Container)) {
        foreach ($appDir in @(Get-ChildItem -LiteralPath $env:LOCALAPPDATA -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 80)) {
            if (($appDir.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
            if ($appDir.Name -match $skipAppRx) { continue }
            & $scanRoot $appDir.FullName 4
        }
        $localProgs = Join-Path $env:LOCALAPPDATA "Programs"
        if (Test-Path -LiteralPath $localProgs -PathType Container) {
            foreach ($pDir in @(Get-ChildItem -LiteralPath $localProgs -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 35)) {
                if (($pDir.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
                if ($pDir.Name -match $skipAppRx) { continue }
                & $scanRoot $pDir.FullName 4
            }
        }
    }

    # 3. Scan %APPDATA% runner folders (depth <= 4) and inspect config.json / settings.json for companion engine install directories.
    if ($env:APPDATA -and (Test-Path -LiteralPath $env:APPDATA -PathType Container)) {
        foreach ($appDir in @(Get-ChildItem -LiteralPath $env:APPDATA -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 60)) {
            if (($appDir.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
            if ($appDir.Name -match $skipAppRx) { continue }
            & $scanRoot $appDir.FullName 4
            foreach ($cfgName in @("config.json", "settings.json")) {
                $cfgFile = Join-Path $appDir.FullName $cfgName
                if (Test-Path -LiteralPath $cfgFile -PathType Leaf) {
                    try {
                        $cj = Get-Content -LiteralPath $cfgFile -Raw -ErrorAction Stop | ConvertFrom-Json
                        foreach ($prop in @("installDir", "install_dir", "workspace", "engineDir", "engine_dir", "runnerDir", "runner_dir", "binDir", "bin_dir")) {
                            $pv = $cj.$prop
                            if ($pv -is [string] -and $pv.Trim() -and (Test-Path -LiteralPath $pv.Trim() -PathType Container)) {
                                & $scanRoot $pv.Trim() 4
                            }
                        }
                    } catch {}
                }
            }
        }
    }

    # 4. Sibling folders next to the unzipped Release package (catches manual installs in Downloads\, Games\, etc., depth <= 4 per sibling).
    $repoParent = Split-Path -Parent $RepoRoot
    if ($repoParent -and (Test-Path -LiteralPath $repoParent -PathType Container)) {
        & $scanShallowContainer $repoParent 4
    }

    # 5. Standard user folders (Downloads, Desktop, Documents) and common top-level game/launcher roots (depth <= 4 per folder).
    if ($env:USERPROFILE) {
        foreach ($uSub in @("Downloads", "Desktop", "Documents")) {
            $uDir = Join-Path $env:USERPROFILE $uSub
            if (Test-Path -LiteralPath $uDir -PathType Container) {
                & $scanShallowContainer $uDir 4
            }
        }
    }
    foreach ($topRoot in @("C:\Games", "D:\Games", "C:\LAUNCHERS", "D:\LAUNCHERS")) {
        if (Test-Path -LiteralPath $topRoot -PathType Container) {
            & $scanShallowContainer $topRoot 4
        }
    }

    # 6. Currently running non-system processes' directories (catches custom drive/folder runners open right now).
    try {
        $winDir = if ($env:WINDIR) { $env:WINDIR } else { "C:\Windows" }
        foreach ($p in @(Get-CimInstance Win32_Process -Property ExecutablePath -ErrorAction SilentlyContinue)) {
            $ep = $p.ExecutablePath
            if (-not $ep) { continue }
            if ($ep.StartsWith("$winDir\", [System.StringComparison]::OrdinalIgnoreCase)) { continue }
            if ($ep -match '^[A-Za-z]:\\(Program Files|Program Files \(x86\)|ProgramData)\\') { continue }
            $pDir = Split-Path -Parent $ep
            if ($pDir) {
                & $scanRoot $pDir 4
                $pPar = Split-Path -Parent $pDir
                if ($pPar -and $pPar.Length -gt 3 -and ((Split-Path -Leaf $pDir) -match '^(?i)(bin|bins|x64)$')) {
                    & $scanRoot $pPar 4
                }
            }
        }
    } catch {}

    return @($found)
}

function Uninstall-FromGameFolder([string]$Dir, [bool]$AllowPrompt = $false, [bool]$SkipSiblingScan = $false) {
    $Dir = $Dir.Trim().Trim('"')
    if (-not $Dir -or -not (Test-Path -LiteralPath $Dir -PathType Container)) {
        throw "Folder not found: '$Dir'"
    }
    $Dir = (Resolve-Path -LiteralPath $Dir).Path
    if ($Dir.Equals($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing to uninstall from the Release ZIP staging folder '$Dir'. Pick your game or engine .exe folder instead."
    }

    # If user picked a GUI launcher folder, check whether KARMA is actually installed in a deeper engine subfolder (depth <= 4).
    if (-not (Test-HasKARMAInstall $Dir)) {
        $deepHits = New-Object System.Collections.ArrayList
        $deepSeen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
        $deepVisited = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
        Find-KARMADirsRecursive $Dir 4 $deepVisited $deepHits $deepSeen $Dir
        if ($deepHits.Count -gt 0) {
            Write-Host "[Uninstall] Detected KARMA installation in nested subfolder: $($deepHits[0])" -ForegroundColor Yellow
            $Dir = $deepHits[0]
        } else {
            $companions = @(Find-CompanionDx12EngineDirs $Dir | Where-Object { Test-HasKARMAInstall $_.Dir })
            if ($companions.Count -gt 0) {
                Write-Host "[Uninstall] Detected KARMA installation in companion DX12 engine folder: $($companions[0].Dir)" -ForegroundColor Yellow
                $Dir = $companions[0].Dir
            }
        }
    }

    $dstDll  = Join-Path $Dir "dxgi.dll"
    $verDll  = Join-Path $Dir "version.dll"
    $bak     = "$dstDll.bak"
    $stuff   = Join-Path $Dir "karmaStuff"
    $marker  = Join-Path $stuff ".karma_dxgi_installed"
    $verMarker = Join-Path $stuff ".karma_version_installed"
    $modsMarker = Join-Path $stuff ".karma_mods_installed"
    $uninst  = Join-Path $Dir "Uninstall-KARMA.cmd"
    $updater = Join-Path $Dir "Update-KARMA.cmd"

    $removedAny = $false
    $removedDllSet = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($mDll in @(Find-KARMAProxyDllsInDir $Dir)) {
        try {
            Remove-Item -LiteralPath $mDll -Force
            Write-Host "[Uninstall] Removed $mDll" -ForegroundColor Green
            [void]$removedDllSet.Add($mDll)
            $removedAny = $true
        } catch {
            Write-Host "[Uninstall] WARNING: Could not remove $mDll ($($_.Exception.Message)) -- close the game/launcher and retry." -ForegroundColor Yellow
        }
    }
    if ((Test-Path -LiteralPath $dstDll -PathType Leaf) -and (-not $removedDllSet.Contains($dstDll))) {
        Write-Host "[Uninstall] Skipped $dstDll (does not look like KARMA DX12 proxy -- left untouched)" -ForegroundColor Yellow
    }
    if ((Test-Path -LiteralPath $verDll -PathType Leaf) -and (-not $removedDllSet.Contains($verDll)) -and (Test-Path -LiteralPath $verMarker -PathType Leaf)) {
        Write-Host "[Uninstall] Skipped $verDll (does not look like KARMA DX12 proxy -- left untouched)" -ForegroundColor Yellow
    }
    foreach ($swapPat in @("dxgi.dll.old*", "version.dll.old*", "dinput8.dll.old*", "winmm.dll.old*")) {
        foreach ($oldSwap in @(Get-ChildItem -LiteralPath $Dir -Filter $swapPat -File -Force -ErrorAction SilentlyContinue)) {
            try { Remove-Item -LiteralPath $oldSwap.FullName -Force -ErrorAction SilentlyContinue } catch {}
        }
    }
    $modsDirLocal = Join-Path $Dir "mods"
    if (Test-Path -LiteralPath $modsDirLocal -PathType Container) {
        foreach ($oldSwap in @(Get-ChildItem -LiteralPath $modsDirLocal -Filter "*.old*" -File -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^(?i)(KARMADX12|karma)\.dll\.old' })) {
            try { Remove-Item -LiteralPath $oldSwap.FullName -Force -ErrorAction SilentlyContinue } catch {}
        }
    }
    $chainMark  = Join-Path $stuff ".karma_chained_from_ultrawide"
    $thirdPartyChainMark = Join-Path $stuff ".karma_chained_from_thirdparty_dxgi"
    $optiRenamedMark = Join-Path $stuff ".karma_renamed_optiscaler_from_dxgi"
    $chainDll   = Join-Path $Dir "dxgi_chain.dll"
    $optiDll    = Join-Path $Dir "OptiScaler.dll"
    $uwDir      = Join-Path $Dir "ultrawide"
    $uwDll      = Join-Path $uwDir "dxgi.dll"
    $uwDisabled = "$uwDll.disabled"
    if ((Test-Path -LiteralPath $optiRenamedMark -PathType Leaf) -and (Test-Path -LiteralPath $optiDll -PathType Leaf) -and (-not (Test-Path -LiteralPath $dstDll -PathType Leaf))) {
        Move-Item -LiteralPath $optiDll -Destination $dstDll -Force
        Write-Host "[Uninstall] Restored OptiScaler from OptiScaler.dll back to dxgi.dll." -ForegroundColor Yellow
    }
    if ((Test-Path -LiteralPath $thirdPartyChainMark -PathType Leaf) -and (Test-Path -LiteralPath $chainDll -PathType Leaf) -and (-not (Test-Path -LiteralPath $dstDll -PathType Leaf))) {
        Move-Item -LiteralPath $chainDll -Destination $dstDll -Force
        Write-Host "[Uninstall] Restored previous third-party dxgi.dll from dxgi_chain.dll." -ForegroundColor Yellow
    }
    if (Test-Path -LiteralPath $bak -PathType Leaf) {
        if (-not (Test-Path -LiteralPath $dstDll -PathType Leaf)) {
            Move-Item -LiteralPath $bak -Destination $dstDll -Force
            Write-Host "[Uninstall] Restored previous third-party dxgi.dll from backup." -ForegroundColor Yellow
        }
    }
    $dxgiKARMABak = "$dstDll.karma_backup"
    if ((Test-Path -LiteralPath $dxgiKARMABak -PathType Leaf) -and (-not (Test-Path -LiteralPath $dstDll -PathType Leaf))) {
        Move-Item -LiteralPath $dxgiKARMABak -Destination $dstDll -Force
        Write-Host "[Uninstall] Restored previous third-party dxgi.dll from .karma_backup." -ForegroundColor Yellow
    }
    $verKARMABak = "$verDll.karma_backup"
    if ((Test-Path -LiteralPath $verKARMABak -PathType Leaf) -and (-not (Test-Path -LiteralPath $verDll -PathType Leaf))) {
        Move-Item -LiteralPath $verKARMABak -Destination $verDll -Force
        Write-Host "[Uninstall] Restored previous third-party version.dll from .karma_backup." -ForegroundColor Yellow
    }
    if ((Test-Path -LiteralPath $chainMark -PathType Leaf) -and (Test-Path -LiteralPath $chainDll -PathType Leaf) -and (-not (Test-Path -LiteralPath $uwDll -PathType Leaf))) {
        if (-not (Test-Path -LiteralPath $uwDir -PathType Container)) {
            New-Item -ItemType Directory -Path $uwDir -Force | Out-Null
        }
        Move-Item -LiteralPath $chainDll -Destination $uwDll -Force
        Write-Host "[Uninstall] Restored ultrawide\dxgi.dll from dxgi_chain.dll." -ForegroundColor Yellow
    } elseif ((Test-Path -LiteralPath $uwDisabled -PathType Leaf) -and (-not (Test-Path -LiteralPath $uwDll -PathType Leaf))) {
        Move-Item -LiteralPath $uwDisabled -Destination $uwDll -Force
        Write-Host "[Uninstall] Restored ultrawide\dxgi.dll from disabled state." -ForegroundColor Yellow
    }
    Restore-LauncherMenuPs1Dxgi $Dir $stuff
    foreach ($stuffCand in @($stuff, (Join-Path $Dir "mods\karmaStuff"))) {
        if (Test-Path -LiteralPath $stuffCand -PathType Container) {
            $bkRes = Backup-KARMAUserData $Dir $stuffCand
            if ($bkRes.Ok) {
                Remove-Item -LiteralPath $stuffCand -Recurse -Force
                Write-Host "[Uninstall] Removed $stuffCand" -ForegroundColor Green
                $removedAny = $true
            } else {
                Write-Host "[Uninstall] Skipped removing $stuffCand because user-data backup did not complete." -ForegroundColor Yellow
            }
        }
    }
    if (Test-Path -LiteralPath $updater -PathType Leaf) {
        Remove-Item -LiteralPath $updater -Force
        Write-Host "[Uninstall] Removed $updater" -ForegroundColor Green
        $removedAny = $true
    }
    if (Test-Path -LiteralPath $uninst -PathType Leaf) {
        Remove-Item -LiteralPath $uninst -Force
        Write-Host "[Uninstall] Removed $uninst" -ForegroundColor Green
        $removedAny = $true
    }
    Unregister-InstalledKARMADir $Dir
    if (Test-CoopFirewallRuleExists -IncludeLegacy) {
        if (Test-IsAdministrator) {
            $null = Invoke-CoopFirewallRule -Remove -NoElevate
        } elseif ($AllowPrompt) {
            $rmFw = (Read-Host "  Remove Windows Defender Firewall rule '$COOP_FW_RULE_NAME' (prompts UAC)? [y/N]").Trim()
            if ($rmFw -ieq "Y" -or $rmFw -ieq "YES") {
                $null = Invoke-CoopFirewallRule -Remove
            } else {
                Write-Host "  [Firewall] Left firewall rule untouched (run scripts\install.ps1 -RemoveCoopFirewall as Admin anytime)." -ForegroundColor DarkGray
            }
        } else {
            $null = Invoke-CoopFirewallRule -Remove -NoElevate
        }
    }
    if ($removedAny) {
        Write-Host "[Uninstall] Cleanly removed KARMA DX12 from $Dir (game files and saves untouched)." -ForegroundColor Cyan
        if ((Test-Path -LiteralPath (Join-Path $Dir "mods") -PathType Container) -or ($removedDllSet | Where-Object { $_ -match '(?i)\\mods\\' })) {
            Write-Host "[Tip] Using a mods\ / ASI loader? Renaming a .dll inside 'mods\' still loads it -- always delete or move backup DLLs completely out of 'mods\' (or set KARMA_DX12=0 to disable temporarily)." -ForegroundColor Yellow
        }
    } else {
        Write-Host "[Uninstall] No KARMA DX12 files found in $Dir (checked dxgi.dll, version.dll, mods\KARMADX12.dll, mods\*.dll/.asi, plugins\*.dll/.asi)." -ForegroundColor Yellow
        Write-Host "[Tip] Using a mods\ / ASI loader? Renaming a DLL inside 'mods\' still loads it automatically -- delete or move it out of 'mods\' to stop KARMA from loading." -ForegroundColor Cyan
    }

    if (-not $SkipSiblingScan) {
        $surviving = @(Find-SurvivingKARMACopies $Dir)
        if ($surviving.Count -gt 0) {
            Write-Host ""
            Write-Host "  ==========================================================================" -ForegroundColor Yellow
            Write-Host "   [!] FOUND $($surviving.Count) OTHER SURVIVING KARMA DLL COPY / COPIES!" -ForegroundColor Yellow
            Write-Host "  ==========================================================================" -ForegroundColor Yellow
            Write-Host "   If KARMA still loads and recreates karmaStuff\ after uninstalling," -ForegroundColor Yellow
            Write-Host "   your runner is loading one of these other copies:" -ForegroundColor Yellow
            foreach ($sv in $surviving) {
                Write-Host "     -> $($sv.DllPath)" -ForegroundColor Cyan
            }
            Write-Host "   Note (mods\ / ASI loaders): renaming a .dll or .asi inside 'mods\' still loads it -- delete or move it completely out of 'mods\'!" -ForegroundColor Yellow
            Write-Host ""
            $survivingDirs = @($surviving | ForEach-Object { $_.Dir } | Select-Object -Unique)
            if ($AllowPrompt) {
                $rmOthers = ("$(Read-Host "  Remove ALL $($surviving.Count) surviving KARMA copy/copies above too? [Y/n]")").Trim()
                if (-not $rmOthers -or $rmOthers -ieq "Y" -or $rmOthers -ieq "YES") {
                    foreach ($sDir in $survivingDirs) {
                        Uninstall-FromGameFolder $sDir $false $true
                    }
                } else {
                    Write-Host "  [Uninstall] Left other KARMA copies untouched (re-run Uninstall-KARMA.cmd to remove them later)." -ForegroundColor DarkGray
                }
            } else {
                Write-Host "   To remove those copies too, run:" -ForegroundColor White
                foreach ($sDir in $survivingDirs) {
                    Write-Host "     powershell -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Uninstall -GameDir `"$sDir`"" -ForegroundColor Cyan
                }
            }
            Write-Host ""
        }
    }
}

function Invoke-InteractiveUninstall {
    Write-Host "  Scanning for installed KARMA DX12 folders (dxgi.dll, version.dll, mods\KARMADX12.dll)..." -ForegroundColor Cyan
    $detected = @(Find-InstalledKARMADirs)
    if ($detected.Count -gt 0) {
        Write-Host ""
        Write-Host "  Found KARMA DX12 installed in:" -ForegroundColor Green
        for ($i = 0; $i -lt $detected.Count; $i++) {
            $dPath = $detected[$i]
            $foundDlls = @(Find-KARMAProxyDllsInDir $dPath | ForEach-Object {
                if ($_.StartsWith("$dPath\", [System.StringComparison]::OrdinalIgnoreCase)) {
                    $_.Substring($dPath.Length + 1)
                } else {
                    Split-Path -Leaf $_
                }
            })
            $tag = if ($foundDlls.Count -gt 0) { " ($($foundDlls -join ', '))" } else { "" }
            Write-Host ("   [{0}] {1}{2}" -f ($i + 1), $dPath, $tag) -ForegroundColor White
        }
        Write-Host "   [A] Uninstall from ALL detected folders above" -ForegroundColor Yellow
        Write-Host "   [B] Browse / pick a different folder" -ForegroundColor Cyan
        Write-Host "   Note (mods\ / ASI loaders): renaming a DLL inside 'mods\' still loads it -- delete or move it out of 'mods\'!" -ForegroundColor DarkGray
        Write-Host ""
        $pick = (Read-Host "  Press Enter for [1], enter a number, [A]ll, or [B]rowse").Trim()
        if (-not $pick) {
            Uninstall-FromGameFolder $detected[0] $true
            return
        } elseif ($pick -ieq "A") {
            foreach ($d in $detected) { Uninstall-FromGameFolder $d $true }
            return
        } elseif ($pick -match '^\d+$') {
            $idx = [int]$pick - 1
            if ($idx -ge 0 -and $idx -lt $detected.Count) {
                Uninstall-FromGameFolder $detected[$idx] $true
                return
            }
        }
    } else {
        Write-Host "  No auto-detected installations found; please pick your game/engine folder." -ForegroundColor Yellow
    }
    $picked = Pick-FolderDialog "Pick the folder to uninstall KARMA DX12 from"
    if (-not $picked) { $picked = Read-Host "Paste the game/runner folder path" }
    Uninstall-FromGameFolder $picked $true
}

function Find-AutoDetectedDx12Targets {
    $visited = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    $results = New-Object System.Collections.ArrayList
    $skipExeRx = '^(karma-preview|unins|setup|vc_redist|dxsetup|crashpad|updater|elevat|helper|chrome|msedge|firefox|brave|opera|discord|code|antigravity|obs64|steamwebhelper|explorer|dwm|taskmgr|powershell|pwsh|cmd|wt|conhost|nvidia|nvcontainer|radeon|amdsoftware|radeonsoftware|electron|spotify|teams|slack|zoom|notion|onedrive|searchhost|shellexperiencehost|startmenuexperiencehost|widgets|webview|msedgewebview2|gamebar|runtimebroker|svchost|lsass|csrss|services|blender|gimp|vlc)'
    $skipDirRx = '^(\.|KARMA-DX12|karma-dx12|karmaStuff|Windows|ProgramData|\$Recycle\.Bin|System Volume Information|Microsoft|Packages|Temp|Programs|Google|Mozilla|NVIDIA|AMD|Intel|Steam|EpicGamesLauncher|CrashDumps|D3DSCache|NuGet|pip|uv|cache|npm|Yarn|node_modules|probes|scratch|target|dist|Discord|Antigravity|OneDrive|ElevatedDiagnostics|ConnectedDevicesPlatform|Comms|Publishers|SquirrelTemp|KARMADX12)'

    $tryCandidate = {
        param([string]$CandDir, [bool]$IsUpgradeHint = $false)
        if (-not $CandDir -or (-not (Test-Path -LiteralPath $CandDir -PathType Container))) { return }
        try { $norm = (Resolve-Path -LiteralPath $CandDir).Path } catch { return }
        if ($norm.Equals($RepoRoot, [System.StringComparison]::OrdinalIgnoreCase)) { return }
        if ($norm.StartsWith("$RepoRoot\", [System.StringComparison]::OrdinalIgnoreCase)) { return }
        if ((-not $IsUpgradeHint) -and ($norm -match '^[A-Za-z]:\\(Windows|ProgramData|\$Recycle\.Bin|System Volume Information)(\\|$)')) { return }
        if (-not $visited.Add("$norm|$IsUpgradeHint")) { return }
        if ($seen.Contains($norm)) { return }
        if ((-not $IsUpgradeHint) -and (Test-IsDesktopLauncherRoot $norm $true 1).IsLauncherRoot) { return }
        $candExes = @(Get-ChildItem -LiteralPath $norm -Filter "*.exe" -File -ErrorAction SilentlyContinue |
            Where-Object { ($_.Name -notmatch $skipExeRx) -and ($_.Name -notmatch '(?i)(launcher|launcher-setup|setup|installer[^\\]*)\.exe$') } |
            Sort-Object LastWriteTime -Descending |
            Select-Object -First 6)
        $dxExes = @($candExes | Where-Object { Test-ExeImportsDx12 $_.FullName })
        if ($dxExes.Count -eq 0 -and $candExes.Count -gt 0) {
            if ((Test-Path -LiteralPath (Join-Path $norm "D3D12\D3D12Core.dll") -PathType Leaf) -or
                (Test-Path -LiteralPath (Join-Path $norm "D3D12Core.dll") -PathType Leaf)) {
                $dxExes = $candExes
            }
        }
        if ($dxExes.Count -gt 0) {
            [void]$seen.Add($norm)
            $installed = $IsUpgradeHint -or (Test-HasKARMAInstall $norm)
            $shown = @($dxExes | Select-Object -First 3 | ForEach-Object { $_.Name })
            if ($dxExes.Count -gt 3) { $shown += "+$($dxExes.Count - 3) more" }
            [void]$results.Add([PSCustomObject]@{
                Dir       = $norm
                Exes      = $shown
                Installed = $installed
            })
        }
    }

    $scanShallowRoot = {
        param([string]$Root, [int]$MaxDepth = 1)
        if (-not $Root -or (-not (Test-Path -LiteralPath $Root -PathType Container))) { return }
        & $tryCandidate $Root $false
        foreach ($sub in @("bins", "bins\x64", "bin", "bin\x64", "engine", "Binaries\Win64")) {
            & $tryCandidate (Join-Path $Root $sub) $false
        }
        foreach ($vcName in @("engines", "bins")) {
            $rootVc = Join-Path $Root $vcName
            if (Test-Path -LiteralPath $rootVc -PathType Container) {
                foreach ($bSub in @(Get-ChildItem -LiteralPath $rootVc -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 6)) {
                    & $tryCandidate $bSub.FullName $false
                    & $tryCandidate (Join-Path $bSub.FullName "bin") $false
                    & $tryCandidate (Join-Path $bSub.FullName "bins") $false
                }
            }
        }
        $kids = @(Get-ChildItem -LiteralPath $Root -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -notmatch $skipDirRx } |
            Sort-Object LastWriteTime -Descending |
            Select-Object -First 25)
        foreach ($k in $kids) {
            & $tryCandidate $k.FullName $false
            foreach ($sub in @("bins", "bins\x64", "bin", "bin\x64", "engine", "Binaries\Win64")) {
                & $tryCandidate (Join-Path $k.FullName $sub) $false
            }
            foreach ($vcName in @("engines", "bins")) {
                $kVc = Join-Path $k.FullName $vcName
                if (Test-Path -LiteralPath $kVc -PathType Container) {
                    foreach ($bSub in @(Get-ChildItem -LiteralPath $kVc -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 6)) {
                        & $tryCandidate $bSub.FullName $false
                        & $tryCandidate (Join-Path $bSub.FullName "bin") $false
                        & $tryCandidate (Join-Path $bSub.FullName "bins") $false
                    }
                }
            }
            if ($MaxDepth -ge 2) {
                $grandKids = @(Get-ChildItem -LiteralPath $k.FullName -Directory -ErrorAction SilentlyContinue |
                    Where-Object { $_.Name -notmatch $skipDirRx -and $_.Name -notmatch '^(bins|bin|engine|Binaries|x64|update|data|dlcpacks|common|assets|textures|shaders|logs|cache|saves|sources)$' } |
                    Sort-Object LastWriteTime -Descending |
                    Select-Object -First 10)
                foreach ($gk in $grandKids) {
                    & $tryCandidate $gk.FullName $false
                    foreach ($sub in @("bins", "bins\x64", "bin", "bin\x64", "engine")) {
                        & $tryCandidate (Join-Path $gk.FullName $sub) $false
                    }
                }
            }
        }
    }

    # 1. Previously installed KARMA DX12 folders first (instant 1-key upgrade!).
    foreach ($prev in @(Find-InstalledKARMADirs)) {
        & $tryCandidate $prev $true
    }

    # 2. Currently running non-system DX12 processes (instant match if runner is already open!).
    try {
        $winDir = if ($env:WINDIR) { $env:WINDIR } else { "C:\Windows" }
        $procs = @(Get-CimInstance Win32_Process -Property ExecutablePath -ErrorAction SilentlyContinue)
        foreach ($p in $procs) {
            $ep = $p.ExecutablePath
            if (-not $ep) { continue }
            if ($ep.StartsWith("$winDir\", [System.StringComparison]::OrdinalIgnoreCase)) { continue }
            if ($ep -match '^[A-Za-z]:\\(Program Files|Program Files \(x86\)|ProgramData)\\') { continue }
            if ($ep -match '\\AppData\\(Local|Roaming)\\(Programs|Microsoft|Google|Mozilla|Discord|NVIDIA|AMD|Intel|Antigravity|Spotify|Slack|Teams|OneDrive|Packages)\\') { continue }
            $exeLeaf = [System.IO.Path]::GetFileName($ep)
            if (($exeLeaf -match $skipExeRx) -or ($exeLeaf -match '(?i)(launcher|launcher-setup|setup|installer[^\\]*)\.exe$')) { continue }
            $procDir = Split-Path -Parent $ep
            if ($procDir -and (-not $seen.Contains($procDir)) -and (Test-ExeImportsDx12 $ep)) {
                & $tryCandidate $procDir $false
            }
        }
    } catch {}

    # 3. Sibling folders next to the unzipped Release package (many users unzip inside Downloads\ or Games\).
    $repoParent = Split-Path -Parent $RepoRoot
    if ($repoParent -and (Test-Path -LiteralPath $repoParent -PathType Container)) {
        & $scanShallowRoot $repoParent 1
    }

    # 4. Standard user Downloads, Desktop, and Documents folders (1-2 levels deep + \bin).
    if ($env:USERPROFILE) {
        foreach ($uSub in @("Downloads", "Desktop", "Documents")) {
            $uDir = Join-Path $env:USERPROFILE $uSub
            if (Test-Path -LiteralPath $uDir -PathType Container) {
                & $scanShallowRoot $uDir 2
            }
        }
    }

    # 5. Common top-level game / launcher folders (1-2 levels deep + \bin).
    foreach ($topRoot in @("C:\Games", "D:\Games", "C:\LAUNCHERS", "D:\LAUNCHERS")) {
        if (Test-Path -LiteralPath $topRoot -PathType Container) {
            & $scanShallowRoot $topRoot 2
        }
    }

    # 6. Companion runner folders under %LOCALAPPDATA% (including Programs\) and %APPDATA% (depth-bounded, fast PE/Agility scan).
    $skipProgramsRx = '^(Microsoft|Python|Git|Common|Ollama|Cursor|Claude|Windsurf|Antigravity|Docker|Nodejs|WindowsApps|Opera|BraveSoftware|Google|Mozilla|Discord|Spotify|Slack|Teams|OneDrive|VS\s*Code)'
    $scanAppDataAppDir = {
        param([string]$AppRoot)
        if (-not $AppRoot -or (-not (Test-Path -LiteralPath $AppRoot -PathType Container))) { return }
        foreach ($sub in @("", "bins", "bins\x64", "bin", "bin\x64", "engine", "Binaries\Win64", "app", "runtime", "runner", "current", "latest", "release", "resources")) {
            $d = if ($sub) { Join-Path $AppRoot $sub } else { $AppRoot }
            & $tryCandidate $d $false
        }
        foreach ($verContainer in @("bins", "builds", "versions", "runtime", "releases", "runners", "engines", "apps", "resources", "data")) {
            $vcDir = Join-Path $AppRoot $verContainer
            if (Test-Path -LiteralPath $vcDir -PathType Container) {
                foreach ($verSub in @(Get-ChildItem -LiteralPath $vcDir -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 6)) {
                    & $tryCandidate $verSub.FullName $false
                    & $tryCandidate (Join-Path $verSub.FullName "bins") $false
                    & $tryCandidate (Join-Path $verSub.FullName "bin") $false
                }
            }
        }
        foreach ($sqDir in @(Get-ChildItem -LiteralPath $AppRoot -Filter "app-*" -Directory -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 3)) {
            & $tryCandidate $sqDir.FullName $false
            & $tryCandidate (Join-Path $sqDir.FullName "bins") $false
            & $tryCandidate (Join-Path $sqDir.FullName "bin") $false
        }
        foreach ($cfgName in @("config.json", "settings.json")) {
            $cfgFile = Join-Path $AppRoot $cfgName
            if (Test-Path -LiteralPath $cfgFile -PathType Leaf) {
                try {
                    $cj = Get-Content -LiteralPath $cfgFile -Raw -ErrorAction Stop | ConvertFrom-Json
                    foreach ($prop in @("installDir", "install_dir", "workspace", "engineDir", "engine_dir", "runnerDir", "runner_dir", "binDir", "bin_dir")) {
                        $pv = $cj.$prop
                        if ($pv -is [string] -and $pv.Trim() -and (Test-Path -LiteralPath $pv.Trim() -PathType Container)) {
                            & $tryCandidate $pv.Trim() $false
                            & $tryCandidate (Join-Path $pv.Trim() "bins") $false
                            & $tryCandidate (Join-Path $pv.Trim() "bin") $false
                        }
                    }
                } catch {}
            }
        }
    }

    if ($env:LOCALAPPDATA -and (Test-Path -LiteralPath $env:LOCALAPPDATA -PathType Container)) {
        foreach ($appDir in @(Get-ChildItem -LiteralPath $env:LOCALAPPDATA -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -notmatch $skipDirRx } |
            Sort-Object LastWriteTime -Descending |
            Select-Object -First 80)) {
            & $scanAppDataAppDir $appDir.FullName
        }
        $localProgs = Join-Path $env:LOCALAPPDATA "Programs"
        if (Test-Path -LiteralPath $localProgs -PathType Container) {
            foreach ($pDir in @(Get-ChildItem -LiteralPath $localProgs -Directory -ErrorAction SilentlyContinue |
                Where-Object { $_.Name -notmatch $skipProgramsRx } |
                Sort-Object LastWriteTime -Descending |
                Select-Object -First 35)) {
                & $scanAppDataAppDir $pDir.FullName
            }
        }
    }

    if ($env:APPDATA -and (Test-Path -LiteralPath $env:APPDATA -PathType Container)) {
        foreach ($appDir in @(Get-ChildItem -LiteralPath $env:APPDATA -Directory -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -notmatch $skipDirRx -and $_.Name -notmatch '^(Code|Spotify|Slack|Teams|Zoom|Notion|Obsidian|roaming|npm-cache|Python|uv|pip)' } |
            Sort-Object LastWriteTime -Descending |
            Select-Object -First 60)) {
            & $scanAppDataAppDir $appDir.FullName
        }
    }

    return @($results | Select-Object -First 12)
}

function ConvertTo-SemVerTuple([string]$Tag) {
    if (-not $Tag) { return @(0, 0, 0) }
    $m = [regex]::Match($Tag.Trim(), '^[vV]?(\d+)(?:\.(\d+))?(?:\.(\d+))?')
    if (-not $m.Success) { return @(0, 0, 0) }
    $maj = [int]$m.Groups[1].Value
    $min = if ($m.Groups[2].Success) { [int]$m.Groups[2].Value } else { 0 }
    $pat = if ($m.Groups[3].Success) { [int]$m.Groups[3].Value } else { 0 }
    return @($maj, $min, $pat)
}

function Compare-SemVer([string]$VerA, [string]$VerB) {
    $a = ConvertTo-SemVerTuple $VerA
    $b = ConvertTo-SemVerTuple $VerB
    for ($i = 0; $i -lt 3; $i++) {
        if ($a[$i] -gt $b[$i]) { return 1 }
        if ($a[$i] -lt $b[$i]) { return -1 }
    }
    return 0
}

function Get-LocalKARMAVersion([string]$TargetDir = "") {
    $candidates = New-Object System.Collections.Generic.List[string]
    if ($TargetDir) {
        $candidates.Add((Join-Path $TargetDir "mods\karmaStuff\version.txt"))
        $candidates.Add((Join-Path $TargetDir "karmaStuff\version.txt"))
    }
    if ($RepoRoot) { $candidates.Add((Join-Path $RepoRoot "karmaStuff\version.txt")) }
    foreach ($vf in $candidates) {
        if ($vf -and (Test-Path -LiteralPath $vf -PathType Leaf)) {
            try {
                $raw = (Get-Content -LiteralPath $vf -Raw -ErrorAction Stop).Trim()
                if ($raw -match '^[vV]?\d+\.\d+(?:\.\d+)?$') {
                    if ($raw.StartsWith("v") -or $raw.StartsWith("V")) { return "v" + $raw.Substring(1) }
                    return "v$raw"
                }
            } catch {}
        }
    }
    return $SCRIPT_VERSION
}

function Write-KARMAVersionFile([string]$StuffDir, [string]$VersionTag) {
    if (-not $StuffDir -or (-not $VersionTag)) { return }
    try {
        if (-not (Test-Path -LiteralPath $StuffDir -PathType Container)) {
            New-Item -ItemType Directory -Path $StuffDir -Force | Out-Null
        }
        $normTag = $VersionTag.Trim()
        if ($normTag -and (-not $normTag.StartsWith("v")) -and (-not $normTag.StartsWith("V"))) {
            $normTag = "v$normTag"
        }
        Set-Content -LiteralPath (Join-Path $StuffDir "version.txt") -Value $normTag -Encoding ASCII
    } catch {}
}

function Get-InstalledKARMAMode([string]$RunnerDir = "") {
    if ($RunnerDir) {
        foreach ($mfRel in @("mods\karmaStuff\install_mode.txt", "karmaStuff\install_mode.txt")) {
            $mf = Join-Path $RunnerDir $mfRel
            if (Test-Path -LiteralPath $mf -PathType Leaf) {
                try {
                    $raw = (Get-Content -LiteralPath $mf -Raw -ErrorAction Stop).Trim().ToLowerInvariant()
                    if ($raw -in @("trainer", "online", "both")) { return $raw }
                } catch {}
            }
        }
    }
    return ""
}

function Resolve-KARMAInstallMode([string]$RequestedMode = "", [string]$RunnerDir = "") {
    if ($RequestedMode) {
        $norm = $RequestedMode.Trim().ToLowerInvariant()
        if ($norm -in @("trainer", "online", "both")) { return $norm }
    }
    $existing = Get-InstalledKARMAMode $RunnerDir
    if ($existing) { return $existing }
    return "both"
}

function Get-KARMAInstallModeLabel([string]$ModeKey) {
    switch ($ModeKey.Trim().ToLowerInvariant()) {
        "trainer" { return "KARMA DX12 Trainer (Solo Mod Menu)" }
        "online"  { return "KARMA Online Co-Op (1:1 Shared World, Zero Cheats)" }
        default   { return "Both (KARMA DX12 Trainer + KARMA Online Co-Op)" }
    }
}

function Write-KARMAInstallModeFile([string]$StuffDir, [string]$ModeKey) {
    if (-not $StuffDir) { return }
    $norm = Resolve-KARMAInstallMode $ModeKey
    try {
        if (-not (Test-Path -LiteralPath $StuffDir -PathType Container)) {
            New-Item -ItemType Directory -Path $StuffDir -Force | Out-Null
        }
        Set-Content -LiteralPath (Join-Path $StuffDir "install_mode.txt") -Value $norm -Encoding ASCII
    } catch {}
}

function Resolve-ModeProxyDll([string]$PkgRoot, [string]$ModeKey, [string]$FallbackDll = "", [string]$ProxyRelPath = "dxgi.dll") {
    $norm = Resolve-KARMAInstallMode $ModeKey
    $role = if ($ProxyRelPath -ieq "version.dll") {
        "version"
    } elseif ($ProxyRelPath -like "mods\*") {
        "asi"
    } else {
        "dxgi"
    }
    if ($PkgRoot) {
        if ($role -eq "version") {
            # Single-role version.dll build (ONLY version.dll exports -- zero dxgi exports).
            $modeVer = Join-Path $PkgRoot "bins\$norm\version.dll"
            if (Test-Path -LiteralPath $modeVer -PathType Leaf) {
                return $modeVer
            }
            $bothVer = Join-Path $PkgRoot "bins\both\version.dll"
            if (Test-Path -LiteralPath $bothVer -PathType Leaf) {
                if ($norm -ne "both") {
                    Write-Host "[Proxy] Using single-role bins\both\version.dll so Windows version.dll exports stay valid." -ForegroundColor Cyan
                }
                return $bothVer
            }
            # Backwards-compat fallback only for older dual-export archives that lack bins\*\version.dll.
            if ($norm -ne "both") {
                $legacyModeDll = Join-Path $PkgRoot "bins\$norm\dxgi.dll"
                if (Test-Path -LiteralPath $legacyModeDll -PathType Leaf) { return $legacyModeDll }
            }
            $rootDll = Join-Path $PkgRoot "dxgi.dll"
            if (Test-Path -LiteralPath $rootDll -PathType Leaf) { return $rootDll }
        } elseif ($role -eq "asi") {
            # Single-role ASI/mods DLL (proxy-asi: ZERO Windows system DLL exports).
            $modeAsi = Join-Path $PkgRoot "bins\$norm\KARMADX12.dll"
            if (Test-Path -LiteralPath $modeAsi -PathType Leaf) {
                return $modeAsi
            }
            if ($norm -eq "both") {
                $rootDll = Join-Path $PkgRoot "dxgi.dll"
                if (Test-Path -LiteralPath $rootDll -PathType Leaf) { return $rootDll }
                $bothDll = Join-Path $PkgRoot "bins\both\dxgi.dll"
                if (Test-Path -LiteralPath $bothDll -PathType Leaf) { return $bothDll }
            } else {
                $modeDxgi = Join-Path $PkgRoot "bins\$norm\dxgi.dll"
                if (Test-Path -LiteralPath $modeDxgi -PathType Leaf) { return $modeDxgi }
                $bothAsi = Join-Path $PkgRoot "bins\both\KARMADX12.dll"
                if (($norm -eq "trainer") -and (Test-Path -LiteralPath $bothAsi -PathType Leaf)) { return $bothAsi }
                $rootDll = Join-Path $PkgRoot "dxgi.dll"
                if (Test-Path -LiteralPath $rootDll -PathType Leaf) { return $rootDll }
            }
        } else {
            # Primary drop-in dxgi.dll (ONLY dxgi.dll exports):
            # - both mode prefers root dxgi.dll (avoids redundant duplicate bins\both\dxgi.dll), falling back to bins\both\dxgi.dll.
            # - trainer / online modes prefer bins\<mode>\dxgi.dll, falling back to root dxgi.dll.
            if ($norm -eq "both") {
                $rootDll = Join-Path $PkgRoot "dxgi.dll"
                if (Test-Path -LiteralPath $rootDll -PathType Leaf) { return $rootDll }
                $bothDll = Join-Path $PkgRoot "bins\both\dxgi.dll"
                if (Test-Path -LiteralPath $bothDll -PathType Leaf) { return $bothDll }
            } else {
                $modeDll = Join-Path $PkgRoot "bins\$norm\dxgi.dll"
                if (Test-Path -LiteralPath $modeDll -PathType Leaf) { return $modeDll }
                $rootDll = Join-Path $PkgRoot "dxgi.dll"
                if (Test-Path -LiteralPath $rootDll -PathType Leaf) { return $rootDll }
            }
        }
    }
    return $FallbackDll
}

function Get-ChaosPackSourceDll([string]$PkgRoot) {
    if (-not $PkgRoot) { return "" }
    foreach ($cand in @(
        (Join-Path $PkgRoot "addons\karma_chaos_pack.dll"),
        (Join-Path $PkgRoot "target\release\karma_chaos_pack.dll")
    )) {
        if (Test-Path -LiteralPath $cand -PathType Leaf) { return $cand }
    }
    return ""
}

function Sync-OptionalChaosPack([string]$PkgRoot, [string]$StuffDir, [bool]$InstallIfMissing = $false) {
    if (-not $PkgRoot -or (-not $StuffDir)) { return $false }
    $src = Get-ChaosPackSourceDll $PkgRoot
    if (-not $src) { return $false }
    $pluginsDir = Join-Path $StuffDir "plugins"
    $dst = Join-Path $pluginsDir "karma_chaos_pack.dll"
    $alreadyInstalled = Test-Path -LiteralPath $dst -PathType Leaf
    if (-not $InstallIfMissing -and (-not $alreadyInstalled)) { return $false }
    if (-not (Test-Path -LiteralPath $pluginsDir -PathType Container)) {
        New-Item -ItemType Directory -Path $pluginsDir -Force | Out-Null
    }
    if (-not (Copy-FileSafeHotSwap $src $dst $pluginsDir)) {
        return $false
    }
    try { Unblock-File -LiteralPath $dst -ErrorAction SilentlyContinue } catch {}
    Write-Host "[Addon] Installed optional Chaos & Fun Pack: $dst" -ForegroundColor Green
    return $true
}

function Write-UpdateKARMACmd([string]$DstPath) {
    if (-not $DstPath) { return }
    $cmdBody = @(
        '@echo off',
        'title KARMA DX12 - 1-Click Auto-Updater',
        '(',
        '    if exist "%~dp0scripts\install.ps1" (',
        '        powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install.ps1" -Update %*',
        '    ) else if exist "%~dp0mods\karmaStuff\install.ps1" (',
        '        powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0mods\karmaStuff\install.ps1" -Update -GameDir "%~dp0." %*',
        '    ) else if exist "%~dp0karmaStuff\install.ps1" (',
        '        powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0karmaStuff\install.ps1" -Update -GameDir "%~dp0." %*',
        '    ) else if exist "%~dp0install.ps1" (',
        '        powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" -Update %*',
        '    ) else (',
        '        echo.',
        '        echo [!] Could not locate scripts\install.ps1 or karmaStuff\install.ps1 next to Update-KARMA.cmd.',
        '        echo     Download the latest Release .zip from https://github.com/cxq9dev/KARMA/releases/latest',
        '        cmd /c exit 1',
        '    )',
        '    if errorlevel 1 (',
        '        echo.',
        '        echo Updater stopped with an error. Check the message above.',
        '        echo.',
        '        if not defined KARMA_NO_PAUSE pause',
        '        exit /b 1',
        '    ) else (',
        '        echo.',
        '        if not defined KARMA_NO_PAUSE pause',
        '        exit /b 0',
        '    )',
        ')'
    ) -join "`r`n"
    [System.IO.File]::WriteAllText($DstPath, ($cmdBody + "`r`n"), [System.Text.Encoding]::ASCII)
}

function Test-OfficialKARMAReleaseUrl([string]$Url) {
    if (-not $Url) { return $false }
    return ($Url -match '^https://github\.com/cxq9dev/KARMA/releases/download/[^/\s]+/KARMA-DX12-v\d+\.\d+\.\d+-Windows-x64\.zip$')
}

function Find-ExtractedKARMAPackageRoot([string]$ExtractDir) {
    if (-not $ExtractDir -or (-not (Test-Path -LiteralPath $ExtractDir -PathType Container))) { return "" }
    if (Test-Path -LiteralPath (Join-Path $ExtractDir "dxgi.dll") -PathType Leaf) {
        return $ExtractDir
    }
    foreach ($sub in @(Get-ChildItem -LiteralPath $ExtractDir -Directory -ErrorAction SilentlyContinue)) {
        if (Test-Path -LiteralPath (Join-Path $sub.FullName "dxgi.dll") -PathType Leaf) {
            return $sub.FullName
        }
    }
    return ""
}

function Test-ExtractedKARMAPackageIntegrity([string]$PkgRoot) {
    if (-not $PkgRoot -or (-not (Test-Path -LiteralPath $PkgRoot -PathType Container))) {
        return [PSCustomObject]@{ Ok = $false; DllSize = 0; Anchor = ""; Reason = "missing package folder" }
    }
    $dllPath = Join-Path $PkgRoot "dxgi.dll"
    if (-not (Test-Path -LiteralPath $dllPath -PathType Leaf)) {
        return [PSCustomObject]@{ Ok = $false; DllSize = 0; Anchor = ""; Reason = "missing dxgi.dll" }
    }
    $dllSize = (Get-Item -LiteralPath $dllPath).Length
    if ($dllSize -le 1048576) {
        return [PSCustomObject]@{ Ok = $false; DllSize = $dllSize; Anchor = ""; Reason = "truncated dxgi.dll ($dllSize bytes)" }
    }
    $anchor = ""
    foreach ($rel in @("karmaStuff\languages\en-US.json", "karmaStuff\karmaConfig.example.ini", "config\karmaConfig.example.ini", "karmaStuff\karmaConfig.ini")) {
        if (Test-Path -LiteralPath (Join-Path $PkgRoot $rel) -PathType Leaf) {
            $anchor = $rel
            break
        }
    }
    if (-not $anchor) {
        return [PSCustomObject]@{ Ok = $false; DllSize = $dllSize; Anchor = ""; Reason = "missing karmaStuff\languages\en-US.json and karmaConfig.example.ini" }
    }
    return [PSCustomObject]@{ Ok = $true; DllSize = $dllSize; Anchor = $anchor; Reason = "" }
}

function Sync-ExtractedPackageIntoDir([string]$PkgRoot, [string]$DestRoot, [string]$ReleaseTag) {
    # Updates an extracted Release installer folder while preserving 100% of user data inside karmaStuff\.
    foreach ($fName in @("dxgi.dll", "karma-preview.exe", "Install-KARMA.cmd", "Uninstall-KARMA.cmd", "Update-KARMA.cmd", "README.md", "README.txt", "CHANGELOG.md", "LICENSE")) {
        $srcF = Join-Path $PkgRoot $fName
        if (Test-Path -LiteralPath $srcF -PathType Leaf) {
            $dstF = Join-Path $DestRoot $fName
            if ($fName -match '^(?i).*\.(dll|exe)$') {
                if (-not (Copy-FileSafeHotSwap $srcF $dstF $DestRoot)) {
                    exit 1
                }
            } else {
                Copy-Item -LiteralPath $srcF -Destination $dstF -Force
            }
        }
    }
    foreach ($dName in @("bins", "addons", "relay", "docs", "scripts", "config", "examples")) {
        $srcD = Join-Path $PkgRoot $dName
        if (Test-Path -LiteralPath $srcD -PathType Container) {
            Copy-TreeLiteral $srcD (Join-Path $DestRoot $dName)
        }
    }
    $destStuff = Join-Path $DestRoot "karmaStuff"
    Stage-StuffDir $destStuff $PkgRoot -SkipSeedUserConfig
    Write-KARMAVersionFile $destStuff $ReleaseTag
    Unblock-KARMAFiles $DestRoot
    Write-Host "[Update] Updated extracted KARMA DX12 folder to ${ReleaseTag}: $DestRoot" -ForegroundColor Green
}

function Install-UpdateIntoRunnerDir([string]$PkgRoot, [string]$RunnerDir, [string]$ReleaseTag, [string]$RequestedMode = "") {
    $RunnerDir = $RunnerDir.Trim().Trim('"')
    if ($RunnerDir.Length -gt 3) { $RunnerDir = $RunnerDir.TrimEnd('\', '/') }
    if (-not $RunnerDir -or (-not (Test-Path -LiteralPath $RunnerDir -PathType Container))) {
        throw "Runner folder not found: '$RunnerDir'"
    }
    $RunnerDir = (Resolve-Path -LiteralPath $RunnerDir).Path
    $installedProxyRel = Get-InstalledKARMAProxyRelPath $RunnerDir
    $lrInfo = Test-IsDesktopLauncherRoot $RunnerDir
    if ($lrInfo.IsLauncherRoot) {
        if ($installedProxyRel -like "mods\*") {
            Write-Host "[Update] Preserving desktop-launcher mods\ coexistence layout ($installedProxyRel -- dxgi.dll will NOT be placed beside the launcher)." -ForegroundColor Cyan
        } else {
            $installedEngines = @($lrInfo.EngineCandidates | Where-Object { Test-HasKARMAInstall $_.Dir })
            if ($installedEngines.Count -gt 0) {
                Write-Host "[Update] Detected existing KARMA installation inside engine folder (leaving launcher root untouched): $($installedEngines[0].Dir)" -ForegroundColor Yellow
                $RunnerDir = $installedEngines[0].Dir
                $installedProxyRel = Get-InstalledKARMAProxyRelPath $RunnerDir
                $lrInfo = Test-IsDesktopLauncherRoot $RunnerDir
            } elseif ($lrInfo.HasModsDir -or (Test-Path -LiteralPath (Join-Path $RunnerDir "mods\karmaStuff") -PathType Container)) {
                Write-Host "[Update] Desktop launcher root detected -- updating safely into mods\KARMADX12.dll (never placing dxgi.dll beside the launcher)." -ForegroundColor Yellow
                $installedProxyRel = "mods\KARMADX12.dll"
                $rootDxgi = Join-Path $RunnerDir "dxgi.dll"
                if ((Test-Path -LiteralPath $rootDxgi -PathType Leaf) -and (Test-IsKARMAProxyDll $rootDxgi)) {
                    Remove-Item -LiteralPath $rootDxgi -Force -ErrorAction SilentlyContinue
                    Write-Host "[Update] Removed stray KARMA dxgi.dll from launcher root so launcher UI keeps working." -ForegroundColor Yellow
                }
            } elseif ($lrInfo.EngineCandidates.Count -gt 0) {
                Write-Host "[Update] Desktop launcher root detected -- redirecting update into engine folder: $($lrInfo.EngineCandidates[0].Dir)" -ForegroundColor Yellow
                $RunnerDir = $lrInfo.EngineCandidates[0].Dir
                $installedProxyRel = Get-InstalledKARMAProxyRelPath $RunnerDir
                $lrInfo = Test-IsDesktopLauncherRoot $RunnerDir
            } else {
                throw "Refusing to write dxgi.dll into desktop launcher root '$RunnerDir' during update (can break launcher UI). Point Update-KARMA to your engine folder (e.g. engines\...\bin\) or use mods\KARMADX12.dll."
            }
        }
    }
    if (-not $installedProxyRel) { $installedProxyRel = "dxgi.dll" }
    $effectiveMode = Resolve-KARMAInstallMode $RequestedMode $RunnerDir
    $srcDll = Resolve-ModeProxyDll $PkgRoot $effectiveMode (Join-Path $PkgRoot "dxgi.dll") $installedProxyRel
    $dstDll = Join-Path $RunnerDir $installedProxyRel
    $dstParent = Split-Path -Parent $dstDll
    $stuff  = Get-KARMAStuffDirForTarget $RunnerDir $installedProxyRel ([bool]$lrInfo.IsLauncherRoot)

    if (($installedProxyRel -ieq "version.dll") -and (Test-Path -LiteralPath $dstDll -PathType Leaf) -and (-not (Test-FileLockedExclusively $dstDll)) -and (-not (Test-IsKARMAProxyDll $dstDll))) {
        Write-Host ""
        Write-Host "  [!] Refusing to overwrite existing non-KARMA '$dstDll' during update!" -ForegroundColor Red
        Write-Host ""
        exit 1
    }
    if ($dstParent -and (-not (Test-Path -LiteralPath $dstParent -PathType Container))) {
        New-Item -ItemType Directory -Path $dstParent -Force | Out-Null
    }

    # Never disturb existing coexisting dxgi.dll / dxgi_chain.dll / dxgi.dll.bak / dxgi_orig.dll or user save/config directories!
    Copy-ProxyDllSafe $srcDll $dstDll $dstParent
    try { Unblock-File -LiteralPath $dstDll -ErrorAction SilentlyContinue } catch {}

    Stage-StuffDir $stuff $PkgRoot
    if ($installedProxyRel -ieq "version.dll") {
        Set-Content -LiteralPath (Join-Path $stuff ".karma_version_installed") -Value "karma-dx12-version-proxy" -Encoding ASCII
        Remove-Item -LiteralPath (Join-Path $stuff ".karma_dxgi_installed") -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath (Join-Path $stuff ".karma_mods_installed") -Force -ErrorAction SilentlyContinue
    } elseif ($installedProxyRel -like "mods\*") {
        Set-Content -LiteralPath (Join-Path $stuff ".karma_mods_installed") -Value $installedProxyRel -Encoding ASCII
        Remove-Item -LiteralPath (Join-Path $stuff ".karma_dxgi_installed") -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath (Join-Path $stuff ".karma_version_installed") -Force -ErrorAction SilentlyContinue
    } else {
        Set-Content -LiteralPath (Join-Path $stuff ".karma_dxgi_installed") -Value "karma-dx12-proxy" -Encoding ASCII
        Remove-Item -LiteralPath (Join-Path $stuff ".karma_version_installed") -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath (Join-Path $stuff ".karma_mods_installed") -Force -ErrorAction SilentlyContinue
    }
    Write-KARMAProxyRelPathFile $stuff $installedProxyRel
    Write-KARMAVersionFile $stuff $ReleaseTag
    Write-KARMAInstallModeFile $stuff $effectiveMode
    if ($effectiveMode -ne "online") {
        # Refresh optional Chaos & Fun Pack ONLY if the user previously opted into it (or explicitly passed -WithChaosPack).
        $null = Sync-OptionalChaosPack $PkgRoot $stuff ([bool]$WithChaosPack)
    }

    $pkgScript = Join-Path $PkgRoot "scripts\install.ps1"
    if (Test-Path -LiteralPath $pkgScript -PathType Leaf) {
        Copy-Item -LiteralPath $pkgScript -Destination (Join-Path $stuff "install.ps1") -Force
    }
    Write-UpdateKARMACmd (Join-Path $RunnerDir "Update-KARMA.cmd")
    Write-UninstallKARMACmd (Join-Path $RunnerDir "Uninstall-KARMA.cmd")
    Register-InstalledKARMADir $RunnerDir
    if ($installedProxyRel -ieq "dxgi.dll") {
        Repair-LegacyMisnamedOptiScaler $RunnerDir $stuff
        Protect-LauncherMenuPs1Dxgi $RunnerDir $stuff
    }
    $null = Ensure-CoopLanFirewallForInstall $effectiveMode $false
    Unblock-KARMAFiles $stuff

    Write-Host "[Update] Updated $RunnerDir ($installedProxyRel) to $ReleaseTag [Mode: $(Get-KARMAInstallModeLabel $effectiveMode)] (100% of user config, saves, outfits, loadouts, plugins, scripts & coexisting DLLs preserved!)." -ForegroundColor Green
}

function Invoke-KARMAUpdate([string]$TargetRunnerDir = "") {
    Write-Host ""
    Write-Host "  Checking GitHub for the latest KARMA DX12 release..." -ForegroundColor Cyan

    # Enforce TLS 1.2 for Windows PowerShell 5.1 & PowerShell 7+ compatibility.
    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    } catch {}

    $resolvedTarget = ""
    if ($TargetRunnerDir) {
        $tClean = $TargetRunnerDir.Trim().Trim('"')
        if ($tClean.Length -gt 3) { $tClean = $tClean.TrimEnd('\', '/') }
        if (Test-Path -LiteralPath $tClean -PathType Container) {
            $resolvedTarget = (Resolve-Path -LiteralPath $tClean).Path
        }
    }

    $isDevCheckout = (Test-Path -LiteralPath (Join-Path $RepoRoot "Cargo.toml") -PathType Leaf) -and
                     (Test-Path -LiteralPath (Join-Path $RepoRoot "proxy\Cargo.toml") -PathType Leaf)
    $hasSelfMarker = (Test-Path -LiteralPath (Join-Path $RepoRoot "karmaStuff\.karma_dxgi_installed") -PathType Leaf) -or (Test-HasKARMAInstall $RepoRoot)
    $isRunnerSelfMode = [bool]$resolvedTarget -or ((-not $isDevCheckout) -and (-not (Test-Path -LiteralPath (Join-Path $RepoRoot "Install-KARMA.cmd") -PathType Leaf)) -and $hasSelfMarker)
    if ($isRunnerSelfMode -and (-not $resolvedTarget)) {
        $resolvedTarget = $RepoRoot
    }

    $localVer = Get-LocalKARMAVersion $resolvedTarget
    $apiUrl = "https://api.github.com/repos/cxq9dev/KARMA/releases/latest"
    $headers = @{
        "User-Agent" = "KARMA-DX12-Updater"
        "Accept"     = "application/vnd.github+json"
    }

    try {
        $release = Invoke-RestMethod -Uri $apiUrl -Headers $headers -Method Get -TimeoutSec 20 -ErrorAction Stop
    } catch {
        throw "Could not reach GitHub Releases API ($apiUrl): $($_.Exception.Message). Check your internet connection or download manually from https://github.com/cxq9dev/KARMA/releases/latest."
    }

    $latestTag = "$($release.tag_name)".Trim()
    if (-not $latestTag) {
        throw "GitHub Releases API returned an empty release tag. Download manually from https://github.com/cxq9dev/KARMA/releases/latest."
    }

    Write-Host "  Current version : $localVer" -ForegroundColor White
    Write-Host "  Latest release  : $latestTag" -ForegroundColor Green
    if ($release.html_url) {
        Write-Host "  Release page    : $($release.html_url)" -ForegroundColor DarkGray
    }
    Write-Host ""

    $cmp = Compare-SemVer $latestTag $localVer
    if ($cmp -le 0 -and (-not $ForceUpdate)) {
        Write-Host "  You are already on the latest KARMA DX12 release ($localVer)!" -ForegroundColor Green
        $reAns = (Read-Host "  Re-download and repair/refresh $latestTag anyway? [y/N]").Trim()
        if ($reAns -ine "Y" -and $reAns -ine "YES") {
            Write-Host "  No changes made." -ForegroundColor Cyan
            return
        }
    }

    $asset = @($release.assets | Where-Object {
        $_.name -match '^KARMA-DX12-v\d+\.\d+\.\d+-Windows-x64\.zip$'
    } | Select-Object -First 1)
    if ($asset.Count -eq 0 -or (-not $asset[0].browser_download_url)) {
        throw "No official KARMA-DX12-v*-Windows-x64.zip asset found on release $latestTag."
    }
    $downloadUrl = "$($asset[0].browser_download_url)".Trim()
    $assetName   = "$($asset[0].name)".Trim()
    $assetSizeMb = if ($asset[0].size -gt 0) { [math]::Round($asset[0].size / 1MB, 1) } else { 0 }

    if (-not (Test-OfficialKARMAReleaseUrl $downloadUrl)) {
        throw "Refusing to download from non-official URL: '$downloadUrl'. Official releases are hosted strictly under https://github.com/cxq9dev/KARMA/releases/download/."
    }

    # Stage download strictly in a temporary folder (preferring same drive as target/repo, fallback %TEMP%).
    $baseForTmp = if ($resolvedTarget) { Split-Path -Parent $resolvedTarget } else { Split-Path -Parent $RepoRoot }
    $tmpRoot = ""
    if ($baseForTmp -and (Test-Path -LiteralPath $baseForTmp -PathType Container)) {
        $candTmp = Join-Path $baseForTmp ("KARMAUpdateStaging_$PID")
        try {
            New-Item -ItemType Directory -Path $candTmp -Force -ErrorAction Stop | Out-Null
            $tmpRoot = $candTmp
        } catch { $tmpRoot = "" }
    }
    if (-not $tmpRoot) {
        $tmpRoot = Join-Path $env:TEMP ("KARMADX12_Update_$PID")
        New-Item -ItemType Directory -Path $tmpRoot -Force | Out-Null
    }

    try {
        $zipFile = Join-Path $tmpRoot $assetName
        $extractDir = Join-Path $tmpRoot "extracted"
        $sizeLabel = if ($assetSizeMb -gt 0) { " (~$assetSizeMb MB)" } else { "" }
        Write-Host "  [Download] Fetching $assetName$sizeLabel from official GitHub Releases..." -ForegroundColor Cyan

        $wc = New-Object System.Net.WebClient
        try {
            $wc.Headers.Add("User-Agent", "KARMA-DX12-Updater")
            $wc.DownloadFile($downloadUrl, $zipFile)
        } finally {
            $wc.Dispose()
        }

        if (-not (Test-Path -LiteralPath $zipFile -PathType Leaf) -or ((Get-Item -LiteralPath $zipFile).Length -lt 65536)) {
            throw "Downloaded archive '$assetName' is missing or truncated. Please try again."
        }

        Write-Host "  [Extract] Extracting $assetName..." -ForegroundColor Cyan
        Add-Type -AssemblyName System.IO.Compression
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [System.IO.Compression.ZipFile]::ExtractToDirectory($zipFile, $extractDir)

        $pkgRoot = Find-ExtractedKARMAPackageRoot $extractDir
        if (-not $pkgRoot) {
            throw "Extracted archive does not contain 'dxgi.dll'! Windows Defender / your antivirus may have quarantined 'dxgi.dll' during extraction, or the download was truncated. Check Windows Security -> Protection history, or download manually from https://github.com/cxq9dev/KARMA/releases/latest."
        }
        $integrity = Test-ExtractedKARMAPackageIntegrity $pkgRoot
        if (-not $integrity.Ok) {
            throw "Integrity check failed on extracted update ('$assetName'): $($integrity.Reason). Antivirus may have quarantined dxgi.dll or the download was incomplete."
        }
        Write-Host "  [Verify] Integrity verified (dxgi.dll $([math]::Round($integrity.DllSize / 1MB, 2)) MB + $($integrity.Anchor) present)." -ForegroundColor Green

        if ($isRunnerSelfMode -and $resolvedTarget) {
            Install-UpdateIntoRunnerDir $pkgRoot $resolvedTarget $latestTag
            return
        }

        if (-not $isDevCheckout) {
            Sync-ExtractedPackageIntoDir $pkgRoot $RepoRoot $latestTag
        } else {
            Write-Host "  [Info] Running from a source checkout -- skipping self-overwrite of repo root." -ForegroundColor Yellow
        }

        # Offer seamless 1-click update of detected installed DX12 runner folder(s) in the same flow!
        Write-Host ""
        Write-Host "  Scanning for installed DirectX 12 runner folder(s) to update..." -ForegroundColor Cyan
        $installedDirs = @(Find-InstalledKARMADirs)
        $autoTargets = @(Find-AutoDetectedDx12Targets)
        $candList = New-Object System.Collections.ArrayList
        $seenDirs = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
        foreach ($d in $installedDirs) {
            if ($d -and $seenDirs.Add($d)) {
                [void]$candList.Add([PSCustomObject]@{ Dir = $d; Installed = $true; Label = "[Installed]" })
            }
        }
        foreach ($at in $autoTargets) {
            if ($at -and $at.Dir -and $seenDirs.Add($at.Dir)) {
                $lbl = if ($at.Installed) { "[Installed]" } else { "($($at.Exes -join ', '))" }
                [void]$candList.Add([PSCustomObject]@{ Dir = $at.Dir; Installed = $at.Installed; Label = $lbl })
            }
        }

        if ($candList.Count -gt 0) {
            Write-Host ""
            Write-Host "  Update KARMA DX12 ($latestTag) in your DirectX 12 runner folder(s) now?" -ForegroundColor Green
            for ($i = 0; $i -lt $candList.Count; $i++) {
                $c = $candList[$i]
                Write-Host ("   [{0}] {1}  {2}" -f ($i + 1), $c.Dir, $c.Label) -ForegroundColor White
            }
            if ($installedDirs.Count -gt 1) {
                Write-Host "   [A] Update ALL installed runner folders above" -ForegroundColor Green
            }
            Write-Host "   [B] Browse / pick a runner folder" -ForegroundColor Cyan
            Write-Host "   [S] Skip (only update this extracted folder)" -ForegroundColor DarkGray
            Write-Host ""
            $pick = (Read-Host "  Press Enter for [1], enter a number, [A]ll, [B]rowse, or [S]kip").Trim()
            if ($pick -ieq "S") {
                Write-Host "  Skipped updating runner folders. Run Install-KARMA.cmd -> [1] anytime." -ForegroundColor Cyan
            } elseif (($pick -ieq "A") -and ($installedDirs.Count -gt 0)) {
                foreach ($d in $installedDirs) {
                    Install-UpdateIntoRunnerDir $pkgRoot $d $latestTag
                }
            } elseif (-not $pick) {
                Install-UpdateIntoRunnerDir $pkgRoot $candList[0].Dir $latestTag
            } elseif (($pick -match '^\d+$') -and ([int]$pick -ge 1) -and ([int]$pick -le $candList.Count)) {
                Install-UpdateIntoRunnerDir $pkgRoot $candList[[int]$pick - 1].Dir $latestTag
            } elseif ($pick -ieq "B") {
                $bPicked = Pick-FolderDialog "Select your DirectX 12 runner folder to update to $latestTag"
                if (-not $bPicked) { $bPicked = (Read-Host "  Paste your DirectX 12 runner folder path").Trim() }
                if ($bPicked) { Install-UpdateIntoRunnerDir $pkgRoot $bPicked $latestTag }
            }
        } else {
            $bAns = (Read-Host "  Browse for a DirectX 12 runner folder to update to $latestTag now? [Y/n]").Trim()
            if (-not $bAns -or $bAns -imatch '^y') {
                $bPicked = Pick-FolderDialog "Select your DirectX 12 runner folder to update to $latestTag"
                if (-not $bPicked) { $bPicked = (Read-Host "  Paste your DirectX 12 runner folder path").Trim() }
                if ($bPicked) { Install-UpdateIntoRunnerDir $pkgRoot $bPicked $latestTag }
            }
        }
    } finally {
        if ($tmpRoot -and (Test-Path -LiteralPath $tmpRoot)) {
            Remove-Item -LiteralPath $tmpRoot -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

function Invoke-InteractiveInstall([string]$InstallMode = "both") {
    # Fail fast BEFORE scanning folders if running inside a .zip or if dxgi.dll is missing / quarantined!
    Assert-PrebuiltInstallReady
    Write-Host ""
    Write-Host "  Selected Mode: $(Get-KARMAInstallModeLabel $InstallMode)" -ForegroundColor Green
    Write-Host "  Select your LAUNCHER / RUNNER folder (NOT your raw game files folder)!" -ForegroundColor Yellow
    Write-Host "  Scanning for DirectX 12 launcher / runner .exe folders..." -ForegroundColor Cyan
    $targets = @(Find-AutoDetectedDx12Targets)
    $picked = ""
    if ($targets.Count -gt 0) {
        Write-Host ""
        Write-Host "  Auto-detected DirectX 12 launcher / runner folder(s):" -ForegroundColor Green
        for ($i = 0; $i -lt $targets.Count; $i++) {
            $t = $targets[$i]
            $curMode = Get-InstalledKARMAMode $t.Dir
            $badge = if ($t.Installed -and $curMode) { " [Existing Install: $curMode - Upgrade/Switch]" } elseif ($t.Installed) { " [Existing Install - Upgrade]" } else { "" }
            Write-Host ("   [{0}] {1}  ({2}){3}" -f ($i + 1), $t.Dir, ($t.Exes -join ", "), $badge) -ForegroundColor White
        }
        Write-Host "   [B] Browse / pick a different folder" -ForegroundColor Cyan
        Write-Host ""
        $ans = (Read-Host "  Press Enter for [1], enter a number, or [B]rowse").Trim()
        if (-not $ans) {
            $picked = $targets[0].Dir
        } elseif ($ans -match '^\d+$') {
            $idx = [int]$ans - 1
            if ($idx -ge 0 -and $idx -lt $targets.Count) {
                $picked = $targets[$idx].Dir
            }
        }
    }
    if (-not $picked) {
        Write-Host ""
        Write-Host "  Pick your LAUNCHER / RUNNER folder (NOT your raw game files folder!)" -ForegroundColor Cyan
        Write-Host "  (Tip: if your runner's .exe lives inside a '\bin\' or '\bins\' subfolder, pick that folder --" -ForegroundColor DarkGray
        Write-Host "        or pick the parent folder and the installer will auto-redirect into '\bin\' or '\bins\'!)" -ForegroundColor DarkGray
        $picked = Pick-FolderDialog "Select your LAUNCHER / RUNNER folder (NOT your raw game files folder!)"
        if (-not $picked) {
            $picked = Read-Host "  Paste your LAUNCHER / RUNNER folder path (NOT raw game files)"
        }
    }
    Install-IntoGameFolder $picked $true $InstallMode
}

Show-Banner

if ($AllowCoopFirewall) {
    $null = Invoke-CoopFirewallRule
    exit 0
}

if ($RemoveCoopFirewall) {
    $null = Invoke-CoopFirewallRule -Remove
    exit 0
}

if ($Update) {
    Invoke-KARMAUpdate $GameDir
    exit 0
}

if ($Uninstall) {
    if ($GameDir) {
        Uninstall-FromGameFolder $GameDir
        exit 0
    }
    Invoke-InteractiveUninstall
    exit 0
}

if ($Interactive -and (-not $GameDir) -and (-not $InstallDir) -and (-not $LaunchPreview)) {
    Write-Host "  Choose what to install into ANY DirectX 12 game or runner:" -ForegroundColor White
    Write-Host "   [1] KARMA DX12 Trainer   (Solo mod menu -- zero Co-Op UI or networking)" -ForegroundColor Green
    Write-Host "   [2] KARMA Online Co-Op   (Pure 1:1 Shared World Co-Op -- zero trainer cheats)" -ForegroundColor Cyan
    Write-Host "   [3] Both                  (KARMA DX12 Trainer + KARMA Online Co-Op)" -ForegroundColor Green
    Write-Host "  (Using OptiScaler / ReShade / another dxgi.dll mod? Installer offers 1-click version.dll!)" -ForegroundColor DarkGray
    Write-Host ""
    Write-Host "  Maintenance & Utilities:" -ForegroundColor White
    Write-Host "   [4] Uninstall             (Auto-detect or pick folder -- restores backups)" -ForegroundColor Yellow
    Write-Host "   [5] Allow Co-Op Firewall  (Open UDP 7788, 27016-27020 in Windows Firewall)" -ForegroundColor Magenta
    Write-Host "   [U] Check & Update        (1-Click Auto-Updater -- preserves mode & saves)" -ForegroundColor White
    Write-Host "   [P] Desktop UI Preview    (Preview menu on desktop ONLY -- NOT for gameplay)" -ForegroundColor DarkGray
    Write-Host ""
    $choice = Read-Host "  Enter 1, 2, 3, 4, 5, U, or P"
    switch ($choice.Trim().ToUpperInvariant()) {
        "1" {
            Invoke-InteractiveInstall "trainer"
            exit 0
        }
        "2" {
            Invoke-InteractiveInstall "online"
            exit 0
        }
        "3" {
            Invoke-InteractiveInstall "both"
            exit 0
        }
        "4" {
            Invoke-InteractiveUninstall
            exit 0
        }
        "5" {
            $null = Invoke-CoopFirewallRule
            exit 0
        }
        "U" {
            Invoke-KARMAUpdate
            exit 0
        }
        "P" {
            $LaunchPreview = $true
        }
        default {
            Write-Host "Cancelled." -ForegroundColor Yellow
            exit 0
        }
    }
}

if ($GameDir) {
    Install-IntoGameFolder $GameDir $false $Mode
    exit 0
}

# Default / Legacy preview staging mode
$TargetDir = if ($InstallDir) { [System.IO.Path]::GetFullPath($InstallDir) } else { [System.IO.Path]::GetFullPath("$RepoRoot\karmaStuff") }
Stage-StuffDir $TargetDir
$bins = Ensure-Built -RequirePreview:$LaunchPreview

if ($LaunchPreview -and (-not $bins.Exe -or (-not (Test-Path -LiteralPath $bins.Exe)))) {
    exit 0
}

Write-Host ""
Write-Host "  Ready!" -ForegroundColor Cyan
Write-Host "  Proxy DLL        : $($bins.Dll)" -ForegroundColor White
if ($bins.Exe) {
    Write-Host "  Preview launcher : $($bins.Exe)" -ForegroundColor White
}
Write-Host "  Config directory : $TargetDir" -ForegroundColor White
Write-Host ""

if ($LaunchPreview) {
    $env:KARMA_DX12_DIR = $TargetDir
    Start-Process -FilePath $bins.Exe
}
