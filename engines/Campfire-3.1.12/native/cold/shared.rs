//! An optional compact, read-only backing for already compressed resources.
//! Never accept a record on an offset, order or fingerprint alone. A full
//! byte comparison under the fault lock is required before a local page
//! is released. No script, game object or writable page crosses processes.
mod channel;
use super::{
    lock, madvise, memcmp, mmap, munmap, unlock, used, BLOCK, ENTRIES, MADV_DONTNEED, SLOTS, STORE,
};
use crate::{log_num, P};
use channel::{Channel, File};
use core::{
    ptr::null_mut,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

const MAGIC: [u8; 8] = *b"CAMP2631";
const MAX_SIZE: usize = 256 << 20;
const BUCKETS: usize = 1 << 16;
const SEALS: i32 = 1 | 2 | 4 | 8; // seal additions, shrink, grow and all writes
const F_ADD_SEALS: i32 = 1033;
const F_GET_SEALS: i32 = 1034;
#[repr(C)]
struct IoSlice {
    base: *const u8,
    len: usize,
}

// The sealed snapshot of candidate bits can only have false positives:
// concurrent faults may remove an entry. Never read ENTRIES without LOCK.
unsafe fn candidates() -> impl Iterator<Item = usize> {
    (0..SLOTS / 64).flat_map(|word| {
        let mut mask = super::PACKED[word];
        core::iter::from_fn(move || {
            if mask == 0 {
                return None;
            }
            let bit = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            Some((word << 6) + bit)
        })
    })
}
extern "C" {
    fn pwritev(fd: i32, iov: *const IoSlice, count: i32, off: i64) -> isize;
    fn memfd_create(name: *const i8, mode: u32) -> i32;
    fn fcntl(fd: i32, action: i32, ...) -> i32;
    fn lseek(fd: i32, n: i64, how: i32) -> i64;
    fn pwrite(fd: i32, data: *const u8, len: usize, off: i64) -> isize;
}
static mut BASE: P = null_mut();
static mut COUNT: usize = 0;
static BYTES: AtomicUsize = AtomicUsize::new(0);
static ROLES: AtomicUsize = AtomicUsize::new(0);
static RELEASED: AtomicUsize = AtomicUsize::new(0);
static PAYLOAD: AtomicUsize = AtomicUsize::new(0);
static RECORDS: AtomicUsize = AtomicUsize::new(0);

// Accessed only while holding the same lock as the entry being restored.
pub(super) unsafe fn address(offset: u32) -> P {
    BASE.add(offset as usize)
}
pub(super) unsafe fn release() {
    COUNT -= 1;
    if COUNT == 0 {
        munmap(BASE, BYTES.swap(0, Relaxed));
        BASE = null_mut();
    }
}

unsafe fn make() -> Option<File> {
    let raw = memfd_create(c"campfire-resources".as_ptr(), 3);
    if raw < 0 {
        return None;
    }
    let f = File(raw);
    if pwrite(raw, MAGIC.as_ptr(), 8, 0) != 8 {
        return None;
    }
    // Repeated animation runs may be identical within one world too.
    // This transient index contains only slot numbers. Entries can disappear
    // under a read fault, so always recheck the live copy under the lock.
    let mut first = [0u32; BUCKETS];
    let mut dedup = 0usize;
    let mut pos = 8usize;
    for i in candidates() {
        // Only the owner adds records. Restoring a resource can remove
        // one concurrently, so take the lock before reading its descriptor.
        lock();
        let e = ENTRIES[i];
        let n = e.bytes as usize;
        if n == 0 {
            unlock();
            continue;
        }
        if pos + 8 + n > MAX_SIZE {
            unlock();
            continue; // keep any excess private in compressed form
        }
        let local = STORE.add(i * BLOCK);
        let h = hint(local, n);
        let prev = first[h] as usize;
        if prev != 0 {
            let k = prev - 1;
            let prior = ENTRIES[k];
            if prior.bytes == e.bytes
                && prior.original == e.original
                && memcmp(local.cast(), STORE.add(k * BLOCK).cast(), n) == 0
            {
                dedup += n;
                unlock();
                continue;
            }
        }
        first[h] = (i + 1) as u32;
        let head = [e.bytes, e.original];
        // A single write per entry, with no second payload buffer.
        // On a short write the unsealed file is abandoned, preserving
        // the existing private copy and its fault handler.
        let vec = [
            IoSlice {
                base: head.as_ptr().cast(),
                len: 8,
            },
            IoSlice {
                base: local,
                len: n,
            },
        ];
        let ok = pwritev(raw, vec.as_ptr(), 2, pos as i64) == (8 + n) as isize;
        unlock();
        if !ok {
            return None;
        }
        pos += 8 + n;
    }
    if pos <= 8 || fcntl(raw, F_ADD_SEALS, SEALS) != 0 {
        return None;
    }
    log_num(
        b"[camp-native] duplicate payload KiB ",
        (dedup >> 10) as u64,
    );
    Some(f)
}

// An inexpensive hint for the bounded, temporary open-addressing index.
// Hash collisions can only cause extra comparisons or a private fallback.
unsafe fn hint(p: P, n: usize) -> usize {
    let mut h = n as u64;
    if n >= 8 {
        for at in [0, (n - 8) / 3, (n - 8) * 2 / 3, n - 8] {
            h = (h ^ p.add(at).cast::<u64>().read_unaligned()).wrapping_mul(0x9e3779b97f4a7c15);
        }
    }
    (h >> 48) as usize
}
unsafe fn fields(p: P) -> (usize, usize) {
    (
        p.cast::<u32>().read_unaligned() as usize,
        p.add(4).cast::<u32>().read_unaligned() as usize,
    )
}
unsafe fn index(area: P, len: usize, table: *mut u32) -> bool {
    if area.cast::<[u8; 8]>().read() != MAGIC {
        return false;
    }
    let mut pos = 8;
    let mut rows = 0;
    while pos < len {
        if len - pos < 8 || rows >= SLOTS {
            return false;
        }
        let p = area.add(pos);
        let (n, raw) = fields(p);
        if n == 0 || raw > BLOCK || raw % 4096 != 0 || n + 4096 > raw || len - pos - 8 < n {
            return false;
        }
        let k = hint(p.add(8), n);
        for j in 0..64 {
            let cell = table.add((k + j) & (BUCKETS - 1));
            if cell.read() == 0 {
                cell.write(pos as u32);
                break;
            }
        }
        pos += 8 + n;
        rows += 1;
    }
    rows > 0
}
unsafe fn matching(area: P, table: *const u32, local: P, n: usize, raw: usize) -> u32 {
    let k = hint(local, n);
    for j in 0..64 {
        let offset = table.add((k + j) & (BUCKETS - 1)).read();
        if offset == 0 {
            break;
        }
        let p = area.add(offset as usize);
        if fields(p) == (n, raw) && memcmp(p.add(8).cast(), local.cast(), n) == 0 {
            return offset + 8;
        }
    }
    0
}

unsafe fn use_image(f: &File, role: usize) -> bool {
    // Query the size only after immutable backing has been proven.
    let seals = fcntl(f.0, F_GET_SEALS);
    if seals < 0 || seals & SEALS != SEALS {
        return false;
    }
    let len = lseek(f.0, 0, 2) as usize;
    if !(17..=MAX_SIZE).contains(&len) {
        return false;
    }
    let area = mmap(null_mut(), len, 1, 1, f.0, 0); // PROT_READ | MAP_SHARED
    if area.is_null() || area as usize == usize::MAX {
        return false;
    }
    let scratch = super::mapping(BUCKETS * 4);
    if scratch.is_null() {
        munmap(area, len);
        return false;
    }
    let table = scratch.cast::<u32>();
    let mut rows = 0;
    let mut freed = 0;
    let mut content = 0;
    if index(area, len, table) {
        // One retained reference keeps the image live during adoption,
        // even if a simultaneous page fault immediately restores a row.
        lock();
        BASE = area;
        COUNT = 1;
        BYTES.store(len, Relaxed);
        unlock();
        for i in candidates() {
            lock();
            let e = ENTRIES[i];
            if e.bytes != 0 {
                let n = e.bytes as usize;
                let local = STORE.add(i * BLOCK);
                let offset = matching(area, table, local, n, e.original as usize);
                if offset != 0 && madvise(local, used(n), MADV_DONTNEED) == 0 {
                    ENTRIES[i].image = offset;
                    COUNT += 1;
                    rows += 1;
                    freed += used(n);
                    content += n;
                }
            }
            unlock();
        }
        lock();
        release();
        unlock();
    } else {
        munmap(area, len);
    }
    munmap(scratch, BUCKETS * 4);
    if rows == 0 {
        return false;
    }
    ROLES.store(role, Relaxed);
    RECORDS.store(rows, Relaxed);
    RELEASED.store(freed, Relaxed);
    PAYLOAD.store(content, Relaxed);
    log_num(b"[camp-native] resource archive role ", role as u64);
    log_num(
        b"[camp-native] resource archive size KiB ",
        (len >> 10) as u64,
    );
    log_num(
        b"[camp-native] resource archive exact records ",
        rows as u64,
    );
    log_num(
        b"[camp-native] resource archive matched KiB ",
        (content >> 10) as u64,
    );
    log_num(
        b"[camp-native] resource archive replaced KiB ",
        (freed >> 10) as u64,
    );
    true
}
pub(super) unsafe fn pair() {
    let Some(peer) = Channel::local() else { return };
    if let Some(f) = peer.fetch() {
        use_image(&f, 2);
        return;
    }
    let Some(f) = make() else { return };
    // The first fully sealed image wins. If both shards finished almost
    // together, the loser can use the winner's image immediately.
    if let Some(listener) = peer.listen() {
        let send_fd = fcntl(f.0, 1030, 3); // F_DUPFD_CLOEXEC
        if send_fd < 0 || !peer.offer(listener, File(send_fd)) {
            log_num(b"[camp-native] local resource archive only ", 1);
        }
        use_image(&f, 1);
    } else {
        drop(f);
        if let Some(other) = peer.fetch() {
            use_image(&other, 2);
        }
    }
}
