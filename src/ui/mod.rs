mod bible_modal;
mod home;
mod preview;
mod queue_drawer;
mod scripture;
mod theme;
mod toast;
mod welcome;
mod worship;

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use arboard::Clipboard;
use eframe::egui::{self, CornerRadius, Margin, Stroke, Vec2};
use iconcore_hugeicons as hi;

use crate::audio::{
    AudioCapture, AudioListener, ChannelMode, DownloadEvent, InputDeviceInfo, ListenerConfig,
    ListenerEvent, ListenerIntent, ListenerModeTag, ModelDownloadHandle,
    first_installed_model, is_model_installed, list_input_devices, start_model_download,
};
use crate::bible::{BibleLibrary, VerseRange};
use crate::config::{BeaconConfig, UiTheme};
use crate::fonts::FontCatalog;
use crate::icons;
use crate::ndi::{NdiSender, NdiStatus};
use crate::queue::{ServiceQueue, SessionLibrary, clean_song_title};
use crate::renderer::{FrameRenderer, MAX_FONT_SIZE, MIN_FONT_SIZE};
use crate::scripture::{
    MatchDecision, ScriptureCandidate, ScriptureEngine, paginate_scripture_card,
};
use crate::search::{SongMatch, search_songs};
use crate::sorter::{SortSettings, StyledCard, sort_styled_lyrics_with_fit};
use crate::style::{CharStyle, SizingMode, StyledBuffer};
use crate::worship::{SongFollower, import_song_file};

use self::theme::BeaconPalette;
use self::toast::{ToastAction, ToastActionTag, ToastKind, ToastManager};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActiveScreen {
    Home,
    Worship,
    Scripture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WorshipInputTab {
    Paste,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QueueDrawerTab {
    Queue,
    Session,
}

pub struct BeaconApp {
    pub(super) config: BeaconConfig,
    pub(super) applied_theme: Option<UiTheme>,
    pub(super) active_screen: ActiveScreen,
    pub(super) show_welcome: bool,
    pub(super) welcome_step: usize,
    pub(super) wizard_mic_test: Option<AudioCapture>,
    pub(super) session_started_at: Instant,

    // Shared services
    pub(super) sender: NdiSender,
    pub(super) active_sender_name: String,
    pub(super) measure_renderer: FrameRenderer,
    pub(super) loaded_egui_font: String,
    pub(super) has_native_bold: bool,
    pub(super) has_native_italic: bool,
    pub(super) clipboard: Option<Clipboard>,
    pub(super) blanked: bool,
    pub(super) toasts: ToastManager,

    // Audio & Whisper
    pub(super) audio_devices: Vec<InputDeviceInfo>,
    pub(super) audio_listener: Option<AudioListener>,
    pub(super) model_download: Option<ModelDownloadHandle>,
    pub(super) start_listen_after_download: bool,
    pub(super) listener_status: String,

    // Worship state
    pub(super) worship_title: String,
    pub(super) raw_lyrics: String,
    pub(super) styled_buffer: StyledBuffer,
    pub(super) editor_selection: Option<(usize, usize)>,
    pub(super) restore_editor_selection: Option<(usize, usize)>,
    pub(super) sort_settings: SortSettings,
    pub(super) worship_cards: Vec<StyledCard>,
    pub(super) worship_active_index: usize,
    pub(super) worship_uniform_font_size: f32,
    pub(super) worship_input_tab: WorshipInputTab,
    pub(super) font_filter: String,
    pub(super) follow_singers_enabled: bool,
    pub(super) song_follower: SongFollower,
    pub(super) last_follow_status: String,

    // Worship web search
    pub(super) search_query: String,
    pub(super) search_query_has_focus: bool,
    pub(super) search_artist: String,
    pub(super) search_title: String,
    pub(super) search_results: Vec<SongMatch>,
    pub(super) search_status: String,
    pub(super) searching: bool,
    pub(super) search_rx: Option<Receiver<Result<Vec<SongMatch>, String>>>,

    // Scripture state
    pub(super) bible_library: BibleLibrary,
    pub(super) scripture_engine: ScriptureEngine,
    pub(super) scripture_query: String,
    pub(super) focus_scripture_search: bool,
    pub(super) scripture_search_results: Vec<ScriptureCandidate>,
    pub(super) scripture_suggestions: Vec<ScriptureCandidate>,
    pub(super) active_scripture_range: Option<VerseRange>,
    pub(super) previous_scripture_range: Option<VerseRange>,
    pub(super) scripture_cards: Vec<StyledCard>,
    pub(super) scripture_page_index: usize,
    pub(super) last_scripture_transcript: String,
    pub(super) last_match_badge: String,
    pub(super) show_bible_modal: bool,
    pub(super) import_bible_id: String,
    pub(super) import_bible_name: String,

    // Service Queue & strictly in-memory Session Library
    pub(super) queue: ServiceQueue,
    pub(super) session_library: SessionLibrary,
    pub(super) show_queue_drawer: bool,
    pub(super) queue_drawer_tab: QueueDrawerTab,
}

impl BeaconApp {
    pub fn new(initial_lyrics: Option<String>) -> Self {
        let mut config = BeaconConfig::load();
        if !is_model_installed(config.whisper_model)
            && let Some(found) = first_installed_model()
        {
            config.whisper_model = found;
        }

        let mut measure_renderer = FrameRenderer::new();
        let default_family = measure_renderer.loaded_family().to_string();
        if config.worship_render.font_family.is_empty() {
            config.worship_render.font_family = default_family.clone();
        }
        if config.scripture_render.font_family.is_empty() {
            config.scripture_render.font_family = default_family;
        }
        let has_native_bold = measure_renderer.has_native_bold();
        let has_native_italic = measure_renderer.has_native_italic();

        let has_initial_lyrics = initial_lyrics.is_some();
        let raw_lyrics = initial_lyrics.unwrap_or_else(|| {
            "Verse 1\nAmazing grace, how sweet the sound\nThat saved a wretch like me\n\nChorus\nI once was lost, but now am found\nWas blind, but now I see\n"
                .to_string()
        });
        let worship_title = clean_song_title("Amazing Grace", &raw_lyrics);
        let styled_buffer = StyledBuffer::new(&raw_lyrics);
        let sort_settings = SortSettings::default();

        let max_w = FrameRenderer::effective_max_width_px(&config.worship_render) as f32;
        let worship_cards = sort_styled_lyrics_with_fit(
            &raw_lyrics,
            styled_buffer.styles(),
            &sort_settings,
            |cand, styles| {
                measure_renderer.measure_styled_text_px(cand, styles, config.worship_render.layout.min_floor()) <= max_w
            },
        );
        let worship_uniform_font_size = measure_renderer
            .compute_uniform_song_font_size(&worship_cards, &config.worship_render);

        let mut song_follower = SongFollower::new();
        song_follower.reindex(&worship_cards);

        let bible_library = BibleLibrary::load(&config.default_translation);
        let scripture_engine = ScriptureEngine::new(&bible_library, config.auto_release_confidence);

        let active_sender_name = config.ndi_sender_name.clone();
        let sender = NdiSender::start_with_name(
            active_sender_name.clone(),
            config.ndi_group.clone(),
            config.worship_render.clone(),
        );

        let audio_devices = list_input_devices().unwrap_or_default();
        let show_welcome = !has_initial_lyrics && !config.onboarding_completed;
        let active_screen = if has_initial_lyrics {
            ActiveScreen::Worship
        } else {
            ActiveScreen::Home
        };

        Self {
            config,
            applied_theme: None,
            active_screen,
            show_welcome,
            welcome_step: 0,
            wizard_mic_test: None,
            session_started_at: Instant::now(),
            sender,
            active_sender_name,
            measure_renderer,
            loaded_egui_font: String::new(),
            has_native_bold,
            has_native_italic,
            clipboard: Clipboard::new().ok(),
            blanked: false,
            toasts: ToastManager::new(),
            audio_devices,
            audio_listener: None,
            model_download: None,
            start_listen_after_download: false,
            listener_status: String::new(),
            worship_title,
            raw_lyrics,
            styled_buffer,
            editor_selection: None,
            restore_editor_selection: None,
            sort_settings,
            worship_cards,
            worship_active_index: 0,
            worship_uniform_font_size,
            worship_input_tab: WorshipInputTab::Paste,
            font_filter: String::new(),
            follow_singers_enabled: false,
            song_follower,
            last_follow_status: String::new(),
            search_query: String::new(),
            search_query_has_focus: false,
            search_artist: String::new(),
            search_title: String::new(),
            search_results: Vec::new(),
            search_status: String::new(),
            searching: false,
            search_rx: None,
            bible_library,
            scripture_engine,
            scripture_query: String::new(),
            focus_scripture_search: false,
            scripture_search_results: Vec::new(),
            scripture_suggestions: Vec::new(),
            active_scripture_range: None,
            previous_scripture_range: None,
            scripture_cards: Vec::new(),
            scripture_page_index: 0,
            last_scripture_transcript: String::new(),
            last_match_badge: String::new(),
            show_bible_modal: false,
            import_bible_id: String::new(),
            import_bible_name: String::new(),
            queue: ServiceQueue::new(),
            session_library: SessionLibrary::new(),
            show_queue_drawer: false,
            queue_drawer_tab: QueueDrawerTab::Queue,
        }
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

    pub(super) fn active_worship_resolved_font_size(&mut self) -> f32 {
        let s = self.config.worship_render.clone();
        if let Some(card) = self.worship_cards.get(self.worship_active_index).cloned() {
            self.measure_renderer.resolve_font_size_for_card(&card, &s)
        } else {
            s.font_size
        }
    }

    pub(super) fn resync_worship_cards(&mut self) {
        self.styled_buffer.ensure_len(&self.raw_lyrics);
        self.measure_renderer
            .set_font_family(&self.config.worship_render.font_family);
        self.has_native_bold = self.measure_renderer.has_native_bold();
        self.has_native_italic = self.measure_renderer.has_native_italic();

        let max_w = FrameRenderer::effective_max_width_px(&self.config.worship_render) as f32;
        let measure_px = match self.config.worship_render.sizing_mode {
            SizingMode::Custom => self.config.worship_render.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
            SizingMode::AutoCard | SizingMode::UniformSong => self.config.worship_render.layout.min_floor(),
        };
        self.worship_cards = sort_styled_lyrics_with_fit(
            &self.raw_lyrics,
            self.styled_buffer.styles(),
            &self.sort_settings,
            |cand, styles| {
                self.measure_renderer
                    .measure_styled_text_px(cand, styles, measure_px)
                    <= max_w
            },
        );
        self.worship_uniform_font_size = self
            .measure_renderer
            .compute_uniform_song_font_size(&self.worship_cards, &self.config.worship_render);
        if self.worship_cards.is_empty() {
            self.worship_active_index = 0;
        } else if self.worship_active_index >= self.worship_cards.len() {
            self.worship_active_index = self.worship_cards.len() - 1;
        }
        self.song_follower.reindex(&self.worship_cards);
        self.sync_listener_intent();
        self.push_current_to_ndi();
    }

    pub(super) fn activate_worship_card(&mut self, idx: usize) {
        if idx >= self.worship_cards.len() {
            return;
        }
        self.worship_active_index = idx;
        self.blanked = false;
        self.session_library
            .record_lyrics(&self.worship_title, &self.raw_lyrics, &self.styled_buffer);
        self.push_current_to_ndi();
    }

    pub(super) fn push_current_to_ndi(&self) {
        match self.active_screen {
            ActiveScreen::Scripture => {
                let card = if self.blanked {
                    None
                } else {
                    self.scripture_cards.get(self.scripture_page_index).cloned()
                };
                self.sender.update(card, self.config.scripture_render.clone());
            }
            _ => {
                let mut rs = self.config.worship_render.clone();
                if rs.sizing_mode == SizingMode::UniformSong {
                    rs.font_size = self.worship_uniform_font_size;
                }
                let card = if self.blanked {
                    None
                } else {
                    self.worship_cards.get(self.worship_active_index).cloned()
                };
                self.sender.update(card, rs);
            }
        }
    }

    pub(super) fn step_next(&mut self) {
        match self.active_screen {
            ActiveScreen::Scripture => {
                if self.scripture_page_index + 1 < self.scripture_cards.len() {
                    self.scripture_page_index += 1;
                    self.blanked = false;
                    self.push_current_to_ndi();
                } else if let Some(curr) = self.active_scripture_range
                    && let Some(tr) = self.bible_library.active_translation()
                    && let Some(next_v) = tr.next_verse(curr.end_ref())
                {
                    self.release_scripture(VerseRange::single(next_v), true, "Next Verse");
                }
            }
            _ => {
                if !self.worship_cards.is_empty()
                    && self.worship_active_index + 1 < self.worship_cards.len()
                {
                    self.activate_worship_card(self.worship_active_index + 1);
                }
            }
        }
    }

    pub(super) fn step_prev(&mut self) {
        match self.active_screen {
            ActiveScreen::Scripture => {
                if self.scripture_page_index > 0 {
                    self.scripture_page_index -= 1;
                    self.blanked = false;
                    self.push_current_to_ndi();
                } else if let Some(curr) = self.active_scripture_range
                    && let Some(tr) = self.bible_library.active_translation()
                    && let Some(prev_v) = tr.prev_verse(curr.start_ref())
                {
                    self.release_scripture(VerseRange::single(prev_v), true, "Prev Verse");
                }
            }
            _ => {
                if self.worship_active_index > 0 {
                    self.activate_worship_card(self.worship_active_index - 1);
                }
            }
        }
    }

    pub(super) fn release_scripture(&mut self, range: VerseRange, manual: bool, badge: &str) {
        let Some(text) = self.bible_library.get_range_text(range, None) else {
            return;
        };
        let tid = self.bible_library.output_translation_id.clone();
        let citation = range.format_with_translation(&tid);
        let cards = paginate_scripture_card(
            &mut self.measure_renderer,
            &text,
            &citation,
            &self.config.scripture_render,
        );
        if cards.is_empty() {
            return;
        }
        self.previous_scripture_range = self.active_scripture_range;
        self.active_scripture_range = Some(range);
        self.scripture_cards = cards;
        self.scripture_page_index = 0;
        self.blanked = false;
        self.scripture_engine.record_released(range);
        self.session_library.record_scripture(range, &tid, &text);
        self.last_match_badge = badge.to_string();
        self.push_current_to_ndi();

        let action = if !manual && self.previous_scripture_range.is_some() {
            Some(ToastAction {
                label: "Undo".into(),
                tag: ToastActionTag::UndoScriptureRelease,
            })
        } else {
            None
        };
        if !manual {
            self.toasts.push(
                ToastKind::Success,
                format!("Released {citation}"),
                Some(badge.to_string()),
                Some(4200),
                action,
            );
        }
    }

    pub(super) fn refresh_active_scripture_cards(&mut self) {
        if let Some(range) = self.active_scripture_range
            && let Some(text) = self.bible_library.get_range_text(range, None)
        {
            let citation = range.format_with_translation(&self.bible_library.output_translation_id);
            self.scripture_cards = paginate_scripture_card(
                &mut self.measure_renderer,
                &text,
                &citation,
                &self.config.scripture_render,
            );
            if self.scripture_page_index >= self.scripture_cards.len() {
                self.scripture_page_index = 0;
            }
            if self.active_screen == ActiveScreen::Scripture {
                self.push_current_to_ndi();
            }
        }
    }

    pub(super) fn set_output_translation(&mut self, id: &str) {
        if self.bible_library.set_output_translation(id) {
            self.config.default_translation = self.bible_library.output_translation_id.clone();
            let _ = self.config.save();
            self.refresh_active_scripture_cards();
            if !self.scripture_query.trim().is_empty() {
                self.scripture_search_results = self
                    .scripture_engine
                    .manual_search(&self.scripture_query, &self.bible_library);
            }
            self.toasts.info("Output translation changed", Some(self.bible_library.output_translation_id.clone()));
        }
    }

    pub(super) fn restart_ndi_sender_if_name_changed(&mut self) {
        let wanted = self.config.ndi_sender_name.trim().to_string();
        if wanted.is_empty() || wanted == self.active_sender_name {
            return;
        }
        self.active_sender_name = wanted.clone();
        self.sender = NdiSender::start_with_name(
            wanted,
            self.config.ndi_group.clone(),
            self.config.worship_render.clone(),
        );
        self.push_current_to_ndi();
    }

    pub(super) fn prompt_import_song_file(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Song Files", &["txt", "cho", "crd", "chopro", "sng", "pro", "pro6", "pro5"])
            .pick_file()
        {
            match import_song_file(&path) {
                Ok((title, lyrics)) => {
                    let def = self.styled_buffer.default_style();
                    self.worship_title = title.clone();
                    self.raw_lyrics = lyrics;
                    self.styled_buffer.reset(&self.raw_lyrics, def);
                    self.worship_active_index = 0;
                    self.blanked = false;
                    self.resync_worship_cards();
                    self.toasts.success("Imported song", Some(title));
                }
                Err(e) => {
                    self.toasts.error("Song import failed", Some(e));
                }
            }
        }
    }

    pub(super) fn refresh_audio_devices(&mut self) {
        if let Ok(devs) = list_input_devices() {
            self.audio_devices = devs;
        }
    }

    pub(super) fn current_listener_intent(&self) -> ListenerIntent {
        match self.active_screen {
            ActiveScreen::Scripture => ListenerIntent::ScriptureListen,
            ActiveScreen::Worship if self.follow_singers_enabled => ListenerIntent::SongFollow {
                initial_prompt: self
                    .song_follower
                    .build_initial_prompt(&self.worship_title, &self.worship_cards),
            },
            _ => ListenerIntent::SongDiscovery,
        }
    }

    pub(super) fn sync_listener_intent(&self) {
        if let Some(listener) = &self.audio_listener {
            listener.set_intent(self.current_listener_intent());
        }
    }

    pub(super) fn start_listener(&mut self, ctx: &egui::Context) {
        if self.audio_listener.is_some() {
            self.sync_listener_intent();
            return;
        }
        if !is_model_installed(self.config.whisper_model) {
            if let Some(found) = first_installed_model() {
                self.config.whisper_model = found;
            } else {
                self.start_listen_after_download = true;
                self.begin_model_download(ctx);
                self.toasts.info(
                    "Downloading Whisper model…",
                    Some("Will start listening automatically once ready.".into()),
                );
                return;
            }
        }

        let ctx_clone = ctx.clone();
        let wakeup: Arc<dyn Fn() + Send + Sync> = Arc::new(move || ctx_clone.request_repaint());
        let cfg = ListenerConfig {
            device_id: self.config.audio_device_id.clone(),
            channel_mode: self.config.audio_channel_mode,
            model_kind: self.config.whisper_model,
            initial_intent: self.current_listener_intent(),
        };
        match AudioListener::start(cfg, wakeup) {
            Ok(listener) => {
                self.audio_listener = Some(listener);
                self.listener_status = "Starting mic…".into();
            }
            Err(e) => {
                self.toasts.error("Audio listener error", Some(e));
            }
        }
    }

    pub(super) fn stop_listener(&mut self) {
        if let Some(mut listener) = self.audio_listener.take() {
            listener.stop();
        }
        self.listener_status = "Stopped".into();
    }

    pub(super) fn begin_model_download(&mut self, ctx: &egui::Context) {
        if self.model_download.is_some() {
            return;
        }
        let ctx_clone = ctx.clone();
        let wakeup: Arc<dyn Fn() + Send + Sync> = Arc::new(move || ctx_clone.request_repaint());
        self.model_download = Some(start_model_download(self.config.whisper_model, wakeup));
    }

    pub(super) fn trigger_search(&mut self, ctx: &egui::Context) {
        if self.searching {
            return;
        }
        let q = self.search_query.clone();
        let a = self.search_artist.clone();
        let t = self.search_title.clone();
        if q.trim().is_empty() && a.trim().is_empty() && t.trim().is_empty() {
            self.search_status = "Enter a query, artist, or title.".into();
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.search_rx = Some(rx);
        self.searching = true;
        self.search_status = "Searching LRCLIB…".into();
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
        let Some(rx) = &self.search_rx else { return };
        match rx.try_recv() {
            Ok(Ok(matches)) => {
                self.searching = false;
                self.search_rx = None;
                self.search_status = format!("{} match(es) found.", matches.len());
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
            }
        }
    }

    fn poll_model_download(&mut self, ctx: &egui::Context) {
        let Some(handle) = &self.model_download else { return };
        if let Some(DownloadEvent::Finished(res)) = handle.try_recv() {
            let kind = handle.kind;
            self.model_download = None;
            match res {
                Ok(_) => {
                    self.config.whisper_model = kind;
                    let _ = self.config.save();
                    self.toasts.success(
                        format!("{} model ready", kind.short_name()),
                        Some("Offline speech recognition enabled.".into()),
                    );
                    if self.start_listen_after_download {
                        self.start_listen_after_download = false;
                        self.start_listener(ctx);
                    }
                }
                Err(e) => {
                    self.start_listen_after_download = false;
                    self.toasts.error("Model download failed", Some(e));
                }
            }
        }
    }

    fn poll_audio_listener(&mut self) {
        let mut events = Vec::new();
        if let Some(listener) = &self.audio_listener {
            while let Some(ev) = listener.try_recv() {
                events.push(ev);
            }
        }
        let now = Instant::now();
        for ev in events {
            match ev {
                ListenerEvent::Ready { device_name, model, .. } => {
                    self.listener_status = format!("{device_name} ({})", model.short_name());
                    self.toasts.info("Listening live", Some(device_name));
                }
                ListenerEvent::LiveTranscript { text, mode } => match mode {
                    ListenerModeTag::ScriptureListen => {
                        self.last_scripture_transcript = text.clone();
                        let dec = self.scripture_engine.evaluate_transcript(
                            &text,
                            &self.bible_library,
                            now,
                        );
                        match dec {
                            MatchDecision::AutoRelease { primary, runners_up } => {
                                let mut list = vec![primary.clone()];
                                list.extend(runners_up);
                                self.scripture_suggestions = list;
                                if self.config.auto_release_scripture {
                                    let badge = format!(
                                        "Auto · {} ({}%)",
                                        primary.reason.label(),
                                        (primary.confidence * 100.0).round() as u32
                                    );
                                    self.release_scripture(primary.range, false, &badge);
                                } else {
                                    self.last_match_badge = format!(
                                        "Ready · {}%",
                                        (primary.confidence * 100.0).round() as u32
                                    );
                                }
                            }
                            MatchDecision::SuggestOnly { candidates } => {
                                self.scripture_suggestions = candidates;
                                self.last_match_badge = "Suggestions held".into();
                            }
                            MatchDecision::NoMatch => {}
                        }
                    }
                    ListenerModeTag::SongFollow => {
                        if self.follow_singers_enabled
                            && let Some(m) = self.song_follower.match_transcript(
                                &text,
                                self.worship_active_index,
                                now,
                            )
                        {
                            self.last_follow_status = format!(
                                "Matched card {} ({}%)",
                                m.target_index + 1,
                                (m.confidence * 100.0).round() as u32
                            );
                            self.activate_worship_card(m.target_index);
                        }
                    }
                    ListenerModeTag::SongDiscovery => {}
                },
                ListenerEvent::Transcript(text) => {
                    if !self.search_query_has_focus {
                        self.search_query = text;
                    }
                }
                ListenerEvent::Searching(q) => {
                    self.searching = true;
                    self.search_status = format!("Auto-searching \"{q}\"…");
                }
                ListenerEvent::Matches { query, matches } => {
                    self.searching = false;
                    self.search_status = format!("{} match(es) for \"{query}\".", matches.len());
                    if !matches.is_empty() {
                        self.search_results = matches;
                    }
                }
                ListenerEvent::SearchError { error, .. } => {
                    self.searching = false;
                    self.search_status = error;
                }
                ListenerEvent::Status(s) => {
                    self.listener_status = s;
                }
                ListenerEvent::Error(e) => {
                    self.toasts.error("Audio error", Some(e));
                    self.stop_listener();
                }
            }
        }
    }

    fn sync_egui_fonts(&mut self, ctx: &egui::Context) {
        let target = self.config.worship_render.font_family.clone();
        if self.loaded_egui_font == target {
            return;
        }
        self.loaded_egui_font = target.clone();

        let mut defs = egui::FontDefinitions::default();
        let prop_fallbacks = defs
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();

        // Keep system UI fonts crisp in Proportional; isolate NDI lyric fonts in `lyric_*`.
        if let Some(set) = FontCatalog::global().resolve_family(&target) {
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
                let n = "lyric_bold_data".to_string();
                defs.font_data.insert(
                    n.clone(),
                    egui::FontData::from_blob(b.bytes.clone(), b.index).into(),
                );
                n
            } else {
                reg_name.clone()
            };
            let mut bold_list = vec![bold_name.clone()];
            bold_list.extend(prop_fallbacks.iter().cloned());
            defs.families
                .insert(egui::FontFamily::Name("lyric_bold".into()), bold_list);

            let italic_name = if let Some(it) = &set.italic {
                let n = "lyric_italic_data".to_string();
                defs.font_data.insert(
                    n.clone(),
                    egui::FontData::from_blob(it.bytes.clone(), it.index).into(),
                );
                n
            } else {
                reg_name.clone()
            };
            let mut italic_list = vec![italic_name.clone()];
            italic_list.extend(prop_fallbacks.iter().cloned());
            defs.families
                .insert(egui::FontFamily::Name("lyric_italic".into()), italic_list);

            let bi_name = if let Some(bi) = &set.bold_italic {
                let n = "lyric_bold_italic_data".to_string();
                defs.font_data.insert(
                    n.clone(),
                    egui::FontData::from_blob(bi.bytes.clone(), bi.index).into(),
                );
                n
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
            for fam in ["lyric_regular", "lyric_bold", "lyric_italic", "lyric_bold_italic"] {
                defs.families
                    .insert(egui::FontFamily::Name(fam.into()), prop_fallbacks.clone());
            }
        }
        ctx.set_fonts(defs);
    }

    fn render_persistent_top_bar(&mut self, ui: &mut egui::Ui, p: &BeaconPalette) {
        let bar_avail_w = ui.available_width().max(1.0);
        let is_wide = bar_avail_w >= 980.0;
        let show_wordmark = bar_avail_w >= 840.0;

        egui::Frame::new()
            .fill(p.surface)
            .stroke(Stroke::new(1.0, p.hairline))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(1.0));
                if is_wide {
                    ui.horizontal(|ui| {
                        self.render_top_bar_nav(ui, p, show_wordmark);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.render_top_bar_status_and_actions(ui, p, true);
                        });
                    });
                } else {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.horizontal_wrapped(|ui| {
                            self.render_top_bar_nav(ui, p, show_wordmark);
                        });
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            self.render_top_bar_status_and_actions(ui, p, false);
                        });
                    });
                }
            });
    }

    fn render_top_bar_nav(&mut self, ui: &mut egui::Ui, p: &BeaconPalette, show_wordmark: bool) {
        // Clickable Orange Beacon brand mark
        let mark_w = if show_wordmark { 92.0 } else { 30.0 };
        let (brand_rect, brand_resp) =
            ui.allocate_exact_size(Vec2::new(mark_w, 28.0), egui::Sense::click());
        if ui.is_rect_visible(brand_rect) {
            let icon_box = egui::Rect::from_min_size(
                egui::pos2(brand_rect.left(), brand_rect.center().y - 13.0),
                Vec2::splat(26.0),
            );
            let tile_fill = if brand_resp.hovered() {
                p.accent_hover
            } else {
                p.accent
            };
            ui.painter()
                .rect_filled(icon_box, CornerRadius::same(7), tile_fill);
            icons::paint_icon(
                ui.painter(),
                icon_box.shrink(5.5),
                &hi::HOME_01,
                egui::Color32::WHITE,
            );
            if show_wordmark {
                ui.painter().text(
                    egui::pos2(icon_box.right() + 8.0, brand_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Beacon",
                    egui::FontId::proportional(14.5),
                    p.text_primary,
                );
            }
        }
        if brand_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Home launchpad (⌘0)")
            .clicked()
        {
            self.active_screen = ActiveScreen::Home;
            self.show_welcome = false;
            self.sync_listener_intent();
        }

        let mut screen_id = match self.active_screen {
            ActiveScreen::Home => 0u8,
            ActiveScreen::Worship => 1u8,
            ActiveScreen::Scripture => 2u8,
        };
        if theme::accent_segmented_control(
            ui,
            "top_nav_seg",
            p,
            &mut screen_id,
            &[(0, "Home"), (1, "Worship"), (2, "Scripture")],
        ) {
            self.active_screen = match screen_id {
                1 => ActiveScreen::Worship,
                2 => ActiveScreen::Scripture,
                _ => ActiveScreen::Home,
            };
            self.show_welcome = false;
            self.sync_listener_intent();
            self.push_current_to_ndi();
        }

        let q_count = self.queue.len() + self.session_library.total_count();
        let q_lbl = if q_count > 0 {
            format!("Queue ({q_count})")
        } else {
            "Queue".to_string()
        };
        if icons::icon_selectable(ui, self.show_queue_drawer, &hi::LIST_CHECKS, &q_lbl)
            .on_hover_text("Toggle Service Queue & Session Library")
            .clicked()
        {
            self.show_queue_drawer = !self.show_queue_drawer;
        }
    }

    fn render_top_bar_status_and_actions(
        &mut self,
        ui: &mut egui::Ui,
        p: &BeaconPalette,
        rtl: bool,
    ) {
        let draw_settings = |app: &mut Self, ui: &mut egui::Ui| {
            if icons::icon_toggle(ui, false, &hi::SETTINGS_02, "Open Setup Wizard").clicked() {
                app.open_welcome_wizard();
            }
        };
        let draw_theme = |app: &mut Self, ui: &mut egui::Ui| {
            let is_dark = app.config.ui_theme == UiTheme::DarkStudio;
            if icons::icon_toggle(
                ui,
                false,
                if is_dark { &hi::SUN_01 } else { &hi::MOON_01 },
                "Toggle Dark Studio / Light Glass theme",
            )
            .clicked()
            {
                app.config.ui_theme = if is_dark {
                    UiTheme::LightGlass
                } else {
                    UiTheme::DarkStudio
                };
                theme::apply_theme(ui.ctx(), app.config.ui_theme);
                app.applied_theme = Some(app.config.ui_theme);
                let _ = app.config.save();
            }
        };
        let draw_blank = |app: &mut Self, ui: &mut egui::Ui| {
            let resp = if app.blanked {
                theme::danger_button(ui, p, Some(&hi::VIEW_OFF), "BLANKED", 86.0)
            } else {
                theme::secondary_button(ui, p, Some(&hi::VIEW), "Blank")
            };
            if resp.on_hover_text("Blank NDI output (Esc)").clicked() {
                app.toggle_blank();
            }
        };
        let draw_ndi = |app: &mut Self, ui: &mut egui::Ui| {
            let tally = app.sender.tally();
            match app.sender.status() {
                NdiStatus::Active { sender_name, .. } => {
                    let (txt, dot, bg) = if tally && !app.blanked {
                        (format!("ON AIR · {sender_name}"), p.danger, p.danger_soft)
                    } else {
                        ("NDI Ready".to_string(), p.success, p.success_soft)
                    };
                    theme::status_pill(ui, dot, &txt, bg, p.text_primary);
                }
                NdiStatus::NoNdi { .. } => {
                    theme::status_pill(ui, p.warning, "No NDI", p.warning_soft, p.text_primary);
                }
            }
        };
        let draw_audio = |app: &mut Self, ui: &mut egui::Ui| {
            let listening = app.audio_listener.is_some();
            let level = app.audio_listener.as_ref().map(|l| l.level()).unwrap_or(0.0);
            let ch_lbl = app.config.audio_channel_mode.label();
            if rtl {
                egui::ComboBox::from_id_salt("top_ch_combo")
                    .width(56.0)
                    .selected_text(ch_lbl)
                    .show_ui(ui, |ui| {
                        for &m in ChannelMode::ALL {
                            if ui
                                .selectable_value(&mut app.config.audio_channel_mode, m, m.label())
                                .changed()
                            {
                                let _ = app.config.save();
                            }
                        }
                    });
                let listen_resp = if listening {
                    theme::primary_button(ui, p, Some(&hi::MIC_01), "Listening", 92.0)
                } else {
                    theme::secondary_button(ui, p, Some(&hi::MIC_OFF_01), "Listen")
                };
                if listen_resp
                    .on_hover_text("Toggle offline Whisper microphone listener")
                    .clicked()
                {
                    if listening {
                        app.stop_listener();
                    } else {
                        app.sync_listener_intent();
                        app.start_listener(ui.ctx());
                    }
                }
                welcome::paint_vu_bar(ui, p, level, listening, 54.0);
            } else {
                welcome::paint_vu_bar(ui, p, level, listening, 54.0);
                let listen_resp = if listening {
                    theme::primary_button(ui, p, Some(&hi::MIC_01), "Listening", 92.0)
                } else {
                    theme::secondary_button(ui, p, Some(&hi::MIC_OFF_01), "Listen")
                };
                if listen_resp
                    .on_hover_text("Toggle offline Whisper microphone listener")
                    .clicked()
                {
                    if listening {
                        app.stop_listener();
                    } else {
                        app.sync_listener_intent();
                        app.start_listener(ui.ctx());
                    }
                }
                egui::ComboBox::from_id_salt("top_ch_combo")
                    .width(56.0)
                    .selected_text(ch_lbl)
                    .show_ui(ui, |ui| {
                        for &m in ChannelMode::ALL {
                            if ui
                                .selectable_value(&mut app.config.audio_channel_mode, m, m.label())
                                .changed()
                            {
                                let _ = app.config.save();
                            }
                        }
                    });
            }
        };

        if rtl {
            draw_settings(self, ui);
            draw_theme(self, ui);
            draw_blank(self, ui);
            draw_ndi(self, ui);
            ui.separator();
            draw_audio(self, ui);
        } else {
            draw_audio(self, ui);
            ui.separator();
            draw_ndi(self, ui);
            draw_blank(self, ui);
            draw_theme(self, ui);
            draw_settings(self, ui);
        }
    }

    fn toggle_blank(&mut self) {
        self.blanked = !self.blanked;
        self.push_current_to_ndi();
        if self.blanked {
            self.toasts.push(
                ToastKind::Warning,
                "Output Blanked",
                Some("NDI frame cleared safely.".into()),
                Some(4000),
                Some(ToastAction {
                    label: "Restore".into(),
                    tag: ToastActionTag::RestoreBlank,
                }),
            );
        } else {
            self.toasts.info("Output restored", None);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.show_welcome {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let (cmd0, cmd1, cmd2, cmdk, esc, space, right, left) = ctx.input(|i| {
            let cmd = i.modifiers.command || i.modifiers.ctrl;
            (
                cmd && i.key_pressed(egui::Key::Num0),
                cmd && i.key_pressed(egui::Key::Num1),
                cmd && i.key_pressed(egui::Key::Num2),
                cmd && i.key_pressed(egui::Key::K),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::ArrowLeft),
            )
        });

        if cmd0 {
            self.active_screen = ActiveScreen::Home;
            self.sync_listener_intent();
        } else if cmd1 {
            self.active_screen = ActiveScreen::Worship;
            self.sync_listener_intent();
            self.push_current_to_ndi();
        } else if cmd2 {
            self.active_screen = ActiveScreen::Scripture;
            self.sync_listener_intent();
            self.push_current_to_ndi();
        } else if cmdk {
            if self.active_screen == ActiveScreen::Scripture {
                self.focus_scripture_search = true;
            } else {
                self.active_screen = ActiveScreen::Worship;
                self.config.worship_view_mode = crate::config::WorshipViewMode::Edit;
                self.worship_input_tab = WorshipInputTab::Search;
            }
        } else if esc && !typing {
            self.toggle_blank();
        } else if !typing {
            if space || right {
                self.step_next();
            } else if left {
                self.step_prev();
            }
        }
    }

    fn handle_toast_actions(&mut self, actions: Vec<ToastActionTag>) {
        for tag in actions {
            match tag {
                ToastActionTag::RestoreBlank => {
                    self.blanked = false;
                    self.push_current_to_ndi();
                }
                ToastActionTag::UndoScriptureRelease => {
                    if let Some(prev) = self.previous_scripture_range.take() {
                        self.release_scripture(prev, true, "Undone");
                    }
                }
                ToastActionTag::OpenSetup => {
                    self.open_welcome_wizard();
                }
                ToastActionTag::OpenQueue => {
                    self.show_queue_drawer = true;
                }
                ToastActionTag::Dismiss => {}
            }
        }
    }
}

impl eframe::App for BeaconApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.applied_theme != Some(self.config.ui_theme) {
            theme::apply_theme(&ctx, self.config.ui_theme);
            self.applied_theme = Some(self.config.ui_theme);
        }
        self.sync_egui_fonts(&ctx);
        self.poll_search();
        self.poll_model_download(&ctx);
        self.poll_audio_listener();
        self.handle_shortcuts(&ctx);

        let p = BeaconPalette::for_theme(self.config.ui_theme);

        // Gentle repaint cadence for clocks, VU meters, and NDI tally
        if self.audio_listener.is_some()
            || self.model_download.is_some()
            || self.wizard_mic_test.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        let mut viewport_w = 1280.0f32;
        if self.show_welcome {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(p.canvas))
                .show(ui, |ui| {
                    viewport_w = ui.available_width().max(1.0);
                    self.render_welcome_wizard(ui, &p);
                });
        } else {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(p.canvas).inner_margin(Margin::same(12)))
                .show(ui, |ui| {
                    self.render_persistent_top_bar(ui, &p);
                    ui.add_space(10.0);

                    let avail_w = ui.available_width().max(1.0);
                    let body_h = ui.available_height().max(1.0);
                    viewport_w = avail_w;

                    if !self.show_queue_drawer {
                        match self.active_screen {
                            ActiveScreen::Home => self.render_home(ui, &p),
                            ActiveScreen::Worship => self.render_worship_workspace(ui, &p),
                            ActiveScreen::Scripture => self.render_scripture_workspace(ui, &p),
                        }
                    } else if avail_w >= 860.0 {
                        let gap = 10.0;
                        let drawer_w = (avail_w * 0.27).clamp(270.0, 320.0);
                        let main_w = (avail_w - drawer_w - gap).max(400.0);

                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.allocate_ui_with_layout(
                                Vec2::new(main_w, body_h),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(main_w);
                                    ui.set_min_height(body_h);
                                    match self.active_screen {
                                        ActiveScreen::Home => self.render_home(ui, &p),
                                        ActiveScreen::Worship => {
                                            self.render_worship_workspace(ui, &p)
                                        }
                                        ActiveScreen::Scripture => {
                                            self.render_scripture_workspace(ui, &p)
                                        }
                                    }
                                },
                            );
                            ui.add_space(gap);
                            ui.allocate_ui_with_layout(
                                Vec2::new(drawer_w, body_h),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(drawer_w);
                                    ui.set_min_height(body_h);
                                    egui::Frame::new()
                                        .fill(p.surface)
                                        .stroke(Stroke::new(1.0, p.hairline))
                                        .corner_radius(CornerRadius::same(12))
                                        .inner_margin(Margin::same(12))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width().max(1.0));
                                            ui.set_min_height((body_h - 24.0).max(1.0));
                                            self.render_queue_drawer(ui, &p);
                                        });
                                },
                            );
                        });
                    } else {
                        match self.active_screen {
                            ActiveScreen::Home => self.render_home(ui, &p),
                            ActiveScreen::Worship => self.render_worship_workspace(ui, &p),
                            ActiveScreen::Scripture => self.render_scripture_workspace(ui, &p),
                        }
                        let mut open = self.show_queue_drawer;
                        let win_w = (avail_w - 28.0).clamp(280.0, 360.0);
                        egui::Window::new("Service Queue & Session")
                            .open(&mut open)
                            .collapsible(false)
                            .resizable(false)
                            .fixed_size(Vec2::new(win_w, (body_h - 24.0).clamp(240.0, 520.0)))
                            .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-12.0, 72.0))
                            .show(&ctx, |ui| {
                                ui.set_width(ui.available_width().max(1.0));
                                self.render_queue_drawer(ui, &p);
                            });
                        if !open {
                            self.show_queue_drawer = false;
                        }
                    }
                });
        }

        self.render_bible_modal(&ctx, &p, viewport_w);
        let actions = self.toasts.render(&ctx, &p);
        self.handle_toast_actions(actions);
    }
}

fn app_icon() -> egui::IconData {
    egui::IconData {
        rgba: include_bytes!("../../assets/icon-64.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}

/// Launch the Beacon native desktop window.
pub fn run_gui(initial_lyrics: Option<String>) -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([720.0, 520.0])
            .with_icon(app_icon())
            .with_title("Beacon"),
        ..Default::default()
    };
    eframe::run_native(
        "Beacon",
        options,
        Box::new(move |_cc| Ok(Box::new(BeaconApp::new(initial_lyrics)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WorshipViewMode;

    fn render_frame(app: &mut BeaconApp, ctx: &egui::Context, width: f32, height: f32) -> egui::FullOutput {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(width, height),
            )),
            ..Default::default()
        };
        let p = BeaconPalette::for_theme(app.config.ui_theme);
        let mut out = ctx.run_ui(raw, |ui| {
            if app.applied_theme != Some(app.config.ui_theme) {
                theme::apply_theme(ctx, app.config.ui_theme);
                app.applied_theme = Some(app.config.ui_theme);
            }
            app.sync_egui_fonts(ctx);
            let mut viewport_w = width;
            if app.show_welcome {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(p.canvas))
                    .show(ui, |ui| {
                        viewport_w = ui.available_width().max(1.0);
                        app.render_welcome_wizard(ui, &p);
                    });
            } else {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(p.canvas).inner_margin(Margin::same(12)))
                    .show(ui, |ui| {
                        app.render_persistent_top_bar(ui, &p);
                        ui.add_space(10.0);
                        let avail_w = ui.available_width().max(1.0);
                        let body_h = ui.available_height().max(1.0);
                        viewport_w = avail_w;

                        if !app.show_queue_drawer {
                            match app.active_screen {
                                ActiveScreen::Home => app.render_home(ui, &p),
                                ActiveScreen::Worship => app.render_worship_workspace(ui, &p),
                                ActiveScreen::Scripture => app.render_scripture_workspace(ui, &p),
                            }
                        } else if avail_w >= 860.0 {
                            let gap = 10.0;
                            let drawer_w = (avail_w * 0.27).clamp(270.0, 320.0);
                            let main_w = (avail_w - drawer_w - gap).max(400.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.allocate_ui_with_layout(
                                    Vec2::new(main_w, body_h),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(main_w);
                                        ui.set_min_height(body_h);
                                        match app.active_screen {
                                            ActiveScreen::Home => app.render_home(ui, &p),
                                            ActiveScreen::Worship => {
                                                app.render_worship_workspace(ui, &p)
                                            }
                                            ActiveScreen::Scripture => {
                                                app.render_scripture_workspace(ui, &p)
                                            }
                                        }
                                    },
                                );
                                ui.add_space(gap);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(drawer_w, body_h),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(drawer_w);
                                        ui.set_min_height(body_h);
                                        egui::Frame::new()
                                            .fill(p.surface)
                                            .stroke(Stroke::new(1.0, p.hairline))
                                            .corner_radius(CornerRadius::same(12))
                                            .inner_margin(Margin::same(12))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width().max(1.0));
                                                ui.set_min_height((body_h - 24.0).max(1.0));
                                                app.render_queue_drawer(ui, &p);
                                            });
                                    },
                                );
                            });
                        } else {
                            match app.active_screen {
                                ActiveScreen::Home => app.render_home(ui, &p),
                                ActiveScreen::Worship => app.render_worship_workspace(ui, &p),
                                ActiveScreen::Scripture => app.render_scripture_workspace(ui, &p),
                            }
                            let mut open = app.show_queue_drawer;
                            let win_w = (avail_w - 28.0).clamp(280.0, 360.0);
                            egui::Window::new("Service Queue & Session")
                                .open(&mut open)
                                .collapsible(false)
                                .resizable(false)
                                .fixed_size(Vec2::new(win_w, (body_h - 24.0).clamp(240.0, 520.0)))
                                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-12.0, 72.0))
                                .show(ctx, |ui| {
                                    ui.set_width(ui.available_width().max(1.0));
                                    app.render_queue_drawer(ui, &p);
                                });
                            app.show_queue_drawer = open;
                        }
                    });
            }
            app.render_bible_modal(ctx, &p, viewport_w);
        });
        out.textures_delta.clear();
        out
    }

    fn count_visible_text_shapes(out: &egui::FullOutput, width: f32, height: f32) -> (usize, f32) {
        let mut count = 0usize;
        let mut max_y = 0.0f32;
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, height));
        for clipped in &out.shapes {
            if let egui::epaint::Shape::Text(t) = &clipped.shape {
                let pos = t.pos;
                if viewport.contains(pos) && !t.galley.text().is_empty() {
                    count += 1;
                    max_y = max_y.max(pos.y);
                }
            }
        }
        (count, max_y)
    }

    fn has_text_within_width(out: &egui::FullOutput, needle: &str, width: f32) -> bool {
        out.shapes.iter().any(|cs| {
            if let egui::epaint::Shape::Text(t) = &cs.shape {
                t.pos.x >= -1.0
                    && t.pos.x <= width
                    && t.pos.y >= -1.0
                    && t.galley.text().contains(needle)
            } else {
                false
            }
        })
    }

    fn has_text(out: &egui::FullOutput, needle: &str, width: f32, height: f32) -> bool {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, height));
        out.shapes.iter().any(|cs| {
            if let egui::epaint::Shape::Text(t) = &cs.shape {
                viewport.contains(t.pos) && t.galley.text().contains(needle)
            } else {
                false
            }
        })
    }

    #[test]
    fn all_screens_render_visibly_across_responsive_viewports() {
        let mut app = BeaconApp::new(Some(
            "Verse 1\nAmazing grace, how sweet the sound\nThat saved a wretch like me\n\nChorus\nI once was lost, but now am found\nWas blind, but now I see\n"
                .to_string(),
        ));
        let ctx = egui::Context::default();
        let viewports = [(1440.0f32, 900.0f32), (1024.0, 720.0), (740.0, 560.0)];

        for &(w, h) in &viewports {
            // 1. Onboarding wizard: all 4 steps
            app.show_welcome = true;
            for step in 0..=3 {
                app.welcome_step = step;
                let out = render_frame(&mut app, &ctx, w, h);
                let (txt_count, max_y) = count_visible_text_shapes(&out, w, h);
                assert!(
                    out.shapes.len() > 20 && txt_count >= 6 && max_y > 220.0,
                    "Onboarding step {step} at {w}x{h} looked sparse/empty: shapes={}, texts={txt_count}, max_y={max_y}",
                    out.shapes.len()
                );
                assert!(
                    has_text(&out, "Welcome to Beacon", w, h),
                    "Onboarding step {step} missing title at {w}x{h}"
                );
            }

            // 2. Home / Welcome launchpad
            app.show_welcome = false;
            app.active_screen = ActiveScreen::Home;
            app.show_queue_drawer = false;
            let out = render_frame(&mut app, &ctx, w, h);
            let (txt_count, max_y) = count_visible_text_shapes(&out, w, h);
            assert!(
                out.shapes.len() > 25 && txt_count >= 10 && max_y > 300.0,
                "Home screen at {w}x{h} looked sparse/empty: shapes={}, texts={txt_count}, max_y={max_y}",
                out.shapes.len()
            );
            assert!(
                has_text(&out, "Worship Lyrics", w, h),
                "Home missing Worship Lyrics card at {w}x{h}"
            );
            // Below 680px inner width cards stack vertically inside the ScrollArea;
            // Scripture Release sits below y=560 when un-scrolled, so verify it on tall/wide frames.
            if w >= 860.0 || h >= 880.0 {
                assert!(
                    has_text(&out, "Scripture Release", w, h),
                    "Home missing Scripture Release card above fold at {w}x{h}"
                );
            }
            // Verify compact Home cards also stack cleanly with no horizontal overflow when tall.
            if w < 860.0 {
                let tall_out = render_frame(&mut app, &ctx, w, 960.0);
                assert!(
                    has_text_within_width(&tall_out, "Scripture Release", w),
                    "Stacked Home Scripture Release card overflowed horizontally or missing at {w}x960"
                );
            }

            // 3. Worship: Grid, Table, Edit (Paste & Search)
            app.active_screen = ActiveScreen::Worship;
            for mode in [WorshipViewMode::Grid, WorshipViewMode::Table, WorshipViewMode::Edit] {
                app.config.worship_view_mode = mode;
                app.worship_input_tab = WorshipInputTab::Paste;
                let out = render_frame(&mut app, &ctx, w, h);
                let (txt_count, _) = count_visible_text_shapes(&out, w, h);
                assert!(
                    out.shapes.len() > 20 && txt_count >= 6,
                    "Worship {mode:?} at {w}x{h} failed: shapes={}, texts={txt_count}",
                    out.shapes.len()
                );
            }
            app.config.worship_view_mode = WorshipViewMode::Edit;
            app.worship_input_tab = WorshipInputTab::Search;
            let out = render_frame(&mut app, &ctx, w, h);
            assert!(out.shapes.len() > 20, "Worship Search at {w}x{h} empty");

            // 4. Scripture workspace + Bible modal
            app.active_screen = ActiveScreen::Scripture;
            let out = render_frame(&mut app, &ctx, w, h);
            assert!(
                has_text(&out, "Manual Lookup", w, h),
                "Scripture missing Manual Lookup at {w}x{h}"
            );
            app.show_bible_modal = true;
            let out = render_frame(&mut app, &ctx, w, h);
            assert!(out.shapes.len() > 30, "Bible modal at {w}x{h} empty");
            app.show_bible_modal = false;

            // 5. Queue Drawer (docked wide & floating narrow)
            app.active_screen = ActiveScreen::Worship;
            app.config.worship_view_mode = WorshipViewMode::Grid;
            app.show_queue_drawer = true;
            let out = render_frame(&mut app, &ctx, w, h);
            assert!(
                out.shapes.len() > 25,
                "Worship + Queue Drawer at {w}x{h} empty"
            );
            app.show_queue_drawer = false;
        }
    }

    #[test]
    fn orange_palette_and_light_theme_render_cleanly() {
        let dark = BeaconPalette::for_theme(UiTheme::DarkStudio);
        let light = BeaconPalette::for_theme(UiTheme::LightGlass);
        assert!(dark.accent.r() > dark.accent.b(), "Dark accent must be warm orange");
        assert!(light.accent.r() > light.accent.b(), "Light accent must be warm orange");

        let mut app = BeaconApp::new(Some("Verse 1\nTest lyric\n".to_string()));
        app.config.ui_theme = UiTheme::LightGlass;
        app.active_screen = ActiveScreen::Home;
        app.show_welcome = false;
        let ctx = egui::Context::default();
        let out = render_frame(&mut app, &ctx, 1280.0, 800.0);
        assert!(out.shapes.len() > 25);
        assert!(has_text(&out, "Worship Lyrics", 1280.0, 800.0));
    }
}
