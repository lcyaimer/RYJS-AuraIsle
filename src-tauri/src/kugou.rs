//! KuGou Music fallback.
//!
//! KuGou's "system playback controls" (SMTC) option is off by default, and
//! turning it on is a user setting. Without it the player never appears in
//! Windows SMTC, so we read its main window title instead. The title is
//! `artist - song - 酷狗音乐` while the window is in the background (the
//! normal case for Aura). When KuGou animates the title it rotates the same
//! template, so we also parse a marker-based rotation and keep the best
//! candidate we have seen for the current track.
//!
//! Playback position comes from `kgplayer.dll` via `kugou_timeline` (a real
//! timeline whenever KuGou is playing), with duration from KuGou's in-memory
//! song metadata (`kugou_metadata`). Audio peak and the advancing position are
//! combined for play/pause. Seeking writes to KuGou's own bottom progress bar
//! with window messages after computing its position from the client rect.

const SUFFIX: &str = " - 酷狗音乐";
const MARKER: &str = "酷狗音乐";
const PLAYING_HOLD: std::time::Duration = std::time::Duration::from_millis(2500);
const POSITION_PAUSE_HOLD: std::time::Duration = std::time::Duration::from_millis(1200);
const TRACK_START_GRACE: std::time::Duration = std::time::Duration::from_secs(5);
const NEW_TRACK_CONFIRM: std::time::Duration = std::time::Duration::from_millis(900);

fn normalize(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clean_artist(value: &str) -> Option<String> {
    let artist = value
        .trim()
        .trim_start_matches(['-', ' '])
        .trim_end_matches(['-', ' '])
        .trim();
    if artist.is_empty() || artist.contains(MARKER) || artist == "桌面歌词" || artist == "酷狗音乐"
    {
        return None;
    }
    Some(artist.to_string())
}

/// Parse the stable title `artist - song - 酷狗音乐`.
pub(crate) fn parse_stable(raw: &str) -> Option<(String, String)> {
    let title = raw.trim();
    let core = title.strip_suffix(SUFFIX)?.trim_end();
    // A rotated title can also end in the suffix; if the marker appears
    // elsewhere this is not the plain form.
    if core.contains(MARKER) {
        return None;
    }
    let (artist, song) = core.split_once(" - ")?;
    let artist = clean_artist(artist)?;
    let song = song
        .trim()
        .trim_start_matches('-')
        .trim_end_matches('-')
        .trim();
    if song.is_empty() || song == "桌面歌词" || song.contains(MARKER) {
        return None;
    }
    Some((artist, song.to_string()))
}

/// Parse one frame of KuGou's rotated title.
///
/// The template is `song - 酷狗音乐 artist - album` (album may be empty), and
/// the window shows a cyclic rotation of it. The text after the marker starts
/// with the artist; the text before it ends with the song and may include the
/// album (and, when the frame starts inside the artist name, the artist tail).
pub(crate) fn parse_rotated(raw: &str) -> Option<(String, String)> {
    // KuGou rotates the whole canonical title by showing a fixed-width slice
    // of the cyclic string `artist - song - 酷狗音乐 `. Rotating the slice back
    // to start right after the marker reconstructs both fields even when the
    // song name is split across the window boundary (or the marker itself is
    // cut at the edge).
    // Do not trim: a boundary space in the rotating slice can be the space
    // between two words of the song title.
    if raw.trim().is_empty() {
        return None;
    }
    let chars: Vec<char> = raw.chars().collect();
    let marker: Vec<char> = MARKER.chars().collect();
    let count = chars.len();
    if count < marker.len() {
        return None;
    }
    let mut marker_pos = None;
    'search: for start in 0..count {
        for (offset, expected) in marker.iter().enumerate() {
            if chars[(start + offset) % count] != *expected {
                continue 'search;
            }
        }
        marker_pos = Some(start);
        break;
    }
    let marker_pos = marker_pos?;
    let begin = (marker_pos + marker.len()) % count;
    let rotated: String = (0..count).map(|step| chars[(begin + step) % count]).collect();
    let Some(body) = rotated.trim().strip_suffix(MARKER) else {
        return None;
    };
    let trimmed = body
        .trim()
        .strip_suffix('-')
        .map(str::trim)
        .unwrap_or(body.trim())
        .trim();
    let (artist, song) = trimmed.split_once(" - ")?;
    let artist = clean_artist(artist)?;
    let song = song
        .trim()
        .trim_start_matches('-')
        .trim_end_matches('-')
        .trim();
    if song.is_empty() || song == "桌面歌词" || song.contains(MARKER) {
        return None;
    }
    Some((artist, song.to_string()))
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, TRUE};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    };

    use super::{normalize, parse_rotated, parse_stable, POSITION_PAUSE_HOLD};

    const WINDOW_CLASS: &str = "kugou_ui";
    const PLAYING_HOLD: Duration = super::PLAYING_HOLD;
    const TRACK_START_GRACE: Duration = super::TRACK_START_GRACE;
    const NEW_TRACK_CONFIRM: Duration = super::NEW_TRACK_CONFIRM;
    const MAX_TITLE_UNITS: usize = 512;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct WinPoint {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowRect(hwnd: HWND, rect: *mut WinRect) -> i32;
        fn GetClientRect(hwnd: HWND, rect: *mut WinRect) -> i32;
        fn ClientToScreen(hwnd: HWND, point: *mut WinPoint) -> i32;
        fn GetDpiForWindow(hwnd: HWND) -> u32;
        fn SendMessageTimeoutW(
            hwnd: HWND,
            msg: u32,
            wparam: usize,
            lparam: isize,
            flags: u32,
            timeout: u32,
            result: *mut usize,
        ) -> isize;
    }

    #[derive(Clone)]
    struct WindowInfo {
        pid: u32,
        title: String,
    }

    #[derive(Clone)]
    struct Candidate {
        artist: String,
        song: String,
        stable: bool,
        raw_stable: Option<String>,
    }

    struct EnumContext {
        windows: Vec<WindowInfo>,
    }

    unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let context = &mut *(lparam.0 as *mut EnumContext);
        let mut class_buffer = [0u16; 128];
        let class_len = GetClassNameW(hwnd, &mut class_buffer);
        if class_len <= 0 {
            return TRUE;
        }
        let class = String::from_utf16_lossy(&class_buffer[..class_len as usize]);
        if class != WINDOW_CLASS {
            return TRUE;
        }
        let title_len = GetWindowTextLengthW(hwnd);
        if title_len <= 0 {
            return TRUE;
        }
        let mut title_buffer = vec![0u16; (title_len as usize + 1).min(MAX_TITLE_UNITS)];
        let copied = GetWindowTextW(hwnd, &mut title_buffer);
        if copied <= 0 {
            return TRUE;
        }
        let title = String::from_utf16_lossy(&title_buffer[..copied as usize]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return TRUE;
        }
        context.windows.push(WindowInfo { pid, title });
        TRUE
    }

    fn find_candidate() -> Option<(u32, Candidate)> {
        let mut context = EnumContext {
            windows: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(enum_window), LPARAM(&mut context as *mut _ as isize));
        }

        let mut stable_best: Option<(u32, Candidate)> = None;
        let mut rotated_best: Option<(u32, Candidate)> = None;
        for window in context.windows {
            let stripped = window.title.trim().strip_suffix(super::SUFFIX);
            let raw_stable = stripped
                .filter(|core| !core.contains(super::MARKER))
                .map(|core| core.trim_end().to_string());
            let parsed = match parse_stable(&window.title) {
                Some((artist, song)) => Some(Candidate {
                    artist,
                    song,
                    stable: true,
                    raw_stable: raw_stable.clone(),
                }),
                None => parse_rotated(&window.title).map(|(artist, song)| Candidate {
                    raw_stable: Some(format!("{artist} - {song}")),
                    artist,
                    song,
                    stable: false,
                }),
            };
            let Some(candidate) = parsed else {
                continue;
            };
            if candidate.stable {
                let better = stable_best
                    .as_ref()
                    .map(|(_, best)| candidate.song.chars().count() > best.song.chars().count())
                    .unwrap_or(true);
                if better {
                    stable_best = Some((window.pid, candidate));
                }
            } else {
                let better = rotated_best
                    .as_ref()
                    .map(|(_, best)| candidate.song.chars().count() > best.song.chars().count())
                    .unwrap_or(true);
                if better {
                    rotated_best = Some((window.pid, candidate));
                }
            }
        }
        stable_best.or(rotated_best)
    }

    fn tracks_match(
        cached_artist: &str,
        cached_song: &str,
        cached_stable: bool,
        candidate: &Candidate,
    ) -> bool {
        if normalize(cached_artist) != normalize(&candidate.artist) {
            return false;
        }
        let cached = normalize(cached_song);
        let next = normalize(&candidate.song);
        if cached.is_empty() || next.is_empty() {
            return false;
        }
        if cached == next {
            return true;
        }
        if !(cached.contains(&next) || next.contains(&cached)) {
            return false;
        }
        let (shorter, longer) = if cached.chars().count() <= next.chars().count() {
            (&cached, &next)
        } else {
            (&next, &cached)
        };
        let short_len = shorter.chars().count();
        let long_len = longer.chars().count();
        if short_len < 2 {
            return false;
        }
        // The stable form normally drops an album prefix, so its song can be
        // a suffix of the rotated candidate. A stable title is authoritative
        // when it is not suffix-related (a different version/song), but a
        // long album prefix can make the exact song much shorter, so only
        // treat clearly related suffix forms as the same track.
        if cached_stable {
            return if candidate.stable {
                longer.ends_with(shorter.as_str())
            } else {
                short_len * 5 >= long_len * 2
            };
        }
        if candidate.stable {
            return longer.ends_with(shorter.as_str()) && short_len * 5 >= long_len * 2;
        }
        short_len * 3 >= long_len
    }

    pub struct Snapshot {
        pub title: String,
        pub artist: String,
        pub playing: bool,
        pub position_ms: i64,
        pub duration_ms: i64,
        pub position_reliable: bool,
    }

    #[derive(Default)]
    struct PendingTrack {
        artist: String,
        song: String,
        first_seen: Option<Instant>,
    }

    impl PendingTrack {
        fn matches(&self, candidate: &Candidate) -> bool {
            let song = normalize(&self.song);
            let next = normalize(&candidate.song);
            normalize(&self.artist) == normalize(&candidate.artist)
                && !song.is_empty()
                && !next.is_empty()
                && (song.contains(&next) || next.contains(&song))
        }
    }

    pub struct Monitor {
        artist: String,
        song: String,
        stable_song: bool,
        stable_filename: String,
        pending: PendingTrack,
        base_ms: i64,
        updated: Option<Instant>,
        playing: bool,
        last_peak_at: Option<Instant>,
        last_peak_pid: u32,
        track_changed_at: Option<Instant>,
        timeline: crate::kugou_timeline::Reader,
        metadata: crate::kugou_metadata::Cache,
        last_raw_ms: Option<i64>,
        last_advance_at: Option<Instant>,
        advance_streak: u8,
        pos_anchor_ms: i64,
        pos_anchor_at: Option<Instant>,
        last_position_ms: i64,
        duration_ms: i64,
        position_reliable: bool,
        memory_active: bool,
    }

    impl Default for Monitor {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Monitor {
        pub fn new() -> Self {
            Self {
                artist: String::new(),
                song: String::new(),
                stable_song: false,
                stable_filename: String::new(),
                pending: PendingTrack::default(),
                base_ms: 0,
                updated: None,
                playing: false,
                last_peak_at: None,
                last_peak_pid: 0,
                track_changed_at: None,
                timeline: crate::kugou_timeline::Reader::new(),
                metadata: crate::kugou_metadata::Cache::new(),
                last_raw_ms: None,
                last_advance_at: None,
                advance_streak: 0,
                pos_anchor_ms: 0,
                pos_anchor_at: None,
                last_position_ms: 0,
                duration_ms: 0,
                position_reliable: false,
                memory_active: false,
            }
        }

        fn clear_track(&mut self) {
            self.artist.clear();
            self.song.clear();
            self.stable_song = false;
            self.stable_filename.clear();
            self.pending = PendingTrack::default();
            self.base_ms = 0;
            self.updated = None;
            self.playing = false;
            self.last_peak_at = None;
            self.last_peak_pid = 0;
            self.track_changed_at = None;
            self.timeline.forget_track();
            let _ = self.metadata.sample(0, "");
            self.last_raw_ms = None;
            self.last_advance_at = None;
            self.advance_streak = 0;
            self.pos_anchor_ms = 0;
            self.pos_anchor_at = None;
            self.last_position_ms = 0;
            self.duration_ms = 0;
            self.position_reliable = false;
            self.memory_active = false;
        }

        fn start_track(&mut self, candidate: &Candidate, now: Instant) {
            self.artist = candidate.artist.clone();
            self.song = candidate.song.clone();
            self.stable_song = candidate.stable;
            self.stable_filename = candidate.raw_stable.clone().unwrap_or_default();
            self.pending = PendingTrack::default();
            self.base_ms = 0;
            self.updated = Some(now);
            self.playing = false;
            self.last_peak_at = None;
            self.track_changed_at = Some(now);
            self.timeline.forget_track();
            let _ = self.metadata.sample(0, "");
            self.last_raw_ms = None;
            self.last_advance_at = None;
            self.advance_streak = 0;
            self.pos_anchor_ms = 0;
            self.pos_anchor_at = None;
            self.last_position_ms = 0;
            self.duration_ms = 0;
            self.position_reliable = false;
            self.memory_active = false;
        }

        fn position_at(&self, now: Instant) -> i64 {
            let elapsed = if self.playing {
                self.updated
                    .map(|updated| now.saturating_duration_since(updated).as_millis() as i64)
                    .unwrap_or(0)
            } else {
                0
            };
            (self.base_ms + elapsed).max(0)
        }

        pub fn poll(&mut self) -> Option<Snapshot> {
            let (pid, candidate) = match find_candidate() {
                Some(found) => found,
                None => {
                    self.clear_track();
                    return None;
                }
            };
            let now = Instant::now();

            let same_track = !self.artist.is_empty()
                && tracks_match(&self.artist, &self.song, self.stable_song, &candidate);
            let mut accept = same_track;
            if !same_track {
                if self.artist.is_empty() {
                    // No metadata yet: show a provisional title immediately
                    // instead of staying blank until the next poll.
                    accept = true;
                } else if candidate.stable {
                    // The stable form is authoritative; switch immediately.
                    accept = true;
                } else if self.pending.matches(&candidate) {
                    let first = self.pending.first_seen.unwrap_or(now);
                    if now.saturating_duration_since(first) >= NEW_TRACK_CONFIRM {
                        accept = true;
                    }
                } else {
                    self.pending = PendingTrack {
                        artist: candidate.artist.clone(),
                        song: candidate.song.clone(),
                        first_seen: Some(now),
                    };
                }
            }

            if accept {
                if same_track {
                    if candidate.stable {
                        if let Some(filename) = &candidate.raw_stable {
                            self.stable_filename = filename.clone();
                        }
                        let cached = normalize(&self.song);
                        let next = normalize(&candidate.song);
                        if next == cached {
                            self.stable_song = true;
                        } else if cached.ends_with(&next) {
                            // The candidate is the exact song without the
                            // album prefix that our provisional frame had.
                            self.song = candidate.song.clone();
                            self.stable_song = true;
                        } else if next.ends_with(&cached) {
                            // The stable form still carries an album prefix;
                            // keep the shorter exact text we already show.
                            self.stable_song = true;
                        } else if !self.stable_song {
                            self.song = candidate.song.clone();
                            self.stable_song = true;
                        }
                    } else if !self.stable_song
                        && normalize(&candidate.song) != normalize(&self.song)
                        && candidate.song.chars().count() > self.song.chars().count()
                    {
                        self.song = candidate.song.clone();
                    }
                } else {
                    self.start_track(&candidate, now);
                }
            }

            if pid != self.last_peak_pid {
                self.last_peak_pid = pid;
                self.last_peak_at = None;
            }
            let mut peak = crate::audio_session::peak_for_pid(pid);
            if peak < crate::audio_session::AUDIO_PEAK_THRESHOLD {
                // Some KuGou builds play through a helper process. Fall back
                // to the loudest session owned by any kugou.exe process.
                peak = crate::audio_session::peaks_by_process_name()
                    .get("kugou.exe")
                    .copied()
                    .unwrap_or(0.0);
            }
            let audible = peak >= crate::audio_session::AUDIO_PEAK_THRESHOLD;

            // Real timeline from KuGou's player module. Learning is driven by
            // audible output or an already-running clock.
            let title_key = format!(
                "{}|{}",
                normalize(&self.artist),
                normalize(&self.song)
            );
            let reading = self
                .timeline
                .sample(pid, &title_key, audible || self.playing, now);
            let filename = if !self.stable_filename.is_empty() {
                self.stable_filename.clone()
            } else if !self.artist.is_empty() && !self.song.is_empty() {
                format!("{} - {}", self.artist, self.song)
            } else {
                String::new()
            };
            if let Some(duration) = self.metadata.sample(pid, &filename) {
                self.duration_ms = duration;
            }

            let had_memory = self.memory_active;
            self.memory_active = reading.is_some();
            self.position_reliable = reading.is_some();

            let pos_ms;
            if let Some(seconds) = reading {
                let raw_ms = (seconds * 1000.0).round() as i64;
                let first = self.last_raw_ms.is_none();
                let delta = self.last_raw_ms.map(|previous| raw_ms - previous);
                let changed = first || delta.is_some_and(|value| value.abs() >= 15);
                let advanced = !first && delta.is_some_and(|value| value >= 15);

                if audible {
                    self.last_peak_at = Some(now);
                    if !self.playing {
                        self.playing = true;
                        self.last_advance_at = Some(now);
                    }
                }
                if changed {
                    self.pos_anchor_ms = raw_ms;
                    self.pos_anchor_at = Some(now);
                } else if self.pos_anchor_at.is_none() {
                    self.pos_anchor_ms = raw_ms;
                    self.pos_anchor_at = Some(now);
                }
                if advanced {
                    self.last_advance_at = Some(now);
                    self.advance_streak = self.advance_streak.saturating_add(1);
                    // A quiet intro has no audio peak yet; two consecutive
                    // real-time advances establish that playback is running
                    // (a single jump is a seek while paused).
                    if !self.playing && self.advance_streak >= 2 {
                        self.playing = true;
                    }
                } else if changed && !first {
                    self.advance_streak = 0;
                }
                if self.playing && !audible && !advanced {
                    let last_signal = match (self.last_peak_at, self.last_advance_at) {
                        (Some(peak_at), Some(advance_at)) => Some(peak_at.max(advance_at)),
                        (Some(peak_at), None) => Some(peak_at),
                        (None, Some(advance_at)) => Some(advance_at),
                        (None, None) => None,
                    };
                    if last_signal
                        .map(|at| now.saturating_duration_since(at) >= POSITION_PAUSE_HOLD)
                        .unwrap_or(true)
                    {
                        self.playing = false;
                        self.advance_streak = 0;
                    }
                }
                let elapsed = if self.playing {
                    self.pos_anchor_at
                        .map(|at| now.saturating_duration_since(at).as_millis() as i64)
                        .unwrap_or(0)
                } else {
                    0
                };
                let mut value = (self.pos_anchor_ms + elapsed).max(0);
                if self.duration_ms > 0 {
                    value = value.min(self.duration_ms);
                }
                pos_ms = value;
                self.last_raw_ms = Some(raw_ms);
                // Keep the wall-clock fallback warm at the same position.
                self.base_ms = pos_ms;
                self.updated = Some(now);
            } else {
                if had_memory && !self.playing {
                    self.base_ms = self.last_position_ms;
                    self.updated = Some(now);
                }
                if audible {
                    self.last_peak_at = Some(now);
                    if !self.playing {
                        if self.base_ms == 0 {
                            if let Some(changed) = self.track_changed_at {
                                if now.saturating_duration_since(changed) <= TRACK_START_GRACE {
                                    self.updated = Some(changed);
                                } else {
                                    self.updated = Some(now);
                                }
                            } else {
                                self.updated = Some(now);
                            }
                        } else {
                            // Resume from the frozen pause position; paused time
                            // must not advance the lyric clock.
                            self.updated = Some(now);
                        }
                        self.playing = true;
                    }
                } else if self.playing
                    && self
                        .last_peak_at
                        .map(|at| now.saturating_duration_since(at) >= PLAYING_HOLD)
                        .unwrap_or(true)
                {
                    let freeze_at = self.last_peak_at.unwrap_or(now);
                    let elapsed = self
                        .updated
                        .map(|updated| freeze_at.saturating_duration_since(updated).as_millis() as i64)
                        .unwrap_or(0);
                    self.base_ms = (self.base_ms + elapsed).max(0);
                    self.updated = Some(now);
                    self.playing = false;
                }
                pos_ms = self.position_at(now);
                self.last_raw_ms = None;
            }
            self.last_position_ms = pos_ms;

            Some(Snapshot {
                title: self.song.clone(),
                artist: self.artist.clone(),
                playing: self.playing,
                position_ms: pos_ms,
                duration_ms: self.duration_ms,
                position_reliable: self.position_reliable,
            })
        }
    }

    struct MainWindowSearch {
        best: Option<(HWND, u32, i64)>,
    }

    unsafe extern "system" fn find_main_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam.0 as *mut MainWindowSearch);
        let mut class_buffer = [0u16; 128];
        let class_len = GetClassNameW(hwnd, &mut class_buffer);
        if class_len <= 0 {
            return TRUE;
        }
        let class = String::from_utf16_lossy(&class_buffer[..class_len as usize]);
        if class != WINDOW_CLASS {
            return TRUE;
        }
        let title_len = GetWindowTextLengthW(hwnd);
        if title_len <= 0 {
            return TRUE;
        }
        let mut title_buffer = vec![0u16; (title_len as usize + 1).min(MAX_TITLE_UNITS)];
        let copied = GetWindowTextW(hwnd, &mut title_buffer);
        if copied <= 0 {
            return TRUE;
        }
        let title = String::from_utf16_lossy(&title_buffer[..copied as usize]);
        if !title.contains("酷狗音乐") || title.contains("桌面歌词") {
            return TRUE;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || !crate::kugou_timeline::image_is(pid, "KuGou.exe") {
            return TRUE;
        }
        let mut rect = WinRect::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return TRUE;
        }
        let width = (rect.right - rect.left).max(0) as i64;
        let height = (rect.bottom - rect.top).max(0) as i64;
        let area = width * height;
        if area > search.best.map(|(_, _, best)| best).unwrap_or(-1) {
            search.best = Some((hwnd, pid, area));
        }
        TRUE
    }

    fn find_main_window() -> Option<(HWND, u32)> {
        let mut search = MainWindowSearch { best: None };
        unsafe {
            let _ = EnumWindows(
                Some(find_main_window_proc),
                LPARAM(&mut search as *mut _ as isize),
            );
        }
        search.best.map(|(hwnd, pid, _)| (hwnd, pid))
    }

    /// Seek KuGou by clicking its own bottom progress bar with window
    /// messages; verify the new position through the memory timeline.
    pub fn seek_progress(position_ms: i64, duration_ms: i64) -> bool {
        if position_ms < 0 || duration_ms <= 0 || position_ms > duration_ms {
            return false;
        }
        let Some((hwnd, pid)) = find_main_window() else {
            return false;
        };
        let mut client = WinRect::default();
        if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
            return false;
        }
        let width = client.right - client.left;
        let height = client.bottom - client.top;
        if width <= 4 || height <= 40 {
            return false;
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let scale = if dpi > 0 { f64::from(dpi) / 96.0 } else { 1.0 };
        let bar_height = 70.0 * scale;
        if f64::from(height) <= bar_height {
            return false;
        }
        // The player bar's progress line sits at the top edge of the 70 px
        // bottom bar (at 96 DPI); KuGou draws it across the full client width.
        let y = (f64::from(height) - bar_height).round() as i32;
        let clamped_y = y.clamp(0, height - 1);
        let ratio = (position_ms as f64 / duration_ms as f64).clamp(0.0, 1.0);
        let x = (ratio * f64::from(width - 1)).round() as i32;
        let clamped_x = x.clamp(0, width - 1);
        let mut origin = WinPoint::default();
        if unsafe { ClientToScreen(hwnd, &mut origin) } == 0 {
            return false;
        }
        let _ = origin;
        let lparam = (((clamped_y as u32 & 0xffff) << 16) | (clamped_x as u32 & 0xffff)) as isize;
        let send = |message: u32, wparam: usize, lparam: isize| -> isize {
            let mut result = 0usize;
            unsafe {
                SendMessageTimeoutW(hwnd, message, wparam, lparam, 0x22, 500, &mut result)
            }
        };
        send(0x0200, 0, lparam); // WM_MOUSEMOVE
        let _ = send(0x0201, 1, lparam); // WM_LBUTTONDOWN
        let _ = send(0x0202, 0, lparam); // WM_LBUTTONUP
        let started = Instant::now();
        loop {
            if let Some(position) = crate::kugou_timeline::read_once(pid) {
                let current_ms = position * 1000.0;
                let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
                if current_ms >= position_ms as f64 - 3000.0
                    && current_ms <= position_ms as f64 + elapsed_ms + 3000.0
                {
                    return true;
                }
            }
            if started.elapsed() >= Duration::from_millis(1400) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    // Re-export the raw pointer helper so `c_void` does not trip dead-code
    // warnings on builds where only some helpers are used.
    #[allow(dead_code)]
    fn _unused(_: *mut c_void) {}
}

#[cfg(windows)]
#[allow(unused_imports)]
pub use platform::{seek_progress, Monitor, Snapshot};

#[cfg(not(windows))]
mod platform {
    pub struct Snapshot {
        pub title: String,
        pub artist: String,
        pub playing: bool,
        pub position_ms: i64,
        pub duration_ms: i64,
        pub position_reliable: bool,
    }

    pub struct Monitor;

    impl Monitor {
        pub fn new() -> Self {
            Self
        }

        pub fn poll(&mut self) -> Option<Snapshot> {
            None
        }
    }

    pub fn seek_progress(_position_ms: i64, _duration_ms: i64) -> bool {
        false
    }
}

#[cfg(not(windows))]
#[allow(unused_imports)]
pub use platform::{seek_progress, Monitor, Snapshot};

#[cfg(test)]
mod tests {
    use super::{parse_rotated, parse_stable};

    fn pair(artist: &str, song: &str) -> Option<(String, String)> {
        Some((artist.to_string(), song.to_string()))
    }

    #[test]
    fn parses_stable_title() {
        assert_eq!(
            parse_stable("Aimer - 夏草に君を想う (望着夏草想念你) - 酷狗音乐 "),
            pair("Aimer", "夏草に君を想う (望着夏草想念你)")
        );
        assert_eq!(
            parse_stable("The Cab - Angel With a Shotgun - 酷狗音乐"),
            pair("The Cab", "Angel With a Shotgun")
        );
    }

    #[test]
    fn keeps_dashes_inside_song() {
        assert_eq!(
            parse_stable("Artist - Song - Live Version - 酷狗音乐"),
            pair("Artist", "Song - Live Version")
        );
    }

    #[test]
    fn ignores_lyrics_window() {
        assert_eq!(parse_stable("桌面歌词 - 酷狗音乐"), None);
        assert_eq!(parse_stable("酷狗音乐"), None);
        assert_eq!(parse_rotated("桌面歌词 - 酷狗音乐"), None);
    }

    #[test]
    fn parses_rotated_song_before_marker() {
        assert_eq!(
            parse_rotated("よりも好きなのに - 酷狗音乐 古内东子 - 誰"),
            pair("古内东子", "誰よりも好きなのに")
        );
    }

    #[test]
    fn parses_rotated_frame_starting_in_artist() {
        assert_eq!(
            parse_rotated("东子 - 誰よりも好きなのに - 酷狗音乐 古内"),
            pair("古内东子", "誰よりも好きなのに")
        );
    }

    #[test]
    fn parses_rotated_frame_after_marker() {
        assert_eq!(
            parse_rotated(" - 酷狗音乐 古内东子 - 誰よりも好きなのに"),
            pair("古内东子", "誰よりも好きなのに")
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires KuGou to be playing"]
    fn live_monitor_tracks_timeline_and_seeks() {
        let mut monitor = super::Monitor::new();
        let mut duration = 0i64;
        let mut before = None;
        for _ in 0..16 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if let Some(snapshot) = monitor.poll() {
                println!(
                    "title={} artist={} playing={} pos={} dur={} reliable={}",
                    snapshot.title,
                    snapshot.artist,
                    snapshot.playing,
                    snapshot.position_ms,
                    snapshot.duration_ms,
                    snapshot.position_reliable
                );
                if snapshot.duration_ms > 0 {
                    duration = snapshot.duration_ms;
                }
                if snapshot.position_reliable && snapshot.position_ms > 0 {
                    before = Some(snapshot.position_ms);
                }
            }
        }
        assert!(duration > 0, "duration should be detected");
        assert!(before.is_some(), "real timeline should be available");
        let target = (duration / 4).max(5_000).min(duration - 5_000);
        let ok = super::seek_progress(target, duration);
        println!("seek to {target} -> {ok}");
        assert!(ok, "KuGou progress click should be confirmed");
        std::thread::sleep(std::time::Duration::from_millis(900));
        if let Some(snapshot) = monitor.poll() {
            println!("after seek pos={} dur={} playing={}", snapshot.position_ms, snapshot.duration_ms, snapshot.playing);
            assert!((snapshot.position_ms - target).abs() < 4_000, "landed at {}", snapshot.position_ms);
        }
    }

    #[test]
    fn parses_rotated_english_title() {
        assert_eq!(
            parse_rotated("織、東山奈央 - Hello Alone (TV Size) - 酷狗音乐 早見沙"),
            pair("早見沙織、東山奈央", "Hello Alone (TV Size)")
        );
    }
}
