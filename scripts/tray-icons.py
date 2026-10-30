#!/usr/bin/env python3
"""Draws the menu bar icons into src-tauri/icons/tray/: idle, recording, paused.

    python3 scripts/tray-icons.py

36x36 pixels, for an 18-point menu bar slot on a 2x display. Idle and paused are black on
transparent and used as macOS template images, so the system tints them for light and dark menu
bars; recording is red, like the system's own screen-recording indicator. No dependencies: shapes
are sampled 8x8 per pixel and written as PNG with zlib.
"""

import math
import struct
import zlib
from pathlib import Path

SIZE = 36
SS = 8  # samples per pixel along each axis


def ring(cx, cy, r_out, r_in):
    return lambda x, y: r_in <= math.hypot(x - cx, y - cy) <= r_out


def disc(cx, cy, r):
    return lambda x, y: math.hypot(x - cx, y - cy) <= r


def rect(x0, y0, x1, y1):
    return lambda x, y: x0 <= x <= x1 and y0 <= y <= y1


def draw(shapes):
    """shapes: [(inside(x, y), (r, g, b))], painted in order. Returns RGBA rows."""
    rows = []
    for py in range(SIZE):
        row = bytearray()
        for px in range(SIZE):
            acc = [0.0, 0.0, 0.0, 0.0]
            for sy in range(SS):
                for sx in range(SS):
                    x, y = px + (sx + 0.5) / SS, py + (sy + 0.5) / SS
                    colour = None
                    for inside, c in shapes:
                        if inside(x, y):
                            colour = c
                    if colour:
                        acc[0] += colour[0]
                        acc[1] += colour[1]
                        acc[2] += colour[2]
                        acc[3] += 1
            n = SS * SS
            a = acc[3] / n
            if acc[3]:
                row += bytes([round(acc[0] / acc[3]), round(acc[1] / acc[3]), round(acc[2] / acc[3]), round(a * 255)])
            else:
                row += bytes([0, 0, 0, 0])
        rows.append(bytes(row))
    return rows


def png(rows):
    raw = b"".join(b"\x00" + r for r in rows)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


BLACK, RED, WHITE = (0, 0, 0), (235, 60, 50), (255, 255, 255)
c = SIZE / 2
icons = {
    # A ring with a dot: "ready to record".
    "idle": [(ring(c, c, 15, 12.2), BLACK), (disc(c, c, 6), BLACK)],
    # A filled red dot with a light ring, readable on light and dark menu bars.
    "recording": [(disc(c, c, 15), RED), (ring(c, c, 15, 13.6), (200, 40, 32)), (disc(c, c, 5), WHITE)],
    # The ring with pause bars.
    "paused": [(ring(c, c, 15, 12.2), BLACK), (rect(c - 6, c - 6.5, c - 2, c + 6.5), BLACK), (rect(c + 2, c - 6.5, c + 6, c + 6.5), BLACK)],
}
out = Path(__file__).resolve().parent.parent / "src-tauri" / "icons" / "tray"
out.mkdir(parents=True, exist_ok=True)
for name, shapes in icons.items():
    (out / f"{name}.png").write_bytes(png(draw(shapes)))
    print("wrote", out / f"{name}.png")
