mod editor;
mod preview;
mod toolbar;

use std::sync::mpsc::{self, Receiver};
use std::thread;

use arboard::Clipboard;
use eframe::egui;

use crate::fonts::FontCatalog;
use crate::ndi::{NdiSender, NdiStatus};
use crate::renderer::{
    BackgroundMode, FrameRenderer, MAX_FONT_SIZE, MIN_FONT_SIZE, RenderSettings, TextAlign,
};
use crate::search::{SongMatch, search_songs};
use crate::sorter::{SortSettings, StyledCard, sort_styled_lyrics_with_fit};
use crate::style::{CharStyle, SizingMode, StyledBuffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InputTab {
    Paste,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BgChoice {
    Alpha,
    Chroma,
    Solid,
}

pub struct LyricsApp {
    pub(super) raw_lyrics: String,
    pub(super) styled_buffer: StyledBuffer,
    pub(super) editor_selection: Option<(usize, usize)>,
    pub(super) restore_editor_selection: Option<(usize, usize)>,

    pub(super) sort_settings: SortSettings,
    pub(super) cards: Vec<StyledCard>,
    pub(super) active_index: usize,
    pub(super) blanked: bool,

    pub(super) active_tab: InputTab,
    pub(super) search_query: String,
    pub(super) search_artist: String,
    pub(super) search_title: String,
    pub(super) search_results: Vec<SongMatch>,
    pub(super) search_status: String,
    pub(super) searching: bool,
    pub(super) search_rx: Option<Receiver<Result<Vec<SongMatch>, String>>>,

    pub(super) font_family: String,
    pub(super) font_filter: String,
    pub(super) loaded_egui_font: String,
    pub(super) has_native_bold: bool,
    pub(super) has_native_italic: bool,

    pub(super) sizing_mode: SizingMode,
    pub(super) custom_font_size: f32,
    pub(super) uniform_font_size: f32,

    pub(super) bg_choice: BgChoice,
    pub(super) solid_color: [u8; 3],
    pub(super) solid_opacity: f32,
    pub(super) text_align: TextAlign,
    pub(super) max_width_pct: u32,
    pub(super) margin_left: u32,
    pub(super) margin_bottom: u32,
    pub(super) measure_renderer: FrameRenderer,

    pub(super) clipboard: Option<Clipboard>,
    pub(super) clipboard_note: String,
    pub(super) sender: NdiSender,
}

impl LyricsApp {
    pub fn new(initial_lyrics: Option<String>) -> Self {
        let raw_lyrics = initial_lyrics.unwrap_or_else(|| {
            "Verse 1\nAmazing grace, how sweet the sound\nThat saved a wretch like me\n\nChorus\nI once was lost, but now am found\nWas blind, but now I see\n"
                .to_string()
        });
        let styled_buffer = StyledBuffer::new(&raw_lyrics);
        let sort_settings = SortSettings::default();
        let mut measure_renderer = FrameRenderer::new();
        let font_family = measure_renderer.loaded_family().to_string();
        let has_native_bold = measure_renderer.has_native_bold();
        let has_native_italic = measure_renderer.has_native_italic();

        let render_settings = RenderSettings {
            font_family: font_family.clone(),
            ..RenderSettings::default()
        };
        let max_w = FrameRenderer::effective_max_width_px(&render_settings) as f32;
        let font_size = render_settings.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        let cards = sort_styled_lyrics_with_fit(
            &raw_lyrics,
            styled_buffer.styles(),
            &sort_settings,
            |candidate, styles| {
                measure_renderer.measure_styled_text_px(candidate, styles, font_size) <= max_w
            },
        );
        let sender = NdiSender::start(render_settings.clone());
        sender.update(cards.first().cloned(), render_settings.clone());

        Self {
            raw_lyrics,
            styled_buffer,
            editor_selection: None,
            restore_editor_selection: None,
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
            font_family,
            font_filter: String::new(),
            loaded_egui_font: String::new(),
            has_native_bold,
            has_native_italic,
            sizing_mode: SizingMode::Custom,
            custom_font_size: render_settings.font_size,
            uniform_font_size: render_settings.font_size,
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

    pub(super) fn base_render_settings(&self) -> RenderSettings {
        let background = match self.bg_choice {
            BgChoice::Alpha => BackgroundMode::Alpha,
            BgChoice::Chroma => BackgroundMode::Chroma,
            BgChoice::Solid => BackgroundMode::Solid {
                color: self.solid_color,
                opacity: self.solid_opacity,
            },
        };
        let font_size = match self.sizing_mode {
            SizingMode::Custom => self.custom_font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
            SizingMode::AutoCard => self.custom_font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
            SizingMode::UniformSong => self.uniform_font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
        };
        RenderSettings {
            background,
            margin_left: self.margin_left,
            margin_bottom: self.margin_bottom,
            font_size,
            sizing_mode: self.sizing_mode,
            font_family: self.font_family.clone(),
            align: self.text_align,
            max_width_pct: self.max_width_pct as f32,
            ..RenderSettings::default()
        }
    }

    pub(super) fn active_resolved_font_size(&mut self) -> f32 {
        let settings = self.base_render_settings();
        if let Some(card) = self.cards.get(self.active_index).cloned() {
            self.measure_renderer
                .resolve_font_size_for_card(&card, &settings)
        } else {
            settings.font_size
        }
    }

    pub(super) fn resync_cards(&mut self) {
        self.styled_buffer.ensure_len(&self.raw_lyrics);
        self.measure_renderer.set_font_family(&self.font_family);
        self.has_native_bold = self.measure_renderer.has_native_bold();
        self.has_native_italic = self.measure_renderer.has_native_italic();

        let base_settings = self.base_render_settings();
        let max_w = FrameRenderer::effective_max_width_px(&base_settings) as f32;

        // When automatic sizing is active, group cards using the mode's minimum font size so
        // lines stay naturally phrased before scaling up/down to fit the frame cleanly.
        let measure_px = match self.sizing_mode {
            SizingMode::Custom => self.custom_font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
            SizingMode::AutoCard | SizingMode::UniformSong => crate::renderer::AUTO_CARD_MIN_SIZE,
        };

        self.cards = sort_styled_lyrics_with_fit(
            &self.raw_lyrics,
            self.styled_buffer.styles(),
            &self.sort_settings,
            |candidate, styles| {
                self.measure_renderer
                    .measure_styled_text_px(candidate, styles, measure_px)
                    <= max_w
            },
        );

        if self.sizing_mode == SizingMode::UniformSong {
            self.uniform_font_size = self
                .measure_renderer
                .compute_uniform_song_font_size(&self.cards, &base_settings);
        }

        if self.cards.is_empty() {
            self.active_index = 0;
        } else if self.active_index >= self.cards.len() {
            self.active_index = self.cards.len() - 1;
        }
        self.push_to_ndi();
    }

    pub(super) fn push_to_ndi(&self) {
        let card = if self.blanked {
            None
        } else {
            self.cards.get(self.active_index).cloned()
        };
        self.sender.update(card, self.base_render_settings());
    }

    pub(super) fn step_next(&mut self) {
        if !self.cards.is_empty() && self.active_index + 1 < self.cards.len() {
            self.active_index += 1;
            self.blanked = false;
            self.push_to_ndi();
        }
    }

    pub(super) fn step_prev(&mut self) {
        if self.active_index > 0 {
            self.active_index -= 1;
            self.blanked = false;
            self.push_to_ndi();
        }
    }

    pub(super) fn trigger_search(&mut self, ctx: &egui::Context) {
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

    pub(super) fn clear_search(&mut self) {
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

    fn sync_egui_fonts(&mut self, ctx: &egui::Context) {
        if self.loaded_egui_font == self.font_family {
            return;
        }
        self.loaded_egui_font = self.font_family.clone();

        let mut defs = egui::FontDefinitions::default();
        let prop_fallbacks = defs
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();

        if let Some(set) = FontCatalog::global().resolve_family(&self.font_family) {
            let reg_name = "lyric_regular_data".to_string();
            defs.font_data.insert(
                reg_name.clone(),
                egui::FontData::from_blob(set.regular.bytes.clone(), set.regular.index).into(),
            );

            let mut reg_list = vec![reg_name.clone()];
            reg_list.extend(prop_fallbacks.iter().cloned());
            defs.families
                .insert(egui::FontFamily::Name("lyric_regular".into()), reg_list);

            let bold_name = if let Some(b) = &set.bold {
                let name = "lyric_bold_data".to_string();
                defs.font_data.insert(
                    name.clone(),
                    egui::FontData::from_blob(b.bytes.clone(), b.index).into(),
                );
                name
            } else {
                reg_name.clone()
            };
            let mut bold_list = vec![bold_name.clone()];
            bold_list.extend(prop_fallbacks.iter().cloned());
            defs.families
                .insert(egui::FontFamily::Name("lyric_bold".into()), bold_list);

            let italic_name = if let Some(it) = &set.italic {
                let name = "lyric_italic_data".to_string();
                defs.font_data.insert(
                    name.clone(),
                    egui::FontData::from_blob(it.bytes.clone(), it.index).into(),
                );
                name
            } else {
                reg_name.clone()
            };
            let mut italic_list = vec![italic_name.clone()];
            italic_list.extend(prop_fallbacks.iter().cloned());
            defs.families
                .insert(egui::FontFamily::Name("lyric_italic".into()), italic_list);

            let bi_name = if let Some(bi) = &set.bold_italic {
                let name = "lyric_bold_italic_data".to_string();
                defs.font_data.insert(
                    name.clone(),
                    egui::FontData::from_blob(bi.bytes.clone(), bi.index).into(),
                );
                name
            } else if set.bold.is_some() {
                bold_name
            } else {
                italic_name
            };
            let mut bi_list = vec![bi_name];
            bi_list.extend(prop_fallbacks);
            defs.families
                .insert(egui::FontFamily::Name("lyric_bold_italic".into()), bi_list);
        } else {
            for fam in [
                "lyric_regular",
                "lyric_bold",
                "lyric_italic",
                "lyric_bold_italic",
            ] {
                defs.families
                    .insert(egui::FontFamily::Name(fam.into()), prop_fallbacks.clone());
            }
        }

        ctx.set_fonts(defs);
    }

    pub(super) fn font_family_for_style(style: CharStyle) -> egui::FontFamily {
        let name = match (style.bold, style.italic) {
            (false, false) => "lyric_regular",
            (true, false) => "lyric_bold",
            (false, true) => "lyric_italic",
            (true, true) => "lyric_bold_italic",
        };
        egui::FontFamily::Name(name.into())
    }
}

impl eframe::App for LyricsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.sync_egui_fonts(ui.ctx());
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
            self.render_toolbar(ui);
            ui.add_space(4.0);
            ui.columns(2, |cols| {
                self.render_left_pane(&mut cols[0]);
                self.render_right_pane(&mut cols[1]);
            });
        });
    }
}

fn app_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../../assets/icon-64.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}

/// Launch the egui native window.
pub fn run_gui(initial_lyrics: Option<String>) -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1160.0, 740.0])
            .with_min_inner_size([860.0, 540.0])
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
