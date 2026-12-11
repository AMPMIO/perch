#!/usr/bin/env python3
"""Now Playing for macOS: Spotify and Apple Music, read and controlled via AppleScript.

  knob        volume of the active player
  knob press  play / pause
  tap         transport icons (prev / play-pause / next); tap elsewhere toggles modern <-> retro

Only talks to an app that is already running (checked with pgrep), so it never launches one.
The first time it controls an app, macOS asks once for permission
(System Settings -> Privacy & Security -> Automation).

hub.toml:
    [[module]]
    name = "media"
    command = ["python3", "modules/nowplaying-mac/nowplaying.py"]
    env = { PERCH_MEDIA_STYLE = "modern" }    # or "retro"
"""
import hashlib
import os
import subprocess
import sys
import time
import urllib.request

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch, w  # noqa: E402

D = "\x1f"
APPS = {
    "Spotify": {
        "proc": "Spotify",
        "state": """tell application "Spotify"
  set d to ASCII character 31
  set s to player state as string
  if s is "stopped" then return "stopped"
  set t to current track
  return s & d & (name of t) & d & (artist of t) & d & (album of t) & d & (player position as string) & d & ((duration of t) / 1000 as string) & d & (artwork url of t) & d & (sound volume as string) & d & (id of t)
end tell""",
    },
    "Music": {
        "proc": "Music",
        "state": """tell application "Music"
  set d to ASCII character 31
  set s to player state as string
  if s is "stopped" then return "stopped"
  set t to current track
  return s & d & (name of t) & d & (artist of t) & d & (album of t) & d & (player position as string) & d & (duration of t as string) & d & "" & d & (sound volume as string) & d & (persistent ID of t)
end tell""",
    },
}
MUSIC_ART = """tell application "Music"
  try
    set raw to raw data of artwork 1 of current track
  on error
    return "none"
  end try
end tell
set f to open for access (POSIX file "%s") with write permission
set eof f to 0
write raw to f
close access f
return "ok\""""


def running(proc):
    return subprocess.run(["pgrep", "-xq", proc]).returncode == 0


def osa(script, timeout=4):
    try:
        r = subprocess.run(["osascript", "-e", script], capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return None
    return r.stdout.strip() if r.returncode == 0 else None


def num(s):
    try:
        return float(s.replace(",", "."))
    except (ValueError, AttributeError):
        return 0.0


def poll(app):
    out = osa(APPS[app]["state"])
    if not out or out == "stopped":
        return None
    f = out.split(D)
    if len(f) < 9:
        return None
    return {"app": app, "playing": f[0] == "playing", "title": f[1], "artist": f[2], "album": f[3],
            "pos": num(f[4]), "dur": num(f[5]), "art": f[6], "vol": num(f[7]) / 100.0, "id": f[8]}


p = Perch("media")
style = os.environ.get("PERCH_MEDIA_STYLE", "modern")
host = os.uname().nodename.split(".")[0].replace("-", " ")
cur = {"track": None, "app": None, "vol": 0.5, "sent_at": 0.0, "state": None}


def active():
    states = [s for s in (poll(a) for a in APPS if running(APPS[a]["proc"])) if s]
    playing = [s for s in states if s["playing"]]
    if playing:
        return playing[0]
    same = [s for s in states if s["app"] == cur["app"]]
    return (same or states or [None])[0]


def push_art(s):
    try:
        if s["app"] == "Spotify" and s["art"].startswith("https://"):
            with urllib.request.urlopen(s["art"], timeout=5) as r:
                p.image("art", data=r.read())
        elif s["app"] == "Music":
            path = os.path.join("/tmp", f"perch-music-art-{os.getuid()}")
            if osa(MUSIC_ART % path) == "ok":
                p.image("art", path=path)
    except Exception as e:  # art is best effort
        print(f"art: {e}", file=sys.stderr)


def widget(s):
    if not s:
        return w.nowplaying("np", source=f"{host}", style=style, playing=False)
    return w.nowplaying("np", title=s["title"], artist=s["artist"], album=s["album"],
                        source=f"{s['app']} · {host}", image="art", position=round(s["pos"], 1),
                        duration=s["dur"], playing=s["playing"], level=s["vol"], style=style)


def control(cmd):
    app = cur["app"]
    if app and running(APPS[app]["proc"]):
        osa(f'tell application "{app}" to {cmd}')


@p.on("input")
def on_input(ev):
    global style
    kind, wid = ev["kind"], ev.get("widget", "")
    if kind == "knob" and cur["app"]:
        cur["vol"] = min(1.0, max(0.0, cur["vol"] + 0.04 * ev.get("value", 0)))
        p.patch("now", {"id": "np", "level": cur["vol"]})
        control(f"set sound volume to {int(cur['vol'] * 100)}")
    elif kind == "press" or wid.endswith("#toggle"):
        control("playpause")
    elif wid.endswith("#next"):
        control("next track")
    elif wid.endswith("#prev"):
        control("previous track")
    elif kind == "tap" and wid == "np":
        style = "retro" if style != "retro" else "modern"
        p.patch("now", {"id": "np", "style": style})
    cur["sent_at"] = 0  # refresh soon


p.screen("now", [widget(None)], title="Now Playing", cols=1, rows=1, knob="capture")
while not p.closed:
    s = active()
    if s:
        cur["app"] = s["app"]
        cur["vol"] = s["vol"]
        key = (s["app"], s["id"])
        if key != cur["track"]:
            cur["track"] = key
            push_art(s)
            p.patch("now", widget(s))
            cur["sent_at"] = time.time()
        # the device interpolates position; resync on state changes and every 10 s
        state = (s["playing"], s["title"])
        if state != cur["state"] or time.time() - cur["sent_at"] > 10:
            p.patch("now", widget(s))
            cur["state"], cur["sent_at"] = state, time.time()
    elif cur["track"] is not None:
        cur.update(track=None, state=None)
        p.patch("now", widget(None))
    p._closed.wait(1.0 if p.is_visible("now") else 3.0)
