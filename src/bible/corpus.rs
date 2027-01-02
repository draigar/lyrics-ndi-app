use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use super::canon::{BookId, VerseRange, VerseRef};
use crate::config::beacon_data_dir;

const BUNDLED_KJV: &[u8] = include_bytes!("../../assets/bibles/kjv.beaconbible.gz");
const BUNDLED_BSB: &[u8] = include_bytes!("../../assets/bibles/bsb.beaconbible.gz");
const BUNDLED_ASV: &[u8] = include_bytes!("../../assets/bibles/asv.beaconbible.gz");
const BUNDLED_BBE: &[u8] = include_bytes!("../../assets/bibles/bbe.beaconbible.gz");

/// Complete loaded Bible translation indexed by canonical `VerseRef`.
#[derive(Debug, Clone)]
pub struct BibleTranslation {
    pub id: String,
    pub name: String,
    pub copyright: String,
    pub bundled: bool,
    pub verses: BTreeMap<VerseRef, String>,
}

impl BibleTranslation {
    pub fn get(&self, vref: VerseRef) -> Option<&str> {
        self.verses.get(&vref).map(String::as_str)
    }

    pub fn get_range_text(&self, range: VerseRange) -> Option<String> {
        let mut parts = Vec::new();
        for v in range.start_verse..=range.end_verse {
            let vref = VerseRef::new(range.book, range.chapter, v);
            if let Some(t) = self.verses.get(&vref) {
                if range.start_verse == range.end_verse {
                    parts.push(t.clone());
                } else {
                    parts.push(format!("{v} {t}"));
                }
            }
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" "))
        }
    }

    pub fn chapter_verses(&self, book: BookId, chapter: u16) -> Vec<(VerseRef, &str)> {
        let start = VerseRef::new(book, chapter, 1);
        let end = VerseRef::new(book, chapter, u16::MAX);
        self.verses
            .range(start..=end)
            .map(|(&k, v)| (k, v.as_str()))
            .collect()
    }

    pub fn next_verse(&self, current: VerseRef) -> Option<VerseRef> {
        let next = self
            .verses
            .range((std::ops::Bound::Excluded(current), std::ops::Bound::Unbounded))
            .next()
            .map(|(&k, _)| k);
        next
    }

    pub fn prev_verse(&self, current: VerseRef) -> Option<VerseRef> {
        self.verses
            .range(..current)
            .next_back()
            .map(|(&k, _)| k)
    }

    pub fn has_chapter(&self, book: BookId, chapter: u16) -> bool {
        let start = VerseRef::new(book, chapter, 1);
        let end = VerseRef::new(book, chapter, u16::MAX);
        self.verses.range(start..=end).next().is_some()
    }

    pub fn max_verse_in_chapter(&self, book: BookId, chapter: u16) -> Option<u16> {
        let start = VerseRef::new(book, chapter, 1);
        let end = VerseRef::new(book, chapter, u16::MAX);
        self.verses.range(start..=end).next_back().map(|(k, _)| k.verse)
    }

    /// Encode this translation as gzipped `.beaconbible.gz` bytes.
    pub fn to_beaconbible_gz(&self) -> Result<Vec<u8>, String> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        writeln!(encoder, "#id={}", sanitize_header(&self.id))
            .and_then(|_| writeln!(encoder, "#name={}", sanitize_header(&self.name)))
            .and_then(|_| writeln!(encoder, "#copyright={}", sanitize_header(&self.copyright)))
            .map_err(|e| format!("Failed to write Bible header: {e}"))?;

        for (vref, text) in &self.verses {
            let clean = text.replace(['\t', '\r', '\n'], " ");
            writeln!(
                encoder,
                "{}\t{}\t{}\t{}",
                vref.book.0, vref.chapter, vref.verse, clean
            )
            .map_err(|e| format!("Failed to write verse {vref}: {e}"))?;
        }
        encoder
            .finish()
            .map_err(|e| format!("Failed to finish gzip compression: {e}"))
    }

    /// Decode a `.beaconbible.gz` byte stream.
    pub fn from_beaconbible_gz(bytes: &[u8], bundled: bool) -> Result<Self, String> {
        let decoder = GzDecoder::new(bytes);
        Self::from_tsv_reader(BufReader::new(decoder), bundled)
    }

    /// Load a `.beaconbible.gz` file from disk.
    pub fn load_file(path: &Path, bundled: bool) -> Result<Self, String> {
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|mut f| f.read_to_end(&mut bytes))
            .map_err(|e| format!("Failed to read Bible file ({}): {e}", path.display()))?;
        Self::from_beaconbible_gz(&bytes, bundled)
    }

    fn from_tsv_reader<R: BufRead>(reader: R, bundled: bool) -> Result<Self, String> {
        let mut id = String::new();
        let mut name = String::new();
        let mut copyright = String::new();
        let mut verses = BTreeMap::new();

        for line_res in reader.lines() {
            let line = line_res.map_err(|e| format!("Corrupt Bible data stream: {e}"))?;
            if let Some(rest) = line.strip_prefix("#id=") {
                id = rest.trim().to_string();
                continue;
            }
            if let Some(rest) = line.strip_prefix("#name=") {
                name = rest.trim().to_string();
                continue;
            }
            if let Some(rest) = line.strip_prefix("#copyright=") {
                copyright = rest.trim().to_string();
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.splitn(4, '\t');
            let (Some(bs), Some(cs), Some(vs), Some(txt)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let (Ok(bid), Ok(ch), Ok(vn)) =
                (bs.parse::<u8>(), cs.parse::<u16>(), vs.parse::<u16>())
            else {
                continue;
            };
            let Some(book) = BookId::new(bid) else {
                continue;
            };
            let trimmed = txt.trim();
            if !trimmed.is_empty() {
                verses.insert(VerseRef::new(book, ch, vn), trimmed.to_string());
            }
        }

        if id.is_empty() || verses.is_empty() {
            return Err("Bible archive is missing metadata or verses.".into());
        }
        if name.is_empty() {
            name = id.clone();
        }
        Ok(Self {
            id,
            name,
            copyright,
            bundled,
            verses,
        })
    }
}

fn sanitize_header(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_string()
}

pub fn bibles_dir() -> PathBuf {
    beacon_data_dir().join("bibles")
}

pub fn translation_filename(id: &str) -> String {
    let safe: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("{safe}.beaconbible.gz")
}

/// Decompress and return all bundled public-domain translations (`KJV`, `BSB`, `ASV`, `BBE`).
pub fn load_bundled_translations() -> Vec<BibleTranslation> {
    let mut out = Vec::with_capacity(4);
    for (label, data) in [
        ("KJV", BUNDLED_KJV),
        ("BSB", BUNDLED_BSB),
        ("ASV", BUNDLED_ASV),
        ("BBE", BUNDLED_BBE),
    ] {
        match BibleTranslation::from_beaconbible_gz(data, true) {
            Ok(t) => out.push(t),
            Err(e) => eprintln!("[bible] failed to load bundled {label}: {e}"),
        }
    }
    out
}

/// Load all user-imported `.beaconbible.gz` translations from `<beacon_data_dir>/bibles/`.
pub fn load_user_translations() -> Vec<BibleTranslation> {
    let dir = bibles_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.ends_with(".beaconbible.gz") {
            continue;
        }
        match BibleTranslation::load_file(&path, false) {
            Ok(t) => out.push(t),
            Err(e) => eprintln!("[bible] skipping invalid user bible {}: {e}", path.display()),
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Persist a user-imported translation locally as `.beaconbible.gz`.
pub fn save_user_translation(translation: &BibleTranslation) -> Result<PathBuf, String> {
    let dir = bibles_dir();
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create Bibles folder ({}): {e}", dir.display()))?;
    let path = dir.join(translation_filename(&translation.id));
    let bytes = translation.to_beaconbible_gz()?;
    let tmp = path.with_extension("gz.tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("Failed to write Bible archive: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed to finalize Bible archive: {e}")
    })?;
    Ok(path)
}

pub fn delete_user_translation(id: &str) -> Result<(), String> {
    let path = bibles_dir().join(translation_filename(id));
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|e| format!("Failed to remove Bible file ({}): {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_public_domain_bibles_load_with_complete_canon() {
        let bundled = load_bundled_translations();
        assert_eq!(bundled.len(), 4);
        let ids: Vec<&str> = bundled.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["KJV", "BSB", "ASV", "BBE"]);

        for t in &bundled {
            assert!(t.bundled);
            assert!(
                t.verses.len() > 30_000,
                "{} had only {} verses",
                t.id,
                t.verses.len()
            );
            assert!(t.get(VerseRef::new(BookId(0), 1, 1)).is_some());
            assert!(t.get(VerseRef::new(BookId(18), 23, 1)).is_some());
            assert!(t.get(VerseRef::new(BookId(42), 3, 16)).is_some());
            assert!(t.get(VerseRef::new(BookId(16), 8, 9)).is_some());
            assert!(t.get(VerseRef::new(BookId(65), 22, 21)).is_some());
        }
    }

    #[test]
    fn gz_round_trip_preserves_verses() {
        let mut verses = BTreeMap::new();
        verses.insert(
            VerseRef::new(BookId(42), 3, 16),
            "For God so loved the world.".to_string(),
        );
        let orig = BibleTranslation {
            id: "TPT".into(),
            name: "The Passion Translation".into(),
            copyright: "User Local Import".into(),
            bundled: false,
            verses,
        };
        let gz = orig.to_beaconbible_gz().unwrap();
        let decoded = BibleTranslation::from_beaconbible_gz(&gz, false).unwrap();
        assert_eq!(decoded.id, "TPT");
        assert_eq!(decoded.name, "The Passion Translation");
        assert_eq!(
            decoded.get(VerseRef::new(BookId(42), 3, 16)),
            Some("For God so loved the world.")
        );
    }
}
