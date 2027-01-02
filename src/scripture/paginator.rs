use crate::renderer::{FrameRenderer, RenderSettings};
use crate::sorter::StyledCard;

/// Build one or more projection cards for a scripture passage, keeping font size at or above
/// the layout's readable minimum floor (`26px` LowerThird, `36px` FullView).
///
/// Only splits into `1/N`, `2/N` sub-cards when the text would overflow at `min_floor`.
pub fn paginate_scripture_card(
    renderer: &mut FrameRenderer,
    verse_text: &str,
    base_citation: &str,
    settings: &RenderSettings,
) -> Vec<StyledCard> {
    let trimmed = verse_text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let single = StyledCard::scripture(
        vec![trimmed.to_string()],
        base_citation.to_string(),
        Some("Scripture".to_string()),
    );
    if renderer.fits_at_min_floor(&single, settings) {
        return vec![single];
    }

    // Split into logical sentence/clause chunks, then greedily pack them into pages that fit at min_floor.
    let chunks = split_into_semantic_chunks(trimmed);
    let mut pages: Vec<String> = Vec::new();
    let mut current = String::new();

    for chunk in chunks {
        let candidate = if current.is_empty() {
            chunk.clone()
        } else {
            format!("{current} {chunk}")
        };
        let test_card = StyledCard::scripture(
            vec![candidate.clone()],
            format!("{base_citation} (1/2)"),
            Some("Scripture".to_string()),
        );
        if renderer.fits_at_min_floor(&test_card, settings) {
            current = candidate;
        } else if !current.is_empty() {
            pages.push(std::mem::take(&mut current));
            // Check whether single chunk itself fits; if not, split by words.
            let single_chunk = StyledCard::scripture(
                vec![chunk.clone()],
                format!("{base_citation} (1/2)"),
                Some("Scripture".to_string()),
            );
            if renderer.fits_at_min_floor(&single_chunk, settings) {
                current = chunk;
            } else {
                let word_pages = split_by_words(renderer, &chunk, base_citation, settings);
                for (idx, wp) in word_pages.into_iter().enumerate() {
                    if idx == 0 {
                        pages.push(wp);
                    } else if current.is_empty() {
                        current = wp;
                    } else {
                        pages.push(wp);
                    }
                }
            }
        } else {
            let word_pages = split_by_words(renderer, &chunk, base_citation, settings);
            pages.extend(word_pages);
        }
    }
    if !current.is_empty() {
        pages.push(current);
    }

    if pages.len() <= 1 {
        return vec![single];
    }

    let total = pages.len();
    pages
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let cit = format!("{base_citation} ({}/{})", i + 1, total);
            StyledCard::scripture(vec![text], cit, Some("Scripture".to_string()))
        })
        .collect()
}

fn split_into_semantic_chunks(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        cur.push(ch);
        if matches!(ch, '.' | ';' | '?' | '!' | ':') {
            let t = cur.trim();
            if t.len() >= 18 {
                chunks.push(t.to_string());
                cur.clear();
            }
        }
    }
    let rem = cur.trim();
    if !rem.is_empty() {
        if chunks.is_empty() {
            chunks.push(rem.to_string());
        } else if rem.len() < 16 {
            if let Some(last) = chunks.last_mut() {
                last.push(' ');
                last.push_str(rem);
            }
        } else {
            chunks.push(rem.to_string());
        }
    }
    if chunks.len() == 1 {
        // Retry splitting on commas if a single long sentence overflows.
        let mut comma_chunks = Vec::new();
        let mut buf = String::new();
        for ch in chunks[0].chars() {
            buf.push(ch);
            if ch == ',' && buf.trim().len() >= 20 {
                comma_chunks.push(buf.trim().to_string());
                buf.clear();
            }
        }
        let tail = buf.trim();
        if !tail.is_empty() {
            comma_chunks.push(tail.to_string());
        }
        if comma_chunks.len() > 1 {
            return comma_chunks;
        }
    }
    chunks
}

fn split_by_words(
    renderer: &mut FrameRenderer,
    text: &str,
    base_citation: &str,
    settings: &RenderSettings,
) -> Vec<String> {
    let mut pages = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        let test_card = StyledCard::scripture(
            vec![candidate.clone()],
            format!("{base_citation} (1/2)"),
            Some("Scripture".to_string()),
        );
        if renderer.fits_at_min_floor(&test_card, settings) || current.is_empty() {
            current = candidate;
        } else {
            pages.push(std::mem::take(&mut current));
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        pages.push(current);
    }
    pages
}
