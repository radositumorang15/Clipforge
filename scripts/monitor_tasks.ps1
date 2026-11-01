# Script pemantau status berkala untuk 3 layanan latar belakang ClipForge:
# 1. Rust Daemon & API Server (Port 3000)
# 2. Python ML Sidecar Whisper (Port 8000)
# 3. Ollama LLM Model Downloader (Port 11434)
# Serta mencatat penggunaan GPU NVIDIA GTX 1650 Ti.

param(
    [int]$IntervalSeconds = 30,
    [switch]$RunOnce
)

$LogFile = "D:\flutterproject\Clipforge\logs\services_monitor.log"
$OllamaBlobsDir = "$env:USERPROFILE\.ollama\models\blobs"

function Get-Timestamp {
    return (Get-Date).ToString("yyyy-MM-dd HH:mm:ss")
}

function Write-MonitorLog {
    param([string]$Message)
    $ts = Get-Timestamp
    $line = "[$ts] $Message"
    Write-Output $line
    Add-Content -Path $LogFile -Value $line -Encoding UTF8
}

Write-MonitorLog "================================================================================"
Write-MonitorLog "              CLIPFORGE BACKGROUND SERVICES MONITOR STARTED                     "
Write-MonitorLog "================================================================================"

do {
    $ts = Get-Timestamp
    Write-MonitorLog "--- Pemeriksaan Status Layanan ($ts) ---"

    # 1. Cek Rust Backend Daemon (Port 3000)
    try {
        $rustRes = Invoke-RestMethod -Uri "http://127.0.0.1:3000/api/v1/health" -Method Get -TimeoutSec 3 -ErrorAction Stop
        $rustStatus = "ONLINE (Service: $($rustRes.service), Status: $($rustRes.status), Version: $($rustRes.version))"
    } catch {
        $rustStatus = "OFFLINE ($($_.Exception.Message))"
    }
    Write-MonitorLog "[1/3] Rust Backend Daemon (Port 3000) : $rustStatus"

    # 2. Cek Python ML Sidecar (Port 8000)
    try {
        $sidecarRes = Invoke-RestMethod -Uri "http://127.0.0.1:8000/v1/health" -Method Get -TimeoutSec 3 -ErrorAction Stop
        $sidecarStatus = "ONLINE (Status: $($sidecarRes.status), Whisper: Ready)"
    } catch {
        $sidecarStatus = "OFFLINE ($($_.Exception.Message))"
    }
    Write-MonitorLog "[2/3] Python ML Sidecar (Port 8000)   : $sidecarStatus"

    # 3. Cek Ollama Daemon & Progress Download Model (Port 11434)
    try {
        $ollamaTags = Invoke-RestMethod -Uri "http://127.0.0.1:11434/api/tags" -Method Get -TimeoutSec 3 -ErrorAction Stop
        $modelNames = ($ollamaTags.models | ForEach-Object { $_.name }) -join ", "
        if (-not $modelNames) { $modelNames = "Sedang proses download..." }
        
        # Hitung ukuran unduhan di folder blobs
        $blobsSizeMB = 0
        if (Test-Path $OllamaBlobsDir) {
            $bytes = (Get-ChildItem -Path $OllamaBlobsDir -Recurse -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
            if ($bytes) {
                $blobsSizeMB = [math]::Round($bytes / 1MB, 2)
            }
        }
        $ollamaStatus = "ONLINE (Models: $modelNames | Cache Unduhan: ${blobsSizeMB} MB)"
    } catch {
        $ollamaStatus = "OFFLINE ($($_.Exception.Message))"
    }
    Write-MonitorLog "[3/3] Ollama Engine (Port 11434)      : $ollamaStatus"

    # 4. Status GPU & VRAM NVIDIA
    try {
        $gpuInfo = (nvidia-smi --query-gpu=name,memory.used,memory.total,temperature.gpu --format=csv,noheader,nounits 2>$null)
        if ($gpuInfo) {
            $parts = $gpuInfo.Split(",")
            $name = $parts[0].Trim()
            $used = $parts[1].Trim()
            $total = $parts[2].Trim()
            $temp = $parts[3].Trim()
            Write-MonitorLog "[GPU] Hardware: $name | VRAM: ${used}MB / ${total}MB | Suhu: ${temp}°C"
        }
    } catch {}

    Write-MonitorLog "--------------------------------------------------------------------------------"

    if ($RunOnce) {
        break
    }

    Start-Sleep -Seconds $IntervalSeconds
} while ($true)

