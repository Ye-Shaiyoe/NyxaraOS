pub const MAX_FDS: usize = 16;
pub const PATH_MAX: usize = 128;
pub const MAX_OPEN_FILES: usize = 64;
pub const MAX_PIPES: usize = 8;
pub const PIPE_BUF_SIZE: usize = 1024;

pub const O_RDONLY: u32 = 0;
pub const O_WRONLY: u32 = 1;
pub const O_RDWR: u32 = 2;
pub const O_ACCMODE: u32 = 3;
pub const O_CREAT: u32 = 0x40;
pub const O_TRUNC: u32 = 0x200;
pub const O_APPEND: u32 = 0x400;

pub const SEEK_SET: u32 = 0;
pub const SEEK_CUR: u32 = 1;
pub const SEEK_END: u32 = 2;

const EBADF: i32 = -9;
const EMFILE: i32 = -24;
const ENFILE: i32 = -23;
const EAGAIN: i32 = -11;
const EPIPE: i32 = -32;
const ENAMETOOLONG: i32 = -36;

#[cfg(target_arch = "x86")]
fn irq_save() -> u32 {
    let flags: u32;
    unsafe {
        core::arch::asm!(
            "pushfd",
            "pop {0}",
            "cli",
            out(reg) flags,
            options(nomem, preserves_flags)
        );
    }
    flags
}

#[cfg(not(target_arch = "x86"))]
fn irq_save() -> u32 {
    0
}

#[cfg(target_arch = "x86")]
fn irq_restore(flags: u32) {
    if (flags & (1 << 9)) != 0 {
        unsafe {
            core::arch::asm!("sti", options(nomem, nostack));
        }
    }
}

#[cfg(not(target_arch = "x86"))]
fn irq_restore(_flags: u32) {}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum FdKind {
    ConsoleIn,
    ConsoleOut,
    VfsFile,
    PipeRead(u8),
    PipeWrite(u8),
}

#[derive(Copy, Clone)]
pub struct FileDesc {
    pub kind: FdKind,
    pub path: [u8; PATH_MAX],
    pub offset: usize,
    pub flags: u32,
}

impl FileDesc {
    pub const fn empty() -> Self {
        Self {
            kind: FdKind::ConsoleIn,
            path: [0; PATH_MAX],
            offset: 0,
            flags: 0,
        }
    }

    pub fn get_path(&self) -> &str {
        let len = self
            .path
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.path.len());
        core::str::from_utf8(&self.path[..len]).unwrap_or("")
    }

    pub fn set_path(&mut self, p: &str) -> bool {
        let bytes = p.as_bytes();
        if bytes.len() >= PATH_MAX {
            return false;
        }
        self.path = [0; PATH_MAX];
        self.path[..bytes.len()].copy_from_slice(bytes);
        true
    }
}

#[derive(Copy, Clone)]
struct OpenFile {
    used: bool,
    refs: u16,
    desc: FileDesc,
}

impl OpenFile {
    const fn empty() -> Self {
        Self {
            used: false,
            refs: 0,
            desc: FileDesc::empty(),
        }
    }
}

#[derive(Copy, Clone)]
struct Pipe {
    used: bool,
    buf: [u8; PIPE_BUF_SIZE],
    read_pos: usize,
    write_pos: usize,
    len: usize,
    readers: u32,
    writers: u32,
}

impl Pipe {
    const fn empty() -> Self {
        Self {
            used: false,
            buf: [0; PIPE_BUF_SIZE],
            read_pos: 0,
            write_pos: 0,
            len: 0,
            readers: 0,
            writers: 0,
        }
    }
}

static mut OPEN_FILES: [OpenFile; MAX_OPEN_FILES] = [OpenFile::empty(); MAX_OPEN_FILES];
static mut PIPES: [Pipe; MAX_PIPES] = [Pipe::empty(); MAX_PIPES];

fn alloc_open_locked(kind: FdKind, path: &str, flags: u32) -> Result<usize, i32> {
    unsafe {
        for i in 0..MAX_OPEN_FILES {
            if !OPEN_FILES[i].used {
                let mut desc = FileDesc {
                    kind,
                    path: [0; PATH_MAX],
                    offset: 0,
                    flags,
                };
                if !desc.set_path(path) {
                    return Err(ENAMETOOLONG);
                }
                OPEN_FILES[i] = OpenFile {
                    used: true,
                    refs: 1,
                    desc,
                };
                return Ok(i);
            }
        }
    }
    Err(ENFILE)
}

fn alloc_open(kind: FdKind, path: &str, flags: u32) -> Result<usize, i32> {
    let saved = irq_save();
    let res = alloc_open_locked(kind, path, flags);
    irq_restore(saved);
    res
}

fn retain_open_locked(idx: usize) -> bool {
    unsafe {
        if idx >= MAX_OPEN_FILES || !OPEN_FILES[idx].used {
            return false;
        }
        if OPEN_FILES[idx].refs == u16::MAX {
            return false;
        }
        OPEN_FILES[idx].refs += 1;
        true
    }
}

fn release_open_locked(idx: usize) {
    unsafe {
        if idx >= MAX_OPEN_FILES || !OPEN_FILES[idx].used {
            return;
        }
        if OPEN_FILES[idx].refs > 1 {
            OPEN_FILES[idx].refs -= 1;
            return;
        }
        let kind = OPEN_FILES[idx].desc.kind;
        OPEN_FILES[idx] = OpenFile::empty();
        match kind {
            FdKind::PipeRead(id) => release_pipe_end(id as usize, true),
            FdKind::PipeWrite(id) => release_pipe_end(id as usize, false),
            _ => {}
        }
    }
}

unsafe fn release_pipe_end(id: usize, reader: bool) {
    if id >= MAX_PIPES || !PIPES[id].used {
        return;
    }
    if reader {
        PIPES[id].readers = PIPES[id].readers.saturating_sub(1);
    } else {
        PIPES[id].writers = PIPES[id].writers.saturating_sub(1);
    }
    if PIPES[id].readers == 0 && PIPES[id].writers == 0 {
        PIPES[id] = Pipe::empty();
    }
}

fn create_pipe_pair_locked() -> Result<(usize, usize), i32> {
    unsafe {
        let mut pipe_id = None;
        for i in 0..MAX_PIPES {
            if !PIPES[i].used {
                PIPES[i] = Pipe {
                    used: true,
                    buf: [0; PIPE_BUF_SIZE],
                    read_pos: 0,
                    write_pos: 0,
                    len: 0,
                    readers: 1,
                    writers: 1,
                };
                pipe_id = Some(i);
                break;
            }
        }
        let Some(pipe_id) = pipe_id else {
            return Err(ENFILE);
        };

        let read_idx = match alloc_open_locked(FdKind::PipeRead(pipe_id as u8), "", O_RDONLY) {
            Ok(idx) => idx,
            Err(e) => {
                PIPES[pipe_id] = Pipe::empty();
                return Err(e);
            }
        };
        let write_idx = match alloc_open_locked(FdKind::PipeWrite(pipe_id as u8), "", O_WRONLY) {
            Ok(idx) => idx,
            Err(e) => {
                release_open_locked(read_idx);
                PIPES[pipe_id] = Pipe::empty();
                return Err(e);
            }
        };
        Ok((read_idx, write_idx))
    }
}

#[derive(Copy, Clone)]
pub struct FdTable {
    slots: [i16; MAX_FDS],
}

impl FdTable {
    pub const fn new() -> Self {
        Self {
            slots: [-1; MAX_FDS],
        }
    }

    pub fn init_stdio(&mut self) -> Result<(), i32> {
        let cin = alloc_open(FdKind::ConsoleIn, "", O_RDONLY)?;
        let cout = match alloc_open(FdKind::ConsoleOut, "", O_WRONLY) {
            Ok(v) => v,
            Err(e) => {
                let saved = irq_save();
                release_open_locked(cin);
                irq_restore(saved);
                return Err(e);
            }
        };
        let cerr = match alloc_open(FdKind::ConsoleOut, "", O_WRONLY) {
            Ok(v) => v,
            Err(e) => {
                let saved = irq_save();
                release_open_locked(cin);
                release_open_locked(cout);
                irq_restore(saved);
                return Err(e);
            }
        };
        self.slots = [-1; MAX_FDS];
        self.slots[0] = cin as i16;
        self.slots[1] = cout as i16;
        self.slots[2] = cerr as i16;
        Ok(())
    }

    /// Clone the table for fork: each open file description is shared by refcount.
    pub fn fork_clone(&self) -> Result<Self, i32> {
        let saved = irq_save();
        let mut out = Self::new();
        for i in 0..MAX_FDS {
            let idx = self.slots[i];
            if idx >= 0 {
                if !retain_open_locked(idx as usize) {
                    for j in 0..i {
                        let prev = out.slots[j];
                        if prev >= 0 {
                            release_open_locked(prev as usize);
                        }
                    }
                    irq_restore(saved);
                    return Err(EMFILE);
                }
                out.slots[i] = idx;
            }
        }
        irq_restore(saved);
        Ok(out)
    }

    pub fn open_file(&mut self, path: &str, flags: u32) -> Result<i32, i32> {
        if path.as_bytes().len() >= PATH_MAX {
            return Err(ENAMETOOLONG);
        }
        let mut free_slot = None;
        for i in 0..MAX_FDS {
            if self.slots[i] < 0 {
                free_slot = Some(i);
                break;
            }
        }
        let Some(fd) = free_slot else {
            return Err(EMFILE);
        };
        let idx = alloc_open(FdKind::VfsFile, path, flags)?;
        self.slots[fd] = idx as i16;
        Ok(fd as i32)
    }

    pub fn close(&mut self, fd: i32) -> Result<(), i32> {
        if fd < 0 || fd as usize >= MAX_FDS {
            return Err(EBADF);
        }
        let slot = &mut self.slots[fd as usize];
        if *slot < 0 {
            return Err(EBADF);
        }
        let idx = *slot as usize;
        *slot = -1;
        let saved = irq_save();
        release_open_locked(idx);
        irq_restore(saved);
        Ok(())
    }

    pub fn dup2(&mut self, oldfd: i32, newfd: i32) -> Result<i32, i32> {
        if oldfd < 0
            || newfd < 0
            || oldfd as usize >= MAX_FDS
            || newfd as usize >= MAX_FDS
        {
            return Err(EBADF);
        }
        let old_slot = self.slots[oldfd as usize];
        if old_slot < 0 {
            return Err(EBADF);
        }
        if oldfd == newfd {
            return Ok(newfd);
        }
        let saved = irq_save();
        if !retain_open_locked(old_slot as usize) {
            irq_restore(saved);
            return Err(EMFILE);
        }
        let prev = self.slots[newfd as usize];
        self.slots[newfd as usize] = old_slot;
        if prev >= 0 {
            release_open_locked(prev as usize);
        }
        irq_restore(saved);
        Ok(newfd)
    }

    pub fn pipe(&mut self) -> Result<(i32, i32), i32> {
        let mut fds = [None, None];
        for i in 0..MAX_FDS {
            if self.slots[i] < 0 {
                if fds[0].is_none() {
                    fds[0] = Some(i);
                } else {
                    fds[1] = Some(i);
                    break;
                }
            }
        }
        let (Some(fd0), Some(fd1)) = (fds[0], fds[1]) else {
            return Err(EMFILE);
        };
        let saved = irq_save();
        let (read_idx, write_idx) = match create_pipe_pair_locked() {
            Ok(pair) => pair,
            Err(e) => {
                irq_restore(saved);
                return Err(e);
            }
        };
        self.slots[fd0] = read_idx as i16;
        self.slots[fd1] = write_idx as i16;
        irq_restore(saved);
        Ok((fd0 as i32, fd1 as i32))
    }

    pub fn info(&self, fd: i32) -> Option<FileDesc> {
        if fd < 0 || fd as usize >= MAX_FDS {
            return None;
        }
        let idx = self.slots[fd as usize];
        if idx < 0 || idx as usize >= MAX_OPEN_FILES {
            return None;
        }
        let saved = irq_save();
        let res = unsafe {
            if OPEN_FILES[idx as usize].used {
                Some(OPEN_FILES[idx as usize].desc)
            } else {
                None
            }
        };
        irq_restore(saved);
        res
    }

    pub fn advance_offset(&mut self, fd: i32, count: usize) {
        if fd < 0 || fd as usize >= MAX_FDS {
            return;
        }
        let idx = self.slots[fd as usize];
        if idx < 0 {
            return;
        }
        let saved = irq_save();
        unsafe {
            if OPEN_FILES[idx as usize].used {
                OPEN_FILES[idx as usize].desc.offset += count;
            }
        }
        irq_restore(saved);
    }

    pub fn set_offset(&mut self, fd: i32, offset: usize) {
        if fd < 0 || fd as usize >= MAX_FDS {
            return;
        }
        let idx = self.slots[fd as usize];
        if idx < 0 {
            return;
        }
        let saved = irq_save();
        unsafe {
            if OPEN_FILES[idx as usize].used {
                OPEN_FILES[idx as usize].desc.offset = offset;
            }
        }
        irq_restore(saved);
    }

    pub fn close_all(&mut self) {
        let saved = irq_save();
        for i in 0..MAX_FDS {
            let idx = self.slots[i];
            if idx >= 0 {
                release_open_locked(idx as usize);
                self.slots[i] = -1;
            }
        }
        irq_restore(saved);
    }
}

/// Non-blocking pipe read. Returns `Err(EAGAIN)` when empty but writers are still open.
pub fn pipe_read_attempt(id: u8, out: &mut [u8]) -> Result<usize, i32> {
    let saved = irq_save();
    let res = unsafe {
        let id = id as usize;
        if id >= MAX_PIPES || !PIPES[id].used {
            Err(EBADF)
        } else {
            let pipe = &mut PIPES[id];
            if pipe.len == 0 {
                if pipe.writers == 0 {
                    Ok(0)
                } else {
                    Err(EAGAIN)
                }
            } else {
                let n = out.len().min(pipe.len);
                for i in 0..n {
                    out[i] = pipe.buf[pipe.read_pos];
                    pipe.read_pos = (pipe.read_pos + 1) % PIPE_BUF_SIZE;
                }
                pipe.len -= n;
                Ok(n)
            }
        }
    };
    irq_restore(saved);
    res
}

/// Non-blocking pipe write. Returns `Err(EAGAIN)` when the buffer is full and
/// `Err(EPIPE)` when no reader remains.
pub fn pipe_write_attempt(id: u8, data: &[u8]) -> Result<usize, i32> {
    let saved = irq_save();
    let res = unsafe {
        let id = id as usize;
        if id >= MAX_PIPES || !PIPES[id].used {
            Err(EBADF)
        } else {
            let pipe = &mut PIPES[id];
            if data.is_empty() {
                Ok(0)
            } else if pipe.readers == 0 {
                Err(EPIPE)
            } else if pipe.len >= PIPE_BUF_SIZE {
                Err(EAGAIN)
            } else {
                let n = (PIPE_BUF_SIZE - pipe.len).min(data.len());
                for &byte in &data[..n] {
                    pipe.buf[pipe.write_pos] = byte;
                    pipe.write_pos = (pipe.write_pos + 1) % PIPE_BUF_SIZE;
                }
                pipe.len += n;
                Ok(n)
            }
        }
    };
    irq_restore(saved);
    res
}

pub fn pipe_len(id: u8) -> usize {
    let saved = irq_save();
    let len = unsafe {
        let id = id as usize;
        if id < MAX_PIPES && PIPES[id].used {
            PIPES[id].len
        } else {
            0
        }
    };
    irq_restore(saved);
    len
}

pub fn pipe_has_writers(id: u8) -> bool {
    let saved = irq_save();
    let has = unsafe {
        let id = id as usize;
        id < MAX_PIPES && PIPES[id].used && PIPES[id].writers > 0
    };
    irq_restore(saved);
    has
}

pub fn pipe_has_readers(id: u8) -> bool {
    let saved = irq_save();
    let has = unsafe {
        let id = id as usize;
        id < MAX_PIPES && PIPES[id].used && PIPES[id].readers > 0
    };
    irq_restore(saved);
    has
}