import { invoke, isTauri } from "@tauri-apps/api/core";
import { fetch as tauriFetch } from "@tauri-apps/plugin-http";

export { isTauri };

const noop = () => {};

export async function syncIslandLayout() {
  if (!isTauri()) return null;
  try {
    return await invoke("sync_island_layout");
  } catch (error) {
    console.warn("[aura] sync_island_layout failed", error);
    return null;
  }
}

export async function setIslandHovering(hovering) {
  if (!isTauri()) return;
  try {
    await invoke("set_island_hovering", { hovering: Boolean(hovering) });
  } catch (error) {
    console.warn("[aura] set_island_hovering failed", error);
  }
}

export async function restoreIslandPlacement(mode, x, y) {
  if (!isTauri()) return null;
  return invoke("restore_island_placement", { mode, x, y });
}

export async function qqFetchJson(url, options = {}) {
  if (!isTauri()) throw new Error("QQ 歌词仅在桌面应用中可用");
  const method = String(options.method || "GET").toUpperCase();
  const body =
    options.body === undefined || options.body === null
      ? null
      : String(options.body);
  const text = await invoke("qq_fetch", { url, method, body });
  return JSON.parse(text);
}

export async function getPanelExpandDirection(height) {
  if (!isTauri()) return null;
  return invoke("panel_expand_direction", { height });
}

export async function applyIslandPlacement(mode, x, y, animate = true, snap = false) {
  if (!isTauri()) return null;
  return invoke("apply_island_placement", { mode, x, y, animate, snap });
}

export async function openPanelWindow(tab = "messages", messageId = "") {
  if (!isTauri()) return;
  try {
    await invoke("open_panel_window", { tab, messageId });
  } catch (error) {
    console.warn("[aura] open_panel_window failed", error);
  }
}

export async function togglePanelWindow(tab = "messages", messageId = "") {
  if (!isTauri()) return false;
  try {
    return await invoke("toggle_panel_window", { tab, messageId });
  } catch (error) {
    console.warn("[aura] toggle_panel_window failed", error);
    return false;
  }
}

export async function openMessagesWindow(messageId = "") {
  if (!isTauri()) return;
  try {
    await invoke("open_messages_window", { messageId });
  } catch (error) {
    console.warn("[aura] open_messages_window failed", error);
  }
}

export async function closeMessagesWindow() {
  if (!isTauri()) return;
  try {
    await invoke("close_messages_window");
  } catch (error) {
    console.warn("[aura] close_messages_window failed", error);
  }
}

export async function openNotesWindow() {
  if (!isTauri()) return;
  try {
    await invoke("open_notes_window");
  } catch (error) {
    console.warn("[aura] open_notes_window failed", error);
  }
}

export async function closeNotesWindow() {
  if (!isTauri()) return;
  try {
    await invoke("close_notes_window");
  } catch (error) {
    console.warn("[aura] close_notes_window failed", error);
  }
}

export async function closePanelWindow() {
  if (!isTauri()) return;
  try {
    await invoke("close_panel_window");
  } catch (error) {
    console.warn("[aura] close_panel_window failed", error);
  }
}

export async function getPanelRequest() {
  if (!isTauri()) return null;
  try {
    return await invoke("get_panel_request");
  } catch {
    return null;
  }
}

export async function getMessagesRequest() {
  if (!isTauri()) return null;
  try {
    return await invoke("get_messages_request");
  } catch {
    return null;
  }
}

export async function getNotesRequest() {
  if (!isTauri()) return null;
  try {
    return await invoke("get_notes_request");
  } catch {
    return null;
  }
}

export async function panelWindowIsOpen() {
  if (!isTauri()) return false;
  try {
    return await invoke("panel_window_is_open");
  } catch {
    return false;
  }
}

export async function messagesWindowIsOpen() {
  if (!isTauri()) return false;
  try {
    return await invoke("messages_window_is_open");
  } catch {
    return false;
  }
}

export async function notesWindowIsOpen() {
  if (!isTauri()) return false;
  try {
    return await invoke("notes_window_is_open");
  } catch {
    return false;
  }
}

export async function panelWindowIsFocused() {
  if (!isTauri()) return false;
  try {
    return await invoke("panel_window_is_focused");
  } catch {
    return false;
  }
}

export async function getMediaState() {
  if (!isTauri()) return null;
  try {
    return await invoke("get_media_state");
  } catch {
    return null;
  }
}

export async function getActiveWindow() {
  if (!isTauri()) return { title: "" };
  try {
    return await invoke("get_active_window");
  } catch {
    return { title: "" };
  }
}

export async function mediaAction(action) {
  if (!isTauri()) return;
  await invoke("media_action", { action });
}

export async function mediaSeek(positionMs, durationMs = 0) {
  if (!isTauri()) return;
  await invoke("media_seek", {
    positionMs: Math.max(0, Math.round(Number(positionMs) || 0)),
    durationMs: Math.max(0, Math.round(Number(durationMs) || 0)),
  });
}

export async function readKugouLyrics(title, artist, durationMs = 0) {
  if (!isTauri()) return null;
  try {
    return await invoke("read_kugou_lyrics", {
      title: String(title || ""),
      artist: String(artist || ""),
      durationMs: Math.max(0, Math.round(Number(durationMs) || 0)),
    });
  } catch (error) {
    console.warn("[aura] read_kugou_lyrics failed", error);
    return null;
  }
}

export async function dragIsland() {
  if (!isTauri()) throw new Error("仅桌面环境支持拖动超级岛");
  return invoke("drag_island");
}

export async function islandContainsCursor() {
  if (!isTauri()) return null;
  try {
    return await invoke("island_contains_cursor");
  } catch {
    return null;
  }
}

export async function showSubIsland(
  payload,
  { width = 86, alignBottom = false, durationMs = 2400 } = {},
) {
  if (!isTauri()) return;
  return invoke("show_sub_island", {
    payload,
    width,
    alignBottom,
    durationMs,
  });
}

export async function setSubIslandAlign(alignBottom) {
  if (!isTauri()) return;
  try {
    await invoke("set_sub_island_align", {
      alignBottom: Boolean(alignBottom),
    });
  } catch (error) {
    console.warn("[aura] set_sub_island_align failed", error);
  }
}

export async function hideSubIsland() {
  if (!isTauri()) return;
  try {
    await invoke("hide_sub_island");
  } catch (error) {
    console.warn("[aura] hide_sub_island failed", error);
  }
}

export async function suspendSubIsland() {
  if (!isTauri()) return;
  try {
    await invoke("suspend_sub_island");
  } catch (error) {
    console.warn("[aura] suspend_sub_island failed", error);
  }
}

export async function resumeSubIsland() {
  if (!isTauri()) return;
  try {
    await invoke("resume_sub_island");
  } catch (error) {
    console.warn("[aura] resume_sub_island failed", error);
  }
}

export async function getSubIslandState() {
  if (!isTauri()) return null;
  return invoke("get_sub_island_state");
}

export async function showIsland(focus = false) {
  if (!isTauri()) return;
  try {
    await invoke("show_island", { focus });
  } catch (error) {
    console.warn("[aura] show_island failed", error);
  }
}

export async function hideIsland() {
  if (!isTauri()) return;
  try {
    await invoke("hide_island");
  } catch (error) {
    console.warn("[aura] hide_island failed", error);
  }
}

export async function quitApp() {
  if (!isTauri()) return;
  try {
    await invoke("quit_app");
  } catch (error) {
    console.warn("[aura] quit_app failed", error);
  }
}

export async function getDeviceBatteries() {
  if (!isTauri()) throw new Error("仅桌面环境可读取系统外设电量");
  return invoke("device_batteries");
}

export async function getHidBatteries(options = {}) {
  if (!isTauri()) return [];
  return invoke("hid_batteries", { force: Boolean(options.force) });
}

export async function getSystemVolume() {
  if (!isTauri()) throw new Error("仅桌面环境可读取系统音量");
  return invoke("get_system_volume");
}

export async function setSystemVolume(level) {
  if (!isTauri()) throw new Error("仅桌面环境可调节系统音量");
  return invoke("set_system_volume", { level: Math.max(0, Math.min(100, Math.round(Number(level) || 0))) });
}

export async function adjustSystemVolume(delta) {
  if (!isTauri()) throw new Error("仅桌面环境可调节系统音量");
  return invoke("adjust_system_volume", { delta: Math.round(Number(delta) || 0) });
}

export async function getAppVolume(appId, appName) {
  if (!isTauri()) return null;
  return invoke("get_app_volume", {
    appId: String(appId || ""),
    appName: String(appName || ""),
  });
}

export async function setAppVolume(appId, appName, level) {
  if (!isTauri()) return null;
  return invoke("set_app_volume", {
    appId: String(appId || ""),
    appName: String(appName || ""),
    level: Math.max(0, Math.min(100, Math.round(Number(level) || 0))),
  });
}

export async function setAppMuted(appId, appName, muted) {
  if (!isTauri()) return null;
  return invoke("set_app_muted", {
    appId: String(appId || ""),
    appName: String(appName || ""),
    muted: Boolean(muted),
  });
}

export async function listReminders() {
  if (!isTauri()) {
    return {
      items: [],
      activeAlertId: null,
      alertStartedAt: null,
      alertOccurrenceAt: null,
      serverNow: Date.now(),
      encrypted: false,
      storagePath: "",
      storageError: null,
    };
  }
  return invoke("list_reminders");
}

export async function createReminder(input) {
  if (!isTauri()) throw new Error("提醒仅在桌面应用中可用");
  return invoke("create_reminder", { input });
}

export async function updateReminder(id, input) {
  if (!isTauri()) throw new Error("提醒仅在桌面应用中可用");
  return invoke("update_reminder", { id, input });
}

export async function deleteReminder(id) {
  if (!isTauri()) throw new Error("提醒仅在桌面应用中可用");
  return invoke("delete_reminder", { id });
}

export async function setReminderEnabled(id, enabled) {
  if (!isTauri()) throw new Error("提醒仅在桌面应用中可用");
  return invoke("set_reminder_enabled", { id, enabled: Boolean(enabled) });
}

export async function snoozeReminder(id) {
  if (!isTauri()) throw new Error("提醒仅在桌面应用中可用");
  return invoke("snooze_reminder", { id });
}

export async function dismissReminder(id) {
  if (!isTauri()) throw new Error("提醒仅在桌面应用中可用");
  return invoke("dismiss_reminder", { id });
}

export async function setReminderAudioEnabled(enabled) {
  if (!isTauri()) return Boolean(enabled);
  return invoke("set_reminder_audio_enabled", { enabled: Boolean(enabled) });
}

export async function listNotes() {
  if (!isTauri()) {
    return {
      items: [],
      serverNow: Date.now(),
      encrypted: false,
      storagePath: "",
      storageError: null,
    };
  }
  return invoke("list_notes");
}

export async function createNote(input) {
  if (!isTauri()) throw new Error("记事本仅在桌面应用中可用");
  return invoke("create_note", { input });
}

export async function updateNote(id, input) {
  if (!isTauri()) throw new Error("记事本仅在桌面应用中可用");
  return invoke("update_note", { id, input });
}

export async function deleteNote(id) {
  if (!isTauri()) throw new Error("记事本仅在桌面应用中可用");
  return invoke("delete_note", { id });
}

export async function setVolumeShortcuts({
  up = null,
  down = null,
  upLabel = "",
  downLabel = "",
} = {}) {
  if (!isTauri()) return { registered: [], errors: [] };
  return invoke("set_volume_shortcuts", {
    up,
    down,
    upLabel,
    downLabel,
  });
}

export async function getRuntimeInfo() {
  if (!isTauri()) {
    return { version: "dev", os: navigator.platform || "browser", arch: "" };
  }
  try {
    return await invoke("runtime_info");
  } catch {
    return { version: "0.3.2", os: "windows", arch: "" };
  }
}

export function httpFetch(input, init) {
  if (!isTauri()) return fetch(input, init);
  const value = typeof input === "string" ? input : String(input?.url || input);
  // Bundled/same-origin assets must go through the WebView. Relative URLs
  // cannot be resolved by the native HTTP client.
  if (value.startsWith("/") || value.startsWith("./") || value.startsWith("../")) {
    return fetch(input, init);
  }
  return tauriFetch(input, init);
}

export async function fetchJson(url, options = {}) {
  const { timeout = 15000, headers, ...rest } = options;
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeout);
  try {
    const response = await httpFetch(url, {
      ...rest,
      signal: controller.signal,
      headers: {
        Accept: "application/json",
        ...headers,
      },
    });
    if (!response.ok) {
      throw new Error(`请求失败 (HTTP ${response.status})`);
    }
    const text = await response.text();
    try {
      return JSON.parse(text);
    } catch {
      throw new Error("接口返回的不是有效 JSON");
    }
  } catch (error) {
    if (error?.name === "AbortError") {
      throw new Error("请求超时，请检查网络或接口地址");
    }
    throw error;
  } finally {
    clearTimeout(timer);
  }
}

export async function fetchText(url, options = {}) {
  const { timeout = 15000, headers, ...rest } = options;
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeout);
  try {
    const response = await httpFetch(url, {
      ...rest,
      signal: controller.signal,
      headers: {
        Accept: "text/html,application/xhtml+xml",
        ...headers,
      },
    });
    if (!response.ok) {
      throw new Error(`请求失败 (HTTP ${response.status})`);
    }
    return await response.text();
  } catch (error) {
    if (error?.name === "AbortError") {
      throw new Error("请求超时，请检查网络或接口地址");
    }
    throw error;
  } finally {
    clearTimeout(timer);
  }
}

export async function listenAppEvent(event, handler) {
  if (!isTauri()) return noop;
  try {
    const { listen } = await import("@tauri-apps/api/event");
    return await listen(event, handler);
  } catch (error) {
    console.warn(`[aura] failed to listen ${event}`, error);
    return noop;
  }
}

export async function emitAppEvent(event, payload) {
  if (!isTauri()) return;
  try {
    const { emit } = await import("@tauri-apps/api/event");
    await emit(event, payload);
  } catch (error) {
    console.warn(`[aura] failed to emit ${event}`, error);
  }
}

export async function setAutoStart(enabled) {
  if (!isTauri()) throw new Error("仅桌面环境支持开机启动");
  const mod = await import("@tauri-apps/plugin-autostart");
  if (enabled) await mod.enable();
  else await mod.disable();
  return enabled;
}

export async function isAutoStartEnabled() {
  if (!isTauri()) return false;
  try {
    const mod = await import("@tauri-apps/plugin-autostart");
    return await mod.isEnabled();
  } catch {
    return false;
  }
}

// Bring the OS login item in line with the saved preference. This runs on the
// first packaged launch so a fresh profile with the default-on setting actually
// registers. Returns false when the OS call failed, letting the caller retry
// on the next launch instead of marking the one-time sync as done.
export async function syncAutoStart(enabled) {
  if (!isTauri()) return false;
  try {
    const mod = await import("@tauri-apps/plugin-autostart");
    const current = await mod.isEnabled();
    if (Boolean(enabled) !== current) {
      if (enabled) await mod.enable();
      else await mod.disable();
    }
    return true;
  } catch (error) {
    console.warn("[aura] sync autostart failed", error);
    return false;
  }
}
