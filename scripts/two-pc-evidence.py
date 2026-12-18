"""Live two-PC hot-reload evidence runner for the counter example.

Run on the PC that receives the change (Linux or Windows, from the hbuild repo root):

    python scripts/two-pc-evidence.py            # Windows
    python3 scripts/two-pc-evidence.py           # Linux

It starts `hbuild watch --repo --app <app>` and the counter host, stamps every
watch and host line in UTC, sends `inc`, `value` and `greet two-pc` to the host,
and writes an evidence block (pulled sha, offered ms, swap line, worker text).

Stop with Ctrl+C, or let --seconds run out (default 900). Other flags:
    --app DIR        app dir (default examples/counter)
    --out FILE       evidence file (default docs/proof/two-pc-<os>.txt)
    --seconds N      run time limit (default 900)

The public repo gets no secrets: this script prints only local logs.
"""
import argparse
import datetime
import os
import platform
import queue
import subprocess
import sys
import threading
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = ".exe" if os.name == "nt" else ""
HBUILD = os.path.join(ROOT, "target", "debug", "hbuild" + EXE)
HOST = os.path.join(ROOT, "target", "debug", "counter-host" + EXE)
ENV = dict(os.environ)
for key in ("HBUILD_HOME",):
    if not ENV.get(key):
        ENV.pop(key, None)


def stamp():
    now = datetime.datetime.now(datetime.timezone.utc)
    return now.strftime("%Y-%m-%dT%H:%M:%S.") + f"{now.microsecond // 1000:03d}Z"


def run_out(cmd):
    try:
        out = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=20)
        text = (out.stdout or out.stderr or "").strip()
        return text.splitlines()[0] if text else ""
    except Exception:
        return ""


def feed(name, stream, q):
    for line in iter(stream.readline, ""):
        q.put((name, stamp(), line.rstrip("\r\n")))
    q.put((name, stamp(), None))


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--app", default="examples/counter")
    ap.add_argument("--out", default=None)
    ap.add_argument("--seconds", type=int, default=900)
    args = ap.parse_args()

    for path in (HBUILD, HOST):
        if not os.path.isfile(path):
            sys.exit(f"missing {path}; run: cargo build --workspace")

    system = platform.system().lower()
    out_path = args.out or os.path.join(ROOT, "docs", "proof", f"two-pc-{system}.txt")
    os.makedirs(os.path.dirname(out_path), exist_ok=True)

    commit = run_out(["git", "rev-parse", "--short", "HEAD"])
    rustc = run_out(["rustc", "--version"])
    hbuild_home = ENV.get("HBUILD_HOME") or (
        os.path.join(os.environ.get("LOCALAPPDATA", ""), "hbuild")
        if os.name == "nt"
        else os.path.join(os.environ.get("XDG_STATE_HOME", os.path.expanduser("~/.local/state")), "hbuild")
    )

    q = queue.Queue()
    print(f"[{stamp()}] pc={platform.node()} os={system} hbuild={commit} home={hbuild_home}")
    print(f"[{stamp()}] starting: hbuild watch --repo --app {args.app}")
    watch = subprocess.Popen(
        [HBUILD, "watch", "--repo", "--app", args.app],
        cwd=ROOT, env=ENV, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace", bufsize=1,
    )
    print(f"[{stamp()}] starting: {os.path.relpath(HOST, ROOT)}")
    host = subprocess.Popen(
        [HOST], cwd=ROOT, env=ENV, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace", bufsize=1,
    )
    threading.Thread(target=feed, args=("watch", watch.stdout, q), daemon=True).start()
    threading.Thread(target=feed, args=("host", host.stdout, q), daemon=True).start()

    lines = []
    pulls, offers, swaps, values = [], [], [], []

    def send(text):
        try:
            host.stdin.write(text + "\n")
            host.stdin.flush()
        except Exception as exc:
            print(f"[{stamp()}] host stdin: {exc}")

    def schedule(delay, text):
        threading.Timer(delay, send, args=(text,)).start()

    deadline = time.time() + max(1, args.seconds)
    try:
        while time.time() < deadline:
            try:
                name, ts, line = q.get(timeout=0.2)
            except queue.Empty:
                if watch.poll() is not None and host.poll() is not None:
                    break
                continue
            if line is None:
                continue
            text = f"[{ts}] {name}: {line}"
            print(text)
            lines.append(text)
            if name == "watch":
                if "pulled " in line:
                    pulls.append(line.strip())
                if " offered in " in line and line.startswith("gen "):
                    offers.append(line.strip())
            else:
                if "commands:" in line:
                    send("inc")
                    schedule(0.3, "value")
                    schedule(0.6, "greet two-pc")
                if "no generation loaded yet" in line:
                    schedule(1.0, "value")
                if "] swapped " in line:
                    swaps.append(line.strip())
                    schedule(0.3, "value")
                    schedule(0.6, "greet two-pc")
                if line.startswith("gen ") and ("count is" in line or "hello " in line):
                    values.append(line.strip())
    except KeyboardInterrupt:
        print(f"\n[{stamp()}] stopping")
    finally:
        try:
            host.stdin.write("quit\n")
            host.stdin.flush()
            host.stdin.close()
        except Exception:
            pass
        try:
            host.wait(timeout=5)
        except Exception:
            host.terminate()
        watch.terminate()
        try:
            watch.wait(timeout=5)
        except Exception:
            watch.kill()

    block = [
        "two-PC hot-reload evidence (counter example)",
        f"date (UTC): {stamp()}",
        f"pc: {platform.node()} ({system} {platform.release()})",
        f"hbuild commit: {commit}",
        f"rustc: {rustc}",
        f"app: {args.app}",
        f"object: worker sha12 {offers[-1].split()[1] if offers else '(none)'}",
        "",
        "watch lines:",
        *[("  " + l) for l in lines if " watch: " in l],
        "",
        "host lines:",
        *[("  " + l) for l in lines if " host: " in l],
        "",
        "summary:",
        f"  pulled: {pulls or ['(none - initial sync)']}",
        f"  offers: {offers or ['(none)']}",
        f"  swaps: {swaps or ['(none)']}",
        f"  values: {values or ['(none)']}",
        "",
    ]
    with open(out_path, "w", encoding="utf-8") as f:
        f.write("\n".join(block))
    print(f"\n[{stamp()}] evidence written: {os.path.relpath(out_path, ROOT)}")
    print(f"  pulls={len(pulls)} offers={len(offers)} swaps={len(swaps)} values={len(values)}")


if __name__ == "__main__":
    main()
