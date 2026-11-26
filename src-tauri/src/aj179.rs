//! 黑爵 AJ179 V2（2.4G 接收器）HID 讀取。
//!
//! 協定（實測對照，2026-11）：
//! - 接收器 VID=0x249A PID=0x5C2F，查詢走 iface=2。
//! - 電量查詢：`10 00 00 ...` → byte[13] = 電量，byte[12] bit0 = 充電。
//! - 回報率查詢：`12 00 00 ...` → byte[4]：01=1000Hz, 02=500, 04=250, 08=125。
//! - DPI 查詢：`13 00 00 ...` → byte[4] 高半位 = stage，DPI = raw * 50。
//! - 設定查詢只在滑鼠剛醒時有效，否則回 0xFF。
//! - 策略：設定查詢失敗時回 None，由 read_all 保留上次值。
//! - 預設值（config.xml）：DPI 1600（stage 3 = 1600/50 = 32 = 0x20）、回報率 1000Hz。

use crate::mouse::MouseStatus;
use hidapi::HidApi;

const VID: u16 = 0x249A;
const PID: u16 = 0x5C2F;

fn query(opcode: u8) -> [u8; 33] {
    let mut buf = [0u8; 33];
    buf[0] = 0x00;
    buf[1] = opcode;
    buf
}

fn flush(dev: &hidapi::HidDevice) {
    let mut buf = [0u8; 64];
    loop {
        match dev.read_timeout(&mut buf, 50) {
            Ok(0) => break,
            Ok(_) => continue,
            Err(_) => break,
        }
    }
}

pub fn read() -> MouseStatus {
    let api = match HidApi::new() {
        Ok(a) => a,
        Err(_) => return MouseStatus::offline("AJAZZ AJ179 V2", VID, PID),
    };
    let path = api
        .device_list()
        .find(|d| d.vendor_id() == VID && d.product_id() == PID && d.interface_number() == 2)
        .map(|d| d.path().to_owned());
    let path = match path {
        Some(p) => p,
        None => return MouseStatus::offline("AJAZZ AJ179 V2", VID, PID),
    };
    let dev = match api.open_path(&path) {
        Ok(d) => d,
        Err(_) => return MouseStatus::offline("AJAZZ AJ179 V2", VID, PID),
    };

    // 電量
    flush(&dev);
    let mut bat: Option<u8> = None;
    let mut charging = false;
    let mut sleeping = false;
    if dev.write(&query(0x10)).is_ok() {
        let mut buf = [0u8; 64];
        if let Ok(n) = dev.read_timeout(&mut buf, 1000) {
            if n >= 14 {
                let b = &buf[..n];
                if b.iter().all(|&x| x == 0) {
                    sleeping = true;
                } else if b[13] > 0 {
                    bat = Some(b[13]);
                    // byte[14] bit0: 0=充電中, 1=未充電（實測對照）
                    charging = n > 14 && (b[14] & 0x01) == 0;
                }
            }
        }
    }

    // 回報率（重試 10 次，和官方驅動一致）
    let mut poll_rate = None;
    for _ in 0..10 {
        flush(&dev);
        if dev.write(&query(0x12)).is_ok() {
            let mut buf = [0u8; 64];
            if let Ok(n) = dev.read_timeout(&mut buf, 400) {
                if n >= 5 && buf[4] != 0x00 && buf[4] != 0xFF {
                    poll_rate = match buf[4] {
                        0x01 => Some(1000),
                        0x02 => Some(500),
                        0x04 => Some(250),
                        0x08 => Some(125),
                        _ => None,
                    };
                    if poll_rate.is_some() { break; }
                }
            }
        }
    }

    // DPI（重試 10 次）
    let mut dpi = None;
    for _ in 0..10 {
        flush(&dev);
        if dev.write(&query(0x13)).is_ok() {
            let mut buf = [0u8; 64];
            if let Ok(n) = dev.read_timeout(&mut buf, 400) {
                if n >= 6 && buf[4] != 0x00 && buf[4] != 0xFF {
                    let stage = ((buf[4] >> 4) & 0x0F) as usize;
                    let idx = 5 + stage * 4;
                    if idx < n {
                        let raw = buf[idx] as u16;
                        if raw > 0 {
                            dpi = Some(raw * 50);
                            break;
                        }
                    }
                }
            }
        }
    }

    MouseStatus {
        name: "AJAZZ AJ179 V2".to_string(),
        vid: VID,
        pid: PID,
        battery: bat,
        charging,
        sleeping,
        online: true,
        dpi,
        poll_rate,
        updated_at: chrono::Local::now().to_rfc3339(),
        remaining_hours: None,
        wireless: true,
        device_type: "mouse".to_string(),
    }
}