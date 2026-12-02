//! 羅技 G502 HERO HID 讀取。
//!
//! G502 是有線滑鼠，DPI/回報率從 G HUB 的 settings.db 讀取。
//! G HUB 把設定存在 SQLite 的 JSON blob 裡：
//!   cards[].mouseSettings.dpiTable.activeDpi / reportRate.value

use crate::mouse::MouseStatus;
use hidapi::HidApi;
use std::collections::HashMap;

const VID: u16 = 0x046D;
const PID: u16 = 0xC08B;

/// 從 G HUB settings.db 讀取 G502 的 DPI 與回報率。
fn read_ghub_settings() -> (Option<u16>, Option<u16>) {
    let db_path = std::env::var("LOCALAPPDATA")
        .unwrap_or_default();
    let db_path = format!("{}\\LGHUB\\settings.db", db_path);
    if !std::path::Path::new(&db_path).exists() {
        return (None, None);
    }

    // 用 rusqlite 讀取
    let conn = match rusqlite::Connection::open(&db_path) {
        Ok(c) => c,
        Err(_) => return (None, None),
    };

    let blob: Vec<u8> = match conn.query_row(
        "SELECT file FROM data WHERE _id=1",
        [],
        |row| row.get(0),
    ) {
        Ok(b) => b,
        Err(_) => return (None, None),
    };

    let json_str = match std::str::from_utf8(&blob) {
        Ok(s) => s,
        Err(_) => return (None, None),
    };

    let v: serde_json::Value = match serde_json::from_str(json_str) {
        Ok(v) => v,
        Err(_) => return (None, None),
    };

    // 找最後一張有 mouseSettings 的 card（G502 是最後加入的）
    if let Some(cards) = v.get("cards").and_then(|c| c.get("cards")).and_then(|c| c.as_array()) {
        let mut result = (None, None);
        for card in cards {
            let has_dpi = card.pointer("/mouseSettings/dpiTable/activeDpi").is_some();
            if has_dpi {
                let dpi = card.pointer("/mouseSettings/dpiTable/activeDpi").and_then(|d| d.as_u64()).map(|d| d as u16);
                let poll = card.pointer("/mouseSettings/reportRate/value").and_then(|r| r.as_u64()).map(|r| r as u16);
                if dpi.is_some() {
                    result = (dpi, poll); // 取最後一個
                }
            }
        }
        return result;
    }
    (None, None)
}

/// 讀取羅技 G502 狀態。
pub fn read() -> MouseStatus {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(_) => return MouseStatus::offline("Logitech G502 HERO", VID, PID),
    };
    let exists = api
        .device_list()
        .any(|d| d.vendor_id() == VID && d.product_id() == PID);

    if !exists {
        return MouseStatus::offline("Logitech G502 HERO", VID, PID);
    }

    let (dpi, poll_rate) = read_ghub_settings();

    MouseStatus {
        name: "Logitech G502 HERO".to_string(),
        vid: VID,
        pid: PID,
        battery: None,
        charging: false,
        sleeping: false,
        online: true,
        dpi,
        poll_rate,
        updated_at: chrono::Local::now().to_rfc3339(),
        remaining_hours: None,
        wireless: false,
        connection_mode: "wired".to_string(),
        device_type: "mouse".to_string(),
    }
}