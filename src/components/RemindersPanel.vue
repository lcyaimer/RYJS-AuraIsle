<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ElMessage, ElMessageBox } from "element-plus";
import {
  AlarmClock,
  BellRing,
  CalendarDays,
  CalendarRange,
  Check,
  ChevronRight,
  Clock3,
  Copy,
  Hourglass,
  Lock,
  Pencil,
  Plus,
  ShieldCheck,
  Sparkles,
  SunMedium,
  Timer,
  Trash2,
  Volume2,
  VolumeX,
} from "lucide-vue-next";
import AuraSwitch from "./AuraSwitch.vue";
import ReminderEditor from "./ReminderEditor.vue";
import {
  activeAlertReminder,
  createReminderAndRefresh,
  deleteReminderAndRefresh,
  dismissReminderAndRefresh,
  disposeReminders,
  findReminder,
  initReminders,
  reminderNow,
  reminderState,
  runningCountdowns,
  setReminderEnabledAndRefresh,
  snoozeReminderAndRefresh,
  todayPendingCount,
  updateReminderAndRefresh,
} from "../composables/useReminders";
import {
  formatCountdownClock,
  formatDateTime,
  formatTime,
  kindMeta,
  levelMeta,
  nextFireLabel,
  relativeDay,
  scheduleSummary,
  snoozeLabel,
  statusMeta,
} from "../lib/reminders";

const props = defineProps({
  initialReminderId: { type: String, default: "" },
});

const kindIcons = {
  countdown: Timer,
  daily: SunMedium,
  weekly: CalendarRange,
  monthly: CalendarDays,
  custom: Sparkles,
};

const filters = [
  { id: "all", label: "全部" },
  { id: "today", label: "今日" },
  { id: "week", label: "本周" },
  { id: "month", label: "本月" },
  { id: "custom", label: "自定义" },
];

const filter = ref("all");
const selectedId = ref("");
const view = ref("detail");
const editTarget = ref(null);
const editorError = ref("");
const saving = ref(false);
const noteCopied = ref(false);
let noteCopiedTimer = null;

const statusRank = {
  ringing: 0,
  snoozed: 1,
  running: 2,
  idle: 3,
  completed: 4,
  off: 5,
};

function sortForTab(items, field) {
  return items.slice().sort((left, right) => {
    const rank =
      (statusRank[left.status] ?? 9) - (statusRank[right.status] ?? 9);
    if (rank !== 0) return rank;
    const leftAt =
      (field ? left[field] : null) ??
      left.nextFireAt ??
      left.endsAt ??
      Number.MAX_SAFE_INTEGER;
    const rightAt =
      (field ? right[field] : null) ??
      right.nextFireAt ??
      right.endsAt ??
      Number.MAX_SAFE_INTEGER;
    return leftAt - rightAt;
  });
}

const counts = computed(() => ({
  all: reminderState.items.length,
  today: reminderState.items.filter((item) => item.todayAt != null).length,
  week: reminderState.items.filter((item) => item.weekAt != null).length,
  month: reminderState.items.filter((item) => item.monthAt != null).length,
  custom: reminderState.items.filter(
    (item) => item.kind === "custom" || item.kind === "countdown",
  ).length,
}));

const filteredItems = computed(() => {
  const items = reminderState.items;
  switch (filter.value) {
    case "today":
      return sortForTab(
        items.filter((item) => item.todayAt != null),
        "todayAt",
      );
    case "week":
      return sortForTab(
        items.filter((item) => item.weekAt != null),
        "weekAt",
      );
    case "month":
      return sortForTab(
        items.filter((item) => item.monthAt != null),
        "monthAt",
      );
    case "custom":
      return sortForTab(
        items.filter(
          (item) => item.kind === "custom" || item.kind === "countdown",
        ),
        "nextFireAt",
      );
    default:
      return sortForTab(items, "nextFireAt");
  }
});

const selected = computed(
  () => findReminder(selectedId.value) || null,
);
const selectedLevel = computed(() =>
  levelMeta(selected.value?.level || "normal"),
);
const selectedKind = computed(() =>
  kindMeta(selected.value?.kind || "countdown"),
);
const selectedStatus = computed(() => statusMeta(selected.value));
const selectedIcon = computed(
  () => kindIcons[selected.value?.kind] || BellRing,
);
const alertLevel = computed(() =>
  levelMeta(activeAlertReminder.value?.level || "normal"),
);
const alertSnooze = computed(() =>
  snoozeLabel(activeAlertReminder.value?.snoozeMinutes || 5),
);
const isEditing = computed(
  () => view.value === "create" || view.value === "edit",
);

const selectedCountdownRemaining = computed(() => {
  if (selected.value?.kind !== "countdown" || !selected.value.endsAt) return 0;
  return Math.max(0, selected.value.endsAt - reminderNow.value);
});
const selectedCountdownTotal = computed(() =>
  Math.max(1000, Number(selected.value?.durationMs) || 1000),
);
const selectedCountdownProgress = computed(() =>
  Math.max(
    0,
    Math.min(
      1,
      selectedCountdownRemaining.value / selectedCountdownTotal.value,
    ),
  ),
);
const selectedCountdownPercent = computed(
  () => selectedCountdownProgress.value * 100,
);

function levelStyle(level) {
  const meta = levelMeta(level);
  return {
    "--rem-accent": meta.color,
    "--rem-soft": meta.soft,
    "--rem-border": meta.border,
    "--rem-glow": meta.glow,
  };
}

function selectedStyle() {
  return levelStyle(selected.value?.level || "normal");
}

function itemTimeLabel(item) {
  if (item.kind === "countdown" && item.status === "running") {
    return formatCountdownClock(item.endsAt - reminderNow.value);
  }
  if (item.status === "snoozed" && item.snoozeUntil) {
    return `${formatTime(item.snoozeUntil)} 再提醒`;
  }
  if (item.kind === "countdown" && item.endsAt) {
    return formatDateTime(item.endsAt);
  }
  if (item.todayAt) {
    return `今天 ${formatTime(item.todayAt)}`;
  }
  return scheduleSummary(item);
}

function itemNextLabel(item) {
  if (item.status === "ringing") return "正在响铃";
  if (item.status === "completed") return "已完成";
  if (item.status === "off" || !item.enabled) return "已暂停";
  if (item.kind === "countdown" && item.status === "running") {
    return `剩 ${formatCountdownClock(item.endsAt - reminderNow.value)}`;
  }
  return nextFireLabel(item, reminderNow.value);
}

function selectItem(item) {
  if (!item) return;
  selectedId.value = item.id;
  view.value = "detail";
  editorError.value = "";
  noteCopied.value = false;
}

async function copyNote() {
  const text = String(selected.value?.note || "");
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    try {
      document.execCommand("copy");
    } catch {
      // Selection remains available for a manual Ctrl+C.
    }
    area.remove();
  }
  noteCopied.value = true;
  if (noteCopiedTimer) clearTimeout(noteCopiedTimer);
  noteCopiedTimer = setTimeout(() => {
    noteCopiedTimer = null;
    noteCopied.value = false;
  }, 1500);
}

function startCreate(kind = "countdown") {
  editTarget.value = {
    id: "",
    kind,
    title: "",
    note: "",
    level: "normal",
    enabled: true,
    sound: true,
    snoozeMinutes: 5,
    timeMinutes: 0,
    weekday: 1,
    day: 1,
  };
  editorError.value = "";
  view.value = "create";
  selectedId.value = "";
}

function startEdit() {
  if (!selected.value) return;
  editTarget.value = selected.value;
  editorError.value = "";
  view.value = "edit";
}

function cancelEdit() {
  editorError.value = "";
  view.value = "detail";
  editTarget.value = null;
}

async function handleSave(input) {
  if (saving.value) return;
  saving.value = true;
  editorError.value = "";
  try {
    if (view.value === "edit" && selected.value?.id) {
      const snapshot = await updateReminderAndRefresh(selected.value.id, input);
      selectedId.value = selected.value.id;
      ElMessage.success("提醒已更新");
      view.value = "detail";
      editTarget.value = null;
      return snapshot;
    }
    const snapshot = await createReminderAndRefresh(input);
    const created = snapshot.items
      .filter((item) => item.title === input.title)
      .sort((left, right) => right.createdAt - left.createdAt)[0];
    if (created) {
      selectedId.value = created.id;
      filter.value = "all";
    }
    ElMessage.success("提醒已创建");
    view.value = "detail";
    editTarget.value = null;
    return snapshot;
  } catch (error) {
    editorError.value = String(error?.message || error || "保存提醒失败");
    return null;
  } finally {
    saving.value = false;
  }
}

async function handleDelete() {
  const item = selected.value;
  if (!item) return;
  try {
    await ElMessageBox.confirm(
      `删除「${item.title}」后无法恢复，确定继续吗？`,
      "删除提醒",
      {
        confirmButtonText: "删除",
        cancelButtonText: "取消",
        type: "warning",
      },
    );
  } catch {
    return;
  }
  try {
    await deleteReminderAndRefresh(item.id);
    selectedId.value = "";
    view.value = "detail";
    const next = filteredItems.value[0];
    if (next) selectedId.value = next.id;
    ElMessage.success("提醒已删除");
  } catch (error) {
    ElMessage.error(String(error?.message || error || "删除失败"));
  }
}

async function handleToggleEnabled(value) {
  if (!selected.value) return;
  try {
    await setReminderEnabledAndRefresh(selected.value.id, value);
    ElMessage.success(value ? "提醒已启用" : "提醒已暂停");
  } catch (error) {
    ElMessage.error(String(error?.message || error || "操作失败"));
  }
}

async function handleSnooze(item = selected.value) {
  if (!item) return;
  try {
    await snoozeReminderAndRefresh(item.id);
    ElMessage.success(`已延时 ${snoozeLabel(item.snoozeMinutes)}`);
  } catch (error) {
    ElMessage.error(String(error?.message || error || "延时失败"));
  }
}

async function handleDismiss(item = selected.value) {
  if (!item) return;
  try {
    await dismissReminderAndRefresh(item.id);
    ElMessage.success("提醒已完成");
  } catch (error) {
    ElMessage.error(String(error?.message || error || "操作失败"));
  }
}

function ensureSelection() {
  if (view.value !== "detail") return;
  if (selectedId.value && findReminder(selectedId.value)) return;
  const next = filteredItems.value[0];
  selectedId.value = next ? next.id : "";
}

function applyInitial(id) {
  if (!id) {
    ensureSelection();
    return;
  }
  if (findReminder(id)) {
    filter.value = "all";
    selectedId.value = id;
    view.value = "detail";
    editorError.value = "";
  } else {
    ensureSelection();
  }
}

watch(
  () => props.initialReminderId,
  (id) => applyInitial(id),
  { immediate: true },
);

watch(
  () => reminderState.items,
  () => ensureSelection(),
  { deep: false },
);

watch(filter, () => {
  if (view.value !== "detail") return;
  if (!filteredItems.value.some((item) => item.id === selectedId.value)) {
    const next = filteredItems.value[0];
    selectedId.value = next ? next.id : "";
  }
});

onMounted(async () => {
  await initReminders();
  applyInitial(props.initialReminderId);
});

onBeforeUnmount(() => {
  if (noteCopiedTimer) clearTimeout(noteCopiedTimer);
  noteCopiedTimer = null;
  disposeReminders();
});
</script>

<template>
  <div class="reminders-panel">
    <div class="rem-toolbar">
      <div class="rem-tabs" role="tablist" aria-label="提醒分类">
        <button
          v-for="entry in filters"
          :key="entry.id"
          type="button"
          class="rem-tab"
          :class="{ active: filter === entry.id }"
          role="tab"
          :aria-selected="filter === entry.id"
          @click="filter = entry.id"
        >
          <span>{{ entry.label }}</span>
          <small v-if="counts[entry.id]" class="font-tabular">{{ counts[entry.id] }}</small>
        </button>
      </div>
      <button type="button" class="new-reminder-btn" @click="startCreate()">
        <Plus :size="14" :stroke-width="2" />
        新建提醒
      </button>
    </div>

    <div class="rem-body">
      <aside class="rem-list-pane">
        <div
          v-if="activeAlertReminder"
          class="ringing-banner"
          role="button"
          tabindex="0"
          :style="levelStyle(activeAlertReminder.level)"
          @click="selectItem(activeAlertReminder)"
          @keydown.enter="selectItem(activeAlertReminder)"
        >
          <span class="ringing-banner__icon">
            <BellRing :size="14" :stroke-width="1.9" />
          </span>
          <span class="ringing-banner__copy">
            <span>正在响铃 · {{ activeAlertReminder.title }}</span>
            <small>点击查看，或直接延时 / 完成</small>
          </span>
          <span class="ringing-banner__actions" @click.stop>
            <button type="button" @click="handleSnooze(activeAlertReminder)">
              延时 {{ alertSnooze }}
            </button>
            <button type="button" class="done" @click="handleDismiss(activeAlertReminder)">
              <Check :size="10" :stroke-width="2.2" />
              完成
            </button>
          </span>
        </div>

        <div v-if="reminderState.storageError" class="storage-warning">
          <Lock :size="11" :stroke-width="1.8" />
          {{ reminderState.storageError }}
        </div>

        <div class="rem-list aura-scroll">
          <button
            v-for="item in filteredItems"
            :key="item.id"
            type="button"
            class="rem-item"
            :class="{
              selected: selectedId === item.id && view === 'detail',
              ringing: item.status === 'ringing',
              completed: item.status === 'completed',
              off: item.status === 'off' || !item.enabled,
            }"
            :style="levelStyle(item.level)"
            @click="selectItem(item)"
          >
            <span class="rem-item__accent" />
            <span class="rem-item__icon">
              <component :is="kindIcons[item.kind] || BellRing" :size="15" :stroke-width="1.7" />
            </span>
            <span class="rem-item__body">
              <span class="rem-item__title-row">
                <span class="rem-item__title">{{ item.title }}</span>
                <span
                  class="rem-item__status"
                  :class="`tone-${statusMeta(item).tone}`"
                >
                  {{ statusMeta(item).label }}
                </span>
              </span>
              <span class="rem-item__meta">
                {{ itemTimeLabel(item) }}
                <template v-if="item.note"> · {{ item.note }}</template>
              </span>
              <span class="rem-item__foot">
                <span class="rem-item__level" :style="{ color: levelMeta(item.level).color }">
                  {{ levelMeta(item.level).name }}
                </span>
                <span class="rem-item__next">{{ itemNextLabel(item) }}</span>
              </span>
            </span>
            <ChevronRight :size="13" :stroke-width="1.7" class="rem-item__chevron" />
          </button>

          <div v-if="!filteredItems.length" class="rem-empty">
            <span class="rem-empty__icon"><BellRing :size="22" :stroke-width="1.4" /></span>
            <strong>{{ filter === "all" ? "还没有提醒" : "这个分类里还没有提醒" }}</strong>
            <p>创建一个倒计时、每日、每周或每月提醒，副岛会在到点时提醒你。</p>
            <button type="button" class="empty-create" @click="startCreate()">
              <Plus :size="12" />
              创建第一个提醒
            </button>
          </div>
        </div>

        <footer class="rem-side-foot">
          <span class="side-stat">
            <AlarmClock :size="11" :stroke-width="1.8" />
            今日 {{ todayPendingCount }} 个待提醒
          </span>
          <span v-if="runningCountdowns.length" class="side-stat is-running">
            <Hourglass :size="11" :stroke-width="1.8" />
            {{ runningCountdowns.length }} 个倒计时
          </span>
          <span class="side-lock" :title="reminderState.storagePath || '本地加密存储'">
            <ShieldCheck :size="11" :stroke-width="1.8" />
            {{ reminderState.encrypted ? "本地加密" : "本地保存" }}
          </span>
        </footer>
      </aside>

      <section class="rem-detail-pane">
        <ReminderEditor
          v-if="isEditing"
          :reminder="editTarget"
          :busy="saving"
          :error="editorError"
          @save="handleSave"
          @cancel="cancelEdit"
        />

        <div
          v-else-if="selected"
          class="rem-detail aura-scroll"
          :style="selectedStyle()"
        >
          <header class="detail-head">
            <span class="detail-level" :style="{ color: selectedLevel.color, borderColor: selectedLevel.border }">
              <span class="detail-level__dot" />
              {{ selectedLevel.name }}
            </span>
            <span class="detail-status" :class="`tone-${selectedStatus.tone}`">
              {{ selectedStatus.label }}
            </span>
            <span class="detail-head__spacer" />
            <AuraSwitch
              :model-value="selected.enabled"
              :disabled="selected.completed"
              label="启用提醒"
              @update:model-value="handleToggleEnabled"
            />
            <button type="button" class="detail-icon-btn" title="编辑提醒" @click="startEdit">
              <Pencil :size="14" :stroke-width="1.8" />
            </button>
            <button
              type="button"
              class="detail-icon-btn danger"
              title="删除提醒"
              @click="handleDelete"
            >
              <Trash2 :size="14" :stroke-width="1.8" />
            </button>
          </header>

          <div class="detail-hero">
            <div class="detail-hero__top">
              <div class="detail-hero__icon">
                <component :is="selectedIcon" :size="24" :stroke-width="1.55" />
              </div>
              <div class="detail-hero__copy">
                <span class="detail-kind">{{ selectedKind.name }} · {{ selectedKind.subtitle }}</span>
                <h1>{{ selected.title }}</h1>
                <div class="detail-note-row">
                  <p class="detail-note selectable">
                    {{ selected.note || "没有备注，点按编辑可以补充说明。" }}
                  </p>
                  <button
                    v-if="selected.note"
                    type="button"
                    class="detail-copy-btn"
                    :title="noteCopied ? '已复制备注' : '复制备注'"
                    @click.stop="copyNote"
                  >
                    <component
                      :is="noteCopied ? Check : Copy"
                      :size="11"
                      :stroke-width="1.9"
                    />
                    {{ noteCopied ? "已复制" : "复制" }}
                  </button>
                </div>
              </div>
              <div
                v-if="selected.kind === 'countdown' && selected.status === 'running'"
                class="countdown-ring"
                :style="{
                  '--ring-progress': `${selectedCountdownPercent * 3.6}deg`,
                }"
              >
                <div class="countdown-ring__inner">
                  <span class="font-tabular">{{ formatCountdownClock(selectedCountdownRemaining) }}</span>
                  <small>剩余</small>
                </div>
              </div>
            </div>

            <div class="detail-schedule">
              <div class="schedule-line">
                <Clock3 :size="14" :stroke-width="1.7" />
                <span>{{ scheduleSummary(selected) }}</span>
              </div>
              <div class="schedule-line schedule-line--next">
                <BellRing :size="14" :stroke-width="1.7" />
                <span>{{ nextFireLabel(selected, reminderNow) }}</span>
              </div>
            </div>
          </div>

          <div
            v-if="selected.status === 'ringing'"
            class="detail-alert-card"
            :style="levelStyle(selected.level)"
          >
            <span class="detail-alert-card__pulse">
              <BellRing :size="20" :stroke-width="1.8" />
            </span>
            <div class="detail-alert-card__copy">
              <strong>提醒正在响铃</strong>
              <p>副岛会一直保留，直到你延时或完成。当前延时设置为 {{ snoozeLabel(selected.snoozeMinutes) }}。</p>
            </div>
            <div class="detail-alert-card__actions">
              <button type="button" class="alert-btn" @click="handleSnooze()">
                <Clock3 :size="12" />
                延时 {{ snoozeLabel(selected.snoozeMinutes) }}
              </button>
              <button type="button" class="alert-btn done" @click="handleDismiss()">
                <Check :size="12" :stroke-width="2.1" />
                完成
              </button>
            </div>
          </div>

          <div v-else-if="selected.status === 'snoozed'" class="detail-info-card is-snoozed">
            <span class="detail-info-card__icon"><Clock3 :size="18" :stroke-width="1.7" /></span>
            <div>
              <strong>已延时</strong>
              <p>
                会在
                {{ selected.snoozeUntil ? formatDateTime(selected.snoozeUntil, { withYear: false }) : "稍后" }}
                再次提醒。你可以继续等待，或关闭此提醒。
              </p>
            </div>
          </div>

          <div v-else-if="selected.status === 'completed'" class="detail-info-card is-completed">
            <span class="detail-info-card__icon"><Check :size="18" :stroke-width="2" /></span>
            <div>
              <strong>已完成</strong>
              <p>一次性提醒完成后会留在这里作为记录。编辑并设置新的未来时间可以再次使用。</p>
            </div>
          </div>

          <div class="detail-grid">
            <div class="detail-meta-card">
              <span class="detail-meta-card__label">下次提醒</span>
              <strong>{{ nextFireLabel(selected, reminderNow) }}</strong>
              <small v-if="selected.nextFireAt">
                {{ relativeDay(selected.nextFireAt, reminderNow) }}
              </small>
            </div>
            <div class="detail-meta-card">
              <span class="detail-meta-card__label">提醒等级</span>
              <strong :style="{ color: selectedLevel.color }">{{ selectedLevel.name }}</strong>
              <small>{{ selectedLevel.hint }}</small>
            </div>
            <div class="detail-meta-card">
              <span class="detail-meta-card__label">延时设置</span>
              <strong>{{ snoozeLabel(selected.snoozeMinutes) }}</strong>
              <small>响铃时可一键延时</small>
            </div>
            <div class="detail-meta-card">
              <span class="detail-meta-card__label">提示音</span>
              <strong class="meta-with-icon">
                <Volume2 v-if="selected.sound" :size="13" :stroke-width="1.8" />
                <VolumeX v-else :size="13" :stroke-width="1.8" />
                {{ selected.sound ? "开启" : "静音" }}
              </strong>
              <small>可在高级设置中调整</small>
            </div>
          </div>

          <div class="detail-security">
            <Lock :size="12" :stroke-width="1.8" />
            <span>
              提醒数据保存在本机，并使用 Windows DPAPI 按当前用户加密。
              <span v-if="reminderState.storagePath" class="detail-path">{{ reminderState.storagePath }}</span>
            </span>
          </div>
        </div>

        <div v-else class="detail-empty">
          <span class="detail-empty__halo">
            <BellRing :size="34" :stroke-width="1.2" />
          </span>
          <h2>让岛替你记住</h2>
          <p>倒计时、每日、每周、每月与一次性提醒都可以在这里创建。到点后副岛会保持提示，直到你延时或完成。</p>
          <div class="empty-stats">
            <span><strong>{{ todayPendingCount }}</strong> 今日待提醒</span>
            <span><strong>{{ runningCountdowns.length }}</strong> 倒计时中</span>
            <span><strong>{{ reminderState.items.length }}</strong> 全部提醒</span>
          </div>
          <button type="button" class="empty-primary" @click="startCreate()">
            <Plus :size="14" :stroke-width="2" />
            新建提醒
          </button>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.reminders-panel {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  overflow: hidden;
}

.rem-toolbar {
  display: flex;
  height: 50px;
  flex: none;
  align-items: center;
  gap: 12px;
  padding: 0 18px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.055);
  background: rgba(8, 9, 14, 0.22);
}

.rem-tabs {
  display: flex;
  min-width: 0;
  flex: 1;
  gap: 2px;
}

.rem-tab {
  display: inline-flex;
  height: 28px;
  align-items: center;
  gap: 5px;
  padding: 0 12px;
  border-radius: 8px;
  color: rgba(220, 228, 248, 0.42);
  font-size: 10.5px;
  transition: all 0.16s ease;
}

.rem-tab:hover {
  color: rgba(240, 245, 255, 0.82);
  background: rgba(255, 255, 255, 0.035);
}

.rem-tab.active {
  color: #f4f7ff;
  background: rgba(138, 167, 255, 0.14);
  box-shadow: 0 0 0 1px rgba(138, 167, 255, 0.08) inset;
}

.rem-tab small {
  min-width: 15px;
  padding: 0 4px;
  border-radius: 99px;
  color: rgba(206, 219, 255, 0.52);
  background: rgba(255, 255, 255, 0.06);
  font-size: 7px;
  line-height: 13px;
  text-align: center;
}

.rem-tab.active small {
  color: #dfe8ff;
  background: rgba(138, 167, 255, 0.18);
}

.new-reminder-btn {
  display: inline-flex;
  height: 32px;
  flex: none;
  align-items: center;
  gap: 6px;
  padding: 0 14px;
  border: 1px solid rgba(171, 190, 255, 0.5);
  border-radius: 9px;
  color: #0b1120;
  background: linear-gradient(135deg, #bccbff, #8fa8ff);
  box-shadow: 0 7px 18px -13px rgba(138, 167, 255, 0.8);
  font-size: 10.5px;
  font-weight: 650;
  transition: all 0.16s ease;
}

.new-reminder-btn:hover {
  background: linear-gradient(135deg, #ccd8ff, #a2b6ff);
  transform: translateY(-1px);
}

.rem-body {
  display: flex;
  min-height: 0;
  flex: 1;
}

.rem-list-pane {
  display: flex;
  width: 362px;
  flex: none;
  flex-direction: column;
  min-height: 0;
  border-right: 1px solid rgba(255, 255, 255, 0.055);
  background: rgba(7, 8, 13, 0.16);
}

.ringing-banner {
  display: flex;
  width: calc(100% - 24px);
  flex: none;
  align-items: center;
  gap: 8px;
  margin: 12px 12px 0;
  padding: 10px;
  border: 1px solid var(--rem-border);
  border-radius: 11px;
  color: inherit;
  background:
    radial-gradient(120% 160% at 0% -30%, var(--rem-soft), transparent 62%),
    rgba(255, 255, 255, 0.025);
  text-align: left;
  cursor: pointer;
  animation: ringing-glow 2.4s ease-in-out infinite;
}

.ringing-banner__icon {
  display: inline-flex;
  width: 28px;
  height: 28px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  color: var(--rem-accent);
  background: var(--rem-soft);
  animation: ring-swing 1.5s ease-in-out infinite;
}

.ringing-banner__copy {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 2px;
}

.ringing-banner__copy > span {
  overflow: hidden;
  color: rgba(250, 251, 255, 0.94);
  font-size: 10px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ringing-banner__copy small {
  color: rgba(218, 228, 248, 0.4);
  font-size: 8px;
}

.ringing-banner__actions {
  display: flex;
  flex: none;
  gap: 3px;
}

.ringing-banner__actions button {
  display: inline-flex;
  height: 23px;
  align-items: center;
  gap: 3px;
  padding: 0 7px;
  border: 1px solid rgba(255, 255, 255, 0.1);
  border-radius: 7px;
  color: rgba(240, 244, 255, 0.78);
  background: rgba(255, 255, 255, 0.055);
  font-size: 8px;
  white-space: nowrap;
}

.ringing-banner__actions button.done {
  color: #fff;
  border-color: var(--rem-border);
  background: var(--rem-soft);
}

.storage-warning {
  display: flex;
  flex: none;
  align-items: center;
  gap: 6px;
  margin: 10px 12px 0;
  padding: 8px 9px;
  border: 1px solid rgba(255, 158, 179, 0.2);
  border-radius: 8px;
  color: rgba(255, 183, 198, 0.8);
  background: rgba(255, 92, 128, 0.06);
  font-size: 8.5px;
  line-height: 1.4;
}

.rem-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 12px;
}

.rem-item {
  position: relative;
  display: flex;
  width: 100%;
  align-items: stretch;
  gap: 9px;
  margin-bottom: 6px;
  padding: 10px 9px 9px 13px;
  overflow: hidden;
  border: 1px solid rgba(255, 255, 255, 0.052);
  border-radius: 11px;
  color: inherit;
  background: rgba(255, 255, 255, 0.018);
  text-align: left;
  transition:
    border-color 0.16s ease,
    background 0.16s ease,
    transform 0.16s ease;
}

.rem-item:hover {
  border-color: rgba(154, 178, 255, 0.16);
  background: rgba(255, 255, 255, 0.035);
}

.rem-item.selected {
  border-color: var(--rem-border);
  background:
    radial-gradient(120% 150% at 0% -30%, var(--rem-soft), transparent 64%),
    rgba(255, 255, 255, 0.035);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--rem-accent) 8%, transparent) inset;
}

.rem-item.ringing {
  border-color: var(--rem-border);
  animation: ringing-glow 2.4s ease-in-out infinite;
}

.rem-item.completed,
.rem-item.off {
  opacity: 0.6;
}

.rem-item__accent {
  position: absolute;
  left: 0;
  top: 10px;
  bottom: 10px;
  width: 2px;
  border-radius: 0 2px 2px 0;
  background: var(--rem-accent);
  box-shadow: 0 0 8px var(--rem-glow);
  opacity: 0.7;
}

.rem-item__icon {
  display: inline-flex;
  width: 30px;
  height: 30px;
  flex: none;
  align-items: center;
  justify-content: center;
  align-self: flex-start;
  border: 1px solid var(--rem-border);
  border-radius: 9px;
  color: var(--rem-accent);
  background: var(--rem-soft);
}

.rem-item__body {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 3px;
}

.rem-item__title-row {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 6px;
}

.rem-item__title {
  overflow: hidden;
  color: rgba(246, 249, 255, 0.92);
  font-size: 11.5px;
  font-weight: 590;
  letter-spacing: -0.005em;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.rem-item__status {
  flex: none;
  padding: 0 5px;
  border-radius: 99px;
  color: rgba(206, 219, 247, 0.42);
  background: rgba(255, 255, 255, 0.05);
  font-size: 6.5px;
  line-height: 12px;
}

.rem-item__status.tone-ringing {
  color: var(--rem-accent);
  background: var(--rem-soft);
}

.rem-item__status.tone-running {
  color: #c8f7e9;
  background: rgba(116, 240, 210, 0.11);
}

.rem-item__status.tone-snoozed {
  color: #ffdcab;
  background: rgba(255, 202, 114, 0.11);
}

.rem-item__status.tone-done {
  color: rgba(159, 237, 218, 0.65);
  background: rgba(116, 240, 210, 0.07);
}

.rem-item__meta {
  overflow: hidden;
  color: rgba(215, 225, 246, 0.43);
  font-size: 9.5px;
  line-height: 1.35;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.rem-item__foot {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 1px;
}

.rem-item__level {
  flex: none;
  font-size: 7.5px;
  font-weight: 600;
  letter-spacing: 0.04em;
}

.rem-item__next {
  overflow: hidden;
  color: rgba(211, 222, 245, 0.3);
  font-size: 7.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.rem-item__chevron {
  flex: none;
  align-self: center;
  color: rgba(255, 255, 255, 0.16);
}

.rem-item.selected .rem-item__chevron {
  color: var(--rem-accent);
}

.rem-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 58px 24px 20px;
  text-align: center;
}

.rem-empty__icon {
  display: inline-flex;
  width: 50px;
  height: 50px;
  align-items: center;
  justify-content: center;
  margin-bottom: 12px;
  border: 1px solid rgba(255, 255, 255, 0.07);
  border-radius: 50%;
  color: rgba(184, 201, 255, 0.54);
  background:
    radial-gradient(circle at 32% 24%, rgba(138, 167, 255, 0.16), transparent 60%),
    rgba(255, 255, 255, 0.025);
}

.rem-empty strong {
  color: rgba(239, 244, 255, 0.82);
  font-size: 12px;
  font-weight: 600;
}

.rem-empty p {
  max-width: 220px;
  margin: 6px 0 14px;
  color: rgba(207, 219, 242, 0.34);
  font-size: 9px;
  line-height: 1.6;
}

.empty-create {
  display: inline-flex;
  height: 28px;
  align-items: center;
  gap: 5px;
  padding: 0 11px;
  border: 1px solid rgba(154, 178, 255, 0.24);
  border-radius: 8px;
  color: rgba(218, 229, 255, 0.8);
  background: rgba(138, 167, 255, 0.09);
  font-size: 9px;
}

.rem-side-foot {
  display: flex;
  flex: none;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  padding: 10px 14px;
  border-top: 1px solid rgba(255, 255, 255, 0.05);
  background: rgba(6, 7, 11, 0.18);
}

.side-stat,
.side-lock {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: rgba(205, 217, 242, 0.32);
  font-size: 8px;
}

.side-stat.is-running {
  color: rgba(150, 235, 214, 0.52);
}

.side-lock {
  margin-left: auto;
  color: rgba(150, 235, 214, 0.38);
}

.rem-detail-pane {
  position: relative;
  display: flex;
  min-width: 0;
  min-height: 0;
  flex: 1;
  overflow: hidden;
}

.rem-detail {
  width: 100%;
  height: 100%;
  overflow-y: auto;
  padding: 25px 27px 22px;
  background:
    radial-gradient(75% 70% at 100% 0%, var(--rem-soft), transparent 55%),
    transparent;
}

.detail-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.detail-level {
  display: inline-flex;
  height: 23px;
  align-items: center;
  gap: 5px;
  padding: 0 9px;
  border: 1px solid;
  border-radius: 99px;
  background: color-mix(in srgb, currentColor 9%, transparent);
  font-size: 9px;
  font-weight: 600;
}

.detail-level__dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
  box-shadow: 0 0 7px currentColor;
}

.detail-status {
  display: inline-flex;
  height: 22px;
  align-items: center;
  padding: 0 8px;
  border-radius: 99px;
  color: rgba(205, 218, 243, 0.4);
  background: rgba(255, 255, 255, 0.045);
  font-size: 8px;
}

.detail-status.tone-ringing {
  color: var(--rem-accent);
  background: var(--rem-soft);
}

.detail-status.tone-running {
  color: #c9f8ea;
  background: rgba(116, 240, 210, 0.1);
}

.detail-status.tone-snoozed {
  color: #ffdfad;
  background: rgba(255, 202, 114, 0.1);
}

.detail-status.tone-done {
  color: rgba(159, 237, 218, 0.66);
  background: rgba(116, 240, 210, 0.07);
}

.detail-head__spacer {
  flex: 1;
}

.detail-icon-btn {
  display: inline-flex;
  width: 30px;
  height: 30px;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 8px;
  color: rgba(219, 227, 247, 0.44);
  background: rgba(255, 255, 255, 0.025);
  transition: all 0.16s ease;
}

.detail-icon-btn:hover {
  color: #fff;
  border-color: rgba(255, 255, 255, 0.13);
  background: rgba(255, 255, 255, 0.055);
}

.detail-icon-btn.danger:hover {
  color: #ffadbf;
  border-color: rgba(255, 125, 156, 0.26);
  background: rgba(255, 92, 128, 0.07);
}

.detail-hero {
  margin-top: 20px;
  padding: 19px;
  border: 1px solid var(--rem-border);
  border-radius: 16px;
  background:
    radial-gradient(120% 130% at 0% -10%, var(--rem-soft), transparent 62%),
    linear-gradient(150deg, rgba(255, 255, 255, 0.035), rgba(255, 255, 255, 0.012));
  box-shadow: 0 16px 40px -32px var(--rem-glow);
}

.detail-hero__top {
  display: flex;
  align-items: flex-start;
  gap: 14px;
}

.detail-hero__icon {
  display: inline-flex;
  width: 48px;
  height: 48px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--rem-border);
  border-radius: 14px;
  color: var(--rem-accent);
  background: var(--rem-soft);
  box-shadow: 0 0 24px -13px var(--rem-glow);
}

.detail-hero__copy {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 4px;
  padding-top: 1px;
}

.detail-kind {
  color: rgba(208, 220, 246, 0.36);
  font-size: 8px;
  font-weight: 600;
  letter-spacing: 0.12em;
}

.detail-hero__copy h1 {
  margin: 0;
  overflow-wrap: anywhere;
  color: rgba(249, 251, 255, 0.96);
  font-size: 24px;
  font-weight: 620;
  letter-spacing: -0.03em;
  line-height: 1.18;
}

.detail-note-row {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin-top: 2px;
}

.detail-hero__copy .detail-note {
  flex: 1;
  min-width: 0;
  margin: 0;
  color: rgba(220, 230, 248, 0.68);
  font-size: 13px;
  line-height: 1.6;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  user-select: text;
  -webkit-user-select: text;
  cursor: text;
}

.detail-copy-btn {
  display: inline-flex;
  height: 24px;
  flex: none;
  align-items: center;
  gap: 4px;
  padding: 0 8px;
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 7px;
  color: rgba(219, 227, 247, 0.58);
  background: rgba(255, 255, 255, 0.035);
  font-size: 9px;
  line-height: 1;
  transition: all 0.16s ease;
}

.detail-copy-btn:hover {
  color: #fff;
  border-color: rgba(154, 178, 255, 0.32);
  background: rgba(138, 167, 255, 0.1);
}

.countdown-ring {
  position: relative;
  display: inline-flex;
  width: 78px;
  height: 78px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  background:
    radial-gradient(closest-side, #10111a 77%, transparent 78% 100%),
    conic-gradient(var(--rem-accent) 0 var(--ring-progress), rgba(255, 255, 255, 0.07) var(--ring-progress) 360deg);
  box-shadow: 0 0 28px -17px var(--rem-glow);
}

.countdown-ring__inner {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 1px;
}

.countdown-ring__inner span {
  color: rgba(249, 251, 255, 0.94);
  font-size: 13px;
  font-weight: 700;
  letter-spacing: -0.03em;
}

.countdown-ring__inner small {
  color: var(--rem-accent);
  font-size: 7px;
  letter-spacing: 0.06em;
}

.detail-schedule {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
  margin-top: 16px;
}

.schedule-line {
  display: inline-flex;
  height: 28px;
  align-items: center;
  gap: 6px;
  padding: 0 10px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 8px;
  color: rgba(220, 229, 249, 0.62);
  background: rgba(255, 255, 255, 0.028);
  font-size: 9px;
}

.schedule-line--next {
  color: var(--rem-accent);
  border-color: var(--rem-border);
  background: var(--rem-soft);
}

.detail-alert-card {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 12px;
  padding: 13px 14px;
  border: 1px solid var(--rem-border);
  border-radius: 13px;
  background:
    radial-gradient(120% 160% at 0% -30%, var(--rem-soft), transparent 60%),
    rgba(255, 255, 255, 0.02);
}

.detail-alert-card__pulse {
  display: inline-flex;
  width: 38px;
  height: 38px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  color: var(--rem-accent);
  background: var(--rem-soft);
  animation: ring-swing 1.5s ease-in-out infinite;
}

.detail-alert-card__copy {
  min-width: 0;
  flex: 1;
}

.detail-alert-card__copy strong {
  color: rgba(250, 252, 255, 0.94);
  font-size: 11px;
}

.detail-alert-card__copy p {
  margin: 3px 0 0;
  color: rgba(218, 228, 248, 0.42);
  font-size: 9px;
  line-height: 1.5;
}

.detail-alert-card__actions {
  display: flex;
  flex: none;
  gap: 6px;
}

.alert-btn {
  display: inline-flex;
  height: 30px;
  align-items: center;
  gap: 5px;
  padding: 0 11px;
  border: 1px solid rgba(255, 255, 255, 0.09);
  border-radius: 8px;
  color: rgba(239, 244, 255, 0.74);
  background: rgba(255, 255, 255, 0.045);
  font-size: 9px;
}

.alert-btn.done {
  color: #fff;
  border-color: var(--rem-border);
  background: var(--rem-soft);
}

.detail-info-card {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  margin-top: 12px;
  padding: 12px 14px;
  border: 1px solid rgba(255, 202, 114, 0.16);
  border-radius: 11px;
  background: rgba(255, 202, 114, 0.045);
}

.detail-info-card.is-completed {
  border-color: rgba(116, 240, 210, 0.14);
  background: rgba(116, 240, 210, 0.035);
}

.detail-info-card__icon {
  display: inline-flex;
  width: 30px;
  height: 30px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 9px;
  color: #ffd79b;
  background: rgba(255, 202, 114, 0.1);
}

.detail-info-card.is-completed .detail-info-card__icon {
  color: #8ff0da;
  background: rgba(116, 240, 210, 0.09);
}

.detail-info-card strong {
  color: rgba(245, 248, 255, 0.86);
  font-size: 10px;
}

.detail-info-card p {
  margin: 3px 0 0;
  color: rgba(213, 224, 246, 0.38);
  font-size: 9px;
  line-height: 1.55;
}

.detail-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 7px;
  margin-top: 12px;
}

.detail-meta-card {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 3px;
  padding: 12px;
  border: 1px solid rgba(255, 255, 255, 0.055);
  border-radius: 11px;
  background: rgba(255, 255, 255, 0.022);
}

.detail-meta-card__label {
  color: rgba(205, 217, 242, 0.3);
  font-size: 8px;
  font-weight: 550;
  letter-spacing: 0.05em;
}

.detail-meta-card strong {
  overflow: hidden;
  color: rgba(241, 246, 255, 0.84);
  font-size: 10.5px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.detail-meta-card small {
  overflow: hidden;
  color: rgba(205, 217, 242, 0.28);
  font-size: 7.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.meta-with-icon {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.detail-security {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  margin-top: 16px;
  padding: 10px 12px;
  border: 1px solid rgba(116, 240, 210, 0.09);
  border-radius: 9px;
  color: rgba(168, 225, 212, 0.4);
  background: rgba(116, 240, 210, 0.025);
  font-size: 8px;
  line-height: 1.55;
}

.detail-security :deep(svg) {
  flex: none;
  margin-top: 1px;
}

.detail-path {
  display: block;
  overflow-wrap: anywhere;
  margin-top: 2px;
  color: rgba(168, 225, 212, 0.26);
  font-family: "Cascadia Code", Consolas, monospace;
  font-size: 7.5px;
}

.detail-empty {
  display: flex;
  width: 100%;
  height: 100%;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: 36px;
  text-align: center;
  background:
    radial-gradient(60% 55% at 50% 20%, rgba(138, 167, 255, 0.055), transparent 65%),
    transparent;
}

.detail-empty__halo {
  display: inline-flex;
  width: 92px;
  height: 92px;
  align-items: center;
  justify-content: center;
  margin-bottom: 18px;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 50%;
  color: rgba(183, 201, 255, 0.52);
  background:
    radial-gradient(circle at 34% 22%, rgba(138, 167, 255, 0.18), transparent 58%),
    rgba(255, 255, 255, 0.02);
  box-shadow: 0 0 70px -28px rgba(138, 167, 255, 0.35);
}

.detail-empty h2 {
  margin: 0;
  color: rgba(245, 248, 255, 0.92);
  font-size: 24px;
  font-weight: 600;
  letter-spacing: -0.03em;
}

.detail-empty p {
  max-width: 360px;
  margin: 9px 0 19px;
  color: rgba(208, 220, 244, 0.36);
  font-size: 10.5px;
  line-height: 1.65;
}

.empty-stats {
  display: flex;
  gap: 20px;
  margin-bottom: 22px;
}

.empty-stats span {
  color: rgba(207, 219, 243, 0.32);
  font-size: 8.5px;
}

.empty-stats strong {
  margin-right: 3px;
  color: rgba(238, 244, 255, 0.8);
  font-size: 13px;
  font-weight: 650;
}

.empty-primary {
  display: inline-flex;
  height: 36px;
  align-items: center;
  gap: 6px;
  padding: 0 18px;
  border: 1px solid rgba(171, 190, 255, 0.5);
  border-radius: 10px;
  color: #0b1120;
  background: linear-gradient(135deg, #bccbff, #8fa8ff);
  font-size: 10.5px;
  font-weight: 650;
}

@keyframes ringing-glow {
  0%,
  100% {
    box-shadow: 0 0 0 0 transparent;
  }
  50% {
    box-shadow: 0 0 22px -12px var(--rem-glow);
  }
}

@keyframes ring-swing {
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

@media (max-width: 980px) {
  .rem-list-pane {
    width: 320px;
  }
  .detail-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .detail-alert-card {
    flex-wrap: wrap;
  }
  .detail-alert-card__actions {
    width: 100%;
    justify-content: flex-end;
  }
}
</style>
