// SPDX-License-Identifier: MIT
//! Snapshot event listeners in live pairs/ipairs order. The VM keeps all
//! roots alive. We cannot call Lua, allocate, keep a pointer, or expose
//! a partial list on failure.
use core::ptr;

const NIL: u64 = u64::MAX;
const MASK: u64 = (1u64 << 47) - 1;
const MAX: usize = 8;
#[inline(always)]
unsafe fn u32_at(p: *const u8, i: usize) -> u32 {
    ptr::read_unaligned(p.add(i).cast::<u32>())
}

/// # Safety
/// nodes covers n aligned 24-byte GC64 Nodes. Only a non-nil GCtab
/// value grants access to its table header. The VM asserts every layout
/// offset at compile time, and reserves eight stack slots after top.
#[no_mangle]
pub unsafe extern "C" fn camp_listener_snapshot(nodes: *const u64, n: u32, out: *mut u64) -> i32 {
    let mut count = 0;
    for i in 0..n as usize {
        let raw = *nodes.add(3 * i);
        if raw == NIL {
            continue;
        }
        if (raw as i64) >> 47 != -12 {
            return -1;
        }
        let t = (raw & MASK) as *const u8;
        if ptr::read_unaligned(t.add(32).cast::<u64>()) != 0
            || u32_at(t, 52) != 0
            || (u32_at(t, 56) & 0x8000_0000) != 0
        {
            return -1;
        }
        let size = u32_at(t, 48) as usize;
        if size > 1 {
            let slots = ptr::read_unaligned(t.add(16).cast::<*const u64>());
            for j in 1..size {
                let v = *slots.add(j);
                if v == NIL {
                    break;
                }
                if count == MAX || (v as i64) >> 47 != -9 {
                    return -1;
                }
                out.add(count).write(v);
                count += 1;
            }
        }
    }
    count as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listener_snapshot_ignores_tombstones_and_stops_at_holes() {
        let mut root = [NIL; 24];
        let mut a = [NIL; 10];
        for i in 1..10 {
            a[i] = (!8u64 << 47) | i as u64;
        }
        let mut t = [0u64; 8];
        t[2] = a.as_ptr() as u64;
        t[6] = 10;
        let raw = t.as_ptr() as u64;
        if raw > MASK {
            return;
        }
        root[6] = (!11u64 << 47) | raw;
        let mut seq = [0u64; 8];
        unsafe {
            assert_eq!(
                camp_listener_snapshot(root.as_ptr(), 8, seq.as_mut_ptr()),
                -1
            );
            a[8] = NIL;
            assert_eq!(
                camp_listener_snapshot(root.as_ptr(), 8, seq.as_mut_ptr()),
                7
            );
            assert_eq!(seq[..7], a[1..8]);
            root[3] = root[6];
            a[4] = NIL;
            assert_eq!(
                camp_listener_snapshot(root.as_ptr(), 8, seq.as_mut_ptr()),
                6
            );
            assert_eq!(seq[..3], seq[3..6]);
            t[4] = 1;
            assert_eq!(
                camp_listener_snapshot(root.as_ptr(), 8, seq.as_mut_ptr()),
                -1
            );
        }
    }
}
