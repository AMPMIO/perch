#!/usr/bin/env python3
"""Generate placeholder album art (stdlib only) for demos: examples/art.png"""
import math, os, struct, zlib

W = H = 320


def png(path, w, h, px):
    raw = b"".join(b"\x00" + bytes(px[y * w * 3:(y + 1) * w * 3]) for y in range(h))
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


px = []
for y in range(H):
    for x in range(W):
        u, v = x / W, y / H
        d = math.hypot(u - 0.62, v - 0.38)
        ring = 0.5 + 0.5 * math.sin(d * 38.0)
        r = 255 * min(1, 0.95 - 0.5 * v + 0.25 * ring)
        g = 255 * max(0, 0.25 + 0.35 * u * ring)
        b = 255 * min(1, 0.45 + 0.5 * v * (1 - ring))
        if d < 0.16:
            r, g, b = 255, 214, 120
        px += [int(max(0, min(255, c))) for c in (r, g, b)]

out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "art.png")
png(out, W, H, px)
print(out)

# a landscape "photo" for the standby photo frame: a dusk sky, a low sun, three ranges of hills
PW, PH = 640, 400
sky_top, sky_low = (38, 42, 88), (238, 128, 96)
hills = [(0.60, 0.05, 0.3, (68, 96, 112)), (0.70, 0.045, 2.1, (44, 66, 92)), (0.82, 0.035, 4.0, (30, 40, 70))]
photo = []
for y in range(PH):
    for x in range(PW):
        u, v = x / PW, y / PH
        t = min(1.0, v / 0.75)
        c = [sky_top[i] + (sky_low[i] - sky_top[i]) * t for i in range(3)]
        if math.hypot(u - 0.42, (v - 0.5) * PH / PW) < 0.13:
            c = [255, 196, 108]
        for base, amp, phase, col in hills:
            if v > base + amp * (0.6 * math.sin(u * 6 + phase) + 0.25 * math.sin(u * 13 + phase * 2)):
                c = list(col)
        photo += [int(max(0, min(255, k))) for k in c]
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "photo.png")
png(out, PW, PH, photo)
print(out)
