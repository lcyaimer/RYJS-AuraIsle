import { reactive, watch } from "vue";
import {
  getSystemVolume,
  isTauri,
  listenAppEvent,
  setSystemVolume,
  setVolumeShortcuts,
} from "../lib/tauri";
import { settings, DEFAULT_SETTINGS } from "./useSettings";

export const VOLUME_STEP = 5;

export const volumeState = reactive({
  level: 0,
  muted: false,
  loading: false,
  ready: false,
  error: null,
  shortcutError: "",
  shortcuts: [],
  shortcutsPending: false,
});

let initialized = false;
let shortcutWatch = null;
let scheduledApply = null;
let applyToken = 0;
let nativeQueue = Promise.resolve();
let sliderTimer = null;
let sliderSerial = 0;
let sliderEditing = false;
let editingTimer = null;
let volumeUnlisten = null;

const KEY_LABELS = {
  arrowup: "↑",
  arrowdown: "↓",
  arrowleft: "←",
  arrowright: "→",
  equal: "=",
  minus: "−",
  space: "空格",
  escape: "Esc",
  backspace: "Backspace",
  delete: "Delete",
  enter: "Enter",
  tab: "Tab",
  pageup: "PgUp",
  pagedown: "PgDn",
  home: "Home",
  end: "End",
  insert: "Insert",
};

function clampLevel(value) {
  const number = Number(value);
  if (!Number.isFinite(number)) return 0;
  return Math.max(0, Math.min(100, Math.round(number)));
}

function queueNative(task) {
  const run = nativeQueue.then(task, task);
  nativeQueue = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
}

function markEditing() {
  sliderEditing = true;
  if (editingTimer) clearTimeout(editingTimer);
  editingTimer = setTimeout(() => {
    sliderEditing = false;
    editingTimer = null;
  }, 500);
}

export function normalizeShortcut(value) {
  return String(value || "")
    .trim()
    .replace(/\s+/g, "");
}

export function acceleratorParts(value) {
  return normalizeShortcut(value)
    .split("+")
    .filter(Boolean)
    .map((token) => {
      const lower = token.toLowerCase();
      if (["ctrl", "control"].includes(lower)) return "Ctrl";
      if (["alt", "option"].includes(lower)) return "Alt";
      if (lower === "shift") return "Shift";
      if (["super", "meta", "win", "cmd", "command"].includes(lower)) return "Win";
      if (["commandorcontrol", "commandorctrl", "cmdorctrl", "cmdorcontrol"].includes(lower)) {
        return "Ctrl";
      }
      if (/^key[a-z]$/i.test(token)) return token.slice(3).toUpperCase();
      if (/^digit\d$/i.test(token)) return token.slice(5);
      if (/^f\d{1,2}$/i.test(token)) return token.toUpperCase();
      if (/^numpad/i.test(token)) return token.replace(/^numpad/i, "Num ");
      return KEY_LABELS[lower] || token;
    });
}

export function formatAccelerator(value) {
  return acceleratorParts(value).join(" + ");
}

export function isShortcutSupported() {
  return isTauri();
}

export async function refreshVolume(options = {}) {
  if (!isTauri()) {
    volumeState.ready = false;
    return null;
  }
  if (!options.quiet) volumeState.loading = true;
  try {
    const result = await queueNative(getSystemVolume);
    if (!sliderEditing) {
      volumeState.level = clampLevel(result?.level);
      volumeState.muted = Boolean(result?.muted);
    }
    volumeState.ready = true;
    volumeState.error = null;
    return result;
  } catch (error) {
    volumeState.error = error?.message || "无法读取系统音量";
    return null;
  } finally {
    if (!options.quiet) volumeState.loading = false;
  }
}

export async function commitVolume(level) {
  const next = clampLevel(level);
  volumeState.level = next;
  markEditing();
  const serial = ++sliderSerial;
  try {
    // set_system_volume announces the resulting value from Rust, so the
    // sub-island appears immediately and from a single source of truth.
    const result = await queueNative(() => setSystemVolume(next));
    const actualLevel = clampLevel(result?.level ?? next);
    const actualMuted = Boolean(result?.muted);
    volumeState.ready = true;
    volumeState.error = null;
    if (serial === sliderSerial) {
      volumeState.level = actualLevel;
      volumeState.muted = actualMuted;
    }
    return result;
  } catch (error) {
    volumeState.error = error?.message || "无法调节系统音量";
    return null;
  }
}

export function previewVolume(level) {
  const next = clampLevel(level);
  volumeState.level = next;
  markEditing();
  if (sliderTimer) clearTimeout(sliderTimer);
  sliderTimer = setTimeout(() => {
    sliderTimer = null;
    commitVolume(next);
  }, 55);
}

export function flushVolume(level) {
  if (sliderTimer) {
    clearTimeout(sliderTimer);
    sliderTimer = null;
  }
  return commitVolume(level ?? volumeState.level);
}

function scheduleShortcutApply(delay = 260) {
  if (scheduledApply) clearTimeout(scheduledApply);
  scheduledApply = setTimeout(() => {
    scheduledApply = null;
    applyVolumeShortcuts();
  }, delay);
}

async function applyVolumeShortcuts() {
  const token = ++applyToken;
  volumeState.shortcutsPending = true;
  volumeState.shortcutError = "";

  const up = normalizeShortcut(settings.volumeUpShortcut);
  const down = normalizeShortcut(settings.volumeDownShortcut);
  if (up && down && up.toLowerCase() === down.toLowerCase()) {
    volumeState.shortcuts = [];
    volumeState.shortcutsPending = false;
    volumeState.shortcutError = "音量加和音量减不能使用同一组快捷键";
    return;
  }

  try {
    // Registration and the shortcut callback both live in Rust now, so the
    // shortcut still fires while the panel is closed and the HUD does not
    // depend on a WebView timer.
    const result = await setVolumeShortcuts({
      up: up || null,
      down: down || null,
      upLabel: formatAccelerator(settings.volumeUpShortcut),
      downLabel: formatAccelerator(settings.volumeDownShortcut),
    });
    if (token !== applyToken) return;
    volumeState.shortcuts = Array.isArray(result?.registered)
      ? result.registered
      : [];
    const errors = Array.isArray(result?.errors)
      ? result.errors.filter(Boolean)
      : [];
    volumeState.shortcutError = errors.join("；");
  } catch (error) {
    if (token !== applyToken) return;
    console.warn("[aura] failed to register volume shortcuts", error);
    volumeState.shortcuts = [];
    volumeState.shortcutError =
      error?.message || "音量快捷键注册失败，请换一组组合键";
  } finally {
    if (token === applyToken) volumeState.shortcutsPending = false;
  }
}

function handleVolumeEvent(event) {
  const data = event?.payload;
  if (!data) return;
  volumeState.ready = true;
  volumeState.error = null;
  if (sliderEditing) return;
  volumeState.level = clampLevel(data.level);
  volumeState.muted = Boolean(data.muted);
}

export function resetVolumeShortcuts() {
  settings.volumeUpShortcut = DEFAULT_SETTINGS.volumeUpShortcut;
  settings.volumeDownShortcut = DEFAULT_SETTINGS.volumeDownShortcut;
}

export async function initVolumeControls() {
  if (!isTauri()) return null;
  if (!initialized) {
    initialized = true;
    shortcutWatch = watch(
      () => [settings.volumeUpShortcut, settings.volumeDownShortcut],
      () => scheduleShortcutApply(),
    );
    scheduleShortcutApply(0);
    try {
      volumeUnlisten = await listenAppEvent(
        "aura://volume-changed",
        handleVolumeEvent,
      );
    } catch (error) {
      console.warn("[aura] volume event listener unavailable", error);
    }
    return refreshVolume({ quiet: true });
  }
  return refreshVolume({ quiet: true });
}

export function disposeVolumeControls() {
  applyToken += 1;
  if (shortcutWatch) {
    shortcutWatch();
    shortcutWatch = null;
  }
  if (volumeUnlisten) {
    volumeUnlisten();
    volumeUnlisten = null;
  }
  if (scheduledApply) {
    clearTimeout(scheduledApply);
    scheduledApply = null;
  }
  if (sliderTimer) {
    clearTimeout(sliderTimer);
    sliderTimer = null;
  }
  if (editingTimer) {
    clearTimeout(editingTimer);
    editingTimer = null;
  }
  sliderEditing = false;
  volumeState.shortcutsPending = false;
  initialized = false;
}
