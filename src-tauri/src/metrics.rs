//! Shortcut-to-speech latency records. Kept in memory for the Diagnostics
//! panel and appended to `latency.jsonl` in the app log directory.

use parking_lot::Mutex;
use serde::Serialize;
use std::io::Write;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LatencyRecord {
    pub at_unix_ms: u64,
    pub provider: String,
    pub source: String,
    /// The model had to be loaded for this read.
    pub cold: bool,
    pub first_sentence_chars: usize,
    /// Shortcut → selection text captured.
    pub capture_ms: Option<f64>,
    /// Shortcut → first sentence's audio queued on the output.
    pub first_audio_queued_ms: f64,
    /// Shortcut → audio device pulled the first sample.
    pub first_sample_played_ms: f64,
    /// Silence the synthesizer put before the first word.
    pub leading_silence_ms: f64,
    /// Shortcut → first non-silent sample reached the device ("audible speech").
    pub speech_audible_ms: f64,
}

pub struct Metrics {
    recent: Mutex<Vec<LatencyRecord>>,
    file: Option<PathBuf>,
}

impl Metrics {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self {
            recent: Mutex::new(Vec::new()),
            file,
        }
    }

    pub fn push(&self, rec: LatencyRecord) {
        if let Some(path) = &self.file {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(f, "{}", serde_json::to_string(&rec).unwrap_or_default());
            }
        }
        let mut r = self.recent.lock();
        r.push(rec);
        let excess = r.len().saturating_sub(50);
        r.drain(..excess);
    }

    pub fn recent(&self) -> Vec<LatencyRecord> {
        self.recent.lock().clone()
    }
}
