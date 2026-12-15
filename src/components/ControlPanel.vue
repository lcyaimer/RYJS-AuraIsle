<script setup>
import { computed } from "vue";
import { BellRing, Captions, Moon, Monitor, Palette, Sun, Zap } from "lucide-vue-next";
import AuraSwitch from "./AuraSwitch.vue";
import WaveVisual from "./WaveVisual.vue";
import {
  ISLAND_COLOR_PRESETS,
  PANEL_THEMES,
  WAVE_STYLES,
  settings,
} from "../composables/useSettings";

defineProps({
  embedded: { type: Boolean, default: false },
});

const presetColors = ISLAND_COLOR_PRESETS.map((preset) => preset.value);
const themeIcons = { system: Monitor, dark: Moon, light: Sun };
const lyricOffsetLabel = computed(() => {
  const value = Math.round(Number(settings.lyricOffsetMs) || 0);
  if (!value) return "精确同步";
  return value > 0 ? `延后 ${value} ms` : `提前 ${-value} ms`;
});

function resetLyricOffset() {
  settings.lyricOffsetMs = 0;
}
</script>

<template>
  <div class="control-panel aura-scroll" :class="{ 'is-embedded': embedded }">
    <section class="island-style-section">
      <div class="section-head">
        <div class="section-head__copy">
          <span class="section-title">主岛外观</span>
          <span class="section-sub">跟随系统里任何声音跳动，不只是音乐</span>
        </div>
        <span class="style-badge">
          <Palette :size="11" />
          {{ settings.audioEffectEnabled ? "律动" : "动效已关" }}
        </span>
      </div>

      <div class="island-style-card">
        <div class="style-row">
          <div class="offset-head">
            <span class="style-label">声音动效</span>
            <AuraSwitch v-model="settings.audioEffectEnabled" label="声音动效" />
          </div>
          <div
            class="effect-grid effect-grid--single"
            :class="{ 'is-off': !settings.audioEffectEnabled }"
          >
            <button
              v-for="style in WAVE_STYLES"
              :key="style.id"
              type="button"
              class="effect-card"
              :class="{ active: settings.audioEffectEnabled }"
              :title="style.description"
              @click="settings.audioEffectEnabled = !settings.audioEffectEnabled"
            >
              <span class="effect-preview">
                <WaveVisual
                  :style-id="style.id"
                  variant="mini"
                  :demo="settings.audioEffectEnabled"
                  :active="settings.audioEffectEnabled"
                />
              </span>
              <span class="effect-name">{{ style.name }}</span>
              <span class="effect-desc">鼓点 · 低音 · 人声</span>
            </button>
          </div>
        </div>

        <div class="hairline" />

        <div class="style-row style-row--inline">
          <span class="style-label">
            <Captions :size="13" :stroke-width="1.8" />
            主岛歌词
          </span>
          <AuraSwitch v-model="settings.islandLyricsEnabled" label="主岛歌词" />
        </div>

        <div class="hairline" />

        <div class="style-row style-row--inline">
          <span class="style-label">
            <Captions :size="13" :stroke-width="1.8" />
            大岛歌词
          </span>
          <AuraSwitch v-model="settings.hoverLyricsEnabled" label="大岛歌词" />
        </div>

        <div class="hairline" />

        <div class="style-row style-row--inline">
          <span class="style-label">主岛颜色</span>
          <div class="color-actions">
            <span class="color-swatches">
              <button
                v-for="preset in ISLAND_COLOR_PRESETS"
                :key="preset.value"
                type="button"
                class="color-swatch"
                :class="{ active: settings.islandColor === preset.value }"
                :style="{ background: preset.value }"
                :title="preset.name"
                :aria-label="preset.name"
                @click="settings.islandColor = preset.value"
              />
            </span>
            <el-color-picker
              v-model="settings.islandColor"
              :predefine="presetColors"
              :show-alpha="false"
              size="small"
              title="自定义任意颜色"
            />
            <span class="color-value font-tabular">{{ settings.islandColor }}</span>
          </div>
        </div>

        <div class="hairline" />

        <div class="style-row style-row--inline">
          <span class="style-label">窗口主题</span>
          <div class="theme-segment">
            <button
              v-for="theme in PANEL_THEMES"
              :key="theme.id"
              type="button"
              class="theme-option"
              :class="{ active: settings.panelTheme === theme.id }"
              @click="settings.panelTheme = theme.id"
            >
              <component :is="themeIcons[theme.id]" :size="13" :stroke-width="1.8" />
              {{ theme.name }}
            </button>
          </div>
        </div>

        <div class="hairline" />

        <div class="style-row">
          <div class="offset-head">
            <span class="style-label">
              <Captions :size="13" :stroke-width="1.8" />
              歌词时间校准
            </span>
            <span class="offset-value font-tabular">{{ lyricOffsetLabel }}</span>
          </div>
          <el-slider
            v-model="settings.lyricOffsetMs"
            class="offset-slider"
            :min="-1500"
            :max="1500"
            :step="20"
            :show-tooltip="false"
          />
          <p class="offset-hint">
            歌词以播放器时间轴为准，暂停与拖动进度会同步更新；只有个别曲目需要微调时再动这里。歌词慢一拍就向右（延后），抢拍就向左（提前）。
            <button type="button" class="offset-reset" @click="resetLyricOffset">恢复精确同步</button>
          </p>
        </div>
      </div>
    </section>

    <section class="experience-card">
      <div class="experience-row">
        <span class="experience-icon"><BellRing :size="15" :stroke-width="1.7" /></span>
        <div class="experience-copy">
          <span>通知提示音</span>
          <p>新消息抵达时播放一段轻柔的合成提示音。</p>
        </div>
        <AuraSwitch v-model="settings.soundEnabled" label="通知提示音" />
      </div>
      <div class="hairline" />
      <div class="experience-row">
        <span class="experience-icon"><Zap :size="15" :stroke-width="1.7" /></span>
        <div class="experience-copy">
          <span>减少动效</span>
          <p>降低岛的出现、光环与呼吸动画强度。</p>
        </div>
        <AuraSwitch v-model="settings.reduceMotion" label="减少动效" />
      </div>
    </section>
  </div>
</template>

<style scoped>
.control-panel {
  width: 100%;
  height: 100%;
  overflow-y: auto;
  padding: 15px 16px 24px;
}

.control-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.control-head h2 {
  margin-top: 5px;
  color: #f5f7fd;
  font-size: 18px;
  font-weight: 600;
  letter-spacing: -0.035em;
  line-height: 1.25;
}

.control-head p {
  margin-top: 5px;
  color: rgba(220, 225, 244, 0.38);
  font-size: 10.5px;
  line-height: 1.5;
}

.control-live {
  display: inline-flex;
  height: 22px;
  flex: none;
  align-items: center;
  gap: 5px;
  padding: 0 8px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 99px;
  color: rgba(219, 225, 244, 0.3);
  background: rgba(255, 255, 255, 0.025);
  font-size: 8px;
  letter-spacing: 0.02em;
}

.control-live__dot {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.24);
}

.control-live.ready {
  color: rgba(157, 238, 217, 0.58);
  border-color: rgba(116, 240, 210, 0.1);
  background: rgba(116, 240, 210, 0.035);
}

.control-live.ready .control-live__dot {
  background: #74f0d2;
  box-shadow: 0 0 7px rgba(116, 240, 210, 0.55);
}

.island-style-section {
  margin-top: 16px;
}

.style-badge {
  display: inline-flex;
  height: 21px;
  align-items: center;
  gap: 4px;
  padding: 0 7px;
  border: 1px solid rgba(138, 167, 255, 0.12);
  border-radius: 99px;
  color: rgba(185, 203, 255, 0.5);
  background: rgba(138, 167, 255, 0.04);
  font-size: 7px;
  letter-spacing: 0.08em;
}

.island-style-card {
  margin-top: 9px;
  padding: 12px;
  border: 1px solid rgba(255, 255, 255, 0.075);
  border-radius: 15px;
  background:
    radial-gradient(110% 140% at 92% -18%, rgba(116, 240, 210, 0.06), transparent 54%),
    linear-gradient(155deg, rgba(255, 255, 255, 0.04), rgba(255, 255, 255, 0.014));
  box-shadow: 0 2px 0 rgba(255, 255, 255, 0.035) inset;
}

.style-row {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.style-row--inline {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.style-label {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: rgba(236, 240, 251, 0.64);
  font-size: 9.5px;
  font-weight: 550;
  letter-spacing: 0.01em;
}

.hairline {
  height: 1px;
  margin: 11px 0;
  background: linear-gradient(
    90deg,
    transparent,
    rgba(255, 255, 255, 0.065) 18%,
    rgba(255, 255, 255, 0.065) 82%,
    transparent
  );
}

.effect-grid {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 6px;
}

.effect-card {
  display: flex;
  height: 48px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 2px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 9px;
  color: rgba(220, 228, 248, 0.42);
  background: rgba(255, 255, 255, 0.025);
  transition: all 0.16s ease;
}

.effect-card:hover {
  color: rgba(247, 250, 255, 0.82);
  border-color: rgba(255, 255, 255, 0.12);
  background: rgba(255, 255, 255, 0.05);
}

.effect-card.active {
  color: rgba(214, 231, 255, 0.95);
  border-color: rgba(138, 167, 255, 0.28);
  background:
    radial-gradient(110% 120% at 50% -20%, rgba(138, 167, 255, 0.16), transparent 62%),
    rgba(138, 167, 255, 0.055);
  box-shadow: 0 0 0 1px rgba(138, 167, 255, 0.06) inset;
}

.effect-preview {
  display: flex;
  width: 100%;
  height: 20px;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  opacity: 0.72;
}

.effect-card.active .effect-preview {
  opacity: 1;
}

.effect-preview :deep(.wave-visual) {
  width: 42px;
  height: 18px;
}

.effect-name {
  font-size: 7.5px;
  letter-spacing: 0.02em;
}

.effect-grid--single {
  grid-template-columns: minmax(0, 1fr);
}

.effect-grid--single .effect-card {
  height: 50px;
  flex-direction: row;
  justify-content: flex-start;
  gap: 9px;
  padding: 0 11px;
  cursor: pointer;
}

.effect-grid--single .effect-preview {
  width: 46px;
  height: 20px;
  flex: none;
}

.effect-grid--single .effect-name {
  font-size: 9.5px;
  font-weight: 600;
}

.effect-desc {
  margin-left: auto;
  color: rgba(220, 228, 248, 0.28);
  font-size: 7.5px;
  letter-spacing: 0.02em;
}

.effect-grid.is-off .effect-preview,
.effect-grid.is-off .effect-name,
.effect-grid.is-off .effect-desc {
  opacity: 0.34;
}

.color-actions {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 7px;
}

.color-swatches {
  display: flex;
  align-items: center;
  gap: 4px;
}

.color-swatch {
  width: 15px;
  height: 15px;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: 50%;
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.4);
  transition: transform 0.15s ease, box-shadow 0.15s ease;
}

.color-swatch:hover {
  transform: scale(1.16);
}

.color-swatch.active {
  box-shadow:
    0 0 0 1.5px rgba(255, 255, 255, 0.78),
    0 0 8px rgba(138, 167, 255, 0.5);
}

.color-actions :deep(.el-color-picker__trigger) {
  width: 22px;
  height: 22px;
  padding: 2px;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 7px;
  background: rgba(255, 255, 255, 0.04);
}

.color-value {
  color: rgba(220, 227, 246, 0.3);
  font-size: 7.5px;
  letter-spacing: 0.04em;
}

.theme-segment {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 8px;
  background: rgba(255, 255, 255, 0.025);
}

.theme-option {
  display: inline-flex;
  height: 22px;
  align-items: center;
  gap: 3px;
  padding: 0 6px;
  border-radius: 6px;
  color: rgba(220, 227, 246, 0.36);
  font-size: 7.5px;
  transition: all 0.16s ease;
}

.theme-option:hover {
  color: rgba(244, 247, 255, 0.72);
}

.theme-option.active {
  color: rgba(247, 249, 255, 0.94);
  background: rgba(255, 255, 255, 0.085);
  box-shadow: 0 1px 0 rgba(255, 255, 255, 0.05) inset;
}

.offset-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.offset-value {
  color: rgba(190, 207, 255, 0.6);
  font-size: 8px;
}

.offset-slider {
  margin: -2px 2px 0;
}

.offset-slider :deep(.el-slider__runway) {
  height: 3px;
  margin: 10px 0 2px;
  border-radius: 99px;
  background: rgba(255, 255, 255, 0.075);
}

.offset-slider :deep(.el-slider__bar) {
  height: 3px;
  border-radius: 99px;
  background: linear-gradient(90deg, rgba(138, 167, 255, 0.8), rgba(116, 240, 210, 0.9));
}

.offset-slider :deep(.el-slider__button-wrapper) {
  top: -16.5px;
}

.offset-slider :deep(.el-slider__button) {
  width: 11px;
  height: 11px;
  border: 2px solid #e5ebff;
  background: #0c0c13;
  box-shadow: 0 0 8px rgba(138, 167, 255, 0.35);
}

.offset-hint {
  color: rgba(219, 225, 244, 0.27);
  font-size: 8px;
  line-height: 1.55;
}

.offset-reset {
  margin-left: 4px;
  color: rgba(159, 213, 255, 0.5);
  font-size: 8px;
  text-decoration: underline;
  text-underline-offset: 2px;
}

.offset-reset:hover {
  color: rgba(190, 229, 255, 0.82);
}

.volume-card {
  margin-top: 15px;
  padding: 14px 15px 12px;
  border: 1px solid rgba(255, 255, 255, 0.075);
  border-radius: 15px;
  background:
    radial-gradient(120% 150% at 8% -20%, rgba(138, 167, 255, 0.1), transparent 54%),
    linear-gradient(155deg, rgba(255, 255, 255, 0.045), rgba(255, 255, 255, 0.017));
  box-shadow: 0 2px 0 rgba(255, 255, 255, 0.035) inset;
}

.volume-card__top {
  display: flex;
  align-items: center;
  gap: 10px;
}

.volume-glyph {
  display: inline-flex;
  width: 38px;
  height: 38px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(138, 167, 255, 0.14);
  border-radius: 11px;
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
  font-size: 12.5px;
  font-weight: 550;
  letter-spacing: -0.01em;
}

.volume-card__sub {
  overflow: hidden;
  color: rgba(219, 225, 244, 0.32);
  font-size: 9px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.volume-value {
  flex: none;
  color: #f7f9ff;
  font-size: 28px;
  font-weight: 520;
  letter-spacing: -0.06em;
  line-height: 1;
}

.volume-value small {
  margin-left: 2px;
  color: rgba(244, 246, 254, 0.38);
  font-size: 11px;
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
  font-size: 7.5px;
  font-variant-numeric: tabular-nums;
}

.control-error {
  margin-top: 9px;
  padding: 7px 9px;
  border: 1px solid rgba(255, 120, 147, 0.12);
  border-radius: 7px;
  color: rgba(255, 165, 185, 0.8);
  background: rgba(255, 95, 125, 0.045);
  font-size: 9px;
  line-height: 1.5;
}

.control-note {
  margin-top: 8px;
  color: rgba(159, 237, 218, 0.45);
  font-size: 8.5px;
}

.shortcut-section {
  margin-top: 18px;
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
  font-size: 11px;
  font-weight: 550;
  letter-spacing: 0.02em;
}

.section-sub {
  color: rgba(219, 224, 242, 0.26);
  font-size: 8.5px;
}

.text-button {
  display: inline-flex;
  height: 24px;
  flex: none;
  align-items: center;
  gap: 4px;
  padding: 0 7px;
  border: 1px solid transparent;
  border-radius: 6px;
  color: rgba(209, 219, 246, 0.35);
  background: transparent;
  font-size: 8.5px;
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
  gap: 10px;
  margin-top: 8px;
  padding: 10px 11px;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 11px;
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
  width: 30px;
  height: 30px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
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
  font-size: 11px;
  font-weight: 500;
}

.shortcut-desc {
  color: rgba(218, 224, 242, 0.27);
  font-size: 8px;
}

.shortcut-actions {
  display: flex;
  flex: none;
  align-items: center;
  gap: 4px;
}

.shortcut-chip {
  display: inline-flex;
  min-height: 28px;
  align-items: center;
  gap: 3px;
  padding: 0 7px;
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 7px;
  color: rgba(235, 240, 254, 0.66);
  background: rgba(255, 255, 255, 0.035);
  font-family: inherit;
  font-size: 8.5px;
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
  min-width: 18px;
  height: 18px;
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
  font-size: 8px;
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
  width: 22px;
  height: 22px;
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
  font-size: 8.5px;
  line-height: 1.5;
}

.control-tip {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin-top: 16px;
  padding: 10px 11px;
  border: 1px solid rgba(116, 240, 210, 0.07);
  border-radius: 10px;
  color: rgba(174, 224, 216, 0.34);
  background: rgba(116, 240, 210, 0.025);
}

.control-tip svg {
  flex: none;
  margin-top: 1px;
  color: rgba(116, 240, 210, 0.42);
}

.control-tip p {
  font-size: 8.5px;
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

.experience-card {
  margin-top: 15px;
  padding: 7px 16px;
  border: 1px solid rgba(255, 255, 255, 0.075);
  border-radius: 15px;
  background:
    radial-gradient(120% 150% at 90% -20%, rgba(187, 162, 255, 0.07), transparent 54%),
    linear-gradient(155deg, rgba(255, 255, 255, 0.04), rgba(255, 255, 255, 0.014));
}

.experience-row {
  display: flex;
  min-height: 62px;
  align-items: center;
  gap: 11px;
}

.experience-icon {
  display: inline-flex;
  width: 32px;
  height: 32px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  color: rgba(206, 218, 255, 0.5);
  background: rgba(255, 255, 255, 0.04);
}

.experience-copy {
  min-width: 0;
  flex: 1;
}

.experience-copy > span {
  color: rgba(238, 242, 251, 0.74);
  font-size: 11.5px;
}

.experience-copy p {
  margin-top: 2px;
  color: rgba(218, 224, 243, 0.32);
  font-size: 9.5px;
  line-height: 1.45;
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

/* Readability on the standalone desktop window. */
.control-panel {
  padding: 24px 30px 34px;
}

.control-panel .eyebrow {
  font-size: 10.5px;
}

.control-head h2 {
  font-size: 24px;
}

.control-head p {
  font-size: 13px;
}

.control-live {
  height: 26px;
  gap: 6px;
  padding: 0 10px;
  font-size: 10.5px;
}

.control-live__dot {
  width: 5px;
  height: 5px;
}

.island-style-section {
  margin-top: 20px;
}

.style-badge {
  height: 25px;
  padding: 0 9px;
  font-size: 10px;
}

.island-style-card {
  margin-top: 12px;
  padding: 17px;
  border-radius: 16px;
}

.style-row {
  gap: 10px;
}

.style-label {
  gap: 5px;
  font-size: 12.5px;
}

.hairline {
  margin: 14px 0;
}

.effect-grid {
  gap: 9px;
}

.effect-card {
  height: 64px;
  gap: 4px;
  border-radius: 11px;
}

.effect-preview {
  height: 26px;
}

.effect-preview :deep(.wave-visual) {
  width: 58px;
  height: 24px;
}

.effect-name {
  font-size: 10.5px;
}

.color-actions {
  gap: 9px;
}

.color-swatches {
  gap: 5px;
}

.color-swatch {
  width: 17px;
  height: 17px;
}

.color-actions :deep(.el-color-picker__trigger) {
  width: 26px;
  height: 26px;
}

.color-value {
  font-size: 10px;
}

.theme-segment {
  gap: 3px;
  padding: 3px;
  border-radius: 10px;
}

.theme-option {
  height: 27px;
  gap: 4px;
  padding: 0 9px;
  font-size: 10.5px;
}

.offset-head {
  gap: 8px;
}

.offset-value {
  font-size: 11px;
}

.offset-slider {
  margin: 2px 2px 0;
}

.offset-hint {
  font-size: 11px;
  line-height: 1.6;
}

.offset-reset {
  font-size: 11px;
}

.volume-card {
  margin-top: 18px;
  padding: 18px 18px 15px;
  border-radius: 16px;
}

.volume-card__top {
  gap: 13px;
}

.volume-glyph {
  width: 46px;
  height: 46px;
  border-radius: 13px;
}

.volume-card__label {
  font-size: 15px;
}

.volume-card__sub {
  font-size: 11.5px;
}

.volume-value {
  font-size: 34px;
}

.volume-value small {
  font-size: 13px;
}

.volume-scale {
  font-size: 10px;
}

.control-error {
  font-size: 11px;
}

.control-note {
  font-size: 11px;
}

.shortcut-section {
  margin-top: 22px;
}

.section-title {
  font-size: 14px;
}

.section-sub {
  font-size: 11px;
}

.text-button {
  height: 28px;
  padding: 0 9px;
  font-size: 11px;
}

.shortcut-row {
  gap: 12px;
  margin-top: 10px;
  padding: 12px 13px;
  border-radius: 12px;
}

.shortcut-icon {
  width: 36px;
  height: 36px;
  border-radius: 9px;
}

.shortcut-title {
  font-size: 13.5px;
}

.shortcut-desc {
  font-size: 11px;
}

.shortcut-chip {
  min-height: 32px;
  gap: 4px;
  padding: 0 9px;
  font-size: 11.5px;
}

.shortcut-chip kbd {
  min-width: 22px;
  height: 22px;
  font-size: 10.5px;
}

.shortcut-clear {
  width: 26px;
  height: 26px;
}

.record-hint {
  font-size: 11px;
}

.control-tip {
  gap: 10px;
  margin-top: 20px;
  padding: 13px 14px;
  border-radius: 12px;
}

.control-tip p {
  font-size: 11px;
}

.experience-card {
  margin-top: 18px;
  padding: 8px 19px;
  border-radius: 16px;
}

.experience-row {
  min-height: 72px;
  gap: 13px;
}

.experience-icon {
  width: 38px;
  height: 38px;
  border-radius: 10px;
}

.experience-copy > span {
  font-size: 13px;
}

.experience-copy p {
  font-size: 11.5px;
}

/* The same controls now live inside the Settings page instead of a separate
   "控制" tab; the embedded instance must not create a nested scroll area. */
.control-panel.is-embedded {
  height: auto;
  overflow: visible;
  padding: 0;
}

.control-panel.is-embedded .island-style-section {
  margin-top: 0;
}
</style>
