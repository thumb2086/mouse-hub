//! 無線滑鼠續航力追蹤：記錄每次輪詢的電量，算消耗速率，預估剩餘時間。

use std::collections::VecDeque;
use std::sync::Mutex;

/// 單筆電量記錄。
#[derive(Debug, Clone, serde::Serialize)]
pub struct BatterySample {
    pub battery: u8,
    pub timestamp: chrono::DateTime<chrono::Local>,
}

struct Tracker {
    samples: VecDeque<BatterySample>,
    last_battery: Option<u8>,
    /// 上次記錄時間（避免同一秒重複記錄）
    last_record: Option<chrono::DateTime<chrono::Local>>,
}

impl Tracker {
    fn new() -> Self {
        Self {
            samples: VecDeque::with_capacity(200),
            last_battery: None,
            last_record: None,
        }
    }

    fn update(&mut self, battery: u8) -> (Option<f64>, Option<bool>) {
        let now = chrono::Local::now();
        // 每 30 秒記錄一次（避免太頻繁），或電量變化時立即記錄
        let should_record = match self.last_record {
            None => true,
            Some(t) => (now - t).num_seconds() >= 30 || self.last_battery != Some(battery),
        };
        if should_record {
            self.samples.push_back(BatterySample { battery, timestamp: now });
            self.last_record = Some(now);
            self.last_battery = Some(battery);
            if self.samples.len() > 200 {
                self.samples.pop_front();
            }
        }
        (self.estimate(), self.trend())
    }

    /// 電量趨勢：Some(true)=明顯上升（充電中）、Some(false)=下降（放電）、None=持平/抖動。
    /// 電量百分比有 ±1% 抖動，只看最近 30 分鐘的淨變化，上升 ≥3% 才算充電。
    fn trend(&self) -> Option<bool> {
        let now = chrono::Local::now();
        let last = self.samples.back()?;
        // 找 30 分鐘前的樣本（或最舊的）
        let mut older: Option<&BatterySample> = None;
        for s in self.samples.iter() {
            if (now - s.timestamp).num_minutes() >= 30 {
                older = Some(s);
            } else {
                break;
            }
        }
        let older = older.or_else(|| self.samples.front())?;
        let dt = (last.timestamp - older.timestamp).num_minutes();
        if dt < 10 {
            return None; // 時間窗太短，抖動會誤判
        }
        let rise = last.battery as i32 - older.battery as i32;
        if rise >= 3 {
            Some(true)
        } else if rise <= -1 {
            Some(false)
        } else {
            None // ±1-2% 抖動
        }
    }

    fn estimate(&self) -> Option<f64> {
        if self.samples.len() < 2 {
            return None;
        }
        let first = self.samples.front().unwrap();
        let last = self.samples.back().unwrap();
        let dt_hours = (last.timestamp - first.timestamp).num_seconds() as f64 / 3600.0;
        if dt_hours < 0.01 {
            return None;
        }
        let db = last.battery as f64 - first.battery as f64;
        if db >= 0.0 {
            return None; // 電量沒降（充電中或剛開始）
        }
        let drain_per_hour = -db / dt_hours;
        // 至少要掉 3% 且消耗率 ≥0.3%/h 才可信（過濾 ±1% 抖動造成的超長預估）
        if -db < 3.0 || drain_per_hour < 0.3 {
            return None;
        }
        Some((last.battery as f64 / drain_per_hour).clamp(0.5, 100.0))
    }

    fn history(&self) -> Vec<BatterySample> {
        self.samples.iter().cloned().collect()
    }
}

pub struct BatteryTracker {
    trackers: Mutex<std::collections::HashMap<(u16, u16), Tracker>>,
    store_path: Option<std::path::PathBuf>,
    last_save: Mutex<Option<chrono::DateTime<chrono::Local>>>,
}

/// 持久化格式：(vid, pid) → 樣本列表。
#[derive(serde::Serialize, serde::Deserialize)]
struct StoredHistory {
    vid: u16,
    pid: u16,
    samples: Vec<StoredSample>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredSample {
    battery: u8,
    timestamp: chrono::DateTime<chrono::Local>,
}

fn default_store_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    base.join("MouseHub").join("battery_history.json")
}

impl BatteryTracker {
    pub fn new() -> Self {
        Self::with_path(default_store_path())
    }

    pub fn with_path(path: std::path::PathBuf) -> Self {
        let tracker = Self {
            trackers: Mutex::new(std::collections::HashMap::new()),
            store_path: Some(path),
            last_save: Mutex::new(None),
        };
        tracker.load_from_disk();
        tracker
    }

    /// 從磁碟載入歷史（啟動時）。
    fn load_from_disk(&self) {
        let path = match &self.store_path {
            Some(p) => p.clone(),
            None => return,
        };
        let Ok(content) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(histories) = serde_json::from_str::<Vec<StoredHistory>>(&content) else {
            return;
        };
        if let Ok(mut guard) = self.trackers.lock() {
            for h in histories {
                let mut tracker = Tracker::new();
                for s in h.samples {
                    tracker.samples.push_back(BatterySample {
                        battery: s.battery,
                        timestamp: s.timestamp,
                    });
                    tracker.last_battery = Some(s.battery);
                    tracker.last_record = Some(s.timestamp);
                }
                guard.insert((h.vid, h.pid), tracker);
            }
        }
    }

    /// 存檔到磁碟（每次更新後）。
    fn save_to_disk(&self) {
        let path = match &self.store_path {
            Some(p) => p.clone(),
            None => return,
        };
        if let Ok(guard) = self.trackers.lock() {
            let histories: Vec<StoredHistory> = guard
                .iter()
                .map(|(&(vid, pid), t)| StoredHistory {
                    vid,
                    pid,
                    samples: t
                        .samples
                        .iter()
                        .map(|s| StoredSample { battery: s.battery, timestamp: s.timestamp })
                        .collect(),
                })
                .collect();
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, serde_json::to_string(&histories).unwrap_or_default());
        }
    }

    /// 更新電量記錄，回傳 (剩餘時間預估, 充電趨勢)。
    pub fn update(&self, vid: u16, pid: u16, battery: Option<u8>) -> (Option<f64>, Option<bool>) {
        let battery = match battery {
            Some(b) => b,
            None => return (None, None),
        };
        let mut guard = match self.trackers.lock() {
            Ok(g) => g,
            Err(_) => return (None, None),
        };
        let tracker = guard.entry((vid, pid)).or_insert_with(Tracker::new);
        let result = tracker.update(battery);
        drop(guard);
        // 最多每 30 秒存一次檔
        let should_save = match self.last_save.lock().ok().and_then(|g| *g) {
            None => true,
            Some(t) => (chrono::Local::now() - t).num_seconds() >= 30,
        };
        if should_save {
            if let Ok(mut ls) = self.last_save.lock() {
                *ls = Some(chrono::Local::now());
            }
            self.save_to_disk();
        }
        result
    }

    pub fn history(&self, vid: u16, pid: u16) -> Vec<BatterySample> {
        self.trackers
            .lock()
            .ok()
            .and_then(|g| g.get(&(vid, pid)).map(|t| t.history()))
            .unwrap_or_default()
    }
}