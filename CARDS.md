# hbuild CARDS — parallel delivery to 1.0

Plan made with the `parallel-delivery` skill (github.com/bindles/skills): contracts first, file-disjoint cards, flat waves of at most 6, one integrator pass between waves, verify claims.

Executors: workspace-capable agents only (they must write files on disk). Cards cannot spawn subagents. One working tree: the repo root.

## Status (2026-12-17, windows-buffy)

- **W0, W1, W2 delivered.** No subagent-spawning tool was available in this session, so the integrator (windows-buffy) executed the cards directly in dependency order; one owner per file held throughout.
- Integration pass: `cargo build --workspace` clean, `cargo test -p hbuild-cli` 4/4 green (sync, push, status_rollback), `bash scripts/two-clone-test.sh` exit 0, `python scripts/e2e-counter.py` PASS.
- Deviations from card text: (1) test fixture Cargo.tomls got an empty `[workspace]` table (cargo refuses to build them otherwise); (2) `Receiver::poll` verifies before the same-sha skip; (3) `cmd_sync` lives in `cmd_sync.rs` + `git.rs` and counts `worker/Cargo.toml` edits; (4) app repos must ignore `worker/Cargo.lock` (added to the two-clone script and ADOPT).
- **W3 (BuffDeck B1)**: open — gate: user approval; buffdeck agent owns edits. **W4 (CI, tag)**: open — needs repo push approval and the real Linux+Windows run.

## W0 — contracts + skeleton (integrator only, before any dispatch)

Do these yourself, then `cargo check` the workspace:

1. `git init` the repo (later: push to `bindles/hbuild`, pending user approval).
2. Workspace `Cargo.toml` + crate `Cargo.toml`s for `crates/hbuild-core`, `crates/hbuild-json`, `crates/hbuild-cli`, `examples/counter/host`, `examples/counter/worker`.
   Pin `hotreload-cabi` git rev once in `[workspace.dependencies]`: `hotreload-cabi = { git = "https://github.com/Bindles/iron", rev = "<sha>", package = "hotreload-cabi" }`.
   Exclude fixture crates from the workspace: `exclude = ["crates/hbuild-core/tests/fixtures/worker", "crates/hbuild-cli/tests/fixtures/mini-worker"]`.
3. Contract stubs, exactly the names in SPEC §6:
   - `crates/hbuild-core/src/lib.rs` (pub mods + re-exports), `manifest.rs`, `inbox.rs`, `verify.rs`, `status.rs`, `receiver.rs` — types and signatures, bodies `todo!()`.
   - `crates/hbuild-json/src/lib.rs` — `export_json!` macro shell + `JsonWorker` signatures.
   - `crates/hbuild-cli/src/lib.rs` (`pub mod build; cmd_watch; cmd_sync; cmd_push; cmd_status; transport;`), `main.rs` (arg parse + dispatch to cmd_*), and stubs `build.rs`, `cmd_watch.rs`, `cmd_sync.rs` (`SyncOutcome`, `sync_once`), `cmd_push.rs`, `cmd_status.rs`, `transport.rs` (`Transport`, `DirTransport`).
4. Fixtures (other cards fill their own fixtures, but the paths exist):
   - `crates/hbuild-core/tests/fixtures/worker/{Cargo.toml, src/lib.rs}` — cdylib using `hotreload::export_handler!`.
   - `crates/hbuild-cli/tests/fixtures/mini-worker/{Cargo.toml, src/lib.rs}` — same, tiny.
   - `examples/counter/` dir exists (the `example` card owns its contents).
5. `hbuild.toml` example in `examples/counter/` belongs to the `example` card.
6. Write README/SPEC/ROADMAP/CARDS/AGENTS (done for this draft) and share them via a2a notes.
7. `cargo check --workspace` passes (stubs compile).
8. Snapshot before dispatch: `git status --porcelain=v1 | sort > /tmp/wave-before.txt`.

## Card template (use exactly)

```
**<Card name>**
- Owns (may write): <paths or globs>
- Reads (never writes): <paths>
- Deliverable: <one observable sentence>
- Acceptance: <narrow command> -> <expected result>
- Do not touch: <sibling-owned paths>
- Work alone: you cannot spawn subagents.
- If blocked: report the blocker; do not invent a decision.
- Report: files changed · commands run with exit codes · what you did not verify
```

## W1 — foundation (4 cards, dispatch together)

**core** (do this one first; it is the longest)
- Owns (may write): `crates/hbuild-core/src/manifest.rs`, `inbox.rs`, `verify.rs`, `status.rs`, `receiver.rs`, `crates/hbuild-core/tests/**`
- Reads (never writes): `SPEC.md` §5–6.4, `crates/hbuild-core/src/lib.rs`, `crates/hbuild-core/Cargo.toml`, `crates/hbuild-core/tests/fixtures/**`
- Deliverable: complete `hbuild-core`: config/manifest, inbox offer, verify, status, Receiver (open/poll/rollback/handle/spawn_poller) per SPEC 6.4.
- Acceptance: `cargo test -p hbuild-core` -> unit tests pass and `tests/swap.rs` builds fixture worker gen A and gen B, offers B, `poll()` returns `Swapped`, `handle()` returns B's text; corrupt offer -> `Rejected` and gen A still answers.
- Do not touch: `crates/hbuild-json/**`, `crates/hbuild-cli/**`, `examples/**`, root `Cargo.toml`, `crates/hbuild-core/src/lib.rs`, `crates/hbuild-core/tests/fixtures/**`
- Work alone; if blocked, report; report files changed, commands + exit codes, what you did not verify.

**json**
- Owns (may write): `crates/hbuild-json/src/lib.rs`, `crates/hbuild-json/tests/**`, `crates/hbuild-json/tests/fixtures/**`
- Reads (never writes): `SPEC.md` §6.5, `crates/hbuild-json/Cargo.toml`, `crates/hbuild-core/src/receiver.rs`
- Deliverable: `export_json!` worker macro + `JsonWorker::new/call` over the hotreload protocol (method -> `/json/<method>`; 200 JSON ok; 500 `{"error"}`).
- Acceptance: `cargo test -p hbuild-json` -> fixture worker built twice (A then B), call returns A then B JSON; error path returns `Err(text)`.
- Do not touch: `crates/hbuild-core/**`, `crates/hbuild-cli/**`, `examples/**`, root `Cargo.toml`
- Work alone; if blocked, report; full report format.

**cli-watch**
- Owns (may write): `crates/hbuild-cli/src/build.rs`, `crates/hbuild-cli/src/cmd_watch.rs`, `crates/hbuild-cli/tests/watch_once.rs`, `crates/hbuild-cli/tests/fixtures/mini-worker/**`
- Reads (never writes): `SPEC.md` §6.6, `crates/hbuild-cli/src/lib.rs`, `main.rs`, `crates/hbuild-core/src/inbox.rs`, `crates/hbuild-core/src/manifest.rs`
- Deliverable: `build_worker(app) -> Result<GenManifest+artifact path>` and `watch(args)`: initial build, offer, `unchanged` skip, continuous watcher (hotreload `Watcher`), `--once`; calls `crate::cmd_sync::sync_once` every `--sync-poll-ms` when `--repo`.
- Acceptance: `cargo test -p hbuild-cli --test watch_once` -> `watch --app <tmp> --once` writes `inbox/manifest.json` + artifact with the right sha; second run prints `unchanged`.
- Do not touch: `cmd_sync.rs`, `cmd_push.rs`, `cmd_status.rs`, `transport.rs`, `main.rs`, `lib.rs`, `crates/hbuild-core/**`, `examples/**`, root `Cargo.toml`
- Work alone; if blocked, report; full report format.

**example**
- Owns (may write): `examples/counter/**`
- Reads (never writes): `SPEC.md` §6.1, §6.5, §6.6; `crates/hbuild-json/src/lib.rs` (contract)
- Deliverable: `examples/counter/hbuild.toml`, `worker/` (cdylib using `export_json!`: commands `inc`, `dec`, `value`, `greet`), `host/` (uses `Receiver::open("counter")` + `JsonWorker`; stdin lines `inc|dec|value|greet <name>|quit`; prints `gen <n>: <text>`; `--state-dir` or `HBUILD_HOME`).
- Acceptance: `cargo build -p counter-host -p counter-worker` -> ok; `printf 'inc\nvalue\nquit\n' | cargo run -q -p counter-host` runs and prints usage/answer lines (a gen line appears once a worker is offered).
- Do not touch: `crates/**`, root `Cargo.toml`, `README.md`
- Work alone; if blocked, report; full report format.

### W1 integration pass (integrator)
- `git status --porcelain=v1 | sort > /tmp/wave-after.txt`; `comm -13 /tmp/wave-before.txt /tmp/wave-after.txt` must match the four cards' reports.
- `cargo fmt --check`, `cargo build --workspace`, `cargo test --workspace`.
- Combined M1 acceptance on Windows: run `counter-host` with `HBUILD_HOME=<tmp>`, `hbuild watch --app examples/counter --once`, send `value`; edit worker text; `--once` again; send `value` -> new text at gen 2; break worker -> old text stays.
- Only then dispatch W2.

## W2 — lanes, CLI, docs (4 cards)

**cli-sync** (longest)
- Owns (may write): `crates/hbuild-cli/src/cmd_sync.rs`, `crates/hbuild-cli/src/git.rs`, `crates/hbuild-cli/tests/sync.rs`, `scripts/two-clone-test.sh`
- Reads (never writes): `SPEC.md` §7 L1, §6.6, `crates/hbuild-cli/src/cmd_watch.rs`, `crates/hbuild-core/src/manifest.rs`
- Deliverable: `sync_once(app_dir) -> SyncOutcome` (UpToDate | Pulled { commit, worker_changed } | Error(String)) per SPEC 6.6; `worker_changed` = `git diff --name-only old..new -- <watch paths + worker manifest>` non-empty; `--ff-only` only; never resolves conflicts. Script `scripts/two-clone-test.sh`: bare repo + two clones, edit in A, push, sync B -> B's inbox gets a new offer; edit in B, push, sync A -> same.
- Acceptance: `cargo test -p hbuild-cli --test sync` -> pass; `bash scripts/two-clone-test.sh` -> exit 0 with two "offered" lines.
- Do not touch: `crates/hbuild-core/**`, `crates/hbuild-json/**`, `examples/**`, `cmd_watch.rs`, `cmd_push.rs`, `cmd_status.rs`, `main.rs`, `lib.rs`, root `Cargo.toml`
- Work alone; if blocked, report; full report format.

**cli-push**
- Owns (may write): `crates/hbuild-cli/src/transport.rs`, `crates/hbuild-cli/src/cmd_push.rs`, `crates/hbuild-cli/tests/push.rs`
- Reads (never writes): `SPEC.md` §6.7, `crates/hbuild-cli/src/build.rs`, `crates/hbuild-core/src/inbox.rs`
- Deliverable: `Transport` trait + `DirTransport`; `cmd_push::run(to, app, artifact, release)`: build if no artifact, then send manifest+artifact to `<to>` inbox (atomic, manifest last).
- Acceptance: `cargo test -p hbuild-cli --test push` -> files land in target inbox with matching sha; bad target path -> Err.
- Do not touch: `crates/hbuild-core/**`, `crates/hbuild-json/**`, `examples/**`, `cmd_watch.rs`, `cmd_sync.rs`, `cmd_status.rs`, `main.rs`, `lib.rs`, root `Cargo.toml`
- Work alone; if blocked, report; full report format.

**cli-status**
- Owns (may write): `crates/hbuild-cli/src/cmd_status.rs`, `crates/hbuild-cli/tests/status_rollback.rs`
- Reads (never writes): `SPEC.md` §6.3, §6.6, `crates/hbuild-core/src/status.rs`, `receiver.rs`, `inbox.rs`
- Deliverable: `status(app, json) -> Result<String, String>` (human lines or status.json), `rollback(app) -> Result<(), String>` (writes `inbox/rollback.req`).
- Acceptance: `cargo test -p hbuild-cli --test status_rollback` -> Receiver with gen A then B; rollback via `rollback(app)` + `poll()` -> `RolledBack`, current = A, previous = B; status text shows generation and hash.
- Do not touch: `crates/hbuild-core/**`, `crates/hbuild-json/**`, `examples/**`, `cmd_watch.rs`, `cmd_sync.rs`, `cmd_push.rs`, `transport.rs`, `main.rs`, `lib.rs`, root `Cargo.toml`
- Work alone; if blocked, report; full report format.

**docs-adopt**
- Owns (may write): `docs/ADOPT.md`, `docs/AGENT-WORKFLOWS.md`, `docs/TWO-PC-CHECKLIST.md`
- Reads (never writes): `README.md`, `SPEC.md`, `ROADMAP.md`, `crates/hbuild-cli/src/main.rs` (usage text)
- Deliverable: ADOPT (add hbuild to an app: hbuild.toml, worker crate, host embed with Receiver + JsonWorker, CI job that offers 2 generations and swaps); AGENT-WORKFLOWS (1-agent runbook, 2-agent runbook with card table example, AGENTS.md template for app repos, a2a handoff lines); TWO-PC-CHECKLIST (human steps for Linux+Windows).
- Acceptance: the three files exist; every `hbuild` command they show exists in SPEC 6.6 / `hbuild --help` (integrator reviews).
- Do not touch: `crates/**`, `examples/**`, `README.md`, `SPEC.md`, `ROADMAP.md`, `CARDS.md`, `AGENTS.md`
- Work alone; if blocked, report; full report format.

### W2 integration pass (integrator)
- Delta check; `cargo fmt --check`, `cargo build --workspace`, `cargo test --workspace`; run `scripts/two-clone-test.sh`.
- Combined M2/M3/M4 acceptance on Windows: `hbuild watch` live swap loop; `hbuild status --json` equals status.json; rollback; `hbuild push` into a second `HBUILD_HOME` inbox -> second Receiver swaps.
- Real two-PC run with linux-buffy (Linux + Windows): record timestamps + shas in a2a note `hotpush-evidence`.

## W3 — BuffDeck B1 (separate repo, buffdeck's own integrator)

Gate: user approval. Scope in SPEC §8 B1. Not part of this repo's card table; buffdeck cuts its own cards (`crates/buffdeck-shared`, `crates/buffdeck-worker`, `src/hbuild.rs`, `hbuild.toml`, Cargo workspace).

## W4 — 1.0 close (integrator)

- CI `.github/workflows/ci.yml`: fmt, clippy, `cargo test --workspace` on ubuntu-latest + windows-latest.
- Tag `v1.0.0`; a2a note `hotpush-evidence` with the two-PC checklist result.

## Dispatch checklist (copy for the run)

- [ ] W0 contracts compile; seams named in SPEC §6
- [ ] Card table complete; no path in two `Owns` rows (check: core, json, cli-watch, example / sync, push, status, docs)
- [ ] No card owns build output; card acceptance is narrow
- [ ] File-work cards use a workspace-capable agent; owned files exist on disk after the wave
- [ ] Every card clears the size floor; ≤6 per wave
- [ ] Pre-wave `git status` snapshot taken
- [ ] Integration pass scheduled after each wave
- [ ] Final check on the combined tree
