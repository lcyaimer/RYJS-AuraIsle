<script setup>
import { computed } from "vue";
import {
  Bluetooth,
  CircleHelp,
  Gamepad2,
  Headphones,
  Keyboard,
  Laptop,
  Mouse,
  Usb,
  Watch,
} from "lucide-vue-next";
import { batteryTone, connectionLabel } from "../composables/useBattery";

const props = defineProps({
  device: { type: Object, required: true },
  compact: { type: Boolean, default: true },
  vertical: { type: Boolean, default: false },
  dense: { type: Boolean, default: false },
});

defineEmits(["select"]);

const iconMap = {
  headphones: Headphones,
  mouse: Mouse,
  keyboard: Keyboard,
  gamepad: Gamepad2,
  watch: Watch,
  laptop: Laptop,
  device: CircleHelp,
};

const icon = computed(() => iconMap[props.device.kind] || CircleHelp);
const tone = computed(() => batteryTone(props.device.battery));
const connectionIcon = computed(() =>
  props.device.connection === "bluetooth" ? Bluetooth : Usb,
);
const tooltip = computed(
  () =>
    `${props.device.name} · ${connectionLabel(props.device.connection)} · ${props.device.battery}%${
      props.device.source === "hid" ? " · HID 直读" : ""
    }${props.device.simulated ? " · 演示数据" : ""}`,
);

const RING_RADIUS = 14;
const ringCircumference = 2 * Math.PI * RING_RADIUS;
const level = computed(() => {
  const value = Number(props.device.battery);
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(100, value));
});
const ringOffset = computed(
  () => ringCircumference * (1 - level.value / 100),
);
</script>

<template>
  <button
    v-if="compact"
    type="button"
    class="battery-orb-button"
    :class="[
      `tone-${tone}`,
      {
        simulated: device.simulated,
        'is-vertical': vertical,
        'is-dense': dense,
      },
    ]"
    :title="tooltip"
    @click.stop="$emit('select')"
  >
    <component
      :is="icon"
      :size="vertical ? 15 : dense ? 14 : 17"
      :stroke-width="1.75"
      class="battery-device-icon"
    />
    <span class="battery-orb">
      <svg viewBox="0 0 32 32" aria-hidden="true">
        <circle
          class="battery-orb__track"
          cx="16"
          cy="16"
          :r="RING_RADIUS"
        />
        <circle
          class="battery-orb__fill"
          cx="16"
          cy="16"
          :r="RING_RADIUS"
          :stroke-dasharray="ringCircumference"
          :stroke-dashoffset="ringOffset"
          transform="rotate(-90 16 16)"
        />
      </svg>
      <span class="battery-orb__value font-tabular">
        {{ device.battery }}
      </span>
    </span>
  </button>

  <div v-else class="battery-row" :class="`tone-${tone}`">
    <span class="battery-row__icon">
      <component :is="icon" :size="17" :stroke-width="1.7" />
    </span>
    <div class="min-w-0 flex-1">
      <div class="flex items-center gap-1.5">
        <span class="truncate text-[13px] font-medium text-white/82">{{ device.name }}</span>
        <span v-if="device.simulated" class="battery-row__demo">演示</span>
        <span v-else-if="device.source === 'hid'" class="battery-row__demo is-hid">HID</span>
      </div>
      <div class="mt-1 flex items-center gap-1.5 text-[10px] text-white/34">
        <component :is="connectionIcon" :size="9" />
        <span>{{ connectionLabel(device.connection) }}</span>
        <span class="opacity-40">·</span>
        <span>{{ device.battery }}%</span>
      </div>
    </div>
    <div class="battery-row__meter">
      <span
        class="battery-row__meter-fill"
        :style="{ width: `${Math.max(4, device.battery)}%` }"
      />
    </div>
  </div>
</template>

<style scoped>
.battery-orb-button {
  display: inline-flex;
  height: 36px;
  flex: none;
  align-items: center;
  gap: 4px;
  padding: 0 5px;
  border: 1px solid transparent;
  border-radius: 999px;
  color: rgba(var(--island-ink-rgb), 0.7);
  background: transparent;
  transition:
    background 0.18s ease,
    border-color 0.18s ease,
    color 0.18s ease;
}

.battery-orb-button:hover {
  color: rgba(var(--island-ink-rgb), 0.95);
  border-color: rgba(var(--island-ink-rgb), 0.08);
  background: rgba(var(--island-ink-rgb), 0.055);
}

.battery-orb-button.is-dense {
  height: 28px;
  gap: 3px;
  padding: 0 3px;
}

.battery-orb-button.is-dense .battery-orb {
  width: 24px;
  height: 24px;
}

.battery-orb-button.is-dense .battery-orb__value {
  font-size: 9px;
}

.battery-orb-button.is-dense .battery-orb__track,
.battery-orb-button.is-dense .battery-orb__fill {
  stroke-width: 2.9;
}

.battery-orb-button.is-vertical {
  width: 40px;
  height: auto;
  flex-direction: column;
  gap: 3px;
  padding: 3px 0;
}

.battery-orb-button.is-vertical.is-dense {
  width: 30px;
  padding: 1px 0;
}

.battery-orb-button.is-vertical .battery-device-icon {
  transform: none;
}

.battery-device-icon {
  flex: none;
  color: rgba(var(--island-ink-rgb), 0.66);
  transition: color 0.18s ease, transform 0.18s ease;
}

.battery-orb-button:hover .battery-device-icon {
  color: rgba(var(--island-ink-rgb), 0.94);
  transform: scale(1.04);
}

.battery-orb {
  position: relative;
  display: inline-flex;
  width: 32px;
  height: 32px;
  flex: none;
  align-items: center;
  justify-content: center;
}

.battery-orb svg {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  overflow: visible;
}

.battery-orb__track,
.battery-orb__fill {
  fill: none;
  stroke-width: 2.35;
}

.battery-orb__track {
  stroke: rgba(var(--island-ink-rgb), 0.1);
}

.battery-orb__fill {
  stroke: rgba(124, 235, 204, 0.95);
  stroke-linecap: round;
  transition: stroke-dashoffset 0.45s cubic-bezier(0.22, 1, 0.36, 1);
}

.battery-orb__value {
  position: relative;
  z-index: 1;
  color: rgba(var(--island-ink-rgb), 0.94);
  font-size: 10.5px;
  font-weight: 620;
  letter-spacing: -0.05em;
  line-height: 1;
}

.tone-medium .battery-orb__fill {
  stroke: rgba(255, 202, 115, 0.95);
}

.tone-low .battery-orb__fill {
  stroke: rgba(255, 126, 151, 1);
}

.tone-low .battery-orb__value {
  color: #ffc3d0;
}

.tone-low .battery-device-icon {
  color: rgba(255, 181, 197, 0.7);
}

.tone-muted .battery-orb__fill {
  stroke: rgba(var(--island-ink-rgb), 0.18);
}

.tone-medium .battery-row__meter-fill {
  background: rgba(255, 202, 115, 0.8);
}

.tone-low .battery-row__meter-fill {
  background: rgba(255, 126, 151, 0.9);
}

.battery-row {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 12px 13px;
  border: 1px solid rgba(var(--island-ink-rgb), 0.065);
  border-radius: 12px;
  background: rgba(var(--island-ink-rgb), 0.027);
}

.battery-row__icon {
  display: inline-flex;
  width: 36px;
  height: 36px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 10px;
  color: rgba(var(--island-ink-rgb), 0.65);
  background: rgba(var(--island-ink-rgb), 0.045);
}

.battery-row__demo {
  flex: none;
  padding: 1px 5px;
  border: 1px solid rgba(var(--island-ink-rgb), 0.08);
  border-radius: 99px;
  color: rgba(var(--island-ink-rgb), 0.34);
  font-size: 8.5px;
  line-height: 1.4;
}

.battery-row__demo.is-hid {
  color: rgba(151, 242, 218, 0.58);
  border-color: rgba(116, 240, 210, 0.14);
  background: rgba(116, 240, 210, 0.035);
}

.battery-row__meter {
  width: 46px;
  height: 3px;
  flex: none;
  overflow: hidden;
  border-radius: 99px;
  background: rgba(var(--island-ink-rgb), 0.075);
}

.battery-row__meter-fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: rgba(134, 225, 199, 0.66);
}
</style>
