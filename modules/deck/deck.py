#!/usr/bin/env python3
"""Deck: a screen of programmable buttons on the Car Thing.

Pages of buttons from ~/.config/perch/deck.toml (Perch for Mac's Deck page edits it), plus
built-in pages for popular apps (presets.toml next to this file) that come up by themselves
when that app is in front. Tap a button, or turn the knob to pick one and press.

A button's action:
  keys        a shortcut, e.g. "cmd+shift+5" (pressed by perch-hub, which has Accessibility)
  type        text typed into the app in front
  open        an app name, a file or a URL
  shell       a shell command (runs in your login shell)
  shortcut    a macOS Shortcut by name
  applescript an AppleScript snippet
  media       playpause | next | previous | volup | voldown | mute
  mic         toggles the Mac's microphone (lights up while muted)
  page        go to another page (by name)
  screen      show a Perch screen, e.g. "bots/main"
  prompt      send words to a bot, e.g. "What's on my calendar today?"
"""
import os
import re
import subprocess
import sys
import threading

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch, w  # noqa: E402

try:
    import tomllib
except ImportError:  # Python < 3.11
    tomllib = None

HERE = os.path.dirname(os.path.abspath(__file__))
CONFIG = os.path.expanduser(os.environ.get("PERCH_DECK_CONFIG", "~/.config/perch/deck.toml"))
PRESETS = os.path.join(HERE, "presets.toml")

STARTER = {
    "cols": 4, "rows": 2, "follow_apps": True,
    "page": [{"name": "Deck", "button": [
        {"label": "Mic", "glyph": "MIC", "color": "#ee5858", "action": "mic"},
        {"label": "Play / pause", "glyph": "▶", "action": "media", "value": "playpause"},
        {"label": "Next", "glyph": "▶▶", "action": "media", "value": "next"},
        {"label": "Volume up", "glyph": "+", "action": "media", "value": "volup"},
        {"label": "Screenshot", "glyph": "⌘⇧5", "action": "keys", "value": "cmd+shift+5"},
        {"label": "Lock", "glyph": "LOCK", "color": "#8e93a4", "action": "keys", "value": "ctrl+cmd+q"},
        {"label": "Bots", "glyph": "AI", "color": "#7c9cff", "action": "screen", "value": "bots/main"},
        {"label": "Volume down", "glyph": "−", "action": "media", "value": "voldown"},
    ]}],
}

state = {"page": 0, "auto": None, "mic_was": 75, "front": ""}
lock = threading.Lock()


def load(path):
    if not tomllib or not os.path.exists(path):
        return None
    try:
        with open(path, "rb") as f:
            return tomllib.load(f)
    except Exception as e:  # a typo in the file shouldn't kill the deck
        print(f"deck: {path}: {e}", file=sys.stderr)
        return None


cfg = presets = pages = None
COLS, ROWS = 4, 2
_mtime = None


def configure():
    """(Re)read deck.toml: on start, and whenever Perch for Mac saves it."""
    global cfg, presets, pages, COLS, ROWS, _mtime
    try:
        _mtime = os.stat(CONFIG).st_mtime
    except FileNotFoundError:
        _mtime = None
    cfg = load(CONFIG) or STARTER
    presets = (load(PRESETS) or {}).get("page", []) if cfg.get("follow_apps", True) else []
    pages = cfg.get("page") or STARTER["page"]
    COLS = max(1, min(6, int(cfg.get("cols", 4))))
    ROWS = max(1, min(4, int(cfg.get("rows", 2))))
    if state.get("auto") is not None and state["auto"] >= len(presets):
        state["auto"] = None


def changed():
    try:
        return os.stat(CONFIG).st_mtime != _mtime
    except FileNotFoundError:
        return _mtime is not None


configure()
p = Perch("deck")


def osa(script):
    return subprocess.run(["osascript", "-e", script], capture_output=True, text=True).stdout.strip()


def mic_muted():
    try:
        return int(osa("input volume of (get volume settings)") or "1") == 0
    except ValueError:
        return False


def current():
    """The page on screen: an app's preset while it's in front, else the chosen page."""
    if state["auto"] is not None:
        return presets[state["auto"]]
    return pages[state["page"] % len(pages)]


def draw():
    pg = current()
    buttons = pg.get("button", [])[: COLS * ROWS]
    muted = mic_muted() if any(b.get("action") == "mic" for b in buttons) else False
    ws = []
    for i, b in enumerate(buttons):
        on = b.get("action") == "mic" and muted
        ws.append(w._mk("button", f"b{i}", b.get("label", ""), text=b.get("glyph", ""), tone=b.get("color") or None,
                        state="on" if on else None, sub=("MUTED" if on else b.get("sub")) or None))
    title = pg.get("name", "Deck")
    if state["auto"] is not None:
        title = f"{title} · in front"
    elif len(pages) > 1:
        title = f"{title} · {state['page'] % len(pages) + 1}/{len(pages)}"
    p.screen("main", ws, title=title, cols=COLS, rows=ROWS)


def run_shell(cmd):
    shell = os.environ.get("SHELL", "/bin/zsh")
    subprocess.Popen([shell, "-lc", cmd], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def player():
    running = osa('tell application "System Events" to (name of processes) contains "Spotify"')
    return "Spotify" if running == "true" else "Music"


def act(b):
    a, v = b.get("action", ""), str(b.get("value", ""))
    if a == "keys":
        p.send({"type": "keys", "combo": v})
    elif a == "type":
        p.send({"type": "keys", "text": v})
    elif a == "open":
        args = ["open", v] if (v.startswith(("/", "~", "http://", "https://")) or "://" in v) else ["open", "-a", v]
        subprocess.Popen([os.path.expanduser(x) for x in args], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    elif a == "shell":
        run_shell(v)
    elif a == "shortcut":
        subprocess.Popen(["shortcuts", "run", v], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    elif a == "applescript":
        threading.Thread(target=osa, args=(v,), daemon=True).start()
    elif a == "media":
        if v in ("playpause", "next", "previous"):
            cmd = {"playpause": "playpause", "next": "next track", "previous": "previous track"}[v]
            osa(f'tell application "{player()}" to {cmd}')
        elif v in ("volup", "voldown"):
            step = 6 if v == "volup" else -6
            osa(f"set volume output volume ((output volume of (get volume settings)) + {step})")
        elif v == "mute":
            osa("set volume output muted (not (output muted of (get volume settings)))")
    elif a == "mic":
        if mic_muted():
            osa(f"set volume input volume {state['mic_was'] or 75}")
        else:
            try:
                state["mic_was"] = int(osa("input volume of (get volume settings)") or "75")
            except ValueError:
                pass
            osa("set volume input volume 0")
    elif a == "page":
        names = [pg.get("name", "") for pg in pages]
        if v in names:
            state["page"] = names.index(v)
        else:
            state["page"] += 1
        state["auto"] = None
    elif a == "screen":
        p.show(v)
    elif a == "prompt":
        p.send({"type": "voice", "stream": "", "screen": b.get("screen", "bots/main"), "text": v})
    else:
        print(f"deck: unknown action {a!r}", file=sys.stderr)
    with lock:
        draw()


@p.on("input")
def on_input(ev):
    if ev.get("screen") != "main" or ev.get("kind") != "tap":
        return
    wid = ev.get("widget", "")
    if not wid.startswith("b"):
        return
    try:
        i = int(wid[1:])
    except ValueError:
        return
    buttons = current().get("button", [])
    if i < len(buttons):
        threading.Thread(target=act, args=(buttons[i],), daemon=True).start()


def front_app():
    """(bundle id, name) of the app in front."""
    asn = subprocess.run(["lsappinfo", "front"], capture_output=True, text=True).stdout.strip()
    if not asn:
        return "", ""
    out = subprocess.run(["lsappinfo", "info", asn], capture_output=True, text=True).stdout
    name = re.match(r'\s*"([^"]*)"', out)
    bid = re.search(r'bundleID="([^"]*)"', out)
    return (bid.group(1) if bid else ""), (name.group(1) if name else "")


def follow():
    """While the Deck is showing, switch to the preset for the app in front."""
    bid, name = front_app()
    key = f"{bid}|{name}"
    if key == state["front"]:
        return
    state["front"] = key
    hit = None
    for i, pg in enumerate(presets):
        apps = pg.get("app", [])
        apps = [apps] if isinstance(apps, str) else apps
        if any(a and (a == bid or a.lower() in name.lower()) for a in apps):
            hit = i
            break
    # Perch for Mac and Terminal in front shouldn't flip the deck away
    if hit is None and name in ("Perch", "Terminal", "iTerm2", "Warp", "Ghostty"):
        return
    if hit != state["auto"]:
        state["auto"] = hit
        with lock:
            draw()


def loop():
    if changed():
        configure()
        state["front"] = ""
        with lock:
            draw()
    if presets and p.visible == "main":
        follow()


with lock:
    draw()
p.every(1.5, loop, hidden_seconds=5)
