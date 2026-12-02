# Builds the ClauseFree map view and takes the standard set of screenshots without anyone at the keyboard.
#
# Usage (from the repository root, with HOI4_DIR set to the game directory):
#   powershell -ExecutionPolicy Bypass -File tools\map_screenshots.ps1 [-OutDir target\m6]
#
# Each shot opens the window, waits a few frames, saves a PNG and closes. The full-size views are also exported
# directly (no window). Output files are not committed (they contain game data).
# The views are listed in docs/M6_MAP.md; the same views are to be taken in the original for comparison.

param(
    [string]$OutDir = "target\m6"
)

# Native tools write progress to stderr; failures are detected through $LASTEXITCODE, not PowerShell errors.
$ErrorActionPreference = "Continue"

if (-not $env:HOI4_DIR) {
    Write-Error "HOI4_DIR is not set (the game directory)."
    exit 2
}

New-Item -ItemType Directory -Force $OutDir | Out-Null

cargo build -p app --release
if ($LASTEXITCODE -ne 0) {
    Write-Error "build failed (exit $LASTEXITCODE)"
    exit 1
}
$exe = "target\release\clausefree.exe"

$modes = @("overlay", "terrain", "political")
# name, extra arguments
$views = @(
    @("world", @()),
    @("europe_x2", @("--focus", "6377", "--scale", "0.5")),
    @("europe_x8", @("--focus", "6377", "--scale", "0.125")),
    # Province 1135, the westernmost land of provinces.bmp: the east-west seam (Kamchatka | Alaska).
    @("dateline", @("--focus", "1135", "--scale", "1"))
)

$failed = 0
foreach ($mode in $modes) {
    & $exe --mode $mode --export (Join-Path $OutDir ($mode + "_full.png"))
    if ($LASTEXITCODE -ne 0) { $failed++ }
    foreach ($v in $views) {
        $file = Join-Path $OutDir ($mode + "_" + $v[0] + ".png")
        $runArgs = @("--mode", $mode, "--screenshot", $file, "--window", "1600x900") + $v[1]
        & $exe @runArgs
        if ($LASTEXITCODE -ne 0) {
            Write-Warning "$mode $($v[0]): exit $LASTEXITCODE"
            $failed++
        }
    }
}

if ($failed -gt 0) {
    Write-Error "$failed shot(s) failed"
    exit 1
}
Write-Host "All shots written to $OutDir"
