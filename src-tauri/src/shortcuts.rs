//! Global shortcuts: the configurable Read Selection / Read Clipboard keys
//! (with conflict detection and fallbacks), plus playback keys that exist only
//! while the player is on screen.

use parking_lot::Mutex;
use serde::Serialize;
use std::str::FromStr;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    ReadSelection,
    ReadClipboard,
    TogglePause,
    Replay,
    Stop,
    SpeedUp,
    SpeedDown,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutStatus {
    pub requested: String,
    /// What is actually registered (may be a fallback), if anything.
    pub active: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutsStatus {
    pub read: ShortcutStatus,
    pub clipboard: ShortcutStatus,
}

pub const READ_FALLBACKS: &[&str] = &["Ctrl+Alt+R", "Ctrl+Alt+E", "Ctrl+Shift+F12"];
pub const CLIPBOARD_FALLBACKS: &[&str] =
    &["Ctrl+Alt+Shift+R", "Ctrl+Alt+Shift+E", "Ctrl+Shift+F11"];

/// Playback keys, registered only while the player is visible. Chosen to
/// avoid bare Space/Esc and Ctrl+Alt+arrows (display rotation on some PCs).
pub const PLAYBACK_KEYS: &[(&str, Action)] = &[
    ("Ctrl+Alt+P", Action::TogglePause),
    ("Ctrl+Alt+B", Action::Replay),
    ("Ctrl+Alt+X", Action::Stop),
    ("Ctrl+Alt+Equal", Action::SpeedUp),
    ("Ctrl+Alt+Minus", Action::SpeedDown),
];

/// Normalise a user-typed accelerator ("ctrl + alt + r") to the canonical
/// form we store and display ("Ctrl+Alt+R"), or explain why it's unusable.
pub fn normalize(accel: &str) -> Result<String, String> {
    let parts: Vec<String> = accel
        .split('+')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return Err("Empty shortcut".into());
    }
    let (mut ctrl, mut alt, mut shift, mut win) = (false, false, false, false);
    let mut key: Option<String> = None;
    for p in &parts {
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "commandorcontrol" | "cmdorctrl" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "win" | "super" | "meta" | "cmd" | "command" => win = true,
            _ => {
                if key.is_some() {
                    return Err("Use one key plus modifiers".into());
                }
                key = Some(canonical_key(p));
            }
        }
    }
    let key = key.ok_or("Add a key after the modifiers")?;
    let is_function_key = key.len() >= 2 && key.starts_with('F') && key[1..].parse::<u8>().is_ok();
    if !(ctrl || alt || win) && !is_function_key {
        return Err("Include Ctrl, Alt or Win so normal typing isn't intercepted".into());
    }
    let mut out = Vec::new();
    if ctrl {
        out.push("Ctrl".to_string())
    }
    if alt {
        out.push("Alt".to_string())
    }
    if shift {
        out.push("Shift".to_string())
    }
    if win {
        out.push("Win".to_string())
    }
    out.push(key);
    let s = out.join("+");
    to_shortcut(&s)?;
    Ok(s)
}

fn canonical_key(k: &str) -> String {
    let lower = k.to_ascii_lowercase();
    match lower.as_str() {
        "=" | "equal" | "plus" => "Equal".into(),
        "-" | "minus" => "Minus".into(),
        "space" | " " => "Space".into(),
        "," | "comma" => "Comma".into(),
        "." | "period" => "Period".into(),
        "/" | "slash" => "Slash".into(),
        ";" | "semicolon" => "Semicolon".into(),
        _ if lower.len() == 1 => lower.to_ascii_uppercase(),
        _ => {
            let mut c = lower.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        }
    }
}

fn to_shortcut(canonical: &str) -> Result<Shortcut, String> {
    let plugin_form = canonical.replace("Ctrl", "Control").replace("Win", "Super");
    Shortcut::from_str(&plugin_form)
        .map_err(|e| format!("Unrecognised shortcut {canonical:?}: {e}"))
}

pub struct Shortcuts {
    pub status: Mutex<ShortcutsStatus>,
    playback_active: Mutex<Vec<Shortcut>>,
}

impl Shortcuts {
    pub fn new() -> Self {
        Self {
            status: Mutex::new(ShortcutsStatus::default()),
            playback_active: Mutex::new(Vec::new()),
        }
    }

    pub fn status(&self) -> ShortcutsStatus {
        self.status.lock().clone()
    }

    fn try_register(
        app: &AppHandle,
        canonical: &str,
        action: Action,
        on: fn(&AppHandle, Action),
    ) -> Result<(), String> {
        let sc = to_shortcut(canonical)?;
        if app.global_shortcut().is_registered(sc) {
            return Err(format!("{canonical} is already used by Line to Ear"));
        }
        let uses_alt = canonical.contains("Alt");
        app.global_shortcut()
            .on_shortcut(sc, move |app, _sc, ev| {
                if ev.state == ShortcutState::Pressed {
                    if uses_alt {
                        crate::capture::mask_alt_menu();
                    }
                    on(app, action);
                }
            })
            .map_err(|_| format!("{canonical} is already taken by another app"))
    }

    fn unregister(app: &AppHandle, canonical: &str) {
        if let Ok(sc) = to_shortcut(canonical) {
            let _ = app.global_shortcut().unregister(sc);
        }
    }

    /// Register the configured shortcut, falling back through alternatives if
    /// it's taken. Used at startup.
    pub fn register_with_fallbacks(
        &self,
        app: &AppHandle,
        requested: &str,
        clipboard: bool,
        on: fn(&AppHandle, Action),
    ) {
        let action = if clipboard {
            Action::ReadClipboard
        } else {
            Action::ReadSelection
        };
        let fallbacks = if clipboard {
            CLIPBOARD_FALLBACKS
        } else {
            READ_FALLBACKS
        };
        let mut status = ShortcutStatus {
            requested: requested.to_string(),
            ..Default::default()
        };
        let mut first_err = None;
        let candidates =
            std::iter::once(requested).chain(fallbacks.iter().copied().filter(|f| *f != requested));
        for c in candidates {
            let canonical = match normalize(c) {
                Ok(c) => c,
                Err(e) => {
                    first_err.get_or_insert(e);
                    continue;
                }
            };
            match Self::try_register(app, &canonical, action, on) {
                Ok(()) => {
                    status.active = Some(canonical);
                    break;
                }
                Err(e) => {
                    log::warn!("shortcut: {e}");
                    first_err.get_or_insert(e);
                }
            }
        }
        if status.active.as_deref() != Some(requested) {
            status.error = first_err;
        }
        let mut all = self.status.lock();
        if clipboard {
            all.clipboard = status
        } else {
            all.read = status
        }
    }

    /// Change a shortcut from Settings. On conflict the old one stays active.
    pub fn rebind(
        &self,
        app: &AppHandle,
        accel: &str,
        clipboard: bool,
        on: fn(&AppHandle, Action),
    ) -> Result<String, String> {
        let canonical = normalize(accel)?;
        let action = if clipboard {
            Action::ReadClipboard
        } else {
            Action::ReadSelection
        };
        let old = {
            let s = self.status.lock();
            if clipboard {
                s.clipboard.active.clone()
            } else {
                s.read.active.clone()
            }
        };
        let other = {
            let s = self.status.lock();
            if clipboard {
                s.read.active.clone()
            } else {
                s.clipboard.active.clone()
            }
        };
        if other.as_deref() == Some(canonical.as_str()) {
            return Err("That shortcut is already used for the other command".into());
        }
        if old.as_deref() == Some(canonical.as_str()) {
            let mut s = self.status.lock();
            let st = if clipboard {
                &mut s.clipboard
            } else {
                &mut s.read
            };
            st.requested = canonical.clone();
            st.error = None;
            return Ok(canonical);
        }
        if let Some(o) = &old {
            Self::unregister(app, o);
        }
        match Self::try_register(app, &canonical, action, on) {
            Ok(()) => {
                let mut s = self.status.lock();
                let st = if clipboard {
                    &mut s.clipboard
                } else {
                    &mut s.read
                };
                *st = ShortcutStatus {
                    requested: canonical.clone(),
                    active: Some(canonical.clone()),
                    error: None,
                };
                Ok(canonical)
            }
            Err(e) => {
                if let Some(o) = &old {
                    let _ = Self::try_register(app, o, action, on);
                }
                Err(e)
            }
        }
    }

    /// Register the playback keys. Callers serialise enable/disable (see
    /// `lib.rs` › `ui_op`); no lock is held across register calls because they
    /// synchronise with the main thread.
    pub fn enable_playback_keys(&self, app: &AppHandle, on: fn(&AppHandle, Action)) {
        if !self.playback_active.lock().is_empty() {
            return;
        }
        let mut registered = Vec::new();
        for (accel, action) in PLAYBACK_KEYS {
            if let Ok(sc) = to_shortcut(accel) {
                let action = *action;
                let ok = app.global_shortcut().on_shortcut(sc, move |app, _sc, ev| {
                    if ev.state == ShortcutState::Pressed {
                        crate::capture::mask_alt_menu();
                        on(app, action);
                    }
                });
                match ok {
                    Ok(()) => registered.push(sc),
                    Err(_) => log::info!("playback key {accel} unavailable (in use elsewhere)"),
                }
            }
        }
        *self.playback_active.lock() = registered;
    }

    pub fn disable_playback_keys(&self, app: &AppHandle) {
        let keys: Vec<Shortcut> = std::mem::take(&mut *self.playback_active.lock());
        for sc in keys {
            let _ = app.global_shortcut().unregister(sc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_various_spellings() {
        assert_eq!(normalize("ctrl + alt + r").unwrap(), "Ctrl+Alt+R");
        assert_eq!(
            normalize("Alt+Control+Shift+r").unwrap(),
            "Ctrl+Alt+Shift+R"
        );
        assert_eq!(normalize("Ctrl+Alt+=").unwrap(), "Ctrl+Alt+Equal");
        assert_eq!(normalize("F9").unwrap(), "F9");
    }

    #[test]
    fn rejects_unsafe_or_malformed_shortcuts() {
        assert!(normalize("R").is_err());
        assert!(normalize("Shift+R").is_err());
        assert!(normalize("Ctrl+Alt").is_err());
        assert!(normalize("Ctrl+R+T").is_err());
        assert!(normalize("").is_err());
    }

    #[test]
    fn defaults_and_playback_keys_parse() {
        for k in READ_FALLBACKS.iter().chain(CLIPBOARD_FALLBACKS) {
            assert!(to_shortcut(&normalize(k).unwrap()).is_ok(), "{k}");
        }
        for (k, _) in PLAYBACK_KEYS {
            assert!(to_shortcut(k).is_ok(), "{k}");
        }
    }
}
