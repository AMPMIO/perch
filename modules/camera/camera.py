#!/usr/bin/env python3
"""Camera on the Car Thing: your webcam as a mirror, or the person you're on a call with.

Mount the Car Thing just under your webcam and switch to "Call": the other person's face sits
right below the lens, so looking at them looks like eye contact.

  press        switch between You (webcam mirror) and Call (your call window)
  knob         zoom in and out

The camera is only on while this screen is showing (after a moment, so turning the knob
past it doesn't flash the camera light). macOS asks perch-hub for Camera access
the first time (and Screen Recording for the call view). Needs Xcode's command line tools
to build the small capture helper on first run (xcode-select --install).

Environment (all optional):
  PERCH_CAMERA_MODE    self | call                    start in this view (default self)
  PERCH_CAMERA_DEVICE  camera name or index           default: the first real (non-virtual) camera
  PERCH_CAMERA_APPS    "zoom.us,Discord"              what counts as a call window
  PERCH_CAMERA_FPS     frames per second              default 12
"""
import os
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch, iter_jpegs, w  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
SOURCE = os.path.join(HERE, "capture.swift")
HELPER = os.path.expanduser("~/Library/Caches/perch/bin/perch-capture")
FPS = os.environ.get("PERCH_CAMERA_FPS", "12")
DEVICE = os.environ.get("PERCH_CAMERA_DEVICE", "")
APPS = os.environ.get("PERCH_CAMERA_APPS", "")

HINTS = {
    "camera": ("Camera access needed", "Allow perch-hub in System Settings › Privacy & Security › Camera"),
    "screen": ("Screen Recording needed", "Allow perch-hub in System Settings › Privacy & Security › Screen & System Audio Recording"),
}

p = Perch("camera")
st = {"mode": os.environ.get("PERCH_CAMERA_MODE", "self"), "zoom": 1.0, "source": "", "error": "",
      "proc": None, "want": False, "told": set(), "seen": 0.0}
SETTLE = 0.8  # seconds the screen must stay up before the camera turns on
lock = threading.Lock()


def label():
    view = "You" if st["mode"] == "self" else "Call"
    zoom = f"  ·  {st['zoom']:.1f}×" if st["zoom"] > 1.01 else ""
    return f"{view}{'  ·  ' + st['source'] if st['source'] else ''}{zoom}"


def render(waiting=None):
    if waiting is None:
        if st["error"]:
            waiting = st["error"]
        elif st["source"]:
            waiting = "Waiting for the picture…"
        else:
            waiting = "Starting camera…" if st["mode"] == "self" else "Looking for your call…"
    p.screen("view", [w.video("v", "cam", label=label(), waiting=waiting, full=True)],
             title="Camera", cols=1, rows=1, knob="capture")


def build():
    """Compile the capture helper once (and again when capture.swift changes)."""
    try:
        if os.path.getmtime(HELPER) >= os.path.getmtime(SOURCE):
            return True
    except OSError:
        pass
    os.makedirs(os.path.dirname(HELPER), exist_ok=True)
    render("Building the capture helper…")
    try:
        r = subprocess.run(["swiftc", "-O", "-parse-as-library", "-o", HELPER, SOURCE],
                           capture_output=True, text=True, timeout=600)
    except (OSError, subprocess.TimeoutExpired) as e:
        st["error"] = f"Can't build the capture helper: {e}"
        return False
    if r.returncode != 0:
        err = (r.stderr.strip().splitlines() or ["swiftc failed"])[-1]
        st["error"] = "Needs Xcode's command line tools (xcode-select --install)" if "xcrun" in err else err[:120]
        return False
    return True


def stop():
    proc, st["proc"] = st["proc"], None
    if proc and proc.poll() is None:
        try:
            proc.stdin.close()
        except OSError:
            pass
        try:
            proc.wait(1.5)
        except subprocess.TimeoutExpired:
            proc.terminate()


def start():
    stop()
    if not build():
        render()
        return
    cmd = [HELPER, "camera" if st["mode"] == "self" else "window", "--fps", FPS, "--zoom", f"{st['zoom']:.2f}"]
    if st["mode"] == "self":
        cmd += ["--mirror"] + (["--device", DEVICE] if DEVICE else [])
    elif APPS:
        cmd += ["--app", APPS]
    st["source"], st["error"] = "", ""
    render()
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            text=False)
    st["proc"] = proc
    threading.Thread(target=pump, args=(proc,), daemon=True).start()
    threading.Thread(target=watch, args=(proc,), daemon=True).start()


def pump(proc):
    for jpg in iter_jpegs(proc.stdout):
        if proc is not st["proc"]:
            return
        p.frame("cam", jpg)


def watch(proc):
    """The helper's stderr: what it's showing, or why it can't."""
    why = ""
    for raw in proc.stderr:
        line = raw.decode(errors="replace").strip()
        if line.startswith("source: ") and proc is st["proc"]:
            st["source"] = line[8:][:48]
            render()
        elif line.startswith("asking: ") and proc is st["proc"]:
            what = "Camera" if "camera" in line else "Screen Recording"
            render(f"Allow {what} for perch-hub on your Mac")
        elif line.startswith(("denied: ", "nothing: ", "failed: ", "stopped: ")):
            why = line
    proc.wait()
    if proc is not st["proc"]:
        return
    kind = why.split(":", 1)[0]
    if kind == "denied":
        what = "camera" if "camera" in why else "screen"
        title, hint = HINTS[what]
        st["error"] = f"{title}. {hint}"
        if what not in st["told"]:
            st["told"].add(what)
            p.notify(title, hint, tone="warn", open="x-apple.systempreferences:com.apple.preference.security?Privacy_"
                     + ("Camera" if what == "camera" else "ScreenCapture"))
    elif kind == "nothing":
        st["error"] = "No camera found" if st["mode"] == "self" else "No call window (Zoom, FaceTime, Teams, Meet…)"
    else:
        st["error"] = why.split(": ", 1)[-1][:120] or f"Capture stopped ({proc.returncode})"
    st["proc"] = None
    render()


@p.on("visible")
def on_visible(msg):
    if msg.get("screen") != "view":
        st["seen"] = 0.0
        with lock:
            if st["want"]:
                st["want"] = False
                stop()
        return
    at = st["seen"] = time.time()

    def settle():
        time.sleep(SETTLE)
        with lock:
            if st["seen"] == at and not st["want"]:
                st["want"] = True
                start()
    threading.Thread(target=settle, daemon=True).start()


@p.on("input")
def on_input(ev):
    if ev.get("screen") != "view":
        return
    with lock:
        kind = ev.get("kind")
        if kind in ("press", "tap"):
            st["mode"] = "call" if st["mode"] == "self" else "self"
            st["zoom"] = 1.0
            start()
        elif kind == "knob":
            st["zoom"] = round(min(4.0, max(1.0, st["zoom"] + 0.1 * (1 if ev.get("value", 0) > 0 else -1))), 2)
            proc = st["proc"]
            if proc and proc.poll() is None:
                try:
                    proc.stdin.write(f"zoom {st['zoom']}\n".encode())
                    proc.stdin.flush()
                except OSError:
                    pass
            render()


render()
threading.Thread(target=lambda: build() and render(), daemon=True).start()
while not p.closed:
    time.sleep(3)
    with lock:
        # no call window yet: keep looking while the screen is up
        if st["want"] and st["proc"] is None and st["mode"] == "call" and st["error"].startswith("No call window"):
            start()
stop()
