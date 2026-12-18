# Adopt hbuild in an app

For any Rust app that runs on one or more PCs (Windows and/or Linux). About 15 minutes.
The example app in `examples/counter` is the reference.

## What you add

1. `hbuild.toml` at the app repo root.
2. A **worker** crate (`cdylib`, pure logic over JSON).
3. A **host embed**: a few lines in your app that open a `Receiver`, poll it, and call the worker.
4. `.gitignore` entries: `worker/Cargo.lock` and `/target`.
5. Optional: a CI job that runs the tests and the live swap script.

## 1. `hbuild.toml` (app repo root)

```toml
[app]
name = "myapp"
worker_manifest = "worker/Cargo.toml"
worker_package = "myapp-worker"
watch = ["worker/src"]          # optional; default = worker src/ + the worker manifest
```

Paths are relative to the repo root. `hbuild` walks up from `--app` (or cwd) to find this file.

## 2. The worker crate

```toml
# worker/Cargo.toml
[package]
name = "myapp-worker"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
crate-type = ["cdylib"]

# Standalone worker (not a member of another cargo workspace).
[workspace]

[dependencies]
# until hbuild crates are published: a path (or pinned git rev) to hbuild-json
hbuild-json = { path = "<path-to-hbuild>/crates/hbuild-json" }
serde_json = "1"
```

```rust
// worker/src/lib.rs
use hbuild_json::export_json;
use serde_json::{json, Value};

fn handle(method: &str, body: Value) -> Result<Value, String> {
    match method {
        "snapshot" => {
            let count = body.get("count").and_then(Value::as_i64).unwrap_or(0);
            Ok(json!({ "text": format!("count is {count} (v1)") }))
        }
        other => Err(format!("unknown method `{other}`")),
    }
}

export_json!(handle);
```

- One function: `fn(&str, Value) -> Result<Value, String>`. Method comes from `/json/<method>`.
- `Ok` -> 200 + JSON. `Err(text)` -> 500 + `{"error": "..."}`; the host gets `Err(text)`.
- Rules: **no state inside the worker** (the host passes it in the body), **no UI/window types** (gpui etc.), keep deps light. Worker rebuild time is your loop speed.
- `.gitignore`: `worker/Cargo.lock`, `/target`. If you prefer to commit `Cargo.lock`, do it on **every** PC; otherwise a fast-forward pull can stop on an untracked-file collision.

## 3. Host embed

```rust
use hbuild_core::receiver::{spawn_poller, Event, Receiver};
use hbuild_json::JsonWorker;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;

// once at startup: loads the current generation from disk (if any), then polls the inbox
let receiver = Arc::new(Mutex::new(Receiver::open("myapp")));
spawn_poller(Arc::clone(&receiver), Duration::from_millis(250), |event| match event {
    Event::Swapped { generation, sha256 } => log::info!("hbuild gen {generation} {}", &sha256[..8]),
    Event::RolledBack { generation, .. } => log::info!("hbuild rolled back to gen {generation}"),
    Event::Rejected { reason } => log::warn!("hbuild rejected: {reason}"),
});

// per call: state lives HERE, the worker is a pure function of JSON
fn snapshot_count(receiver: &Arc<Mutex<Receiver>>, count: i64) -> Result<String, String> {
    let guard = receiver.lock().unwrap();
    let reloader = guard.reloader().ok_or("no worker generation loaded")?;
    let out = JsonWorker::new(reloader).call("snapshot", &json!({ "count": count }))?;
    Ok(out.get("text").and_then(|t| t.as_str()).unwrap_or("").to_string())
}
```

- `Receiver::open(app)` creates `<state>/<app>/inbox`, loads `current.json` if present (`Reloader::open`), then does one `poll()`.
- `poll()` handles `rollback.req`, then `inbox/manifest.json`: verify (app, target, abi, wire, size, sha256) -> skip if same sha -> swap (`reload_from`). A rejected offer never replaces the serving generation.
- `guard.reloader()` returns `Option<Arc<hotreload::Reloader>>`; `JsonWorker::call(method, &json)` is the JSON adapter. For an HTTP server, call `guard.handle(request)` with a `hotreload::Request` instead (Axum example in iron's `HOT_RELOAD.md`).
- State files (override root with `HBUILD_HOME`):
  - Windows: `%LOCALAPPDATA%\hbuild\<app>\`
  - Linux: `$XDG_STATE_HOME/hbuild/<app>/` or `~/.local/state/hbuild/<app>/`
  - `inbox/` (offers + `rollback.req`), `status.json`, `current.json`, `previous.json`
- Display `generation` somewhere visible (top bar, log line) so a live change is easy to confirm.
- `worker/receiver.rs` is not tied to GPUI: keep windows, PTYs, DB, settings in the host. Hot screens are a 1.1 topic (SPEC §8 B2/B3).

## 4. Daily commands

```sh
hbuild watch --app .              # build worker on save -> offer to local inbox (L0)
hbuild watch --repo --app .       # same + pull git commits and rebuild when worker files changed (L1)
hbuild status --app .             # generation, state, current/previous, target, error
hbuild rollback --app .           # previous generation becomes current on the app's next poll
hbuild push --to <inbox-dir> --app .   # send a built worker to another PC's inbox (L2, same target)
```

Run `hbuild` from the repo: `cargo build -p hbuild-cli` then `target/debug/hbuild` (or `cargo install --path crates/hbuild-cli`). `--app` defaults to cwd (searches upward).

## 5. CI job

```yaml
name: hbuild
on: [push, pull_request]
jobs:
  test:
    strategy:
      fail-fast: false
      matrix:
        os: [ubuntu-latest, windows-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo build --workspace
      - run: cargo test --workspace
      - name: live swap loop (counter example)
        if: runner.os == 'Linux'
        run: python3 scripts/e2e-counter.py
      - name: live swap loop (counter example)
        if: runner.os == 'Windows'
        run: python scripts/e2e-counter.py
```

`scripts/e2e-counter.py` builds `counter`, offers a generation, starts `counter-host`, edits the worker, checks the live swap keeps state, makes a broken build, and rolls back. `cargo test -p hbuild-cli` covers the git lane (bare repo + two clones), push/verify/reject, and status/rollback.

## 6. Checklist

- [ ] `hbuild watch --once --app .` prints `gen <sha12> <target> offered in <ms> ms`
- [ ] App shows `gen 1` and the worker's text
- [ ] Edit `worker/src/lib.rs`; `hbuild watch --app .` prints a new `offered`; app logs `[gen 2] swapped`; state kept
- [ ] Break the worker; `hbuild watch` prints `build failed (kept previous): ...`; app still answers from gen 2
- [ ] `hbuild rollback --app .`; app answers from gen 1
- [ ] Push; other PC (`hbuild watch --repo --app .`) logs `pulled <sha> -> worker changed; rebuilding` and `offered`
- [ ] Same worker on two OSes: each PC rejects the other's artifact with `target mismatch` and keeps its own
