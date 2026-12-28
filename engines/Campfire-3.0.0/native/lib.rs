//! Campfire 3.0 native resource pool. Linux x86-64 / glibc only.
//! Optional companion, separate from the VM and the original loader.
//! Only the verified resource allocator is routed here. All other allocations
//! use the normal glibc heap, including every Lua allocation.
#![no_std]
#![allow(clippy::missing_safety_doc)]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { abort() }
}
core::arch::global_asm!(
    ".text",
    ".global rust_eh_personality",
    ".hidden rust_eh_personality",
    ".type rust_eh_personality,@function",
    "rust_eh_personality:",
    "ud2"
);
mod cold;
mod large;
use core::{
    ffi::{c_char, c_int, c_void},
    ptr::{self, null_mut},
    sync::atomic::{AtomicPtr, AtomicUsize, Ordering::*},
};
type P = *mut u8;
type SizeFn = unsafe extern "C" fn(P) -> usize;
extern "C" {
    fn __libc_malloc(n: usize) -> P;
    fn __libc_realloc(p: P, n: usize) -> P;
    fn __libc_free(p: P);
    fn __errno_location() -> *mut c_int;
    fn pthread_self() -> usize;
    fn getauxval(key: usize) -> usize;
    fn mmap(addr: P, len: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> P;
    fn madvise(addr: P, len: usize, advice: c_int) -> c_int;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> P;
    fn getenv(key: *const c_char) -> *const c_char;
    fn write(fd: c_int, buf: *const u8, n: usize) -> isize;
    fn abort() -> !;
    fn pthread_create(t: *mut usize, attr: P, f: unsafe extern "C" fn(P) -> P, arg: P) -> c_int;
    fn pthread_detach(t: usize) -> c_int;
}
unsafe fn log_num(label: &[u8], mut n: u64) {
    let mut buf = [0u8; 96];
    let mut i = buf.len() - 1;
    buf[i] = b'\n';
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    i -= label.len();
    ptr::copy_nonoverlapping(label.as_ptr(), buf.as_mut_ptr().add(i), label.len());
    write(2, buf.as_ptr().add(i), buf.len() - i);
}
static SYSTEM_SIZE: AtomicPtr<u8> = AtomicPtr::new(null_mut());
static OWNER: AtomicUsize = AtomicUsize::new(0);
static IMAGE: AtomicUsize = AtomicUsize::new(0);
static FAST_SITE: AtomicUsize = AtomicUsize::new(0);

// Upstream 1.2.12 Linux Opt 75D-2 replaces operator new's KleiMalloc
// wrapper. Keep that CPU shortcut. Only use the exact call site in the
// supervisor-verified loader plus its immediate resource-array caller.
// No instructions in the game or the loader are changed.
#[repr(C)]
struct DlInfo {
    name: *const c_char,
    base: P,
    sym: *const c_char,
    addr: P,
}
unsafe fn loader_site() -> usize {
    extern "C" {
        fn dladdr(p: P, info: *mut DlInfo) -> i32;
    }
    let p = dlsym(null_mut(), c"sj_dst_opt_linux_init".as_ptr());
    let mut info: DlInfo = core::mem::zeroed();
    if p.is_null() || dladdr(p, &mut info) == 0 || info.base.is_null() {
        return 0;
    }
    info.base as usize + 0xe14a6
}

#[inline]
unsafe fn is_resource(stack: *const usize, image: usize) -> bool {
    let site = stack.read();
    // sj_op_new_fast_r34 saves 24 bytes, or the unaccelerated path
    // saves 40 in KleiMalloc plus another 24 in operator new.
    if site == FAST_SITE.load(Relaxed) && site != 0 {
        return stack.add(4).read() == image + 0x1f2640;
    }
    site == image + 0x32b3b8
        && stack.add(6).read() == image + 0x32b714
        && stack.add(10).read() == image + 0x1f2640
}

// The service checks the full file hash. Also verify the in-memory GNU build
// identity before consulting the three allocator return sites (768999).
unsafe fn verified() -> Option<usize> {
    let ph = getauxval(3);
    if ph < 4096 || ph & 4095 != 64 || getauxval(4) != 56 || !(1..=64).contains(&getauxval(5)) {
        return None;
    }
    let image = ph - 64;
    let build = [
        0x4a, 0x44, 0x44, 0x0e, 0xb7, 0xf9, 0x82, 0x02, 0x2a, 0x0c, 0xa4, 0x03, 0x52, 0x42, 0x7f,
        0x74, 0xff, 0x44, 0x2e, 0xa2,
    ];
    if (image as *const u8)
        .add(0x3a0)
        .cast::<[u8; 20]>()
        .read_unaligned()
        != build
    {
        return None;
    }
    Some(image)
}
#[used]
#[link_section = ".init_array"]
static INIT: unsafe extern "C" fn() = init;
unsafe extern "C" fn init() {
    let size = dlsym(usize::MAX as *mut _, c"malloc_usable_size".as_ptr());
    SYSTEM_SIZE.store(size, Release);
    let mode = getenv(c"DST_RUST_NATIVE".as_ptr());
    if size.is_null() || mode.is_null() || mode.read() != b'1' as c_char || mode.add(1).read() != 0
    {
        return;
    }
    let Some(image) = verified() else {
        log_num(b"[camp-native] unsupported build ", 1);
        return;
    };
    let err = __errno_location();
    let saved = *err;
    cold::prepare();
    if cold::collecting() {
        large::start();
        cold::begin();
        if cold::collecting() {
            FAST_SITE.store(loader_site(), Relaxed);
            OWNER.store(pthread_self(), Relaxed);
            IMAGE.store(image, Release);
        }
    }
    log_num(b"[camp-native] enabled ", cold::collecting() as u64);
    *err = saved;
}

// Keep the original SysV stack only for this call. In particular no arbitrary
// stack traversal, retained addresses, or scanning of game data.
#[unsafe(naked)]
#[no_mangle]
pub unsafe extern "C" fn malloc(_n: usize) -> P {
    core::arch::naked_asm!("endbr64","cmp rdi, 16384","jae 2f","jmp __libc_malloc@PLT","2:","mov rsi, rsp","jmp {}",sym reserve)
}
unsafe extern "C" fn reserve(n: usize, stack: *const usize) -> P {
    let image = IMAGE.load(Acquire);
    if image != 0
        && n >= large::RESOURCE_MIN
        && n <= large::LIMIT
        && n % 48 == 0
        && is_resource(stack, image)
        && pthread_self() == OWNER.load(Relaxed)
    {
        let p = large::reserve(n);
        if !p.is_null() {
            if LOADED == 0 {
                log_num(b"[camp-native] first loader bytes ", n as u64)
            }
            LOADED += n;
            return p;
        }
    }
    __libc_malloc(n)
}
#[no_mangle]
pub unsafe extern "C" fn free(p: P) {
    if let Some(i) = large::slot(p) {
        let err = __errno_location();
        let saved = *err;
        large::release(p, i);
        *err = saved;
    } else {
        __libc_free(p)
    }
}
#[no_mangle]
pub unsafe extern "C" fn realloc(p: P, n: usize) -> P {
    let Some(i) = large::slot(p) else {
        return __libc_realloc(p, n);
    };
    if n == 0 {
        free(p);
        return null_mut();
    }
    let q = __libc_malloc(n);
    if !q.is_null() {
        ptr::copy_nonoverlapping(p, q, large::len(i).min(n));
        free(p);
    }
    q
}
#[no_mangle]
pub unsafe extern "C" fn reallocarray(p: P, n: usize, width: usize) -> P {
    if let Some(total) = n.checked_mul(width) {
        realloc(p, total)
    } else {
        *__errno_location() = 12;
        null_mut()
    }
}
#[no_mangle]
pub unsafe extern "C" fn malloc_usable_size(p: P) -> usize {
    if let Some(i) = large::slot(p) {
        return large::len(i);
    }
    let f = SYSTEM_SIZE.load(Acquire);
    if f.is_null() {
        return 0;
    }
    core::mem::transmute::<P, SizeFn>(f)(p)
}

// cSimulation::Update may precede the resource loader. A startup-only
// check costs one counter read until the loader has gone quiet. After
// sealing, the VM suppresses any further calls. Never walk per frame.
static mut OBSERVED: usize = 0;
static mut QUIET: usize = 0;
static mut LOADED: usize = 0;
#[no_mangle]
pub unsafe extern "C" fn camp_resources_ready() -> i32 {
    if IMAGE.load(Acquire) == 0 {
        return 1;
    }
    if OWNER.load(Relaxed) != pthread_self() {
        return 0;
    }
    if LOADED < (32 << 20) {
        QUIET += 1;
        if QUIET == 1 {
            log_num(b"[camp-native] waiting for resource loader ", 1)
        }
        if QUIET < 1800 {
            return 0;
        }
        IMAGE.store(0, Release);
        return 1;
    }
    if OBSERVED != LOADED {
        OBSERVED = LOADED;
        QUIET = 0;
        return 0;
    }
    QUIET += 1;
    if QUIET < 3 {
        return 0;
    }
    IMAGE.store(0, Release);
    log_num(b"[camp-native] loader KiB ", (LOADED >> 10) as u64);
    let err = __errno_location();
    let saved = *err;
    large::seal();
    *err = saved;
    1
}

#[cfg(camp_check)]
mod check;
