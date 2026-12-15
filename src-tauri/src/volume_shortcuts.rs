use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::system_volume;
use crate::volume_hud;

#[derive(Clone, PartialEq)]
struct ShortcutConfig {
    up: String,
    down: String,
    up_label: String,
    down_label: String,
}

#[derive(Default)]
pub struct VolumeShortcuts {
    applying: Mutex<()>,
    config: Mutex<Option<ShortcutConfig>>,
    registered: Mutex<Vec<String>>,
    errors: Mutex<Vec<String>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutApplyResult {
    pub registered: Vec<String>,
    pub errors: Vec<String>,
}

impl VolumeShortcuts {
    pub fn labels(&self) -> (String, String) {
        self.config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(|config| (config.up_label.clone(), config.down_label.clone()))
            .unwrap_or_default()
    }
}

fn clean(value: Option<String>) -> String {
    value.unwrap_or_default().trim().to_string()
}

fn registration_error(which: &str, accelerator: &str, error: impl std::fmt::Display) -> String {
    format!("{which}「{accelerator}」注册失败，可能已被其他程序占用（{error}）")
}

#[tauri::command]
pub async fn set_volume_shortcuts(
    app: AppHandle,
    state: State<'_, VolumeShortcuts>,
    up: Option<String>,
    down: Option<String>,
    up_label: Option<String>,
    down_label: Option<String>,
) -> Result<ShortcutApplyResult, String> {
    let desired = ShortcutConfig {
        up: clean(up),
        down: clean(down),
        up_label: clean(up_label),
        down_label: clean(down_label),
    };

    let _guard = state
        .applying
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    if !desired.up.is_empty()
        && !desired.down.is_empty()
        && desired.up.eq_ignore_ascii_case(&desired.down)
    {
        let errors = vec!["音量加和音量减不能使用同一组快捷键".to_string()];
        *state
            .errors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = errors.clone();
        return Ok(ShortcutApplyResult {
            registered: Vec::new(),
            errors,
        });
    }

    let wanted = [&desired.up, &desired.down]
        .iter()
        .filter(|value| !value.is_empty())
        .count();

    let same_hotkeys = state
        .config
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .map(|current| current.up == desired.up && current.down == desired.down)
        .unwrap_or(false);

    if same_hotkeys {
        let registered = state
            .registered
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let errors = state
            .errors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if registered.len() == wanted && errors.is_empty() {
            // Keep display labels fresh without churning the OS registration.
            *state
                .config
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(desired);
            return Ok(ShortcutApplyResult { registered, errors });
        }
    }

    let previous = state
        .registered
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    for accelerator in previous {
        let _ = app.global_shortcut().unregister(accelerator.as_str());
    }
    state
        .registered
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();

    let mut registered = Vec::new();
    let mut errors = Vec::new();

    let mut entries: Vec<(&str, &String, i32)> = Vec::new();
    if !desired.up.is_empty() {
        entries.push(("音量增加", &desired.up, 5));
    }
    if !desired.down.is_empty() {
        entries.push(("音量降低", &desired.down, -5));
    }

    for (which, accelerator, delta) in entries {
        let accelerator = accelerator.clone();
        let handler = move |app: &AppHandle, _shortcut: &Shortcut, event: ShortcutEvent| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            // The callback runs on the window-event thread. Keep the actual
            // Core Audio call and HUD presentation off that thread.
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || match system_volume::step(delta) {
                Ok(result) => {
                    volume_hud::observe(&handle, result.level, result.muted, true);
                }
                Err(error) => {
                    eprintln!("[aura] volume shortcut failed: {error}");
                }
            });
        };

        match app
            .global_shortcut()
            .on_shortcut(accelerator.as_str(), handler)
        {
            Ok(()) => registered.push(accelerator),
            Err(error) => errors.push(registration_error(which, &accelerator, error)),
        }
    }

    *state
        .registered
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = registered.clone();
    *state
        .errors
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = errors.clone();
    *state
        .config
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(desired);

    Ok(ShortcutApplyResult { registered, errors })
}
