param(
  [string]$TequilaDir = "",
  [string]$Tag = "tequila-latest",
  [string]$LocalDll = ""
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot

# 1) Localiser Tequila sans question interactive
if (-not $TequilaDir) {
  $def1 = Join-Path $env:USERPROFILE 'Downloads\tequila-win64'
  if (Test-Path -LiteralPath (Join-Path $def1 'tequila-launcher.exe')) {
    $TequilaDir = $def1
  } else {
    $found = Get-ChildItem -LiteralPath (Join-Path $env:USERPROFILE 'Downloads') -Directory -ErrorAction SilentlyContinue |
      Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'tequila-launcher.exe') } |
      Select-Object -First 1
    if ($found) { $TequilaDir = $found.FullName }
  }
}
if (-not $TequilaDir -or -not (Test-Path -LiteralPath (Join-Path $TequilaDir 'tequila-launcher.exe'))) {
  throw "Dossier Tequila introuvable. Passe -TequilaDir 'C:\chemin\vers\tequila-win64'."
}
$TequilaDir = (Resolve-Path -LiteralPath $TequilaDir).Path
Write-Host "Dossier Tequila detecte : $TequilaDir" -ForegroundColor Cyan

# Verifier que le jeu ne verrouille pas l'ancienne DLL
$jeux = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($TequilaDir, [System.StringComparison]::OrdinalIgnoreCase) -and $_.Name -match '(?i)^tequila.*\.exe$' })
$jeuxRuntime = @($jeux | Where-Object { $_.Name -ieq 'tequila.exe' -and $_.ParentProcessId -ne 0 })
# On regarde uniquement le chemin native (le vrai jeu) pour avertir proprement sans bloquer un simple lanceur
$nativeJeux = @(Get-CimInstance Win32_Process -Filter "Name='tequila.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.ExecutablePath -like "*\native\tequila.exe" })
if ($nativeJeux.Count -gt 0) {
  Write-Host "[!] Le jeu Tequila tourne encore ($($nativeJeux.Count) processus native\tequila.exe)." -ForegroundColor Yellow
}

$tmp = Join-Path $env:TEMP ('karma_simple_install_' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp -Force | Out-Null

try {
  $dllSrc = ""
  $expectedHash = ""

  if ($LocalDll -and (Test-Path -LiteralPath $LocalDll)) {
    $dllSrc = (Resolve-Path -LiteralPath $LocalDll).Path
    $expectedHash = (Get-FileHash -LiteralPath $dllSrc -Algorithm SHA256).Hash.ToLower()
    Write-Host "[Local] Utilisation de la DLL locale : $dllSrc" -ForegroundColor Green
  } else {
    $urlDll = "https://github.com/cxq9dev/KARMA/releases/download/$Tag/KARMADX12.dll"
    $urlSha = "https://github.com/cxq9dev/KARMA/releases/download/$Tag/KARMADX12.dll.sha256"
    Write-Host "Telechargement depuis GitHub : $urlDll" -ForegroundColor Green
    $localZipDll = Join-Path $tmp 'KARMADX12.dll'
    $localShaFile = Join-Path $tmp 'KARMADX12.dll.sha256'
    & curl.exe -sL -f -m 180 -H "User-Agent: KARMA-Tequila-Simple-Installer" -o $localZipDll $urlDll
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $localZipDll)) { throw "Echec du telechargement de KARMADX12.dll (code curl $LASTEXITCODE)." }
    & curl.exe -sL -f -m 60 -H "User-Agent: KARMA-Tequila-Simple-Installer" -o $localShaFile $urlSha
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $localShaFile)) { throw "Echec du telechargement du fichier SHA-256 (code curl $LASTEXITCODE)." }
    $shaTxt = [System.IO.File]::ReadAllText($localShaFile)
    $m = [regex]::Match($shaTxt, '\b[0-9a-fA-F]{64}\b')
    if (-not $m.Success) { throw "Fichier SHA-256 invalide." }
    $expectedHash = $m.Value.ToLower()
    $dllSrc = $localZipDll
  }

  $fi = Get-Item -LiteralPath $dllSrc
  if ($fi.Length -lt 1000000) { throw "DLL trop petite ($($fi.Length) octets) -> fichier invalide." }
  $fs = [System.IO.File]::OpenRead($dllSrc)
  $b0 = $fs.ReadByte(); $b1 = $fs.ReadByte()
  $fs.Close()
  if ($b0 -ne 0x4D -or $b1 -ne 0x5A) { throw "Le fichier telecharge n'est pas un binaire Windows (entete MZ absente)." }

  $realHash = (Get-FileHash -LiteralPath $dllSrc -Algorithm SHA256).Hash.ToLower()
  if ($realHash -ne $expectedHash.ToLower()) {
    throw "SHA-256 non conforme ($realHash != $expectedHash). Installation annulee."
  }
  Write-Host "SHA-256 verifie OK : $realHash" -ForegroundColor Green

  # 2) Installation dans mods\ sans toucher aux saves utilisateur
  $modsDir = Join-Path $TequilaDir 'mods'
  $stuffDir = Join-Path $modsDir 'karmaStuff'
  New-Item -ItemType Directory -Path $stuffDir -Force | Out-Null

  $dstDll = Join-Path $modsDir 'KARMADX12.dll'
  if (Test-Path -LiteralPath $dstDll) {
    $bakDll = $dstDll + ('.bak_' + (Get-Date -Format 'yyyyMMdd_HHmmss'))
    try { Copy-Item -LiteralPath $dstDll -Destination $bakDll -Force } catch {}
  }
  try {
    Copy-Item -LiteralPath $dllSrc -Destination $dstDll -Force
  } catch {
    throw "Impossible de remplacer $dstDll (fichier verrouille par le jeu ouvert ? Ferme le jeu puis relance ce script). Detail : $($_.Exception.Message)"
  }
  Write-Host "DLL installee : $dstDll" -ForegroundColor Green

  # Copier les vrais rvas.json et names.json officiels fournis dans assets\tequila
  foreach ($jf in @('rvas.json', 'names.json')) {
    $srcJ = Join-Path $RepoRoot ('assets\tequila\' + $jf)
    if (Test-Path -LiteralPath $srcJ) {
      $dstJ = Join-Path $stuffDir $jf
      if (Test-Path -LiteralPath $dstJ) {
        $szOld = (Get-Item -LiteralPath $dstJ).Length
        $szNew = (Get-Item -LiteralPath $srcJ).Length
        if ($szOld -ne $szNew) {
          Copy-Item -LiteralPath $dstJ -Destination ($dstJ + ('.bak_' + (Get-Date -Format 'yyyyMMdd_HHmmss'))) -Force
          Copy-Item -LiteralPath $srcJ -Destination $dstJ -Force
        }
      } else {
        Copy-Item -LiteralPath $srcJ -Destination $dstJ -Force
      }
      # Validation JSON complete du fichier copie
      $null = Get-Content -LiteralPath $dstJ -Raw -Encoding UTF8 | ConvertFrom-Json -ErrorAction Stop
      Write-Host "$jf installe et JSON valide ($((Get-Item -LiteralPath $dstJ).Length) octets)." -ForegroundColor Green
    }
  }

  # 3) Config parfaite pour Tequila (jamais de perte des autres options)
  $cfgPath = Join-Path $stuffDir 'karmaConfig.ini'
  if (-not (Test-Path -LiteralPath $cfgPath)) {
    $ex = Join-Path $RepoRoot 'config\karmaConfig.example.ini'
    if (Test-Path -LiteralPath $ex) { Copy-Item -LiteralPath $ex -Destination $cfgPath -Force }
    else { Set-Content -LiteralPath $cfgPath -Value "[settings]`r`n[controls]`r`n" -Encoding ASCII }
  }
  $txt = [System.IO.File]::ReadAllText($cfgPath, [System.Text.Encoding]::UTF8)
  $txt = $txt.TrimStart([char]0xFEFF)

  function Set-Key([string]$section, [string]$key, [string]$value, [ref]$tRef) {
    $pattern = '(?m)^\s*' + [regex]::Escape($key) + '\s*=.*$'
    if ($tRef.Value -match $pattern) {
      $tRef.Value = [regex]::Replace($tRef.Value, $pattern, ($key + ' = ' + $value), 1)
    } else {
      $secPat = '(?m)^\s*\[' + [regex]::Escape($section) + '\]\s*$'
      if ($tRef.Value -match $secPat) {
        $tRef.Value = [regex]::Replace($tRef.Value, $secPat, ('[' + $section + "]`r`n" + $key + ' = ' + $value), 1)
      } else {
        $tRef.Value = $tRef.Value.TrimEnd() + "`r`n`r`n[" + $section + "]`r`n" + $key + ' = ' + $value + "`r`n"
      }
    }
  }

  Set-Key 'settings' 'open_key' '118' ([ref]$txt)
  Set-Key 'settings' 'detached_cam_hotkey' 'off' ([ref]$txt)
  Set-Key 'controls' 'controller_support' 'true' ([ref]$txt)
  Set-Key 'controls' 'pad_open_combo_enabled' 'true' ([ref]$txt)
  Set-Key 'controls' 'pad_open_combo_mask' '0x0880' ([ref]$txt)
  Set-Key 'controls' 'pad_open_combo_trigger' '0x0080' ([ref]$txt)
  Set-Key 'settings' 'block_all_game_input_while_open' 'false' ([ref]$txt)

  [System.IO.File]::WriteAllText($cfgPath, $txt, (New-Object System.Text.UTF8Encoding($false)))
  Set-Content -LiteralPath (Join-Path $stuffDir 'install_mode.txt') -Value 'trainer' -Encoding ASCII
  # Activer la lecture WinMM pour que la DualSense soit lue de facon fiable meme hors hooks IAT du jeu
  [Environment]::SetEnvironmentVariable('KARMA_ENABLE_WINMM_JOY', '1', 'User')
  Write-Host "karmaConfig.ini configure (F7, R1+Bas, F9 libre) et WinMM active (KARMA_ENABLE_WINMM_JOY=1)." -ForegroundColor Green

  # Guide court d'utilisation
  $guide = @'
KARMA DX12 sur Tequila - Guide ultra simple
==========================================

1. Lance Tequila et clique sur JOUER.
   (Plus besoin de variable d'environnement : WinMM est actif par defaut dans cette build.)

2. OUVRIR / FERMER KARMA :
   - Clavier : F7
   - Manette DualSense : MAINTIENS R1 (gachette droite haute), puis appuie sur FLECHE BAS (D-Pad Bas)
     tout en gardant R1 enfonce. Puis relache.
     (C'est le combo officiel de Menyoo DX12 : R1 + Bas.)

3. SE DEPLACER DANS LE MENU AVEC LA MANETTE :
   - Fleches (D-Pad Haut / Bas) : se deplacer entre les options
   - Croix (Cross / X) : valider / activer l'option
   - Rond (Circle / O) : revenir en arriere
   - Gachettes L1 / R1 (quand on n'est pas dans le combo) : changer de page

4. F9 reste libre pour l'overlay de Tequila (detached_cam_hotkey = off).
5. Ctrl + F7 en jeu : recharge la config et les offsets a chaud sans quitter le jeu.

Les fichiers de donnees officiels (rvas.json + names.json) sont installes automatiquement.
Pour desinstaller : lance Uninstall-KARMA.cmd ou supprime mods\KARMADX12.dll et mods\karmaStuff.
'@
  [System.IO.File]::WriteAllText((Join-Path $stuffDir 'LISEZ-MOI-KARMA.txt'), $guide, (New-Object System.Text.UTF8Encoding($false)))

  Write-Host ""
  Write-Host "==========================================" -ForegroundColor Green
  Write-Host " INSTALLATION KARMA SUR TEQUILA TERMINEE !" -ForegroundColor Green
  Write-Host "==========================================" -ForegroundColor Green
  Write-Host "Ouvrir le menu : F7 (clavier) ou R1 maintenu puis Fleche Bas (DualSense)."
  Write-Host "F9 est libre pour l'overlay Tequila."
} finally {
  if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue }
}
