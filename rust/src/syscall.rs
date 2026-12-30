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

pub use crate::uapi::{
    Dirent, ShellEvent, Stat, CON_CLEAR, CON_GET_CURSOR, CON_GET_DIMS, CON_IS_RICH, CON_PUTCHAR,
    CON_PUTCHAR_AT, CON_SET_COLOR, CON_SET_CURSOR, DIRENT_NAME_MAX, EVT_CLICK_CELL, EVT_FILL_CMD,
    EVT_KEY, EVT_NONE, EVT_RUN_CMD, SHELL_EVENT_BUF_MAX, ST_TYPE_CHAR, ST_TYPE_DIR, ST_TYPE_FIFO,
    ST_TYPE_FILE, SYSCALL_VECTOR, SYS_CHDIR, SYS_CLOSE, SYS_CONSOLE_CTL, SYS_DUP2, SYS_EXECVE,
    SYS_EXIT, SYS_FORK, SYS_FSTAT, SYS_GETCWD, SYS_GETDENTS, SYS_GETPID, SYS_KERNEL_EXEC,
    SYS_LSEEK, SYS_OPEN, SYS_PIPE, SYS_POLL_EVENT, SYS_READ, SYS_STAT, SYS_WAITPID, SYS_WRITE,
};
use crate::uapi::errno::{
    E2BIG, EAGAIN, EBADF, EFAULT, EINVAL, EISDIR, ENAMETOOLONG, ENOENT, ENOSYS, EPERM, EPIPE,
    ERANGE, ESPIPE,
};

const MAX_ARGS: usize = 32;
const MAX_IO: usize = 65536;
const MAX_KERNEL_EXEC_ARGS: usize = 64;
const MAX_KERNEL_EXEC_BUF: usize = 4096;

static mut SHELL_PREV_LEFT: bool = false;
static mut SHELL_PREV_RIGHT: bool = false;

extern "C" {
    pub(crate) fn isr_register_handler(n: u8, handler: extern "C" fn(&mut Registers));
    fn keyboard_getchar() -> u16;
    fn keyboard_has_char() -> bool;
}

pub fn init() {
    unsafe {
        isr_register_handler(SYSCALL_VECTOR, syscall_dispatcher);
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
        SYS_GETDENTS => sys_getdents(arg1 as *const u8, arg2 as *mut Dirent, arg3 as usize, is_user),
        SYS_GETCWD => sys_getcwd(arg1 as *mut u8, arg2 as usize, is_user),
        SYS_POLL_EVENT => sys_poll_event(arg1 as *mut ShellEvent, is_user),
        SYS_CONSOLE_CTL => sys_console_ctl(arg1, arg2, arg3),
        SYS_KERNEL_EXEC => sys_kernel_exec(arg1 as usize, arg2 as *const u8, arg3 as usize, is_user),
        _ => ENOSYS,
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

fn sys_getdents(
    path: *const u8,
    out_ptr: *mut Dirent,
    max_entries: usize,
    is_user: bool,
) -> i32 {
    if out_ptr.is_null() {
        return EFAULT;
    }
    let path_str = match read_user_cstr(path, is_user) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let cwd = crate::process::current_cwd();
    let Some(abs_path) = crate::vfs::resolve_path(&cwd, &path_str) else {
        return ENOENT;
    };
    let entries = match crate::vfs::list_dir(&abs_path) {
        Ok(list) => list,
        Err(e) => return e,
    };

    let count = entries.len().min(max_entries);
    let entry_size = core::mem::size_of::<Dirent>();
    let total_bytes = match count.checked_mul(entry_size) {
        Some(n) => n,
        None => return EINVAL,
    };
    if is_user && !crate::vmm::validate_user_buffer(out_ptr as usize, total_bytes, true) {
        return EFAULT;
    }

    for (i, (name, size, kind)) in entries.into_iter().take(count).enumerate() {
        let mut dirent = Dirent::empty();
        dirent.d_type = match kind {
            crate::vfs::InodeType::File => ST_TYPE_FILE,
            crate::vfs::InodeType::Directory => ST_TYPE_DIR,
            crate::vfs::InodeType::CharDevice => ST_TYPE_CHAR,
        };
        dirent.d_size = size as u32;
        let bytes = name.as_bytes();
        let len = bytes.len().min(DIRENT_NAME_MAX - 1);
        dirent.d_name[..len].copy_from_slice(&bytes[..len]);
        dirent.d_name_len = len as u32;

        let raw = unsafe {
            core::slice::from_raw_parts(&dirent as *const Dirent as *const u8, entry_size)
        };
        let dst = unsafe { (out_ptr as *mut u8).add(i * entry_size) };
        if let Err(e) = copy_to_user(dst, raw, is_user) {
            return e;
        }
    }
    count as i32
}

fn poll_mouse_event() -> Option<ShellEvent> {
    if !crate::framebuffer::is_active() {
        return None;
    }
    let st = crate::mouse::get_state();
    let mx = st.x.max(0) as usize;
    let my = st.y.max(0) as usize;

    crate::canvas::update_hover(mx, my);
    crate::framebuffer::render_mouse_cursor(mx, my);

    let (left_clicked, right_clicked) = unsafe {
        let lc = st.left && !SHELL_PREV_LEFT;
        let rc = st.right && !SHELL_PREV_RIGHT;
        SHELL_PREV_LEFT = st.left;
        SHELL_PREV_RIGHT = st.right;
        (lc, rc)
    };

    if left_clicked {
        if let Some(action) = crate::canvas::click_at(mx, my, false) {
            let mut ev = ShellEvent::empty();
            let (kind, cmd) = match action {
                crate::canvas_core::WidgetAction::RunCommand(s) => (EVT_RUN_CMD, s),
                crate::canvas_core::WidgetAction::FillCommand(s) => (EVT_FILL_CMD, s),
            };
            let bytes = cmd.as_bytes();
            let len = bytes.len().min(SHELL_EVENT_BUF_MAX);
            ev.kind = kind;
            ev.data_len = len as u32;
            ev.data[..len].copy_from_slice(&bytes[..len]);
            return Some(ev);
        }
        let cx = mx / crate::font::FONT_W;
        let cy = my / crate::font::FONT_H;
        let mut ev = ShellEvent::empty();
        ev.kind = EVT_CLICK_CELL;
        ev.code = (cx as u32 & 0xFFFF) | ((cy as u32 & 0xFFFF) << 16);
        return Some(ev);
    } else if right_clicked {
        if let Some(action) = crate::canvas::click_at(mx, my, true) {
            let mut ev = ShellEvent::empty();
            let (kind, cmd) = match action {
                crate::canvas_core::WidgetAction::RunCommand(s) => (EVT_RUN_CMD, s),
                crate::canvas_core::WidgetAction::FillCommand(s) => (EVT_FILL_CMD, s),
            };
            let bytes = cmd.as_bytes();
            let len = bytes.len().min(SHELL_EVENT_BUF_MAX);
            ev.kind = kind;
            ev.data_len = len as u32;
            ev.data[..len].copy_from_slice(&bytes[..len]);
            return Some(ev);
        }
    }
    None
}

fn sys_poll_event(event_ptr: *mut ShellEvent, is_user: bool) -> i32 {
    if event_ptr.is_null() {
        return EFAULT;
    }
    let size = core::mem::size_of::<ShellEvent>();
    if is_user && !crate::vmm::validate_user_buffer(event_ptr as usize, size, true) {
        return EFAULT;
    }

    let event = loop {
        if unsafe { keyboard_has_char() } {
            let key = unsafe { keyboard_getchar() };
            let mut ev = ShellEvent::empty();
            ev.kind = EVT_KEY;
            ev.code = key as u32;
            break ev;
        }
        crate::net::poll();
        if let Some(ev) = poll_mouse_event() {
            break ev;
        }
        if unsafe { keyboard_has_char() } {
            let key = unsafe { keyboard_getchar() };
            let mut ev = ShellEvent::empty();
            ev.kind = EVT_KEY;
            ev.code = key as u32;
            break ev;
        }
        crate::process::yield_now();
    };

    let bytes = unsafe {
        core::slice::from_raw_parts(&event as *const ShellEvent as *const u8, size)
    };
    if let Err(e) = copy_to_user(event_ptr as *mut u8, bytes, is_user) {
        return e;
    }
    event.kind as i32
}

fn sys_console_ctl(op: u32, a1: u32, a2: u32) -> i32 {
    match op {
        CON_CLEAR => {
            crate::vga::clear_screen();
            0
        }
        CON_GET_DIMS => {
            let (cols, rows) = crate::vga::get_dimensions();
            ((cols as u32 & 0xFFFF) | ((rows as u32 & 0xFFFF) << 16)) as i32
        }
        CON_GET_CURSOR => {
            let (x, y) = crate::vga::get_cursor();
            ((x as u32 & 0xFFFF) | ((y as u32 & 0xFFFF) << 16)) as i32
        }
        CON_SET_CURSOR => {
            crate::vga::set_cursor(a1 as usize, a2 as usize);
            0
        }
        CON_SET_COLOR => {
            crate::vga::set_color(
                crate::vga::Color::from_u8(a1 as u8),
                crate::vga::Color::from_u8(a2 as u8),
            );
            0
        }
        CON_PUTCHAR_AT => {
            let ch = (a1 & 0xFF) as u8;
            let attr = ((a1 >> 8) & 0xFF) as u8;
            let x = (a2 & 0xFFFF) as usize;
            let y = ((a2 >> 16) & 0xFFFF) as usize;
            crate::vga::putchar_at(ch, attr, x, y);
            0
        }
        CON_PUTCHAR => {
            crate::vga::putchar((a1 & 0xFF) as u8);
            0
        }
        CON_IS_RICH => {
            if crate::canvas::is_rich_enabled() {
                1
            } else {
                0
            }
        }
        _ => EINVAL,
    }
}

fn drain_fd_to_vec(fd: i32) -> Option<Vec<u8>> {
    let info = crate::process::current_fd_get(fd)?;
    match info.kind {
        FdKind::ConsoleIn => None,
        FdKind::VfsFile => {
            if (info.flags & O_ACCMODE) == O_WRONLY {
                return Some(Vec::new());
            }
            let mut out = Vec::new();
            let mut tmp = [0u8; 512];
            let mut off = info.offset;
            loop {
                match crate::vfs::read_file_offset(info.get_path(), off, &mut tmp) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        out.extend_from_slice(&tmp[..n]);
                        off += n;
                    }
                }
            }
            crate::process::current_fd_set_offset(fd, off);
            Some(out)
        }
        FdKind::PipeRead(id) => {
            let mut out = Vec::new();
            let mut tmp = [0u8; 512];
            loop {
                match crate::fd::pipe_read_attempt(id, &mut tmp) {
                    Ok(0) => break,
                    Ok(n) => out.extend_from_slice(&tmp[..n]),
                    Err(e) if e == EAGAIN => {
                        if !crate::fd::pipe_has_writers(id) {
                            continue;
                        }
                        crate::process::yield_now();
                    }
                    Err(_) => break,
                }
            }
            Some(out)
        }
        FdKind::PipeWrite(_) | FdKind::ConsoleOut => None,
    }
}

fn write_kernel_bytes_to_fd(fd: i32, bytes: &[u8]) -> Result<(), i32> {
    let Some(info) = crate::process::current_fd_get(fd) else {
        return Err(EBADF);
    };
    match info.kind {
        FdKind::ConsoleOut => Ok(()),
        FdKind::VfsFile => {
            if (info.flags & O_ACCMODE) == O_RDONLY {
                return Err(EBADF);
            }
            let path = info.get_path();
            let mut data = crate::vfs::read_file(path).unwrap_or_default();
            let start = if (info.flags & O_APPEND) != 0 {
                data.len()
            } else {
                info.offset
            };
            let end = start.checked_add(bytes.len()).ok_or(EINVAL)?;
            if data.len() < end {
                data.resize(end, 0);
            }
            data[start..end].copy_from_slice(bytes);
            crate::vfs::write_file(path, &data)?;
            crate::process::current_fd_set_offset(fd, end);
            Ok(())
        }
        FdKind::PipeWrite(id) => {
            let mut written = 0;
            while written < bytes.len() {
                match crate::fd::pipe_write_attempt(id, &bytes[written..]) {
                    Ok(0) => break,
                    Ok(n) => written += n,
                    Err(e) if e == EAGAIN => {
                        if !crate::fd::pipe_has_readers(id) {
                            return Err(EPIPE);
                        }
                        crate::process::yield_now();
                    }
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        }
        FdKind::PipeRead(_) | FdKind::ConsoleIn => Err(EBADF),
    }
}

fn sys_kernel_exec(
    argc: usize,
    packed_ptr: *const u8,
    packed_len: usize,
    is_user: bool,
) -> i32 {
    if argc == 0 || argc > MAX_KERNEL_EXEC_ARGS || packed_len > MAX_KERNEL_EXEC_BUF {
        return EINVAL;
    }
    let raw = match read_user_bytes(packed_ptr, packed_len, is_user) {
        Ok(b) => b,
        Err(e) => return e,
    };
    let mut argv = Vec::with_capacity(argc);
    let mut start = 0usize;
    for i in 0..raw.len() {
        if raw[i] == 0 {
            let Ok(s) = core::str::from_utf8(&raw[start..i]) else {
                return EINVAL;
            };
            argv.push(String::from(s));
            start = i + 1;
            if argv.len() == argc {
                break;
            }
        }
    }
    if argv.len() != argc {
        return EINVAL;
    }

    // Keep kernel VFS cwd synchronized with the calling Ring 3 process cwd.
    let proc_cwd = crate::process::current_cwd();
    let _ = crate::vfs::change_dir(&proc_cwd);
    crate::commands::set_env("PWD", &proc_cwd);

    // Wire redirected/piped stdin into kernel command buffer before execution.
    if let Some(stdin_data) = drain_fd_to_vec(0) {
        crate::commands::set_pipe_stdin(Some(stdin_data));
    }

    let redirect_out = crate::process::current_fd_get(1)
        .is_some_and(|info| info.kind != FdKind::ConsoleOut);
    if redirect_out {
        crate::vga::begin_capture();
    }

    let status = crate::commands::execute_direct_argv(&argv);

    let captured = if redirect_out {
        Some(crate::vga::end_capture())
    } else {
        None
    };
    crate::commands::set_pipe_stdin(None);

    // Sync any directory change back into the calling Ring 3 process cwd.
    let new_cwd = crate::vfs::current_dir();
    crate::process::set_current_cwd(&new_cwd);

    if let Some(bytes) = captured {
        if let Err(e) = write_kernel_bytes_to_fd(1, &bytes) {
            return e;
        }
    }
    status
}