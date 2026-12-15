<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { settings } from "../composables/useSettings";

const props = defineProps({
  items: { type: Array, default: () => [] },
  hint: { type: String, default: "" },
  vertical: { type: Boolean, default: false },
});

const emit = defineEmits(["activate"]);

const viewport = ref(null);
const measure = ref(null);
const scrolling = ref(false);
const duration = ref(16);
let resizeObserver = null;

const visibleItems = computed(() =>
  props.items.filter((item) => item && item.text).slice(0, 8),
);

const loopKey = computed(
  () =>
    `${visibleItems.value.map((item) => item.key || item.messageId || item.text).join("|")}|${
      scrolling.value ? "scroll" : "still"
    }|${props.vertical ? "vertical" : "horizontal"}`,
);

function updateMeasure() {
  if (!viewport.value || !measure.value) return;
  const contentRect = measure.value.getBoundingClientRect();
  const contentSize = props.vertical ? contentRect.height : contentRect.width;
  const viewportSize = props.vertical
    ? viewport.value.clientHeight
    : viewport.value.clientWidth;
  const canScroll =
    visibleItems.value.length > 1 && contentSize > viewportSize - 2;
  scrolling.value = canScroll && !settings.reduceMotion;
  const travel = contentSize + 28;
  duration.value = Math.min(46, Math.max(13, Math.round(travel / 34)));
}

watch(
  () => props.items,
  async () => {
    await nextTick();
    updateMeasure();
  },
  { deep: true },
);

watch(
  () => settings.reduceMotion,
  async () => {
    await nextTick();
    updateMeasure();
  },
);

watch(
  () => props.vertical,
  async () => {
    await nextTick();
    updateMeasure();
  },
);

onMounted(async () => {
  await nextTick();
  updateMeasure();
  resizeObserver = new ResizeObserver(updateMeasure);
  if (viewport.value) resizeObserver.observe(viewport.value);
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  resizeObserver = null;
});
</script>

<template>
  <div class="island-ticker" :class="{ 'is-vertical': vertical }">
    <div v-if="hint" class="ticker-hint">
      <span class="ticker-hint__spark" aria-hidden="true" />
      <span class="ticker-hint__text">{{ hint }}</span>
    </div>

    <div
      v-else
      ref="viewport"
      class="ticker-viewport"
      :class="{ 'is-scrolling': scrolling }"
    >
      <div
        :key="loopKey"
        class="ticker-track"
        :class="{
          'is-scrolling': scrolling,
          'is-static': !scrolling,
          'is-single': visibleItems.length === 1,
        }"
        :style="
          scrolling
            ? { animationDuration: `${duration}s` }
            : undefined
        "
      >
        <div
          v-for="copy in scrolling ? 2 : 1"
          :key="copy"
          class="ticker-group"
          :aria-hidden="copy === 2 ? 'true' : undefined"
        >
          <template v-for="item in visibleItems" :key="`${copy}-${item.key || item.text}`">
            <button
              v-if="item.messageId"
              type="button"
              class="ticker-item is-message"
              :class="`tone-${item.tone || 'normal'}`"
              :tabindex="copy === 2 ? -1 : 0"
              :aria-label="`查看：${item.fullText || item.text}`"
              @click.stop="emit('activate', item)"
            >
              <span class="ticker-item__dot" aria-hidden="true" />
              <span class="ticker-item__text">{{ item.text }}</span>
            </button>
            <span
              v-else
              class="ticker-item"
              :class="`tone-${item.tone || 'ambient'}`"
            >
              <span class="ticker-item__dot" aria-hidden="true" />
              <span class="ticker-item__text">{{ item.text }}</span>
            </span>
          </template>
        </div>
      </div>
    </div>

    <div ref="measure" class="ticker-measure" aria-hidden="true">
      <div class="ticker-group">
        <span
          v-for="item in visibleItems"
          :key="`measure-${item.key || item.text}`"
          class="ticker-item"
          :class="`tone-${item.tone || 'ambient'}`"
        >
          <span class="ticker-item__dot" aria-hidden="true" />
          <span class="ticker-item__text">{{ item.text }}</span>
        </span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.island-ticker {
  position: relative;
  display: flex;
  width: 100%;
  height: 100%;
  min-width: 0;
  align-items: center;
  overflow: hidden;
}

.ticker-viewport {
  position: relative;
  width: 100%;
  min-width: 0;
  overflow: hidden;
}

.ticker-viewport.is-scrolling {
  -webkit-mask-image: linear-gradient(
    90deg,
    transparent,
    #000 9px,
    #000 calc(100% - 9px),
    transparent
  );
  mask-image: linear-gradient(
    90deg,
    transparent,
    #000 9px,
    #000 calc(100% - 9px),
    transparent
  );
}

.ticker-track {
  display: flex;
  width: max-content;
  max-width: none;
  align-items: center;
  white-space: nowrap;
}

.ticker-track.is-static {
  width: 100%;
  max-width: 100%;
  overflow: hidden;
}

.ticker-track.is-static .ticker-group {
  width: 100%;
  padding-right: 0;
  overflow: hidden;
}

.ticker-track.is-scrolling {
  animation: island-ticker-scroll linear infinite;
  will-change: transform;
}

.island-ticker:hover .ticker-track.is-scrolling {
  animation-play-state: paused;
}

.ticker-group {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 21px;
  padding-right: 21px;
}

.ticker-item {
  display: inline-flex;
  min-width: 0;
  align-items: center;
  gap: 6px;
  flex: none;
  padding: 0;
  border: 0;
  color: rgba(222, 228, 246, 0.48);
  background: transparent;
  font-family: inherit;
  font-size: 10.5px;
  font-weight: 450;
  letter-spacing: 0.01em;
  line-height: 1;
  text-align: left;
  white-space: nowrap;
}

.ticker-item.is-message {
  cursor: pointer;
  color: rgba(235, 239, 252, 0.7);
  transition: color 0.17s ease;
}

.ticker-item.is-message:hover {
  color: rgba(255, 255, 255, 0.98);
}

.ticker-item__dot {
  width: 3px;
  height: 3px;
  flex: none;
  border-radius: 50%;
  background: rgba(138, 167, 255, 0.62);
  box-shadow: 0 0 6px rgba(138, 167, 255, 0.25);
}

.tone-urgent .ticker-item__dot {
  background: #ff93ad;
  box-shadow: 0 0 7px rgba(255, 122, 156, 0.42);
}

.tone-urgent {
  color: rgba(255, 193, 207, 0.82);
}

.tone-limited .ticker-item__dot {
  background: #ffd37a;
  box-shadow: 0 0 7px rgba(255, 204, 110, 0.32);
}

.tone-limited {
  color: rgba(255, 220, 160, 0.76);
}

.tone-ambient .ticker-item__dot {
  background: rgba(116, 240, 210, 0.58);
  box-shadow: 0 0 7px rgba(116, 240, 210, 0.24);
}

.tone-ambient {
  color: rgba(214, 231, 232, 0.44);
}

.tone-ambient .ticker-item__text {
  letter-spacing: 0.02em;
}

.ticker-track.is-static .ticker-item {
  min-width: 0;
  flex: 0 1 auto;
  overflow: hidden;
}

.ticker-track.is-static.is-single .ticker-item {
  width: 100%;
  flex: 1 1 auto;
}

.ticker-track.is-static .ticker-item__text {
  min-width: 0;
  flex: 1 1 auto;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ticker-hint {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 7px;
  color: rgba(235, 240, 253, 0.68);
  font-size: 10.5px;
  font-weight: 450;
  letter-spacing: 0.015em;
  line-height: 1;
  white-space: nowrap;
  animation: ticker-hint-in 0.18s ease both;
}

.ticker-hint__spark {
  width: 4px;
  height: 4px;
  flex: none;
  border-radius: 50%;
  background: #74f0d2;
  box-shadow: 0 0 8px rgba(116, 240, 210, 0.45);
}

.ticker-hint__text {
  overflow: hidden;
  text-overflow: ellipsis;
}

.ticker-measure {
  position: absolute;
  top: 0;
  left: 0;
  visibility: hidden;
  pointer-events: none;
  white-space: nowrap;
}

.island-ticker.is-vertical {
  flex-direction: column;
}

.is-vertical .ticker-hint {
  width: 100%;
  height: 100%;
  flex-direction: column;
  justify-content: flex-start;
  gap: 7px;
  white-space: nowrap;
}

.is-vertical .ticker-hint__text {
  max-height: 100%;
  writing-mode: vertical-rl;
  text-orientation: mixed;
  overflow: hidden;
  text-overflow: ellipsis;
}

.is-vertical .ticker-viewport {
  width: 100%;
  height: 100%;
  min-height: 0;
  flex: 1;
}

.is-vertical .ticker-viewport.is-scrolling {
  -webkit-mask-image: linear-gradient(
    180deg,
    transparent,
    #000 10px,
    #000 calc(100% - 10px),
    transparent
  );
  mask-image: linear-gradient(
    180deg,
    transparent,
    #000 10px,
    #000 calc(100% - 10px),
    transparent
  );
}

.is-vertical .ticker-track {
  width: 100%;
  height: max-content;
  flex-direction: column;
  align-items: center;
}

.is-vertical .ticker-track.is-static {
  height: 100%;
}

.is-vertical .ticker-track.is-static .ticker-group {
  width: 100%;
  height: 100%;
  padding-right: 0;
  padding-bottom: 0;
}

.is-vertical .ticker-track.is-scrolling {
  animation-name: island-ticker-scroll-vertical;
}

.is-vertical .ticker-group {
  width: 100%;
  flex-direction: column;
  gap: 17px;
  padding-right: 0;
  padding-bottom: 17px;
  align-items: center;
}

.is-vertical .ticker-item {
  flex-direction: column;
  align-items: center;
  gap: 5px;
  max-width: 100%;
  text-align: center;
  font-size: 10px;
  letter-spacing: 0.04em;
}

.is-vertical .ticker-item__text {
  max-height: 112px;
  writing-mode: vertical-rl;
  text-orientation: mixed;
  text-overflow: ellipsis;
  overflow: hidden;
}

.is-vertical .ticker-track.is-static.is-single .ticker-item__text {
  max-height: 100%;
}

.is-vertical .ticker-track.is-static .ticker-item {
  width: 100%;
  min-width: 0;
  height: auto;
  flex: 0 1 auto;
}

.is-vertical .ticker-track.is-static.is-single .ticker-item {
  height: 100%;
  flex: 1 1 auto;
  justify-content: center;
}

.is-vertical .ticker-measure {
  width: 100%;
}

.is-vertical .ticker-measure .ticker-group {
  height: auto;
  padding-bottom: 0;
}

@keyframes island-ticker-scroll-vertical {
  from {
    transform: translate3d(0, 0, 0);
  }
  to {
    transform: translate3d(0, -50%, 0);
  }
}

@keyframes island-ticker-scroll {
  from {
    transform: translate3d(0, 0, 0);
  }
  to {
    transform: translate3d(-50%, 0, 0);
  }
}

@keyframes ticker-hint-in {
  from {
    opacity: 0;
    transform: translateY(2px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@media (prefers-reduced-motion: reduce) {
  .ticker-track.is-scrolling {
    animation: none;
  }
}
</style>
