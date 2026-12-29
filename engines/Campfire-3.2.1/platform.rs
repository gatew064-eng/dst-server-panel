// SPDX-License-Identifier: MIT
//! Registered proximity searches, including walkable platforms. Reuse
//! positions only when the loader can prove the membership and movement
//! generations still match. Inspect the engine's registration records
//! afresh for every in-range actor. Neither an empty result nor a boat
//! position is cached across calls here.
use super::{distances4, hunt::Sectors, Item};
use core::{arch::x86_64::*, ptr};

#[inline(always)]
unsafe fn known_empty(row: *const Item, key: __m128i, stamp: u16) -> bool {
    let e = (*row).entity as *const u8;
    if *e.add(0x1f4) != 0 {
        return true;
    }
    let regs = _mm_loadu_si128(e.add(0x100).cast());
    let hits = _mm_movemask_epi8(_mm_cmpeq_epi16(regs, key)) as u32;
    if hits == 0 {
        return false;
    }
    // Two mask bits per u16. The first entry wins, even in the
    // presence of a duplicate ID. Little-endian { result, minute }.
    let off = hits.trailing_zeros() as usize;
    ptr::read_unaligned(e.add(0x110 + off).cast::<u16>()) == stamp
}

/// Return 1 only if a full engine search would neither find a candidate
/// nor refresh any registration stamp in this cell. Zero delegates the
/// entire query, so a single possible platform always takes the host path.
/// # Safety
/// Borrow n current packed rows (8..2048) from the loader. The current
/// entities are live through byte 0x1f4, no Lua/engine calls during scan.
/// id and minute were validated and narrowed by the original host adapter.
/// sectors is null or the current slot for exactly these rows.
#[no_mangle]
pub unsafe extern "C" fn camp_registered_cell(
    p: *const Item,
    n: usize,
    id: u32,
    minute: u32,
    sectors: *const Sectors,
    x: f32,
    y: f32,
    z: f32,
    rr: f32,
) -> u32 {
    let key = _mm_set1_epi16((id | 0x8000) as i16);
    let stamp = (minute as u16) << 8;
    // The same ordered row masks serve ordinary and registered queries.
    // Split/refit reject non-finite coordinates, including height. On
    // any uncertainty the unordered SIMD scan below remains authoritative.
    if !sectors.is_null() {
        let s = &*sectors;
        if let Some(visible) = s.visible(x, z, rr) {
            if visible == 0 {
                return 1;
            }
            for w in 0..n.div_ceil(64) {
                let mut rows = s.visible_rows(w, visible);
                while rows != 0 {
                    let i = (w << 6) + rows.trailing_zeros() as usize;
                    rows &= rows - 1;
                    let a = p.add(i);
                    let dx = x - (*a).x;
                    let dy = y - (*a).y;
                    let dz = z - (*a).z;
                    if !(dx * dx + dy * dy + dz * dz > rr) && !known_empty(a, key, stamp) {
                        return 0;
                    }
                }
            }
            return 1;
        }
    }
    let (qx, qy, qz) = (_mm_set1_ps(x), _mm_set1_ps(y), _mm_set1_ps(z));
    let radius = _mm_set1_ps(rr);
    let mut i = 0;
    while i + 4 <= n {
        let d = distances4(p, i, qx, qy, qz);
        // The original check is !(d > rr), including unordered lanes.
        let mut maybe = _mm_movemask_ps(_mm_cmpngt_ps(d, radius)) as u32;
        while maybe != 0 {
            let at = i + maybe.trailing_zeros() as usize;
            if !known_empty(p.add(at), key, stamp) {
                return 0;
            }
            maybe &= maybe - 1;
        }
        i += 4;
    }
    while i < n {
        let row = p.add(i);
        let dx = x - (*row).x;
        let dy = y - (*row).y;
        let dz = z - (*row).z;
        if !(dx * dx + dy * dy + dz * dz > rr) && !known_empty(row, key, stamp) {
            return 0;
        }
        i += 1;
    }
    1
}
