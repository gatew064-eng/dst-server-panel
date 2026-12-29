// SPDX-License-Identifier: MIT
//! Ordinary spatial requests. All input spans are borrowed for one
//! synchronous lookup. No result, component pointer or Lua key is retained.
use super::{camp_first_column, camp_next_column, Cell, Hit, STARTS};
use core::{arch::x86_64::*, sync::atomic::Ordering};

/// Both the Sim proxy and the JIT direct bridge need validated cell
/// coordinates before parsing tags. Divide the four *rounded* edges by
/// the cell width exactly once. Never replace division by multiplication
/// by a reciprocal on negative or exactly representable cell boundaries.
///
/// # Safety
/// out must cover four i32s. The caller rejects invalid radii and sizes.
#[no_mangle]
pub unsafe extern "C" fn camp_query_bounds(
    out: *mut i32,
    x: f32,
    z: f32,
    radius: f32,
    size: f32,
) -> u32 {
    let center = _mm_setr_ps(x, z, x, z);
    let edges = _mm_add_ps(center, _mm_setr_ps(-radius, -radius, radius, radius));
    let grid = _mm_div_ps(edges, _mm_set1_ps(size));
    let valid = _mm_and_ps(
        _mm_cmpge_ps(grid, _mm_set1_ps(-8388608.0)),
        _mm_cmplt_ps(grid, _mm_set1_ps(8388608.0)),
    );
    if _mm_movemask_ps(valid) != 15 {
        return 0;
    }
    let ints = _mm_cvttps_epi32(grid);
    let negative = _mm_cmpgt_ps(_mm_cvtepi32_ps(ints), grid);
    let floor = _mm_add_epi32(ints, _mm_castps_si128(negative));
    _mm_storeu_si128(out.cast(), floor);
    1
}

/// Plan several column starts in one pass. The 4 KiB hint directory is
/// shared with single-column lookups. Every offset is revalidated against
/// *both* current neighbours. A shifted vector or a hash collision merely
/// changes where the search starts. Never retain a cell or entity pointer.
///
/// # Safety
/// base contains n lexicographically sorted cells, stable during this call.
/// out holds width disjoint writable offsets. The validated range covers
/// 2..=16 consecutive columns within +/-2^23.
#[no_mangle]
pub unsafe extern "C" fn camp_query_columns(
    base: *const Cell,
    n: usize,
    x: i32,
    z: i32,
    width: usize,
    out: *mut usize,
) {
    let mut at = camp_first_column(base, n, x, z);
    out.write(at);
    for i in 1..width {
        at = next_start(base, n, at, x + i as i32, z);
        out.add(i).write(at);
    }
}

// Previous column searches end before the new key. An offset hint is
// usable only when the current neighbours establish the exact boundary.
// This is shared with the clipped window, where Z may vary by column.
#[inline(always)]
pub(super) unsafe fn next_start(
    base: *const Cell,
    n: usize,
    mut at: usize,
    x: i32,
    z: i32,
) -> usize {
    let before = |i: usize| {
        let c = &*base.add(i);
        c.x < x || (c.x == x && c.z < z)
    };
    if at < n && before(at) {
        let hkey = (x as u32).wrapping_mul(0x9e3779b1) ^ (z as u32).wrapping_mul(0x85ebca6b);
        let slot = STARTS.get_unchecked((hkey >> 22) as usize);
        let h = slot.load(Ordering::Relaxed) as usize;
        if h > at && h <= n && (h == n || !before(h)) && before(h - 1) {
            return h;
        }
        at += 1;
        at += camp_next_column(base.add(at), n - at, x, z);
        slot.store(at as u32, Ordering::Relaxed);
    }
    at
}

// The Ents table may have moved or changed between calls. Consume only
// the current array and chains, without keeping addresses across Lua.
#[inline(always)]
unsafe fn row_key(id: u32, nodes: *const u64, inv: u64, divisor: u32) -> (*const u64, u64) {
    let key = (id as f64).to_bits();
    let hash = (key as u32).wrapping_add((key >> 32) as u32);
    let lo = inv.wrapping_mul(hash as u64);
    let slot = ((lo as u128 * divisor as u128) >> 64) as usize;
    (nodes.add(slot * 3), key)
}

#[inline(always)]
unsafe fn follow(mut node: *const u64, key: u64) -> u64 {
    loop {
        let k = *node.add(1);
        if k == key || (key == 0 && k == 1u64 << 63) {
            return *node;
        }
        node = *node.add(2) as *const u64;
        if node.is_null() {
            return u64::MAX;
        }
    }
}

/// Pipeline pairs of numeric hash probes. The caller gets a positive
/// array slot directly and never retains a reference between invocations.
/// Avoid the second hash that a separate look-ahead prefetch would cost.
///
/// # Safety
/// The rooted table has ordinary 24-byte GC64 nodes, the current (hmask | 1)
/// divisor and the matching reciprocal. src, out are disjoint,
/// readable / writable for n elements. No allocation, GC or Lua calls.
#[no_mangle]
pub unsafe extern "C" fn camp_query_gather(
    src: *const Hit,
    n: usize,
    out: *mut u64,
    array: *const u64,
    asize: u32,
    nodes: *const u64,
    divisor: u32,
    inv: u64,
) {
    gather(
        |i| (*src.add(i)).guid,
        n,
        out,
        array,
        asize,
        nodes,
        divisor,
        inv,
    );
}

/// Direct registered calls own a native pointer vector and cannot run
/// a finalizer between nothrow allocation and the last output store.
/// Consume IDs in order, without materializing another array of IDs.
///
/// # Safety
/// Same destination and table invariants as camp_query_gather. src holds
/// n live pointers. Each entity has a readable u32 identifier at 0x08.
#[no_mangle]
pub unsafe extern "C" fn camp_registered_gather(
    src: *const *const u8,
    n: usize,
    out: *mut u64,
    array: *const u64,
    asize: u32,
    nodes: *const u64,
    divisor: u32,
    inv: u64,
) {
    gather(
        |i| core::ptr::read_unaligned((*src.add(i)).add(8).cast::<u32>()),
        n,
        out,
        array,
        asize,
        nodes,
        divisor,
        inv,
    );
}

#[inline(always)]
unsafe fn gather(
    get_id: impl Fn(usize) -> u32,
    n: usize,
    out: *mut u64,
    array: *const u64,
    asize: u32,
    nodes: *const u64,
    divisor: u32,
    inv: u64,
) {
    // Ordinary Ents is often hash-only. With at most slot zero there
    // cannot be a positive array index. Read both main keys before
    // walking either collision chain, without caching a mutable entry.
    if asize <= 1 {
        let mut i = 0;
        while i + 2 <= n {
            let (a, ka) = row_key(get_id(i), nodes, inv, divisor);
            let (b, kb) = row_key(get_id(i + 1), nodes, inv, divisor);
            let hit_a = *a.add(1) == ka;
            let hit_b = *b.add(1) == kb;
            let v0 = if hit_a { *a } else { follow(a, ka) };
            let v1 = if hit_b { *b } else { follow(b, kb) };
            out.add(i).write(v0);
            out.add(i + 1).write(v1);
            i += 2;
        }
        if i < n {
            let (p, key) = row_key(get_id(i), nodes, inv, divisor);
            out.add(i).write(follow(p, key));
        }
        return;
    }
    let prepare = |i: usize| {
        let id = get_id(i);
        if id != 0 && id < asize {
            (array.add(id as usize), u64::MAX)
        } else {
            row_key(id, nodes, inv, divisor)
        }
    };
    let read = |(node, key): (*const u64, u64)| {
        if key == u64::MAX {
            *node
        } else {
            follow(node, key)
        }
    };
    let mut i = 0;
    while i + 2 <= n {
        let a = prepare(i);
        let b = prepare(i + 1);
        out.add(i).write(read(a));
        out.add(i + 1).write(read(b));
        i += 2;
    }
    if i < n {
        out.add(i).write(read(prepare(i)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rectangle_respects_negative_and_exact_grid_edges() {
        let mut dst = [0i32; 4];
        for (x, z, r, w) in [
            (-0.0, 0.0, 0.0, 2.0),
            (-11.25, 6.0, 2.0, 4.0),
            (-8.0, -8.000001, 8.0, 4.0),
            (23.31, -41.251, 10.5, 3.5),
        ] {
            assert_eq!(
                unsafe { camp_query_bounds(dst.as_mut_ptr(), x, z, r, w) },
                1
            );
            assert_eq!(
                dst,
                [x - r, z - r, x + r, z + r].map(|v| (v / w).floor() as i32)
            );
        }
        assert_eq!(
            unsafe { camp_query_bounds(dst.as_mut_ptr(), f32::NAN, 0., 1., 2.) },
            0
        );
    }
    #[test]
    fn planned_columns_revalidate_insertions_holes_and_ties() {
        let mut cells = Vec::new();
        for x in [-10, -7, -5, 1, 4, 5, 6] {
            for z in [-8, -1, -1, 2, 6, 10] {
                cells.push(Cell {
                    x,
                    z,
                    bounds: [0; 3],
                });
            }
        }
        let mut starts = [usize::MAX; 16];
        for pass in 0..4 {
            if pass == 1 {
                cells.insert(
                    6,
                    Cell {
                        x: -8,
                        z: 0,
                        bounds: [0; 3],
                    },
                )
            }
            if pass == 2 {
                cells.drain(2..26);
            }
            if pass == 3 {
                cells.clear();
            }
            for z in [-4, -1, 0, 6, 7] {
                unsafe {
                    camp_query_columns(cells.as_ptr(), cells.len(), -9, z, 16, starts.as_mut_ptr());
                }
                for (i, v) in starts.iter().enumerate() {
                    let x = i as i32 - 9;
                    assert_eq!(*v, cells.partition_point(|c| (c.x, c.z) < (x, z)));
                }
            }
        }
    }
    #[test]
    fn gather_rechecks_array_and_collision_chain_in_order() {
        let hits = [1, 0, 500, 501, 2].map(|guid| Hit { dist2: 0., guid });
        let mut array = [66u64, 1, 2];
        let mut tail = [42u64, 500f64.to_bits(), 0];
        let nodes = [19u64, (-0f64).to_bits(), tail.as_mut_ptr() as u64];
        let mut dst = [0u64; 5];
        for i in 0..2 {
            unsafe {
                camp_query_gather(
                    hits.as_ptr(),
                    hits.len(),
                    dst.as_mut_ptr(),
                    array.as_ptr(),
                    3,
                    nodes.as_ptr(),
                    1,
                    0,
                )
            };
            assert_eq!(dst, [1 + i, 19, 42 + i, u64::MAX, 2]);
            for width in [0, 1] {
                unsafe {
                    camp_query_gather(
                        hits.as_ptr(),
                        hits.len(),
                        dst.as_mut_ptr(),
                        array.as_ptr(),
                        width,
                        nodes.as_ptr(),
                        1,
                        0,
                    )
                };
                assert_eq!(dst, [u64::MAX, 19, 42 + i, u64::MAX, u64::MAX]);
            }
            tail[0] += 1;
            array[1] += 1;
        }
    }
}
