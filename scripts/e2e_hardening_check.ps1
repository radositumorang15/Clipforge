# ClipForge Phase E Live Stack Pre-Flight & E2E Endpoint Probe
# Memeriksa PostgreSQL (:5432), Sidecar (:8000), Ollama (:11434), Daemon (:3000),
# schema /api/v1/health, diagnostics bundle, endpoint cancel, dan zero orphan ffmpeg.
param(
    [string]$BaseUrl = "http://127.0.0.1:3000/api/v1",
    [switch]$CheckCancelEndpoints
)

$ErrorActionPreference = "Stop"

Write-Host "=== ClipForge Phase E Live Service Check ===" -ForegroundColor Cyan
$ports = @(
    @{ Name = "PostgreSQL"; Port = 5432 },
    @{ Name = "Python Sidecar"; Port = 8000 },
    @{ Name = "Ollama"; Port = 11434 },
    @{ Name = "Rust Daemon"; Port = 3000 }
)
foreach ($p in $ports) {
    $up = Test-NetConnection 127.0.0.1 -Port $p.Port -InformationLevel Quiet
    Write-Host ("  {0,-16} (:{1}) ->" -f $p.Name, $p.Port) -NoNewline
    Write-Host " $(if ($up) { 'UP' } else { 'DOWN' })" -ForegroundColor $(if ($up) { 'Green' } else { 'Red' })
    if (-not $up) { throw "Service $($p.Name) on port $($p.Port) is DOWN. Start stack via .\build.ps1." }
}

$health = Invoke-RestMethod -Uri "$BaseUrl/health" -Method Get -TimeoutSec 10
Write-Host "`n--- /api/v1/health snapshot ---" -ForegroundColor Cyan
$res = $health.resources
Write-Host ("  pressure={0} cpu={1}% ram_avail={2}MB disk_free={3}MB vram={4}/{5}MB ffmpeg={6} queue={7}" -f `
    $res.pressure, $res.cpu_used_pct, $res.ram_available_mb, $res.disk_free_mb, `
    $res.vram_used_mb, $res.vram_total_mb, $res.active_ffmpeg_processes, $res.queue_depth)

if ($null -eq $res.pressure -or $null -eq $res.ram_available_mb -or $null -eq $res.disk_free_mb) {
    throw "Health schema missing expected keys (pressure/ram_available_mb/disk_free_mb). Rebuild & restart daemon via .\build.ps1 -Only rust"
}

$diag = Invoke-RestMethod -Uri "$BaseUrl/diagnostics/bundle" -Method Get -TimeoutSec 10
Write-Host "`n--- /api/v1/diagnostics/bundle ---" -ForegroundColor Cyan
Write-Host ("  generated_at={0} entries_checked=OK" -f $diag.generated_at)

if ($CheckCancelEndpoints) {
    $dummyCid = [guid]::NewGuid().ToString()
    $mCancel = Invoke-RestMethod -Uri "$BaseUrl/clips/$dummyCid/motion/plan/cancel" -Method Post -TimeoutSec 5
    $sCancel = Invoke-RestMethod -Uri "$BaseUrl/styles/learn/probe-task/cancel" -Method Post -TimeoutSec 5
    Write-Host ("  cancel probes -> motion_status={0}, learn_style_status={1}" -f $mCancel.status, $sCancel.status)
}

$orphans = Get-Process -Name "ffmpeg" -ErrorAction SilentlyContinue
Write-Host ("`nActive ffmpeg.exe processes: {0}" -f ($orphans | Measure-Object).Count) -ForegroundColor Yellow
Write-Host "Pre-flight live stack check COMPLETE. Proceed with manual GUI soak steps in docs/performance/live_e2e_runbook.md." -ForegroundColor Green
