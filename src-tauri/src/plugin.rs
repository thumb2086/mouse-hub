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
}

/// 插件宣告檔。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub vid: u16,
    pub pid: u16,
    pub device_type: String,
    pub wireless: Option<bool>,
    pub read: HashMap<String, ReadRule>,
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
                            plugins.push((manifest, path));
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
        // 驗證 JSON 格式
        let _: PluginManifest = serde_json::from_str(&content)
            .map_err(|e| format!("invalid plugin format: {}", e))?;
        let dest = plugins_dir.join(&entry.file);
        std::fs::write(&dest, content)
            .map_err(|e| format!("write failed: {}", e))?;
        Ok(())
    }
}