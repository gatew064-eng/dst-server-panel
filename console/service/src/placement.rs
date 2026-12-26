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

#[derive(Default)]
pub struct Placement {
    attempted: Option<[u32; 2]>,
    original: Option<[usize; 2]>,
    waiting: bool,
}
impl Placement {
    // Never restore a reaped PID or overwrite a newer operator affinity.
    fn restore(&mut self, os: &mut impl Affinity, now: [u32; 2]) -> bool {
        let (Some(ids), Some(pair)) = (self.attempted.take(), self.original.take()) else {
            return true;
        };
        let mut restored = true;
        for i in 0..2 {
            if now[i] != ids[i] {
                continue;
            }
            match os.allowed(ids[i]) {
                Some(mask) if mask == [pair[i]] => restored &= os.set(ids[i], &pair),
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
    ) -> Option<String> {
        let both = ready && !ids.contains(&0) && ids[0] != ids[1];
        if !both && self.waiting {
            return None;
        }
        self.waiting = !both;
        if both && self.attempted == Some(ids) {
            return None;
        }
        if self.attempted.is_some() && !self.restore(os, ids) {
            return Some("无法完全恢复调度，请检查 CPU 亲和性".into());
        }
        if !both {
            return Some("等待双世界就绪，使用系统调度".into());
        }
        self.attempted = Some(ids);
        if capacity != 2 {
            return Some("可用 CPU 数量不为 2，使用系统调度".into());
        }
        let Some(pair) = os
            .allowed(ids[0])
            .filter(|mask| mask.len() == 2 && os.allowed(ids[1]).as_ref() == Some(mask))
        else {
            return Some("两个主线程的可用 CPU 不符合条件，保留原调度".into());
        };
        let pair = [pair[0], pair[1]];
        if !os.set(ids[0], &pair[..1]) {
            return Some("系统未允许调整地面主线程，保留原调度".into());
        }
        self.original = Some(pair);
        if !os.set(ids[1], &pair[1..]) {
            let restored = self.restore(os, ids);
            self.attempted = Some(ids);
            return Some(
                if restored {
                    "洞穴未能分配，已恢复地面调度"
                } else {
                    "分配失败，请检查地面 CPU 亲和性"
                }
                .into(),
            );
        }
        Some(format!("地面 CPU {} · 洞穴 CPU {}", pair[0], pair[1]))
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
        placement.update(&mut os, [1, 2], true, 2);
        assert_eq!(os.masks, [vec![3, 5], vec![3, 5]]);
        placement.update(&mut os, [1, 0], false, 2);
        os.fail = false;
        placement.update(&mut os, [1, 2], true, 2);
        assert_eq!(os.masks, [vec![3], vec![5]]);
        assert!(placement.update(&mut os, [1, 2], true, 2).is_none());
        placement.update(&mut os, [1, 0], false, 2);
        assert_eq!(os.masks, [vec![3, 5], vec![5]]);
    }
}
