<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import PanelView from "./components/PanelView.vue";
import MessagesWindow from "./components/MessagesWindow.vue";
import NotesWindow from "./components/NotesWindow.vue";
import { startClock, stopClock } from "./composables/useClock";
import {
  startBatteryPolling,
  stopBatteryPolling,
} from "./composables/useBattery";
import {
  applySettingsSnapshot,
  settings,
} from "./composables/useSettings";
import {
  disposeVolumeControls,
  initVolumeControls,
} from "./composables/useVolume";
import {
  closeMessagesWindow,
  closeNotesWindow,
  closePanelWindow,
  getMessagesRequest,
  getNotesRequest,
  getPanelRequest,
  isTauri,
  listenAppEvent,
} from "./lib/tauri";

const browserPreview = !isTauri();
const browserParams = browserPreview
  ? new URLSearchParams(window.location.search)
  : null;
const initialParams = new URLSearchParams(window.location.search);
const isMessagesWindow = browserPreview
  ? browserParams.has("messages")
  : getCurrentWindow().label === "messages";
const isNotesWindow = browserPreview
  ? browserParams.has("notes")
  : getCurrentWindow().label === "notes";

// Lazily created windows pass the requested pane in the URL, so the very
// first frame already shows the right tab (the backend request event is also
// replayed through get*Request on mount).
const tab = ref(
  isNotesWindow
    ? "notes"
    : isMessagesWindow
      ? "messages"
      : initialParams.get("tab") || "settings",
);
const messageId = ref(initialParams.get("messageId") || "");
const revision = ref(0);
const lastRevision = ref(0);

let themeMedia = null;
let themeListener = null;
const unlisteners = [];

function applyRequest(request) {
  if (!request || !request.revision) return;
  if (request.revision === lastRevision.value) return;
  lastRevision.value = request.revision;
  tab.value =
    request.tab ||
    (isNotesWindow ? "notes" : isMessagesWindow ? "messages" : "settings");
  messageId.value = request.messageId || "";
  revision.value += 1;
}

function hidePanel() {
  if (!isTauri()) return;
  if (isNotesWindow) closeNotesWindow();
  else if (isMessagesWindow) closeMessagesWindow();
  else closePanelWindow();
}

function handleKeydown(event) {
  if (event.key !== "Escape") return;
  if (document.querySelector(".el-overlay, .el-overlay-message-box")) return;
  if (document.querySelector('[data-aura-modal="true"]')) return;
  event.preventDefault();
  hidePanel();
}

const systemPrefersLight = ref(false);
const resolvedTheme = computed(() => {
  if (settings.panelTheme === "light") return "light";
  if (settings.panelTheme === "dark") return "dark";
  return systemPrefersLight.value ? "light" : "dark";
});

function applyPanelTheme() {
  const root = document.documentElement;
  root.classList.toggle("theme-light", resolvedTheme.value === "light");
  root.classList.toggle("theme-dark", resolvedTheme.value === "dark");
  root.dataset.auraTheme = resolvedTheme.value;
  // Keep the native Windows frame in the same skin as the pane. Windows 10
  // draws a light caption by default, which is the white strip that made the
  // settings/messages windows look detached from their dark interface.
  if (isTauri()) {
    try {
      getCurrentWindow()
        .setTheme(resolvedTheme.value)
        .catch(() => {});
    } catch {
      // Older runtimes may not expose setTheme; the config theme still applies.
    }
  }
}

watch(resolvedTheme, applyPanelTheme, { immediate: true });

onMounted(async () => {
  startClock();
  startBatteryPolling();
  initVolumeControls();

  try {
    themeMedia = window.matchMedia("(prefers-color-scheme: light)");
    systemPrefersLight.value = themeMedia.matches;
    themeListener = (event) => {
      systemPrefersLight.value = event.matches;
    };
    themeMedia.addEventListener("change", themeListener);
  } catch {
    systemPrefersLight.value = false;
  }
  applyPanelTheme();

  unlisteners.push(
    await listenAppEvent(
      isNotesWindow
        ? "aura://notes-request"
        : isMessagesWindow
          ? "aura://messages-request"
          : "aura://panel-request",
      (event) => {
        applyRequest(event.payload);
      },
    ),
    await listenAppEvent("aura://settings-changed", (event) => {
      applySettingsSnapshot(event.payload);
    }),
    await listenAppEvent(
      isNotesWindow
        ? "aura://notes-closed"
        : isMessagesWindow
          ? "aura://messages-closed"
          : "aura://panel-closed",
      () => {},
    ),
  );

  try {
    const request = isNotesWindow
      ? await getNotesRequest()
      : isMessagesWindow
        ? await getMessagesRequest()
        : await getPanelRequest();
    applyRequest(request);
  } catch {
    // The Rust state is optional; a pending event will open the window.
  }

  window.addEventListener("keydown", handleKeydown);
});

onBeforeUnmount(() => {
  unlisteners.forEach((unlisten) => {
    if (typeof unlisten === "function") unlisten();
  });
  if (themeMedia && themeListener) {
    themeMedia.removeEventListener?.("change", themeListener);
  }
  stopClock();
  stopBatteryPolling();
  disposeVolumeControls();
  window.removeEventListener("keydown", handleKeydown);
});
</script>

<template>
  <div class="panel-app">
    <div class="panel-window">
      <NotesWindow v-if="isNotesWindow" :key="revision" />
      <MessagesWindow
        v-else-if="isMessagesWindow"
        :key="revision"
        :initial-message-id="messageId"
      />
      <PanelView v-else :key="revision" :initial-tab="tab" />
    </div>
  </div>
</template>

<style scoped>
.panel-app {
  width: 100%;
  height: 100%;
  padding: 0;
  background: #08080d;
}

.panel-window {
  position: relative;
  width: 100%;
  height: 100%;
  overflow: hidden;
  background:
    radial-gradient(120% 140% at 50% -30%, rgba(67, 66, 104, 0.27), transparent 52%),
    linear-gradient(152deg, #14141e 0%, #08080d 58%, #0c0b12 100%);
}

.panel-window::before {
  content: "";
  position: absolute;
  inset: 0;
  z-index: 1;
  pointer-events: none;
  background:
    radial-gradient(85% 90% at 10% -20%, rgba(138, 167, 255, 0.12), transparent 50%),
    radial-gradient(70% 90% at 100% 0%, rgba(187, 162, 255, 0.065), transparent 54%);
}

.panel-window :deep(.panel-view) {
  position: relative;
  z-index: 2;
}
</style>
