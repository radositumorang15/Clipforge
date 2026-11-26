# ClipForge Phase F Dual-Device Hardware Validation Benchmark
# Memisahkan hasil secara ketat antara PRIMARY (i5-10300H + GTX 1650 Ti 4GB) dan SECONDARY (i9-12900 + RTX 3060 12GB).
param(
    [switch]$WriteReport
)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent

$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name).Trim()
$ramBytes = (Get-CimInstance Win32_ComputerSystem | Select-Object -ExpandProperty TotalPhysicalMemory)
$ramGb = [math]::Round($ramBytes / 1GB, 2)
$gpuLine = (& nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv,noheader 2>$null | Select-Object -First 1)
if (-not $gpuLine) {
    $gpuLine = (Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name) -join " + "
}

$tier = if ($gpuLine -match "1650 Ti" -and $cpu -match "10300H") {
    "PRIMARY"
} elseif ($gpuLine -match "3060" -and $cpu -match "12900") {
    "SECONDARY"
} else {
    "OTHER"
}

Write-Host "=== ClipForge Phase F Benchmark [$tier] ===" -ForegroundColor Cyan
Write-Host "CPU: $cpu | RAM: $ramGb GB | GPU: $gpuLine"

Push-Location "$root\app"
$swPerf = [System.Diagnostics.Stopwatch]::StartNew()
& flutter test test/perf/baseline_perf_test.dart --reporter expanded
$perfExit = $LASTEXITCODE
$swPerf.Stop()
Pop-Location
if ($perfExit -ne 0) { throw "baseline_perf_test.dart failed" }

Push-Location $root
$env:CLIPFORGE_WRITE_QUALITY_REPORT = "1"
$swVq = [System.Diagnostics.Stopwatch]::StartNew()
& cargo test -p clipforge-media --test visual_quality_test -- --nocapture
$vqExit = $LASTEXITCODE
$swVq.Stop()
if ($vqExit -ne 0) { throw "visual_quality_test failed" }

$swMat = [System.Diagnostics.Stopwatch]::StartNew()
& cargo test -p clipforge-media media_matrix_tests -- --nocapture
$matExit = $LASTEXITCODE
$swMat.Stop()
Pop-Location
if ($matExit -ne 0) { throw "media_matrix_tests failed" }

Write-Host ("`nCompleted [$tier] in perf={0}ms, vq={1}ms, media_matrix={2}ms" -f `
    $swPerf.ElapsedMilliseconds, $swVq.ElapsedMilliseconds, $swMat.ElapsedMilliseconds) -ForegroundColor Green

if ($WriteReport) {
    $outPath = Join-Path $root "docs\performance\hardware_benchmark_$($tier.ToLower()).md"
    @"
# Hardware Validation Benchmark Run ($tier)

- **Timestamp:** $(Get-Date -Format "o")
- **Classification:** **$tier**
- **CPU:** ``$cpu``
- **RAM:** ``$ramGb GB``
- **GPU:** ``$gpuLine``
- **Flutter Micro-Benchmark (``baseline_perf_test.dart``):** PASS in ``$($swPerf.ElapsedMilliseconds) ms``
- **Visual Quality Matrix (``visual_quality_test``):** PASS in ``$($swVq.ElapsedMilliseconds) ms`` (detail di [visual_quality_report.md](visual_quality_report.md))
- **Media Matrix 720p/1080p/4K + Portrait/Landscape + HEVC/60fps (``media_matrix_tests``):** PASS in ``$($swMat.ElapsedMilliseconds) ms``

> Peringatan PRD: Hasil perangkat SECONDARY tidak boleh digunakan sebagai bukti performa perangkat PRIMARY (`i5-10300H + GTX 1650 Ti 4 GB`).
"@ | Set-Content -Path $outPath -Encoding UTF8
    Write-Host "Saved report: $outPath" -ForegroundColor Cyan
}
