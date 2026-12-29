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

/// One bit per TValue for 16 normal GC64 hash nodes (value,key,link).
/// Collapse each pair onto its even bit. Empty and all-scalar nodes need
/// neither a barrier nor tombstone handling. Deleted collectable keys
/// MUST remain in the mask. The C marker retains all color decisions.
///
/// # Safety
/// p points to 16 initialized 24-byte nodes. Never load field 3 (link).
#[no_mangle]
pub unsafe extern "C" fn camp_hash_work(p: *const u64) -> u32 {
    let mut bits = 0;
    for j in 0..8 {
        let pair = p.add(j * 6);
        let a = _mm_loadu_si128(pair.cast());
        let b = _mm_loadu_si128(pair.add(3).cast());
        let high = _mm_shuffle_ps::<0xdd>(_mm_castsi128_ps(a), _mm_castsi128_ps(b));
        let tags = _mm_srai_epi32::<15>(_mm_castps_si128(high));
        let refs = _mm_and_si128(
            _mm_cmpgt_epi32(tags, _mm_set1_epi32(-14)),
            _mm_cmpgt_epi32(_mm_set1_epi32(-4), tags),
        );
        bits |= (_mm_movemask_ps(_mm_castsi128_ps(refs)) as u32) << (4 * j);
    }
    (bits | (bits >> 1)) & 0x5555_5555
}

#[cfg(test)]
mod tests {
    use super::*;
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
