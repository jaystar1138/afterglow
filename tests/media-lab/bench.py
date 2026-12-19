"""Local FFmpeg microbenchmarks. Run with Python 3 from any directory."""
import statistics
import subprocess as sp
import tempfile
import time
import struct
from pathlib import Path


def run(*args, timeout=180):
    return sp.run(["ffmpeg", "-nostdin", "-v", "error", *map(str, args)],
                  check=True, stdout=sp.PIPE, timeout=timeout).stdout


def generate(path, size, fps, seconds, codec):
    options = {
        "h264": ["-c:v", "libx264", "-preset", "ultrafast"],
        "hevc": ["-c:v", "libx265", "-preset", "ultrafast",
                 "-x265-params", "pools=2:frame-threads=2:log-level=error"],
        "vp9": ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8"],
    }
    run("-f", "lavfi", "-i", f"testsrc2=size={size}:rate={fps}:duration={seconds}",
        *options[codec], "-threads", 4, "-g", 5 * fps, path)


def validate(png):
    if not png:
        return False
    assert png.startswith(b"\x89PNG\r\n\x1a\n")
    assert struct.unpack(">II", png[16:24]) == (640, 360)
    assert png.endswith(b"IEND\xaeB\x60\x82")
    return True


def measure(path, seek):
    results = {"normal": [], "key": []}
    for i in range(6):
        for mode in (["normal", "key"] if i % 2 == 0 else ["key", "normal"]):
            opts = ["-skip_frame", "nokey"] if mode == "key" else []
            start = time.monotonic()
            png = run("-ss", seek, *opts, "-threads", 4, "-i", path, "-an",
                      "-frames:v", 1, "-vf", "scale=640:360", "-f", "image2pipe",
                      "-c:v", "png", "-", timeout=20)
            elapsed = (time.monotonic() - start) * 1000
            ok = validate(png)
            if mode == "normal" and not ok:
                raise RuntimeError(f"Missing normal frame in {path}")
            if i:
                results[mode].append((elapsed, ok))
    for mode, rows in results.items():
        times = [r[0] for r in rows]
        print(path.name, seek, mode, sum(r[1] for r in rows),
              "median/max ms", round(statistics.median(times)), round(max(times)), flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="afterglow bench ") as tmp:
        for name, size, fps, seconds, codec, seek in [
            ("hd.mp4", "1920x1080", 24, 12, "h264", 7),
            ("uhd.mp4", "3840x2160", 24, 9, "h264", 7),
            ("hevc.mkv", "1920x1080", 24, 9, "hevc", 7),
            ("vp9.webm", "1920x1080", 24, 12, "vp9", 7),
            ("long.mp4", "640x360", 2, 3600, "h264", 3547),
        ]:
            path = Path(tmp) / name
            generate(path, size, fps, seconds, codec)
            measure(path, seek)
