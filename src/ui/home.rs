use eframe::egui::{self, CornerRadius, Vec2};
use iconcore_hugeicons as hi;

use crate::audio::is_model_installed;
use crate::config::WorshipViewMode;
use crate::icons;

use super::theme::{self, BeaconPalette};
use super::{ActiveScreen, BeaconApp, QueueDrawerTab, WorshipInputTab};

impl BeaconApp {
    /// Responsive two-card Beacon studio launchpad anchored in Broadcast Orange.
    pub(super) fn render_home(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        let outer_h = ui.available_height().max(1.0);

        egui::ScrollArea::vertical()
            .id_salt("home_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let top_pad = ((outer_h - 500.0) * 0.28).clamp(16.0, 68.0);
                ui.add_space(top_pad);

                theme::centered_column(ui, 980.0, 20.0, |ui| {
                    // Hero header
                    ui.vertical_centered(|ui| {
                        let eyebrow = "LIVE NDI PROJECTION STUDIO";
                        let font = egui::FontId::proportional(11.0);
                        let galley = ui.painter().layout_no_wrap(eyebrow.to_string(), font, p.accent);
                        let pill_w = galley.size().x + 32.0;
                        let pill_h = galley.size().y + 8.0;
                        let (pill_rect, _) =
                            ui.allocate_exact_size(Vec2::new(pill_w, pill_h), egui::Sense::hover());
                        ui.painter().rect(
                            pill_rect,
                            CornerRadius::same(20),
                            p.accent_soft,
                            egui::Stroke::new(1.0, p.accent_border),
                            egui::StrokeKind::Inside,
                        );
                        let dot_c = egui::pos2(pill_rect.left() + 12.0, pill_rect.center().y);
                        ui.painter().circle_filled(dot_c, 3.0, p.accent);
                        ui.painter().galley(
                            egui::pos2(
                                pill_rect.left() + 21.0,
                                pill_rect.center().y - galley.size().y * 0.5,
                            ),
                            galley,
                            p.accent,
                        );
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Beacon")
                                .size(32.0)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Choose a live workflow — NDI output and local Whisper stay warm when you switch.",
                            )
                            .size(13.5)
                            .color(p.text_secondary),
                        );
                    });

                    ui.add_space(26.0);

                    // Two equal-height interactive workflow cards (stacked below 680px)
                    let min_card_h = if ui.available_width() >= 680.0 {
                        260.0
                    } else {
                        0.0
                    };
                    theme::responsive_two_col_mut(
                        ui,
                        self,
                        680.0,
                        18.0,
                        |app, ui| app.render_home_worship_card(ui, p, min_card_h),
                        |app, ui| app.render_home_scripture_card(ui, p, min_card_h),
                    );

                    ui.add_space(18.0);

                    // Studio status & quick-actions footer bar
                    theme::surface_card(ui, p, 14, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                            let model_ok = is_model_installed(self.config.whisper_model);
                            let model_txt = if model_ok {
                                format!("Whisper {} ready", self.config.whisper_model.short_name())
                            } else {
                                "Whisper model not downloaded".to_string()
                            };
                            let bible_txt = format!("{} offline Bibles", self.bible_library.len());
                            theme::status_pill(
                                ui,
                                if model_ok { p.success } else { p.warning },
                                &model_txt,
                                if model_ok {
                                    p.success_soft
                                } else {
                                    p.warning_soft
                                },
                                p.text_primary,
                            );
                            theme::status_pill(
                                ui,
                                p.accent,
                                &bible_txt,
                                p.accent_soft,
                                p.text_primary,
                            );

                            if !self.queue.is_empty() {
                                let q_label = format!("Queue ({})", self.queue.len());
                                if theme::secondary_button(
                                    ui,
                                    p,
                                    Some(&hi::LIST_CHECKS),
                                    &q_label,
                                )
                                .clicked()
                                {
                                    self.show_queue_drawer = true;
                                    self.queue_drawer_tab = QueueDrawerTab::Queue;
                                }
                            }
                            if !self.session_library.is_empty() {
                                let s_label = format!(
                                    "Session ({})",
                                    self.session_library.total_count()
                                );
                                if theme::secondary_button(ui, p, Some(&hi::CLOCK_01), &s_label)
                                    .clicked()
                                {
                                    self.show_queue_drawer = true;
                                    self.queue_drawer_tab = QueueDrawerTab::Session;
                                }
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if theme::secondary_button(
                                        ui,
                                        p,
                                        Some(&hi::SETTINGS_02),
                                        "Setup Wizard",
                                    )
                                    .clicked()
                                    {
                                        self.open_welcome_wizard();
                                    }
                                    if theme::secondary_button(
                                        ui,
                                        p,
                                        Some(&hi::BOOK_OPEN_01),
                                        "Manage Bibles",
                                    )
                                    .clicked()
                                    {
                                        self.show_bible_modal = true;
                                    }
                                },
                            );
                        });
                    });

                    ui.add_space(16.0);

                    // Shortcut legend footer
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "⌘1 Worship  ·  ⌘2 Scripture  ·  Space Next  ·  Esc Blank",
                            )
                            .size(11.5)
                            .color(p.text_muted),
                        );
                    });
                });

                ui.add_space(24.0);
            });
    }

    fn render_home_worship_card(&mut self, ui: &mut egui::Ui, p: &BeaconPalette, min_h: f32) {
        theme::surface_card(ui, p, 22, |ui| {
            if min_h > 0.0 {
                ui.set_min_height(min_h - 44.0);
            }

            // Icon tile + layout badge
            ui.horizontal(|ui| {
                let (icon_box, _) =
                    ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(icon_box, CornerRadius::same(11), p.accent_soft);
                icons::paint_icon(
                    ui.painter(),
                    icon_box.shrink(10.0),
                    &hi::MUSIC_NOTE_03,
                    p.accent,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::status_pill(
                        ui,
                        p.amber,
                        self.config.worship_render.layout.label(),
                        p.amber_soft,
                        p.text_primary,
                    );
                });
            });

            ui.add_space(14.0);
            ui.label(
                egui::RichText::new("Worship Lyrics")
                    .size(21.0)
                    .strong()
                    .color(p.text_primary),
            );
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Grid, Table & Edit views with lower-third or full-view projection and live song following.",
                    )
                    .size(13.0)
                    .color(p.text_secondary),
                )
                .wrap(),
            );

            ui.add_space(12.0);
            let card_summary = if self.worship_cards.is_empty() {
                "No song loaded yet".to_string()
            } else {
                format!(
                    "{}  ·  {} slides",
                    self.worship_title,
                    self.worship_cards.len()
                )
            };
            theme::recessed_box(ui, p, 10, |ui| {
                ui.label(
                    egui::RichText::new(card_summary)
                        .size(12.0)
                        .color(p.text_secondary),
                );
            });

            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                if theme::primary_button(ui, p, Some(&hi::PLAY_CIRCLE), "Open Worship", 150.0)
                    .clicked()
                {
                    self.active_screen = ActiveScreen::Worship;
                }
                theme::shortcut_cap(ui, p, "⌘1");
            });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.link("Paste Lyrics").clicked() {
                    self.active_screen = ActiveScreen::Worship;
                    self.config.worship_view_mode = WorshipViewMode::Edit;
                    self.worship_input_tab = WorshipInputTab::Paste;
                }
                ui.label(egui::RichText::new("·").color(p.text_muted));
                if ui.link("Search Song").clicked() {
                    self.active_screen = ActiveScreen::Worship;
                    self.config.worship_view_mode = WorshipViewMode::Edit;
                    self.worship_input_tab = WorshipInputTab::Search;
                }
                ui.label(egui::RichText::new("·").color(p.text_muted));
                if ui.link("Import File").clicked() {
                    self.active_screen = ActiveScreen::Worship;
                    self.prompt_import_song_file();
                }
            });
        });
    }

    fn render_home_scripture_card(&mut self, ui: &mut egui::Ui, p: &BeaconPalette, min_h: f32) {
        theme::surface_card(ui, p, 22, |ui| {
            if min_h > 0.0 {
                ui.set_min_height(min_h - 44.0);
            }

            // Icon tile + translation & layout badges
            ui.horizontal(|ui| {
                let (icon_box, _) =
                    ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(icon_box, CornerRadius::same(11), p.accent_soft);
                icons::paint_icon(
                    ui.painter(),
                    icon_box.shrink(10.0),
                    &hi::BOOK_OPEN_01,
                    p.accent,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::status_pill(
                        ui,
                        p.accent,
                        &self.bible_library.output_translation_id,
                        p.accent_soft,
                        p.text_primary,
                    );
                    theme::status_pill(
                        ui,
                        p.success,
                        self.config.scripture_render.layout.label(),
                        p.success_soft,
                        p.text_primary,
                    );
                });
            });

            ui.add_space(14.0);
            ui.label(
                egui::RichText::new("Scripture Release")
                    .size(21.0)
                    .strong()
                    .color(p.text_primary),
            );
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "Listen live offline, detect spoken citations & quoted verses across translations, and auto-release to NDI.",
                    )
                    .size(13.0)
                    .color(p.text_secondary),
                )
                .wrap(),
            );

            ui.add_space(12.0);
            let bible_summary = format!(
                "{} translations ready  ·  Auto-release {}",
                self.bible_library.len(),
                if self.config.auto_release_scripture {
                    "ON"
                } else {
                    "OFF"
                }
            );
            theme::recessed_box(ui, p, 10, |ui| {
                ui.label(
                    egui::RichText::new(bible_summary)
                        .size(12.0)
                        .color(p.text_secondary),
                );
            });

            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                if theme::primary_button(ui, p, Some(&hi::MIC_01), "Open & Listen", 148.0).clicked()
                {
                    self.active_screen = ActiveScreen::Scripture;
                    self.sync_listener_intent();
                    self.start_listener(ui.ctx());
                }
                if theme::secondary_button(ui, p, None, "Open").clicked() {
                    self.active_screen = ActiveScreen::Scripture;
                }
                theme::shortcut_cap(ui, p, "⌘2");
            });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.link("Import Bible").clicked() {
                    self.show_bible_modal = true;
                }
                ui.label(egui::RichText::new("·").color(p.text_muted));
                if ui.link("Manual Lookup").clicked() {
                    self.active_screen = ActiveScreen::Scripture;
                    self.focus_scripture_search = true;
                }
            });
        });
    }
}
