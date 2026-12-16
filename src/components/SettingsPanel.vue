<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ElMessageBox } from "element-plus";
import {
  AlertCircle,
  BellRing,
  BatteryCharging,
  CheckCircle2,
  ExternalLink,
  FilePlus2,
  HardDrive,
  Info,
  Loader2,
  NotebookPen,
  Palette,
  Power,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  SlidersHorizontal,
  UploadCloud,
  Volume2,
} from "lucide-vue-next";
import AuraMark from "./AuraMark.vue";
import AuraSwitch from "./AuraSwitch.vue";
import ControlPanel from "./ControlPanel.vue";
import DeviceBatteryPill from "./DeviceBatteryPill.vue";
import FeaturePanel from "./FeaturePanel.vue";
import { resetSettings, settings } from "../composables/useSettings";
import {
  disposeReminders,
  initReminders,
  reminderState,
  todayPendingCount,
} from "../composables/useReminders";
import { useClock } from "../composables/useClock";
import {
  displayDevices,
  refreshBatteries,
  useBattery,
} from "../composables/useBattery";
import {
  getRuntimeInfo,
  hideIsland,
  isAutoStartEnabled,
  isTauri,
  openMessagesWindow,
  openNotesWindow,
  quitApp,
  setAutoStart,
} from "../lib/tauri";
import { timeAgo } from "../lib/utils";
// Resolved to a null stub in normal builds; see vite.config.js.
import { DevDeepseekBalanceSettings } from "@dev-ai-balance";

const { state: battery } = useBattery();
const clock = useClock();

const sections = [
  { id: "appearance", label: "主岛与控制", icon: Palette },
  { id: "features", label: "功能", icon: Volume2 },
  { id: "reminders", label: "提醒与数据", icon: BellRing },
  { id: "devices", label: "外设电量", icon: BatteryCharging },
  { id: "system", label: "系统", icon: SlidersHorizontal },
];

const activeSection = ref("appearance");
const contentRef = ref(null);
const action = ref(null);
const runtime = ref({ version: "0.3.2", os: "windows", arch: "" });
const tauriEnv = isTauri();
const autoStartBusy = ref(false);
const autoStartError = ref("");
let actionTimer = null;

const activeMeta = computed(
  () => sections.find((section) => section.id === activeSection.value) || sections[0],
);

const sectionCopy = computed(() => {
  const copy = {
    appearance: {
      eyebrow: "ISLAND & CONTROL",
      title: "岛屿的外观与控制",
      description:
        "调节律动动效、主岛歌词、大岛歌词、歌词时间校准、主岛颜色与窗口主题。",
    },
    features: {
      eyebrow: "SYSTEM FEATURES",
      title: "音量与全局快捷键",
      description:
        "调节 Windows 系统主音量，并把音量增减绑定到关闭面板后仍然生效的全局快捷键。",
    },
    reminders: {
      eyebrow: "REMINDERS",
      title: "把时间交给岛",
      description:
        "倒计时、每日、每周、每月与一次性提醒都在提醒中心创建；到点后副岛会持续显示，直到延时或完成。记事本提供独立的本地加密速记窗口。",
    },
    devices: {
      eyebrow: "DEVICE TELEMETRY",
      title: "外设能量读数",
      description:
        "读取 Windows 暴露的蓝牙 / BLE、HID 与 2.4G / USB 设备真实电量，并对网页驱动类外设发送同样的只读 HID 查询；主岛每 5 秒轮换显示一台设备。",
    },
    system: {
      eyebrow: "SYSTEM",
      title: "常驻与系统行为",
      description: "开机自动启动、系统托盘、版本与退出。",
    },
  };
  return copy[activeSection.value];
});

function switchSection(id) {
  activeSection.value = id;
  if (contentRef.value) contentRef.value.scrollTop = 0;
}

function flash(text, type = "success") {
  action.value = { text, type };
  if (actionTimer) clearTimeout(actionTimer);
  actionTimer = setTimeout(() => {
    action.value = null;
  }, 2600);
}

async function handleBatteryRefresh() {
  await refreshBatteries({ force: true });
  if (battery.error) flash(battery.error, "error");
  else flash("设备电量已刷新");
}

async function handleHideToTray() {
  if (!tauriEnv) {
    flash("浏览器预览不支持托盘", "error");
    return;
  }
  await hideIsland();
}

async function handleAutoStart(value) {
  if (!tauriEnv) return;
  autoStartError.value = "";
  autoStartBusy.value = true;
  try {
    await setAutoStart(value);
    settings.autoStart = value;
  } catch (error) {
    autoStartError.value = error?.message || "无法修改开机启动设置";
  } finally {
    autoStartBusy.value = false;
  }
}

async function handleQuit() {
  if (!tauriEnv) {
    flash("仅桌面应用可退出常驻进程", "error");
    return;
  }
  try {
    await ElMessageBox.confirm(
      "退出后消息轮询与音乐播放都会停止，你可以从开始菜单重新启动。",
      "退出 灵屿Aura Isle",
      {
        confirmButtonText: "退出应用",
        cancelButtonText: "继续留在岛上",
        type: "warning",
      },
    );
    await quitApp();
  } catch {
    /* cancelled */
  }
}

async function handleResetSettings() {
  try {
    await ElMessageBox.confirm(
      "将恢复音波样式、轮询频率、声音与外观等偏好设置。消息记录不会清除。",
      "恢复默认设置",
      {
        confirmButtonText: "恢复",
        cancelButtonText: "取消",
        type: "warning",
      },
    );
    resetSettings();
    // Defaults now include login startup, so apply the restored value to the
    // OS instead of assuming the previous choice still holds.
    if (tauriEnv) {
      await setAutoStart(settings.autoStart).catch(() => {});
    }
    flash("已恢复默认设置");
  } catch {
    /* cancelled */
  }
}

watch(activeSection, () => {
  if (contentRef.value) contentRef.value.scrollTop = 0;
});

onMounted(async () => {
  runtime.value = await getRuntimeInfo();
  if (tauriEnv) {
    const enabled = await isAutoStartEnabled();
    settings.autoStart = enabled;
    initReminders();
  }
});

onBeforeUnmount(() => {
  disposeReminders();
});
</script>

<template>
  <div class="settings-panel">
    <aside class="settings-nav">
      <span class="eyebrow nav-eyebrow">PREFERENCES</span>
      <button
        v-for="section in sections"
        :key="section.id"
        type="button"
        class="settings-nav__item"
        :class="{ active: activeSection === section.id }"
        @click="switchSection(section.id)"
      >
        <component :is="section.icon" :size="16" :stroke-width="1.7" />
        <span>{{ section.label }}</span>
        <i v-if="section.id === 'reminders' && todayPendingCount" class="nav-unread" />
      </button>
      <div class="nav-footer">
        <AuraMark :size="16" :active="false" />
        <div>
          <div class="nav-version">灵屿Aura Isle v{{ runtime.version }}</div>
          <div class="nav-runtime">{{ runtime.os }} {{ runtime.arch }}</div>
        </div>
      </div>
    </aside>

    <section ref="contentRef" class="settings-content aura-scroll">
      <header class="settings-head">
        <div>
          <span class="eyebrow">{{ sectionCopy.eyebrow }}</span>
          <h2>{{ sectionCopy.title }}</h2>
          <p>{{ sectionCopy.description }}</p>
        </div>
        <span class="settings-head__mark">
          <component :is="activeMeta.icon" :size="19" :stroke-width="1.5" />
        </span>
      </header>

      <template v-if="activeSection === 'appearance'">
        <ControlPanel embedded />
      </template>

      <template v-else-if="activeSection === 'features'">
        <FeaturePanel />
      </template>

      <template v-else-if="activeSection === 'reminders'">
        <div class="setting-card reminder-setting-card">
          <div class="card-title-row">
            <div>
              <h3>提醒中心</h3>
              <p>在主岛铃铛、副岛提示或托盘菜单里都能进入提醒中心。</p>
            </div>
            <span class="source-state">
              <i :class="{ active: Boolean(todayPendingCount) }" />
              今日 {{ todayPendingCount }} 个
            </span>
          </div>

          <div class="reminder-feature-row">
            <span class="reminder-feature">
              <span class="reminder-feature__icon"><BellRing :size="15" /></span>
              <span>
                <strong>到点副岛常驻</strong>
                <small>不点延时或完成，提醒不会消失</small>
              </span>
            </span>
            <span class="reminder-feature">
              <span class="reminder-feature__icon"><RefreshCw :size="15" /></span>
              <span>
                <strong>一键延时</strong>
                <small>每种提醒都可设置 1 分钟到 12 小时</small>
              </span>
            </span>
            <span class="reminder-feature">
              <span class="reminder-feature__icon"><ShieldCheck :size="15" /></span>
              <span>
                <strong>本地加密</strong>
                <small>使用 Windows DPAPI 按当前用户加密</small>
              </span>
            </span>
          </div>

          <div class="button-row">
            <button
              type="button"
              class="aura-button"
              :disabled="!tauriEnv"
              @click="openMessagesWindow()"
            >
              <BellRing :size="12" />
              打开提醒中心
            </button>
            <button
              type="button"
              class="aura-button subtle"
              @click="activeSection = 'appearance'"
            >
              调整提示音与主岛
            </button>
          </div>
        </div>

        <div class="setting-card">
          <div class="card-title-row">
            <div>
              <h3>记事本</h3>
              <p>独立窗口，随手记录想法。支持新建、编辑、删除与本地搜索，内容只留在这台电脑。</p>
            </div>
            <span class="mini-note">ENCRYPTED</span>
          </div>

          <div class="reminder-feature-row">
            <span class="reminder-feature">
              <span class="reminder-feature__icon"><NotebookPen :size="15" /></span>
              <span>
                <strong>独立窗口</strong>
                <small>不占用主岛，也不打断媒体</small>
              </span>
            </span>
            <span class="reminder-feature">
              <span class="reminder-feature__icon"><FilePlus2 :size="15" /></span>
              <span>
                <strong>增删改查</strong>
                <small>支持编辑、删除、搜索与未保存保护</small>
              </span>
            </span>
            <span class="reminder-feature">
              <span class="reminder-feature__icon"><ShieldCheck :size="15" /></span>
              <span>
                <strong>本地加密</strong>
                <small>Windows DPAPI 按当前用户加密</small>
              </span>
            </span>
          </div>

          <div class="button-row">
            <button
              type="button"
              class="aura-button"
              :disabled="!tauriEnv"
              @click="openNotesWindow()"
            >
              <NotebookPen :size="12" />
              打开记事本
            </button>
          </div>
        </div>

        <div class="setting-card">
          <div class="card-title-row">
            <div>
              <h3>提醒数据</h3>
              <p>提醒记录不会上传到网络，只保存在当前 Windows 用户目录。</p>
            </div>
            <span class="mini-note">DPAPI</span>
          </div>
          <div class="reminder-storage-row">
            <span class="reminder-storage-row__icon"><HardDrive :size="16" /></span>
            <div>
              <span class="reminder-storage-row__path selectable">
                {{ reminderState.storagePath || "正在读取存储位置…" }}
              </span>
              <p>
                {{ reminderState.encrypted ? "当前文件由 Windows DPAPI 加密" : "当前环境无 DPAPI，仅为本地文件" }}
                · {{ reminderState.items.length }} 条提醒
              </p>
            </div>
          </div>
          <p v-if="reminderState.storageError" class="sync-error">
            <AlertCircle :size="11" /> {{ reminderState.storageError }}
          </p>
        </div>
      </template>

      <template v-else-if="activeSection === 'devices'">
        <div class="setting-card">
          <div class="card-title-row">
            <div>
              <h3>设备能量</h3>
              <p>每 60 秒刷新一次。合并 Windows 设备属性与内置网页驱动只读协议；主岛会自动轮换显示。</p>
            </div>
            <button
              type="button"
              class="aura-icon-btn"
              title="刷新设备电量"
              :disabled="battery.loading"
              @click="handleBatteryRefresh"
            >
              <Loader2 v-if="battery.loading" :size="13" class="animate-spin-slow" />
              <RefreshCw v-else :size="13" />
            </button>
          </div>

          <div v-if="battery.systemBattery !== null" class="system-battery">
            <span class="system-battery__icon"><BatteryCharging :size="15" /></span>
            <div class="flex-1">
              <span>系统电池</span>
              <p>{{ battery.charging ? "正在充电" : "电池供电" }}</p>
            </div>
            <span class="system-battery__value font-tabular">{{ battery.systemBattery }}%</span>
          </div>

          <div class="device-list">
            <DeviceBatteryPill
              v-for="device in displayDevices"
              :key="device.id"
              :device="device"
              :compact="false"
            />
            <div v-if="!displayDevices.length" class="device-empty">
              暂未检测到带电量上报的外设
            </div>
          </div>

          <div class="tip-card">
            <CheckCircle2 :size="13" />
            <p>
              {{ battery.lastUpdated ? `上次读取 ${timeAgo(battery.lastUpdated, clock)}` : "等待首次读取" }}。
              这里只显示实际读取到的设备，不会用虚构数据填充。蓝牙耳机、BLE 鼠标与键盘通常由 Windows 直接读取；
              网页驱动类 2.4G 外设会使用同样的只读 HID 查询，主岛每 5 秒轮换显示一台。
            </p>
          </div>
          <p v-if="battery.error" class="sync-error mt-2">
            <AlertCircle :size="11" /> {{ battery.error }}
          </p>
        </div>

        <div class="setting-card compact-card">
          <div class="flex items-start gap-2.5">
            <span class="row-icon"><HardDrive :size="14" /></span>
            <div class="row-copy">
              <span>为什么某些设备看不到？</span>
              <p>
                蓝牙 / BLE 设备通常可由 Windows 直接读取，蓝牙耳机的电量来自系统的免提节点。部分 2.4G 接收器（如罗技 Unifying / Bolt、部分雷蛇接收器）使用厂商私有协议，Windows 不会公开电量。对网页驱动类外设，应用会像浏览器驱动一样发送只读 HID 查询：已内置 MCHOSE G3 V2（本机实测）以及 MCHOSE K7 / L7 / M7 / A7、ATK / VXE / VGN、Pulsar、LAMZU、Scyrox、Zaopin、WLmouse、Ninjutso、Endgame Gear 等常见型号的协议；未接入或未适配的设备不会显示，也不会伪造读数。
              </p>
            </div>
          </div>
        </div>
      </template>

      <template v-else>
        <div class="setting-card auto-start-card">
          <div class="card-title-row">
            <div>
              <h3>开机自动启动</h3>
              <p>登录 Windows 后自动在托盘启动 灵屿Aura Isle。默认开启，也可以从开始菜单手动启动。</p>
            </div>
            <span class="mini-note">STARTUP</span>
          </div>
          <div class="setting-row auto-start-row">
            <span class="row-icon"><Power :size="14" /></span>
            <div class="row-copy">
              <span>随 Windows 登录启动</span>
              <p>{{ settings.autoStart ? "当前已开启" : "当前已关闭" }}</p>
            </div>
            <AuraSwitch
              :model-value="settings.autoStart"
              :loading="autoStartBusy"
              :disabled="!tauriEnv"
              label="开机自动启动"
              @change="handleAutoStart"
            />
          </div>
          <p v-if="autoStartError" class="sync-error">
            <AlertCircle :size="11" /> {{ autoStartError }}
          </p>
        </div>

        <component
          :is="DevDeepseekBalanceSettings"
          v-if="DevDeepseekBalanceSettings"
        />

        <div class="setting-card setting-rows">
          <div class="setting-row">
            <span class="row-icon"><UploadCloud :size="14" /></span>
            <div class="row-copy">
              <span>常驻系统托盘</span>
              <p>关闭岛或 Alt+F4 都不会退出应用，可从托盘恢复。</p>
            </div>
            <button type="button" class="aura-button small-button" @click="handleHideToTray">
              隐藏到托盘
            </button>
          </div>
        </div>

        <div class="setting-card about-card">
          <div class="about-logo"><AuraMark :size="26" :active="false" /></div>
          <div class="flex-1">
            <div class="flex items-center gap-2">
              <span class="about-name">灵屿Aura Isle</span>
              <span class="about-version">v{{ runtime.version }}</span>
            </div>
            <p class="about-copy">
              一颗常驻桌面顶部的超级岛。时间、音乐、消息与设备电量，在不打扰你的前提下抵达。
            </p>
            <div class="about-meta">
              <span>{{ runtime.os }} / {{ runtime.arch }}</span>
              <span>·</span>
              <span>Tauri 2 · Vue 3</span>
            </div>
          </div>
        </div>

        <div class="setting-card">
          <div class="card-title-row">
            <div>
              <h3>应用操作</h3>
              <p>偏好设置与账号信息保存在本机。</p>
            </div>
          </div>
          <div class="button-row">
            <button type="button" class="aura-button" @click="handleResetSettings">
              <RotateCcw :size="12" /> 恢复默认设置
            </button>
            <button type="button" class="aura-button danger" :disabled="!tauriEnv" @click="handleQuit">
              <Power :size="12" /> 退出 灵屿Aura Isle
            </button>
          </div>
        </div>

        <div class="tip-card">
          <Info :size="13" />
          <p>
            主岛始终置顶并隐藏任务栏图标；设置、提醒与记事本是普通窗口，会显示在任务栏，可随时切回。左键点击托盘图标可显示 / 隐藏岛；托盘菜单还提供提醒、记事本与设置入口。
          </p>
        </div>
      </template>
    </section>

    <Transition name="settings-toast">
      <div v-if="action" class="settings-toast" :class="action.type">
        <CheckCircle2 v-if="action.type !== 'error'" :size="12" />
        <AlertCircle v-else :size="12" />
        <span>{{ action.text }}</span>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.settings-panel {
  position: relative;
  display: flex;
  width: 100%;
  height: 100%;
  overflow: hidden;
}

.settings-nav {
  display: flex;
  width: 162px;
  flex: none;
  flex-direction: column;
  gap: 3px;
  padding: 18px 13px 15px;
  border-right: 1px solid rgba(255, 255, 255, 0.06);
}

.nav-eyebrow {
  margin: 0 8px 9px;
}

.settings-nav__item {
  position: relative;
  display: flex;
  height: 34px;
  align-items: center;
  gap: 9px;
  padding: 0 9px;
  border-radius: 9px;
  color: rgba(222, 227, 244, 0.4);
  font-size: 10.5px;
  text-align: left;
  transition: all 0.16s ease;
}

.settings-nav__item:hover {
  color: rgba(244, 246, 252, 0.72);
  background: rgba(255, 255, 255, 0.035);
}

.settings-nav__item.active {
  color: rgba(247, 248, 253, 0.9);
  background: rgba(255, 255, 255, 0.06);
}

.settings-nav__item.active::before {
  content: "";
  position: absolute;
  left: -1px;
  top: 10px;
  bottom: 10px;
  width: 2px;
  border-radius: 99px;
  background: linear-gradient(180deg, #a6bdff, #74f0d2);
}

.nav-unread {
  width: 4px;
  height: 4px;
  margin-left: auto;
  border-radius: 50%;
  background: #ff91ad;
}

.nav-footer {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: auto;
  padding: 11px 6px 0;
  border-top: 1px solid rgba(255, 255, 255, 0.05);
}

.nav-version {
  color: rgba(221, 226, 244, 0.34);
  font-size: 7.5px;
  letter-spacing: 0.05em;
}

.nav-runtime {
  margin-top: 2px;
  color: rgba(221, 226, 244, 0.2);
  font-size: 6.8px;
  text-transform: uppercase;
}

.settings-content {
  min-width: 0;
  flex: 1;
  overflow-y: auto;
  padding: 20px 22px 28px;
}

.settings-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 17px;
}

.settings-head h2 {
  margin-top: 6px;
  color: #f6f7fc;
  font-size: 21px;
  font-weight: 580;
  letter-spacing: -0.035em;
}

.settings-head p {
  margin-top: 4px;
  color: rgba(219, 224, 243, 0.38);
  font-size: 10px;
  line-height: 1.5;
}

.settings-head__mark {
  display: flex;
  width: 34px;
  height: 34px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(255, 255, 255, 0.07);
  border-radius: 9px;
  color: rgba(207, 220, 255, 0.35);
  background: rgba(255, 255, 255, 0.028);
}

.setting-card {
  margin-bottom: 11px;
  padding: 15px;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 14px;
  background: linear-gradient(150deg, rgba(255, 255, 255, 0.035), rgba(255, 255, 255, 0.012));
}

.card-title-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}

.card-title-row h3 {
  color: rgba(240, 242, 250, 0.82);
  font-size: 12px;
  font-weight: 500;
}

.card-title-row p {
  max-width: 430px;
  margin-top: 4px;
  color: rgba(219, 224, 243, 0.34);
  font-size: 9.5px;
  line-height: 1.5;
}

.mini-note {
  flex: none;
  color: rgba(219, 225, 246, 0.24);
  font-size: 7px;
  letter-spacing: 0.12em;
}

.wave-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  margin-top: 12px;
}

.wave-card {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 10px;
  background: rgba(255, 255, 255, 0.022);
  text-align: left;
  transition: all 0.18s ease;
}

.wave-card:hover {
  border-color: rgba(255, 255, 255, 0.11);
  background: rgba(255, 255, 255, 0.04);
}

.wave-card.active {
  border-color: rgba(138, 167, 255, 0.26);
  background: linear-gradient(135deg, rgba(138, 167, 255, 0.075), rgba(116, 240, 210, 0.025));
}

.wave-card__preview {
  position: relative;
  width: 78px;
  height: 46px;
  flex: none;
  overflow: hidden;
  border: 1px solid rgba(255, 255, 255, 0.05);
  border-radius: 7px;
  background: rgba(6, 7, 11, 0.35);
}

.wave-check {
  position: absolute;
  right: 3px;
  top: 3px;
  display: flex;
  width: 13px;
  height: 13px;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  color: #0a1512;
  background: #98eeda;
}

.wave-card__meta {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 2px;
}

.wave-card__meta span:first-child {
  color: rgba(238, 241, 250, 0.72);
  font-size: 10.5px;
  font-weight: 500;
}

.wave-card__meta span:last-child {
  display: -webkit-box;
  overflow: hidden;
  color: rgba(218, 223, 241, 0.29);
  font-size: 8.5px;
  line-height: 1.4;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.setting-rows {
  padding: 6px 15px;
}

.setting-row {
  display: flex;
  min-height: 60px;
  align-items: center;
  gap: 11px;
}

.auto-start-row {
  margin-top: 4px;
}

.row-icon {
  display: flex;
  width: 30px;
  height: 30px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 7px;
  color: rgba(206, 218, 255, 0.4);
  background: rgba(255, 255, 255, 0.035);
}

.row-copy {
  min-width: 0;
  flex: 1;
}

.row-copy > span {
  color: rgba(237, 240, 250, 0.72);
  font-size: 10.5px;
}

.row-copy p {
  margin-top: 2px;
  color: rgba(218, 223, 242, 0.3);
  font-size: 9px;
  line-height: 1.45;
}

.tip-card {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin-top: 2px;
  padding: 10px 11px;
  border: 1px solid rgba(138, 167, 255, 0.08);
  border-radius: 10px;
  color: rgba(190, 208, 255, 0.42);
  background: rgba(138, 167, 255, 0.035);
}

.tip-card p {
  color: rgba(216, 224, 246, 0.35);
  font-size: 9px;
  line-height: 1.55;
}

.tip-card.warning {
  border-color: rgba(255, 197, 109, 0.1);
  color: rgba(255, 208, 137, 0.5);
  background: rgba(255, 183, 80, 0.035);
}

.source-state {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 4px;
  color: rgba(218, 224, 244, 0.26);
  font-size: 7.5px;
  letter-spacing: 0.08em;
}

.source-state i {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: rgba(116, 240, 210, 0.5);
}

.source-state i.active {
  background: #74f0d2;
  box-shadow: 0 0 6px rgba(116, 240, 210, 0.8);
}

.source-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 6px;
  margin-top: 11px;
}

.source-card {
  position: relative;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 10px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 9px;
  background: rgba(255, 255, 255, 0.02);
  text-align: left;
  transition: all 0.16s ease;
}

.source-card:hover {
  border-color: rgba(255, 255, 255, 0.1);
}

.source-card.active {
  border-color: rgba(138, 167, 255, 0.24);
  background: rgba(138, 167, 255, 0.055);
}

.source-icon {
  display: flex;
  width: 30px;
  height: 30px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 7px;
  color: rgba(205, 219, 255, 0.45);
  background: rgba(255, 255, 255, 0.04);
}

.source-copy {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 2px;
}

.source-copy > span {
  color: rgba(239, 242, 250, 0.7);
  font-size: 10px;
}

.source-copy p {
  color: rgba(219, 224, 243, 0.27);
  font-size: 8px;
}

.source-check {
  position: absolute;
  right: 7px;
  top: 7px;
  color: rgba(173, 195, 255, 0.75);
}

.field-block {
  margin-top: 12px;
}

.field-block label {
  display: block;
  margin-bottom: 6px;
  color: rgba(226, 230, 247, 0.42);
  font-size: 9px;
  letter-spacing: 0.04em;
}

.field-hint {
  margin-top: 5px;
  color: rgba(217, 222, 241, 0.28);
  font-size: 8.5px;
  line-height: 1.55;
}

.inline-setting {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid rgba(255, 255, 255, 0.05);
}

.sync-card {
  margin-top: 11px;
  padding: 9px 10px;
  border: 1px solid rgba(255, 255, 255, 0.055);
  border-radius: 9px;
  background: rgba(0, 0, 0, 0.13);
}

.sync-card__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.sync-status {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: rgba(227, 233, 250, 0.52);
  font-size: 9.5px;
}

.small-button {
  height: 30px;
  padding: 0 10px;
  border-radius: 7px;
  font-size: 9.5px;
}

.sync-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-top: 6px;
  color: rgba(216, 222, 242, 0.26);
  font-size: 8px;
}

.sync-error {
  display: flex;
  align-items: flex-start;
  margin-top: 5px;
  gap: 4px;
  color: rgba(255, 151, 171, 0.75);
  font-size: 9px;
  line-height: 1.45;
}

.button-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin-top: 11px;
}

.button-row .aura-button {
  height: 31px;
  padding: 0 11px;
  border-radius: 7px;
  font-size: 9.5px;
}

.button-row .aura-button.primary {
  height: 31px;
}

.aura-button.danger {
  color: rgba(255, 189, 201, 0.72);
  border-color: rgba(255, 120, 146, 0.15);
  background: rgba(255, 93, 122, 0.055);
}

.aura-button.danger:hover {
  color: #ffe0e6;
  background: rgba(255, 93, 122, 0.1);
}

.schema-details {
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.018);
}

.schema-details summary {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 13px;
  color: rgba(225, 231, 248, 0.5);
  font-size: 9.5px;
  cursor: pointer;
  list-style: none;
}

.schema-details summary::-webkit-details-marker {
  display: none;
}

.schema-details summary span:first-child {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

.schema-hint {
  color: rgba(216, 222, 242, 0.24);
  font-size: 7.5px;
}

.schema-body {
  padding: 0 12px 12px;
}

.schema-body p {
  color: rgba(216, 223, 242, 0.34);
  font-size: 9px;
  line-height: 1.55;
}

.schema-body code {
  color: rgba(194, 214, 255, 0.55);
  font-family: "Cascadia Code", Consolas, monospace;
}

.schema-body pre {
  overflow-x: auto;
  margin: 8px 0;
  padding: 9px;
  border: 1px solid rgba(255, 255, 255, 0.05);
  border-radius: 8px;
  color: rgba(201, 219, 255, 0.5);
  background: rgba(0, 0, 0, 0.22);
  font-size: 8.5px;
  line-height: 1.6;
}

.schema-foot {
  color: rgba(216, 222, 242, 0.22) !important;
}

.system-battery {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 11px;
  padding: 9px 10px;
  border: 1px solid rgba(255, 255, 255, 0.055);
  border-radius: 9px;
  background: rgba(255, 255, 255, 0.022);
}

.system-battery__icon {
  display: flex;
  width: 28px;
  height: 28px;
  align-items: center;
  justify-content: center;
  border-radius: 7px;
  color: rgba(151, 242, 218, 0.55);
  background: rgba(116, 240, 210, 0.055);
}

.system-battery span:not(.system-battery__value) {
  color: rgba(237, 240, 250, 0.64);
  font-size: 9.5px;
}

.system-battery p {
  margin-top: 2px;
  color: rgba(218, 224, 243, 0.28);
  font-size: 8px;
}

.system-battery__value {
  color: rgba(231, 237, 250, 0.66);
  font-size: 12px;
  font-weight: 500;
}

.device-list {
  display: flex;
  flex-direction: column;
  gap: 5px;
  margin-top: 8px;
}

.device-empty {
  padding: 18px 0;
  border: 1px dashed rgba(255, 255, 255, 0.07);
  border-radius: 9px;
  color: rgba(219, 225, 243, 0.26);
  font-size: 9.5px;
  text-align: center;
}

.compact-card {
  padding: 11px 13px;
}

.about-card {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}

.about-logo {
  display: flex;
  width: 44px;
  height: 44px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(255, 255, 255, 0.075);
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.028);
}

.about-name {
  color: rgba(245, 247, 252, 0.84);
  font-size: 11.5px;
  font-weight: 600;
  letter-spacing: 0.1em;
}

.about-version {
  padding: 1px 5px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 3px;
  color: rgba(219, 224, 243, 0.3);
  font-size: 6px;
}

.about-copy {
  max-width: 410px;
  margin-top: 5px;
  color: rgba(218, 224, 243, 0.33);
  font-size: 9px;
  line-height: 1.6;
}

.about-meta {
  display: flex;
  gap: 4px;
  margin-top: 6px;
  color: rgba(218, 224, 243, 0.2);
  font-size: 7.5px;
  text-transform: uppercase;
}

.settings-toast {
  position: absolute;
  right: 18px;
  bottom: 15px;
  z-index: 20;
  display: flex;
  max-width: 340px;
  align-items: center;
  gap: 6px;
  padding: 9px 12px;
  border: 1px solid rgba(116, 240, 210, 0.16);
  border-radius: 9px;
  color: rgba(193, 255, 238, 0.76);
  background: rgba(14, 27, 26, 0.9);
  backdrop-filter: blur(14px);
  box-shadow: 0 12px 30px -12px rgba(0, 0, 0, 0.8);
  font-size: 9.5px;
}

.settings-toast.error {
  color: rgba(255, 195, 207, 0.8);
  border-color: rgba(255, 126, 151, 0.17);
  background: rgba(31, 15, 21, 0.92);
}

.settings-toast-enter-active,
.settings-toast-leave-active {
  transition: all 0.24s cubic-bezier(0.22, 1, 0.36, 1);
}

.settings-toast-enter-from,
.settings-toast-leave-to {
  opacity: 0;
  transform: translateY(6px);
}

:deep(.el-input__wrapper) {
  padding: 1px 9px;
}

:deep(.el-input__inner) {
  font-size: 10.5px;
}

:deep(.el-select__wrapper) {
  min-height: 31px;
  font-size: 10.5px;
}

:deep(.el-select__selected-item) {
  font-size: 10.5px;
}

/* Readability on the standalone desktop window. The panel used to be a
   424 px column, so its original type scale is too small once the window is
   a normal landscape size. */
.settings-nav {
  width: 196px;
  padding: 22px 16px 18px;
}

.nav-eyebrow {
  margin: 0 10px 12px;
}

.settings-nav__item {
  height: 40px;
  gap: 10px;
  padding: 0 11px;
  font-size: 12.5px;
}

.nav-version {
  font-size: 9.5px;
}

.nav-runtime {
  font-size: 8.5px;
}

.settings-content {
  padding: 26px 30px 34px;
}

.settings-head {
  margin-bottom: 22px;
}

.settings-head h2 {
  font-size: 26px;
}

.settings-head p {
  max-width: 640px;
  font-size: 12.5px;
  line-height: 1.55;
}

.settings-head__mark {
  width: 40px;
  height: 40px;
  border-radius: 11px;
}

.setting-card {
  margin-bottom: 14px;
  padding: 19px;
  border-radius: 16px;
}

.card-title-row h3 {
  font-size: 14.5px;
}

.card-title-row p {
  max-width: 560px;
  font-size: 12px;
}

.mini-note {
  font-size: 9.5px;
}

.wave-grid {
  gap: 10px;
  margin-top: 15px;
}

.wave-card {
  gap: 12px;
  padding: 10px;
  border-radius: 12px;
}

.wave-card__preview {
  width: 96px;
  height: 56px;
  border-radius: 8px;
}

.wave-check {
  width: 16px;
  height: 16px;
}

.wave-card__meta span:first-child {
  font-size: 13px;
}

.wave-card__meta span:last-child {
  font-size: 11px;
}

.setting-rows {
  padding: 8px 19px;
}

.setting-row {
  min-height: 72px;
  gap: 13px;
}

.row-icon {
  width: 36px;
  height: 36px;
  border-radius: 9px;
}

.row-copy > span {
  font-size: 13px;
}

.row-copy p {
  font-size: 11.5px;
}

.tip-card {
  gap: 10px;
  padding: 13px 14px;
  border-radius: 12px;
}

.tip-card p {
  font-size: 11.5px;
}

.source-state {
  font-size: 10px;
}

.source-grid {
  gap: 10px;
  margin-top: 14px;
}

.source-card {
  gap: 11px;
  padding: 13px;
  border-radius: 11px;
}

.source-icon {
  width: 36px;
  height: 36px;
  border-radius: 9px;
}

.source-copy > span {
  font-size: 12.5px;
}

.source-copy p {
  font-size: 10.5px;
}

.field-block {
  margin-top: 15px;
}

.field-block label {
  margin-bottom: 8px;
  font-size: 11.5px;
}

.field-hint {
  font-size: 10.5px;
}

.inline-setting {
  margin-top: 15px;
  padding-top: 15px;
}

.sync-card {
  margin-top: 14px;
  padding: 12px 13px;
  border-radius: 11px;
}

.sync-status {
  font-size: 12px;
}

.small-button {
  height: 34px;
  padding: 0 13px;
  border-radius: 8px;
  font-size: 11.5px;
}

.sync-meta {
  gap: 6px;
  margin-top: 8px;
  font-size: 10.5px;
}

.sync-error {
  font-size: 11px;
}

.button-row {
  gap: 8px;
  margin-top: 14px;
}

.button-row .aura-button {
  height: 36px;
  padding: 0 14px;
  border-radius: 9px;
  font-size: 11.5px;
}

.schema-details summary {
  padding: 14px 16px;
  font-size: 11.5px;
}

.schema-hint {
  font-size: 9.5px;
}

.schema-body p {
  font-size: 11px;
}

.schema-body pre {
  padding: 11px;
  font-size: 10.5px;
}

.system-battery {
  gap: 12px;
  padding: 12px 13px;
  border-radius: 11px;
}

.system-battery span:not(.system-battery__value) {
  font-size: 11.5px;
}

.system-battery p {
  font-size: 10.5px;
}

.system-battery__value {
  font-size: 14px;
}

.device-empty {
  font-size: 11.5px;
}

.compact-card {
  padding: 14px 16px;
}

.about-logo {
  width: 52px;
  height: 52px;
  border-radius: 14px;
}

.about-name {
  font-size: 13.5px;
}

.about-version {
  font-size: 8px;
}

.about-copy {
  font-size: 11.5px;
}

.about-meta {
  font-size: 9.5px;
}

.settings-toast {
  padding: 11px 14px;
  font-size: 11.5px;
}

:deep(.el-input__inner) {
  font-size: 12.5px;
}

:deep(.el-input__wrapper) {
  padding: 2px 11px;
}

:deep(.el-select__wrapper) {
  min-height: 36px;
  font-size: 12.5px;
}

:deep(.el-select__selected-item) {
  font-size: 12.5px;
}

.reminder-feature-row {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 7px;
  margin: 3px 0 2px;
}

.reminder-feature {
  display: flex;
  min-width: 0;
  align-items: flex-start;
  gap: 8px;
  padding: 11px;
  border: 1px solid rgba(255, 255, 255, 0.055);
  border-radius: 10px;
  background: rgba(255, 255, 255, 0.022);
}

.reminder-feature__icon {
  display: inline-flex;
  width: 27px;
  height: 27px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  color: rgba(190, 207, 255, 0.72);
  background: rgba(138, 167, 255, 0.1);
}

.reminder-feature > span:last-child {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 2px;
}

.reminder-feature strong {
  color: rgba(240, 244, 255, 0.82);
  font-size: 10.5px;
  font-weight: 600;
}

.reminder-feature small {
  color: rgba(205, 218, 242, 0.3);
  font-size: 8.5px;
  line-height: 1.45;
}

.reminder-storage-row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 12px;
  border: 1px solid rgba(116, 240, 210, 0.09);
  border-radius: 10px;
  background: rgba(116, 240, 210, 0.025);
}

.reminder-storage-row__icon {
  display: inline-flex;
  width: 30px;
  height: 30px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 8px;
  color: rgba(159, 237, 218, 0.6);
  background: rgba(116, 240, 210, 0.07);
}

.reminder-storage-row__path {
  display: block;
  overflow-wrap: anywhere;
  color: rgba(207, 236, 229, 0.66);
  font-family: "Cascadia Code", Consolas, monospace;
  font-size: 9px;
  line-height: 1.5;
}

.reminder-storage-row p {
  margin: 3px 0 0;
  color: rgba(205, 218, 242, 0.3);
  font-size: 8.5px;
}

@media (max-width: 980px) {
  .reminder-feature-row {
    grid-template-columns: 1fr;
  }
}
</style>
