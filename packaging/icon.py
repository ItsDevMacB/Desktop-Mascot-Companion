#!/usr/bin/env python3
"""Makes the icon of the packages out of the pet's own scripts: LUAU=/path/to/luau packaging/icon.py"""
import os
import pathlib
import re
import shutil
import struct
import subprocess
import tempfile
import zlib

HERE = pathlib.Path(__file__).resolve().parent
LIB = HERE.parent / "desk-buddy" / "lib"
NAME = "io.github.itsdevmacb.DeskBuddy"
PIXELS = 256
# Around the drawing, in units of the drawing, so that it does not touch the edges.
MARGIN = 2
# The pet standing still, one unit for each of its own pixels.
DRAW = """
local Acts = require("./lib/acts")
local Art = require("./lib/art")
local Pen = require("./lib/pen")
local pen = Pen.new(1, Art.INKS)
Acts.stand.draw(pen, 20, { look = { 0, 0 }, sparks = {}, heat = 0, taps = 0, tapAge = 0, wears = { hat = "none", glasses = "none" } })
for _, r in pen.rects do print(r.x, r.y, r.w, r.h, r.fill, r.fade) end
"""


def drawn():
    """The solid rectangles of the pet: (x, y, width, height, colour). The shadow under it is left out."""
    with tempfile.TemporaryDirectory() as work:
        folder = pathlib.Path(work)
        (folder / "lib").mkdir()
        for script in LIB.glob("*.luau"):
            text = re.sub(r'require\("(\.[^"]*)\.luau"\)', r'require("\1")', script.read_text("utf-8"))
            (folder / "lib" / script.name).write_text(text, "utf-8")
        (folder / "draw.luau").write_text(DRAW, "utf-8")
        luau = os.environ.get("LUAU") or shutil.which("luau") or "luau"
        said = subprocess.run([luau, "draw.luau"], cwd=folder, capture_output=True, text=True, check=True)
    rects = (line.split() for line in said.stdout.splitlines())
    return [
        (*(round(float(it)) for it in (x, y, w, h)), fill.lower())
        for x, y, w, h, fill, fade in rects
        if float(fade) >= 1
    ]


def square(rects):
    """The same rectangles moved into a square that starts at 0, and the side of it."""
    left, top = min(r[0] for r in rects), min(r[1] for r in rects)
    wide = max(r[0] + r[2] for r in rects) - left
    high = max(r[1] + r[3] for r in rects) - top
    side = max(wide, high) + 2 * MARGIN
    across, down = (side - wide) // 2 - left, (side - high) // 2 - top
    return [(x + across, y + down, w, h, fill) for x, y, w, h, fill in rects], side


def svg(rects, side):
    lines = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}" shape-rendering="crispEdges">']
    lines += [f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}"/>' for x, y, w, h, fill in rects]
    return "\n".join([*lines, "</svg>"]) + "\n"


def png(rects, side):
    """Whole pixels of the drawing only, as large as fits, in the middle of a clear square."""
    scale = PIXELS // side
    margin = (PIXELS - side * scale) // 2
    rows = [bytearray(PIXELS * 4) for _ in range(PIXELS)]
    for x, y, w, h, fill in rects:
        dot = bytes.fromhex(fill[1:7]) + b"\xff"
        left, top = margin + x * scale, margin + y * scale
        for row in rows[top : top + h * scale]:
            row[left * 4 : (left + w * scale) * 4] = dot * (w * scale)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", PIXELS, PIXELS, 8, 6, 0, 0, 0)
    body = zlib.compress(b"".join(b"\0" + bytes(row) for row in rows), 9)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", body) + chunk(b"IEND", b"")


def main():
    rects, side = square(drawn())
    (HERE / f"{NAME}.svg").write_text(svg(rects, side), "utf-8")
    (HERE / f"{NAME}.png").write_bytes(png(rects, side))


if __name__ == "__main__":
    main()
