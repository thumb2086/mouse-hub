//! Mouse Hub - 三隻滑鼠（AJ179 V2 / 派洛茲 / G502）電量與設定監控。

mod aj179;
mod battery;
mod device_engine;
mod g502;
mod k75;
mod mouse;
mod pilo;
pub mod plugin;
mod tray;

use battery::BatteryTracker;
use mouse::{AppConfig, MouseStatus};
use std::sync::Mutex;
use tauri::{Emitter, Manager};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

struct AppState {
    statuses: Mutex<Vec<MouseStatus>>,
    config: Mutex<AppConfig>,
    tracker: BatteryTracker,
    /// 手動覆蓋值 (vid, pid) -> (dpi, poll_rate)
    overrides: Mutex<std::collections::HashMap<(u16, u16), (Option<u16>, Option<u16>)>>,
    poll_interval: Mutex<u64>,
}

fn read_all(state: &AppState) -> Vec<MouseStatus> {
    // 純插件驅動：只讀 plugins/ 目錄的宣告式插件，無內建裝置
    let mut statuses: Vec<MouseStatus> = Vec::new();
    let plugins_dir = get_plugins_dir();
    let registry = plugin::PluginRegistry::load(&plugins_dir);
    for (manifest, _path) in &registry.plugins {
        statuses.push(device_engine::read_device(manifest));
    }
    // 保留上次有效值（休眠時讀到 None 不覆蓋）
    if let Ok(prev) = state.statuses.lock() {
        for s in statuses.iter_mut() {
            if let Some(old) = prev.iter().find(|p| p.vid == s.vid && p.pid == s.pid) {
                if s.battery.is_none() && old.battery.is_some() && s.sleeping {
                    s.battery = old.battery;
                    s.charging = old.charging;
                }
                if s.dpi.is_none() && old.dpi.is_some() {
                    s.dpi = old.dpi;
                }
                if s.poll_rate.is_none() && old.poll_rate.is_some() {
                    s.poll_rate = old.poll_rate;
                }
            }
        }
    }
    // AJ179 DPI/回報率：從 AJAZZ Driver DB 讀取（永遠優先，和官方同步）
    if let Some(s) = statuses.iter_mut().find(|s| s.vid == 0x249A && s.pid == 0x5C2F) {
        let (dpi, poll) = read_ajazz_config();
        if dpi.is_some() { s.dpi = dpi; }
        if poll.is_some() { s.poll_rate = poll; }
    }
    // 手動覆蓋值（從 CLI 寫的 overrides.json 讀）
    if let Ok(content) = std::fs::read_to_string(format!("{}\\MouseHub\\overrides.json", std::env::var("APPDATA").unwrap_or_default())) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
            for s in statuses.iter_mut() {
                let key = format!("{:04X}:{:04X}", s.vid, s.pid);
                if let Some(dpi) = v.get(&key).and_then(|o| o.get("dpi")).and_then(|d| d.as_u64()) {
                    s.dpi = Some(dpi as u16);
                }
                if let Some(poll) = v.get(&key).and_then(|o| o.get("poll_rate")).and_then(|p| p.as_u64()) {
                    s.poll_rate = Some(poll as u16);
                }
            }
        }
    }
    for s in statuses.iter_mut() {
        if s.wireless {
            let (est, trend) = state.tracker.update(s.vid, s.pid, s.battery);
            s.remaining_hours = est;
            // 趨勢推斷充電狀態（韌體 0x10 查詢不回報充電旗標）
            if let Some(t) = trend {
                s.charging = t;
            }
        }
    }
    statuses
}

#[tauri::command]
fn get_status(state: tauri::State<'_, AppState>) -> Vec<MouseStatus> {
    let statuses = read_all(&state);
    if let Ok(mut guard) = state.statuses.lock() {
        *guard = statuses.clone();
    }
    statuses
}

#[tauri::command]
fn refresh_now(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Vec<MouseStatus> {
    // 先回傳目前快取值（不阻塞 UI），背景重讀後再推事件
    let cached = state.statuses.lock().map(|g| g.clone()).unwrap_or_default();
    let app2 = app.clone();
    std::thread::spawn(move || {
        if let Some(state) = app2.try_state::<AppState>() {
            let statuses = read_all(&state);
            if let Ok(mut guard) = state.statuses.lock() {
                *guard = statuses.clone();
            }
            let _ = app2.emit("status-update", &statuses);
        }
    });
    cached
}

#[tauri::command]
fn get_config(state: tauri::State<'_, AppState>) -> AppConfig {
    state.config.lock().map(|g| g.clone()).unwrap_or_default()
}

/// 設定檔路徑（%LOCALAPPDATA%\MouseHub\settings.json）。
fn settings_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    base.join("MouseHub").join("settings.json")
}

/// 持久化設定（config + 輪詢間隔）。
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct PersistedSettings {
    #[serde(default)]
    config: AppConfig,
    #[serde(default = "default_poll")]
    poll_interval: u64,
}
fn default_poll() -> u64 { 5 }

fn save_settings(state: &AppState) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let data = PersistedSettings {
        config: state.config.lock().map(|g| g.clone()).unwrap_or_default(),
        poll_interval: state.poll_interval.lock().map(|g| *g).unwrap_or(5),
    };
    let _ = std::fs::write(&path, serde_json::to_string(&data).unwrap_or_default());
}

fn load_settings() -> PersistedSettings {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[tauri::command]
fn set_config(state: tauri::State<'_, AppState>, config: AppConfig) {
    if let Ok(mut guard) = state.config.lock() {
        *guard = config;
    }
    save_settings(&state);
}

/// Tauri command：列出已安裝插件。
#[tauri::command]
fn list_plugins() -> Vec<plugin::MarketplaceEntry> {
    let dir = get_plugins_dir();
    let reg = plugin::PluginRegistry::load(&dir);
    reg.plugins.iter().map(|(m, _)| plugin::MarketplaceEntry {
        name: m.name.clone(),
        version: m.version.clone(),
        author: Some(m.author.clone()),
        description: Some(m.description.clone()),
        vid: m.vid,
        pid: m.pid,
        device_type: m.device_type.clone(),
        wireless: m.wireless,
        file: String::new(),
        tags: None,
    }).collect()
}

/// Tauri command：從市集安裝插件。
#[tauri::command]
fn install_plugin(entry: plugin::MarketplaceEntry) -> Result<(), String> {
    let dir = get_plugins_dir();
    let base = "https://raw.githubusercontent.com/mouse-hub/plugins/main";
    plugin::PluginRegistry::install_from_marketplace(&dir, &entry, base)
}

fn get_plugins_dir() -> std::path::PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let exe_dir = exe.parent().unwrap_or(&exe);
    // 1. exe 旁的 plugins/
    let local = exe_dir.join("plugins");
    if local.exists() {
        return local;
    }
    // 2. 專案根目錄 plugins/（開發模式）
    let dev = std::path::PathBuf::from("C:\\Users\\CPXru\\Desktop\\thumb\\01_Active\\mouse-hub\\plugins");
    if dev.exists() {
        return dev;
    }
    local
}

/// 開機自動啟動：寫入/移除 HKCU Run 登錄值。
const AUTOSTART_REG_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const AUTOSTART_REG_NAME: &str = "MouseHub";

fn exe_path() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

#[tauri::command]
fn is_autostart_enabled() -> bool {
    use winreg::RegKey;
    use winreg::enums::*;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(AUTOSTART_REG_KEY)
        .and_then(|k| k.get_value::<String, _>(AUTOSTART_REG_NAME))
        .map(|v| v == exe_path())
        .unwrap_or(false)
}

#[tauri::command]
fn set_autostart(enable: bool) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::*;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(AUTOSTART_REG_KEY, KEY_SET_VALUE)
        .map_err(|e| format!("開啟登錄檔失敗: {}", e))?;
    if enable {
        key.set_value(AUTOSTART_REG_NAME, &exe_path())
            .map_err(|e| format!("寫入失敗: {}", e))
    } else {
        key.delete_value(AUTOSTART_REG_NAME)
            .map_err(|e| format!("刪除失敗: {}", e))
    }
}

/// Tauri command：設定輪詢間隔（秒）。
#[tauri::command]
fn set_poll_interval(state: tauri::State<'_, AppState>, seconds: u64) {
    if let Ok(mut guard) = state.poll_interval.lock() {
        *guard = seconds.clamp(1, 300);
    }
    save_settings(&state);
}

/// Tauri command：取得輪詢間隔（秒）。
#[tauri::command]
fn get_poll_interval(state: tauri::State<'_, AppState>) -> u64 {
    state.poll_interval.lock().map(|g| *g).unwrap_or(5)
}
#[tauri::command]
fn set_override(state: tauri::State<'_, AppState>, vid: u16, pid: u16, dpi: Option<u16>, poll_rate: Option<u16>) {
    if let Ok(mut ov) = state.overrides.lock() {
        ov.insert((vid, pid), (dpi, poll_rate));
    }
}

/// Tauri command：取得續航曲線歷史。
#[tauri::command]
fn get_battery_history(state: tauri::State<'_, AppState>, vid: u16, pid: u16) -> Vec<battery::BatterySample> {
    state.tracker.history(vid, pid)
}

fn spawn_poller(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        loop {
            let statuses = if let Some(state) = app.try_state::<AppState>() {
                let s = read_all(&state);
                if let Ok(mut guard) = state.statuses.lock() {
                    *guard = s.clone();
                }
                s
            } else {
                vec![]
            };
            // 更新所有系統匣圖示
            for (i, s) in statuses.iter().enumerate() {
                let tray_id = format!("mouse-{}", i);
                let img = tray::to_image(s);
                let tip = tray::build_tooltip(s);
                if let Some(tray) = app.tray_by_id(&tray_id) {
                    let _ = tray.set_icon(Some(img));
                    let _ = tray.set_tooltip(Some(&tip));
                }
            }
            let _ = app.emit("status-update", &statuses);
            std::thread::sleep(std::time::Duration::from_secs(
                app.try_state::<AppState>()
                    .and_then(|s| s.poll_interval.lock().ok().map(|g| *g))
                    .unwrap_or(5)
            ));
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_log::Builder::default().level(log::LevelFilter::Info).build())
        .manage(AppState {
            statuses: Mutex::new(Vec::new()),
            config: Mutex::new(AppConfig::default()),
            tracker: BatteryTracker::new(),
            overrides: Mutex::new(std::collections::HashMap::new()),
            poll_interval: Mutex::new(5),
        })
        .setup(|app| {
            // 載入持久化設定
            if let Some(state) = app.try_state::<AppState>() {
                let loaded = load_settings();
                if let Ok(mut g) = state.config.lock() { *g = loaded.config; }
                if let Ok(mut g) = state.poll_interval.lock() { *g = loaded.poll_interval.clamp(1, 300); }
            }
            // 攔截視窗關閉 → 隱藏到系統匣
            if let Some(win) = app.get_webview_window("main") {
                // 設定視窗圖示
                let icon_bytes = include_bytes!("../icons/32x32.png");
                let icon_img = image::load_from_memory(icon_bytes).ok();
                if let Some(img) = icon_img {
                    let w = img.width();
                    let h = img.height();
                    let rgba = img.to_rgba8();
                    let tauri_img = tauri::image::Image::new_owned(rgba.into_raw(), w, h);
                    let _ = win.set_icon(tauri_img);
                }
                let win_clone = win.clone();
                win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = win_clone.hide();
                    }
                });
            }
            let statuses = if let Some(state) = app.try_state::<AppState>() {
                let s = read_all(&state);
                if let Ok(mut guard) = state.statuses.lock() {
                    *guard = s.clone();
                }
                s
            } else {
                vec![]
            };

            // 為每隻滑鼠建立獨立系統匣圖示
            for (i, s) in statuses.iter().enumerate() {
                let show = app.try_state::<AppState>()
                    .and_then(|st| st.config.lock().ok().map(|g| g.clone()))
                    .map(|cfg| cfg.displays.iter().find(|d| d.vid == s.vid && d.pid == s.pid).map(|d| d.show_tray).unwrap_or(true))
                    .unwrap_or(true);
                if !show {
                    continue;
                }
                let tray_id = format!("mouse-{}", i);
                let img = tray::to_image(s);
                let tip = tray::build_tooltip(s);

                let refresh_item = MenuItem::with_id(app, &format!("{}-refresh", tray_id), "立即重新整理", true, None::<&str>).ok();
                let quit_item = MenuItem::with_id(app, &format!("{}-quit", tray_id), "退出", true, None::<&str>).ok();
                let menu = if let (Some(r), Some(q)) = (refresh_item, quit_item) {
                    Menu::with_items(app, &[&r, &q]).ok()
                } else {
                    None
                };

                let mut builder = TrayIconBuilder::with_id(&tray_id)
                    .tooltip(&tip)
                    .icon(img)
                    .show_menu_on_left_click(false);
                if let Some(m) = menu {
                    builder = builder.menu(&m);
                }
                let _ = builder
                    .on_menu_event(move |app, event| {
                        let id = event.id.as_ref();
                        if id.ends_with("refresh") {
                            if let Some(state) = app.try_state::<AppState>() {
                                let s = read_all(&state);
                                if let Ok(mut guard) = state.statuses.lock() {
                                    *guard = s.clone();
                                }
                                let _ = app.emit("status-update", &s);
                            }
                        } else if id.ends_with("quit") {
                            app.exit(0);
                        }
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let app = tray.app_handle();
                            if let Some(win) = app.get_webview_window("main") {
                                let _ = win.show();
                                let _ = win.set_focus();
                            }
                        }
                    })
                    .build(app);
            }

            spawn_poller(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_status, refresh_now, get_config, set_config, get_battery_history, set_override, list_plugins, install_plugin, set_poll_interval, get_poll_interval, is_autostart_enabled, set_autostart])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// 從 AJAZZ Driver 的 SQLite DB 讀取 AJ179 V2 的 DPI 與回報率。
fn read_ajazz_config() -> (Option<u16>, Option<u16>) {
    let db_path = format!("{}\\AJAZZ Driver (X) Files\\db\\mouse_aj179 v2_data.db",
        std::env::var("LOCALAPPDATA").unwrap_or_default());
    if !std::path::Path::new(&db_path).exists() {
        return (None, None);
    }
    let conn = match rusqlite::Connection::open(&db_path) {
        Ok(c) => c,
        Err(_) => return (None, None),
    };
    // profile 1 = 目前使用
    let dpi_idx: u32 = conn.query_row(
        "SELECT value FROM t_configdata WHERE profile=1 AND key='dpi_index'",
        [], |r| {
            let s: String = r.get(0).unwrap_or_default();
            Ok(s.parse().unwrap_or(0))
        },
    ).unwrap_or(0);
    let dpi: u16 = conn.query_row(
        &format!("SELECT value FROM t_configdata WHERE profile=1 AND key='dpi_group{}_value'", dpi_idx),
        [], |r| {
            let s: String = r.get(0).unwrap_or_default();
            Ok(s.parse().unwrap_or(0))
        },
    ).unwrap_or(0);
    let rate: u32 = conn.query_row(
        "SELECT value FROM t_configdata WHERE profile=1 AND key='report_rate'",
        [], |r| {
            let s: String = r.get(0).unwrap_or_default();
            Ok(s.parse().unwrap_or(1))
        },
    ).unwrap_or(1);
    let poll = match rate {
        1 => Some(1000),
        2 => Some(500),
        4 => Some(250),
        8 => Some(125),
        _ => None,
    };
    (if dpi > 0 { Some(dpi) } else { None }, poll)
}