use std::sync::mpsc::{self, Receiver};
use std::thread;

use arboard::Clipboard;
use eframe::egui;
use iconcore_hugeicons as hi;

use crate::exporter;
use crate::icons;
use crate::ndi::{NdiSender, NdiStatus};
use crate::renderer::{BackgroundMode, FRAME_WIDTH, FrameRenderer, RenderSettings, TextAlign};
use crate::search::{SongMatch, search_songs};
use crate::sorter::{Card, SortSettings, TextCase, sort_lyrics_with_fit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputTab {
    Paste,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BgChoice {
    Alpha,
    Chroma,
    Solid,
}

pub struct LyricsApp {
    raw_lyrics: String,
    sort_settings: SortSettings,
    cards: Vec<Card>,
    active_index: usize,
    blanked: bool,

    active_tab: InputTab,
    search_query: String,
    search_artist: String,
    search_title: String,
    search_results: Vec<SongMatch>,
    search_status: String,
    searching: bool,
    search_rx: Option<Receiver<Result<Vec<SongMatch>, String>>>,

    bg_choice: BgChoice,
    solid_color: [u8; 3],
    solid_opacity: f32,
    text_align: TextAlign,
    max_width_pct: u32,
    margin_left: u32,
    margin_bottom: u32,
    measure_renderer: FrameRenderer,

    clipboard: Option<Clipboard>,
    clipboard_note: String,
    sender: NdiSender,
}

impl LyricsApp {
    pub fn new(initial_lyrics: Option<String>) -> Self {
        let raw_lyrics = initial_lyrics.unwrap_or_else(|| {
            "Verse 1\nAmazing grace, how sweet the sound\nThat saved a wretch like me\n\nChorus\nI once was lost, but now am found\nWas blind, but now I see\n"
                .to_string()
        });
        let sort_settings = SortSettings::default();
        let render_settings = RenderSettings::default();
        let mut measure_renderer = FrameRenderer::new();
        let max_w = FrameRenderer::effective_max_width_px(&render_settings) as f32;
        let font_size = render_settings.font_size.clamp(16.0, 120.0);
        let cards = sort_lyrics_with_fit(&raw_lyrics, &sort_settings, |candidate| {
            measure_renderer.measure_text_px(candidate, font_size) <= max_w
        });
        let sender = NdiSender::start(render_settings);
        sender.update(cards.first().cloned(), render_settings);

        Self {
            raw_lyrics,
            sort_settings,
            cards,
            active_index: 0,
            blanked: false,
            active_tab: InputTab::Paste,
            search_query: String::new(),
            search_artist: String::new(),
            search_title: String::new(),
            search_results: Vec::new(),
            search_status: String::new(),
            searching: false,
            search_rx: None,
            bg_choice: BgChoice::Alpha,
            solid_color: [12, 16, 24],
            solid_opacity: 0.78,
            text_align: render_settings.align,
            max_width_pct: render_settings.max_width_pct.round() as u32,
            margin_left: render_settings.margin_left,
            margin_bottom: render_settings.margin_bottom,
            measure_renderer,
            clipboard: Clipboard::new().ok(),
            clipboard_note: String::new(),
            sender,
        }
    }

    fn current_render_settings(&self) -> RenderSettings {
        let background = match self.bg_choice {
            BgChoice::Alpha => BackgroundMode::Alpha,
            BgChoice::Chroma => BackgroundMode::Chroma,
            BgChoice::Solid => BackgroundMode::Solid {
                color: self.solid_color,
                opacity: self.solid_opacity,
            },
        };
        RenderSettings {
            background,
            margin_left: self.margin_left,
            margin_bottom: self.margin_bottom,
            align: self.text_align,
            max_width_pct: self.max_width_pct as f32,
            ..RenderSettings::default()
        }
    }

    fn resync_cards(&mut self) {
        let render_settings = self.current_render_settings();
        let max_w = FrameRenderer::effective_max_width_px(&render_settings) as f32;
        let font_size = render_settings.font_size.clamp(16.0, 120.0);
        self.cards = sort_lyrics_with_fit(&self.raw_lyrics, &self.sort_settings, |candidate| {
            self.measure_renderer.measure_text_px(candidate, font_size) <= max_w
        });
        if self.cards.is_empty() {
            self.active_index = 0;
        } else if self.active_index >= self.cards.len() {
            self.active_index = self.cards.len() - 1;
        }
        self.push_to_ndi();
    }

    fn push_to_ndi(&self) {
        let card = if self.blanked {
            None
        } else {
            self.cards.get(self.active_index).cloned()
        };
        self.sender.update(card, self.current_render_settings());
    }

    fn step_next(&mut self) {
        if !self.cards.is_empty() && self.active_index + 1 < self.cards.len() {
            self.active_index += 1;
            self.blanked = false;
            self.push_to_ndi();
        }
    }

    fn step_prev(&mut self) {
        if self.active_index > 0 {
            self.active_index -= 1;
            self.blanked = false;
            self.push_to_ndi();
        }
    }

    fn trigger_search(&mut self, ctx: &egui::Context) {
        if self.searching {
            return;
        }
        let q = self.search_query.clone();
        let a = self.search_artist.clone();
        let t = self.search_title.clone();
        if q.trim().is_empty() && a.trim().is_empty() && t.trim().is_empty() {
            self.search_status = "Enter a song query, artist, or title.".into();
            return;
        }

        let (tx, rx) = mpsc::channel();
        self.search_rx = Some(rx);
        self.searching = true;
        self.search_status = "Searching LRCLIB...".into();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let res = search_songs(&q, &a, &t);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    fn clear_search(&mut self) {
        self.search_query.clear();
        self.search_artist.clear();
        self.search_title.clear();
        self.search_results.clear();
        self.search_status.clear();
        self.searching = false;
        self.search_rx = None;
    }

    fn poll_search(&mut self) {
        let Some(rx) = &self.search_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(matches)) => {
                self.searching = false;
                self.search_rx = None;
                if matches.is_empty() {
                    self.search_status = "No lyrics found.".into();
                } else {
                    self.search_status = format!("{} match(es) found.", matches.len());
                }
                self.search_results = matches;
            }
            Ok(Err(err)) => {
                self.searching = false;
                self.search_rx = None;
                self.search_status = err;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.searching = false;
                self.search_rx = None;
                self.search_status = "Search worker disconnected.".into();
            }
        }
    }

    fn render_settings_row(&mut self, ui: &mut egui::Ui) {
        let mut sort_changed = false;
        let mut render_changed = false;

        ui.horizontal_wrapped(|ui| {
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
                sort_changed = true;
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
                    sort_changed = true;
                }
            }

            ui.separator();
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
                    sort_changed = true;
                }
            }

            ui.separator();
            icons::inline_icon(ui, &hi::MUSIC_NOTE_03, 15.0, ui.visuals().text_color());
            if ui
                .checkbox(&mut self.sort_settings.strip_chords, "Strip chords")
                .changed()
            {
                sort_changed = true;
            }

            ui.separator();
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
                    render_changed = true;
                }
            }

            if self.bg_choice == BgChoice::Solid {
                ui.label("Opacity:");
                if ui
                    .add(egui::Slider::new(&mut self.solid_opacity, 0.1..=1.0).fixed_decimals(2))
                    .changed()
                {
                    render_changed = true;
                }
            }

            ui.separator();
            ui.label("Margin X:");
            if ui
                .add(egui::DragValue::new(&mut self.margin_left).range(0..=400))
                .on_hover_text("Horizontal side margin for Left/Right alignment (px)")
                .changed()
            {
                sort_changed = true;
            }
            ui.label("B:");
            if ui
                .add(egui::DragValue::new(&mut self.margin_bottom).range(0..=300))
                .changed()
            {
                render_changed = true;
            }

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
        });

        if sort_changed {
            self.resync_cards();
        } else if render_changed {
            self.push_to_ndi();
        }
    }

    fn render_left_pane(&mut self, ui: &mut egui::Ui) {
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
            }
        });
        ui.separator();

        match self.active_tab {
            InputTab::Paste => {
                ui.horizontal(|ui| {
                    if icons::icon_button(ui, &hi::CLIPBOARD_PASTE, "Paste Clipboard", None)
                        .clicked()
                    {
                        if let Some(cb) = &mut self.clipboard {
                            match cb.get_text() {
                                Ok(text) => {
                                    self.raw_lyrics = text;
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
                        let text = exporter::plain(&self.cards);
                        match cb.set_text(text) {
                            Ok(()) => self.clipboard_note = "Copied plain cards.".into(),
                            Err(e) => self.clipboard_note = format!("Copy failed: {e}"),
                        }
                    }

                    if icons::icon_button(ui, &hi::DELETE_02, "Clear", None).clicked() {
                        self.raw_lyrics.clear();
                        self.resync_cards();
                    }

                    if !self.clipboard_note.is_empty() {
                        ui.small(&self.clipboard_note);
                    }
                });

                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .id_salt("paste_scroll")
                    .show(ui, |ui| {
                        let avail = ui.available_size();
                        let edit = egui::TextEdit::multiline(&mut self.raw_lyrics)
                            .desired_width(avail.x)
                            .desired_rows(26)
                            .hint_text("Paste worship lyrics here...");
                        if ui.add(edit).changed() {
                            self.resync_cards();
                        }
                    });
            }
            InputTab::Search => {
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
                    self.raw_lyrics = lyrics;
                    self.active_index = 0;
                    self.blanked = false;
                    self.resync_cards();
                }
            }
        }
    }

    fn render_right_pane(&mut self, ui: &mut egui::Ui) {
        let total = self.cards.len();
        let active_card = self.cards.get(self.active_index).cloned();
        let next_card = self.cards.get(self.active_index + 1).cloned();

        // Transport header
        ui.horizontal(|ui| {
            let label_text = active_card
                .as_ref()
                .and_then(|c| c.label.as_deref())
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
                // Subtle grid lines so transparent canvas reads clearly.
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

        let render_settings = self.current_render_settings();
        let scale = preview_w / FRAME_WIDTH as f32;
        let left_edge = rect.left() + (self.margin_left as f32) * scale;
        let center_x = rect.center().x;
        let right_edge = rect.right() - (self.margin_left as f32) * scale;
        let bottom_px = rect.bottom() - (self.margin_bottom as f32) * scale;

        if !self.blanked
            && let Some(card) = &active_card
            && !card.lines.is_empty()
        {
            let lines = self.measure_renderer.layout_card_lines(card, &render_settings);
            if !lines.is_empty() {
                let font_px = (render_settings.font_size * scale).max(8.0);
                let line_galleys: Vec<_> = lines
                    .into_iter()
                    .map(|line| {
                        painter.layout_no_wrap(
                            line,
                            egui::FontId::proportional(font_px),
                            egui::Color32::WHITE,
                        )
                    })
                    .collect();
                let max_galley_w = line_galleys
                    .iter()
                    .map(|g| g.size().x)
                    .fold(0.0f32, f32::max);
                let line_h = font_px * 1.28;
                let last_h = line_galleys.last().map_or(0.0, |g| g.size().y);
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

                for (idx, galley) in line_galleys.into_iter().enumerate() {
                    let x = match self.text_align {
                        TextAlign::Left => left_edge,
                        TextAlign::Center => center_x - galley.size().x * 0.5,
                        TextAlign::Right => right_edge - galley.size().x,
                    };
                    let y = first_top + idx as f32 * line_h;
                    painter.galley(egui::pos2(x, y), galley, egui::Color32::WHITE);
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
            Some(c) => format!("Next up: {}", c.lines.join(" / ")),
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
                        .label
                        .as_deref()
                        .map(|l| format!("[{l}] "))
                        .unwrap_or_default();
                    let summary = format!("{}. {}{}", idx + 1, label_prefix, card.lines.join(" / "));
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

impl eframe::App for LyricsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_search();
        if matches!(self.sender.status(), NdiStatus::Active { .. }) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
        }

        // Spacebar (and Left/Right arrows) advance transport when not typing inside a text field.
        if !ui.ctx().egui_wants_keyboard_input() {
            let (space, right, left) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::ArrowRight),
                    i.key_pressed(egui::Key::ArrowLeft),
                )
            });
            if space || right {
                self.step_next();
            } else if left {
                self.step_prev();
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            self.render_settings_row(ui);
            ui.separator();
            ui.columns(2, |cols| {
                self.render_left_pane(&mut cols[0]);
                self.render_right_pane(&mut cols[1]);
            });
        });
    }
}

fn app_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../assets/icon-64.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}

/// Launch the egui native window.
pub fn run_gui(initial_lyrics: Option<String>) -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([820.0, 520.0])
            .with_icon(app_icon())
            .with_title("Worship Lower Third — Lyrics NDI"),
        ..Default::default()
    };
    eframe::run_native(
        "Worship Lower Third",
        options,
        Box::new(move |_cc| Ok(Box::new(LyricsApp::new(initial_lyrics)))),
    )
}
