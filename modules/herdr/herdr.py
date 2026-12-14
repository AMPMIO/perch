#!/usr/bin/env python3
"""Herdr agents on the Car Thing.

When an agent in Herdr gets blocked (a permission prompt, a menu, a question), its question
pops up on the device. Tap an option and it's pressed in that agent's terminal; hold Back
(or double-press it) and talk, and what you say is typed into the agent as your answer.
Nothing moves on your monitor. "Open" brings Herdr to the front.

Agents whose name/title matches PERCH_HERDR_DONE (comma-separated, e.g. "front desk") also
pop up when they finish a turn, so an orchestrator can hand you decisions and take spoken
replies without you switching windows.

Uses Herdr's CLI (`herdr-core` / `hc`): ls, get, read, keys, send.
"""
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch  # noqa: E402

HC = os.environ.get("PERCH_HERDR_BIN") or shutil.which("herdr-core") or os.path.expanduser("~/.local/bin/herdr-core")
DONE = [s.strip().lower() for s in os.environ.get("PERCH_HERDR_DONE", "").split(",") if s.strip()]
POLL = float(os.environ.get("PERCH_HERDR_POLL", "1.5"))
OPEN = os.environ.get("PERCH_HERDR_OPEN", "dev.herdr.app")
MENU = re.compile(r"^\s*(?:[❯›>▶●]\s*)?(\d)[.)]\s+(.+?)\s*$")


def hc(*args, timeout=8):
    try:
        r = subprocess.run([HC, *args], capture_output=True, text=True, timeout=timeout)
    except (OSError, subprocess.TimeoutExpired) as e:
        print(f"herdr: {args[0]}: {e}", file=sys.stderr)
        return None
    if r.returncode != 0:
        print(f"herdr: {' '.join(args[:2])}: {r.stderr.strip()[:200]}", file=sys.stderr)
        return None
    return r.stdout


def terminals():
    out = hc("ls", "--json")
    try:
        return {t["address"]: t for t in json.loads(out or "{}").get("terminals", []) if t.get("agent") not in (None, "zsh", "bash", "fish")}
    except ValueError:
        return {}


def state(t):
    s = t.get("status")
    return (s.get("state") if isinstance(s, dict) else s) or ""


def read_question(addr):
    """The agent's screen: (context lines, [(number, label)] menu options)."""
    text = hc("read", addr) or ""
    # strip the box-drawing borders Claude Code and friends put around dialogs
    border = re.compile(r"^[\s│┃|╭╰─]+|[\s│┃|╮╯─]+$")
    lines = [border.sub("", l) for l in text.splitlines()]
    while lines and not lines[-1].strip():
        lines.pop()
    tail = lines[-40:]
    opts, first = [], None
    for i, l in enumerate(tail):
        m = MENU.match(l)
        if m:
            if first is None:
                first = i
            opts.append((m.group(1), re.sub(r"\s*\((?:esc|tab)[^)]*\)\s*$", "", m.group(2)).strip()))
    # a menu is a run of numbered lines near the bottom; keep the text above it as context
    if opts and first is not None and len(tail) - first <= 12:
        context = [l for l in tail[:first] if l.strip()][-14:]
    else:
        opts, context = [], [l for l in tail if l.strip()][-16:]
    return context, opts[:4]


p = Perch("herdr")
open_q = {}  # address -> request id
lock = threading.Lock()


def hook_asking(t):
    """Is Perch's Claude Code hook already asking this agent's question? Claude Code runs the
    hook for its permission dialogs, so a second popup from here would be the same question
    (it showed for a moment after you'd answered the first)."""
    if not str(t.get("agent") or "").startswith("claude"):
        return False
    project = os.path.basename((t.get("cwd") or "").rstrip("/"))
    time.sleep(0.6)  # the hook's popup comes with the dialog; give it a moment to arrive
    for r in p.pending():
        src = r.get("source") or ""
        if src.startswith("Claude Code") and (not project or src.endswith("· " + project)):
            return True
    return False


def ask(addr, t, why):
    if why == "blocked" and hook_asking(t):
        return
    info = json.loads(hc("get", addr, "--json") or "{}")
    status = info.get("status") if isinstance(info.get("status"), dict) else {}
    name = info.get("title") or info.get("name") or (info.get("labels") or {}).get("where") or addr
    context, menu = read_question(addr)
    title = (status.get("msg") or ("needs your answer" if why == "blocked" else "finished a turn")).strip()
    title = title[0].upper() + title[1:] if title else title
    options = [label for _, label in menu] if menu else (["Got it"] if why == "done" else ["Continue"])
    rid = f"herdr-{addr.replace('/', '-')}-{int(time.time())}"
    with lock:
        open_q[addr] = rid
    d = p.ask(title, "\n".join(context), options, f"Herdr · {name}", timeout=3600, open=OPEN, full=True, id=rid)
    with lock:
        if open_q.get(addr) != rid:
            return  # superseded or the agent moved on by itself
        open_q.pop(addr, None)
    if not d:
        return
    if d["via"] == "voice" and d["text"].strip():
        if menu:
            hc("keys", addr, "esc")  # leave the menu, then say it
            time.sleep(0.4)
        hc("send", addr, d["text"].strip(), "--force")
        p.notify(f"Sent to {name}", d["text"][:120], tone="ok", ttl=3, keep=False)
    elif d["via"] in ("knob", "touch") and menu:
        num = menu[min(d["index"], len(menu) - 1)][0]
        hc("keys", addr, num)
    elif d["via"] in ("knob", "touch") and why == "blocked":
        hc("keys", addr, "enter")


def watch():
    last = {}
    while not p.closed:
        now = terminals()
        for addr, t in now.items():
            st, before = state(t), state(last.get(addr, {}))
            if st == before:
                continue
            with lock:
                waiting = open_q.get(addr)
            if waiting and st != "blocked":
                # answered at the computer (or it moved on): take the popup away
                with lock:
                    open_q.pop(addr, None)
                p.cancel(waiting)
            label = " ".join(str(t.get(k) or "") for k in ("name", "title", "where")).lower()
            if st == "blocked" or (st == "done" and before == "working" and any(s in label for s in DONE)):
                threading.Thread(target=ask, args=(addr, t, st), daemon=True).start()
        last = now
        p._closed.wait(POLL)


if not os.path.exists(HC):
    print(f"herdr: {HC} not found; install Herdr or set PERCH_HERDR_BIN", file=sys.stderr)
    p.notify("Herdr module", "herdr-core wasn't found on this Mac", tone="warn")
    p.run_forever()
else:
    watch()
