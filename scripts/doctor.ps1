# ============================================================================
# ClipForge - doctor.ps1
# Cek kelengkapan lingkungan agar hasil render sama di semua PC (mis. RTX 3060 vs GTX 1650 Ti).
# Jalankan dari root repo:  .\scripts\doctor.ps1
# ============================================================================

$ROOT = Split-Path -Parent $PSScriptRoot
Set-Location $ROOT
$script:fails = 0
$script:warns = 0

function Ok($m)   { Write-Host "  [OK]   " -ForegroundColor Green -NoNewline; Write-Host $m }
function Warn($m) { Write-Host "  [WARN] " -ForegroundColor Yellow -NoNewline; Write-Host $m; $script:warns++ }
function Fail($m) { Write-Host "  [FAIL] " -ForegroundColor Red -NoNewline; Write-Host $m; $script:fails++ }
function Section($m) { Write-Host ""; Write-Host "== $m" -ForegroundColor Cyan }
function Has($cmd) { [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }

# --- 1. Kode -------------------------------------------------------------------
Section "Kode (git)"
if (Has git) {
    git fetch -q origin 2>$null
    $behind = (git rev-list --count "HEAD..@{u}" 2>$null)
    $ahead = (git rev-list --count "@{u}..HEAD" 2>$null)
    $dirty = (git status --porcelain | Measure-Object).Count
    Write-Host "         commit: $(git log --oneline -1)"
    if ($behind -gt 0) { Fail "Tertinggal $behind commit dari origin -> jalankan: git pull" } else { Ok "Sudah sama dengan origin" }
    if ($ahead -gt 0) { Warn "$ahead commit lokal belum di-push" }
    if ($dirty -gt 0) { Warn "$dirty file berubah/belum di-commit" }
} else { Fail "git tidak ditemukan" }

# --- 2. Tool -------------------------------------------------------------------
Section "Tool (versi referensi dalam kurung)"
function Ver($name, $cmd, $ref) {
    if (Has $name) { Ok ("{0,-8} {1}   (ref: {2})" -f $name, ((& $cmd) | Select-Object -First 1), $ref) } else { Fail "$name tidak ada di PATH (ref: $ref)" }
}
Ver "rustc"   { rustc --version } "1.98.1"
Ver "flutter" { flutter --version 2>&1 } "3.44.7 stable"
Ver "python"  { python --version 2>&1 } "3.12.10"
Ver "ffmpeg"  { ffmpeg -hide_banner -version 2>&1 } "8.1.2 full_build gyan.dev"
Ver "ffprobe" { ffprobe -hide_banner -version 2>&1 } "8.1.2"
if ((Has node) -or (Has deno)) {
    Ok ("JS runtime untuk yt-dlp: " + $(if (Has deno) { "deno " + (deno --version | Select-Object -First 1) } else { "node " + (node --version) }))
} else { Fail "Node.js/Deno tidak ada -> YouTube sering hanya memberi 360p (winget install OpenJS.NodeJS.LTS)" }
if (Has ollama) { Ok "ollama  $(ollama --version 2>&1 | Select-Object -First 1)" } else { Warn "Ollama tidak ada (fallback director lokal tidak tersedia)" }

# --- 3. FFmpeg: libass, font, NVENC ---------------------------------------------
Section "FFmpeg (caption & encoder)"
if (Has ffmpeg) {
    $cfg = ffmpeg -hide_banner -version 2>&1 | Out-String
    if ($cfg -match "enable-libass") { Ok "libass aktif (caption ASS)" } else { Fail "FFmpeg tanpa libass -> caption TIDAK akan ter-render. Pakai build 'full' gyan.dev (winget install Gyan.FFmpeg)" }
    if ($cfg -match "enable-libfreetype") { Ok "freetype aktif" } else { Fail "FFmpeg tanpa freetype" }

    $tmp = Join-Path $env:TEMP "clipforge_doctor"
    New-Item -ItemType Directory -Force $tmp | Out-Null
    $ass = Join-Path $tmp "t.ass"
    @"
[Script Info]
ScriptType: v4.00+
PlayResX: 1080
PlayResY: 1920

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: A,Montserrat Black,120,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1
Style: B,Montserrat ExtraBold,80,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.00,0:00:01.00,A,,0,0,0,,TEST
Dialogue: 0,0:00:00.00,0:00:01.00,B,,0,0,300,,caption
"@ | Set-Content -Encoding UTF8 $ass
    $esc = { param($p) ($p -replace '\\', '/') -replace ':', '\:' }
    $fonts = & $esc (Resolve-Path "assets\fonts").Path
    $out = ffmpeg -hide_banner -loglevel verbose -y -f lavfi -i "color=black:s=1080x1920:d=1" -vf "ass='$(& $esc $ass)':fontsdir='$fonts'" -frames:v 1 (Join-Path $tmp "t.png") 2>&1 | Out-String
    $picked = [regex]::Matches($out, "fontselect: \(([^,]+),[^)]*\) -> ([^,]+)") | ForEach-Object { "$($_.Groups[1].Value) -> $($_.Groups[2].Value)" }
    if ($picked) {
        foreach ($p in $picked) { if ($p -match "Montserrat.* -> Montserrat") { Ok "Font: $p" } else { Fail "Font jatuh ke pengganti: $p (cek assets\fonts)" } }
    } else { Warn "Tidak bisa membaca hasil pemilihan font libass" }

    $nv = ffmpeg -hide_banner -loglevel error -y -f lavfi -i "testsrc2=s=1080x1920:d=1:r=30" -c:v h264_nvenc -preset p5 -tune hq -rc vbr -cq 19 -b:v 0 -maxrate 20M -bufsize 40M -spatial-aq 1 -profile:v high -pix_fmt yuv420p (Join-Path $tmp "nv.mp4") 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0) { Ok "NVENC dengan setelan kualitas render: jalan" }
    else { Warn "NVENC gagal (render otomatis pindah ke libx264, lebih lambat). Update driver NVIDIA. Detail: $($nv.Trim() | Select-Object -First 1)" }
}

# --- 4. GPU & Python -------------------------------------------------------------
Section "GPU & Python sidecar"
if (Has nvidia-smi) {
    $g = nvidia-smi --query-gpu=name,driver_version,memory.total --format=csv,noheader 2>&1
    Ok "GPU: $g   (ref: RTX 3060 / driver 610.88; GTX 1650 Ti 4 GB juga didukung)"
} else { Warn "nvidia-smi tidak ada -> Whisper berjalan di CPU (lambat)" }

if (Has python) {
    $ct2 = python -c "import ctranslate2;print(ctranslate2.get_cuda_device_count())" 2>&1
    if ("$ct2" -match "^\d+$" -and [int]"$ct2" -gt 0) { Ok "CTranslate2 melihat $ct2 GPU CUDA (Whisper di GPU)" } else { Warn "CTranslate2 tidak melihat GPU ($ct2) -> Whisper di CPU" }

    $installed = @{}
    python -m pip list --format=freeze 2>$null | ForEach-Object { if ($_ -match "^([^=]+)==(.+)$") { $installed[$matches[1].ToLower()] = $matches[2] } }
    Get-Content "sidecar\requirements.txt" | ForEach-Object {
        if ($_ -match "^\s*([A-Za-z0-9_.\-]+)(\[[^\]]+\])?==([^\s#]+)") {
            $n = $matches[1].ToLower(); $want = $matches[3]
            $have = $installed[$n]; if (-not $have) { $have = $installed[$n.Replace('_', '-')] }
            if (-not $have) { Fail "pip: $n belum terpasang (perlu $want)" }
            elseif ($have -ne $want) { Warn "pip: $n $have (requirements: $want)" }
        }
    }
    if (-not $installed["yt-dlp-ejs"]) { Fail "pip: yt-dlp-ejs belum ada -> pip install -r sidecar\requirements.txt" }
    Ok "Paket Python dicek terhadap sidecar\requirements.txt"
}

# --- 5. Data yang tidak ikut git ---------------------------------------------------
Section "Aset & data lokal"
$fontCount = (Get-ChildItem "assets\fonts" -Filter *.ttf -ErrorAction SilentlyContinue).Count
if ($fontCount -ge 4) { Ok "assets\fonts: $fontCount font" } else { Fail "assets\fonts tidak lengkap ($fontCount font)" }
$a = (Get-ChildItem assets -Recurse -File -ErrorAction SilentlyContinue).Count
$b = (Get-ChildItem app\assets -Recurse -File -ErrorAction SilentlyContinue).Count
if ($a -eq $b) { Ok "app\assets sinkron ($b file)" } else { Fail "app\assets ($b) beda dengan assets ($a) -> jalankan .\build.ps1 (otomatis sinkron)" }
$seed = Get-ChildItem "seed\styles" -Filter *.json -ErrorAction SilentlyContinue | ForEach-Object Name
$missing = $seed | Where-Object { -not (Test-Path "workspace\styles\$_") }
if ($missing) { Fail "Gaya belum ada di workspace\styles: $($missing -join ', ') -> jalankan .\build.ps1" } else { Ok "Gaya hasil belajar tersedia ($(@($seed).Count) file)" }

$key = cmdkey /list 2>$null | Select-String "gemini_api_key.clipforge"
if ($key -or $env:GEMINI_API_KEY) { Ok "Gemini API key tersimpan" } else { Fail "Gemini API key belum diisi -> buka aplikasi > Pengaturan AI, masukkan key (disimpan per PC di Windows Credential Manager)" }

$listening = { param($port) [bool](Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue) }
foreach ($svc in @(@{n="PostgreSQL";p=5432}, @{n="Sidecar";p=8000}, @{n="Rust API";p=3000}, @{n="Ollama";p=11434})) {
    if (& $listening $svc.p) { Ok "$($svc.n) aktif di port $($svc.p)" } else { Warn "$($svc.n) belum aktif di port $($svc.p) (jalankan .\build.ps1)" }
}

Write-Host ""
if ($script:fails -eq 0) { Write-Host "Selesai: 0 gagal, $($script:warns) peringatan." -ForegroundColor Green }
else { Write-Host "Selesai: $($script:fails) gagal, $($script:warns) peringatan. Perbaiki yang [FAIL] dulu." -ForegroundColor Red }
