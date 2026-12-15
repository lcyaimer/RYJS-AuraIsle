<script setup>
import { computed } from "vue";
import { BellRing, Loader2, Lock, ShieldCheck } from "lucide-vue-next";
import RemindersPanel from "./RemindersPanel.vue";
import {
  activeAlertReminder,
  reminderState,
  todayPendingCount,
} from "../composables/useReminders";

defineProps({
  initialMessageId: { type: String, default: "" },
});

const status = computed(() => {
  if (activeAlertReminder.value) {
    return { text: "响铃中", tone: "ringing", icon: BellRing };
  }
  if (reminderState.loading && !reminderState.ready) {
    return { text: "读取中", tone: "loading", icon: Loader2 };
  }
  if (reminderState.storageError) {
    return { text: "存储异常", tone: "error", icon: ShieldCheck };
  }
  return {
    text: reminderState.encrypted ? "本地加密" : "本地保存",
    tone: "secure",
    icon: Lock,
  };
});
</script>

<template>
  <div class="messages-window">
    <header class="messages-head">
      <span class="messages-mark">
        <BellRing :size="15" :stroke-width="1.8" />
      </span>
      <div class="messages-title">
        <span class="messages-eyebrow">REMINDERS</span>
        <span class="messages-name">提醒中心</span>
      </div>
      <span v-if="todayPendingCount" class="messages-unread font-tabular">
        今日 {{ todayPendingCount }}
      </span>
      <span v-if="activeAlertReminder" class="messages-alert">
        <BellRing :size="10" :stroke-width="1.9" />
        {{ activeAlertReminder.title }}
      </span>
      <span class="messages-sync" :class="status.tone">
        <component
          :is="status.icon"
          :size="11"
          :class="{ 'animate-spin-slow': status.tone === 'loading' }"
        />
        {{ status.text }}
      </span>
    </header>

    <main class="messages-body">
      <RemindersPanel :initial-reminder-id="initialMessageId" />
    </main>
  </div>
</template>

<style scoped>
.messages-window {
  display: flex;
  width: 100%;
  height: 100%;
  flex-direction: column;
  overflow: hidden;
}

.messages-head {
  display: flex;
  height: 54px;
  flex: none;
  align-items: center;
  gap: 10px;
  padding: 0 16px 0 18px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.055);
}

.messages-mark {
  display: inline-flex;
  width: 30px;
  height: 30px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(255, 255, 255, 0.07);
  border-radius: 8px;
  color: rgba(221, 228, 248, 0.6);
  background: rgba(255, 255, 255, 0.035);
}

.messages-title {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 1px;
}

.messages-eyebrow {
  color: rgba(222, 228, 246, 0.32);
  font-size: 9px;
  font-weight: 600;
  letter-spacing: 0.16em;
}

.messages-name {
  color: rgba(247, 249, 255, 0.92);
  font-size: 14px;
  font-weight: 600;
  letter-spacing: -0.01em;
}

.messages-unread {
  display: inline-flex;
  height: 22px;
  align-items: center;
  padding: 0 9px;
  border-radius: 99px;
  color: #0a0e19;
  background: #a8bcff;
  font-size: 10px;
  font-weight: 700;
}

.messages-alert {
  display: inline-flex;
  max-width: 240px;
  height: 22px;
  align-items: center;
  gap: 5px;
  overflow: hidden;
  padding: 0 9px;
  border: 1px solid rgba(255, 141, 170, 0.26);
  border-radius: 99px;
  color: #ffd1dc;
  background: rgba(255, 110, 148, 0.12);
  font-size: 9px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.messages-sync {
  display: inline-flex;
  height: 24px;
  align-items: center;
  gap: 4px;
  margin-left: auto;
  padding: 0 9px;
  border: 1px solid rgba(255, 255, 255, 0.055);
  border-radius: 99px;
  color: rgba(217, 225, 245, 0.36);
  font-size: 10px;
}

.messages-sync.secure {
  color: rgba(159, 237, 218, 0.48);
  border-color: rgba(116, 240, 210, 0.08);
}

.messages-sync.ringing {
  color: rgba(255, 182, 198, 0.78);
  border-color: rgba(255, 141, 170, 0.22);
  background: rgba(255, 110, 148, 0.06);
}

.messages-sync.error {
  color: rgba(255, 158, 179, 0.65);
}

.messages-body {
  min-height: 0;
  flex: 1;
  overflow: hidden;
}
</style>
