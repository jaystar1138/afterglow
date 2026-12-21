#!/usr/bin/env python3
"""Test a built Afterglow binary from outside, in a pseudo-terminal, with generated media.

    python3 tests/run.py --binary /path/to/broot
    python3 tests/run.py --binary /path/to/broot --suite all

Suites: smoke (default), failures, retry, graphics, storage (opt-in), all (all but storage).
Cargo is not run here: build the binary first, inside afterglow-dev for the development setup.
The standard library is enough. FFmpeg with libx264, mpeg4 and libvpx-vp9 must be on PATH.
"""

import argparse
import os
import platform
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import traceback

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.dont_write_bytecode = True

from automation import cases, fixtures  # noqa: E402
from automation.driver import Harness  # noqa: E402


def find_binary(given):
    root = os.path.dirname(HERE)
    tried = []
    for cand in [given, os.environ.get("AFTERGLOW_BINARY"),
                 os.path.join(os.environ.get("CARGO_TARGET_DIR", ""), "release", "broot") if os.environ.get("CARGO_TARGET_DIR") else None,
                 os.path.join(root, "target", "release", "broot")]:
        if not cand:
            continue
        tried.append(cand)
        if os.path.isfile(cand) and os.access(cand, os.X_OK):
            return os.path.abspath(cand)
    sys.exit("No Afterglow binary found. Build one (inside afterglow-dev: cargo build --release --locked) and pass "
             "--binary PATH or set AFTERGLOW_BINARY.\nLooked at: " + (", ".join(tried) or "nothing was given"))


def describe(binary):
    def run(*cmd):
        try:
            return subprocess.run(cmd, capture_output=True, text=True, timeout=10).stdout.strip()
        except Exception:
            return "unknown"
    rev = run("git", "-C", os.path.dirname(HERE), "rev-parse", "--short", "HEAD")
    dirty = run("git", "-C", os.path.dirname(HERE), "status", "--porcelain")
    profile = "release" if "/release/" in binary else "debug" if "/debug/" in binary else "unknown"
    return [f"binary:    {binary}", f"revision:  {rev}{' (working tree has changes)' if dirty else ''} of the checkout holding this suite; "
            "the binary's own revision is not recorded", f"profile:   {profile} (from the path)",
            "graphics:  off (kitty_graphics_display: none): pictures are read as half-block cells",
            f"python:    {platform.python_version()}", f"ffmpeg:    {(run('ffmpeg', '-version').splitlines() or ['missing'])[0]}"]


class Timeout(Exception):
    pass


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--binary")
    ap.add_argument("--suite", default="smoke", choices=["smoke", "failures", "retry", "graphics", "storage", "all"])
    ap.add_argument("--count", type=int, default=100, help="clips in the rapid set (default 100)")
    ap.add_argument("--fixtures", help="reuse a directory made by an earlier --keep run")
    ap.add_argument("--keep", action="store_true", help="keep the generated directory and print its path")
    ap.add_argument("--timeout", type=int, default=150, help="seconds before one case counts as hung")
    ap.add_argument("--case", action="append", help="run only this case (repeatable)")
    ap.add_argument("--inject-fault", choices=["wrong-frame", "hang"],
                    help="prove that a wrong expectation or a hung case fails the run")
    ap.add_argument("--list", action="store_true")
    args = ap.parse_args()

    names = ["smoke", "failures", "retry", "graphics"] if args.suite == "all" else [args.suite]
    todo = [c for n in names for c in cases.SUITES[n]]
    if args.inject_fault == "hang":
        todo = [cases.hang_forever]
    if args.case:
        todo = [c for n in cases.SUITES.values() for c in n if c.__name__ in args.case]
    if args.list:
        for c in todo:
            print(c.__name__)
        return 0
    if not shutil.which("ffmpeg"):
        sys.exit("ffmpeg is required on PATH to make the test media")
    binary = find_binary(args.binary)
    for line in describe(binary):
        print(line)

    root = tempfile.mkdtemp(prefix="afterglow-pty-")
    exit_code = 0
    results = []
    h = None
    try:
        if args.fixtures:
            fx = args.fixtures
            import json
            colors = json.load(open(os.path.join(fx, "colors.json")))
        else:
            fx = os.path.join(root, "fx")
            t0 = time.time()
            print(f"making fixtures in {fx} ...", flush=True)
            colors = fixtures.make_all(fx, args.count)
            print(f"fixtures ready in {time.time() - t0:.0f}s", flush=True)
        h = Harness(root, binary, fx, colors, shutil.which("ffmpeg"))
        h.fault = args.inject_fault

        def on_alarm(signum, frame):
            raise Timeout(f"hung: no result after {args.timeout}s")

        signal.signal(signal.SIGALRM, on_alarm)
        for case in todo:
            t0 = time.time()
            signal.alarm(args.timeout)
            try:
                case(h)
                status, why = "PASS", ""
            except cases.Skip as e:
                status, why = "SKIP", str(e)
            except cases.Unverified as e:
                status, why = "UNVERIFIED", str(e)
            except (cases.Failure, Timeout) as e:
                status, why = "FAIL", str(e)
            except Exception as e:  # a harness or program error is a failure too
                status, why = "FAIL", "".join(traceback.format_exception_only(type(e), e)).strip()
            finally:
                signal.alarm(0)
                left = h.sessions[-1] if h.sessions else None
                tail = left.text()[-300:].replace("\n", " ") if left else ""
                h.cleanup()
                h.sessions.clear()
            results.append((case.__name__, status, why, time.time() - t0))
            print(f"{status:10} {case.__name__:55} {time.time() - t0:6.1f}s {why}", flush=True)
            if status == "FAIL" and tail:
                print(f"           last text on screen: {tail!r}")
    finally:
        if h:
            h.cleanup()
        if args.keep:
            print(f"kept: {root}")
        else:
            shutil.rmtree(root, ignore_errors=True)

    count = lambda s: sum(1 for r in results if r[1] == s)
    print(f"\npassed {count('PASS')}, failed {count('FAIL')}, skipped {count('SKIP')}, unverified {count('UNVERIFIED')}")
    print("not covered by this suite: real Kitty, WezTerm and Konsole windows, Sixel display, and a mount which "
          "stops answering (see tests/README.md)")
    return 1 if count("FAIL") else 0


if __name__ == "__main__":
    sys.exit(main())
