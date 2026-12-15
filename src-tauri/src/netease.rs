//! NetEase Cloud Music fallback.
//!
//! Recent NetEase PC builds pass `--disable-features=MediaSessionService` to
//! their Chromium renderers, so the player never appears in Windows SMTC even
//! though it is playing. The main window still keeps the current track in its
//! title (`song - artist`), even while hidden in the tray. We use that title
//! for metadata and the process audio peak for play/pause state, then keep a
//! local clock for the lyric timeline.

const NET_EASE_SUFFIXES: [&str; 3] = [" - 网易云音乐PC版", " - 网易云音乐", "-网易云音乐"];

const EMPTY_TITLES: [&str; 3] = ["网易云音乐", "桌面歌词", "迷你播放器"];

/// Parse the NetEase main-window title into `(title, artist)`.
///
/// NetEase uses `song - artist`; using the last separator keeps song titles
/// that contain a dash intact. Titles such as "网易云音乐" or "迷你播放器" are
/// not tracks and return `None`.
pub(crate) fn parse_title(raw: &str) -> Option<(String, String)> {
    let mut title = raw.trim().to_string();
    for suffix in NET_EASE_SUFFIXES {
        if let Some(stripped) = title.strip_suffix(suffix) {
            title = stripped.trim().to_string();
        }
    }
    if title.is_empty() || EMPTY_TITLES.contains(&title.as_str()) || title.starts_with("- ") {
        return None;
    }
    if let Some(index) = title.rfind(" - ") {
        let song = title[..index].trim();
        let artist = title[index + 3..].trim();
        if song.is_empty() {
            return None;
        }
        return Some((song.to_string(), artist.to_string()));
    }
    Some((title, String::new()))
}

#[cfg(windows)]
mod platform {
    use std::time::{Duration, Instant};

    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, TRUE};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    };

    use super::parse_title;

    const NET_EASE_CLASS: &str = "OrpheusBrowserHost";
    const PLAYING_HOLD: Duration = Duration::from_millis(2500);
    const TRACK_START_GRACE: Duration = Duration::from_secs(5);
    const MAX_TITLE_UNITS: usize = 512;

    #[derive(Clone)]
    struct WindowInfo {
        pid: u32,
        title: String,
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
        if class != NET_EASE_CLASS {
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

    fn find_window() -> Option<WindowInfo> {
        let mut context = EnumContext {
            windows: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(enum_window), LPARAM(&mut context as *mut _ as isize));
        }
        context
            .windows
            .into_iter()
            .find(|window| parse_title(&window.title).is_some())
    }

    pub struct Snapshot {
        pub title: String,
        pub artist: String,
        pub playing: bool,
        pub position_ms: i64,
    }

    pub struct Monitor {
        track_key: String,
        base_ms: i64,
        updated: Option<Instant>,
        playing: bool,
        last_peak_at: Option<Instant>,
        last_peak_pid: u32,
        track_changed_at: Option<Instant>,
    }

    impl Default for Monitor {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Monitor {
        pub fn new() -> Self {
            Self {
                track_key: String::new(),
                base_ms: 0,
                updated: None,
                playing: false,
                last_peak_at: None,
                last_peak_pid: 0,
                track_changed_at: None,
            }
        }

        fn reset(&mut self) {
            self.track_key.clear();
            self.base_ms = 0;
            self.updated = None;
            self.playing = false;
            self.last_peak_at = None;
            self.last_peak_pid = 0;
            self.track_changed_at = None;
        }

        fn position_at(&self, now: Instant) -> i64 {
            let elapsed = if self.playing {
                self.updated
                    .map(|updated| now.duration_since(updated).as_millis() as i64)
                    .unwrap_or(0)
            } else {
                0
            };
            (self.base_ms + elapsed).max(0)
        }

        pub fn poll(&mut self) -> Option<Snapshot> {
            let window = match find_window() {
                Some(window) => window,
                None => {
                    self.reset();
                    return None;
                }
            };
            let (title, artist) = match parse_title(&window.title) {
                Some(parsed) => parsed,
                None => {
                    self.reset();
                    return None;
                }
            };
            let now = Instant::now();
            let track_key = format!("{}|{}", title.to_lowercase(), artist.to_lowercase());

            if track_key != self.track_key {
                self.track_key = track_key;
                self.base_ms = 0;
                self.updated = Some(now);
                self.track_changed_at = Some(now);
            }

            if window.pid != self.last_peak_pid {
                self.last_peak_pid = window.pid;
                self.last_peak_at = None;
            }
            let peak = crate::audio_session::peak_for_pid(window.pid);
            if peak > crate::audio_session::AUDIO_PEAK_THRESHOLD {
                self.last_peak_at = Some(now);
                if !self.playing {
                    if self.base_ms == 0 {
                        // Auto-play usually starts right when the title changes;
                        // keep a short intro in the timeline. A track selected
                        // long before the user pressed play starts at zero.
                        if let Some(changed) = self.track_changed_at {
                            if now.duration_since(changed) <= TRACK_START_GRACE {
                                self.updated = Some(changed);
                            } else {
                                self.updated = Some(now);
                            }
                        } else {
                            self.updated = Some(now);
                        }
                    } else {
                        // Resume from the frozen pause position; do not count
                        // the paused time as playback.
                        self.updated = Some(now);
                    }
                    self.playing = true;
                }
            } else if self.playing
                && self
                    .last_peak_at
                    .map(|at| now.duration_since(at) >= PLAYING_HOLD)
                    .unwrap_or(true)
            {
                // Freeze at the moment playback was last heard, not at the
                // end of the hold; otherwise resuming after a real pause
                // starts the lyric clock a few seconds ahead.
                let freeze_at = self.last_peak_at.unwrap_or(now);
                let elapsed = self
                    .updated
                    .map(|updated| freeze_at.saturating_duration_since(updated).as_millis() as i64)
                    .unwrap_or(0);
                self.base_ms = (self.base_ms + elapsed).max(0);
                self.updated = Some(now);
                self.playing = false;
            }

            Some(Snapshot {
                title,
                artist,
                playing: self.playing,
                position_ms: self.position_at(now),
            })
        }
    }
}

#[cfg(windows)]
#[allow(unused_imports)]
pub use platform::{Monitor, Snapshot};

#[cfg(not(windows))]
mod platform {
    pub struct Snapshot {
        pub title: String,
        pub artist: String,
        pub playing: bool,
        pub position_ms: i64,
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
}

#[cfg(not(windows))]
#[allow(unused_imports)]
pub use platform::{Monitor, Snapshot};

#[cfg(test)]
mod tests {
    use super::parse_title;

    #[test]
    fn parses_song_and_artist() {
        assert_eq!(
            parse_title("SuperCali - JO1"),
            Some(("SuperCali".to_string(), "JO1".to_string()))
        );
    }

    #[test]
    fn uses_last_separator() {
        assert_eq!(
            parse_title("Song - With - Dash - Artist"),
            Some(("Song - With - Dash".to_string(), "Artist".to_string()))
        );
    }

    #[test]
    fn strips_netease_suffix() {
        assert_eq!(
            parse_title("晴天 - 周杰伦 - 网易云音乐"),
            Some(("晴天".to_string(), "周杰伦".to_string()))
        );
    }

    #[test]
    fn allows_title_without_artist() {
        assert_eq!(
            parse_title("  Some Song  "),
            Some(("Some Song".to_string(), String::new()))
        );
    }

    #[test]
    fn ignores_generic_titles() {
        assert_eq!(parse_title("网易云音乐"), None);
        assert_eq!(parse_title("桌面歌词"), None);
        assert_eq!(parse_title("迷你播放器"), None);
        assert_eq!(parse_title(""), None);
    }

    #[test]
    fn ignores_artist_only_title() {
        assert_eq!(parse_title(" - Artist"), None);
    }
}
