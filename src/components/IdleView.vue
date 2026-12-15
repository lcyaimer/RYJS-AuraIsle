<script setup>
import { computed, ref, watch } from "vue";
import { BluetoothOff, Disc3, Loader2 } from "lucide-vue-next";
import DeviceBatteryPill from "./DeviceBatteryPill.vue";
import LyricLine from "./LyricLine.vue";
import { useClock } from "../composables/useClock";
import { useBattery } from "../composables/useBattery";
import { activeWindow } from "../composables/useActiveWindow";
import {
  nextTodayReminder,
  reminderNow,
  ringingAlert,
  todayPendingCount,
} from "../composables/useReminders";
import {
  currentLyricDurationMs,
  currentLyricElapsedMs,
  currentLyricIndex,
  currentLyricText,
  isMusicPlayer,
  mediaCoverUrl,
  mediaState,
} from "../composables/useMedia";
import { settings } from "../composables/useSettings";
import { formatTime } from "../lib/reminders";
import { formatClock, formatWeekday, pad2 } from "../lib/utils";

const emit = defineEmits(["open-reminders"]);
const clock = useClock();

function openReminders() {
  emit("open-reminders");
}
const { carouselDevice, idleDevices, state: batteryState } = useBattery();
const coverFailed = ref(false);
const coverSrc = computed(() => mediaCoverUrl.value);
watch(coverSrc, () => {
  coverFailed.value = false;
});
const showCover = computed(
  () =>
    mediaState.available &&
    Boolean(coverSrc.value) &&
    !coverFailed.value,
);
// While a music player is showing lyrics on the compact island, the lyric
// gets the full capsule and the cover steps aside. Video/non-music covers and
// music without lyrics keep the existing cover treatment.
const hideCoverForLyrics = computed(
  () => isMusicPlayer.value && immersive.value,
);

const timeText = computed(() => formatClock(clock.value));
const fullTimeText = computed(() => {
  const date = clock.value;
  return `${date.getFullYear()}年${date.getMonth() + 1}月${date.getDate()}日 ${formatWeekday(
    date,
  )} ${pad2(date.getHours())}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`;
});

const islandLabel = computed(() => {
  if (ringingAlert.value) {
    return `灵屿Aura Isle，提醒响铃：${ringingAlert.value.title}`;
  }
  if (reminderText.value) {
    return `灵屿Aura Isle，提醒：${reminderText.value}，点击打开提醒中心`;
  }
  if (todayPendingCount.value) {
    return `灵屿Aura Isle，今天还有 ${todayPendingCount.value} 个提醒`;
  }
  return "灵屿Aura Isle，按住拖动调整位置";
});

const batteryTitle = computed(() => {
  if (idleDevices.value.length) {
    return idleDevices.value
      .map((device) => `${device.name} · ${device.battery}%`)
      .join("\n");
  }
  return batteryState.loading
    ? "正在读取外设电量"
    : "未检测到带电量上报的外设";
});

const lyricText = computed(() => {
  if (!mediaState.available) return "";
  if (!settings.islandLyricsEnabled) {
    return mediaState.title || mediaState.appName || "";
  }
  return currentLyricText.value || mediaState.title || mediaState.appName || "";
});

function normalizedText(value) {
  return String(value || "")
    .replace(/\s+/g, " ")
    .trim()
    .toLowerCase();
}

// Some LRC files use the track title as their first "lyric" line. Visually
// that is still the fixed title, not a moving lyric, so it should not push the
// clock and battery away. Every other non-empty lyric line earns the immersive
// strip.
const actualLyricText = computed(() => {
  if (!settings.islandLyricsEnabled) return "";
  const line = String(currentLyricText.value || "").trim();
  if (!line) return "";
  const leadingTitleLine =
    currentLyricIndex.value <= 0 &&
    normalizedText(line) === normalizedText(mediaState.title);
  if (leadingTitleLine) return "";
  return line;
});

// The island lyric mode stays on while the player is paused, so the line
// freezes instead of disappearing. Turning it off (「岛上歌词」) releases the
// clock and battery back into the pill.
const immersive = computed(
  () => mediaState.available && Boolean(actualLyricText.value),
);

const REMINDER_LEAD_MS = 60 * 60 * 1000;
const reminderText = computed(() => {
  if (mediaState.available) return "";
  const alert = ringingAlert.value;
  if (alert) return `响铃 · ${alert.title}`;
  const reminder = nextTodayReminder.value;
  if (!reminder) return "";
  const target = Number(reminder.todayAt || reminder.nextFireAt || 0);
  // The compact island stays quiet until the reminder is one hour away; the
  // reminder center still carries the full schedule.
  if (!target || target - reminderNow.value > REMINDER_LEAD_MS) return "";
  const time = reminder.todayAt ? formatTime(reminder.todayAt) : "";
  return time ? `${time} · ${reminder.title}` : reminder.title;
});

function openReminderEntry() {
  if (!mediaState.available && reminderText.value) openReminders();
}

// The middle line belongs to media first: a lyric, or the track / app title
// while paused. When there is no media, today's next reminder takes the line;
// only when there is nothing at all does the island borrow the foreground
// window's caption, so it never reads like part of the song.
const centerText = computed(
  () => lyricText.value || reminderText.value || activeWindow.title,
);
</script>

<template>
  <div
    class="island-view idle-view"
    :class="{ 'is-immersive': immersive }"
    :aria-label="islandLabel"
  >
    <div
      v-if="mediaState.available && !hideCoverForLyrics"
      class="idle-cover"
      :class="{ 'is-fallback': !showCover }"
      aria-hidden="true"
    >
      <img
        v-if="showCover"
        :src="coverSrc"
        alt=""
        draggable="false"
        referrerpolicy="no-referrer"
        @error="coverFailed = true"
      />
      <Disc3 v-else :size="13" :stroke-width="1.7" />
    </div>

    <div v-if="!immersive" class="idle-left" :title="fullTimeText">
      <span class="clock-main font-tabular">{{ timeText }}</span>
    </div>

    <div
      class="idle-mid"
      :class="{ 'is-reminder-entry': !mediaState.available && reminderText }"
      :role="!mediaState.available && reminderText ? 'button' : undefined"
      :title="
        !mediaState.available && reminderText ? '打开提醒中心' : undefined
      "
      @click.stop="openReminderEntry"
    >
      <LyricLine
        v-if="centerText"
        :text="centerText"
        :line-key="
          immersive
            ? 'lyric-' + currentLyricIndex
            : 'text-' + centerText
        "
        :timed="immersive"
        :playing="mediaState.playing"
        :elapsed-ms="currentLyricElapsedMs"
        :duration-ms="currentLyricDurationMs"
      />
    </div>

    <div v-if="!immersive" class="idle-right">
      <div class="battery-cycle" :title="batteryTitle">
        <Transition name="battery-swap" mode="out-in">
          <DeviceBatteryPill
            v-if="carouselDevice"
            :key="carouselDevice.id"
            :device="carouselDevice"
            compact
            dense
          />
          <span
            v-else
            key="empty"
            class="device-empty-pill"
            :title="batteryTitle"
          >
            <Loader2
              v-if="batteryState.loading"
              :size="11"
              class="animate-spin-slow"
            />
            <BluetoothOff v-else :size="11" />
          </span>
        </Transition>
      </div>
    </div>
  </div>
</template>

<style scoped>
.idle-view {
  display: flex;
  height: 100%;
  align-items: center;
  gap: 8px;
  overflow: hidden;
  padding: 0 10px 0 12px;
  cursor: grab;
  user-select: none;
  transition: padding 0.2s ease;
}

.idle-view:active {
  cursor: grabbing;
}

.idle-view.is-immersive {
  padding: 0 14px;
}

.is-immersive .idle-mid {
  max-width: 100%;
  flex: 1 1 auto;
  justify-content: center;
}

.is-immersive :deep(.lyric-text) {
  font-size: 12.5px;
  font-weight: 540;
}

/* Album art sits on the left whenever a track is loaded. In lyric mode the
   clock steps aside; when lyrics are hidden it comes back next to the cover. */
.idle-cover {
  display: flex;
  width: 24px;
  height: 24px;
  flex: none;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  border-radius: 7px;
  color: rgba(var(--island-ink-rgb), 0.54);
  background: rgba(var(--island-ink-rgb), 0.08);
  box-shadow:
    0 2px 8px -4px rgba(0, 0, 0, 0.8),
    0 0 0 1px rgba(var(--island-ink-rgb), 0.08);
  pointer-events: none;
}

.idle-cover img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.idle-cover.is-fallback {
  background:
    radial-gradient(
      120% 120% at 30% 20%,
      rgba(var(--island-ink-rgb), 0.13),
      transparent 62%
    ),
    rgba(var(--island-ink-rgb), 0.05);
}

.idle-left {
  display: flex;
  flex: none;
  align-items: center;
  cursor: grab;
}

.clock-main {
  flex: none;
  color: var(--island-ink);
  font-size: 15.5px;
  font-weight: 700;
  letter-spacing: -0.045em;
  line-height: 1;
  text-shadow:
    0 2px 12px rgba(var(--island-ink-rgb), 0.2),
    0 0 22px rgba(var(--island-ink-rgb), 0.12);
  white-space: nowrap;
}

.idle-mid {
  display: flex;
  height: 100%;
  min-width: 0;
  flex: 1;
  align-items: center;
  gap: 6px;
  /* Pull the text box into the flex gaps. The right side keeps the original
     text-to-battery distance; the left leaves a little more breathing room
     between the clock and the first glyph. */
  margin: 0 -6px 0 -2px;
}

.idle-mid.is-reminder-entry {
  cursor: pointer;
}

.idle-mid.is-reminder-entry:hover :deep(.lyric-text) {
  color: rgba(var(--island-ink-rgb), 1);
}

.idle-right {
  display: flex;
  min-width: 0;
  flex: none;
  align-items: center;
}

/* A fixed footprint keeps the clock and title still while the orb swaps. */
.battery-cycle {
  display: grid;
  width: 50px;
  height: 28px;
  flex: none;
  place-items: center;
}

.battery-cycle > * {
  grid-area: 1 / 1;
}

.battery-swap-enter-active,
.battery-swap-leave-active {
  transition:
    opacity 0.22s ease,
    transform 0.22s ease;
}

.battery-swap-enter-from {
  opacity: 0;
  transform: translateY(4px);
}

.battery-swap-leave-to {
  opacity: 0;
  transform: translateY(-4px);
}

.reduce-motion .battery-swap-enter-active,
.reduce-motion .battery-swap-leave-active {
  transition-duration: 0.01s;
}

.device-empty-pill {
  display: inline-flex;
  width: 26px;
  height: 26px;
  align-items: center;
  justify-content: center;
  border: 1px dashed rgba(var(--island-ink-rgb), 0.07);
  border-radius: 99px;
  color: rgba(var(--island-ink-rgb), 0.32);
  background: transparent;
  transition: all 0.18s ease;
}

.device-empty-pill:hover {
  color: rgba(var(--island-ink-rgb), 0.7);
  border-color: rgba(var(--island-ink-rgb), 0.13);
  background: rgba(var(--island-ink-rgb), 0.035);
}
</style>
