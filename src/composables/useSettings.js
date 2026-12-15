import { reactive, watch } from "vue";
import { loadJSON, saveJSON } from "../lib/storage";
import { emitAppEvent } from "../lib/tauri";

// 只保留「律动」一种声音动效。音频可视化越克制，鼓点与低音越容易被读出来。
export const WAVE_STYLES = [
  {
    id: "bars",
    name: "律动",
    subtitle: "Bars",
    description: "鼓点与低音从岛底向上起伏",
  },
];

export const PANEL_THEMES = [
  { id: "system", name: "跟随系统", subtitle: "System" },
  { id: "dark", name: "深色", subtitle: "Dark" },
  { id: "light", name: "浅色", subtitle: "Light" },
];

export const ISLAND_COLOR_PRESETS = [
  { value: "#000000", name: "曜石黑" },
  { value: "#121a2c", name: "深海蓝" },
  { value: "#1c1326", name: "暮光紫" },
  { value: "#0e2320", name: "苔原绿" },
  { value: "#2a1219", name: "绯夜红" },
  { value: "#2a2112", name: "琥珀棕" },
];

export const POLL_OPTIONS = [
  { label: "1 分钟", value: 60_000 },
  { label: "5 分钟", value: 300_000 },
  { label: "15 分钟", value: 900_000 },
  { label: "30 分钟", value: 1_800_000 },
];

const SETTINGS_KEY = "aura.settings.v1";

export const SETTINGS_VERSION = 3;

export const DEFAULT_SETTINGS = Object.freeze({
  settingsVersion: SETTINGS_VERSION,
  waveStyle: "bars",
  audioEffectEnabled: true,
  islandColor: "#000000",
  panelTheme: "dark",
  // 正值把歌词延后，负值把歌词提前；0 表示完全跟随播放器时间轴。
  lyricOffsetMs: 0,
  islandLyricsEnabled: true,
  hoverLyricsEnabled: true,
  feedMode: "mock",
  feedUrl: "",
  pollInterval: 300_000,
  soundEnabled: true,
  reduceMotion: false,
  autoStart: true,
  volumeUpShortcut: "Ctrl+Alt+Equal",
  volumeDownShortcut: "Ctrl+Alt+Minus",
});

const loaded = loadJSON(SETTINGS_KEY, {});
const loadedVersion = Number(loaded?.settingsVersion) || 1;
const validWave = WAVE_STYLES.some((style) => style.id === loaded?.waveStyle);
const merged = {
  ...DEFAULT_SETTINGS,
  ...(loaded && typeof loaded === "object" ? loaded : {}),
};
merged.settingsVersion = SETTINGS_VERSION;
delete merged.neteaseApiBase;
if (!validWave) merged.waveStyle = DEFAULT_SETTINGS.waveStyle;
if (!PANEL_THEMES.some((theme) => theme.id === merged.panelTheme)) {
  merged.panelTheme = DEFAULT_SETTINGS.panelTheme;
}
if (!/^#[0-9a-f]{6}$/i.test(String(merged.islandColor || ""))) {
  merged.islandColor = DEFAULT_SETTINGS.islandColor;
}
// v1 的 offset 是「提前」的毫秒数（加到播放位置），v2 改成带符号的
// 「延后」值（从播放位置减去）。旧默认 600 ms 是为了补偿本地估算时钟，
// 现在歌词直接跟随播放器时间轴，600 的旧默认值反而会让歌词抢拍；因此在
// 升级时归零，只有用户手动改过的非默认值才取反保留。
if (loadedVersion < 2) {
  const legacyOffset = Number(loaded?.lyricOffsetMs);
  merged.lyricOffsetMs =
    Number.isFinite(legacyOffset) && legacyOffset !== 600 ? -legacyOffset : 0;
}
// v3 flips two defaults. The settings/messages windows now open in the dark
// skin, and the app registers itself for login startup. Installs that still
// carry the old "follow system" and "off" defaults adopt the new ones; an
// explicit light theme is left untouched.
if (loadedVersion < 3) {
  if (merged.panelTheme === "system") merged.panelTheme = "dark";
  merged.autoStart = true;
}
const savedOffset = Number(merged.lyricOffsetMs);
merged.lyricOffsetMs = Number.isFinite(savedOffset)
  ? Math.max(-1500, Math.min(1500, savedOffset))
  : DEFAULT_SETTINGS.lyricOffsetMs;
for (const key of [
  "audioEffectEnabled",
  "islandLyricsEnabled",
  "hoverLyricsEnabled",
]) {
  if (typeof merged[key] !== "boolean") {
    merged[key] = DEFAULT_SETTINGS[key];
  }
}
if (!["mock", "api"].includes(merged.feedMode)) merged.feedMode = "mock";
if (!POLL_OPTIONS.some((item) => item.value === merged.pollInterval)) {
  merged.pollInterval = DEFAULT_SETTINGS.pollInterval;
}
if (typeof merged.volumeUpShortcut !== "string") {
  merged.volumeUpShortcut = DEFAULT_SETTINGS.volumeUpShortcut;
}
if (typeof merged.volumeDownShortcut !== "string") {
  merged.volumeDownShortcut = DEFAULT_SETTINGS.volumeDownShortcut;
}

export const settings = reactive(merged);

function settingsSnapshot(value) {
  return {
    settingsVersion: value.settingsVersion,
    waveStyle: value.waveStyle,
    audioEffectEnabled: value.audioEffectEnabled,
    islandColor: value.islandColor,
    panelTheme: value.panelTheme,
    lyricOffsetMs: value.lyricOffsetMs,
    islandLyricsEnabled: value.islandLyricsEnabled,
    hoverLyricsEnabled: value.hoverLyricsEnabled,
    feedMode: value.feedMode,
    feedUrl: value.feedUrl,
    pollInterval: value.pollInterval,
    soundEnabled: value.soundEnabled,
    reduceMotion: value.reduceMotion,
    autoStart: value.autoStart,
    volumeUpShortcut: value.volumeUpShortcut,
    volumeDownShortcut: value.volumeDownShortcut,
  };
}

let applyingRemote = false;
let lastSnapshotJSON = JSON.stringify(settingsSnapshot(merged));

watch(
  settings,
  (value) => {
    const snapshot = settingsSnapshot(value);
    saveJSON(SETTINGS_KEY, snapshot);
    if (applyingRemote) return;
    const serialized = JSON.stringify(snapshot);
    if (serialized === lastSnapshotJSON) return;
    lastSnapshotJSON = serialized;
    // The island and the standalone panel are separate WebViews. Broadcast the
    // snapshot so both windows react to a preference immediately.
    emitAppEvent("aura://settings-changed", snapshot);
  },
  { deep: true, flush: "sync" },
);

export function applySettingsSnapshot(snapshot) {
  if (!snapshot || typeof snapshot !== "object") return;
  applyingRemote = true;
  try {
    for (const key of Object.keys(DEFAULT_SETTINGS)) {
      if (key in snapshot) settings[key] = snapshot[key];
    }
  } finally {
    applyingRemote = false;
  }
  lastSnapshotJSON = JSON.stringify(settingsSnapshot(settings));
}

export function resetSettings() {
  Object.assign(settings, DEFAULT_SETTINGS);
}

export function useSettings() {
  return settings;
}
