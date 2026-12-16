mod active_window;
mod app_volume;
mod audio_meter;
mod audio_session;
mod audio_spectrum;
mod bilibili_selected;
#[cfg(feature = "dev-ai-balance")]
mod dev_balance;
mod hid_battery;
mod kugou;
mod kugou_lyrics;
mod kugou_metadata;
mod kugou_timeline;
mod media;
mod netease;
mod notes;
mod panel_window;
mod placement;
mod reminder_sound;
mod reminders;
mod secure_store;
mod sub_island;
mod system_volume;
mod volume_hud;
mod volume_shortcuts;

use std::time::{Duration, Instant};
#[cfg(windows)]
use windows::core::BOOL;
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, WebviewWindow, WindowEvent,
};

#[cfg(windows)]
type SubclassProc =
    unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT;

#[cfg(windows)]
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: HWND, proc: SubclassProc, id: usize, data: usize) -> BOOL;
    fn DefSubclassProc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
}

#[cfg(windows)]
unsafe extern "system" fn suppress_erase(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    const WM_ERASEBKGND: u32 = 0x0014;
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
fn install_erase_suppressor(window: &WebviewWindow) {
    if let Ok(hwnd) = window.hwnd() {
        unsafe {
            let _ = SetWindowSubclass(hwnd, suppress_erase, 1, 0);
        }
    }
}

#[cfg(not(windows))]
fn install_erase_suppressor(_window: &WebviewWindow) {}

/// Makes the window's client area DWM-transparent. WebView2's transparent
/// pixels then show the desktop instead of the window's default light client
/// background, which is what produced the rectangular box around the
/// CSS-rounded capsule. The window region stays rectangular so CSS keeps its
/// antialiased pill edges.
#[cfg(windows)]
fn enable_dwm_transparency(window: &WebviewWindow) {
    use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
    use windows::Win32::UI::Controls::MARGINS;

    if let Ok(hwnd) = window.hwnd() {
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        unsafe {
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    }
}

#[cfg(not(windows))]
fn enable_dwm_transparency(_window: &WebviewWindow) {}

#[cfg(windows)]
fn prime_dwm_transparency(window: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
    use windows::Win32::Graphics::Gdi::{
        RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE,
        RDW_UPDATENOW,
    };
    use windows::Win32::UI::Controls::MARGINS;
    use windows::Win32::UI::WindowsAndMessaging::IsWindow;

    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let hwnd_value = hwnd.0 as isize;
    // Run on a separate thread even before show: DWM calls made on the UI
    // thread can be overwritten by tao's pending window messages.
    let _ = std::thread::spawn(move || {
        let hwnd = HWND(hwnd_value as *mut core::ffi::c_void);
        if !unsafe { IsWindow(Some(hwnd)).as_bool() } {
            return;
        }
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
        unsafe {
            let _ = RedrawWindow(
                Some(hwnd),
                None,
                None,
                RDW_FRAME | RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW | RDW_ALLCHILDREN,
            );
        }
    })
    .join();
}

#[cfg(not(windows))]
fn prime_dwm_transparency(_window: &WebviewWindow) {}

#[cfg(windows)]
fn queue_dwm_transparency(window: WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
    use windows::Win32::Graphics::Gdi::{
        RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE,
        RDW_UPDATENOW,
    };
    use windows::Win32::UI::Controls::MARGINS;
    use windows::Win32::UI::WindowsAndMessaging::IsWindow;

    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let hwnd_value = hwnd.0 as isize;
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_value as *mut core::ffi::c_void);
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        for delay in [200u64, 400, 600, 800, 1_000] {
            std::thread::sleep(Duration::from_millis(delay));
            if !unsafe { IsWindow(Some(hwnd)).as_bool() } {
                return;
            }
            let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
            unsafe {
                let _ = RedrawWindow(
                    Some(hwnd),
                    None,
                    None,
                    RDW_FRAME
                        | RDW_INVALIDATE
                        | RDW_ERASE
                        | RDW_UPDATENOW
                        | RDW_ALLCHILDREN,
                );
            }
        }
    });
}

#[cfg(not(windows))]
fn queue_dwm_transparency(_window: WebviewWindow) {}

#[cfg(windows)]
fn start_transparency_keeper(window: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
    use windows::Win32::Graphics::Gdi::{
        RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE,
        RDW_UPDATENOW,
    };
    use windows::Win32::UI::Controls::MARGINS;
    use windows::Win32::UI::WindowsAndMessaging::{IsWindow, IsWindowVisible};

    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let hwnd_value = hwnd.0 as isize;
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_value as *mut core::ffi::c_void);
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        loop {
            std::thread::sleep(Duration::from_millis(1_000));
            if !unsafe { IsWindow(Some(hwnd)).as_bool() } {
                return;
            }
            if !unsafe { IsWindowVisible(hwnd).as_bool() } {
                continue;
            }
            let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
            unsafe {
                let _ = RedrawWindow(
                    Some(hwnd),
                    None,
                    None,
                    RDW_FRAME
                        | RDW_INVALIDATE
                        | RDW_ERASE
                        | RDW_UPDATENOW
                        | RDW_ALLCHILDREN,
                );
            }
        }
    });
}

#[cfg(not(windows))]
fn start_transparency_keeper(_window: &WebviewWindow) {}

/// Shows the main island and re-arms its frameless state. tao re-applies the
/// window styles on show (which restores WS_CAPTION), so the DWM non-client
/// rendering policy has to be applied again every time the window is shown.
fn show_main_window(window: &WebviewWindow) {
    let was_visible = window.is_visible().unwrap_or(false);
    if !was_visible {
        prime_dwm_transparency(window);
    }
    let _ = window.show();
    let _ = window.set_always_on_top(true);
    placement::disable_native_frame(window);
    enable_dwm_transparency(window);
    if !was_visible {
        queue_dwm_transparency(window.clone());
    }
}

#[tauri::command]
fn show_island(window: WebviewWindow, focus: Option<bool>) -> Result<(), String> {
    // The island is a passive overlay; never focus it (focusing it would make
    // Windows draw the native frame as soon as the user switches away again).
    let _ = focus;
    // Calling show() on an already-visible transparent window can make Windows
    // repaint the whole surface for one frame (visible as a flash when the
    // island expands). Only show when it is actually hidden.
    let was_visible = window.is_visible().unwrap_or(false);
    if !was_visible {
        prime_dwm_transparency(&window);
        window.show().map_err(|err| err.to_string())?;
        let _ = window.set_always_on_top(true);
    }
    placement::disable_native_frame(&window);
    enable_dwm_transparency(&window);
    if !was_visible {
        queue_dwm_transparency(window.clone());
    }
    Ok(())
}

#[tauri::command]
fn hide_island(window: WebviewWindow) -> Result<(), String> {
    panel_window::hide(window.app_handle());
    sub_island::hide(window.app_handle());
    window.hide().map_err(|err| err.to_string())
}

/// Reminder alarms have to surface even when the island was sent to the tray.
/// This reuses the normal show path so DWM transparency and always-on-top are
/// re-armed exactly like a tray "show" click.
pub(crate) fn reveal_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if !window.is_visible().unwrap_or(false) {
        show_main_window(&window);
    }
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn runtime_info(app: tauri::AppHandle) -> serde_json::Value {
    serde_json::json!({
        "version": app.package_info().version.to_string(),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    })
}

/// Fetch a QQ Music endpoint with a Windows-native HTTP/1.1 client.
///
/// The Tauri HTTP plugin uses rustls + HTTP/2; QQ's web API answers those
/// requests with HTTP 400 even though the same URL works from a browser-like
/// client. Keeping this command narrow (two known hosts, fixed UA) lets the
/// lyric fallback use QQ without enabling unsafe headers for every request.
#[tauri::command]
fn read_kugou_lyrics(
    title: String,
    artist: String,
    duration_ms: Option<i64>,
) -> Option<kugou_lyrics::KugouLyrics> {
    kugou_lyrics::read(&title, &artist, duration_ms.unwrap_or(0))
}

#[tauri::command]
async fn qq_fetch(url: String, method: String, body: Option<String>) -> Result<String, String> {
    if !(url.starts_with("https://c.y.qq.com/") || url.starts_with("https://u.y.qq.com/")) {
        return Err("不支持的 QQ 接口地址".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let client = reqwest::blocking::Client::builder()
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                 (KHTML, like Gecko) Chrome/124.0 Safari/537.36",
            )
            .timeout(std::time::Duration::from_secs(12))
            .build()
            .map_err(|error| error.to_string())?;
        let request = if method.eq_ignore_ascii_case("POST") {
            client
                .post(&url)
                .header("Content-Type", "application/json")
                .body(body.unwrap_or_default())
        } else {
            client.get(&url).header("Accept", "application/json")
        };
        let response = request.send().map_err(|error| error.to_string())?;
        let status = response.status();
        let text = response.text().map_err(|error| error.to_string())?;
        if !status.is_success() {
            return Err(format!("QQ HTTP {}", status.as_u16()));
        }
        Ok(text)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(windows)]
fn run_powershell(script: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);

    let mut child = command
        .spawn()
        .map_err(|err| format!("无法启动 PowerShell: {err}"))?;

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if started.elapsed() > Duration::from_secs(20) {
                    let _ = child.kill();
                    return Err("设备电量查询超时".to_string());
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(err) => return Err(err.to_string()),
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|err| format!("读取 PowerShell 输出失败: {err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let cleaned = stdout
        .trim()
        .trim_start_matches('\u{feff}')
        .trim()
        .to_string();

    if cleaned.is_empty() {
        let message = stderr.trim();
        return Err(if message.is_empty() {
            "未获取到设备电量数据".to_string()
        } else {
            message.chars().take(400).collect()
        });
    }

    Ok(cleaned)
}

#[cfg(not(windows))]
fn run_powershell(_script: &str) -> Result<String, String> {
    Err("外设电量检测当前仅支持 Windows".to_string())
}

const BATTERY_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$result = [ordered]@{
  systemBattery = $null
  charging = $false
  devices = @()
}
try {
  $batt = Get-CimInstance -ClassName Win32_Battery | Select-Object -First 1
  if ($null -ne $batt -and $null -ne $batt.EstimatedChargeRemaining) {
    $result.systemBattery = [int]$batt.EstimatedChargeRemaining
    $result.charging = @(2, 6, 7, 8, 9) -contains [int]$batt.BatteryStatus
  }
} catch {}

$devices = New-Object System.Collections.ArrayList
$seen = @{}

function Try-AddDevice {
  param($Name, $Level, $Connection, $InstanceId, $Class)
  if (-not $Name -or $null -eq $Level) { return }
  $parsed = 0
  if (-not [int]::TryParse([string]$Level, [ref]$parsed)) { return }
  if ($parsed -lt 0 -or $parsed -gt 100) { return }
  $key = "$Name|$Connection"
  if ($seen.ContainsKey($key)) { return }
  $seen[$key] = $true
  [void]$devices.Add([ordered]@{
    name = $Name
    battery = $parsed
    connection = $Connection
    source = 'windows'
    deviceId = $InstanceId
    deviceClass = $Class
  })
}

$batteryKey = '{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2'
$excludedName = '适配器|Adapter|Bluetooth Radio|无线电收发器|Bluetooth Device|Bluetooth LE Device|蓝牙设备|Enumerator|Service|服务|RFCOMM|Protocol|虚拟|Virtual|Root|ACPI|AC Adapter|Composite|复合|HID-compliant|符合 HID|USB Input Device|USB 输入设备|Consumer Control|System Control|控制台|Speakers|扬声器|Microphone|麦克风'

$targets = @()
try {
  $targets = Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue |
    Where-Object {
      $_.FriendlyName -and
      $_.FriendlyName -notmatch $excludedName -and
      (
        $_.Class -in @('Bluetooth', 'BluetoothLE', 'HIDClass', 'Mouse', 'Keyboard', 'Battery', 'AudioEndpoint', 'USB') -or
        $_.InstanceId -like 'BTHENUM*'
      )
    } |
    Sort-Object InstanceId -Unique
} catch {
  $targets = @()
}

foreach ($device in $targets) {
  $prop = Get-PnpDeviceProperty -InstanceId $device.InstanceId -KeyName $batteryKey -ErrorAction SilentlyContinue
  if ($null -eq $prop -or $null -eq $prop.Data) { continue }
  $connection = 'receiver'
  if ($device.InstanceId -match '^BTH' -or $device.Class -in @('Bluetooth', 'BluetoothLE')) {
    $connection = 'bluetooth'
  }
  $name = $device.FriendlyName
  if ($connection -eq 'bluetooth') {
    # Bluetooth headsets expose their level on the Hands-Free AG node, whose
    # name carries a profile suffix. Strip it so the island shows the product.
    $name = $name -replace '\s+(Hands-Free( AG)?( Audio)?|Avrcp Transport|Stereo|免提(音频)?|音频网关)$', ''
    # A zero on a BTHENUM node means "not connected / not reported", not 0%.
    if ([int]$prop.Data -eq 0 -and $device.InstanceId -like 'BTHENUM*') { continue }
  }
  Try-AddDevice -Name $name -Level $prop.Data -Connection $connection -InstanceId $device.InstanceId -Class $device.Class
}

$result.devices = @($devices)
$result | ConvertTo-Json -Depth 5 -Compress
"#;

#[tauri::command]
async fn device_batteries() -> Result<serde_json::Value, String> {
    let raw = tauri::async_runtime::spawn_blocking(|| run_powershell(BATTERY_SCRIPT))
        .await
        .map_err(|err| err.to_string())??;

    let start = raw
        .find('{')
        .ok_or_else(|| "设备电量数据格式无效".to_string())?;
    let end = raw
        .rfind('}')
        .ok_or_else(|| "设备电量数据格式无效".to_string())?;
    let json_slice = &raw[start..=end];
    serde_json::from_str::<serde_json::Value>(json_slice)
        .map_err(|err| format!("解析设备电量数据失败: {err}"))
}

#[tauri::command]
async fn hid_batteries(force: Option<bool>) -> Result<Vec<hid_battery::HidBatteryDevice>, String> {
    let force = force.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || hid_battery::read_hid_batteries(force))
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn get_system_volume() -> Result<system_volume::SystemVolume, String> {
    tauri::async_runtime::spawn_blocking(system_volume::read)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn set_system_volume(
    app: tauri::AppHandle,
    level: u8,
) -> Result<system_volume::SystemVolume, String> {
    let result = tauri::async_runtime::spawn_blocking(move || system_volume::write(level))
        .await
        .map_err(|err| err.to_string())??;
    volume_hud::observe(&app, result.level, result.muted, true);
    Ok(result)
}

#[tauri::command]
async fn adjust_system_volume(
    app: tauri::AppHandle,
    delta: i32,
) -> Result<system_volume::SystemVolume, String> {
    let result = tauri::async_runtime::spawn_blocking(move || system_volume::step(delta))
        .await
        .map_err(|err| err.to_string())??;
    volume_hud::observe(&app, result.level, result.muted, true);
    Ok(result)
}

#[tauri::command]
async fn get_app_volume(
    app_id: String,
    app_name: String,
) -> Result<app_volume::AppVolume, String> {
    tauri::async_runtime::spawn_blocking(move || app_volume::read(&app_id, &app_name))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn set_app_volume(
    app_id: String,
    app_name: String,
    level: u8,
) -> Result<app_volume::AppVolume, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app_volume::write(&app_id, &app_name, level)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn set_app_muted(
    app_id: String,
    app_name: String,
    muted: bool,
) -> Result<app_volume::AppVolume, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app_volume::set_muted(&app_id, &app_name, muted)
    })
    .await
    .map_err(|err| err.to_string())?
}

fn setup_tray(app: &mut tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "显示超级岛", true, None::<&str>)?;
    let hide_item = MenuItem::with_id(app, "hide", "隐藏到托盘", true, None::<&str>)?;
    let reminders_item =
        MenuItem::with_id(app, "reminders", "打开提醒中心", true, None::<&str>)?;
    let notes_item = MenuItem::with_id(app, "notes", "打开记事本", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "打开设置窗口", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 灵屿Aura Isle", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &hide_item,
            &reminders_item,
            &notes_item,
            &settings_item,
            &separator,
            &quit_item,
        ],
    )?;

    let mut tray = TrayIconBuilder::new()
        .tooltip("灵屿Aura Isle")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    show_main_window(&window);
                }
            }
            "hide" => {
                panel_window::hide(app);
                sub_island::hide(app);
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            "reminders" => {
                if let Some(window) = app.get_webview_window("main") {
                    show_main_window(&window);
                }
                let _ = panel_window::show_messages(app, "");
            }
            "notes" => {
                if let Some(window) = app.get_webview_window("main") {
                    show_main_window(&window);
                }
                let _ = panel_window::show_notes(app);
            }
            "settings" => {
                if let Some(window) = app.get_webview_window("main") {
                    show_main_window(&window);
                }
                let _ = panel_window::show(app, "settings", "");
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let visible = window.is_visible().unwrap_or(false);
                    if visible {
                        panel_window::hide(app);
                        sub_island::hide(app);
                        let _ = window.hide();
                    } else {
                        show_main_window(&window);
                    }
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        tray = tray.icon(icon);
    }

    tray.build(app)?;
    Ok(())
}

macro_rules! aura_invoke_handler {
    ($($extra:path),* $(,)?) => {
        tauri::generate_handler![
            placement::sync_island_layout,
            placement::set_island_hovering,
            placement::restore_island_placement,
            placement::panel_expand_direction,
            placement::apply_island_placement,
            placement::drag_island,
            placement::island_contains_cursor,
            sub_island::show_sub_island,
            sub_island::set_sub_island_hover,
            sub_island::set_sub_island_align,
            sub_island::hide_sub_island,
            sub_island::suspend_sub_island,
            sub_island::resume_sub_island,
            sub_island::get_sub_island_state,
            volume_shortcuts::set_volume_shortcuts,
            media::get_media_state,
            media::media_action,
            media::media_seek,
            read_kugou_lyrics,
            active_window::get_active_window,
            panel_window::open_panel_window,
            panel_window::open_messages_window,
            panel_window::open_notes_window,
            panel_window::close_panel_window,
            panel_window::close_messages_window,
            panel_window::close_notes_window,
            panel_window::toggle_panel_window,
            panel_window::get_panel_request,
            panel_window::get_messages_request,
            panel_window::get_notes_request,
            panel_window::panel_window_is_open,
            panel_window::messages_window_is_open,
            panel_window::notes_window_is_open,
            panel_window::panel_window_is_focused,
            panel_window::messages_window_is_focused,
            panel_window::notes_window_is_focused,
            panel_window::open_sub_notice,
            show_island,
            hide_island,
            quit_app,
            runtime_info,
            qq_fetch,
            device_batteries,
            hid_batteries,
            get_system_volume,
            set_system_volume,
            adjust_system_volume,
            get_app_volume,
            set_app_volume,
            set_app_muted,
            reminders::list_reminders,
            reminders::create_reminder,
            reminders::update_reminder,
            reminders::delete_reminder,
            reminders::set_reminder_enabled,
            reminders::snooze_reminder,
            reminders::dismiss_reminder,
            reminders::set_reminder_audio_enabled,
            notes::list_notes,
            notes::create_note,
            notes::update_note,
            notes::delete_note
            $(, $extra)*
        ]
    };
}

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                show_main_window(&window);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(placement::IslandPlacement::default())
        .manage(sub_island::SubIslandState::default())
        .manage(volume_hud::VolumeHudState::default())
        .manage(volume_shortcuts::VolumeShortcuts::default())
        .manage(media::MediaState::default())
        .manage(active_window::ActiveWindowState::default())
        .manage(panel_window::PanelState::default());
    #[cfg(feature = "dev-ai-balance")]
    let builder = builder.invoke_handler(aura_invoke_handler!(
        dev_balance::get_deepseek_key_status,
        dev_balance::save_deepseek_api_key,
        dev_balance::get_deepseek_balance
    ));
    #[cfg(not(feature = "dev-ai-balance"))]
    let builder = builder.invoke_handler(aura_invoke_handler!());
    builder
        .setup(|app| {
            app.manage(reminders::ReminderState::load(app.handle()));
            app.manage(notes::NotesState::load(app.handle()));
            if let Some(window) = app.get_webview_window("main") {
                let _ = placement::init_huge_window(&window);
                let _ = window.set_always_on_top(true);
                // Must come after any tao call that re-applies the window
                // styles (set_always_on_top does); DWM then never draws the
                // native caption when the island loses activation.
                placement::disable_native_frame(&window);
                install_erase_suppressor(&window);
                enable_dwm_transparency(&window);
                start_transparency_keeper(&window);
            }
            placement::start_topmost_keeper(app.handle().clone());
            setup_tray(app)?;
            volume_hud::start_watcher(app.handle().clone());
            bilibili_selected::start();
            media::start_watcher(app.handle().clone());
            audio_meter::start(app.handle().clone());
            active_window::start(app.handle().clone());
            reminders::start(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                match window.label() {
                    "panel" | "messages" | "notes" => {
                        panel_window::close_by_label(window.app_handle(), window.label())
                    }
                    _ => {
                        panel_window::hide(window.app_handle());
                        sub_island::hide(window.app_handle());
                        let _ = window.hide();
                    }
                }
            }
            WindowEvent::Destroyed => {
                panel_window::mark_destroyed(window.app_handle(), window.label());
            }
            WindowEvent::Focused(focused) => {
                // Switching to or from another app makes DWM repaint the
                // undecorated island's native frame; re-arm the frameless
                // state on every activation change so it never shows up
                // behind the transparent webview.
                if window.label() == "main" {
                    if let Some(main) = window.app_handle().get_webview_window("main") {
                        placement::disable_native_frame(&main);
                    }
                }
                let event = match window.label() {
                    "panel" => Some("aura://panel-focus"),
                    "messages" => Some("aura://messages-focus"),
                    _ => None,
                };
                if let Some(event) = event {
                    let _ = window.app_handle().emit_to(
                        "main",
                        event,
                        serde_json::json!({ "focused": *focused }),
                    );
                }
                let _ = window.emit("aura://window-blur", ());
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("error while running 灵屿Aura Isle");
}
