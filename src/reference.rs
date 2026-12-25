//! Parsing and looking up Bible references such as `John 3:16`, `Ps 23:1-6` and `Genesis 1-2`.

use serde::Serialize;

use crate::books;
use crate::error::Error;
use crate::model::{Bible, FoundVerse};

/// A parsed reference: a book, and optionally a range of chapters and verses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reference {
    /// USFM book code.
    pub book: String,
    /// Start chapter. `None` means the whole book.
    pub start_chapter: Option<u16>,
    /// Start verse. `None` means from the start of the chapter.
    pub start_verse: Option<u16>,
    /// End chapter. `None` means the same as the start.
    pub end_chapter: Option<u16>,
    /// End verse. `None` means to the end of the end chapter.
    pub end_verse: Option<u16>,
}

impl std::fmt::Display for Reference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", books::name_of(&self.book))?;
        if let Some(c) = self.start_chapter {
            write!(f, " {c}")?;
            if let Some(v) = self.start_verse {
                write!(f, ":{v}")?;
            }
            let ec = self.end_chapter.unwrap_or(c);
            match (ec != c, self.end_verse) {
                (true, Some(v)) => write!(f, "-{ec}:{v}")?,
                (true, None) => write!(f, "-{ec}")?,
                (false, Some(v)) if Some(v) != self.start_verse || self.start_verse.is_none() => {
                    write!(f, "-{v}")?
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn norm(s: &str) -> String {
    s.replace(['\u{2013}', '\u{2014}'], "-")
        .replace('\u{a0}', " ")
        .trim()
        .to_string()
}

/// Parses a reference. Accepts `John 3:16`, `John 3.16`, `Jn 3:16-18`, `Ps 23:1-6`,
/// `Genesis 1-2`, `Genesis 1:1-2:3`, `1 Cor 13`, `Jude 3`, `Obadiah 1-5`, `John`.
///
/// For single-chapter books, a bare number is a verse: `Jude 3` is Jude 1:3.
pub fn parse_reference(input: &str) -> Result<Reference, Error> {
    let s = norm(input);
    let bad = || Error::BadReference(input.to_string());
    if s.is_empty() {
        return Err(bad());
    }
    // Split the book name from the numbers: numbers start at the last run that begins with a digit
    // and is preceded by a space, or right after the name.
    let chars: Vec<char> = s.chars().collect();
    let mut split = None;
    for i in 0..chars.len() {
        if chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_ascii_alphanumeric()) {
            // A leading digit belongs to the book name ("1 John") if letters follow.
            let rest: String = chars[i..].iter().collect();
            let num_part: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            let after = rest[num_part.len()..].trim_start();
            let is_book_number = num_part.len() == 1
                && matches!(num_part.as_str(), "1" | "2" | "3" | "4")
                && after.starts_with(|c: char| c.is_alphabetic())
                && i == 0;
            if is_book_number {
                continue;
            }
            split = Some(i);
            break;
        }
    }
    let (book_part, num_part) = match split {
        Some(i) => (
            chars[..i].iter().collect::<String>(),
            chars[i..].iter().collect::<String>(),
        ),
        None => (s.clone(), String::new()),
    };
    let book = books::by_name(book_part.trim()).ok_or_else(bad)?;
    let mut r = Reference {
        book: book.code.to_string(),
        start_chapter: None,
        start_verse: None,
        end_chapter: None,
        end_verse: None,
    };
    let nums: String = num_part.replace(' ', "");
    if nums.is_empty() {
        return Ok(r);
    }
    if !nums
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | '-' | ','))
    {
        return Err(bad());
    }
    let single_chapter = matches!(book.code, "OBA" | "PHM" | "2JN" | "3JN" | "JUD");
    let sep = |c: char| c == ':' || c == '.';
    let (start, end) = match nums.split_once('-') {
        Some((a, b)) => (a.to_string(), Some(b.to_string())),
        None => (nums.clone(), None),
    };
    let parse_cv = |p: &str| -> Option<(u16, Option<u16>)> {
        if let Some(i) = p.find(sep) {
            let c = p[..i].parse().ok()?;
            let v = p[i + 1..].parse().ok()?;
            Some((c, Some(v)))
        } else {
            Some((p.parse().ok()?, None))
        }
    };
    let (mut sc, mut sv) = parse_cv(&start).ok_or_else(bad)?;
    if single_chapter && sv.is_none() && !start.contains(':') && !start.contains('.') {
        // "Jude 3" means Jude 1:3, unless a range of chapters was meant.
        sv = Some(sc);
        sc = 1;
    }
    r.start_chapter = Some(sc);
    r.start_verse = sv;
    if let Some(end) = end {
        if end.is_empty() {
            return Err(bad());
        }
        if let Some(i) = end.find(sep) {
            r.end_chapter = Some(end[..i].parse().map_err(|_| bad())?);
            r.end_verse = Some(end[i + 1..].parse().map_err(|_| bad())?);
        } else {
            let n: u16 = end.parse().map_err(|_| bad())?;
            if sv.is_some() || single_chapter {
                r.end_chapter = Some(sc);
                r.end_verse = Some(n);
            } else {
                r.end_chapter = Some(n);
            }
        }
    }
    Ok(r)
}

impl Bible {
    /// Looks up a reference as written and returns the verses it covers, in order. See
    /// [`parse_reference`] for what is understood.
    ///
    /// ```
    /// # #[cfg(feature = "bsb")] {
    /// let found = scriptorium::bsb().lookup("Ps 23:1-2")?;
    /// let text: Vec<&str> = found.iter().map(|f| f.verse.text.as_str()).collect();
    /// assert_eq!(
    ///     text.join(" "),
    ///     "The LORD is my shepherd; I shall not want. He makes me lie down in green pastures; \
    ///      He leads me beside quiet waters."
    /// );
    /// # }
    /// # Ok::<(), scriptorium::Error>(())
    /// ```
    pub fn lookup(&self, reference: &str) -> Result<Vec<FoundVerse<'_>>, Error> {
        let r = parse_reference(reference)?;
        self.lookup_reference(&r)
    }

    /// Looks up a parsed reference.
    pub fn lookup_reference(&self, r: &Reference) -> Result<Vec<FoundVerse<'_>>, Error> {
        let book = self
            .books
            .iter()
            .find(|b| b.code == r.book)
            .ok_or_else(|| Error::NotFound(r.to_string()))?;
        let Some(sc) = r.start_chapter else {
            return Ok(book.verses().collect());
        };
        let ec = r.end_chapter.unwrap_or(sc);
        let mut out = Vec::new();
        for c in book
            .chapters
            .iter()
            .filter(|c| c.number >= sc && c.number <= ec)
        {
            for v in &c.verses {
                let vend = v.end_number.unwrap_or(v.number);
                if c.number == sc {
                    if let Some(sv) = r.start_verse {
                        if vend < sv {
                            continue;
                        }
                    }
                }
                if c.number == ec {
                    // "John 3:16" alone is one verse.
                    let ev_limit = r.end_verse.or(if r.end_chapter.is_none() {
                        r.start_verse
                    } else {
                        None
                    });
                    if let Some(ev) = ev_limit {
                        if v.number > ev {
                            continue;
                        }
                    }
                }
                out.push(FoundVerse {
                    book: &book.code,
                    book_name: &book.name,
                    chapter: c.number,
                    verse: v,
                });
            }
        }
        if out.is_empty() {
            return Err(Error::NotFound(r.to_string()));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        let r = parse_reference("John 3:16").unwrap();
        assert_eq!(
            (r.book.as_str(), r.start_chapter, r.start_verse),
            ("JHN", Some(3), Some(16))
        );
        let r = parse_reference("Ps 23:1-6").unwrap();
        assert_eq!(
            (r.start_verse, r.end_verse, r.end_chapter),
            (Some(1), Some(6), Some(23))
        );
        let r = parse_reference("Genesis 1-2").unwrap();
        assert_eq!(
            (r.start_chapter, r.start_verse, r.end_chapter, r.end_verse),
            (Some(1), None, Some(2), None)
        );
        let r = parse_reference("Genesis 1:1-2:3").unwrap();
        assert_eq!((r.end_chapter, r.end_verse), (Some(2), Some(3)));
        let r = parse_reference("Jude 3").unwrap();
        assert_eq!((r.start_chapter, r.start_verse), (Some(1), Some(3)));
        let r = parse_reference("1 Cor. 13:4\u{2013}7").unwrap();
        assert_eq!((r.book.as_str(), r.end_verse), ("1CO", Some(7)));
        assert_eq!(
            parse_reference("Genesis 1-2").unwrap().to_string(),
            "Genesis 1-2"
        );
        assert_eq!(
            parse_reference("Ps 23:1-6").unwrap().to_string(),
            "Psalms 23:1-6"
        );
        assert!(parse_reference("Nope 1:1").is_err());
    }
}
