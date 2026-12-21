//! Small hand-made fixtures: every XML/USFM reader, detection, lookup and locked SWORD modules.

use std::path::{Path, PathBuf};

use scriptorium::{detect, open, Error, Format};

fn fx(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn verse(b: &scriptorium::Bible, book: &str, ch: u16, v: u16) -> String {
    b.book(book)
        .and_then(|bk| bk.chapter(ch))
        .and_then(|c| c.verse(v))
        .map(|x| x.text.clone())
        .unwrap_or_default()
}

const J316: &str = "For God so loved the world that He gave His one and only Son, that everyone who believes in Him shall not perish but have eternal life.";

#[test]
fn detects_each_fixture_format() {
    assert_eq!(detect(fx("usfm")).unwrap(), Format::Usfm);
    assert_eq!(detect(fx("john.usx")).unwrap(), Format::Usx);
    assert_eq!(detect(fx("john.osis.xml")).unwrap(), Format::Osis);
    assert_eq!(detect(fx("john.zefania.xml")).unwrap(), Format::Zefania);
    // A locked module is still recognised as SWORD; opening it reports the lock.
    assert!(matches!(
        detect(fx("locked-sword")),
        Err(Error::LockedModule(_))
    ));
}

#[test]
fn usfm_fixture() {
    let b = open(fx("usfm")).unwrap();
    assert_eq!(b.format, "usfm");
    assert_eq!(b.books.len(), 1);
    assert_eq!(b.books[0].code, "JHN");
    assert_eq!(verse(&b, "JHN", 3, 16), J316);
    let v17 = verse(&b, "JHN", 3, 17);
    assert!(v17.starts_with("For God did not send"));
    let ch4 = b.book("JHN").unwrap().chapter(4).unwrap();
    assert_eq!(ch4.verses[0].end_number, Some(2));
    let v16 = b
        .book("JHN")
        .unwrap()
        .chapter(3)
        .unwrap()
        .verse(16)
        .unwrap();
    assert_eq!(v16.notes.len(), 1);
}

#[test]
fn xml_fixtures_agree() {
    for name in ["john.usx", "john.osis.xml", "john.zefania.xml"] {
        let b = open(fx(name)).unwrap();
        assert_eq!(b.books.len(), 1, "{name}");
        assert_eq!(b.books[0].code, "JHN", "{name}");
        assert_eq!(verse(&b, "JHN", 3, 16), J316, "{name}");
    }
}

#[test]
fn lookup_references() {
    let b = open(fx("usfm")).unwrap();
    let found = b.lookup("John 3:16").unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].verse.text, J316);
    assert_eq!(b.lookup("Jn 3:16-17").unwrap().len(), 2);
    assert_eq!(b.lookup("John 3").unwrap().len(), 3);
    assert!(b.lookup("Notabook 1:1").is_err());
}

#[test]
fn locked_sword_module_is_reported() {
    match open(fx("locked-sword")) {
        Err(Error::LockedModule(_)) => {}
        other => panic!("expected LockedModule, got {other:?}"),
    }
}
