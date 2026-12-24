//! Readers for the XML Bible formats: USX, OSIS and Zefania.
//!
//! All three are read as a stream of elements. Verses may be containers (OSIS
//! `<verse osisID="Gen.1.1">text</verse>`, Zefania `<VERS>`) or milestones (OSIS
//! `<verse sID=.../>` ... `<verse eID=.../>`, USX `<verse sid=.../>` ... `<verse eid=.../>`).

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::books;
use crate::error::{parse, Error};
use crate::model::{clean_text, Bible, Book, Chapter, Note, Verse};
use crate::xml::{attr, local_name, resolve_ref, text_of};

use super::usfm::{is_heading, is_skipped, is_skipped_char};

/// Which XML format is being read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XmlFormat {
    /// USX (Unified Scripture XML).
    Usx,
    /// OSIS.
    Osis,
    /// Zefania XML.
    Zefania,
}

impl XmlFormat {
    /// Format name used in output and errors.
    pub fn name(self) -> &'static str {
        match self {
            XmlFormat::Usx => "usx",
            XmlFormat::Osis => "osis",
            XmlFormat::Zefania => "zefania",
        }
    }
}

/// Guesses which XML Bible format a document is, from its root element.
pub fn sniff_xml(text: &str) -> Option<XmlFormat> {
    let head: String = text.chars().take(4000).collect();
    let lower = head.to_ascii_lowercase();
    if lower.contains("<xmlbible") {
        Some(XmlFormat::Zefania)
    } else if lower.contains("<usx") {
        Some(XmlFormat::Usx)
    } else if lower.contains("<osis") {
        Some(XmlFormat::Osis)
    } else {
        None
    }
}

#[derive(Default)]
struct State {
    book: Option<Book>,
    chapter: Option<Chapter>,
    verse: Option<Verse>,
    text: String,
    milestone_verse: bool,
    // Heading capture
    heading: Option<String>,
    heading_depth: usize,
    /// The heading is the chapter's own, not a verse's.
    chapter_heading: bool,
    pending_headings: Vec<String>,
    // Note capture
    note: Option<(String, String)>,
    note_depth: usize,
    // Depth of elements whose content is not scripture (headers, notes already handled)
    skip_depth: usize,
    books: Vec<Book>,
    warnings: Vec<String>,
    meta_field: Option<String>,
    meta_buf: String,
    pending_notes: Vec<Note>,
    /// Text outside any verse. In OSIS it is sometimes scripture: the verse was closed early.
    loose: String,
    keep_loose: bool,
    /// A psalm title (USX `d`) being read.
    title: Option<String>,
    /// The verse began inside the title being read.
    title_has_verse: bool,
    /// A psalm title that was numbered as part of the current verse.
    verse_title: String,
}

impl State {
    fn flush_verse(&mut self) {
        if self.title_has_verse {
            self.end_title();
        }
        if let Some(mut v) = self.verse.take() {
            v.text = clean_text(&self.text);
            let title = std::mem::take(&mut self.verse_title);
            let psalms = self.book.as_ref().is_some_and(|b| b.code.starts_with("PS"));
            v.add_title(title, psalms);
            if let Some(ch) = self.chapter.as_mut() {
                ch.push_verse(v);
            } else if let Some(b) = self.book.as_mut() {
                // Verse outside a chapter (single-chapter books sometimes omit it).
                if b.chapters.is_empty() {
                    b.chapters.push(Chapter {
                        number: 1,
                        ..Default::default()
                    });
                }
                b.chapters.last_mut().unwrap().push_verse(v);
            }
        }
        self.text.clear();
        self.milestone_verse = false;
    }

    /// Ends the text of a psalm title. A title that is numbered as a verse is a heading of that
    /// verse, unless the verse has no other text.
    fn end_title(&mut self) {
        let Some(title) = self.title.as_mut() else {
            return;
        };
        let title = clean_text(&std::mem::take(title));
        if std::mem::take(&mut self.title_has_verse) {
            self.verse_title = title;
        } else if !title.is_empty() {
            self.pending_headings.push(title);
        }
    }

    fn end_note(&mut self) {
        let Some((kind, body)) = self.note.take() else {
            return;
        };
        let text = clean_text(&body);
        if text.is_empty() {
            return;
        }
        let note = Note { kind, text };
        match self.verse.as_mut() {
            Some(v) if self.heading.is_none() => v.notes.push(note),
            _ => self.pending_notes.push(note),
        }
    }

    /// Adds scripture found after the end of a verse and before the next to the verse it follows.
    fn end_loose(&mut self) {
        let text = clean_text(&std::mem::take(&mut self.loose));
        let last = self.chapter.as_mut().and_then(|c| c.verses.last_mut());
        if let (false, Some(v)) = (text.is_empty(), last) {
            v.headings.append(&mut self.pending_headings);
            v.text = format!("{} {text}", v.text).trim_start().to_string();
        }
    }

    fn flush_chapter(&mut self) {
        self.flush_verse();
        self.end_loose();
        if let Some(mut ch) = self.chapter.take() {
            ch.headings.append(&mut self.pending_headings);
            if let Some(b) = self.book.as_mut() {
                b.chapters.push(ch);
            }
        }
    }

    fn flush_book(&mut self) {
        self.flush_chapter();
        self.pending_notes.clear();
        if let Some(mut b) = self.book.take() {
            b.add_closing(&mut self.pending_headings);
            self.books.push(b);
        }
    }

    fn start_verse(&mut self, number: u16, end_number: Option<u16>, milestone: bool) {
        self.flush_verse();
        self.end_loose();
        if self.title.is_some() {
            self.end_title();
            self.title_has_verse = true;
        }
        if self.chapter.is_none() {
            self.chapter = Some(Chapter {
                number: 1,
                ..Default::default()
            });
        }
        let mut v = Verse {
            number,
            end_number,
            ..Default::default()
        };
        v.headings.append(&mut self.pending_headings);
        v.notes.append(&mut self.pending_notes);
        self.verse = Some(v);
        self.milestone_verse = milestone;
    }

    fn push_text(&mut self, t: &str) {
        if self.skip_depth > 0 {
            return;
        }
        if let Some((_, n)) = self.note.as_mut() {
            n.push_str(t);
            return;
        }
        if let Some(h) = self.heading.as_mut().or(self.title.as_mut()) {
            h.push_str(t);
            return;
        }
        if let Some(f) = self.meta_field.as_mut() {
            let _ = f;
            self.meta_buf.push_str(t);
            return;
        }
        if let Some(v) = self.verse.as_mut() {
            if !t.trim().is_empty() {
                // A heading belongs to whichever verse has the next text.
                v.headings.append(&mut self.pending_headings);
                v.notes.append(&mut self.pending_notes);
            }
            self.text.push_str(t);
        } else if self.keep_loose {
            self.loose.push_str(t);
        }
    }

    fn end_heading(&mut self) {
        let h = clean_text(&self.heading.take().unwrap_or_default());
        if h.is_empty() {
            return;
        }
        match self.chapter.as_mut() {
            Some(ch) if std::mem::take(&mut self.chapter_heading) => ch.headings.push(h),
            _ => self.pending_headings.push(h),
        }
    }
}

/// Parses a verse number or range such as `16`, `1-2`, `1,2`, `3a`.
fn parse_num(s: &str) -> (Option<u16>, Option<u16>) {
    let s = s.trim();
    let first: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    let start = first.parse::<u16>().ok();
    let mut end = None;
    if let Some(i) = s.find(['-', ',']) {
        let tail: String = s[i + 1..]
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        end = tail.parse::<u16>().ok();
    }
    (start, end)
}

/// Parses an OSIS reference such as `John.3.16`, `John.3.16-John.3.17`, `Ps.3.1`.
fn parse_osis_ref(s: &str) -> (Option<String>, Option<u16>, Option<u16>, Option<u16>) {
    let first = s.split_whitespace().next().unwrap_or(s);
    let (start, end) = match first.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (first, None),
    };
    let parts: Vec<&str> = start.split('.').collect();
    let book = parts.first().map(|b| b.to_string());
    let chapter = parts.get(1).and_then(|c| parse_num(c).0);
    let verse = parts.get(2).and_then(|v| parse_num(v).0);
    let mut end_verse = parts.get(2).and_then(|v| parse_num(v).1);
    if let Some(e) = end {
        let ep: Vec<&str> = e.split('.').collect();
        end_verse = ep.last().and_then(|v| parse_num(v).0).or(end_verse);
    }
    (book, chapter, verse, end_verse)
}

fn set_book(st: &mut State, code: Option<&str>, name: Option<String>, source: &str, fmt: &str) {
    st.flush_book();
    let raw = code.unwrap_or("").trim();
    let info = books::by_osis(raw).or_else(|| books::by_code(raw));
    let code = match info {
        Some(i) => i.code.to_string(),
        None => {
            if !raw.is_empty() {
                st.warnings
                    .push(format!("unknown {fmt} book id {raw} in {source}"));
            }
            raw.to_string()
        }
    };
    let name = name
        .filter(|n| !n.trim().is_empty())
        .or_else(|| info.map(|i| i.name.to_string()))
        .unwrap_or_else(|| code.clone());
    st.book = Some(Book {
        code,
        name,
        chapters: Vec::new(),
    });
}

/// Reads a USX, OSIS or Zefania document and appends its books to `bible`.
pub fn parse_xml(
    text: &str,
    format: XmlFormat,
    source: &str,
    bible: &mut Bible,
) -> Result<(), Error> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = false;
    let mut st = State {
        keep_loose: format == XmlFormat::Osis,
        ..Default::default()
    };
    let fmt = format.name();
    let mut in_header = false;
    let mut zef_info_depth = 0usize;

    loop {
        let ev = reader.read_event().map_err(|e| {
            parse(
                fmt,
                source,
                format!("{e} at byte {}", reader.buffer_position()),
            )
        })?;
        let is_empty_ev = matches!(ev, Event::Empty(_));
        match ev {
            Event::Eof => break,
            Event::Text(t) => {
                let s = text_of(&t);
                if zef_info_depth > 0 || in_header {
                    if st.meta_field.is_some() {
                        st.meta_buf.push_str(&s);
                    }
                } else {
                    st.push_text(&s);
                }
            }
            Event::CData(t) => {
                let s = String::from_utf8_lossy(t.as_ref()).into_owned();
                st.push_text(&s);
            }
            Event::GeneralRef(r) => {
                let s = resolve_ref(&r);
                if (zef_info_depth > 0 || in_header) && st.meta_field.is_some() {
                    st.meta_buf.push_str(&s);
                } else {
                    st.push_text(&s);
                }
            }
            Event::Start(e) | Event::Empty(e) => {
                let empty = is_empty_ev;
                let name = local_name(e.name().as_ref());
                handle_start(
                    &mut st,
                    format,
                    &name,
                    &e,
                    empty,
                    source,
                    &mut in_header,
                    &mut zef_info_depth,
                    bible,
                );
            }
            Event::End(e) => {
                let name = local_name(e.name().as_ref());
                handle_end(
                    &mut st,
                    format,
                    &name,
                    &mut in_header,
                    &mut zef_info_depth,
                    bible,
                );
            }
            _ => {}
        }
    }
    st.end_heading();
    st.flush_book();
    bible.books.append(&mut st.books);
    bible.warnings.append(&mut st.warnings);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_start(
    st: &mut State,
    format: XmlFormat,
    name: &str,
    e: &quick_xml::events::BytesStart,
    empty: bool,
    source: &str,
    in_header: &mut bool,
    zef_info_depth: &mut usize,
    bible: &mut Bible,
) {
    if *zef_info_depth > 0 {
        if !empty {
            *zef_info_depth += 1;
        }
        st.meta_field = Some(name.to_string());
        st.meta_buf.clear();
        return;
    }
    if *in_header {
        if !empty {
            st.skip_depth += 1;
            if matches!(name, "title" | "language" | "rights") {
                st.meta_field = Some(name.to_string());
                st.meta_buf.clear();
            }
        }
        return;
    }
    if st.skip_depth > 0 {
        if !empty {
            st.skip_depth += 1;
        }
        return;
    }
    if st.note.is_some() {
        if !empty {
            st.note_depth += 1;
        }
        if let Some((_, n)) = st.note.as_mut() {
            n.push(' ');
        }
        return;
    }
    if st.heading.is_some() && !name.eq_ignore_ascii_case("note") {
        if !empty {
            st.heading_depth += 1;
        }
        return;
    }

    match format {
        XmlFormat::Usx => match name {
            "book" => {
                let code = attr(e, "code");
                set_book(st, code.as_deref(), None, source, "USX");
            }
            "chapter" => {
                if let Some(n) = attr(e, "number") {
                    st.flush_chapter();
                    st.chapter = Some(Chapter {
                        number: parse_num(&n).0.unwrap_or(0),
                        ..Default::default()
                    });
                }
            }
            "verse" => {
                if let Some(n) = attr(e, "number") {
                    let (s, en) = parse_num(&n);
                    st.start_verse(s.unwrap_or(0), en, true);
                } else if attr(e, "eid").is_some() {
                    st.flush_verse();
                }
            }
            "note" => {
                let style = attr(e, "style").unwrap_or_default();
                let kind = if style.starts_with('x') {
                    "cross-reference"
                } else {
                    "footnote"
                };
                st.note = Some((kind.into(), String::new()));
                st.note_depth = 1;
            }
            "para" => {
                let style = attr(e, "style").unwrap_or_default();
                if is_heading(&style) {
                    if !empty {
                        st.heading = Some(String::new());
                        st.heading_depth = 1;
                    }
                } else if style == "d" {
                    if !empty {
                        st.title = Some(String::new());
                    }
                } else if is_skipped(&style) {
                    if style == "h" || style == "toc1" || style == "toc2" {
                        st.meta_field = Some(format!("usx:{style}"));
                        st.meta_buf.clear();
                    }
                    if !empty {
                        st.skip_depth = 1;
                    }
                } else {
                    st.push_text(" ");
                }
            }
            "figure" | "sidebar" if !empty => st.skip_depth = 1,
            "char" if !empty && is_skipped_char(&attr(e, "style").unwrap_or_default()) => {
                st.skip_depth = 1;
            }
            "table" | "row" | "cell" => st.push_text(" "),
            _ => {}
        },
        XmlFormat::Osis => match name {
            "osisText" => {
                if bible.metadata.abbreviation.is_none() {
                    bible.metadata.abbreviation = attr(e, "osisIDWork");
                }
                if bible.metadata.language.is_none() {
                    bible.metadata.language = attr(e, "xml:lang").or_else(|| attr(e, "lang"));
                }
            }
            "header" => {
                *in_header = true;
                st.skip_depth = 0;
            }
            "div" => {
                let ty = attr(e, "type").unwrap_or_default();
                if ty == "colophon" && !empty {
                    // "Written from Rome to Philemon, by Onesimus": not scripture.
                    st.heading = Some(String::new());
                    st.heading_depth = 1;
                } else if ty == "book" {
                    if attr(e, "eID").is_some() && attr(e, "sID").is_none() {
                        st.flush_book();
                    } else {
                        let id = attr(e, "osisID");
                        set_book(st, id.as_deref(), None, source, "OSIS");
                    }
                }
            }
            "chapter" => {
                if attr(e, "eID").is_some() && attr(e, "sID").is_none() {
                    st.flush_chapter();
                } else {
                    let id = attr(e, "osisID").or_else(|| attr(e, "osisRef"));
                    let n = attr(e, "n")
                        .and_then(|n| parse_num(&n).0)
                        .or_else(|| id.as_deref().and_then(|i| parse_osis_ref(i).1));
                    st.flush_chapter();
                    st.chapter = Some(Chapter {
                        number: n.unwrap_or(0),
                        ..Default::default()
                    });
                    if st.book.is_none() {
                        if let Some((b, _, _, _)) = id.as_deref().map(parse_osis_ref) {
                            set_book(st, b.as_deref(), None, source, "OSIS");
                            st.chapter = Some(Chapter {
                                number: n.unwrap_or(0),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
            "verse" => {
                if attr(e, "eID").is_some() && attr(e, "sID").is_none() {
                    st.flush_verse();
                } else {
                    let id = attr(e, "osisID");
                    let (b, c, v, ev) = id
                        .as_deref()
                        .map(parse_osis_ref)
                        .unwrap_or((None, None, None, None));
                    let n = attr(e, "n")
                        .and_then(|n| parse_num(&n).0)
                        .or(v)
                        .unwrap_or(0);
                    let end = attr(e, "n").and_then(|n| parse_num(&n).1).or(ev);
                    if st.book.is_none() {
                        set_book(st, b.as_deref(), None, source, "OSIS");
                    }
                    if let Some(c) = c {
                        if st.chapter.as_ref().map(|ch| ch.number) != Some(c) {
                            st.flush_chapter();
                            st.chapter = Some(Chapter {
                                number: c,
                                ..Default::default()
                            });
                        }
                    }
                    let milestone = attr(e, "sID").is_some() || empty;
                    st.start_verse(n, end.filter(|&x| x != n), milestone);
                    if empty && attr(e, "sID").is_none() {
                        // <verse osisID=".."/> with no content
                        st.milestone_verse = true;
                    }
                }
            }
            "note" => {
                let ty = attr(e, "type").unwrap_or_default();
                let kind = if ty.contains("cross") {
                    "cross-reference"
                } else {
                    "footnote"
                };
                st.note = Some((kind.into(), String::new()));
                st.note_depth = 1;
                if empty {
                    st.note = None;
                }
            }
            // A title before the first chapter is the book's, which is not kept.
            "title" if !empty && st.chapter.is_none() => st.skip_depth = 1,
            "title" if !empty => {
                st.heading = Some(String::new());
                st.heading_depth = 1;
                st.chapter_heading = attr(e, "type").as_deref() == Some("chapter");
            }
            "figure" if !empty => st.skip_depth = 1,
            // Quotation marks can be written as an attribute.
            "q" => st.push_text(&attr(e, "marker").unwrap_or_default()),
            "milestone" | "lb" | "l" | "lg" | "p" | "cell" | "item" => st.push_text(" "),
            _ => {}
        },
        XmlFormat::Zefania => match name {
            "XMLBIBLE" => {
                if bible.metadata.name.is_none() {
                    bible.metadata.name = attr(e, "biblename");
                }
            }
            "INFORMATION" => {
                if !empty {
                    *zef_info_depth = 1;
                }
            }
            "BIBLEBOOK" => {
                let num = attr(e, "bnumber").and_then(|n| n.trim().parse::<u16>().ok());
                let bname = attr(e, "bname");
                let bsname = attr(e, "bsname");
                let info = num
                    .and_then(books::by_zefania_number)
                    .or_else(|| bsname.as_deref().and_then(books::by_name))
                    .or_else(|| bname.as_deref().and_then(books::by_name));
                let code = info.map(|i| i.code.to_string()).or_else(|| bsname.clone());
                set_book(
                    st,
                    code.as_deref(),
                    bname.or_else(|| info.map(|i| i.name.to_string())),
                    source,
                    "Zefania",
                );
            }
            "CHAPTER" => {
                let n = attr(e, "cnumber")
                    .and_then(|n| parse_num(&n).0)
                    .unwrap_or(0);
                st.flush_chapter();
                st.chapter = Some(Chapter {
                    number: n,
                    ..Default::default()
                });
            }
            "VERS" => {
                let raw = attr(e, "vnumber").unwrap_or_default();
                let (s, en) = parse_num(&raw);
                st.start_verse(s.unwrap_or(0), en, false);
            }
            "CAPTION" | "HEADING" if !empty => {
                st.heading = Some(String::new());
                st.heading_depth = 1;
                st.chapter_heading = st.verse.is_none();
            }
            "NOTE" | "REMARK" | "XREF" => {
                let kind = if name == "XREF" {
                    "cross-reference"
                } else {
                    "footnote"
                };
                st.note = Some((kind.into(), String::new()));
                st.note_depth = 1;
            }
            "BR" => st.push_text(" "),
            _ => {}
        },
    }
}

fn handle_end(
    st: &mut State,
    format: XmlFormat,
    name: &str,
    in_header: &mut bool,
    zef_info_depth: &mut usize,
    bible: &mut Bible,
) {
    if *zef_info_depth > 0 {
        *zef_info_depth -= 1;
        if let Some(field) = st.meta_field.take() {
            let v = clean_text(&st.meta_buf);
            if !v.is_empty() {
                match field.as_str() {
                    "title" if bible.metadata.name.is_none() => bible.metadata.name = Some(v),
                    "identifier" if bible.metadata.abbreviation.is_none() => {
                        bible.metadata.abbreviation = Some(v)
                    }
                    "language" if bible.metadata.language.is_none() => {
                        bible.metadata.language = Some(v)
                    }
                    "rights" if bible.metadata.copyright.is_none() => {
                        bible.metadata.copyright = Some(v)
                    }
                    _ => {}
                }
            }
        }
        return;
    }
    if *in_header {
        if let Some(field) = st.meta_field.take() {
            let value = Some(clean_text(&st.meta_buf)).filter(|v| !v.is_empty());
            let target = match field.as_str() {
                "title" => &mut bible.metadata.name,
                "language" => &mut bible.metadata.language,
                _ => &mut bible.metadata.copyright,
            };
            if target.is_none() {
                *target = value;
            }
        }
        if name == "header" {
            *in_header = false;
            st.skip_depth = 0;
        }
        return;
    }
    if st.skip_depth > 0 {
        st.skip_depth -= 1;
        if st.skip_depth == 0 {
            if let Some(field) = st.meta_field.take() {
                let v = clean_text(&st.meta_buf);
                if field == "usx:h"
                    && st
                        .book
                        .as_ref()
                        .map(|b| {
                            b.name == b.code
                                || books::by_code(&b.code)
                                    .map(|i| i.name == b.name)
                                    .unwrap_or(true)
                        })
                        .unwrap_or(false)
                    && !v.is_empty()
                {
                    if let Some(b) = st.book.as_mut() {
                        b.name = v;
                    }
                }
            }
        }
        return;
    }
    if st.note.is_some() {
        st.note_depth = st.note_depth.saturating_sub(1);
        if st.note_depth == 0 {
            st.end_note();
        }
        return;
    }
    if st.heading.is_some() {
        st.heading_depth = st.heading_depth.saturating_sub(1);
        if st.heading_depth == 0 {
            st.end_heading();
        }
        return;
    }
    match (format, name) {
        (XmlFormat::Osis, "verse") => {
            if !st.milestone_verse {
                st.flush_verse();
            }
        }
        (XmlFormat::Osis, "chapter") => {}
        (XmlFormat::Osis, "div") => {}
        (XmlFormat::Zefania, "VERS") => st.flush_verse(),
        (XmlFormat::Zefania, "CHAPTER") => st.flush_chapter(),
        (XmlFormat::Zefania, "BIBLEBOOK") => st.flush_book(),
        (XmlFormat::Usx, "para") => {
            st.end_title();
            st.title = None;
            st.push_text(" ");
        }
        _ => {}
    }
}
