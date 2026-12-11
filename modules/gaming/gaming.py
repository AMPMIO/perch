#!/usr/bin/env python3
"""Gaming: a screen for playing on this Mac.

CPU and GPU load, ping, jitter and packet loss to a host (PERCH_GAMING_HOST, default 1.1.1.1,
or your game's server), how long you've been playing tonight with an optional "stop at"
reminder (PERCH_GAMING_STOP, e.g. "01:00"), controller and headset batteries, and Discord
mute / deafen buttons (Discord's default shortcuts, pressed by perch-hub).

Frame rates need the game's own numbers or Windows tools (PresentMon): that's for a later
perch-hub on Windows.
"""
import os
import re
import statistics
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch, w  # noqa: E402

HOST = os.environ.get("PERCH_GAMING_HOST", "").strip() or "1.1.1.1"
STOP = os.environ.get("PERCH_GAMING_STOP", "").strip()

p = Perch("gaming")
S = {"pings": [], "lost": 0, "sent": 0, "cpu": 0.0, "gpu": 0.0, "batteries": [], "since": None, "warned": set()}
lock = threading.Lock()


def sh(*cmd, timeout=5):
    try:
        return subprocess.run(cmd, capture_output=True, text=True, timeout=timeout).stdout
    except (subprocess.TimeoutExpired, OSError):
        return ""


def cpu():
    m = re.search(r"([\d.]+)% idle", sh("top", "-l", "1", "-n", "0", "-s", "0"))
    return 100.0 - float(m.group(1)) if m else 0.0


def gpu():
    m = re.search(r'"Device Utilization %"=(\d+)', sh("ioreg", "-r", "-d", "1", "-c", "IOAccelerator"))
    return float(m.group(1)) if m else 0.0


def batteries():
    """Controllers, headsets, mice: anything that reports a battery level."""
    out, name, res = sh("ioreg", "-r", "-k", "BatteryPercent", "-l"), None, []
    for line in out.splitlines():
        m = re.search(r'"Product" = "([^"]+)"', line)
        if m:
            name = m.group(1)
        m = re.search(r'"BatteryPercent" = (\d+)', line)
        if m and name:
            res.append((name, int(m.group(1))))
            name = None
    return res


def ping_once():
    out = sh("ping", "-c", "1", "-t", "1", HOST, timeout=3)
    m = re.search(r"time=([\d.]+) ms", out)
    with lock:
        S["sent"] += 1
        if m:
            S["pings"] = (S["pings"] + [float(m.group(1))])[-40:]
        else:
            S["lost"] += 1


def stop_check():
    if not STOP or not re.match(r"^\d{1,2}:\d{2}$", STOP):
        return
    h, m = map(int, STOP.split(":"))
    now = time.localtime()
    mins_now = now.tm_hour * 60 + now.tm_min
    target = h * 60 + m
    left = (target - mins_now) % (24 * 60)
    day = time.strftime("%Y-%m-%d")
    for when, title in ((10, f"10 minutes to {STOP}"), (0, f"It's {STOP}: time to stop")):
        key = f"{day}-{when}"
        if left == when and key not in S["warned"]:
            S["warned"].add(key)
            p.notify(title, "You said you'd stop then.", tone="warn" if when == 0 else "", source="Gaming")


def draw():
    with lock:
        pings = list(S["pings"])
        loss = 100.0 * S["lost"] / S["sent"] if S["sent"] else 0.0
    last = pings[-1] if pings else None
    jitter = statistics.mean(abs(a - b) for a, b in zip(pings, pings[1:])) if len(pings) > 2 else 0.0
    tone = "err" if (last or 0) > 120 or loss > 5 else "warn" if (last or 0) > 60 else "ok"
    since = S["since"]
    played = int((time.time() - since) / 60) if since else 0
    session = f"{played // 60}h {played % 60:02d}m" if played >= 60 else f"{played} min"
    bats = S["batteries"]
    p.screen("main", [
        w.gauge("cpu", "CPU", value=S["cpu"] / 100.0, text=f"{S['cpu']:.0f}%"),
        w.gauge("gpu", "GPU", value=S["gpu"] / 100.0, text=f"{S['gpu']:.0f}%"),
        w.spark("ping", f"Ping · {HOST}", values=pings or [0], text=f"{last:.0f} ms" if last is not None else "—",
                sub=f"jitter {jitter:.0f} ms · loss {loss:.0f}%", tone=tone, span=[2, 1]),
        w.stat("session", "Playing", text=session, sub=f"stop at {STOP}" if STOP else "since you opened this"),
        w.list("bat", "Batteries", [(n[:18], f"{v}%", "err" if v < 15 else "warn" if v < 30 else "ok") for n, v in bats] or [("No controllers", "")]),
        w._mk("button", "mute", "Discord mute", text="MIC", tone="#ee5858"),
        w._mk("button", "deafen", "Discord deafen", text="EAR", tone="#7c9cff"),
    ], title="Gaming", cols=4, rows=2)


@p.on("input")
def on_input(ev):
    if ev.get("screen") != "main" or ev.get("kind") != "tap":
        return
    combo = {"mute": "cmd+shift+m", "deafen": "cmd+shift+d"}.get(ev.get("widget", ""))
    if combo:
        p.send({"type": "keys", "combo": combo})


@p.on("visible")
def on_visible(ev):
    if p.visible == "main" and S["since"] is None:
        S["since"] = time.time()


def fast():
    while not p.closed:
        if p.visible == "main":
            ping_once()
        p._closed.wait(1.0 if p.visible == "main" else 10)


def slow():
    while not p.closed:
        if p.visible == "main":
            S["cpu"], S["gpu"] = cpu(), gpu()
            draw()
        stop_check()
        p._closed.wait(2.0 if p.visible == "main" else 30)


def rare():
    while not p.closed:
        S["batteries"] = batteries()
        p._closed.wait(60)


for f in (fast, slow, rare):
    threading.Thread(target=f, daemon=True).start()
draw()
p.run_forever()
