use alloc::string::String;
use alloc::vec::Vec;
use crate::fd::{
    FdKind, O_ACCMODE, O_APPEND, O_CREAT, O_RDONLY, O_TRUNC, O_WRONLY, PATH_MAX,
    SEEK_CUR, SEEK_END, SEEK_SET,
};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct Registers {
    pub ds: u32,
    pub edi: u32,
    pub esi: u32,
    pub ebp: u32,
    pub esp: u32,
    pub ebx: u32,
    pub edx: u32,
    pub ecx: u32,
    pub eax: u32,
    pub int_no: u32,
    pub err_code: u32,
    pub eip: u32,
    pub cs: u32,
    pub eflags: u32,
    pub useresp: u32,
    pub ss: u32,
}

pub const SYS_EXIT: u32 = 1;
pub const SYS_FORK: u32 = 2;
pub const SYS_READ: u32 = 3;
pub const SYS_WRITE: u32 = 4;
pub const SYS_OPEN: u32 = 5;
pub const SYS_CLOSE: u32 = 6;
pub const SYS_WAITPID: u32 = 7;
pub const SYS_EXECVE: u32 = 11;
pub const SYS_CHDIR: u32 = 12;
pub const SYS_LSEEK: u32 = 19;
pub const SYS_GETPID: u32 = 20;
pub const SYS_PIPE: u32 = 42;
pub const SYS_DUP2: u32 = 63;
pub const SYS_STAT: u32 = 106;
pub const SYS_FSTAT: u32 = 108;
pub const SYS_GETCWD: u32 = 183;

pub const ST_TYPE_FILE: u32 = 1;
pub const ST_TYPE_DIR: u32 = 2;
pub const ST_TYPE_CHAR: u32 = 3;
pub const ST_TYPE_FIFO: u32 = 4;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Stat {
    pub st_type: u32,
    pub st_size: u32,
    pub st_mode: u32,
    pub st_fd: u32,
    pub st_offset: u32,
    pub st_reserved: u32,
}

const EPERM: i32 = -1;
const ENOENT: i32 = -2;
const E2BIG: i32 = -7;
const EBADF: i32 = -9;
const EAGAIN: i32 = -11;
const EFAULT: i32 = -14;
const EISDIR: i32 = -21;
const EINVAL: i32 = -22;
const EPIPE: i32 = -32;
const ERANGE: i32 = -34;
const ENAMETOOLONG: i32 = -36;
const ESPIPE: i32 = -29;

const MAX_ARGS: usize = 32;
const MAX_IO: usize = 65536;

extern "C" {
    pub(crate) fn isr_register_handler(n: u8, handler: extern "C" fn(&mut Registers));
    fn keyboard_getchar() -> u16;
    fn keyboard_has_char() -> bool;
}

pub fn init() {
    unsafe {
        isr_register_handler(128, syscall_dispatcher);
    }
}

extern "C" fn syscall_dispatcher(regs: &mut Registers) {
    let sys_num = regs.eax;
    let arg1 = regs.ebx;
    let arg2 = regs.ecx;
    let arg3 = regs.edx;

    let is_user = (regs.cs & 3) == 3;
    let res = match sys_num {
        SYS_EXIT => sys_exit(arg1 as i32, regs),
        SYS_FORK => crate::process::fork_current(regs),
        SYS_WAITPID => crate::process::wait_current(regs, arg1 as i32, arg2 as *mut i32),
        SYS_EXECVE => sys_execve(
            regs,
            arg1 as *const u8,
            arg2 as *const u32,
            arg3 as *const u32,
            is_user,
        ),
        SYS_CHDIR => sys_chdir(arg1 as *const u8, is_user),
        SYS_LSEEK => sys_lseek(arg1 as i32, arg2 as i32, arg3),
        SYS_OPEN => sys_open(arg1 as *const u8, arg2, is_user),
        SYS_CLOSE => sys_close(arg1 as i32),
        SYS_READ => sys_read(arg1 as i32, arg2 as *mut u8, arg3 as usize, is_user),
        SYS_WRITE => sys_write(arg1 as i32, arg2 as *const u8, arg3 as usize, is_user),
        SYS_GETPID => sys_getpid(),
        SYS_PIPE => sys_pipe(arg1 as *mut i32, is_user),
        SYS_DUP2 => sys_dup2(arg1 as i32, arg2 as i32),
        SYS_STAT => sys_stat(arg1 as *const u8, arg2 as *mut Stat, is_user),
        SYS_FSTAT => sys_fstat(arg1 as i32, arg2 as *mut Stat, is_user),
        SYS_GETCWD => sys_getcwd(arg1 as *mut u8, arg2 as usize, is_user),
        _ => -38, // -ENOSYS
    };

    regs.eax = res as u32;
}

fn sys_exit(code: i32, regs: &Registers) -> i32 {
    if regs.cs & 3 != 3 {
        crate::logln!("[Syscall] exit refused outside ring 3.");
        return EPERM;
    }
    crate::process::exit_current(code)
}

fn translate_ptr(virt_addr: usize, writable: bool, is_user: bool) -> Option<usize> {
    if is_user {
        crate::vmm::translate_user_byte(virt_addr, writable)
    } else {
        crate::vmm::get_phys_addr(virt_addr)
    }
}

fn read_user_cstr(ptr: *const u8, is_user: bool) -> Result<String, i32> {
    if ptr.is_null() {
        return Err(EFAULT);
    }
    let mut buf = [0u8; PATH_MAX];
    for i in 0..buf.len() {
        let addr = (ptr as usize).checked_add(i).ok_or(EFAULT)?;
        let phys = translate_ptr(addr, false, is_user).ok_or(EFAULT)?;
        let byte = unsafe { (phys as *const u8).read_volatile() };
        if byte == 0 {
            return String::from_utf8(buf[..i].to_vec()).map_err(|_| EINVAL);
        }
        buf[i] = byte;
    }
    Err(ENAMETOOLONG)
}

fn copy_to_user(ptr: *mut u8, bytes: &[u8], is_user: bool) -> Result<(), i32> {
    if ptr.is_null() && !bytes.is_empty() {
        return Err(EFAULT);
    }
    if is_user && !crate::vmm::validate_user_buffer(ptr as usize, bytes.len(), true) {
        return Err(EFAULT);
    }
    for (i, &byte) in bytes.iter().enumerate() {
        let addr = (ptr as usize).checked_add(i).ok_or(EFAULT)?;
        let phys = translate_ptr(addr, true, is_user).ok_or(EFAULT)?;
        unsafe {
            (phys as *mut u8).write_volatile(byte);
        }
    }
    Ok(())
}

fn read_user_bytes(ptr: *const u8, count: usize, is_user: bool) -> Result<Vec<u8>, i32> {
    if ptr.is_null() && count > 0 {
        return Err(EFAULT);
    }
    let len = count.min(MAX_IO);
    if is_user && !crate::vmm::validate_user_buffer(ptr as usize, len, false) {
        return Err(EFAULT);
    }
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let addr = (ptr as usize).checked_add(i).ok_or(EFAULT)?;
        let phys = translate_ptr(addr, false, is_user).ok_or(EFAULT)?;
        out.push(unsafe { (phys as *const u8).read_volatile() });
    }
    Ok(out)
}

fn read_user_u32(ptr: *const u32, is_user: bool) -> Result<u32, i32> {
    let base = ptr as usize;
    let mut bytes = [0u8; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let addr = base.checked_add(i).ok_or(EFAULT)?;
        let phys = translate_ptr(addr, false, is_user).ok_or(EFAULT)?;
        *byte = unsafe { (phys as *const u8).read_volatile() };
    }
    Ok(u32::from_le_bytes(bytes))
}

fn read_user_string_array(ptr: *const u32, is_user: bool) -> Result<Vec<String>, i32> {
    if ptr.is_null() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for i in 0..MAX_ARGS {
        let addr = (ptr as usize)
            .checked_add(i * 4)
            .ok_or(EFAULT)?;
        let item = read_user_u32(addr as *const u32, is_user)?;
        if item == 0 {
            return Ok(out);
        }
        out.push(read_user_cstr(item as *const u8, is_user)?);
    }
    Err(E2BIG)
}

fn sys_execve(
    regs: &mut Registers,
    path: *const u8,
    argv_ptr: *const u32,
    envp_ptr: *const u32,
    is_user: bool,
) -> i32 {
    let path_str = match read_user_cstr(path, is_user) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let mut argv = match read_user_string_array(argv_ptr, is_user) {
        Ok(list) => list,
        Err(e) => return e,
    };
    let envp = match read_user_string_array(envp_ptr, is_user) {
        Ok(list) => list,
        Err(e) => return e,
    };
    if argv.is_empty() {
        argv.push(path_str.clone());
    }
    let cwd = crate::process::current_cwd();
    let Some(abs_path) = crate::vfs::resolve_path(&cwd, &path_str) else {
        return EINVAL;
    };
    crate::logln!("[Syscall] execve('{}', argc={}) requested.", abs_path, argv.len());
    let Some(image) = crate::vfs::read_file(&abs_path) else {
        return ENOENT;
    };
    crate::process::exec_current(regs, &image, &path_str, &argv, &envp)
}

fn make_stat(kind: crate::vfs::InodeType, size: usize, fd: u32, offset: usize) -> Stat {
    let (st_type, mode) = match kind {
        crate::vfs::InodeType::File => (ST_TYPE_FILE, 0o644),
        crate::vfs::InodeType::Directory => (ST_TYPE_DIR, 0o755),
        crate::vfs::InodeType::CharDevice => (ST_TYPE_CHAR, 0o600),
    };
    Stat {
        st_type,
        st_size: size as u32,
        st_mode: mode,
        st_fd: fd,
        st_offset: offset as u32,
        st_reserved: 0,
    }
}

fn write_stat(ptr: *mut Stat, stat: Stat, is_user: bool) -> i32 {
    if ptr.is_null() {
        return EFAULT;
    }
    let size = core::mem::size_of::<Stat>();
    let bytes = unsafe { core::slice::from_raw_parts(&stat as *const Stat as *const u8, size) };
    match copy_to_user(ptr as *mut u8, bytes, is_user) {
        Ok(()) => 0,
        Err(e) => e,
    }
}

fn sys_open(path: *const u8, flags: u32, is_user: bool) -> i32 {
    let path_str = match read_user_cstr(path, is_user) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let access = flags & O_ACCMODE;
    if access == 3 {
        return EINVAL;
    }
    let cwd = crate::process::current_cwd();
    let Some(abs_path) = crate::vfs::resolve_path(&cwd, &path_str) else {
        return EINVAL;
    };
    if abs_path.as_bytes().len() >= PATH_MAX {
        return ENAMETOOLONG;
    }
    match crate::vfs::stat(&abs_path) {
        Some((_, crate::vfs::InodeType::Directory, _)) => return EISDIR,
        Some((_, kind, _)) => {
            if kind != crate::vfs::InodeType::File {
                return EISDIR;
            }
            if (flags & O_TRUNC) != 0 && access != O_RDONLY {
                if let Err(e) = crate::vfs::write_file(&abs_path, &[]) {
                    return e;
                }
            }
        }
        None => {
            if (flags & O_CREAT) == 0 {
                return ENOENT;
            }
            if let Err(e) = crate::vfs::write_file(&abs_path, &[]) {
                return e;
            }
        }
    }
    match crate::process::current_open(&abs_path, flags) {
        Ok(fd) => {
            crate::logln!("[Syscall] open('{}', 0x{:X}) -> fd {}", abs_path, flags, fd);
            fd
        }
        Err(e) => e,
    }
}

fn sys_close(fd: i32) -> i32 {
    match crate::process::current_close(fd) {
        Ok(()) => {
            crate::logln!("[Syscall] close(fd {}) -> 0", fd);
            0
        }
        Err(e) => e,
    }
}

fn sys_dup2(oldfd: i32, newfd: i32) -> i32 {
    match crate::process::current_dup2(oldfd, newfd) {
        Ok(fd) => fd,
        Err(e) => e,
    }
}

fn sys_pipe(ptr: *mut i32, is_user: bool) -> i32 {
    if ptr.is_null() {
        return EFAULT;
    }
    if is_user && !crate::vmm::validate_user_buffer(ptr as usize, 8, true) {
        return EFAULT;
    }
    let (read_fd, write_fd) = match crate::process::current_pipe() {
        Ok(pair) => pair,
        Err(e) => return e,
    };
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&read_fd.to_le_bytes());
    bytes[4..].copy_from_slice(&write_fd.to_le_bytes());
    if let Err(e) = copy_to_user(ptr as *mut u8, &bytes, is_user) {
        let _ = crate::process::current_close(read_fd);
        let _ = crate::process::current_close(write_fd);
        return e;
    }
    0
}

fn sys_lseek(fd: i32, offset: i32, whence: u32) -> i32 {
    let Some(info) = crate::process::current_fd_get(fd) else {
        return EBADF;
    };
    if info.kind != FdKind::VfsFile {
        return ESPIPE;
    }
    let base: i64 = match whence {
        SEEK_SET => 0,
        SEEK_CUR => info.offset as i64,
        SEEK_END => match crate::vfs::stat(info.get_path()) {
            Some((_, _, size)) => size as i64,
            None => return ENOENT,
        },
        _ => return EINVAL,
    };
    let Some(new_off) = base.checked_add(offset as i64) else {
        return EINVAL;
    };
    if new_off < 0 || new_off > i32::MAX as i64 {
        return EINVAL;
    }
    crate::process::current_fd_set_offset(fd, new_off as usize);
    crate::logln!("[Syscall] lseek(fd {}, offset {}, whence {}) -> {}", fd, offset, whence, new_off);
    new_off as i32
}

fn sys_stat(path: *const u8, statbuf: *mut Stat, is_user: bool) -> i32 {
    let path_str = match read_user_cstr(path, is_user) {
        Ok(s) => s,
        Err(e) => return e,
    };
    if statbuf.is_null() {
        return EFAULT;
    }
    let cwd = crate::process::current_cwd();
    let Some((_, kind, size)) = crate::vfs::stat_in(&cwd, &path_str) else {
        return ENOENT;
    };
    write_stat(statbuf, make_stat(kind, size, 0, 0), is_user)
}

fn sys_fstat(fd: i32, statbuf: *mut Stat, is_user: bool) -> i32 {
    let Some(info) = crate::process::current_fd_get(fd) else {
        return EBADF;
    };
    let stat = match info.kind {
        FdKind::VfsFile => match crate::vfs::stat(info.get_path()) {
            Some((_, kind, size)) => make_stat(kind, size, fd as u32, info.offset),
            None => return ENOENT,
        },
        FdKind::ConsoleIn | FdKind::ConsoleOut => Stat {
            st_type: ST_TYPE_CHAR,
            st_size: 0,
            st_mode: 0o600,
            st_fd: fd as u32,
            st_offset: 0,
            st_reserved: 0,
        },
        FdKind::PipeRead(id) => Stat {
            st_type: ST_TYPE_FIFO,
            st_size: crate::fd::pipe_len(id) as u32,
            st_mode: 0o600,
            st_fd: fd as u32,
            st_offset: 0,
            st_reserved: 0,
        },
        FdKind::PipeWrite(id) => Stat {
            st_type: ST_TYPE_FIFO,
            st_size: crate::fd::pipe_len(id) as u32,
            st_mode: 0o600,
            st_fd: fd as u32,
            st_offset: 0,
            st_reserved: 0,
        },
    };
    write_stat(statbuf, stat, is_user)
}

fn sys_chdir(path: *const u8, is_user: bool) -> i32 {
    let path_str = match read_user_cstr(path, is_user) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let cwd = crate::process::current_cwd();
    let target = match crate::vfs::resolve_directory(&cwd, &path_str) {
        Ok(target) => target,
        Err(e) => return e,
    };
    if !crate::process::set_current_cwd(&target) {
        return ENAMETOOLONG;
    }
    crate::logln!("[Syscall] chdir('{}') -> '{}'", path_str, target);
    0
}

fn sys_getcwd(buf: *mut u8, size: usize, is_user: bool) -> i32 {
    if buf.is_null() {
        return EFAULT;
    }
    let cwd = crate::process::current_cwd();
    let bytes = cwd.as_bytes();
    let needed = bytes.len() + 1;
    if size < needed {
        return ERANGE;
    }
    let mut out = [0u8; PATH_MAX];
    out[..bytes.len()].copy_from_slice(bytes);
    if let Err(e) = copy_to_user(buf, &out[..needed], is_user) {
        return e;
    }
    needed as i32
}

fn sys_read(fd: i32, buf: *mut u8, count: usize, is_user: bool) -> i32 {
    if count == 0 {
        return 0;
    }
    if buf.is_null() {
        return EFAULT;
    }
    if is_user && !crate::vmm::validate_user_buffer(buf as usize, count, true) {
        return EFAULT;
    }
    let Some(info) = crate::process::current_fd_get(fd) else {
        return EBADF;
    };

    match info.kind {
        FdKind::ConsoleIn => {
            if crate::commands::has_pipe_stdin() {
                let mut kbuf = [0u8; 512];
                let limit = count.min(kbuf.len());
                let n = crate::commands::read_pipe_stdin(&mut kbuf[..limit]);
                if let Err(e) = copy_to_user(buf, &kbuf[..n], is_user) {
                    return e;
                }
                return n as i32;
            }
            let mut read_bytes = 0;
            while read_bytes < count {
                if unsafe { keyboard_has_char() } {
                    let ch = unsafe { keyboard_getchar() };
                    let byte = (ch & 0xFF) as u8;
                    if byte != 0 {
                        if let Err(e) =
                            copy_to_user(unsafe { buf.add(read_bytes) }, &[byte], is_user)
                        {
                            return if read_bytes > 0 { read_bytes as i32 } else { e };
                        }
                        read_bytes += 1;
                        if byte == b'\n' {
                            break;
                        }
                    }
                } else {
                    if read_bytes > 0 {
                        break;
                    }
                    crate::process::yield_now();
                }
            }
            read_bytes as i32
        }
        FdKind::VfsFile => {
            if (info.flags & O_ACCMODE) == O_WRONLY {
                return EBADF;
            }
            let mut kbuf = [0u8; 512];
            let to_read = count.min(kbuf.len());
            match crate::vfs::read_file_offset(info.get_path(), info.offset, &mut kbuf[..to_read]) {
                Ok(n) => {
                    if let Err(e) = copy_to_user(buf, &kbuf[..n], is_user) {
                        return e;
                    }
                    crate::process::current_fd_advance(fd, n);
                    n as i32
                }
                Err(e) => e,
            }
        }
        FdKind::PipeRead(id) => {
            let mut kbuf = [0u8; 512];
            let to_read = count.min(kbuf.len());
            loop {
                match crate::fd::pipe_read_attempt(id, &mut kbuf[..to_read]) {
                    Ok(0) => return 0,
                    Ok(n) => {
                        if let Err(e) = copy_to_user(buf, &kbuf[..n], is_user) {
                            return e;
                        }
                        return n as i32;
                    }
                    Err(e) if e == EAGAIN => {
                        if !crate::fd::pipe_has_writers(id) {
                            continue;
                        }
                        crate::process::yield_now();
                    }
                    Err(e) => return e,
                }
            }
        }
        FdKind::PipeWrite(_) | FdKind::ConsoleOut => EBADF,
    }
}

fn sys_write(fd: i32, buf: *const u8, count: usize, is_user: bool) -> i32 {
    if count == 0 {
        return 0;
    }
    if buf.is_null() {
        return EFAULT;
    }
    let Some(info) = crate::process::current_fd_get(fd) else {
        return EBADF;
    };
    let bytes = match read_user_bytes(buf, count, is_user) {
        Ok(bytes) => bytes,
        Err(e) => return e,
    };

    match info.kind {
        FdKind::ConsoleOut => {
            if !crate::vga::write_capture_bytes(&bytes) {
                if let Ok(s) = core::str::from_utf8(&bytes) {
                    crate::print!("{}", s);
                    crate::log!("[Syscall stdout] {}", s);
                } else {
                    for &b in &bytes {
                        crate::print!("{}", b as char);
                    }
                }
            }
            bytes.len() as i32
        }
        FdKind::VfsFile => {
            if (info.flags & O_ACCMODE) == O_RDONLY {
                return EBADF;
            }
            let path = info.get_path();
            let mut data = crate::vfs::read_file(path).unwrap_or_default();
            let start = if (info.flags & O_APPEND) != 0 {
                data.len()
            } else {
                info.offset
            };
            let Some(end) = start.checked_add(bytes.len()) else {
                return EINVAL;
            };
            if data.len() < end {
                data.resize(end, 0);
            }
            data[start..end].copy_from_slice(&bytes);
            if let Err(e) = crate::vfs::write_file(path, &data) {
                return e;
            }
            crate::process::current_fd_set_offset(fd, end);
            bytes.len() as i32
        }
        FdKind::PipeWrite(id) => {
            let mut written = 0;
            while written < bytes.len() {
                match crate::fd::pipe_write_attempt(id, &bytes[written..]) {
                    Ok(0) => break,
                    Ok(n) => written += n,
                    Err(e) if e == EAGAIN => {
                        if !crate::fd::pipe_has_readers(id) {
                            return if written > 0 { written as i32 } else { EPIPE };
                        }
                        crate::process::yield_now();
                    }
                    Err(e) => {
                        return if written > 0 { written as i32 } else { e };
                    }
                }
            }
            written as i32
        }
        FdKind::PipeRead(_) | FdKind::ConsoleIn => EBADF,
    }
}

fn sys_getpid() -> i32 {
    let pid = crate::process::current_pid() as i32;
    crate::logln!("[Syscall] getpid -> {}", pid);
    pid
}