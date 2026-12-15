// Small, time-aware lines for the empty ticker. They are intentionally not
// notifications: nothing here is persisted, counted, or marked as read.

const FIXED_FESTIVALS = [
  { month: 1, day: 1, text: "元旦快乐。愿新的一年，所愿皆成真。" },
  { month: 2, day: 14, text: "情人节快乐。愿你被爱，也懂得爱自己。" },
  { month: 3, day: 8, text: "妇女节快乐。愿每一种身份，都先属于你自己。" },
  { month: 5, day: 1, text: "劳动节快乐。今天也请把休息当成正经事。" },
  { month: 6, day: 1, text: "儿童节快乐。愿大人心里，也住着一个小孩。" },
  { month: 9, day: 10, text: "教师节快乐。谢谢那些曾为你点灯的人。" },
  { month: 10, day: 1, text: "国庆节快乐。愿山河无恙，人间皆安。" },
  { month: 12, day: 24, text: "平安夜快乐。愿你此夜平安，来年顺遂。" },
  { month: 12, day: 25, text: "圣诞快乐。愿这一天有一点小小的惊喜。" },
];

// Lunar festivals move every year. These cover the near-term years so the
// greeting stays correct instead of guessing a fixed date.
const LUNAR_FESTIVALS = {
  "2026-02-16": "除夕快乐。愿团圆饭热气腾腾，惦念的人都平安。",
  "2026-02-17": "春节快乐。新的一年，愿万事顺意，喜乐常伴。",
  "2026-06-19": "端午安康。记得吃一口粽子，也记得照顾好自己。",
  "2026-09-25": "中秋快乐。月亮很圆，记得抬头看一看。",
  "2027-02-05": "除夕快乐。愿这一年的奔波，都在今晚有了归处。",
  "2027-02-06": "春节快乐。愿新岁温柔，日子明亮。",
  "2027-06-09": "端午安康。愿你所求皆安，所行皆顺。",
  "2027-09-15": "中秋快乐。愿人间团圆，心上人都在身旁。",
  "2028-01-25": "除夕快乐。把疲惫留在旧年，把期待带进新春。",
  "2028-01-26": "春节快乐。愿新的一年，有盼头，也有甜头。",
  "2028-05-28": "端午安康。愿清风拂面，万事顺遂。",
  "2028-10-03": "中秋快乐。愿这轮月亮，替你照亮想念的人。",
  "2029-02-12": "除夕快乐。愿灯火可亲，家人闲坐，岁岁欢喜。",
  "2029-02-13": "春节快乐。愿新岁无忧，所愿皆得。",
  "2029-06-16": "端午安康。愿日子有滋有味，心里有光。",
  "2029-09-22": "中秋快乐。愿花好月圆，人间长安。",
  "2030-02-02": "除夕快乐。愿旧岁所有遗憾，都是新年的铺垫。",
  "2030-02-03": "春节快乐。愿新的一年，步履从容，万事胜意。",
  "2030-06-05": "端午安康。愿盛夏有风，日子有甜。",
  "2030-09-12": "中秋快乐。愿月光所至，皆是团圆。",
};

const NIGHT_LINES = [
  "夜已深，把今天轻轻放下，早点休息。",
  "夜深了，屏幕的光再温柔，也不如一场好眠。",
];

const EARLY_LINES = [
  "清晨好，愿今天从从容容地开始。",
  "早安，先给自己倒一杯温水，再慢慢出发。",
];

const MORNING_LINES = [
  "上午好，先完成最重要的那件事。",
  "忙起来也别忘了喝口水，给思绪留一点空隙。",
];

const NOON_LINES = [
  "到饭点了，记得好好吃饭。",
  "饭后走一走，给下午留一点力气。",
];

const AFTERNOON_LINES = [
  "抬起头，看看远处，让眼睛歇一会儿。",
  "再忙也别忘了深呼吸，事情一件一件来。",
];

const EVENING_LINES = [
  "忙了一天，辛苦了。",
  "晚风正好，适合慢慢走一段。",
];

const LATE_LINES = [
  "夜色渐浓，慢一点也没关系。",
  "把今天的喧嚣收一收，给自己留一点安静。",
];

const SEASON_LINES = {
  winter: "天冷了，记得给自己留一杯热饮。",
  spring: "春天在路上，愿你也有新的期待。",
  summer: "夏日漫长，记得防晒，也记得午休。",
  autumn: "秋意渐浓，早晚记得添衣。",
};

const WEEKDAY_LINES = {
  0: "周末愉快，去做一件让自己开心的小事。",
  1: "新的一周，不必急着抵达。",
  5: "周五了，把节奏慢下来，给自己一点奖励。",
  6: "周末愉快，愿你有时间做喜欢的事。",
};

function dateKey(date) {
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${date.getFullYear()}-${month}-${day}`;
}

function seasonOf(date) {
  const month = date.getMonth();
  if (month === 11 || month <= 1) return "winter";
  if (month <= 4) return "spring";
  if (month <= 7) return "summer";
  return "autumn";
}

function unique(list) {
  return Array.from(new Set(list.filter(Boolean)));
}

/**
 * Returns 1–3 calm lines for the island. A single line should stay put in the
 * UI; callers should only scroll when more than one is returned.
 */
export function ambientMessages(date = new Date()) {
  const key = dateKey(date);
  const festival = LUNAR_FESTIVALS[key] ||
    FIXED_FESTIVALS.find(
      (entry) => entry.month === date.getMonth() + 1 && entry.day === date.getDate(),
    )?.text;
  if (festival) return [festival];

  const hour = date.getHours();
  const lines = [];

  if (hour >= 23 || hour < 5) {
    lines.push(NIGHT_LINES[date.getDate() % NIGHT_LINES.length]);
  } else if (hour < 8) {
    lines.push(EARLY_LINES[date.getDate() % EARLY_LINES.length]);
  } else if (hour < 11) {
    lines.push(...MORNING_LINES);
  } else if (hour < 14) {
    lines.push(...NOON_LINES);
  } else if (hour < 18) {
    lines.push(...AFTERNOON_LINES);
  } else if (hour < 22) {
    lines.push(...EVENING_LINES);
  } else {
    lines.push(LATE_LINES[date.getDate() % LATE_LINES.length]);
  }

  const weekdayLine = WEEKDAY_LINES[date.getDay()];
  if (weekdayLine) lines.push(weekdayLine);

  // Keep the late-night / early-morning voice quiet: one line, no rotation.
  if (hour >= 23 || hour < 8) return unique(lines).slice(0, 1);

  lines.push(SEASON_LINES[seasonOf(date)]);
  return unique(lines).slice(0, 4);
}
