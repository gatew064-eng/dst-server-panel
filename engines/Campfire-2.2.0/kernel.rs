//! Native kernels for the Linux x86-64 StarveJIT VM. No runtime, threads,
//! allocations or cached Lua references. Called while the VM owns the heap.
#![no_std]
use core::{arch::x86_64::*, ptr};

#[repr(C)]
pub struct Range {
    start: usize,
    end: usize,
    chunk: *mut u8,
    seen: u32,
    bump: u8,
    empty: u8,
}
const _: () = assert!(core::mem::size_of::<Range>() == 32);

// One bit per free slot. Verify every range and the entire free list
// before writing a single link. The caller can always use upstream trim
// when scratch is unavailable or a list is only partially indexed.
#[inline(always)]
unsafe fn owner(ranges: *mut Range, n: usize, cached: usize, addr: usize) -> usize {
    let prev = &*ranges.add(cached);
    if addr >= prev.start && addr < prev.end {
        return cached;
    }
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if (*ranges.add(mid)).start <= addr {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo > 0 && addr < (*ranges.add(lo - 1)).end {
        lo - 1
    } else {
        n
    }
}

/// # Safety
/// C supplies all sorted, non-overlapping chunks of one size class, an
/// exclusively owned intrusive list, and n*stride writable u64 words.
/// On failure, only temporary scratch is modified.
#[no_mangle]
pub unsafe extern "C" fn camp_relink(
    ranges: *mut Range,
    count: u32,
    size: u32,
    bits: *mut u64,
    words: usize,
    head: *mut *mut u8,
    free: *mut u32,
) -> i32 {
    let n = count as usize;
    let step = size as usize;
    if n < 2 || !(16..=1600).contains(&step) || step % 8 != 0 || bits.is_null() {
        return 0;
    }
    let stride = (65536 / step + 63) / 64;
    if words < n * stride {
        return 0;
    }
    let mut end = 0;
    for i in 0..n {
        let r = &*ranges.add(i);
        if r.start < end
            || r.start & 7 != 0
            || r.end <= r.start
            || r.end - r.start > 65536
            || (r.end - r.start) % step != 0
        {
            return 0;
        }
        end = r.end;
    }
    ptr::write_bytes(bits, 0, n * stride);
    let mut p = *head;
    let mut hint = 0;
    for _ in 0..*free {
        if p.is_null() {
            return 0;
        }
        let addr = p as usize;
        hint = owner(ranges, n, hint, addr);
        if hint == n {
            return 0;
        }
        let dist = addr - (*ranges.add(hint)).start;
        if dist % step != 0 {
            return 0;
        }
        let slot = dist / step;
        let word = bits.add(hint * stride + (slot >> 6));
        let mask = 1u64 << (slot & 63);
        if *word & mask != 0 {
            return 0;
        }
        *word |= mask;
        p = ptr::read(p.cast::<*mut u8>());
    }
    if !p.is_null() {
        return 0;
    }

    // Same warm-chunk rule as upstream. No marking bits, object payload,
    // partially occupied regions or unallocated bump slots are changed.
    let mut empty_count = 0;
    let mut largest = 0;
    let mut keep = 0;
    for i in 0..n {
        let r = &mut *ranges.add(i);
        let mut amount = 0;
        for j in 0..stride {
            amount += (*bits.add(i * stride + j)).count_ones();
        }
        r.seen = amount;
        r.empty = u8::from(r.bump == 0 && amount as usize * step == r.end - r.start);
        if r.empty != 0 {
            empty_count += 1;
            if amount >= largest {
                largest = amount;
                keep = i;
            }
        }
    }
    if empty_count == n {
        (*ranges.add(keep)).empty = 0;
    }

    // Visit set bits in descending address order, prepending each free
    // slot. This also produces the sorted list for the next allocations.
    let mut out = ptr::null_mut::<u8>();
    let mut remain = 0u32;
    for i in (0..n).rev() {
        let r = &*ranges.add(i);
        if r.empty != 0 || r.seen == 0 {
            continue;
        }
        remain += r.seen;
        for j in (0..stride).rev() {
            let mut mask = *bits.add(i * stride + j);
            while mask != 0 {
                let b = 63 - mask.leading_zeros() as usize;
                mask ^= 1u64 << b;
                let address = r.start + (j * 64 + b) * step;
                // Derive each pointer from its owning allocation.
                let slot = r.chunk.add(address - r.chunk as usize);
                ptr::write(slot.cast::<*mut u8>(), out);
                out = slot;
            }
        }
    }
    *head = out;
    *free = remain;
    1
}

// In StarveJIT GC64 a collectable TValue has a signed tag in [-13,-5].
// Inspect the high dwords only. A hit means "use normal traversal here",
// including every white-object check, weak reference rule and GC barrier.
#[inline(always)]
unsafe fn has_reference(values: *const u64) -> __m128i {
    let a = _mm_loadu_si128(values.cast());
    let b = _mm_loadu_si128(values.add(2).cast());
    let hi = _mm_castps_si128(_mm_shuffle_ps::<0xdd>(
        _mm_castsi128_ps(a),
        _mm_castsi128_ps(b),
    ));
    let tags = _mm_srai_epi32::<15>(hi);
    _mm_and_si128(
        _mm_cmpgt_epi32(tags, _mm_set1_epi32(-14)),
        _mm_cmpgt_epi32(_mm_set1_epi32(-4), tags),
    )
}

/// # Safety
/// The VM supplies at least n initialized, consecutive GC64 TValues.
/// No read crosses the logical end of an array. SSE2 is baseline on x86-64.
#[no_mangle]
pub unsafe extern "C" fn camp_plain_prefix(values: *const u64, n: u32) -> u32 {
    let mut i = 0;
    while n - i >= 8 {
        let a = values.add(i as usize);
        let hits = _mm_or_si128(has_reference(a), has_reference(a.add(4)));
        if _mm_movemask_epi8(hits) != 0 {
            break;
        }
        i += 8;
    }
    i
}
