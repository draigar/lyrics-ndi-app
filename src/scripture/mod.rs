pub mod index;
pub mod matcher;
pub mod paginator;
pub mod reference;

use std::time::{Duration, Instant};

use crate::bible::{BibleLibrary, VerseRange, VerseRef};

pub use index::{ScriptureIndex, normalize_tokens};
pub use matcher::{
    DEFAULT_AUTO_RELEASE_CONFIDENCE, MIN_CONFIDENCE_MARGIN, MatchDecision, MatchReason,
    ScriptureCandidate,
};
pub use paginator::paginate_scripture_card;
pub use reference::{ParsedReference, extract_references};

const CHAPTER_ONLY_SETTLE_WINDOW: Duration = Duration::from_millis(300);
const SEQUENTIAL_CONTEXT_TTL: Duration = Duration::from_secs(90);
const ANTI_JITTER_COOLDOWN: Duration = Duration::from_millis(1500);

/// High-level offline scripture matching engine with 300ms chapter-only settle timer,
/// sequential next-verse boosting, and conservative auto-release safety gating.
pub struct ScriptureEngine {
    index: ScriptureIndex,
    pending_chapter: Option<(VerseRange, Instant)>,
    last_released: Option<(VerseRange, Instant)>,
    pub auto_release_confidence: f32,
}

impl ScriptureEngine {
    pub fn new(library: &BibleLibrary, auto_release_confidence: f32) -> Self {
        let index = ScriptureIndex::build(library);
        Self {
            index,
            pending_chapter: None,
            last_released: None,
            auto_release_confidence: auto_release_confidence.clamp(0.55, 0.98),
        }
    }

    pub fn rebuild_index(&mut self, library: &BibleLibrary) {
        self.index = ScriptureIndex::build(library);
    }

    pub fn record_released(&mut self, range: VerseRange) {
        self.last_released = Some((range, Instant::now()));
        self.pending_chapter = None;
    }

    pub fn active_anchor(&self) -> Option<VerseRef> {
        self.last_released.and_then(|(range, ts)| {
            if ts.elapsed() <= SEQUENTIAL_CONTEXT_TTL {
                Some(range.end_ref())
            } else {
                None
            }
        })
    }

    /// Evaluate a live Whisper transcript and return an `AutoRelease`, `SuggestOnly`, or `NoMatch`.
    pub fn evaluate_transcript(
        &mut self,
        transcript: &str,
        library: &BibleLibrary,
        now: Instant,
    ) -> MatchDecision {
        // 1. Check explicit spoken/typed citation first.
        let refs = extract_references(transcript, library);
        if let Some(parsed) = refs.last() {
            if parsed.chapter_only {
                match &self.pending_chapter {
                    Some((prev_r, started))
                        if prev_r.book == parsed.range.book
                            && prev_r.chapter == parsed.range.chapter =>
                    {
                        if now.duration_since(*started) >= CHAPTER_ONLY_SETTLE_WINDOW {
                            let range = *prev_r;
                            self.pending_chapter = None;
                            let primary = ScriptureCandidate {
                                range,
                                confidence: 0.96,
                                matched_tokens: 0,
                                matched_trigrams: 0,
                                reason: MatchReason::ExplicitCitation,
                                preview_text: library
                                    .get_range_text(range, None)
                                    .unwrap_or_default(),
                            };
                            return MatchDecision::AutoRelease {
                                primary,
                                runners_up: Vec::new(),
                            };
                        }
                    }
                    _ => {
                        self.pending_chapter = Some((parsed.range, now));
                    }
                }
                let preview = ScriptureCandidate {
                    range: parsed.range,
                    confidence: 0.78,
                    matched_tokens: 0,
                    matched_trigrams: 0,
                    reason: MatchReason::ExplicitCitation,
                    preview_text: library
                        .get_range_text(parsed.range, None)
                        .unwrap_or_default(),
                };
                return MatchDecision::SuggestOnly {
                    candidates: vec![preview],
                };
            }

            // Explicit book + chapter + verse -> auto-release immediately (with anti-dup guard).
            self.pending_chapter = None;
            let current_live = self.last_released.map(|(r, _)| r);
            if current_live == Some(parsed.range) {
                return MatchDecision::SuggestOnly {
                    candidates: vec![ScriptureCandidate {
                        range: parsed.range,
                        confidence: 0.99,
                        matched_tokens: 0,
                        matched_trigrams: 0,
                        reason: MatchReason::ExplicitCitation,
                        preview_text: library
                            .get_range_text(parsed.range, None)
                            .unwrap_or_default(),
                    }],
                };
            }

            let primary = ScriptureCandidate {
                range: parsed.range,
                confidence: 0.99,
                matched_tokens: 0,
                matched_trigrams: 0,
                reason: MatchReason::ExplicitCitation,
                preview_text: library
                    .get_range_text(parsed.range, None)
                    .unwrap_or_default(),
            };
            let mut runners_up = Vec::new();
            if let Some(alt) = parsed.alternate {
                runners_up.push(ScriptureCandidate {
                    range: alt,
                    confidence: 0.72,
                    matched_tokens: 0,
                    matched_trigrams: 0,
                    reason: MatchReason::ExplicitCitation,
                    preview_text: library.get_range_text(alt, None).unwrap_or_default(),
                });
            }
            return MatchDecision::AutoRelease {
                primary,
                runners_up,
            };
        }

        // If a chapter-only citation was waiting and elapsed without a verse arriving, release it now.
        if let Some((pending_range, started)) = self.pending_chapter
            && now.duration_since(started) >= CHAPTER_ONLY_SETTLE_WINDOW
        {
            self.pending_chapter = None;
            return MatchDecision::AutoRelease {
                primary: ScriptureCandidate {
                    range: pending_range,
                    confidence: 0.95,
                    matched_tokens: 0,
                    matched_trigrams: 0,
                    reason: MatchReason::ExplicitCitation,
                    preview_text: library
                        .get_range_text(pending_range, None)
                        .unwrap_or_default(),
                },
                runners_up: Vec::new(),
            };
        }

        // 2. Word-based cross-translation matching.
        let anchor = self.last_released.and_then(|(r, ts)| {
            if now.duration_since(ts) <= SEQUENTIAL_CONTEXT_TTL {
                Some(r.end_ref())
            } else {
                None
            }
        });
        let recent_live = self.last_released.and_then(|(r, ts)| {
            if now.duration_since(ts) < ANTI_JITTER_COOLDOWN {
                Some(r)
            } else {
                None
            }
        });
        let current_live = self.last_released.map(|(r, _)| r);

        let candidates = matcher::match_words(transcript, &self.index, library, anchor, 5);
        if candidates.is_empty() {
            return MatchDecision::NoMatch;
        }

        // During anti-jitter cooldown, hold word matches in suggestions to prevent ping-pong.
        if recent_live.is_some() {
            return MatchDecision::SuggestOnly { candidates };
        }

        matcher::apply_conservative_gate(
            candidates,
            self.auto_release_confidence,
            anchor,
            current_live,
            false,
        )
    }

    /// Instant manual omnibar search (citation lookup first, then cross-translation keywords).
    pub fn manual_search(&self, query: &str, library: &BibleLibrary) -> Vec<ScriptureCandidate> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for parsed in extract_references(trimmed, library) {
            out.push(ScriptureCandidate {
                range: parsed.range,
                confidence: 0.99,
                matched_tokens: 0,
                matched_trigrams: 0,
                reason: MatchReason::ExplicitCitation,
                preview_text: library
                    .get_range_text(parsed.range, None)
                    .unwrap_or_default(),
            });
            if let Some(alt) = parsed.alternate {
                out.push(ScriptureCandidate {
                    range: alt,
                    confidence: 0.72,
                    matched_tokens: 0,
                    matched_trigrams: 0,
                    reason: MatchReason::ExplicitCitation,
                    preview_text: library.get_range_text(alt, None).unwrap_or_default(),
                });
            }
        }
        if !out.is_empty() {
            return out;
        }

        matcher::match_words(trimmed, &self.index, library, self.active_anchor(), 8)
            .into_iter()
            .map(|mut c| {
                c.reason = MatchReason::ManualSearch;
                c
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bible::BookId;
    use crate::renderer::{DisplayLayout, FrameRenderer, RenderSettings, TextAlign};
    use crate::style::SizingMode;

    #[test]
    fn word_quotes_auto_release_fast_and_casual_speech_never_releases() {
        let lib = BibleLibrary::load("BSB");
        let mut engine = ScriptureEngine::new(&lib, DEFAULT_AUTO_RELEASE_CONFIDENCE);
        let t0 = Instant::now();

        // Cross-translation quote: quoting KJV wording while output is BSB!
        let start = Instant::now();
        let d1 = engine.evaluate_transcript(
            "no weapon that is formed against thee shall prosper",
            &lib,
            t0,
        );
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        assert!(elapsed_ms < 50.0, "expected fast match, took {elapsed_ms:.2} ms");
        match d1 {
            MatchDecision::AutoRelease { primary, .. } => {
                assert_eq!(primary.range.to_string(), "Isaiah 54:17");
            }
            other => panic!("expected AutoRelease for Isaiah 54:17, got {other:?}"),
        }

        // Casual speech must NEVER auto-release!
        for casual in [
            "in the beginning of my talk today",
            "god is good all the time",
            "thank you jesus for this morning",
            "we are going to talk about love",
        ] {
            let dec = engine.evaluate_transcript(casual, &lib, t0 + Duration::from_secs(5));
            assert!(
                !matches!(dec, MatchDecision::AutoRelease { .. }),
                "casual speech falsely auto-released: '{casual}' -> {dec:?}"
            );
        }
    }

    #[test]
    fn sequential_context_boosts_next_verse() {
        let lib = BibleLibrary::load("KJV");
        let mut engine = ScriptureEngine::new(&lib, DEFAULT_AUTO_RELEASE_CONFIDENCE);
        let t0 = Instant::now();

        engine.record_released(VerseRange::single(VerseRef::new(BookId(18), 23, 1)));
        let dec = engine.evaluate_transcript(
            "he maketh me to lie down in green pastures",
            &lib,
            t0 + Duration::from_secs(4),
        );
        match dec {
            MatchDecision::AutoRelease { primary, .. } => {
                assert_eq!(primary.range.to_string(), "Psalms 23:2");
            }
            other => panic!("expected AutoRelease for Psalm 23:2, got {other:?}"),
        }
    }

    #[test]
    fn long_verse_paginates_without_dropping_below_min_floor() {
        let lib = BibleLibrary::load("KJV");
        let esther_8_9 = lib.get_verse_text(VerseRef::new(BookId(16), 8, 9), Some("KJV")).unwrap();
        let mut renderer = FrameRenderer::new();

        let lt_settings = RenderSettings {
            layout: DisplayLayout::LowerThird,
            sizing_mode: SizingMode::AutoCard,
            align: TextAlign::Center,
            ..Default::default()
        };
        let lt_pages = paginate_scripture_card(&mut renderer, esther_8_9, "Esther 8:9 · KJV", &lt_settings);
        assert!(lt_pages.len() >= 2, "Esther 8:9 should paginate in LowerThird");
        for p in &lt_pages {
            let sz = renderer.resolve_font_size_for_card(p, &lt_settings);
            assert!(sz >= DisplayLayout::LowerThird.min_floor());
        }

        let fv_settings = RenderSettings {
            layout: DisplayLayout::FullView,
            sizing_mode: SizingMode::AutoCard,
            align: TextAlign::Center,
            ..Default::default()
        };
        let fv_pages = paginate_scripture_card(&mut renderer, esther_8_9, "Esther 8:9 · KJV", &fv_settings);
        for p in &fv_pages {
            let sz = renderer.resolve_font_size_for_card(p, &fv_settings);
            assert!(sz >= DisplayLayout::FullView.min_floor());
        }
    }
}
