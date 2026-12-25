//! Scriptorium reads Bible files in many formats into one model, and carries one Bible of its own.
//!
//! [`open`] reads a USFM, USX, OSIS, Zefania or SWORD file, folder or zip. [`bsb`] is the Berean
//! Standard Bible, which is in the public domain and built in. Both give a [`Bible`], so a program
//! can use one in place of the other:
//!
//! ```no_run
//! use scriptorium::Bible;
//!
//! fn show(bible: &Bible) -> Result<(), scriptorium::Error> {
//!     for found in bible.lookup("John 3:16-18")? {
//!         println!("{} {}", found.reference(), found.verse.text);
//!     }
//!     Ok(())
//! }
//!
//! show(scriptorium::bsb())?;
//! show(&scriptorium::open("the-churchs-own-bible.zip")?)?;
//! # Ok::<(), scriptorium::Error>(())
//! ```
//!
//! # Finding verses
//!
//! | For | Call |
//! | --- | --- |
//! | A reference as written, `"Ps 23:1-6"` | [`Bible::lookup`] |
//! | A reference already parsed | [`Bible::lookup_reference`] |
//! | A verse, by numbers | [`Bible::verse`] |
//! | A range, by numbers | [`Bible::range`] |
//! | A chapter, by numbers | [`Bible::chapter`] |
//! | Every verse, in order | [`Bible::verses`] |
//!
//! Books are numbered 1 (Genesis) to 66 (Revelation); see [`books::by_number`].
//!
//! # Features
//!
//! Both are on by default.
//!
//! - `bsb`: the built-in Bible. It adds about 1.6 MB to a program.
//! - `cli`: the `scriptorium` command-line program. A library user can leave it out, and the
//!   command-line parser with it, by setting `default-features = false`.

pub mod books;
#[cfg(feature = "bsb")]
mod bsb;
pub mod error;
pub mod model;
pub mod readers;
mod xml;

#[cfg(feature = "bsb")]
pub use bsb::bsb;
pub use error::Error;
pub use model::{Bible, Book, Chapter, FoundVerse, Metadata, Note, Verse};

pub mod reference;
pub mod versification;

pub use readers::{detect, open, open_with, Format, OpenOptions};
pub use reference::{parse_reference, Reference};
pub mod source;
