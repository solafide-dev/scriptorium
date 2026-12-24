//! Reader for CrossWire SWORD Bible modules, written from the published description of the
//! file layout (not from CrossWire's GPL library).
//!
//! A module is a `.conf` file in `mods.d/` plus data files under the `DataPath` it names:
//!
//! - zText (compressed): `<t>.bzs` block index, `<t>.bzv` verse index, `<t>.bzz` compressed
//!   blocks, where `<t>` is `ot` or `nt`. Each block index record is 12 bytes: offset in
//!   `.bzz` (u32), compressed size (u32), uncompressed size (u32), all little-endian. Each
//!   verse index record is 10 bytes: block number (u32), offset in the uncompressed block
//!   (u32), length (u16). zText4 uses 12-byte verse records with a u32 length.
//! - rawText (uncompressed): `<t>` text and `<t>.vss` verse index; each record is 6 bytes:
//!   offset (u32) and length (u16). rawText4 uses 8-byte records with a u32 length.
//!
//! Within each testament the index has one entry per slot: entry 0 is unused, entry 1 is the
//! testament introduction, then for each book a book introduction, and for each chapter a
//! chapter introduction followed by its verses. The books, their order and their verse counts are
//! those of the module's versification: see [`crate::versification`].

use std::io::Read;

use crate::books;
use crate::error::Error;
use crate::model::{clean_text, Bible, Book, Chapter, Verse};
use crate::source::{decode_text, join, Source};
use crate::versification;

use super::sword_markup::{read_entry, tag_attr, Entry, Markup};

/// A parsed `mods.d` configuration.
#[derive(Debug, Clone, Default)]
pub struct Conf {
    /// Module name (the `[...]` section).
    pub module: String,
    /// Key/value pairs, keys lowercased.
    pub values: Vec<(String, String)>,
}

impl Conf {
    /// First value for a key (case-insensitive).
    pub fn get(&self, key: &str) -> Option<&str> {
        let k = key.to_ascii_lowercase();
        self.values
            .iter()
            .find(|(kk, _)| *kk == k)
            .map(|(_, v)| v.as_str())
    }

    /// All values for a key.
    pub fn get_all(&self, key: &str) -> Vec<&str> {
        let k = key.to_ascii_lowercase();
        self.values
            .iter()
            .filter(|(kk, _)| *kk == k)
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

/// Parses a SWORD configuration file.
pub fn parse_conf(text: &str) -> Conf {
    let mut conf = Conf::default();
    // A line ending in a backslash goes on in the next.
    let text = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace("\\\n", " ");
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if conf.module.is_empty() {
                conf.module = line[1..line.len() - 1].trim().to_string();
            }
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            conf.values
                .push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    conf
}

/// Maps a SWORD versification name to the name used in metadata.
pub fn versification_label(v: &str) -> String {
    match v.trim().to_ascii_lowercase().as_str() {
        "kjv" => "KJV".into(),
        "kjva" => "KJVA".into(),
        "nrsv" => "NRSV".into(),
        "nrsva" => "NRSVA".into(),
        "vulg" => "Vulg".into(),
        "lxx" => "LXX".into(),
        "mt" => "MT".into(),
        "leningrad" => "Leningrad".into(),
        "catholic" => "Catholic".into(),
        "catholic2" => "Catholic2".into(),
        "german" => "German".into(),
        "luther" => "Luther".into(),
        "segond" => "Segond".into(),
        "synodal" => "Synodal".into(),
        "synodalprot" => "SynodalProt".into(),
        "orthodox" => "Orthodox".into(),
        "calvin" => "Calvin".into(),
        "darbyfr" => "DarbyFr".into(),
        _ => v.trim().to_string(),
    }
}

/// Decodes entries. SWORD's default encoding is Latin-1, but modules that name none are sometimes
/// UTF-8 all the same, so that is tried first.
fn decode(entries: &[Slot], encoding: Option<&str>) -> Vec<String> {
    let name = encoding.unwrap_or("").to_ascii_uppercase();
    let enc = if name.contains("LATIN") || name.contains("1252") {
        encoding_rs::WINDOWS_1252
    } else if name.contains("1251") {
        encoding_rs::WINDOWS_1251
    } else if name.contains("UTF-16") {
        encoding_rs::UTF_16LE
    } else if name.is_empty()
        && entries
            .iter()
            .any(|e| std::str::from_utf8(&e.data).is_err())
    {
        encoding_rs::WINDOWS_1252
    } else {
        encoding_rs::UTF_8
    };
    entries
        .iter()
        .map(|e| enc.decode_without_bom_handling(&e.data).0.into_owned())
        .collect()
}

/// Unpacks LZSS data: groups of eight items, each a literal byte or a copy of 3 to 18 bytes from
/// the last 4096, with a leading byte whose bits (lowest first) say which is which.
fn lzss(data: &[u8]) -> Vec<u8> {
    const SIZE: usize = 4096;
    let mut window = [b' '; SIZE];
    let mut at = SIZE - 18;
    let mut out = Vec::new();
    let mut input = data.iter().copied();
    while let Some(flags) = input.next() {
        for bit in 0..8 {
            let Some(first) = input.next() else {
                return out;
            };
            let (from, len) = if flags >> bit & 1 == 1 {
                window[at] = first;
                (at, 1)
            } else {
                let Some(second) = input.next() else {
                    return out;
                };
                let from = first as usize | (second as usize & 0xF0) << 4;
                (from, (second as usize & 0x0F) + 3)
            };
            for i in 0..len {
                let byte = window[(from + i) % SIZE];
                out.push(byte);
                window[at] = byte;
                at = (at + 1) % SIZE;
            }
        }
    }
    out
}

/// One entry of a testament.
#[derive(Default)]
struct Slot {
    /// Where the data is. Verses the source joins (`1-2`) share one place.
    place: (usize, usize, usize),
    data: Vec<u8>,
}

fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn unsupported(module: &str, message: impl Into<String>) -> Error {
    Error::UnsupportedSword {
        module: module.to_string(),
        message: message.into(),
    }
}

/// Reads every entry of one testament as raw bytes.
fn read_testament(
    src: &dyn Source,
    dir: &str,
    t: &str,
    conf: &Conf,
    four: bool,
) -> Result<Option<Vec<Slot>>, Error> {
    let module = conf.module.as_str();
    let driver = conf.get("ModDrv").unwrap_or("zText");
    let compress = conf
        .get("CompressType")
        .unwrap_or("ZIP")
        .to_ascii_uppercase();
    if driver.to_ascii_lowercase().starts_with("rawtext") {
        let vss = join(dir, &format!("{t}.vss"));
        let dat = join(dir, t);
        let (Some(idx), Some(text)) = (src.read(&vss)?, src.read(&dat)?) else {
            return Ok(None);
        };
        let out = idx
            .chunks_exact(if four { 8 } else { 6 })
            .map(|r| {
                let off = u32le(r, 0) as usize;
                let len = if four {
                    u32le(r, 4) as usize
                } else {
                    u16le(r, 4) as usize
                };
                slot(&text, 0, off, len)
            })
            .collect();
        return Ok(Some(out));
    }
    if compress == "BZIP2" || compress == "XZ" {
        return Err(unsupported(
            module,
            format!("{compress} compression is not supported (only zlib and LZSS)"),
        ));
    }
    // zlib blocks; the extension is usually b*, but some modules use c*.
    let mut found = None;
    for ext in ["b", "c"] {
        let bzv = join(dir, &format!("{t}.{ext}zv"));
        if let Some(v) = src.read(&bzv)? {
            let bzs = src
                .read(&join(dir, &format!("{t}.{ext}zs")))?
                .unwrap_or_default();
            let bzz = src
                .read(&join(dir, &format!("{t}.{ext}zz")))?
                .unwrap_or_default();
            found = Some((v, bzs, bzz));
            break;
        }
    }
    let Some((bzv, bzs, bzz)) = found else {
        return Ok(None);
    };
    let mut blocks: Vec<Vec<u8>> = Vec::new();
    for i in 0..bzs.len() / 12 {
        let off = u32le(&bzs, i * 12) as usize;
        let csize = u32le(&bzs, i * 12 + 4) as usize;
        if off > bzz.len() {
            return Err(unsupported(
                module,
                "block index points past the end of the data",
            ));
        }
        let end = (off + csize).min(bzz.len());
        let slice = &bzz[off..end];
        if compress == "LZSS" {
            blocks.push(lzss(slice));
            continue;
        }
        let mut d = flate2::read::ZlibDecoder::new(slice);
        let mut out = Vec::new();
        match d.read_to_end(&mut out) {
            Ok(_) => blocks.push(out),
            Err(_) => {
                // Some blocks are stored raw or with a different zlib wrapper; try raw deflate.
                let mut d = flate2::read::DeflateDecoder::new(slice);
                let mut out = Vec::new();
                d.read_to_end(&mut out).map_err(|e| {
                    unsupported(module, format!("cannot decompress block {i}: {e}"))
                })?;
                blocks.push(out);
            }
        }
    }
    let rec = if four { 12 } else { 10 };
    let mut out = Vec::new();
    for i in 0..bzv.len() / rec {
        let base = i * rec;
        let block = u32le(&bzv, base) as usize;
        let off = u32le(&bzv, base + 4) as usize;
        let len = if four {
            u32le(&bzv, base + 8) as usize
        } else {
            u16le(&bzv, base + 8) as usize
        };
        out.push(match blocks.get(block) {
            Some(b) => slot(b, block, off, len),
            None => Slot::default(),
        });
    }
    Ok(Some(out))
}

/// Cuts one entry out of its block.
fn slot(text: &[u8], block: usize, off: usize, len: usize) -> Slot {
    let start = off.min(text.len());
    let end = off.saturating_add(len).min(text.len());
    Slot {
        place: (block, off, len),
        data: text[start..end].to_vec(),
    }
}

fn tags<'a>(s: &'a str, name: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let open = format!("<{name}");
    let mut rest = s;
    while let Some(i) = rest.find(&open) {
        let after = &rest[i + open.len()..];
        if after.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/') {
            let end = after.find('>').unwrap_or(after.len());
            out.push(&after[..end]);
        }
        rest = after;
    }
    out
}

/// OSIS book id started by an entry, if it is a book introduction.
fn book_start(entry: &str) -> Option<String> {
    for tag in tags(entry, "div") {
        if tag_attr(tag, "type") == Some("book") && tag_attr(tag, "sID").is_some() {
            if let Some(id) = tag_attr(tag, "osisID") {
                return Some(id.to_string());
            }
        }
    }
    None
}

/// OSIS chapter id started by an entry, if it is a chapter introduction.
fn chapter_start(entry: &str) -> Option<String> {
    for tag in tags(entry, "chapter") {
        if tag_attr(tag, "eID").is_some() && tag_attr(tag, "sID").is_none() {
            continue;
        }
        if let Some(id) = tag_attr(tag, "osisID").or_else(|| tag_attr(tag, "osisRef")) {
            return Some(id.to_string());
        }
        if let Some(n) = tag_attr(tag, "n") {
            return Some(format!(".{n}"));
        }
        return Some(String::new());
    }
    None
}

/// Reads a SWORD module whose `.conf` is at `conf_path` inside `src`.
pub fn read_sword(src: &dyn Source, conf_path: &str) -> Result<Bible, Error> {
    let conf_bytes = src
        .read(conf_path)?
        .ok_or_else(|| unsupported(conf_path, "configuration file not found"))?;
    let conf = parse_conf(&decode_text(&conf_bytes));
    let module = conf.module.clone();
    // An empty CipherKey= means the text is locked and the key has not been filled in.
    if conf.get("CipherKey").is_some() {
        return Err(Error::LockedModule(module.clone()));
    }
    let driver = conf.get("ModDrv").unwrap_or("").to_string();
    if !(driver.eq_ignore_ascii_case("zText")
        || driver.eq_ignore_ascii_case("zText4")
        || driver.eq_ignore_ascii_case("rawText")
        || driver.eq_ignore_ascii_case("rawText4"))
    {
        return Err(unsupported(
            &module,
            format!("module driver {driver} is not a Bible text driver (zText, zText4, rawText, rawText4)"),
        ));
    }
    let four = driver.ends_with('4');

    // DataPath is relative to the module root, which holds mods.d.
    let conf_dir = conf_path
        .rsplit_once('/')
        .map(|(d, _)| d.to_string())
        .unwrap_or_default();
    let root = conf_dir
        .rsplit_once('/')
        .map(|(d, _)| d.to_string())
        .unwrap_or_default();
    let data_path = conf.get("DataPath").unwrap_or("./").replace('\\', "/");
    let data_path = data_path
        .trim_start_matches("./")
        .trim_matches('/')
        .to_string();
    let dir = join(&root, &data_path);

    let mut bible = Bible {
        format: "sword".into(),
        ..Default::default()
    };
    bible.metadata.name = conf.get("Description").map(decode_conf);
    bible.metadata.abbreviation = conf
        .get("Abbreviation")
        .map(|s| s.to_string())
        .or_else(|| Some(module.clone()));
    bible.metadata.language = conf.get("Lang").map(|s| s.to_string());
    let mut rights: Vec<String> = Vec::new();
    for k in [
        "Copyright",
        "DistributionLicense",
        "CopyrightNotes",
        "DistributionNotes",
    ] {
        if let Some(v) = conf.get(k) {
            let v = decode_conf(v);
            if !v.is_empty() && !rights.contains(&v) {
                rights.push(v);
            }
        }
    }
    if !rights.is_empty() {
        bible.metadata.copyright = Some(rights.join(" | "));
    }
    let vers = conf.get("Versification").unwrap_or("KJV").to_string();
    bible.metadata.versification = Some(versification_label(&vers));

    let source_type = conf.get("SourceType").unwrap_or("").to_ascii_lowercase();

    let mut any = false;
    for t in ["ot", "nt"] {
        let Some(entries) = read_testament(src, &dir, t, &conf, four)? else {
            continue;
        };
        if entries.iter().all(|e| e.data.is_empty()) {
            // A module of one testament often has empty files for the other.
            continue;
        }
        any = true;
        let texts = decode(&entries, conf.get("Encoding"));
        let has_markers = texts.iter().any(|e| book_start(e).is_some());
        let markup = match source_type.as_str() {
            "osis" => Markup::Osis,
            "gbf" => Markup::Gbf,
            // Some modules leave SourceType out.
            "" if has_markers => Markup::Osis,
            _ => Markup::Thml,
        };
        let layout = versification::slots(&vers, t).filter(|l| {
            // Every entry with text must have a known place, or the layout is not the right one.
            let lost = entries
                .iter()
                .enumerate()
                .filter(|(i, e)| {
                    !e.data.is_empty()
                        && matches!(l.get(*i), None | Some(versification::Slot::Unknown))
                })
                .count();
            if lost > 0 && !has_markers {
                bible.warn(format!(
                    "{lost} entries are outside the known {vers} versification and were left out"
                ));
            }
            lost == 0 || !has_markers
        });
        if let Some(layout) = layout {
            walk_layout(&entries, &texts, &layout, markup, &mut bible);
        } else if has_markers {
            walk_osis(&texts, &mut bible);
        } else {
            return Err(unsupported(
                &module,
                format!(
                    "versification {vers} is not known, and the text does not mark its chapters"
                ),
            ));
        }
    }
    if !any {
        return Err(unsupported(
            &module,
            format!(
                "no Bible text found under {}",
                if dir.is_empty() { "." } else { &dir }
            ),
        ));
    }
    bible.normalize();
    Ok(bible)
}

fn decode_conf(v: &str) -> String {
    clean_text(&v.replace("\\par", " "))
}

fn push_book(bible: &mut Bible, osis: &str) {
    let info = books::by_osis(osis);
    bible.books.push(Book {
        code: info
            .map(|i| i.code.to_string())
            .unwrap_or_else(|| osis.to_string()),
        name: info
            .map(|i| i.name.to_string())
            .unwrap_or_else(|| osis.to_string()),
        chapters: Vec::new(),
    });
}

fn walk_osis(entries: &[String], bible: &mut Bible) {
    let mut chapter_headings: Vec<String> = Vec::new();
    let mut verse_no = 0u16;
    let mut in_chapter = false;
    for entry in entries.iter().skip(2) {
        if let Some(id) = book_start(entry) {
            push_book(bible, &id);
            in_chapter = false;
            chapter_headings.clear();
            continue;
        }
        if bible.books.is_empty() {
            // Entries before the first book (testament introduction).
            continue;
        }
        if let Some(id) = chapter_start(entry) {
            let n = id
                .rsplit('.')
                .next()
                .and_then(|n| n.trim().parse::<u16>().ok())
                .unwrap_or_else(|| {
                    bible
                        .books
                        .last()
                        .map(|b| b.chapters.len() as u16 + 1)
                        .unwrap_or(1)
                });
            chapter_headings = read_entry(entry, Markup::Osis).headings;
            bible.books.last_mut().unwrap().chapters.push(Chapter {
                number: n,
                headings: std::mem::take(&mut chapter_headings),
                verses: Vec::new(),
            });
            verse_no = 0;
            in_chapter = true;
            continue;
        }
        if !in_chapter {
            // Single-chapter books may lack a chapter introduction.
            let b = bible.books.last_mut().unwrap();
            if b.chapters.is_empty() {
                b.chapters.push(Chapter {
                    number: 1,
                    ..Default::default()
                });
            }
            in_chapter = true;
            verse_no = b
                .chapters
                .last()
                .map(|c| c.verses.len() as u16)
                .unwrap_or(0);
        }
        verse_no += 1;
        let v = verse(verse_no, read_entry(entry, Markup::Osis));
        let b = bible.books.last_mut().unwrap();
        b.chapters.last_mut().unwrap().verses.push(v);
    }
}

/// Places entries by the versification's layout.
fn walk_layout(
    entries: &[Slot],
    texts: &[String],
    layout: &[versification::Slot],
    markup: Markup,
    bible: &mut Bible,
) {
    let mut last_place = None;
    for ((entry, text), slot) in entries.iter().zip(texts).zip(layout) {
        match *slot {
            versification::Slot::Front | versification::Slot::Unknown => {}
            versification::Slot::Book(osis) => push_book(bible, osis),
            versification::Slot::Chapter(_, number) => {
                last_place = None;
                let mut intro = read_entry(text, markup);
                if !intro.text.is_empty() {
                    // A summary of the chapter.
                    intro.headings.push(intro.text);
                }
                if let Some(b) = bible.books.last_mut() {
                    b.chapters.push(Chapter {
                        number,
                        headings: intro.headings,
                        verses: Vec::new(),
                    });
                }
            }
            versification::Slot::Verse(_, _, number) => {
                let Some(chapter) = bible.books.last_mut().and_then(|b| b.chapters.last_mut())
                else {
                    continue;
                };
                if entry.data.is_empty() {
                    last_place = None;
                    continue;
                }
                // Verses the source joins are stored once and pointed to from each number.
                if last_place == Some(entry.place) {
                    if let Some(v) = chapter.verses.last_mut() {
                        v.end_number = Some(number);
                        continue;
                    }
                }
                last_place = Some(entry.place);
                chapter.verses.push(verse(number, read_entry(text, markup)));
            }
        }
    }
}

fn verse(number: u16, entry: Entry) -> Verse {
    Verse {
        number,
        end_number: None,
        text: entry.text,
        headings: entry.headings,
        notes: entry.notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks_lzss() {
        // Eight literals, then a copy of 6 bytes from where the first was written (4078).
        let mut data = vec![0xFF];
        data.extend(b"In the b");
        data.extend([0b0000_0010, 0xEE, 0xF3, b'!']);
        assert_eq!(lzss(&data), b"In the bIn the!");
    }

    #[test]
    fn conf_continuation_lines() {
        let c = parse_conf("[X]\nAbout=one \\\ntwo\nLang=en\n");
        assert_eq!(c.get("About"), Some("one  two"));
        assert_eq!(c.get("lang"), Some("en"));
    }
}
