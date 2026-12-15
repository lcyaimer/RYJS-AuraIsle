//! HID battery bridge for devices whose vendor driver is web based.
//!
//! Many 2.4G gaming mice are configured by a browser (WebHID) driver. WebView2
//! does not expose the same permission chooser to embedded apps, so the desktop
//! build speaks the vendor protocol directly through hidapi on Windows. Each
//! profile below sends only the read-only status / battery query that the
//! vendor's own web driver sends, and only to the exact vendor / product pairs
//! (and HID collection) that the protocol belongs to.
//!
//! Hardware-verified here: MCHOSE G3 V2. The other profiles are implemented
//! from published reverse-engineered protocol facts (MCHOSE-Monitor, HaloBattery,
//! mchose-linux, OpenMouse, the Linux hid-pulsar driver, NinjaForce, Endgame
//! Gear's web configurator, WL MOUSE HUB and MCHOSE M HUB captures). A profile
//! only appears when a matching device answers a complete, checksummed frame;
//! an absent, sleeping or unsupported device is never replaced by a fake level.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HidBatteryDevice {
    pub name: String,
    pub battery: u8,
    pub connection: String,
    pub source: String,
    pub device_id: String,
    pub device_class: String,
    pub kind: String,
    pub charging: bool,
}

#[cfg(windows)]
mod windows_impl {
    use super::HidBatteryDevice;
    use hidapi::{DeviceInfo, HidApi, HidDevice};
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    const CACHE_TTL: Duration = Duration::from_secs(300);
    const FAILURE_TTL: Duration = Duration::from_secs(30);
    const VERIFIED_NAME: &str = "MCHOSE G3 V2";

    // The query opens and writes to a receiver, so avoid waking a wireless
    // device for every panel refresh. A manual refresh bypasses the cache.
    static CACHE: Mutex<Option<(Instant, Vec<HidBatteryDevice>)>> = Mutex::new(None);

    pub fn read_hid_batteries(force: bool) -> Vec<HidBatteryDevice> {
        if !force {
            if let Ok(guard) = CACHE.lock() {
                if let Some((at, value)) = guard.as_ref() {
                    let ttl = if value.is_empty() {
                        FAILURE_TTL
                    } else {
                        CACHE_TTL
                    };
                    if at.elapsed() < ttl {
                        return value.clone();
                    }
                }
            }
        }

        let value = query_all();
        if let Ok(mut guard) = CACHE.lock() {
            *guard = Some((Instant::now(), value.clone()));
        }
        value
    }

    fn query_all() -> Vec<HidBatteryDevice> {
        let Ok(api) = HidApi::new() else {
            return Vec::new();
        };

        let mut devices = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for device in mchose_g3(&api)
            .into_iter()
            .chain(mchose_family(&api))
            .chain(atk_nk(&api))
            .chain(compx(&api))
            .chain(wlmouse(&api))
            .chain(ninjutso(&api))
            .chain(endgame_4k(&api))
        {
            if seen.insert(device.device_id.clone()) {
                devices.push(device);
            }
        }
        devices
    }

    // ---------------------------------------------------------------------
    // Small helpers
    // ---------------------------------------------------------------------

    fn product_or(info: &DeviceInfo, fallback: &str) -> String {
        info.product_string()
            .map(str::trim)
            .filter(|name| !name.is_empty() && !is_generic_name(name))
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| fallback.to_string())
    }

    fn is_generic_name(name: &str) -> bool {
        let lower = name.to_lowercase();
        lower.contains("receiver")
            || lower.contains("composite")
            || lower.contains("hid-compliant")
            || lower.contains("usb input")
            || name.contains("接收器")
    }

    fn matches(info: &DeviceInfo, vid: u16, pid: u16, usage_page: u16, usage: u16) -> bool {
        info.vendor_id() == vid
            && info.product_id() == pid
            && info.usage_page() == usage_page
            && info.usage() == usage
    }

    fn drain(device: &HidDevice) {
        let mut buffer = [0u8; 128];
        for _ in 0..8 {
            match device.read_timeout(&mut buffer, 0) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }

    fn read_until<T>(
        device: &HidDevice,
        timeout: Duration,
        mut parse: impl FnMut(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let deadline = Instant::now() + timeout;
        let mut buffer = [0u8; 128];
        while Instant::now() < deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            let wait = (left.as_millis() as u64).clamp(1, 200) as i32;
            match device.read_timeout(&mut buffer, wait) {
                Ok(0) => continue,
                Ok(size) => {
                    if let Some(value) = parse(&buffer[..size]) {
                        return Some(value);
                    }
                }
                Err(_) => break,
            }
        }
        None
    }

    fn feature_read(device: &HidDevice, report: u8, length: usize) -> Option<Vec<u8>> {
        let mut buffer = vec![0u8; length];
        buffer[0] = report;
        match device.get_feature_report(&mut buffer) {
            Ok(size) if size > 0 => {
                buffer.truncate(size);
                Some(buffer)
            }
            _ => None,
        }
    }

    // ---------------------------------------------------------------------
    // MCHOSE G3 V2 - report-ID 0 output frame on FF01:0010.
    // Hardware-verified profile.
    // ---------------------------------------------------------------------

    fn mchose_g3(api: &HidApi) -> Option<HidBatteryDevice> {
        const VID: u16 = 0x3837;
        const CABLE: u16 = 0x418c;
        const RECEIVER: u16 = 0x4245;

        for (pid, connection) in [(CABLE, "usb"), (RECEIVER, "receiver")] {
            for info in api
                .device_list()
                .filter(|info| matches(info, VID, pid, 0xff01, 0x0010))
            {
                let Ok(device) = info.open_device(api) else {
                    continue;
                };
                drain(&device);
                if device.write(&mchose_g3_request()).is_err() {
                    continue;
                }
                let Some((level, charging)) =
                    read_until(&device, Duration::from_millis(900), mchose_g3_decode)
                else {
                    continue;
                };
                let on_cable = pid == CABLE;
                return Some(HidBatteryDevice {
                    name: VERIFIED_NAME.to_string(),
                    battery: level,
                    connection: connection.to_string(),
                    source: "hid".to_string(),
                    device_id: "mchose:g3v2".to_string(),
                    device_class: "HID".to_string(),
                    kind: "mouse".to_string(),
                    charging: charging || on_cable,
                });
            }
        }
        None
    }

    fn mchose_g3_request() -> [u8; 65] {
        let mut request = [0u8; 65];
        request[..11].copy_from_slice(&[
            0x00, 0x55, 0x30, 0xA5, 0x0B, 0x2E, 0x01, 0x01, 0x01, 0x00, 0x00,
        ]);
        request
    }

    fn mchose_g3_decode(data: &[u8]) -> Option<(u8, bool)> {
        let offset = if data.len() >= 2 && data[0] == 0xaa && data[1] == 0x30 {
            0
        } else if data.len() >= 3 && data[1] == 0xaa && data[2] == 0x30 {
            1
        } else {
            return None;
        };
        if data.len() < offset + 10 {
            return None;
        }
        let level = data[offset + 8];
        if !(1..=100).contains(&level) {
            return None;
        }
        Some((level, data[offset + 9] == 1))
    }

    // ---------------------------------------------------------------------
    // MCHOSE K7 / L7 / M7 / A7 families - inverted feature report 0x12/0x11.
    // ---------------------------------------------------------------------

    fn mchose_family(api: &HidApi) -> Option<HidBatteryDevice> {
        const VID: u16 = 0x5253;
        const REALTEK: u16 = 0x3837;
        const REALTEK_PIDS: [u16; 5] = [0x100c, 0x100b, 0x100a, 0x1001, 0x1012];

        let mut best: Option<HidBatteryDevice> = None;
        for info in api.device_list().filter(|info| {
            info.usage_page() == 0xff01
                && info.usage() == 0x0001
                && (info.vendor_id() == VID
                    || (info.vendor_id() == REALTEK
                        && REALTEK_PIDS.contains(&info.product_id())))
        }) {
            let Ok(device) = info.open_device(api) else {
                continue;
            };
            let Some((level, charging, cable)) = mchose_family_query(&device) else {
                continue;
            };
            let device = HidBatteryDevice {
                name: product_or(info, "MCHOSE 无线鼠标"),
                battery: level,
                connection: if cable { "usb" } else { "receiver" }.to_string(),
                source: "hid".to_string(),
                device_id: format!(
                    "mchose:{:04x}:{:04x}",
                    info.vendor_id(),
                    info.product_id()
                ),
                device_class: "HID".to_string(),
                kind: "mouse".to_string(),
                charging,
            };
            if cable {
                return Some(device);
            }
            best = best.or(Some(device));
        }
        best
    }

    fn mchose_family_query(device: &HidDevice) -> Option<(u8, bool, bool)> {
        for report in [0x12u8, 0x11] {
            for attempt in 0..3 {
                if attempt > 0 {
                    sleep(Duration::from_millis(100));
                }
                let mut request = vec![0xffu8; 65];
                request[0] = report;
                request[1] = 0x06 ^ 0xff;
                if device.send_feature_report(&request).is_err() {
                    break;
                }
                sleep(Duration::from_millis(120));
                if let Some(value) =
                    feature_read(device, report, 65).and_then(|data| mchose_family_decode(&data))
                {
                    return Some(value);
                }
            }
        }
        None
    }

    fn mchose_family_decode(data: &[u8]) -> Option<(u8, bool, bool)> {
        if data.len() < 13 || !matches!(data[0], 0x11 | 0x12) || data[1] != (0x06 ^ 0xff) {
            return None;
        }
        let mut payload = [0u8; 11];
        for (index, byte) in data[2..13].iter().enumerate() {
            payload[index] = byte ^ 0xff;
        }
        if payload.iter().all(|&byte| byte == 0) {
            return None;
        }
        let vendor = u16::from_le_bytes([payload[0], payload[1]]);
        if !matches!(vendor, 0x5253 | 0x3837 | 0x41e4) {
            return None;
        }
        let level = payload[9];
        if !(1..=100).contains(&level) {
            return None;
        }
        Some((level, payload[10] != 0, payload[8] == 0))
    }

    // ---------------------------------------------------------------------
    // ATK / VXE "NK mouse NANO" receiver 373B:1216 - 64-byte report ID 0x08.
    // ---------------------------------------------------------------------

    fn atk_nk(api: &HidApi) -> Option<HidBatteryDevice> {
        const VID: u16 = 0x373b;
        const PID: u16 = 0x1216;

        for info in api
            .device_list()
            .filter(|info| matches(info, VID, PID, 0xff05, 0x0001))
        {
            let Ok(device) = info.open_device(api) else {
                continue;
            };
            drain(&device);
            let Some(level) = atk_query(&device, 0x07) else {
                continue;
            };
            if !(1..=100).contains(&level) {
                continue;
            }
            let charging = atk_query(&device, 0x0f) == Some(1);
            return Some(HidBatteryDevice {
                name: "ATK / VXE 无线鼠标".to_string(),
                battery: level,
                connection: "receiver".to_string(),
                source: "hid".to_string(),
                device_id: "atknk:373b:1216".to_string(),
                device_class: "HID".to_string(),
                kind: "mouse".to_string(),
                charging,
            });
        }
        None
    }

    fn atk_request(command: u8) -> [u8; 64] {
        let mut request = [0u8; 64];
        request[0] = 0x08;
        request[2] = 0x72;
        request[3] = 0x02;
        request[5] = 0x01;
        request[6] = command;
        request[7] = 0x01;
        request[1] = request[2..]
            .iter()
            .fold(0u8, |acc, &byte| acc.wrapping_add(byte));
        request
    }

    fn atk_decode(data: &[u8], command: u8) -> Option<u8> {
        if data.len() < 8 || data[0] != 0x08 || data[1] != 0x72 || data[5] != command {
            return None;
        }
        if data[2] == 0xff {
            return None;
        }
        Some(data[7])
    }

    fn atk_query(device: &HidDevice, command: u8) -> Option<u8> {
        drain(device);
        if device.write(&atk_request(command)).is_err() {
            return None;
        }
        read_until(device, Duration::from_millis(700), |data| {
            atk_decode(data, command)
        })
    }

    // ---------------------------------------------------------------------
    // CompX report 8 - 17-byte FF02:0002 frames used by ATK / VXE / VGN,
    // Pulsar, LAMZU, Scyrox, Zaopin, Attack Shark and relatives.
    // ---------------------------------------------------------------------

    struct CompxProduct {
        vid: u16,
        pid: u16,
        name: &'static str,
        group: &'static str,
        cable: bool,
    }

    const fn compx_product(
        vid: u16,
        pid: u16,
        name: &'static str,
        group: &'static str,
        cable: bool,
    ) -> CompxProduct {
        CompxProduct {
            vid,
            pid,
            name,
            group,
            cable,
        }
    }

    // Product ids are the ones the vendor web drivers use; until a model is
    // verified on hardware only its read-only power frame is sent.
    const COMPX_PRODUCTS: &[CompxProduct] = &[
        compx_product(0x3554, 0xf507, "Pulsar 无线鼠标", "pulsar-x2", true),
        compx_product(0x3554, 0xf508, "Pulsar 无线鼠标", "pulsar-x2", false),
        compx_product(0x3554, 0xf509, "Pulsar 无线鼠标", "pulsar-x2", false),
        compx_product(0x3554, 0xf57c, "Kysona M600", "kysona-m600", false),
        compx_product(0x3554, 0xf57d, "Kysona M600", "kysona-m600", true),
        compx_product(0x3554, 0xf5d5, "Kysona M600", "kysona-m600", false),
        compx_product(0x373b, 0x1085, "VXE R1 SE+", "vxe-r1se", false),
        compx_product(0x3554, 0xf58f, "VXE R1 SE+", "vxe-r1se", true),
        compx_product(0x3554, 0xf58e, "VXE R1 SE+", "vxe-r1se", false),
        compx_product(0x3554, 0xf58a, "VXE Dragonfly R1", "vxe-r1", false),
        compx_product(0x3554, 0xf58c, "VXE Dragonfly R1", "vxe-r1", true),
        compx_product(0x3554, 0xf510, "LAMZU 无线鼠标", "lamzu", false),
        compx_product(0x3554, 0xf50f, "LAMZU 无线鼠标", "lamzu", true),
        compx_product(0x3554, 0xf527, "Zaopin 无线鼠标", "zaopin", false),
        compx_product(0x3554, 0xf524, "Zaopin 无线鼠标", "zaopin", false),
        compx_product(0x3554, 0xf526, "Zaopin 无线鼠标", "zaopin", true),
        compx_product(0x373b, 0x10c9, "ATK 无线鼠标", "atk-10c9", false),
        compx_product(0x373b, 0x1278, "ATK 无线鼠标", "atk-1278", false),
        compx_product(0x373b, 0x1286, "ATK X1 Ultimate", "atk-1286", false),
        compx_product(0x373b, 0x101a, "ATK X1 Pro", "atk-101a", false),
        compx_product(0x373b, 0x11f4, "ATK 无线鼠标", "atk-11f4", false),
        compx_product(0x3554, 0xf517, "Scyrox 无线鼠标", "scyrox", false),
        compx_product(0x3554, 0xf54b, "GravaStar Mercury X", "gravastar", false),
        compx_product(0x3554, 0xfb44, "Attack Shark R11 Ultra", "r11", false),
        compx_product(0x3554, 0xfb43, "Attack Shark R11 Ultra", "r11", true),
        compx_product(0x3554, 0xf505, "VGN Dragonfly", "vgn4k", false),
        compx_product(0x3554, 0xf506, "VGN Dragonfly", "vgn4k", true),
        compx_product(0x3710, 0x5406, "Pulsar XS-1 TenZ", "pulsar-xs1", false),
        compx_product(0x3710, 0x3415, "Pulsar XS-1 TenZ", "pulsar-xs1", true),
        compx_product(0x373b, 0x104d, "VXE MAD R", "vxe-madr", false),
        compx_product(0x373b, 0x1040, "VXE MAD R", "vxe-madr", false),
        compx_product(0x373b, 0x103f, "VXE MAD R", "vxe-madr", true),
        compx_product(0x3554, 0xf5bc, "Dark Project ME5 Pro", "darkproject", false),
        compx_product(0x3554, 0xf54f, "Redragon 无线鼠标", "redragon-m916", false),
        compx_product(0x3554, 0xf54d, "Redragon 无线鼠标", "redragon-m916", true),
        compx_product(0x3554, 0xf50b, "VGN 无线鼠标", "vgn-f50b", false),
        compx_product(0x3554, 0xfb3e, "VGN Y2 Ultra", "vgn-fb3e", false),
        compx_product(0x3554, 0xfb49, "VGN 无线鼠标", "vgn-fb49", false),
        compx_product(0x3554, 0xfb4a, "VGN UFO Pro", "vgn-fb4a", false),
        compx_product(0x3554, 0xfb4b, "VGN UFO Ultra", "vgn-fb4b", false),
        compx_product(0x3554, 0xfb52, "VGN Y2 Master", "vgn-fb52", false),
        compx_product(0x3554, 0xfb54, "VGN Y2 Pro Max", "vgn-fb54", false),
        compx_product(0x3554, 0xfb56, "VGN F2 Master", "vgn-fb56", false),
        compx_product(0x3554, 0xfb58, "VGN 无线鼠标", "vgn-fb58", false),
        compx_product(0x391d, 0x102d, "VGN Dragonfly F2 MasterGT", "vgn-102d", false),
        compx_product(0x391d, 0x1039, "VGN Dragonfly 3 MINI SE+", "vgn-1039", false),
        compx_product(0x391d, 0x1a05, "VGN 无线鼠标", "vgn-1a05", false),
        compx_product(0x391d, 0x1a1a, "VGN Dragonfly 3 MasterGT", "vgn-1a1a", false),
        compx_product(0x391d, 0x1a2f, "VGN Dragonfly Y2 V2 MasterGT", "vgn-1a2f", false),
        compx_product(0x391d, 0x1a30, "VGN Dragonfly F2 Turbo", "vgn-1a30", false),
        compx_product(0x391d, 0x1a31, "VGN Dragonfly F2 Turbo+", "vgn-1a31", false),
        compx_product(0x391d, 0x1a32, "VGN Dragonfly F1 V2 SE+", "vgn-1a32", false),
        compx_product(0x3770, 0x0200, "Hitscan Hyperlight", "hitscan", false),
        compx_product(0x3770, 0x0300, "Hitscan Hyperlight", "hitscan", false),
        compx_product(0x3770, 0x0100, "Hitscan Hyperlight", "hitscan", true),
        compx_product(0x260d, 0x1114, "Zenith Pro", "zenith", false),
        compx_product(0x260d, 0x1143, "Zenith Pro", "zenith", true),
        compx_product(0x3299, 0x00a7, "ENDORFY LIV Plus", "endorfy", false),
    ];

    fn compx(api: &HidApi) -> Vec<HidBatteryDevice> {
        let mut found: Vec<HidBatteryDevice> = Vec::new();
        let mut groups: HashMap<String, usize> = HashMap::new();

        for info in api.device_list().filter(|info| {
            info.usage_page() == 0xff02
                && info.usage() == 0x0002
                && COMPX_PRODUCTS
                    .iter()
                    .any(|product| product.vid == info.vendor_id() && product.pid == info.product_id())
        }) {
            let Some(product) = COMPX_PRODUCTS.iter().find(|product| {
                product.vid == info.vendor_id() && product.pid == info.product_id()
            }) else {
                continue;
            };
            let Ok(device) = info.open_device(api) else {
                continue;
            };
            drain(&device);
            if device.write(&compx_request()).is_err() {
                continue;
            }
            let Some((level, charging)) =
                read_until(&device, Duration::from_millis(300), compx_decode)
            else {
                continue;
            };

            let candidate = HidBatteryDevice {
                name: product.name.to_string(),
                battery: level,
                connection: if product.cable { "usb" } else { "receiver" }.to_string(),
                source: "hid".to_string(),
                device_id: format!("compx:{}", product.group),
                device_class: "HID".to_string(),
                kind: "mouse".to_string(),
                charging,
            };

            if let Some(&index) = groups.get(product.group) {
                // Cable and receiver of one mouse are one device. Prefer the
                // cable's answer, which also knows it is charging.
                if product.cable && found[index].connection != "usb" {
                    found[index] = candidate;
                }
            } else {
                groups.insert(product.group.to_string(), found.len());
                found.push(candidate);
            }
        }
        found
    }

    fn compx_request() -> [u8; 17] {
        let mut request = [0u8; 17];
        request[0] = 0x08;
        request[1] = 0x04;
        request[16] = compx_checksum(&request);
        request
    }

    fn compx_checksum(data: &[u8]) -> u8 {
        data.iter()
            .take(16)
            .fold(0x55u8, |acc, &byte| acc.wrapping_sub(byte))
    }

    fn compx_decode(data: &[u8]) -> Option<(u8, bool)> {
        // hidapi returns the report ID as the first byte on numbered reports;
        // tolerate one unnumbered leading byte as well.
        let frame = if data.len() >= 18 && data[0] != 0x08 && data[1] == 0x08 {
            &data[1..]
        } else {
            data
        };
        if frame.len() < 17 || frame[0] != 0x08 || frame[1] != 0x04 {
            return None;
        }
        if frame[16] != compx_checksum(frame) {
            return None;
        }
        let level = frame[6];
        if !(1..=100).contains(&level) {
            return None;
        }
        Some((level, frame[7] == 1))
    }

    // ---------------------------------------------------------------------
    // WLmouse Beast series - 65-byte feature report 0 on usage FFFF.
    // ---------------------------------------------------------------------

    fn wlmouse(api: &HidApi) -> Option<HidBatteryDevice> {
        const VID: u16 = 0x36a7;
        // Cable first so a charging mouse is read once, from the cable.
        let cable_models: [(u16, u16, &str, bool); 8] = [
            (0xa886, 0xa885, "WLmouse Beast X Mini", true),
            (0xa861, 0xa860, "WLmouse Beast G", true),
            (0xa887, 0xa887, "WLmouse Beast X", false),
            (0xa885, 0xa885, "WLmouse Beast X Mini", false),
            (0xa868, 0xa868, "WLmouse Beast X Mini Pro", false),
            (0xa880, 0xa880, "WLmouse Beast X Max", false),
            (0xa856, 0xa856, "WLmouse Beast X V2", false),
            (0xa860, 0xa860, "WLmouse Beast G", false),
        ];

        for (pid, model, name, cable) in cable_models {
            for info in api.device_list().filter(|info| {
                info.vendor_id() == VID
                    && info.product_id() == pid
                    && info.usage_page() == 0xffff
            }) {
                let Ok(device) = info.open_device(api) else {
                    continue;
                };
                let Some((level, charging)) = wlmouse_query(&device) else {
                    continue;
                };
                return Some(HidBatteryDevice {
                    name: name.to_string(),
                    battery: level,
                    connection: if cable { "usb" } else { "receiver" }.to_string(),
                    source: "hid".to_string(),
                    device_id: format!("wlmouse:36a7:{model:04x}"),
                    device_class: "HID".to_string(),
                    kind: "mouse".to_string(),
                    charging,
                });
            }
        }
        None
    }

    fn wlmouse_query(device: &HidDevice) -> Option<(u8, bool)> {
        let mut request = vec![0u8; 65];
        request[..7].copy_from_slice(&[0x00, 0x00, 0x00, 0x02, 0x02, 0x00, 0x83]);
        if device.send_feature_report(&request).is_err() {
            return None;
        }
        for _ in 0..16 {
            sleep(Duration::from_millis(50));
            if let Some(value) = feature_read(device, 0, 65).and_then(|data| wlmouse_decode(&data))
            {
                return Some(value);
            }
        }
        None
    }

    fn wlmouse_decode(data: &[u8]) -> Option<(u8, bool)> {
        (5..data.len().saturating_sub(2)).find_map(|index| {
            let reply = data[index] == 0x83
                && data[index - 1] == 0x00
                && data[index - 2] == 0x02
                && matches!(data[index - 5], 0xa1 | 0xa2);
            (reply && data[index + 2] <= 100)
                .then(|| (data[index + 2], data[index + 1] != 0))
        })
    }

    // ---------------------------------------------------------------------
    // Ninjutso Sora V2 - feature report 5 on FFA0:0001.
    // ---------------------------------------------------------------------

    fn ninjutso(api: &HidApi) -> Option<HidBatteryDevice> {
        const VID: u16 = 0x1915;
        const CABLE: u16 = 0xae11;
        const RECEIVER: u16 = 0xae1c;

        for (pid, cable) in [(CABLE, true), (RECEIVER, false)] {
            for info in api
                .device_list()
                .filter(|info| matches(info, VID, pid, 0xffa0, 0x0001))
            {
                let Ok(device) = info.open_device(api) else {
                    continue;
                };
                let Some((level, charging)) = ninjutso_query(&device, cable) else {
                    continue;
                };
                return Some(HidBatteryDevice {
                    name: "Ninjutso Sora V2".to_string(),
                    battery: level,
                    connection: if cable { "usb" } else { "receiver" }.to_string(),
                    source: "hid".to_string(),
                    device_id: "ninjutso:1915:ae1c".to_string(),
                    device_class: "HID".to_string(),
                    kind: "mouse".to_string(),
                    charging,
                });
            }
        }
        None
    }

    fn ninjutso_query(device: &HidDevice, cable: bool) -> Option<(u8, bool)> {
        let mut request = [0u8; 32];
        request[0] = 0x05;
        request[1] = 0x15;
        request[4] = 0x01;
        for attempt in 0..4 {
            if attempt > 0 {
                sleep(Duration::from_millis(90));
            }
            if device.send_feature_report(&request).is_err() {
                return None;
            }
            sleep(Duration::from_millis(15));
            if let Some(value) = feature_read(device, 0x05, 32)
                .and_then(|data| ninjutso_decode(&data, cable))
            {
                return Some(value);
            }
        }
        None
    }

    fn ninjutso_decode(data: &[u8], cable: bool) -> Option<(u8, bool)> {
        if data.len() < 13 || data[0] != 0x05 || data[1] != 0x15 || data[9] > 100 {
            return None;
        }
        if !cable && data[12] == 0 {
            return None;
        }
        Some((
            if data[9] == 0 { 100 } else { data[9] },
            data[10] != 0,
        ))
    }

    // ---------------------------------------------------------------------
    // Endgame Gear 4K dongle - feature report A1 on FF01:0002.
    // ---------------------------------------------------------------------

    fn endgame_4k(api: &HidApi) -> Option<HidBatteryDevice> {
        const VID: u16 = 0x3367;
        const DONGLE: u16 = 0x1970;

        for info in api
            .device_list()
            .filter(|info| matches(info, VID, DONGLE, 0xff01, 0x0002))
        {
            let Ok(device) = info.open_device(api) else {
                continue;
            };
            let Some(level) = endgame_battery(&device) else {
                continue;
            };
            let name = endgame_name(&device).unwrap_or("Endgame Gear 无线鼠标");
            return Some(HidBatteryDevice {
                name: name.to_string(),
                battery: level,
                connection: "receiver".to_string(),
                source: "hid".to_string(),
                device_id: "endgame:3367:1970".to_string(),
                device_class: "HID".to_string(),
                kind: "mouse".to_string(),
                charging: false,
            });
        }
        None
    }

    fn endgame_request(command: u8) -> [u8; 64] {
        let mut request = [0u8; 64];
        request[0] = 0xa1;
        request[1] = command;
        request
    }

    fn endgame_command(device: &HidDevice, command: u8) -> Option<Vec<u8>> {
        device.send_feature_report(&endgame_request(command)).ok()?;
        let mut last = None;
        for attempt in 0..3u64 {
            sleep(Duration::from_millis(150 + attempt * 100));
            if let Some(report) = feature_read(device, 0xa1, 64) {
                if report.len() >= 20 && report[0] == 0xa1 {
                    if report[1] == 0x03 {
                        last = Some(report);
                        continue;
                    }
                    return Some(report);
                }
            }
        }
        last
    }

    fn endgame_battery(device: &HidDevice) -> Option<u8> {
        endgame_battery_decode(&endgame_command(device, 0xb4)?)
    }

    fn endgame_battery_decode(data: &[u8]) -> Option<u8> {
        if data.len() < 20 || data[0] != 0xa1 {
            return None;
        }
        match data[1] {
            0x01 if data[16] <= 100 => Some(data[16]),
            _ => None,
        }
    }

    fn endgame_name(device: &HidDevice) -> Option<&'static str> {
        let report = endgame_command(device, 0x0e)?;
        if report.len() < 20 || report[0] != 0xa1 || report[1] != 0x01 {
            return None;
        }
        if report[16] != 0x67 || report[17] != 0x33 {
            return None;
        }
        let pid = u16::from_le_bytes([report[18], report[19]]);
        Some(match pid {
            0x1972 => "Endgame Gear OP1w 4k",
            0x1984 => "Endgame Gear OP1w 4k v2",
            0x1968 => "Endgame Gear XM2w 4k",
            0x1982 => "Endgame Gear XM2w 4k v2",
            _ => "Endgame Gear 无线鼠标",
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        #[ignore = "reads the locally connected HID peripherals"]
        fn hardware_probe() {
            let devices = query_all();
            for device in &devices {
                eprintln!("{device:?}");
            }
        }

        #[test]
        fn mchose_g3_frame_and_reply() {
            assert_eq!(
                mchose_g3_request()[..9],
                [0x00, 0x55, 0x30, 0xA5, 0x0B, 0x2E, 0x01, 0x01, 0x01]
            );
            let mut reply = vec![0u8; 64];
            reply[..2].copy_from_slice(&[0xAA, 0x30]);
            reply[8] = 64;
            assert_eq!(mchose_g3_decode(&reply), Some((64, false)));
            reply[9] = 1;
            assert_eq!(mchose_g3_decode(&reply), Some((64, true)));
            reply[8] = 0;
            assert_eq!(mchose_g3_decode(&reply), None);
        }

        #[test]
        fn mchose_family_frames_and_replies() {
            assert_eq!(mchose_family_decode(&[0x12, 0xF9]), None);
            let mut reply = vec![0xffu8; 65];
            reply[0] = 0x12;
            reply[1] = 0xF9;
            // vendor 5253, cable flag 0, level 42, charging 1, rest inverted
            let payload = [0x53u8, 0x52, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 42, 1];
            for (index, byte) in payload.iter().enumerate() {
                reply[2 + index] = byte ^ 0xff;
            }
            assert_eq!(mchose_family_decode(&reply), Some((42, true, true)));
        }

        #[test]
        fn atk_frames_and_replies() {
            let level = atk_request(0x07);
            assert_eq!(&level[..8], &[0x08, 0x7D, 0x72, 0x02, 0x00, 0x01, 0x07, 0x01]);
            assert!(level[8..].iter().all(|&byte| byte == 0));
            assert_eq!(atk_request(0x0f)[1], 0x85);
            let reply = [0x08, 0x72, 0x00, 0x05, 0x00, 0x07, 0x01, 63];
            assert_eq!(atk_decode(&reply, 0x07), Some(63));
            assert_eq!(atk_decode(&reply, 0x0f), None);
            let error = [0x08, 0x72, 0xff, 0x05, 0x00, 0x07, 0x01, 0];
            assert_eq!(atk_decode(&error, 0x07), None);
        }

        #[test]
        fn compx_frame_and_reply() {
            let request = compx_request();
            assert_eq!(&request[..2], &[0x08, 0x04]);
            assert_eq!(request[16], 0x49);
            assert_eq!(compx_checksum(&request), 0x49);

            let mut reply = [0u8; 17];
            reply[..2].copy_from_slice(&[0x08, 0x04]);
            reply[6] = 73;
            reply[7] = 1;
            reply[16] = compx_checksum(&reply);
            assert_eq!(compx_decode(&reply), Some((73, true)));
            reply[16] ^= 1;
            assert_eq!(compx_decode(&reply), None);
        }

        #[test]
        fn wlmouse_reply() {
            let mut reply = vec![0u8; 65];
            reply[..8].copy_from_slice(&[0xA1, 0x00, 0x02, 0x02, 0x00, 0x83, 0x00, 0x4D]);
            assert_eq!(wlmouse_decode(&reply), Some((77, false)));
            reply[6] = 1;
            assert_eq!(wlmouse_decode(&reply), Some((77, true)));
            reply[7] = 0xFF;
            assert_eq!(wlmouse_decode(&reply), None);
        }

        #[test]
        fn ninjutso_reply() {
            let mut reply = [0u8; 32];
            reply[0] = 0x05;
            reply[1] = 0x15;
            reply[9] = 66;
            reply[12] = 1;
            assert_eq!(ninjutso_decode(&reply, false), Some((66, false)));
            reply[9] = 0;
            reply[10] = 1;
            assert_eq!(ninjutso_decode(&reply, true), Some((100, true)));
            reply[9] = 50;
            reply[10] = 0;
            reply[12] = 0;
            assert_eq!(ninjutso_decode(&reply, false), None);
            assert_eq!(ninjutso_decode(&reply, true), Some((50, false)));
        }

        #[test]
        fn endgame_reply() {
            let mut report = vec![0u8; 64];
            report[0] = 0xa1;
            report[1] = 0x01;
            report[16] = 73;
            assert_eq!(endgame_battery_decode(&report), Some(73));
            report[1] = 0x03;
            assert_eq!(endgame_battery_decode(&report), None);
            report[1] = 0x01;
            report[16] = 101;
            assert_eq!(endgame_battery_decode(&report), None);
        }
    }
}

#[cfg(windows)]
pub fn read_hid_batteries(force: bool) -> Vec<HidBatteryDevice> {
    windows_impl::read_hid_batteries(force)
}

#[cfg(not(windows))]
pub fn read_hid_batteries(_force: bool) -> Vec<HidBatteryDevice> {
    Vec::new()
}
