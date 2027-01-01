use eframe::egui;
use iconcore_hugeicons as hi;

use crate::fonts::FontCatalog;
use crate::icons;
use crate::ndi::NdiStatus;
use crate::renderer::{MAX_FONT_SIZE, MIN_FONT_SIZE, TextAlign};
use crate::sorter::TextCase;
use crate::style::{SizingMode, StyleFlag};

use super::{BgChoice, InputTab, LyricsApp};

const QUICK_SIZES: &[u32] = &[16, 18, 24, 32, 40, 48, 56, 64, 72, 84, 96];

impl LyricsApp {
    pub(super) fn render_toolbar(&mut self, ui: &mut egui::Ui) {
        let mut sort_changed = false;
        let mut render_changed = false;

        let toolbar_frame = egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(8, 6));

        toolbar_frame.show(ui, |ui| {
            // Tier 1: Typography, Sizing & Rich-Text Formatting
            ui.horizontal_wrapped(|ui| {
                self.render_font_dropdown(ui, &mut sort_changed);
                ui.separator();
                self.render_sizing_dropdown(ui, &mut sort_changed, &mut render_changed);
                ui.separator();
                self.render_text_formatting_group(ui, &mut sort_changed);
                ui.separator();
                self.render_case_and_align_group(ui, &mut sort_changed);
            });

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);

            // Tier 2: Frame Layout, Lyrics Processing, Background & NDI Status
            ui.horizontal_wrapped(|ui| {
                self.render_layout_and_lyrics_group(ui, &mut sort_changed, &mut render_changed);
                ui.separator();
                self.render_background_group(ui, &mut render_changed);
                self.render_ndi_status_badge(ui);
            });
        });

        if sort_changed {
            self.resync_cards();
        } else if render_changed {
            self.push_to_ndi();
        }
    }

    fn render_font_dropdown(&mut self, ui: &mut egui::Ui, sort_changed: &mut bool) {
        icons::inline_icon(ui, &hi::TEXT_FONT, 15.0, ui.visuals().text_color());
        ui.label("Font:");

        let selected_label = if self.font_family.is_empty() {
            "System Default".to_string()
        } else {
            self.font_family.clone()
        };

        egui::ComboBox::from_id_salt("font_family_combo")
            .width(155.0)
            .height(320.0)
            .selected_text(selected_label)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.font_filter)
                            .desired_width(170.0)
                            .hint_text("Filter system fonts..."),
                    );
                    if !self.font_filter.is_empty() && ui.small_button("×").clicked() {
                        self.font_filter.clear();
                    }
                });
                ui.separator();

                let filter_lower = self.font_filter.trim().to_lowercase();
                let families = FontCatalog::global().families();
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        let mut any = false;
                        for family in families {
                            if !filter_lower.is_empty()
                                && !family.to_lowercase().contains(&filter_lower)
                            {
                                continue;
                            }
                            any = true;
                            let is_selected = self.font_family == *family;
                            if ui.selectable_label(is_selected, family).clicked() {
                                if self.font_family != *family {
                                    self.font_family = family.clone();
                                    *sort_changed = true;
                                }
                                ui.close();
                            }
                        }
                        if !any {
                            ui.weak("No matching fonts");
                        }
                    });
            })
            .response
            .on_hover_text("Choose any installed system font family");
    }

    fn render_sizing_dropdown(
        &mut self,
        ui: &mut egui::Ui,
        sort_changed: &mut bool,
        render_changed: &mut bool,
    ) {
        ui.label("Size:");
        let active_px = match self.sizing_mode {
            SizingMode::Custom => self.custom_font_size,
            SizingMode::AutoCard => self.active_resolved_font_size(),
            SizingMode::UniformSong => self.uniform_font_size,
        };
        let combo_text = match self.sizing_mode {
            SizingMode::Custom => "Custom".to_string(),
            SizingMode::AutoCard => format!("Auto ({} px)", active_px.round() as u32),
            SizingMode::UniformSong => format!("Uniform ({} px)", active_px.round() as u32),
        };

        egui::ComboBox::from_id_salt("sizing_mode_combo")
            .width(132.0)
            .selected_text(combo_text)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                // Option 1: Custom numeric size box + quick presets
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.sizing_mode == SizingMode::Custom, "Custom:")
                        .clicked()
                    {
                        if self.sizing_mode != SizingMode::Custom {
                            self.sizing_mode = SizingMode::Custom;
                            *sort_changed = true;
                        }
                        ui.close();
                    }
                    let resp = ui.add(
                        egui::DragValue::new(&mut self.custom_font_size)
                            .range(MIN_FONT_SIZE..=MAX_FONT_SIZE)
                            .speed(0.5)
                            .max_decimals(0)
                            .suffix(" px"),
                    );
                    if resp.changed() {
                        self.sizing_mode = SizingMode::Custom;
                        *sort_changed = true;
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                    for &sz in QUICK_SIZES {
                        let is_curr = self.sizing_mode == SizingMode::Custom
                            && (self.custom_font_size.round() as u32) == sz;
                        if ui.selectable_label(is_curr, sz.to_string()).clicked() {
                            self.custom_font_size = sz as f32;
                            self.sizing_mode = SizingMode::Custom;
                            *sort_changed = true;
                            ui.close();
                        }
                    }
                });

                ui.separator();

                // Option 2: Auto Size (per-card)
                if ui
                    .selectable_label(
                        self.sizing_mode == SizingMode::AutoCard,
                        "Auto Size (fit active card)",
                    )
                    .on_hover_text(
                        "Automatically scales each card to fill the frame width cleanly",
                    )
                    .clicked()
                {
                    if self.sizing_mode != SizingMode::AutoCard {
                        self.sizing_mode = SizingMode::AutoCard;
                        *sort_changed = true;
                    } else {
                        *render_changed = true;
                    }
                    ui.close();
                }

                // Option 3: Uniform Song (intelligent whole-song consistent auto size)
                if ui
                    .selectable_label(
                        self.sizing_mode == SizingMode::UniformSong,
                        "Uniform Song (consistent auto)",
                    )
                    .on_hover_text(
                        "Computes one consistent optimal font size across every card in the song",
                    )
                    .clicked()
                {
                    if self.sizing_mode != SizingMode::UniformSong {
                        self.sizing_mode = SizingMode::UniformSong;
                        *sort_changed = true;
                    } else {
                        *render_changed = true;
                    }
                    ui.close();
                }
            })
            .response
            .on_hover_text("Text sizing mode: Custom number, Auto Size, or Uniform Song");

        if self.sizing_mode == SizingMode::Custom
            && ui
                .add(
                    egui::DragValue::new(&mut self.custom_font_size)
                        .range(MIN_FONT_SIZE..=MAX_FONT_SIZE)
                        .speed(0.5)
                        .max_decimals(0)
                        .suffix(" px"),
                )
                .on_hover_text("Custom font size (px in 1920x1080 frame)")
                .changed()
        {
            *sort_changed = true;
        }
    }

    fn render_text_formatting_group(&mut self, ui: &mut egui::Ui, sort_changed: &mut bool) {
        let target_range = if self.active_tab == InputTab::Paste {
            self.editor_selection.filter(|(a, b)| a < b)
        } else {
            None
        };
        let summary = self.styled_buffer.summary(target_range);
        let scope_desc = match target_range {
            Some((a, b)) => format!("selection ({} chars)", b - a),
            None => "all text".to_string(),
        };

        let mut applied_change = false;
        if icons::icon_toggle(
            ui,
            summary.bold,
            &hi::TEXT_BOLD,
            &format!("Bold ({scope_desc})"),
        )
        .clicked()
        {
            self.styled_buffer
                .toggle_flag(StyleFlag::Bold, target_range);
            applied_change = true;
        }

        if icons::icon_toggle(
            ui,
            summary.italic,
            &hi::TEXT_ITALIC,
            &format!("Italic ({scope_desc})"),
        )
        .clicked()
        {
            self.styled_buffer
                .toggle_flag(StyleFlag::Italic, target_range);
            applied_change = true;
        }

        if icons::icon_toggle(
            ui,
            summary.underline,
            &hi::TEXT_UNDERLINE,
            &format!("Underline ({scope_desc})"),
        )
        .clicked()
        {
            self.styled_buffer
                .toggle_flag(StyleFlag::Underline, target_range);
            applied_change = true;
        }

        if icons::icon_toggle(
            ui,
            summary.strikethrough,
            &hi::TEXT_STRIKETHROUGH,
            &format!("Strikethrough ({scope_desc})"),
        )
        .clicked()
        {
            self.styled_buffer
                .toggle_flag(StyleFlag::Strikethrough, target_range);
            applied_change = true;
        }

        if icons::icon_toggle(
            ui,
            summary.normal,
            &hi::REMOVE_FORMATTING,
            &format!("Normal / clear formatting ({scope_desc})"),
        )
        .clicked()
        {
            self.styled_buffer.normalize(target_range);
            applied_change = true;
        }

        if applied_change {
            if let Some(range) = target_range {
                self.restore_editor_selection = Some(range);
            }
            *sort_changed = true;
        }

        if let Some((a, b)) = target_range {
            if ui
                .small_button(format!("Sel:{}", b - a))
                .on_hover_text("Formatting targets selected text. Click to switch to All text.")
                .clicked()
            {
                self.editor_selection = None;
            }
        } else {
            ui.weak("All")
                .on_hover_text("Formatting applies to all text (select text in editor to style a range)");
        }
    }

    fn render_case_and_align_group(&mut self, ui: &mut egui::Ui, sort_changed: &mut bool) {
        for (text_case, icon, tip) in [
            (TextCase::Original, &hi::TEXT_FONT, "Original capitalization"),
            (TextCase::Uppercase, &hi::TEXT_ALL_CAPS, "ALL CAPS"),
            (TextCase::Lowercase, &hi::CASE_LOWER, "lowercase"),
        ] {
            if icons::icon_toggle(ui, self.sort_settings.text_case == text_case, icon, tip)
                .clicked()
                && self.sort_settings.text_case != text_case
            {
                self.sort_settings.text_case = text_case;
                *sort_changed = true;
            }
        }

        ui.separator();
        for (align, icon, tip) in [
            (TextAlign::Left, &hi::TEXT_ALIGN_LEFT, "Align left"),
            (TextAlign::Center, &hi::TEXT_ALIGN_CENTER, "Align center"),
            (TextAlign::Right, &hi::TEXT_ALIGN_RIGHT, "Align right"),
        ] {
            if icons::icon_toggle(ui, self.text_align == align, icon, tip).clicked()
                && self.text_align != align
            {
                self.text_align = align;
                *sort_changed = true;
            }
        }
    }

    fn render_layout_and_lyrics_group(
        &mut self,
        ui: &mut egui::Ui,
        sort_changed: &mut bool,
        render_changed: &mut bool,
    ) {
        icons::inline_icon(
            ui,
            &hi::HORIZONTAL_RESIZE,
            15.0,
            ui.visuals().text_color(),
        );
        ui.label("Width:");
        if ui
            .add(
                egui::DragValue::new(&mut self.max_width_pct)
                    .range(30..=100)
                    .suffix("%"),
            )
            .on_hover_text("Maximum text width (% of 1920px frame) before line break")
            .changed()
        {
            *sort_changed = true;
        }

        ui.label("Margin X:");
        if ui
            .add(egui::DragValue::new(&mut self.margin_left).range(0..=400))
            .on_hover_text("Horizontal side margin for Left/Right alignment (px)")
            .changed()
        {
            *sort_changed = true;
        }
        ui.label("B:");
        if ui
            .add(egui::DragValue::new(&mut self.margin_bottom).range(0..=300))
            .on_hover_text("Bottom margin (px)")
            .changed()
        {
            *render_changed = true;
        }

        ui.separator();
        icons::inline_icon(ui, &hi::MUSIC_NOTE_03, 15.0, ui.visuals().text_color());
        if ui
            .checkbox(&mut self.sort_settings.strip_chords, "Strip chords")
            .changed()
        {
            *sort_changed = true;
        }
    }

    fn render_background_group(&mut self, ui: &mut egui::Ui, render_changed: &mut bool) {
        icons::inline_icon(ui, &hi::LAYERS_01, 15.0, ui.visuals().text_color());
        ui.label("Bg:");
        for (choice, label) in [
            (BgChoice::Alpha, "Alpha"),
            (BgChoice::Chroma, "Chroma"),
            (BgChoice::Solid, "Solid"),
        ] {
            if ui
                .selectable_value(&mut self.bg_choice, choice, label)
                .changed()
            {
                *render_changed = true;
            }
        }

        if self.bg_choice == BgChoice::Solid {
            ui.label("Opacity:");
            if ui
                .add(egui::Slider::new(&mut self.solid_opacity, 0.1..=1.0).fixed_decimals(2))
                .changed()
            {
                *render_changed = true;
            }
        }
    }

    fn render_ndi_status_badge(&self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let tally_live = self.sender.tally();
            match self.sender.status() {
                NdiStatus::Active { sender_name, .. } => {
                    let (text, color) = if tally_live {
                        (
                            format!("ON AIR ({sender_name})"),
                            egui::Color32::from_rgb(230, 55, 55),
                        )
                    } else {
                        (
                            format!("NDI: {sender_name}"),
                            egui::Color32::from_rgb(70, 190, 110),
                        )
                    };
                    let resp = ui.colored_label(color, text);
                    icons::inline_icon(ui, &hi::LIVE_STREAMING_02, 16.0, color);
                    resp.on_hover_text(format!(
                        "{}\nNDI® is a registered trademark of Vizrt NDI AB (https://ndi.video)",
                        self.sender.status().summary()
                    ));
                }
                NdiStatus::NoNdi { .. } => {
                    let color = egui::Color32::from_rgb(220, 165, 65);
                    let resp = ui.colored_label(color, "No NDI");
                    icons::inline_icon(ui, &hi::ALERT_02, 15.0, color);
                    resp.on_hover_text(format!(
                        "{}\nBundle libndi.dylib (macOS) or Processing.NDI.Lib.x64.dll (Windows) beside the executable.\nNDI® is a registered trademark of Vizrt NDI AB (https://ndi.video)",
                        self.sender.status().summary()
                    ));
                }
            }
        });
    }
}
