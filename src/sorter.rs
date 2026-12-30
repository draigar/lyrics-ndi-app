use std::sync::LazyLock;

use regex::Regex;
use unicode_width::UnicodeWidthStr;

/// A single normalized line of lyric text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
}

impl Line {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// A logical section of a song (e.g., Verse 1, Pre-Chorus, Chorus).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stanza {
    pub label: Option<String>,
    pub repeat: usize,
    pub lines: Vec<Line>,
}

/// A parsed song made up of ordered stanzas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Song {
    pub stanzas: Vec<Stanza>,
}

/// A renderable lower-third card with at most `lines_per_card` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub label: Option<String>,
    pub lines: Vec<String>,
}

/// Letter-case transform applied to lyric lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextCase {
    #[default]
    Original,
    Uppercase,
    Lowercase,
}

impl TextCase {
    /// Apply this capitalization mode to a lyric string.
    pub fn apply(self, text: &str) -> String {
        match self {
            Self::Original => text.to_string(),
            Self::Uppercase => text.to_uppercase(),
            Self::Lowercase => text.to_lowercase(),
        }
    }
}

/// Configuration knobs for lyric normalization, parsing, and card chunking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortSettings {
    pub chars_per_line: usize,
    pub lines_per_card: usize,
    pub preserve_breaks: bool,
    pub expand_repeats: bool,
    pub drop_duplicates: bool,
    pub drop_header: bool,
    pub strip_chords: bool,
    pub text_case: TextCase,
}

impl Default for SortSettings {
    fn default() -> Self {
        Self {
            chars_per_line: 44,
            lines_per_card: 2,
            preserve_breaks: true,
            expand_repeats: true,
            drop_duplicates: true,
            drop_header: true,
            strip_chords: false,
            text_case: TextCase::Original,
        }
    }
}

// Longest alternatives first so "pre-chorus" / "post-chorus" / "chorus stop" match before "chorus".
static SECTION_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*\[?\s*(pre-chorus|pre chorus|post-chorus|post chorus|chorus stop|interlude|refrain|chorus|bridge|ending|verse|outro|intro|vamp|tag|pc\d*|v\d+|c\d+|b\d+)\b(.*)$",
    )
    .expect("valid section label regex")
});

static SECTION_REPEAT_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\s*[:\-]?\s*\(?\s*(?:x\s*(\d+)|(\d+)\s*x)\s*\)?)?\s*:?\s*\]?\s*$")
        .expect("valid repeat tail regex")
});

static SECTION_NUM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\d+[a-z]?$").expect("valid section number regex"));

// Matches inline chord tokens like [G], (G/B), [Bb], [F#m7], (Dsus4), [C#m7b5].
static CHORD_BRACKET_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\[[A-G][#b]?(?:maj|min|m|dim|aug|sus|add|M)?[0-9]*(?:(?:maj|min|m|dim|aug|sus|add|no)[0-9]*|[#b][0-9]+)*(?:/[A-G][#b]?)?\]|\([A-G][#b]?(?:maj|min|m|dim|aug|sus|add|M)?[0-9]*(?:(?:maj|min|m|dim|aug|sus|add|no)[0-9]*|[#b][0-9]+)*(?:/[A-G][#b]?)?\)",
    )
    .expect("valid chord regex")
});

static MULTI_SPACE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r" {2,}").expect("valid space regex"));

static METADATA_LINE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:^|\b)(ccli|copyright|all rights reserved|words and music|words & music|music and lyrics|lyrics by|music by|written by|authors?:|key:|tempo:|bpm:|time:|license\s*#|publishing|©|\(c\))",
    )
    .expect("valid metadata regex")
});

/// Normalize line endings, typography, whitespace, and trim each line.
pub fn normalize_text(raw: &str) -> Vec<String> {
    let lf = raw.replace("\r\n", "\n").replace('\r', "\n");
    lf.lines().map(normalize_line).collect()
}

fn normalize_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for ch in line.chars() {
        match ch {
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{2032}' => out.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{2033}' => out.push('"'),
            '\u{2013}' | '\u{2014}' => out.push('-'),
            '\u{00A0}' | '\u{202F}' | '\u{2007}' => out.push(' '),
            other => out.push(other),
        }
    }
    out.trim().to_string()
}

/// Strip bracketed/parenthesized chord tokens and collapse doubled spaces.
pub fn strip_chords_from_line(line: &str) -> String {
    let stripped = CHORD_BRACKET_RE.replace_all(line, "");
    let collapsed = MULTI_SPACE_RE.replace_all(stripped.as_ref(), " ");
    collapsed.trim().to_string()
}

/// Parsed representation of a section header line: `(label, repeat_count)`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedHeader {
    label: String,
    repeat: usize,
}

fn parse_section_header(line: &str) -> Option<ParsedHeader> {
    let caps = SECTION_LABEL_RE.captures(line)?;
    let base = caps.get(1)?.as_str().trim();
    let rest = caps.get(2).map(|m| m.as_str()).unwrap_or("");

    let tail_caps = SECTION_REPEAT_TAIL_RE.captures(rest)?;
    let repeat_str = tail_caps
        .get(1)
        .or_else(|| tail_caps.get(2))
        .map(|m| m.as_str());
    let repeat = repeat_str
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(1)
        .max(1);

    let tail_start = tail_caps.get(0)?.start();
    let num = rest[..tail_start].trim().trim_end_matches(':').trim();
    if !num.is_empty() && !SECTION_NUM_RE.is_match(num) {
        return None;
    }

    let label = if num.is_empty() {
        base.to_string()
    } else {
        format!("{base} {num}")
    };

    Some(ParsedHeader { label, repeat })
}

#[derive(Debug, Clone)]
struct RawBlock {
    header: Option<ParsedHeader>,
    lines: Vec<String>,
}

/// Parse normalized text into a `Song` (`Stanza` -> `Line`), applying header dropping and
/// consecutive-duplicate removal according to `settings`.
pub fn parse_song(raw: &str, settings: &SortSettings) -> Song {
    let normalized = normalize_text(raw);
    let mut blocks: Vec<RawBlock> = Vec::new();
    let mut current_header: Option<ParsedHeader> = None;
    let mut current_lines: Vec<String> = Vec::new();

    let flush_block = |blocks: &mut Vec<RawBlock>,
                       header: &mut Option<ParsedHeader>,
                       lines: &mut Vec<String>| {
        if header.is_some() || !lines.is_empty() {
            blocks.push(RawBlock {
                header: header.take(),
                lines: std::mem::take(lines),
            });
        }
    };

    for line in normalized {
        if line.is_empty() {
            // If we just saw a section header with no lines yet, allow a blank line between
            // the header and its first lyric line.
            if !current_lines.is_empty() {
                flush_block(&mut blocks, &mut current_header, &mut current_lines);
            }
            continue;
        }

        if let Some(hdr) = parse_section_header(&line) {
            flush_block(&mut blocks, &mut current_header, &mut current_lines);
            current_header = Some(hdr);
            continue;
        }

        let processed = if settings.strip_chords {
            let cleaned = strip_chords_from_line(&line);
            if cleaned.is_empty() {
                // Chord-only line inside a stanza: drop without breaking the stanza.
                continue;
            }
            cleaned
        } else {
            line
        };

        current_lines.push(settings.text_case.apply(&processed));
    }
    flush_block(&mut blocks, &mut current_header, &mut current_lines);

    // Discard any empty header blocks that had no lines following them.
    blocks.retain(|b| !b.lines.is_empty());

    if settings.drop_header {
        drop_leading_header_blocks(&mut blocks);
    }

    let mut stanzas: Vec<Stanza> = blocks
        .into_iter()
        .map(|b| Stanza {
            label: b.header.as_ref().map(|h| h.label.clone()),
            repeat: b.header.map(|h| h.repeat).unwrap_or(1),
            lines: b.lines.into_iter().map(Line::new).collect(),
        })
        .collect();

    if settings.drop_duplicates {
        stanzas = drop_consecutive_duplicates(stanzas);
    }

    Song { stanzas }
}

fn is_metadata_block(block: &RawBlock) -> bool {
    block.header.is_none() && block.lines.iter().any(|l| METADATA_LINE_RE.is_match(l))
}

fn drop_leading_header_blocks(blocks: &mut Vec<RawBlock>) {
    // Only inspect unlabelled blocks at the very top before any labelled stanza.
    // Case 1: Block 0 itself has copyright/CCLI/metadata markers -> drop it (and any consecutive metadata blocks).
    // Case 2: Block 0 is a short title/author block (<= 2 lines, no section header) immediately
    //         followed by a metadata block -> drop both.
    while let Some(first) = blocks.first() {
        if first.header.is_some() {
            break;
        }
        if is_metadata_block(first) {
            blocks.remove(0);
            continue;
        }
        if first.lines.len() <= 2
            && blocks.get(1).is_some_and(is_metadata_block)
        {
            blocks.remove(0);
            continue;
        }
        break;
    }
}

fn drop_consecutive_duplicates(stanzas: Vec<Stanza>) -> Vec<Stanza> {
    let mut out: Vec<Stanza> = Vec::with_capacity(stanzas.len());
    for stanza in stanzas {
        if let Some(prev) = out.last()
            && prev.lines == stanza.lines
        {
            continue;
        }
        out.push(stanza);
    }
    out
}

/// Hard-wrap a single line at word boundaries so each output line satisfies `fits`.
/// A single word that does not satisfy `fits` is emitted on its own line without splitting mid-word.
pub fn wrap_line_with_fit<F>(line: &str, mut fits: F) -> Vec<String>
where
    F: FnMut(&str) -> bool,
{
    let mut result = Vec::new();
    let mut current = String::new();

    for word in line.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else {
            let candidate = format!("{current} {word}");
            if fits(&candidate) {
                current = candidate;
            } else {
                result.push(std::mem::take(&mut current));
                current.push_str(word);
            }
        }
    }

    if !current.is_empty() {
        result.push(current);
    }
    result
}

/// Hard-wrap a single line at word boundaries so each output line has display width
/// <= `max_width` (measured via `unicode-width`). A single word wider than `max_width`
/// is emitted on its own line without splitting mid-word.
pub fn wrap_line(line: &str, max_width: usize) -> Vec<String> {
    let max_width = max_width.max(1);
    wrap_line_with_fit(line, |candidate| candidate.width() <= max_width)
}

/// Build the card sequence for a parsed `Song` using a custom line-fit predicate.
pub fn song_to_cards_with_fit<F>(song: &Song, settings: &SortSettings, mut fits: F) -> Vec<Card>
where
    F: FnMut(&str) -> bool,
{
    let lines_per_card = settings.lines_per_card.max(1);
    let mut cards = Vec::new();

    for stanza in &song.stanzas {
        let wrapped_lines: Vec<String> = if settings.preserve_breaks {
            stanza
                .lines
                .iter()
                .flat_map(|l| wrap_line_with_fit(l.as_str(), &mut fits))
                .collect()
        } else {
            let joined = stanza
                .lines
                .iter()
                .map(|l| l.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            wrap_line_with_fit(&joined, &mut fits)
        };

        if wrapped_lines.is_empty() {
            continue;
        }

        let mut stanza_cards: Vec<Card> = wrapped_lines
            .chunks(lines_per_card)
            .map(|chunk| Card {
                label: stanza.label.clone(),
                lines: chunk.to_vec(),
            })
            .collect();

        fix_three_word_stubs_with_fit(&mut stanza_cards, &mut fits);

        let repeat_count = if settings.expand_repeats {
            stanza.repeat.max(1)
        } else {
            1
        };

        for _ in 0..repeat_count {
            cards.extend(stanza_cards.iter().cloned());
        }
    }

    cards
}

/// Build the card sequence for a parsed `Song`.
pub fn song_to_cards(song: &Song, settings: &SortSettings) -> Vec<Card> {
    let chars_per_line = settings.chars_per_line.max(1);
    song_to_cards_with_fit(song, settings, |candidate| candidate.width() <= chars_per_line)
}

/// Never end a card on a <= 3-word stub when a next card exists in the same stanza —
/// pull one word from the next card if it satisfies `fits`.
fn fix_three_word_stubs_with_fit<F>(cards: &mut Vec<Card>, mut fits: F)
where
    F: FnMut(&str) -> bool,
{
    let mut i = 0;
    while i + 1 < cards.len() {
        let should_pull = {
            let Some(last_line) = cards[i].lines.last() else {
                i += 1;
                continue;
            };
            let word_count = last_line.split_whitespace().count();
            if !(1..=3).contains(&word_count) {
                false
            } else if let Some(next_first) = cards[i + 1].lines.first() {
                if let Some(first_word) = next_first.split_whitespace().next() {
                    let candidate = format!("{last_line} {first_word}");
                    fits(&candidate)
                } else {
                    false
                }
            } else {
                false
            }
        };

        if should_pull {
            let next_first = cards[i + 1].lines[0].clone();
            let mut parts = next_first.split_whitespace();
            let first_word = parts.next().unwrap();
            let remainder: String = parts.collect::<Vec<_>>().join(" ");

            if let Some(last_line) = cards[i].lines.last_mut() {
                last_line.push(' ');
                last_line.push_str(first_word);
            }

            if remainder.is_empty() {
                cards[i + 1].lines.remove(0);
                if cards[i + 1].lines.is_empty() {
                    cards.remove(i + 1);
                }
            } else {
                cards[i + 1].lines[0] = remainder;
            }
        }
        i += 1;
    }
}

/// Convenience entry point: parse and sort raw lyric text using a custom line-fit predicate.
pub fn sort_lyrics_with_fit<F>(raw: &str, settings: &SortSettings, fits: F) -> Vec<Card>
where
    F: FnMut(&str) -> bool,
{
    let song = parse_song(raw, settings);
    song_to_cards_with_fit(&song, settings, fits)
}

/// Convenience entry point: parse and sort raw lyric text into two-line lower-third cards.
pub fn sort_lyrics(raw: &str, settings: &SortSettings) -> Vec<Card> {
    let song = parse_song(raw, settings);
    song_to_cards(&song, settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_quotes_dashes_nbsp_and_crlf() {
        let input = "  \u{201C}Hello\u{201D}\u{00A0}world \u{2014} it\u{2019}s\u{2013}me  \r\n  Line\u{202F}two \r";
        let lines = normalize_text(input);
        assert_eq!(lines, vec!["\"Hello\" world - it's-me", "Line two"]);
    }

    #[test]
    fn chord_stripping_collapses_spaces_and_ignores_lyrics() {
        assert_eq!(
            strip_chords_from_line("[G]Amazing (G/B)grace [Bb]how [F#m7]sweet"),
            "Amazing grace how sweet"
        );
        assert_eq!(
            strip_chords_from_line("How [C]sweet  the [D/F#]sound (Amen)"),
            "How sweet the sound (Amen)"
        );
        assert_eq!(strip_chords_from_line("[G]   [D]  [Em7]"), "");
    }

    #[test]
    fn section_headers_longest_first() {
        assert_eq!(
            parse_section_header("Pre-Chorus"),
            Some(ParsedHeader {
                label: "Pre-Chorus".into(),
                repeat: 1
            })
        );
        assert_eq!(
            parse_section_header("[Chorus Stop]"),
            Some(ParsedHeader {
                label: "Chorus Stop".into(),
                repeat: 1
            })
        );
        assert_eq!(
            parse_section_header("Chorus (x2)"),
            Some(ParsedHeader {
                label: "Chorus".into(),
                repeat: 2
            })
        );
        assert_eq!(
            parse_section_header("Chorus 2x"),
            Some(ParsedHeader {
                label: "Chorus".into(),
                repeat: 2
            })
        );
        assert_eq!(
            parse_section_header("V1:"),
            Some(ParsedHeader {
                label: "V1".into(),
                repeat: 1
            })
        );
        assert_eq!(parse_section_header("Bridge over troubled water"), None);
    }

    #[test]
    fn unicode_width_wrapping() {
        // Combining accent: "e\u{0301}" has 2 chars/scalars but display width 1.
        let accented = "Café\u{0301} e\u{0301}toiles brillantes";
        // Width of "Café\u{0301}": C(1) a(1) f(1) é(1) \u{0301}(0) = 4.
        // "e\u{0301}toiles": 7. "4 + 1 + 7 = 12".
        let wrapped = wrap_line(accented, 12);
        assert_eq!(wrapped, vec!["Café\u{0301} e\u{0301}toiles", "brillantes"]);
    }

    #[test]
    fn three_word_stub_pulls_one_word_from_next_card() {
        let input = "Verse 1\nAmazing grace how sweet the sound\nThat saved a\nwretch like me";
        let cards = sort_lyrics(input, &SortSettings::default());
        assert_eq!(
            cards,
            vec![
                Card {
                    label: Some("Verse 1".into()),
                    lines: vec![
                        "Amazing grace how sweet the sound".into(),
                        "That saved a wretch".into(),
                    ],
                },
                Card {
                    label: Some("Verse 1".into()),
                    lines: vec!["like me".into()],
                },
            ]
        );
    }

    #[test]
    fn reflow_setting_re_chops_stanza() {
        let input = "Verse 1\nLine one\nLine two\nLine three";
        let settings = SortSettings {
            preserve_breaks: false,
            chars_per_line: 20,
            ..Default::default()
        };
        let cards = sort_lyrics(input, &settings);
        assert_eq!(
            cards,
            vec![Card {
                label: Some("Verse 1".into()),
                lines: vec!["Line one Line two".into(), "Line three".into()],
            }]
        );
    }

    #[test]
    fn sort_lyrics_with_fit_respects_custom_width_predicate() {
        // Assign 'W' weight 3 and other chars weight 1, max budget 12.
        let fit = |s: &str| -> bool {
            let cost: usize = s.chars().map(|c| if c == 'W' { 3 } else { 1 }).sum();
            cost <= 12
        };

        let input = "Verse 1\nalpha beta\nWW gamma\nWW end\nmore text";
        let cards = sort_lyrics_with_fit(input, &SortSettings::default(), fit);
        // "alpha beta" (10 <= 12) stays on one line.
        // "WW gamma" (3+3+1+5 = 12 <= 12) stays on one line.
        // "WW end" (3+3+1+3 = 10 <= 12) is a 2-word stub at end of card 0?
        // No, card 0 is ["alpha beta", "WW gamma"] (2 words: pulls "WW" -> 12+1+3=16 > 12, won't fit).
        // Card 1 is ["WW end", "more text"].
        assert_eq!(
            cards,
            vec![
                Card {
                    label: Some("Verse 1".into()),
                    lines: vec!["alpha beta".into(), "WW gamma".into()],
                },
                Card {
                    label: Some("Verse 1".into()),
                    lines: vec!["WW end".into(), "more text".into()],
                },
            ]
        );

        // Long line stays intact up to predicate limit, wraps only when exceeding it.
        let wide_fit = |s: &str| s.width() <= 60;
        let long_input =
            "Verse 1\nThe splendor of the King, clothed in majesty and bright light\nShort line\nTail word";
        let wide_cards = sort_lyrics_with_fit(long_input, &SortSettings::default(), wide_fit);
        assert_eq!(
            wide_cards,
            vec![
                Card {
                    label: Some("Verse 1".into()),
                    lines: vec![
                        "The splendor of the King, clothed in majesty and bright".into(),
                        "light Short".into(),
                    ],
                },
                Card {
                    label: Some("Verse 1".into()),
                    lines: vec!["line".into(), "Tail word".into()],
                },
            ]
        );
    }

    #[test]
    fn text_case_transforms_lines_without_altering_section_labels() {
        let input = "Verse 1\nAmazing Grace, How Sweet\nThe Sound";

        let upper = sort_lyrics(
            input,
            &SortSettings {
                text_case: TextCase::Uppercase,
                ..Default::default()
            },
        );
        assert_eq!(
            upper,
            vec![Card {
                label: Some("Verse 1".into()),
                lines: vec![
                    "AMAZING GRACE, HOW SWEET".into(),
                    "THE SOUND".into(),
                ],
            }]
        );

        let lower = sort_lyrics(
            input,
            &SortSettings {
                text_case: TextCase::Lowercase,
                ..Default::default()
            },
        );
        assert_eq!(
            lower,
            vec![Card {
                label: Some("Verse 1".into()),
                lines: vec![
                    "amazing grace, how sweet".into(),
                    "the sound".into(),
                ],
            }]
        );
    }
}
