//! Lossless, once-per-process in-memory backing for cold resource records.
//! Only the verified loader's private 48-byte arrays are candidates. There
//! is no signal handler, disk I/O, timer, eviction loop, or script access.
//! The kernel write-protects a snapshot and resolves a missing page with
//! UFFDIO_COPY. A restored 64 KiB chunk remains ordinary, writable memory.
//! Linux x86-64 uapi. Only UFFD_USER_MODE_ONLY is requested, never sysctls.
pub(crate) mod shared;
use crate::{
    __errno_location, abort, dlsym, large, log_num, madvise, mmap, pthread_create, pthread_detach,
    P,
};
use core::{
    ffi::{c_char, c_int, c_void},
    mem,
    ptr::{self, null_mut},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::*},
};
const PAGE: usize = 4096;
const BLOCK: usize = large::MIN;
const SLOTS: usize = large::SLOTS;
const MASK: u32 = 1 << 31;
const USER_FAULT_FD: isize = 323;
const USER_MODE_ONLY: i32 = 1;
const CLOEXEC: i32 = 0x80000;
const UFFD_API: u64 = 0xaa;
const API: usize = 0xc018aa3f;
const REGISTER: usize = 0xc020aa00;
const UNREGISTER: usize = 0x8010aa01;
const WAKE: usize = 0x8010aa02;
const COPY: usize = 0xc028aa03;
const WRITEPROTECT: usize = 0xc018aa06;
const MISSING_WP: u64 = 3;
const MADV_DONTNEED: i32 = 4;
const MADV_NOHUGEPAGE: i32 = 15;
const MADV_POPULATE_READ: i32 = 22;
type Encode = unsafe extern "C" fn(P, P, i32, i32) -> i32;
type Decode = unsafe extern "C" fn(P, P, i32, i32) -> i32;
extern "C" {
    fn syscall(num: isize, ...) -> isize;
    fn ioctl(fd: i32, req: usize, ...) -> i32;
    fn prctl(op: i32, ...) -> i32;
    fn read(fd: i32, buf: P, n: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn dlopen(path: *const c_char, flags: i32) -> *mut c_void;
    fn sched_yield() -> i32;
    fn munmap(addr: P, n: usize) -> i32;
    fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32;
}
static mut FD: c_int = -1;
static mut ENCODE: Option<Encode> = None;
static mut DECODE: Option<Decode> = None;
static mut STORE: P = null_mut();
static mut LOADING: bool = false;
// Only the loader appends slots. After seal the bitset is immutable.
// Restoration and release can invalidate entries, so readers still
// recheck each indicated descriptor under the fault lock.
static mut PACKED: [u64; SLOTS / 64] = [0; SLOTS / 64];
// Under the arena lock. Only pending heads, never the interior of a
// large array. Unlike PACKED this set is consumed during construction.
static mut PENDING: [u64; SLOTS / 64] = [0; SLOTS / 64];
static mut PENDING_WORDS: usize = 0;
static mut EXTENTS: [u32; SLOTS] = [0; SLOTS]; // owner only, bit 31 registered, bit 30 mature
#[derive(Clone, Copy)]
struct Entry {
    bytes: u32,
    original: u32,
    image: u32,
}
const EMPTY: Entry = Entry {
    bytes: 0,
    original: 0,
    image: 0,
};
static mut ENTRIES: [Entry; SLOTS] = [EMPTY; SLOTS];
static LOCK: AtomicBool = AtomicBool::new(false);
static INPUT: AtomicUsize = AtomicUsize::new(0);
static SAVED: AtomicUsize = AtomicUsize::new(0);
static RESTORED: AtomicUsize = AtomicUsize::new(0);
static CHECKED: AtomicUsize = AtomicUsize::new(0);
static ATTEMPTED: AtomicBool = AtomicBool::new(false);
#[inline]
fn whole(n: usize) -> usize {
    n & !(PAGE - 1)
}
#[inline]
fn used(n: usize) -> usize {
    whole(n + PAGE - 1)
}
pub(crate) fn stats() -> (usize, usize, usize) {
    (
        INPUT.load(Relaxed) >> 10,
        SAVED.load(Relaxed) >> 10,
        RESTORED.load(Relaxed) >> 10,
    )
}
pub(crate) unsafe fn report() {
    if !ATTEMPTED.load(Relaxed) {
        return;
    }
    let (input, save, back) = stats();
    log_num(
        b"[camp-native] packed verified sizes ",
        CHECKED.load(Relaxed).count_ones() as u64,
    );
    log_num(b"[camp-native] packed source KiB ", input as u64);
    log_num(b"[camp-native] packed net saving KiB ", save as u64);
    log_num(b"[camp-native] restored resource KiB ", back as u64);
}
#[inline]
unsafe fn lock() {
    while LOCK
        .compare_exchange_weak(false, true, Acquire, Relaxed)
        .is_err()
    {
        sched_yield();
    }
}
#[inline]
fn unlock() {
    LOCK.store(false, Release);
}
#[inline]
unsafe fn control<const N: usize>(op: usize, arg: &mut [u64; N]) -> bool {
    loop {
        if ioctl(FD, op, arg.as_mut_ptr()) == 0 {
            return true;
        }
        if *__errno_location() != 4 {
            return false;
        }
    }
}
unsafe fn mapping(n: usize) -> P {
    let p = mmap(null_mut(), n, 3, 0x4022, -1, 0);
    if p as usize == usize::MAX {
        null_mut()
    } else {
        p
    }
}
// A missing facility just leaves the old allocation path active. Do not
// try a privileged mode or change a sandbox or the host's VM policy.
pub(crate) unsafe fn prepare() {
    ATTEMPTED.store(true, Relaxed);
    // Do not issue userfaultfd under a syscall filter (including a container
    // default-deny policy). No privileged attempt or host sysctl changes.
    if prctl(21, 0usize, 0usize, 0usize, 0usize) != 0 {
        return;
    }
    let fd = syscall(USER_FAULT_FD, USER_MODE_ONLY | CLOEXEC) as c_int;
    if fd < 0 {
        return;
    }
    FD = fd;
    let mut api = [UFFD_API, 1, 0]; // require UFFD_FEATURE_PAGEFAULT_FLAG_WP
    if !control(API, &mut api) || api[0] != UFFD_API || api[1] & 1 == 0 || api[2] & 3 != 3 {
        close(fd);
        FD = -1;
        return;
    }
    let lib = dlopen(c"/lib/x86_64-linux-gnu/liblz4.so.1".as_ptr(), 2);
    if !lib.is_null() {
        let encode = dlsym(lib, c"LZ4_compress_default".as_ptr());
        let decode = dlsym(lib, c"LZ4_decompress_safe".as_ptr());
        if !encode.is_null() && !decode.is_null() {
            ENCODE = Some(mem::transmute::<P, Encode>(encode));
            DECODE = Some(mem::transmute::<P, Decode>(decode));
            LOADING = true;
            return;
        }
    }
    close(fd);
    FD = -1;
}
#[inline(always)]
pub(crate) unsafe fn collecting() -> bool {
    LOADING
}
pub(crate) unsafe fn note(i: usize, n: usize) {
    if LOADING {
        RECENT += n;
        if RECENT >= BATCH {
            RECENT = 0;
            let err = __errno_location();
            let saved = *err;
            EARLY += pack_batch(false);
            *err = saved;
        }
        EXTENTS[i] = n as u32;
        PENDING[i >> 6] |= 1u64 << (i & 63);
        PENDING_WORDS = PENDING_WORDS.max((i >> 6) + 1);
    }
}
unsafe fn register(p: P, n: usize) -> bool {
    let mut r = [p as u64, n as u64, MISSING_WP, 0];
    if !control(REGISTER, &mut r) {
        return false;
    }
    if r[3] & 0x4c != 0x4c {
        control(UNREGISTER, &mut [p as u64, n as u64]);
        return false;
    }
    true
}
unsafe fn protect(p: P, n: usize, wp: bool) -> bool {
    control(WRITEPROTECT, &mut [p as u64, n as u64, wp as u64])
}
// Prove the kernel supports a complete cycle before enrolling any game
// buffer. This touches one scratch page and never populates a real object.
unsafe fn supported() -> bool {
    let p = mapping(PAGE * 2);
    if p.is_null() {
        return false;
    }
    ptr::write_bytes(p, 0x5a, PAGE * 2);
    let mut ok = false;
    if register(p, PAGE) {
        ok = protect(p, PAGE, true)
            && madvise(p, PAGE, MADV_DONTNEED) == 0
            && protect(p, PAGE, false)
            && control(COPY, &mut [p as u64, p.add(PAGE) as u64, PAGE as u64, 0, 0]);
        ok &= control(UNREGISTER, &mut [p as u64, PAGE as u64]);
    }
    munmap(p, PAGE * 2);
    ok
}
// A 16x16 byte transpose is its own inverse. SSE2 is part of the
// x86-64 baseline. No AVX dispatch, no speculative reads over the
// last record or the end of the compressed plane.
#[inline(always)]
unsafe fn tile(src: P, ss: usize, dst: P, ds: usize) {
    use core::arch::x86_64::*;
    let mut a = [_mm_setzero_si128(); 16];
    for i in 0..16 {
        a[i] = _mm_loadu_si128(src.add(i * ss).cast());
    }
    // At each stage interleave two groups of 1, 2, 4 then 8 rows.
    // The low/high halves become adjacent output columns.
    macro_rules! merge {
        ($half:expr,$lo:ident,$hi:ident) => {{
            let mut next = [_mm_setzero_si128(); 16];
            for i in 0..(8 / $half) {
                let base = i * 2 * $half;
                for j in 0..$half {
                    let x = a[base + j];
                    let y = a[base + j + $half];
                    next[base + 2 * j] = $lo(x, y);
                    next[base + 2 * j + 1] = $hi(x, y);
                }
            }
            a = next;
        }};
    }
    merge!(1, _mm_unpacklo_epi8, _mm_unpackhi_epi8);
    merge!(2, _mm_unpacklo_epi16, _mm_unpackhi_epi16);
    merge!(4, _mm_unpacklo_epi32, _mm_unpackhi_epi32);
    merge!(8, _mm_unpacklo_epi64, _mm_unpackhi_epi64);
    for i in 0..16 {
        _mm_storeu_si128(dst.add(i * ds).cast(), a[i]);
    }
}

// Keep the 2.6.13 byte stream, block length and compression decisions.
// Walk a bounded 16-record strip and copy the partial suffix verbatim.
#[inline]
unsafe fn transpose<const REVERSE: bool>(src: P, dst: P, n: usize) {
    let count = n / 48;
    let full = count & !15;
    for row in (0..full).step_by(16) {
        for col in [0usize, 16, 32] {
            let a = 48 * row + col;
            let b = col * count + row;
            if REVERSE {
                tile(src.add(b), count, dst.add(a), 48)
            } else {
                tile(src.add(a), 48, dst.add(b), count)
            }
        }
    }
    for col in 0..48 {
        for row in full..count {
            let a = col + row * 48;
            let b = col * count + row;
            if REVERSE {
                dst.add(a).write(src.add(b).read())
            } else {
                dst.add(b).write(src.add(a).read())
            }
        }
    }
    let pos = count * 48;
    ptr::copy_nonoverlapping(src.add(pos), dst.add(pos), n - pos);
}

// Both the worker and rollback path hold LOCK. One fully overwritten
// scratch pair is enough even if multiple game threads are waiting.
// Fault it in at startup. No new stack pages or blanket memset per miss.
#[repr(C, align(4096))]
struct Scratch {
    plane: [u8; BLOCK],
    output: [u8; BLOCK],
}
static mut SCRATCH: Scratch = Scratch {
    plane: [0; BLOCK],
    output: [0; BLOCK],
};

// Before the first discard for each page count, compare an actual
// round-trip of that length, including its unaligned 48-byte suffix.
#[inline(never)]
unsafe fn roundtrip(input: P, n: usize, plane: P, coded: P, k: usize) -> bool {
    let Some(decode) = DECODE else { return false };
    if decode(coded, plane, k as i32, n as i32) != n as i32 {
        return false;
    }
    let mut out = [0u8; BLOCK];
    transpose::<true>(plane, out.as_mut_ptr(), n);
    memcmp(input.cast(), out.as_ptr().cast(), n) == 0
}
// The loader is quiescent at the first world callback. Other threads may
// still read this address during packing. Serialize release and fault
// handling, and let Linux block any concurrent writes during the snapshot.
unsafe fn pack(i: usize, n: usize, shuffle: P, compressed: P, encode: Encode) -> usize {
    let p = large::address(i);
    // No missing faults are allowed while the owner is reading its input.
    if madvise(p, n, MADV_POPULATE_READ) != 0 || !register(p, n) {
        return 0;
    }
    if !protect(p, n, true) {
        control(UNREGISTER, &mut [p as u64, n as u64]);
        return 0;
    }
    let mut total = 0;
    for off in (0..n).step_by(BLOCK) {
        let len = (n - off).min(BLOCK);
        if len <= PAGE {
            continue;
        }
        let at = i + off / BLOCK;
        let src = p.add(off);
        transpose::<false>(src, shuffle, len);
        let k = encode(shuffle, compressed, len as i32, (len - PAGE) as i32);
        if k <= 0 || k as usize > len - PAGE {
            continue;
        }
        let k = k as usize;
        let bit = 1usize << (len / PAGE);
        if CHECKED.load(Relaxed) & bit == 0 {
            if !roundtrip(src, len, shuffle, compressed, k) {
                continue;
            }
            CHECKED.fetch_or(bit, Relaxed);
        }
        let target = STORE.add(at * BLOCK);
        ptr::copy_nonoverlapping(compressed, target, k);
        if madvise(src, len, MADV_DONTNEED) != 0 {
            madvise(target, used(k), MADV_DONTNEED);
            continue;
        }
        ENTRIES[at] = Entry {
            bytes: k as u32,
            original: len as u32,
            image: 0,
        };
        PACKED[at >> 6] |= 1u64 << (at & 63);
        INPUT.fetch_add(len, Relaxed);
        SAVED.fetch_add(len - used(k), Relaxed);
        total += len;
    }
    // WP faults on non-discarded chunks, if any, can now complete.
    if !protect(p, n, false) && total != 0 {
        // No discarded page may be unregistered before it is restored.
        restore_extent(i, n);
        total = 0;
    }
    if total == 0 {
        control(UNREGISTER, &mut [p as u64, n as u64]);
    } else {
        EXTENTS[i] = (n as u32) | MASK;
    }
    total
}
pub(crate) unsafe fn begin() {
    if !LOADING {
        return;
    }
    LOADING = false;
    if !large::enabled() || !supported() {
        close(FD);
        FD = -1;
        return;
    }
    let store = mapping(BLOCK * SLOTS);
    if store.is_null() {
        close(FD);
        FD = -1;
        return;
    }
    // Rounding the compressed payload to 4 KiB is part of the accounting.
    // Never promote a sparse storage slot to a resident huge page.
    if madvise(store, BLOCK * SLOTS, MADV_NOHUGEPAGE) != 0 {
        munmap(store, BLOCK * SLOTS);
        close(FD);
        FD = -1;
        return;
    }
    STORE = store;
    let scratch = ptr::addr_of_mut!(SCRATCH).cast::<u8>();
    for off in (0..2 * BLOCK).step_by(PAGE) {
        scratch.add(off).write_volatile(0);
    }
    let mut th = 0;
    if pthread_create(&mut th, null_mut(), serve, null_mut()) != 0 {
        STORE = null_mut();
        munmap(store, BLOCK * SLOTS);
        close(FD);
        FD = -1;
        return;
    }
    pthread_detach(th);
    LOADING = true;
}
// The owner charges a batch by actual loader bytes, not a timer. Let a
// second full batch finish before packing a candidate. A free or reuse
// clears its maturity bit. At most one pass is attempted on each extent.
// Userfaultfd, byte checks, write protection, and the old exact restore
// path are also used during loading. The source always stays writable.
const MATURE: u32 = 1 << 30;
const BATCH: usize = 32 << 20;
static mut RECENT: usize = 0;
static mut EARLY: u64 = 0;
#[inline(never)]
unsafe fn pack_batch(final_pass: bool) -> u64 {
    let Some(encode) = ENCODE else {
        return 0;
    };
    let mut plane = [0u8; BLOCK];
    let mut scratch = [0u8; BLOCK];
    let mut buffers = 0;
    for w in 0..PENDING_WORDS {
        let mut bits = PENDING[w];
        while bits != 0 {
            let i = (w << 6) + bits.trailing_zeros() as usize;
            bits &= bits - 1;
            PENDING[w] &= !(1u64 << (i & 63));
            let state = EXTENTS[i];
            if state == 0 || state & MASK != 0 {
                continue;
            }
            if !final_pass && state & MATURE == 0 {
                EXTENTS[i] = state | MATURE;
                PENDING[w] |= 1u64 << (i & 63);
                continue;
            }
            EXTENTS[i] = 0;
            let n = (state & !MATURE) as usize;
            if n < large::RESOURCE_MIN || n != large::len(i) || n > large::LIMIT || n % 48 != 0 {
                continue;
            }
            lock();
            // The owner is a dedicated, page-aligned power-of-two extent,
            // never a libc chunk. The final partial page belongs exclusively
            // to this allocation. Rounding cannot reach a neighbouring slot.
            // The public size and the copy length in realloc remain exact.
            if pack(i, used(n), plane.as_mut_ptr(), scratch.as_mut_ptr(), encode) != 0 {
                buffers += 1
            }
            unlock();
        }
    }
    while PENDING_WORDS != 0 && PENDING[PENDING_WORDS - 1] == 0 {
        PENDING_WORDS -= 1;
    }
    buffers
}
pub(crate) unsafe fn finish_packing() {
    if !LOADING {
        return;
    }
    LOADING = false;
    let early = EARLY;
    log_num(
        b"[camp-native] resource arrays packed before finalization ",
        early,
    );
    log_num(
        b"[camp-native] packed before finalization KiB ",
        stats().1 as u64,
    );
    let buffers = early + pack_batch(true);
    log_num(b"[camp-native] packed resource arrays ", buffers);
    report();
}
pub(crate) unsafe fn share() {
    if SAVED.load(Relaxed) != 0 {
        shared::pair()
    }
}
#[inline]
unsafe fn drop_copy(at: usize, e: Entry) {
    ENTRIES[at] = EMPTY;
    let k = used(e.bytes as usize);
    if e.image != 0 {
        shared::release();
    } else {
        madvise(STORE.add(at * BLOCK), k, MADV_DONTNEED);
    }
    SAVED.fetch_sub(e.original as usize - k, Relaxed);
}
// A removed resource needs no decoding. Its old compressed bytes cannot
// outlive the allocation or alias its replacement in the same slot.
pub(crate) unsafe fn forget(i: usize) {
    let meta = EXTENTS[i];
    PENDING[i >> 6] &= !(1u64 << (i & 63));
    EXTENTS[i] = 0;
    if meta & MASK == 0 {
        return;
    }
    lock();
    let n = (meta & !MASK) as usize;
    let p = large::address(i);
    if !control(UNREGISTER, &mut [p as u64, n as u64]) {
        fatal()
    }
    for j in i..i + n.div_ceil(BLOCK) {
        let e = ENTRIES[j];
        if e.bytes > 0 {
            drop_copy(j, e)
        }
    }
    unlock();
}
#[cold]
unsafe fn fatal() -> ! {
    // A broken kernel copy or corrupted compressed buffer must never be
    // replaced by zeros. Fail closed instead of letting a save continue.
    let msg = b"[camp-native] resource restore failed, disable memory mode before restart\n";
    crate::write(2, msg.as_ptr(), msg.len());
    abort()
}
unsafe fn restore_extent(i: usize, n: usize) {
    for at in i..i + n.div_ceil(BLOCK) {
        if ENTRIES[at].bytes != 0 {
            restore(at)
        }
    }
}
#[inline(never)]
unsafe fn restore(at: usize) {
    let e = ENTRIES[at];
    let n = e.original as usize;
    let p = large::address(at);
    let Some(decode) = DECODE else { fatal() };
    let plane = ptr::addr_of_mut!(SCRATCH.plane).cast::<u8>();
    let output = ptr::addr_of_mut!(SCRATCH.output).cast::<u8>();
    if decode(
        if e.image == 0 {
            STORE.add(at * BLOCK)
        } else {
            shared::address(e.image)
        },
        plane,
        e.bytes as i32,
        n as i32,
    ) != n as i32
    {
        fatal()
    }
    transpose::<true>(plane, output, n);
    let mut retries = 0;
    let mut pos = 0;
    while pos < n {
        let mut copy = [
            p.add(pos) as u64,
            output.add(pos) as u64,
            (n - pos) as u64,
            0,
            0,
        ];
        let ok = control(COPY, &mut copy);
        let count = copy[4] as isize;
        if count > 0 && count as usize <= n - pos && count as usize % PAGE == 0 {
            pos += count as usize;
            retries = 0
        } else if !ok && matches!(*__errno_location(), 11 | 12) && retries < 8 {
            retries += 1;
            sched_yield();
        } else if !ok && *__errno_location() == 17 {
            // Do not overwrite a page already populated by the kernel.
            pos += PAGE
        } else {
            fatal()
        }
    }
    // Wake the game before releasing a private compressed mapping or
    // unmapping the last reference. The entry is protected until unlock.
    drop_copy(at, e);
    RESTORED.fetch_add(n, Relaxed);
}
// The fault helper sleeps in read(2). No polling, VM operations,
// allocation, or calls into the game occur on this thread.
unsafe extern "C" fn serve(_: P) -> P {
    let mut msg = [0u64; 4];
    loop {
        let got = read(FD, msg.as_mut_ptr().cast(), 32);
        if got < 0 && matches!(*__errno_location(), 4 | 11) {
            continue;
        }
        if got != 32 || msg[0] & 255 != 0x12 {
            fatal()
        }
        let p = msg[2] as P;
        let Some(i) = large::slot(p) else { fatal() };
        lock();
        if ENTRIES[i].bytes != 0 {
            restore(i)
        } else {
            // A concurrent reader may already have resolved this entire
            // block. Waking a stale waiter never publishes a second copy.
            control(WAKE, &mut [whole(p as usize) as u64, PAGE as u64]);
        }
        unlock();
    }
}
