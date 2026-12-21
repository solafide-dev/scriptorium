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
    pending_d: Option<String>,
    pending_d_text: Option<String>,
    d_had_verse: bool,
}

impl State {
    fn flush_verse(&mut self) {
        if let Some(mut v) = self.verse.take() {
            v.text = clean_text(&self.text);
            if let Some(ch) = self.chapter.as_mut() {
                ch.verses.push(v);
            } else if let Some(b) = self.book.as_mut() {
                // Verse outside a chapter (single-chapter books sometimes omit it).
                if b.chapters.is_empty() {
                    b.chapters.push(Chapter {
                        number: 1,
                        ..Default::default()
                    });
                }
                b.chapters.last_mut().unwrap().verses.push(v);
            }
        }
        self.text.clear();
        self.milestone_verse = false;
    }

    fn flush_chapter(&mut self) {
        self.flush_verse();
        if let Some(mut ch) = self.chapter.take() {
            ch.headings.append(&mut self.pending_headings);
            if let Some(b) = self.book.as_mut() {
                b.chapters.push(ch);
            }
        }
    }

    fn flush_book(&mut self) {
        self.flush_chapter();
        if !self.pending_headings.is_empty() {
            self.pending_headings.clear();
        }
        if let Some(b) = self.book.take() {
            self.books.push(b);
        }
    }

    fn start_verse(&mut self, number: u16, end_number: Option<u16>, milestone: bool) {
        if let Some(d) = self.pending_d.take() {
            // A verse begins inside a `d` paragraph: the title is the verse text.
            self.flush_verse();
            self.d_had_verse = true;
            self.pending_d_text = Some(d);
        }
        self.flush_verse();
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
        if let Some(d) = self.pending_d_text.take() {
            self.text.push_str(&d);
            self.text.push(' ');
        }
        self.verse = Some(v);
        self.milestone_verse = milestone;
    }

    fn push_text(&mut self, t: &str) {
        if self.skip_depth > 0 {
            return;
        }
        if let Some(d) = self.pending_d.as_mut() {
            d.push_str(t);
            return;
        }
        if let Some(h) = self.heading.as_mut() {
            h.push_str(t);
            return;
        }
        if let Some((_, n)) = self.note.as_mut() {
            n.push_str(t);
            return;
        }
        if let Some(f) = self.meta_field.as_mut() {
            let _ = f;
            self.meta_buf.push_str(t);
            return;
        }
        if self.verse.is_some() {
            self.text.push_str(t);
        }
    }

    fn end_heading(&mut self) {
        if let Some(h) = self.heading.take() {
            let h = clean_text(&h);
            if h.is_empty() {
                return;
            }
            match self.verse.as_mut() {
                Some(v) => v.headings.push(h),
                None => self.pending_headings.push(h),
            }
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
    let mut st = State::default();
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
    if st.heading.is_some() {
        if !empty {
            st.heading_depth += 1;
        }
        // Notes inside headings are dropped with the heading's markup.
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
                if is_usx_heading(&style) {
                    st.heading = Some(String::new());
                    st.heading_depth = 1;
                } else if style == "d" {
                    // A psalm title. Some USX files number it as a verse (`<verse number="1"/>`
                    // inside the `d` paragraph); then it is kept as that verse, as in the USFM.
                    st.pending_d = Some(String::new());
                    st.d_had_verse = false;
                } else if is_usx_skip(&style) {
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
            "table" | "row" | "cell" => st.push_text(" "),
            _ => st.push_text(""),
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
                if ty == "book" {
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
                        .or_else(|| id.as_deref().and_then(|i| parse_osis_ref(i).2));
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
            "title" => {
                st.heading = Some(String::new());
                st.heading_depth = 1;
                if empty {
                    st.heading = None;
                }
            }
            "milestone" | "lb" => st.push_text(" "),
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
            "CAPTION" | "HEADING" => {
                st.heading = Some(String::new());
                st.heading_depth = 1;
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

fn is_usx_heading(style: &str) -> bool {
    let s = style.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(s, "s" | "sr" | "sp" | "qa" | "ms" | "mr" | "r" | "sd")
}

fn is_usx_skip(style: &str) -> bool {
    let s = style.trim_end_matches(|c: char| c.is_ascii_digit());
    matches!(
        s,
        "h" | "toc"
            | "toca"
            | "mt"
            | "mte"
            | "imt"
            | "rem"
            | "ie"
            | "iot"
            | "io"
            | "is"
            | "ip"
            | "im"
            | "ipi"
            | "imi"
            | "ipq"
            | "imq"
            | "ipr"
            | "iq"
            | "ib"
            | "iex"
            | "imte"
    )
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
            if let Some((kind, body)) = st.note.take() {
                let body = clean_text(&body);
                if let Some(v) = st.verse.as_mut() {
                    if !body.is_empty() {
                        v.notes.push(Note { kind, text: body });
                    }
                }
            }
        }
        return;
    }
    if st.heading.is_some() {
        st.heading_depth = st.heading_depth.saturating_sub(1);
        if st.heading_depth == 0 {
            let h = st
                .heading
                .take()
                .map(|h| clean_text(&h))
                .unwrap_or_default();
            if !h.is_empty() {
                let is_book_title = format == XmlFormat::Osis && false;
                let _ = is_book_title;
                match st.verse.as_mut() {
                    Some(v) if !st.text.trim().is_empty() => v.headings.push(h),
                    Some(_) => st.pending_headings.push(h),
                    None => {
                        if format == XmlFormat::Zefania {
                            if let Some(ch) = st.chapter.as_mut() {
                                ch.headings.push(h);
                                return;
                            }
                        }
                        st.pending_headings.push(h)
                    }
                }
            }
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
            if let Some(d) = st.pending_d.take() {
                let d = clean_text(&d);
                if !d.is_empty() {
                    match st.verse.as_mut() {
                        Some(v) => v.headings.push(d),
                        None => st.pending_headings.push(d),
                    }
                }
            } else if st.d_had_verse {
                st.d_had_verse = false;
            }
            st.push_text(" ");
        }
        _ => {}
    }
}
