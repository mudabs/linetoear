//! Getting the text to read.
//!
//! * `selection()` asks Windows UI Automation for the focused element's text
//!   selection (TextPattern). It never touches the clipboard and never sends
//!   keystrokes. Apps that don't expose TextPattern return `None`; the user
//!   can then copy and use the Read Clipboard shortcut.
//! * `clipboard()` reads plain text from the clipboard.

use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Captured {
    Text(String),
    /// UIA answered but no selection was found.
    Nothing,
    /// UIA didn't answer in time (hung or very slow app).
    TimedOut,
}

pub fn clipboard() -> Result<Option<String>, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    match cb.get_text() {
        Ok(t) if !t.trim().is_empty() => Ok(Some(t)),
        Ok(_) | Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Read the current selection through UI Automation, on a dedicated COM
/// thread, giving up after `timeout`.
pub fn selection(timeout: Duration) -> Captured {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("uia-capture".into())
        .spawn(move || {
            let _ = tx.send(uia::selected_text());
        });
    if spawned.is_err() {
        return Captured::Nothing;
    }
    match rx.recv_timeout(timeout) {
        Ok(Ok(Some(t))) if !t.trim().is_empty() => Captured::Text(t),
        Ok(Ok(_)) => Captured::Nothing,
        Ok(Err(e)) => {
            log::info!("uia: {e}");
            Captured::Nothing
        }
        Err(_) => Captured::TimedOut,
    }
}

/// When a Ctrl+Alt hotkey fires, the key itself is swallowed by the system,
/// so the focused app sees a lone Alt press/release and activates its menu bar
/// (moving focus off the document). Injecting an unassigned virtual key while
/// Alt is still down "masks" that, the same trick AutoHotkey uses.
pub fn mask_alt_menu() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
            KEYEVENTF_KEYUP, VIRTUAL_KEY,
        };
        let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0xE8),
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(windows)]
mod uia {
    use windows::core::Interface;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
        TreeScope_Descendants, UIA_IsTextPatternAvailablePropertyId, UIA_TextPatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    /// How far up the tree to look from the focused element for a text
    /// container (e.g. a link inside a browser document).
    const MAX_ANCESTORS: usize = 8;

    struct ComGuard;
    impl Drop for ComGuard {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    fn selection_of(el: &IUIAutomationElement) -> Option<String> {
        unsafe {
            let pattern: IUIAutomationTextPattern =
                el.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let ranges = pattern.GetSelection().ok()?;
            let n = ranges.Length().ok()?;
            let mut out = String::new();
            for i in 0..n {
                if let Ok(range) = ranges.GetElement(i) {
                    if let Ok(text) = range.GetText(-1) {
                        if !out.is_empty() {
                            out.push('\n');
                        }
                        out.push_str(&text.to_string());
                    }
                }
            }
            Some(out)
        }
    }

    pub fn selected_text() -> Result<Option<String>, String> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(|e| e.to_string())?;
            let _guard = ComGuard;
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("UIA unavailable: {e}"))?;
            let mut el = automation
                .GetFocusedElement()
                .map_err(|e| format!("no focused element: {e}"))?;
            let walker = automation.ControlViewWalker().map_err(|e| e.to_string())?;
            for _ in 0..MAX_ANCESTORS {
                if let Some(text) = selection_of(&el) {
                    if !text.trim().is_empty() {
                        return Ok(Some(text));
                    }
                }
                match walker.GetParentElement(&el) {
                    Ok(parent) if parent.as_raw() != el.as_raw() => el = parent,
                    _ => break,
                }
            }
            // Focus may have moved off the document (e.g. an app put its menu
            // bar in keyboard mode). Look for any text control in the
            // foreground window that still holds a selection.
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return Ok(None);
            }
            let root = automation
                .ElementFromHandle(hwnd)
                .map_err(|e| e.to_string())?;
            let cond = automation
                .CreatePropertyCondition(UIA_IsTextPatternAvailablePropertyId, &VARIANT::from(true))
                .map_err(|e| e.to_string())?;
            let found = root
                .FindAll(TreeScope_Descendants, &cond)
                .map_err(|e| e.to_string())?;
            let n = found.Length().unwrap_or(0).min(64);
            for i in 0..n {
                if let Ok(candidate) = found.GetElement(i) {
                    if let Some(text) = selection_of(&candidate) {
                        if !text.trim().is_empty() {
                            log::info!("uia: selection found by window search");
                            return Ok(Some(text));
                        }
                    }
                }
            }
            Ok(None)
        }
    }
}

#[cfg(not(windows))]
mod uia {
    pub fn selected_text() -> Result<Option<String>, String> {
        Err("UI Automation is Windows-only".into())
    }
}
