//! Where each verse sits in a SWORD module: the layout of every SWORD versification.
//!
//! The KJV layout agrees with the English versification table of SIL Global's libpalaso (MIT
//! License, see NOTICE), but for the two differences of SWORD's "KJV": 3 John has 14 verses and
//! Revelation 12 has 17. The others were worked out from the book and chapter markers inside
//! published modules by `scripts/derive-versifications.py`.

use std::collections::HashMap;

use crate::books;

const DATA: &str = include_str!("versifications.txt");

/// What one slot of a SWORD testament index holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot<'a> {
    /// Module and testament introductions.
    Front,
    /// The introduction of a book (OSIS id).
    Book(&'a str),
    /// The introduction of a chapter.
    Chapter(&'a str, u16),
    /// A verse.
    Verse(&'a str, u16, u16),
    /// A slot whose place is not known.
    Unknown,
}

/// Section of the data file: its slot count and its book lines.
fn section(
    versification: &str,
    testament: &str,
) -> Option<(usize, Vec<(&'static str, &'static str)>)> {
    let mut lines = DATA.lines();
    let slots = lines.find_map(|l| {
        let mut parts = l.strip_prefix('[')?.strip_suffix(']')?.split(' ');
        (parts.next()?.eq_ignore_ascii_case(versification) && parts.next()? == testament)
            .then(|| parts.next()?.parse().ok())?
    })?;
    let books = lines
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once(' '))
        .collect();
    Some((slots, books))
}

fn counts(book: &str, value: &'static str) -> Option<&'static str> {
    let Some(other) = value.strip_prefix('=') else {
        return Some(value);
    };
    ["ot", "nt"].iter().find_map(|t| {
        let (_, books) = section(other, t)?;
        books.iter().find(|(b, _)| *b == book).map(|(_, v)| *v)
    })
}

/// Every slot of a testament (`ot` or `nt`) in a versification, in order, or `None` if the
/// versification is not known.
pub fn slots(versification: &str, testament: &str) -> Option<Vec<Slot<'static>>> {
    let (total, books) = section(versification, testament)?;
    let mut out = vec![Slot::Front, Slot::Front];
    for (book, value) in books {
        out.push(Slot::Book(book));
        let mut chapter = 0;
        for n in counts(book, value)?.split(' ') {
            if let Some(gap) = n.strip_prefix('?') {
                out.extend(std::iter::repeat_n(Slot::Unknown, gap.parse().ok()?));
                continue;
            }
            chapter += 1;
            out.push(Slot::Chapter(book, chapter));
            out.extend((1..=n.parse().ok()?).map(|v| Slot::Verse(book, chapter, v)));
        }
    }
    debug_assert_eq!(out.len(), total);
    Some(out)
}

/// `(book code, verses per chapter)` for the 66 Protestant books, SWORD KJV versification.
pub fn kjv_counts() -> Vec<(&'static str, Vec<u16>)> {
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut out: Vec<(&'static str, Vec<u16>)> = Vec::new();
    for t in ["ot", "nt"] {
        for slot in slots("KJV", t).unwrap_or_default() {
            match slot {
                Slot::Book(b) => {
                    index.insert(b, out.len());
                    out.push((books::by_osis(b).map(|i| i.code).unwrap_or(b), Vec::new()));
                }
                Slot::Chapter(b, _) => out[index[b]].1.push(0),
                Slot::Verse(b, _, v) => *out[index[b]].1.last_mut().unwrap() = v,
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_is_complete() {
        let mut n = 0;
        for l in DATA.lines().filter(|l| l.starts_with('[')) {
            let mut p = l.trim_matches(['[', ']']).split(' ');
            let (v, t, total) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap());
            assert_eq!(slots(v, t).unwrap().len().to_string(), total, "{v} {t}");
            n += 1;
        }
        assert_eq!(n, 32);
    }

    #[test]
    fn known_differences() {
        let has = |v: &str, t: &str, s: Slot| slots(v, t).unwrap().contains(&s);
        assert!(has("KJV", "nt", Slot::Verse("Rev", 12, 17)));
        assert!(!has("KJV", "nt", Slot::Verse("Rev", 12, 18)));
        assert!(has("NRSV", "nt", Slot::Verse("Rev", 12, 18)));
        assert!(has("NRSV", "nt", Slot::Verse("3John", 1, 15)));
        // Hebrew chapter divisions: Joel has four chapters and Malachi three.
        assert!(has("MT", "ot", Slot::Chapter("Joel", 4)));
        assert!(!has("MT", "ot", Slot::Chapter("Mal", 4)));
        // Greek psalm numbers: the long psalm is 118.
        assert!(has("LXX", "ot", Slot::Verse("Ps", 118, 176)));
        assert!(slots("Nope", "ot").is_none());
        let kjv = kjv_counts();
        assert_eq!(kjv.len(), 66);
        let verses: u16 = kjv.iter().flat_map(|(_, c)| c).sum();
        assert_eq!(verses, 31102);
    }
}
