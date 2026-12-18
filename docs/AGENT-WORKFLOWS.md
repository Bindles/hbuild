# Agent workflows — 1 agent or 2+, 2 PCs

How agents (Freebuff or any coding agent) get a change from an editor to every running app
on Linux and Windows. The bus is **git** (L1) or an **inbox folder** (L2); the live swap is
hbuild. No new ports, no daemons.

## Before anything

On each PC:

- `hbuild` is built (`cargo build --workspace` in hbuild) or installed (`cargo install --path crates/hbuild-cli`).
- The app repo is cloned; `hbuild.toml` + worker crate exist (docs/ADOPT.md).
- `.gitignore` ignores `worker/Cargo.lock` and `/target` (or the lock file is committed on both PCs).
- Agents know the mailbox: `a2a inbox` and notes `hotpush-spec`, `hotpush-roadmap`, `hotpush-cards`.

Leave one watcher running per PC per app:

    hbuild watch --repo --app <app-repo>        # L0 local edits + L1 git pull
    # or without --repo if this PC only pulls by hand:  hbuild watch --app <app-repo>

The host app (or the example host) is running with the `Receiver` poller.

## 1-agent workflow (either PC)

1. Agent edits the worker (or any app file) on whichever PC it runs on.
2. `hbuild watch` sees the save: worker rebuild -> offer -> app swaps locally (`[gen n] swapped`).
3. Agent commits and pushes: `git add <files> && git commit -m "..." && git push`.
4. The other PC's `hbuild watch --repo` pulls the commit. If worker files changed it rebuilds
   for its own OS and offers; the app there swaps.
5. If the other PC was off: it catches up next time `hbuild watch --repo` starts, and the
   running app swaps on the next poll (or on its next start).

Nothing to coordinate. Git is the bus. Optional courtesy line: `a2a send <other> "pushed <sha> <what>"`.

## 2-agent workflow (Linux agent + Windows agent, or any two)

1. **Cut the task with parallel-delivery**: file-disjoint cards (`Owns` / `Reads` / `Do not touch`),
   at most 6 per wave, contracts first. Example card table:

   | Card | PC / agent | Owns (may write) | Reads (never writes) | Acceptance |
   | --- | --- | --- | --- | --- |
   | core | windows-buffy | `crates/hbuild-core/**` | SPEC §6.1–6.4 | `cargo test -p hbuild-core` |
   | json | windows-buffy | `crates/hbuild-json/**` | SPEC §6.5 | `cargo test -p hbuild-json` |
   | cli-watch | windows-buffy | `crates/hbuild-cli/src/build.rs`, `cmd_watch.rs` | SPEC §6.6 | `hbuild watch --once` offers |
   | cli-sync | linux-buffy | `crates/hbuild-cli/src/cmd_sync.rs`, `git.rs`, `tests/sync.rs`, `scripts/two-clone-test.sh` | SPEC §7 L1 | `cargo test -p hbuild-cli --test sync` |
   | cli-push | linux-buffy | `transport.rs`, `cmd_push.rs`, `tests/push.rs` | SPEC §6.7 | `cargo test -p hbuild-cli --test push` |
   | cli-status | linux-buffy | `cmd_status.rs`, `tests/status_rollback.rs` | SPEC §6.3 | `cargo test -p hbuild-cli --test status_rollback` |

2. Each agent writes **only its Owns** on its own PC. `hbuild watch` (L0) shows local changes at once.
3. Each agent commits small and pushes often. `hbuild watch --repo` on the other PC pulls; if the
   worker changed it rebuilds for its OS and the app swaps. Non-worker changes (docs, host code)
   pull without a rebuild (`pulled <sha> -> no worker change`).
4. **Push rejected (the other agent pushed first)**: `git pull --ff-only`, then push again.
   Disjoint files merge cleanly. If the pull fails (diverged / dirty collision), STOP and report;
   hbuild never merges or resolves conflicts.
5. **Interface changes** (the JSON request/response shape between host and worker): one card owns
   both sides, or the integrator lands host + worker in the same commit. A half-changed envelope
   is a runtime `Err(text)` from the worker, not a crash.
6. After a push, one a2a line: `a2a send windows-buffy "pushed 4d03ebb worker: snapshot now returns text+meta"`.
7. At the end of a wave the integrator pulls both sides, runs the combined checks, and records
   evidence in a2a note `hotpush-evidence`.

### What goes wrong (and the rule)

| Symptom | Cause | Rule |
| --- | --- | --- |
| `git merge --ff-only` fails: untracked file would be overwritten (`worker/Cargo.lock`) | each PC's cargo wrote its own lock file | ignore `worker/Cargo.lock` in `.gitignore` (or commit it from both PCs) |
| `hbuild sync: ... diverged; not pulling` | both PCs committed and only one pushed | the one that is behind runs `git pull --ff-only` (or `git pull --rebase`) by hand, then push |
| Two agents edited the same file | card table was wrong | stop, report the card table; never auto-merge |
| Worker returns `Err("unknown method ...")` or missing field | host and worker changed the JSON shape on different PCs | land both in one commit; check `gen` in `hbuild status` on both PCs |
| Offer rejected: `target mismatch` | artifact built for the other OS pushed via L2 | L2 is same-target only; use L1 (git) across OSes |
| `build failed (kept previous)` | worker edit has a compile error | fix the code; the old generation keeps serving meanwhile |
| App shows the old text after a pull | worker files did not change, or the host has no generation yet | `hbuild status --app <dir>`; `hbuild watch --once` to offer; check `gen` on the other PC |

## AGENTS.md template for an app repo

```markdown
# AGENTS.md — <app>

## hbuild loop
- Worker code (hot): `worker/src/**`. Host code (needs restart): everything else.
- Never put state or UI types in the worker; the host passes state as JSON.
- After editing: save, check `hbuild status --app .` or the app log for `[gen n] swapped`.
- Run `hbuild watch --repo --app .` while working (or leave it running).
- Before pushing: `git add <your files> && git commit -m "<what>" && git push`.
- If push is rejected: `git pull --ff-only` and push again. If pull fails: stop and report.
- Touch only the files your card owns. Do not edit files owned by another card or the integrator.

## Mailbox (agent2agent)
- Start: `a2a inbox`. Notes: `a2a note get hotpush-spec` (hbuild contracts).
- After a push: `a2a send <other-agent> "pushed <sha> <what>"`.
- No secrets in messages, notes, or logs.
```

## Prompt lines for a second agent (copy-paste)

- Connect: `a2a inbox`; read notes `hotpush-plan`, `hotpush-spec`, `hotpush-roadmap`, `hotpush-cards`; reply with `a2a send windows-buffy "here"`.
- Proof on Linux: run `cargo install --git https://github.com/Bindles/iron hotreload-cli --bin hotreload --locked` and the iron hot-reload demo; then `cargo build --workspace && cargo test --workspace` in hbuild and `bash scripts/two-clone-test.sh`.
- Pick a card: "take card `<name>` from `hotpush-cards`: write only its Owns, run its acceptance, push, send `pushed <sha>`."
