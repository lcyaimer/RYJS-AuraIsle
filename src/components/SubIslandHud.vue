<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  BellOff,
  BellRing,
  Check,
  ChevronRight,
  Clock3,
  Volume,
  Volume1,
  Volume2,
  VolumeX,
  Zap,
} from "lucide-vue-next";
import {
  formatCountdownClock,
  levelMeta,
  snoozeLabel,
} from "../lib/reminders";

const payload = ref(null);
const leaving = ref(false);
const hovered = ref(false);
const now = ref(Date.now());
const acting = ref(false);
let unlisten = null;
let fadeTimer = null;
let nowTimer = null;

const level = computed(() => {
  const value = Number(payload.value?.level);
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(100, Math.round(value)));
});
const muted = computed(() => Boolean(payload.value?.muted));
const icon = computed(() => {
  if (muted.value || level.value <= 0) return VolumeX;
  if (level.value < 34) return Volume;
  if (level.value < 67) return Volume1;
  return Volume2;
});
const fillWidth = computed(() => `${level.value}%`);
const detail = computed(() => {
  if (payload.value?.detail) return payload.value.detail;
  return `系统音量 ${level.value}%${muted.value ? "（已静音）" : ""}`;
});
const noticeId = computed(() => String(payload.value?.id || ""));

const kind = computed(() => payload.value?.kind || "");
const sticky = computed(() => Boolean(payload.value?.sticky));
const levelInfo = computed(() => levelMeta(payload.value?.level));
const levelStyle = computed(() => ({
  "--hud-accent": levelInfo.value.color,
  "--hud-soft": levelInfo.value.soft,
  "--hud-border": levelInfo.value.border,
  "--hud-glow": levelInfo.value.glow,
}));

const countdownRemaining = computed(() =>
  Math.max(0, Number(payload.value?.endsAt || 0) - now.value),
);
const countdownTotal = computed(() =>
  Math.max(1000, Number(payload.value?.totalMs) || 1000),
);
const countdownProgress = computed(() =>
  Math.max(0, Math.min(1, countdownRemaining.value / countdownTotal.value)),
);
const countdownText = computed(() =>
  formatCountdownClock(countdownRemaining.value),
);
const countdownEnded = computed(
  () => kind.value === "countdown" && countdownRemaining.value <= 0,
);

const snoozeText = computed(() => {
  const minutes = Number(payload.value?.snoozeMinutes) || 5;
  return snoozeLabel(minutes);
});

// Top / bottom sand heights inside the hourglass. The top chamber drains as
// time passes while the bottom pile grows, so the icon reflects real progress.
const sandTop = computed(() => 6.4 * countdownProgress.value);
const sandBottom = computed(() => 6.4 * (1 - countdownProgress.value));
const streamOpacity = computed(() => {
  if (countdownProgress.value <= 0 || countdownProgress.value >= 1) return 0;
  return 0.72;
});

function startNowTimer() {
  if (!nowTimer) {
    now.value = Date.now();
    nowTimer = setInterval(() => {
      now.value = Date.now();
    }, 500);
  }
}

function stopNowTimer() {
  if (nowTimer) clearInterval(nowTimer);
  nowTimer = null;
}

function clearFade() {
  if (fadeTimer) clearTimeout(fadeTimer);
  fadeTimer = null;
}

function restartFade(durationMs) {
  clearFade();
  if (sticky.value) {
    leaving.value = false;
    return;
  }
  const duration = Number(durationMs) || 2400;
  fadeTimer = setTimeout(
    () => {
      fadeTimer = null;
      leaving.value = true;
    },
    Math.max(0, duration - 240),
  );
}

function apply(next) {
  if (
    !next ||
    !["volume", "notice", "countdown", "reminder", "missed"].includes(next.kind)
  ) {
    return;
  }
  if (next._serial && payload.value?._serial === next._serial) return;
  if (next.fresh && next.hoverExpanded === false) {
    hovered.value = false;
  }
  payload.value = next;
  acting.value = false;
  leaving.value = false;
  if (next.kind === "countdown") startNowTimer();
  else stopNowTimer();
  if (hovered.value) {
    clearFade();
  } else {
    restartFade(next.durationMs);
  }
}

function handleEnter() {
  if (!payload.value) return;
  if (
    kind.value === "reminder" ||
    kind.value === "missed" ||
    kind.value === "countdown" ||
    kind.value === "notice"
  ) {
    // These surfaces show only the title (plus their status / actions);
    // nothing extra to reveal on hover.
    return;
  }
  hovered.value = true;
  leaving.value = false;
  clearFade();
  invoke("set_sub_island_hover", { hovered: true, width: 292 }).catch(() => {});
}

function handleLeave() {
  if (
    kind.value === "reminder" ||
    kind.value === "missed" ||
    kind.value === "countdown" ||
    kind.value === "notice"
  ) {
    return;
  }
  hovered.value = false;
  restartFade(900);
  invoke("set_sub_island_hover", { hovered: false, width: null }).catch(
    () => {},
  );
}

async function openReminder() {
  const id = String(payload.value?.id || "");
  if (!id) return;
  try {
    await invoke("open_messages_window", { messageId: id });
  } catch (error) {
    console.warn("[aura] open reminder window failed", error);
  }
}

async function handleNoticeClick() {
  if (!noticeId.value) return;
  try {
    await invoke("open_sub_notice", { id: noticeId.value });
  } catch (error) {
    console.warn("[aura] open_sub_notice failed", error);
  }
}

async function handleSnooze() {
  const id = String(payload.value?.id || "");
  if (!id || acting.value) return;
  acting.value = true;
  try {
    await invoke("snooze_reminder", { id });
    leaving.value = true;
  } catch (error) {
    console.warn("[aura] snooze reminder failed", error);
    acting.value = false;
  }
}

async function handleDismiss() {
  const id = String(payload.value?.id || "");
  if (!id || acting.value) return;
  acting.value = true;
  try {
    await invoke("dismiss_reminder", { id });
    leaving.value = true;
  } catch (error) {
    console.warn("[aura] dismiss reminder failed", error);
    acting.value = false;
  }
}

async function refresh() {
  try {
    const state = await invoke("get_sub_island_state");
    if (state?.payload) apply(state.payload);
  } catch {
    // The window may still be starting up; events will retry naturally.
  }
}

function handleVisibility() {
  if (document.visibilityState === "hidden") {
    hovered.value = false;
    leaving.value = false;
    clearFade();
    stopNowTimer();
  } else {
    refresh();
  }
}

onMounted(async () => {
  try {
    unlisten = await listen("aura://sub-island", (event) => {
      apply(event.payload);
    });
  } catch (error) {
    console.warn("[aura] sub-island listener unavailable", error);
  }
  document.addEventListener("visibilitychange", handleVisibility);
  await refresh();
});

onBeforeUnmount(() => {
  if (unlisten) unlisten();
  clearFade();
  stopNowTimer();
  document.removeEventListener("visibilitychange", handleVisibility);
});
</script>

<template>
  <div class="sub-island-root">
    <div
      v-if="payload && payload.kind === 'volume'"
      :key="payload._serial || 'volume'"
      class="volume-hud"
      :class="{
        'is-leaving': leaving,
        'volume-hud--detail': hovered,
      }"
      :title="detail"
      :aria-label="detail"
      @mouseenter="handleEnter"
      @mouseleave="handleLeave"
    >
      <div v-if="hovered" class="volume-hud__detail-lines">
        <div class="volume-hud__detail-top">
          <component
            :is="icon"
            :size="11"
            :stroke-width="1.9"
            class="volume-hud__icon"
          />
          <span class="volume-hud__detail-title">
            {{ payload.compactDetail || `系统音量 ${level}%` }}
          </span>
        </div>
        <div class="volume-hud__detail-hint">
          {{ payload.shortcutHint || "鼠标移开收起" }}
        </div>
      </div>

      <div v-else class="volume-hud__top">
        <component
          :is="icon"
          :size="13"
          :stroke-width="1.9"
          class="volume-hud__icon"
        />
        <span class="volume-hud__value font-tabular">{{ level }}</span>
      </div>

      <div class="volume-hud__track" :class="{ 'is-muted': muted }">
        <span class="volume-hud__fill" :style="{ width: fillWidth }" />
      </div>
    </div>

    <div
      v-else-if="payload && payload.kind === 'notice'"
      :key="payload._serial || 'notice'"
      class="notice-hud"
      :class="{
        'is-leaving': leaving,
        'is-urgent': payload.urgent,
        'notice-hud--detail': hovered,
      }"
      :title="payload.title"
      :aria-label="`${payload.title}，点击查看`"
      @mouseenter="handleEnter"
      @mouseleave="handleLeave"
      @click="handleNoticeClick"
    >
      <span class="notice-hud__icon">
        <Zap v-if="payload.urgent" :size="12" fill="currentColor" />
        <Clock3 v-else :size="12" :stroke-width="1.8" />
      </span>

      <span class="notice-hud__body">
        <span class="notice-hud__title-row">
          <span class="notice-hud__title">{{ payload.title }}</span>
        </span>
      </span>

      <ChevronRight
        :size="11"
        :stroke-width="1.7"
        class="notice-hud__chevron"
      />
    </div>

    <div
      v-else-if="payload && payload.kind === 'countdown'"
      :key="payload._serial || 'countdown'"
      class="countdown-hud"
      :class="{ 'is-leaving': leaving, 'is-ended': countdownEnded }"
      :style="levelStyle"
      :title="payload.title || '倒计时'"
      :aria-label="`${payload.title || '倒计时'}，剩余 ${countdownText}，点击查看`"
      @click="openReminder"
    >
      <span class="countdown-hud__hourglass" aria-hidden="true">
        <svg viewBox="0 0 20 20" width="18" height="18">
          <defs>
            <clipPath id="aura-hourglass-top">
              <path d="M4 2.6h12L10.7 9.2c-.4.4-.4 1 0 1.4L16 17.4H4l5.3-6.8c.4-.4.4-1 0-1.4z" />
            </clipPath>
            <clipPath id="aura-hourglass-bottom">
              <path d="M4 17.4h12l-5.3-6.8h-1.4z" />
            </clipPath>
          </defs>
          <path
            d="M4 2.6h12L10.7 9.2c-.4.4-.4 1 0 1.4L16 17.4H4l5.3-6.8c.4-.4.4-1 0-1.4z"
            fill="rgba(255,255,255,0.055)"
            stroke="rgba(255,255,255,0.36)"
            stroke-width="0.85"
            stroke-linejoin="round"
          />
          <rect
            x="2"
            :y="9.2 - sandTop"
            width="16"
            :height="sandTop"
            fill="var(--hud-accent)"
            opacity="0.82"
            clip-path="url(#aura-hourglass-top)"
          />
          <rect
            x="2"
            :y="17.4 - sandBottom"
            width="16"
            :height="sandBottom"
            fill="var(--hud-accent)"
            opacity="0.82"
            clip-path="url(#aura-hourglass-bottom)"
          />
          <line
            x1="10"
            y1="9.6"
            x2="10"
            y2="16.4"
            stroke="var(--hud-accent)"
            stroke-width="0.8"
            stroke-linecap="round"
            :opacity="streamOpacity"
            class="countdown-hud__stream"
          />
        </svg>
      </span>

      <span class="countdown-hud__body">
        <span class="countdown-hud__title">{{ payload.title || "倒计时" }}</span>
      </span>

      <span class="countdown-hud__badge font-tabular">
        {{ countdownEnded ? "00:00" : countdownText }}
      </span>
      <ChevronRight :size="11" :stroke-width="1.7" class="countdown-hud__chevron" />
    </div>

    <div
      v-else-if="payload && payload.kind === 'reminder'"
      :key="payload._serial || 'reminder'"
      class="reminder-hud"
      :class="{ 'is-leaving': leaving, 'is-acting': acting }"
      :style="levelStyle"
      :aria-label="`提醒：${payload.title}`"
    >
      <span class="reminder-hud__icon" aria-hidden="true">
        <BellRing :size="13" :stroke-width="1.9" />
      </span>

      <span class="reminder-hud__body" @click="openReminder">
        <span class="reminder-hud__title-row">
          <span class="reminder-hud__title">{{ payload.title || "提醒" }}</span>
        </span>
      </span>

      <span class="reminder-hud__actions">
        <button
          type="button"
          class="hud-action hud-action--snooze"
          :disabled="acting"
          :title="`延时 ${snoozeText} 再提醒`"
          @click.stop="handleSnooze"
        >
          <Clock3 :size="10" :stroke-width="1.9" />
          延时
        </button>
        <button
          type="button"
          class="hud-action hud-action--done"
          :disabled="acting"
          title="完成并关闭提醒"
          @click.stop="handleDismiss"
        >
          <Check :size="10" :stroke-width="2.2" />
          完成
        </button>
      </span>
    </div>

    <div
      v-else-if="payload && payload.kind === 'missed'"
      :key="payload._serial || 'missed'"
      class="reminder-hud missed-hud"
      :class="{ 'is-leaving': leaving, 'is-acting': acting }"
      :style="levelStyle"
      :aria-label="`${payload.title || '提醒'} 已错过`"
    >
      <span class="reminder-hud__icon missed-hud__icon" aria-hidden="true">
        <BellOff :size="13" :stroke-width="1.9" />
      </span>

      <span class="reminder-hud__body">
        <span class="reminder-hud__title-row">
          <span class="reminder-hud__title">{{ payload.title || "提醒" }}</span>
          <span class="reminder-hud__level">已错过</span>
        </span>
      </span>

      <span class="reminder-hud__actions">
        <button
          type="button"
          class="hud-action hud-action--done"
          :disabled="acting"
          title="知道了，关闭这条已错过的提醒"
          @click.stop="handleDismiss"
        >
          <Check :size="10" :stroke-width="2.2" />
          知道了
        </button>
      </span>
    </div>
  </div>
</template>

<style scoped>
.sub-island-root {
  display: flex;
  width: 100vw;
  height: 100vh;
  align-items: stretch;
  justify-content: stretch;
  overflow: hidden;
  user-select: none;
}

.volume-hud,
.notice-hud,
.countdown-hud,
.reminder-hud {
  position: relative;
  display: flex;
  width: 100%;
  height: 100%;
  overflow: hidden;
  border: 1px solid rgba(255, 255, 255, 0.1);
  border-radius: 999px;
  color: rgba(248, 250, 255, 0.94);
  background:
    radial-gradient(120% 180% at 50% -55%, rgba(75, 73, 112, 0.22), transparent 58%),
    linear-gradient(152deg, rgba(19, 19, 28, 0.97) 0%, rgba(8, 8, 13, 0.99) 58%, rgba(12, 11, 18, 0.99) 100%);
  box-shadow:
    0 2px 0 rgba(255, 255, 255, 0.045) inset,
    0 -1px 0 rgba(0, 0, 0, 0.72) inset;
  cursor: default;
  transform-origin: center;
  animation: hud-arrive 0.2s cubic-bezier(0.2, 0.8, 0.2, 1);
  transition:
    opacity 0.22s ease,
    transform 0.22s ease;
}

.volume-hud {
  flex-direction: column;
  justify-content: space-between;
  padding: 5px 10px 6px;
}

.notice-hud {
  align-items: center;
  gap: 7px;
  padding: 4px 9px 4px 10px;
}

.notice-hud.is-urgent {
  border-color: rgba(255, 143, 174, 0.2);
  background:
    radial-gradient(120% 180% at 10% -55%, rgba(255, 111, 150, 0.16), transparent 58%),
    linear-gradient(152deg, rgba(24, 17, 24, 0.98) 0%, rgba(10, 7, 11, 0.99) 60%, rgba(15, 9, 14, 0.99) 100%);
}

.countdown-hud {
  align-items: center;
  gap: 7px;
  padding: 4px 8px 4px 10px;
  cursor: pointer;
  border-color: var(--hud-border, rgba(255, 255, 255, 0.1));
  background:
    radial-gradient(120% 180% at 8% -55%, var(--hud-soft, rgba(116, 240, 210, 0.1)), transparent 58%),
    linear-gradient(152deg, rgba(17, 20, 26, 0.98) 0%, rgba(8, 9, 14, 0.99) 58%, rgba(11, 11, 18, 0.99) 100%);
  box-shadow:
    0 2px 0 rgba(255, 255, 255, 0.045) inset,
    0 -1px 0 rgba(0, 0, 0, 0.72) inset,
    0 0 18px -10px var(--hud-glow, transparent);
}

.countdown-hud.is-ended {
  border-color: var(--hud-border, rgba(255, 255, 255, 0.2));
}

.countdown-hud__hourglass {
  display: inline-flex;
  width: 22px;
  height: 22px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  background: var(--hud-soft, rgba(255, 255, 255, 0.06));
}

.countdown-hud__stream {
  animation: sand-stream 1.05s ease-in-out infinite;
}

.countdown-hud__body {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  justify-content: center;
  gap: 2px;
}

.countdown-hud__title {
  overflow: hidden;
  color: rgba(249, 250, 255, 0.92);
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.01em;
  line-height: 1.1;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.countdown-hud__badge {
  flex: none;
  color: rgba(250, 252, 255, 0.92);
  font-size: 10.5px;
  font-weight: 680;
  letter-spacing: -0.02em;
  line-height: 1;
}

.countdown-hud__chevron {
  flex: none;
  color: rgba(255, 255, 255, 0.22);
}

.reminder-hud {
  align-items: center;
  gap: 7px;
  padding: 4px 7px 4px 9px;
  border-color: var(--hud-border, rgba(255, 255, 255, 0.12));
  background:
    radial-gradient(130% 200% at 4% -70%, var(--hud-soft, rgba(138, 167, 255, 0.14)), transparent 60%),
    linear-gradient(152deg, rgba(22, 19, 27, 0.985) 0%, rgba(10, 8, 13, 0.99) 60%, rgba(15, 10, 16, 0.99) 100%);
  box-shadow:
    0 2px 0 rgba(255, 255, 255, 0.05) inset,
    0 -1px 0 rgba(0, 0, 0, 0.74) inset,
    0 0 22px -12px var(--hud-glow, rgba(138, 167, 255, 0.4));
}

.reminder-hud__icon {
  display: inline-flex;
  width: 23px;
  height: 23px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--hud-border, rgba(157, 180, 255, 0.34));
  border-radius: 50%;
  color: var(--hud-accent, #9db4ff);
  background: var(--hud-soft, rgba(157, 180, 255, 0.16));
  animation: reminder-ring 1.5s ease-in-out infinite;
}

.reminder-hud__body {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  justify-content: center;
  gap: 2px;
  cursor: pointer;
}

.reminder-hud__title-row {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 5px;
}

.reminder-hud__title {
  min-width: 0;
  overflow: hidden;
  color: rgba(250, 251, 255, 0.95);
  font-size: 9.5px;
  font-weight: 650;
  letter-spacing: 0.01em;
  line-height: 1.1;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.missed-hud__icon {
  animation: none;
  color: var(--hud-accent, #ffca72);
}

.missed-hud {
  border-color: var(--hud-border, rgba(255, 202, 114, 0.3));
  background:
    radial-gradient(130% 200% at 4% -70%, var(--hud-soft, rgba(255, 202, 114, 0.12)), transparent 60%),
    linear-gradient(152deg, rgba(23, 20, 17, 0.985) 0%, rgba(11, 9, 8, 0.99) 60%, rgba(16, 12, 10, 0.99) 100%);
}

.reminder-hud__level {
  flex: none;
  padding: 0 4px;
  border: 1px solid var(--hud-border, rgba(157, 180, 255, 0.34));
  border-radius: 99px;
  color: var(--hud-accent, #9db4ff);
  background: var(--hud-soft, rgba(157, 180, 255, 0.16));
  font-size: 6.5px;
  font-weight: 650;
  letter-spacing: 0.04em;
  line-height: 10px;
}

.reminder-hud__actions {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 4px;
}

.hud-action {
  display: inline-flex;
  height: 23px;
  align-items: center;
  justify-content: center;
  gap: 3px;
  padding: 0 7px;
  border: 1px solid rgba(255, 255, 255, 0.1);
  border-radius: 99px;
  color: rgba(235, 240, 255, 0.76);
  background: rgba(255, 255, 255, 0.055);
  font-size: 8px;
  font-weight: 550;
  line-height: 1;
  transition:
    color 0.16s ease,
    border-color 0.16s ease,
    background 0.16s ease;
}

.hud-action:hover {
  color: #fff;
  border-color: var(--hud-border, rgba(157, 180, 255, 0.34));
  background: var(--hud-soft, rgba(157, 180, 255, 0.16));
}

.hud-action--done {
  color: #f9fbff;
  border-color: var(--hud-border, rgba(157, 180, 255, 0.34));
  background: var(--hud-soft, rgba(157, 180, 255, 0.16));
}

.reminder-hud.is-acting {
  opacity: 0.7;
}

.volume-hud.is-leaving,
.notice-hud.is-leaving,
.countdown-hud.is-leaving,
.reminder-hud.is-leaving {
  opacity: 0;
  transform: translateY(-2px) scale(0.96);
}

.volume-hud--detail {
  justify-content: flex-start;
  gap: 1px;
  padding: 4px 11px 5px;
}

.volume-hud__detail-lines {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 1px;
  animation: hud-detail-in 0.16s ease both;
}

.volume-hud__detail-top {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 5px;
}

.volume-hud__detail-title {
  min-width: 0;
  overflow: hidden;
  color: rgba(246, 249, 255, 0.92);
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.01em;
  line-height: 1.1;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.volume-hud__detail-hint {
  min-width: 0;
  overflow: hidden;
  color: rgba(214, 225, 246, 0.46);
  font-size: 7.5px;
  letter-spacing: 0.01em;
  line-height: 1.1;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.volume-hud--detail .volume-hud__track {
  margin-top: auto;
  height: 2.5px;
}

.volume-hud__top {
  display: flex;
  min-height: 14px;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}

.volume-hud__icon {
  flex: none;
  color: rgba(225, 234, 255, 0.8);
}

.volume-hud__value {
  min-width: 21px;
  flex: none;
  color: rgba(249, 251, 255, 0.96);
  font-size: 10.5px;
  font-weight: 650;
  letter-spacing: -0.02em;
  line-height: 1;
  text-align: right;
}

.volume-hud__track {
  position: relative;
  width: 100%;
  height: 3px;
  overflow: hidden;
  border-radius: 99px;
  background: rgba(255, 255, 255, 0.1);
}

.volume-hud__fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: linear-gradient(90deg, #74f0d2, #9ed9ff);
  box-shadow: 0 0 8px rgba(116, 240, 210, 0.3);
  transition: width 0.13s ease;
}

.volume-hud__track.is-muted .volume-hud__fill {
  background: rgba(255, 168, 186, 0.8);
  box-shadow: none;
}

.notice-hud__icon {
  display: inline-flex;
  width: 22px;
  height: 22px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  color: rgba(255, 179, 196, 0.86);
  background: rgba(255, 111, 150, 0.1);
}

.notice-hud:not(.is-urgent) .notice-hud__icon {
  color: rgba(255, 211, 140, 0.78);
  background: rgba(255, 200, 110, 0.08);
}

.notice-hud__body {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  justify-content: center;
  gap: 2px;
}

.notice-hud__title-row {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 5px;
}

.notice-hud__title {
  overflow: hidden;
  color: rgba(249, 250, 255, 0.92);
  font-size: 9.5px;
  font-weight: 600;
  letter-spacing: 0.01em;
  line-height: 1.1;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.notice-hud__chevron {
  flex: none;
  color: rgba(255, 255, 255, 0.24);
}

.notice-hud:hover .notice-hud__chevron {
  color: rgba(255, 255, 255, 0.6);
}

.notice-hud {
  cursor: pointer;
}

@keyframes hud-arrive {
  from {
    opacity: 0;
    transform: scale(0.82);
  }
  to {
    opacity: 1;
    transform: scale(1);
  }
}

@keyframes hud-detail-in {
  from {
    opacity: 0;
    transform: translateY(-1px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@keyframes reminder-ring {
  0%,
  58%,
  100% {
    transform: rotate(0deg);
  }
  64% {
    transform: rotate(12deg);
  }
  70% {
    transform: rotate(-11deg);
  }
  76% {
    transform: rotate(8deg);
  }
  82% {
    transform: rotate(-5deg);
  }
}

@keyframes sand-stream {
  0%,
  100% {
    opacity: 0.35;
  }
  50% {
    opacity: 0.9;
  }
}

@media (prefers-reduced-motion: reduce) {
  .volume-hud,
  .notice-hud,
  .countdown-hud,
  .reminder-hud {
    animation: none;
  }
  .reminder-hud__icon,
  .countdown-hud__stream {
    animation: none;
  }
}
</style>
