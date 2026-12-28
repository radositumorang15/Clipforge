#!/usr/bin/env bash
# ClipForge mode kedua di Linux (mesin Muse): Rust daemon + Flutter web
# lokal, beban GPU (Whisper/matte/Qwen 7B) di worker Google Colab.
# Padanan build.ps1 untuk Linux; mode manual Windows tidak disentuh.
# Lihat docs/MODE2_COLAB.md.
#
# Pakai:
#   ./run-linux.sh            # cek prasyarat, build, jalankan daemon + web
#   ./run-linux.sh --status   # status proses + health
#   ./run-linux.sh --stop     # hentikan daemon + web (Postgres docker tetap)
#   ./run-linux.sh --skip-build
set -u
cd "$(dirname "$0")"
ROOT="$PWD"
STATE_DIR="$ROOT/.mode2"
mkdir -p "$STATE_DIR" workspace
DAEMON_PID_FILE="$STATE_DIR/daemon.pid"
WEB_PID_FILE="$STATE_DIR/web.pid"
DAEMON_LOG="$STATE_DIR/daemon.log"
WEB_LOG="$STATE_DIR/web.log"

# --- toolchain user-space (mesin Muse; semua kondisional) -----------------
# Bila direktori ini ada, pakai; di Linux umum yang tidak punya, tidak
# berpengaruh apa-apa dan PATH sistem tetap dipakai.
[ -d "$HOME/.cargo/bin" ] && PATH="$HOME/.cargo/bin:$PATH"
[ -d "$HOME/flutter/bin" ] && PATH="$HOME/flutter/bin:$PATH"
export PATH
if [ -d "$HOME/opt/dbus/usr/lib/x86_64-linux-gnu/pkgconfig" ]; then
  PKG_CONFIG_PATH="$HOME/opt/dbus/usr/lib/x86_64-linux-gnu/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
  export PKG_CONFIG_PATH
fi
# Postgres user-space (bila ada): binary + data + library-nya.
PG_BIN=""
for d in "$HOME"/opt/postgres/usr/lib/postgresql/*/bin; do
  [ -x "$d/pg_ctl" ] && PG_BIN="$d"
done
PG_DATA="$HOME/opt/pghome/data"
if [ -n "$PG_BIN" ] && [ -d "$HOME/opt/postgres/usr/lib/x86_64-linux-gnu" ]; then
  LD_LIBRARY_PATH="$HOME/opt/postgres/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  export LD_LIBRARY_PATH
fi

# --- env mode kedua (.env.mode2, jangan commit; contoh: .env.mode2.example)
if [ -f .env.mode2 ]; then
  set -a
  # shellcheck disable=SC1091
  . ./.env.mode2
  set +a
fi
export CLIPFORGE_REMOTE_WORKER="${CLIPFORGE_REMOTE_WORKER:-1}"
export CLIPFORGE_HOST="${CLIPFORGE_HOST:-127.0.0.1}"
export CLIPFORGE_PORT="${CLIPFORGE_PORT:-3000}"
export CLIPFORGE_OLLAMA_MODEL="${CLIPFORGE_OLLAMA_MODEL:-qwen2.5:7b}"
# Python venv user-space (yt-dlp) bila ada dan .env.mode2 tidak menentukan.
if [ -z "${CLIPFORGE_PYTHON:-}" ] && [ -x "$HOME/opt/venv-clipforge/bin/python" ]; then
  CLIPFORGE_PYTHON="$HOME/opt/venv-clipforge/bin/python"
fi
export CLIPFORGE_PYTHON="${CLIPFORGE_PYTHON:-python3}"
# DATABASE_URL: .env.mode2 menang; lalu Postgres user-space lokal (trust,
# tanpa password); terakhir default docker compose deploy/.
if [ -z "${DATABASE_URL:-}" ] && [ -n "$PG_BIN" ] && [ -d "$PG_DATA" ]; then
  DATABASE_URL="postgres://clipforge@127.0.0.1:5432/clipforge"
fi
DATABASE_URL="${DATABASE_URL:-postgres://clipforge:clipforge_dev_password@127.0.0.1:5432/clipforge}"
export DATABASE_URL
WEB_PORT="${CLIPFORGE_WEB_PORT:-8080}"
# URL API yang dilihat browser pengguna Flutter web.
API_BASE_URL="${CLIPFORGE_API_BASE_URL:-http://127.0.0.1:${CLIPFORGE_PORT}/api/v1}"

step() { echo "[ClipForge] $*"; }
warn() { echo "[ClipForge] PERINGATAN: $*" >&2; }
die()  { echo "[ClipForge] GAGAL: $*" >&2; exit 1; }
have() { command -v "$1" >/dev/null 2>&1; }

pid_alive() { [ -f "$1" ] && kill -0 "$(cat "$1")" 2>/dev/null; }

stop_one() { # file_pid nama
  if pid_alive "$1"; then
    step "Menghentikan $2 (PID $(cat "$1"))..."
    kill "$(cat "$1")" 2>/dev/null || true
    for _ in 1 2 3 4 5; do pid_alive "$1" || break; sleep 1; done
    pid_alive "$1" && kill -9 "$(cat "$1")" 2>/dev/null || true
  fi
  rm -f "$1"
}

case "${1:-}" in
  --stop)
    stop_one "$WEB_PID_FILE" "Flutter web"
    stop_one "$DAEMON_PID_FILE" "daemon Rust"
    step "Selesai. Postgres tidak dihentikan (docker: docker compose -f deploy/docker-compose.yml down; user-space: pg_ctl -D ~/opt/pghome/data stop sebagai nobody)."
    exit 0
    ;;
  --status)
    pid_alive "$DAEMON_PID_FILE" && step "Daemon: jalan (PID $(cat "$DAEMON_PID_FILE"))" || step "Daemon: mati"
    pid_alive "$WEB_PID_FILE" && step "Flutter web: jalan (PID $(cat "$WEB_PID_FILE"), http://127.0.0.1:${WEB_PORT})" || step "Flutter web: mati"
    if [ -n "$PG_BIN" ] && "$PG_BIN/pg_isready" -h 127.0.0.1 -p 5432 >/dev/null 2>&1; then
      step "PostgreSQL: jalan (127.0.0.1:5432)"
    elif have pg_isready && pg_isready -h 127.0.0.1 -p 5432 >/dev/null 2>&1; then
      step "PostgreSQL: jalan (127.0.0.1:5432)"
    else
      step "PostgreSQL: tidak merespons di 127.0.0.1:5432"
    fi
    if have curl; then
      step "Health API:"
      curl -s --max-time 3 "http://127.0.0.1:${CLIPFORGE_PORT}/api/v1/health" || echo "  (tidak merespons)"
      echo
      if [ -n "${CLIPFORGE_SIDECAR_URL:-}" ]; then
        step "Health worker Colab (${CLIPFORGE_SIDECAR_URL}/health):"
        curl -s --max-time 10 -H "Authorization: Bearer ${CLIPFORGE_SIDECAR_TOKEN:-}" \
          "${CLIPFORGE_SIDECAR_URL%/}/health" || echo "  (tidak merespons — notebook Colab jalan?)"
        echo
      fi
    fi
    exit 0
    ;;
  --skip-build) SKIP_BUILD=1 ;;
  "") SKIP_BUILD=0 ;;
  *) die "Argumen tidak dikenal: $1 (pakai --status, --stop, --skip-build, atau kosong)" ;;
esac

# --- 1/6 prasyarat -----------------------------------------------------------
step "[1/6] Memeriksa prasyarat..."
missing=""
have cargo   || missing="$missing cargo(rustup: https://rustup.rs)"
have flutter || missing="$missing flutter(https://docs.flutter.dev/get-started/install/linux)"
have ffmpeg  || missing="$missing ffmpeg"
have "$CLIPFORGE_PYTHON" || missing="$missing $CLIPFORGE_PYTHON"
have node    || warn "node tidak ditemukan; yt-dlp mungkin hanya dapat format 360p dari YouTube."
if [ -n "$missing" ]; then
  die "Prasyarat belum ada:$missing — pasang dulu, lalu jalankan lagi."
fi
if have ffmpeg && ! ffmpeg -hide_banner -filters 2>/dev/null | grep -q " subtitles "; then
  warn "ffmpeg tanpa filter subtitles/libass; caption ASS mungkin gagal dibakar. Pasang ffmpeg dengan libass."
fi
if ! "$CLIPFORGE_PYTHON" -m yt_dlp --version >/dev/null 2>&1; then
  warn "yt-dlp belum ada di $CLIPFORGE_PYTHON; pasang: $CLIPFORGE_PYTHON -m pip install -U yt-dlp"
fi
if [ -z "${CLIPFORGE_SIDECAR_URL:-}" ] || [ -z "${CLIPFORGE_OLLAMA_URL:-}" ]; then
  warn "CLIPFORGE_SIDECAR_URL / CLIPFORGE_OLLAMA_URL belum diisi di .env.mode2."
  warn "Jalankan notebook Colab dulu, salin URL tunnel-nya (lihat docs/MODE2_COLAB.md)."
fi
if [ -z "${CLIPFORGE_SIDECAR_TOKEN:-}" ] || [ "${CLIPFORGE_SIDECAR_TOKEN:-}" = "dev_token_clipforge" ]; then
  warn "CLIPFORGE_SIDECAR_TOKEN masih kosong/default; worker Colab akan menolak. Isi token kuat yang sama di notebook dan .env.mode2."
fi

# --- 2/6 Postgres ------------------------------------------------------------
step "[2/6] Menyiapkan PostgreSQL..."
pg_ready() {
  if [ -n "$PG_BIN" ]; then
    "$PG_BIN/pg_isready" -h 127.0.0.1 -p 5432 >/dev/null 2>&1
  elif have pg_isready; then
    pg_isready -h 127.0.0.1 -p 5432 >/dev/null 2>&1
  else
    return 1
  fi
}
if pg_ready; then
  step "PostgreSQL sudah jalan di 127.0.0.1:5432."
elif [ -n "$PG_BIN" ] && [ -d "$PG_DATA" ]; then
  # Postgres user-space mesin Muse: jalan sebagai nobody (postgres menolak
  # root), socket di ~/opt/pghome/run, bind loopback saja.
  step "Menyalakan PostgreSQL user-space ($PG_BIN)..."
  PG_HOME="$HOME/opt/pghome"
  PG_BIN_EFF="$PG_BIN"
  PG_DATA_EFF="$PG_DATA"
  PG_LD="${LD_LIBRARY_PATH:-}"
  if [ "$(id -u)" = "0" ] && have runuser; then
    # Di mesin Muse, nobody kadang tidak bisa traverse $HOME (izin mount
    # berubah setelah restart cell) walau mode direktori terlihat cukup.
    # Bila begitu, bind-mount binary+data ke /tmp: file tetap persisten di
    # home, nobody mengaksesnya lewat jalur /tmp. Idempoten per mountpoint.
    if ! runuser -u nobody -- test -x "$PG_BIN/pg_ctl" 2>/dev/null \
       || ! runuser -u nobody -- test -r "$PG_DATA/PG_VERSION" 2>/dev/null; then
      if have mount && have mountpoint; then
        step "nobody tidak bisa mengakses $HOME/opt; memakai bind-mount /tmp untuk Postgres..."
        mkdir -p /tmp/clipforge-postgres /tmp/clipforge-pghome
        mountpoint -q /tmp/clipforge-postgres \
          || mount --bind "$HOME/opt/postgres" /tmp/clipforge-postgres \
          || warn "bind-mount binary Postgres gagal"
        mountpoint -q /tmp/clipforge-pghome \
          || mount --bind "$PG_HOME" /tmp/clipforge-pghome \
          || warn "bind-mount data Postgres gagal"
        for d in /tmp/clipforge-postgres/usr/lib/postgresql/*/bin; do
          [ -x "$d/pg_ctl" ] && PG_BIN_EFF="$d"
        done
        PG_HOME="/tmp/clipforge-pghome"
        PG_DATA_EFF="$PG_HOME/data"
        if [ -d /tmp/clipforge-postgres/usr/lib/x86_64-linux-gnu ]; then
          PG_LD="/tmp/clipforge-postgres/usr/lib/x86_64-linux-gnu"
        fi
      else
        warn "nobody tidak bisa mengakses Postgres di $HOME/opt dan mount tidak tersedia."
      fi
    fi
    mkdir -p "$PG_HOME/run"
    chown nobody:nogroup "$PG_HOME/run" 2>/dev/null || true
    # postmaster.pid basi setelah mati mendadak (restart cell/OOM): bila PID
    # di dalamnya bukan proses postgres yang hidup, buang agar bisa start.
    if [ -f "$PG_DATA_EFF/postmaster.pid" ]; then
      OLD_PID="$(head -n 1 "$PG_DATA_EFF/postmaster.pid" 2>/dev/null || true)"
      if [ -z "$OLD_PID" ] || ! grep -qa postgres "/proc/$OLD_PID/cmdline" 2>/dev/null; then
        step "Membuang postmaster.pid basi (PID ${OLD_PID:-?} bukan postgres hidup)."
        rm -f "$PG_DATA_EFF/postmaster.pid"
      fi
    fi
    PG_CMD="'$PG_BIN_EFF/pg_ctl' -D '$PG_DATA_EFF' -l '$PG_HOME/pg.log' -o '-h 127.0.0.1 -p 5432 -k $PG_HOME/run' -w start"
    runuser -u nobody -- env LD_LIBRARY_PATH="$PG_LD" HOME="$PG_HOME" sh -c "$PG_CMD" \
      || warn "Postgres user-space gagal start; cek $PG_HOME/pg.log"
  else
    mkdir -p "$PG_HOME/run"
    PG_CMD="'$PG_BIN/pg_ctl' -D '$PG_DATA' -l '$PG_HOME/pg.log' -o '-h 127.0.0.1 -p 5432 -k $PG_HOME/run' -w start"
    sh -c "$PG_CMD" || warn "Postgres user-space gagal start; cek $PG_HOME/pg.log"
  fi
  for _ in $(seq 1 15); do pg_ready && break; sleep 1; done
  pg_ready || warn "PostgreSQL belum merespons di 127.0.0.1:5432; daemon mungkin gagal konek."
elif have docker && [ -f deploy/docker-compose.yml ]; then
  (docker compose -f deploy/docker-compose.yml up -d postgres 2>/dev/null \
    || docker-compose -f deploy/docker-compose.yml up -d postgres) \
    || warn "docker compose gagal; lanjut dengan DATABASE_URL yang ada."
else
  step "Docker tidak ada; memakai DATABASE_URL eksternal: ${DATABASE_URL%%@*}@..."
fi

# --- 3/6 build daemon --------------------------------------------------------
if [ "$SKIP_BUILD" = "0" ]; then
  step "[3/6] Build daemon Rust (release)..."
  cargo build --release -p clipforge-daemon || die "cargo build gagal; lihat error di atas."
else
  step "[3/6] Build daemon dilewati (--skip-build)."
fi
DAEMON_BIN="$ROOT/target/release/clipforge-daemon"
# --skip-build boleh memakai binary debug yang sudah ada (mis. hasil
# cargo check/build di mesin Muse) bila release belum dibangun.
if [ ! -x "$DAEMON_BIN" ] && [ "$SKIP_BUILD" = "1" ] && [ -x "$ROOT/target/debug/clipforge-daemon" ]; then
  DAEMON_BIN="$ROOT/target/debug/clipforge-daemon"
  step "Memakai binary debug: $DAEMON_BIN"
fi
[ -x "$DAEMON_BIN" ] || die "Binary daemon tidak ada di $DAEMON_BIN; jalankan tanpa --skip-build."

# --- 4/6 build Flutter web ---------------------------------------------------
if [ "$SKIP_BUILD" = "0" ]; then
  step "[4/6] Build Flutter web (API_BASE_URL=$API_BASE_URL)..."
  (cd app && flutter pub get && flutter build web --no-wasm-dry-run --dart-define="API_BASE_URL=$API_BASE_URL") \
    || die "flutter build web gagal; lihat error di atas."
else
  step "[4/6] Build Flutter web dilewati (--skip-build)."
fi
[ -d app/build/web ] || die "app/build/web tidak ada; jalankan tanpa --skip-build."

# --- 5/6 jalankan daemon -----------------------------------------------------
step "[5/6] Menjalankan daemon Rust di ${CLIPFORGE_HOST}:${CLIPFORGE_PORT}..."
stop_one "$DAEMON_PID_FILE" "daemon lama"
nohup "$DAEMON_BIN" serve >>"$DAEMON_LOG" 2>&1 &
echo $! >"$DAEMON_PID_FILE"
for i in $(seq 1 30); do
  if have curl && curl -s --max-time 2 "http://127.0.0.1:${CLIPFORGE_PORT}/api/v1/health" >/dev/null 2>&1; then
    step "Daemon sehat setelah ${i} detik."
    break
  fi
  pid_alive "$DAEMON_PID_FILE" || die "Daemon mati saat start; cek log: $DAEMON_LOG"
  sleep 1
done

# --- 6/6 sajikan Flutter web -------------------------------------------------
step "[6/6] Menyajikan Flutter web di http://127.0.0.1:${WEB_PORT} ..."
stop_one "$WEB_PID_FILE" "web lama"
nohup "$CLIPFORGE_PYTHON" -m http.server "$WEB_PORT" --bind 127.0.0.1 \
  --directory app/build/web >>"$WEB_LOG" 2>&1 &
echo $! >"$WEB_PID_FILE"
sleep 1
pid_alive "$WEB_PID_FILE" || die "Server web mati saat start; cek log: $WEB_LOG"

step "Selesai. API: http://127.0.0.1:${CLIPFORGE_PORT}/api/v1  Web: http://127.0.0.1:${WEB_PORT}"
step "Worker Colab: ${CLIPFORGE_SIDECAR_URL:-(belum diisi)}  Model: $CLIPFORGE_OLLAMA_MODEL"
step "Status: ./run-linux.sh --status   Berhenti: ./run-linux.sh --stop"
step "Log daemon: $DAEMON_LOG"
