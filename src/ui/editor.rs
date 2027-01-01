use eframe::egui;
use eframe::egui::text::{CCursor, CCursorRange};
use iconcore_hugeicons as hi;

use crate::exporter;
use crate::icons;
use crate::style::CharStyle;

use super::{InputTab, LyricsApp};

impl LyricsApp {
    pub(super) fn render_left_pane(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if icons::icon_selectable(
                ui,
                self.active_tab == InputTab::Paste,
                &hi::NOTE_01,
                "Paste Lyrics",
            )
            .clicked()
            {
                self.active_tab = InputTab::Paste;
            }
            if icons::icon_selectable(
                ui,
                self.active_tab == InputTab::Search,
                &hi::GLOBE_02,
                "Search Web",
            )
            .clicked()
            {
                self.active_tab = InputTab::Search;
                self.editor_selection = None;
            }
        });
        ui.separator();

        match self.active_tab {
            InputTab::Paste => self.render_paste_tab(ui),
            InputTab::Search => self.render_search_tab(ui),
        }
    }

    fn render_paste_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if icons::icon_button(ui, &hi::CLIPBOARD_PASTE, "Paste Clipboard", None).clicked() {
                if let Some(cb) = &mut self.clipboard {
                    match cb.get_text() {
                        Ok(text) => {
                            let default_st = self.styled_buffer.default_style();
                            self.raw_lyrics = text;
                            self.styled_buffer.reset(&self.raw_lyrics, default_st);
                            self.editor_selection = None;
                            self.active_index = 0;
                            self.resync_cards();
                            self.clipboard_note = "Pasted from clipboard.".into();
                        }
                        Err(e) => {
                            self.clipboard_note = format!("Clipboard error: {e}");
                        }
                    }
                } else {
                    self.clipboard_note = "Clipboard unavailable.".into();
                }
            }

            if icons::icon_button(ui, &hi::COPY_01, "Copy Plain Cards", None).clicked()
                && let Some(cb) = &mut self.clipboard
            {
                let plain_cards: Vec<_> = self.cards.iter().map(|c| c.card.clone()).collect();
                let text = exporter::plain(&plain_cards);
                match cb.set_text(text) {
                    Ok(()) => self.clipboard_note = "Copied plain cards.".into(),
                    Err(e) => self.clipboard_note = format!("Copy failed: {e}"),
                }
            }

            if icons::icon_button(ui, &hi::DELETE_02, "Clear", None).clicked() {
                let default_st = self.styled_buffer.default_style();
                self.raw_lyrics.clear();
                self.styled_buffer.reset(&self.raw_lyrics, default_st);
                self.editor_selection = None;
                self.resync_cards();
            }

            if !self.clipboard_note.is_empty() {
                ui.small(&self.clipboard_note);
            }
        });

        ui.add_space(4.0);
        let editor_id = ui.make_persistent_id("lyrics_editor_textedit");
        if let Some((start, end)) = self.restore_editor_selection.take()
            && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), editor_id)
        {
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(start),
                CCursor::new(end),
            )));
            state.store(ui.ctx(), editor_id);
            ui.ctx().memory_mut(|m| m.request_focus(editor_id));
        }

        let prev_lyrics = self.raw_lyrics.clone();
        let has_native_italic = self.has_native_italic;
        let styled_snapshot = self.styled_buffer.clone();
        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
            let text = buf.as_str();
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = wrap_width;
            job.keep_trailing_whitespace = true;

            let text_color = ui.visuals().text_color();
            let line_h = 20.0;
            let runs = styled_snapshot.runs(text);
            if runs.is_empty() {
                job.append(
                    text,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new(
                            14.5,
                            Self::font_family_for_style(CharStyle::normal()),
                        ),
                        line_height: Some(line_h),
                        color: text_color,
                        ..Default::default()
                    },
                );
            } else {
                for run in runs {
                    let deco_stroke = egui::Stroke::new(1.25, text_color);
                    job.append(
                        &text[run.start_byte..run.end_byte],
                        0.0,
                        egui::TextFormat {
                            font_id: egui::FontId::new(
                                14.5,
                                Self::font_family_for_style(run.style),
                            ),
                            line_height: Some(line_h),
                            color: text_color,
                            italics: run.style.italic && !has_native_italic,
                            underline: if run.style.underline {
                                deco_stroke
                            } else {
                                egui::Stroke::NONE
                            },
                            strikethrough: if run.style.strikethrough {
                                deco_stroke
                            } else {
                                egui::Stroke::NONE
                            },
                            ..Default::default()
                        },
                    );
                }
            }
            ui.fonts_mut(|f| f.layout_job(job))
        };

        egui::ScrollArea::vertical()
            .id_salt("paste_scroll")
            .show(ui, |ui| {
                let avail = ui.available_size();
                let edit = egui::TextEdit::multiline(&mut self.raw_lyrics)
                    .id(editor_id)
                    .desired_width(avail.x)
                    .desired_rows(26)
                    .hint_text("Paste worship lyrics here...")
                    .layouter(&mut layouter);
                let output = edit.show(ui);

                if output.response.has_focus() {
                    if let Some(range) = output.cursor_range {
                        let [min_c, max_c] = range.sorted_cursors();
                        let start: usize = min_c.index.into();
                        let end: usize = max_c.index.into();
                        if start < end {
                            self.editor_selection = Some((start, end));
                        } else {
                            self.editor_selection = None;
                        }
                    } else {
                        self.editor_selection = None;
                    }
                }

                if output.response.changed() {
                    self.styled_buffer
                        .sync_after_edit(&prev_lyrics, &self.raw_lyrics);
                    self.resync_cards();
                }
            });
    }

    fn render_search_tab(&mut self, ui: &mut egui::Ui) {
        let mut submit = false;
        ui.horizontal(|ui| {
            ui.label("Query:");
            let input_w = (ui.available_width() - 120.0).max(120.0);
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .desired_width(input_w)
                    .hint_text("Song title or 'Artist - Title'"),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            if icons::icon_toggle(
                ui,
                false,
                &hi::CLIPBOARD_PASTE,
                "Paste clipboard into query",
            )
            .clicked()
            {
                if let Some(cb) = &mut self.clipboard {
                    match cb.get_text() {
                        Ok(text) => {
                            self.search_query = text
                                .lines()
                                .map(str::trim)
                                .filter(|l| !l.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ");
                        }
                        Err(e) => {
                            self.search_status = format!("Clipboard error: {e}");
                        }
                    }
                } else {
                    self.search_status = "Clipboard unavailable.".into();
                }
            }
            if ui
                .add_enabled_ui(!self.searching, |ui| {
                    icons::icon_button(ui, &hi::SEARCH_01, "Search", None)
                })
                .inner
                .clicked()
            {
                submit = true;
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("Artist:");
            let artist_resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_artist)
                    .desired_width(140.0)
                    .hint_text("Optional"),
            );
            if artist_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            ui.label("Title:");
            let title_resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_title)
                    .desired_width(140.0)
                    .hint_text("Optional"),
            );
            if title_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }

            let can_clear = !self.search_query.is_empty()
                || !self.search_artist.is_empty()
                || !self.search_title.is_empty()
                || !self.search_results.is_empty()
                || !self.search_status.is_empty()
                || self.searching;
            if ui
                .add_enabled_ui(can_clear, |ui| {
                    icons::icon_button(ui, &hi::DELETE_02, "Clear", None)
                        .on_hover_text("Clear query, fields, and search results")
                })
                .inner
                .clicked()
            {
                self.clear_search();
            }
        });

        if submit {
            self.trigger_search(ui.ctx());
        }

        if !self.search_status.is_empty() {
            ui.small(&self.search_status);
        }

        ui.separator();
        let mut selected_lyrics: Option<String> = None;
        egui::ScrollArea::vertical()
            .id_salt("search_results_scroll")
            .show(ui, |ui| {
                for m in &self.search_results {
                    let subtitle = match &m.album {
                        Some(alb) if !alb.is_empty() => {
                            format!("{} — {} ({}, {})", m.title, m.artist, alb, m.source)
                        }
                        _ => format!("{} — {} ({})", m.title, m.artist, m.source),
                    };
                    if ui.button(subtitle).clicked() {
                        selected_lyrics = Some(m.lyrics.clone());
                    }
                }
            });

        if let Some(lyrics) = selected_lyrics {
            let default_st = self.styled_buffer.default_style();
            self.raw_lyrics = lyrics;
            self.styled_buffer.reset(&self.raw_lyrics, default_st);
            self.editor_selection = None;
            self.active_index = 0;
            self.blanked = false;
            self.resync_cards();
        }
    }
}
