#!/usr/bin/env python3
"""Make data/bsb.usfm.gz, the Berean Standard Bible that Scriptorium carries, and data/bsb-source.txt,
the record of where it came from.

For maintainers; the program never downloads anything. The text is the publisher's own USFM,
unchanged: the 66 book files of their zip, in order of file name, joined and compressed.

    python3 scripts/build-bsb.py                 # from the publisher, berean.bible
    python3 scripts/build-bsb.py --from FILE     # from a copy, such as test-data/bsb/usfm/bsb_usfm.zip
    python3 scripts/build-bsb.py --check --from FILE   # change nothing; fail if data/ is not what FILE gives

The publisher corrects the text now and then, and the sha256 then differs. To take in a new
edition: look at what changed, set SHA256 and DATE here, run this, and update the file in
scriptorium-test-bibles too, since tests/bsb.rs compares the two.
"""
import argparse
import gzip
import hashlib
import io
import sys
import urllib.request
import zipfile
from pathlib import Path

URL = "https://bereanbible.com/bsb_usfm.zip"
SHA256 = "be31ef23eb38492de9e6e17983b7d46a1a4abe010bd1ff2ad3e338795d21233d"
DATE = "2026-12-24"  # when the file at URL was last fetched and had this sha256
TERMS = "https://berean.bible/terms.htm"

DATA = Path(__file__).resolve().parent.parent / "data"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--from", dest="file", help="a copy of the publisher's zip")
    ap.add_argument("--check", action="store_true", help="compare with data/ and write nothing")
    args = ap.parse_args()

    if args.file:
        packed = Path(args.file).read_bytes()
    else:
        req = urllib.request.Request(URL, headers={"User-Agent": "scriptorium-build"})
        with urllib.request.urlopen(req, timeout=120) as r:
            packed = r.read()
    got = hashlib.sha256(packed).hexdigest()
    if got != SHA256:
        return f"sha256 is {got}, expected {SHA256}: not the edition this script was written for"

    with zipfile.ZipFile(io.BytesIO(packed)) as z:
        names = sorted(n for n in z.namelist() if n.endswith(".usfm"))
        books = [z.read(n) for n in names]
    if len(books) != 66:
        return f"{len(books)} books, expected 66"
    text = b"".join(books)
    record = f"""\
The Berean Standard Bible, as built into Scriptorium. Written by scripts/build-bsb.py.

source:  {URL}
fetched: {DATE}
sha256:  {SHA256}
terms:   {TERMS} (dedicated to the public domain on April 30, 2023)

bsb.usfm.gz holds that zip's {len(books)} USFM files, unchanged, joined in order of file name.
unpacked: {len(text)} bytes, sha256 {hashlib.sha256(text).hexdigest()}
"""
    usfm_path, record_path = DATA / "bsb.usfm.gz", DATA / "bsb-source.txt"
    if args.check:
        # The text is compared, not the compressed bytes: zlib versions compress differently.
        if gzip.decompress(usfm_path.read_bytes()) != text:
            return f"{usfm_path} is not what this source gives"
        if record_path.read_text(encoding="utf-8") != record:
            return f"{record_path} is not what this script writes"
        print("data/ is what the source gives")
        return 0
    DATA.mkdir(exist_ok=True)
    usfm_path.write_bytes(gzip.compress(text, 9, mtime=0))
    record_path.write_text(record, encoding="utf-8", newline="\n")
    print(f"{usfm_path}: {len(books)} books, {len(text)} bytes, {usfm_path.stat().st_size} packed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
