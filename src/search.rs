use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::Deserialize;

static LRC_TIMESTAMP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:\[\d{1,2}:\d{2}(?:\.\d{1,3})?\]\s*)+").unwrap());
static NON_SPEECH_MARKER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)\[[^\]]*\]|\([^)]*\)|\*[^*]*\*").unwrap());

const HALLUCINATION_PHRASES: &[&str] = &[
    "thank you",
    "thank you very much",
    "thank you so much",
    "thanks for watching",
    "thanks for listening",
    "please subscribe",
    "see you next time",
    "bye",
    "bye bye",
    "goodbye",
    "you",
    "music",
    "singing",
    "applause",
    "laughter",
    "silence",
    "blank audio",
    "subtitles by",
];

#[derive(Debug, Clone)]
pub struct SongMatch {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub lyrics: String,
    pub source: &'static str,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibRecord {
    track_name: Option<String>,
    artist_name: Option<String>,
    album_name: Option<String>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LyricsOvhResponse {
    lyrics: Option<String>,
}

fn extract_lrclib_lyrics(rec: &LrcLibRecord) -> Option<String> {
    if let Some(plain) = &rec.plain_lyrics {
        let trimmed = plain.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(synced) = &rec.synced_lyrics {
        let cleaned = strip_lrc_timestamps(synced);
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
    }
    None
}

pub fn strip_lrc_timestamps(synced: &str) -> String {
    synced
        .lines()
        .map(|l| LRC_TIMESTAMP_RE.replace(l, "").trim().to_string())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn percent_encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push_str("%20"),
            other => {
                out.push('%');
                out.push_str(&format!("{other:02X}"));
            }
        }
    }
    out
}

/// Search LRCLIB (`/api/get` when artist + title are given, `/api/search` for keyword search),
/// falling back to `api.lyrics.ovh` when LRCLIB yields no usable lyrics.
pub fn search_songs(query: &str, artist: &str, title: &str) -> Result<Vec<SongMatch>, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("beacon/0.2.0 (https://github.com/local/beacon)")
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let q = query.trim();
    let artist_t = artist.trim();
    let title_t = title.trim();

    let mut matches: Vec<SongMatch> = Vec::new();
    let mut lrclib_err: Option<String> = None;

    // 1. Exact /api/get when both artist and title are provided.
    if !artist_t.is_empty() && !title_t.is_empty() {
        match client
            .get("https://lrclib.net/api/get")
            .query(&[("artist_name", artist_t), ("track_name", title_t)])
            .send()
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(rec) = resp.json::<LrcLibRecord>()
                    && let Some(lyrics) = extract_lrclib_lyrics(&rec)
                {
                    matches.push(SongMatch {
                        title: rec.track_name.unwrap_or_else(|| title_t.to_string()),
                        artist: rec.artist_name.unwrap_or_else(|| artist_t.to_string()),
                        album: rec.album_name,
                        lyrics,
                        source: "LRCLIB",
                    });
                }
            }
            Ok(_) => {}
            Err(e) => lrclib_err = Some(e.to_string()),
        }
    }

    // 2. /api/search for broader candidates.
    if matches.is_empty() {
        let mut params: Vec<(&str, &str)> = Vec::new();
        if !q.is_empty() {
            params.push(("q", q));
        } else {
            if !title_t.is_empty() {
                params.push(("track_name", title_t));
            }
            if !artist_t.is_empty() {
                params.push(("artist_name", artist_t));
            }
        }

        if !params.is_empty() {
            match client
                .get("https://lrclib.net/api/search")
                .query(&params)
                .send()
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(records) = resp.json::<Vec<LrcLibRecord>>() {
                        for rec in records {
                            if let Some(lyrics) = extract_lrclib_lyrics(&rec) {
                                matches.push(SongMatch {
                                    title: rec.track_name.unwrap_or_else(|| "Unknown Title".into()),
                                    artist: rec
                                        .artist_name
                                        .unwrap_or_else(|| "Unknown Artist".into()),
                                    album: rec.album_name,
                                    lyrics,
                                    source: "LRCLIB",
                                });
                            }
                        }
                    }
                }
                Ok(resp) => {
                    lrclib_err = Some(format!("LRCLIB HTTP {}", resp.status()));
                }
                Err(e) => {
                    lrclib_err = Some(e.to_string());
                }
            }
        }
    }

    if !matches.is_empty() {
        return Ok(matches);
    }

    // 3. Fallback to lyrics.ovh if we have artist + title (or "Artist - Title" in query).
    let (ovh_artist, ovh_title) = if !artist_t.is_empty() && !title_t.is_empty() {
        (Some(artist_t), Some(title_t))
    } else if let Some((a, t)) = q.split_once(" - ") {
        (Some(a.trim()), Some(t.trim()))
    } else {
        (None, None)
    };

    if let (Some(a), Some(t)) = (ovh_artist, ovh_title)
        && !a.is_empty()
        && !t.is_empty()
    {
        let url = format!(
            "https://api.lyrics.ovh/v1/{}/{}",
            percent_encode_segment(a),
            percent_encode_segment(t)
        );
        match client.get(url).send() {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(body) = resp.json::<LyricsOvhResponse>()
                    && let Some(lyrics) = body.lyrics
                    && !lyrics.trim().is_empty()
                {
                    matches.push(SongMatch {
                        title: t.to_string(),
                        artist: a.to_string(),
                        album: None,
                        lyrics: lyrics.trim().to_string(),
                        source: "lyrics.ovh",
                    });
                    return Ok(matches);
                }
            }
            Ok(_) => {}
            Err(e) => {
                if let Some(prev) = lrclib_err {
                    return Err(format!("LRCLIB: {prev}; lyrics.ovh: {e}"));
                }
                return Err(format!("lyrics.ovh error: {e}"));
            }
        }
    }

    if let Some(err) = lrclib_err {
        Err(format!("Search failed: {err}"))
    } else {
        Ok(matches)
    }
}

/// Live-mode transcript cleaner for Scripture listening and Worship Follow Singers.
/// Unlike `clean_transcript_for_search`, this preserves short Bible references (e.g. `"Ps 23 1"`,
/// `"Job 1 1"`) and retains up to 28 trailing words for fuller quote alignment.
pub fn clean_transcript_for_live(raw: &str) -> Option<String> {
    let stripped = NON_SPEECH_MARKER_RE.replace_all(raw, " ");
    let normalized_apos = stripped.replace(['’', '‘'], "'");

    let mut words: Vec<String> = Vec::new();
    for token in normalized_apos.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != ':' && c != '-');
        if trimmed.is_empty() {
            continue;
        }
        words.push(trimmed.to_string());
    }

    if words.len() < 2 {
        return None;
    }

    let joined = words.join(" ");
    let alnum_count = joined.chars().filter(|c| c.is_alphanumeric()).count();
    if alnum_count < 4 {
        return None;
    }

    let lower = joined.to_lowercase();
    if HALLUCINATION_PHRASES.iter().any(|&p| lower == p) {
        return None;
    }

    let first_lower = words[0].to_lowercase();
    if words.iter().all(|w| w.to_lowercase() == first_lower) {
        return None;
    }

    let tail_words = if words.len() > 28 {
        &words[words.len() - 28..]
    } else {
        &words[..]
    };

    Some(tail_words.join(" "))
}

/// Normalize and clean an offline speech-to-text transcript for lyrics web search.
/// Returns `None` if the text is empty, non-speech markers, or a common silence hallucination.
pub fn clean_transcript_for_search(raw: &str) -> Option<String> {
    let stripped = NON_SPEECH_MARKER_RE.replace_all(raw, " ");
    let normalized_apos = stripped.replace(['’', '‘'], "'");

    let mut words: Vec<String> = Vec::new();
    for token in normalized_apos.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'');
        if trimmed.is_empty() {
            continue;
        }
        words.push(trimmed.to_string());
    }

    if words.len() < 2 {
        return None;
    }

    let joined = words.join(" ");
    let alnum_count = joined.chars().filter(|c| c.is_alphanumeric()).count();
    if alnum_count < 7 {
        return None;
    }

    let lower = joined.to_lowercase();
    if HALLUCINATION_PHRASES.iter().any(|&p| lower == p) {
        return None;
    }

    // Reject degenerate repetitions like "you you you" or "la la la".
    let first_lower = words[0].to_lowercase();
    if words.iter().all(|w| w.to_lowercase() == first_lower) {
        return None;
    }

    // Keep at most the most recent 10 words so long utterances stay searchable.
    let tail_words = if words.len() > 10 {
        &words[words.len() - 10..]
    } else {
        &words[..]
    };

    Some(tail_words.join(" "))
}

/// Derive 1–2 search queries from a cleaned transcript snippet.
pub fn build_transcript_queries(cleaned: &str) -> Vec<String> {
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }

    let mut queries = vec![words.join(" ")];
    if words.len() >= 6 {
        let tail_phrase = words[words.len() - 4..].join(" ");
        if tail_phrase != queries[0] {
            queries.push(tail_phrase);
        }
    }
    queries
}

/// Search songs from a cleaned speech transcript, trying full phrase then shorter tail phrase.
pub fn search_from_transcript(cleaned_transcript: &str) -> Result<Vec<SongMatch>, String> {
    let queries = build_transcript_queries(cleaned_transcript);
    if queries.is_empty() {
        return Ok(Vec::new());
    }

    let mut combined: Vec<SongMatch> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
    let mut last_err: Option<String> = None;

    for q in &queries {
        match search_songs(q, "", "") {
            Ok(matches) => {
                for m in matches {
                    let key = (m.title.to_lowercase(), m.artist.to_lowercase());
                    if seen.insert(key) {
                        combined.push(m);
                    }
                }
                if !combined.is_empty() {
                    break;
                }
            }
            Err(e) => {
                last_err = Some(e);
            }
        }
    }

    if combined.is_empty()
        && let Some(err) = last_err
    {
        return Err(err);
    }
    Ok(combined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_lrc_timestamps_cleanly() {
        let synced = "[00:12.34] How great is our God\n[00:17.80][01:02.10] Sing with me\n";
        assert_eq!(
            strip_lrc_timestamps(synced),
            "How great is our God\nSing with me"
        );
    }

    #[test]
    fn percent_encodes_spaces_and_specials() {
        assert_eq!(
            percent_encode_segment("Chris Tomlin & Co."),
            "Chris%20Tomlin%20%26%20Co."
        );
    }

    #[test]
    fn clean_transcript_filters_noise_and_hallucinations() {
        assert_eq!(clean_transcript_for_search("[MUSIC]"), None);
        assert_eq!(clean_transcript_for_search("  Thank you. "), None);
        assert_eq!(clean_transcript_for_search("you you you"), None);
        assert_eq!(clean_transcript_for_search("Amen"), None);
        assert_eq!(
            clean_transcript_for_search("[SINGING] How great is our God!"),
            Some("How great is our God".to_string())
        );
    }

    #[test]
    fn build_transcript_queries_adds_tail_fallback_for_long_phrases() {
        let q = build_transcript_queries("the splendor of the king clothed in majesty");
        assert_eq!(
            q,
            vec![
                "the splendor of the king clothed in majesty".to_string(),
                "king clothed in majesty".to_string(),
            ]
        );
    }
}
