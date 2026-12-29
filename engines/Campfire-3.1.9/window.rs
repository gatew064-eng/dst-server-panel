// SPDX-License-Identifier: MIT
//! Grid geometry for ordinary queries across several columns. A slot stores
//! only the mathematical outline of a circle on an empty grid. The current
//! sorted cells, movement, tags, retirement flags and Lua results have no
//! lifetime in this cache. The loader supplies private per-thread storage.
use super::{camp_first_column, ordinary::next_start, Cell};
use core::{arch::x86_64::*, mem, ptr};

#[repr(C)]
pub struct Outline {
    shape: [u32; 4],
    bounds: [i32; 4],
    visible: [u16; 16],
}
#[repr(C)]
pub struct Column {
    first: u32,
    visible: u16,
    top: u16,
}
const _: () = assert!(mem::size_of::<Outline>() == 64 && mem::size_of::<Column>() == 8);

/// At most four sets of four Z cells. The stock test explicitly accepts
/// a cell when either half-open axis contains the center. Preserve this
/// even at the rounded boundaries of negative cells. Use the same
/// multiply, then add for the upper edge and the same ordered '>' test.
#[inline(never)]
unsafe fn prepare(slot: &mut Outline, shape: [u32; 4], bounds: [i32; 4]) {
    let [lx, lz, hx, hz] = bounds;
    let [x, z, rr, size] = shape.map(f32::from_bits);
    let width = (hx - lx + 1) as usize;
    let height = (hz - lz + 1) as usize;
    let all = (1u32 << height) - 1;
    let groups = (height + 3) >> 2;
    let step = _mm_set1_ps(size);
    let qz = _mm_set1_ps(z);
    let radius = _mm_set1_ps(rr);
    let mut square = [_mm_setzero_ps(); 4];
    let mut inside = 0u32;
    for j in 0..groups {
        let base = lz + (j as i32) * 4;
        let grid = _mm_cvtepi32_ps(_mm_setr_epi32(base, base + 1, base + 2, base + 3));
        let lo = _mm_mul_ps(grid, step);
        let hi = _mm_add_ps(lo, step);
        let in_row = _mm_and_ps(_mm_cmple_ps(lo, qz), _mm_cmplt_ps(qz, hi));
        inside |= (_mm_movemask_ps(in_row) as u32) << (4 * j);
        let dz = _mm_sub_ps(qz, _mm_max_ps(lo, _mm_min_ps(hi, qz)));
        *square.get_unchecked_mut(j) = _mm_mul_ps(dz, dz);
    }
    for i in 0..width {
        let lo = (lx + i as i32) as f32 * size;
        let hi = lo + size;
        let mut enabled = all;
        if !(x >= lo && x < hi) {
            let dx = x - if x < lo {
                lo
            } else if x > hi {
                hi
            } else {
                x
            };
            let d = _mm_set1_ps(dx * dx);
            let mut skip = 0;
            for j in 0..groups {
                let dd = _mm_add_ps(d, *square.get_unchecked(j));
                skip |= (_mm_movemask_ps(_mm_cmpgt_ps(dd, radius)) as u32) << (4 * j);
            }
            enabled &= !skip | inside;
        }
        *slot.visible.get_unchecked_mut(i) = enabled as u16;
    }
    slot.bounds = bounds;
    slot.shape = shape;
}

/// # Safety
/// base is a stable vector of n sorted cells. bounds has four validated
/// coordinates, both spans in 3..=16. cache contains 32 independent
/// initialized slots; dst holds one Column for every X in the rectangle.
/// Neither aliases the source. x, z and positive size are finite.
#[no_mangle]
pub unsafe extern "C" fn camp_query_window(
    base: *const Cell,
    n: usize,
    bounds: *const i32,
    dst: *mut Column,
    cache: *mut Outline,
    x: f32,
    z: f32,
    rr: f32,
    size: f32,
) {
    let limits = ptr::read_unaligned(bounds.cast::<[i32; 4]>());
    let [lx, lz, hx, _] = limits;
    let shape = [x.to_bits(), z.to_bits(), rr.to_bits(), size.to_bits()];
    let h = shape[0].rotate_left(7) ^ shape[1].rotate_right(5) ^ shape[2];
    let idx = (h.wrapping_mul(0x9e37_79b1) >> 27) as usize;
    let outline = &mut *cache.add(idx);
    if outline.shape != shape || outline.bounds != limits {
        prepare(outline, shape, limits);
    }
    let width = (hx - lx + 1) as usize;
    let mut at = 0usize;
    let mut first = true;
    for i in 0..width {
        let visible = *outline.visible.get_unchecked(i);
        if visible == 0 {
            dst.add(i).write(Column {
                first: 0,
                visible,
                top: 0,
            });
            continue;
        }
        let cx = lx + i as i32;
        let low = lz + visible.trailing_zeros() as i32;
        // A cached outline says nothing about whether a column exists.
        // Re-establish each live lower bound, including after a vector shift.
        if first {
            at = camp_first_column(base, n, cx, low);
            first = false;
        } else {
            at = next_start(base, n, at, cx, low);
        }
        let top = 15 - visible.leading_zeros() as u16;
        dst.add(i).write(Column {
            first: at as u32,
            visible,
            top,
        });
        if at == n {
            // A consumer may skip over empty columns. Even the skipped
            // suffix has initialized, in-range offsets.
            for k in (i + 1)..width {
                dst.add(k).write(Column {
                    first: n as u32,
                    visible: 1,
                    top: 0,
                });
            }
            break;
        }
    }
}
