#!/usr/bin/env python3
"""Tiiny Pocket on Perch: NPU / SoC / RAM / disk, loaded models, and a knob-driven model picker.

Wraps the `tiiny` CLI (it must already be logged in to your Pocket), so it works over whatever
link the CLI uses (USB or LAN).

  press      enter the model picker (knob scrolls, press again to load/unload, back to leave)
  confirm    every load/unload is confirmed on the device first

hub.toml:
    [[module]]
    name = "tiiny"
    command = ["python3", "modules/tiiny/tiiny.py"]
"""
import os
import pty
import re
import select
import shutil
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "sdk", "python"))
from perch_sdk import Perch, w  # noqa: E402

TIINY = os.environ.get("TIINY_BIN") or shutil.which("tiiny") or os.path.expanduser("~/.local/bin/tiiny")
BAR = re.compile(r"^(NPU-COMPUTE|SOC|RAM|DISK)\s+\[.*?\]\s+([\d.]+)%(?:\s+([\d.]+)\s*/\s*([\d.]+)\s*(\w+))?", re.M)
SHORT = {"Image-Text-to-Text": "VLM", "Text-to-Text": "LLM", "Text-to-Image": "IMG", "Text-to-Video": "VID",
         "ASR": "ASR", "TTS": "TTS", "Text Embedding": "EMB", "Reranker": "RRK"}


def cli(*args, timeout=30):
    try:
        r = subprocess.run([TIINY, *args], capture_output=True, text=True, timeout=timeout)
    except (OSError, subprocess.TimeoutExpired) as e:
        return None, str(e)
    if r.returncode != 0:
        lines = (r.stderr or r.stdout).strip().splitlines()
        return None, lines[-1] if lines else "failed"
    return r.stdout, None


ANSI = re.compile(r"\x1b(\[[0-9;?]*[A-Za-z]|\][^\x07\x1b]*(\x07|\x1b\\))")


def cli_tty(*args, timeout=900):
    """load/unload refuse to run without a terminal (progress UI), so give them a pty."""
    pid, fd = pty.fork()
    if pid == 0:
        try:
            os.execv(TIINY, [TIINY, *args])
        finally:
            os._exit(127)
    out, deadline = b"", time.time() + timeout
    while time.time() < deadline:
        ready, _, _ = select.select([fd], [], [], 1.0)
        if ready:
            try:
                chunk = os.read(fd, 4096)
            except OSError:
                break
            if not chunk:
                break
            out += chunk
    else:
        os.kill(pid, 9)
    _, status = os.waitpid(pid, 0)
    os.close(fd)
    lines = [ANSI.sub("", l).strip() for l in out.decode(errors="replace").replace("\r", "\n").splitlines()]
    lines = [l for l in lines if l]
    if os.waitstatus_to_exitcode(status) != 0:
        return None, lines[-1] if lines else "failed"
    return "\n".join(lines), None


def table(out):
    rows = [[c.strip() for c in line.strip().strip("|").split("|")] for line in (out or "").splitlines()
            if line.strip().startswith("|")]
    return [dict(zip(rows[0], r)) for r in rows[1:]] if rows else []


def status():
    out, _ = cli("status")
    if out is None:
        return None
    s = {m.group(1): (float(m.group(2)), m.group(3), m.group(4), m.group(5)) for m in BAR.finditer(out)}
    v = re.search(r"Service version:\s*(\S+)", out)
    s["version"] = v.group(1) if v else ""
    return s


p = Perch("tiiny")
lock = threading.Lock()
st = {"pick": False, "sel": 0, "models": [], "loaded": [], "hist": [], "busy": "", "stats": None}


def models_widget():
    models, loaded_ids = st["models"], {m.get("Model ID") for m in st["loaded"]}
    if st["busy"]:
        label = st["busy"]
    elif st["pick"]:
        label = "Turn to choose · press to load"
    else:
        label = f"Models ({len(models)}) · press to manage"
    if not models:
        return w.list("models", label, [("No downloaded models", "")], span=[2, 1])
    n, sel = len(models), st["sel"] % max(1, len(models))
    start = max(0, min(sel - 2, n - 5)) if st["pick"] else 0
    items = []
    for i, m in enumerate(models[start:start + 5], start):
        is_loaded = m.get("Model ID") in loaded_ids
        mark = "▸ " if st["pick"] and i == sel else ""
        tone = "accent" if st["pick"] and i == sel else ("ok" if is_loaded else "")
        kind = SHORT.get(m.get("Type", ""), m.get("Type", "")[:4])
        items.append({"label": f"{mark}{m.get('Name', '?')}",
                      "value": "loaded" if is_loaded else f"{kind} {m.get('NPU Usage', '')}", "tone": tone})
    return w.list("models", label, items, span=[2, 1])


def stat_widgets():
    s = st["stats"] or {}
    npu, soc, ram, disk = (s.get(k) for k in ("NPU-COMPUTE", "SOC", "RAM", "DISK"))
    out = [
        w.gauge("npu", "NPU", (npu[0] if npu else 0) / 100, f"{npu[0]:.0f}%" if npu else "–",
                sub=f"service {s.get('version', '')}".strip()),
        w.gauge("soc", "SoC", (soc[0] if soc else 0) / 100, f"{soc[0]:.0f}%" if soc else "–", sub="12-core ARM"),
        w.gauge("ram", "Memory", (ram[0] if ram else 0) / 100, ram[1] if ram and ram[1] else "–",
                sub=f"of {ram[2]} {ram[3]}" if ram and ram[2] else ""),
        w.spark("hist", "NPU load", st["hist"] or [0, 0], f"{npu[0]:.0f}%" if npu else "", max=100),
    ]
    loaded = [(m.get("Name", "?"), m.get("NPU Usage", ""), "ok") for m in st["loaded"]] or [("Nothing loaded", "", "dim")]
    out.append(w.list("loaded", "Loaded", loaded))
    out.append(models_widget())
    out.append(w.bar("disk", "Disk", (disk[0] if disk else 0) / 100, f"{disk[1]} {disk[3]}" if disk and disk[1] else "–",
                     sub=f"of {disk[2]} {disk[3]} used" if disk and disk[2] else ""))
    return out


def publish(full=False):
    with lock:
        if full:
            p.screen("pocket", stat_widgets(), title="Tiiny Pocket", cols=4, rows=2,
                     knob="capture" if st["pick"] else None)
        else:
            p.patch("pocket", *stat_widgets())


def refresh(models_too=False):
    s = status()
    loaded_out, _ = cli("ls", "-l")
    with lock:
        if s is not None:
            st["stats"] = s
            st["hist"] = (st["hist"] + [s.get("NPU-COMPUTE", (0,))[0]])[-40:]
        st["loaded"] = table(loaded_out)
    if models_too or not st["models"]:
        out, _ = cli("ls", "-d")
        with lock:
            st["models"] = table(out)


def set_pick(on):
    st["pick"] = on
    publish(full=True)


def confirm_and_run():
    m = st["models"][st["sel"] % len(st["models"])]
    name, mid = m.get("Name", "?"), m.get("Model ID", "")
    loaded = mid in {x.get("Model ID") for x in st["loaded"]}
    verb = "Unload" if loaded else "Load"
    detail = f"{mid}\n{m.get('Type', '')} · NPU {m.get('NPU Usage', '?')}"
    choice = p.ask(f"{verb} {name}?", detail, [verb, "Cancel"], source="Tiiny Pocket", timeout=60)
    set_pick(False)
    if choice != verb:
        return
    st["busy"] = f"{'Unloading' if loaded else 'Loading'} {name}…"
    publish()
    p.notify(st["busy"], "Tiiny Pocket", tone="accent", keep=False)
    _, err = cli_tty("unload" if loaded else "load", mid, "-y")
    st["busy"] = ""
    refresh()
    publish()
    if err:
        p.notify(f"{verb} failed", f"{name}: {err}", tone="err", ttl=8)
    else:
        p.notify(f"{name} {'unloaded' if loaded else 'loaded'}", "Tiiny Pocket", tone="ok", keep=False)


@p.on("input")
def on_input(ev):
    kind = ev["kind"]
    if st["busy"]:
        return
    if not st["pick"] and (kind == "press" or (kind == "tap" and ev.get("widget") == "models")):
        if st["models"]:
            st["sel"] = 0
            set_pick(True)
    elif st["pick"] and kind == "knob":
        st["sel"] = (st["sel"] + ev.get("value", 0)) % max(1, len(st["models"]))
        publish()
    elif st["pick"] and kind == "press":
        threading.Thread(target=confirm_and_run, daemon=True).start()
    elif st["pick"] and kind in ("back", "preset"):
        set_pick(False)


if not os.path.exists(TIINY):
    print(f"tiiny CLI not found ({TIINY}); set TIINY_BIN", file=sys.stderr)
refresh(models_too=True)
publish(full=True)
tick = 0
while not p.closed:
    p._closed.wait(3.0 if p.is_visible("pocket") else 15.0)
    tick += 1
    if not st["busy"]:
        refresh(models_too=tick % 10 == 0)
        publish()
