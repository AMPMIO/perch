#!/usr/bin/env python3
"""Rebuild the theme fonts from Google Fonts sources (all SIL Open Font License).

    python3 scripts/fonts.py <dir with the downloaded .ttf files>

Needs fontTools (and brotli for woff2). Writes:
  crates/perch-ui/fonts/*.ttf      static weights for the device renderer, Latin only
  apps/perch-app/ui/fonts/*.woff2  the same families for Perch for Mac (variable where possible)
The Japanese face is cut down to the characters in crates/perch-ui/fonts/jp-chars.txt.
"""
import os
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEV = os.path.join(ROOT, "crates/perch-ui/fonts")
APP = os.path.join(ROOT, "apps/perch-app/ui/fonts")

LATIN = (
    "U+0020-007E,U+00A0-017F,U+0192,U+02C6,U+02DA,U+02DC,U+2010-2027,U+2030-203A,U+2044,"
    "U+20AC,U+2122,U+2190-2199,U+2212,U+2215,U+221E,U+2248,U+2260,U+2264,U+2265,U+25A0-25FF"
)

# (source file, {axis: value}, device file name or None, app file name or None)
STATIC = [
    ("Manrope[wght].ttf", {"wght": 500}, "Manrope-Medium.ttf", None),
    ("Manrope[wght].ttf", {"wght": 600}, "Manrope-SemiBold.ttf", None),
    ("Manrope[wght].ttf", {"wght": 700}, "Manrope-Bold.ttf", None),
    ("Manrope[wght].ttf", {"wght": 800}, "Manrope-ExtraBold.ttf", None),
    ("Archivo[wdth,wght].ttf", {"wdth": 100, "wght": 500}, "Archivo-Medium.ttf", None),
    ("Archivo[wdth,wght].ttf", {"wdth": 100, "wght": 600}, "Archivo-SemiBold.ttf", None),
    ("Archivo[wdth,wght].ttf", {"wdth": 100, "wght": 700}, "Archivo-Bold.ttf", None),
    ("ArchivoNarrow[wght].ttf", {"wght": 700}, "ArchivoNarrow-Bold.ttf", None),
    ("Figtree[wght].ttf", {"wght": 500}, "Figtree-Medium.ttf", None),
    ("Figtree[wght].ttf", {"wght": 600}, "Figtree-SemiBold.ttf", None),
    ("Figtree[wght].ttf", {"wght": 700}, "Figtree-Bold.ttf", None),
    ("Figtree[wght].ttf", {"wght": 800}, "Figtree-ExtraBold.ttf", None),
    ("InterTight[wght].ttf", {"wght": 500}, "InterTight-Medium.ttf", None),
    ("InterTight[wght].ttf", {"wght": 700}, "InterTight-Bold.ttf", None),
    ("Oswald[wght].ttf", {"wght": 500}, "Oswald-Medium.ttf", None),
    ("Oswald[wght].ttf", {"wght": 600}, "Oswald-SemiBold.ttf", None),
    ("Oswald[wght].ttf", {"wght": 700}, "Oswald-Bold.ttf", None),
]
PLAIN = [("VT323-Regular.ttf", "VT323-Regular.ttf")]
APP_VARIABLE = [
    ("Manrope[wght].ttf", "Manrope.woff2"),
    ("Archivo[wdth,wght].ttf", "Archivo.woff2"),
    ("ArchivoNarrow[wght].ttf", "ArchivoNarrow.woff2"),
    ("Figtree[wght].ttf", "Figtree.woff2"),
    ("InterTight[wght].ttf", "InterTight.woff2"),
    ("Oswald[wght].ttf", "Oswald.woff2"),
    ("JetBrainsMono[wght].ttf", "JetBrainsMono.woff2"),
    ("VT323-Regular.ttf", "VT323.woff2"),
    ("IBMPlexMono-Medium.ttf", "IBMPlexMono-Medium.woff2"),
    ("IBMPlexMono-SemiBold.ttf", "IBMPlexMono-SemiBold.woff2"),
]
JP = "ShipporiMinchoB1-ExtraBold.ttf"


def cut(font, out, unicodes=None, text=None, flavor=None):
    opts = subset.Options()
    opts.layout_features = ["kern", "liga", "tnum", "pnum", "palt"]
    opts.name_IDs = ["*"]
    opts.notdef_outline = True
    opts.flavor = flavor
    s = subset.Subsetter(opts)
    s.populate(unicodes=subset.parse_unicodes(unicodes) if unicodes else [], text=text or "")
    s.subset(font)
    font.flavor = flavor
    font.save(out)
    print(f"{os.path.getsize(out) // 1024:>6} KB  {os.path.relpath(out, ROOT)}")


def main(src):
    os.makedirs(DEV, exist_ok=True)
    os.makedirs(APP, exist_ok=True)
    for name, axes, dev, _ in STATIC:
        f = instancer.instantiateVariableFont(TTFont(os.path.join(src, name)), axes)
        cut(f, os.path.join(DEV, dev), LATIN)
    for name, dev in PLAIN:
        cut(TTFont(os.path.join(src, name)), os.path.join(DEV, dev), LATIN)
    for name, app in APP_VARIABLE:
        cut(TTFont(os.path.join(src, name)), os.path.join(APP, app), LATIN, flavor="woff2")
    chars = open(os.path.join(DEV, "jp-chars.txt"), encoding="utf-8").read()
    chars = "".join(sorted(set(c for c in chars if not c.isspace())))
    cut(TTFont(os.path.join(src, JP)), os.path.join(DEV, "ShipporiMinchoB1-JP.ttf"), "U+0020-007E", chars)
    cut(TTFont(os.path.join(src, JP)), os.path.join(APP, "ShipporiMinchoB1-JP.woff2"), "U+0020-007E", chars, flavor="woff2")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
