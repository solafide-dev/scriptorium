#!/usr/bin/env python3
"""Download the BSB and KJV test files into test-data/ and check their sha256.

Full Bibles are not committed to this repository. They are kept, exactly as their
sources served them, in https://github.com/solafide-dev/scriptorium-test-bibles, whose
README says where each came from and under what terms. This script fetches them from
that repository at a fixed commit, so a source changing or disappearing does not change
the tests. Run it before `cargo test` to run the integration tests on real files. It
uses only the Python 3 standard library, so it works on Linux, macOS and Windows.

To change a file: change it in scriptorium-test-bibles, then set COMMIT and the file's
sha256 here.
"""
import hashlib
import os
import sys
import urllib.request

ROOT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "test-data")

COMMIT = "ec192c9ac6221266839767862538be9ae242965b"
BASE = "https://raw.githubusercontent.com/solafide-dev/scriptorium-test-bibles/" + COMMIT + "/"

# (path under test-data/ and in scriptorium-test-bibles, sha256)
FILES = [
    ("bsb/usfm/bsb_usfm.zip", "be31ef23eb38492de9e6e17983b7d46a1a4abe010bd1ff2ad3e338795d21233d"),
    ("bsb/usx/bsb_usx.zip", "f4074b1265199498114678517ae413b987d185ae4d811fa86976f5fbdbaa96fc"),
    ("bsb/sword/BSB.zip", "28d0680ff3204f0ff7e1be819068e88b674c0704c3ac05718e490d6e36ca236a"),
    ("bsb/osis/bsb_osis.zip", "2d377e69c6a5506f052ba95ed0abd6e5c7343040b83930fd8ffc3f7a6deda278"),
    ("bsb/zefania/bsb_zefania.zip", "fa4423151c509445994865387ede0c5154cf58c6e83a546a6fad920d93b2d110"),
    ("kjv/usfm/eng-kjv2006_usfm.zip", "78f16ccdd16a03866285e103a0bb147480efaab6466d345e6de26a6cf0486d92"),
    ("kjv/sword/KJV.zip", "873815aa4b4123025616d1f41eae75f412111275f4c3884e36f92d4f46dcba1d"),
    ("kjv/osis/kjv.osis.xml", "4bcbfe45722fca396adbeac9c81025bbb173cb1e30296da90864f0400cb0e3f5"),
    ("kjv/zefania/kjv_zefania.zip", "82f74c510c8bd719ec479ef52ac66236cd12b83166e925d868ffeb92d390a417"),
    ("kjv/usx/kjv_usx.zip", "325dd675c506a18ef318dd19a1abd3b1b9d6e549c7a4395a5a9af8bbfaa15c6a"),
]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    bad = 0
    for rel, want in FILES:
        dest = os.path.join(ROOT, rel)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        if os.path.exists(dest) and sha256(dest) == want:
            print(f"ok      {rel}")
            continue
        req = urllib.request.Request(BASE + rel, headers={"User-Agent": "scriptorium-fixtures"})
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
