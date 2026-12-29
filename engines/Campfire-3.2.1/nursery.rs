//! Return runs of dead plain GC64 tables directly to the VM's own slabs.
//! Does not mark, trace or choose a GC schedule. No allocation, shared state,
//! Lua calls or references retained across a sweep. See lj_gc.c for ABI checks.

type Raw = *mut u8;

#[repr(C)]
pub struct Bin {
    free: Raw,
    bump: Raw,
    end: Raw,
    count: u32,
    chunks: u32,
}

#[repr(C)]
pub struct Sweep {
    hot: *mut Bin,
    extra: *mut Bin,
    classes: *const u8,
    stop: Raw,
    old_udata: Raw,
    // The VM supplies this as an uninitialized output slot.
    after: core::mem::MaybeUninit<Raw>,
}

impl Sweep {
    #[inline(always)]
    unsafe fn push(&self, p: Raw, words: u32) -> u32 {
        // Direct LIFO push also works for interleaved size classes. Do not
        // spill the previous class and reload its head on every transition.
        let cls = *self.classes.add(words as usize) as usize;
        let base = if cls < 25 {
            self.hot
        } else {
            self.extra.wrapping_sub(25)
        };
        let bin = base.wrapping_add(cls);
        p.cast::<Raw>().write((*bin).free);
        (*bin).free = p;
        (*bin).count = (*bin).count.wrapping_add(1);
        words * 8
    }

    // Keep side blocks and reserved hash storage out of the common loop.
    // The entire layout must be accepted before the first freelist write.
    #[inline(never)]
    unsafe fn other(&self, p: Raw, colo: u32) -> u32 {
        let mut bytes = 0;
        let asize = p.add(48).cast::<u32>().read();
        let mask = p.add(52).cast::<u32>().read();
        if mask > 63 || !(mask + 1).is_power_of_two() || asize > 200 {
            return 0;
        }
        let a = p.add(16).cast::<Raw>().read();
        let h = p.add(40).cast::<Raw>().read();
        let inline = p.add(64);
        let (base, separate_array, separate_hash) = if colo <= 31 {
            if colo != 0 && (asize > colo || a != inline) {
                return 0;
            }
            (8 + colo, colo == 0 && asize != 0, mask != 0)
        } else if (0x41..=0x46).contains(&colo) {
            // Capacity may exceed hmask when TNEW reserved a hash part.
            let cap = 1u32 << (colo & 7);
            if mask >= cap || (mask != 0 && h != inline) {
                return 0;
            }
            (8 + 3 * cap, asize != 0, false)
        } else {
            return 0;
        };
        // Validate the entire object before modifying even one free list.
        if (separate_array && (a.is_null() || a == p || a == inline))
            || (separate_hash && (h.is_null() || h == p || h == inline || h == a))
        {
            return 0;
        }
        if separate_hash {
            bytes += self.push(h, 3 * (mask + 1));
        }
        if separate_array {
            bytes += self.push(a, asize);
        }
        bytes + self.push(p, base)
    }
}

/// # Safety
/// The VM exclusively owns this list and the two slab arrays. Only a regular
/// sweep may call here. Boundaries are checked before reading any object.
/// Return the consumed object count in the high word and logical bytes in
/// the low word. The first ineligible object remains for the normal VM sweep.
#[no_mangle]
pub unsafe extern "C" fn camp_recycle_tables(
    ctx: *mut Sweep,
    mut p: Raw,
    limit: u32,
    white: u32,
) -> u64 {
    let ctx = &mut *ctx;
    let mut bytes = 0u32;
    let mut n = 0;
    while n < limit.min(64) && !p.is_null() && p != ctx.stop && p != ctx.old_udata {
        let next = p.cast::<Raw>().read();
        #[cfg(target_arch = "x86_64")]
        if !next.is_null() && next != ctx.stop && next != ctx.old_udata {
            core::arch::x86_64::_mm_prefetch(next.cast(), core::arch::x86_64::_MM_HINT_T0);
        }
        // The first two bytes are common to all GC types. No table field
        // may be read before checking the tag. Only *pure* white is valid.
        let tag = p.add(8).cast::<u16>().read() as u32;
        if !((11 << 8 | 1)..=(11 << 8 | 2)).contains(&tag) || (tag & white) == 0 {
            break;
        }
        let colo = *p.add(11) as u32;
        if (*p.add(15) & 0x48) != 0
            || !p.add(32).cast::<Raw>().read().is_null()
            || p.add(56).cast::<u32>().read() >> 31 != 0
        {
            break;
        }
        // GC64 x86-64: the high word is hmask. One comparison proves
        // both zero hash size and an array fitting the inline capacity.
        let sizes = p.add(48).cast::<u64>().read();
        if colo <= 31
            && sizes <= colo as u64
            && (colo == 0 || p.add(16).cast::<Raw>().read() == p.add(64))
        {
            bytes += ctx.push(p, 8 + colo);
        } else {
            let b = ctx.other(p, colo);
            if b == 0 {
                break;
            }
            bytes += b;
        }
        n += 1;
        p = next;
    }
    ctx.after.write(p);
    ((n as u64) << 32) | bytes as u64
}

#[repr(C)]
pub struct Chunk {
    next: *mut Chunk,
    size: u32,
    slots: u32,
}

/// A full collection can drain a whole size class, including its initial
/// allocator-owned block. Count chunks, not free-list links. Keep the
/// smallest native chunk for fast reuse. Shared pages go back to their owner.
///
/// # Safety
/// The VM has no parked runs in this bin. Counts are maintained by the
/// existing allocator. No pointers are detached or written on rejection.
#[no_mangle]
pub unsafe extern "C" fn camp_drained_bin(
    bin: *const Bin,
    mut list: *mut Chunk,
    stride: u32,
    warm: u32,
    keep: *mut *mut Chunk,
) -> u32 {
    let b = &*bin;
    if b.chunks == 0 || stride == 0 || b.count == 0 || b.free.is_null() {
        return 0;
    }
    let start = b.bump as usize;
    let end = b.end as usize;
    if end < start || (end - start) % stride as usize != 0 {
        return 0;
    }
    let mut tail = start < end;
    let mut slots = b.count as usize + (end - start) / stride as usize;
    let mut best = core::ptr::null_mut();
    let mut rank = u64::MAX;
    for _ in 0..b.chunks {
        if list.is_null() {
            return 0;
        }
        let ch = &*list;
        if ch.slots == 0 || ch.slots as usize > slots {
            return 0;
        }
        slots -= ch.slots as usize;
        let lo = list.add(1) as usize;
        if tail && start >= lo && end == lo + ch.slots as usize * stride as usize {
            tail = false;
        }
        let native = ch.size & 0x8000_0000 == 0;
        if native || (warm != 0 && ch.size & 0x4000_0000 == 0) {
            let cost = (u64::from(!native) << 32) | ch.slots as u64;
            if cost < rank {
                best = list;
                rank = cost;
            }
        }
        list = ch.next;
    }
    if slots != 0 || tail || !list.is_null() {
        return 0;
    }
    keep.write(best);
    1
}

/// Full GC, in 64 KiB blocks. Low byte: minimum for ordinary idle
/// traffic. Second byte: temporary target if two consecutive collections
/// both returned an actively borrowed set. Third byte: demand sample for
/// the next collection. Idle refill decays both the sample and the target.
/// No object retention, allocation hooks or additional page discard calls.
#[no_mangle]
pub extern "C" fn camp_reserve_plan(
    total: u32,
    ready: u32,
    cold: u32,
    issued: u32,
    returned: u32,
    recent: u32,
    slot_credit: u32,
) -> u32 {
    // Credit half the reusable bytes per class, up to four reserve
    // blocks. A single sparse class cannot absorb the whole pool.
    let upper = 32u32.saturating_sub(slot_credit >> 17).max(8);
    let Some(owned) = total.checked_sub(ready).and_then(|n| n.checked_sub(cold)) else {
        return upper;
    };
    let footprint = 8 + (owned.saturating_add(63) >> 6);
    let demand = 8 + issued.saturating_sub(returned).min(12) * 2;
    let floor = footprint.max(demand).min(upper);
    // Never retain extra pages because of a single world-load burst.
    // Protect up to one in four recycled blocks for recurrent traffic.
    let sample = issued.min(returned).min(96);
    let target = (8 + sample.min(recent) / 4).min(upper);
    floor | (target << 8) | (sample << 16)
}

/// Eligible hashless arrays, including index zero. The tail of each
/// stride comes from the VM's real size classes, not hardcoded lengths.
/// This runs once per state and does not change any JIT class number.
///
/// # Safety
/// The VM supplies an allocation map covering at least 39 words and the
/// corresponding immutable array of physical slot sizes.
#[no_mangle]
pub unsafe extern "C" fn camp_inline_widths(bins: *const u8, sizes: *const u16) -> u32 {
    let stride = |words: usize| *sizes.add(*bins.add(words) as usize) as usize;
    let mut mask = 0u32;
    for width in 1..32 {
        if stride(8 + width) <= 64 + stride(width) {
            mask |= 1u32 << width;
        }
    }
    mask
}

// Keep idle page maintenance off the paths that allocate or mark a Lua
// object. A fall in the count indicates reuse; rechecking the same or a
// smaller list cannot be justified by freed bytes alone. The caller tracks
// the low-water mark so the next real increase is measured from there.
// 1 = verified bitmap walk within a fixed stack buffer.
// 2 = counts-only check for a completely drained, small group of chunks.
#[no_mangle]
pub extern "C" fn camp_idle_bin(chunks: u32, slots: u32, prior: u32, stride: u32) -> u32 {
    if chunks == 0 || chunks > 128 || slots == 0 || !(16..=1600).contains(&stride) {
        return 0;
    }
    if prior != 0 && u64::from(slots.saturating_sub(prior)) * u64::from(stride) < 4096 {
        return 0;
    }
    let bytes = u64::from(slots) * u64::from(stride);
    let threshold = if chunks <= 4 {
        20480
    } else if chunks <= 16 {
        36864
    } else if chunks <= 64 || stride >= 192 {
        73728
    } else {
        139264
    };
    if bytes < threshold {
        return 0;
    }
    let words = (65536 / stride).div_ceil(64) * chunks;
    if words <= 1024 && slots <= 4096 {
        1
    } else if chunks <= 16 {
        2
    } else {
        0
    }
}
