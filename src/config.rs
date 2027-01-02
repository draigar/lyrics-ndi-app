use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::audio::{ChannelMode, WhisperModelKind};
use crate::ndi::{DEFAULT_SENDER_GROUP, DEFAULT_SENDER_NAME};
use crate::renderer::{DisplayLayout, RenderSettings, TextAlign};
use crate::style::SizingMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiTheme {
    #[default]
    DarkStudio,
    LightGlass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WorshipViewMode {
    #[default]
    Grid,
    Table,
    Edit,
}

/// Persistent Beacon application configuration stored in `<data_local_dir>/beacon/settings/config.json`.
/// Note: The Active-Session Used Library is intentionally NOT stored here — it lives strictly in RAM.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BeaconConfig {
    pub onboarding_completed: bool,
    pub ui_theme: UiTheme,
    pub ndi_sender_name: String,
    pub ndi_group: String,
    pub audio_device_id: Option<String>,
    pub audio_channel_mode: ChannelMode,
    pub whisper_model: WhisperModelKind,
    pub default_translation: String,
    pub auto_release_scripture: bool,
    pub auto_release_confidence: f32,
    pub worship_view_mode: WorshipViewMode,
    pub worship_render: RenderSettings,
    pub scripture_render: RenderSettings,
}

impl Default for BeaconConfig {
    fn default() -> Self {
        Self {
            onboarding_completed: false,
            ui_theme: UiTheme::DarkStudio,
            ndi_sender_name: DEFAULT_SENDER_NAME.to_string(),
            ndi_group: DEFAULT_SENDER_GROUP.to_string(),
            audio_device_id: None,
            audio_channel_mode: ChannelMode::MixAll,
            whisper_model: WhisperModelKind::BaseEn,
            default_translation: "KJV".to_string(),
            auto_release_scripture: true,
            auto_release_confidence: 0.82,
            worship_view_mode: WorshipViewMode::Grid,
            worship_render: RenderSettings {
                layout: DisplayLayout::LowerThird,
                sizing_mode: SizingMode::UniformSong,
                align: TextAlign::Center,
                max_width_pct: 90.0,
                ..RenderSettings::default()
            },
            scripture_render: RenderSettings {
                layout: DisplayLayout::FullView,
                sizing_mode: SizingMode::AutoCard,
                align: TextAlign::Center,
                max_width_pct: 82.0,
                margin_left: 120,
                margin_bottom: 72,
                font_size: 56.0,
                ..RenderSettings::default()
            },
        }
    }
}

/// Primary Beacon data directory (`<data_local_dir>/beacon`).
pub fn beacon_data_dir() -> PathBuf {
    data_root().join("beacon")
}

/// Legacy `lyrics-ndi` data directory kept for read-only model fallback.
pub fn legacy_lyrics_ndi_dir() -> PathBuf {
    data_root().join("lyrics-ndi")
}

fn data_root() -> PathBuf {
    dirs::data_local_dir()
        .or_else(dirs::data_dir)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
        })
        .unwrap_or_else(std::env::temp_dir)
}

pub fn config_path() -> PathBuf {
    beacon_data_dir().join("settings").join("config.json")
}

impl BeaconConfig {
    pub fn load() -> Self {
        Self::load_from(&config_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&config_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Failed to create settings folder ({}): {e}",
                    parent.display()
                )
            })?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize settings: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("Failed to write settings temp file: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("Failed to finalize settings file: {e}")
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_via_json_and_handles_missing_file() {
        let tmp_dir = std::env::temp_dir().join(format!("beacon_cfg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        let path = tmp_dir.join("config.json");

        // Missing file returns defaults
        let def = BeaconConfig::load_from(&path);
        assert!(!def.onboarding_completed);
        assert_eq!(def.ndi_sender_name, "Beacon Output");
        assert_eq!(def.worship_render.layout, DisplayLayout::LowerThird);
        assert_eq!(def.scripture_render.layout, DisplayLayout::FullView);

        let mut cfg = def;
        cfg.onboarding_completed = true;
        cfg.ui_theme = UiTheme::LightGlass;
        cfg.ndi_sender_name = "Main Sanctuary".into();
        cfg.default_translation = "BSB".into();
        cfg.auto_release_confidence = 0.86;
        cfg.save_to(&path).unwrap();

        let loaded = BeaconConfig::load_from(&path);
        assert_eq!(loaded, cfg);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
