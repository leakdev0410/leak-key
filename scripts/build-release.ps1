$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
try {
    Write-Host "[1/5] Stopping any running leak-key.exe..."
    Stop-Process -Name "leak-key" -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300

    Write-Host "[2/5] Building leak-key-cli and generating multi-res assets/leak-key.ico..."
    cargo build --release --offline -p app --bin leak-key-cli
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    .\target\release\leak-key-cli.exe --gen-icon assets\leak-key.ico
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[3/5] Building release leak-key.exe with embedded icon and metadata..."
    cargo build --release --offline -p app
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[4/5] Building standalone leak-key-setup.exe..."
    $env:LEAK_KEY_PAYLOAD_PATH = (Resolve-Path "target\release\leak-key.exe").Path
    cargo build --release --offline -p installer
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[5/5] Collecting artifacts into dist\..."
    New-Item -ItemType Directory -Force -Path "dist" | Out-Null
    Copy-Item "target\release\leak-key.exe" "dist\leak-key.exe" -Force
    Copy-Item "target\release\leak-key-cli.exe" "dist\leak-key-cli.exe" -Force
    Copy-Item "target\release\leak-key-setup.exe" "dist\leak-key-setup.exe" -Force

    Get-Item dist\leak-key-setup.exe, dist\leak-key.exe, dist\leak-key-cli.exe | Select-Object Name, Length
} finally {
    Remove-Item Env:LEAK_KEY_PAYLOAD_PATH -ErrorAction SilentlyContinue
    Pop-Location
}
