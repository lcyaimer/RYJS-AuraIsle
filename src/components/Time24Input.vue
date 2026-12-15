<script setup>
import { computed } from "vue";

const props = defineProps({
  modelValue: { type: String, default: "09:00" },
  ariaLabel: { type: String, default: "时间" },
});
const emit = defineEmits(["update:modelValue"]);

const hours = Array.from({ length: 24 }, (_, index) => index);
const minutes = Array.from({ length: 60 }, (_, index) => index);

function pad(value) {
  return String(value).padStart(2, "0");
}

const parsed = computed(() => {
  const match = /^(\d{1,2}):(\d{2})/.exec(String(props.modelValue || ""));
  const hour = match ? Math.min(23, Math.max(0, Number(match[1]) || 0)) : 9;
  const minute = match ? Math.min(59, Math.max(0, Number(match[2]) || 0)) : 0;
  return { hour, minute };
});

function update(hour, minute) {
  emit("update:modelValue", `${pad(hour)}:${pad(minute)}`);
}

function handleHour(event) {
  update(Number(event.target.value), parsed.value.minute);
}

function handleMinute(event) {
  update(parsed.value.hour, Number(event.target.value));
}
</script>

<template>
  <span class="time24" role="group" :aria-label="ariaLabel">
    <select
      class="time24__select"
      :value="parsed.hour"
      aria-label="小时（24 小时制）"
      @change="handleHour"
    >
      <option v-for="hour in hours" :key="hour" :value="hour">
        {{ pad(hour) }}
      </option>
    </select>
    <span class="time24__sep" aria-hidden="true">:</span>
    <select
      class="time24__select"
      :value="parsed.minute"
      aria-label="分钟"
      @change="handleMinute"
    >
      <option v-for="minute in minutes" :key="minute" :value="minute">
        {{ pad(minute) }}
      </option>
    </select>
  </span>
</template>

<style scoped>
.time24 {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex: none;
}

.time24__select {
  width: 60px;
  height: 34px;
  padding: 0 6px;
  border: 1px solid rgba(255, 255, 255, 0.075);
  border-radius: 8px;
  color-scheme: dark;
  color: #f4f7ff;
  background-color: #171823;
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
  outline: none;
  cursor: pointer;
  transition: border-color 0.16s ease, background-color 0.16s ease;
}

.time24__select option {
  color: #f4f7ff;
  background-color: #171823;
}

.time24__select:focus {
  border-color: rgba(154, 178, 255, 0.46);
  background-color: #1a1c2b;
}

.time24__sep {
  color: rgba(220, 229, 249, 0.48);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
}
</style>
