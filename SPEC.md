# hbuild SPEC v1.0 (draft)

2026-12-17 · author windows-buffy · status: draft for review
Windows copy: `C:\Users\B1NDL\Work\hbuild` · Linux copy (planned): `~/Work/hbuild`

## 1. Goal

Make a change to a Rust app go live on every PC that runs it: fast, safe, cheap, no app restart.
The user edits code (or an agent edits it). The running app on the Linux PC and on the Windows PC shows the change in seconds. Sessions, windows and state stay alive. A broken build never takes an app down. One agent or two agents can work at the same time. The engine is extracted (`hbuild`) so any Rust app can use it. BuffDeck is the first consumer.

Non-goals for 1.0: production deploys; moving live app state across generations; pushing binaries across OS (lane 1 covers cross-OS); hot-swapping GPUI screens (view-model adapter, 1.1); new daemons or network ports.

## 2. Terms

- **Host** — the long-lived process: window/event loop, sockets, state, DB, PTY sessions. It embeds `hbuild_core::Receiver`.
- **Worker** — a `cdylib` crate loaded into the host. It exports iron's hotreload C ABI. It gets fresh state per generation and cannot touch host memory.
- **Generation** — one loaded worker build. A counter in the Receiver goes up on each swap.
- **Inbox** — per-app state folder where a new generation is offered. The only way a generation enters an app (local or remote).
- **Offer** — atomic write of artifact + `manifest.json` into an inbox.
- **Lane** — how an edit travels: L0 local watch, L1 git source + local build, L2 artifact push.

## 3. Engine facts (iron `hotreload` — reuse, do not fork)

Source: github.com/bindles/iron `main`, pinned rev in Cargo.toml (last checked `34cf2eb3`, 2026-12-17).
Crates: `hotreload-cabi` (lib name `hotreload`), `hotreload-axum`, `hotreload-cli` (bin `hotreload`). None are on crates.io: use a git dependency.

What we rely on:

- C ABI magic `ABI_FINGERPRINT = 0x686f_745f_7265_6c01`; `WIRE_VERSION = 2` (`MIN_PROTOCOL_VERSION = 1`).
- `Reloader::open(path)`, `reload_from(path)`, `current() -> Arc<Generation>`, `handle(Request) -> Result<Response, HandleError>`. A request holds its generation; the old library unloads after its last call.
- `CargoBuilder::new(manifest, package).build() -> Result<PathBuf, BuildError>`; `fast_dev(bool)`, `profile(Profile)`, `features(..)`.
- `Watcher::new(paths)`, `scan() -> Fingerprint`, `wait(poll) -> Fingerprint` (content hash + stamp cache; default poll 16 ms, settle 50 ms).
- `staging::stage(path)` hard-links an artifact before load. Never overwrite a loaded library in place.
- `protocol::{Request, Response, encode_request, decode_request, encode_response, decode_response}`; `MAX_BODY_BYTES = 32 MiB`.
- `hotreload::export_handler!` exports a sync `fn(Request) -> Response` worker.
- iron rules: dev tool only; new generation = fresh worker state (host owns what must survive); `panic = "unwind"`; load only trusted libraries.

Verified on Windows 2026-12-17 (M0): `cargo install --git https://github.com/Bindles/iron hotreload-cli --bin hotreload --locked` = 23 s; demo edit -> gen 1 in 539 ms; broken build -> gen 1 keeps serving + error in `/__hotreload/status`; fix -> gen 2 in 472 ms. Linux check pending.

## 4. Architecture

```
  editor / agent               git (origin)                 editor / agent
       |                            |                              |
 [Linux PC] hbuild watch --repo     |      hbuild watch --repo  [Windows PC]
       |  build worker (.so)        |         build worker (.dll)  |
       v                            |                              v
 inbox (state dir)  <------- L2 push (dir) -------->  inbox (state dir)
       |                                                           |
       v                                                           v
 host app (Linux): Receiver.poll -> Reloader swap     host app (Windows): same
```

- Shared changes travel through git (source of truth). Lane 1 is the default cross-PC lane; each PC builds its own target.
- The inbox is the single entry point. `watch` (local build), `push` (remote artifact) and tests all write an Offer; the app's `Receiver` is the only reader.
- Host state never crosses the boundary. A worker is pure logic over JSON bytes.

## 5. State dir and inbox

`hbuild_home()` = `$HBUILD_HOME`, else Windows `%LOCALAPPDATA%\hbuild`, else Linux `$XDG_STATE_HOME/hbuild` or `~/.local/state/hbuild`.

```
<hbuild_home>/<app>/
  inbox/
    manifest.json          transient offer; written LAST (temp file + rename)
    <app>-<sha12>.<ext>    immutable artifact name (sha256 prefix)
    rollback.req           transient request written by `hbuild rollback`
  current.json             record of loaded generation: { "generation": n, "manifest": {..} }
  previous.json            record of generation before it
  status.json              live status; Receiver writes on every change
```

Rules:
- Artifact copy: write `<name>.tmp`, rename to `<name>`. Manifest: write `manifest.json.tmp`, rename to `manifest.json`.
- A newer offer overwrites an unread `manifest.json` (latest wins). Artifact names are unique by hash.
- Receiver keeps at most 2 artifacts (current + previous) and deletes older ones it created.
- Artifact names must be plain file names (no `/`, `\`, `..`).

## 6. Contracts

### 6.1 `hbuild.toml` (app repo root)

```toml
[app]
name = "counter"
worker_manifest = "examples/counter/worker/Cargo.toml"
worker_package = "counter-worker"
watch = ["examples/counter/worker/src"]   # optional; default = src dir beside worker_manifest + the manifest itself
```

### 6.2 Generation manifest (`inbox/manifest.json`, snake_case)

```json
{
  "hbuild": 1,
  "app": "counter",
  "sha256": "<64 hex>",
  "artifact": "counter-3f9a1c0b2d4e.dll",
  "size": 123456,
  "abi": "0x686f745f72656c01",
  "wire": 2,
  "target": "x86_64-windows",
  "commit": "abc1234",
  "built_by": "windows-buffy",
  "built_at": "2026-12-17T22:00:00Z"
}
```

- `target` = `format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)` of the builder: `x86_64-windows`, `x86_64-linux`, `aarch64-linux`, ...
- `abi` = `format!("{:#018x}", hotreload::ABI_FINGERPRINT)`; `wire` = `hotreload::WIRE_VERSION`.
- `commit`, `built_by` are optional strings.

### 6.3 Status (`status.json`)

```json
{"schema":1,"app":"counter","state":"serving","generation":3,
 "current":"<sha256>","previous":"<sha256>","target":"x86_64-windows",
 "error":null,"last_swap_ms":118,"pid":4242,"updated_at":"2026-12-17T22:00:00Z"}
```

- `state`: `serving` | `no_generation` | `error`. `error` = last rejection or compiler error tail (max 2000 chars).
- `generation` counts swaps since the Receiver started (starts at 0; persists in current.json).

### 6.4 `hbuild-core` API (`crates/hbuild-core/src/`)

```rust
// manifest.rs
pub struct AppConfig { pub name: String, pub worker_manifest: PathBuf, pub worker_package: String, pub watch: Vec<PathBuf> }
pub fn load_app_config(app_dir: &Path) -> Result<AppConfig, String>;   // also finds app dir upward
pub struct GenManifest { pub hbuild: u32, pub app: String, pub sha256: String, pub artifact: String,
    pub size: u64, pub abi: String, pub wire: u32, pub target: String,
    pub commit: Option<String>, pub built_by: Option<String>, pub built_at: String }
pub fn host_target() -> String;
pub fn host_abi() -> String;
pub fn host_wire() -> u32;
pub fn find_app_dir(start: &Path) -> Result<PathBuf, String>;

// inbox.rs
pub fn hbuild_home() -> PathBuf;
pub fn app_state_dir(app: &str) -> PathBuf;
pub fn inbox_dir(app: &str) -> PathBuf;
pub fn offer_into(inbox: &Path, manifest: &mut GenManifest, artifact: &Path) -> Result<(), String>; // fills sha256/size if empty; atomic copy; manifest last
pub fn offer(app: &str, manifest: &mut GenManifest, artifact: &Path) -> Result<(), String>;
pub fn request_rollback(app: &str) -> Result<(), String>;

// verify.rs
pub fn sha256_file(path: &Path) -> Result<String, String>;
pub fn verify(manifest: &GenManifest, artifact: &Path, app: &str) -> Result<(), String>; // app, target, abi, wire, size, sha256, file name

// status.rs
pub fn now_iso() -> String;
pub fn status_path(app: &str) -> PathBuf;
pub fn write_status(app: &str, status: &Status) -> Result<(), String>;
pub fn read_status(app: &str) -> Option<Status>;

// receiver.rs
pub struct Receiver { /* private */ }
pub enum Event { Swapped { generation: u64, sha256: String }, RolledBack { generation: u64, sha256: String }, Rejected { reason: String } }
impl Receiver {
    pub fn open(app: &str) -> Receiver;        // dirs, load current.json (Reloader::open), then one poll()
    pub fn generation(&self) -> u64;
    pub fn current(&self) -> Option<&GenManifest>;
    pub fn previous(&self) -> Option<&GenManifest>;
    pub fn reloader(&self) -> Option<Arc<hotreload::Reloader>>;
    pub fn poll(&mut self) -> Option<Event>;
    pub fn rollback(&mut self) -> Result<(), String>;
    pub fn handle(&self, req: hotreload::Request) -> Result<hotreload::Response, String>;
}
pub fn spawn_poller(rx: Arc<Mutex<Receiver>>, interval: Duration, on_event: impl Fn(Event) + Send + 'static) -> std::thread::JoinHandle<()>;
```

`Receiver::poll` order:
1. `inbox/rollback.req` exists -> rollback (if previous exists), delete request, write status, return `RolledBack`.
2. `inbox/manifest.json` exists -> read. `verify` first; on fail -> `Rejected`, status.error set, manifest removed, old generation stays serving. If `sha256` == current -> drop manifest, no event (verified, so a wrong-target/bad-abi manifest is still rejected). Else `Reloader::open` (first time) or `reload_from(artifact)`; measure swap ms; write `previous.json` = old current, `current.json` = new (generation + 1), status; remove `inbox/manifest.json`; prune old artifacts; return `Swapped`.
3. Nothing -> `None`.

### 6.5 `hbuild-json` (`crates/hbuild-json/src/lib.rs`)

```rust
// worker/src/lib.rs
use hbuild_json::export_json;
fn handle(method: &str, body: serde_json::Value) -> Result<serde_json::Value, String> { /* pure logic */ }
export_json!(handle);

// host
let worker = hbuild_json::JsonWorker::new(reloader.clone());
let out = worker.call("snapshot", &serde_json::json!({"x":1}))?;   // Result<Value, String>
```

Wire: `Request::new("POST", format!("/json/{method}"))`, body = JSON bytes. Ok -> status 200 + JSON body. Err -> status 500 + `{"error":"..."}`. Host maps non-200 to `Err(error text)`.

### 6.6 CLI `hbuild` (`crates/hbuild-cli`)

```
hbuild watch [--app DIR] [--once] [--repo] [--poll-ms 250] [--sync-poll-ms 3000] [--release]
hbuild status [--app DIR] [--json]
hbuild rollback [--app DIR]
hbuild push --to <inbox-dir> --app DIR [--artifact PATH] [--release]
```

- `--app DIR` defaults to cwd (search upward for `hbuild.toml`). Exit codes: 0 ok, 1 error, 2 usage.
- `watch`: build worker (release if `--release`), offer to local inbox; print `gen <sha12> <target> offered in <ms> ms`. If the sha is already current -> `unchanged <sha12>`. Then watch `watch` paths + worker manifest; on change rebuild -> offer. Build fail: print `build failed (kept previous): <first line>`, do not offer. With `--repo`: every sync poll run `sync_once`: `git fetch --quiet`; if `HEAD` is behind `@{u}` -> `git merge --ff-only @{u}`; rebuild only if the diff (old..new) touched a watch path or the worker manifest; else `pulled <sha> -> no worker change`. Never auto-resolve conflicts. `--once`: one build + offer + exit (no watch).
- `status`: human lines or `--json` = status.json.
- `rollback`: writes `<state>/<app>/inbox/rollback.req`; the app's Receiver does it on its next poll.
- `push`: with no `--artifact`, builds the worker first; sends via `DirTransport` to `<inbox-dir>` (the other PC's inbox, e.g. a shared folder). The manifest target must match the receiver target (user's job to build for it).

### 6.7 Transport (v1.0: dir only)

```rust
// crates/hbuild-cli/src/transport.rs
pub trait Transport { fn send(&self, inbox: &Path, manifest: &mut GenManifest, artifact: &Path) -> Result<(), String>; }
pub struct DirTransport;
```

Later (1.1, no new ports): Lan Mouse bus adapter (`lan-mouse send --to`, BUS-05), BuffDeck Fleet file message.

## 7. Lanes

- **L0 local**: `hbuild watch` on the PC where the agent edits. Save -> rebuild worker crate only -> offer -> app swaps. Warm target: < 2 s after save.
- **L1 git source** (default cross-PC, works across OS): editing PC commits + pushes; other PCs run `hbuild watch --repo`; pull (ff-only) + rebuild only if worker files changed, for their own target. Warm budget: poll 3 s + fetch ~1 s + build < 5 s + swap < 0.2 s.
  - 1 agent: edits on any PC; the other PC follows through git.
  - 2 agents: each edits only its card's files on its own PC; both watch --repo; git merges disjoint files; both PCs converge on the same commit.
- **L2 artifact push** (dir): `hbuild push --to <inbox-dir>`; needs an artifact for the receiver's target (same OS or cross-compiled). Use when the receiver has no toolchain or is slow.

## 8. BuffDeck as first consumer (owner: buffdeck agent; repo github.com/bindles/buffdeck)

BuffDeck today: single crate (~600 KB Rust), gpui-kit 1.0 desktop app, 5 screens, PTY sessions, Fleet (TCP 8791, UDP 8790, HMAC message key), loopback control server (`/ctl/send|reply|cancel|retry|targets`) with `ctl.env` token.

### B1 — control slice (in 1.0)
- New workspace members: `crates/buffdeck-shared` (serde models only, NO gpui) and `crates/buffdeck-worker` (cdylib, uses `hbuild_json::export_json!`). Host = current `buffdeck` bin, embeds `hbuild_core::Receiver` (app name `buffdeck`).
- First moved logic (stateless, JSON in/out): `fleet::build_snapshot` (the `--fleet-json` shape) and pure text helpers used by control.rs (`messages_text`, `row_line`, labels, ages, summaries).
- Host keeps: tabs, PTYs, settings, stores, HTTP server. Host sends a JSON state snapshot with each call; worker returns new values/commands.
- BuffDeck shows `GEN <n>` (+ error dot) in the top bar / Fleet card; `--fleet-json` adds `hbuild: {generation, sha256, target}`.
- Files: `Cargo.toml` (workspace), `crates/buffdeck-shared/**`, `crates/buffdeck-worker/**`, `src/hbuild.rs`, `hbuild.toml`. Gate: user approval; buffdeck owns all BuffDeck edits.
- Windows BuffDeck follows WIN-02..07 (build spike, package, Fleet, login/terminal). The hbuild engine already runs on Windows.

### B2 — hot screens (1.1, design only here)
GPUI cannot load Rust view code from a cdylib (two copies of gpui, separate globals). View-model seam instead:
- Worker returns a JSON **view model** for a screen from a host state snapshot: tree of nodes (`column/row/text/button/chip/bar/card/panel/terminal_view`). Host renders nodes with gpui-kit widgets.
- User events go back as JSON (`{"event":"click","id":"start"}`); worker answers with a new view model + commands (`{"cmd":"start_session","slot":1}`) the host executes.
- Migrate one screen at a time: Stats -> Fleet -> History -> Settings -> Deck. Unmigrated screens stay in the host (need host rebuild).
- This is a real view-code rewrite; do it after B1 proves the loop.

### B3 — subsecond, time-boxed spike (not on the 1.0 path)
Dioxus `subsecond` hot-patching (jump table; functions reached through `HotFn::current` / `subsecond::call` are patched in place; driven by `dx serve --hot-patch`). Tested on Windows: see docs/SUBSECOND.md. Verdict: complementary, not superior overall. Not the hbuild engine (tip crate only, struct/TLS hazards, capturing closures silently do not patch, per-process patches do not travel to other PCs). Best use: spike S1 in 1.1 — patch a gpui `render()` body in place, zero UI rewrite; if it works it is the cheap version of B2.

## 9. Agent workflows (Freebuff; 1 or 2 agents)

App repo `AGENTS.md` rules (template in docs/AGENT-WORKFLOWS.md, W2):
- Check `~/agent2agent/a2a inbox` at task start; message peers on changes; lasting facts in notes.
- Edit only files your card owns. Commit small. Push after a narrow green check.
- `hbuild watch --repo` runs on each PC (or `hbuild watch` if single-PC). Confirm live state with `hbuild status --json`.
- Never restart the host to pick up a change; use the inbox/swap path.

**1-agent**: agent edits on its PC (L0 swap). Commits + pushes. The other PC's `hbuild watch --repo` pulls, builds its own OS target, swaps. Done.

**2-agent**: cut the task with parallel-delivery into file-disjoint cards (Owns / Reads / Do not touch). Each agent edits only its Owns on its own PC (L0 swap each). Both commit + push; git merges disjoint files; each PC's watch --repo pulls the other's commit and swaps. A conflict means the card table was wrong: stop, report, do not auto-merge. Optional: one a2a line after push (`a2a send linux-buffy "pushed <sha> <what>"`).

Rule: one writer per file at a time, on any PC. Git is the bus. The inbox is per-PC.

## 10. Stability, failure, resources

| Event | Result |
| --- | --- |
| worker edit, build ok | offer -> swap; old gen drains; generation + 1 |
| worker edit, build fails | old gen keeps serving; `status.error` = compiler tail; nothing offered |
| bad manifest (app/target/abi/wire/size/sha256) | rejected; old gen keeps serving; `status.error` set; manifest dropped |
| manifest names a path outside inbox | rejected |
| same sha offered again | dropped silently (no swap, no event) |
| app starts with no current.json | first `poll` loads an inbox offer if present |
| rollback with no previous | error in status; serving unchanged |
| git pull not fast-forward / dirty conflict | `sync_once` returns error; no merge; old gen keeps serving |
| commit did not touch worker paths | no rebuild; `pulled <sha> -> no worker change` |
| process dies mid-offer | tmp file or no manifest; next offer is clean (names are unique) |

Resource rules:
- Never rebuild the host for a hot change; only the worker crate builds (deps cached; `iron`-style fast dev optional later).
- Watcher reads only `watch` paths (content hash + stamp cache). Skip offer when sha == current.
- Receiver poll = one `exists()` per interval (500 ms); reads only when `manifest.json` exists.
- No new daemon, no new port in 1.0 (L1 = git only).
- Keep 2 artifacts. Worker state is fresh per generation by design; surviving state is the host's.

## 11. Security

- Dev tool only. Never point production config at an inbox.
- Load only trusted artifacts: inbox is in the per-user state dir; verify app/target/abi/wire/size/sha256; artifact must be a plain file name inside the inbox.
- L1 trusts the repo's git auth; L2 dir trusts the shared folder path.
- No secrets in manifests, logs, or a2a messages.

## 12. 1.0 scope

See ROADMAP.md. Later (1.1+): GPUI view-model adapter, Lan Mouse BUS / BuffDeck Fleet transports, asset-refresh lane (templates/CSS without rebuild), cross-compile helper, `hbuild log`, publish hotreload crates.

## 13. Decisions and open questions

- D1. Reuse `hotreload-cabi` as-is (git dependency pinned by rev). Do not fork.
- D2. Inbox is the single entry point for local and remote generations.
- D3. L1 (git + local build) is the cross-OS lane; L2 is same-target only.
- D4. BuffDeck B1 = control slice (stateless JSON logic), not screens.
- D5. 1.0 adds no ports, daemons, or transports beyond dir.
- Q1 (user): approve a new repo `bindles/hbuild`?
- Q2 (user): approve adding `buffdeck-worker` + `buffdeck-shared` workspace members to BuffDeck (buffdeck agent does the edits)?
- Q3 (linux-buffy): confirm iron hotreload builds on Linux and pick a card owner role.
