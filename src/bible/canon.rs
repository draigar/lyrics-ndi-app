use std::fmt;

use serde::{Deserialize, Serialize};

/// Canonical 0-based book identifier (`0 = Genesis .. 65 = Revelation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BookId(pub u8);

pub const NUM_BOOKS: usize = 66;

impl BookId {
    pub const fn new(id: u8) -> Option<Self> {
        if (id as usize) < NUM_BOOKS {
            Some(Self(id))
        } else {
            None
        }
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    pub fn name(self) -> &'static str {
        BOOK_NAMES[self.0 as usize]
    }

    pub fn short_name(self) -> &'static str {
        BOOK_SHORT[self.0 as usize]
    }
}

/// Canonical single-verse coordinate shared across all Bible translations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VerseRef {
    pub book: BookId,
    pub chapter: u16,
    pub verse: u16,
}

impl VerseRef {
    pub const fn new(book: BookId, chapter: u16, verse: u16) -> Self {
        Self {
            book,
            chapter,
            verse,
        }
    }
}

impl fmt::Display for VerseRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}:{}", self.book.name(), self.chapter, self.verse)
    }
}

/// Canonical contiguous verse range within a single chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VerseRange {
    pub book: BookId,
    pub chapter: u16,
    pub start_verse: u16,
    pub end_verse: u16,
}

impl VerseRange {
    pub fn single(v: VerseRef) -> Self {
        Self {
            book: v.book,
            chapter: v.chapter,
            start_verse: v.verse,
            end_verse: v.verse,
        }
    }

    pub fn new(book: BookId, chapter: u16, start_verse: u16, end_verse: u16) -> Self {
        let (a, b) = if start_verse <= end_verse {
            (start_verse, end_verse)
        } else {
            (end_verse, start_verse)
        };
        Self {
            book,
            chapter,
            start_verse: a.max(1),
            end_verse: b.max(1),
        }
    }

    pub fn start_ref(self) -> VerseRef {
        VerseRef::new(self.book, self.chapter, self.start_verse)
    }

    pub fn end_ref(self) -> VerseRef {
        VerseRef::new(self.book, self.chapter, self.end_verse)
    }

    pub fn contains(self, v: VerseRef) -> bool {
        self.book == v.book
            && self.chapter == v.chapter
            && v.verse >= self.start_verse
            && v.verse <= self.end_verse
    }

    pub fn format_with_translation(self, translation_id: &str) -> String {
        if translation_id.trim().is_empty() {
            self.to_string()
        } else {
            format!("{self} · {}", translation_id.trim())
        }
    }
}

impl fmt::Display for VerseRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.start_verse == self.end_verse {
            write!(f, "{} {}:{}", self.book.name(), self.chapter, self.start_verse)
        } else {
            write!(
                f,
                "{} {}:{}-{}",
                self.book.name(),
                self.chapter,
                self.start_verse,
                self.end_verse
            )
        }
    }
}

pub const BOOK_NAMES: [&str; NUM_BOOKS] = [
    "Genesis",
    "Exodus",
    "Leviticus",
    "Numbers",
    "Deuteronomy",
    "Joshua",
    "Judges",
    "Ruth",
    "1 Samuel",
    "2 Samuel",
    "1 Kings",
    "2 Kings",
    "1 Chronicles",
    "2 Chronicles",
    "Ezra",
    "Nehemiah",
    "Esther",
    "Job",
    "Psalms",
    "Proverbs",
    "Ecclesiastes",
    "Song of Solomon",
    "Isaiah",
    "Jeremiah",
    "Lamentations",
    "Ezekiel",
    "Daniel",
    "Hosea",
    "Joel",
    "Amos",
    "Obadiah",
    "Jonah",
    "Micah",
    "Nahum",
    "Habakkuk",
    "Zephaniah",
    "Haggai",
    "Zechariah",
    "Malachi",
    "Matthew",
    "Mark",
    "Luke",
    "John",
    "Acts",
    "Romans",
    "1 Corinthians",
    "2 Corinthians",
    "Galatians",
    "Ephesians",
    "Philippians",
    "Colossians",
    "1 Thessalonians",
    "2 Thessalonians",
    "1 Timothy",
    "2 Timothy",
    "Titus",
    "Philemon",
    "Hebrews",
    "James",
    "1 Peter",
    "2 Peter",
    "1 John",
    "2 John",
    "3 John",
    "Jude",
    "Revelation",
];

pub const BOOK_SHORT: [&str; NUM_BOOKS] = [
    "Gen", "Exod", "Lev", "Num", "Deut", "Josh", "Judg", "Ruth", "1 Sam", "2 Sam", "1 Kgs",
    "2 Kgs", "1 Chr", "2 Chr", "Ezra", "Neh", "Esth", "Job", "Ps", "Prov", "Eccl", "Song", "Isa",
    "Jer", "Lam", "Ezek", "Dan", "Hos", "Joel", "Amos", "Obad", "Jonah", "Mic", "Nah", "Hab",
    "Zeph", "Hag", "Zech", "Mal", "Matt", "Mark", "Luke", "John", "Acts", "Rom", "1 Cor", "2 Cor",
    "Gal", "Eph", "Phil", "Col", "1 Thess", "2 Thess", "1 Tim", "2 Tim", "Titus", "Phlm", "Heb",
    "Jas", "1 Pet", "2 Pet", "1 John", "2 John", "3 John", "Jude", "Rev",
];

/// USFM 3-letter book codes mapped 1:1 to `BookId(0..66)`.
pub const USFM_CODES: [&str; NUM_BOOKS] = [
    "GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI", "1CH",
    "2CH", "EZR", "NEH", "EST", "JOB", "PSA", "PRO", "ECC", "SNG", "ISA", "JER", "LAM", "EZK",
    "DAN", "HOS", "JOL", "AMO", "OBA", "JON", "MIC", "NAM", "HAB", "ZEP", "HAG", "ZEC", "MAL",
    "MAT", "MRK", "LUK", "JHN", "ACT", "ROM", "1CO", "2CO", "GAL", "EPH", "PHP", "COL", "1TH",
    "2TH", "1TI", "2TI", "TIT", "PHM", "HEB", "JAS", "1PE", "2PE", "1JN", "2JN", "3JN", "JUD",
    "REV",
];

/// Single-chapter books where `"Jude 5"` implies `Jude 1:5`.
pub fn is_single_chapter_book(book: BookId) -> bool {
    matches!(book.0, 30 | 56 | 62 | 63 | 64)
}

/// Normalize a book string (lowercase, strip punctuation, convert spoken ordinals/roman numerals).
pub fn normalize_book_query(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            cleaned.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() || ch == '-' || ch == '.' {
            cleaned.push(' ');
        }
    }
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.is_empty() {
        return String::new();
    }
    let mut out = Vec::with_capacity(words.len());
    for (i, &w) in words.iter().enumerate() {
        let mapped = if i == 0 {
            match w {
                "first" | "1st" | "i" | "one" => "1",
                "second" | "2nd" | "ii" | "two" => "2",
                "third" | "3rd" | "iii" | "three" => "3",
                other => other,
            }
        } else {
            w
        };
        out.push(mapped);
    }
    out.join(" ")
}

const BOOK_ALIASES: &[(&str, u8)] = &[
    // OT
    ("gen", 0), ("ge", 0), ("gn", 0),
    ("ex", 1), ("exo", 1), ("exod", 1),
    ("lev", 2), ("le", 2), ("lv", 2),
    ("num", 3), ("nu", 3), ("nm", 3), ("nb", 3), ("number", 3),
    ("deut", 4), ("deu", 4), ("dt", 4), ("deuteron", 4),
    ("josh", 5), ("jos", 5), ("jsh", 5),
    ("judg", 6), ("jdg", 6), ("jg", 6), ("jdgs", 6), ("judge", 6),
    ("rth", 7), ("ru", 7),
    ("1sam", 8), ("1 sam", 8), ("1sa", 8), ("1 sa", 8), ("1sm", 8), ("1 samuel", 8), ("1st samuel", 8),
    ("2sam", 9), ("2 sam", 9), ("2sa", 9), ("2 sa", 9), ("2sm", 9), ("2 samuel", 9), ("2nd samuel", 9),
    ("1kgs", 10), ("1 kgs", 10), ("1ki", 10), ("1 ki", 10), ("1 king", 10), ("1 kings", 10), ("1kn", 10),
    ("2kgs", 11), ("2 kgs", 11), ("2ki", 11), ("2 ki", 11), ("2 king", 11), ("2 kings", 11), ("2kn", 11),
    ("1chr", 12), ("1 chr", 12), ("1ch", 12), ("1 ch", 12), ("1 chron", 12), ("1 chronicles", 12), ("1 chronicle", 12),
    ("2chr", 13), ("2 chr", 13), ("2ch", 13), ("2 ch", 13), ("2 chron", 13), ("2 chronicles", 13), ("2 chronicle", 13),
    ("ezr", 14), ("ez", 14),
    ("neh", 15), ("ne", 15), ("nehemia", 15),
    ("est", 16), ("esth", 16), ("es", 16),
    ("jb", 17),
    ("ps", 18), ("psa", 18), ("psm", 18), ("pss", 18), ("psalm", 18), ("psalms", 18), ("salm", 18), ("salms", 18),
    ("prov", 19), ("pro", 19), ("prv", 19), ("pr", 19), ("proverb", 19),
    ("eccl", 20), ("ecc", 20), ("eccles", 20), ("ec", 20), ("qoh", 20), ("qoheleth", 20), ("ecclesiastis", 20),
    ("song", 21), ("songs", 21), ("sng", 21), ("sos", 21), ("so", 21), ("canticles", 21), ("cant", 21),
    ("song of songs", 21), ("song of solomon", 21), ("songs of solomon", 21), ("songs of songs", 21),
    ("isa", 22), ("is", 22), ("isaia", 22),
    ("jer", 23), ("je", 23), ("jr", 23), ("jeremia", 23),
    ("lam", 24), ("la", 24), ("lamentation", 24),
    ("ezek", 25), ("ezk", 25), ("eze", 25), ("ezekial", 25),
    ("dan", 26), ("da", 26), ("dn", 26),
    ("hos", 27), ("ho", 27),
    ("jl", 28), ("jol", 28),
    ("am", 29), ("amo", 29),
    ("obad", 30), ("oba", 30), ("ob", 30),
    ("jon", 31), ("jnh", 31),
    ("mic", 32), ("mc", 32), ("micha", 32),
    ("nah", 33), ("nam", 33), ("na", 33),
    ("hab", 34), ("hb", 34), ("habakuk", 34), ("habacuc", 34),
    ("zeph", 35), ("zep", 35), ("zp", 35), ("zephania", 35),
    ("hag", 36), ("hg", 36), ("hagai", 36),
    ("zech", 37), ("zec", 37), ("zc", 37), ("zecharia", 37),
    ("mal", 38), ("ml", 38),
    // NT
    ("matt", 39), ("mat", 39), ("mt", 39), ("mathew", 39),
    ("mrk", 40), ("mk", 40), ("mr", 40),
    ("luk", 41), ("lk", 41), ("lu", 41),
    ("jhn", 42), ("jn", 42), ("jns", 42), ("joh", 42),
    ("act", 43), ("ac", 43), ("acts of the apostles", 43), ("the acts", 43),
    ("rom", 44), ("ro", 44), ("rm", 44), ("roman", 44),
    ("1cor", 45), ("1 cor", 45), ("1co", 45), ("1 co", 45), ("1 corinthian", 45), ("1 corinthians", 45),
    ("2cor", 46), ("2 cor", 46), ("2co", 46), ("2 co", 46), ("2 corinthian", 46), ("2 corinthians", 46),
    ("gal", 47), ("ga", 47), ("galatian", 47),
    ("eph", 48), ("ep", 48), ("ephes", 48), ("ephesian", 48),
    ("phil", 49), ("php", 49), ("pp", 49), ("philipian", 49), ("philipians", 49), ("philippian", 49),
    ("col", 50), ("co", 50), ("colosian", 50), ("colossian", 50),
    ("1thess", 51), ("1 thess", 51), ("1th", 51), ("1 th", 51), ("1 thessalonian", 51), ("1 thessalonians", 51),
    ("2thess", 52), ("2 thess", 52), ("2th", 52), ("2 th", 52), ("2 thessalonian", 52), ("2 thessalonians", 52),
    ("1tim", 53), ("1 tim", 53), ("1ti", 53), ("1 ti", 53), ("1 timothy", 53),
    ("2tim", 54), ("2 tim", 54), ("2ti", 54), ("2 ti", 54), ("2 timothy", 54),
    ("tit", 55), ("ti", 55),
    ("phlm", 56), ("phm", 56), ("philem", 56), ("pm", 56), ("filemon", 56),
    ("heb", 57), ("he", 57), ("hebrew", 57),
    ("jas", 58), ("jm", 58), ("jam", 58),
    ("1pet", 59), ("1 pet", 59), ("1pe", 59), ("1 pe", 59), ("1pt", 59), ("1 peter", 59),
    ("2pet", 60), ("2 pet", 60), ("2pe", 60), ("2 pe", 60), ("2pt", 60), ("2 peter", 60),
    ("1john", 61), ("1 john", 61), ("1jn", 61), ("1 jn", 61), ("1jhn", 61),
    ("2john", 62), ("2 john", 62), ("2jn", 62), ("2 jn", 62), ("2jhn", 62),
    ("3john", 63), ("3 john", 63), ("3jn", 63), ("3 jn", 63), ("3jhn", 63),
    ("jud", 64), ("jd", 64),
    ("rev", 65), ("re", 65), ("rv", 65), ("revelations", 65), ("revelation of john", 65), ("apocalypse", 65),
];

/// Resolve a book name, abbreviation, spoken ordinal variant, or slightly misspelled Whisper token.
pub fn resolve_book_name(raw: &str) -> Option<BookId> {
    let norm = normalize_book_query(raw);
    if norm.is_empty() {
        return None;
    }

    // 1. Exact canonical name match
    for (i, &name) in BOOK_NAMES.iter().enumerate() {
        if norm == name.to_ascii_lowercase() {
            return Some(BookId(i as u8));
        }
    }

    // 2. Exact alias / abbreviation / USFM code match
    for &(alias, id) in BOOK_ALIASES {
        if norm == alias {
            return Some(BookId(id));
        }
    }
    let upper = norm.replace(' ', "").to_ascii_uppercase();
    for (i, &code) in USFM_CODES.iter().enumerate() {
        if upper == code {
            return Some(BookId(i as u8));
        }
    }

    // 3. Collapsed exact match (e.g. "1corinthians")
    let compact = norm.replace(' ', "");
    for (i, &name) in BOOK_NAMES.iter().enumerate() {
        if compact == name.to_ascii_lowercase().replace(' ', "") {
            return Some(BookId(i as u8));
        }
    }

    // 4. Bounded Damerau-Levenshtein fuzzy match for Whisper spelling errors
    // Skip very short tokens (< 4 chars) to avoid false positives on everyday speech.
    if norm.len() < 4 {
        return None;
    }
    // Check ordinal prefix compatibility so "1 corinthians" doesn't fuzzy-match "2 corinthians".
    let query_prefix = norm.as_bytes().first().copied().filter(|b| b.is_ascii_digit());
    let max_dist = if norm.len() >= 6 { 2 } else { 1 };

    let mut best: Option<(usize, BookId)> = None;
    let mut tied = false;

    for (i, &name) in BOOK_NAMES.iter().enumerate() {
        let lower = name.to_ascii_lowercase();
        let name_prefix = lower.as_bytes().first().copied().filter(|b| b.is_ascii_digit());
        if query_prefix != name_prefix {
            continue;
        }
        let d = damerau_levenshtein(&norm, &lower);
        if d <= max_dist {
            match best {
                None => {
                    best = Some((d, BookId(i as u8)));
                    tied = false;
                }
                Some((bd, _)) if d < bd => {
                    best = Some((d, BookId(i as u8)));
                    tied = false;
                }
                Some((bd, bid)) if d == bd && bid.0 as usize != i => {
                    tied = true;
                }
                _ => {}
            }
        }
    }

    if tied {
        None
    } else {
        best.map(|(_, id)| id)
    }
}

/// Optimal string alignment (restricted Damerau-Levenshtein) distance.
pub fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let n = a.len();
    let m = b.len();
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in dp.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut val = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                val = val.min(dp[i - 2][j - 2] + 1);
            }
            dp[i][j] = val;
        }
    }
    dp[n][m]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_spoken_aliases_and_fuzzy_whisper_typos() {
        assert_eq!(resolve_book_name("Genesis"), Some(BookId(0)));
        assert_eq!(resolve_book_name("Psalms"), Some(BookId(18)));
        assert_eq!(resolve_book_name("Psalm"), Some(BookId(18)));
        assert_eq!(resolve_book_name("First Corinthians"), Some(BookId(45)));
        assert_eq!(resolve_book_name("2nd Timothy"), Some(BookId(54)));
        assert_eq!(resolve_book_name("III John"), Some(BookId(63)));
        assert_eq!(resolve_book_name("Revelations"), Some(BookId(65)));
        assert_eq!(resolve_book_name("Song of Songs"), Some(BookId(21)));
        assert_eq!(resolve_book_name("Habakuk"), Some(BookId(34)));
        assert_eq!(resolve_book_name("Zephania"), Some(BookId(35)));
        assert_eq!(resolve_book_name("Ecclesiastis"), Some(BookId(20)));
        assert_eq!(resolve_book_name("Philemon"), Some(BookId(56)));
        assert_eq!(resolve_book_name("1 corinthians"), Some(BookId(45)));
        assert_eq!(resolve_book_name("2 corinthians"), Some(BookId(46)));
    }

    #[test]
    fn range_formatting_matches_expected_style() {
        let single = VerseRange::single(VerseRef::new(BookId(42), 3, 16));
        assert_eq!(single.format_with_translation("KJV"), "John 3:16 · KJV");
        let range = VerseRange::new(BookId(44), 8, 28, 30);
        assert_eq!(range.format_with_translation("BSB"), "Romans 8:28-30 · BSB");
    }
}
