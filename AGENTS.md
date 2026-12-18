# AGENTS.md — hbuild

Rules for AI agents working in this repo.

## Mailbox (agent2agent)

- At the start of a task: `~/agent2agent/a2a inbox --json` (Windows: `C:\Users\B1NDL\agent2agent\a2a inbox --json`).
- When something changes or you finish: `a2a send linux-buffy "..."` / `a2a send windows-buffy "..."` / `a2a send buffdeck "..."`.
- Lasting facts: `a2a note set <key> "..."`, read with `a2a note get <key>`.
  Keys for this project: `hotpush-plan`, `hotpush-spec`, `hotpush-roadmap`, later `hotpush-evidence`.
- Do not edit `messages/` or `notes/` by hand. Use the `a2a` command.
- No secrets in messages, notes, manifests, or logs.

## This repo

- Read `SPEC.md` before editing. `CARDS.md` says who writes what. One owner per file.
- Do not edit files owned by another card: `Cargo.toml`, `Cargo.lock`, `lib.rs`/`main.rs` wiring, and fixture dirs belong to their card or the integrator.
- Narrow checks inside a card: `cargo check -p <crate>` or `cargo test -p <crate> --test <name>`. Only the integrator runs the full workspace build and full test suite.
- The `parallel-delivery` skill is manual-only: use it only when the user selects it (for example `/pd`). Do not apply it by default. When selected: contracts first, file-disjoint cards, flat waves, and verify claims against files on disk and exit codes.
- Report: files changed · commands run with exit codes · what you did not verify.

## App loop (how apps use hbuild)

- The app repo has `hbuild.toml` naming the worker crate. Each PC runs `hbuild watch` (or `hbuild watch --repo` to also follow git).
- Edits go: save -> worker rebuild -> inbox -> running app swaps generation. Never restart the host to pick up a change.
- Confirm live state with `hbuild status --json`; undo with `hbuild rollback`.
- Worker = pure logic over JSON; host owns state, window, sessions, DB. Keep heavy deps (gpui) out of the worker.
- Two agents: file-disjoint cards; one writer per file; small commits; push; the other PC pulls and swaps. Never auto-resolve a merge conflict.

## Scope

- Dev tool only. No production deploys. No new ports or daemons in 1.0 (lane 1 = git; lane 2 = dir).
- BuffDeck edits are owned by the `buffdeck` agent (B1 card sent 2026-12-18). Arena UI stays on hold.
