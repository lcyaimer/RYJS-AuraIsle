<script setup>
import { computed } from "vue";
import Time24Input from "./Time24Input.vue";

const props = defineProps({
  modelValue: { type: String, default: "" },
});
const emit = defineEmits(["update:modelValue"]);

function pad(value) {
  return String(value).padStart(2, "0");
}

function today() {
  const date = new Date();
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

const parts = computed(() => {
  const match = /^(\d{4}-\d{2}-\d{2})[T ](\d{2}:\d{2})/.exec(
    String(props.modelValue || ""),
  );
  return {
    date: match ? match[1] : today(),
    time: match ? match[2] : "09:00",
  };
});

function handleDate(event) {
  const date = event.target.value || parts.value.date;
  emit("update:modelValue", `${date}T${parts.value.time}`);
}

function handleTime(time) {
  emit("update:modelValue", `${parts.value.date}T${time}`);
}
</script>

<template>
  <span class="datetime24">
    <input
      class="datetime24__date"
      type="date"
      :value="parts.date"
      aria-label="日期"
      @input="handleDate"
    />
    <Time24Input
      :model-value="parts.time"
      aria-label="时间（24 小时制）"
      @update:model-value="handleTime"
    />
  </span>
</template>

<style scoped>
.datetime24 {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}

.datetime24__date {
  width: 150px;
  height: 34px;
  min-width: 0;
  padding: 0 10px;
  border: 1px solid rgba(255, 255, 255, 0.075);
  border-radius: 8px;
  color-scheme: dark;
  color: #f4f7ff;
  background-color: #171823;
  font-size: 11.5px;
  outline: none;
  cursor: pointer;
  transition: border-color 0.16s ease, background-color 0.16s ease;
}

.datetime24__date:focus {
  border-color: rgba(154, 178, 255, 0.46);
  background-color: #1a1c2b;
}
</style>
