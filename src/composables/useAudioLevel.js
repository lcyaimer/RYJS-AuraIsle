import { ref } from "vue";
import { isTauri, listenAppEvent } from "../lib/tauri";

/// Smoothed system output level, 0..1. Fed by the Rust endpoint meter at
/// roughly 30 Hz; attack is fast so hits are visible, release is slow so the
/// background breathes instead of flickering.
///
/// Peak amplitude is linear, but perceived loudness is logarithmic. A plain
/// `peak ** 0.34` compressor made peaks around 0.2 look like a full-scale hit,
/// so normal listening sat at the ceiling. Map dBFS onto a fixed window with
/// explicit headroom instead: -52 dBFS is silence, -1 dBFS is the top. Typical
/// music peaks (0.05–0.25) then land around 0.45–0.75 instead of 0.9–1.0.
const GATE_DB = -52;
const CEILING_DB = -1;
const RANGE_DB = CEILING_DB - GATE_DB;
const RESPONSE_CURVE = 1.2;
const MIN_PEAK = 1e-5;
const FRAME_MS = 33;

const level = ref(0);
const raw = ref(0);
/// One smoothed value per frequency band, low to high. Empty while the
/// native loopback capture is unavailable; the island then falls back to the
/// single peak value.
const spectrum = ref([]);

let initialized = false;
let unlisten = null;
let unlistenSpectrum = null;
let loopTimer = null;
let lastPacketAt = 0;
let lastSpectrumAt = 0;
let smoothed = 0;
let spectrumHasEnergy = false;

function normalizePeak(peak) {
  const value = Number(peak);
  if (!Number.isFinite(value) || value <= 0) return 0;
  const db = 20 * Math.log10(Math.max(value, MIN_PEAK));
  if (db <= GATE_DB) return 0;
  const normalized = Math.min(1, (db - GATE_DB) / RANGE_DB);
  return Math.pow(normalized, RESPONSE_CURVE);
}

function scheduleFrame() {
  if (loopTimer) return;
  loopTimer = setTimeout(tick, FRAME_MS);
}

function tick() {
  loopTimer = null;
  const now = performance.now();
  const stale = now - lastPacketAt > 700;
  const target = stale ? 0 : raw.value;
  // ~120 ms attack keeps drum hits crisp; the slower release (~350 ms) makes
  // quiet gaps fall away smoothly instead of snapping the whole island flat.
  // Values are scaled for the 30 Hz timer rather than a 60 Hz rAF.
  const ease = target > smoothed ? 0.5 : 0.11;
  smoothed += (target - smoothed) * ease;
  if (smoothed < 0.0015) smoothed = 0;
  const rounded = Math.round(smoothed * 1000) / 1000;
  if (level.value !== rounded) level.value = rounded;

  // If the loopback stream stops (device change, exclusive mode) let the bars
  // fall back to the peak meter instead of freezing on the last spectrum.
  if (spectrum.value.length && now - lastSpectrumAt > 900) {
    spectrum.value = [];
    spectrumHasEnergy = false;
  }

  const stillMoving =
    smoothed > 0 ||
    raw.value > 0 ||
    spectrum.value.length > 0 ||
    now - lastPacketAt <= 700;
  if (stillMoving) {
    scheduleFrame();
  } else if (raw.value !== 0) {
    raw.value = 0;
  }
}

function applyPeak(peak) {
  raw.value = normalizePeak(peak);
  lastPacketAt = performance.now();
  scheduleFrame();
}

function applySpectrum(payload) {
  const bands = Array.isArray(payload?.bands) ? payload.bands : null;
  if (bands?.length) {
    const hasEnergy = bands.some((value) => Number(value) > 0.001);
    if (hasEnergy || spectrumHasEnergy) {
      spectrum.value = bands.map((value) => {
        const numeric = Number(value);
        return Number.isFinite(numeric)
          ? Math.max(0, Math.min(1, numeric))
          : 0;
      });
      spectrumHasEnergy = hasEnergy;
      lastSpectrumAt = performance.now();
    }
  }
  if (Number.isFinite(Number(payload?.peak))) {
    applyPeak(payload.peak);
  } else {
    scheduleFrame();
  }
}

export async function initAudioLevel() {
  if (!isTauri() || initialized) return;
  initialized = true;
  unlisten = await listenAppEvent("aura://audio-level", (event) => {
    applyPeak(event.payload?.peak);
  });
  unlistenSpectrum = await listenAppEvent("aura://audio-spectrum", (event) => {
    applySpectrum(event.payload);
  });
}

export function disposeAudioLevel() {
  if (unlisten) unlisten();
  if (unlistenSpectrum) unlistenSpectrum();
  unlisten = null;
  unlistenSpectrum = null;
  if (loopTimer) clearTimeout(loopTimer);
  loopTimer = null;
  initialized = false;
  raw.value = 0;
  smoothed = 0;
  level.value = 0;
  spectrum.value = [];
  spectrumHasEnergy = false;
  lastPacketAt = 0;
  lastSpectrumAt = 0;
}

export function useAudioLevel() {
  return level;
}

export function useSpectrum() {
  return spectrum;
}
