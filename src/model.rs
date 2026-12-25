//! The shared model every reader produces.

use serde::{Deserialize, Serialize};

use crate::books;
use crate::error::Error;
use crate::reference::Reference;

/// A Bible translation read from a file, directory or zip.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bible {
    /// The format the Bible was read from, such as `usfm` or `sword`.
    pub format: String,
    /// Translation metadata found in the source.
    pub metadata: Metadata,
    /// Books, in the order they appear in the source.
    pub books: Vec<Book>,
    /// Things the reader noticed but could work around, such as unknown book ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Translation metadata. Any field the source does not give is `None`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Metadata {
    /// Name of the translation.
    pub name: Option<String>,
    /// Short abbreviation, such as `KJV`.
    pub abbreviation: Option<String>,
    /// Language code or name, as the source gives it.
    pub language: Option<String>,
    /// Copyright or license text, as the source gives it.
    pub copyright: Option<String>,
    /// Versification named by the source (SWORD `Versification=`, for example `KJV`).
    pub versification: Option<String>,
}

/// One book.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Book {
    /// USFM/Paratext book code, such as `JHN`. Unknown books keep the id the source used.
    pub code: String,
    /// Book name: the source's own name if it gives one, otherwise the English name.
    pub name: String,
    /// Chapters, in order.
    pub chapters: Vec<Chapter>,
}

/// One chapter.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    /// Chapter number.
    pub number: u16,
    /// Headings and titles that belong to the chapter but not to a verse
    /// (section headings, psalm titles), in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<String>,
    /// Verses, in order.
    pub verses: Vec<Verse>,
}

/// One verse.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Verse {
    /// Verse number as printed. `0` is used for material placed before verse 1.
    pub number: u16,
    /// Last verse of a bridged range when the source joins verses, as in `\v 1-2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_number: Option<u16>,
    /// The verse text, plain, with markup, footnotes and cross-references removed.
    pub text: String,
    /// Headings that appear inside or just before this verse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<String>,
    /// Footnotes and cross-references attached to this verse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
}

/// A footnote or cross-reference.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// `footnote` or `cross-reference`.
    pub kind: String,
    /// The note text.
    pub text: String,
}

/// A verse found by a lookup, with where it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FoundVerse<'a> {
    /// Book code.
    pub book: &'a str,
    /// Book name.
    pub book_name: &'a str,
    /// Chapter number.
    pub chapter: u16,
    /// The verse.
    #[serde(flatten)]
    pub verse: &'a Verse,
}

impl FoundVerse<'_> {
    /// Where the verse is. It prints as `John 3:16`, with the book's English name.
    pub fn reference(&self) -> Reference {
        Reference {
            book: self.book.to_string(),
            start_chapter: Some(self.chapter),
            start_verse: Some(self.verse.number),
            end_chapter: self.verse.end_number.map(|_| self.chapter),
            end_verse: self.verse.end_number,
        }
    }

    /// The book's number, from 1 (Genesis) to 66 (Revelation), or `None` for any other book.
    pub fn book_number(&self) -> Option<u16> {
        books::by_code(self.book)?.number()
    }
}

/// Finding verses by number. Books are numbered 1 (Genesis) to 66 (Revelation), as in
/// [`books::by_number`]. To find a verse by a written reference, use [`Bible::lookup`].
impl Bible {
    /// A book, by number.
    pub fn book_by_number(&self, book: u16) -> Option<&Book> {
        let code = books::by_number(book)?.code;
        self.books.iter().find(|b| b.code == code)
    }

    /// A chapter, by book and chapter number.
    ///
    /// ```
    /// # #[cfg(feature = "bsb")] {
    /// let psalm = scriptorium::bsb().chapter(19, 23).unwrap();
    /// assert_eq!(psalm.verses.len(), 6);
    /// assert_eq!(psalm.verses[0].headings[0], "The LORD Is My Shepherd");
    /// # }
    /// ```
    pub fn chapter(&self, book: u16, chapter: u16) -> Option<&Chapter> {
        self.book_by_number(book)?.chapter(chapter)
    }

    /// A verse, by book, chapter and verse number. Where the source joins verses, as in `1-2`,
    /// either number finds them.
    ///
    /// ```
    /// # #[cfg(feature = "bsb")] {
    /// let bible = scriptorium::bsb();
    /// assert_eq!(bible.verse(43, 11, 35).unwrap().text, "Jesus wept.");
    /// assert!(bible.verse(43, 11, 99).is_none());
    /// # }
    /// ```
    pub fn verse(&self, book: u16, chapter: u16, verse: u16) -> Option<&Verse> {
        self.chapter(book, chapter)?.verse(verse)
    }

    /// The verses of a book from one chapter and verse to another, both included. The two may be
    /// in different chapters. It is an error if none of them is in this Bible.
    ///
    /// ```
    /// # #[cfg(feature = "bsb")] {
    /// // Genesis 1:31 to 2:3.
    /// let found = scriptorium::bsb().range(1, (1, 31), (2, 3))?;
    /// let places: Vec<String> = found.iter().map(|f| f.reference().to_string()).collect();
    /// assert_eq!(places, ["Genesis 1:31", "Genesis 2:1", "Genesis 2:2", "Genesis 2:3"]);
    /// # }
    /// # Ok::<(), scriptorium::Error>(())
    /// ```
    pub fn range(
        &self,
        book: u16,
        from: (u16, u16),
        to: (u16, u16),
    ) -> Result<Vec<FoundVerse<'_>>, Error> {
        let info = books::by_number(book).ok_or_else(|| Error::NotFound(format!("book {book}")))?;
        self.lookup_reference(&Reference {
            book: info.code.to_string(),
            start_chapter: Some(from.0),
            start_verse: Some(from.1),
            end_chapter: Some(to.0),
            end_verse: Some(to.1),
        })
    }

    /// Every verse, in order, with where it is.
    ///
    /// ```
    /// # #[cfg(feature = "bsb")] {
    /// let bible = scriptorium::bsb();
    /// let shortest = bible.verses().min_by_key(|f| f.verse.text.len()).unwrap();
    /// assert_eq!(shortest.reference().to_string(), "John 11:35");
    /// # }
    /// ```
    pub fn verses(&self) -> impl Iterator<Item = FoundVerse<'_>> {
        self.books.iter().flat_map(Book::verses)
    }
}

impl Bible {
    /// Finds a book by code, name or abbreviation, preferring books actually in this Bible.
    pub fn book(&self, name: &str) -> Option<&Book> {
        let code = books::by_name(name).map(|b| b.code);
        self.books.iter().find(|b| {
            b.code.eq_ignore_ascii_case(name.trim())
                || Some(b.code.as_str()) == code
                || b.name.eq_ignore_ascii_case(name.trim())
        })
    }

    /// Number of books that contain at least one verse.
    pub fn book_count(&self) -> usize {
        self.books.iter().filter(|b| b.verse_count() > 0).count()
    }

    /// Total number of verses.
    pub fn verse_count(&self) -> usize {
        self.books.iter().map(Book::verse_count).sum()
    }

    /// Books outside the 66 of the Protestant canon (deuterocanon and others), by code.
    pub fn extra_books(&self) -> Vec<&str> {
        self.books
            .iter()
            .filter(|b| b.verse_count() > 0)
            .filter(|b| {
                !books::by_code(&b.code)
                    .map(|i| i.protestant)
                    .unwrap_or(false)
            })
            .map(|b| b.code.as_str())
            .collect()
    }

    /// Adds a warning once.
    pub fn warn(&mut self, message: String) {
        if !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }

    /// Sorts chapters and verses, merges repeated books, and drops books with no verses.
    pub fn normalize(&mut self) {
        let mut merged: Vec<Book> = Vec::new();
        for book in self.books.drain(..) {
            if let Some(existing) = merged.iter_mut().find(|b| b.code == book.code) {
                for ch in book.chapters {
                    if let Some(ech) = existing.chapters.iter_mut().find(|c| c.number == ch.number)
                    {
                        ech.headings.extend(ch.headings);
                        ech.verses.extend(ch.verses);
                    } else {
                        existing.chapters.push(ch);
                    }
                }
            } else {
                merged.push(book);
            }
        }
        for book in &mut merged {
            for ch in &mut book.chapters {
                ch.verses.retain(|v| {
                    !v.text.is_empty() || !v.notes.is_empty() || !v.headings.is_empty()
                });
                ch.verses.sort_by_key(|v| v.number);
                ch.verses.dedup_by(|a, b| {
                    if a.number == b.number {
                        if b.text.is_empty() {
                            b.text = std::mem::take(&mut a.text);
                        }
                        true
                    } else {
                        false
                    }
                });
            }
            book.chapters
                .retain(|c| !c.verses.is_empty() || !c.headings.is_empty());
            book.chapters.sort_by_key(|c| c.number);
            book.chapters.retain(|c| !c.verses.is_empty());
        }
        merged.retain(|b| !b.chapters.is_empty());
        self.books = merged;
    }
}

impl Book {
    /// Every verse of the book, in order, with where it is.
    pub fn verses(&self) -> impl Iterator<Item = FoundVerse<'_>> {
        self.chapters.iter().flat_map(move |c| {
            c.verses.iter().map(move |verse| FoundVerse {
                book: &self.code,
                book_name: &self.name,
                chapter: c.number,
                verse,
            })
        })
    }

    /// Number of verses in the book.
    pub fn verse_count(&self) -> usize {
        self.chapters.iter().map(|c| c.verses.len()).sum()
    }

    /// Finds a chapter.
    pub fn chapter(&self, number: u16) -> Option<&Chapter> {
        self.chapters.iter().find(|c| c.number == number)
    }
}

impl Verse {
    /// Adds a title that the source numbers as part of this verse. In the Psalms it is a heading,
    /// unless it is all the verse has; elsewhere it is the verse's first words.
    pub(crate) fn add_title(&mut self, title: String, psalms: bool) {
        if title.is_empty() {
            return;
        }
        if self.text.is_empty() {
            self.text = title;
        } else if psalms {
            self.headings.push(title);
        } else {
            self.text = format!("{title} {}", self.text);
        }
    }
}

impl Book {
    /// Adds headings that no verse follows, such as the closing line of Habakkuk, to the last one.
    pub(crate) fn add_closing(&mut self, headings: &mut Vec<String>) {
        let last = self.chapters.last_mut().and_then(|c| c.verses.last_mut());
        if let Some(v) = last {
            v.headings.append(headings);
        }
        headings.clear();
    }
}

impl Chapter {
    /// Adds a verse. A verse the source gives in parts (`3a`, `3b`) is put back together.
    pub(crate) fn push_verse(&mut self, verse: Verse) {
        match self.verses.last_mut() {
            Some(last) if last.number == verse.number => {
                if !verse.text.is_empty() {
                    if !last.text.is_empty() {
                        last.text.push(' ');
                    }
                    last.text.push_str(&verse.text);
                }
                last.end_number = last.end_number.max(verse.end_number);
                last.headings.extend(verse.headings);
                last.notes.extend(verse.notes);
            }
            _ => self.verses.push(verse),
        }
    }

    /// Finds a verse. A bridged verse (`1-2`) is found by any number in its range.
    pub fn verse(&self, number: u16) -> Option<&Verse> {
        self.verses.iter().find(|v| {
            v.number == number
                || v.end_number
                    .map(|e| v.number <= number && number <= e)
                    .unwrap_or(false)
        })
    }
}

/// Collapses every run of whitespace (including no-break spaces) into one space, and trims.
pub fn clean_text(s: &str) -> String {
    s.replace(['\u{b6}', '\u{204b}'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
