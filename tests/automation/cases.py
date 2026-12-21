"""The cases. Each takes a Harness and raises Failure, Skip or Unverified.

A case which returns normally passed. A case never kills anything by name:
the harness knows the process ids it started.
"""

import fcntl
import os
import shutil
import signal
import struct
import termios
import time


class Failure(Exception):
    pass


class Skip(Exception):
    pass


class Unverified(Exception):
    """Could not be checked here. Never reported as passed."""


def check(cond, message):
    if not cond:
        raise Failure(message)


def no_survivors(h, what="the run"):
    left = h.survivors()
    check(not left, f"processes started by {what} are still alive: {left}")


def red_blue_green(h):
    return h.colors


# ---------------------------------------------------------------- smoke

def startup_and_clean_quit(h):
    s = h.session("rapid")
    check(s.exited is None, "Afterglow ended at startup")
    took = s.quit()
    check(took is not None, "Ctrl-Q did not end the program within 10 s")
    check(took < 3, f"quit took {took:.1f}s")
    check(b"\x1b[?1049l" in s.out, "the alternate screen was not left")
    no_survivors(h)


def four_formats(h):
    d, log = h.shim("log")
    s = h.session("rapid", shim=d)
    for name in ("v000.mp4", "v001.mkv", "v002.avi", "v003.webm"):
        s.mark()
        s.down(1)
        want = h.colors[name]
        if h.fault == "wrong-frame" and name == "v001.mkv":
            want = (255 - want[0], 255 - want[1], 255 - want[2])  # a frame which is not the right one
        lag = s.wait_color(want, 6)
        check(lag is not None, f"{name}: no matching picture, dominant colour {s.dominant()}")
    s.quit()
    no_survivors(h)


def short_clips(h):
    d, log = h.shim("log")
    s = h.session("short", shim=d)
    for name, col in (("a_tiny.mp4", (0xdd, 0x22, 0x22)), ("b_oneframe.mp4", (0x22, 0xdd, 0x22)),
                      ("c_five_seconds.mkv", (0x22, 0x22, 0xdd))):
        s.mark()
        s.down(1)
        check(s.wait_color(col, 6) is not None, f"{name}: no picture, dominant {s.dominant()}")
    s.quit()
    no_survivors(h)


def default_seek_ten_seconds(h):
    d, log = h.shim("log")
    s = h.session("long", shim=d)
    s.down(1)
    check(s.wait_color((0x22, 0x22, 0xdd), 6) is not None,
          f"not the frame at 10 s (blue); dominant {s.dominant()}")
    s.quit()


def _rapid(h, gap):
    d, log = h.shim("log")
    s = h.session("rapid", shim=d)
    s.down(100, gap)
    s.settle()
    last = (s.pictures() or [None])[-1]
    starts = len(h.logged(log))
    sel = s.selected()
    check(sel is not None, "could not read the selected file")
    check(last == sel, f"the last picture is {last} but the selected file is {sel}")
    check(starts <= 100, f"{starts} ffmpeg runs for 100 selections")
    check(s.exited is not None or s.quit() is not None, "did not exit")
    time.sleep(0.5)
    no_survivors(h)
    return starts


def rapid_burst(h):
    _rapid(h, 0.0)


def rapid_paced_30ms(h):
    _rapid(h, 0.03)


def rapid_paced_120ms(h):
    _rapid(h, 0.12)


def rapid_a_b_a(h):
    d, log = h.shim("log")
    s = h.session("rapid", shim=d)
    s.down(1)
    check(s.wait_color(h.colors["v000.mp4"], 6) is not None, "no picture for the first file")
    s.mark()
    s.down(1)
    s.send(b"\x1b[A")  # back to the first file before the second one is shown
    s.pump(2.5)
    shown = s.pictures()
    check(not shown or shown[-1] == "v000.mp4", f"the last picture is {shown[-1:]} after going back to v000.mp4")
    s.quit()
    no_survivors(h)


def resize_redraws_the_picture(h):
    d, log = h.shim("log")
    s = h.session("rapid", shim=d)
    s.down(1)
    check(s.wait_color(h.colors["v000.mp4"], 6) is not None, "no picture before the resize")
    for rows, cols in ((30, 100), (50, 160), (40, 140)):
        s.mark()
        fcntl.ioctl(s.fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        os.kill(s.pid, signal.SIGWINCH)
        check(s.wait_color(h.colors["v000.mp4"], 4) is not None, f"no picture after resizing to {cols}x{rows}")
    check(s.exited is None, "ended during a resize")
    s.quit()
    no_survivors(h)


# ---------------------------------------------------------------- failures and cleanup

def quit_during_extraction(h):
    d, log = h.shim("hang")
    s = h.session("rapid", shim=d)
    s.down(1)
    s.pump(1.5)
    pids = [int(t) for t in " ".join(h.logged(log)).split()]
    check(len(pids) >= 2, "the hung ffmpeg was not started")
    took = s.quit()
    check(took is not None and took < 5, f"quit took {took}")
    time.sleep(0.3)
    no_survivors(h)


def moving_on_from_a_hung_ffmpeg(h):
    d, log = h.shim("hang")
    s = h.session("rapid", shim=d)
    s.down(1)
    s.pump(1.2)
    first = [int(t) for t in " ".join(h.logged(log)).split()]
    check(len(first) >= 2, "the hung ffmpeg was not started")
    s.down(1)
    s.pump(1.2)
    check(not any(_alive(p) for p in first), f"the first hung group is still alive: {first}")
    s.quit()
    time.sleep(0.3)
    no_survivors(h)


def _alive(pid):
    from .driver import alive
    return alive(pid)


def missing_ffmpeg(h):
    s = h.session("rapid", path="/usr/local/sbin:/nonexistent")
    s.down(1)
    s.pump(2.5)
    check("ffmpeg is not installed" in s.text(), f"the panel does not say ffmpeg is missing: {s.text()[-120:]!r}")
    s.mark()
    s.down(1)
    s.pump(1.0)
    check(s.text() != "", "no redraw after another key")
    check(s.quit() is not None, "did not quit")


def damaged_files(h):
    d, log = h.shim("log")
    s = h.session("damaged", shim=d)
    names = sorted(os.listdir(os.path.join(h.fx, "damaged")))
    for i, name in enumerate(names):
        s.mark()
        s.down(1)
        end = time.time() + 6
        while time.time() < end:
            s.pump(0.1)
            if "No preview" in s.text() or s.colors():
                break
        s.pump(0.3)
        check("No preview" in s.text() or bool(s.colors()),
              f"{name}: neither a picture nor a message after 6 s")
        if name in ("a_empty.mp4", "b_junk.mkv"):
            check("No preview" in s.text(), f"{name}: no message for an unusable file")
            check(not s.colors(), f"{name}: an old picture stayed on screen")
    check(s.exited is None, "ended on a damaged file")
    s.quit()
    no_survivors(h)


def media_previews_off(h):
    d, log = h.shim("log")
    cfg = os.path.join(h.root, "off.hjson")
    with open(cfg, "w") as f:
        f.write("media_previews: false\n")
    s = h.session("rapid", shim=d, extra=("--conf", cfg))
    s.down(1)
    s.pump(2.5)
    check("Loading preview" not in s.text(), "a loading line with media previews off")
    check(not h.logged(log), f"ffmpeg started with media previews off: {h.logged(log)}")
    s.quit()


def plain_files_are_unchanged(h):
    d, log = h.shim("log")
    s = h.session("plain", shim=d)
    names = sorted(os.listdir(os.path.join(h.fx, "plain")))
    text = png = loading = False
    for _ in names:
        s.mark()
        s.down(1)
        s.pump(1.5)
        t = s.text()
        text |= "HELLO-MARKER-LINE" in t
        png |= any(max(abs(a - b) for a, b in zip(c, (221, 136, 34))) <= 12 for c in s.colors())
        loading |= "Loading preview" in t
    check(text, "the text file is not shown")
    check(png, "the png is not shown")
    check(not loading, "a loading line for a file which is not a video")
    check(not h.logged(log), "ffmpeg started for files which are not videos")
    s.quit()


# ---------------------------------------------------------------- retry

def a_file_fixed_inside_the_retry_window_gets_its_picture(h):
    grow = os.path.join(h.root, "grow")
    os.makedirs(grow)
    target = os.path.join(grow, "grow.mp4")
    with open(target, "wb") as f:
        f.write(b"not a video yet")
    s = h.session("rapid", cwd=grow)
    s.send(b":toggle_watch\r")
    s.pump(0.5)
    s.down(1)
    check(s.wait_text("No preview", 8) is not None, "the failure was not shown")
    s.mark()
    time.sleep(3)
    shutil.copyfile(os.path.join(h.fx, "rapid", "v000.mp4"), target)  # fixed 3 s after the failure
    t0 = time.time()
    check(s.wait_color(h.colors["v000.mp4"], 25) is not None,
          "no picture 25 s after the file was fixed, without a key press")
    s.quit()
    no_survivors(h)


SMOKE = [startup_and_clean_quit, four_formats, short_clips, default_seek_ten_seconds, rapid_burst,
         rapid_paced_30ms, rapid_paced_120ms, rapid_a_b_a, resize_redraws_the_picture]
FAILURES = [quit_during_extraction, moving_on_from_a_hung_ffmpeg, missing_ffmpeg, damaged_files,
            media_previews_off, plain_files_are_unchanged]
RETRY = [a_file_fixed_inside_the_retry_window_gets_its_picture]
def storage_stays_responsive(h):
    """Needs AFTERGLOW_TEST_MOUNT: a directory on a dedicated slow or network test mount.
    The suite copies generated clips there. It never touches an existing user mount and
    never disconnects anything: stopping the mount is done by hand, see tests/README.md."""
    mount = os.environ.get("AFTERGLOW_TEST_MOUNT")
    if not mount:
        raise Skip("AFTERGLOW_TEST_MOUNT is not set")
    work = os.path.join(mount, "afterglow-test-%d" % os.getpid())
    os.makedirs(work)
    try:
        for name in sorted(os.listdir(os.path.join(h.fx, "rapid")))[:20]:
            shutil.copy(os.path.join(h.fx, "rapid", name), work)
        d, log = h.shim("log")
        s = h.session("rapid", shim=d, cwd=work)
        t0 = time.time()
        s.down(20, 0.05)
        check(time.time() - t0 < 5, "sending keys took more than 5 s")
        s.settle()
        sel = s.selected()
        check(sel is not None, "Afterglow stopped answering on the test mount")
        no_survivors(h)
    finally:
        shutil.rmtree(work, ignore_errors=True)


# ---------------------------------------------------------------- graphics protocols

def _keys(commands):
    return [dict(kv.split(b"=", 1) for kv in c.split(b",") if b"=" in kv) for c in commands]


def kitty_protocol(h):
    """Protocol level only: what Afterglow sends to a terminal which says it is Kitty. How a real
    terminal draws it is not checked here."""
    d, log = h.shim("log")
    s = h.session("rapid", shim=d, graphics="kitty")
    s.mark()
    s.down(1)
    end = time.time() + 6
    while time.time() < end and not any(k.get(b"a") == b"T" for k in _keys(s.apc())):
        s.pump(0.1)
    sent = _keys(s.apc())
    check(any(k.get(b"a") == b"T" for k in sent), f"no Kitty picture was sent: {sent}")
    check(all(k.get(b"s") == b"320" and k.get(b"v") == b"180" for k in sent if k.get(b"a") == b"T"),
          f"the picture sent is not the 320x180 frame: {sent}")
    # rapid navigation: each new picture removes the one before it, and quitting removes the last
    s.mark()
    s.down(30, 0.05)
    s.settle(1.0)
    moves = _keys(s.apc())
    shown = sum(1 for k in moves if k.get(b"a") == b"T")
    deleted = sum(1 for k in moves if k.get(b"a") == b"d")
    check(shown >= 1, "no picture after navigation")
    check(deleted >= shown - 1, f"{shown} pictures sent but only {deleted} removed")
    check(s.quit() is not None, "did not quit")
    final = _keys(s.apc())[-1:]
    check(final and final[0].get(b"a") == b"d", f"the last picture was not removed at quit: {final}")
    no_survivors(h)


def sixel_protocol(h):
    """Protocol level only, and only for a build with --features sixel."""
    import re
    d, log = h.shim("log")
    s = h.session("rapid", shim=d, graphics="sixel")
    s.mark()
    s.down(1)
    s.pump(4)
    if not re.search(rb"\x1bP[0-9;]*q", s.out[s.m:]):
        raise Unverified("no Sixel data was sent: this binary may be built without --features sixel")
    s.down(10, 0.05)
    s.settle(1.0)
    check(s.exited is None, "ended during Sixel navigation")
    check(s.quit() is not None, "did not quit")
    no_survivors(h)


GRAPHICS = [kitty_protocol, sixel_protocol]
STORAGE = [storage_stays_responsive]
SUITES = {"smoke": SMOKE, "failures": FAILURES, "retry": RETRY, "graphics": GRAPHICS, "storage": STORAGE}


def hang_forever(h):
    """Used only by --inject-fault hang, to show that a hung test ends as a failure."""
    s = h.session("rapid")
    s.wait_text("this text never appears", 10_000)
