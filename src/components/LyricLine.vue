<script setup>
import ScrollingText from "./ScrollingText.vue";

defineProps({
  text: { type: String, default: "" },
  lineKey: { type: [String, Number], default: "" },
  vertical: { type: Boolean, default: false },
  large: { type: Boolean, default: false },
  // Timed lyrics scroll over the current line's timestamp range; plain titles
  // use a free-running marquee instead.
  timed: { type: Boolean, default: false },
  playing: { type: Boolean, default: true },
  elapsedMs: { type: Number, default: 0 },
  durationMs: { type: Number, default: 0 },
});
</script>

<template>
  <div
    class="lyric-line"
    :class="{ 'is-vertical': vertical, 'is-large': large }"
  >
    <Transition name="lyric-swap" mode="out-in">
      <span v-if="text" :key="lineKey || text" class="lyric-text">
        <ScrollingText
          v-if="!vertical"
          :text="text"
          :timed="timed"
          :playing="playing"
          :elapsed-ms="elapsedMs"
          :duration-ms="durationMs"
        />
        <template v-else>{{ text }}</template>
      </span>
      <span v-else key="empty" class="lyric-empty" aria-hidden="true">♪</span>
    </Transition>
  </div>
</template>

<style scoped>
.lyric-line {
  display: flex;
  width: 100%;
  min-width: 0;
  height: 100%;
  align-items: center;
  overflow: hidden;
  /* The fade lives in this element's horizontal padding, so glyphs stay fully
     opaque while scrolling text still dissolves before it reaches the clock /
     battery. The fade stops exactly where the text content begins. */
  padding: 0 6px;
  -webkit-mask-image: linear-gradient(
    90deg,
    transparent,
    #000 6px,
    #000 calc(100% - 6px),
    transparent
  );
  mask-image: linear-gradient(
    90deg,
    transparent,
    #000 6px,
    #000 calc(100% - 6px),
    transparent
  );
}

.lyric-text {
  display: block;
  width: 100%;
  height: 100%;
  color: var(--island-ink, #fff);
  font-size: 11.5px;
  font-weight: 500;
  letter-spacing: 0.015em;
  line-height: 1.15;
  text-align: center;
  text-overflow: ellipsis;
  text-shadow:
    0 1px 8px rgba(0, 0, 0, 0.6),
    0 0 16px rgba(var(--island-ink-rgb, 255, 255, 255), 0.1);
  white-space: nowrap;
}

.lyric-line.is-large .lyric-text {
  font-size: 13.5px;
  font-weight: 520;
}

.lyric-empty {
  display: block;
  width: 100%;
  color: rgba(var(--island-ink-rgb, 255, 255, 255), 0.42);
  font-size: 11px;
  text-align: center;
}

.lyric-swap-enter-active {
  transition:
    opacity 0.26s ease,
    transform 0.32s cubic-bezier(0.22, 1, 0.36, 1);
}

.lyric-swap-leave-active {
  transition:
    opacity 0.14s ease,
    transform 0.16s ease;
}

.lyric-swap-enter-from {
  opacity: 0;
  transform: translateY(5px);
}

.lyric-swap-leave-to {
  opacity: 0;
  transform: translateY(-4px);
}

.lyric-line.is-vertical {
  justify-content: center;
  -webkit-mask-image: linear-gradient(
    180deg,
    transparent,
    #000 8px,
    #000 calc(100% - 8px),
    transparent
  );
  mask-image: linear-gradient(
    180deg,
    transparent,
    #000 8px,
    #000 calc(100% - 8px),
    transparent
  );
}

.lyric-line.is-vertical .lyric-text {
  display: flex;
  width: auto;
  max-height: 100%;
  align-items: center;
  overflow: hidden;
  writing-mode: vertical-rl;
  text-orientation: mixed;
  text-overflow: ellipsis;
}

.lyric-line.is-vertical .lyric-empty {
  width: auto;
}
</style>
