//! The built-in Berean Standard Bible, and finding verses by number in it and in a file.
#![cfg(feature = "bsb")]

use std::path::Path;

use scriptorium::{books, bsb, open, parse_reference, Bible, Error};

fn test_data(rel: &str) -> Option<Bible> {
    let root = std::env::var_os("SCRIPTORIUM_TEST_DATA")
        .map(Into::into)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("test-data"));
    if !root.is_dir() {
        eprintln!(
            "skipping: {} not found (run scripts/fetch-fixtures.py)",
            root.display()
        );
        return None;
    }
    Some(open(root.join(rel)).unwrap())
}

#[test]
fn is_whole() {
    let b = bsb();
    assert!(std::ptr::eq(b, bsb()), "loaded once");
    assert_eq!(b.warnings, [""; 0]);
    assert_eq!(b.metadata.abbreviation.as_deref(), Some("BSB"));
    let numbers: Vec<_> = b
        .books
        .iter()
        .map(|b| books::by_code(&b.code).unwrap().number())
        .collect();
    assert_eq!(numbers, (1..=66).map(Some).collect::<Vec<_>>());
    assert_eq!(b.verse_count(), 31_086);
    assert_eq!(b.verses().count(), 31_086);
    // No markup is left in the text, and no verse is empty.
    for f in b.verses() {
        let text = &f.verse.text;
        assert!(
            !text.is_empty() && !text.contains(['\\', '|', '*']),
            "{}: {text}",
            f.reference()
        );
    }
}

/// The publisher's USFM, read by the USFM reader: everything is the same, headings and notes too.
#[test]
fn equals_the_usfm_file() {
    let Some(file) = test_data("bsb/usfm/bsb_usfm.zip") else {
        return;
    };
    assert_eq!(bsb().format, file.format);
    assert!(bsb().books == file.books, "the books differ");
}

/// The publisher's USX, a different file read by a different reader: every verse is the same.
#[test]
fn verses_equal_the_usx_file() {
    let Some(file) = test_data("bsb/usx/bsb_usx.zip") else {
        return;
    };
    let mut theirs = file.verses();
    for ours in bsb().verses() {
        let theirs = theirs.next().expect("a verse is missing from the file");
        assert_eq!(ours.reference(), theirs.reference());
        assert_eq!(ours.verse.text, theirs.verse.text, "{}", ours.reference());
    }
    assert!(theirs.next().is_none(), "the file has more verses");
}

#[test]
fn every_way_of_asking_agrees() {
    let b = bsb();
    let by_text = b.lookup("John 3:16-18").unwrap();
    let by_reference = b
        .lookup_reference(&parse_reference("Jn 3:16-18").unwrap())
        .unwrap();
    let by_number = b.range(43, (3, 16), (3, 18)).unwrap();
    assert_eq!(by_text, by_reference);
    assert_eq!(by_text, by_number);
    assert_eq!(by_text.len(), 3);
    assert_eq!(by_text[0].verse, b.verse(43, 3, 16).unwrap());
    assert_eq!(by_text[0].book_number(), Some(43));
    assert_eq!(b.chapter(43, 3).unwrap().verses.len(), 36);
    assert_eq!(b.range(65, (1, 1), (1, 25)).unwrap().len(), 25);
    // Every verse finds itself.
    for f in b.verses().step_by(97) {
        let found = b.lookup(&f.reference().to_string()).unwrap();
        assert_eq!(found, [f]);
    }
}

#[test]
fn what_is_not_there() {
    let b = bsb();
    assert!(b.verse(43, 3, 99).is_none());
    assert!(b.verse(43, 99, 1).is_none());
    assert!(b.verse(0, 1, 1).is_none());
    assert!(b.verse(67, 1, 1).is_none());
    // A verse the BSB leaves out, alone and inside a range.
    assert!(b.verse(40, 17, 21).is_none());
    assert_eq!(b.range(40, (17, 20), (17, 22)).unwrap().len(), 2);
    for (book, from, to) in [
        (0, (1, 1), (1, 2)),
        (67, (1, 1), (1, 2)),
        (40, (17, 21), (17, 21)),
        (43, (3, 18), (3, 16)),
        (43, (4, 1), (3, 1)),
    ] {
        assert!(matches!(b.range(book, from, to), Err(Error::NotFound(_))));
    }
}

/// The same calls on a church's file, here one with a single book and with joined verses.
#[test]
fn a_file_takes_the_same_calls() {
    let b = open(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/usfm")).unwrap();
    assert_eq!(
        b.verse(43, 3, 16).unwrap().text,
        bsb().verse(43, 3, 16).unwrap().text
    );
    assert!(b.verse(1, 1, 1).is_none());
    assert_eq!(b.verses().count(), b.verse_count());
    let joined = b.range(43, (4, 2), (4, 2)).unwrap();
    assert_eq!(joined[0].reference().to_string(), "John 4:1-2");
    assert_eq!(joined[0].verse, b.verse(43, 4, 2).unwrap());
}
