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
    reserve: u8,
    parked: u8,
}
const _: () = assert!(core::mem::size_of::<Range>() == 32);

// A disjoint run of entirely free slots. This header occupies the first
// slot, outside the released pages. The VM reuses the span by bumping.
#[repr(C)]
pub struct Run {
    next: *mut Run,
    end: *mut u8,
}
const _: () = assert!(core::mem::size_of::<Run>() == 16);

extern "C" {
    fn camp_discard_pages(start: *mut u8, len: usize) -> i32;
}

// Find the longest contiguous free run in a chunk, skipping zero words
// and joining one-runs across word boundaries. The last word is padded
// with zeros. No access to slot contents or to adjacent chunks.
#[inline]
unsafe fn longest_run(bitmap: *const u64, stride: usize) -> (usize, usize) {
    let (mut best, mut len, mut carry) = (0, 0, 0);
    for i in 0..stride {
        let mut word = *bitmap.add(i);
        let mut off = 0;
        if word & 1 == 0 {
            carry = 0;
        }
        while word != 0 {
            let zeros = word.trailing_zeros() as usize;
            off += zeros;
            word >>= zeros;
            let ones = word.trailing_ones() as usize;
            let count = carry + ones;
            off += ones;
            if count > len {
                best = i * 64 + off - count;
                len = count;
            }
            if off == 64 {
                carry = count;
                break;
            }
            carry = 0;
            word >>= ones;
        }
    }
    (best, len)
}

// Bit range [start, end) clipped to word j, including unaligned edges.
#[inline(always)]
fn span_mask(start: usize, end: usize, j: usize) -> u64 {
    let lo = start.saturating_sub(j * 64);
    let hi = ((j + 1) * 64).saturating_sub(end);
    (u64::MAX << lo) & (u64::MAX >> hi)
}

// Protect every live slot, both boundary pages and the intrusive header.
// Only dedicated, page-aligned Linux reserve chunks are eligible.
#[inline]
unsafe fn park(
    r: &Range,
    bits: *mut u64,
    stride: usize,
    step: usize,
    runs: *mut *mut Run,
    max_slots: usize,
) -> usize {
    let (slot, count) = longest_run(bits, stride);
    let count = count.min(max_slots);
    if count * step < 8192 {
        return 0;
    }
    let offset = r.start - r.chunk as usize + slot * step;
    let end = offset + count * step;
    let lo = (offset + core::mem::size_of::<Run>() + 4095) & !4095;
    let hi = end & !4095;
    if lo + 8192 > hi || hi > 65536 {
        return 0;
    }
    // No failure exits from camp_relink after the first page is dropped.
    // Rebuild solely from scratch bits, never from the old intrusive links.
    if camp_discard_pages(r.chunk.add(lo), hi - lo) != 0 {
        return 0;
    }
    let run = r.chunk.add(offset).cast::<Run>();
    ptr::write(
        run,
        Run {
            next: *runs,
            end: r.chunk.add(end),
        },
    );
    *runs = run;
    for j in (slot >> 6)..=((slot + count - 1) >> 6) {
        *bits.add(j) &= !span_mask(slot, slot + count, j);
    }
    count
}

// One bit per free slot. Verify every range and the entire free list
// before writing a single link. The caller can always use upstream trim
// when scratch is unavailable or a list is only partially indexed.
#[inline(always)]
unsafe fn owner(ranges: *mut Range, n: usize, cached: usize, addr: usize) -> usize {
    let prev = &*ranges.add(cached);
    if addr >= prev.start && addr < prev.end {
        return cached;
    }
    // The previous collection normally left the surviving tail sorted.
    if addr >= prev.end && cached + 1 < n {
        let next = &*ranges.add(cached + 1);
        if addr >= next.start && addr < next.end {
            return cached + 1;
        }
    }
    let (mut lo, mut hi) = if addr < prev.start {
        (0, cached)
    } else {
        (cached + 1, n)
    };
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
/// exclusively owned, disjoint hot and cold lists and n*stride writable
/// u64 words. The VM is stopped at a collection point while they change.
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
    runs: *mut *mut Run,
    parked_slots: *mut u32,
    allowance: *mut u32,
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
        let r = &mut *ranges.add(i);
        if r.start < end
            || r.start != r.chunk as usize + 16
            || r.start & 7 != 0
            || r.end <= r.start
            || r.end - r.start > 65536
            || (r.end - r.start) % step != 0
        {
            return 0;
        }
        r.parked = 0;
        r.seen = 0;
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

    // At most one run per chunk. Account for previously returned pages
    // without faulting them in again. Reject any overlap with hot slots.
    let mut cold = *runs;
    let mut checked = 0usize;
    while !cold.is_null() {
        let start = cold as usize;
        let i = owner(ranges, n, 0, start);
        if i == n {
            return 0;
        }
        let r = &mut *ranges.add(i);
        if r.parked != 0 || r.reserve == 0 || (start - r.start) % step != 0 {
            return 0;
        }
        let end = (*cold).end as usize;
        if end <= start || end > r.end || (end - start) % step != 0 {
            return 0;
        }
        let first = (start - r.start) / step;
        let amount = (end - start) / step;
        for j in (first >> 6)..=((first + amount - 1) >> 6) {
            if *bits.add(i * stride + j) & span_mask(first, first + amount, j) != 0 {
                return 0;
            }
        }
        r.parked = 1;
        r.seen = amount as u32;
        checked += amount;
        cold = (*cold).next;
    }
    if checked != *parked_slots as usize {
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
        let total = r.seen + amount;
        r.seen = amount; // Only hot slots are relinked below.
        r.empty = u8::from(r.bump == 0 && total as usize * step == r.end - r.start);
        if r.empty != 0 {
            empty_count += 1;
            if total >= largest {
                largest = total;
                keep = i;
            }
        }
    }
    if empty_count == n {
        (*ranges.add(keep)).empty = 0;
    }

    // Unlink descriptors before the VM relinquishes an entire chunk.
    let mut link = runs;
    while !(*link).is_null() {
        let item = *link;
        let i = owner(ranges, n, 0, item as usize);
        if (*ranges.add(i)).empty != 0 {
            *link = (*item).next;
            *parked_slots -= (((*item).end as usize - item as usize) / step) as u32;
        } else {
            link = ptr::addr_of_mut!((*item).next);
        }
    }

    // Preserve a hot runway per size class. Small bursts should reuse
    // prefaulted slots before touching a returned page.
    let mut budget = (*allowance).min(16);
    let mut available = 0usize;
    for i in 0..n {
        let r = &*ranges.add(i);
        if r.empty == 0 && r.parked == 0 {
            available += r.seen as usize;
        }
    }
    let mut spare = available.saturating_sub(131072 / step);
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
        if budget != 0
            && spare * step >= 8192
            && r.bump == 0
            && r.parked == 0
            && r.reserve != 0
            && r.chunk as usize & 4095 == 0
            && r.seen as usize * step >= 8192
        {
            let amount = park(r, bits.add(i * stride), stride, step, runs, spare);
            if amount != 0 {
                *parked_slots += amount as u32;
                remain -= amount as u32;
                spare -= amount;
                budget -= 1;
                *allowance -= 1;
            }
        }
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

/// Return the possible references in a mixed 32-slot block in index order.
/// The C side alone dereferences GC pointers and applies the mark barrier.
///
/// # Safety
/// The VM owns 32 consecutive initialized GC64 TValues until return.
#[no_mangle]
pub unsafe extern "C" fn camp_reference_bits(values: *const u64) -> u32 {
    let mut mask = 0u32;
    for block in 0..8 {
        let lanes = has_reference(values.add(block * 4));
        let hits = _mm_movemask_ps(_mm_castsi128_ps(lanes)) as u32;
        mask |= hits << (block * 4);
    }
    mask
}
