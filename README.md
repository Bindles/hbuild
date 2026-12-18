# hbuild

**Edit once. Every PC is live.**

hbuild is a development loop for Rust apps that run on more than one PC.
Change the code. The running app on every PC shows the change in seconds.
No app restart. No lost state. Linux and Windows.

## The idea (4 lines)

- An app has a **host** and a **worker**. The host keeps what must survive: window, terminal sessions, state, database.
  The worker is a small shared library with the code you change most (logic, later screens).
- `hbuild watch` rebuilds only the worker when a file changes, and drops the new build in the app's **inbox**.
- The running app sees the new build in its inbox and **swaps** it in. The old build keeps serving if the new build fails.
- The other PC gets the change through git. Each PC builds for its own OS. No cross-compile needed.

One agent or two agents: same loop. Two agents just agree who owns which files.

## Daily use

On each PC, in the app repo:

    hbuild watch          # leave running: build worker on change, drop in local inbox
    hbuild watch --repo   # same, plus pull new commits and rebuild when worker files changed

Check it:

    hbuild status                   # generation, hash, target, last error
    hbuild rollback                 # go back one generation
    hbuild push --to <inbox-dir>    # send a built worker to another PC's inbox (same target)

That is the whole loop. Edit. Save. Look at the app.

## Try it (in this repo)

    cargo build --workspace
    ./target/debug/hbuild watch --once --app examples/counter    # offer gen 1 to the local inbox
    ./target/debug/counter-host                                  # type: value, inc, value
    # edit examples/counter/worker/src/lib.rs ("worker v1" -> "worker v2"), then:
    ./target/debug/hbuild watch --once --app examples/counter    # offer gen 2
    # the running host prints [gen 2] swapped; `value` shows the new worker, the count is kept

To add hbuild to your own app: [docs/ADOPT.md](docs/ADOPT.md).
Two agents on two PCs: [docs/AGENT-WORKFLOWS.md](docs/AGENT-WORKFLOWS.md) and [docs/TWO-PC-CHECKLIST.md](docs/TWO-PC-CHECKLIST.md).

## What 1.0 is

- `hbuild` CLI + `hbuild-core` library + `hbuild-json` adapter, built on iron's `hotreload` crate (same generation-swap engine, not forked).
- Runs on Windows and Linux.
- Lane 1 (source): git is the bus; each PC builds its own target. Works across OS.
- Lane 2 (artifact): push a built worker to another inbox (shared folder). No compiler needed on the receiver.
- One example app (`examples/counter`) and BuffDeck as the first real consumer (control slice).
- Extracted for any Rust app: a JSON worker adapter plus a 5-line host embed.

Not in 1.0: hot-swapping GPUI screens (view-model adapter, 1.1), new network ports or daemons, production deploys.

## Status (2026-12-17)

Engine proof — iron `hotreload-cli` installed from git in 23 s; the Axum demo worker on Windows 11:

| Step | Result |
| --- | --- |
| Start demo | generation 0 on 127.0.0.1:3917 |
| Edit guest string | swapped to generation 1 in 539 ms, same listener |
| Add a compile error | generation 1 kept serving; error in `/__hotreload/status` |
| Fix the error | swapped to generation 2 in 472 ms |

hbuild's own loop (Windows 11, windows-buffy):

| Check | Result |
| --- | --- |
| `python scripts/e2e-counter.py` | gen 1 -> edit -> gen 2 offered in 397 ms; running host swapped live and kept its count; broken build kept gen 2 serving; rollback -> gen 3 (worker v1) live; `PASS` |
| `bash scripts/two-clone-test.sh` | bare origin + 2 clones: clone B `pulled 4d03ebb -> worker changed; rebuilding`, gen offered in 316 ms; clone A `pulled 193764b`, gen offered in 317 ms |
| `cargo test -p hbuild-cli` | 4 tests pass: git sync (fast-forward + divergence), push/verify/reject, status/rollback |
| Subsecond | works on Windows for plain binaries (dx 0.7.12), but not a replacement for iron hotreload — [docs/SUBSECOND.md](docs/SUBSECOND.md) |

Linux check and the real two-PC run: pending (linux-buffy) — steps in [docs/TWO-PC-CHECKLIST.md](docs/TWO-PC-CHECKLIST.md).

## Docs

- [SPEC.md](SPEC.md) — how it works, contracts, failure rules
- [ROADMAP.md](ROADMAP.md) — the plan to 1.0
- [CARDS.md](CARDS.md) — the work cut for parallel delivery
- [AGENTS.md](AGENTS.md) — rules for agents
- [docs/ADOPT.md](docs/ADOPT.md) — add hbuild to an app (config, worker, host embed, CI)
- [docs/AGENT-WORKFLOWS.md](docs/AGENT-WORKFLOWS.md) — 1-agent and 2-agent runbooks
- [docs/DUAL-OS-HOT-RELOAD.md](docs/DUAL-OS-HOT-RELOAD.md) — the Linux + Windows loop on one page (`scripts/two-pc-evidence.py` records it)
- [docs/TWO-PC-CHECKLIST.md](docs/TWO-PC-CHECKLIST.md) — the Linux + Windows proof checklist
- [docs/SUBSECOND.md](docs/SUBSECOND.md) — subsecond test on Windows + comparison with iron hot reload
