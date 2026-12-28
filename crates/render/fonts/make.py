#!/usr/bin/env python3
"""The phone's fonts, made again from their releases.

Manrope (SIL OFL 1.1), the system's typeface: its variable font made
static at Regular, Medium, SemiBold and Bold, cut and kerned as Inter is
below. It has no Uzbek apostrophes (oʻ, gʻ, ʼ) of its own: they are drawn
as its quotation marks, which have their shape.

Inter 4.1, for the letters Manrope has not (Uzbek and Kazakh Cyrillic,
Latin's rarer ones) (SIL OFL 1.1): Regular, Medium and SemiBold, cut to the scripts
and signs the phone writes (Latin, Cyrillic, punctuation, arrows and a few
symbols), without hinting; their kerning, which Inter keeps in GPOS, is
written as a kern table's pairs, which the text shaper reads.

Bek Mono, for `font-family: monospace`, code: Source Code Pro (SIL OFL 1.1),
its variable font made static at Regular, which stands for the heavier
weights too, cut to Latin, Cyrillic, punctuation and the lines that tables
are drawn with. "Source" is a name its license keeps for the font as Adobe
releases it, so what is cut from it has another.

Material Symbols Rounded (Apache 2.0): its variable font made static, once
outlined (FILL 0) and once filled (FILL 1), at weight 400, grade 0 and
optical size 24, with only the icons icons.list names, each one outline
with nothing over another (a variable font's icons lay outlines over each
other, some of them the other way around, and a line would be seen where
such two meet); icons.names says each one's code point, for the phone to
draw an icon by its name.

Needs fontTools and skia-pathops (make.sh gives it a virtual environment of its own). The
releases are fetched, or read from --from DIR, and checked against their
SHA-256 first. The fonts keep their releases' timestamps, so a run makes
the same bytes each time. Usage: make.py [--from DIR]
"""
import hashlib
import io
import os
import struct
import sys
import urllib.request
import zipfile

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables.DefaultTable import DefaultTable
from fontTools.varLib import instancer

HERE = os.path.dirname(os.path.abspath(__file__))

INTER = ("Inter-4.1.zip", "https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip",
         "9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e")
MANROPE_BASE = "https://raw.githubusercontent.com/google/fonts/main/ofl/manrope/"
MANROPE = ("Manrope.ttf", MANROPE_BASE + "Manrope%5Bwght%5D.ttf",
           "3ae11c49db0455a3cc33e37d380f20fdb8c7f8b41dc07625c177e3d87a9d6ae6")
MANROPE_LICENSE = ("LICENSE-Manrope.txt", MANROPE_BASE + "OFL.txt", "58172e0c0fac2cda8a37b348164bb55e44b0e69051e557e92b1d3f6910141f7b")
MONO_BASE = "https://raw.githubusercontent.com/google/fonts/main/ofl/sourcecodepro/"
MONO = ("SourceCodePro.ttf", MONO_BASE + "SourceCodePro%5Bwght%5D.ttf",
        "b400fc584e10aff25d0e775ce181b4fc1c5ea1b5dc37b81aeb2084375b945790")
MONO_LICENSE = ("LICENSE-BekMono.txt", MONO_BASE + "OFL.txt",
                "cb30d3086a8b3ce0b9e3690bf48d6620402b61160bc658076f95180ccd9e9dae")
SYMBOLS_BASE = "https://raw.githubusercontent.com/google/material-design-icons/master/variablefont/"
SYMBOLS = ("MaterialSymbolsRounded.ttf", SYMBOLS_BASE + "MaterialSymbolsRounded%5BFILL%2CGRAD%2Copsz%2Cwght%5D.ttf",
           "7e74e36533ccee12c2b81e75bfcf3ccf123d3bb7e7e46d65d94445f23db0c97c")
CODEPOINTS = ("MaterialSymbolsRounded.codepoints", SYMBOLS_BASE + "MaterialSymbolsRounded%5BFILL%2CGRAD%2Copsz%2Cwght%5D.codepoints",
              "a7404d9e5a1b63f496cf05ace45d386075886b5a7f123fba9f29527cb6006fde")

# What the phone writes: Latin with its extensions (Uzbek's oʻ and gʻ
# among them), Cyrillic, punctuation, currency, arrows, math with its π, and
# a few signs and shapes.
RANGES = [(0x20, 0x7E), (0xA0, 0x24F), (0x2B0, 0x2FF), (0x300, 0x36F), (0x3C0, 0x3C0), (0x400, 0x52F),
          (0x2000, 0x206F), (0x20A0, 0x20CF), (0x2100, 0x214F), (0x2190, 0x21FF),
          (0x2200, 0x22FF), (0x2300, 0x23FF), (0x25A0, 0x25FF), (0x2600, 0x26FF), (0x2700, 0x27BF)]

# What code is written in: the same, but for its rarest letters and signs,
# and with lines and blocks.
MONO_RANGES = [(0x20, 0x7E), (0xA0, 0x17F), (0x2B9, 0x2BC), (0x400, 0x4FF), (0x2010, 0x2027),
               (0x2030, 0x203A), (0x20A0, 0x20BF), (0x2116, 0x2116), (0x2122, 0x2122), (0x2190, 0x2195),
               (0x2200, 0x2265), (0x2500, 0x259F), (0x25A0, 0x25CF), (0x2713, 0x2717)]

# Signs that people write as emoji: theirs is the emoji font's, in colour
# (crates/render/src/more.rs).
EMOJI = {0x2600, 0x2665, 0x26A0, 0x2764}

# The letters Uzbek's oʻ, gʻ and tutuq belgisi are written with, and the
# signs of the same shape Manrope has.
UZBEK_APOSTROPHES = {0x2BB: 0x2018, 0x2BC: 0x2019}

# A kern table's subtable holds at most this many pairs.
MOST_PAIRS = 65535


def fetch(spec, source):
    name, url, sha = spec
    if source:
        with open(os.path.join(source, name), "rb") as f:
            data = f.read()
    else:
        with urllib.request.urlopen(url) as r:
            data = r.read()
    if hashlib.sha256(data).hexdigest() != sha:
        sys.exit(f"make.py: {name} is not the release this was made for")
    return data


def kern_pairs(font):
    """GPOS's kern feature as (left, right) -> x advance, for pair
    adjustments of the first glyph's advance: the first subtable that has
    a pair decides it, as a shaper would."""
    if "GPOS" not in font:
        return {}
    gpos = font["GPOS"].table
    lookups = set()
    for record in gpos.FeatureList.FeatureRecord:
        if record.FeatureTag == "kern":
            lookups.update(record.Feature.LookupListIndex)
    pairs = {}
    decided = set()
    for index in sorted(lookups):
        lookup = gpos.LookupList.Lookup[index]
        for st in lookup.SubTable:
            if lookup.LookupType == 9:
                st = st.ExtSubTable
            if getattr(st, "LookupType", 2) != 2 and lookup.LookupType != 9:
                continue
            if not hasattr(st, "Format") or not hasattr(st, "Coverage"):
                continue
            firsts = st.Coverage.glyphs
            if st.Format == 1:
                for left, ps in zip(firsts, st.PairSet):
                    for rec in ps.PairValueRecord:
                        key = (left, rec.SecondGlyph)
                        if key in decided:
                            continue
                        decided.add(key)
                        v = getattr(rec.Value1, "XAdvance", 0) if rec.Value1 else 0
                        if v:
                            pairs[key] = v
            elif st.Format == 2:
                class1 = st.ClassDef1.classDefs if st.ClassDef1 else {}
                class2 = st.ClassDef2.classDefs if st.ClassDef2 else {}
                members = {}
                for g, c in class2.items():
                    members.setdefault(c, []).append(g)
                for left in firsts:
                    row = st.Class1Record[class1.get(left, 0)].Class2Record
                    for c2, rec in enumerate(row):
                        if c2 == 0:
                            continue
                        v = getattr(rec.Value1, "XAdvance", 0) if rec.Value1 else 0
                        for right in members.get(c2, []):
                            key = (left, right)
                            if key in decided:
                                continue
                            decided.add(key)
                            if v:
                                pairs[key] = v
    return pairs


def kern_table(font, pairs):
    """A kern table, version 0, of one horizontal format 0 subtable."""
    rows = []
    for (left, right), v in pairs.items():
        rows.append((font.getGlyphID(left), font.getGlyphID(right), max(-32768, min(32767, v))))
    if len(rows) > MOST_PAIRS:
        rows.sort(key=lambda r: -abs(r[2]))
        rows = rows[:MOST_PAIRS]
    rows.sort(key=lambda r: (r[0], r[1]))
    n = len(rows)
    power = 1
    log = 0
    while power * 2 <= n:
        power *= 2
        log += 1
    # searchRange and rangeShift are 16 bits too: past 10922 pairs they
    # wrap, and readers search by the count.
    search = power * 6
    body = struct.pack(">HHHH", n, search & 0xFFFF, log, (n * 6 - search) & 0xFFFF)
    body += b"".join(struct.pack(">HHh", l, r, v) for l, r, v in rows)
    # The subtable's own length is 16 bits; readers take the pairs' count.
    sub = struct.pack(">HHH", 0, (6 + len(body)) & 0xFFFF, 0x0001) + body
    table = DefaultTable("kern")
    table.data = struct.pack(">HH", 0, 1) + sub
    return table, n


def write_text_font(font, name, ranges=RANGES):
    """Writes a text font cut to what the phone writes in it, its kerning as
    a kern table."""
    options = subset.Options()
    options.layout_features = ["kern"]
    options.hinting = False
    options.glyph_names = False
    options.notdef_outline = True
    options.name_IDs = ["*"]
    options.name_languages = ["*"]
    sub = subset.Subsetter(options)
    sub.populate(unicodes=[c for lo, hi in ranges for c in range(lo, hi + 1) if c not in EMOJI])
    sub.subset(font)
    table, n = kern_table(font, kern_pairs(font))
    for tag in ("GPOS", "GSUB", "GDEF"):
        if tag in font:
            del font[tag]
    font["kern"] = table
    font.save(os.path.join(HERE, name))
    print(f"make.py: {name}: {len(font.getGlyphOrder())} glyphs, {n} kerning pairs")


def give_apostrophes(font):
    for table in font["cmap"].tables:
        for letter, sign in UZBEK_APOSTROPHES.items():
            if table.isUnicode() and sign in table.cmap:
                table.cmap[letter] = table.cmap[sign]


def make_manrope(font_bytes, license_text):
    for weight, value in (("Regular", 400), ("Medium", 500), ("SemiBold", 600), ("Bold", 700)):
        font = TTFont(io.BytesIO(font_bytes), recalcTimestamp=False)
        font = instancer.instantiateVariableFont(font, {"wght": value})
        font["OS/2"].usWeightClass = value
        give_apostrophes(font)
        write_text_font(font, f"Manrope-{weight}.ttf")
    with open(os.path.join(HERE, "LICENSE-Manrope.txt"), "wb") as f:
        f.write(license_text)


def make_inter(zip_bytes):
    z = zipfile.ZipFile(io.BytesIO(zip_bytes))
    for weight in ("Regular", "Medium", "SemiBold"):
        font = TTFont(io.BytesIO(z.read(f"extras/ttf/Inter-{weight}.ttf")), recalcTimestamp=False)
        write_text_font(font, f"Inter-{weight}.ttf")
    with open(os.path.join(HERE, "LICENSE-Inter.txt"), "wb") as f:
        f.write(z.read("LICENSE.txt"))


def make_mono(font_bytes, license_text):
    font = TTFont(io.BytesIO(font_bytes), recalcTimestamp=False)
    font = instancer.instantiateVariableFont(font, {"wght": 400})
    give_apostrophes(font)
    names = font["name"]
    names.names = [record for record in names.names if record.nameID in (0, 13, 14)]
    for name_id, said in ((1, "Bek Mono"), (2, "Regular"), (3, "Bek Mono Regular"),
                          (4, "Bek Mono Regular"), (6, "BekMono-Regular")):
        names.setName(said, name_id, 3, 1, 0x409)
    write_text_font(font, "BekMono-Regular.ttf", MONO_RANGES)
    with open(os.path.join(HERE, "LICENSE-BekMono.txt"), "wb") as f:
        f.write(license_text)


def make_symbols(font_bytes, codepoints):
    known = {}
    for line in codepoints.decode().splitlines():
        if line.strip():
            name, cp = line.split()
            known[name] = int(cp, 16)
    wanted = []
    with open(os.path.join(HERE, "icons.list")) as f:
        for line in f:
            line = line.strip()
            if line and not line.startswith("#"):
                wanted.append(line)
    missing = [n for n in wanted if n not in known]
    if missing:
        sys.exit("make.py: no such icons: " + " ".join(missing))
    unicodes = sorted({known[n] for n in wanted})
    for fill, name in ((0, "icons.ttf"), (1, "icons-fill.ttf")):
        font = TTFont(io.BytesIO(font_bytes), recalcTimestamp=False)
        font = instancer.instantiateVariableFont(
            font, {"FILL": fill, "wght": 400, "GRAD": 0, "opsz": 24}, overlap=instancer.OverlapMode.REMOVE)
        options = subset.Options()
        options.layout_features = []
        options.hinting = False
        options.glyph_names = False
        options.notdef_outline = True
        sub = subset.Subsetter(options)
        sub.populate(unicodes=unicodes)
        sub.subset(font)
        for tag in ("GSUB", "GPOS", "GDEF"):
            if tag in font:
                del font[tag]
        font.save(os.path.join(HERE, name))
        print(f"make.py: {name}: {len(font.getGlyphOrder())} glyphs")
    with open(os.path.join(HERE, "icons.names"), "w") as f:
        for n in sorted(set(wanted)):
            f.write(f"{n} {known[n]:x}\n")


def main():
    source = None
    if len(sys.argv) == 3 and sys.argv[1] == "--from":
        source = sys.argv[2]
    elif len(sys.argv) != 1:
        sys.exit("usage: make.py [--from DIR]")
    make_manrope(fetch(MANROPE, source), fetch(MANROPE_LICENSE, source))
    make_inter(fetch(INTER, source))
    make_mono(fetch(MONO, source), fetch(MONO_LICENSE, source))
    make_symbols(fetch(SYMBOLS, source), fetch(CODEPOINTS, source))


main()
