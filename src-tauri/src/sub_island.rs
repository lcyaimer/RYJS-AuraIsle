use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const HUD_HEIGHT: f64 = 36.0;
const HUD_GAP: f64 = 8.0;
const MIN_HUD_WIDTH: f64 = 44.0;
// The sub island is always narrower than the 300 px main capsule. Longer
// titles are clipped with an ellipsis inside that width.
const MAX_HUD_WIDTH: f64 = 296.0;
const DEFAULT_HOVER_WIDTH: f64 = 292.0;
const DEFAULT_DURATION_MS: u64 = 2400;
const HOVER_HIDE_MS: u64 = 900;

#[derive(Clone, Copy)]
struct HudLayout {
    base_width: f64,
    hover_width: f64,
    align_bottom: bool,
    left_side: bool,
    hovered: bool,
    visible: bool,
    sticky: bool,
    duration_ms: u64,
}

impl Default for HudLayout {
    fn default() -> Self {
        Self {
            base_width: 86.0,
            hover_width: DEFAULT_HOVER_WIDTH,
            align_bottom: false,
            left_side: false,
            hovered: false,
            visible: false,
            sticky: false,
            duration_ms: DEFAULT_DURATION_MS,
        }
    }
}

#[derive(Clone)]
struct HudBase {
    payload: Value,
    width: f64,
    align_bottom: bool,
}

pub struct SubIslandState {
    serial: AtomicU64,
    payload: Mutex<Option<Value>>,
    base: Mutex<Option<HudBase>>,
    layout: Mutex<HudLayout>,
    align_bottom: AtomicBool,
    main_hovering: AtomicBool,
    /// Hidden while the main card is unfolded. The surface and its persistent
    /// base stay alive so a countdown or alert returns as soon as the card
    /// collapses.
    suspended: AtomicBool,
}

impl Default for SubIslandState {
    fn default() -> Self {
        Self {
            serial: AtomicU64::new(0),
            payload: Mutex::new(None),
            base: Mutex::new(None),
            layout: Mutex::new(HudLayout::default()),
            align_bottom: AtomicBool::new(false),
            main_hovering: AtomicBool::new(false),
            suspended: AtomicBool::new(false),
        }
    }
}

impl SubIslandState {
    fn bump(&self) -> u64 {
        self.serial.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn serial(&self) -> u64 {
        self.serial.load(Ordering::SeqCst)
    }

    fn set_payload(&self, payload: Option<Value>) {
        *self
            .payload
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = payload;
    }

    fn payload(&self) -> Option<Value> {
        self.payload
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn base(&self) -> Option<HudBase> {
        self.base
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set_base(&self, payload: Value, width: f64, align_bottom: bool) {
        *self
            .base
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(HudBase {
            payload,
            width,
            align_bottom,
        });
    }

    fn clear_base(&self) {
        *self
            .base
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    pub fn is_visible(&self) -> bool {
        self.layout().visible
    }

    fn is_suspended(&self) -> bool {
        self.suspended.load(Ordering::SeqCst)
    }

    fn set_suspended(&self, value: bool) {
        self.suspended.store(value, Ordering::SeqCst);
    }

    fn current_kind(&self) -> Option<String> {
        self.payload().and_then(|value| {
            value
                .get("kind")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
    }

    fn layout(&self) -> HudLayout {
        *self
            .layout
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set_layout(&self, layout: HudLayout) {
        *self
            .layout
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = layout;
    }

    fn mark_hidden(&self) {
        let mut layout = self
            .layout
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        layout.visible = false;
        layout.hovered = false;
        layout.sticky = false;
    }

    fn set_align_bottom(&self, value: bool) {
        self.align_bottom.store(value, Ordering::SeqCst);
    }

    pub fn set_main_hovering(&self, value: bool) {
        self.main_hovering.store(value, Ordering::SeqCst);
    }

    pub fn is_main_hovering(&self) -> bool {
        self.main_hovering.load(Ordering::SeqCst)
    }

    fn main_hovering(&self) -> bool {
        self.main_hovering.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubIslandStateView {
    pub payload: Option<Value>,
}

#[derive(Clone, Copy)]
struct ScreenGeometry {
    main_x: i32,
    main_y: i32,
    main_width: i32,
    main_height: i32,
    work_x: i32,
    work_y: i32,
    work_width: i32,
    work_height: i32,
    scale: f64,
}

impl ScreenGeometry {
    fn work_right(self) -> i32 {
        self.work_x + self.work_width
    }

    fn gap(self) -> i32 {
        (HUD_GAP * self.scale).round() as i32
    }
}

fn clamp(value: i32, min: i32, max: i32) -> i32 {
    value.max(min).min(max.max(min))
}

fn screen_geometry(main: &WebviewWindow) -> Result<ScreenGeometry, String> {
    let monitor = main
        .current_monitor()
        .map_err(|err| err.to_string())?
        .or(main.primary_monitor().map_err(|err| err.to_string())?)
        .ok_or_else(|| "无法确定副岛所在屏幕".to_string())?;
    let work = monitor.work_area();
    let state = main.app_handle().state::<SubIslandState>();
    // The main window hosts both the compact pill and the expanded card, so it
    // is bigger than the visible island. Align the sub island to the pill when
    // compact and to the whole card while hovering, like before the window
    // stopped resizing.
    let (main_x, main_y, main_width, main_height) =
        crate::placement::island_rect(main, state.main_hovering())?;
    Ok(ScreenGeometry {
        main_x,
        main_y,
        main_width,
        main_height,
        work_x: work.position.x,
        work_y: work.position.y,
        work_width: work.size.width as i32,
        work_height: work.size.height as i32,
        scale: monitor.scale_factor(),
    })
}

fn choose_left_side(geometry: ScreenGeometry, width: i32) -> bool {
    let gap = geometry.gap();
    let right_x = geometry.main_x + geometry.main_width + gap;
    let left_x = geometry.main_x - gap - width;
    let fits_right = right_x + width <= geometry.work_right();
    let fits_left = left_x >= geometry.work_x;
    if fits_right {
        false
    } else if fits_left {
        true
    } else {
        geometry.main_x - geometry.work_x
            > geometry.work_right() - (geometry.main_x + geometry.main_width)
    }
}

fn sub_rect(
    geometry: ScreenGeometry,
    width: i32,
    left_side: bool,
    align_bottom: bool,
) -> (i32, i32, i32, i32) {
    let gap = geometry.gap();
    let preferred_x = if left_side {
        geometry.main_x - gap - width
    } else {
        geometry.main_x + geometry.main_width + gap
    };
    let x = clamp(
        preferred_x,
        geometry.work_x,
        geometry.work_x + (geometry.work_width - width).max(0),
    );

    let hud_height = (HUD_HEIGHT * geometry.scale).round() as i32;
    let vertical_compact = geometry.main_width <= (100.0 * geometry.scale).round() as i32
        && geometry.main_height > (180.0 * geometry.scale) as i32;
    let preferred_y = if vertical_compact {
        geometry.main_y + (geometry.main_height - hud_height) / 2
    } else if align_bottom {
        geometry.main_y + geometry.main_height - hud_height
    } else {
        geometry.main_y
    };
    let y = clamp(
        preferred_y,
        geometry.work_y,
        geometry.work_y + (geometry.work_height - hud_height).max(0),
    );
    (x, y, width.max(1), hud_height.max(1))
}

#[cfg(windows)]
fn set_sub_geometry(
    sub: &WebviewWindow,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};

    let hwnd = sub.hwnd().map_err(|err| err.to_string())?;
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            width.max(1),
            height.max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .map_err(|err| format!("调整副岛窗口失败: {err}"))
}

#[cfg(not(windows))]
fn set_sub_geometry(
    _sub: &WebviewWindow,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<(), String> {
    Err("副岛当前仅支持 Windows".to_string())
}

#[cfg(windows)]
fn show_window_no_activate(
    sub: &WebviewWindow,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, SW_SHOWNOACTIVATE,
        WS_EX_NOACTIVATE,
    };

    let hwnd = sub.hwnd().map_err(|err| err.to_string())?;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | (WS_EX_NOACTIVATE.0 as isize));
    }
    set_sub_geometry(sub, x, y, width, height)?;
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

#[cfg(not(windows))]
fn show_window_no_activate(
    sub: &WebviewWindow,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    set_sub_geometry(sub, x, y, width, height)
}

#[cfg(windows)]
fn hide_window(sub: &WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};

    if let Ok(hwnd) = sub.hwnd() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
fn hide_window(sub: &WebviewWindow) {
    let _ = sub.hide();
}

fn start_hide_timer(app: AppHandle, serial: u64, duration_ms: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(duration_ms));
        let state = app.state::<SubIslandState>();
        if state.serial() != serial {
            return;
        }
        if let Some(base) = state.base() {
            // A transient volume/notice HUD covered a persistent countdown or
            // alarm. Bring the persistent surface back instead of leaving the
            // island empty.
            let _ = present_internal(
                &app,
                base.payload,
                base.width,
                base.align_bottom,
                DEFAULT_DURATION_MS,
                true,
            );
            return;
        }
        state.mark_hidden();
        state.set_payload(None);
        if let Some(sub) = app.get_webview_window("sub-island") {
            hide_window(&sub);
        }
    });
}

fn present_internal(
    app: &AppHandle,
    payload: Value,
    width: f64,
    align_bottom: bool,
    duration_ms: u64,
    sticky: bool,
) -> Result<(), String> {
    let state = app.state::<SubIslandState>();
    let Some(main) = app.get_webview_window("main") else {
        return Ok(());
    };
    let Some(sub) = app.get_webview_window("sub-island") else {
        return Ok(());
    };
    if !main.is_visible().unwrap_or(false) {
        return Ok(());
    }

    if sticky {
        state.set_base(payload.clone(), width, align_bottom);
    }

    let geometry = screen_geometry(&main)?;
    let base_width = width.clamp(MIN_HUD_WIDTH, MAX_HUD_WIDTH);
    let duration = if sticky {
        0
    } else {
        duration_ms.clamp(600, 15_000)
    };
    let mut layout = state.layout();
    let was_visible = layout.visible;
    let was_sticky = layout.sticky;
    layout.base_width = base_width;
    layout.align_bottom = align_bottom;
    layout.duration_ms = duration;
    layout.sticky = sticky;
    if !was_visible || was_sticky != sticky {
        layout.hovered = false;
    }
    let effective_width = if layout.hovered {
        layout.hover_width
    } else {
        layout.base_width
    };
    let pixel_width =
        (effective_width.clamp(MIN_HUD_WIDTH, MAX_HUD_WIDTH) * geometry.scale).round() as i32;
    layout.left_side = choose_left_side(geometry, pixel_width);
    layout.visible = true;
    state.set_layout(layout);

    let (x, y, hud_width, hud_height) =
        sub_rect(geometry, pixel_width, layout.left_side, layout.align_bottom);

    let serial = state.bump();
    let mut payload = payload;
    if let Value::Object(map) = &mut payload {
        map.insert("_serial".to_string(), Value::from(serial));
        map.insert("durationMs".to_string(), Value::from(duration));
        map.insert("hoverExpanded".to_string(), Value::from(layout.hovered));
        map.insert("fresh".to_string(), Value::from(!was_visible));
        map.insert("sticky".to_string(), Value::from(sticky));
    }
    state.set_payload(Some(payload.clone()));
    let _ = app.emit_to("sub-island", "aura://sub-island", payload);

    if state.is_suspended() {
        // The card is covering this area. Keep the payload/base current and
        // let resume() bring the same surface back without a flash of stale
        // content.
        return Ok(());
    }

    show_window_no_activate(&sub, x, y, hud_width, hud_height)?;
    if !layout.hovered && !sticky {
        start_hide_timer(app.clone(), serial, duration);
    }
    Ok(())
}

pub fn present(
    app: &AppHandle,
    payload: Value,
    width: f64,
    align_bottom: bool,
    duration_ms: u64,
) -> Result<(), String> {
    present_internal(app, payload, width, align_bottom, duration_ms, false)
}

fn main_expands_up(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .map(|main| crate::placement::island_expands_up(&main))
        .unwrap_or(false)
}

pub fn present_sticky(app: &AppHandle, payload: Value, width: f64) -> Result<(), String> {
    present_internal(
        app,
        payload,
        width,
        main_expands_up(app),
        DEFAULT_DURATION_MS,
        true,
    )
}

pub fn show_volume_hud(app: &AppHandle, payload: Value) -> Result<(), String> {
    let state = app.state::<SubIslandState>();
    if state.main_hovering() {
        return Ok(());
    }
    // Never let a volume change cover a ringing / missed reminder. The payload
    // must be cleared when a HUD hides; otherwise current_kind() keeps saying
    // "reminder" after it was dismissed and every later volume HUD is skipped.
    if matches!(
        state.current_kind().as_deref(),
        Some("reminder") | Some("missed")
    ) {
        return Ok(());
    }
    present(
        app,
        payload,
        86.0,
        main_expands_up(app),
        DEFAULT_DURATION_MS,
    )
}

#[tauri::command]
pub fn show_sub_island(
    app: AppHandle,
    payload: Value,
    width: f64,
    align_bottom: Option<bool>,
    duration_ms: Option<u64>,
) -> Result<(), String> {
    let sticky = payload
        .get("sticky")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    present_internal(
        &app,
        payload,
        width,
        align_bottom.unwrap_or(false),
        duration_ms.unwrap_or(DEFAULT_DURATION_MS),
        sticky,
    )
}

#[tauri::command]
pub fn set_sub_island_align(
    state: tauri::State<'_, SubIslandState>,
    align_bottom: bool,
) -> Result<(), String> {
    state.set_align_bottom(align_bottom);
    Ok(())
}

#[tauri::command]
pub fn set_sub_island_hover(
    app: AppHandle,
    state: tauri::State<'_, SubIslandState>,
    hovered: bool,
    width: Option<f64>,
) -> Result<(), String> {
    let Some(main) = app.get_webview_window("main") else {
        return Ok(());
    };
    let Some(sub) = app.get_webview_window("sub-island") else {
        return Ok(());
    };
    let mut layout = state.layout();
    if !layout.visible {
        return Ok(());
    }
    layout.hovered = hovered;
    if hovered {
        if let Some(width) = width {
            layout.hover_width = width.clamp(MIN_HUD_WIDTH, MAX_HUD_WIDTH);
        }
    }
    let effective_width = if layout.hovered {
        layout.hover_width
    } else {
        layout.base_width
    };
    let geometry = screen_geometry(&main)?;
    let pixel_width =
        (effective_width.clamp(MIN_HUD_WIDTH, MAX_HUD_WIDTH) * geometry.scale).round() as i32;
    let (x, y, hud_width, hud_height) =
        sub_rect(geometry, pixel_width, layout.left_side, layout.align_bottom);
    state.set_layout(layout);
    set_sub_geometry(&sub, x, y, hud_width, hud_height)?;

    if hovered {
        // Keep the detail visible while the pointer is over it; bumping the
        // serial cancels any pending auto-hide timer.
        state.bump();
    } else if layout.sticky {
        // A countdown or a ringing reminder only leaves when the backend
        // clears it, never because the pointer moved away.
        state.bump();
    } else {
        let serial = state.bump();
        start_hide_timer(app, serial, HOVER_HIDE_MS);
    }
    Ok(())
}

#[tauri::command]
pub fn hide_sub_island(app: AppHandle) {
    hide(&app);
}

/// Tuck the sub island away while the big card is open. Persistent surfaces
/// (countdowns, ringing alerts) keep their base and return on resume(); a
/// transient volume/notice HUD is simply dismissed so it does not reappear
/// minutes later when the card closes.
#[tauri::command]
pub fn suspend_sub_island(app: AppHandle) {
    let state = app.state::<SubIslandState>();
    let layout = state.layout();
    if !layout.visible {
        state.set_suspended(false);
        return;
    }
    if !layout.sticky {
        hide(&app);
        return;
    }
    state.set_suspended(true);
    if let Some(sub) = app.get_webview_window("sub-island") {
        hide_window(&sub);
    }
}

/// Bring a suspended persistent surface back beside the compact capsule.
#[tauri::command]
pub fn resume_sub_island(app: AppHandle) {
    let state = app.state::<SubIslandState>();
    state.set_suspended(false);
    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    let Some(sub) = app.get_webview_window("sub-island") else {
        return;
    };
    let Ok(geometry) = screen_geometry(&main) else {
        return;
    };
    let mut layout = state.layout();
    if !layout.visible {
        return;
    }
    layout.align_bottom = main_expands_up(&app);
    let effective_width = if layout.hovered {
        layout.hover_width
    } else {
        layout.base_width
    };
    let pixel_width =
        (effective_width.clamp(MIN_HUD_WIDTH, MAX_HUD_WIDTH) * geometry.scale).round() as i32;
    layout.left_side = choose_left_side(geometry, pixel_width);
    state.set_layout(layout);
    let (x, y, hud_width, hud_height) =
        sub_rect(geometry, pixel_width, layout.left_side, layout.align_bottom);
    let _ = show_window_no_activate(&sub, x, y, hud_width, hud_height);
}

/// Keep a visible sub island beside the main capsule while it is being
/// dragged. Called from the native drag loop, so the follow stays smooth even
/// when pointer events are saturated.
pub fn reposition(app: &AppHandle) {
    let state = app.state::<SubIslandState>();
    if state.is_suspended() {
        return;
    }
    let layout = state.layout();
    if !layout.visible {
        return;
    }
    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    let Some(sub) = app.get_webview_window("sub-island") else {
        return;
    };
    let Ok(geometry) = screen_geometry(&main) else {
        return;
    };
    let mut layout = layout;
    layout.align_bottom = main_expands_up(app);
    let effective_width = if layout.hovered {
        layout.hover_width
    } else {
        layout.base_width
    };
    let pixel_width =
        (effective_width.clamp(MIN_HUD_WIDTH, MAX_HUD_WIDTH) * geometry.scale).round() as i32;
    layout.left_side = choose_left_side(geometry, pixel_width);
    state.set_layout(layout);
    let (x, y, hud_width, hud_height) =
        sub_rect(geometry, pixel_width, layout.left_side, layout.align_bottom);
    let _ = set_sub_geometry(&sub, x, y, hud_width, hud_height);
}

#[tauri::command]
pub fn get_sub_island_state(state: tauri::State<'_, SubIslandState>) -> SubIslandStateView {
    SubIslandStateView {
        payload: state.payload(),
    }
}

pub fn hide(app: &AppHandle) {
    let Some(sub) = app.get_webview_window("sub-island") else {
        return;
    };
    let state = app.state::<SubIslandState>();
    state.bump();
    state.set_suspended(false);
    state.clear_base();
    state.mark_hidden();
    state.set_payload(None);
    hide_window(&sub);
}

pub fn hide_persistent(app: &AppHandle) {
    hide(app);
}
