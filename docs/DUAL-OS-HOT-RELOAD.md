# Dual-OS hot reload (Linux + Windows): the extracted workflow

One edit. Both PCs live. This is the whole loop, written out from the two-PC
run of `examples/counter`, so it can be reused for any Rust app.

## In one sentence

`hbuild watch --repo` on each PC turns `git push` into a live worker swap: the
PC that edits builds for its own OS, the other PC pulls the commit, rebuilds for
its own OS, and its running app swaps the worker in place. No restart. No lost
state.

```
Linux:  edit worker -> save -> build -> offer -> app swaps       git push
Windows: hbuild watch --repo -> pulls commit -> build -> offer -> app swaps
```

## Setup (once per PC)

| Step | Linux | Windows |
| --- | --- | --- |
| Build | `cargo build --workspace` | `cargo build --workspace` |
| hbuild | `target/debug/hbuild` (or `cargo install --path crates/hbuild-cli`) | `target\debug\hbuild.exe` |
| State / inbox | `~/.local/state/hbuild` (`HBUILD_HOME` overrides) | `%LOCALAPPDATA%\hbuild` (`HBUILD_HOME` overrides) |
| Checks | `cargo test --workspace`, `python3 scripts/e2e-counter.py`, `bash scripts/two-clone-test.sh` | same, with `python` (Git Bash for the shell script) |
| Target name | `x86_64-linux` | `x86_64-windows` |

Both PCs need the same app commit (`git rev-parse --short HEAD`). Never push a
built worker across OSes: an artifact only loads on its own target (Lane 2 `hbuild push`
is same-OS only). Across OSes, git is the bus (Lane 1).

## The loop (two terminals on each PC)

Terminal 1: the watcher. Leave it running.

    hbuild watch --repo --app examples/counter

Terminal 2: the app.

    ./target/debug/counter-host          # Windows: target\debug\counter-host.exe

Then on either PC:

1. Edit `examples/counter/worker/src/lib.rs` (`worker v2` -> `worker v3`).
2. Save. The local watcher prints `gen <sha12> <target> offered in <ms> ms`; the local app prints `[gen N] swapped <sha8>`.
3. Commit and push: `git add -A && git commit -m "worker v3" && git push`.
4. The other PC's watcher prints `pulled <sha> -> worker changed; rebuilding`, then
   `gen <sha12> <target> offered in <ms> ms`. Its app prints `[gen N] swapped <sha8>`.
5. Type `inc`, then `value` in the other app: the count is kept and the text is the new worker text.

Rules of the road:

- One writer per file (use cards). hbuild never merges or resolves conflicts: if
  push is rejected, `git pull --ff-only`, then push again. If the pull fails, stop and report.
- Docs-only commit: the other PC prints `pulled <sha> -> no worker change` and does not rebuild.
- Broken worker: `build failed (kept previous)`; the old generation keeps serving.
- Rollback: `hbuild rollback --app examples/counter` -> `[gen N] rolled back to <sha8>`.
- Keep worker code free of state and UI types: the host passes state as JSON and the
  generator number comes from `hbuild status --app <dir>`.

## Capture evidence (built in)

On the PC that receives the change, from the repo root:

    python scripts/two-pc-evidence.py            # Windows
    python3 scripts/two-pc-evidence.py           # Linux

The runner starts `hbuild watch --repo` and `counter-host`, stamps every line in UTC,
sends `inc`, `value` and `greet two-pc`, and writes `docs/proof/two-pc-<os>.txt`
with the pulled sha, offered ms, swap line and worker text. Start it before the
other PC pushes, stop it with Ctrl+C, or let `--seconds N` end it.

Run it on both PCs (one push each way) and paste both blocks into the
`hotpush-evidence` note. Template and full checklist: `docs/TWO-PC-CHECKLIST.md`.

## What "done" looks like

- Linux pushes a worker commit: Windows prints `pulled <sha>`, `offered in <ms> ms`,
  `[gen N] swapped`, and `value` shows the new worker text with the count kept.
- Windows pushes a worker commit: Linux shows the same lines.
- A docs-only commit rebuilds on neither PC.
- A broken worker keeps the previous generation serving; rollback returns to it.
