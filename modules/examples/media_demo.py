#!/usr/bin/env python3
"""Fake media player: drives the `nowplaying` widget with placeholder art so you can see the
animations (glow, equaliser, marquee, self-advancing progress, volume ring) without a real
player. Knob = volume, press = play/pause, tap the transport icons.

    python3 examples/make-art.py && python3 modules/examples/media_demo.py
"""
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "sdk", "python"))
from perch_sdk import Perch, w  # noqa: E402

TRACKS = [
    ("Midnight Rail (Extended Mix)", "The Night Drivers", "Afterglow Transit", 247),
    ("Paper Satellites", "Lumen Choir", "Low Orbit", 198),
    ("Velvet Static", "Harbor Lights", "Signals", 221),
]

p = Perch("media")
state = {"i": 0, "pos": 12.0, "playing": True, "vol": 0.42, "at": time.time()}
art = os.path.join(HERE, "..", "..", "examples", "art.png")
if os.path.exists(art):
    p.image("art", path=art)


def position():
    return state["pos"] + (time.time() - state["at"] if state["playing"] else 0.0)


def render(full=False):
    t = TRACKS[state["i"]]
    np = w.nowplaying("np", title=t[0], artist=t[1], album=t[2], source="Demo · Desk", image="art",
                      position=round(position(), 1), duration=t[3], playing=state["playing"], level=state["vol"])
    if full:
        p.screen("now", [np], title="Now Playing", cols=1, rows=1, knob="capture")
    else:
        p.patch("now", np)


@p.on("input")
def on_input(ev):
    kind, widget = ev["kind"], ev.get("widget", "")
    if kind == "knob":
        state["vol"] = min(1.0, max(0.0, state["vol"] + 0.04 * ev.get("value", 0)))
    elif kind == "press" or widget.endswith("#toggle"):
        state["pos"], state["at"] = position(), time.time()
        state["playing"] = not state["playing"]
    elif widget.endswith("#next") or widget.endswith("#prev"):
        step = 1 if widget.endswith("#next") else -1
        state.update(i=(state["i"] + step) % len(TRACKS), pos=0.0, at=time.time(), playing=True)
    render()


render(full=True)
p.show("now")
while not p.closed:
    if position() >= TRACKS[state["i"]][3]:
        state.update(i=(state["i"] + 1) % len(TRACKS), pos=0.0, at=time.time())
    render()
    time.sleep(5)
