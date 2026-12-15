<script setup>
import SettingsPanel from "./SettingsPanel.vue";

// The old 控制 / 设置 tab strip is gone: island controls, volume and
// shortcuts now live inside the Settings page. The window opens directly.
defineProps({
  initialTab: { type: String, default: "settings" },
});
</script>

<template>
  <div class="panel-view">
    <SettingsPanel />
  </div>
</template>

<style scoped>
.panel-view {
  display: flex;
  width: 100%;
  height: 100%;
  overflow: hidden;
}
</style>
