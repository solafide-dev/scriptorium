#!/usr/bin/env python3
"""Works out the slot layout of each SWORD versification and writes src/versifications.txt.

A SWORD module stores its verses in a fixed order that its versification sets, and the module
does not say what that order is. Many modules do carry an OSIS marker at the start of every book
and chapter, though, so the layout can be read off them: this script measures the distance between
markers in several modules of each versification, takes the majority where they differ, and writes
the result. It uses only the modules' data, not CrossWire's (GPL) tables.

    python3 scripts/derive-versifications.py FOLDER

FOLDER holds raw module zips, such as those at https://www.crosswire.org/ftpmirror/pub/sword/packages/rawzip/.
The list used is MODULES below; LZSS modules are not needed.
"""
import collections
import pathlib
import re
import struct
import sys
import zipfile
import zlib
from concurrent.futures import ProcessPoolExecutor

MODULES = """BSB ABP KJVA DutSVV SloOjacano ChiUn Kapingamarangi SweFolk NldOV Swe1917 DutSVVA
Vulgate SpaPlatense FreVulgGlaire CPDV DRC LXX FreLXXGiguet OSHB HunIMIT MapM WLC PorCap HunKNB
KtuVB VieLCCMN FreCrampon CzeCSP GerSch FreJND GerMenge CzeB21 FreSegond1910 CSlElizabeth
RusSynodal RusSynodalLIO RusCARS RusCARSA Kaz UkrOgienko FreBA FreBDM1744 HunKar""".split()

ORDER = ["KJV", "KJVA", "NRSV", "NRSVA", "MT", "Leningrad", "Catholic", "Catholic2", "German",
         "Luther", "Calvin", "Segond", "SynodalProt", "Synodal", "Vulg", "LXX", "Orthodox"]

# Places where no module in the list marks every chapter, so several run together.
# (versification, book, chapter it runs from) -> the chapters it really holds.
#  - LXX Esther 11: the split is where CopSahBible2, which has text here, leaves the five
#    chapter-introduction slots empty.
#  - NRSVA Greek Esther 7: Esther 7-9 have 10, 17 and 32 verses, which fills the space exactly.
#  - NRSVA 2 Esdras 16 and all of Orthodox: books follow that no module marks. "?" is the number
#    of slots whose place is not known.
FIXES = {
    ("LXX", "Esth", 11): [17, 7, 30, 19, 24, 24],
    ("NRSVA", "EsthGr", 7): [10, 17, 32],
    ("NRSVA", "2Esd", 16): [78, "?501"],
    ("Orthodox", "2Chr", 36): [23, "?466"],
    ("Orthodox", "Neh", 13): [31, "?622"],
    ("Orthodox", "Esth", 10): [3, "?1887"],
    ("Orthodox", "Ps", 150): [6, "?25"],
    ("Orthodox", "Song", 8): [14, "?1951"],
    ("Orthodox", "Jer", 52): [34, "?147"],
    ("Orthodox", "Lam", 5): [22, "?75"],
    ("Orthodox", "Ezek", 48): [35, "?66"],
    ("Orthodox", "Dan", 12): [13, "?548"],
}


def attr(tag, name):
    m = re.search(rb'(?<![A-Za-z])' + name + rb'="([^"]*)"', tag)
    return m and m.group(1).decode()


def markers(path):
    z = zipfile.ZipFile(path)
    names = {n.lower(): n for n in z.namelist()}
    conf = {}
    name = next(n for n in z.namelist() if n.endswith(".conf"))
    for line in z.read(name).decode("utf-8", "replace").splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            conf.setdefault(k.strip().lower(), v.strip())
    folder = conf["datapath"].lstrip("./").rstrip("/").lower()
    record = "<III" if conf["moddrv"].endswith("4") else "<IIH"
    out = {}
    for t in ("ot", "nt"):
        if f"{folder}/{t}.bzv" not in names:
            continue
        v, s, d = (z.read(names[f"{folder}/{t}.bz{x}"]) for x in "vsz")
        blocks = [zlib.decompress(d[o:o + c]) for o, c, _ in struct.iter_unpack("<III", s)]
        found, size = {}, struct.calcsize(record)
        count = len(v) // size
        for i in range(count):
            b, o, n = struct.unpack_from(record, v, i * size)
            entry = blocks[b][o:o + n] if n else b""
            for tag in re.findall(rb"<(?:div|chapter)\b[^>]*>", entry):
                ref = attr(tag, b"osisID")
                if not ref or (attr(tag, b"eID") and not attr(tag, b"sID")):
                    continue
                if tag.startswith(b"<div") and attr(tag, b"type") == "book":
                    found.setdefault(i, (ref, 0))
                elif tag.startswith(b"<chapter") and re.fullmatch(r"\w+\.\d+", ref):
                    book, chapter = ref.split(".")
                    found.setdefault(i, (book, int(chapter)))
        if found:
            out[t] = (count, found)
    return conf.get("versification", "KJV"), out


def main():
    folder = pathlib.Path(sys.argv[1])
    votes = collections.defaultdict(lambda: collections.defaultdict(collections.Counter))
    lengths = collections.defaultdict(int)
    with ProcessPoolExecutor() as pool:
        for v11n, testaments in pool.map(markers, [folder / f"{m}.zip" for m in MODULES]):
            for t, (count, found) in testaments.items():
                lengths[v11n, t] = max(lengths[v11n, t], count)
                for i, ref in found.items():
                    votes[v11n, t][i][ref] += 1
    lines = [__doc__.splitlines()[0], "Written by scripts/derive-versifications.py; do not edit.",
             "A section is [versification testament slots]. A book is its OSIS id, then the number",
             "of verses in each chapter, or =NAME if it is the same as in that versification.",
             "?N is N slots whose place is not known."]
    lines = ["# " + x for x in lines]
    seen = {}
    for v11n in ORDER:
        for t in ("ot", "nt"):
            source = (v11n, t)
            if source == ("LXX", "nt"):
                # No LXX module with a New Testament has markers. CopSahBible2 has none but fits
                # Orthodox's layout: same length, and all 287 introduction slots empty.
                source = ("Orthodox", "nt")
            if source not in votes:
                continue
            slots = sorted(votes[source].items())
            total = lengths[source]
            books = []
            for j, (i, c) in enumerate(slots):
                (book, chapter), _ = c.most_common(1)[0]
                end = slots[j + 1][0] if j + 1 < len(slots) else total
                if chapter == 0:
                    assert end == i + 1, (source, book)
                    books.append((book, []))
                    continue
                assert books[-1][0] == book, (source, book, chapter)
                fix = FIXES.get((v11n, book, chapter))
                size = end - i - 1
                if fix:
                    known = [n for n in fix if isinstance(n, int)]
                    gap = sum(int(n[1:]) for n in fix if isinstance(n, str))
                    assert sum(known) + len(known) - 1 + gap == size, (source, book, chapter, size)
                    books[-1][1].extend(fix)
                else:
                    assert len(books[-1][1]) + 1 == chapter, (source, book, chapter)
                    books[-1][1].append(size)
            used = 2 + sum(1 + sum(int(n[1:]) if isinstance(n, str) else n + 1 for n in c)
                           for _, c in books)
            assert used == total, (source, used, total)
            lines.append(f"[{v11n} {t} {total}]")
            for book, counts in books:
                text = " ".join(map(str, counts))
                same = seen.setdefault((book, text), v11n)
                lines.append(f"{book} " + (text if same == v11n else f"={same}"))
    out = pathlib.Path(__file__).resolve().parent.parent / "src" / "versifications.txt"
    out.write_text("\n".join(lines) + "\n")
    print(f"wrote {out}: {len(lines)} lines")


if __name__ == "__main__":
    main()
