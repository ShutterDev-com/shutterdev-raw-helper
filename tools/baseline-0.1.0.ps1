# Memora HDR row H44: builds helper 0.1.0 from its source ZIP, for the test
# tests\same_as_0_1_0.rs ("every answer HDR asks is the same as helper
# 0.1.0"). Works in the Memora HDR folder only (the ZIP lies in
# installer\output there). The ZIP is unpacked into the scratch folder
# target\h44-baseline of Memora HDR, never into the source tree, and built
# offline from its own vendor folder. Run from anywhere:
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File raw-helper\tools\baseline-0.1.0.ps1

$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$zip = Join-Path $repo 'installer\output\shutterdev-raw-helper-0.1.0-source.zip'
$scratch = Join-Path $repo 'target\h44-baseline'
$src = Join-Path $scratch 'shutterdev-raw-helper-0.1.0'
if (-not (Test-Path $zip)) { Write-Host "The source ZIP is missing: $zip"; exit 1 }
New-Item -ItemType Directory -Force -Path $scratch | Out-Null
if (-not (Test-Path (Join-Path $src 'Cargo.toml'))) {
    # tar, not Expand-Archive (Memora HDR lesson HDR-524).
    tar -xf $zip -C $scratch
}
Push-Location $src
cargo build --release --locked --offline
$code = $LASTEXITCODE
Pop-Location
$exe = Join-Path $src 'target\release\shutterdev-raw-helper.exe'
if ($code -eq 0 -and (Test-Path $exe)) { & $exe --version } else { Write-Host "The build of helper 0.1.0 failed (exit code $code)." }
exit $code
