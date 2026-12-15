<script setup>
import { computed } from "vue";
import { settings } from "../composables/useSettings";
import { useAudioLevel, useSpectrum } from "../composables/useAudioLevel";

defineProps({
  styleId: { type: String, default: "bars" },
  active: { type: Boolean, default: true },
});

const BAND_COUNT = 72;

// Reference-inspired spectrum: cyan on the left, periwinkle through the
// middle, pink on the right. Keeping the stops in JS lets each bar carry its
// own slice of the gradient while still shrinking independently.
const COLOR_STOPS = [
  { at: 0, rgb: [111, 237, 249] },
  { at: 0.26, rgb: [146, 224, 249] },
  { at: 0.48, rgb: [177, 207, 247] },
  { at: 0.68, rgb: [203, 195, 244] },
  { at: 0.84, rgb: [231, 184, 242] },
  { at: 1, rgb: [255, 172, 230] },
];

function colorAt(index) {
  const t = BAND_COUNT > 1 ? index / (BAND_COUNT - 1) : 0;
  let left = COLOR_STOPS[0];
  let right = COLOR_STOPS[COLOR_STOPS.length - 1];
  for (let stop = 1; stop < COLOR_STOPS.length; stop += 1) {
    if (t <= COLOR_STOPS[stop].at) {
      left = COLOR_STOPS[stop - 1];
      right = COLOR_STOPS[stop];
      break;
    }
  }
  const span = right.at - left.at || 1;
  const mix = Math.max(0, Math.min(1, (t - left.at) / span));
  const rgb = left.rgb.map((value, channel) =>
    Math.round(value + (right.rgb[channel] - value) * mix),
  );
  return {
    color: `rgb(${rgb[0]}, ${rgb[1]}, ${rgb[2]})`,
    glow: `rgba(${rgb[0]}, ${rgb[1]}, ${rgb[2]}, 0.32)`,
  };
}

const barColors = Array.from({ length: BAND_COUNT }, (_, index) =>
  colorAt(index),
);

const level = useAudioLevel();
const spectrum = useSpectrum();

// Fallback shape used while the native spectrum stream is unavailable. The
// factors only spread the single peak value; once `spectrum` arrives every bar
// follows its own frequency band.
const bars = Array.from({ length: BAND_COUNT }, (_, index) => {
  const t = index / (BAND_COUNT - 1);
  const envelope = 0.3 + Math.sin(t * Math.PI) * 0.7;
  return (0.42 + envelope * (0.34 + ((index * 7) % 5) * 0.06)).toFixed(2);
});

function bandAverage(bands, from, to) {
  if (!bands.length) return 0;
  const start = Math.max(0, Math.min(bands.length - 1, from));
  const end = Math.max(start + 1, Math.min(bands.length, to));
  let total = 0;
  for (let index = start; index < end; index += 1) {
    total += Number(bands[index]) || 0;
  }
  return total / (end - start);
}

// Low bands drive the kick glow; the mid slice is where vocals live. Both are
// used as CSS variables so the emphasis stays cheap (no per-frame DOM work).
const bassEnergy = computed(() => {
  const bands = spectrum.value;
  const value = bands.length
    ? bandAverage(bands, 0, Math.max(14, Math.round(bands.length * 0.2)))
    : level.value;
  return Math.pow(Math.max(0, Math.min(1, value)), 0.72);
});

const vocalEnergy = computed(() => {
  const bands = spectrum.value;
  const value = bands.length
    ? bandAverage(
        bands,
        Math.round(bands.length * 0.3),
        Math.round(bands.length * 0.62),
      )
    : level.value;
  return Math.pow(Math.max(0, Math.min(1, value)), 0.8);
});

const barLevels = computed(() => {
  const bands = spectrum.value;
  if (bands.length) {
    // The native meter emits low → high. Mirror it on screen: cymbals and
    // treble on the left, vocals in the middle, bass on the right.
    return bars.map((_, index) => {
      const mirrored = BAND_COUNT - 1 - index;
      const position = (mirrored / (BAND_COUNT - 1)) * (bands.length - 1);
      const low = Math.floor(position);
      const high = Math.min(bands.length - 1, low + 1);
      const mix = position - low;
      const value = bands[low] * (1 - mix) + bands[high] * mix;
      const bandPosition = mirrored / (BAND_COUNT - 1);
      // Bass gets the strongest shelf; a narrow presence lift keeps the vocal
      // range from disappearing between the kick and the cymbals.
      const bass = Math.max(0, 1 - bandPosition / 0.3);
      const vocal = Math.exp(-Math.pow((bandPosition - 0.42) / 0.2, 2));
      const normalized = Math.max(0, Math.min(1, value));
      // Lift quiet bands and keep the top open, so a drum hit visibly travels
      // the whole bar instead of sitting in the bottom third.
      const shaped =
        normalized <= 0.03
          ? 0
          : Math.pow((normalized - 0.03) / 0.97, 0.85);
      return Math.max(
        0,
        Math.min(1, shaped * (1 + bass * 0.35 + vocal * 0.12)),
      );
    });
  }
  const base = Math.pow(Math.max(0, Math.min(1, level.value)), 0.85);
  return bars.map((factor) =>
    Math.min(1, base * Number(factor) * 1.04),
  );
});
</script>

<template>
  <div
    class="island-aura"
    :class="[
      'effect-bars',
      { 'is-live': active && level > 0.02, 'reduce-motion': settings.reduceMotion },
    ]"
    :style="{
      '--level': level.toFixed(3),
      '--bass': bassEnergy.toFixed(3),
      '--vocal': vocalEnergy.toFixed(3),
    }"
    aria-hidden="true"
  >
    <div class="aura-bars">
      <span
        v-for="(factor, index) in bars"
        :key="index"
        class="aura-bar"
        :style="{
          '--v': barLevels[index].toFixed(3),
          '--bar': barColors[index].color,
          '--bar-glow': barColors[index].glow,
        }"
      />
    </div>
  </div>
</template>

<style scoped>
.island-aura {
  position: absolute;
  inset: 0;
  z-index: 0;
  overflow: hidden;
  border-radius: inherit;
  pointer-events: none;
  opacity: calc(0.3 + var(--level) * 0.45);
  transition: opacity 0.35s ease;
}

.island-aura::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  background: radial-gradient(
    120% 160% at 50% 0%,
    transparent 30%,
    rgba(0, 0, 0, 0.16) 100%
  );
  mix-blend-mode: multiply;
  pointer-events: none;
}

/* A low-frequency bloom under the bars makes the kick visible even when the
   equalizer bars are spread across a narrow capsule. */
.island-aura::before {
  content: "";
  position: absolute;
  left: 3%;
  right: 3%;
  bottom: -12%;
  height: 52%;
  border-radius: 50% 50% 0 0;
  background: radial-gradient(
    ellipse at 70% 100%,
    rgba(138, 167, 255, 0.24),
    rgba(116, 240, 210, 0.08) 42%,
    transparent 72%
  );
  filter: blur(5px);
  opacity: calc(var(--bass, 0) * 0.8);
  transition: opacity 70ms linear;
  pointer-events: none;
}

/* Bars ------------------------------------------------------------------ */
.aura-bars {
  position: absolute;
  left: 0;
  right: 0;
  bottom: -1px;
  display: flex;
  height: 100%;
  align-items: flex-end;
  justify-content: space-between;
  gap: 1px;
  padding: 0 6px;
  -webkit-mask-image: linear-gradient(
    90deg,
    transparent,
    #000 3%,
    #000 97%,
    transparent
  );
  mask-image: linear-gradient(
    90deg,
    transparent,
    #000 3%,
    #000 97%,
    transparent
  );
}

.aura-bar {
  flex: 1 1 0;
  min-width: 1px;
  max-width: 4px;
  height: 100%;
  border-radius: 1px 1px 0 0;
  background: linear-gradient(
    180deg,
    transparent,
    var(--bar, var(--island-accent, #8aa7ff)) 28%,
    var(--bar, var(--island-accent, #8aa7ff))
  );
  box-shadow: 0 0 7px var(--bar-glow, var(--island-glow, rgba(138, 167, 255, 0.3)));
  opacity: calc(0.32 + var(--v, 0) * 0.66);
  transform: scaleY(calc(0.04 + var(--v, 0) * 0.96));
  transform-origin: bottom;
  /* Transform-only animation avoids a 72-item layout pass on every audio
     frame. This was the main renderer cost while music was playing. */
  transition: transform 55ms linear, opacity 110ms linear;
}

.island-aura:not(.is-live) .aura-bar {
  opacity: 0.14;
}

/* Fluid ----------------------------------------------------------------- */
.aura-blob {
  position: absolute;
  width: 58%;
  height: 170%;
  border-radius: 50%;
  filter: blur(16px);
  opacity: calc(0.12 + var(--level) * 0.45);
  background: radial-gradient(
    circle at 50% 45%,
    var(--island-accent, #8aa7ff),
    transparent 66%
  );
  mix-blend-mode: screen;
  transition: opacity 0.24s ease;
}

.aura-blob--a {
  left: -14%;
  top: -76%;
  transform: scale(calc(0.7 + var(--level) * 0.6));
  animation: blob-drift-a 7.5s ease-in-out infinite alternate;
}

.aura-blob--b {
  right: -18%;
  top: -38%;
  width: 48%;
  opacity: calc(0.1 + var(--level) * 0.42);
  background: radial-gradient(
    circle at 50% 45%,
    var(--island-accent, #74f0d2),
    transparent 68%
  );
  transform: scale(calc(0.62 + var(--level) * 0.72));
  animation: blob-drift-b 9s ease-in-out infinite alternate;
}

.aura-blob--c {
  left: 28%;
  top: -95%;
  width: 46%;
  opacity: calc(0.06 + var(--level) * 0.3);
  animation: blob-drift-c 6.4s ease-in-out infinite alternate;
}

.aura-sheen {
  position: absolute;
  inset: auto -20% -45% -20%;
  height: 94%;
  border-radius: 50%;
  background: linear-gradient(
    100deg,
    transparent 8%,
    var(--island-accent, #8aa7ff) 42%,
    rgba(255, 255, 255, 0.05) 60%,
    transparent 84%
  );
  filter: blur(18px);
  opacity: calc(0.05 + var(--level) * 0.26);
  transform: translateY(calc(18% - var(--level) * 10%));
  transition: opacity 0.2s ease, transform 0.2s ease;
}

/* Orbit ----------------------------------------------------------------- */
.aura-halo {
  position: absolute;
  left: 50%;
  top: 50%;
  width: 116%;
  aspect-ratio: 1;
  max-width: 620px;
  border-radius: 50%;
  background: conic-gradient(
    from 0deg,
    transparent 0deg,
    var(--island-accent, #8aa7ff) 58deg,
    transparent 132deg,
    rgba(255, 255, 255, 0.25) 206deg,
    transparent 292deg
  );
  opacity: calc(0.08 + var(--level) * 0.38);
  transform: translate(-50%, -50%) scale(calc(0.82 + var(--level) * 0.26));
  filter: blur(10px);
  animation: halo-spin 18s linear infinite;
}

.aura-ring {
  position: absolute;
  left: 50%;
  top: 50%;
  border: 1px solid var(--island-accent, rgba(138, 167, 255, 0.5));
  border-radius: 50%;
  box-shadow: 0 0 12px var(--island-glow, rgba(138, 167, 255, 0.25));
  opacity: calc(0.1 + var(--level) * 0.45);
  transform: translate(-50%, -50%) scale(calc(0.9 + var(--level) * 0.22));
  transition: opacity 0.18s ease, transform 0.18s ease;
}

.aura-ring--outer {
  width: 72%;
  height: 150%;
  border-style: dashed;
  animation: ring-breathe 5.6s ease-in-out infinite;
}

.aura-ring--inner {
  width: 44%;
  height: 94%;
  animation: ring-breathe 4.1s ease-in-out infinite reverse;
}

.aura-core {
  position: absolute;
  left: 50%;
  top: 50%;
  width: calc(32% + var(--level) * 60%);
  height: calc(60% + var(--level) * 80%);
  border-radius: 50%;
  background: radial-gradient(
    ellipse at center,
    rgba(255, 255, 255, 0.28),
    var(--island-accent, #8aa7ff) 38%,
    transparent 72%
  );
  filter: blur(14px);
  opacity: calc(0.08 + var(--level) * 0.42);
  transform: translate(-50%, -50%);
  transition: width 0.15s ease, height 0.15s ease, opacity 0.15s ease;
}

/* Dots ------------------------------------------------------------------ */
.aura-dots {
  position: absolute;
  inset: 0;
  background-image: radial-gradient(
    circle at center,
    var(--island-accent, #8aa7ff) 0.7px,
    transparent 1.4px
  );
  background-size: 14px 14px;
  opacity: calc(0.12 + var(--level) * 0.42);
  mask-image: radial-gradient(
    120% 120% at 50% 50%,
    #000 18%,
    rgba(0, 0, 0, 0.45) 58%,
    transparent 92%
  );
  -webkit-mask-image: radial-gradient(
    120% 120% at 50% 50%,
    #000 18%,
    rgba(0, 0, 0, 0.45) 58%,
    transparent 92%
  );
  transition: opacity 0.2s ease;
}

.aura-dot {
  position: absolute;
  left: calc(var(--x) * 100%);
  top: calc(12% + var(--y) * 54%);
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: var(--island-accent, #8aa7ff);
  box-shadow:
    0 0 6px var(--island-accent, rgba(138, 167, 255, 0.55)),
    0 0 12px var(--island-glow, rgba(138, 167, 255, 0.35));
  opacity: calc(0.2 + var(--level) * 0.5);
  transform: translate(-50%, -50%)
    scale(calc(0.5 + var(--level) * var(--factor) * 1.1));
  transition: transform 0.1s linear, opacity 0.12s linear;
  animation: dot-twinkle 2.4s ease-in-out infinite;
  animation-delay: calc(var(--delay) * -2.4s);
}

.island-aura:not(.is-live) .aura-dot {
  animation-play-state: paused;
  opacity: 0.18;
}

.reduce-motion .aura-blob,
.reduce-motion .aura-halo,
.reduce-motion .aura-ring,
.reduce-motion .aura-bar,
.reduce-motion .aura-dot {
  animation: none !important;
}

@keyframes blob-drift-a {
  0% {
    transform: translate3d(0, 0, 0) scale(0.72);
  }
  100% {
    transform: translate3d(16%, 8%, 0) scale(1.05);
  }
}

@keyframes blob-drift-b {
  0% {
    transform: translate3d(0, 0, 0) scale(0.78);
  }
  100% {
    transform: translate3d(-14%, 12%, 0) scale(1.12);
  }
}

@keyframes blob-drift-c {
  0% {
    transform: translate3d(0, 0, 0) scale(0.9);
  }
  100% {
    transform: translate3d(-9%, 18%, 0) scale(1.18);
  }
}

@keyframes halo-spin {
  to {
    transform: translate(-50%, -50%) rotate(360deg);
  }
}

@keyframes ring-breathe {
  0%,
  100% {
    opacity: 0.12;
  }
  50% {
    opacity: 0.34;
  }
}

@keyframes dot-twinkle {
  0%,
  100% {
    filter: brightness(0.8);
  }
  50% {
    filter: brightness(1.4);
  }
}
</style>
