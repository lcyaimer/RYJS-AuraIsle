<script setup>
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
} from "vue";
import IdleView from "./components/IdleView.vue";
import HoverView from "./components/HoverView.vue";
import IslandAura from "./components/IslandAura.vue";
import { stopClock, startClock } from "./composables/useClock";
import {
  initReminders,
  disposeReminders,
  syncReminderAudioSetting,
} from "./composables/useReminders";
import {
  startBatteryPolling,
  stopBatteryPolling,
} from "./composables/useBattery";
import {
  applySettingsSnapshot,
  settings,
} from "./composables/useSettings";
import { initVolumeControls } from "./composables/useVolume";
import { initMedia, disposeMedia } from "./composables/useMedia";
import {
  disposeActiveWindow,
  initActiveWindow,
} from "./composables/useActiveWindow";
import {
  disposeAudioLevel,
  initAudioLevel,
} from "./composables/useAudioLevel";
import { islandPalette } from "./lib/color";
import {
  applyIslandPlacement,
  dragIsland,
  hideSubIsland,
  islandContainsCursor,
  isTauri,
  listenAppEvent,
  messagesWindowIsOpen,
  notesWindowIsOpen,
  openMessagesWindow,
  openNotesWindow,
  openPanelWindow,
  panelWindowIsOpen,
  restoreIslandPlacement,
  setIslandHovering,
  setSubIslandAlign,
  showIsland,
  suspendSubIsland,
  resumeSubIsland,
  syncAutoStart,
  syncIslandLayout,
} from "./lib/tauri";

const tauriEnv = isTauri();
const HORIZONTAL_WIDTH = 300;
const HORIZONTAL_HEIGHT = 36;
const HOVER_WIDTH = 600;
const HOVER_HEIGHT = 156;
const HOVER_OPEN_DELAY_MS = 110;
const UNFOLD_MS = 320;
const UNFOLD_CONTENT_MS = 180;
const PLACEMENT_STORAGE_KEY = "aura-isle-placement";
const LEGACY_DOCK_STORAGE_KEY = "aura-isle-dock";
const AUTO_START_SYNC_KEY = "aura.autostart.synced.v1";
const VALID_MODES = new Set(["free", "top", "bottom"]);

function readStoredPlacement() {
  try {
    const parsed = JSON.parse(localStorage.getItem(PLACEMENT_STORAGE_KEY));
    if (
      parsed &&
      Number.isFinite(parsed.x) &&
      Number.isFinite(parsed.y)
    ) {
      // Older versions turned the island into a 36 × 300 strip near the side
      // edges. Those placements now open as a normal horizontal capsule at the
      // remembered coordinates.
      const mode = parsed.mode === "left" || parsed.mode === "right"
        ? "free"
        : parsed.mode;
      if (VALID_MODES.has(mode)) {
        return { mode, x: parsed.x, y: parsed.y };
      }
    }
    const legacy = localStorage.getItem(LEGACY_DOCK_STORAGE_KEY);
    if (legacy === "bottom") return { mode: "bottom", x: 0, y: 0 };
  } catch {
    // Fall through to the default placement.
  }
  return { mode: "top", x: 0, y: 0 };
}

// The native window is already the size of the hover card. Until the first
// placement reply arrives, assume the pill sits where its mode would put it;
// the real offset comes back with every placement result.
function defaultPillOffset(mode) {
  const x = (HOVER_WIDTH - HORIZONTAL_WIDTH) / 2;
  // The card window is anchored around the pill. Free islands expand downward
  // unless the native side has flipped the window because it is near the
  // bottom edge, in which case the first placement reply supplies y = 120.
  if (mode === "bottom") return { x, y: HOVER_HEIGHT - HORIZONTAL_HEIGHT };
  return { x, y: 0 };
}

const storedPlacement = readStoredPlacement();
const islandMode = ref(storedPlacement.mode);
const islandX = ref(storedPlacement.x);
const islandY = ref(storedPlacement.y);
const pillOffset = ref(defaultPillOffset(storedPlacement.mode));
// "" | "settle" | "snap": while the native window slides after a drop, the
// pill's offset inside it slides in lockstep so the island does not jump.
const landing = ref("");
const isDragging = ref(false);
const hoverOpen = ref(false);
const hoverFace = ref(false);
// The shell grows from the 300 × 36 pill rect to the full 600 × 156 window, so
// the card unfolds from the capsule without the native window ever moving.
const unfoldOpen = ref(false);
const hoverOpening = ref(false);
const hoverClosing = ref(false);
const instantCollapse = ref(false);
const panelOpen = ref(false);
const panelFocused = ref(false);
const panelOpening = ref(false);
const snapPulse = ref(false);
const effectActive = ref(false);
const effectSerial = ref(0);

let dragPointerId = null;
let dragStart = null;
let dragInFlight = false;
let dragSuppressClick = false;
let dragReleaseTimer = null;
let hoverToken = 0;
let hoverLeaveTimer = null;
let hoverOpenTimer = null;
let hoverWatchTimer = null;
let hoverWatchBusy = false;
// The native window covers the whole desktop, so DOM pointerenter/leave on a
// fixed window is not reliable when the island moves. Poll the real pill rect
// while compact; the hover card itself still uses pointerleave + the watchdog.
let compactWatchTimer = null;
let hoverBlockedUntil = 0;
let snapTimer = null;
let effectTimer = null;
const trayUnlisteners = [];

const compactHidden = computed(
  () => hoverOpen.value && (hoverFace.value || hoverClosing.value),
);
const islandStyle = computed(() => islandPalette(settings.islandColor));
// The palette lives on the stage so both the shell and the compact face (a
// sibling, so it stays put while the shell unfolds) share the CSS variables.
const stageStyle = computed(() => ({
  ...islandStyle.value,
  "--pill-x": `${pillOffset.value.x}px`,
  "--pill-y": `${pillOffset.value.y}px`,
  width: `${HOVER_WIDTH}px`,
  height: `${HOVER_HEIGHT}px`,
}));

// The native window is exactly the 600 × 156 card. The shell grows from the
// pill's position inside it to the full card; the window itself never moves on
// hover, so there is no flash and no full-desktop transparent surface.
const shellStyle = computed(() =>
  unfoldOpen.value
    ? {
        left: "0px",
        top: "0px",
        width: `${HOVER_WIDTH}px`,
        height: `${HOVER_HEIGHT}px`,
      }
    : {
        left: `${pillOffset.value.x}px`,
        top: `${pillOffset.value.y}px`,
        width: `${HORIZONTAL_WIDTH}px`,
        height: `${HORIZONTAL_HEIGHT}px`,
      },
);
function syncSubIslandAlign(expandUp) {
  setSubIslandAlign(Boolean(expandUp));
}
watch(
  islandMode,
  (mode) => {
    if (mode === "bottom") syncSubIslandAlign(true);
    else if (mode === "top") syncSubIslandAlign(false);
  },
  { immediate: true },
);

function wait(milliseconds) {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

// Tauri keeps the window hidden (`visible: false`) until the frontend calls
// `showIsland`, which is the Electron `show: false` pattern. Hide-show alone
// is not enough: onMounted runs before WebView2 paints its first frame, so
// showing there briefly exposes the blank client area. Wait for two animation
// frames (or a timeout when a hidden WebView throttles rAF), then a short
// settle time, so the capsule is already painted when it first appears.
async function waitForWebviewPaint() {
  await nextTick();
  await Promise.race([
    new Promise((resolve) => {
      requestAnimationFrame(() => requestAnimationFrame(resolve));
    }),
    wait(260),
  ]);
  await wait(80);
}

function persistPlacement() {
  try {
    localStorage.setItem(
      PLACEMENT_STORAGE_KEY,
      JSON.stringify({
        mode: islandMode.value,
        x: islandX.value,
        y: islandY.value,
      }),
    );
    localStorage.removeItem(LEGACY_DOCK_STORAGE_KEY);
  } catch {
    // The window still keeps its placement natively if storage is unavailable.
  }
}

function commitPlacement(placement, { persist = true } = {}) {
  if (!placement || !VALID_MODES.has(placement.mode)) return;
  islandMode.value = placement.mode;
  if (Number.isFinite(placement.x)) islandX.value = Math.round(placement.x);
  if (Number.isFinite(placement.y)) islandY.value = Math.round(placement.y);
  if (persist) persistPlacement();
}

function applyPillOffset(info) {
  if (!info) return;
  if (Number.isFinite(info.offsetX) && Number.isFinite(info.offsetY)) {
    pillOffset.value = { x: info.offsetX, y: info.offsetY };
  }
}

function applyPlacementInfo(info) {
  if (!info || !VALID_MODES.has(info.mode)) return;
  commitPlacement(info);
  applyPillOffset(info);
  if (typeof info.expandUp === "boolean") {
    syncSubIslandAlign(info.expandUp);
  }
}

function flashEffect() {
  effectSerial.value += 1;
  effectActive.value = true;
  if (effectTimer) clearTimeout(effectTimer);
  effectTimer = setTimeout(() => {
    effectActive.value = false;
  }, 1500);
}

function pulseSnap() {
  snapPulse.value = true;
  if (snapTimer) clearTimeout(snapTimer);
  snapTimer = setTimeout(() => {
    snapPulse.value = false;
  }, 620);
}

function clearHoverLeave() {
  if (hoverLeaveTimer) clearTimeout(hoverLeaveTimer);
  hoverLeaveTimer = null;
}

function clearHoverOpenTimer() {
  if (hoverOpenTimer) clearTimeout(hoverOpenTimer);
  hoverOpenTimer = null;
}

function stopHoverWatch() {
  if (hoverWatchTimer) clearInterval(hoverWatchTimer);
  hoverWatchTimer = null;
  hoverWatchBusy = false;
}

function startHoverWatch() {
  stopHoverWatch();
  hoverWatchTimer = setInterval(async () => {
    // Resizing / moving the native window under a stationary cursor can make
    // Chromium emit a spurious pointerleave. Once the card is fully open,
    // confirm with the real cursor position before acting on that state.
    if (!hoverOpen.value || !hoverFace.value || hoverOpening.value || hoverClosing.value) {
      return;
    }
    if (isDragging.value || panelOpening.value || hoverWatchBusy) return;
    hoverWatchBusy = true;
    try {
      const inside = await islandContainsCursor();
      if (inside === false && hoverOpen.value && hoverFace.value) {
        scheduleHoverCollapse(40);
      }
    } finally {
      hoverWatchBusy = false;
    }
  }, 220);
}

function stopCompactWatch() {
  if (compactWatchTimer) clearInterval(compactWatchTimer);
  compactWatchTimer = null;
}

function startCompactWatch() {
  stopCompactWatch();
  let busy = false;
  compactWatchTimer = setInterval(async () => {
    if (
      busy ||
      !tauriEnv ||
      hoverOpen.value ||
      hoverOpenTimer ||
      isDragging.value ||
      dragInFlight ||
      panelOpening.value ||
      performance.now() < hoverBlockedUntil
    ) {
      return;
    }
    busy = true;
    try {
      const inside = await islandContainsCursor();
      if (
        inside === true &&
        !hoverOpen.value &&
        !hoverOpenTimer &&
        performance.now() >= hoverBlockedUntil
      ) {
        handleIslandPointerEnter();
      }
    } catch {
      // The native island rect is optional; DOM pointer events still work.
    } finally {
      busy = false;
    }
  }, 140);
}

function canHover() {
  return !panelOpening.value && !dragInFlight && !isDragging.value;
}

async function expandHover() {
  if (!canHover() || hoverOpen.value) return;
  clearHoverLeave();
  clearHoverOpenTimer();
  instantCollapse.value = false;
  const token = ++hoverToken;
  hoverOpen.value = true;
  hoverFace.value = false;
  hoverClosing.value = false;
  hoverOpening.value = true;
  unfoldOpen.value = false;
  // Tuck a persistent countdown / alert aside without discarding it. It comes
  // back beside the pill when the card collapses.
  suspendSubIsland();
  startHoverWatch();
  // The native window is already the card's size; only its click-through
  // region changes. Widen it first so the growing shell is never clipped.
  await setIslandHovering(true);
  if (token !== hoverToken) {
    hoverOpening.value = false;
    return;
  }
  // Let the pill render for a frame before the width / height transition
  // starts, so the first frame grows from the compact rect.
  await nextTick();
  await new Promise((resolve) => requestAnimationFrame(() => resolve()));
  if (token !== hoverToken) {
    hoverOpening.value = false;
    return;
  }
  unfoldOpen.value = true;
  await wait(UNFOLD_CONTENT_MS);
  if (token !== hoverToken) {
    hoverOpening.value = false;
    return;
  }
  hoverFace.value = true;
  hoverOpening.value = false;
}

function scheduleHoverCollapse(delay = 120) {
  if (!hoverOpen.value) return;
  clearHoverLeave();
  hoverLeaveTimer = setTimeout(() => {
    hoverLeaveTimer = null;
    collapseHover();
  }, delay);
}

async function collapseHover() {
  if (!hoverOpen.value) return;
  const token = ++hoverToken;
  hoverOpening.value = false;
  hoverClosing.value = true;
  hoverFace.value = false;
  await wait(90);
  if (token !== hoverToken) return;
  hoverClosing.value = false;
  unfoldOpen.value = false;
  await wait(UNFOLD_MS + 40);
  if (token !== hoverToken) return;
  hoverOpen.value = false;
  stopHoverWatch();
  // The shell is back at the pill rect; tighten the window's input region to
  // the pill so clicks outside it reach the windows below again.
  await setIslandHovering(false);
  resumeSubIsland();
}

async function collapseHoverImmediate() {
  hoverToken += 1;
  clearHoverOpenTimer();
  stopHoverWatch();
  instantCollapse.value = true;
  hoverFace.value = false;
  hoverOpening.value = false;
  hoverClosing.value = false;
  unfoldOpen.value = false;
  hoverOpen.value = false;
  await nextTick();
  // Let the pill be painted at its compact rect before the native region
  // shrinks, otherwise the last card frame would be clipped to the pill.
  await new Promise((resolve) => requestAnimationFrame(() => resolve()));
  await setIslandHovering(false);
  resumeSubIsland();
  await nextTick();
  await wait(16);
  instantCollapse.value = false;
}

function handleIslandPointerEnter() {
  if (performance.now() < hoverBlockedUntil) return;
  clearHoverLeave();
  if (!canHover()) return;
  if (hoverOpen.value) {
    clearHoverOpenTimer();
    // The window is being moved / resized under the pointer; browser enter /
    // leave pairs during this phase are not reliable. Let the expansion finish.
    if (hoverOpening.value) return;
    if (hoverFace.value) {
      hoverToken += 1;
      return;
    }
    // Re-entered while the card was collapsing: grow it back into place.
    hoverToken += 1;
    hoverClosing.value = false;
    unfoldOpen.value = true;
    hoverFace.value = true;
    return;
  }
  if (hoverOpenTimer) return;
  hoverOpenTimer = setTimeout(() => {
    hoverOpenTimer = null;
    expandHover();
  }, HOVER_OPEN_DELAY_MS);
}

function handleIslandPointerLeave() {
  clearHoverOpenTimer();
  if (isDragging.value) return;
  if (!hoverOpen.value) return;
  // During the unfold, pointer leaves are commonly caused by the native
  // window moving beneath a stationary cursor. The watchdog checks the real
  // cursor once the card is open and closes it if the pointer really left.
  if (hoverOpening.value) return;
  scheduleHoverCollapse(110);
}

async function openPanel(tab = "settings", messageId = "") {
  if (!tauriEnv) return;
  if (panelOpening.value) return;
  panelOpening.value = true;
  clearHoverLeave();
  await collapseHoverImmediate();
  try {
    if (tab === "messages") {
      await openMessagesWindow(messageId);
    } else if (tab === "notes") {
      await openNotesWindow();
    } else {
      await openPanelWindow(tab, messageId);
    }
    panelOpen.value = true;
  } finally {
    panelOpening.value = false;
  }
}

function clearIslandDragListeners() {
  window.removeEventListener("pointermove", handleIslandPointerMove);
  window.removeEventListener("pointerup", handleIslandPointerUp);
  window.removeEventListener("pointercancel", handleIslandPointerUp);
  dragPointerId = null;
  dragStart = null;
}

function canStartIslandDrag(event) {
  if (!tauriEnv || dragInFlight || panelOpening.value) {
    return false;
  }
  if (event.button !== 0) return false;
  const target = event.target;
  if (target instanceof Element && target.closest("[data-no-drag]")) {
    return false;
  }
  return true;
}

function handleIslandPointerDown(event) {
  if (!canStartIslandDrag(event)) return;
  clearHoverOpenTimer();
  dragPointerId = event.pointerId;
  dragStart = { x: event.clientX, y: event.clientY };
  window.addEventListener("pointermove", handleIslandPointerMove, {
    passive: false,
  });
  window.addEventListener("pointerup", handleIslandPointerUp);
  window.addEventListener("pointercancel", handleIslandPointerUp);
}

function handleIslandPointerMove(event) {
  if (!dragStart || dragInFlight || event.pointerId !== dragPointerId) return;
  const dx = event.clientX - dragStart.x;
  const dy = event.clientY - dragStart.y;
  if (Math.hypot(dx, dy) < 5) return;

  dragInFlight = true;
  isDragging.value = true;
  dragSuppressClick = true;
  if (dragReleaseTimer) clearTimeout(dragReleaseTimer);
  event.preventDefault();
  clearIslandDragListeners();
  clearHoverLeave();
  clearHoverOpenTimer();
  hoverToken += 1;
  hoverFace.value = false;

  (async () => {
    // Never drag the 600 px card around. Snap back to the compact capsule
    // first; its anchor is the same point the card unfolded from.
    if (hoverOpen.value) {
      await collapseHoverImmediate();
    }
    const outcome = await dragIsland();
    isDragging.value = false;
    return applyDragOutcome(outcome);
  })()
    .catch((error) => {
      console.warn("[aura] drag_island failed", error);
    })
    .finally(() => {
      isDragging.value = false;
      dragInFlight = false;
      hoverBlockedUntil = performance.now() + 450;
      hoverOpen.value = false;
      hoverOpening.value = false;
      hoverClosing.value = false;
      unfoldOpen.value = false;
      stopHoverWatch();
      dragReleaseTimer = setTimeout(() => {
        dragSuppressClick = false;
        dragReleaseTimer = null;
      }, 80);
    });
}

function handleIslandPointerUp() {
  clearIslandDragListeners();
}

function handleIslandClickCapture(event) {
  if (!dragSuppressClick) return;
  event.preventDefault();
  event.stopPropagation();
}

async function applyDragOutcome(outcome) {
  if (!outcome || !VALID_MODES.has(outcome.mode)) return;
  const snapped = Boolean(outcome.snapped);

  hoverToken += 1;
  hoverFace.value = false;
  hoverOpening.value = false;
  hoverClosing.value = false;
  unfoldOpen.value = false;
  hoverOpen.value = false;
  stopHoverWatch();
  commitPlacement(outcome);
  // The native settle slides the window while the pill offset slides the
  // other way; matching the durations keeps the pill on a straight path.
  const landingKind = snapped ? "snap" : "settle";
  landing.value = landingKind;
  applyPillOffset(outcome);
  if (typeof outcome.expandUp === "boolean") {
    syncSubIslandAlign(outcome.expandUp);
  }

  try {
    const applied = await applyIslandPlacement(
      outcome.mode,
      outcome.x,
      outcome.y,
      true,
      snapped,
    );
    applyPlacementInfo(applied);
    if (snapped) pulseSnap();
  } catch (error) {
    console.warn("[aura] apply_island_placement failed", error);
  } finally {
    setTimeout(() => {
      if (landing.value === landingKind) landing.value = "";
    }, 60);
  }
}

async function refreshPanelOpen() {
  try {
    const [settingsOpen, messagesOpen, notesOpen] = await Promise.all([
      panelWindowIsOpen(),
      messagesWindowIsOpen(),
      notesWindowIsOpen(),
    ]);
    panelOpen.value = Boolean(settingsOpen || messagesOpen || notesOpen);
  } catch {
    panelOpen.value = false;
  }
}

async function setupTrayEvents() {
  if (!tauriEnv) return;
  const unSettings = await listenAppEvent("aura://open-settings", () => {
    openPanel("settings");
  });
  const unPanelOpen = await listenAppEvent("aura://panel-opened", () => {
    panelOpen.value = true;
    if (hoverOpen.value) collapseHoverImmediate();
  });
  const unPanelClose = await listenAppEvent("aura://panel-closed", async () => {
    await refreshPanelOpen();
    panelFocused.value = false;
    panelOpening.value = false;
  });
  const unMessagesOpen = await listenAppEvent("aura://messages-opened", () => {
    panelOpen.value = true;
    if (hoverOpen.value) collapseHoverImmediate();
  });
  const unMessagesClose = await listenAppEvent("aura://messages-closed", async () => {
    await refreshPanelOpen();
    panelFocused.value = false;
    panelOpening.value = false;
  });
  const unNotesOpen = await listenAppEvent("aura://notes-opened", () => {
    panelOpen.value = true;
    if (hoverOpen.value) collapseHoverImmediate();
  });
  const unNotesClose = await listenAppEvent("aura://notes-closed", async () => {
    await refreshPanelOpen();
    panelFocused.value = false;
    panelOpening.value = false;
  });
  const unPanelFocus = await listenAppEvent("aura://panel-focus", (event) => {
    panelFocused.value = Boolean(event.payload?.focused);
  });
  const unMessagesFocus = await listenAppEvent("aura://messages-focus", (event) => {
    panelFocused.value = Boolean(event.payload?.focused);
  });
  const unSettingsSync = await listenAppEvent("aura://settings-changed", (event) => {
    applySettingsSnapshot(event.payload);
  });
  const unReminderAlert = await listenAppEvent("aura://reminder-alert", () => {
    flashEffect();
    showIsland(false);
  });
  const unDragMove = await listenAppEvent("aura://island-drag-move", (event) => {
    const payload = event.payload;
    if (!payload || !isDragging.value || payload.snapped) return;
    if (Number.isFinite(payload.offsetX) && Number.isFinite(payload.offsetY)) {
      pillOffset.value = { x: payload.offsetX, y: payload.offsetY };
    }
  });
  trayUnlisteners.push(
    unSettings,
    unPanelOpen,
    unPanelClose,
    unMessagesOpen,
    unMessagesClose,
    unNotesOpen,
    unNotesClose,
    unPanelFocus,
    unMessagesFocus,
    unSettingsSync,
    unReminderAlert,
    unDragMove,
  );
}

async function handleKeydown(event) {
  if (event.key !== "Escape") return;
  if (document.querySelector('[data-aura-modal="true"]')) return;
  hideSubIsland();
}

onMounted(async () => {
  startClock();
  await nextTick();
  if (tauriEnv) {
    // The default is login startup on, but only the first packaged launch
    // touches the OS entry: dev builds must not register the debug binary, and
    // a later choice made inside Windows must survive restarts.
    if (!import.meta.env.DEV && localStorage.getItem(AUTO_START_SYNC_KEY) !== "1") {
      syncAutoStart(settings.autoStart).then((ok) => {
        if (!ok) return;
        try {
          localStorage.setItem(AUTO_START_SYNC_KEY, "1");
        } catch {
          // A full quota just means the sync is retried next launch.
        }
      });
    }
    try {
      const restored = await restoreIslandPlacement(
        islandMode.value,
        islandX.value,
        islandY.value,
      );
      applyPlacementInfo(restored);
    } catch (error) {
      console.warn("[aura] restore_island_placement failed", error);
      try {
        // Ask the native side where it actually placed the compact capsule.
        // If that also fails, fall back to the last stored coordinates.
        const applied = await syncIslandLayout();
        if (applied) {
          applyPlacementInfo(applied);
        } else {
          const placed = await applyIslandPlacement(
            islandMode.value,
            islandX.value,
            islandY.value,
            false,
          );
          applyPlacementInfo(placed);
        }
      } catch {
        // The initial top-center placement remains if restoring also fails.
      }
    }
    await waitForWebviewPaint();
    await showIsland(false);
    await refreshPanelOpen();
  }

  startBatteryPolling();
  initVolumeControls();
  initMedia();
  initAudioLevel();
  initActiveWindow();
  initReminders();
  setupTrayEvents();
  if (tauriEnv) startCompactWatch();
  watch(
    () => settings.soundEnabled,
    (enabled) => {
      syncReminderAudioSetting(enabled);
    },
    { immediate: true },
  );
  window.addEventListener("keydown", handleKeydown);
});

onBeforeUnmount(() => {
  disposeReminders();
  trayUnlisteners.forEach((unlisten) => {
    if (typeof unlisten === "function") unlisten();
  });
  clearHoverLeave();
  clearHoverOpenTimer();
  stopHoverWatch();
  stopCompactWatch();
  if (snapTimer) clearTimeout(snapTimer);
  if (effectTimer) clearTimeout(effectTimer);
  if (dragReleaseTimer) clearTimeout(dragReleaseTimer);
  clearIslandDragListeners();
  stopBatteryPolling();
  stopClock();
  disposeMedia();
  disposeAudioLevel();
  disposeActiveWindow();
  window.removeEventListener("keydown", handleKeydown);
});
</script>

<template>
  <div
    class="app-root"
    :class="{
      'reduce-motion': settings.reduceMotion,
      'is-dragging': isDragging,
      'is-hovering': hoverOpen,
      'panel-is-open': panelOpen,
    }"
  >
    <div
      class="island-stage"
      :class="{
        'is-compact': !hoverOpen,
        'is-hover': hoverOpen,
        'is-instant': instantCollapse,
        'is-landing': landing === 'settle',
        'is-landing-snap': landing === 'snap',
      }"
      :style="stageStyle"
      @pointerdown="handleIslandPointerDown"
      @click.capture="handleIslandClickCapture"
    >
      <div
        class="island-shell compact-shell"
        :class="{
          'hover-shell': unfoldOpen,
          'aura-on': effectActive,
        }"
        :style="shellStyle"
      >
        <span class="hover-wash" aria-hidden="true" />

        <IslandAura
          v-if="settings.audioEffectEnabled"
          :style-id="settings.waveStyle"
        />

        <span
          v-if="effectActive"
          :key="effectSerial"
          class="attention-flash"
          aria-hidden="true"
        />

        <Transition name="hover-face">
          <div
            v-if="hoverFace"
            class="hover-face"
            @pointerenter="clearHoverLeave"
            @pointerleave="handleIslandPointerLeave"
          >
            <HoverView @open="openPanel" />
          </div>
        </Transition>

        <span v-if="snapPulse" class="snap-glint" aria-hidden="true" />
      </div>

      <!-- The compact content is a sibling of the shell so it stays on the
           pill's screen position while the card unfolds around it. -->
      <div
        class="compact-face"
        :class="{ 'is-hidden': compactHidden }"
        @pointerenter="handleIslandPointerEnter"
        @pointerleave="handleIslandPointerLeave"
      >
        <IdleView @open-reminders="openPanel('messages')" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.app-root {
  position: relative;
}


.island-stage {
  position: relative;
  padding: 0;
}

/* The compact pill is only 36 px tall, so its meter needs a larger share of
   the height than the expanded card to stay visible. */
.island-stage.is-compact :deep(.island-aura) {
  opacity: calc(0.5 + var(--level) * 0.4);
}

.island-stage.is-compact :deep(.aura-dots) {
  background-size: 10px 10px;
}

/* The expanded card has its own quiet background. The meter was designed for
   the 300 px pill; stretched across 600 px its bar spacing looked sparse, so
   keep the animation on the compact island only. */
.island-stage.is-hover :deep(.island-aura) {
  display: none;
}

.app-root.is-dragging,
.app-root.is-dragging :deep(*) {
  cursor: grabbing !important;
  user-select: none;
}

/* The native window has the card's size at all times. The shell grows from the
   pill's rect to the whole window inside it, so the card unfolds from the
   capsule without the window ever moving. */
.island-shell {
  position: absolute;
  left: 0;
  top: 0;
  transform-origin: top left;
  transition:
    left 0.32s cubic-bezier(0.4, 0, 0.2, 1),
    top 0.32s cubic-bezier(0.4, 0, 0.2, 1),
    width 0.32s cubic-bezier(0.4, 0, 0.2, 1),
    height 0.32s cubic-bezier(0.4, 0, 0.2, 1),
    border-radius 0.28s cubic-bezier(0.4, 0, 0.2, 1),
    background-color 0.24s ease,
    box-shadow 0.24s ease;
  will-change: left, top, width, height, border-radius;
  cursor: grab;
}

.island-stage.is-instant .island-shell,
.island-stage.is-instant .compact-face {
  transition: none;
}

/* The pill follows the cursor inside the fixed window; a CSS transition here
   would trail the pointer. The snap transition is re-enabled when the drag
   ends. */
.app-root.is-dragging .island-shell,
.app-root.is-dragging .compact-face {
  transition: none;
}

/* After a drop the native window slides to its new rect. The pill offset
   slides the other way with the same duration, so the pill itself stays on a
   straight path instead of jumping. */
.island-stage.is-landing .island-shell,
.island-stage.is-landing .compact-face {
  transition-duration: 0.2s;
  transition-timing-function: cubic-bezier(0.33, 1, 0.68, 1);
}

.island-stage.is-landing-snap .island-shell,
.island-stage.is-landing-snap .compact-face {
  transition-duration: 0.28s;
  transition-timing-function: cubic-bezier(0.34, 1.56, 0.64, 1);
}

.island-shell.compact-shell {
  border-radius: 18px;
}

.island-shell.compact-shell.hover-shell {
  border-radius: 28px;
  border-color: var(--island-border, rgba(255, 255, 255, 0.09));
  -webkit-backdrop-filter: none;
  backdrop-filter: none;
}

/* Card background, cross-faded in as the shell unfolds. */
.hover-wash {
  position: absolute;
  inset: 0;
  z-index: -1;
  border-radius: inherit;
  pointer-events: none;
  background-color: var(--island-base, #08080d);
  background-image: var(
    --island-bg-hover,
    linear-gradient(152deg, rgba(19, 19, 28, 0.985) 0%, rgba(7, 7, 12, 0.995) 58%, rgba(12, 11, 18, 0.995) 100%)
  );
  opacity: 0;
  transition: opacity 0.24s ease;
}

.island-shell.hover-shell .hover-wash {
  opacity: 1;
}

.hover-face {
  position: absolute;
  inset: 0;
  z-index: 2;
  overflow: hidden;
}

/* The pill content is positioned in the window, not in the shell, so it stays
   put while the shell grows around it. */
.compact-face {
  position: absolute;
  left: var(--pill-x, 150px);
  top: var(--pill-y, 0px);
  z-index: 3;
  width: 300px;
  height: 36px;
  overflow: hidden;
  border-radius: 18px;
  transition:
    opacity 0.14s ease,
    left 0.32s cubic-bezier(0.4, 0, 0.2, 1),
    top 0.32s cubic-bezier(0.4, 0, 0.2, 1);
}

.compact-face.is-hidden {
  opacity: 0;
  pointer-events: none;
}

.hover-face-enter-active {
  transition: opacity 0.2s ease;
}

.hover-face-leave-active {
  transition: opacity 0.1s ease;
}

.hover-face-enter-from,
.hover-face-leave-to {
  opacity: 0;
}

.attention-flash {
  position: absolute;
  inset: 0;
  z-index: 3;
  overflow: hidden;
  border-radius: inherit;
  pointer-events: none;
  background:
    radial-gradient(60% 120% at 10% 50%, rgba(255, 130, 156, 0.16), transparent 58%),
    radial-gradient(72% 140% at 90% 50%, rgba(138, 167, 255, 0.12), transparent 60%);
  animation: attention-flash 1.35s ease-out forwards;
}

.attention-flash::after {
  content: "";
  position: absolute;
  left: -40%;
  top: 0;
  width: 42%;
  height: 100%;
  background: linear-gradient(
    100deg,
    transparent,
    rgba(209, 224, 255, 0.13),
    rgba(116, 240, 210, 0.08),
    transparent
  );
  transform: skewX(-16deg);
  animation: attention-sweep 1.05s ease-out forwards;
}

.snap-glint {
  position: absolute;
  inset: -1px;
  z-index: 4;
  border-radius: inherit;
  pointer-events: none;
  border: 1px solid rgba(116, 240, 210, 0.6);
  box-shadow:
    0 0 0 1px rgba(138, 167, 255, 0.16),
    0 0 28px rgba(116, 240, 210, 0.22);
  animation: snap-glint 0.62s cubic-bezier(0.2, 0.8, 0.2, 1) forwards;
}

.reduce-motion .island-shell,
.reduce-motion .compact-face,
.reduce-motion .hover-face-enter-active,
.reduce-motion .hover-face-leave-active {
  transition-duration: 0.12s;
}

.reduce-motion .snap-glint {
  animation: none;
}

@keyframes attention-flash {
  0% {
    opacity: 0;
  }
  18% {
    opacity: 1;
  }
  100% {
    opacity: 0;
  }
}

@keyframes attention-sweep {
  0% {
    transform: translateX(0) skewX(-16deg);
    opacity: 0;
  }
  25% {
    opacity: 0.9;
  }
  100% {
    transform: translateX(360%) skewX(-16deg);
    opacity: 0;
  }
}

@keyframes snap-glint {
  0% {
    opacity: 0;
    transform: scale(0.985);
  }
  24% {
    opacity: 1;
  }
  100% {
    opacity: 0;
    transform: scale(1.012);
  }
}

/* The old snap pulse scaled the whole shell from its top-left corner, which
   stretched the pill's right edge a few pixels past the window's click region
   and made the right rounded corner look clipped. The glint alone carries the
   snap feedback now, so no side grows. */

@media (prefers-reduced-motion: reduce) {
  .attention-flash,
  .attention-flash::after {
    animation-duration: 0.2s;
  }
}
</style>
