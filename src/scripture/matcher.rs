use std::collections::{HashMap, HashSet};

use crate::bible::{BibleLibrary, VerseRange, VerseRef};

use super::index::{CanonId, ScriptureIndex, hash_bigram, hash_trigram, is_stopword, normalize_tokens};

pub const DEFAULT_AUTO_RELEASE_CONFIDENCE: f32 = 0.82;
pub const MIN_CONFIDENCE_MARGIN: f32 = 0.14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchReason {
    ExplicitCitation,
    WordMatch,
    SequentialNext,
    ManualSearch,
}

impl MatchReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::ExplicitCitation => "Citation",
            Self::WordMatch => "Word Match",
            Self::SequentialNext => "Next Verse",
            Self::ManualSearch => "Search",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScriptureCandidate {
    pub range: VerseRange,
    pub confidence: f32,
    pub matched_tokens: usize,
    pub matched_trigrams: usize,
    pub reason: MatchReason,
    pub preview_text: String,
}

#[derive(Debug, Clone)]
pub enum MatchDecision {
    AutoRelease {
        primary: ScriptureCandidate,
        runners_up: Vec<ScriptureCandidate>,
    },
    SuggestOnly {
        candidates: Vec<ScriptureCandidate>,
    },
    NoMatch,
}

/// Score a spoken transcript against `index` using trailing sub-windows, bigram/trigram recall,
/// IDF-weighted tokens, order-preserving subsequence alignment, and optional sequential context.
pub fn match_words(
    transcript: &str,
    index: &ScriptureIndex,
    library: &BibleLibrary,
    sequential_anchor: Option<VerseRef>,
    max_candidates: usize,
) -> Vec<ScriptureCandidate> {
    let full_tokens = normalize_tokens(transcript);
    if full_tokens.len() < 3 {
        return Vec::new();
    }

    // Focus on trailing window sizes so earlier sermon chatter does not dilute the quote.
    let window = if full_tokens.len() > 22 {
        &full_tokens[full_tokens.len() - 22..]
    } else {
        &full_tokens[..]
    };

    let mut raw_scores: HashMap<CanonId, (f32, usize, usize)> = HashMap::with_capacity(256);

    // 1. Trigram hits (very high selectivity)
    for w in window.windows(3) {
        if w.iter().all(|t| is_stopword(t)) {
            continue;
        }
        let h = hash_trigram(&w[0], &w[1], &w[2]);
        if let Some(postings) = index.trigram_postings.get(&h) {
            // Skip overly common trigrams
            if postings.len() > 160 {
                continue;
            }
            let rarity = (200.0 / postings.len() as f32).ln().max(0.5);
            let boost = 3.2 + rarity;
            for &cid in postings {
                let entry = raw_scores.entry(cid).or_insert((0.0, 0, 0));
                entry.0 += boost;
                entry.2 += 1;
            }
        }
    }

    // 2. Bigram hits
    for w in window.windows(2) {
        if w.iter().all(|t| is_stopword(t)) {
            continue;
        }
        let h = hash_bigram(&w[0], &w[1]);
        if let Some(postings) = index.bigram_postings.get(&h) {
            if postings.len() > 600 {
                continue;
            }
            let rarity = (650.0 / postings.len() as f32).ln().max(0.3);
            let boost = 1.4 + 0.6 * rarity;
            for &cid in postings {
                let entry = raw_scores.entry(cid).or_insert((0.0, 0, 0));
                entry.0 += boost;
                entry.1 += 1;
            }
        }
    }

    // 3. IDF-weighted distinct non-stopword token hits
    let mut seen_toks = HashSet::new();
    for tok in window {
        if tok.len() < 2 || is_stopword(tok) || !seen_toks.insert(tok.as_str()) {
            continue;
        }
        let idf = index.idf(tok);
        if idf <= 0.0 {
            continue;
        }
        if let Some(postings) = index.token_postings.get(tok) {
            // Only accumulate from tokens reasonably discriminative in stage 1
            if postings.len() > 4500 {
                continue;
            }
            for &cid in postings {
                let entry = raw_scores.entry(cid).or_insert((0.0, 0, 0));
                entry.0 += idf * 0.65;
            }
        }
    }

    if raw_scores.is_empty() {
        return Vec::new();
    }

    // Take top ~40 candidates for precise order-preserving subsequence re-scoring.
    let mut pool: Vec<(CanonId, f32, usize, usize)> = raw_scores
        .into_iter()
        .map(|(cid, (sc, bg, tg))| (cid, sc, bg, tg))
        .collect();
    pool.sort_by(|a, b| b.1.total_cmp(&a.1));
    pool.truncate(40);

    // Also inject sequential next verses into the re-score pool when context is active.
    if let Some(anchor) = sequential_anchor {
        for delta in 1..=2u16 {
            let next_ref = VerseRef::new(anchor.book, anchor.chapter, anchor.verse + delta);
            if let Some(&cid) = index.ref_to_id.get(&next_ref)
                && !pool.iter().any(|x| x.0 == cid)
            {
                pool.push((cid, 0.0, 0, 0));
            }
        }
    }

    // Build candidate list using multiple trailing sub-windows so leading preamble doesn't penalize recall.
    let sub_windows: Vec<&[String]> = build_sub_windows(window);
    let mut scored: Vec<ScriptureCandidate> = Vec::with_capacity(pool.len());

    for (cid, _raw, _bg, tg_hits) in pool {
        let vref = index.refs[cid as usize];
        let variants = &index.variants[cid as usize];

        let mut best_conf = 0.0f32;
        let mut best_distinct = 0usize;
        let mut best_trigrams = tg_hits;

        for variant_tokens in variants {
            for sw in &sub_windows {
                let (conf, distinct, sw_tg) =
                    score_subsequence_alignment(sw, variant_tokens, index);
                if conf > best_conf || (conf == best_conf && distinct > best_distinct) {
                    best_conf = conf;
                    best_distinct = distinct;
                    best_trigrams = best_trigrams.max(sw_tg);
                }
            }
        }

        // Sequential context boost when reading continuously through a chapter.
        let mut reason = MatchReason::WordMatch;
        if let Some(anchor) = sequential_anchor
            && vref.book == anchor.book
            && vref.chapter == anchor.chapter
        {
            if vref.verse == anchor.verse + 1 {
                if best_distinct >= 3 {
                    best_conf = (best_conf + 0.16).min(0.99);
                    reason = MatchReason::SequentialNext;
                }
            } else if vref.verse == anchor.verse + 2 {
                if best_distinct >= 3 {
                    best_conf = (best_conf + 0.10).min(0.98);
                    reason = MatchReason::SequentialNext;
                }
            } else if vref.verse != anchor.verse && best_distinct >= 4 {
                best_conf = (best_conf + 0.04).min(0.97);
            }
        }

        // Penalize short generic fragments so phrases like "in the beginning" alone stay below gate.
        if best_distinct < 3 {
            best_conf *= 0.45;
        } else if best_distinct == 3 && best_trigrams == 0 {
            best_conf *= 0.68;
        } else if best_distinct == 4 && best_trigrams == 0 && reason != MatchReason::SequentialNext {
            best_conf *= 0.86;
        }

        if best_conf < 0.28 {
            continue;
        }

        let range = VerseRange::single(vref);
        let preview_text = library
            .get_range_text(range, None)
            .unwrap_or_default();

        scored.push(ScriptureCandidate {
            range,
            confidence: best_conf.clamp(0.0, 0.99),
            matched_tokens: best_distinct,
            matched_trigrams: best_trigrams,
            reason,
            preview_text,
        });
    }

    scored.sort_by(|a, b| {
        b.confidence
            .total_cmp(&a.confidence)
            .then_with(|| b.matched_tokens.cmp(&a.matched_tokens))
            .then_with(|| b.matched_trigrams.cmp(&a.matched_trigrams))
    });
    scored.truncate(max_candidates);
    scored
}

fn build_sub_windows(window: &[String]) -> Vec<&[String]> {
    let n = window.len();
    let mut out = vec![window];
    for &k in &[14usize, 10, 7] {
        if n > k {
            out.push(&window[n - k..]);
        }
    }
    out
}

/// Score a query token window against a single verse's normalized tokens, rewarding:
/// - Total IDF coverage of query words found in the verse
/// - Exact relative order (longest increasing match chain)
/// - Contiguous trigram matches
fn score_subsequence_alignment(
    query: &[String],
    verse: &[String],
    index: &ScriptureIndex,
) -> (f32, usize, usize) {
    if query.is_empty() || verse.is_empty() {
        return (0.0, 0, 0);
    }

    let mut distinct_non_stop: HashSet<&str> = HashSet::new();
    let mut matched_idf = 0.0f32;
    let mut total_query_idf = 0.0f32;

    // Order-preserving match greedy scan against verse positions
    let mut last_pos: usize = 0;
    let mut in_order_hits: usize = 0;
    let mut total_hits: usize = 0;
    let mut seen_for_idf: HashSet<&str> = HashSet::new();

    for q in query {
        let w = index.idf(q).max(0.25);
        if seen_for_idf.insert(q.as_str()) {
            total_query_idf += w;
        }

        if let Some(pos) = verse[last_pos..].iter().position(|vt| vt == q) {
            total_hits += 1;
            in_order_hits += 1;
            last_pos += pos + 1;
            if !is_stopword(q) && distinct_non_stop.insert(q.as_str()) {
                matched_idf += w;
            } else if is_stopword(q) && seen_for_idf.contains(q.as_str()) {
                matched_idf += w * 0.45;
            }
        } else if verse.iter().any(|vt| vt == q) {
            total_hits += 1;
            if !is_stopword(q) && distinct_non_stop.insert(q.as_str()) {
                matched_idf += w * 0.72;
            }
        }
    }

    let distinct_count = distinct_non_stop.len();
    if distinct_count == 0 {
        return (0.0, 0, 0);
    }

    // Count exact contiguous trigram hits inside the verse.
    let mut trigrams = 0usize;
    if query.len() >= 3 && verse.len() >= 3 {
        for qw in query.windows(3) {
            if qw.iter().all(|t| is_stopword(t)) {
                continue;
            }
            if verse.windows(3).any(|vw| vw == qw) {
                trigrams += 1;
            }
        }
    }

    let query_coverage = (matched_idf / total_query_idf.max(1.0)).clamp(0.0, 1.0);
    let verse_non_stop_total = verse.iter().filter(|t| !is_stopword(t)).count().max(1) as f32;
    let verse_coverage = (distinct_count as f32 / verse_non_stop_total).clamp(0.0, 1.0);
    let order_ratio = if total_hits > 0 {
        in_order_hits as f32 / total_hits as f32
    } else {
        0.0
    };
    let tg_bonus = (trigrams as f32 * 0.09).min(0.24);
    let depth_bonus = ((distinct_count.saturating_sub(3)) as f32 * 0.045).min(0.18);

    // Combine query precision (IDF), order fidelity, partial verse coverage, and contiguous phrases.
    let mut conf = 0.50 * query_coverage
        + 0.16 * order_ratio
        + 0.16 * verse_coverage.sqrt()
        + tg_bonus
        + depth_bonus;

    // Require strong IDF evidence when verse is long and only a tiny phrase matched.
    if verse_non_stop_total >= 10.0 && distinct_count <= 3 && trigrams == 0 {
        conf *= 0.65;
    }

    (conf.clamp(0.0, 0.99), distinct_count, trigrams)
}

/// Apply the conservative Auto-Release safety gate.
pub fn apply_conservative_gate(
    candidates: Vec<ScriptureCandidate>,
    threshold: f32,
    sequential_anchor: Option<VerseRef>,
    current_live: Option<VerseRange>,
    allow_same_verse: bool,
) -> MatchDecision {
    let Some(primary) = candidates.first().cloned() else {
        return MatchDecision::NoMatch;
    };
    let second = candidates.get(1);

    let is_seq_next = sequential_anchor.is_some_and(|a| {
        primary.range.book == a.book
            && primary.range.chapter == a.chapter
            && (primary.range.start_verse == a.verse + 1
                || primary.range.start_verse == a.verse + 2)
    });

    let min_tokens_ok = primary.matched_tokens >= 5
        || (primary.matched_tokens >= 4 && primary.matched_trigrams >= 2 && primary.confidence >= 0.90)
        || (primary.matched_tokens >= 4 && primary.matched_trigrams >= 1 && is_seq_next);

    let conf_ok = primary.confidence >= threshold;

    let margin_ok = match second {
        None => true,
        Some(sec) => {
            let diff = primary.confidence - sec.confidence;
            diff >= MIN_CONFIDENCE_MARGIN || (is_seq_next && diff >= 0.04)
        }
    };

    let not_duplicate_live = allow_same_verse || current_live != Some(primary.range);

    if min_tokens_ok && conf_ok && margin_ok && not_duplicate_live {
        let runners_up = candidates.into_iter().skip(1).take(4).collect();
        MatchDecision::AutoRelease {
            primary,
            runners_up,
        }
    } else {
        MatchDecision::SuggestOnly { candidates }
    }
}
