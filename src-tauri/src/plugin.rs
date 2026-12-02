//! 插件系統：從 plugins/ 目錄載入 JSON 宣告式插件。
//! 安全：只允許宣告式讀取規則，不執行任何程式碼。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// 讀取規則（宣告式，不可執行任意程式碼）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadRule {
    pub method: String, // "output_report" | "feature_report"
    pub interface: Option<u8>,
    pub report_id: Option<u8>,
    pub opcode: Option<u8>,
    pub battery_byte: Option<usize>,
    pub charging_byte: Option<usize>,
    pub charging_bit: Option<u8>,
    pub charging_inverted: Option<bool>,
    pub stage_byte: Option<usize>,
    pub stage_shift: Option<u8>,
    pub stage_mask: Option<u8>,
    pub data_start: Option<usize>,
    pub stage_stride: Option<usize>,
    pub multiplier: Option<u16>,
    pub value_byte: Option<usize>,
    pub map: Option<HashMap<String, u16>>,
    /// sqlite_json 專用：DB 路徑、SQL 查詢、JSON pointer。
    pub db_path: Option<String>,
    pub sql_query: Option<String>,
    pub json_path: Option<String>,
}

/// 插件宣告檔。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    /// 作者（必要，缺少則拒收）。
    pub author: String,
    /// 說明（必要，缺少則拒收）。
    pub description: String,
    pub vid: u16,
    pub pid: u16,
    pub device_type: String,
    pub wireless: Option<bool>,
    pub read: HashMap<String, ReadRule>,
}

/// 插件驗證結果。
pub struct ValidationResult {
    pub ok: bool,
    pub errors: Vec<String>,
}

impl PluginManifest {
    /// 驗證插件規格（格式、必要欄位、讀取規則白名單）。
    pub fn validate(&self) -> ValidationResult {
        let mut errors = Vec::new();
        if self.name.trim().is_empty() {
            errors.push("缺少 name".into());
        }
        if self.version.trim().is_empty() {
            errors.push("缺少 version".into());
        }
        if self.author.trim().is_empty() {
            errors.push("缺少 author（作者）".into());
        }
        if self.description.trim().is_empty() {
            errors.push("缺少 description（說明）".into());
        }
        if self.vid == 0 || self.pid == 0 {
            errors.push("vid/pid 不可為 0".into());
        }
        if !matches!(self.device_type.as_str(), "mouse" | "keyboard" | "headset" | "other") {
            errors.push(format!("device_type 不合法: {}", self.device_type));
        }
        if self.read.is_empty() {
            errors.push("缺少 read 讀取規則".into());
        }
        // 讀取規則白名單驗證（防惡意/防規格錯）
        for (key, rule) in &self.read {
            if !matches!(key.as_str(), "battery" | "dpi" | "poll_rate") {
                errors.push(format!("不支援的讀取項目: {}", key));
            }
            if !matches!(rule.method.as_str(), "output_report" | "feature_report" | "sqlite_json") {
                errors.push(format!("{}: method 不合法: {}", key, rule.method));
            }
            // output_report 必須有 opcode；feature_report 必須有 report_id；sqlite_json 必須有 db_path/sql_query/json_path
            if rule.method == "output_report" && rule.opcode.is_none() {
                errors.push(format!("{}: output_report 缺少 opcode", key));
            }
            if rule.method == "feature_report" && rule.report_id.is_none() {
                errors.push(format!("{}: feature_report 缺少 report_id", key));
            }
            if rule.method == "sqlite_json" && (rule.db_path.is_none() || rule.sql_query.is_none()) {
                errors.push(format!("{}: sqlite_json 缺少 db_path/sql_query", key));
            }
        }
        ValidationResult { ok: errors.is_empty(), errors }
    }
}

/// 市集索引。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplaceIndex {
    pub version: u32,
    pub updated: String,
    pub plugins: Vec<MarketplaceEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplaceEntry {
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub vid: u16,
    pub pid: u16,
    pub device_type: String,
    pub wireless: Option<bool>,
    pub file: String,
    pub tags: Option<Vec<String>>,
}

/// 已安裝插件列表。
pub struct PluginRegistry {
    pub plugins: Vec<(PluginManifest, PathBuf)>,
}

impl PluginRegistry {
    /// 從 plugins/ 目錄載入所有 .json 插件（排除 schema 和 marketplace）。
    pub fn load(plugins_dir: &PathBuf) -> Self {
        let mut plugins = Vec::new();
        if let Ok(entries) = std::fs::read_dir(plugins_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "json").unwrap_or(false) {
                    let name = path.file_name().unwrap().to_string_lossy().to_string();
                    if name == "marketplace.json" || name == "plugin-schema.json" {
                        continue;
                    }
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        if let Ok(manifest) = serde_json::from_str::<PluginManifest>(&content) {
                            // 驗證規格，不合格跳過（防格式錯/缺說明/惡意規則）
                            if manifest.validate().ok {
                                plugins.push((manifest, path));
                            }
                        }
                    }
                }
            }
        }
        Self { plugins }
    }

    /// 從市集安裝插件（下載 JSON 到 plugins/ 目錄）。
    pub fn install_from_marketplace(plugins_dir: &PathBuf, entry: &MarketplaceEntry, base_url: &str) -> Result<(), String> {
        let url = format!("{}/{}", base_url, entry.file);
        // 簡單下載（同步）
        let content = ureq::get(&url).call()
            .map_err(|e| format!("download failed: {}", e))?
            .into_string()
            .map_err(|e| format!("read failed: {}", e))?;
        // 驗證 JSON 格式 + 規格（防惡意/防格式錯/缺說明）
        let manifest: PluginManifest = serde_json::from_str(&content)
            .map_err(|e| format!("invalid plugin format: {}", e))?;
        let v = manifest.validate();
        if !v.ok {
            return Err(format!("plugin validation failed: {}", v.errors.join("; ")));
        }
        let dest = plugins_dir.join(&entry.file);
        std::fs::write(&dest, content)
            .map_err(|e| format!("write failed: {}", e))?;
        Ok(())
    }
}