# Flagship v2: builds the 24.5 s film from its beats with Kinema's own verbs (Windows, PowerShell).
#
#   .\packages\compose\examples\flagship-v2\build.ps1                       # all beats that exist
#   $env:FLAGSHIP_FRAMES = '0-383'; .\packages\compose\examples\flagship-v2\build.ps1   # a range
#
# Mirrors build.sh step for step. See build.sh for the explanation of each step.
# Outputs go to FLAGSHIP_OUT (default: <Downloads>\kinema-flagship-v2; the MP4 to FLAGSHIP_MP4).

$ErrorActionPreference = 'Stop'

$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$Repo = (Resolve-Path (Join-Path $Here '..\..\..\..')).Path
$Kin = if ($env:KIN) { $env:KIN } else { Join-Path $Repo 'target\release\kin.exe' }
if (-not (Test-Path $Kin)) { throw "build.ps1: no kin binary at $Kin; run cargo build --release -p kinema-cli" }
if (-not (Test-Path (Join-Path $Repo 'packages\compose\node_modules'))) { throw "build.ps1: run 'bun install --frozen-lockfile' in packages\compose first" }
if (-not (Get-Command bun -ErrorAction SilentlyContinue)) { throw 'build.ps1: Bun is not on PATH' }

$Out = if ($env:FLAGSHIP_OUT) { $env:FLAGSHIP_OUT } else { Join-Path $env:USERPROFILE 'Downloads\kinema-flagship-v2' }
$Frames = if ($env:FLAGSHIP_FRAMES) { $env:FLAGSHIP_FRAMES } else { 'all' }
$Mp4 = if ($env:FLAGSHIP_MP4) { $env:FLAGSHIP_MP4 } else { Join-Path $Out 'flagship-v2.mp4' }
$Work = Join-Path ([System.IO.Path]::GetTempPath()) ("flagship-v2-" + [guid]::NewGuid().ToString('N'))
$Proj = Join-Path $Work 'flagship-v2'
New-Item -ItemType Directory -Force -Path $Out | Out-Null
New-Item -ItemType Directory -Force -Path $Work | Out-Null

function Step($msg) { [Console]::Error.WriteLine("== $msg") }
$T0 = Get-Date

Step "scaffold $Proj"
& $Kin new $Proj | Out-Null
Set-Location $Proj

Step 'compose: add and bake each beat that exists'
$Baked = @()
$beatLines = & bun (Join-Path $Here 'assemble.ts') --beats
foreach ($line in $beatLines) {
  $parts = $line -split ' '
  $n = $parts[0]
  $entry = Join-Path $Here ("beat$n.tsx")
  if (-not (Test-Path $entry)) {
    [Console]::Error.WriteLine("skip B${n}: $entry does not exist yet (placeholder in the timeline)")
    continue
  }
  & $Kin compose add $entry --comp "v2-beat$n" --as "v2-beat$n" -o "add$n.ops.json" | Out-Null
  & $Kin apply --ops "add$n.ops.json" | Out-Null
  & $Kin compose bake --project . "v2-beat$n" > "bake$n.json" 2>&1
  if ($LASTEXITCODE -eq 0) {
    $Baked += $n
  } else {
    [Console]::Error.WriteLine("skip B${n}: bake failed, see $Proj\bake$n.json (placeholder in the timeline)")
  }
}
$BakedCsv = ($Baked -join ',')

Step "assemble: 24.5 s main comp; baked: $(if ($BakedCsv) { $BakedCsv } else { 'none' })"
$env:FLAGSHIP_BAKED = $BakedCsv
& bun (Join-Path $Here 'assemble.ts') | Set-Content -Encoding utf8 -Path 'assemble.ops.json'
& $Kin apply --ops 'assemble.ops.json' | Out-Null

Step 'transitions: each boundary is a whip pair (kin transitions apply whip-left, 0.3 s)'
for ($i = 0; $i -lt $beatLines.Count - 1; $i++) {
  $parts = $beatLines[$i] -split ' '
  $n = $parts[0]
  $end = $parts[2]
  $next = ($beatLines[$i + 1] -split ' ')[0]
  $outLayer = "slot-b$n"
  $inLayer = "slot-b$next"
  if ($Baked -contains $n) { $outLayer = "beat$n" }
  if ($Baked -contains $next) { $inLayer = "beat$next" }
  & $Kin transitions apply whip-left --comp main --out $outLayer --in $inLayer --at $end --duration 0.3 -o "whip$n.ops.json" | Out-Null
  & $Kin apply --ops "whip$n.ops.json" | Out-Null
}
$env:FLAGSHIP_BAKED = $null

Step 'check: report every finding, then apply the fixes'
& $Kin check --project . --comp main > 'check-before.json'
& $Kin check --project . --comp main --fix > 'check-fix.json'
& $Kin check --project . --comp main > 'check-after.json'
Copy-Item 'check-*.json' $Out -ErrorAction SilentlyContinue

Step "render: MP4 ($Frames)"
$RenderStart = Get-Date
& $Kin render --project . --frames $Frames -o $Mp4 | Out-Null
$RenderEnd = Get-Date

Step ("done in {0:N0} s (render {1:N0} s); outputs in {2}" -f ((Get-Date) - $T0).TotalSeconds, ($RenderEnd - $RenderStart).TotalSeconds, $Out)
Get-ChildItem $Out | ForEach-Object { [Console]::Error.WriteLine($_.FullName) }
