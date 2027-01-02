use std::path::PathBuf;

use eframe::egui::{self, CursorIcon};
use iconcore_hugeicons as hi;

use crate::bible::bibles_dir;

use super::BeaconApp;
use super::theme::{self, BeaconPalette};

impl BeaconApp {
    pub(super) fn render_bible_modal(
        &mut self,
        ctx: &egui::Context,
        p: &BeaconPalette,
        viewport_w: f32,
    ) {
        if !self.show_bible_modal {
            return;
        }
        let mut open = self.show_bible_modal;
        let mut delete_id: Option<String> = None;
        let mut set_default_id: Option<String> = None;
        let modal_w = (viewport_w - 48.0).clamp(360.0, 580.0);

        egui::Window::new("Local Bible Library & Importer")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(modal_w)
            .max_width(modal_w)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width((modal_w - 28.0).max(280.0));
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Public-domain translations (KJV, BSB, ASV, BBE) ship built-in offline. Import your own licensed local files (TPT, NKJV, NIV, ESV, NLT, etc.) for instant cross-translation matching.",
                        )
                        .size(12.5)
                        .color(p.text_secondary),
                    )
                    .wrap(),
                );
                ui.add_space(10.0);

                // Installed translations list in recessed well
                theme::recessed_box(ui, p, 10, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("bible_modal_list_scroll")
                        .max_height(210.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let translations = self.bible_library.translations();
                            let count = translations.len();
                            for (i, tr) in translations.iter().enumerate() {
                                let is_active = self
                                    .bible_library
                                    .output_translation_id
                                    .eq_ignore_ascii_case(&tr.id);
                                ui.horizontal_wrapped(|ui| {
                                    theme::status_pill(
                                        ui,
                                        if tr.bundled { p.accent } else { p.success },
                                        &tr.id,
                                        if tr.bundled {
                                            p.accent_soft
                                        } else {
                                            p.success_soft
                                        },
                                        p.text_primary,
                                    );
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(&tr.name)
                                                .strong()
                                                .size(12.5)
                                                .color(p.text_primary),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} verses · {}",
                                                tr.verses.len(),
                                                if tr.bundled { "Bundled" } else { "Imported" }
                                            ))
                                            .size(11.0)
                                            .color(p.text_muted),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if !tr.bundled
                                                && ui
                                                    .small_button("Remove")
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .clicked()
                                            {
                                                delete_id = Some(tr.id.clone());
                                            }
                                            if is_active {
                                                theme::status_pill(
                                                    ui,
                                                    p.success,
                                                    "Output ✓",
                                                    p.success_soft,
                                                    p.text_primary,
                                                );
                                            } else if ui
                                                .small_button("Set Output")
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                set_default_id = Some(tr.id.clone());
                                            }
                                        },
                                    );
                                });
                                if i + 1 < count {
                                    ui.separator();
                                }
                            }
                        });
                });

                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new("Import Local Bible")
                        .strong()
                        .size(13.5)
                        .color(p.text_primary),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Supported: JSON, Zefania XML, OSIS XML, USFM/SFM (file or folder), OpenLP SQLite.",
                        )
                        .size(11.5)
                        .color(p.text_muted),
                    )
                    .wrap(),
                );
                ui.add_space(8.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label("ID:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.import_bible_id)
                            .desired_width(84.0)
                            .hint_text("e.g. TPT"),
                    );
                    ui.label("Display Name:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.import_bible_name)
                            .desired_width(210.0)
                            .hint_text("Optional full name"),
                    );
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if theme::primary_button(
                        ui,
                        p,
                        Some(&hi::UPLOAD_01),
                        "Choose Bible File…",
                        170.0,
                    )
                    .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter(
                                "Bible Files",
                                &[
                                    "json", "xml", "osis", "usfm", "sfm", "sqlite", "sqlite3",
                                    "db", "gz",
                                ],
                            )
                            .pick_file()
                    {
                        self.perform_bible_import(path);
                    }
                    if theme::secondary_button(
                        ui,
                        p,
                        Some(&hi::FOLDER_01),
                        "Import USFM Folder…",
                    )
                    .clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    {
                        self.perform_bible_import(dir);
                    }
                });

                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("Local storage: {}", bibles_dir().display()))
                        .size(11.0)
                        .color(p.text_muted),
                );
            });

        if let Some(id) = set_default_id {
            self.set_output_translation(&id);
        }
        if let Some(id) = delete_id {
            match self.bible_library.remove_user_translation(&id) {
                Ok(()) => {
                    self.scripture_engine.rebuild_index(&self.bible_library);
                    self.config.default_translation =
                        self.bible_library.output_translation_id.clone();
                    let _ = self.config.save();
                    self.toasts.info("Removed translation", Some(id));
                }
                Err(e) => {
                    self.toasts.error("Remove failed", Some(e));
                }
            }
        }
        if !open {
            self.show_bible_modal = false;
        }
    }

    pub(super) fn perform_bible_import(&mut self, path: PathBuf) {
        let custom_id = if self.import_bible_id.trim().is_empty() {
            None
        } else {
            Some(self.import_bible_id.trim().to_string())
        };
        let custom_name = if self.import_bible_name.trim().is_empty() {
            None
        } else {
            Some(self.import_bible_name.trim().to_string())
        };
        let tid = self
            .toasts
            .loading("Importing Bible…", Some(path.display().to_string()));
        match self.bible_library.import_and_save(
            &path,
            custom_id.as_deref(),
            custom_name.as_deref(),
        ) {
            Ok(id) => {
                self.scripture_engine.rebuild_index(&self.bible_library);
                self.bible_library.set_output_translation(&id);
                self.config.default_translation = id.clone();
                let _ = self.config.save();
                self.import_bible_id.clear();
                self.import_bible_name.clear();
                self.refresh_active_scripture_cards();
                self.toasts.update(
                    tid,
                    super::toast::ToastKind::Success,
                    format!("{id} imported & indexed"),
                    Some("Available offline for cross-translation matching.".into()),
                    Some(4000),
                    None,
                );
            }
            Err(err) => {
                self.toasts.update(
                    tid,
                    super::toast::ToastKind::Error,
                    "Bible import failed",
                    Some(err),
                    Some(5500),
                    None,
                );
            }
        }
    }
}
