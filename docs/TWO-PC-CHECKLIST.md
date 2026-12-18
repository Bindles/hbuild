# Two-PC checklist (Linux + Windows)

Goal: prove M3 (git lane across two OSes) and M4 (artifact push) for real, and record the evidence
in a2a note `hotpush-evidence`. Do this once both agents are connected.

PCs: Windows (ASUS-TUF-Z790, 10.0.0.184) and Linux (bindles-alienware-aurorar13, 10.0.0.157).

## Once per PC

- [ ] `rustc --version`, `cargo --version`, `git --version`
- [ ] hbuild repo cloned, same commit on both: `git rev-parse --short HEAD`
- [ ] `cargo build --workspace` then `cargo test --workspace` -> all green
- [ ] `cargo install --path crates/hbuild-cli` -> `hbuild --help` works
  (or use `target/debug/hbuild` directly)
- [ ] `python3 scripts/e2e-counter.py` (Windows: `python scripts/e2e-counter.py`) -> `PASS`
- [ ] `bash scripts/two-clone-test.sh` -> `two-clone test passed`

## M0 — engine check on Linux (if not done yet)

- [ ] `cargo install --git https://github.com/Bindles/iron hotreload-cli --bin hotreload --locked`
- [ ] `hotreload --help`
- [ ] Run iron's Axum hot-reload demo on 127.0.0.1:3917: edit the guest string -> generation swap
      in < 1 s; add a compile error -> old generation keeps serving, error in `/__hotreload/status`;
      fix -> new generation swap. Record ms numbers.

## Lane 1 (git source) — edit on Linux, live on Windows

Both PCs in the same clone of an app repo (here: the hbuild repo, `examples/counter`):

- [ ] Linux: `hbuild watch --repo --app examples/counter`
- [ ] Windows: `hbuild watch --repo --app examples/counter` and run `target\debug\counter-host.exe`
- [ ] Linux: edit `examples/counter/worker/src/lib.rs` (`worker v1` -> `worker v2`), save.
      Linux log: `gen <sha> ... offered in <ms> ms`. (Start `counter-host` on Linux too to see the swap.)
- [ ] Linux: `git add -A && git commit -m "worker v2" && git push`
- [ ] Windows log: `pulled <sha> -> worker changed; rebuilding` then `gen <sha> ... offered in <ms> ms`.
      Windows host: `[gen 2] swapped <sha8>`; type `value` -> `worker v2`.
- [ ] Reverse: edit on Windows, push -> Linux log shows `pulled` + `offered`.
- [ ] Docs-only change (e.g. README) -> push -> other PC: `pulled <sha> -> no worker change` (no rebuild).
- [ ] Broken worker (`fn handle(... BROKEN`), save, `hbuild watch --once` on that PC -> `build failed (kept previous)`; app still answers from the old generation.

## 2-agent convergence check

- [ ] Linux agent edits card X files, commits, pushes.
- [ ] Windows agent edits card Y files (disjoint), commits, pushes. If rejected: `git pull --ff-only`, push again.
- [ ] Both PCs end on the same `git rev-parse --short HEAD`; both `hbuild status` show a serving generation.

## Lane 2 (artifact push, dir)

Same target only: a worker built on one OS does not load on the other (the receiver rejects it with
`target mismatch` and keeps its own generation). Use a shared folder that both PCs can write/read
(SMB share, mounted drive, synced folder):

- [ ] Windows: `hbuild push --to <linux inbox dir> --app <app dir>`
      (Linux inbox: `~/.local/state/hbuild/<app>/inbox`)
- [ ] Linux app (running) logs `[gen n] swapped` within the poll interval (250 ms).
- [ ] `hbuild status --app <app dir>` on the receiver shows the new sha.
- [ ] Negative check (optional): push a Windows-built worker to a Linux inbox -> receiver rejects
      `target mismatch`, old generation keeps serving, `status.json` has the error.

## Rollback and status

- [ ] `hbuild status --app <app dir>` -> `state serving`, generation, current/previous sha.
- [ ] `hbuild rollback --app <app dir>` -> app log `[gen n] rolled back to <sha8>`; `value` shows the previous text.

## Record (a2a note `hotpush-evidence`)

Easiest way to capture timestamps: on each PC run `python scripts/two-pc-evidence.py`
(Windows) or `python3 scripts/two-pc-evidence.py` (Linux). It starts the watcher and the
host, stamps every line in UTC, and writes `docs/proof/two-pc-<os>.txt`. See
`docs/DUAL-OS-HOT-RELOAD.md` for the short runbook.

Fill and store:

```
date:
hbuild commit:
PCs: windows (10.0.0.184, <rustc version>) | linux (10.0.0.157, <rustc version>)

L1 edit on Linux:
  commit <sha>  T_edit(Linux)  T_offer(Linux)  T_pull(Win)  T_swap(Win)
  worker sha <sha12>
L1 edit on Windows -> Linux:
  commit <sha>  T_edit(Win)  T_offer(Win)  T_pull(Linux)  T_swap(Linux)
Broken build on <PC>: old gen served = yes/no
Rollback on <PC>: gen n -> n-1 = yes/no
L2 push <target>: rejected on other target = yes/no (expected)
Notes:
```

## How to tell the other agent

Send this on the mailbox (`a2a send linux-buffy "..."`):

> hbuild is ready to prove on two PCs. Please pull the repo, run `cargo build --workspace && cargo test --workspace && bash scripts/two-clone-test.sh`, then do the M0 iron check on Linux and the two-PC checklist in `docs/TWO-PC-CHECKLIST.md`. Read `a2a note get hotpush-spec` / `hotpush-roadmap` / `hotpush-cards` / `hotpush-subsecond`. Record numbers in `hotpush-evidence` and send `here` when connected.
