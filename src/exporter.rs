use std::fmt::Write;

use crate::sorter::Card;

/// Export cards as plain text separated by a blank line.
/// Labels are internal only and are omitted from plain frame text.
pub fn plain(cards: &[Card]) -> String {
    let mut out = String::new();
    for (idx, card) in cards.iter().enumerate() {
        if idx > 0 {
            out.push_str("\n\n");
        }
        out.push_str(&card.lines.join("\n"));
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Export cards prefixed with a 1-based index (and internal section label if present)
/// so an operator can step through them.
pub fn numbered(cards: &[Card]) -> String {
    let mut out = String::new();
    for (idx, card) in cards.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        match &card.label {
            Some(label) => {
                let _ = writeln!(out, "{}. [{}]", idx + 1, label);
            }
            None => {
                let _ = writeln!(out, "{}.", idx + 1);
            }
        }
        for line in &card.lines {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cards() -> Vec<Card> {
        vec![
            Card {
                label: Some("Verse 1".into()),
                lines: vec!["Line one".into(), "Line two".into()],
            },
            Card {
                label: None,
                lines: vec!["Line three".into()],
            },
        ]
    }

    #[test]
    fn plain_separates_cards_with_blank_line_and_omits_labels() {
        let out = plain(&sample_cards());
        assert_eq!(out, "Line one\nLine two\n\nLine three\n");
    }

    #[test]
    fn numbered_prefixes_cards_and_shows_labels() {
        let out = numbered(&sample_cards());
        assert_eq!(
            out,
            "1. [Verse 1]\nLine one\nLine two\n\n2.\nLine three\n"
        );
    }
}
