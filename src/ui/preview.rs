use std::sync::Arc;

use eframe::egui;
use iconcore_hugeicons as hi;

use crate::icons;
use crate::renderer::{FRAME_WIDTH, TextAlign};
use crate::style::CharStyle;

use super::{BgChoice, LyricsApp};

impl LyricsApp {
    pub(super) fn render_right_pane(&mut self, ui: &mut egui::Ui) {
        let total = self.cards.len();
        let active_card = self.cards.get(self.active_index).cloned();
        let next_card = self.cards.get(self.active_index + 1).cloned();

        // Transport header
        ui.horizontal(|ui| {
            let label_text = active_card
                .as_ref()
                .and_then(|c| c.card.label.as_deref())
                .unwrap_or("Unlabelled");
            ui.strong(format!("[{label_text}]"));
            ui.separator();
            if total == 0 {
                ui.label("Card 0 / 0");
            } else {
                ui.label(format!("Card {} / {}", self.active_index + 1, total));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (icon, label) = if self.blanked {
                    (&hi::VIEW_OFF, "BLANKED")
                } else {
                    (&hi::VIEW, "Blank Output")
                };
                if icons::icon_selectable(ui, self.blanked, icon, label).clicked() {
                    self.blanked = !self.blanked;
                    self.push_to_ndi();
                }
            });
        });

        ui.add_space(4.0);

        // Big 16:9 lower-third preview stage
        let avail_w = ui.available_width().max(240.0);
        let preview_h = (avail_w * 9.0 / 16.0).min(280.0);
        let preview_w = preview_h * 16.0 / 9.0;
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(preview_w, preview_h), egui::Sense::hover());
        let painter = ui.painter_at(rect);

        match self.bg_choice {
            BgChoice::Alpha => {
                painter.rect_filled(rect, 6.0, egui::Color32::from_rgb(24, 26, 32));
                let step = 20.0;
                let grid_col = egui::Color32::from_rgb(36, 39, 48);
                let mut x = rect.left() + step;
                while x < rect.right() {
                    painter.line_segment(
                        [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                        egui::Stroke::new(1.0, grid_col),
                    );
                    x += step;
                }
                let mut y = rect.top() + step;
                while y < rect.bottom() {
                    painter.line_segment(
                        [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                        egui::Stroke::new(1.0, grid_col),
                    );
                    y += step;
                }
            }
            BgChoice::Chroma => {
                painter.rect_filled(rect, 6.0, egui::Color32::from_rgb(255, 0, 255));
            }
            BgChoice::Solid => {
                painter.rect_filled(rect, 6.0, egui::Color32::from_rgb(24, 26, 32));
            }
        }

        let render_settings = self.base_render_settings();
        let scale = preview_w / FRAME_WIDTH as f32;
        let left_edge = rect.left() + (self.margin_left as f32) * scale;
        let center_x = rect.center().x;
        let right_edge = rect.right() - (self.margin_left as f32) * scale;
        let bottom_px = rect.bottom() - (self.margin_bottom as f32) * scale;

        if !self.blanked
            && let Some(card) = &active_card
            && !card.card.lines.is_empty()
        {
            let frame_font_px = self
                .measure_renderer
                .resolve_font_size_for_card(card, &render_settings);
            let lines = self
                .measure_renderer
                .layout_styled_card_lines(card, &render_settings);

            if !lines.is_empty() {
                let font_px = (frame_font_px * scale).max(8.0);
                let has_native_italic = self.has_native_italic;
                let has_native_bold = self.has_native_bold;

                let line_galleys: Vec<(Arc<egui::Galley>, Option<Arc<egui::Galley>>)> = lines
                    .into_iter()
                    .map(|(line, styles)| {
                        let main_galley = build_preview_galley(
                            ui,
                            &line,
                            &styles,
                            font_px,
                            has_native_italic,
                            false,
                        );
                        let synth_bold_galley = if !has_native_bold && styles.iter().any(|s| s.bold)
                        {
                            Some(build_preview_galley(
                                ui,
                                &line,
                                &styles,
                                font_px,
                                has_native_italic,
                                true,
                            ))
                        } else {
                            None
                        };
                        (main_galley, synth_bold_galley)
                    })
                    .collect();

                let max_galley_w = line_galleys
                    .iter()
                    .map(|(g, _)| g.size().x)
                    .fold(0.0f32, f32::max);
                let line_h = font_px * 1.28;
                let last_h = line_galleys.last().map_or(0.0, |(g, _)| g.size().y);
                let total_h = (line_galleys.len() as f32 - 1.0).max(0.0) * line_h + last_h;
                let first_top = bottom_px - total_h;

                if self.bg_choice == BgChoice::Solid {
                    let pad_x = 24.0 * scale;
                    let pad_y = 16.0 * scale;
                    let box_left = match self.text_align {
                        TextAlign::Left => left_edge - pad_x,
                        TextAlign::Center => center_x - max_galley_w * 0.5 - pad_x,
                        TextAlign::Right => right_edge - max_galley_w - pad_x,
                    };
                    let box_rect = egui::Rect::from_min_size(
                        egui::pos2(box_left, first_top - pad_y),
                        egui::vec2(max_galley_w + pad_x * 2.0, total_h + pad_y * 2.0),
                    );
                    let alpha = (self.solid_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                    painter.rect_filled(
                        box_rect,
                        4.0,
                        egui::Color32::from_rgba_unmultiplied(
                            self.solid_color[0],
                            self.solid_color[1],
                            self.solid_color[2],
                            alpha,
                        ),
                    );
                }

                for (idx, (galley, synth_bold)) in line_galleys.into_iter().enumerate() {
                    let x = match self.text_align {
                        TextAlign::Left => left_edge,
                        TextAlign::Center => center_x - galley.size().x * 0.5,
                        TextAlign::Right => right_edge - galley.size().x,
                    };
                    let y = first_top + idx as f32 * line_h;
                    painter.galley(egui::pos2(x, y), galley, egui::Color32::WHITE);
                    if let Some(bold_galley) = synth_bold {
                        let dx = (font_px * 0.045).clamp(0.5, 1.4);
                        painter.galley(egui::pos2(x + dx, y), bold_galley, egui::Color32::WHITE);
                    }
                }
            }
        } else if self.blanked {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "OUTPUT BLANKED",
                egui::FontId::proportional(14.0),
                egui::Color32::from_gray(180),
            );
        }

        ui.add_space(6.0);

        // Next up line
        let next_text = match &next_card {
            Some(c) => format!("Next up: {}", c.card.lines.join(" / ")),
            None => "Next up: — (end of song)".to_string(),
        };
        ui.label(egui::RichText::new(next_text).weak());

        // Transport buttons
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let can_prev = self.active_index > 0;
            let can_next = !self.cards.is_empty() && self.active_index + 1 < self.cards.len();
            if ui
                .add_enabled_ui(can_prev, |ui| {
                    icons::icon_button(
                        ui,
                        &hi::ARROW_LEFT_01,
                        "Previous",
                        Some(egui::vec2(108.0, 32.0)),
                    )
                })
                .inner
                .clicked()
            {
                self.step_prev();
            }
            if ui
                .add_enabled_ui(can_next, |ui| {
                    icons::icon_button(
                        ui,
                        &hi::ARROW_RIGHT_01,
                        "Next",
                        Some(egui::vec2(120.0, 32.0)),
                    )
                })
                .inner
                .clicked()
            {
                self.step_next();
            }
            ui.small("Spacebar advances");
        });

        ui.separator();

        // Clickable card deck list
        let mut jump_to: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("card_deck_scroll")
            .show(ui, |ui| {
                for (idx, card) in self.cards.iter().enumerate() {
                    let selected = idx == self.active_index;
                    let label_prefix = card
                        .card
                        .label
                        .as_deref()
                        .map(|l| format!("[{l}] "))
                        .unwrap_or_default();
                    let summary = format!(
                        "{}. {}{}",
                        idx + 1,
                        label_prefix,
                        card.card.lines.join(" / ")
                    );
                    if ui.selectable_label(selected, summary).clicked() {
                        jump_to = Some(idx);
                    }
                }
            });

        if let Some(idx) = jump_to {
            self.active_index = idx;
            self.blanked = false;
            self.push_to_ndi();
        }
    }
}

fn build_preview_galley(
    ui: &egui::Ui,
    line: &str,
    styles: &[CharStyle],
    font_px: f32,
    has_native_italic: bool,
    bold_only_pass: bool,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let deco_w = (font_px * 0.055).max(1.0);

    let mut iter = line.char_indices().enumerate();
    if let Some((_, (first_byte, _))) = iter.next() {
        let mut run_start = first_byte;
        let mut run_style = styles.first().copied().unwrap_or_default();

        for (char_idx, (byte_idx, _)) in iter {
            let st = styles.get(char_idx).copied().unwrap_or_default();
            if st != run_style {
                append_preview_run(
                    &mut job,
                    &line[run_start..byte_idx],
                    run_style,
                    font_px,
                    deco_w,
                    has_native_italic,
                    bold_only_pass,
                );
                run_start = byte_idx;
                run_style = st;
            }
        }
        append_preview_run(
            &mut job,
            &line[run_start..],
            run_style,
            font_px,
            deco_w,
            has_native_italic,
            bold_only_pass,
        );
    }

    ui.fonts_mut(|f| f.layout_job(job))
}

fn append_preview_run(
    job: &mut egui::text::LayoutJob,
    slice: &str,
    style: CharStyle,
    font_px: f32,
    deco_w: f32,
    has_native_italic: bool,
    bold_only_pass: bool,
) {
    let color = if bold_only_pass && !style.bold {
        egui::Color32::TRANSPARENT
    } else {
        egui::Color32::WHITE
    };
    let deco_stroke = egui::Stroke::new(deco_w, color);

    job.append(
        slice,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::new(font_px, LyricsApp::font_family_for_style(style)),
            color,
            italics: style.italic && !has_native_italic,
            underline: if !bold_only_pass && style.underline {
                deco_stroke
            } else {
                egui::Stroke::NONE
            },
            strikethrough: if !bold_only_pass && style.strikethrough {
                deco_stroke
            } else {
                egui::Stroke::NONE
            },
            ..Default::default()
        },
    );
}
