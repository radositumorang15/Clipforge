# ============================================================================
# ClipForge - Cloudflare Tunnel Starter
# Membuka akses backend ClipForge (port 3000) ke internet publik via Cloudflare Tunnel
# ============================================================================

param(
    [switch]$Stop,
    [switch]$Status
)

$rootDir = $PSScriptRoot
$cloudflaredExe = "$rootDir\tools\cloudflared.exe"
$logFile = "$rootDir\logs\tunnel.log"

if (-not (Test-Path "$rootDir\logs")) {
    New-Item -ItemType Directory -Path "$rootDir\logs" -Force | Out-Null
}

if ($Stop) {
    Write-Host "Menghentikan Cloudflare Tunnel..." -ForegroundColor Yellow
    Get-Process cloudflared -ErrorAction SilentlyContinue | Stop-Process -Force
    Write-Host "Cloudflare Tunnel berhasil dihentikan." -ForegroundColor Green
    exit 0
}

if ($Status) {
    $proc = Get-Process cloudflared -ErrorAction SilentlyContinue
    if ($proc) {
        Write-Host "Cloudflare Tunnel AKTIF (PID: $($proc.Id))" -ForegroundColor Green
        if (Test-Path $logFile) {
            $url = Get-Content $logFile | Select-String "https://.*\.trycloudflare\.com" | Select-Object -Last 1
            if ($url) {
                Write-Host "URL: $url" -ForegroundColor Cyan
            }
        }
    } else {
        Write-Host "Cloudflare Tunnel TIDAK AKTIF." -ForegroundColor Red
    }
    exit 0
}

# Hentikan tunnel lama jika ada
Get-Process cloudflared -ErrorAction SilentlyContinue | Stop-Process -Force

if (-not (Test-Path $cloudflaredExe)) {
    Write-Host "Mengunduh cloudflared.exe..." -ForegroundColor Yellow
    New-Item -ItemType Directory -Path "$rootDir\tools" -Force | Out-Null
    Invoke-WebRequest -Uri "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe" -OutFile $cloudflaredExe -UseBasicParsing
}

Write-Host "Memulai Cloudflare Tunnel ke http://127.0.0.1:3000..." -ForegroundColor Cyan

# Hapus log lama
if (Test-Path $logFile) { Remove-Item $logFile -Force }

# Jalankan cloudflared
$proc = Start-Process -FilePath $cloudflaredExe -ArgumentList @("tunnel", "--url", "http://127.0.0.1:3000") -RedirectStandardError $logFile -PassThru -WindowStyle Hidden

Write-Host "Menunggu URL publik dari Cloudflare (sekitar 5-10 detik)..." -ForegroundColor Yellow

$tunnelUrl = $null
for ($i = 0; $i -lt 30; $i++) {
    Start-Sleep -Seconds 1
    if (Test-Path $logFile) {
        $match = Get-Content $logFile | Select-String -Pattern "https://([a-zA-Z0-9\-]+)\.trycloudflare\.com"
        if ($match) {
            $tunnelUrl = $match.Matches[0].Value
            break
        }
    }
}

if ($tunnelUrl) {
    $apiUrl = "$tunnelUrl/api/v1"
    Write-Host ""
    Write-Host "================================================================" -ForegroundColor Green
    Write-Host "  CLOUDFLARE TUNNEL BERHASIL AKTIF!" -ForegroundColor Green
    Write-Host "================================================================" -ForegroundColor Green
    Write-Host "  URL Publik     : $tunnelUrl" -ForegroundColor Cyan
    Write-Host "  API Endpoint   : $apiUrl" -ForegroundColor Yellow
    Write-Host "================================================================" -ForegroundColor Green
    Write-Host ""

    # Perbarui file .env
    $envContent = @"
# ClipForge Flutter Environment Configuration
API_BASE_URL=$apiUrl
PUBLIC_TUNNEL_URL=$tunnelUrl
LOCAL_API_URL=http://127.0.0.1:3000/api/v1
"@
    Set-Content -Path "$rootDir\.env" -Value $envContent -Force
    if (Test-Path "$rootDir\app") { Set-Content -Path "$rootDir\app\.env" -Value $envContent -Force }
    if (Test-Path "D:\flutterproject\clipforge_app") { Set-Content -Path "D:\flutterproject\clipforge_app\.env" -Value $envContent -Force }

    # Perbarui api_client.dart
    $clientFiles = @(
        "D:\flutterproject\clipforge_app\lib\core\network\api_client.dart",
        "$rootDir\app\lib\core\network\api_client.dart"
    )
    foreach ($file in $clientFiles) {
        if (Test-Path $file) {
            $content = Get-Content $file -Raw
            $updated = $content -replace "defaultValue: 'https?://[^']+/api/v1'", "defaultValue: '$apiUrl'"
            Set-Content -Path $file -Value $updated -NoNewline -Force
        }
    }

    Write-Host "Konfigurasi Flutter telah disinkronkan ke URL tunnel publik." -ForegroundColor Green
    Write-Host "Anda sekarang dapat membuka aplikasi Flutter di perangkat lain (HP Android / PC lain)." -ForegroundColor Cyan
} else {
    Write-Host "Gagal memperoleh URL publik Cloudflare. Periksa log di $logFile" -ForegroundColor Red
}

