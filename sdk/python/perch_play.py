#!/usr/bin/env python3
"""Play a video on the Car Thing: the picture on its screen, the sound on this Mac
(the Car Thing has microphones but no speaker).

  perch play https://www.youtube.com/watch?v=...   anything yt-dlp knows, a file, or a stream URL
  perch play --mute <url>                          picture only

On the device: press the knob to pause, turn it to skip 10 s; Back leaves the screen and the
video keeps playing until it ends (or you stop this command).
Needs ffmpeg (and yt-dlp for sites): brew install ffmpeg yt-dlp
"""
import os
import shutil
import signal
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from perch_sdk import HubUnavailable, Perch, iter_jpegs, w  # noqa: E402

FPS = int(os.environ.get("PERCH_VIDEO_FPS", "15"))
FORMAT = "bv*[height<=480][vcodec!^=av01]+ba/b[height<=480]/b"


CACHE = os.path.expanduser(os.environ.get("PERCH_VIDEO_CACHE", "~/Library/Caches/perch/video"
                                          if sys.platform == "darwin" else "~/.cache/perch/video"))
KEEP = 8  # cached videos to keep
PIDFILE = os.path.join(CACHE, "playing.pid")


def take_over():
    """One player at a time: a new `perch play` stops the one already playing."""
    os.makedirs(CACHE, exist_ok=True)
    try:
        old = int(open(PIDFILE).read().strip())
        cmd = subprocess.run(["ps", "-p", str(old), "-o", "command="], capture_output=True, text=True).stdout
        if old != os.getpid() and "perch" in cmd and "play" in cmd:
            os.kill(old, signal.SIGTERM)
            for _ in range(30):
                time.sleep(0.1)
                os.kill(old, 0)
    except (OSError, ValueError):
        pass
    with open(PIDFILE, "w") as f:
        f.write(str(os.getpid()))


def release():
    try:
        if open(PIDFILE).read().strip() == str(os.getpid()):
            os.remove(PIDFILE)
    except OSError:
        pass


def _stop(*_):
    raise KeyboardInterrupt


def probe(path):
    """Duration of a local file in seconds (0 if unknown)."""
    try:
        out = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", path],
                             capture_output=True, text=True, timeout=20)
        return float(out.stdout.strip() or 0)
    except (OSError, ValueError, subprocess.TimeoutExpired):
        return 0


def resolve(url, progress=lambda pct: None):
    """(title, [local file or stream url], duration). Sites go through yt-dlp into a small cache
    (YouTube refuses to stream to anything but its own player), so seeking is instant."""
    if os.path.exists(url) or not shutil.which("yt-dlp") or url.startswith(("rtsp:", "rtmp:", "udp:")):
        return os.path.basename(url), [url], probe(url) if os.path.exists(url) else 0
    os.makedirs(CACHE, exist_ok=True)
    cmd = ["yt-dlp", "--no-playlist", "--no-warnings", "--newline", "--progress", "--no-simulate",
           "-f", FORMAT, "-o", os.path.join(CACHE, "%(id)s.%(ext)s"),
           "-O", "before_dl:TITLE %(title)s", "-O", "after_move:FILE %(filepath)s", url]
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    title, path, last = url, None, -1
    try:
        for line in proc.stdout:
            line = line.strip()
            if line.startswith("TITLE "):
                title = line[6:]
            elif line.startswith("FILE "):
                path = line[5:]
            elif line.startswith("[download]") and "%" in line:
                try:
                    pct = float(line.split("%")[0].split()[-1])
                except ValueError:
                    continue
                if int(pct) != last:
                    last = int(pct)
                    progress(pct)
        proc.wait()
    except BaseException:
        proc.terminate()
        raise
    if proc.returncode != 0 or not path or not os.path.exists(path):
        err = proc.stderr.read().strip().splitlines()
        raise RuntimeError(err[-1] if err else "yt-dlp found nothing to play")
    files = sorted((os.path.join(CACHE, f) for f in os.listdir(CACHE)), key=os.path.getmtime)
    for old in files[:-KEEP]:
        try:
            os.remove(old)
        except OSError:
            pass
    return title, [path], probe(path)


def fmt(s):
    s = max(0, int(s))
    return f"{s // 3600}:{s // 60 % 60:02d}:{s % 60:02d}" if s >= 3600 else f"{s // 60}:{s % 60:02d}"


class Player:
    def __init__(self, p, title, urls, duration, mute):
        self.p, self.title, self.urls, self.duration, self.mute = p, title, urls, duration, mute
        self.pos = 0.0          # where the current ffmpeg run started
        self.frames = 0         # frames shown since then
        self.proc = None
        self.paused = False
        self.done = threading.Event()
        self.lock = threading.Lock()
        self.seek_to = None

    def now(self):
        return self.pos + self.frames / FPS

    def start(self, at):
        self.stop_proc()
        self.pos, self.frames = max(0.0, at), 0
        cmd = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-nostdin"]
        for u in self.urls:
            cmd += ["-re", "-ss", f"{self.pos:.2f}", "-i", u]
        vf = f"fps={FPS},scale=800:480:force_original_aspect_ratio=increase,crop=800:480"
        cmd += ["-map", "0:v:0", "-vf", vf, "-q:v", "6", "-f", "image2pipe", "-vcodec", "mjpeg", "pipe:1"]
        if not self.mute:
            cmd += ["-map", f"{len(self.urls) - 1}:a:0?", "-ac", "2", "-f", "audiotoolbox", "-"]
        self.proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        threading.Thread(target=self.pump, args=(self.proc,), daemon=True).start()

    def stop_proc(self):
        if self.proc and self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(2)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        self.proc = None

    def pump(self, proc):
        for jpg in iter_jpegs(proc.stdout):
            if proc is not self.proc:
                return
            self.frames += 1
            self.p.frame("frame", jpg)
        proc.wait()
        if proc is self.proc and not self.paused:
            err = proc.stderr.read().decode(errors="replace").strip()
            if err and proc.returncode:
                print(f"perch play: ffmpeg: {err.splitlines()[-1]}", file=sys.stderr)
            self.done.set()

    def label(self):
        t = fmt(self.now()) + (f" / {fmt(self.duration)}" if self.duration else "")
        return f"{'Paused · ' if self.paused else ''}{self.title[:48]}  ·  {t}"

    def toggle(self):
        with self.lock:
            if self.paused:
                self.paused = False
                self.start(self.pos)
            else:
                self.paused = True
                self.stop_proc()
                self.pos, self.frames = self.now(), 0

    def skip(self, seconds):
        with self.lock:
            target = self.now() + seconds if not self.paused else self.pos + seconds
            if self.duration:
                target = min(target, self.duration - 1)
            if self.paused:
                self.pos = max(0.0, target)
            else:
                self.start(target)


def main(argv):
    mute = "--mute" in argv
    args = [a for a in argv if a != "--mute"]
    if not args:
        print(__doc__.strip(), file=sys.stderr)
        return 1
    if not shutil.which("ffmpeg"):
        print("perch play: needs ffmpeg (brew install ffmpeg)", file=sys.stderr)
        return 1
    signal.signal(signal.SIGTERM, _stop)
    take_over()
    try:
        return play(args[0], mute)
    except KeyboardInterrupt:
        return 0
    finally:
        release()


def play(url, mute):
    try:
        p = Perch("video", timeout=1.5)
    except HubUnavailable as e:
        print(f"perch: {e}", file=sys.stderr)
        return 3
    p.screen("play", [w.video("v", "frame", label="Loading…", waiting="Loading…", full=True)],
             title="Video", cols=1, rows=1, knob="capture")
    p.show("play")
    def progress(pct):
        p.patch("play", {"id": "v", "label": f"Downloading {pct:.0f}%", "text": f"Downloading {pct:.0f}%"})

    try:
        title, urls, duration = resolve(url, progress)
    except KeyboardInterrupt:
        p.remove("play")
        p.close()
        raise
    except Exception as e:  # noqa: BLE001
        p.notify("Can't play that", str(e)[:120], tone="err")
        p.remove("play")
        p.close()
        print(f"perch play: {e}", file=sys.stderr)
        return 1
    player = Player(p, title, urls, duration, mute)

    @p.on("input")
    def _(ev):
        if ev.get("screen") != "play":
            return
        if ev.get("kind") in ("press", "tap"):
            player.toggle()
        elif ev.get("kind") == "knob":
            player.skip(10 * (1 if ev.get("value", 0) > 0 else -1))

    print(f"perch play: {title}")
    player.start(0)
    try:
        while not player.done.wait(1.0):
            p.patch("play", {"id": "v", "label": player.label()})
    except KeyboardInterrupt:
        pass
    player.stop_proc()
    p.remove("play")
    time.sleep(0.2)
    p.close()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
