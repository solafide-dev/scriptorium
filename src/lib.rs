//! Scriptorium reads Bible files in many formats into one model.

pub mod books;
pub mod error;
pub mod model;
pub mod readers;
mod xml;

pub use error::Error;
pub use model::{Bible, Book, Chapter, Metadata, Note, Verse};

pub mod reference;
pub mod versification;

pub use readers::{detect, open, open_with, Format, OpenOptions};
pub mod source;
