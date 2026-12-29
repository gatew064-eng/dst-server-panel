//! Linux x86-64 kernels shared by all supported server profiles.
//! Coordinates and tag IDs come from the loader's already validated ranges.
//! Only numeric position hints persist here, never pointers or target decisions.
#![cfg_attr(not(test), no_std)]
use core::arch::x86_64::*;
use core::ptr;

mod absence;
#[cfg(camp_dense_index)]
mod dense;
mod hunt;
#[cfg(target_os = "linux")]
mod motion;
mod neighborhood;
mod ordinary;
mod path_queue;
mod platform;
mod rules;
mod tag_delta;
mod window;

#[repr(C)]
pub struct Cell {
    x: i32,
    z: i32,
    bounds: [usize; 3],
}
#[repr(C)]
pub struct Item {
    x: f32,
    y: f32,
    z: f32,
    guid: u32,
    tags: u64,
    entity: usize,
}
const _: () = assert!(core::mem::size_of::<Cell>() == 32 && core::mem::size_of::<Item>() == 32);

/// Lower bound on a suffix, after the first binary search. Most of the
/// next column is only a few cells away even on a large map. Equal keys
/// must return the first such cell. Never examine a cell past the end.
/// # Safety
/// 'base' is a sorted span of n live cells (signed x,z lexicographic).
#[no_mangle]
pub unsafe extern "C" fn camp_next_column(base: *const Cell, n: usize, x: i32, z: i32) -> usize {
    let before = |at: usize| {
        let c = base.add(at);
        (*c).x < x || ((*c).x == x && (*c).z < z)
    };
    if n == 0 || !before(0) {
        return 0;
    }
    let mut lo = 1usize;
    let mut hi = 1usize;
    while hi < n && before(hi) {
        lo = hi + 1;
        hi = hi * 2 + 1;
    }
    hi = hi.min(n);
    while lo < hi {
        let mid = (lo + hi) >> 1;
        if before(mid) {
            lo = mid + 1
        } else {
            hi = mid
        }
    }
    lo
}

#[inline(always)]
unsafe fn xyzg(p: *const Item) -> __m128 {
    _mm_castsi128_ps(_mm_loadu_si128(p.cast()))
}
#[inline(always)]
unsafe fn distances4(p: *const Item, i: usize, qx: __m128, qy: __m128, qz: __m128) -> __m128 {
    let a = xyzg(p.add(i));
    let b = xyzg(p.add(i + 1));
    let c = xyzg(p.add(i + 2));
    let e = xyzg(p.add(i + 3));
    distance_lanes(a, b, c, e, qx, qy, qz)
}
#[inline(always)]
unsafe fn distance_lanes(
    a: __m128,
    b: __m128,
    c: __m128,
    e: __m128,
    qx: __m128,
    qy: __m128,
    qz: __m128,
) -> __m128 {
    let ab = _mm_unpacklo_ps(a, b);
    let ce = _mm_unpacklo_ps(c, e);
    let dx = _mm_sub_ps(qx, _mm_movelh_ps(ab, ce));
    let dy = _mm_sub_ps(qy, _mm_movehl_ps(ce, ab));
    let dz = _mm_sub_ps(
        qz,
        _mm_movelh_ps(_mm_unpackhi_ps(a, b), _mm_unpackhi_ps(c, e)),
    );
    let dd = _mm_add_ps(
        _mm_add_ps(_mm_mul_ps(dx, dx), _mm_mul_ps(dy, dy)),
        _mm_mul_ps(dz, dz),
    );
    dd
}

// Both the grouped-tag path and the sector path produce ordered row
// masks. Only fetch four rows when all four bits belong to this snapshot.
// Final filtering proceeds one set bit at a time in the original order.
#[inline(always)]
unsafe fn masked_distances(
    p: *const Item,
    start: usize,
    mut bits: u64,
    x: f32,
    y: f32,
    z: f32,
    rr: f32,
    mut accept: impl FnMut(usize, f32),
) {
    while bits != 0 {
        let offset = bits.trailing_zeros();
        let i = start + offset as usize;
        if (bits >> offset) & 15 == 15 {
            bits &= !(15u64 << offset);
            let v = distances4(p, i, _mm_set1_ps(x), _mm_set1_ps(y), _mm_set1_ps(z));
            let mut mask = _mm_movemask_ps(_mm_cmple_ps(v, _mm_set1_ps(rr))) as u32;
            if mask == 0 {
                continue;
            }
            let d: [f32; 4] = core::mem::transmute(v);
            while mask != 0 {
                let lane = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                accept(i + lane, *d.get_unchecked(lane));
            }
        } else {
            bits &= bits - 1;
            let a = p.add(i);
            let (dx, dy, dz) = (x - (*a).x, y - (*a).y, z - (*a).z);
            let d = dx * dx + dy * dy + dz * dz;
            if d <= rr {
                accept(i, d)
            }
        }
    }
}

/// Broad phase only. Distances keep the scalar x² + y² + z² evaluation
/// order. Ordered <= rejects NaNs, including exactly the radius is valid.
/// The two bloom arguments already take tag additions into account.
/// The caller *still* tests retirement and exact current tags for hits.
/// # Safety
/// p covers 1..=32 cached entries. d covers n non-aliasing floats.
#[no_mangle]
pub unsafe extern "C" fn camp_scan_radius(
    p: *const Item,
    n: u32,
    d: *mut f32,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
    need: u64,
    any: u64,
) -> u32 {
    let mut i = 0usize;
    let end = n as usize;
    let mut hits = 0u32;
    let mut shift = 1u32;
    let qx = _mm_set1_ps(x);
    let qy = _mm_set1_ps(y);
    let qz = _mm_set1_ps(z);
    let rr = _mm_set1_ps(r2);
    let plausible = |i: usize| {
        let b = (*p.add(i)).tags;
        (b & need) == need && (any == 0 || (b & any) != 0)
    };
    while i + 4 <= end {
        let mut lanes = 15u32;
        if need | any != 0 {
            lanes = plausible(i) as u32
                | (plausible(i + 1) as u32) << 1
                | (plausible(i + 2) as u32) << 2
                | (plausible(i + 3) as u32) << 3;
        }
        if lanes != 0 {
            let dd = distances4(p, i, qx, qy, qz);
            let inside = lanes & (_mm_movemask_ps(_mm_cmple_ps(dd, rr)) as u32);
            if inside != 0 {
                _mm_storeu_ps(d.add(i), dd);
                hits |= inside << i;
            }
        }
        i += 4;
    }
    if i < end {
        shift <<= i;
    }
    while i < end {
        let a = p.add(i);
        let dx = x - (*a).x;
        let dy = y - (*a).y;
        let dz = z - (*a).z;
        let v = dx * dx + dy * dy + dz * dz;
        if v <= r2 && plausible(i) {
            *d.add(i) = v;
            hits |= shift;
        }
        i += 1;
        shift <<= 1;
    }
    hits
}

/// Scan the *live* tag set once. Combat ally searches usually ask for
/// one positive tag. A two-tag request is either an intersection or union.
/// Negative filters are checked even after a positive hit. No game tag
/// names or mod IDs are hard coded.
#[inline(always)]
unsafe fn match_tags<const C: usize>(
    tags: *const u32,
    n: usize,
    a: u32,
    b: u32,
    all: bool,
    deny: *const u32,
) -> bool {
    let va = _mm_set1_epi32(a as i32);
    let vb = _mm_set1_epi32(b as i32);
    let neg = |k: usize| if k < C { *deny.add(k) } else { 0 };
    let (c0, c1, c2, c3) = (neg(0), neg(1), neg(2), neg(3));
    let mut ma = _mm_setzero_si128();
    let mut mb = ma;
    let mut i = 0;
    let mut ha = false;
    let mut hb = false;
    if n >= 4 {
        loop {
            let v = _mm_loadu_si128(tags.add(i).cast());
            let eq = |x: u32| _mm_cmpeq_epi32(v, _mm_set1_epi32(x as i32));
            if C != 0 {
                let mut bad = eq(c0);
                if C > 1 {
                    bad = _mm_or_si128(bad, eq(c1))
                }
                if C > 2 {
                    bad = _mm_or_si128(bad, eq(c2))
                }
                if C > 3 {
                    bad = _mm_or_si128(bad, eq(c3))
                }
                if _mm_movemask_epi8(bad) != 0 {
                    return false;
                }
            }
            ma = _mm_or_si128(ma, _mm_cmpeq_epi32(v, va));
            mb = _mm_or_si128(mb, _mm_cmpeq_epi32(v, vb));
            if C == 0 && !all && _mm_movemask_epi8(_mm_or_si128(ma, mb)) != 0 {
                return true;
            }
            if i == n - 4 {
                break;
            }
            i = (i + 4).min(n - 4);
        }
        ha = _mm_movemask_epi8(ma) != 0;
        hb = _mm_movemask_epi8(mb) != 0;
    } else {
        while i < n {
            let v = ptr::read_unaligned(tags.add(i));
            if (C > 0 && v == c0) || (C > 1 && v == c1) || (C > 2 && v == c2) || (C > 3 && v == c3)
            {
                return false;
            }
            ha |= v == a;
            hb |= v == b;
            i += 1;
        }
    }
    if all {
        ha && hb
    } else {
        ha || hb
    }
}

/// # Safety
/// tags and deny have respectively n and nc valid IDs. The caller keeps
/// the original matcher for mixed positive groups and larger queries.
#[no_mangle]
pub unsafe extern "C" fn camp_target_tags(
    tags: *const u32,
    n: u32,
    a: u32,
    b: u32,
    both: u32,
    deny: *const u32,
    nc: u32,
) -> i32 {
    let v = n as usize;
    (match nc {
        0 => match_tags::<0>(tags, v, a, b, both != 0, deny),
        1 => match_tags::<1>(tags, v, a, b, both != 0, deny),
        2 => match_tags::<2>(tags, v, a, b, both != 0, deny),
        3 => match_tags::<3>(tags, v, a, b, both != 0, deny),
        4 => match_tags::<4>(tags, v, a, b, both != 0, deny),
        _ => false,
    }) as i32
}

/// Read the current tag vector from the same validated entity record as
/// the loader. No pointer is retained. Retired records may not have tags.
#[inline(always)]
unsafe fn live_positive(e: *const u8, a: u32, b: u32) -> bool {
    let n = ptr::read_unaligned(e.add(0x160).cast::<u32>()) as usize;
    if n == 0 {
        return false;
    }
    let tags = ptr::read_unaligned(e.add(0x150).cast::<*const u32>());
    match_tags::<0>(tags, n, a, b, false, ptr::null())
}

/// Only exact, live positive matches take up space in a sparse index.
/// A lazily initialized mask is all ones. Neither unknowns nor collisions
/// can exhaust the 32 entries before the actual live positives do.
/// Keep a pending removal conservatively, without inspecting its tag data.
/// The caller bypasses this list after a relevant tag addition or cell edit.
///
/// # Safety
/// p has n validated snapshot records (n <= 2048). Each entity covers
/// offset 0x1f4. Non-retired entities have a valid current tag vector.
/// out is independent and has room for 32 indices. The optional
/// dense build requires 128 u16s (a 2048-bit mask at maximum occupancy).
#[cfg_attr(not(camp_dense_index), no_mangle)]
#[cfg_attr(camp_dense_index, export_name = "camp_group_index")]
pub unsafe extern "C" fn camp_target_index(
    p: *const Item,
    n: u32,
    a: u64,
    b: u64,
    first: u32,
    second: u32,
    out: *mut u16,
) -> u32 {
    let mut count = 0usize;
    for i in 0..n as usize {
        let v = p.add(i);
        let mask = (*v).tags;
        if (mask & a) != a && (mask & b) != b {
            continue;
        }
        let entity = (*v).entity as *const u8;
        if *entity.add(0x1f4) == 0 && !live_positive(entity, first, second) {
            continue;
        }
        if count == 32 {
            #[cfg(camp_dense_index)]
            return dense::overflow(p, n as usize, i, a, b, first, second, out);
            #[cfg(not(camp_dense_index))]
            return 33;
        }
        *out.add(count) = i as u16;
        count += 1;
    }
    count as u32
}

#[repr(C)]
pub struct Hit {
    dist2: f32,
    guid: u32,
}
const _: () = assert!(core::mem::size_of::<Hit>() == 8);

/// One call per sparse cell. Emit in position order, check the removal
/// flag and the current tag array for every in-range position. Neither
/// a deleted tag nor retirement can turn a previous result into a match.
/// # Safety
/// Same snapshot as camp_target_index. The n positions were produced for
/// this snapshot. out has capacity for n items. Only OR or single-positive
/// queries without exclusions qualify.
#[no_mangle]
pub unsafe extern "C" fn camp_sparse_hits(
    p: *const Item,
    pos: *const u16,
    n: u32,
    first: u32,
    second: u32,
    out: *mut Hit,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
) -> u32 {
    // Four-way gathers need an index load, shuffles and a temporary
    // vector. Tiny filtered spans are cheaper to retire in source order.
    if n < 12 {
        let mut used = 0usize;
        for i in 0..n as usize {
            let a = &*p.add(*pos.add(i) as usize);
            let (dx, dy, dz) = (x - a.x, y - a.y, z - a.z);
            let dist2 = dx * dx + dy * dy + dz * dz;
            if dist2 <= r2 {
                let e = a.entity as *const u8;
                if *e.add(0x1f4) == 0 && live_positive(e, first, second) {
                    out.add(used).write(Hit {
                        dist2,
                        guid: a.guid,
                    });
                    used += 1;
                }
            }
        }
        return used as u32;
    }
    emit_hits(p, pos, n, out, x, y, z, r2, |a| {
        let e = (*a).entity as *const u8;
        *e.add(0x1f4) == 0 && live_positive(e, first, second)
    })
}

/// Per-query state, built after the engine adds its implicit exclusions.
/// Compiled once, then reused only during this synchronous cell walk.
#[repr(C)]
pub struct Filter {
    must: u64,
    any: u64,
    added: u64,
    excluded: [u64; 4],
    first: u32,
    second: u32,
    positive: u32,
    nc: u32,
    deny: *const u32,
    // nc = 1..4 is the original short-list layout. nc = 0 is reserved
    // for an immutable compound query with its own exclusion set.
    rules: *const rules::Rules,
}
const _: () =
    assert!(core::mem::size_of::<Filter>() == 88 && core::mem::offset_of!(Filter, rules) == 80);

#[inline(always)]
unsafe fn excludes<const N: usize>(tags: *const u32, n: usize, deny: *const u32) -> bool {
    let key = |i: usize| if i < N { *deny.add(i) } else { 0 };
    let (a, b, c, d) = (key(0), key(1), key(2), key(3));
    if n < 4 {
        for i in 0..n {
            let v = ptr::read_unaligned(tags.add(i));
            if v == a || (N > 1 && v == b) || (N > 2 && v == c) || (N > 3 && v == d) {
                return false;
            }
        }
        return true;
    }
    let mut i = 0;
    loop {
        let current = _mm_loadu_si128(tags.add(i).cast());
        let eq = |x: u32| _mm_cmpeq_epi32(current, _mm_set1_epi32(x as i32));
        let mut bad = eq(a);
        if N > 1 {
            bad = _mm_or_si128(bad, eq(b))
        }
        if N > 2 {
            bad = _mm_or_si128(bad, eq(c))
        }
        if N > 3 {
            bad = _mm_or_si128(bad, eq(d))
        }
        if _mm_movemask_epi8(bad) != 0 {
            return false;
        }
        if i == n - 4 {
            return true;
        }
        i = (i + 4).min(n - 4);
    }
}

impl Filter {
    /// An exclusion is impossible if even one of its two required bits
    /// is missing. Never reject an entity solely on a collision. Unresolved
    /// items carry all ones. Additions are reflected on every new query.
    #[inline(always)]
    unsafe fn accept<const N: usize>(&self, item: *const Item) -> bool {
        if N == 0 {
            return (&*self.rules).accept::<false>(self, item);
        }
        let bits = (*item).tags | self.added;
        if bits & self.must != self.must || (self.any != 0 && bits & self.any == 0) {
            return false;
        }
        let e = (*item).entity as *const u8;
        if *e.add(0x1f4) != 0 {
            return false;
        }
        let possible = |i: usize| (bits & self.excluded[i]) == self.excluded[i];
        let check = possible(0)
            || (N > 1 && possible(1))
            || (N > 2 && possible(2))
            || (N > 3 && possible(3));
        if !check && self.positive == 0 {
            return true;
        }
        let n = ptr::read_unaligned(e.add(0x160).cast::<u32>()) as usize;
        if n == 0 {
            return self.positive == 0;
        }
        let tags = ptr::read_unaligned(e.add(0x150).cast::<*const u32>());
        if self.positive == 0 {
            return excludes::<N>(tags, n, self.deny);
        }
        if self.positive == 2 && n < 2 {
            return false;
        }
        if !check {
            return match_tags::<0>(
                tags,
                n,
                self.first,
                self.second,
                self.positive == 2,
                ptr::null(),
            );
        }
        match_tags::<N>(
            tags,
            n,
            self.first,
            self.second,
            self.positive == 2,
            self.deny,
        )
    }
}

// The second in-range visit pays for a tag summary. Moving cells that
// are rebuilt on every visit only pay the cost of their live matcher.
// Same unsigned wrapping and bit numbering as sj_fe_tag_bloom_hash_r31.
#[inline(always)]
fn tag_bits(v: u32) -> u64 {
    let h = v.wrapping_mul(0x9e3779b1) >> 26;
    let k = (v ^ (v >> 16)).wrapping_mul(0x85ebca6b) >> 26;
    (1u64 << h) | (1u64 << k)
}

#[inline(always)]
unsafe fn complete_tags(item: *mut Item) {
    if (*item).tags == u64::MAX {
        let e = (*item).entity as *const u8;
        if *e.add(0x1f4) != 0 {
            return;
        }
        let n = ptr::read_unaligned(e.add(0x160).cast::<u32>()) as usize;
        let mut bits = 0u64;
        if n != 0 {
            let tags = ptr::read_unaligned(e.add(0x150).cast::<*const u32>());
            if tags.is_null() {
                return;
            }
            for k in 0..n {
                bits |= tag_bits(ptr::read_unaligned(tags.add(k)));
            }
        }
        (*item).tags = bits;
    }
}

// Incremental position refresh. Motion events contain identities only.
// Dereference only the pointer at the current cell's verified live slot.
// A move changes no position-independent tag mask or membership order.
#[inline(always)]
unsafe fn find_member(live: *const *const u8, n: usize, actor: usize) -> usize {
    let needle = _mm_set1_epi64x(actor as i64);
    let mut i = 0;
    while i + 4 <= n {
        let a = _mm_loadu_si128(live.add(i).cast());
        let b = _mm_loadu_si128(live.add(i + 2).cast());
        let lo = _mm_movemask_epi8(_mm_cmpeq_epi32(needle, a)) as u32;
        let hi = _mm_movemask_epi8(_mm_cmpeq_epi32(needle, b)) as u32;
        let eq = lo | (hi << 16);
        // Each 64-bit pointer must match in both of its 32-bit lanes.
        let pair = eq & (eq >> 4) & 0x0101_0101;
        if pair != 0 {
            return i + (pair.trailing_zeros() as usize >> 3);
        }
        i += 4;
    }
    while i < n && *live.add(i) as usize != actor {
        i += 1;
    }
    i
}

// The same 64 bytes hold either eight actor identities or a 512-bit
// set of dirty pointer buckets. A collision requests another live read;
// it cannot hide a moved actor. The C notification uses the same mix.
#[inline(always)]
fn movement_bucket(actor: usize) -> usize {
    ((actor >> 5) ^ (actor >> 14)) & 511
}

#[inline(always)]
unsafe fn update_position(
    row: *mut Item,
    e: *const u8,
    i: usize,
    n: usize,
    sectors: *mut hunt::Sectors,
) {
    let old = ((*row).x, (*row).z);
    // Read exactly x,y,z. Do not touch the retirement byte or GUID.
    ptr::copy_nonoverlapping(e.add(0x1e8), row.cast::<u8>(), 12);
    if !sectors.is_null() {
        if n < 64 {
            neighborhood::moved(sectors, i, n, row);
        } else {
            (*sectors).moved(i, n, old, (*row).x, (*row).y, (*row).z);
        }
    }
}

#[inline(never)]
unsafe fn refit_many(
    items: *mut Item,
    live: *const *const u8,
    n: usize,
    dirty: &[usize; 8],
    sectors: *mut hunt::Sectors,
) -> u32 {
    for i in 0..n {
        let e = *live.add(i);
        let bucket = movement_bucket(e as usize);
        if dirty[bucket >> 6] & (1usize << (bucket & 63)) == 0 {
            continue;
        }
        let row = items.add(i);
        if e.is_null()
            || (*row).entity != e as usize
            || (*row).guid != ptr::read_unaligned(e.add(0x08).cast::<u32>())
        {
            return 0;
        }
        update_position(row, e, i, n, sectors);
    }
    1
}

/// # Safety
/// A non-reentrant, synchronous scan of a spatial cell. The loader has
/// checked membership and epoch continuity since building these n rows.
/// The engine's entity-to-cell map gives each actor one live slot.
/// ids holds eight words (changes == 9 means dirty bitmap), hints
/// holds 16 slot indices, both separate from live and the writable snapshot.
/// sectors is null or the exclusive sector slot for this same row order.
/// A zero return invalidates the snapshot before any hits are consumed.
#[no_mangle]
pub unsafe extern "C" fn camp_refit_rows(
    items: *mut Item,
    live: *const *const u8,
    n: u32,
    ids: *const usize,
    changes: u32,
    hints: *mut u16,
    sectors: *mut hunt::Sectors,
) -> u32 {
    if !(8..=2048).contains(&n) || !(1..=9).contains(&changes) {
        return 0;
    }
    let len = n as usize;
    if changes == 9 {
        return refit_many(items, live, len, &*ids.cast::<[usize; 8]>(), sectors);
    }
    let mut cold = 0;
    for k in 0..changes as usize {
        let actor = *ids.add(k);
        if actor == 0 {
            return 0;
        }
        let hint = hints.add(((actor >> 5) ^ (actor >> 12)) & 15);
        let mut i = *hint as usize;
        if i >= len || *live.add(i) as usize != actor {
            cold += 1;
            if cold > 2 {
                let mut dirty = [0usize; 8];
                for j in k..changes as usize {
                    let id = *ids.add(j);
                    if id == 0 {
                        return 0;
                    }
                    let bucket = movement_bucket(id);
                    dirty[bucket >> 6] |= 1usize << (bucket & 63);
                }
                return refit_many(items, live, len, &dirty, sectors);
            }
            i = find_member(live, len, actor);
            if i == len {
                return 0;
            }
            *hint = i as u16;
        }
        let e = *live.add(i);
        let row = items.add(i);
        if (*row).entity != actor || (*row).guid != ptr::read_unaligned(e.add(0x08).cast::<u32>()) {
            return 0;
        }
        update_position(row, e, i, len, sectors);
    }
    1
}

// Read the live entity once. Refill all positions, including entries
// outside the current disc. No tag-vector dereference until the radius
// and retirement tests pass. No Lua callback or allocation during the walk.
#[inline(always)]
unsafe fn refresh<const N: usize>(
    p: *mut Item,
    entities: *const *const u8,
    n: usize,
    out: *mut Hit,
    f: &Filter,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
) -> u32 {
    let mut written = 0;
    for i in 0..n {
        if i + 4 < n {
            let next = *entities.add(i + 4);
            _mm_prefetch::<_MM_HINT_T1>(next.add(0x1e8).cast());
        }
        let e = *entities.add(i);
        let at = |j| ptr::read_unaligned(e.add(j).cast::<f32>());
        let (ex, ey, ez) = (at(0x1e8), at(0x1ec), at(0x1f0));
        let guid = ptr::read_unaligned(e.add(0x08).cast::<u32>());
        let a = p.add(i);
        a.write(Item {
            x: ex,
            y: ey,
            z: ez,
            guid,
            tags: u64::MAX,
            entity: e as usize,
        });
        let (dx, dy, dz) = (x - ex, y - ey, z - ez);
        let d = dx * dx + dy * dy + dz * dz;
        if d <= r2 && f.accept::<N>(a) {
            out.add(written).write(Hit { dist2: d, guid });
            written += 1;
        }
    }
    written as u32
}

/// # Safety
/// The loader has validated n <= 2048 entity pointers, each readable
/// through the pending-removal byte and with live tag data if active.
/// p and out are separate writable spans of at least n items. The filter
/// has 1..4 valid exclusions or a compiled plan, immutable through return.
#[no_mangle]
pub unsafe extern "C" fn camp_refresh_hits(
    p: *mut Item,
    entities: *const *const u8,
    n: u32,
    out: *mut Hit,
    f: *const Filter,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
) -> u32 {
    let f = &*f;
    macro_rules! refill {
        ($n:expr) => {
            refresh::<$n>(p, entities, n as usize, out, f, x, y, z, r2)
        };
    }
    match f.nc {
        0 if !f.rules.is_null() => refill!(0),
        1 => refill!(1),
        2 => refill!(2),
        3 => refill!(3),
        4 => refill!(4),
        _ => 0,
    }
}

// A one-tag search (including the implicit CLASSIFIED exclusion) is
// the common short-list case. Read live positive and negative tags
// together. A prefilter result is never sufficient to accept a hit.
#[inline(always)]
unsafe fn primary<const N: usize>(a: *const Item, f: &Filter) -> bool {
    let e = (*a).entity as *const u8;
    if *e.add(0x1f4) != 0 {
        return false;
    }
    let n = ptr::read_unaligned(e.add(0x160).cast::<u32>()) as usize;
    if n == 0 {
        return false;
    }
    let tags = ptr::read_unaligned(e.add(0x150).cast::<*const u32>());
    let one = f.first;
    let no = *f.deny;
    if N == 1 && n == 4 {
        let v = _mm_loadu_si128(tags.cast());
        let good = _mm_cmpeq_epi32(v, _mm_set1_epi32(one as i32));
        let bad = _mm_cmpeq_epi32(v, _mm_set1_epi32(no as i32));
        return _mm_movemask_epi8(good) != 0 && _mm_movemask_epi8(bad) == 0;
    }
    if N == 1 {
        if n < 4 {
            let mut found = false;
            for j in 0..n {
                let v = ptr::read_unaligned(tags.add(j));
                if v == no {
                    return false;
                }
                found |= v == one;
            }
            return found;
        }
        let (mut pos, mut neg) = (_mm_setzero_si128(), _mm_setzero_si128());
        let mut j = 0;
        loop {
            let v = _mm_loadu_si128(tags.add(j).cast());
            pos = _mm_or_si128(pos, _mm_cmpeq_epi32(v, _mm_set1_epi32(one as i32)));
            neg = _mm_or_si128(neg, _mm_cmpeq_epi32(v, _mm_set1_epi32(no as i32)));
            if j == n - 4 {
                break;
            }
            j = (j + 4).min(n - 4);
        }
        return _mm_movemask_epi8(pos) != 0 && _mm_movemask_epi8(neg) == 0;
    }
    // Multi-exclusion queries keep the existing combined matcher.
    match_tags::<N>(tags, n, one, one, false, f.deny)
}

// Enumerate the ordered positions of a sparse tag index without
// copying the snapshot. Fetch exactly four rows at a time. The scalar
// tail also handles 1..3 candidates, with no padded reads.
#[inline(always)]
unsafe fn indexed_distances(
    p: *const Item,
    pos: *const u16,
    n: usize,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
    mut put: impl FnMut(*const Item, f32),
) {
    let (qx, qy, qz, rr) = (
        _mm_set1_ps(x),
        _mm_set1_ps(y),
        _mm_set1_ps(z),
        _mm_set1_ps(r2),
    );
    let at = |i: usize| p.add(*pos.add(i) as usize);
    let mut i = 0;
    while i + 4 <= n {
        let dd = distance_lanes(
            xyzg(at(i)),
            xyzg(at(i + 1)),
            xyzg(at(i + 2)),
            xyzg(at(i + 3)),
            qx,
            qy,
            qz,
        );
        let mut mask = _mm_movemask_ps(_mm_cmple_ps(dd, rr)) as u32;
        if mask != 0 {
            let mut values = [0.0f32; 4];
            _mm_storeu_ps(values.as_mut_ptr(), dd);
            while mask != 0 {
                let off = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                put(at(i + off), *values.get_unchecked(off));
            }
        }
        i += 4;
    }
    while i < n {
        let v = at(i);
        let (dx, dy, dz) = (x - (*v).x, y - (*v).y, z - (*v).z);
        let d = dx * dx + dy * dy + dz * dz;
        if d <= r2 {
            put(v, d);
        }
        i += 1;
    }
}

// This entry never handles a group mask. The loader has already
// decoded the index type before passing at most 32 ordered positions.
#[inline(always)]
unsafe fn short_primary<const N: usize>(
    p: *const Item,
    pos: *const u16,
    n: usize,
    out: *mut Hit,
    f: &Filter,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
) -> u32 {
    emit_hits(p, pos, n as u32, out, x, y, z, r2, |v| primary::<N>(v, f))
}

// Radius-only queries still carry the implicit CLASSIFIED exclusion.
// Keep their loop independent of all positive/tag-index branches. Build
// the summary once for an unknown snapshot and inspect a tag vector
// only if the current summary (including later additions) permits a hit.
#[inline(always)]
unsafe fn deny_only<const N: usize>(
    p: *mut Item,
    n: u32,
    out: *mut Hit,
    f: &Filter,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
) -> u32 {
    // (summary | added) contains a mask iff summary covers its remainder.
    // A zero remainder correctly forces a full live check.
    // The caller initializes exactly N keys. Holding them locally
    // lets the compiler hoist the SIMD broadcasts out of the hit loop,
    // even when an unknown summary must be written back to the cell.
    let mut deny = [0u32; 4];
    ptr::copy_nonoverlapping(f.deny, deny.as_mut_ptr(), N);
    let m0 = f.excluded[0] & !f.added;
    let m1 = f.excluded[1] & !f.added;
    let m2 = f.excluded[2] & !f.added;
    let m3 = f.excluded[3] & !f.added;
    let impossible = |bits: u64| {
        (bits & m0 != m0)
            & (N < 2 || bits & m1 != m1)
            & (N < 3 || bits & m2 != m2)
            & (N < 4 || bits & m3 != m3)
    };
    emit_hits(p, ptr::null(), n, out, x, y, z, r2, |a| {
        let e = (*a).entity as *const u8;
        if *e.add(0x1f4) != 0 {
            return false;
        }
        let mut bits = (*a).tags;
        if bits == u64::MAX {
            let count = ptr::read_unaligned(e.add(0x160).cast::<u32>()) as usize;
            if count == 0 {
                (*a.cast_mut()).tags = 0;
                return true;
            }
            let tags = ptr::read_unaligned(e.add(0x150).cast::<*const u32>());
            if tags.is_null() {
                return false;
            }
            // The short vectors of frequently moving items take a single
            // direct pass. Avoid hashing, then rereading, the same words.
            if count <= 4 {
                return excludes::<N>(tags, count, deny.as_ptr());
            }
            bits = 0;
            for i in 0..count {
                bits |= tag_bits(ptr::read_unaligned(tags.add(i)));
            }
            (*a.cast_mut()).tags = bits;
            return impossible(bits) || excludes::<N>(tags, count, deny.as_ptr());
        }
        if impossible(bits) {
            return true;
        }
        let count = ptr::read_unaligned(e.add(0x160).cast::<u32>()) as usize;
        let tags = ptr::read_unaligned(e.add(0x150).cast::<*const u32>());
        count == 0 || (!tags.is_null() && excludes::<N>(tags, count, deny.as_ptr()))
    })
}

/// A full-cell scan and an indexed scan produce the same encounter order.
/// No provisional Lua table or cached entity reference is returned.
/// # Safety
/// p is the exclusively owned current snapshot. Unknown tag masks may
/// be completed in-place without changing positions or membership. pos is null for n consecutive items, or
/// contains n valid indices into p. out has independent capacity for n
/// hits. Tags are valid until return. f has 1..4 exclusions or a compiled plan.
#[no_mangle]
pub unsafe extern "C" fn camp_filtered_hits(
    p: *mut Item,
    pos: *const u16,
    n: u32,
    out: *mut Hit,
    f: *const Filter,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
) -> u32 {
    let f = &*f;
    if !f.rules.is_null() {
        let rules = &*f.rules;
        return emit_hits(p, pos, n, out, x, y, z, r2, |a| rules.accept::<true>(f, a));
    }
    if pos.is_null() && f.positive == 0 {
        return match f.nc {
            1 => deny_only::<1>(p, n, out, f, x, y, z, r2),
            2 => deny_only::<2>(p, n, out, f, x, y, z, r2),
            3 => deny_only::<3>(p, n, out, f, x, y, z, r2),
            4 => deny_only::<4>(p, n, out, f, x, y, z, r2),
            _ => 0,
        };
    }
    if !pos.is_null() && f.positive == 1 && f.first == f.second {
        macro_rules! short {
            ($n:expr) => {
                short_primary::<$n>(p, pos, n as usize, out, f, x, y, z, r2)
            };
        }
        return match f.nc {
            1 => short!(1),
            2 => short!(2),
            3 => short!(3),
            4 => short!(4),
            _ => 0,
        };
    }
    macro_rules! scan {
        ($n:expr) => {
            emit_hits(p, pos, n, out, x, y, z, r2, |a| {
                // Sparse positions are already exact candidates. For
                // dense walks refine the per-entity summary only on use.
                if pos.is_null() {
                    complete_tags(a.cast_mut());
                }
                f.accept::<$n>(a)
            })
        };
    }
    match f.nc {
        1 => scan!(1),
        2 => scan!(2),
        3 => scan!(3),
        4 => scan!(4),
        _ => 0,
    }
}

/// Emit unfiltered hits without crossing the C/Rust boundary for each
/// group of candidates. Skip all accesses to tag vectors.
/// # Safety
/// The current p span has n live snapshot records. out has space for n
/// hits and does not alias the span. As for camp_sparse_hits, each entity
/// is readable through the pending-removal byte.
#[no_mangle]
pub unsafe extern "C" fn camp_plain_hits(
    p: *const Item,
    n: u32,
    out: *mut Hit,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
) -> u32 {
    emit_hits(p, ptr::null(), n, out, x, y, z, r2, |a| {
        *((*a).entity as *const u8).add(0x1f4) == 0
    })
}

#[inline(always)]
unsafe fn emit_hits<F: FnMut(*const Item) -> bool>(
    p: *const Item,
    pos: *const u16,
    n: u32,
    out: *mut Hit,
    x: f32,
    y: f32,
    z: f32,
    r2: f32,
    mut accept: F,
) -> u32 {
    let mut i = 0usize;
    let mut count = 0usize;
    let (qx, qy, qz, rr) = (
        _mm_set1_ps(x),
        _mm_set1_ps(y),
        _mm_set1_ps(z),
        _mm_set1_ps(r2),
    );
    let mut put = |a: *const Item, dist2: f32| {
        if accept(a) {
            out.add(count).write(Hit {
                dist2,
                guid: (*a).guid,
            });
            count += 1;
        }
    };
    if !pos.is_null() {
        indexed_distances(p, pos, n as usize, x, y, z, r2, put);
        return count as u32;
    }
    while i + 4 <= n as usize {
        let dd = distances4(p, i, qx, qy, qz);
        let mut live = _mm_movemask_ps(_mm_cmple_ps(dd, rr)) as u32;
        if live != 0 {
            let mut values = [0.; 4];
            _mm_storeu_ps(values.as_mut_ptr(), dd);
            while live != 0 {
                let bit = live.trailing_zeros() as usize;
                live &= live - 1;
                put(p.add(i + bit), *values.get_unchecked(bit));
            }
        }
        i += 4;
    }
    while i < n as usize {
        let a = p.add(i);
        let dx = x - (*a).x;
        let dy = y - (*a).y;
        let dz = z - (*a).z;
        let dd = dx * dx + dy * dy + dz * dz;
        if dd <= r2 {
            put(a, dd);
        }
        i += 1;
    }
    count as u32
}

/// Both compact and ordinary option records use the same decoder. Only
/// known boolean keys are accepted. An unknown spelling or type leaves
/// the destination untouched, so the original resolver can run.
#[inline(always)]
unsafe fn route_slot(k: *const u8, v: u64, out: &mut [u8; 6]) -> bool {
    let bit = match (v as i64) >> 47 {
        -2 => 0,
        -3 => 1,
        _ => return false,
    };
    let len = ptr::read_unaligned(k.add(20).cast::<u32>()) as usize;
    if !matches!(len, 10 | 11 | 13 | 20) {
        return false;
    }
    let j = match core::slice::from_raw_parts(k.add(24), len) {
        b"ignorecreep" => 0,
        b"ignorewalls" => 1,
        b"allowocean" => 2,
        b"ignorebridges" => 3,
        b"ignoreland" | b"ignoreLand" => 4,
        b"allowplatformhopping" => 5,
        _ => return false,
    };
    *out.get_unchecked_mut(j) = bit;
    true
}

/// # Safety
/// Keys and slots are the VM's current arrays of n entries. A non-nil
/// slot has a live GCstr key. Only offsets +20 and the payload are read,
/// including for biased packed strings. flags covers six writable bytes.
#[no_mangle]
pub unsafe extern "C" fn camp_route_options(
    keys: *const *const u8,
    slots: *const u64,
    n: u32,
    flags: *mut u8,
) -> i32 {
    let mut f = [0u8; 6];
    for i in 0..n as usize {
        let v = *slots.add(i);
        if v != u64::MAX && !route_slot(*keys.add(i), v, &mut f) {
            return 0;
        }
    }
    ptr::copy_nonoverlapping(f.as_ptr(), flags, 6);
    1
}

/// # Safety
/// nodes contains n validated GC64 hash nodes (val, key, link).
/// A non-nil value has a live key. Skip tombstones before touching
/// any key. No key, node, map result or flag survives a query.
#[no_mangle]
pub unsafe extern "C" fn camp_route_nodes(nodes: *const u64, n: u32, flags: *mut u8) -> i32 {
    let mut f = [0u8; 6];
    for i in 0..n as usize {
        let node = nodes.add(i * 3);
        let v = node.read();
        if v == u64::MAX {
            continue;
        }
        let key = node.add(1).read();
        if (key as i64) >> 47 != -5 {
            return 0;
        }
        let k = (key & ((1u64 << 47) - 1)) as *const u8;
        if !route_slot(k, v, &mut f) {
            return 0;
        }
    }
    ptr::copy_nonoverlapping(f.as_ptr(), flags, 6);
    1
}

/// A hint is just a number, never a borrowed address or an entity. A
/// stale position is useful after nearby insertions. Check both sides
/// against the current sorted span before returning a hit, otherwise
/// re-search a bounded window or the entire span, with the same ordering.
use core::sync::atomic::{AtomicU32, Ordering};
static STARTS: [AtomicU32; 1024] = [const { AtomicU32::new(u32::MAX) }; 1024];

/// # Safety
/// base points to n live, sorted cells. No mutation during this function.
#[no_mangle]
pub unsafe extern "C" fn camp_first_column(base: *const Cell, n: usize, x: i32, z: i32) -> usize {
    let ix = (x as u32).wrapping_mul(0x9e3779b1) ^ (z as u32).wrapping_mul(0x85ebca6b);
    let slot = STARTS.get_unchecked((ix >> 22) as usize);
    let h = slot.load(Ordering::Relaxed) as usize;
    let before = |i: usize| {
        let c = base.add(i);
        (*c).x < x || ((*c).x == x && (*c).z < z)
    };
    let (mut lo, mut hi) = (0, n);
    if h <= n {
        if h < n && before(h) {
            lo = h + 1;
            if n - lo > 8 && !before(lo + 8) {
                hi = lo + 8;
            }
        } else if h > 0 && !before(h - 1) {
            hi = h - 1;
            if hi > 8 && before(hi - 9) {
                lo = hi - 8;
            }
        } else {
            return h;
        }
    }
    while lo < hi {
        let mid = lo + ((hi - lo) >> 1);
        if before(mid) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    slot.store(lo as u32, Ordering::Relaxed);
    lo
}

// A single shared 1 KiB of *numeric* rank hints for all native profiles.
// Aligned u32 MOVs implement relaxed atomic access on x86-64. Never cache
// entity addresses or a match/absence decision. A stale slot can only
// shorten one side of binary search after a comparison with today's tags.
#[cfg(target_arch = "x86_64")]
static TAG_RANKS: [AtomicU32; 256] = [const { AtomicU32::new(0) }; 256];

/// Live membership for Entity:HasTag, HasAnyTag and HasAllTags. In the
/// common repeated query, one current slot proves membership, or two
/// consecutive current slots prove absence. Small sets skip the cache.
/// Lua traces can have live XMM registers across this no-FPR leaf.
///
/// # Safety
/// SysV x86-64. tags points to n sorted, initialized u32 IDs. No read at n=0.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
#[no_mangle]
pub unsafe extern "sysv64" fn camp_live_tag(_tags: *const u32, _n: u32, _target: u32) -> i32 {
    core::arch::naked_asm!(
        "endbr64",
        "xor eax,eax",
        "test esi,esi",
        "jz 5f",
        "cmp edx,[rdi]",
        "jbe 4f",
        "dec esi",
        "cmp edx,[rdi+rsi*4]",
        "jae 4f",
        "cmp esi,11",
        "jae 6f",
        // Short sorted sets. Both endpoints were already checked.
        "2:",
        "cmp esi,1",
        "jbe 3f",
        "mov ecx,esi",
        "shr ecx,1",
        "lea r8,[rdi+rcx*4]",
        "cmp edx,[r8]",
        "cmovae rdi,r8",
        "sub esi,ecx",
        "jmp 2b",
        "3:",
        "cmp edx,[rdi]",
        "4:",
        "sete al",
        "5:",
        "ret",
        // r10 = original vector, r9 = address of hint. Only use the
        // hint if BOTH h and h+1 are inside this exact current vector.
        "6:",
        "mov r10,rdi",
        "mov ecx,edx",
        "shr ecx,16",
        "xor ecx,edx",
        "xor ecx,esi",
        "movzx ecx,cl",
        "lea r9,[rip+{ranks}]",
        "lea r9,[r9+rcx*4]",
        "mov ecx,[r9]",
        "cmp ecx,esi",
        "jae 8f",
        "cmp edx,[rdi+rcx*4]",
        "je 4b",
        "jb 7f",
        "cmp edx,[rdi+rcx*4+4]",
        "jbe 4b",
        // Both IDs smaller. The new low slot is h+1.
        "lea rdi,[rdi+rcx*4+4]",
        "sub esi,ecx",
        "dec esi",
        "jmp 8f",
        // First ID greater. The new high slot is h.
        "7:",
        "mov esi,ecx",
        "8:",
        "cmp esi,1",
        "jbe 9f",
        "mov ecx,esi",
        "shr ecx,1",
        "lea r8,[rdi+rcx*4]",
        "cmp edx,[r8]",
        "cmovae rdi,r8",
        "sub esi,ecx",
        "jmp 8b",
        "9:",
        "cmp edx,[rdi]",
        "sete al",
        "sub rdi,r10",
        "shr rdi,2",
        "mov [r9],edi",
        "ret",
        ranks = sym TAG_RANKS,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vector_and_scalar_masks_keep_order_distance_and_last_lane() {
        let src: [Item; 64] = core::array::from_fn(|i| Item {
            x: (i as f32) - 9.,
            y: (i % 3) as f32,
            z: 1.5,
            guid: i as u32,
            tags: 0,
            entity: 0,
        });
        for mask in [
            0xffff_ffff_ffff_ffff,
            0xf000_011f_9f0f_0ff8,
            0x5555_5055_5555_5555,
            0x8000_0000_0000_0001,
        ] {
            for rr in [4.0, 25.0, 60.0, 10000.0] {
                let mut got = Vec::new();
                unsafe {
                    masked_distances(src.as_ptr(), 0, mask, 0., 1., 1.5, rr, |i, d| {
                        got.push((i, d.to_bits()))
                    })
                };
                let expected = src
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| {
                        let d = a.x * a.x + (a.y - 1.) * (a.y - 1.);
                        (mask & (1u64 << i) != 0 && d <= rr).then_some((i, d.to_bits()))
                    })
                    .collect::<Vec<_>>();
                assert_eq!(got, expected);
            }
        }
    }
    #[test]
    fn sorted_live_tag_signed_boundary() {
        let mut tags: [u32; 129] = core::array::from_fn(|i| (i as u32).wrapping_mul(0x87baa361));
        tags.sort_unstable();
        for n in 0..=tags.len() {
            for x in tags.into_iter().chain([1, 2, 0x80000000, u32::MAX]) {
                for target in [x, x.wrapping_sub(1), x.wrapping_add(1)] {
                    assert_eq!(
                        unsafe { camp_live_tag(tags.as_ptr(), n as u32, target) },
                        tags[..n].contains(&target) as i32
                    );
                }
            }
        }
    }
    fn item(i: usize) -> Item {
        Item {
            x: i as f32 - 12.,
            y: (i % 5) as f32,
            z: (i % 4) as f32,
            guid: i as u32,
            tags: ((i * 13 + 1) % 32) as u64,
            entity: 0,
        }
    }
    #[test]
    fn columns_preserve_signed_order() {
        let a: [Cell; 39] = core::array::from_fn(|i| Cell {
            x: (i / 3) as i32 - 5,
            z: (i % 3) as i32 - 1,
            bounds: [0; 3],
        });
        for x in -7..10 {
            for z in -3..4 {
                for b in 0..=a.len() {
                    let src = &a[b..];
                    let got = unsafe { camp_next_column(src.as_ptr(), src.len(), x, z) };
                    assert_eq!(got, src.partition_point(|c| (c.x, c.z) < (x, z)));
                    assert_eq!(
                        unsafe { camp_first_column(src.as_ptr(), src.len(), x, z) },
                        got
                    );
                    assert_eq!(
                        unsafe { camp_first_column(src.as_ptr(), src.len(), x, z) },
                        got
                    );
                }
            }
        }
    }
    #[test]
    fn ordered_distances_match_scalar() {
        let mut a: [Item; 32] = core::array::from_fn(item);
        a[3].y = f32::NAN;
        a[4].z = f32::INFINITY;
        a[5].x = 0.;
        a[5].y = 3.;
        a[5].z = 4.;
        for n in 1..=32 {
            for (req, any) in [(0, 0), (3, 0), (1, 6), (0, 8)] {
                for (x, y, z, r2) in [
                    (0., 0., 0., 25.),
                    (0.01, -1.25, 2.1, 96.1),
                    (0., 0., 0., 0.),
                ] {
                    let mut out = [0.; 32];
                    let mask = unsafe {
                        camp_scan_radius(a.as_ptr(), n, out.as_mut_ptr(), x, y, z, r2, req, any)
                    };
                    let mut want = 0u32;
                    for i in 0..n as usize {
                        let v = &a[i];
                        let (dx, dy, dz) = (x - v.x, y - v.y, z - v.z);
                        let d = dx * dx + dy * dy + dz * dz;
                        if d <= r2 && v.tags & req == req && (any == 0 || v.tags & any != 0) {
                            want |= 1 << i;
                            assert_eq!(out[i].to_bits(), d.to_bits());
                        }
                    }
                    assert_eq!(mask, want);
                }
            }
        }
    }
    #[test]
    fn sparse_index_checks_unknowns_changes_and_overflow() {
        let mut a: [Item; 128] = core::array::from_fn(item);
        let mut ents = [[0u8; 512]; 128];
        let tags = [3u32, 11, 17, 23, 29, 31];
        let mut out = [0; 128];
        unsafe {
            for (i, v) in a.iter_mut().enumerate() {
                let e = ents[i].as_mut_ptr();
                v.entity = e as usize;
                v.tags = u64::MAX;
                ptr::write_unaligned(e.add(0x150).cast::<*const u32>(), tags.as_ptr());
                ptr::write_unaligned(e.add(0x160).cast::<u32>(), if i % 7 == 0 { 6 } else { 3 });
            }
            let n = camp_target_index(a.as_ptr(), 128, 1, 2, 31, 43, out.as_mut_ptr());
            assert_eq!(n, 19);
            for (i, v) in out[..19].iter().enumerate() {
                assert_eq!(*v as usize, i * 7)
            }
            ents[7][0x1f4] = 1;
            ptr::write_unaligned(ents[14].as_mut_ptr().add(0x160).cast::<u32>(), 2);
            let mut hits: [Hit; 32] = core::array::from_fn(|_| Hit { dist2: 0., guid: 0 });
            let got = camp_sparse_hits(
                a.as_ptr(),
                out.as_ptr(),
                n,
                31,
                43,
                hits.as_mut_ptr(),
                0.,
                0.,
                0.,
                1e6,
            );
            assert_eq!(got, 17);
            assert_eq!(hits[0].guid, 0);
            assert_eq!(hits[1].guid, 21);
            let n = camp_plain_hits(a.as_ptr(), 31, hits.as_mut_ptr(), 0., 0., 0., 1e6);
            assert_eq!(n, 30);
            assert_eq!(hits[7].guid, 8);
            assert_eq!(hits[29].guid, 30);
            assert_eq!(hits[29].dist2, 328.);
            assert_eq!(
                camp_target_index(a.as_ptr(), 128, 1, 2, 3, 17, out.as_mut_ptr()),
                33
            );
        }
    }
    #[test]
    fn implicit_exclusions_are_checked_on_dense_and_indexed_queries() {
        let mut a: [Item; 11] = core::array::from_fn(item);
        let mut ents = [[0u8; 512]; 11];
        let tags = [1u32, 7, 13, 19, 24, 25, 100, 110];
        let deny = [102u32, 97, 24, 13];
        let pos = [0u16, 2, 4, 6, 8, 10];
        let mut hits: [Hit; 11] = core::array::from_fn(|_| Hit { guid: 0, dist2: 0. });
        unsafe {
            for (i, v) in a.iter_mut().enumerate() {
                let e = ents[i].as_mut_ptr();
                v.entity = e as usize;
                v.tags = u64::MAX;
                *e.add(0x1f4) = u8::from(i == 8);
                ptr::write_unaligned(e.add(0x150).cast::<*const u32>(), tags.as_ptr());
                ptr::write_unaligned(e.add(0x160).cast::<u32>(), (i % 9) as u32);
            }
            for nc in 1..=4 {
                for positive in 0..=2 {
                    let mut f = Filter {
                        must: 0,
                        any: 0,
                        added: 0,
                        excluded: deny.map(tag_bits),
                        first: 7,
                        second: 19,
                        positive,
                        nc,
                        deny: deny.as_ptr(),
                        rules: core::ptr::null(),
                    };
                    let entities: [*const u8; 11] = core::array::from_fn(|i| {
                        let e = ents[i].as_mut_ptr();
                        ptr::write_unaligned(e.add(0x08).cast::<u32>(), i as u32);
                        ptr::write_unaligned(e.add(0x1e8).cast::<f32>(), i as f32);
                        e.cast_const()
                    });
                    let initial = camp_refresh_hits(
                        a.as_mut_ptr(),
                        entities.as_ptr(),
                        11,
                        hits.as_mut_ptr(),
                        &f,
                        0.,
                        0.,
                        0.,
                        1000.,
                    );
                    let first: Vec<_> = hits[..initial as usize]
                        .iter()
                        .map(|v| (v.guid, v.dist2))
                        .collect();
                    assert!(a.iter().all(|item| item.tags == u64::MAX));
                    for sparse in [false, true] {
                        let (p, n) = if sparse {
                            (pos.as_ptr(), 6)
                        } else {
                            (ptr::null(), 11)
                        };
                        let cnt = camp_filtered_hits(
                            a.as_mut_ptr(),
                            p,
                            n,
                            hits.as_mut_ptr(),
                            &f,
                            0.,
                            0.,
                            0.,
                            1000.,
                        );
                        if !sparse {
                            assert_eq!(cnt, initial);
                            assert_eq!(
                                hits[..cnt as usize]
                                    .iter()
                                    .map(|v| (v.guid, v.dist2))
                                    .collect::<Vec<_>>(),
                                first
                            );
                            assert_eq!(
                                a[5].tags,
                                tags[..5].iter().fold(0, |m, &v| m | tag_bits(v))
                            );
                            assert_eq!(a[8].tags, u64::MAX);
                        }
                        let mut j = 0;
                        for k in 0..n as usize {
                            let i = if sparse { pos[k] as usize } else { k };
                            let t = &tags[..i % 9];
                            if i == 8
                                || (positive != 0 && !t.contains(&7))
                                || (positive == 2 && !t.contains(&19))
                                || deny[..nc as usize].iter().any(|v| t.contains(v))
                            {
                                continue;
                            }
                            assert_eq!(hits[j].guid, i as u32);
                            j += 1;
                        }
                        assert_eq!(j, cnt as usize);
                    }
                    // Newly added exclusions cannot be hidden by a cached negative.
                    f.added = u64::MAX;
                    a[6].tags = 0;
                    assert_eq!(f.accept::<3>(a.as_ptr().add(6)), false);
                    a[6].tags = u64::MAX;
                }
            }
        }
    }

    #[test]
    fn required_excluded_and_alternatives() {
        let tags: [u32; 25] = core::array::from_fn(|i| i as u32 * 7);
        let no = [4, 5, 112, 7];
        for n in 0..=25 {
            for nc in 0..=4 {
                for a in [7, 42, 99] {
                    for b in [7, 70, 111] {
                        for all in [true, false] {
                            let src = &tags[..n];
                            let keep = if all {
                                src.contains(&a) && src.contains(&b)
                            } else {
                                src.contains(&a) || src.contains(&b)
                            };
                            let want = keep && no[..nc].iter().all(|v| !src.contains(v));
                            let got = unsafe {
                                camp_target_tags(
                                    src.as_ptr(),
                                    n as u32,
                                    a,
                                    b,
                                    all as u32,
                                    no.as_ptr(),
                                    nc as u32,
                                )
                            };
                            assert_eq!(got, want as i32);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn route_nodes_follow_tombstones_live_edits_and_fallback() {
        let mut k = [0u8; 35];
        k[20] = 11;
        k[24..].copy_from_slice(b"ignorecreep");
        let key = ((-5i64 as u64) << 47) | k.as_ptr() as u64;
        let yes = (-3i64 as u64) << 47;
        let no = (-2i64 as u64) << 47;
        let mut t = [u64::MAX, 7, 0, yes, key, 0, u64::MAX, 0, 0];
        let mut out = [0; 6];
        let read = |v: &[u64; 9], f: &mut [u8; 6]| unsafe {
            camp_route_nodes(v.as_ptr(), 3, f.as_mut_ptr())
        };
        assert_eq!(read(&t, &mut out), 1);
        assert_eq!(out, [1, 0, 0, 0, 0, 0]);
        t[3] = no;
        assert_eq!(read(&t, &mut out), 1);
        assert_eq!(out, [0; 6]);
        t[3] = yes;
        t[6] = yes;
        assert_eq!(read(&t, &mut out), 0);
        assert_eq!(out, [0; 6]);
        t[7] = key;
        t[6] = no;
        assert_eq!(read(&t, &mut out), 1);
        assert_eq!(out, [0; 6]);
    }
    #[test]
    fn navigation_uses_live_options_and_safe_fallback() {
        let mut k = [0u8; 35];
        k[20] = 11;
        k[24..].copy_from_slice(b"ignorewalls");
        let keys = [k.as_ptr()];
        let mut out = [0; 6];
        let read = |v: i64, out: &mut [u8; 6]| unsafe {
            camp_route_options(keys.as_ptr(), &((v << 47) as u64), 1, out.as_mut_ptr())
        };
        assert_eq!(read(-3, &mut out), 1);
        assert_eq!(out, [0, 1, 0, 0, 0, 0]);
        assert_eq!(read(-2, &mut out), 1);
        assert_eq!(out, [0; 6]);
        assert_eq!(read(-9, &mut out), 0);
        k[24] = b'I';
        core::hint::black_box(&k);
        assert_eq!(read(-2, &mut out), 0);
    }
}
