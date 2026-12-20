//! A tiny procedural "voice": a soft melodic hum whose length follows the
//! sentence. It exercises the whole pipeline (chunking, buffering, pause,
//! replay, cancel) without any model, and is generated in code so no audio
//! files live in the repository.

use super::{Pcm, SynthParams, Synthesizer, TtsError};

pub struct SampleSynth;

const RATE: u32 = 24_000;

impl Synthesizer for SampleSynth {
    fn synthesize(&self, text: &str, params: &SynthParams) -> Result<Pcm, TtsError> {
        // Pretend to "think" a little so streaming behaviour is visible.
        std::thread::sleep(std::time::Duration::from_millis(60));
        let words = text.split_whitespace().count().max(1);
        let syllable = 0.17 / params.speed.max(0.25);
        let mut samples = Vec::new();
        let scale = [0.0f32, 2.0, 4.0, 7.0, 9.0, 12.0];
        for (i, word) in text.split_whitespace().enumerate() {
            let semis = scale[(word.len() + i) % scale.len()];
            let freq = 196.0 * 2f32.powf(semis / 12.0);
            let n = (RATE as f32 * syllable * (1.0 + word.len().min(8) as f32 / 8.0)) as usize;
            for k in 0..n {
                let t = k as f32 / RATE as f32;
                let env = (std::f32::consts::PI * k as f32 / n as f32).sin().powi(2);
                let v = (2.0 * std::f32::consts::PI * freq * t).sin() * 0.6
                    + (4.0 * std::f32::consts::PI * freq * t).sin() * 0.15;
                samples.push(v * env * 0.22);
            }
            samples.extend(std::iter::repeat_n(0.0, (RATE as f32 * 0.03) as usize));
        }
        if words == 0 {
            samples.push(0.0);
        }
        samples.extend(std::iter::repeat_n(0.0, (RATE as f32 * 0.18) as usize));
        Ok(Pcm {
            samples,
            sample_rate: RATE,
        })
    }

    fn label(&self) -> String {
        "Sample tones".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longer_text_makes_longer_audio_and_speed_shortens_it() {
        let p = |speed| SynthParams {
            voice: String::new(),
            style: None,
            speed,
        };
        let short = SampleSynth.synthesize("Hi.", &p(1.0)).unwrap();
        let long = SampleSynth
            .synthesize("This sentence is much longer.", &p(1.0))
            .unwrap();
        let fast = SampleSynth
            .synthesize("This sentence is much longer.", &p(2.0))
            .unwrap();
        assert!(long.duration_secs() > short.duration_secs());
        assert!(fast.duration_secs() < long.duration_secs());
        assert!(long.samples.iter().all(|s| s.abs() <= 1.0));
    }
}
