use eframe::egui::{self, CornerRadius, CursorIcon, Margin, Stroke};
use iconcore_hugeicons as hi;

use crate::renderer::{BackgroundMode, DisplayLayout};
use crate::scripture::MatchReason;

use super::preview::render_live_stage;
use super::theme::{self, BeaconPalette};
use super::BeaconApp;

impl BeaconApp {
    pub(super) fn render_scripture_workspace(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        self.render_scripture_toolbar(ui, p);
        ui.add_space(10.0);

        theme::responsive_split(
            ui,
            self,
            860.0,
            0.42,
            330.0,
            480.0,
            12.0,
            |app, ui, pane_h| {
                app.render_scripture_control_pane(ui, p, pane_h);
            },
            |app, ui, pane_h| {
                app.render_scripture_output_pane(ui, p, pane_h);
            },
        );
    }

    fn render_scripture_toolbar(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        let mut layout_changed = false;
        let mut picked_tr: Option<String> = None;

        egui::Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0, p.hairline))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(1.0));
                ui.horizontal_wrapped(|ui| {
                    // Independent Lower Third / Full View toggle for Scripture
                    if theme::accent_segmented_control(
                        ui,
                        "scripture_layout_seg",
                        p,
                        &mut self.config.scripture_render.layout,
                        &[
                            (DisplayLayout::LowerThird, "Lower Third"),
                            (DisplayLayout::FullView, "Full View"),
                        ],
                    ) {
                        layout_changed = true;
                    }

                    ui.separator();

                    // Output translation dropdown
                    ui.label(egui::RichText::new("Output:").size(12.0).color(p.text_muted));
                    let active_id = self.bible_library.output_translation_id.clone();
                    egui::ComboBox::from_id_salt("scripture_translation_combo")
                        .width(120.0)
                        .selected_text(&active_id)
                        .show_ui(ui, |ui| {
                            for tr in self.bible_library.translations() {
                                if ui
                                    .selectable_label(
                                        active_id.eq_ignore_ascii_case(&tr.id),
                                        format!("{} — {}", tr.id, tr.name),
                                    )
                                    .clicked()
                                {
                                    picked_tr = Some(tr.id.clone());
                                }
                            }
                        });

                    ui.separator();

                    // Auto-release toggle
                    if ui
                        .checkbox(&mut self.config.auto_release_scripture, "Auto-Release")
                        .on_hover_text(
                            "Safely push explicit citations and high-confidence word matches straight to NDI",
                        )
                        .changed()
                    {
                        let _ = self.config.save();
                    }

                    let listening = self.audio_listener.is_some() && !self.follow_singers_enabled;
                    let listen_btn = if listening {
                        theme::primary_button(ui, p, Some(&hi::MIC_01), "Listening", 108.0)
                    } else {
                        theme::secondary_button(ui, p, Some(&hi::MIC_OFF_01), "Listen Live")
                    };
                    if listen_btn.clicked() {
                        if listening {
                            self.stop_listener();
                        } else {
                            self.follow_singers_enabled = false;
                            self.sync_listener_intent();
                            self.start_listener(ui.ctx());
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::secondary_button(ui, p, Some(&hi::ADD_01), "Bibles").clicked() {
                            self.show_bible_modal = true;
                        }
                    });
                });
            });

        if let Some(id) = picked_tr {
            self.set_output_translation(&id);
        }
        if layout_changed {
            self.refresh_active_scripture_cards();
            let _ = self.config.save();
        }
    }

    fn render_scripture_control_pane(
        &mut self,
        ui: &mut egui::Ui,
        p: &BeaconPalette,
        pane_h: f32,
    ) {
        // Manual Override / Instant Lookup Omnibar
        theme::surface_card(ui, p, 14, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Manual Lookup / Override")
                        .size(13.0)
                        .strong()
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::shortcut_cap(ui, p, "⌘K");
                });
            });
            ui.add_space(6.0);

            let input_id = ui.make_persistent_id("scripture_omnibar");
            if self.focus_scripture_search {
                self.focus_scripture_search = false;
                ui.ctx().memory_mut(|m| m.request_focus(input_id));
            }

            let mut submit_enter = false;
            ui.horizontal(|ui| {
                let q_w = (ui.available_width() - 98.0).max(120.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.scripture_query)
                        .id(input_id)
                        .desired_width(q_w)
                        .hint_text("Type 'Jn 3:16', 'Rom 8:28-30', or quoted words…"),
                );
                if resp.changed() {
                    self.scripture_search_results = self
                        .scripture_engine
                        .manual_search(&self.scripture_query, &self.bible_library);
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit_enter = true;
                }
                if theme::primary_button(ui, p, Some(&hi::PLAY_CIRCLE), "Go Live", 86.0).clicked() {
                    submit_enter = true;
                }
            });

            if submit_enter {
                if self.scripture_search_results.is_empty() && !self.scripture_query.trim().is_empty()
                {
                    self.scripture_search_results = self
                        .scripture_engine
                        .manual_search(&self.scripture_query, &self.bible_library);
                }
                if let Some(first) = self.scripture_search_results.first().cloned() {
                    self.release_scripture(first.range, true, "Manual");
                }
            }
        });

        ui.add_space(10.0);

        // Live Speech Feed Card
        theme::surface_card(ui, p, 14, |ui| {
            let listening = self.audio_listener.is_some();
            ui.horizontal_wrapped(|ui| {
                theme::status_pill(
                    ui,
                    if listening { p.success } else { p.text_muted },
                    if listening {
                        "Live Speech Feed"
                    } else {
                        "Listener Idle"
                    },
                    if listening {
                        p.success_soft
                    } else {
                        p.track
                    },
                    p.text_primary,
                );
                if !self.last_match_badge.is_empty() {
                    theme::status_pill(
                        ui,
                        p.accent,
                        &self.last_match_badge,
                        p.accent_soft,
                        p.text_primary,
                    );
                }
            });
            ui.add_space(8.0);
            let transcript_display = if self.last_scripture_transcript.is_empty() {
                "Speak a Bible reference (e.g. \"First Corinthians thirteen four\") or quote a verse aloud…"
            } else {
                &self.last_scripture_transcript
            };
            theme::recessed_box(ui, p, 10, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(transcript_display).size(13.0).color(
                            if self.last_scripture_transcript.is_empty() {
                                p.text_muted
                            } else {
                                p.text_primary
                            },
                        ),
                    )
                    .wrap(),
                );
            });
        });

        ui.add_space(10.0);

        // Candidate Suggestions & Runner-Ups Deck
        let cand_scroll_h = (pane_h - 280.0).max(180.0);
        theme::surface_card(ui, p, 14, |ui| {
            let showing_manual = !self.scripture_query.trim().is_empty();
            let candidates = if showing_manual {
                self.scripture_search_results.clone()
            } else {
                self.scripture_suggestions.clone()
            };
            let header = if showing_manual {
                "Search Results"
            } else {
                "Runner-Ups & Suggestions"
            };
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(header)
                        .size(13.0)
                        .strong()
                        .color(p.text_primary),
                );
                theme::status_pill(
                    ui,
                    p.accent,
                    &candidates.len().to_string(),
                    p.accent_soft,
                    p.text_primary,
                );
            });
            ui.add_space(8.0);

            if candidates.is_empty() {
                ui.add_space(18.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("Matched verses & runner-ups appear here instantly.")
                            .size(12.0)
                            .color(p.text_muted),
                    );
                });
                ui.add_space(12.0);
                return;
            }

            let mut go_live = None;
            let mut add_queue = None;

            egui::ScrollArea::vertical()
                .id_salt("scripture_candidates_scroll")
                .max_height(cand_scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for cand in &candidates {
                        let is_live = self.active_scripture_range == Some(cand.range) && !self.blanked;
                        let pct = (cand.confidence * 100.0).round() as u32;
                        let badge = match cand.reason {
                            MatchReason::ExplicitCitation => "Citation".to_string(),
                            MatchReason::SequentialNext => format!("Next · {pct}%"),
                            MatchReason::WordMatch => format!("{pct}%"),
                            MatchReason::ManualSearch => format!("{pct}%"),
                        };
                        let badge_col = if is_live {
                            p.danger
                        } else if cand.confidence >= self.config.auto_release_confidence {
                            p.success
                        } else {
                            p.warning
                        };

                        egui::Frame::new()
                            .fill(if is_live {
                                p.danger_soft
                            } else {
                                p.surface_elevated
                            })
                            .stroke(Stroke::new(
                                if is_live { 1.5 } else { 1.0 },
                                if is_live { p.danger } else { p.hairline },
                            ))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new(cand.range.format_with_translation(
                                            &self.bible_library.output_translation_id,
                                        ))
                                        .strong()
                                        .size(13.0)
                                        .color(p.text_primary),
                                    );
                                    theme::status_pill(
                                        ui,
                                        badge_col,
                                        &badge,
                                        badge_col.linear_multiply(0.18),
                                        p.text_primary,
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if theme::primary_button(ui, p, None, "Go Live", 74.0)
                                                .clicked()
                                            {
                                                go_live = Some(cand.range);
                                            }
                                            if theme::secondary_button(ui, p, None, "+ Queue")
                                                .clicked()
                                            {
                                                add_queue = Some(cand.clone());
                                            }
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                                let snippet: String = cand.preview_text.chars().take(180).collect();
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(snippet)
                                            .size(12.0)
                                            .color(p.text_secondary),
                                    )
                                    .wrap(),
                                );
                            });
                        ui.add_space(6.0);
                    }
                });

            if let Some(range) = go_live {
                self.release_scripture(range, true, "Override");
            }
            if let Some(c) = add_queue {
                let tid = self.bible_library.output_translation_id.clone();
                self.queue.add_scripture(c.range, tid.clone(), c.preview_text);
                self.toasts.success(
                    "Added scripture to queue",
                    Some(c.range.format_with_translation(&tid)),
                );
            }
        });
    }

    fn render_scripture_output_pane(
        &mut self,
        ui: &mut egui::Ui,
        p: &BeaconPalette,
        pane_h: f32,
    ) {
        let active_card = self.scripture_cards.get(self.scripture_page_index).cloned();
        let tally_live = self.sender.tally();

        theme::surface_card(ui, p, 14, |ui| {
            ui.set_min_height((pane_h - 28.0).max(240.0));
            let scroll_h = (pane_h - 28.0).max(240.0);
            egui::ScrollArea::vertical()
                .id_salt("scripture_output_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let ref_label = self
                            .active_scripture_range
                            .map(|r| {
                                r.format_with_translation(&self.bible_library.output_translation_id)
                            })
                            .unwrap_or_else(|| "No Scripture Live".to_string());
                        ui.label(
                            egui::RichText::new(ref_label)
                                .size(14.5)
                                .strong()
                                .color(p.text_primary),
                        );
                        if self.scripture_cards.len() > 1 {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    theme::status_pill(
                                        ui,
                                        p.accent,
                                        &format!(
                                            "Page {}/{}",
                                            self.scripture_page_index + 1,
                                            self.scripture_cards.len()
                                        ),
                                        p.accent_soft,
                                        p.text_primary,
                                    );
                                },
                            );
                        }
                    });
                    ui.add_space(8.0);

                    let settings = self.config.scripture_render.clone();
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
                        260.0,
                    );

                    ui.add_space(10.0);

                    // Sub-card pagination pills with Orange active state
                    if self.scripture_cards.len() > 1 {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new("Sub-cards:")
                                    .size(11.5)
                                    .color(p.text_muted),
                            );
                            for idx in 0..self.scripture_cards.len() {
                                let sel = idx == self.scripture_page_index;
                                let label = format!("{}/{}", idx + 1, self.scripture_cards.len());
                                let resp = if sel {
                                    theme::primary_button(ui, p, None, &label, 48.0)
                                } else {
                                    theme::secondary_button(ui, p, None, &label)
                                };
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    self.scripture_page_index = idx;
                                    self.blanked = false;
                                    self.push_current_to_ndi();
                                }
                            }
                        });
                        ui.add_space(8.0);
                    }

                    // Chapter / Verse Stepper
                    ui.horizontal_wrapped(|ui| {
                        let has_active = self.active_scripture_range.is_some();
                        if ui
                            .add_enabled_ui(has_active, |ui| {
                                theme::secondary_button(
                                    ui,
                                    p,
                                    Some(&hi::ARROW_LEFT_01),
                                    "Prev Verse",
                                )
                            })
                            .inner
                            .clicked()
                        {
                            self.step_prev();
                        }
                        if ui
                            .add_enabled_ui(has_active, |ui| {
                                theme::primary_button(
                                    ui,
                                    p,
                                    Some(&hi::ARROW_RIGHT_01),
                                    "Next Verse",
                                    118.0,
                                )
                            })
                            .inner
                            .clicked()
                        {
                            self.step_next();
                        }
                        if ui
                            .add_enabled_ui(has_active, |ui| {
                                theme::secondary_button(ui, p, Some(&hi::ADD_TO_LIST), "+ Queue")
                            })
                            .inner
                            .clicked()
                            && let Some(r) = self.active_scripture_range
                        {
                            let tid = self.bible_library.output_translation_id.clone();
                            let text = self
                                .bible_library
                                .get_range_text(r, None)
                                .unwrap_or_default();
                            self.queue.add_scripture(r, tid.clone(), text);
                            self.toasts
                                .success("Added to queue", Some(r.format_with_translation(&tid)));
                        }
                        if ui
                            .add_enabled_ui(has_active, |ui| {
                                theme::secondary_button(ui, p, Some(&hi::COPY_01), "Copy")
                            })
                            .inner
                            .clicked()
                            && let Some(r) = self.active_scripture_range
                            && let Some(cb) = &mut self.clipboard
                        {
                            let txt = format!(
                                "{}\n— {}",
                                self.bible_library
                                    .get_range_text(r, None)
                                    .unwrap_or_default(),
                                r.format_with_translation(
                                    &self.bible_library.output_translation_id
                                )
                            );
                            let _ = cb.set_text(txt);
                            self.toasts.info("Copied verse", None);
                        }
                    });

                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("Output Bg:")
                                .size(11.5)
                                .color(p.text_muted),
                        );
                        let mut mode_id = match self.config.scripture_render.background {
                            BackgroundMode::Alpha => 0u8,
                            BackgroundMode::Chroma => 1u8,
                            BackgroundMode::Solid { .. } => 2u8,
                        };
                        if theme::segmented_control(
                            ui,
                            "scripture_bg_seg",
                            p,
                            &mut mode_id,
                            &[(0, "Alpha"), (1, "Chroma"), (2, "Solid")],
                        ) {
                            self.config.scripture_render.background = match mode_id {
                                0 => BackgroundMode::Alpha,
                                1 => BackgroundMode::Chroma,
                                _ => BackgroundMode::Solid {
                                    color: [10, 14, 22],
                                    opacity: 0.84,
                                },
                            };
                            self.push_current_to_ndi();
                            let _ = self.config.save();
                        }
                    });

                    if let Some(r) = self.active_scripture_range
                        && let Some(full_text) = self.bible_library.get_range_text(r, None)
                    {
                        ui.add_space(10.0);
                        theme::recessed_box(ui, p, 12, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(full_text)
                                        .size(12.5)
                                        .color(p.text_secondary),
                                )
                                .wrap(),
                            );
                        });
                    }
                });
        });
    }
}
