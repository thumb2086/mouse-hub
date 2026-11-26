//! K75 Mechanical 鍵盤（3554:FA09 無線接收器）HID 讀取。
//! Feature 0x07 byte3 = 電量 0..100。

use crate::mouse::MouseStatus;
use hidapi::HidApi;

const VID: u16 = 0x3554;
const PID: u16 = 0xFA09;

pub fn read() -> MouseStatus {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(_) => return MouseStatus::offline("K75 Mechanical", VID, PID),
    };
    let path = api
        .device_list()
        .find(|d| d.vendor_id() == VID && d.product_id() == PID && d.usage_page() == 0xFF04)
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
        vid: VID,
        pid: PID,
        battery: bat,
        charging: false,
        sleeping: false,
        online: true,
        dpi: None,
        poll_rate: Some(1000), // 機械鍵盤全速 USB 固定 1000Hz
        updated_at: chrono::Local::now().to_rfc3339(),
        remaining_hours: None,
        wireless: true,
        device_type: "keyboard".to_string(),
    }
}