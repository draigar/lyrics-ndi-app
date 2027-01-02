pub mod canon;
pub mod corpus;
pub mod importer;

use std::path::Path;

pub use canon::{
    BOOK_NAMES, BOOK_SHORT, BookId, NUM_BOOKS, VerseRange, VerseRef, is_single_chapter_book,
    resolve_book_name,
};
pub use corpus::{
    BibleTranslation, bibles_dir, delete_user_translation, load_bundled_translations,
    load_user_translations, save_user_translation,
};
pub use importer::import_bible_from_path;

/// Registry of all installed Bible translations (bundled public-domain + local user imports).
#[derive(Debug, Clone)]
pub struct BibleLibrary {
    translations: Vec<BibleTranslation>,
    pub output_translation_id: String,
}

impl BibleLibrary {
    pub fn load(preferred_output_id: &str) -> Self {
        let mut translations = load_bundled_translations();
        for user_t in load_user_translations() {
            if let Some(pos) = translations.iter().position(|t| t.id.eq_ignore_ascii_case(&user_t.id))
            {
                if !translations[pos].bundled {
                    translations[pos] = user_t;
                }
            } else {
                translations.push(user_t);
            }
        }
        let output_translation_id = if translations
            .iter()
            .any(|t| t.id.eq_ignore_ascii_case(preferred_output_id))
        {
            translations
                .iter()
                .find(|t| t.id.eq_ignore_ascii_case(preferred_output_id))
                .map(|t| t.id.clone())
                .unwrap_or_else(|| "KJV".into())
        } else {
            translations
                .first()
                .map(|t| t.id.clone())
                .unwrap_or_else(|| "KJV".into())
        };
        Self {
            translations,
            output_translation_id,
        }
    }

    pub fn translations(&self) -> &[BibleTranslation] {
        &self.translations
    }

    pub fn len(&self) -> usize {
        self.translations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.translations.is_empty()
    }

    pub fn active_translation(&self) -> Option<&BibleTranslation> {
        self.get_translation(&self.output_translation_id)
            .or_else(|| self.translations.first())
    }

    pub fn get_translation(&self, id: &str) -> Option<&BibleTranslation> {
        self.translations
            .iter()
            .find(|t| t.id.eq_ignore_ascii_case(id))
    }

    pub fn set_output_translation(&mut self, id: &str) -> bool {
        if let Some(t) = self.translations.iter().find(|t| t.id.eq_ignore_ascii_case(id)) {
            self.output_translation_id = t.id.clone();
            true
        } else {
            false
        }
    }

    pub fn get_range_text(&self, range: VerseRange, translation_id: Option<&str>) -> Option<String> {
        let tr = translation_id
            .and_then(|id| self.get_translation(id))
            .or_else(|| self.active_translation())?;
        tr.get_range_text(range)
    }

    pub fn get_verse_text(&self, vref: VerseRef, translation_id: Option<&str>) -> Option<&str> {
        let tr = translation_id
            .and_then(|id| self.get_translation(id))
            .or_else(|| self.active_translation())?;
        tr.get(vref)
    }

    pub fn is_valid_chapter(&self, book: BookId, chapter: u16) -> bool {
        self.translations
            .iter()
            .any(|t| t.has_chapter(book, chapter))
    }

    pub fn max_verse_in_chapter(&self, book: BookId, chapter: u16) -> Option<u16> {
        self.translations
            .iter()
            .filter_map(|t| t.max_verse_in_chapter(book, chapter))
            .max()
    }

    pub fn import_and_save(
        &mut self,
        path: &Path,
        custom_id: Option<&str>,
        custom_name: Option<&str>,
    ) -> Result<String, String> {
        let translation = import_bible_from_path(path, custom_id, custom_name)?;
        if self
            .translations
            .iter()
            .any(|t| t.bundled && t.id.eq_ignore_ascii_case(&translation.id))
        {
            return Err(format!(
                "ID '{}' conflicts with a bundled translation. Choose a different ID (e.g. {}2).",
                translation.id, translation.id
            ));
        }
        save_user_translation(&translation)?;
        let id = translation.id.clone();
        if let Some(pos) = self.translations.iter().position(|t| t.id.eq_ignore_ascii_case(&id)) {
            self.translations[pos] = translation;
        } else {
            self.translations.push(translation);
        }
        Ok(id)
    }

    pub fn remove_user_translation(&mut self, id: &str) -> Result<(), String> {
        let Some(pos) = self
            .translations
            .iter()
            .position(|t| !t.bundled && t.id.eq_ignore_ascii_case(id))
        else {
            return Err("Only user-imported translations can be removed.".into());
        };
        delete_user_translation(&self.translations[pos].id)?;
        self.translations.remove(pos);
        if self.output_translation_id.eq_ignore_ascii_case(id) {
            self.output_translation_id = self
                .translations
                .first()
                .map(|t| t.id.clone())
                .unwrap_or_else(|| "KJV".into());
        }
        Ok(())
    }
}
