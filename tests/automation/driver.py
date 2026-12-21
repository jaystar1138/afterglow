"""A pseudo-terminal driver for a built Afterglow binary.

Rules the driver follows, and any case must too:

- A private HOME and XDG tree per run, BR_INSTALL=no. A run with the real
  home would rewrite the user's Broot shell-function files.
- Kitty graphics off in those settings (`kitty_graphics_display: none`), so a
  picture arrives as half-block cells which can be read from the output.
  Otherwise a terminal which reports no pixel size makes Broot wait 200 ms at
  the first picture and lose the keys typed meanwhile.
- Only processes this run started are counted or killed, by process id. A
  shim ffmpeg writes its own pid (and its helper's) into a log file.
"""

import collections
import fcntl
import json
import os
import pty
import re
import select
import signal
import struct
import subprocess
import termios
import time

RGB = re.compile(rb"(?:38|48);2;(\d+);(\d+);(\d+)")
ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")


def alive(pid):
    """A process which is not a zombie."""
    try:
        state = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()[0]
        return state not in ("Z", "X")
    except OSError:
        return False


def near(a, b):
    return max(abs(x - y) for x, y in zip(a, b))


class Harness:
    """One test run: its private tree, its shims, and the processes it started."""

    def __init__(self, root, binary, fixtures, colors, real_ffmpeg):
        self.root, self.binary, self.fx = root, binary, fixtures
        self.colors = {k: tuple(v) for k, v in colors.items()}
        self.real_ffmpeg = real_ffmpeg
        self.shim_logs = []   # (kind, path)
        self.pids = []        # broot processes started here
        self.iso = os.path.join(root, "iso")
        self.sessions = []
        self.fault = None     # set by the runner to prove that failures are reported

    # -- environment ---------------------------------------------------------
    def env(self, graphics=None, **extra):
        iso = self.iso
        for d in ("home", "config", "cache", "data", "state", "config/broot"):
            os.makedirs(os.path.join(iso, d), exist_ok=True)
        env = dict(os.environ, HOME=iso + "/home", XDG_CONFIG_HOME=iso + "/config",
                   XDG_CACHE_HOME=iso + "/cache", XDG_DATA_HOME=iso + "/data",
                   XDG_STATE_HOME=iso + "/state", BROOT_CONFIG_DIR=iso + "/config/broot",
                   BR_INSTALL="no", TERM="xterm-256color")
        conf = iso + "/config/broot/conf.hjson"
        if graphics == "kitty":
            # a terminal which says it is Kitty and has a pixel size: Broot draws with the Kitty protocol
            env.update(TERM="xterm-kitty", KITTY_WINDOW_ID="1")
            if os.path.exists(conf):
                os.remove(conf)
        elif graphics == "sixel":
            env.update(TERM="xterm-256color")
            with open(conf, "w") as f:
                f.write("kitty_graphics_display: none\n")
        else:
            with open(conf, "w") as f:
                f.write("kitty_graphics_display: none\n")
        env.update(extra)
        return env

    def shim(self, kind):
        """A directory to put first on PATH. 'log': runs the real ffmpeg and logs its pid.
        'hang': never finishes, and has a helper process, to see the whole group die."""
        d = os.path.join(self.root, "shim_" + kind + str(len(self.shim_logs)))
        os.makedirs(d)
        log = d + "/log"
        open(log, "w").close()
        body = {
            "log": f'echo "$$ $*" >> {log}\nexec {self.real_ffmpeg} "$@"\n',
            "hang": f'sleep 120 &\necho "$$ $!" >> {log}\nwait\n',
        }[kind]
        with open(d + "/ffmpeg", "w") as f:
            f.write("#!/bin/bash\n" + body)
        os.chmod(d + "/ffmpeg", 0o755)
        self.shim_logs.append((kind, log))
        return d, log

    def logged(self, log):
        """lines of one shim log"""
        try:
            return open(log).read().splitlines()
        except OSError:
            return []

    def helper_pids(self):
        """every pid a shim wrote down: the only ffmpeg and sleep processes that count"""
        out = []
        for kind, log in self.shim_logs:
            for line in self.logged(log):
                toks = line.split()
                out += [int(t) for t in (toks[:2] if kind == "hang" else toks[:1]) if t.isdigit()]
        return out

    def survivors(self):
        """pids this run started which are still alive, with a description for the report"""
        live = [p for p in set(self.helper_pids() + self.pids) if alive(p)]
        info = []
        for p in live:
            ps = subprocess.run(["ps", "-o", "pid,ppid,pgid,etime,args", "-p", str(p)],
                                capture_output=True, text=True).stdout.splitlines()
            info.append(ps[-1][:140] if ps else str(p))
        return info

    def cleanup(self):
        """Release everything the run started, even after a failure. Only by pid."""
        for s in self.sessions:
            s.kill()
        for p in set(self.helper_pids()):
            try:
                os.killpg(p, signal.SIGKILL)
            except OSError:
                pass
            try:
                os.kill(p, signal.SIGKILL)
            except OSError:
                pass

    def session(self, sub, shim=None, path=None, extra=(), cwd=None, graphics=None):
        s = Session(self, cwd or os.path.join(self.fx, sub), shim, path, extra, graphics)
        self.sessions.append(s)
        return s


class Session:
    def __init__(self, h, cwd, shim=None, path=None, extra=(), graphics=None):
        self.h = h
        self.graphics = graphics
        env = h.env(graphics)
        if path is not None:
            env["PATH"] = path
        elif shim:
            env["PATH"] = shim + ":" + env["PATH"]
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(cwd)
            os.execve(h.binary, [h.binary, "--cmd", ":toggle_preview", *extra], env)
        h.pids.append(self.pid)
        pixels = (800, 1400) if graphics else (0, 0)  # a graphics terminal reports its size in pixels
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, *pixels))
        self.out = b""
        self.exited = None
        self.pump(1.5)
        self.baseline = {tuple(map(int, m)) for m in RGB.findall(self.out)}
        self.mark()

    def mark(self):
        self.m = len(self.out)

    def pump(self, seconds):
        """Read output for `seconds`, answering the terminal queries Broot may send."""
        end = time.time() + seconds
        while time.time() < end:
            ready, _, _ = select.select([self.fd], [], [], 0.05)
            if ready:
                try:
                    data = os.read(self.fd, 65536)
                except OSError:
                    self.reap()
                    return
                if not data:
                    self.reap()
                    return
                self.out += data
                if b"\x1b]11;?" in data:
                    os.write(self.fd, b"\x1b]11;rgb:0000/0000/0000\x07")
                if b"\x1b[5n" in data:
                    os.write(self.fd, b"\x1b[0n")
                if b"\x1b[c" in data:
                    os.write(self.fd, b"\x1b[?62;4;c" if self.graphics == "sixel" else b"\x1b[?62;c")
                if b"\x1b[16t" in data:
                    os.write(self.fd, b"\x1b[6;20;10t")
                if b"\x1b[?2;1;0S" in data:
                    os.write(self.fd, b"\x1b[?2;0;1400;800S")
        self.reap()

    def reap(self):
        if self.exited is None:
            pid, _ = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                self.exited = time.time()

    def send(self, data):
        os.write(self.fd, data)

    def down(self, n=1, gap=0.0):
        for _ in range(n):
            self.send(b"\x1b[B")
            if gap:
                time.sleep(gap)

    def apc(self):
        """Kitty graphics commands sent since the mark: the control keys of each"""
        return re.findall(rb"\x1b_G([^;\x1b]*)", self.out[self.m:])

    def text(self):
        """printable text since the mark, without escape sequences"""
        return ANSI.sub("", self.out[self.m:].decode("utf8", "replace"))

    def colors(self):
        c = collections.Counter(tuple(map(int, m)) for m in RGB.findall(self.out[self.m:]))
        for b in self.baseline:
            c.pop(b, None)
        return c

    def dominant(self):
        c = self.colors()
        return c.most_common(1)[0][0] if c else None

    def name_of(self, rgb):
        best = min(self.h.colors.items(), key=lambda kv: near(kv[1], rgb))
        return best[0], near(best[1], rgb)

    def pictures(self):
        """file names of the pictures drawn since the mark, in order, repeats merged"""
        seq = []
        for m in RGB.finditer(self.out[self.m:]):
            c = tuple(map(int, m.groups()))
            if c in self.baseline:
                continue
            name, dist = self.name_of(c)
            if dist <= 12 and (not seq or seq[-1] != name):
                seq.append(name)
        return seq

    def wait_color(self, expect, limit=8.0):
        """seconds until the dominant new colour is within 12 of `expect`, or None"""
        t0 = time.time()
        while time.time() - t0 < limit:
            self.pump(0.05)
            d = self.dominant()
            if d and near(d, expect) <= 12:
                return time.time() - t0
        return None

    def wait_text(self, needle, limit=8.0):
        t0 = time.time()
        while time.time() - t0 < limit:
            self.pump(0.05)
            if needle in self.text():
                return time.time() - t0
        return None

    def settle(self, quiet=1.5, limit=15.0):
        """pump until no output has come for `quiet` seconds"""
        t0 = last = time.time()
        size = len(self.out)
        while time.time() - t0 < limit and time.time() - last < quiet:
            self.pump(0.05)
            if len(self.out) != size:
                size, last = len(self.out), time.time()

    def selected(self):
        """Ground truth: ask Broot which file is selected, which also ends it."""
        self.send(b":print_path\r")
        end = time.time() + 5
        while self.exited is None and time.time() < end:
            self.pump(0.05)
        found = re.findall(rb"/(v\d{3}\.\w+)", self.out[-2000:])
        return found[-1].decode() if found else None

    def quit(self):
        """Ctrl-Q. Seconds until the process ended, or None if it did not."""
        t0 = time.time()
        self.send(b"\x11")
        while self.exited is None and time.time() < t0 + 10:
            self.pump(0.05)
        return None if self.exited is None else self.exited - t0

    def kill(self):
        if self.exited is None:
            try:
                os.kill(self.pid, signal.SIGKILL)
            except OSError:
                pass
            time.sleep(0.2)
            self.reap()
        try:
            os.close(self.fd)
        except OSError:
            pass
