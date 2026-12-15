//! Foreground window title for the compact island.
//!
//! When no media is playing the pill has nothing to show in its middle. This
//! watcher samples the active window and forwards its title so the island can
//! fall back to something contextual. Switching windows is rare compared with
//! a poll tick, so only changes are emitted to the WebView.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

const POLL_INTERVAL: Duration = Duration::from_millis(800);
const MAX_TITLE_CHARS: usize = 160;

#[derive(Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveWindow {
    pub title: String,
}

#[derive(Default)]
pub struct ActiveWindowState(pub Mutex<ActiveWindow>);

fn normalize_title(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(MAX_TITLE_CHARS).collect()
}

#[cfg(windows)]
fn read_active_window() -> ActiveWindow {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible,
    };

    // Shell surfaces (desktop, taskbar, Start menu, search, task view) are not
    // document windows. Their captions are empty or generic, so showing them
    // would only add noise. 灵屿Aura Isle's own windows are filtered by process id
    // below: the island, settings and messages windows all live in this
    // process and would otherwise report "灵屿Aura Isle" as the active title.
    const IGNORED_CLASSES: [&str; 9] = [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "DV2ControlHost",
        "Windows.UI.Core.CoreWindow",
        "ApplicationManager_DesktopShellWindow",
        "MultitaskingViewFrame",
        "ForegroundStaging",
    ];

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() {
            return ActiveWindow::default();
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return ActiveWindow::default();
        }

        // UWP windows that were suspended keep their last caption while being
        // invisible to the user. DWM flags them as cloaked; skip those.
        let mut cloaked = 0u32;
        let cloaked_size = std::mem::size_of::<u32>() as u32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            cloaked_size,
        )
        .is_ok()
            && cloaked != 0
        {
            return ActiveWindow::default();
        }

        let mut class_buffer = [0u16; 64];
        let class_len = GetClassNameW(hwnd, &mut class_buffer);
        let class_name =
            String::from_utf16_lossy(&class_buffer[..class_len.max(0) as usize]);
        if IGNORED_CLASSES.contains(&class_name.as_str()) {
            return ActiveWindow::default();
        }

        let length = GetWindowTextLengthW(hwnd);
        if length <= 0 {
            return ActiveWindow::default();
        }
        // Some windows publish very long captions (documents, browser tabs).
        // The pill ellipsizes anyway; capping keeps IPC payloads small.
        let mut buffer = vec![0u16; (length as usize + 1).min(512)];
        let copied = GetWindowTextW(hwnd, &mut buffer);
        if copied <= 0 {
            return ActiveWindow::default();
        }
        let raw = String::from_utf16_lossy(&buffer[..copied as usize]);
        ActiveWindow {
            title: normalize_title(&raw),
        }
    }
}

#[cfg(not(windows))]
fn read_active_window() -> ActiveWindow {
    ActiveWindow::default()
}

#[tauri::command]
pub fn get_active_window(state: tauri::State<'_, ActiveWindowState>) -> ActiveWindow {
    state
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last = ActiveWindow::default();
        let mut first = true;
        loop {
            let current = read_active_window();
            if first || current != last {
                first = false;
                {
                    let state = app.state::<ActiveWindowState>();
                    *state
                        .0
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = current.clone();
                }
                let _ = app.emit_to("main", "aura://active-window", &current);
                last = current;
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_whitespace() {
        assert_eq!(normalize_title("  main.rs\n\t- Code  "), "main.rs - Code");
        assert_eq!(normalize_title(""), "");
    }

    #[test]
    fn caps_long_titles() {
        let long = "长".repeat(400);
        assert_eq!(normalize_title(&long).chars().count(), MAX_TITLE_CHARS);
    }
}
