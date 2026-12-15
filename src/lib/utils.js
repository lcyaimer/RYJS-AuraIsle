export function cn(...parts) {
  return parts
    .flatMap((part) => (Array.isArray(part) ? part : [part]))
    .filter(Boolean)
    .join(" ");
}

export function clamp(value, min, max) {
  return Math.min(max, Math.max(min, value));
}

export function pad2(value) {
  return String(value).padStart(2, "0");
}

export function formatClock(date) {
  return `${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
}

export function formatSecondsClock(date) {
  return `${pad2(date.getHours())}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`;
}

const WEEKDAYS = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];

export function formatDate(date) {
  return `${date.getMonth() + 1}月${date.getDate()}日`;
}

export function formatWeekday(date) {
  return WEEKDAYS[date.getDay()];
}

export function greeting(date) {
  const hour = date.getHours();
  if (hour < 6) return "夜深了";
  if (hour < 11) return "早上好";
  if (hour < 14) return "中午好";
  if (hour < 18) return "下午好";
  if (hour < 23) return "晚上好";
  return "夜深了";
}

export function parseDate(value) {
  if (!value) return null;
  if (value instanceof Date) return Number.isNaN(value.getTime()) ? null : value;
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? null : date;
}

export function timeAgo(value, now = new Date()) {
  const date = parseDate(value);
  if (!date) return "";
  const diff = now.getTime() - date.getTime();
  if (diff < 0) return "刚刚";
  const minutes = Math.floor(diff / 60000);
  if (minutes < 1) return "刚刚";
  if (minutes < 60) return `${minutes} 分钟前`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} 小时前`;
  if (hours < 48) return `昨天 ${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
  if (date.getFullYear() === now.getFullYear()) {
    return `${date.getMonth() + 1}月${date.getDate()}日`;
  }
  return `${date.getFullYear()}/${date.getMonth() + 1}/${date.getDate()}`;
}

export function expiryInfo(value, now = new Date()) {
  const date = parseDate(value);
  if (!date) return { limited: false, expired: false, label: "", short: "" };
  const diff = date.getTime() - now.getTime();
  if (diff <= 0) return { limited: true, expired: true, label: "已结束", short: "已结束" };
  const minutes = Math.ceil(diff / 60000);
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);
  let label;
  if (minutes < 60) label = `剩余 ${minutes} 分钟`;
  else if (hours < 24) {
    label = `剩余 ${hours} 小时${minutes % 60 ? ` ${minutes % 60} 分` : ""}`;
  }
  else label = `剩余 ${days} 天`;
  return { limited: true, expired: false, label, short: label.replace("剩余 ", ""), date };
}

export function formatCountdown(target, now = Date.now()) {
  if (!target) return "--:--";
  const diff = Math.max(0, new Date(target).getTime() - now);
  const totalSeconds = Math.floor(diff / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  if (minutes >= 60) {
    const hours = Math.floor(minutes / 60);
    return `${hours}h ${pad2(minutes % 60)}m`;
  }
  return `${pad2(minutes)}:${pad2(seconds)}`;
}

export function formatDuration(seconds) {
  if (!Number.isFinite(seconds) || seconds < 0) return "0:00";
  const total = Math.floor(seconds);
  const minutes = Math.floor(total / 60);
  const secs = total % 60;
  return `${minutes}:${pad2(secs)}`;
}

export function formatPlayCount(value) {
  if (!value) return "";
  if (value >= 100000000) return `${(value / 100000000).toFixed(1)} 亿`;
  if (value >= 10000) return `${(value / 10000).toFixed(0)} 万`;
  return String(value);
}

export function hashString(input) {
  const text = String(input ?? "");
  let hash = 2166136261;
  for (let i = 0; i < text.length; i++) {
    hash ^= text.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(36);
}

export function truncate(value, max = 80) {
  const text = String(value ?? "");
  return text.length > max ? `${text.slice(0, max - 1)}…` : text;
}

export async function copyText(text) {
  const value = String(text ?? "");
  if (!value) return false;
  try {
    await navigator.clipboard.writeText(value);
    return true;
  } catch {
    try {
      const textarea = document.createElement("textarea");
      textarea.value = value;
      textarea.style.position = "fixed";
      textarea.style.opacity = "0";
      document.body.appendChild(textarea);
      textarea.select();
      const ok = document.execCommand("copy");
      document.body.removeChild(textarea);
      return ok;
    } catch {
      return false;
    }
  }
}

export function sanitizeMediaUrl(value) {
  if (!value) return "";
  const url = String(value).trim();
  if (/^(https?:)?\/\//i.test(url)) return url;
  if (/^data:(image|video)\//i.test(url)) return url;
  if (/^blob:/i.test(url)) return url;
  if (/^\/(?!\/)/.test(url)) return url;
  if (/^\.{1,2}\//.test(url)) return url;
  return "";
}

export function firstSentence(value) {
  const text = String(value ?? "").replace(/\s+/g, " ").trim();
  if (!text) return "";
  const match = text.match(/^.*?[。！？!?](?:\s|$)/);
  return (match ? match[0] : text).trim();
}

export function resolveAssetUrl(url) {
  if (!url) return "";
  if (/^(https?:|data:|blob:)/i.test(url)) return url;
  if (url.startsWith("/")) {
    return `${window.location.origin}${url}`;
  }
  return url;
}
