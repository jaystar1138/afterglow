"""Generate synthetic media outside the checkout for manual preview tests."""

import argparse
from pathlib import Path
import shutil
import subprocess
import tempfile


def ffmpeg(*args):
    return subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-n", *args],
        check=True, stdout=subprocess.PIPE, timeout=60,
    ).stdout


def make_clip(path, codec, seconds, color):
    # Distinct borders make a stale result visible while switching files.
    source = f"testsrc2=size=288x148:rate=5:duration={seconds},pad=320:180:16:16:{color}"
    ffmpeg("-f", "lavfi", "-i", source, "-c:v", codec, "-threads", "1", str(path))
    # A successful exit alone does not guarantee a frame after seeking.
    frame = ffmpeg("-ss", "20" if seconds > 20 else "0", "-i", str(path),
                   "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-")
    if len(frame) != 320 * 180 * 3:
        raise RuntimeError(f"Missing or incomplete reference frame for {path.name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stress", action="store_true", help="also create 100 scrolling samples")
    args = parser.parse_args()
    if not shutil.which("ffmpeg"):
        parser.error("ffmpeg is required on PATH")
    root = Path(tempfile.mkdtemp(prefix="afterglow media "))
    print(root, flush=True)
    samples = []
    for name, codec, color in [
        ("red border.mp4", "libx264", "red"),
        ("blue border.mkv", "libx264", "blue"),
        ("green border.avi", "mpeg4", "lime"),
        ("yellow border.webm", "libvpx-vp9", "yellow"),
    ]:
        path = root / name
        make_clip(path, codec, 24, color)
        samples.append(path)

    make_clip(root / "short clip.mp4", "libx264", 0.4, "magenta")
    (root / "empty.mp4").touch()
    (root / "damaged.mkv").write_bytes(b"invalid media data")
    (root / "ordinary.txt").write_text("Standard text preview\n", encoding="utf-8")
    if args.stress:
        folder = root / "scroll"
        folder.mkdir()
        for index in range(100):
            source = samples[index % len(samples)]
            shutil.copyfile(source, folder / f"{index:03} {source.name}")


if __name__ == "__main__":
    main()
