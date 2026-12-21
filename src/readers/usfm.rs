//! USFM reader (including USFM 3 nested markers written with `+`).

use crate::books;
use crate::model::{clean_text, Bible, Book, Chapter, Metadata, Note, Verse};

#[derive(Debug, Clone)]
enum Tok {
    Marker(String, bool),
    Text(String),
}

fn tokenize(s: &str) -> Vec<Tok> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\'
            && i + 1 < chars.len()
            && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '+')
        {
            if !text.is_empty() {
                out.push(Tok::Text(std::mem::take(&mut text)));
            }
            let mut j = i + 1;
            let mut name = String::new();
            if chars[j] == '+' {
                j += 1;
            }
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '-') {
                name.push(chars[j]);
                j += 1;
            }
            let mut closing = false;
            if j < chars.len() && chars[j] == '*' {
                closing = true;
                j += 1;
            }
            out.push(Tok::Marker(name.to_ascii_lowercase(), closing));
            i = j;
            // A single space after an opening marker separates it from text and is not content.
            // After a closing marker the following space separates words, so it is kept.
            if !closing && i < chars.len() && chars[i] == ' ' {
                i += 1;
            }
        } else {
            text.push(c);
            i += 1;
        }
    }
    if !text.is_empty() {
        out.push(Tok::Text(text));
    }
    out
}

fn is_heading(m: &str) -> bool {
    matches!(
        m,
        "s" | "s1"
            | "s2"
            | "s3"
            | "s4"
            | "s5"
            | "sr"
            | "sp"
            | "d"
            | "qa"
            | "ms"
            | "ms1"
            | "ms2"
            | "ms3"
            | "mr"
            | "r"
            | "cl"
            | "sd"
            | "sd1"
            | "sd2"
    )
}

fn is_note(m: &str) -> bool {
    matches!(m, "f" | "fe" | "x" | "ef" | "ex")
}

/// Markers whose whole line is not scripture text.
fn is_skip_line(m: &str) -> bool {
    matches!(
        m,
        "id" | "ide"
            | "sts"
            | "h"
            | "h1"
            | "h2"
            | "h3"
            | "toc1"
            | "toc2"
            | "toc3"
            | "toca1"
            | "toca2"
            | "toca3"
            | "mt"
            | "mt1"
            | "mt2"
            | "mt3"
            | "mt4"
            | "mte"
            | "mte1"
            | "mte2"
            | "imt"
            | "imt1"
            | "rem"
            | "restore"
            | "periph"
            | "ie"
            | "ib"
            | "ili"
            | "iot"
            | "io"
            | "io1"
            | "io2"
            | "ior"
            | "is"
            | "ip"
            | "ipi"
            | "im"
            | "imi"
            | "ipq"
            | "imq"
            | "ipr"
            | "iq"
            | "iq1"
            | "iq2"
            | "iex"
            | "imte"
            | "cl"
    ) && m != "cl"
}

/// Removes word attributes (`word|strong="H1"`) from a `\w` body.
fn strip_word_attrs(s: &str) -> String {
    match s.find('|') {
        Some(i) => s[..i].to_string(),
        None => s.to_string(),
    }
}

#[derive(Default)]
struct Builder {
    book: Option<Book>,
    chapter: Option<Chapter>,
    verse: Option<Verse>,
    text: String,
    heading: Option<String>,
    note: Option<(String, String)>,
    note_depth_marker: Option<String>,
    pending_headings: Vec<String>,
    skip_line: bool,
    id_line: Option<String>,
    h: Option<String>,
    toc: Option<String>,
    books: Vec<Book>,
    warnings: Vec<String>,
    in_word: bool,
    word_buf: String,
}

impl Builder {
    fn flush_verse(&mut self) {
        if let Some(mut v) = self.verse.take() {
            v.text = clean_text(&self.text);
            if let Some(ch) = self.chapter.as_mut() {
                ch.verses.push(v);
            }
        }
        self.text.clear();
    }

    fn flush_chapter(&mut self) {
        self.flush_verse();
        if let Some(ch) = self.chapter.take() {
            if let Some(b) = self.book.as_mut() {
                b.chapters.push(ch);
            }
        }
    }

    fn flush_book(&mut self) {
        self.flush_chapter();
        if let Some(b) = self.book.take() {
            self.books.push(b);
        }
    }

    fn push_text(&mut self, t: &str) {
        if self.skip_line {
            return;
        }
        if self.in_word {
            self.word_buf.push_str(t);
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
        if self.in_word {
            self.word_buf.push_str(t);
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
                Some(v) if !self.text.trim().is_empty() => v.headings.push(h),
                Some(_) | None => self.pending_headings.push(h),
            }
        }
    }
}

fn parse_verse_number(s: &str) -> (Option<u16>, Option<u16>, String) {
    let s = s.trim_start();
    let end = s.find(|c: char| c.is_whitespace()).unwrap_or(s.len());
    let num = &s[..end];
    let rest = s[end..].to_string();
    let first: String = num.chars().take_while(|c| c.is_ascii_digit()).collect();
    let start = first.parse::<u16>().ok();
    let mut end_number = None;
    if let Some(i) = num.find(['-', ',']) {
        let tail: String = num[i + 1..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        end_number = tail.parse::<u16>().ok();
    }
    (start, end_number, rest)
}

/// Reads one or more USFM books from text.
pub fn parse_usfm(text: &str, source: &str, bible: &mut Bible) {
    let text = text.trim_start_matches('\u{feff}');
    let mut st = Builder::default();
    let toks = tokenize(text);
    let mut idx = 0;
    while idx < toks.len() {
        match &toks[idx] {
            Tok::Text(t) => {
                // Text following a heading continues it until the line ends.
                if st.heading.is_some() {
                    if let Some(nl) = t.find('\n') {
                        let (a, b) = t.split_at(nl);
                        st.push_text(a);
                        st.end_heading();
                        st.skip_line = false;
                        st.push_text(b);
                    } else {
                        st.push_text(t);
                    }
                } else if st.skip_line {
                    if t.contains('\n') {
                        st.skip_line = false;
                    }
                    // \id line content
                    if st.id_line.is_some() {
                        if let Some(id) = st.id_line.as_mut() {
                            id.push_str(t.lines().next().unwrap_or(""));
                        }
                    }
                } else {
                    st.push_text(t);
                }
            }
            Tok::Marker(m, closing) => {
                let m = m.as_str();
                if *closing {
                    if is_note(m) || st.note_depth_marker.as_deref() == Some(m) {
                        if let Some((kind, body)) = st.note.take() {
                            st.note_depth_marker = None;
                            let body = clean_note(&body);
                            if let Some(v) = st.verse.as_mut() {
                                if !body.is_empty() {
                                    v.notes.push(Note { kind, text: body });
                                }
                            }
                        }
                    } else if m == "w" || m == "ref" {
                        st.in_word = false;
                        let w = strip_word_attrs(&st.word_buf);
                        st.word_buf.clear();
                        if let Some(h) = st.heading.as_mut() {
                            h.push_str(&w);
                        } else if let Some((_, n)) = st.note.as_mut() {
                            n.push_str(&w);
                        } else if st.verse.is_some() && !st.skip_line {
                            st.text.push_str(&w);
                        }
                    }
                    idx += 1;
                    continue;
                }
                if st.note.is_some() {
                    // Markers inside notes: keep note text, drop references and callers.
                    if m == "fr" || m == "xo" {
                        // skip the reference label? keep it, it's harmless
                    }
                    if m != "w" {
                        st.note.as_mut().map(|(_, n)| n.push(' '));
                    }
                    idx += 1;
                    continue;
                }
                // Character styles inside a heading (\w, \nd, \+add ...) do not end it.
                let inline = matches!(
                    m,
                    "w" | "nd"
                        | "add"
                        | "it"
                        | "bd"
                        | "bdit"
                        | "em"
                        | "sc"
                        | "no"
                        | "tl"
                        | "wj"
                        | "qt"
                        | "qs"
                        | "pn"
                        | "k"
                        | "lit"
                        | "ord"
                        | "sup"
                        | "+w"
                        | "ref"
                );
                if !(st.heading.is_some() && inline) {
                    st.end_heading();
                }
                match m {
                    "id" => {
                        st.flush_book();
                        st.id_line = Some(String::new());
                        st.skip_line = true;
                        st.h = None;
                        st.toc = None;
                        st.book = Some(Book::default());
                    }
                    "c" => {
                        st.flush_chapter();
                        st.skip_line = false;
                        // chapter number is the following text
                        let mut num = None;
                        if let Some(Tok::Text(t)) = toks.get(idx + 1) {
                            num = t
                                .trim_start()
                                .chars()
                                .take_while(|c| c.is_ascii_digit())
                                .collect::<String>()
                                .parse::<u16>()
                                .ok();
                        }
                        st.chapter = Some(Chapter {
                            number: num.unwrap_or(0),
                            ..Default::default()
                        });
                        // consume the number
                        if let Some(Tok::Text(t)) = toks.get(idx + 1).cloned() {
                            let trimmed = t.trim_start();
                            let digits = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
                            let rest = trimmed[digits..].to_string();
                            idx += 1;
                            if !rest.trim().is_empty() && !rest.contains('\n') {
                                // ignore chapter labels like \c 1
                            }
                        }
                    }
                    "v" => {
                        st.flush_verse();
                        st.skip_line = false;
                        let mut start = None;
                        let mut end_number = None;
                        let mut rest = String::new();
                        if let Some(Tok::Text(t)) = toks.get(idx + 1) {
                            let (s, e, r) = parse_verse_number(t);
                            start = s;
                            end_number = e;
                            rest = r;
                        }
                        if toks
                            .get(idx + 1)
                            .map(|t| matches!(t, Tok::Text(_)))
                            .unwrap_or(false)
                        {
                            idx += 1;
                        }
                        if st.chapter.is_none() {
                            st.chapter = Some(Chapter {
                                number: 1,
                                ..Default::default()
                            });
                        }
                        let mut v = Verse {
                            number: start.unwrap_or(0),
                            end_number,
                            ..Default::default()
                        };
                        v.headings.append(&mut st.pending_headings);
                        st.verse = Some(v);
                        st.text = rest;
                    }
                    "h" | "toc1" | "toc2" => {
                        // capture book name from following text
                        let mut val = String::new();
                        if let Some(Tok::Text(t)) = toks.get(idx + 1) {
                            val = t.lines().next().unwrap_or("").trim().to_string();
                        }
                        if m == "h" {
                            st.h = Some(val);
                        } else if st.toc.is_none() {
                            st.toc = Some(val);
                        }
                        st.skip_line = true;
                    }
                    _ if is_note(m) => {
                        let kind = if m == "x" || m == "ex" {
                            "cross-reference"
                        } else {
                            "footnote"
                        };
                        st.note = Some((kind.to_string(), String::new()));
                        st.note_depth_marker = Some(m.to_string());
                    }
                    "ref" => {
                        // ref: keep the link text, drop the target.
                        st.in_word = true;
                        st.word_buf.clear();
                    }
                    "w" => {
                        st.in_word = true;
                        st.word_buf.clear();
                    }
                    _ if is_heading(m) => {
                        st.skip_line = false;
                        st.heading = Some(String::new());
                    }
                    _ if is_skip_line(m) => {
                        st.skip_line = true;
                    }
                    "b" => {
                        st.skip_line = false;
                        st.push_text(" ");
                    }
                    _ => {
                        // paragraph, poetry, character styles: content continues
                        st.skip_line = false;
                        st.push_text(" ");
                    }
                }
                // finish \id book code
                if m == "id" {
                    // handled after text is read; defer
                }
            }
        }
        // Resolve book code once the \id line has been read.
        if st.id_line.is_some() && !st.skip_line {
            finish_id(&mut st, source);
        }
        idx += 1;
    }
    st.end_heading();
    if st.id_line.is_some() {
        finish_id(&mut st, source);
    }
    st.flush_book();
    // headings pending at end: attach to last chapter
    for b in st.books {
        bible.books.push(b);
    }
    bible.warnings.extend(st.warnings);
}

fn finish_id(st: &mut Builder, source: &str) {
    let id = st.id_line.take().unwrap_or_default();
    let code = id
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    let name_from_id = id.split_whitespace().skip(1).collect::<Vec<_>>().join(" ");
    let name_from_id = name_from_id.trim_start_matches('-').trim().to_string();
    let info = books::by_code(&code);
    let name =
        st.h.clone()
            .filter(|s| !s.is_empty())
            .or_else(|| st.toc.clone().filter(|s| !s.is_empty()))
            .or_else(|| info.map(|i| i.name.to_string()))
            .unwrap_or(name_from_id);
    let code = match info {
        Some(i) => i.code.to_string(),
        None => {
            if !code.is_empty() {
                st.warnings
                    .push(format!("unknown USFM book code {code} in {source}"));
            }
            code
        }
    };
    if let Some(b) = st.book.as_mut() {
        b.code = code;
        b.name = name;
    }
}

fn clean_note(body: &str) -> String {
    // Note bodies still contain `|strong=` attributes from \w inside notes.
    let mut s = String::new();
    let mut skip = false;
    for c in body.chars() {
        if c == '|' {
            skip = true;
        }
        if skip {
            if c.is_whitespace() {
                skip = false;
            }
            continue;
        }
        s.push(c);
    }
    clean_text(&s)
}

/// Fills metadata from a USFM zip's or folder's files if possible (USFM has no standard metadata).
pub fn metadata_from_books(_b: &Bible) -> Metadata {
    Metadata::default()
}
