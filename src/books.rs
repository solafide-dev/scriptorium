//! Bible books: USFM/Paratext codes, OSIS ids, names and the spellings a reference may use.

/// One book of the Bible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookInfo {
    /// USFM/Paratext book code, for example `GEN`, `1CO`, `REV`.
    pub code: &'static str,
    /// OSIS book id, for example `Gen`, `1Cor`, `Rev`.
    pub osis: &'static str,
    /// English name, for example `Genesis`.
    pub name: &'static str,
    /// Zefania `bnumber` in the usual ordering (1-66 for the Protestant books), or 0.
    pub zefania: u16,
    /// True for the 66 books of the Protestant canon.
    pub protestant: bool,
}

impl BookInfo {
    /// The book's number, from 1 (Genesis) to 66 (Revelation), or `None` for a book outside the
    /// Protestant canon, which has no agreed number.
    pub fn number(&self) -> Option<u16> {
        self.protestant.then_some(self.zefania)
    }
}

const fn b(
    code: &'static str,
    osis: &'static str,
    name: &'static str,
    zefania: u16,
    protestant: bool,
) -> BookInfo {
    BookInfo {
        code,
        osis,
        name,
        zefania,
        protestant,
    }
}

/// Known books: the 66 Protestant books in order, then deuterocanonical and other books.
#[rustfmt::skip]
pub const BOOKS: &[BookInfo] = &[
    b("GEN", "Gen", "Genesis", 1, true),
    b("EXO", "Exod", "Exodus", 2, true),
    b("LEV", "Lev", "Leviticus", 3, true),
    b("NUM", "Num", "Numbers", 4, true),
    b("DEU", "Deut", "Deuteronomy", 5, true),
    b("JOS", "Josh", "Joshua", 6, true),
    b("JDG", "Judg", "Judges", 7, true),
    b("RUT", "Ruth", "Ruth", 8, true),
    b("1SA", "1Sam", "1 Samuel", 9, true),
    b("2SA", "2Sam", "2 Samuel", 10, true),
    b("1KI", "1Kgs", "1 Kings", 11, true),
    b("2KI", "2Kgs", "2 Kings", 12, true),
    b("1CH", "1Chr", "1 Chronicles", 13, true),
    b("2CH", "2Chr", "2 Chronicles", 14, true),
    b("EZR", "Ezra", "Ezra", 15, true),
    b("NEH", "Neh", "Nehemiah", 16, true),
    b("EST", "Esth", "Esther", 17, true),
    b("JOB", "Job", "Job", 18, true),
    b("PSA", "Ps", "Psalms", 19, true),
    b("PRO", "Prov", "Proverbs", 20, true),
    b("ECC", "Eccl", "Ecclesiastes", 21, true),
    b("SNG", "Song", "Song of Solomon", 22, true),
    b("ISA", "Isa", "Isaiah", 23, true),
    b("JER", "Jer", "Jeremiah", 24, true),
    b("LAM", "Lam", "Lamentations", 25, true),
    b("EZK", "Ezek", "Ezekiel", 26, true),
    b("DAN", "Dan", "Daniel", 27, true),
    b("HOS", "Hos", "Hosea", 28, true),
    b("JOL", "Joel", "Joel", 29, true),
    b("AMO", "Amos", "Amos", 30, true),
    b("OBA", "Obad", "Obadiah", 31, true),
    b("JON", "Jonah", "Jonah", 32, true),
    b("MIC", "Mic", "Micah", 33, true),
    b("NAM", "Nah", "Nahum", 34, true),
    b("HAB", "Hab", "Habakkuk", 35, true),
    b("ZEP", "Zeph", "Zephaniah", 36, true),
    b("HAG", "Hag", "Haggai", 37, true),
    b("ZEC", "Zech", "Zechariah", 38, true),
    b("MAL", "Mal", "Malachi", 39, true),
    b("MAT", "Matt", "Matthew", 40, true),
    b("MRK", "Mark", "Mark", 41, true),
    b("LUK", "Luke", "Luke", 42, true),
    b("JHN", "John", "John", 43, true),
    b("ACT", "Acts", "Acts", 44, true),
    b("ROM", "Rom", "Romans", 45, true),
    b("1CO", "1Cor", "1 Corinthians", 46, true),
    b("2CO", "2Cor", "2 Corinthians", 47, true),
    b("GAL", "Gal", "Galatians", 48, true),
    b("EPH", "Eph", "Ephesians", 49, true),
    b("PHP", "Phil", "Philippians", 50, true),
    b("COL", "Col", "Colossians", 51, true),
    b("1TH", "1Thess", "1 Thessalonians", 52, true),
    b("2TH", "2Thess", "2 Thessalonians", 53, true),
    b("1TI", "1Tim", "1 Timothy", 54, true),
    b("2TI", "2Tim", "2 Timothy", 55, true),
    b("TIT", "Titus", "Titus", 56, true),
    b("PHM", "Phlm", "Philemon", 57, true),
    b("HEB", "Heb", "Hebrews", 58, true),
    b("JAS", "Jas", "James", 59, true),
    b("1PE", "1Pet", "1 Peter", 60, true),
    b("2PE", "2Pet", "2 Peter", 61, true),
    b("1JN", "1John", "1 John", 62, true),
    b("2JN", "2John", "2 John", 63, true),
    b("3JN", "3John", "3 John", 64, true),
    b("JUD", "Jude", "Jude", 65, true),
    b("REV", "Rev", "Revelation", 66, true),
    // Deuterocanon and other books found in some editions.
    b("TOB", "Tob", "Tobit", 67, false),
    b("JDT", "Jdt", "Judith", 68, false),
    b("ESG", "EsthGr", "Esther (Greek)", 0, false),
    b("WIS", "Wis", "Wisdom", 70, false),
    b("SIR", "Sir", "Sirach", 71, false),
    b("BAR", "Bar", "Baruch", 72, false),
    b("LJE", "EpJer", "Letter of Jeremiah", 0, false),
    b("S3Y", "PrAzar", "Song of the Three", 0, false),
    b("SUS", "Sus", "Susanna", 0, false),
    b("BEL", "Bel", "Bel and the Dragon", 0, false),
    b("1MA", "1Macc", "1 Maccabees", 74, false),
    b("2MA", "2Macc", "2 Maccabees", 75, false),
    b("3MA", "3Macc", "3 Maccabees", 0, false),
    b("4MA", "4Macc", "4 Maccabees", 0, false),
    b("1ES", "1Esd", "1 Esdras", 0, false),
    b("2ES", "2Esd", "2 Esdras", 0, false),
    b("MAN", "PrMan", "Prayer of Manasseh", 0, false),
    b("PS2", "AddPs", "Psalm 151", 0, false),
    b("ODA", "Odes", "Odes", 0, false),
    b("PSS", "PssSol", "Psalms of Solomon", 0, false),
    b("DAG", "DanGr", "Daniel (Greek)", 0, false),
    b("LAO", "EpLao", "Laodiceans", 0, false),
    b("ENO", "1En", "1 Enoch", 0, false),
];

/// Looks up a book by its USFM/Paratext code (case-insensitive).
pub fn by_code(code: &str) -> Option<&'static BookInfo> {
    let c = code.trim().to_ascii_uppercase();
    BOOKS.iter().find(|b| b.code == c)
}

/// Looks up a book by its OSIS id (case-insensitive), falling back to codes and names.
pub fn by_osis(id: &str) -> Option<&'static BookInfo> {
    let id = id.trim();
    // An osisID may carry a work prefix, as in `KJV:Gen`, or a chapter, as in `Gen.1`.
    let id = id.rsplit(':').next().unwrap_or(id);
    let id = id.split('.').next().unwrap_or(id);
    if let Some(b) = BOOKS.iter().find(|b| b.osis.eq_ignore_ascii_case(id)) {
        return Some(b);
    }
    by_code(id).or_else(|| by_name(id))
}

/// Looks up a book by its Zefania `bnumber`.
pub fn by_zefania_number(n: u16) -> Option<&'static BookInfo> {
    BOOKS.iter().find(|b| b.zefania == n && n != 0)
}

/// Looks up a book by its number, from 1 (Genesis) to 66 (Revelation).
///
/// ```
/// use scriptorium::books;
///
/// let john = books::by_number(43).unwrap();
/// assert_eq!((john.code, john.name), ("JHN", "John"));
/// assert_eq!(books::by_name("Jn").unwrap().number(), Some(43));
/// ```
pub fn by_number(n: u16) -> Option<&'static BookInfo> {
    BOOKS.iter().find(|b| b.number() == Some(n))
}

/// Position of a book in [`BOOKS`], used for sorting. Unknown codes sort last.
pub fn order(code: &str) -> usize {
    BOOKS
        .iter()
        .position(|b| b.code == code)
        .unwrap_or(BOOKS.len())
}

/// English name for a book code, or the code itself if unknown.
pub fn name_of(code: &str) -> &str {
    by_code(code).map(|b| b.name).unwrap_or(code)
}

/// Normalizes a book name for matching: lowercase, no dots, Roman or written numbers as digits.
pub fn normalize_name(s: &str) -> String {
    let mut t = s.trim().to_lowercase().replace('.', "");
    t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    for (word, digit) in [
        ("iii ", "3 "),
        ("ii ", "2 "),
        ("i ", "1 "),
        ("first ", "1 "),
        ("second ", "2 "),
        ("third ", "3 "),
        ("1st ", "1 "),
        ("2nd ", "2 "),
        ("3rd ", "3 "),
    ] {
        if let Some(rest) = t.strip_prefix(word) {
            t = format!("{digit}{rest}");
            break;
        }
    }
    // "1samuel" -> "1 samuel"
    let mut chars = t.chars();
    if let (Some(c), Some(d)) = (chars.next(), chars.next()) {
        if c.is_ascii_digit() && d.is_alphabetic() {
            t = format!("{c} {}", &t[1..]);
        }
    }
    t
}

#[rustfmt::skip]
const ALIASES: &[(&str, &str)] = &[
    ("psalm", "PSA"),
    ("revelations", "REV"),
    ("apocalypse", "REV"),
    ("revelation of john", "REV"),
    ("song of songs", "SNG"),
    ("canticles", "SNG"),
    ("canticle of canticles", "SNG"),
    ("ecclesiasticus", "SIR"),
    ("wisdom of solomon", "WIS"),
    ("1 paralipomenon", "1CH"),
    ("2 paralipomenon", "2CH"),
    ("1 kingdoms", "1SA"),
    ("2 kingdoms", "2SA"),
    ("3 kingdoms", "1KI"),
    ("4 kingdoms", "2KI"),
    ("jn", "JHN"),
    ("jhn", "JHN"),
    ("mt", "MAT"),
    ("mk", "MRK"),
    ("lk", "LUK"),
    ("jas", "JAS"),
    ("jm", "JAS"),
    ("jd", "JUD"),
    ("phil", "PHP"),
    ("philem", "PHM"),
    ("phm", "PHM"),
];

/// Looks up a book by a name, abbreviation or code, such as `John`, `Jn`, `1 Cor.`, `Ps`, `JHN`.
///
/// Abbreviations match when they are an unambiguous prefix of the book's name, OSIS id or code.
pub fn by_name(name: &str) -> Option<&'static BookInfo> {
    let n = normalize_name(name);
    if n.is_empty() {
        return None;
    }
    if let Some((_, code)) = ALIASES.iter().find(|(a, _)| *a == n) {
        return by_code(code);
    }
    if let Some(b) = BOOKS.iter().find(|b| {
        b.name.to_lowercase() == n || b.code.to_lowercase() == n || b.osis.to_lowercase() == n
    }) {
        return Some(b);
    }
    let compact = n.replace(' ', "");
    if compact.len() < 2 {
        return None;
    }
    let matches: Vec<&BookInfo> = BOOKS
        .iter()
        .filter(|b| {
            b.name.to_lowercase().replace(' ', "").starts_with(&compact)
                || b.osis.to_lowercase().starts_with(&compact)
                || b.code.to_lowercase().starts_with(&compact)
        })
        .collect();
    match matches.len() {
        1 => Some(matches[0]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(by_name("John").unwrap().code, "JHN");
        assert_eq!(by_name("Jn").unwrap().code, "JHN");
        assert_eq!(by_name("1 Cor.").unwrap().code, "1CO");
        assert_eq!(by_name("I Corinthians").unwrap().code, "1CO");
        assert_eq!(by_name("First John").unwrap().code, "1JN");
        assert_eq!(by_name("Ps").unwrap().code, "PSA");
        assert_eq!(by_name("Psalm").unwrap().code, "PSA");
        assert_eq!(by_name("Song of Songs").unwrap().code, "SNG");
        assert_eq!(by_name("jud").unwrap().code, "JUD");
        assert!(by_name("j").is_none());
        assert_eq!(by_osis("KJV:1Cor.13").unwrap().code, "1CO");
        assert_eq!(by_zefania_number(43).unwrap().code, "JHN");
    }
}
