pub mod capture;
pub mod model;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, Once};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::search::{self, SongMatch};

pub use capture::{
    AudioCapture, ChannelMode, InputDeviceInfo, TARGET_SAMPLE_RATE, list_input_devices,
};
pub use model::{
    DownloadEvent, ModelDownloadHandle, WhisperModelKind, first_installed_model,
    is_model_installed, legacy_models_dir, model_path, models_dir, resolve_installed_model_path,
    start_model_download,
};

static WHISPER_LOGS_INIT: Once = Once::new();

pub const SCRIPTURE_INITIAL_PROMPT: &str = "Genesis, Exodus, Leviticus, Numbers, Deuteronomy, Joshua, Judges, Ruth, Samuel, Kings, Chronicles, Ezra, Nehemiah, Esther, Job, Psalms, Proverbs, Ecclesiastes, Song of Solomon, Isaiah, Jeremiah, Lamentations, Ezekiel, Daniel, Hosea, Joel, Amos, Obadiah, Jonah, Micah, Nahum, Habakkuk, Zephaniah, Haggai, Zechariah, Malachi, Matthew, Mark, Luke, John, Acts, Romans, Corinthians, Galatians, Ephesians, Philippians, Colossians, Thessalonians, Timothy, Titus, Philemon, Hebrews, James, Peter, Jude, Revelation, chapter, verse.";

// Song discovery (LRCLib web lookup) cadence
const DISCOVERY_WINDOW_SECONDS: usize = 6;
const DISCOVERY_MIN_SAMPLES: usize = TARGET_SAMPLE_RATE as usize + TARGET_SAMPLE_RATE as usize / 2;
const DISCOVERY_MIN_NEW_SAMPLES: usize = TARGET_SAMPLE_RATE as usize * 2;
const DISCOVERY_INTERVAL: Duration = Duration::from_millis(2200);

// Live local modes (ScriptureListen & SongFollow) low-latency cadence
const LIVE_WINDOW_SECONDS: usize = 4;
const LIVE_MIN_SAMPLES: usize = TARGET_SAMPLE_RATE as usize; // 1.0s minimum context
const LIVE_MIN_NEW_SAMPLES: usize = TARGET_SAMPLE_RATE as usize / 2; // 0.5s
const LIVE_INTERVAL: Duration = Duration::from_millis(480);

const SEARCH_COOLDOWN: Duration = Duration::from_secs(3);
const SAME_QUERY_COOLDOWN: Duration = Duration::from_secs(18);
const SILENCE_RMS_THRESHOLD: f32 = 0.004;
const SILENCE_PEAK_THRESHOLD: f32 = 0.018;

/// Active behavior for the shared `AudioListener`, hot-switchable without reloading Whisper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListenerIntent {
    /// Listen to worship vocals and trigger LRCLib web search (Worship Search tab).
    SongDiscovery,
    /// Listen locally to follow the currently loaded song deck (NO network calls).
    SongFollow { initial_prompt: String },
    /// Listen locally for spoken Bible citations and quoted verses (NO network calls).
    ScriptureListen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerModeTag {
    SongDiscovery,
    SongFollow,
    ScriptureListen,
}

impl ListenerIntent {
    pub fn mode_tag(&self) -> ListenerModeTag {
        match self {
            Self::SongDiscovery => ListenerModeTag::SongDiscovery,
            Self::SongFollow { .. } => ListenerModeTag::SongFollow,
            Self::ScriptureListen => ListenerModeTag::ScriptureListen,
        }
    }

    pub fn prompt(&self) -> Option<&str> {
        match self {
            Self::SongDiscovery => None,
            Self::SongFollow { initial_prompt } => {
                let t = initial_prompt.trim();
                if t.is_empty() { None } else { Some(t) }
            }
            Self::ScriptureListen => Some(SCRIPTURE_INITIAL_PROMPT),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ListenerConfig {
    pub device_id: Option<String>,
    pub channel_mode: ChannelMode,
    pub model_kind: WhisperModelKind,
    pub initial_intent: ListenerIntent,
}

#[derive(Debug, Clone)]
pub enum ListenerEvent {
    Ready {
        device_name: String,
        sample_rate: u32,
        channels: u16,
        model: WhisperModelKind,
    },
    /// Legacy/discovery transcript event (cleaned for web search).
    Transcript(String),
    /// Low-latency transcript event for `ScriptureListen` and `SongFollow`.
    LiveTranscript {
        text: String,
        mode: ListenerModeTag,
    },
    Searching(String),
    Matches {
        query: String,
        matches: Vec<SongMatch>,
    },
    SearchError {
        query: String,
        error: String,
    },
    Status(String),
    Error(String),
}

/// Continuously listens to the chosen microphone / audio interface, runs offline Whisper
/// transcription, and dispatches events according to the hot-switchable `ListenerIntent`.
pub struct AudioListener {
    stop_flag: Arc<AtomicBool>,
    level_bits: Arc<AtomicU32>,
    intent: Arc<Mutex<ListenerIntent>>,
    rx: Receiver<ListenerEvent>,
    worker: Option<JoinHandle<()>>,
}

impl AudioListener {
    pub fn start(
        config: ListenerConfig,
        wakeup: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, String> {
        let Some(model_file) = resolve_installed_model_path(config.model_kind) else {
            return Err(format!(
                "Offline speech model '{}' is not downloaded yet.",
                config.model_kind.short_name()
            ));
        };

        let stop_flag = Arc::new(AtomicBool::new(false));
        let level_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let intent = Arc::new(Mutex::new(config.initial_intent.clone()));
        let (tx, rx) = mpsc::channel();

        let stop_worker = Arc::clone(&stop_flag);
        let level_worker = Arc::clone(&level_bits);
        let intent_worker = Arc::clone(&intent);

        let worker = thread::spawn(move || {
            run_listener_loop(
                config,
                model_file,
                stop_worker,
                level_worker,
                intent_worker,
                tx,
                wakeup,
            );
        });

        Ok(Self {
            stop_flag,
            level_bits,
            intent,
            rx,
            worker: Some(worker),
        })
    }

    pub fn set_intent(&self, new_intent: ListenerIntent) {
        if let Ok(mut guard) = self.intent.lock() {
            *guard = new_intent;
        }
    }

    pub fn current_mode(&self) -> ListenerModeTag {
        self.intent
            .lock()
            .map(|g| g.mode_tag())
            .unwrap_or(ListenerModeTag::SongDiscovery)
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.level_bits.load(Ordering::Relaxed))
    }

    pub fn try_recv(&self) -> Option<ListenerEvent> {
        self.rx.try_recv().ok()
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioListener {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run_listener_loop(
    config: ListenerConfig,
    model_file: std::path::PathBuf,
    stop_flag: Arc<AtomicBool>,
    level_bits: Arc<AtomicU32>,
    intent_slot: Arc<Mutex<ListenerIntent>>,
    tx: mpsc::Sender<ListenerEvent>,
    wakeup: Arc<dyn Fn() + Send + Sync>,
) {
    WHISPER_LOGS_INIT.call_once(whisper_rs::install_logging_hooks);

    let emit = |ev: ListenerEvent| {
        let _ = tx.send(ev);
        wakeup();
    };

    emit(ListenerEvent::Status(format!(
        "Loading offline model ({})...",
        config.model_kind.short_name()
    )));

    let mut ctx_params = WhisperContextParameters::default();
    ctx_params.use_gpu(cfg!(target_os = "macos"));

    let whisper_ctx = match WhisperContext::new_with_params(&model_file, ctx_params) {
        Ok(c) => c,
        Err(e) => {
            emit(ListenerEvent::Error(format!(
                "Failed to load Whisper model: {e}"
            )));
            return;
        }
    };

    let mut state = match whisper_ctx.create_state() {
        Ok(s) => s,
        Err(e) => {
            emit(ListenerEvent::Error(format!(
                "Failed to initialize Whisper state: {e}"
            )));
            return;
        }
    };

    let capture = match AudioCapture::start(config.device_id.as_deref(), config.channel_mode) {
        Ok(c) => c,
        Err(e) => {
            emit(ListenerEvent::Error(e));
            return;
        }
    };

    emit(ListenerEvent::Ready {
        device_name: capture.device_name.clone(),
        sample_rate: capture.sample_rate,
        channels: capture.channels,
        model: config.model_kind,
    });

    let n_threads = thread::available_parallelism()
        .map(|n| n.get().min(4) as i32)
        .unwrap_or(2);
    let mut last_processed_total: u64 = 0;
    let mut last_infer_at = Instant::now() - DISCOVERY_INTERVAL;
    let mut last_search_at = Instant::now() - SEARCH_COOLDOWN;
    let mut recent_queries: HashMap<String, Instant> = HashMap::new();
    let search_in_flight = Arc::new(AtomicBool::new(false));
    let mut in_silence = false;
    let mut had_recent_speech = false;

    while !stop_flag.load(Ordering::Relaxed) {
        level_bits.store(capture.level().to_bits(), Ordering::Relaxed);
        wakeup();

        if let Some(stream_err) = capture.take_stream_error() {
            emit(ListenerEvent::Status(format!("Audio warning: {stream_err}")));
        }

        let intent = intent_slot
            .lock()
            .map(|g| g.clone())
            .unwrap_or(ListenerIntent::SongDiscovery);
        let mode = intent.mode_tag();
        let is_live = mode != ListenerModeTag::SongDiscovery;

        let max_window_samples = if is_live {
            TARGET_SAMPLE_RATE as usize * LIVE_WINDOW_SECONDS
        } else {
            TARGET_SAMPLE_RATE as usize * DISCOVERY_WINDOW_SECONDS
        };
        let min_samples = if is_live {
            LIVE_MIN_SAMPLES
        } else {
            DISCOVERY_MIN_SAMPLES
        };
        let min_new = if is_live {
            LIVE_MIN_NEW_SAMPLES
        } else {
            DISCOVERY_MIN_NEW_SAMPLES
        };
        let interval = if is_live {
            LIVE_INTERVAL
        } else {
            DISCOVERY_INTERVAL
        };

        let (mut window, total_written) = {
            if let Ok(guard) = capture.buffer.lock() {
                guard.snapshot_tail(max_window_samples)
            } else {
                (Vec::new(), last_processed_total)
            }
        };

        let new_samples = total_written.saturating_sub(last_processed_total) as usize;
        let endpoint_dip = is_live && had_recent_speech && detects_trailing_pause(&window);
        let ready = window.len() >= min_samples
            && ((new_samples >= min_new && last_infer_at.elapsed() >= interval)
                || (endpoint_dip && new_samples >= TARGET_SAMPLE_RATE as usize / 4));

        if ready {
            last_processed_total = total_written;
            last_infer_at = Instant::now();

            if !has_voice_energy(&window) {
                had_recent_speech = false;
                if !in_silence {
                    in_silence = true;
                    emit(ListenerEvent::Status(
                        "Listening... (waiting for speech/vocals)".into(),
                    ));
                }
            } else {
                in_silence = false;
                had_recent_speech = !detects_trailing_pause(&window);
                normalize_audio_in_place(&mut window);

                let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
                params.set_n_threads(n_threads);
                params.set_language(if config.model_kind.is_english_only() {
                    Some("en")
                } else {
                    None
                });
                params.set_translate(false);
                params.set_no_context(true);
                params.set_no_timestamps(true);
                params.set_print_special(false);
                params.set_print_progress(false);
                params.set_print_realtime(false);
                params.set_print_timestamps(false);
                params.set_suppress_blank(true);
                params.set_suppress_nst(true);
                if let Some(prompt) = intent.prompt() {
                    params.set_initial_prompt(prompt);
                }

                if let Err(e) = state.full(params, &window) {
                    emit(ListenerEvent::Status(format!("Transcription warning: {e}")));
                    continue;
                }

                let mut raw_text = String::new();
                for seg in state.as_iter() {
                    if let Ok(s) = seg.to_str_lossy() {
                        if !raw_text.is_empty() {
                            raw_text.push(' ');
                        }
                        raw_text.push_str(s.trim());
                    }
                }

                if is_live {
                    if let Some(cleaned) = search::clean_transcript_for_live(&raw_text) {
                        emit(ListenerEvent::LiveTranscript {
                            text: cleaned,
                            mode,
                        });
                    }
                } else if let Some(cleaned) = search::clean_transcript_for_search(&raw_text) {
                    emit(ListenerEvent::Transcript(cleaned.clone()));

                    let norm_key = cleaned.to_lowercase();
                    let now = Instant::now();
                    recent_queries.retain(|_, ts| now.duration_since(*ts) < SAME_QUERY_COOLDOWN);

                    let can_search = !search_in_flight.load(Ordering::Relaxed)
                        && last_search_at.elapsed() >= SEARCH_COOLDOWN
                        && !recent_queries.contains_key(&norm_key);

                    if can_search {
                        last_search_at = now;
                        recent_queries.insert(norm_key, now);
                        search_in_flight.store(true, Ordering::Relaxed);

                        let q = cleaned.clone();
                        let tx_search = tx.clone();
                        let wake_search = Arc::clone(&wakeup);
                        let in_flight = Arc::clone(&search_in_flight);
                        let stop_search = Arc::clone(&stop_flag);

                        emit(ListenerEvent::Searching(q.clone()));
                        thread::spawn(move || {
                            let res = search::search_from_transcript(&q);
                            in_flight.store(false, Ordering::Relaxed);
                            if stop_search.load(Ordering::Relaxed) {
                                return;
                            }
                            match res {
                                Ok(matches) => {
                                    let _ = tx_search.send(ListenerEvent::Matches {
                                        query: q,
                                        matches,
                                    });
                                }
                                Err(err) => {
                                    let _ = tx_search.send(ListenerEvent::SearchError {
                                        query: q,
                                        error: err,
                                    });
                                }
                            }
                            wake_search();
                        });
                    }
                }
            }
        }

        thread::sleep(Duration::from_millis(45));
    }
}

fn detects_trailing_pause(samples: &[f32]) -> bool {
    let tail_len = (TARGET_SAMPLE_RATE as usize) / 4; // 250 ms
    if samples.len() < tail_len * 2 {
        return false;
    }
    let tail = &samples[samples.len() - tail_len..];
    let (rms, _) = rms_and_peak(tail);
    rms < SILENCE_RMS_THRESHOLD * 0.9
}

fn has_voice_energy(samples: &[f32]) -> bool {
    if samples.is_empty() {
        return false;
    }
    let tail_len = samples.len().min(TARGET_SAMPLE_RATE as usize * 2);
    let tail = &samples[samples.len() - tail_len..];

    let (rms_all, peak_all) = rms_and_peak(samples);
    let (rms_tail, peak_tail) = rms_and_peak(tail);

    (rms_all >= SILENCE_RMS_THRESHOLD && peak_all >= SILENCE_PEAK_THRESHOLD)
        || (rms_tail >= SILENCE_RMS_THRESHOLD && peak_tail >= SILENCE_PEAK_THRESHOLD)
}

fn rms_and_peak(samples: &[f32]) -> (f32, f32) {
    let mut sum_sq = 0.0f32;
    let mut peak = 0.0f32;
    for &s in samples {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += s * s;
    }
    let rms = (sum_sq / samples.len().max(1) as f32).sqrt();
    (rms, peak)
}

fn normalize_audio_in_place(samples: &mut [f32]) {
    let (_, peak) = rms_and_peak(samples);
    if peak > 0.01 && peak < 0.45 {
        let gain = (0.7 / peak).min(12.0);
        for s in samples.iter_mut() {
            *s = (*s * gain).clamp(-1.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_energy_rejects_silence_and_detects_signal() {
        let silence = vec![0.0005f32; 32_000];
        assert!(!has_voice_energy(&silence));

        let mut speech = vec![0.0f32; 32_000];
        for (i, s) in speech.iter_mut().enumerate().skip(16_000) {
            *s = ((i as f32) * 0.05).sin() * 0.08;
        }
        assert!(has_voice_energy(&speech));
    }

    #[test]
    fn normalize_boosts_quiet_signal_without_clipping() {
        let mut audio = vec![0.08f32, -0.08, 0.02];
        normalize_audio_in_place(&mut audio);
        assert!(audio[0] > 0.65 && audio[0] <= 1.0);
        assert!(audio[1] < -0.65 && audio[1] >= -1.0);
    }

    #[test]
    fn live_transcript_cleaner_preserves_short_bible_refs() {
        assert_eq!(
            search::clean_transcript_for_live("Ps 23 1"),
            Some("Ps 23 1".to_string())
        );
        assert_eq!(
            search::clean_transcript_for_live("[MUSIC] Job 1:1"),
            Some("Job 1:1".to_string())
        );
        assert_eq!(search::clean_transcript_for_live("Thank you."), None);
    }
}
