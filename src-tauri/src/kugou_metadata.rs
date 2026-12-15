//! KuGou track duration from its own in-memory song metadata.
//!
//! KuGou's window title tells us artist and song, but not how long the track
//! is. Its player process keeps the current song's cached JSON metadata
//! (`"type":"song"`, `"filename":"artist - song"`, `"duration":<ms>`) in
//! private writable memory. Borrowed from 岛仔 (xiaotang-daozai, MIT), we scan
//! for that exact record in bounded slices so polling stays responsive.

use std::time::Duration;

use serde_json::Value;

const SLICE: Duration = Duration::from_millis(180);
const ATTEMPT: Duration = Duration::from_secs(2);
const RETRY: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(3600),
];
const MARKER: &[u8] = b"\"duration\":";
const WINDOW_BYTES: usize = 8192;

/// Validate and parse one metadata JSON fragment. Returns duration in ms.
pub(crate) fn track(raw: &[u8], filename: &str) -> Option<i64> {
    let value = serde_json::Deserializer::from_slice(raw)
        .into_iter::<Value>()
        .next()?
        .ok()?;
    if value.get("type")?.as_str()? != "song" || value.get("filename")?.as_str()? != filename {
        return None;
    }
    let hash = value.get("hash")?.as_str()?;
    if hash.len() != 32 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let duration = value.get("duration")?;
    let duration_ms = duration
        .as_str()
        .and_then(|text| text.parse::<f64>().ok())
        .or_else(|| duration.as_f64())?;
    if !duration_ms.is_finite() || duration_ms <= 0.0 || duration_ms >= 86_400_000.0 {
        return None;
    }
    Some(duration_ms.round() as i64)
}

fn scan(bytes: &[u8], filename: &str) -> Option<i64> {
    let mut from = 0usize;
    while let Some(relative) = find_marker(&bytes[from..]) {
        let offset = from + relative;
        if offset + MARKER.len() > bytes.len() {
            break;
        }
        let end = (offset + WINDOW_BYTES).min(bytes.len());
        let mut raw = Vec::with_capacity(end - offset + 1);
        raw.push(b'{');
        raw.extend_from_slice(&bytes[offset..end]);
        if let Some(duration) = track(&raw, filename) {
            return Some(duration);
        }
        from = offset + 1;
    }
    None
}

fn find_marker(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < MARKER.len() {
        return None;
    }
    bytes
        .windows(MARKER.len())
        .position(|window| window == MARKER)
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    use super::{scan, ATTEMPT, RETRY, SLICE};

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn ReadProcessMemory(
            handle: *mut c_void,
            address: usize,
            buffer: *mut c_void,
            size: usize,
            read: *mut usize,
        ) -> i32;
        fn VirtualQueryEx(
            handle: *mut c_void,
            address: usize,
            buffer: *mut Region,
            size: usize,
        ) -> usize;
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Region {
        base: usize,
        allocation: usize,
        allocation_protect: u32,
        size: usize,
        state: u32,
        protect: u32,
        kind: u32,
    }

    struct Process(*mut c_void);
    impl Drop for Process {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    #[derive(Clone, Copy, Default)]
    struct Scan {
        cursor: usize,
        start: usize,
        wrapped: bool,
        spent: Duration,
        bytes: u64,
    }

    impl Scan {
        fn from(cursor: usize) -> Self {
            Self {
                cursor,
                start: cursor,
                ..Default::default()
            }
        }
    }

    enum Step {
        Found(i64, usize),
        Pending,
        Done,
    }

    #[derive(Default)]
    pub struct Cache {
        pid: u32,
        filename: String,
        value: Option<i64>,
        failures: usize,
        checked: Option<Instant>,
        scan: Option<Scan>,
        resume: usize,
        hint: Option<(u32, usize)>,
    }

    impl Cache {
        pub fn new() -> Self {
            Self::default()
        }

        fn reset(&mut self, pid: u32, filename: &str) {
            let same_pid = self.pid == pid;
            self.pid = pid;
            self.filename = filename.to_string();
            self.value = None;
            self.failures = 0;
            self.checked = None;
            self.scan = None;
            self.resume = if same_pid {
                self.hint
                    .filter(|(hint_pid, _)| *hint_pid == pid)
                    .map_or(0, |(_, base)| base)
            } else {
                0
            };
        }

        fn due(&self) -> bool {
            self.value.is_none()
                && self.failures < RETRY.len()
                && self
                    .checked
                    .is_none_or(|at| self.failures == 0 || at.elapsed() >= RETRY[self.failures - 1])
        }

        /// Poll once. Returns duration in ms once the current song is matched.
        pub fn sample(&mut self, pid: u32, filename: &str) -> Option<i64> {
            if pid == 0 || filename.is_empty() {
                self.pid = 0;
                self.filename.clear();
                self.value = None;
                self.scan = None;
                return None;
            }
            if self.pid != pid || self.filename != filename {
                self.reset(pid, filename);
            }
            if let Some(value) = self.value {
                return Some(value);
            }
            if !(self.scan.is_some() || self.due()) {
                return None;
            }
            let mut state = self
                .scan
                .take()
                .unwrap_or_else(|| Scan::from(self.resume));
            match read_slice(pid, filename, &mut state, SLICE) {
                Step::Found(duration, base) => {
                    self.value = Some(duration);
                    self.hint = Some((pid, base));
                    self.scan = None;
                    self.failures = 0;
                    self.checked = None;
                    Some(duration)
                }
                Step::Pending => {
                    self.scan = Some(state);
                    None
                }
                Step::Done => {
                    self.failures += 1;
                    self.checked = Some(Instant::now());
                    self.resume = state.cursor;
                    self.scan = None;
                    None
                }
            }
        }
    }

    fn read_slice(pid: u32, filename: &str, state: &mut Scan, slice: Duration) -> Step {
        if !crate::kugou_timeline::image_is(pid, "KuGou.exe") {
            return Step::Done;
        }
        let handle = unsafe { OpenProcess(0x410, 0, pid) };
        if handle.is_null() {
            return Step::Done;
        }
        let process = Process(handle);
        let started = Instant::now();
        let mut bytes = Vec::new();
        loop {
            let finish = |state: &mut Scan, step: Step| {
                state.spent += started.elapsed();
                step
            };
            if state.spent + started.elapsed() >= ATTEMPT {
                return finish(state, Step::Done);
            }
            if state.wrapped && state.cursor >= state.start {
                return finish(state, Step::Done);
            }
            let mut region = Region::default();
            let end = (unsafe {
                VirtualQueryEx(
                    process.0,
                    state.cursor,
                    &mut region,
                    std::mem::size_of::<Region>(),
                )
            } != 0)
                .then(|| region.base.checked_add(region.size))
                .flatten();
            let Some(end) = end else {
                if state.wrapped || state.start == 0 {
                    return finish(state, Step::Done);
                }
                state.wrapped = true;
                state.cursor = 0;
                continue;
            };
            // MEM_COMMIT | MEM_PRIVATE | PAGE_READWRITE
            if region.state != 0x1000 || region.kind != 0x20000 || region.protect != 0x04 {
                state.cursor = end;
                continue;
            }
            let offset = state.cursor.saturating_sub(region.base);
            if offset >= region.size {
                state.cursor = end;
                continue;
            }
            let size = (region.size - offset).min(1024 * 1024);
            if bytes.len() < size {
                bytes.resize(size, 0);
            }
            let mut read = 0usize;
            let ok = unsafe {
                ReadProcessMemory(
                    process.0,
                    region.base + offset,
                    bytes.as_mut_ptr().cast(),
                    size,
                    &mut read,
                )
            } != 0;
            if ok && read > 0 {
                if let Some(duration) = scan(&bytes[..read], filename) {
                    return finish(state, Step::Found(duration, region.base));
                }
            }
            state.bytes += size as u64;
            state.cursor = if size <= 8192 || offset + size >= region.size {
                end
            } else {
                region.base + offset + size - 8192
            };
            if started.elapsed() >= slice {
                return finish(state, Step::Pending);
            }
        }
    }
}

#[cfg(windows)]
pub use platform::Cache;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_finds_markers_anywhere_including_after_quotes() {
        let raw = br#""""duration":x "\"duration":"232000","filename":"A - B","type":"song","hash":"8c4c4839a9aa418f528ebb7a8ce42afe"}"#;
        assert_eq!(scan(raw, "A - B"), Some(232_000));
        assert!(scan(b"", "A - B").is_none());
        assert!(scan(b"\"", "A - B").is_none());
    }

    #[test]
    fn scan_ignores_unrelated_and_truncated_objects() {
        let raw = br#"junk{"duration":"1000","filename":"Other - Song","type":"song","hash":"0123456789abcdef0123456789abcdef"}garbage{"duration":"232000","filename":"cici_ - Song (Live)","type":"song","hash":"8c4c4839a9aa418f528ebb7a8ce42afe"}trailing"#;
        assert_eq!(scan(raw, "cici_ - Song (Live)"), Some(232_000));
        assert!(scan(&raw[..raw.len() - 20], "cici_ - Song (Live)").is_none());
    }

    #[test]
    fn exact_track_duration_rejects_other_versions_and_invalid_values() {
        let raw = br#"{"duration":"232000","filename":"cici_ - Song (Live)","type":"song","hash":"8c4c4839a9aa418f528ebb7a8ce42afe","progress":"560000"}"#;
        assert_eq!(track(raw, "cici_ - Song (Live)"), Some(232_000));
        assert!(track(raw, "cici_ - Song").is_none());
        assert!(track(raw, "Other - Song (Live)").is_none());
        for invalid in ["0", "-1000", "NaN", "86400000"] {
            let changed = String::from_utf8(raw.to_vec())
                .unwrap()
                .replace("232000", invalid);
            assert!(track(changed.as_bytes(), "cici_ - Song (Live)").is_none());
        }
        assert!(track(b"broken", "cici_ - Song (Live)").is_none());
    }

    #[test]
    #[ignore = "requires KuGou to be playing"]
    fn live_probe_reads_duration() {
        #[cfg(windows)]
        {
            use windows::core::BOOL;
            use windows::Win32::Foundation::{HWND, LPARAM, TRUE};
            use windows::Win32::UI::WindowsAndMessaging::{
                EnumWindows, GetClassNameW, GetWindowTextLengthW, GetWindowTextW,
                GetWindowThreadProcessId,
            };
            struct Ctx { result: Option<(u32, String)> }
            unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let ctx = &mut *(lparam.0 as *mut Ctx);
                let mut class = [0u16; 64];
                let len = GetClassNameW(hwnd, &mut class);
                if String::from_utf16_lossy(&class[..len.max(0) as usize]) != "kugou_ui" {
                    return TRUE;
                }
                let mut title = [0u16; 512];
                let n = GetWindowTextW(hwnd, &mut title);
                let text = String::from_utf16_lossy(&title[..n.max(0) as usize]);
                let Some(filename) = text.trim().strip_suffix(" - 酷狗音乐") else { return TRUE; };
                if filename.contains("酷狗音乐") || !filename.contains(" - ") { return TRUE; }
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid != 0 && crate::kugou_timeline::image_is(pid, "KuGou.exe") {
                    ctx.result = Some((pid, filename.to_string()));
                }
                TRUE
            }
            let mut ctx = Ctx { result: None };
            let started = std::time::Instant::now();
            let (pid, filename) = loop {
                ctx.result = None;
                unsafe { let _ = EnumWindows(Some(visit), LPARAM(&mut ctx as *mut _ as isize)); }
                if let Some(found) = ctx.result.clone() { break found; }
                assert!(started.elapsed() < std::time::Duration::from_secs(12), "no stable KuGou title seen");
                std::thread::sleep(std::time::Duration::from_millis(120));
            };
            println!("track=[{filename}] pid={pid}");
            let mut cache = Cache::new();
            let scan_started = std::time::Instant::now();
            let mut result = None;
            for _ in 0..20 {
                if let Some(duration) = cache.sample(pid, &filename) {
                    result = Some(duration);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            println!("duration={result:?} ms after {:?}", scan_started.elapsed());
            assert!(result.is_some(), "duration should be discovered");
        }
    }

}
