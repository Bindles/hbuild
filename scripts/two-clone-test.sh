#!/usr/bin/env bash
# L1 git lane acceptance test: a bare origin + two clones (like two PCs).
# Edit the worker in clone A, commit + push; clone B's `hbuild watch --repo` pulls it,
# rebuilds the worker for this host and offers a new generation. Then the reverse.
#
# Usage: bash scripts/two-clone-test.sh   (needs git + cargo; run from the hbuild repo)
set -euo pipefail

if pwd -W >/dev/null 2>&1; then
  ROOT="$(cd "$(dirname "$0")/.." && pwd -W)"
else
  ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fi

HBUILD="$ROOT/target/debug/hbuild.exe"
[ -x "$HBUILD" ] || HBUILD="$ROOT/target/debug/hbuild"
if [ ! -x "$HBUILD" ]; then
  echo "building hbuild cli..."
  (cd "$ROOT" && cargo build -q -p hbuild-cli)
fi

TMP_RAW="$(mktemp -d)"
TMP="$(cd "$TMP_RAW" && (pwd -W 2>/dev/null || pwd))"
cleanup() { rm -rf "$TMP" 2>/dev/null || true; }
trap cleanup EXIT

export HBUILD_HOME_A="$TMP/home-a"
export HBUILD_HOME_B="$TMP/home-b"
export CARGO_TARGET_DIR="$TMP/target"

write_worker() { # $1 repo dir, $2 text
  mkdir -p "$1/worker/src"
  cat > "$1/worker/Cargo.toml" <<EOF
[package]
name = "syncapp-worker"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
crate-type = ["cdylib"]

[dependencies]
hbuild-json = { path = "$ROOT/crates/hbuild-json" }
serde_json = "1"
EOF
  cat > "$1/worker/src/lib.rs" <<EOF
use hbuild_json::export_json;
use serde_json::{json, Value};

fn handle(_method: &str, _body: Value) -> Result<Value, String> {
    Ok(json!({ "text": "$2" }))
}

export_json!(handle);
EOF
}

wait_for() { # log, pattern, timeout_s
  local end=$((SECONDS + $3))
  while [ $SECONDS -lt $end ]; do
    if grep -q "$2" "$1" 2>/dev/null; then return 0; fi
    sleep 0.2
  done
  echo "TIMEOUT waiting for '$2' in $1"; cat "$1"; return 1
}

wait_synced_offer() { # log, min_offer_count, timeout_s
  local end=$((SECONDS + $3))
  while [ $SECONDS -lt $end ]; do
    local n
    n="$(grep -c 'offered in' "$1" 2>/dev/null || true)"
    if [ "${n:-0}" -ge "$2" ] && grep -q 'pulled' "$1" 2>/dev/null; then return 0; fi
    sleep 0.2
  done
  echo "TIMEOUT waiting for pull + offer #$2 in $1"; cat "$1"; return 1
}

stop_pid() { # $1 = bash job pid; map to the Windows pid on Git Bash (kill alone can leave it)
  local winpid child
  # `ps -W` exists on Linux too (procps: wide output), so the pipeline may
  # return non-zero under pipefail when head closes the pipe; ignore it there.
  winpid="$(ps -W 2>/dev/null | awk -v p="$1" '$1 == p { print $4 }' | head -1 || true)"
  [ -n "$winpid" ] || winpid="$1"
  kill "$1" 2>/dev/null || true
  sleep 0.3
  if command -v taskkill >/dev/null 2>&1; then
    taskkill //F //PID "$winpid" >/dev/null 2>&1 || true
    for child in $(ps -W 2>/dev/null | awk -v p="$1" '$2 == p { print $4 }' || true); do
      taskkill //F //PID "$child" >/dev/null 2>&1 || true
    done
  fi
  wait "$1" 2>/dev/null || true
}

echo "== setup: bare origin + clones a and b"
git init -q --bare -b main "$TMP/origin.git"
git clone -q "$TMP/origin.git" "$TMP/seed"
(
  cd "$TMP/seed"
  git config user.name hbuild-test
  git config user.email hbuild-test@example.com
  cat > hbuild.toml <<'EOF'
[app]
name = "syncapp"
worker_manifest = "worker/Cargo.toml"
worker_package = "syncapp-worker"
watch = ["worker/src"]
EOF
  write_worker "$TMP/seed" "worker v1"
  printf 'worker/Cargo.lock\ntarget/\n' > .gitignore
  git add -A
  git commit -q -m "init"
  git push -q -u origin main
)
git clone -q "$TMP/origin.git" "$TMP/a"
git clone -q "$TMP/origin.git" "$TMP/b"
for r in a b; do
  (cd "$TMP/$r" && git config user.name hbuild-test && git config user.email hbuild-test@example.com)
done

echo "== initial offers (first build compiles the worker once)"
HBUILD_HOME="$HBUILD_HOME_A" "$HBUILD" watch --once --app "$TMP/a"
HBUILD_HOME="$HBUILD_HOME_B" "$HBUILD" watch --once --app "$TMP/b"

echo "== clone A edits worker -> push -> clone B pulls, rebuilds, offers"
LOG_B="$TMP/b.log"
HBUILD_HOME="$HBUILD_HOME_B" "$HBUILD" watch --repo --app "$TMP/b" --poll-ms 100 --sync-poll-ms 300 > "$LOG_B" 2>&1 &
PID_B=$!
wait_for "$LOG_B" "hbuild watch: app" 30
sleep 1
(
  cd "$TMP/a"
  write_worker "$TMP/a" "worker v2"
  git add -A
  git commit -q -m "worker v2"
  git push -q
)
wait_synced_offer "$LOG_B" 2 180
stop_pid "$PID_B"
echo "-- clone B log:"; cat "$LOG_B"

echo "== clone B edits worker -> push -> clone A pulls, rebuilds, offers"
LOG_A="$TMP/a.log"
HBUILD_HOME="$HBUILD_HOME_A" "$HBUILD" watch --repo --app "$TMP/a" --poll-ms 100 --sync-poll-ms 300 > "$LOG_A" 2>&1 &
PID_A=$!
wait_for "$LOG_A" "hbuild watch: app" 30
sleep 1
(
  cd "$TMP/b"
  write_worker "$TMP/b" "worker v3"
  git add -A
  git commit -q -m "worker v3"
  git push -q
)
wait_synced_offer "$LOG_A" 2 180
stop_pid "$PID_A"
echo "-- clone A log:"; cat "$LOG_A"

OFFERED_B="$(grep -c 'offered in' "$LOG_B")"
OFFERED_A="$(grep -c 'offered in' "$LOG_A")"
echo "two-clone test passed: B offered $OFFERED_B generations, A offered $OFFERED_A generations"
