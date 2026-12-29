//! One descriptor for the other shard of this installation and world.
//! Linux x86-64. Abstract AF_UNIX sockets have no filesystem entry.
//! The accepting thread sleeps in poll, sends one already sealed file and
//! quits. It never accesses Lua, the engine, the fault thread or a game lock.
use super::super::close;
use crate::{getenv, pthread_create, pthread_detach, P};
use core::{ffi::c_int, ptr::null_mut};

const LOCAL: i32 = 1;
const NONBLOCK: i32 = 0x800;
const CLOEXEC: i32 = 0x80000;
const RIGHTS: i32 = 1;
const NOSIGNAL: i32 = 0x4000;
const CMSG_CLOEXEC: i32 = 0x40000000;
#[repr(C)]
struct Cred {
    pid: i32,
    uid: u32,
    gid: u32,
}
#[repr(C)]
struct Wait {
    fd: i32,
    events: i16,
    revents: i16,
}
#[repr(C)]
struct Io {
    data: P,
    len: usize,
}
#[repr(C)]
struct Control {
    len: usize,
    level: i32,
    kind: i32,
    fd: i32,
    extra: i32,
}
#[repr(C)]
struct Hdr {
    name: P,
    addr_len: u32,
    io: *mut Io,
    io_count: usize,
    control: *mut Control,
    control_len: usize,
    flags: i32,
}
const _: () = assert!(core::mem::size_of::<Hdr>() == 56 && core::mem::size_of::<Control>() == 24);
extern "C" {
    fn geteuid() -> u32;
    fn socket(domain: i32, kind: i32, protocol: i32) -> i32;
    fn bind(fd: i32, p: *const u8, n: u32) -> i32;
    fn listen(fd: i32, n: i32) -> i32;
    fn connect(fd: i32, p: *const u8, n: u32) -> i32;
    fn accept4(fd: i32, p: P, len: *mut u32, flags: i32) -> i32;
    fn getsockopt(fd: i32, level: i32, option: i32, data: *mut Cred, len: *mut u32) -> i32;
    fn sendmsg(fd: i32, msg: *const Hdr, flags: i32) -> isize;
    fn recvmsg(fd: i32, msg: *mut Hdr, flags: i32) -> isize;
    fn send(fd: i32, buf: *const u8, n: usize, flags: i32) -> isize;
    fn recv(fd: i32, buf: P, n: usize, flags: i32) -> isize;
    fn poll(fds: *mut Wait, n: usize, ms: i32) -> i32;
}
pub(super) struct File(pub i32);
impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            close(self.0);
        }
    }
}
impl File {
    unsafe fn channel() -> Option<Self> {
        let s = socket(LOCAL, 5 | NONBLOCK | CLOEXEC, 0); // SOCK_SEQPACKET
        (s >= 0).then_some(s).map(File)
    }
    unsafe fn ready(&self, ms: i32) -> bool {
        let mut p = Wait {
            fd: self.0,
            events: 1,
            revents: 0,
        };
        poll(&mut p, 1, ms) == 1 && p.revents & 1 != 0
    }
    unsafe fn local_peer(&self) -> bool {
        let mut c = Cred {
            pid: 0,
            uid: 0,
            gid: 0,
        };
        let mut n = 12;
        getsockopt(self.0, 1, 17, &mut c, &mut n) == 0 && n == 12 && c.pid > 0 && c.uid == geteuid()
    }
    // This process only ever sends a sealed data image, which we map read-only.
    // The receiver re-checks the seals, bounds and content before use.
    unsafe fn rights(&self, file: Option<&File>, role: u8) -> Option<File> {
        let mut one = role;
        let mut io = Io {
            data: &mut one,
            len: 1,
        };
        let mut c = Control {
            len: 20,
            level: 1,
            kind: RIGHTS,
            fd: file.map_or(-1, |f| f.0),
            extra: -1,
        };
        let mut msg = Hdr {
            name: null_mut(),
            addr_len: 0,
            io: &mut io,
            io_count: 1,
            control: &mut c,
            control_len: 24,
            flags: 0,
        };
        if file.is_some() {
            sendmsg(self.0, &msg, NOSIGNAL);
            return None;
        }
        let n = recvmsg(self.0, &mut msg, CMSG_CLOEXEC);
        if n < 0 || msg.control_len < 20 || c.level != 1 || c.kind != RIGHTS || c.fd < 0 {
            return None;
        }
        let fd = File(c.fd);
        if c.len >= 24 && c.extra >= 0 {
            close(c.extra);
        }
        if n != 1 || one != opposite(role) || c.len != 20 || msg.flags & 0x28 != 0 {
            return None;
        }
        Some(fd)
    }
}
fn opposite(role: u8) -> u8 {
    if role == b'M' {
        b'C'
    } else {
        b'M'
    }
}

pub(super) struct Channel {
    name: [u8; 32],
    role: u8,
}
impl Channel {
    pub(super) unsafe fn local() -> Option<Self> {
        let p = getenv(c"DST_RUST_PEER".as_ptr());
        if p.is_null() {
            return None;
        }
        let key = core::ffi::CStr::from_ptr(p).to_bytes();
        if key.len() != 17
            || !matches!(key[0], b'M' | b'C')
            || !key[1..].iter().all(u8::is_ascii_hexdigit)
        {
            return None;
        }
        let mut name = [0u8; 32];
        name[0] = 1; // AF_UNIX, followed by the abstract NUL
        name[3..12].copy_from_slice(b"camp-2613");
        name[12..16].copy_from_slice(&geteuid().to_le_bytes());
        name[16..].copy_from_slice(&key[1..]);
        Some(Self { name, role: key[0] })
    }
    pub(super) unsafe fn fetch(&self) -> Option<File> {
        let s = File::channel()?;
        if connect(s.0, self.name.as_ptr(), 32) != 0
            || !s.local_peer()
            || send(s.0, &self.role, 1, NOSIGNAL) != 1
            || !s.ready(240)
        {
            return None;
        }
        s.rights(None, self.role)
    }
    pub(super) unsafe fn listen(&self) -> Option<File> {
        let s = File::channel()?;
        if bind(s.0, self.name.as_ptr(), 32) != 0 || listen(s.0, 2) != 0 {
            return None;
        }
        Some(s)
    }
    pub(super) unsafe fn offer(&self, s: File, f: File) -> bool {
        // Single-owner startup path. No allocation in the preload library.
        let data = core::ptr::addr_of_mut!(TRANSFER);
        (*data) = [s.0, f.0, self.role as i32];
        let mut t = 0usize;
        if pthread_create(&mut t, null_mut(), serve, data.cast()) != 0 {
            return false;
        }
        core::mem::forget((s, f));
        pthread_detach(t);
        true
    }
}
static mut TRANSFER: [c_int; 3] = [-1; 3];
unsafe extern "C" fn serve(arg: *mut u8) -> *mut u8 {
    let [s, f, role] = arg.cast::<[i32; 3]>().read();
    let listener = File(s);
    let file = File(f);
    // A delayed shard or an unrelated client must not leave a polling
    // task behind. No retry loop once the sibling has received the fd.
    for _ in 0..3 {
        if !listener.ready(90000) {
            break;
        }
        let c = accept4(s, null_mut(), null_mut(), CLOEXEC | NONBLOCK);
        if c < 0 {
            continue;
        }
        let client = File(c);
        let mut other = 0;
        if !client.local_peer()
            || !client.ready(240)
            || recv(c, &mut other, 1, 0) != 1
            || other != opposite(role as u8)
        {
            continue;
        }
        client.rights(Some(&file), role as u8);
        break;
    }
    null_mut()
}
