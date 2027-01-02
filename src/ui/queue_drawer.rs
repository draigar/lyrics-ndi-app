use eframe::egui::{self, CornerRadius, CursorIcon, Margin, Stroke};
use iconcore_hugeicons as hi;

use crate::queue::QueueItem;

use super::theme::{self, BeaconPalette};
use super::{ActiveScreen, BeaconApp, QueueDrawerTab};

impl BeaconApp {
    pub(super) fn render_queue_drawer(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width().max(1.0));
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Library")
                        .size(15.0)
                        .strong()
                        .color(p.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("×")
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Close drawer")
                        .clicked()
                    {
                        self.show_queue_drawer = false;
                    }
                });
            });
            ui.add_space(8.0);

            theme::accent_segmented_control(
                ui,
                "queue_drawer_tabs",
                p,
                &mut self.queue_drawer_tab,
                &[
                    (QueueDrawerTab::Queue, "Service Queue"),
                    (QueueDrawerTab::Session, "Used This Session"),
                ],
            );
            ui.add_space(10.0);

            match self.queue_drawer_tab {
                QueueDrawerTab::Queue => self.render_service_queue_list(ui, p),
                QueueDrawerTab::Session => self.render_session_used_list(ui, p),
            }
        });
    }

    fn render_service_queue_list(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        let mut load_idx: Option<usize> = None;
        let mut move_up: Option<usize> = None;
        let mut move_down: Option<usize> = None;
        let mut remove_idx: Option<usize> = None;

        if self.queue.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("Queue is empty")
                        .strong()
                        .color(p.text_secondary),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Add songs or verses from Worship or Scripture to build your run-of-show.",
                        )
                        .size(11.5)
                        .color(p.text_muted),
                    )
                    .wrap(),
                );
            });
            return;
        }

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("{} item(s)", self.queue.len()))
                    .size(11.5)
                    .color(p.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("Clear All")
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.queue.clear();
                    self.toasts.info("Service queue cleared", None);
                }
            });
        });
        ui.add_space(6.0);

        let len = self.queue.len();
        egui::ScrollArea::vertical()
            .id_salt("service_queue_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(1.0));
                for (idx, item) in self.queue.items().iter().enumerate() {
                    let (badge, dot, bg) = if item.is_scripture() {
                        ("Scripture", p.accent, p.accent_soft)
                    } else {
                        ("Lyrics", p.amber, p.amber_soft)
                    };
                    let item_id = ui.make_persistent_id(("queue_item", idx));
                    let hovered = ui
                        .ctx()
                        .read_response(item_id)
                        .is_some_and(|r| r.hovered());
                    egui::Frame::new()
                        .fill(if hovered {
                            p.surface_hover
                        } else {
                            p.surface_elevated
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if hovered {
                                p.accent_border
                            } else {
                                p.hairline
                            },
                        ))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(Margin::same(9))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width().max(1.0));
                            ui.horizontal(|ui| {
                                theme::status_pill(ui, dot, badge, bg, p.text_primary);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .small_button("×")
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Remove")
                                            .clicked()
                                        {
                                            remove_idx = Some(idx);
                                        }
                                        if idx + 1 < len
                                            && ui
                                                .small_button("↓")
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text("Move down")
                                                .clicked()
                                        {
                                            move_down = Some(idx);
                                        }
                                        if idx > 0
                                            && ui
                                                .small_button("↑")
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text("Move up")
                                                .clicked()
                                        {
                                            move_up = Some(idx);
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            if ui
                                .add(
                                    egui::Label::new(
                                        egui::RichText::new(item.display_title())
                                            .strong()
                                            .size(12.5)
                                            .color(p.text_primary),
                                    )
                                    .wrap()
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("Click to load & switch mode")
                                .clicked()
                            {
                                load_idx = Some(idx);
                            }
                        });
                    ui.add_space(5.0);
                }
            });

        if let Some(i) = move_up {
            self.queue.move_up(i);
        }
        if let Some(i) = move_down {
            self.queue.move_down(i);
        }
        if let Some(i) = remove_idx {
            self.queue.remove(i);
        }
        if let Some(i) = load_idx
            && let Some(item) = self.queue.items().get(i).cloned()
        {
            match item {
                QueueItem::Lyrics {
                    title,
                    raw_text,
                    styled_buffer,
                    layout_override,
                    ..
                } => {
                    self.worship_title = title;
                    self.raw_lyrics = raw_text;
                    self.styled_buffer = styled_buffer;
                    if let Some(lo) = layout_override {
                        self.config.worship_render.layout = lo;
                    }
                    self.worship_active_index = 0;
                    self.active_screen = ActiveScreen::Worship;
                    self.blanked = false;
                    self.resync_worship_cards();
                    self.toasts
                        .success("Loaded song from queue", Some(self.worship_title.clone()));
                }
                QueueItem::Scripture {
                    range,
                    translation_id,
                    ..
                } => {
                    self.bible_library.set_output_translation(&translation_id);
                    self.active_screen = ActiveScreen::Scripture;
                    self.release_scripture(range, true, "Queue");
                }
            }
        }
    }

    fn render_session_used_list(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        ui.add(
            egui::Label::new(
                egui::RichText::new("In-memory only — clears automatically when Beacon closes.")
                    .size(11.0)
                    .color(p.text_muted),
            )
            .wrap(),
        );
        ui.add_space(8.0);

        if self.session_library.is_empty() {
            ui.add_space(18.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("Nothing projected yet")
                        .strong()
                        .color(p.text_secondary),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Every song & verse released live appears here for 1-click recall.",
                        )
                        .size(11.5)
                        .color(p.text_muted),
                    )
                    .wrap(),
                );
            });
            return;
        }

        let mut recall_song: Option<usize> = None;
        let mut recall_verse: Option<usize> = None;

        egui::ScrollArea::vertical()
            .id_salt("session_used_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(1.0));
                if !self.session_library.used_lyrics.is_empty() {
                    ui.label(
                        egui::RichText::new("Songs Used")
                            .size(11.5)
                            .strong()
                            .color(p.amber),
                    );
                    ui.add_space(4.0);
                    for (idx, entry) in self.session_library.used_lyrics.iter().enumerate() {
                        let lbl = format!("{}  ({})", entry.title, entry.used_at);
                        if theme::recessed_box(ui, p, 8, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                crate::icons::inline_icon(ui, &hi::MUSIC_NOTE_03, 14.0, p.amber);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&lbl)
                                            .size(12.0)
                                            .color(p.text_primary),
                                    )
                                    .wrap(),
                                );
                            });
                        })
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                        {
                            recall_song = Some(idx);
                        }
                        ui.add_space(4.0);
                    }
                    ui.add_space(8.0);
                }

                if !self.session_library.used_scriptures.is_empty() {
                    ui.label(
                        egui::RichText::new("Scriptures Released")
                            .size(11.5)
                            .strong()
                            .color(p.accent),
                    );
                    ui.add_space(4.0);
                    for (idx, entry) in self.session_library.used_scriptures.iter().enumerate() {
                        let label = format!(
                            "{}  ({})",
                            entry.range.format_with_translation(&entry.translation_id),
                            entry.used_at
                        );
                        if theme::recessed_box(ui, p, 8, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                crate::icons::inline_icon(ui, &hi::BOOK_OPEN_01, 14.0, p.accent);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&label)
                                            .size(12.0)
                                            .color(p.text_primary),
                                    )
                                    .wrap(),
                                );
                            });
                        })
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                        {
                            recall_verse = Some(idx);
                        }
                        ui.add_space(4.0);
                    }
                }
            });

        if let Some(i) = recall_song
            && let Some(entry) = self.session_library.used_lyrics.get(i).cloned()
        {
            self.worship_title = entry.title;
            self.raw_lyrics = entry.raw_text;
            self.styled_buffer = entry.styled_buffer;
            self.worship_active_index = 0;
            self.active_screen = ActiveScreen::Worship;
            self.blanked = false;
            self.resync_worship_cards();
        }
        if let Some(i) = recall_verse
            && let Some(entry) = self.session_library.used_scriptures.get(i).cloned()
        {
            self.bible_library.set_output_translation(&entry.translation_id);
            self.active_screen = ActiveScreen::Scripture;
            self.release_scripture(entry.range, true, "Session Recall");
        }
    }
}
