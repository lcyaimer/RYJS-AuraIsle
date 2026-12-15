//! Per-process audio activity from Windows Core Audio.
//!
//! Windows SMTC tells us which app is playing, but not every player keeps its
//! playback status accurate (QQ Music, for example, often reports `Paused`
//! while its timeline and audio continue). The audio session peak gives us an
//! independent "is this app making sound right now" signal.

use serde::Serialize;

pub const AUDIO_PEAK_THRESHOLD: f32 = 0.0008;

/// Volume snapshot for every audio session that belongs to one app. Windows
/// groups the per-app mixer slider by process image name, so an app such as a
/// browser can own several sessions at once; we set them together.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionVolume {
    pub level: u8,
    pub muted: bool,
    pub sessions: u32,
}

#[cfg(windows)]
mod platform {
    use std::collections::HashMap;

    use windows::core::{Interface, PWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IAudioSessionControl, IAudioSessionControl2, IAudioSessionEnumerator,
        IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    use super::SessionVolume;

    fn with_sessions<T>(run: impl FnOnce(&IAudioSessionEnumerator) -> T) -> Option<T> {
        unsafe {
            // Commands call this from Tauri's blocking pool; initialize COM
            // there as the system-volume commands already do.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None).ok()?;
            let sessions = manager.GetSessionEnumerator().ok()?;
            Some(run(&sessions))
        }
    }

    fn process_image_name(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;
            let result = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut size,
            );
            let _ = CloseHandle(handle);
            if result.is_err() || size == 0 {
                return None;
            }
            let path = String::from_utf16_lossy(&buffer[..size as usize]);
            Some(
                path.rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(&path)
                    .to_lowercase(),
            )
        }
    }

    fn session_peak(control: &windows::Win32::Media::Audio::IAudioSessionControl) -> f32 {
        let Ok(meter) = control.cast::<IAudioMeterInformation>() else {
            return 0.0;
        };
        unsafe { meter.GetPeakValue() }.unwrap_or(0.0)
    }

    pub fn peak_for_pid(pid: u32) -> f32 {
        with_sessions(|sessions| {
            let count = unsafe { sessions.GetCount() }.unwrap_or(0);
            let mut peak: f32 = 0.0;
            for index in 0..count {
                let Ok(control) = (unsafe { sessions.GetSession(index) }) else {
                    continue;
                };
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                if unsafe { control2.GetProcessId() }.unwrap_or(0) != pid {
                    continue;
                }
                peak = peak.max(session_peak(&control));
            }
            peak
        })
        .unwrap_or(0.0)
    }

    /// Master peak of the default render endpoint. This includes every app
    /// that plays through the default output (music, video, games, browser),
    /// which is exactly what the island's background meter should follow.
    pub fn system_peak() -> f32 {
        unsafe {
            let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return 0.0;
            };
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
                return 0.0;
            };
            let Ok(meter) =
                device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)
            else {
                return 0.0;
            };
            meter.GetPeakValue().unwrap_or(0.0)
        }
    }

    /// Peaks for every audio session, keyed by lower-case process image name.
    /// Enumerating once lets the media watcher score several SMTC sessions
    /// without re-opening the audio endpoint for each one.
    pub fn peaks_by_process_name() -> HashMap<String, f32> {
        with_sessions(|sessions| {
            let count = unsafe { sessions.GetCount() }.unwrap_or(0);
            let mut peaks: HashMap<String, f32> = HashMap::new();
            for index in 0..count {
                let Ok(control) = (unsafe { sessions.GetSession(index) }) else {
                    continue;
                };
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = unsafe { control2.GetProcessId() }.unwrap_or(0);
                if pid == 0 {
                    continue;
                }
                let Some(image) = process_image_name(pid) else {
                    continue;
                };
                let peak = session_peak(&control);
                let entry = peaks.entry(image).or_insert(0.0);
                if peak > *entry {
                    *entry = peak;
                }
            }
            peaks
        })
        .unwrap_or_default()
    }

    fn matches_process(image: &str, targets: &[String]) -> bool {
        let image_stem = image.strip_suffix(".exe").unwrap_or(image);
        targets.iter().any(|target| {
            if image == target {
                return true;
            }
            let target_stem = target.strip_suffix(".exe").unwrap_or(target);
            !target_stem.is_empty() && image_stem == target_stem
        })
    }

    fn session_volume(control: &IAudioSessionControl) -> Option<(u8, bool)> {
        let volume = control.cast::<ISimpleAudioVolume>().ok()?;
        unsafe {
            let scalar = volume.GetMasterVolume().ok()?;
            let muted = volume.GetMute().ok()?.as_bool();
            Some(((scalar * 100.0).round().clamp(0.0, 100.0) as u8, muted))
        }
    }

    fn merge(result: &mut Option<SessionVolume>, level: u8, muted: bool) {
        let entry = result.get_or_insert(SessionVolume {
            level: 0,
            muted: true,
            sessions: 0,
        });
        entry.level = entry.level.max(level);
        // The mixer shows one slider per app. If any of its sessions is still
        // audible the group is not muted.
        entry.muted = entry.muted && muted;
        entry.sessions += 1;
    }

    /// Volume for every session owned by the target process image names.
    /// Returns `None` when the app currently has no audio session.
    pub fn volume_for_processes(targets: &[String]) -> Option<SessionVolume> {
        with_sessions(|sessions| {
            let count = unsafe { sessions.GetCount() }.unwrap_or(0);
            let mut result = None;
            for index in 0..count {
                let Ok(control) = (unsafe { sessions.GetSession(index) }) else {
                    continue;
                };
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = unsafe { control2.GetProcessId() }.unwrap_or(0);
                if pid == 0 {
                    continue;
                }
                let Some(image) = process_image_name(pid) else {
                    continue;
                };
                if !matches_process(&image, targets) {
                    continue;
                }
                if let Some((level, muted)) = session_volume(&control) {
                    merge(&mut result, level, muted);
                }
            }
            result
        })
        .flatten()
    }

    /// Apply one mixer level to every session of the app. Browsers often own
    /// several sessions (one per audio-producing renderer), and Windows'
    /// per-app mixer slider moves them together the same way.
    pub fn set_volume_for_processes(targets: &[String], level: u8) -> Option<SessionVolume> {
        let level = level.min(100);
        with_sessions(|sessions| {
            let count = unsafe { sessions.GetCount() }.unwrap_or(0);
            let mut result = None;
            for index in 0..count {
                let Ok(control) = (unsafe { sessions.GetSession(index) }) else {
                    continue;
                };
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = unsafe { control2.GetProcessId() }.unwrap_or(0);
                if pid == 0 {
                    continue;
                }
                let Some(image) = process_image_name(pid) else {
                    continue;
                };
                if !matches_process(&image, targets) {
                    continue;
                }
                let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
                    continue;
                };
                if unsafe { volume.SetMasterVolume(level as f32 / 100.0, std::ptr::null()) }
                    .is_err()
                {
                    continue;
                }
                if level > 0 {
                    let _ = unsafe { volume.SetMute(false, std::ptr::null()) };
                }
                let muted = unsafe { volume.GetMute() }
                    .map(|value| value.as_bool())
                    .unwrap_or(false);
                merge(&mut result, level, muted);
            }
            result
        })
        .flatten()
    }

    pub fn set_mute_for_processes(targets: &[String], muted: bool) -> Option<SessionVolume> {
        with_sessions(|sessions| {
            let count = unsafe { sessions.GetCount() }.unwrap_or(0);
            let mut result = None;
            for index in 0..count {
                let Ok(control) = (unsafe { sessions.GetSession(index) }) else {
                    continue;
                };
                let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = unsafe { control2.GetProcessId() }.unwrap_or(0);
                if pid == 0 {
                    continue;
                }
                let Some(image) = process_image_name(pid) else {
                    continue;
                };
                if !matches_process(&image, targets) {
                    continue;
                }
                let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
                    continue;
                };
                if unsafe { volume.SetMute(muted, std::ptr::null()) }.is_err() {
                    continue;
                }
                let level = unsafe { volume.GetMasterVolume() }
                    .map(|value| (value * 100.0).round().clamp(0.0, 100.0) as u8)
                    .unwrap_or(0);
                let actual_muted = unsafe { volume.GetMute() }
                    .map(|value| value.as_bool())
                    .unwrap_or(muted);
                merge(&mut result, level, actual_muted);
            }
            result
        })
        .flatten()
    }
}

#[cfg(not(windows))]
mod platform {
    use std::collections::HashMap;

    use super::SessionVolume;

    pub fn peak_for_pid(_pid: u32) -> f32 {
        0.0
    }

    pub fn system_peak() -> f32 {
        0.0
    }

    pub fn peaks_by_process_name() -> HashMap<String, f32> {
        HashMap::new()
    }

    pub fn volume_for_processes(_targets: &[String]) -> Option<SessionVolume> {
        None
    }

    pub fn set_volume_for_processes(_targets: &[String], _level: u8) -> Option<SessionVolume> {
        None
    }

    pub fn set_mute_for_processes(_targets: &[String], _muted: bool) -> Option<SessionVolume> {
        None
    }
}

pub use platform::{
    peak_for_pid, peaks_by_process_name, set_mute_for_processes, set_volume_for_processes,
    system_peak, volume_for_processes,
};
