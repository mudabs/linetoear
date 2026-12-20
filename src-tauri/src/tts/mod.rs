//! Speech synthesis providers.

pub mod azure;
pub mod kokoro;
pub mod sample;

use serde::Serialize;

/// Mono PCM audio.
#[derive(Debug, Clone)]
pub struct Pcm {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

impl Pcm {
    #[allow(dead_code)] // used by tests and diagnostics
    pub fn duration_secs(&self) -> f32 {
        self.samples.len() as f32 / self.sample_rate.max(1) as f32
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TtsError {
    /// The provider needs setup (no model installed, no key, …).
    NotConfigured {
        message: String,
    },
    /// Azure rejected the key / region.
    Unauthorized {
        message: String,
    },
    /// Azure quota exhausted or throttled.
    QuotaExceeded {
        message: String,
    },
    /// Network / service unreachable.
    Unavailable {
        message: String,
    },
    Failed {
        message: String,
    },
}

impl TtsError {
    pub fn message(&self) -> &str {
        match self {
            TtsError::NotConfigured { message }
            | TtsError::Unauthorized { message }
            | TtsError::QuotaExceeded { message }
            | TtsError::Unavailable { message }
            | TtsError::Failed { message } => message,
        }
    }

    /// Cloud errors where offering local playback makes sense.
    pub fn offers_local(&self) -> bool {
        matches!(
            self,
            TtsError::Unauthorized { .. }
                | TtsError::QuotaExceeded { .. }
                | TtsError::Unavailable { .. }
        )
    }
}

impl std::fmt::Display for TtsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

/// Parameters for one synthesis call.
#[derive(Debug, Clone, PartialEq)]
pub struct SynthParams {
    pub voice: String,
    pub style: Option<String>,
    pub speed: f32,
}

pub trait Synthesizer: Send + Sync {
    fn synthesize(&self, text: &str, params: &SynthParams) -> Result<Pcm, TtsError>;
    /// Short label shown in the player ("Kokoro · offline", "Azure · cloud").
    fn label(&self) -> String;
    fn is_cloud(&self) -> bool {
        false
    }
}

/// Decode a 16-bit PCM RIFF/WAV buffer (what Azure returns) to f32 mono.
pub fn decode_wav_pcm16(bytes: &[u8]) -> Result<Pcm, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE buffer".into());
    }
    let mut pos = 12;
    let mut sample_rate = 0u32;
    let mut channels = 1u16;
    let mut bits = 16u16;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = pos + 8;
        let end = (body + len).min(bytes.len());
        if id == b"fmt " && end - body >= 16 {
            channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
            sample_rate = u32::from_le_bytes(bytes[body + 4..body + 8].try_into().unwrap());
            bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
        } else if id == b"data" {
            if bits != 16 || sample_rate == 0 {
                return Err(format!(
                    "unsupported wav format ({bits} bit, {sample_rate} Hz)"
                ));
            }
            let ch = channels.max(1) as usize;
            let frames = bytes[body..end].chunks_exact(2 * ch);
            let samples = frames
                .map(|f| i16::from_le_bytes([f[0], f[1]]) as f32 / 32768.0)
                .collect();
            return Ok(Pcm {
                samples,
                sample_rate,
            });
        }
        pos = body + len + (len & 1);
    }
    Err("wav has no data chunk".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data_len).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes()); // PCM
        v.extend_from_slice(&1u16.to_le_bytes()); // mono
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * 2).to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            v.extend_from_slice(&s.to_le_bytes());
        }
        v
    }

    #[test]
    fn decodes_pcm16_wav() {
        let pcm = decode_wav_pcm16(&wav(&[0, 16384, -32768], 24000)).unwrap();
        assert_eq!(pcm.sample_rate, 24000);
        assert_eq!(pcm.samples, vec![0.0, 0.5, -1.0]);
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode_wav_pcm16(b"not audio at all").is_err());
    }

    #[test]
    fn cloud_errors_offer_local_playback() {
        assert!(TtsError::QuotaExceeded {
            message: "x".into()
        }
        .offers_local());
        assert!(!TtsError::NotConfigured {
            message: "x".into()
        }
        .offers_local());
    }
}
