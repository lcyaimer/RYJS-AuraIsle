<script setup>
import { Loader2 } from "lucide-vue-next";

const props = defineProps({
  modelValue: { type: Boolean, default: false },
  disabled: { type: Boolean, default: false },
  loading: { type: Boolean, default: false },
  label: { type: String, default: "" },
});

const emit = defineEmits(["update:modelValue", "change"]);

function toggle() {
  if (props.disabled || props.loading) return;
  const next = !props.modelValue;
  emit("update:modelValue", next);
  emit("change", next);
}
</script>

<template>
  <button
    type="button"
    role="switch"
    class="aura-switch"
    :class="{
      'is-on': modelValue,
      'is-disabled': disabled,
      'is-loading': loading,
    }"
    :aria-checked="modelValue"
    :aria-label="label || undefined"
    :disabled="disabled || loading"
    @click="toggle"
  >
    <span class="aura-switch__knob" aria-hidden="true">
      <Loader2 v-if="loading" :size="11" :stroke-width="2.2" class="aura-switch__spinner" />
    </span>
  </button>
</template>
