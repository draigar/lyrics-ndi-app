use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use crate::bible::{BibleLibrary, VerseRef};

/// Compact identifier for a canonical verse inside `ScriptureIndex`.
pub type CanonId = u32;

const STOPWORDS: &[&str] = &[
    "the", "and", "of", "to", "in", "a", "an", "that", "for", "is", "it", "be", "as", "with",
    "his", "he", "not", "by", "on", "but", "from", "at", "this", "are", "was", "were", "will",
    "have", "has", "had", "or", "all", "they", "their", "them", "we", "our", "us", "you", "your",
    "i", "me", "my", "so", "who", "which", "when", "there", "then", "also", "no", "if", "into",
    "out", "up", "about", "what", "shall", "lord", "god",
];

/// Map archaic KJV/ASV English words to modern equivalents so cross-translation quotes match.
pub fn normalize_archaic(word: &str) -> &str {
    match word {
        "thee" | "thou" | "ye" => "you",
        "thy" | "thine" => "your",
        "hath" => "has",
        "hast" => "have",
        "saith" => "says",
        "doth" => "does",
        "art" => "are",
        "unto" => "to",
        "shall" | "shalt" => "will",
        "cometh" => "comes",
        "goeth" => "goes",
        "doeth" => "does",
        "sayeth" => "says",
        "loveth" => "loves",
        "believeth" => "believes",
        "knoweth" => "knows",
        "heareth" => "hears",
        "seeth" => "sees",
        "maketh" => "makes",
        "giveth" => "gives",
        "walketh" => "walks",
        "leadeth" => "leads",
        "restoreth" => "restores",
        "dwell" | "dwelleth" => "dwell",
        "shew" => "show",
        "spake" => "spoke",
        "verily" => "truly",
        "whosoever" | "whoever" => "whoever",
        "whatsoever" => "whatever",
        "wherefore" => "therefore",
        other => other,
    }
}

pub fn is_stopword(token: &str) -> bool {
    STOPWORDS.binary_search(&token).is_ok() || STOPWORDS.contains(&token)
}

/// Normalize text into archaic-aligned lowercase tokens.
pub fn normalize_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else if ch == '\'' || ch == '\u{2019}' {
            // Skip apostrophe inside contractions/possessives ("lord's" -> "lords")
            continue;
        } else if !cur.is_empty() {
            out.push(normalize_archaic(&cur).to_string());
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(normalize_archaic(&cur).to_string());
    }
    out
}

#[inline]
pub fn hash_bigram(a: &str, b: &str) -> u64 {
    let mut h = FnvHasher::default();
    a.hash(&mut h);
    0xffu8.hash(&mut h);
    b.hash(&mut h);
    h.finish()
}

#[inline]
pub fn hash_trigram(a: &str, b: &str, c: &str) -> u64 {
    let mut h = FnvHasher::default();
    a.hash(&mut h);
    0xffu8.hash(&mut h);
    b.hash(&mut h);
    0xffu8.hash(&mut h);
    c.hash(&mut h);
    h.finish()
}

/// Fast deterministic non-crypto hasher (FNV-1a 64-bit) for n-gram indexing.
#[derive(Clone, Copy)]
struct FnvHasher(u64);

impl Default for FnvHasher {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for FnvHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Compact token representation for fast subsequence scoring against a canonical verse.
#[derive(Debug, Clone)]
pub struct IndexedVerseVariant {
    pub tokens: Vec<String>,
}

/// Cross-translation inverted index mapping normalized tokens, bigrams, and trigrams
/// across all locally installed Bible translations back to canonical `VerseRef`.
#[derive(Debug, Clone)]
pub struct ScriptureIndex {
    pub refs: Vec<VerseRef>,
    pub ref_to_id: HashMap<VerseRef, CanonId>,
    /// Token variants per canonical verse (one per distinct translation wording).
    pub variants: Vec<Vec<Vec<String>>>,
    /// Inverted token index: token -> sorted unique `CanonId` postings.
    pub token_postings: HashMap<String, Vec<CanonId>>,
    /// Precomputed inverse document frequency weights.
    pub token_idf: HashMap<String, f32>,
    /// Bigram hash -> sorted unique `CanonId` postings.
    pub bigram_postings: HashMap<u64, Vec<CanonId>>,
    /// Trigram hash -> sorted unique `CanonId` postings.
    pub trigram_postings: HashMap<u64, Vec<CanonId>>,
}

impl ScriptureIndex {
    pub fn build(library: &BibleLibrary) -> Self {
        let mut refs: Vec<VerseRef> = Vec::with_capacity(31_200);
        let mut ref_to_id: HashMap<VerseRef, CanonId> = HashMap::with_capacity(31_200);
        let mut variants: Vec<Vec<Vec<String>>> = Vec::with_capacity(31_200);
        let mut token_postings: HashMap<String, Vec<CanonId>> = HashMap::with_capacity(20_000);
        let mut bigram_postings: HashMap<u64, Vec<CanonId>> = HashMap::with_capacity(120_000);
        let mut trigram_postings: HashMap<u64, Vec<CanonId>> = HashMap::with_capacity(200_000);

        for translation in library.translations() {
            for (&vref, text) in &translation.verses {
                let cid = match ref_to_id.get(&vref) {
                    Some(&id) => id,
                    None => {
                        let id = refs.len() as CanonId;
                        refs.push(vref);
                        ref_to_id.insert(vref, id);
                        variants.push(Vec::new());
                        id
                    }
                };

                let tokens = normalize_tokens(text);
                if tokens.is_empty() {
                    continue;
                }

                // Store distinct tokenized variants so identical verses across KJV/ASV don't duplicate work.
                let vlist = &mut variants[cid as usize];
                if vlist.iter().any(|existing| existing == &tokens) {
                    continue;
                }
                vlist.push(tokens.clone());

                for tok in &tokens {
                    let list = token_postings.entry(tok.clone()).or_default();
                    if list.last() != Some(&cid) {
                        list.push(cid);
                    }
                }
                for w in tokens.windows(2) {
                    let h = hash_bigram(&w[0], &w[1]);
                    let list = bigram_postings.entry(h).or_default();
                    if list.last() != Some(&cid) {
                        list.push(cid);
                    }
                }
                for w in tokens.windows(3) {
                    let h = hash_trigram(&w[0], &w[1], &w[2]);
                    let list = trigram_postings.entry(h).or_default();
                    if list.last() != Some(&cid) {
                        list.push(cid);
                    }
                }
            }
        }

        // Deduplicate postings only where later translations revisited earlier `cid`s.
        let n_docs = refs.len().max(1) as f32;
        let mut token_idf = HashMap::with_capacity(token_postings.len());
        for (tok, list) in &mut token_postings {
            list.sort_unstable();
            list.dedup();
            let df = list.len() as f32;
            let mut idf = ((n_docs + 1.0) / (df + 1.0)).ln() + 1.0;
            if is_stopword(tok) {
                idf *= 0.2;
            }
            token_idf.insert(tok.clone(), idf);
        }
        for list in bigram_postings.values_mut() {
            if list.len() > 1 {
                list.sort_unstable();
                list.dedup();
            }
        }
        for list in trigram_postings.values_mut() {
            if list.len() > 1 {
                list.sort_unstable();
                list.dedup();
            }
        }

        Self {
            refs,
            ref_to_id,
            variants,
            token_postings,
            token_idf,
            bigram_postings,
            trigram_postings,
        }
    }

    pub fn idf(&self, token: &str) -> f32 {
        self.token_idf.get(token).copied().unwrap_or(0.0)
    }
}
