param(
    [switch]$SkipUiTests
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..")).Path
Set-Location $RepoRoot

Write-Host "=== Word 1:1 Oracle vs storytold/wordcraft ===" -ForegroundColor Cyan

Write-Host "[1/3] Running arunika-word unit & WordCraft oracle tests..."
cargo test -p arunika-word -- --nocapture
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[2/3] Running arunika-tool-runtime word_ir JSON IR & .docx export E2E test..."
cargo test -p arunika-tool-runtime --lib word::tests -- --nocapture
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if (-not $SkipUiTests) {
    Write-Host "[3/3] Running UI Word viewer E2E tests..."
    npx --workspace=apps vitest run src/components/workstation/word/word.test.ts
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "Word Oracle & E2E: PASSED" -ForegroundColor Green
