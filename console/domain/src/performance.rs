//! Compact dashboard data. Only aggregates ever leave the performance recorder.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Averages {
    pub seconds: u64,
    pub main: f64,
    pub cpu: f64,
    pub pss: f64,
    pub frames: u64,
    pub long: u64,
    pub severe: u64,
    pub worst_ms: u32,
    pub ping_ms: Option<f64>,
    pub max_ping_ms: Option<u32>,
}
impl Averages {
    pub fn long_rate(&self) -> Option<f64> {
        (self.frames > 0).then(|| self.long as f64 * 1000. / self.frames as f64)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Stage {
    pub label: String,
    pub avg: Averages,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Trend {
    pub first: u32,
    pub last: u32,
    pub main: f64,
    pub pss: f64,
    pub long_rate: Option<f64>,
    pub ping: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Performance {
    pub note: String,
    pub save_failed: bool,
    pub distribution: [u8; 2],
    pub before: Option<Stage>,
    pub current: Option<Stage>,
    pub series: Vec<Trend>,
    pub days: u32,
    pub four_days: u32,
    pub four: Averages,
    pub season_days: [u32; 4],
    pub total: Averages,
    pub pss_peak: f64,
    pub free_low: Option<u64>,
    pub swap_peak: f64,
}
