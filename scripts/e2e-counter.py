"""E2E check for W1: counter-host live swap + rollback on Windows.

Run: python scripts/e2e-counter.py   (from the hbuild repo root, after `cargo build --workspace`)
"""
import os
import queue
import re
import shutil
import subprocess
import sys
import threading
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HOME = os.path.join(ROOT, ".tmp-e2e")
EXE = ".exe" if os.name == "nt" else ""
HBUILD = os.path.join(ROOT, "target", "debug", "hbuild" + EXE)
HOST = os.path.join(ROOT, "target", "debug", "counter-host" + EXE)
WORKER = os.path.join(ROOT, "examples", "counter", "worker", "src", "lib.rs")
ENV = dict(os.environ, HBUILD_HOME=HOME)


def watch_once():
    out = subprocess.run(
        [HBUILD, "watch", "--once", "--app", "examples/counter"],
        cwd=ROOT, env=ENV, capture_output=True, text=True, timeout=240,
    )
    print("  hbuild:", " | ".join(out.stdout.strip().splitlines() + out.stderr.strip().splitlines()[-2:]))
    return out


class Host:
    def __init__(self):
        self.proc = subprocess.Popen(
            [HOST], cwd=ROOT, env=ENV, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT, text=True, bufsize=1,
        )
        self.lines = queue.Queue()
        threading.Thread(target=self._reader, daemon=True).start()
        self.seen = []

    def _reader(self):
        for line in self.proc.stdout:
            self.lines.put(line.rstrip("\n"))

    def send(self, text):
        self.proc.stdin.write(text + "\n")
        self.proc.stdin.flush()

    def until(self, needle, timeout=30):
        end = time.time() + timeout
        while time.time() < end:
            try:
                line = self.lines.get(timeout=0.2)
            except queue.Empty:
                continue
            self.seen.append(line)
            print("  host:", line)
            if needle in line:
                return line
        raise AssertionError(f"timeout waiting for {needle!r}; tail={self.seen[-8:]}")


def expect(line, *needles):
    for needle in needles:
        assert needle in line, f"missing {needle!r} in {line!r}"


def main():
    if os.path.isdir(HOME):
        shutil.rmtree(HOME)
    original = open(WORKER, encoding="utf-8").read()
    match = re.search(r"worker v\d+", original)
    assert match, "worker version marker not found"
    base_label = match.group(0)
    next_label = "worker v2" if base_label != "worker v2" else "worker v3"
    failures = []
    try:
        print(f"1) first offer ({base_label})")
        r = watch_once()
        assert r.returncode == 0 and "offered" in r.stdout, r.stdout + r.stderr

        print("2) start host, call value")
        host = Host()
        host.until("commands:")
        host.send("value")
        line = host.until("gen 1:")
        expect(line, f"count is 0 ({base_label})")

        print(f"3) edit {base_label} -> {next_label}, offer again")
        open(WORKER, "w", encoding="utf-8").write(original.replace(base_label, next_label))
        r = watch_once()
        assert r.returncode == 0 and "offered" in r.stdout, r.stdout + r.stderr

        print("4) host swaps live, state survives")
        host.until("[gen 2] swapped")
        host.send("inc")
        host.until("count = 1")
        host.send("value")
        line = host.until("gen 2:")
        expect(line, "count is 1", next_label)

        print("5) broken worker -> old keeps serving")
        broken = original.replace("fn handle(method: &str", "fn handle(method: &str BROKEN_SYNTAX")
        assert broken != original
        open(WORKER, "w", encoding="utf-8").write(broken)
        r = watch_once()
        assert r.returncode != 0 and "build failed" in (r.stdout + r.stderr).lower(), r.stdout + r.stderr
        time.sleep(0.6)
        host.send("value")
        line = host.until("gen 2:")
        expect(line, "count is 1", next_label)
        assert not any("[gen 3]" in l for l in host.seen), "must not swap on broken build"

        print(f"6) rollback request -> previous generation ({base_label}) is live again")
        open(WORKER, "w", encoding="utf-8").write(original)
        os.makedirs(os.path.join(HOME, "counter", "inbox"), exist_ok=True)
        open(os.path.join(HOME, "counter", "inbox", "rollback.req"), "w").write("")
        host.until("rolled back to")
        host.send("value")
        line = host.until("gen 3:")
        expect(line, "count is 1", base_label)

        host.send("quit")
        host.proc.wait(timeout=10)
        print("7) state on disk")
        for name in ("status.json", "current.json", "previous.json"):
            path = os.path.join(HOME, "counter", name)
            assert os.path.isfile(path), path
            print(f"  {name}: exists")
        inbox = sorted(os.listdir(os.path.join(HOME, "counter", "inbox")))
        print("  inbox:", inbox)
        artifacts = [f for f in inbox if f.endswith((".dll", ".so"))]
        assert len(artifacts) == 2, inbox  # current + previous only (pruned)
        print("PASS")
    except AssertionError as exc:
        failures.append(str(exc))
        print("FAIL:", exc)
        sys.exit(1)
    finally:
        open(WORKER, "w", encoding="utf-8").write(original)


if __name__ == "__main__":
    main()
