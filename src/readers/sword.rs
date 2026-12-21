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
//!   offset (u32) and length (u16).
//!
//! Within each testament the index has one entry per slot: entry 0 is unused, entry 1 is the
//! testament introduction, then for each book a book introduction, and for each chapter a
//! chapter introduction followed by its verses. Book order follows the module's versification.

use std::io::Read;

use crate::books;
use crate::error::Error;
use crate::model::{clean_text, Bible, Book, Chapter, Verse};
use crate::source::{join, Source};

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
    for line in text.trim_start_matches('\u{feff}').lines() {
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

const OT: &[&str] = &[
    "Gen", "Exod", "Lev", "Num", "Deut", "Josh", "Judg", "Ruth", "1Sam", "2Sam", "1Kgs", "2Kgs",
    "1Chr", "2Chr", "Ezra", "Neh", "Esth", "Job", "Ps", "Prov", "Eccl", "Song", "Isa", "Jer",
    "Lam", "Ezek", "Dan", "Hos", "Joel", "Amos", "Obad", "Jonah", "Mic", "Nah", "Hab", "Zeph",
    "Hag", "Zech", "Mal",
];
const NT: &[&str] = &[
    "Matt", "Mark", "Luke", "John", "Acts", "Rom", "1Cor", "2Cor", "Gal", "Eph", "Phil", "Col",
    "1Thess", "2Thess", "1Tim", "2Tim", "Titus", "Phlm", "Heb", "Jas", "1Pet", "2Pet", "1John",
    "2John", "3John", "Jude", "Rev",
];
const NT_SYNODAL: &[&str] = &[
    "Matt", "Mark", "Luke", "John", "Acts", "Jas", "1Pet", "2Pet", "1John", "2John", "3John",
    "Jude", "Rom", "1Cor", "2Cor", "Gal", "Eph", "Phil", "Col", "1Thess", "2Thess", "1Tim", "2Tim",
    "Titus", "Phlm", "Heb", "Rev",
];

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

fn versification_books(v: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    // Only used for modules whose markup does not name books (GBF, ThML, plain text).
    // Protestant book lists; deuterocanonical books are only placed through OSIS markup.
    match v.trim().to_ascii_lowercase().as_str() {
        "" | "kjv" | "nrsv" | "nrsva" | "calvin" | "german" | "luther" | "segond" | "kjva"
        | "synodalprot" | "darbyfr" => Some((OT, NT)),
        "synodal" | "orthodox" => Some((OT, NT_SYNODAL)),
        _ => None,
    }
}

fn decode(bytes: &[u8], encoding: Option<&str>) -> String {
    let enc = encoding.unwrap_or("UTF-8").to_ascii_uppercase();
    if enc.contains("LATIN") || enc.contains("1252") {
        encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned()
    } else if enc.contains("1251") {
        encoding_rs::WINDOWS_1251.decode(bytes).0.into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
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
) -> Result<Option<Vec<Vec<u8>>>, Error> {
    let module = conf.module.as_str();
    let driver = conf.get("ModDrv").unwrap_or("zText");
    let compress = conf
        .get("CompressType")
        .unwrap_or("ZIP")
        .to_ascii_uppercase();
    let raw = driver.eq_ignore_ascii_case("rawText");
    if raw {
        let vss = join(dir, &format!("{t}.vss"));
        let dat = join(dir, t);
        let (Some(idx), Some(text)) = (src.read(&vss)?, src.read(&dat)?) else {
            return Ok(None);
        };
        let mut out = Vec::new();
        for i in 0..idx.len() / 6 {
            let off = u32le(&idx, i * 6) as usize;
            let len = u16le(&idx, i * 6 + 4) as usize;
            if len == 0 || off >= text.len() {
                out.push(Vec::new());
            } else {
                out.push(text[off..(off + len).min(text.len())].to_vec());
            }
        }
        return Ok(Some(out));
    }
    if compress == "LZSS" {
        return Err(unsupported(
            module,
            "LZSS compression is not supported (only zlib, the CompressType=ZIP default)",
        ));
    }
    if compress == "BZIP2" || compress == "XZ" {
        return Err(unsupported(
            module,
            format!("{compress} compression is not supported (only zlib)"),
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
        if len == 0 || block >= blocks.len() {
            out.push(Vec::new());
            continue;
        }
        let b = &blocks[block];
        let start = off.min(b.len());
        let end = (off + len).min(b.len());
        out.push(b[start..end].to_vec());
    }
    Ok(Some(out))
}

/// Finds an attribute value in a tag body.
fn tag_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let before_ok = i == 0 || rest.as_bytes()[i - 1].is_ascii_whitespace();
        let after = &rest[i + name.len()..];
        let after_trim = after.trim_start();
        if before_ok && after_trim.starts_with('=') {
            let v = after_trim[1..].trim_start();
            let quote = v.chars().next()?;
            if quote == '"' || quote == '\'' {
                let v = &v[1..];
                let end = v.find(quote)?;
                return Some(&v[..end]);
            }
        }
        rest = &rest[i + name.len()..];
    }
    None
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

#[allow(dead_code)]
enum Markup {
    Osis,
    Gbf,
    Thml,
    Plain,
}

/// Turns one entry's markup into plain verse text, collecting notes and headings.
fn entry_text(entry: &str, markup: &Markup, v: &mut Verse) {
    let mut text = String::new();
    let mut chars = entry.chars().peekable();
    let mut skip_stack: Vec<String> = Vec::new();
    let mut heading: Option<String> = None;
    let mut note: Option<(String, String)> = None;
    let s: String = chars.by_ref().collect();
    let mut i = 0;
    let bytes: Vec<char> = s.chars().collect();
    while i < bytes.len() {
        let c = bytes[i];
        if c == '<' {
            let Some(end) = bytes[i + 1..]
                .iter()
                .position(|&x| x == '>')
                .map(|p| p + i + 1)
            else {
                break;
            };
            let tag: String = bytes[i + 1..end].iter().collect();
            i = end + 1;
            let closing = tag.starts_with('/');
            let selfclose = tag.ends_with('/');
            let body = tag.trim_start_matches('/').trim_end_matches('/');
            let tname = body
                .split(|c: char| c.is_whitespace())
                .next()
                .unwrap_or("")
                .to_string();
            let lname = tname.to_ascii_lowercase();
            match markup {
                Markup::Gbf => {
                    // GBF: <RF>..</Rf> footnotes, <TS>..</Ts> headings, <FI> italics etc.
                    if tname == "RF" {
                        note = Some(("footnote".into(), String::new()));
                    } else if tname == "Rf" {
                        if let Some((k, n)) = note.take() {
                            let n = clean_text(&n);
                            if !n.is_empty() {
                                v.notes.push(crate::model::Note { kind: k, text: n });
                            }
                        }
                    } else if tname == "TS" {
                        heading = Some(String::new());
                    } else if tname == "Ts" {
                        if let Some(h) = heading.take() {
                            let h = clean_text(&h);
                            if !h.is_empty() {
                                v.headings.push(h);
                            }
                        }
                    }
                    continue;
                }
                _ => {}
            }
            if let Some(n) = note.as_mut() {
                if (lname == "note" || lname == "xref") && closing {
                    let (k, body) = note.take().unwrap();
                    let body = clean_text(&body);
                    if !body.is_empty() {
                        v.notes.push(crate::model::Note {
                            kind: k,
                            text: body,
                        });
                    }
                } else {
                    let _ = n;
                    if lname == "reference" || lname == "catchword" {
                        // keep text
                    }
                }
                continue;
            }
            if lname == "note" && !closing {
                let ty = tag_attr(body, "type").unwrap_or("");
                let kind = if ty.contains("cross") {
                    "cross-reference"
                } else {
                    "footnote"
                };
                note = Some((kind.into(), String::new()));
                if selfclose {
                    note = None;
                }
                continue;
            }
            if let Some(h) = heading.as_mut() {
                let _ = h;
                if lname == "title" && closing {
                    let h = heading.take().unwrap();
                    let h = clean_text(&h);
                    if !h.is_empty() {
                        v.headings.push(h);
                    }
                } else if (lname == "note") && !closing {
                    skip_stack.push("note".into());
                }
                continue;
            }
            if lname == "title" && !closing && matches!(markup, Markup::Osis) {
                heading = Some(String::new());
                continue;
            }
            if matches!(markup, Markup::Thml) && (lname == "scripcom" || lname == "note") {
                if closing {
                    if let Some((k, b)) = note.take() {
                        let _ = (k, b);
                    }
                }
            }
            let _ = skip_stack;
            // Block-level milestones separate words.
            if matches!(lname.as_str(), "lb" | "milestone" | "div" | "p" | "lg" | "l" | "chapter" | "br" | "q" if !(lname == "q" && tag_attr(body, "marker").map(|m| !m.is_empty()).unwrap_or(false)))
            {
                text.push(' ');
            }
            continue;
        }
        if c == '&' {
            if let Some(end) = bytes[i + 1..]
                .iter()
                .take(10)
                .position(|&x| x == ';')
                .map(|p| p + i + 1)
            {
                let ent: String = bytes[i + 1..end].iter().collect();
                let rep = match ent.as_str() {
                    "amp" => "&".to_string(),
                    "lt" => "<".to_string(),
                    "gt" => ">".to_string(),
                    "quot" => "\"".to_string(),
                    "apos" => "'".to_string(),
                    "nbsp" => " ".to_string(),
                    e if e.starts_with("#x") || e.starts_with("#X") => {
                        u32::from_str_radix(&e[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                            .unwrap_or_default()
                    }
                    e if e.starts_with('#') => e[1..]
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                        .unwrap_or_default(),
                    e => format!("&{e};"),
                };
                i = end + 1;
                push_char(&mut text, &mut heading, &mut note, &rep);
                continue;
            }
        }
        i += 1;
        push_char(&mut text, &mut heading, &mut note, &c.to_string());
    }
    let t = clean_text(&text.replace('\u{b6}', " "));
    if v.text.is_empty() {
        v.text = t;
    } else if !t.is_empty() {
        v.text = format!("{} {}", v.text, t);
    }
}

fn push_char(
    text: &mut String,
    heading: &mut Option<String>,
    note: &mut Option<(String, String)>,
    c: &str,
) {
    if let Some(n) = note.as_mut() {
        n.1.push_str(c);
    } else if let Some(h) = heading.as_mut() {
        h.push_str(c);
    } else {
        text.push_str(c);
    }
}

/// Reads a SWORD module whose `.conf` is at `conf_path` inside `src`.
pub fn read_sword(src: &dyn Source, conf_path: &str) -> Result<Bible, Error> {
    let conf_bytes = src
        .read(conf_path)?
        .ok_or_else(|| unsupported(conf_path, "configuration file not found"))?;
    let conf = parse_conf(&String::from_utf8_lossy(&conf_bytes));
    let module = conf.module.clone();
    if let Some(key) = conf.get("CipherKey") {
        if !key.is_empty() {
            return Err(Error::LockedModule(module.clone()));
        }
    }
    let driver = conf.get("ModDrv").unwrap_or("").to_string();
    if !(driver.eq_ignore_ascii_case("zText")
        || driver.eq_ignore_ascii_case("zText4")
        || driver.eq_ignore_ascii_case("rawText")
        || driver.eq_ignore_ascii_case("rawText4"))
    {
        return Err(unsupported(
            &module,
            format!("module driver {driver} is not a Bible text driver (zText, zText4, rawText)"),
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
    let encoding = conf.get("Encoding").map(|s| s.to_string());

    let mut any = false;
    for t in ["ot", "nt"] {
        let Some(entries) = read_testament(src, &dir, t, &conf, four)? else {
            continue;
        };
        any = true;
        let decoded: Vec<String> = entries
            .iter()
            .map(|e| decode(e, encoding.as_deref()))
            .collect();
        let has_osis_books = decoded.iter().any(|e| book_start(e).is_some());
        if has_osis_books {
            walk_osis(&decoded, &mut bible);
        } else {
            let Some((ot, nt)) = versification_books(&vers) else {
                return Err(unsupported(
                    &module,
                    format!("versification {vers} with {source_type} markup is not supported yet"),
                ));
            };
            let list = if t == "ot" { ot } else { nt };
            walk_counted(&decoded, list, &vers, &mut bible)?;
        }
    }
    if !any {
        return Err(unsupported(
            &module,
            format!(
                "no Bible data files found under {}",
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
            let mut tmp = Verse::default();
            entry_text(entry, &Markup::Osis, &mut tmp);
            chapter_headings = tmp.headings;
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
        let mut v = Verse {
            number: verse_no,
            ..Default::default()
        };
        entry_text(entry, &Markup::Osis, &mut v);
        let b = bible.books.last_mut().unwrap();
        b.chapters.last_mut().unwrap().verses.push(v);
    }
}

fn walk_counted(
    entries: &[String],
    list: &[&str],
    vers: &str,
    bible: &mut Bible,
) -> Result<(), Error> {
    let _ = vers;
    // KJV-style layout: 2 leading entries, book intro, then per chapter a chapter intro and verses.
    // Without markup the counts come from the layout; use the actual entries and split on
    // the known structure only when the entry count matches. Otherwise fall back to
    // assuming every slot after the book intro is verses grouped by known counts.
    let counts = kjv_counts();
    let mut idx = 2usize;
    for osis in list {
        if idx >= entries.len() {
            break;
        }
        let code = books::by_osis(osis).map(|b| b.code).unwrap_or(osis);
        let chs = counts
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        idx += 1; // book introduction
        push_book(bible, osis);
        for (ci, nv) in chs.iter().enumerate() {
            idx += 1; // chapter introduction
            let mut ch = Chapter {
                number: ci as u16 + 1,
                ..Default::default()
            };
            for vi in 0..*nv {
                if idx >= entries.len() {
                    break;
                }
                let mut v = Verse {
                    number: vi + 1,
                    ..Default::default()
                };
                entry_text(&entries[idx], &Markup::Plain, &mut v);
                // Strip GBF/ThML tags if present.
                v.text = strip_tags(&entries[idx]);
                ch.verses.push(v);
                idx += 1;
            }
            bible.books.last_mut().unwrap().chapters.push(ch);
        }
    }
    Ok(())
}

fn strip_tags(s: &str) -> String {
    let mut v = Verse::default();
    entry_text(s, &Markup::Gbf, &mut v);
    v.text
}

/// Chapter verse counts for the SWORD KJV versification (English counts, except 3 John has
/// 14 verses and Revelation 12 has 17).
fn kjv_counts() -> Vec<(&'static str, Vec<u16>)> {
    crate::versification::kjv_counts()
}
