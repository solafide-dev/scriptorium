//! Format detection and reading.

mod metadata;
pub mod sword;
mod sword_markup;
pub mod usfm;
pub mod xmlbible;

use std::path::Path;

use crate::books;
use crate::error::{io, Error};
use crate::model::Bible;
use crate::source::{decode_text, DirSource, Source, ZipSource};
use xmlbible::XmlFormat;

/// A Bible file format Scriptorium can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// USFM (Unified Standard Format Markers), as `.usfm`, `.sfm` or `.usfm` files in a zip.
    Usfm,
    /// USX (Unified Scripture XML).
    Usx,
    /// OSIS XML.
    Osis,
    /// Zefania XML.
    Zefania,
    /// CrossWire SWORD module.
    Sword,
}

impl Format {
    /// Short name: `usfm`, `usx`, `osis`, `zefania` or `sword`.
    pub fn name(self) -> &'static str {
        match self {
            Format::Usfm => "usfm",
            Format::Usx => "usx",
            Format::Osis => "osis",
            Format::Zefania => "zefania",
            Format::Sword => "sword",
        }
    }

    /// Parses a format name given on the command line.
    pub fn parse(s: &str) -> Option<Format> {
        match s.trim().to_ascii_lowercase().as_str() {
            "usfm" | "sfm" => Some(Format::Usfm),
            "usx" => Some(Format::Usx),
            "osis" => Some(Format::Osis),
            "zefania" | "xmlbible" => Some(Format::Zefania),
            "sword" => Some(Format::Sword),
            _ => None,
        }
    }
}

/// Options for [`open_with`].
#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    /// Force a format instead of detecting it.
    pub format: Option<Format>,
}

/// Reads a Bible from a file, folder or zip, detecting the format.
pub fn open(path: impl AsRef<Path>) -> Result<Bible, Error> {
    open_with(path, &OpenOptions::default())
}

/// Reads a Bible from a file, folder or zip.
pub fn open_with(path: impl AsRef<Path>, options: &OpenOptions) -> Result<Bible, Error> {
    let path = path.as_ref();
    let mut bible = if path.is_dir() {
        let src = DirSource::open(path)?;
        read_source(&src, &path.display().to_string(), options.format)?
    } else {
        let bytes = std::fs::read(path).map_err(|e| io(path, e))?;
        if bytes.starts_with(b"PK\x03\x04") {
            let src = ZipSource::open(path)?;
            read_source(&src, &path.display().to_string(), options.format)?
        } else {
            let text = decode_text(&bytes);
            let name = path.display().to_string();
            let format = options
                .format
                .or_else(|| sniff_file(path, &text))
                .ok_or_else(|| Error::UnknownFormat(path.to_path_buf()))?;
            let mut b = Bible::default();
            match format {
                Format::Usfm => usfm::parse_usfm(&text, &name, &mut b),
                Format::Sword => {
                    return Err(Error::UnknownFormat(path.to_path_buf()));
                }
                f => {
                    let xf = match f {
                        Format::Usx => XmlFormat::Usx,
                        Format::Osis => XmlFormat::Osis,
                        _ => XmlFormat::Zefania,
                    };
                    xmlbible::parse_xml(&text, xf, &name, &mut b)?;
                }
            }
            b.format = format.name().into();
            b
        }
    };
    finish(&mut bible);
    Ok(bible)
}

/// Puts what a reader gave in order.
pub(crate) fn finish(bible: &mut Bible) {
    bible.normalize();
    bible.books.sort_by_key(|b| books::order(&b.code));
}

fn ext(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn sniff_file(path: &Path, text: &str) -> Option<Format> {
    let head: String = text.chars().take(20000).collect();
    if let Some(x) = xmlbible::sniff_xml(&head) {
        return Some(match x {
            XmlFormat::Usx => Format::Usx,
            XmlFormat::Osis => Format::Osis,
            XmlFormat::Zefania => Format::Zefania,
        });
    }
    if head.contains("\\id ") || head.trim_start().starts_with("\\id") {
        return Some(Format::Usfm);
    }
    match ext(&path.to_string_lossy()).as_str() {
        "usfm" | "sfm" | "ptx" | "usf" => Some(Format::Usfm),
        "usx" => Some(Format::Usx),
        "osis" => Some(Format::Osis),
        _ => None,
    }
}

fn find_conf(src: &dyn Source) -> Option<String> {
    let files = src.files();
    files
        .iter()
        .find(|f| {
            let l = f.to_ascii_lowercase();
            l.ends_with(".conf") && (l.starts_with("mods.d/") || l.contains("/mods.d/"))
        })
        .or_else(|| {
            files.iter().find(|f| {
                f.to_ascii_lowercase().ends_with(".conf")
                    && src
                        .read(f)
                        .ok()
                        .flatten()
                        .map(|d| String::from_utf8_lossy(&d).contains("ModDrv="))
                        .unwrap_or(false)
            })
        })
        .cloned()
}

fn read_source(src: &dyn Source, name: &str, force: Option<Format>) -> Result<Bible, Error> {
    if let Some(conf) = find_conf(src) {
        if force.is_none() || force == Some(Format::Sword) {
            return sword::read_sword(src, &conf);
        }
    }
    if force == Some(Format::Sword) {
        // A folder inside the module, such as the data folder or mods.d itself.
        return Err(Error::UnknownFormat(name.into()));
    }
    let files = src.files();
    let mut bible = Bible::default();
    let mut detected: Option<Format> = force;

    let usfm_files: Vec<&String> = files
        .iter()
        .filter(|f| matches!(ext(f).as_str(), "usfm" | "sfm" | "ptx" | "usf"))
        .collect();
    if (detected.is_none() || detected == Some(Format::Usfm)) && !usfm_files.is_empty() {
        for f in usfm_files {
            let text = decode_text(&src.read(f)?.unwrap_or_default());
            usfm::parse_usfm(&text, f, &mut bible);
        }
        bible.format = "usfm".into();
        metadata::fill(src, &mut bible.metadata)?;
        return Ok(bible);
    }

    for f in &files {
        let e = ext(f);
        if !matches!(e.as_str(), "xml" | "usx" | "osis" | "xmm") {
            continue;
        }
        let text = decode_text(&src.read(f)?.unwrap_or_default());
        let Some(xf) = xmlbible::sniff_xml(&text) else {
            continue;
        };
        let fmt = match xf {
            XmlFormat::Usx => Format::Usx,
            XmlFormat::Osis => Format::Osis,
            XmlFormat::Zefania => Format::Zefania,
        };
        if let Some(d) = detected {
            if d != fmt {
                continue;
            }
        }
        detected = Some(fmt);
        xmlbible::parse_xml(&text, xf, f, &mut bible)?;
        bible.format = fmt.name().into();
    }
    if bible.books.is_empty() {
        // Files without an extension we know: sniff content.
        for f in &files {
            let data = src.read(f)?.unwrap_or_default();
            let text = decode_text(&data);
            if text
                .trim_start_matches('\u{feff}')
                .trim_start()
                .starts_with("\\id")
            {
                usfm::parse_usfm(&text, f, &mut bible);
                bible.format = "usfm".into();
            }
        }
    }
    if bible.format.is_empty() {
        return Err(Error::UnknownFormat(name.into()));
    }
    metadata::fill(src, &mut bible.metadata)?;
    Ok(bible)
}

/// Detects the format of a path without fully reading it.
pub fn detect(path: impl AsRef<Path>) -> Result<Format, Error> {
    let b = open(path)?;
    Format::parse(&b.format).ok_or_else(|| Error::UnknownFormat(PathBuf::new()))
}

use std::path::PathBuf;
