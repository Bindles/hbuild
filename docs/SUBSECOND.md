# Subsecond evaluation — does it beat iron's hot reload?

2026-12-17 · tester windows-buffy · Windows 11 x86_64 (ASUS-TUF-Z790)
Tested: **dx 0.7.12** (prebuilt `dx-x86_64-pc-windows-msvc.zip`, sha256 `62a57606…`), **subsecond 0.7.10**, **dioxus-devtools 0.7.10**.
Latest on crates.io: subsecond `0.8.0-alpha.4` (0.8 is still alpha), stable `0.7.10`.
Spike files: `~/Work/subsecond-spike/` (app/, tools/dx.exe, dx-serve*.log).

## TL;DR

- **Subsecond works on Windows for a plain Rust binary.** Edit a hot function -> the same process runs the new code in ~0.4–0.6 s. State is kept. A broken build keeps the old code running; fixing it patches live.
- It needs the Dioxus CLI (`dx serve --hot-patch`) + `dioxus-devtools::connect_subsecond()` + marked hot call sites. It is experimental (dx help: "may lead to unexpected segfaults or crashes in development").
- **It is not a drop-in replacement for iron's hotreload as the base of hbuild.** Only the "tip" crate (the one with main.rs) is patchable. Struct layout changes are unsafe. Thread-locals in the tip crate reset. Capturing closures silently do not patch. Delivery is local to one dx devserver and one pid — nothing crosses to another PC.
- **Its one unique strength:** no host/worker split and full state retention. That makes it a serious candidate for a **GPUI UI patch lane** (patching `render()` bodies) — the one thing iron's generation swap cannot do cheaply for BuffDeck.
- **Verdict: complementary, not superior overall.** iron hotreload stays the hbuild engine. Time-box a subsecond + gpui spike in 1.1.

## What I ran (measured)

Setup: plain binary crate (no Dioxus dependency) with `dioxus-devtools = "=0.7.10"`, `subsecond = "0.7.10"`, `dioxus-cli-config = "=0.7.10"`. Main calls `dioxus_devtools::connect_subsecond()` once. Run: `dx serve --hot-patch --open false --interactive false` (no `--desktop`, no Dioxus.toml needed). dx connects the app to `ws://127.0.0.1:8080/_dioxus?aslr_reference=…&build_id=0&pid=…`.

| # | What | Result |
| --- | --- | --- |
| 1 | Cold `dx serve` on the spike app | first build 9.2 s; warm launches 0.9–1.1 s |
| 2 | Named fn `tick(n)` called via `subsecond::HotFn::current(tick).call((n,))`; edit a string in it | **patched**: same PID (one start line), ticks continued 47 -> 48, `Hot-patching: src\main.rs took 308 ms` at 20.15 s, new text at 20.38 s (~0.4 s after save) |
| 3 | Non-capturing closure `subsecond::call(|| { println!("…") })`; edit the string | **patched live** (same PID): Q1 -> Q2, Q3 -> Q4 |
| 4 | Capturing closure `subsecond::call(|| { println!("… tick={n}") })`; edit the string | **NOT patched.** HotReload message arrived, `for_pid` matched, `apply_patch` returned Ok, output stayed old. Same process showed Q4 (non-capturing, patched) and R1 (capturing, stale) side by side -> per-call-site granularity |
| 5 | Compile error in the hot code | dx logs `Build failed`; old code keeps running; same PID |
| 6 | Fix the error | next edit patches live (`Hot-patching … 274 ms`), same PID, new text; no relaunch |
| 7 | Same run without `--desktop` | identical: patches apply; no platform flag needed for a plain binary |

Patch compile + link time observed: **270–490 ms** (ThinLink incremental). New code visible ~0.4–0.6 s after the save.

Gotchas found in the spike:
- **Capturing closures do not patch** (silently — `apply_patch` reports ok). Put the hot code in a named function and pass captured values as arguments (`HotFn::current(tick)`), or use a non-capturing closure.
- Git Bash `sed -i` leaves a temp file (`src/sedXXXX`); dx's watcher saw that path and built a patch for the wrong file. Edit files directly (editor or agent file tools), not `sed -i`.
- Verbose logs (`--verbose` + `DIOXUS_LOG=debug`) were needed to diagnose: they print `New devtool websocket connection: Query(ConnectionQuery { aslr_reference, build_id: Some(BuildId(0)), pid })` and `Hot-patching: src\main.rs took Nms`.

## How it works (0.7.x source + docs)

- `subsecond::call` / `HotFn::current` mark a hot point. Each call goes through `HotFn::try_call`, which looks up the current function pointer in a global jump table (`APP_JUMP_TABLE`).
- On save, dx recompiles only the changed functions (ThinLink linker wrapper), links them into `lib<app>-patch-<n>.dll` against addresses of the running binary, and sends a `DevserverMsg::HotReload { jump_table, for_pid, for_build_id }` over the devserver websocket. `connect_subsecond()` receives it and calls `subsecond::apply_patch(jump_table)`: load the DLL, adjust addresses by the ASLR offset (main-based), swap the table atomically.
- If code *above* a hot call changed, the call panics with `HotFnPanic`; `subsecond::call` catches it and retries at that boundary (state there is rebuilt). Changes *inside* a hot function do not rewind — the tick counter continued.
- Active only with `debug_assertions` (dev builds). Release builds run plain code.
- Documented limits: only the "tip" crate (the crate with main.rs) is patched — other workspace crates are ignored; struct layout/alignment changes are unsafe unless the framework re-instances state; statics are tracked but not destructed and static initializers do not change; thread-locals in the tip crate reset on patch; every function pointer counts as "new".
- The devtools websocket has no auth: "doesn't use any form of security or protocol, so it's not safe to expose to the internet" (source comment). Local dev only.

## Comparison

| Aspect | iron hotreload (generation swap) | subsecond (ThinLink hot patch) |
| --- | --- | --- |
| Mechanism | host keeps process; worker `cdylib` rebuilt and swapped behind a C ABI + JSON envelope; old gen drains then unloads | jump table: changed functions compiled into a patch DLL, linked to the running binary's addresses; call sites route through `subsecond::call` / `HotFn` |
| App shape | needs host / worker split; worker = separate crate; state must live in host | any Rust binary; no crate split; mark hot call sites; state stays in place |
| What can change | any code inside the worker crate (types, state shape, routes) | only the tip crate; struct layout changes unsafe; TLS reset; other crates ignored |
| State | fresh worker state per generation (by design); host state survives | all in-memory state survives; changes above a call rewind to that call |
| Failure | failed build keeps old gen; verified Windows | failed build keeps old process; recovery patches live; verified Windows |
| Boundary | JSON request/response (bytes), v2 stream, Axum adapter, browser refresh client + error overlay | direct function calls, no envelope; terminal errors only for non-Dioxus apps |
| Tooling | `hotreload` CLI (git install, no linker wrapper), CargoBuilder, content Watcher | Dioxus CLI `dx` + ThinLink linker + devserver websocket + `dioxus-devtools`; `--hot-patch` is experimental |
| Cross-PC | generations are plain files/bytes — hbuild pushes them (git lane / dir lane) | patches are per-process (ASLR base, build id, pid, local ws). Not portable; nothing to push |
| GPUI / desktop UI | needs view-model seam (rewrite) — worker cannot hold gpui types | could patch `render()` bodies in place with no UI rewrite (not tested on gpui yet) |
| Maturity | documented, benchmarked, dev-tool scope, your own repo | experimental, active, big user base (4M downloads), documented footguns |

## What this means for iron and hbuild

- **iron (HTTP servers):** keep hotreload as the base. It swaps the whole worker crate behind a stable boundary, so arbitrary handler/type changes are safe; it has the browser refresh client, error overlay, CSS swap, content watcher. Subsecond's `serve_subsecond` exists for axum, but its limits (tip crate only, struct/TLS hazards, dx/ThinLink dependency, experimental, no overlay) make it a poor default for iron apps. Optional inner-loop experiment, not a replacement.
- **BuffDeck (GPUI):** subsecond is the only tested route that could patch `render()` code in place with zero UI rewrite and full state. Untested with gpui: needs `render` reached through a hot point (e.g. wrap the screen body in a named fn and call it via `HotFn::current`), run under `dx serve --hot-patch`, edit, see the window update. Risks: experimental CLI, unsafe struct-layout edits, gpui types live in a dependency crate (fine — only the tip body changes). If it works it is the cheap version of B2 ("hot screens"); the view-model seam stays the robust fallback.
- **hbuild cross-PC:** subsecond stays out of the 1.0 path. Generations travel; patches do not.

## Recommendation

1. Keep iron hotreload as the hbuild engine. 1.0 unchanged.
2. Add a time-boxed spike **S1 (1.1): subsecond + gpui** on a tiny gpui app with one hot `render`. Success = window text changes without restart in < 1 s, 10 edits in a row, no crash. Failure = drop it.
3. Do not make dx / ThinLink a dependency of iron or hbuild.

## Sources

- docs.rs/subsecond 0.7.10: usage, how it works, limits, platform support.
- github.com/DioxusLabs/dioxus tag v0.7.12: `packages/cli` (serve/mod.rs, serve/runner.rs, serve/server.rs, build/context.rs, build/builder.rs, cli/hotpatch.rs), `packages/subsecond/subsecond/src/lib.rs`, `packages/devtools/src/lib.rs`, `packages/devtools-types/src/lib.rs`.
- crates.io: subsecond (0.8.0-alpha.4 / 0.7.10), dioxus-devtools (0.7.10).
- Spike logs: `~/Work/subsecond-spike/dx-serve5.log` (diagnostics), `dx-serve6.log` (named fn), `dx-serve7.log` (closures + error recovery), `dx-serve8.log` (no --desktop).
