#!/usr/bin/env python3
"""Download the public-domain BSB and KJV test files into test-data/ and check their sha256.

Full Bibles are not committed to this repo. Run this before `cargo test` to run the
integration tests on real files. Uses only the Python 3 standard library, so it works
on Linux, macOS and Windows.
"""
import hashlib
import os
import sys
import urllib.request

ROOT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "test-data")

FILES = [
    ("bsb/usfm/bsb_usfm.zip", "https://bereanbible.com/bsb_usfm.zip",
     "be31ef23eb38492de9e6e17983b7d46a1a4abe010bd1ff2ad3e338795d21233d"),
    ("bsb/usx/bsb_usx.zip", "https://bereanbible.com/bsb_usx.zip",
     "f4074b1265199498114678517ae413b987d185ae4d811fa86976f5fbdbaa96fc"),
    ("bsb/sword/BSB.zip", "https://crosswire.org/ftpmirror/pub/sword/packages/rawzip/BSB.zip",
     "28d0680ff3204f0ff7e1be819068e88b674c0704c3ac05718e490d6e36ca236a"),
    ("bsb/osis/bsb_osis.zip",
     "https://freely-given.org/Software/BibleDropBox/Demos/BSB.USFM.Demo/BOS_OSIS_Export/Berean%20Standard%20Bible_OSIS_Bible.xml.zip",
     "0f6da0c6b887143c94737ff4902b9287defb2c31258012c30f50a09a92e7e810"),
    ("bsb/zefania/bsb_zefania.zip",
     "https://freely-given.org/Software/BibleDropBox/Demos/BSB.USFM.Demo/BOS_Zefania_Export/Berean%20Standard%20Bible_Zefania_Bible.xml.zip",
     "d205440af47138a214b872f0d7a5f4b2b8aa8e6cccc81d7ec6d3a8cd7f36b097"),
    ("kjv/usfm/eng-kjv2006_usfm.zip", "https://ebible.org/Scriptures/eng-kjv2006_usfm.zip",
     "78f16ccdd16a03866285e103a0bb147480efaab6466d345e6de26a6cf0486d92"),
    ("kjv/sword/KJV.zip", "https://crosswire.org/ftpmirror/pub/sword/packages/rawzip/KJV.zip",
     "873815aa4b4123025616d1f41eae75f412111275f4c3884e36f92d4f46dcba1d"),
    ("kjv/osis/kjv.osis.xml", "https://gitlab.com/crosswire-bible-society/kjv/-/raw/master/kjv.osis.xml",
     "4bcbfe45722fca396adbeac9c81025bbb173cb1e30296da90864f0400cb0e3f5"),
    ("kjv/zefania/kjv_zefania.zip",
     "https://github.com/biblenerd/Zefania-XML-Preservation/raw/main/zefania-sharp-sourceforge-backup/Bibles/ENG/King%20James/King%20James%20Version/SF_2009-01-23_ENG_KJV_(KING%20JAMES%20VERSION).zip",
     "82f74c510c8bd719ec479ef52ac66236cd12b83166e925d868ffeb92d390a417"),
    ("kjv/usx/kjv_usx.zip",
     "https://freely-given.org/Software/BibleDropBox/Demos/KJV.USFM.Demo/BOS_USX3_Export/AllUSX3Files.zip",
     "80abf01d54072c52914e0652eb7ea40a9ec31a2b730147a86f5fa0da4666e00a"),
]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    bad = 0
    for rel, url, want in FILES:
        dest = os.path.join(ROOT, rel)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        if os.path.exists(dest) and sha256(dest) == want:
            print(f"ok      {rel}")
            continue
        req = urllib.request.Request(url, headers={"User-Agent": "scriptorium-fixtures"})
        with urllib.request.urlopen(req, timeout=120) as r, open(dest, "wb") as out:
            out.write(r.read())
        got = sha256(dest)
        if got == want:
            print(f"fetched {rel}")
        else:
            print(f"SHA256 MISMATCH {rel}: got {got}, expected {want}")
            bad += 1
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
