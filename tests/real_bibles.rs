//! Integration tests on the real BSB and KJV files in all five formats.
//! The files are not committed; `scripts/fetch-fixtures.py` downloads them into `test-data/`
//! from the scriptorium-test-bibles repository.
//! Without `test-data/`, these tests print a note and pass.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use scriptorium::{open, Bible};

fn data_dir() -> PathBuf {
    std::env::var_os("SCRIPTORIUM_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("test-data"))
}

/// (translation, format, path under test-data)
const FILES: &[(&str, &str, &str)] = &[
    ("bsb", "usfm", "bsb/usfm/bsb_usfm.zip"),
    ("bsb", "usx", "bsb/usx/bsb_usx.zip"),
    ("bsb", "sword", "bsb/sword/BSB.zip"),
    ("bsb", "osis", "bsb/osis/bsb_osis.zip"),
    ("bsb", "zefania", "bsb/zefania/bsb_zefania.zip"),
    ("kjv", "usfm", "kjv/usfm/eng-kjv2006_usfm.zip"),
    ("kjv", "sword", "kjv/sword/KJV.zip"),
    ("kjv", "osis", "kjv/osis/kjv.osis.xml"),
    ("kjv", "zefania", "kjv/zefania/kjv_zefania.zip"),
    ("kjv", "usx", "kjv/usx/kjv_usx.zip"),
];

fn verse_map(b: &Bible) -> BTreeMap<(String, u16, u16), String> {
    let mut m = BTreeMap::new();
    for bk in &b.books {
        for ch in &bk.chapters {
            for v in &ch.verses {
                m.insert((bk.code.clone(), ch.number, v.number), v.text.clone());
            }
        }
    }
    m
}

/// Letters and digits only, lowercased, so punctuation, spacing, dashes and quotes do not count.
fn loose(t: &str) -> String {
    t.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

#[test]
fn real_bibles_agree_across_formats() {
    let root = data_dir();
    if !root.is_dir() {
        eprintln!(
            "skipping: {} not found (run scripts/fetch-fixtures.py)",
            root.display()
        );
        return;
    }
    for tr in ["bsb", "kjv"] {
        let mut loaded: Vec<(&str, Bible)> = Vec::new();
        for (t, fmt, rel) in FILES {
            if *t != tr {
                continue;
            }
            let p = root.join(rel);
            assert!(p.exists(), "missing {}", p.display());
            let b = open(&p).unwrap_or_else(|e| panic!("{tr} {fmt}: {e}"));
            assert_eq!(b.format, *fmt, "{tr} {fmt}: detected format");
            assert_eq!(b.books.len(), 66, "{tr} {fmt}: book count");
            let expected = if tr == "bsb" { 31_086 } else { 31_102 };
            assert_eq!(b.verse_count(), expected, "{tr} {fmt}: verse count");
            let j = b.lookup("John 3:16").unwrap();
            assert_eq!(j.len(), 1);
            if tr == "bsb" {
                assert_eq!(j[0].verse.text, "For God so loved the world that He gave His one and only Son, that everyone who believes in Him shall not perish but have eternal life.", "bsb {fmt}");
            } else {
                assert_eq!(j[0].verse.text, "For God so loved the world, that he gave his only begotten Son, that whosoever believeth in him should not perish, but have everlasting life.", "kjv {fmt}");
            }
            // A psalm's title is a heading, of the psalm or of its first verse, in every format.
            let psalm = b.book("PSA").unwrap().chapter(3).unwrap();
            let titles = psalm.headings.iter().chain(&psalm.verses[0].headings);
            assert_eq!(
                titles.filter(|h| h.starts_with("A Psalm of David")).count(),
                1,
                "{tr} {fmt}: title of Psalm 3"
            );
            assert!(
                !psalm.verses[0].text.contains("Absalom"),
                "{tr} {fmt}: title of Psalm 3 in its text"
            );
            loaded.push((fmt, b));
        }
        // Same verse set in every format.
        let maps: Vec<(&str, BTreeMap<(String, u16, u16), String>)> =
            loaded.iter().map(|(f, b)| (*f, verse_map(b))).collect();
        let (base_fmt, base) = &maps[0];
        for (fmt, m) in &maps[1..] {
            assert_eq!(
                base.keys().collect::<Vec<_>>(),
                m.keys().collect::<Vec<_>>(),
                "{tr}: {base_fmt} and {fmt} have different verse sets"
            );
            // Text: most verses must agree once punctuation spacing is ignored. The rest are
            // source differences (poetry lines split across verses, edition wording, added
            // subscripts), so allow a small share.
            let diff = base
                .iter()
                .filter(|(k, v)| loose(v) != loose(&m[*k]))
                .count();
            let share = diff as f64 / base.len() as f64;
            eprintln!(
                "{tr}: {base_fmt} vs {fmt}: {diff} of {} verses differ ({:.1}%)",
                base.len(),
                share * 100.0
            );
            assert!(
                share < 0.02,
                "{tr}: {base_fmt} vs {fmt}: {diff} verses differ"
            );
        }
    }
}
