//! Separate arena for the verified resource arrays. Only the loader allocates.
//! A free on any thread is serialized with the short-lived owner pass. The
//! restore thread takes only the inner fault lock, never this allocator lock.
use super::{cold, madvise, mmap, null_mut, P};
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::*};
const SHIFT: usize = 16;
pub const MIN: usize = 1 << SHIFT;
pub const RESOURCE_MIN: usize = 8 << 10;
// Small eligible arrays have their own addressable pages, just like the
// larger arrays. Bound the extra VMAs and reserve room for large resources.
const SMALL_END: usize = 16 << 10;
const SMALL_LIMIT: usize = 2048;
static mut SMALL_LIVE: usize = 0;
pub const LIMIT: usize = 32 << 20;
const VIRTUAL: usize = 4usize << 30;
pub const SLOTS: usize = VIRTUAL >> SHIFT;
static REGION: AtomicPtr<u8> = AtomicPtr::new(null_mut());
static LENGTH: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
static mut FRONT: usize = 0;
static mut FREE: [u32; 10] = [0; 10];
static mut NEXT: [u32; SLOTS] = [0; SLOTS];
static BUSY: AtomicBool = AtomicBool::new(false);
extern "C" {
    fn sched_yield() -> i32;
    fn munmap(p: P, n: usize) -> i32;
}
unsafe fn enter() {
    while BUSY
        .compare_exchange_weak(false, true, Acquire, Relaxed)
        .is_err()
    {
        sched_yield();
    }
}
unsafe fn leave() {
    BUSY.store(false, Release)
}
pub unsafe fn start() {
    // MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE. Never overwrite existing
    // mappings. The helper needs 4 KiB granularity, including during teardown.
    let p = mmap(null_mut(), VIRTUAL, 3, 0x4022, -1, 0);
    if p as usize == usize::MAX || p.is_null() {
        return;
    }
    if madvise(p, VIRTUAL, 15) != 0 {
        munmap(p, VIRTUAL);
        return;
    }
    REGION.store(p, Release);
}
pub fn enabled() -> bool {
    !REGION.load(Acquire).is_null()
}
#[inline]
pub fn slot(p: P) -> Option<usize> {
    let b = REGION.load(Acquire);
    let d = (p as usize).wrapping_sub(b as usize);
    if d < VIRTUAL && !b.is_null() {
        Some(d >> SHIFT)
    } else {
        None
    }
}
pub unsafe fn address(i: usize) -> P {
    REGION.load(Relaxed).add(i << SHIFT)
}
pub unsafe fn len(i: usize) -> usize {
    LENGTH[i].load(Acquire) as usize
}
fn class(n: usize) -> usize {
    n.max(MIN).next_power_of_two().trailing_zeros() as usize - SHIFT
}
pub unsafe fn reserve(n: usize) -> P {
    enter();
    if n < SMALL_END && (SMALL_LIVE >= SMALL_LIMIT || FRONT >= SLOTS * 3 / 4) {
        leave();
        return null_mut();
    }
    let c = class(n);
    let i = if FREE[c] != 0 {
        let i = FREE[c] as usize - 1;
        FREE[c] = NEXT[i];
        i
    } else {
        let i = FRONT;
        if i + (1 << c) > SLOTS {
            leave();
            return null_mut();
        }
        FRONT += 1 << c;
        i
    };
    if n < SMALL_END {
        SMALL_LIVE += 1;
    }
    LENGTH[i].store(n as u32, Release);
    cold::note(i, n);
    leave();
    address(i)
}
pub unsafe fn release(p: P, i: usize) {
    enter();
    let n = len(i);
    if n < SMALL_END {
        SMALL_LIVE -= 1;
    }
    cold::forget(i);
    LENGTH[i].store(0, Release);
    let c = class(n);
    if madvise(p, MIN << c, 4) == 0 {
        NEXT[i] = FREE[c];
        FREE[c] = i as u32 + 1;
    }
    leave();
}
pub unsafe fn seal() {
    enter();
    cold::finish_packing();
    leave();
    // Pairing can poll a local socket or create a thread. Do this after
    // leaving the allocator lock. Each entry has its own fault protection.
    cold::share();
}
