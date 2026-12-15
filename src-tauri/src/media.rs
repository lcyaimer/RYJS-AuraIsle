use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as MediaSession,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

const POLL_INTERVAL: Duration = Duration::from_millis(500);
const ARTWORK_RETRY: Duration = Duration::from_secs(5);
const MAX_ARTWORK_BYTES: u64 = 2_500_000;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSnapshot {
    pub available: bool,
    pub app_id: String,
    pub app_name: String,
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_key: String,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub can_toggle: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub artwork: String,
    pub position_estimated: bool,
    pub updated_at: u64,
}

#[derive(Default)]
struct PositionAnchor {
    key: String,
    base_ms: i64,
    updated: Option<Instant>,
    playing: bool,
    last_reported_ms: i64,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum SourceKind {
    #[default]
    None,
    Smtc,
    NetEase,
    KuGou,
}

// A real pause should freeze lyrics within a frame or two of the user's
// action. QQ Music still needs cover for the moments it reports `Paused`
// while audio keeps running, so the hold can be short without trusting the
// status blindly: audible output and a moving timeline keep it alive.
const PLAYING_SIGNAL_HOLD: Duration = Duration::from_millis(500);

#[derive(Default)]
struct PlayingGate {
    app_id: String,
    last_signal_at: Option<Instant>,
    last_reported_ms: i64,
}

impl PlayingGate {
    fn reset(&mut self) {
        self.app_id.clear();
        self.last_signal_at = None;
        self.last_reported_ms = 0;
    }

    fn update(
        &mut self,
        app_id: &str,
        raw_playing: bool,
        reported_ms: i64,
        audio_peak: f32,
        now: Instant,
    ) -> bool {
        if self.app_id != app_id {
            self.app_id = app_id.to_string();
            self.last_signal_at = None;
            self.last_reported_ms = 0;
        }

        // Some players (notably QQ Music) keep changing the timeline while
        // reporting `Paused`. Treat advancing position and audible output as
        // independent "still playing" signals; the hold covers players that
        // update their timeline only every few seconds and quiet passages.
        let advanced = reported_ms > 0
            && self.last_reported_ms > 0
            && reported_ms > self.last_reported_ms + 200;
        if raw_playing || audio_peak >= crate::audio_session::AUDIO_PEAK_THRESHOLD || advanced {
            self.last_signal_at = Some(now);
        }
        if reported_ms > 0 {
            self.last_reported_ms = reported_ms;
        }

        raw_playing
            || self
                .last_signal_at
                .map(|at| now.duration_since(at) < PLAYING_SIGNAL_HOLD)
                .unwrap_or(false)
    }
}

fn process_name_from_app_id(app_id: &str) -> &str {
    app_id.rsplit(['\\', '/']).next().unwrap_or(app_id)
}

struct MediaInner {
    snapshot: MediaSnapshot,
    session: Option<MediaSession>,
    artwork_key: String,
    artwork_attempt: Option<Instant>,
    emitted_artwork_key: String,
    emitted_artwork_ready: bool,
    emitted_available: bool,
    anchor: PositionAnchor,
    active_source: SourceKind,
    smtc_gate: PlayingGate,
    netease: crate::netease::Monitor,
    kugou: crate::kugou::Monitor,
}

impl Default for MediaInner {
    fn default() -> Self {
        Self {
            snapshot: MediaSnapshot::default(),
            session: None,
            artwork_key: String::new(),
            artwork_attempt: None,
            emitted_artwork_key: String::new(),
            emitted_artwork_ready: false,
            emitted_available: false,
            anchor: PositionAnchor::default(),
            active_source: SourceKind::None,
            smtc_gate: PlayingGate::default(),
            netease: crate::netease::Monitor::new(),
            kugou: crate::kugou::Monitor::new(),
        }
    }
}

#[derive(Default)]
pub struct MediaState(Mutex<MediaInner>);

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

/// Current time in the same 100 ns ticks as WinRT's `DateTime.UniversalTime`
/// (1601-01-01 epoch). Used to extrapolate SMTC's last timeline sample to now.
fn filetime_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos() as i64 / 100 + 116_444_736_000_000_000)
        .unwrap_or(0)
}

fn source_label(app_id: &str) -> (String, &'static str) {
    let lower = app_id.to_lowercase();
    if lower.contains("cloudmusic") || lower.contains("netease") {
        ("网易云音乐".to_string(), "netease")
    } else if lower.contains("qqmusic") {
        ("QQ 音乐".to_string(), "qq")
    } else if lower.contains("kugou") {
        ("酷狗音乐".to_string(), "kugou")
    } else if lower.contains("soda") || lower.contains("qishui") {
        ("汽水音乐".to_string(), "other")
    } else if lower.contains("spotify") {
        ("Spotify".to_string(), "spotify")
    } else if lower.contains("musicbee") {
        ("MusicBee".to_string(), "other")
    } else if lower.contains("msedge") {
        ("Edge".to_string(), "other")
    } else if lower.contains("chrome") {
        ("Chrome".to_string(), "other")
    } else if lower.contains("firefox") {
        ("Firefox".to_string(), "other")
    } else if lower.contains("aura") {
        ("灵屿Aura Isle".to_string(), "other")
    } else {
        let name = app_id
            .rsplit(['!', '\\', '/'])
            .next()
            .unwrap_or(app_id)
            .trim();
        let name = name.strip_suffix(".exe").unwrap_or(name);
        (
            if name.is_empty() {
                "系统媒体".to_string()
            } else {
                name.to_string()
            },
            "other",
        )
    }
}

fn is_netease(app_id: &str) -> bool {
    let lower = app_id.to_lowercase();
    lower.contains("cloudmusic") || lower.contains("netease")
}

/// Ignore 灵屿Aura Isle's own WebView2 audio session. The built-in demo player
/// lives in the panel window; without this filter its SMTC session could
/// replace the music the user is actually listening to.
fn is_ignored_app(app_id: &str) -> bool {
    app_id.to_lowercase().contains("msedgewebview2")
}

fn normalize_part(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn make_track_key(app_id: &str, title: &str, artist: &str, album: &str) -> String {
    format!(
        "{}|{}|{}|{}",
        normalize_part(app_id),
        normalize_part(title),
        normalize_part(artist),
        normalize_part(album)
    )
}

fn choose_session(
    manager: &SessionManager,
    previous_app: &str,
    audio_peaks: &std::collections::HashMap<String, f32>,
) -> Option<(MediaSession, PlaybackStatus)> {
    let sessions = manager.GetSessions().ok()?;
    let count = sessions.Size().unwrap_or(0);
    let mut best_playing: Option<(i32, MediaSession, PlaybackStatus)> = None;
    let mut best_idle: Option<(i32, MediaSession, PlaybackStatus)> = None;

    for index in 0..count {
        let Ok(session) = sessions.GetAt(index) else {
            continue;
        };
        let app_id = session
            .SourceAppUserModelId()
            .map(|value| value.to_string())
            .unwrap_or_default();
        if is_ignored_app(&app_id) {
            continue;
        }
        let status = session
            .GetPlaybackInfo()
            .ok()
            .and_then(|info| info.PlaybackStatus().ok())
            .unwrap_or(PlaybackStatus::Closed);
        let process = process_name_from_app_id(&app_id).to_lowercase();
        let audio_active = audio_peaks.get(&process).copied().unwrap_or(0.0)
            >= crate::audio_session::AUDIO_PEAK_THRESHOLD;
        // A player's SMTC status can lag or lie (QQ Music often reports
        // Paused while audio and its timeline keep running). Audible output is
        // the tie-breaker for choosing which session is actually playing.
        let playing = status == PlaybackStatus::Playing || audio_active;
        let paused =
            !playing && (status == PlaybackStatus::Paused || status == PlaybackStatus::Opened);
        let preferred = !previous_app.is_empty() && app_id.eq_ignore_ascii_case(previous_app);
        let score = (if playing {
            100
        } else if paused {
            10
        } else {
            0
        }) + (if is_netease(&app_id) { 20 } else { 0 })
            + (if preferred { 8 } else { 0 });

        if playing {
            if best_playing
                .as_ref()
                .map(|(best, _, _)| score > *best)
                .unwrap_or(true)
            {
                best_playing = Some((score, session, status));
            }
        } else if paused && (is_netease(&app_id) || preferred) {
            if best_idle
                .as_ref()
                .map(|(best, _, _)| score > *best)
                .unwrap_or(true)
            {
                best_idle = Some((score, session, status));
            }
        }
    }

    best_playing
        .or(best_idle)
        .map(|(_, session, status)| (session, status))
}

fn estimate_position(
    anchor: &mut PositionAnchor,
    key: &str,
    reported_ms: i64,
    duration_ms: i64,
    playing: bool,
    now: Instant,
) -> i64 {
    let reported = reported_ms.max(0);
    if anchor.key != key {
        anchor.key = key.to_string();
        anchor.base_ms = reported;
        anchor.updated = Some(now);
        anchor.playing = playing;
        anchor.last_reported_ms = reported;
    } else {
        let predicted = anchor.base_ms
            + if anchor.playing {
                anchor
                    .updated
                    .map(|updated| now.duration_since(updated).as_millis() as i64)
                    .unwrap_or(0)
            } else {
                0
            };

        // Freeze or resume the local clock first, then decide whether the
        // player has actually sought. Pausing while seeking must not undo the
        // seek correction.
        if playing != anchor.playing {
            if anchor.playing {
                // The status hold can last several seconds. When the player
                // reports a plausible pause position, use it instead of the
                // extrapolated clock so resuming does not start ahead of the
                // music.
                anchor.base_ms = if reported > 0 && reported + 10_000 >= predicted {
                    reported
                } else {
                    predicted
                };
            }
            anchor.updated = Some(now);
        }

        let predicted_now = anchor.base_ms
            + if playing {
                anchor
                    .updated
                    .map(|updated| now.duration_since(updated).as_millis() as i64)
                    .unwrap_or(0)
            } else {
                0
            };

        // A report that moves backwards relative to the previous report is a
        // real seek. A report that is merely behind our prediction while
        // advancing normally is a stale update (many players only refresh the
        // timeline every few seconds); rewinding to it would make the lyric
        // line jump back and forth. Ignore those.
        let previous_reported = anchor.last_reported_ms;
        // Positions are now extrapolated to the poll time, so a 1 s rewind is
        // a real seek rather than clock noise. While paused the timeline is
        // static, so even a small jump is a deliberate seek; seeking to the
        // very start reports 0 and is a valid target too.
        let threshold = if playing { 900 } else { 250 };
        let seek_back = previous_reported > 0 && reported + threshold < previous_reported;
        let seek_forward = reported > predicted_now + threshold;

        if seek_back || seek_forward {
            anchor.base_ms = reported;
            anchor.updated = Some(now);
        } else if anchor.updated.is_none() {
            anchor.updated = Some(now);
        }

        if reported > 0 {
            anchor.last_reported_ms = reported;
        }
        anchor.playing = playing;
    }

    let value = anchor.base_ms
        + if anchor.playing {
            anchor
                .updated
                .map(|updated| now.duration_since(updated).as_millis() as i64)
                .unwrap_or(0)
        } else {
            0
        };

    if duration_ms > 0 {
        value.clamp(0, duration_ms)
    } else {
        value.max(0)
    }
}

fn read_artwork(reference: &IRandomAccessStreamReference) -> Option<String> {
    let stream = reference.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_ARTWORK_BYTES {
        return None;
    }
    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let _ = reader.Close();

    let mime = if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        "image/png"
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(&[0x42, 0x4D]) {
        "image/bmp"
    } else {
        "image/jpeg"
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

/// Replace the Bilibili client's one placeholder SMTC title with the video the
/// selected-feed detector actually found. The track key changes so the
/// frontend reloads the cover and lyric state for the real video.
fn apply_bilibili_selected(
    next: &mut MediaSnapshot,
    selected: Option<&crate::bilibili_selected::SelectedVideo>,
) {
    let Some(info) = selected else {
        return;
    };
    next.title = info.title.clone();
    next.artist = info.owner.clone();
    next.album.clear();
    next.track_key = format!("bilibili-selected|{}", info.bvid);
}

fn poll_once(app: &AppHandle, manager: &SessionManager) {
    let state = app.state::<MediaState>();
    let previous = {
        let inner = state
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.snapshot.clone()
    };

    // NetEase and KuGou keep a local clock even while another source is
    // selected. Their monitors are also what lets us notice them playing at
    // all: NetEase disables Windows SMTC in its Chromium flags, and KuGou
    // leaves its "system playback controls" option off by default.
    let netease = {
        let mut inner = state
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.netease.poll()
    };
    let kugou = {
        let mut inner = state
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.kugou.poll()
    };

    let audio_peaks = crate::audio_session::peaks_by_process_name();
    let selected = choose_session(manager, &previous.app_id, &audio_peaks);
    let netease_playing = netease
        .as_ref()
        .map(|snapshot| snapshot.playing)
        .unwrap_or(false);
    let kugou_playing = kugou
        .as_ref()
        .map(|snapshot| snapshot.playing)
        .unwrap_or(false);
    let netease_recent = previous.source == "netease";
    let kugou_recent = previous.source == "kugou";
    let smtc_playing = selected
        .as_ref()
        .map(|(session, status)| {
            let app_id = session
                .SourceAppUserModelId()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let peak = audio_peaks
                .get(&process_name_from_app_id(&app_id).to_lowercase())
                .copied()
                .unwrap_or(0.0);
            *status == PlaybackStatus::Playing || peak >= crate::audio_session::AUDIO_PEAK_THRESHOLD
        })
        .unwrap_or(false);

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Choice {
        None,
        NetEase,
        Smtc,
        KuGou,
    }

    // While something is genuinely playing, prefer it over paused sessions.
    // Among simultaneous players keep the existing NetEase priority, then an
    // SMTC source (it has working controls), then KuGou's title fallback.
    // When everything is paused, keep the previous source visible.
    let choice = if netease_playing && netease.is_some() {
        Choice::NetEase
    } else if smtc_playing && selected.is_some() {
        Choice::Smtc
    } else if kugou_playing && kugou.is_some() {
        Choice::KuGou
    } else if selected.is_some() {
        Choice::Smtc
    } else if netease_recent && netease.is_some() {
        Choice::NetEase
    } else if kugou_recent && kugou.is_some() {
        Choice::KuGou
    } else {
        Choice::None
    };

    let mut next = MediaSnapshot {
        updated_at: now_millis(),
        can_toggle: true,
        can_next: true,
        can_previous: true,
        ..MediaSnapshot::default()
    };
    let mut selected_session = None;
    let mut thumbnail = None;
    let mut source_kind = SourceKind::None;
    let mut smtc_reported_ms = 0i64;
    let mut smtc_duration_ms = 0i64;
    let mut smtc_raw_playing = false;

    if choice == Choice::NetEase {
        if let Some(netease) = netease {
            let app_id = "cloudmusic.exe".to_string();
            let (app_name, source) = source_label(&app_id);
            let title = netease.title;
            let artist = netease.artist;
            let album = String::new();
            let track_key = make_track_key(&app_id, &title, &artist, &album);

            next.available = true;
            next.app_id = app_id;
            next.app_name = app_name;
            next.source = source.to_string();
            next.title = title;
            next.artist = artist;
            next.album = album;
            next.track_key = track_key;
            next.playing = netease.playing;
            next.position_ms = netease.position_ms;
            next.duration_ms = 0;
            // NetEase hides itself from SMTC, but the player still responds to
            // the system media keys. Keep the transport enabled and route
            // actions through `send_media_key` when no session exists.
            next.can_toggle = true;
            next.can_next = true;
            next.can_previous = true;
            next.position_estimated = true;
            source_kind = SourceKind::NetEase;
        }
    } else if choice == Choice::Smtc {
        if let Some((session, status)) = selected {
            let app_id = session
                .SourceAppUserModelId()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let (app_name, source) = source_label(&app_id);
            let same_app = previous.app_id.eq_ignore_ascii_case(&app_id);
            let playing = status == PlaybackStatus::Playing;

            let properties = session
                .TryGetMediaPropertiesAsync()
                .ok()
                .and_then(|op| op.join().ok());
            let (mut title, mut artist, mut album) = if let Some(properties) = &properties {
                thumbnail = properties.Thumbnail().ok();
                (
                    properties
                        .Title()
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                    properties
                        .Artist()
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                    properties
                        .AlbumTitle()
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                )
            } else if same_app {
                (
                    previous.title.clone(),
                    previous.artist.clone(),
                    previous.album.clone(),
                )
            } else {
                (String::new(), String::new(), String::new())
            };

            // Players occasionally publish an empty title or artist for one poll
            // while switching pages or fetching metadata. Keeping the last values
            // for the same app avoids a bogus track-key change (and a lyric reload)
            // every time that happens.
            if title.trim().is_empty() && same_app {
                title = previous.title.clone();
                artist = previous.artist.clone();
                album = previous.album.clone();
            } else if same_app && title.trim() == previous.title.trim() {
                if artist.trim().is_empty() {
                    artist = previous.artist.clone();
                }
                if album.trim().is_empty() {
                    album = previous.album.clone();
                }
            }

            let playback = session.GetPlaybackInfo().ok();
            let controls = playback.as_ref().and_then(|info| info.Controls().ok());
            if let Some(controls) = &controls {
                let play = controls.IsPlayEnabled().unwrap_or(false);
                let pause = controls.IsPauseEnabled().unwrap_or(false);
                next.can_toggle = play || pause;
                next.can_next = controls.IsNextEnabled().unwrap_or(false);
                next.can_previous = controls.IsPreviousEnabled().unwrap_or(false);
            }

            let timeline = session.GetTimelineProperties().ok();
            let (reported_ms, duration_ms) = if let Some(timeline) = &timeline {
                let start = timeline
                    .StartTime()
                    .map(|value| value.Duration)
                    .unwrap_or(0);
                let end = timeline.EndTime().map(|value| value.Duration).unwrap_or(0);
                let position = timeline.Position().map(|value| value.Duration).unwrap_or(0);
                let start = start.max(0);
                let duration = (end - start).max(0) / 10_000;
                let mut position = (position - start).max(0) / 10_000;
                // SMTC only refreshes `Position` on timeline events. While the
                // player is running, extrapolate from `LastUpdatedTime` so the
                // lyric line and progress bar are anchored to "now"; a seek
                // updates both values together and is picked up on the next
                // poll instead of being mistaken for a stale report.
                if playing {
                    if let Ok(updated) = timeline.LastUpdatedTime() {
                        let lag = filetime_now() - updated.UniversalTime;
                        if lag > 0 && lag <= 30_000 * 10_000 {
                            position += lag / 10_000;
                        }
                    }
                }
                if duration > 0 {
                    position = position.clamp(0, duration);
                }
                (position, duration)
            } else {
                (0, 0)
            };

            let track_key = make_track_key(&app_id, &title, &artist, &album);
            let duration_ms = if duration_ms > 0 {
                duration_ms
            } else if same_app && previous.track_key == track_key {
                previous.duration_ms
            } else {
                0
            };

            next.available = true;
            next.app_id = app_id.clone();
            next.app_name = app_name;
            next.source = source.to_string();
            next.title = title;
            next.artist = artist;
            next.album = album;
            next.track_key = track_key;
            next.playing = playing;
            next.duration_ms = duration_ms;
            next.position_estimated = false;
            smtc_reported_ms = reported_ms;
            smtc_duration_ms = duration_ms;
            smtc_raw_playing = playing;
            selected_session = Some(session.clone());
            source_kind = SourceKind::Smtc;
        }
    } else if choice == Choice::KuGou {
        if let Some(kugou) = kugou {
            let app_id = "kugou.exe".to_string();
            let (app_name, source) = source_label(&app_id);
            let title = kugou.title;
            let artist = kugou.artist;
            let album = String::new();
            let track_key = make_track_key(&app_id, &title, &artist, &album);

            next.available = true;
            next.app_id = app_id;
            next.app_name = app_name;
            next.source = source.to_string();
            next.title = title;
            next.artist = artist;
            next.album = album;
            next.track_key = track_key;
            next.playing = kugou.playing;
            next.position_ms = kugou.position_ms;
            next.duration_ms = kugou.duration_ms;
            // KuGou's SMTC option is off by default. The media keys still
            // reach its player, so expose the transport and use the native
            // key fallback in `media_action`. Position comes from the
            // player module when available, so lyrics follow seeks made in
            // either app.
            next.can_toggle = true;
            next.can_next = true;
            next.can_previous = true;
            next.position_estimated = !kugou.position_reliable;
            source_kind = SourceKind::KuGou;
        }
    }

    // The Bilibili PC client publishes one placeholder SMTC session for the
    // whole app. Its "精选" feed has no artwork or title in that session, so a
    // small local detector reads the client's active public video ids, OCRs
    // the feed's title strip and publishes a confident match. Only replace the
    // generic title; a real player title is never touched.
    let bili_selected = if source_kind == SourceKind::Smtc
        && crate::bilibili_selected::is_bilibili_app(&next.app_id)
        && crate::bilibili_selected::is_generic_bilibili_title(&next.title)
    {
        crate::bilibili_selected::set_active(true);
        crate::bilibili_selected::current()
    } else {
        crate::bilibili_selected::set_active(false);
        None
    };
    apply_bilibili_selected(&mut next, bili_selected.as_ref());

    let track_key = next.track_key.clone();
    let should_fetch_artwork = if next.available && bili_selected.is_none() {
        let inner = state
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let same_key = inner.artwork_key == track_key && !track_key.is_empty();
        let retry = inner
            .artwork_attempt
            .map(|at| at.elapsed() >= ARTWORK_RETRY)
            .unwrap_or(true);
        let no_art = inner.snapshot.artwork.is_empty();
        !same_key || (no_art && retry)
    } else {
        false
    };

    let mut artwork = String::new();
    if should_fetch_artwork {
        if let Some(reference) = &thumbnail {
            artwork = read_artwork(reference).unwrap_or_default();
        }
    }

    let mut inner = state
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if should_fetch_artwork {
        if inner.artwork_key != track_key {
            inner.emitted_artwork_ready = false;
        }
        inner.artwork_key = track_key.clone();
        inner.artwork_attempt = Some(Instant::now());
        inner.snapshot.artwork = artwork;
    }
    if !next.available {
        inner.snapshot.artwork.clear();
        inner.artwork_key.clear();
        inner.artwork_attempt = None;
    }
    if let Some(info) = &bili_selected {
        // The cover comes from Bilibili's public view API, not from SMTC.
        // Feed it through the same artwork bookkeeping so a new video emits
        // one new image and repeated polls stay quiet.
        if inner.artwork_key != track_key {
            inner.emitted_artwork_ready = false;
        }
        inner.artwork_key = track_key.clone();
        inner.artwork_attempt = Some(Instant::now());
        inner.snapshot.artwork = info.cover.clone();
    }
    next.artwork = if next.available {
        inner.snapshot.artwork.clone()
    } else {
        String::new()
    };

    // A source switch means the old timeline (and any elapsed time while it
    // was not visible) is meaningless. Rebuild the local clock from the new
    // source's report instead of letting it jump by the time spent elsewhere.
    if source_kind != inner.active_source {
        inner.anchor = PositionAnchor::default();
        inner.smtc_gate.reset();
        inner.active_source = source_kind;
    }
    if source_kind == SourceKind::Smtc {
        let now = Instant::now();
        let audio_peak = audio_peaks
            .get(&process_name_from_app_id(&next.app_id).to_lowercase())
            .copied()
            .unwrap_or(0.0);
        let playing = inner.smtc_gate.update(
            &next.app_id,
            smtc_raw_playing,
            smtc_reported_ms,
            audio_peak,
            now,
        );
        next.playing = playing;
        next.position_ms = estimate_position(
            &mut inner.anchor,
            &next.track_key,
            smtc_reported_ms,
            smtc_duration_ms,
            playing,
            now,
        );
    }

    let should_emit = next.available || inner.emitted_available;
    if next.available {
        inner.snapshot = next.clone();
        inner.session = selected_session;
        inner.emitted_available = true;
    } else {
        inner.snapshot = next.clone();
        inner.session = None;
        inner.emitted_available = false;
    }

    let mut event_payload = next;
    if event_payload.available && !event_payload.artwork.is_empty() && !inner.artwork_key.is_empty()
    {
        if inner.emitted_artwork_ready && inner.emitted_artwork_key == inner.artwork_key {
            event_payload.artwork.clear();
        } else {
            inner.emitted_artwork_key = inner.artwork_key.clone();
            inner.emitted_artwork_ready = true;
        }
    } else {
        event_payload.artwork.clear();
    }
    drop(inner);

    if should_emit {
        let _ = app.emit("aura://media-state", event_payload);
    }
}

pub fn start_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        // The watcher owns COM on its own thread; the UI thread is never
        // blocked by WinRT media queries.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }

        let mut manager: Option<SessionManager> = None;
        loop {
            if manager.is_none() {
                manager = SessionManager::RequestAsync()
                    .ok()
                    .and_then(|operation| operation.join().ok());
                if manager.is_none() {
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                }
            }
            if let Some(manager) = &manager {
                poll_once(&app, manager);
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    });
}

#[tauri::command]
pub fn get_media_state(state: tauri::State<'_, MediaState>) -> MediaSnapshot {
    state
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .snapshot
        .clone()
}

/// Send a standard Windows media key. NetEase and KuGou do not publish SMTC
/// sessions by default (NetEase disables it, KuGou leaves its option off), but
/// both still listen for the system-wide media keys. `SendInput` is the same
/// path as pressing the key on a keyboard, so it works without stealing focus
/// or bringing the player window forward.
#[cfg(windows)]
fn send_media_key(action: &str) -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_MEDIA_NEXT_TRACK,
        VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
    };

    let virtual_key = match action {
        "toggle" => VK_MEDIA_PLAY_PAUSE,
        "next" => VK_MEDIA_NEXT_TRACK,
        "previous" => VK_MEDIA_PREV_TRACK,
        _ => return Err("未知的媒体操作".to_string()),
    };

    // `keybd_event` is the legacy path, but it is what KuGou's global media
    // hooks actually observe; injecting the same key through `SendInput` was
    // silently ignored by the player even though the input was accepted.
    unsafe {
        keybd_event(virtual_key.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        std::thread::sleep(Duration::from_millis(24));
        keybd_event(virtual_key.0 as u8, 0, KEYEVENTF_KEYUP, 0);
    }
    Ok(())
}

#[cfg(not(windows))]
fn send_media_key(_action: &str) -> Result<(), String> {
    Err("当前系统不支持媒体按键".to_string())
}

#[tauri::command]
pub async fn media_action(app: AppHandle, action: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<MediaState>();
        let (session, source, before_playing) = {
            let inner = state
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                inner.session.clone(),
                inner.active_source,
                inner.snapshot.playing,
            )
        };

        if let Some(session) = session {
            let before_status = if action == "toggle" {
                session
                    .GetPlaybackInfo()
                    .ok()
                    .and_then(|info| info.PlaybackStatus().ok())
            } else {
                None
            };
            let app_id = session
                .SourceAppUserModelId()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let is_qq = app_id.to_lowercase().contains("qqmusic");
            let operation = match action.as_str() {
                "toggle" => session.TryTogglePlayPauseAsync(),
                "next" => session.TrySkipNextAsync(),
                "previous" => session.TrySkipPreviousAsync(),
                _ => return Err("未知的媒体操作".to_string()),
            }
            .map_err(|error| error.to_string())?;
            let handled = operation.join().map_err(|error| error.to_string())?;
            if handled {
                if action == "toggle" && source == SourceKind::Smtc && is_qq {
                    // QQ 22.82 answers success and occasionally leaves the
                    // player untouched. Treat either a changed raw status or
                    // a changed gated snapshot (audio-aware) as success.
                    let started = Instant::now();
                    while started.elapsed() < Duration::from_millis(1_200) {
                        let status_changed = session
                            .GetPlaybackInfo()
                            .ok()
                            .and_then(|info| info.PlaybackStatus().ok())
                            .is_some_and(|status| {
                                before_status.is_some_and(|before| status != before)
                            });
                        let playing_changed = state
                            .0
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .snapshot
                            .playing
                            != before_playing;
                        if status_changed || playing_changed {
                            return Ok(());
                        }
                        std::thread::sleep(Duration::from_millis(80));
                    }
                    return send_media_key("toggle");
                }
                return Ok(());
            }
            // QQ's SMTC control set is sometimes disabled even though the
            // global media keys work. Fall back to the key for it as well.
            if is_qq {
                return send_media_key(&action);
            }
            return Err("播放器当前不支持这个操作".to_string());
        }

        // No SMTC session: use the same OS media keys a keyboard would send.
        match source {
            SourceKind::NetEase | SourceKind::KuGou => send_media_key(&action),
            _ => Err("当前没有可控制的媒体播放器".to_string()),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Locate a running process by image name and return its full executable path.
/// QQ Music's `/seekto` command must be handed to the already-running client;
/// starting a second instance would not control the current playback.
#[cfg(windows)]
fn find_process_image(name: &str) -> Option<std::path::PathBuf> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|value| *value == 0)
                    .unwrap_or(entry.szExeFile.len());
                let image = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if image.eq_ignore_ascii_case(name) {
                    if let Ok(handle) = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION,
                        false,
                        entry.th32ProcessID,
                    ) {
                        let mut buffer = [0u16; 1024];
                        let mut size = buffer.len() as u32;
                        if QueryFullProcessImageNameW(
                            handle,
                            PROCESS_NAME_WIN32,
                            PWSTR(buffer.as_mut_ptr()),
                            &mut size,
                        )
                        .is_ok()
                            && size > 0
                        {
                            found = Some(std::path::PathBuf::from(
                                String::from_utf16_lossy(&buffer[..size as usize]),
                            ));
                        }
                        let _ = CloseHandle(handle);
                    }
                    if found.is_some() {
                        break;
                    }
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

/// QQ Music 22.82+ reports SMTC seeks as successful without moving. Its own
/// single-instance `/seekto <seconds>` argument is the only reliable remote
/// seek; 岛仔 uses the same fallback. Only call it when a session is already
/// alive, so this never launches a second player.
#[cfg(windows)]
fn qq_seek_command(position_ms: i64) -> bool {
    use std::process::{Command, Stdio};

    let Some(path) = find_process_image("QQMusic.exe") else {
        return false;
    };
    let mut command = Command::new(&path);
    if let Some(directory) = path.parent() {
        command.current_dir(directory);
    }
    command
        .arg("/seekto")
        .arg((position_ms.max(0) as f64 / 1000.0).round().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(windows)]
fn session_position_ms(session: &MediaSession) -> Option<i64> {
    let timeline = session.GetTimelineProperties().ok()?;
    let start = timeline
        .StartTime()
        .map(|value| value.Duration)
        .unwrap_or(0)
        .max(0);
    timeline
        .Position()
        .ok()
        .map(|value| (value.Duration - start).max(0) / 10_000)
}

#[cfg(windows)]
fn wait_for_position(session: &MediaSession, target_ms: i64, timeout: Duration) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if session_position_ms(session)
            .map(|position| (position - target_ms).abs() <= 2_500)
            .unwrap_or(false)
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[tauri::command]
pub async fn media_seek(
    app: AppHandle,
    position_ms: i64,
    duration_ms: Option<i64>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<MediaState>();
        let (session, source, was_playing, snapshot_duration) = {
            let inner = state
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                inner.session.clone(),
                inner.snapshot.source.clone(),
                inner.snapshot.playing,
                inner.snapshot.duration_ms,
            )
        };
        let session_duration = session
            .as_ref()
            .and_then(|session| session.GetTimelineProperties().ok())
            .map(|timeline| {
                let start = timeline
                    .StartTime()
                    .map(|value| value.Duration)
                    .unwrap_or(0)
                    .max(0);
                let end = timeline
                    .EndTime()
                    .map(|value| value.Duration)
                    .unwrap_or(0)
                    .max(0);
                (end - start).max(0) / 10_000
            })
            .unwrap_or(0);
        let known_duration = if session_duration > 0 {
            session_duration
        } else if snapshot_duration > 0 {
            snapshot_duration
        } else {
            duration_ms.unwrap_or(0).max(0)
        };
        let target_ms = if known_duration > 0 {
            position_ms.max(0).min(known_duration)
        } else {
            position_ms.max(0)
        };

        if source == "kugou" {
            if let Some(session) = &session {
                let accepted = session
                    .TryChangePlaybackPositionAsync(target_ms.saturating_mul(10_000))
                    .ok()
                    .and_then(|operation| operation.join().ok())
                    .unwrap_or(false);
                if accepted && wait_for_position(session, target_ms, Duration::from_millis(650)) {
                    return Ok(());
                }
            }
            let window_duration = if snapshot_duration > 0 {
                snapshot_duration
            } else {
                known_duration
            };
            if window_duration > 0
                && crate::kugou::seek_progress(target_ms, window_duration)
            {
                return Ok(());
            }
            return Err("酷狗音乐没有响应进度跳转".to_string());
        }

        let session = session.ok_or_else(|| "当前没有可控制的媒体播放器".to_string())?;

        if source == "qq" {
            // System seek first; QQ often acknowledges without moving, so only
            // a confirmed position change counts as success.
            let accepted = session
                .TryChangePlaybackPositionAsync(target_ms.saturating_mul(10_000))
                .ok()
                .and_then(|operation| operation.join().ok())
                .unwrap_or(false);
            if accepted && wait_for_position(&session, target_ms, Duration::from_millis(650)) {
                return Ok(());
            }
            if qq_seek_command(target_ms)
                && wait_for_position(&session, target_ms, Duration::from_secs(3))
            {
                // QQ's native seek resumes playback even when it was paused;
                // put the pause back after the new position is confirmed.
                if !was_playing {
                    std::thread::sleep(Duration::from_millis(220));
                    let resumed = session
                        .GetPlaybackInfo()
                        .ok()
                        .and_then(|info| info.PlaybackStatus().ok())
                        == Some(PlaybackStatus::Playing);
                    if resumed {
                        if let Ok(operation) = session.TryPauseAsync() {
                            let _ = operation.join();
                        }
                    }
                }
                return Ok(());
            }
            return Err("QQ 音乐没有响应进度跳转".to_string());
        }

        let position = target_ms.saturating_mul(10_000);
        let result = session
            .TryChangePlaybackPositionAsync(position)
            .map_err(|error| error.to_string())?;
        result.join().map_err(|error| error.to_string())?;
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn step(
        anchor: &mut PositionAnchor,
        key: &str,
        reported_ms: i64,
        duration_ms: i64,
        playing: bool,
        now: Instant,
    ) -> i64 {
        estimate_position(anchor, key, reported_ms, duration_ms, playing, now)
    }

    #[test]
    fn ignores_repeated_stale_reports() {
        let mut anchor = PositionAnchor::default();
        let start = Instant::now();
        assert_eq!(
            step(&mut anchor, "track", 10_000, 240_000, true, start),
            10_000
        );
        // The player keeps reporting the old position while audio advances.
        let value = step(
            &mut anchor,
            "track",
            10_000,
            240_000,
            true,
            start + Duration::from_secs(6),
        );
        assert!(
            (16_000..=16_100).contains(&value),
            "stale report must not rewind the lyric clock, got {value}"
        );
    }

    #[test]
    fn accepts_forward_seek() {
        let mut anchor = PositionAnchor::default();
        let start = Instant::now();
        step(&mut anchor, "track", 10_000, 240_000, true, start);
        let value = step(
            &mut anchor,
            "track",
            30_000,
            240_000,
            true,
            start + Duration::from_secs(1),
        );
        assert_eq!(value, 30_000);
    }

    #[test]
    fn accepts_backward_seek() {
        let mut anchor = PositionAnchor::default();
        let start = Instant::now();
        step(&mut anchor, "track", 30_000, 240_000, true, start);
        let value = step(
            &mut anchor,
            "track",
            2_000,
            240_000,
            true,
            start + Duration::from_secs(1),
        );
        assert_eq!(value, 2_000);
    }

    #[test]
    fn follows_normal_reports() {
        let mut anchor = PositionAnchor::default();
        let start = Instant::now();
        step(&mut anchor, "track", 10_000, 240_000, true, start);
        let value = step(
            &mut anchor,
            "track",
            15_000,
            240_000,
            true,
            start + Duration::from_secs(5),
        );
        assert!(
            (15_000..=15_100).contains(&value),
            "a normal report should not jump, got {value}"
        );
    }

    #[test]
    fn freezes_and_resumes() {
        let mut anchor = PositionAnchor::default();
        let start = Instant::now();
        step(&mut anchor, "track", 10_000, 240_000, true, start);
        let paused = step(
            &mut anchor,
            "track",
            10_000,
            240_000,
            false,
            start + Duration::from_secs(4),
        );
        assert_eq!(paused, 10_000);
        let still_paused = step(
            &mut anchor,
            "track",
            10_000,
            240_000,
            false,
            start + Duration::from_secs(8),
        );
        assert_eq!(still_paused, paused);
        let resumed = step(
            &mut anchor,
            "track",
            10_000,
            240_000,
            true,
            start + Duration::from_secs(10),
        );
        assert_eq!(resumed, 10_000);
    }

    #[test]
    fn clamps_to_duration() {
        let mut anchor = PositionAnchor::default();
        let start = Instant::now();
        let value = step(&mut anchor, "track", 100_000, 100_000, true, start);
        assert_eq!(value, 100_000);
    }

    #[test]
    fn gate_keeps_playing_when_status_lies() {
        let mut gate = PlayingGate::default();
        let start = Instant::now();
        assert!(gate.update("QQMusic.exe", false, 10_000, 0.5, start));
        assert!(gate.update(
            "QQMusic.exe",
            false,
            11_000,
            0.5,
            start + Duration::from_secs(1),
        ));
        assert!(!gate.update(
            "QQMusic.exe",
            false,
            11_000,
            0.0,
            start + Duration::from_secs(6),
        ));
    }

    /// Prints the live SMTC timeline for the current player. Kept ignored so
    /// the normal suite stays hermetic; run it when tuning lyric sync against
    /// a real player (QQ Music is the usual test target here). Read-only.
    #[test]
    #[ignore]
    fn live_smtc_probe() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let manager = SessionManager::RequestAsync()
            .expect("request session manager")
            .join()
            .expect("join session manager");
        for _ in 0..24 {
            let sessions = manager.GetSessions().expect("sessions");
            let count = sessions.Size().unwrap_or(0);
            for index in 0..count {
                let Ok(session) = sessions.GetAt(index) else {
                    continue;
                };
                let app = session
                    .SourceAppUserModelId()
                    .map(|value| value.to_string())
                    .unwrap_or_default();
                if !app.to_lowercase().contains("qqmusic") {
                    continue;
                }
                let status = session
                    .GetPlaybackInfo()
                    .ok()
                    .and_then(|info| info.PlaybackStatus().ok());
                let timeline = session.GetTimelineProperties().ok();
                let (position, extrapolated, last_updated, duration) =
                    if let Some(timeline) = &timeline {
                        let start = timeline
                            .StartTime()
                            .map(|value| value.Duration)
                            .unwrap_or(0)
                            .max(0);
                        let position = timeline
                            .Position()
                            .map(|value| value.Duration)
                            .unwrap_or(0)
                            .max(0);
                        let duration = timeline
                            .EndTime()
                            .map(|value| value.Duration)
                            .unwrap_or(0)
                            .max(0);
                        let updated = timeline
                            .LastUpdatedTime()
                            .map(|value| value.UniversalTime)
                            .unwrap_or(0);
                        let lag = filetime_now() - updated;
                        (
                            (position - start) / 10_000,
                            (position - start + lag.max(0)) / 10_000,
                            lag / 10_000,
                            (duration - start) / 10_000,
                        )
                    } else {
                        (0, 0, 0, 0)
                    };
                println!(
                    "app={app} status={status:?} pos={position} extrapolated={extrapolated} lag={last_updated} duration={duration}"
                );
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    #[test]
    fn bilibili_selected_overrides_placeholder_metadata() {
        let mut next = MediaSnapshot {
            available: true,
            app_id: "哔哩哔哩.exe".to_string(),
            title: "哔哩哔哩 (゜-゜)つロ 干杯~-bilibili".to_string(),
            track_key: "bilibili|placeholder".to_string(),
            ..MediaSnapshot::default()
        };
        let info = crate::bilibili_selected::SelectedVideo::for_test(
            "BV1xx411c7mD",
            "真实的精选视频标题",
            "UP 主",
            "https://example.invalid/cover.jpg",
        );
        apply_bilibili_selected(&mut next, Some(&info));
        assert_eq!(next.title, "真实的精选视频标题");
        assert_eq!(next.artist, "UP 主");
        assert!(next.album.is_empty());
        assert_eq!(next.track_key, "bilibili-selected|BV1xx411c7mD");
    }

    #[test]
    fn accepts_seek_to_start() {
        let mut anchor = PositionAnchor::default();
        let start = Instant::now();
        step(&mut anchor, "track", 30_000, 240_000, true, start);
        let value = step(
            &mut anchor,
            "track",
            0,
            240_000,
            true,
            start + Duration::from_secs(1),
        );
        assert_eq!(value, 0);
        let paused = step(
            &mut anchor,
            "track",
            0,
            240_000,
            false,
            start + Duration::from_secs(2),
        );
        assert_eq!(paused, 0);
    }

    #[test]
    fn paused_small_seek_is_accepted() {
        let mut anchor = PositionAnchor::default();
        let start = Instant::now();
        step(&mut anchor, "track", 30_000, 240_000, false, start);
        let value = step(
            &mut anchor,
            "track",
            29_200,
            240_000,
            false,
            start + Duration::from_secs(1),
        );
        assert_eq!(value, 29_200);
        let jumped = step(
            &mut anchor,
            "track",
            50_400,
            240_000,
            true,
            start + Duration::from_secs(2),
        );
        assert_eq!(jumped, 50_400);
    }

    #[test]
    fn gate_uses_position_advance() {
        let mut gate = PlayingGate::default();
        let start = Instant::now();
        assert!(gate.update("QQMusic.exe", true, 10_000, 0.0, start));
        assert!(gate.update(
            "QQMusic.exe",
            false,
            10_500,
            0.0,
            start + Duration::from_millis(500),
        ));
        // The 800 ms pause hold covers a lagging status, but a genuinely
        // silent, non-advancing timeline must stop the lyric clock promptly.
        assert!(!gate.update(
            "QQMusic.exe",
            false,
            10_500,
            0.0,
            start + Duration::from_secs(3),
        ));
        assert!(!gate.update(
            "QQMusic.exe",
            false,
            10_500,
            0.0,
            start + Duration::from_secs(8),
        ));
    }
}
