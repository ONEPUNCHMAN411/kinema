# Builds the flagship film from nothing with Kinema's own verbs (PowerShell twin of build.sh).
#
#   .\packages\compose\examples\flagship\build.ps1
#   $env:FLAGSHIP_FRAMES = '0-119'; .\packages\compose\examples\flagship\build.ps1   # short range
#
# Same steps as build.sh: scaffold in a temp dir, native ops, camera verbs, compose bake and
# layer, check and fix (both comps), render the MP4 and three stills. Outputs go to FLAGSHIP_OUT
# (default: <Downloads>\kinema-flagship). Nothing is committed.

$ErrorActionPreference = 'Stop'

$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$Repo = (Resolve-Path (Join-Path $Here '..\..\..\..')).Path
$Kin = if ($env:KIN) { $env:KIN } else { Join-Path $Repo 'target\release\kin.exe' }
if (-not (Test-Path $Kin)) { throw "no kin binary at $Kin; run cargo build --release -p kinema-cli" }
if (-not (Test-Path (Join-Path $Repo 'packages\compose\node_modules'))) { throw "run 'bun install' in packages\compose first" }
if (-not (Get-Command bun -ErrorAction SilentlyContinue)) { throw 'Bun is not on PATH' }

$Out = if ($env:FLAGSHIP_OUT) { $env:FLAGSHIP_OUT } else { Join-Path $env:USERPROFILE 'Downloads\kinema-flagship' }
$Frames = if ($env:FLAGSHIP_FRAMES) { $env:FLAGSHIP_FRAMES } else { 'all' }
$Work = Join-Path ([IO.Path]::GetTempPath()) ("flagship-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$Proj = Join-Path $Work 'flagship'
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$T0 = Get-Date

function Step($msg) { [Console]::Error.WriteLine("== $msg") }
function Kin { & $Kin @args | Out-Null; if ($LASTEXITCODE -ne 0) { throw "kin $($args -join ' ') failed" } }

Step "scaffold $Proj"
Kin new $Proj
Push-Location $Proj
try {
  Step 'native ops: comps, fps, act A shapes, act B planes'
  bun (Join-Path $Here 'make-ops.ts') core | Set-Content -Encoding utf8 core.ops.json
  Kin apply --ops core.ops.json

  Step 'camera: dolly push through z, then tune focus and aperture'
  Kin camera push scene --from-z -2304 --to-z -1600 --at 0 --duration 7 --ease 'bezier(.2,.9,.1,1)' -o push.ops.json
  Kin apply --ops push.ops.json
  bun (Join-Path $Here 'make-ops.ts') tune | Set-Content -Encoding utf8 tune.ops.json
  Kin apply --ops tune.ops.json

  Step 'camera: exploded view at 9 s'
  bun (Join-Path $Here "make-ops.ts") explode | Set-Content -Encoding utf8 explode.ops.json
  Kin apply --ops explode.ops.json

  Step 'compose: bake act A insert and place it as a layer'
  Kin compose add (Join-Path $Here 'insert.tsx') --comp flagship-insert --as insert --into main --layer insert --at 0 -o compose.ops.json
  Kin apply --ops compose.ops.json
  Kin compose bake --project . insert

  Step 'check: both comps, then apply the fix_ops to a fixpoint'
  foreach ($c in 'main', 'scene') {
    & $Kin check --project . --comp $c --fix | Set-Content -Encoding utf8 "check-fix-$c.json"
  }

  Step "render: MP4 ($Frames) and three stills"
  $R0 = Get-Date
  Kin render --project . --frames $Frames -o (Join-Path $Out 'kinema-flagship.mp4')
  $R1 = Get-Date
  Kin render --project . --frame 80 -o (Join-Path $Out 'still-act-a-pill-and-bubble.png')
  Kin render --project . --frame 330 -o (Join-Path $Out 'still-act-a-ring-and-play.png')
  Kin render --project . --frame 1080 -o (Join-Path $Out 'still-act-b-exploded.png')
  Step ("done in {0:N0} s (render {1:N0} s); outputs in {2}" -f ((Get-Date) - $T0).TotalSeconds, ($R1 - $R0).TotalSeconds, $Out)
} finally {
  Pop-Location
}
