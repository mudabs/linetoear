//! Offline Kokoro 82M synthesis through the official sherpa-onnx Rust crate
//! (statically linked, CPU only). The model is loaded lazily on first use —
//! or at startup when "preload" is on — and then kept warm.

use super::{Pcm, SynthParams, Synthesizer, TtsError};
use parking_lot::Mutex;
use serde::Serialize;
use sherpa_onnx::{
    GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsKokoroModelConfig,
    OfflineTtsModelConfig,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// A curated starter set from the Kokoro v1.0 voice table (speaker id = index
/// in `voices.bin`, see the sherpa-onnx Kokoro model docs).
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KokoroVoice {
    pub id: &'static str,
    pub name: &'static str,
    pub accent: &'static str,
    pub gender: &'static str,
    #[serde(skip)]
    pub sid: i32,
}

pub const VOICES: &[KokoroVoice] = &[
    KokoroVoice {
        id: "af_heart",
        name: "Heart",
        accent: "American",
        gender: "Female",
        sid: 3,
    },
    KokoroVoice {
        id: "af_bella",
        name: "Bella",
        accent: "American",
        gender: "Female",
        sid: 2,
    },
    KokoroVoice {
        id: "af_nicole",
        name: "Nicole",
        accent: "American",
        gender: "Female",
        sid: 6,
    },
    KokoroVoice {
        id: "am_michael",
        name: "Michael",
        accent: "American",
        gender: "Male",
        sid: 16,
    },
    KokoroVoice {
        id: "am_fenrir",
        name: "Fenrir",
        accent: "American",
        gender: "Male",
        sid: 14,
    },
    KokoroVoice {
        id: "bf_emma",
        name: "Emma",
        accent: "British",
        gender: "Female",
        sid: 21,
    },
    KokoroVoice {
        id: "bm_george",
        name: "George",
        accent: "British",
        gender: "Male",
        sid: 26,
    },
];

pub fn voice(id: &str) -> &'static KokoroVoice {
    VOICES.iter().find(|v| v.id == id).unwrap_or(&VOICES[0])
}

fn lexicon_for(v: &KokoroVoice) -> &'static str {
    if v.accent == "British" {
        "lexicon-gb-en.txt"
    } else {
        "lexicon-us-en.txt"
    }
}

/// fp32 weights: on the reference Zen 5 laptop the int8 build was ~3.4× slower
/// (RTF 1.5 vs 0.44), so the larger download is worth it.
pub const MODEL_FILE: &str = "model.onnx";

/// Files that must be present for the model to load. `espeak-ng-data` is the
/// fallback phonemizer for words missing from the lexicon (names, jargon).
pub const REQUIRED_FILES: &[&str] = &[
    MODEL_FILE,
    "voices.bin",
    "tokens.txt",
    "lexicon-us-en.txt",
    "lexicon-gb-en.txt",
    "espeak-ng-data/phontab",
];

pub fn is_installed(model_dir: &Path) -> bool {
    REQUIRED_FILES.iter().all(|f| model_dir.join(f).is_file())
}

struct Loaded {
    lexicon: &'static str,
    tts: OfflineTts,
}

pub struct KokoroSynth {
    model_dir: PathBuf,
    loaded: Mutex<Option<Loaded>>,
    /// Milliseconds the most recent model load took (cold-start metric).
    pub last_load_ms: Arc<Mutex<Option<u128>>>,
}

impl KokoroSynth {
    pub fn new(model_dir: PathBuf) -> Self {
        Self {
            model_dir,
            loaded: Mutex::new(None),
            last_load_ms: Arc::new(Mutex::new(None)),
        }
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded.lock().is_some()
    }

    pub fn unload(&self) {
        *self.loaded.lock() = None;
    }

    fn path(&self, f: &str) -> String {
        self.model_dir.join(f).to_string_lossy().into_owned()
    }

    fn threads() -> i32 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(1, 8) as i32
    }

    /// Ensure the engine for `lexicon` is loaded; returns load time if it loaded now.
    fn ensure<'a>(
        &self,
        guard: &'a mut Option<Loaded>,
        lexicon: &'static str,
    ) -> Result<&'a OfflineTts, TtsError> {
        if guard.as_ref().map(|l| l.lexicon) != Some(lexicon) {
            if !is_installed(&self.model_dir) {
                return Err(TtsError::NotConfigured {
                    message: "The offline voice model isn't installed yet. Open Settings → Voices to download it.".into(),
                });
            }
            *guard = None; // free the old engine before loading a new one
            let started = Instant::now();
            let config = OfflineTtsConfig {
                model: OfflineTtsModelConfig {
                    kokoro: OfflineTtsKokoroModelConfig {
                        model: Some(self.path(MODEL_FILE)),
                        voices: Some(self.path("voices.bin")),
                        tokens: Some(self.path("tokens.txt")),
                        lexicon: Some(self.path(lexicon)),
                        data_dir: Some(self.path("espeak-ng-data")),
                        lang: Some(
                            if lexicon.contains("gb") {
                                "en-gb"
                            } else {
                                "en-us"
                            }
                            .into(),
                        ),
                        length_scale: 1.0,
                        ..Default::default()
                    },
                    num_threads: Self::threads(),
                    debug: false,
                    ..Default::default()
                },
                max_num_sentences: 1,
                ..Default::default()
            };
            let tts = OfflineTts::create(&config).ok_or_else(|| TtsError::Failed {
                message: "Couldn't load the Kokoro model. Try re-downloading it in Settings."
                    .into(),
            })?;
            let ms = started.elapsed().as_millis();
            log::info!(
                "kokoro: loaded {lexicon} in {ms} ms ({} threads)",
                Self::threads()
            );
            *self.last_load_ms.lock() = Some(ms);
            *guard = Some(Loaded { lexicon, tts });
        }
        Ok(&guard.as_ref().unwrap().tts)
    }

    /// Load the default voice's engine ahead of time and run one tiny
    /// inference, so ONNX Runtime's first-run setup isn't paid by a real read.
    pub fn preload(&self, voice_id: &str) -> Result<(), TtsError> {
        let v = voice(voice_id);
        let mut guard = self.loaded.lock();
        let tts = self.ensure(&mut guard, lexicon_for(v))?;
        let started = Instant::now();
        let config = GenerationConfig {
            sid: v.sid,
            speed: 1.0,
            ..Default::default()
        };
        let _ = tts.generate_with_config("Ready.", &config, None::<fn(&[f32], f32) -> bool>);
        log::info!(
            "kokoro: warm-up inference {} ms",
            started.elapsed().as_millis()
        );
        Ok(())
    }
}

impl Synthesizer for KokoroSynth {
    fn synthesize(&self, text: &str, params: &SynthParams) -> Result<Pcm, TtsError> {
        let v = voice(&params.voice);
        let mut guard = self.loaded.lock();
        let tts = self.ensure(&mut guard, lexicon_for(v))?;
        let config = GenerationConfig {
            sid: v.sid,
            speed: params.speed,
            ..Default::default()
        };
        let audio = tts
            .generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>)
            .ok_or_else(|| TtsError::Failed {
                message: "Kokoro produced no audio.".into(),
            })?;
        Ok(Pcm {
            samples: audio.samples().to_vec(),
            sample_rate: audio.sample_rate() as u32,
        })
    }

    fn label(&self) -> String {
        "Kokoro · offline".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_voice_falls_back_to_default() {
        assert_eq!(voice("nope").id, "af_heart");
        assert_eq!(voice("bm_george").sid, 26);
    }

    #[test]
    fn british_voices_use_british_lexicon() {
        assert_eq!(lexicon_for(voice("bf_emma")), "lexicon-gb-en.txt");
        assert_eq!(lexicon_for(voice("am_michael")), "lexicon-us-en.txt");
    }

    #[test]
    fn missing_model_reports_not_configured() {
        let k = KokoroSynth::new(PathBuf::from("Z:/definitely/not/here"));
        let p = SynthParams {
            voice: "af_heart".into(),
            style: None,
            speed: 1.0,
        };
        assert!(matches!(
            k.synthesize("hi", &p),
            Err(TtsError::NotConfigured { .. })
        ));
    }

    /// Run with `LTE_KOKORO_DIR=<model dir> cargo test kokoro_smoke -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn kokoro_smoke() {
        let dir = std::env::var("LTE_KOKORO_DIR").expect("set LTE_KOKORO_DIR");
        let k = KokoroSynth::new(PathBuf::from(dir));
        let p = SynthParams {
            voice: "af_heart".into(),
            style: None,
            speed: 1.0,
        };
        let t = Instant::now();
        k.preload("af_heart").unwrap();
        println!("load: {} ms", t.elapsed().as_millis());
        for text in [
            "I did not expect to see you here.",
            "Kubernetes, Munashe and zxqvbn are unusual words.",
        ] {
            let t = Instant::now();
            let pcm = k.synthesize(text, &p).unwrap();
            let ms = t.elapsed().as_millis();
            println!(
                "{text:?}: {ms} ms for {:.2}s audio (RTF {:.2})",
                pcm.duration_secs(),
                ms as f32 / 1000.0 / pcm.duration_secs()
            );
            assert!(pcm.duration_secs() > 0.5);
        }
    }
}
