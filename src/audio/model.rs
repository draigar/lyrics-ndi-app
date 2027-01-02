use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

const MIN_VALID_MODEL_BYTES: u64 = 10 * 1024 * 1024;

/// Supported offline Whisper GGML models hosted on Hugging Face (`ggerganov/whisper.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WhisperModelKind {
    TinyEn,
    #[default]
    BaseEn,
    SmallEn,
    BaseMulti,
}

impl WhisperModelKind {
    pub const ALL: &'static [WhisperModelKind] = &[
        WhisperModelKind::TinyEn,
        WhisperModelKind::BaseEn,
        WhisperModelKind::SmallEn,
        WhisperModelKind::BaseMulti,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::TinyEn => "Tiny (English, ~75 MB) — Fastest",
            Self::BaseEn => "Base (English, ~148 MB) — Recommended",
            Self::SmallEn => "Small (English, ~488 MB) — Best Accuracy",
            Self::BaseMulti => "Base (Multilingual, ~148 MB)",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::TinyEn => "tiny.en",
            Self::BaseEn => "base.en",
            Self::SmallEn => "small.en",
            Self::BaseMulti => "base",
        }
    }

    pub fn filename(self) -> &'static str {
        match self {
            Self::TinyEn => "ggml-tiny.en.bin",
            Self::BaseEn => "ggml-base.en.bin",
            Self::SmallEn => "ggml-small.en.bin",
            Self::BaseMulti => "ggml-base.bin",
        }
    }

    pub fn approx_size_mb(self) -> u64 {
        match self {
            Self::TinyEn => 75,
            Self::BaseEn => 148,
            Self::SmallEn => 488,
            Self::BaseMulti => 148,
        }
    }

    pub fn is_english_only(self) -> bool {
        !matches!(self, Self::BaseMulti)
    }

    pub fn download_url(self) -> &'static str {
        match self {
            Self::TinyEn => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin"
            }
            Self::BaseEn => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin"
            }
            Self::SmallEn => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin"
            }
            Self::BaseMulti => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin"
            }
        }
    }
}

/// Directory where newly downloaded Beacon offline speech models are stored.
pub fn models_dir() -> PathBuf {
    crate::config::beacon_data_dir().join("models")
}

/// Legacy `lyrics-ndi` model directory checked as fallback so upgrading users keep existing models.
pub fn legacy_models_dir() -> PathBuf {
    crate::config::legacy_lyrics_ndi_dir().join("models")
}

pub fn model_path(kind: WhisperModelKind) -> PathBuf {
    resolve_installed_model_path(kind).unwrap_or_else(|| models_dir().join(kind.filename()))
}

/// Locate an installed Whisper model file, checking Beacon's folder first and legacy `lyrics-ndi` second.
pub fn resolve_installed_model_path(kind: WhisperModelKind) -> Option<PathBuf> {
    let candidates = [
        models_dir().join(kind.filename()),
        legacy_models_dir().join(kind.filename()),
    ];
    candidates.into_iter().find(|path| {
        fs::metadata(path)
            .map(|m| m.is_file() && m.len() >= MIN_VALID_MODEL_BYTES)
            .unwrap_or(false)
    })
}

pub fn is_model_installed(kind: WhisperModelKind) -> bool {
    resolve_installed_model_path(kind).is_some()
}

pub fn first_installed_model() -> Option<WhisperModelKind> {
    // Prefer BaseEn, then SmallEn, TinyEn, BaseMulti.
    [
        WhisperModelKind::BaseEn,
        WhisperModelKind::SmallEn,
        WhisperModelKind::TinyEn,
        WhisperModelKind::BaseMulti,
    ]
    .into_iter()
    .find(|&kind| is_model_installed(kind))
}

#[derive(Debug, Clone)]
pub enum DownloadEvent {
    Finished(Result<PathBuf, String>),
}

/// Background download handle with atomic progress counters and cancellation.
pub struct ModelDownloadHandle {
    pub kind: WhisperModelKind,
    downloaded_bytes: Arc<AtomicU64>,
    total_bytes: Arc<AtomicU64>,
    cancel_flag: Arc<AtomicBool>,
    rx: Receiver<DownloadEvent>,
}

impl ModelDownloadHandle {
    pub fn downloaded_bytes(&self) -> u64 {
        self.downloaded_bytes.load(Ordering::Relaxed)
    }

    pub fn total_bytes(&self) -> u64 {
        let reported = self.total_bytes.load(Ordering::Relaxed);
        if reported > 0 {
            reported
        } else {
            self.kind.approx_size_mb() * 1024 * 1024
        }
    }

    pub fn progress_fraction(&self) -> f32 {
        let total = self.total_bytes();
        if total == 0 {
            return 0.0;
        }
        (self.downloaded_bytes() as f64 / total as f64).clamp(0.0, 1.0) as f32
    }

    pub fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
    }

    pub fn try_recv(&self) -> Option<DownloadEvent> {
        self.rx.try_recv().ok()
    }
}

/// Start downloading a Whisper GGML model into the local app data directory.
pub fn start_model_download(
    kind: WhisperModelKind,
    wakeup: Arc<dyn Fn() + Send + Sync>,
) -> ModelDownloadHandle {
    let downloaded_bytes = Arc::new(AtomicU64::new(0));
    let total_bytes = Arc::new(AtomicU64::new(0));
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();

    let dl_counter = Arc::clone(&downloaded_bytes);
    let total_counter = Arc::clone(&total_bytes);
    let cancel = Arc::clone(&cancel_flag);

    thread::spawn(move || {
        let res = download_model_blocking(kind, &dl_counter, &total_counter, &cancel, &*wakeup);
        let _ = tx.send(DownloadEvent::Finished(res));
        wakeup();
    });

    ModelDownloadHandle {
        kind,
        downloaded_bytes,
        total_bytes,
        cancel_flag,
        rx,
    }
}

fn download_model_blocking(
    kind: WhisperModelKind,
    downloaded_bytes: &AtomicU64,
    total_bytes: &AtomicU64,
    cancel_flag: &AtomicBool,
    wakeup: &(dyn Fn() + Send + Sync),
) -> Result<PathBuf, String> {
    let dir = models_dir();
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create models folder ({}): {e}", dir.display()))?;

    let final_path = dir.join(kind.filename());
    let part_path = dir.join(format!("{}.part", kind.filename()));
    let _ = fs::remove_file(&part_path);

    let client = reqwest::blocking::Client::builder()
        .user_agent("beacon/0.2.0")
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut resp = client
        .get(kind.download_url())
        .send()
        .map_err(|e| format!("Download request failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Model server error: {e}"))?;

    if let Some(len) = resp.content_length() {
        total_bytes.store(len, Ordering::Relaxed);
    }
    wakeup();

    let mut file =
        File::create(&part_path).map_err(|e| format!("Failed to create temp file: {e}"))?;

    let mut buf = vec![0u8; 64 * 1024];
    let mut written: u64 = 0;
    let mut last_notify_bytes: u64 = 0;

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err("Download cancelled.".into());
        }

        let n = match resp.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                drop(file);
                let _ = fs::remove_file(&part_path);
                return Err(format!("Network read failed: {e}"));
            }
        };

        if let Err(e) = file.write_all(&buf[..n]) {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err(format!("Disk write failed: {e}"));
        }

        written += n as u64;
        downloaded_bytes.store(written, Ordering::Relaxed);

        if written.saturating_sub(last_notify_bytes) >= 256 * 1024 {
            last_notify_bytes = written;
            wakeup();
        }
    }

    if let Err(e) = file.flush() {
        drop(file);
        let _ = fs::remove_file(&part_path);
        return Err(format!("Disk flush failed: {e}"));
    }
    drop(file);

    if written < MIN_VALID_MODEL_BYTES {
        let _ = fs::remove_file(&part_path);
        return Err(format!(
            "Downloaded file is unexpectedly small ({written} bytes); aborting."
        ));
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path).map_err(|e| {
        let _ = fs::remove_file(&part_path);
        format!("Failed to finalize model file: {e}")
    })?;

    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_paths_and_metadata_are_consistent() {
        for kind in WhisperModelKind::ALL {
            assert!(kind.filename().starts_with("ggml-"));
            assert!(kind.filename().ends_with(".bin"));
            assert!(kind.download_url().ends_with(kind.filename()));
            assert!(model_path(*kind).ends_with(kind.filename()));
        }
    }
}
