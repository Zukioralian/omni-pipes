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
use omni_pipes::{Engine, Mark, Rgb, Settings};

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
#[unsafe(no_mangle)]
pub extern "C" fn rust_eh_personality() {}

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
    seed: Option<u64>,
    screensaver: bool,
    density: Option<u32>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            pipes: Settings::default(),
            fps: 75,
            limit: 2000,
            bold: true,
            color: true,
            seed: None,
            screensaver: false,
            density: None,
        }
    }
}

#[derive(Default)]
struct Screen {
    buffer: String,
    last: Option<(bool, Option<Rgb>)>,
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
            if let Some(c) = style.1 {
                self.buffer.push_str(";38;2;");
                for (i, v) in c.iter().enumerate() {
                    if i > 0 {
                        self.buffer.push(';');
                    }
                    push_int(&mut self.buffer, *v as u64);
                }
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

fn density_count(size: omni_pipes::Size, density: u32) -> usize {
    let cells = size.cols as u64 * size.rows as u64;
    (cells * density as u64 / 1000).clamp(1, 10_000) as usize
}

fn animate(
    Options {
        mut pipes,
        mut fps,
        limit,
        mut bold,
        mut color,
        seed,
        screensaver,
        density,
    }: Options,
) -> Result<(), String> {
    let guard = terminal::Terminal::enter().map_err(|e| e.to_owned())?;
    let mut size = terminal::size().map_err(|e| e.to_owned())?;
    if let Some(density) = density {
        pipes.count = density_count(size, density);
    }
    let seed = seed.unwrap_or_else(terminal::realtime_nanos);
    let mut engine =
        Engine::new(pipes, size, seed).map_err(|_| String::from("too many pipes"))?;
    let mut screen = Screen::default();
    let mut deadline = terminal::monotonic_nanos();
    loop {
        if let Some(key) = terminal::wait(&guard, deadline).map_err(|e| e.to_owned())? {
            if key == 0 {
                screen.last = None;
                deadline = terminal::monotonic_nanos();
                continue;
            }
            if key == 0x1a {
                continue;
            }
            if screensaver {
                return Ok(());
            }
            let cfg = &mut engine.settings;
            match key {
                b'P' => {
                    cfg.turn_chance = None;
                    cfg.turn_interval = (cfg.turn_interval + 1).min(1000)
                }
                b'O' => {
                    cfg.turn_chance = None;
                    cfg.turn_interval = (cfg.turn_interval - 1).max(3)
                }
                b'F' => fps = (fps + 1).min(240),
                b'D' => fps = fps.saturating_sub(1).max(1),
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
            if let Some(density) = density {
                engine.set_count(density_count(size, density), size);
            }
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

fn config_text(explicit: Option<&str>) -> Result<Option<(String, String)>, String> {
    let cannot = |path: &str| {
        let mut e = String::from("cannot read config: ");
        e.push_str(path);
        e
    };
    if let Some(path) = explicit {
        return match terminal::read_file(path) {
            terminal::FileRead::Text(text) => Ok(Some((text, path.to_owned()))),
            _ => Err(cannot(path)),
        };
    }
    let mut path = String::new();
    if cfg!(windows) {
        if let Some(appdata) = terminal::env("APPDATA") {
            path.push_str(&appdata);
            path.push_str("\\omni-pipes\\config");
        }
    } else if let Some(xdg) = terminal::env("XDG_CONFIG_HOME") {
        path.push_str(&xdg);
        path.push_str("/omni-pipes/config");
    } else if let Some(home) = terminal::env("HOME") {
        path.push_str(&home);
        path.push_str("/.config/omni-pipes/config");
    }
    if path.is_empty() {
        return Ok(None);
    }
    match terminal::read_file(&path) {
        terminal::FileRead::Text(text) => Ok(Some((text, path))),
        terminal::FileRead::Missing => Ok(None),
        terminal::FileRead::Invalid => Err(cannot(&path)),
    }
}

fn run(args: &[&str]) -> Result<(), String> {
    let explicit = match cli::preflight(args)? {
        cli::Preflight::Help => {
            cli::print_help();
            return Ok(());
        }
        cli::Preflight::Version => {
            cli::print_version();
            return Ok(());
        }
        cli::Preflight::Run(path) => path,
    };
    let config = config_text(explicit)?;
    let config_ref = config
        .as_ref()
        .map(|(text, path)| (text.as_str(), path.as_str()));
    if let Some(opt) = cli::parse(args.iter().copied(), config_ref)? {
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
        color: [255, 95, 95],
        layer: 0,
    };
    #[test]
    fn ansi_and_no_color() {
        let mut s = Screen::default();
        s.paint(M, true, true);
        s.paint(M, true, true);
        assert_eq!(s.buffer, "\x1b[0;1;38;2;255;95;95m\x1b[1;3H┃\x1b[1;3H┃");
        s.begin(false, 0);
        s.paint(M, false, false);
        assert_eq!(s.buffer, "\x1b[0m\x1b[1;3H┃");
    }
    #[test]
    fn density_count_does_not_overflow() {
        assert_eq!(
            density_count(omni_pipes::Size { cols: u16::MAX, rows: u16::MAX }, 1000),
            10_000
        );
        assert_eq!(density_count(omni_pipes::Size { cols: 80, rows: 24 }, 5), 9);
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
