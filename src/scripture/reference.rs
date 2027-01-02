use crate::bible::{BibleLibrary, BookId, VerseRange, is_single_chapter_book, resolve_book_name};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedReference {
    pub range: VerseRange,
    pub chapter_only: bool,
    pub alternate: Option<VerseRange>,
}

/// Extract spoken or typed Scripture citations from a transcript or search query.
/// Handles:
/// - Typed citations: `"Jn 3:16"`, `"Rom 8:28-30"`, `"1 Cor 13:4-7"`, `"Ps 23"`
/// - Spoken citations: `"First Corinthians thirteen four"`, `"John three sixteen"`,
///   `"Romans chapter 8 verse 28 to 30"`, `"Genesis one twenty-seven"` (with alternate `1:2-7`).
pub fn extract_references(raw: &str, library: &BibleLibrary) -> Vec<ParsedReference> {
    let tokens = tokenize_reference_stream(raw);
    if tokens.is_empty() {
        return Vec::new();
    }

    let mut results = Vec::new();
    let mut i = 0;

    while i < tokens.len() {
        // Try matching a book name starting at `i` (longest first: 4 down to 1 tokens).
        let mut matched_book: Option<(BookId, usize)> = None;
        let max_book_len = (tokens.len() - i).min(4);
        for len in (1..=max_book_len).rev() {
            // Avoid matching bare single filler words or pure numbers as book names.
            if len == 1 && is_non_book_common_word(&tokens[i]) {
                continue;
            }
            if len == 1 && tokens[i].chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            // Don't swallow a leading "in"/"from"/"of" into a book name unless it's part of "Song of Solomon" etc.
            if len >= 2
                && matches!(
                    tokens[i].as_str(),
                    "in" | "from" | "of" | "to" | "the" | "read" | "open" | "turn" | "says" | "say"
                )
            {
                continue;
            }
            let phrase = tokens[i..i + len].join(" ");
            // Strip trailing colon/numbers if the last token looks like "3:16"
            if phrase.contains(':') {
                continue;
            }
            if let Some(book) = resolve_book_name(&phrase) {
                matched_book = Some((book, len));
                break;
            }
        }

        let Some((book, book_len)) = matched_book else {
            i += 1;
            continue;
        };

        let mut j = i + book_len;
        if j >= tokens.len() {
            i += 1;
            continue;
        }

        // Skip optional "chapter" / "ch" keyword
        let mut saw_chapter_word = false;
        if matches!(tokens[j].as_str(), "chapter" | "ch" | "chap" | "psalm") {
            saw_chapter_word = true;
            j += 1;
        }
        if j >= tokens.len() {
            i += 1;
            continue;
        }

        // Check for compact `chapter:verse` or `chapter:start-end` token (e.g. "3:16", "8:28-30")
        if let Some((ch, vs, mut ve, mut consumed)) = parse_colon_ref(&tokens[j]) {
            if vs == ve
                && j + 2 < tokens.len()
                && tokens[j + 1] == "-"
                && let Some((ev, e_used)) = parse_spoken_number(&tokens[j + 2..])
                && ev >= vs
            {
                ve = ev;
                consumed = 2 + e_used;
            }
            if library.is_valid_chapter(book, ch) {
                let max_v = library.max_verse_in_chapter(book, ch).unwrap_or(u16::MAX);
                if vs >= 1 && vs <= max_v {
                    let clamped_end = ve.clamp(vs, max_v);
                    results.push(ParsedReference {
                        range: VerseRange::new(book, ch, vs, clamped_end),
                        chapter_only: false,
                        alternate: None,
                    });
                    i = j + consumed;
                    continue;
                }
            }
        }

        // Parse spoken or numeric chapter number
        let Some((first_num, c_used)) = parse_spoken_number(&tokens[j..]) else {
            i += 1;
            continue;
        };
        let mut k = j + c_used;

        // Single-chapter book shortcut: `"Jude 5"` -> `Jude 1:5`
        if is_single_chapter_book(book)
            && (k >= tokens.len() || !matches!(tokens[k].as_str(), "verse" | "verses" | "v" | "vs"))
            && first_num > 1
        {
            if let Some(max_v) = library.max_verse_in_chapter(book, 1)
                && first_num <= max_v
            {
                results.push(ParsedReference {
                    range: VerseRange::new(book, 1, first_num, first_num),
                    chapter_only: false,
                    alternate: None,
                });
                i = k;
                continue;
            }
        }

        let chapter = first_num;
        if chapter == 0 || !library.is_valid_chapter(book, chapter) {
            i += 1;
            continue;
        }
        let max_v = library.max_verse_in_chapter(book, chapter).unwrap_or(200);

        // Optional "verse"/"verses"/"v"/"vs" keyword
        let mut saw_verse_word = false;
        if k < tokens.len() && matches!(tokens[k].as_str(), "verse" | "verses" | "v" | "vs") {
            saw_verse_word = true;
            k += 1;
        }

        // Check for verse number
        let mut verse_parsed: Option<(u16, u16, Option<VerseRange>, usize)> = None;
        if k < tokens.len() {
            // Handle ambiguous spoken pairs like "Genesis one twenty seven"
            // where `tokens[k]` = "twenty" and `tokens[k+1]` = "seven".
            if let Some((start_v, v_used)) = parse_spoken_number(&tokens[k..]) {
                if start_v >= 1 && start_v <= max_v {
                    let mut m = k + v_used;
                    let mut end_v = start_v;
                    let mut alternate = None;

                    // If we combined two number words (e.g. "twenty" + "seven" -> 27),
                    // also offer 2..=7 as runner-up if valid and not prefixed by "verse".
                    if !saw_verse_word
                        && v_used == 2
                        && let (Some(a), Some(b)) = (
                            word_to_base_num(&tokens[k]),
                            word_to_base_num(&tokens[k + 1]),
                        )
                        && (1..=9).contains(&b)
                        && a >= 20
                    {
                        let alt_s = a / 10;
                        if alt_s < b && b <= max_v {
                            alternate = Some(VerseRange::new(book, chapter, alt_s, b));
                        }
                    }

                    // Range connector: "to", "through", "thru", "-"
                    if m < tokens.len()
                        && matches!(tokens[m].as_str(), "to" | "through" | "thru" | "-")
                    {
                        if let Some((ev, e_used)) = parse_spoken_number(&tokens[m + 1..])
                            && ev >= start_v
                            && ev <= max_v
                        {
                            end_v = ev;
                            m += 1 + e_used;
                        }
                    } else if m < tokens.len() && tokens[m] == "dash" {
                        if let Some((ev, e_used)) = parse_spoken_number(&tokens[m + 1..])
                            && ev >= start_v
                            && ev <= max_v
                        {
                            end_v = ev;
                            m += 1 + e_used;
                        }
                    }

                    verse_parsed = Some((start_v, end_v, alternate, m - k));
                }
            }
        }

        if let Some((vs, ve, alternate, used)) = verse_parsed {
            // Guard against accidental `"Genesis 1 2"` inside unrelated speech? No,
            // only accept without `:`/`verse` if chapter & verse are cleanly adjacent right after book.
            results.push(ParsedReference {
                range: VerseRange::new(book, chapter, vs, ve),
                chapter_only: false,
                alternate,
            });
            i = k + used;
        } else if saw_chapter_word || tokens[j..].len() == 1 || k == tokens.len() || saw_verse_word
        {
            // Explicit chapter-only reference (e.g. "Romans chapter 8", "Psalm 23")
            results.push(ParsedReference {
                range: VerseRange::new(book, chapter, 1, 1),
                chapter_only: true,
                alternate: None,
            });
            i = k;
        } else {
            i += 1;
        }
    }

    results
}

fn is_non_book_common_word(w: &str) -> bool {
    matches!(
        w,
        "in" | "on"
            | "at"
            | "to"
            | "of"
            | "is"
            | "it"
            | "as"
            | "or"
            | "so"
            | "am"
            | "no"
            | "be"
            | "we"
            | "he"
            | "me"
            | "my"
            | "go"
            | "do"
            | "us"
            | "an"
            | "if"
            | "the"
            | "and"
            | "for"
            | "but"
            | "not"
            | "are"
            | "was"
            | "his"
            | "her"
            | "our"
            | "you"
            | "all"
            | "who"
            | "day"
            | "man"
            | "god"
            | "way"
            | "new"
            | "now"
            | "see"
            | "say"
            | "has"
            | "had"
            | "can"
            | "may"
            | "one"
            | "two"
            | "first"
            | "second"
            | "third"
            | "read"
            | "book"
            | "life"
            | "love"
            | "word"
            | "time"
            | "good"
            | "here"
            | "that"
            | "this"
            | "with"
            | "from"
            | "have"
            | "will"
            | "they"
            | "them"
            | "what"
            | "when"
            | "your"
            | "turn"
            | "open"
    )
}

fn tokenize_reference_stream(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == ':' {
            cur.push(ch.to_ascii_lowercase());
        } else if ch == '-' || ch == '\u{2013}' || ch == '\u{2014}' {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push("-".to_string());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn parse_colon_ref(token: &str) -> Option<(u16, u16, u16, usize)> {
    let (ch_s, rest) = token.split_once(':')?;
    let ch = ch_s.parse::<u16>().ok()?;
    if let Some((a, b)) = rest.split_once('-') {
        let vs = a.parse::<u16>().ok()?;
        let ve = b.parse::<u16>().ok()?;
        return Some((ch, vs, ve, 1));
    }
    let vs = rest.parse::<u16>().ok()?;
    Some((ch, vs, vs, 1))
}

fn parse_spoken_number(tokens: &[String]) -> Option<(u16, usize)> {
    if tokens.is_empty() {
        return None;
    }
    let first = tokens[0].as_str();
    if let Ok(n) = first.parse::<u16>() {
        return Some((n, 1));
    }

    let w0 = word_to_base_num(first)?;
    // Handle "one hundred [and] fifty [one]"
    if w0 <= 9
        && tokens.len() >= 2
        && tokens[1] == "hundred"
    {
        let mut total = w0 * 100;
        let mut used = 2;
        if used < tokens.len() && tokens[used] == "and" {
            used += 1;
        }
        if used < tokens.len()
            && let Some(n) = word_to_base_num(&tokens[used])
        {
            total += n;
            used += 1;
            if n >= 20
                && n < 100
                && n % 10 == 0
                && used < tokens.len()
                && let Some(ones) = word_to_base_num(&tokens[used])
                && (1..=9).contains(&ones)
            {
                total += ones;
                used += 1;
            }
        }
        return Some((total, used));
    }

    // Handle "twenty [seven]"
    if w0 >= 20
        && w0 < 100
        && w0 % 10 == 0
        && tokens.len() >= 2
        && let Some(ones) = word_to_base_num(&tokens[1])
        && (1..=9).contains(&ones)
    {
        return Some((w0 + ones, 2));
    }

    Some((w0, 1))
}

fn word_to_base_num(w: &str) -> Option<u16> {
    let v = match w {
        "zero" | "oh" => 0,
        "one" | "first" | "1st" => 1,
        "two" | "second" | "2nd" => 2,
        "three" | "third" | "3rd" => 3,
        "four" | "fourth" | "4th" => 4,
        "five" | "fifth" | "5th" => 5,
        "six" | "sixth" | "6th" => 6,
        "seven" | "seventh" | "7th" => 7,
        "eight" | "eighth" | "8th" => 8,
        "nine" | "ninth" | "9th" => 9,
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "thirteen" => 13,
        "fourteen" => 14,
        "fifteen" => 15,
        "sixteen" => 16,
        "seventeen" => 17,
        "eighteen" => 18,
        "nineteen" => 19,
        "twenty" => 20,
        "thirty" => 30,
        "forty" | "fourty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    };
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bible::BibleLibrary;

    #[test]
    fn parses_spoken_typed_and_fuzzy_citations() {
        let lib = BibleLibrary::load("KJV");

        let r1 = extract_references("First Corinthians thirteen four", &lib);
        assert_eq!(r1[0].range.to_string(), "1 Corinthians 13:4");
        assert!(!r1[0].chapter_only);

        let r2 = extract_references("turn with me to John three sixteen", &lib);
        assert_eq!(r2[0].range.to_string(), "John 3:16");

        let r3 = extract_references("Habakuk 2 2", &lib);
        assert_eq!(r3[0].range.to_string(), "Habakkuk 2:2");

        let r4 = extract_references("Psalms 23 1", &lib);
        assert_eq!(r4[0].range.to_string(), "Psalms 23:1");

        let r5 = extract_references("Romans chapter 8 verse 28 to 30", &lib);
        assert_eq!(r5[0].range.to_string(), "Romans 8:28-30");

        let r6 = extract_references("Genesis one twenty seven", &lib);
        assert_eq!(r6[0].range.to_string(), "Genesis 1:27");
        assert_eq!(r6[0].alternate.unwrap().to_string(), "Genesis 1:2-7");

        let r7 = extract_references("Romans chapter 8", &lib);
        assert!(r7[0].chapter_only);
        assert_eq!(r7[0].range.chapter, 8);

        let r8 = extract_references("Rom 8:28-30", &lib);
        assert_eq!(r8[0].range.to_string(), "Romans 8:28-30");
    }
}
