import { computed, reactive } from "vue";
import { getDeviceBatteries, getHidBatteries, isTauri } from "../lib/tauri";

const CYCLE_MS = 5000;

const state = reactive({
  devices: [],
  systemBattery: null,
  charging: false,
  loading: false,
  lastUpdated: null,
  error: null,
  pollError: null,
});

const carousel = reactive({ index: 0 });
let timer = null;
let cycleTimer = null;
let inflight = false;

function inferKind(name = "", connection = "") {
  const value = `${name} ${connection}`.toLowerCase();
  if (/buds|pods|earbuds|headphone|headset|earphone|耳机|airpods|freebuds|soundcore|wh-|momentum|quietcomfort/.test(value)) {
    return "headphones";
  }
  if (/mouse|trackpad|鼠标|mchose|atk|vxe|vgn|pulsar|lamzu|scyrox|zaopin|wlmouse|ninjutso|endgame|mx master|mx anywhere|g502|g304|g305|g703|g903|deathadder|viper|orochi|basilisk/.test(value)) {
    return "mouse";
  }
  if (/keyboard|keychron|键盘|g915|g715|k70|blackwidow|huntsman/.test(value)) {
    return "keyboard";
  }
  if (/controller|gamepad|手柄|xbox|dualsense|dualshock/.test(value)) return "gamepad";
  if (/watch|手表|band|手环|fitbit|garmin/.test(value)) return "watch";
  if (/laptop|notebook|笔记本/.test(value)) return "laptop";
  return "device";
}

function normalizeDevice(device, index) {
  const battery = Number(device.battery);
  return {
    id: String(device.deviceId || device.id || `${device.name}-${index}`),
    name: device.name || "未命名设备",
    battery: Number.isFinite(battery) ? Math.max(0, Math.min(100, Math.round(battery))) : null,
    connection: ["bluetooth", "receiver", "usb", "system"].includes(device.connection)
      ? device.connection
      : "receiver",
    kind: device.kind || inferKind(device.name, device.connection),
    simulated: false,
    source: device.source || "windows",
    charging: Boolean(device.charging),
    deviceId: device.deviceId || "",
    deviceClass: device.deviceClass || "",
  };
}

export const displayDevices = computed(() => state.devices);

export const idleDevices = computed(() => {
  if (state.devices.length) return state.devices;
  if (state.systemBattery === null) return [];
  return [
    {
      id: "system-battery",
      name: "本机电池",
      battery: state.systemBattery,
      connection: "system",
      kind: "laptop",
      simulated: false,
      charging: state.charging,
      deviceId: "system-battery",
      deviceClass: "SystemBattery",
    },
  ];
});

// The island only has room for one battery orb. With several peripherals the
// current device rotates automatically every five seconds.
export const carouselDevice = computed(() => {
  const list = idleDevices.value;
  if (!list.length) return null;
  const index = ((carousel.index % list.length) + list.length) % list.length;
  return list[index] || null;
});

export function startBatteryCarousel() {
  if (cycleTimer) return;
  cycleTimer = setInterval(() => {
    const length = idleDevices.value.length;
    if (length <= 1) {
      carousel.index = 0;
      return;
    }
    carousel.index = (carousel.index + 1) % length;
  }, CYCLE_MS);
}

export function stopBatteryCarousel() {
  if (cycleTimer) clearInterval(cycleTimer);
  cycleTimer = null;
  carousel.index = 0;
}

export function useBattery() {
  return {
    state,
    displayDevices,
    idleDevices,
    carouselDevice,
  };
}

function mergeBatteryDevices(hidDevices, windowsDevices) {
  const seen = new Set();
  return [...hidDevices, ...windowsDevices]
    .map(normalizeDevice)
    .filter((device) => device.name && device.battery !== null)
    .filter((device) => {
      const idKey = `${device.deviceId || device.name}|${device.connection}`;
      const nameKey = `${device.name.toLowerCase()}|${device.connection}`;
      if (seen.has(idKey) || seen.has(nameKey)) return false;
      seen.add(idKey);
      seen.add(nameKey);
      return true;
    });
}

function settle(promise) {
  return promise.then(
    (value) => ({ fulfilled: true, value }),
    (reason) => ({ fulfilled: false, reason }),
  );
}

export async function refreshBatteries(options = {}) {
  if (inflight) return;
  const force = Boolean(options?.force);
  inflight = true;
  state.loading = true;
  try {
    if (!isTauri()) {
      state.devices = [];
      state.systemBattery = null;
      state.charging = false;
      state.error = null;
    } else {
      // The Windows PnP query can be slow (or unavailable), while the HID
      // profile is a direct request/response. Start both together, publish
      // the HID result as soon as it arrives, then merge the Windows result.
      const hidTask = settle(getHidBatteries({ force }));
      const windowsTask = settle(getDeviceBatteries());

      const hidResult = await hidTask;
      if (hidResult.fulfilled) {
        const hidDevices = Array.isArray(hidResult.value) ? hidResult.value : [];
        if (hidDevices.length) {
          state.devices = mergeBatteryDevices(hidDevices, []);
          state.lastUpdated = new Date();
        }
      } else {
        console.warn("[aura] HID battery query failed", hidResult.reason);
      }

      const windowsResult = await windowsTask;
      if (!hidResult.fulfilled && !windowsResult.fulfilled) {
        throw windowsResult.reason || hidResult.reason || new Error("设备电量读取失败");
      }
      if (!windowsResult.fulfilled) {
        console.warn("[aura] Windows battery query failed", windowsResult.reason);
      }

      const result = windowsResult.fulfilled ? windowsResult.value : {};
      const hidDevices =
        hidResult.fulfilled && Array.isArray(hidResult.value) ? hidResult.value : [];
      state.devices = mergeBatteryDevices(
        hidDevices,
        Array.isArray(result?.devices) ? result.devices : [],
      );

      const systemBattery = result?.systemBattery;
      state.systemBattery =
        systemBattery === null || systemBattery === undefined || systemBattery === ""
          ? null
          : Number.isFinite(Number(systemBattery))
            ? Math.round(Number(systemBattery))
            : null;
      state.charging = Boolean(result?.charging);
      state.error = null;
    }
    state.lastUpdated = new Date();
    state.pollError = null;
  } catch (error) {
    state.error = error?.message || "设备电量读取失败";
    state.pollError = state.error;
  } finally {
    state.loading = false;
    inflight = false;
  }
}

export function startBatteryPolling() {
  if (timer) return;
  refreshBatteries();
  timer = setInterval(refreshBatteries, 60_000);
  startBatteryCarousel();
}

export function stopBatteryPolling() {
  if (timer) clearInterval(timer);
  timer = null;
  stopBatteryCarousel();
}

export function batteryTone(level) {
  if (level === null || level === undefined) return "muted";
  if (level <= 20) return "low";
  if (level <= 40) return "medium";
  return "high";
}

export function connectionLabel(connection) {
  if (connection === "system") return "系统电池";
  if (connection === "usb") return "USB 线缆";
  return connection === "bluetooth" ? "蓝牙" : "2.4G / USB";
}
