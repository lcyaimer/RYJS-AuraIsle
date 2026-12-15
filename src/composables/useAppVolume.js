import { reactive, watch } from "vue";
import { getAppVolume, isTauri, setAppMuted, setAppVolume } from "../lib/tauri";
import { mediaState } from "./useMedia";

// Per-app mixer state for the app that currently owns the SMTC session.
// Windows groups the mixer slider by process image name, so a browser owns
// one group even when several of its processes are producing audio.
export const appVolumeState = reactive({
  appId: "",
  appName: "",
  level: 0,
  muted: false,
  found: false,
  sessions: 0,
  ready: false,
  loading: false,
  error: null,
});

let initialized = false;
let stopWatch = null;
let refreshTimer = null;
let retryTimer = null;
let refreshToken = 0;
let writeTimer = null;
let writeToken = 0;
let editingTimer = null;
let editing = false;

function clampLevel(value) {
  const number = Number(value);
  if (!Number.isFinite(number)) return 0;
  return Math.max(0, Math.min(100, Math.round(number)));
}

function markEditing() {
  editing = true;
  if (editingTimer) clearTimeout(editingTimer);
  editingTimer = setTimeout(() => {
    editing = false;
    editingTimer = null;
  }, 600);
}

function applyResult(result, fallback, { preserveLevel = false } = {}) {
  if (!result) return;
  appVolumeState.appId = result.appId || fallback.appId;
  appVolumeState.appName = result.appName || fallback.appName;
  appVolumeState.found = Boolean(result.found);
  appVolumeState.sessions = Math.max(0, Number(result.sessions) || 0);
  if (!preserveLevel) {
    appVolumeState.level = clampLevel(result.level);
    appVolumeState.muted = Boolean(result.muted);
  }
  appVolumeState.ready = true;
  appVolumeState.error = null;
}

export function resetAppVolume() {
  appVolumeState.appId = "";
  appVolumeState.appName = "";
  appVolumeState.level = 0;
  appVolumeState.muted = false;
  appVolumeState.found = false;
  appVolumeState.sessions = 0;
  appVolumeState.ready = false;
  appVolumeState.loading = false;
  appVolumeState.error = null;
}

export async function refreshAppVolume(options = {}) {
  if (!isTauri()) return null;
  if (!mediaState.available || !mediaState.appId) {
    resetAppVolume();
    return null;
  }

  const appId = mediaState.appId;
  const appName = mediaState.appName || "";
  const token = ++refreshToken;
  if (!options.quiet) appVolumeState.loading = true;

  try {
    const result = await getAppVolume(appId, appName);
    if (token !== refreshToken || mediaState.appId !== appId) return null;
    applyResult(result, { appId, appName }, { preserveLevel: editing });
    if (!result?.found && !options.retried) {
      // The audio session can appear a moment after SMTC starts reporting a
      // new track; one quiet retry avoids a permanently disabled slider.
      if (retryTimer) clearTimeout(retryTimer);
      retryTimer = setTimeout(() => {
        retryTimer = null;
        refreshAppVolume({ quiet: true, retried: true });
      }, 900);
    }
    return result;
  } catch (error) {
    if (token !== refreshToken) return null;
    appVolumeState.error = error?.message || "无法读取应用音量";
    appVolumeState.found = false;
    appVolumeState.ready = true;
    return null;
  } finally {
    if (token === refreshToken) appVolumeState.loading = false;
  }
}

function scheduleRefresh(delay = 0) {
  if (refreshTimer) clearTimeout(refreshTimer);
  refreshTimer = setTimeout(() => {
    refreshTimer = null;
    refreshAppVolume({ quiet: true });
  }, delay);
}

export async function commitAppVolume(level) {
  if (!isTauri() || !mediaState.available || !mediaState.appId) return null;
  const next = clampLevel(level);
  const appId = mediaState.appId;
  const appName = mediaState.appName || "";
  appVolumeState.level = next;
  markEditing();

  const token = ++writeToken;
  try {
    const result = await setAppVolume(appId, appName, next);
    if (token !== writeToken || mediaState.appId !== appId) return null;
    applyResult(result, { appId, appName });
    return result;
  } catch (error) {
    if (token !== writeToken) return null;
    appVolumeState.error = error?.message || "无法调节应用音量";
    return null;
  }
}

export function previewAppVolume(level) {
  const next = clampLevel(level);
  appVolumeState.level = next;
  markEditing();
  if (writeTimer) clearTimeout(writeTimer);
  writeTimer = setTimeout(() => {
    writeTimer = null;
    commitAppVolume(next);
  }, 55);
}

export function flushAppVolume(level) {
  if (writeTimer) {
    clearTimeout(writeTimer);
    writeTimer = null;
  }
  return commitAppVolume(level ?? appVolumeState.level);
}

export async function toggleAppMute() {
  if (
    !isTauri() ||
    !mediaState.available ||
    !mediaState.appId ||
    !appVolumeState.found
  ) {
    return null;
  }
  const appId = mediaState.appId;
  const appName = mediaState.appName || "";
  const next = !appVolumeState.muted;
  appVolumeState.muted = next;
  markEditing();

  const token = ++writeToken;
  try {
    const result = await setAppMuted(appId, appName, next);
    if (token !== writeToken || mediaState.appId !== appId) return null;
    applyResult(result, { appId, appName });
    return result;
  } catch (error) {
    if (token !== writeToken) return null;
    appVolumeState.error = error?.message || "无法切换应用静音";
    return null;
  }
}

export function initAppVolumeControls() {
  if (!isTauri()) return null;
  if (!initialized) {
    initialized = true;
    stopWatch = watch(
      () => [mediaState.available, mediaState.appId, mediaState.playing],
      () => scheduleRefresh(160),
    );
  }
  return refreshAppVolume({ quiet: true });
}

export function disposeAppVolumeControls() {
  refreshToken += 1;
  writeToken += 1;
  initialized = false;
  if (stopWatch) {
    stopWatch();
    stopWatch = null;
  }
  if (refreshTimer) {
    clearTimeout(refreshTimer);
    refreshTimer = null;
  }
  if (retryTimer) {
    clearTimeout(retryTimer);
    retryTimer = null;
  }
  if (writeTimer) {
    clearTimeout(writeTimer);
    writeTimer = null;
  }
  if (editingTimer) {
    clearTimeout(editingTimer);
    editingTimer = null;
  }
  editing = false;
}
