<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import {
  Keyboard,
  RotateCcw,
  Volume1,
  Volume2,
  VolumeX,
  X,
} from "lucide-vue-next";
import { isTauri } from "../lib/tauri";
import { settings } from "../composables/useSettings";
import {
  VOLUME_STEP,
  acceleratorParts,
  flushVolume,
  initVolumeControls,
  normalizeShortcut,
  previewVolume,
  refreshVolume,
  resetVolumeShortcuts,
  volumeState,
} from "../composables/useVolume";

const desktop = isTauri();
const recording = ref("");
const recordNote = ref("");
let refreshTimer = null;

const volumeIcon = computed(() => {
  if (volumeState.muted || volumeState.level === 0) return VolumeX;
  if (volumeState.level < 50) return Volume1;
  return Volume2;
});

const volumeValue = computed(() => {
  if (volumeState.muted) return "静音";
  if (!volumeState.ready) return "--";
  return volumeState.level;
});

const rows = computed(() => [
  {
    id: "up",
    title: "音量增加",
    desc: `全局快捷键 · +${VOLUME_STEP}`,
    icon: Volume2,
    parts: acceleratorParts(settings.volumeUpShortcut),
    value: settings.volumeUpShortcut,
  },
  {
    id: "down",
    title: "音量降低",
    desc: `全局快捷键 · -${VOLUME_STEP}`,
    icon: Volume1,
    parts: acceleratorParts(settings.volumeDownShortcut),
    value: settings.volumeDownShortcut,
  },
]);

function handleSliderInput(value) {
  previewVolume(value);
}

function handleSliderChange(value) {
  flushVolume(value);
}

function startRecording(which) {
  if (!desktop) return;
  recording.value = which;
  recordNote.value = "";
}

function stopRecording() {
  recording.value = "";
  recordNote.value = "";
}

function clearShortcut(which) {
  if (which === "up") settings.volumeUpShortcut = "";
  else settings.volumeDownShortcut = "";
  stopRecording();
}

function resetShortcuts() {
  resetVolumeShortcuts();
  stopRecording();
}

function keyTokenFromEvent(event) {
  const code = event.code || "";
  if (
    /^(Key[A-Z]|Digit\d|F\d{1,2}|Arrow(Up|Down|Left|Right)|Numpad[A-Za-z0-9]+|Space|Equal|Minus|Comma|Period|Slash|Semicolon|Quote|BracketLeft|BracketRight|Backslash|Backquote|Enter|Tab|PageUp|PageDown|Home|End|Insert|Delete|Backspace)$/.test(
      code,
    )
  ) {
    return code;
  }
  const map = {
    " ": "Space",
    "+": "Equal",
    "=": "Equal",
    "-": "Minus",
    ",": "Comma",
    ".": "Period",
    "/": "Slash",
    ";": "Semicolon",
    "'": "Quote",
    "[": "BracketLeft",
    "]": "BracketRight",
    "\\": "Backslash",
    "`": "Backquote",
    ArrowUp: "ArrowUp",
    Up: "ArrowUp",
    ArrowDown: "ArrowDown",
    Down: "ArrowDown",
    ArrowLeft: "ArrowLeft",
    Left: "ArrowLeft",
    ArrowRight: "ArrowRight",
    Right: "ArrowRight",
    Enter: "Enter",
    Tab: "Tab",
    PageUp: "PageUp",
    PageDown: "PageDown",
    Home: "Home",
    End: "End",
    Insert: "Insert",
    Delete: "Delete",
    Backspace: "Backspace",
  };
  if (map[event.key]) return map[event.key];
  if (/^F\d{1,2}$/i.test(event.key)) return event.key.toUpperCase();
  if (/^[a-z0-9]$/i.test(event.key)) return `Key${event.key.toUpperCase()}`;
  return "";
}

function handleKeydown(event) {
  if (!recording.value) return;
  event.preventDefault();
  event.stopPropagation();

  if (event.key === "Escape") {
    stopRecording();
    return;
  }

  const modifiers = [];
  if (event.ctrlKey) modifiers.push("Ctrl");
  if (event.altKey) modifiers.push("Alt");
  if (event.shiftKey) modifiers.push("Shift");
  if (event.metaKey) modifiers.push("Super");

  if (["Control", "Alt", "Shift", "Meta"].includes(event.key)) {
    recordNote.value = "继续按下字母、数字或功能键";
    return;
  }

  if (
    (event.key === "Backspace" || event.key === "Delete") &&
    modifiers.length === 0
  ) {
    clearShortcut(recording.value);
    return;
  }

  const token = keyTokenFromEvent(event);
  if (!token) {
    recordNote.value = "这个按键暂不支持，请换一个组合";
    return;
  }
  if (!modifiers.length && !/^F\d{1,2}$/.test(token)) {
    recordNote.value = "请至少按住 Ctrl、Alt、Shift 或 Win 中的一个";
    return;
  }

  const accelerator = [...modifiers, token].join("+");
  const which = recording.value;
  const other =
    which === "up" ? settings.volumeDownShortcut : settings.volumeUpShortcut;
  if (normalizeShortcut(other).toLowerCase() === accelerator.toLowerCase()) {
    recordNote.value = "这组快捷键已被另一项使用，请换一组";
    return;
  }

  if (which === "up") settings.volumeUpShortcut = accelerator;
  else settings.volumeDownShortcut = accelerator;
  stopRecording();
}

onMounted(() => {
  if (desktop) {
    initVolumeControls();
    refreshTimer = setInterval(() => refreshVolume({ quiet: true }), 3500);
  }
  window.addEventListener("keydown", handleKeydown, true);
});

onBeforeUnmount(() => {
  if (refreshTimer) clearInterval(refreshTimer);
  refreshTimer = null;
  window.removeEventListener("keydown", handleKeydown, true);
});
</script>

<template>
  <div class="feature-panel">
    <section class="volume-card">
      <div class="volume-card__top">
        <span class="volume-glyph">
          <component :is="volumeIcon" :size="22" :stroke-width="1.7" />
        </span>
        <div class="volume-card__copy">
          <span class="volume-card__label">系统主音量</span>
          <span class="volume-card__sub">
            {{
              volumeState.muted
                ? "当前已静音，拖动滑杆可恢复声音"
                : `每次快捷键 ±${VOLUME_STEP}`
            }}
          </span>
        </div>
        <span class="volume-value font-tabular">
          {{ volumeValue
          }}<small v-if="volumeState.ready && !volumeState.muted">%</small>
        </span>
      </div>

      <el-slider
        class="volume-slider"
        :model-value="volumeState.level"
        :show-tooltip="false"
        :step="1"
        :disabled="!desktop"
        @update:model-value="handleSliderInput"
        @change="handleSliderChange"
      />

      <div class="volume-scale" aria-hidden="true">
        <span>0</span>
        <span>50</span>
        <span>100</span>
      </div>

      <p v-if="volumeState.error" class="control-error">{{ volumeState.error }}</p>
    </section>

    <section class="shortcut-section">
      <div class="section-head">
        <div class="section-head__copy">
          <span class="section-title">音量快捷键</span>
          <span class="section-sub">关闭面板、切到别的窗口后仍然生效</span>
        </div>
        <button type="button" class="text-button" @click="resetShortcuts">
          <RotateCcw :size="12" />
          恢复默认
        </button>
      </div>

      <div
        v-for="row in rows"
        :key="row.id"
        class="shortcut-row"
        :class="{ 'is-recording': recording === row.id }"
      >
        <span class="shortcut-icon">
          <component :is="row.icon" :size="17" :stroke-width="1.7" />
        </span>
        <div class="shortcut-copy">
          <span class="shortcut-title">{{ row.title }}</span>
          <span class="shortcut-desc">{{ row.desc }}</span>
        </div>
        <div class="shortcut-actions">
          <button
            type="button"
            class="shortcut-chip"
            :class="{
              'is-recording': recording === row.id,
              'is-empty': !row.parts.length && recording !== row.id,
            }"
            :disabled="!desktop"
            @click="startRecording(row.id)"
          >
            <template v-if="recording === row.id">
              <span class="record-dot" />
              按下组合键…
            </template>
            <template v-else-if="row.parts.length">
              <kbd v-for="part in row.parts" :key="`${row.id}-${part}`">{{ part }}</kbd>
            </template>
            <template v-else>未设置</template>
          </button>
          <button
            v-if="row.parts.length && recording !== row.id"
            type="button"
            class="shortcut-clear"
            title="清除快捷键"
            @click="clearShortcut(row.id)"
          >
            <X :size="13" :stroke-width="2" />
          </button>
        </div>
      </div>

      <p v-if="recording" class="record-hint">
        {{
          recordNote ||
          "按 Esc 取消。建议使用 Ctrl / Alt / Shift 组合，避免与常用按键冲突。"
        }}
      </p>

      <p v-if="volumeState.shortcutError" class="control-error">
        {{ volumeState.shortcutError }}
      </p>
      <p v-else-if="volumeState.shortcutsPending" class="control-note">
        正在应用快捷键…
      </p>
    </section>

    <section class="control-tip">
      <Keyboard :size="16" :stroke-width="1.7" />
      <p>
        快捷键由系统全局注册。如果组合键已被其他程序占用，会在这里提示注册失败，换一组即可。
      </p>
    </section>

    <section v-if="!desktop" class="control-tip is-warning">
      <VolumeX :size="16" :stroke-width="1.7" />
      <p>音量控制与全局快捷键需要桌面版 灵屿Aura Isle。当前是浏览器预览。</p>
    </section>
  </div>
</template>

<style scoped>
.feature-panel {
  width: 100%;
}

.volume-card {
  padding: 18px 18px 15px;
  border: 1px solid rgba(255, 255, 255, 0.075);
  border-radius: 16px;
  background:
    radial-gradient(120% 150% at 8% -20%, rgba(138, 167, 255, 0.1), transparent 54%),
    linear-gradient(155deg, rgba(255, 255, 255, 0.045), rgba(255, 255, 255, 0.017));
  box-shadow: 0 2px 0 rgba(255, 255, 255, 0.035) inset;
}

.volume-card__top {
  display: flex;
  align-items: center;
  gap: 13px;
}

.volume-glyph {
  display: inline-flex;
  width: 46px;
  height: 46px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(138, 167, 255, 0.14);
  border-radius: 13px;
  color: rgba(198, 214, 255, 0.82);
  background: rgba(138, 167, 255, 0.075);
}

.volume-card__copy {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 3px;
}

.volume-card__label {
  color: rgba(244, 247, 255, 0.86);
  font-size: 15px;
  font-weight: 550;
  letter-spacing: -0.01em;
}

.volume-card__sub {
  overflow: hidden;
  color: rgba(219, 225, 244, 0.32);
  font-size: 11.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.volume-value {
  flex: none;
  color: #f7f9ff;
  font-size: 34px;
  font-weight: 520;
  letter-spacing: -0.06em;
  line-height: 1;
}

.volume-value small {
  margin-left: 2px;
  color: rgba(244, 246, 254, 0.38);
  font-size: 13px;
  font-weight: 500;
  letter-spacing: 0;
}

.volume-slider {
  margin-top: 9px;
}

.volume-slider :deep(.el-slider__runway) {
  height: 4px;
  margin: 13px 0 4px;
  border-radius: 99px;
  background: rgba(255, 255, 255, 0.085);
}

.volume-slider :deep(.el-slider__bar) {
  height: 4px;
  border-radius: 99px;
  background: linear-gradient(90deg, rgba(138, 167, 255, 0.82), rgba(116, 240, 210, 0.94));
}

.volume-slider :deep(.el-slider__button-wrapper) {
  top: -16px;
}

.volume-slider :deep(.el-slider__button) {
  width: 13px;
  height: 13px;
  border: 2px solid #e4ebff;
  background: #0c0c13;
  box-shadow:
    0 0 0 3px rgba(138, 167, 255, 0.08),
    0 0 12px rgba(138, 167, 255, 0.4);
  transition: transform 0.16s ease, box-shadow 0.16s ease;
}

.volume-slider :deep(.el-slider__button-wrapper:hover .el-slider__button) {
  transform: scale(1.12);
  box-shadow:
    0 0 0 4px rgba(138, 167, 255, 0.12),
    0 0 15px rgba(116, 240, 210, 0.38);
}

.volume-slider.is-disabled :deep(.el-slider__bar) {
  background: rgba(255, 255, 255, 0.16);
}

.volume-scale {
  display: flex;
  justify-content: space-between;
  margin-top: 1px;
  color: rgba(219, 225, 244, 0.2);
  font-size: 10px;
  font-variant-numeric: tabular-nums;
}

.control-error {
  margin-top: 9px;
  padding: 7px 9px;
  border: 1px solid rgba(255, 120, 147, 0.12);
  border-radius: 7px;
  color: rgba(255, 165, 185, 0.8);
  background: rgba(255, 95, 125, 0.045);
  font-size: 11px;
  line-height: 1.5;
}

.control-note {
  margin-top: 8px;
  color: rgba(159, 237, 218, 0.45);
  font-size: 11px;
}

.shortcut-section {
  margin-top: 22px;
}

.section-head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 10px;
  padding: 0 2px;
}

.section-head__copy {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.section-title {
  color: rgba(238, 241, 250, 0.72);
  font-size: 14px;
  font-weight: 550;
  letter-spacing: 0.02em;
}

.section-sub {
  color: rgba(219, 224, 242, 0.26);
  font-size: 11px;
}

.text-button {
  display: inline-flex;
  height: 28px;
  flex: none;
  align-items: center;
  gap: 4px;
  padding: 0 9px;
  border: 1px solid transparent;
  border-radius: 6px;
  color: rgba(209, 219, 246, 0.35);
  background: transparent;
  font-size: 11px;
  transition: all 0.16s ease;
}

.text-button:hover {
  color: rgba(235, 241, 255, 0.72);
  border-color: rgba(255, 255, 255, 0.06);
  background: rgba(255, 255, 255, 0.04);
}

.shortcut-row {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 10px;
  padding: 12px 13px;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.027);
  transition:
    border-color 0.18s ease,
    background 0.18s ease;
}

.shortcut-row.is-recording {
  border-color: rgba(138, 167, 255, 0.28);
  background: rgba(138, 167, 255, 0.055);
}

.shortcut-icon {
  display: inline-flex;
  width: 36px;
  height: 36px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 9px;
  color: rgba(204, 216, 255, 0.56);
  background: rgba(255, 255, 255, 0.04);
}

.shortcut-copy {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 2px;
}

.shortcut-title {
  color: rgba(237, 241, 252, 0.68);
  font-size: 13.5px;
  font-weight: 500;
}

.shortcut-desc {
  color: rgba(218, 224, 242, 0.27);
  font-size: 11px;
}

.shortcut-actions {
  display: flex;
  flex: none;
  align-items: center;
  gap: 4px;
}

.shortcut-chip {
  display: inline-flex;
  min-height: 32px;
  align-items: center;
  gap: 4px;
  padding: 0 9px;
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 7px;
  color: rgba(235, 240, 254, 0.66);
  background: rgba(255, 255, 255, 0.035);
  font-family: inherit;
  font-size: 11.5px;
  white-space: nowrap;
  transition: all 0.17s ease;
}

.shortcut-chip:hover {
  color: rgba(252, 253, 255, 0.94);
  border-color: rgba(138, 167, 255, 0.2);
  background: rgba(138, 167, 255, 0.07);
}

.shortcut-chip.is-recording {
  color: rgba(206, 220, 255, 0.88);
  border-color: rgba(138, 167, 255, 0.3);
  background: rgba(138, 167, 255, 0.09);
}

.shortcut-chip.is-empty {
  color: rgba(222, 228, 246, 0.3);
  border-style: dashed;
  background: transparent;
}

.shortcut-chip:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}

.shortcut-chip kbd {
  display: inline-flex;
  min-width: 22px;
  height: 22px;
  align-items: center;
  justify-content: center;
  padding: 0 4px;
  border: 1px solid rgba(255, 255, 255, 0.09);
  border-bottom-color: rgba(0, 0, 0, 0.35);
  border-radius: 4px;
  color: rgba(242, 245, 255, 0.78);
  background: rgba(255, 255, 255, 0.055);
  box-shadow: 0 1px 0 rgba(255, 255, 255, 0.04) inset;
  font-family: inherit;
  font-size: 10.5px;
  line-height: 1;
}

.record-dot {
  width: 4px;
  height: 4px;
  margin-right: 3px;
  border-radius: 50%;
  background: #ff93ad;
  box-shadow: 0 0 6px rgba(255, 147, 173, 0.6);
  animation: record-breathe 1.2s ease-in-out infinite;
}

.shortcut-clear {
  display: inline-flex;
  width: 26px;
  height: 26px;
  align-items: center;
  justify-content: center;
  border-radius: 5px;
  color: rgba(224, 230, 248, 0.26);
  transition: all 0.16s ease;
}

.shortcut-clear:hover {
  color: rgba(255, 183, 199, 0.85);
  background: rgba(255, 110, 140, 0.08);
}

.record-hint {
  margin-top: 7px;
  padding-left: 2px;
  color: rgba(209, 221, 249, 0.36);
  font-size: 11px;
  line-height: 1.5;
}

.control-tip {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  margin-top: 20px;
  padding: 13px 14px;
  border: 1px solid rgba(116, 240, 210, 0.07);
  border-radius: 12px;
  color: rgba(174, 224, 216, 0.34);
  background: rgba(116, 240, 210, 0.025);
}

.control-tip svg {
  flex: none;
  margin-top: 1px;
  color: rgba(116, 240, 210, 0.42);
}

.control-tip p {
  font-size: 11px;
  line-height: 1.55;
}

.control-tip.is-warning {
  border-color: rgba(255, 202, 115, 0.1);
  color: rgba(255, 218, 160, 0.45);
  background: rgba(255, 202, 115, 0.03);
}

.control-tip.is-warning svg {
  color: rgba(255, 202, 115, 0.5);
}

@keyframes record-breathe {
  0%,
  100% {
    opacity: 0.5;
  }
  50% {
    opacity: 1;
  }
}
</style>
