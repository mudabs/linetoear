//! Playback engine.
//!
//! Every read is a `Session` with a unique id. A synthesis worker stays a few
//! sentences ahead of a playback loop; both check the session's cancel flag,
//! and a new read (or Stop) cancels the previous session, so audio produced
//! late by an old session is simply dropped — it is never appended to a sink
//! that is still playing. PCM is cached per sentence so "replay sentence" is
//! instant unless the speed changed.

use crate::metrics::{LatencyRecord, Metrics};
use crate::tts::{Pcm, SynthParams, Synthesizer, TtsError};
use parking_lot::{Condvar, Mutex};
use rodio::mixer::Mixer;
use rodio::{Sink, Source};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant};

/// How many sentences beyond the one playing may be synthesised in advance.
/// Bounded so a long article doesn't burn CPU (or Azure quota) up front.
const LOOKAHEAD: usize = 3;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ReadSource {
    Selection,
    Clipboard,
    Preview,
    Fallback,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Idle,
    /// Loading the offline model (cold start).
    Loading,
    /// Waiting for the next sentence's audio.
    Buffering,
    Playing,
    Paused,
    Done,
    Error,
    /// Nothing was selected / clipboard empty.
    Empty,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerError {
    pub message: String,
    pub offer_local: bool,
    pub open_settings: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub session_id: u64,
    pub status: Status,
    pub index: usize,
    pub total: usize,
    pub sentence: String,
    pub provider: String,
    pub cloud: bool,
    pub speed: f32,
    pub source: Option<ReadSource>,
    pub error: Option<PlayerError>,
    pub hint: Option<String>,
}

impl PlayerState {
    pub fn idle(speed: f32) -> Self {
        Self {
            session_id: 0,
            status: Status::Idle,
            index: 0,
            total: 0,
            sentence: String::new(),
            provider: String::new(),
            cloud: false,
            speed,
            source: None,
            error: None,
            hint: None,
        }
    }
}

/// Everything the engine needs from the host app (window/event plumbing),
/// abstracted so the engine is testable without Tauri.
pub trait EngineHost: Send + Sync + 'static {
    fn emit_state(&self, state: &PlayerState);
    fn session_finished(&self, session_id: u64, status: Status);
}

pub struct ReadRequest {
    pub sentences: Vec<String>,
    pub synth: Arc<dyn Synthesizer>,
    pub voice: String,
    pub style: Option<String>,
    pub source: ReadSource,
    /// When the shortcut was pressed (for latency measurement).
    pub t_trigger: Option<Instant>,
    pub t_captured: Option<Instant>,
    /// True if the synthesizer must load its model before the first sentence.
    pub cold: bool,
}

struct Buffers {
    items: Vec<Option<(f32, Arc<Pcm>)>>,
    error: Option<TtsError>,
}

struct Session {
    id: u64,
    sentences: Vec<String>,
    synth: Arc<dyn Synthesizer>,
    voice: String,
    style: Option<String>,
    source: ReadSource,
    buffers: Mutex<Buffers>,
    cv: Condvar,
    current: AtomicUsize,
    cancelled: AtomicBool,
    paused: AtomicBool,
    replay: AtomicBool,
    sink: Sink,
}

impl Session {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.sink.stop();
        self.cv.notify_all();
    }
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

pub struct Engine {
    host: Arc<dyn EngineHost>,
    /// `None` until an output device is available; each read tries again.
    mixer: Mutex<Option<Mixer>>,
    current: Mutex<Option<Arc<Session>>>,
    next_id: AtomicU64,
    speed: Arc<Mutex<f32>>,
    metrics: Arc<Metrics>,
    /// Last known state, so a freshly opened window can render immediately.
    last_state: Mutex<PlayerState>,
    /// Sentences a failed session never played (for "Play locally").
    unfinished: Mutex<Option<(ReadSource, Vec<String>)>>,
}

/// Open the default output device on a dedicated thread that keeps the stream
/// alive for the life of the app, and hand back its mixer.
fn open_output() -> Result<Mixer, String> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("audio-out".into())
        .spawn(
            move || match rodio::OutputStreamBuilder::open_default_stream() {
                Ok(mut stream) => {
                    stream.log_on_drop(false);
                    let _ = tx.send(Ok(stream.mixer().clone()));
                    loop {
                        std::thread::park(); // keep `stream` alive
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(format!("No audio output device: {e}")));
                }
            },
        )
        .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

impl Engine {
    pub fn new(host: Arc<dyn EngineHost>, speed: f32, metrics: Arc<Metrics>) -> Self {
        // A PC can start without speakers; that shouldn't stop the app.
        let mixer = open_output().inspect_err(|e| log::warn!("{e}")).ok();
        Self {
            host,
            mixer: Mutex::new(mixer),
            current: Mutex::new(None),
            next_id: AtomicU64::new(1),
            speed: Arc::new(Mutex::new(speed)),
            metrics,
            last_state: Mutex::new(PlayerState::idle(speed)),
            unfinished: Mutex::new(None),
        }
    }

    fn output(&self) -> Result<Mixer, String> {
        let mut mixer = self.mixer.lock();
        if mixer.is_none() {
            *mixer = Some(open_output()?);
        }
        Ok(mixer.clone().expect("opened above"))
    }

    pub fn last_state(&self) -> PlayerState {
        self.last_state.lock().clone()
    }

    pub fn speed(&self) -> f32 {
        *self.speed.lock()
    }

    fn publish(&self, state: PlayerState) {
        *self.last_state.lock() = state.clone();
        self.host.emit_state(&state);
    }

    /// Publish a state that isn't tied to a running session (empty selection,
    /// configuration errors). Cancels whatever is playing.
    pub fn show_message(
        &self,
        status: Status,
        hint: Option<String>,
        error: Option<PlayerError>,
        source: Option<ReadSource>,
    ) -> u64 {
        self.stop_current();
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let mut s = PlayerState::idle(self.speed());
        s.session_id = id;
        s.status = status;
        s.hint = hint;
        s.error = error;
        s.source = source;
        self.publish(s);
        id
    }

    fn stop_current(&self) -> Option<u64> {
        let old = self.current.lock().take();
        old.map(|s| {
            s.cancel();
            s.id
        })
    }

    /// Start reading. Any previous session is cancelled first.
    pub fn start(self: &Arc<Self>, req: ReadRequest) -> u64 {
        self.stop_current();
        *self.unfinished.lock() = None;
        let mixer = match self.output() {
            Ok(m) => m,
            Err(message) => {
                log::warn!("{message}");
                return self.show_message(
                    Status::Error,
                    None,
                    Some(PlayerError {
                        message:
                            "No sound output found. Connect speakers or headphones, then try again."
                                .into(),
                        offer_local: false,
                        open_settings: false,
                    }),
                    Some(req.source),
                );
            }
        };
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let n = req.sentences.len();
        let session = Arc::new(Session {
            id,
            sentences: req.sentences,
            synth: req.synth,
            voice: req.voice,
            style: req.style,
            source: req.source,
            buffers: Mutex::new(Buffers {
                items: vec![None; n],
                error: None,
            }),
            cv: Condvar::new(),
            current: AtomicUsize::new(0),
            cancelled: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            replay: AtomicBool::new(false),
            sink: Sink::connect_new(&mixer),
        });
        *self.current.lock() = Some(session.clone());

        let initial = if req.cold {
            Status::Loading
        } else {
            Status::Buffering
        };
        self.publish(self.state_for(&session, initial, None));

        let worker = session.clone();
        let speed = self.speed.clone();
        std::thread::Builder::new()
            .name(format!("synth-{id}"))
            .spawn(move || synth_worker(worker, speed))
            .expect("spawn synth worker");

        let engine = self.clone();
        let t_trigger = req.t_trigger;
        let t_captured = req.t_captured;
        let cold = req.cold;
        std::thread::Builder::new()
            .name(format!("play-{id}"))
            .spawn(move || engine.play_loop(session, t_trigger, t_captured, cold))
            .expect("spawn player");
        id
    }

    fn state_for(&self, s: &Session, status: Status, error: Option<PlayerError>) -> PlayerState {
        let index = s
            .current
            .load(Ordering::SeqCst)
            .min(s.sentences.len().saturating_sub(1));
        PlayerState {
            session_id: s.id,
            status,
            index,
            total: s.sentences.len(),
            sentence: s.sentences.get(index).cloned().unwrap_or_default(),
            provider: s.synth.label(),
            cloud: s.synth.is_cloud(),
            speed: self.speed(),
            source: Some(s.source),
            error,
            hint: None,
        }
    }

    fn play_loop(
        self: Arc<Self>,
        s: Arc<Session>,
        t_trigger: Option<Instant>,
        t_captured: Option<Instant>,
        cold: bool,
    ) {
        let n = s.sentences.len();
        let mut i = 0;
        let mut first_played = false;
        'sentences: while i < n {
            if s.is_cancelled() {
                return;
            }
            s.current.store(i, Ordering::SeqCst);
            s.cv.notify_all();

            // Wait for this sentence's audio at the current speed.
            let pcm = {
                let mut announced = false;
                let mut b = s.buffers.lock();
                loop {
                    if s.is_cancelled() {
                        return;
                    }
                    let want = self.speed();
                    if let Some((sp, pcm)) = &b.items[i] {
                        if (*sp - want).abs() < 0.001 {
                            break pcm.clone();
                        }
                    }
                    if let Some(err) = b.error.clone() {
                        drop(b);
                        *self.unfinished.lock() = Some((s.source, s.sentences[i..].to_vec()));
                        let pe = PlayerError {
                            message: err.message().to_string(),
                            offer_local: err.offers_local(),
                            open_settings: matches!(
                                err,
                                TtsError::NotConfigured { .. } | TtsError::Unauthorized { .. }
                            ),
                        };
                        self.publish(self.state_for(&s, Status::Error, Some(pe)));
                        self.finish(&s, Status::Error);
                        return;
                    }
                    if !announced && first_played {
                        announced = true;
                        drop(b);
                        self.publish(self.state_for(&s, Status::Buffering, None));
                        b = s.buffers.lock();
                        continue;
                    }
                    s.cv.wait_for(&mut b, Duration::from_millis(50));
                }
            };

            let probe = if first_played {
                None
            } else {
                Some(Arc::new(OnceLock::new()))
            };
            let source = rodio::buffer::SamplesBuffer::new(1, pcm.sample_rate, pcm.samples.clone());
            if let Some(p) = &probe {
                s.sink.append(FirstSampleProbe {
                    inner: source,
                    hit: p.clone(),
                });
            } else {
                s.sink.append(source);
            }
            if s.paused.load(Ordering::SeqCst) {
                s.sink.pause();
            } else {
                s.sink.play();
            }
            let t_appended = Instant::now();
            let status = if s.paused.load(Ordering::SeqCst) {
                Status::Paused
            } else {
                Status::Playing
            };
            self.publish(self.state_for(&s, status, None));

            // Wait until this sentence finishes (or replay / cancel).
            loop {
                if s.is_cancelled() {
                    return;
                }
                if let Some(p) = &probe {
                    if !first_played {
                        if let Some(t_audible) = p.get() {
                            first_played = true;
                            self.record_latency(
                                &s, t_trigger, t_captured, t_appended, *t_audible, cold, &pcm,
                            );
                        }
                    }
                }
                if s.replay.swap(false, Ordering::SeqCst) {
                    s.sink.clear(); // also pauses
                    continue 'sentences; // same i — buffer reused if speed unchanged
                }
                if s.sink.empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            if probe.is_some() && !first_played {
                first_played = true; // device never reported (shouldn't happen)
            }
            i += 1;
        }
        if !s.is_cancelled() {
            self.publish(self.state_for(&s, Status::Done, None));
            self.finish(&s, Status::Done);
        }
    }

    fn finish(&self, s: &Session, status: Status) {
        let mut cur = self.current.lock();
        if cur.as_ref().map(|c| c.id) == Some(s.id) {
            *cur = None;
        }
        drop(cur);
        self.host.session_finished(s.id, status);
    }

    #[allow(clippy::too_many_arguments)]
    fn record_latency(
        &self,
        s: &Session,
        t_trigger: Option<Instant>,
        t_captured: Option<Instant>,
        t_appended: Instant,
        t_audible: Instant,
        cold: bool,
        pcm: &Pcm,
    ) {
        let base = t_trigger.unwrap_or(t_appended);
        let ms = |t: Instant| t.saturating_duration_since(base).as_secs_f64() * 1000.0;
        // Offset of the first non-silent sample: the model pads a little silence.
        let lead = pcm.samples.iter().position(|v| v.abs() > 0.01).unwrap_or(0) as f64
            / pcm.sample_rate.max(1) as f64
            * 1000.0;
        let rec = LatencyRecord {
            at_unix_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
            provider: s.synth.label(),
            source: format!("{:?}", s.source).to_lowercase(),
            cold,
            first_sentence_chars: s.sentences.first().map(|t| t.chars().count()).unwrap_or(0),
            capture_ms: t_captured.map(ms),
            first_audio_queued_ms: ms(t_appended),
            first_sample_played_ms: ms(t_audible),
            leading_silence_ms: lead,
            speech_audible_ms: ms(t_audible) + lead,
        };
        log::info!(
            "latency: {}",
            serde_json::to_string(&rec).unwrap_or_default()
        );
        self.metrics.push(rec);
    }

    // ---- controls -------------------------------------------------------

    fn with_current<T>(&self, f: impl FnOnce(&Arc<Session>) -> T) -> Option<T> {
        self.current.lock().as_ref().map(f)
    }

    pub fn toggle_pause(&self) {
        self.with_current(|s| {
            let paused = !s.paused.load(Ordering::SeqCst);
            s.paused.store(paused, Ordering::SeqCst);
            if paused {
                s.sink.pause()
            } else {
                s.sink.play()
            }
            let st = if paused {
                Status::Paused
            } else {
                Status::Playing
            };
            self.publish(self.state_for(s, st, None));
        });
    }

    pub fn replay_sentence(&self) {
        self.with_current(|s| {
            s.replay.store(true, Ordering::SeqCst);
            s.cv.notify_all();
        });
    }

    pub fn stop(&self) {
        if let Some(id) = self.stop_current() {
            let mut st = PlayerState::idle(self.speed());
            st.session_id = id;
            st.status = Status::Idle;
            self.publish(st);
            self.host.session_finished(id, Status::Idle);
        }
    }

    /// Change speed. Sentences not yet played are re-synthesised at the new
    /// speed; the sentence currently playing finishes at the old one.
    pub fn set_speed(&self, speed: f32) -> f32 {
        let speed = crate::settings::clamp_speed(speed);
        *self.speed.lock() = speed;
        let state = self.with_current(|s| {
            s.cv.notify_all();
            let st = if s.paused.load(Ordering::SeqCst) {
                Status::Paused
            } else {
                Status::Playing
            };
            self.state_for(s, st, None)
        });
        match state {
            Some(st) => self.publish(st),
            None => {
                let mut st = self.last_state();
                st.speed = speed;
                self.publish(st);
            }
        }
        speed
    }

    /// The sentences a failed session didn't get to — used to continue
    /// locally after a cloud failure.
    pub fn take_unfinished(&self) -> Option<(ReadSource, Vec<String>)> {
        self.unfinished.lock().take()
    }
}

fn synth_worker(s: Arc<Session>, speed: Arc<Mutex<f32>>) {
    loop {
        if s.is_cancelled() {
            return;
        }
        let (target, sp) = {
            let mut b = s.buffers.lock();
            let sp = *speed.lock();
            let cur = s.current.load(Ordering::SeqCst);
            let end = (cur + 1 + LOOKAHEAD).min(s.sentences.len());
            let want = (cur..end).find(|&i| match &b.items[i] {
                Some((bsp, _)) => (bsp - sp).abs() >= 0.001,
                None => true,
            });
            match want {
                Some(i) => (i, sp),
                None => {
                    // Nothing to do right now; wake on progress, speed change or cancel.
                    s.cv.wait_for(&mut b, Duration::from_millis(100));
                    continue;
                }
            }
        };
        let params = SynthParams {
            voice: s.voice.clone(),
            style: s.style.clone(),
            speed: sp,
        };
        let result = s.synth.synthesize(&s.sentences[target], &params);
        if s.is_cancelled() {
            return; // late audio from a cancelled session is discarded here
        }
        let mut b = s.buffers.lock();
        match result {
            Ok(pcm) => b.items[target] = Some((sp, Arc::new(pcm))),
            Err(e) => {
                log::warn!("synthesis failed: {e}");
                b.error = Some(e);
                s.cv.notify_all();
                return;
            }
        }
        s.cv.notify_all();
    }
}

/// Wraps a source and records the instant the audio device first pulls a
/// sample from it — the closest observable point to "speech is audible".
struct FirstSampleProbe<S> {
    inner: S,
    hit: Arc<OnceLock<Instant>>,
}

impl<S: Source> Iterator for FirstSampleProbe<S> {
    type Item = S::Item;
    fn next(&mut self) -> Option<Self::Item> {
        let v = self.inner.next();
        if v.is_some() && self.hit.get().is_none() {
            let _ = self.hit.set(Instant::now());
        }
        v
    }
}

impl<S: Source> Source for FirstSampleProbe<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}
