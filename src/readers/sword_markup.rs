//! Turns the markup of one SWORD entry (OSIS, GBF, ThML or none) into plain text, headings and
//! notes.

use crate::model::{clean_text, Note};

/// The markup a module's entries are written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Markup {
    /// OSIS XML.
    Osis,
    /// General Bible Format, such as `<FI>` and `<CM>`.
    Gbf,
    /// Theological Markup Language, close to HTML. Also used for modules that name no markup.
    Thml,
}

/// What an entry holds.
#[derive(Debug, Default, PartialEq)]
pub struct Entry {
    /// The verse text.
    pub text: String,
    /// Titles and section headings.
    pub headings: Vec<String>,
    /// Footnotes and cross-references.
    pub notes: Vec<Note>,
}

/// Where text is going while inside an element.
enum Sink {
    Heading,
    Note(&'static str),
    Skip,
}

struct Open {
    /// The tag that ends this element.
    end: String,
    /// How many elements of the same name are open inside it.
    depth: usize,
    sink: Sink,
    text: String,
}

struct Tag<'a> {
    name: &'a str,
    body: &'a str,
    closing: bool,
    empty: bool,
}

impl Tag<'_> {
    fn attr(&self, name: &str) -> Option<&str> {
        tag_attr(self.body, name)
    }
}

/// Finds an attribute value in a tag body.
pub(super) fn tag_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let before_ok = i == 0 || rest.as_bytes()[i - 1].is_ascii_whitespace();
        rest = &rest[i + name.len()..];
        if let (true, Some(v)) = (before_ok, rest.trim_start().strip_prefix('=')) {
            let v = v.trim_start();
            let quote = v.chars().next().filter(|q| matches!(q, '"' | '\''))?;
            return v[1..].split_once(quote).map(|(v, _)| v);
        }
    }
    None
}

/// Reads the tag at the start of `s` (which starts with `<`). Something in angle brackets that
/// does not look like a tag, such as `<Υἱοῦ Θεοῦ>`, is text.
fn read_tag(s: &str) -> Option<(Tag<'_>, &str)> {
    let (inner, rest) = s[1..].split_once('>')?;
    let closing = inner.starts_with('/');
    let body = inner.trim_start_matches('/');
    if !body.starts_with(|c: char| c.is_ascii_alphabetic() || c == '!' || c == '?')
        || body.contains('<')
    {
        return None;
    }
    let empty = body.ends_with('/');
    let body = body.trim_end_matches('/');
    let name = body.split_whitespace().next().unwrap_or("");
    Some((
        Tag {
            name,
            body,
            closing,
            empty,
        },
        rest,
    ))
}

fn read_entity(s: &str) -> Option<(String, &str)> {
    let (name, rest) = s[1..].split_once(';')?;
    let c = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => {
            let n = name.strip_prefix('#')?;
            let code = match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => n.parse(),
            };
            char::from_u32(code.ok()?)?
        }
    };
    Some((c.to_string(), rest))
}

enum Action {
    Nothing,
    Space,
    Text(String),
    /// Send what follows elsewhere, until the tag named.
    Open(Sink, String),
}

fn osis(t: &Tag, in_note: bool) -> Action {
    let end = || "/".to_string() + t.name;
    let kind = t.attr("type").unwrap_or("");
    match t.name {
        // Quotation marks can be written as an attribute of <q>.
        "q" => match t.attr("marker") {
            Some(m) if !t.closing => Action::Text(m.to_string()),
            _ => Action::Nothing,
        },
        // The KJV's closing notes, such as "Written from Rome to Philemon, by Onesimus".
        "div" if kind == "colophon" && !t.closing && !t.empty => Action::Open(Sink::Heading, end()),
        "lb" | "milestone" | "div" | "p" | "lg" | "l" | "chapter" | "cell" | "row" | "table"
        | "list" | "item" => Action::Space,
        _ if t.closing || t.empty => Action::Nothing,
        "title" => Action::Open(Sink::Heading, end()),
        // The KJV module keeps notes about its Strong's numbers in the text.
        "note" if kind.contains("strongsMarkup") => Action::Open(Sink::Skip, end()),
        "note" if in_note => Action::Nothing,
        "note" if kind.contains("cross") => Action::Open(Sink::Note("cross-reference"), end()),
        "note" => Action::Open(Sink::Note("footnote"), end()),
        // Two readings of the same words: keep the first.
        "seg" if kind == "x-variant" && t.attr("subType") == Some("x-2") => {
            Action::Open(Sink::Skip, end())
        }
        "figure" => Action::Open(Sink::Skip, end()),
        _ => Action::Nothing,
    }
}

fn gbf(t: &Tag) -> Action {
    // Case matters: <FI> opens and <Fi> closes.
    match t.name {
        "RF" => Action::Open(Sink::Note("footnote"), "Rf".into()),
        "RX" => Action::Open(Sink::Note("cross-reference"), "Rx".into()),
        "TS" | "TT" | "TH" | "TB" => {
            let end = t.name[..1].to_string() + &t.name[1..].to_lowercase();
            Action::Open(Sink::Heading, end)
        }
        "CM" | "CL" | "PP" => Action::Space,
        "CG" => Action::Text(">".into()),
        "CT" => Action::Text("<".into()),
        // Some GBF modules carry stray HTML.
        "head" | "title" if !t.closing => Action::Open(Sink::Skip, "/".to_string() + t.name),
        "p" | "br" | "div" => Action::Space,
        _ => Action::Nothing,
    }
}

fn thml(t: &Tag, in_note: bool) -> Action {
    let name = t.name.to_ascii_lowercase();
    let end = "/".to_string() + t.name;
    let opens = !t.closing && !t.empty;
    match name.as_str() {
        "note" if opens && !in_note => Action::Open(Sink::Note("footnote"), end),
        "scripref" if opens && !in_note => Action::Open(Sink::Note("cross-reference"), end),
        "div"
            if opens
                && t.attr("class")
                    .is_some_and(|c| c.contains("title") || c.contains("sechead")) =>
        {
            Action::Open(Sink::Heading, end)
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if opens => Action::Open(Sink::Heading, end),
        "head" | "title" | "script" | "style" if opens => Action::Open(Sink::Skip, end),
        "br" | "p" | "div" | "td" | "tr" | "li" => Action::Space,
        _ => Action::Nothing,
    }
}

/// Reads one entry.
pub fn read_entry(source: &str, markup: Markup) -> Entry {
    let mut entry = Entry::default();
    let mut open: Vec<Open> = Vec::new();
    let mut text = String::new();
    let mut rest = source;
    while !rest.is_empty() {
        let plain = rest.find(['<', '&']).unwrap_or(rest.len());
        let mut piece = rest[..plain].to_string();
        rest = &rest[plain..];
        if piece.is_empty() {
            if let Some((t, after)) = rest.starts_with('<').then(|| read_tag(rest)).flatten() {
                rest = after;
                if let Some(o) = open.last_mut() {
                    let name = if t.closing {
                        "/".to_string() + t.name
                    } else {
                        t.name.to_string()
                    };
                    if name == o.end {
                        if o.depth > 0 {
                            o.depth -= 1;
                        } else if let Some(o) = open.pop() {
                            close(o, &mut entry);
                        }
                        continue;
                    }
                    if !t.empty && o.end.strip_prefix('/') == Some(t.name) {
                        o.depth += 1;
                    }
                }
                let in_note = open.iter().any(|o| matches!(o.sink, Sink::Note(_)));
                let action = match markup {
                    Markup::Osis => osis(&t, in_note),
                    Markup::Gbf => gbf(&t),
                    Markup::Thml => thml(&t, in_note),
                };
                match action {
                    Action::Nothing => continue,
                    Action::Space => piece.push(' '),
                    Action::Text(t) => piece = t,
                    Action::Open(sink, end) => {
                        // An element inside one of the same name was counted above, but it is
                        // tracked by itself now.
                        if let Some(o) = open.last_mut() {
                            if o.depth > 0 && o.end == end {
                                o.depth -= 1;
                            }
                        }
                        open.push(Open {
                            end,
                            depth: 0,
                            sink,
                            text: String::new(),
                        });
                        continue;
                    }
                }
            } else if let Some((c, after)) =
                rest.starts_with('&').then(|| read_entity(rest)).flatten()
            {
                piece = c;
                rest = after;
            } else {
                // A lone < or &. Both are one byte.
                piece = rest[..1].to_string();
                rest = &rest[1..];
            }
        }
        match open.last_mut() {
            Some(o) => o.text.push_str(&piece),
            None => text.push_str(&piece),
        }
    }
    while let Some(o) = open.pop() {
        close(o, &mut entry);
    }
    entry.text = clean_text(&text);
    entry
}

fn close(o: Open, entry: &mut Entry) {
    let text = clean_text(&o.text);
    if text.is_empty() {
        return;
    }
    match o.sink {
        Sink::Heading => entry.headings.push(text),
        Sink::Note(kind) => entry.notes.push(Note {
            kind: kind.into(),
            text,
        }),
        Sink::Skip => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(e: &Entry) -> Vec<(&str, &str)> {
        e.notes
            .iter()
            .map(|n| (n.kind.as_str(), n.text.as_str()))
            .collect()
    }

    #[test]
    fn osis_entries() {
        let e = read_entry(
            "<title type=\"psalm\">A Psalm <w lemma=\"x\">of David</w></title><w>LORD</w>, \
             <q marker=\"“\"/>how<note type=\"study\">or, <rdg>why</rdg></note><q eID=\"1\" marker=\"”\"/> \
             <q who=\"Jesus\">many</q>.<note type=\"x-strongsMarkup\">junk</note>\
             <note type=\"crossReference\"><reference>Gen 1:1</reference></note>",
            Markup::Osis,
        );
        assert_eq!(e.text, "LORD, “how” many.");
        assert_eq!(e.headings, ["A Psalm of David"]);
        assert_eq!(
            notes(&e),
            [("footnote", "or, why"), ("cross-reference", "Gen 1:1")]
        );
        // A note inside a title is still a note.
        let e = read_entry("<title>One<note>two</note> three</title>x", Markup::Osis);
        assert_eq!(e.headings, ["One three"]);
        assert_eq!(notes(&e), [("footnote", "two")]);
        // Words in angle brackets are not tags.
        assert_eq!(
            read_entry("Χριστοῦ <Υἱοῦ Θεοῦ>. 1 < 2 & 3", Markup::Osis).text,
            "Χριστοῦ <Υἱοῦ Θεοῦ>. 1 < 2 & 3"
        );
    }

    #[test]
    fn gbf_entries() {
        let e = read_entry(
            "<TS>The Heading<Ts>darkness <FI>is<Fi> on<WH5921><RF>or, <FI>over<Fi><Rf> the deep<CM>",
            Markup::Gbf,
        );
        assert_eq!(e.text, "darkness is on the deep");
        assert_eq!(e.headings, ["The Heading"]);
        assert_eq!(notes(&e), [("footnote", "or, over")]);
    }

    #[test]
    fn thml_entries() {
        let e = read_entry(
            "<div class=\"sechead\">The Letter <scripRef>Gen 1:1</scripRef></div>To the<br />\
             <font color=\"#f00\">messenger<note>Or <i>angel</i></note></font>&#8212;write",
            Markup::Thml,
        );
        assert_eq!(e.text, "To the messenger—write");
        assert_eq!(e.headings, ["The Letter"]);
        assert_eq!(
            notes(&e),
            [("cross-reference", "Gen 1:1"), ("footnote", "Or angel")]
        );
    }
}
