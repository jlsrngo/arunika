$ErrorActionPreference = "Stop"

Write-Host "=== Deck 1:1 Oracle ===" -ForegroundColor Cyan

Write-Host "[1/3] Running arunika-deck unit tests..." -ForegroundColor Yellow
cargo test -p arunika-deck
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[2/3] Running deck_ir tool runtime tests..." -ForegroundColor Yellow
cargo test -p arunika-tool-runtime deck::tests
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[3/3] Running DeckViewer UI tests..." -ForegroundColor Yellow
Push-Location (Join-Path $PSScriptRoot "..\..\..\apps")
try {
    npx vitest run src/components/workstation/deck/deck.test.ts
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

Write-Host "=== Deck Oracle: ALL PASSED ===" -ForegroundColor Green
