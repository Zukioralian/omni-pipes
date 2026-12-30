//! Terminal session: Linux asm-generic tty ABI or Win32 console, same
//! ANSI stream either way. No helper processes or per-frame allocation.

#[cfg(not(any(
    windows,
    all(
        target_os = "linux",
        any(
            target_arch = "x86_64",
            target_arch = "aarch64",
            target_arch = "riscv64",
            target_arch = "x86",
            target_arch = "arm"
        )
    )
)))]
compile_error!("This tty backend requires Linux (asm-generic termios) or Windows");

#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64", target_arch = "riscv64", target_arch = "x86", target_arch = "arm")))]
mod imp {
    use core::ffi::{c_int, c_ulong, c_void};
    use core::sync::atomic::{AtomicBool, Ordering};
    use omni_pipes::Size;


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
        fn signal(sig: c_int, handler: usize) -> usize;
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

    pub struct Terminal {
        saved: Termios,
        raw: Termios,
    }
    impl Terminal {
        pub fn enter() -> Result<Self> {
            if unsafe { isatty(0) } == 0 || unsafe { isatty(1) } == 0 {
                return Err("stdin and stdout must be terminals");
            }
            for sig in [1, 2, 15] {
                // HUP, INT, TERM
                // SAFETY: static C handler only sets a lock-free atomic.
                if unsafe { signal(sig, stop as *const () as usize) } == usize::MAX {
                    return Err("cannot install signal handler");
                }
            }
            let mut mode = Termios::default();
            // SAFETY: mode is a writable kernel termios.
            if unsafe { ioctl(0, TCGETS, &mut mode) } < 0 {
                return Err("cannot read terminal mode");
            }
            let saved = mode;
            mode.local &= !(1 | 2 | 8 | 64); // ISIG, ICANON, ECHO, ECHONL: Ctrl+C arrives as a byte
            mode.input &= !0x400; // IXON: Ctrl+S must not stall output
            mode.cc[5] = 0; // VTIME
            mode.cc[6] = 1; // VMIN
            let guard = Self { saved, raw: mode };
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
                ioctl(0, TCSETS, &self.saved);
            }
            let _ = write_all(1, b"\x1b[0m\x1b[?1049l\x1b[?25h");
        }
    }

    impl Terminal {
        fn suspend(&self) {
            let _ = write_all(1, b"\x1b[0m\x1b[?1049l\x1b[?25h");
            unsafe {
                ioctl(0, TCSETS, &self.saved);
                signal(20, 0); // SIG_DFL
                libc::kill(libc::getpid(), 20);
                ioctl(0, TCSETS, &self.raw);
            }
            STOP.store(false, Ordering::Relaxed);
            let _ = write_all(1, b"\x1b[?1049h\x1b[?25l\x1b[0m");
        }
    }

    pub fn wait(terminal: &Terminal, deadline_nanos: u64) -> Result<Option<u8>> {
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
            if key[0] == 0x1a {
                terminal.suspend();
                return Ok(Some(0));
            }
            return Ok(Some(key[0]));
        }
        Ok(Some(b'q'))
    }
}

#[cfg(windows)]
mod imp {
    //! Win32 console backend. Virtual-terminal processing renders the same
    //! ANSI stream as Linux; input arrives as console key records.
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicBool, Ordering};
    use omni_pipes::Size;

    pub type Result<T> = core::result::Result<T, &'static str>;

    type Handle = *mut c_void;
    const STD_INPUT_HANDLE: i32 = -10;
    const STD_OUTPUT_HANDLE: i32 = -11;
    const STD_ERROR_HANDLE: i32 = -12;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 0x102;
    const CP_UTF8: u32 = 65001;
    const KEY_EVENT: u16 = 0x0001;
    // Input modes.
    const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
    const ENABLE_LINE_INPUT: u32 = 0x0002;
    const ENABLE_ECHO_INPUT: u32 = 0x0004;
    const ENABLE_WINDOW_INPUT: u32 = 0x0008;
    const ENABLE_MOUSE_INPUT: u32 = 0x0010;
    const ENABLE_QUICK_EDIT_MODE: u32 = 0x0040;
    const ENABLE_EXTENDED_FLAGS: u32 = 0x0080;
    // Output modes.
    const ENABLE_PROCESSED_OUTPUT: u32 = 0x0001;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Coord {
        x: i16,
        y: i16,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct SmallRect {
        left: i16,
        top: i16,
        right: i16,
        bottom: i16,
    }
    #[repr(C)]
    #[derive(Default)]
    struct ConsoleScreenBufferInfo {
        size: Coord,
        cursor: Coord,
        attributes: u16,
        window: SmallRect,
        max_window: Coord,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeyEventRecord {
        key_down: i32,
        repeat_count: u16,
        virtual_key_code: u16,
        virtual_scan_code: u16,
        unicode_char: u16,
        control_key_state: u32,
    }
    #[repr(C)]
    union EventRecord {
        key: KeyEventRecord,
        window_size: Coord,
        raw: [u32; 4],
    }
    #[repr(C)]
    struct InputRecord {
        event_type: u16,
        event: EventRecord,
    }
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    unsafe extern "system" {
        fn GetStdHandle(which: i32) -> Handle;
        fn GetConsoleMode(handle: Handle, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: Handle, mode: u32) -> i32;
        fn GetConsoleOutputCP() -> u32;
        fn SetConsoleOutputCP(code_page: u32) -> i32;
        fn GetConsoleScreenBufferInfo(
            handle: Handle,
            info: *mut ConsoleScreenBufferInfo,
        ) -> i32;
        fn WriteFile(
            handle: Handle,
            buffer: *const c_void,
            count: u32,
            written: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
        fn ReadConsoleInputW(
            handle: Handle,
            records: *mut InputRecord,
            count: u32,
            read: *mut u32,
        ) -> i32;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
        fn QueryPerformanceCounter(count: *mut i64) -> i32;
        fn QueryPerformanceFrequency(frequency: *mut i64) -> i32;
        fn GetSystemTimeAsFileTime(time: *mut FileTime);
        fn SetConsoleCtrlHandler(
            handler: Option<extern "system" fn(u32) -> i32>,
            add: i32,
        ) -> i32;
    }

    static STOP: AtomicBool = AtomicBool::new(false);
    extern "system" fn stop(_event: u32) -> i32 {
        // Close/logoff/shutdown: let the main loop restore the terminal
        // instead of dying with the alternate screen still up.
        STOP.store(true, Ordering::Relaxed);
        1
    }

    fn std_handle(fd: i32) -> Handle {
        let which = match fd {
            0 => STD_INPUT_HANDLE,
            2 => STD_ERROR_HANDLE,
            _ => STD_OUTPUT_HANDLE,
        };
        unsafe { GetStdHandle(which) }
    }
    fn valid(handle: Handle) -> bool {
        !handle.is_null() && handle != INVALID_HANDLE_VALUE
    }

    pub fn write_all(fd: i32, mut bytes: &[u8]) -> Result<()> {
        let handle = std_handle(fd);
        if !valid(handle) {
            return Err("write failed");
        }
        while !bytes.is_empty() {
            let mut written = 0u32;
            let count = bytes.len().min(u32::MAX as usize) as u32;
            // SAFETY: handle is a standard handle; buffer and count agree.
            let ok = unsafe {
                WriteFile(
                    handle,
                    bytes.as_ptr().cast(),
                    count,
                    &mut written,
                    core::ptr::null_mut(),
                )
            };
            if ok == 0 || written == 0 {
                return Err("write failed");
            }
            bytes = &bytes[written as usize..];
        }
        Ok(())
    }

    pub fn monotonic_nanos() -> u64 {
        let (mut count, mut frequency) = (0i64, 0i64);
        // SAFETY: both out-parameters are writable; QPC always succeeds
        // on supported Windows versions.
        unsafe {
            QueryPerformanceCounter(&mut count);
            QueryPerformanceFrequency(&mut frequency);
        }
        if frequency <= 0 {
            return 0;
        }
        ((count.max(0) as u128) * 1_000_000_000 / frequency as u128) as u64
    }
    pub fn realtime_nanos() -> u64 {
        let mut time = FileTime::default();
        // SAFETY: time is a writable FILETIME.
        unsafe { GetSystemTimeAsFileTime(&mut time) };
        // 100 ns ticks since 1601; only used as a seed.
        ((((time.high as u64) << 32) | time.low as u64) as u128 * 100) as u64
    }

    pub fn size() -> Result<Size> {
        let handle = std_handle(1);
        let mut info = ConsoleScreenBufferInfo::default();
        // SAFETY: info is a writable CONSOLE_SCREEN_BUFFER_INFO.
        if !valid(handle) || unsafe { GetConsoleScreenBufferInfo(handle, &mut info) } == 0 {
            return Err("cannot get terminal size");
        }
        let cols = i32::from(info.window.right) - i32::from(info.window.left) + 1;
        let rows = i32::from(info.window.bottom) - i32::from(info.window.top) + 1;
        Ok(Size {
            cols: cols.clamp(1, i32::from(u16::MAX)) as u16,
            rows: rows.clamp(1, i32::from(u16::MAX)) as u16,
        })
    }

    pub struct Terminal {
        input: Handle,
        output: Handle,
        input_mode: u32,
        output_mode: u32,
        output_cp: u32,
    }
    impl Terminal {
        pub fn enter() -> Result<Self> {
            let (input, output) = (std_handle(0), std_handle(1));
            let (mut input_mode, mut output_mode) = (0u32, 0u32);
            // GetConsoleMode only succeeds on a real console, which is
            // the isatty check and the mode read in one.
            // SAFETY: mode out-parameters are writable.
            if !valid(input)
                || !valid(output)
                || unsafe { GetConsoleMode(input, &mut input_mode) } == 0
                || unsafe { GetConsoleMode(output, &mut output_mode) } == 0
            {
                return Err("stdin and stdout must be terminals");
            }
            // SAFETY: static handler only sets a lock-free atomic.
            if unsafe { SetConsoleCtrlHandler(Some(stop), 1) } == 0 {
                return Err("cannot install signal handler");
            }
            let guard = Self {
                input,
                output,
                input_mode,
                output_mode,
                // SAFETY: no arguments, returns the current code page.
                output_cp: unsafe { GetConsoleOutputCP() },
            };
            // Raw keys: no echo, line editing or Ctrl+C signal (it
            // arrives as byte 3); window events wake the wait on resize.
            // EXTENDED_FLAGS makes the quick-edit change take effect, so
            // selecting text cannot pause the animation.
            let raw_input = (input_mode
                & !(ENABLE_PROCESSED_INPUT
                    | ENABLE_LINE_INPUT
                    | ENABLE_ECHO_INPUT
                    | ENABLE_MOUSE_INPUT
                    | ENABLE_QUICK_EDIT_MODE))
                | ENABLE_WINDOW_INPUT
                | ENABLE_EXTENDED_FLAGS;
            let vt_output =
                output_mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
            // SAFETY: handles and modes came from GetConsoleMode above.
            if unsafe { SetConsoleMode(input, raw_input) } == 0
                || unsafe { SetConsoleMode(output, vt_output) } == 0
            {
                return Err("cannot set terminal mode");
            }
            // Box-drawing glyphs go out as UTF-8 bytes.
            // SAFETY: CP_UTF8 is a valid code page identifier.
            unsafe { SetConsoleOutputCP(CP_UTF8) };
            write_all(1, b"\x1b[?1049h\x1b[?25l\x1b[0m")?;
            Ok(guard)
        }
    }
    impl Drop for Terminal {
        fn drop(&mut self) {
            // Leave the alternate screen while VT processing is still on,
            // then hand the console back exactly as found.
            let _ = write_all(1, b"\x1b[0m\x1b[?1049l\x1b[?25h");
            // SAFETY: saved values came from this console in enter().
            unsafe {
                SetConsoleMode(self.input, self.input_mode);
                SetConsoleMode(self.output, self.output_mode);
                SetConsoleOutputCP(self.output_cp);
                SetConsoleCtrlHandler(Some(stop), 0);
            }
        }
    }

    pub fn wait(_terminal: &Terminal, deadline_nanos: u64) -> Result<Option<u8>> {
        let input = std_handle(0);
        if !valid(input) {
            return Err("poll failed");
        }
        while !STOP.load(Ordering::Relaxed) {
            let ms = deadline_nanos
                .saturating_sub(monotonic_nanos())
                .div_ceil(1_000_000);
            if ms == 0 {
                return Ok(None);
            }
            // SAFETY: input is the console input handle.
            match unsafe { WaitForSingleObject(input, ms.min(250) as u32) } {
                WAIT_TIMEOUT => {
                    if monotonic_nanos() >= deadline_nanos {
                        return Ok(None);
                    }
                    continue;
                }
                WAIT_OBJECT_0 => {}
                _ => return Err("poll failed"),
            }
            let mut record = InputRecord {
                event_type: 0,
                event: EventRecord { raw: [0; 4] },
            };
            let mut read = 0u32;
            // SAFETY: one writable INPUT_RECORD; input was signalled.
            if unsafe { ReadConsoleInputW(input, &mut record, 1, &mut read) } == 0 || read == 0 {
                return Err("poll failed");
            }
            if record.event_type != KEY_EVENT {
                continue; // Resize and friends: size is polled per tick.
            }
            // SAFETY: KEY_EVENT records carry a KEY_EVENT_RECORD.
            let key = unsafe { record.event.key };
            if key.key_down == 0 {
                continue;
            }
            if key.unicode_char != 0 {
                // Non-ASCII keys quit like their first UTF-8 byte does
                // on Linux: anything unlisted ends the animation.
                return Ok(Some(key.unicode_char.min(0xC3) as u8));
            }
            // Bare modifiers are not keys; arrows and F-keys quit, as
            // their escape byte does on Linux.
            if matches!(key.virtual_key_code, 0x10 | 0x11 | 0x12 | 0x14 | 0x5B | 0x5C) {
                continue;
            }
            return Ok(Some(0));
        }
        Ok(Some(b'q'))
    }
}

pub use imp::*;

// File and environment access for the config file, through libc on
// both backends so no std is needed.
pub fn env(name: &str) -> Option<alloc::string::String> {
    let mut key = alloc::string::String::from(name);
    key.push('\0');
    let ptr = unsafe { libc::getenv(key.as_ptr().cast()) };
    if ptr.is_null() {
        return None;
    }
    let bytes = unsafe { core::ffi::CStr::from_ptr(ptr) }.to_bytes();
    core::str::from_utf8(bytes).ok().map(alloc::borrow::ToOwned::to_owned)
}

pub enum FileRead {
    Text(alloc::string::String),
    Missing,
    Invalid,
}

fn errno_value() -> i32 {
    #[cfg(windows)]
    unsafe {
        unsafe extern "C" {
            fn _get_errno(value: *mut i32) -> i32;
        }
        let mut value = 0;
        _get_errno(&mut value);
        value
    }
    #[cfg(not(windows))]
    unsafe {
        *libc::__errno_location()
    }
}

pub fn read_file(path: &str) -> FileRead {
    let mut cpath = alloc::string::String::from(path);
    cpath.push('\0');
    let file = unsafe { libc::fopen(cpath.as_ptr().cast(), c"rb".as_ptr()) };
    if file.is_null() {
        return if errno_value() == 2 {
            FileRead::Missing
        } else {
            FileRead::Invalid
        };
    }
    let mut out = alloc::vec::Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = unsafe { libc::fread(buf.as_mut_ptr().cast(), 1, buf.len(), file) };
        out.extend_from_slice(&buf[..n]);
        if n < buf.len() {
            if unsafe { libc::ferror(file) } != 0 {
                unsafe { libc::fclose(file) };
                return FileRead::Invalid;
            }
            break;
        }
        if out.len() > 1_000_000 {
            unsafe { libc::fclose(file) };
            return FileRead::Invalid;
        }
    }
    unsafe { libc::fclose(file) };
    match alloc::string::String::from_utf8(out) {
        Ok(text) => FileRead::Text(text),
        Err(_) => FileRead::Invalid,
    }
}
