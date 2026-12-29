//! Standalone two-process smoke check. Not built into the game library.
//! Covers exact matches, a private tail, first write to a missing page,
//! restoration with a non-record-aligned suffix, resize and release.
//! Use an isolated Linux x86-64 guest with the normal Ubuntu glibc and LZ4.
use super::*;
const N: usize = 48 * 5037;
const RUN: usize = 48 * large::MIN;
unsafe fn stamp() -> u64 {
    extern "C" {
        fn clock_gettime(id: i32, result: *mut i64) -> i32;
    }
    let mut t = [0i64; 2];
    if clock_gettime(1, t.as_mut_ptr()) != 0 {
        return 0;
    }
    (t[0] as u64) * 1_000_000_000 + t[1] as u64
}
fn value(i: usize, side: u8) -> u8 {
    ((i / 48) % 73) as u8 ^ (i % 48) as u8 ^ if i >= 2 * large::MIN { side } else { 0 }
}
#[no_mangle]
pub unsafe extern "C" fn main() -> i32 {
    let key = getenv(c"DST_RUST_PEER".as_ptr());
    if key.is_null() {
        return 1;
    }
    let side = key.cast::<u8>().read();
    cold::prepare();
    if !cold::collecting() {
        return 2;
    }
    large::start();
    cold::begin();
    if !cold::collecting() {
        return 3;
    }
    let p = large::reserve(N);
    let q = large::reserve(N);
    if p.is_null() || q.is_null() {
        return 4;
    }
    for i in 0..N {
        p.add(i).write(value(i, side));
        q.add(i).write(value(i, side));
    }
    // Use 48 real missing 64 KiB blocks, including a non-integral last
    // record per block. Only one side is timed while its peer sleeps.
    let rows = large::reserve(RUN);
    if rows.is_null() {
        return 10;
    }
    for i in 0..RUN {
        rows.add(i).write(value(i, 31))
    }
    // An 8..16 KiB owner can be freed and reused before the final pass.
    // Its pending bit must then refer to this allocation, not its predecessor.
    const TINY: usize = 193 * 48;
    let first = large::reserve(TINY + 48);
    if first.is_null() {
        return 14;
    }
    free(first);
    let small = large::reserve(TINY);
    if small.is_null() {
        return 15;
    }
    for i in 0..TINY {
        small.add(i).write(value(i, 12))
    }
    large::seal();
    if side == b'M' {
        extern "C" {
            fn usleep(us: u32) -> i32;
        }
        usleep(450000);
    }
    if cold::stats().1 == 0 {
        return 5;
    }
    if side == b'C' {
        let mut times = [0u64; 48];
        for j in 0..48 {
            let i = ((j * 13) % 48) * large::MIN + 1719;
            let start = stamp();
            let v = rows.add(i).read_volatile();
            let end = stamp();
            if start == 0 || end < start || v != value(i, 31) {
                return 11;
            }
            times[j] = end - start;
        }
        for i in 0..RUN {
            if rows.add(i).read_volatile() != value(i, 31) {
                return 12;
            }
        }
        times.sort_unstable();
        log_num(
            b"[camp-check] first access median ns ",
            (times[23] + times[24]) / 2,
        );
        log_num(b"[camp-check] first access p95 ns ", times[45]);
        log_num(b"[camp-check] first access max ns ", times[47]);
    }
    free(rows);
    if malloc_usable_size(small) != TINY {
        return 16;
    }
    let last = TINY - 1;
    small.add(last).write_volatile(side);
    for i in 0..TINY {
        if small.add(i).read_volatile() != if i == last { side } else { value(i, 12) } {
            return 17;
        }
    }
    free(small);
    // First access on the master is a write to the last owned byte.
    // The cave must see its own value. A resize must preserve N bytes.
    if malloc_usable_size(p) != N || malloc_usable_size(q) != N {
        return 13;
    }
    let at = if side == b'M' { N - 1 } else { 65536 + 8 };
    p.add(at).write_volatile(248);
    for i in 0..N {
        if p.add(i).read_volatile() != if i == at { 248 } else { value(i, side) } {
            return 6;
        }
    }
    let x = realloc(q, N + 256);
    if x.is_null() {
        return 7;
    }
    for i in 0..N {
        if x.add(i).read_volatile() != value(i, side) {
            return 8;
        }
    }
    free(p);
    free(x);
    let extra = if side == b'C' { RUN >> 10 } else { 0 };
    if cold::stats().2 != 2 * (N.div_ceil(4096) * 4) + extra + TINY.div_ceil(4096) * 4 {
        return 9;
    }
    log_num(b"[camp-check] restored KiB ", cold::stats().2 as u64);
    0
}
