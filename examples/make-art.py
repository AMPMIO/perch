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
