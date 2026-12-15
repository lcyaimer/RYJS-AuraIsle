<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { clamp } from "../lib/utils";

const props = defineProps({
  styleId: { type: String, default: "bars" },
  levels: { type: Array, default: () => [] },
  energy: { type: Number, default: 0.05 },
  active: { type: Boolean, default: false },
  variant: { type: String, default: "compact" },
  demo: { type: Boolean, default: false },
});

const internalLevels = ref(Array.from({ length: 16 }, () => 0.2));
const internalEnergy = ref(0.2);
const uid = Math.random().toString(36).slice(2, 9);
let rafId = null;
let lastFrame = 0;

function startDemoLoop() {
  if (rafId) return;
  const tick = (time) => {
    if (props.demo && time - lastFrame > 42) {
      lastFrame = time;
      const t = time / 1000;
      const next = [];
      let total = 0;
      for (let i = 0; i < 16; i++) {
        const phrase = 0.5 + 0.5 * Math.sin(t * 0.68 + i * 0.17);
        const wave = Math.abs(Math.sin(t * (1.22 + i * 0.055) + i * 0.82));
        const value = clamp(0.16 + wave * 0.7 * (0.55 + 0.45 * phrase), 0.06, 0.96);
        next.push(value);
        total += value;
      }
      internalLevels.value = next;
      internalEnergy.value = total / 16;
    }
    rafId = requestAnimationFrame(tick);
  };
  rafId = requestAnimationFrame(tick);
}

function stopDemoLoop() {
  if (rafId) cancelAnimationFrame(rafId);
  rafId = null;
}

onMounted(() => {
  if (props.demo) startDemoLoop();
});

onBeforeUnmount(stopDemoLoop);

watch(
  () => props.demo,
  (value) => {
    if (value) startDemoLoop();
    else stopDemoLoop();
  },
);

const sourceLevels = computed(() => {
  const input = props.demo ? internalLevels.value : props.levels;
  return Array.from({ length: 16 }, (_, i) =>
    clamp(Number(input?.[i]) || 0.045, 0.02, 1),
  );
});

const displayEnergy = computed(() =>
  clamp(props.demo ? internalEnergy.value : Number(props.energy) || 0.05, 0.02, 1),
);

const isAnimating = computed(() => props.active || props.demo);
const style = computed(() => {
  if (["bars", "wave", "orbit", "dots"].includes(props.styleId)) return props.styleId;
  return "bars";
});

const barCount = computed(() => {
  if (props.variant === "panel") return 9;
  if (props.variant === "mini") return 5;
  return 6;
});

const bars = computed(() => {
  const count = barCount.value;
  const levels = sourceLevels.value;
  return Array.from({ length: count }, (_, index) => {
    const level = levels[Math.min(15, Math.floor((index / count) * 15 + 1))];
    const boost = index % 2 === 0 ? 1.1 : 0.84;
    return clamp(level * boost, 0.045, 1);
  });
});

function sampleLevel(position) {
  const levels = sourceLevels.value;
  const scaled = clamp(position, 0, 1) * (levels.length - 1);
  const low = Math.floor(scaled);
  const high = Math.min(levels.length - 1, low + 1);
  const mix = scaled - low;
  return levels[low] * (1 - mix) + levels[high] * mix;
}

function buildTopPoints() {
  const points = [];
  const count = 19;
  for (let i = 0; i < count; i++) {
    const x = (i / (count - 1)) * 120;
    const edge = Math.sin((i / (count - 1)) * Math.PI);
    const envelope = 0.38 + 0.62 * Math.pow(edge, 0.7);
    const level = sampleLevel(i / (count - 1));
    const y = 20 - (2.5 + level * 15.5) * envelope;
    points.push({ x, y });
  }
  return points;
}

function curveSegments(points) {
  if (points.length < 2) return "";
  let d = "";
  for (let i = 0; i < points.length - 1; i++) {
    const p0 = points[Math.max(0, i - 1)];
    const p1 = points[i];
    const p2 = points[i + 1];
    const p3 = points[Math.min(points.length - 1, i + 2)];
    const cp1x = p1.x + (p2.x - p0.x) / 6;
    const cp1y = p1.y + (p2.y - p0.y) / 6;
    const cp2x = p2.x - (p3.x - p1.x) / 6;
    const cp2y = p2.y - (p3.y - p1.y) / 6;
    d += ` C ${cp1x.toFixed(2)} ${cp1y.toFixed(2)}, ${cp2x.toFixed(2)} ${cp2y.toFixed(2)}, ${p2.x.toFixed(2)} ${p2.y.toFixed(2)}`;
  }
  return d;
}

const waveGeometry = computed(() => {
  const top = buildTopPoints();
  const reversed = top
    .slice()
    .reverse()
    .map((point) => ({ x: point.x, y: 40 - point.y }));
  const topPath = `M ${top[0].x.toFixed(2)} ${top[0].y.toFixed(2)}${curveSegments(top)}`;
  const bottomStart = reversed[0];
  const areaPath = `${topPath} L ${bottomStart.x.toFixed(2)} ${bottomStart.y.toFixed(2)}${curveSegments(reversed)} Z`;
  return { linePath: topPath, areaPath };
});

const dots = computed(() =>
  sourceLevels.value.map((level) => ({
    scale: 0.36 + level * 0.95,
    opacity: 0.26 + level * 0.7,
  })),
);
</script>

<template>
  <div
    class="wave-visual"
    :class="[
      `style-${style}`,
      `variant-${variant}`,
      { 'is-animating': isAnimating, 'is-live': demo },
    ]"
    :style="{ '--wave-energy': displayEnergy.toFixed(3) }"
    aria-hidden="true"
  >
    <template v-if="style === 'bars'">
      <div class="wave-bars">
        <span
          v-for="(level, index) in bars"
          :key="index"
          class="wave-bars__bar"
          :style="{
            height: `${Math.max(6, level * 100)}%`,
            opacity: 0.4 + level * 0.6,
            animationDelay: `${index * -0.16}s`,
          }"
        />
      </div>
    </template>

    <template v-else-if="style === 'wave'">
      <svg class="wave-line" viewBox="0 0 120 40" preserveAspectRatio="none">
        <defs>
          <linearGradient :id="`wave-fill-${uid}`" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="#a7c4ff" stop-opacity=".45" />
            <stop offset="55%" stop-color="#74f0d2" stop-opacity=".16" />
            <stop offset="100%" stop-color="#8aa7ff" stop-opacity="0" />
          </linearGradient>
          <linearGradient :id="`wave-stroke-${uid}`" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stop-color="#8aa7ff" stop-opacity=".2" />
            <stop offset="35%" stop-color="#a9d9ff" stop-opacity=".95" />
            <stop offset="68%" stop-color="#74f0d2" stop-opacity="1" />
            <stop offset="100%" stop-color="#bba2ff" stop-opacity=".25" />
          </linearGradient>
          <filter :id="`wave-glow-${uid}`" x="-20%" y="-80%" width="140%" height="260%">
            <feGaussianBlur stdDeviation="1.6" result="blur" />
            <feMerge>
              <feMergeNode in="blur" />
              <feMergeNode in="SourceGraphic" />
            </feMerge>
          </filter>
        </defs>
        <path :d="waveGeometry.areaPath" :fill="`url(#wave-fill-${uid})`" />
        <path
          :d="waveGeometry.linePath"
          fill="none"
          :stroke="`url(#wave-stroke-${uid})`"
          stroke-width="1.35"
          stroke-linecap="round"
          :filter="`url(#wave-glow-${uid})`"
        />
      </svg>
    </template>

    <template v-else-if="style === 'orbit'">
      <div class="orbit-stage">
        <span class="orbit-ring orbit-ring--outer"><i /></span>
        <span class="orbit-ring orbit-ring--mid"><i /></span>
        <span class="orbit-ring orbit-ring--inner"><i /></span>
        <span class="orbit-core" />
        <span class="orbit-haze" />
      </div>
    </template>

    <template v-else>
      <div class="wave-dots">
        <span
          v-for="(dot, index) in dots"
          :key="index"
          class="wave-dots__dot"
          :style="{
            transform: `scale(${dot.scale.toFixed(2)})`,
            opacity: dot.opacity.toFixed(2),
          }"
        />
      </div>
    </template>
  </div>
</template>

<style scoped>
.wave-visual {
  position: relative;
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}

.wave-bars {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 3px;
  width: 100%;
  height: 82%;
}

.wave-bars__bar {
  width: 3px;
  min-height: 3px;
  border-radius: 99px;
  background: linear-gradient(180deg, #eff5ff 0%, #9cb7ff 38%, #74f0d2 100%);
  box-shadow: 0 0 9px rgba(138, 167, 255, 0.34);
  transition: height 0.12s linear, opacity 0.2s ease;
  will-change: height;
}

.variant-panel .wave-bars {
  gap: 4px;
}

.variant-panel .wave-bars__bar {
  width: 4px;
}

.variant-mini .wave-bars {
  gap: 2px;
  height: 74%;
}

.variant-mini .wave-bars__bar {
  width: 2px;
}

.wave-line {
  width: 100%;
  height: 100%;
  overflow: visible;
}

.orbit-stage {
  position: relative;
  height: 94%;
  aspect-ratio: 1;
  max-width: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
}

.orbit-ring {
  position: absolute;
  left: 50%;
  top: 50%;
  border: 1px solid rgba(176, 198, 255, 0.16);
  border-radius: 50%;
  transform: translate(-50%, -50%);
}

.orbit-ring i {
  position: absolute;
  left: 50%;
  top: -2px;
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: #cfe2ff;
  box-shadow: 0 0 7px rgba(197, 220, 255, 0.7);
  transform: translateX(-50%);
}

.orbit-ring--outer {
  width: 96%;
  height: 96%;
  animation: orbit-spin 8.5s linear infinite;
}

.orbit-ring--outer i {
  background: #74f0d2;
  box-shadow: 0 0 9px rgba(116, 240, 210, 0.9);
}

.orbit-ring--mid {
  width: 69%;
  height: 69%;
  border-color: rgba(187, 162, 255, 0.2);
  animation: orbit-spin 5.4s linear infinite reverse;
}

.orbit-ring--mid i {
  width: 2px;
  height: 2px;
  background: #bba2ff;
}

.orbit-ring--inner {
  width: 42%;
  height: 42%;
  animation: orbit-spin 3.4s linear infinite;
}

.orbit-ring--inner i {
  width: 2px;
  height: 2px;
  background: #ffd5a3;
}

.orbit-core {
  width: calc(12px + var(--wave-energy) * 12px);
  height: calc(12px + var(--wave-energy) * 12px);
  border-radius: 50%;
  background: radial-gradient(circle at 35% 30%, #f7ffff, #74f0d2 45%, #6387ff 100%);
  box-shadow:
    0 0 14px rgba(116, 240, 210, 0.5),
    0 0 30px rgba(110, 140, 255, 0.18);
  transition: width 0.22s ease, height 0.22s ease;
}

.orbit-haze {
  position: absolute;
  left: 50%;
  top: 50%;
  width: 70%;
  height: 70%;
  transform: translate(-50%, -50%);
  border-radius: 50%;
  background: radial-gradient(circle, rgba(116, 240, 210, 0.08), transparent 68%);
  filter: blur(6px);
}

.wave-visual:not(.is-animating) .orbit-ring {
  animation-play-state: paused;
  opacity: 0.4;
}

.wave-visual:not(.is-animating) .orbit-core {
  opacity: 0.5;
}

.wave-dots {
  display: grid;
  grid-template-columns: repeat(8, 1fr);
  grid-template-rows: repeat(2, 1fr);
  gap: 5px;
  width: min(92%, 86px);
  height: min(72%, 36px);
}

.variant-panel .wave-dots {
  width: min(90%, 132px);
  height: 48px;
  gap: 7px;
}

.variant-mini .wave-dots {
  width: 38px;
  height: 20px;
  gap: 2.5px;
}

.wave-dots__dot {
  align-self: center;
  justify-self: center;
  width: 3px;
  height: 3px;
  border-radius: 50%;
  transition: transform 0.1s linear, opacity 0.16s linear;
  background: #a8c3ff;
  box-shadow: 0 0 6px rgba(138, 167, 255, 0.5);
}

.variant-panel .wave-dots__dot {
  width: 4px;
  height: 4px;
}

@keyframes orbit-spin {
  to {
    transform: translate(-50%, -50%) rotate(360deg);
  }
}
</style>
