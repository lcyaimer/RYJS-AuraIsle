use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use serde_json::json;
use tauri::{
    window::Color, AppHandle, Emitter, Manager, Theme, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelRequest {
    pub tab: String,
    pub message_id: String,
    pub revision: u64,
}

impl Default for PanelRequest {
    fn default() -> Self {
        Self {
            tab: "messages".to_string(),
            message_id: String::new(),
            revision: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Settings,
    Messages,
    Notes,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Settings => "panel",
            Self::Messages => "messages",
            Self::Notes => "notes",
        }
    }

    fn request_event(self) -> &'static str {
        match self {
            Self::Settings => "aura://panel-request",
            Self::Messages => "aura://messages-request",
            Self::Notes => "aura://notes-request",
        }
    }

    fn opened_event(self) -> &'static str {
        match self {
            Self::Settings => "aura://panel-opened",
            Self::Messages => "aura://messages-opened",
            Self::Notes => "aura://notes-opened",
        }
    }

    fn closed_event(self) -> &'static str {
        match self {
            Self::Settings => "aura://panel-closed",
            Self::Messages => "aura://messages-closed",
            Self::Notes => "aura://notes-closed",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Settings => "灵屿Aura Isle 设置",
            Self::Messages => "灵屿Aura Isle 提醒",
            Self::Notes => "灵屿Aura Isle 记事本",
        }
    }

    fn size(self) -> (f64, f64) {
        match self {
            Self::Settings => (960.0, 640.0),
            Self::Messages => (1120.0, 760.0),
            Self::Notes => (940.0, 680.0),
        }
    }

    fn min_size(self) -> (f64, f64) {
        match self {
            Self::Settings => (760.0, 520.0),
            Self::Messages => (920.0, 620.0),
            Self::Notes => (720.0, 520.0),
        }
    }
}

#[derive(Default)]
struct Slot {
    open: AtomicBool,
    serial: AtomicU64,
    request: Mutex<PanelRequest>,
}

impl Slot {
    fn request(&self) -> PanelRequest {
        self.request
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set_request(&self, tab: &str, message_id: &str) -> PanelRequest {
        let revision = self.serial.fetch_add(1, Ordering::SeqCst) + 1;
        let request = PanelRequest {
            tab: tab.to_string(),
            message_id: message_id.to_string(),
            revision,
        };
        *self
            .request
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = request.clone();
        request
    }

    fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
pub struct PanelState {
    settings: Slot,
    messages: Slot,
    notes: Slot,
}

impl PanelState {
    fn slot(&self, kind: Kind) -> &Slot {
        match kind {
            Kind::Settings => &self.settings,
            Kind::Messages => &self.messages,
            Kind::Notes => &self.notes,
        }
    }

    pub fn settings_is_open(&self) -> bool {
        self.settings.is_open()
    }

    pub fn messages_is_open(&self) -> bool {
        self.messages.is_open()
    }

    pub fn notes_is_open(&self) -> bool {
        self.notes.is_open()
    }
}

/// Settings, messages and notes are ordinary desktop windows; keep their
/// native corners square instead of inheriting the Windows 11 rounded frame.
#[cfg(windows)]
fn square_window_corners(window: &WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    };

    if let Ok(hwnd) = window.hwnd() {
        let preference = DWMWCP_DONOTROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &preference as *const _ as *const core::ffi::c_void,
                std::mem::size_of_val(&preference) as u32,
            );
        }
    }
}

#[cfg(not(windows))]
fn square_window_corners(_window: &WebviewWindow) {}

/// Settings, reminders and notes are created on first use and destroyed when
/// closed. A resident island should not keep three extra hidden WebView2
/// renderers alive (and listed in Task Manager) for the whole session.
fn ensure_window(
    app: &AppHandle,
    kind: Kind,
    tab: &str,
    message_id: &str,
) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(kind.label()) {
        return Ok(window);
    }
    let (width, height) = kind.size();
    let (min_width, min_height) = kind.min_size();
    let url = format!(
        "index.html?tab={}&messageId={}",
        url_encode(tab),
        url_encode(message_id)
    );
    let result = WebviewWindowBuilder::new(app, kind.label(), WebviewUrl::App(url.into()))
        .title(kind.title())
        .inner_size(width, height)
        .min_inner_size(min_width, min_height)
        .resizable(true)
        .maximizable(true)
        .minimizable(true)
        .closable(true)
        .decorations(true)
        .transparent(false)
        .theme(Some(Theme::Dark))
        .background_color(Color(8, 8, 13, 255))
        .skip_taskbar(false)
        .visible(false)
        .focused(false)
        .center()
        .build();
    result.map_err(|err| format!("无法创建窗口：{err}"))
}

fn url_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

fn show_window(app: &AppHandle, kind: Kind) -> Result<(), String> {
    let state = app.state::<PanelState>();
    let request = state.slot(kind).request();
    let panel = match ensure_window(app, kind, &request.tab, &request.message_id) {
        Ok(panel) => panel,
        Err(error) => {
            state.slot(kind).open.store(false, Ordering::SeqCst);
            return Err(error);
        }
    };
    // A close may have raced the (possibly slow) first window creation.
    if !state.slot(kind).open.load(Ordering::SeqCst) {
        let _ = panel.destroy();
        return Ok(());
    }

    // A freshly created window reads its initial tab from the URL; an existing
    // one receives this request event while it wakes up.
    let _ = app.emit_to(
        kind.label(),
        kind.request_event(),
        json!({
            "tab": request.tab,
            "messageId": request.message_id,
            "revision": request.revision,
        }),
    );
    std::thread::sleep(std::time::Duration::from_millis(28));

    panel.show().map_err(|err| err.to_string())?;
    let _ = panel.unminimize();
    square_window_corners(&panel);
    // These are normal windows: they own keyboard focus while open but must
    // not float above the user's other applications.
    let _ = panel.set_always_on_top(false);
    panel.set_focus().map_err(|err| err.to_string())?;

    let _ = app.emit_to(
        "main",
        kind.opened_event(),
        json!({
            "kind": kind.label(),
            "tab": request.tab,
            "messageId": request.message_id,
        }),
    );
    Ok(())
}

/// Creating a WebView2 window from the UI/event-loop thread deadlocks because
/// tauri-runtime-wry sends the creation request to that same loop and waits
/// for the reply. All first-use creation therefore runs on a worker thread.
static SHOW_LOCK: Mutex<()> = Mutex::new(());

fn schedule_show(app: &AppHandle, kind: Kind, tab: &str, message_id: &str) {
    let state = app.state::<PanelState>();
    state.slot(kind).set_request(tab, message_id);
    state.slot(kind).open.store(true, Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        let _guard = SHOW_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = show_window(&app, kind);
    });
}

fn hide_window(app: &AppHandle, kind: Kind) {
    let state = app.state::<PanelState>();
    let was_open = state.slot(kind).open.swap(false, Ordering::SeqCst);
    if was_open {
        let _ = app.emit_to("main", kind.closed_event(), ());
        let _ = app.emit_to(kind.label(), kind.closed_event(), ());
    }
    if let Some(panel) = app.get_webview_window(kind.label()) {
        // Destroy rather than hide so the renderer and its WebView2 processes
        // are released when the window is not in use.
        let _ = panel.destroy();
    }
}

/// The OS close button arrives as CloseRequested; Tauri has already prevented
/// the native close in the event handler, so release the renderer here.
pub fn close_by_label(app: &AppHandle, label: &str) {
    match label {
        "panel" => hide_settings(app),
        "messages" => hide_messages(app),
        "notes" => hide_notes(app),
        _ => {}
    }
}

/// A window can disappear without our close path (session shutdown, renderer
/// crash). Keep the main island's open-state badges honest.
pub fn mark_destroyed(app: &AppHandle, label: &str) {
    let kind = match label {
        "panel" => Kind::Settings,
        "messages" => Kind::Messages,
        "notes" => Kind::Notes,
        _ => return,
    };
    let state = app.state::<PanelState>();
    let was_open = state.slot(kind).open.swap(false, Ordering::SeqCst);
    if was_open {
        let _ = app.emit_to("main", kind.closed_event(), ());
    }
}

pub fn show(app: &AppHandle, tab: &str, message_id: &str) -> Result<(), String> {
    schedule_show(app, Kind::Settings, tab, message_id);
    Ok(())
}

pub fn show_messages(app: &AppHandle, message_id: &str) -> Result<(), String> {
    schedule_show(app, Kind::Messages, "messages", message_id);
    Ok(())
}

pub fn show_notes(app: &AppHandle) -> Result<(), String> {
    schedule_show(app, Kind::Notes, "notes", "");
    Ok(())
}

pub fn hide_settings(app: &AppHandle) {
    hide_window(app, Kind::Settings);
}

pub fn hide_messages(app: &AppHandle) {
    hide_window(app, Kind::Messages);
}

pub fn hide_notes(app: &AppHandle) {
    hide_window(app, Kind::Notes);
}

pub fn hide(app: &AppHandle) {
    hide_settings(app);
    hide_messages(app);
    hide_notes(app);
}

#[tauri::command]
pub fn open_panel_window(
    app: AppHandle,
    tab: Option<String>,
    message_id: Option<String>,
) -> Result<(), String> {
    show(
        &app,
        &tab.unwrap_or_else(|| "settings".to_string()),
        &message_id.unwrap_or_default(),
    )
}

#[tauri::command]
pub fn open_messages_window(app: AppHandle, message_id: Option<String>) -> Result<(), String> {
    show_messages(&app, &message_id.unwrap_or_default())
}

#[tauri::command]
pub fn close_panel_window(app: AppHandle) {
    hide_settings(&app);
}

#[tauri::command]
pub fn close_messages_window(app: AppHandle) {
    hide_messages(&app);
}

#[tauri::command]
pub fn open_notes_window(app: AppHandle) -> Result<(), String> {
    show_notes(&app)
}

#[tauri::command]
pub fn close_notes_window(app: AppHandle) {
    hide_notes(&app);
}

#[tauri::command]
pub fn toggle_panel_window(
    app: AppHandle,
    tab: Option<String>,
    message_id: Option<String>,
) -> Result<bool, String> {
    let state = app.state::<PanelState>();
    if state.settings_is_open() {
        hide_settings(&app);
        Ok(false)
    } else {
        show(
            &app,
            &tab.unwrap_or_else(|| "settings".to_string()),
            &message_id.unwrap_or_default(),
        )?;
        Ok(true)
    }
}

#[tauri::command]
pub fn get_panel_request(state: tauri::State<'_, PanelState>) -> PanelRequest {
    state.slot(Kind::Settings).request()
}

#[tauri::command]
pub fn get_messages_request(state: tauri::State<'_, PanelState>) -> PanelRequest {
    state.slot(Kind::Messages).request()
}

#[tauri::command]
pub fn get_notes_request(state: tauri::State<'_, PanelState>) -> PanelRequest {
    state.slot(Kind::Notes).request()
}

#[tauri::command]
pub fn panel_window_is_open(state: tauri::State<'_, PanelState>) -> bool {
    state.settings_is_open()
}

#[tauri::command]
pub fn messages_window_is_open(state: tauri::State<'_, PanelState>) -> bool {
    state.messages_is_open()
}

#[tauri::command]
pub fn notes_window_is_open(state: tauri::State<'_, PanelState>) -> bool {
    state.notes_is_open()
}

#[tauri::command]
pub fn panel_window_is_focused(app: AppHandle) -> bool {
    app.get_webview_window(Kind::Settings.label())
        .and_then(|window| window.is_focused().ok())
        .unwrap_or(false)
}

#[tauri::command]
pub fn messages_window_is_focused(app: AppHandle) -> bool {
    app.get_webview_window(Kind::Messages.label())
        .and_then(|window| window.is_focused().ok())
        .unwrap_or(false)
}

#[tauri::command]
pub fn notes_window_is_focused(app: AppHandle) -> bool {
    app.get_webview_window(Kind::Notes.label())
        .and_then(|window| window.is_focused().ok())
        .unwrap_or(false)
}

#[tauri::command]
pub fn open_sub_notice(app: AppHandle, id: String) {
    crate::sub_island::hide(&app);
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.set_always_on_top(true);
        crate::placement::disable_native_frame(&main);
    }
    let _ = show_messages(&app, &id);
}
