<p align="center">
  <img src="docs/images/banner.png" alt="Scriptorium: read any Bible file, in any format" width="800">
</p>

# Scriptorium

Scriptorium is a free, MIT-licensed Rust library and command-line tool from [Sola Fide](https://solafide.dev) that gives a program the text of the Bible. It does two things:

- **It reads Bible files.** Give it a USFM, USX, OSIS, Zefania or SWORD file, folder or zip, and it gives you the same books, chapters and verses back, whichever format they came in.
- **It carries a Bible.** The [Berean Standard Bible](https://berean.bible), which is in the public domain, is built in, so there is a text to use before any file is supplied.

Both come through the same calls in the library and the same commands in a terminal, so a program can start with the built-in Bible and switch to the one a church supplies. The command line gives JSON or plain text, for programs in any language.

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

## The built-in Bible

The Berean Standard Bible (BSB) is a modern English translation whose publisher [dedicated it to the public domain](https://berean.bible/terms.htm) on April 30, 2023. Scriptorium carries all 66 books, with the section headings, psalm titles and footnotes, made from the publisher's own USFM files without changes. It adds about 1.6 MB to the program and works with no internet connection.

The BSB leaves out 16 verses that older English Bibles have, such as Matthew 17:21, because the oldest manuscripts do not have them. Looking one up says it is not in this Bible.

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
scriptorium ref "John 3:16"                # look up a reference in the built-in Bible
scriptorium ref KJV.zip "Ps 23:1-6"        # look it up in a file
scriptorium ref kjv.osis.xml "Genesis 1-2"
scriptorium info                           # about the built-in Bible: metadata, books and verse counts
scriptorium info KJV.zip                   # the same about a file, with its detected format
scriptorium dump --format json > bsb.json  # the whole Bible as JSON
scriptorium dump KJV.zip --format text > kjv.txt
scriptorium formats                        # list supported formats and the built-in Bible
```

A file can be a single file, a folder of books, a zip, or a SWORD module folder or zip. With no file, `info`, `ref` and `dump` use the built-in Bible; `--bible bsb` does the same by name. `--format` (or `--input-format` for `dump`) forces a file's format; `--json` makes `info` and `ref` print JSON.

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

Add it to your `Cargo.toml` from this repository, by release tag:

```toml
[dependencies]
scriptorium = { git = "https://github.com/solafide-dev/scriptorium", tag = "v0.3.0", default-features = false, features = ["bsb"] }
```

Scriptorium is not on crates.io. The crate named `scriptorium` there is an unrelated project, so `cargo add scriptorium` would give you the wrong one.

| Feature | What it adds |
| --- | --- |
| `bsb` | The built-in Bible, `scriptorium::bsb()`. Leave it out if you only read files. |
| `cli` | The command-line program and its argument parser. A library user does not need it. |

Both are on by default; the line above takes only the first.

```rust
use scriptorium::{bsb, open, Bible, Error};

// Works on any Bible, built in or read from a file.
fn show(bible: &Bible) -> Result<(), Error> {
    for found in bible.lookup("John 3:16-18")? {
        println!("{} {}", found.reference(), found.verse.text);
    }
    Ok(())
}

fn main() -> Result<(), Error> {
    show(bsb())?;
    show(&open("KJV.zip")?)
}
```

| For | Call |
| --- | --- |
| A reference as written | `bible.lookup("Ps 23:1-6")` |
| A reference already parsed | `bible.lookup_reference(&reference)` |
| A verse, by book, chapter and verse number | `bible.verse(43, 3, 16)` |
| A range, which may cross chapters | `bible.range(1, (1, 31), (2, 3))` |
| A chapter | `bible.chapter(19, 23)` |
| Every verse, in order | `bible.verses()` |

Books are numbered 1 (Genesis) to 66 (Revelation); `books::by_number` and `books::by_name` turn numbers and names into books. The built-in Bible is unpacked the first time `bsb()` is called and kept after that. `cargo doc --open` shows the whole library, with examples.

## Copyright

The built-in Berean Standard Bible is in the public domain: you may use, copy and change it freely. Its publisher asks, but does not require, that it be credited, and that a changed text not carry the Berean name. The credit is in [NOTICE](NOTICE).

Bible files you open are under the copyright of their publishers, and following that copyright is your responsibility. Scriptorium reads whatever file you give it and does not police licenses. It has no built-in downloader or scraper for any translation.

## Tests

```bash
cargo test                              # small fixtures
python3 scripts/fetch-fixtures.py       # downloads the BSB and KJV test files, with sha256 checks
cargo test                              # now also runs the checks against real files
```

The real files are the BSB and KJV in all five formats. They are kept in [scriptorium-test-bibles](https://github.com/solafide-dev/scriptorium-test-bibles), which says where each came from and under what terms, and the script fetches them from there at a fixed commit. The built-in Bible is checked against the publisher's USFM and USX files among them.

The built-in Bible is made by `scripts/build-bsb.py`, which maintainers run when the publisher has a new edition. [data/bsb-source.txt](data/bsb-source.txt) records the address, date and sha256 of the file it was made from.

## License

MIT. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
