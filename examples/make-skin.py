#!/usr/bin/env python3
"""Build examples/perch-demo.wsz: an original skin in the classic 2.x layout, so the skin
renderer can be tried without anyone else's artwork. Needs Pillow.

    python3 examples/make-skin.py
"""
import io
import os
import zipfile

from PIL import Image, ImageDraw

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "perch-demo.wsz")
BG, FACE, HI, LO = (22, 26, 38), (52, 60, 84), (120, 132, 170), (8, 10, 16)
LCD, ON, DIM, AMBER = (2, 6, 4), (255, 168, 56), (70, 46, 16), (255, 214, 120)

# 3x5 pixel font in 5x6 cells, classic text.bmp order
FONT = {
    "A": "010101111101101", "B": "110101110101110", "C": "011100100100011", "D": "110101101101110",
    "E": "111100110100111", "F": "111100110100100", "G": "011100101101011", "H": "101101111101101",
    "I": "111010010010111", "J": "001001001101010", "K": "101101110101101", "L": "100100100100111",
    "M": "101111111101101", "N": "110101101101101", "O": "010101101101010", "P": "110101110100100",
    "Q": "010101101110011", "R": "110101110101101", "S": "011100010001110", "T": "111010010010010",
    "U": "101101101101111", "V": "101101101101010", "W": "101101111111101", "X": "101101010101101",
    "Y": "101101010010010", "Z": "111001010100111", '"': "101101000000000", "@": "010101111100011",
    "0": "111101101101111", "1": "010110010010111", "2": "110001010100111", "3": "110001010001110",
    "4": "101101111001001", "5": "111100110001110", "6": "011100111101111", "7": "111001010010010",
    "8": "111101111101111", "9": "111101111001110", "…": "000000000000101", ".": "000000000000010",
    ":": "000010000010000", "(": "010100100100010", ")": "010001001001010", "-": "000000111000000",
    "'": "010010000000000", "!": "010010010000010", "_": "000000000000111", "+": "000010111010000",
    "\\": "100100010001001", "/": "001001010100100", "[": "110100100100110", "]": "011001001001011",
    "^": "010101000000000", "&": "010101010101011", "%": "101001010100101", ",": "000000000010100",
    "=": "000111000111000", "$": "011110010011110", "#": "101111101111101", "?": "110001010000010",
    "*": "000101010101000",
}
ROWS = ['ABCDEFGHIJKLMNOPQRSTUVWXYZ"@', "0123456789….:()-'!_+\\/[]^&%,=$#", "ÅÖÄ?*"]


def bevel(d, x, y, w, h, face, raised=True):
    a, b = (HI, LO) if raised else (LO, HI)
    d.rectangle([x, y, x + w - 1, y + h - 1], fill=face)
    d.line([x, y, x + w - 1, y], fill=a)
    d.line([x, y, x, y + h - 1], fill=a)
    d.line([x, y + h - 1, x + w - 1, y + h - 1], fill=b)
    d.line([x + w - 1, y, x + w - 1, y + h - 1], fill=b)


def glyph(d, ch, x, y, col):
    bits = FONT.get(ch.upper())
    if not bits:
        return
    for i, b in enumerate(bits):
        if b == "1":
            d.point((x + 1 + i % 3, y + i // 3), fill=col)


def text(d, s, x, y, col):
    for k, ch in enumerate(s):
        glyph(d, ch, x + k * 5, y, col)


def bmp(img):
    out = io.BytesIO()
    img.convert("RGB").save(out, "BMP")
    return out.getvalue()


def main_bmp():
    im = Image.new("RGB", (275, 116), BG)
    d = ImageDraw.Draw(im)
    bevel(d, 0, 0, 275, 116, BG)
    bevel(d, 9, 22, 95, 45, LCD, False)      # time + visualiser
    bevel(d, 108, 23, 159, 14, LCD, False)   # title
    bevel(d, 108, 40, 100, 12, LCD, False)   # kbps / khz
    text(d, "KBPS", 128, 43, DIM)
    text(d, "KHZ", 168, 43, DIM)
    bevel(d, 14, 70, 252, 14, LO, False)
    bevel(d, 105, 55, 72, 17, LO, False)
    bevel(d, 175, 55, 40, 17, LO, False)
    text(d, "PERCH", 225, 106, DIM)
    return im


def titlebar():
    im = Image.new("RGB", (344, 87), BG)
    d = ImageDraw.Draw(im)
    for k in range(4, 11, 2):
        d.line([31, k, 296, k], fill=FACE)
    d.rectangle([118, 2, 184, 12], fill=BG)
    text(d, "PERCH DEMO", 126, 4, ON)
    return im


def cbuttons():
    im = Image.new("RGB", (136, 36), BG)
    d = ImageDraw.Draw(im)
    for row, raised in ((0, True), (18, False)):
        for i, w in enumerate([23, 23, 23, 23, 22]):
            x = i * 23
            bevel(d, x, row, w, 18, FACE if raised else LO, raised)
            cx, cy = x + 11, row + 9
            ink = ON if not raised else (230, 232, 240)
            if i == 0:
                d.rectangle([cx - 5, cy - 4, cx - 4, cy + 4], fill=ink)
                d.polygon([(cx + 4, cy - 4), (cx + 4, cy + 4), (cx - 3, cy)], fill=ink)
            elif i == 1:
                d.polygon([(cx - 3, cy - 5), (cx - 3, cy + 5), (cx + 4, cy)], fill=ink)
            elif i == 2:
                d.rectangle([cx - 4, cy - 4, cx - 2, cy + 4], fill=ink)
                d.rectangle([cx + 1, cy - 4, cx + 3, cy + 4], fill=ink)
            elif i == 3:
                d.rectangle([cx - 4, cy - 4, cx + 4, cy + 4], fill=ink)
            else:
                d.polygon([(cx - 4, cy - 4), (cx - 4, cy + 4), (cx + 3, cy)], fill=ink)
                d.rectangle([cx + 4, cy - 4, cx + 5, cy + 4], fill=ink)
        bevel(d, 114, row, 22, 16, FACE if raised else LO, raised)
        d.polygon([(118, row + 10), (131, row + 10), (124, row + 4)], fill=(230, 232, 240))
    return im


SEG = {"0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc", "5": "afgcd",
       "6": "afgedc", "7": "abc", "8": "abcdefg", "9": "abcdfg", " ": "", "-": "g"}


def numbers():
    im = Image.new("RGB", (108, 13), LCD)
    d = ImageDraw.Draw(im)
    for i, ch in enumerate("0123456789 -"):
        x = i * 9
        segs = {"a": [x + 2, 0, x + 6, 1], "b": [x + 7, 1, x + 8, 5], "c": [x + 7, 7, x + 8, 11],
                "d": [x + 2, 11, x + 6, 12], "e": [x, 7, x + 1, 11], "f": [x, 1, x + 1, 5], "g": [x + 2, 6, x + 6, 6]}
        for name, box in segs.items():
            d.rectangle(box, fill=ON if name in SEG[ch] else DIM if ch != " " else LCD)
    return im


def text_bmp():
    im = Image.new("RGB", (155, 18), LCD)
    d = ImageDraw.Draw(im)
    for r, row in enumerate(ROWS):
        for c, ch in enumerate(row):
            glyph(d, ch, c * 5, r * 6, ON)
    return im


def posbar():
    im = Image.new("RGB", (307, 10), BG)
    d = ImageDraw.Draw(im)
    bevel(d, 0, 0, 248, 10, LO, False)
    bevel(d, 248, 0, 29, 10, FACE)
    bevel(d, 278, 0, 29, 10, ON)
    return im


def volume():
    im = Image.new("RGB", (68, 433), BG)
    d = ImageDraw.Draw(im)
    for i in range(28):
        y = i * 15
        bevel(d, 0, y, 68, 13, LO, False)
        w = int(64 * i / 27)
        if w:
            t = i / 27
            col = tuple(int(a + (b - a) * t) for a, b in zip((60, 200, 120), ON))
            d.rectangle([2, y + 3, 2 + w, y + 9], fill=col)
    bevel(d, 15, 422, 14, 11, FACE)
    bevel(d, 0, 422, 14, 11, ON)
    return im


def playpaus():
    im = Image.new("RGB", (42, 9), LCD)
    d = ImageDraw.Draw(im)
    d.polygon([(2, 1), (2, 7), (7, 4)], fill=ON)
    d.rectangle([11, 1, 12, 7], fill=ON)
    d.rectangle([15, 1, 16, 7], fill=ON)
    d.rectangle([20, 2, 25, 7], fill=ON)
    return im


def monoster():
    im = Image.new("RGB", (58, 24), LCD)
    d = ImageDraw.Draw(im)
    text(d, "STEREO", 0, 3, ON)
    text(d, "STEREO", 0, 15, DIM)
    text(d, "MONO", 31, 3, ON)
    text(d, "MONO", 31, 15, DIM)
    return im


def shufrep():
    im = Image.new("RGB", (92, 85), BG)
    d = ImageDraw.Draw(im)
    for y, lit in ((0, False), (15, False), (30, True), (45, True)):
        bevel(d, 0, y, 28, 15, FACE if not lit else LO, not lit)
        text(d, "REP", 6, y + 5, ON if lit else (230, 232, 240))
        bevel(d, 28, y, 47, 15, FACE if not lit else LO, not lit)
        text(d, "SHUFFLE", 34, y + 5, ON if lit else (230, 232, 240))
    return im


def viscolor():
    cols = [(2, 6, 4), (40, 30, 20)]
    for i in range(16):
        t = i / 15
        cols.append(tuple(int(a + (b - a) * t) for a, b in zip((255, 90, 60), (255, 200, 80))))
    cols += [(255, 240, 220)] * 6
    return "\n".join("%d,%d,%d" % c for c in cols) + "\n"


with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED) as z:
    for name, fn in [("main", main_bmp), ("titlebar", titlebar), ("cbuttons", cbuttons), ("numbers", numbers),
                     ("text", text_bmp), ("posbar", posbar), ("volume", volume), ("playpaus", playpaus),
                     ("monoster", monoster), ("shufrep", shufrep)]:
        z.writestr(name.upper() + ".BMP", bmp(fn()))
    z.writestr("VISCOLOR.TXT", viscolor())
print("wrote", OUT, os.path.getsize(OUT), "bytes")
