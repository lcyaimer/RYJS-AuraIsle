//! Local KuGou KRC lyric reader.
//!
//! KuGou stores the exact lyrics and native timestamps it displays in its own
//! `Lyric` directory (`%APPDATA%\KuGou8\KuGou.ini` → `LyricPath`, usually
//! `C:\KuGou\Lyric`). Reading those files avoids the timing/version drift that
//! comes from re-fetching a same-titled song from another catalog.
//!
//! The KRC format and matching rules follow the open-source project 岛仔
//! (Renly1994/xiaotang-daozai, MIT): `krc1` header, XOR key, zlib payload,
//! strict filename/artist/version/duration matching.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use flate2::read::ZlibDecoder;
use serde::Serialize;

const LIMIT: usize = 2 * 1024 * 1024;
const MAX_FILES: usize = 4000;
const KEY: [u8; 16] = [
    0x40, 0x47, 0x61, 0x77, 0x5e, 0x32, 0x74, 0x47, 0x51, 0x36, 0x31, 0x2d, 0xce, 0xd2, 0x6e,
    0x69,
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KrcLine {
    pub time_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KugouLyrics {
    pub lines: Vec<KrcLine>,
    pub total_ms: Option<i64>,
    pub file: String,
}

fn normalize(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn artist_set(artist: &str) -> Vec<String> {
    let mut parts: Vec<String> = artist
        .split(['/', '、', ',', '，', '&', ';', '；'])
        .map(normalize)
        .filter(|value| !value.is_empty())
        .collect();
    parts.sort();
    parts.dedup();
    parts
}

/// Remove a trailing `feat. ...` / `ft ...` guest credit while keeping
/// version markers like `(Live)` or `(Remix)` intact.
fn split_feature(text: &str) -> (String, String) {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let mut best: Option<(usize, usize)> = None;
    for index in 0..bytes.len() {
        if !lower.is_char_boundary(index) {
            continue;
        }
        let boundary = index == 0
            || !bytes[index - 1].is_ascii_alphanumeric();
        if !boundary {
            continue;
        }
        let rest = &lower[index..];
        let token_len = if rest.starts_with("featuring") {
            9
        } else if rest.starts_with("feat") {
            4
        } else if rest.starts_with("ft") {
            2
        } else {
            continue;
        };
        let after = index + token_len;
        if after < bytes.len() && bytes[after].is_ascii_alphanumeric() {
            continue;
        }
        // Require what follows to be the final credit group: optional dot and
        // whitespace, then guest names up to the end of the title.
        let mut cursor = after;
        if cursor < bytes.len() && bytes[cursor] == b'.' {
            cursor += 1;
        }
        let mut spaces = 0;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
            spaces += 1;
        }
        if spaces == 0 && after < bytes.len() && bytes[after] != b'.' {
            continue;
        }
        let tail = lower[cursor..].trim();
        if tail.is_empty() || tail.len() > 120 {
            continue;
        }
        best = Some((index, cursor));
    }
    let Some((index, cursor)) = best else {
        return (text.trim().to_string(), String::new());
    };
    if !text.is_char_boundary(index) || !text.is_char_boundary(cursor) {
        return (text.trim().to_string(), String::new());
    }
    let main = text[..index]
        .trim_end_matches([' ', '(', '（', '[', '【'])
        .trim();
    let guest = text[cursor..].trim();
    let guest = guest
        .trim_end_matches([')', '）', ']', '】'])
        .trim()
        .to_string();
    (main.to_string(), guest)
}

fn song_identity(title: &str, artist: &str) -> (String, Vec<String>) {
    let (title_main, guests) = split_feature(title);
    let (lead, featured) = if artist.trim().is_empty() {
        (String::new(), String::new())
    } else {
        split_feature(artist)
    };
    let artists = if artist.trim().is_empty() {
        Vec::new()
    } else {
        artist_set(&format!("{lead}/{featured}/{guests}"))
    };
    (normalize(&title_main), artists)
}

/// Strip a trailing translation/alias in the last bracket group while keeping
/// version markers such as `(Live)` / `(Remix)`.
fn without_alias(title: &str) -> &str {
    let trimmed = title.trim();
    let mut end = trimmed.len();
    let suffix = ['）', ')', '】', ']'];
    let prefix = ['（', '(', '【', '['];
    if let Some(last) = trimmed.chars().last() {
        if !suffix.contains(&last) {
            return trimmed;
        }
    } else {
        return trimmed;
    }
    let mut open_byte = None;
    for (index, ch) in trimmed.char_indices().rev() {
        if suffix.contains(&ch) && index + ch.len_utf8() == end {
            end = index;
            continue;
        }
        if prefix.contains(&ch) {
            open_byte = Some(index);
            break;
        }
    }
    let Some(open) = open_byte else {
        return trimmed;
    };
    let inner = trimmed[open + trimmed[open..].chars().next().map_or(1, char::len_utf8)..]
        .trim_end_matches(suffix)
        .trim();
    if inner.is_empty() {
        return trimmed;
    }
    let lower = inner.to_lowercase();
    let version = [
        "live", "remix", "mix", "ver", "version", "edit", "acoustic", "inst", "伴奏", "现场",
        "混音", "版", "demo", "cover", "翻唱", "remaster", "演唱会", "dj",
    ];
    if version.iter().any(|word| lower.contains(word)) {
        return trimmed;
    }
    trimmed[..open].trim_end()
}

fn header<'a>(raw: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("[{key}:");
    raw.lines().find_map(|line| {
        line.trim_start_matches('\u{feff}')
            .strip_prefix(&prefix)?
            .strip_suffix(']')
    })
    .map(str::trim)
}

fn directory_from_ini(bytes: &[u8]) -> Option<PathBuf> {
    let text = if let Some(body) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = body
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16(&units).ok()?
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim().eq_ignore_ascii_case("LyricPath") && !value.trim().is_empty() {
            Some(PathBuf::from(value.trim()))
        } else {
            None
        }
    })
}

fn lyric_directory() -> PathBuf {
    let ini = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|root| root.join("KuGou8").join("KuGou.ini"));
    if let Some(ini) = ini {
        if let Ok(file) = fs::File::open(ini) {
            let mut bytes = Vec::new();
            if file.take(65537).read_to_end(&mut bytes).is_ok() && bytes.len() <= 65536 {
                if let Some(path) = directory_from_ini(&bytes) {
                    return path;
                }
            }
        }
    }
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
    PathBuf::from(format!("{drive}\\KuGou\\Lyric"))
}

fn is_hex(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Split `歌手 - 歌名-<32 hex>-<id>-<flags>` into `(歌手, 歌名)`.
fn split_krc_name(stem: &str) -> Option<(&str, &str)> {
    for (index, _) in stem.match_indices('-') {
        let candidate = &stem[index + 1..];
        if candidate.len() < 32 || !candidate.is_char_boundary(32) {
            continue;
        }
        let segments: Vec<&str> = candidate.split('-').collect();
        if segments.len() < 2 || segments.len() > 3 {
            continue;
        }
        if segments[0].len() != 32 || !is_hex(segments[0]) {
            continue;
        }
        if !segments[1..].iter().all(|segment| is_hex(segment)) {
            continue;
        }
        let prefix = stem[..index].trim_end();
        let (singer, name) = prefix.split_once(" - ")?;
        let singer = singer.trim();
        let name = name.trim();
        if singer.is_empty() || name.is_empty() {
            return None;
        }
        return Some((singer, name));
    }
    None
}

fn decode(bytes: &[u8]) -> Option<String> {
    if bytes.len() > LIMIT + 16 {
        return None;
    }
    let body = bytes.strip_prefix(b"krc1")?;
    let decoded: Vec<u8> = body
        .iter()
        .enumerate()
        .map(|(index, byte)| byte ^ KEY[index % KEY.len()])
        .collect();
    let mut raw = String::new();
    ZlibDecoder::new(decoded.as_slice())
        .take(LIMIT as u64 + 1)
        .read_to_string(&mut raw)
        .ok()?;
    (raw.len() <= LIMIT).then_some(raw)
}

fn parse_word_tag(bytes: &[u8]) -> Option<usize> {
    if bytes.first() != Some(&b'<') {
        return None;
    }
    let mut index = 1;
    for field in 0..3 {
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == start {
            return None;
        }
        let separator = if field < 2 { b',' } else { b'>' };
        if bytes.get(index) != Some(&separator) {
            return None;
        }
        index += 1;
    }
    Some(index)
}

fn parse_krc_lines(raw: &str) -> Vec<KrcLine> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let line = line.trim_end_matches('\r');
        if !line.starts_with('[') {
            continue;
        }
        let bytes = line.as_bytes();
        let mut index = 1;
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == start || bytes.get(index) != Some(&b',') {
            continue;
        }
        let Ok(start_ms) = line[start..index].parse::<u32>() else {
            continue;
        };
        index += 1;
        let second = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == second || bytes.get(index) != Some(&b']') {
            continue;
        }
        let Ok(length_ms) = line[second..index].parse::<u32>() else {
            continue;
        };
        let Some(end_ms) = start_ms.checked_add(length_ms).filter(|end| *end <= 86_400_000) else {
            continue;
        };
        let body = &line[index + 1..];
        let body_bytes = body.as_bytes();
        let mut text = String::new();
        let mut cursor = 0usize;
        let mut last = 0usize;
        while cursor < body_bytes.len() {
            if body_bytes[cursor] == b'<' {
                if let Some(length) = parse_word_tag(&body_bytes[cursor..]) {
                    if body.is_char_boundary(cursor) && body.is_char_boundary(last) {
                        text.push_str(&body[last..cursor]);
                    }
                    cursor += length;
                    last = cursor;
                    continue;
                }
            }
            cursor += 1;
        }
        if last <= body.len() && body.is_char_boundary(last) {
            text.push_str(&body[last..]);
        }
        lines.push(KrcLine {
            time_ms: i64::from(start_ms),
            end_ms: i64::from(end_ms),
            text: text.trim().to_string(),
        });
    }
    if !lines.is_empty() {
        return lines;
    }
    // Fallback for plain LRC content stored in a KRC container.
    for line in raw.lines() {
        let mut rest = line.trim();
        let mut times = Vec::new();
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..end];
            let Some(time) = parse_lrc_time(tag) else {
                if times.is_empty() {
                    break;
                }
                break;
            };
            times.push(time);
            rest = &rest[end + 1..];
        }
        let text = rest.trim();
        for time in times {
            lines.push(KrcLine {
                time_ms: time,
                end_ms: 0,
                text: text.to_string(),
            });
        }
    }
    lines.sort_by_key(|line| line.time_ms);
    lines
}

fn parse_lrc_time(tag: &str) -> Option<i64> {
    let (minutes, rest) = tag.trim().split_once(':')?;
    let minutes: i64 = minutes.trim().parse().ok()?;
    let seconds = if let Some((sec, fraction)) = rest.split_once(['.', ':']) {
        let sec: f64 = sec.trim().parse().ok()?;
        let frac: f64 = format!("0.{fraction}").parse().ok()?;
        sec + frac
    } else {
        rest.trim().parse::<f64>().ok()?
    };
    if !seconds.is_finite() || !(0.0..60.0).contains(&seconds) {
        return None;
    }
    Some((minutes * 60_000) as i64 + (seconds * 1000.0).round() as i64)
}

fn select(
    raw: &str,
    title: &str,
    artist: &str,
    duration_ms: i64,
) -> Option<(Vec<KrcLine>, Option<i64>)> {
    let mut lines = parse_krc_lines(raw);
    if lines.is_empty() {
        return None;
    }
    let played = song_identity(title, artist);
    if header(raw, "ti")
        .filter(|value| !value.is_empty())
        .is_some_and(|value| {
            song_identity(value, artist).0 != played.0
                && song_identity(without_alias(value), artist).0 != played.0
        })
    {
        let credit = normalize(&format!("{title} - {artist}"));
        let opening_matches = lines.first().is_some_and(|line| {
            line.time_ms <= 1000 && normalize(&line.text) == credit
        });
        if !opening_matches {
            return None;
        }
    }
    if let Some(singer) = header(raw, "ar").filter(|value| !value.is_empty()) {
        let expected = song_identity(title, artist).1;
        let singers = song_identity(header(raw, "ti").unwrap_or(title), singer).1;
        if singers.is_empty() || !singers.iter().all(|name| expected.contains(name)) {
            return None;
        }
    }
    let total_ms = header(raw, "total").and_then(|value| value.parse::<i64>().ok());
    if duration_ms > 0 {
        if let Some(total) = total_ms.filter(|value| *value > 0) {
            if (total - duration_ms).abs() > 2_000 {
                return None;
            }
        }
    }
    let offset = header(raw, "offset")
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(0) as i64;
    if offset != 0 {
        for line in &mut lines {
            line.time_ms = (line.time_ms + offset).max(0);
            if line.end_ms > 0 {
                line.end_ms = (line.end_ms + offset).max(line.time_ms);
            }
        }
    }
    lines.sort_by_key(|line| line.time_ms);
    let synced = lines.iter().any(|line| !line.text.is_empty());
    if !synced {
        return None;
    }
    Some((lines, total_ms.filter(|value| *value > 0)))
}

fn read_directory(
    root: &Path,
    title: &str,
    artist: &str,
    duration_ms: i64,
) -> Option<KugouLyrics> {
    let identity = song_identity(title, artist);
    if identity.0.is_empty() || identity.1.is_empty() {
        return None;
    }
    let directory = fs::read_dir(root).ok()?;
    let mut files = Vec::new();
    for entry in directory.filter_map(Result::ok).take(MAX_FILES) {
        let path = entry.path();
        if !path
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("krc"))
        {
            continue;
        }
        let parsed_name = path
            .file_stem()
            .and_then(|value| value.to_str())
            .and_then(split_krc_name)
            .map(|(singer, name)| (singer.to_string(), name.to_string()));
        let Some((singer, name)) = parsed_name else {
            continue;
        };
        if song_identity(&name, &singer) != identity {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() || metadata.len() > (LIMIT as u64 + 16) {
            continue;
        }
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        files.push((modified, path, name, singer));
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut fallback: Option<KugouLyrics> = None;
    for (_, path, name, singer) in files {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Some(raw) = decode(&bytes) else {
            continue;
        };
        let Some((lines, total_ms)) = select(&raw, &name, &singer, duration_ms) else {
            continue;
        };
        let file = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_string();
        let candidate = KugouLyrics {
            lines,
            total_ms,
            file,
        };
        // A file whose header duration matches the player duration is the
        // strongest match; otherwise remember the newest compatible cache.
        if duration_ms <= 0 || total_ms.is_some() {
            return Some(candidate);
        }
        if fallback.is_none() {
            fallback = Some(candidate);
        }
    }
    fallback
}

/// Read KuGou's own cached native-timestamp lyrics for the requested track.
pub fn read(title: &str, artist: &str, duration_ms: i64) -> Option<KugouLyrics> {
    if title.trim().is_empty() || artist.trim().is_empty() {
        return None;
    }
    let root = lyric_directory();
    read_directory(&root, title.trim(), artist.trim(), duration_ms.max(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn fixture(raw: &str) -> Vec<u8> {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(raw.as_bytes()).unwrap();
        let mut bytes = b"krc1".to_vec();
        bytes.extend(
            encoder
                .finish()
                .unwrap()
                .iter()
                .enumerate()
                .map(|(index, byte)| byte ^ KEY[index % 16]),
        );
        bytes
    }

    #[test]
    fn splits_hex_cache_suffix_from_song_name() {
        assert_eq!(
            split_krc_name("HOYO-MiX、YMIR - 耀斑-b08ab67c79d00aa5f5532265e7a589ac-428413542-00000000"),
            Some(("HOYO-MiX、YMIR", "耀斑"))
        );
        assert_eq!(
            split_krc_name("庄心妍 - 以后的以后-09832f40c5944aa9d3d06853213b59be-192001361-000002DA"),
            Some(("庄心妍", "以后的以后"))
        );
        assert_eq!(split_krc_name("No Cache Suffix"), None);
    }

    #[test]
    fn decodes_and_parses_krc_lines() {
        let raw = "[ti:测试歌]\n[ar:歌手]\n[total:120000]\n[offset:25]\n[22991,2000]<0,1000,0>第一句\n[27503,1500]<0,1500,0>第二句";
        assert_eq!(decode(&fixture(raw)).as_deref(), Some(raw));
        let (lines, total) = select(raw, "测试歌", "歌手", 120_000).unwrap();
        assert_eq!(total, Some(120_000));
        assert_eq!(lines[0].time_ms, 23_016);
        assert_eq!(lines[0].end_ms, 25_016);
        assert_eq!(lines[0].text, "第一句");
        assert!(select(raw, "测试歌 (Live)", "歌手", 120_000).is_none());
        assert!(select(raw, "测试歌", "其他歌手", 120_000).is_none());
        assert!(select(raw, "测试歌", "歌手", 150_000).is_none());
        assert!(select(&raw.replace("[total:120000]", "[total:0]"), "测试歌", "歌手", 120_000).is_some());
        for bytes in [b"".as_slice(), b"krc1", b"krc1broken", b"lrc1invalid"] {
            assert!(decode(bytes).is_none());
        }
    }

    #[test]
    fn matches_filename_artist_sets_and_durations() {
        let dir = std::env::temp_dir().join(format!("aura-krc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let good = dir.join("HOYO-MiX、YMIR - 耀斑-0123456789abcdef0123456789abcdef-1-00000000.krc");
        fs::write(
            &good,
            fixture("[ti:耀斑]\n[ar:HOYO-MiX/YMIR]\n[total:213000]\n[1000,2000]<0,2000,0>第一句"),
        )
        .unwrap();
        let wrong = dir.join("HOYO-MiX、YMIR - 耀斑 (Live)-1123456789abcdef0123456789abcdef-2-00000000.krc");
        fs::write(
            &wrong,
            fixture("[ti:耀斑 (Live)]\n[ar:HOYO-MiX/YMIR]\n[total:213000]\n[1000,2000]<0,2000,0>别的"),
        )
        .unwrap();
        let result = read_directory(&dir, "耀斑", "HOYO-MiX、YMIR", 213_000).unwrap();
        assert_eq!(result.lines[0].text, "第一句");
        assert!(read_directory(&dir, "耀斑", "HOYO-MiX、YMIR", 260_000).is_none());
        assert!(read_directory(&dir, "别的歌", "HOYO-MiX、YMIR", 0).is_none());
        fs::remove_file(&good).unwrap();
        fs::remove_file(&wrong).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn alias_header_and_opening_credit_rule() {
        let dir = std::env::temp_dir().join(format!("aura-krc-alias-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("歌手 - 测试歌 (副标题)-0123456789abcdef0123456789abcdef-1-00000000.krc");
        let raw = "[ti:测试歌 (女生版)]\n[ar:歌手]\n[total:232000]\n[0,70]<0,35,0>测试歌 (副标题)<35,35,0> - 歌手\n[4000,2000]<0,2000,0>第一句";
        fs::write(&path, fixture(raw)).unwrap();
        assert!(read_directory(&dir, "测试歌 (副标题)", "歌手", 232_000).is_some());
        assert!(read_directory(&dir, "测试歌 (Live)", "歌手", 232_000).is_none());
        assert!(read_directory(&dir, "测试歌 (副标题)", "其他歌手", 232_000).is_none());
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn configured_unicode_directory_is_parsed() {
        let ini = "[Download]\r\nLyricPath=D:\\音乐\\歌词\\\r\n";
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(ini.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(directory_from_ini(&bytes), Some(PathBuf::from("D:\\音乐\\歌词\\")));
        assert_eq!(directory_from_ini(ini.as_bytes()), Some(PathBuf::from("D:\\音乐\\歌词\\")));
    }

    #[test]
    #[ignore = "reads the local KuGou lyric cache"]
    fn live_reads_installed_kugou_cache() {
        let lyrics = read("耀斑", "HOYO-MiX、YMIR", 0).expect("local KRC should match");
        assert!(lyrics.lines.len() > 10);
        println!("{} lines, first={:?}", lyrics.lines.len(), lyrics.lines[0]);
    }
}
