// DeepSeek API time-of-day pricing, shown only in developer builds.
//
// Official rules (https://api-docs.deepseek.com/zh-cn/quick_start/pricing):
// peak is Beijing time Monday-Friday (excluding Chinese statutory holidays)
// 09:00-12:00 and 14:00-18:00; all other times, including weekends and
// statutory holidays all day, are off-peak ("谷时", half the peak price).
// Prices are CNY per 1,000,000 tokens and were last checked on 2026-12-30.

export const DEEPSEEK_PRICING_SOURCE =
  "https://api-docs.deepseek.com/zh-cn/quick_start/pricing";
export const DEEPSEEK_PRICING_UPDATED = "2026-12-30";

export const DEEPSEEK_MODELS = [
  {
    id: "deepseek-flash",
    name: "DeepSeek Flash",
    version: "DeepSeek-V4.1-Flash-1214",
    prices: {
      cacheHit: { offPeak: 0.02, peak: 0.04 },
      cacheMiss: { offPeak: 1, peak: 2 },
      output: { offPeak: 4, peak: 8 },
    },
  },
  {
    id: "deepseek-v4-pro",
    name: "DeepSeek Pro",
    version: "DeepSeek-V4-Pro-0813",
    prices: {
      cacheHit: { offPeak: 0.15, peak: 0.3 },
      cacheMiss: { offPeak: 4.5, peak: 9 },
      output: { offPeak: 13.5, peak: 27 },
    },
  },
];

export const DEEPSEEK_PRICE_ROWS = [
  { id: "cacheHit", label: "输入 · 缓存命中" },
  { id: "cacheMiss", label: "输入 · 缓存未命中" },
  { id: "output", label: "输出" },
];

const BEIJING_OFFSET_MS = 8 * 60 * 60 * 1000;
const DAY_MS = 24 * 60 * 60 * 1000;
const PEAK_WINDOWS = [
  { start: 9 * 60, end: 12 * 60 },
  { start: 14 * 60, end: 18 * 60 },
];

// Chinese statutory holiday off-days for 2025-2027 from
// https://github.com/NateScarlet/holiday-cn (gov.cn schedules). Weekends are
// handled separately because DeepSeek keeps them off-peak all day even when
// they are make-up workdays. Update this list when the next year is published.
const CN_HOLIDAYS = new Set([
  // 2025
  "2025-01-01",
  "2025-01-28",
  "2025-01-29",
  "2025-01-30",
  "2025-01-31",
  "2025-02-01",
  "2025-02-02",
  "2025-02-03",
  "2025-02-04",
  "2025-04-04",
  "2025-04-05",
  "2025-04-06",
  "2025-05-01",
  "2025-05-02",
  "2025-05-03",
  "2025-05-04",
  "2025-05-05",
  "2025-05-31",
  "2025-06-01",
  "2025-06-02",
  "2025-10-01",
  "2025-10-02",
  "2025-10-03",
  "2025-10-04",
  "2025-10-05",
  "2025-10-06",
  "2025-10-07",
  "2025-10-08",
  // 2026
  "2026-01-01",
  "2026-01-02",
  "2026-01-03",
  "2026-02-15",
  "2026-02-16",
  "2026-02-17",
  "2026-02-18",
  "2026-02-19",
  "2026-02-20",
  "2026-02-21",
  "2026-02-22",
  "2026-02-23",
  "2026-04-04",
  "2026-04-05",
  "2026-04-06",
  "2026-05-01",
  "2026-05-02",
  "2026-05-03",
  "2026-05-04",
  "2026-05-05",
  "2026-06-19",
  "2026-06-20",
  "2026-06-21",
  "2026-09-25",
  "2026-09-26",
  "2026-09-27",
  "2026-10-01",
  "2026-10-02",
  "2026-10-03",
  "2026-10-04",
  "2026-10-05",
  "2026-10-06",
  "2026-10-07",
  // 2027
  "2027-01-01",
  "2027-01-02",
  "2027-01-03",
  "2027-02-05",
  "2027-02-06",
  "2027-02-07",
  "2027-02-08",
  "2027-02-09",
  "2027-02-10",
  "2027-02-11",
  "2027-02-12",
  "2027-02-13",
  "2027-04-03",
  "2027-04-04",
  "2027-04-05",
  "2027-05-01",
  "2027-05-02",
  "2027-05-03",
  "2027-05-04",
  "2027-05-05",
  "2027-06-09",
  "2027-09-15",
  "2027-10-01",
  "2027-10-02",
  "2027-10-03",
  "2027-10-04",
  "2027-10-05",
  "2027-10-06",
  "2027-10-07",
]);

function pad2(value) {
  return String(value).padStart(2, "0");
}

function dateKeyFromBeijingDayStart(dayStartMs) {
  const date = new Date(dayStartMs);
  return `${date.getUTCFullYear()}-${pad2(date.getUTCMonth() + 1)}-${pad2(date.getUTCDate())}`;
}

function beijingDayStartMs(beijingMs) {
  const date = new Date(beijingMs);
  return Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate());
}

function isPeakDay(dayStartMs) {
  const weekday = new Date(dayStartMs).getUTCDay();
  if (weekday === 0 || weekday === 6) return false;
  return !CN_HOLIDAYS.has(dateKeyFromBeijingDayStart(dayStartMs));
}

function formatBeijingClock(beijingMs) {
  const date = new Date(beijingMs);
  return `${pad2(date.getUTCHours())}:${pad2(date.getUTCMinutes())}`;
}

export function formatDeepseekPrice(value) {
  const amount = Number(value);
  return `¥${(Number.isFinite(amount) ? amount : 0).toFixed(2)}`;
}

export function formatDeepseekCountdown(ms) {
  const totalMinutes = Math.max(0, Math.ceil(ms / 60_000));
  const days = Math.floor(totalMinutes / 1440);
  const hours = Math.floor((totalMinutes % 1440) / 60);
  const minutes = totalMinutes % 60;
  if (days > 0) return `${days} 天 ${hours} 小时`;
  if (hours > 0) return `${hours} 小时 ${minutes} 分钟`;
  return `${minutes} 分钟`;
}

export function getDeepseekPricingPeriod(date = new Date()) {
  const instant = date instanceof Date ? date : new Date(date);
  const realMs = instant.getTime();
  const beijingMs = realMs + BEIJING_OFFSET_MS;
  const dayStartMs = beijingDayStartMs(beijingMs);
  const weekday = new Date(dayStartMs).getUTCDay();
  const isWeekend = weekday === 0 || weekday === 6;
  const isHoliday = CN_HOLIDAYS.has(dateKeyFromBeijingDayStart(dayStartMs));
  const peakDay = isPeakDay(dayStartMs);
  const minutes = (beijingMs - dayStartMs) / 60_000;

  let currentWindow = null;
  if (peakDay) {
    currentWindow = PEAK_WINDOWS.find(
      (window) => minutes >= window.start && minutes < window.end,
    );
  }
  const isPeak = Boolean(currentWindow);

  let nextBeijingMs = null;
  if (isPeak) {
    nextBeijingMs = dayStartMs + currentWindow.end * 60_000;
  } else {
    for (let offset = 0; offset <= 16 && nextBeijingMs === null; offset += 1) {
      const candidateDay = dayStartMs + offset * DAY_MS;
      if (!isPeakDay(candidateDay)) continue;
      for (const window of PEAK_WINDOWS) {
        const start = candidateDay + window.start * 60_000;
        if (start > beijingMs) {
          nextBeijingMs = start;
          break;
        }
      }
    }
  }
  if (nextBeijingMs === null) nextBeijingMs = beijingMs + DAY_MS;

  const nextDate = new Date(nextBeijingMs);
  const nextDayStart = beijingDayStartMs(nextBeijingMs);
  const nextChangeText =
    nextDayStart === dayStartMs
      ? formatBeijingClock(nextBeijingMs)
      : `${nextDate.getUTCMonth() + 1}月${nextDate.getUTCDate()}日 ${formatBeijingClock(nextBeijingMs)}`;
  const nextChangeAt = new Date(nextBeijingMs - BEIJING_OFFSET_MS);

  let reason = "off-hours";
  let reasonText = "工作日非峰时时段";
  if (isPeak) {
    reason = "peak-hours";
    reasonText = "工作日峰时时段";
  } else if (isWeekend) {
    reason = "weekend";
    reasonText = "周末全天谷时";
  } else if (isHoliday) {
    reason = "holiday";
    reasonText = "法定节假日全天谷时";
  }

  return {
    isPeak,
    isOffPeak: !isPeak,
    label: isPeak ? "峰时" : "谷时",
    shortLabel: isPeak ? "峰" : "谷",
    discountText: isPeak ? "标准价" : "峰时 5 折",
    reason,
    reasonText,
    beijingTime: formatBeijingClock(beijingMs),
    nextLabel: isPeak ? "谷时" : "峰时",
    nextChangeAt,
    nextChangeText,
    countdownMs: Math.max(0, nextChangeAt.getTime() - realMs),
    countdownText: formatDeepseekCountdown(nextChangeAt.getTime() - realMs),
  };
}
