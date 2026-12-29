//! Stateless, Linux x86-64 kernels shared by all supported server profiles.
//! Coordinates and tag IDs come from the loader's already validated ranges.
//! No pointers, handles or target decisions survive a call.
#![cfg_attr(not(test), no_std)]
use core::arch::x86_64::*;
use core::ptr;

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
/// out is independent and has room for 32 indices.
#[no_mangle]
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
    let mut hits = 0usize;
    for i in 0..n as usize {
        let a = p.add(*pos.add(i) as usize);
        let dx = x - (*a).x;
        let dy = y - (*a).y;
        let dz = z - (*a).z;
        let v = dx * dx + dy * dy + dz * dz;
        if v <= r2 {
            let e = (*a).entity as *const u8;
            if *e.add(0x1f4) == 0 && live_positive(e, first, second) {
                out.add(hits).write(Hit {
                    dist2: v,
                    guid: (*a).guid,
                });
                hits += 1;
            }
        }
    }
    hits as u32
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
    let mut i = 0usize;
    let mut count = 0usize;
    let (qx, qy, qz, rr) = (
        _mm_set1_ps(x),
        _mm_set1_ps(y),
        _mm_set1_ps(z),
        _mm_set1_ps(r2),
    );
    let mut put = |index: usize, dist2: f32| {
        let a = p.add(index);
        if *((*a).entity as *const u8).add(0x1f4) == 0 {
            out.add(count).write(Hit {
                dist2,
                guid: (*a).guid,
            });
            count += 1;
        }
    };
    while i + 4 <= n as usize {
        let dd = distances4(p, i, qx, qy, qz);
        let mut live = _mm_movemask_ps(_mm_cmple_ps(dd, rr)) as u32;
        if live != 0 {
            let mut values = [0.; 4];
            _mm_storeu_ps(values.as_mut_ptr(), dd);
            while live != 0 {
                let bit = live.trailing_zeros() as usize;
                live &= live - 1;
                put(i + bit, *values.get_unchecked(bit));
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
            put(i, dd);
        }
        i += 1;
    }
    count as u32
}

/// Decode common plain navigation records from the current GC64 slots.
/// Any unfamiliar spelling, value or option uses the original resolver.
/// In particular, do not assume the options attached to a creature
/// stay constant between two path queries.
///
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
        let bit = match (v as i64) >> 47 {
            -1 => continue,
            -2 => 0,
            -3 => 1,
            _ => return 0,
        };
        let k = *keys.add(i);
        let len = ptr::read_unaligned(k.add(20).cast::<u32>()) as usize;
        if !matches!(len, 10 | 11 | 13 | 20) {
            return 0;
        }
        let j = match core::slice::from_raw_parts(k.add(24), len) {
            b"ignorecreep" => 0,
            b"ignorewalls" => 1,
            b"allowocean" => 2,
            b"ignorebridges" => 3,
            b"ignoreland" | b"ignoreLand" => 4,
            b"allowplatformhopping" => 5,
            _ => return 0,
        };
        *f.get_unchecked_mut(j) = bit;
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

/// Live membership for the VM's no-FPR Entity:HasTag leaf, including the
/// calls made by ShareTarget filters. Check the endpoints first. Search
/// the sorted interior with unsigned conditional moves. This ABI cannot
/// use an ordinary vectorized function: Lua traces keep live XMM values.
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
        // First ID is lower, last ID higher. Search for the greatest
        // ID <= target, halving the remaining interval each time.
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
        "ret"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let mut out = [0; 32];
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
