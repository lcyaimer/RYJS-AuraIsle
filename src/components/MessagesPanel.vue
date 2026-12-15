<script setup>
import { computed, nextTick, onMounted, ref, watch } from "vue";
import {
  BellRing,
  Check,
  CheckCheck,
  ChevronRight,
  Clock3,
  Copy,
  Image as ImageIcon,
  Loader2,
  MessageSquareText,
  RefreshCw,
  Sparkles,
  Video,
  Zap,
} from "lucide-vue-next";
import AuraMark from "./AuraMark.vue";
import {
  feedState,
  isRead,
  markAllRead,
  markRead,
  refreshFeedNow,
  simulateIncoming,
  unreadCount,
} from "../composables/useFeed";
import { useClock } from "../composables/useClock";
import { settings } from "../composables/useSettings";
import { playCopyTick } from "../composables/useSound";
import {
  copyText,
  expiryInfo,
  formatCountdown,
  timeAgo,
} from "../lib/utils";

const props = defineProps({
  initialMessageId: { type: String, default: "" },
});

const clock = useClock();
const filter = ref("all");
const selectedId = ref("");
const copiedKey = ref("");
const heroFailed = ref(false);
const detailRef = ref(null);
let copyTimer = null;

const filters = [
  { id: "all", label: "全部" },
  { id: "urgent", label: "紧急" },
  { id: "limited", label: "限时" },
];

const filteredItems = computed(() => {
  if (filter.value === "urgent") {
    return feedState.items.filter((item) => item.urgent);
  }
  if (filter.value === "limited") {
    return feedState.items.filter((item) => item.timeLimited);
  }
  return feedState.items;
});

const selectedItem = computed(
  () => feedState.items.find((item) => item.id === selectedId.value) || null,
);

const selectedTypeIcon = computed(() => {
  if (!selectedItem.value) return BellRing;
  if (selectedItem.value.type === "video") return Video;
  if (selectedItem.value.type === "image") return ImageIcon;
  return MessageSquareText;
});

const selectedExpiry = computed(() =>
  selectedItem.value ? expiryInfo(selectedItem.value.expiresAt, clock.value) : null,
);

const syncLabel = computed(() => {
  if (feedState.loading) return "正在同步";
  if (feedState.nextPollAt) return `下次同步 ${formatCountdown(feedState.nextPollAt, clock.value.getTime())}`;
  return "等待同步";
});

const selectedCopyAvailable = computed(() => (selectedItem.value?.copy?.length || 0) > 0);

function rowIcon(item) {
  if (item.type === "video") return Video;
  if (item.type === "image") return ImageIcon;
  return MessageSquareText;
}

function selectItem(item, options = {}) {
  if (!item) return;
  selectedId.value = item.id;
  markRead(item.id);
  copiedKey.value = "";
  heroFailed.value = false;
  if (!options.keepScroll) {
    nextTick(() => {
      detailRef.value?.scrollTo({ top: 0, behavior: "smooth" });
    });
  }
}

function ensureSelection() {
  if (!selectedId.value) return;
  if (!filteredItems.value.some((item) => item.id === selectedId.value)) {
    selectedId.value = "";
  }
}

function changeFilter(nextFilter) {
  filter.value = nextFilter;
  ensureSelection();
}

async function handleRefresh() {
  const result = await refreshFeedNow();
  if (!result?.ok && feedState.error) {
    /* error surface is rendered below */
  }
}

function handleSimulate(kind) {
  simulateIncoming(kind);
}

function markAllAsRead() {
  markAllRead();
}

async function copyValue(value, key, label) {
  const ok = await copyText(value);
  if (!ok) return;
  copiedKey.value = key;
  playCopyTick();
  if (label) markRead(selectedItem.value?.id);
  if (copyTimer) clearTimeout(copyTimer);
  copyTimer = setTimeout(() => {
    copiedKey.value = "";
  }, 1600);
}

async function copyFullText() {
  if (!selectedItem.value) return;
  const item = selectedItem.value;
  const text = [
    item.title,
    "",
    item.summary,
    "",
    item.content,
    item.copy?.length ? `\n${item.copy.map((entry) => `${entry.label}: ${entry.value}`).join("\n")}` : "",
  ]
    .filter((part, index, list) => part !== "" || (index > 0 && list[index - 1] !== ""))
    .join("\n")
    .trim();
  await copyValue(text, "__full__");
}

watch(
  () => filteredItems.value.map((item) => item.id).join(","),
  () => ensureSelection(),
);

watch(
  () => feedState.items.length,
  () => ensureSelection(),
);

onMounted(() => {
  if (props.initialMessageId && feedState.items.some((item) => item.id === props.initialMessageId)) {
    filter.value = "all";
    selectItem(feedState.items.find((item) => item.id === props.initialMessageId), {
      keepScroll: true,
    });
  } else {
    ensureSelection();
  }
});
</script>

<template>
  <div class="messages-panel">
    <aside class="msg-sidebar">
      <div class="msg-side-head">
        <div class="flex items-center justify-between">
          <div class="flex items-baseline gap-2">
            <span class="eyebrow">INBOX</span>
            <span class="font-tabular text-[11px] text-white/35">{{ feedState.items.length }} 条</span>
          </div>
          <button
            type="button"
            class="aura-icon-btn"
            :title="unreadCount ? `全部标为已读（${unreadCount}）` : '没有未读消息'"
            :disabled="!unreadCount"
            @click="markAllAsRead"
          >
            <CheckCheck :size="16" :stroke-width="1.8" />
          </button>
        </div>

        <div class="filter-row">
          <button
            v-for="entry in filters"
            :key="entry.id"
            type="button"
            class="filter-pill"
            :class="{ active: filter === entry.id }"
            @click="changeFilter(entry.id)"
          >
            {{ entry.label }}
            <span v-if="entry.id === 'all' && unreadCount" class="filter-dot" />
          </button>
        </div>
      </div>

      <div class="msg-list aura-scroll">
        <button
          v-for="item in filteredItems"
          :key="item.id"
          type="button"
          class="msg-row"
          :class="{
            selected: selectedId === item.id,
            unread: !isRead(item.id),
            urgent: item.urgent,
          }"
          @click="selectItem(item)"
        >
          <span class="msg-row__icon">
            <component :is="rowIcon(item)" :size="15" :stroke-width="1.7" />
            <i v-if="!isRead(item.id)" />
          </span>
          <span class="msg-row__content">
            <span class="msg-row__top">
              <span class="msg-row__title">{{ item.title }}</span>
              <span class="msg-row__time">{{ timeAgo(item.publishedAt, clock) }}</span>
            </span>
            <span class="msg-row__summary">{{ item.summary }}</span>
            <span class="msg-row__tags">
              <span v-if="item.urgent" class="minimal-tag urgent">紧急</span>
              <span v-if="item.timeLimited" class="minimal-tag limited">限时</span>
              <span class="msg-row__source">{{ item.source }}</span>
            </span>
          </span>
          <ChevronRight :size="15" class="msg-row__chevron" />
        </button>

        <div v-if="!filteredItems.length" class="msg-empty">
          <span class="msg-empty__orb"><AuraMark :size="24" :active="false" /></span>
          <p>这里很安静</p>
          <span>没有符合条件的信息</span>
        </div>
      </div>

      <div class="msg-side-foot">
        <div class="sync-row">
          <span class="sync-state">
            <span class="sync-dot" :class="{ active: feedState.loading }" />
            {{ syncLabel }}
          </span>
          <button
            type="button"
            class="aura-icon-btn"
            title="立即刷新"
            :disabled="feedState.loading"
            @click="handleRefresh"
          >
            <Loader2 v-if="feedState.loading" :size="15" class="animate-spin-slow" />
            <RefreshCw v-else :size="15" :stroke-width="1.8" />
          </button>
        </div>
        <div v-if="settings.feedMode === 'mock'" class="demo-row">
          <span class="eyebrow">DEMO PUSH</span>
          <span class="flex gap-1">
            <button
              type="button"
              class="mini-action urgent"
              title="模拟一条紧急 / 限时消息"
              @click="handleSimulate('urgent')"
            >
              <Zap :size="11" />
            </button>
            <button
              type="button"
              class="mini-action"
              title="模拟一条普通消息"
              @click="handleSimulate('normal')"
            >
              <Sparkles :size="11" />
            </button>
          </span>
        </div>
        <p v-if="feedState.error" class="sync-error">{{ feedState.error }}</p>
      </div>
    </aside>

    <section ref="detailRef" class="msg-detail aura-scroll">
      <template v-if="selectedItem">
        <div class="detail-topline">
          <span class="detail-source">
            <component :is="selectedTypeIcon" :size="13" />
            {{ selectedItem.source }}
          </span>
          <span class="detail-timestamp">{{ timeAgo(selectedItem.publishedAt, clock) }}</span>
        </div>

        <div class="detail-title-row">
          <h2>{{ selectedItem.title }}</h2>
          <div class="detail-actions">
            <button
              type="button"
              class="aura-icon-btn"
              title="复制全文"
              @click="copyFullText"
            >
              <Check v-if="copiedKey === '__full__'" :size="16" />
              <Copy v-else :size="16" :stroke-width="1.8" />
            </button>
          </div>
        </div>

        <div class="detail-tags">
          <span v-if="selectedItem.urgent" class="aura-tag urgent">
            <Zap :size="8" fill="currentColor" /> 紧急
          </span>
          <span v-if="selectedItem.timeLimited" class="aura-tag limited">
            <Clock3 :size="9" /> {{ selectedExpiry?.label || "限时" }}
          </span>
          <span class="aura-tag">
            {{
              selectedItem.type === "video"
                ? "视频"
                : selectedItem.type === "image"
                  ? "图文"
                  : "文本"
            }}
          </span>
          <span v-if="selectedItem.copy?.length" class="aura-tag cool">
            <Copy :size="8" /> 含可复制内容
          </span>
        </div>

        <div v-if="selectedCopyAvailable" class="copy-section copy-section--top">
          <div class="section-label">
            <span>可复制内容</span>
            <span class="section-hint">点击卡片即可复制</span>
          </div>
          <button
            v-for="(entry, index) in selectedItem.copy"
            :key="`${entry.value}-${index}`"
            type="button"
            class="copy-card"
            @click="copyValue(entry.value, `${index}-${entry.value}`, entry.label)"
          >
            <span class="copy-card__icon">
              <Check v-if="copiedKey === `${index}-${entry.value}`" :size="16" />
              <Copy v-else :size="16" :stroke-width="1.8" />
            </span>
            <span class="copy-card__body">
              <span class="copy-card__label">{{ entry.label }}</span>
              <span class="copy-card__value code-text">{{ entry.value }}</span>
            </span>
            <span class="copy-card__action">
              {{ copiedKey === `${index}-${entry.value}` ? "已复制" : "复制" }}
            </span>
          </button>
        </div>

        <div v-if="selectedItem.type === 'video'" class="detail-media">
          <video
            v-if="selectedItem.video?.url"
            :key="selectedItem.id"
            :src="selectedItem.video.url"
            :poster="selectedItem.video.poster"
            controls
            playsinline
            class="detail-video"
          />
          <div v-else-if="selectedItem.video?.poster" class="detail-media-fallback">
            <img :src="selectedItem.video.poster" alt="" />
            <span>视频暂不可用</span>
          </div>
        </div>
        <div
          v-else-if="selectedItem.images?.length && !heroFailed"
          class="detail-media detail-media--image"
        >
          <img
            :src="selectedItem.images[0]"
            alt=""
            draggable="false"
            @error="heroFailed = true"
          />
          <span class="detail-media__caption">AURA VISUAL · {{ selectedItem.source }}</span>
        </div>

        <div v-if="selectedItem.images?.length > 1" class="detail-thumbs">
          <div v-for="image in selectedItem.images.slice(1, 4)" :key="image" class="detail-thumb">
            <img :src="image" alt="" />
          </div>
        </div>

        <p v-if="selectedItem.summary" class="detail-lead">{{ selectedItem.summary }}</p>

        <div class="detail-content selectable">{{ selectedItem.content || selectedItem.summary }}</div>

        <div v-if="!selectedCopyAvailable" class="copy-section">
          <div class="section-label">
            <span>文本操作</span>
            <span class="section-hint">正文支持划词复制</span>
          </div>
          <button type="button" class="inline-copy" @click="copyFullText">
            <Check v-if="copiedKey === '__full__'" :size="15" />
            <Copy v-else :size="15" />
            {{ copiedKey === "__full__" ? "已复制全文" : "复制全文" }}
          </button>
        </div>

        <div class="detail-footer">
          <span>{{ selectedItem.source }}</span>
          <span>·</span>
          <span>{{ new Date(selectedItem.publishedAt).toLocaleString("zh-CN", { hour12: false }) }}</span>
          <span v-if="selectedItem.simulated" class="detail-demo">演示消息</span>
        </div>
      </template>

      <div v-else class="detail-empty">
        <div class="detail-empty__halo">
          <AuraMark :size="36" :active="false" />
        </div>
        <h3>选择一条消息</h3>
        <p>来自 Aura 的信息会在这里安静地等你。</p>
      </div>
    </section>
  </div>
</template>

<style scoped>
.messages-panel {
  display: flex;
  width: 100%;
  height: 100%;
  flex-direction: row;
  overflow: hidden;
}

.msg-sidebar {
  display: flex;
  width: 360px;
  min-height: 0;
  flex: none;
  flex-direction: column;
  border-right: 1px solid rgba(255, 255, 255, 0.06);
  animation: msg-list-in 0.24s cubic-bezier(0.22, 1, 0.36, 1) both;
}

.msg-side-head {
  padding: 12px 12px 8px;
}

@keyframes msg-list-in {
  from {
    opacity: 0;
    transform: translateX(-7px);
  }
  to {
    opacity: 1;
    transform: translateX(0);
  }
}

.filter-row {
  display: flex;
  gap: 4px;
  margin-top: 11px;
}

.filter-pill {
  position: relative;
  display: inline-flex;
  height: 26px;
  align-items: center;
  gap: 4px;
  padding: 0 10px;
  border: 1px solid transparent;
  border-radius: 7px;
  color: rgba(226, 230, 246, 0.4);
  font-size: 10.5px;
  font-weight: 500;
  transition: all 0.16s ease;
}

.filter-pill:hover {
  color: rgba(244, 245, 250, 0.72);
  background: rgba(255, 255, 255, 0.04);
}

.filter-pill.active {
  color: rgba(245, 246, 255, 0.9);
  border-color: rgba(255, 255, 255, 0.07);
  background: rgba(255, 255, 255, 0.065);
}

.filter-dot {
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: #ff93ad;
}

.msg-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 1px 8px 8px;
}

.msg-row {
  position: relative;
  display: flex;
  width: 100%;
  align-items: flex-start;
  gap: 10px;
  margin-bottom: 3px;
  padding: 11px 9px;
  border: 1px solid transparent;
  border-radius: 12px;
  text-align: left;
  transition:
    background 0.16s ease,
    border-color 0.16s ease;
}

.msg-row:hover {
  background: rgba(255, 255, 255, 0.038);
}

.msg-row.selected {
  border-color: rgba(255, 255, 255, 0.075);
  background:
    linear-gradient(135deg, rgba(138, 167, 255, 0.09), rgba(255, 255, 255, 0.026));
}

.msg-row.selected::before {
  content: "";
  position: absolute;
  left: 0;
  top: 13px;
  bottom: 13px;
  width: 2px;
  border-radius: 99px;
  background: linear-gradient(180deg, #a9c2ff, #74f0d2);
}

.msg-row__icon {
  position: relative;
  display: inline-flex;
  width: 28px;
  height: 28px;
  flex: none;
  align-items: center;
  justify-content: center;
  margin-top: 1px;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 8px;
  color: rgba(203, 216, 255, 0.46);
  background: rgba(255, 255, 255, 0.032);
}

.msg-row.urgent .msg-row__icon {
  color: rgba(255, 171, 191, 0.75);
  border-color: rgba(255, 118, 148, 0.14);
  background: rgba(255, 90, 120, 0.075);
}

.msg-row__icon i {
  position: absolute;
  right: -2px;
  top: -2px;
  width: 5px;
  height: 5px;
  border: 1px solid #0d0d14;
  border-radius: 50%;
  background: #9fb8ff;
}

.msg-row.urgent .msg-row__icon i {
  background: #ff89a4;
}

.msg-row__content {
  min-width: 0;
  flex: 1;
}

.msg-row__top {
  display: flex;
  align-items: baseline;
  gap: 5px;
}

.msg-row__title {
  overflow: hidden;
  flex: 1;
  color: rgba(234, 236, 246, 0.7);
  font-size: 12.5px;
  font-weight: 500;
  line-height: 1.38;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.msg-row.unread .msg-row__title {
  color: rgba(248, 249, 255, 0.94);
}

.msg-row__time {
  flex: none;
  color: rgba(222, 226, 244, 0.24);
  font-size: 8.5px;
}

.msg-row__summary {
  display: -webkit-box;
  overflow: hidden;
  margin-top: 4px;
  color: rgba(218, 223, 242, 0.38);
  font-size: 10px;
  line-height: 1.45;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 1;
}

.msg-row__tags {
  display: flex;
  align-items: center;
  margin-top: 6px;
  gap: 5px;
  overflow: hidden;
  white-space: nowrap;
}

.minimal-tag {
  padding: 0 4px;
  border-radius: 3px;
  font-size: 8px;
  line-height: 1.5;
}

.minimal-tag.urgent {
  color: #ffafc0;
  background: rgba(255, 93, 124, 0.12);
}

.minimal-tag.limited {
  color: #ffd89b;
  background: rgba(255, 190, 94, 0.1);
}

.msg-row__source {
  overflow: hidden;
  color: rgba(219, 224, 242, 0.28);
  font-size: 8px;
  text-overflow: ellipsis;
}

.msg-row__chevron {
  margin-top: 7px;
  flex: none;
  color: rgba(255, 255, 255, 0.12);
}

.msg-row.selected .msg-row__chevron {
  color: rgba(200, 214, 255, 0.42);
}

.msg-empty {
  display: flex;
  height: 100%;
  min-height: 160px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  color: rgba(226, 230, 248, 0.32);
  font-size: 11px;
  text-align: center;
}

.msg-empty__orb {
  display: flex;
  margin-bottom: 5px;
  opacity: 0.42;
}

.msg-empty p {
  color: rgba(236, 238, 250, 0.52);
  font-size: 12px;
}

.msg-side-foot {
  padding: 8px 12px 11px;
  border-top: 1px solid rgba(255, 255, 255, 0.05);
}

.sync-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  color: rgba(220, 225, 244, 0.36);
  font-size: 9.5px;
}

.sync-state {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.sync-dot {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: rgba(116, 240, 210, 0.5);
}

.sync-dot.active {
  background: #74f0d2;
  box-shadow: 0 0 6px rgba(116, 240, 210, 0.8);
  animation: soft-breathe 1.4s ease-in-out infinite;
}

.demo-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-top: 7px;
  padding-top: 7px;
  border-top: 1px solid rgba(255, 255, 255, 0.04);
}

.mini-action {
  display: inline-flex;
  width: 25px;
  height: 23px;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 6px;
  color: rgba(215, 224, 248, 0.4);
  background: rgba(255, 255, 255, 0.03);
  transition: all 0.16s ease;
}

.mini-action:hover {
  color: rgba(255, 255, 255, 0.85);
  background: rgba(255, 255, 255, 0.07);
}

.mini-action.urgent:hover {
  color: #ffc3d0;
  background: rgba(255, 95, 128, 0.1);
}

.sync-error {
  overflow: hidden;
  margin-top: 6px;
  color: rgba(255, 137, 160, 0.75);
  font-size: 9px;
  line-height: 1.35;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.msg-detail {
  width: auto;
  min-width: 0;
  flex: 1;
  overflow-y: auto;
  padding: 20px 26px 28px;
  animation: msg-detail-in 0.28s cubic-bezier(0.22, 1, 0.36, 1) both;
}

@keyframes msg-detail-in {
  from {
    opacity: 0;
    transform: translateX(9px);
  }
  to {
    opacity: 1;
    transform: translateX(0);
  }
}

.detail-topline {
  display: flex;
  align-items: center;
  gap: 7px;
  color: rgba(221, 226, 244, 0.36);
  font-size: 10px;
}

.detail-back {
  width: 26px;
  height: 26px;
  margin-left: -4px;
}

.detail-source {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  letter-spacing: 0.02em;
}

.detail-timestamp {
  flex: none;
  margin-left: auto;
}

.detail-title-row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  margin-top: 7px;
}

.detail-title-row h2 {
  min-width: 0;
  flex: 1;
  color: #f7f8fd;
  font-size: 18px;
  font-weight: 580;
  letter-spacing: -0.03em;
  line-height: 1.34;
  user-select: text;
}

.detail-title-row .aura-icon-btn {
  width: 28px;
  height: 28px;
  flex: none;
  margin-top: 1px;
}

.detail-tags {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  margin-top: 11px;
}

.detail-media {
  position: relative;
  overflow: hidden;
  width: 100%;
  margin-top: 14px;
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 13px;
  background: #08080d;
}

.detail-media--image {
  aspect-ratio: 16 / 9;
}

.detail-media--image img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.detail-video {
  display: block;
  width: 100%;
  max-height: 230px;
  aspect-ratio: 16 / 9;
  background: #000;
}

.detail-media__caption {
  position: absolute;
  left: 12px;
  bottom: 10px;
  padding: 3px 6px;
  border-radius: 4px;
  color: rgba(255, 255, 255, 0.5);
  background: rgba(0, 0, 0, 0.22);
  font-size: 6.5px;
  letter-spacing: 0.15em;
  backdrop-filter: blur(6px);
}

.detail-media-fallback {
  display: flex;
  min-height: 150px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  color: rgba(255, 255, 255, 0.4);
  font-size: 9px;
}

.detail-media-fallback img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.detail-thumbs {
  display: flex;
  gap: 6px;
  margin-top: 7px;
}

.detail-thumb {
  width: 56px;
  height: 38px;
  overflow: hidden;
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 6px;
}

.detail-thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.detail-lead {
  margin-top: 14px;
  color: rgba(225, 230, 247, 0.67);
  font-size: 11.5px;
  font-weight: 400;
  line-height: 1.7;
  letter-spacing: 0.005em;
  user-select: text;
}

.detail-content {
  margin-top: 11px;
  color: rgba(216, 222, 241, 0.55);
  font-size: 11.5px;
  line-height: 1.8;
  white-space: pre-wrap;
  word-break: break-word;
}

.detail-content::selection,
.detail-lead::selection,
.detail-title-row h2::selection {
  color: #07100e;
  background: rgba(116, 240, 210, 0.85);
}

.copy-section {
  margin-top: 18px;
  padding-top: 15px;
  border-top: 1px solid rgba(255, 255, 255, 0.055);
}

.copy-section--top {
  margin-top: 14px;
  padding-top: 0;
  border-top: none;
}

.section-label {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  margin-bottom: 9px;
  color: rgba(231, 234, 248, 0.56);
  font-size: 10.5px;
  font-weight: 500;
  letter-spacing: 0.05em;
}

.section-hint {
  color: rgba(222, 226, 244, 0.28);
  font-size: 8.5px;
  font-weight: 400;
  letter-spacing: 0;
}

.copy-card {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 11px;
  margin-bottom: 7px;
  padding: 10px 11px;
  border: 1px solid rgba(255, 255, 255, 0.065);
  border-radius: 10px;
  background: rgba(255, 255, 255, 0.027);
  text-align: left;
  transition: all 0.16s ease;
}

.copy-card:hover {
  border-color: rgba(138, 167, 255, 0.2);
  background: rgba(138, 167, 255, 0.055);
}

.copy-card__icon {
  display: inline-flex;
  width: 28px;
  height: 28px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 7px;
  color: rgba(205, 220, 255, 0.63);
  background: rgba(138, 167, 255, 0.08);
}

.copy-card__body {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 2px;
}

.copy-card__label {
  color: rgba(219, 224, 244, 0.36);
  font-size: 9px;
}

.copy-card__value {
  overflow: hidden;
  color: rgba(240, 245, 255, 0.84);
  font-size: 12.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.copy-card__action {
  flex: none;
  color: rgba(191, 208, 255, 0.58);
  font-size: 9.5px;
}

.inline-copy {
  display: inline-flex;
  height: 30px;
  align-items: center;
  gap: 6px;
  padding: 0 11px;
  border: 1px solid rgba(255, 255, 255, 0.07);
  border-radius: 8px;
  color: rgba(228, 233, 250, 0.55);
  background: rgba(255, 255, 255, 0.032);
  font-size: 10px;
  transition: all 0.16s ease;
}

.inline-copy:hover {
  color: rgba(255, 255, 255, 0.85);
  background: rgba(255, 255, 255, 0.06);
}

.detail-footer {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  margin-top: 24px;
  padding-top: 15px;
  border-top: 1px solid rgba(255, 255, 255, 0.05);
  color: rgba(219, 224, 242, 0.27);
  font-size: 8.5px;
}

.detail-demo {
  padding: 1px 5px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 3px;
}

.detail-empty {
  display: flex;
  height: 100%;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  text-align: center;
}

.detail-empty__halo {
  display: flex;
  width: 68px;
  height: 68px;
  align-items: center;
  justify-content: center;
  margin-bottom: 14px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 50%;
  background: radial-gradient(circle at 50% 40%, rgba(138, 167, 255, 0.12), transparent 60%);
}

.detail-empty h3 {
  color: rgba(238, 241, 250, 0.58);
  font-size: 14px;
  font-weight: 500;
}

.detail-empty p {
  margin-top: 5px;
  color: rgba(221, 225, 244, 0.3);
  font-size: 10px;
}

/* Readability on the wide, standalone messages window. */
.msg-side-head {
  padding: 18px 16px 10px;
}

.filter-row {
  gap: 6px;
  margin-top: 13px;
}

.filter-pill {
  height: 31px;
  gap: 5px;
  padding: 0 12px;
  font-size: 12px;
}

.filter-dot {
  width: 4px;
  height: 4px;
}

.msg-list {
  padding: 2px 10px 10px;
}

.msg-row {
  gap: 12px;
  margin-bottom: 4px;
  padding: 14px 11px;
  border-radius: 13px;
}

.msg-row__icon {
  width: 34px;
  height: 34px;
  border-radius: 9px;
}

.msg-row__title {
  font-size: 14px;
}

.msg-row__time {
  font-size: 10.5px;
}

.msg-row__summary {
  margin-top: 5px;
  font-size: 12px;
}

.msg-row__tags {
  margin-top: 7px;
  gap: 6px;
}

.minimal-tag {
  padding: 0 5px;
  font-size: 9.5px;
}

.msg-row__source {
  font-size: 10px;
}

.msg-row__chevron {
  margin-top: 8px;
}

.msg-empty {
  font-size: 12.5px;
}

.msg-empty p {
  font-size: 14px;
}

.msg-side-foot {
  padding: 12px 16px 15px;
}

.sync-row {
  font-size: 11.5px;
}

.sync-error {
  font-size: 11px;
}

.mini-action {
  width: 28px;
  height: 26px;
}

.detail-topline {
  gap: 8px;
  font-size: 12px;
}

.detail-title-row {
  gap: 12px;
  margin-top: 10px;
}

.detail-title-row h2 {
  font-size: 24px;
  line-height: 1.36;
}

.detail-title-row .aura-icon-btn {
  width: 32px;
  height: 32px;
}

.detail-tags {
  gap: 6px;
  margin-top: 14px;
}

.detail-media {
  margin-top: 18px;
  border-radius: 16px;
}

.detail-video {
  max-height: 320px;
}

.detail-media__caption {
  padding: 4px 8px;
  font-size: 9px;
}

.detail-media-fallback {
  font-size: 11px;
}

.detail-lead {
  margin-top: 18px;
  font-size: 14px;
  line-height: 1.75;
}

.detail-content {
  margin-top: 13px;
  font-size: 14px;
  line-height: 1.85;
}

.copy-section {
  margin-top: 22px;
  padding-top: 18px;
}

.section-label {
  margin-bottom: 11px;
  font-size: 12.5px;
}

.section-hint {
  font-size: 10.5px;
}

.copy-card {
  gap: 13px;
  margin-bottom: 9px;
  padding: 12px 13px;
  border-radius: 11px;
}

.copy-card__icon {
  width: 32px;
  height: 32px;
  border-radius: 8px;
}

.copy-card__label {
  font-size: 10.5px;
}

.copy-card__value {
  font-size: 14px;
}

.copy-card__action {
  font-size: 11.5px;
}

.inline-copy {
  height: 34px;
  padding: 0 13px;
  font-size: 12px;
}

.detail-footer {
  gap: 6px;
  margin-top: 28px;
  padding-top: 18px;
  font-size: 10px;
}

.detail-empty h3 {
  font-size: 18px;
}

.detail-empty p {
  font-size: 12.5px;
}
</style>
