use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemVolume {
    pub level: u8,
    pub muted: bool,
    #[serde(default)]
    pub changed: bool,
}

#[cfg(windows)]
mod platform {
    use super::SystemVolume;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    fn with_endpoint<T>(
        run: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T>,
    ) -> Result<T, String> {
        unsafe {
            // Each command runs on a blocking worker. Initializing COM here keeps
            // the audio API off the UI thread; an already-initialized thread with
            // a different apartment model is fine for this read/write usage.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|err| format!("无法连接系统音频服务: {err}"))?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(|err| format!("未找到默认播放设备: {err}"))?;
            let endpoint: IAudioEndpointVolume = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|err| format!("无法读取系统音量: {err}"))?;

            run(&endpoint).map_err(|err| format!("系统音量操作失败: {err}"))
        }
    }

    fn snapshot(endpoint: &IAudioEndpointVolume, level: u8) -> windows::core::Result<SystemVolume> {
        unsafe {
            let muted = endpoint.GetMute()?.as_bool();
            Ok(SystemVolume {
                level,
                muted,
                changed: false,
            })
        }
    }

    pub fn read() -> Result<SystemVolume, String> {
        with_endpoint(|endpoint| unsafe {
            let scalar = endpoint.GetMasterVolumeLevelScalar()?;
            let level = (scalar * 100.0).round().clamp(0.0, 100.0) as u8;
            snapshot(endpoint, level)
        })
    }

    pub fn write(level: u8) -> Result<SystemVolume, String> {
        let level = level.min(100);
        with_endpoint(|endpoint| unsafe {
            endpoint.SetMasterVolumeLevelScalar(level as f32 / 100.0, std::ptr::null())?;
            // Moving the slider away from zero is an explicit request to hear
            // something, so release a previous mute at the same time.
            if level > 0 {
                endpoint.SetMute(false, std::ptr::null())?;
            }
            snapshot(endpoint, level)
        })
    }

    pub fn step(delta: i32) -> Result<SystemVolume, String> {
        with_endpoint(|endpoint| unsafe {
            let scalar = endpoint.GetMasterVolumeLevelScalar()?;
            let current = (scalar * 100.0).round().clamp(0.0, 100.0) as i32;
            let was_muted = endpoint.GetMute()?.as_bool();
            let level = (current + delta).clamp(0, 100) as u8;
            endpoint.SetMasterVolumeLevelScalar(level as f32 / 100.0, std::ptr::null())?;
            if level > 0 {
                endpoint.SetMute(false, std::ptr::null())?;
            }
            let mut result = snapshot(endpoint, level)?;
            result.changed = level as i32 != current || was_muted != result.muted;
            Ok(result)
        })
    }
}

#[cfg(not(windows))]
mod platform {
    use super::SystemVolume;

    const UNSUPPORTED: &str = "系统音量控制当前仅支持 Windows";

    pub fn read() -> Result<SystemVolume, String> {
        Err(UNSUPPORTED.to_string())
    }

    pub fn write(_level: u8) -> Result<SystemVolume, String> {
        Err(UNSUPPORTED.to_string())
    }

    pub fn step(_delta: i32) -> Result<SystemVolume, String> {
        Err(UNSUPPORTED.to_string())
    }
}

pub fn read() -> Result<SystemVolume, String> {
    platform::read()
}

pub fn write(level: u8) -> Result<SystemVolume, String> {
    platform::write(level)
}

pub fn step(delta: i32) -> Result<SystemVolume, String> {
    platform::step(delta)
}
