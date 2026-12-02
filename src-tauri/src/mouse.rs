//! 滑鼠抽象與三隻裝置的 HID 讀取。

use serde::{Deserialize, Serialize};

/// 單一滑鼠的即時狀態。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MouseStatus {
    /// 裝置顯示名稱。
    pub name: String,
    /// VID（十六進位，例如 0x249A）。
    pub vid: u16,
    /// PID（十六進位，例如 0x5C2F）。
    pub pid: u16,
    /// 電量百分比 0..100；None 表示不支援或讀不到。
    pub battery: Option<u8>,
    /// 是否充電中。
    pub charging: bool,
    /// 是否休眠（無線滑鼠）。
    pub sleeping: bool,
    /// 是否連線中。
    pub online: bool,
    /// DPI 值；None 表示不支援。
    pub dpi: Option<u16>,
    /// 回報率 Hz；None 表示不支援。
    pub poll_rate: Option<u16>,
    /// 最後更新時間（ISO 8601）。
    pub updated_at: String,
    /// 預估剩餘時間（小時）；None 表示無法預估。
    pub remaining_hours: Option<f64>,
    /// 是否無線（有電量）。
    pub wireless: bool,
    /// 連線模式：wired（有線）/ wireless（2.4G 無線）/ bluetooth（藍牙）/ unknown。
    pub connection_mode: String,
    /// 裝置類型：mouse / keyboard / headset / other。
    pub device_type: String,
}

impl MouseStatus {
    /// 建立一個離線狀態。
    pub fn offline(name: &str, vid: u16, pid: u16) -> Self {
        Self {
            name: name.to_string(),
            vid,
            pid,
            battery: None,
            charging: false,
            sleeping: false,
            online: false,
            dpi: None,
            poll_rate: None,
            updated_at: chrono::Local::now().to_rfc3339(),
            remaining_hours: None,
            wireless: false,
            connection_mode: "unknown".to_string(),
            device_type: "mouse".to_string(),
        }
    }
}

/// 單一滑鼠的顯示設定。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayConfig {
    pub vid: u16,
    pub pid: u16,
    pub show_battery: bool,
    pub show_charging: bool,
    pub show_dpi: bool,
    pub show_poll_rate: bool,
    pub show_sleeping: bool,
    pub show_remaining: bool,
    /// 是否在系統匣顯示圖示（預設 true）。
    pub show_tray: bool,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            vid: 0,
            pid: 0,
            show_battery: true,
            show_charging: true,
            show_dpi: true,
            show_poll_rate: true,
            show_sleeping: true,
            show_remaining: true,
            show_tray: true,
        }
    }
}

/// 全域設定。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub displays: Vec<DisplayConfig>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            displays: vec![
                DisplayConfig { vid: 0x249A, pid: 0x5C2F, ..Default::default() },
                DisplayConfig { vid: 0x30FA, pid: 0x1701, ..Default::default() },
                DisplayConfig { vid: 0x046D, pid: 0xC08B, ..Default::default() },
            ],
        }
    }
}