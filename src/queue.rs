use std::hash::{Hash, Hasher};

use chrono::Local;

use crate::bible::VerseRange;
use crate::renderer::DisplayLayout;
use crate::style::StyledBuffer;

#[derive(Debug, Clone)]
pub enum QueueItem {
    Lyrics {
        id: u64,
        title: String,
        raw_text: String,
        styled_buffer: StyledBuffer,
        layout_override: Option<DisplayLayout>,
    },
    Scripture {
        id: u64,
        range: VerseRange,
        translation_id: String,
        preview: String,
    },
}

impl QueueItem {
    pub fn id(&self) -> u64 {
        match self {
            Self::Lyrics { id, .. } | Self::Scripture { id, .. } => *id,
        }
    }

    pub fn display_title(&self) -> String {
        match self {
            Self::Lyrics { title, .. } => title.clone(),
            Self::Scripture {
                range,
                translation_id,
                ..
            } => range.format_with_translation(translation_id),
        }
    }

    pub fn is_scripture(&self) -> bool {
        matches!(self, Self::Scripture { .. })
    }
}

/// Ordered live run-of-show queue containing songs and scripture passages.
#[derive(Debug, Default)]
pub struct ServiceQueue {
    items: Vec<QueueItem>,
    next_id: u64,
}

impl ServiceQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &[QueueItem] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn add_lyrics(
        &mut self,
        title: String,
        raw_text: String,
        styled_buffer: StyledBuffer,
        layout_override: Option<DisplayLayout>,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(QueueItem::Lyrics {
            id,
            title: clean_song_title(&title, &raw_text),
            raw_text,
            styled_buffer,
            layout_override,
        });
        id
    }

    pub fn add_scripture(
        &mut self,
        range: VerseRange,
        translation_id: String,
        preview: String,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(QueueItem::Scripture {
            id,
            range,
            translation_id,
            preview,
        });
        id
    }

    pub fn remove(&mut self, idx: usize) -> Option<QueueItem> {
        if idx < self.items.len() {
            Some(self.items.remove(idx))
        } else {
            None
        }
    }

    pub fn move_up(&mut self, idx: usize) {
        if idx > 0 && idx < self.items.len() {
            self.items.swap(idx, idx - 1);
        }
    }

    pub fn move_down(&mut self, idx: usize) {
        if idx + 1 < self.items.len() {
            self.items.swap(idx, idx + 1);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[derive(Debug, Clone)]
pub struct UsedLyricsEntry {
    pub title: String,
    pub raw_text: String,
    pub styled_buffer: StyledBuffer,
    pub content_hash: u64,
    pub used_at: String,
}

#[derive(Debug, Clone)]
pub struct UsedScriptureEntry {
    pub range: VerseRange,
    pub translation_id: String,
    pub preview: String,
    pub used_at: String,
}

/// Strictly ephemeral, **in-memory-only** library of lyrics and scriptures pushed live during the
/// active Beacon session. Intentionally does NOT derive `Serialize`/`Deserialize` and is never
/// written to disk; closing Beacon discards it completely.
#[derive(Debug, Default)]
pub struct SessionLibrary {
    pub used_lyrics: Vec<UsedLyricsEntry>,
    pub used_scriptures: Vec<UsedScriptureEntry>,
}

impl SessionLibrary {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn total_count(&self) -> usize {
        self.used_lyrics.len() + self.used_scriptures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.total_count() == 0
    }

    pub fn record_lyrics(&mut self, title: &str, raw_text: &str, styled_buffer: &StyledBuffer) {
        if raw_text.trim().is_empty() {
            return;
        }
        let clean_title = clean_song_title(title, raw_text);
        let norm_title = clean_title.to_ascii_lowercase();
        let hash = simple_hash(raw_text.trim());
        let stamp = Local::now().format("%H:%M").to_string();

        self.used_lyrics
            .retain(|e| !(e.content_hash == hash || e.title.to_ascii_lowercase() == norm_title));
        self.used_lyrics.insert(
            0,
            UsedLyricsEntry {
                title: clean_title,
                raw_text: raw_text.to_string(),
                styled_buffer: styled_buffer.clone(),
                content_hash: hash,
                used_at: stamp,
            },
        );
    }

    pub fn record_scripture(&mut self, range: VerseRange, translation_id: &str, preview: &str) {
        let tid = translation_id.trim().to_string();
        let stamp = Local::now().format("%H:%M").to_string();
        self.used_scriptures
            .retain(|e| !(e.range == range && e.translation_id.eq_ignore_ascii_case(&tid)));
        self.used_scriptures.insert(
            0,
            UsedScriptureEntry {
                range,
                translation_id: tid,
                preview: preview.to_string(),
                used_at: stamp,
            },
        );
    }
}

pub fn clean_song_title(title: &str, raw_text: &str) -> String {
    let t = title.trim();
    if !t.is_empty() {
        return t.to_string();
    }
    for line in raw_text.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let lower = l.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "verse" | "verse 1" | "verse 2" | "chorus" | "pre-chorus" | "bridge" | "intro" | "outro"
        ) {
            continue;
        }
        let capped: String = l.chars().take(42).collect();
        return capped;
    }
    "Untitled Song".into()
}

fn simple_hash(s: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bible::{BookId, VerseRef};

    #[test]
    fn service_queue_add_reorder_remove() {
        let mut q = ServiceQueue::new();
        q.add_lyrics("Song A".into(), "Line 1".into(), StyledBuffer::new("Line 1"), None);
        q.add_scripture(
            VerseRange::single(VerseRef::new(BookId(42), 3, 16)),
            "KJV".into(),
            "For God so loved".into(),
        );
        assert_eq!(q.len(), 2);
        q.move_up(1);
        assert!(q.items()[0].is_scripture());
        q.move_down(0);
        assert!(q.items()[1].is_scripture());
        q.remove(0);
        assert_eq!(q.len(), 1);
        q.clear();
        assert!(q.is_empty());
    }

    #[test]
    fn session_library_deduplicates_in_memory_only() {
        let mut lib = SessionLibrary::new();
        assert!(lib.is_empty());

        let r = VerseRange::single(VerseRef::new(BookId(18), 23, 1));
        lib.record_scripture(r, "KJV", "The Lord is my shepherd");
        lib.record_scripture(r, "KJV", "The Lord is my shepherd");
        assert_eq!(lib.used_scriptures.len(), 1);

        let sb = StyledBuffer::new("Amazing grace");
        lib.record_lyrics("Amazing Grace", "Amazing grace", &sb);
        lib.record_lyrics("Amazing Grace", "Amazing grace", &sb);
        assert_eq!(lib.used_lyrics.len(), 1);
        assert_eq!(lib.total_count(), 2);
    }
}
