// SPDX-License-Identifier: MIT
//! Optional dense ShareTarget / spatial filter. Keep the first 32
//! positions directly. Larger sets use one bit per row. Keep no Lua object or entity pointer
//! beyond the loader's already validated snapshot. No gameplay callbacks
//! are moved or skipped. A set bit is only a reason to check a candidate.
use super::{live_positive, Filter, Hit, Item};
use core::ptr;

const GROUPED: u32 = 0x8000;
const SCAN: u32 = 33;

#[inline(always)]
fn mark(w: &mut [u64; 32], i: usize) {
    w[(i >> 6) & 31] |= 1u64 << (i & 63);
}

/// Called only when the first 32 sorted positions have already been
/// stored and the next accepted record is at 'at'. Preserve 33 as the
/// unindexed sentinel. The low 15 bits are an upper bound on writes.
#[inline(never)]
pub(super) unsafe fn overflow(
    p: *const Item,
    n: usize,
    at: usize,
    a: u64,
    b: u64,
    first: u32,
    second: u32,
    positions: *mut u16,
) -> u32 {
    if n <= 64 || n > 2048 || at >= n {
        return SCAN;
    }
    // Input rows are distinct and strictly increasing. Count positions,
    // never neighbouring records. Only copy words within this snapshot.
    let mut bits = [0u64; 32];
    for i in 0..32 {
        mark(&mut bits, *positions.add(i) as usize);
    }
    mark(&mut bits, at);
    let mut count = 33;
    let limit = (n >> 1) as u32;
    if count > limit {
        return SCAN;
    }
    for i in at + 1..n {
        let v = p.add(i);
        let mask = (*v).tags;
        if mask & a != a && mask & b != b {
            continue;
        }
        let e = (*v).entity as *const u8;
        if *e.add(0x1f4) == 0 && !live_positive(e, first, second) {
            continue;
        }
        count += 1;
        if count > limit {
            return SCAN;
        }
        mark(&mut bits, i);
    }
    ptr::copy_nonoverlapping(
        bits.as_ptr().cast::<u8>(),
        positions.cast::<u8>(),
        n.div_ceil(64) * 8,
    );
    GROUPED | count
}

#[inline(always)]
unsafe fn visit<const N: usize>(
    p: *const Item,
    n: usize,
    positions: *const u16,
    out: *mut Hit,
    f: &Filter,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
) -> u32 {
    let words = n.div_ceil(64);
    let mut hits = 0usize;
    for j in 0..words {
        // The C storage has u16 alignment only. Read exactly 64 bits.
        let mut bits = ptr::read_unaligned(positions.add(4 * j).cast::<u64>());
        while bits != 0 {
            let i = j * 64 + bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let v = p.add(i);
            let dx = x - (*v).x;
            let dy = y - (*v).y;
            let dz = z - (*v).z;
            let d = dx * dx + dy * dy + dz * dz;
            if d <= r2 && f.accept::<N>(v) {
                out.add(hits).write(Hit {
                    dist2: d,
                    guid: (*v).guid,
                });
                hits += 1;
            }
        }
    }
    hits as u32
}

/// # Safety
/// n is 65..2048. 'positions' holds a 128-u16 buffer with an exact row mask for
/// this exact snapshot. The loader invalidates positions on movement and
/// bypasses them after relevant tag additions. Every entity and the filter
/// obey the same lifetime contract as camp_filtered_hits. The output
/// covers the encoded capacity, independently of the input arrays.
#[no_mangle]
pub unsafe extern "C" fn camp_group_hits(
    p: *const Item,
    n: u32,
    positions: *const u16,
    out: *mut Hit,
    f: *const Filter,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
) -> u32 {
    let f = &*f;
    macro_rules! group {
        ($n:expr) => {
            visit::<$n>(p, n as usize, positions, out, f, x, y, z, r2)
        };
    }
    match f.nc {
        1 => group!(1),
        2 => group!(2),
        3 => group!(3),
        4 => group!(4),
        _ => 0,
    }
}
