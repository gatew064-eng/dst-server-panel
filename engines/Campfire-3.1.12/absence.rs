// SPDX-License-Identifier: MIT
//! Negative filters for ordinary and small crowded cells. Every bit is
//! a *proof of absence*, never a positive target decision. Removing a
//! tag cannot invalidate it. Additions clear affected bits, membership
//! changes clear the plan. Positive membership and retirement remain live.
use super::{emit_hits, excludes, live_positive, Filter, Hit, Item};
use core::ptr;

#[repr(C)]
pub struct Absence {
    serial: u64,
    proven: u64,
    keys: [u32; 4],
    count: u32,
    reserved: u32,
}
const _: () = assert!(core::mem::size_of::<Absence>() == 40);

#[inline(always)]
pub(super) unsafe fn scan<const N: usize, const POS: bool>(
    state: &mut Absence,
    p: *const Item,
    pos: *const u16,
    n: u32,
    out: *mut Hit,
    f: &Filter,
    serial: u64,
    x: f32,
    y: f32,
    z: f32,
    rr: f32,
    plane: Option<&super::neighborhood::Near>,
) -> u32 {
    let mut keys = [0; 4];
    ptr::copy_nonoverlapping(f.deny, keys.as_mut_ptr(), N);
    let mut clean = if state.serial == serial && state.count == N as u32 && state.keys == keys {
        state.proven
    } else {
        state.serial = serial;
        state.keys = keys;
        state.count = N as u32;
        0
    };
    // Once every row is proven clean, the normal SIMD distance loop is
    // sufficient. Keep its live removal check; never cache final hits.
    // trailing_ones handles exactly 64 rows without shifting by 64.
    if !POS && pos.is_null() && clean.trailing_ones() >= n {
        if let Some(geometry) = plane {
            return geometry.emit(p, out, |a| *((*a).entity as *const u8).add(0x1f4) == 0);
        }
        return super::camp_plain_hits(p, n, out, x, y, z, rr);
    }
    let accept = |a: *const Item| {
        let e = (*a).entity as *const u8;
        if *e.add(0x1f4) != 0 {
            return false;
        }
        let bit = 1u64 << (a.offset_from(p) as usize);
        if clean & bit == 0 {
            let len = ptr::read_unaligned(e.add(0x160).cast::<u32>()) as usize;
            if len > 0 {
                let tags = ptr::read_unaligned(e.add(0x150).cast::<*const u32>());
                if tags.is_null() || !excludes::<N>(tags, len, keys.as_ptr()) {
                    return false;
                }
            }
            clean |= bit;
        }
        !POS || live_positive(e, f.first, f.second)
    };
    let count = if let Some(geometry) = plane {
        geometry.emit(p, out, accept)
    } else {
        emit_hits(p, pos, n, out, x, y, z, rr, accept)
    };
    state.proven = clean;
    count
}

/// # Safety
/// p has at most 64 rows, pos is null for a full scan or references n
/// ordered row numbers. out has n slots. Only for exclusion-only queries
/// or one exact indexed positive and up to four exclusion tags. The
/// loader owns the state exclusively and clears count before reuse.
#[no_mangle]
pub unsafe extern "C" fn camp_absence_hits(
    state: *mut Absence,
    p: *const Item,
    pos: *const u16,
    n: u32,
    out: *mut Hit,
    filter: *const Filter,
    serial: u64,
    x: f32,
    y: f32,
    z: f32,
    rr: f32,
) -> u32 {
    let f = &*filter;
    macro_rules! invoke {
        ($k:expr,$pos:expr) => {
            scan::<$k, $pos>(&mut *state, p, pos, n, out, f, serial, x, y, z, rr, None)
        };
    }
    match (f.positive != 0, f.nc) {
        (false, 1) => invoke!(1, false),
        (false, 2) => invoke!(2, false),
        (false, 3) => invoke!(3, false),
        (false, 4) => invoke!(4, false),
        (true, 1) => invoke!(1, true),
        (true, 2) => invoke!(2, true),
        (true, 3) => invoke!(3, true),
        (true, 4) => invoke!(4, true),
        _ => 0,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fully_clear_dense_cell_still_checks_range_and_removal() {
        let mut entities = [[0u8; 512]; 64];
        let mut rows: [Item; 64] = core::array::from_fn(|i| Item {
            guid: i as u32,
            x: i as f32,
            y: 0.,
            z: 0.,
            tags: u64::MAX,
            entity: entities[i].as_ptr() as usize,
        });
        let denied = [73u32];
        let f = Filter {
            must: 0,
            any: 0,
            added: 0,
            excluded: [0; 4],
            first: 0,
            second: 0,
            positive: 0,
            nc: 1,
            deny: denied.as_ptr(),
            rules: core::ptr::null(),
        };
        unsafe {
            let mut cache: Absence = core::mem::zeroed();
            let mut hits: [Hit; 64] = core::mem::zeroed();
            let mut ask = |serial, r| {
                camp_absence_hits(
                    &mut cache,
                    rows.as_mut_ptr(),
                    ptr::null(),
                    64,
                    hits.as_mut_ptr(),
                    &f,
                    serial,
                    0.,
                    0.,
                    0.,
                    r,
                )
            };
            assert_eq!(ask(1, 4096.), 64);
            entities[3][0x1f4] = 1;
            assert_eq!(ask(1, 16.), 4);
            let e = entities[1].as_mut_ptr();
            ptr::write_unaligned(e.add(0x150).cast::<*const u32>(), denied.as_ptr());
            ptr::write_unaligned(e.add(0x160).cast::<u32>(), 1);
            assert_eq!(ask(2, 16.), 3);
            assert_eq!(hits[2].guid, 4);
        }
    }

    #[test]
    fn newly_added_exclusions_and_removals_take_effect_now() {
        let mut entities = [[0u8; 512]; 64];
        let mut current = [56u32, 88];
        let rows: [Item; 64] = core::array::from_fn(|i| Item {
            guid: i as u32,
            x: 0.,
            y: 0.,
            z: 0.,
            tags: u64::MAX,
            entity: entities[i].as_ptr() as usize,
        });
        let denied = [88, 89, 90, 91];
        let pos = [0u16, 63];
        let mut cache: Absence = unsafe { core::mem::zeroed() };
        let mut hits: [Hit; 2] = unsafe { core::mem::zeroed() };
        let f = Filter {
            must: 0,
            any: 0,
            added: 0,
            excluded: [0; 4],
            first: 56,
            second: 56,
            positive: 1,
            nc: 3,
            deny: denied.as_ptr(),
            rules: core::ptr::null(),
        };
        unsafe {
            let mut ask = |serial| {
                camp_absence_hits(
                    &mut cache,
                    rows.as_ptr(),
                    pos.as_ptr(),
                    2,
                    hits.as_mut_ptr(),
                    &f,
                    serial,
                    0.,
                    0.,
                    0.,
                    1.,
                )
            };
            let e = entities[63].as_mut_ptr();
            ptr::write_unaligned(e.add(0x150).cast::<*const u32>(), current.as_ptr());
            ptr::write_unaligned(e.add(0x160).cast::<u32>(), 1);
            assert_eq!(ask(7), 1);
            ptr::write_unaligned(e.add(0x160).cast::<u32>(), 2);
            assert_eq!(ask(8), 0);
            ptr::write_unaligned(e.add(0x160).cast::<u32>(), 1);
            assert_eq!(ask(8), 1);
            *e.add(0x1f4) = 1;
            assert_eq!(ask(8), 0);
            *e.add(0x1f4) = 0;
            current[0] = 77;
            assert_eq!(ask(8), 0);
            assert_eq!(current[0], 77);
        }
    }
}
