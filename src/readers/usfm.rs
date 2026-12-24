//! USFM reader: USFM 2 and 3, including nested markers written with `+`, word attributes and
//! milestones (as in unfoldingWord's aligned texts).

use crate::books;
use crate::model::{clean_text, Bible, Book, Chapter, Note, Verse};

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    /// A marker such as `\p`, or its closing form such as `\nd*`.
    Marker(String, bool),
    Text(String),
}

fn tokenize(s: &str) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let marker = rest
            .strip_prefix('\\')
            .map(|r| r.strip_prefix('+').unwrap_or(r))
            .filter(|r| r.starts_with(|c: char| c.is_ascii_alphabetic()));
        let Some(after) = marker else {
            // Text runs to the next backslash, which may turn out not to start a marker.
            let first = rest.chars().next().map_or(0, char::len_utf8);
            let end = rest[first..].find('\\').map_or(rest.len(), |i| first + i);
            if let Some(Tok::Text(t)) = out.last_mut() {
                t.push_str(&rest[..end]);
            } else {
                out.push(Tok::Text(rest[..end].to_string()));
            }
            rest = &rest[end..];
            continue;
        };
        let len = after
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .unwrap_or(after.len());
        let name = after[..len].to_ascii_lowercase();
        let after = &after[len..];
        if let Some(after) = milestone_end(after) {
            rest = after;
            continue;
        }
        if let Some(after) = after.strip_prefix('*') {
            // What follows `|` in a character style is attributes: \w gnat|strong="G2971"\w*
            if let (Some(Tok::Text(t)), false) = (out.last_mut(), is_note(&name)) {
                if let Some(i) = t.find('|') {
                    t.truncate(i);
                }
            }
            out.push(Tok::Marker(name, true));
            rest = after;
        } else {
            // One space after an opening marker separates it from the text.
            out.push(Tok::Marker(name, false));
            rest = after.strip_prefix(' ').unwrap_or(after);
        }
    }
    out
}

/// The text after a milestone, if a marker name is followed by one's ending: `\ts\*`,
/// `\qt-s |who="Pilate"\*`.
fn milestone_end(after: &str) -> Option<&str> {
    let t = after.trim_start();
    if let Some(rest) = t.strip_prefix("\\*") {
        return Some(rest);
    }
    let attributes = t.strip_prefix('|')?;
    let end = attributes.find('\\')?;
    attributes[end..].strip_prefix("\\*")
}

fn base(marker: &str) -> &str {
    marker.trim_end_matches(|c: char| c.is_ascii_digit())
}

/// Paragraph styles that are headings (USFM and USX).
pub(super) fn is_heading(marker: &str) -> bool {
    matches!(
        base(marker),
        "s" | "sr" | "sp" | "qa" | "ms" | "mr" | "r" | "sd" | "cl"
    )
}

/// Paragraph styles that are not scripture text: names, titles, introductions, remarks.
pub(super) fn is_skipped(marker: &str) -> bool {
    matches!(
        base(marker),
        "id" | "ide"
            | "usfm"
            | "sts"
            | "h"
            | "toc"
            | "toca"
            | "mt"
            | "mte"
            | "rem"
            | "restore"
            | "periph"
            | "cp"
            | "cd"
            | "lit"
            | "ie"
            | "ib"
            | "ili"
            | "io"
            | "iot"
            | "is"
            | "ip"
            | "ipi"
            | "im"
            | "imi"
            | "ipq"
            | "imq"
            | "ipr"
            | "ipc"
            | "iq"
            | "iex"
            | "imt"
            | "imte"
    )
}

/// Character styles whose content is not scripture text: pictures, alternate numbers, inline
/// cross-references, note categories.
pub(super) fn is_skipped_char(marker: &str) -> bool {
    matches!(
        marker,
        "fig" | "va" | "vp" | "ca" | "rq" | "cat" | "pro" | "ior"
    )
}

/// Character styles. Their text belongs to the paragraph they are in.
fn is_char(marker: &str) -> bool {
    matches!(
        marker,
        "add"
            | "bk"
            | "dc"
            | "em"
            | "it"
            | "bd"
            | "bdit"
            | "jmp"
            | "k"
            | "nd"
            | "ndx"
            | "no"
            | "ord"
            | "pn"
            | "png"
            | "addpn"
            | "qac"
            | "qs"
            | "qt"
            | "rb"
            | "ref"
            | "sc"
            | "sig"
            | "sls"
            | "sup"
            | "tl"
            | "w"
            | "wa"
            | "wg"
            | "wh"
            | "wj"
            | "wr"
            | "xt"
            | "lik"
            | "liv"
            | "litl"
            | "iqt"
            | "fv"
            | "efm"
    )
}

fn is_note(m: &str) -> bool {
    matches!(m, "f" | "fe" | "x" | "ef" | "ex")
}

/// What the current paragraph is.
#[derive(Default, PartialEq)]
enum Para {
    /// Scripture.
    #[default]
    Text,
    Heading,
    /// A psalm title, `\d`. Some texts number it as (part of) verse 1.
    Title,
    /// A line whose content is used elsewhere, such as `\h` for the book's name.
    Field(String),
    Skip,
}

#[derive(Default)]
struct Builder {
    books: Vec<Book>,
    book: Option<Book>,
    chapter: Option<Chapter>,
    verse: Option<Verse>,
    /// Text of the current verse.
    text: String,
    para: Para,
    /// Text of the current heading, title or field.
    line: String,
    note: Option<(&'static str, String)>,
    /// The marker of an element being left out.
    skip: Option<String>,
    sidebar: bool,
    /// Headings and the notes in them, which belong to whichever verse has the next text.
    headings: Vec<String>,
    notes: Vec<Note>,
    /// A psalm title that was numbered as part of the current verse.
    verse_title: String,
    title_has_verse: bool,
    id: String,
    names: [Option<String>; 2],
}

impl Builder {
    fn push_text(&mut self, t: &str) {
        if self.sidebar || self.skip.is_some() {
            return;
        }
        if let Some((_, note)) = self.note.as_mut() {
            note.push_str(t);
            return;
        }
        match self.para {
            Para::Skip => {}
            Para::Text => {
                if let Some(v) = self.verse.as_mut() {
                    if !t.trim().is_empty() {
                        v.headings.append(&mut self.headings);
                        v.notes.append(&mut self.notes);
                    }
                    self.text.push_str(t);
                }
            }
            _ => self.line.push_str(t),
        }
    }

    /// Ends the current paragraph if it is not scripture.
    fn end_line(&mut self) {
        let line = clean_text(&std::mem::take(&mut self.line).replace("//", " "));
        let has_verse = std::mem::take(&mut self.title_has_verse);
        match std::mem::take(&mut self.para) {
            Para::Heading | Para::Title if line.is_empty() => {}
            Para::Title if has_verse => self.verse_title = line,
            Para::Heading | Para::Title => self.headings.push(line),
            Para::Field(m) => match m.as_str() {
                "id" => self.id = line,
                "h" => self.names[0] = Some(line),
                _ => {
                    self.names[1].get_or_insert(line);
                }
            },
            Para::Text | Para::Skip => {}
        }
    }

    fn end_note(&mut self) {
        let Some((kind, body)) = self.note.take() else {
            return;
        };
        // The first word is the caller: + (automatic), - (none) or a letter.
        let body = body.trim_start();
        let body = match body.split_once(char::is_whitespace) {
            Some((caller, rest)) if caller.chars().count() == 1 => rest,
            _ => body,
        };
        let note = Note {
            kind: kind.into(),
            text: clean_text(body),
        };
        if note.text.is_empty() {
            return;
        }
        match self.verse.as_mut() {
            Some(v) if self.para != Para::Heading => v.notes.push(note),
            _ => self.notes.push(note),
        }
    }

    fn end_verse(&mut self) {
        self.end_note();
        if let Some(mut v) = self.verse.take() {
            v.text = clean_text(&self.text.replace('~', " ").replace("//", " "));
            let title = std::mem::take(&mut self.verse_title);
            let psalms = self.id.to_ascii_uppercase().starts_with("PS");
            v.add_title(title, psalms);
            if let Some(ch) = self.chapter.as_mut() {
                ch.push_verse(v);
            }
        }
        self.text.clear();
    }

    fn end_chapter(&mut self) {
        self.end_line();
        self.end_verse();
        if let (Some(ch), Some(b)) = (self.chapter.take(), self.book.as_mut()) {
            b.chapters.push(ch);
        }
    }

    fn end_book(&mut self, source: &str, bible: &mut Bible) {
        self.end_chapter();
        self.notes.clear();
        let Some(mut b) = self.book.take() else {
            return;
        };
        b.add_closing(&mut self.headings);
        let id = std::mem::take(&mut self.id);
        let (code, rest) = id.split_once(' ').unwrap_or((&id, ""));
        let code = code.to_ascii_uppercase();
        let info = books::by_code(&code);
        if info.is_none() && !code.is_empty() && b.verse_count() > 0 {
            bible.warn(format!("unknown USFM book code {code} in {source}"));
        }
        let [h, toc] = std::mem::take(&mut self.names);
        b.name = [h, toc]
            .into_iter()
            .flatten()
            .find(|n| !n.is_empty())
            .or_else(|| info.map(|i| i.name.to_string()))
            .unwrap_or_else(|| rest.trim_start_matches('-').trim().to_string());
        b.code = info.map(|i| i.code.to_string()).unwrap_or(code);
        if bible.metadata.name.is_none() {
            (bible.metadata.name, bible.metadata.abbreviation) = name_from_id(rest);
        }
        self.books.push(b);
    }

    fn start_verse(&mut self, number: &str) {
        let in_title = self.para == Para::Title;
        self.end_line();
        self.end_verse();
        if in_title {
            self.para = Para::Title;
            self.title_has_verse = true;
        }
        let (start, end_number) = parse_verse_number(number);
        self.chapter.get_or_insert_with(|| Chapter {
            number: 1,
            ..Default::default()
        });
        self.verse = Some(Verse {
            number: start.unwrap_or(0),
            end_number,
            headings: std::mem::take(&mut self.headings),
            notes: std::mem::take(&mut self.notes),
            ..Default::default()
        });
    }
}

/// Parses a verse number or range such as `16`, `1-2`, `1,2` or `3a`.
fn parse_verse_number(s: &str) -> (Option<u16>, Option<u16>) {
    let digits = |s: &str| {
        let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        s[..end].parse::<u16>().ok()
    };
    let start = digits(s);
    let end = s
        .find(['-', ',', '\u{2013}'])
        .and_then(|i| digits(s[i..].trim_start_matches(['-', ',', '\u{2013}'])));
    (start, end.filter(|e| Some(*e) != start))
}

/// The translation's name, where an `\id` line gives it in one of the two usual ways:
/// `\id GEN - Berean Standard Bible` and `\id GEN World English Bible (WEB)`. Anything else on
/// the line may be a file name, a date or the book's name.
fn name_from_id(rest: &str) -> (Option<String>, Option<String>) {
    let rest = rest.trim();
    if let Some((name, abbreviation)) = rest.strip_suffix(')').and_then(|r| r.rsplit_once(" (")) {
        let plain = |s: &str| !s.is_empty() && !s.contains(|c: char| c.is_ascii_digit());
        if plain(name)
            && plain(abbreviation)
            && !abbreviation.contains(|c: char| c.is_whitespace() || c.is_lowercase())
        {
            return (
                Some(name.trim_start_matches(['-', ' ']).to_string()),
                Some(abbreviation.to_string()),
            );
        }
    }
    let name = rest.strip_prefix('-').map(str::trim);
    (name.filter(|n| !n.is_empty()).map(String::from), None)
}

/// Reads one or more USFM books from text.
pub fn parse_usfm(text: &str, source: &str, bible: &mut Bible) {
    let mut st = Builder::default();
    let mut toks = tokenize(text.trim_start_matches('\u{feff}'))
        .into_iter()
        .peekable();
    while let Some(tok) = toks.next() {
        let (m, closing) = match tok {
            Tok::Text(t) => {
                st.push_text(&t);
                continue;
            }
            Tok::Marker(m, closing) => (m, closing),
        };
        let m = m.as_str();
        if m == "esb" || m == "esbe" {
            // A sidebar, up to \esbe.
            st.sidebar = m == "esb" && !closing;
            continue;
        }
        if st.sidebar && !matches!(m, "id" | "c") {
            continue;
        }
        st.sidebar = false;
        if closing {
            if st.skip.as_deref() == Some(m) {
                st.skip = None;
            } else if is_note(m) {
                st.end_note();
            }
            continue;
        }
        // An element that was never closed ends with its paragraph.
        let new_line = !is_char(m) && !is_skipped_char(m) && !is_note(m);
        if st.note.is_some() {
            // Inside a note, \ft, \fq and so on only change style.
            if !matches!(m, "id" | "c" | "v" | "p") {
                if is_skipped_char(m) {
                    st.skip = Some(m.to_string());
                } else if !is_char(m) {
                    st.push_text(" ");
                }
                continue;
            }
            st.skip = None;
            st.end_note();
        }
        if new_line {
            st.skip = None;
        }
        // The number after \c or \v.
        let mut number = || {
            let Some(Tok::Text(t)) = toks.peek_mut() else {
                return String::new();
            };
            let trimmed = t.trim_start();
            let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
            let n = trimmed[..end].to_string();
            *t = trimmed[end..].to_string();
            n
        };
        match m {
            "id" => {
                st.end_book(source, bible);
                st.book = Some(Book::default());
                st.para = Para::Field("id".into());
            }
            "c" => {
                let n = number();
                st.end_chapter();
                st.chapter = Some(Chapter {
                    number: parse_verse_number(&n).0.unwrap_or(0),
                    ..Default::default()
                });
            }
            "v" => {
                let n = number();
                st.start_verse(&n);
            }
            _ if is_note(m) => {
                let kind = if m.ends_with('x') {
                    "cross-reference"
                } else {
                    "footnote"
                };
                st.note = Some((kind, String::new()));
            }
            _ if is_skipped_char(m) => st.skip = Some(m.to_string()),
            _ if is_char(m) => {}
            _ => {
                st.end_line();
                st.para = if m == "d" {
                    Para::Title
                } else if is_heading(m) {
                    Para::Heading
                } else if matches!(m, "h" | "h1" | "toc1" | "toc2") {
                    Para::Field(m.trim_end_matches('1').to_string())
                } else if is_skipped(m) {
                    Para::Skip
                } else {
                    // Paragraphs, poetry, lists, tables, and markers not known here.
                    Para::Text
                };
                st.push_text(" ");
            }
        }
    }
    st.end_book(source, bible);
    bible.books.append(&mut st.books);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Bible {
        let mut b = Bible::default();
        parse_usfm(text, "test", &mut b);
        b.normalize();
        b
    }

    fn verse(b: &Bible, c: u16, v: u16) -> &Verse {
        b.books[0].chapter(c).unwrap().verse(v).unwrap()
    }

    #[test]
    fn aligned_text_has_no_alignment_data() {
        let b = read(
            "\\id GEN EN_ULT en_English_ltr\n\\usfm 3.0\n\\h Genesis\n\\ts\\*\n\\c 1\n\\p\n\
             \\v 1 \\zaln-s |x-strong=\"b:H7225\" x-content=\"בראשית\"\\*\\w In|x-occurrence=\"1\"\\w*\n\
             \\w the|x-occurrence=\"1\"\\w*\n\\w beginning|x-occurrence=\"1\"\\w*\\zaln-e\\*,\n\
             \\qt-s |who=\"God\"\\*\\w God|x-occurrence=\"1\"\\w*\\qt-e\\* spoke.\n",
        );
        assert_eq!(verse(&b, 1, 1).text, "In the beginning, God spoke.");
        assert_eq!(b.books[0].name, "Genesis");
        assert_eq!(b.metadata.name, None);
    }

    #[test]
    fn character_styles_keep_spacing() {
        let b = read(
            "\\id PSA\n\\c 1\n\\q1\n\\v 1 The L\\sc ord\\sc* (\\add is\\add*) \\nd God\\nd*:\\va 2\\va* \
             he\\fig A map|src=\"a.jpg\"\\fig* said//so~then.\\rq Is 1:1\\rq*\n\\q2 \\+w And|strong=\"H1\"\\+w* \\tl amen\\tl*\n",
        );
        assert_eq!(
            verse(&b, 1, 1).text,
            "The Lord (is) God: he said so then. And amen"
        );
    }

    #[test]
    fn headings_go_with_the_text_after_them() {
        let b = read(
            "\\id GEN - Test Bible\n\\c 1\n\\s1 First\n\\p\n\\v 1 One.\n\\s1 Second\\f + \\ft A note.\\f*\n\\p\n\
             \\v 2 Two,\n\\s1 Inside\n\\p still two.\n\\v 3a Three\n\\v 3b and more.\n\\v 4-5 Joined.\n\\d The end.\n",
        );
        assert_eq!(b.metadata.name.as_deref(), Some("Test Bible"));
        assert_eq!(verse(&b, 1, 1).headings, ["First"]);
        assert_eq!(verse(&b, 1, 2).headings, ["Second", "Inside"]);
        assert_eq!(verse(&b, 1, 2).notes[0].text, "A note.");
        assert_eq!(verse(&b, 1, 2).text, "Two, still two.");
        assert_eq!(verse(&b, 1, 3).text, "Three and more.");
        assert_eq!(verse(&b, 1, 5).text, "Joined.");
        assert_eq!(verse(&b, 1, 5).headings, ["The end."]);
    }

    #[test]
    fn psalm_titles() {
        // Over more than one line; numbered as part of verse 1; and as the whole of verse 1.
        let b = read(
            "\\id PSA\n\\c 3\n\\d A psalm\nof David.\n\\q1\n\\v 1 Lord,\n\\c 4\n\\d \\v 1 For the leader.\n\
             \\q1 Answer me.\n\\c 5\n\\d\n\\v 1 For the flutes.\n\\q1\n\\v 2 Hear.\n",
        );
        assert_eq!(verse(&b, 3, 1).headings, ["A psalm of David."]);
        assert_eq!(verse(&b, 3, 1).text, "Lord,");
        assert_eq!(verse(&b, 4, 1).headings, ["For the leader."]);
        assert_eq!(verse(&b, 4, 1).text, "Answer me.");
        assert_eq!(verse(&b, 5, 1).text, "For the flutes.");
        assert_eq!(verse(&b, 5, 2).text, "Hear.");
        // Elsewhere the same markup can hold the verse's own first words.
        let b = read("\\id ZEC\n\\c 12\n\\d \\v 1 The burden.\n\\p Thus says the Lord.\n");
        assert_eq!(verse(&b, 12, 1).text, "The burden. Thus says the Lord.");
    }

    #[test]
    fn names_from_id_lines() {
        let name = |s| name_from_id(s).0;
        assert_eq!(
            name_from_id("World English Bible (WEB)"),
            (Some("World English Bible".into()), Some("WEB".into()))
        );
        assert_eq!(name("- Some Bible").as_deref(), Some("Some Bible"));
        assert_eq!(name("Genesis"), None);
        assert_eq!(name("Autogenerated BSB by bsb2usfm"), None);
        assert_eq!(name("40-MAT-web.sfm World English Bible (WEB)"), None);
    }
}
