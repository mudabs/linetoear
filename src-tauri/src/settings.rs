//! User settings, persisted as JSON in the app config directory. Secrets (the
//! Azure key) are NOT stored here — see `secrets.rs`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// Built-in generated tones — lets the app work before any model is installed.
    Sample,
    /// Offline Kokoro 82M via sherpa-onnx (CPU).
    Kokoro,
    /// Opt-in Azure Speech real-time TTS (text leaves the device).
    Azure,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub read_shortcut: String,
    pub clipboard_shortcut: String,
    pub provider: Provider,
    pub kokoro_voice: String,
    pub azure_region: String,
    pub azure_voice: String,
    /// `"natural"` = the voice's default delivery.
    pub azure_style: String,
    /// The user has acknowledged that selected text is sent to Azure.
    pub azure_consent: bool,
    /// If Azure fails, play the text locally without asking.
    pub auto_fallback_local: bool,
    pub speed: f32,
    /// Load the Kokoro model at startup so the first read is warm.
    pub preload_model: bool,
    /// Register pause/replay/stop/speed hotkeys while the player is visible.
    pub playback_hotkeys: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            read_shortcut: "Ctrl+Alt+R".into(),
            clipboard_shortcut: "Ctrl+Alt+Shift+R".into(),
            provider: Provider::Kokoro,
            kokoro_voice: "af_heart".into(),
            azure_region: "eastus".into(),
            azure_voice: "en-US-AvaNeural".into(),
            azure_style: "natural".into(),
            azure_consent: false,
            auto_fallback_local: false,
            speed: 1.0,
            preload_model: true,
            playback_hotkeys: true,
        }
    }
}

impl Settings {
    pub fn path(config_dir: &Path) -> PathBuf {
        config_dir.join("settings.json")
    }

    pub fn load(config_dir: &Path) -> Self {
        let path = Self::path(config_dir);
        match std::fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str::<Settings>(&raw)
                .map(Settings::sanitized)
                .unwrap_or_else(|e| {
                    log::warn!("settings.json unreadable ({e}); using defaults");
                    Settings::default()
                }),
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, config_dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(config_dir)?;
        let tmp = config_dir.join("settings.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, Self::path(config_dir))
    }

    pub fn sanitized(mut self) -> Self {
        self.speed = clamp_speed(self.speed);
        if self.azure_region.trim().is_empty()
            || !self.azure_region.chars().all(|c| c.is_ascii_alphanumeric())
        {
            self.azure_region = "eastus".into();
        }
        self
    }
}

pub fn clamp_speed(s: f32) -> f32 {
    if s.is_finite() {
        (s * 20.0).round().clamp(10.0, 40.0) / 20.0 // 0.5 – 2.0 in 0.05 steps
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip_and_partial_files_fill_in() {
        let s: Settings = serde_json::from_str(r#"{"speed": 1.3}"#).unwrap();
        assert_eq!(s.read_shortcut, "Ctrl+Alt+R");
        assert_eq!(s.speed, 1.3);
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert_eq!(
            serde_json::from_str::<Settings>(&json).unwrap(),
            Settings::default()
        );
    }

    #[test]
    fn sanitizes_bad_values() {
        let s = Settings {
            speed: 9.0,
            azure_region: "east us/../".into(),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(s.speed, 2.0);
        assert_eq!(s.azure_region, "eastus");
        assert_eq!(clamp_speed(f32::NAN), 1.0);
    }

    #[test]
    fn settings_never_contain_a_key_field() {
        let json = serde_json::to_string(&Settings::default())
            .unwrap()
            .to_lowercase();
        assert!(!json.contains("key\""), "{json}");
    }
}
