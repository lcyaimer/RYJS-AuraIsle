import { reactive } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";

// Only imported by developer-build components. The balance endpoint is a
// network call, so successful results are cached for a minute and failures
// are retried after 15 seconds. The API key itself stays in Rust / DPAPI.
const CACHE_TTL_MS = 60_000;
const ERROR_RETRY_MS = 15_000;

const state = reactive({
  keyConfigured: null,
  loading: false,
  saving: false,
  balance: null,
  error: "",
  updatedAt: 0,
});

let inflight = null;
let lastAttemptAt = 0;

export function useDevDeepseekBalance() {
  return state;
}

function errorText(error) {
  if (typeof error === "string" && error) return error;
  if (error?.message) return String(error.message);
  return "查询 DeepSeek 余额失败";
}

export function currencyPrefix(currency) {
  const code = String(currency || "CNY").trim().toUpperCase();
  if (code === "CNY" || code === "RMB") return "¥";
  if (code === "USD") return "$";
  return code ? `${code} ` : "¥";
}

export function formatDeepseekMoney(value, currency) {
  const amount = Number(value);
  const safe = Number.isFinite(amount) ? amount : 0;
  return `${currencyPrefix(currency)}${safe.toFixed(2)}`;
}

export function formatDeepseekBalance(balance) {
  if (!balance) return "--";
  return formatDeepseekMoney(balance.totalBalance, balance.currency);
}

export async function ensureDeepseekBalance({ force = false } = {}) {
  if (!isTauri()) {
    state.keyConfigured = false;
    return;
  }
  if (inflight) return inflight;
  inflight = (async () => {
    try {
      let status;
      try {
        status = await invoke("get_deepseek_key_status");
      } catch (error) {
        state.keyConfigured = false;
        state.balance = null;
        state.error = errorText(error);
        return;
      }
      const configured = Boolean(status?.configured);
      if (!configured) {
        state.keyConfigured = false;
        state.balance = null;
        state.error = "";
        state.updatedAt = 0;
        return;
      }
      const keyChanged = state.keyConfigured !== true;
      state.keyConfigured = true;
      const ttl = state.error ? ERROR_RETRY_MS : CACHE_TTL_MS;
      if (!force && !keyChanged && Date.now() - lastAttemptAt < ttl) {
        return;
      }
      state.loading = true;
      try {
        const balance = await invoke("get_deepseek_balance");
        state.balance = balance;
        state.error = "";
        state.updatedAt = Date.now();
      } catch (error) {
        state.balance = null;
        state.error = errorText(error);
      } finally {
        state.loading = false;
        lastAttemptAt = Date.now();
      }
    } finally {
      inflight = null;
    }
  })();
  return inflight;
}

export async function refreshDeepseekBalance() {
  return ensureDeepseekBalance({ force: true });
}

export async function saveDeepseekKey(key) {
  if (!isTauri()) {
    throw new Error("仅桌面版可配置 DeepSeek API Key");
  }
  state.saving = true;
  try {
    const status = await invoke("save_deepseek_api_key", { key });
    state.keyConfigured = Boolean(status?.configured);
    lastAttemptAt = 0;
    await ensureDeepseekBalance({ force: true });
    return status;
  } finally {
    state.saving = false;
  }
}
