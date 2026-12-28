"""Makes the fonts of the menu out of the official releases of Inter and Lucide. See README.md."""

import hashlib
import io
import pathlib
import sys
import zipfile

from fontTools import subset
from fontTools.ttLib import TTFont, newTable
from fontTools.ttLib.tables._k_e_r_n import KernTable_format_0

HERE = pathlib.Path(__file__).parent
INTER_SHA256 = "9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e"
LUCIDE_SHA256 = "7f16fa041cbc36777fdf41b4ccfc2c6b3725d297faf94ebd4c75ec0f365101f4"

# Latin, Latin-1, Latin Extended-A, punctuation, currency, arrows and the minus sign.
LETTERS = [(0x20, 0x7E), (0xA0, 0x17F), (0x2000, 0x206F), (0x20A0, 0x20CF), (0x2190, 0x21FF), (0x2212, 0x2212)]
# gamepad-2, palette, settings, pipette.
ICONS = [0xE0DF, 0xE1DD, 0xE154, 0xE13B]
# The pairs worth kerning: what the menu writes, in its two languages.
KERNED = [chr(c) for c in range(0x21, 0x7F)] + list("¿¡ÁÉÍÓÚÑÜáéíóúñü·«»‘’“”…")
# Below this part of the size, nobody sees it.
SMALLEST_KERN = 0.01


def opened(path, sha256):
    data = pathlib.Path(path).read_bytes()
    if hashlib.sha256(data).hexdigest() != sha256:
        sys.exit(f"{path} is not the release that was expected")
    return zipfile.ZipFile(io.BytesIO(data))


def pair_value(table, left, right):
    """What one subtable of pair positioning says of two glyphs, or None if it says nothing."""
    if left not in table.Coverage.glyphs:
        return None
    if table.Format == 1:
        records = table.PairSet[table.Coverage.glyphs.index(left)].PairValueRecord
        found = next((r for r in records if r.SecondGlyph == right), None)
    else:
        first = table.ClassDef1.classDefs.get(left, 0)
        second = table.ClassDef2.classDefs.get(right, 0)
        found = table.Class1Record[first].Class2Record[second]
    if found is None:
        return None
    return getattr(found.Value1, "XAdvance", 0) if found.Value1 else 0


def kerning(font):
    """The kerning of GPOS as plain pairs, which is what the program can read."""
    gpos = font["GPOS"].table
    features = [f.Feature for f in gpos.FeatureList.FeatureRecord if f.FeatureTag == "kern"]
    lookups = sorted({i for feature in features for i in feature.LookupListIndex})
    cmap = font.getBestCmap()
    glyphs = sorted({cmap[ord(c)] for c in KERNED if ord(c) in cmap})
    smallest = font["head"].unitsPerEm * SMALLEST_KERN
    pairs = {}
    for index in lookups:
        lookup = gpos.LookupList.Lookup[index]
        tables = [getattr(t, "ExtSubTable", t) for t in lookup.SubTable]
        tables = [t for t in tables if t.LookupType == 2]
        for left in glyphs:
            for right in glyphs:
                values = (pair_value(t, left, right) for t in tables)
                value = next((v for v in values if v is not None), 0)
                if value:
                    pairs[left, right] = pairs.get((left, right), 0) + value
    return {pair: value for pair, value in pairs.items() if abs(value) >= smallest}


def cut(data, unicodes, has_kerning):
    """A font with only those characters, without hints or layout tables."""
    pairs = kerning(TTFont(io.BytesIO(data))) if has_kerning else {}
    options = subset.Options()
    options.hinting = False
    options.layout_features = []
    options.drop_tables += ["GSUB", "GPOS", "GDEF", "DSIG", "meta"]
    options.name_IDs = [0, 1, 2, 13, 14]
    options.notdef_outline = True
    font = subset.load_font(io.BytesIO(data), options)
    # Nothing is shaped here, and the ligatures of the icons are more than fontTools can read back.
    if "GSUB" in font:
        del font["GSUB"]
    cutter = subset.Subsetter(options)
    cutter.populate(unicodes=unicodes)
    cutter.subset(font)
    kept = set(font.getGlyphOrder())
    pairs = {p: v for p, v in pairs.items() if p[0] in kept and p[1] in kept}
    if pairs:
        table = KernTable_format_0()
        table.version, table.coverage, table.kernTable = 0, 1, pairs
        font["kern"] = newTable("kern")
        font["kern"].version, font["kern"].kernTables = 0, [table]
    return font


def main(inter_zip, lucide_zip):
    inter, lucide = opened(inter_zip, INTER_SHA256), opened(lucide_zip, LUCIDE_SHA256)
    letters = [c for first, last in LETTERS for c in range(first, last + 1)]
    for weight in ["Regular", "SemiBold"]:
        data = inter.read(f"extras/ttf/Inter-{weight}.ttf")
        cut(data, letters, True).save(HERE / f"Inter-{weight}.ttf")
    cut(lucide.read("lucide-font/lucide.ttf"), ICONS, False).save(HERE / "Lucide-menu.ttf")
    (HERE / "LICENSE-Inter.txt").write_bytes(inter.read("LICENSE.txt"))


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("usage: make.py Inter-4.1.zip lucide-font-1.96.0.zip")
    main(*sys.argv[1:])
