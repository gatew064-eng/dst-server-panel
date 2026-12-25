//! Only affect this SteamCMD process. The content servers, manifests, chunk
//! verification and resume data stay under Steam's control.
use super::{Any, Jobs};
use camp_core::SteamProgress;
use std::process::Command;

#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) enum Profile {
    Multi,
    Http1,
    Stock,
}
impl Profile {
    pub fn parse(s: &str) -> Any<Self> {
        match s {
            "" | "auto" => Ok(Self::Multi),
            "http1" => Ok(Self::Http1),
            "stock" => Ok(Self::Stock),
            _ => Err("未知 SteamCMD 下载模式".into()),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Multi => "多源加速",
            Self::Http1 => "兼容模式",
            Self::Stock => "Steam 默认",
        }
    }
    pub fn retry(self) -> Self {
        if self == Self::Multi {
            Self::Http1
        } else {
            self
        }
    }
    pub fn apply(self, cmd: &mut Command) {
        let count = match self {
            Self::Stock => return,
            Self::Multi => "12",
            Self::Http1 => "6",
        };
        cmd.args([
            "+@cDefaultInitialDownloadSources",
            count,
            "+@cMaxInitialDownloadSources",
            count,
            "+@fDownloadRateImprovementToAddAnotherConnection",
            "1.1",
        ]);
        if self == Self::Http1 {
            cmd.args([
                "+@nClientDownloadEnableHTTP2PlatformLinux",
                "0",
                "+@nClientDownloadProbUseHTTP2IfAvailable",
                "0",
                "+@bRefreshDownloadSourcesFrequently",
                "1",
            ]);
        }
    }
}

// A Steam update reports a new byte counter at each phase. Never interpret
// preallocation, verification or commit work as network throughput.
fn parse(output: &str) -> Option<(&'static str, u64, u64)> {
    let last = output
        .rsplit(['\n', '\r'])
        .map(str::trim)
        .find(|v| !v.is_empty())?;
    let (_, state) = last.split_once("Update state (")?;
    let (_, state) = state.split_once(") ")?;
    let (label, stats) = state.split_once(", progress:")?;
    let (a, b) = stats.rsplit_once('(')?.1.split_once('/')?;
    let done = a.trim().parse::<u64>().ok()?;
    let total = b.split_once(')')?.0.trim().parse::<u64>().ok()?;
    if total == 0 || done > total {
        return None;
    }
    let phase = match label.trim() {
        "downloading" => "下载专服",
        "preallocating" => "预分配磁盘空间",
        "verifying update" | "validating" => "校验文件",
        "committing" => "写入文件",
        "staging" => "整理文件",
        _ => "准备安装",
    };
    Some((phase, done, total))
}

#[derive(Default)]
pub(super) struct Progress {
    last: Option<(&'static str, u64, u64)>,
    advanced: u64,
    samples: std::collections::VecDeque<(u64, u64)>,
}
impl Progress {
    fn sample(&mut self, output: &str, now: u64) -> Option<SteamProgress> {
        let Some((phase, done, total)) = parse(output) else {
            self.last = None;
            return None;
        };
        if !matches!(self.last,Some((p,d,t)) if p==phase && t==total && done>=d) {
            self.samples.clear();
            self.advanced = now;
        }
        if self.last != Some((phase, done, total)) {
            self.advanced = now;
        }
        self.last = Some((phase, done, total));
        let mut rate = 0;
        let mut idle = 0;
        if phase == "下载专服" && done < total {
            idle = now.saturating_sub(self.advanced);
            self.samples.push_back((now, done));
            while self.samples.len() > 5 {
                self.samples.pop_front();
            }
            if let Some(&(since, bytes)) = self.samples.front() {
                rate = done.saturating_sub(bytes) / now.saturating_sub(since).max(1);
            }
        }
        Some(SteamProgress {
            phase: phase.to_owned(),
            done,
            total,
            rate,
            idle,
        })
    }
    pub fn report(&mut self, jobs: &Jobs, output: &str, elapsed: u64) -> bool {
        let mut state = jobs.state.lock().unwrap();
        if !state.busy || !state.cancellable {
            return false;
        }
        let Some(p) = self.sample(output, elapsed) else {
            state.steam_progress = None;
            return false;
        };
        // One retry is allowed by the caller. Keep moving downloads alive even
        // if a low bandwidth ECS link takes longer than the old 90 minute cap.
        let stalled = p.idle >= 180;
        let title = format!("SteamCMD · {}", p.phase);
        if state.entries.last() != Some(&title) {
            if state.entries.len() >= 10 {
                state.entries.remove(0);
            }
            state.entries.push(title.clone());
        }
        state.stage = format!("{title} {:.1}%", 100.0 * p.done as f64 / p.total as f64);
        state.steam_progress = Some(p);
        stalled
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_progress_and_disk_are_separate() {
        let mut p = Progress::default();
        let a = "Update state (0x61) downloading, progress: 0.09 (4194304 / 4627557646)";
        let b = "Update state (0x61) downloading, progress: 1.43 (66373824 / 4627557646)";
        let disk = "Update state (0x81) verifying update, progress: 2.03 (93914848 / 4627557646)";
        assert_eq!(p.sample(a, 1).unwrap().rate, 0);
        assert_eq!(p.sample(b, 5).unwrap().rate, (66373824 - 4194304) / 4);
        assert_eq!(p.sample(b, 185).unwrap().idle, 180);
        assert_eq!(p.sample(disk, 190).unwrap().rate, 0);
        assert_eq!(p.sample(disk, 400).unwrap().idle, 0);
        assert!(p
            .sample("Success! App '343050' fully installed.", 401)
            .is_none());
    }
}
