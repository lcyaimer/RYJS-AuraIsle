import { computed, reactive, ref } from "vue";
import {
  fetchJson,
  fetchText,
  getMediaState,
  isTauri,
  listenAppEvent,
  mediaAction,
  mediaSeek,
  qqFetchJson,
  readKugouLyrics,
} from "../lib/tauri";
import { settings } from "./useSettings";

const LYRICS_CACHE_KEY = "aura.lyrics.cache.v11";
const LYRICS_CACHE_LIMIT = 80;
const TRACK_SETTLE_MS = 350;
const LYRICS_RETRY_MS = 30_000;
const POSITION_RESYNC_MS = 800;

// Video players do not publish album art through SMTC the way music apps do.
// For those sessions, the Bilibili search page is a public, account-free way to
// find the video page and its cover; only a title that actually matches is
// accepted, so an unrelated search result can never become the island cover.
const VIDEO_COVER_CACHE_KEY = "aura.video.cover.cache.v1";
const VIDEO_COVER_CACHE_LIMIT = 80;
const VIDEO_COVER_TTL_MS = 30 * 24 * 60 * 60 * 1000;
const VIDEO_COVER_DELAY_MS = 1200;
const VIDEO_COVER_TIMEOUT_MS = 10_000;
const BILIBILI_SEARCH_URL = "https://search.bilibili.com/all?keyword=";
const MUSIC_APP_HINTS =
  /cloudmusic|netease|qqmusic|kugou|kuwo|kwmusic|soda|qishui|spotify|musicbee|groove|zunemusic|migu|网易云|QQ\s*音乐|酷狗|酷我|汽水|咪咕|音乐/i;
const VIDEO_APP_HINTS =
  /bilibili|哔哩哔哩|youku|优酷|iqiyi|爱奇艺|tencent\s*video|腾讯视频|mgtv|芒果|potplayer|vlc|mpc-hc|mpc|mpv|wmplayer|microsoft movies|movies\s*&\s*tv|视频/i;
const BROWSER_APP_HINTS = /msedge|microsoftedge|chrome|firefox|^edge$/i;
// Douyin is deliberately not treated as a searchable media source: its
// desktop client does not publish a reliable SMTC thumbnail, so guessing a
// cover from its title would send unrelated titles to Bilibili search.
const DOUYIN_APP_HINTS = /douyin|抖音/i;

const NETEASE_HEADERS = {
  Accept: "application/json",
  "User-Agent":
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36",
};

// Credit lines are not lyrics. Some publishers mix Chinese labels with an
// English job title ("策划 Marketing Promotion: ..."), so allow spaces and
// Latin words between the label and the colon, but keep the window short
// enough that a real lyric sentence containing a colon is not swallowed.
const METADATA_LINE =
  /^(营销策划|改编词|原创词|原创曲|原曲|艺人经纪|制作统筹|制作总监|制作助理|制作协力|音乐制作|作词|作曲|编曲|制作人|制作|监制|混音师|混音室|混音|母带工程师|母带师|母带|录音师|录音棚|录音室|录音|和声|合声|和音|伴唱|配唱|配音|吉他|贝斯|鼓|键盘|弦乐|演奏|出品方|出品人|出品|发行方|发行|主唱|演唱者|演唱|原唱|词作者|曲作者|词曲|词|曲|统筹|项目统筹|企划|宣发|宣传统筹|艺人统筹|人声|音乐总监|版权|翻唱|改编曲|封面设计|视觉|插画|美术|OP|SP|ISRC)(?:[\sA-Za-z0-9一-鿿&/·.,，、'’()（）-]{0,40})?[:：]/i;
// English releases often use "Composed by: ..." / "Produced by: ..." blocks
// instead of the Chinese credit labels.
const ENGLISH_METADATA_LINE =
  /^(composed|written|produced|producer|composer|lyricist|lyrics|music|arranged|arranger|mixed|mixing|mastered|mastering|recorded|recording|vocals?|background vocals|guitar|bass|drums?|keyboard|strings?|engineer|label|publisher|performed|performer|artist)\b[^:：]{0,40}[:：]/i;
const TIME_TAG = /\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]/g;
const OFFSET_TAG = /\[offset:([+-]?\d+)\]/i;

export const mediaState = reactive({
  ready: false,
  available: false,
  appId: "",
  appName: "",
  source: "other",
  title: "",
  artist: "",
  album: "",
  trackKey: "",
  playing: false,
  positionMs: 0,
  durationMs: 0,
  canToggle: true,
  canNext: true,
  canPrevious: true,
  artwork: "",
  positionEstimated: false,
  updatedAt: 0,
});

export const lyricsState = reactive({
  key: "",
  lines: [],
  loading: false,
  error: "",
  songId: null,
  cached: false,
  durationMs: 0,
  coverUrl: "",
});

export const mediaError = ref("");
// Cover fetched from the video page when the player itself exposes no
// thumbnail. Kept apart from `mediaState.artwork` so a native snapshot can
// never overwrite it with an empty string.
export const videoCoverUrl = ref("");
const clockTick = ref(0);
const lyricIndex = ref(-1);

let initialized = false;
let unlisten = null;
let tickTimer = null;
let basePosition = 0;
let baseAt = 0;
let basePlaying = false;
// QQ Music can take a couple of seconds to execute a seek through its native
// command. During that window the watcher may still publish the old position;
// keep the optimistic target instead of flickering the lyric back.
let lyricToken = 0;
let pendingSeek = null;
let seekSerial = 0;
let lyricTimer = null;
let pendingTrackKey = "";
let lastAttemptAt = 0;

function clamp(value, min, max) {
  return Math.max(min, Math.min(max, value));
}

export const effectiveDurationMs = computed(() => {
  const value =
    Number(mediaState.durationMs) || Number(lyricsState.durationMs) || 0;
  return Math.max(0, value);
});

export const mediaCoverUrl = computed(() =>
  String(mediaState.artwork || videoCoverUrl.value || lyricsState.coverUrl || ""),
);

// True only for music-player style sources (desktop clients such as QQ
// Music, KuGou, NetEase, ...). Video/browser sessions keep their normal
// cover treatment in the compact island.
export const isMusicPlayer = computed(
  () => mediaState.available && isKnownMusicSource(),
);

export const canSeek = computed(
  () => mediaState.available && !mediaState.positionEstimated,
);

export const currentPositionMs = computed(() => {
  void clockTick.value;
  if (!mediaState.available) return 0;
  const elapsed = basePlaying ? Math.max(0, performance.now() - baseAt) : 0;
  const value = basePosition + elapsed;
  if (effectiveDurationMs.value > 0) {
    return clamp(value, 0, effectiveDurationMs.value);
  }
  return Math.max(0, value);
});

export const mediaProgress = computed(() => {
  if (!effectiveDurationMs.value) return 0;
  return clamp(currentPositionMs.value / effectiveDurationMs.value, 0, 1);
});

function lyricIndexFor(position) {
  const lines = lyricsState.lines;
  let low = 0;
  let high = lines.length - 1;
  let result = -1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    if (lines[middle].time <= position) {
      result = middle;
      low = middle + 1;
    } else {
      high = middle - 1;
    }
  }
  return result;
}

function lyricOffsetMs() {
  return Math.max(
    -1500,
    Math.min(1500, Number(settings.lyricOffsetMs) || 0),
  );
}

// The player is the clock. 岛仔 resolves each frame from the real playback
// position instead of animating lyrics on a separate timer; doing the same
// means pause freezes the line and any seek (including a short rewind) lands
// on exactly the timestamp the player reports. No forward/backward hysteresis:
// it makes small seeks drift onto the wrong line.
function updateLyricIndex() {
  const lines = lyricsState.lines;
  if (!lines.length) {
    lyricIndex.value = -1;
    return;
  }
  const position = currentPositionMs.value - lyricOffsetMs();
  lyricIndex.value = lyricIndexFor(position);
}

export const currentLyricIndex = computed(() => lyricIndex.value);

export const currentLyricText = computed(() => {
  const index = lyricIndex.value;
  if (index >= 0 && lyricsState.lines[index]) return lyricsState.lines[index].text;
  return "";
});

export const nextLyricText = computed(() => {
  const index = lyricIndex.value;
  if (index < 0) return lyricsState.lines[0]?.text || "";
  return lyricsState.lines[index + 1]?.text || "";
});

export const previousLyricText = computed(() => {
  const index = lyricIndex.value;
  if (index <= 0) return "";
  return lyricsState.lines[index - 1]?.text || "";
});

export const currentLyricLine = computed(() => {
  const index = lyricIndex.value;
  return index >= 0 ? lyricsState.lines[index] || null : null;
});

// Time already spent inside the current line, used by the marquee. A paused
// player stops advancing it, and a seek makes it jump — exactly like the line
// index itself.
export const currentLyricElapsedMs = computed(() => {
  const line = currentLyricLine.value;
  if (!line) return 0;
  return Math.max(
    0,
    currentPositionMs.value - lyricOffsetMs() - Number(line.time || 0),
  );
});

// The visible line stays until the next timestamp. For very long instrumental
// gaps the marquee is capped so it does not crawl for a minute.
export const currentLyricDurationMs = computed(() => {
  const lines = lyricsState.lines;
  const index = lyricIndex.value;
  if (index < 0 || !lines[index]) return 0;
  const start = Number(lines[index].time || 0);
  let end = 0;
  for (let cursor = index + 1; cursor < lines.length; cursor += 1) {
    const time = Number(lines[cursor].time || 0);
    if (time > start) {
      end = time;
      break;
    }
  }
  if (!end) {
    const duration = effectiveDurationMs.value;
    end = duration > start ? duration : start + 8000;
  }
  return Math.max(900, Math.min(15000, end - start));
});

export const playbackTimeLabel = computed(() =>
  formatMilliseconds(currentPositionMs.value),
);
export const playbackDurationLabel = computed(() =>
  effectiveDurationMs.value > 0
    ? formatMilliseconds(effectiveDurationMs.value)
    : "--:--",
);

function formatMilliseconds(value) {
  const seconds = Math.max(0, Math.floor((Number(value) || 0) / 1000));
  const minutes = Math.floor(seconds / 60);
  const remainder = seconds % 60;
  return `${minutes}:${String(remainder).padStart(2, "0")}`;
}

function normalizeKey(value) {
  return String(value || "")
    .toLowerCase()
    .replace(/[\s\-_/\\]+/g, "")
    .replace(/[()（）\[\]【】]/g, "");
}

function normalizeForMatch(value) {
  return String(value || "")
    .toLowerCase()
    .replace(/[（(].*?[）)]/g, " ")
    .replace(/[\s\-_/\\·.,，。:：'"!?！？&+]+/g, "");
}

/// Chinese lyric/title variants often use 的/得/地 interchangeably across
/// releases. Normalizing them only for comparison lets "他们说刮风得时候"
/// match the same song's "他们说刮风的时候" without touching the displayed text.
function normalizeForCompare(value) {
  return normalizeForMatch(value).replace(/[得地的]/g, "的");
}

/* Video cover fallback ---------------------------------------------------- */

function readVideoCoverCache() {
  try {
    const parsed = JSON.parse(
      localStorage.getItem(VIDEO_COVER_CACHE_KEY) || "{}",
    );
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

let videoCoverCache = readVideoCoverCache();
const videoCoverMisses = new Set();
let videoCoverTimer = null;
let videoCoverToken = 0;

function persistVideoCoverCache() {
  try {
    const entries = Object.entries(videoCoverCache).sort(
      (a, b) => (Number(b[1]?.fetchedAt) || 0) - (Number(a[1]?.fetchedAt) || 0),
    );
    videoCoverCache = Object.fromEntries(
      entries.slice(0, VIDEO_COVER_CACHE_LIMIT),
    );
    localStorage.setItem(VIDEO_COVER_CACHE_KEY, JSON.stringify(videoCoverCache));
  } catch {
    // The cover is optional; a full quota must not break media playback.
  }
}

function cachedVideoCover(key) {
  const entry = videoCoverCache[key];
  if (!entry || typeof entry.url !== "string" || !entry.url) return "";
  const age = Date.now() - (Number(entry.fetchedAt) || 0);
  return age >= 0 && age <= VIDEO_COVER_TTL_MS ? entry.url : "";
}

// Browser tab titles and some players append the site name to the video
// title; the search result stores only the title itself.
function cleanVideoTitle(value) {
  return String(value || "")
    .replace(
      /[\s_\-|｜·]*(?:哔哩哔哩|bilibili)(?:[\s_\-|｜·]*bilibili)?\s*$/i,
      "",
    )
    .trim();
}

function normalizeVideoTitle(value) {
  return cleanVideoTitle(value)
    .toLowerCase()
    .replace(/[“”"'‘’《》〈〉【】\[\]()（）{}<>!！?？,，.。:：;；、·|/\\\-—_~～\s]+/g, "");
}

function videoTitleScore(wanted, candidate) {
  const target = normalizeVideoTitle(wanted);
  const found = normalizeVideoTitle(candidate);
  if (!target || !found) return 0;
  if (target === found) return 100;
  const shorter = Math.min(target.length, found.length);
  const longer = Math.max(target.length, found.length);
  if (
    shorter >= 6 &&
    shorter / longer >= 0.72 &&
    (target.includes(found) || found.includes(target))
  ) {
    return 84;
  }
  return 0;
}

function extractBilibiliCover(html, title) {
  const cards = String(html || "").matchAll(
    /<a\b[^>]*href="(?:https?:)?\/\/www\.bilibili\.com\/video\/(BV[0-9A-Za-z]+)[^"]*"[^>]*>([\s\S]*?)<\/a>/gi,
  );
  let best = "";
  let bestScore = 0;
  for (const card of cards) {
    const imgTag = card[2].match(/<img\b[^>]*>/i)?.[0] || "";
    if (!imgTag) continue;
    const rawSrc = imgTag.match(/\bsrc="([^"]+)"/i)?.[1] || "";
    const alt = decodeHtmlEntities(
      imgTag.match(/\balt="([^"]*)"/i)?.[1] || "",
    );
    if (!rawSrc || !alt) continue;
    if (!/(?:hdslb|biliimg)\.com\//i.test(rawSrc)) continue;
    const score = videoTitleScore(title, alt);
    if (score <= bestScore) continue;
    bestScore = score;
    best = rawSrc.startsWith("//") ? `https:${rawSrc}` : rawSrc;
  }
  return bestScore >= 84 ? best : "";
}

function mediaAppLabel() {
  return `${mediaState.appId} ${mediaState.appName}`.trim();
}

function isDouyinSource() {
  return DOUYIN_APP_HINTS.test(mediaAppLabel());
}

function isKnownMusicSource() {
  return MUSIC_APP_HINTS.test(mediaAppLabel());
}

// Music and video get different network lookups. Video sources never trigger
// lyric searches; browsers count as video only when the session carries no
// artist (music sites normally provide one); unknown title-only apps are left
// alone instead of being guessed at.
function isVideoSource() {
  const app = mediaAppLabel();
  if (!app || isKnownMusicSource() || isDouyinSource()) return false;
  if (VIDEO_APP_HINTS.test(app)) return true;
  if (BROWSER_APP_HINTS.test(app)) return !mediaState.artist;
  return false;
}

function shouldSearchLyrics() {
  if (!mediaState.available || !mediaState.title) return false;
  if (isDouyinSource()) return false;
  if (isKnownMusicSource()) return true;
  if (isVideoSource()) return false;
  return Boolean(mediaState.artist || mediaState.album);
}

// Browsers do not expose the page URL through SMTC. A title / album marker is
// the only reliable way to recognise a Bilibili tab, so other sites' videos
// keep their system thumbnail (or the disc placeholder) instead of having
// their titles sent to Bilibili search.
function isBilibiliSource() {
  if (/bilibili|哔哩哔哩/i.test(mediaAppLabel())) return true;
  return /bilibili|哔哩哔哩/i.test(`${mediaState.title} ${mediaState.album}`);
}

function shouldLookupVideoCover() {
  if (!mediaState.available || !mediaState.title) return false;
  if (mediaState.artwork) return false;
  if (!isVideoSource()) return false;
  return isBilibiliSource();
}

function clearVideoCover() {
  videoCoverToken += 1;
  videoCoverUrl.value = "";
  if (videoCoverTimer) clearTimeout(videoCoverTimer);
  videoCoverTimer = null;
}

async function lookupVideoCover(key, title, trackKey) {
  const token = ++videoCoverToken;
  videoCoverMisses.add(key);
  try {
    const html = await fetchText(
      `${BILIBILI_SEARCH_URL}${encodeURIComponent(title)}`,
      {
        timeout: VIDEO_COVER_TIMEOUT_MS,
        headers: {
          "User-Agent": NETEASE_HEADERS["User-Agent"],
          Referer: "https://www.bilibili.com/",
          "Accept-Language": "zh-CN,zh;q=0.9",
        },
      },
    );
    if (token !== videoCoverToken || mediaState.trackKey !== trackKey) return;
    if (mediaState.artwork) return;
    const cover = extractBilibiliCover(html, title);
    if (!cover) return;
    videoCoverUrl.value = cover;
    videoCoverCache[key] = { url: cover, fetchedAt: Date.now() };
    persistVideoCoverCache();
  } catch {
    // Best effort: offline, anti-bot or a video without a public page just
    // leaves the normal disc placeholder in place.
  }
}

function scheduleVideoCover(trackKey, title) {
  clearVideoCover();
  const key = normalizeVideoTitle(title);
  if (!key || key.length < 2 || !shouldLookupVideoCover()) return;
  const cached = cachedVideoCover(key);
  if (cached) {
    videoCoverUrl.value = cached;
    return;
  }
  if (videoCoverMisses.has(key)) return;
  videoCoverTimer = setTimeout(() => {
    videoCoverTimer = null;
    if (mediaState.trackKey !== trackKey) return;
    if (mediaState.artwork || !shouldLookupVideoCover()) return;
    lookupVideoCover(key, cleanVideoTitle(title), trackKey);
  }, VIDEO_COVER_DELAY_MS);
}

function titleVariants(title) {
  const raw = String(title || "");
  const withoutBrackets = raw.replace(
    /[（(].*?[）)]|\[.*?\]|【.*?】/g,
    " ",
  );
  const withoutFeat = raw.replace(
    /\s*(?:feat\.?|ft\.?|featuring)\s+.*$/i,
    " ",
  );
  return [
    ...new Set(
      [normalizeForCompare(raw), normalizeForCompare(withoutBrackets), normalizeForCompare(withoutFeat)].filter(
        Boolean,
      ),
    ),
  ];
}

function artistVariants(artist) {
  const raw = String(artist || "");
  const pieces = raw.split(
    /\s*(?:\/|、|,|，|;|；|&|\+|\bfeat\.?\b|\bft\.?\b|\bfeaturing\b)\s*/i,
  );
  return [
    ...new Set(
      [normalizeForMatch(raw), ...pieces.map((piece) => normalizeForMatch(piece))].filter(
        Boolean,
      ),
    ),
  ];
}

function readLyricsCache() {
  try {
    const parsed = JSON.parse(localStorage.getItem(LYRICS_CACHE_KEY) || "{}");
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

let lyricsCache = readLyricsCache();

function persistLyricsCache() {
  try {
    const entries = Object.entries(lyricsCache).sort(
      (a, b) => (b[1]?.fetchedAt || 0) - (a[1]?.fetchedAt || 0),
    );
    lyricsCache = Object.fromEntries(entries.slice(0, LYRICS_CACHE_LIMIT));
    localStorage.setItem(LYRICS_CACHE_KEY, JSON.stringify(lyricsCache));
  } catch {
    // Caching is a convenience; lyrics still work without storage.
  }
}

function parseLrc(raw, title = "", artist = "", timeScale = 1) {
  const lines = [];
  if (!raw) return lines;
  const offsetMatch = String(raw).match(OFFSET_TAG);
  const offset = offsetMatch ? Number(offsetMatch[1]) || 0 : 0;
  const titleKeys = titleVariants(title);
  const artistKeys = artistVariants(artist);

  for (const rawLine of String(raw).split(/\r?\n/)) {
    const tags = Array.from(rawLine.matchAll(TIME_TAG));
    if (!tags.length) continue;
    const text = rawLine.replace(TIME_TAG, "").trim();
    if (
      !text ||
      METADATA_LINE.test(text) ||
      ENGLISH_METADATA_LINE.test(text) ||
      /^https?:\/\//i.test(text)
    ) {
      continue;
    }
    const textKey = normalizeForCompare(text);
    const firstTag = tags[0];
    // LRC offset: a positive value means the lyric is shown earlier, so it
    // is subtracted from the timestamps (same convention as 岛仔).
    const firstTime =
      ((Number(firstTag[1]) || 0) * 60_000 +
        (Number(firstTag[2]) || 0) * 1_000 +
        (firstTag[3] ? Number((firstTag[3] + "00").slice(0, 3)) : 0) -
        offset) *
      timeScale;
    // A bare title at the very start is normally an LRC header; later
    // repetitions are the song's actual chorus and must be kept.
    const headerLine =
      (firstTime <= 2_000 &&
        titleKeys.some((value) => textKey === value)) ||
      artistKeys.some((artistKey) =>
        titleKeys.some(
          (titleKey) =>
            textKey === artistKey + titleKey ||
            textKey === titleKey + artistKey ||
            (textKey.includes(titleKey) &&
              textKey.includes(artistKey) &&
              textKey.length <= titleKey.length + artistKey.length + 18),
        ),
      );
    if (headerLine) continue;

    for (const tag of tags) {
      const minutes = Number(tag[1]) || 0;
      const seconds = Number(tag[2]) || 0;
      const fraction = tag[3] ? Number((tag[3] + "00").slice(0, 3)) : 0;
      const sourceTime = minutes * 60_000 + seconds * 1_000 + fraction - offset;
      lines.push({
        time: Math.max(0, sourceTime * timeScale),
        text,
      });
    }
  }

  lines.sort((a, b) => a.time - b.time);
  const deduped = [];
  for (const line of lines) {
    const previous = deduped[deduped.length - 1];
    if (previous && previous.time === line.time && previous.text === line.text) continue;
    deduped.push(line);
  }
  return deduped;
}

function isLyricHeaderLine(text, time, titleKeys, artistKeys) {
  const textKey = normalizeForCompare(text);
  const titled = titleKeys.some((value) => textKey === value);
  if (time <= 2_000 && titled) return true;
  if (
    time <= 2_000 &&
    titleKeys.some((titleKey) => textKey.includes(titleKey)) &&
    artistKeys.some((artistKey) => textKey.includes(artistKey))
  ) {
    return true;
  }
  return artistKeys.some((artistKey) =>
    titleKeys.some(
      (titleKey) =>
        textKey === artistKey + titleKey ||
        textKey === titleKey + artistKey ||
        (textKey.includes(titleKey) &&
          textKey.includes(artistKey) &&
          textKey.length <= titleKey.length + artistKey.length + 18),
    ),
  );
}

// KuGou KRC lines already carry native timestamps (applied in Rust). Filter
// credit/metadata rows exactly like LRC and insert a blank marker after long
// instrumental gaps (>= 3 s) so the island does not hold the previous line.
function prepareKugouLines(rawLines, title = "", artist = "", totalMs = 0) {
  if (!Array.isArray(rawLines) || !rawLines.length) return [];
  const titleKeys = titleVariants(title);
  const artistKeys = artistVariants(artist);
  const kept = [];
  for (const raw of rawLines) {
    const time = Math.max(0, Number(raw?.timeMs ?? raw?.time_ms ?? raw?.time) || 0);
    const end = Math.max(time, Number(raw?.endMs ?? raw?.end_ms) || 0);
    const text = String(raw?.text || "").trim();
    if (!text) continue;
    if (
      METADATA_LINE.test(text) ||
      ENGLISH_METADATA_LINE.test(text) ||
      /^https?:\/\//i.test(text) ||
      isLyricHeaderLine(text, time, titleKeys, artistKeys)
    ) {
      continue;
    }
    const previous = kept[kept.length - 1];
    if (previous && previous.time === time && previous.text === text) continue;
    kept.push({ time, end, text });
  }
  kept.sort((a, b) => a.time - b.time);
  const lines = [];
  for (let index = 0; index < kept.length; index += 1) {
    const line = kept[index];
    lines.push({ time: line.time, text: line.text });
    const nextStart =
      index + 1 < kept.length
        ? kept[index + 1].time
        : totalMs > 0
          ? totalMs
          : 0;
    if (line.end > line.time && nextStart - line.end >= 3_000) {
      lines.push({ time: line.end, text: "" });
    }
  }
  return lines;
}

function songArtists(song) {
  const artists = Array.isArray(song?.artists)
    ? song.artists
    : Array.isArray(song?.ar)
      ? song.ar
      : [];
  return artists
    .map((entry) => normalizeForMatch(entry?.name))
    .filter(Boolean);
}

function songAlbum(song) {
  return song?.album || song?.al || {};
}

function songDuration(song) {
  return Number(song?.duration ?? song?.dt) || 0;
}

function songCover(song) {
  const album = songAlbum(song);
  const raw =
    album?.picUrl ||
    album?.cover ||
    album?.picUrlStr ||
    song?.picUrl ||
    "";
  return String(raw).replace(/^http:\/\//i, "https://");
}

function scoreSong(song, title, artist, durationMs) {
  const wantedTitles = titleVariants(title);
  const songTitle = normalizeForCompare(song?.name);
  if (!wantedTitles.length || !songTitle) return -1;

  let score = 0;
  if (wantedTitles.some((value) => value === songTitle)) {
    score += 50;
  } else if (
    wantedTitles.some(
      (value) => songTitle.includes(value) || value.includes(songTitle),
    )
  ) {
    score += 24;
  } else {
    return -1;
  }

  const wantedArtists = artistVariants(artist);
  const foundArtists = songArtists(song);
  if (wantedArtists.length) {
    if (foundArtists.some((name) => wantedArtists.includes(name))) {
      score += 34;
    } else if (
      foundArtists.some((name) =>
        wantedArtists.some(
          (wanted) => name.includes(wanted) || wanted.includes(name),
        ),
      )
    ) {
      score += 20;
    } else if (foundArtists.length) {
      score -= 10;
    }
  }

  const duration = songDuration(song);
  if (durationMs > 0 && duration > 0) {
    const delta = Math.abs(duration - durationMs);
    if (delta <= 2_500) score += 18;
    else if (delta <= 7_000) score += 8;
    else if (delta > 25_000) score -= 10;
  }

  const lowerName = String(song?.name || "").toLowerCase();
  const wantedLower = String(title || "").toLowerCase();
  const versionWords = /cover|翻唱|live|现场|伴奏|remix|dj|纯音乐|instrumental/;
  if (versionWords.test(lowerName) && !versionWords.test(wantedLower)) {
    score -= 22;
  }
  return score;
}

async function requestSongs(query, limit = 12) {
  const endpoints = [
    `https://music.163.com/api/cloudsearch/pc?s=${encodeURIComponent(query)}&type=1&limit=${limit}&offset=0`,
    `https://music.163.com/api/search/get?s=${encodeURIComponent(query)}&type=1&limit=${limit}&offset=0`,
  ];
  let lastError = null;
  for (const url of endpoints) {
    try {
      const payload = await fetchJson(url, {
        headers: NETEASE_HEADERS,
        timeout: 12_000,
        cache: "no-store",
      });
      const songs = payload?.result?.songs;
      if (Array.isArray(songs) && songs.length) return songs;
    } catch (error) {
      lastError = error;
    }
  }
  if (lastError) throw lastError;
  return [];
}

async function searchSongs(title, artist, durationMs) {
  const queries = [];
  if (title && artist) queries.push(`${title} ${artist}`);
  if (title) queries.push(title);

  const seen = new Set();
  const scored = [];
  let lastError = null;

  for (const query of queries) {
    let songs;
    try {
      songs = await requestSongs(query);
    } catch (error) {
      lastError = error;
      continue;
    }
    for (const song of songs) {
      const id = String(song?.id || "");
      if (!id || seen.has(id)) continue;
      seen.add(id);
      const score = scoreSong(song, title, artist, durationMs);
      if (score >= 0) scored.push({ song, score });
    }
    // The combined query produced a confident match; a second title-only
    // request is unlikely to improve it and costs another public API call.
    if (scored.some((candidate) => candidate.score >= 60)) break;
  }

  scored.sort((a, b) => b.score - a.score);
  if (!scored.length && lastError) throw lastError;
  return scored;
}

async function fetchLyric(songId) {
  const url = `https://music.163.com/api/song/lyric?os=pc&id=${encodeURIComponent(songId)}&lv=-1&kv=-1&tv=-1`;
  const payload = await fetchJson(url, {
    headers: NETEASE_HEADERS,
    timeout: 12_000,
    cache: "no-store",
  });
  return payload?.lrc?.lyric || "";
}

function qqSongId(song) {
  return String(song?.mid || song?.songmid || "");
}

function qqSongTitle(song) {
  return String(song?.name || song?.songname || song?.title || "");
}

function qqSongArtists(song) {
  return (Array.isArray(song?.singer) ? song.singer : [])
    .map((entry) => String(entry?.name || ""))
    .filter(Boolean);
}

function qqSongDuration(song) {
  return Math.max(0, Number(song?.interval) || 0) * 1000;
}

function qqCover(song) {
  const mid = String(song?.album?.mid || song?.albummid || "");
  return mid ? `https://y.qq.com/music/photo_new/T002R300x300M000${mid}.jpg` : "";
}

function qqSongAsSong(song) {
  const album = song?.album || {};
  return {
    id: qqSongId(song),
    name: qqSongTitle(song),
    artists: qqSongArtists(song).map((name) => ({ name })),
    album: {
      name: String(album.name || album.albumname || song?.albumname || ""),
      picUrl: qqCover(song),
    },
    duration: qqSongDuration(song),
  };
}

function scoreQqSong(song, title, artist, durationMs) {
  let score = scoreSong(qqSongAsSong(song), title, artist, durationMs);
  if (score < 0) return -1;
  // Covers often credit a different artist. The lyric-content check is the
  // safety net, so an artist mismatch must not hide an exact title match.
  const wanted = artistVariants(artist);
  const found = qqSongArtists(song).map((name) => normalizeForMatch(name));
  const artistMatch =
    !wanted.length ||
    found.some((name) =>
      wanted.some((value) => name.includes(value) || value.includes(name)),
    );
  if (!artistMatch) score += 12;
  return score;
}

async function requestQqSongs(query, limit = 20) {
  const url = `https://c.y.qq.com/soso/fcgi-bin/client_search_cp?w=${encodeURIComponent(query)}&format=json&n=${limit}&p=1&new_json=1&cr=1&platform=yqq&needNewCode=0`;
  const payload = await qqFetchJson(url);
  const list = payload?.data?.song?.list;
  return Array.isArray(list) ? list : [];
}

function decodeHtmlEntities(value) {
  return String(value || "")
    .replace(/&#(\d+);/g, (_, code) => String.fromCharCode(Number(code)))
    .replace(/&#x([0-9a-f]+);/gi, (_, code) =>
      String.fromCharCode(Number.parseInt(code, 16)),
    )
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&amp;/g, "&");
}

function decodeBase64Utf8(value) {
  try {
    const binary = atob(String(value || ""));
    const bytes = Uint8Array.from(binary, (character) =>
      character.charCodeAt(0),
    );
    return new TextDecoder("utf-8").decode(bytes);
  } catch {
    return "";
  }
}

async function fetchQqLyric(mid) {
  // QQ's public `musicu.fcg` client endpoint returns the LRC base64-encoded
  // and does not require the Referer that the web lyric endpoint insists on.
  const payload = await qqFetchJson("https://u.y.qq.com/cgi-bin/musicu.fcg", {
    method: "POST",
    body: JSON.stringify({
      comm: { ct: 24, cv: 0 },
      req_1: {
        module: "music.musichallSong.PlayLyricInfo",
        method: "GetPlayLyricInfo",
        param: { songMID: mid, songID: 0 },
      },
    }),
  });
  const data = payload?.req_1?.data;
  const raw = String(data?.lyric || "");
  if (!raw) return "";
  const decoded = decodeBase64Utf8(raw);
  return decoded || decodeHtmlEntities(raw);
}

function lyricMentionsTitle(raw, title) {
  const keys = titleVariants(title).filter((key) => key.length >= 2);
  if (!keys.length) return false;
  const text = normalizeForCompare(raw);
  return keys.some((key) => text.includes(key));
}

function lyricTimeScale(playerDuration, sourceDuration) {
  if (playerDuration > 0 && sourceDuration > 0) {
    const delta = Math.abs(playerDuration - sourceDuration);
    if (delta > 3_000) {
      return clamp(playerDuration / sourceDuration, 0.8, 1.25);
    }
  }
  return 1;
}

function lyricSourceKind() {
  const label = mediaAppLabel();
  if (mediaState.source === "qq" || /qqmusic/i.test(label)) return "qq";
  if (mediaState.source === "kugou" || /kugou/i.test(label)) return "kugou";
  if (
    mediaState.source === "netease" ||
    /cloudmusic|netease|网易云/i.test(label)
  ) {
    return "netease";
  }
  return "other";
}

function qqArtistMatches(song, artist) {
  const wanted = artistVariants(artist);
  if (!wanted.length) return false;
  const found = qqSongArtists(song).map((name) => normalizeForMatch(name));
  return found.some((name) =>
    wanted.some((value) => name.includes(value) || value.includes(name)),
  );
}

async function findQqLyrics(title, artist, durationMs, token) {
  if (!title) return null;
  const queries = [];
  if (title && artist) queries.push(title + " " + artist);
  queries.push(title);

  const seen = new Set();
  const candidates = [];
  for (const query of queries) {
    let songs;
    try {
      songs = await requestQqSongs(query, 20);
    } catch {
      continue;
    }
    for (const song of songs) {
      const id = qqSongId(song);
      if (!id || seen.has(id)) continue;
      seen.add(id);
      const duration = qqSongDuration(song);
      // Different edits of the same release can differ by a few seconds, but
      // a same-titled song 30+ seconds off is almost always a different work.
      if (
        durationMs > 0 &&
        duration > 0 &&
        Math.abs(durationMs - duration) > 30_000
      ) {
        continue;
      }
      const score = scoreQqSong(song, title, artist, durationMs);
      if (score >= 30) candidates.push({ song, score });
    }
    if (candidates.some((candidate) => candidate.score >= 55)) break;
  }

  candidates.sort((a, b) => b.score - a.score);
  for (const candidate of candidates.slice(0, 4)) {
    if (token !== lyricToken) return null;
    let raw;
    try {
      raw = await fetchQqLyric(qqSongId(candidate.song));
    } catch {
      continue;
    }
    if (token !== lyricToken) return null;
    if (!raw.trim()) continue;
    // A matching artist and exact title is already a strong metadata match;
    // otherwise require the lyric body to mention the title so a same-named
    // cover cannot slip through on a wrong credit.
    const trustedArtist = qqArtistMatches(candidate.song, artist);
    if (!trustedArtist && !lyricMentionsTitle(raw, title)) continue;
    const sourceDuration = qqSongDuration(candidate.song);
    const scale = lyricTimeScale(durationMs, sourceDuration);
    const sourceArtist = qqSongArtists(candidate.song).join("/");
    const lines = parseLrc(raw, title, sourceArtist || artist, scale);
    if (lines.length < 3) continue;
    return {
      songId: "qq:" + qqSongId(candidate.song),
      lines,
      durationMs: sourceDuration,
      coverUrl: qqCover(candidate.song),
    };
  }
  return null;
}

async function findNeteaseLyrics(title, artist, durationMs, token) {
  if (!title) return null;
  let candidates;
  try {
    candidates = await searchSongs(title, artist, durationMs);
  } catch {
    return null;
  }
  if (token !== lyricToken) return null;
  // A search can return several editions of the same title, so try the best
  // few instead of giving up when the first one is an instrumental or an
  // uncollected release without usable synced lyrics.
  for (const candidate of candidates
    .filter((item) => item.score >= 42)
    .slice(0, 3)) {
    if (token !== lyricToken) return null;
    const candidateDuration = songDuration(candidate.song);
    // A same-titled live / remix / cover edition can score well on text alone
    // but carry a completely different timeline. When both the player and the
    // catalog publish a duration, reject clearly different edits instead of
    // showing lyrics that never line up.
    if (
      durationMs > 0 &&
      candidateDuration > 0 &&
      Math.abs(candidateDuration - durationMs) > 20_000
    ) {
      continue;
    }
    let raw;
    try {
      raw = await fetchLyric(candidate.song.id);
    } catch {
      continue;
    }
    if (token !== lyricToken) return null;
    const lines = parseLrc(raw, title, artist);
    if (lines.length < 3) continue;
    return {
      songId: candidate.song.id,
      lines,
      durationMs: candidateDuration,
      coverUrl: songCover(candidate.song),
    };
  }
  return null;
}

// Prefer the catalog that belongs to the player. QQ Music's own lyrics use
// the timeline its client displays (we measured ~1 s differences against the
// NetEase edition); KuGou uses its local KRC cache above, falling back here
// only for the cover image or when the local cache has no file.
async function findOnlineLyrics(title, artist, durationMs, token, sourceKind) {
  if (sourceKind === "qq") {
    const qq = await findQqLyrics(title, artist, durationMs, token);
    if (token !== lyricToken) return null;
    if (qq) return qq;
    return findNeteaseLyrics(title, artist, durationMs, token);
  }
  const netease = await findNeteaseLyrics(title, artist, durationMs, token);
  if (token !== lyricToken) return null;
  if (netease) return netease;
  return findQqLyrics(title, artist, durationMs, token);
}

async function fillKugouOnlineExtras(key, token, title, artist, durationMs) {
  let chosen = null;
  try {
    chosen = await findOnlineLyrics(title, artist, durationMs, token, "kugou");
  } catch {
    return;
  }
  if (!chosen || token !== lyricToken || lyricsState.key !== key) return;
  if (chosen.coverUrl && lyricsState.coverUrl !== chosen.coverUrl) {
    lyricsState.coverUrl = chosen.coverUrl;
  }
  if (!lyricsState.durationMs && chosen.durationMs > 0) {
    lyricsState.durationMs = chosen.durationMs;
  }
  const cache = lyricsCache[key];
  if (cache && Array.isArray(cache.lines) && cache.lines.length) {
    let changed = false;
    if (chosen.coverUrl && cache.coverUrl !== chosen.coverUrl) {
      cache.coverUrl = chosen.coverUrl;
      changed = true;
    }
    if (!cache.durationMs && chosen.durationMs > 0) {
      cache.durationMs = chosen.durationMs;
      changed = true;
    }
    if (changed) persistLyricsCache();
  }
}

function applyLyrics(key, lines, songId, cached, durationMs = 0, coverUrl = "") {
  lyricsState.key = key;
  lyricsState.lines = Array.isArray(lines) ? lines : [];
  lyricsState.songId = songId;
  lyricsState.loading = false;
  lyricsState.error = "";
  lyricsState.cached = Boolean(cached);
  lyricsState.durationMs = Math.max(0, Number(durationMs) || 0);
  lyricsState.coverUrl = String(coverUrl || "");
  lyricIndex.value = -1;
  updateLyricIndex();
}

async function loadLyrics(title, artist, durationMs) {
  const sourceKind = lyricSourceKind();
  const key = normalizeKey(title + "|" + artist + "|" + sourceKind);
  if (!key) {
    applyLyrics(key, [], null, false);
    return;
  }

  if (lyricsState.key === key) {
    if (lyricsState.loading || lyricsState.lines.length) return;
    if (Date.now() - lastAttemptAt < LYRICS_RETRY_MS) return;
  }

  const cached = lyricsCache[key];
  if (cached && Array.isArray(cached.lines) && cached.lines.length) {
    applyLyrics(
      key,
      cached.lines,
      cached.songId ?? null,
      true,
      cached.durationMs || 0,
      cached.coverUrl || "",
    );
    if (
      sourceKind === "kugou" &&
      String(cached.songId || "").startsWith("kugou-local") &&
      (!cached.coverUrl || !cached.durationMs)
    ) {
      const token = ++lyricToken;
      lastAttemptAt = Date.now();
      fillKugouOnlineExtras(key, token, title, artist, durationMs);
    }
    return;
  }

  const token = ++lyricToken;
  lastAttemptAt = Date.now();
  lyricsState.key = key;
  lyricsState.lines = [];
  lyricsState.songId = null;
  lyricsState.loading = true;
  lyricsState.error = "";
  lyricsState.cached = false;
  lyricsState.durationMs = 0;
  lyricsState.coverUrl = "";
  lyricIndex.value = -1;

  try {
    let chosen = null;
    if (sourceKind === "kugou") {
      const local = await readKugouLyrics(title, artist, durationMs);
      if (token !== lyricToken) return;
      if (local && Array.isArray(local.lines)) {
        const totalMs = Math.max(0, Number(local.totalMs) || 0);
        const lines = prepareKugouLines(local.lines, title, artist, totalMs);
        if (lines.length) {
          const songId = "kugou-local:" + String(local.file || "");
          applyLyrics(key, lines, songId, false, totalMs, "");
          lyricsCache[key] = {
            songId,
            lines,
            durationMs: totalMs,
            coverUrl: "",
            fetchedAt: Date.now(),
          };
          persistLyricsCache();
          fillKugouOnlineExtras(key, token, title, artist, durationMs);
          return;
        }
      }
    }

    if (!chosen) {
      chosen = await findOnlineLyrics(
        title,
        artist,
        durationMs,
        token,
        sourceKind,
      );
      if (token !== lyricToken) return;
      if (!chosen) throw new Error("这首歌暂时没有歌词");
    }
    const coverUrl = chosen.coverUrl || "";
    applyLyrics(
      key,
      chosen.lines,
      chosen.songId,
      false,
      chosen.durationMs,
      coverUrl,
    );
    lyricsCache[key] = {
      songId: chosen.songId,
      lines: chosen.lines,
      durationMs: chosen.durationMs,
      coverUrl,
      fetchedAt: Date.now(),
    };
    persistLyricsCache();
  } catch (error) {
    if (token !== lyricToken) return;
    lyricsState.loading = false;
    lyricsState.error = error?.message || "歌词加载失败";
    lyricsState.lines = [];
    lyricsState.songId = null;
    lyricIndex.value = -1;
  }
}

function resetLyrics() {
  lyricToken += 1;
  pendingSeek = null;
  lyricsState.key = "";
  lyricsState.lines = [];
  lyricsState.loading = false;
  lyricsState.error = "";
  lyricsState.songId = null;
  lyricsState.cached = false;
  lyricsState.durationMs = 0;
  lyricsState.coverUrl = "";
  lyricIndex.value = -1;
  if (lyricTimer) {
    clearTimeout(lyricTimer);
    lyricTimer = null;
  }
  pendingTrackKey = "";
}

function scheduleLyricsFor(trackKey, title, artist, durationMs) {
  if (lyricTimer) {
    clearTimeout(lyricTimer);
    lyricTimer = null;
  }
  pendingTrackKey = trackKey;
  if (!title) {
    resetLyrics();
    return;
  }
  // Show the loading state during the settle window as well, so a track
  // change doesn't briefly flash "暂无歌词" before the lookup starts.
  lyricsState.loading = true;
  lyricTimer = setTimeout(() => {
    lyricTimer = null;
    if (pendingTrackKey !== mediaState.trackKey) return;
    loadLyrics(title, artist, durationMs);
  }, TRACK_SETTLE_MS);
}

function applyMediaSnapshot(payload) {
  if (!payload || typeof payload !== "object") return;

  const previousTrack = mediaState.trackKey;
  const previousArtwork = mediaState.artwork;
  const previousAppId = mediaState.appId;
  const wasPlaying = basePlaying;
  const now = performance.now();

  let trackKey =
    payload.trackKey ||
    `${payload.appId || ""}|${payload.title || ""}|${payload.artist || ""}`;
  let title = String(payload.title || "");
  let artist = String(payload.artist || "");
  let album = String(payload.album || "");
  const sameApp =
    Boolean(previousAppId) && String(payload.appId || "") === previousAppId;

  // Some players publish an empty metadata poll while switching views. Keep
  // the previous track identity instead of treating it as a new song.
  if (sameApp && !title && previousTrack) {
    trackKey = previousTrack;
    title = mediaState.title;
    artist = mediaState.artist;
    album = mediaState.album;
  }

  const available = Boolean(payload.available);
  mediaState.ready = true;
  mediaState.available = available;
  mediaState.appId = String(payload.appId || "");
  mediaState.appName = String(payload.appName || "");
  mediaState.source = String(payload.source || "other");
  mediaState.title = title;
  mediaState.artist = artist;
  mediaState.album = album;
  mediaState.trackKey = trackKey;
  mediaState.playing = Boolean(payload.playing);
  mediaState.positionMs = Math.max(0, Number(payload.positionMs) || 0);
  mediaState.durationMs = Math.max(0, Number(payload.durationMs) || 0);
  mediaState.canToggle = payload.canToggle !== false;
  mediaState.canNext = payload.canNext !== false;
  mediaState.canPrevious = payload.canPrevious !== false;
  mediaState.positionEstimated = Boolean(payload.positionEstimated);
  mediaState.updatedAt = Number(payload.updatedAt) || Date.now();
  const artwork = String(payload.artwork || "");
  mediaState.artwork =
    artwork || (trackKey === previousTrack ? previousArtwork : "");

  const predicted =
    basePosition + (wasPlaying ? Math.max(0, now - baseAt) : 0);
  const reported = mediaState.positionMs;
  const playing = mediaState.playing;
  const sameTrack = trackKey === previousTrack;
  const activeSeek = sameTrack ? pendingSeek : null;
  if (pendingSeek && !sameTrack) pendingSeek = null;

  let nextBase;
  if (!sameTrack) {
    nextBase = reported;
  } else if (activeSeek) {
    // Keep the optimistic lyric position while the player is still executing
    // the seek. Once the native command confirms arrival, snap to the first
    // snapshot that is actually near the destination (the player may land a
    // second or two off, e.g. QQ's whole-second /seekto), instead of hiding
    // the real timeline behind a multi-second guard.
    const nearTarget = Math.abs(reported - activeSeek.target) <= 3_500;
    if (activeSeek.confirmed && (nearTarget || now >= activeSeek.deadline)) {
      pendingSeek = null;
      nextBase = reported;
    } else if (now >= activeSeek.expiresAt) {
      pendingSeek = null;
      nextBase = reported;
    } else {
      nextBase = predicted;
    }
  } else if (playing !== wasPlaying) {
    // The native side freezes at the player's reported pause position. Using
    // its report (rather than our extrapolated clock) prevents the lyric from
    // overshooting by the few hundred milliseconds it takes to notice a pause.
    nextBase = reported > 0 ? reported : predicted;
  } else if (Math.abs(reported - predicted) > POSITION_RESYNC_MS) {
    nextBase = reported;
  } else {
    nextBase = predicted;
  }
  basePosition = Math.max(0, nextBase);
  baseAt = now;
  basePlaying = playing;

  if (!available) {
    pendingSeek = null;
    clearVideoCover();
    if (previousTrack || lyricsState.key) resetLyrics();
    updateLyricIndex();
    return;
  }

  if (trackKey !== previousTrack) {
    resetLyrics();
    // Lyrics are only meaningful for music sources. A video session now goes
    // straight to cover lookup (if it is Bilibili / a browser video) instead
    // of sending its title through the NetEase / QQ lyric catalogs.
    if (shouldSearchLyrics()) {
      scheduleLyricsFor(trackKey, title, artist, mediaState.durationMs);
    }
    scheduleVideoCover(trackKey, title);
  }
  updateLyricIndex();
}

export async function initMedia() {
  if (!isTauri() || initialized) return;
  initialized = true;
  unlisten = await listenAppEvent("aura://media-state", (event) => {
    applyMediaSnapshot(event.payload);
  });
  tickTimer = setInterval(() => {
    clockTick.value = performance.now();
    updateLyricIndex();
  }, 250);
  const initial = await getMediaState();
  if (initial) applyMediaSnapshot(initial);
}

export function disposeMedia() {
  if (unlisten) unlisten();
  unlisten = null;
  if (tickTimer) clearInterval(tickTimer);
  tickTimer = null;
  pendingSeek = null;
  if (lyricTimer) clearTimeout(lyricTimer);
  lyricTimer = null;
  clearVideoCover();
  initialized = false;
}

export async function toggleExternalPlayback() {
  mediaError.value = "";
  try {
    await mediaAction("toggle");
  } catch (error) {
    mediaError.value = error?.message || String(error || "无法控制播放器");
  }
}

export async function skipExternal(direction = 1) {
  mediaError.value = "";
  try {
    await mediaAction(direction < 0 ? "previous" : "next");
  } catch (error) {
    mediaError.value = error?.message || String(error || "无法切换歌曲");
  }
}

export async function seekExternal(positionMs) {
  mediaError.value = "";
  const target = clamp(
    Number(positionMs) || 0,
    0,
    effectiveDurationMs.value || Infinity,
  );
  const token = ++seekSerial;
  const previousPosition = currentPositionMs.value;
  const previousWasPlaying = basePlaying;
  const startedAt = performance.now();
  // Show the destination immediately; the native seek can take a few seconds
  // on QQ Music, whose SMTC API acknowledges without moving. Once confirmed,
  // the next snapshot near the destination replaces this optimistic clock
  // with the player's real position.
  pendingSeek = {
    target,
    confirmed: false,
    deadline: 0,
    expiresAt: startedAt + 6000,
  };
  basePosition = target;
  baseAt = startedAt;
  updateLyricIndex();
  try {
    await mediaSeek(target, effectiveDurationMs.value);
    if (token === seekSerial && pendingSeek) {
      pendingSeek.confirmed = true;
      pendingSeek.deadline = performance.now() + 1500;
    }
    updateLyricIndex();
  } catch (error) {
    if (token === seekSerial) {
      pendingSeek = null;
      const elapsed = previousWasPlaying
        ? Math.max(0, performance.now() - startedAt)
        : 0;
      basePosition = Math.min(
        previousPosition + elapsed,
        effectiveDurationMs.value || Infinity,
      );
      baseAt = performance.now();
      updateLyricIndex();
    }
    mediaError.value = error?.message || String(error || "无法调整播放进度");
  }
}

export function useMedia() {
  return {
    state: mediaState,
    lyrics: lyricsState,
    currentPositionMs,
    effectiveDurationMs,
    canSeek,
    progress: mediaProgress,
    currentLyricIndex,
    currentLyricText,
    currentLyricLine,
    currentLyricElapsedMs,
    currentLyricDurationMs,
    previousLyricText,
    nextLyricText,
    playbackTimeLabel,
    playbackDurationLabel,
    mediaError,
  };
}
