import { computed, reactive, watch } from "vue";
import { emitAppEvent, fetchJson } from "../lib/tauri";
import { hashString, parseDate, sanitizeMediaUrl } from "../lib/utils";
import { loadJSON, loadSet, removeKey, saveJSON, saveSet } from "../lib/storage";
import { settings } from "./useSettings";
import { SIMULATION_TEMPLATES } from "../data/simulationTemplates";

const KNOWN_KEY = "aura.feed.known.v1";
const READ_KEY = "aura.feed.read.v1";
const CACHE_KEY = "aura.feed.cache.v1";
const MOCK_URL = "/mock/feed.json";

const knownIds = loadSet(KNOWN_KEY);
const readIds = reactive(new Set(loadSet(READ_KEY)));
const cached = loadJSON(CACHE_KEY, null);

export const feedState = reactive({
  items: Array.isArray(cached?.items) ? cached.items : [],
  loading: false,
  error: null,
  lastSync: Number.isFinite(cached?.savedAt) ? cached.savedAt : null,
  nextPollAt: null,
  initialized: false,
  pollCount: 0,
});

const incomingListeners = new Set();
let pollingActive = false;
let pollTimer = null;
let configTimer = null;

export const unreadItems = computed(() =>
  feedState.items.filter((item) => !readIds.has(item.id)),
);
export const unreadCount = computed(() => unreadItems.value.length);
export const urgentUnreadCount = computed(
  () => unreadItems.value.filter((item) => item.urgent).length,
);
export const latestItem = computed(() => feedState.items[0] || null);

export function isAttentionItem(item) {
  return Boolean(item?.urgent || item?.timeLimited);
}

function priorityScore(item) {
  if (item?.urgent) return 2;
  if (item?.timeLimited) return 1;
  return 0;
}

export function compareFeedItems(a, b) {
  const byPriority = priorityScore(b) - priorityScore(a);
  if (byPriority !== 0) return byPriority;
  const dateA = parseDate(a?.publishedAt)?.getTime() || 0;
  const dateB = parseDate(b?.publishedAt)?.getTime() || 0;
  return dateB - dateA;
}

function toText(value) {
  if (value === null || value === undefined) return "";
  if (typeof value === "object") return "";
  return String(value)
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/p>/gi, "\n")
    .replace(/<[^>]+>/g, "")
    .replace(/&nbsp;/gi, " ")
    .replace(/&amp;/gi, "&")
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

function pickString(...values) {
  for (const value of values) {
    if (typeof value === "string" && value.trim()) return value.trim();
    if (typeof value === "number" && Number.isFinite(value)) return String(value);
  }
  return "";
}

function normalizeImageList(raw) {
  const candidates =
    raw.images ??
    raw.image ??
    raw.pics ??
    raw.pictures ??
    raw.imageUrls ??
    raw.image_url ??
    raw.thumbnail;
  const list = Array.isArray(candidates) ? candidates : candidates ? [candidates] : [];
  return list
    .map((entry) => {
      if (typeof entry === "string") return sanitizeMediaUrl(entry);
      if (entry && typeof entry === "object") {
        return sanitizeMediaUrl(entry.url || entry.src || entry.image || entry.path);
      }
      return "";
    })
    .filter(Boolean)
    .slice(0, 8);
}

function normalizeVideo(raw) {
  const candidate = raw.video ?? raw.videoUrl ?? raw.video_url ?? raw.media;
  let url = "";
  let poster = "";
  if (typeof candidate === "string") {
    url = sanitizeMediaUrl(candidate);
  } else if (candidate && typeof candidate === "object") {
    url = sanitizeMediaUrl(candidate.url || candidate.src || candidate.file);
    poster = sanitizeMediaUrl(candidate.poster || candidate.cover || candidate.preview);
  }
  poster = poster || sanitizeMediaUrl(raw.poster || raw.videoPoster || raw.posterImage);
  return { url, poster };
}

function inferCopyLabel(key, raw) {
  if (raw.copyLabel) return raw.copyLabel;
  const labels = {
    copyText: "复制内容",
    copy: "复制内容",
    copyCode: "兑换码",
    redeemCode: "兑换码",
    couponCode: "优惠码",
    activationCode: "激活码",
    inviteCode: "邀请码",
    serialNumber: "序列号",
    serial: "序列号",
    orderNo: "订单号",
    password: "口令",
    code: "代码",
  };
  return labels[key] || "复制内容";
}

function extractCopyEntries(raw) {
  const entries = [];
  const seen = new Set();

  const push = (value, label) => {
    if (typeof value === "number") value = String(value);
    if (typeof value !== "string") return;
    const text = value.trim();
    if (!text || text.length > 200 || seen.has(text)) return;
    seen.add(text);
    entries.push({ label: label || "复制内容", value: text });
  };

  const consume = (value, fallbackLabel) => {
    if (value === null || value === undefined) return;
    if (typeof value === "string" || typeof value === "number") {
      push(value, raw.copyLabel || fallbackLabel);
      return;
    }
    if (Array.isArray(value)) {
      value.forEach((entry) => consume(entry, fallbackLabel));
      return;
    }
    if (typeof value === "object") {
      const copyValue = value.value ?? value.text ?? value.content ?? value.code;
      const copyLabel = value.label ?? value.name ?? value.title ?? raw.copyLabel;
      push(copyValue, copyLabel || fallbackLabel);
    }
  };

  consume(raw.copyText, "复制内容");
  consume(raw.copy, "复制内容");
  consume(raw.copyCode, "兑换码");
  consume(raw.redeemCode, "兑换码");
  consume(raw.couponCode, "优惠码");
  consume(raw.activationCode, "激活码");

  for (const [key, value] of Object.entries(raw)) {
    if (!/copy|code|redeem|coupon|serial|password|order/i.test(key)) continue;
    if (/label|hint|description|title|name/i.test(key)) continue;
    if (["statusCode", "httpCode", "errorCode"].includes(key)) continue;
    if (!["string", "number"].includes(typeof value)) continue;
    if (typeof value === "string" && value.length > 120) continue;
    push(value, inferCopyLabel(key, raw));
  }

  return entries.slice(0, 3);
}

function normalizeType(raw, images, video) {
  const type = pickString(raw.type, raw.kind, raw.format).toLowerCase();
  if (/video|影片|视频/.test(type)) return "video";
  if (/image|photo|picture|graphic|图文|图片/.test(type)) return "image";
  if (/text|plain|文本/.test(type) && !images.length) return "text";
  if (video.url) return "video";
  if (images.length) return "image";
  return "text";
}

export function normalizeFeedItem(raw, index, now = new Date()) {
  if (typeof raw === "string") raw = { content: raw, title: raw.slice(0, 36) };
  if (!raw || typeof raw !== "object") return null;

  const images = normalizeImageList(raw);
  const video = normalizeVideo(raw);
  const type = normalizeType(raw, images, video);
  const content = toText(
    raw.content ?? raw.body ?? raw.description ?? raw.text ?? raw.summary ?? raw.desc,
  ).slice(0, 12000);
  const fallbackSummary = content.replace(/\s+/g, " ").slice(0, 140);
  const title = pickString(raw.title, raw.headline, raw.name, raw.subject) || "新消息";
  const summary = toText(raw.summary ?? raw.desc ?? raw.description).slice(0, 500) || fallbackSummary;

  let publishedDate = parseDate(raw.publishedAt ?? raw.publishTime ?? raw.createdAt ?? raw.time);
  if (Number.isFinite(Number(raw.publishedMinutesAgo))) {
    publishedDate = new Date(now.getTime() - Number(raw.publishedMinutesAgo) * 60_000);
  }
  if (!publishedDate) publishedDate = new Date(now);

  let expiresDate = parseDate(
    raw.expiresAt ?? raw.expireAt ?? raw.expiredAt ?? raw.endTime ?? raw.deadline,
  );
  if (Number.isFinite(Number(raw.expiresInMinutes))) {
    expiresDate = new Date(now.getTime() + Number(raw.expiresInMinutes) * 60_000);
  } else if (Number.isFinite(Number(raw.expiresInHours))) {
    expiresDate = new Date(now.getTime() + Number(raw.expiresInHours) * 3_600_000);
  }

  if (expiresDate && expiresDate.getTime() <= now.getTime()) return null;

  const priority = pickString(raw.priority, raw.level, raw.urgency).toLowerCase();
  const urgent = Boolean(
    raw.urgent ??
      raw.isUrgent ??
      raw.emergency ??
      raw.important ??
      ["urgent", "critical", "high", "紧急"].includes(priority),
  );
  const timeLimited = Boolean(
    expiresDate || raw.timeLimited || raw.isTimeLimited || raw.limitedTime,
  );

  const sourceValue = raw.source ?? raw.author ?? raw.channel ?? raw.from;
  const source =
    sourceValue && typeof sourceValue === "object"
      ? pickString(sourceValue.name, sourceValue.title) || "Aura 通知"
      : pickString(sourceValue) || "Aura 通知";

  const id = String(
    raw.id ??
      raw.uuid ??
      raw.messageId ??
      raw.msgId ??
      raw.noticeId ??
      `feed-${hashString(`${title}|${publishedDate.toISOString()}|${index}`)}`,
  );

  return {
    id,
    type,
    title: title.slice(0, 180),
    summary,
    content,
    images,
    video,
    thumb: images[0] || video.poster || "",
    urgent,
    timeLimited,
    priority: urgent ? "urgent" : timeLimited ? "limited" : "normal",
    expiresAt: expiresDate ? expiresDate.toISOString() : null,
    publishedAt: publishedDate.toISOString(),
    copy: extractCopyEntries(raw),
    source,
    link: /^https?:\/\//i.test(pickString(raw.link, raw.url)) ? pickString(raw.link, raw.url) : "",
    accent: /^#[0-9a-f]{6}$/i.test(raw.accent || "") ? raw.accent : "",
    simulated: Boolean(raw.simulated),
  };
}

export function normalizeFeedPayload(payload, now = new Date()) {
  let rawItems = [];
  let recognized = false;
  if (Array.isArray(payload)) {
    rawItems = payload;
    recognized = true;
  } else if (Array.isArray(payload?.items)) {
    rawItems = payload.items;
    recognized = true;
  } else if (Array.isArray(payload?.data)) {
    rawItems = payload.data;
    recognized = true;
  } else if (Array.isArray(payload?.data?.items)) {
    rawItems = payload.data.items;
    recognized = true;
  } else if (Array.isArray(payload?.data?.list)) {
    rawItems = payload.data.list;
    recognized = true;
  } else if (Array.isArray(payload?.list)) {
    rawItems = payload.list;
    recognized = true;
  } else if (Array.isArray(payload?.messages)) {
    rawItems = payload.messages;
    recognized = true;
  } else if (Array.isArray(payload?.news)) {
    rawItems = payload.news;
    recognized = true;
  } else if (payload?.data && typeof payload.data === "object" && payload.data.title) {
    rawItems = [payload.data];
    recognized = true;
  }
  if (!recognized && payload && typeof payload === "object" && payload.title) {
    rawItems = [payload];
    recognized = true;
  }
  if (!recognized) {
    throw new Error("接口未返回可识别的信息列表（支持 items / data / list / messages 字段）");
  }

  const seen = new Set();
  return rawItems
    .map((item, index) => normalizeFeedItem(item, index, now))
    .filter((item) => {
      if (!item) return false;
      if (seen.has(item.id)) return false;
      seen.add(item.id);
      return true;
    })
    .sort(compareFeedItems);
}

function mergeItems(previous, incoming) {
  const map = new Map();
  for (const item of previous) map.set(item.id, item);
  for (const item of incoming) map.set(item.id, item);
  return Array.from(map.values()).sort(compareFeedItems).slice(0, 60);
}

function persistCache() {
  saveJSON(CACHE_KEY, {
    savedAt: Date.now(),
    items: feedState.items.slice(0, 40),
  });
}

function emitIncoming(items) {
  if (!items.length) return;
  for (const listener of incomingListeners) {
    try {
      listener(items);
    } catch (error) {
      console.warn("[aura] incoming listener failed", error);
    }
  }
}

export function onIncoming(listener) {
  incomingListeners.add(listener);
  return () => incomingListeners.delete(listener);
}

async function loadRemoteFeed() {
  if (settings.feedMode === "api") {
    const url = settings.feedUrl.trim();
    if (!url) throw new Error("请先在设置中填写信息接口地址");
    if (!/^https?:\/\//i.test(url)) {
      throw new Error("信息接口需要以 http:// 或 https:// 开头");
    }
    return fetchJson(url, { timeout: 20_000, cache: "no-store" });
  }
  return fetchJson(`${MOCK_URL}?t=${Date.now()}`, {
    timeout: 10_000,
    cache: "no-store",
  });
}

export async function refreshFeed(options = {}) {
  if (feedState.loading) return { ok: false, busy: true };
  feedState.loading = true;
  feedState.error = null;
  const pollIndex = feedState.pollCount;
  try {
    const payload = await loadRemoteFeed();
    const normalized = normalizeFeedPayload(payload);
    const fresh = normalized.filter((item) => !knownIds.has(item.id));

    for (const item of normalized) knownIds.add(item.id);
    saveSet(KNOWN_KEY, knownIds);

    feedState.items = mergeItems(feedState.items, normalized);
    feedState.lastSync = Date.now();
    feedState.pollCount += 1;
    feedState.initialized = true;
    feedState.error = null;
    persistCache();

    const notifyLimit = pollIndex === 0 ? 1 : 3;
    const notices = fresh.sort(compareFeedItems).slice(0, notifyLimit);
    emitIncoming(notices);

    return { ok: true, fresh: fresh.length, total: normalized.length };
  } catch (error) {
    feedState.error = error?.message || "信息刷新失败";
    feedState.pollCount += 1;
    if (!feedState.lastSync) feedState.lastSync = Date.now();
    return { ok: false, error: feedState.error };
  } finally {
    feedState.loading = false;
  }
}

function scheduleNext(delay = settings.pollInterval) {
  if (pollTimer) clearTimeout(pollTimer);
  feedState.nextPollAt = Date.now() + delay;
  pollTimer = setTimeout(async () => {
    await refreshFeed({ silent: true });
    if (pollingActive) scheduleNext();
  }, delay);
}

export function startFeedPolling() {
  if (pollingActive) return;
  pollingActive = true;
  refreshFeed().finally(() => {
    if (pollingActive) scheduleNext();
  });
}

export async function refreshFeedNow(options = {}) {
  const result = await refreshFeed(options);
  if (pollingActive) scheduleNext();
  return result;
}

export function stopFeedPolling() {
  pollingActive = false;
  if (pollTimer) clearTimeout(pollTimer);
  if (configTimer) clearTimeout(configTimer);
  pollTimer = null;
  configTimer = null;
  feedState.nextPollAt = null;
}

export function markRead(id) {
  if (!id) return;
  const value = String(id);
  readIds.add(value);
  saveSet(READ_KEY, readIds, 600);
  emitAppEvent("aura://feed-read", { ids: [value] });
}

export function markAllRead() {
  const ids = feedState.items.map((item) => item.id);
  for (const id of ids) readIds.add(id);
  saveSet(READ_KEY, readIds, 600);
  emitAppEvent("aura://feed-read", { ids });
}

export function applyExternalRead(payload) {
  const ids = Array.isArray(payload?.ids) ? payload.ids : [];
  for (const id of ids) {
    if (id) readIds.add(String(id));
  }
}

export function isRead(id) {
  return readIds.has(String(id));
}

export function getFeedItem(id) {
  return feedState.items.find((item) => item.id === id) || null;
}

export function simulateIncoming(kind = "urgent") {
  const pool = SIMULATION_TEMPLATES.filter((template) => template.kind === kind);
  const candidates = pool.length ? pool : SIMULATION_TEMPLATES;
  const template = candidates[Math.floor(Math.random() * candidates.length)];
  const raw = {
    ...template.item,
    id: `simulation-${kind}-${Date.now()}-${Math.round(Math.random() * 999)}`,
    publishedAt: new Date().toISOString(),
    simulated: true,
  };
  const item = normalizeFeedItem(raw, 0, new Date());
  if (!item) return null;
  knownIds.add(item.id);
  saveSet(KNOWN_KEY, knownIds);
  feedState.items = mergeItems(feedState.items, [item]);
  persistCache();
  emitAppEvent("aura://notice-incoming", item);
  emitIncoming([item]);
  return item;
}

export function mergeExternalItem(item) {
  if (!item?.id) return null;
  knownIds.add(item.id);
  saveSet(KNOWN_KEY, knownIds);
  feedState.items = mergeItems(feedState.items, [item]);
  persistCache();
  return item;
}

export async function clearFeedHistory() {
  knownIds.clear();
  readIds.clear();
  saveSet(KNOWN_KEY, knownIds);
  saveSet(READ_KEY, readIds);
  removeKey(CACHE_KEY);
  feedState.items = [];
  feedState.lastSync = null;
  feedState.error = null;
  feedState.pollCount = 0;
  return refreshFeedNow();
}

watch(
  () => [settings.feedMode, settings.feedUrl],
  () => {
    if (!pollingActive) return;
    if (configTimer) clearTimeout(configTimer);
    configTimer = setTimeout(async () => {
      await refreshFeed();
      if (pollingActive) scheduleNext();
    }, 900);
  },
);

watch(
  () => settings.pollInterval,
  () => {
    if (pollingActive) scheduleNext();
  },
);

export function useFeed() {
  return {
    state: feedState,
    unreadItems,
    unreadCount,
    urgentUnreadCount,
    latestItem,
  };
}
