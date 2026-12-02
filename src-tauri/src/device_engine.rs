//! 通用宣告式裝置讀取引擎。
//! 依插件 JSON 的 ReadRule 讀取 HID，不執行任何程式碼（防惡意）。
//! 支援的讀取方法（白名單）：
//!   - output_report：送 opcode 查詢，讀 byte[13] 電量、byte[12] bit0 充電
//!   - feature_report：讀 feature report，依 stage_byte+map 或 value_byte 取值
//!   - sqlite_json：從 G HUB / AJAZZ Driver 的 SQLite 讀設定值
//! 所有換算僅限「查表(map)」與「乘數(multiplier)」，禁任意運算。

use crate::mouse::MouseStatus;
use crate::plugin::{PluginManifest, ReadRule};
use hidapi::HidApi;

/// 依插件描述讀取單一裝置；找不到或讀取失敗回 offline。
pub fn read_device(manifest: &PluginManifest) -> MouseStatus {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(_) => return offline(manifest),
    };
    let target = api
        .device_list()
        .find(|d| d.vendor_id() == manifest.vid && d.product_id() == manifest.pid)
        .map(|d| d.path().to_owned());
    let path = match target {
        Some(p) => p,
        None => return offline(manifest),
    };
    let dev = match api.open_path(&path) {
        Ok(d) => d,
        Err(_) => return offline(manifest),
    };

    let mut status = offline(manifest);
    status.online = true;

    // 電量
    if let Some(rule) = manifest.read.get("battery") {
        if let Some((bat, charging)) = read_battery(&dev, rule) {
            status.battery = bat;
            status.charging = charging;
        }
    }
    // DPI
    if let Some(rule) = manifest.read.get("dpi") {
        status.dpi = read_value(&dev, rule).or_else(|| read_sqlite(rule));
    }
    // 回報率
    if let Some(rule) = manifest.read.get("poll_rate") {
        status.poll_rate = read_value(&dev, rule).or_else(|| read_sqlite(rule));
    }
    status
}

/// 從 SQLite 讀設定值（AJAZZ Driver / G HUB 的 DPI/回報率）。
/// rule.method == "sqlite_json"。值可以是純整數或 JSON：
///   - 純整數：直接用，若有 map 則查表（如 dpi_index→DPI、report_rate 代碼→Hz）
///   - JSON：用 json_path 取值
fn read_sqlite(rule: &ReadRule) -> Option<u16> {
    if rule.method != "sqlite_json" {
        return None;
    }
    let db_path = rule.db_path.as_ref()?;
    let conn = rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ).ok()?;
    let query = rule.sql_query.as_ref()?;
    let mut stmt = conn.prepare(query).ok()?;
    let value: String = stmt.query_row([], |r| r.get(0)).ok()?;
    // 先嘗試純整數（+ 可選 map 查表）
    if let Ok(n) = value.trim().parse::<u64>() {
        if let Some(map) = &rule.map {
            if let Some(v) = map.get(&n.to_string()) {
                return Some(*v);
            }
        }
        return Some(n as u16);
    }
    // 否則當 JSON，用 json_path 取值
    let json: serde_json::Value = serde_json::from_str(&value).ok()?;
    let path = rule.json_path.as_ref()?;
    let v = if path.is_empty() || path == "/" { json } else { json.pointer(path)?.clone() };
    v.as_u64().map(|n| n as u16)
}

fn offline(m: &PluginManifest) -> MouseStatus {
    MouseStatus::offline(&m.name, m.vid, m.pid)
}

/// 讀電量（output_report 0x10 或 feature_report）。
fn read_battery(dev: &hidapi::HidDevice, rule: &ReadRule) -> Option<(Option<u8>, bool)> {
    let bat;
    let charging;
    if rule.method == "feature_report" {
        let report_id = rule.report_id?;
        let mut buf = [0u8; 64];
        buf[0] = report_id;
        let n = dev.get_feature_report(&mut buf).ok()?;
        let bb = rule.battery_byte?;
        if bb >= n as usize { return None; }
        bat = if buf[bb] > 0 { Some(buf[bb]) } else { None };
        charging = rule.charging_byte
            .map(|b| {
                let bit = rule.charging_bit.unwrap_or(0);
                let v = (buf[b] >> bit) & 1 == 1;
                if rule.charging_inverted.unwrap_or(false) { !v } else { v }
            })
            .unwrap_or(false);
    } else {
        let opcode = rule.opcode?;
        let mut query = [0u8; 33];
        query[1] = opcode;
        let mut tmp = [0u8; 64];
        loop {
            match dev.read_timeout(&mut tmp, 30) {
                Ok(0) | Err(_) => break,
                Ok(_) => continue,
            }
        }
        dev.write(&query).ok()?;
        let mut buf = [0u8; 64];
        let n = dev.read_timeout(&mut buf, 500).ok()?;
        if n < 14 || buf[0] != opcode {
            return None;
        }
        bat = if buf[13] > 0 { Some(buf[13]) } else { None };
        charging = rule.charging_byte
            .map(|b| {
                let bit = rule.charging_bit.unwrap_or(0);
                let v = (buf[b] >> bit) & 1 == 1;
                if rule.charging_inverted.unwrap_or(false) { !v } else { v }
            })
            .unwrap_or(false);
    }
    Some((bat, charging))
}

/// 讀單一數值（feature_report：stage+map 或 value_byte*multiplier）。
fn read_value(dev: &hidapi::HidDevice, rule: &ReadRule) -> Option<u16> {
    let report_id = rule.report_id?;
    let mut buf = [0u8; 64];
    buf[0] = report_id;
    let n = dev.get_feature_report(&mut buf).ok()?;
    // stage + map（如派洛茲 DPI）
    if let (Some(sb), Some(map)) = (rule.stage_byte, &rule.map) {
        if (sb as usize) < n {
            let key = format!("{:?}", buf[sb]);
            if let Some(v) = map.get(&key) {
                return Some(*v);
            }
        }
    }
    // value_byte * multiplier（如回報率）
    if let Some(vb) = rule.value_byte {
        if (vb as usize) < n {
            let raw = buf[vb] as u16;
            return Some(raw * rule.multiplier.unwrap_or(1));
        }
    }
    None
}