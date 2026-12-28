# Builds the installer from stub binaries, installs it and uninstalls it, and checks what the
# uninstaller removed:
#   - installed into a shared folder (/D=...\Games), only AxiDPS's files go and everything else
#     in that folder stays;
#   - installed into its own folder (named axidps), the folder goes.
# And the Start menu shortcut: the install adds it, a silent update leaves it deleted if the
# player deleted it, and the uninstaller removes it.
# And the game check: while a Gw2-64.exe runs, a silent install refuses (exit 2) unless it has
# /INGAME=1 (the launcher's Update now), and the uninstaller always refuses.
# Needs makensis (NSIS >= 3.08) and rustc. Exits 1 if a check fails.
#   pwsh packaging/windows/test-uninstall.ps1 [-Makensis <path>]
param([string]$Makensis = 'C:\Program Files (x86)\NSIS\makensis.exe')
$ErrorActionPreference = 'Stop'
$nsi = Join-Path $PSScriptRoot 'axidps.nsi'
$work = Join-Path ([IO.Path]::GetTempPath()) ("axidps-uninstall-test-" + [guid]::NewGuid())
New-Item -ItemType Directory $work | Out-Null

# A stub for every binary: exits 0, so `--install-game` and `--uninstall` succeed.
Set-Content "$work\stub.rs" 'fn main() {}'
& rustc -O -o "$work\stub.exe" "$work\stub.rs"
if ($LASTEXITCODE -ne 0) { throw "rustc failed" }
# A stand-in for the running game: a process named Gw2-64.exe that waits.
Set-Content "$work\game.rs" 'fn main() { std::thread::sleep(std::time::Duration::from_secs(300)) }'
New-Item -ItemType Directory "$work\fakegame" | Out-Null
& rustc -O -o "$work\fakegame\Gw2-64.exe" "$work\game.rs"
if ($LASTEXITCODE -ne 0) { throw "rustc failed" }
$stage = "$work\stage"
New-Item -ItemType Directory "$stage\overlay\page", "$stage\game" | Out-Null
foreach ($f in 'axidps.exe', 'axidps-core.exe', 'overlay\axidps-overlay.exe') {
    Copy-Item "$work\stub.exe" "$stage\$f"
}
Set-Content "$stage\overlay\page\index.html" 'page'
Set-Content "$stage\game\d3d11.dll" 'dll'
& $Makensis -V1 '-DVERSION=0.0.0-test' "-DSTAGE=$stage" "-DOUTDIR=$work" $nsi
if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
$setup = "$work\axidps-0.0.0-test-Setup.exe"

$failed = $false
function Check([string]$name, [bool]$ok) {
    if ($ok) { Write-Host "ok   $name" } else { Write-Host "FAIL $name"; $script:failed = $true }
}

$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'AxiDPS.lnk'

# Installs into $dir, then runs the uninstaller in place (_?=) so it finishes before this
# returns; run that way it cannot delete itself.
function Round([string]$dir) {
    $p = Start-Process $setup -ArgumentList '/S', '/LAUNCH=0', "/D=$dir" -Wait -PassThru
    if ($p.ExitCode -ne 0 -or -not (Test-Path "$dir\uninstall.exe")) {
        throw "install into $dir failed ($($p.ExitCode))"
    }
    $p = Start-Process "$dir\uninstall.exe" -ArgumentList '/S', "_?=$dir" -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "uninstall from $dir failed ($($p.ExitCode))" }
}

try {
    $shared = "$work\drive\Games"
    New-Item -ItemType Directory "$shared\Other Game", "$shared\overlay-mods" | Out-Null
    Set-Content "$shared\notes.txt" 'keep'
    Set-Content "$shared\Other Game\game.exe" 'keep'
    Round $shared
    Check 'shared folder survives' (Test-Path $shared)
    Check 'other files survive' ((Test-Path "$shared\notes.txt") -and (Test-Path "$shared\Other Game\game.exe"))
    Check 'other folders survive' (Test-Path "$shared\overlay-mods")
    Check 'our binaries are gone' (-not (Test-Path "$shared\axidps.exe") -and -not (Test-Path "$shared\axidps-core.exe"))
    Check 'our folders are gone' (-not (Test-Path "$shared\overlay") -and -not (Test-Path "$shared\game"))

    $own = "$work\drive\Programs\axidps"
    New-Item -ItemType Directory $own | Out-Null
    Set-Content "$own\left-by-an-older-version.txt" 'old'
    Round $own
    # Only the in-place uninstaller is left (a normal uninstall runs from a temp copy).
    $left = @(Get-ChildItem -Force $own | Where-Object Name -ne 'uninstall.exe')
    Check 'own folder emptied' ($left.Count -eq 0)

    $menu = "$work\drive\Menu\axidps"
    $p = Start-Process $setup -ArgumentList '/S', '/LAUNCH=0', "/D=$menu" -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "install into $menu failed ($($p.ExitCode))" }
    $target = if (Test-Path $shortcut) { (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath }
    # Compared by file: the temp folder can come back in its short (8.3) form.
    Check 'Start menu shortcut opens AxiDPS' ($target -and (Test-Path $target) -and
        (Get-Item $target).FullName -like '*\Menu\axidps\axidps.exe')
    Remove-Item $shortcut -ErrorAction SilentlyContinue
    $p = Start-Process $setup -ArgumentList '/S', '/LAUNCH=0', "/D=$menu" -Wait -PassThru
    Check 'an update leaves a deleted shortcut deleted' ($p.ExitCode -eq 0 -and -not (Test-Path $shortcut))
    # Uninstalling forgets that, so a new install adds it again, and its uninstall removes it.
    $p = Start-Process "$menu\uninstall.exe" -ArgumentList '/S', "_?=$menu" -Wait -PassThru
    $p = Start-Process $setup -ArgumentList '/S', '/LAUNCH=0', "/D=$menu" -Wait -PassThru
    Check 'a new install adds the shortcut again' (Test-Path $shortcut)
    $p = Start-Process "$menu\uninstall.exe" -ArgumentList '/S', "_?=$menu" -Wait -PassThru
    Check 'uninstall removes the shortcut' ($p.ExitCode -eq 0 -and -not (Test-Path $shortcut))

    $game = Start-Process "$work\fakegame\Gw2-64.exe" -PassThru
    try {
        $live = "$work\drive\Live\axidps"
        $p = Start-Process $setup -ArgumentList '/S', '/LAUNCH=0', "/D=$live" -Wait -PassThru
        Check 'install refuses while the game runs' ($p.ExitCode -eq 2 -and -not (Test-Path "$live\axidps.exe"))
        $p = Start-Process $setup -ArgumentList '/S', '/INGAME=1', '/LAUNCH=0', "/D=$live" -Wait -PassThru
        Check 'Update now (/INGAME=1) installs while the game runs' ($p.ExitCode -eq 0 -and (Test-Path "$live\axidps.exe"))
        $p = Start-Process "$live\uninstall.exe" -ArgumentList '/S', "_?=$live" -Wait -PassThru
        Check 'uninstall refuses while the game runs' ($p.ExitCode -eq 2 -and (Test-Path "$live\axidps.exe"))
    } finally {
        Stop-Process -Id $game.Id -Force -ErrorAction SilentlyContinue
    }
} finally {
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
if ($failed) { exit 1 }
