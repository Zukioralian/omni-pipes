#![no_std]
#![cfg_attr(not(test), no_main)]
#![cfg_attr(test, allow(dead_code, unused_imports))]
extern crate alloc;
#[cfg(test)]
extern crate std;

mod cli;
mod terminal;

use alloc::{borrow::ToOwned, string::String, vec::Vec};
use core::alloc::{GlobalAlloc, Layout};
use omni_pipes::{Engine, Mark, Settings};

// --- allocator: libc malloc/free ---
#[cfg(all(not(test), windows))]
unsafe extern "C" {
    // msvcrt aligned allocation; posix_memalign does not exist here.
    fn _aligned_malloc(size: usize, alignment: usize) -> *mut core::ffi::c_void;
    fn _aligned_free(ptr: *mut core::ffi::c_void);
}
#[cfg(not(test))]
struct LibcAlloc;
#[cfg(not(test))]
unsafe impl GlobalAlloc for LibcAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() == 0 {
            return layout.align() as *mut u8;
        }
        if layout.align() <= 16 {
            unsafe { libc::malloc(layout.size()) as *mut u8 }
        } else {
            #[cfg(windows)]
            // SAFETY: alignment is a power of two above 16 here.
            unsafe {
                _aligned_malloc(layout.size(), layout.align()) as *mut u8
            }
            #[cfg(not(windows))]
            {
                let mut ptr: *mut core::ffi::c_void = core::ptr::null_mut();
                if unsafe { libc::posix_memalign(&mut ptr, layout.align(), layout.size()) } == 0 {
                    ptr as *mut u8
                } else {
                    core::ptr::null_mut()
                }
            }
        }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if layout.size() != 0 {
            #[cfg(windows)]
            if layout.align() > 16 {
                // SAFETY: ptr came from _aligned_malloc in alloc above.
                unsafe { _aligned_free(ptr.cast()) }
                return;
            }
            unsafe { libc::free(ptr.cast()) }
        }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if layout.align() <= 16 && new_size != 0 {
            unsafe { libc::realloc(ptr.cast(), new_size) as *mut u8 }
        } else {
            // Default alloc+copy+free path.
            let new_layout = Layout::from_size_align(new_size, layout.align()).unwrap();
            let new_ptr = unsafe { self.alloc(new_layout) };
            if !new_ptr.is_null() {
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        ptr,
                        new_ptr,
                        core::cmp::min(layout.size(), new_size),
                    );
                    self.dealloc(ptr, layout);
                }
            }
            new_ptr
        }
    }
}
#[cfg(not(test))]
#[global_allocator]
static ALLOC: LibcAlloc = LibcAlloc;

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { libc::abort() }
}

pub fn write_stdout(bytes: &[u8]) {
    let _ = terminal::write_all(1, bytes);
}
fn write_stderr(bytes: &[u8]) {
    let _ = terminal::write_all(2, bytes);
}

/// Append decimal integer without fmt machinery.
pub fn push_int(out: &mut String, mut n: u64) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    while n > 0 {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    out.push_str(unsafe { core::str::from_utf8_unchecked(&buf[i..]) });
}

struct Options {
    pipes: Settings,
    fps: u32,
    limit: u64,
    bold: bool,
    color: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            pipes: Settings::default(),
            fps: 75,
            limit: 2000,
            bold: true,
            color: true,
        }
    }
}

#[derive(Default)]
struct Screen {
    buffer: String,
    last: Option<(bool, Option<u8>)>,
    drawn: u64,
}
impl Screen {
    fn begin(&mut self, resize: bool, limit: u64) {
        self.buffer.clear();
        if resize || (limit != 0 && self.drawn >= limit) {
            self.buffer.push_str("\x1b[2J\x1b[H");
            self.drawn = 0;
        }
    }
    fn paint(&mut self, mark: Mark, bold: bool, color: bool) {
        let style = (bold, color.then_some(mark.color));
        if self.last != Some(style) {
            self.last = Some(style);
            self.buffer
                .push_str(if bold { "\x1b[0;1" } else { "\x1b[0" });
            match style.1 {
                Some(c @ 0..=7) => {
                    self.buffer.push_str(";3");
                    push_int(&mut self.buffer, c as u64);
                }
                Some(c @ 8..=15) => {
                    self.buffer.push_str(";9");
                    push_int(&mut self.buffer, (c - 8) as u64);
                }
                Some(c) => {
                    self.buffer.push_str(";38;5;");
                    push_int(&mut self.buffer, c as u64);
                }
                None => (),
            }
            self.buffer.push('m');
        }
        self.buffer.push_str("\x1b[");
        push_int(&mut self.buffer, (mark.y + 1) as u64);
        self.buffer.push(';');
        push_int(&mut self.buffer, (mark.x + 1) as u64);
        self.buffer.push('H');
        let mut glyph = [0u8; 4];
        self.buffer.push_str(mark.glyph.encode_utf8(&mut glyph));
        self.drawn += 1;
    }
}

fn animate(
    Options {
        pipes,
        mut fps,
        limit,
        mut bold,
        mut color,
    }: Options,
) -> Result<(), String> {
    let _guard = terminal::Terminal::enter().map_err(|e| e.to_owned())?;
    let mut size = terminal::size().map_err(|e| e.to_owned())?;
    let seed = terminal::realtime_nanos();
    let mut engine =
        Engine::new(pipes, size, seed).map_err(|_| String::from("too many pipes"))?;
    let mut screen = Screen::default();
    let mut deadline = terminal::monotonic_nanos();
    loop {
        if let Some(key) = terminal::wait(deadline).map_err(|e| e.to_owned())? {
            let cfg = &mut engine.settings;
            match key {
                b'P' => cfg.turn_interval = (cfg.turn_interval + 1).min(15),
                b'O' => cfg.turn_interval = (cfg.turn_interval - 1).max(3),
                b'F' => fps = (fps + 1).min(100),
                b'D' => fps = (fps - 1).max(20),
                b'B' => bold = !bold,
                b'C' => color = !color,
                b'K' => cfg.keep = !cfg.keep,
                _ => return Ok(()),
            }
            continue;
        }
        // Query once per tick: also handles PTYs that don't deliver SIGWINCH.
        let current = terminal::size().map_err(|e| e.to_owned())?;
        let resized = current != size;
        if resized {
            size = current;
            engine.resize(size);
        }
        screen.begin(resized || screen.last.is_none(), limit);
        engine.frame(size, |m| screen.paint(m, bold, color));
        terminal::write_all(1, screen.buffer.as_bytes()).map_err(|e| e.to_owned())?;
        let period = 1_000_000_000u64 / fps as u64;
        deadline += period;
        let now = terminal::monotonic_nanos();
        if deadline < now {
            deadline = now + period;
        }
    }
}

fn run(args: &[&str]) -> Result<(), String> {
    if let Some(opt) = cli::parse(args.iter().copied())? {
        animate(opt)?;
    }
    Ok(())
}

#[cfg(not(test))]
#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn main(argc: core::ffi::c_int, argv: *const *const core::ffi::c_char) -> core::ffi::c_int {
    let mut args: Vec<&str> = Vec::new();
    for i in 1..argc {
        let ptr = unsafe { *argv.add(i as usize) };
        let bytes = unsafe { core::ffi::CStr::from_ptr(ptr) }.to_bytes();
        match core::str::from_utf8(bytes) {
            Ok(s) => args.push(s),
            Err(_) => {
                write_stderr(b"omni-pipes: arguments must be UTF-8\n");
                return 1;
            }
        }
    }
    match run(&args) {
        Ok(()) => 0,
        Err(err) => {
            write_stderr(b"omni-pipes: ");
            write_stderr(err.as_bytes());
            write_stderr(b"\n");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const M: Mark = Mark {
        x: 2,
        y: 0,
        glyph: '┃',
        color: 203,
    };
    #[test]
    fn ansi_and_no_color() {
        let mut s = Screen::default();
        s.paint(M, true, true);
        s.paint(M, true, true);
        assert_eq!(s.buffer, "\x1b[0;1;38;5;203m\x1b[1;3H┃\x1b[1;3H┃");
        s.begin(false, 0);
        s.paint(M, false, false);
        assert_eq!(s.buffer, "\x1b[0m\x1b[1;3H┃");
    }
    #[test]
    fn reset_between_frames_and_on_resize() {
        let mut s = Screen::default();
        for _ in 0..2 {
            s.paint(M, true, true);
        }
        s.begin(false, 3);
        assert!(s.buffer.is_empty());
        for _ in 0..2 {
            s.paint(M, true, true);
        }
        s.begin(false, 3);
        assert!(s.buffer.contains("\x1b[2J"));
        s.paint(M, true, true);
        s.begin(false, 0);
        assert!(s.buffer.is_empty());
        s.begin(true, 0);
        assert!(s.buffer.contains("\x1b[2J"));
    }
}
