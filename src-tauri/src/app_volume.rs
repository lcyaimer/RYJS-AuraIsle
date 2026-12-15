//! Volume for the app that currently owns the SMTC media session.
//!
//! Windows' per-app mixer is built on the Core Audio session API. Matching
//! sessions by process image name gives the same grouping the mixer uses:
//! controlling Edge or Chrome moves every audio session owned by that browser,
//! while a local player such as 酷狗 or 哔哩哔哩 only touches its own sound.

use serde::Serialize;

use crate::audio_session::{self, SessionVolume};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppVolume {
    pub app_id: String,
    pub app_name: String,
    pub level: u8,
    pub muted: bool,
    pub found: bool,
    pub sessions: u32,
}

fn push_target(targets: &mut Vec<String>, value: &str) {
    let lower = value.trim().to_lowercase();
    if lower.is_empty() || targets.contains(&lower) {
        return;
    }
    targets.push(lower);
}

fn add_label(label: &str, targets: &mut Vec<String>) {
    let label = label.trim().to_lowercase();
    if label.is_empty() {
        return;
    }
    push_target(targets, &label);
    let base = label.rsplit(['\\', '/']).next().unwrap_or(&label);
    push_target(targets, base);
    // Packaged apps expose an AUMID (`Package_hash!AppId`); the part after
    // the bang is not an image name, but adding it costs nothing.
    if let Some(last) = label.rsplit('!').next() {
        push_target(targets, last);
    }
    if let Some(stem) = base.strip_suffix(".exe") {
        push_target(targets, stem);
    } else {
        push_target(targets, &format!("{base}.exe"));
    }
}

/// Candidate process image names for an SMTC source. The SMTC app id is
/// usually the executable name for desktop players, but browsers and packaged
/// apps vary, so known families are normalized to their audio-hosting image.
fn process_targets(app_id: &str, app_name: &str) -> Vec<String> {
    let mut targets = Vec::new();
    add_label(app_id, &mut targets);
    add_label(app_name, &mut targets);

    let hint = format!("{app_id} {app_name}").to_lowercase();
    let name = app_name.trim().to_lowercase();
    if hint.contains("cloudmusic") || hint.contains("netease") || hint.contains("网易云") {
        push_target(&mut targets, "cloudmusic.exe");
    }
    if hint.contains("qqmusic") || hint.contains("qq 音乐") || hint.contains("qq音乐") {
        push_target(&mut targets, "qqmusic.exe");
    }
    if hint.contains("kugou") || hint.contains("酷狗") {
        push_target(&mut targets, "kugou.exe");
    }
    if hint.contains("bilibili") || hint.contains("哔哩哔哩") {
        push_target(&mut targets, "哔哩哔哩.exe");
        push_target(&mut targets, "bilibili.exe");
    }
    if hint.contains("msedge") || name == "edge" || name == "microsoft edge" {
        push_target(&mut targets, "msedge.exe");
    }
    if hint.contains("chrome") {
        push_target(&mut targets, "chrome.exe");
    }
    if hint.contains("firefox") {
        push_target(&mut targets, "firefox.exe");
    }
    if hint.contains("spotify") {
        push_target(&mut targets, "spotify.exe");
    }
    if hint.contains("soda") || hint.contains("qishui") || hint.contains("汽水") {
        push_target(&mut targets, "qishui.exe");
        push_target(&mut targets, "soda.exe");
    }
    if hint.contains("musicbee") {
        push_target(&mut targets, "musicbee.exe");
    }
    targets
}

fn snapshot(app_id: &str, app_name: &str, volume: Option<SessionVolume>) -> AppVolume {
    let found = volume.is_some();
    let volume = volume.unwrap_or(SessionVolume {
        level: 0,
        muted: false,
        sessions: 0,
    });
    AppVolume {
        app_id: app_id.to_string(),
        app_name: app_name.to_string(),
        level: volume.level,
        muted: volume.muted,
        found,
        sessions: volume.sessions,
    }
}

pub fn read(app_id: &str, app_name: &str) -> Result<AppVolume, String> {
    let targets = process_targets(app_id, app_name);
    if targets.is_empty() {
        return Err("无法识别当前媒体应用".to_string());
    }
    let volume = audio_session::volume_for_processes(&targets);
    Ok(snapshot(app_id, app_name, volume))
}

pub fn write(app_id: &str, app_name: &str, level: u8) -> Result<AppVolume, String> {
    let targets = process_targets(app_id, app_name);
    if targets.is_empty() {
        return Err("无法识别当前媒体应用".to_string());
    }
    let volume = audio_session::set_volume_for_processes(&targets, level);
    Ok(snapshot(app_id, app_name, volume))
}

pub fn set_muted(app_id: &str, app_name: &str, muted: bool) -> Result<AppVolume, String> {
    let targets = process_targets(app_id, app_name);
    if targets.is_empty() {
        return Err("无法识别当前媒体应用".to_string());
    }
    let volume = audio_session::set_mute_for_processes(&targets, muted);
    Ok(snapshot(app_id, app_name, volume))
}
