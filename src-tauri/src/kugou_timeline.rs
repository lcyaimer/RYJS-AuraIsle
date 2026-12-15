//! Real KuGou playback position (Windows).
//!
//! KuGou's SMTC option is off by default and its main window is a custom-drawn
//! DirectUI surface without UIAutomation children, so neither Windows media
//! sessions nor the accessibility tree expose its timeline. Borrowing from the
//! open-source project 岛仔 (Renly1994/xiaotang-daozai, MIT), this module reads
//! the playback position directly from `kgplayer.dll`:
//!
//! * A table of verified module fingerprints maps to the position offset.
//! * For an unknown KuGou build, it watches writable PE sections for an `f64`
//!   that advances in lockstep with real time while audio is playing, keeps the
//!   smallest such clock (playback position, not the decode/global timer that
//!   runs ahead) and remembers the offset per module stamp/size.

#[cfg(windows)]
mod platform {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W,
        TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };

    const PROCESS_EXE: &str = "KuGou.exe";
    const MODULE_NAME: &str = "kgplayer.dll";
    const REDISCOVER: Duration = Duration::from_secs(3);
    const LEARN_ATTEMPTS: u8 = 3;
    const LEARN_GAP: Duration = Duration::from_millis(700);
    const LEARN_MAX_GAP: Duration = Duration::from_secs(5);
    const LEARN_LIMIT: usize = 64 * 1024 * 1024;
    const LEARN_ROUNDS: u8 = 3;
    const STUCK: Duration = Duration::from_secs(8);

    #[link(name = "kernel32")]
    extern "system" {
        fn ReadProcessMemory(
            handle: *mut c_void,
            address: usize,
            buffer: *mut c_void,
            size: usize,
            read: *mut usize,
        ) -> i32;
    }

    fn read_f64(handle: HANDLE, address: usize) -> Option<f64> {
        let mut bytes = [0u8; 8];
        let mut read = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                handle.0,
                address,
                bytes.as_mut_ptr().cast(),
                8,
                &mut read,
            )
        } != 0;
        (ok && read == 8).then(|| f64::from_le_bytes(bytes))
    }

    fn read_into(handle: HANDLE, address: usize, buffer: &mut [u8]) -> bool {
        let mut read = 0usize;
        let ok = unsafe {
            ReadProcessMemory(
                handle.0,
                address,
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                &mut read,
            )
        } != 0;
        ok && read == buffer.len()
    }

    fn read_array<const N: usize>(handle: HANDLE, address: usize) -> Option<[u8; N]> {
        let mut bytes = [0u8; N];
        read_into(handle, address, &mut bytes).then_some(bytes)
    }

    struct Process(HANDLE);
    impl Drop for Process {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    impl Process {
        fn open(pid: u32, exe: &str) -> Option<Self> {
            if !image_is(pid, exe) {
                return None;
            }
            let handle = unsafe {
                OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, false, pid)
            }
            .ok()?;
            Some(Process(handle))
        }
    }

    pub fn image_is(pid: u32, exe: &str) -> bool {
        unsafe {
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut size,
            )
            .is_ok();
            let _ = CloseHandle(process);
            if !ok || size == 0 {
                return false;
            }
            let path = String::from_utf16_lossy(&buffer[..size as usize]);
            path.rsplit(['\\', '/'])
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case(exe))
        }
    }

    fn pe_identity(handle: HANDLE, base: usize) -> Option<(u32, u32)> {
        let pe = u32::from_le_bytes(read_array::<4>(handle, base + 60)?) as usize;
        if pe > 4096 {
            return None;
        }
        Some((
            u32::from_le_bytes(read_array::<4>(handle, base + pe + 8)?),
            u32::from_le_bytes(read_array::<4>(handle, base + pe + 80)?),
        ))
    }

    fn writable_sections(handle: HANDLE, base: usize) -> Option<Vec<(usize, usize)>> {
        let pe = u32::from_le_bytes(read_array::<4>(handle, base + 60)?) as usize;
        if pe > 4096 {
            return None;
        }
        let count = u16::from_le_bytes(read_array::<2>(handle, base + pe + 6)?) as usize;
        let optional = u16::from_le_bytes(read_array::<2>(handle, base + pe + 20)?) as usize;
        if count > 96 {
            return None;
        }
        let table = base + pe + 24 + optional;
        let mut sections = Vec::new();
        for index in 0..count {
            let header = read_array::<40>(handle, table + index * 40)?;
            let size = u32::from_le_bytes(header[8..12].try_into().ok()?) as usize;
            let rva = u32::from_le_bytes(header[12..16].try_into().ok()?) as usize;
            let flags = u32::from_le_bytes(header[36..40].try_into().ok()?);
            if flags & 0x8000_0000 != 0 && size > 0 {
                sections.push((rva, (size + 7) & !7));
            }
        }
        Some(sections)
    }

    fn find_module(pid: u32) -> Option<(usize, u32, u32)> {
        let snapshot = unsafe {
            CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid)
        }
        .ok()?;
        let mut entry = MODULEENTRY32W {
            dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found_base = None;
        let mut result = None;
        unsafe {
            if Module32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let end = entry
                        .szModule
                        .iter()
                        .position(|value| *value == 0)
                        .unwrap_or(entry.szModule.len());
                    let name = String::from_utf16_lossy(&entry.szModule[..end]);
                    if name.eq_ignore_ascii_case(MODULE_NAME) {
                        found_base = Some(entry.modBaseAddr as usize);
                        break;
                    }
                    if Module32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
            if let Some(base) = found_base {
                let process = Process::open(pid, PROCESS_EXE)?;
                if let Some((stamp, size)) = pe_identity(process.0, base) {
                    result = Some((base, stamp, size));
                }
            }
        }
        result
    }

    // ---- verified layouts and persisted learned offsets ----

    struct Known {
        stamp: u32,
        size: u32,
        position: usize,
    }

    const KNOWN: &[Known] = &[
        // 10.2.52.25713 (x86) verified live on this machine: kgplayer.dll
        // timestamp 0x659e743b, image size 0x501000, playback position at
        // RVA 0x43b998 (f64 seconds).
        Known {
            stamp: 0x659e_743b,
            size: 0x0050_1000,
            position: 0x0043_b998,
        },
        // Entry from 岛仔 (xiaotang-daozai).
        Known {
            stamp: 0x6ac9_ec86,
            size: 4_587_520,
            position: 0x0039_49f8,
        },
    ];

    fn store_path() -> Option<PathBuf> {
        let root = std::env::var_os("APPDATA")?;
        Some(
            PathBuf::from(root)
                .join("com.auraisle.desktop")
                .join("kugou-timeline.json"),
        )
    }

    fn store_key(stamp: u32, size: u32) -> String {
        format!("{}/{stamp:08x}/{size}", MODULE_NAME.to_ascii_lowercase())
    }

    fn load_learned() -> HashMap<String, usize> {
        let Some(bytes) = store_path().and_then(|path| std::fs::read(path).ok()) else {
            return HashMap::new();
        };
        if bytes.len() > 64 * 1024 {
            return HashMap::new();
        }
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    fn save_learned(map: &HashMap<String, usize>) {
        let Some(path) = store_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(map) {
            let _ = std::fs::write(path, text);
        }
    }

    static LEARNED: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();

    fn learned(stamp: u32, size: u32) -> Option<usize> {
        if cfg!(test) {
            return None;
        }
        let lock = LEARNED.get_or_init(|| Mutex::new(load_learned()));
        lock.lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&store_key(stamp, size))
            .copied()
    }

    fn remember(stamp: u32, size: u32, offset: usize) {
        if cfg!(test) {
            return;
        }
        let lock = LEARNED.get_or_init(|| Mutex::new(load_learned()));
        let mut map = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        map.insert(store_key(stamp, size), offset);
        save_learned(&map);
    }

    fn forget(stamp: u32, size: u32) {
        if cfg!(test) {
            return;
        }
        let lock = LEARNED.get_or_init(|| Mutex::new(load_learned()));
        let mut map = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if map.remove(&store_key(stamp, size)).is_some() {
            save_learned(&map);
        }
    }

    fn layout_for(stamp: u32, size: u32) -> Option<(usize, bool)> {
        if let Some(known) = KNOWN
            .iter()
            .find(|known| known.stamp == stamp && known.size == size)
        {
            return Some((known.position, false));
        }
        learned(stamp, size).map(|offset| (offset, true))
    }

    // ---- auto learning for unknown module builds ----

    /// Whether `new` continues `old` by roughly the elapsed wall time `gap`.
    fn advanced(old: f64, new: f64, gap: f64) -> bool {
        let tolerance = 0.35 + gap * 0.1;
        old.is_finite()
            && new.is_finite()
            && (0.0..3600.0).contains(&old)
            && (0.0..3600.0).contains(&new)
            && (new - old - gap).abs() <= tolerance
    }

    fn advancing(old: &[u8], new: &[u8], gap: f64) -> Vec<(usize, f64)> {
        old.chunks_exact(8)
            .zip(new.chunks_exact(8))
            .enumerate()
            .filter_map(|(index, (a, b))| {
                let old_value = f64::from_le_bytes(a.try_into().ok()?);
                let new_value = f64::from_le_bytes(b.try_into().ok()?);
                advanced(old_value, new_value, gap).then_some((index * 8, new_value))
            })
            .collect()
    }

    enum Learn {
        Pending,
        Found(usize),
        Failed,
    }

    fn decide(candidates: &[(usize, f64)], rounds: u8) -> Learn {
        if candidates.is_empty() {
            return Learn::Failed;
        }
        if rounds < LEARN_ROUNDS {
            return Learn::Pending;
        }
        if candidates.len() > 8 {
            return Learn::Failed;
        }
        let low = candidates
            .iter()
            .map(|(_, value)| *value)
            .fold(f64::MAX, f64::min);
        Learn::Found(
            candidates
                .iter()
                .filter(|(_, value)| *value - low <= 0.5)
                .map(|(offset, _)| *offset)
                .min()
                .unwrap_or_default(),
        )
    }

    struct Learner {
        pid: u32,
        base: usize,
        stamp: u32,
        size: u32,
        attempts: u8,
        sections: Option<Vec<(usize, usize)>>,
        full: Option<Vec<Vec<u8>>>,
        candidates: Vec<(usize, f64)>,
        last: Option<Instant>,
        rounds: u8,
    }

    impl Learner {
        fn new(pid: u32, base: usize, stamp: u32, size: u32, attempts: u8) -> Self {
            Self {
                pid,
                base,
                stamp,
                size,
                attempts,
                sections: None,
                full: None,
                candidates: Vec::new(),
                last: None,
                rounds: 0,
            }
        }

        fn reset(&mut self) {
            self.full = None;
            self.candidates.clear();
            self.last = None;
            self.rounds = 0;
        }

        fn step(&mut self, playing: bool, now: Instant) -> Learn {
            if !playing {
                self.reset();
                return Learn::Pending;
            }
            if self
                .last
                .is_some_and(|at| now.duration_since(at) < LEARN_GAP)
            {
                return Learn::Pending;
            }
            if self
                .last
                .is_some_and(|at| now.duration_since(at) > LEARN_MAX_GAP)
            {
                self.reset();
            }
            if self.sections.is_none() {
                let Some(process) = Process::open(self.pid, PROCESS_EXE) else {
                    return Learn::Failed;
                };
                match writable_sections(process.0, self.base) {
                    Some(sections)
                        if sections.iter().map(|section| section.1).sum::<usize>() <= LEARN_LIMIT =>
                    {
                        self.sections = Some(sections);
                    }
                    Some(_) => return Learn::Failed,
                    None => return Learn::Failed,
                }
            }
            let sections = self.sections.clone().unwrap_or_default();
            let gap = self.last.map(|at| now.duration_since(at).as_secs_f64());
            self.last = Some(now);
            if self.full.is_none() && self.candidates.is_empty() {
                let Some(process) = Process::open(self.pid, PROCESS_EXE) else {
                    return Learn::Failed;
                };
                let mut data = Vec::new();
                for &(rva, len) in &sections {
                    let mut bytes = vec![0u8; len];
                    if read_into(process.0, self.base + rva, &mut bytes) {
                        data.push(bytes);
                    } else {
                        data.push(Vec::new());
                    }
                }
                self.full = Some(data);
                return Learn::Pending;
            }
            let Some(gap) = gap else {
                return Learn::Pending;
            };
            let Some(process) = Process::open(self.pid, PROCESS_EXE) else {
                return Learn::Failed;
            };
            if let Some(full) = self.full.take() {
                for (&(rva, len), old) in sections.iter().zip(&full) {
                    if old.len() != len {
                        continue;
                    }
                    let mut new = vec![0u8; len];
                    if !read_into(process.0, self.base + rva, &mut new) {
                        continue;
                    }
                    self.candidates.extend(
                        advancing(old, &new, gap)
                            .into_iter()
                            .map(|(offset, value)| (rva + offset, value)),
                    );
                    if self.candidates.len() > 4096 {
                        return Learn::Failed;
                    }
                }
            } else {
                let base = self.base;
                self.candidates.retain_mut(|(offset, value)| {
                    let Some(new_value) = read_f64(process.0, base + *offset) else {
                        return false;
                    };
                    let ok = advanced(*value, new_value, gap);
                    *value = new_value;
                    ok
                });
            }
            self.rounds += 1;
            decide(&self.candidates, self.rounds)
        }
    }

    struct Found {
        pid: u32,
        base: usize,
        stamp: u32,
        size: u32,
        offset: usize,
        learned: bool,
    }

    fn sample(found: &Found) -> Option<f64> {
        let process = Process::open(found.pid, PROCESS_EXE)?;
        let (stamp, size) = pe_identity(process.0, found.base)?;
        if stamp != found.stamp || size != found.size {
            return None;
        }
        let value = read_f64(process.0, found.base + found.offset)?;
        (value.is_finite() && (0.0..86400.0).contains(&value)).then_some(value)
    }

    /// Stateful reader owned by KuGou's monitor.
    pub struct Reader {
        found: Option<Found>,
        learner: Option<Learner>,
        missed_at: Option<Instant>,
        rejected: Option<(u32, Instant)>,
        stuck: Option<(f64, Instant)>,
        title_key: String,
    }

    impl Default for Reader {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Reader {
        pub fn new() -> Self {
            Self {
                found: None,
                learner: None,
                missed_at: None,
                rejected: None,
                stuck: None,
                title_key: String::new(),
            }
        }

        pub fn forget_track(&mut self) {
            self.stuck = None;
            self.title_key.clear();
        }

        /// Sample the raw playback position in seconds.
        ///
        /// `playing` should be true whenever audio is audible or the clock was
        /// already advancing; it is only used to drive/reject auto learning.
        pub fn sample(
            &mut self,
            pid: u32,
            title_key: &str,
            playing: bool,
            now: Instant,
        ) -> Option<f64> {
            if self.title_key != title_key {
                self.title_key = title_key.to_string();
                self.stuck = None;
            }
            if let Some(found) = self.found.take() {
                if found.pid != pid {
                    self.stuck = None;
                } else {
                    match sample(&found) {
                        Some(value) => {
                            if found.learned
                                && invalid_learned(&mut self.stuck, Some(value), playing)
                            {
                                forget(found.stamp, found.size);
                                self.stuck = None;
                                self.learner = Some(Learner::new(
                                    found.pid, found.base, found.stamp, found.size, 0,
                                ));
                                return None;
                            }
                            self.found = Some(found);
                            return Some(value);
                        }
                        None => {
                            self.stuck = None;
                        }
                    }
                }
            }
            if let Some(mut learner) = self.learner.take() {
                if learner.pid == pid {
                    match learner.step(playing, now) {
                        Learn::Pending => {
                            self.learner = Some(learner);
                            return None;
                        }
                        Learn::Found(offset) => {
                            remember(learner.stamp, learner.size, offset);
                            self.found = Some(Found {
                                pid: learner.pid,
                                base: learner.base,
                                stamp: learner.stamp,
                                size: learner.size,
                                offset,
                                learned: true,
                            });
                            return self.found.as_ref().and_then(sample);
                        }
                        Learn::Failed => {
                            let attempts = learner.attempts + 1;
                            if attempts < LEARN_ATTEMPTS {
                                self.learner = Some(Learner::new(
                                    learner.pid,
                                    learner.base,
                                    learner.stamp,
                                    learner.size,
                                    attempts,
                                ));
                            } else {
                                self.rejected = Some((learner.pid, now));
                                self.missed_at = Some(now);
                            }
                            return None;
                        }
                    }
                }
            }
            if self
                .missed_at
                .is_some_and(|at| now.duration_since(at) < REDISCOVER)
            {
                return None;
            }
            if self
                .rejected
                .as_ref()
                .is_some_and(|(rejected_pid, at)| {
                    *rejected_pid == pid && now.duration_since(*at) < Duration::from_secs(60)
                })
            {
                return None;
            }
            self.rejected = None;
            let Some((base, stamp, size)) = find_module(pid) else {
                self.missed_at = Some(now);
                return None;
            };
            if let Some((offset, learned)) = layout_for(stamp, size) {
                self.found = Some(Found {
                    pid,
                    base,
                    stamp,
                    size,
                    offset,
                    learned,
                });
                self.missed_at = None;
                self.stuck = None;
                return self.found.as_ref().and_then(sample);
            }
            self.learner = Some(Learner::new(pid, base, stamp, size, 0));
            None
        }
    }

    fn invalid_learned(slot: &mut Option<(f64, Instant)>, position: Option<f64>, playing: bool) -> bool {
        let Some(position) = position else {
            return playing;
        };
        if !playing {
            *slot = None;
            return false;
        }
        match *slot {
            Some((value, since)) if (value - position).abs() < 0.01 => since.elapsed() >= STUCK,
            _ => {
                *slot = Some((position, Instant::now()));
                false
            }
        }
    }

    /// One-off read used to verify a seek. Only works with known or previously
    /// learned layouts (does not start learning on its own).
    pub fn read_once(pid: u32) -> Option<f64> {
        let (base, stamp, size) = find_module(pid)?;
        let (offset, _) = layout_for(stamp, size)?;
        let process = Process::open(pid, PROCESS_EXE)?;
        let value = read_f64(process.0, base + offset)?;
        (value.is_finite() && (0.0..86400.0).contains(&value)).then_some(value)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn bytes(values: &[f64]) -> Vec<u8> {
            values.iter().flat_map(|value| value.to_le_bytes()).collect()
        }

        #[test]
        fn learning_keeps_only_values_advancing_with_real_time() {
            let old = bytes(&[5.0, 12.0, 1.0, 7200.0, 12000.0]);
            let new = bytes(&[5.0, 12.8, 9.0, 7200.8, 12800.0]);
            assert_eq!(advancing(&old, &new, 0.8), vec![(8, 12.8)]);
            assert!(advanced(30.0, 31.1, 1.0));
            assert!(!advanced(30.0, 30.0, 1.0));
            assert!(!advanced(f64::NAN, 1.0, 1.0));
        }

        #[test]
        fn learning_picks_the_smallest_advancing_clock() {
            assert!(matches!(decide(&[], 1), Learn::Failed));
            assert!(matches!(decide(&[(16, 10.0)], 2), Learn::Pending));
            assert!(matches!(
                decide(&[(32, 10.0), (16, 10.2)], 3),
                Learn::Found(16)
            ));
            // KuGou keeps a decode/global clock ahead of the playback position.
            assert!(matches!(
                decide(&[(0x43b988, 225.34), (0x43b998, 23.01)], 3),
                Learn::Found(0x43b998)
            ));
            let many: Vec<_> = (0..9).map(|index| (index * 8, 10.0)).collect();
            assert!(matches!(decide(&many, 3), Learn::Failed));
        }

        #[test]
        fn known_layout_resolves_for_verified_build() {
            assert_eq!(
                layout_for(0x659e_743b, 0x0050_1000).map(|(offset, learned)| (offset, learned)),
                Some((0x0043_b998, false))
            );
            assert_eq!(layout_for(0x6ac9_ec86, 4_587_520).map(|(offset, _)| offset), Some(0x0039_49f8));
        }

        #[test]
        #[ignore = "requires KuGou to be playing"]
        fn live_probe_reads_position() {
            use windows::Win32::UI::WindowsAndMessaging::{
                EnumWindows, GetClassNameW, GetWindowTextLengthW, GetWindowTextW,
                GetWindowThreadProcessId,
            };
            struct Ctx {
                pid: u32,
            }
            unsafe extern "system" fn find(hwnd: windows::Win32::Foundation::HWND, lparam: windows::Win32::Foundation::LPARAM) -> windows::core::BOOL {
                let ctx = &mut *(lparam.0 as *mut Ctx);
                let mut class = [0u16; 64];
                let len = GetClassNameW(hwnd, &mut class);
                let name = String::from_utf16_lossy(&class[..len.max(0) as usize]);
                if name == "kugou_ui" && GetWindowTextLengthW(hwnd) > 0 {
                    let mut title = vec![0u16; 512];
                    let n = GetWindowTextW(hwnd, &mut title);
                    let text = String::from_utf16_lossy(&title[..n.max(0) as usize]);
                    if text.contains("酷狗音乐") && !text.contains("桌面歌词") {
                        let mut pid = 0;
                        GetWindowThreadProcessId(hwnd, Some(&mut pid));
                        if pid != 0 {
                            ctx.pid = pid;
                        }
                    }
                }
                true.into()
            }
            let mut ctx = Ctx { pid: 0 };
            unsafe {
                let _ = EnumWindows(Some(find), windows::Win32::Foundation::LPARAM(&mut ctx as *mut _ as isize));
            }
            assert!(ctx.pid != 0, "KuGou window not found");
            let now = Instant::now();
            let value = read_once(ctx.pid);
            println!("pid={} known/learned read={value:?}", ctx.pid);
            let mut reader = Reader::new();
            let mut out = None;
            for _ in 0..12 {
                if let Some(v) = reader.sample(ctx.pid, "probe", true, Instant::now()) {
                    out = Some(v);
                    break;
                }
                std::thread::sleep(Duration::from_millis(750));
            }
            let found = out.expect("reader should learn or read position");
            println!("found={found:.3} after {:?} offset-known={value:?}", now.elapsed());
        }
    }
}

#[cfg(windows)]
pub use platform::{image_is, read_once, Reader};
