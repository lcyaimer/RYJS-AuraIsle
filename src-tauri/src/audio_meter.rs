//! System-wide audio meter for the island background.
//!
//! Reads the default render endpoint's peak (all apps mixed together) about
//! thirty times a second and forwards it to the main window. The frontend
//! smooths the value and drives the selected visual effect.

use std::time::Duration;

use tauri::{AppHandle, Emitter};

const INTERVAL: Duration = Duration::from_millis(33);

#[cfg(windows)]
pub fn start(app: AppHandle) {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    std::thread::spawn(move || unsafe {
        // This is a dedicated meter thread; COM is needed for the endpoint.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        // Prefer the loopback spectrum: it gives the island one value per
        // frequency band, so hi-hats and vocals move different bars. When
        // loopback is unavailable (exclusive mode, disabled endpoint, some
        // virtual drivers) fall through to the endpoint peak meter.
        if let Err(error) = crate::audio_spectrum::run(&app) {
            eprintln!("[aura] loopback spectrum unavailable: {error}");
        }

        loop {
            let peak = crate::audio_session::system_peak();
            let peak = if peak.is_finite() {
                peak.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let _ = app.emit_to(
                "main",
                "aura://audio-level",
                serde_json::json!({ "peak": peak }),
            );
            std::thread::sleep(INTERVAL);
        }
    });
}

#[cfg(not(windows))]
pub fn start(_app: AppHandle) {}
