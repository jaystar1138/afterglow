"""Linux FFmpeg cancellation reference experiment, independent of Afterglow."""
from pathlib import Path
import statistics
import subprocess as sp
import time


def trial(mode):
    pipe = mode == "full-pipe"
    cmd = ["ffmpeg", "-nostdin", "-v", "error", "-re", "-f", "lavfi", "-i",
           "testsrc2=size=1280x720:rate=30", "-t", "10"]
    cmd += ["-f", "rawvideo", "-"] if pipe else ["-f", "null", "-"]
    with sp.Popen(cmd, stdout=sp.PIPE if pipe else sp.DEVNULL) as child:
        try:
            if pipe:
                import select
                if not select.select([child.stdout], [], [], 3)[0]:
                    raise RuntimeError("No pipe output")
                time.sleep(0.05)
            elif mode == "timeout":
                try:
                    child.wait(timeout=0.15)
                    raise RuntimeError("Child exited before timeout")
                except sp.TimeoutExpired:
                    pass
            elif mode == "running":
                time.sleep(0.2)
            if child.poll() is not None:
                raise RuntimeError("FFmpeg unexpectedly exited")
            start = time.monotonic()
            child.kill()
            child.wait(timeout=2)
            elapsed = (time.monotonic() - start) * 1000
            if Path(f"/proc/{child.pid}").exists():
                raise RuntimeError("PID still exists")
            return elapsed
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=2)


if __name__ == "__main__":
    if not Path("/proc/self").exists():
        raise SystemExit("Requires Linux procfs")
    for mode in ["startup", "running", "timeout", "full-pipe"]:
        samples = [trial(mode) for _ in range(10)]
        print(mode, len(samples), "median/max ms", round(statistics.median(samples), 1),
              round(max(samples), 1))
