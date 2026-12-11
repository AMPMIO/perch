#!/usr/bin/env python3
"""The smallest useful Perch module: one screen, reacts to the knob press and taps.

Run it by hand (connects to perch-hub on 127.0.0.1:7780):
    python3 modules/examples/hello.py
or let the hub supervise it (hub.toml):
    [[module]]
    name = "hello"
    command = ["python3", "modules/examples/hello.py"]
"""
import os
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch, w  # noqa: E402

p = Perch("hello")
count = 0
p.screen("main", [
    w.stat("count", "Knob presses", "0", sub="press the knob on this screen"),
    w.text("about", "About", "Any process that prints JSON lines is a Perch module. This one is ~30 lines of Python."),
    w.clock("clock", "Local time"),
], title="Hello, Perch", cols=3, rows=1)


@p.on("input")
def on_input(ev):
    global count
    if ev["kind"] == "press":
        count += 1
        p.patch("main", {"id": "count", "text": str(count), "tone": "accent" if count % 2 else ""})
    elif ev["kind"] == "tap":
        p.notify(f"Tapped {ev.get('widget')}", "hello.py got your touch", keep=False)


p.run_forever()
