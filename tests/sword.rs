//! SWORD modules built here, small but laid out as real ones are.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use scriptorium::versification::{slots, Slot};
use scriptorium::{open, Bible, Error};

struct Module {
    root: PathBuf,
    conf: String,
}

impl Module {
    fn new(name: &str, conf: &str) -> Module {
        let root = std::env::temp_dir().join(format!("scriptorium-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("mods.d")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        let conf = format!("[{name}]\nDataPath=./data/\n{conf}\n");
        Module { root, conf }
    }

    fn write(&self, file: &str, data: &[u8]) {
        fs::write(self.root.join("data").join(file), data).unwrap();
    }

    /// Writes a rawText or rawText4 testament. `text` gives each slot's index and entry; a slot
    /// with the same entry text as the one before it points to the same place.
    fn raw(&self, t: &str, count: usize, wide: bool, text: &[(usize, &[u8])]) {
        let (mut data, mut index) = (Vec::new(), Vec::new());
        let mut last: Option<(&[u8], u32)> = None;
        for i in 0..count {
            let entry = text.iter().find(|(j, _)| *j == i).map(|(_, e)| *e);
            let (off, len) = match entry {
                None => (0, 0),
                Some(e) => {
                    let off = match last {
                        Some((l, off)) if l == e => off,
                        _ => {
                            data.extend(e);
                            (data.len() - e.len()) as u32
                        }
                    };
                    last = Some((e, off));
                    (off, e.len() as u32)
                }
            };
            index.extend(off.to_le_bytes());
            if wide {
                index.extend(len.to_le_bytes());
            } else {
                index.extend((len as u16).to_le_bytes());
            }
        }
        self.write(t, &data);
        self.write(&format!("{t}.vss"), &index);
    }

    fn open(&self) -> Result<Bible, Error> {
        fs::write(self.root.join("mods.d/test.conf"), &self.conf).unwrap();
        open(&self.root)
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn at(versification: &str, t: &str, slot: Slot) -> usize {
    let layout = slots(versification, t).unwrap();
    layout.iter().position(|s| *s == slot).unwrap()
}

fn text(b: &Bible, reference: &str) -> String {
    b.lookup(reference).unwrap()[0].verse.text.clone()
}

#[test]
fn places_verses_by_versification() {
    // Hebrew chapters: what English Bibles call Joel 2:28 is Joel 3:1.
    let m = Module::new("mt", "ModDrv=RawText\nVersification=MT\nSourceType=OSIS");
    let i = at("MT", "ot", Slot::Verse("Joel", 3, 1));
    m.raw("ot", i + 1, false, &[(i, b"And afterward")]);
    // The other testament is there but empty.
    m.raw("nt", 1, false, &[]);
    let b = m.open().unwrap();
    assert_eq!(text(&b, "Joel 3:1"), "And afterward");
    assert_eq!(b.verse_count(), 1);
}

#[test]
fn joined_verses_and_introductions() {
    let m = Module::new("joined", "ModDrv=RawText4\nSourceType=GBF");
    let i = at("KJV", "nt", Slot::Verse("Matt", 1, 1));
    m.raw(
        "nt",
        i + 4,
        true,
        &[
            (i - 1, b"What the chapter says."),
            (i, b"One <FI>and<Fi> two.<CM>"),
            (i + 1, b"One <FI>and<Fi> two.<CM>"),
            // Latin-1, which is what a module that names no encoding is in.
            (i + 2, b"Caf\xe9"),
        ],
    );
    let b = m.open().unwrap();
    let chapter = &b.books[0].chapters[0];
    assert_eq!(chapter.headings, ["What the chapter says."]);
    assert_eq!(chapter.verses.len(), 2);
    assert_eq!(chapter.verses[0].text, "One and two.");
    assert_eq!(chapter.verses[0].end_number, Some(2));
    assert_eq!(text(&b, "Matt 1:3"), "Café");
}

#[test]
fn lzss_module() {
    let m = Module::new(
        "lzss",
        "ModDrv=zText\nCompressType=LZSS\nEncoding=UTF-8\nVersification=NRSV",
    );
    let i = at("NRSV", "nt", Slot::Verse("Rev", 12, 18));
    // Every item a literal.
    let entry = "stood on the sand".as_bytes();
    let mut packed = Vec::new();
    for group in entry.chunks(8) {
        packed.push(0xFF);
        packed.extend(group);
    }
    let mut blocks = Vec::new();
    for n in [0, packed.len() as u32, entry.len() as u32] {
        blocks.extend(n.to_le_bytes());
    }
    let mut index = vec![0; i * 10];
    index.write_all(&0u32.to_le_bytes()).unwrap();
    index.write_all(&0u32.to_le_bytes()).unwrap();
    index
        .write_all(&(entry.len() as u16).to_le_bytes())
        .unwrap();
    m.write("nt.bzz", &packed);
    m.write("nt.bzs", &blocks);
    m.write("nt.bzv", &index);
    assert_eq!(text(&m.open().unwrap(), "Rev 12:18"), "stood on the sand");
}

#[test]
fn what_cannot_be_read_is_an_error() {
    // Not known, and nothing in the text says where its chapters are: do not guess.
    let m = Module::new("unknown", "ModDrv=RawText\nVersification=Other");
    m.raw("nt", 10, false, &[(4, b"text")]);
    assert!(matches!(m.open(), Err(Error::UnsupportedSword { .. })));
    // The key is there to be filled in: the text is locked.
    let m = Module::new("locked", "ModDrv=RawText\nCipherKey=");
    m.raw("nt", 10, false, &[(4, b"\x01\x02")]);
    assert!(matches!(m.open(), Err(Error::LockedModule(_))));
}
