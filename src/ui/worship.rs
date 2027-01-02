use chrono::Local;
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{self, CornerRadius, CursorIcon, Margin, Stroke, Vec2};
use iconcore_hugeicons as hi;

use crate::config::WorshipViewMode;
use crate::exporter;
use crate::fonts::FontCatalog;
use crate::icons;
use crate::ndi::NdiStatus;
use crate::renderer::{BackgroundMode, DisplayLayout, MAX_FONT_SIZE, MIN_FONT_SIZE, TextAlign};
use crate::sorter::TextCase;
use crate::style::{CharStyle, SizingMode, StyleFlag};

use super::preview::{paint_mini_slide_thumb, render_live_stage};
use super::theme::{self, BeaconPalette};
use super::{BeaconApp, WorshipInputTab};

const QUICK_SIZES: &[u32] = &[18, 24, 32, 40, 48, 56, 64, 72, 84];

impl BeaconApp {
    pub(super) fn render_worship_workspace(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        self.render_worship_toolbar(ui, p);
        ui.add_space(10.0);

        theme::responsive_split(
            ui,
            self,
            860.0,
            0.36,
            310.0,
            440.0,
            12.0,
            |app, ui, pane_h| match app.config.worship_view_mode {
                WorshipViewMode::Grid => app.render_worship_grid_view(ui, p, pane_h),
                WorshipViewMode::Table => app.render_worship_table_view(ui, p, pane_h),
                WorshipViewMode::Edit => app.render_worship_edit_view(ui, p, pane_h),
            },
            |app, ui, pane_h| {
                app.render_worship_inspector(ui, p, pane_h);
            },
        );
    }

    fn render_worship_toolbar(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        let mut sort_changed = false;
        let mut render_changed = false;

        egui::Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0, p.hairline))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(1.0));
                ui.horizontal_wrapped(|ui| {
                    // View Mode switcher with Orange active pill
                    if theme::accent_segmented_control(
                        ui,
                        "worship_view_mode_seg",
                        p,
                        &mut self.config.worship_view_mode,
                        &[
                            (WorshipViewMode::Grid, "Grid"),
                            (WorshipViewMode::Table, "Table"),
                            (WorshipViewMode::Edit, "Edit"),
                        ],
                    ) {
                        let _ = self.config.save();
                    }

                    ui.separator();

                    // Independent Lower Third / Full View switcher
                    if theme::segmented_control(
                        ui,
                        "worship_layout_seg",
                        p,
                        &mut self.config.worship_render.layout,
                        &[
                            (DisplayLayout::LowerThird, "Lower Third"),
                            (DisplayLayout::FullView, "Full View"),
                        ],
                    ) {
                        let _ = self.config.save();
                        sort_changed = true;
                    }

                    ui.separator();

                    // Follow Singers live toggle
                    let follow_on = self.follow_singers_enabled;
                    let follow_lbl = if follow_on {
                        "Following Singers"
                    } else {
                        "Follow Singers"
                    };
                    let btn_resp = if follow_on {
                        theme::primary_button(ui, p, Some(&hi::MIC_01), follow_lbl, 134.0)
                    } else {
                        theme::secondary_button(ui, p, Some(&hi::MIC_OFF_01), follow_lbl)
                    };
                    if btn_resp
                        .on_hover_text(
                            "Automatically advance song cards by listening locally to live vocals",
                        )
                        .clicked()
                    {
                        self.follow_singers_enabled = !self.follow_singers_enabled;
                        self.sync_listener_intent();
                        if self.follow_singers_enabled {
                            self.song_follower.reindex(&self.worship_cards);
                            self.start_listener(ui.ctx());
                            self.toasts.info(
                                "Follow Singers active",
                                Some("Listening locally to match your song cards.".into()),
                            );
                        } else {
                            self.toasts.info("Follow Singers paused", None);
                        }
                    }

                    ui.separator();

                    if theme::secondary_button(ui, p, Some(&hi::ADD_TO_LIST), "+ Queue").clicked() {
                        self.queue.add_lyrics(
                            self.worship_title.clone(),
                            self.raw_lyrics.clone(),
                            self.styled_buffer.clone(),
                            Some(self.config.worship_render.layout),
                        );
                        self.toasts
                            .success("Added song to queue", Some(self.worship_title.clone()));
                    }

                    if theme::secondary_button(ui, p, Some(&hi::UPLOAD_01), "Import Song").clicked()
                    {
                        self.prompt_import_song_file();
                    }
                });

                // Show typography & rich formatting controls only in Edit mode
                if self.config.worship_view_mode == WorshipViewMode::Edit {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        self.render_worship_font_dropdown(ui, &mut sort_changed);
                        ui.separator();
                        self.render_worship_sizing_dropdown(
                            ui,
                            &mut sort_changed,
                            &mut render_changed,
                        );
                        ui.separator();
                        self.render_worship_rich_style_buttons(ui, &mut sort_changed);
                        ui.separator();
                        for (tc, ic, tip) in [
                            (TextCase::Original, &hi::TEXT_FONT, "Original case"),
                            (TextCase::Uppercase, &hi::TEXT_ALL_CAPS, "ALL CAPS"),
                            (TextCase::Lowercase, &hi::CASE_LOWER, "lowercase"),
                        ] {
                            if icons::icon_toggle(ui, self.sort_settings.text_case == tc, ic, tip)
                                .clicked()
                                && self.sort_settings.text_case != tc
                            {
                                self.sort_settings.text_case = tc;
                                sort_changed = true;
                            }
                        }
                        ui.separator();
                        for (al, ic, tip) in [
                            (TextAlign::Left, &hi::TEXT_ALIGN_LEFT, "Align Left"),
                            (TextAlign::Center, &hi::TEXT_ALIGN_CENTER, "Align Center"),
                            (TextAlign::Right, &hi::TEXT_ALIGN_RIGHT, "Align Right"),
                        ] {
                            if icons::icon_toggle(
                                ui,
                                self.config.worship_render.align == al,
                                ic,
                                tip,
                            )
                            .clicked()
                                && self.config.worship_render.align != al
                            {
                                self.config.worship_render.align = al;
                                sort_changed = true;
                            }
                        }
                        ui.separator();
                        if ui
                            .checkbox(&mut self.sort_settings.strip_chords, "Strip chords")
                            .changed()
                        {
                            sort_changed = true;
                        }
                        ui.label("Width:");
                        let mut w_pct = self.config.worship_render.max_width_pct.round() as u32;
                        if ui
                            .add(
                                egui::DragValue::new(&mut w_pct)
                                    .range(30..=100)
                                    .suffix("%"),
                            )
                            .changed()
                        {
                            self.config.worship_render.max_width_pct = w_pct as f32;
                            sort_changed = true;
                        }
                    });
                }
            });

        if sort_changed {
            self.resync_worship_cards();
            let _ = self.config.save();
        } else if render_changed {
            self.push_current_to_ndi();
            let _ = self.config.save();
        }
    }

    fn render_worship_font_dropdown(&mut self, ui: &mut egui::Ui, sort_changed: &mut bool) {
        let selected_label = if self.config.worship_render.font_family.is_empty() {
            "Default Font".to_string()
        } else {
            self.config.worship_render.font_family.clone()
        };
        egui::ComboBox::from_id_salt("worship_font_combo")
            .width(142.0)
            .height(300.0)
            .selected_text(selected_label)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.font_filter)
                        .desired_width(160.0)
                        .hint_text("Filter fonts..."),
                );
                ui.separator();
                let filter_lower = self.font_filter.trim().to_lowercase();
                let families = FontCatalog::global().families();
                egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    for fam in families {
                        if !filter_lower.is_empty() && !fam.to_lowercase().contains(&filter_lower) {
                            continue;
                        }
                        if ui
                            .selectable_label(self.config.worship_render.font_family == *fam, fam)
                            .clicked()
                        {
                            self.config.worship_render.font_family = fam.clone();
                            *sort_changed = true;
                            ui.close();
                        }
                    }
                });
            });
    }

    fn render_worship_sizing_dropdown(
        &mut self,
        ui: &mut egui::Ui,
        sort_changed: &mut bool,
        render_changed: &mut bool,
    ) {
        let active_px = match self.config.worship_render.sizing_mode {
            SizingMode::Custom => self.config.worship_render.font_size,
            SizingMode::AutoCard => self.active_worship_resolved_font_size(),
            SizingMode::UniformSong => self.worship_uniform_font_size,
        };
        let label = match self.config.worship_render.sizing_mode {
            SizingMode::Custom => format!("{} px", active_px.round() as u32),
            SizingMode::AutoCard => format!("Auto ({} px)", active_px.round() as u32),
            SizingMode::UniformSong => format!("Uniform ({} px)", active_px.round() as u32),
        };
        egui::ComboBox::from_id_salt("worship_size_combo")
            .width(126.0)
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            self.config.worship_render.sizing_mode == SizingMode::Custom,
                            "Custom",
                        )
                        .clicked()
                    {
                        self.config.worship_render.sizing_mode = SizingMode::Custom;
                        *sort_changed = true;
                        ui.close();
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.config.worship_render.font_size)
                                .range(MIN_FONT_SIZE..=MAX_FONT_SIZE)
                                .suffix(" px"),
                        )
                        .changed()
                    {
                        self.config.worship_render.sizing_mode = SizingMode::Custom;
                        *sort_changed = true;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for &sz in QUICK_SIZES {
                        if ui.small_button(sz.to_string()).clicked() {
                            self.config.worship_render.font_size = sz as f32;
                            self.config.worship_render.sizing_mode = SizingMode::Custom;
                            *sort_changed = true;
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui
                    .selectable_label(
                        self.config.worship_render.sizing_mode == SizingMode::AutoCard,
                        "Auto (fit active card)",
                    )
                    .clicked()
                {
                    self.config.worship_render.sizing_mode = SizingMode::AutoCard;
                    *sort_changed = true;
                    ui.close();
                }
                if ui
                    .selectable_label(
                        self.config.worship_render.sizing_mode == SizingMode::UniformSong,
                        "Uniform Song (consistent)",
                    )
                    .clicked()
                {
                    self.config.worship_render.sizing_mode = SizingMode::UniformSong;
                    *render_changed = true;
                    *sort_changed = true;
                    ui.close();
                }
            });
    }

    fn render_worship_rich_style_buttons(&mut self, ui: &mut egui::Ui, sort_changed: &mut bool) {
        let range = if self.worship_input_tab == WorshipInputTab::Paste {
            self.editor_selection.filter(|(a, b)| a < b)
        } else {
            None
        };
        let sum = self.styled_buffer.summary(range);
        let mut changed = false;
        if icons::icon_toggle(ui, sum.bold, &hi::TEXT_BOLD, "Bold").clicked() {
            self.styled_buffer.toggle_flag(StyleFlag::Bold, range);
            changed = true;
        }
        if icons::icon_toggle(ui, sum.italic, &hi::TEXT_ITALIC, "Italic").clicked() {
            self.styled_buffer.toggle_flag(StyleFlag::Italic, range);
            changed = true;
        }
        if icons::icon_toggle(ui, sum.underline, &hi::TEXT_UNDERLINE, "Underline").clicked() {
            self.styled_buffer.toggle_flag(StyleFlag::Underline, range);
            changed = true;
        }
        if icons::icon_toggle(ui, sum.strikethrough, &hi::TEXT_STRIKETHROUGH, "Strikethrough")
            .clicked()
        {
            self.styled_buffer.toggle_flag(StyleFlag::Strikethrough, range);
            changed = true;
        }
        if icons::icon_toggle(ui, sum.normal, &hi::REMOVE_FORMATTING, "Clear formatting").clicked() {
            self.styled_buffer.normalize(range);
            changed = true;
        }
        if changed {
            if let Some(r) = range {
                self.restore_editor_selection = Some(r);
            }
            *sort_changed = true;
        }
    }

    /// Broadcast Grid View: responsive 16:9 thumbnail deck where clicking fires immediately.
    fn render_worship_grid_view(&mut self, ui: &mut egui::Ui, p: &BeaconPalette, pane_h: f32) {
        theme::surface_card(ui, p, 14, |ui| {
            ui.set_min_height((pane_h - 28.0).max(220.0));
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(&self.worship_title)
                        .size(15.5)
                        .strong()
                        .color(p.text_primary),
                );
                theme::status_pill(
                    ui,
                    p.accent,
                    &format!("{} slides", self.worship_cards.len()),
                    p.accent_soft,
                    p.text_primary,
                );
                if self.follow_singers_enabled && !self.last_follow_status.is_empty() {
                    theme::status_pill(
                        ui,
                        p.success,
                        &self.last_follow_status,
                        p.success_soft,
                        p.text_primary,
                    );
                }
            });
            ui.add_space(10.0);

            if self.worship_cards.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new("No lyric cards yet").color(p.text_secondary));
                    ui.add_space(8.0);
                    if theme::primary_button(ui, p, Some(&hi::NOTE_01), "Open Editor", 140.0)
                        .clicked()
                    {
                        self.config.worship_view_mode = WorshipViewMode::Edit;
                    }
                });
                return;
            }

            let mut clicked_idx: Option<usize> = None;
            let gap = 10.0;
            let scroll_h = (pane_h - 76.0).max(180.0);

            egui::ScrollArea::vertical()
                .id_salt("worship_grid_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail_w = (ui.available_width() - 6.0).max(160.0);
                    let cols = ((avail_w + gap) / 210.0).floor().clamp(1.0, 5.0) as usize;
                    let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);
                    let card_h = (card_w * 9.0 / 16.0).max(114.0);

                    for (chunk_idx, chunk) in self.worship_cards.chunks(cols).enumerate() {
                        let base_idx = chunk_idx * cols;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (offset, card) in chunk.iter().enumerate() {
                                let idx = base_idx + offset;
                                let is_live = idx == self.worship_active_index && !self.blanked;
                                let sec_col =
                                    theme::section_badge_color(card.card.label.as_deref(), p);
                                let header_label = format!(
                                    "{} · {}",
                                    idx + 1,
                                    card.card.label.as_deref().unwrap_or("Lyric")
                                );
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(card_w, card_h),
                                    egui::Sense::click(),
                                );
                                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                paint_mini_slide_thumb(
                                    ui.painter(),
                                    rect,
                                    card,
                                    &header_label,
                                    is_live,
                                    resp.hovered(),
                                    sec_col,
                                    p,
                                );
                                if resp.clicked() {
                                    clicked_idx = Some(idx);
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                });

            if let Some(idx) = clicked_idx {
                self.activate_worship_card(idx);
            }
        });
    }

    /// Broadcast Table View: full-width sequential lyric rows with clean wrapping.
    fn render_worship_table_view(&mut self, ui: &mut egui::Ui, p: &BeaconPalette, pane_h: f32) {
        theme::surface_card(ui, p, 14, |ui| {
            ui.set_min_height((pane_h - 28.0).max(220.0));
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(&self.worship_title)
                        .size(15.5)
                        .strong()
                        .color(p.text_primary),
                );
                theme::status_pill(
                    ui,
                    p.accent,
                    &format!("{} slides", self.worship_cards.len()),
                    p.accent_soft,
                    p.text_primary,
                );
            });
            ui.add_space(10.0);

            if self.worship_cards.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new("No lyric cards yet").color(p.text_secondary));
                    ui.add_space(8.0);
                    if theme::primary_button(ui, p, Some(&hi::NOTE_01), "Open Editor", 140.0)
                        .clicked()
                    {
                        self.config.worship_view_mode = WorshipViewMode::Edit;
                    }
                });
                return;
            }

            let mut clicked_idx: Option<usize> = None;
            let scroll_h = (pane_h - 76.0).max(180.0);
            egui::ScrollArea::vertical()
                .id_salt("worship_table_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let row_outer_w = (ui.available_width() - 6.0).max(200.0);
                    for (idx, card) in self.worship_cards.iter().enumerate() {
                        let is_live = idx == self.worship_active_index && !self.blanked;
                        let sec_col = theme::section_badge_color(card.card.label.as_deref(), p);
                        let row_bg = if is_live {
                            p.danger_soft
                        } else if idx % 2 == 0 {
                            p.surface_elevated
                        } else {
                            p.recessed
                        };
                        let row_id = ui.make_persistent_id(("worship_table_row", idx));
                        let hovered = ui
                            .ctx()
                            .read_response(row_id)
                            .is_some_and(|r| r.hovered());
                        let stroke = if is_live {
                            Stroke::new(1.5, p.danger)
                        } else if hovered {
                            Stroke::new(1.0, p.accent_border)
                        } else {
                            Stroke::new(1.0, p.hairline)
                        };

                        let inner_w = (row_outer_w - 24.0).max(160.0);
                        let live_reserve = if is_live { 64.0 } else { 0.0 };
                        let text_w = (inner_w - 26.0 - 108.0 - live_reserve).max(140.0);

                        let frame_resp = egui::Frame::new()
                            .fill(row_bg)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(9))
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        Vec2::new(24.0, 20.0),
                                        egui::Label::new(
                                            egui::RichText::new(format!("{:02}", idx + 1))
                                                .size(11.5)
                                                .color(p.text_muted),
                                        ),
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(92.0, 22.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            theme::status_pill(
                                                ui,
                                                sec_col,
                                                card.card.label.as_deref().unwrap_or("Lyric"),
                                                sec_col.linear_multiply(0.18),
                                                p.text_primary,
                                            );
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(text_w, 0.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_width(text_w);
                                            for line in &card.card.lines {
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(line)
                                                            .size(13.0)
                                                            .color(p.text_primary),
                                                    )
                                                    .wrap(),
                                                );
                                            }
                                        },
                                    );
                                    if is_live {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                theme::status_pill(
                                                    ui,
                                                    p.danger,
                                                    "LIVE",
                                                    p.danger_soft,
                                                    p.danger,
                                                );
                                            },
                                        );
                                    }
                                });
                            })
                            .response;
                        let resp = ui
                            .interact(frame_resp.rect, row_id, egui::Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            clicked_idx = Some(idx);
                        }
                        ui.add_space(5.0);
                    }
                });

            if let Some(idx) = clicked_idx {
                self.activate_worship_card(idx);
            }
        });
    }

    /// Edit Mode: preserves full rich-text `StyledBuffer` editor, clipboard paste/copy, and LRCLib search.
    fn render_worship_edit_view(&mut self, ui: &mut egui::Ui, p: &BeaconPalette, pane_h: f32) {
        theme::surface_card(ui, p, 14, |ui| {
            ui.set_min_height((pane_h - 28.0).max(260.0));
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Title")
                        .size(12.5)
                        .strong()
                        .color(p.text_secondary),
                );
                let title_w = (ui.available_width() - 250.0).clamp(160.0, 320.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.worship_title)
                        .desired_width(title_w)
                        .hint_text("Song title"),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::segmented_control(
                        ui,
                        "worship_edit_input_tabs",
                        p,
                        &mut self.worship_input_tab,
                        &[
                            (WorshipInputTab::Paste, "Paste / Edit"),
                            (WorshipInputTab::Search, "Search Web"),
                        ],
                    );
                });
            });
            ui.add_space(10.0);

            match self.worship_input_tab {
                WorshipInputTab::Paste => self.render_worship_paste_tab(ui, p, pane_h),
                WorshipInputTab::Search => self.render_worship_search_tab(ui, p, pane_h),
            }
        });
    }

    fn render_worship_paste_tab(&mut self, ui: &mut egui::Ui, p: &BeaconPalette, pane_h: f32) {
        ui.horizontal_wrapped(|ui| {
            if theme::secondary_button(ui, p, Some(&hi::CLIPBOARD_PASTE), "Paste").clicked()
                && let Some(cb) = &mut self.clipboard
            {
                match cb.get_text() {
                    Ok(text) => {
                        let def = self.styled_buffer.default_style();
                        self.raw_lyrics = text;
                        self.styled_buffer.reset(&self.raw_lyrics, def);
                        self.worship_active_index = 0;
                        self.resync_worship_cards();
                        self.toasts.success("Pasted lyrics from clipboard", None);
                    }
                    Err(e) => {
                        self.toasts.error("Clipboard error", Some(e.to_string()));
                    }
                }
            }
            if theme::secondary_button(ui, p, Some(&hi::COPY_01), "Copy Cards").clicked()
                && let Some(cb) = &mut self.clipboard
            {
                let plain: Vec<_> = self.worship_cards.iter().map(|c| c.card.clone()).collect();
                let _ = cb.set_text(exporter::plain(&plain));
                self.toasts.info("Copied plain cards", None);
            }
            if theme::secondary_button(ui, p, Some(&hi::DELETE_02), "Clear").clicked() {
                let def = self.styled_buffer.default_style();
                self.raw_lyrics.clear();
                self.styled_buffer.reset(&self.raw_lyrics, def);
                self.resync_worship_cards();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                theme::status_pill(
                    ui,
                    p.accent,
                    &format!("{} cards", self.worship_cards.len()),
                    p.accent_soft,
                    p.text_primary,
                );
            });
        });
        ui.add_space(8.0);

        let editor_id = ui.make_persistent_id("beacon_lyrics_editor");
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
            let tc = ui.visuals().text_color();
            let runs = styled_snapshot.runs(text);
            if runs.is_empty() {
                job.append(
                    text,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new(
                            14.0,
                            Self::font_family_for_style(CharStyle::normal()),
                        ),
                        line_height: Some(21.0),
                        color: tc,
                        ..Default::default()
                    },
                );
            } else {
                for run in runs {
                    let deco = Stroke::new(1.2, tc);
                    job.append(
                        &text[run.start_byte..run.end_byte],
                        0.0,
                        egui::TextFormat {
                            font_id: egui::FontId::new(
                                14.0,
                                Self::font_family_for_style(run.style),
                            ),
                            line_height: Some(21.0),
                            color: tc,
                            italics: run.style.italic && !has_native_italic,
                            underline: if run.style.underline {
                                deco
                            } else {
                                Stroke::NONE
                            },
                            strikethrough: if run.style.strikethrough {
                                deco
                            } else {
                                Stroke::NONE
                            },
                            ..Default::default()
                        },
                    );
                }
            }
            ui.fonts_mut(|f| f.layout_job(job))
        };

        let scroll_h = (pane_h - 122.0).max(180.0);
        egui::ScrollArea::vertical()
            .id_salt("worship_editor_scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let rows = ((scroll_h / 21.0).floor() as usize).max(12);
                let output = egui::TextEdit::multiline(&mut self.raw_lyrics)
                    .id(editor_id)
                    .desired_width(ui.available_width().max(160.0))
                    .desired_rows(rows)
                    .hint_text("Paste worship lyrics here...")
                    .layouter(&mut layouter)
                    .show(ui);

                if output.response.has_focus() {
                    self.editor_selection = output.cursor_range.and_then(|r| {
                        let [a, b] = r.sorted_cursors();
                        let s: usize = a.index.into();
                        let e: usize = b.index.into();
                        if s < e { Some((s, e)) } else { None }
                    });
                }
                if output.response.changed() {
                    self.styled_buffer
                        .sync_after_edit(&prev_lyrics, &self.raw_lyrics);
                    self.resync_worship_cards();
                }
            });
    }

    fn render_worship_search_tab(&mut self, ui: &mut egui::Ui, p: &BeaconPalette, pane_h: f32) {
        let mut submit = false;
        ui.horizontal(|ui| {
            let q_w = (ui.available_width() - 104.0).max(140.0);
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .desired_width(q_w)
                    .hint_text("Song title or 'Artist - Title'"),
            );
            self.search_query_has_focus = resp.has_focus();
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            if ui
                .add_enabled_ui(!self.searching, |ui| {
                    theme::primary_button(ui, p, Some(&hi::SEARCH_01), "Search", 92.0)
                })
                .inner
                .clicked()
            {
                submit = true;
            }
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Artist:");
            ui.add(egui::TextEdit::singleline(&mut self.search_artist).desired_width(130.0));
            ui.label("Title:");
            ui.add(egui::TextEdit::singleline(&mut self.search_title).desired_width(130.0));
            if theme::secondary_button(ui, p, Some(&hi::MIC_01), "Listen & Auto-Search").clicked() {
                self.follow_singers_enabled = false;
                self.sync_listener_intent();
                self.start_listener(ui.ctx());
            }
            if theme::secondary_button(ui, p, None, "Clear").clicked() {
                self.clear_search();
            }
        });
        if submit {
            self.trigger_search(ui.ctx());
        }
        if !self.search_status.is_empty() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(&self.search_status)
                    .size(12.0)
                    .color(p.text_muted),
            );
        }
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        let mut picked: Option<(String, String)> = None;
        let scroll_h = (pane_h - 190.0).max(160.0);
        egui::ScrollArea::vertical()
            .id_salt("worship_search_scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for m in &self.search_results {
                    let sub = format!("{} — {} ({})", m.title, m.artist, m.source);
                    if theme::recessed_box(ui, p, 10, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(&sub)
                                    .size(12.5)
                                    .strong()
                                    .color(p.text_primary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if theme::primary_button(ui, p, None, "Load", 64.0).clicked() {
                                        picked = Some((m.title.clone(), m.lyrics.clone()));
                                    }
                                },
                            );
                        });
                    })
                    .response
                    .clicked()
                    {
                        picked = Some((m.title.clone(), m.lyrics.clone()));
                    }
                    ui.add_space(4.0);
                }
            });
        if let Some((title, lyrics)) = picked {
            let def = self.styled_buffer.default_style();
            self.worship_title = title.clone();
            self.raw_lyrics = lyrics;
            self.styled_buffer.reset(&self.raw_lyrics, def);
            self.worship_active_index = 0;
            self.blanked = false;
            self.resync_worship_cards();
            self.toasts.success("Loaded song lyrics", Some(title));
        }
    }

    fn render_worship_inspector(&mut self, ui: &mut egui::Ui, p: &BeaconPalette, pane_h: f32) {
        let active_card = self.worship_cards.get(self.worship_active_index).cloned();
        let next_card = self
            .worship_cards
            .get(self.worship_active_index + 1)
            .cloned();
        let tally_live = self.sender.tally();

        theme::surface_card(ui, p, 14, |ui| {
            ui.set_min_height((pane_h - 28.0).max(220.0));
            let scroll_h = (pane_h - 28.0).max(220.0);
            egui::ScrollArea::vertical()
                .id_salt("worship_inspector_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Live Output")
                                .size(14.0)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let total = self.worship_cards.len();
                            let label = if total == 0 {
                                "0 / 0".to_string()
                            } else {
                                format!("{} / {}", self.worship_active_index + 1, total)
                            };
                            theme::status_pill(ui, p.accent, &label, p.accent_soft, p.text_primary);
                        });
                    });
                    ui.add_space(8.0);

                    let settings = self.config.worship_render.clone();
                    render_live_stage(
                        ui,
                        p,
                        &mut self.measure_renderer,
                        active_card.as_ref(),
                        &settings,
                        self.blanked,
                        tally_live,
                        self.has_native_italic,
                        self.has_native_bold,
                        230.0,
                    );

                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        let can_prev = self.worship_active_index > 0;
                        let can_next = !self.worship_cards.is_empty()
                            && self.worship_active_index + 1 < self.worship_cards.len();
                        if ui
                            .add_enabled_ui(can_prev, |ui| {
                                theme::secondary_button(ui, p, Some(&hi::ARROW_LEFT_01), "Prev")
                            })
                            .inner
                            .clicked()
                        {
                            self.step_prev();
                        }
                        if ui
                            .add_enabled_ui(can_next, |ui| {
                                theme::primary_button(
                                    ui,
                                    p,
                                    Some(&hi::ARROW_RIGHT_01),
                                    "Next",
                                    98.0,
                                )
                            })
                            .inner
                            .clicked()
                        {
                            self.step_next();
                        }
                        theme::shortcut_cap(ui, p, "Space");
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);

                    // Stage / Confidence Monitor strip
                    let now_str = Local::now().format("%H:%M:%S").to_string();
                    let elapsed = self.session_started_at.elapsed().as_secs();
                    let timer_str = format!(
                        "{:02}:{:02}:{:02}",
                        elapsed / 3600,
                        (elapsed % 3600) / 60,
                        elapsed % 60
                    );

                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("STAGE MONITOR")
                                .size(10.5)
                                .strong()
                                .color(p.text_muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(now_str)
                                    .size(11.0)
                                    .color(p.text_secondary),
                            );
                            ui.label(
                                egui::RichText::new(format!("⏱ {timer_str}"))
                                    .size(11.0)
                                    .strong()
                                    .color(p.accent),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    theme::recessed_box(ui, p, 10, |ui| {
                        ui.label(
                            egui::RichText::new("NEXT UP")
                                .size(10.0)
                                .strong()
                                .color(p.text_muted),
                        );
                        ui.add_space(2.0);
                        let next_txt = match &next_card {
                            Some(c) => c.card.lines.join(" / "),
                            None => "End of song".to_string(),
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(next_txt)
                                    .size(12.5)
                                    .color(p.text_secondary),
                            )
                            .wrap(),
                        );
                    });

                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("Output Bg:")
                                .size(11.5)
                                .color(p.text_muted),
                        );
                        let mut mode_id = match self.config.worship_render.background {
                            BackgroundMode::Alpha => 0u8,
                            BackgroundMode::Chroma => 1u8,
                            BackgroundMode::Solid { .. } => 2u8,
                        };
                        if theme::segmented_control(
                            ui,
                            "worship_bg_seg",
                            p,
                            &mut mode_id,
                            &[(0, "Alpha"), (1, "Chroma"), (2, "Solid")],
                        ) {
                            self.config.worship_render.background = match mode_id {
                                0 => BackgroundMode::Alpha,
                                1 => BackgroundMode::Chroma,
                                _ => BackgroundMode::Solid {
                                    color: [12, 16, 24],
                                    opacity: 0.78,
                                },
                            };
                            self.push_current_to_ndi();
                            let _ = self.config.save();
                        }
                    });

                    if matches!(self.sender.status(), NdiStatus::NoNdi { .. }) {
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(
                                "NDI runtime not detected — preview works locally.",
                            )
                            .size(11.5)
                            .color(p.warning),
                        );
                    }
                });
        });
    }
}
