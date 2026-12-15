//! Small encrypted local notebook.
//!
//! Notes can be created, read, edited and deleted. Text is never sent
//! anywhere; `notes.dat` is encrypted with Windows DPAPI for the current user.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::secure_store::{protect, unprotect};

const MAX_TITLE_CHARS: usize = 120;
const MAX_CONTENT_CHARS: usize = 100_000;
const MAX_NOTES: usize = 2_000;

static ID_SEQUENCE: AtomicU64 = AtomicU64::new(1);

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

fn new_id() -> String {
    format!(
        "note-{}-{}",
        now_ms(),
        ID_SEQUENCE.fetch_add(1, Ordering::SeqCst)
    )
}

fn normalized_title(value: &str) -> String {
    value.trim().chars().take(MAX_TITLE_CHARS).collect()
}

fn derived_title(content: &str) -> String {
    content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(40).collect())
        .unwrap_or_else(|| "无标题笔记".to_string())
}

fn normalized_input(input: NoteInput) -> Result<(String, String), String> {
    let content = input.content.trim().to_string();
    if content.chars().count() > MAX_CONTENT_CHARS {
        return Err(format!("笔记内容不能超过 {MAX_CONTENT_CHARS} 个字符"));
    }
    let mut title = normalized_title(&input.title);
    if title.is_empty() && content.is_empty() {
        return Err("写点内容再保存吧".to_string());
    }
    if title.is_empty() {
        title = derived_title(&content);
    }
    Ok((title, content))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NotesData {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    notes: Vec<Note>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteInput {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub content: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesSnapshot {
    pub items: Vec<Note>,
    pub server_now: i64,
    pub encrypted: bool,
    pub storage_path: String,
    pub storage_error: Option<String>,
}

pub struct NotesState {
    data: Mutex<NotesData>,
    path: Option<PathBuf>,
    load_error: Mutex<Option<String>>,
}

impl NotesState {
    pub fn load(app: &AppHandle) -> Self {
        let path = app
            .path()
            .app_data_dir()
            .ok()
            .map(|dir| dir.join("notes.dat"));
        let mut load_error = None;
        let mut data = NotesData::default();
        if let Some(ref file) = path {
            let source = if file.exists() {
                Some(file.clone())
            } else {
                let tmp = file.with_extension("dat.tmp");
                if tmp.exists() {
                    Some(tmp)
                } else {
                    None
                }
            };
            if let Some(file) = source {
                match fs::read(&file)
                    .map_err(|error| format!("无法读取笔记数据：{error}"))
                    .and_then(|bytes| unprotect(&bytes))
                    .and_then(|bytes| {
                        serde_json::from_slice::<NotesData>(&bytes)
                            .map_err(|error| format!("笔记数据格式无效：{error}"))
                    }) {
                    Ok(loaded) => {
                        data = loaded;
                        data.notes.sort_by(|left, right| {
                            right
                                .created_at
                                .cmp(&left.created_at)
                                .then_with(|| right.id.cmp(&left.id))
                        });
                    }
                    Err(error) => {
                        load_error = Some(error);
                    }
                }
            }
        }
        Self {
            data: Mutex::new(data),
            path,
            load_error: Mutex::new(load_error),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, NotesData> {
        self.data
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set_error(&self, error: Option<String>) {
        *self
            .load_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = error;
    }

    fn persist(&self, data: &NotesData) -> Result<(), String> {
        let Some(ref path) = self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|error| format!("无法创建笔记数据目录：{error}"))?;
        }
        let json =
            serde_json::to_vec(data).map_err(|error| format!("笔记数据序列化失败：{error}"))?;
        let bytes = protect(&json)?;
        let tmp = path.with_extension("dat.tmp");
        fs::write(&tmp, &bytes).map_err(|error| format!("无法写入笔记数据：{error}"))?;
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        fs::rename(&tmp, path).map_err(|error| format!("无法保存笔记数据：{error}"))
    }

    fn snapshot_locked(&self, data: &NotesData) -> NotesSnapshot {
        let error = self
            .load_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        NotesSnapshot {
            items: data.notes.clone(),
            server_now: now_ms(),
            encrypted: cfg!(windows),
            storage_path: self
                .path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            storage_error: error,
        }
    }

    fn snapshot(&self) -> NotesSnapshot {
        let data = self.lock();
        self.snapshot_locked(&data)
    }

    fn create(&self, input: NoteInput) -> Result<NotesSnapshot, String> {
        let (title, content) = normalized_input(input)?;
        let mut data = self.lock();
        if data.notes.len() >= MAX_NOTES {
            return Err(format!("最多保存 {MAX_NOTES} 条笔记"));
        }
        let mut next = data.clone();
        next.version = 1;
        next.notes.insert(
            0,
            Note {
                id: new_id(),
                title,
                content,
                created_at: now_ms(),
            },
        );
        if let Err(error) = self.persist(&next) {
            self.set_error(Some(error.clone()));
            return Err(error);
        }
        *data = next;
        self.set_error(None);
        Ok(self.snapshot_locked(&data))
    }

    fn update(&self, id: &str, input: NoteInput) -> Result<NotesSnapshot, String> {
        let (title, content) = normalized_input(input)?;
        let mut data = self.lock();
        let Some(index) = data.notes.iter().position(|note| note.id == id) else {
            return Err("笔记不存在，可能已被删除".to_string());
        };
        let mut next = data.clone();
        next.version = 1;
        next.notes[index].title = title;
        next.notes[index].content = content;
        if let Err(error) = self.persist(&next) {
            self.set_error(Some(error.clone()));
            return Err(error);
        }
        *data = next;
        self.set_error(None);
        Ok(self.snapshot_locked(&data))
    }

    fn delete(&self, id: &str) -> Result<NotesSnapshot, String> {
        let mut data = self.lock();
        let Some(index) = data.notes.iter().position(|note| note.id == id) else {
            return Err("笔记不存在，可能已被删除".to_string());
        };
        let mut next = data.clone();
        next.version = 1;
        next.notes.remove(index);
        if let Err(error) = self.persist(&next) {
            self.set_error(Some(error.clone()));
            return Err(error);
        }
        *data = next;
        self.set_error(None);
        Ok(self.snapshot_locked(&data))
    }
}

#[tauri::command]
pub fn list_notes(state: tauri::State<'_, NotesState>) -> NotesSnapshot {
    state.snapshot()
}

#[tauri::command]
pub fn create_note(
    state: tauri::State<'_, NotesState>,
    input: NoteInput,
) -> Result<NotesSnapshot, String> {
    state.create(input)
}

#[tauri::command]
pub fn update_note(
    state: tauri::State<'_, NotesState>,
    id: String,
    input: NoteInput,
) -> Result<NotesSnapshot, String> {
    state.update(&id, input)
}

#[tauri::command]
pub fn delete_note(
    state: tauri::State<'_, NotesState>,
    id: String,
) -> Result<NotesSnapshot, String> {
    state.delete(&id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> NotesState {
        NotesState {
            data: Mutex::new(NotesData::default()),
            path: None,
            load_error: Mutex::new(None),
        }
    }

    #[test]
    fn blank_note_is_rejected() {
        let state = state();
        assert!(state
            .create(NoteInput {
                title: "   ".to_string(),
                content: "\n  ".to_string(),
            })
            .is_err());
    }

    #[test]
    fn content_derives_title_and_newest_comes_first() {
        let state = state();
        let first = state
            .create(NoteInput {
                title: String::new(),
                content: "第一条\n正文".to_string(),
            })
            .unwrap();
        assert_eq!(first.items[0].title, "第一条");
        assert_eq!(first.items[0].content, "第一条\n正文");
        let second = state
            .create(NoteInput {
                title: "  标题  ".to_string(),
                content: "内容".to_string(),
            })
            .unwrap();
        assert_eq!(second.items.len(), 2);
        assert_eq!(second.items[0].title, "标题");
    }

    #[test]
    fn oversized_content_is_rejected() {
        let state = state();
        assert!(state
            .create(NoteInput {
                title: "大笔记".to_string(),
                content: "字".repeat(MAX_CONTENT_CHARS + 1),
            })
            .is_err());
    }

    #[test]
    fn update_changes_text_and_preserves_creation_time() {
        let state = state();
        let created = state
            .create(NoteInput {
                title: "原标题".to_string(),
                content: "原内容".to_string(),
            })
            .unwrap();
        let id = created.items[0].id.clone();
        let created_at = created.items[0].created_at;

        let updated = state
            .update(
                &id,
                NoteInput {
                    title: String::new(),
                    content: "新内容第一行\n第二行".to_string(),
                },
            )
            .unwrap();
        assert_eq!(updated.items.len(), 1);
        assert_eq!(updated.items[0].id, id);
        assert_eq!(updated.items[0].title, "新内容第一行");
        assert_eq!(updated.items[0].content, "新内容第一行\n第二行");
        assert_eq!(updated.items[0].created_at, created_at);
    }

    #[test]
    fn update_rejects_unknown_note_and_blank_input() {
        let state = state();
        assert!(state
            .update(
                "missing",
                NoteInput {
                    title: "标题".to_string(),
                    content: "内容".to_string(),
                },
            )
            .is_err());

        let created = state
            .create(NoteInput {
                title: "标题".to_string(),
                content: "内容".to_string(),
            })
            .unwrap();
        let id = created.items[0].id.clone();
        assert!(state
            .update(
                &id,
                NoteInput {
                    title: "   ".to_string(),
                    content: "  ".to_string(),
                },
            )
            .is_err());
        assert_eq!(state.snapshot().items.len(), 1);
    }

    #[test]
    fn delete_removes_note_and_rejects_unknown_id() {
        let state = state();
        let first = state
            .create(NoteInput {
                title: "第一条".to_string(),
                content: "内容".to_string(),
            })
            .unwrap();
        state
            .create(NoteInput {
                title: "第二条".to_string(),
                content: "内容".to_string(),
            })
            .unwrap();
        let id = first.items[0].id.clone();

        let remaining = state.delete(&id).unwrap();
        assert_eq!(remaining.items.len(), 1);
        assert_eq!(remaining.items[0].title, "第二条");
        assert!(state.delete(&id).is_err());

        let only = remaining.items[0].id.clone();
        let empty = state.delete(&only).unwrap();
        assert!(empty.items.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn writes_dpapi_encrypted_file() {
        let dir = std::env::temp_dir().join(new_id());
        let path = dir.join("notes.dat");
        let state = NotesState {
            data: Mutex::new(NotesData::default()),
            path: Some(path.clone()),
            load_error: Mutex::new(None),
        };
        state
            .create(NoteInput {
                title: "加密笔记".to_string(),
                content: "只属于当前 Windows 用户".to_string(),
            })
            .unwrap();

        let raw = fs::read(&path).unwrap();
        assert!(!raw.starts_with(b"{"));
        let decoded = unprotect(&raw).unwrap();
        let data: NotesData = serde_json::from_slice(&decoded).unwrap();
        assert_eq!(data.notes.len(), 1);
        assert_eq!(data.notes[0].title, "加密笔记");

        let _ = fs::remove_dir_all(dir);
    }
}
