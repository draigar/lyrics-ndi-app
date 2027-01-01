use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use fontdb::{Database, Family, Query, Style, Weight};

/// Raw font file bytes and face index inside a `.ttf`/`.otf`/`.ttc` collection.
#[derive(Debug, Clone)]
pub struct FontFaceData {
    pub bytes: Arc<Vec<u8>>,
    pub index: u32,
}

/// Resolved native variants (Regular, Bold, Italic, BoldItalic) for a font family.
#[derive(Debug, Clone)]
pub struct FontFamilySet {
    pub family: String,
    pub regular: FontFaceData,
    pub bold: Option<FontFaceData>,
    pub italic: Option<FontFaceData>,
    pub bold_italic: Option<FontFaceData>,
}

/// Discovers and resolves installed system fonts (cross-platform via `fontdb`).
pub struct FontCatalog {
    db: Database,
    families: Vec<String>,
}

static GLOBAL_CATALOG: OnceLock<Arc<FontCatalog>> = OnceLock::new();

impl FontCatalog {
    /// Shared process-wide catalog scanned once on first access.
    pub fn global() -> &'static Arc<FontCatalog> {
        GLOBAL_CATALOG.get_or_init(|| Arc::new(Self::scan_system()))
    }

    /// Scan system font directories and index available user-facing families.
    pub fn scan_system() -> Self {
        let mut db = Database::new();
        db.load_system_fonts();

        // Also register bundled assets/font.ttf if present.
        for candidate in [
            std::path::PathBuf::from("assets/font.ttf"),
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("font.ttf")))
                .unwrap_or_default(),
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("assets/font.ttf")))
                .unwrap_or_default(),
        ] {
            if candidate.is_file() {
                let _ = db.load_font_file(&candidate);
            }
        }

        // Collect unique display family names (case-insensitive dedup, sorted alphabetically).
        let mut map: BTreeMap<String, String> = BTreeMap::new();
        for face in db.faces() {
            let Some((name, _lang)) = face.families.first() else {
                continue;
            };
            let trimmed = name.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('.')
                || trimmed.eq_ignore_ascii_case("LastResort")
                || trimmed.contains("Color Emoji")
            {
                continue;
            }
            map.entry(trimmed.to_lowercase())
                .or_insert_with(|| trimmed.to_string());
        }

        let families: Vec<String> = map.into_values().collect();
        Self { db, families }
    }

    /// Sorted list of available font family names on this system.
    pub fn families(&self) -> &[String] {
        &self.families
    }

    /// Sensible default family matching common cross-platform sans-serif fonts.
    pub fn default_family(&self) -> String {
        for preferred in [
            "Arial",
            "Helvetica",
            "Segoe UI",
            "Verdana",
            "DejaVu Sans",
            "Liberation Sans",
        ] {
            if let Some(found) = self
                .families
                .iter()
                .find(|f| f.eq_ignore_ascii_case(preferred))
            {
                return found.clone();
            }
        }
        self.families.first().cloned().unwrap_or_default()
    }

    /// Resolve the regular, bold, italic, and bold-italic face bytes for `family`.
    pub fn resolve_family(&self, family: &str) -> Option<FontFamilySet> {
        if family.trim().is_empty() {
            return None;
        }
        let families = [Family::Name(family)];

        let reg_id = self.db.query(&Query {
            families: &families,
            weight: Weight::NORMAL,
            style: Style::Normal,
            ..Query::default()
        })?;

        let regular = self.load_face(reg_id)?;

        let bold_id = self.db.query(&Query {
            families: &families,
            weight: Weight::BOLD,
            style: Style::Normal,
            ..Query::default()
        });
        let bold = bold_id.and_then(|id| {
            let info = self.db.face(id)?;
            if id != reg_id && info.weight.0 >= 600 && info.style == Style::Normal {
                self.load_face(id)
            } else {
                None
            }
        });

        let italic_id = self.db.query(&Query {
            families: &families,
            weight: Weight::NORMAL,
            style: Style::Italic,
            ..Query::default()
        });
        let italic = italic_id.and_then(|id| {
            let info = self.db.face(id)?;
            if id != reg_id && matches!(info.style, Style::Italic | Style::Oblique) {
                self.load_face(id)
            } else {
                None
            }
        });

        let bi_id = self.db.query(&Query {
            families: &families,
            weight: Weight::BOLD,
            style: Style::Italic,
            ..Query::default()
        });
        let bold_italic = bi_id.and_then(|id| {
            let info = self.db.face(id)?;
            if id != reg_id
                && Some(id) != bold_id
                && Some(id) != italic_id
                && info.weight.0 >= 600
                && matches!(info.style, Style::Italic | Style::Oblique)
            {
                self.load_face(id)
            } else {
                None
            }
        });

        Some(FontFamilySet {
            family: family.to_string(),
            regular,
            bold,
            italic,
            bold_italic,
        })
    }

    fn load_face(&self, id: fontdb::ID) -> Option<FontFaceData> {
        self.db.with_face_data(id, |data, index| FontFaceData {
            bytes: Arc::new(data.to_vec()),
            index,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_catalog_discovers_families_and_resolves_default() {
        let catalog = FontCatalog::global();
        assert!(!catalog.families().is_empty(), "expected system fonts");
        let default = catalog.default_family();
        assert!(!default.is_empty());
        let resolved = catalog.resolve_family(&default);
        assert!(resolved.is_some(), "default font {default} must resolve");
    }
}
