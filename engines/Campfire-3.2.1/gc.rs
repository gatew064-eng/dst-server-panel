// SPDX-License-Identifier: MIT
//! Budgeted major collection. No pointers or timing history survive a call.
use core::arch::x86_64::*;

/// Bound the next burst by the cost just observed, with headroom at the
/// deadline. The caller also stops at phase changes or large objects.
/// Keep the common path division-free and limit growth to a factor of two.
#[no_mangle]
pub extern "C" fn camp_gc_batch(elapsed_ns: u64, left_ns: u64, done: u32, cap: u32) -> u32 {
    let goal = (left_ns >> 3).min(10_000);
    let mut n = done.max(1).min(cap);
    if goal < 250 || elapsed_ns >= left_ns {
        return 1;
    }
    if elapsed_ns <= goal >> 1 {
        n = (n << 1).min(cap);
    } else if elapsed_ns > goal {
        n >>= 1;
        if elapsed_ns > goal * 2 {
            n >>= 1;
        }
        if elapsed_ns > goal * 4 {
            n >>= 1;
        }
    }
    n.max(1)
}

/// Nonempty compact string chains. The low bit records the hash mode,
/// even on empty buckets. The VM handles wide heads separately.
///
/// # Safety
/// p covers 16 consecutive initialised, packed u32 chain heads.
#[no_mangle]
pub unsafe extern "C" fn camp_chain_mask(p: *const u32) -> u32 {
    let none = _mm_setzero_si128();
    let mut bits = 0;
    for k in 0..4 {
        let v = _mm_loadu_si128(p.add(k * 4).cast());
        let empty = _mm_cmpeq_epi32(_mm_srli_epi32::<1>(v), none);
        bits |= (_mm_movemask_ps(_mm_castsi128_ps(empty)) as u32) << (k * 4);
    }
    (!bits) & 0xffff
}

// A GC64 reference has a signed 17-bit type tag from -13 through -5.
// Bias the high dword so that that interval starts at INT_MIN. A single
// signed packed comparison then rejects numbers, nil, booleans and
// lightuserdata, including arbitrary bits in the low part of the word.
#[inline(always)]
unsafe fn ref_lanes(hi: __m128i) -> __m128i {
    let biased = _mm_add_epi32(hi, _mm_set1_epi32(i32::MIN + (13 << 15)));
    _mm_cmpgt_epi32(_mm_set1_epi32(i32::MIN + (9 << 15)), biased)
}

#[inline(always)]
unsafe fn array4(values: *const u64) -> __m128i {
    let a = _mm_loadu_si128(values.cast());
    let b = _mm_loadu_si128(values.add(2).cast());
    ref_lanes(_mm_castps_si128(_mm_shuffle_ps::<0xdd>(
        _mm_castsi128_ps(a),
        _mm_castsi128_ps(b),
    )))
}

#[inline(always)]
unsafe fn array16(values: *const u64) -> __m128i {
    let x = _mm_packs_epi32(array4(values), array4(values.add(4)));
    let y = _mm_packs_epi32(array4(values.add(8)), array4(values.add(12)));
    _mm_packs_epi16(x, y)
}

/// Return the number of slots consumed and the references in the final
/// 32-slot block. Pure numeric runs are read once, even after a pointer
/// block. Only the VM follows references and applies marking barriers.
///
/// # Safety
/// values points to n initialized GC64 TValues. The caller handles any
/// partial tail and weak tables. n >= 32 ensures positive progress.
#[no_mangle]
pub unsafe extern "C" fn camp_array_run(values: *const u64, n: u32) -> u64 {
    let mut done = 0u32;
    let mut bits = 0u32;
    while n - done >= 32 {
        let p = values.add(done as usize);
        let lo = _mm_movemask_epi8(array16(p)) as u32;
        let hi = _mm_movemask_epi8(array16(p.add(16))) as u32;
        done += 32;
        bits = lo | (hi << 16);
        if bits != 0 {
            break;
        }
    }
    (u64::from(done) << 32) | u64::from(bits)
}

#[inline(always)]
unsafe fn hash_pair(p: *const u64) -> __m128i {
    let a = _mm_loadu_si128(p.cast());
    let b = _mm_loadu_si128(p.add(3).cast());
    let high = _mm_shuffle_ps::<0xdd>(_mm_castsi128_ps(a), _mm_castsi128_ps(b));
    ref_lanes(_mm_castps_si128(high))
}

// One signed -1/0 byte per TValue after the two saturating packs. Keep
// the original val,key order so trailing-zero selection is monotone.
#[inline(always)]
unsafe fn hash_octet(p: *const u64) -> u32 {
    let lo = _mm_packs_epi32(hash_pair(p), hash_pair(p.add(6)));
    let hi = _mm_packs_epi32(hash_pair(p.add(12)), hash_pair(p.add(18)));
    _mm_movemask_epi8(_mm_packs_epi16(lo, hi)) as u32
}

/// One bit per TValue for 16 normal GC64 hash nodes (value,key,link).
/// Collapse each pair onto its even bit. Empty and all-scalar nodes need
/// neither a barrier nor tombstone handling. Deleted collectable keys
/// MUST remain in the mask. The C marker retains all color decisions.
///
/// # Safety
/// p points to 16 initialized 24-byte nodes. Never load field 3 (link).
#[no_mangle]
pub unsafe extern "C" fn camp_hash_work(p: *const u64) -> u32 {
    let bits = hash_octet(p) | (hash_octet(p.add(24)) << 16);
    (bits | (bits >> 1)) & 0x5555_5555
}

/// Scan at most eight 16-node groups, stopping at the first group
/// with marking or key-retirement work. The caller processes the last
/// group in slot order and makes the next density decision from scratch.
/// No heap allocation or cross-step state. Only for strong normal tables.
///
/// # Safety
/// p covers n initialised 24-byte GC64 nodes, n >= 16. High word is
/// the number of nodes consumed. Low word describes the last 16.
#[no_mangle]
pub unsafe extern "C" fn camp_hash_run(p: *const u64, n: u32) -> u64 {
    let mut done = 0u32;
    let limit = n.min(128) & !15;
    let mut work = 0;
    while done < limit {
        work = camp_hash_work(p.add(3 * done as usize));
        done += 16;
        if work != 0 {
            break;
        }
    }
    (u64::from(done) << 32) | u64::from(work)
}

// Minor collection runs with Lua stopped. The only color transition
// during this read is white -> marked, and the VM rechecks every hit.
// Inspect the common GCHeader byte only after the VM tag check. A nil
// value can carry a dead collectable key: never decode that address.
#[inline(always)]
unsafe fn white(value: u64) -> bool {
    let addr = (value & ((1u64 << 47) - 1)) as *const u8;
    *addr.add(8) & 3 != 0
}

/// Use the GC64 value/key mask to bypass nodes whose strong references
/// are already marked. Never cache colors across batches. Deleted GC keys
/// still go to the VM, even if the address looks like an old object.
///
/// # Safety
/// The VM owns all nodes and live GC references during a stopped minor
/// mark. Only for ordinary strong tables, never weak keys or values.
/// Layout, colors and tags are checked by the caller at compile time.
#[no_mangle]
pub unsafe extern "C" fn camp_minor_hash_run(p: *const u64, n: u32) -> u64 {
    let mut done = 0u32;
    let limit = n.min(128) & !15;
    let mut work = 0u32;
    while done < limit {
        let block = p.add(3 * done as usize);
        let refs = hash_octet(block) | (hash_octet(block.add(24)) << 16);
        let mut nodes = (refs | (refs >> 1)) & 0x5555_5555;
        while nodes != 0 {
            let pos = nodes.trailing_zeros();
            let pair = refs >> pos;
            let slot = block.add(3 * (pos >> 1) as usize);
            let value = *slot;
            if value == u64::MAX
                || (pair & 1 != 0 && white(value))
                || (pair & 2 != 0 && white(*slot.add(1)))
            {
                work |= 1u32 << pos;
            }
            nodes &= nodes - 1;
        }
        done += 16;
        if work != 0 {
            break;
        }
    }
    (u64::from(done) << 32) | u64::from(work)
}

#[inline(always)]
unsafe fn nonzero16(p: *const u32) -> u32 {
    let load = |i| _mm_loadu_si128(p.add(i).cast());
    // Signed saturation preserves the distinction between zero and
    // any nonzero value, including a word with only bit 31 set.
    let lo = _mm_packs_epi32(load(0), load(4));
    let hi = _mm_packs_epi32(load(8), load(12));
    let zero = _mm_cmpeq_epi8(_mm_packs_epi16(lo, hi), _mm_setzero_si128());
    (!_mm_movemask_epi8(zero) as u32) & 0xffff
}

/// Compress up to eight bitmap blocks in one pass. The high word is the
/// number of words consumed, the low word indexes the last 32 words.
/// A dense block never changes how the *following* blocks are traversed.
///
/// # Safety
/// dirty covers words initialized u32s and cannot change during the call.
#[no_mangle]
pub unsafe extern "C" fn camp_dirty_run(dirty: *const u32, words: u32) -> u64 {
    let limit = words.min(256) & !31;
    let mut pos = 0;
    while pos < limit {
        let p = dirty.add(pos as usize);
        let mask = nonzero16(p) | (nonzero16(p.add(16)) << 16);
        pos += 32;
        if mask != 0 {
            return ((pos as u64) << 32) | mask as u64;
        }
    }
    (pos as u64) << 32
}

/// Pack the next contiguous prefix of string buckets into a single plan.
/// The VM consumes the entire prefix before resuming the mutator. Bits are
/// valid only for this batch. A live chain always counts against the quota.
///
/// # Safety
/// p points to 32 initialized compact chain heads, with no concurrent writer.
#[no_mangle]
pub unsafe extern "C" fn camp_sweep_plan(p: *const u32, quota: u32) -> u64 {
    let cap = quota.clamp(1, 16);
    let a = camp_chain_mask(p);
    let mut mask = a;
    let mut n = 16;
    if a.count_ones() < cap {
        mask |= camp_chain_mask(p.add(16)) << 16;
        n = 32;
    }
    if mask.count_ones() > cap {
        // Keep the earliest cap live chains. Consume any empty suffix up
        // to, but excluding, the next live chain.
        let mut rest = mask;
        for _ in 0..cap {
            rest &= rest - 1;
        }
        n = rest.trailing_zeros();
        mask ^= rest;
    }
    ((n as u64) << 32) | mask as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn minor_skips_only_nonwhite_live_references() {
        let mut obj = [0u8; 16];
        let addr = obj.as_mut_ptr() as u64;
        if addr >> 47 != 0 {
            return;
        }
        let tab = ((-12i64 as u64) << 47) | addr;
        let string = ((-5i64 as u64) << 47) | addr;
        let mut rows = [[u64::MAX; 3]; 48];
        rows[3] = [tab, 0, 0];
        rows[14] = [42, string, 0];
        rows[19] = [tab, string, 0];
        // The address is intentionally invalid: a tombstone is never read.
        rows[47] = [u64::MAX, ((-5i64 as u64) << 47) | 8, 0];
        for color in [0u8, 1, 2, 4, 8, 9, 32] {
            obj[8] = color;
            core::hint::black_box(&obj);
            let plan = unsafe { camp_minor_hash_run(rows.as_ptr().cast(), 48) };
            if color & 3 != 0 {
                assert_eq!(plan, (16u64 << 32) | (1 << 6) | (1 << 28));
            } else {
                assert_eq!(plan, (48u64 << 32) | (1 << 30));
            }
        }
    }
    #[test]
    fn mixed_arrays_keep_gc64_tag_boundaries_in_order() {
        let mut a = [u64::MAX; 197];
        for i in 0..a.len() {
            for tag in [-65536i64, -14, -13, -12, -5, -4, -3, -1, 0, 1, 65535] {
                for low in [0, (1 << 47) - 1] {
                    a[i] = ((tag as u64) << 47) | low;
                    let plan = unsafe { camp_array_run(a.as_ptr(), a.len() as u32) };
                    if (-13..=-5).contains(&tag) && i < 192 {
                        assert_eq!(plan >> 32, ((i / 32 + 1) * 32) as u64);
                        assert_eq!(plan as u32, 1 << (i % 32));
                    } else {
                        assert_eq!(plan, 192u64 << 32);
                    }
                }
            }
            a[i] = u64::MAX;
        }
    }
    #[test]
    fn budget_respects_chain_order_and_skips_tagged_empties() {
        for live in [0u32, 1, 1 << 31, 0xe6e8_aaa1, 0x5555_0001, u32::MAX] {
            let heads: [u32; 32] =
                core::array::from_fn(|i| ((live >> i) & 1) * 0x8000_0000 | ((i & 1) as u32));
            for quota in 1..=16 {
                let plan = unsafe { camp_sweep_plan(heads.as_ptr(), quota) };
                let n = (plan >> 32) as u32;
                let bits = plan as u32;
                assert!((1..=32).contains(&n));
                assert_eq!(bits, live & (u32::MAX >> (32 - n)));
                assert_eq!(bits.count_ones(), quota.min(live.count_ones()));
            }
        }
    }
    #[test]
    fn dirty_blocks_resume_after_dense_island() {
        let mut words = [0u32; 269];
        words[..32].fill(0x8000_0000);
        words[255] = 1;
        words[258] = 7;
        let scan = |off: usize| unsafe {
            camp_dirty_run(words.as_ptr().add(off), (words.len() - off) as u32)
        };
        assert_eq!(scan(0), 32u64 << 32 | u32::MAX as u64);
        assert_eq!(scan(32), 224u64 << 32 | 1 << 31);
        assert_eq!(scan(256), 0);
    }
    #[test]
    fn sparse_hash_keeps_tombstones_and_nonleaf_refs() {
        let mut nodes = [u64::MAX; 48];
        for lane in 0..48 {
            for tag in -16i64..=0 {
                nodes[lane] = ((tag as u64) << 47) | 0x58;
                let mask = unsafe { camp_hash_work(nodes.as_ptr()) };
                let want = if lane % 3 != 2 && (-13..=-5).contains(&tag) {
                    1u32 << (2 * (lane / 3))
                } else {
                    0
                };
                assert_eq!(mask, want);
            }
            nodes[lane] = u64::MAX;
        }
    }
    #[test]
    fn shrinking_budget_and_phase_cap() {
        assert_eq!(camp_gc_batch(320, 100_000, 4, 32), 8);
        assert_eq!(camp_gc_batch(320, 100_000, 4, 4), 4);
        assert_eq!(camp_gc_batch(16000, 40000, 8, 32), 2);
        assert_eq!(camp_gc_batch(0, 100, 32, 32), 1);
        assert_eq!(camp_gc_batch(9000, 8000, 16, 32), 1);
    }
    #[test]
    fn no_tagged_empty_heads() {
        let mut a = [1u32; 16];
        for i in 0..16 {
            a[i] = if i % 2 == 0 { 0 } else { 1 };
            assert_eq!(unsafe { camp_chain_mask(a.as_ptr()) }, 0);
            a[i] |= 1u32 << (i + 1);
            assert_eq!(unsafe { camp_chain_mask(a.as_ptr()) }, 1 << i);
            a[i] &= 1;
        }
    }
}
