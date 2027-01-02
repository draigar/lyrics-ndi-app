use std::sync::LazyLock;

use regex::Regex;
use unicode_width::UnicodeWidthStr;

use crate::style::CharStyle;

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

/// A renderable projection card paired with per-character visual styles and an optional
/// scripture citation header/badge (never overloaded into `Card.label`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledCard {
    pub card: Card,
    pub line_styles: Vec<Vec<CharStyle>>,
    pub citation: Option<String>,
}

impl StyledCard {
    pub fn plain(card: Card) -> Self {
        let line_styles = card
            .lines
            .iter()
            .map(|l| vec![CharStyle::normal(); l.chars().count()])
            .collect();
        Self {
            card,
            line_styles,
            citation: None,
        }
    }

    pub fn scripture(lines: Vec<String>, citation: String, label: Option<String>) -> Self {
        let line_styles = lines
            .iter()
            .map(|l| vec![CharStyle::normal(); l.chars().count()])
            .collect();
        Self {
            card: Card { label, lines },
            line_styles,
            citation: Some(citation),
        }
    }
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

#[derive(Debug, Clone)]
struct StyledLineData {
    text: String,
    styles: Vec<CharStyle>,
}

#[derive(Debug, Clone)]
struct StyledRawBlock {
    header: Option<ParsedHeader>,
    lines: Vec<StyledLineData>,
}

fn normalize_styled_lines(raw: &str, char_styles: &[CharStyle]) -> Vec<StyledLineData> {
    let mut result = Vec::new();
    let mut cur_chars: Vec<(char, CharStyle)> = Vec::new();
    let mut chars = raw.chars().enumerate().peekable();

    let flush = |cur: &mut Vec<(char, CharStyle)>, out: &mut Vec<StyledLineData>| {
        let start = cur.iter().position(|(c, _)| !c.is_whitespace());
        let Some(start_idx) = start else {
            cur.clear();
            return out.push(StyledLineData {
                text: String::new(),
                styles: Vec::new(),
            });
        };
        let end_idx = cur
            .iter()
            .rposition(|(c, _)| !c.is_whitespace())
            .map_or(start_idx, |i| i + 1);
        let mut text = String::with_capacity(end_idx - start_idx);
        let mut styles = Vec::with_capacity(end_idx - start_idx);
        for &(ch, st) in &cur[start_idx..end_idx] {
            text.push(ch);
            styles.push(st);
        }
        cur.clear();
        out.push(StyledLineData { text, styles });
    };

    while let Some((idx, ch)) = chars.next() {
        let st = char_styles.get(idx).copied().unwrap_or_default();
        match ch {
            '\r' => {
                if let Some(&(_, '\n')) = chars.peek() {
                    chars.next();
                }
                flush(&mut cur_chars, &mut result);
            }
            '\n' => {
                flush(&mut cur_chars, &mut result);
            }
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{2032}' => cur_chars.push(('\'', st)),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{2033}' => cur_chars.push(('"', st)),
            '\u{2013}' | '\u{2014}' => cur_chars.push(('-', st)),
            '\u{00A0}' | '\u{202F}' | '\u{2007}' => cur_chars.push((' ', st)),
            other => cur_chars.push((other, st)),
        }
    }
    if !cur_chars.is_empty() || result.is_empty() {
        flush(&mut cur_chars, &mut result);
    }
    result
}

fn strip_chords_from_styled_line(line: &str, styles: &[CharStyle]) -> StyledLineData {
    let mut keep_byte = vec![true; line.len()];
    for m in CHORD_BRACKET_RE.find_iter(line) {
        for b in &mut keep_byte[m.start()..m.end()] {
            *b = false;
        }
    }

    let mut filtered: Vec<(char, CharStyle)> = Vec::with_capacity(styles.len());
    let mut prev_space = false;
    for (char_idx, (byte_idx, ch)) in line.char_indices().enumerate() {
        if !keep_byte[byte_idx] {
            continue;
        }
        let st = styles.get(char_idx).copied().unwrap_or_default();
        if ch == ' ' {
            if prev_space {
                continue;
            }
            prev_space = true;
        } else {
            prev_space = false;
        }
        filtered.push((ch, st));
    }

    let start = filtered
        .iter()
        .position(|(c, _)| !c.is_whitespace())
        .unwrap_or(filtered.len());
    let end = filtered
        .iter()
        .rposition(|(c, _)| !c.is_whitespace())
        .map_or(start, |i| i + 1);

    let mut text = String::new();
    let mut out_styles = Vec::new();
    for &(ch, st) in &filtered[start..end] {
        text.push(ch);
        out_styles.push(st);
    }
    StyledLineData {
        text,
        styles: out_styles,
    }
}

fn apply_text_case_styled(line: StyledLineData, text_case: TextCase) -> StyledLineData {
    match text_case {
        TextCase::Original => line,
        TextCase::Uppercase => {
            let mut text = String::with_capacity(line.text.len());
            let mut styles = Vec::with_capacity(line.styles.len());
            for (idx, ch) in line.text.chars().enumerate() {
                let st = line.styles.get(idx).copied().unwrap_or_default();
                for uc in ch.to_uppercase() {
                    text.push(uc);
                    styles.push(st);
                }
            }
            StyledLineData { text, styles }
        }
        TextCase::Lowercase => {
            let mut text = String::with_capacity(line.text.len());
            let mut styles = Vec::with_capacity(line.styles.len());
            for (idx, ch) in line.text.chars().enumerate() {
                let st = line.styles.get(idx).copied().unwrap_or_default();
                for lc in ch.to_lowercase() {
                    text.push(lc);
                    styles.push(st);
                }
            }
            StyledLineData { text, styles }
        }
    }
}

fn split_styled_words(line: &str, styles: &[CharStyle]) -> Vec<(String, Vec<CharStyle>)> {
    let mut words = Vec::new();
    let mut cur_text = String::new();
    let mut cur_styles = Vec::new();
    for (idx, ch) in line.chars().enumerate() {
        let st = styles.get(idx).copied().unwrap_or_default();
        if ch.is_whitespace() {
            if !cur_text.is_empty() {
                words.push((std::mem::take(&mut cur_text), std::mem::take(&mut cur_styles)));
            }
        } else {
            cur_text.push(ch);
            cur_styles.push(st);
        }
    }
    if !cur_text.is_empty() {
        words.push((cur_text, cur_styles));
    }
    words
}

/// Hard-wrap a single styled line at word boundaries so each output line satisfies `fits`.
pub fn wrap_styled_line_with_fit<F>(
    line: &str,
    styles: &[CharStyle],
    mut fits: F,
) -> Vec<(String, Vec<CharStyle>)>
where
    F: FnMut(&str, &[CharStyle]) -> bool,
{
    let mut result = Vec::new();
    let mut current_text = String::new();
    let mut current_styles: Vec<CharStyle> = Vec::new();

    for (word, word_styles) in split_styled_words(line, styles) {
        if current_text.is_empty() {
            current_text.push_str(&word);
            current_styles.extend(word_styles);
        } else {
            let space_style = current_styles.last().copied().unwrap_or_default();
            let mut candidate_text = String::with_capacity(current_text.len() + 1 + word.len());
            candidate_text.push_str(&current_text);
            candidate_text.push(' ');
            candidate_text.push_str(&word);

            let mut candidate_styles =
                Vec::with_capacity(current_styles.len() + 1 + word_styles.len());
            candidate_styles.extend_from_slice(&current_styles);
            candidate_styles.push(space_style);
            candidate_styles.extend_from_slice(&word_styles);

            if fits(&candidate_text, &candidate_styles) {
                current_text = candidate_text;
                current_styles = candidate_styles;
            } else {
                result.push((
                    std::mem::take(&mut current_text),
                    std::mem::take(&mut current_styles),
                ));
                current_text.push_str(&word);
                current_styles.extend(word_styles);
            }
        }
    }

    if !current_text.is_empty() {
        result.push((current_text, current_styles));
    }
    result
}

/// Parse and sort raw lyrics paired with per-character styles into `StyledCard`s.
pub fn sort_styled_lyrics_with_fit<F>(
    raw: &str,
    char_styles: &[CharStyle],
    settings: &SortSettings,
    mut fits: F,
) -> Vec<StyledCard>
where
    F: FnMut(&str, &[CharStyle]) -> bool,
{
    let normalized = normalize_styled_lines(raw, char_styles);
    let mut blocks: Vec<StyledRawBlock> = Vec::new();
    let mut current_header: Option<ParsedHeader> = None;
    let mut current_lines: Vec<StyledLineData> = Vec::new();

    let flush_block = |blocks: &mut Vec<StyledRawBlock>,
                       header: &mut Option<ParsedHeader>,
                       lines: &mut Vec<StyledLineData>| {
        if header.is_some() || !lines.is_empty() {
            blocks.push(StyledRawBlock {
                header: header.take(),
                lines: std::mem::take(lines),
            });
        }
    };

    for line_data in normalized {
        if line_data.text.is_empty() {
            if !current_lines.is_empty() {
                flush_block(&mut blocks, &mut current_header, &mut current_lines);
            }
            continue;
        }

        if let Some(hdr) = parse_section_header(&line_data.text) {
            flush_block(&mut blocks, &mut current_header, &mut current_lines);
            current_header = Some(hdr);
            continue;
        }

        let processed = if settings.strip_chords {
            let cleaned = strip_chords_from_styled_line(&line_data.text, &line_data.styles);
            if cleaned.text.is_empty() {
                continue;
            }
            cleaned
        } else {
            line_data
        };

        current_lines.push(apply_text_case_styled(processed, settings.text_case));
    }
    flush_block(&mut blocks, &mut current_header, &mut current_lines);

    blocks.retain(|b| !b.lines.is_empty());

    if settings.drop_header {
        let is_meta = |b: &StyledRawBlock| {
            b.header.is_none()
                && b.lines
                    .iter()
                    .any(|l| METADATA_LINE_RE.is_match(&l.text))
        };
        while let Some(first) = blocks.first() {
            if first.header.is_some() {
                break;
            }
            if is_meta(first) {
                blocks.remove(0);
                continue;
            }
            if first.lines.len() <= 2 && blocks.get(1).is_some_and(is_meta) {
                blocks.remove(0);
                continue;
            }
            break;
        }
    }

    if settings.drop_duplicates {
        let mut deduped: Vec<StyledRawBlock> = Vec::with_capacity(blocks.len());
        for block in blocks {
            if let Some(prev) = deduped.last()
                && prev.lines.len() == block.lines.len()
                && prev
                    .lines
                    .iter()
                    .zip(block.lines.iter())
                    .all(|(a, b)| a.text == b.text)
            {
                continue;
            }
            deduped.push(block);
        }
        blocks = deduped;
    }

    let lines_per_card = settings.lines_per_card.max(1);
    let mut cards = Vec::new();

    for block in blocks {
        let wrapped_lines: Vec<(String, Vec<CharStyle>)> = if settings.preserve_breaks {
            block
                .lines
                .iter()
                .flat_map(|l| wrap_styled_line_with_fit(&l.text, &l.styles, &mut fits))
                .collect()
        } else {
            let mut joined_text = String::new();
            let mut joined_styles = Vec::new();
            for (idx, l) in block.lines.iter().enumerate() {
                if idx > 0 {
                    let sp_style = joined_styles.last().copied().unwrap_or_default();
                    joined_text.push(' ');
                    joined_styles.push(sp_style);
                }
                joined_text.push_str(&l.text);
                joined_styles.extend_from_slice(&l.styles);
            }
            wrap_styled_line_with_fit(&joined_text, &joined_styles, &mut fits)
        };

        if wrapped_lines.is_empty() {
            continue;
        }

        let label = block.header.as_ref().map(|h| h.label.clone());
        let repeat_count = if settings.expand_repeats {
            block.header.map(|h| h.repeat).unwrap_or(1).max(1)
        } else {
            1
        };

        let mut stanza_cards: Vec<StyledCard> = wrapped_lines
            .chunks(lines_per_card)
            .map(|chunk| StyledCard {
                card: Card {
                    label: label.clone(),
                    lines: chunk.iter().map(|(t, _)| t.clone()).collect(),
                },
                line_styles: chunk.iter().map(|(_, s)| s.clone()).collect(),
                citation: None,
            })
            .collect();

        fix_three_word_stubs_styled(&mut stanza_cards, &mut fits);

        for _ in 0..repeat_count {
            cards.extend(stanza_cards.iter().cloned());
        }
    }

    cards
}

fn fix_three_word_stubs_styled<F>(cards: &mut Vec<StyledCard>, mut fits: F)
where
    F: FnMut(&str, &[CharStyle]) -> bool,
{
    let mut i = 0;
    while i + 1 < cards.len() {
        let pull_word: Option<(String, Vec<CharStyle>, String, Vec<CharStyle>)> = {
            let Some(last_line) = cards[i].card.lines.last() else {
                i += 1;
                continue;
            };
            let last_styles = cards[i].line_styles.last().map_or(&[][..], Vec::as_slice);
            let word_count = last_line.split_whitespace().count();
            if !(1..=3).contains(&word_count) {
                None
            } else if let Some(next_first) = cards[i + 1].card.lines.first() {
                let next_styles = cards[i + 1]
                    .line_styles
                    .first()
                    .map_or(&[][..], Vec::as_slice);
                let mut words = split_styled_words(next_first, next_styles);
                if words.is_empty() {
                    None
                } else {
                    let (first_word, first_styles) = words.remove(0);
                    let space_style = last_styles.last().copied().unwrap_or_default();
                    let candidate_text = format!("{last_line} {first_word}");
                    let mut candidate_styles =
                        Vec::with_capacity(last_styles.len() + 1 + first_styles.len());
                    candidate_styles.extend_from_slice(last_styles);
                    candidate_styles.push(space_style);
                    candidate_styles.extend_from_slice(&first_styles);

                    if fits(&candidate_text, &candidate_styles) {
                        let mut rem_text = String::new();
                        let mut rem_styles = Vec::new();
                        for (idx, (w, ws)) in words.into_iter().enumerate() {
                            if idx > 0 {
                                let sp = rem_styles.last().copied().unwrap_or_default();
                                rem_text.push(' ');
                                rem_styles.push(sp);
                            }
                            rem_text.push_str(&w);
                            rem_styles.extend(ws);
                        }
                        Some((first_word, first_styles, rem_text, rem_styles))
                    } else {
                        None
                    }
                }
            } else {
                None
            }
        };

        if let Some((first_word, first_styles, rem_text, rem_styles)) = pull_word {
            if let Some(last_line) = cards[i].card.lines.last_mut() {
                last_line.push(' ');
                last_line.push_str(&first_word);
            }
            if let Some(last_st) = cards[i].line_styles.last_mut() {
                let sp = last_st.last().copied().unwrap_or_default();
                last_st.push(sp);
                last_st.extend(first_styles);
            }

            if rem_text.is_empty() {
                cards[i + 1].card.lines.remove(0);
                cards[i + 1].line_styles.remove(0);
                if cards[i + 1].card.lines.is_empty() {
                    cards.remove(i + 1);
                }
            } else {
                cards[i + 1].card.lines[0] = rem_text;
                cards[i + 1].line_styles[0] = rem_styles;
            }
        }
        i += 1;
    }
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

    #[test]
    fn sort_styled_lyrics_preserves_char_styles_across_chords_case_and_stubs() {
        let input = "Verse 1\n[G]Amazing grace how sweet the sound\nThat saved a\nwretch like me";
        let mut styles = vec![CharStyle::normal(); input.chars().count()];
        // Mark "grace" bold and "wretch" underlined+italic
        let grace_start = input.find("grace").unwrap();
        for st in &mut styles[grace_start..grace_start + 5] {
            st.bold = true;
        }
        let wretch_start = input.find("wretch").unwrap();
        for st in &mut styles[wretch_start..wretch_start + 6] {
            st.italic = true;
            st.underline = true;
        }

        let settings = SortSettings {
            strip_chords: true,
            text_case: TextCase::Uppercase,
            ..Default::default()
        };
        let cards = sort_styled_lyrics_with_fit(input, &styles, &settings, |s, _| s.width() <= 44);
        assert_eq!(cards.len(), 2);
        assert_eq!(
            cards[0].card.lines,
            vec![
                "AMAZING GRACE HOW SWEET THE SOUND",
                "THAT SAVED A WRETCH",
            ]
        );
        // "GRACE" starts at char index 8 on line 0
        assert!(cards[0].line_styles[0][8..13].iter().all(|s| s.bold));
        assert!(!cards[0].line_styles[0][0].bold);
        // "WRETCH" was pulled from card 1 onto card 0 line 1 (starts at char index 13)
        assert!(cards[0].line_styles[1][13..19].iter().all(|s| s.italic && s.underline));
        assert_eq!(cards[1].card.lines, vec!["LIKE ME"]);
    }
}
