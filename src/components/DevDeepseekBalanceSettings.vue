<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { ElMessageBox } from "element-plus";
import {
  AlertCircle,
  CheckCircle2,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Sparkles,
} from "lucide-vue-next";
import { isTauri } from "../lib/tauri";
import { useClock } from "../composables/useClock";
import {
  DEEPSEEK_MODELS,
  DEEPSEEK_PRICE_ROWS,
  DEEPSEEK_PRICING_UPDATED,
  formatDeepseekPrice,
  getDeepseekPricingPeriod,
} from "../lib/deepseekPricing";
import {
  ensureDeepseekBalance,
  formatDeepseekBalance,
  formatDeepseekMoney,
  saveDeepseekKey,
  useDevDeepseekBalance,
} from "../composables/useDevDeepseekBalance";

const state = useDevDeepseekBalance();
const clock = useClock();
const pricing = computed(() => getDeepseekPricingPeriod(clock.value));
const tauriEnv = isTauri();
const keyInput = ref("");
const localError = ref("");
const notice = ref("");
let noticeTimer = null;

const busy = computed(() => state.loading || state.saving);

const balanceText = computed(() => {
  if (!tauriEnv) return "仅桌面版可用";
  if (state.keyConfigured === false) return "未配置 API Key";
  if (state.balance) return formatDeepseekBalance(state.balance);
  if (state.error) return "获取失败";
  if (state.loading) return "查询中…";
  return "--";
});

const detailText = computed(() => {
  if (!tauriEnv) return "当前是浏览器预览，无法读取本机加密的 API Key。";
  if (state.keyConfigured === false) {
    return "保存 DeepSeek API Key 后，会在主岛悬停大岛的右上角显示账户余额与当前谷/峰时段。";
  }
  if (state.balance) {
    const currency = state.balance.currency;
    const parts = [
      `充值 ${formatDeepseekMoney(state.balance.toppedUpBalance, currency)}`,
      `赠送 ${formatDeepseekMoney(state.balance.grantedBalance, currency)}`,
    ];
    if (!state.balance.available) parts.push("账户当前不可用");
    if (state.updatedAt) {
      const updated = new Date(state.updatedAt);
      parts.push(
        `更新于 ${String(updated.getHours()).padStart(2, "0")}:${String(updated.getMinutes()).padStart(2, "0")}`,
      );
    }
    return parts.join(" · ");
  }
  if (state.error) return state.error;
  return "正在向 DeepSeek 查询余额…";
});

function flash(text) {
  notice.value = text;
  if (noticeTimer) clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => {
    notice.value = "";
    noticeTimer = null;
  }, 2800);
}

onMounted(() => {
  if (tauriEnv) ensureDeepseekBalance({ force: true }).catch(() => {});
});

onBeforeUnmount(() => {
  if (noticeTimer) clearTimeout(noticeTimer);
});

async function handleSave() {
  const value = keyInput.value.trim();
  if (!value) {
    localError.value = "请输入 DeepSeek API Key";
    return;
  }
  localError.value = "";
  try {
    await saveDeepseekKey(value);
    keyInput.value = "";
    flash(state.error ? "API Key 已保存，但余额查询失败" : "API Key 已保存");
  } catch (error) {
    localError.value = String(error?.message || error || "保存失败");
  }
}

async function handleRefresh() {
  localError.value = "";
  try {
    await ensureDeepseekBalance({ force: true });
  } catch (error) {
    localError.value = String(error?.message || error || "刷新失败");
  }
}

async function handleClear() {
  localError.value = "";
  try {
    await ElMessageBox.confirm(
      "清除后大岛右上角将不再显示 DeepSeek 余额，需要时可以重新填写 API Key。",
      "清除 DeepSeek API Key",
      {
        confirmButtonText: "清除",
        cancelButtonText: "取消",
        type: "warning",
      },
    );
  } catch {
    return;
  }
  try {
    await saveDeepseekKey("");
    keyInput.value = "";
    flash(
      state.keyConfigured
        ? "已清除本机 Key，但环境变量 DEEPSEEK_API_KEY 仍然生效"
        : "已清除 API Key",
    );
  } catch (error) {
    localError.value = String(error?.message || error || "清除失败");
  }
}
</script>

<template>
  <div class="dev-ai-card">
    <div class="dev-ai-title-row">
      <div>
        <h3>
          <Sparkles :size="14" :stroke-width="1.8" />
          DeepSeek 余额
          <span class="dev-ai-tag">开发版</span>
        </h3>
        <p>
          仅开发版构建包含，普通用户包不会编译这部分。API Key 使用 Windows DPAPI
          加密保存在本机，余额直接向 DeepSeek 官方接口查询。
        </p>
      </div>
      <span class="dev-ai-mini-note">DEV ONLY</span>
    </div>

    <div class="dev-ai-balance">
      <span class="dev-ai-balance__icon">
        <Sparkles :size="16" :stroke-width="1.7" />
      </span>
      <div class="dev-ai-balance__copy">
        <span>当前余额</span>
        <strong
          class="font-tabular"
          :class="{ 'is-error': Boolean(state.error) && !state.balance }"
        >
          {{ balanceText }}
        </strong>
        <p>{{ detailText }}</p>
      </div>
      <button
        type="button"
        class="dev-ai-refresh"
        title="刷新余额"
        :disabled="busy || !tauriEnv"
        @click="handleRefresh"
      >
        <Loader2 v-if="state.loading" :size="13" class="animate-spin-slow" />
        <RefreshCw v-else :size="13" />
      </button>
    </div>

    <div
      class="dev-ai-period"
      :class="pricing.isPeak ? 'is-peak' : 'is-valley'"
    >
      <div class="dev-ai-period__top">
        <div class="dev-ai-period__title">
          <span class="dev-ai-period__badge">{{ pricing.label }}</span>
          <div>
            <strong>
              {{
                pricing.isPeak
                  ? "当前处于峰时 · 标准价"
                  : "当前处于谷时 · 峰时 5 折"
              }}
            </strong>
            <p>
              {{ pricing.reasonText }} · 距{{ pricing.nextLabel }}（{{
                pricing.nextChangeText
              }}）还有 {{ pricing.countdownText }}
            </p>
          </div>
        </div>
        <span class="dev-ai-period__clock font-tabular">
          北京时间 {{ pricing.beijingTime }}
        </span>
      </div>

      <div class="dev-ai-price-table">
        <div class="dev-ai-price-head">
          <span class="dev-ai-price-head__label">价格（元 / 百万 tokens）</span>
          <span
            class="dev-ai-period-col is-valley"
            :class="{ active: pricing.isOffPeak }"
          >
            谷时 <small>5 折</small>
          </span>
          <span
            class="dev-ai-period-col is-peak"
            :class="{ active: pricing.isPeak }"
          >
            峰时 <small>标准价</small>
          </span>
        </div>
        <template v-for="model in DEEPSEEK_MODELS" :key="model.id">
          <div class="dev-ai-model-line">
            <strong>{{ model.name }}</strong>
            <span>{{ model.version }}</span>
          </div>
          <div
            v-for="row in DEEPSEEK_PRICE_ROWS"
            :key="`${model.id}-${row.id}`"
            class="dev-ai-price-row"
          >
            <span class="dev-ai-price-row__label">{{ row.label }}</span>
            <span
              class="dev-ai-price-cell is-valley font-tabular"
              :class="{ active: pricing.isOffPeak }"
            >
              {{ formatDeepseekPrice(model.prices[row.id].offPeak) }}
            </span>
            <span
              class="dev-ai-price-cell is-peak font-tabular"
              :class="{ active: pricing.isPeak }"
            >
              {{ formatDeepseekPrice(model.prices[row.id].peak) }}
            </span>
          </div>
        </template>
      </div>
      <p class="dev-ai-period__foot">
        峰时为北京时间周一至周五（不含中国法定节假日）9:00–12:00、14:00–18:00；其余时段以及周末、法定节假日全天为谷时。价格为官方公布价，更新于
        {{ DEEPSEEK_PRICING_UPDATED }}。
      </p>
    </div>

    <form class="dev-ai-key-row" @submit.prevent="handleSave">
      <label class="dev-ai-input">
        <span>DeepSeek API Key</span>
        <input
          v-model="keyInput"
          type="password"
          autocomplete="new-password"
          spellcheck="false"
          placeholder="sk-..."
          :disabled="busy || !tauriEnv"
        />
      </label>
      <div class="dev-ai-actions">
        <button
          type="submit"
          class="aura-button primary"
          :disabled="busy || !tauriEnv || !keyInput.trim()"
        >
          保存
        </button>
        <button
          v-if="state.keyConfigured"
          type="button"
          class="aura-button subtle"
          :disabled="busy || !tauriEnv"
          @click="handleClear"
        >
          清除
        </button>
      </div>
    </form>

    <p v-if="localError" class="dev-ai-message is-error">
      <AlertCircle :size="12" />
      {{ localError }}
    </p>
    <p v-if="notice" class="dev-ai-message is-ok">
      <CheckCircle2 :size="12" />
      {{ notice }}
    </p>

    <div class="dev-ai-hint">
      <ShieldCheck :size="13" />
      <span>
        Key 保存后不会再回显，也不会发送到 DeepSeek 官方接口之外的服务；也可通过环境变量
        <code>DEEPSEEK_API_KEY</code> 提供。悬停大岛右上角会显示
        <strong>DeepSeek ¥余额</strong>、当前 <strong>谷 / 峰</strong> 标记与高亮价格，点击可回到这里。
      </span>
    </div>
  </div>
</template>

<style scoped>
.dev-ai-card {
  margin-bottom: 14px;
  padding: 19px;
  border: 1px solid rgba(138, 167, 255, 0.16);
  border-radius: 16px;
  background:
    linear-gradient(150deg, rgba(138, 167, 255, 0.065), rgba(116, 240, 210, 0.018)),
    rgba(255, 255, 255, 0.012);
}

.dev-ai-title-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.dev-ai-title-row h3 {
  display: flex;
  align-items: center;
  gap: 6px;
  color: rgba(240, 242, 250, 0.86);
  font-size: 14.5px;
  font-weight: 600;
}

.dev-ai-title-row h3 svg {
  color: #9db2ff;
}

.dev-ai-title-row p {
  max-width: 560px;
  margin-top: 5px;
  color: rgba(219, 224, 243, 0.38);
  font-size: 12px;
  line-height: 1.55;
}

.dev-ai-tag {
  padding: 1px 6px;
  border: 1px solid rgba(138, 167, 255, 0.24);
  border-radius: 999px;
  color: rgba(180, 198, 255, 0.78);
  background: rgba(138, 167, 255, 0.1);
  font-size: 9px;
  font-weight: 500;
  letter-spacing: 0.02em;
}

.dev-ai-mini-note {
  flex: none;
  color: rgba(219, 225, 246, 0.28);
  font-size: 9.5px;
  letter-spacing: 0.12em;
}

.dev-ai-balance {
  display: flex;
  align-items: center;
  gap: 11px;
  margin-top: 14px;
  padding: 12px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.024);
}

.dev-ai-balance__icon {
  display: inline-flex;
  width: 36px;
  height: 36px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 10px;
  color: rgba(190, 207, 255, 0.78);
  background: rgba(138, 167, 255, 0.1);
}

.dev-ai-balance__copy {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 2px;
}

.dev-ai-balance__copy > span {
  color: rgba(218, 223, 242, 0.36);
  font-size: 10px;
  letter-spacing: 0.04em;
}

.dev-ai-balance__copy strong {
  color: rgba(242, 244, 252, 0.86);
  font-size: 17px;
  font-weight: 620;
  letter-spacing: -0.02em;
}

.dev-ai-balance__copy strong.is-error {
  color: rgba(255, 145, 168, 0.85);
  font-size: 13px;
}

.dev-ai-balance__copy p {
  color: rgba(206, 216, 240, 0.34);
  font-size: 10.5px;
  line-height: 1.5;
}

.dev-ai-refresh {
  display: inline-flex;
  width: 32px;
  height: 32px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(255, 255, 255, 0.07);
  border-radius: 9px;
  color: rgba(207, 220, 255, 0.48);
  background: rgba(255, 255, 255, 0.028);
  transition: all 0.16s ease;
}

.dev-ai-refresh:hover:not(:disabled) {
  color: rgba(240, 244, 255, 0.86);
  border-color: rgba(138, 167, 255, 0.24);
  background: rgba(138, 167, 255, 0.08);
}

.dev-ai-refresh:disabled {
  opacity: 0.45;
  cursor: default;
}

.dev-ai-key-row {
  display: flex;
  align-items: flex-end;
  gap: 9px;
  margin-top: 12px;
}

.dev-ai-period {
  margin-top: 12px;
  padding: 13px;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 12px;
  background: rgba(255, 255, 255, 0.018);
}

.dev-ai-period.is-valley {
  border-color: rgba(116, 240, 210, 0.18);
  background: linear-gradient(135deg, rgba(80, 220, 165, 0.07), rgba(255, 255, 255, 0.012));
}

.dev-ai-period.is-peak {
  border-color: rgba(255, 120, 145, 0.2);
  background: linear-gradient(135deg, rgba(255, 100, 130, 0.075), rgba(255, 255, 255, 0.012));
}

.dev-ai-period__top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}

.dev-ai-period__title {
  display: flex;
  min-width: 0;
  align-items: flex-start;
  gap: 10px;
}

.dev-ai-period__badge {
  display: inline-flex;
  flex: none;
  align-items: center;
  justify-content: center;
  padding: 4px 9px;
  border: 1px solid transparent;
  border-radius: 8px;
  font-size: 13px;
  font-weight: 700;
  letter-spacing: 0.02em;
  line-height: 1.2;
}

.dev-ai-period.is-valley .dev-ai-period__badge {
  color: #a5ffd9;
  border-color: rgba(116, 240, 210, 0.32);
  background: rgba(80, 220, 165, 0.15);
  box-shadow: 0 0 14px rgba(80, 220, 165, 0.16);
}

.dev-ai-period.is-peak .dev-ai-period__badge {
  color: #ffc0cc;
  border-color: rgba(255, 120, 145, 0.34);
  background: rgba(255, 100, 130, 0.15);
  box-shadow: 0 0 14px rgba(255, 100, 130, 0.16);
}

.dev-ai-period__title strong {
  color: rgba(242, 245, 255, 0.86);
  font-size: 12.5px;
  font-weight: 600;
}

.dev-ai-period__title p {
  margin-top: 3px;
  color: rgba(206, 216, 240, 0.38);
  font-size: 10.5px;
  line-height: 1.5;
}

.dev-ai-period.is-valley .dev-ai-period__title strong {
  color: #b5ffe2;
}

.dev-ai-period.is-peak .dev-ai-period__title strong {
  color: #ffd0d9;
}

.dev-ai-period__clock {
  flex: none;
  padding-top: 4px;
  color: rgba(206, 216, 240, 0.3);
  font-size: 9.5px;
}

.dev-ai-price-table {
  margin-top: 11px;
  padding: 9px 10px 8px;
  border: 1px solid rgba(255, 255, 255, 0.055);
  border-radius: 10px;
  background: rgba(6, 7, 12, 0.28);
}

.dev-ai-price-head,
.dev-ai-price-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 86px 86px;
  align-items: center;
  gap: 6px;
}

.dev-ai-price-head {
  padding-bottom: 7px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.055);
}

.dev-ai-price-head__label {
  color: rgba(206, 216, 240, 0.34);
  font-size: 9.5px;
  letter-spacing: 0.04em;
}

.dev-ai-period-col {
  display: inline-flex;
  align-items: baseline;
  justify-content: center;
  gap: 4px;
  padding: 3px 6px;
  border: 1px solid transparent;
  border-radius: 6px;
  font-size: 10.5px;
  font-weight: 600;
}

.dev-ai-period-col small {
  font-size: 7.5px;
  font-weight: 500;
  opacity: 0.68;
}

.dev-ai-period-col.is-valley {
  color: rgba(127, 229, 191, 0.48);
}

.dev-ai-period-col.is-valley.active {
  color: #a5ffd9;
  border-color: rgba(116, 240, 210, 0.3);
  background: rgba(80, 220, 165, 0.15);
  box-shadow: 0 0 12px rgba(80, 220, 165, 0.12);
}

.dev-ai-period-col.is-peak {
  color: rgba(255, 159, 179, 0.48);
}

.dev-ai-period-col.is-peak.active {
  color: #ffc0cc;
  border-color: rgba(255, 120, 145, 0.3);
  background: rgba(255, 100, 130, 0.15);
  box-shadow: 0 0 12px rgba(255, 100, 130, 0.12);
}

.dev-ai-model-line {
  display: flex;
  align-items: baseline;
  gap: 7px;
  padding: 8px 2px 3px;
}

.dev-ai-model-line strong {
  color: rgba(237, 241, 252, 0.8);
  font-size: 10.5px;
  font-weight: 600;
}

.dev-ai-model-line span {
  color: rgba(206, 216, 240, 0.28);
  font-size: 8px;
}

.dev-ai-price-row {
  padding: 3px 0;
}

.dev-ai-price-row__label {
  padding-left: 2px;
  color: rgba(206, 216, 240, 0.44);
  font-size: 9.5px;
}

.dev-ai-price-cell {
  justify-self: stretch;
  padding: 3px 4px;
  border: 1px solid transparent;
  border-radius: 6px;
  font-size: 10px;
  font-weight: 500;
  text-align: center;
  transition: all 0.18s ease;
}

.dev-ai-price-cell.is-valley {
  color: rgba(127, 229, 191, 0.42);
}

.dev-ai-price-cell.is-peak {
  color: rgba(255, 159, 179, 0.42);
}

.dev-ai-price-cell.is-valley.active {
  color: #a5ffd9;
  border-color: rgba(116, 240, 210, 0.26);
  background: rgba(80, 220, 165, 0.12);
  font-size: 13px;
  font-weight: 700;
  text-shadow: 0 0 12px rgba(116, 240, 210, 0.35);
}

.dev-ai-price-cell.is-peak.active {
  color: #ffc0cc;
  border-color: rgba(255, 120, 145, 0.28);
  background: rgba(255, 100, 130, 0.12);
  font-size: 13px;
  font-weight: 700;
  text-shadow: 0 0 12px rgba(255, 120, 145, 0.3);
}

.dev-ai-period__foot {
  margin-top: 9px;
  color: rgba(206, 216, 240, 0.28);
  font-size: 9px;
  line-height: 1.55;
}

.dev-ai-input {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 5px;
}

.dev-ai-input span {
  color: rgba(220, 225, 244, 0.42);
  font-size: 10.5px;
}

.dev-ai-input input {
  width: 100%;
  height: 34px;
  padding: 0 11px;
  border: 1px solid rgba(255, 255, 255, 0.09);
  border-radius: 9px;
  color: rgba(242, 245, 255, 0.9);
  background: rgba(7, 8, 14, 0.42);
  font-family: "Cascadia Code", Consolas, monospace;
  font-size: 12px;
  letter-spacing: 0.01em;
  outline: none;
  user-select: text;
  transition: border-color 0.16s ease, background-color 0.16s ease;
}

.dev-ai-input input::placeholder {
  color: rgba(218, 223, 242, 0.22);
}

.dev-ai-input input:focus {
  border-color: rgba(138, 167, 255, 0.45);
  background: rgba(7, 8, 14, 0.58);
}

.dev-ai-actions {
  display: flex;
  flex: none;
  gap: 7px;
}

.dev-ai-message {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin-top: 10px;
  font-size: 11px;
  line-height: 1.5;
}

.dev-ai-message.is-error {
  color: rgba(255, 166, 184, 0.82);
}

.dev-ai-message.is-ok {
  color: rgba(155, 240, 218, 0.82);
}

.dev-ai-hint {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  margin-top: 12px;
  padding: 11px 12px;
  border: 1px solid rgba(138, 167, 255, 0.09);
  border-radius: 10px;
  color: rgba(190, 208, 255, 0.46);
  background: rgba(138, 167, 255, 0.035);
  font-size: 10.5px;
  line-height: 1.55;
}

.dev-ai-hint svg {
  flex: none;
  margin-top: 1px;
}

.dev-ai-hint code {
  padding: 0 4px;
  border-radius: 4px;
  color: rgba(205, 219, 255, 0.72);
  background: rgba(138, 167, 255, 0.1);
  font-family: "Cascadia Code", Consolas, monospace;
  font-size: 10px;
}

.dev-ai-hint strong {
  color: rgba(226, 233, 255, 0.72);
  font-weight: 600;
}
</style>
