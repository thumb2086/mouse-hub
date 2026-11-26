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

    fn update(&mut self, battery: u8) -> Option<f64> {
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
        self.estimate()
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
        if drain_per_hour < 0.1 {
            return None;
        }
        Some(last.battery as f64 / drain_per_hour)
    }

    fn history(&self) -> Vec<BatterySample> {
        self.samples.iter().cloned().collect()
    }
}

pub struct BatteryTracker {
    trackers: Mutex<std::collections::HashMap<(u16, u16), Tracker>>,
}

impl BatteryTracker {
    pub fn new() -> Self {
        Self {
            trackers: Mutex::new(std::collections::HashMap::new()),
        }
    }

    pub fn update(&self, vid: u16, pid: u16, battery: Option<u8>, charging: bool) -> Option<f64> {
        let battery = battery?;
        // 充電中也記錄（用於充電曲線），但不預估剩餘時間
        let mut guard = self.trackers.lock().ok()?;
        let tracker = guard.entry((vid, pid)).or_insert_with(Tracker::new);
        tracker.update(battery);
        if charging {
            None
        } else {
            tracker.estimate()
        }
    }

    pub fn history(&self, vid: u16, pid: u16) -> Vec<BatterySample> {
        self.trackers
            .lock()
            .ok()
            .and_then(|g| g.get(&(vid, pid)).map(|t| t.history()))
            .unwrap_or_default()
    }
}