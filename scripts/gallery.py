#!/usr/bin/env python3
"""Render the screenshots in the README and docs/ with perch-sim, from the demo data in examples/.

    python3 scripts/gallery.py

Every screen in Daylight goes to docs/img/screens/<name>.png, the README's picks in Object to
docs/img/object/; the built-in themes (not the hidden one) to docs/img/themes.png (Now Playing)
and docs/img/themes-screens.png (a few screens each).
The contact sheets need Pillow; the screens themselves need nothing but cargo.
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SHOTS = os.path.join(ROOT, "docs", "img", "screens")
THEME = "daylight"
# example scripts, and the frames of theirs worth keeping (None: all of them)
SCRIPTS = [
    ("examples/showcase.jsonl", None),
    ("examples/notifications.jsonl", None),
    ("examples/radial.jsonl", {"radial.png", "radial-notify.png", "radial-brightness.png"}),
    ("examples/bots.jsonl", None),
    ("examples/screens.jsonl", None),
]
THEMES = ["object", "sleeve", "daylight", "nightfall", "nocturnal", "phosphor", "swiss"]


def sim(script):
    r = subprocess.run(["cargo", "run", "-q", "--release", "-p", "perch-ui", "--bin", "perch-sim", script],
                       cwd=ROOT, capture_output=True, text=True)
    if r.returncode:
        sys.exit(r.stderr[-3000:])


# the README's sections show a few screens in Object, the default look
README_SHOTS = os.path.join(ROOT, "docs", "img", "object")
README_KEEP = {"nowplaying.png", "library.png", "request.png", "bots-idle.png", "inbox.png", "radial.png",
               "work.png", "today.png", "standby-clock.png", "sysmon.png", "deck.png", "homelab.png", "gaming.png"}


def screens(theme=THEME, shots=SHOTS, keep_only=None):
    os.makedirs(shots, exist_ok=True)
    for path, keep in SCRIPTS:
        if keep_only is not None:
            keep = keep_only
        out = []
        themed = False
        for line in open(os.path.join(ROOT, path), encoding="utf-8"):
            line = line.strip()
            if not line or line.startswith("//"):
                continue
            m = json.loads(line)
            if not themed and m.get("type") != "hello":
                out.append({"type": "sim.theme", "name": theme})
                themed = True
            if m.get("type") == "sim.render":
                name = os.path.basename(m["out"])
                if keep is not None and name not in keep:
                    m["out"] = os.path.join(tempfile.gettempdir(), name)
                else:
                    m["out"] = os.path.join(shots, name)
            out.append(m)
        with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False) as f:
            f.write("\n".join(json.dumps(m, ensure_ascii=False) for m in out) + "\n")
        sim(f.name)
        os.unlink(f.name)
        print(f"rendered {path} in {theme}")


def themes():
    os.makedirs(os.path.join(ROOT, "out", "themes"), exist_ok=True)
    sim(os.path.join(ROOT, "examples", "themes.jsonl"))
    try:
        from PIL import Image
    except ImportError:
        print("no Pillow: skipped the theme sheets")
        return

    def sheet(files, cols, out, scale=0.5, gap=8):
        ims = [Image.open(os.path.join(ROOT, f)).convert("RGB") for f in files]
        w, h = int(ims[0].width * scale), int(ims[0].height * scale)
        rows = (len(ims) + cols - 1) // cols
        o = Image.new("RGB", (cols * w + (cols - 1) * gap, rows * h + (rows - 1) * gap), "white")
        for i, im in enumerate(ims):
            o.paste(im.resize((w, h), Image.LANCZOS), ((i % cols) * (w + gap), (i // cols) * (h + gap)))
        o.save(os.path.join(ROOT, out), optimize=True)
        print(f"wrote {out}")

    sheet([f"out/themes/{t}-media.png" for t in THEMES], 4, "docs/img/themes.png")
    sheet([f"out/themes/{t}-{s}.png" for t in THEMES for s in ("sysmon", "bot", "request")], 3,
          "docs/img/themes-screens.png", scale=0.4)


if __name__ == "__main__":
    screens()
    screens("object", README_SHOTS, README_KEEP)
    themes()
