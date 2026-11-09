# ============================================================================
# ClipForge - data_sync.ps1
# Memindahkan data proyek (database + workspace) antar PC lewat git.
#
#   PC sumber : .\scripts\data_sync.ps1 -Export   lalu  git add -A; git commit; git push
#   PC tujuan : git pull                          lalu  .\scripts\data_sync.ps1 -Import
#
# Video unduhan, preview, render, thumbnail & gaya ikut git (video via Git LFS).
# Proxy (workspace\proxies) tidak di-push karena besar; -Import membuatnya ulang dengan
# parameter yang sama seperti pipeline (720p NVENC p1 cq28 / libx264, audio WAV 16 kHz mono).
# ============================================================================
param(
    [switch]$Export,
    [switch]$Import,
    [switch]$SkipProxies
)

$ROOT = Split-Path -Parent $PSScriptRoot
Set-Location $ROOT
$DUMP = "$ROOT\seed\db\clipforge.sql"
$DB_USER = "clipforge"
$DB_NAME = "clipforge"
$env:PGPASSWORD = "clipforge_dev_password"
$PG_BIN = "D:\PostgreSQL\pgsql\bin"

function Ok($m)   { Write-Host "  [OK]   " -ForegroundColor Green -NoNewline; Write-Host $m }
function Info($m) { Write-Host "  [..]   " -ForegroundColor Cyan -NoNewline; Write-Host $m }
function Fail($m) { Write-Host "  [FAIL] " -ForegroundColor Red -NoNewline; Write-Host $m; exit 1 }

function Pg-Tool($name) {
    if (Test-Path "$PG_BIN\$name.exe") { return "$PG_BIN\$name.exe" }
    $c = Get-Command $name -ErrorAction SilentlyContinue
    if ($c) { return $c.Source }
    return $null
}

function Invoke-Psql([string[]]$psqlArgs, [string]$inputFile) {
    $psql = Pg-Tool "psql"
    if ($psql) {
        if ($inputFile) { & $psql -h 127.0.0.1 -U $DB_USER -v ON_ERROR_STOP=1 -q @psqlArgs -f $inputFile }
        else { & $psql -h 127.0.0.1 -U $DB_USER @psqlArgs }
    } elseif (Get-Command docker -ErrorAction SilentlyContinue) {
        if ($inputFile) { Get-Content -Raw -Encoding UTF8 $inputFile | docker compose -f "$ROOT\deploy\docker-compose.yml" exec -T postgres psql -U $DB_USER -v ON_ERROR_STOP=1 -q @psqlArgs }
        else { docker compose -f "$ROOT\deploy\docker-compose.yml" exec -T postgres psql -U $DB_USER @psqlArgs }
    } else { Fail "psql tidak ditemukan (D:\PostgreSQL\pgsql\bin atau Docker)" }
}

if (-not ($Export -or $Import)) {
    Write-Host "Pakai: .\scripts\data_sync.ps1 -Export   (PC sumber)  |  -Import [-SkipProxies]   (PC tujuan)"
    exit 0
}

if (-not (Get-NetTCPConnection -LocalPort 5432 -State Listen -ErrorAction SilentlyContinue)) {
    Info "PostgreSQL belum aktif, menyalakan..."
    & "$ROOT\build.ps1" -Only postgres | Out-Null
}

# --- Export ---------------------------------------------------------------------
if ($Export) {
    New-Item -ItemType Directory -Force (Split-Path $DUMP) | Out-Null
    $pgDump = Pg-Tool "pg_dump"
    if ($pgDump) {
        & $pgDump -h 127.0.0.1 -U $DB_USER -d $DB_NAME --clean --if-exists --no-owner --no-privileges --encoding=UTF8 -f $DUMP
    } else {
        docker compose -f "$ROOT\deploy\docker-compose.yml" exec -T postgres pg_dump -U $DB_USER -d $DB_NAME --clean --if-exists --no-owner --no-privileges --encoding=UTF8 | Set-Content -Encoding UTF8 $DUMP
    }
    if ($LASTEXITCODE -ne 0) { Fail "pg_dump gagal" }
    Ok ("Database diekspor ke seed\db\clipforge.sql ({0:N1} MB)" -f ((Get-Item $DUMP).Length / 1MB))
    Write-Host ""
    Write-Host "  Lanjutkan:  git add -A; git commit -m `"Sinkron data`"; git push" -ForegroundColor Yellow
    exit 0
}

# --- Import ---------------------------------------------------------------------
if (-not (Test-Path $DUMP)) { Fail "seed\db\clipforge.sql tidak ada. Jalankan git pull (dan git lfs pull) dulu." }

$lfsPointers = Get-ChildItem "$ROOT\workspace" -Recurse -File -Include *.mp4, *.webm, *.mkv -ErrorAction SilentlyContinue |
    Where-Object { $_.Length -lt 1024 -and (Get-Content $_.FullName -TotalCount 1) -like "version https://git-lfs*" }
if ($lfsPointers) {
    Info "Video masih berupa pointer LFS, mengunduh isinya (git lfs pull)..."
    git lfs pull
}

# Daemon memegang koneksi DB; hentikan sebelum restore
foreach ($port in 3000) {
    Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue |
        ForEach-Object { Stop-Process -Id $_.OwningProcess -Force -ErrorAction SilentlyContinue }
}

Info "Memulihkan database dari seed\db\clipforge.sql..."
Invoke-Psql @("-d", $DB_NAME) $DUMP
if ($LASTEXITCODE -ne 0) { Fail "Restore database gagal" }
Ok "Database dipulihkan"

if ($SkipProxies) { Ok "Selesai (proxy dilewati)."; exit 0 }

# --- Bangun ulang proxy yang hilang ------------------------------------------------
New-Item -ItemType Directory -Force "$ROOT\workspace\proxies" | Out-Null
$rows = Invoke-Psql @("-d", $DB_NAME, "-A", "-t", "-F", "|", "-c", "SELECT path, coalesce(proxy_video_path,''), coalesce(proxy_audio_path,'') FROM sources")
$cfg = ffmpeg -hide_banner -version 2>&1 | Out-String
foreach ($line in $rows) {
    if (-not $line.Trim()) { continue }
    $src, $pv, $pa = $line.Split("|")
    $srcFull = Join-Path $ROOT $src
    if (-not (Test-Path $srcFull)) { Info "Lewati (video sumber tidak ada): $src"; continue }

    if ($pa -and -not (Test-Path (Join-Path $ROOT $pa))) {
        Info "Audio proxy: $pa"
        ffmpeg -nostdin -hide_banner -loglevel error -y -i $srcFull -vn -acodec pcm_s16le -ar 16000 -ac 1 (Join-Path $ROOT $pa)
    }
    if ($pv -and -not (Test-Path (Join-Path $ROOT $pv))) {
        Info "Video proxy: $pv"
        $out = Join-Path $ROOT $pv
        $common = @("-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i", $srcFull, "-vf", "scale=-2:'min(720,ih)'", "-fpsmax", "30")
        $tail = @("-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "96k", "-movflags", "+faststart", $out)
        $ok = $false
        if ($cfg -match "nvenc") {
            ffmpeg @common -c:v h264_nvenc -preset p1 -rc vbr -cq 28 -b:v 0 @tail
            $ok = $LASTEXITCODE -eq 0
        }
        if (-not $ok) { ffmpeg @common -c:v libx264 -preset veryfast -crf 28 @tail }
    }
}
Ok "Proxy lengkap. Jalankan .\build.ps1 untuk menyalakan semua service."
