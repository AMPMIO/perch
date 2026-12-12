"""Live frequency bands for the Now Playing visualiser.

Runs perch-spectrum (spectrum.swift, built on first use) only while Now Playing is on screen and
something plays, and patches its bands into the widget as `values` (0..1, low to high, ~20 a second).
macOS asks perch-hub once for Screen & System Audio Recording; without it the bars stay animated
but don't follow the music, and it tries again a minute later (so allowing it later just works).
PERCH_MEDIA_VISUALISER=off never starts it.
"""
import os
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
SOURCE = os.path.join(HERE, "spectrum.swift")
HELPER = os.path.expanduser("~/Library/Caches/perch/bin/perch-spectrum")


class Visualiser:
    def __init__(self, p, screen="now", wid="np", bands=24, fps=20):
        self.p, self.screen, self.wid = p, screen, wid
        self.bands, self.fps = bands, fps
        self.off = os.environ.get("PERCH_MEDIA_VISUALISER", "on").strip().lower() in ("0", "off", "no", "false")
        self.proc = None
        self.denied = 0.0  # when macOS last said no
        self.broken = False
        self.sent = None

    def want(self, on):
        if on and not (self.off or self.broken or time.time() - self.denied < 60):
            self.start()
        else:
            self.stop()

    def build(self):
        try:
            if os.path.getmtime(HELPER) >= os.path.getmtime(SOURCE):
                return True
        except OSError:
            pass
        os.makedirs(os.path.dirname(HELPER), exist_ok=True)
        try:
            r = subprocess.run(["swiftc", "-O", "-parse-as-library", "-o", HELPER, SOURCE],
                               capture_output=True, text=True, timeout=600)
        except (OSError, subprocess.TimeoutExpired) as e:
            r = None
            err = str(e)
        if r is None or r.returncode != 0:
            err = err if r is None else ((r.stderr.strip().splitlines() or ["swiftc failed"])[-1])
            print(f"visualiser: can't build the spectrum helper: {err}", file=sys.stderr)
            self.broken = True
            return False
        return True

    def start(self):
        if self.proc and self.proc.poll() is None:
            return
        if not self.build():
            return
        proc = subprocess.Popen([HELPER, "--bands", str(self.bands), "--fps", str(self.fps)],
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                text=True, bufsize=1)
        self.proc = proc
        threading.Thread(target=self.pump, args=(proc,), daemon=True).start()
        threading.Thread(target=self.watch, args=(proc,), daemon=True).start()

    def pump(self, proc):
        for line in proc.stdout:
            if proc is not self.proc:
                return
            if not line.startswith("v "):
                continue
            try:
                vals = [round(float(x), 2) for x in line.split()[1:]]
            except ValueError:
                continue
            if vals == self.sent:
                continue  # silence costs nothing
            self.sent = vals
            self.p.patch(self.screen, {"id": self.wid, "values": vals})

    def watch(self, proc):
        for line in proc.stderr:
            line = line.strip()
            if line.startswith("denied: "):
                if not self.denied:
                    print("visualiser: Screen & System Audio Recording isn't allowed for perch-hub; "
                          "the bars won't follow the music until it is (checked again every minute)", file=sys.stderr)
                self.denied = time.time()
            elif line.startswith(("failed: ", "stopped: ", "nothing: ")):
                print(f"visualiser: {line}", file=sys.stderr)
            elif line.startswith("source: "):
                print(f"visualiser: listening to {line[8:]}", file=sys.stderr)

    def stop(self):
        proc, self.proc = self.proc, None
        if proc and proc.poll() is None:
            try:
                proc.stdin.close()
            except OSError:
                pass
            try:
                proc.wait(1.5)
            except subprocess.TimeoutExpired:
                proc.terminate()
        if self.sent:
            self.sent = None
            self.p.patch(self.screen, {"id": self.wid, "values": []})
