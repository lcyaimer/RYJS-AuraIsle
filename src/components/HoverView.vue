<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  BatteryMedium,
  BellRing,
  CircleHelp,
  Disc3,
  Gamepad2,
  Headphones,
  Keyboard,
  Laptop,
  Loader2,
  Mouse,
  NotebookPen,
  Pause,
  Play,
  Settings2,
  SkipBack,
  SkipForward,
  Volume1,
  Volume2,
  VolumeX,
  Wifi,
  Zap,
} from "lucide-vue-next";
import { useClock } from "../composables/useClock";
import { carouselDevice, idleDevices } from "../composables/useBattery";
import {
  nextTodayReminder,
  ringingAlert,
  todayPendingCount,
} from "../composables/useReminders";
import { formatTime } from "../lib/reminders";
import {
  canSeek,
  currentLyricDurationMs,
  currentLyricElapsedMs,
  currentLyricIndex,
  currentLyricText,
  effectiveDurationMs,
  lyricsState,
  mediaCoverUrl,
  mediaError,
  mediaProgress,
  mediaState,
  nextLyricText,
  playbackDurationLabel,
  playbackTimeLabel,
  previousLyricText,
  seekExternal,
  skipExternal,
  toggleExternalPlayback,
} from "../composables/useMedia";
import {
  appVolumeState,
  disposeAppVolumeControls,
  flushAppVolume,
  initAppVolumeControls,
  previewAppVolume,
  toggleAppMute,
} from "../composables/useAppVolume";
import { settings } from "../composables/useSettings";
import { formatDate, formatWeekday } from "../lib/utils";
// Resolved to a null stub in normal builds; see vite.config.js.
import { DevDeepseekBalanceChip } from "@dev-ai-balance";
import ScrollingText from "./ScrollingText.vue";

const emit = defineEmits(["open"]);

const clock = useClock();
const artworkFailed = ref(false);
const coverPreviewOpen = ref(false);
const coverAspect = ref(1);

const artworkSrc = computed(() => mediaCoverUrl.value);
watch(artworkSrc, () => {
  artworkFailed.value = false;
  coverAspect.value = 1;
  coverPreviewOpen.value = false;
});

function handleArtworkLoad(event) {
  const image = event?.target;
  const width = Number(image?.naturalWidth) || 0;
  const height = Number(image?.naturalHeight) || 0;
  if (width > 0 && height > 0) {
    coverAspect.value = Math.min(4, Math.max(0.25, width / height));
  }
}

// The hover strip keeps the cover small. Opening it into a larger floating
// preview shows the original image (including a wider video thumbnail) without
// changing the 600 × 156 native window or adding another WebView.
const coverPreviewStyle = computed(() => {
  const maxWidth = 220;
  const maxHeight = 124;
  const aspect = coverAspect.value || 1;
  let width = maxWidth;
  let height = maxWidth / aspect;
  if (height > maxHeight) {
    height = maxHeight;
    width = maxHeight * aspect;
  }
  return {
    width: `${Math.round(width)}px`,
    height: `${Math.round(height)}px`,
  };
});

const timeText = computed(() => {
  const date = clock.value;
  return `${String(date.getHours()).padStart(2, "0")}:${String(
    date.getMinutes(),
  ).padStart(2, "0")}`;
});
const dateText = computed(() => formatDate(clock.value));
const weekdayText = computed(() => formatWeekday(clock.value));
const latestReminder = computed(() => nextTodayReminder.value);
const latestReminderLabel = computed(() => {
  const reminder = latestReminder.value;
  if (!reminder) return "今天没有待提醒";
  const at = reminder.todayAt
    ? formatTime(reminder.todayAt)
    : reminder.nextFireAt
      ? formatTime(reminder.nextFireAt)
      : "";
  return at ? `${at} · ${reminder.title}` : reminder.title;
});
const primaryBattery = computed(() => carouselDevice.value);
const batteryIcons = {
  headphones: Headphones,
  mouse: Mouse,
  keyboard: Keyboard,
  gamepad: Gamepad2,
  watch: BatteryMedium,
  laptop: Laptop,
  device: CircleHelp,
};
const batteryIcon = computed(
  () => batteryIcons[primaryBattery.value?.kind] || BatteryMedium,
);
const batteryLow = computed(
  () => Number(primaryBattery.value?.battery) <= 20,
);
const batteryTitle = computed(() => {
  if (!idleDevices.value.length) return "未检测到带电量上报的外设";
  return idleDevices.value
    .map((device) => `${device.name} · ${device.battery}%`)
    .join("\n");
});
const showArtwork = computed(
  () => Boolean(artworkSrc.value) && !artworkFailed.value,
);
const progressPercent = computed(() =>
  Math.max(0, Math.min(1, mediaProgress.value)) * 100,
);
const lyricText = computed(() => currentLyricText.value || mediaState.title || "");
const hasLyrics = computed(() => lyricsState.lines.length > 0);
const lyricVisible = computed(
  () => settings.hoverLyricsEnabled && hasLyrics.value,
);
const islandLyricVisible = computed(
  () => settings.islandLyricsEnabled && hasLyrics.value,
);
const lyricChipText = computed(() => {
  if (lyricsState.loading) return "歌词";
  if (!hasLyrics.value) return "暂无歌词";
  return lyricVisible.value ? "歌词" : "歌词已关";
});
const statusText = computed(() => (mediaState.playing ? "正在播放" : "已暂停"));
const appVolumeIcon = computed(() => {
  if (!appVolumeState.found) return VolumeX;
  if (appVolumeState.muted || appVolumeState.level === 0) return VolumeX;
  if (appVolumeState.level < 45) return Volume1;
  return Volume2;
});
const appVolumeTitle = computed(() => {
  const name = mediaState.appName || "当前应用";
  if (!appVolumeState.found) return `${name} 暂无音频会话`;
  const level = appVolumeState.muted
    ? "已静音"
    : `${appVolumeState.level}%`;
  return `${name} 音量 ${level}`;
});
const appVolumeFill = computed(() => `${appVolumeState.level}%`);
const appVolumeValue = computed(() => {
  if (!appVolumeState.found) return "--";
  if (appVolumeState.muted) return "静音";
  return appVolumeState.level;
});

onMounted(() => {
  initAppVolumeControls();
});

onBeforeUnmount(() => {
  disposeAppVolumeControls();
});

function openTab(tab) {
  emit("open", tab);
}

function handleAppVolumeInput(event) {
  previewAppVolume(event.target.value);
}

function handleAppVolumeChange(event) {
  flushAppVolume(event.target.value);
}

function toggleLyrics() {
  if (!hasLyrics.value) return;
  settings.hoverLyricsEnabled = !settings.hoverLyricsEnabled;
}

function toggleIslandLyrics() {
  if (!hasLyrics.value) return;
  settings.islandLyricsEnabled = !settings.islandLyricsEnabled;
}

async function handleProgressClick(event) {
  if (!canSeek.value || !effectiveDurationMs.value) return;
  const rect = event.currentTarget.getBoundingClientRect();
  const ratio = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
  await seekExternal(ratio * effectiveDurationMs.value);
}

</script>

<template>
  <div class="island-view hover-view">
    <header class="hover-topline">
      <span class="hover-state">
        <i :class="{ playing: mediaState.playing }" />
        <span>{{ mediaState.available ? statusText : "灵屿Aura Isle" }}</span>
        <template v-if="mediaState.available">
          <span class="top-sep">/</span>
          <span class="top-source">{{ mediaState.appName || "系统媒体" }}</span>
          <span v-if="lyricsState.loading" class="top-chip">
            <Loader2 :size="7" class="animate-spin-slow" />
            歌词
          </span>
          <span
            v-else-if="hasLyrics"
            class="top-chip"
            :class="{ 'is-on': lyricVisible }"
          >
            {{ lyricChipText }}
          </span>
          <span v-else class="top-chip">暂无歌词</span>
          <span v-if="mediaState.positionEstimated" class="top-chip">自动同步</span>
        </template>
      </span>

      <span class="hover-topright">
        <span class="top-date">{{ dateText }} {{ weekdayText }}</span>
        <span class="top-time font-tabular">{{ timeText }}</span>
        <span v-if="primaryBattery" class="top-battery-slot">
          <Transition name="battery-chip" mode="out-in">
            <span
              :key="primaryBattery.id"
              class="top-battery"
              :class="{ 'is-low': batteryLow }"
              :title="batteryTitle"
              data-no-drag
            >
              <component :is="batteryIcon" :size="12" :stroke-width="1.8" />
              <span class="font-tabular">{{ primaryBattery.battery }}%</span>
            </span>
          </Transition>
        </span>
        <Wifi :size="11" :stroke-width="1.8" class="top-signal" />
        <component
          :is="DevDeepseekBalanceChip"
          v-if="DevDeepseekBalanceChip"
          @open-settings="openTab('settings')"
        />
      </span>
    </header>

    <template v-if="mediaState.available">
      <div class="hover-body" :class="{ 'is-solo': !lyricVisible }">
        <div
          class="cover-cluster"
          @mouseenter="coverPreviewOpen = true"
          @mouseleave="coverPreviewOpen = false"
        >
          <div class="hover-cover">
            <img
              v-if="showArtwork"
              :src="artworkSrc"
              alt=""
              draggable="false"
              referrerpolicy="no-referrer"
              @load="handleArtworkLoad"
              @error="artworkFailed = true"
            />
            <div v-else class="hover-cover__fallback">
              <Disc3 :size="24" :stroke-width="1.3" />
              <span class="cover-eq" :class="{ 'is-playing': mediaState.playing }">
                <i /><i /><i /><i />
              </span>
            </div>
          </div>
          <Transition name="cover-preview">
            <div
              v-if="coverPreviewOpen && showArtwork"
              class="cover-preview"
              :style="coverPreviewStyle"
              aria-hidden="true"
            >
              <img
                :src="artworkSrc"
                alt=""
                draggable="false"
                referrerpolicy="no-referrer"
                @error="artworkFailed = true"
              />
            </div>
          </Transition>
        </div>

        <div class="hover-main">
          <div class="hover-title">{{ mediaState.title || "未命名曲目" }}</div>
          <div class="hover-artist">
            {{ mediaState.artist || "未知歌手" }}
            <span v-if="mediaState.album" class="album">· {{ mediaState.album }}</span>
          </div>

          <div
            class="hover-progress"
            :class="{ 'is-static': !canSeek }"
            data-no-drag
            @click.stop="handleProgressClick"
          >
            <span class="time font-tabular">{{ playbackTimeLabel }}</span>
            <span class="track">
              <span class="fill" :style="{ width: `${progressPercent}%` }" />
              <span class="knob" :style="{ left: `${progressPercent}%` }" />
            </span>
            <span class="time font-tabular">{{ playbackDurationLabel }}</span>
          </div>

          <div
            class="hover-volume"
            :class="{
              'is-unavailable': !appVolumeState.found,
              'is-muted': appVolumeState.muted,
            }"
            data-no-drag
            @click.stop
          >
            <button
              type="button"
              class="vol-btn"
              :disabled="!appVolumeState.found"
              :title="appVolumeTitle"
              @click.stop="toggleAppMute"
            >
              <component :is="appVolumeIcon" :size="12" :stroke-width="1.8" />
            </button>
            <input
              class="vol-range"
              type="range"
              min="0"
              max="100"
              step="1"
              :style="{ '--vol-fill': appVolumeFill }"
              :value="appVolumeState.level"
              :disabled="!appVolumeState.found"
              :title="appVolumeTitle"
              aria-label="应用音量"
              @input="handleAppVolumeInput"
              @change="handleAppVolumeChange"
            />
            <span class="vol-num font-tabular">{{ appVolumeValue }}</span>
          </div>
          <span v-if="mediaError" class="media-error">{{ mediaError }}</span>
        </div>

        <div v-if="lyricVisible" class="hover-lyrics">
          <span class="lyric-line lyric-line--prev">{{ previousLyricText || " " }}</span>
          <span class="lyric-line lyric-line--current">
            <ScrollingText
              :key="`${currentLyricIndex}-${lyricText}`"
              :text="lyricText"
              :timed="hasLyrics"
              :playing="mediaState.playing"
              :elapsed-ms="currentLyricElapsedMs"
              :duration-ms="currentLyricDurationMs"
            />
          </span>
          <span class="lyric-line lyric-line--next">{{ nextLyricText || " " }}</span>
        </div>
      </div>

      <footer class="hover-footer">
        <button
          type="button"
          class="word-button"
          :class="{ active: lyricVisible, disabled: !hasLyrics }"
          :title="
            hasLyrics
              ? lyricVisible
                ? '隐藏大岛歌词'
                : '显示大岛歌词'
              : '这首歌暂无歌词'
          "
          data-no-drag
          @click.stop="toggleLyrics"
        >
          词
        </button>

        <div class="hover-controls" data-no-drag @click.stop>
          <button
            type="button"
            class="ctrl-btn"
            :disabled="!mediaState.canPrevious"
            title="上一首"
            @click="skipExternal(-1)"
          >
            <SkipBack :size="13" :stroke-width="1.9" />
          </button>
          <button
            type="button"
            class="play-btn"
            :class="{ 'is-playing': mediaState.playing }"
            :disabled="!mediaState.canToggle"
            :title="mediaState.playing ? '暂停' : '播放'"
            @click="toggleExternalPlayback"
          >
            <Pause v-if="mediaState.playing" :size="14" fill="currentColor" />
            <Play v-else :size="14" fill="currentColor" class="play-offset" />
          </button>
          <button
            type="button"
            class="ctrl-btn"
            :disabled="!mediaState.canNext"
            title="下一首"
            @click="skipExternal(1)"
          >
            <SkipForward :size="13" :stroke-width="1.9" />
          </button>
        </div>

        <div class="footer-right" data-no-drag @click.stop>
          <button
            type="button"
            class="island-lyrics-button"
            :class="{ active: islandLyricVisible, muted: !hasLyrics }"
            :disabled="!hasLyrics"
            :title="
              islandLyricVisible ? '隐藏主岛歌词' : '在主岛显示歌词'
            "
            @click.stop="toggleIslandLyrics"
          >
            <span class="lyric-dot" />
            岛上歌词
          </button>
          <button
            type="button"
            class="round-btn"
            :class="{ 'is-ringing': ringingAlert }"
            :title="ringingAlert ? '提醒响铃中，打开提醒中心' : '打开提醒中心'"
            @click.stop="openTab('messages')"
          >
            <BellRing :size="13" :stroke-width="1.8" />
            <span v-if="todayPendingCount" class="quick-badge font-tabular">
              {{ todayPendingCount > 9 ? "9+" : todayPendingCount }}
            </span>
          </button>
          <button
            type="button"
            class="round-btn"
            title="打开记事本"
            @click.stop="openTab('notes')"
          >
            <NotebookPen :size="13" :stroke-width="1.8" />
          </button>
          <button
            type="button"
            class="round-btn"
            title="打开设置"
            @click.stop="openTab('settings')"
          >
            <Settings2 :size="13" :stroke-width="1.8" />
          </button>
        </div>
      </footer>
    </template>

    <template v-else>
      <div class="hover-idle">
        <div class="hover-clock">
          <div class="hover-time font-tabular">{{ timeText }}</div>
          <div class="hover-date">{{ dateText }} · {{ weekdayText }}</div>
        </div>

        <div class="hover-idle__main">
          <div class="idle-eyebrow">
            <span>灵屿Aura Isle</span>
            <span class="idle-rule" aria-hidden="true" />
            <span>
              {{ todayPendingCount ? `今天 ${todayPendingCount} 个提醒` : "今天暂无提醒" }}
            </span>
          </div>
          <div class="idle-latest" :class="{ 'is-empty': !latestReminder }">
            <Zap
              v-if="latestReminder?.level === 'critical'"
              :size="11"
              fill="currentColor"
              class="latest-icon"
            />
            <BellRing v-else-if="latestReminder" :size="11" class="latest-icon" />
            {{ latestReminderLabel }}
          </div>
        </div>

        <div class="quick-grid" data-no-drag @click.stop>
          <button type="button" class="quick-tile" @click="openTab('messages')">
            <BellRing :size="14" :stroke-width="1.8" />
            <span>提醒</span>
          </button>
          <button type="button" class="quick-tile" @click="openTab('notes')">
            <NotebookPen :size="14" :stroke-width="1.8" />
            <span>记事本</span>
          </button>
          <button type="button" class="quick-tile" @click="openTab('settings')">
            <Settings2 :size="14" :stroke-width="1.8" />
            <span>设置</span>
          </button>
        </div>
      </div>
    </template>
  </div>
</template>

<style scoped>
.hover-view {
  display: flex;
  height: 100%;
  flex-direction: column;
  padding: 9px 16px 8px;
  cursor: default;
  animation: hover-arrive 0.22s cubic-bezier(0.22, 1, 0.36, 1);
}

.hover-topline {
  display: flex;
  height: 17px;
  flex: none;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  white-space: nowrap;
}

.hover-state {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 4px;
  overflow: hidden;
  color: rgba(var(--island-ink-rgb), 0.42);
  font-size: 8px;
  font-weight: 600;
  letter-spacing: 0.07em;
  text-transform: uppercase;
}

.hover-state i {
  width: 4px;
  height: 4px;
  flex: none;
  border-radius: 50%;
  background: rgba(var(--island-ink-rgb), 0.28);
}

.hover-state i.playing {
  background: var(--island-accent, #74f0d2);
  box-shadow: 0 0 7px var(--island-glow, rgba(116, 240, 210, 0.7));
  animation: breathe 2s ease-in-out infinite;
}

.top-sep {
  opacity: 0.35;
}

.top-source {
  overflow: hidden;
  max-width: 84px;
  text-overflow: ellipsis;
}

.top-chip {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 2px;
  padding: 1px 4px;
  border: 1px solid rgba(var(--island-ink-rgb), 0.08);
  border-radius: 4px;
  color: rgba(var(--island-ink-rgb), 0.34);
  font-size: 6.5px;
  letter-spacing: 0.05em;
}

.top-chip.is-on {
  color: var(--island-accent, #a8bcff);
  border-color: rgba(var(--island-ink-rgb), 0.1);
}

.hover-topright {
  display: flex;
  flex: none;
  align-items: center;
  gap: 7px;
  color: rgba(var(--island-ink-rgb), 0.4);
  font-size: 8.5px;
  letter-spacing: 0.02em;
}

.top-date {
  color: rgba(var(--island-ink-rgb), 0.34);
}

.top-time {
  color: rgba(var(--island-ink-rgb), 0.82);
  font-size: 12px;
  font-weight: 650;
  letter-spacing: -0.02em;
}

.top-signal {
  color: rgba(var(--island-ink-rgb), 0.5);
}

.top-battery-slot {
  display: inline-flex;
  min-width: 44px;
  flex: none;
  align-items: center;
  justify-content: flex-end;
}

.top-battery {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 3px;
  color: rgba(var(--island-ink-rgb), 0.46);
  font-size: 8.5px;
  letter-spacing: 0.01em;
}

.battery-chip-enter-active,
.battery-chip-leave-active {
  transition:
    opacity 0.2s ease,
    transform 0.2s ease;
}

.battery-chip-enter-from {
  opacity: 0;
  transform: translateY(3px);
}

.battery-chip-leave-to {
  opacity: 0;
  transform: translateY(-3px);
}

.reduce-motion .battery-chip-enter-active,
.reduce-motion .battery-chip-leave-active {
  transition-duration: 0.01s;
}

.top-battery svg {
  color: rgba(var(--island-ink-rgb), 0.38);
}

.top-battery.is-low {
  color: rgba(255, 139, 162, 0.85);
}

.top-battery.is-low svg {
  color: rgba(255, 139, 162, 0.72);
}

.top-gear {
  display: inline-flex;
  width: 18px;
  height: 18px;
  align-items: center;
  justify-content: center;
  margin-left: 1px;
  border-radius: 50%;
  color: rgba(var(--island-ink-rgb), 0.5);
  transition: all 0.16s ease;
}

.top-gear:hover {
  color: rgba(var(--island-ink-rgb), 0.95);
  background: rgba(var(--island-ink-rgb), 0.08);
  transform: rotate(20deg);
}

.hover-body {
  display: flex;
  min-height: 0;
  flex: 1;
  align-items: center;
  gap: 14px;
  padding: 5px 0 2px 2px;
}

.cover-cluster {
  position: relative;
  width: 72px;
  height: 72px;
  flex: none;
}

.hover-cover {
  position: relative;
  width: 72px;
  height: 72px;
  flex: none;
  overflow: hidden;
  border-radius: 18px;
  background: rgba(var(--island-ink-rgb), 0.06);
  box-shadow:
    0 10px 24px -14px rgba(0, 0, 0, 0.9),
    0 0 0 1px rgba(var(--island-ink-rgb), 0.09);
}

/* Hovering the small cover opens the source image at its own aspect ratio.
   The panel is a child of the 72 px cover cluster, so moving the pointer onto
   the preview keeps the cluster hovered instead of closing it. */
.cover-preview {
  position: absolute;
  left: 0;
  top: 50%;
  z-index: 30;
  padding: 4px;
  border: 1px solid rgba(var(--island-ink-rgb), 0.14);
  border-radius: 16px;
  background: rgba(7, 8, 14, 0.92);
  box-shadow:
    0 22px 46px -16px rgba(0, 0, 0, 0.92),
    0 0 0 1px rgba(0, 0, 0, 0.28);
  pointer-events: auto;
  transform: translateY(-50%);
  transform-origin: left center;
  backdrop-filter: blur(18px);
  -webkit-backdrop-filter: blur(18px);
}

.cover-preview img {
  display: block;
  width: 100%;
  height: 100%;
  border-radius: 12px;
  background: rgba(var(--island-ink-rgb), 0.04);
  object-fit: contain;
}

.cover-preview-enter-active,
.cover-preview-leave-active {
  transition:
    opacity 0.16s ease,
    transform 0.16s cubic-bezier(0.22, 1, 0.36, 1);
}

.cover-preview-enter-from,
.cover-preview-leave-to {
  opacity: 0;
  transform: translateY(-50%) scale(0.93);
}

.reduce-motion .cover-preview-enter-active,
.reduce-motion .cover-preview-leave-active {
  transition-duration: 0.01s;
}

.hover-cover img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.hover-cover__fallback {
  display: flex;
  width: 100%;
  height: 100%;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  color: rgba(var(--island-ink-rgb), 0.4);
  background:
    radial-gradient(circle at 28% 22%, rgba(var(--island-ink-rgb), 0.12), transparent 55%),
    rgba(var(--island-ink-rgb), 0.035);
}

.cover-eq {
  display: flex;
  height: 10px;
  align-items: flex-end;
  gap: 1.5px;
}

.cover-eq i {
  width: 2px;
  height: 4px;
  border-radius: 99px;
  background: rgba(var(--island-ink-rgb), 0.45);
}

.cover-eq i:nth-child(2) {
  height: 8px;
}

.cover-eq i:nth-child(3) {
  height: 6px;
}

.cover-eq i:nth-child(4) {
  height: 9px;
}

.cover-eq.is-playing i {
  background: var(--island-accent, #74f0d2);
  animation: cover-bars 0.9s ease-in-out infinite;
}

.cover-eq.is-playing i:nth-child(2) {
  animation-delay: -0.22s;
}

.cover-eq.is-playing i:nth-child(3) {
  animation-delay: -0.48s;
}

.cover-eq.is-playing i:nth-child(4) {
  animation-delay: -0.66s;
}

.hover-main {
  display: flex;
  width: 190px;
  min-width: 0;
  flex: none;
  flex-direction: column;
  justify-content: center;
}

/* With the lyric column hidden, the title and progress bar take its width
   instead of leaving an empty reserved block. */
.hover-body.is-solo .hover-main {
  width: auto;
  flex: 1;
}

.hover-title {
  overflow: hidden;
  color: var(--island-ink);
  font-size: 16px;
  font-weight: 620;
  letter-spacing: -0.035em;
  line-height: 1.2;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hover-artist {
  overflow: hidden;
  margin-top: 2px;
  color: rgba(var(--island-ink-rgb), 0.44);
  font-size: 9px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.album {
  color: rgba(var(--island-ink-rgb), 0.26);
}

.hover-progress {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 9px;
  cursor: pointer;
}

.hover-progress.is-static {
  cursor: default;
}

.hover-progress.is-static:hover .knob {
  opacity: 0;
}

.hover-progress .time {
  flex: none;
  color: rgba(var(--island-ink-rgb), 0.36);
  font-size: 7.5px;
  letter-spacing: 0.02em;
}

.track {
  position: relative;
  height: 2.5px;
  flex: 1;
  border-radius: 99px;
  background: rgba(var(--island-ink-rgb), 0.1);
}

.fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: linear-gradient(
    90deg,
    rgba(var(--island-ink-rgb), 0.6),
    var(--island-accent, #74f0d2)
  );
  transition: width 0.22s linear;
}

.knob {
  position: absolute;
  top: 50%;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--island-ink);
  box-shadow: 0 0 7px var(--island-glow, rgba(116, 240, 210, 0.55));
  transform: translate(-50%, -50%);
  opacity: 0;
  transition: opacity 0.15s ease;
}

.hover-progress:hover .knob {
  opacity: 1;
}

/* Per-app volume: same slider semantics as the Windows volume mixer, for the
   app that currently owns the media session. */
.hover-volume {
  display: flex;
  height: 14px;
  align-items: center;
  gap: 5px;
  margin-top: 7px;
  color: rgba(var(--island-ink-rgb), 0.5);
  transition: opacity 0.16s ease;
}

.hover-volume.is-unavailable {
  opacity: 0.34;
}

.vol-btn {
  display: inline-flex;
  width: 14px;
  height: 14px;
  flex: none;
  align-items: center;
  justify-content: center;
  color: inherit;
  transition: color 0.16s ease;
}

.vol-btn:hover:not(:disabled) {
  color: var(--island-ink);
}

.vol-btn:disabled {
  cursor: default;
}

.vol-range {
  min-width: 0;
  height: 14px;
  flex: 1;
  margin: 0;
  appearance: none;
  -webkit-appearance: none;
  background: transparent;
  cursor: pointer;
}

.vol-range::-webkit-slider-runnable-track {
  height: 2.5px;
  border-radius: 99px;
  background: linear-gradient(
    90deg,
    rgba(var(--island-ink-rgb), 0.55),
    rgba(var(--island-ink-rgb), 0.55) var(--vol-fill, 100%),
    rgba(var(--island-ink-rgb), 0.1) var(--vol-fill, 100%),
    rgba(var(--island-ink-rgb), 0.1)
  );
}

.vol-range::-webkit-slider-thumb {
  width: 7px;
  height: 7px;
  margin-top: -2.25px;
  border-radius: 50%;
  appearance: none;
  -webkit-appearance: none;
  background: var(--island-ink);
  box-shadow: 0 0 6px var(--island-glow, rgba(116, 240, 210, 0.55));
  opacity: 0.8;
  transition: opacity 0.15s ease, transform 0.15s ease;
}

.vol-range:hover::-webkit-slider-thumb,
.vol-range:focus-visible::-webkit-slider-thumb {
  opacity: 1;
  transform: scale(1.15);
}

.vol-range:disabled {
  cursor: default;
}

.hover-volume.is-muted .vol-range::-webkit-slider-runnable-track {
  opacity: 0.55;
}

.vol-num {
  width: 20px;
  flex: none;
  color: rgba(var(--island-ink-rgb), 0.36);
  font-size: 7.5px;
  text-align: right;
}

.media-error {
  overflow: hidden;
  margin-top: 3px;
  color: rgba(255, 158, 179, 0.8);
  font-size: 7px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hover-lyrics {
  display: flex;
  min-width: 0;
  flex: 1;
  align-self: stretch;
  flex-direction: column;
  justify-content: center;
  gap: 4px;
  padding: 0 6px 0 16px;
  border-left: 1px solid rgba(var(--island-ink-rgb), 0.07);
}

.lyric-line {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition: color 0.2s ease, opacity 0.2s ease;
}

.lyric-line--prev {
  color: rgba(var(--island-ink-rgb), 0.24);
  font-size: 8.5px;
  letter-spacing: 0.01em;
}

.lyric-line--current {
  display: flex;
  min-height: 17px;
  align-items: center;
  /* Same trick as the compact island: the 6 px edge fade sits in the 6 px
     padding, so glyphs stay fully opaque and scrolling text fades out before
     it reaches the column border. */
  padding: 0 6px;
  margin: 0 -6px;
  color: var(--island-ink);
  font-size: 13px;
  font-weight: 600;
  letter-spacing: -0.015em;
  line-height: 1.25;
  text-shadow: 0 1px 14px var(--island-glow, rgba(255, 255, 255, 0.12));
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

.lyric-line--current :deep(.scroll-text) {
  height: 1.35em;
}

.lyric-line--next {
  color: rgba(var(--island-ink-rgb), 0.28);
  font-size: 9px;
}

.hover-lyrics--empty {
  align-items: flex-start;
}

.lyric-off {
  color: rgba(var(--island-ink-rgb), 0.3);
  font-size: 9px;
}

.hover-footer {
  position: relative;
  display: flex;
  height: 27px;
  flex: none;
  align-items: center;
  gap: 10px;
}

.word-button {
  width: 30px;
  height: 24px;
  flex: none;
  border-radius: 7px;
  color: rgba(var(--island-ink-rgb), 0.4);
  background: rgba(var(--island-ink-rgb), 0.04);
  font-size: 10px;
  font-weight: 600;
  transition: all 0.16s ease;
}

.word-button:hover:not(.disabled) {
  color: rgba(var(--island-ink-rgb), 0.9);
  background: rgba(var(--island-ink-rgb), 0.09);
}

.word-button.active {
  color: var(--island-accent, #a8bcff);
  background: rgba(var(--island-ink-rgb), 0.07);
}

.word-button.disabled {
  opacity: 0.28;
  cursor: default;
}

/* The two footer sides have different widths, so `margin: auto` centered the
   transport inside the leftover gap rather than inside the card. Pin it to the
   card's true center instead. */
.hover-controls {
  position: absolute;
  left: 50%;
  display: flex;
  align-items: center;
  gap: 2px;
  transform: translateX(-50%);
}

.ctrl-btn {
  display: inline-flex;
  width: 26px;
  height: 26px;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  color: rgba(var(--island-ink-rgb), 0.62);
  transition: all 0.16s ease;
}

.ctrl-btn:hover:not(:disabled) {
  color: var(--island-ink);
  background: rgba(var(--island-ink-rgb), 0.07);
}

.ctrl-btn:disabled {
  opacity: 0.22;
  cursor: default;
}

.play-btn {
  display: inline-flex;
  width: 30px;
  height: 30px;
  align-items: center;
  justify-content: center;
  margin: 0 3px;
  border-radius: 50%;
  color: var(--island-contrast, #0b0c13);
  background: var(--island-ink);
  box-shadow: 0 4px 14px -6px rgba(0, 0, 0, 0.7);
  transition: transform 0.16s ease, filter 0.16s ease;
}

.play-btn:hover:not(:disabled) {
  transform: scale(1.06);
  filter: brightness(1.04);
}

.play-btn:active:not(:disabled) {
  transform: scale(0.94);
}

.play-btn.is-playing {
  color: var(--island-ink);
  background: rgba(var(--island-ink-rgb), 0.12);
  box-shadow: 0 0 0 1px rgba(var(--island-ink-rgb), 0.08) inset;
}

.play-btn:disabled {
  opacity: 0.35;
  cursor: default;
}

.play-offset {
  transform: translateX(1px);
}

.footer-right {
  display: flex;
  flex: none;
  align-items: center;
  gap: 4px;
  margin-left: auto;
}

.island-lyrics-button {
  display: inline-flex;
  height: 22px;
  align-items: center;
  gap: 4px;
  padding: 0 8px;
  border: 1px solid rgba(var(--island-ink-rgb), 0.07);
  border-radius: 99px;
  color: rgba(var(--island-ink-rgb), 0.36);
  background: rgba(var(--island-ink-rgb), 0.035);
  font-size: 7.5px;
  letter-spacing: 0.02em;
  transition: all 0.16s ease;
}

.island-lyrics-button:hover:not(:disabled) {
  color: rgba(var(--island-ink-rgb), 0.85);
  border-color: rgba(var(--island-ink-rgb), 0.14);
}

.island-lyrics-button.active {
  color: var(--island-accent, #a8bcff);
  border-color: rgba(var(--island-ink-rgb), 0.12);
}

.island-lyrics-button.muted {
  opacity: 0.35;
  cursor: default;
}

.lyric-dot {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: currentColor;
  box-shadow: 0 0 5px currentColor;
}

.round-btn {
  position: relative;
  display: inline-flex;
  width: 22px;
  height: 22px;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  color: rgba(var(--island-ink-rgb), 0.45);
  transition: all 0.16s ease;
}

.round-btn:hover {
  color: rgba(var(--island-ink-rgb), 0.95);
  background: rgba(var(--island-ink-rgb), 0.08);
}

.round-btn.is-ringing {
  color: #ffd4df;
  background: rgba(255, 110, 148, 0.16);
  animation: hover-bell-ring 1.5s ease-in-out infinite;
}

@keyframes hover-bell-ring {
  0%,
  58%,
  100% {
    transform: rotate(0deg);
  }
  64% {
    transform: rotate(12deg);
  }
  70% {
    transform: rotate(-10deg);
  }
  76% {
    transform: rotate(7deg);
  }
  82% {
    transform: rotate(-4deg);
  }
}

.quick-badge {
  position: absolute;
  top: -3px;
  right: -3px;
  min-width: 12px;
  height: 12px;
  padding: 0 3px;
  border: 1.5px solid rgba(8, 8, 13, 0.7);
  border-radius: 99px;
  color: #0a0e19;
  background: #a8bcff;
  font-size: 6px;
  font-weight: 700;
  line-height: 9px;
  text-align: center;
}

/* Idle ------------------------------------------------------------------ */
.hover-idle {
  display: flex;
  min-height: 0;
  flex: 1;
  align-items: center;
  gap: 18px;
  padding: 2px 2px 0;
}

.hover-clock {
  display: flex;
  width: 146px;
  flex: none;
  flex-direction: column;
  justify-content: center;
}

.hover-time {
  color: var(--island-ink);
  font-size: 40px;
  font-weight: 600;
  letter-spacing: -0.07em;
  line-height: 1;
}

.hover-date {
  margin-top: 6px;
  color: rgba(var(--island-ink-rgb), 0.36);
  font-size: 9px;
  letter-spacing: 0.04em;
}

.hover-idle__main {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  justify-content: center;
  padding-left: 16px;
  border-left: 1px solid rgba(var(--island-ink-rgb), 0.08);
}

.idle-eyebrow {
  display: flex;
  align-items: center;
  gap: 6px;
  color: rgba(var(--island-ink-rgb), 0.3);
  font-size: 7.5px;
  font-weight: 600;
  letter-spacing: 0.13em;
}

.idle-rule {
  width: 16px;
  height: 1px;
  background: linear-gradient(90deg, rgba(var(--island-ink-rgb), 0.16), transparent);
}

.idle-latest {
  display: flex;
  overflow: hidden;
  align-items: center;
  gap: 5px;
  margin-top: 7px;
  color: rgba(var(--island-ink-rgb), 0.82);
  font-size: 13px;
  font-weight: 520;
  letter-spacing: -0.01em;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.idle-latest.is-empty {
  color: rgba(var(--island-ink-rgb), 0.28);
  font-size: 10px;
}

.latest-icon {
  flex: none;
  color: var(--island-accent, #ff8fae);
}

.quick-grid {
  display: grid;
  width: 168px;
  flex: none;
  grid-template-columns: repeat(3, 1fr);
  gap: 5px;
}

.quick-tile {
  display: flex;
  height: 35px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 2px;
  border: 1px solid rgba(var(--island-ink-rgb), 0.07);
  border-radius: 9px;
  color: rgba(var(--island-ink-rgb), 0.4);
  background: rgba(var(--island-ink-rgb), 0.03);
  font-size: 6.5px;
  transition: all 0.16s ease;
}

.quick-tile:hover {
  color: rgba(var(--island-ink-rgb), 0.94);
  border-color: rgba(var(--island-ink-rgb), 0.16);
  background: rgba(var(--island-ink-rgb), 0.07);
}

@keyframes hover-arrive {
  from {
    opacity: 0;
    transform: translateY(4px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@keyframes breathe {
  0%,
  100% {
    opacity: 0.55;
  }
  50% {
    opacity: 1;
  }
}

@keyframes cover-bars {
  0%,
  100% {
    transform: scaleY(0.4);
  }
  50% {
    transform: scaleY(1);
  }
}
</style>
