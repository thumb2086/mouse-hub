//! K75 Mechanical 鍵盤（3554:FA09 無線接收器）HID 讀取。
//! Feature 0x07 byte3 = 電量 0..100。

use crate::mouse::MouseStatus;
use hidapi::HidApi;

const VID: u16 = 0x3554;
const PID: u16 = 0xFA09;

const VID_WIRED: u16 = 0x258A;
const PID_WIRED: u16 = 0x010C;

pub fn read() -> MouseStatus {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(_) => return MouseStatus::offline("K75 Mechanical", VID, PID),
    };
    // 連線模式偵測：2.4G 接收器（3554:FA09）或 有線（258A:010C）
    let wired_present = api.device_list().any(|d| d.vendor_id() == VID_WIRED && d.product_id() == PID_WIRED);
    let (target_vid, target_pid, mode) = if wired_present {
        (VID_WIRED, PID_WIRED, "wired")
    } else {
        (VID, PID, "wireless")
    };
    let path = api
        .device_list()
        .find(|d| d.vendor_id() == target_vid && d.product_id() == target_pid && d.usage_page() == 0xFF04)
        .map(|d| d.path().to_owned());
    let path = match path {
        Some(p) => p,
        None => return MouseStatus::offline("K75 Mechanical", VID, PID),
    };
    let dev = match api.open_path(&path) {
        Ok(d) => d,
        Err(_) => return MouseStatus::offline("K75 Mechanical", VID, PID),
    };
    let mut bat = None;
    let mut buf = [0u8; 32];
    buf[0] = 0x06;
    if let Ok(n) = dev.get_feature_report(&mut buf) {
        if n >= 4 {
            bat = Some(buf[3]);
        }
    }
    MouseStatus {
        name: "K75 Mechanical".to_string(),
        vid: target_vid,
        pid: target_pid,
        battery: bat,
        charging: false,
        sleeping: false,
        online: true,
        dpi: None,
        // 維咖 K75 官方規格：2.4G/有線 1000Hz（藍牙 125Hz）
        poll_rate: Some(if mode == "bluetooth" { 125 } else { 1000 }),
        updated_at: chrono::Local::now().to_rfc3339(),
        remaining_hours: None,
        wireless: mode != "wired",
        connection_mode: mode.to_string(),
        device_type: "keyboard".to_string(),
    }
}