use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const ISLAND_MARGIN: f64 = 8.0;
const CENTER_SNAP_DISTANCE: f64 = 100.0;
const EDGE_SNAP_DISTANCE: f64 = 100.0;
const HORIZONTAL_WIDTH: f64 = 300.0;
const HORIZONTAL_HEIGHT: f64 = 36.0;
const HOVER_WIDTH: f64 = 600.0;
const HOVER_HEIGHT: f64 = 156.0;
const DRAG_FRAME: Duration = Duration::from_millis(8);
const DRAG_TIMEOUT: Duration = Duration::from_secs(60);
const TOPMOST_CHECK_INTERVAL: Duration = Duration::from_millis(1_500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IslandMode {
    Free,
    Top,
    Bottom,
}

impl Default for IslandMode {
    fn default() -> Self {
        Self::Top
    }
}

impl IslandMode {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "free" => Some(Self::Free),
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }
}

/// The compact pill's top-left corner in physical screen pixels. This is the
/// placement that gets saved; the main window is a fixed 600 × 156 card window
/// that is moved around the pill as needed.
#[derive(Clone, Copy, Debug)]
struct CompactPlacement {
    mode: IslandMode,
    x: i32,
    y: i32,
}

impl Default for CompactPlacement {
    fn default() -> Self {
        Self {
            mode: IslandMode::Top,
            x: 0,
            y: 0,
        }
    }
}

pub struct IslandPlacement(Mutex<CompactPlacement>);

impl Default for IslandPlacement {
    fn default() -> Self {
        Self(Mutex::new(CompactPlacement::default()))
    }
}

impl IslandPlacement {
    fn get(&self) -> CompactPlacement {
        *self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set(&self, placement: CompactPlacement) {
        *self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = placement;
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementInfo {
    pub mode: &'static str,
    /// Compact pill top-left (physical pixels).
    pub x: i32,
    pub y: i32,
    /// Compact pill size in logical pixels.
    pub width: f64,
    pub height: f64,
    pub vertical: bool,
    /// Whether the 600 × 156 card extends above the pill. The sub island uses
    /// the same alignment so it always sits beside the capsule.
    pub expand_up: bool,
    /// Where the pill sits inside the card window, in logical pixels. The
    /// webview draws the pill at this offset.
    pub offset_x: f64,
    pub offset_y: f64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragOutcome {
    pub mode: &'static str,
    pub x: i32,
    pub y: i32,
    pub width: f64,
    pub height: f64,
    pub vertical: bool,
    pub expand_up: bool,
    pub snapped: bool,
    pub offset_x: f64,
    pub offset_y: f64,
}

#[derive(Clone, Copy, Debug)]
struct WorkArea {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl WorkArea {
    fn bottom(self) -> i32 {
        self.y + self.height
    }

    fn center_x(self) -> i32 {
        self.x + self.width / 2
    }
}

#[derive(Clone, Copy, Debug)]
struct ScreenInfo {
    work: WorkArea,
    scale: f64,
}

fn work_area(monitor: &tauri::Monitor) -> WorkArea {
    let area = monitor.work_area();
    WorkArea {
        x: area.position.x,
        y: area.position.y,
        width: area.size.width as i32,
        height: area.size.height as i32,
    }
}

fn monitor_for(window: &WebviewWindow) -> Result<tauri::Monitor, String> {
    window
        .current_monitor()
        .map_err(|err| err.to_string())?
        .or(window.primary_monitor().map_err(|err| err.to_string())?)
        .ok_or_else(|| "无法确定当前屏幕".to_string())
}

fn primary_monitor_for(window: &WebviewWindow) -> Result<tauri::Monitor, String> {
    window
        .primary_monitor()
        .map_err(|err| err.to_string())?
        .or(window.current_monitor().map_err(|err| err.to_string())?)
        .ok_or_else(|| "无法确定主屏幕".to_string())
}

fn screen_info(window: &WebviewWindow) -> Result<ScreenInfo, String> {
    let monitor = monitor_for(window)?;
    Ok(ScreenInfo {
        work: work_area(&monitor),
        scale: monitor.scale_factor(),
    })
}

fn logical_to_physical(value: f64, scale: f64) -> i32 {
    (value * scale).round() as i32
}

fn pill_pixel_size(scale: f64) -> (i32, i32) {
    (
        logical_to_physical(HORIZONTAL_WIDTH, scale),
        logical_to_physical(HORIZONTAL_HEIGHT, scale),
    )
}

fn card_pixel_size(scale: f64) -> (i32, i32) {
    (
        logical_to_physical(HOVER_WIDTH, scale),
        logical_to_physical(HOVER_HEIGHT, scale),
    )
}

fn clamp(value: i32, min: i32, max: i32) -> i32 {
    value.max(min).min(max.max(min))
}

fn centered_x(work: WorkArea, width: i32) -> i32 {
    work.x + (work.width - width).max(0) / 2
}

fn max_x(work: WorkArea, width: i32) -> i32 {
    work.x + (work.width - width).max(0)
}

fn max_y(work: WorkArea, height: i32) -> i32 {
    work.y + (work.height - height).max(0)
}

fn margin_px(scale: f64) -> i32 {
    (ISLAND_MARGIN * scale).round() as i32
}

/// Cards expand down by default. Only when there is not enough room below the
/// pill (or when the user docks at the bottom) does the card flip above it.
fn should_expand_up(compact: CompactPlacement, work: WorkArea, scale: f64) -> bool {
    let compact_h = logical_to_physical(HORIZONTAL_HEIGHT, scale);
    let card_h = logical_to_physical(HOVER_HEIGHT, scale);
    let down_room = work.bottom() - compact.y;
    let up_room = compact.y + compact_h - work.y;
    match compact.mode {
        IslandMode::Bottom => true,
        IslandMode::Top => false,
        IslandMode::Free => {
            if down_room >= card_h {
                false
            } else if up_room >= card_h {
                true
            } else {
                up_room > down_room
            }
        }
    }
}

/// Screen rectangle of the fixed 600 × 156 native window that hosts both the
/// compact pill and the expanded card. The card is kept inside the work area;
/// the pill moves inside it when the island is close to a screen edge.
fn card_window_rect(compact: CompactPlacement, work: WorkArea, scale: f64) -> (i32, i32, i32, i32) {
    let (pill_w, pill_h) = pill_pixel_size(scale);
    let (card_w, card_h) = card_pixel_size(scale);
    let x = compact.x + pill_w / 2 - card_w / 2;
    let x = clamp(x, work.x, max_x(work, card_w));
    let mut y = if should_expand_up(compact, work, scale) {
        compact.y + pill_h - card_h
    } else {
        compact.y
    };
    y = clamp(y, work.y, max_y(work, card_h));
    (x, y, card_w, card_h)
}

fn window_offset(compact: CompactPlacement, rect: (i32, i32, i32, i32)) -> (i32, i32) {
    (compact.x - rect.0, compact.y - rect.1)
}

fn compact_anchor(
    mode: IslandMode,
    stored_x: i32,
    stored_y: i32,
    work: WorkArea,
    width: i32,
    height: i32,
    scale: f64,
) -> (i32, i32) {
    let margin = margin_px(scale);
    match mode {
        IslandMode::Top => (
            centered_x(work, width),
            clamp(work.y + margin, work.y, max_y(work, height)),
        ),
        IslandMode::Bottom => (
            centered_x(work, width),
            clamp(work.bottom() - height - margin, work.y, max_y(work, height)),
        ),
        IslandMode::Free => (
            clamp(stored_x, work.x, max_x(work, width)),
            clamp(stored_y, work.y, max_y(work, height)),
        ),
    }
}

fn placement_info(
    mode: IslandMode,
    x: i32,
    y: i32,
    expand_up: bool,
    offset: (i32, i32),
    scale: f64,
) -> PlacementInfo {
    PlacementInfo {
        mode: mode.as_str(),
        x,
        y,
        width: HORIZONTAL_WIDTH,
        height: HORIZONTAL_HEIGHT,
        vertical: false,
        expand_up,
        offset_x: offset.0 as f64 / scale,
        offset_y: offset.1 as f64 / scale,
    }
}

fn pill_screen_rect(compact: CompactPlacement, scale: f64) -> (i32, i32, i32, i32) {
    let (width, height) = pill_pixel_size(scale);
    (compact.x, compact.y, width, height)
}

#[cfg(windows)]
fn set_hwnd_region(
    hwnd: windows::Win32::Foundation::HWND,
    rect: Option<(i32, i32, i32, i32)>,
) -> Result<(), String> {
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn, HGDIOBJ};

    let region = match rect {
        Some((x, y, width, height)) => {
            let hrgn = unsafe { CreateRectRgn(x, y, x + width.max(1), y + height.max(1)) };
            if hrgn.is_invalid() {
                return Err("创建主岛点击区域失败".to_string());
            }
            Some(hrgn)
        }
        None => None,
    };
    // SetWindowRgn takes ownership of the region on success.
    let result = unsafe { SetWindowRgn(hwnd, region, true) };
    if result == 0 {
        if let Some(hrgn) = region {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(hrgn.0));
            }
        }
        return Err("设置主岛点击区域失败".to_string());
    }
    Ok(())
}

#[cfg(windows)]
fn set_window_region(
    window: &WebviewWindow,
    rect: Option<(i32, i32, i32, i32)>,
) -> Result<(), String> {
    let hwnd = window.hwnd().map_err(|err| err.to_string())?;
    set_hwnd_region(hwnd, rect)
}

#[cfg(not(windows))]
fn set_window_region(
    _window: &WebviewWindow,
    _rect: Option<(i32, i32, i32, i32)>,
) -> Result<(), String> {
    Err("主岛窗口区域当前仅支持 Windows".to_string())
}

fn set_pill_region(window: &WebviewWindow, offset: (i32, i32), scale: f64) -> Result<(), String> {
    let width = logical_to_physical(HORIZONTAL_WIDTH, scale);
    let height = logical_to_physical(HORIZONTAL_HEIGHT, scale);
    set_window_region(window, Some((offset.0, offset.1, width, height)))
}

/// Sets up the card-sized native window. The old implementation made the
/// window larger than the whole desktop so the card could never clip; WebView2
/// had to composite that transparent surface every frame, which kept a
/// resident CPU and GPU load even when the island was idle. The window is now
/// exactly 600 × 156 logical pixels and is moved with the pill instead.
pub fn init_huge_window(window: &WebviewWindow) -> Result<(), String> {
    let monitor = primary_monitor_for(window)?;
    let scale = monitor.scale_factor();
    let work = work_area(&monitor);
    let (pill_width, pill_height) = pill_pixel_size(scale);
    let compact = CompactPlacement {
        mode: IslandMode::Top,
        x: centered_x(work, pill_width),
        y: clamp(work.y + margin_px(scale), work.y, max_y(work, pill_height)),
    };
    let (window_x, window_y, window_w, window_h) = card_window_rect(compact, work, scale);
    set_window_geometry(window, window_x, window_y, window_w, window_h)?;
    let offset = window_offset(compact, (window_x, window_y, window_w, window_h));
    set_pill_region(window, offset, scale)?;
    window.app_handle().state::<IslandPlacement>().set(compact);
    Ok(())
}

#[cfg(windows)]
fn set_window_geometry(
    window: &WebviewWindow,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};

    let hwnd = window.hwnd().map_err(|err| err.to_string())?;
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
    .map_err(|err| format!("调整主岛窗口失败: {err}"))
}

#[cfg(not(windows))]
fn set_window_geometry(
    _window: &WebviewWindow,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) -> Result<(), String> {
    Err("窗口定位当前仅支持 Windows".to_string())
}

fn current_geometry(window: &WebviewWindow) -> Result<(i32, i32, i32, i32), String> {
    let position = window.outer_position().map_err(|err| err.to_string())?;
    let size = window.outer_size().map_err(|err| err.to_string())?;
    Ok((
        position.x,
        position.y,
        size.width.max(1) as i32,
        size.height.max(1) as i32,
    ))
}

fn place_compact(
    window: &WebviewWindow,
    placement: &IslandPlacement,
    mode: IslandMode,
    x: f64,
    y: f64,
) -> Result<PlacementInfo, String> {
    let info = screen_info(window)?;
    let (pixel_width, pixel_height) = pill_pixel_size(info.scale);
    let (x, y) = compact_anchor(
        mode,
        x.round() as i32,
        y.round() as i32,
        info.work,
        pixel_width,
        pixel_height,
        info.scale,
    );
    let compact = CompactPlacement { mode, x, y };
    placement.set(compact);

    let rect = card_window_rect(compact, info.work, info.scale);
    if current_geometry(window).ok() != Some(rect) {
        set_window_geometry(window, rect.0, rect.1, rect.2, rect.3)?;
    }
    let offset = window_offset(compact, rect);
    set_pill_region(window, offset, info.scale)?;
    disable_native_frame(window);
    Ok(placement_info(
        mode,
        x,
        y,
        should_expand_up(compact, info.work, info.scale),
        offset,
        info.scale,
    ))
}

#[tauri::command]
pub fn sync_island_layout(
    window: WebviewWindow,
    placement: tauri::State<'_, IslandPlacement>,
) -> Result<PlacementInfo, String> {
    let compact = placement.get();
    place_compact(
        &window,
        placement.inner(),
        compact.mode,
        compact.x as f64,
        compact.y as f64,
    )
}

/// Opening the card swaps the window's click-through region from the pill to
/// the whole 600 × 156 window. The native window itself never moves on hover.
#[tauri::command]
pub fn set_island_hovering(window: WebviewWindow, hovering: bool) -> Result<(), String> {
    if let Some(sub_state) = window
        .app_handle()
        .try_state::<crate::sub_island::SubIslandState>()
    {
        sub_state.set_main_hovering(hovering);
    }
    let info = screen_info(&window)?;
    let compact = window.app_handle().state::<IslandPlacement>().get();
    let rect = if hovering {
        let (width, height) = card_pixel_size(info.scale);
        (0, 0, width, height)
    } else {
        let window_rect = current_geometry(&window)?;
        let offset = window_offset(compact, window_rect);
        let (width, height) = pill_pixel_size(info.scale);
        (offset.0, offset.1, width, height)
    };
    disable_native_frame(&window);
    set_window_region(&window, Some(rect))
}

#[tauri::command]
pub fn restore_island_placement(
    window: WebviewWindow,
    placement: tauri::State<'_, IslandPlacement>,
    mode: String,
    x: f64,
    y: f64,
) -> Result<PlacementInfo, String> {
    let mode = IslandMode::parse(&mode).ok_or_else(|| "无效的停靠位置".to_string())?;
    place_compact(&window, placement.inner(), mode, x, y)
}

#[tauri::command]
pub fn apply_island_placement(
    window: WebviewWindow,
    placement: tauri::State<'_, IslandPlacement>,
    mode: String,
    x: f64,
    y: f64,
    animate: Option<bool>,
    snap: Option<bool>,
) -> Result<PlacementInfo, String> {
    let _ = (animate, snap);
    let mode = IslandMode::parse(&mode).ok_or_else(|| "无效的停靠位置".to_string())?;
    let info = place_compact(&window, placement.inner(), mode, x, y)?;
    crate::sub_island::reposition(window.app_handle());
    Ok(info)
}

#[tauri::command]
pub fn panel_expand_direction(
    window: WebviewWindow,
    placement: tauri::State<'_, IslandPlacement>,
    height: f64,
) -> Result<bool, String> {
    let _ = height;
    let info = screen_info(&window)?;
    let compact = placement.get();
    Ok(should_expand_up(compact, info.work, info.scale))
}

#[cfg(windows)]
fn cursor_position() -> Result<(i32, i32), String> {
    let mut point = windows::Win32::Foundation::POINT { x: 0, y: 0 };
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point) }
        .map_err(|err| format!("无法读取鼠标位置: {err}"))?;
    Ok((point.x, point.y))
}

#[cfg(windows)]
fn is_left_button_down() -> bool {
    (unsafe {
        windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(
            windows::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON.0 as i32,
        )
    } as u16
        & 0x8000)
        != 0
}

/// Where a dropped pill lands. Near the top-centre or bottom-centre it docks
/// (mode `top` / `bottom`) with the same 8 px margin the mode uses on restore;
/// near the exact middle it snaps to the centre; the left / right edges and
/// off-centre top / bottom edges never snap, so a pill released there stays
/// where the user dropped it.
fn snap_drop_position(
    desired_pill_x: i32,
    desired_pill_y: i32,
    work: WorkArea,
    pill_width: i32,
    pill_height: i32,
    scale: f64,
) -> (IslandMode, i32, i32, bool) {
    let snap = (CENTER_SNAP_DISTANCE * scale).round() as i32;
    let edge_snap = (EDGE_SNAP_DISTANCE * scale).round() as i32;
    let margin = margin_px(scale);
    let pill_center_x = desired_pill_x + pill_width / 2;
    let center_x = work.center_x();
    let near_middle_x = (pill_center_x - center_x).abs() <= snap;

    if near_middle_x && desired_pill_y - work.y <= edge_snap {
        let x = centered_x(work, pill_width);
        let y = clamp(work.y + margin, work.y, max_y(work, pill_height));
        return (IslandMode::Top, x, y, true);
    }
    let pill_bottom = desired_pill_y + pill_height;
    if near_middle_x && work.bottom() - pill_bottom <= edge_snap {
        let x = centered_x(work, pill_width);
        let y = clamp(
            work.bottom() - pill_height - margin,
            work.y,
            max_y(work, pill_height),
        );
        return (IslandMode::Bottom, x, y, true);
    }

    let pill_center_y = desired_pill_y + pill_height / 2;
    let center_y = work.y + work.height / 2;
    let near_center = near_middle_x && (pill_center_y - center_y).abs() <= snap;
    if near_center {
        let x = centered_x(work, pill_width);
        let y = work.y + (work.height - pill_height).max(0) / 2;
        (
            IslandMode::Free,
            x,
            clamp(y, work.y, max_y(work, pill_height)),
            true,
        )
    } else {
        (IslandMode::Free, desired_pill_x, desired_pill_y, false)
    }
}

#[cfg(windows)]
fn drag_outcome(window: &WebviewWindow, compact: CompactPlacement) -> Result<DragOutcome, String> {
    let info = screen_info(window)?;
    let scale = info.scale;
    let work = info.work;
    let (start_cursor_x, start_cursor_y) = cursor_position()?;
    let (pill_width, pill_height) = pill_pixel_size(scale);
    let start_pill_x = compact.x;
    let start_pill_y = compact.y;
    let placement = window.app_handle().state::<IslandPlacement>();
    let started = Instant::now();
    let sub_app = window.app_handle().clone();
    let mut last_pill = (start_pill_x, start_pill_y);
    let mut last_window = card_window_rect(compact, work, scale);
    let mut last_offset = window_offset(compact, last_window);
    let mut last_sub_sync = Instant::now() - Duration::from_millis(40);

    // Keep the native window around the pill while dragging, so the compact
    // WebView surface never has to cover the desktop. The region stays at the
    // pill, and the sub island is re-aligned to the moving capsule.
    let _ = set_window_geometry(
        window,
        last_window.0,
        last_window.1,
        last_window.2,
        last_window.3,
    );
    let _ = set_pill_region(window, last_offset, scale);

    while is_left_button_down() && started.elapsed() < DRAG_TIMEOUT {
        let (cursor_x, cursor_y) = cursor_position()?;
        let pill_x = clamp(
            start_pill_x + cursor_x - start_cursor_x,
            work.x,
            max_x(work, pill_width),
        );
        let pill_y = clamp(
            start_pill_y + cursor_y - start_cursor_y,
            work.y,
            max_y(work, pill_height),
        );
        if (pill_x, pill_y) != last_pill
            || last_window
                != card_window_rect(
                    CompactPlacement {
                        mode: IslandMode::Free,
                        x: pill_x,
                        y: pill_y,
                    },
                    work,
                    scale,
                )
        {
            last_pill = (pill_x, pill_y);
            let dragging = CompactPlacement {
                mode: IslandMode::Free,
                x: pill_x,
                y: pill_y,
            };
            let rect = card_window_rect(dragging, work, scale);
            if rect != last_window {
                let _ = set_window_geometry(window, rect.0, rect.1, rect.2, rect.3);
                last_window = rect;
            }
            let offset = window_offset(dragging, rect);
            if offset != last_offset {
                let _ = set_pill_region(window, offset, scale);
                last_offset = offset;
            }
            placement.set(dragging);
            let _ = window.emit(
                "aura://island-drag-move",
                serde_json::json!({
                    "x": pill_x,
                    "y": pill_y,
                    "offsetX": offset.0 as f64 / scale,
                    "offsetY": offset.1 as f64 / scale,
                    "mode": "free",
                    "snapped": false,
                }),
            );
            if last_sub_sync.elapsed() >= Duration::from_millis(32) {
                crate::sub_island::reposition(&sub_app);
                last_sub_sync = Instant::now();
            }
        }
        std::thread::sleep(DRAG_FRAME);
    }

    // Use the cursor's intended position for snapping so a quick release near
    // the middle still counts.
    let (end_cursor_x, end_cursor_y) = cursor_position()?;
    let desired_pill_x = clamp(
        start_pill_x + end_cursor_x - start_cursor_x,
        work.x,
        max_x(work, pill_width),
    );
    let desired_pill_y = clamp(
        start_pill_y + end_cursor_y - start_cursor_y,
        work.y,
        max_y(work, pill_height),
    );

    let (mode, x, y, snapped) = snap_drop_position(
        desired_pill_x,
        desired_pill_y,
        work,
        pill_width,
        pill_height,
        scale,
    );

    let outcome = CompactPlacement { mode, x, y };
    placement.set(outcome);
    let rect = card_window_rect(outcome, work, scale);
    if rect != last_window {
        let _ = set_window_geometry(window, rect.0, rect.1, rect.2, rect.3);
    }
    let offset = window_offset(outcome, rect);
    let _ = set_pill_region(window, offset, scale);
    crate::sub_island::reposition(&sub_app);
    let _ = window.emit(
        "aura://island-drag-move",
        serde_json::json!({
            "x": x,
            "y": y,
            "offsetX": offset.0 as f64 / scale,
            "offsetY": offset.1 as f64 / scale,
            "mode": mode.as_str(),
            "snapped": snapped,
        }),
    );

    Ok(DragOutcome {
        mode: mode.as_str(),
        x,
        y,
        width: HORIZONTAL_WIDTH,
        height: HORIZONTAL_HEIGHT,
        vertical: false,
        expand_up: should_expand_up(outcome, work, scale),
        snapped,
        offset_x: offset.0 as f64 / scale,
        offset_y: offset.1 as f64 / scale,
    })
}

#[cfg(not(windows))]
fn drag_outcome(
    _window: &WebviewWindow,
    _compact: CompactPlacement,
) -> Result<DragOutcome, String> {
    Err("拖动主岛当前仅支持 Windows".to_string())
}

#[tauri::command]
pub async fn drag_island(window: WebviewWindow) -> Result<DragOutcome, String> {
    let compact = window.app_handle().state::<IslandPlacement>().get();
    tauri::async_runtime::spawn_blocking(move || drag_outcome(&window, compact))
        .await
        .map_err(|err| err.to_string())?
}

/// Cursor containment for the hover watchdog: check the real card / pill
/// rect, not the window rectangle.
#[tauri::command]
pub fn island_contains_cursor(window: WebviewWindow) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let (cursor_x, cursor_y) = cursor_position()?;
        let info = screen_info(&window)?;
        let compact = window.app_handle().state::<IslandPlacement>().get();
        let hovering = window
            .app_handle()
            .try_state::<crate::sub_island::SubIslandState>()
            .is_some_and(|state| state.is_main_hovering());
        let (left, top, width, height) = if hovering {
            current_geometry(&window)?
        } else {
            pill_screen_rect(compact, info.scale)
        };
        Ok(cursor_x >= left
            && cursor_x < left + width
            && cursor_y >= top
            && cursor_y < top + height)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        Err("读取鼠标位置当前仅支持 Windows".to_string())
    }
}

/// The pill (hovering == false) or the expanded card (hovering == true) in
/// screen coordinates, used by the sub island to pick a side.
pub fn island_rect(window: &WebviewWindow, hovering: bool) -> Result<(i32, i32, i32, i32), String> {
    let info = screen_info(window)?;
    let compact = window.app_handle().state::<IslandPlacement>().get();
    Ok(if hovering {
        current_geometry(window)?
    } else {
        pill_screen_rect(compact, info.scale)
    })
}

pub fn island_expands_up(window: &WebviewWindow) -> bool {
    let Ok(info) = screen_info(window) else {
        return false;
    };
    let compact = window.app_handle().state::<IslandPlacement>().get();
    should_expand_up(compact, info.work, info.scale)
}

/// tao keeps `WS_CAPTION` on undecorated windows, so the moment the main
/// window loses activation (for example after switching to another app) DWM
/// paints its native caption and border. The webview is transparent, so that
/// frame shows through as a light title bar/border around the island.
pub fn disable_native_frame(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        use windows::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY,
        };
        use windows::Win32::Graphics::Gdi::{
            RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_CAPTION,
            WS_EX_NOACTIVATE, WS_EX_TRANSPARENT, WS_SYSMENU,
        };

        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let wanted = ex | WS_EX_NOACTIVATE.0 as isize | WS_EX_TRANSPARENT.0 as isize;
            if wanted != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted);
            }
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let wanted_style = style & !(WS_CAPTION.0 as isize) & !(WS_SYSMENU.0 as isize);
            if wanted_style != style {
                SetWindowLongPtrW(hwnd, GWL_STYLE, wanted_style);
            }
        }
        let policy = DWMNCRP_DISABLED;
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                &policy as *const _ as *const core::ffi::c_void,
                std::mem::size_of_val(&policy) as u32,
            )
        };
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = RedrawWindow(
                Some(hwnd),
                None,
                None,
                RDW_FRAME | RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// Re-asserts topmost when another window that is also topmost is covering
/// the island. A browser / game / WPF overlay can otherwise be placed above
/// us and the island looks like it lost its always-on-top bit. We only touch
/// the z-order when an actual visible, topmost, non-Aura window above us
/// intersects the island.
#[cfg(windows)]
fn keep_topmost(app: &AppHandle) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::IsRectEmpty;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
        SetWindowPos, GWL_EXSTYLE, GW_HWNDPREV, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, WS_EX_TOPMOST,
    };

    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    if !main.is_visible().unwrap_or(false) {
        return;
    }
    let Ok(hwnd) = main.hwnd() else {
        return;
    };
    let mut main_rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut main_rect) }.is_err() {
        return;
    }
    let main_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    let still_topmost = main_style & (WS_EX_TOPMOST.0 as isize) != 0;

    let mut above = unsafe { GetWindow(hwnd, GW_HWNDPREV) }.unwrap_or_default();
    let mut occluded = false;
    while !above.is_invalid() {
        let visible = unsafe { IsWindowVisible(above).as_bool() };
        if visible {
            let ex = unsafe { GetWindowLongPtrW(above, GWL_EXSTYLE) };
            if ex & (WS_EX_TOPMOST.0 as isize) != 0 {
                let mut pid = 0u32;
                unsafe {
                    GetWindowThreadProcessId(above, Some(&mut pid));
                }
                if pid == std::process::id() {
                    // The sub island and our own panels are allowed above the
                    // main window; that is not an occlusion problem.
                    above = match unsafe { GetWindow(above, GW_HWNDPREV) } {
                        Ok(next) if !next.is_invalid() && next != above => next,
                        _ => break,
                    };
                    continue;
                }
                let mut rect = RECT::default();
                let non_empty = unsafe {
                    GetWindowRect(above, &mut rect).is_ok() && !IsRectEmpty(&rect).as_bool()
                };
                if non_empty
                    && rect.left < main_rect.right
                    && rect.right > main_rect.left
                    && rect.top < main_rect.bottom
                    && rect.bottom > main_rect.top
                {
                    occluded = true;
                    break;
                }
            }
        }
        above = match unsafe { GetWindow(above, GW_HWNDPREV) } {
            Ok(next) if !next.is_invalid() && next != above => next,
            _ => break,
        };
    }

    if occluded || !still_topmost {
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
    }
}

pub fn start_topmost_keeper(app: AppHandle) {
    #[cfg(windows)]
    std::thread::spawn(move || loop {
        std::thread::sleep(TOPMOST_CHECK_INTERVAL);
        keep_topmost(&app);
    });
    #[cfg(not(windows))]
    let _ = app;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work() -> WorkArea {
        WorkArea {
            x: 0,
            y: 0,
            width: 2560,
            height: 1400,
        }
    }

    #[test]
    fn snaps_only_near_the_middle() {
        let work = work();
        // 50 px right / 40 px below the exact centre.
        let (mode, x, y, snapped) = snap_drop_position(1180, 722, work, 300, 36, 1.0);
        assert!(snapped);
        assert_eq!(mode, IslandMode::Free);
        assert_eq!((x, y), (1130, 682));
    }

    #[test]
    fn snaps_to_top_and_bottom_center() {
        let work = work();
        let (mode, x, y, snapped) = snap_drop_position(1180, 60, work, 300, 36, 1.0);
        assert!(snapped);
        assert_eq!(mode, IslandMode::Top);
        assert_eq!((x, y), (1130, 8));

        let (mode, x, y, snapped) = snap_drop_position(1210, 1310, work, 300, 36, 1.0);
        assert!(snapped);
        assert_eq!(mode, IslandMode::Bottom);
        assert_eq!((x, y), (1130, 1356));
    }

    #[test]
    fn snaps_to_top_and_bottom_center_at_scaled_dpi() {
        let work = WorkArea {
            x: 0,
            y: 0,
            width: 3840,
            height: 2100,
        };
        // 1.5× scale: thresholds are 150 px, margin is 12 px.
        let (mode, x, y, snapped) = snap_drop_position(1800, 50, work, 450, 54, 1.5);
        assert!(snapped);
        assert_eq!(mode, IslandMode::Top);
        assert_eq!((x, y), (1695, 12));

        let (mode, x, y, snapped) = snap_drop_position(1800, 2030, work, 450, 54, 1.5);
        assert!(snapped);
        assert_eq!(mode, IslandMode::Bottom);
        assert_eq!((x, y), (1695, 2034));
    }

    #[test]
    fn does_not_snap_at_side_edges_or_corners() {
        let work = work();
        for (x, y) in [
            (0, 8),       // top-left corner
            (2260, 8),    // top-right corner
            (0, 1356),    // bottom-left corner
            (2260, 1356), // bottom-right corner
            (0, 682),     // left edge, vertically centred
            (2260, 682),  // right edge, vertically centred
            (1130, 150),  // centered x, too far from the top edge
            (1130, 1200), // centered x, too far from the bottom edge
            (1029, 8),    // top edge, just outside the middle x radius
            (1231, 1356), // bottom edge, just outside the middle x radius
        ] {
            let (mode, sx, sy, snapped) = snap_drop_position(x, y, work, 300, 36, 1.0);
            assert!(!snapped, "position ({x}, {y}) must not snap");
            assert_eq!(mode, IslandMode::Free);
            assert_eq!((sx, sy), (x, y));
        }
    }

    #[test]
    fn outside_the_middle_radius_stays_free() {
        let work = work();
        let (_, x, y, snapped) = snap_drop_position(1231, 682, work, 300, 36, 1.0);
        assert!(!snapped);
        assert_eq!((x, y), (1231, 682));
    }
}
