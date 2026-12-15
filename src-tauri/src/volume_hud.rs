use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::sub_island;
use crate::system_volume;
use crate::volume_shortcuts::VolumeShortcuts;

const WATCH_INTERVAL_MS: u64 = 250;

#[derive(Default)]
pub struct VolumeHudState {
    last: Mutex<Option<(u8, bool)>>,
}

pub fn start_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        // Seed the snapshot without announcing the volume that was already set
        // before the app started. Do this on the watcher thread so COM is never
        // initialized on the UI thread.
        if let Ok(snapshot) = system_volume::read() {
            let state = app.state::<VolumeHudState>();
            *state
                .last
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                Some((snapshot.level, snapshot.muted));
        }

        loop {
            std::thread::sleep(Duration::from_millis(WATCH_INTERVAL_MS));
            if let Ok(snapshot) = system_volume::read() {
                observe(&app, snapshot.level, snapshot.muted, true);
            }
        }
    });
}

/// Observe a volume value and announce a change exactly once.
///
/// Every source funnels through here: the native shortcut handler, the
/// set/adjust commands used by the control page, and the background watcher
/// that catches media keys, the Windows mixer and other applications.
pub fn observe(app: &AppHandle, level: u8, muted: bool, announce: bool) {
    let level = level.min(100);
    let state = app.state::<VolumeHudState>();
    {
        let mut last = state
            .last
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *last == Some((level, muted)) {
            return;
        }
        *last = Some((level, muted));
    }

    let _ = app.emit_to(
        "main",
        "aura://volume-changed",
        json!({ "level": level, "muted": muted }),
    );

    if !announce {
        return;
    }

    let (up_label, down_label) = app.state::<VolumeShortcuts>().labels();
    let payload = volume_payload(level, muted, &up_label, &down_label);
    let _ = sub_island::show_volume_hud(app, payload);
}

fn volume_payload(level: u8, muted: bool, up_label: &str, down_label: &str) -> Value {
    let muted_suffix = if muted { " · 已静音" } else { "" };
    let shortcut_hint = if !up_label.is_empty() && !down_label.is_empty() {
        format!("{up_label} 增大 · {down_label} 减小")
    } else {
        "可在「控制」页设置音量快捷键".to_string()
    };
    let up_text = if up_label.is_empty() {
        "未设置"
    } else {
        up_label
    };
    let down_text = if down_label.is_empty() {
        "未设置"
    } else {
        down_label
    };
    let detail = if muted {
        format!("系统音量 {level}%（已静音）。快捷键 {up_text} 增大，{down_text} 减小。")
    } else {
        format!("系统音量 {level}%。快捷键 {up_text} 增大，{down_text} 减小。")
    };

    json!({
        "kind": "volume",
        "level": level,
        "muted": muted,
        "value": level.to_string(),
        "compactDetail": format!("系统音量 {level}%{muted_suffix}"),
        "shortcutHint": shortcut_hint,
        "detail": detail,
    })
}
