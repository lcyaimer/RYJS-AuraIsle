import { computed, reactive, ref } from "vue";
import {
  createReminder,
  deleteReminder,
  dismissReminder,
  isTauri,
  listReminders,
  listenAppEvent,
  setReminderAudioEnabled,
  setReminderEnabled,
  snoozeReminder,
  updateReminder,
} from "../lib/tauri";

export const reminderState = reactive({
  items: [],
  activeAlertId: null,
  alertStartedAt: null,
  alertOccurrenceAt: null,
  activeAlertMissed: false,
  serverNow: Date.now(),
  encrypted: false,
  storagePath: "",
  storageError: null,
  loading: false,
  ready: false,
  error: null,
  lastLoadedAt: 0,
  lastAlert: null,
});

export const reminderNow = ref(Date.now());

let initialized = false;
let initializing = null;
const unlisteners = [];
let tickTimer = null;
let pollTimer = null;
let refreshSerial = 0;

function applySnapshot(snapshot) {
  if (!snapshot || !Array.isArray(snapshot.items)) return;
  reminderState.items = snapshot.items;
  reminderState.activeAlertId = snapshot.activeAlertId || null;
  reminderState.alertStartedAt = snapshot.alertStartedAt || null;
  reminderState.alertOccurrenceAt = snapshot.alertOccurrenceAt || null;
  reminderState.activeAlertMissed = Boolean(snapshot.activeAlertMissed);
  reminderState.serverNow = Number(snapshot.serverNow) || Date.now();
  reminderState.encrypted = Boolean(snapshot.encrypted);
  reminderState.storagePath = snapshot.storagePath || "";
  reminderState.storageError = snapshot.storageError || null;
  reminderState.lastLoadedAt = Date.now();
  reminderState.ready = true;
  reminderState.error = null;
}

export async function refreshReminders({ silent = false } = {}) {
  const serial = ++refreshSerial;
  if (!silent) reminderState.loading = true;
  try {
    const snapshot = await listReminders();
    if (serial !== refreshSerial) return null;
    applySnapshot(snapshot);
    return snapshot;
  } catch (error) {
    if (serial !== refreshSerial) return null;
    reminderState.error = String(error?.message || error || "读取提醒失败");
    return null;
  } finally {
    if (serial === refreshSerial) reminderState.loading = false;
  }
}

function ensureTimers() {
  if (!tickTimer) {
    tickTimer = setInterval(() => {
      reminderNow.value = Date.now();
    }, 500);
  }
  if (!pollTimer) {
    pollTimer = setInterval(() => {
      refreshReminders({ silent: true });
    }, 20_000);
  }
}

export function initReminders() {
  if (initialized) {
    refreshReminders({ silent: true });
    return Promise.resolve();
  }
  if (initializing) return initializing;
  initializing = (async () => {
    initialized = true;
    ensureTimers();
    const changes = await listenAppEvent("aura://reminders-changed", () => {
      refreshReminders({ silent: true });
    });
    const alert = await listenAppEvent("aura://reminder-alert", (event) => {
      reminderState.lastAlert = event.payload || null;
      refreshReminders({ silent: true });
    });
    unlisteners.push(changes, alert);
    await refreshReminders();
  })();
  return initializing;
}

export function disposeReminders() {
  unlisteners.splice(0).forEach((unlisten) => {
    if (typeof unlisten === "function") unlisten();
  });
  if (tickTimer) clearInterval(tickTimer);
  if (pollTimer) clearInterval(pollTimer);
  tickTimer = null;
  pollTimer = null;
  initialized = false;
  initializing = null;
}

export const activeAlertReminder = computed(
  () =>
    reminderState.items.find(
      (item) => item.id === reminderState.activeAlertId,
    ) || null,
);

function handledToday(item) {
  return (
    item.lastFiredAt != null &&
    item.todayAt != null &&
    item.lastFiredAt >= item.todayAt &&
    item.status !== "ringing" &&
    item.status !== "snoozed"
  );
}

export const todayReminders = computed(() =>
  reminderState.items
    .filter((item) => item.todayAt != null)
    .slice()
    .sort((left, right) => (left.todayAt || 0) - (right.todayAt || 0)),
);

export const todayPendingReminders = computed(() =>
  todayReminders.value.filter(
    (item) =>
      item.enabled &&
      !item.completed &&
      item.status !== "off" &&
      !handledToday(item),
  ),
);

export const todayPendingCount = computed(
  () => todayPendingReminders.value.length,
);

export const nextTodayReminder = computed(() => {
  const alert = ringingAlert.value;
  if (alert) return alert;
  // A missed reminder is acknowledged in the sub island; it must not keep
  // advertising its original (already past) time on the compact island.
  if (reminderState.activeAlertMissed) return null;
  const now = reminderNow.value;
  return (
    todayPendingReminders.value.find(
      (item) => (item.todayAt || 0) >= now - 60_000 || item.status === "running",
    ) ||
    todayPendingReminders.value[0] ||
    null
  );
});

export const runningCountdowns = computed(() =>
  reminderState.items
    .filter(
      (item) =>
        item.kind === "countdown" &&
        item.enabled &&
        !item.completed &&
        item.status === "running" &&
        item.endsAt,
    )
    .slice()
    .sort((left, right) => left.endsAt - right.endsAt),
);

export const primaryCountdown = computed(
  () => runningCountdowns.value[0] || null,
);

export const nextUpcomingReminder = computed(() => {
  const now = reminderNow.value;
  return (
    reminderState.items
      .filter(
        (item) =>
          item.enabled &&
          !item.completed &&
          item.status !== "off" &&
          (item.status === "running" ||
            (item.nextFireAt || 0) >= now),
      )
      .slice()
      .sort(
        (left, right) =>
          (left.nextFireAt || left.endsAt || 0) -
          (right.nextFireAt || right.endsAt || 0),
      )[0] || null
  );
});

export const ringingAlert = computed(() =>
  reminderState.activeAlertMissed ? null : activeAlertReminder.value,
);

export function findReminder(id) {
  return reminderState.items.find((item) => item.id === id) || null;
}

export async function createReminderAndRefresh(input) {
  const snapshot = await createReminder(input);
  applySnapshot(snapshot);
  return snapshot;
}

export async function updateReminderAndRefresh(id, input) {
  const snapshot = await updateReminder(id, input);
  applySnapshot(snapshot);
  return snapshot;
}

export async function deleteReminderAndRefresh(id) {
  const snapshot = await deleteReminder(id);
  applySnapshot(snapshot);
  return snapshot;
}

export async function setReminderEnabledAndRefresh(id, enabled) {
  const snapshot = await setReminderEnabled(id, enabled);
  applySnapshot(snapshot);
  return snapshot;
}

export async function snoozeReminderAndRefresh(id) {
  const snapshot = await snoozeReminder(id);
  applySnapshot(snapshot);
  return snapshot;
}

export async function dismissReminderAndRefresh(id) {
  const snapshot = await dismissReminder(id);
  applySnapshot(snapshot);
  return snapshot;
}

export async function syncReminderAudioSetting(enabled) {
  if (!isTauri()) return Boolean(enabled);
  try {
    return await setReminderAudioEnabled(enabled);
  } catch {
    return Boolean(enabled);
  }
}
