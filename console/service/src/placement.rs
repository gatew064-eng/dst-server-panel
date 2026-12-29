//! Opt-in two-vCPU placement, only on the specific live children we own.
//! No PID comes from an HTTP request, no process group or host changes.
pub trait Affinity {
    fn allowed(&self, pid: u32) -> Option<Vec<usize>>;
    fn set(&mut self, pid: u32, cpus: &[usize]) -> bool;
}

#[cfg(target_os = "linux")]
pub struct Linux;
#[cfg(target_os = "linux")]
impl Affinity for Linux {
    fn allowed(&self, pid: u32) -> Option<Vec<usize>> {
        if pid == 0 || pid > i32::MAX as u32 {
            return None;
        }
        // SAFETY: the kernel writes into an initialized cpu_set_t of the
        // supplied size, and CPU_ISSET receives only representable indexes.
        unsafe {
            let mut set = std::mem::zeroed::<libc::cpu_set_t>();
            if libc::sched_getaffinity(pid as i32, std::mem::size_of_val(&set), &mut set) != 0 {
                return None;
            }
            Some(
                (0..libc::CPU_SETSIZE as usize)
                    .filter(|&n| libc::CPU_ISSET(n, &set))
                    .collect(),
            )
        }
    }
    fn set(&mut self, pid: u32, cpus: &[usize]) -> bool {
        if pid == 0
            || pid > i32::MAX as u32
            || cpus.is_empty()
            || cpus.iter().any(|n| *n >= libc::CPU_SETSIZE as usize)
        {
            return false;
        }
        // SAFETY: the bounded set is initialized and valid for the syscall.
        unsafe {
            let mut set = std::mem::zeroed::<libc::cpu_set_t>();
            for &cpu in cpus {
                libc::CPU_SET(cpu, &mut set);
            }
            libc::sched_setaffinity(pid as i32, std::mem::size_of_val(&set), &set) == 0
        }
    }
}

// One process leader per shard. queued is time runnable but waiting for a
// CPU, as a fraction of the same interval used to measure the main thread.
#[derive(Default, Clone, Copy)]
pub struct Load {
    pub main: f64,
    pub queued: f64,
    pub last_cpu: Option<usize>,
}

#[derive(Default)]
pub struct Placement {
    observed: Option<[u32; 2]>,
    original: Option<[usize; 2]>,
    disabled: bool,
    since: Option<u64>,
    last_sample: Option<u64>,
    rearm: u64,
    audit: u64,
    wait_before: [f64; 2],
    wait_since: Option<u64>,
    pressure_backoff: u64,
}
impl Placement {
    // Never restore a reaped PID or overwrite a newer operator affinity.
    fn restore(&mut self, os: &mut impl Affinity, now: [u32; 2]) -> bool {
        let (Some(ids), Some(pair)) = (self.observed, self.original.take()) else {
            return true;
        };
        let mut restored = true;
        // The hotter world may have kept the higher numbered CPU. Restore
        // the mask in the same ascending order returned by the kernel.
        let mut allowed = pair;
        allowed.sort_unstable();
        for i in 0..2 {
            if now[i] != ids[i] {
                continue;
            }
            match os.allowed(ids[i]) {
                Some(mask) if mask == [pair[i]] => restored &= os.set(ids[i], &allowed),
                None => restored = false,
                _ => (),
            }
        }
        restored
    }

    pub fn update(
        &mut self,
        os: &mut impl Affinity,
        ids: [u32; 2],
        ready: bool,
        capacity: u32,
        // None means the v2.0 fixed policy. Missing load samples in auto
        // mode are represented by idle loads, never by the fixed policy.
        auto: Option<[Load; 2]>,
        at: u64,
    ) -> Option<String> {
        let both = ready && !ids.contains(&0) && ids[0] != ids[1];
        let changed = self.observed != Some(ids);
        if changed || !both {
            let restored = self.restore(os, ids);
            let waiting = !changed && self.last_sample.is_none() && !self.disabled;
            *self = Self {
                observed: Some(ids),
                ..Default::default()
            };
            if !restored {
                self.disabled = true;
                return Some("无法完全恢复调度，请检查 CPU 亲和性".into());
            }
            if !both {
                return (!waiting).then(|| "等待双世界就绪，使用系统调度".into());
            }
        }
        if self.disabled || self.last_sample == Some(at) {
            return None;
        }
        let previous = self.last_sample.replace(at);
        if capacity != 2 {
            self.disabled = true;
            return Some("可用 CPU 数量不为 2，使用系统调度".into());
        }
        if let Some(pair) = self.original {
            // Re-check infrequently. Respect an external change to a mask.
            if at >= self.audit {
                self.audit = at + 30;
                if (0..2).any(|i| os.allowed(ids[i]).as_deref() != Some(&pair[i..=i])) {
                    let ok = self.restore(os, ids);
                    self.disabled = true;
                    return Some(
                        if ok {
                            "CPU 亲和性已变化，停止自动调整"
                        } else {
                            "亲和性检查失败，请检查系统调度"
                        }
                        .into(),
                    );
                }
            }
        }
        if let Some(loads) = auto {
            if previous.is_some_and(|prev| at.saturating_sub(prev) > 6) {
                self.wait_since = None;
                self.since = None;
            }
            let low = loads[0].main.min(loads[1].main);
            let sum = loads[0].main + loads[1].main;
            let wait = loads[0].queued.max(loads[1].queued);
            let pinned = self.original.is_some();
            // A busy cloud vCPU can become the bottleneck after placement.
            // Compare each leader to its own runnable wait, never TCP ping,
            // callback gaps, or a short CPU spike. Manual pinning is excluded.
            let worse = pinned && loads.iter().enumerate().any(|(i, l)| {
                l.main >= 12. && l.queued >= 8. && l.queued >= self.wait_before[i] + 5.
            });
            if worse {
                if at.saturating_sub(*self.wait_since.get_or_insert(at)) >= 6 {
                    self.wait_since = None;
                    self.since = None;
                    if !self.restore(os, ids) {
                        self.disabled = true;
                        return Some("自动分核解除失败，请检查 CPU 亲和性".into());
                    }
                    self.pressure_backoff = (self.pressure_backoff * 2).clamp(90, 600);
                    self.rearm = at.saturating_add(self.pressure_backoff);
                    return Some(format!(
                        "自动 · 分核后主线程排队增加，已恢复系统调度，{} 秒内不再分核",
                        self.pressure_backoff
                    ));
                }
            } else {
                self.wait_since = None;
            }
            // Require sustained demand from both worlds, or clear queue
            // pressure, before reducing the scheduler's freedom to migrate.
            let transition = if pinned {
                low < 12. || (sum < 55. && wait < 3.) || (low < 25. && wait >= 12.)
            } else {
                at >= self.rearm && low >= 22. && (sum >= 90. || wait >= 5.)
            };
            if !transition {
                self.since = None;
                return previous
                    .is_none()
                    .then(|| "自动 · 系统调度，观察双世界负载".into());
            }
            let held = at.saturating_sub(*self.since.get_or_insert(at));
            if held < if pinned { 14 } else { 6 } {
                return previous
                    .is_none()
                    .then(|| "自动 · 系统调度，观察双世界负载".into());
            }
            self.since = None;
            if pinned {
                self.rearm = at + 20;
                if !self.restore(os, ids) {
                    self.disabled = true;
                    return Some("自动分核解除失败，请检查 CPU 亲和性".into());
                }
                return Some("自动 · 负载回落或偏向单侧，已恢复系统调度".into());
            }
        } else if self.original.is_some() {
            return None;
        }
        // On any failure, avoid spinning or repeatedly changing masks.
        self.disabled = true;
        let Some(pair) = os
            .allowed(ids[0])
            .filter(|mask| mask.len() == 2 && os.allowed(ids[1]).as_ref() == Some(mask))
        else {
            return Some("两个主线程的可用 CPU 不符合条件，保留原调度".into());
        };
        let mut pair = [pair[0], pair[1]];
        if let Some(loads) = auto {
            // Avoid moving the hotter thread off its last CPU if possible.
            let hot = usize::from(loads[1].main > loads[0].main);
            if loads[hot].last_cpu == Some(pair[1 - hot]) {
                pair.swap(0, 1);
            }
        }
        if !os.set(ids[0], &pair[..1]) {
            return Some("系统未允许调整地面主线程，保留原调度".into());
        }
        self.original = Some(pair);
        if !os.set(ids[1], &pair[1..]) {
            let restored = self.restore(os, ids);
            return Some(
                if restored {
                    "洞穴未能分配，已恢复地面调度"
                } else {
                    "分配失败，请检查地面 CPU 亲和性"
                }
                .into(),
            );
        }
        self.disabled = false;
        self.wait_before = auto.map(|v| v.map(|l| l.queued)).unwrap_or_default();
        self.wait_since = None;
        self.audit = at + 30;
        let mode = if auto.is_some() { "自动" } else { "固定" };
        Some(format!(
            "{mode} · 地面 CPU {} · 洞穴 CPU {}",
            pair[0], pair[1]
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake {
        masks: [Vec<usize>; 2],
        fail: bool,
    }
    impl Affinity for Fake {
        fn allowed(&self, pid: u32) -> Option<Vec<usize>> {
            Some(self.masks[pid as usize - 1].clone())
        }
        fn set(&mut self, pid: u32, cpus: &[usize]) -> bool {
            if self.fail && pid == 2 {
                return false;
            }
            self.masks[pid as usize - 1] = cpus.to_vec();
            true
        }
    }
    #[test]
    fn only_two_ready_main_threads_and_restore_on_partial_failure() {
        let mut placement = Placement::default();
        let mut os = Fake {
            masks: [vec![3, 5], vec![3, 5]],
            fail: true,
        };
        placement.update(&mut os, [1, 2], true, 2, None, 0);
        assert_eq!(os.masks, [vec![3, 5], vec![3, 5]]);
        placement.update(&mut os, [1, 0], false, 2, None, 1);
        os.fail = false;
        placement.update(&mut os, [1, 2], true, 2, None, 2);
        assert_eq!(os.masks, [vec![3], vec![5]]);
        assert!(placement
            .update(&mut os, [1, 2], true, 2, None, 3)
            .is_none());
        placement.update(&mut os, [1, 0], false, 2, None, 4);
        assert_eq!(os.masks, [vec![3, 5], vec![5]]);
    }
    #[test]
    fn auto_releases_if_one_world_queues_after_pinning() {
        let mut p = Placement::default();
        let both = [vec![3, 5], vec![3, 5]];
        let mut os = Fake { masks: both.clone(), fail: false };
        let mut load = [Load { main: 52., queued: 1., ..Load::default() }; 2];
        for at in [0, 2, 4, 6] {
            p.update(&mut os, [1, 2], true, 2, Some(load), at);
        }
        load[1].queued = 12.;
        for at in [8, 10, 12] {
            p.update(&mut os, [1, 2], true, 2, Some(load), at);
        }
        assert_eq!(os.masks, [vec![3], vec![5]]);
        let note = p.update(&mut os, [1, 2], true, 2, Some(load), 14).unwrap();
        assert!(note.contains("排队增加"));
        assert_eq!(os.masks, both);
        for at in (16..100).step_by(2) {
            p.update(&mut os, [1, 2], true, 2, Some(load), at);
        }
        assert_eq!(os.masks, both);
    }
    #[test]
    fn auto_places_sustained_demand_and_releases_without_oscillation() {
        let mut p = Placement::default();
        let both = [vec![3, 5], vec![3, 5]];
        let mut os = Fake {
            masks: both.clone(),
            fail: false,
        };
        let busy = Some([
            Load {
                main: 31.,
                queued: 7.,
                last_cpu: Some(5),
            },
            Load {
                main: 56.,
                last_cpu: Some(3),
                ..Load::default()
            },
        ]);
        let quiet = Some([
            Load {
                main: 85.,
                ..Load::default()
            },
            Load::default(),
        ]);
        for at in [0, 2, 4] {
            p.update(&mut os, [1, 2], true, 2, busy, at);
        }
        assert_eq!(os.masks, both);
        p.update(&mut os, [1, 2], true, 2, busy, 6);
        assert_eq!(os.masks, [vec![5], vec![3]]);
        for at in (8..22).step_by(2) {
            p.update(&mut os, [1, 2], true, 2, quiet, at);
        }
        assert_eq!(os.masks, [vec![5], vec![3]]);
        p.update(&mut os, [1, 2], true, 2, quiet, 22);
        for at in (24..42).step_by(2) {
            p.update(&mut os, [1, 2], true, 2, busy, at);
        }
        assert_eq!(os.masks, both);
        for at in (42..=48).step_by(2) {
            p.update(&mut os, [1, 2], true, 2, busy, at);
        }
        os.masks[0] = vec![7];
        p.update(&mut os, [1, 2], true, 2, busy, 80);
        assert_eq!(os.masks, [vec![7], vec![3, 5]]);
    }
}
