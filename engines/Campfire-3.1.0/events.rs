// SPDX-License-Identifier: MIT
//! Snapshot compact listener lists in their actual storage order. The VM
//! verifies raw hash/array layouts and calls Lua itself. No retained roots.

/// # Safety
/// nodes has n GC64 Nodes, with values at offset zero, stride 24.
/// out has four u32 slots. Never inspect a deleted node's key.
#[no_mangle]
pub unsafe extern "C" fn camp_listener_order(nodes: *const u64, n: u32, out: *mut u32) -> i32 {
    let mut count = 0;
    for i in 0..n {
        let v = *nodes.add(i as usize * 3);
        if v == u64::MAX {
            continue;
        }
        if (v as i64) >> 47 != -12 || count == 4 {
            return -1;
        }
        *out.add(count) = i;
        count += 1;
    }
    count as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listener_snapshot_obeys_hash_order_and_size() {
        let mut m = [u64::MAX; 24];
        let mut seq = [0u32; 4];
        for i in [7usize, 5, 0, 2] {
            m[i * 3] = (!11u64 << 47) | 48;
        }
        unsafe {
            assert_eq!(camp_listener_order(m.as_ptr(), 8, seq.as_mut_ptr()), 4);
            assert_eq!(seq, [0, 2, 5, 7]);
            m[3] = m[0];
            assert_eq!(camp_listener_order(m.as_ptr(), 8, seq.as_mut_ptr()), -1);
            m[3] = u64::MAX;
            m[0] = 21;
            assert_eq!(camp_listener_order(m.as_ptr(), 8, seq.as_mut_ptr()), -1);
        }
    }
}
