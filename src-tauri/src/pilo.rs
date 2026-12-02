//! 派洛茲電競滑鼠（30FA:1701，有線 USB）HID 讀取。
//!
//! 協定（實測逆向，2026-11）：
//! - vendor 介面 usage_page=0xFF01，Feature Report 0x07（32 bytes）。
//! - byte 9 = DPI stage index：0→1200, 2→2400, 4→3600, 6→7200。
//! - byte 11-12 = 滑鼠 X 座標（little-endian，移動時變）。
//! - byte 8 = 幀計數。
//! - 有線滑鼠，無電量、無休眠。
//! - 回報率硬體固定 125Hz（有線 USB 滑鼠）。

use crate::mouse::MouseStatus;
use hidapi::HidApi;

const VID: u16 = 0x30FA;
const PID: u16 = 0x1701;

/// DPI stage index → DPI 值。
fn stage_to_dpi(idx: u8) -> u16 {
    match idx {
        0 => 1200,
        2 => 2400,
        4 => 3600,
        6 => 7200,
        _ => 1200,
    }
}

/// 讀取派洛茲滑鼠狀態。找不到裝置時回傳離線狀態。
pub fn read() -> MouseStatus {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(_) => return MouseStatus::offline("派洛茲電競滑鼠", VID, PID),
    };
    let path = api
        .device_list()
        .find(|d| d.vendor_id() == VID && d.product_id() == PID && d.usage_page() == 0xFF01)
        .map(|d| d.path().to_owned());

    let path = match path {
        Some(p) => p,
        None => return MouseStatus::offline("派洛茲電競滑鼠", VID, PID),
    };

    let dev = match api.open_path(&path) {
        Ok(d) => d,
        Err(_) => return MouseStatus::offline("派洛茲電競滑鼠", VID, PID),
    };

    // DPI：Feature 0x07 byte9 = 真實硬體 stage 暫存器。
    // 實測對照：0x02→1200、0x06→7200（非 0/2/4/6 連續映射）。
    let mut dpi = None;
    let mut buf = [0u8; 32];
    buf[0] = 0x07; // report id
    if let Ok(n) = dev.get_feature_report(&mut buf) {
        if n >= 10 {
            let stage = buf[9];
            dpi = match stage {
                0x02 => Some(1200),
                0x04 => Some(2400),
                0x06 => Some(7200),
                0x08 => Some(3600),
                _ => None,
            };
        }
    }

    MouseStatus {
        name: "派洛茲電競滑鼠".to_string(),
        vid: VID,
        pid: PID,
        battery: None,
        charging: false,
        sleeping: false,
        online: true,
        dpi,
        poll_rate: Some(125), // 有線 USB 滑鼠硬體固定 125Hz
        updated_at: chrono::Local::now().to_rfc3339(),
        remaining_hours: None,
        wireless: false,
        connection_mode: "wired".to_string(),
        device_type: "mouse".to_string(),
    }
}