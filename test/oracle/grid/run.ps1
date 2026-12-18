param(
    [switch]$SkipUiTests
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).Path
Set-Location $RepoRoot

Write-Host "=== Grid 1:1 Oracle vs storytold/gridcraft ===" -ForegroundColor Cyan

Write-Host "[1/3] Running arunika-grid unit & GridCraft oracle tests..."
cargo test -p arunika-grid -- --nocapture
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[2/3] Running arunika-tool-runtime grid_ir JSON IR & .xlsx export E2E test..."
cargo test -p arunika-tool-runtime --lib grid::tests -- --nocapture
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if (-not $SkipUiTests) {
    Write-Host "[3/3] Running UI Grid viewer & virtualization E2E tests..."
    npx --workspace=apps vitest run src/components/workstation/grid/grid.test.ts
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "Grid Oracle & E2E: PASSED" -ForegroundColor Green
