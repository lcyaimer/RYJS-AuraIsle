<script setup>
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { settings } from "../composables/useSettings";

const props = defineProps({
  text: { type: String, default: "" },
  // timed: the scroll is anchored to the current lyric line, so pausing the
  // player freezes the text and seeking jumps to the matching position.
  timed: { type: Boolean, default: false },
  playing: { type: Boolean, default: true },
  elapsedMs: { type: Number, default: 0 },
  durationMs: { type: Number, default: 0 },
  active: { type: Boolean, default: true },
});

const viewport = ref(null);
const track = ref(null);
const scrolling = ref(false);
const distance = ref(0);

let animation = null;
let activeDuration = 0;
let observer = null;
let rebuildFrame = 0;
let buildToken = 0;

function cancelAnimation() {
  if (animation) {
    animation.cancel();
    animation = null;
  }
}

function clamp(value, min, max) {
  return Math.max(min, Math.min(max, value));
}

function measure() {
  if (!viewport.value || !track.value) return 0;
  const available = viewport.value.clientWidth;
  const content = track.value.scrollWidth;
  // A couple of pixels of breathing room avoids a permanently clipped glyph.
  return content > available + 1 ? Math.min(0, available - content - 2) : 0;
}

function scrollDuration() {
  const distancePx = Math.abs(distance.value);
  if (props.timed) {
    // The line's own timestamp range drives the scroll, so the last word is
    // reached right around the next line's timestamp. Very long instrumental
    // gaps are capped by currentLyricDurationMs.
    return clamp(
      Number(props.durationMs) || Math.max(1600, distancePx * 45),
      900,
      20000,
    );
  }
  // A free-running title marquee: readable speed, with a short hold at each
  // end so the beginning and ending are not swallowed by the edge fade.
  return clamp(distancePx * 46 + 2400, 5600, 18000);
}

function build() {
  const token = ++buildToken;
  cancelAnimation();
  if (!props.text || !props.active || settings.reduceMotion) {
    scrolling.value = false;
    if (track.value) track.value.style.transform = "";
    return;
  }
  distance.value = measure();
  if (distance.value >= -0.5) {
    scrolling.value = false;
    if (track.value) track.value.style.transform = "";
    return;
  }
  scrolling.value = true;
  activeDuration = scrollDuration();
  // Wait for the flex alignment class before animating, otherwise the track
  // starts from the centered position for one frame.
  nextTick(() => {
    if (token !== buildToken) return;
    if (!track.value || !props.text || !props.active) return;
    if (typeof track.value.animate !== "function") return;
    const frames = props.timed
      ? [
          { transform: "translate3d(0, 0, 0)" },
          { transform: `translate3d(${distance.value}px, 0, 0)` },
        ]
      : [
          { transform: "translate3d(0, 0, 0)", offset: 0 },
          { transform: "translate3d(0, 0, 0)", offset: 0.1 },
          {
            transform: `translate3d(${distance.value}px, 0, 0)`,
            offset: 0.9,
          },
          {
            transform: `translate3d(${distance.value}px, 0, 0)`,
            offset: 1,
          },
        ];
    animation = track.value.animate(frames, {
      duration: activeDuration,
      fill: "both",
      easing: "linear",
      iterations: props.timed ? 1 : Infinity,
    });
    syncAnimation();
  });
}

function syncAnimation() {
  if (!animation) return;
  if (props.timed) {
    const time = clamp(Number(props.elapsedMs) || 0, 0, activeDuration);
    animation.currentTime = time;
    if (props.playing && props.active) animation.play();
    else animation.pause();
    return;
  }
  if (props.active) animation.play();
  else animation.pause();
}

function scheduleBuild() {
  if (rebuildFrame) cancelAnimationFrame(rebuildFrame);
  rebuildFrame = requestAnimationFrame(() => {
    rebuildFrame = 0;
    build();
  });
}

watch(
  () => [props.text, props.timed, props.durationMs, props.active, settings.reduceMotion],
  () => scheduleBuild(),
  { flush: "post" },
);

watch(
  () => [props.elapsedMs, props.playing],
  () => syncAnimation(),
  { flush: "post" },
);

onMounted(() => {
  build();
  if (typeof ResizeObserver !== "undefined") {
    observer = new ResizeObserver(scheduleBuild);
    if (viewport.value) observer.observe(viewport.value);
    if (track.value) observer.observe(track.value);
  }
  if (document.fonts?.ready) {
    document.fonts.ready.then(scheduleBuild).catch(() => {});
  }
});

onBeforeUnmount(() => {
  if (rebuildFrame) cancelAnimationFrame(rebuildFrame);
  observer?.disconnect();
  observer = null;
  cancelAnimation();
});
</script>

<template>
  <span
    ref="viewport"
    class="scroll-text"
    :class="{ 'is-scrolling': scrolling, 'is-timed': timed }"
  >
    <span ref="track" class="scroll-text__track">{{ text }}</span>
  </span>
</template>

<style scoped>
.scroll-text {
  display: flex;
  width: 100%;
  height: 100%;
  min-width: 0;
  align-items: center;
  justify-content: center;
  /* The lyric wrapper (LyricLine) owns the clipping and edge fade. Letting the
     track paint into its padding is what puts the fade outside the glyphs. */
  overflow: visible;
}

.scroll-text.is-scrolling {
  justify-content: flex-start;
}

.scroll-text__track {
  display: inline-block;
  flex: none;
  white-space: nowrap;
  will-change: transform;
}

/* Scrolling text is clipped at the viewport edge, not faded. A gradient mask
   dimmed the characters entering / leaving the island and made the ends look
   washed out. */

</style>
