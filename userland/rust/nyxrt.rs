#![allow(dead_code)]

//! Minimal, modern `#![no_std]` runtime and safe syscall SDK for NyxaraOS
//! Ring-3 Rust userland binaries.
//!
//! Reuses `rust/src/uapi.rs` directly so syscall numbers, `Stat`, and `errno`
//! never drift from the kernel.

#[path = "../../rust/src/uapi.rs"]
pub mod uapi;

use core::arch::{asm, global_asm};
use core::ffi::CStr;
use core::fmt::{self, Write};
use core::panic::PanicInfo;

pub use uapi::errno;
pub use uapi::{Stat, ST_TYPE_CHAR, ST_TYPE_DIR, ST_TYPE_FIFO, ST_TYPE_FILE};

pub const STDIN_FILENO: i32 = 0;
pub const STDOUT_FILENO: i32 = 1;
pub const STDERR_FILENO: i32 = 2;

pub const O_RDONLY: u32 = 0x000;
pub const O_WRONLY: u32 = 0x001;
pub const O_RDWR: u32 = 0x002;
pub const O_CREAT: u32 = 0x040;
pub const O_TRUNC: u32 = 0x200;
pub const O_APPEND: u32 = 0x400;

pub const SEEK_SET: u32 = 0;
pub const SEEK_CUR: u32 = 1;
pub const SEEK_END: u32 = 2;

const MAX_CSTR: usize = 256;

/// Result type where errors are negated errno codes returned by the kernel.
pub type Result<T> = core::result::Result<T, i32>;

#[inline(always)]
fn syscall3(num: u32, a1: u32, a2: u32, a3: u32) -> i32 {
    let ret: i32;
    unsafe {
        asm!(
            "int 0x80",
            inlateout("eax") num => ret,
            in("ebx") a1,
            in("ecx") a2,
            in("edx") a3,
            options(nostack),
        );
    }
    ret
}

#[inline]
fn check(ret: i32) -> Result<usize> {
    if ret < 0 {
        Err(ret)
    } else {
        Ok(ret as usize)
    }
}

fn with_cstr<R>(s: &str, f: impl FnOnce(*const u8) -> Result<R>) -> Result<R> {
    let bytes = s.as_bytes();
    if bytes.len() >= MAX_CSTR {
        return Err(errno::ENAMETOOLONG);
    }
    if bytes.contains(&0) {
        return Err(errno::EINVAL);
    }
    let mut buf = [0u8; MAX_CSTR];
    buf[..bytes.len()].copy_from_slice(bytes);
    buf[bytes.len()] = 0;
    f(buf.as_ptr())
}

/// RAII wrapper around a file descriptor; closes automatically on drop.
#[derive(Debug)]
pub struct OwnedFd(i32);

impl OwnedFd {
    #[inline]
    pub fn as_raw(&self) -> i32 {
        self.0
    }

    #[inline]
    pub fn read(&self, buf: &mut [u8]) -> Result<usize> {
        read(self.0, buf)
    }

    #[inline]
    pub fn write(&self, buf: &[u8]) -> Result<usize> {
        write(self.0, buf)
    }

    #[inline]
    pub fn write_all(&self, buf: &[u8]) -> Result<()> {
        write_all(self.0, buf)
    }

    #[inline]
    pub fn seek(&self, offset: i32, whence: u32) -> Result<usize> {
        lseek(self.0, offset, whence)
    }

    #[inline]
    pub fn stat(&self) -> Result<Stat> {
        fstat(self.0)
    }
}

impl Drop for OwnedFd {
    fn drop(&mut self) {
        let _ = close(self.0);
    }
}

pub fn exit(code: i32) -> ! {
    loop {
        let _ = syscall3(uapi::SYS_EXIT, code as u32, 0, 0);
    }
}

pub fn getpid() -> i32 {
    syscall3(uapi::SYS_GETPID, 0, 0, 0)
}

pub fn read(fd: i32, buf: &mut [u8]) -> Result<usize> {
    check(syscall3(
        uapi::SYS_READ,
        fd as u32,
        buf.as_mut_ptr() as u32,
        buf.len() as u32,
    ))
}

pub fn write(fd: i32, buf: &[u8]) -> Result<usize> {
    check(syscall3(
        uapi::SYS_WRITE,
        fd as u32,
        buf.as_ptr() as u32,
        buf.len() as u32,
    ))
}

pub fn write_all(fd: i32, mut buf: &[u8]) -> Result<()> {
    while !buf.is_empty() {
        let n = write(fd, buf)?;
        if n == 0 {
            return Err(errno::EPIPE);
        }
        buf = &buf[n..];
    }
    Ok(())
}

pub fn open(path: &str, flags: u32) -> Result<OwnedFd> {
    let fd = with_cstr(path, |ptr| {
        check(syscall3(uapi::SYS_OPEN, ptr as u32, flags, 0))
    })?;
    Ok(OwnedFd(fd as i32))
}

pub fn close(fd: i32) -> Result<()> {
    check(syscall3(uapi::SYS_CLOSE, fd as u32, 0, 0))?;
    Ok(())
}

pub fn lseek(fd: i32, offset: i32, whence: u32) -> Result<usize> {
    check(syscall3(uapi::SYS_LSEEK, fd as u32, offset as u32, whence))
}

pub fn stat(path: &str) -> Result<Stat> {
    let mut st = Stat {
        st_type: 0,
        st_size: 0,
        st_mode: 0,
        st_fd: 0,
        st_offset: 0,
        st_reserved: 0,
    };
    with_cstr(path, |ptr| {
        check(syscall3(
            uapi::SYS_STAT,
            ptr as u32,
            (&mut st as *mut Stat) as u32,
            0,
        ))
    })?;
    Ok(st)
}

pub fn fstat(fd: i32) -> Result<Stat> {
    let mut st = Stat {
        st_type: 0,
        st_size: 0,
        st_mode: 0,
        st_fd: 0,
        st_offset: 0,
        st_reserved: 0,
    };
    check(syscall3(
        uapi::SYS_FSTAT,
        fd as u32,
        (&mut st as *mut Stat) as u32,
        0,
    ))?;
    Ok(st)
}

pub fn chdir(path: &str) -> Result<()> {
    with_cstr(path, |ptr| check(syscall3(uapi::SYS_CHDIR, ptr as u32, 0, 0)))?;
    Ok(())
}

pub fn getcwd(buf: &mut [u8]) -> Result<&str> {
    check(syscall3(
        uapi::SYS_GETCWD,
        buf.as_mut_ptr() as u32,
        buf.len() as u32,
        0,
    ))?;
    let cstr = CStr::from_bytes_until_nul(buf).map_err(|_| errno::EINVAL)?;
    cstr.to_str().map_err(|_| errno::EINVAL)
}

pub fn pipe() -> Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0i32; 2];
    check(syscall3(
        uapi::SYS_PIPE,
        fds.as_mut_ptr() as u32,
        0,
        0,
    ))?;
    Ok((OwnedFd(fds[0]), OwnedFd(fds[1])))
}

pub fn dup2(oldfd: i32, newfd: i32) -> Result<i32> {
    let fd = check(syscall3(uapi::SYS_DUP2, oldfd as u32, newfd as u32, 0))?;
    Ok(fd as i32)
}

pub fn fork() -> Result<i32> {
    let ret = syscall3(uapi::SYS_FORK, 0, 0, 0);
    if ret < 0 { Err(ret) } else { Ok(ret) }
}

pub fn waitpid(pid: i32, status: Option<&mut i32>) -> Result<i32> {
    let status_ptr = status.map_or(0u32, |s| (s as *mut i32) as u32);
    let ret = syscall3(uapi::SYS_WAITPID, pid as u32, status_ptr, 0);
    if ret < 0 { Err(ret) } else { Ok(ret) }
}

pub fn execve_raw(
    path: *const u8,
    argv: *const *const u8,
    envp: *const *const u8,
) -> i32 {
    syscall3(uapi::SYS_EXECVE, path as u32, argv as u32, envp as u32)
}

pub fn getdents(path: &str, out: &mut [uapi::Dirent]) -> Result<usize> {
    with_cstr(path, |ptr| {
        check(syscall3(
            uapi::SYS_GETDENTS,
            ptr as u32,
            out.as_mut_ptr() as u32,
            out.len() as u32,
        ))
    })
}

pub fn poll_event(event: &mut uapi::ShellEvent) -> Result<u32> {
    let ret = check(syscall3(
        uapi::SYS_POLL_EVENT,
        (event as *mut uapi::ShellEvent) as u32,
        0,
        0,
    ))?;
    Ok(ret as u32)
}

pub fn console_ctl(op: u32, a1: u32, a2: u32) -> i32 {
    syscall3(uapi::SYS_CONSOLE_CTL, op, a1, a2)
}

pub fn kernel_exec(argc: usize, packed_argv: &[u8]) -> i32 {
    syscall3(
        uapi::SYS_KERNEL_EXEC,
        argc as u32,
        packed_argv.as_ptr() as u32,
        packed_argv.len() as u32,
    )
}

pub fn file_type_name(st_type: u32) -> &'static str {
    match st_type {
        ST_TYPE_FILE => "file",
        ST_TYPE_DIR => "dir",
        ST_TYPE_CHAR => "char",
        ST_TYPE_FIFO => "fifo",
        _ => "unknown",
    }
}

/// Zero-allocation iterator over `argv`.
pub struct Args {
    ptr: *const *const u8,
    remaining: usize,
}

impl Args {
    pub unsafe fn from_raw(argc: usize, argv: *const *const u8) -> Self {
        Self {
            ptr: argv,
            remaining: argc,
        }
    }

    pub fn len(&self) -> usize {
        self.remaining
    }

    pub fn is_empty(&self) -> bool {
        self.remaining == 0
    }
}

impl Iterator for Args {
    type Item = &'static str;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 || self.ptr.is_null() {
            return None;
        }
        unsafe {
            let item = *self.ptr;
            self.ptr = self.ptr.add(1);
            self.remaining -= 1;
            if item.is_null() {
                return None;
            }
            CStr::from_ptr(item as *const core::ffi::c_char)
                .to_str()
                .ok()
        }
    }
}

/// Zero-allocation iterator over `envp`.
pub struct Env {
    ptr: *const *const u8,
}

impl Env {
    pub unsafe fn from_raw(envp: *const *const u8) -> Self {
        Self { ptr: envp }
    }

    pub fn get(&self, key: &str) -> Option<&'static str> {
        let iter = Env { ptr: self.ptr };
        for entry in iter {
            if let Some((k, v)) = entry.split_once('=') {
                if k == key {
                    return Some(v);
                }
            }
        }
        None
    }
}

impl Iterator for Env {
    type Item = &'static str;

    fn next(&mut self) -> Option<Self::Item> {
        if self.ptr.is_null() {
            return None;
        }
        unsafe {
            let item = *self.ptr;
            if item.is_null() {
                return None;
            }
            self.ptr = self.ptr.add(1);
            CStr::from_ptr(item as *const core::ffi::c_char)
                .to_str()
                .ok()
        }
    }
}

pub struct FdWriter(pub i32);

impl Write for FdWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        write_all(self.0, s.as_bytes()).map_err(|_| fmt::Error)
    }
}

#[doc(hidden)]
pub fn _print(fd: i32, args: fmt::Arguments<'_>) {
    let mut writer = FdWriter(fd);
    let _ = writer.write_fmt(args);
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {
        $crate::nyxrt::_print($crate::nyxrt::STDOUT_FILENO, format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! println {
    () => {
        $crate::print!("\n")
    };
    ($($arg:tt)*) => {{
        $crate::nyxrt::_print($crate::nyxrt::STDOUT_FILENO, format_args!($($arg)*));
        $crate::nyxrt::_print($crate::nyxrt::STDOUT_FILENO, format_args!("\n"));
    }};
}

#[macro_export]
macro_rules! eprint {
    ($($arg:tt)*) => {
        $crate::nyxrt::_print($crate::nyxrt::STDERR_FILENO, format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! eprintln {
    () => {
        $crate::eprint!("\n")
    };
    ($($arg:tt)*) => {{
        $crate::nyxrt::_print($crate::nyxrt::STDERR_FILENO, format_args!($($arg)*));
        $crate::nyxrt::_print($crate::nyxrt::STDERR_FILENO, format_args!("\n"));
    }};
}

/// Declare the Ring-3 Rust entry point `fn main(args: Args, env: Env) -> i32`.
#[macro_export]
macro_rules! entry {
    ($path:path) => {
        #[no_mangle]
        pub extern "C" fn __nyx_main(
            argc: usize,
            argv: *const *const u8,
            envp: *const *const u8,
        ) -> i32 {
            let f: fn($crate::nyxrt::Args, $crate::nyxrt::Env) -> i32 = $path;
            let args = unsafe { $crate::nyxrt::Args::from_raw(argc, argv) };
            let env = unsafe { $crate::nyxrt::Env::from_raw(envp) };
            f(args, env)
        }
    };
}

global_asm!(
    ".global _start",
    ".section .text",
    "_start:",
    "    xor ebp, ebp",
    "    cld",
    "    mov eax, [esp]",
    "    lea edx, [esp + 4]",
    "    lea ecx, [edx + eax * 4 + 4]",
    "    and esp, 0xFFFFFFF0",
    "    sub esp, 4",
    "    push ecx",
    "    push edx",
    "    push eax",
    "    call __nyx_start",
    "2:",
    "    jmp 2b",
);

extern "C" {
    fn __nyx_main(argc: usize, argv: *const *const u8, envp: *const *const u8) -> i32;
}

#[no_mangle]
pub extern "C" fn __nyx_start(
    argc: usize,
    argv: *const *const u8,
    envp: *const *const u8,
) -> ! {
    let code = unsafe { __nyx_main(argc, argv, envp) };
    exit(code);
}

#[no_mangle]
pub extern "C" fn rust_eh_personality() {}

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    _print(STDERR_FILENO, format_args!("panic: {}\n", info.message()));
    exit(101);
}

// Minimal compiler intrinsics so staticlib binaries link cleanly without libc.
#[no_mangle]
pub unsafe extern "C" fn memcpy(
    dst: *mut core::ffi::c_void,
    src: *const core::ffi::c_void,
    n: usize,
) -> *mut core::ffi::c_void {
    let d = dst as *mut u8;
    let s = src as *const u8;
    let mut i = 0;
    while i < n {
        *d.add(i) = *s.add(i);
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memmove(
    dst: *mut core::ffi::c_void,
    src: *const core::ffi::c_void,
    n: usize,
) -> *mut core::ffi::c_void {
    let d = dst as *mut u8;
    let s = src as *const u8;
    if (d as usize) < (s as usize) {
        let mut i = 0;
        while i < n {
            *d.add(i) = *s.add(i);
            i += 1;
        }
    } else {
        let mut i = n;
        while i > 0 {
            i -= 1;
            *d.add(i) = *s.add(i);
        }
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memset(
    dst: *mut core::ffi::c_void,
    val: core::ffi::c_int,
    n: usize,
) -> *mut core::ffi::c_void {
    let d = dst as *mut u8;
    let byte = val as u8;
    let mut i = 0;
    while i < n {
        *d.add(i) = byte;
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
    n: usize,
) -> core::ffi::c_int {
    let pa = a as *const u8;
    let pb = b as *const u8;
    let mut i = 0;
    while i < n {
        let x = *pa.add(i);
        let y = *pb.add(i);
        if x != y {
            return (x as core::ffi::c_int) - (y as core::ffi::c_int);
        }
        i += 1;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn bcmp(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
    n: usize,
) -> core::ffi::c_int {
    memcmp(a, b, n)
}

#[no_mangle]
pub unsafe extern "C" fn strlen(s: *const core::ffi::c_char) -> usize {
    let mut len = 0;
    while *s.add(len) != 0 {
        len += 1;
    }
    len
}
