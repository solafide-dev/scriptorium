//! Where Bible files come from: a folder on disk, a zip archive, or a single file.
//! Paths inside a source use `/` and are relative to its root.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::error::{io, Error};

/// A collection of files that can be listed and read.
pub trait Source {
    /// All file paths, relative to the root.
    fn files(&self) -> Vec<String>;
    /// Reads a file, or `None` if it does not exist. Matching ignores ASCII case.
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Error>;
}

/// Joins two `/`-separated paths.
pub fn join(a: &str, b: &str) -> String {
    let a = a.trim_matches('/');
    let b = b.trim_start_matches('/');
    if a.is_empty() || a == "." {
        b.to_string()
    } else if b.is_empty() {
        a.to_string()
    } else {
        format!("{a}/{b}")
    }
}

/// A folder on disk.
pub struct DirSource {
    root: PathBuf,
    files: Vec<String>,
}

impl DirSource {
    /// Lists a folder recursively.
    pub fn open(root: &Path) -> Result<Self, Error> {
        let mut files = Vec::new();
        walk(root, root, &mut files, 0)?;
        files.sort();
        Ok(DirSource {
            root: root.to_path_buf(),
            files,
        })
    }
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>, depth: usize) -> Result<(), Error> {
    if depth > 12 {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).map_err(|e| io(dir, e))? {
        let entry = entry.map_err(|e| io(dir, e))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, out, depth + 1)?;
        } else {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

impl Source for DirSource {
    fn files(&self) -> Vec<String> {
        self.files.clone()
    }

    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        let Some(real) = self.files.iter().find(|f| f.eq_ignore_ascii_case(path)) else {
            return Ok(None);
        };
        let p = self.root.join(real);
        std::fs::read(&p).map(Some).map_err(|e| io(&p, e))
    }
}

/// A zip archive, read into memory.
pub struct ZipSource {
    path: PathBuf,
    entries: BTreeMap<String, Vec<u8>>,
}

impl ZipSource {
    /// Opens a zip file.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let file = std::fs::File::open(path).map_err(|e| io(path, e))?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| Error::Zip {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;
        let mut entries = BTreeMap::new();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|e| Error::Zip {
                path: path.to_path_buf(),
                message: e.to_string(),
            })?;
            if f.is_dir() {
                continue;
            }
            let name = f
                .name()
                .map_err(|e| Error::Zip {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                })?
                .replace('\\', "/");
            let mut data = Vec::new();
            f.read_to_end(&mut data).map_err(|e| io(path, e))?;
            entries.insert(name, data);
        }
        // If everything sits inside one top folder, drop that prefix.
        let prefix = common_prefix(entries.keys());
        let entries = if let Some(p) = prefix {
            entries
                .into_iter()
                .map(|(k, v)| (k[p.len()..].to_string(), v))
                .collect()
        } else {
            entries
        };
        Ok(ZipSource {
            path: path.to_path_buf(),
            entries,
        })
    }

    /// The archive path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn common_prefix<'a>(keys: impl Iterator<Item = &'a String>) -> Option<String> {
    let keys: Vec<&String> = keys.collect();
    let first = keys.first()?;
    let (top, _) = first.split_once('/')?;
    let prefix = format!("{top}/");
    if keys.iter().all(|k| k.starts_with(&prefix)) {
        Some(prefix)
    } else {
        None
    }
}

impl Source for ZipSource {
    fn files(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        if let Some(d) = self.entries.get(path) {
            return Ok(Some(d.clone()));
        }
        Ok(self
            .entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(path))
            .map(|(_, v)| v.clone()))
    }
}

/// Decodes text bytes: UTF-8 (with or without BOM), UTF-16 with BOM, otherwise Windows-1252.
pub fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return encoding_rs::UTF_16LE.decode(&bytes[2..]).0.into_owned();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return encoding_rs::UTF_16BE.decode(&bytes[2..]).0.into_owned();
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}
