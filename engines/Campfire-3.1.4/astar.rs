// SPDX-License-Identifier: MIT
//! Bounded A* for a static, eight-neighbour, unit-cost map. The map lives
//! in Lua. Each round asks for previously unknown tiles only. Predicates
//! with ordering requirements must use grid.rs instead. No map is retained.
//!
//! Chebyshev distance is consistent; each successor's f increases by 0,
//! 1 or 2. Three circular buckets therefore suffice. Intrusive links give
//! constant time insert/decrease-key without duplicate queue entries.
use core::{mem::size_of, ptr};

const LIMIT: u32 = 16_384;
const NONE: u16 = u16::MAX;
const SEEN: u16 = 0x8000;
const MAGIC: u32 = 0x4346_4131;
const DIR: [(i32, i32); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

#[repr(C)]
struct Node {
    cost: u16, // NONE unseen, high bit = impassable or closed
    prev: u16,
    next: u16,
    parent: u16,
}
#[repr(C)]
pub struct Search {
    magic: u32,
    ox: i32,
    oy: i32,
    w: u32,
    h: u32,
    gx: i32,
    gy: i32,
    active: u16, // popped node with a pending question or reverse route cursor
    heads: [u16; 3],
    best: u32,
    ask: u32,
    finished: u32,
}
fn bytes(w: u32, h: u32) -> usize {
    if w == 0 || h == 0 || w > LIMIT || h > LIMIT || w * h > LIMIT {
        return 0;
    }
    size_of::<Search>() + w as usize * h as usize * size_of::<Node>()
}
#[inline(always)]
fn heuristic(x: i32, y: i32, gx: i32, gy: i32) -> u32 {
    x.abs_diff(gx).max(y.abs_diff(gy))
}

/// # Safety
/// a contains eight i32s. Pass a null dst for the required allocation length,
/// then one aligned writable block of precisely that length. No Lua pointers.
#[no_mangle]
pub unsafe extern "C" fn camp_astar_open(a: *const i32, dst: *mut Search, len: usize) -> usize {
    let [ox, oy, w, h, sx, sy, tx, ty] = ptr::read(a.cast::<[i32; 8]>());
    let size = bytes(w as u32, h as u32);
    if size == 0
        || [ox, oy, sx, sy, tx, ty]
            .iter()
            .any(|n| n.unsigned_abs() > 0x7fffff)
    {
        return 0;
    }
    let (x, y, gx, gy) = (sx - ox, sy - oy, tx - ox, ty - oy);
    if (x as u32) >= w as u32
        || (y as u32) >= h as u32
        || (gx as u32) >= w as u32
        || (gy as u32) >= h as u32
    {
        return 0;
    }
    if dst.is_null() {
        return size;
    }
    if len != size {
        return 0;
    }
    let start = (y * w + x) as u16;
    let f = heuristic(x, y, gx, gy);
    let mut heads = [NONE; 3];
    *heads.get_unchecked_mut((f % 3) as usize) = start;
    ptr::write(
        dst,
        Search {
            magic: MAGIC,
            ox,
            oy,
            w: w as u32,
            h: h as u32,
            gx,
            gy,
            active: NONE,
            heads,
            best: f,
            ask: 0,
            finished: 0,
        },
    );
    let nodes = dst.add(1).cast::<Node>();
    ptr::write_bytes(nodes, 0xff, (w * h) as usize);
    (*nodes.add(start as usize)).cost = 0;
    size
}

impl Search {
    #[inline(always)]
    unsafe fn unlink(&mut self, nodes: *mut Node, id: u16, f: u32) -> bool {
        let count = self.w * self.h;
        // Only link indices owned by this userdata, never raw pointers.
        let cur = nodes.add(id as usize);
        let (a, b) = ((*cur).prev, (*cur).next);
        if a != NONE && a as u32 >= count || b != NONE && b as u32 >= count {
            return false;
        }
        if a == NONE {
            let head = self.heads.get_unchecked_mut((f % 3) as usize);
            if *head != id {
                return false;
            }
            *head = b;
        } else {
            (*nodes.add(a as usize)).next = b;
        }
        if b != NONE {
            (*nodes.add(b as usize)).prev = a;
        }
        true
    }
    #[inline(always)]
    unsafe fn relax(&mut self, nodes: *mut Node, id: u16, x: i32, y: i32, d: u16) -> bool {
        let v = nodes.add(id as usize);
        let old = (*v).cost;
        if old != NONE && (old & SEEN != 0 || old <= d) {
            return true;
        }
        let h = heuristic(x, y, self.gx, self.gy);
        if old != NONE && !self.unlink(nodes, id, h + old as u32) {
            return false;
        }
        let bucket = self.heads.get_unchecked_mut(((h + d as u32) % 3) as usize);
        let next = *bucket;
        if next != NONE {
            if next as u32 >= self.w * self.h {
                return false;
            }
            (*nodes.add(next as usize)).prev = id;
        }
        ptr::write(
            v,
            Node {
                cost: d,
                prev: NONE,
                next,
                parent: self.active,
            },
        );
        *bucket = id;
        true
    }
    #[inline(always)]
    unsafe fn adjacent(&mut self, nodes: *mut Node, answer: Option<u32>) -> Option<u32> {
        let cur = self.active as u32;
        if self.w == 0 || cur >= self.w * self.h {
            return None;
        }
        let x = (cur % self.w) as i32;
        let y = (cur / self.w) as i32;
        let d = ((*nodes.add(cur as usize)).cost & !SEEN) + 1;
        if d as u32 > self.w * self.h {
            return None;
        }
        let mut unknown = 0;
        let mut todo = if answer.is_some() { self.ask } else { 255 };
        while todo != 0 {
            let bit = todo & todo.wrapping_neg();
            todo -= bit;
            let (dx, dy) = *DIR.get_unchecked(bit.trailing_zeros() as usize);
            let (a, b) = (x + dx, y + dy);
            if a as u32 >= self.w || b as u32 >= self.h {
                // A passable exit invalidates this bounded model.
                if answer.unwrap_or_default() & bit != 0 {
                    return None;
                }
                unknown |= bit;
                continue;
            }
            let id = (b * self.w as i32 + a) as u16;
            let v = nodes.add(id as usize);
            if let Some(mask) = answer {
                if mask & bit == 0 {
                    (*v).cost = SEEN;
                    continue;
                }
            } else if (*v).cost == NONE {
                unknown |= bit;
                continue;
            }
            if !self.relax(nodes, id, a, b, d) {
                return None;
            }
        }
        Some(unknown)
    }
}

/// Returns 1 (x,y,unknown bitmap), 2 (found, shortest cost), 3 (x,y on
/// reverse path), 0 (disconnected), or -1 (fall back). First and reverse
/// path calls pass 256. Other calls pass just the accepted unknown bits.
///
/// # Safety
/// dst is an aligned exclusive allocation from camp_astar_open, out holds
/// three writable i32s. No callback, heap allocation or GC inside a step.
#[no_mangle]
pub unsafe extern "C" fn camp_astar_step(
    dst: *mut Search,
    len: usize,
    mask: u32,
    out: *mut i32,
) -> i32 {
    if len < size_of::<Search>() || mask > 256 {
        return -1;
    }
    let s = &mut *dst;
    if s.magic != MAGIC
        || bytes(s.w, s.h) != len
        || s.ask > 255
        || s.gx as u32 >= s.w
        || s.gy as u32 >= s.h
        || s.ox.unsigned_abs() > 0x7fffff
        || s.oy.unsigned_abs() > 0x7fffff
        || s.best > 2 * LIMIT
    {
        return -1;
    }
    let width = s.w;
    if width == 0 {
        return -1;
    }
    let count = width * s.h;
    let nodes = dst.add(1).cast::<Node>();
    if s.finished != 0 {
        if s.finished != 1 || mask != 256 || s.active as u32 >= count {
            return -1;
        }
        let p = s.active as u32;
        *out = s.ox + (p % width) as i32;
        *out.add(1) = s.oy + (p / width) as i32;
        s.active = (*nodes.add(p as usize)).parent;
        return 3;
    }
    if s.active != NONE {
        if mask & !s.ask != 0 || s.adjacent(nodes, Some(mask)).is_none() {
            s.finished = 2;
            return -1;
        }
    } else if mask != 256 {
        return -1;
    }
    for _ in 0..count {
        let mut id = NONE;
        for _ in 0..3 {
            id = *s.heads.get_unchecked((s.best % 3) as usize);
            if id != NONE {
                break;
            }
            s.best += 1;
        }
        if id == NONE {
            s.finished = 2;
            return 0;
        }
        if id as u32 >= count || !s.unlink(nodes, id, s.best) {
            return -1;
        }
        s.active = id;
        let v = nodes.add(id as usize);
        let x = (id as u32 % width) as i32;
        let y = (id as u32 / width) as i32;
        if (*v).cost as u32 >= count {
            return -1;
        }
        if x == s.gx && y == s.gy {
            *out = (*v).cost as i32;
            s.finished = 1;
            return 2;
        }
        (*v).cost |= SEEN;
        let Some(ask) = s.adjacent(nodes, None) else {
            return -1;
        };
        if ask != 0 {
            s.ask = ask;
            *out = s.ox + x;
            *out.add(1) = s.oy + y;
            *out.add(2) = ask as i32;
            return 1;
        }
    }
    -1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    #[test]
    fn shortest_routes_and_reverse_links_match_reference() {
        for seed in 0..64u32 {
            let (w, h) = (17i32, 13i32);
            let index = |x: i32, y: i32| (y * w + x) as usize;
            let valid = |x: i32, y: i32| x >= 0 && x < w && y >= 0 && y < h;
            let open = |x: i32, y: i32| {
                valid(x, y)
                    && ((x == 0 && y == 0)
                        || ((index(x, y) as u32 + 1)
                            .wrapping_mul(0x84af1565 ^ seed.wrapping_mul(0x9e3779b9))
                            >> 24)
                            > seed * 3)
            };
            let mut q = VecDeque::from([(0, 0)]);
            let mut costs = vec![-1; (w * h) as usize];
            costs[0] = 0;
            while let Some((x, y)) = q.pop_front() {
                for (dx, dy) in DIR {
                    let (a, b) = (x + dx, y + dy);
                    if open(a, b) && costs[index(a, b)] < 0 {
                        costs[index(a, b)] = costs[index(x, y)] + 1;
                        q.push_back((a, b));
                    }
                }
            }
            let want = costs[index(w - 1, h - 1)];
            let args = [-2, 3, w, h, -2, 3, w - 3, h + 2];
            unsafe {
                let len = camp_astar_open(args.as_ptr(), ptr::null_mut(), 0);
                let mut buf = vec![0u32; len / 4];
                let p = buf.as_mut_ptr().cast();
                assert_eq!(camp_astar_open(args.as_ptr(), p, len), len);
                let mut mask = 256;
                let mut out = [0; 3];
                let mut checked = vec![false; (w * h) as usize];
                for round in 0..=w * h {
                    assert!(round < w * h);
                    let code = camp_astar_step(p, len, mask, out.as_mut_ptr());
                    if code == 0 {
                        assert!(want < 0);
                        break;
                    }
                    if code == 2 {
                        assert_eq!(out[0], want);
                        let (mut a, mut b) = (w - 1, h - 1);
                        for d in (0..=want).rev() {
                            assert_eq!(camp_astar_step(p, len, 256, out.as_mut_ptr()), 3);
                            let (x, y) = (out[0] + 2, out[1] - 3);
                            assert!(open(x, y));
                            assert_eq!(costs[index(x, y)], d);
                            assert!(heuristic(a, b, x, y) <= 1);
                            (a, b) = (x, y);
                        }
                        assert_eq!((a, b), (0, 0));
                        break;
                    }
                    assert_eq!(code, 1);
                    mask = 0;
                    for (i, (dx, dy)) in DIR.iter().copied().enumerate() {
                        if out[2] & (1 << i) == 0 {
                            continue;
                        }
                        let (a, b) = (out[0] + 2 + dx, out[1] - 3 + dy);
                        if valid(a, b) {
                            let seen = &mut checked[index(a, b)];
                            assert!(!*seen);
                            *seen = true;
                        }
                        if open(a, b) {
                            mask |= 1 << i
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn reject_open_border_and_oversize() {
        unsafe {
            let args = [0, 0, 3, 2, 0, 0, 2, 1];
            let len = camp_astar_open(args.as_ptr(), ptr::null_mut(), 0);
            let mut buf = vec![0u32; len / 4];
            let p = buf.as_mut_ptr().cast();
            assert_eq!(camp_astar_open(args.as_ptr(), p, len), len);
            let mut out = [0; 3];
            assert_eq!(camp_astar_step(p, len, 256, out.as_mut_ptr()), 1);
            assert_eq!(camp_astar_step(p, len, 1, out.as_mut_ptr()), -1);
            assert_eq!(
                camp_astar_open([0, 0, 256, 256, 0, 0, 2, 1].as_ptr(), ptr::null_mut(), 0),
                0
            );
        }
    }
}
