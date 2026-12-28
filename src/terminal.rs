//! Linux asm-generic tty ABI. No helper processes, terminfo or per-frame allocation.
use core::ffi::{c_int, c_ulong, c_void};
use core::sync::atomic::{AtomicBool, Ordering};
use omni_pipes::Size;

#[cfg(not(all(
    target_os = "linux",
    any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "riscv64",
        target_arch = "x86",
        target_arch = "arm"
    )
)))]
compile_error!("This tty backend requires Linux with asm-generic termios/ioctls");

// TCGETS and TCSETS take the kernel termios, not libc's extended struct.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Termios {
    input: u32,
    output: u32,
    control: u32,
    local: u32,
    line: u8,
    cc: [u8; 19],
}
#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}
#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}
unsafe extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn poll(fds: *mut PollFd, n: c_ulong, timeout: c_int) -> c_int;
    fn signal(sig: c_int, handler: extern "C" fn(c_int)) -> usize;
    fn isatty(fd: c_int) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn clock_gettime(clock: c_int, ts: *mut Timespec) -> c_int;
    fn __errno_location() -> *mut c_int;
}
const TCGETS: c_ulong = 0x5401;
const TCSETS: c_ulong = 0x5402;
const TIOCGWINSZ: c_ulong = 0x5413;
const EINTR: c_int = 4;
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: c_int) {
    STOP.store(true, Ordering::Relaxed);
}

pub type Result<T> = core::result::Result<T, &'static str>;

fn errno() -> c_int {
    unsafe { *__errno_location() }
}

pub fn write_all(fd: c_int, mut bytes: &[u8]) -> Result<()> {
    while !bytes.is_empty() {
        let n = unsafe { write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if n < 0 {
            if errno() == EINTR {
                continue;
            }
            return Err("write failed");
        }
        if n == 0 {
            return Err("write failed");
        }
        bytes = &bytes[n as usize..];
    }
    Ok(())
}

pub fn now_nanos(clock: c_int) -> u64 {
    let mut ts = Timespec { sec: 0, nsec: 0 };
    unsafe { clock_gettime(clock, &mut ts) };
    (ts.sec as u64) * 1_000_000_000 + ts.nsec as u64
}
pub fn monotonic_nanos() -> u64 {
    now_nanos(1) // CLOCK_MONOTONIC
}
pub fn realtime_nanos() -> u64 {
    now_nanos(0) // CLOCK_REALTIME
}

pub fn size() -> Result<Size> {
    let mut ws = [0u16; 4];
    // SAFETY: winsize is four consecutive unsigned shorts.
    if unsafe { ioctl(1, TIOCGWINSZ, ws.as_mut_ptr()) } < 0 {
        return Err("cannot get terminal size");
    }
    Ok(Size {
        cols: ws[1].max(1),
        rows: ws[0].max(1),
    })
}

pub struct Terminal(Termios);
impl Terminal {
    pub fn enter() -> Result<Self> {
        if unsafe { isatty(0) } == 0 || unsafe { isatty(1) } == 0 {
            return Err("stdin and stdout must be terminals");
        }
        for sig in [1, 2, 15] {
            // HUP, INT, TERM
            // SAFETY: static C handler only sets a lock-free atomic.
            if unsafe { signal(sig, stop) } == usize::MAX {
                return Err("cannot install signal handler");
            }
        }
        let mut mode = Termios::default();
        // SAFETY: mode is a writable kernel termios.
        if unsafe { ioctl(0, TCGETS, &mut mode) } < 0 {
            return Err("cannot read terminal mode");
        }
        let guard = Self(mode);
        mode.local &= !(1 | 2 | 8 | 64); // ISIG, ICANON, ECHO, ECHONL: Ctrl+C arrives as a byte
        mode.input &= !0x400; // IXON: Ctrl+S must not stall output
        mode.cc[5] = 0; // VTIME
        mode.cc[6] = 1; // VMIN
        // SAFETY: only the flags and control bytes above differ from TCGETS.
        if unsafe { ioctl(0, TCSETS, &mode) } < 0 {
            return Err("cannot set terminal mode");
        }
        write_all(1, b"\x1b[?1049h\x1b[?25l\x1b[0m")?;
        Ok(guard)
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        // SAFETY: saved value returned by TCGETS on this same descriptor.
        unsafe {
            ioctl(0, TCSETS, &self.0);
        }
        let _ = write_all(1, b"\x1b[0m\x1b[?1049l\x1b[?25h");
    }
}

pub fn wait(deadline_nanos: u64) -> Result<Option<u8>> {
    let mut input = PollFd {
        fd: 0,
        events: 1,
        revents: 0,
    }; // POLLIN
    while !STOP.load(Ordering::Relaxed) {
        let ms = deadline_nanos
            .saturating_sub(monotonic_nanos())
            .div_ceil(1_000_000);
        // SAFETY: one valid pollfd, bounded by the 50 ms frame interval.
        let rc = unsafe { poll(&mut input, 1, ms as c_int) };
        if rc == 0 {
            return Ok(None);
        }
        if rc < 0 {
            if errno() == EINTR {
                continue;
            }
            return Err("poll failed");
        }
        if input.revents & 1 == 0 {
            break;
        }
        let mut key = [0u8; 1];
        let n = unsafe { read(0, key.as_mut_ptr().cast(), 1) };
        if n <= 0 {
            break;
        }
        return Ok(Some(key[0]));
    }
    Ok(Some(b'q'))
}
