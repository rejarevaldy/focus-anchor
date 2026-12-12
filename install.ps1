<#
.SYNOPSIS
  Install Focus Anchor on Windows (per-user, no admin rights needed).

.DESCRIPTION
  Creates a private virtual environment in %LOCALAPPDATA%\focus-anchor\venv, installs
  Focus Anchor + PySide6 into it, and adds a Start Menu shortcut. Optional switches add
  autostart at sign-in and an editable (developer) install.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\install.ps1 -Autostart
#>
[CmdletBinding()]
param(
    [switch]$Autostart,   # start Focus Anchor when you sign in
    [switch]$Dev,         # editable install: code changes in this checkout apply immediately
    [switch]$Uninstall    # remove shortcuts and the virtual environment (keeps your tasks)
)

$ErrorActionPreference = 'Stop'
$AppDir   = Split-Path -Parent $MyInvocation.MyCommand.Path
$Home_    = Join-Path $env:LOCALAPPDATA 'focus-anchor'
$Venv     = Join-Path $Home_ 'venv'
$IconPath = Join-Path $Home_ 'focus-anchor.ico'
$Programs = [Environment]::GetFolderPath('Programs')
$Startup  = [Environment]::GetFolderPath('Startup')
$MenuLink = Join-Path $Programs 'Focus Anchor.lnk'
$BootLink = Join-Path $Startup 'Focus Anchor.lnk'

function New-Shortcut([string]$Path, [string]$Target, [string]$Arguments = '') {
    $shell = New-Object -ComObject WScript.Shell
    $lnk = $shell.CreateShortcut($Path)
    $lnk.TargetPath = $Target
    $lnk.Arguments = $Arguments
    $lnk.WorkingDirectory = $Home_
    if (Test-Path $IconPath) { $lnk.IconLocation = $IconPath }
    $lnk.Description = 'Focus Anchor - single-task HUD and detour guard'
    $lnk.Save()
}

if ($Uninstall) {
    $exe = Join-Path $Venv 'Scripts\focus-anchor.exe'
    if (Test-Path $exe) { & $exe --quit 2>$null | Out-Null }
    foreach ($p in @($MenuLink, $BootLink)) { if (Test-Path $p) { Remove-Item $p -Force } }
    if (Test-Path $Venv) { Remove-Item $Venv -Recurse -Force }
    Write-Host "Removed Focus Anchor. Your tasks are kept in $Home_\data.db"
    return
}

# --- locate Python 3.10+ -------------------------------------------------------
$python = $null
foreach ($candidate in @(@('py', '-3'), @('python'), @('python3'))) {
    $cmd = Get-Command $candidate[0] -ErrorAction SilentlyContinue
    if (-not $cmd) { continue }
    # No double quotes in the probe: Windows PowerShell 5.1 mangles them in native arguments.
    $args_ = @($candidate | Select-Object -Skip 1) + @('-c', 'import sys; print(sys.version_info[0] * 100 + sys.version_info[1])')
    try { $ver = (& $cmd.Source @args_ 2>$null | Select-Object -First 1) } catch { continue }
    if ($ver -match '^\d+$' -and [int]$ver -ge 310) { $python = @($cmd.Source) + @($candidate | Select-Object -Skip 1); break }
}
if (-not $python) {
    throw 'Python 3.10+ not found. Install it from https://www.python.org/downloads/ (tick "Add python.exe to PATH") and re-run.'
}
Write-Host "Using Python: $($python -join ' ')"

# --- virtual environment + package ---------------------------------------------
New-Item -ItemType Directory -Force -Path $Home_ | Out-Null
if (-not (Test-Path (Join-Path $Venv 'Scripts\python.exe'))) {
    $pyExe = $python[0]; $pyArgs = @($python | Select-Object -Skip 1)
    & $pyExe @pyArgs -m venv $Venv
}
$vpy = Join-Path $Venv 'Scripts\python.exe'
& $vpy -m pip install --upgrade pip --quiet
if ($Dev) { & $vpy -m pip install --quiet -e $AppDir } else { & $vpy -m pip install --quiet --upgrade $AppDir }
if ($LASTEXITCODE -ne 0) { throw 'pip install failed' }

# --- icon + shortcuts -----------------------------------------------------------
& $vpy (Join-Path $AppDir 'scripts\make_icon.py') $IconPath | Out-Null
$gui = Join-Path $Venv 'Scripts\focus-anchor-gui.exe'
New-Shortcut $MenuLink $gui
if ($Autostart) { New-Shortcut $BootLink $gui } elseif (Test-Path $BootLink) { Remove-Item $BootLink -Force }

$cli = Join-Path $Venv 'Scripts\focus-anchor.exe'
Write-Host ''
Write-Host 'Installed Focus Anchor.'
Write-Host "  Start Menu : Focus Anchor$(if ($Autostart) { '  (also starts at sign-in)' })"
Write-Host "  CLI        : $cli --status | --week | --capture | --queue"
Write-Host '  Shortcut   : Ctrl+Alt+T quick capture, Ctrl+Alt+Shift+T urgent interrupt (change in Settings)'
Write-Host ''
Write-Host 'Starting it now...'
Start-Process $gui
