//! The Berean Standard Bible, built in (cargo feature `bsb`, on by default).

use std::io::Read;
use std::sync::OnceLock;

use flate2::read::GzDecoder;

use crate::model::{Bible, Metadata};
use crate::readers::{finish, usfm, Format};

/// The publisher's USFM files, joined and compressed by `scripts/build-bsb.py`.
const DATA: &[u8] = include_bytes!("../data/bsb.usfm.gz");

/// The publisher's own notice, from <https://berean.bible/terms.htm>.
const NOTICE: &str = "The Holy Bible, Berean Standard Bible, BSB is produced in cooperation with \
    Bible Hub, Discovery Bible, OpenBible.com, and the Berean Bible Translation Committee. \
    This text of God's Word has been dedicated to the public domain.";

/// The Berean Standard Bible, which Scriptorium carries: 66 books, with section headings, psalm
/// titles and footnotes. It is in the public domain.
///
/// It is read from the publisher's USFM the first time this is called, which takes a fraction of a
/// second, and kept for as long as the program runs. It is a [`Bible`] like any other, so code
/// that takes a `&Bible` works on this one and on one from [`open`](crate::open).
///
/// The BSB follows the critical Greek text and leaves out 16 verses that older English Bibles
/// have, such as Matthew 17:21. They are not in the model, and looking one up finds nothing.
///
/// ```
/// let bible = scriptorium::bsb();
/// let verse = bible.verse(43, 11, 35).unwrap();
/// assert_eq!(verse.text, "Jesus wept.");
/// ```
pub fn bsb() -> &'static Bible {
    static BSB: OnceLock<Bible> = OnceLock::new();
    BSB.get_or_init(|| {
        let mut text = String::new();
        GzDecoder::new(DATA)
            .read_to_string(&mut text)
            .expect("the built-in Bible unpacks");
        let mut bible = Bible {
            format: Format::Usfm.name().into(),
            ..Default::default()
        };
        usfm::parse_usfm(&text, "the built-in BSB", &mut bible);
        bible.metadata = Metadata {
            name: Some("Berean Standard Bible".into()),
            abbreviation: Some("BSB".into()),
            language: Some("en".into()),
            copyright: Some(NOTICE.into()),
            versification: None,
        };
        finish(&mut bible);
        bible
    })
}
