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
pub const SYS_GETDENTS: u32 = 141;
pub const SYS_GETCWD: u32 = 183;
pub const SYS_POLL_EVENT: u32 = 240;
pub const SYS_CONSOLE_CTL: u32 = 241;
pub const SYS_KERNEL_EXEC: u32 = 242;

pub const ST_TYPE_FILE: u32 = 1;
pub const ST_TYPE_DIR: u32 = 2;
pub const ST_TYPE_CHAR: u32 = 3;
pub const ST_TYPE_FIFO: u32 = 4;

pub const DIRENT_NAME_MAX: usize = 64;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Dirent {
    pub d_type: u32,
    pub d_size: u32,
    pub d_name_len: u32,
    pub d_name: [u8; DIRENT_NAME_MAX],
}

impl Dirent {
    pub const fn empty() -> Self {
        Self {
            d_type: 0,
            d_size: 0,
            d_name_len: 0,
            d_name: [0; DIRENT_NAME_MAX],
        }
    }
}

pub const EVT_NONE: u32 = 0;
pub const EVT_KEY: u32 = 1;
pub const EVT_RUN_CMD: u32 = 2;
pub const EVT_FILL_CMD: u32 = 3;
pub const EVT_CLICK_CELL: u32 = 4;

pub const SHELL_EVENT_BUF_MAX: usize = 256;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct ShellEvent {
    pub kind: u32,
    pub code: u32,
    pub data_len: u32,
    pub data: [u8; SHELL_EVENT_BUF_MAX],
}

impl ShellEvent {
    pub const fn empty() -> Self {
        Self {
            kind: EVT_NONE,
            code: 0,
            data_len: 0,
            data: [0; SHELL_EVENT_BUF_MAX],
        }
    }
}

// SYS_CONSOLE_CTL operations
pub const CON_CLEAR: u32 = 1;
pub const CON_GET_DIMS: u32 = 2;
pub const CON_GET_CURSOR: u32 = 3;
pub const CON_SET_CURSOR: u32 = 4;
pub const CON_SET_COLOR: u32 = 5;
pub const CON_PUTCHAR_AT: u32 = 6;
pub const CON_PUTCHAR: u32 = 7;
pub const CON_IS_RICH: u32 = 8;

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
