$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")

cargo build --release --target x86_64-pc-windows-msvc
New-Item -ItemType Directory -Force -Path "target/release" | Out-Null
Copy-Item `
  "target/x86_64-pc-windows-msvc/release/corner-pet.exe" `
  "target/release/corner-pet.exe" `
  -Force
cargo packager --release --formats nsis

Write-Host "Windows package is in dist/"

