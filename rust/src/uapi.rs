//! Kernel <-> userland ABI definitions (`int 0x80`).
//!
//! Keep synchronized with `include/uapi/{syscall,stat,errno}.h`.

pub const SYSCALL_VECTOR: u8 = 0x80;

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

/// Negated errno values returned directly by syscall handlers.
pub mod errno {
    pub const EPERM: i32 = -1;
    pub const ENOENT: i32 = -2;
    pub const E2BIG: i32 = -7;
    pub const ENOEXEC: i32 = -8;
    pub const EBADF: i32 = -9;
    pub const ECHILD: i32 = -10;
    pub const EAGAIN: i32 = -11;
    pub const ENOMEM: i32 = -12;
    pub const EFAULT: i32 = -14;
    pub const EBUSY: i32 = -16;
    pub const EEXIST: i32 = -17;
    pub const ENOTDIR: i32 = -20;
    pub const EISDIR: i32 = -21;
    pub const EINVAL: i32 = -22;
    pub const ENFILE: i32 = -23;
    pub const EMFILE: i32 = -24;
    pub const ESPIPE: i32 = -29;
    pub const EPIPE: i32 = -32;
    pub const ERANGE: i32 = -34;
    pub const ENAMETOOLONG: i32 = -36;
    pub const ENOSYS: i32 = -38;
    pub const ENOTEMPTY: i32 = -39;
}
