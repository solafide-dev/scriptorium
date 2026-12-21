//! Errors returned by Scriptorium.

use std::path::PathBuf;

/// An error reading a Bible.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The path does not exist or cannot be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// The path involved.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// The format could not be detected.
    #[error("cannot tell the Bible format of {0}; supported: USFM, USX, OSIS, Zefania, SWORD (use --format to choose)")]
    UnknownFormat(PathBuf),
    /// The file is not valid in its format.
    #[error("{format} error in {path}: {message}")]
    Parse {
        /// Format name.
        format: &'static str,
        /// File involved.
        path: String,
        /// What went wrong.
        message: String,
    },
    /// A SWORD module is encrypted.
    #[error("{0} is a locked SWORD module (its .conf has CipherKey=): the text is encrypted and needs the publisher's unlock key, which Scriptorium does not support")]
    LockedModule(String),
    /// A SWORD module uses a feature this reader does not support.
    #[error("unsupported SWORD module {module}: {message}")]
    UnsupportedSword {
        /// Module name.
        module: String,
        /// What is unsupported.
        message: String,
    },
    /// A zip archive could not be read.
    #[error("zip error in {path}: {message}")]
    Zip {
        /// File involved.
        path: PathBuf,
        /// What went wrong.
        message: String,
    },
    /// The reference string could not be understood.
    #[error("cannot understand the reference \"{0}\"")]
    BadReference(String),
    /// The reference is understood but not in this Bible.
    #[error("{0} is not in this Bible")]
    NotFound(String),
}

pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Error {
    Error::Io {
        path: path.into(),
        source,
    }
}

pub(crate) fn parse(
    format: &'static str,
    path: impl Into<String>,
    message: impl Into<String>,
) -> Error {
    Error::Parse {
        format,
        path: path.into(),
        message: message.into(),
    }
}
