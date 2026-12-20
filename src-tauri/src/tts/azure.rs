//! Opt-in Azure Speech real-time text-to-speech over the REST API.
//! Selected text IS sent to Microsoft when this provider is used; the UI says
//! so before the first request and on every cloud read.

use super::{decode_wav_pcm16, Pcm, SynthParams, Synthesizer, TtsError};
use crate::ssml::{build_ssml, SsmlRequest};
use serde::{Deserialize, Serialize};
use std::time::Duration;

const USER_AGENT: &str = concat!("line-to-ear/", env!("CARGO_PKG_VERSION"));

pub struct AzureSynth {
    pub region: String,
    key: String,
    client: reqwest::blocking::Client,
}

fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
        .build()
        .expect("http client")
}

fn host(region: &str) -> String {
    format!("https://{region}.tts.speech.microsoft.com")
}

/// Map an HTTP failure to an error the UI can act on (offer local playback etc.).
pub fn classify_status(status: u16, body: &str) -> TtsError {
    let detail = body.trim().chars().take(160).collect::<String>();
    match status {
        401 | 403 => TtsError::Unauthorized {
            message: "Azure rejected the Speech key or region. Check them in Settings → Expressive.".into(),
        },
        429 => TtsError::QuotaExceeded {
            message: "Azure Speech quota reached or requests throttled (the free F0 tier allows 0.5M characters a month).".into(),
        },
        400 => TtsError::Failed { message: format!("Azure couldn't read the request (400). {detail}") },
        500..=599 => TtsError::Unavailable { message: format!("Azure Speech is unavailable right now ({status}).") },
        _ => TtsError::Failed { message: format!("Azure returned HTTP {status}. {detail}") },
    }
}

fn network_error(e: reqwest::Error) -> TtsError {
    TtsError::Unavailable {
        message: if e.is_timeout() {
            "Azure Speech timed out. Check your connection.".into()
        } else {
            "Couldn't reach Azure Speech. Check your connection.".into()
        },
    }
}

impl AzureSynth {
    pub fn new(region: String, key: String) -> Self {
        Self {
            region,
            key,
            client: client(),
        }
    }

    pub fn list_voices(&self) -> Result<Vec<AzureVoice>, TtsError> {
        let resp = self
            .client
            .get(format!(
                "{}/cognitiveservices/voices/list",
                host(&self.region)
            ))
            .header("Ocp-Apim-Subscription-Key", &self.key)
            .send()
            .map_err(network_error)?;
        let status = resp.status().as_u16();
        if status != 200 {
            return Err(classify_status(status, &resp.text().unwrap_or_default()));
        }
        resp.json::<Vec<AzureVoice>>()
            .map_err(|e| TtsError::Failed {
                message: format!("Unexpected voice list: {e}"),
            })
    }
}

impl Synthesizer for AzureSynth {
    fn synthesize(&self, text: &str, params: &SynthParams) -> Result<Pcm, TtsError> {
        let ssml = build_ssml(&SsmlRequest {
            text,
            voice: &params.voice,
            style: params.style.as_deref(),
            rate: params.speed,
        })
        .map_err(|message| TtsError::Failed { message })?;
        let resp = self
            .client
            .post(format!("{}/cognitiveservices/v1", host(&self.region)))
            .header("Ocp-Apim-Subscription-Key", &self.key)
            .header("Content-Type", "application/ssml+xml")
            .header("X-Microsoft-OutputFormat", "riff-24khz-16bit-mono-pcm")
            .body(ssml)
            .send()
            .map_err(network_error)?;
        let status = resp.status().as_u16();
        if status != 200 {
            return Err(classify_status(status, &resp.text().unwrap_or_default()));
        }
        let bytes = resp.bytes().map_err(network_error)?;
        decode_wav_pcm16(&bytes).map_err(|message| TtsError::Failed { message })
    }

    fn label(&self) -> String {
        "Azure · cloud".into()
    }

    fn is_cloud(&self) -> bool {
        true
    }
}

/// Subset of the `voices/list` response we use.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct AzureVoice {
    pub short_name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub locale: String,
    #[serde(default)]
    pub gender: String,
    #[serde(default)]
    pub style_list: Vec<String>,
}

/// Voices offered in the UI, in order. Ava first, as requested; Aria and Davis
/// carry the Friendly / Excited style presets.
pub const FEATURED_VOICES: &[&str] = &["en-US-AvaNeural", "en-US-AriaNeural", "en-US-DavisNeural"];

/// Deliveries for one voice: always "natural" (the default) plus whatever the
/// service lists for it — never a style the voice doesn't support.
pub fn deliveries_for(voice: &AzureVoice) -> Vec<String> {
    let mut out = vec!["natural".to_string()];
    for s in &voice.style_list {
        let s = s.trim();
        if !s.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(s)) {
            out.push(s.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_mapping() {
        assert!(matches!(
            classify_status(401, ""),
            TtsError::Unauthorized { .. }
        ));
        assert!(matches!(
            classify_status(429, ""),
            TtsError::QuotaExceeded { .. }
        ));
        assert!(matches!(
            classify_status(503, ""),
            TtsError::Unavailable { .. }
        ));
        assert!(classify_status(429, "").offers_local());
        assert!(!classify_status(400, "bad").offers_local());
    }

    #[test]
    fn deliveries_only_list_supported_styles() {
        let v: AzureVoice = serde_json::from_str(
            r#"{"ShortName":"en-US-AriaNeural","StyleList":["chat","sad","cheerful","sad"]}"#,
        )
        .unwrap();
        assert_eq!(
            deliveries_for(&v),
            vec!["natural", "chat", "sad", "cheerful"]
        );
        let plain: AzureVoice = serde_json::from_str(r#"{"ShortName":"en-US-AvaNeural"}"#).unwrap();
        assert_eq!(deliveries_for(&plain), vec!["natural"]);
    }
}
