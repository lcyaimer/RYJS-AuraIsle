<script setup>
import { computed } from "vue";

const props = defineProps({
  size: { type: Number, default: 22 },
  active: { type: Boolean, default: true },
  subtle: { type: Boolean, default: false },
});

const style = computed(() => ({
  width: `${props.size}px`,
  height: `${props.size}px`,
}));
</script>

<template>
  <span
    class="aura-mark"
    :class="{ 'is-active': active, 'is-subtle': subtle }"
    :style="style"
    aria-hidden="true"
  >
    <span class="aura-mark__halo" />
    <span class="aura-mark__core" />
    <span class="aura-mark__ring" />
  </span>
</template>

<style scoped>
.aura-mark {
  position: relative;
  display: inline-flex;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  isolation: isolate;
}

.aura-mark__halo {
  position: absolute;
  inset: -62%;
  border-radius: 50%;
  background:
    radial-gradient(circle at 35% 35%, rgba(116, 240, 210, 0.42), transparent 55%),
    radial-gradient(circle at 68% 60%, rgba(138, 167, 255, 0.3), transparent 60%);
  filter: blur(5px);
  opacity: 0.8;
}

.aura-mark__core {
  position: absolute;
  inset: 24%;
  border-radius: 50%;
  background: linear-gradient(135deg, #effff9, #74f0d2 52%, #8aa7ff);
  box-shadow: 0 0 10px rgba(116, 240, 210, 0.5);
}

.aura-mark__ring {
  position: absolute;
  inset: 0;
  border-radius: 50%;
  border: 1px solid rgba(var(--island-ink-rgb, 255, 255, 255), 0.18);
}

.aura-mark.is-active .aura-mark__ring {
  animation: mark-breathe 3.2s ease-in-out infinite;
}

.aura-mark.is-subtle .aura-mark__core {
  background: rgba(var(--island-ink-rgb, 255, 255, 255), 0.32);
  box-shadow: none;
}

.aura-mark.is-subtle .aura-mark__halo {
  opacity: 0.25;
}

@keyframes mark-breathe {
  0%,
  100% {
    transform: scale(1);
    opacity: 0.7;
  }
  50% {
    transform: scale(1.1);
    opacity: 1;
  }
}
</style>
