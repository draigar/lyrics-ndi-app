use eframe::egui::{self, Color32, CornerRadius, CursorIcon, Stroke, Vec2};
use iconcore_hugeicons as hi;

use crate::audio::{
    AudioCapture, ChannelMode, WhisperModelKind, is_model_installed, models_dir,
    resolve_installed_model_path,
};
use crate::config::UiTheme;
use crate::icons;
use crate::ndi::NdiStatus;
use crate::renderer::DisplayLayout;

use super::BeaconApp;
use super::theme::{self, BeaconPalette};

impl BeaconApp {
    pub(super) fn open_welcome_wizard(&mut self) {
        self.welcome_step = 0;
        self.show_welcome = true;
    }

    pub(super) fn stop_wizard_mic_test(&mut self) {
        self.wizard_mic_test = None;
    }

    pub(super) fn render_welcome_wizard(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        let outer_h = ui.available_height().max(1.0);

        egui::ScrollArea::vertical()
            .id_salt("welcome_wizard_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let top_pad = ((outer_h - 580.0) * 0.25).clamp(16.0, 56.0);
                ui.add_space(top_pad);

                theme::centered_column(ui, 760.0, 20.0, |ui| {
                    theme::surface_card(ui, p, 28, |ui| {
                        // Header: Orange brand mark + title + Skip Setup
                        ui.horizontal(|ui| {
                            let (logo_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::hover());
                            ui.painter().rect_filled(
                                logo_rect,
                                CornerRadius::same(10),
                                p.accent,
                            );
                            icons::paint_icon(
                                ui.painter(),
                                logo_rect.shrink(8.0),
                                &hi::HOME_01,
                                Color32::WHITE,
                            );
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    egui::RichText::new("Welcome to Beacon")
                                        .size(22.0)
                                        .strong()
                                        .color(p.text_primary),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Configure your live projection studio in 4 quick steps.",
                                    )
                                    .size(12.5)
                                    .color(p.text_secondary),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if theme::secondary_button(ui, p, None, "Skip Setup").clicked()
                                    {
                                        self.finish_welcome_wizard();
                                    }
                                },
                            );
                        });

                        ui.add_space(16.0);

                        // Interactive 4-step stepper pills
                        let steps = [
                            "Studio & NDI",
                            "Audio & Whisper",
                            "Scripture Bibles",
                            "Ready",
                        ];
                        let mut clicked_step: Option<usize> = None;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                            for (idx, name) in steps.iter().enumerate() {
                                let active = idx == self.welcome_step;
                                let done = idx < self.welcome_step;
                                let (bg, fg, dot, border) = if active {
                                    (p.accent_soft, p.text_primary, p.accent, p.accent_border)
                                } else if done {
                                    (
                                        p.success_soft,
                                        p.text_primary,
                                        p.success,
                                        p.success.linear_multiply(0.45),
                                    )
                                } else {
                                    (p.track, p.text_muted, p.text_muted, p.hairline)
                                };
                                let resp = egui::Frame::new()
                                    .fill(bg)
                                    .stroke(Stroke::new(1.0, border))
                                    .corner_radius(CornerRadius::same(20))
                                    .inner_margin(egui::Margin::symmetric(10, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            let (dr, _) = ui.allocate_exact_size(
                                                Vec2::splat(7.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(dr.center(), 3.2, dot);
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{}. {name}",
                                                    idx + 1
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .color(fg),
                                            );
                                        });
                                    })
                                    .response
                                    .interact(egui::Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if resp.clicked() && idx != self.welcome_step {
                                    clicked_step = Some(idx);
                                }
                            }
                        });
                        if let Some(s) = clicked_step {
                            self.stop_wizard_mic_test();
                            self.welcome_step = s;
                        }

                        ui.add_space(10.0);

                        // Sleek 3px orange progress bar
                        let progress = (self.welcome_step as f32 + 1.0) / 4.0;
                        let bar_w = ui.available_width().max(1.0);
                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(bar_w, 3.0), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(bar_rect, CornerRadius::same(2), p.track);
                        let fill_rect = egui::Rect::from_min_size(
                            bar_rect.min,
                            Vec2::new(bar_w * progress, 3.0),
                        );
                        ui.painter()
                            .rect_filled(fill_rect, CornerRadius::same(2), p.accent);

                        ui.add_space(20.0);

                        match self.welcome_step {
                            0 => self.render_wizard_step_appearance(ui, p),
                            1 => self.render_wizard_step_audio(ui, p),
                            2 => self.render_wizard_step_scripture(ui, p),
                            _ => self.render_wizard_step_summary(ui, p),
                        }

                        ui.add_space(22.0);
                        ui.separator();
                        ui.add_space(12.0);

                        // Footer navigation row
                        ui.horizontal(|ui| {
                            if self.welcome_step > 0
                                && theme::secondary_button(
                                    ui,
                                    p,
                                    Some(&hi::ARROW_LEFT_01),
                                    "Back",
                                )
                                .clicked()
                            {
                                self.stop_wizard_mic_test();
                                self.welcome_step -= 1;
                            }
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(format!("Step {} of 4", self.welcome_step + 1))
                                    .size(12.0)
                                    .color(p.text_muted),
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.welcome_step < 3 {
                                        if theme::primary_button(
                                            ui,
                                            p,
                                            Some(&hi::ARROW_RIGHT_01),
                                            "Continue",
                                            124.0,
                                        )
                                        .clicked()
                                        {
                                            self.stop_wizard_mic_test();
                                            self.welcome_step += 1;
                                        }
                                    } else if theme::primary_button(
                                        ui,
                                        p,
                                        Some(&hi::CHECKMARK_CIRCLE_02),
                                        "Launch Beacon",
                                        150.0,
                                    )
                                    .clicked()
                                    {
                                        self.finish_welcome_wizard();
                                    }
                                },
                            );
                        });
                    });
                });

                ui.add_space(28.0);
            });
    }

    fn render_wizard_step_appearance(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        ui.label(
            egui::RichText::new("Customize your live studio appearance and NDI output source.")
                .size(13.5)
                .color(p.text_secondary),
        );
        ui.add_space(16.0);

        ui.label(
            egui::RichText::new("Studio Theme")
                .strong()
                .size(13.0)
                .color(p.text_primary),
        );
        ui.add_space(4.0);
        if theme::accent_segmented_control(
            ui,
            "wizard_theme_seg",
            p,
            &mut self.config.ui_theme,
            &[
                (UiTheme::DarkStudio, "Dark Studio"),
                (UiTheme::LightGlass, "Light Glass"),
            ],
        ) {
            theme::apply_theme(ui.ctx(), self.config.ui_theme);
            self.applied_theme = Some(self.config.ui_theme);
        }

        ui.add_space(16.0);
        ui.label(
            egui::RichText::new("NDI Output Source Name")
                .strong()
                .size(13.0)
                .color(p.text_primary),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.config.ndi_sender_name)
                    .desired_width(240.0)
                    .hint_text("Beacon Output"),
            );
            let ndi_ok = matches!(self.sender.status(), NdiStatus::Active { .. });
            theme::status_pill(
                ui,
                if ndi_ok { p.success } else { p.warning },
                if ndi_ok {
                    "NDI SDK Detected"
                } else {
                    "NDI SDK Not Found"
                },
                if ndi_ok {
                    p.success_soft
                } else {
                    p.warning_soft
                },
                p.text_primary,
            );
        });
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(
                "This name appears in OBS, vMix, Wirecast, and ATEM/NDI Studio Monitor.",
            )
            .size(11.5)
            .color(p.text_muted),
        );

        ui.add_space(18.0);
        theme::responsive_two_col(
            ui,
            520.0,
            16.0,
            |ui| {
                theme::recessed_box(ui, p, 14, |ui| {
                    ui.label(
                        egui::RichText::new("Default Worship Layout")
                            .strong()
                            .size(12.5)
                            .color(p.text_primary),
                    );
                    ui.add_space(6.0);
                    theme::segmented_control(
                        ui,
                        "wizard_worship_layout",
                        p,
                        &mut self.config.worship_render.layout,
                        &[
                            (DisplayLayout::LowerThird, "Lower Third"),
                            (DisplayLayout::FullView, "Full View"),
                        ],
                    );
                });
            },
            |ui| {
                theme::recessed_box(ui, p, 14, |ui| {
                    ui.label(
                        egui::RichText::new("Default Scripture Layout")
                            .strong()
                            .size(12.5)
                            .color(p.text_primary),
                    );
                    ui.add_space(6.0);
                    theme::segmented_control(
                        ui,
                        "wizard_scripture_layout",
                        p,
                        &mut self.config.scripture_render.layout,
                        &[
                            (DisplayLayout::LowerThird, "Lower Third"),
                            (DisplayLayout::FullView, "Full View"),
                        ],
                    );
                });
            },
        );
    }

    fn render_wizard_step_audio(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        ui.label(
            egui::RichText::new(
                "Pick your microphone or soundboard feed and verify your offline Whisper speech model.",
            )
            .size(13.5)
            .color(p.text_secondary),
        );
        ui.add_space(14.0);

        ui.label(
            egui::RichText::new("Audio Input Device")
                .strong()
                .size(13.0)
                .color(p.text_primary),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let dev_label = match &self.config.audio_device_id {
                None => "System Default Mic".to_string(),
                Some(id) => self
                    .audio_devices
                    .iter()
                    .find(|d| &d.id == id)
                    .map(|d| format!("{} ({}ch)", d.name, d.channels))
                    .unwrap_or_else(|| "Selected Device".to_string()),
            };
            let combo_w = (ui.available_width() - 180.0).clamp(180.0, 280.0);
            egui::ComboBox::from_id_salt("wizard_audio_dev")
                .width(combo_w)
                .selected_text(dev_label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.config.audio_device_id,
                        None,
                        "System Default Mic",
                    );
                    for dev in &self.audio_devices {
                        let lbl = if dev.is_default {
                            format!("{} ({}ch, Default)", dev.name, dev.channels)
                        } else {
                            format!("{} ({}ch)", dev.name, dev.channels)
                        };
                        ui.selectable_value(
                            &mut self.config.audio_device_id,
                            Some(dev.id.clone()),
                            lbl,
                        );
                    }
                });
            egui::ComboBox::from_id_salt("wizard_audio_ch")
                .width(72.0)
                .selected_text(self.config.audio_channel_mode.label())
                .show_ui(ui, |ui| {
                    for &m in ChannelMode::ALL {
                        ui.selectable_value(&mut self.config.audio_channel_mode, m, m.label());
                    }
                });
            if theme::secondary_button(ui, p, Some(&hi::REFRESH), "Refresh").clicked() {
                self.refresh_audio_devices();
            }
        });

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            let testing = self.wizard_mic_test.is_some();
            if testing {
                if theme::danger_button(ui, p, Some(&hi::STOP_CIRCLE), "Stop Test", 112.0).clicked()
                {
                    self.stop_wizard_mic_test();
                }
            } else if theme::secondary_button(ui, p, Some(&hi::MIC_01), "Test Mic Level").clicked()
            {
                match AudioCapture::start(
                    self.config.audio_device_id.as_deref(),
                    self.config.audio_channel_mode,
                ) {
                    Ok(cap) => {
                        self.wizard_mic_test = Some(cap);
                    }
                    Err(e) => {
                        self.toasts.error("Mic test failed", Some(e));
                    }
                }
            }
            let level = self
                .wizard_mic_test
                .as_ref()
                .map(|c| c.level())
                .unwrap_or(0.0);
            paint_vu_bar(ui, p, level, testing, 200.0);
            if testing {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
            }
        });

        ui.add_space(16.0);
        ui.label(
            egui::RichText::new("Offline Whisper Speech Model")
                .strong()
                .size(13.0)
                .color(p.text_primary),
        );
        ui.add_space(6.0);

        let downloading = self.model_download.is_some();
        theme::recessed_box(ui, p, 12, |ui| {
            ui.add_enabled_ui(!downloading, |ui| {
                for &kind in WhisperModelKind::ALL {
                    let installed_path = resolve_installed_model_path(kind);
                    let is_legacy = installed_path
                        .as_ref()
                        .is_some_and(|path| path.to_string_lossy().contains("lyrics-ndi"));
                    let is_installed = installed_path.is_some();

                    ui.horizontal_wrapped(|ui| {
                        ui.radio_value(
                            &mut self.config.whisper_model,
                            kind,
                            format!(
                                "{}  (~{} MB)",
                                kind.display_name(),
                                kind.approx_size_mb()
                            ),
                        );
                        if is_installed {
                            let label = if is_legacy {
                                "Installed · Legacy"
                            } else {
                                "Installed"
                            };
                            theme::status_pill(ui, p.success, label, p.success_soft, p.text_primary);
                        }
                    });
                }
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!("Model storage: {}", models_dir().display()))
                    .size(11.0)
                    .color(p.text_muted),
            );
        });

        ui.add_space(10.0);
        if let Some(handle) = &self.model_download {
            let dl_mb = handle.downloaded_bytes() as f64 / (1024.0 * 1024.0);
            let total_mb = handle.total_bytes() as f64 / (1024.0 * 1024.0);
            ui.add(
                egui::ProgressBar::new(handle.progress_fraction())
                    .fill(p.accent)
                    .text(format!("Downloading {:.1} / {:.1} MB", dl_mb, total_mb))
                    .animate(true),
            );
            ui.add_space(4.0);
            if theme::secondary_button(ui, p, None, "Cancel Download").clicked() {
                handle.cancel();
            }
        } else if !is_model_installed(self.config.whisper_model) {
            if theme::primary_button(
                ui,
                p,
                Some(&hi::DOWNLOAD_04),
                &format!(
                    "Download {} (~{} MB)",
                    self.config.whisper_model.short_name(),
                    self.config.whisper_model.approx_size_mb()
                ),
                220.0,
            )
            .clicked()
            {
                self.begin_model_download(ui.ctx());
            }
        } else {
            theme::status_pill(
                ui,
                p.success,
                &format!("{} ready offline", self.config.whisper_model.short_name()),
                p.success_soft,
                p.text_primary,
            );
        }
    }

    fn render_wizard_step_scripture(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        ui.label(
            egui::RichText::new(
                "Choose your default output translation and optionally import additional local Bibles (such as TPT, NKJV, NIV, or ESV).",
            )
            .size(13.5)
            .color(p.text_secondary),
        );
        ui.add_space(14.0);

        ui.label(
            egui::RichText::new("Default Output Translation")
                .strong()
                .size(13.0)
                .color(p.text_primary),
        );
        ui.add_space(6.0);

        let mut picked_tr: Option<String> = None;
        let active_id = self.bible_library.output_translation_id.clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            for tr in self.bible_library.translations() {
                let selected = active_id.eq_ignore_ascii_case(&tr.id);
                let (bg, fg, dot, border) = if selected {
                    (p.accent_soft, p.text_primary, p.accent, p.accent_border)
                } else {
                    (p.surface_elevated, p.text_secondary, p.text_muted, p.hairline)
                };
                let resp = egui::Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (dr, _) =
                                ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                            ui.painter().circle_filled(dr.center(), 3.2, dot);
                            ui.label(
                                egui::RichText::new(format!("{} — {}", tr.id, tr.name))
                                    .size(12.0)
                                    .strong()
                                    .color(fg),
                            );
                        });
                    })
                    .response
                    .interact(egui::Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                if resp.clicked() {
                    picked_tr = Some(tr.id.clone());
                }
            }
        });
        if let Some(id) = picked_tr {
            self.set_output_translation(&id);
        }

        ui.add_space(16.0);
        theme::recessed_box(ui, p, 14, |ui| {
            ui.label(
                egui::RichText::new("Import a Local Bible Translation")
                    .strong()
                    .size(13.0)
                    .color(p.text_primary),
            );
            ui.label(
                egui::RichText::new(
                    "Supports JSON, Zefania XML, OSIS XML, USFM/SFM, and OpenLP SQLite.",
                )
                .size(11.5)
                .color(p.text_muted),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("ID:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.import_bible_id)
                        .desired_width(82.0)
                        .hint_text("TPT"),
                );
                ui.label("Name:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.import_bible_name)
                        .desired_width(200.0)
                        .hint_text("The Passion Translation"),
                );
                if theme::secondary_button(ui, p, Some(&hi::UPLOAD_01), "Import File…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter(
                            "Bible Files",
                            &["json", "xml", "osis", "usfm", "sfm", "sqlite", "sqlite3", "db", "gz"],
                        )
                        .pick_file()
                {
                    self.perform_bible_import(path);
                }
            });
        });

        ui.add_space(16.0);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut self.config.auto_release_scripture,
                "Enable Conservative Auto-Release to NDI",
            );
            ui.add_space(8.0);
            let mut sel = if self.config.auto_release_confidence >= 0.81 {
                0usize
            } else {
                1usize
            };
            if theme::segmented_control(
                ui,
                "wizard_conf_preset",
                p,
                &mut sel,
                &[(0, "Conservative (82%)"), (1, "Balanced (76%)")],
            ) {
                self.config.auto_release_confidence = if sel == 0 { 0.82 } else { 0.76 };
                self.scripture_engine.auto_release_confidence = self.config.auto_release_confidence;
            }
        });
    }

    fn render_wizard_step_summary(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        ui.label(
            egui::RichText::new("Everything is configured and ready for live service.")
                .size(14.0)
                .color(p.text_secondary),
        );
        ui.add_space(14.0);

        let model_ok = is_model_installed(self.config.whisper_model);
        let ndi_ok = matches!(self.sender.status(), NdiStatus::Active { .. });

        let rows = [
            (
                "Studio Theme",
                match self.config.ui_theme {
                    UiTheme::DarkStudio => "Dark Studio · Orange",
                    UiTheme::LightGlass => "Light Glass · Orange",
                }
                .to_string(),
                true,
            ),
            (
                "NDI Output",
                format!(
                    "{} ({})",
                    self.config.ndi_sender_name,
                    if ndi_ok { "Active" } else { "SDK missing" }
                ),
                ndi_ok,
            ),
            (
                "Offline Speech Model",
                format!(
                    "{} ({})",
                    self.config.whisper_model.short_name(),
                    if model_ok { "Ready" } else { "Download later" }
                ),
                model_ok,
            ),
            (
                "Scripture Library",
                format!(
                    "{} local translations · Default: {}",
                    self.bible_library.len(),
                    self.bible_library.output_translation_id
                ),
                true,
            ),
            (
                "Default Layouts",
                format!(
                    "Worship: {}  ·  Scripture: {}",
                    self.config.worship_render.layout.label(),
                    self.config.scripture_render.layout.label()
                ),
                true,
            ),
        ];

        theme::recessed_box(ui, p, 14, |ui| {
            let count = rows.len();
            for (i, (k, v, ok)) in rows.into_iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(k)
                            .strong()
                            .size(12.5)
                            .color(p.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::status_pill(
                            ui,
                            if ok { p.success } else { p.warning },
                            &v,
                            if ok { p.success_soft } else { p.warning_soft },
                            p.text_primary,
                        );
                    });
                });
                if i + 1 < count {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
            }
        });
    }

    pub(super) fn finish_welcome_wizard(&mut self) {
        self.stop_wizard_mic_test();
        self.config.onboarding_completed = true;
        self.config.default_translation = self.bible_library.output_translation_id.clone();
        self.scripture_engine.auto_release_confidence = self.config.auto_release_confidence;
        let _ = self.config.save();
        self.restart_ndi_sender_if_name_changed();
        self.show_welcome = false;
        self.active_screen = super::ActiveScreen::Home;
        self.toasts.success(
            "Beacon is ready",
            Some("Your settings are saved offline.".into()),
        );
    }
}

pub fn paint_vu_bar(ui: &mut egui::Ui, p: &BeaconPalette, level: f32, active: bool, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 9.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), p.track);
    painter.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, p.hairline),
        egui::StrokeKind::Inside,
    );
    if active && level > 0.01 {
        let clamped = level.clamp(0.0, 1.0);
        let fill_rect = egui::Rect::from_min_max(
            rect.min,
            egui::pos2(rect.left() + rect.width() * clamped, rect.max.y),
        );
        let col = if clamped > 0.85 {
            p.danger
        } else if clamped > 0.6 {
            p.warning
        } else {
            p.success
        };
        painter.rect_filled(fill_rect, CornerRadius::same(5), col);
    }
}
