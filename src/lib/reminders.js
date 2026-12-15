export const REMINDER_LEVELS = [
  {
    id: "normal",
    name: "普通",
    subtitle: "CALM",
    hint: "安静的默认颜色",
    color: "#9db4ff",
    soft: "rgba(157, 180, 255, 0.16)",
    border: "rgba(157, 180, 255, 0.34)",
    glow: "rgba(138, 167, 255, 0.28)",
  },
  {
    id: "important",
    name: "重要",
    subtitle: "IMPORTANT",
    hint: "琥珀色强调与更清楚的铃声",
    color: "#ffca72",
    soft: "rgba(255, 202, 114, 0.16)",
    border: "rgba(255, 202, 114, 0.36)",
    glow: "rgba(255, 190, 92, 0.3)",
  },
  {
    id: "critical",
    name: "紧急",
    subtitle: "CRITICAL",
    hint: "玫红色强调，提示音更醒目",
    color: "#ff8daa",
    soft: "rgba(255, 141, 170, 0.16)",
    border: "rgba(255, 141, 170, 0.4)",
    glow: "rgba(255, 110, 148, 0.34)",
  },
];

export const REMINDER_KINDS = [
  {
    id: "countdown",
    name: "倒计时",
    subtitle: "COUNTDOWN",
    hint: "像手机计时器，可按时长或结束时间",
  },
  {
    id: "daily",
    name: "每日",
    subtitle: "DAILY",
    hint: "每天在固定时间提醒",
  },
  {
    id: "weekly",
    name: "每周",
    subtitle: "WEEKLY",
    hint: "每周固定星期几提醒",
  },
  {
    id: "monthly",
    name: "每月",
    subtitle: "MONTHLY",
    hint: "每月固定日期或月底提醒",
  },
  {
    id: "custom",
    name: "自定义",
    subtitle: "ONCE",
    hint: "只提醒一次的自定义时间",
  },
];

export const WEEKDAY_NAMES = ["一", "二", "三", "四", "五", "六", "日"];

export function pad2(value) {
  return String(value).padStart(2, "0");
}

export function levelMeta(level) {
  return (
    REMINDER_LEVELS.find((item) => item.id === level) || REMINDER_LEVELS[0]
  );
}

export function kindMeta(kind) {
  return (
    REMINDER_KINDS.find((item) => item.id === kind) || REMINDER_KINDS[0]
  );
}

export function weekdayName(weekday) {
  const index = Math.max(1, Math.min(7, Number(weekday) || 1)) - 1;
  return `周${WEEKDAY_NAMES[index]}`;
}

export function formatTime(ms) {
  const date = new Date(Number(ms) || 0);
  return `${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
}

export function formatDateTime(ms, { withYear = true } = {}) {
  const date = new Date(Number(ms) || 0);
  if (!Number.isFinite(date.getTime())) return "--";
  const year = withYear ? `${date.getFullYear()}年` : "";
  return `${year}${date.getMonth() + 1}月${date.getDate()}日 ${pad2(
    date.getHours(),
  )}:${pad2(date.getMinutes())}`;
}

export function formatDateShort(ms) {
  const date = new Date(Number(ms) || 0);
  return `${date.getMonth() + 1}月${date.getDate()}日`;
}

export function relativeDay(ms, now = Date.now()) {
  const target = new Date(Number(ms) || 0);
  const today = new Date(now);
  const start = new Date(
    today.getFullYear(),
    today.getMonth(),
    today.getDate(),
  ).getTime();
  const dayStart = new Date(
    target.getFullYear(),
    target.getMonth(),
    target.getDate(),
  ).getTime();
  const diff = Math.round((dayStart - start) / 86_400_000);
  if (diff === 0) return "今天";
  if (diff === 1) return "明天";
  if (diff === 2) return "后天";
  if (diff === -1) return "昨天";
  if (diff > 2 && diff < 7) return weekdayName(target.getDay() || 7);
  return formatDateShort(ms);
}

export function formatCountdownClock(ms) {
  const total = Math.max(0, Math.ceil(Number(ms) / 1000) || 0);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  if (hours > 0) {
    return `${hours}:${pad2(minutes)}:${pad2(seconds)}`;
  }
  return `${pad2(minutes)}:${pad2(seconds)}`;
}

export function formatDurationShort(ms) {
  const minutes = Math.max(0, Math.round(Number(ms) / 60_000));
  if (minutes < 60) return `${minutes} 分钟`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest ? `${hours} 小时 ${rest} 分钟` : `${hours} 小时`;
}

export function scheduleSummary(reminder) {
  if (!reminder) return "";
  switch (reminder.kind) {
    case "countdown":
      return reminder.endsAt
        ? `倒计时至 ${formatDateTime(reminder.endsAt)}`
        : "倒计时";
    case "daily":
      return `每天 ${formatTime(
        new Date().setHours(0, 0, 0, 0) + reminder.timeMinutes * 60_000,
      )}`;
    case "weekly":
      return `每${weekdayName(reminder.weekday)} ${formatTime(
        new Date().setHours(0, 0, 0, 0) + reminder.timeMinutes * 60_000,
      )}`;
    case "monthly":
      return reminder.day === 0
        ? `每月最后一天 ${formatTime(
            new Date().setHours(0, 0, 0, 0) + reminder.timeMinutes * 60_000,
          )}`
        : `每月 ${reminder.day} 日 ${formatTime(
            new Date().setHours(0, 0, 0, 0) + reminder.timeMinutes * 60_000,
          )}`;
    default:
      return reminder.atMs
        ? formatDateTime(reminder.atMs)
        : "自定义时间";
  }
}

export function statusMeta(reminder) {
  if (!reminder) return { label: "", tone: "idle" };
  if (reminder.status === "ringing") return { label: "响铃中", tone: "ringing" };
  if (reminder.status === "snoozed") {
    return {
      label: reminder.snoozeUntil
        ? `${formatCountdownClock(reminder.snoozeUntil - Date.now())} 后再次提醒`
        : "已延时",
      tone: "snoozed",
    };
  }
  if (reminder.status === "running") return { label: "倒计时中", tone: "running" };
  if (reminder.status === "completed") return { label: "已完成", tone: "done" };
  if (reminder.status === "off" || reminder.enabled === false) {
    return { label: "已暂停", tone: "off" };
  }
  return { label: "待提醒", tone: "idle" };
}

export function nextFireLabel(reminder, now = Date.now()) {
  if (!reminder) return "";
  if (reminder.status === "ringing") return "正在响铃";
  if (reminder.status === "snoozed" && reminder.snoozeUntil) {
    return `延时到 ${formatTime(reminder.snoozeUntil)}`;
  }
  if (reminder.kind === "countdown" && reminder.endsAt) {
    if (reminder.endsAt <= now) return "已结束";
    return `剩 ${formatDurationShort(reminder.endsAt - now)}`;
  }
  if (!reminder.nextFireAt) {
    if (reminder.status === "completed") return "已完成";
    if (reminder.enabled === false) return "已暂停";
    return "未安排";
  }
  const day = relativeDay(reminder.nextFireAt, now);
  const time = formatTime(reminder.nextFireAt);
  if (day === "今天") return `今天 ${time}`;
  if (day === "明天" || day === "后天") return `${day} ${time}`;
  return `${day} ${time}`;
}

export function snoozeLabel(minutes) {
  const value = Math.max(1, Math.min(720, Number(minutes) || 5));
  if (value < 60) return `${value} 分钟`;
  const hours = Math.floor(value / 60);
  const rest = value % 60;
  return rest ? `${hours} 小时 ${rest} 分钟` : `${hours} 小时`;
}
