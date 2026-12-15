import { reactive } from "vue";
import { createNote, deleteNote, listNotes, updateNote } from "../lib/tauri";

export const notesState = reactive({
  items: [],
  serverNow: Date.now(),
  encrypted: false,
  storagePath: "",
  storageError: null,
  loading: false,
  error: "",
  ready: false,
});

function applySnapshot(snapshot) {
  if (!snapshot) return;
  notesState.items = Array.isArray(snapshot.items) ? snapshot.items : [];
  notesState.serverNow = snapshot.serverNow ?? Date.now();
  notesState.encrypted = Boolean(snapshot.encrypted);
  notesState.storagePath = snapshot.storagePath || "";
  notesState.storageError = snapshot.storageError || null;
  notesState.ready = true;
}

export async function refreshNotes() {
  notesState.loading = true;
  notesState.error = "";
  try {
    applySnapshot(await listNotes());
  } catch (error) {
    notesState.error = error?.message || String(error);
  } finally {
    notesState.loading = false;
  }
}

export async function createNoteAndRefresh(input) {
  const snapshot = await createNote(input);
  applySnapshot(snapshot);
  return snapshot;
}

export async function updateNoteAndRefresh(id, input) {
  const snapshot = await updateNote(id, input);
  applySnapshot(snapshot);
  return snapshot;
}

export async function deleteNoteAndRefresh(id) {
  const snapshot = await deleteNote(id);
  applySnapshot(snapshot);
  return snapshot;
}
