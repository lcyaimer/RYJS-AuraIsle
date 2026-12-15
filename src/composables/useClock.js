import { ref } from "vue";

export const now = ref(new Date());
let timer = null;

function tick() {
  now.value = new Date();
}

export function startClock() {
  if (timer) return;
  tick();
  timer = setInterval(tick, 1000);
  // Re-sync immediately when the window becomes visible after being hidden.
  document.addEventListener("visibilitychange", handleVisibility);
}

function handleVisibility() {
  if (document.visibilityState === "visible") tick();
}

export function stopClock() {
  if (timer) clearInterval(timer);
  timer = null;
  document.removeEventListener("visibilitychange", handleVisibility);
}

export function useClock() {
  return now;
}
