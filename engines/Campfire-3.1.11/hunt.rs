// SPDX-License-Identifier: MIT
//! Short-lived search plans. The loader owns the state of each cell.
//! Only permutations, slot numbers and ordered sets of row numbers are
//! reusable. No target, visibility flag, Lua value or callback is cached.
use super::{Filter, Hit, Item};
use core::{arch::x86_64::*, ptr};

const CAP: usize = 128;
const TIE: u8 = 0x80;
#[repr(C)]
pub struct Order {
    // High bits form an admission hint only. A low byte of 255 means
    // first visit, zero asks for a plan, 1..=128 is a valid row count.
    n: u32,
    // Bit 7 means equality with the preceding sorted key. The low
    // seven bits are a permutation of 0..n, in engine sort order.
    rank: [u8; CAP],
}
const _: () = assert!(core::mem::size_of::<Order>() == 132);

/// Try the last local permutation. A sorted output alone is insufficient:
/// changing a single tie can change an unrelated swap in the engine's
/// partitioner. The adjacent comparisons must prove the same weak order
/// on every *input row*. GUIDs and distances come from this call only.
///
/// # Safety
/// dir is a zeroed 256-element stream-local directory, used exclusively
/// by this pair of functions. src has n valid non-NaN hits, 5..=128.
/// scratch has n independent slots. On a miss, src is not modified.
#[no_mangle]
pub unsafe extern "C" fn camp_order_try(
    dir: *mut Order,
    src: *mut Hit,
    n: usize,
    scratch: *mut Hit,
) -> *mut Order {
    let mix = (*src).guid.wrapping_mul(0x9e3779b1)
        ^ (*src.add(n / 2)).guid.wrapping_mul(0x85ebca6b)
        ^ (*src.add(n - 1)).guid.wrapping_mul(0xc2b2ae35)
        ^ (n as u32).wrapping_mul(0x165667b1);
    let slot = dir.add((mix >> 24) as usize);
    // Never decorate and copy a one-off hunt to build its permutation.
    // Admission collisions only affect work, never the ordering proof.
    let stamp = (mix << 8) | 0x100;
    let old = (*slot).n;
    if old & !255 != stamp {
        (*slot).n = stamp | 255;
        return slot;
    }
    if old & 255 == 255 {
        (*slot).n = stamp;
        return slot;
    }
    if (old & 255) as usize == n {
        let rank = (*slot).rank.as_ptr();
        let head = src.add(*rank as usize);
        let mut prev = (*head).dist2;
        ptr::copy_nonoverlapping(head, scratch, 1);
        let mut i = 1;
        while i < n {
            let token = *rank.add(i);
            let p = src.add((token & !TIE) as usize);
            let next = (*p).dist2;
            if (prev > next) | ((prev == next) != (token >= TIE)) {
                return slot;
            }
            ptr::copy_nonoverlapping(p, scratch.add(i), 1);
            prev = next;
            i += 1;
        }
        ptr::copy_nonoverlapping(scratch, src, n);
        return ptr::null_mut();
    }
    slot
}

/// # Safety
/// On a miss the loader sorts (distance, original index) pairs with its
/// exact Linux comparator. The result is a permutation of the n inputs.
/// src, sorted and slot are disjoint. sorted is scratch, no callback
/// or allocator runs until the new permutation is fully published.
#[no_mangle]
pub unsafe extern "C" fn camp_order_save(
    slot: *mut Order,
    src: *mut Hit,
    n: usize,
    sorted: *mut Hit,
) {
    let mut prev = -1.0f32;
    let rank = (*slot).rank.as_mut_ptr();
    for i in 0..n {
        let pair = sorted.add(i);
        let row = (*pair).guid as usize;
        let d = (*pair).dist2;
        rank.add(i)
            .write((row as u8) | (((i != 0 && prev == d) as u8) << 7));
        (*pair).guid = (*src.add(row)).guid;
        prev = d;
    }
    (*slot).n = ((*slot).n & !255) | n as u32;
    ptr::copy_nonoverlapping(sorted, src, n);
}

// A native Ents gather directly from sorted (distance, GUID) pairs.
// Hints store numeric keys and node indices. Even when a callback
// replaces Ents or deletes a key, the lookup must still observe its
// current value. An empty array and a zero hash mask are legal.
#[inline(always)]
fn bucket(bits: u64, mask: u32, shift: u32, inv: u64) -> usize {
    let h = (bits as u32).wrapping_add((bits >> 32) as u32);
    if shift >= 12 {
        let a = (h & mask) + h.wrapping_shr(shift);
        let b = (a & mask) + a.wrapping_shr(shift);
        if b >= mask {
            (b - mask) as usize
        } else {
            b as usize
        }
    } else {
        let low = inv.wrapping_mul(h as u64);
        ((low as u128 * (mask | 1) as u128) >> 64) as usize
    }
}

/// # Safety
/// Source table is an ordinary rooted GC64 table. No VM calls, mutation
/// or relocation during the gather. Nonzero unsigned IDs use positive
/// array slots; a numeric zero also matches -0 in the hash. hints holds
/// 1024 exclusive u64s. out points to n unused stack or white array slots.
#[no_mangle]
pub unsafe extern "C" fn camp_order_gather(
    hits: *const Hit,
    n: usize,
    out: *mut u64,
    array: *const u64,
    asize: u32,
    nodes: *const u64,
    mask: u32,
    hints: *mut u64,
) {
    let shift = 32 - mask.leading_zeros();
    let inv = if shift < 12 {
        (u64::MAX / (mask | 1) as u64).wrapping_add(1)
    } else {
        0
    };
    let prep = |i: usize| {
        let id = (*hits.add(i)).guid;
        if id != 0 && id < asize {
            return (array.add(id as usize), u64::MAX, id, false);
        }
        let bits = (id as f64).to_bits();
        let hint = *hints.add((id & 1023) as usize);
        let used = (hint >> 32) as u32 == id && (hint as u32) <= mask && id != 0;
        let idx = if used {
            hint as u32 as usize
        } else {
            bucket(bits, mask, shift, inv)
        };
        let node = nodes.add(3 * idx);
        _mm_prefetch::<_MM_HINT_T0>(node.cast());
        (node, bits, id, used)
    };
    let lookup = |(mut p, bits, id, used): (*const u64, u64, u32, bool)| {
        if bits == u64::MAX {
            return *p;
        }
        if used {
            if *p.add(1) == bits {
                return *p;
            }
            p = nodes.add(3 * bucket(bits, mask, shift, inv));
        }
        loop {
            let key = *p.add(1);
            if key == bits || (id == 0 && key == (1u64 << 63)) {
                let index = (p as usize - nodes as usize) / 24;
                hints
                    .add((id & 1023) as usize)
                    .write(((id as u64) << 32) | index as u64);
                return *p;
            }
            p = *p.add(2) as *const u64;
            if p.is_null() {
                return u64::MAX;
            }
        }
    };
    let mut i = 0;
    while i + 4 <= n {
        let a = prep(i);
        let b = prep(i + 1);
        let c = prep(i + 2);
        let d = prep(i + 3);
        out.add(i).write(lookup(a));
        out.add(i + 1).write(lookup(b));
        out.add(i + 2).write(lookup(c));
        out.add(i + 3).write(lookup(d));
        i += 4;
    }
    while i < n {
        out.add(i).write(lookup(prep(i)));
        i += 1;
    }
}

// Coordinate bounds + ordered row masks for frequently reused, crowded
// cells. Quantization decides where to put a row, never whether to keep
// it. Actual extrema guard each sector, including exact radius edges.
const WORDS: usize = 32;
#[repr(C)]
pub struct Sectors {
    visits: u32,
    occupied: u32,
    broad: f32,
    repairs: u32,
    // Consecutive lanes for each edge, then all sectors at one row word.
    xmin: [f32; 16],
    xmax: [f32; 16],
    zmin: [f32; 16],
    zmax: [f32; 16],
    rows: [[u64; 16]; WORDS],
    // Stable quantization frame. The bounds may grow as rows move.
    grid: [f32; 4],
}
const _: () = assert!(core::mem::size_of::<Sectors>() == 4384);

impl Sectors {
    #[inline(always)]
    fn bin(&self, x: f32, z: f32) -> usize {
        let [x0, z0, sx, sz] = self.grid;
        let ix = (((x - x0) * sx) as u32).min(3);
        let iz = (((z - z0) * sz) as u32).min(3);
        ((iz << 2) | ix) as usize
    }

    #[inline(always)]
    fn include(&mut self, j: usize, x: f32, z: f32) {
        if self.occupied & (1 << j) == 0 {
            self.occupied |= 1 << j;
            self.xmin[j] = x;
            self.xmax[j] = x;
            self.zmin[j] = z;
            self.zmax[j] = z;
        } else {
            self.xmin[j] = self.xmin[j].min(x);
            self.xmax[j] = self.xmax[j].max(x);
            self.zmin[j] = self.zmin[j].min(z);
            self.zmax[j] = self.zmax[j].max(z);
        }
    }

    /// Called only while the owner has exclusive access to this exact
    /// membership generation. Row numbers stay in the original order.
    /// Old extrema may select too much space. Never shrink an old edge
    /// until a full rebuild proves that all other rows have moved away.
    #[inline(always)]
    pub(super) unsafe fn moved(
        &mut self,
        i: usize,
        n: usize,
        before: (f32, f32),
        x: f32,
        y: f32,
        z: f32,
    ) {
        // A registered request cannot discard an unordered distance.
        // Invalidate even if the height was the only changed value.
        if !y.is_finite() {
            self.visits = 0;
            return;
        }
        if before.0 == x && before.1 == z {
            return;
        }
        // Keep accumulating cold visits. A previously degenerate cell may
        // become splittable after a move. No partial index is ever used.
        if self.visits != 3 {
            if self.visits > 3 {
                self.visits = 0;
            }
            return;
        }
        if !(x.is_finite() && z.is_finite()) {
            self.visits = 0;
            return;
        }
        let src = self.bin(before.0, before.1);
        let dst = self.bin(x, z);
        let flag = 1u64 << (i & 63);
        let w = self.rows.get_unchecked_mut(i >> 6);
        if w[src] & flag == 0 {
            // E.g. a changed rounding mode. Do not trust stale bins.
            self.visits = 0;
            return;
        }
        if src != dst {
            w[src] &= !flag;
            w[dst] |= flag;
        } else if self.xmin[dst] <= x
            && x <= self.xmax[dst]
            && self.zmin[dst] <= z
            && z <= self.zmax[dst]
        {
            return;
        }
        self.include(dst, x, z);
        self.repairs += 1;
        // Limit excess overdraw without rebuilding on the motion callback.
        if self.repairs as usize >= n {
            self.visits = 0;
        }
    }
}
const FULL: u32 = u32::MAX;

#[inline(never)]
unsafe fn split(s: &mut Sectors, p: *const Item, n: usize) -> bool {
    let mut xmin = (*p).x;
    let mut xmax = xmin;
    let mut zmin = (*p).z;
    let mut zmax = zmin;
    for i in 1..n {
        let a = p.add(i);
        xmin = xmin.min((*a).x);
        xmax = xmax.max((*a).x);
        zmin = zmin.min((*a).z);
        zmax = zmax.max((*a).z);
    }
    // Clamp to 0..3 when rounded right onto the maximum. Saturating
    // casts also handle points on a degenerate axis. All rows must be
    // finite before the index may serve a registered query.
    let dx = xmax - xmin;
    let dz = zmax - zmin;
    if !dx.is_finite() || !dz.is_finite() || (dx == 0.0 && dz == 0.0) {
        return false;
    }
    let sx = if dx > 0.0 { 4.0 / dx } else { 0.0 };
    let sz = if dz > 0.0 { 4.0 / dz } else { 0.0 };
    let words = n.div_ceil(64);
    s.occupied = 0;
    s.repairs = 0;
    s.grid = [xmin, zmin, sx, sz];
    ptr::write_bytes(s.rows.as_mut_ptr(), 0, words);
    let extent = dx.max(dz);
    s.broad = (extent * 0.5) * (extent * 0.5);
    for i in 0..n {
        let a = p.add(i);
        let (x, z) = ((*a).x, (*a).z);
        if !x.is_finite() || !z.is_finite() || !(*a).y.is_finite() {
            return false;
        }
        let j = s.bin(x, z);
        s.include(j, x, z);
        s.rows.get_unchecked_mut(i >> 6)[j] |= 1u64 << (i & 63);
    }
    s.occupied.count_ones() > 1
}

// All four edge arrays live in the loader's zero-initialized slot.
// Stale bounds for empty bins cannot contribute a bit after masking.
// Match the previous clamp and squared distance order, including ties.
#[inline(always)]
unsafe fn sector_mask(s: &Sectors, x: f32, z: f32, rr: f32) -> u32 {
    let vx = _mm_set1_ps(x);
    let vz = _mm_set1_ps(z);
    let radius = _mm_set1_ps(rr);
    let mask = |i: usize| {
        let dx = _mm_sub_ps(
            vx,
            _mm_min_ps(
                _mm_max_ps(vx, _mm_loadu_ps(s.xmin.as_ptr().add(i))),
                _mm_loadu_ps(s.xmax.as_ptr().add(i)),
            ),
        );
        let dz = _mm_sub_ps(
            vz,
            _mm_min_ps(
                _mm_max_ps(vz, _mm_loadu_ps(s.zmin.as_ptr().add(i))),
                _mm_loadu_ps(s.zmax.as_ptr().add(i)),
            ),
        );
        let sum = _mm_add_ps(_mm_mul_ps(dx, dx), _mm_mul_ps(dz, dz));
        _mm_movemask_ps(_mm_cmple_ps(sum, radius)) as u32
    };
    (mask(0) | mask(4) << 4 | mask(8) << 8 | mask(12) << 12) & s.occupied
}

impl Sectors {
    /// A missing plan always selects the full vector. A zero mask is
    /// a proof that the current sphere cannot reach this cell's rows.
    #[inline(always)]
    pub(super) unsafe fn visible(&self, x: f32, z: f32, rr: f32) -> Option<u32> {
        if self.visits != 3 || rr >= self.broad {
            return None;
        }
        let mask = sector_mask(self, x, z, rr);
        if mask.count_ones() * 2 > self.occupied.count_ones() {
            return None;
        }
        Some(mask)
    }

    #[inline(always)]
    pub(super) unsafe fn visible_rows(&self, w: usize, mut mask: u32) -> u64 {
        let lane = self.rows.get_unchecked(w);
        let mut rows = 0u64;
        while mask != 0 {
            let j = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            rows |= *lane.get_unchecked(j);
        }
        rows
    }
}

#[inline(always)]
unsafe fn select<const N: usize>(
    s: &Sectors,
    p: *mut Item,
    n: usize,
    groups: *const u16,
    out: *mut Hit,
    f: &Filter,
    x: f32,
    y: f32,
    z: f32,
    rr: f32,
) -> u32 {
    let visible = match s.visible(x, z, rr) {
        Some(0) => return 0,
        Some(mask) => mask,
        None => return FULL,
    };
    let mut count = 0;
    for w in 0..n.div_ceil(64) {
        // A grouped positive mask often selects only a few row words.
        // Empty ones require neither spatial union nor entity access.
        let allow = if groups.is_null() {
            u64::MAX
        } else {
            ptr::read_unaligned(groups.add(w * 4).cast::<u64>())
        };
        if allow == 0 {
            continue;
        }
        let rows = s.visible_rows(w, visible) & allow;
        super::masked_distances(p, w << 6, rows, x, y, z, rr, |i, d| {
            let a = p.add(i);
            let accepted = if N == 0 {
                (&*f.rules).accept::<true>(f, a)
            } else {
                super::complete_tags(a);
                f.accept::<N>(a)
            };
            if accepted {
                out.add(count).write(Hit {
                    dist2: d,
                    guid: (*a).guid,
                });
                count += 1;
            }
        });
    }
    count as u32
}

/// Return FULL before touching out to request the ordinary SIMD path.
/// # Safety
/// n in 64..=2048. The loader repairs same-cell motion and resets visits on refill.
/// groups is null or a validated 2048-bit cell-local candidate mask.
/// p is current and exclusive. out can hold n or the grouped upper bound.
/// f has 1..=4 exclusions. Only the loader can access s during the call.
#[no_mangle]
pub unsafe extern "C" fn camp_sector_hits(
    s: *mut Sectors,
    p: *mut Item,
    n: u32,
    groups: *const u16,
    out: *mut Hit,
    filter: *const Filter,
    x: f32,
    y: f32,
    z: f32,
    rr: f32,
) -> u32 {
    let s = &mut *s;
    if s.visits != 3 {
        if s.visits > 3 {
            return FULL;
        }
        s.visits += 1;
        if s.visits != 3 {
            return FULL;
        }
        if !split(s, p, n as usize) {
            s.visits = 4;
            return FULL;
        }
    }
    let f = &*filter;
    macro_rules! scan {
        ($k:expr) => {
            select::<$k>(s, p, n as usize, groups, out, f, x, y, z, rr)
        };
    }
    match f.nc {
        0 if !f.rules.is_null() => scan!(0),
        1 => scan!(1),
        2 => scan!(2),
        3 => scan!(3),
        4 => scan!(4),
        _ => FULL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem;
    #[test]
    fn packed_boxes_match_scalar_edges_and_ignore_empty_lanes() {
        let mut s: Sectors = unsafe { mem::zeroed() };
        for i in 0..16 {
            s.xmin[i] = (i % 4) as f32 * 0.25 - 0.75;
            s.zmin[i] = (i / 4) as f32 * 3.0 - 6.;
            s.xmax[i] = s.xmin[i] + if i & 1 == 0 { 0.25 } else { 0. };
            s.zmax[i] = s.zmin[i] + if i & 2 == 0 { 0.0 } else { 0.5 };
        }
        for bits in [0xffff, 0, 0xa53c, 0x8421] {
            s.occupied = bits;
            for (x, z, rr) in [
                (0f32, 0f32, 0f32),
                (-0.5, 0., 0.0625),
                (2., -3., 4.),
                (-0.25, -2.75, 9.),
            ] {
                let mut expected = 0;
                for i in 0..16 {
                    let dx = x - x.max(s.xmin[i]).min(s.xmax[i]);
                    let dz = z - z.max(s.zmin[i]).min(s.zmax[i]);
                    if dx * dx + dz * dz <= rr {
                        expected |= 1 << i;
                    }
                }
                assert_eq!(unsafe { sector_mask(&s, x, z, rr) }, bits & expected);
            }
        }
    }
    #[test]
    fn ranks_require_the_same_ties_and_gather_reads_current_nodes() {
        unsafe {
            let mut cache: [Order; 256] = mem::zeroed();
            let mut hits: [Hit; 6] = core::array::from_fn(|i| Hit {
                guid: 11 + i as u32,
                dist2: [2., 1., 0., 4., 2., 3.][i],
            });
            let mut rank: [Hit; 6] = mem::zeroed();
            let slot = camp_order_try(cache.as_mut_ptr(), hits.as_mut_ptr(), 6, rank.as_mut_ptr());
            assert!(!slot.is_null());
            assert_eq!((*slot).n & 255, 255);
            assert_eq!(
                camp_order_try(cache.as_mut_ptr(), hits.as_mut_ptr(), 6, rank.as_mut_ptr()),
                slot
            );
            assert_eq!((*slot).n & 255, 0);
            for (i, j) in [2, 1, 0, 4, 5, 3].into_iter().enumerate() {
                rank[i].dist2 = hits[j].dist2;
                rank[i].guid = j as u32;
            }
            camp_order_save(slot, hits.as_mut_ptr(), 6, rank.as_mut_ptr());
            let mut h: [Hit; 6] = core::array::from_fn(|i| Hit {
                guid: 11 + i as u32,
                dist2: [3., 1., 0., 5., 3., 4.][i],
            });
            h[4].dist2 = 3.25;
            assert!(
                !camp_order_try(cache.as_mut_ptr(), h.as_mut_ptr(), 6, rank.as_mut_ptr()).is_null()
            );
            h[4].dist2 = 3.;
            assert!(
                camp_order_try(cache.as_mut_ptr(), h.as_mut_ptr(), 6, rank.as_mut_ptr()).is_null()
            );
            for i in 0..6 {
                assert_eq!(h[i].guid, hits[i].guid);
            }
            let mut hints = [0u64; 1024];
            let ids = [11u32, 16, 11, 0, 1, 4, 9];
            let rows: [Hit; 7] = ids.map(|id| Hit {
                dist2: 0.,
                guid: id,
            });
            let mut out = [0u64; 7];
            let mut nodes = [[u64::MAX, u64::MAX, 0u64]; 16];
            let bits = 11f64.to_bits();
            let i = ((bits as u32).wrapping_add((bits >> 32) as u32) % 15) as usize;
            nodes[i] = [8, bits, 0];
            let array = [999, 6, 7, 8, 9];
            let mut read = |ns: &[[u64; 3]; 16]| {
                camp_order_gather(
                    rows.as_ptr(),
                    7,
                    out.as_mut_ptr(),
                    array.as_ptr(),
                    5,
                    ns.as_ptr().cast(),
                    15,
                    hints.as_mut_ptr(),
                );
                out
            };
            assert_eq!(read(&nodes), [8, u64::MAX, 8, u64::MAX, 6, 9, u64::MAX]);
            nodes[i][0] = 9;
            assert_eq!(read(&nodes)[2], 9);
            nodes[i][1] = 13f64.to_bits();
            let tail = [66, bits, 0u64];
            nodes[i][2] = tail.as_ptr() as u64;
            assert_eq!(read(&nodes)[0], 66);
            nodes[i][2] = 0;
            assert_eq!(read(&nodes)[0], u64::MAX);
        }
    }

    #[test]
    fn sectors_keep_edges_group_order_and_live_removals() {
        let mut entities = vec![[0u8; 512]; 641];
        let mut grid: Vec<Item> = (0..641)
            .map(|i| Item {
                x: (i % 25) as f32 - 12.,
                y: (i % 2) as f32,
                z: (i / 25) as f32 - 12.,
                guid: i as u32,
                tags: 0,
                entity: entities[i].as_ptr() as usize,
            })
            .collect();
        let key = 55u32;
        let f = Filter {
            must: 0,
            any: 0,
            added: 0,
            excluded: [super::super::tag_bits(key), 0, 0, 0],
            first: 0,
            second: 0,
            positive: 0,
            nc: 1,
            deny: &key,
            rules: core::ptr::null(),
        };
        let mut group = [0x5555u16; 128];
        let mut output: Vec<Hit> = (0..641).map(|_| Hit { dist2: 0., guid: 0 }).collect();
        let mut s: Sectors = unsafe { core::mem::zeroed() };
        for round in 0..8 {
            if round == 4 {
                entities[312][0x1f4] = 1;
                group[9] = 0xffff;
            }
            if round == 5 {
                grid[0].x = 0.;
                grid[0].z = 0.;
                s.visits = 0;
            }
            let grouped = round % 2 == 0;
            let result = unsafe {
                camp_sector_hits(
                    &mut s,
                    grid.as_mut_ptr(),
                    641,
                    if grouped { group.as_ptr() } else { ptr::null() },
                    output.as_mut_ptr(),
                    &f,
                    0.,
                    0.,
                    0.,
                    16.,
                )
            };
            if s.visits < 3 {
                assert_eq!(result, FULL);
                continue;
            }
            let mut pos = 0;
            for (i, a) in grid.iter().enumerate() {
                if grouped && group[i >> 4] & (1 << (i & 15)) == 0 {
                    continue;
                }
                let d = a.x * a.x + a.y * a.y + a.z * a.z;
                if d <= 16. && entities[i][0x1f4] == 0 {
                    assert_eq!((output[pos].guid, output[pos].dist2), (a.guid, d));
                    pos += 1;
                }
            }
            assert_eq!(result, pos as u32);
        }
    }
}
