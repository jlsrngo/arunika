param(
    [switch]$NoRun
)
$ErrorActionPreference = 'Stop'

Write-Output "[ui-fast] Running arunika-ui tests (no-engine)..."
cargo test -p arunika-ui --lib --no-default-features --features no-engine
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

if (-not $NoRun) {
    Write-Output "[ui-fast] Launching menu_lab (no-engine)..."
    cargo run -p arunika-ui --no-default-features --features no-engine --example menu_lab
    exit $LASTEXITCODE
}
