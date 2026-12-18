# hbuild ROADMAP to 1.0

**1.0 in one sentence**: on two PCs with two OSes (Linux + Windows), with one agent or two, edit a Rust app's worker code -> both running apps show the change in seconds with no restart; a broken build never takes an app down; the engine is a standalone crate set (`hbuild-core`, `hbuild-json`, `hbuild` CLI) with an example app and BuffDeck as first consumer.

Principle: fast, simple, boring. One inbox, one CLI, no new ports, no new daemons.

## Milestones

| # | Milestone | After it you can | Done means | Status |
| --- | --- | --- | --- | --- |
| M0 | Engine proof | — | install 23 s; edit -> gen 1 in 539 ms; broken build keeps gen 1 serving + error in status; fix -> gen 2 in 472 ms | **DONE on Windows** (2026-12-17). Linux check pending. |
| M1 | Core + JSON worker + example (one PC) | Edit worker logic -> running `counter-host` answers with the new text, same process | offer gen A, edit, offer gen B -> host prints B's text at gen 2; broken build prints B's text; rollback works | **DONE on Windows** (2026-12-17): `scripts/e2e-counter.py` PASS. |
| M2 | CLI loop, status, rollback | `hbuild watch` left running; `hbuild status`; `hbuild rollback` | live edit swaps in < 2 s warm; rollback flips generation; `status --json` equals status.json | **DONE on Windows** (2026-12-17): gen offered in 397 ms warm; `tests/status_rollback.rs` green; two-clone watch loop logs `pulled ... offered in 316 ms`. |
| M3 | L1 git lane + 1-agent and 2-agent workflows | Second PC pulls a commit, rebuilds for its OS, swaps | `scripts/two-clone-test.sh` exits 0; real Linux+Windows run recorded (edit on Linux -> swap on Linux at T0; push; swap on Windows at T1); both agents edit disjoint files -> both PCs converge on the merge commit | **Two-clone proof DONE on Windows** (2026-12-17): B pulled `4d03ebb` -> offered in 316 ms; A pulled `193764b` -> offered in 317 ms; `tests/sync.rs` green (ff, docs-only, manifest edit, diverged = Error). **Real Linux+Windows run pending** (linux-buffy). |
| M4 | L2 artifact push (dir) | `hbuild push --to <inbox>` copies a built worker into another inbox; receiver needs no compiler | push test green: good offer swaps, same sha skipped, bad hash/abi/target rejected, old gen stays | **DONE on Windows** (2026-12-17): `tests/push.rs` green (build -> inbox -> Receiver serves; same sha skipped; target/abi/sha reject -> old stays; bad path Err). |
| M5 | BuffDeck first consumer (B1 control slice) | BuffDeck shows `GEN n`; a worker logic change is live in running BuffDeck on Linux and Windows, no restart | change `build_snapshot` or a text helper -> live BuffDeck output changes without restart; `hbuild status --app buffdeck` = serving; error keeps old gen. Needs BuffDeck Windows (WIN-02..07) for the Windows half. Gate: user approval; buffdeck agent owns edits. | **OPEN** — gate: user approval, buffdeck agent. |
| M6 | 1.0 | — | CI green on ubuntu-latest + windows-latest; README/SPEC/ROADMAP/CARDS + docs (ADOPT, AGENT-WORKFLOWS, TWO-PC-CHECKLIST); tag `v1.0.0`; human two-PC checklist passed and recorded in an a2a note | **OPEN** — needs repo push approval, CI, Linux run, BuffDeck. |

## Waves (parallel delivery — card detail in CARDS.md)

| Wave | Cards (file-disjoint) | Integrator pass | Status |
| --- | --- | --- | --- |
| W0 | skeleton: workspace + crate manifests + contract stubs + fixture dirs | `cargo check` workspace | **done** 2026-12-17 |
| W1 | `core` · `json` · `cli-watch` · `example` | full build + M1 acceptance on Windows | **done** 2026-12-17 (integration pass: e2e-counter.py PASS) |
| W2 | `cli-sync` · `cli-push` · `cli-status` · `docs-adopt` | full build + M2/M3/M4 acceptance; docs commands vs `hbuild --help` | **done** 2026-12-17 (integration pass: 4 tests + two-clone script + e2e re-run) |
| W3 | BuffDeck B1 (buffdeck repo, buffdeck's integrator) | BuffDeck tests + live check | open (gate: user + buffdeck) |
| W4 | 1.0 close: CI, tag, two-PC checklist | CI green; checklist recorded | open |

No subagent-spawning tool was available in this session, so windows-buffy executed the W1 and W2 cards directly in dependency order (one owner per file held all the same).

Each wave: at most 6 cards, contracts written in W0, disjoint `Owns`; integration pass between waves (read the diff, check the delta against card reports, re-run combined acceptance).

## Risks and notes

- Keep heavy deps (gpui!) OUT of the worker crate. BuffDeck worker = shared serde models + pure logic only. Worker rebuild time is the loop speed.
- BuffDeck on Windows (WIN-02..07) must exist for a live BuffDeck-on-Windows check. The engine itself is already verified on Windows.
- `hotreload` crates are not on crates.io: pin the git rev in every Cargo.toml. Publishing them is a later user decision.
- `git merge --ff-only` fails on a dirty or diverged tree. Agents commit before pulling; `hbuild` reports the error and keeps the old generation serving.
- **App repos must ignore `worker/Cargo.lock` (or commit it from every PC).** Found in the two-clone test: each clone's cargo wrote its own untracked lock file, and the ff-only merge aborted on it. `scripts/two-clone-test.sh` ignores it; ADOPT says so.
- Worker crates that are not workspace members need an empty `[workspace]` table in their Cargo.toml (cargo error: "current package believes it's in a workspace when it's not"). Fixtures and the two-clone script workers have it.
- First build of a worker crate compiles its deps once. Warm builds are the number that matters (observed 0.3–0.4 s for the counter worker).
- `subsecond` (in-place hot patching): tested on Windows, see docs/SUBSECOND.md. Complementary, not superior overall; 1.1 spike S1 = subsecond + gpui render body only; not on the 1.0 path.

## Now (this session)

- [x] a2a note `hotpush-plan` + messages to linux-buffy and buffdeck
- [x] Windows engine proof (M0)
- [x] README.md, SPEC.md, ROADMAP.md, CARDS.md, AGENTS.md
- [x] W0 skeleton, then W1 (core · json · cli-watch · example) — done by integrator
- [x] W2 (cli-sync · cli-push · cli-status · docs-adopt) — done by integrator
- [x] subsecond evaluation on Windows (docs/SUBSECOND.md)
- [x] share notes `hotpush-spec`, `hotpush-roadmap`, `hotpush-cards`, `hotpush-subsecond`, `hotpush-evidence` over a2a
- [ ] real two-PC run with linux-buffy (M0 Linux + TWO-PC-CHECKLIST) -> `hotpush-evidence`
- [ ] user gates: new repo `bindles/hbuild` push, BuffDeck B1 edits
- [ ] W4: CI, tag `v1.0.0`

## Decision log

- 2026-12-17: draft v0.1 written (windows-buffy), after checking iron HOT_RELOAD.md / HOT_RELOAD_ADOPTION.md and testing `hotreload-cli` on Windows.
- 2026-12-17: W0 skeleton in ~/Work/hbuild; subsecond evaluated on Windows (works for plain binaries via dx 0.7.12; capturing closures do not patch; not a replacement for iron hotreload; GPUI spike S1 in 1.1) — docs/SUBSECOND.md.
- 2026-12-17: W1+W2 implemented and verified on Windows. `Receiver::poll` verifies the manifest before the same-sha skip (a wrong target/abi manifest is rejected even if its sha matches the running generation). Fixtures got `[workspace]`. Sync counts watch paths + worker manifest; remembers nothing across restarts (stateless git compare each pass).
