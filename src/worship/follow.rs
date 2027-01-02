use std::collections::HashSet;
use std::time::{Duration, Instant};

use crate::sorter::StyledCard;

const FOLLOW_THRESHOLD: f32 = 0.56;
const FOLLOW_MARGIN: f32 = 0.10;
const FOLLOW_COOLDOWN: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone)]
pub struct FollowMatch {
    pub target_index: usize,
    pub confidence: f32,
}

#[derive(Debug, Clone)]
struct CardTokens {
    tokens: Vec<String>,
    token_set: HashSet<String>,
    bigrams: HashSet<(String, String)>,
}

/// PewBeam-style live worship card follower that matches Whisper transcripts locally
/// against the active song's card deck (preferring forward momentum and chorus repeats).
#[derive(Debug, Default)]
pub struct SongFollower {
    indexed_cards: Vec<CardTokens>,
    last_advance: Option<Instant>,
}

impl SongFollower {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reindex(&mut self, cards: &[StyledCard]) {
        self.indexed_cards = cards
            .iter()
            .map(|c| {
                let joined = c.card.lines.join(" ");
                let tokens = tokenize(&joined);
                let token_set: HashSet<String> = tokens.iter().cloned().collect();
                let bigrams: HashSet<(String, String)> = tokens
                    .windows(2)
                    .map(|w| (w[0].clone(), w[1].clone()))
                    .collect();
                CardTokens {
                    tokens,
                    token_set,
                    bigrams,
                }
            })
            .collect();
        self.last_advance = None;
    }

    /// Build a compact Whisper `initial_prompt` seeded with the song's title and lyrics keywords.
    pub fn build_initial_prompt(&self, title: &str, cards: &[StyledCard]) -> String {
        let mut out = String::new();
        let t = title.trim();
        if !t.is_empty() {
            out.push_str(t);
            out.push_str(". ");
        }
        let mut seen = HashSet::new();
        for c in cards {
            for w in c.card.lines.join(" ").split_whitespace() {
                let clean = w.trim_matches(|ch: char| !ch.is_alphanumeric() && ch != '\'');
                if clean.len() < 3 {
                    continue;
                }
                if seen.insert(clean.to_ascii_lowercase()) {
                    if out.len() + clean.len() + 2 > 220 {
                        return out.trim().to_string();
                    }
                    out.push_str(clean);
                    out.push(' ');
                }
            }
        }
        out.trim().to_string()
    }

    /// Evaluate a live transcript and return `Some(FollowMatch)` when confident to advance.
    pub fn match_transcript(
        &mut self,
        transcript: &str,
        active_index: usize,
        now: Instant,
    ) -> Option<FollowMatch> {
        if self.indexed_cards.is_empty() {
            return None;
        }
        if let Some(last) = self.last_advance
            && now.duration_since(last) < FOLLOW_COOLDOWN
        {
            return None;
        }

        let query = tokenize(transcript);
        if query.len() < 2 {
            return None;
        }
        let tail = if query.len() > 10 {
            &query[query.len() - 10..]
        } else {
            &query[..]
        };

        let q_bigrams: Vec<(String, String)> = tail
            .windows(2)
            .map(|w| (w[0].clone(), w[1].clone()))
            .collect();

        let mut scores: Vec<(usize, f32)> = Vec::with_capacity(self.indexed_cards.len());
        let mut active_score = 0.0f32;

        for (idx, card) in self.indexed_cards.iter().enumerate() {
            if card.tokens.is_empty() {
                continue;
            }
            let hits = tail.iter().filter(|t| card.token_set.contains(*t)).count();
            if hits == 0 {
                continue;
            }
            let bg_hits = q_bigrams
                .iter()
                .filter(|bg| card.bigrams.contains(*bg))
                .count();

            let q_cov = hits as f32 / tail.len().max(1) as f32;
            let c_cov = hits as f32 / card.token_set.len().max(1) as f32;
            let bg_score = if q_bigrams.is_empty() {
                0.0
            } else {
                bg_hits as f32 / q_bigrams.len() as f32
            };

            let mut score = 0.42 * q_cov + 0.30 * c_cov + 0.28 * bg_score;
            // Smooth forward momentum prior for natural worship flow
            if idx == active_index + 1 {
                score += 0.14;
            } else if idx == active_index + 2 {
                score += 0.08;
            }
            if idx == active_index {
                active_score = score;
            }
            scores.push((idx, score.min(1.0)));
        }

        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        let &(best_idx, best_score) = scores.first()?;
        if best_idx == active_index {
            return None;
        }
        if best_score < FOLLOW_THRESHOLD {
            return None;
        }
        if best_score - active_score < FOLLOW_MARGIN {
            return None;
        }

        self.last_advance = Some(now);
        Some(FollowMatch {
            target_index: best_idx,
            confidence: best_score,
        })
    }
}

fn tokenize(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter_map(|w| {
            let trimmed = w.trim_matches('\'').to_ascii_lowercase();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sorter::Card;

    #[test]
    fn follows_sequential_lines_and_chorus_repeats() {
        let cards = vec![
            StyledCard::plain(Card {
                label: Some("Verse 1".into()),
                lines: vec!["Amazing grace how sweet the sound".into()],
            }),
            StyledCard::plain(Card {
                label: Some("Verse 1".into()),
                lines: vec!["That saved a wretch like me".into()],
            }),
            StyledCard::plain(Card {
                label: Some("Chorus".into()),
                lines: vec!["I once was lost but now am found".into()],
            }),
        ];
        let mut follower = SongFollower::new();
        follower.reindex(&cards);
        let t0 = Instant::now();

        let m1 = follower.match_transcript("that saved a wretch like me", 0, t0);
        assert_eq!(m1.unwrap().target_index, 1);

        let m2 = follower.match_transcript(
            "i once was lost but now am found",
            1,
            t0 + Duration::from_secs(2),
        );
        assert_eq!(m2.unwrap().target_index, 2);

        // Unrelated speech should not jump cards
        let m3 = follower.match_transcript(
            "please be seated everyone this morning",
            2,
            t0 + Duration::from_secs(4),
        );
        assert!(m3.is_none());
    }
}
