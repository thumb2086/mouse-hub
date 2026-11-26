//! Mouse Hub - 三隻滑鼠（AJ179 V2 / 派洛茲 / G502）電量與設定監控。

mod aj179;
mod battery;
mod g502;
mod k75;
mod mouse;
mod pilo;
mod plugin;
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
}

fn read_all(state: &AppState) -> Vec<MouseStatus> {
    let mut statuses = vec![aj179::read(), pilo::read(), g502::read(), k75::read()];
    // 保留上次有效值（休眠時讀到 None 不覆蓋）
    if let Ok(prev) = state.statuses.lock() {
        for s in statuses.iter_mut() {
            if let Some(old) = prev.iter().find(|p| p.vid == s.vid && p.pid == s.pid) {
                if s.battery.is_none() && old.battery.is_some() {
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
            s.remaining_hours = state.tracker.update(s.vid, s.pid, s.battery, s.charging);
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
fn refresh_now(state: tauri::State<'_, AppState>) -> Vec<MouseStatus> {
    let statuses = read_all(&state);
    if let Ok(mut guard) = state.statuses.lock() {
        *guard = statuses.clone();
    }
    statuses
}

#[tauri::command]
fn get_config(state: tauri::State<'_, AppState>) -> AppConfig {
    state.config.lock().map(|g| g.clone()).unwrap_or_default()
}

#[tauri::command]
fn set_config(state: tauri::State<'_, AppState>, config: AppConfig) {
    if let Ok(mut guard) = state.config.lock() {
        *guard = config;
    }
}

/// Tauri command：列出已安裝插件。
#[tauri::command]
fn list_plugins() -> Vec<plugin::MarketplaceEntry> {
    let dir = get_plugins_dir();
    let reg = plugin::PluginRegistry::load(&dir);
    reg.plugins.iter().map(|(m, _)| plugin::MarketplaceEntry {
        name: m.name.clone(),
        version: m.version.clone(),
        author: m.author.clone(),
        description: m.description.clone(),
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
    exe.parent().unwrap_or(&exe).join("plugins")
}

/// Tauri command：手動覆蓋 DPI/回報率。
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
            std::thread::sleep(std::time::Duration::from_secs(5));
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
        })
        .setup(|app| {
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
        .invoke_handler(tauri::generate_handler![get_status, refresh_now, get_config, set_config, get_battery_history, set_override, list_plugins, install_plugin])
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