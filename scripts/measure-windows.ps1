$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")

cargo build --release
$process = Start-Process `
  -FilePath "target/release/corner-pet.exe" `
  -PassThru

try {
  Start-Sleep -Seconds 60
  $process.Refresh()
  $rssMb = [math]::Round($process.WorkingSet64 / 1MB, 1)
  $cpuSeconds = [math]::Round($process.TotalProcessorTime.TotalSeconds, 2)
  $averageCpu = [math]::Round(($cpuSeconds / 60) * 100, 1)
  Write-Host "RSS: $rssMb MB"
  Write-Host "Average CPU: $averageCpu% ($cpuSeconds s total CPU time)"
} finally {
  Stop-Process -Id $process.Id -ErrorAction SilentlyContinue
}
