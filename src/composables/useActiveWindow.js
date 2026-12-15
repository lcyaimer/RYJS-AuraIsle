import { reactive } from "vue";
import { getActiveWindow, isTauri, listenAppEvent } from "../lib/tauri";

/// The compact island falls back to this title only when it has no media text
/// of its own, so the watcher stays independent from the media pipeline.
export const activeWindow = reactive({
  title: "",
});

let initialized = false;
let unlisten = null;
let sawEvent = false;

function apply(payload) {
  activeWindow.title = String(payload?.title || "")
    .replace(/\s+/g, " ")
    .trim();
}

export async function initActiveWindow() {
  if (!isTauri() || initialized) return;
  initialized = true;
  sawEvent = false;
  unlisten = await listenAppEvent("aura://active-window", (event) => {
    sawEvent = true;
    apply(event.payload);
  });
  try {
    const initial = await getActiveWindow();
    // A change event that arrived while the initial read was in flight is
    // newer than the snapshot; do not let the snapshot overwrite it.
    if (!sawEvent) apply(initial);
  } catch {
    // The watcher still emits on the next foreground change.
  }
}

export function disposeActiveWindow() {
  if (unlisten) unlisten();
  unlisten = null;
  initialized = false;
}
