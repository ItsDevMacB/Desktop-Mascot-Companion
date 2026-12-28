#!/usr/bin/env python3
"""Makes what the installer shows from what the program has: the pictures of the pet, drawn by its own
scripts, and the names and texts of app/text. What comes out is kept in the repository, so that building
the installer needs nothing but Inno Setup.

    python3 make.py          (needs Pillow, and luau in the PATH or in $LUAU)
"""

import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
APP = HERE.parent
PICTURES = HERE / "pictures"
# Where the scripts of the pet are run from, while the pictures are made.
SCRIPTS = HERE

# The sizes that Inno Setup asks for at 100, 125, 150, 175, 200, 225 and 250 %.
SIDE_SIZES = [(202, 386), (269, 515), (336, 643), (403, 772), (430, 824), (498, 953), (534, 1022)]
SMALL_SIZES = [58, 77, 97, 116, 124, 143, 159]
# How many pixels each pixel of the pet may take in the preview of the colour.
PREVIEW_UNITS = range(2, 8)
ICON_SIZE = 256

SIDE_LOOKS = {
    "light": {"sky": "#f3ece2", "floor": "#e4d5c1", "stars": ["#e0a83e", "#5b9bd5", "#de7f9f"]},
    "dark": {"sky": "#262a3d", "floor": "#1b1e2e", "stars": ["#f5cd55", "#a9dcff", "#f4b3a6"]},
}
# Where the little lights of the side picture are, as parts of its width and its height.
STARS = [(0.14, 0.11), (0.80, 0.17), (0.28, 0.27), (0.88, 0.36), (0.10, 0.43), (0.62, 0.08)]
FLOOR_AT = 0.72

# The keys of app/text that the pages of the installer say.
TEXTS = [
    "panel.look", "panel.habits", "panel.custom", "settings.coat.label", "settings.size.label",
    "settings.size.small", "settings.size.medium", "settings.size.large", "settings.size.huge",
    "settings.pace.label", "settings.pace.minimal", "settings.pace.low", "settings.pace.medium",
    "settings.pace.high", "settings.watch_typing.label", "settings.watch_typing.description",
    "settings.follow_claude.label", "settings.follow_claude.description", "settings.follow_chat.label",
    "settings.follow_chat.description", "settings.captions.label", "settings.captions.description",
    "win.startup",
]
# The colours have no name in the program, where they are only seen. Here they are also said.
COAT_NAMES = {
    "#d97757": ("Terracotta", "Terracota"),
    "#5b9bd5": ("Blue", "Azul"),
    "#5fb89a": ("Mint", "Verde menta"),
    "#9d84e0": ("Purple", "Morado"),
    "#e0a83e": ("Amber", "Ámbar"),
    "#de7f9f": ("Pink", "Rosa"),
    "#8089a0": ("Grey", "Gris"),
}


def coats():
    """The ones of the menu."""
    page = (APP / "src" / "page.rs").read_text(encoding="utf-8")
    found = re.search(r"const COATS: &\[&str\] =\s*&\[([^\]]*)\]", page)
    return re.findall(r"#[0-9a-f]{6}", found.group(1))


def borrow_scripts(folder):
    """A copy of the scripts of the pet that the luau of a terminal can run: the program asks for its
    modules with their ending, and that one without."""
    (folder / "lib").mkdir()
    shutil.copy(HERE / "draw.luau", folder)
    for script in (APP.parent / "desk-buddy" / "lib").glob("*.luau"):
        text = re.sub(r'(require\("[^"]+)\.luau"', r'\1"', script.read_text(encoding="utf-8"))
        (folder / "lib" / script.name).write_text(text, encoding="utf-8")


def pet(act, frame, unit, coat="#d97757"):
    """The pet, cut to what it takes. Only solid pixels: what is faint is left out."""
    words = [os.environ.get("LUAU", "luau"), "draw.luau", "-a", act, str(frame), str(unit), coat]
    out = subprocess.run(words, cwd=SCRIPTS, capture_output=True, text=True, check=True).stdout
    rects = []
    for line in out.splitlines():
        x, y, w, h, fill, fade = line.split()
        if float(fade) >= 0.5:
            rects.append((int(float(x)), int(float(y)), int(float(w)), int(float(h)), fill))
    left, top = min(r[0] for r in rects), min(r[1] for r in rects)
    right, bottom = max(r[0] + r[2] for r in rects), max(r[1] + r[3] for r in rects)
    picture = Image.new("RGBA", (right - left, bottom - top), (0, 0, 0, 0))
    pen = ImageDraw.Draw(picture)
    for x, y, w, h, fill in rects:
        pen.rectangle([x - left, y - top, x - left + w - 1, y - top + h - 1], fill=fill)
    return picture


def unit_for(room, act, frame):
    """The largest whole pixel with which the pet is no wider than that."""
    units_wide = pet(act, frame, 1).width
    return max(1, room // units_wide)


def side(width, height, look):
    """The tall picture of the first and the last page: the pet in love on its floor."""
    picture = Image.new("RGBA", (width, height), look["sky"])
    pen = ImageDraw.Draw(picture)
    floor = round(height * FLOOR_AT)
    pen.rectangle([0, floor, width, height], fill=look["floor"])
    unit = unit_for(round(width * 0.78), "love", 14)
    for i, (x, y) in enumerate(STARS):
        cx, cy, dot = round(width * x), round(height * y), max(2, unit)
        fill = look["stars"][i % len(look["stars"])]
        pen.rectangle([cx - dot, cy, cx + 2 * dot - 1, cy + dot - 1], fill=fill)
        pen.rectangle([cx, cy - dot, cx + dot - 1, cy + 2 * dot - 1], fill=fill)
    it = pet("love", 14, unit)
    picture.alpha_composite(it, ((width - it.width) // 2, floor - it.height))
    return picture


def square(size, act, frame):
    """The pet in the middle of a clear square."""
    picture = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    it = pet(act, frame, unit_for(round(size * 0.94), act, frame))
    picture.alpha_composite(it, ((size - it.width) // 2, (size - it.height) // 2))
    return picture


def save(picture, path):
    picture.save(path, optimize=True)


def make_pictures(all_coats):
    PICTURES.mkdir(exist_ok=True)
    for width, height in SIDE_SIZES:
        for name, look in SIDE_LOOKS.items():
            save(side(width, height, look), PICTURES / f"side-{name}-{width}.png")
    for size in SMALL_SIZES:
        save(square(size, "wave", 8), PICTURES / f"small-{size:03}.png")
    for coat in all_coats:
        for unit in PREVIEW_UNITS:
            save(pet("stand", 5, unit, coat), PICTURES / f"coat-{coat[1:]}-{unit}.png")
    save(square(ICON_SIZE, "stand", 5), APP / "assets" / "desk-buddy.png")


def make_texts(all_coats):
    """texts.iss: the messages of the pages, in both languages, and the colours."""
    lines = ["; Made by make.py from app/text and the colours of the menu. Do not edit.", "",
             f'#define Coats "{",".join(all_coats)}"', "", "[CustomMessages]"]
    for index, (inno, ours) in enumerate([("english", "en"), ("spanish", "es")]):
        texts = json.loads((APP / "text" / f"{ours}.json").read_text(encoding="utf-8"))
        lines += [f"{inno}.{key.replace('.', '_')}={texts[key]}" for key in TEXTS]
        lines += [f"{inno}.coat_{coat[1:]}={COAT_NAMES[coat][index]}" for coat in all_coats]
    (HERE / "texts.iss").write_text("\n".join(lines) + "\n", encoding="utf-8-sig")


if __name__ == "__main__":
    all_coats = coats()
    with tempfile.TemporaryDirectory() as scripts:
        SCRIPTS = Path(scripts)
        borrow_scripts(SCRIPTS)
        make_pictures(all_coats)
    make_texts(all_coats)
