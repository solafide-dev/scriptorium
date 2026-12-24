<p align="center">
  <img src="docs/images/banner.png" alt="Scriptorium: read any Bible file, in any format" width="800">
</p>

# Scriptorium

Scriptorium is a free, MIT-licensed Rust library and command-line tool from [Sola Fide](https://solafide.dev) that reads Bible files in many formats into one model. Give it a USFM, USX, OSIS, Zefania or SWORD file, folder or zip, and it gives you the same books, chapters and verses back, as JSON or plain text for other programs to use.

The name is Latin: a *scriptorium* was the room in a monastery where scribes copied manuscripts from one form to another.

Scriptorium is a **reader**, not a converter. It does not write other Bible formats, and it does not build search indexes (that is [ExAuditu](https://github.com/solafide-dev/exauditu)'s job).

## Formats

| Format | Status | Notes |
| --- | --- | --- |
| USFM | Works | USFM 2 and 3, including nested `\+w` markers and unfoldingWord's aligned texts. Section headings and parallel-passage references (`\s`, `\r`) and psalm titles (`\d`) become headings; footnotes and cross-references are kept as notes; Strong's numbers and other attributes are stripped. |
| USX | Works | USX 3, milestone verses. |
| OSIS XML | Works | Milestone and container verses. Section and psalm titles become headings. |
| Zefania XML | Works | Books by `bnumber`; `<CAPTION>` becomes a heading. |
| SWORD (CrossWire) | Works | `mods.d/*.conf` plus zText, zText4 (zlib or LZSS), rawText or rawText4 data, from a folder or zip, with OSIS, GBF, ThML or plain-text markup. Verses are placed by the module's own versification: KJV, KJVA, NRSV, NRSVA, MT, Leningrad, Catholic, Catholic2, German, Luther, Calvin, Segond, Synodal, SynodalProt, Vulg, LXX and Orthodox (for Orthodox, the books outside the Hebrew canon only if the module marks them). Locked modules (`CipherKey=` in the conf) give a clear error. |

The format is detected automatically from a file, a folder or a zip.

Tested on the BSB and KJV in all five formats: every reader finds 66 books, the same verse set, and the same John 3:16.

## Download

Downloads of the command-line program are on the [Releases page](https://github.com/solafide-dev/scriptorium/releases). Unpack the one for your system and run `scriptorium` from a terminal; there is nothing else to install.

| System | Download |
| --- | --- |
| Windows | `...-x86_64-pc-windows-msvc.zip` |
| macOS, Apple silicon | `...-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `...-x86_64-apple-darwin.tar.gz` |
| Linux | `...-x86_64-unknown-linux-gnu.tar.gz` |

The builds are not code-signed yet, so the system may warn you the first time:

- **Windows:** SmartScreen may say "Windows protected your PC". Choose **More info**, then **Run anyway**.
- **macOS:** if it says the program cannot be opened, open **System Settings > Privacy & Security** and choose **Open Anyway**, or run `xattr -d com.apple.quarantine scriptorium` in the unpacked folder.

To build it yourself with [Rust](https://rustup.rs) instead: `cargo install --git https://github.com/solafide-dev/scriptorium`.

## Command line

```bash
scriptorium info bsb_usfm.zip              # detected format, metadata, books and verse counts
scriptorium ref KJV.zip "Ps 23:1-6"        # look up a reference
scriptorium ref kjv.osis.xml "Genesis 1-2"
scriptorium dump bsb_usx.zip --format json > bsb.json
scriptorium dump bsb_usx.zip --format text > bsb.txt
scriptorium formats                       # list supported formats
```

`<file>` can be a single file, a folder of books, a zip, or a SWORD module folder or zip. `--format` (or `--input-format` for `dump`) forces the input format; `--json` makes `info` and `ref` print JSON.

The text dump has one verse per line: `CODE C:V<TAB>text`, for example `JHN 3:16	For God so loved...`.

## JSON schema

`dump --format json` writes one object:

```json
{
  "schema": "scriptorium/1",
  "format": "usfm",
  "metadata": {
    "name": null,
    "abbreviation": null,
    "language": null,
    "copyright": null,
    "versification": null
  },
  "books": [
    {
      "code": "JHN",
      "name": "John",
      "chapters": [
        {
          "number": 3,
          "headings": [],
          "verses": [
            {
              "number": 16,
              "text": "For God so loved the world...",
              "headings": [],
              "notes": [{ "kind": "footnote", "text": "..." }]
            }
          ]
        }
      ]
    }
  ],
  "warnings": []
}
```

- `schema` is `scriptorium/1` and changes only if the layout changes incompatibly.
- `books[].code` is the USFM/Paratext book code (`GEN`, `JHN`, `1CO`).
- Empty `headings`, `notes` and `warnings`, and missing `end_number`, are left out. `end_number` appears when the source joins verses (`\v 1-2`, or a SWORD module that stores two verses as one).
- `headings` are on the verse they come before or inside, or on the chapter if they belong to all of it.
- Metadata fields the source does not give are `null`. USFM and USX have no place for metadata, so it is taken from the files beside the books: `metadata.xml` (Digital Bible Library), `Settings.xml` (Paratext), `metadata.json` (Scripture Burrito), `manifest.yaml` (unfoldingWord) or `copr.htm` (eBible.org), and otherwise from the `\id` line where it names the translation.

## Library

```rust
use scriptorium::open;

fn main() -> Result<(), scriptorium::Error> {
    let bible = open("bsb_usfm.zip")?;
    println!("{} books, {} verses", bible.books.len(), bible.verse_count());
    for found in bible.lookup("John 3:16")? {
        println!("{} {}:{} {}", found.book, found.chapter, found.verse.number, found.verse.text);
    }
    Ok(())
}
```

## Copyright

Bible files you open are under the copyright of their publishers, and following that copyright is your responsibility. Scriptorium reads whatever file you give it and does not police licenses. It has no built-in downloader or scraper for any translation.

## Tests

```bash
cargo test                              # small fixtures
python3 scripts/fetch-fixtures.py       # downloads the BSB and KJV test files, with sha256 checks
cargo test                              # now also runs the real-file cross-check
```

The real files are the BSB and KJV in all five formats. They are kept in [scriptorium-test-bibles](https://github.com/solafide-dev/scriptorium-test-bibles), which says where each came from and under what terms, and the script fetches them from there at a fixed commit.

## License

MIT. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
