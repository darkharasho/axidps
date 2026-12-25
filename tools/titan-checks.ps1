#requires -Version 7
<#
The overlay host on real Windows with a real GPU, without the game: tools/overlay-fake-dll.py plays
the DLL's side of the shared memory against the Windows host. Made for Titan (a Windows 11 mini PC
with a Radeon 780M), where an agent runs it from a checkout of the commit to test:

  pwsh -File tools\titan-checks.ps1 [-Checks main,plugins] [-Renderer gpu|software|both]

It must run in the signed-in desktop session (a sai-rs agent chat does; a plain ssh shell does not),
so the host gets the GPU players get. It builds the overlay host unless one for the same sources
(tools/overlay-host-key) is already in -CacheDir; the first build compiles Servo.
Results: summary.md, and one folder per check with its output, in -OutDir.
#>
param(
  [string[]]$Checks = @('main', 'plugins', 'intro', 'dev', 'popup'),
  [ValidateSet('gpu', 'software', 'both')][string]$Renderer = 'gpu',
  # Shared by every checkout, so a fresh worktree doesn't build Servo again.
  [string]$CacheDir = (Join-Path $env:LOCALAPPDATA 'axidps-titan'),
  [string]$OutDir
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
Set-Location (Split-Path $PSScriptRoot)

# -File passes "main,plugins" as one string.
$Checks = @($Checks -split '[,\s]+' | Where-Object { $_ })
$allowed = 'main', 'plugins', 'intro', 'dev', 'popup'
$unknown = @($Checks | Where-Object { $allowed -notcontains $_ })
if ($unknown -or -not $Checks) { throw "Unknown checks: '$unknown'. Choose from: $($allowed -join ', ')" }
if ((Get-Process -Id $PID).SessionId -eq 0) {
  throw 'This is not the signed-in desktop session (ssh runs in session 0), so there is no desktop or GPU.'
}

$bash = Join-Path $env:ProgramFiles 'Git\bin\bash.exe'
$key = & $bash tools/overlay-host-key
if ($LASTEXITCODE -or $key -notmatch '^[0-9a-f]{20}$') { throw "tools/overlay-host-key failed: $key" }
# The key covers committed sources only; a changed file must not reuse, or become, a cached host.
$dirty = git status --porcelain -- Cargo.toml apps/axidps-overlay crates
$hostExe = Join-Path $CacheDir "hosts\$key\axidps-overlay.exe"
if ($dirty -or -not (Test-Path $hostExe)) {
  $env:CARGO_TARGET_DIR = Join-Path $CacheDir 'target'
  $env:CARGO_NET_GIT_FETCH_WITH_CLI = 'true'
  # Servo's checkout has paths past Windows' 260-character limit.
  if ((git config --get core.longpaths) -ne 'true') { throw 'Run this once first: git config --global core.longpaths true' }
  Write-Output "Building the overlay host (key $key)"
  Push-Location apps\axidps-overlay
  try { cargo build --release; $code = $LASTEXITCODE } finally { Pop-Location }
  if ($code) { throw "The overlay host build failed (exit $code)" }
  $built = Join-Path $env:CARGO_TARGET_DIR 'release\axidps-overlay.exe'
  if ($dirty) { $hostExe = $built }
  else {
    New-Item -ItemType Directory -Force (Split-Path $hostExe) | Out-Null
    Copy-Item $built $hostExe
  }
}

if (-not $OutDir) { $OutDir = Join-Path $CacheDir "results\$(Get-Date -Format yyyyMMdd-HHmmss)" }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$ErrorActionPreference = 'Continue'
# Python's output is UTF-8 (-X utf8: -I ignores PYTHONUTF8); read it as such.
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$gpu = Get-CimInstance Win32_VideoController | Where-Object Name -notmatch 'Virtual' | Select-Object -First 1 -ExpandProperty Name
$commit = git rev-parse --short HEAD
$summary = @("## Titan: overlay host on Windows ($gpu)", '', "Commit $commit$(if ($dirty) { ' with uncommitted changes' }), host $key", '',
  '| renderer | checks | ok | fail | exit |', '|---|---|---|---|---|')
$details = @()
$bad = $false
$renderers = if ($Renderer -eq 'both') { 'gpu', 'software' } else { , $Renderer }
foreach ($r in $renderers) {
  foreach ($m in $Checks) {
    $dir = Join-Path $OutDir "$r-$m"
    $pyargs = @('-X', 'utf8', '-I', 'tools\overlay-fake-dll.py', '--host', $hostExe, '--out', $dir)
    if ($m -ne 'main') { $pyargs += "--$m" }
    if ($r -eq 'gpu') { $pyargs += '--gpu' }
    Write-Output "== $r $m"
    $lines = & py -3 @pyargs 2>&1 | ForEach-Object { "$_" }
    $code = $LASTEXITCODE
    New-Item -ItemType Directory -Force $dir | Out-Null
    $lines | Set-Content -Encoding utf8 (Join-Path $dir 'checks.txt')
    $ok = @($lines | Where-Object { $_ -match '^ok ' }).Count
    $fails = @($lines | Where-Object { $_ -match '^FAIL ' })
    $summary += "| $r | $m | $ok | $($fails.Count) | $code |"
    if ($code -ne 0) { $bad = $true }
    if ($fails.Count) {
      $details += '', "${r} ${m}: $($fails.Count) failed", ''
      $details += $fails | ForEach-Object { if ($_.Length -gt 300) { $_.Substring(0, 300) + ' ...' } else { $_ } }
    } elseif ($code -ne 0) {
      $details += '', "${r} ${m}: exit $code with no FAIL line; its last lines:", ''
      $details += $lines | Select-Object -Last 15
    }
  }
}
$summary + $details | Set-Content -Encoding utf8 (Join-Path $OutDir 'summary.md')
Get-Content (Join-Path $OutDir 'summary.md')
Write-Output '', "Output in $OutDir"
exit ([int]$bad)
