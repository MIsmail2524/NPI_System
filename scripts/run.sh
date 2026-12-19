#!/usr/bin/env bash
# Run the RetailOS system on this computer for testing.
#
#   scripts/run.sh setup                 install dependencies, create .env
#   scripts/run.sh create-shop CODE "Shop name" "Owner name" PHONE
#                                        first shop + owner login (asks for the password)
#   scripts/run.sh demo                  demo shop with sample data (logins in README.md)
#   scripts/run.sh server [--lan]        database + API server (--lan: reachable from phones on Wi-Fi)
#   scripts/run.sh desktop               desktop app (starts the server too if it is not running)
#   scripts/run.sh mobile [DEVICE]       recovery app on a phone/emulator (see `flutter devices`)
#   scripts/run.sh customer [DEVICE]     customer app (DEVICE `chrome` runs it in the browser)
#   scripts/run.sh all                   server + desktop together
#   scripts/run.sh stop                  stop the background server and the database
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/development/flutter/bin:$HOME/.cargo/bin:$PATH"
export JAVA_HOME="${JAVA_HOME:-/usr/lib/jvm/java-21-openjdk-amd64}"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
LOG_DIR="$ROOT/target/run"
PID_FILE="$LOG_DIR/server.pid"
PORT=8080

say() { printf '\033[1;32m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

docker_cmd() {
  if docker info >/dev/null 2>&1; then docker "$@"; else sg docker -c "docker $(printf '%q ' "$@")"; fi
}

load_env() {
  [ -f .env ] || die ".env is missing; run: scripts/run.sh setup"
  set -a; . ./.env; set +a
}

lan_ip() { hostname -I 2>/dev/null | awk '{print $1}'; }

server_running() { curl -fsS "http://127.0.0.1:$PORT/v1/health" >/dev/null 2>&1; }

db_up() {
  say "Starting the database"
  docker_cmd compose up -d --wait postgres >/dev/null
}

start_server() {
  local lan="${1:-}"
  load_env
  if server_running; then say "Server already running on port $PORT"; return; fi
  db_up
  mkdir -p "$LOG_DIR"
  if [ "$lan" = "--lan" ]; then export RETAILOS_BIND_ADDR="0.0.0.0:$PORT"; fi
  say "Building and starting the API server (log: target/run/server.log)"
  nohup cargo run -q -p retailos-server >"$LOG_DIR/server.log" 2>&1 &
  echo $! >"$PID_FILE"
  for _ in $(seq 1 300); do
    if server_running; then
      say "Server ready at http://127.0.0.1:$PORT"
      if [ "$lan" = "--lan" ]; then say "Phones on the same Wi-Fi use http://$(lan_ip):$PORT"; fi
      return 0
    fi
    kill -0 "$(cat "$PID_FILE")" 2>/dev/null || { tail -20 "$LOG_DIR/server.log"; die "server stopped; see target/run/server.log"; }
    sleep 1
  done
  die "server did not start within 5 minutes; see target/run/server.log"
}

flutter_app() {
  local dir="$1" device="${2:-}" api
  if [ "$device" = "chrome" ] || [ "$device" = "linux" ]; then
    api="http://127.0.0.1:$PORT"
  elif [ -z "$device" ] || flutter devices 2>/dev/null | grep -q "emulator.*$device\|$device.*emulator"; then
    api="http://10.0.2.2:$PORT" # Android emulator's address for this computer
  else
    api="http://$(lan_ip):$PORT" # real phone on the same Wi-Fi
    say "Real phone: start the server with 'scripts/run.sh server --lan'"
  fi
  api="${RETAILOS_API_URL:-$api}"
  say "Running $dir against $api"
  cd "$ROOT/$dir"
  flutter pub get >/dev/null
  if [ -n "$device" ]; then
    flutter run -d "$device" --dart-define=RETAILOS_API_URL="$api"
  else
    flutter run --dart-define=RETAILOS_API_URL="$api"
  fi
}

case "${1:-help}" in
  setup)
    [ -f .env ] || { cp .env.example .env; say "Created .env from .env.example"; }
    say "Installing desktop dependencies"; (cd apps/desktop && pnpm install)
    for app in apps/mobile apps/customer; do say "Installing $app dependencies"; (cd "$app" && flutter pub get); done
    say "Done. Next: scripts/run.sh create-shop ..."
    ;;
  create-shop)
    [ $# -eq 5 ] || die 'usage: scripts/run.sh create-shop CODE "Shop name" "Owner name" PHONE'
    load_env; db_up
    read -rsp "Owner's first password (at least 10 characters): " RETAILOS_OWNER_PASSWORD; echo
    export RETAILOS_OWNER_PASSWORD
    cargo run -q -p retailos-server -- create-shop "$2" "$3" "$4" "$5"
    say "Sign in with shop code '$2', phone $5 and that password"
    ;;
  demo)
    start_server
    if ! RETAILOS_OWNER_PASSWORD="demo-password-123" cargo run -q -p retailos-server -- \
        create-shop demo "Demo Hardware Store" "Demo Owner" 03000000001 2>"$LOG_DIR/demo.log"; then
      grep -qi "is taken" "$LOG_DIR/demo.log" || { cat "$LOG_DIR/demo.log"; die "could not create the demo shop"; }
      say "Demo shop already exists"
    fi
    python3 scripts/demo_seed.py "http://127.0.0.1:$PORT"
    say "Sign in with shop code 'demo' (see README.md for the logins)"
    ;;
  server)
    start_server "${2:-}"
    say "Stop it with: scripts/run.sh stop"
    ;;
  desktop)
    start_server
    load_env
    say "Starting the desktop app"
    cd apps/desktop && RETAILOS_API_URL="http://127.0.0.1:$PORT" pnpm tauri dev
    ;;
  all)
    "$0" desktop
    ;;
  mobile) start_server --lan; flutter_app apps/mobile "${2:-}" ;;
  customer) start_server --lan; flutter_app apps/customer "${2:-}" ;;
  stop)
    if [ -f "$PID_FILE" ]; then
      pkill -P "$(cat "$PID_FILE")" 2>/dev/null || true
      kill "$(cat "$PID_FILE")" 2>/dev/null || true
      rm -f "$PID_FILE"
    fi
    pkill -f 'target/debug/retailos-server' 2>/dev/null || true
    docker_cmd compose stop >/dev/null
    say "Stopped"
    ;;
  *)
    sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'
    ;;
esac
