import { settings } from "./useSettings";

let context = null;

function ensureContext() {
  if (typeof window === "undefined" || !window.AudioContext) return null;
  if (!context) {
    context = new AudioContext();
  }
  if (context.state === "suspended") {
    context.resume().catch(() => {});
  }
  return context;
}

function tone(ctx, frequency, start, duration, gainValue, type = "sine") {
  const oscillator = ctx.createOscillator();
  const gain = ctx.createGain();
  oscillator.type = type;
  oscillator.frequency.setValueAtTime(frequency, start);
  oscillator.frequency.exponentialRampToValueAtTime(frequency * 0.985, start + duration);
  gain.gain.setValueAtTime(0.0001, start);
  gain.gain.exponentialRampToValueAtTime(gainValue, start + 0.012);
  gain.gain.exponentialRampToValueAtTime(0.0001, start + duration);
  oscillator.connect(gain);
  gain.connect(ctx.destination);
  oscillator.start(start);
  oscillator.stop(start + duration + 0.02);
}

export function playChime(kind = "soft") {
  if (!settings.soundEnabled) return;
  try {
    const ctx = ensureContext();
    if (!ctx) return;
    const start = ctx.currentTime + 0.02;
    if (kind === "urgent") {
      tone(ctx, 1046.5, start, 0.35, 0.055, "triangle");
      tone(ctx, 1568.0, start + 0.11, 0.5, 0.045, "sine");
      tone(ctx, 2093.0, start + 0.22, 0.38, 0.025, "sine");
    } else {
      tone(ctx, 880, start, 0.22, 0.03, "sine");
      tone(ctx, 1318.5, start + 0.09, 0.34, 0.022, "sine");
    }
  } catch {
    /* not available before a user gesture */
  }
}

export function playCopyTick() {
  if (!settings.soundEnabled) return;
  try {
    const ctx = ensureContext();
    if (!ctx) return;
    const start = ctx.currentTime + 0.01;
    tone(ctx, 1200, start, 0.08, 0.015, "sine");
  } catch {
    /* noop */
  }
}
