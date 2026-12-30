<script setup>
import { computed, onMounted } from "vue";
import { Loader2, Sparkles } from "lucide-vue-next";
import { useClock } from "../composables/useClock";
import {
  ensureDeepseekBalance,
  formatDeepseekBalance,
  formatDeepseekMoney,
  useDevDeepseekBalance,
} from "../composables/useDevDeepseekBalance";
import {
  DEEPSEEK_MODELS,
  formatDeepseekPrice,
  getDeepseekPricingPeriod,
} from "../lib/deepseekPricing";

defineEmits(["open-settings"]);

const state = useDevDeepseekBalance();
const clock = useClock();
const pricing = computed(() => getDeepseekPricingPeriod(clock.value));

onMounted(() => {
  ensureDeepseekBalance().catch(() => {});
});

const balanceText = computed(() => {
  if (state.keyConfigured === null) return "…";
  if (!state.keyConfigured) return "未设置";
  if (state.balance) return formatDeepseekBalance(state.balance);
  if (state.error) return "获取失败";
  return "…";
});

const tone = computed(() => {
  if (state.balance && !state.balance.available) return "is-error";
  if (state.keyConfigured === false) return "is-muted";
  if (state.error) return "is-error";
  return "";
});

const tooltip = computed(() => {
  const period = pricing.value;
  const lines = ["DeepSeek 余额（开发版功能）"];
  lines.push(`当前时段：${period.label}（${period.discountText}）`);
  lines.push(
    `${period.reasonText} · 距${period.nextLabel}（${period.nextChangeText}）还有 ${period.countdownText}`,
  );
  const priceKey = period.isPeak ? "peak" : "offPeak";
  lines.push(`当前价格（元 / 百万 tokens，${period.label}）`);
  for (const model of DEEPSEEK_MODELS) {
    lines.push(
      `${model.name}：命中 ${formatDeepseekPrice(model.prices.cacheHit[priceKey])} · 未命中 ${formatDeepseekPrice(model.prices.cacheMiss[priceKey])} · 输出 ${formatDeepseekPrice(model.prices.output[priceKey])}`,
    );
  }
  if (state.keyConfigured === false) {
    lines.push("未配置 API Key，请到 设置 → 系统 填写");
  } else if (state.balance) {
    const currency = state.balance.currency;
    lines.push(`账户余额：${formatDeepseekBalance(state.balance)}`);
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
    <span class="top-ai__name">DeepSeek</span>
    <span
      class="top-ai__value font-tabular"
      :class="{ 'is-amount': Boolean(state.balance) }"
    >
      {{ balanceText }}
    </span>
    <span
      class="top-ai__period"
      :class="pricing.isPeak ? 'is-peak' : 'is-valley'"
      :title="`当前${pricing.label}`"
    >
      {{ pricing.shortLabel }}
    </span>
  </button>
</template>

<style scoped>
.top-ai {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 3px;
  padding: 1px 5px;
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

.top-ai__name {
  color: inherit;
}

.top-ai__value {
  color: rgba(var(--island-ink-rgb), 0.62);
  font-weight: 600;
}

.top-ai__value.is-amount {
  color: rgba(var(--island-ink-rgb), 0.96);
  font-size: 8.5px;
  font-weight: 700;
  letter-spacing: -0.01em;
  text-shadow: 0 0 10px rgba(138, 167, 255, 0.45);
}

.top-ai__period {
  display: inline-flex;
  height: 11px;
  align-items: center;
  justify-content: center;
  margin-left: 1px;
  padding: 0 3px;
  border: 1px solid transparent;
  border-radius: 4px;
  font-size: 7px;
  font-weight: 700;
  line-height: 1;
  letter-spacing: 0;
}

.top-ai__period.is-valley {
  color: #93f6c9;
  border-color: rgba(116, 240, 210, 0.4);
  background: rgba(80, 220, 165, 0.18);
  box-shadow: 0 0 8px rgba(80, 220, 165, 0.22);
}

.top-ai__period.is-peak {
  color: #ff9fb3;
  border-color: rgba(255, 120, 145, 0.42);
  background: rgba(255, 100, 130, 0.18);
  box-shadow: 0 0 8px rgba(255, 100, 130, 0.24);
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

.top-ai.is-muted .top-ai__value {
  color: rgba(var(--island-ink-rgb), 0.4);
}

.top-ai.is-error {
  color: rgba(255, 139, 162, 0.82);
  border-color: rgba(255, 139, 162, 0.18);
}

.top-ai.is-error svg {
  color: rgba(255, 139, 162, 0.72);
}

.top-ai.is-error .top-ai__value {
  color: rgba(255, 139, 162, 0.86);
  text-shadow: none;
}
</style>
