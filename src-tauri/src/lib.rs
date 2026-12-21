//! Line to Ear — highlight text, hear it aloud.

mod capture;
mod engine;
mod metrics;
mod models;
mod secrets;
mod settings;
mod shortcuts;
mod ssml;
mod text;
mod tts;
mod window;

use engine::{Engine, EngineHost, PlayerError, PlayerState, ReadRequest, ReadSource, Status};
use metrics::Metrics;
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use settings::{Provider, Settings};
use shortcuts::{Action, Shortcuts};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tts::azure::{AzureSynth, AzureVoice};
use tts::kokoro::{self, KokoroSynth};
use tts::sample::SampleSynth;
use tts::{Synthesizer, TtsError};

/// The sentence the Azure audition compares deliveries with.
pub const AUDITION_SENTENCE: &str = "I did not expect to see you here.";

pub struct AppState {
    config_dir: PathBuf,
    models_root: PathBuf,
    kokoro_dir: PathBuf,
    settings: RwLock<Settings>,
    engine: Arc<Engine>,
    kokoro: Arc<KokoroSynth>,
    shortcuts: Shortcuts,
    metrics: Arc<Metrics>,
    download_cancel: Mutex<Option<Arc<AtomicBool>>>,
    azure: Mutex<Option<(String, String, Arc<AzureSynth>)>>,
    hide_token: AtomicU64,
    ui_tx: Mutex<std::sync::mpsc::Sender<UiJob>>,
    first_run: bool,
}

fn st(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

// ---- player visibility ---------------------------------------------------

type UiJob = Box<dyn FnOnce(&AppHandle) + Send>;

/// Run a window/shortcut operation on the UI worker thread, in order.
/// Registering hotkeys synchronises with the main thread, so doing this work
/// *on* the main thread (or while it waits on a lock we hold) can deadlock.
fn ui_op(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let _ = st(app).ui_tx.lock().send(Box::new(f));
}

fn spawn_ui_worker(app: AppHandle) -> std::sync::mpsc::Sender<UiJob> {
    let (tx, rx) = std::sync::mpsc::channel::<UiJob>();
    std::thread::Builder::new()
        .name("ui-worker".into())
        .spawn(move || {
            for job in rx {
                job(&app);
            }
        })
        .expect("ui worker");
    tx
}

fn show_player(app: &AppHandle) {
    st(app).hide_token.fetch_add(1, Ordering::SeqCst);
    ui_op(app, |app| {
        let s = st(app);
        if !window::player_visible(app) {
            window::show_player(app);
            log::info!("ui: player shown");
        }
        if s.settings.read().playback_hotkeys {
            s.shortcuts.enable_playback_keys(app, on_action);
        }
    });
}

fn hide_player(app: &AppHandle) {
    st(app).hide_token.fetch_add(1, Ordering::SeqCst);
    ui_op(app, |app| {
        st(app).shortcuts.disable_playback_keys(app);
        window::hide_player(app);
        log::info!("ui: player hidden");
    });
}

/// Hide after `delay` unless something else showed the player meanwhile.
fn hide_player_later(app: &AppHandle, delay: Duration) {
    let token = st(app).hide_token.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        if st(&app).hide_token.load(Ordering::SeqCst) == token {
            hide_player(&app);
        }
    });
}

struct Host {
    app: AppHandle,
}

impl EngineHost for Host {
    fn emit_state(&self, state: &PlayerState) {
        let _ = self.app.emit("player-state", state);
    }

    fn session_finished(&self, session_id: u64, status: Status) {
        log::info!("session {session_id} finished: {status:?}");
        let app = self.app.clone();
        let s = st(&app);
        let last = s.engine.last_state();
        if last.session_id != session_id {
            return;
        }
        let from_preview = last.source == Some(ReadSource::Preview);
        match status {
            Status::Done if !from_preview => hide_player_later(&app, Duration::from_millis(1400)),
            Status::Idle if !from_preview => hide_player(&app),
            Status::Error => {
                let offer = last.error.as_ref().map(|e| e.offer_local).unwrap_or(false);
                if offer && !from_preview && s.settings.read().auto_fallback_local {
                    let a = app.clone();
                    std::thread::spawn(move || {
                        let _ = play_locally_impl(&a);
                    });
                }
            }
            _ => {}
        }
    }
}

// ---- reading -------------------------------------------------------------

fn error_state(
    app: &AppHandle,
    message: impl Into<String>,
    open_settings: bool,
    source: ReadSource,
) {
    if source != ReadSource::Preview {
        show_player(app);
    }
    st(app).engine.show_message(
        Status::Error,
        None,
        Some(PlayerError {
            message: message.into(),
            offer_local: false,
            open_settings,
        }),
        Some(source),
    );
}

fn azure_synth(app: &AppHandle) -> Result<Arc<AzureSynth>, String> {
    let s = st(app);
    let region = s.settings.read().azure_region.clone();
    let key = secrets::azure_key().ok_or("Add your Azure Speech key in Settings → Expressive.")?;
    let mut cache = s.azure.lock();
    if let Some((r, k, synth)) = cache.as_ref() {
        if *r == region && *k == key {
            return Ok(synth.clone());
        }
    }
    let synth = Arc::new(AzureSynth::new(region.clone(), key.clone()));
    *cache = Some((region, key, synth.clone()));
    Ok(synth)
}

struct Choice {
    synth: Arc<dyn Synthesizer>,
    voice: String,
    style: Option<String>,
    cold: bool,
}

fn choose(app: &AppHandle, provider: Provider) -> Result<Choice, (String, bool)> {
    let s = st(app);
    let cfg = s.settings.read().clone();
    match provider {
        Provider::Sample => Ok(Choice {
            synth: Arc::new(SampleSynth),
            voice: String::new(),
            style: None,
            cold: false,
        }),
        Provider::Kokoro => {
            if !kokoro::is_installed(&s.kokoro_dir) {
                return Err(("The offline voice isn't installed yet. Open Settings → Voices to download it (about 350 MB, once).".into(), true));
            }
            Ok(Choice {
                synth: s.kokoro.clone(),
                voice: cfg.kokoro_voice,
                style: None,
                cold: !s.kokoro.is_loaded(),
            })
        }
        Provider::Azure => {
            if !cfg.azure_consent {
                return Err(("Expressive voices send the text you read to Microsoft Azure. Confirm this in Settings → Expressive first.".into(), true));
            }
            let synth = azure_synth(app).map_err(|e| (e, true))?;
            Ok(Choice {
                synth,
                voice: cfg.azure_voice,
                style: Some(cfg.azure_style),
                cold: false,
            })
        }
    }
}

fn start_chunks(
    app: &AppHandle,
    chunks: Vec<String>,
    source: ReadSource,
    choice: Choice,
    t_trigger: Option<Instant>,
    t_captured: Option<Instant>,
) -> u64 {
    if source != ReadSource::Preview {
        show_player(app);
    }
    st(app).engine.start(ReadRequest {
        sentences: chunks,
        synth: choice.synth,
        voice: choice.voice,
        style: choice.style,
        source,
        t_trigger,
        t_captured,
        cold: choice.cold,
    })
}

fn read_text_with(
    app: &AppHandle,
    raw: &str,
    source: ReadSource,
    provider: Provider,
    t_trigger: Option<Instant>,
    t_captured: Option<Instant>,
) -> Result<u64, String> {
    let chunks = text::plan_chunks(&text::normalize(raw));
    if chunks.is_empty() {
        return Err("Nothing to read".into());
    }
    match choose(app, provider) {
        Ok(choice) => Ok(start_chunks(
            app, chunks, source, choice, t_trigger, t_captured,
        )),
        Err((msg, open_settings)) => {
            error_state(app, msg.clone(), open_settings, source);
            Err(msg)
        }
    }
}

/// Shortcut / tray entry point.
fn read_from(app: &AppHandle, source: ReadSource, t_trigger: Instant) {
    let s = st(app);
    let clip_key = s
        .shortcuts
        .status()
        .clipboard
        .active
        .unwrap_or_else(|| "the Read Clipboard shortcut".into());
    let captured = match source {
        ReadSource::Clipboard => match capture::clipboard() {
            Ok(Some(t)) => Ok(t),
            Ok(None) => Err("The clipboard has no text. Copy something first.".to_string()),
            Err(e) => Err(format!("Couldn't read the clipboard: {e}")),
        },
        _ => match capture::selection(Duration::from_millis(1500)) {
            capture::Captured::Text(t) => Ok(t),
            capture::Captured::Nothing => Err(format!("No selected text found here. This app may not share its selection — copy it (Ctrl+C) and press {clip_key}.")),
            capture::Captured::TimedOut => Err(format!("This app didn't answer in time. Copy the text and press {clip_key}.")),
        },
    };
    let t_captured = Instant::now();
    match &captured {
        Ok(t) => log::info!("capture: {} chars from {source:?}", t.chars().count()),
        Err(_) => log::info!("capture: nothing from {source:?}"),
    }
    match captured {
        Ok(text) => {
            let provider = s.settings.read().provider;
            let _ = read_text_with(
                app,
                &text,
                source,
                provider,
                Some(t_trigger),
                Some(t_captured),
            );
        }
        Err(hint) => {
            show_player(app);
            s.engine
                .show_message(Status::Empty, Some(hint), None, Some(source));
            hide_player_later(app, Duration::from_millis(5000));
        }
    }
}

fn play_locally_impl(app: &AppHandle) -> Result<u64, String> {
    let s = st(app);
    let (source, chunks) = s.engine.take_unfinished().ok_or("Nothing to continue")?;
    let provider = if kokoro::is_installed(&s.kokoro_dir) {
        Provider::Kokoro
    } else {
        Provider::Sample
    };
    let choice = choose(app, provider).map_err(|(m, _)| m)?;
    let source = if source == ReadSource::Preview {
        source
    } else {
        ReadSource::Fallback
    };
    Ok(start_chunks(app, chunks, source, choice, None, None))
}

fn adjust_speed(app: &AppHandle, delta: f32) {
    let s = st(app);
    let speed = s.engine.set_speed(s.engine.speed() + delta);
    let mut cfg = s.settings.write();
    cfg.speed = speed;
    let _ = cfg.save(&s.config_dir);
}

fn on_action(app: &AppHandle, action: Action) {
    let t = Instant::now();
    log::info!("action: {action:?}");
    let app = app.clone();
    match action {
        Action::ReadSelection => {
            std::thread::spawn(move || read_from(&app, ReadSource::Selection, t));
        }
        Action::ReadClipboard => {
            std::thread::spawn(move || read_from(&app, ReadSource::Clipboard, t));
        }
        Action::TogglePause => st(&app).engine.toggle_pause(),
        Action::Replay => st(&app).engine.replay_sentence(),
        Action::Stop => {
            st(&app).engine.stop();
            hide_player(&app);
        }
        Action::SpeedUp => adjust_speed(&app, 0.1),
        Action::SpeedDown => adjust_speed(&app, -0.1),
    }
}

// ---- commands ------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModelStatus {
    installed: bool,
    loaded: bool,
    last_load_ms: Option<u128>,
    title: &'static str,
    download_bytes: u64,
    disk_bytes: u64,
    license: &'static str,
    downloading: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AzureStatus {
    has_key: bool,
    masked_key: Option<String>,
    region: String,
    consent: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VoiceDeliveries {
    voice: AzureVoice,
    deliveries: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: &'static str,
    first_run: bool,
    audition_sentence: &'static str,
    kokoro_voices: &'static [kokoro::KokoroVoice],
    featured_azure_voices: &'static [&'static str],
    playback_keys: Vec<(&'static str, Action)>,
    log_dir: Option<String>,
}

#[tauri::command]
fn get_settings(app: AppHandle) -> Settings {
    st(&app).settings.read().clone()
}

/// Save non-shortcut settings (shortcuts go through `set_shortcut`).
#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let s = st(&app);
    let mut next = settings.sanitized();
    {
        let cur = s.settings.read();
        next.read_shortcut = cur.read_shortcut.clone();
        next.clipboard_shortcut = cur.clipboard_shortcut.clone();
    }
    if (next.speed - s.engine.speed()).abs() > 0.001 {
        s.engine.set_speed(next.speed);
    }
    let voice_changed = next.kokoro_voice != s.settings.read().kokoro_voice;
    next.save(&s.config_dir).map_err(|e| e.to_string())?;
    *s.settings.write() = next.clone();
    if !next.playback_hotkeys {
        ui_op(&app, |app| st(app).shortcuts.disable_playback_keys(app));
    }
    if voice_changed && next.preload_model && kokoro::is_installed(&s.kokoro_dir) {
        let k = s.kokoro.clone();
        let v = next.kokoro_voice.clone();
        std::thread::spawn(move || {
            let _ = k.preload(&v);
        });
    }
    let _ = app.emit("settings-changed", &next);
    Ok(next)
}

#[tauri::command]
fn set_shortcut(
    app: AppHandle,
    which: String,
    accel: String,
) -> Result<shortcuts::ShortcutsStatus, String> {
    let s = st(&app);
    let clipboard = which == "clipboard";
    let canonical = s.shortcuts.rebind(&app, &accel, clipboard, on_action)?;
    let mut cfg = s.settings.write();
    if clipboard {
        cfg.clipboard_shortcut = canonical
    } else {
        cfg.read_shortcut = canonical
    }
    cfg.save(&s.config_dir).map_err(|e| e.to_string())?;
    drop(cfg);
    update_tray_tooltip(&app);
    Ok(s.shortcuts.status())
}

#[tauri::command]
fn get_shortcut_status(app: AppHandle) -> shortcuts::ShortcutsStatus {
    st(&app).shortcuts.status()
}

#[tauri::command]
fn get_player_state(app: AppHandle) -> PlayerState {
    st(&app).engine.last_state()
}

#[tauri::command]
fn player_command(app: AppHandle, cmd: String, value: Option<f32>) -> Result<(), String> {
    let s = st(&app);
    match cmd.as_str() {
        "toggle" => s.engine.toggle_pause(),
        "replay" => s.engine.replay_sentence(),
        "stop" => {
            s.engine.stop();
            hide_player(&app);
        }
        "dismiss" => {
            s.engine.stop();
            hide_player(&app);
        }
        "speed" => {
            let v = value.ok_or("missing speed")?;
            adjust_speed(&app, v - s.engine.speed());
        }
        "faster" => adjust_speed(&app, 0.1),
        "slower" => adjust_speed(&app, -0.1),
        "settings" => window::show_settings(&app),
        other => return Err(format!("unknown command {other}")),
    }
    Ok(())
}

#[tauri::command]
fn read_text(app: AppHandle, text: String) -> Result<u64, String> {
    // Timed from when the command arrives, so Diagnostics shows real cold/warm figures.
    let t = Instant::now();
    let provider = st(&app).settings.read().provider;
    read_text_with(
        &app,
        &text,
        ReadSource::Clipboard,
        provider,
        Some(t),
        Some(t),
    )
}

#[tauri::command]
fn trigger(app: AppHandle, action: String) {
    match action.as_str() {
        "selection" => on_action(&app, Action::ReadSelection),
        "clipboard" => on_action(&app, Action::ReadClipboard),
        _ => {}
    }
}

#[tauri::command]
fn play_locally(app: AppHandle) -> Result<u64, String> {
    play_locally_impl(&app)
}

#[tauri::command]
fn preview_kokoro(app: AppHandle, voice: String) -> Result<u64, String> {
    let v = kokoro::voice(&voice);
    let mut choice = choose(&app, Provider::Kokoro).map_err(|(m, _)| m)?;
    choice.voice = v.id.to_string();
    let line = format!(
        "Hi, I'm {}. Highlight any text, press the shortcut, and I'll read it to you.",
        v.name
    );
    Ok(start_chunks(
        &app,
        text::plan_chunks(&line),
        ReadSource::Preview,
        choice,
        None,
        None,
    ))
}

#[tauri::command]
fn preview_sample(app: AppHandle) -> u64 {
    let Ok(choice) = choose(&app, Provider::Sample) else {
        unreachable!("the sample voice needs no setup")
    };
    start_chunks(
        &app,
        text::plan_chunks("This is the built in sample voice. It hums instead of speaking."),
        ReadSource::Preview,
        choice,
        None,
        None,
    )
}

#[tauri::command]
fn stop_preview(app: AppHandle) {
    st(&app).engine.stop();
}

#[tauri::command]
fn azure_status() -> AzureStatus {
    // region/consent are filled by the frontend from settings; key state here.
    let key = secrets::azure_key();
    AzureStatus {
        has_key: key.is_some(),
        masked_key: key.as_deref().map(secrets::masked),
        region: String::new(),
        consent: false,
    }
}

#[tauri::command]
fn azure_set_key(app: AppHandle, key: String) -> Result<AzureStatus, String> {
    secrets::set_azure_key(&key)?;
    *st(&app).azure.lock() = None;
    Ok(azure_status())
}

#[tauri::command]
fn azure_clear_key(app: AppHandle) -> Result<AzureStatus, String> {
    secrets::clear_azure_key()?;
    *st(&app).azure.lock() = None;
    Ok(azure_status())
}

/// Verify key + region and return the featured voices with the deliveries
/// each one really supports (from the service's own voice list).
#[tauri::command]
async fn azure_voices(app: AppHandle) -> Result<Vec<VoiceDeliveries>, TtsError> {
    let synth = azure_synth(&app).map_err(|message| TtsError::NotConfigured { message })?;
    let all = tauri::async_runtime::spawn_blocking(move || synth.list_voices())
        .await
        .map_err(|e| TtsError::Failed {
            message: e.to_string(),
        })??;
    Ok(tts::azure::FEATURED_VOICES
        .iter()
        .filter_map(|name| all.iter().find(|v| v.short_name == *name))
        .map(|v| VoiceDeliveries {
            voice: v.clone(),
            deliveries: tts::azure::deliveries_for(v),
        })
        .collect())
}

/// Play the audition sentence with a given Azure voice + delivery.
#[tauri::command]
fn azure_audition(app: AppHandle, voice: String, style: String) -> Result<u64, String> {
    let synth = azure_synth(&app)?;
    let choice = Choice {
        synth,
        voice,
        style: Some(style),
        cold: false,
    };
    Ok(start_chunks(
        &app,
        vec![AUDITION_SENTENCE.to_string()],
        ReadSource::Preview,
        choice,
        None,
        None,
    ))
}

#[tauri::command]
fn model_status(app: AppHandle) -> ModelStatus {
    let s = st(&app);
    let installed = kokoro::is_installed(&s.kokoro_dir);
    let last_load_ms = *s.kokoro.last_load_ms.lock();
    let downloading = s.download_cancel.lock().is_some();
    ModelStatus {
        installed,
        loaded: s.kokoro.is_loaded(),
        last_load_ms,
        title: models::KOKORO.title,
        download_bytes: models::KOKORO.size,
        disk_bytes: if installed {
            models::dir_size(&s.kokoro_dir)
        } else {
            0
        },
        license: models::KOKORO.license,
        downloading,
    }
}

#[tauri::command]
fn download_model(app: AppHandle) -> Result<(), String> {
    let s = st(&app);
    let cancel = {
        let mut slot = s.download_cancel.lock();
        if slot.is_some() {
            return Err("Already downloading".into());
        }
        let c = Arc::new(AtomicBool::new(false));
        *slot = Some(c.clone());
        c
    };
    let root = s.models_root.clone();
    let app2 = app.clone();
    std::thread::spawn(move || {
        let emitter = app2.clone();
        let result = models::install(&models::KOKORO, &root, cancel, move |p| {
            let _ = emitter.emit("model-progress", &p);
        });
        let s = st(&app2);
        *s.download_cancel.lock() = None;
        if result.is_ok() {
            s.kokoro.unload();
            let preload = s.settings.read().preload_model;
            if preload {
                let v = s.settings.read().kokoro_voice.clone();
                let _ = s.kokoro.preload(&v);
            }
            let _ = app2.emit(
                "model-progress",
                &models::Progress {
                    stage: "ready",
                    received: 0,
                    total: 0,
                    message: None,
                },
            );
        }
    });
    Ok(())
}

#[tauri::command]
fn cancel_download(app: AppHandle) {
    if let Some(c) = st(&app).download_cancel.lock().as_ref() {
        c.store(true, Ordering::SeqCst);
    }
}

#[tauri::command]
fn delete_model(app: AppHandle) -> Result<(), String> {
    let s = st(&app);
    s.engine.stop();
    s.kokoro.unload();
    if std::env::var_os("LTE_KOKORO_DIR").is_some() {
        return Err("Model directory is overridden by LTE_KOKORO_DIR; not deleting it.".into());
    }
    models::remove(&s.models_root, &models::KOKORO)
}

#[tauri::command]
fn latency_records(app: AppHandle) -> Vec<metrics::LatencyRecord> {
    st(&app).metrics.recent()
}

#[tauri::command]
fn unload_model(app: AppHandle) {
    st(&app).kokoro.unload();
}

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        first_run: st(&app).first_run,
        audition_sentence: AUDITION_SENTENCE,
        kokoro_voices: kokoro::VOICES,
        featured_azure_voices: tts::azure::FEATURED_VOICES,
        playback_keys: shortcuts::PLAYBACK_KEYS.to_vec(),
        log_dir: app
            .path()
            .app_log_dir()
            .ok()
            .map(|p| p.to_string_lossy().into_owned()),
    }
}

// ---- tray ----------------------------------------------------------------

fn update_tray_tooltip(app: &AppHandle) {
    let status = st(app).shortcuts.status();
    let read = status.read.active.unwrap_or_else(|| "no shortcut".into());
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(format!("Line to Ear — {read} reads the selection")));
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let status = st(app).shortcuts.status();
    let label = |name: &str, key: &Option<String>| match key {
        Some(k) => format!("{name}\t{k}"),
        None => name.to_string(),
    };
    let read = MenuItem::with_id(
        app,
        "read",
        label("Read selection", &status.read.active),
        true,
        None::<&str>,
    )?;
    let clip = MenuItem::with_id(
        app,
        "clipboard",
        label("Read clipboard", &status.clipboard.active),
        true,
        None::<&str>,
    )?;
    let stop = MenuItem::with_id(app, "stop", "Stop", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Line to Ear", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &read,
            &clip,
            &stop,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("icon"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "read" => {
                // Give focus back to the previous app before capturing.
                let a = app.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(250));
                    read_from(&a, ReadSource::Selection, Instant::now());
                });
            }
            "clipboard" => on_action(app, Action::ReadClipboard),
            "stop" => on_action(app, Action::Stop),
            "settings" => window::show_settings(app),
            "quit" => {
                st(app).engine.stop();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                window::show_settings(tray.app_handle());
            }
        })
        .build(app)?;
    update_tray_tooltip(app);
    Ok(())
}

// ---- app -----------------------------------------------------------------

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            window::show_settings(app);
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(2_000_000)
                .build(),
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_local_data_dir()?;
            let log_dir = app.path().app_log_dir().ok();
            let first_run = !Settings::path(&config_dir).exists();
            let settings = Settings::load(&config_dir);
            let models_root = data_dir.join("models");
            let kokoro_dir = std::env::var_os("LTE_KOKORO_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| models::model_dir(&models_root, &models::KOKORO));
            let metrics = Arc::new(Metrics::new(log_dir.map(|d| d.join("latency.jsonl"))));
            let host = Arc::new(Host {
                app: handle.clone(),
            });
            let engine = Arc::new(Engine::new(host, settings.speed, metrics.clone()).map_err(
                |e| {
                    log::error!("{e}");
                    e
                },
            )?);
            let kokoro = Arc::new(KokoroSynth::new(kokoro_dir.clone()));
            if first_run {
                let _ = settings.save(&config_dir);
            }
            app.manage(AppState {
                config_dir,
                models_root,
                kokoro_dir: kokoro_dir.clone(),
                settings: RwLock::new(settings.clone()),
                engine,
                kokoro: kokoro.clone(),
                shortcuts: Shortcuts::new(),
                metrics,
                download_cancel: Mutex::new(None),
                azure: Mutex::new(None),
                hide_token: AtomicU64::new(0),
                ui_tx: Mutex::new(spawn_ui_worker(handle.clone())),
                first_run,
            });

            // Create windows only now: their pages call commands that need
            // AppState, and bundled assets can load before `setup` finishes.
            for cfg in app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(&handle, &cfg)?.build()?;
            }

            let s = st(&handle);
            s.shortcuts
                .register_with_fallbacks(&handle, &settings.read_shortcut, false, on_action);
            s.shortcuts.register_with_fallbacks(
                &handle,
                &settings.clipboard_shortcut,
                true,
                on_action,
            );
            build_tray(&handle)?;
            window::init_player(&handle);
            window::style_settings_frame(&handle);

            if settings.preload_model
                && kokoro::is_installed(&kokoro_dir)
                && std::env::var_os("LTE_NO_PRELOAD").is_none()
            {
                let voice = settings.kokoro_voice.clone();
                std::thread::spawn(move || {
                    if let Err(e) = kokoro.preload(&voice) {
                        log::warn!("preload failed: {e}");
                    }
                });
            }

            let status = s.shortcuts.status();
            let shortcut_problem = status.read.error.is_some() || status.clipboard.error.is_some();
            if first_run
                || shortcut_problem
                || (settings.provider == Provider::Kokoro && !kokoro::is_installed(&kokoro_dir))
            {
                window::show_settings(&handle);
            }
            Ok(())
        })
        .on_window_event(|w, ev| match ev {
            WindowEvent::CloseRequested { api, .. } => {
                // Windows hide instead of closing; the app lives in the tray.
                api.prevent_close();
                let _ = w.hide();
                if w.label() == window::PLAYER {
                    let app = w.app_handle();
                    st(app).engine.stop();
                }
            }
            WindowEvent::ThemeChanged(_) if w.label() == window::SETTINGS => {
                window::style_settings_frame(w.app_handle());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            set_shortcut,
            get_shortcut_status,
            get_player_state,
            player_command,
            read_text,
            trigger,
            play_locally,
            preview_kokoro,
            preview_sample,
            stop_preview,
            azure_status,
            azure_set_key,
            azure_clear_key,
            azure_voices,
            azure_audition,
            model_status,
            download_model,
            cancel_download,
            delete_model,
            latency_records,
            unload_model,
            app_info,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Line to Ear")
        .run(|_app, event| {
            if let RunEvent::ExitRequested { api, code, .. } = event {
                // Closing the last window must not quit a tray app.
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
