// SPDX-License-Identifier: MIT
//! Ordinary FindEntities requests on repeatedly visited snapshots.
//!
//! A 16..63-row snapshot cannot use the dense partition (minimum 64).
//! Borrow its existing storage for contiguous coordinates, squared distances
//! and a geometric mask. Never store a GUID, a pointer or a tag decision in
//! this view. The host resets the shared first word on every replacement.
use super::{absence::Absence, complete_tags, hunt::Sectors, xyzg, Filter, Hit, Item};
use core::{arch::x86_64::*, mem};

const HOT: u32 = 0x4346_4e52;
const WIDTH: usize = 64;
#[repr(C)]
pub struct Near {
    visits: u32,
    rows: u32,
    origin: [u32; 3],
    radius2: u32,
    mask: u64,
    dirty: u32, // One bit per group of four positions.
    valid: u32,
    x: [f32; WIDTH],
    y: [f32; WIDTH],
    z: [f32; WIDTH],
    distance: [f32; WIDTH],
    radii: [u32; 8],
    masks: [u64; 8],
}
const _: () =
    assert!(mem::size_of::<Near>() == 1160 && mem::size_of::<Near>() <= mem::size_of::<Sectors>());
const _: () = assert!(mem::align_of::<Near>() <= mem::align_of::<Sectors>());

/// Only called by the existing row repair logic after a live identity
/// check. A failed or partial repair invalidates the entire view in C.
#[inline(always)]
pub(super) unsafe fn moved(storage: *mut Sectors, i: usize, n: usize, row: *const Item) {
    let state = &mut *storage.cast::<Near>();
    if state.visits == HOT && state.rows as usize == n && i < n && n < WIDTH {
        *state.x.get_unchecked_mut(i) = (*row).x;
        *state.y.get_unchecked_mut(i) = (*row).y;
        *state.z.get_unchecked_mut(i) = (*row).z;
        state.dirty |= 1u32 << (i >> 2);
    }
}

impl Near {
    // Convert packed rows to three streams only after repeated full walks.
    // A tail is padded in our own space. No read beyond the live rows.
    #[inline(never)]
    unsafe fn pack(&mut self, p: *const Item, n: usize) {
        let mut i = 0usize;
        while i + 4 <= n {
            let a = xyzg(p.add(i));
            let b = xyzg(p.add(i + 1));
            let c = xyzg(p.add(i + 2));
            let d = xyzg(p.add(i + 3));
            let ab = _mm_unpacklo_ps(a, b);
            let cd = _mm_unpacklo_ps(c, d);
            _mm_storeu_ps(self.x.as_mut_ptr().add(i), _mm_movelh_ps(ab, cd));
            _mm_storeu_ps(self.y.as_mut_ptr().add(i), _mm_movehl_ps(cd, ab));
            _mm_storeu_ps(
                self.z.as_mut_ptr().add(i),
                _mm_movelh_ps(_mm_unpackhi_ps(a, b), _mm_unpackhi_ps(c, d)),
            );
            i += 4;
        }
        while i < ((n + 3) & !3usize) {
            let a = &*p.add(i.min(n - 1));
            *self.x.get_unchecked_mut(i) = a.x;
            *self.y.get_unchecked_mut(i) = a.y;
            *self.z.get_unchecked_mut(i) = a.z;
            i += 1;
        }
        self.rows = n as u32;
        self.visits = HOT;
    }

    #[inline(always)]
    unsafe fn group(&mut self, i: usize, x: __m128, y: __m128, z: __m128, rr: __m128) -> u64 {
        let dx = _mm_sub_ps(x, _mm_loadu_ps(self.x.as_ptr().add(i)));
        let dy = _mm_sub_ps(y, _mm_loadu_ps(self.y.as_ptr().add(i)));
        let dz = _mm_sub_ps(z, _mm_loadu_ps(self.z.as_ptr().add(i)));
        // Keep the exact order of the scalar expression, including Y.
        let xy = _mm_add_ps(_mm_mul_ps(dx, dx), _mm_mul_ps(dy, dy));
        let d = _mm_add_ps(xy, _mm_mul_ps(dz, dz));
        _mm_storeu_ps(self.distance.as_mut_ptr().add(i), d);
        _mm_movemask_ps(_mm_cmple_ps(d, rr)) as u64
    }

    #[inline(always)]
    unsafe fn select(&mut self, p: *const Item, n: usize, x: f32, y: f32, z: f32, r2: f32) -> u64 {
        let init = self.visits != HOT || self.rows as usize != n;
        if init {
            self.pack(p, n);
        }
        let center = [x.to_bits(), y.to_bits(), z.to_bits()];
        let same_center = !init && self.origin == center;
        let same_radius = self.radius2 == r2.to_bits();
        let dirty = self.dirty;
        if same_center && same_radius && dirty == 0 {
            return self.mask;
        }
        // Repeated radii at one centre are common when several components
        // ask for overlapping ranges. An entry is geometry only. Changing
        // even one row discards all previous radii before any lookup.
        let ri = (r2.to_bits().wrapping_mul(0x9e37_79b1) >> 29) as usize;
        if !same_center || dirty != 0 {
            self.valid = 0;
        } else if self.valid & (1 << ri) != 0 && *self.radii.get_unchecked(ri) == r2.to_bits() {
            self.radius2 = r2.to_bits();
            self.mask = *self.masks.get_unchecked(ri);
            return self.mask;
        }
        let (x, y, z, rr) = (
            _mm_set1_ps(x),
            _mm_set1_ps(y),
            _mm_set1_ps(z),
            _mm_set1_ps(r2),
        );
        let mut mask;
        if same_center {
            mask = self.mask;
            let mut changed = dirty;
            while changed != 0 {
                let i = (changed.trailing_zeros() as usize) * 4;
                changed &= changed - 1;
                let bits = self.group(i, x, y, z, rr);
                mask = (mask & !(15u64 << i)) | (bits << i);
            }
            if !same_radius {
                // Reuse every distance when a caller requests another
                // radius around the same origin. The mask must change.
                mask = 0;
                let mut i = 0;
                while i < n {
                    let d = _mm_loadu_ps(self.distance.as_ptr().add(i));
                    mask |= (_mm_movemask_ps(_mm_cmple_ps(d, rr)) as u64) << i;
                    i += 4;
                }
            }
        } else {
            mask = 0;
            let mut i = 0;
            while i < n {
                mask |= self.group(i, x, y, z, rr) << i;
                i += 4;
            }
        }
        self.origin = center;
        self.radius2 = r2.to_bits();
        self.dirty = 0;
        self.mask = mask & ((1u64 << n) - 1);
        // A one-off centre only needs the primary mask above.
        if same_center {
            *self.radii.get_unchecked_mut(ri) = self.radius2;
            *self.masks.get_unchecked_mut(ri) = self.mask;
            self.valid |= 1 << ri;
        }
        self.mask
    }

    #[inline(always)]
    pub(super) unsafe fn emit(
        &self,
        p: *const Item,
        out: *mut Hit,
        mut allow: impl FnMut(*const Item) -> bool,
    ) -> u32 {
        let mut bits = self.mask;
        let mut used = 0usize;
        // Dense acceptance needs no repeated bit scans. Read retirement,
        // tags and identity from the live snapshot on every encounter.
        if bits == (1u64 << self.rows) - 1 {
            for i in 0..self.rows as usize {
                let row = p.add(i);
                if allow(row) {
                    out.add(used).write(Hit {
                        dist2: *self.distance.get_unchecked(i),
                        guid: (*row).guid,
                    });
                    used += 1;
                }
            }
            return used as u32;
        }
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let row = p.add(i);
            if allow(row) {
                out.add(used).write(Hit {
                    dist2: *self.distance.get_unchecked(i),
                    guid: (*row).guid,
                });
                used += 1;
            }
        }
        used as u32
    }
}

/// # Safety
/// One exclusively owned, already validated 16..63-row snapshot with
/// matching sector storage and no sparse index. No callback, reallocation
/// or GC can occur until return. out has n writable slots. The loader
/// reconciles additions before passing an exclusion proof or filter.
#[no_mangle]
pub unsafe extern "C" fn camp_near_hits(
    storage: *mut Sectors,
    p: *mut Item,
    n: u32,
    out: *mut Hit,
    filter: *const Filter,
    proof: *mut Absence,
    serial: u64,
    x: f32,
    y: f32,
    z: f32,
    rr: f32,
) -> u32 {
    let plane = &mut *storage.cast::<Near>();
    if plane.select(p, n as usize, x, y, z, rr) == 0 {
        return 0;
    }
    if filter.is_null() {
        return plane.emit(p, out, |a| *((*a).entity as *const u8).add(0x1f4) == 0);
    }
    let f = &*filter;
    if !f.rules.is_null() {
        let rules = &*f.rules;
        return plane.emit(p, out, |a| rules.accept::<true>(f, a));
    }
    macro_rules! collect {
        ($k:expr) => {{
            if f.positive == 0 {
                super::absence::scan::<$k, false>(
                    &mut *proof,
                    p,
                    core::ptr::null(),
                    n,
                    out,
                    f,
                    serial,
                    x,
                    y,
                    z,
                    rr,
                    Some(plane),
                )
            } else {
                plane.emit(p, out, |a| {
                    complete_tags(a.cast_mut());
                    f.accept::<$k>(a)
                })
            }
        }};
    }
    match f.nc {
        1 => collect!(1),
        2 => collect!(2),
        3 => collect!(3),
        4 => collect!(4),
        _ => super::camp_filtered_hits(p, core::ptr::null(), n, out, filter, x, y, z, rr),
    }
}
