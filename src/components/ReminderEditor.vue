<script setup>
import { computed, reactive, ref, watch } from "vue";
import {
  AlarmClock,
  BellRing,
  CalendarDays,
  CalendarRange,
  ChevronDown,
  Save,
  SlidersHorizontal,
  Sparkles,
  SunMedium,
  Timer,
  Volume2,
  X,
} from "lucide-vue-next";
import AuraSwitch from "./AuraSwitch.vue";
import DateTime24Input from "./DateTime24Input.vue";
import Time24Input from "./Time24Input.vue";
import {
  REMINDER_KINDS,
  REMINDER_LEVELS,
  WEEKDAY_NAMES,
  pad2,
} from "../lib/reminders";

const props = defineProps({
  reminder: { type: Object, default: null },
  initialKind: { type: String, default: "countdown" },
  busy: { type: Boolean, default: false },
  error: { type: String, default: "" },
});

const emit = defineEmits(["save", "cancel"]);

const kindIcons = {
  countdown: Timer,
  daily: SunMedium,
  weekly: CalendarRange,
  monthly: CalendarDays,
  custom: Sparkles,
};

const form = reactive({
  kind: "countdown",
  title: "",
  note: "",
  level: "normal",
  enabled: true,
  sound: true,
  snoozeHours: 0,
  snoozeMinutes: 5,
  time: "09:00",
  weekday: 1,
  monthDay: 0,
  countdownMode: "duration",
  durationHours: 0,
  durationMinutes: 10,
  durationSeconds: 0,
  targetLocal: "",
  customLocal: "",
});

const advancedOpen = ref(false);
const localError = ref("");

const isEdit = computed(() => Boolean(props.reminder?.id));
const titleText = computed(() => (isEdit.value ? "编辑提醒" : "新建提醒"));
const kindMeta = computed(
  () => REMINDER_KINDS.find((item) => item.id === form.kind) || REMINDER_KINDS[0],
);
const levelMeta = computed(
  () => REMINDER_LEVELS.find((item) => item.id === form.level) || REMINDER_LEVELS[0],
);
const kindIcon = computed(() => kindIcons[form.kind] || Timer);
const errorText = computed(() => localError.value || props.error);

function toLocalInput(ms) {
  const date = new Date(Number(ms) || Date.now());
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(
    date.getDate(),
  )}T${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
}

function parseLocalInput(value) {
  if (!value) return null;
  const timestamp = new Date(value).getTime();
  return Number.isFinite(timestamp) ? timestamp : null;
}

function minutesOfDay(value) {
  const match = /^(\d{1,2}):(\d{2})$/.exec(String(value || ""));
  if (!match) return null;
  const hours = Number(match[1]);
  const minutes = Number(match[2]);
  if (hours > 23 || minutes > 59) return null;
  return hours * 60 + minutes;
}

function timeFromMinutes(minutes) {
  const safe = Math.max(0, Math.min(1439, Number(minutes) || 0));
  return `${pad2(Math.floor(safe / 60))}:${pad2(safe % 60)}`;
}

function defaultTime() {
  const date = new Date(Date.now() + 10 * 60_000);
  date.setSeconds(0, 0);
  date.setMinutes(Math.ceil(date.getMinutes() / 5) * 5);
  return `${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
}

function defaultWeekday() {
  return new Date().getDay() || 7;
}

function resetForm() {
  const reminder = props.reminder;
  const now = Date.now();
  localError.value = "";
  advancedOpen.value = false;
  if (reminder && reminder.id) {
    form.kind = reminder.kind || "countdown";
    form.title = reminder.title || "";
    form.note = reminder.note || "";
    form.level = reminder.level || "normal";
    form.enabled = reminder.enabled !== false;
    form.sound = reminder.sound !== false;
    const snooze = Math.max(1, Math.min(720, Number(reminder.snoozeMinutes) || 5));
    form.snoozeHours = Math.floor(snooze / 60);
    form.snoozeMinutes = snooze % 60;
    form.time = timeFromMinutes(reminder.timeMinutes);
    form.weekday = Math.max(1, Math.min(7, Number(reminder.weekday) || defaultWeekday()));
    form.monthDay = Number(reminder.day) || 0;
    form.countdownMode = "target";
    form.durationHours = 0;
    form.durationMinutes = 10;
    form.durationSeconds = 0;
    const countdownTarget =
      reminder.endsAt && reminder.endsAt > now + 1000
        ? reminder.endsAt
        : now + 10 * 60_000;
    const customTarget =
      reminder.atMs && reminder.atMs > now + 1000
        ? reminder.atMs
        : now + 30 * 60_000;
    form.targetLocal = toLocalInput(countdownTarget);
    form.customLocal = toLocalInput(customTarget);
    if (reminder.kind === "countdown" && reminder.endsAt && reminder.endsAt > now) {
      const total = Math.max(1000, reminder.endsAt - now);
      form.durationHours = Math.min(99, Math.floor(total / 3_600_000));
      form.durationMinutes = Math.floor((total % 3_600_000) / 60_000);
      form.durationSeconds = Math.floor((total % 60_000) / 1000);
    }
  } else {
    form.kind = reminder?.kind || props.initialKind || "countdown";
    form.title = "";
    form.note = "";
    form.level = "normal";
    form.enabled = true;
    form.sound = true;
    form.snoozeHours = 0;
    form.snoozeMinutes = 5;
    form.time = defaultTime();
    form.weekday = defaultWeekday();
    form.monthDay = new Date().getDate();
    form.countdownMode = "duration";
    form.durationHours = 0;
    form.durationMinutes = 10;
    form.durationSeconds = 0;
    form.targetLocal = toLocalInput(now + 10 * 60_000);
    form.customLocal = toLocalInput(now + 30 * 60_000);
  }
}

watch(
  () => [props.reminder, props.initialKind],
  resetForm,
  { immediate: true },
);

function chooseKind(kind) {
  form.kind = kind;
  localError.value = "";
  if (kind === "countdown" && !form.targetLocal) {
    form.targetLocal = toLocalInput(Date.now() + 10 * 60_000);
  }
  if (kind === "custom" && !form.customLocal) {
    form.customLocal = toLocalInput(Date.now() + 30 * 60_000);
  }
}

function setQuickDuration(minutes) {
  form.countdownMode = "duration";
  form.durationHours = Math.floor(minutes / 60);
  form.durationMinutes = minutes % 60;
  form.durationSeconds = 0;
}

function validate() {
  if (!form.title.trim()) return "请填写提醒标题";
  if (form.kind === "daily" || form.kind === "weekly" || form.kind === "monthly") {
    if (minutesOfDay(form.time) === null) return "请选择提醒时间";
  }
  if (form.kind === "countdown") {
    if (form.countdownMode === "duration") {
      const seconds =
        Number(form.durationHours) * 3600 +
        Number(form.durationMinutes) * 60 +
        Number(form.durationSeconds);
      if (!Number.isFinite(seconds) || seconds < 1) return "倒计时时长至少 1 秒";
      if (seconds > 30 * 24 * 3600) return "倒计时最长 30 天";
    } else {
      const target = parseLocalInput(form.targetLocal);
      if (!target) return "请选择倒计时结束时间";
      if (target <= Date.now() + 1000) return "结束时间需要晚于现在";
    }
  }
  if (form.kind === "custom") {
    const target = parseLocalInput(form.customLocal);
    if (!target) return "请选择提醒时间";
    if (target <= Date.now() + 1000) return "提醒时间需要晚于现在";
  }
  const totalSnooze = Number(form.snoozeHours) * 60 + Number(form.snoozeMinutes);
  if (!Number.isFinite(totalSnooze) || totalSnooze < 1) return "延时至少 1 分钟";
  if (totalSnooze > 720) return "延时最多 12 小时";
  return "";
}

function submit() {
  const message = validate();
  localError.value = message;
  if (message) return;
  const totalSnooze = Math.round(
    Number(form.snoozeHours) * 60 + Number(form.snoozeMinutes),
  );
  const input = {
    kind: form.kind,
    title: form.title.trim(),
    note: form.note.trim(),
    level: form.level,
    enabled: form.enabled,
    sound: form.sound,
    snoozeMinutes: totalSnooze,
    timeMinutes: minutesOfDay(form.time) ?? 0,
    weekday: form.weekday,
    day: form.monthDay,
    atMs: null,
    endsAt: null,
    durationMs: null,
  };
  if (form.kind === "countdown") {
    const now = Date.now();
    if (form.countdownMode === "duration") {
      const durationMs =
        (Number(form.durationHours) * 3600 +
          Number(form.durationMinutes) * 60 +
          Number(form.durationSeconds)) *
        1000;
      input.durationMs = Math.max(1000, Math.round(durationMs));
      input.endsAt = now + input.durationMs;
    } else {
      const target = parseLocalInput(form.targetLocal);
      input.endsAt = target;
      input.durationMs = Math.max(1000, target - now);
    }
  } else if (form.kind === "custom") {
    input.atMs = parseLocalInput(form.customLocal);
  }
  emit("save", input);
}
</script>

<template>
  <section class="reminder-editor aura-scroll">
    <header class="editor-head">
      <div class="editor-head__main">
        <span class="eyebrow">{{ isEdit ? "EDIT REMINDER" : "NEW REMINDER" }}</span>
        <h2>
          <span class="editor-kind-icon" :style="{ color: levelMeta.color }">
            <component :is="kindIcon" :size="17" :stroke-width="1.8" />
          </span>
          {{ titleText }}
        </h2>
        <p>{{ kindMeta.hint }}</p>
      </div>
      <button type="button" class="editor-close" title="关闭编辑" @click="$emit('cancel')">
        <X :size="16" :stroke-width="1.8" />
      </button>
    </header>

    <div class="editor-section">
      <label class="field-label">提醒类型</label>
      <div class="kind-grid">
        <button
          v-for="kind in REMINDER_KINDS"
          :key="kind.id"
          type="button"
          class="kind-card"
          :class="{ active: form.kind === kind.id }"
          @click="chooseKind(kind.id)"
        >
          <span class="kind-card__icon">
            <component :is="kindIcons[kind.id]" :size="14" :stroke-width="1.8" />
          </span>
          <span class="kind-card__copy">
            <span>{{ kind.name }}</span>
            <small>{{ kind.subtitle }}</small>
          </span>
        </button>
      </div>
    </div>

    <div class="editor-section">
      <label class="field-label">标题</label>
      <el-input
        v-model="form.title"
        maxlength="100"
        show-word-limit
        placeholder="例如：喝一杯水、给妈妈打电话"
        size="large"
      />
    </div>

    <div class="editor-section">
      <label class="field-label">
        备注
        <span class="field-optional">可选</span>
      </label>
      <el-input
        v-model="form.note"
        type="textarea"
        :autosize="{ minRows: 2, maxRows: 10 }"
        maxlength="1000"
        resize="none"
        placeholder="补充说明会显示在提醒详情里"
      />
    </div>

    <div class="editor-section">
      <label class="field-label">时间</label>

      <div v-if="form.kind === 'countdown'" class="schedule-box">
        <div class="sub-tabs">
          <button
            type="button"
            :class="{ active: form.countdownMode === 'duration' }"
            @click="form.countdownMode = 'duration'"
          >
            按时长
          </button>
          <button
            type="button"
            :class="{ active: form.countdownMode === 'target' }"
            @click="form.countdownMode = 'target'"
          >
            到指定时间
          </button>
        </div>

        <template v-if="form.countdownMode === 'duration'">
          <div class="duration-row">
            <label class="number-field">
              <input v-model.number="form.durationHours" type="number" min="0" max="99" />
              <span>时</span>
            </label>
            <label class="number-field">
              <input v-model.number="form.durationMinutes" type="number" min="0" max="59" />
              <span>分</span>
            </label>
            <label class="number-field">
              <input v-model.number="form.durationSeconds" type="number" min="0" max="59" />
              <span>秒</span>
            </label>
          </div>
          <div class="quick-chips">
            <button
              v-for="minutes in [1, 5, 10, 25, 30, 60]"
              :key="minutes"
              type="button"
              class="quick-chip"
              @click="setQuickDuration(minutes)"
            >
              {{ minutes >= 60 ? `${minutes / 60} 小时` : `${minutes} 分钟` }}
            </button>
          </div>
        </template>

        <template v-else>
          <DateTime24Input v-model="form.targetLocal" />
          <p class="field-hint">倒计时结束后会响铃，并在副岛保持提示直到处理。</p>
        </template>
      </div>

      <div v-else-if="form.kind === 'daily'" class="schedule-box schedule-box--inline">
        <span class="schedule-prefix">每天</span>
        <Time24Input v-model="form.time" />
        <AlarmClock :size="15" :stroke-width="1.7" class="schedule-suffix" />
      </div>

      <div v-else-if="form.kind === 'weekly'" class="schedule-box">
        <div class="weekday-row">
          <button
            v-for="day in 7"
            :key="day"
            type="button"
            class="weekday-chip"
            :class="{ active: form.weekday === day }"
            @click="form.weekday = day"
          >
            周{{ WEEKDAY_NAMES[day - 1] }}
          </button>
        </div>
        <div class="schedule-inline-row">
          <span class="schedule-prefix">时间</span>
          <Time24Input v-model="form.time" />
        </div>
      </div>

      <div v-else-if="form.kind === 'monthly'" class="schedule-box">
        <div class="schedule-inline-row">
          <span class="schedule-prefix">每月</span>
          <select v-model.number="form.monthDay" class="native-select">
            <option :value="0">最后一天</option>
            <option v-for="day in 31" :key="day" :value="day">{{ day }} 日</option>
          </select>
          <span class="schedule-connector">的</span>
          <Time24Input v-model="form.time" />
        </div>
        <p class="field-hint">
          “最后一天”会随月份自动落在 28 / 29 / 30 / 31 日；选择 29–31 日时，短月不会提醒。
        </p>
      </div>

      <div v-else-if="form.kind === 'custom'" class="schedule-box schedule-box--inline">
        <DateTime24Input v-model="form.customLocal" />
        <Sparkles :size="15" :stroke-width="1.7" class="schedule-suffix" />
      </div>
    </div>

    <div class="editor-section">
      <label class="field-label">提醒等级</label>
      <div class="level-grid">
        <button
          v-for="level in REMINDER_LEVELS"
          :key="level.id"
          type="button"
          class="level-card"
          :class="{ active: form.level === level.id }"
          :style="{
            '--level-color': level.color,
            '--level-soft': level.soft,
            '--level-border': level.border,
          }"
          @click="form.level = level.id"
        >
          <span class="level-card__dot" />
          <span class="level-card__copy">
            <span>{{ level.name }}</span>
            <small>{{ level.hint }}</small>
          </span>
        </button>
      </div>
    </div>

    <div class="editor-advanced">
      <button
        type="button"
        class="advanced-toggle"
        :class="{ open: advancedOpen }"
        @click="advancedOpen = !advancedOpen"
      >
        <span>
          <SlidersHorizontal :size="14" :stroke-width="1.8" />
          高级设置
          <small>响铃与延时</small>
        </span>
        <ChevronDown :size="14" :stroke-width="1.8" class="advanced-chevron" />
      </button>

      <div v-if="advancedOpen" class="advanced-body">
        <div class="advanced-row">
          <span class="advanced-icon"><Volume2 :size="14" :stroke-width="1.8" /></span>
          <div class="advanced-copy">
            <span>响铃</span>
            <small>到点后播放提示音，并每隔几秒再响一次</small>
          </div>
          <AuraSwitch v-model="form.sound" label="响铃" />
        </div>

        <div class="advanced-row advanced-row--snooze">
          <span class="advanced-icon"><BellRing :size="14" :stroke-width="1.8" /></span>
          <div class="advanced-copy">
            <span>延时再提醒</span>
            <small>每次点击「延时」后等待的时间，最多 12 小时</small>
          </div>
          <div class="snooze-fields">
            <label class="number-field">
              <input v-model.number="form.snoozeHours" type="number" min="0" max="12" />
              <span>时</span>
            </label>
            <label class="number-field">
              <input v-model.number="form.snoozeMinutes" type="number" min="0" max="59" />
              <span>分</span>
            </label>
          </div>
        </div>

        <div class="advanced-row">
          <span class="advanced-icon"><BellRing :size="14" :stroke-width="1.8" /></span>
          <div class="advanced-copy">
            <span>启用提醒</span>
            <small>暂停后保留设置，但不会到点提醒</small>
          </div>
          <AuraSwitch v-model="form.enabled" label="启用提醒" />
        </div>
      </div>
    </div>

    <p v-if="errorText" class="editor-error">{{ errorText }}</p>

    <footer class="editor-actions">
      <button type="button" class="editor-btn subtle" @click="$emit('cancel')">
        取消
      </button>
      <button type="button" class="editor-btn primary" :disabled="busy" @click="submit">
        <Save :size="13" :stroke-width="1.9" />
        {{ busy ? "保存中…" : isEdit ? "保存修改" : "创建提醒" }}
      </button>
    </footer>
  </section>
</template>

<style scoped>
.reminder-editor {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  gap: 17px;
  overflow-y: auto;
  padding: 24px 26px 20px;
  background:
    radial-gradient(90% 100% at 0% 0%, rgba(138, 167, 255, 0.055), transparent 52%),
    transparent;
}

.editor-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}

.editor-head__main h2 {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 5px 0 0;
  color: rgba(247, 249, 255, 0.95);
  font-size: 20px;
  font-weight: 620;
  letter-spacing: -0.02em;
}

.editor-kind-icon {
  display: inline-flex;
  width: 28px;
  height: 28px;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 9px;
  background: rgba(255, 255, 255, 0.045);
}

.editor-head__main p {
  margin: 5px 0 0;
  color: rgba(218, 225, 245, 0.42);
  font-size: 11px;
}

.editor-close {
  display: inline-flex;
  width: 28px;
  height: 28px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 8px;
  color: rgba(222, 229, 248, 0.45);
  background: transparent;
  transition: all 0.16s ease;
}

.editor-close:hover {
  color: #fff;
  border-color: rgba(255, 255, 255, 0.12);
  background: rgba(255, 255, 255, 0.05);
}

.editor-section {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.field-label {
  display: flex;
  align-items: center;
  gap: 7px;
  color: rgba(226, 233, 251, 0.55);
  font-size: 10px;
  font-weight: 600;
  letter-spacing: 0.06em;
}

.field-optional {
  color: rgba(218, 226, 246, 0.28);
  font-size: 9px;
  font-weight: 400;
  letter-spacing: 0;
}

.kind-grid {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 6px;
}

.kind-card {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 7px;
  padding: 9px 8px;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 10px;
  color: rgba(228, 234, 250, 0.64);
  background: rgba(255, 255, 255, 0.025);
  text-align: left;
  transition: all 0.16s ease;
}

.kind-card:hover {
  border-color: rgba(154, 178, 255, 0.24);
  background: rgba(138, 167, 255, 0.055);
}

.kind-card.active {
  color: #f4f7ff;
  border-color: rgba(154, 178, 255, 0.4);
  background: rgba(138, 167, 255, 0.13);
  box-shadow: 0 0 0 1px rgba(138, 167, 255, 0.06) inset;
}

.kind-card__icon {
  display: inline-flex;
  width: 24px;
  height: 24px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 7px;
  background: rgba(255, 255, 255, 0.05);
}

.kind-card.active .kind-card__icon {
  color: #dbe4ff;
  background: rgba(138, 167, 255, 0.18);
}

.kind-card__copy {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 1px;
}

.kind-card__copy span {
  font-size: 10.5px;
  font-weight: 600;
  line-height: 1.2;
  white-space: nowrap;
}

.kind-card__copy small {
  overflow: hidden;
  color: rgba(212, 222, 246, 0.3);
  font-size: 7px;
  letter-spacing: 0.05em;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.kind-card.active .kind-card__copy small {
  color: rgba(203, 219, 255, 0.52);
}

.schedule-box {
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 12px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 11px;
  background: rgba(255, 255, 255, 0.022);
}

.schedule-box--inline {
  flex-direction: row;
  align-items: center;
  gap: 10px;
}

.sub-tabs {
  display: flex;
  width: fit-content;
  gap: 2px;
  padding: 2px;
  border-radius: 8px;
  background: rgba(255, 255, 255, 0.045);
}

.sub-tabs button {
  height: 24px;
  padding: 0 11px;
  border-radius: 6px;
  color: rgba(216, 225, 247, 0.45);
  font-size: 9.5px;
  transition: all 0.16s ease;
}

.sub-tabs button.active {
  color: #f3f6ff;
  background: rgba(138, 167, 255, 0.2);
}

.duration-row {
  display: flex;
  align-items: center;
  gap: 7px;
}

.number-field {
  display: inline-flex;
  height: 32px;
  align-items: center;
  gap: 5px;
  padding: 0 9px;
  border: 1px solid rgba(255, 255, 255, 0.075);
  border-radius: 8px;
  background: rgba(255, 255, 255, 0.035);
}

.number-field input {
  width: 38px;
  border: 0;
  outline: 0;
  color: rgba(248, 250, 255, 0.94);
  background: transparent;
  font-size: 12px;
  font-weight: 600;
  text-align: center;
}

.number-field input::-webkit-outer-spin-button,
.number-field input::-webkit-inner-spin-button {
  -webkit-appearance: none;
  margin: 0;
}

.number-field span {
  color: rgba(213, 224, 246, 0.36);
  font-size: 9px;
}

.quick-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.quick-chip {
  height: 24px;
  padding: 0 9px;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 99px;
  color: rgba(218, 227, 248, 0.5);
  background: rgba(255, 255, 255, 0.025);
  font-size: 8.5px;
  transition: all 0.16s ease;
}

.quick-chip:hover {
  color: #eaf0ff;
  border-color: rgba(154, 178, 255, 0.28);
  background: rgba(138, 167, 255, 0.09);
}

.native-field,
.native-select {
  height: 34px;
  min-width: 0;
  padding: 0 10px;
  border: 1px solid rgba(255, 255, 255, 0.075);
  border-radius: 8px;
  color-scheme: dark;
  color: rgba(247, 250, 255, 0.9);
  background: rgba(255, 255, 255, 0.035);
  font-size: 11.5px;
  outline: none;
  transition: border-color 0.16s ease, background 0.16s ease;
}

.native-field:focus,
.native-select:focus {
  border-color: rgba(154, 178, 255, 0.46);
  background: rgba(138, 167, 255, 0.06);
}

.native-field--time {
  width: 118px;
  font-variant-numeric: tabular-nums;
}

.editor-section :deep(.el-textarea__inner) {
  font-size: 13px;
  line-height: 1.6;
  user-select: text;
  -webkit-user-select: text;
}

.native-select {
  width: 106px;
  cursor: pointer;
  background-color: #171823;
}

.native-select option {
  color: #f4f7ff;
  background-color: #171823;
}

.schedule-prefix,
.schedule-connector {
  flex: none;
  color: rgba(220, 229, 249, 0.48);
  font-size: 10.5px;
}

.schedule-suffix {
  flex: none;
  color: rgba(203, 216, 245, 0.26);
}

.field-hint {
  margin: 0;
  color: rgba(207, 219, 242, 0.32);
  font-size: 8.5px;
  line-height: 1.5;
}

.weekday-row {
  display: flex;
  gap: 5px;
}

.weekday-chip {
  width: 34px;
  height: 28px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 7px;
  color: rgba(217, 226, 247, 0.42);
  background: rgba(255, 255, 255, 0.025);
  font-size: 9px;
  transition: all 0.16s ease;
}

.weekday-chip:hover {
  color: #eef3ff;
  border-color: rgba(154, 178, 255, 0.26);
}

.weekday-chip.active {
  color: #f7f9ff;
  border-color: rgba(154, 178, 255, 0.4);
  background: rgba(138, 167, 255, 0.18);
}

.schedule-inline-row {
  display: flex;
  align-items: center;
  gap: 9px;
}

.level-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 6px;
}

.level-card {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 8px;
  padding: 9px 10px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 10px;
  color: rgba(227, 234, 250, 0.64);
  background: rgba(255, 255, 255, 0.022);
  text-align: left;
  transition: all 0.16s ease;
}

.level-card:hover {
  border-color: var(--level-border);
  background: var(--level-soft);
}

.level-card.active {
  color: #f8faff;
  border-color: var(--level-border);
  background: var(--level-soft);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--level-color) 12%, transparent) inset;
}

.level-card__dot {
  width: 8px;
  height: 8px;
  flex: none;
  border-radius: 50%;
  background: var(--level-color);
  box-shadow: 0 0 9px var(--level-color);
}

.level-card__copy {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 1px;
}

.level-card__copy span {
  font-size: 10.5px;
  font-weight: 600;
}

.level-card__copy small {
  overflow: hidden;
  color: rgba(215, 224, 245, 0.3);
  font-size: 7.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.level-card.active .level-card__copy small {
  color: rgba(223, 231, 250, 0.52);
}

.editor-advanced {
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 11px;
  background: rgba(255, 255, 255, 0.022);
  overflow: hidden;
}

.advanced-toggle {
  display: flex;
  width: 100%;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 11px 13px;
  color: rgba(227, 234, 251, 0.66);
  font-size: 10.5px;
  font-weight: 550;
}

.advanced-toggle > span {
  display: inline-flex;
  align-items: center;
  gap: 7px;
}

.advanced-toggle small {
  color: rgba(210, 221, 245, 0.3);
  font-size: 8px;
  font-weight: 400;
}

.advanced-chevron {
  color: rgba(214, 225, 247, 0.3);
  transition: transform 0.18s ease;
}

.advanced-toggle.open .advanced-chevron {
  transform: rotate(180deg);
}

.advanced-body {
  display: flex;
  flex-direction: column;
  gap: 0;
  padding: 0 13px 5px;
  border-top: 1px solid rgba(255, 255, 255, 0.05);
}

.advanced-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 11px 0;
  border-bottom: 1px solid rgba(255, 255, 255, 0.04);
}

.advanced-row:last-child {
  border-bottom: 0;
}

.advanced-icon {
  display: inline-flex;
  width: 27px;
  height: 27px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  color: rgba(192, 207, 255, 0.62);
  background: rgba(138, 167, 255, 0.09);
}

.advanced-copy {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 2px;
}

.advanced-copy span {
  color: rgba(238, 242, 253, 0.82);
  font-size: 10.5px;
  font-weight: 550;
}

.advanced-copy small {
  color: rgba(207, 219, 242, 0.32);
  font-size: 8.5px;
  line-height: 1.4;
}

.snooze-fields {
  display: flex;
  flex: none;
  gap: 5px;
}

.snooze-fields .number-field {
  height: 28px;
  padding: 0 7px;
}

.snooze-fields .number-field input {
  width: 26px;
  font-size: 10.5px;
}

.editor-error {
  margin: 0;
  padding: 9px 11px;
  border: 1px solid rgba(255, 125, 156, 0.22);
  border-radius: 8px;
  color: rgba(255, 177, 194, 0.9);
  background: rgba(255, 92, 128, 0.07);
  font-size: 10px;
}

.editor-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: auto;
  padding-top: 3px;
}

.editor-btn {
  display: inline-flex;
  height: 34px;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 0 17px;
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 9px;
  color: rgba(225, 232, 250, 0.6);
  background: rgba(255, 255, 255, 0.035);
  font-size: 10.5px;
  font-weight: 550;
  transition: all 0.16s ease;
}

.editor-btn:hover {
  color: #fff;
  border-color: rgba(255, 255, 255, 0.14);
  background: rgba(255, 255, 255, 0.06);
}

.editor-btn.primary {
  color: #0c1222;
  border-color: rgba(168, 188, 255, 0.8);
  background: linear-gradient(135deg, #b9c9ff, #8fa8ff);
  box-shadow: 0 7px 18px -12px rgba(138, 167, 255, 0.8);
}

.editor-btn.primary:hover {
  background: linear-gradient(135deg, #c9d6ff, #a0b5ff);
}

.editor-btn.primary:disabled {
  opacity: 0.6;
}

@media (max-width: 980px) {
  .kind-grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .level-grid {
    grid-template-columns: 1fr;
  }
}
</style>
