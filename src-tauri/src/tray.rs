//! 系統匣圖示：顯示主要滑鼠（AJ179）電量數字。
//!
//! 用 Tauri 內建的 tray API（tauri::tray），不另外引入 tray-icon crate。
//! 數字用 5x7 點陣字型畫在圓形背景上，避免引入 font 依賴。

use crate::mouse::MouseStatus;
use tauri::tray::TrayIcon;
use tauri::image::Image;

/// 產生 64x64 RGBA 圖示，中央顯示電量數字。
pub fn make_icon(status: &MouseStatus) -> image::RgbaImage {
    let size = 64u32;
    let mut img = image::RgbaImage::from_pixel(size, size, image::Rgba([0, 0, 0, 0]));
    let cx = size as f32 / 2.0;
    let cy = cx;
    let r = size as f32 / 2.0 - 2.0;

    // 圓形背景（深灰）
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            if dx * dx + dy * dy <= r * r {
                img.put_pixel(x, y, image::Rgba([30, 30, 30, 230]));
            }
        }
    }

    // 數字顏色
    let color = if !status.online {
        [200u8, 200, 200, 255]
    } else if status.charging {
        [60, 200, 80, 255]
    } else if let Some(b) = status.battery {
        if b < 20 {
            [220, 60, 60, 255]
        } else {
            [240, 240, 240, 255]
        }
    } else {
        [200, 200, 200, 255]
    };

    let text = match status.battery {
        Some(b) => b.to_string(),
        None => "--".to_string(),
    };

    // 充電中：畫綠色圓環（電量比例）
    if status.charging {
        if let Some(bat) = status.battery {
            let ratio = bat as f32 / 100.0;
            let ring_r = r - 3.0;
            for y in 0..size {
                for x in 0..size {
                    let dx = x as f32 + 0.5 - cx;
                    let dy = y as f32 + 0.5 - cy;
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist >= ring_r - 2.0 && dist <= ring_r + 2.0 {
                        // 上半圓 = 充電進度
                        let angle = dy.atan2(dx);
                        let progress_angle = ratio * 2.0 * std::f32::consts::PI;
                        let normalized = if angle < 0.0 { angle + 2.0 * std::f32::consts::PI } else { angle };
                        if normalized <= progress_angle {
                            img.put_pixel(x, y, image::Rgba([60, 220, 80, 255]));
                        }
                    }
                }
            }
        }
    }

    draw_text_centered(&mut img, &text, color, size);

    // 充電中：右上角畫 ⚡（用綠色小圓點+線表示）
    if status.charging {
        for y in 4..12u32 {
            for x in 48..60u32 {
                let dx = x as f32 - 54.0;
                let dy = y as f32 - 8.0;
                if dx * dx + dy * dy <= 16.0 {
                    img.put_pixel(x, y, image::Rgba([60, 220, 80, 255]));
                }
            }
        }
    }

    // 休眠：左下角畫 z
    if status.sleeping {
        let z_color = image::Rgba([180, 180, 180, 255]);
        // 簡單畫 "z" 形狀
        for x in 6..14u32 { img.put_pixel(x, 50, z_color); }
        for x in 6..14u32 { img.put_pixel(x, 51, z_color); }
        img.put_pixel(13, 52, z_color);
        img.put_pixel(12, 53, z_color);
        img.put_pixel(11, 54, z_color);
        img.put_pixel(10, 55, z_color);
        for x in 6..14u32 { img.put_pixel(x, 56, z_color); }
        for x in 6..14u32 { img.put_pixel(x, 57, z_color); }
    }
    img
}

/// 5x7 點陣字型（只含數字與 -）。
const FONT: &[(char, [[u8; 5]; 7])] = &[
    ('0', [[1,1,1,1,1],[1,0,0,0,1],[1,0,0,0,1],[1,0,0,0,1],[1,0,0,0,1],[1,0,0,0,1],[1,1,1,1,1]]),
    ('1', [[0,0,1,0,0],[0,1,1,0,0],[1,0,1,0,0],[0,0,1,0,0],[0,0,1,0,0],[0,0,1,0,0],[0,1,1,1,0]]),
    ('2', [[1,1,1,1,1],[0,0,0,0,1],[0,0,0,0,1],[1,1,1,1,1],[1,0,0,0,0],[1,0,0,0,0],[1,1,1,1,1]]),
    ('3', [[1,1,1,1,1],[0,0,0,0,1],[0,0,0,0,1],[0,1,1,1,1],[0,0,0,0,1],[0,0,0,0,1],[1,1,1,1,1]]),
    ('4', [[1,0,0,0,1],[1,0,0,0,1],[1,0,0,0,1],[1,1,1,1,1],[0,0,0,0,1],[0,0,0,0,1],[0,0,0,0,1]]),
    ('5', [[1,1,1,1,1],[1,0,0,0,0],[1,0,0,0,0],[1,1,1,1,1],[0,0,0,0,1],[0,0,0,0,1],[1,1,1,1,1]]),
    ('6', [[1,1,1,1,1],[1,0,0,0,0],[1,0,0,0,0],[1,1,1,1,1],[1,0,0,0,1],[1,0,0,0,1],[1,1,1,1,1]]),
    ('7', [[1,1,1,1,1],[0,0,0,0,1],[0,0,0,0,1],[0,0,0,1,0],[0,0,1,0,0],[0,0,1,0,0],[0,0,1,0,0]]),
    ('8', [[1,1,1,1,1],[1,0,0,0,1],[1,0,0,0,1],[1,1,1,1,1],[1,0,0,0,1],[1,0,0,0,1],[1,1,1,1,1]]),
    ('9', [[1,1,1,1,1],[1,0,0,0,1],[1,0,0,0,1],[1,1,1,1,1],[0,0,0,0,1],[0,0,0,0,1],[1,1,1,1,1]]),
    ('-', [[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[1,1,1,1,1],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]),
];

fn glyph(c: char) -> Option<&'static [[u8; 5]; 7]> {
    FONT.iter().find(|(ch, _)| *ch == c).map(|(_, g)| g)
}

fn draw_text_centered(img: &mut image::RgbaImage, text: &str, color: [u8; 4], size: u32) {
    let scale = 3u32;
    let gw = 5 * scale;
    let gh = 7 * scale;
    let total_w = text.chars().count() as u32 * (gw + scale) - scale;
    let start_x = (size.saturating_sub(total_w)) / 2;
    let start_y = (size.saturating_sub(gh)) / 2;
    let mut x = start_x;
    for ch in text.chars() {
        if let Some(g) = glyph(ch) {
            for (row, line) in g.iter().enumerate() {
                for (col, &on) in line.iter().enumerate() {
                    if on != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let px = x + col as u32 * scale + dx;
                                let py = start_y + row as u32 * scale + dy;
                                if px < size && py < size {
                                    img.put_pixel(px, py, image::Rgba(color));
                                }
                            }
                        }
                    }
                }
            }
        }
        x += gw + scale;
    }
}

/// 把 RGBA 圖示轉成 Tauri Image。
pub fn to_image(status: &MouseStatus) -> Image<'static> {
    let img = make_icon(status);
    let (w, h) = img.dimensions();
    Image::new_owned(img.into_raw(), w, h)
}

/// 建立系統匣圖示。
pub fn build(app: &tauri::AppHandle, status: &MouseStatus) -> tauri::Result<TrayIcon> {
    let img = to_image(status);
    let tip = build_tooltip(status);
    tauri::tray::TrayIconBuilder::with_id("main")
        .tooltip(&tip)
        .icon(img)
        .build(app)
}

/// 建立 Tooltip 文字（完整資訊）。
pub fn build_tooltip(status: &MouseStatus) -> String {
    let bat = status.battery.map(|b| format!("{}%", b)).unwrap_or("--".into());
    let chg = if status.charging { "⚡充電中" } else { "未充電" };
    let dpi = status.dpi.map(|d| format!(" | {} DPI", d)).unwrap_or_default();
    let poll = status.poll_rate.map(|p| format!(" | {} Hz", p)).unwrap_or_default();
    let rem = status.remaining_hours.map(|h| format!(" | 剩餘 {:.1}h", h)).unwrap_or_default();
    let sleep = if status.sleeping { " 💤休眠" } else { "" };
    let online = if status.online { "" } else { " (離線)" };
    format!("{}: {}{}{}{}{}{}", status.name, bat, chg, dpi, poll, rem, format!("{}{}", sleep, online))
}