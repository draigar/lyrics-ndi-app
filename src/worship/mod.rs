pub mod follow;

use std::fs;
use std::path::Path;

pub use follow::{FollowMatch, SongFollower};

/// Import a song file (`.txt`, ChordPro `.cho`/`.crd`/`.chopro`, `.sng`, or XML/plain `.pro`)
/// into normalized plain lyrics text suitable for Beacon's Worship card sorter.
pub fn import_song_file(path: &Path) -> Result<(String, String), String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read song file ({}): {e}", path.display()))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let fallback_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Song")
        .to_string();

    let (title, lyrics) = match ext.as_str() {
        "cho" | "crd" | "chopro" => parse_chordpro(&raw, fallback_title),
        "sng" => parse_songbeamer_sng(&raw, fallback_title),
        "pro" | "pro6" | "pro5" => parse_propresenter_xml(&raw, fallback_title),
        _ => (fallback_title, raw.trim().to_string()),
    };

    if lyrics.trim().is_empty() {
        return Err("No lyric text found in the selected song file.".into());
    }
    Ok((title, lyrics))
}

fn parse_chordpro(raw: &str, fallback_title: String) -> (String, String) {
    let mut title = fallback_title;
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(inner) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            let lower = inner.to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("title:").or_else(|| lower.strip_prefix("t:")) {
                let val = inner[inner.len() - rest.len()..].trim();
                if !val.is_empty() {
                    title = val.to_string();
                }
            } else if lower.starts_with("start_of_chorus") || lower == "soc" {
                out.push("Chorus".to_string());
            } else if lower.starts_with("start_of_verse") || lower == "sov" {
                out.push("Verse".to_string());
            } else if lower.starts_with("start_of_bridge") || lower == "sob" {
                out.push("Bridge".to_string());
            } else if lower.starts_with("end_of_") || lower == "eoc" || lower == "eov" || lower == "eob"
            {
                out.push(String::new());
            }
            continue;
        }
        out.push(trimmed.to_string());
    }
    (title, out.join("\n").trim().to_string())
}

fn parse_songbeamer_sng(raw: &str, fallback_title: String) -> (String, String) {
    let mut title = fallback_title;
    let mut out = Vec::new();
    let mut in_body = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if !in_body {
            if let Some(t) = trimmed.strip_prefix("#Title=") {
                if !t.trim().is_empty() {
                    title = t.trim().to_string();
                }
            } else if trimmed == "---" {
                in_body = true;
            }
            continue;
        }
        if trimmed == "---" {
            out.push(String::new());
        } else {
            out.push(trimmed.to_string());
        }
    }
    (title, out.join("\n").trim().to_string())
}

fn parse_propresenter_xml(raw: &str, fallback_title: String) -> (String, String) {
    // Lightweight plain-text extractor for legacy XML `.pro` files.
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.contains("PlainText=") {
            if let Some(idx) = line.find("PlainText=\"") {
                let rest = &line[idx + 11..];
                if let Some(end) = rest.find('"') {
                    let txt = &rest[..end];
                    if !txt.trim().is_empty() {
                        out.push(txt.replace("&#x0D;", "\n").replace("&amp;", "&"));
                    }
                }
            }
        }
    }
    if out.is_empty() {
        (fallback_title, raw.trim().to_string())
    } else {
        (fallback_title, out.join("\n\n"))
    }
}
