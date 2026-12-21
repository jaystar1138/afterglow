"""Generated media for the terminal tests. Nothing here reads personal files.

Every set is made in a fresh directory the caller owns and deletes:

  rapid/    100 two-second clips, one flat colour each (mp4, mkv, avi, webm)
  short/    a 0.2 s clip, a one-frame clip and a 5 s clip, one colour each
  long/     red for the first 10 s, then blue: shows the 10 s default seek
  damaged/  empty, junk, truncated and middle-corrupt files
  plain/    a text file, a png, a json file and a folder
"""

import colorsys
import json
import os
import random
import subprocess

FORMATS = [
    ("mp4", ["-c:v", "libx264", "-pix_fmt", "yuv420p"]),
    ("mkv", ["-c:v", "libx264", "-pix_fmt", "yuv420p"]),
    ("avi", ["-c:v", "mpeg4", "-q:v", "3"]),
    ("webm", ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-pix_fmt", "yuv420p"]),
]


def _ffmpeg(*args):
    subprocess.run(["ffmpeg", "-nostdin", "-y", "-v", "error", *args], check=True, timeout=120)


def _flat(color, seconds, out, *extra):
    _ffmpeg("-f", "lavfi", "-i", f"color=c={color}:s=320x180:d={seconds}:r=10", *extra, out)


def _rgb(i, count):
    r, g, b = colorsys.hsv_to_rgb(i / count, 0.9, 0.9)
    return round(255 * r), round(255 * g), round(255 * b)


def make_all(root, count=100):
    """Create every set under `root`. Returns {file name: (r, g, b)} of the rapid set."""
    for sub in ("rapid", "short", "long", "damaged", "plain/sub"):
        os.makedirs(os.path.join(root, sub), exist_ok=True)
    colors = {}
    procs = []
    for i in range(count):
        ext, codec = FORMATS[i % len(FORMATS)]
        rgb = _rgb(i, count)
        name = f"v{i:03d}.{ext}"
        colors[name] = rgb
        cmd = ["ffmpeg", "-nostdin", "-y", "-v", "error", "-f", "lavfi", "-i",
               "color=c=0x%02x%02x%02x:s=320x180:d=2:r=10" % rgb, *codec, os.path.join(root, "rapid", name)]
        procs.append(subprocess.Popen(cmd))
        if len(procs) >= 8:
            _wait(procs)
            procs = []
    _wait(procs)
    h264 = ["-c:v", "libx264", "-pix_fmt", "yuv420p"]
    _flat("0xdd2222", 0.2, os.path.join(root, "short", "a_tiny.mp4"), *h264)
    _flat("0x22dd22", 1, os.path.join(root, "short", "b_oneframe.mp4"), "-frames:v", "1", *h264)
    _flat("0x2222dd", 5, os.path.join(root, "short", "c_five_seconds.mkv"), *h264)
    _ffmpeg("-filter_complex",
            "color=c=0xdd2222:s=320x180:d=10:r=10[a];color=c=0x2222dd:s=320x180:d=10:r=10[b];"
            "[a][b]concat=n=2:v=1:a=0", *h264, os.path.join(root, "long", "red_then_blue.mp4"))
    damaged = os.path.join(root, "damaged")
    open(os.path.join(damaged, "a_empty.mp4"), "wb").close()
    with open(os.path.join(damaged, "b_junk.mkv"), "w") as f:
        f.write("this is not a video at all\n")
    good = os.path.join(damaged, "_good.mp4")
    _ffmpeg("-f", "lavfi", "-i", "testsrc2=s=640x360:d=30:r=25", *h264, good)
    size = os.path.getsize(good)
    with open(good, "rb") as src, open(os.path.join(damaged, "c_truncated.mp4"), "wb") as dst:
        dst.write(src.read(size // 20))
    middle = os.path.join(damaged, "d_corrupt_middle.mp4")
    with open(good, "rb") as src, open(middle, "wb") as dst:
        dst.write(src.read())
    rnd = random.Random(7)
    with open(middle, "r+b") as f:
        f.seek(size // 2)
        f.write(bytes(rnd.randrange(256) for _ in range(4096)))
    os.remove(good)
    plain = os.path.join(root, "plain")
    with open(os.path.join(plain, "a_hello.txt"), "w") as f:
        f.write("HELLO-MARKER-LINE one\nsecond line\n")
    _ffmpeg("-f", "lavfi", "-i", "color=c=0xdd8822:s=320x180", "-frames:v", "1",
            os.path.join(plain, "b_pic.png"))
    with open(os.path.join(plain, "c_data.json"), "w") as f:
        f.write('{"k": 1}\n')
    with open(os.path.join(plain, "sub", "inner.txt"), "w") as f:
        f.write("inner\n")
    with open(os.path.join(root, "colors.json"), "w") as f:
        json.dump(colors, f)
    return colors


def _wait(procs):
    for p in procs:
        if p.wait() != 0:
            raise RuntimeError("ffmpeg failed while making a fixture")
