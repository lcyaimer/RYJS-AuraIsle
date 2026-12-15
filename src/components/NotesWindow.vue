<script setup>
import { computed, nextTick, onMounted, ref } from "vue";
import { ElMessage, ElMessageBox } from "element-plus";
import {
  Check,
  FileText,
  Loader2,
  Lock,
  NotebookPen,
  Pencil,
  Plus,
  Save,
  Search,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-vue-next";
import {
  createNoteAndRefresh,
  deleteNoteAndRefresh,
  notesState,
  refreshNotes,
  updateNoteAndRefresh,
} from "../composables/useNotes";

const selectedId = ref("");
const editorOpen = ref(false);
const editingId = ref("");
const title = ref("");
const content = ref("");
const query = ref("");
const saving = ref(false);
const deleting = ref(false);
const titleInput = ref(null);

const selectedNote = computed(
  () => notesState.items.find((note) => note.id === selectedId.value) || null,
);
const filteredNotes = computed(() => {
  const needle = query.value.trim().toLowerCase();
  if (!needle) return notesState.items;
  return notesState.items.filter((note) =>
    `${note.title}\n${note.content}`.toLowerCase().includes(needle),
  );
});
const isEditing = computed(() => Boolean(editingId.value));
const characterCount = computed(() => content.value.length);
const canSave = computed(
  () =>
    !saving.value &&
    Boolean(title.value.trim() || content.value.trim()),
);
const isDirty = computed(() => {
  if (!editorOpen.value) return false;
  const original = editingId.value
    ? notesState.items.find((note) => note.id === editingId.value)
    : null;
  if (original) {
    return title.value !== original.title || content.value !== original.content;
  }
  return Boolean(title.value.trim() || content.value.trim());
});
const status = computed(() => {
  if (notesState.loading && !notesState.ready) {
    return { text: "读取中", tone: "loading", icon: Loader2 };
  }
  if (notesState.storageError) {
    return { text: "存储异常", tone: "error", icon: ShieldCheck };
  }
  return {
    text: notesState.encrypted ? "本地加密" : "本地保存",
    tone: "secure",
    icon: Lock,
  };
});

function formatNoteTime(value) {
  const date = new Date(Number(value) || 0);
  if (Number.isNaN(date.getTime())) return "";
  return new Intl.DateTimeFormat("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(date);
}

function excerpt(note) {
  const text = String(note.content || "").replace(/\s+/g, " ").trim();
  if (!text) return "仅标题";
  return text.length > 46 ? `${text.slice(0, 46)}…` : text;
}

async function confirmDiscard() {
  if (!isDirty.value) return true;
  try {
    await ElMessageBox.confirm(
      "当前修改还没有保存，确定放弃吗？",
      "放弃未保存的修改",
      {
        confirmButtonText: "放弃修改",
        cancelButtonText: "继续编辑",
        type: "warning",
      },
    );
    return true;
  } catch {
    return false;
  }
}

function resetEditor() {
  editorOpen.value = false;
  editingId.value = "";
  title.value = "";
  content.value = "";
}

async function selectNote(id) {
  if (editorOpen.value) {
    if (editingId.value === id) return;
    if (!(await confirmDiscard())) return;
    resetEditor();
  }
  selectedId.value = id;
}

async function startCompose() {
  if (editorOpen.value) {
    if (!isEditing.value) {
      titleInput.value?.focus();
      return;
    }
    if (!(await confirmDiscard())) return;
  }
  selectedId.value = "";
  editingId.value = "";
  title.value = "";
  content.value = "";
  editorOpen.value = true;
  nextTick(() => titleInput.value?.focus());
}

async function startEdit(note = selectedNote.value) {
  if (!note) return;
  if (editorOpen.value) {
    if (editingId.value === note.id) {
      titleInput.value?.focus();
      return;
    }
    if (!(await confirmDiscard())) return;
  }
  selectedId.value = note.id;
  editingId.value = note.id;
  title.value = note.title;
  content.value = note.content;
  editorOpen.value = true;
  nextTick(() => titleInput.value?.focus());
}

function cancelCompose() {
  if (saving.value) return;
  resetEditor();
  if (!selectedNote.value && notesState.items.length) {
    selectedId.value = filteredNotes.value[0]?.id || notesState.items[0].id;
  }
}

async function saveNote() {
  if (!canSave.value) return;
  const editing = isEditing.value;
  const id = editingId.value;
  saving.value = true;
  try {
    const snapshot = editing
      ? await updateNoteAndRefresh(id, {
          title: title.value,
          content: content.value,
        })
      : await createNoteAndRefresh({
          title: title.value,
          content: content.value,
        });
    resetEditor();
    if (editing) {
      selectedId.value = id;
      ElMessage.success("笔记已更新");
    } else {
      selectedId.value = snapshot?.items?.[0]?.id || "";
      ElMessage.success("笔记已加密保存");
    }
  } catch (error) {
    ElMessage.error(error?.message || String(error));
  } finally {
    saving.value = false;
  }
}

async function deleteSelected() {
  const note = selectedNote.value;
  if (!note || deleting.value) return;
  try {
    await ElMessageBox.confirm(
      `确定删除「${note.title}」吗？删除后无法恢复。`,
      "删除笔记",
      {
        confirmButtonText: "删除",
        cancelButtonText: "取消",
        type: "warning",
      },
    );
  } catch {
    return;
  }
  deleting.value = true;
  try {
    const snapshot = await deleteNoteAndRefresh(note.id);
    const remaining = snapshot?.items || [];
    if (selectedId.value === note.id) {
      selectedId.value = remaining[0]?.id || "";
    }
    ElMessage.success("笔记已删除");
  } catch (error) {
    ElMessage.error(error?.message || String(error));
  } finally {
    deleting.value = false;
  }
}

onMounted(async () => {
  await refreshNotes();
  if (!selectedId.value && notesState.items.length) {
    selectedId.value = notesState.items[0].id;
  }
});
</script>

<template>
  <div class="notes-window">
    <header class="notes-head">
      <span class="notes-mark">
        <NotebookPen :size="15" :stroke-width="1.8" />
      </span>
      <div class="notes-title">
        <span class="notes-eyebrow">NOTES</span>
        <span class="notes-name">记事本</span>
      </div>
      <span v-if="notesState.items.length" class="notes-count font-tabular">
        {{ notesState.items.length }} 条
      </span>
      <span class="notes-sync" :class="status.tone">
        <component
          :is="status.icon"
          :size="11"
          :class="{ 'animate-spin-slow': status.tone === 'loading' }"
        />
        {{ status.text }}
      </span>
      <button type="button" class="aura-button primary notes-new" @click="startCompose">
        <Plus :size="13" :stroke-width="2" />
        新建笔记
      </button>
    </header>

    <main class="notes-body">
      <aside class="notes-sidebar">
        <div class="notes-sidebar-head">
          <span>{{ query.trim() ? "搜索结果" : "全部笔记" }}</span>
          <span class="font-tabular">
            {{
              query.trim()
                ? `${filteredNotes.length}/${notesState.items.length}`
                : notesState.items.length
            }}
          </span>
        </div>
        <div class="notes-search">
          <Search :size="12" :stroke-width="1.8" />
          <input
            v-model="query"
            type="search"
            placeholder="搜索标题或内容"
            spellcheck="false"
          />
          <button
            v-if="query"
            type="button"
            class="notes-search-clear"
            title="清除搜索"
            @click="query = ''"
          >
            <X :size="11" />
          </button>
        </div>
        <div class="notes-list aura-scroll">
          <button
            v-for="note in filteredNotes"
            :key="note.id"
            type="button"
            class="note-row"
            :class="{ active: !editorOpen && note.id === selectedId }"
            @click="selectNote(note.id)"
          >
            <span class="note-row-title">{{ note.title }}</span>
            <span class="note-row-excerpt">{{ excerpt(note) }}</span>
            <span class="note-row-time font-tabular">
              {{ formatNoteTime(note.createdAt) }}
            </span>
          </button>
          <div
            v-if="!filteredNotes.length && !notesState.loading"
            class="notes-list-empty"
          >
            {{ query.trim() ? "没有匹配的笔记" : "还没有笔记" }}
          </div>
        </div>
        <footer class="notes-storage">
          <FileText :size="11" :stroke-width="1.7" />
          <span>{{ notesState.encrypted ? "DPAPI 加密 · 仅本机可见" : "仅保存在本机" }}</span>
        </footer>
      </aside>

      <section class="notes-stage">
        <div
          v-if="editorOpen"
          class="note-composer"
          @keydown.esc.stop="cancelCompose"
          @keydown.ctrl.enter.prevent="saveNote"
        >
          <div class="note-composer-head">
            <div>
              <span class="notes-eyebrow">{{ isEditing ? "EDIT NOTE" : "NEW NOTE" }}</span>
              <h2>{{ isEditing ? "编辑笔记" : "新建笔记" }}</h2>
            </div>
            <button
              type="button"
              class="notes-close"
              title="取消"
              :disabled="saving"
              @click="cancelCompose"
            >
              <X :size="14" />
            </button>
          </div>
          <input
            ref="titleInput"
            v-model="title"
            class="note-title-input"
            type="text"
            maxlength="120"
            placeholder="标题（可留空，自动取正文首行）"
          />
          <textarea
            v-model="content"
            class="note-content-input aura-scroll"
            maxlength="100000"
            placeholder="写点什么…"
          ></textarea>
          <div class="note-composer-foot">
            <span class="note-hint font-tabular">
              {{ characterCount }} / 100000 字符 · Ctrl + Enter 保存
            </span>
            <div class="button-row">
              <button
                type="button"
                class="aura-button subtle"
                :disabled="saving"
                @click="cancelCompose"
              >
                取消
              </button>
              <button
                type="button"
                class="aura-button primary"
                :disabled="!canSave"
                @click="saveNote"
              >
                <Loader2 v-if="saving" :size="12" class="animate-spin-slow" />
                <Save v-else :size="12" />
                {{ isEditing ? "保存修改" : "保存笔记" }}
              </button>
            </div>
          </div>
        </div>

        <article v-else-if="selectedNote" class="note-read aura-scroll">
          <div class="note-read-head">
            <div class="note-read-meta">
              <span class="note-read-badge">
                <Lock :size="10" :stroke-width="1.8" />
                {{ notesState.encrypted ? "本地加密" : "本地保存" }}
              </span>
              <span class="note-read-time font-tabular">
                {{ formatNoteTime(selectedNote.createdAt) }}
              </span>
            </div>
            <div class="note-read-actions">
              <button
                type="button"
                class="note-action"
                @click="startEdit(selectedNote)"
              >
                <Pencil :size="11" :stroke-width="1.8" />
                编辑
              </button>
              <button
                type="button"
                class="note-action danger"
                :disabled="deleting"
                @click="deleteSelected"
              >
                <Loader2 v-if="deleting" :size="11" class="animate-spin-slow" />
                <Trash2 v-else :size="11" :stroke-width="1.8" />
                删除
              </button>
            </div>
          </div>
          <h2 class="note-read-title selectable">{{ selectedNote.title }}</h2>
          <div class="note-read-content selectable">
            {{ selectedNote.content || "（这条笔记只有标题）" }}
          </div>
          <p class="note-read-foot">
            <Check :size="11" :stroke-width="1.8" />
            笔记只在当前 Windows 用户下解密，不会同步到其他设备。
          </p>
        </article>

        <div v-else class="notes-empty">
          <span class="notes-empty-mark">
            <NotebookPen :size="22" :stroke-width="1.5" />
          </span>
          <h2>
            {{
              notesState.loading
                ? "正在读取笔记"
                : notesState.items.length
                  ? "选择一篇笔记"
                  : "写下第一条笔记"
            }}
          </h2>
          <p>
            {{
              notesState.items.length && !notesState.loading
                ? "从左侧列表选择笔记，或新建一条记录。"
                : "内容只保存在本机，并使用 Windows 当前用户密钥加密。"
            }}
          </p>
          <button
            type="button"
            class="aura-button primary"
            :disabled="notesState.loading"
            @click="startCompose"
          >
            <Plus :size="13" />
            新建笔记
          </button>
        </div>

        <p v-if="notesState.error || notesState.storageError" class="notes-error">
          <ShieldCheck :size="11" />
          {{ notesState.storageError || notesState.error }}
        </p>
      </section>
    </main>
  </div>
</template>

<style scoped>
.notes-window {
  display: flex;
  width: 100%;
  height: 100%;
  flex-direction: column;
  overflow: hidden;
}

.notes-head {
  display: flex;
  height: 54px;
  flex: none;
  align-items: center;
  gap: 10px;
  padding: 0 16px 0 18px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.055);
}

.notes-mark {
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

.notes-title {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 1px;
}

.notes-eyebrow {
  color: rgba(222, 228, 246, 0.32);
  font-size: 9px;
  font-weight: 600;
  letter-spacing: 0.16em;
}

.notes-name {
  color: rgba(247, 249, 255, 0.92);
  font-size: 14px;
  font-weight: 600;
  letter-spacing: -0.01em;
}

.notes-count {
  display: inline-flex;
  height: 22px;
  align-items: center;
  padding: 0 9px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 99px;
  color: rgba(224, 229, 245, 0.52);
  background: rgba(255, 255, 255, 0.03);
  font-size: 10px;
}

.notes-sync {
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

.notes-sync.secure {
  color: rgba(159, 237, 218, 0.48);
  border-color: rgba(116, 240, 210, 0.08);
}

.notes-sync.error {
  color: rgba(255, 158, 179, 0.65);
}

.notes-new {
  height: 30px;
  padding: 0 11px;
  border-radius: 8px;
  font-size: 11px;
}

.notes-body {
  display: flex;
  min-height: 0;
  flex: 1;
}

.notes-sidebar {
  display: flex;
  width: 286px;
  flex: none;
  flex-direction: column;
  border-right: 1px solid rgba(255, 255, 255, 0.055);
  background: rgba(255, 255, 255, 0.012);
}

.notes-sidebar-head {
  display: flex;
  height: 38px;
  flex: none;
  align-items: center;
  justify-content: space-between;
  padding: 0 16px;
  color: rgba(222, 228, 246, 0.36);
  font-size: 10px;
  font-weight: 600;
  letter-spacing: 0.08em;
}

.notes-search {
  display: flex;
  height: 32px;
  flex: none;
  align-items: center;
  gap: 6px;
  margin: 0 12px 8px;
  padding: 0 9px;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 8px;
  color: rgba(222, 228, 246, 0.3);
  background: rgba(255, 255, 255, 0.028);
  transition:
    border-color 0.16s ease,
    background 0.16s ease;
}

.notes-search:focus-within {
  border-color: rgba(138, 167, 255, 0.24);
  background: rgba(138, 167, 255, 0.045);
}

.notes-search input {
  min-width: 0;
  flex: 1;
  padding: 0;
  border: none;
  color: rgba(240, 243, 252, 0.82);
  background: transparent;
  font-size: 11px;
  outline: none;
  user-select: text;
}

.notes-search input:focus-visible {
  outline: none;
}

.notes-search input::placeholder {
  color: rgba(222, 228, 246, 0.24);
}

.notes-search input::-webkit-search-cancel-button {
  display: none;
}

.notes-search-clear {
  display: inline-flex;
  width: 18px;
  height: 18px;
  flex: none;
  align-items: center;
  justify-content: center;
  border: none;
  border-radius: 5px;
  color: rgba(222, 228, 246, 0.36);
  background: transparent;
}

.notes-search-clear:hover {
  color: rgba(247, 249, 255, 0.76);
  background: rgba(255, 255, 255, 0.07);
}

.notes-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 2px 10px 10px;
}

.note-row {
  display: flex;
  width: 100%;
  flex-direction: column;
  gap: 3px;
  margin-bottom: 3px;
  padding: 10px 11px;
  border: 1px solid transparent;
  border-radius: 10px;
  text-align: left;
  background: transparent;
  transition:
    background 0.16s ease,
    border-color 0.16s ease;
}

.note-row:hover {
  background: rgba(255, 255, 255, 0.04);
}

.note-row.active {
  border-color: rgba(138, 167, 255, 0.16);
  background: rgba(138, 167, 255, 0.085);
}

.note-row-title {
  overflow: hidden;
  color: rgba(246, 248, 255, 0.82);
  font-size: 12px;
  font-weight: 550;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.note-row.active .note-row-title {
  color: rgba(246, 248, 255, 0.96);
}

.note-row-excerpt {
  overflow: hidden;
  color: rgba(222, 228, 246, 0.34);
  font-size: 10.5px;
  line-height: 1.45;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.note-row-time {
  margin-top: 2px;
  color: rgba(222, 228, 246, 0.24);
  font-size: 9.5px;
}

.notes-list-empty {
  padding: 28px 12px;
  color: rgba(222, 228, 246, 0.28);
  font-size: 11px;
  text-align: center;
}

.notes-storage {
  display: flex;
  height: 34px;
  flex: none;
  align-items: center;
  gap: 5px;
  padding: 0 16px;
  border-top: 1px solid rgba(255, 255, 255, 0.045);
  color: rgba(159, 237, 218, 0.36);
  font-size: 9.5px;
}

.notes-stage {
  position: relative;
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  overflow: hidden;
}

.notes-stage::before {
  content: "";
  position: absolute;
  inset: 0;
  pointer-events: none;
  background:
    radial-gradient(70% 70% at 100% 0%, rgba(187, 162, 255, 0.045), transparent 60%),
    radial-gradient(60% 60% at 0% 100%, rgba(116, 240, 210, 0.028), transparent 58%);
}

.note-composer,
.note-read,
.notes-empty {
  position: relative;
  z-index: 1;
}

.note-composer {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 14px;
  padding: 24px 30px 20px;
}

.note-composer-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
}

.note-composer-head h2 {
  margin: 3px 0 0;
  color: rgba(247, 249, 255, 0.94);
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.notes-close {
  display: inline-flex;
  width: 28px;
  height: 28px;
  align-items: center;
  justify-content: center;
  border: 1px solid rgba(255, 255, 255, 0.06);
  border-radius: 8px;
  color: rgba(222, 228, 246, 0.42);
  background: rgba(255, 255, 255, 0.03);
}

.notes-close:hover {
  color: rgba(247, 249, 255, 0.82);
  background: rgba(255, 255, 255, 0.06);
}

.note-title-input {
  width: 100%;
  padding: 2px 0 12px;
  border: none;
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  color: rgba(247, 249, 255, 0.94);
  background: transparent;
  font-size: 23px;
  font-weight: 600;
  letter-spacing: -0.02em;
  outline: none;
}

.note-title-input::placeholder {
  color: rgba(222, 228, 246, 0.2);
}

.note-title-input:focus {
  border-bottom-color: rgba(138, 167, 255, 0.36);
}

.note-content-input {
  width: 100%;
  min-height: 0;
  flex: 1;
  resize: none;
  padding: 0;
  border: none;
  color: rgba(232, 235, 246, 0.78);
  background: transparent;
  font-size: 13.5px;
  line-height: 1.85;
  outline: none;
}

.note-content-input::placeholder {
  color: rgba(222, 228, 246, 0.2);
}

.note-composer-foot {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding-top: 4px;
}

.note-hint {
  color: rgba(222, 228, 246, 0.26);
  font-size: 9.5px;
}

.button-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.note-read {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 28px 38px 34px;
}

.note-read-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.note-read-meta {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 10px;
}

.note-read-actions {
  display: flex;
  flex: none;
  align-items: center;
  gap: 6px;
}

.note-action {
  display: inline-flex;
  height: 26px;
  align-items: center;
  gap: 4px;
  padding: 0 8px;
  border: 1px solid rgba(255, 255, 255, 0.07);
  border-radius: 7px;
  color: rgba(222, 228, 246, 0.5);
  background: rgba(255, 255, 255, 0.03);
  font-size: 10px;
  transition:
    color 0.16s ease,
    background 0.16s ease,
    border-color 0.16s ease;
}

.note-action:hover {
  color: rgba(247, 249, 255, 0.82);
  border-color: rgba(255, 255, 255, 0.11);
  background: rgba(255, 255, 255, 0.06);
}

.note-action.danger {
  color: rgba(255, 158, 179, 0.58);
  border-color: rgba(255, 141, 170, 0.12);
}

.note-action.danger:hover {
  color: rgba(255, 182, 198, 0.9);
  border-color: rgba(255, 141, 170, 0.22);
  background: rgba(255, 110, 148, 0.09);
}

.note-action:disabled {
  opacity: 0.45;
  pointer-events: none;
}

.note-read-badge {
  display: inline-flex;
  height: 22px;
  align-items: center;
  gap: 4px;
  padding: 0 8px;
  border: 1px solid rgba(116, 240, 210, 0.14);
  border-radius: 99px;
  color: rgba(159, 237, 218, 0.56);
  background: rgba(116, 240, 210, 0.055);
  font-size: 9.5px;
}

.note-read-time {
  color: rgba(222, 228, 246, 0.28);
  font-size: 10px;
}

.note-read-title {
  margin: 18px 0 16px;
  color: rgba(248, 250, 255, 0.95);
  font-size: 27px;
  font-weight: 600;
  letter-spacing: -0.025em;
  line-height: 1.3;
  overflow-wrap: anywhere;
}

.note-read-content {
  max-width: 760px;
  color: rgba(230, 234, 246, 0.7);
  font-size: 13.5px;
  line-height: 1.9;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.note-read-foot {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 34px;
  padding-top: 14px;
  border-top: 1px solid rgba(255, 255, 255, 0.05);
  color: rgba(222, 228, 246, 0.24);
  font-size: 9.5px;
}

.notes-empty {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 30px;
  text-align: center;
}

.notes-empty-mark {
  display: inline-flex;
  width: 48px;
  height: 48px;
  align-items: center;
  justify-content: center;
  margin-bottom: 4px;
  border: 1px solid rgba(255, 255, 255, 0.07);
  border-radius: 14px;
  color: rgba(188, 199, 232, 0.48);
  background: rgba(255, 255, 255, 0.03);
}

.notes-empty h2 {
  margin: 0;
  color: rgba(244, 247, 255, 0.82);
  font-size: 16px;
  font-weight: 550;
}

.notes-empty p {
  max-width: 300px;
  margin: 0 0 8px;
  color: rgba(222, 228, 246, 0.32);
  font-size: 11px;
  line-height: 1.65;
}

.notes-error {
  display: flex;
  align-items: center;
  gap: 4px;
  margin: 0;
  padding: 8px 30px 12px;
  color: rgba(255, 158, 179, 0.65);
  font-size: 10px;
}

.animate-spin-slow {
  animation: notes-spin 1.4s linear infinite;
}

@keyframes notes-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
