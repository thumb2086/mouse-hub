# Mouse Hub

三隻滑鼠 + 鍵盤的系統匣監控工具（Rust + Tauri 2 + React）。

## 支援裝置

| 裝置 | VID:PID | 電量 | DPI | 回報率 | 資料來源 |
|------|---------|------|-----|--------|----------|
| AJAZZ AJ179 V2 | 249A:5C2F | ✅ | ✅ | ✅ | HID + SQLite DB |
| 派洛茲電競滑鼠 | 30FA:1701 | — | ✅ | ✅ 125Hz | HID Feature 0x07 |
| Logitech G502 HERO | 046D:C08B | — | ✅ | ✅ | G HUB settings.db |
| K75 Mechanical | 3554:FA09 | ✅ | — | ✅ 1000Hz | HID Feature 0x06 |

## 功能

- 系統匣圖示（電量數字、充電圓環、低電量紅色）
- 三隻並排卡片 + 鍵盤卡片
- 自訂顯示（checkbox 勾選）
- 續航力預估 + 曲線圖
- 充電中即時更新
- 5 秒輪詢
- 插件系統（JSON 宣告式、市集）

## 開發

```bash
cd frontend && npm install && npm run build
cd ../src-tauri && cargo build
cargo tauri build
```

## CLI 驗證

```bash
python cli.py
```

## 插件

見 `plugins/` 目錄。市集索引在 `plugins/marketplace.json`。

## License

MIT