<script setup>
import { computed, onMounted } from "vue";
import { Loader2, Sparkles } from "lucide-vue-next";
import {
  ensureDeepseekBalance,
  formatDeepseekBalance,
  formatDeepseekMoney,
  useDevDeepseekBalance,
} from "../composables/useDevDeepseekBalance";

defineEmits(["open-settings"]);

const state = useDevDeepseekBalance();

onMounted(() => {
  ensureDeepseekBalance().catch(() => {});
});

const label = computed(() => {
  if (state.keyConfigured === null) return "DeepSeek …";
  if (!state.keyConfigured) return "DeepSeek 未设置";
  if (state.balance) return `DeepSeek ${formatDeepseekBalance(state.balance)}`;
  if (state.error) return "DeepSeek 获取失败";
  return "DeepSeek …";
});

const tone = computed(() => {
  if (state.balance && !state.balance.available) return "is-error";
  if (state.keyConfigured === false) return "is-muted";
  if (state.error) return "is-error";
  return "";
});

const tooltip = computed(() => {
  const lines = ["DeepSeek 余额（开发版功能）"];
  if (state.keyConfigured === false) {
    lines.push("未配置 API Key，请到 设置 → 系统 填写");
  } else if (state.balance) {
    const currency = state.balance.currency;
    lines.push(`总余额：${formatDeepseekBalance(state.balance)}`);
    lines.push(
      `充值余额：${formatDeepseekMoney(state.balance.toppedUpBalance, currency)} · 赠送余额：${formatDeepseekMoney(state.balance.grantedBalance, currency)}`,
    );
    if (!state.balance.available) lines.push("DeepSeek 账户当前不可用");
    if (state.updatedAt) {
      const updated = new Date(state.updatedAt);
      lines.push(
        `更新于 ${String(updated.getHours()).padStart(2, "0")}:${String(updated.getMinutes()).padStart(2, "0")}`,
      );
    }
  } else if (state.error) {
    lines.push(state.error);
  } else {
    lines.push("正在查询余额…");
  }
  lines.push("点击打开设置");
  return lines.join("\n");
});
</script>

<template>
  <button
    type="button"
    class="top-ai"
    :class="tone"
    :title="tooltip"
    data-no-drag
    @click.stop="$emit('open-settings')"
  >
    <Loader2
      v-if="state.loading && !state.balance"
      :size="9"
      class="animate-spin-slow"
    />
    <Sparkles v-else :size="9" :stroke-width="1.8" />
    <span class="top-ai__text font-tabular">{{ label }}</span>
  </button>
</template>

<style scoped>
.top-ai {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 3px;
  padding: 1px 6px;
  border: 1px solid rgba(var(--island-ink-rgb), 0.09);
  border-radius: 999px;
  color: rgba(var(--island-ink-rgb), 0.56);
  background: rgba(var(--island-ink-rgb), 0.035);
  font-size: 8px;
  font-weight: 600;
  letter-spacing: 0.01em;
  line-height: 1.35;
  white-space: nowrap;
  transition:
    color 0.16s ease,
    border-color 0.16s ease,
    background-color 0.16s ease;
}

.top-ai svg {
  flex: none;
  color: var(--island-accent, #8aa7ff);
}

.top-ai:hover {
  color: rgba(var(--island-ink-rgb), 0.88);
  border-color: rgba(var(--island-ink-rgb), 0.16);
  background: rgba(var(--island-ink-rgb), 0.07);
}

.top-ai.is-muted {
  color: rgba(var(--island-ink-rgb), 0.34);
}

.top-ai.is-muted svg {
  color: rgba(var(--island-ink-rgb), 0.34);
}

.top-ai.is-error {
  color: rgba(255, 139, 162, 0.82);
  border-color: rgba(255, 139, 162, 0.18);
}

.top-ai.is-error svg {
  color: rgba(255, 139, 162, 0.72);
}
</style>
