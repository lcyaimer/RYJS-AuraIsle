<script setup>
import { computed, ref, watch } from "vue";
import {
  Check,
  Clock3,
  Copy,
  Eye,
  Image as ImageIcon,
  MessageSquareText,
  Play,
  Video,
  X,
  Zap,
} from "lucide-vue-next";
import { useClock } from "../composables/useClock";
import { playCopyTick } from "../composables/useSound";
import { copyText, expiryInfo, timeAgo } from "../lib/utils";

const props = defineProps({
  notice: { type: Object, required: true },
  pendingCount: { type: Number, default: 0 },
});

const emit = defineEmits(["view", "close", "copied"]);

const clock = useClock();
const copied = ref(false);
const thumbFailed = ref(false);
let copyTimer = null;

watch(
  () => props.notice?.id,
  () => {
    copied.value = false;
    thumbFailed.value = false;
    if (copyTimer) clearTimeout(copyTimer);
  },
);

const expiry = computed(() => expiryInfo(props.notice.expiresAt, clock.value));
const primaryCopy = computed(() => props.notice.copy?.[0] || null);
const isUrgent = computed(() => Boolean(props.notice.urgent));
const isVideo = computed(() => props.notice.type === "video");
const hasThumb = computed(
  () => Boolean(props.notice.thumb) && !thumbFailed.value,
);
const fallbackIcon = computed(() =>
  props.notice.type === "video"
    ? Video
    : props.notice.type === "image"
      ? ImageIcon
      : MessageSquareText,
);

function handleCopy() {
  if (!primaryCopy.value) return;
  copyText(primaryCopy.value.value).then((ok) => {
    if (!ok) return;
    copied.value = true;
    playCopyTick();
    emit("copied", primaryCopy.value);
    if (copyTimer) clearTimeout(copyTimer);
    copyTimer = setTimeout(() => {
      copied.value = false;
    }, 1600);
  });
}
</script>

<template>
  <div
    class="island-view notice-view"
    :class="{ 'is-urgent': isUrgent }"
    @click="$emit('view')"
  >
    <div class="notice-thumb">
      <img
        v-if="hasThumb"
        :src="notice.thumb"
        alt=""
        draggable="false"
        @error="thumbFailed = true"
      />
      <div v-else class="notice-thumb__fallback">
        <component :is="fallbackIcon" :size="22" :stroke-width="1.4" />
      </div>
      <span class="notice-thumb__shade" />
      <span v-if="isVideo" class="notice-thumb__play">
        <Play :size="11" fill="currentColor" />
      </span>
      <span v-if="isUrgent" class="notice-thumb__urgent">
        <Zap :size="8" fill="currentColor" />
      </span>
    </div>

    <div class="notice-body">
      <div class="notice-meta">
        <span v-if="isUrgent" class="aura-tag urgent">
          <Zap :size="8" fill="currentColor" />
          紧急
        </span>
        <span v-if="notice.timeLimited" class="aura-tag limited">
          <Clock3 :size="9" />
          {{ expiry.label || "限时" }}
        </span>
        <span class="notice-source">{{ notice.source }}</span>
        <span class="notice-time">{{ timeAgo(notice.publishedAt, clock) }}</span>
      </div>

      <h3 class="notice-title">{{ notice.title }}</h3>
      <p class="notice-summary">{{ notice.summary }}</p>

      <div v-if="primaryCopy" class="copy-preview">
        <span class="copy-preview__label">{{ primaryCopy.label }}</span>
        <span class="copy-preview__value code-text">{{ primaryCopy.value }}</span>
        <span class="copy-preview__hint">点击右侧复制</span>
      </div>
    </div>

    <div class="notice-actions" @click.stop>
      <button
        v-if="primaryCopy"
        type="button"
        class="copy-action"
        :class="{ copied }"
        :title="copied ? '已复制' : `复制${primaryCopy.label}`"
        @click="handleCopy"
      >
        <Check v-if="copied" :size="13" :stroke-width="2.2" />
        <Copy v-else :size="13" :stroke-width="1.9" />
        <span>{{ copied ? "已复制" : "复制" }}</span>
      </button>
      <div class="notice-icon-row">
        <button
          type="button"
          class="aura-icon-btn view-action"
          :title="pendingCount ? `查看完整信息（还有 ${pendingCount} 条待查看）` : '查看完整信息'"
          @click="$emit('view')"
        >
          <Eye :size="15" :stroke-width="1.75" />
          <span v-if="pendingCount" class="queue-badge font-tabular">{{ pendingCount > 9 ? '9+' : pendingCount }}</span>
        </button>
        <button
          type="button"
          class="aura-icon-btn"
          title="关闭通知"
          @click="$emit('close')"
        >
          <X :size="15" :stroke-width="1.8" />
        </button>
      </div>
    </div>

    <div v-if="!isUrgent && !notice.timeLimited" class="auto-dismiss-line">
      <span />
    </div>
  </div>
</template>

<style scoped>
.notice-view {
  position: relative;
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 13px 16px 13px 16px;
  cursor: pointer;
}

.notice-view.is-urgent {
  background: radial-gradient(75% 150% at 0% 50%, rgba(255, 92, 128, 0.055), transparent 55%);
}

.notice-thumb {
  position: relative;
  width: 94px;
  height: 94px;
  flex: none;
  overflow: hidden;
  border: 1px solid rgba(255, 255, 255, 0.09);
  border-radius: 18px;
  background: #11111a;
  box-shadow: 0 8px 22px -14px rgba(0, 0, 0, 0.85);
}

.notice-thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.notice-thumb__fallback {
  display: flex;
  width: 100%;
  height: 100%;
  align-items: center;
  justify-content: center;
  color: rgba(194, 208, 255, 0.5);
  background:
    radial-gradient(circle at 30% 25%, rgba(138, 167, 255, 0.22), transparent 54%),
    radial-gradient(circle at 74% 78%, rgba(116, 240, 210, 0.14), transparent 52%),
    #12131d;
}

.notice-thumb__shade {
  position: absolute;
  inset: 0;
  background: linear-gradient(180deg, rgba(3, 4, 8, 0.02), rgba(3, 4, 8, 0.24));
}

.notice-thumb__play,
.notice-thumb__urgent {
  position: absolute;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: #f5f7ff;
  border: 1px solid rgba(255, 255, 255, 0.24);
  backdrop-filter: blur(6px);
}

.notice-thumb__play {
  right: 7px;
  bottom: 7px;
  width: 22px;
  height: 22px;
  border-radius: 50%;
  background: rgba(6, 7, 12, 0.46);
  padding-left: 1px;
}

.notice-thumb__urgent {
  left: 7px;
  top: 7px;
  width: 18px;
  height: 18px;
  border-color: rgba(255, 154, 175, 0.35);
  border-radius: 6px;
  color: #ffe4ea;
  background: rgba(190, 40, 74, 0.55);
}

.notice-body {
  align-self: stretch;
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  justify-content: center;
}

.notice-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  overflow: hidden;
  white-space: nowrap;
}

.notice-meta :deep(svg) {
  flex: none;
}

.notice-source {
  overflow: hidden;
  color: rgba(223, 227, 244, 0.4);
  font-size: 9.5px;
  letter-spacing: 0.04em;
  text-overflow: ellipsis;
}

.notice-time {
  margin-left: auto;
  flex: none;
  padding-left: 6px;
  color: rgba(223, 227, 244, 0.3);
  font-size: 9px;
}

.notice-title {
  overflow: hidden;
  margin-top: 6px;
  color: #f7f8fd;
  font-size: 18px;
  font-weight: 570;
  letter-spacing: -0.022em;
  line-height: 1.28;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.notice-summary {
  display: -webkit-box;
  overflow: hidden;
  margin-top: 4px;
  color: rgba(219, 224, 243, 0.5);
  font-size: 11px;
  line-height: 1.55;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.copy-preview {
  display: flex;
  min-width: 0;
  align-items: center;
  margin-top: 8px;
  gap: 7px;
}

.copy-preview__label {
  flex: none;
  color: rgba(210, 221, 255, 0.4);
  font-size: 9px;
}

.copy-preview__value {
  overflow: hidden;
  padding: 2.5px 7px;
  border: 1px solid rgba(255, 255, 255, 0.07);
  border-radius: 5px;
  color: rgba(231, 241, 255, 0.76);
  background: rgba(255, 255, 255, 0.04);
  font-size: 10px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.copy-preview__hint {
  flex: none;
  color: rgba(210, 221, 255, 0.26);
  font-size: 8.5px;
}

.notice-actions {
  display: flex;
  width: 82px;
  flex: none;
  flex-direction: column;
  align-items: stretch;
  gap: 7px;
}

.copy-action {
  display: inline-flex;
  height: 32px;
  align-items: center;
  justify-content: center;
  gap: 5px;
  border: 1px solid rgba(154, 178, 255, 0.22);
  border-radius: 9px;
  color: #dbe4ff;
  background: rgba(138, 167, 255, 0.1);
  font-size: 10px;
  font-weight: 500;
  transition: all 0.18s ease;
}

.copy-action:hover {
  color: #fff;
  border-color: rgba(154, 178, 255, 0.36);
  background: rgba(138, 167, 255, 0.16);
}

.copy-action.copied {
  color: #c9ffef;
  border-color: rgba(116, 240, 210, 0.25);
  background: rgba(116, 240, 210, 0.1);
}

.notice-icon-row {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 1px;
}

.notice-icon-row .aura-icon-btn {
  width: 29px;
  height: 29px;
}

.view-action {
  position: relative;
  color: rgba(227, 232, 250, 0.65);
}

.queue-badge {
  position: absolute;
  top: -3px;
  right: -4px;
  min-width: 14px;
  height: 14px;
  padding: 0 3px;
  border: 1.5px solid #0b0b12;
  border-radius: 99px;
  color: #23080f;
  background: #ff9bb2;
  font-size: 7px;
  font-weight: 700;
  line-height: 11px;
  text-align: center;
}

.auto-dismiss-line {
  position: absolute;
  left: 22px;
  right: 22px;
  bottom: 0;
  height: 1px;
  overflow: hidden;
  opacity: 0.7;
}

.auto-dismiss-line span {
  display: block;
  width: 100%;
  height: 100%;
  transform-origin: left;
  background: linear-gradient(90deg, rgba(138, 167, 255, 0.5), transparent);
  animation: notice-dismiss-line 12s linear forwards;
}

@keyframes notice-dismiss-line {
  from {
    transform: scaleX(1);
  }
  to {
    transform: scaleX(0);
  }
}
</style>
