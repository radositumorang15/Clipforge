# ============================================================================
# ClipForge - build.ps1
# Script untuk build, restart, dan manajemen semua service ClipForge
# ============================================================================
#
# USAGE:
#   .\build.ps1                    # Build & restart semua service
#   .\build.ps1 -SkipBuild        # Restart tanpa rebuild Rust
#   .\build.ps1 -Only rust        # Hanya restart Rust daemon
#   .\build.ps1 -Only sidecar     # Hanya restart Python ML sidecar
#   .\build.ps1 -Only ollama      # Hanya restart Ollama
#   .\build.ps1 -Only flutter     # Hanya rebuild Flutter app
#   .\build.ps1 -Stop             # Hentikan semua service
#   .\build.ps1 -Status           # Cek status semua service
#   .\build.ps1 -Clean            # Clean build artifacts lalu build ulang
#   .\scripts\doctor.ps1          # Cek kelengkapan lingkungan (PC baru / beda GPU)
#
# ============================================================================

param(
    [switch]$SkipBuild,
    [switch]$Stop,
    [switch]$Status,
    [switch]$Clean,
    [switch]$BuildApp,
    [switch]$RunApp,
    [ValidateSet("rust", "sidecar", "ollama", "flutter", "monitor", "postgres")]
    [string]$Only = ""
)

# --- Konfigurasi -----------------------------------------------------------
$ROOT_DIR       = $PSScriptRoot
$FLUTTER_DIR    = if (Test-Path "$ROOT_DIR\app") { "$ROOT_DIR\app" } else { "D:\flutterproject\clipforge_app" }
$SIDECAR_DIR    = "$ROOT_DIR\sidecar"
$LOG_DIR        = "$ROOT_DIR\logs"
$OLLAMA_EXE     = if (Get-Command ollama -ErrorAction SilentlyContinue) { (Get-Command ollama).Source } else { "ollama" }

$RUST_PORT      = 3000
$SIDECAR_PORT   = 8000
$OLLAMA_PORT    = 11434

$OLLAMA_MODEL   = "qwen2.5:1.5b"

# --- Output Helpers --------------------------------------------------------
function Write-Header($msg) {
    Write-Host ""
    Write-Host "================================================================" -ForegroundColor Cyan
    Write-Host "  $msg" -ForegroundColor Cyan
    Write-Host "================================================================" -ForegroundColor Cyan
}

function Write-Step($step, $msg) {
    Write-Host "  [$step] " -ForegroundColor Yellow -NoNewline
    Write-Host $msg
}

function Write-Ok($msg) {
    Write-Host "  [OK]   " -ForegroundColor Green -NoNewline
    Write-Host $msg
}

function Write-Fail($msg) {
    Write-Host "  [FAIL] " -ForegroundColor Red -NoNewline
    Write-Host $msg
}

function Write-Info($msg) {
    Write-Host "  [INFO] " -ForegroundColor DarkGray -NoNewline
    Write-Host $msg
}

function Write-Warn($msg) {
    Write-Host "  [WARN] " -ForegroundColor Yellow -NoNewline
    Write-Host $msg
}

# --- Pastikan folder log ada ------------------------------------------------
if (-not (Test-Path $LOG_DIR)) {
    New-Item -ItemType Directory -Path $LOG_DIR -Force | Out-Null
}

# --- Test Port --------------------------------------------------------------
function Test-Port($port) {
    try {
        $tcp = New-Object System.Net.Sockets.TcpClient
        $tcp.Connect("127.0.0.1", $port)
        $tcp.Close()
        return $true
    } catch {
        return $false
    }
}

# --- Wait sampai port terbuka -----------------------------------------------
function Wait-ForPort($port, $serviceName, $timeoutSec = 60, $process = $null) {
    Write-Info "Menunggu $serviceName di port $port..."
    $elapsed = 0
    while ($elapsed -lt $timeoutSec) {
        if (Test-Port $port) {
            Write-Ok "$serviceName aktif di port $port (${elapsed}s)"
            return $true
        }
        if ($process -and $process.HasExited) {
            Write-Fail "$serviceName berhenti/crash sebelum port $port terbuka (ExitCode: $($process.ExitCode))!"
            $errLog = "$LOG_DIR\rust_daemon_err.log"
            if (Test-Path $errLog) {
                Get-Content $errLog -Tail 5 | ForEach-Object { Write-Warn "  $_" }
            }
            return $false
        }
        Start-Sleep -Seconds 2
        $elapsed += 2
    }
    Write-Fail "$serviceName GAGAL start setelah ${timeoutSec}s"
    return $false
}

# --- Kill proses di port tertentu -------------------------------------------
function Stop-ServiceOnPort($port, $serviceName) {
    $matchedPids = netstat -ano | Select-String "LISTENING" |
        Select-String ":$port\s" |
        ForEach-Object { ($_ -split '\s+')[-1] } |
        Sort-Object -Unique

    if ($matchedPids) {
        foreach ($p in $matchedPids) {
            try {
                $proc = Get-Process -Id $p -ErrorAction SilentlyContinue
                if ($proc) {
                    Write-Info "Menghentikan $serviceName (PID: $p - $($proc.ProcessName))..."
                    Stop-Process -Id $p -Force -ErrorAction SilentlyContinue
                }
            } catch {}
        }
        Start-Sleep -Seconds 2
        Write-Ok "$serviceName dihentikan"
    } else {
        Write-Info "$serviceName tidak sedang berjalan"
    }
}

# --- GPU Info ---------------------------------------------------------------
function Get-GpuInfo {
    try {
        $gpu = & nvidia-smi --query-gpu=name,memory.used,memory.total,temperature.gpu --format=csv,noheader,nounits 2>$null
        if ($gpu) {
            $parts = $gpu -split ","
            $name  = $parts[0].Trim()
            $used  = $parts[1].Trim()
            $total = $parts[2].Trim()
            $temp  = $parts[3].Trim()
            return @{ Name=$name; Used=$used; Total=$total; Temp=$temp }
        }
    } catch {}
    return $null
}

# ============================================================================
# STATUS - Cek status semua service
# ============================================================================
function Show-Status {
    Write-Header "ClipForge - Status Layanan"
    $timestamp = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
    Write-Host "  Waktu: $timestamp" -ForegroundColor DarkGray
    Write-Host ""

    # 1. Rust Daemon
    Write-Step "1/5" "Rust Backend Daemon (Port $RUST_PORT)"
    if (Test-Port $RUST_PORT) {
        try {
            $resp = Invoke-RestMethod -Uri "http://127.0.0.1:$RUST_PORT/api/v1/health" -TimeoutSec 5 -ErrorAction Stop
            $jsonStr = $resp | ConvertTo-Json -Compress
            Write-Ok "ONLINE - $jsonStr"
        } catch {
            Write-Warn "Port terbuka tapi health check gagal"
        }
    } else {
        Write-Fail "OFFLINE"
    }

    # 2. Python ML Sidecar
    Write-Step "2/5" "Python ML Sidecar (Port $SIDECAR_PORT)"
    if (Test-Port $SIDECAR_PORT) {
        try {
            $resp = Invoke-RestMethod -Uri "http://127.0.0.1:$SIDECAR_PORT/v1/health" -TimeoutSec 5 -ErrorAction Stop
            Write-Ok "ONLINE - Whisper: $($resp.whisper_ready)"
        } catch {
            Write-Warn "Port terbuka tapi health check gagal"
        }
    } else {
        Write-Fail "OFFLINE"
    }

    # 3. Ollama
    Write-Step "3/5" "Ollama LLM Engine (Port $OLLAMA_PORT)"
    if (Test-Port $OLLAMA_PORT) {
        try {
            $tags = Invoke-RestMethod -Uri "http://127.0.0.1:$OLLAMA_PORT/api/tags" -TimeoutSec 5 -ErrorAction Stop
            $models = ($tags.models | ForEach-Object { $_.name }) -join ", "
            Write-Ok "ONLINE - Models: $models"
        } catch {
            Write-Warn "Port terbuka tapi API gagal"
        }
    } else {
        Write-Fail "OFFLINE"
    }

    # 4. PostgreSQL
    Write-Step "4/5" "PostgreSQL Database (Port 5432)"
    if (Test-Port 5432) {
        Write-Ok "ONLINE"
    } else {
        Write-Fail "OFFLINE"
    }

    # 5. GPU
    Write-Step "5/5" "GPU NVIDIA"
    $gpu = Get-GpuInfo
    if ($gpu) {
        Write-Ok "$($gpu.Name) - VRAM: $($gpu.Used)MB / $($gpu.Total)MB - Suhu: $($gpu.Temp) C"
    } else {
        Write-Warn "nvidia-smi tidak tersedia"
    }

    Write-Host ""
}

# ============================================================================
# STOP - Hentikan semua service
# ============================================================================
function Stop-AllServices {
    Write-Header "ClipForge - Menghentikan Semua Service"

    Stop-ServiceOnPort $RUST_PORT    "Rust Daemon"
    Stop-ServiceOnPort $SIDECAR_PORT "Python ML Sidecar"

    # Monitor script
    $monitors = Get-Process -Name "powershell", "pwsh" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -like "*monitor_tasks*" }
    foreach ($m in $monitors) {
        Write-Info "Menghentikan Monitor (PID: $($m.Id))..."
        Stop-Process -Id $m.Id -Force -ErrorAction SilentlyContinue
    }

    Write-Ok "Semua service dihentikan"
}

# ============================================================================
# START INDIVIDUAL SERVICES
# ============================================================================

function Start-PostgreSQL {
    Write-Step "PG " "Memeriksa PostgreSQL Database..."

    if (Test-Port 5432) {
        Write-Ok "PostgreSQL sudah aktif di port 5432"
        return
    }

    $pgCtl = "D:\PostgreSQL\pgsql\bin\pg_ctl.exe"
    $pgData = "D:\PostgreSQL\data"
    $pgLog = "$LOG_DIR\postgres.log"

    if ((Test-Path $pgCtl) -and (Test-Path $pgData)) {
        Write-Info "Memulai PostgreSQL server (D:\PostgreSQL)..."
        Start-Process -FilePath $pgCtl `
            -ArgumentList "start -D `"$pgData`" -l `"$pgLog`"" `
            -WindowStyle Hidden
        Wait-ForPort 5432 "PostgreSQL" 20
    } elseif (Get-Command docker -ErrorAction SilentlyContinue) {
        Write-Info "Memulai PostgreSQL via Docker..."
        & docker compose -f "$ROOT_DIR\deploy\docker-compose.yml" up -d postgres
        Wait-ForPort 5432 "PostgreSQL" 30
    } else {
        Write-Warn "PostgreSQL tidak aktif dan biner tidak ditemukan di D:\PostgreSQL."
    }
}

function Start-Ollama {
    Write-Step "OLL" "Memeriksa Ollama..."

    if (Test-Port $OLLAMA_PORT) {
        Write-Ok "Ollama sudah aktif di port $OLLAMA_PORT"
    } else {
        Write-Info "Memulai Ollama server..."
        Start-Process -FilePath $OLLAMA_EXE -ArgumentList "serve" `
            -WindowStyle Hidden `
            -RedirectStandardOutput "$LOG_DIR\ollama_stdout.log" `
            -RedirectStandardError  "$LOG_DIR\ollama_stderr.log"
        Wait-ForPort $OLLAMA_PORT "Ollama" 30
    }

    # Pastikan model tersedia
    Write-Info "Memeriksa ketersediaan model Ollama..."
    try {
        $tags = Invoke-RestMethod -Uri "http://127.0.0.1:$OLLAMA_PORT/api/tags" -TimeoutSec 10
        $availableModels = @($tags.models | ForEach-Object { $_.name })

        # 1. Cek apakah model default ($OLLAMA_MODEL) ada
        $hasTarget = $availableModels | Where-Object { $_ -like "$OLLAMA_MODEL*" }
        if ($hasTarget) {
            Write-Ok "Model terkonfigurasi tersedia: $OLLAMA_MODEL"
        } elseif ($availableModels.Count -gt 0) {
            # 2. Jika model default belum ada tapi ada model lain di Ollama, alihkan ke model yang sudah ada
            $chosenModel = $availableModels[0]
            Write-Ok "Model '$OLLAMA_MODEL' belum ada. Beralih ke model lokal yang tersedia: $chosenModel"
            $script:OLLAMA_MODEL = $chosenModel
        } else {
            # 3. Jika belum ada model sama sekali di Ollama, baru unduh model default
            Write-Warn "Belum ada model sama sekali di Ollama. Mengunduh $OLLAMA_MODEL..."
            & $OLLAMA_EXE pull $OLLAMA_MODEL
        }
        $env:CLIPFORGE_OLLAMA_MODEL = $script:OLLAMA_MODEL
    } catch {
        Write-Fail "Gagal cek model Ollama: $_"
    }
}

function Start-Sidecar {
    Write-Step "PY " "Memulai Python ML Sidecar..."

    Stop-ServiceOnPort $SIDECAR_PORT "Python Sidecar (lama)"

    $logFile = "$LOG_DIR\sidecar.log"
    $env:PYTHONUNBUFFERED = "1"

    Start-Process -FilePath "python" `
        -ArgumentList "-m", "uvicorn", "sidecar.main:app", "--host", "127.0.0.1", "--port", "$SIDECAR_PORT" `
        -WorkingDirectory $ROOT_DIR `
        -WindowStyle Hidden `
        -RedirectStandardOutput "$logFile" `
        -RedirectStandardError  "$LOG_DIR\sidecar_err.log"

    Wait-ForPort $SIDECAR_PORT "Python ML Sidecar" 30
}

function Start-RustDaemon {
    Write-Step "RS " "Memulai Rust Backend Daemon..."

    Stop-ServiceOnPort $RUST_PORT "Rust Daemon (lama)"

    $logFile = "$LOG_DIR\rust_daemon.log"

    $binPath = if (Test-Path "$ROOT_DIR\target\release\clipforge-daemon.exe") {
        "$ROOT_DIR\target\release\clipforge-daemon.exe"
    } elseif (Test-Path "$ROOT_DIR\target\debug\clipforge-daemon.exe") {
        "$ROOT_DIR\target\debug\clipforge-daemon.exe"
    } else {
        "cargo"
    }

    $argList = if ($binPath -eq "cargo") {
        @("run", "-p", "clipforge-daemon", "--", "serve")
    } else {
        @("serve")
    }

    if ($OLLAMA_MODEL) {
        $env:CLIPFORGE_OLLAMA_MODEL = $OLLAMA_MODEL
    }

    $proc = Start-Process -FilePath $binPath `
        -ArgumentList $argList `
        -WorkingDirectory $ROOT_DIR `
        -WindowStyle Hidden `
        -RedirectStandardOutput "$logFile" `
        -RedirectStandardError  "$LOG_DIR\rust_daemon_err.log" `
        -PassThru

    Wait-ForPort $RUST_PORT "Rust Daemon" 30 $proc
}

function Start-Monitor {
    Write-Step "MON" "Memulai Monitor Script..."

    # Kill monitor lama
    $monitors = Get-Process -Name "powershell", "pwsh" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -like "*monitor_tasks*" }
    foreach ($m in $monitors) {
        Stop-Process -Id $m.Id -Force -ErrorAction SilentlyContinue
    }

    Start-Process -FilePath "powershell" `
        -ArgumentList "-ExecutionPolicy", "Bypass", "-File", "$ROOT_DIR\scripts\monitor_tasks.ps1", "-IntervalSeconds", "60" `
        -WorkingDirectory $ROOT_DIR `
        -WindowStyle Hidden

    Write-Ok "Monitor berjalan (log: $LOG_DIR\services_monitor.log)"
}

# ============================================================================
# BUILD
# ============================================================================

function Build-Rust {
    Write-Step "BLD" "Membangun Rust workspace..."

    Set-Location $ROOT_DIR

    # Hentikan daemon lama jika sedang berjalan agar file biner target/release tidak terkunci
    Get-Process -Name "clipforge-daemon" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300

    if ($Clean) {
        Write-Info "Membersihkan build artifacts..."
        & cargo clean 2>&1 | Out-Null
    }

    Write-Info "cargo build --release ..."
    $buildResult = & cargo build --release 2>&1
    if ($LASTEXITCODE -ne 0) {
        Write-Fail "Rust build GAGAL!"
        $buildResult | Write-Host -ForegroundColor Red
        return $false
    }
    Write-Ok "Rust build berhasil"

    Write-Info "cargo clippy -- -D warnings ..."
    $clippyResult = & cargo clippy -- -D warnings 2>&1
    if ($LASTEXITCODE -ne 0) {
        Write-Warn "Clippy warnings ditemukan (bukan fatal)"
    } else {
        Write-Ok "Clippy clean - 0 warnings"
    }

    return $true
}

function Build-Flutter {
    Write-Step "FLT" "Membangun Flutter app..."

    if (-not (Test-Path $FLUTTER_DIR)) {
        Write-Fail "Flutter project tidak ditemukan di $FLUTTER_DIR"
        return $false
    }

    Set-Location $FLUTTER_DIR

    Write-Info "flutter pub get..."
    & flutter pub get 2>&1 | Out-Null

    Write-Info "flutter analyze..."
    $analyzeResult = & flutter analyze 2>&1
    if ($LASTEXITCODE -ne 0) {
        Write-Warn "Flutter analyze menemukan issue"
        $analyzeResult | Select-Object -Last 5 | Write-Host -ForegroundColor Yellow
    } else {
        Write-Ok "Flutter analyze - 0 issues"
    }

    if ($BuildApp) {
        Write-Info "Menghentikan instance clipforge_app lama..."
        Get-Process clipforge_app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 1
        Write-Info "Membangun binary Windows (flutter build windows)..."
        & flutter build windows
        if ($LASTEXITCODE -eq 0) {
            Write-Ok "Flutter Windows build berhasil!"
        } else {
            Write-Fail "Flutter Windows build gagal!"
        }
    }

    if ($RunApp) {
        Write-Info "Menghentikan instance clipforge_app lama..."
        Get-Process clipforge_app -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 1
        Write-Info "Memulai Flutter Windows app..."
        $flutterExe = if (Get-Command flutter.bat -ErrorAction SilentlyContinue) { (Get-Command flutter.bat).Source } else { "flutter.bat" }
        Start-Process -FilePath "cmd.exe" -ArgumentList "/c `"$flutterExe`" run -d windows" -WorkingDirectory $FLUTTER_DIR
    }

    return $true
}

function Sync-ProjectData {
    # app/assets dan workspace/ tidak di-track git: isi dari salinan yang di-track agar PC hasil clone identik.
    Write-Step "SYN" "Sinkronisasi aset & gaya bawaan..."
    if (Test-Path "$ROOT_DIR\assets") {
        & robocopy "$ROOT_DIR\assets" "$FLUTTER_DIR\assets" /MIR /NJH /NJS /NFL /NDL /NP | Out-Null
        if ($LASTEXITCODE -lt 8) { Write-Ok "assets\ -> app\assets\ tersinkron" } else { Write-Fail "Gagal menyalin assets ke app\assets (robocopy $LASTEXITCODE)" }
    }
    if (Test-Path "$ROOT_DIR\seed\styles") {
        # /XO: salin bila seed lebih baru ATAU belum ada. Jangan timpa bila workspace lebih baru
        # (edit lokal user). Tanpa /XN+/XC — update seed (Poins, dll.) harus sampai ke workspace.
        & robocopy "$ROOT_DIR\seed\styles" "$ROOT_DIR\workspace\styles" *.json /XO /NJH /NJS /NFL /NDL /NP | Out-Null
        if ($LASTEXITCODE -lt 8) { Write-Ok "seed\styles\ -> workspace\styles\ (baru / seed lebih baru)" } else { Write-Fail "Gagal menyalin gaya (robocopy $LASTEXITCODE)" }
    }
    $global:LASTEXITCODE = 0
}

# ============================================================================
# MAIN - Alur Utama
# ============================================================================

$startTime = Get-Date

Write-Host ""
Write-Host "================================================================" -ForegroundColor Magenta
Write-Host "       ClipForge - Build & Service Manager                      " -ForegroundColor Magenta
Write-Host "================================================================" -ForegroundColor Magenta
Write-Host ""

# --- Mode: Status ---
if ($Status) {
    Show-Status
    exit 0
}

# --- Mode: Stop ---
if ($Stop) {
    Stop-AllServices
    exit 0
}

Sync-ProjectData

# --- Mode: Only (satu service) ---
if ($Only -ne "") {
    switch ($Only) {
        "postgres" {
            Start-PostgreSQL
        }
        "rust" {
            if (-not $SkipBuild) { Build-Rust }
            Start-RustDaemon
        }
        "sidecar" {
            Start-Sidecar
        }
        "ollama" {
            Start-Ollama
        }
        "flutter" {
            Build-Flutter
        }
        "monitor" {
            Start-Monitor
        }
    }
    Write-Host ""
    Show-Status
    exit 0
}

# --- Mode: Full Build & Restart ---
Write-Header "Fase 1: Build"

if (-not $SkipBuild) {
    $rustOk = Build-Rust
    if (-not $rustOk) {
        Write-Fail "Build Rust gagal, tidak melanjutkan start service."
        exit 1
    }
} else {
    Write-Info "Build di-skip (flag -SkipBuild)"
}

Build-Flutter

Write-Header "Fase 2: Menghentikan Service Lama"
Stop-ServiceOnPort $RUST_PORT    "Rust Daemon"
Stop-ServiceOnPort $SIDECAR_PORT "Python ML Sidecar"

Write-Header "Fase 3: Memulai Semua Service"

# Urutan start: PostgreSQL -> Ollama -> Sidecar -> Rust Daemon -> Monitor
Start-PostgreSQL
Start-Ollama
Start-Sidecar
Start-RustDaemon
Start-Monitor

Write-Header "Fase 4: Verifikasi"
Show-Status

# --- Ringkasan ---------------------------------------------------------------
$elapsed = (Get-Date) - $startTime
Write-Host ""
Write-Host "================================================================" -ForegroundColor Green
Write-Host "  Selesai dalam $([math]::Round($elapsed.TotalSeconds))s" -ForegroundColor Green
Write-Host ""
Write-Host "  Log Service:" -ForegroundColor DarkGray
Write-Host "     Rust Daemon   : $LOG_DIR\rust_daemon.log" -ForegroundColor DarkGray
Write-Host "     Python Sidecar: $LOG_DIR\sidecar.log" -ForegroundColor DarkGray
Write-Host "     Ollama        : $LOG_DIR\ollama_stdout.log" -ForegroundColor DarkGray
Write-Host "     Monitor       : $LOG_DIR\services_monitor.log" -ForegroundColor DarkGray
Write-Host ""
Write-Host "  Gunakan: .\build.ps1 -Status   untuk cek status" -ForegroundColor Cyan
Write-Host "           .\build.ps1 -Stop     untuk hentikan semua" -ForegroundColor Cyan
Write-Host "================================================================" -ForegroundColor Green
Write-Host ""
