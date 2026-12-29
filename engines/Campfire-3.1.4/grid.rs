// SPDX-License-Identifier: MIT
//! Ordered eight-neighbor reachability for virtual rooms. All map and mod
//! predicates run in Lua, in the original order, including repeated checks.
//! Rust owns only the FIFO and bitmap for this single search. No map cache.
use core::ptr;

const MAX_CELLS: u32 = 16384;

#[repr(C)]
pub struct Grid {
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
    head: u32,
    count: u32,
}
const _: () = assert!(core::mem::size_of::<Grid>() == 24);

fn bytes(w: u32, h: u32) -> usize {
    if w == 0 || h == 0 || w > MAX_CELLS || h > MAX_CELLS || w * h > MAX_CELLS {
        return 0;
    }
    let n = (w * h) as usize;
    24 + ((n + 31) >> 5) * 4 + n * 2
}

/// # Safety
/// a has eight integers. Only initialize a writable, aligned block whose
/// length is exactly the size returned from the initial null call.
#[no_mangle]
pub unsafe extern "C" fn camp_grid_open(a: *const i32, storage: *mut Grid, len: usize) -> usize {
    let [ox, oy, w, h, x, y, tx, ty] = ptr::read(a.cast::<[i32; 8]>());
    if [ox, oy, x, y, tx, ty]
        .iter()
        .any(|v| v.unsigned_abs() > 0x7fffff)
    {
        return 0;
    }
    let size = bytes(w as u32, h as u32);
    if size == 0
        || (x - ox) as u32 >= w as u32
        || (y - oy) as u32 >= h as u32
        || (tx - ox) as u32 >= w as u32
        || (ty - oy) as u32 >= h as u32
    {
        return 0;
    }
    if storage.is_null() {
        return size;
    }
    if len != size {
        return 0;
    }
    ptr::write(
        storage,
        Grid {
            origin_x: ox,
            origin_y: oy,
            width: w as u32,
            height: h as u32,
            head: 1,
            count: 1,
        },
    );
    let first = ((y - oy) * w + (x - ox)) as usize;
    let words = ((w * h) as usize + 31) >> 5;
    let bits = storage.add(1).cast::<u32>();
    ptr::write_bytes(bits, 0, words);
    *bits.add(first >> 5) = 1 << (first & 31);
    *bits.add(words).cast::<u16>() = first as u16;
    size
}

// Relative positions follow x-major iteration, omitting the center.
const NEIGHBORS: [(i32, i32); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

/// # Safety
/// storage is an aligned search allocated by camp_grid_open, xy has
/// capacity for two i32 values. No reference crosses a call back into Lua.
/// Return 1 for another expansion, 0 when disconnected, -1 to restore
/// the Lua queue without replaying a single callback, -2 on invalid state.
#[no_mangle]
pub unsafe extern "C" fn camp_grid_step(
    storage: *mut Grid,
    len: usize,
    mut mask: u32,
    xy: *mut i32,
) -> i32 {
    if len < 24 || mask > 255 {
        return -2;
    }
    let g = &mut *storage;
    if bytes(g.width, g.height) != len
        || g.head == 0
        || g.head > g.count
        || g.count > g.width * g.height
    {
        return -2;
    }
    let n = (g.width * g.height) as usize;
    let words = (n + 31) >> 5;
    let base = storage.add(1).cast::<u32>();
    let q = base.add(words).cast::<u16>();
    let current = *q.add(g.head as usize - 1) as i32;
    if current as usize >= n {
        return -2;
    }
    let w = g.width as i32;
    if w <= 0 {
        return -2;
    }
    let x = current % w;
    let y = current / w;
    // A predicate may allow leaving the bounding box. Detect that before
    // altering the FIFO, even when several in-bounds neighbors precede it.
    if (x == 0 && mask & 0x07 != 0)
        || (x + 1 == w && mask & 0xe0 != 0)
        || (y == 0 && mask & 0x29 != 0)
        || (y + 1 == g.height as i32 && mask & 0x94 != 0)
    {
        *xy = x + g.origin_x;
        *xy.add(1) = y + g.origin_y;
        return -1;
    }
    while mask != 0 {
        let b = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let (dx, dy) = *NEIGHBORS.get_unchecked(b);
        let id = (current + dx + dy * w) as usize;
        let word = base.add(id >> 5);
        let bit = 1u32 << (id & 31);
        if *word & bit == 0 {
            if g.count as usize >= n {
                return -2;
            }
            *word |= bit;
            *q.add(g.count as usize) = id as u16;
            g.count += 1;
        }
    }
    if g.head == g.count {
        return 0;
    }
    let id = *q.add(g.head as usize) as i32;
    g.head += 1;
    *xy = (id % w) + g.origin_x;
    *xy.add(1) = (id / w) + g.origin_y;
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn traversal_matches_fifo_even_around_walls() {
        use std::collections::VecDeque;
        for (w, h) in [(1, 6), (2, 2), (5, 9), (17, 14)] {
            let a = [-11, -4, w, h, -11, -4, w - 12, h - 5];
            unsafe {
                let len = camp_grid_open(a.as_ptr(), ptr::null_mut(), 0);
                let mut bytes = vec![0u32; (len + 3) / 4];
                let p = bytes.as_mut_ptr().cast();
                for k in 0..4 {
                    assert_eq!(camp_grid_open(a.as_ptr(), p, len), len);
                    let mut observed = vec![];
                    let mut expected = vec![];
                    let mut q = VecDeque::from([(0, 0)]);
                    let mut seen = vec![false; (w * h) as usize];
                    let mut pos = [-11, -4];
                    let valid = |x: i32, y: i32| {
                        x >= 0 && y >= 0 && x < w && y < h && (x + y * 7 + k) % 5 != 2
                    };
                    while let Some((x, y)) = q.pop_front() {
                        let id = (y * w + x) as usize;
                        if seen[id] {
                            continue;
                        }
                        seen[id] = true;
                        expected.push([x - 11, y - 4]);
                        for dx in -1..=1 {
                            for dy in -1..=1 {
                                if (dx != 0 || dy != 0) && valid(x + dx, y + dy) {
                                    q.push_back((x + dx, y + dy));
                                }
                            }
                        }
                    }
                    loop {
                        observed.push(pos);
                        let mut mask = 0;
                        for (i, (dx, dy)) in NEIGHBORS.iter().enumerate() {
                            if valid(pos[0] + 11 + dx, pos[1] + 4 + dy) {
                                mask |= 1 << i;
                            }
                        }
                        let status = camp_grid_step(p, len, mask, pos.as_mut_ptr());
                        if status == 0 {
                            break;
                        }
                        assert_eq!(status, 1);
                    }
                    assert_eq!(expected, observed);
                }
                camp_grid_open(a.as_ptr(), p, len);
                let mut pos = [0; 2];
                assert_eq!(camp_grid_step(p, len, 0xff, pos.as_mut_ptr()), -1);
                assert_eq!(((*p).count, (*p).head, pos), (1, 1, [-11, -4]));
            }
        }
    }
}
