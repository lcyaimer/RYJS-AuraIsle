//! Best-effort metadata for the Bilibili PC client's "精选" feed.
//!
//! The desktop client publishes one generic Windows media session for the
//! whole app (`哔哩哔哩 ... 干杯~-bilibili`) with no artwork or timeline. The
//! 精选 page also keeps the native window caption fixed, so neither SMTC nor
//! the window title contains the video that is actually playing.
//!
//! The client does, however, keep two local breadcrumbs while the feed plays:
//! it heartbeats the visible/preloaded videos through the public
//! `/x/player/online/total` endpoint, and it paints the current title and UP
//! name in the lower-left corner of its frameless window. We read the public
//! video ids out of its Chromium cache index, fetch their public titles and
//! covers, OCR that corner with Windows' built-in Chinese OCR, and fuzzy-match
//! the OCR text against the candidate titles.
//!
//! Only a confident match is published; otherwise the island keeps showing the
//! normal SMTC metadata. Nothing is written to the Bilibili client, no cookies
//! or account data are read, and the only network calls are unauthenticated
//! public video-info requests. If the client changes its cache layout or the
//! OCR language is unavailable, this module simply stays inactive.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::BOOL;
use windows::core::{Interface, HSTRING};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::Buffer;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::WinRT::IBufferByteAccess;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowRect, GetWindowTextW, IsIconic, IsWindowVisible,
};

const SESSION_MARKER: &str = "https://api.bilibili.com/x/player/online/total?";
const GENERIC_TITLE_MARKERS: [&str; 2] = ["干杯", "゜"];
const ACTIVE_CANDIDATE_WINDOW: u64 = 60;
const MAX_CANDIDATES: usize = 16;
const MAX_CACHE_BYTES: u64 = 32 * 1024 * 1024;
const METADATA_TTL: Duration = Duration::from_secs(6 * 60 * 60);
const FETCH_RETRY: Duration = Duration::from_secs(30);
const RESULT_TTL: Duration = Duration::from_secs(20);
const OCR_INTERVAL: Duration = Duration::from_millis(2800);

#[derive(Clone)]
pub struct SelectedVideo {
    pub bvid: String,
    pub title: String,
    pub owner: String,
    pub cover: String,
    seen: Instant,
}

struct Monitor {
    active: AtomicBool,
    result: Mutex<Option<SelectedVideo>>,
}

static MONITOR: OnceLock<Monitor> = OnceLock::new();

#[cfg(test)]
impl SelectedVideo {
    pub(crate) fn for_test(bvid: &str, title: &str, owner: &str, cover: &str) -> Self {
        Self {
            bvid: bvid.to_string(),
            title: title.to_string(),
            owner: owner.to_string(),
            cover: cover.to_string(),
            seen: Instant::now(),
        }
    }
}

#[derive(Clone)]
struct CandidateRef {
    aid: u64,
    bvid: String,
    ts: u64,
}

#[derive(Clone)]
struct Candidate {
    bvid: String,
    title: String,
    owner: String,
    cover: String,
    fetched: Instant,
}

pub fn start() {
    let monitor = Monitor {
        active: AtomicBool::new(false),
        result: Mutex::new(None),
    };
    if MONITOR.set(monitor).is_err() {
        return;
    }
    std::thread::spawn(run);
}

/// Called by the media watcher on every poll. The detector only does work while
/// the selected session is the Bilibili app with its generic placeholder title.
pub fn set_active(active: bool) {
    if let Some(monitor) = MONITOR.get() {
        monitor.active.store(active, Ordering::Relaxed);
    }
}

/// Latest confident match. The detector refreshes `seen` while its candidate
/// is still active, so a stale title disappears even when OCR temporarily
/// cannot see the overlay.
pub fn current() -> Option<SelectedVideo> {
    let monitor = MONITOR.get()?;
    let guard = monitor
        .result
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let value = guard.as_ref()?;
    if value.seen.elapsed() > RESULT_TTL {
        return None;
    }
    Some(value.clone())
}

pub fn is_bilibili_app(app_id: &str) -> bool {
    let lower = app_id.to_lowercase();
    lower.contains("bilibili") || app_id.contains("哔哩哔哩")
}

/// The client's one and only SMTC title. A real video title (for players that
/// publish one) must never be replaced by the OCR pipeline.
pub fn is_generic_bilibili_title(title: &str) -> bool {
    let value = title.trim();
    if value.is_empty() {
        return true;
    }
    let has_app_name = value.contains("哔哩哔哩") || value.to_lowercase().contains("bilibili");
    has_app_name
        && (GENERIC_TITLE_MARKERS
            .iter()
            .any(|marker| value.contains(marker))
            || value.eq_ignore_ascii_case("bilibili"))
}

fn run() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let mut engine = create_ocr_engine();
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(3))
        .connect_timeout(Duration::from_secs(2))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/124.0 Safari/537.36",
        )
        .build()
        .ok();
    let mut candidates: HashMap<u64, Candidate> = HashMap::new();
    let mut failures: HashMap<u64, Instant> = HashMap::new();
    let mut matched_aid: Option<u64> = None;

    loop {
        let active = MONITOR
            .get()
            .map(|monitor| monitor.active.load(Ordering::Relaxed))
            .unwrap_or(false);
        if !active {
            clear_result();
            matched_aid = None;
            candidates.clear();
            failures.clear();
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }

        let refs = scan_active_candidates();
        if refs.is_empty() {
            // The cache may be mid-write, or playback may be paused while the
            // feed page is still the selected Bilibili session. Keep the last
            // confident title alive; switching away or closing the session
            // clears the detector through set_active(false).
            touch_result();
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        // Feed heartbeats omit bvid; a bvid-bearing entry usually belongs to
        // a separate normal player window. Prefer the feed's own set when we
        // have one, so a paused regular video cannot win the OCR match.
        let feed_refs: Vec<CandidateRef> = refs
            .iter()
            .filter(|entry| entry.bvid.is_empty())
            .cloned()
            .collect();
        let refs = if feed_refs.is_empty() {
            refs
        } else {
            feed_refs
        };

        if let Some(client) = &client {
            fetch_missing(client, &refs, &mut candidates, &mut failures);
        }

        if engine.is_none() {
            engine = create_ocr_engine();
        }

        let ocr_text = engine
            .as_ref()
            .and_then(|engine| capture_title_text(engine));
        let confident = ocr_text
            .as_deref()
            .and_then(|text| best_match(text, &refs, &candidates));

        if let Some((aid, candidate, score, margin)) = confident {
            if score >= 0.52 && (margin >= 0.12 || score >= 0.85) {
                matched_aid = Some(aid);
                publish(&candidate);
            } else {
                keep_previous(matched_aid, &refs, &candidates);
            }
        } else {
            keep_previous(matched_aid, &refs, &candidates);
        }

        std::thread::sleep(OCR_INTERVAL);
    }
}

fn keep_previous(
    matched_aid: Option<u64>,
    refs: &[CandidateRef],
    candidates: &HashMap<u64, Candidate>,
) {
    let Some(aid) = matched_aid else {
        return;
    };
    if refs.iter().any(|entry| entry.aid == aid) && candidates.contains_key(&aid) {
        if let Some(monitor) = MONITOR.get() {
            let mut guard = monitor
                .result
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(value) = guard.as_mut() {
                value.seen = Instant::now();
            }
        }
    } else {
        clear_result();
    }
}

fn publish(candidate: &Candidate) {
    let Some(monitor) = MONITOR.get() else {
        return;
    };
    let mut guard = monitor
        .result
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(SelectedVideo {
        bvid: candidate.bvid.clone(),
        title: candidate.title.clone(),
        owner: candidate.owner.clone(),
        cover: candidate.cover.clone(),
        seen: Instant::now(),
    });
}

fn touch_result() {
    if let Some(monitor) = MONITOR.get() {
        let mut guard = monitor
            .result
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(value) = guard.as_mut() {
            value.seen = Instant::now();
        }
    }
}

fn clear_result() {
    if let Some(monitor) = MONITOR.get() {
        *monitor
            .result
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

fn cache_index_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let mut path = PathBuf::from(appdata);
    path.push("bilibili");
    path.push("Cache");
    path.push("Cache_Data");
    path.push("data_1");
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

fn url_char(value: char) -> bool {
    value.is_ascii_alphanumeric() || "/:?=&._-%~+".contains(value)
}

fn parse_query(value: &str) -> Option<(u64, String, u64)> {
    let mut aid = None;
    let mut bvid = String::new();
    let mut ts = 0;
    for part in value.split('&') {
        let Some((key, raw)) = part.split_once('=') else {
            continue;
        };
        match key {
            "aid" => aid = raw.parse::<u64>().ok(),
            "bvid" => bvid = raw.to_string(),
            "ts" => ts = raw.parse::<u64>().unwrap_or(0),
            _ => {}
        }
    }
    Some((aid?, bvid, ts))
}

fn parse_online_urls(text: &str) -> Vec<CandidateRef> {
    let mut by_aid: HashMap<u64, CandidateRef> = HashMap::new();
    let mut cursor = 0;
    while let Some(offset) = text[cursor..].find(SESSION_MARKER) {
        let start = cursor + offset + SESSION_MARKER.len();
        let rest = &text[start..];
        let end = rest
            .find(|value: char| !url_char(value))
            .unwrap_or(rest.len());
        if let Some((aid, bvid, ts)) = parse_query(&rest[..end]) {
            let entry = CandidateRef { aid, bvid, ts };
            match by_aid.get(&aid) {
                Some(previous) if previous.ts >= ts => {}
                _ => {
                    by_aid.insert(aid, entry);
                }
            }
        }
        cursor = start;
    }

    let max_ts = by_aid.values().map(|entry| entry.ts).max().unwrap_or(0);
    let mut refs: Vec<CandidateRef> = by_aid
        .into_values()
        .filter(|entry| max_ts.saturating_sub(entry.ts) <= ACTIVE_CANDIDATE_WINDOW)
        .collect();
    refs.sort_by(|a, b| b.ts.cmp(&a.ts));
    refs.truncate(MAX_CANDIDATES);
    refs
}

fn scan_active_candidates() -> Vec<CandidateRef> {
    let Some(path) = cache_index_path() else {
        return Vec::new();
    };
    let Ok(metadata) = std::fs::metadata(&path) else {
        return Vec::new();
    };
    if metadata.len() == 0 || metadata.len() > MAX_CACHE_BYTES {
        return Vec::new();
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    parse_online_urls(&text)
}

fn fetch_missing(
    client: &reqwest::blocking::Client,
    refs: &[CandidateRef],
    candidates: &mut HashMap<u64, Candidate>,
    failures: &mut HashMap<u64, Instant>,
) {
    let mut fetched = 0;
    for entry in refs {
        if fetched >= 4 {
            break;
        }
        if candidates
            .get(&entry.aid)
            .map(|candidate| candidate.fetched.elapsed() < METADATA_TTL)
            .unwrap_or(false)
        {
            continue;
        }
        if failures
            .get(&entry.aid)
            .map(|at| at.elapsed() < FETCH_RETRY)
            .unwrap_or(false)
        {
            continue;
        }
        fetched += 1;
        match fetch_candidate(client, entry.aid) {
            Some(candidate) => {
                candidates.insert(entry.aid, candidate);
                failures.remove(&entry.aid);
            }
            None => {
                failures.insert(entry.aid, Instant::now());
            }
        }
    }
}

fn fetch_candidate(client: &reqwest::blocking::Client, aid: u64) -> Option<Candidate> {
    let response = client
        .get(format!(
            "https://api.bilibili.com/x/web-interface/view?aid={aid}"
        ))
        .header("Referer", "https://www.bilibili.com/")
        .header("Accept", "application/json")
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let payload: serde_json::Value = response.json().ok()?;
    if payload.get("code")?.as_i64()? != 0 {
        return None;
    }
    let data = payload.get("data")?;
    let title = data.get("title")?.as_str()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let owner = data
        .get("owner")
        .and_then(|owner| owner.get("name"))
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let bvid = data
        .get("bvid")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let cover = data
        .get("pic")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .replace("http://", "https://");
    Some(Candidate {
        bvid,
        title,
        owner,
        cover,
        fetched: Instant::now(),
    })
}

fn best_match(
    text: &str,
    refs: &[CandidateRef],
    candidates: &HashMap<u64, Candidate>,
) -> Option<(u64, Candidate, f64, f64)> {
    let lines: Vec<&str> = text
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let mut scored: Vec<(u64, Candidate, f64)> = Vec::new();
    for entry in refs {
        let Some(candidate) = candidates.get(&entry.aid) else {
            continue;
        };
        let mut score = score_text(text, &candidate.title);
        for line in &lines {
            score = score.max(score_text(line, &candidate.title));
        }
        if score > 0.0 {
            scored.push((entry.aid, candidate.clone(), score));
        }
    }
    scored.sort_by(|a, b| b.2.total_cmp(&a.2));
    let (aid, candidate, score) = scored.first()?.clone();
    if score < 0.2 {
        return None;
    }
    let second = scored.get(1).map(|entry| entry.2).unwrap_or(0.0);
    Some((aid, candidate, score, score - second))
}

fn score_text(text: &str, title: &str) -> f64 {
    let text = normalize_match(text);
    let title = normalize_match(title);
    if text.chars().count() < 4 || title.chars().count() < 4 {
        return 0.0;
    }
    let text: Vec<char> = text.chars().collect();
    let title: Vec<char> = title.chars().collect();
    let common = longest_common_subsequence(&text, &title);
    common as f64 / text.len().min(title.len()) as f64
}

fn normalize_match(value: &str) -> String {
    value
        .chars()
        .flat_map(|character| character.to_lowercase())
        .filter(|character| character.is_alphanumeric())
        .collect()
}

fn longest_common_subsequence(left: &[char], right: &[char]) -> usize {
    if left.is_empty() || right.is_empty() {
        return 0;
    }
    let mut previous = vec![0u32; right.len() + 1];
    let mut current = vec![0u32; right.len() + 1];
    for &left_char in left {
        for (index, &right_char) in right.iter().enumerate() {
            current[index + 1] = if left_char == right_char {
                previous[index] + 1
            } else {
                previous[index + 1].max(current[index])
            };
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()] as usize
}

fn create_ocr_engine() -> Option<OcrEngine> {
    if let Ok(language) = Language::CreateLanguage(&HSTRING::from("zh-Hans-CN")) {
        if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
            return Some(engine);
        }
    }
    OcrEngine::TryCreateFromUserProfileLanguages().ok()
}

fn is_generic_window_title(title: &str) -> bool {
    title.contains("哔哩哔哩")
        && (GENERIC_TITLE_MARKERS
            .iter()
            .any(|marker| title.contains(marker))
            || title.trim().eq_ignore_ascii_case("哔哩哔哩"))
}

unsafe extern "system" fn find_window_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = unsafe { &mut *(lparam.0 as *mut Option<HWND>) };
    if !unsafe { IsWindowVisible(hwnd).as_bool() } || unsafe { IsIconic(hwnd).as_bool() } {
        return BOOL(1);
    }
    let mut class = [0u16; 64];
    let class_length = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
    if String::from_utf16_lossy(&class[..class_length]) != "Chrome_WidgetWin_1" {
        return BOOL(1);
    }
    let mut title = [0u16; 512];
    let title_length = unsafe { GetWindowTextW(hwnd, &mut title) }.max(0) as usize;
    let title = String::from_utf16_lossy(&title[..title_length]);
    if !is_generic_window_title(&title) {
        return BOOL(1);
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return BOOL(1);
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    // The client's compact / mini-player window does not paint the 精选 title
    // strip; the full feed window does.
    if width < 640 || height < 360 {
        return BOOL(1);
    }
    *found = Some(hwnd);
    BOOL(0)
}

fn find_bilibili_window() -> Option<HWND> {
    let mut found: Option<HWND> = None;
    let _ = unsafe {
        EnumWindows(
            Some(find_window_callback),
            LPARAM(&mut found as *mut Option<HWND> as isize),
        )
    };
    found
}

struct WindowCapture {
    pixels: Vec<u8>,
    width: usize,
    height: usize,
}

fn capture_window(hwnd: HWND) -> Option<WindowCapture> {
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect).ok()?;
    }
    let width = (rect.right - rect.left).max(0) as usize;
    let height = (rect.bottom - rect.top).max(0) as usize;
    if width < 640 || height < 360 || width > 4096 || height > 4096 {
        return None;
    }

    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width as i32;
    info.bmiHeader.biHeight = -(height as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB.0;

    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) => bitmap,
            Err(_) => {
                let _ = DeleteDC(dc);
                return None;
            }
        };
        let old = SelectObject(dc, HGDIOBJ(bitmap.0));
        let printed = PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(2)).as_bool();
        SelectObject(dc, old);
        let capture = if printed && !bits.is_null() {
            let length = width * height * 4;
            let mut pixels = vec![0u8; length];
            std::ptr::copy_nonoverlapping(bits as *const u8, pixels.as_mut_ptr(), length);
            Some(WindowCapture {
                pixels,
                width,
                height,
            })
        } else {
            None
        };
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        capture
    }
}

fn capture_title_text(engine: &OcrEngine) -> Option<String> {
    let hwnd = find_bilibili_window()?;
    let capture = capture_window(hwnd)?;
    let width = capture.width;
    let height = capture.height;

    // The 精选 overlay puts the UP name, follower count and title in the
    // bottom-left corner. Ratios keep this working at different window sizes
    // and DPI scales; the OCR text only has to be good enough to rank the
    // handful of active candidates, not to be pixel-perfect.
    let x0 = ((width as f32 * 0.025).round() as usize).min(width.saturating_sub(1));
    let x1 = ((width as f32 * 0.56).round() as usize).clamp(x0 + 1, width);
    let y0 = ((height as f32 * 0.76).round() as usize).min(height.saturating_sub(1));
    let y1 = ((height as f32 * 0.93).round() as usize).clamp(y0 + 1, height);
    let crop_width = x1 - x0;
    let crop_height = y1 - y0;

    let mut crop = vec![0u8; crop_width * crop_height * 4];
    for row in 0..crop_height {
        let source = ((y0 + row) * width + x0) * 4;
        let target = row * crop_width * 4;
        crop[target..target + crop_width * 4]
            .copy_from_slice(&capture.pixels[source..source + crop_width * 4]);
    }

    let scale = if crop_width * 2 <= 2400 {
        2usize
    } else {
        1usize
    };
    let (image, image_width, image_height) = if scale == 2 {
        (
            scale_up_nearest(&crop, crop_width, crop_height, 2),
            crop_width * 2,
            crop_height * 2,
        )
    } else {
        (crop, crop_width, crop_height)
    };

    let bitmap = software_bitmap(&image, image_width, image_height)?;
    let operation = engine.RecognizeAsync(&bitmap).ok()?;
    let result = operation.join().ok()?;
    let text = result.Text().ok()?.to_string();
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

fn software_bitmap(bytes: &[u8], width: usize, height: usize) -> Option<SoftwareBitmap> {
    let length = width.checked_mul(height)?.checked_mul(4)?;
    let length = u32::try_from(length).ok()?;
    if bytes.len() < length as usize {
        return None;
    }
    let buffer = Buffer::Create(length).ok()?;
    buffer.SetLength(length).ok()?;
    let access: IBufferByteAccess = buffer.cast().ok()?;
    let pointer = unsafe { access.Buffer().ok()? };
    if pointer.is_null() {
        return None;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, length as usize);
    }
    SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
        BitmapAlphaMode::Ignore,
    )
    .ok()
}

fn scale_up_nearest(
    source: &[u8],
    source_width: usize,
    source_height: usize,
    factor: usize,
) -> Vec<u8> {
    if factor <= 1 {
        return source.to_vec();
    }
    let target_width = source_width * factor;
    let target_height = source_height * factor;
    let mut target = vec![0u8; target_width * target_height * 4];
    for target_y in 0..target_height {
        let source_y = target_y / factor;
        for target_x in 0..target_width {
            let source_x = target_x / factor;
            let source_index = (source_y * source_width + source_x) * 4;
            let target_index = (target_y * target_width + target_x) * 4;
            target[target_index..target_index + 4]
                .copy_from_slice(&source[source_index..source_index + 4]);
        }
    }
    // Nearest-neighbour upscaling is deliberate: it keeps glyph edges crisp,
    // which Windows OCR handles better than the blurred result of averaging.
    target
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(aid: u64, title: &str) -> (CandidateRef, Candidate) {
        (
            CandidateRef {
                aid,
                bvid: format!("BV{aid}"),
                ts: 100,
            },
            Candidate {
                bvid: format!("BV{aid}"),
                title: title.to_string(),
                owner: String::new(),
                cover: String::new(),
                fetched: Instant::now(),
            },
        )
    }

    #[test]
    fn detects_generic_bilibili_titles() {
        assert!(is_generic_bilibili_title(
            "哔哩哔哩 (゜-゜)つロ 干杯~-bilibili"
        ));
        assert!(is_generic_bilibili_title(""));
        assert!(!is_generic_bilibili_title("【测试】一个真正的视频标题"));
        assert!(is_bilibili_app("哔哩哔哩.exe"));
        assert!(is_bilibili_app("com.bilibili.bilibiliPC"));
        assert!(!is_bilibili_app("QQMusic.exe"));
    }

    #[test]
    fn parses_active_heartbeats() {
        let text = concat!(
            "https://api.bilibili.com/x/player/online/total?aid=11&cid=21&ts=100\0",
            "https://api.bilibili.com/x/player/online/total?aid=12&cid=22&bvid=BV1xx&ts=90\0",
            "https://api.bilibili.com/x/player/online/total?aid=11&cid=21&ts=110\0",
            "https://api.bilibili.com/x/player/online/total?aid=13&cid=23&ts=1\0",
        );
        let refs = parse_online_urls(text);
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].aid, 11);
        assert_eq!(refs[0].ts, 110);
        assert_eq!(refs[1].aid, 12);
        assert_eq!(refs[1].bvid, "BV1xx");
    }

    #[test]
    fn ocr_text_ranks_the_real_title_first() {
        let ocr = concat!(
            "阵 + 关 注 | 1247 万 粉 丝 · 1905.8 万 点 赞 | ",
            "华 人 厨 师 遇 軎 案 谷 爱 凌 下 炀 发 声 怼 网 友 唤 团 结 v"
        );
        let entries = [
            (11, "华人厨师遇害案谷爱凌下场发声 怼网友唤团结"),
            (12, "《大通透时代》《看完视频整个人都通透了》"),
            (13, "据说欧尼跳这个舞更有感觉【恋爱的条件】"),
            (
                14,
                "战至巅峰!挽昼两限金满星绝境达成!这就是绝区零萌新耗时三天的流程演绎!",
            ),
            (15, "所以，他又出手了..."),
        ];
        let mut refs = Vec::new();
        let mut candidates = HashMap::new();
        for (aid, title) in entries {
            let (entry, candidate) = candidate(aid, title);
            refs.push(entry);
            candidates.insert(aid, candidate);
        }
        let (aid, _, score, margin) = best_match(ocr, &refs, &candidates).unwrap();
        assert_eq!(aid, 11);
        assert!(score > 0.7, "score was {score}");
        assert!(margin > 0.4, "margin was {margin}");
    }

    #[test]
    fn rejects_unrelated_ocr_text() {
        let entries = [
            (11, "华人厨师遇害案谷爱凌下场发声 怼网友唤团结"),
            (12, "据说欧尼跳这个舞更有感觉【恋爱的条件】"),
        ];
        let mut refs = Vec::new();
        let mut candidates = HashMap::new();
        for (aid, title) in entries {
            let (entry, candidate) = candidate(aid, title);
            refs.push(entry);
            candidates.insert(aid, candidate);
        }
        assert!(best_match("一只猫从窗台上跳了下来", &refs, &candidates).is_none());
    }

    /// Read-only probe used while tuning the Bilibili 精选 integration. Run it
    /// with a video open in the client:
    /// `cargo test live_capture_probe -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_capture_probe() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let refs = scan_active_candidates();
        println!(
            "active aids: {:?}",
            refs.iter().map(|entry| entry.aid).collect::<Vec<_>>()
        );
        let engine = create_ocr_engine().expect("Windows Chinese OCR engine");
        for index in 0..3 {
            println!("frame {index}: {:?}", capture_title_text(&engine));
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    /// End-to-end probe for the detector thread. It expects a visible Bilibili
    /// 精选 window (or the mock page used during development):
    /// `cargo test live_detector_probe -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_detector_probe() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        start();
        set_active(true);
        for index in 0..10 {
            std::thread::sleep(Duration::from_secs(2));
            if let Some(value) = current() {
                println!(
                    "matched aid=bvid:{} title={} owner={} cover={}",
                    value.bvid, value.title, value.owner, value.cover
                );
                return;
            }
            println!("waiting {index}");
        }
        panic!("detector did not publish a match");
    }
}
